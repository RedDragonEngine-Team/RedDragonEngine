//! DragonFX Interactive 3D Showcase (`dragonfx-demo.exe`).
//!
//! Real standalone Vulkan 1.3 + egui 3D application powered directly by RedDragonEngine:
//! - Dynamically enumerates ALL assets from `DragonVaultIndex` (32 Hero VFX, 160 Standard VFX,
//!   30 Skills, 40 Materials, 24 Modules — zero hardcoded effect lists!).
//! - Two interactive modes: **Effect Laboratory** & **Free Showcase** (WASD/QE + Mouse Orbit + Zoom).
//! - Renders REAL 3D procedural geometry (beams, slashes, auras, spheres, portals, tornados,
//!   lightning, rings, crystals) + live animated 3D particles (`niagara_mesh`) + dynamic lights
//!   illuminating the 3D Arena & interactive Target Dummy!

use engine_assets::dragonvault::{
    open_default_dragonvault, ContentMetadata, DragonVaultIndex, VaultQuery,
};
use engine_core::camera::Camera;
use engine_core::material::{
    Material, MaterialBlendMode, MaterialShadingModel, PhysicalSurfaceType,
};
use engine_core::mesh::{MeshData, Vertex};
use engine_core::perf_budget::{FramePacingConfig, PresentModePreference};
use engine_core::world::{Entity, EntityId, LightComponent, LightKind, Transform};
use engine_core::EngineContext;
use engine_render::niagara::dragonfx_ultra::{QualityTier, VfxPhysicalSurface};
use engine_render::niagara::geometry_vfx::{generate_lightning_bolt, vfx_shader_mode};
use engine_render::vulkan_renderer::VulkanRenderer;
use glam::{Quat, Vec3};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, KeyEvent, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Window, WindowId};

#[derive(Clone, Copy, PartialEq, Eq)]
enum DemoMode {
    EffectLaboratory,
    FreeShowcase,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CatalogTab {
    All,
    HeroVfx,
    StandardVfx,
    Skills,
    Materials,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum EnvPreset {
    EnergyArena,
    CombatArena,
    ElementalLab,
    DestructionZone,
    AtmosphericGarden,
    MaterialStudio,
    CinematicStage,
}

impl EnvPreset {
    const ALL: [Self; 7] = [
        Self::EnergyArena,
        Self::CombatArena,
        Self::ElementalLab,
        Self::DestructionZone,
        Self::AtmosphericGarden,
        Self::MaterialStudio,
        Self::CinematicStage,
    ];
    fn label(self) -> &'static str {
        match self {
            Self::EnergyArena => "Energy Arena",
            Self::CombatArena => "Combat Arena",
            Self::ElementalLab => "Elemental Lab",
            Self::DestructionZone => "Destruction Zone",
            Self::AtmosphericGarden => "Atmospheric Garden",
            Self::MaterialStudio => "Material Studio",
            Self::CinematicStage => "Cinematic Stage",
        }
    }
    fn sun_and_fill(self) -> ([f32; 3], f32, [f32; 3], f32) {
        match self {
            Self::EnergyArena => ([0.65, 0.78, 1.0], 1.1, [0.18, 0.35, 0.75], 0.9),
            Self::CombatArena => ([1.0, 0.94, 0.86], 2.2, [0.65, 0.75, 0.95], 1.1),
            Self::ElementalLab => ([0.92, 0.96, 1.0], 1.9, [0.45, 0.65, 0.85], 1.0),
            Self::DestructionZone => ([1.0, 0.78, 0.56], 2.0, [0.55, 0.38, 0.25], 0.9),
            Self::AtmosphericGarden => ([0.72, 0.88, 0.92], 1.4, [0.22, 0.52, 0.45], 1.0),
            Self::MaterialStudio => ([1.0, 1.0, 1.0], 2.8, [0.85, 0.88, 0.95], 1.4),
            Self::CinematicStage => ([1.0, 0.85, 0.65], 1.3, [0.28, 0.22, 0.65], 1.2),
        }
    }
}

#[derive(Clone, Copy)]
struct LiveParticle {
    pos: Vec3,
    vel: Vec3,
    age: f32,
    life: f32,
    size: f32,
    seed: u32,
}

struct ActiveEffectInstance {
    preview_id: u64,
    layer_index: usize,
    asset_id: String,
    title: String,
    content_type: String,
    renderer_kind: String,
    shape_kind: String,
    profile: ParticleProfile,
    particle_style: PreviewParticleStyle,
    lightning: bool,
    origin: Vec3,
    primary_color: [f32; 3],
    secondary_color: [f32; 3],
    intensity: f32,
    scale: f32,
    speed: f32,
    duration_s: f32,
    elapsed_s: f32,
    looping: bool,
    enabled: bool,
    base_budget: usize,
    quality_profiles: [PreviewQuality; 4],
    light_intensity: f32,
    light_radius: f32,
    particles: Vec<LiveParticle>,
    mesh_entity: Option<EntityId>,
    light_entity: Option<EntityId>,
    mesh_name: String,
    mat_name: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum PreviewParticleStyle {
    Soft,
    Fire,
    Arc,
    Ring,
    Spark,
    Decal,
    Wind,
    Smoke,
    Water,
}

fn layer_has_module(layer: Option<&serde_json::Value>, module: &str) -> bool {
    layer
        .and_then(|value| value["modules"].as_array())
        .is_some_and(|modules| {
            modules
                .iter()
                .any(|id| id.as_str().and_then(|id| id.rsplit('.').next()) == Some(module))
        })
}

impl PreviewParticleStyle {
    fn for_layer(
        renderer: &str,
        shape: &str,
        layer: Option<&serde_json::Value>,
        material: Option<&serde_json::Value>,
    ) -> Self {
        let family = material.and_then(|value| value["family"].as_str());
        let material_name = material
            .and_then(|value| value["material_id"].as_str())
            .and_then(|id| id.rsplit('.').next());
        match (renderer, shape, family, material_name) {
            ("Decal", ..) => Self::Decal,
            ("Beam", ..) | (_, _, Some("Electricity"), _) => Self::Arc,
            (_, _, _, Some("ember_glow")) => Self::Spark,
            (_, _, Some("Fire"), _) => Self::Fire,
            (_, _, Some("Wind"), _) => Self::Wind,
            (_, _, Some("Smoke" | "Dust"), _) | ("Volume", ..) => Self::Smoke,
            (_, _, Some("Water"), _) => Self::Water,
            (_, "Ring", Some("Magic" | "Distortion"), _) => Self::Ring,
            _ if layer_has_module(layer, "lightning") => Self::Arc,
            _ if layer_has_module(layer, "dispersion") && renderer == "Billboard" => Self::Spark,
            _ => Self::Soft,
        }
    }

    fn shader_mode(self) -> f32 {
        match self {
            Self::Soft | Self::Smoke => vfx_shader_mode::SOFT_VOLUMETRIC,
            Self::Fire => vfx_shader_mode::REALISTIC_FIRE,
            Self::Arc => vfx_shader_mode::ELECTRIC_BEAM,
            Self::Ring => vfx_shader_mode::SDF_RING_MAGIC_CIRCLE,
            Self::Spark | Self::Water => vfx_shader_mode::SPARK_STREAK,
            Self::Decal => vfx_shader_mode::SURFACE_DECAL,
            Self::Wind => vfx_shader_mode::SPEEDLINE_DISTORTION,
        }
    }

    fn effective_style(self, profile: ParticleProfile, layer: usize, variation: f32) -> Self {
        if !matches!(profile, ParticleProfile::Helix(_)) {
            return self;
        }
        match self {
            Self::Fire if layer > 0 && variation < 0.55 => Self::Smoke,
            Self::Fire if layer > 0 && variation > 0.86 => Self::Spark,
            Self::Wind if variation < if layer > 0 { 0.78 } else { 0.37 } => Self::Smoke,
            Self::Water if layer > 0 && variation < 0.40 => Self::Soft,
            _ => self,
        }
    }

    fn quad(
        self,
        width: f32,
        variation: f32,
        camera_right: Vec3,
        camera_up: Vec3,
        forward: Vec3,
        velocity: Vec3,
        ribbon: bool,
    ) -> (Vec3, Vec3, f32) {
        let projected = (velocity - forward * velocity.dot(forward)).normalize_or_zero();
        let along = if projected == Vec3::ZERO {
            camera_up
        } else {
            projected
        };
        let across = forward.cross(along);
        match self {
            // Fire tongues rise even when the underlying vortex motion is mostly horizontal.
            Self::Fire => (
                camera_right * width * 2.8,
                (camera_up * 0.78 + along * 0.22) * width * 6.3,
                0.54,
            ),
            Self::Wind => (across * width * 0.78, along * width * 6.4, 0.38),
            Self::Water => (across * width * 0.9, along * width * 2.65, 0.64),
            Self::Arc => (along * width * 3.5, -across * width * 0.85, 0.66),
            Self::Spark => (across * width * 0.66, along * width * 2.05, 0.72),
            Self::Smoke => {
                let puff = width * (3.2 + 3.6 * variation);
                (camera_right * puff, camera_up * puff * 0.82, 0.15)
            }
            Self::Soft if ribbon => (across * width * 0.42, along * width * 2.8, 0.85),
            _ => (camera_right * width, camera_up * width, 1.0),
        }
    }
}

#[derive(Clone, Copy)]
struct PreviewQuality {
    density: f32,
    secondary_layers: bool,
    lights: bool,
}

const PREVIEW_QUALITY_NAMES: [&str; 4] = ["Low", "Medium", "High", "Ultra"];
const MAX_PREVIEW_PARTICLES: usize = 24_000;
const MAX_PREVIEW_LAYERS: usize = 96;

fn preview_quality_index(tier: QualityTier) -> usize {
    match tier {
        QualityTier::Low => 0,
        QualityTier::Medium => 1,
        QualityTier::High => 2,
        QualityTier::Ultra => 3,
    }
}

fn preview_quality_profiles(payload: &serde_json::Value) -> [PreviewQuality; 4] {
    std::array::from_fn(|index| {
        let profile = &payload["quality_profiles"][PREVIEW_QUALITY_NAMES[index]];
        PreviewQuality {
            density: profile["density_scale"]
                .as_f64()
                .map_or([0.3, 0.65, 1.0, 1.6][index], |value| {
                    value.clamp(0.0, 4.0) as f32
                }),
            secondary_layers: profile["secondary_layers"].as_bool().unwrap_or(true),
            lights: profile["lights"].as_bool().unwrap_or(true),
        }
    })
}

fn preview_color(value: &serde_json::Value) -> Option<[f32; 3]> {
    Some([
        value.get(0)?.as_f64()? as f32,
        value.get(1)?.as_f64()? as f32,
        value.get(2)?.as_f64()? as f32,
    ])
}

impl ActiveEffectInstance {
    fn visible_at(&self, quality: PreviewQuality) -> bool {
        self.enabled && (self.layer_index == 0 || quality.secondary_layers)
    }

    fn mesh_origin(&self) -> Vec3 {
        if self.renderer_kind == "Decal" {
            self.origin - Vec3::Y * 1.28
        } else {
            self.origin
        }
    }
}

#[derive(Clone, Copy)]
enum ParticleProfile {
    Beam,
    Crescent,
    Sphere,
    Helix(HelixMotion),
    Plume,
    Ring,
    Cylinder,
    Spline,
    Trail(TrailMotion),
    Teleport { converging: bool },
    Cloud,
    Free,
}

#[derive(Clone, Copy)]
enum TrailMotion {
    Energy,
    Lightning,
    LightningArc,
    Fire,
    Smoke,
    Wind,
    Ice,
    Water,
}

#[derive(Clone, Copy)]
enum HelixMotion {
    Default,
    Dragon,
    Wind,
    Tornado,
    FireTornado,
    Water,
    Smoke,
}

#[derive(Clone, Copy)]
struct HelixSpec {
    turns: f32,
    height: f32,
    base_radius: f32,
    tip_radius: f32,
    strands: u32,
    width: f32,
}

impl ParticleProfile {
    fn for_asset_layer(
        renderer: &str,
        shape: &str,
        layer: Option<&serde_json::Value>,
        first_layer: Option<&serde_json::Value>,
    ) -> Self {
        let profile = Self::for_layer(renderer, shape);
        let first = first_layer.filter(|first| {
            first
                .get("shape")
                .and_then(serde_json::Value::as_str)
                .is_some_and(|first_shape| first_shape.eq_ignore_ascii_case(shape))
        });
        let has_module = |name| {
            [layer, first].into_iter().flatten().any(|entry| {
                entry
                    .get("modules")
                    .and_then(serde_json::Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(serde_json::Value::as_str)
                    .any(|id| id.rsplit('.').next() == Some(name))
            })
        };
        if matches!(profile, Self::Cylinder) {
            if has_module("reassembly") {
                return Self::Teleport { converging: true };
            }
            if has_module("dispersion") {
                return Self::Teleport { converging: false };
            }
        }
        let material = [layer, first]
            .into_iter()
            .flatten()
            .find_map(|entry| {
                entry
                    .get("material_ref")
                    .and_then(serde_json::Value::as_str)
            })
            .and_then(|id| id.rsplit('.').next());
        if matches!(profile, Self::Helix(_)) {
            return Self::Helix(match material {
                Some("anime_energy") if has_module("filament") => HelixMotion::Dragon,
                Some("wind_vortex") if has_module("spline_motion") => HelixMotion::Wind,
                Some("wind_vortex") => HelixMotion::Tornado,
                Some("fire_stylized") => HelixMotion::FireTornado,
                Some("water_energy") => HelixMotion::Water,
                Some("smoke_dense") => HelixMotion::Smoke,
                _ => HelixMotion::Default,
            });
        }
        if !matches!(profile, Self::Cylinder | Self::Spline) || !has_module("trail") {
            return profile;
        }
        let leading_module = first
            .or(layer)
            .and_then(|entry| entry.pointer("/modules/0"))
            .and_then(serde_json::Value::as_str)
            .and_then(|id| id.rsplit('.').next());
        Self::Trail(match material {
            Some("lightning_arc") if leading_module == Some("lightning") => {
                TrailMotion::LightningArc
            }
            Some("lightning_arc") => TrailMotion::Lightning,
            Some("fire_stylized") => TrailMotion::Fire,
            Some("smoke_cel" | "dust_ground") => TrailMotion::Smoke,
            Some("wind_streak") => TrailMotion::Wind,
            Some("ice_frost") => TrailMotion::Ice,
            Some("water_splash") => TrailMotion::Water,
            _ => TrailMotion::Energy,
        })
    }

    fn uses_particle_silhouette(self) -> bool {
        matches!(
            self,
            Self::Trail(_) | Self::Teleport { .. } | Self::Helix(HelixMotion::Smoke)
        )
    }

    fn sample_phase(self, particle_phase: f32, effect_phase: f32) -> f32 {
        if matches!(self, Self::Crescent | Self::Teleport { .. }) {
            effect_phase.clamp(0.0, 1.0)
        } else {
            particle_phase
        }
    }

    fn rotation(self, elapsed_s: f32, duration_s: f32) -> Quat {
        match self {
            Self::Crescent => {
                let progress = (elapsed_s / duration_s.max(0.01)).clamp(0.0, 1.0);
                Quat::from_rotation_y(0.42 - 0.78 * progress.sqrt())
            }
            Self::Trail(_) | Self::Teleport { .. } => Quat::IDENTITY,
            Self::Helix(HelixMotion::Wind) => Quat::from_rotation_y(elapsed_s * 2.2),
            Self::Helix(HelixMotion::Tornado) => Quat::from_rotation_y(elapsed_s * 3.0),
            Self::Helix(HelixMotion::FireTornado) => Quat::from_rotation_y(elapsed_s * 2.6),
            _ => Quat::from_rotation_y(elapsed_s * 1.4),
        }
    }

    fn scale_pulse(self, elapsed_s: f32, duration_s: f32) -> f32 {
        if matches!(self, Self::Crescent) {
            let progress = (elapsed_s / duration_s.max(0.01)).clamp(0.0, 1.0);
            return 0.74 + 0.35 * (progress * 5.0).min(1.0) - 0.22 * progress.powi(3);
        }
        1.0 + 0.12 * (elapsed_s * 5.0).sin()
    }

    fn particle_size_factor(self) -> f32 {
        match self {
            Self::Crescent => 0.38,
            Self::Helix(HelixMotion::Smoke) => 0.84,
            Self::Helix(_) => 0.52,
            _ => 1.0,
        }
    }

    fn for_layer(renderer: &str, shape: &str) -> Self {
        if renderer.eq_ignore_ascii_case("Beam") || shape.eq_ignore_ascii_case("Beam") {
            Self::Beam
        } else if shape.eq_ignore_ascii_case("Arc") {
            Self::Crescent
        } else if shape.eq_ignore_ascii_case("Sphere") {
            Self::Sphere
        } else if shape.eq_ignore_ascii_case("Helix") {
            Self::Helix(HelixMotion::Default)
        } else if shape.eq_ignore_ascii_case("Cone") {
            Self::Plume
        } else if shape.eq_ignore_ascii_case("Ring") {
            Self::Ring
        } else if shape.eq_ignore_ascii_case("Cylinder") {
            Self::Cylinder
        } else if shape.eq_ignore_ascii_case("Spline") {
            Self::Spline
        } else if shape.eq_ignore_ascii_case("Box") {
            Self::Cloud
        } else {
            Self::Free
        }
    }

    fn local_position(self, seed: u32, phase: f32) -> Option<Vec3> {
        if matches!(self, Self::Free) {
            return None;
        }
        let u = fast_hash_f32(seed.wrapping_mul(747_796_405));
        let v = fast_hash_f32(seed.wrapping_mul(2_891_336_453));
        let w = fast_hash_f32(seed.wrapping_mul(1_664_525));
        let angle = u * std::f32::consts::TAU;
        match self {
            Self::Beam => {
                let radius = 0.44 + 0.07 * v;
                let along = (w + phase).fract();
                Some(Vec3::new(
                    angle.cos() * radius,
                    angle.sin() * radius,
                    -9.0 * along,
                ))
            }
            Self::Crescent => {
                let across = 0.15 + 0.7 * (v + phase * 0.35).fract();
                let progress = phase.sqrt();
                let along = progress * (0.70 + 0.30 * u) + (1.0 - progress) * (0.35 * u);
                Some(crescent_point(along, across) + Vec3::Y * 0.025)
            }
            Self::Sphere => {
                let y = 2.0 * v - 1.0;
                let planar = (1.0 - y * y).sqrt();
                Some(Vec3::new(angle.cos() * planar, y, angle.sin() * planar) * (1.06 + 0.20 * w))
            }
            Self::Helix(motion) => {
                let spec = motion.spec();
                let height = (w + phase).fract();
                let strand = seed % spec.strands;
                if matches!(motion, HelixMotion::Tornado | HelixMotion::FireTornado) {
                    let fire = matches!(motion, HelixMotion::FireTornado);
                    let turbulence = (height * 13.0 + strand as f32 * 2.0).sin()
                        * (height * 7.0 - strand as f32).cos();
                    let width = if fire {
                        0.46 + height * 0.22
                    } else {
                        0.22 + height * 0.48
                    };
                    let mut point = spec.point(
                        height,
                        strand,
                        (u - 0.5) * (0.32 + height * 0.36)
                            + turbulence * if fire { 0.31 } else { 0.16 },
                        (v - 0.5) * width + turbulence * 0.16,
                    );
                    point.y += (u - 0.5) * width;
                    return Some(point);
                }
                let spread = if matches!(motion, HelixMotion::Smoke) {
                    0.68
                } else {
                    0.23
                };
                Some(spec.point(height, strand, (u - 0.5) * 0.22, (v - 0.5) * spread))
            }
            Self::Plume => {
                let height = (w + phase).fract();
                let radius = (0.12 + 1.15 * height) * v.sqrt();
                Some(Vec3::new(
                    angle.cos() * radius,
                    height * 2.8,
                    angle.sin() * radius,
                ))
            }
            Self::Ring => {
                let radius = 1.65 + 0.26 * (v * 2.0 - 1.0);
                Some(Vec3::new(
                    angle.cos() * radius,
                    (w - 0.5) * 0.25,
                    angle.sin() * radius,
                ))
            }
            Self::Cylinder => {
                let height = (w + phase).fract();
                let radius = 0.35 + v * 0.52;
                Some(Vec3::new(
                    angle.cos() * radius,
                    (height - 0.5) * 3.2,
                    angle.sin() * radius,
                ))
            }
            Self::Spline => {
                let along = (w + phase).fract();
                Some(Vec3::new(
                    (along * std::f32::consts::TAU).sin() * 0.7 + (u - 0.5) * 0.2,
                    along * 1.7 + (v - 0.5) * 0.2,
                    -along * 4.0,
                ))
            }
            Self::Trail(motion) => Some(motion.local_position(u, v, w, phase)),
            Self::Teleport { converging } => {
                let progress = if converging { 1.0 - phase } else { phase };
                let extent = progress * progress * (3.0 - 2.0 * progress);
                let spin = angle + progress * std::f32::consts::TAU;
                let radius = 0.12 + (0.50 + 1.65 * v) * extent;
                Some(Vec3::new(
                    spin.cos() * radius,
                    (w - 0.5) * (0.4 + 3.2 * extent),
                    spin.sin() * radius,
                ))
            }
            Self::Cloud => {
                let y = 2.0 * v - 1.0;
                let planar = (1.0 - y * y).sqrt();
                let point = Vec3::new(angle.cos() * planar, y, angle.sin() * planar);
                let drift = (phase * std::f32::consts::TAU + angle).sin() * 0.25;
                Some(point * w.cbrt() * Vec3::new(1.9, 0.95, 1.2) + Vec3::X * drift)
            }
            Self::Free => None,
        }
    }
}

impl TrailMotion {
    fn local_position(self, u: f32, v: f32, w: f32, phase: f32) -> Vec3 {
        let along = (w + phase).fract();
        let x = u - 0.5;
        let y = v - 0.5;
        let wave = along * std::f32::consts::TAU;
        match self {
            Self::Energy => Vec3::new(
                wave.sin() * 0.44 + x * 0.22,
                0.45 * wave.cos() + y * 0.22,
                -5.0 * along,
            ),
            Self::Lightning => {
                // Triangle waves keep the bolt angular, with a narrow envelope around each bend.
                let bend = ((along * 5.0).fract() - 0.5).abs() * 4.0 - 1.0;
                Vec3::new(
                    bend * 0.62 + x * 0.17,
                    (bend * 0.7 + y) * 0.45,
                    -5.8 * along,
                )
            }
            Self::LightningArc => {
                let bow = (along * std::f32::consts::PI).sin();
                let kink = ((along * 8.0).fract() - 0.5).abs() * 4.0 - 1.0;
                Vec3::new(
                    kink * 0.20 + x * 0.15,
                    1.55 * bow + kink * 0.09 + y * 0.13,
                    -4.4 * along,
                )
            }
            Self::Fire => Vec3::new(
                wave.sin() * 0.3 + x * (0.2 + along),
                along.powf(1.7) * (1.2 + v),
                -4.1 * along,
            ),
            Self::Smoke => Vec3::new(
                x * (0.45 + 2.2 * along),
                0.20 + along * (0.1 + v),
                -3.4 * along,
            ),
            Self::Wind => Vec3::new(
                x * (2.1 - along),
                y * 0.18 + wave.sin() * 0.13,
                -6.2 * along,
            ),
            Self::Ice => Vec3::new(
                x.signum() * (0.24 + x.abs() * 0.9),
                y * 0.12 + 0.55 * v * along,
                -4.8 * along,
            ),
            Self::Water => Vec3::new(
                x * along * 1.6,
                (along * std::f32::consts::PI).sin() * (0.28 + 0.57 * v),
                -4.5 * along,
            ),
        }
    }
}

const CRESCENT_ANGLE: f32 = 165.0 * std::f32::consts::PI / 180.0;
const CRESCENT_INNER: f32 = 1.2;
const CRESCENT_OUTER: f32 = 2.4;

fn slash_rotations(id: &str) -> &'static [f32] {
    if id.contains("cross_slash") {
        &[-0.75, 0.75]
    } else if id.contains("multi_slash") || id.contains("blade_combo") {
        &[-0.95, 0.0, 0.95]
    } else if id.contains("vertical_slash") {
        &[std::f32::consts::FRAC_PI_2]
    } else if id.contains("diagonal_slash") {
        &[0.75]
    } else {
        &[0.0]
    }
}

fn particle_in_effect(
    profile: ParticleProfile,
    asset_id: &str,
    seed: u32,
    phase: f32,
) -> Option<Vec3> {
    let local = profile.local_position(seed, phase)?;
    if matches!(profile, ParticleProfile::Crescent) {
        let rotations = slash_rotations(asset_id);
        Some(crescent_rotation(rotations[seed as usize % rotations.len()]) * local)
    } else {
        Some(local)
    }
}

fn crescent_point(along: f32, across: f32) -> Vec3 {
    let angle = (along - 0.5) * CRESCENT_ANGLE;
    let width = (along * std::f32::consts::PI).sin() * across;
    let radius = CRESCENT_INNER + (CRESCENT_OUTER - CRESCENT_INNER) * width;
    Vec3::new(angle.cos() * radius, 0.12 * width, angle.sin() * radius)
}

fn crescent_rotation(roll: f32) -> Quat {
    Quat::from_rotation_y(std::f32::consts::FRAC_PI_2) * Quat::from_rotation_x(roll)
}

fn is_weapon_crescent(inst: &ActiveEffectInstance) -> bool {
    if !matches!(inst.profile, ParticleProfile::Crescent) {
        return false;
    }
    let slug = inst.asset_id.rsplit('.').next().unwrap_or(&inst.asset_id);
    slug.contains("slash") || slug.contains("blade") || slug == "sword_trail"
}

fn weapon_stroke_age(index: usize, phase: f32) -> Option<f32> {
    let delay = index as f32 * 0.09;
    (phase >= delay).then(|| (phase - delay) / (1.0 - delay))
}

fn append_weapon_ribbons(
    inst: &ActiveEffectInstance,
    view_forward: Vec3,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    const STEPS: u32 = 36;
    let duration = inst.duration_s.max(0.01);
    let phase = (inst.elapsed_s / duration).clamp(0.0, 1.0);
    let swing = inst.profile.rotation(inst.elapsed_s, duration);
    let scale = inst.scale * inst.profile.scale_pulse(inst.elapsed_s, duration);
    let primary = Vec3::from_array(inst.primary_color);
    let secondary = Vec3::from_array(inst.secondary_color);
    let strength = (inst.intensity * 0.22).clamp(0.2, 1.4);
    for (index, &roll) in slash_rotations(&inst.asset_id).iter().enumerate() {
        let Some(age) = weapon_stroke_age(index, phase) else {
            continue;
        };
        let launch = (age / 0.38).clamp(0.0, 1.0);
        let head = 0.18 + 0.82 * (1.0 - (1.0 - launch).powi(2));
        let tail = ((age - 0.12) / 0.88).clamp(0.0, 1.0).powf(1.4);
        let fade_in = (0.25 + 9.0 * age).min(1.0);
        let alpha = fade_in * (1.0 - age).powf(0.9) * strength.min(1.0);
        if head - tail < 0.01 || alpha < 0.02 {
            continue;
        }
        let orientation = swing * crescent_rotation(roll);
        let base = vertices.len() as u32;
        for step in 0..=STEPS {
            let u = step as f32 / STEPS as f32;
            // Mode 2 treats U=0 as the hot leading edge.
            let along = head + (tail - head) * u;
            let local = crescent_point(along, 0.48);
            let center = inst.origin + orientation * (local * scale);
            let tangent = (orientation
                * (crescent_point((along + 0.01).min(1.0), 0.48)
                    - crescent_point((along - 0.01).max(0.0), 0.48)))
            .normalize_or_zero();
            let radial = orientation * Vec3::new(local.x, 0.0, local.z).normalize_or_zero();
            let facing = tangent.cross(view_forward).normalize_or_zero();
            let facing = if radial.dot(facing) < 0.0 {
                -facing
            } else {
                facing
            };
            // An edge-on blade keeps a narrow camera-facing core without changing its sweep path.
            let side = radial.lerp(facing, 0.38).normalize_or_zero();
            let center_taper = (along * std::f32::consts::PI).sin().max(0.0).sqrt();
            let tip_taper = (u * (1.0 - u)).sqrt() * 2.0;
            let width = scale * (0.035 + 0.48 * center_taper * tip_taper * (1.0 - 0.64 * u));
            let color = (primary.lerp(secondary, u * 0.56) * strength).clamp(Vec3::ZERO, Vec3::ONE);
            for v in [0.0, 1.0] {
                vertices.push(Vertex {
                    position: (center + side * width * (v - 0.5)).to_array(),
                    normal: [2.0, 0.0, 0.0],
                    uv: [u, v],
                    color: [color.x, color.y, color.z, alpha * (1.0 - u * 0.45)],
                });
            }
            if step < STEPS {
                let i = base + step * 2;
                indices.extend_from_slice(&[i, i + 1, i + 2, i + 2, i + 1, i + 3]);
            }
        }
    }
}

impl HelixMotion {
    fn spec(self) -> HelixSpec {
        let (turns, height, base_radius, tip_radius, strands, width) = match self {
            Self::Default => (2.0, 3.4, 0.62, 1.23, 3, 0.17),
            Self::Dragon => (1.45, 3.7, 0.48, 1.30, 1, 0.29),
            Self::Wind => (1.20, 3.2, 1.00, 1.36, 2, 0.15),
            Self::Tornado => (1.75, 4.0, 0.35, 1.49, 3, 0.15),
            Self::FireTornado => (1.40, 4.3, 0.58, 1.33, 2, 0.21),
            Self::Water => (2.10, 3.2, 1.16, 0.66, 2, 0.23),
            Self::Smoke => (1.10, 3.8, 0.55, 1.26, 2, 0.20),
        };
        HelixSpec {
            turns,
            height,
            base_radius,
            tip_radius,
            strands,
            width,
        }
    }
}

impl HelixSpec {
    fn radius(self, progress: f32) -> f32 {
        self.base_radius + (self.tip_radius - self.base_radius) * progress
    }

    fn point(self, progress: f32, strand: u32, azimuth_offset: f32, radial_offset: f32) -> Vec3 {
        let angle = (progress * self.turns + strand as f32 / self.strands as f32)
            * std::f32::consts::TAU
            + azimuth_offset;
        let radius = self.radius(progress) + radial_offset;
        Vec3::new(
            angle.cos() * radius,
            -0.5 + progress * self.height,
            angle.sin() * radius,
        )
    }
}

fn make_helix_ribbons(name: &str, motion: HelixMotion) -> MeshData {
    let spec = motion.spec();
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    const STEPS: u32 = 80;
    for strand in 0..spec.strands {
        let base = vertices.len() as u32;
        for step in 0..=STEPS {
            let u = step as f32 / STEPS as f32;
            let center = spec.point(u, strand, 0.0, 0.0);
            let radial = Vec3::new(center.x, 0.0, center.z).normalize_or_zero();
            let taper = (u * std::f32::consts::PI).sin().max(0.0).sqrt();
            let width = spec.width * (0.18 + 0.82 * taper);
            for side in [0.0, 1.0] {
                // Tilt the ribbon edge upward so it remains visible from the laboratory's low orbit.
                let point = center + (Vec3::Y + radial * 0.32) * width * (side - 0.5);
                vertices.push(Vertex {
                    position: point.to_array(),
                    normal: radial.to_array(),
                    uv: [u, side],
                    color: [1.0; 4],
                });
            }
            if step < STEPS {
                let v = base + step * 2;
                indices.extend_from_slice(&[v, v + 1, v + 2, v + 2, v + 1, v + 3]);
            }
        }
    }
    MeshData::new(name, vertices, indices)
}

#[inline]
fn fast_hash_f32(mut x: u32) -> f32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    (x & 0x00FF_FFFF) as f32 / 16_777_215.0
}

fn palette_for_family(family: &str, slug: &str) -> ([f32; 3], [f32; 3]) {
    let f = family.to_lowercase();
    let s = slug.to_lowercase();
    if s.contains("crimson") || s.contains("eclipse") || s.contains("slash") {
        ([1.0, 0.14, 0.24], [0.22, 0.02, 0.18])
    } else if s.contains("solar") || s.contains("gold") || s.contains("thunder_god") {
        ([1.0, 0.88, 0.28], [1.0, 0.42, 0.04])
    } else if s.contains("void")
        || s.contains("portal")
        || s.contains("gravity")
        || s.contains("reality")
    {
        ([0.62, 0.14, 1.0], [0.12, 0.02, 0.32])
    } else if f.contains("fire")
        || s.contains("fire")
        || s.contains("inferno")
        || s.contains("phoenix")
    {
        ([1.0, 0.52, 0.08], [0.95, 0.12, 0.02])
    } else if f.contains("ice") || s.contains("ice") || s.contains("frost") || s.contains("snow") {
        ([0.62, 0.94, 1.0], [0.18, 0.56, 0.98])
    } else if f.contains("water") || s.contains("water") {
        ([0.16, 0.84, 0.96], [0.06, 0.36, 0.78])
    } else if f.contains("lightning") || s.contains("lightning") || s.contains("electric") {
        ([0.55, 0.88, 1.0], [0.25, 0.42, 1.0])
    } else if f.contains("smoke") || f.contains("dust") || s.contains("smoke") || s.contains("sand")
    {
        ([0.74, 0.70, 0.64], [0.28, 0.26, 0.25])
    } else if f.contains("magic")
        || f.contains("cosmic")
        || s.contains("arcane")
        || s.contains("heal")
    {
        ([0.36, 0.95, 0.68], [0.48, 0.22, 1.0])
    } else if f.contains("wind") || s.contains("wind") || s.contains("sonic") {
        ([0.82, 0.96, 1.0], [0.42, 0.78, 0.92])
    } else {
        ([0.24, 0.84, 1.0], [0.10, 0.32, 0.96])
    }
}

fn make_uv_sphere(name: &str, radius: f32, rings: u32, sectors: u32) -> MeshData {
    let mut verts = Vec::new();
    let mut inds = Vec::new();
    for r in 0..=rings {
        let v = r as f32 / rings as f32;
        let phi = v * std::f32::consts::PI;
        for s in 0..=sectors {
            let u = s as f32 / sectors as f32;
            let theta = u * std::f32::consts::TAU;
            let n = Vec3::new(phi.sin() * theta.cos(), phi.cos(), phi.sin() * theta.sin());
            verts.push(Vertex {
                position: (n * radius).to_array(),
                normal: n.to_array(),
                uv: [u, v],
                color: [1.0; 4],
            });
        }
    }
    let stride = sectors + 1;
    for r in 0..rings {
        for s in 0..sectors {
            let a = r * stride + s;
            let b = a + stride;
            inds.extend_from_slice(&[a, b, a + 1, a + 1, b, b + 1]);
        }
    }
    MeshData::new(name, verts, inds)
}

fn make_cylinder(name: &str, radius: f32, height: f32, segs: u32, taper_top: f32) -> MeshData {
    let mut verts = Vec::new();
    let mut inds = Vec::new();
    let half = height * 0.5;
    for i in 0..=segs {
        let u = i as f32 / segs as f32;
        let a = u * std::f32::consts::TAU;
        let (c, s) = (a.cos(), a.sin());
        verts.push(Vertex {
            position: [c * radius, -half, s * radius],
            normal: [c, 0.0, s],
            uv: [u, 0.0],
            color: [1.0; 4],
        });
        verts.push(Vertex {
            position: [c * radius * taper_top, half, s * radius * taper_top],
            normal: [c, 0.0, s],
            uv: [u, 1.0],
            color: [1.0; 4],
        });
    }
    for i in 0..segs {
        let b = i * 2;
        inds.extend_from_slice(&[b, b + 1, b + 2, b + 2, b + 1, b + 3]);
    }
    MeshData::new(name, verts, inds)
}

fn make_torus(name: &str, major: f32, minor: f32, maj_s: u32, min_s: u32) -> MeshData {
    let mut verts = Vec::new();
    let mut inds = Vec::new();
    for i in 0..=maj_s {
        let u = i as f32 / maj_s as f32;
        let a = u * std::f32::consts::TAU;
        let center = Vec3::new(a.cos() * major, 0.0, a.sin() * major);
        for j in 0..=min_s {
            let v = j as f32 / min_s as f32;
            let b = v * std::f32::consts::TAU;
            let n = Vec3::new(a.cos() * b.cos(), b.sin(), a.sin() * b.cos());
            verts.push(Vertex {
                position: (center + n * minor).to_array(),
                normal: n.to_array(),
                uv: [u, v],
                color: [1.0; 4],
            });
        }
    }
    let stride = min_s + 1;
    for i in 0..maj_s {
        for j in 0..min_s {
            let a = i * stride + j;
            let b = a + stride;
            inds.extend_from_slice(&[a, b, a + 1, a + 1, b, b + 1]);
        }
    }
    MeshData::new(name, verts, inds)
}

fn make_crescent_slash(name: &str, segs: u32) -> MeshData {
    let mut verts = Vec::new();
    let mut inds = Vec::new();
    for i in 0..=segs {
        let t = i as f32 / segs as f32;
        for across in [0.0, 1.0] {
            verts.push(Vertex {
                position: crescent_point(t, across).to_array(),
                normal: Vec3::Y.to_array(),
                uv: [t, across],
                color: [1.0; 4],
            });
        }
    }
    for i in 0..segs {
        let b = i * 2;
        inds.extend_from_slice(&[b, b + 1, b + 2, b + 2, b + 1, b + 3]);
    }
    MeshData::new(name, verts, inds)
}

fn build_procedural_vfx_mesh(inst: &ActiveEffectInstance) -> MeshData {
    let r = inst.renderer_kind.to_lowercase();
    let s = inst.shape_kind.to_lowercase();
    let sc = 1.0;

    if inst.content_type == "vfx_material" {
        return make_uv_sphere(&inst.mesh_name, 1.15 * sc, 18, 28);
    }
    if r.contains("beam") || s.contains("beam") {
        let mut m = make_cylinder(&inst.mesh_name, 0.42, 9.0, 20, 1.0);
        let rot = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
        for v in &mut m.vertices {
            let p = rot * Vec3::from_array(v.position) + Vec3::new(0.0, 0.0, -4.5 * sc);
            let n = (rot * Vec3::from_array(v.normal)).normalize_or_zero();
            v.position = p.to_array();
            v.normal = n.to_array();
        }
        m.recalculate_bounds();
        return m;
    }
    if s == "arc" {
        let mesh = make_crescent_slash(&inst.mesh_name, 28);
        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        for &angle in slash_rotations(&inst.asset_id) {
            let rotation = crescent_rotation(angle);
            let base = vertices.len() as u32;
            vertices.extend(mesh.vertices.iter().map(|vertex| {
                let mut vertex = vertex.clone();
                vertex.position = (rotation * Vec3::from_array(vertex.position)).to_array();
                vertex.normal = (rotation * Vec3::from_array(vertex.normal)).to_array();
                vertex
            }));
            indices.extend(mesh.indices.iter().map(|index| base + index));
        }
        return MeshData::new(&inst.mesh_name, vertices, indices);
    }
    if inst.lightning {
        let segs = generate_lightning_bolt(
            Vec3::new(0.0, 0.5, 0.0),
            Vec3::new(0.0, 0.6, -5.5 * sc),
            4,
            0.55 * sc,
            0.35,
            1337,
        );
        let mut verts = Vec::with_capacity(segs.len() * 4);
        let mut inds = Vec::with_capacity(segs.len() * 6);
        for seg in segs {
            let base = verts.len() as u32;
            let side = Vec3::new(0.0, seg.thickness.max(0.06) * sc, 0.0);
            let col = [
                inst.primary_color[0],
                inst.primary_color[1],
                inst.primary_color[2],
                1.0,
            ];
            verts.push(Vertex {
                position: (seg.start - side).to_array(),
                normal: [0.0, 1.0, 0.0],
                uv: [0.0, 0.0],
                color: col,
            });
            verts.push(Vertex {
                position: (seg.start + side).to_array(),
                normal: [0.0, 1.0, 0.0],
                uv: [0.0, 1.0],
                color: col,
            });
            verts.push(Vertex {
                position: (seg.end + side).to_array(),
                normal: [0.0, 1.0, 0.0],
                uv: [1.0, 1.0],
                color: col,
            });
            verts.push(Vertex {
                position: (seg.end - side).to_array(),
                normal: [0.0, 1.0, 0.0],
                uv: [1.0, 0.0],
                color: col,
            });
            inds.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
        if !verts.is_empty() {
            return MeshData::new(&inst.mesh_name, verts, inds);
        }
    }
    if s == "ring" {
        let mut mesh = make_torus(&inst.mesh_name, 1.65 * sc, 0.22 * sc, 32, 14);
        if r == "decal" {
            for vertex in &mut mesh.vertices {
                vertex.position[1] *= 0.1;
            }
            mesh.recalculate_bounds();
        }
        return mesh;
    }
    if let ParticleProfile::Helix(motion) = inst.profile {
        return make_helix_ribbons(&inst.mesh_name, motion);
    }
    if s == "cylinder" {
        return make_cylinder(&inst.mesh_name, 0.86 * sc, 3.2 * sc, 20, 1.0);
    }
    if s == "cone" {
        let mut mesh = make_cylinder(&inst.mesh_name, 0.12 * sc, 2.8 * sc, 20, 10.6);
        for vertex in &mut mesh.vertices {
            vertex.position[1] += 1.4 * sc;
        }
        mesh.recalculate_bounds();
        return mesh;
    }
    if s == "box" {
        let mut mesh = MeshData::cube(2.0 * sc);
        mesh.name.clone_from(&inst.mesh_name);
        return mesh;
    }
    make_uv_sphere(&inst.mesh_name, 1.05 * sc, 16, 24)
}

struct SkillPreview {
    phases: std::collections::VecDeque<(ContentMetadata, f32, bool)>,
    remaining: f32,
    offset: Vec3,
    effect: Option<u64>,
}

struct DragonFxDemoApp {
    ctx: EngineContext,
    vault: DragonVaultIndex,
    window: Option<Arc<Window>>,
    renderer: Option<VulkanRenderer>,
    egui_ctx: egui::Context,
    camera: Camera,

    // Interactive state
    mode: DemoMode,
    tab: CatalogTab,
    env: EnvPreset,
    surface: VfxPhysicalSurface,
    quality: QualityTier,
    search_text: String,
    selected_asset_id: Option<String>,
    multi_effect_mode: bool,
    paused: bool,
    cinematic_mode: bool,
    cinematic_timer: f32,

    // Live editable parameters applied to newly spawned or selected active effect
    edit_primary: [f32; 3],
    edit_secondary: [f32; 3],
    edit_intensity: f32,
    edit_scale: f32,
    edit_speed: f32,
    edit_duration: f32,

    // Active VFX instances + scene anchors
    active_effects: Vec<ActiveEffectInstance>,
    next_preview_id: u64,
    edit_preview_id: Option<u64>,
    skill_previews: Vec<SkillPreview>,
    target_dummy_id: Option<EntityId>,
    target_dummy_pos: Vec3,
    target_dummy_vel: Vec3,
    target_dummy_hit_flash: f32,
    sun_light_id: Option<EntityId>,
    fill_light_id: Option<EntityId>,
    camera_shake: f32,

    // Orbit & free-cam controls
    orbit_yaw: f32,
    orbit_pitch: f32,
    orbit_dist: f32,
    orbit_center: Vec3,
    right_mouse_down: bool,
    last_cursor: Option<(f64, f64)>,
    keys_held: HashSet<KeyCode>,
    egui_events: Vec<egui::Event>,
    modifiers: egui::Modifiers,

    // Telemetry
    last_frame: Instant,
    fps_smooth: f32,
    last_frame_ms: f32,
    last_cpu_ms: f32,
    gpu_name: String,
    status_toast: String,
    frame_counter: u64,
    capture_dir: Option<PathBuf>,
    capture_catalog: bool,
    capture_temporal: Option<Vec<String>>,
    capture_error: Option<anyhow::Error>,
}

const TEMPORAL_CAPTURE_DT: f32 = 1.0 / 60.0;

fn temporal_sample_frames(duration_s: f32) -> Vec<u32> {
    let last = ((duration_s / TEMPORAL_CAPTURE_DT).ceil() as u32)
        .saturating_sub(1)
        .max(1);
    let mut frames = vec![1, last.div_ceil(3), (last * 2).div_ceil(3), last];
    frames.dedup();
    frames
}

#[derive(serde::Serialize)]
struct TemporalSample {
    asset_id: String,
    effect_id: String,
    phase: usize,
    duration_s: f32,
    frame: u32,
    elapsed_s: f32,
    layer_count: usize,
    particle_count: usize,
    particle_mesh_vertices: usize,
    file: String,
}

impl DragonFxDemoApp {
    fn new(capture_dir: Option<PathBuf>, capture_catalog: bool) -> Self {
        let ctx = EngineContext::new();
        ctx.logger.set_stdout(false);
        let vault = open_default_dragonvault(None).unwrap_or_else(|_| DragonVaultIndex::new());

        let mut camera = Camera::default();
        camera.position = Vec3::new(0.0, 3.6, 10.5);
        camera.target = Vec3::new(0.0, 1.4, 0.0);

        Self {
            ctx,
            vault,
            window: None,
            renderer: None,
            egui_ctx: egui::Context::default(),
            camera,
            mode: DemoMode::EffectLaboratory,
            tab: CatalogTab::HeroVfx,
            env: EnvPreset::EnergyArena,
            surface: VfxPhysicalSurface::Metal,
            quality: QualityTier::High,
            search_text: String::new(),
            selected_asset_id: None,
            multi_effect_mode: false,
            paused: false,
            cinematic_mode: false,
            cinematic_timer: 0.0,
            edit_primary: [0.24, 0.84, 1.0],
            edit_secondary: [0.10, 0.32, 0.96],
            edit_intensity: 5.5,
            edit_scale: 1.0,
            edit_speed: 1.0,
            edit_duration: 3.5,
            active_effects: Vec::new(),
            next_preview_id: 0,
            edit_preview_id: None,
            skill_previews: Vec::new(),
            target_dummy_id: None,
            target_dummy_pos: Vec3::new(0.0, 1.1, -4.5),
            target_dummy_vel: Vec3::ZERO,
            target_dummy_hit_flash: 0.0,
            sun_light_id: None,
            fill_light_id: None,
            camera_shake: 0.0,
            orbit_yaw: 0.35,
            orbit_pitch: 0.28,
            orbit_dist: 10.5,
            orbit_center: Vec3::new(0.0, 1.4, -1.0),
            right_mouse_down: false,
            last_cursor: None,
            keys_held: HashSet::new(),
            egui_events: Vec::new(),
            modifiers: egui::Modifiers::default(),
            last_frame: Instant::now(),
            fps_smooth: 60.0,
            last_frame_ms: 16.6,
            last_cpu_ms: 1.0,
            gpu_name: String::new(),
            status_toast:
                "DragonFX Showcase 3D pronto — seleziona qualsiasi effetto da DragonVault!".into(),
            frame_counter: 0,
            capture_dir,
            capture_catalog,
            capture_temporal: None,
            capture_error: None,
        }
    }

    fn capture_temporal_frames(
        &mut self,
        dir: &Path,
        targets: &[String],
        ppp: f32,
    ) -> anyhow::Result<()> {
        let is_visual = |record: &&ContentMetadata| {
            matches!(
                record.content_type.as_str(),
                "vfx" | "skill" | "vfx_material"
            )
        };
        let mut records: Vec<ContentMetadata> = if targets.is_empty() {
            self.vault
                .all_records()
                .iter()
                .filter(is_visual)
                .cloned()
                .collect()
        } else {
            targets
                .iter()
                .map(|id| {
                    self.vault
                        .get(id)
                        .filter(is_visual)
                        .cloned()
                        .ok_or_else(|| anyhow::anyhow!("No visual DragonVault asset '{id}'"))
                })
                .collect::<anyhow::Result<_>>()?
        };
        records.sort_by(|a, b| a.id.cmp(&b.id));
        records.dedup_by(|a, b| a.id == b.id);
        anyhow::ensure!(!records.is_empty(), "No visual DragonVault assets found");
        std::fs::create_dir_all(dir)?;
        anyhow::ensure!(
            std::fs::read_dir(dir)?.next().is_none(),
            "Temporal capture directory must be empty: {}",
            dir.display(),
        );

        let reference_file = "empty-arena.png";
        self.clear_all_effects();
        self.update_simulation(TEMPORAL_CAPTURE_DT);
        let renderer = self.renderer.as_mut().expect("temporal capture renderer");
        renderer.elapsed_time = 0.0;
        renderer.request_screenshot_png(&self.ctx, &dir.join(reference_file))?;
        renderer.render_frame(&self.ctx, &self.camera, None, None, &[], ppp, 0.0)?;

        let mut samples = Vec::new();
        for meta in records {
            anyhow::ensure!(
                !meta.id.is_empty()
                    && meta
                        .id
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'-' | b'_')),
                "Asset identifier cannot be used in a capture filename: '{}'",
                meta.id,
            );
            let expected_phases = if meta.content_type == "skill" {
                Self::read_vault_payload(&meta)
                    .and_then(|payload| payload.get("phases")?.as_array().map(Vec::len))
                    .ok_or_else(|| anyhow::anyhow!("Missing phases for {}", meta.id))?
            } else {
                1
            };
            self.clear_all_effects();
            self.spawn_vault_asset(&meta, Vec3::ZERO);
            let mut phase = 1;
            loop {
                let effect_id = self
                    .active_effects
                    .first()
                    .ok_or_else(|| {
                        anyhow::anyhow!("{} phase {phase} did not spawn a layer", meta.id)
                    })?
                    .asset_id
                    .clone();
                let duration_s = self.skill_phase_remaining().unwrap_or_else(|| {
                    self.active_effects
                        .iter()
                        .map(|layer| layer.duration_s)
                        .fold(0.0, f32::max)
                });
                anyhow::ensure!(
                    duration_s.is_finite() && duration_s > 0.0,
                    "{} phase {phase} has invalid duration {duration_s}",
                    meta.id,
                );
                let mut simulated = 0;
                for frame in temporal_sample_frames(duration_s.min(12.0)) {
                    for _ in simulated..frame {
                        self.frame_counter += 1;
                        self.update_simulation(TEMPORAL_CAPTURE_DT);
                    }
                    simulated = frame;
                    let file = format!("{}.phase-{phase:02}.frame-{frame:04}.png", meta.id);
                    let elapsed_s = frame as f32 * TEMPORAL_CAPTURE_DT;
                    let mesh = self.build_live_particle_mesh();
                    let renderer = self.renderer.as_mut().expect("temporal capture renderer");
                    // Set phase-local shader time explicitly because intermediate frames are not rendered.
                    renderer.elapsed_time = elapsed_s;
                    renderer.request_screenshot_png(&self.ctx, &dir.join(&file))?;
                    renderer.render_frame(
                        &self.ctx,
                        &self.camera,
                        None,
                        Some(&mesh),
                        &[],
                        ppp,
                        0.0,
                    )?;
                    samples.push(TemporalSample {
                        asset_id: meta.id.clone(),
                        effect_id: effect_id.clone(),
                        phase,
                        duration_s,
                        frame,
                        elapsed_s,
                        layer_count: self.active_effects.len(),
                        particle_count: self
                            .active_effects
                            .iter()
                            .map(|layer| layer.particles.len())
                            .sum(),
                        particle_mesh_vertices: mesh.vertices.len(),
                        file,
                    });
                }
                if !self.play_next_skill_phase() {
                    break;
                }
                phase += 1;
            }
            anyhow::ensure!(
                phase == expected_phases,
                "{} rendered {phase} of {expected_phases} declared phases",
                meta.id,
            );
        }

        // Renderer teardown waits for the remaining frame-owned screenshot readbacks.
        drop(self.renderer.take());
        for file in
            std::iter::once(reference_file).chain(samples.iter().map(|sample| sample.file.as_str()))
        {
            let path = dir.join(file);
            image::image_dimensions(&path).map_err(|error| {
                anyhow::anyhow!("Invalid screenshot {}: {error}", path.display())
            })?;
        }
        let index = serde_json::json!({
            "schema_version": 1,
            "simulation_hz": 60,
            "shader_clock": "phase_elapsed_s",
            "preview_duration_limit_s": 12,
            "reference_file": reference_file,
            "gpu": self.gpu_name,
            "samples": samples,
        });
        std::fs::write(
            dir.join("temporal-capture.json"),
            serde_json::to_vec_pretty(&index)?,
        )?;
        Ok(())
    }

    fn build_arena_scene(&mut self) {
        {
            let mut mats = self.ctx.materials.write();
            let mut floor_mat = Material::preset("demo_arena_floor", PhysicalSurfaceType::Metal);
            floor_mat.base_color = [0.12, 0.14, 0.18, 1.0];
            floor_mat.roughness = 0.42;
            floor_mat.metallic = 0.35;
            mats.insert(floor_mat);

            let mut pillar_mat = Material::preset("demo_pillar", PhysicalSurfaceType::Concrete);
            pillar_mat.base_color = [0.18, 0.20, 0.26, 1.0];
            pillar_mat.roughness = 0.55;
            pillar_mat.metallic = 0.2;
            mats.insert(pillar_mat);

            let mut dummy_mat = Material::preset("demo_dummy", PhysicalSurfaceType::Metal);
            dummy_mat.base_color = [0.85, 0.42, 0.18, 1.0];
            dummy_mat.roughness = 0.38;
            dummy_mat.metallic = 0.15;
            mats.insert(dummy_mat);
        }

        let mut w = self.ctx.world.write();
        w.entities.clear();
        w.invalidate_caches();

        // Arena floor
        let mut floor = Entity::new("ArenaFloor").with_mesh("plane", "demo_arena_floor");
        floor.transform = Transform {
            position: Vec3::new(0.0, 0.0, 0.0),
            rotation: Quat::IDENTITY,
            scale: Vec3::new(18.0, 1.0, 18.0),
        };
        w.spawn(floor);

        // 8 perimeter arena pillars for spatial depth & dynamic light reflections
        for i in 0..8 {
            let ang = (i as f32 / 8.0) * std::f32::consts::TAU;
            let mut pil =
                Entity::new(format!("ArenaPillar_{}", i)).with_mesh("cube", "demo_pillar");
            pil.transform = Transform {
                position: Vec3::new(ang.cos() * 11.5, 2.5, ang.sin() * 11.5),
                rotation: Quat::from_rotation_y(-ang),
                scale: Vec3::new(0.9, 5.0, 0.9),
            };
            w.spawn(pil);
        }

        // Interactive Target Dummy
        let mut dummy = Entity::new("TargetDummy").with_mesh("cube", "demo_dummy");
        dummy.transform = Transform {
            position: self.target_dummy_pos,
            rotation: Quat::IDENTITY,
            scale: Vec3::new(0.85, 2.1, 0.85),
        };
        self.target_dummy_id = Some(w.spawn(dummy));

        // Main Directional Sun + Fill Point Light
        let (sun_col, sun_int, fill_col, fill_int) = self.env.sun_and_fill();
        let mut sun = Entity::new("ArenaSun");
        sun.transform.position = Vec3::new(8.0, 14.0, 6.0);
        sun.light = Some(LightComponent {
            kind: LightKind::Directional,
            color: sun_col,
            intensity: sun_int,
            radius: 80.0,
            inner_cone_deg: 25.0,
            outer_cone_deg: 45.0,
            rect_width: 1.0,
            rect_height: 1.0,
            cast_shadows: true,
            ..Default::default()
        });
        self.sun_light_id = Some(w.spawn(sun));

        let mut fill = Entity::new("ArenaFill");
        fill.transform.position = Vec3::new(-7.0, 5.5, 5.0);
        fill.light = Some(LightComponent {
            kind: LightKind::Point,
            color: fill_col,
            intensity: fill_int,
            radius: 28.0,
            inner_cone_deg: 25.0,
            outer_cone_deg: 45.0,
            rect_width: 1.0,
            rect_height: 1.0,
            cast_shadows: false,
            ..Default::default()
        });
        self.fill_light_id = Some(w.spawn(fill));
    }

    fn apply_env_lighting(&mut self) {
        let (sun_col, sun_int, fill_col, fill_int) = self.env.sun_and_fill();
        let mut w = self.ctx.world.write();
        if let Some(sid) = self.sun_light_id {
            if let Some(e) = w.get_mut(sid) {
                if let Some(l) = e.light.as_mut() {
                    l.color = sun_col;
                    l.intensity = sun_int;
                }
            }
        }
        if let Some(fid) = self.fill_light_id {
            if let Some(e) = w.get_mut(fid) {
                if let Some(l) = e.light.as_mut() {
                    l.color = fill_col;
                    l.intensity = fill_int;
                }
            }
        }
    }

    fn clear_all_effects(&mut self) {
        self.edit_preview_id = None;
        while let Some(inst) = self.active_effects.pop() {
            self.release_preview_layer(inst);
        }
    }

    fn remove_effect_preview(&mut self, preview_id: u64) {
        if self.edit_preview_id == Some(preview_id) {
            self.edit_preview_id = None;
        }
        for index in (0..self.active_effects.len()).rev() {
            if self.active_effects[index].preview_id == preview_id {
                let inst = self.active_effects.remove(index);
                self.release_preview_layer(inst);
            }
        }
        self.refresh_preview_quality();
    }

    fn release_preview_layer(&self, inst: ActiveEffectInstance) {
        {
            let mut world = self.ctx.world.write();
            if let Some(id) = inst.mesh_entity {
                world.despawn(id);
            }
            if let Some(id) = inst.light_entity {
                world.despawn(id);
            }
        }
        if inst.mesh_entity.is_some() {
            self.ctx.remove_mesh(&inst.mesh_name);
            self.ctx.materials.write().remove(&inst.mat_name);
        }
    }

    fn spawn_vault_asset(&mut self, meta: &ContentMetadata, offset: Vec3) {
        if meta.content_type == "vfx_module" {
            self.status_toast = format!("{}: modulo da usare in un layer VFX", meta.title);
            return;
        }
        if !self.multi_effect_mode {
            self.skill_previews.clear();
        }
        if meta.content_type != "skill" {
            self.spawn_visual_asset(meta, offset);
            return;
        }
        let Some(payload) = Self::read_vault_payload(meta) else {
            self.status_toast = format!("Skill illeggibile: {}", meta.id);
            return;
        };
        let Some(phases) = payload.get("phases").and_then(|value| value.as_array()) else {
            self.status_toast = format!("Skill senza fasi: {}", meta.id);
            return;
        };
        let mut queued = std::collections::VecDeque::new();
        for phase in phases {
            let Some(id) = phase.get("vfx_asset_id").and_then(|value| value.as_str()) else {
                continue;
            };
            if let Some(effect) = self
                .vault
                .get(id)
                .filter(|effect| effect.content_type == "vfx")
            {
                let duration = phase
                    .get("duration_s")
                    .and_then(|value| value.as_f64())
                    .unwrap_or(0.5);
                let hits_target = phase
                    .get("hitbox_radius_m")
                    .and_then(|value| value.as_f64())
                    .is_some_and(|radius| radius > 0.0);
                queued.push_back((effect.clone(), duration.max(0.016) as f32, hits_target));
            } else {
                self.ctx
                    .logger
                    .warn("DragonFX", format!("{}: effetto mancante {id}", meta.id));
            }
        }
        self.skill_previews.push(SkillPreview {
            phases: queued,
            remaining: 0.0,
            offset,
            effect: None,
        });
        if self.play_next_skill_phase() {
            self.selected_asset_id = Some(meta.id.clone());
            self.status_toast = format!("Anteprima skill: {}", meta.title);
        } else {
            self.status_toast = format!("Skill senza effetti disponibili: {}", meta.id);
        }
    }

    fn play_next_skill_phase(&mut self) -> bool {
        let Some(mut preview) = self.skill_previews.pop() else {
            return false;
        };
        preview.remaining = 0.0;
        if !self.advance_skill(&mut preview) {
            return false;
        }
        self.skill_previews.push(preview);
        true
    }

    fn skill_phase_remaining(&self) -> Option<f32> {
        self.skill_previews.last().map(|skill| skill.remaining)
    }

    fn advance_skill(&mut self, preview: &mut SkillPreview) -> bool {
        let preserve_controls = preview.effect.is_some() && self.edit_preview_id != preview.effect;
        let controls = (
            self.edit_preview_id,
            self.edit_primary,
            self.edit_secondary,
            self.edit_intensity,
            self.edit_scale,
            self.edit_speed,
            self.edit_duration,
        );
        if let Some(id) = preview.effect.take() {
            self.remove_effect_preview(id);
        }
        let Some((effect, duration, hits_target)) = preview.phases.pop_front() else {
            return false;
        };
        let selection = self.selected_asset_id.clone();
        preview.effect = self.spawn_visual_asset(&effect, preview.offset);
        self.selected_asset_id = selection;
        if preserve_controls {
            (
                self.edit_preview_id,
                self.edit_primary,
                self.edit_secondary,
                self.edit_intensity,
                self.edit_scale,
                self.edit_speed,
                self.edit_duration,
            ) = controls;
        }
        preview.remaining += duration;
        if hits_target && !self.capture_catalog && self.capture_temporal.is_none() {
            self.trigger_target_dummy_impact();
        }
        preview.effect.is_some()
    }

    fn tick_skills(&mut self, dt: f32) {
        if self.skill_previews.is_empty() {
            return;
        }
        let mut previews = std::mem::take(&mut self.skill_previews);
        previews.retain_mut(|preview| {
            preview.remaining -= dt;
            while preview.remaining <= 0.0 {
                if !self.advance_skill(preview) {
                    return false;
                }
            }
            true
        });
        self.skill_previews = previews;
    }

    fn resolve_vault_payload_path(path: &std::path::Path) -> Option<PathBuf> {
        if path.is_file() {
            return Some(path.to_path_buf());
        }
        if path.is_absolute() {
            return None;
        }
        // Search ancestor directories of cwd, executable, and compile-time manifest dir so
        // DragonVault payloads resolve identically regardless of process working directory.
        let mut roots: Vec<PathBuf> = Vec::new();
        if let Ok(cwd) = std::env::current_dir() {
            roots.push(cwd);
        }
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                roots.push(dir.to_path_buf());
            }
        }
        roots.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")));

        for root in roots {
            for ancestor in root.ancestors() {
                let candidate = ancestor.join(path);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
        None
    }

    fn read_vault_payload(meta: &ContentMetadata) -> Option<serde_json::Value> {
        let path = meta.payload_path.as_ref()?;
        let resolved = Self::resolve_vault_payload_path(path)?;
        serde_json::from_slice(&std::fs::read(resolved).ok()?).ok()
    }

    fn spawn_visual_asset(&mut self, meta: &ContentMetadata, offset: Vec3) -> Option<u64> {
        let Some(payload) = Self::read_vault_payload(meta) else {
            self.status_toast = format!("Asset illeggibile: {}", meta.id);
            return None;
        };
        let is_material = meta.content_type == "vfx_material";
        let layers = payload.get("layers").and_then(|value| value.as_array());
        let Some(layer_count) = layers
            .map(Vec::len)
            .filter(|&count| count > 0)
            .or_else(|| is_material.then_some(1))
        else {
            self.status_toast = format!("Effetto senza layer: {}", meta.id);
            return None;
        };
        let existing_layers = if self.multi_effect_mode {
            self.active_effects.len()
        } else {
            0
        };
        if layer_count > MAX_PREVIEW_LAYERS - existing_layers {
            self.status_toast = format!("Limite anteprima: {MAX_PREVIEW_LAYERS} layer");
            return None;
        }
        if !self.multi_effect_mode {
            self.clear_all_effects();
        }

        let preview_id = self.next_preview_id;
        self.next_preview_id += 1;
        let (family_primary, family_secondary) = palette_for_family(&meta.subcategory, &meta.id);
        let asset_color = preview_color(&payload["base_color"]).or_else(|| {
            payload
                .pointer("/exposed_parameters/PrimaryColor/default")
                .and_then(preview_color)
        });
        self.edit_primary = asset_color.unwrap_or(family_primary);
        self.edit_secondary = payload
            .pointer("/exposed_parameters/SecondaryColor/default")
            .and_then(preview_color)
            .unwrap_or(family_secondary);
        self.edit_intensity = payload["hdr_intensity"]
            .as_f64()
            .or_else(|| {
                payload
                    .pointer("/exposed_parameters/Intensity/default")?
                    .as_f64()
            })
            .unwrap_or(5.5) as f32;
        self.edit_duration = payload["duration_s"]
            .as_f64()
            .or_else(|| payload["timeline_phases"].as_array()?.last()?["end_s"].as_f64())
            .unwrap_or(3.5)
            .clamp(0.5, 12.0) as f32;
        self.selected_asset_id = Some(meta.id.clone());
        self.edit_preview_id = Some(preview_id);

        let origin = Vec3::new(0.0, 1.35, 0.0) + offset;
        let quality_profiles = preview_quality_profiles(&payload);
        let dynamic_light = &payload["dynamic_light"];
        let first = layers.and_then(|items| items.first());
        for index in 0..layer_count {
            let layer = layers.and_then(|items| items.get(index));
            let renderer = layer
                .and_then(|value| value["renderer"].as_str())
                .unwrap_or("Billboard");
            let shape = layer
                .and_then(|value| value["shape"].as_str())
                .unwrap_or("Sphere");
            let layer_material = layer
                .and_then(|value| value["material_ref"].as_str())
                .and_then(|id| self.vault.get(id))
                .and_then(Self::read_vault_payload);
            let material = if is_material {
                Some(&payload)
            } else {
                layer_material.as_ref()
            };
            let primary_color = material
                .and_then(|value| preview_color(&value["base_color"]))
                .or(asset_color)
                .unwrap_or(family_primary);
            let intensity = material
                .and_then(|value| value["hdr_intensity"].as_f64())
                .map_or(self.edit_intensity, |value| value as f32);
            let title = layer
                .and_then(|value| value["name"].as_str())
                .unwrap_or(&meta.title);
            if index == 0 {
                self.edit_primary = primary_color;
                self.edit_intensity = intensity;
            }
            let mut inst = ActiveEffectInstance {
                preview_id,
                layer_index: index,
                asset_id: meta.id.clone(),
                title: title.into(),
                content_type: meta.content_type.clone(),
                renderer_kind: renderer.into(),
                shape_kind: shape.into(),
                profile: ParticleProfile::for_asset_layer(renderer, shape, layer, first),
                particle_style: PreviewParticleStyle::for_layer(renderer, shape, layer, material),
                lightning: layer_has_module(layer, "lightning"),
                origin,
                primary_color,
                secondary_color: self.edit_secondary,
                intensity,
                scale: self.edit_scale,
                speed: self.edit_speed,
                duration_s: self.edit_duration,
                elapsed_s: 0.0,
                looping: true,
                enabled: true,
                base_budget: layer
                    .and_then(|value| value["particle_budget"].as_u64())
                    .unwrap_or(0)
                    .min(1_000_000) as usize,
                quality_profiles,
                light_intensity: dynamic_light["intensity_peak"]
                    .as_f64()
                    .unwrap_or(0.0)
                    .clamp(0.0, 100.0) as f32,
                light_radius: dynamic_light["radius_m"]
                    .as_f64()
                    .unwrap_or(14.0)
                    .clamp(0.0, 100.0) as f32,
                particles: Vec::new(),
                mesh_entity: None,
                light_entity: None,
                mesh_name: format!("dragonfx_mesh_{preview_id}_{index}"),
                mat_name: format!("dragonfx_mat_{preview_id}_{index}"),
            };

            let show_surface = is_material
                || (index == 0
                    && renderer == "Ribbon"
                    && shape == "Helix"
                    && !matches!(
                        inst.profile,
                        ParticleProfile::Helix(HelixMotion::Tornado | HelixMotion::FireTornado)
                    ))
                || (matches!(renderer, "Beam" | "Tube" | "ProceduralSurface" | "Decal")
                    && !is_weapon_crescent(&inst)
                    && !inst.profile.uses_particle_silhouette());
            if show_surface {
                let mut vfx_mat =
                    Material::preset(inst.mat_name.clone(), PhysicalSurfaceType::Metal);
                vfx_mat.base_color = [primary_color[0], primary_color[1], primary_color[2], 0.92];
                vfx_mat.emissive = primary_color.map(|channel| channel * intensity * 0.55);
                vfx_mat.roughness = 0.2;
                vfx_mat.metallic = 0.1;
                vfx_mat.double_sided = true;
                vfx_mat.shading_model = MaterialShadingModel::Unlit;
                vfx_mat.blend_mode = match material.and_then(|value| value["blend_mode"].as_str()) {
                    Some("Additive") => MaterialBlendMode::Additive,
                    Some("Alpha" | "AlphaBlend" | "Premultiplied") => {
                        MaterialBlendMode::Translucent
                    }
                    Some("Masked") => MaterialBlendMode::Masked,
                    _ => MaterialBlendMode::Opaque,
                };
                self.ctx.materials.write().insert(vfx_mat);
                self.ctx
                    .insert_mesh(inst.mesh_name.clone(), build_procedural_vfx_mesh(&inst));
                let mut entity =
                    Entity::new(format!("VFX_{title}")).with_mesh(&inst.mesh_name, &inst.mat_name);
                entity.transform.position = inst.mesh_origin();
                entity.transform.scale = Vec3::splat(inst.scale);
                inst.mesh_entity = Some(self.ctx.world.write().spawn(entity));
            }

            if index == 0 && dynamic_light["enabled"].as_bool().unwrap_or(false) {
                let mut entity = Entity::new(format!("VFXLight_{}", meta.title));
                entity.transform.position = origin + Vec3::new(0.0, 0.8, 0.0);
                entity.light = Some(LightComponent {
                    kind: LightKind::Point,
                    color: primary_color,
                    intensity: inst.light_intensity,
                    radius: inst.light_radius * inst.scale,
                    inner_cone_deg: 25.0,
                    outer_cone_deg: 45.0,
                    rect_width: 1.0,
                    rect_height: 1.0,
                    cast_shadows: false,
                    ..Default::default()
                });
                inst.light_entity = Some(self.ctx.world.write().spawn(entity));
            }
            self.active_effects.push(inst);
        }
        self.refresh_preview_quality();
        self.status_toast = format!("Attivo: {} ({layer_count} layer)", meta.title);
        Some(preview_id)
    }

    fn refresh_preview_quality(&mut self) {
        let index = preview_quality_index(self.quality);
        let requested: Vec<_> = self
            .active_effects
            .iter()
            .map(|inst| {
                let quality = inst.quality_profiles[index];
                if inst.visible_at(quality) {
                    ((inst.base_budget as f32 * quality.density) as usize).min(4500)
                } else {
                    0
                }
            })
            .collect();
        let mut remaining_requested = requested.iter().sum::<usize>();
        let mut remaining_budget = remaining_requested.min(MAX_PREVIEW_PARTICLES);
        let mut world = self.ctx.world.write();
        for (inst, requested) in self.active_effects.iter_mut().zip(requested) {
            let quality = inst.quality_profiles[index];
            if let Some(entity) = inst.mesh_entity.and_then(|id| world.get_mut(id)) {
                entity.active = inst.visible_at(quality);
            }
            if let Some(entity) = inst.light_entity.and_then(|id| world.get_mut(id)) {
                entity.active = inst.visible_at(quality) && quality.lights;
            }
            let count = if remaining_requested == 0 {
                0
            } else {
                requested * remaining_budget / remaining_requested
            };
            remaining_requested -= requested;
            remaining_budget -= count;
            inst.particles.truncate(count);
            for particle_index in inst.particles.len()..count {
                inst.particles
                    .push(Self::make_preview_particle(inst, particle_index));
            }
        }
    }

    fn make_preview_particle(inst: &ActiveEffectInstance, index: usize) -> LiveParticle {
        let seed = (index as u32 + 1).wrapping_add((inst.layer_index as u32).wrapping_mul(4051));
        let s0 = fast_hash_f32(seed.wrapping_mul(747_796_405).wrapping_add(11));
        let s1 = fast_hash_f32(seed.wrapping_mul(2_891_336_453).wrapping_add(37));
        let s2 = fast_hash_f32(seed.wrapping_mul(1_664_525).wrapping_add(97));
        let angle = s0 * std::f32::consts::TAU;
        let radius = s1.sqrt() * 1.3;
        let sample_phase = inst.profile.sample_phase(s0, 0.0);
        let local = particle_in_effect(inst.profile, &inst.asset_id, seed, sample_phase)
            .unwrap_or_else(|| {
                Vec3::new(angle.cos() * radius, (s2 - 0.3) * 1.6, angle.sin() * radius)
            });
        LiveParticle {
            pos: inst.origin + local * inst.scale,
            vel: Vec3::new(angle.cos() * 1.8, 1.4 + s2 * 2.8, angle.sin() * 1.8),
            age: s0 * 1.5,
            life: 0.9 + s1 * 1.8,
            size: 0.06 + s2 * 0.11,
            seed,
        }
    }

    fn trigger_target_dummy_impact(&mut self) {
        let spec = self.surface.resolve_impact_vfx(1.65, 70.0);
        self.target_dummy_vel = Vec3::new(0.0, 2.2, -5.5);
        self.target_dummy_hit_flash = 0.45;
        self.camera_shake = spec.camera_shake_amplitude.min(0.6);
        self.status_toast = format!(
            "Impatto su Target Dummy ({:?}) -> {} | HitStop {:.0}ms",
            self.surface,
            spec.primary_vfx_id,
            spec.hit_stop_s * 1000.0
        );
    }

    fn update_simulation(&mut self, dt: f32) {
        if !self.paused && !self.capture_catalog && self.capture_temporal.is_none() {
            self.tick_skills(dt);
        }
        // Update camera (Free Showcase WASD/QE or Effect Laboratory Orbit / Cinematic)
        if self.cinematic_mode {
            self.orbit_yaw += dt * 0.45;
            self.cinematic_timer += dt;
            if self.cinematic_timer >= 4.5 {
                self.cinematic_timer = 0.0;
                let heroes = self.vault.search(&VaultQuery {
                    tags: vec!["hero_vfx".into()],
                    limit: 32,
                    ..Default::default()
                });
                if !heroes.items.is_empty() {
                    let pick = ((self.frame_counter / 120) as usize) % heroes.items.len();
                    let next_meta = heroes.items[pick].clone();
                    self.multi_effect_mode = false;
                    self.spawn_vault_asset(&next_meta, Vec3::ZERO);
                }
            }
        }

        if self.mode == DemoMode::FreeShowcase {
            let fwd =
                Vec3::new(-self.orbit_yaw.sin(), 0.0, -self.orbit_yaw.cos()).normalize_or_zero();
            let right = fwd.cross(Vec3::Y).normalize_or_zero();
            let spd = if self.keys_held.contains(&KeyCode::ShiftLeft) {
                11.0
            } else {
                5.5
            } * dt;
            if self.keys_held.contains(&KeyCode::KeyW) {
                self.orbit_center += fwd * spd;
            }
            if self.keys_held.contains(&KeyCode::KeyS) {
                self.orbit_center -= fwd * spd;
            }
            if self.keys_held.contains(&KeyCode::KeyD) {
                self.orbit_center += right * spd;
            }
            if self.keys_held.contains(&KeyCode::KeyA) {
                self.orbit_center -= right * spd;
            }
            if self.keys_held.contains(&KeyCode::KeyE) {
                self.orbit_center.y += spd;
            }
            if self.keys_held.contains(&KeyCode::KeyQ) {
                self.orbit_center.y = (self.orbit_center.y - spd).max(0.5);
            }
        }

        let cp = self.orbit_pitch.clamp(-1.1, 1.35);
        let offset = Vec3::new(
            self.orbit_yaw.sin() * cp.cos() * self.orbit_dist,
            cp.sin() * self.orbit_dist,
            self.orbit_yaw.cos() * cp.cos() * self.orbit_dist,
        );
        let shake_vec = if self.camera_shake > 0.005 {
            self.camera_shake = (self.camera_shake - dt * 1.8).max(0.0);
            Vec3::new(
                (self.frame_counter as f32 * 37.0).sin() * self.camera_shake * 0.25,
                (self.frame_counter as f32 * 53.0).cos() * self.camera_shake * 0.25,
                0.0,
            )
        } else {
            Vec3::ZERO
        };
        self.camera.target = self.orbit_center + shake_vec;
        self.camera.position = self.orbit_center + offset + shake_vec;

        // Update Target Dummy spring-back physics & hit flash
        let rest_pos = Vec3::new(0.0, 1.1, -4.5);
        let spring = (rest_pos - self.target_dummy_pos) * 14.0;
        self.target_dummy_vel = (self.target_dummy_vel + spring * dt) * (1.0 - 4.5 * dt).max(0.0);
        self.target_dummy_pos += self.target_dummy_vel * dt;
        self.target_dummy_pos.y = self.target_dummy_pos.y.max(1.05);
        if self.target_dummy_hit_flash > 0.0 {
            self.target_dummy_hit_flash = (self.target_dummy_hit_flash - dt).max(0.0);
        }
        if let Some(did) = self.target_dummy_id {
            if let Some(e) = self.ctx.world.write().get_mut(did) {
                e.transform.position = self.target_dummy_pos;
            }
            if let Some(dm) = self.ctx.materials.write().get_mut("demo_dummy") {
                let f = (self.target_dummy_hit_flash * 2.2).clamp(0.0, 1.0);
                dm.emissive = [f * 3.5, f * 1.2, f * 0.3];
            }
        }

        if self.paused {
            return;
        }

        // Simulate all active VFX instances (procedural 3D mesh animation + live particles + dynamic light!)
        for inst in &mut self.active_effects {
            if !inst.enabled {
                continue;
            }
            let eff_dt = dt * inst.speed.clamp(0.05, 5.0);
            inst.elapsed_s += eff_dt;
            if inst.looping && inst.elapsed_s > inst.duration_s.max(0.2) {
                inst.elapsed_s = 0.0;
            }
            let t = inst.elapsed_s;
            let mesh_scale = inst.scale * inst.profile.scale_pulse(t, inst.duration_s);
            let mesh_rotation = inst.profile.rotation(t, inst.duration_s);

            // Animate procedural mesh transform & emissive pulse
            if let Some(mid) = inst.mesh_entity {
                if let Some(e) = self.ctx.world.write().get_mut(mid) {
                    e.transform.position = inst.mesh_origin();
                    e.transform.scale = Vec3::splat(mesh_scale);
                    e.transform.rotation = mesh_rotation;
                }
            }
            if let Some(mat) = self.ctx.materials.write().get_mut(&inst.mat_name) {
                let pulse = 0.75 + 0.35 * (t * 6.0).sin().abs();
                mat.base_color = [
                    inst.primary_color[0],
                    inst.primary_color[1],
                    inst.primary_color[2],
                    0.92,
                ];
                mat.emissive = [
                    inst.primary_color[0] * inst.intensity * 0.65 * pulse,
                    inst.primary_color[1] * inst.intensity * 0.65 * pulse,
                    inst.primary_color[2] * inst.intensity * 0.65 * pulse,
                ];
            }
            if let Some(lid) = inst.light_entity {
                if let Some(e) = self.ctx.world.write().get_mut(lid) {
                    if let Some(l) = e.light.as_mut() {
                        l.color = inst.primary_color;
                        l.intensity = inst.light_intensity * (0.8 + 0.2 * (t * 7.0).sin().abs());
                        l.radius = inst.light_radius * inst.scale;
                    }
                }
            }

            // Step live 3D particles with vortex + curl + buoyancy + floor bounce
            for p in &mut inst.particles {
                p.age += eff_dt;
                let phase = inst
                    .profile
                    .sample_phase((p.age / p.life).fract(), t / inst.duration_s.max(0.01));
                if let Some(local) = particle_in_effect(inst.profile, &inst.asset_id, p.seed, phase)
                {
                    if p.age >= p.life {
                        p.age %= p.life;
                    }
                    let position = inst.origin + mesh_rotation * (local * mesh_scale);
                    if eff_dt > 0.0 {
                        p.vel = (position - p.pos) / eff_dt;
                    }
                    p.pos = position;
                    continue;
                }
                if p.age >= p.life {
                    let s0 = fast_hash_f32(
                        p.seed
                            .wrapping_mul(747_796_405)
                            .wrapping_add((t * 1000.0) as u32),
                    );
                    let s1 = fast_hash_f32(p.seed.wrapping_mul(2_891_336_453).wrapping_add(19));
                    let s2 = fast_hash_f32(p.seed.wrapping_mul(1_664_525).wrapping_add(53));
                    let ang = s0 * std::f32::consts::TAU;
                    let rad = s1.sqrt() * 1.15 * inst.scale;
                    p.age = 0.0;
                    p.life = (0.7 + s2 * 1.6) / inst.speed.max(0.2);
                    p.size = 0.055 + s1 * 0.11;
                    p.pos = inst.origin
                        + Vec3::new(
                            ang.cos() * rad,
                            (s2 - 0.2) * 1.1 * inst.scale,
                            ang.sin() * rad,
                        );
                    p.vel = Vec3::new(ang.cos() * 1.4, 1.8 + s2 * 2.5, ang.sin() * 1.4);
                } else {
                    let rel = p.pos - inst.origin;
                    let vortex = Vec3::new(-rel.z, 0.0, rel.x) * 2.2;
                    let turb = Vec3::new(
                        (p.pos.y * 2.7 + t * 4.0).sin(),
                        (p.pos.x * 2.3 + t * 3.5).cos(),
                        (p.pos.z * 2.9 - t * 4.2).sin(),
                    ) * 1.2;
                    p.vel = (p.vel + (vortex + turb + Vec3::new(0.0, -1.8, 0.0)) * eff_dt)
                        * (1.0 - 0.4 * eff_dt).max(0.0);
                    p.pos += p.vel * eff_dt;
                    if p.pos.y < 0.05 {
                        p.pos.y = 0.05;
                        p.vel.y = p.vel.y.abs() * 0.55;
                    }
                }
            }
        }
    }

    fn build_live_particle_mesh(&self) -> MeshData {
        let forward = (self.camera.target - self.camera.position).normalize_or_zero();
        let cam_right = forward.cross(Vec3::Y).normalize_or_zero();
        let cam_up = cam_right.cross(forward).normalize_or_zero();

        let total_p: usize = self
            .active_effects
            .iter()
            .filter(|e| e.enabled)
            .map(|e| e.particles.len())
            .sum();
        let mut verts = Vec::with_capacity(total_p * 4);
        let mut inds = Vec::with_capacity(total_p * 6);

        for inst in &self.active_effects {
            if !inst.enabled {
                continue;
            }
            let weapon = is_weapon_crescent(inst);
            if inst.layer_index == 0 && weapon {
                append_weapon_ribbons(inst, forward, &mut verts, &mut inds);
            }
            let strokes = slash_rotations(&inst.asset_id).len();
            let phase = (inst.elapsed_s / inst.duration_s.max(0.01)).clamp(0.0, 1.0);
            for p in &inst.particles {
                let u = (p.age / p.life.max(0.01)).clamp(0.0, 1.0);
                let weapon_fade = if weapon {
                    let Some(age) = weapon_stroke_age(p.seed as usize % strokes, phase) else {
                        continue;
                    };
                    0.74 * (1.0 - age).powf(1.45)
                } else {
                    1.0
                };
                if weapon_fade < 0.02 {
                    continue;
                }
                let variation = fast_hash_f32(p.seed.wrapping_mul(3_265_489_917));
                let style =
                    inst.particle_style
                        .effective_style(inst.profile, inst.layer_index, variation);
                let spread = if style == PreviewParticleStyle::Smoke {
                    0.65 + 0.62 * u
                } else {
                    1.0 - 0.55 * u
                };
                let sz = p.size * inst.scale * inst.profile.particle_size_factor() * spread;
                let (rx, uy, opacity) = style.quad(
                    sz,
                    variation,
                    cam_right,
                    cam_up,
                    forward,
                    p.vel,
                    inst.renderer_kind == "Ribbon",
                );
                let normal = [
                    style.shader_mode(),
                    variation,
                    fast_hash_f32(p.seed.wrapping_add(127)),
                ];
                let primary = Vec3::from_array(inst.primary_color);
                let secondary = Vec3::from_array(inst.secondary_color);
                let hdr = (inst.intensity * 0.35).clamp(0.6, 3.0);
                let rgb = match (style, inst.particle_style) {
                    (PreviewParticleStyle::Smoke, PreviewParticleStyle::Fire) => {
                        primary.lerp(Vec3::splat(0.10), 0.89)
                    }
                    (PreviewParticleStyle::Fire, _) => primary.lerp(secondary, u * 0.23) * hdr,
                    (PreviewParticleStyle::Smoke, _) => primary.lerp(secondary, u * 0.52),
                    _ => primary.lerp(secondary, u) * hdr,
                }
                .clamp(Vec3::ZERO, Vec3::ONE);
                let col = [rgb.x, rgb.y, rgb.z, (1.0 - u) * opacity * weapon_fade];
                if inst.renderer_kind == "InstancedMesh" {
                    let base = verts.len() as u32;
                    for direction in [
                        Vec3::X,
                        Vec3::Z,
                        Vec3::NEG_X,
                        Vec3::NEG_Z,
                        Vec3::Y,
                        Vec3::NEG_Y,
                    ] {
                        verts.push(Vertex {
                            position: (p.pos + direction * sz).to_array(),
                            normal: [0.0, 0.0, normal[2]],
                            uv: [0.5, 0.5],
                            color: col,
                        });
                    }
                    for ring in 0..4 {
                        let next = (ring + 1) % 4;
                        inds.extend_from_slice(&[
                            base + ring,
                            base + next,
                            base + 4,
                            base + next,
                            base + ring,
                            base + 5,
                        ]);
                    }
                    continue;
                }
                let base = verts.len() as u32;
                for (offset, uv) in [
                    (-rx - uy, [0.0, 0.0]),
                    (rx - uy, [1.0, 0.0]),
                    (rx + uy, [1.0, 1.0]),
                    (-rx + uy, [0.0, 1.0]),
                ] {
                    verts.push(Vertex {
                        position: (p.pos + offset).to_array(),
                        normal,
                        uv,
                        color: col,
                    });
                }
                inds.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
            }
        }
        MeshData::new("dragonfx_live_particles", verts, inds)
    }

    fn build_ui(
        &mut self,
        win_w: f32,
        win_h: f32,
        ppp: f32,
    ) -> (Vec<egui::ClippedPrimitive>, egui::TexturesDelta) {
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(win_w / ppp, win_h / ppp),
            )),
            events: std::mem::take(&mut self.egui_events),
            modifiers: self.modifiers,
            ..Default::default()
        };

        let mut spawn_req: Option<ContentMetadata> = None;
        let mut trigger_dummy = false;
        let mut clear_req = false;
        let mut quality_changed = false;
        let mut visibility_changed = false;
        let mut env_changed = false;
        let mut params_changed = false;
        let previous_primary = self.edit_primary;
        let previous_secondary = self.edit_secondary;
        let previous_intensity = self.edit_intensity;
        let mut screenshot_req = false;

        let active_particles: usize = self
            .active_effects
            .iter()
            .filter(|e| e.enabled)
            .map(|e| e.particles.len())
            .sum();

        let out = self.egui_ctx.run(raw, |ctx| {
            // ── Top Performance & Mode Bar ────────────────────────────────────
            egui::TopBottomPanel::top("dfx_top").show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("DRAGONFX 3D SHOWCASE").strong().color(egui::Color32::from_rgb(245, 142, 48)));
                    ui.separator();
                    ui.selectable_value(&mut self.mode, DemoMode::EffectLaboratory, "1. Effect Laboratory");
                    ui.selectable_value(&mut self.mode, DemoMode::FreeShowcase, "2. Free Showcase (WASD)");
                    ui.separator();
                    if ui.selectable_label(self.cinematic_mode, "Cinematic Reel").clicked() {
                        self.cinematic_mode = !self.cinematic_mode;
                    }
                    if ui.button("Screenshot [F12]").clicked() {
                        screenshot_req = true;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(format!(
                                "{:.0} FPS ({:.1}ms | CPU {:.1}ms) | {} part. | {} eff. | {} | {} asset",
                                self.fps_smooth,
                                self.last_frame_ms,
                                self.last_cpu_ms,
                                active_particles,
                                self.active_effects.len(),
                                self.gpu_name,
                                self.vault.len()
                            ))
                            .monospace()
                            .size(10.5)
                            .color(egui::Color32::from_rgb(138, 224, 168)),
                        );
                    });
                });
            });

            // ── Left Panel: Dynamic DragonVault Browser ───────────────────────
            egui::SidePanel::left("dfx_catalog").default_width(295.0).show(ctx, |ui| {
                ui.heading("DragonVault Catalog");
                ui.horizontal(|ui| {
                    ui.label("Cerca:");
                    ui.add(egui::TextEdit::singleline(&mut self.search_text).desired_width(210.0));
                });
                ui.horizontal_wrapped(|ui| {
                    ui.selectable_value(&mut self.tab, CatalogTab::HeroVfx, "Hero (32)");
                    ui.selectable_value(&mut self.tab, CatalogTab::StandardVfx, "VFX (160)");
                    ui.selectable_value(&mut self.tab, CatalogTab::Skills, "Skill (30)");
                    ui.selectable_value(&mut self.tab, CatalogTab::Materials, "Materiali (40)");
                    ui.selectable_value(&mut self.tab, CatalogTab::All, "Tutti");
                });
                ui.checkbox(&mut self.multi_effect_mode, "Multi-Effetto simultaneo (accumula)");
                ui.separator();

                let mut q = VaultQuery {
                    text: self.search_text.clone(),
                    limit: 250,
                    ..Default::default()
                };
                match self.tab {
                    CatalogTab::HeroVfx => q.tags.push("hero_vfx".into()),
                    CatalogTab::StandardVfx => q.content_type = Some("vfx".into()),
                    CatalogTab::Skills => q.content_type = Some("skill".into()),
                    CatalogTab::Materials => q.content_type = Some("vfx_material".into()),
                    CatalogTab::All => {}
                }
                let page = self.vault.search(&q);
                let items: Vec<ContentMetadata> = if self.tab == CatalogTab::StandardVfx {
                    page.items.into_iter().filter(|m| !m.id.starts_with("rde.official.hero_vfx.")).collect()
                } else {
                    page.items
                };

                ui.label(egui::RichText::new(format!("{} asset trovati", items.len())).size(10.5));
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for item in &items {
                        let sel = self.selected_asset_id.as_deref() == Some(item.id.as_str());
                        if ui.selectable_label(sel, format!("{}  [{}]", item.title, item.subcategory)).clicked() {
                            spawn_req = Some(item.clone());
                        }
                    }
                });
            });

            // ── Right Panel: Live Controls, Environment, Quality & Target Dummy ─
            egui::SidePanel::right("dfx_controls").default_width(275.0).show(ctx, |ui| {
                ui.heading("Controlli Live");
                ui.horizontal(|ui| {
                    if ui.button(if self.paused { "▶ Play" } else { "⏸ Pausa" }).clicked() {
                        self.paused = !self.paused;
                    }
                    if ui.button("⏹ Pulisci Tutti").clicked() {
                        clear_req = true;
                    }
                    if ui.button("⚔ Colpisci Dummy").clicked() {
                        trigger_dummy = true;
                    }
                });
                ui.separator();

                ui.label(egui::RichText::new("Parametri Effetto Attivo").strong());
                if ui.color_edit_button_rgb(&mut self.edit_primary).changed() { params_changed = true; }
                ui.same_label_hint("Colore Primario");
                if ui.color_edit_button_rgb(&mut self.edit_secondary).changed() { params_changed = true; }
                ui.same_label_hint("Colore Secondario");
                if ui.add(egui::Slider::new(&mut self.edit_intensity, 0.5..=15.0).text("Intensità HDR")).changed() { params_changed = true; }
                if ui.add(egui::Slider::new(&mut self.edit_scale, 0.25..=3.5).text("Dimensione")).changed() { params_changed = true; }
                if ui.add(egui::Slider::new(&mut self.edit_speed, 0.1..=3.5).text("Velocità")).changed() { params_changed = true; }
                if ui.add(egui::Slider::new(&mut self.edit_duration, 0.5..=10.0).text("Durata (s)")).changed() { params_changed = true; }

                ui.separator();
                ui.label(egui::RichText::new("Qualità Grafica").strong());
                ui.horizontal(|ui| {
                    for (lbl, tier) in [("Low", QualityTier::Low), ("Med", QualityTier::Medium), ("High", QualityTier::High), ("Ultra", QualityTier::Ultra)] {
                        if ui.selectable_label(self.quality == tier, lbl).clicked() {
                            self.quality = tier;
                            quality_changed = true;
                        }
                    }
                });

                ui.separator();
                ui.label(egui::RichText::new("Ambiente & Illuminazione").strong());
                egui::ComboBox::from_id_salt("env_cb")
                    .selected_text(self.env.label())
                    .show_ui(ui, |ui| {
                        for e in EnvPreset::ALL {
                            if ui.selectable_value(&mut self.env, e, e.label()).clicked() {
                                env_changed = true;
                            }
                        }
                    });

                ui.label(egui::RichText::new("Superficie Target Dummy").strong());
                egui::ComboBox::from_id_salt("surf_cb")
                    .selected_text(format!("{:?}", self.surface))
                    .show_ui(ui, |ui| {
                        for s in [
                            VfxPhysicalSurface::Metal, VfxPhysicalSurface::Wood, VfxPhysicalSurface::Glass,
                            VfxPhysicalSurface::Concrete, VfxPhysicalSurface::Water, VfxPhysicalSurface::Ice,
                            VfxPhysicalSurface::Ground, VfxPhysicalSurface::Snow,
                        ] {
                            ui.selectable_value(&mut self.surface, s, format!("{:?}", s));
                        }
                    });

                if !self.active_effects.is_empty() {
                    ui.separator();
                    ui.label(egui::RichText::new(format!("Layer attivi ({})", self.active_effects.len())).strong());
                    for inst in &mut self.active_effects {
                        visibility_changed |= ui.checkbox(&mut inst.enabled, &inst.title).changed();
                    }
                }

                ui.separator();
                ui.label(
                    egui::RichText::new("Camera: Tasto Destro + Drag = Ruota | Rotellina = Zoom | WASD+QE in Free Showcase")
                        .size(10.0)
                        .color(egui::Color32::from_rgb(160, 172, 190)),
                );
            });

            // ── Bottom Status Toast ───────────────────────────────────────────
            egui::TopBottomPanel::bottom("dfx_bottom").show(ctx, |ui| {
                ui.label(egui::RichText::new(&self.status_toast).size(11.0));
            });
        });

        if params_changed {
            for layer in self
                .active_effects
                .iter_mut()
                .filter(|layer| Some(layer.preview_id) == self.edit_preview_id)
            {
                if self.edit_primary != previous_primary {
                    layer.primary_color = self.edit_primary;
                }
                if self.edit_secondary != previous_secondary {
                    layer.secondary_color = self.edit_secondary;
                }
                if self.edit_intensity != previous_intensity {
                    layer.intensity = self.edit_intensity;
                }
                layer.scale = self.edit_scale;
                layer.speed = self.edit_speed;
                layer.duration_s = self.edit_duration;
            }
        }
        if clear_req {
            self.skill_previews.clear();
            self.clear_all_effects();
            self.status_toast = "Tutti gli effetti rimossi.".into();
        }
        if let Some(meta) = spawn_req {
            let offset = if self.multi_effect_mode {
                let k = self
                    .active_effects
                    .iter()
                    .filter(|layer| layer.layer_index == 0)
                    .count() as f32;
                Vec3::new((k * 2.2).sin() * 2.5, 0.0, (k * 1.7).cos() * 2.0)
            } else {
                Vec3::ZERO
            };
            self.spawn_vault_asset(&meta, offset);
        }
        if trigger_dummy {
            self.trigger_target_dummy_impact();
        }
        if env_changed {
            self.apply_env_lighting();
            self.status_toast = format!("Ambiente: {}", self.env.label());
        }
        if quality_changed || visibility_changed {
            self.refresh_preview_quality();
        }
        if quality_changed {
            self.status_toast = format!("Qualità impostata su {:?}", self.quality);
        }
        if screenshot_req {
            let p = PathBuf::from(format!(
                "docs/screenshots/dragonfx_demo_capture_{}.png",
                self.frame_counter
            ));
            if let Some(r) = self.renderer.as_mut() {
                if let Some(parent) = p.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let _ = r.request_screenshot_png(&self.ctx, &p);
                self.status_toast = format!("Screenshot salvato in {}", p.display());
            }
        }

        let prims = self.egui_ctx.tessellate(out.shapes, ppp);
        (prims, out.textures_delta)
    }
}

trait UiHintExt {
    fn same_label_hint(&mut self, text: &str);
}
impl UiHintExt for egui::Ui {
    fn same_label_hint(&mut self, text: &str) {
        self.label(egui::RichText::new(text).size(10.5));
    }
}

impl ApplicationHandler for DragonFxDemoApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        let visible = self.capture_dir.is_none();
        let attrs = Window::default_attributes()
            .with_title("RedDragonEngine — DragonFX 3D Interactive Showcase")
            .with_inner_size(LogicalSize::new(1360.0, 780.0))
            .with_visible(visible);
        let win = Arc::new(
            event_loop
                .create_window(attrs)
                .expect("create dragonfx-demo window"),
        );
        let sz = win.inner_size();
        self.window = Some(win.clone());

        let pacing = FramePacingConfig {
            vsync: false,
            present_mode: PresentModePreference::Auto,
            fps_cap: 0,
            low_latency: false,
            background_throttling: false,
            background_fps_cap: 0,
            frames_in_flight: 2,
        };
        let renderer = VulkanRenderer::new_with_pacing(
            win.as_ref(),
            sz.width.max(1),
            sz.height.max(1),
            pacing,
        )
        .expect("VulkanRenderer init");
        self.gpu_name = renderer.gpu_name.clone();
        self.renderer = Some(renderer);

        self.build_arena_scene();

        // Spawn flagship Hero VFX immediately so the 3D scene is alive on frame 1!
        if let Some(hero) = self
            .vault
            .get("rde.official.hero_vfx.celestial_energy_charge")
            .cloned()
            .or_else(|| self.vault.all_records().first().cloned())
        {
            self.spawn_vault_asset(&hero, Vec3::ZERO);
        }

        // Win32 suppresses RedrawRequested on hidden windows.
        if let Some(dir) = self.capture_dir.clone() {
            let ppp = win.scale_factor() as f32;
            if let Some(targets) = self.capture_temporal.clone() {
                if let Err(error) = self.capture_temporal_frames(&dir, &targets, ppp) {
                    self.capture_error = Some(error);
                }
                event_loop.exit();
                return;
            }
            let _ = std::fs::create_dir_all(&dir);
            let win_w = sz.width.max(1) as f32;
            let win_h = sz.height.max(1) as f32;
            let dt = 1.0 / 60.0;
            if self.capture_catalog {
                let mut records: Vec<_> = self
                    .vault
                    .all_records()
                    .iter()
                    .filter(|m| matches!(m.content_type.as_str(), "vfx" | "skill" | "vfx_material"))
                    .cloned()
                    .collect();
                records.sort_by(|a, b| a.id.cmp(&b.id));
                for meta in records {
                    self.frame_counter += 1;
                    self.spawn_vault_asset(&meta, Vec3::ZERO);
                    self.update_simulation(dt);
                    let mut phase = 1;
                    loop {
                        let filename = if phase == 1 {
                            format!("{}.png", meta.id)
                        } else {
                            format!("{}.phase-{phase}.png", meta.id)
                        };
                        let niagara_mesh = self.build_live_particle_mesh();
                        let (prims, tex_delta) = self.build_ui(win_w, win_h, ppp);
                        let renderer = self.renderer.as_mut().expect("catalog capture renderer");
                        renderer
                            .request_screenshot_png(&self.ctx, &dir.join(filename))
                            .expect("request catalog screenshot");
                        renderer
                            .update_egui_textures(&tex_delta)
                            .expect("upload catalog UI textures");
                        renderer
                            .render_frame(
                                &self.ctx,
                                &self.camera,
                                None,
                                Some(&niagara_mesh),
                                &prims,
                                ppp,
                                dt,
                            )
                            .expect("render catalog screenshot");
                        if !self.play_next_skill_phase() {
                            break;
                        }
                        phase += 1;
                        self.frame_counter += 1;
                        self.update_simulation(dt);
                    }
                }
                event_loop.exit();
                return;
            }
            for f in 1..=50u64 {
                self.frame_counter = f;
                self.update_simulation(dt);
                let niagara_mesh = self.build_live_particle_mesh();
                let (prims, tex_delta) = self.build_ui(win_w, win_h, ppp);
                if f == 12 {
                    if let Some(r) = self.renderer.as_mut() {
                        let _ =
                            r.request_screenshot_png(&self.ctx, &dir.join("dragonfx_demo_lab.png"));
                    }
                } else if f == 16 {
                    self.multi_effect_mode = true;
                    if let Some(m2) = self
                        .vault
                        .get("rde.official.hero_vfx.phantom_crescent_slash")
                        .cloned()
                    {
                        self.spawn_vault_asset(&m2, Vec3::new(-2.4, 0.2, -1.2));
                    }
                    if let Some(m3) = self
                        .vault
                        .get("rde.official.hero_vfx.astral_energy_beam")
                        .cloned()
                    {
                        self.spawn_vault_asset(&m3, Vec3::new(2.2, 0.3, -1.0));
                    }
                    self.trigger_target_dummy_impact();
                } else if f == 24 {
                    if let Some(r) = self.renderer.as_mut() {
                        let _ = r.request_screenshot_png(
                            &self.ctx,
                            &dir.join("dragonfx_demo_multi_combat.png"),
                        );
                    }
                } else if f == 27 {
                    self.multi_effect_mode = false;
                    if let Some(vortex) = self
                        .vault
                        .get("rde.official.hero_vfx.water_vortex_hero")
                        .cloned()
                    {
                        self.spawn_vault_asset(&vortex, Vec3::ZERO);
                    }
                } else if f == 36 {
                    if let Some(r) = self.renderer.as_mut() {
                        let _ = r.request_screenshot_png(
                            &self.ctx,
                            &dir.join("dragonfx_demo_vortex.png"),
                        );
                    }
                } else if f == 39 {
                    if let Some(slash) = self
                        .vault
                        .get("rde.official.hero_vfx.phantom_crescent_slash")
                        .cloned()
                    {
                        self.spawn_vault_asset(&slash, Vec3::ZERO);
                    }
                } else if f == 48 {
                    if let Some(r) = self.renderer.as_mut() {
                        let _ = r.request_screenshot_png(
                            &self.ctx,
                            &dir.join("dragonfx_demo_slash.png"),
                        );
                    }
                }
                if let Some(r) = self.renderer.as_mut() {
                    let _ = r.update_egui_textures(&tex_delta);
                    let _ = r.render_frame(
                        &self.ctx,
                        &self.camera,
                        None,
                        Some(&niagara_mesh),
                        &prims,
                        ppp,
                        dt,
                    );
                }
            }
            event_loop.exit();
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(sz) => {
                if let Some(r) = self.renderer.as_mut() {
                    if sz.width > 0 && sz.height > 0 {
                        let _ = r.resize(sz.width, sz.height);
                    }
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let ppp = self
                    .window
                    .as_ref()
                    .map(|w| w.scale_factor() as f32)
                    .unwrap_or(1.0);
                self.egui_events.push(egui::Event::PointerMoved(egui::pos2(
                    position.x as f32 / ppp,
                    position.y as f32 / ppp,
                )));
                if self.right_mouse_down {
                    if let Some((lx, ly)) = self.last_cursor {
                        let dx = (position.x - lx) as f32;
                        let dy = (position.y - ly) as f32;
                        self.orbit_yaw -= dx * 0.006;
                        self.orbit_pitch = (self.orbit_pitch + dy * 0.006).clamp(-1.1, 1.35);
                    }
                }
                self.last_cursor = Some((position.x, position.y));
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let pressed = state == ElementState::Pressed;
                if button == MouseButton::Right {
                    self.right_mouse_down = pressed;
                }
                let egui_btn = match button {
                    MouseButton::Left => Some(egui::PointerButton::Primary),
                    MouseButton::Right => Some(egui::PointerButton::Secondary),
                    MouseButton::Middle => Some(egui::PointerButton::Middle),
                    _ => None,
                };
                if let (Some(b), Some((lx, ly))) = (egui_btn, self.last_cursor) {
                    let ppp = self
                        .window
                        .as_ref()
                        .map(|w| w.scale_factor() as f32)
                        .unwrap_or(1.0);
                    self.egui_events.push(egui::Event::PointerButton {
                        pos: egui::pos2(lx as f32 / ppp, ly as f32 / ppp),
                        button: b,
                        pressed,
                        modifiers: self.modifiers,
                    });
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let y = match delta {
                    MouseScrollDelta::LineDelta(_, dy) => dy,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 * 0.05,
                };
                if !self.egui_ctx.wants_pointer_input() {
                    self.orbit_dist = (self.orbit_dist - y * 0.9).clamp(3.0, 28.0);
                } else {
                    self.egui_events.push(egui::Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Line,
                        delta: egui::vec2(0.0, y),
                        modifiers: self.modifiers,
                    });
                }
            }
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        physical_key: PhysicalKey::Code(code),
                        state,
                        text,
                        ..
                    },
                ..
            } => {
                let pressed = state == ElementState::Pressed;
                if pressed {
                    self.keys_held.insert(code);
                    if code == KeyCode::Escape {
                        event_loop.exit();
                    }
                    if code == KeyCode::Space && !self.egui_ctx.wants_keyboard_input() {
                        self.trigger_target_dummy_impact();
                    }
                    if code == KeyCode::F12 {
                        let p = PathBuf::from(format!(
                            "docs/screenshots/dragonfx_demo_capture_{}.png",
                            self.frame_counter
                        ));
                        if let Some(r) = self.renderer.as_mut() {
                            if let Some(parent) = p.parent() {
                                let _ = std::fs::create_dir_all(parent);
                            }
                            let _ = r.request_screenshot_png(&self.ctx, &p);
                            self.status_toast = format!("Screenshot salvato in {}", p.display());
                        }
                    }
                    if let Some(t) = text {
                        if !t.chars().any(|c| c.is_control()) {
                            self.egui_events.push(egui::Event::Text(t.to_string()));
                        }
                    }
                    if code == KeyCode::Backspace {
                        self.egui_events.push(egui::Event::Key {
                            key: egui::Key::Backspace,
                            physical_key: None,
                            pressed: true,
                            repeat: false,
                            modifiers: self.modifiers,
                        });
                    }
                } else {
                    self.keys_held.remove(&code);
                }
            }
            WindowEvent::RedrawRequested => {
                let now = Instant::now();
                let dt = (now - self.last_frame).as_secs_f32().clamp(0.001, 0.05);
                self.last_frame = now;
                self.last_frame_ms = dt * 1000.0;
                self.fps_smooth = self.fps_smooth * 0.9 + (1.0 / dt) * 0.1;
                self.frame_counter += 1;

                let t_cpu = Instant::now();
                self.update_simulation(dt);
                let niagara_mesh = self.build_live_particle_mesh();
                let (win_w, win_h, ppp) = self
                    .window
                    .as_ref()
                    .map(|w| {
                        let s = w.inner_size();
                        (
                            s.width.max(1) as f32,
                            s.height.max(1) as f32,
                            w.scale_factor() as f32,
                        )
                    })
                    .unwrap_or((1280.0, 720.0, 1.0));
                let (prims, tex_delta) = self.build_ui(win_w, win_h, ppp);
                self.last_cpu_ms = t_cpu.elapsed().as_secs_f32() * 1000.0;

                // Optional automated multi-shot capture mode (--capture-demo <dir>)
                if let Some(dir) = self.capture_dir.clone() {
                    let _ = std::fs::create_dir_all(&dir);
                    if self.frame_counter == 12 {
                        if let Some(r) = self.renderer.as_mut() {
                            let _ = r.request_screenshot_png(
                                &self.ctx,
                                &dir.join("dragonfx_demo_lab.png"),
                            );
                        }
                    } else if self.frame_counter == 18 {
                        self.multi_effect_mode = true;
                        if let Some(m2) = self
                            .vault
                            .get("rde.official.hero_vfx.phantom_crescent_slash")
                            .cloned()
                        {
                            self.spawn_vault_asset(&m2, Vec3::new(-2.4, 0.2, -1.2));
                        }
                        if let Some(m3) = self
                            .vault
                            .get("rde.official.hero_vfx.astral_energy_beam")
                            .cloned()
                        {
                            self.spawn_vault_asset(&m3, Vec3::new(2.2, 0.3, -1.0));
                        }
                        self.trigger_target_dummy_impact();
                    } else if self.frame_counter == 26 {
                        if let Some(r) = self.renderer.as_mut() {
                            let _ = r.request_screenshot_png(
                                &self.ctx,
                                &dir.join("dragonfx_demo_multi_combat.png"),
                            );
                        }
                    } else if self.frame_counter >= 30 {
                        event_loop.exit();
                        return;
                    }
                }

                if let Some(r) = self.renderer.as_mut() {
                    let _ = r.update_egui_textures(&tex_delta);
                    let _ = r.render_frame(
                        &self.ctx,
                        &self.camera,
                        None,
                        Some(&niagara_mesh),
                        &prims,
                        ppp,
                        dt,
                    );
                }
                if let Some(w) = self.window.as_ref() {
                    w.request_redraw();
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(w) = self.window.as_ref() {
            w.request_redraw();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn authored_tornado_layers_emit_distinct_niagara_modes() {
        let mut app = DragonFxDemoApp::new(None, false);
        for (id, expected_modes) in [
            ("rde.official.vfx.fire_tornado", &[0, 1, 5][..]),
            ("rde.official.vfx.wind_tornado", &[0, 7][..]),
            ("rde.official.vfx.water_vortex", &[0, 5][..]),
        ] {
            let meta = app.vault.get(id).unwrap().clone();
            app.spawn_visual_asset(&meta, Vec3::ZERO).unwrap();
            app.update_simulation(1.0 / 60.0);
            let mesh = app.build_live_particle_mesh();
            let modes: std::collections::BTreeSet<_> = mesh
                .vertices
                .iter()
                .map(|vertex| vertex.normal[0] as u8)
                .collect();
            assert_eq!(
                modes.into_iter().collect::<Vec<_>>(),
                expected_modes,
                "{id}"
            );
            assert!(mesh
                .vertices
                .iter()
                .all(|vertex| (0.0..1.0).contains(&vertex.normal[2])));
        }
    }

    #[test]
    fn preview_allocates_all_authored_layers_and_reacts_to_quality() {
        let mut app = DragonFxDemoApp::new(None, false);
        let meta = app
            .vault
            .get("rde.official.hero_vfx.solar_plasma_orb")
            .unwrap()
            .clone();
        let preview_id = app.spawn_visual_asset(&meta, Vec3::ZERO).unwrap();
        let populations = |app: &DragonFxDemoApp| {
            app.active_effects
                .iter()
                .map(|layer| layer.particles.len())
                .collect::<Vec<_>>()
        };
        assert_eq!(populations(&app), [3000, 600, 1000]);
        let material = app
            .vault
            .get("rde.official.vfx_material.plasma_core")
            .unwrap();
        let payload = DragonFxDemoApp::read_vault_payload(material).unwrap();
        assert!(app.active_effects.iter().all(|layer| {
            layer.preview_id == preview_id
                && Some(layer.primary_color) == preview_color(&payload["base_color"])
        }));
        let light = app.active_effects[0].light_entity.unwrap();
        assert!(app.ctx.world.read().get(light).unwrap().active);

        app.quality = QualityTier::Low;
        app.refresh_preview_quality();
        assert_eq!(populations(&app), [1050, 0, 0]);
        assert!(!app.ctx.world.read().get(light).unwrap().active);

        app.quality = QualityTier::High;
        app.refresh_preview_quality();
        assert_eq!(populations(&app), [3000, 600, 1000]);
        assert!(app.ctx.world.read().get(light).unwrap().active);
        app.remove_effect_preview(preview_id);
        assert!(app.active_effects.is_empty());
        assert!(app.ctx.world.read().get(light).is_none());
    }

    #[test]
    fn preview_removes_dynamic_assets_and_caps_aggregate_particles() {
        let mut app = DragonFxDemoApp::new(None, false);
        let beam = app
            .vault
            .get("rde.official.hero_vfx.astral_energy_beam")
            .unwrap()
            .clone();
        let preview_id = app.spawn_visual_asset(&beam, Vec3::ZERO).unwrap();
        let mesh = app.active_effects[0].mesh_name.clone();
        let material = app.active_effects[0].mat_name.clone();
        assert!(app.ctx.contains_mesh(&mesh));
        assert!(app.ctx.materials.read().get(&material).is_some());

        app.multi_effect_mode = true;
        app.quality = QualityTier::Ultra;
        for _ in 0..10 {
            app.spawn_visual_asset(&beam, Vec3::ZERO).unwrap();
        }
        assert_eq!(
            app.active_effects
                .iter()
                .map(|layer| layer.particles.len())
                .sum::<usize>(),
            MAX_PREVIEW_PARTICLES
        );

        app.remove_effect_preview(preview_id);
        assert!(!app.ctx.contains_mesh(&mesh));
        assert!(app.ctx.materials.read().get(&material).is_none());
        assert_eq!(app.active_effects.len(), 30);
    }

    #[test]
    fn multi_slash_emits_staggered_translucent_ribbons_without_static_mesh() {
        let mut app = DragonFxDemoApp::new(None, false);
        let effect = app
            .vault
            .get("rde.official.vfx.multi_slash")
            .unwrap()
            .clone();
        app.spawn_visual_asset(&effect, Vec3::ZERO).unwrap();
        assert!(app
            .active_effects
            .iter()
            .all(|layer| layer.mesh_entity.is_none()));
        let layer = &mut app.active_effects[0];
        let sample = |layer: &mut ActiveEffectInstance, phase| {
            layer.elapsed_s = phase * layer.duration_s;
            let mut verts = Vec::new();
            let mut indices = Vec::new();
            append_weapon_ribbons(layer, Vec3::NEG_Z, &mut verts, &mut indices);
            assert!(verts.iter().all(|v| {
                v.normal[0] == 2.0
                    && Vec3::from_array(v.position).is_finite()
                    && (0.0..1.0).contains(&v.color[3])
            }));
            verts
        };
        let first = sample(layer, 0.06);
        let overlap = sample(layer, 0.32);
        let fading = sample(layer, 0.90);
        assert_eq!(first.len(), 74);
        assert_eq!(overlap.len(), 3 * first.len());
        assert!(overlap[0].color[3] > fading[0].color[3]);
        assert_ne!(first[0].position, overlap[0].position);
        assert!(sample(layer, 1.0).is_empty());
    }

    #[test]
    fn official_vfx_build_live_preview_geometry_for_every_asset() {
        let mut app = DragonFxDemoApp::new(None, false);
        let effects: Vec<_> = app
            .vault
            .all_records()
            .iter()
            .filter(|meta| meta.content_type == "vfx")
            .cloned()
            .collect();
        assert_eq!(effects.len(), 192);
        for meta in effects {
            let payload = DragonFxDemoApp::read_vault_payload(&meta).unwrap();
            let expected_layers = payload["layers"].as_array().unwrap().len();
            let preview = app.spawn_visual_asset(&meta, Vec3::ZERO).unwrap();
            assert_eq!(app.active_effects.len(), expected_layers, "{}", meta.id);
            assert!(app
                .active_effects
                .iter()
                .all(|layer| layer.preview_id == preview));

            app.update_simulation(1.0 / 60.0);
            let mesh = app.build_live_particle_mesh();
            assert!(!mesh.indices.is_empty(), "{}", meta.id);
            assert!(mesh
                .vertices
                .iter()
                .all(|vertex| Vec3::from_array(vertex.position).is_finite()));
        }
    }

    #[test]
    fn temporal_capture_samples_fixed_steps_inside_the_phase() {
        assert_eq!(temporal_sample_frames(1.0), vec![1, 20, 40, 59]);
        assert_eq!(temporal_sample_frames(0.5), vec![1, 10, 20, 29]);
        assert_eq!(temporal_sample_frames(0.016), vec![1]);
    }

    #[test]
    fn simultaneous_skills_finish_without_replacing_another_selected_effect() {
        let mut app = DragonFxDemoApp::new(None, false);
        app.multi_effect_mode = true;
        let charged = app
            .vault
            .get("rde.official.skill.charged_energy_attack")
            .unwrap()
            .clone();
        let burst = app
            .vault
            .get("rde.official.skill.arcane_explosion_skill")
            .unwrap()
            .clone();
        let retained = app.vault.get("rde.official.vfx.ice_trail").unwrap().clone();
        app.spawn_vault_asset(&charged, Vec3::X);
        app.spawn_vault_asset(&burst, Vec3::Y);
        app.spawn_vault_asset(&retained, Vec3::Z);
        let selected = app.edit_preview_id;
        assert_eq!(app.skill_previews.len(), 2);
        app.paused = true;
        app.update_simulation(0.8);
        assert_eq!(app.skill_previews.len(), 2);
        app.paused = false;
        app.update_simulation(0.8);
        assert_eq!(app.skill_previews.len(), 1);
        assert!((app.skill_phase_remaining().unwrap() - 1.0).abs() < 0.0001);
        assert_eq!(app.edit_preview_id, selected);
        app.update_simulation(1.01);
        assert!(app.skill_previews.is_empty());
        assert!(!app.active_effects.is_empty());
        assert!(app
            .active_effects
            .iter()
            .all(|effect| effect.asset_id == retained.id));
        assert_eq!(app.selected_asset_id.as_deref(), Some(retained.id.as_str()));
    }

    #[test]
    fn vault_effects_resolve_their_layers_and_skill_phases() {
        let vault = open_default_dragonvault(None).unwrap();
        let mut counts = [0; 4];
        let mut phases_seen = 0;
        for meta in vault.all_records() {
            match meta.content_type.as_str() {
                "vfx" => {
                    let payload = DragonFxDemoApp::read_vault_payload(meta).unwrap_or_else(|| {
                        panic!(
                            "missing vfx payload for {} ({:?})",
                            meta.id, meta.payload_path
                        )
                    });
                    counts[0] += 1;
                    let layers = payload["layers"].as_array().unwrap();
                    assert!(!layers.is_empty(), "{}", meta.id);
                    for layer in layers {
                        assert!(layer["shape"].is_string() && layer["renderer"].is_string());
                        if let Some(id) = layer["material_ref"].as_str() {
                            assert_eq!(vault.get(id).unwrap().content_type, "vfx_material");
                        }
                        for module in layer["modules"].as_array().unwrap() {
                            let id = module.as_str().unwrap();
                            assert_eq!(vault.get(id).unwrap().content_type, "vfx_module");
                            assert!(
                                meta.dependencies
                                    .iter()
                                    .any(|dependency| dependency.asset_id == id
                                        && !dependency.optional),
                                "{} omits required module {id}",
                                meta.id
                            );
                        }
                    }
                }
                "skill" => {
                    let payload = DragonFxDemoApp::read_vault_payload(meta).unwrap_or_else(|| {
                        panic!(
                            "missing skill payload for {} ({:?})",
                            meta.id, meta.payload_path
                        )
                    });
                    counts[1] += 1;
                    let phases = payload["phases"].as_array().unwrap();
                    assert!(!phases.is_empty(), "{}", meta.id);
                    for phase in phases {
                        phases_seen += 1;
                        assert!(phase["duration_s"].as_f64().unwrap() > 0.0);
                        let effect = vault.get(phase["vfx_asset_id"].as_str().unwrap()).unwrap();
                        assert_eq!(effect.content_type, "vfx");
                    }
                }
                "vfx_material" => {
                    let _ = DragonFxDemoApp::read_vault_payload(meta).unwrap_or_else(|| {
                        panic!(
                            "missing vfx_material payload for {} ({:?})",
                            meta.id, meta.payload_path
                        )
                    });
                    counts[2] += 1;
                }
                "vfx_module" => {
                    let _ = DragonFxDemoApp::read_vault_payload(meta).unwrap_or_else(|| {
                        panic!(
                            "missing vfx_module payload for {} ({:?})",
                            meta.id, meta.payload_path
                        )
                    });
                    counts[3] += 1;
                }
                _ => {}
            }
        }
        assert_eq!(counts, [192, 30, 40, 24]);
        assert_eq!(phases_seen, 46);
    }

    #[test]
    fn teleport_layers_follow_opposite_transition_directions() {
        let entry: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../content/official/vfx/teleport_in.vfx.json"
        ))
        .unwrap();
        let exit: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../content/official/vfx/teleport_out.vfx.json"
        ))
        .unwrap();
        for layer_index in 0..2 {
            let profile = |payload: &serde_json::Value| {
                let layers = payload["layers"].as_array().unwrap();
                ParticleProfile::for_asset_layer(
                    "Billboard",
                    "Cylinder",
                    layers.get(layer_index),
                    layers.first(),
                )
            };
            let inward = profile(&entry);
            let outward = profile(&exit);
            assert!(inward.uses_particle_silhouette() && outward.uses_particle_silhouette());
            assert_eq!(inward.sample_phase(0.7, 0.25), 0.25);
            for seed in 1..=64 {
                let radius = |profile: ParticleProfile, phase| {
                    let p = profile.local_position(seed, phase).unwrap();
                    glam::Vec2::new(p.x, p.z).length()
                };
                assert!(radius(inward, 0.0) > radius(inward, 0.85));
                assert!(radius(outward, 0.0) < radius(outward, 0.85));
            }
        }
    }

    #[test]
    fn official_trails_have_distinct_trajectories() {
        let inputs = [
            include_str!("../../../../content/official/vfx/energy_trail.vfx.json"),
            include_str!("../../../../content/official/vfx/electric_trail.vfx.json"),
            include_str!("../../../../content/official/vfx/electric_trail_bolt.vfx.json"),
            include_str!("../../../../content/official/vfx/fire_trail.vfx.json"),
            include_str!("../../../../content/official/vfx/smoke_trail.vfx.json"),
            include_str!("../../../../content/official/vfx/wind_trail.vfx.json"),
            include_str!("../../../../content/official/vfx/ice_trail.vfx.json"),
            include_str!("../../../../content/official/vfx/water_trail.vfx.json"),
        ];
        let positions = inputs.map(|input| {
            let payload: serde_json::Value = serde_json::from_str(input).unwrap();
            let layers = payload["layers"].as_array().unwrap();
            let shape = layers[0]["shape"].as_str().unwrap();
            let main =
                ParticleProfile::for_asset_layer("Ribbon", shape, layers.first(), layers.first());
            let secondary =
                ParticleProfile::for_asset_layer("Billboard", shape, layers.get(1), layers.first());
            assert!(main.uses_particle_silhouette());
            let position = |profile: ParticleProfile| profile.local_position(51, 0.46).unwrap();
            assert_eq!(position(main), position(secondary));
            position(main)
        });
        for (index, position) in positions.iter().enumerate() {
            for other in &positions[..index] {
                assert!(
                    position.distance(*other) > 0.10,
                    "{index}: {position:?} {other:?}"
                );
            }
        }
    }

    #[test]
    fn crescent_mesh_and_particles_share_forward_alignment() {
        let center = crescent_point(0.5, 0.5);
        for roll in [0.0, std::f32::consts::FRAC_PI_2, 0.75] {
            let rotation = crescent_rotation(roll);
            assert!((rotation * center).z < -1.5);
            assert!((rotation * Vec3::X).abs_diff_eq(Vec3::NEG_Z, 0.0001));
        }
        for seed in 1..=64 {
            let local = ParticleProfile::Crescent.local_position(seed, 0.3).unwrap();
            let world =
                particle_in_effect(ParticleProfile::Crescent, "vertical_slash", seed, 0.3).unwrap();
            assert!(world.abs_diff_eq(
                crescent_rotation(std::f32::consts::FRAC_PI_2) * local,
                0.0001
            ));
            let start = particle_in_effect(ParticleProfile::Crescent, "vertical_slash", seed, 0.02)
                .unwrap();
            let finish =
                particle_in_effect(ParticleProfile::Crescent, "vertical_slash", seed, 0.92)
                    .unwrap();
            assert!(start.y - finish.y > 0.5);
        }
    }

    #[test]
    fn helix_profiles_generate_finite_distinct_ribbon_silhouettes() {
        let motions = [
            HelixMotion::Dragon,
            HelixMotion::Wind,
            HelixMotion::Tornado,
            HelixMotion::Water,
        ];
        let specs = motions.map(HelixMotion::spec);
        assert_eq!(specs.map(|spec| spec.strands), [1, 2, 3, 2]);
        assert!(specs[2].radius(0.9) > specs[2].radius(0.1));
        assert!(specs[3].radius(0.9) < specs[3].radius(0.1));
        for (motion, spec) in motions.into_iter().zip(specs) {
            let mesh = make_helix_ribbons("helix-test", motion);
            assert_eq!(mesh.vertices.len(), spec.strands as usize * 81 * 2);
            assert!(mesh
                .vertices
                .iter()
                .all(|v| Vec3::from_array(v.position).is_finite()));
            let first = Vec3::from_array(mesh.vertices[80].position);
            let second = Vec3::from_array(mesh.vertices[81].position);
            assert!((first.y - second.y).abs() > 0.1);
        }
    }

    #[test]
    fn reported_hero_effects_keep_distinct_particle_silhouettes() {
        for seed in 1..=200 {
            for phase in [0.0, 0.3, 0.8] {
                let slash = ParticleProfile::for_layer("ProceduralSurface", "Arc")
                    .local_position(seed, phase)
                    .unwrap();
                let angle = slash.z.atan2(slash.x);
                let taper = ((angle / CRESCENT_ANGLE + 0.5) * std::f32::consts::PI).sin();
                let radius = Vec3::new(slash.x, 0.0, slash.z).length();
                assert!(angle.abs() <= CRESCENT_ANGLE * 0.5 + 0.0001);
                assert!(radius >= CRESCENT_INNER - 0.0001);
                assert!(
                    radius <= CRESCENT_INNER + (CRESCENT_OUTER - CRESCENT_INNER) * taper + 0.0001
                );

                let beam = ParticleProfile::for_layer("Beam", "Cylinder")
                    .local_position(seed, phase)
                    .unwrap();
                assert!((-9.0..=0.0).contains(&beam.z));
                assert!(beam.truncate().length() < 0.52);

                let sphere = ParticleProfile::for_layer("ProceduralSurface", "Sphere")
                    .local_position(seed, phase)
                    .unwrap();
                assert!((1.05..1.27).contains(&sphere.length()));

                let vortex = ParticleProfile::for_layer("Ribbon", "Helix")
                    .local_position(seed, phase)
                    .unwrap();
                let height = (vortex.y + 0.5) / 3.4;
                let radius = Vec3::new(vortex.x, 0.0, vortex.z).length();
                assert!((0.0..=1.0).contains(&height));
                assert!((radius - HelixMotion::Default.spec().radius(height)).abs() <= 0.116);
            }
        }
    }
}

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let temporal = args.iter().position(|arg| arg == "--capture-temporal");
    if let Some(index) = temporal {
        anyhow::ensure!(
            index == 1
                && args.get(2).is_some_and(|arg| !arg.starts_with("--"))
                && args[3..].iter().all(|arg| !arg.starts_with("--")),
            "Usage: dragonfx-demo --capture-temporal <empty-output-dir> [asset-id ...]",
        );
    }
    let capture_dir = args
        .windows(2)
        .find(|w| {
            matches!(
                w[0].as_str(),
                "--capture-demo" | "--capture-catalog" | "--capture-temporal"
            )
        })
        .map(|w| PathBuf::from(&w[1]));

    let event_loop = EventLoop::new()?;
    event_loop.set_control_flow(ControlFlow::Poll);
    let capture_catalog = args.iter().any(|arg| arg == "--capture-catalog");
    let mut app = DragonFxDemoApp::new(capture_dir, capture_catalog);
    app.capture_temporal = temporal.map(|index| args[index + 2..].to_vec());
    event_loop.run_app(&mut app)?;
    if let Some(error) = app.capture_error {
        return Err(error);
    }
    Ok(())
}
