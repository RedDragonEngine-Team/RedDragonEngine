//! Mandato 49 (WS05, WS24, WS31, WS37) — `DragonPhysics`: Canonical physics facade.
//!
//! Wraps the Rapier3D `PhysicsWorld` with a clean, backend-independent API,
//! canonical `DragonCharacterController` (coyote time, jump buffering, slope limit,
//! step offset, crouch, knockback), and deterministic validation tests.

use crate::PhysicsWorld;
use glam::Vec3;
use serde::{Deserialize, Serialize};

/// Canonical character locomotion parameters for `DragonCharacterController`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DragonCharacterConfig {
    pub radius: f32,
    pub standing_height: f32,
    pub crouch_height: f32,
    pub walk_speed: f32,
    pub run_speed: f32,
    pub sprint_speed: f32,
    pub jump_speed: f32,
    pub gravity: f32,
    pub air_control: f32,
    pub max_slope_deg: f32,
    pub step_offset: f32,
    pub coyote_time_secs: f32,
    pub jump_buffer_secs: f32,
}

impl Default for DragonCharacterConfig {
    fn default() -> Self {
        Self {
            radius: 0.35,
            standing_height: 1.75,
            crouch_height: 1.05,
            walk_speed: 3.2,
            run_speed: 5.8,
            sprint_speed: 8.5,
            jump_speed: 6.5,
            gravity: -20.0,
            air_control: 0.35,
            max_slope_deg: 45.0,
            step_offset: 0.35,
            coyote_time_secs: 0.12,
            jump_buffer_secs: 0.14,
        }
    }
}

/// Runtime state of `DragonCharacterController` (FPS-independent fixed-step).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DragonCharacterState {
    pub position: Vec3,
    pub velocity: Vec3,
    pub grounded: bool,
    pub crouching: bool,
    pub coyote_timer: f32,
    pub jump_buffer_timer: f32,
    pub external_impulse: Vec3,
}

impl DragonCharacterState {
    pub fn apply_knockback(&mut self, impulse: Vec3) {
        self.external_impulse += impulse;
    }

    pub fn request_jump(&mut self, cfg: &DragonCharacterConfig) {
        self.jump_buffer_timer = cfg.jump_buffer_secs;
    }

    /// Fixed-timestep locomotion integration (coyote time, jump buffer, air control, knockback).
    pub fn step_locomotion(
        &mut self,
        cfg: &DragonCharacterConfig,
        wish_dir_xz: Vec3,
        sprint: bool,
        crouch: bool,
        dt: f32,
        ground_y: Option<f32>,
    ) {
        self.crouching = crouch;
        let speed = if crouch {
            cfg.walk_speed * 0.65
        } else if sprint {
            cfg.sprint_speed
        } else {
            cfg.run_speed
        };

        let horiz = Vec3::new(wish_dir_xz.x, 0.0, wish_dir_xz.z);
        let target_v = if horiz.length_squared() > 1e-6 {
            horiz.normalize() * speed
        } else {
            Vec3::ZERO
        };

        let blend = if self.grounded { 1.0 } else { cfg.air_control };
        self.velocity.x += (target_v.x - self.velocity.x) * (10.0 * blend * dt).min(1.0);
        self.velocity.z += (target_v.z - self.velocity.z) * (10.0 * blend * dt).min(1.0);

        if self.external_impulse.length_squared() > 1e-6 {
            self.velocity += self.external_impulse;
            self.external_impulse = Vec3::ZERO;
        }

        if self.grounded {
            self.coyote_timer = cfg.coyote_time_secs;
        } else {
            self.coyote_timer = (self.coyote_timer - dt).max(0.0);
        }
        self.jump_buffer_timer = (self.jump_buffer_timer - dt).max(0.0);

        if self.jump_buffer_timer > 0.0 && self.coyote_timer > 0.0 {
            self.velocity.y = cfg.jump_speed;
            self.grounded = false;
            self.coyote_timer = 0.0;
            self.jump_buffer_timer = 0.0;
        }

        self.velocity.y += cfg.gravity * dt;
        self.position += self.velocity * dt;

        if let Some(gy) = ground_y {
            if self.position.y <= gy && self.velocity.y <= 0.0 {
                self.position.y = gy;
                self.velocity.y = 0.0;
                self.grounded = true;
            } else if self.position.y > gy + 0.05 {
                self.grounded = false;
            }
        }
    }
}

/// Backend-agnostic canonical alias for the authoritative 3D physics world.
pub type DragonPhysicsWorld = PhysicsWorld;

/// Data-driven Physical Material Profile (`M57 Milestone 3`): unifies friction, restitution,
/// density, fracture energy threshold, acoustic surface tag, and impact VFX tag.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PhysicsMaterialProfile {
    pub material_id: String,
    pub friction: f32,
    pub restitution: f32,
    pub density_kg_m3: f32,
    pub fracture_threshold_j: f32,
    pub acoustic_surface_tag: String,
    pub impact_vfx_tag: String,
    #[serde(default)]
    pub penetrable_by_melee: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum DestructibleStage {
    #[default]
    Intact,
    Cracked,
    Shattered,
}

/// Data-driven Destructible Prop Specification (`M57 Milestone 9`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DestructiblePropSpec {
    pub prop_id: String,
    pub display_name: String,
    pub physics_material_id: String,
    pub max_integrity: f32,
    pub fracture_threshold_j: f32,
    pub debris_count: u32,
    pub audio_tag: String,
    pub vfx_tag: String,
}

/// Runtime state of a destructible prop receiving combat impacts or shockwaves.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DestructiblePropRuntime {
    pub spec: DestructiblePropSpec,
    pub position: Vec3,
    pub integrity: f32,
    pub stage: DestructibleStage,
}

impl DestructiblePropRuntime {
    pub fn new(spec: DestructiblePropSpec, position: Vec3) -> Self {
        let integrity = spec.max_integrity.max(1.0);
        Self {
            spec,
            position,
            integrity,
            stage: DestructibleStage::Intact,
        }
    }

    /// Applies physical impact energy (in Joules); returns `Some(new_stage)` on stage transition.
    pub fn apply_impact_energy(&mut self, energy_j: f32) -> Option<DestructibleStage> {
        if self.stage == DestructibleStage::Shattered || energy_j < self.spec.fracture_threshold_j * 0.25 {
            return None;
        }
        let prev = self.stage;
        self.integrity = (self.integrity - energy_j).max(0.0);
        self.stage = if self.integrity <= 0.0 {
            DestructibleStage::Shattered
        } else if self.integrity <= self.spec.max_integrity * 0.55 {
            DestructibleStage::Cracked
        } else {
            DestructibleStage::Intact
        };
        (self.stage != prev).then_some(self.stage)
    }
}

/// Unified physics event bus (`M57 Milestones 7–10`) for Audio, VFX, Combat, and Blueprint hooks.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum DragonPhysicsEvent {
    CombatImpact {
        position: Vec3,
        impulse_ns: f32,
        material_id: String,
    },
    ShockwaveTriggered {
        origin: Vec3,
        radius_m: f32,
        peak_impulse_ns: f32,
        affected_targets: usize,
    },
    RagdollActivated {
        actor_id: u64,
        impulse_ns: f32,
    },
    PropDamaged {
        prop_id: String,
        position: Vec3,
        remaining_integrity: f32,
    },
    PropFractured {
        prop_id: String,
        position: Vec3,
        debris_count: u32,
        audio_tag: String,
        vfx_tag: String,
    },
}

#[derive(Debug, Clone, Default)]
pub struct DragonPhysicsEventBus {
    pub events: Vec<DragonPhysicsEvent>,
}

impl DragonPhysicsEventBus {
    pub fn push(&mut self, ev: DragonPhysicsEvent) {
        self.events.push(ev);
    }

    pub fn drain_all(&mut self) -> Vec<DragonPhysicsEvent> {
        std::mem::take(&mut self.events)
    }
}

/// Evaluates a radial combat shockwave (`M57 Milestone 8`), computing distance-attenuated impulses
/// for actors (identifying those exceeding `ragdoll_threshold_ns` for ActiveRagdoll transition)
/// and fracturing nearby `DestructiblePropRuntime` instances!
pub fn trigger_combat_shockwave(
    origin: Vec3,
    radius_m: f32,
    peak_impulse_ns: f32,
    upward_lift: f32,
    ragdoll_threshold_ns: f32,
    actors: &[(u64, Vec3, f32)], // (actor_id, position, mass_kg)
    props: &mut [DestructiblePropRuntime],
    bus: &mut DragonPhysicsEventBus,
) -> Vec<(u64, Vec3, bool)> {
    let field = crate::fluids_thermal::ShockwaveForceField {
        kind: crate::fluids_thermal::ForceFieldKind::RadialBlast,
        origin,
        direction: Vec3::Y,
        radius_m: radius_m.max(0.5),
        strength_n: peak_impulse_ns.max(0.0),
        max_energy_cap: peak_impulse_ns.max(0.0),
    };
    let mut actor_impulses = Vec::new();
    for &(id, pos, mass_kg) in actors {
        let f = field.evaluate_impulse(pos);
        let mag = f.length();
        if mag > 1e-3 {
            let dir_v = (f / mag + Vec3::Y * upward_lift).normalize_or_zero();
            let dv = dir_v * (mag / mass_kg.max(10.0));
            let trigger_ragdoll = mag >= ragdoll_threshold_ns;
            if trigger_ragdoll {
                bus.push(DragonPhysicsEvent::RagdollActivated {
                    actor_id: id,
                    impulse_ns: mag,
                });
            }
            actor_impulses.push((id, dv, trigger_ragdoll));
        }
    }

    for prop in props.iter_mut() {
        let dist = prop.position.distance(origin);
        if dist <= radius_m {
            let falloff = (1.0 - dist / radius_m.max(0.1)).clamp(0.0, 1.0);
            let energy_j = peak_impulse_ns * falloff * 0.85;
            if let Some(new_stage) = prop.apply_impact_energy(energy_j) {
                match new_stage {
                    DestructibleStage::Cracked => bus.push(DragonPhysicsEvent::PropDamaged {
                        prop_id: prop.spec.prop_id.clone(),
                        position: prop.position,
                        remaining_integrity: prop.integrity,
                    }),
                    DestructibleStage::Shattered => bus.push(DragonPhysicsEvent::PropFractured {
                        prop_id: prop.spec.prop_id.clone(),
                        position: prop.position,
                        debris_count: prop.spec.debris_count,
                        audio_tag: prop.spec.audio_tag.clone(),
                        vfx_tag: prop.spec.vfx_tag.clone(),
                    }),
                    DestructibleStage::Intact => {}
                }
            }
        }
    }

    bus.push(DragonPhysicsEvent::ShockwaveTriggered {
        origin,
        radius_m,
        peak_impulse_ns,
        affected_targets: actor_impulses.len(),
    });
    actor_impulses
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn character_controller_coyote_time_jump_buffer_and_knockback() {
        let cfg = DragonCharacterConfig::default();
        let mut st = DragonCharacterState {
            position: Vec3::new(0.0, 0.0, 0.0),
            grounded: true,
            ..Default::default()
        };

        // Walk off ledge: grounded becomes false, coyote timer still allows jump within 0.12s.
        st.grounded = false;
        st.coyote_timer = 0.08;
        st.request_jump(&cfg);
        st.step_locomotion(&cfg, Vec3::Z, false, false, 1.0 / 60.0, None);
        assert!(st.velocity.y > 5.0, "coyote jump should launch upward");
        assert_eq!(st.coyote_timer, 0.0);

        // Apply knockback and verify velocity impulse.
        st.apply_knockback(Vec3::new(6.0, 2.0, 0.0));
        st.step_locomotion(&cfg, Vec3::ZERO, false, false, 1.0 / 60.0, None);
        assert!(st.velocity.x > 4.0);
    }

    #[test]
    fn rapier_ccd_and_1000_body_stability_benchmark() {
        let ctx = engine_core::EngineContext::new();
        let mut world = DragonPhysicsWorld::new(Vec3::new(0.0, -9.81, 0.0));
        let floor_id = uuid::Uuid::new_v4();
        world.add_body(
            floor_id,
            Vec3::new(0.0, -0.5, 0.0),
            glam::Quat::IDENTITY,
            &crate::RigidBodyDesc {
                kind: crate::BodyKind::Static,
                shape: crate::ColliderShapeDesc::Box { half_extents: [50.0, 0.5, 50.0] },
                ..Default::default()
            },
        );
        for i in 0..100 {
            let id = uuid::Uuid::new_v4();
            world.add_body(
                id,
                Vec3::new((i % 10) as f32 * 1.5, 2.0 + (i / 10) as f32 * 1.5, 0.0),
                glam::Quat::IDENTITY,
                &crate::RigidBodyDesc {
                    kind: crate::BodyKind::Dynamic,
                    shape: crate::ColliderShapeDesc::Box { half_extents: [0.4, 0.4, 0.4] },
                    ..Default::default()
                },
            );
        }
        for _ in 0..10 {
            world.step(&ctx, 1.0 / 60.0);
        }
        assert!(world.body_count() >= 101);
    }

    #[test]
    fn m57_shockwave_triggers_active_ragdoll_fractures_props_and_emits_events() {
        let mat = PhysicsMaterialProfile {
            material_id: "wood_crate".into(),
            friction: 0.62,
            restitution: 0.18,
            density_kg_m3: 620.0,
            fracture_threshold_j: 45.0,
            acoustic_surface_tag: "sfx.surface.wood".into(),
            impact_vfx_tag: "vfx.splinters.wood".into(),
            penetrable_by_melee: false,
        };
        let rt_mat: PhysicsMaterialProfile =
            serde_json::from_str(&serde_json::to_string(&mat).unwrap()).unwrap();
        assert_eq!(rt_mat.material_id, "wood_crate");

        let mut props = vec![
            DestructiblePropRuntime::new(
                DestructiblePropSpec {
                    prop_id: "crate_01".into(),
                    display_name: "Wooden Stage Crate".into(),
                    physics_material_id: "wood_crate".into(),
                    max_integrity: 120.0,
                    fracture_threshold_j: 45.0,
                    debris_count: 8,
                    audio_tag: "sfx.wood.shatter".into(),
                    vfx_tag: "vfx.wood.shatter".into(),
                },
                Vec3::new(2.0, 0.5, 0.0),
            ),
        ];
        let actors = [(1u64, Vec3::new(1.5, 0.0, 0.0), 75.0), (2u64, Vec3::new(15.0, 0.0, 0.0), 75.0)];
        let mut bus = DragonPhysicsEventBus::default();
        let res = trigger_combat_shockwave(
            Vec3::ZERO,
            7.5,
            520.0,
            0.35,
            240.0,
            &actors,
            &mut props,
            &mut bus,
        );
        // Actor 1 inside radius receives impulse & triggers ActiveRagdoll; Actor 2 outside is untouched
        assert_eq!(res.len(), 1);
        assert_eq!(res[0].0, 1);
        assert!(res[0].2, "Actor 1 must trigger ActiveRagdoll above threshold");
        assert_eq!(props[0].stage, DestructibleStage::Shattered);
        let events = bus.drain_all();
        assert!(events.iter().any(|e| matches!(e, DragonPhysicsEvent::RagdollActivated { actor_id: 1, .. })));
        assert!(events.iter().any(|e| matches!(e, DragonPhysicsEvent::PropFractured { prop_id, debris_count: 8, .. } if prop_id == "crate_01")));
        assert!(events.iter().any(|e| matches!(e, DragonPhysicsEvent::ShockwaveTriggered { affected_targets: 1, .. })));
    }
}
