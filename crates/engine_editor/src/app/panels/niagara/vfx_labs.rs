//! Interactive VFX Validation & Demonstration Laboratory Scenes (`§26`).
//!
//! Provides 1-click standalone 3D laboratory worlds inside the Editor (and via MCP/CLI `vfx.open_lab`):
//! 1. `VFX Laboratory`          — Full 8-category showcase gallery on lit 3D pedestals
//! 2. `Fire Laboratory`         — Realistic combustion (Candle, Torch, Campfire, Brazier, Blue/Magic Fire, Flamethrower, Wind/Rain)
//! 3. `Anime Combat Laboratory` — Auras, Transformation, Energy Beam, SDF Magic Circle, Dimension Slash, Multi-Phase Composition
//! 4. `Physics VFX Laboratory`  — Collisions, ramps, spheres & Property-Driven Surface Material VFX (Metal, Wood, Water, Rock, Glass)
//! 5. `VFX Stress Test`         — 1,000 -> 1,000,000 SoA particle stress spawner + live 5-tier LOD & Budget telemetry.

use crate::EditorApp;
use engine_core::material::PhysicalSurfaceType;
use engine_core::world::{Entity, LightComponent, Transform};
use engine_physics::{BodyKind, ColliderShapeDesc, RigidBodyDesc};
use engine_render::niagara::{
    EmitterBlendMode, EmitterRenderTopology, NiagaraEmitterAsset, NiagaraEmitterRole,
    NiagaraModuleScript, NiagaraSystemAsset, VfxImpactEvent,
};
use glam::{Quat, Vec3};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VfxLabKind {
    VfxLaboratory,
    FireLaboratory,
    AnimeCombatLaboratory,
    PhysicsVfxLaboratory,
    VfxStressTest,
}

impl VfxLabKind {
    pub const ALL: [Self; 5] = [
        Self::VfxLaboratory,
        Self::FireLaboratory,
        Self::AnimeCombatLaboratory,
        Self::PhysicsVfxLaboratory,
        Self::VfxStressTest,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::VfxLaboratory => "1. VFX Laboratory",
            Self::FireLaboratory => "2. Fire Laboratory",
            Self::AnimeCombatLaboratory => "3. Anime Combat Lab",
            Self::PhysicsVfxLaboratory => "4. Physics VFX Lab",
            Self::VfxStressTest => "5. VFX Stress Test",
        }
    }

    pub fn from_slug(s: &str) -> Self {
        let lower = s.trim().to_lowercase();
        if lower.contains("fire") || lower.contains("fuoco") {
            Self::FireLaboratory
        } else if lower.contains("anime") || lower.contains("combat") {
            Self::AnimeCombatLaboratory
        } else if lower.contains("phys") || lower.contains("fisic") {
            Self::PhysicsVfxLaboratory
        } else if lower.contains("stress") || lower.contains("bench") {
            Self::VfxStressTest
        } else {
            Self::VfxLaboratory
        }
    }
}

impl EditorApp {
    /// Resets the current 3D scene cleanly into one of the 5 mandated VFX Laboratory levels (`§26`).
    pub(crate) fn open_vfx_laboratory_scene(&mut self, lab: VfxLabKind) {
        self.niagara.vfx.clear_scene_effects();
        self.niagara.emitters.clear();
        self.zombie_enemies.clear();
        self.physics = engine_physics::PhysicsWorld::default();

        {
            let mut w = self.ctx.world.write();
            w.entities.clear();
            w.level_name = match lab {
                VfxLabKind::VfxLaboratory => "VFX_Laboratory".into(),
                VfxLabKind::FireLaboratory => "Fire_Laboratory".into(),
                VfxLabKind::AnimeCombatLaboratory => "Anime_Combat_Laboratory".into(),
                VfxLabKind::PhysicsVfxLaboratory => "Physics_VFX_Laboratory".into(),
                VfxLabKind::VfxStressTest => "VFX_Stress_Test".into(),
            };

            let floor_id = w.spawn(
                Entity::new("Lab_Floor")
                    .with_transform(Transform {
                        position: Vec3::new(0.0, -0.25, 0.0),
                        rotation: Quat::IDENTITY,
                        scale: Vec3::new(56.0, 0.5, 56.0),
                    })
                    .with_mesh("cube", "concrete")
                    .with_tag("Landscape"),
            );
            self.physics.add_body(
                floor_id,
                Vec3::new(0.0, -0.25, 0.0),
                Quat::IDENTITY,
                &RigidBodyDesc {
                    kind: BodyKind::Static,
                    shape: ColliderShapeDesc::Box {
                        half_extents: [28.0, 0.25, 28.0],
                    },
                    ..Default::default()
                },
            );
        }

        // Studio nocturnal-cinematic atmosphere so emissive fire, lightning, and anime HDR bloom pop cleanly!
        let sun_rot = Quat::from_euler(glam::EulerRot::YXZ, 0.55, -0.68, 0.0);
        self.spawn_light_actor(
            "DirectionalLight_LabKey",
            Vec3::new(0.0, 14.0, 0.0),
            sun_rot,
            LightComponent::directional(),
        );
        self.spawn_light_actor(
            "SkyLight_LabFill",
            Vec3::new(0.0, 16.0, 0.0),
            Quat::IDENTITY,
            LightComponent::sky_light([0.16, 0.22, 0.36], 0.45),
        );
        if let Some(r) = self.renderer.as_mut() {
            r.settings.sky_color = [0.03, 0.04, 0.08];
            r.settings.sun_intensity = 0.42;
            r.settings.bloom_intensity = 0.44;
            r.settings.exposure = 0.96;
        }

        match lab {
            VfxLabKind::VfxLaboratory => {
                // 8-Category Showcase Gallery on 3D Pedestals
                let pedestals = [
                    ("NS_Fire_Campfire", "rock", Vec3::new(-10.5, 0.65, -3.0)),
                    ("NS_Water_Fountain", "marble", Vec3::new(-7.5, 0.65, -3.0)),
                    ("NS_Elec_TeslaCoil", "metal", Vec3::new(-4.5, 0.65, -3.0)),
                    (
                        "NS_Smoke_VolumetricFog",
                        "concrete",
                        Vec3::new(-1.5, 0.65, -3.0),
                    ),
                    ("NS_Hit_Shockwave", "iron", Vec3::new(1.5, 0.65, -3.0)),
                    ("NS_Anime_Aura", "gold", Vec3::new(4.5, 0.65, -3.0)),
                    ("NS_Env_Fireflies", "wood", Vec3::new(7.5, 0.65, -3.0)),
                    ("NS_Game_HealZone", "marble", Vec3::new(10.5, 0.65, -3.0)),
                ];
                for (sys_id, mat, pos) in pedestals {
                    self.spawn_pedestal_with_vfx(sys_id, mat, pos);
                }
                self.camera.position = Vec3::new(0.0, 5.2, 9.8);
                self.camera.target = Vec3::new(0.0, 1.4, -3.0);
            }
            VfxLabKind::FireLaboratory => {
                // Realistic Combustion Suite: Candle -> Torch -> Campfire -> Brazier -> Blue Fire -> Magic -> Flamethrower
                let fires = [
                    ("NS_Fire_Candle", "marble", Vec3::new(-9.0, 0.65, -2.0)),
                    ("NS_Fire_Torch", "wood", Vec3::new(-6.0, 0.65, -2.0)),
                    ("NS_Fire_Campfire", "rock", Vec3::new(-3.0, 0.65, -2.0)),
                    ("NS_Fire_Brazier", "iron", Vec3::new(0.0, 0.65, -2.0)),
                    ("NS_Fire_BlueFlame", "metal", Vec3::new(3.0, 0.65, -2.0)),
                    ("NS_Fire_MagicFlame", "gold", Vec3::new(6.0, 0.65, -2.0)),
                    ("NS_Fire_Flamethrower", "iron", Vec3::new(9.0, 0.65, -2.0)),
                ];
                for (sys_id, mat, pos) in fires {
                    self.spawn_pedestal_with_vfx(sys_id, mat, pos);
                }
                self.niagara.vfx.environment.wind_velocity = Vec3::new(1.2, 0.1, 0.35);
                self.camera.position = Vec3::new(0.0, 4.2, 7.6);
                self.camera.target = Vec3::new(0.0, 1.3, -2.0);
            }
            VfxLabKind::AnimeCombatLaboratory => {
                // Anime & Stylized Combat Showcase + Multi-Phase Synchronized Energy Blast!
                let anime_stations = [
                    ("NS_Anime_Aura", "gold", Vec3::new(-8.0, 0.65, -2.5)),
                    (
                        "NS_Anime_ElectricAura",
                        "metal",
                        Vec3::new(-4.0, 0.65, -2.5),
                    ),
                    ("NS_Anime_MagicCircle", "marble", Vec3::new(0.0, 0.65, -2.5)),
                    ("NS_Anime_EnergyBeam", "iron", Vec3::new(4.0, 0.65, -2.5)),
                    (
                        "NS_Anime_DimensionSlash",
                        "metal",
                        Vec3::new(8.0, 0.65, -2.5),
                    ),
                ];
                for (sys_id, mat, pos) in anime_stations {
                    self.spawn_pedestal_with_vfx(sys_id, mat, pos);
                }
                let _ = self.niagara.vfx.spawn_composition(
                    "COMP_CinematicEnergyBlast",
                    Vec3::new(0.0, 1.3, 1.5),
                    1.25,
                );
                self.camera.position = Vec3::new(0.0, 4.6, 8.8);
                self.camera.target = Vec3::new(0.0, 1.5, -1.0);
            }
            VfxLabKind::PhysicsVfxLaboratory => {
                // Inclined Ramps, Spheres & 5 Physical Surface Targets (Metal, Wood, Rock, Glass, Water)
                let surfaces = [
                    (
                        "Target_Metal",
                        "metal",
                        PhysicalSurfaceType::Metal,
                        Vec3::new(-6.0, 0.3, -1.5),
                    ),
                    (
                        "Target_Wood",
                        "wood",
                        PhysicalSurfaceType::Wood,
                        Vec3::new(-3.0, 0.3, -1.5),
                    ),
                    (
                        "Target_Rock",
                        "rock",
                        PhysicalSurfaceType::Rock,
                        Vec3::new(0.0, 0.3, -1.5),
                    ),
                    (
                        "Target_Glass",
                        "glass",
                        PhysicalSurfaceType::Glass,
                        Vec3::new(3.0, 0.3, -1.5),
                    ),
                    (
                        "Target_Water",
                        "water",
                        PhysicalSurfaceType::Water,
                        Vec3::new(6.0, 0.3, -1.5),
                    ),
                ];
                {
                    let mut w = self.ctx.world.write();
                    for (name, mat, _, pos) in &surfaces {
                        w.spawn(
                            Entity::new(*name)
                                .with_transform(Transform {
                                    position: *pos,
                                    rotation: Quat::IDENTITY,
                                    scale: Vec3::new(2.2, 0.6, 2.2),
                                })
                                .with_mesh("cube", *mat)
                                .with_tag("StaticMesh"),
                        );
                    }
                    w.spawn(
                        Entity::new("Collision_Deflector_Sphere")
                            .with_transform(Transform {
                                position: Vec3::new(0.0, 1.3, 1.2),
                                rotation: Quat::IDENTITY,
                                scale: Vec3::splat(1.4),
                            })
                            .with_mesh("sphere", "metal")
                            .with_tag("StaticMesh"),
                    );
                }
                for (_, _, surf, pos) in surfaces {
                    let _ = self.niagara.vfx.trigger_surface_impact(&VfxImpactEvent {
                        surface: surf,
                        location: pos + Vec3::Y * 0.45,
                        normal: Vec3::Y,
                        intensity: 1.6,
                    });
                }
                self.spawn_niagara_actor(
                    "Lab_RainSheet",
                    Vec3::new(0.0, 5.0, -1.5),
                    Some("NS_Water_Rain"),
                );
                self.spawn_niagara_actor(
                    "Lab_BouncingSparks",
                    Vec3::new(-6.0, 1.8, -1.5),
                    Some("NS_Debris_MetalSparks"),
                );
                self.camera.position = Vec3::new(0.0, 4.8, 7.8);
                self.camera.target = Vec3::new(0.0, 1.0, -1.2);
            }
            VfxLabKind::VfxStressTest => {
                // High-density Stress Arena initialized with 10,000 live particles ready to scale to 1M!
                self.niagara.vfx.budget.max_particles = 1_200_000;
                self.niagara.vfx.budget.max_emitters = 512;
                self.spawn_vfx_stress_burst(10_000);
                self.camera.position = Vec3::new(0.0, 7.5, 14.5);
                self.camera.target = Vec3::new(0.0, 2.0, 0.0);
            }
        }

        self.playing = true;
        self.show_toast(format!("🧪 Aperta scena interattiva: {}!", lab.label()));
    }

    fn spawn_pedestal_with_vfx(&mut self, system_id: &str, mat: &str, top_pos: Vec3) {
        {
            let mut w = self.ctx.world.write();
            w.spawn(
                Entity::new(format!("Pedestal_{}", system_id))
                    .with_transform(Transform {
                        position: Vec3::new(top_pos.x, top_pos.y * 0.5, top_pos.z),
                        rotation: Quat::IDENTITY,
                        scale: Vec3::new(1.2, top_pos.y, 1.2),
                    })
                    .with_mesh("cube", mat)
                    .with_tag("StaticMesh"),
            );
        }
        let actor_name = format!("VFX_{}", system_id);
        self.spawn_niagara_actor(actor_name, top_pos + Vec3::Y * 0.15, Some(system_id));
    }

    /// Spawns a measured `count` (`1_000`, `10_000`, `100_000`, `500_000`, or `1_000_000`) particle
    /// stress instance directly into `VfxController` for live FPS/CPU/GPU validation (`§25`, `§26`).
    pub(crate) fn spawn_vfx_stress_burst(&mut self, target_particles: usize) {
        self.niagara.vfx.clear_scene_effects();
        self.niagara.vfx.budget.max_particles = target_particles.max(250_000) + 100_000;

        let stress_name = format!("NS_Stress_{}", target_particles);
        let sys = NiagaraSystemAsset {
            name: stress_name.clone(),
            looping: true,
            duration: 12.0,
            effect_type: Default::default(),
            default_params: Default::default(),
            emitters: vec![NiagaraEmitterAsset {
                name: "NE_StressSwarm".into(),
                role: NiagaraEmitterRole::SparksDebris,
                topology: EmitterRenderTopology::VelocityStreak,
                blend_mode: EmitterBlendMode::Additive,
                enabled: true,
                max_particles: target_particles + 1024,
                spawn_rate: 0.0,
                burst_count: 0,
                lifetime: 10.0,
                start_size: 0.045,
                end_size: 0.02,
                start_color: [0.30, 0.82, 1.0, 0.90],
                end_color: [1.0, 0.32, 0.85, 0.15],
                initial_velocity: Vec3::new(0.0, 2.5, 0.0),
                velocity_spread: Vec3::new(6.0, 4.0, 6.0),
                gravity: Vec3::new(0.0, -1.8, 0.0),
                drag: 0.25,
                dynamic_light_intensity: 2.0,
                temperature_kelvin: 6500.0,
                modules: vec![
                    NiagaraModuleScript::CurlNoiseTurbulence {
                        strength: 2.4,
                        frequency: 0.45,
                    },
                    NiagaraModuleScript::GroundCollisionBounce {
                        floor_y: 0.05,
                        restitution: 0.65,
                        export_to_bp: false,
                    },
                ],
                data_interfaces: Vec::new(),
            }],
        };
        self.niagara.vfx.library.insert(stress_name.clone(), sys);
        if let Some(id) = self.niagara.vfx.spawn_system_at_location(
            &stress_name,
            Vec3::new(0.0, 2.5, 0.0),
            1.0,
            "StressSwarm",
            None,
        ) {
            if let Some(inst) = self.niagara.vfx.instances.iter_mut().find(|i| i.id == id) {
                inst.inject_stress_particles(target_particles, 0xBEEF_2026);
            }
        }
        self.active_niagara_system = stress_name;
        self.show_toast(format!(
            "⚡ VFX Stress Test attivo: {} particelle SoA parallele!",
            target_particles
        ));
    }
}
