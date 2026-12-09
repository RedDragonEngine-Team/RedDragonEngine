//! Complete 115+ Production VFX Preset Library, Simple-Mode Semantic Controls,
//! Multi-Phase Cinematic Effect Composition (§9) & Property-Driven Surface Interaction Profiles (§12)
//! (`engine_render::niagara::preset_catalog`, §5, §6, §7, §8, §9, §12).

use crate::niagara::assets::{
    EmitterBlendMode, EmitterRenderTopology, NiagaraEffectType, NiagaraEmitterAsset,
    NiagaraEmitterRole, NiagaraModuleScript, NiagaraSystemAsset, NiagaraUserParams,
    ScalabilityTier, VfxProfileEntry,
};
use crate::niagara::budget::VfxPriority;
use crate::niagara::soa_sim::blackbody_temperature_rgb;
use engine_core::material::PhysicalSurfaceProperties;
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The 8 official VFX library categories mandated by §6.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum VfxPresetCategory {
    FireCombustion,
    WaterLiquids,
    Electricity,
    SmokeAtmosphere,
    ImpactsDestruction,
    AnimeEnergy,
    Environmental,
    GameplayFeedback,
}

impl VfxPresetCategory {
    pub const ALL: [Self; 8] = [
        Self::FireCombustion,
        Self::WaterLiquids,
        Self::Electricity,
        Self::SmokeAtmosphere,
        Self::ImpactsDestruction,
        Self::AnimeEnergy,
        Self::Environmental,
        Self::GameplayFeedback,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::FireCombustion => "Fuoco & Combustione",
            Self::WaterLiquids => "Acqua & Liquidi",
            Self::Electricity => "Elettricità",
            Self::SmokeAtmosphere => "Fumo & Atmosfera",
            Self::ImpactsDestruction => "Impatti & Distruzione",
            Self::AnimeEnergy => "Energia & Anime",
            Self::Environmental => "Effetti Ambientali",
            Self::GameplayFeedback => "Gameplay & Status",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VfxVisualStyle {
    Realistic,
    StylizedAnime,
    HybridCinematic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VfxCostRating {
    Featherweight, // < 0.08 ms GPU
    Balanced,      // ~ 0.15 - 0.35 ms GPU
    HeroCinematic, // ~ 0.45 - 1.10 ms GPU
}

/// Metadata card for browsing, filtering, previewing, and profiling every preset in the Editor (§6).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VfxPresetDescriptor {
    pub id: String,
    pub display_name: String,
    pub category: VfxPresetCategory,
    pub style: VfxVisualStyle,
    pub cost: VfxCostRating,
    pub estimated_gpu_ms: f32,
    pub priority: VfxPriority,
    pub destination: &'static str,
    pub description: String,
    pub accent_rgba: [f32; 4],
}

/// Intuitive Simple Mode controls (§5) operating directly on any `NiagaraSystemAsset`
/// without creating a duplicate effect representation!
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SimpleModeControls {
    pub size: f32,
    pub intensity: f32,
    pub color: [f32; 4],
    pub temperature_kelvin: f32,
    pub smoke_amount: f32,
    pub spark_amount: f32,
    pub turbulence: f32,
    pub wind_direction: Vec3,
    pub duration_s: f32,
    pub quality: ScalabilityTier,
    pub dynamic_lighting: bool,
    pub propagation_factor: f32,
}

impl Default for SimpleModeControls {
    fn default() -> Self {
        Self {
            size: 1.0,
            intensity: 1.2,
            color: [1.0, 0.62, 0.18, 1.0],
            temperature_kelvin: 2300.0,
            smoke_amount: 1.0,
            spark_amount: 1.0,
            turbulence: 1.0,
            wind_direction: Vec3::new(0.4, 0.0, 0.1),
            duration_s: 2.0,
            quality: ScalabilityTier::High,
            dynamic_lighting: true,
            propagation_factor: 0.0,
        }
    }
}

impl SimpleModeControls {
    /// Applies intuitive Simple Mode semantic sliders directly onto the canonical `NiagaraSystemAsset` (§5)!
    pub fn apply_to_system(&self, sys: &mut NiagaraSystemAsset) {
        sys.duration = self.duration_s.clamp(0.1, 30.0);
        sys.effect_type.scalability = self.quality;
        sys.default_params.intensity = self.intensity.clamp(0.05, 10.0);
        sys.default_params.radius = (0.35 * self.size).clamp(0.02, 25.0);
        let bb = blackbody_temperature_rgb(self.temperature_kelvin);
        sys.default_params.color = [
            (self.color[0] * 0.65 + bb[0] * 0.35).clamp(0.0, 2.0),
            (self.color[1] * 0.65 + bb[1] * 0.35).clamp(0.0, 2.0),
            (self.color[2] * 0.65 + bb[2] * 0.35).clamp(0.0, 2.0),
            self.color[3],
        ];
        sys.default_params
            .custom_floats
            .insert("Propagation".into(), self.propagation_factor.clamp(0.0, 1.0));

        for em in &mut sys.emitters {
            em.start_size = (em.start_size * self.size.clamp(0.2, 4.0)).clamp(0.005, 12.0);
            em.temperature_kelvin = self.temperature_kelvin;
            match em.role {
                NiagaraEmitterRole::LightSubUvSmoke => {
                    em.enabled = self.smoke_amount > 0.02;
                    em.spawn_rate = (em.spawn_rate * self.smoke_amount).clamp(0.0, 1200.0);
                }
                NiagaraEmitterRole::SparksDebris => {
                    em.enabled = self.spark_amount > 0.02;
                    em.spawn_rate = (em.spawn_rate * self.spark_amount).clamp(0.0, 1500.0);
                    em.burst_count = ((em.burst_count as f32) * self.spark_amount).round() as u32;
                }
                NiagaraEmitterRole::CoreBurst => {
                    em.dynamic_light_intensity = if self.dynamic_lighting {
                        self.intensity * 2.2
                    } else {
                        0.0
                    };
                }
                _ => {}
            }
            em.initial_velocity.x = self.wind_direction.x * 0.65;
            em.initial_velocity.z = self.wind_direction.z * 0.65;
            for m in &mut em.modules {
                if let NiagaraModuleScript::CurlNoiseTurbulence { strength, .. } = m {
                    *strength = (*strength * self.turbulence).clamp(0.0, 15.0);
                }
            }
        }
    }
}

// ============================================================================
// MULTI-PHASE EFFECT COMPOSITION TIMELINE (§9)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VfxCompositionStage {
    pub stage_name: String,
    pub start_time_s: f32,
    pub duration_s: f32,
    pub system_id: String,
    pub scale: f32,
    pub intensity: f32,
    pub audio_cue: Option<String>,
    pub camera_shake: f32,
    pub hitstop_s: f32,
}

/// Synchronized multi-subsystem effect sequence (e.g. Cinematic Energy Attack:
/// Prep -> Charge -> Inward Pull -> Aura -> Electric Arcs -> Beam Release -> Shockwave -> Explosion -> Smoke §9).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VfxEffectComposition {
    pub id: String,
    pub display_name: String,
    pub total_duration_s: f32,
    pub stages: Vec<VfxCompositionStage>,
}

impl VfxEffectComposition {
    /// Canonical 8-phase Cinematic Anime Energy Attack composition (§9) reusing existing library presets!
    pub fn preset_cinematic_energy_blast() -> Self {
        Self {
            id: "COMP_CinematicEnergyBlast".into(),
            display_name: "Attacco Energetico Cinematografico Multifase".into(),
            total_duration_s: 3.6,
            stages: vec![
                VfxCompositionStage {
                    stage_name: "1. Preparazione & Cerchio Energetico".into(),
                    start_time_s: 0.0,
                    duration_s: 0.8,
                    system_id: "NS_Anime_MagicCircle".into(),
                    scale: 1.4,
                    intensity: 1.5,
                    audio_cue: Some("vfx.energy_prep".into()),
                    camera_shake: 0.04,
                    hitstop_s: 0.0,
                },
                VfxCompositionStage {
                    stage_name: "2. Accumulo & Attrazione Particelle".into(),
                    start_time_s: 0.25,
                    duration_s: 1.1,
                    system_id: "NS_Anime_EnergyCharge".into(),
                    scale: 1.2,
                    intensity: 1.8,
                    audio_cue: Some("vfx.energy_charge".into()),
                    camera_shake: 0.08,
                    hitstop_s: 0.0,
                },
                VfxCompositionStage {
                    stage_name: "3. Aura Crescente & Scariche Elettriche".into(),
                    start_time_s: 0.65,
                    duration_s: 1.2,
                    system_id: "NS_Anime_ElectricAura".into(),
                    scale: 1.3,
                    intensity: 2.0,
                    audio_cue: Some("vfx.electric_arc".into()),
                    camera_shake: 0.12,
                    hitstop_s: 0.0,
                },
                VfxCompositionStage {
                    stage_name: "4. Rilascio Raggio & Onda d'Urto".into(),
                    start_time_s: 1.45,
                    duration_s: 0.9,
                    system_id: "NS_Anime_EnergyBeam".into(),
                    scale: 1.6,
                    intensity: 2.6,
                    audio_cue: Some("vfx.beam_release".into()),
                    camera_shake: 0.28,
                    hitstop_s: 0.045,
                },
                VfxCompositionStage {
                    stage_name: "5. Onda d'Urto Espansiva".into(),
                    start_time_s: 1.48,
                    duration_s: 0.6,
                    system_id: "NS_Hit_Shockwave".into(),
                    scale: 2.0,
                    intensity: 2.2,
                    audio_cue: None,
                    camera_shake: 0.18,
                    hitstop_s: 0.0,
                },
                VfxCompositionStage {
                    stage_name: "6. Impatto, Esplosione & Detriti".into(),
                    start_time_s: 2.15,
                    duration_s: 0.9,
                    system_id: "NS_Anime_StylizedExplosion".into(),
                    scale: 1.8,
                    intensity: 2.5,
                    audio_cue: Some("vfx.explosion_impact".into()),
                    camera_shake: 0.35,
                    hitstop_s: 0.065,
                },
                VfxCompositionStage {
                    stage_name: "7. Fumo Residuo & Polvere".into(),
                    start_time_s: 2.40,
                    duration_s: 1.2,
                    system_id: "NS_Smoke_FirePlume".into(),
                    scale: 1.4,
                    intensity: 1.0,
                    audio_cue: Some("vfx.dissipation".into()),
                    camera_shake: 0.0,
                    hitstop_s: 0.0,
                },
            ],
        }
    }

    /// Evaluates which stages trigger within `[prev_time_s, curr_time_s)`.
    pub fn triggered_stages(&self, prev_time_s: f32, curr_time_s: f32) -> Vec<&VfxCompositionStage> {
        self.stages
            .iter()
            .filter(|s| s.start_time_s >= prev_time_s && s.start_time_s < curr_time_s)
            .collect()
    }
}

// ============================================================================
// PROPERTY-DRIVEN PHYSICAL SURFACE VFX RESPONSE RESOLVER (§12 — ZERO NAME SWITCHES!)
// ============================================================================

/// The 9 physical surface interaction triggers mandated by §12.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SurfaceInteractionKind {
    Impact,
    Friction,
    Combustion,
    Fracture,
    Perforation,
    Temperature,
    Electricity,
    Water,
    Explosion,
}

/// Data-driven resolver mapping continuous `PhysicalMaterialProps` (`conductivity`, `flammability`,
/// `viscosity`, `wetness`, `penetration_resistance`, `density_kg_m3`) -> VFX response without
/// ANY hardcoded switches on material names (§12)!
pub fn resolve_surface_vfx_by_properties(
    props: &PhysicalSurfaceProperties,
    interaction: SurfaceInteractionKind,
    intensity: f32,
) -> VfxProfileEntry {
    let scale = intensity.clamp(0.4, 2.8);
    match interaction {
        SurfaceInteractionKind::Combustion | SurfaceInteractionKind::Temperature => {
            if props.flammability > 0.45 {
                VfxProfileEntry {
                    system_name: "NS_Fire_WoodBurning".into(),
                    scale,
                    intensity: 1.2 + props.flammability,
                    color_override: None,
                    audio_surface_hook: Some(props.acoustic_tag.clone()),
                }
            } else if props.wetness > 0.5 || props.viscosity > 0.2 {
                VfxProfileEntry {
                    system_name: "NS_Water_Steam".into(),
                    scale,
                    intensity: 1.0,
                    color_override: None,
                    audio_surface_hook: Some("water".into()),
                }
            } else {
                VfxProfileEntry {
                    system_name: "NS_Smoke_Light".into(),
                    scale: scale * 0.8,
                    intensity: 0.85,
                    color_override: None,
                    audio_surface_hook: Some(props.acoustic_tag.clone()),
                }
            }
        }
        SurfaceInteractionKind::Electricity => {
            let sys = if props.conductivity > 0.55 {
                "NS_Elec_Arc"
            } else {
                "NS_Elec_SurfaceCrawl"
            };
            VfxProfileEntry {
                system_name: sys.into(),
                scale,
                intensity: 1.1 + props.conductivity,
                color_override: None,
                audio_surface_hook: Some("electric".into()),
            }
        }
        SurfaceInteractionKind::Water => VfxProfileEntry {
            system_name: if props.viscosity > 0.0005 || props.wetness > 0.7 || props.penetration_resistance < 0.08 {
                "NS_Water_Splash".into()
            } else {
                "NS_Water_Droplets".into()
            },
            scale,
            intensity: 1.1,
            color_override: None,
            audio_surface_hook: Some("water".into()),
        },
        SurfaceInteractionKind::Friction => {
            let sys = if props.conductivity > 0.6 && props.density_kg_m3 > 4000.0 {
                "NS_Debris_MetalSparks"
            } else if props.friction > 0.65 && props.density_kg_m3 < 1500.0 {
                "NS_Env_TireSmoke"
            } else {
                "NS_Env_RoadDust"
            };
            VfxProfileEntry {
                system_name: sys.into(),
                scale,
                intensity: 1.0,
                color_override: None,
                audio_surface_hook: Some(props.acoustic_tag.clone()),
            }
        }
        SurfaceInteractionKind::Explosion => VfxProfileEntry {
            system_name: if props.flammability > 0.5 {
                "NS_Fire_IncendiaryBlast".into()
            } else if props.viscosity > 0.05 && props.density_kg_m3 <= 1200.0 && props.wetness > 0.8 {
                "NS_Water_SurfaceImpact".into()
            } else {
                "NS_Hit_Explosion".into()
            },
            scale: scale * 1.25,
            intensity: 1.6,
            color_override: None,
            audio_surface_hook: Some(props.acoustic_tag.clone()),
        },
        SurfaceInteractionKind::Impact
        | SurfaceInteractionKind::Fracture
        | SurfaceInteractionKind::Perforation => {
            let sys = if (props.viscosity > 0.0005 && props.penetration_resistance < 0.12) || props.wetness > 0.75 {
                "NS_Water_Splash"
            } else if props.conductivity > 0.65 && props.density_kg_m3 > 4500.0 {
                "NS_Debris_MetalSparks"
            } else if props.flammability > 0.35 {
                "NS_Debris_WoodSplinters"
            } else if props.restitution > 0.55 && props.penetration_resistance < 0.45 {
                "NS_Debris_GlassShards"
            } else if props.density_kg_m3 > 1800.0 {
                "NS_Debris_Concrete"
            } else {
                "NS_Smoke_Dust"
            };
            VfxProfileEntry {
                system_name: sys.into(),
                scale,
                intensity: 1.15,
                color_override: None,
                audio_surface_hook: Some(props.acoustic_tag.clone()),
            }
        }
    }
}

// ============================================================================
// BUILDER FOR ALL 115 PRODUCTION MULTI-EMITTER PRESETS (§6, §7, §8)
// ============================================================================

#[allow(clippy::too_many_arguments)]
fn build_fire_preset(
    id: &str,
    title: &str,
    desc: &str,
    flame_rate: f32,
    flame_size: f32,
    up_vel: f32,
    temp_k: f32,
    tint: [f32; 4],
    smoke_rate: f32,
    spark_rate: f32,
    looping: bool,
    light_int: f32,
) -> (VfxPresetDescriptor, NiagaraSystemAsset) {
    let bb = blackbody_temperature_rgb(temp_k);
    let c_start = [
        (bb[0] * tint[0]).clamp(0.0, 1.5),
        (bb[1] * tint[1]).clamp(0.0, 1.5),
        (bb[2] * tint[2]).clamp(0.0, 1.5),
        tint[3],
    ];
    let c_end = [c_start[0] * 0.45, c_start[1] * 0.18, c_start[2] * 0.12, 0.0];
    let mut emitters = vec![NiagaraEmitterAsset {
        name: "NE_ThermalFlameCore".into(),
        role: NiagaraEmitterRole::CoreBurst,
        enabled: true,
        spawn_rate: if looping { flame_rate } else { 0.0 },
        burst_count: if looping { 0 } else { (flame_rate * 0.8) as u32 + 18 },
        max_particles: (flame_rate as usize * 3).clamp(48, 2048),
        lifetime: (0.65 + flame_size * 0.6).clamp(0.35, 2.2),
        initial_velocity: Vec3::new(0.0, up_vel, 0.0),
        velocity_spread: Vec3::new(flame_size * 0.55, up_vel * 0.25, flame_size * 0.55),
        gravity: Vec3::new(0.0, 1.15, 0.0),
        drag: 0.45,
        start_size: flame_size,
        end_size: flame_size * 0.22,
        start_color: c_start,
        end_color: c_end,
        modules: vec![NiagaraModuleScript::CurlNoiseTurbulence {
            strength: 1.45,
            frequency: 2.2,
        }],
        data_interfaces: vec![],
        topology: EmitterRenderTopology::RealisticFire,
        blend_mode: EmitterBlendMode::Additive,
        dynamic_light_intensity: light_int,
        temperature_kelvin: temp_k,
    }];
    if spark_rate > 0.5 {
        emitters.push(NiagaraEmitterAsset {
            name: "NE_RisingEmbers".into(),
            role: NiagaraEmitterRole::SparksDebris,
            enabled: true,
            spawn_rate: if looping { spark_rate } else { 0.0 },
            burst_count: if looping { 0 } else { spark_rate as u32 + 16 },
            max_particles: (spark_rate as usize * 3).clamp(32, 1024),
            lifetime: 1.35,
            initial_velocity: Vec3::new(0.0, up_vel * 1.45, 0.0),
            velocity_spread: Vec3::new(1.2, 0.9, 1.2) * flame_size.max(0.35),
            gravity: Vec3::new(0.0, -2.4, 0.0),
            drag: 0.25,
            start_size: (flame_size * 0.14).clamp(0.015, 0.09),
            end_size: 0.008,
            start_color: [1.0, 0.86, 0.38, 1.0],
            end_color: [0.95, 0.22, 0.04, 0.0],
            modules: vec![
                NiagaraModuleScript::CurlNoiseTurbulence {
                    strength: 2.4,
                    frequency: 3.1,
                },
                NiagaraModuleScript::AlignToVelocity { stretch_factor: 2.5 },
            ],
            data_interfaces: vec![],
            topology: EmitterRenderTopology::VelocityStreak,
            blend_mode: EmitterBlendMode::Additive,
            dynamic_light_intensity: 0.0,
            temperature_kelvin: 1900.0,
        });
    }
    if smoke_rate > 0.5 {
        emitters.push(NiagaraEmitterAsset {
            name: "NE_BuoyantSmokePlume".into(),
            role: NiagaraEmitterRole::LightSubUvSmoke,
            enabled: true,
            spawn_rate: if looping { smoke_rate } else { 0.0 },
            burst_count: if looping { 0 } else { (smoke_rate * 0.7) as u32 + 10 },
            max_particles: (smoke_rate as usize * 4).clamp(32, 1024),
            lifetime: 2.4,
            initial_velocity: Vec3::new(0.0, up_vel * 0.78, 0.0),
            velocity_spread: Vec3::new(0.4, 0.25, 0.4) * flame_size.max(0.3),
            gravity: Vec3::new(0.0, 0.35, 0.0),
            drag: 0.75,
            start_size: flame_size * 0.75,
            end_size: flame_size * 2.1,
            start_color: [0.18, 0.16, 0.16, 0.42],
            end_color: [0.09, 0.09, 0.11, 0.0],
            modules: vec![NiagaraModuleScript::CurlNoiseTurbulence {
                strength: 1.0,
                frequency: 1.2,
            }],
            data_interfaces: vec![],
            topology: EmitterRenderTopology::BillboardSprite,
            blend_mode: EmitterBlendMode::Alpha,
            dynamic_light_intensity: 0.0,
            temperature_kelvin: 580.0,
        });
    }

    let cost = if flame_rate + smoke_rate > 110.0 {
        VfxCostRating::HeroCinematic
    } else if flame_rate > 35.0 {
        VfxCostRating::Balanced
    } else {
        VfxCostRating::Featherweight
    };
    let desc_card = VfxPresetDescriptor {
        id: id.into(),
        display_name: title.into(),
        category: VfxPresetCategory::FireCombustion,
        style: VfxVisualStyle::Realistic,
        cost,
        estimated_gpu_ms: 0.06 + (flame_rate + smoke_rate) * 0.0022,
        priority: VfxPriority::Near,
        destination: "Environment / Combat",
        description: desc.into(),
        accent_rgba: c_start,
    };
    let sys = NiagaraSystemAsset {
        name: id.into(),
        effect_type: NiagaraEffectType {
            name: "ET_FireCombustion".into(),
            max_active_instances: 24,
            max_cull_distance: 85.0,
            ..Default::default()
        },
        default_params: NiagaraUserParams {
            color: [1.0, 1.0, 1.0, 1.0],
            intensity: 1.3,
            radius: flame_size.max(0.15),
            spawn_rate_scale: 1.0,
            ..Default::default()
        },
        emitters,
        looping,
        duration: if looping { 4.0 } else { 1.6 },
    };
    (desc_card, sys)
}

#[allow(clippy::too_many_arguments)]
fn build_general_preset(
    id: &str,
    title: &str,
    cat: VfxPresetCategory,
    style: VfxVisualStyle,
    prio: VfxPriority,
    dest: &'static str,
    desc: &str,
    topology: EmitterRenderTopology,
    blend: EmitterBlendMode,
    looping: bool,
    rate: f32,
    burst: u32,
    lifetime: f32,
    vel: Vec3,
    spread: Vec3,
    grav_y: f32,
    s0: f32,
    s1: f32,
    c0: [f32; 4],
    c1: [f32; 4],
    curl: f32,
    bounce: bool,
    light_int: f32,
) -> (VfxPresetDescriptor, NiagaraSystemAsset) {
    let mut modules = Vec::new();
    if curl > 0.05 {
        modules.push(NiagaraModuleScript::CurlNoiseTurbulence {
            strength: curl,
            frequency: 2.0,
        });
    }
    if matches!(topology, EmitterRenderTopology::VelocityStreak) {
        modules.push(NiagaraModuleScript::AlignToVelocity { stretch_factor: 2.6 });
    }
    if bounce {
        modules.push(NiagaraModuleScript::GroundCollisionBounce {
            floor_y: 0.0,
            restitution: 0.42,
            export_to_bp: false,
        });
    }
    let mut emitters = vec![NiagaraEmitterAsset {
        name: "NE_PrimaryCore".into(),
        role: match topology {
            EmitterRenderTopology::RibbonTrail => NiagaraEmitterRole::TrailsRibbon,
            EmitterRenderTopology::BillboardSprite if blend == EmitterBlendMode::Alpha => {
                NiagaraEmitterRole::LightSubUvSmoke
            }
            EmitterRenderTopology::VelocityStreak | EmitterRenderTopology::MeshOctahedron => {
                NiagaraEmitterRole::SparksDebris
            }
            _ => NiagaraEmitterRole::CoreBurst,
        },
        enabled: true,
        spawn_rate: rate,
        burst_count: burst,
        max_particles: ((rate * lifetime * 2.0) as usize + burst as usize * 2).clamp(32, 4096),
        lifetime,
        initial_velocity: vel,
        velocity_spread: spread,
        gravity: Vec3::new(0.0, grav_y, 0.0),
        drag: 0.42,
        start_size: s0,
        end_size: s1,
        start_color: c0,
        end_color: c1,
        modules,
        data_interfaces: vec![],
        topology,
        blend_mode: blend,
        dynamic_light_intensity: light_int,
        temperature_kelvin: 2200.0,
    }];

    // Add an automatic secondary accent emitter (shockwave flash / subtle mist / sparks) on hero combat & anime presets!
    if matches!(cat, VfxPresetCategory::AnimeEnergy | VfxPresetCategory::ImpactsDestruction) && (burst >= 20 || rate >= 60.0) {
        emitters.push(NiagaraEmitterAsset {
            name: "NE_SecondaryShockAccent".into(),
            role: NiagaraEmitterRole::SparksDebris,
            enabled: true,
            spawn_rate: if looping { (rate * 0.35).max(12.0) } else { 0.0 },
            burst_count: if looping { 0 } else { (burst / 2).max(10) },
            max_particles: 256,
            lifetime: (lifetime * 0.75).max(0.25),
            initial_velocity: Vec3::new(0.0, 2.2, 0.0),
            velocity_spread: spread * 1.35 + Vec3::splat(0.8),
            gravity: Vec3::new(0.0, grav_y * 0.5, 0.0),
            drag: 0.35,
            start_size: (s0 * 0.28).clamp(0.02, 0.16),
            end_size: 0.008,
            start_color: [1.0, 0.95, 0.80, 1.0],
            end_color: [c0[0], c0[1], c0[2], 0.0],
            modules: vec![NiagaraModuleScript::AlignToVelocity { stretch_factor: 2.4 }],
            data_interfaces: vec![],
            topology: EmitterRenderTopology::VelocityStreak,
            blend_mode: EmitterBlendMode::Additive,
            dynamic_light_intensity: 0.0,
            temperature_kelvin: 2800.0,
        });
    }

    let load = rate + burst as f32 * 1.5;
    let cost = if load > 160.0 {
        VfxCostRating::HeroCinematic
    } else if load > 45.0 {
        VfxCostRating::Balanced
    } else {
        VfxCostRating::Featherweight
    };
    let desc_card = VfxPresetDescriptor {
        id: id.into(),
        display_name: title.into(),
        category: cat,
        style,
        cost,
        estimated_gpu_ms: (0.05 + load * 0.0018).clamp(0.04, 1.15),
        priority: prio,
        destination: dest,
        description: desc.into(),
        accent_rgba: c0,
    };
    let sys = NiagaraSystemAsset {
        name: id.into(),
        effect_type: NiagaraEffectType {
            name: format!("ET_{:?}", cat),
            max_active_instances: 24,
            max_cull_distance: 110.0,
            ..Default::default()
        },
        default_params: NiagaraUserParams {
            color: [1.0; 4],
            intensity: 1.25,
            radius: s0.max(0.25),
            spawn_rate_scale: 1.0,
            ..Default::default()
        },
        emitters,
        looping,
        duration: if looping { 4.0 } else { (lifetime * 1.25).max(0.35) },
    };
    (desc_card, sys)
}

/// Multi-layer Tekken / arcade fighting-game impact burst preset:
/// 1) Central incandescent hit flash (`BillboardSprite` + Vulkan dynamic hit point-light)
/// 2) Camera-facing expanding shockwave ring (`SdfRing`, oriented via `impact_normal`)
/// 3) Radial fighting-game impact spikes (`SpeedLineWedge`)
/// 4) High-velocity directional spark streaks (`VelocityStreak`)
/// 5) Optional electric/power-chord crackle arcs (`ElectricBeam`) for heavy/weapon/crit hits.
#[allow(clippy::too_many_arguments)]
fn build_tekken_impact_preset(
    id: &str,
    title: &str,
    dest: &'static str,
    desc: &str,
    core_color: [f32; 4],
    ring_color: [f32; 4],
    ring_end: [f32; 4],
    spark_color: [f32; 4],
    ring_start_r: f32,
    ring_end_r: f32,
    spark_count: u32,
    wedge_count: u32,
    with_electric_arcs: bool,
    light_int: f32,
) -> (VfxPresetDescriptor, NiagaraSystemAsset) {
    let mut emitters = vec![
        // Layer 1: Incandescent central hit-flash core + real Vulkan hit PointLight
        NiagaraEmitterAsset {
            name: "NE_ImpactFlashCore".into(),
            role: NiagaraEmitterRole::CoreBurst,
            enabled: true,
            spawn_rate: 0.0,
            burst_count: 3,
            max_particles: 16,
            lifetime: 0.14,
            initial_velocity: Vec3::ZERO,
            velocity_spread: Vec3::splat(0.18),
            gravity: Vec3::ZERO,
            drag: 2.5,
            start_size: ring_start_r * 1.45,
            end_size: ring_end_r * 0.65,
            start_color: [1.0, 0.98, 0.92, 1.0],
            end_color: [core_color[0], core_color[1], core_color[2], 0.0],
            modules: vec![],
            data_interfaces: vec![],
            topology: EmitterRenderTopology::BillboardSprite,
            blend_mode: EmitterBlendMode::Additive,
            dynamic_light_intensity: light_int,
            temperature_kelvin: 5200.0,
        },
        // Layer 2: Crisp camera-facing expanding shockwave ring
        NiagaraEmitterAsset {
            name: "NE_ImpactShockwaveRing".into(),
            role: NiagaraEmitterRole::CoreBurst,
            enabled: true,
            spawn_rate: 0.0,
            burst_count: 2,
            max_particles: 8,
            lifetime: 0.24,
            initial_velocity: Vec3::ZERO,
            velocity_spread: Vec3::splat(0.05),
            gravity: Vec3::ZERO,
            drag: 0.2,
            start_size: ring_start_r,
            end_size: ring_end_r,
            start_color: ring_color,
            end_color: ring_end,
            modules: vec![],
            data_interfaces: vec![],
            topology: EmitterRenderTopology::SdfRing,
            blend_mode: EmitterBlendMode::Additive,
            dynamic_light_intensity: 0.0,
            temperature_kelvin: 3200.0,
        },
        // Layer 3: Tekken-style radial impact spikes / hit wedges
        NiagaraEmitterAsset {
            name: "NE_ImpactRadialSpikes".into(),
            role: NiagaraEmitterRole::SparksDebris,
            enabled: true,
            spawn_rate: 0.0,
            burst_count: wedge_count,
            max_particles: (wedge_count as usize * 2).max(32),
            lifetime: 0.20,
            initial_velocity: Vec3::ZERO,
            velocity_spread: Vec3::splat(4.6),
            gravity: Vec3::ZERO,
            drag: 3.2,
            start_size: (ring_start_r * 0.95).clamp(0.10, 0.32),
            end_size: 0.01,
            start_color: core_color,
            end_color: [ring_end[0], ring_end[1], ring_end[2], 0.0],
            modules: vec![NiagaraModuleScript::AlignToVelocity { stretch_factor: 2.8 }],
            data_interfaces: vec![],
            topology: EmitterRenderTopology::SpeedLineWedge,
            blend_mode: EmitterBlendMode::Additive,
            dynamic_light_intensity: 0.0,
            temperature_kelvin: 3600.0,
        },
        // Layer 4: High-velocity directional impact spark streaks
        NiagaraEmitterAsset {
            name: "NE_ImpactSparks".into(),
            role: NiagaraEmitterRole::SparksDebris,
            enabled: true,
            spawn_rate: 0.0,
            burst_count: spark_count,
            max_particles: (spark_count as usize * 2).max(48),
            lifetime: 0.34,
            initial_velocity: Vec3::new(0.0, 1.4, 0.0),
            velocity_spread: Vec3::splat(5.8),
            gravity: Vec3::new(0.0, -7.5, 0.0),
            drag: 1.6,
            start_size: 0.065,
            end_size: 0.008,
            start_color: [1.0, 0.96, 0.84, 1.0],
            end_color: [spark_color[0], spark_color[1], spark_color[2], 0.0],
            modules: vec![
                NiagaraModuleScript::AlignToVelocity { stretch_factor: 3.1 },
                NiagaraModuleScript::GroundCollisionBounce {
                    floor_y: 0.0,
                    restitution: 0.38,
                    export_to_bp: false,
                },
            ],
            data_interfaces: vec![],
            topology: EmitterRenderTopology::VelocityStreak,
            blend_mode: EmitterBlendMode::Additive,
            dynamic_light_intensity: 0.0,
            temperature_kelvin: 3800.0,
        },
    ];

    if with_electric_arcs {
        emitters.push(NiagaraEmitterAsset {
            name: "NE_ImpactElectricArcs".into(),
            role: NiagaraEmitterRole::SparksDebris,
            enabled: true,
            spawn_rate: 0.0,
            burst_count: 14,
            max_particles: 32,
            lifetime: 0.22,
            initial_velocity: Vec3::ZERO,
            velocity_spread: Vec3::splat(3.4),
            gravity: Vec3::ZERO,
            drag: 2.2,
            start_size: 0.14,
            end_size: 0.015,
            start_color: [0.92, 0.96, 1.0, 1.0],
            end_color: [ring_color[0], ring_color[1], ring_color[2], 0.0],
            modules: vec![NiagaraModuleScript::CurlNoiseTurbulence {
                strength: 2.6,
                frequency: 4.5,
            }],
            data_interfaces: vec![],
            topology: EmitterRenderTopology::ElectricBeam,
            blend_mode: EmitterBlendMode::Additive,
            dynamic_light_intensity: 0.0,
            temperature_kelvin: 7500.0,
        });
    }

    let desc_card = VfxPresetDescriptor {
        id: id.into(),
        display_name: title.into(),
        category: VfxPresetCategory::ImpactsDestruction,
        style: VfxVisualStyle::StylizedAnime,
        cost: VfxCostRating::Balanced,
        estimated_gpu_ms: 0.18,
        priority: VfxPriority::GameplayCritical,
        destination: dest,
        description: desc.into(),
        accent_rgba: ring_color,
    };
    let sys = NiagaraSystemAsset {
        name: id.into(),
        effect_type: NiagaraEffectType {
            name: "ET_ImpactsDestruction".into(),
            max_active_instances: 32,
            max_cull_distance: 110.0,
            ..Default::default()
        },
        default_params: NiagaraUserParams {
            color: [1.0; 4],
            intensity: 1.35,
            radius: ring_end_r.max(0.4),
            spawn_rate_scale: 1.0,
            ..Default::default()
        },
        emitters,
        looping: false,
        duration: 0.42,
    };
    (desc_card, sys)
}

/// Builds the complete 115-preset production VFX catalog across all 8 mandated categories (§6).
pub fn build_complete_vfx_preset_catalog() -> (BTreeMap<String, VfxPresetDescriptor>, Vec<NiagaraSystemAsset>) {
    use EmitterBlendMode::{Additive, Alpha};
    use EmitterRenderTopology::*;
    use VfxPresetCategory::*;
    use VfxPriority::*;
    use VfxVisualStyle::*;

    let mut entries: Vec<(VfxPresetDescriptor, NiagaraSystemAsset)> = Vec::with_capacity(120);

    // ------------------------------------------------------------------------
    // 1. FUOCO E COMBUSTIONE (16 Presets — §6.1 & §7)
    // ------------------------------------------------------------------------
    for f in [
        build_fire_preset("NS_Fire_Candle", "Fiamma di Candela", "Piccola fiamma laminare calma a 1900K con micro-tremolio.", 14.0, 0.06, 0.35, 1950.0, [1.0, 0.95, 0.85, 0.95], 0.0, 0.0, true, 0.45),
        build_fire_preset("NS_Fire_Lighter", "Fiamma di Accendino", "Dardo termico compatto con base blu butano e punta calda.", 20.0, 0.08, 0.55, 2500.0, [0.95, 0.98, 1.0, 0.95], 0.0, 0.0, true, 0.55),
        build_fire_preset("NS_Fire_Torch", "Torcia Medievale/Urbana", "Fiamma viva reagente al vento con scintille di resina e fumo.", 46.0, 0.24, 1.65, 2250.0, [1.0, 0.9, 0.8, 0.95], 14.0, 10.0, true, 1.6),
        build_fire_preset("NS_Fire_Campfire", "Falò da Campo", "Falò multistrato con nucleo bianco-caldo, braci ascensionali e fumo.", 68.0, 0.42, 2.1, 2450.0, [1.0, 0.92, 0.82, 0.95], 22.0, 18.0, true, 2.4),
        build_fire_preset("NS_Fire_Fireplace", "Fuoco da Camino", "Fiamme avvolgenti su ceppi con brace pulsante e tiraggio verticale.", 54.0, 0.36, 1.5, 2150.0, [1.0, 0.88, 0.78, 0.95], 12.0, 12.0, true, 1.9),
        build_fire_preset("NS_Fire_WoodBurning", "Fuoco su Legno", "Combustione lignea con crepitio di scintille calde e fumo grigio.", 58.0, 0.38, 1.8, 2100.0, [1.0, 0.86, 0.72, 0.95], 20.0, 22.0, true, 2.0),
        build_fire_preset("NS_Fire_Conflagration", "Incendio Esteso", "Colonna ardente ad alta turbolenza curl-noise e densa cappa di fumo.", 140.0, 0.95, 3.8, 2650.0, [1.0, 0.92, 0.8, 0.98], 65.0, 45.0, true, 3.8),
        build_fire_preset("NS_Fire_FuelPool", "Fuoco su Carburante", "Fiamma oleosa intensa ad alta temperatura con denso fumo nero.", 95.0, 0.62, 2.8, 2550.0, [1.0, 0.85, 0.7, 0.96], 58.0, 14.0, true, 2.9),
        build_fire_preset("NS_Fire_BlueGas", "Fuoco Blu / Plasma Termico", "Combustione ossigenata ad altissima temperatura (6500K) azzurro-viola.", 52.0, 0.28, 2.2, 7500.0, [0.35, 0.72, 1.25, 0.95], 4.0, 8.0, true, 2.1),
        build_fire_preset("NS_Fire_ArcaneMagic", "Fuoco Magico", "Fiamma arcana smeraldo-ametista con vortice curl e braci fluttuanti.", 60.0, 0.36, 2.0, 3800.0, [0.65, 0.25, 1.25, 0.95], 8.0, 20.0, true, 2.3),
        build_fire_preset("NS_Fire_Flamethrower", "Getto Lanciafiamme", "Getto direzionale pressurizzato ad espansione termica e fumo residuo.", 130.0, 0.34, 6.5, 2800.0, [1.0, 0.94, 0.82, 0.98], 36.0, 30.0, true, 3.0),
        build_fire_preset("NS_Fire_Fireball", "Palla di Fuoco", "Sfera ardente lanciabile con scia di braci e nucleo incandescente.", 85.0, 0.44, 1.2, 2900.0, [1.0, 0.95, 0.85, 1.0], 24.0, 26.0, true, 2.8),
        build_fire_preset("NS_Fire_GlowingEmbers", "Braci Ardenti", " Tappeto di tizzoni incandescenti e micro-faville trasportate dall'aria.", 8.0, 0.12, 0.9, 1350.0, [1.0, 0.55, 0.15, 0.9], 4.0, 38.0, true, 0.9),
        build_fire_preset("NS_Fire_ForgeSparks", "Scintille Incandescenti", "Getto di scintille ad alta velocità con rimbalzo elastico al suolo.", 4.0, 0.08, 2.5, 2700.0, [1.0, 0.9, 0.5, 1.0], 0.0, 75.0, true, 1.2),
        build_fire_preset("NS_Fire_IncendiaryBlast", "Esplosione Incendiaria", "Detonazione termica istantanea con palla di fuoco, braci e fungo di fumo.", 110.0, 0.88, 4.2, 3100.0, [1.0, 0.95, 0.82, 1.0], 55.0, 65.0, false, 4.2),
        build_fire_preset("NS_Fire_CombustionSmoke", "Fumo da Combustione", "Colonna calda ascendente di fumo scuro con dissipazione turbolenta.", 2.0, 0.30, 1.9, 900.0, [0.5, 0.4, 0.35, 0.4], 56.0, 0.0, true, 0.0),
    ] {
        entries.push(f);
    }

    // ------------------------------------------------------------------------
    // 2. ACQUA E LIQUIDI (13 Presets — §6.2)
    // ------------------------------------------------------------------------
    for w in [
        build_general_preset("NS_Water_Droplets", "Gocce d'Acqua", WaterLiquids, Realistic, Cosmetic, "Environment", "Gocciolamento cristallino con gravità e micro-rimbalzo.", VelocityStreak, Alpha, true, 18.0, 0, 1.1, Vec3::new(0.0, -1.2, 0.0), Vec3::new(0.25, 0.2, 0.25), -9.81, 0.035, 0.02, [0.68, 0.88, 1.0, 0.85], [0.55, 0.8, 0.98, 0.0], 0.1, true, 0.0),
        build_general_preset("NS_Water_Rain", "Pioggia", WaterLiquids, Realistic, Ambient, "Weather", "Cortina di gocce veloci inclinate dal vento.", VelocityStreak, Alpha, true, 240.0, 0, 0.95, Vec3::new(-0.8, -11.0, 0.2), Vec3::new(5.5, 1.0, 5.5), -9.81, 0.03, 0.025, [0.72, 0.86, 0.98, 0.55], [0.62, 0.78, 0.95, 0.0], 0.0, true, 0.0),
        build_general_preset("NS_Water_Splash", "Spruzzi d'Acqua", WaterLiquids, Realistic, Near, "Impact / Water", "Corona di gocce e schiuma bianca all'impatto.", BillboardSprite, Alpha, false, 0.0, 48, 0.85, Vec3::new(0.0, 3.4, 0.0), Vec3::new(2.4, 1.5, 2.4), -9.81, 0.09, 0.03, [0.75, 0.92, 1.0, 0.88], [0.95, 0.99, 1.0, 0.0], 0.4, true, 0.0),
        build_general_preset("NS_Water_Waterfall", "Cascata", WaterLiquids, Realistic, Ambient, "Environment", "Flusso continuo d'acqua in caduta con vapore alla base.", BillboardSprite, Alpha, true, 160.0, 0, 1.5, Vec3::new(0.0, -3.5, 0.6), Vec3::new(0.9, 0.4, 0.25), -9.81, 0.24, 0.48, [0.72, 0.90, 1.0, 0.78], [0.94, 0.98, 1.0, 0.0], 0.8, true, 0.0),
        build_general_preset("NS_Water_Jet", "Getto d'Acqua", WaterLiquids, Realistic, Near, "Props / Hydrant", "Getto idraulico ad alta pressione con nebulizzazione.", VelocityStreak, Alpha, true, 120.0, 0, 1.1, Vec3::new(0.0, 6.2, 2.4), Vec3::new(0.45, 0.5, 0.45), -9.81, 0.08, 0.20, [0.76, 0.93, 1.0, 0.85], [0.92, 0.98, 1.0, 0.0], 0.5, true, 0.0),
        build_general_preset("NS_Water_Foam", "Schiuma Acquatica", WaterLiquids, Realistic, Ambient, "Water", "Schiuma bianca gorgogliante di superficie.", BillboardSprite, Alpha, true, 65.0, 0, 1.6, Vec3::new(0.0, 0.15, 0.0), Vec3::new(1.2, 0.08, 1.2), -0.2, 0.16, 0.34, [0.94, 0.98, 1.0, 0.72], [0.85, 0.94, 1.0, 0.0], 0.9, false, 0.0),
        build_general_preset("NS_Water_Bubbles", "Bolle Sommerse", WaterLiquids, Realistic, Cosmetic, "Underwater", "Bolle d'aria ascensionali oscillanti.", BillboardSprite, Additive, true, 38.0, 0, 2.2, Vec3::new(0.0, 1.3, 0.0), Vec3::new(0.45, 0.25, 0.45), 0.65, 0.04, 0.08, [0.75, 0.94, 1.0, 0.75], [0.85, 0.98, 1.0, 0.0], 1.1, false, 0.0),
        build_general_preset("NS_Water_RippleWaves", "Onde Concentriche", WaterLiquids, Realistic, Near, "Water", "Increspature anulari SDF sulla superficie dell'acqua.", SdfRing, Additive, true, 6.0, 0, 1.4, Vec3::ZERO, Vec3::new(0.05, 0.0, 0.05), 0.0, 0.25, 1.45, [0.65, 0.88, 1.0, 0.65], [0.45, 0.75, 0.98, 0.0], 0.0, false, 0.0),
        build_general_preset("NS_Water_Steam", "Getto di Vapore", WaterLiquids, Realistic, Near, "Industrial / Thermal", "Vapore caldo ad espansione rapida e dissipazione morbida.", BillboardSprite, Alpha, true, 52.0, 0, 1.8, Vec3::new(0.0, 2.4, 0.0), Vec3::new(0.45, 0.35, 0.45), 0.45, 0.18, 0.68, [0.92, 0.95, 0.98, 0.48], [0.88, 0.92, 0.96, 0.0], 1.2, false, 0.0),
        build_general_preset("NS_Water_Mist", "Nebbia Umida", WaterLiquids, Realistic, Ambient, "Atmosphere", "Foschia sospesa rasoterra a bassa velocità.", BillboardSprite, Alpha, true, 28.0, 0, 4.5, Vec3::new(0.15, 0.05, 0.05), Vec3::new(2.5, 0.35, 2.5), 0.0, 0.85, 1.65, [0.82, 0.88, 0.94, 0.24], [0.78, 0.85, 0.92, 0.0], 0.35, false, 0.0),
        build_general_preset("NS_Water_SurfaceImpact", "Impatto sull'Acqua", WaterLiquids, Realistic, Near, "Combat / Vehicle", "Colonna d'acqua + anello d'onda all'impatto.", SdfRing, Additive, false, 0.0, 24, 0.95, Vec3::new(0.0, 2.6, 0.0), Vec3::new(1.6, 1.2, 1.6), -8.5, 0.22, 1.2, [0.68, 0.90, 1.0, 0.88], [0.9, 0.98, 1.0, 0.0], 0.5, true, 0.0),
        build_general_preset("NS_Water_WakeTrail", "Scia Acquatica", WaterLiquids, Realistic, Near, "Boat / Character", "Scia spumeggiante dietro oggetti in movimento nell'acqua.", RibbonTrail, Alpha, true, 55.0, 0, 1.2, Vec3::new(0.0, 0.1, -1.2), Vec3::new(0.35, 0.05, 0.35), 0.0, 0.22, 0.65, [0.88, 0.96, 1.0, 0.72], [0.65, 0.85, 0.98, 0.0], 0.4, false, 0.0),
        build_general_preset("NS_Water_ViscousLiquid", "Liquido Viscoso", WaterLiquids, HybridCinematic, Near, "Gameplay / Hazard", "Fluido denso coesivo ad alto attrito e gocce pesanti.", BillboardSprite, Alpha, true, 42.0, 0, 1.7, Vec3::new(0.0, 1.2, 0.0), Vec3::new(0.65, 0.45, 0.65), -7.5, 0.14, 0.22, [0.28, 0.78, 0.32, 0.92], [0.14, 0.42, 0.16, 0.0], 0.3, true, 0.4),
    ] {
        entries.push(w);
    }

    // ------------------------------------------------------------------------
    // 3. ELETTRICITÀ (8 Presets — §6.3)
    // ------------------------------------------------------------------------
    for e in [
        build_general_preset("NS_Elec_Sparks", "Scintille Elettriche", Electricity, Realistic, Near, "Props / Damage", "Scintille blu-bianche ad altissima velocità da cortocircuito.", VelocityStreak, Additive, false, 0.0, 42, 0.45, Vec3::new(0.0, 3.2, 0.0), Vec3::splat(3.4), -9.81, 0.05, 0.008, [0.65, 0.90, 1.0, 1.0], [0.2, 0.45, 1.0, 0.0], 1.5, true, 1.8),
        build_general_preset("NS_Elec_LightningBolt", "Fulmine", Electricity, HybridCinematic, GameplayCritical, "Weather / Skill", "Scarica ramificata cielo-terra con bagliore dinamico.", ElectricBeam, Additive, false, 0.0, 18, 0.28, Vec3::new(0.0, -8.0, 0.0), Vec3::new(1.2, 2.0, 1.2), 0.0, 0.22, 0.04, [0.85, 0.95, 1.0, 1.0], [0.25, 0.55, 1.0, 0.0], 2.5, false, 4.5),
        build_general_preset("NS_Elec_Arc", "Arco Elettrico", Electricity, Realistic, Near, "Sci-Fi / Hazard", "Arco voltaico continuo tra due poli ad alta tensione.", ElectricBeam, Additive, true, 48.0, 0, 0.22, Vec3::new(0.0, 0.4, 0.0), Vec3::splat(0.85), 0.0, 0.12, 0.02, [0.72, 0.92, 1.0, 1.0], [0.22, 0.48, 1.0, 0.0], 3.2, false, 2.0),
        build_general_preset("NS_Elec_Discharge", "Scarica Radiale", Electricity, HybridCinematic, Player, "Combat", "Impulso elettromagnetico omnidirezionale.", ElectricBeam, Additive, false, 0.0, 56, 0.38, Vec3::ZERO, Vec3::splat(4.5), 0.0, 0.14, 0.02, [0.78, 0.94, 1.0, 1.0], [0.3, 0.5, 1.0, 0.0], 2.8, false, 3.0),
        build_general_preset("NS_Elec_BodyCurrent", "Energia Elettrica Personaggio", Electricity, StylizedAnime, Player, "Character Aura", "Archi bio-elettrici che serpeggiano lungo il corpo.", ElectricBeam, Additive, true, 54.0, 0, 0.26, Vec3::new(0.0, 1.1, 0.0), Vec3::new(0.65, 0.95, 0.65), 0.0, 0.09, 0.015, [0.55, 0.88, 1.0, 1.0], [0.15, 0.42, 1.0, 0.0], 3.5, false, 1.9),
        build_general_preset("NS_Elec_Projectile", "Proiettile Elettrico", Electricity, HybridCinematic, GameplayCritical, "Ranged Combat", "Globo di plasma elettrico con coda di fulmini.", ElectricBeam, Additive, true, 75.0, 0, 0.35, Vec3::new(0.0, 0.0, -2.5), Vec3::splat(0.55), 0.0, 0.18, 0.03, [0.75, 0.95, 1.0, 1.0], [0.2, 0.5, 1.0, 0.0], 2.4, false, 2.5),
        build_general_preset("NS_Elec_Impact", "Impatto Elettrico", Electricity, HybridCinematic, GameplayCritical, "Combat Hit", "Detonazione folgorante con archi residui e scintille.", ElectricBeam, Additive, false, 0.0, 64, 0.42, Vec3::new(0.0, 1.4, 0.0), Vec3::splat(3.8), -4.0, 0.16, 0.02, [0.85, 0.96, 1.0, 1.0], [0.25, 0.52, 1.0, 0.0], 2.6, true, 3.2),
        build_general_preset("NS_Elec_SurfaceCrawl", "Elettricità su Superfici", Electricity, Realistic, Near, "Surface Reaction", "Filamenti elettrici ramificati aderenti al pavimento o metallo.", ElectricBeam, Additive, true, 42.0, 0, 0.32, Vec3::ZERO, Vec3::new(1.8, 0.06, 1.8), 0.0, 0.08, 0.01, [0.65, 0.9, 1.0, 1.0], [0.18, 0.4, 1.0, 0.0], 2.2, false, 1.2),
    ] {
        entries.push(e);
    }

    // ------------------------------------------------------------------------
    // 4. FUMO E ATMOSFERA (11 Presets — §6.4)
    // ------------------------------------------------------------------------
    for s in [
        build_general_preset("NS_Smoke_Light", "Fumo Leggero", SmokeAtmosphere, Realistic, Ambient, "Environment", "Filo di fumo sottile con turbolenza dolce.", BillboardSprite, Alpha, true, 22.0, 0, 2.8, Vec3::new(0.0, 0.9, 0.0), Vec3::new(0.25, 0.15, 0.25), 0.2, 0.16, 0.55, [0.72, 0.74, 0.78, 0.28], [0.6, 0.62, 0.66, 0.0], 0.7, false, 0.0),
        build_general_preset("NS_Smoke_Dense", "Fumo Denso", SmokeAtmosphere, Realistic, Near, "Fire / Cover", "Nube compatta ad alto volume coprente.", BillboardSprite, Alpha, true, 55.0, 0, 3.5, Vec3::new(0.0, 1.2, 0.0), Vec3::new(0.65, 0.35, 0.65), 0.15, 0.38, 1.25, [0.28, 0.28, 0.30, 0.62], [0.16, 0.16, 0.18, 0.0], 1.1, false, 0.0),
        build_general_preset("NS_Smoke_Industrial", "Fumo Industriale", SmokeAtmosphere, Realistic, Far, "City Skyline", "Pennacchio di ciminiera continuo trasportato dal vento.", BillboardSprite, Alpha, true, 48.0, 0, 5.0, Vec3::new(0.6, 2.2, 0.2), Vec3::new(0.5, 0.4, 0.5), 0.25, 0.55, 2.2, [0.35, 0.34, 0.32, 0.52], [0.22, 0.22, 0.24, 0.0], 0.9, false, 0.0),
        build_general_preset("NS_Smoke_FirePlume", "Fumo da Incendio", SmokeAtmosphere, Realistic, Near, "Fire", "Colonna di fuliggine calda con riflessi braci alla base.", BillboardSprite, Alpha, true, 64.0, 0, 3.4, Vec3::new(0.0, 2.1, 0.0), Vec3::new(0.7, 0.4, 0.7), 0.35, 0.42, 1.55, [0.22, 0.18, 0.16, 0.58], [0.10, 0.10, 0.12, 0.0], 1.35, false, 0.0),
        build_general_preset("NS_Smoke_Dust", "Polvere", SmokeAtmosphere, Realistic, Cosmetic, "Movement / Impact", "Sbuffo soffice di polvere terrosa.", BillboardSprite, Alpha, false, 0.0, 28, 1.3, Vec3::new(0.0, 0.6, 0.0), Vec3::new(1.2, 0.4, 1.2), 0.05, 0.18, 0.65, [0.68, 0.62, 0.52, 0.45], [0.55, 0.50, 0.42, 0.0], 0.6, false, 0.0),
        build_general_preset("NS_Smoke_BlowingSand", "Sabbia nel Vento", SmokeAtmosphere, Realistic, Ambient, "Desert / Coast", "Granelli e veli di sabbia radenti al suolo.", BillboardSprite, Alpha, true, 75.0, 0, 2.0, Vec3::new(3.8, 0.2, 0.6), Vec3::new(1.5, 0.4, 2.5), -0.3, 0.14, 0.48, [0.84, 0.72, 0.50, 0.38], [0.76, 0.64, 0.44, 0.0], 1.1, true, 0.0),
        build_general_preset("NS_Smoke_VolumetricFog", "Nebbia Volumetrica", SmokeAtmosphere, Realistic, Ambient, "Atmosphere", "Banchi volumetrici morbidi con depth-fade.", BillboardSprite, Alpha, true, 32.0, 0, 6.0, Vec3::new(0.2, 0.02, 0.1), Vec3::new(3.5, 0.6, 3.5), 0.0, 1.2, 2.4, [0.76, 0.82, 0.90, 0.22], [0.70, 0.76, 0.85, 0.0], 0.3, false, 0.0),
        build_general_preset("NS_Smoke_FallingAsh", "Cenere Vulcanica", SmokeAtmosphere, Realistic, Cosmetic, "Atmosphere", "Fiocchi di cenere grigio-calda in caduta lenta.", BillboardSprite, Alpha, true, 45.0, 0, 4.8, Vec3::new(0.3, -0.55, 0.15), Vec3::new(3.5, 0.2, 3.5), -0.15, 0.035, 0.025, [0.55, 0.52, 0.50, 0.75], [0.35, 0.33, 0.32, 0.0], 0.85, true, 0.0),
        build_general_preset("NS_Smoke_DriftingClouds", "Nuvole Basse", SmokeAtmosphere, Realistic, Far, "Sky", "Cumuli morbidi ad alta scala.", BillboardSprite, Alpha, true, 16.0, 0, 8.0, Vec3::new(0.8, 0.0, 0.2), Vec3::new(6.0, 0.8, 6.0), 0.0, 2.5, 4.0, [0.94, 0.96, 1.0, 0.30], [0.88, 0.92, 0.98, 0.0], 0.25, false, 0.0),
        build_general_preset("NS_Smoke_AmbientVapor", "Vapore Ambientale", SmokeAtmosphere, Realistic, Ambient, "Urban Grates", "Vapore da tombini e griglie stradali notturne.", BillboardSprite, Alpha, true, 28.0, 0, 2.4, Vec3::new(0.0, 0.95, 0.0), Vec3::new(0.35, 0.2, 0.35), 0.2, 0.20, 0.72, [0.85, 0.90, 0.96, 0.32], [0.75, 0.82, 0.90, 0.0], 0.8, false, 0.0),
        build_general_preset("NS_Smoke_Sandstorm", "Tempesta di Sabbia", SmokeAtmosphere, Realistic, Ambient, "Extreme Weather", "Muro vorticoso di sabbia e polvere ad alta velocità.", BillboardSprite, Alpha, true, 180.0, 0, 2.2, Vec3::new(7.5, 0.6, 1.5), Vec3::new(4.5, 1.8, 4.5), 0.0, 0.65, 1.85, [0.82, 0.66, 0.42, 0.50], [0.68, 0.52, 0.32, 0.0], 2.2, false, 0.0),
    ] {
        entries.push(s);
    }

    // ------------------------------------------------------------------------
    // 5. IMPATTI E DISTRUZIONE (14 Presets — §6.5)
    // ------------------------------------------------------------------------
    for d in [
        build_tekken_impact_preset("NS_Hit_Punch", "Impatto di Pugno", "Melee Combat", "Esplosione stile Tekken multi-layer: flash centrale, anello shockwave, punte radiali e scintille.", [1.0, 0.88, 0.42, 1.0], [1.0, 0.72, 0.22, 1.0], [1.0, 0.28, 0.06, 0.0], [1.0, 0.58, 0.14, 0.0], 0.16, 0.82, 22, 14, false, 2.2),
        build_tekken_impact_preset("NS_Hit_Kick", "Impatto di Calcio", "Melee Combat", "Impatto pesante stile Tekken con onda d'urto ampia, raggi cinetici e scintille ad alta velocità.", [1.0, 0.64, 0.16, 1.0], [1.0, 0.36, 0.08, 1.0], [1.0, 0.12, 0.04, 0.0], [1.0, 0.42, 0.10, 0.0], 0.22, 1.15, 30, 18, true, 2.8),
        build_tekken_impact_preset("NS_Hit_Weapon", "Impatto d'Arma / Chitarra", "Weapon Combat", "Impatto power-chord stile Tekken con flash oro-cremisi, anello d'urto, scariche elettriche e scintille.", [1.0, 0.78, 0.28, 1.0], [1.0, 0.24, 0.14, 1.0], [1.0, 0.52, 0.08, 0.0], [1.0, 0.72, 0.20, 0.0], 0.24, 1.25, 34, 20, true, 3.2),
        build_tekken_impact_preset("NS_Hit_Energy", "Impatto Energetico", "Skill Hit", "Esplosione d'energia ciano-oro con anello d'urto, punte radiali e scariche elettriche.", [0.32, 0.92, 1.0, 1.0], [0.22, 0.82, 1.0, 1.0], [0.45, 0.35, 1.0, 0.0], [0.45, 0.95, 1.0, 0.0], 0.26, 1.45, 32, 22, true, 3.6),
        build_general_preset("NS_Hit_GroundSlam", "Impatto sul Terreno", ImpactsDestruction, HybridCinematic, GameplayCritical, "Heavy Slam", " Cratere d'urto al suolo con anello SDF, detriti 3D e polvere.", SdfRing, Additive, false, 0.0, 72, 0.65, Vec3::new(0.0, 2.8, 0.0), Vec3::new(3.8, 1.8, 3.8), -9.81, 0.35, 2.2, [1.0, 0.65, 0.22, 1.0], [0.6, 0.45, 0.3, 0.0], 0.8, true, 2.6),
        build_general_preset("NS_Debris_Concrete", "Frammenti di Cemento", ImpactsDestruction, Realistic, Near, "Destruction", "Pezzi di cemento 3D con rimbalzo fisico e polvere grigia.", MeshOctahedron, Alpha, false, 0.0, 36, 1.3, Vec3::new(0.0, 3.6, 0.0), Vec3::new(2.8, 2.2, 2.8), -9.81, 0.075, 0.06, [0.62, 0.60, 0.58, 1.0], [0.45, 0.44, 0.42, 0.0], 0.0, true, 0.0),
        build_general_preset("NS_Debris_WoodSplinters", "Schegge di Legno", ImpactsDestruction, Realistic, Near, "Destruction", "Schegge lignee allungate e segatura.", MeshOctahedron, Alpha, false, 0.0, 34, 1.2, Vec3::new(0.0, 3.0, 0.0), Vec3::new(2.5, 2.0, 2.5), -9.81, 0.07, 0.04, [0.62, 0.38, 0.18, 1.0], [0.42, 0.24, 0.10, 0.0], 0.0, true, 0.0),
        build_general_preset("NS_Debris_GlassShards", "Frammenti di Vetro", ImpactsDestruction, Realistic, Near, "Destruction", "Cristalli rifrangenti di vetro infranto.", MeshOctahedron, Additive, false, 0.0, 46, 1.0, Vec3::new(0.0, 3.2, 0.0), Vec3::new(3.2, 2.2, 3.2), -9.81, 0.055, 0.03, [0.76, 0.94, 1.0, 0.92], [0.55, 0.82, 1.0, 0.0], 0.0, true, 0.0),
        build_general_preset("NS_Debris_MetalSparks", "Scintille Metalliche", ImpactsDestruction, Realistic, Near, "Metal Impact", "Pioggia di scintille dorate ad alto rimbalzo.", VelocityStreak, Additive, false, 0.0, 52, 0.75, Vec3::new(0.0, 3.8, 0.0), Vec3::new(3.6, 2.4, 3.6), -9.81, 0.06, 0.01, [1.0, 0.82, 0.32, 1.0], [1.0, 0.32, 0.05, 0.0], 0.4, true, 1.6),
        build_general_preset("NS_Debris_Rubble", "Detriti Misti", ImpactsDestruction, Realistic, Near, "Collapse", "Detriti pesanti 3D con nube di polvere.", MeshOctahedron, Alpha, false, 0.0, 48, 1.6, Vec3::new(0.0, 4.2, 0.0), Vec3::new(3.4, 2.5, 3.4), -9.81, 0.11, 0.09, [0.52, 0.48, 0.44, 1.0], [0.38, 0.35, 0.32, 0.0], 0.0, true, 0.0),
        build_tekken_impact_preset("NS_Hit_Shockwave", "Onda d'Urto", "Blast", "Onda d'urto critica stile Tekken con anello supersonico, scariche e scintille radiali.", [1.0, 0.96, 0.72, 1.0], [1.0, 0.84, 0.25, 1.0], [1.0, 0.32, 0.08, 0.0], [1.0, 0.88, 0.42, 0.0], 0.28, 1.65, 36, 24, true, 3.8),
        // Dedicated Metal Combat Skill VFX (Slot 1..4)
        build_tekken_impact_preset("NS_Skill_MetalUppercut", "Montante Devastante", "Skill 1", "Impatto verticale stile Tekken con flash oro-fuoco, punte ascensionali e scintille pesanti.", [1.0, 0.82, 0.22, 1.0], [1.0, 0.42, 0.06, 1.0], [1.0, 0.14, 0.02, 0.0], [1.0, 0.72, 0.18, 0.0], 0.26, 1.55, 42, 26, true, 3.6),
        build_tekken_impact_preset("NS_Skill_PowerChordSlash", "Fendente Power-Chord", "Skill 2", "Scarica elettrica da chitarra distorta con archi ad alta tensione, anello d'urto e scintille oro-cremisi.", [1.0, 0.26, 0.18, 1.0], [1.0, 0.68, 0.16, 1.0], [0.95, 0.12, 0.28, 0.0], [1.0, 0.86, 0.34, 0.0], 0.34, 2.25, 48, 30, true, 4.2),
        build_tekken_impact_preset("NS_Skill_MetalGrowl", "Onda Growl Metal", "Skill 3", "Onda d'urto sonora a 360° da Death Growl con anelli acustici concentrici, pressione radiale e scosse sub-bass.", [0.95, 0.16, 0.22, 1.0], [1.0, 0.24, 0.14, 1.0], [0.42, 0.06, 0.18, 0.0], [1.0, 0.56, 0.22, 0.0], 0.55, 5.80, 56, 36, true, 4.8),
        build_tekken_impact_preset("NS_Skill_ScreamOfTheDamned", "Urlo dei Dannati", "Skill 4 Ultimate", "Tempesta sonora apocalittica con anello d'urto massivo, fulmini cremisi-oro e pioggia di scintille.", [1.0, 0.12, 0.16, 1.0], [1.0, 0.78, 0.18, 1.0], [0.55, 0.04, 0.14, 0.0], [1.0, 0.42, 0.12, 0.0], 0.75, 8.20, 84, 48, true, 6.0),
        build_general_preset("NS_Hit_Explosion", "Esplosione Completa", ImpactsDestruction, HybridCinematic, GameplayCritical, "Explosion", "Detonazione multifase: flash, palla di fuoco, onde d'urto, detriti e fumo.", RealisticFire, Additive, false, 0.0, 120, 1.4, Vec3::new(0.0, 3.8, 0.0), Vec3::splat(4.5), -3.5, 0.55, 1.65, [1.0, 0.78, 0.28, 1.0], [0.85, 0.18, 0.04, 0.0], 1.8, true, 4.8),
        build_general_preset("NS_Hit_CracksDecal", "Crepe & Bruciatura Suolo", ImpactsDestruction, Realistic, Near, "Decal", "Decal SDF persistente di cratere e fratture radiali.", SurfaceDecal, Alpha, false, 0.0, 4, 4.0, Vec3::ZERO, Vec3::ZERO, 0.0, 1.35, 1.35, [0.12, 0.11, 0.10, 0.9], [0.08, 0.08, 0.08, 0.0], 0.0, false, 0.0),
        build_general_preset("NS_Hit_LandingDust", "Polvere da Atterraggio", ImpactsDestruction, Realistic, Player, "Jump Landing", "Anello soffice di polvere sollevata ai piedi all'atterraggio.", BillboardSprite, Alpha, false, 0.0, 26, 0.75, Vec3::new(0.0, 0.35, 0.0), Vec3::new(1.8, 0.2, 1.8), 0.1, 0.16, 0.52, [0.72, 0.66, 0.58, 0.52], [0.58, 0.54, 0.48, 0.0], 0.6, false, 0.0),
    ] {
        entries.push(d);
    }

    // ------------------------------------------------------------------------
    // 6. EFFETTI ENERGETICI E ANIME (24 Presets — §6.6 & §8)
    // ------------------------------------------------------------------------
    for a in [
        build_general_preset("NS_Anime_EnergyAura", "Aura Energetica", AnimeEnergy, StylizedAnime, Player, "Character Aura", "Aura spirituale dorata multilivello con moto ascensionale cel-shaded.", RealisticFire, Additive, true, 95.0, 0, 0.85, Vec3::new(0.0, 2.6, 0.0), Vec3::new(0.65, 0.4, 0.65), 1.5, 0.34, 0.08, [1.0, 0.82, 0.18, 0.92], [1.0, 0.96, 0.65, 0.0], 1.8, false, 2.6),
        build_general_preset("NS_Anime_ElectricAura", "Aura Elettrica", AnimeEnergy, StylizedAnime, Player, "Character Aura", "Aura azzurra ad alta tensione con scariche anime zig-zag.", ElectricBeam, Additive, true, 85.0, 0, 0.38, Vec3::new(0.0, 1.8, 0.0), Vec3::new(0.75, 1.1, 0.75), 0.4, 0.14, 0.02, [0.22, 0.85, 1.0, 1.0], [0.85, 0.96, 1.0, 0.0], 2.8, false, 2.8),
        build_general_preset("NS_Anime_FlameAura", "Aura Infuocata", AnimeEnergy, StylizedAnime, Player, "Character Aura", "Mantello cremisi-arancio ardente attorno al guerriero.", RealisticFire, Additive, true, 110.0, 0, 0.9, Vec3::new(0.0, 3.0, 0.0), Vec3::new(0.7, 0.5, 0.7), 1.8, 0.38, 0.08, [1.0, 0.32, 0.08, 0.95], [1.0, 0.88, 0.25, 0.0], 2.2, false, 3.0),
        build_general_preset("NS_Anime_EnergyCharge", "Accumulo di Energia", AnimeEnergy, StylizedAnime, Player, "Skill Charge", "Particelle convergenti verso il nucleo con anelli di pressione.", VelocityStreak, Additive, true, 120.0, 0, 0.65, Vec3::new(0.0, 1.2, 0.0), Vec3::splat(2.2), 0.0, 0.10, 0.02, [0.28, 0.86, 1.0, 1.0], [1.0, 1.0, 1.0, 0.0], 2.0, false, 2.5),
        build_general_preset("NS_Anime_Transformation", "Trasformazione", AnimeEnergy, StylizedAnime, GameplayCritical, "Power-Up", "Esplosione d'aura verticale con onde concentriche e pietre sollevate.", SdfRing, Additive, false, 0.0, 140, 1.6, Vec3::new(0.0, 5.5, 0.0), Vec3::new(2.2, 3.0, 2.2), 0.5, 0.42, 2.4, [1.0, 0.88, 0.25, 1.0], [0.25, 0.85, 1.0, 0.0], 2.4, false, 4.8),
        build_general_preset("NS_Anime_EnergySphere", "Sfera Energetica", AnimeEnergy, StylizedAnime, GameplayCritical, "Projectile", "Globo di plasma concentrato ad alta densità luminosa.", BillboardSprite, Additive, true, 90.0, 0, 0.55, Vec3::ZERO, Vec3::splat(0.45), 0.0, 0.42, 0.12, [0.20, 0.78, 1.0, 1.0], [0.92, 0.98, 1.0, 0.0], 1.6, false, 3.2),
        build_general_preset("NS_Anime_EnergyBeam", "Raggio Energetico", AnimeEnergy, StylizedAnime, GameplayCritical, "Ultimate Beam", "Colonna laser/plasma continua con corona elicoidale.", ElectricBeam, Additive, true, 180.0, 60, 0.45, Vec3::new(0.0, 0.0, 14.0), Vec3::new(0.45, 0.45, 2.0), 0.0, 0.48, 0.18, [0.18, 0.82, 1.0, 1.0], [1.0, 1.0, 1.0, 0.0], 1.5, false, 4.6),
        build_general_preset("NS_Anime_EnergyWave", "Onda Energetica", AnimeEnergy, StylizedAnime, GameplayCritical, "Ranged Slash", "Mezzaluna d'energia tagliente proiettata in avanti.", RibbonTrail, Additive, false, 0.0, 48, 0.65, Vec3::new(0.0, 0.0, 9.0), Vec3::new(1.4, 0.3, 0.5), 0.0, 0.35, 0.08, [0.85, 0.25, 1.0, 1.0], [0.25, 0.85, 1.0, 0.0], 0.8, false, 2.8),
        build_general_preset("NS_Anime_SpiritBlast", "Esplosione Spirituale", AnimeEnergy, StylizedAnime, GameplayCritical, "AoE Finisher", "Cupola sferica cel-shaded con raggi di luce perforanti.", SpeedLineWedge, Additive, false, 0.0, 130, 1.1, Vec3::ZERO, Vec3::splat(5.2), 0.0, 0.45, 1.8, [0.45, 0.90, 1.0, 1.0], [0.85, 0.35, 1.0, 0.0], 1.6, false, 4.5),
        build_general_preset("NS_Anime_DimensionSlash", "Taglio Energetico", AnimeEnergy, StylizedAnime, GameplayCritical, "Weapon Skill", "Fendente spaziale nitido con scia cromatica.", RibbonTrail, Additive, false, 0.0, 42, 0.36, Vec3::new(0.0, 0.4, 4.0), Vec3::new(1.8, 1.2, 0.6), 0.0, 0.28, 0.04, [1.0, 0.18, 0.68, 1.0], [0.95, 0.95, 1.0, 0.0], 0.5, false, 2.4),
        build_general_preset("NS_Anime_SwordTrail", "Scia di Spada / Chitarra", AnimeEnergy, StylizedAnime, Player, "Weapon Socket", "Nastro fluido dual-socket sincronizzato ai frame attivi.", RibbonTrail, Additive, true, 110.0, 0, 0.26, Vec3::ZERO, Vec3::splat(0.15), 0.0, 0.24, 0.02, [0.96, 0.24, 0.86, 1.0], [0.25, 0.78, 1.0, 0.0], 0.3, false, 1.4),
        build_general_preset("NS_Anime_EnergyVortex", "Vortice Energetico", AnimeEnergy, StylizedAnime, GameplayCritical, "Crowd Control", "Spirale ciclonica d'energia con attrazione radiale.", RibbonTrail, Additive, true, 130.0, 0, 1.2, Vec3::new(0.0, 2.4, 0.0), Vec3::new(1.8, 0.8, 1.8), 0.6, 0.22, 0.05, [0.32, 0.85, 1.0, 0.95], [0.65, 0.2, 1.0, 0.0], 3.4, false, 2.6),
        build_general_preset("NS_Anime_Teleport", "Teletrasporto / Flash-Step", AnimeEnergy, StylizedAnime, Player, "Dodge / Blink", "Linee di velocità istantanee e dissolvenza fotonica.", SpeedLineWedge, Additive, false, 0.0, 48, 0.25, Vec3::new(0.0, 1.0, 0.0), Vec3::new(0.5, 1.4, 0.5), 0.0, 0.18, 0.02, [0.75, 0.95, 1.0, 1.0], [0.2, 0.55, 1.0, 0.0], 0.4, false, 1.8),
        build_general_preset("NS_Anime_SpeedLines", "Movimento ad Alta Velocità", AnimeEnergy, StylizedAnime, Player, "Sprint / Dash", "Coni radiali speed-lines stile anime durante lo scatto.", SpeedLineWedge, Additive, true, 90.0, 0, 0.22, Vec3::new(0.0, 0.0, -7.5), Vec3::new(1.4, 1.2, 0.5), 0.0, 0.16, 0.03, [0.92, 0.97, 1.0, 0.88], [0.4, 0.8, 1.0, 0.0], 0.0, false, 0.0),
        build_general_preset("NS_Anime_Afterimage", "Afterimage / Immagine Residua", AnimeEnergy, StylizedAnime, Player, "Dash Ghost", "Scia fantasma olografica ciano-viola del personaggio.", BillboardSprite, Additive, false, 0.0, 28, 0.38, Vec3::ZERO, Vec3::new(0.32, 0.85, 0.32), 0.0, 0.36, 0.18, [0.28, 0.82, 1.0, 0.65], [0.55, 0.18, 0.95, 0.0], 0.2, false, 0.6),
        build_general_preset("NS_Anime_EnergyShield", "Scudo Energetico", AnimeEnergy, StylizedAnime, Player, "Block / Guard", "Cupola esagonale protettiva con Fresnel brillante.", SdfRing, Additive, true, 36.0, 0, 0.6, Vec3::ZERO, Vec3::splat(0.6), 0.0, 0.85, 0.92, [0.22, 0.86, 1.0, 0.78], [0.15, 0.45, 1.0, 0.0], 0.4, false, 1.5),
        build_general_preset("NS_Anime_Barrier", "Barriera Spirituale", AnimeEnergy, StylizedAnime, GameplayCritical, "Parry / Defense", "Muro prismatico impenetrabile con increspature d'impatto.", SdfMagicCircle, Additive, true, 24.0, 0, 0.9, Vec3::ZERO, Vec3::new(0.8, 0.8, 0.1), 0.0, 1.15, 1.25, [0.45, 0.95, 0.82, 0.85], [0.15, 0.65, 0.95, 0.0], 0.2, false, 1.8),
        build_general_preset("NS_Anime_MagicCircle", "Cerchio Magico Runico", AnimeEnergy, StylizedAnime, Player, "Cast / Summon", "Cerchio SDF analitico rotante con rune arcane nitide a ogni zoom.", SdfMagicCircle, Additive, true, 10.0, 4, 1.5, Vec3::ZERO, Vec3::new(0.02, 0.0, 0.02), 0.0, 1.35, 1.40, [0.78, 0.35, 1.0, 0.95], [0.25, 0.88, 1.0, 0.0], 0.0, false, 2.2),
        build_general_preset("NS_Anime_EnergyBolts", "Proiettili Energetici", AnimeEnergy, StylizedAnime, GameplayCritical, "Barrage", "Raffica di dardi fotonici traccianti.", VelocityStreak, Additive, true, 85.0, 0, 0.55, Vec3::new(0.0, 0.2, 11.0), Vec3::new(1.1, 0.8, 1.0), 0.0, 0.14, 0.04, [1.0, 0.82, 0.24, 1.0], [1.0, 0.28, 0.55, 0.0], 0.6, false, 2.0),
        build_general_preset("NS_Anime_EnergyPillar", "Colonna di Energia", AnimeEnergy, StylizedAnime, GameplayCritical, "Ultimate AoE", "Pilastro celeste eruttante dal suolo con anelli ascensionali.", RealisticFire, Additive, false, 0.0, 130, 1.3, Vec3::new(0.0, 8.5, 0.0), Vec3::new(1.1, 2.5, 1.1), 1.0, 0.52, 0.25, [0.28, 0.88, 1.0, 1.0], [0.85, 0.35, 1.0, 0.0], 1.8, false, 4.4),
        build_general_preset("NS_Anime_StylizedExplosion", "Esplosione Stilizzata Anime", AnimeEnergy, StylizedAnime, GameplayCritical, "Impact", "Esplosione ad alto contrasto cel-shaded con impact-wedges.", SpeedLineWedge, Additive, false, 0.0, 110, 0.85, Vec3::new(0.0, 1.8, 0.0), Vec3::splat(4.8), -1.5, 0.48, 1.25, [1.0, 0.52, 0.16, 1.0], [1.0, 0.12, 0.48, 0.0], 1.5, true, 4.0),
        build_general_preset("NS_Anime_StylizedLightning", "Fulmini Stilizzati Anime", AnimeEnergy, StylizedAnime, GameplayCritical, "Thunder Skill", "Saette spesse cel-shaded oro/ciano ad alto impatto visivo.", ElectricBeam, Additive, false, 0.0, 48, 0.34, Vec3::new(0.0, 2.0, 0.0), Vec3::splat(3.5), 0.0, 0.19, 0.03, [1.0, 0.92, 0.28, 1.0], [0.2, 0.85, 1.0, 0.0], 3.0, false, 3.6),
        build_general_preset("NS_Anime_DarkEnergy", "Energia Oscura", AnimeEnergy, StylizedAnime, GameplayCritical, "Boss / Dark Skill", "Fiamme abissali viola-ossidiana con nucleo cremisi.", RealisticFire, Additive, true, 88.0, 0, 1.05, Vec3::new(0.0, 2.2, 0.0), Vec3::new(0.85, 0.6, 0.85), 0.8, 0.38, 0.10, [0.48, 0.08, 0.88, 0.95], [0.95, 0.08, 0.32, 0.0], 2.4, false, 2.2),
        build_general_preset("NS_Anime_Dissolve", "Dissolvenza & Disintegrazione", AnimeEnergy, StylizedAnime, Near, "Defeat / Despawn", "Frammenti luminosi ascendenti da dissoluzione spirituale.", MeshOctahedron, Additive, false, 0.0, 64, 1.4, Vec3::new(0.0, 1.9, 0.0), Vec3::new(0.8, 1.1, 0.8), 0.6, 0.055, 0.005, [0.35, 0.90, 1.0, 1.0], [0.75, 0.25, 1.0, 0.0], 1.9, false, 1.2),
    ] {
        entries.push(a);
    }

    // ------------------------------------------------------------------------
    // 7. EFFETTI AMBIENTALI & VEICOLI (14 Presets — §6.7)
    // ------------------------------------------------------------------------
    for env in [
        build_general_preset("NS_Env_WindLeaves", "Foglie nel Vento", Environmental, Realistic, Cosmetic, "Trees / Parks", "Foglie mediterranee trasportate da raffiche vorticose.", MeshOctahedron, Alpha, true, 24.0, 0, 4.5, Vec3::new(1.8, -0.4, 0.6), Vec3::new(2.5, 0.8, 2.5), -0.4, 0.055, 0.045, [0.78, 0.46, 0.14, 0.95], [0.48, 0.62, 0.18, 0.0], 1.6, true, 0.0),
        build_general_preset("NS_Env_Pollen", "Polline Sospeso", Environmental, Realistic, Cosmetic, "Daylight Meadow", "Micro-particelle dorate sospese nella brezza.", BillboardSprite, Additive, true, 26.0, 0, 5.0, Vec3::new(0.2, 0.05, 0.1), Vec3::splat(2.8), 0.0, 0.025, 0.015, [1.0, 0.94, 0.65, 0.65], [0.95, 0.88, 0.5, 0.0], 0.5, false, 0.0),
        build_general_preset("NS_Env_Fireflies", "Lucciole / Insetti Luminosi", Environmental, HybridCinematic, Cosmetic, "Night City / Parks", "Punti luce pulsanti giallo-smeraldo attorno a lampioni e alberi.", BillboardSprite, Additive, true, 18.0, 0, 4.2, Vec3::new(0.0, 0.15, 0.0), Vec3::new(2.4, 1.1, 2.4), 0.0, 0.045, 0.02, [0.72, 1.0, 0.32, 0.95], [1.0, 0.88, 0.25, 0.0], 1.4, false, 0.4),
        build_general_preset("NS_Env_Snow", "Nevicata", Environmental, Realistic, Ambient, "Winter Weather", "Fiocchi candidi con deriva sinusoidale.", BillboardSprite, Alpha, true, 140.0, 0, 4.5, Vec3::new(0.4, -1.4, 0.2), Vec3::new(5.5, 0.3, 5.5), -0.2, 0.045, 0.035, [0.96, 0.98, 1.0, 0.88], [0.90, 0.95, 1.0, 0.0], 0.9, true, 0.0),
        build_general_preset("NS_Env_Hail", "Grandine", Environmental, Realistic, Ambient, "Storm Weather", "Chicchi di ghiaccio 3D veloci con rimbalzo secco sull'asfalto.", MeshOctahedron, Alpha, true, 120.0, 0, 1.2, Vec3::new(-0.6, -12.0, 0.3), Vec3::new(5.0, 1.5, 5.0), -9.81, 0.035, 0.03, [0.85, 0.94, 1.0, 0.92], [0.75, 0.88, 1.0, 0.0], 0.0, true, 0.0),
        build_general_preset("NS_Env_HeavyRain", "Pioggia Intensa", Environmental, Realistic, Ambient, "Storm Weather", "Acquazzone fitto ad alta visibilità con foschia d'impatto.", VelocityStreak, Alpha, true, 360.0, 0, 0.8, Vec3::new(-1.8, -14.5, 0.6), Vec3::new(6.5, 1.5, 6.5), -9.81, 0.035, 0.03, [0.74, 0.86, 0.98, 0.62], [0.64, 0.78, 0.94, 0.0], 0.2, true, 0.0),
        build_general_preset("NS_Env_Thunderstorm", "Tempesta Elettrica", Environmental, HybridCinematic, Ambient, "Extreme Weather", "Pioggia battente combinata a lampi atmosferici.", VelocityStreak, Additive, true, 260.0, 16, 0.85, Vec3::new(-2.4, -14.0, 0.9), Vec3::new(6.5, 2.0, 6.5), -9.81, 0.04, 0.03, [0.76, 0.88, 1.0, 0.72], [0.35, 0.62, 1.0, 0.0], 0.8, true, 2.2),
        build_general_preset("NS_Env_BreathCondensation", "Condensa del Respiro", Environmental, Realistic, Cosmetic, "Character Cold", "Piccola nuvola di vapore espirato in ambienti freddi.", BillboardSprite, Alpha, true, 12.0, 0, 0.9, Vec3::new(0.0, 0.15, 0.45), Vec3::splat(0.12), 0.1, 0.04, 0.16, [0.90, 0.95, 1.0, 0.30], [0.85, 0.92, 0.98, 0.0], 0.4, false, 0.0),
        build_general_preset("NS_Env_AtmoMotes", "Pulviscolo Atmosferico", Environmental, Realistic, Cosmetic, "City / Streetlamps", "Pulviscolo illuminato nella notte urbana.", BillboardSprite, Additive, true, 30.0, 0, 5.2, Vec3::new(0.08, 0.04, 0.05), Vec3::new(4.0, 1.8, 4.0), 0.0, 0.025, 0.015, [1.0, 0.88, 0.68, 0.45], [0.85, 0.75, 0.95, 0.0], 0.35, false, 0.0),
        build_general_preset("NS_Env_RoadDust", "Polvere Stradale", Environmental, Realistic, Near, "Vehicles / Streets", "Nube di polvere sollevata dal transito veloce su asfalto.", BillboardSprite, Alpha, true, 48.0, 0, 1.4, Vec3::new(0.0, 0.45, -1.6), Vec3::new(0.85, 0.25, 0.65), 0.05, 0.22, 0.78, [0.66, 0.62, 0.55, 0.38], [0.52, 0.50, 0.46, 0.0], 0.8, false, 0.0),
        build_general_preset("NS_Env_VehicleWake", "Scia Aerodinamica Veicolo", Environmental, HybridCinematic, Near, "High-Speed Driving", "Nastri aerodinamici dai profili dell'auto ad alta velocità.", RibbonTrail, Additive, true, 65.0, 0, 0.35, Vec3::new(0.0, 0.2, -5.0), Vec3::new(0.75, 0.15, 0.2), 0.0, 0.08, 0.01, [0.85, 0.94, 1.0, 0.42], [0.55, 0.75, 0.95, 0.0], 0.4, false, 0.0),
        build_general_preset("NS_Env_ExhaustSmoke", "Fumo di Scarico", Environmental, Realistic, Near, "Vehicle Exhaust", "Sbuffi caldi dal tubo di scarico sincronizzati ai giri motore.", BillboardSprite, Alpha, true, 34.0, 0, 1.1, Vec3::new(0.0, 0.25, -2.4), Vec3::splat(0.25), 0.25, 0.08, 0.34, [0.42, 0.44, 0.48, 0.42], [0.25, 0.26, 0.28, 0.0], 0.9, false, 0.0),
        build_general_preset("NS_Env_TireSmoke", "Fumo Pneumatici / Drift", Environmental, Realistic, Player, "Braking / Burnout", "Denso fumo bianco-grigio da inchiodata o derapata.", BillboardSprite, Alpha, true, 95.0, 0, 1.6, Vec3::new(0.0, 0.35, -1.8), Vec3::new(0.55, 0.25, 0.55), 0.2, 0.24, 0.95, [0.88, 0.90, 0.94, 0.58], [0.68, 0.70, 0.74, 0.0], 1.1, false, 0.0),
        build_general_preset("NS_Env_WheelSpray", "Spruzzi dalle Ruote", Environmental, Realistic, Near, "Wet Asphalt", "Ventaglio di gocce nebulizzate dagli pneumatici su strada bagnata.", VelocityStreak, Alpha, true, 85.0, 0, 0.75, Vec3::new(0.0, 1.1, -3.2), Vec3::new(0.55, 0.65, 0.8), -7.5, 0.06, 0.14, [0.76, 0.90, 1.0, 0.55], [0.85, 0.94, 1.0, 0.0], 0.5, true, 0.0),
    ] {
        entries.push(env);
    }

    // ------------------------------------------------------------------------
    // 8. EFFETTI DI GAMEPLAY (15 Presets — §6.8)
    // ------------------------------------------------------------------------
    for g in [
        build_general_preset("NS_Game_Heal", "Cura / Rigenerazione", GameplayFeedback, StylizedAnime, Player, "Status Heal", "Spirali verde-smeraldo e croci/scintille rigenerative ascendenti.", BillboardSprite, Additive, false, 0.0, 48, 1.2, Vec3::new(0.0, 1.6, 0.0), Vec3::new(0.65, 0.5, 0.65), 0.6, 0.12, 0.03, [0.22, 1.0, 0.48, 0.95], [0.75, 1.0, 0.85, 0.0], 1.2, false, 1.6),
        build_general_preset("NS_Game_Poison", "Avvelenamento", GameplayFeedback, StylizedAnime, Player, "Status Poison", "Bolle tossiche viola-acido e miasma debilitante.", BillboardSprite, Alpha, true, 36.0, 0, 1.5, Vec3::new(0.0, 0.9, 0.0), Vec3::new(0.55, 0.4, 0.55), 0.25, 0.14, 0.32, [0.58, 0.18, 0.88, 0.78], [0.22, 0.85, 0.25, 0.0], 0.9, false, 0.6),
        build_general_preset("NS_Game_Freeze", "Congelamento", GameplayFeedback, HybridCinematic, Player, "Status Freeze", "Cristalli di ghiaccio 3D e vapore criogenico azzurro.", MeshOctahedron, Additive, false, 0.0, 52, 1.3, Vec3::new(0.0, 1.2, 0.0), Vec3::new(0.9, 1.0, 0.9), -1.2, 0.09, 0.02, [0.55, 0.92, 1.0, 0.95], [0.88, 0.98, 1.0, 0.0], 0.5, false, 1.4),
        build_general_preset("NS_Game_Burn", "Bruciatura / DoT", GameplayFeedback, HybridCinematic, Player, "Status Burn", "Fiamme aderenti e tizzoni persistenti sul bersaglio.", RealisticFire, Additive, true, 44.0, 0, 0.8, Vec3::new(0.0, 1.5, 0.0), Vec3::new(0.45, 0.6, 0.45), 1.0, 0.22, 0.05, [1.0, 0.45, 0.08, 0.95], [0.9, 0.12, 0.02, 0.0], 1.5, false, 1.2),
        build_general_preset("NS_Game_Buff", "Potenziamento (Buff)", GameplayFeedback, StylizedAnime, Player, "Combat Buff", "Anello runico ascendente oro-ambrato di aumento attributi.", SdfRing, Additive, false, 0.0, 32, 0.95, Vec3::new(0.0, 2.2, 0.0), Vec3::new(0.5, 0.8, 0.5), 0.5, 0.55, 0.95, [1.0, 0.82, 0.22, 0.95], [1.0, 0.45, 0.12, 0.0], 0.8, false, 1.8),
        build_general_preset("NS_Game_Debuff", "Indebolimento (Debuff)", GameplayFeedback, StylizedAnime, Near, "Combat Debuff", "Catene d'ombra discendenti rosso-indaco.", VelocityStreak, Additive, false, 0.0, 36, 0.95, Vec3::new(0.0, -1.8, 0.0), Vec3::new(0.6, 0.5, 0.6), -2.0, 0.12, 0.03, [0.78, 0.12, 0.36, 0.92], [0.24, 0.05, 0.45, 0.0], 0.6, false, 0.8),
        build_general_preset("NS_Game_Stun", "Stordimento (Stun)", GameplayFeedback, StylizedAnime, GameplayCritical, "Hit Reaction", "Scintille dorate orbitanti sopra la testa del nemico stordito.", BillboardSprite, Additive, true, 32.0, 0, 0.75, Vec3::new(0.0, 0.2, 0.0), Vec3::new(0.48, 0.12, 0.48), 0.0, 0.09, 0.03, [1.0, 0.90, 0.22, 1.0], [1.0, 0.55, 0.1, 0.0], 2.2, false, 0.9),
        build_general_preset("NS_Game_ItemPickup", "Raccolta Oggetto", GameplayFeedback, StylizedAnime, Player, "Loot / Equipment", "Vortice brillante di conferma equipaggiamento/raccolta.", VelocityStreak, Additive, false, 0.0, 40, 0.65, Vec3::new(0.0, 2.4, 0.0), Vec3::splat(1.4), 0.5, 0.10, 0.02, [0.35, 0.95, 1.0, 1.0], [1.0, 0.85, 0.25, 0.0], 1.8, false, 1.5),
        build_general_preset("NS_Game_Spawn", "Spawn Entità", GameplayFeedback, HybridCinematic, Near, "Actor Spawn", "Materializzazione fotonica con anello SDF alla base.", SdfMagicCircle, Additive, false, 0.0, 44, 0.85, Vec3::new(0.0, 2.0, 0.0), Vec3::new(0.6, 1.2, 0.6), 0.4, 0.85, 1.15, [0.28, 0.88, 1.0, 0.95], [0.9, 0.98, 1.0, 0.0], 1.0, false, 1.8),
        build_general_preset("NS_Game_Despawn", "Despawn Entità", GameplayFeedback, HybridCinematic, Near, "Actor Despawn", "Evaporazione pulita in particelle luminose.", BillboardSprite, Additive, false, 0.0, 36, 0.85, Vec3::new(0.0, 1.8, 0.0), Vec3::new(0.5, 0.9, 0.5), 0.8, 0.10, 0.01, [0.65, 0.78, 1.0, 0.88], [0.3, 0.4, 0.9, 0.0], 1.4, false, 0.6),
        build_general_preset("NS_Game_Checkpoint", "Checkpoint Attivato", GameplayFeedback, StylizedAnime, GameplayCritical, "Progression", "Faro anulare ciano-oro di salvataggio progresso.", SdfMagicCircle, Additive, true, 24.0, 0, 1.4, Vec3::new(0.0, 1.5, 0.0), Vec3::new(0.4, 0.5, 0.4), 0.4, 1.1, 1.2, [0.25, 0.92, 0.85, 0.9], [1.0, 0.88, 0.35, 0.0], 0.5, false, 1.6),
        build_general_preset("NS_Game_InteractPrompt", "Indicatore Interazione", GameplayFeedback, StylizedAnime, Player, "World UI", "Anello pulsante discreto attorno a oggetti e veicoli interagibili.", SdfRing, Additive, true, 8.0, 0, 1.2, Vec3::ZERO, Vec3::new(0.05, 0.05, 0.05), 0.0, 0.45, 0.68, [0.30, 0.88, 1.0, 0.75], [0.15, 0.55, 1.0, 0.0], 0.0, false, 0.4),
        build_general_preset("NS_Game_ObjectHighlight", "Evidenziazione Oggetto", GameplayFeedback, StylizedAnime, Player, "Loot / Quest", "Scintillio dorato attorno a oggetti chiave o armi.", BillboardSprite, Additive, true, 16.0, 0, 1.4, Vec3::new(0.0, 0.45, 0.0), Vec3::splat(0.45), 0.15, 0.06, 0.015, [1.0, 0.88, 0.32, 0.88], [1.0, 0.55, 0.15, 0.0], 0.8, false, 0.5),
        build_general_preset("NS_Game_LevelUp", "Salita di Livello (Level-Up)", GameplayFeedback, StylizedAnime, GameplayCritical, "RPG Progression", "Colonna trionfale oro-azzurra con doppio cerchio runico.", SdfMagicCircle, Additive, false, 0.0, 96, 1.6, Vec3::new(0.0, 4.5, 0.0), Vec3::new(1.1, 2.2, 1.1), 0.8, 1.25, 1.85, [1.0, 0.88, 0.25, 1.0], [0.28, 0.92, 1.0, 0.0], 1.6, false, 3.6),
        build_general_preset("NS_Game_MissionComplete", "Missione Completata", GameplayFeedback, StylizedAnime, GameplayCritical, "Quest Victory", "Fuochi d'artificio energetici celebrativi a fine missione.", VelocityStreak, Additive, false, 0.0, 110, 1.8, Vec3::new(0.0, 5.2, 0.0), Vec3::splat(4.2), -3.2, 0.14, 0.03, [1.0, 0.84, 0.22, 1.0], [0.95, 0.22, 0.78, 0.0], 1.2, false, 3.4),
    ] {
        entries.push(g);
    }

    let mut descriptors = BTreeMap::new();
    let mut systems = Vec::with_capacity(entries.len());
    for (desc, sys) in entries {
        descriptors.insert(desc.id.clone(), desc);
        systems.push(sys);
    }
    (descriptors, systems)
}
