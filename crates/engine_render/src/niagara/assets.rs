//! Data-Driven UE5 Niagara VFX Assets, Interfaces, Module Scripts, Effect Types & Surface Tables.
//! Mirrors UE5's OOP + Data-Driven VFX architecture:
//! - `NiagaraSystemAsset` / `NiagaraEmitterAsset` (CoreBurst, TrailsRibbon, SparksDebris, Distortion, SubUvSmoke)
//! - `NiagaraModuleScript` (reusable Spawn/Update procedural behaviors)
//! - `NiagaraDataInterface` (SkeletalMesh, StaticMesh, Spline, Collision, ExportToBlueprint)
//! - `NiagaraEffectType` + `ScalabilityTier` (Distance culling, instance budgets, GPU Sim + Fixed Bounds)
//! - `VfxProfileAsset` (`PDA_VFXProfile`) & `SurfaceVfxTable` (`DT_SurfaceVFX`)
//! - `BpiVfxReceiver` / `BpiSurfaceReaction` decoupled Blueprint interfaces & `AnimNotifyVfx`.

use engine_core::material::PhysicalSurfaceType;
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Clean User Parameters exposed to Blueprints (`Set Variable Float/Vector/LinearColor/Bool`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NiagaraUserParams {
    pub color: [f32; 4],
    pub intensity: f32,
    pub target_location: Vec3,
    pub impact_normal: Vec3,
    pub radius: f32,
    pub spawn_rate_scale: f32,
    #[serde(default)]
    pub custom_floats: HashMap<String, f32>,
}

impl Default for NiagaraUserParams {
    fn default() -> Self {
        Self {
            color: [1.0, 0.58, 0.16, 1.0],
            intensity: 1.0,
            target_location: Vec3::ZERO,
            impact_normal: Vec3::Y,
            radius: 0.35,
            spawn_rate_scale: 1.0,
            custom_floats: HashMap::new(),
        }
    }
}

/// Reusable specialized emitter archetypes combined inside a `NiagaraSystemAsset`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NiagaraEmitterRole {
    CoreBurst,
    TrailsRibbon,
    SparksDebris,
    DistortionRefraction,
    LightSubUvSmoke,
}

impl NiagaraEmitterRole {
    pub fn label(self) -> &'static str {
        match self {
            Self::CoreBurst => "Core / Burst",
            Self::TrailsRibbon => "Trails / Ribbons",
            Self::SparksDebris => "Sparks / Debris",
            Self::DistortionRefraction => "Distortion / Refraction",
            Self::LightSubUvSmoke => "Light / Sub-UV Smoke",
        }
    }
}

/// Reusable custom `Niagara Module Script`s executed in `Particle Spawn` & `Particle Update`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum NiagaraModuleScript {
    CurlNoiseTurbulence {
        strength: f32,
        frequency: f32,
    },
    PointAttraction {
        strength: f32,
        falloff_radius: f32,
    },
    AlignToVelocity {
        stretch_factor: f32,
    },
    DistanceFade {
        fade_start: f32,
        fade_end: f32,
    },
    GroundCollisionBounce {
        floor_y: f32,
        restitution: f32,
        export_to_bp: bool,
    },
    SubUvAnimation {
        grid_cols: u32,
        grid_rows: u32,
        fps: f32,
    },
}

impl NiagaraModuleScript {
    pub fn name(&self) -> &'static str {
        match self {
            Self::CurlNoiseTurbulence { .. } => "NMS_CurlNoiseTurbulence",
            Self::PointAttraction { .. } => "NMS_PointAttraction",
            Self::AlignToVelocity { .. } => "NMS_AlignToVelocity",
            Self::DistanceFade { .. } => "NMS_DistanceFade",
            Self::GroundCollisionBounce { .. } => "NMS_CollisionBounceExport",
            Self::SubUvAnimation { .. } => "NMS_SubUvFlipbook",
        }
    }
}

/// Advanced `Niagara Data Interface` bindings (Skeletal Mesh, Static Mesh, Spline, Collision, BP Export).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum NiagaraDataInterface {
    SkeletalMeshSocket {
        entity_name: String,
        socket_name: String,
    },
    StaticMeshSurface {
        mesh_name: String,
    },
    SplinePath {
        control_points: Vec<Vec3>,
    },
    CollisionQuery {
        channel: String,
    },
    ExportParticleDataToBP {
        hook_name: String,
        max_events_per_frame: usize,
    },
}

/// UE5 Scalability Quality Tier for `NiagaraEffectType` (5 configurable levels §20).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScalabilityTier {
    Minimal,
    Low,
    Medium,
    High,
    Ultra,
}

impl ScalabilityTier {
    pub fn spawn_multiplier(self) -> f32 {
        match self {
            Self::Minimal => 0.12,
            Self::Low => 0.35,
            Self::Medium => 0.65,
            Self::High => 1.0,
            Self::Ultra => 1.35,
        }
    }
}

/// Particle rendering & GPU shader topology per emitter (§3, §7, §8, §15).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum EmitterRenderTopology {
    #[default]
    BillboardSprite,
    RealisticFire,
    VelocityStreak,
    RibbonTrail,
    ElectricBeam,
    MeshOctahedron,
    SdfRing,
    SdfMagicCircle,
    SurfaceDecal,
    SpeedLineWedge,
}

/// Depth-read-only blending mode selected per emitter (§15).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum EmitterBlendMode {
    #[default]
    Alpha,
    Additive,
}

fn default_emitter_temp_k() -> f32 {
    2200.0
}

/// UE5 `Niagara Effect Type` — governs distance culling, instance budgets, and GPU Compute Sim bounds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NiagaraEffectType {
    pub name: String,
    pub max_active_instances: usize,
    pub max_cull_distance: f32,
    pub cull_when_not_rendered: bool,
    pub gpu_compute_sim: bool,
    pub fixed_bounds_min: Vec3,
    pub fixed_bounds_max: Vec3,
    pub scalability: ScalabilityTier,
}

impl Default for NiagaraEffectType {
    fn default() -> Self {
        Self {
            name: "ET_GameplayImpact".into(),
            max_active_instances: 16,
            max_cull_distance: 45.0,
            cull_when_not_rendered: true,
            gpu_compute_sim: true,
            fixed_bounds_min: Vec3::splat(-4.0),
            fixed_bounds_max: Vec3::splat(4.0),
            scalability: ScalabilityTier::High,
        }
    }
}

/// Modular `Niagara Emitter` definition with explicit UE5 stage settings & custom Module Scripts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NiagaraEmitterAsset {
    pub name: String,
    pub role: NiagaraEmitterRole,
    pub enabled: bool,
    pub spawn_rate: f32,
    pub burst_count: u32,
    pub max_particles: usize,
    pub lifetime: f32,
    pub initial_velocity: Vec3,
    pub velocity_spread: Vec3,
    pub gravity: Vec3,
    pub drag: f32,
    pub start_size: f32,
    pub end_size: f32,
    pub start_color: [f32; 4],
    pub end_color: [f32; 4],
    pub modules: Vec<NiagaraModuleScript>,
    pub data_interfaces: Vec<NiagaraDataInterface>,
    #[serde(default)]
    pub topology: EmitterRenderTopology,
    #[serde(default)]
    pub blend_mode: EmitterBlendMode,
    #[serde(default)]
    pub dynamic_light_intensity: f32,
    #[serde(default = "default_emitter_temp_k")]
    pub temperature_kelvin: f32,
}

impl Default for NiagaraEmitterAsset {
    fn default() -> Self {
        Self {
            name: "NE_DefaultEmitter".into(),
            role: NiagaraEmitterRole::CoreBurst,
            enabled: true,
            spawn_rate: 25.0,
            burst_count: 0,
            max_particles: 128,
            lifetime: 1.0,
            initial_velocity: Vec3::new(0.0, 1.5, 0.0),
            velocity_spread: Vec3::splat(0.5),
            gravity: Vec3::ZERO,
            drag: 0.4,
            start_size: 0.20,
            end_size: 0.04,
            start_color: [1.0, 0.75, 0.25, 0.95],
            end_color: [0.9, 0.25, 0.05, 0.0],
            modules: Vec::new(),
            data_interfaces: Vec::new(),
            topology: EmitterRenderTopology::BillboardSprite,
            blend_mode: EmitterBlendMode::Additive,
            dynamic_light_intensity: 0.0,
            temperature_kelvin: 2200.0,
        }
    }
}

/// Complete `Niagara System` asset combining multiple reusable emitters, User Params & Effect Type.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NiagaraSystemAsset {
    pub name: String,
    pub effect_type: NiagaraEffectType,
    pub default_params: NiagaraUserParams,
    pub emitters: Vec<NiagaraEmitterAsset>,
    pub looping: bool,
    pub duration: f32,
}

impl NiagaraSystemAsset {
    /// Preset: High-impact sparks + core flash + smoke (e.g. Metal / Bullet Impact).
    pub fn preset_metal_sparks() -> Self {
        Self {
            name: "NS_Impact_MetalSparks".into(),
            effect_type: NiagaraEffectType::default(),
            default_params: NiagaraUserParams {
                color: [1.0, 0.78, 0.28, 1.0],
                intensity: 1.4,
                ..Default::default()
            },
            looping: false,
            duration: 1.1,
            emitters: vec![
                NiagaraEmitterAsset {
                    name: "NE_CoreFlash".into(),
                    role: NiagaraEmitterRole::CoreBurst,
                    enabled: true,
                    spawn_rate: 0.0,
                    burst_count: 8,
                    max_particles: 32,
                    lifetime: 0.18,
                    initial_velocity: Vec3::new(0.0, 0.4, 0.0),
                    velocity_spread: Vec3::splat(0.5),
                    gravity: Vec3::ZERO,
                    drag: 2.0,
                    start_size: 0.28,
                    end_size: 0.02,
                    start_color: [1.0, 0.92, 0.65, 1.0],
                    end_color: [1.0, 0.45, 0.1, 0.0],
                    modules: vec![],
                    data_interfaces: vec![],
                    topology: EmitterRenderTopology::BillboardSprite,
                    blend_mode: EmitterBlendMode::Additive,
                    dynamic_light_intensity: 1.5,
                    temperature_kelvin: 2800.0,
                },
                NiagaraEmitterAsset {
                    name: "NE_SparksDebris".into(),
                    role: NiagaraEmitterRole::SparksDebris,
                    enabled: true,
                    spawn_rate: 0.0,
                    burst_count: 28,
                    max_particles: 128,
                    lifetime: 0.85,
                    initial_velocity: Vec3::new(0.0, 3.2, 0.0),
                    velocity_spread: Vec3::new(2.8, 1.8, 2.8),
                    gravity: Vec3::new(0.0, -9.81, 0.0),
                    drag: 0.35,
                    start_size: 0.07,
                    end_size: 0.01,
                    start_color: [1.0, 0.72, 0.22, 1.0],
                    end_color: [0.9, 0.25, 0.05, 0.0],
                    modules: vec![
                        NiagaraModuleScript::AlignToVelocity {
                            stretch_factor: 2.2,
                        },
                        NiagaraModuleScript::GroundCollisionBounce {
                            floor_y: 0.0,
                            restitution: 0.48,
                            export_to_bp: true,
                        },
                    ],
                    data_interfaces: vec![
                        NiagaraDataInterface::CollisionQuery {
                            channel: "WorldStatic".into(),
                        },
                        NiagaraDataInterface::ExportParticleDataToBP {
                            hook_name: "niagara.particle_collision".into(),
                            max_events_per_frame: 4,
                        },
                    ],
                    topology: EmitterRenderTopology::VelocityStreak,
                    blend_mode: EmitterBlendMode::Additive,
                    dynamic_light_intensity: 0.0,
                    temperature_kelvin: 2600.0,
                },
                NiagaraEmitterAsset {
                    name: "NE_SubUvSmoke".into(),
                    role: NiagaraEmitterRole::LightSubUvSmoke,
                    enabled: true,
                    spawn_rate: 0.0,
                    burst_count: 10,
                    max_particles: 48,
                    lifetime: 1.05,
                    initial_velocity: Vec3::new(0.0, 1.1, 0.0),
                    velocity_spread: Vec3::new(0.6, 0.4, 0.6),
                    gravity: Vec3::new(0.0, 0.35, 0.0),
                    drag: 1.2,
                    start_size: 0.18,
                    end_size: 0.55,
                    start_color: [0.42, 0.42, 0.45, 0.55],
                    end_color: [0.18, 0.18, 0.20, 0.0],
                    modules: vec![
                        NiagaraModuleScript::CurlNoiseTurbulence {
                            strength: 0.8,
                            frequency: 1.6,
                        },
                        NiagaraModuleScript::SubUvAnimation {
                            grid_cols: 4,
                            grid_rows: 4,
                            fps: 16.0,
                        },
                    ],
                    data_interfaces: vec![],
                    topology: EmitterRenderTopology::BillboardSprite,
                    blend_mode: EmitterBlendMode::Alpha,
                    dynamic_light_intensity: 0.0,
                    temperature_kelvin: 600.0,
                },
            ],
        }
    }

    /// Preset: Survival Horror Blood / Flesh impact burst.
    pub fn preset_blood_impact() -> Self {
        Self {
            name: "NS_Impact_BloodBurst".into(),
            effect_type: NiagaraEffectType::default(),
            default_params: NiagaraUserParams {
                color: [0.68, 0.04, 0.05, 0.95],
                intensity: 1.2,
                ..Default::default()
            },
            looping: false,
            duration: 0.9,
            emitters: vec![NiagaraEmitterAsset {
                name: "NE_BloodDroplets".into(),
                role: NiagaraEmitterRole::SparksDebris,
                enabled: true,
                spawn_rate: 0.0,
                burst_count: 24,
                max_particles: 96,
                lifetime: 0.65,
                initial_velocity: Vec3::new(0.0, 1.8, 0.0),
                velocity_spread: Vec3::new(2.0, 1.2, 2.0),
                gravity: Vec3::new(0.0, -9.81, 0.0),
                drag: 0.45,
                start_size: 0.09,
                end_size: 0.03,
                start_color: [0.72, 0.04, 0.05, 0.95],
                end_color: [0.28, 0.02, 0.02, 0.0],
                modules: vec![NiagaraModuleScript::GroundCollisionBounce {
                    floor_y: 0.0,
                    restitution: 0.12,
                    export_to_bp: true,
                }],
                data_interfaces: vec![NiagaraDataInterface::ExportParticleDataToBP {
                    hook_name: "niagara.blood_decal".into(),
                    max_events_per_frame: 3,
                }],
                ..Default::default()
            }],
        }
    }

    fn preset_material_impact(
        name: &str,
        color: [f32; 4],
        burst_count: u32,
        lifetime: f32,
        velocity: Vec3,
        spread: Vec3,
        gravity: Vec3,
        drag: f32,
        start_size: f32,
        end_size: f32,
    ) -> Self {
        Self {
            name: name.into(),
            effect_type: NiagaraEffectType::default(),
            default_params: NiagaraUserParams {
                color: [1.0; 4],
                intensity: 1.0,
                ..Default::default()
            },
            looping: false,
            duration: lifetime,
            emitters: vec![NiagaraEmitterAsset {
                name: format!("NE_{}", name.trim_start_matches("NS_Impact_")),
                role: NiagaraEmitterRole::SparksDebris,
                enabled: true,
                spawn_rate: 0.0,
                burst_count,
                max_particles: burst_count as usize * 4,
                lifetime,
                initial_velocity: velocity,
                velocity_spread: spread,
                gravity,
                drag,
                start_size,
                end_size,
                start_color: color,
                end_color: [color[0] * 0.55, color[1] * 0.55, color[2] * 0.55, 0.0],
                modules: vec![],
                data_interfaces: vec![],
                blend_mode: EmitterBlendMode::Alpha,
                ..Default::default()
            }],
        }
    }

    pub fn preset_wood_splinters() -> Self {
        Self::preset_material_impact(
            "NS_Impact_WoodSplinters",
            [0.58, 0.30, 0.12, 0.95],
            24,
            1.2,
            Vec3::new(0.0, 2.2, 0.0),
            Vec3::new(2.2, 1.8, 2.2),
            Vec3::new(0.0, -9.81, 0.0),
            0.3,
            0.075,
            0.018,
        )
    }

    pub fn preset_stone_dust() -> Self {
        Self::preset_material_impact(
            "NS_Impact_StoneDust",
            [0.62, 0.60, 0.56, 0.55],
            28,
            1.4,
            Vec3::new(0.0, 1.4, 0.0),
            Vec3::new(1.3, 0.8, 1.3),
            Vec3::new(0.0, 0.25, 0.0),
            1.25,
            0.08,
            0.42,
        )
    }

    pub fn preset_glass_shatter() -> Self {
        Self::preset_material_impact(
            "NS_Impact_GlassShatter",
            [0.68, 0.88, 1.0, 0.88],
            36,
            0.95,
            Vec3::new(0.0, 3.4, 0.0),
            Vec3::new(3.0, 2.0, 3.0),
            Vec3::new(0.0, -9.81, 0.0),
            0.18,
            0.045,
            0.008,
        )
    }

    pub fn preset_mud_spray() -> Self {
        Self::preset_material_impact(
            "NS_Impact_MudSpray",
            [0.34, 0.20, 0.09, 0.85],
            24,
            0.8,
            Vec3::new(0.0, 1.8, 0.0),
            Vec3::new(1.7, 1.2, 1.7),
            Vec3::new(0.0, -9.81, 0.0),
            0.7,
            0.08,
            0.025,
        )
    }

    pub fn preset_snow_puff() -> Self {
        Self::preset_material_impact(
            "NS_Impact_SnowPuff",
            [0.82, 0.90, 1.0, 0.82],
            26,
            1.25,
            Vec3::new(0.0, 1.3, 0.0),
            Vec3::new(1.4, 0.8, 1.4),
            Vec3::new(0.0, 0.45, 0.0),
            0.85,
            0.07,
            0.24,
        )
    }

    pub fn preset_water_splash() -> Self {
        Self::preset_material_impact(
            "NS_Impact_WaterSplash",
            [0.36, 0.72, 0.95, 0.78],
            32,
            0.9,
            Vec3::new(0.0, 2.4, 0.0),
            Vec3::new(2.0, 1.4, 2.0),
            Vec3::new(0.0, -9.81, 0.0),
            0.4,
            0.055,
            0.012,
        )
    }

    pub fn preset_soft_impact() -> Self {
        Self::preset_material_impact(
            "NS_Impact_SoftPuff",
            [0.72, 0.68, 0.62, 0.58],
            12,
            0.55,
            Vec3::new(0.0, 0.6, 0.0),
            Vec3::new(0.7, 0.45, 0.7),
            Vec3::new(0.0, 0.1, 0.0),
            1.4,
            0.12,
            0.28,
        )
    }

    pub fn preset_grass_chaff() -> Self {
        Self::preset_material_impact(
            "NS_Impact_GrassChaff",
            [0.28, 0.58, 0.18, 0.88],
            18,
            0.85,
            Vec3::new(0.0, 1.1, 0.0),
            Vec3::new(1.6, 0.9, 1.6),
            Vec3::new(0.0, -2.0, 0.0),
            0.65,
            0.06,
            0.018,
        )
    }

    /// Preset: Looping Elemental Fire with Curl Noise + Embers + Sub-UV Smoke.
    pub fn preset_elemental_fire() -> Self {
        Self {
            name: "NS_Elemental_Fire".into(),
            effect_type: NiagaraEffectType {
                name: "ET_AmbientLoop".into(),
                max_active_instances: 12,
                max_cull_distance: 60.0,
                ..Default::default()
            },
            default_params: NiagaraUserParams::default(),
            looping: true,
            duration: 2.0,
            emitters: vec![
                NiagaraEmitterAsset {
                    name: "NE_FlameCore".into(),
                    role: NiagaraEmitterRole::CoreBurst,
                    enabled: true,
                    spawn_rate: 38.0,
                    burst_count: 0,
                    max_particles: 180,
                    lifetime: 1.2,
                    initial_velocity: Vec3::new(0.0, 2.1, 0.0),
                    velocity_spread: Vec3::new(0.45, 0.35, 0.45),
                    gravity: Vec3::new(0.0, 0.5, 0.0),
                    drag: 0.3,
                    start_size: 0.24,
                    end_size: 0.03,
                    start_color: [1.0, 0.52, 0.10, 0.95],
                    end_color: [0.35, 0.06, 0.02, 0.0],
                    modules: vec![
                        NiagaraModuleScript::CurlNoiseTurbulence {
                            strength: 1.15,
                            frequency: 2.0,
                        },
                        NiagaraModuleScript::DistanceFade {
                            fade_start: 28.0,
                            fade_end: 50.0,
                        },
                    ],
                    data_interfaces: vec![],
                    topology: EmitterRenderTopology::RealisticFire,
                    blend_mode: EmitterBlendMode::Additive,
                    dynamic_light_intensity: 2.0,
                    temperature_kelvin: 2350.0,
                },
                NiagaraEmitterAsset {
                    name: "NE_RisingEmbers".into(),
                    role: NiagaraEmitterRole::SparksDebris,
                    enabled: true,
                    spawn_rate: 16.0,
                    burst_count: 0,
                    max_particles: 96,
                    lifetime: 1.8,
                    initial_velocity: Vec3::new(0.0, 2.6, 0.0),
                    velocity_spread: Vec3::new(0.9, 0.6, 0.9),
                    gravity: Vec3::new(0.0, 0.15, 0.0),
                    drag: 0.25,
                    start_size: 0.05,
                    end_size: 0.01,
                    start_color: [1.0, 0.82, 0.32, 1.0],
                    end_color: [1.0, 0.28, 0.04, 0.0],
                    modules: vec![NiagaraModuleScript::CurlNoiseTurbulence {
                        strength: 1.8,
                        frequency: 2.5,
                    }],
                    data_interfaces: vec![],
                    topology: EmitterRenderTopology::VelocityStreak,
                    blend_mode: EmitterBlendMode::Additive,
                    dynamic_light_intensity: 0.0,
                    temperature_kelvin: 1950.0,
                },
            ],
        }
    }

    /// Preset: Weapon / Melee Slash Ribbon Trail attached to Skeletal Mesh Socket.
    pub fn preset_weapon_ribbon_trail() -> Self {
        Self {
            name: "NS_Weapon_RibbonTrail".into(),
            effect_type: NiagaraEffectType::default(),
            default_params: NiagaraUserParams {
                color: [0.22, 0.72, 1.0, 0.92],
                intensity: 1.6,
                ..Default::default()
            },
            looping: true,
            duration: 0.6,
            emitters: vec![NiagaraEmitterAsset {
                name: "NE_ArcRibbon".into(),
                role: NiagaraEmitterRole::TrailsRibbon,
                enabled: true,
                spawn_rate: 60.0,
                burst_count: 0,
                max_particles: 120,
                lifetime: 0.32,
                initial_velocity: Vec3::ZERO,
                velocity_spread: Vec3::splat(0.15),
                gravity: Vec3::ZERO,
                drag: 1.5,
                start_size: 0.14,
                end_size: 0.01,
                start_color: [0.22, 0.72, 1.0, 0.92],
                end_color: [0.08, 0.25, 0.95, 0.0],
                modules: vec![NiagaraModuleScript::AlignToVelocity {
                    stretch_factor: 3.0,
                }],
                data_interfaces: vec![NiagaraDataInterface::SkeletalMeshSocket {
                    entity_name: "OwnerCharacter".into(),
                    socket_name: "RightHand".into(),
                }],
                topology: EmitterRenderTopology::RibbonTrail,
                blend_mode: EmitterBlendMode::Additive,
                ..Default::default()
            }],
        }
    }

    /// Preset: Realistic 4-Layer Cinematic Brazier Fire (White-Hot Core + Volumetric Flames + Spiraling Embers + Heat Smoke).
    pub fn preset_cinematic_brazier() -> Self {
        Self {
            name: "NS_Brazier_CinematicFire".into(),
            effect_type: NiagaraEffectType {
                name: "ET_CinematicHeroVFX".into(),
                max_active_instances: 8,
                max_cull_distance: 75.0,
                ..Default::default()
            },
            default_params: NiagaraUserParams {
                color: [1.0, 0.96, 0.90, 1.0],
                intensity: 1.35,
                radius: 0.42,
                spawn_rate_scale: 1.0,
                ..Default::default()
            },
            looping: true,
            duration: 3.0,
            emitters: vec![
                NiagaraEmitterAsset {
                    name: "NE_InnerWhiteHotCore".into(),
                    role: NiagaraEmitterRole::CoreBurst,
                    enabled: true,
                    spawn_rate: 42.0,
                    burst_count: 0,
                    max_particles: 120,
                    lifetime: 0.52,
                    initial_velocity: Vec3::new(0.0, 1.35, 0.0),
                    velocity_spread: Vec3::new(0.24, 0.25, 0.24),
                    gravity: Vec3::new(0.0, 0.65, 0.0),
                    drag: 0.45,
                    start_size: 0.26,
                    end_size: 0.05,
                    start_color: [1.0, 0.97, 0.80, 0.95],
                    end_color: [1.0, 0.65, 0.14, 0.0],
                    modules: vec![NiagaraModuleScript::CurlNoiseTurbulence {
                        strength: 0.65,
                        frequency: 2.6,
                    }],
                    data_interfaces: vec![],
                    topology: EmitterRenderTopology::RealisticFire,
                    blend_mode: EmitterBlendMode::Additive,
                    dynamic_light_intensity: 2.4,
                    temperature_kelvin: 3100.0,
                },
                NiagaraEmitterAsset {
                    name: "NE_VolumetricFlames".into(),
                    role: NiagaraEmitterRole::CoreBurst,
                    enabled: true,
                    spawn_rate: 72.0,
                    burst_count: 0,
                    max_particles: 220,
                    lifetime: 0.92,
                    initial_velocity: Vec3::new(0.0, 1.95, 0.0),
                    velocity_spread: Vec3::new(0.55, 0.45, 0.55),
                    gravity: Vec3::new(0.0, 0.85, 0.0),
                    drag: 0.52,
                    start_size: 0.36,
                    end_size: 0.09,
                    start_color: [1.0, 0.48, 0.08, 0.90],
                    end_color: [0.68, 0.08, 0.02, 0.0],
                    modules: vec![
                        NiagaraModuleScript::CurlNoiseTurbulence {
                            strength: 1.55,
                            frequency: 2.2,
                        },
                        NiagaraModuleScript::DistanceFade {
                            fade_start: 35.0,
                            fade_end: 65.0,
                        },
                    ],
                    data_interfaces: vec![],
                    topology: EmitterRenderTopology::RealisticFire,
                    blend_mode: EmitterBlendMode::Additive,
                    dynamic_light_intensity: 0.0,
                    temperature_kelvin: 2150.0,
                },
                NiagaraEmitterAsset {
                    name: "NE_SpiralingEmbers".into(),
                    role: NiagaraEmitterRole::SparksDebris,
                    enabled: true,
                    spawn_rate: 34.0,
                    burst_count: 0,
                    max_particles: 160,
                    lifetime: 1.75,
                    initial_velocity: Vec3::new(0.0, 2.55, 0.0),
                    velocity_spread: Vec3::new(1.15, 0.75, 1.15),
                    gravity: Vec3::new(0.0, 0.25, 0.0),
                    drag: 0.28,
                    start_size: 0.045,
                    end_size: 0.012,
                    start_color: [1.0, 0.85, 0.35, 1.0],
                    end_color: [1.0, 0.26, 0.04, 0.0],
                    modules: vec![
                        NiagaraModuleScript::CurlNoiseTurbulence {
                            strength: 2.4,
                            frequency: 2.8,
                        },
                        NiagaraModuleScript::AlignToVelocity {
                            stretch_factor: 2.6,
                        },
                        NiagaraModuleScript::GroundCollisionBounce {
                            floor_y: 0.0,
                            restitution: 0.4,
                            export_to_bp: true,
                        },
                    ],
                    data_interfaces: vec![NiagaraDataInterface::ExportParticleDataToBP {
                        hook_name: "niagara.ember_bounce".into(),
                        max_events_per_frame: 2,
                    }],
                    topology: EmitterRenderTopology::VelocityStreak,
                    blend_mode: EmitterBlendMode::Additive,
                    dynamic_light_intensity: 0.0,
                    temperature_kelvin: 1850.0,
                },
                NiagaraEmitterAsset {
                    name: "NE_SoftHeatSmoke".into(),
                    role: NiagaraEmitterRole::LightSubUvSmoke,
                    enabled: true,
                    spawn_rate: 22.0,
                    burst_count: 0,
                    max_particles: 110,
                    lifetime: 2.2,
                    initial_velocity: Vec3::new(0.0, 1.45, 0.0),
                    velocity_spread: Vec3::new(0.45, 0.30, 0.45),
                    gravity: Vec3::new(0.0, 0.30, 0.0),
                    drag: 0.65,
                    start_size: 0.28,
                    end_size: 0.78,
                    start_color: [0.24, 0.20, 0.18, 0.34],
                    end_color: [0.12, 0.12, 0.14, 0.0],
                    modules: vec![
                        NiagaraModuleScript::CurlNoiseTurbulence {
                            strength: 1.1,
                            frequency: 1.3,
                        },
                        NiagaraModuleScript::SubUvAnimation {
                            grid_cols: 4,
                            grid_rows: 4,
                            fps: 12.0,
                        },
                    ],
                    data_interfaces: vec![],
                    topology: EmitterRenderTopology::BillboardSprite,
                    blend_mode: EmitterBlendMode::Alpha,
                    dynamic_light_intensity: 0.0,
                    temperature_kelvin: 550.0,
                },
            ],
        }
    }

    /// Preset: Subtle suspended cave dust motes illuminated by a zenith sunbeam shaft.
    pub fn preset_cave_sunbeam_dust() -> Self {
        Self {
            name: "NS_Cave_SunbeamDust".into(),
            effect_type: NiagaraEffectType {
                name: "ET_AmbientDust".into(),
                max_active_instances: 6,
                max_cull_distance: 40.0,
                ..Default::default()
            },
            default_params: NiagaraUserParams {
                color: [1.0, 0.92, 0.76, 0.55],
                intensity: 1.1,
                radius: 2.2,
                spawn_rate_scale: 1.0,
                ..Default::default()
            },
            looping: true,
            duration: 6.0,
            emitters: vec![NiagaraEmitterAsset {
                name: "NE_FloatingDustMotes".into(),
                role: NiagaraEmitterRole::LightSubUvSmoke,
                enabled: true,
                spawn_rate: 18.0,
                burst_count: 0,
                max_particles: 120,
                lifetime: 4.5,
                initial_velocity: Vec3::new(0.0, -0.06, 0.0),
                velocity_spread: Vec3::new(0.14, 0.08, 0.14),
                gravity: Vec3::ZERO,
                drag: 0.8,
                start_size: 0.025,
                end_size: 0.015,
                start_color: [1.0, 0.94, 0.78, 0.55],
                end_color: [0.85, 0.80, 0.72, 0.0],
                modules: vec![
                    NiagaraModuleScript::CurlNoiseTurbulence {
                        strength: 0.22,
                        frequency: 0.8,
                    },
                    NiagaraModuleScript::DistanceFade {
                        fade_start: 18.0,
                        fade_end: 36.0,
                    },
                ],
                data_interfaces: vec![],
                ..Default::default()
            }],
        }
    }

    pub fn default_library() -> Vec<Self> {
        vec![
            Self::preset_cinematic_brazier(),
            Self::preset_cave_sunbeam_dust(),
            Self::preset_metal_sparks(),
            Self::preset_blood_impact(),
            Self::preset_wood_splinters(),
            Self::preset_stone_dust(),
            Self::preset_glass_shatter(),
            Self::preset_mud_spray(),
            Self::preset_snow_puff(),
            Self::preset_water_splash(),
            Self::preset_soft_impact(),
            Self::preset_grass_chaff(),
            Self::preset_elemental_fire(),
            Self::preset_weapon_ribbon_trail(),
        ]
    }
}

/// UE5 Primary Data Asset (`PDA_VFXProfile`) entry mapping a gameplay event or surface to a Niagara System.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VfxProfileEntry {
    pub system_name: String,
    pub scale: f32,
    pub intensity: f32,
    pub color_override: Option<[f32; 4]>,
    pub audio_surface_hook: Option<String>,
}

/// UE5 Data Table (`DT_SurfaceVFX`) mapping `PhysicalSurfaceType` -> `VfxProfileEntry`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SurfaceVfxTable {
    pub rows: HashMap<String, VfxProfileEntry>,
}

impl Default for SurfaceVfxTable {
    fn default() -> Self {
        let mut rows = HashMap::new();
        rows.insert(
            "Metal".into(),
            VfxProfileEntry {
                system_name: "NS_Impact_MetalSparks".into(),
                scale: 1.0,
                intensity: 1.4,
                color_override: Some([1.0, 0.80, 0.30, 1.0]),
                audio_surface_hook: Some("metal".into()),
            },
        );
        rows.insert(
            "Flesh".into(),
            VfxProfileEntry {
                system_name: "NS_Impact_BloodBurst".into(),
                scale: 1.0,
                intensity: 1.2,
                color_override: Some([0.72, 0.04, 0.05, 0.95]),
                audio_surface_hook: Some("flesh".into()),
            },
        );
        rows.insert(
            "Wood".into(),
            VfxProfileEntry {
                system_name: "NS_Impact_WoodSplinters".into(),
                scale: 0.85,
                intensity: 0.9,
                color_override: Some([0.65, 0.45, 0.24, 0.9]),
                audio_surface_hook: Some("wood".into()),
            },
        );
        rows.insert(
            "Rock".into(),
            VfxProfileEntry {
                system_name: "NS_Impact_StoneDust".into(),
                scale: 1.1,
                intensity: 1.0,
                color_override: Some([0.62, 0.60, 0.56, 0.9]),
                audio_surface_hook: Some("rock".into()),
            },
        );
        rows.insert(
            "Glass".into(),
            VfxProfileEntry {
                system_name: "NS_Impact_GlassShatter".into(),
                scale: 1.15,
                intensity: 1.3,
                color_override: Some([0.75, 0.92, 1.0, 0.9]),
                audio_surface_hook: Some("glass".into()),
            },
        );
        rows.insert(
            "Mud".into(),
            VfxProfileEntry {
                system_name: "NS_Impact_MudSpray".into(),
                scale: 1.0,
                intensity: 1.0,
                color_override: Some([0.75, 0.55, 0.34, 0.9]),
                audio_surface_hook: Some("mud".into()),
            },
        );
        rows.insert(
            "Snow".into(),
            VfxProfileEntry {
                system_name: "NS_Impact_SnowPuff".into(),
                scale: 1.0,
                intensity: 0.9,
                color_override: Some([0.9, 0.96, 1.0, 0.9]),
                audio_surface_hook: Some("snow".into()),
            },
        );
        rows.insert(
            "Water".into(),
            VfxProfileEntry {
                system_name: "NS_Impact_WaterSplash".into(),
                scale: 1.1,
                intensity: 1.1,
                color_override: Some([0.55, 0.82, 1.0, 0.82]),
                audio_surface_hook: Some("water".into()),
            },
        );
        rows.insert(
            "Soft".into(),
            VfxProfileEntry {
                system_name: "NS_Impact_SoftPuff".into(),
                scale: 0.8,
                intensity: 0.75,
                color_override: Some([0.92, 0.88, 0.82, 0.72]),
                audio_surface_hook: Some("soft".into()),
            },
        );
        rows.insert(
            "Grass".into(),
            VfxProfileEntry {
                system_name: "NS_Impact_GrassChaff".into(),
                scale: 0.9,
                intensity: 0.9,
                color_override: Some([0.76, 0.96, 0.60, 0.9]),
                audio_surface_hook: Some("grass".into()),
            },
        );
        Self { rows }
    }
}

impl SurfaceVfxTable {
    pub fn lookup(&self, surface: PhysicalSurfaceType) -> Option<&VfxProfileEntry> {
        let key = format!("{:?}", surface);
        self.rows
            .get(&key)
            .or_else(|| self.rows.get(fallback_surface_key(surface)?))
    }
}

fn fallback_surface_key(surface: PhysicalSurfaceType) -> Option<&'static str> {
    use PhysicalSurfaceType::*;
    Some(match surface {
        Metal | Iron | Copper | Aluminum | StructuralSteel | HighStrengthSteel => "Metal",
        Wood | WoodLight | WoodHard | Paper | Cardboard => "Wood",
        Plastic | SoftPlastic | Rubber | TireRubber | Fabric | Leather | FoamPadding
        | Polycarbonate | CarbonFiber | Fiberglass => "Soft",
        Dirt | Sand | Gravel | Asphalt | AsphaltWet | Rock | Concrete | ReinforcedConcrete
        | Brick | Stone | Marble | Tuff => "Rock",
        Glass | TemperedGlass | LaminatedGlass | Ceramic | Ice => "Glass",
        Flesh => "Flesh",
        Fluid | Water => "Water",
        Mud => "Mud",
        Snow => "Snow",
        Grass => "Grass",
        Custom => return None,
    })
}

/// Payload transmitted via `BPI_SurfaceReaction` / `BPI_VFXReceiver` without tight coupling.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VfxImpactEvent {
    pub surface: PhysicalSurfaceType,
    pub location: Vec3,
    pub normal: Vec3,
    pub intensity: f32,
}

/// Particle collision event exported from Niagara back to Blueprints (`Export Particle Data to BP`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportedParticleEvent {
    pub hook_name: String,
    pub system_name: String,
    pub position: Vec3,
    pub velocity: Vec3,
}

/// Custom Animation Notifies (`AN_TriggerNiagaraVFX` & `ANS_TrailNiagaraVFX`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum AnimNotifyVfx {
    TriggerOneShot {
        notify_time: f32,
        system_name: String,
        socket_name: String,
        scale: f32,
    },
    TrailState {
        start_time: f32,
        end_time: f32,
        system_name: String,
        socket_name: String,
    },
}
