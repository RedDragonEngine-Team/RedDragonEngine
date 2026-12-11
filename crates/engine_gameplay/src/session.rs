//! Unified Runtime / Play-In-Editor `GameSession` (Mandato 11 P4).
//!
//! Consolidates the shared simulation pipeline used identically by both `engine_editor` (PIE)
//! and `engine_runtime` (standalone executables):
//! - Deterministic `SystemScheduler` driving `PreUpdate`, `FixedUpdate`, `Update`, `PostUpdate`, `RenderPrep`
//! - Shared physical impact -> surface VFX descriptor translation (both legacy hook reports and typed cues)
//! - Shared rigid-body fracture sharding + `DebrisBudgetManager` eviction
//! - Shared session lifecycle (`SessionMode::PlayInEditor` vs `SessionMode::Standalone`)

use crate::advanced_combat::{ComboGraphAsset, ComboInputKind};
use crate::collision::{CharacterCollider, ObstacleBox};
use crate::player_controller::{PlayerController, PlayerInput};
use crate::unified_combat::UniversalCombatant;
use engine_core::ecs::SystemScheduler;
use engine_core::impact_pipeline::{CameraFeedbackCue, SurfaceVfxImpactCue};
use engine_core::material::PhysicalSurfaceType;
use engine_core::world::{Entity, Transform};
use engine_core::EngineContext;
use engine_physics::destruction::{fracture_box_preserving_momentum, DebrisBudgetManager};
use engine_physics::impact::{shattered_entity_ids, ImpactReport};
use engine_physics::materials::ImpactEffectProfile;
use engine_physics::{BodyKind, ColliderShapeDesc, PhysicsWorld, RigidBodyDesc};
use glam::Vec3;
use std::sync::{Arc, Mutex};

/// Unified per-frame gameplay input snapshot shared identically by PIE and Standalone Runtime (Mandato 11B §3).
#[derive(Debug, Clone, Copy, Default)]
pub struct SessionInputState {
    pub forward: f32,
    pub right: f32,
    pub sprint: bool,
    pub jump_pressed: bool,
    pub light_attack_pressed: bool,
    pub heavy_attack_pressed: bool,
    pub kick_pressed: bool,
    pub interact_pressed: bool,
    pub camera_yaw: f32,
}

/// Authoritative runtime player simulation state owned by `GameSession` (Mandato 11B §3).
#[derive(Debug, Clone)]
pub struct SessionPlayerState {
    pub controller: PlayerController,
    pub camera: engine_core::camera::Camera,
    pub combatant: UniversalCombatant,
    pub combo_graph: ComboGraphAsset,
    pub in_vehicle: bool,
    pub last_attack_node: Option<String>,
}

impl Default for SessionPlayerState {
    fn default() -> Self {
        let mut tag_reg = crate::foundation::GameplayTagRegistry::default();
        Self {
            controller: PlayerController::default(),
            camera: engine_core::camera::Camera::default(),
            combatant: UniversalCombatant::new(1, "Player", "player", 1, &mut tag_reg),
            combo_graph: ComboGraphAsset::preset_unarmed_brawler(),
            in_vehicle: false,
            last_attack_node: None,
        }
    }
}

/// Execution host mode of a `GameSession`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionMode {
    PlayInEditor,
    Standalone,
}

/// Renderer-agnostic surface impact VFX trigger emitted by `GameSession::drain_impact_vfx`.
#[derive(Debug, Clone)]
pub struct SurfaceVfxSpawn {
    pub surface: PhysicalSurfaceType,
    pub location: Vec3,
    pub normal: Vec3,
    pub intensity: f32,
}

/// Summary of one unified `GameSession::step_frame` execution.
#[derive(Debug, Clone, Copy, Default)]
pub struct SessionFrameReport {
    pub fixed_steps_executed: u32,
    pub scheduled_systems_run: usize,
    pub shards_spawned: usize,
    pub debris_evicted: usize,
    pub vfx_spawns_emitted: usize,
}

/// Unified gameplay simulation session shared between Editor PIE and Standalone Runtime.
pub struct GameSession {
    pub mode: SessionMode,
    pub scheduler: SystemScheduler,
    pub debris_budget: DebrisBudgetManager,
    pub player: SessionPlayerState,
    pub elapsed_time: f32,
    pub frame_count: u64,
    pub fixed_dt: f32,
    pub fixed_accumulator: f32,
    pub active: bool,
    pending_input: SessionInputState,
}

impl GameSession {
    pub fn new(mode: SessionMode) -> Self {
        Self {
            mode,
            scheduler: SystemScheduler::new(1.0 / 60.0),
            debris_budget: DebrisBudgetManager::new(96, 10.0),
            player: SessionPlayerState::default(),
            elapsed_time: 0.0,
            frame_count: 0,
            fixed_dt: 1.0 / 60.0,
            fixed_accumulator: 0.0,
            active: true,
            pending_input: SessionInputState::default(),
        }
    }

    /// Fixed-timestep gameplay stepper decoupling simulation from render FPS (30/60/120/144/200+ FPS, Mandato 11C §10 & §14).
    /// Returns the number of fixed simulation sub-steps executed this render frame.
    pub fn step_player_gameplay_fixed(
        &mut self,
        ctx: &EngineContext,
        input: &SessionInputState,
        obstacles: &[ObstacleBox],
        render_dt: f32,
    ) -> u32 {
        let clamped = render_dt.clamp(0.0, 0.25);
        self.fixed_accumulator += clamped;
        let step_dt = self.fixed_dt.max(1.0 / 240.0);
        let mut steps = 0u32;
        // A render frame can carry an input edge without running a simulation step.
        self.pending_input = SessionInputState {
            jump_pressed: self.pending_input.jump_pressed || input.jump_pressed,
            light_attack_pressed: self.pending_input.light_attack_pressed
                || input.light_attack_pressed,
            heavy_attack_pressed: self.pending_input.heavy_attack_pressed
                || input.heavy_attack_pressed,
            kick_pressed: self.pending_input.kick_pressed || input.kick_pressed,
            interact_pressed: self.pending_input.interact_pressed || input.interact_pressed,
            ..*input
        };
        while self.fixed_accumulator + 1e-6 >= step_dt && steps < 8 {
            self.fixed_accumulator = (self.fixed_accumulator - step_dt).max(0.0);
            let step_input = self.pending_input;
            self.pending_input = SessionInputState {
                forward: input.forward,
                right: input.right,
                sprint: input.sprint,
                camera_yaw: input.camera_yaw,
                ..Default::default()
            };
            self.step_player_gameplay(ctx, &step_input, obstacles, step_dt);
            steps += 1;
        }
        steps
    }

    /// Unified gameplay frame step (Input -> Locomotion -> Capsule Collision -> Combat -> Scheduler)
    /// executing the exact same deterministic logic in both PIE and Standalone Runtime (Mandato 11B §3).
    pub fn step_player_gameplay(
        &mut self,
        ctx: &EngineContext,
        input: &SessionInputState,
        obstacles: &[ObstacleBox],
        dt: f32,
    ) -> SessionFrameReport {
        if !self.player.in_vehicle {
            let p_in = PlayerInput {
                forward: input.forward,
                right: input.right,
                sprint: input.sprint,
                jump: input.jump_pressed,
            };
            self.player.controller.yaw = input.camera_yaw;
            self.player
                .controller
                .update(p_in, dt, &mut self.player.camera);
            let col =
                CharacterCollider::default().resolve(self.player.controller.position, obstacles);
            self.player
                .controller
                .apply_collision_result(col.position, col.grounded);

            let atk_input = if input.light_attack_pressed {
                Some(ComboInputKind::LightAttack)
            } else if input.heavy_attack_pressed {
                Some(ComboInputKind::HeavyAttack)
            } else if input.kick_pressed {
                Some(ComboInputKind::KickOrSpecial)
            } else {
                None
            };
            if let Some(kind) = atk_input {
                if let Some(node) = self
                    .player
                    .combatant
                    .request_melee_input(kind, &self.player.combo_graph)
                {
                    self.player.last_attack_node = Some(node);
                }
            }
            self.player
                .combatant
                .melee
                .tick(dt, &self.player.combo_graph);
        }
        self.tick_scheduler(ctx, dt)
    }

    pub fn with_debris_budget(mut self, max_fragments: usize, lifetime_secs: f32) -> Self {
        self.debris_budget = DebrisBudgetManager::new(max_fragments, lifetime_secs);
        self
    }

    /// Maps a physics `ImpactEffectProfile` to its canonical `PhysicalSurfaceType`.
    pub fn surface_for_impact_profile(profile: ImpactEffectProfile) -> PhysicalSurfaceType {
        match profile {
            ImpactEffectProfile::MetalSparks => PhysicalSurfaceType::Metal,
            ImpactEffectProfile::StoneDust => PhysicalSurfaceType::Rock,
            ImpactEffectProfile::WoodSplinters => PhysicalSurfaceType::Wood,
            ImpactEffectProfile::GlassShatter => PhysicalSurfaceType::Glass,
            ImpactEffectProfile::SoftThud => PhysicalSurfaceType::Flesh,
            ImpactEffectProfile::WaterSplash => PhysicalSurfaceType::Water,
            ImpactEffectProfile::MudSpray => PhysicalSurfaceType::Mud,
            ImpactEffectProfile::SnowPuff => PhysicalSurfaceType::Snow,
        }
    }

    /// Drains both legacy `impact_vfx_queue` reports and typed `SurfaceVfxImpactCue` / `CameraFeedbackCue`
    /// events from `EngineContext` into renderer-agnostic `SurfaceVfxSpawn` commands.
    pub fn drain_impact_vfx(
        &self,
        ctx: &EngineContext,
        impact_vfx_queue: &Arc<Mutex<Vec<ImpactReport>>>,
    ) -> (Vec<SurfaceVfxSpawn>, Vec<CameraFeedbackCue>) {
        let mut spawns = Vec::new();
        let reports = impact_vfx_queue
            .lock()
            .map(|mut q| std::mem::take(&mut *q))
            .unwrap_or_default();
        for report in reports {
            let surface = Self::surface_for_impact_profile(report.effect_profile);
            let intensity = (report.absorbed_energy_j / 250.0).sqrt().clamp(0.25, 3.0);
            spawns.push(SurfaceVfxSpawn {
                surface,
                location: report.contact_point,
                normal: report.contact_normal,
                intensity,
            });
        }

        for cue in ctx.events.drain_typed::<SurfaceVfxImpactCue>() {
            spawns.push(SurfaceVfxSpawn {
                surface: cue.surface,
                location: cue.position,
                normal: cue.normal,
                intensity: cue.intensity.clamp(0.2, 4.0),
            });
        }

        let camera_cues = ctx.events.drain_typed::<CameraFeedbackCue>();
        (spawns, camera_cues)
    }

    /// Single authoritative fracture & debris-budget processor shared by PIE and Standalone Runtime.
    pub fn process_fracture_events(
        &mut self,
        ctx: &EngineContext,
        physics: &mut PhysicsWorld,
        fracture_queue: &Arc<Mutex<Vec<ImpactReport>>>,
        dt: f32,
    ) -> (usize, usize) {
        let mut shards_spawned = 0usize;
        let mut debris_evicted = 0usize;

        let reports = fracture_queue
            .lock()
            .map(|mut q| std::mem::take(&mut *q))
            .unwrap_or_default();
        for report in reports {
            for target in shattered_entity_ids(&report) {
                let Some((mass, velocity)) = physics.dynamic_body_mass_and_velocity(target) else {
                    continue;
                };
                let parent = ctx.world.read().get(target).cloned();
                let Some(parent) = parent else { continue };
                if parent.mesh.as_deref() != Some("cube") || parent.tags.contains("Debris") {
                    continue;
                }
                let half = (parent.transform.scale.abs() * 0.5).max(Vec3::splat(0.06));
                let shards = fracture_box_preserving_momentum(half, mass, velocity, [2, 2, 2]);
                physics.remove_body(target);
                ctx.world.write().despawn(target);
                for (index, shard) in shards.into_iter().enumerate() {
                    let position =
                        parent.transform.position + parent.transform.rotation * shard.local_offset;
                    let mut entity = Entity::new(format!("{}_Shard_{index}", parent.name))
                        .with_transform(Transform {
                            position,
                            rotation: parent.transform.rotation,
                            scale: shard.half_extents * 2.0,
                        })
                        .with_mesh("cube", parent.material.as_deref().unwrap_or("default"))
                        .with_tag("Debris");
                    entity.persistent = false;
                    entity
                        .components
                        .insert("DebrisSource".into(), serde_json::json!(parent.name));
                    let id = ctx.world.write().spawn(entity);
                    physics.add_body(
                        id,
                        position,
                        parent.transform.rotation,
                        &RigidBodyDesc {
                            kind: BodyKind::Dynamic,
                            shape: ColliderShapeDesc::Box {
                                half_extents: shard.half_extents.to_array(),
                            },
                            mass: shard.mass_kg,
                            ..Default::default()
                        },
                    );
                    physics.set_velocity(id, shard.linear_velocity);
                    shards_spawned += 1;
                    if let Some(evicted) = self.debris_budget.register_fragment(id) {
                        physics.remove_body(evicted);
                        ctx.world.write().despawn(evicted);
                        debris_evicted += 1;
                    }
                }
            }
        }
        for expired in self.debris_budget.tick(dt) {
            physics.remove_body(expired);
            ctx.world.write().despawn(expired);
            debris_evicted += 1;
        }
        (shards_spawned, debris_evicted)
    }

    /// Runs the shared fracture, debris cleanup and scheduler phase after host physics.
    pub fn step_after_physics(
        &mut self,
        ctx: &EngineContext,
        physics: &mut PhysicsWorld,
        fracture_queue: &Arc<Mutex<Vec<ImpactReport>>>,
        dt: f32,
    ) -> SessionFrameReport {
        let (shards_spawned, debris_evicted) =
            self.process_fracture_events(ctx, physics, fracture_queue, dt);
        SessionFrameReport {
            shards_spawned,
            debris_evicted,
            ..self.tick_scheduler(ctx, dt)
        }
    }

    /// Advances the deterministic `SystemScheduler` for one frame (separated from rendering).
    pub fn tick_scheduler(&mut self, ctx: &EngineContext, dt: f32) -> SessionFrameReport {
        self.elapsed_time += dt;
        self.frame_count += 1;
        let report = self.scheduler.tick_frame_with_report(ctx, dt);
        SessionFrameReport {
            fixed_steps_executed: report.fixed_substeps,
            scheduled_systems_run: report.systems_run,
            ..Default::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_core::ecs::{ScheduleStage, SystemFrequency};
    use std::sync::atomic::{AtomicU32, Ordering};

    #[test]
    fn pie_and_standalone_sessions_execute_identically() {
        let run_scenario = |mode: SessionMode| {
            let ctx = EngineContext::new();
            let mut session = GameSession::new(mode);
            let ticks = Arc::new(AtomicU32::new(0));
            let ticks_ref = Arc::clone(&ticks);
            session.scheduler.add_system(
                "test.fixed_sim",
                ScheduleStage::FixedUpdate,
                0,
                SystemFrequency::FixedStep,
                None,
                move |_ctx| {
                    ticks_ref.fetch_add(1, Ordering::Relaxed);
                },
            );
            let mut total_fixed = 0u32;
            for _ in 0..12 {
                let rep = session.tick_scheduler(&ctx, 1.0 / 60.0);
                total_fixed += rep.fixed_steps_executed;
            }
            (
                total_fixed,
                ticks.load(Ordering::Relaxed),
                session.frame_count,
            )
        };

        let pie = run_scenario(SessionMode::PlayInEditor);
        let standalone = run_scenario(SessionMode::Standalone);
        assert_eq!(pie, standalone);
        assert!(pie.0 >= 11);
        assert_eq!(pie.2, 12);
    }

    #[test]
    fn shared_impact_vfx_drains_typed_cues() {
        let ctx = EngineContext::new();
        let queue = Arc::new(Mutex::new(Vec::new()));
        ctx.events.publish_typed(SurfaceVfxImpactCue {
            surface: PhysicalSurfaceType::Metal,
            position: Vec3::new(1.0, 2.0, 3.0),
            normal: Vec3::Y,
            intensity: 1.5,
            energy_j: 250.0,
        });
        let session = GameSession::new(SessionMode::Standalone);
        let (spawns, _) = session.drain_impact_vfx(&ctx, &queue);
        assert_eq!(spawns.len(), 1);
        assert_eq!(spawns[0].surface, PhysicalSurfaceType::Metal);
        assert!((spawns[0].intensity - 1.5).abs() < 1e-4);
    }

    #[test]
    fn pie_and_standalone_gameplay_input_sequence_are_bit_exact() {
        let run_gameplay = |mode: SessionMode| {
            let ctx = EngineContext::new();
            let mut session = GameSession::new(mode);
            let obstacles = vec![ObstacleBox {
                min: Vec3::new(-5.0, -0.5, 6.0),
                max: Vec3::new(5.0, 3.0, 7.0),
            }];
            let sequence = [
                SessionInputState {
                    forward: 1.0,
                    sprint: true,
                    ..Default::default()
                },
                SessionInputState {
                    forward: 1.0,
                    sprint: true,
                    jump_pressed: true,
                    ..Default::default()
                },
                SessionInputState {
                    forward: 1.0,
                    light_attack_pressed: true,
                    ..Default::default()
                },
                SessionInputState {
                    right: 0.5,
                    kick_pressed: true,
                    ..Default::default()
                },
            ];
            for (step, inp) in sequence.iter().cycle().take(60).enumerate() {
                let mut cur = *inp;
                cur.jump_pressed = step == 10;
                cur.light_attack_pressed = step == 20;
                cur.kick_pressed = step == 40;
                session.step_player_gameplay(&ctx, &cur, &obstacles, 1.0 / 60.0);
            }
            (
                session.player.controller.position,
                session.player.controller.velocity_y,
                session.player.last_attack_node.clone(),
                session.frame_count,
            )
        };

        let pie = run_gameplay(SessionMode::PlayInEditor);
        let standalone = run_gameplay(SessionMode::Standalone);
        assert_eq!(pie, standalone);
        assert!(pie.2.is_some());
    }

    #[test]
    fn gameplay_and_physics_stay_coherent_across_30_60_120_144_200_fps() {
        let simulate_at_fps = |fps: u32| -> (Vec3, f32, bool, u64) {
            let ctx = EngineContext::new();
            let mut session = GameSession::new(SessionMode::Standalone);
            let obstacles = vec![ObstacleBox {
                min: Vec3::new(-10.0, -1.0, -10.0),
                max: Vec3::new(10.0, 0.0, 40.0),
            }];
            let dt = 1.0 / fps as f32;
            let total_frames = fps * 2; // exact 2.0 seconds of gameplay
            let mut jumped = false;
            for frame in 0..total_frames {
                let t = frame as f32 * dt;
                let trigger_jump = !jumped && t >= 0.5;
                if trigger_jump {
                    jumped = true;
                }
                let inp = SessionInputState {
                    forward: 1.0,
                    sprint: true,
                    jump_pressed: trigger_jump,
                    ..Default::default()
                };
                session.step_player_gameplay_fixed(&ctx, &inp, &obstacles, dt);
            }
            (
                session.player.controller.position,
                session.player.controller.velocity_y,
                session.player.controller.grounded,
                session.frame_count,
            )
        };

        let ref_60 = simulate_at_fps(60);
        for fps in [30_u32, 60, 120, 144, 200] {
            let res = simulate_at_fps(fps);
            assert!(
                (res.0 - ref_60.0).length() < 0.25,
                "Position drifted at {} FPS: {:?} vs 60 FPS {:?}",
                fps,
                res.0,
                ref_60.0
            );
            assert_eq!(res.2, ref_60.2, "Grounded state diverged at {} FPS", fps);
            assert!(
                (res.3 as i64 - ref_60.3 as i64).abs() <= 2,
                "Fixed step count diverged at {} FPS: {} vs {}",
                fps,
                res.3,
                ref_60.3
            );
        }
    }

    #[test]
    fn scheduler_reports_actual_substeps_and_callback_invocations() {
        let ctx = EngineContext::new();
        let mut session = GameSession::new(SessionMode::Standalone);
        session.scheduler.add_system(
            "fixed",
            ScheduleStage::FixedUpdate,
            0,
            SystemFrequency::FixedStep,
            None,
            |_| {},
        );
        session.scheduler.add_system(
            "every_second_frame",
            ScheduleStage::Update,
            0,
            SystemFrequency::EveryNFrames(2),
            None,
            |_| {},
        );
        session.scheduler.add_system(
            "disabled",
            ScheduleStage::Update,
            0,
            SystemFrequency::EveryFrame,
            None,
            |_| panic!("disabled system was run"),
        );
        assert!(session.scheduler.set_system_enabled("disabled", false));

        let first = session.tick_scheduler(&ctx, 0.0);
        assert_eq!(
            (first.fixed_steps_executed, first.scheduled_systems_run),
            (0, 0)
        );
        let second = session.tick_scheduler(&ctx, 1.0 / 30.0);
        assert_eq!(
            (second.fixed_steps_executed, second.scheduled_systems_run),
            (2, 3)
        );
    }

    #[test]
    fn fixed_gameplay_keeps_an_input_edge_across_a_render_frame_without_a_step() {
        let ctx = EngineContext::new();
        let mut session = GameSession::new(SessionMode::Standalone);
        let dt = 1.0 / 120.0;
        let pressed = SessionInputState {
            light_attack_pressed: true,
            ..Default::default()
        };
        assert_eq!(
            session.step_player_gameplay_fixed(&ctx, &pressed, &[], dt),
            0
        );
        assert!(session.player.last_attack_node.is_none());
        assert_eq!(
            session.step_player_gameplay_fixed(&ctx, &SessionInputState::default(), &[], dt),
            1
        );
        assert!(session.player.last_attack_node.is_some());
        assert!(!session.pending_input.light_attack_pressed);
    }
}
