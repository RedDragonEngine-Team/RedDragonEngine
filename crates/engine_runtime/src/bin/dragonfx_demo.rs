//! DragonFX Interactive 3D Showcase (`dragonfx-demo.exe`).
//!
//! Real standalone Vulkan 1.3 + egui 3D application powered directly by RedDragonEngine:
//! - Dynamically enumerates ALL assets from `DragonVaultIndex` (32 Hero VFX, 160 Standard VFX,
//!   30 Skills, 40 Materials, 24 Modules — zero hardcoded effect lists!).
//! - Two interactive modes: **Effect Laboratory** & **Free Showcase** (WASD/QE + Mouse Orbit + Zoom).
//! - Renders REAL 3D procedural geometry (beams, slashes, auras, spheres, portals, tornados,
//!   lightning, rings, crystals) + live animated 3D particles (`niagara_mesh`) + dynamic lights
//!   illuminating the 3D Arena & interactive Target Dummy!

use engine_assets::dragonvault::{open_default_dragonvault, ContentMetadata, DragonVaultIndex, VaultQuery};
use engine_core::camera::Camera;
use engine_core::material::{Material, PhysicalSurfaceType};
use engine_core::mesh::{MeshData, Vertex};
use engine_core::perf_budget::{FramePacingConfig, PresentModePreference};
use engine_core::world::{Entity, EntityId, LightComponent, LightKind, Transform};
use engine_core::EngineContext;
use engine_render::niagara::dragonfx_ultra::{QualityTier, VfxPhysicalSurface};
use engine_render::niagara::geometry_vfx::generate_lightning_bolt;
use engine_render::vulkan_renderer::VulkanRenderer;
use glam::{Quat, Vec3};
use std::collections::HashSet;
use std::path::PathBuf;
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
    asset_id: String,
    title: String,
    content_type: String,
    renderer_kind: String,
    shape_kind: String,
    family: String,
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
    particles: Vec<LiveParticle>,
    mesh_entity: Option<EntityId>,
    light_entity: Option<EntityId>,
    mesh_name: String,
    mat_name: String,
}

#[derive(Clone, Copy)]
enum ParticleProfile {
    Beam,
    Crescent,
    Sphere,
    Helix,
    Plume,
    Ring,
    Cylinder,
    Spline,
    Cloud,
    Free,
}

impl ParticleProfile {
    fn for_layer(renderer: &str, shape: &str) -> Self {
        if renderer.eq_ignore_ascii_case("Beam") || shape.eq_ignore_ascii_case("Beam") {
            Self::Beam
        } else if shape.eq_ignore_ascii_case("Arc") {
            Self::Crescent
        } else if shape.eq_ignore_ascii_case("Sphere") {
            Self::Sphere
        } else if shape.eq_ignore_ascii_case("Helix") {
            Self::Helix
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
                Some(Vec3::new(angle.cos() * radius, angle.sin() * radius, -9.0 * along))
            }
            Self::Crescent => {
                let angle = (u - 0.5) * CRESCENT_ANGLE;
                let taper = (u * std::f32::consts::PI).sin();
                let across = 0.15 + 0.7 * (v + phase * 0.35).fract();
                let radius = CRESCENT_INNER + (CRESCENT_OUTER - CRESCENT_INNER) * taper * across;
                Some(Vec3::new(angle.cos() * radius, 0.12 * taper * across + 0.025, angle.sin() * radius))
            }
            Self::Sphere => {
                let y = 2.0 * v - 1.0;
                let planar = (1.0 - y * y).sqrt();
                Some(Vec3::new(angle.cos() * planar, y, angle.sin() * planar) * (1.06 + 0.20 * w))
            }
            Self::Helix => {
                let height = (w + phase).fract();
                let strand = (seed % 3) as f32 * std::f32::consts::TAU / 3.0;
                let angle = helix_angle(height) + strand + (u - 0.5) * 0.26;
                let radius = helix_radius(height) + (v - 0.5) * 0.23;
                Some(Vec3::new(angle.cos() * radius, -0.5 + height * 3.4, angle.sin() * radius))
            }
            Self::Plume => {
                let height = (w + phase).fract();
                let radius = (0.12 + 1.15 * height) * v.sqrt();
                Some(Vec3::new(angle.cos() * radius, height * 2.8, angle.sin() * radius))
            }
            Self::Ring => {
                let radius = 1.65 + 0.26 * (v * 2.0 - 1.0);
                Some(Vec3::new(angle.cos() * radius, (w - 0.5) * 0.25, angle.sin() * radius))
            }
            Self::Cylinder => {
                let height = (w + phase).fract();
                let radius = 0.35 + v * 0.52;
                Some(Vec3::new(angle.cos() * radius, (height - 0.5) * 3.2, angle.sin() * radius))
            }
            Self::Spline => {
                let along = (w + phase).fract();
                Some(Vec3::new(
                    (along * std::f32::consts::TAU).sin() * 0.7 + (u - 0.5) * 0.2,
                    along * 1.7 + (v - 0.5) * 0.2,
                    -along * 4.0,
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

fn particle_in_effect(profile: ParticleProfile, asset_id: &str, seed: u32, phase: f32) -> Option<Vec3> {
    let local = profile.local_position(seed, phase)?;
    if matches!(profile, ParticleProfile::Crescent) {
        let rotations = slash_rotations(asset_id);
        Some(Quat::from_rotation_x(rotations[seed as usize % rotations.len()]) * local)
    } else {
        Some(local)
    }
}

fn helix_angle(height: f32) -> f32 {
    height * 2.0 * std::f32::consts::TAU
}

fn helix_radius(height: f32) -> f32 {
    0.62 + 0.61 * height
}

fn make_helix_ribbons(name: &str) -> MeshData {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    const STEPS: u32 = 64;
    for strand in 0..3 {
        let base = vertices.len() as u32;
        for step in 0..=STEPS {
            let u = step as f32 / STEPS as f32;
            let angle = helix_angle(u) + strand as f32 * std::f32::consts::TAU / 3.0;
            let radial = Vec3::new(angle.cos(), 0.0, angle.sin());
            for side in [0.0, 1.0] {
                let point = radial * (helix_radius(u) + (side - 0.5) * 0.22)
                    + Vec3::Y * (-0.5 + u * 3.4);
                vertices.push(Vertex {
                    position: point.to_array(),
                    normal: Vec3::Y.to_array(),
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
    } else if s.contains("void") || s.contains("portal") || s.contains("gravity") || s.contains("reality") {
        ([0.62, 0.14, 1.0], [0.12, 0.02, 0.32])
    } else if f.contains("fire") || s.contains("fire") || s.contains("inferno") || s.contains("phoenix") {
        ([1.0, 0.52, 0.08], [0.95, 0.12, 0.02])
    } else if f.contains("ice") || s.contains("ice") || s.contains("frost") || s.contains("snow") {
        ([0.62, 0.94, 1.0], [0.18, 0.56, 0.98])
    } else if f.contains("water") || s.contains("water") {
        ([0.16, 0.84, 0.96], [0.06, 0.36, 0.78])
    } else if f.contains("lightning") || s.contains("lightning") || s.contains("electric") {
        ([0.55, 0.88, 1.0], [0.25, 0.42, 1.0])
    } else if f.contains("smoke") || f.contains("dust") || s.contains("smoke") || s.contains("sand") {
        ([0.74, 0.70, 0.64], [0.28, 0.26, 0.25])
    } else if f.contains("magic") || f.contains("cosmic") || s.contains("arcane") || s.contains("heal") {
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
            verts.push(Vertex { position: (n * radius).to_array(), normal: n.to_array(), uv: [u, v], color: [1.0; 4] });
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
        verts.push(Vertex { position: [c * radius, -half, s * radius], normal: [c, 0.0, s], uv: [u, 0.0], color: [1.0; 4] });
        verts.push(Vertex { position: [c * radius * taper_top, half, s * radius * taper_top], normal: [c, 0.0, s], uv: [u, 1.0], color: [1.0; 4] });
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
            verts.push(Vertex { position: (center + n * minor).to_array(), normal: n.to_array(), uv: [u, v], color: [1.0; 4] });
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

fn make_crescent_slash(name: &str, inner_r: f32, outer_r: f32, segs: u32) -> MeshData {
    let mut verts = Vec::new();
    let mut inds = Vec::new();
    for i in 0..=segs {
        let t = i as f32 / segs as f32;
        let a = (t - 0.5) * CRESCENT_ANGLE;
        let taper = (t * std::f32::consts::PI).sin();
        let r_out = inner_r + (outer_r - inner_r) * taper;
        verts.push(Vertex { position: [a.cos() * inner_r, 0.0, a.sin() * inner_r], normal: [0.0, 1.0, 0.0], uv: [t, 0.0], color: [1.0; 4] });
        verts.push(Vertex { position: [a.cos() * r_out, 0.12 * taper, a.sin() * r_out], normal: [0.0, 1.0, 0.0], uv: [t, 1.0], color: [1.0; 4] });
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
        let mesh = make_crescent_slash(&inst.mesh_name, CRESCENT_INNER, CRESCENT_OUTER, 28);
        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        for &angle in slash_rotations(&inst.asset_id) {
            let rotation = Quat::from_rotation_x(angle);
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
    if r.contains("lightning") || inst.family.to_lowercase().contains("lightning") || inst.asset_id.contains("lightning") {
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
            let col = [inst.primary_color[0], inst.primary_color[1], inst.primary_color[2], 1.0];
            verts.push(Vertex { position: (seg.start - side).to_array(), normal: [0.0, 1.0, 0.0], uv: [0.0, 0.0], color: col });
            verts.push(Vertex { position: (seg.start + side).to_array(), normal: [0.0, 1.0, 0.0], uv: [0.0, 1.0], color: col });
            verts.push(Vertex { position: (seg.end + side).to_array(), normal: [0.0, 1.0, 0.0], uv: [1.0, 1.0], color: col });
            verts.push(Vertex { position: (seg.end - side).to_array(), normal: [0.0, 1.0, 0.0], uv: [1.0, 0.0], color: col });
            inds.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
        if !verts.is_empty() {
            return MeshData::new(&inst.mesh_name, verts, inds);
        }
    }
    if s.contains("ring") || inst.asset_id.contains("shockwave") || inst.asset_id.contains("portal") || inst.asset_id.contains("magic_circle") {
        return make_torus(&inst.mesh_name, 1.65 * sc, 0.22 * sc, 32, 14);
    }
    if s.contains("helix") || inst.asset_id.contains("tornado") || inst.asset_id.contains("vortex") || inst.asset_id.contains("aura") {
        return make_helix_ribbons(&inst.mesh_name);
    }
    make_uv_sphere(&inst.mesh_name, 1.05 * sc, 16, 24)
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
    skill_phases: std::collections::VecDeque<(ContentMetadata, f32, bool)>,
    skill_remaining: f32,
    skill_offset: Vec3,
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
            skill_phases: Default::default(),
            skill_remaining: 0.0,
            skill_offset: Vec3::ZERO,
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
            status_toast: "DragonFX Showcase 3D pronto — seleziona qualsiasi effetto da DragonVault!".into(),
            frame_counter: 0,
            capture_dir,
            capture_catalog,
        }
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
            let mut pil = Entity::new(format!("ArenaPillar_{}", i)).with_mesh("cube", "demo_pillar");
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
        let mut w = self.ctx.world.write();
        for inst in self.active_effects.drain(..) {
            if let Some(id) = inst.mesh_entity {
                w.despawn(id);
            }
            if let Some(id) = inst.light_entity {
                w.despawn(id);
            }
        }
    }

    fn spawn_vault_asset(&mut self, meta: &ContentMetadata, offset: Vec3) {
        self.skill_phases.clear();
        if meta.content_type == "vfx_module" {
            self.status_toast = format!("{}: modulo da usare in un layer VFX", meta.title);
            return;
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
        for phase in phases {
            let Some(id) = phase.get("vfx_asset_id").and_then(|value| value.as_str()) else {
                continue;
            };
            if let Some(effect) = self.vault.get(id).filter(|effect| effect.content_type == "vfx") {
                let duration = phase.get("duration_s").and_then(|value| value.as_f64()).unwrap_or(0.5);
                let hits_target = phase.get("hitbox_radius_m").and_then(|value| value.as_f64())
                    .is_some_and(|radius| radius > 0.0);
                self.skill_phases.push_back((effect.clone(), duration.max(0.016) as f32, hits_target));
            } else {
                self.ctx.logger.warn("DragonFX", format!("{}: effetto mancante {id}", meta.id));
            }
        }
        self.skill_offset = offset;
        if self.play_next_skill_phase() {
            self.selected_asset_id = Some(meta.id.clone());
            self.status_toast = format!("Anteprima skill: {}", meta.title);
        } else {
            self.status_toast = format!("Skill senza effetti disponibili: {}", meta.id);
        }
    }

    fn play_next_skill_phase(&mut self) -> bool {
        let Some((effect, duration, hits_target)) = self.skill_phases.pop_front() else {
            return false;
        };
        let skill = self.selected_asset_id.clone();
        self.spawn_visual_asset(&effect, self.skill_offset);
        self.selected_asset_id = skill;
        self.skill_remaining = duration;
        if hits_target && !self.capture_catalog {
            self.trigger_target_dummy_impact();
        }
        true
    }

    fn read_vault_payload(meta: &ContentMetadata) -> Option<serde_json::Value> {
        let path = meta.payload_path.as_ref()?;
        serde_json::from_slice(&std::fs::read(path).ok()?).ok()
    }

    fn spawn_visual_asset(&mut self, meta: &ContentMetadata, offset: Vec3) {
        let Some(effective_payload) = Self::read_vault_payload(meta) else {
            self.status_toast = format!("Asset illeggibile: {}", meta.id);
            return;
        };
        if !self.multi_effect_mode {
            self.clear_all_effects();
        }
        let first_layer = effective_payload
            .get("layers")
            .and_then(|l| l.as_array())
            .and_then(|a| a.first());
        let layer_material = first_layer
            .and_then(|layer| layer.get("material_ref"))
            .and_then(|value| value.as_str())
            .and_then(|id| self.vault.get(id))
            .and_then(Self::read_vault_payload);
        let renderer_kind = first_layer
            .and_then(|l| l.get("renderer"))
            .and_then(|v| v.as_str())
            .unwrap_or("Billboard")
            .to_string();
        let mut shape_kind = first_layer
            .and_then(|l| l.get("shape"))
            .and_then(|v| v.as_str())
            .unwrap_or("Sphere")
            .to_string();
        if meta.id.contains("multi_slash") {
            shape_kind = "Arc".into();
        }
        let base_budget = first_layer
            .and_then(|l| l.get("particle_budget"))
            .and_then(|v| v.as_u64())
            .unwrap_or(1024) as usize;
        let dur = effective_payload
            .get("duration_s")
            .and_then(|v| v.as_f64())
            .unwrap_or(3.5) as f32;

        let (mut p_col, s_col) = palette_for_family(&meta.subcategory, &meta.id);
        if let Some(arr) = effective_payload.get("base_color")
            .or_else(|| layer_material.as_ref().and_then(|material| material.get("base_color")))
            .or_else(|| effective_payload.pointer("/exposed_parameters/PrimaryColor/default"))
            .and_then(|v| v.as_array())
        {
            if arr.len() >= 3 {
                p_col = [
                    arr[0].as_f64().unwrap_or(0.5) as f32,
                    arr[1].as_f64().unwrap_or(0.8) as f32,
                    arr[2].as_f64().unwrap_or(1.0) as f32,
                ];
            }
        }

        self.edit_primary = p_col;
        self.edit_secondary = s_col;
        self.edit_intensity = effective_payload
            .get("hdr_intensity")
            .or_else(|| effective_payload.pointer("/exposed_parameters/Intensity/default"))
            .and_then(|v| v.as_f64())
            .unwrap_or(5.5) as f32;
        self.edit_duration = dur.clamp(0.5, 12.0);
        self.selected_asset_id = Some(meta.id.clone());

        let idx_tag = self.active_effects.len();
        let mesh_name = format!("dragonfx_mesh_{}_{}", idx_tag, self.frame_counter);
        let mat_name = format!("dragonfx_mat_{}_{}", idx_tag, self.frame_counter);
        let origin = Vec3::new(0.0, 1.35, 0.0) + offset;

        let mut inst = ActiveEffectInstance {
            asset_id: meta.id.clone(),
            title: meta.title.clone(),
            content_type: meta.content_type.clone(),
            renderer_kind,
            shape_kind,
            family: meta.subcategory.clone(),
            origin,
            primary_color: self.edit_primary,
            secondary_color: self.edit_secondary,
            intensity: self.edit_intensity,
            scale: self.edit_scale,
            speed: self.edit_speed,
            duration_s: self.edit_duration,
            elapsed_s: 0.0,
            looping: true,
            enabled: true,
            base_budget,
            particles: Vec::new(),
            mesh_entity: None,
            light_entity: None,
            mesh_name: mesh_name.clone(),
            mat_name: mat_name.clone(),
        };

        // Register dynamic HDR emissive material + procedural 3D VFX mesh in real EngineContext!
        let mut vfx_mat = Material::preset(mat_name.clone(), PhysicalSurfaceType::Metal);
        vfx_mat.base_color = [p_col[0], p_col[1], p_col[2], 0.92];
        vfx_mat.emissive = [
            p_col[0] * inst.intensity * 0.55,
            p_col[1] * inst.intensity * 0.55,
            p_col[2] * inst.intensity * 0.55,
        ];
        vfx_mat.roughness = 0.2;
        vfx_mat.metallic = 0.1;
        self.ctx.materials.write().insert(vfx_mat);

        let show_surface = inst.content_type == "vfx_material"
            || (!inst.shape_kind.eq_ignore_ascii_case("Cone")
                && !inst.shape_kind.eq_ignore_ascii_case("Box")
                && !(inst.shape_kind.eq_ignore_ascii_case("Sphere")
                    && matches!(inst.renderer_kind.as_str(), "Billboard" | "Volume" | "Ribbon")));
        if show_surface {
            self.ctx.insert_mesh(mesh_name.clone(), build_procedural_vfx_mesh(&inst));
        }

        {
            let mut w = self.ctx.world.write();
            if show_surface {
                let mut e = Entity::new(format!("VFX_{}", meta.title)).with_mesh(&mesh_name, &mat_name);
                e.transform.position = origin;
                e.transform.scale = Vec3::splat(inst.scale);
                inst.mesh_entity = Some(w.spawn(e));
            }

            let mut le = Entity::new(format!("VFXLight_{}", meta.title));
            le.transform.position = origin + Vec3::new(0.0, 0.8, 0.0);
            le.light = Some(LightComponent {
                kind: LightKind::Point,
                color: p_col,
                intensity: (inst.intensity * 1.4).clamp(1.0, 18.0),
                radius: 14.0 * inst.scale,
                inner_cone_deg: 25.0,
                outer_cone_deg: 45.0,
                rect_width: 1.0,
                rect_height: 1.0,
                cast_shadows: false,
            });
            inst.light_entity = Some(w.spawn(le));
        }

        // Seed initial live particles scaled by current QualityTier
        if inst.content_type != "vfx_material" {
            self.respawn_particles(&mut inst);
        }
        self.active_effects.push(inst);

        self.status_toast = format!("Attivo: {} ({})", meta.title, meta.id);
    }

    fn quality_density_multiplier(&self) -> f32 {
        match self.quality {
            QualityTier::Low => 0.30,
            QualityTier::Medium => 0.65,
            QualityTier::High => 1.0,
            QualityTier::Ultra => 1.6,
        }
    }

    fn respawn_particles(&self, inst: &mut ActiveEffectInstance) {
        let count = ((inst.base_budget as f32 * self.quality_density_multiplier()) as usize).clamp(80, 4500);
        inst.particles.clear();
        inst.particles.reserve(count);
        let profile = ParticleProfile::for_layer(&inst.renderer_kind, &inst.shape_kind);
        for i in 0..count {
            let s0 = fast_hash_f32((i as u32).wrapping_mul(747_796_405).wrapping_add(11));
            let s1 = fast_hash_f32((i as u32).wrapping_mul(2_891_336_453).wrapping_add(37));
            let s2 = fast_hash_f32((i as u32).wrapping_mul(1_664_525).wrapping_add(97));
            let ang = s0 * std::f32::consts::TAU;
            let rad = s1.sqrt() * 1.3 * inst.scale;
            let seed = i as u32 + 1;
            inst.particles.push(LiveParticle {
                pos: inst.origin + particle_in_effect(profile, &inst.asset_id, seed, s0).map(|p| p * inst.scale)
                    .unwrap_or_else(|| Vec3::new(ang.cos() * rad, (s2 - 0.3) * 1.6 * inst.scale, ang.sin() * rad)),
                vel: Vec3::new(ang.cos() * 1.8, 1.4 + s2 * 2.8, ang.sin() * 1.8),
                age: s0 * 1.5,
                life: 0.9 + s1 * 1.8,
                size: (0.06 + s2 * 0.11) * inst.scale,
                seed,
            });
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
        if !self.skill_phases.is_empty() && !self.paused {
            self.skill_remaining -= dt;
            if self.skill_remaining <= 0.0 {
                self.play_next_skill_phase();
            }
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
            let fwd = Vec3::new(-self.orbit_yaw.sin(), 0.0, -self.orbit_yaw.cos()).normalize_or_zero();
            let right = fwd.cross(Vec3::Y).normalize_or_zero();
            let spd = if self.keys_held.contains(&KeyCode::ShiftLeft) { 11.0 } else { 5.5 } * dt;
            if self.keys_held.contains(&KeyCode::KeyW) { self.orbit_center += fwd * spd; }
            if self.keys_held.contains(&KeyCode::KeyS) { self.orbit_center -= fwd * spd; }
            if self.keys_held.contains(&KeyCode::KeyD) { self.orbit_center += right * spd; }
            if self.keys_held.contains(&KeyCode::KeyA) { self.orbit_center -= right * spd; }
            if self.keys_held.contains(&KeyCode::KeyE) { self.orbit_center.y += spd; }
            if self.keys_held.contains(&KeyCode::KeyQ) { self.orbit_center.y = (self.orbit_center.y - spd).max(0.5); }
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
            let mesh_scale = inst.scale * (1.0 + 0.12 * (t * 5.0).sin());
            let mesh_rotation = Quat::from_rotation_y(t * 1.4);

            // Animate procedural mesh transform & emissive pulse
            if let Some(mid) = inst.mesh_entity {
                if let Some(e) = self.ctx.world.write().get_mut(mid) {
                    e.transform.position = inst.origin;
                    e.transform.scale = Vec3::splat(mesh_scale);
                    e.transform.rotation = mesh_rotation;
                }
            }
            if let Some(mat) = self.ctx.materials.write().get_mut(&inst.mat_name) {
                let pulse = 0.75 + 0.35 * (t * 6.0).sin().abs();
                mat.base_color = [inst.primary_color[0], inst.primary_color[1], inst.primary_color[2], 0.92];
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
                        l.intensity = (inst.intensity * (1.2 + 0.4 * (t * 7.0).sin().abs())).clamp(0.5, 22.0);
                        l.radius = 14.0 * inst.scale;
                    }
                }
            }

            // Step live 3D particles with vortex + curl + buoyancy + floor bounce
            let profile = ParticleProfile::for_layer(&inst.renderer_kind, &inst.shape_kind);
            for p in &mut inst.particles {
                p.age += eff_dt;
                if let Some(local) = particle_in_effect(
                    profile, &inst.asset_id, p.seed, (p.age / p.life).fract()
                ) {
                    if p.age >= p.life {
                        p.age %= p.life;
                    }
                    p.pos = inst.origin + mesh_rotation * (local * mesh_scale);
                    continue;
                }
                if p.age >= p.life {
                    let s0 = fast_hash_f32(p.seed.wrapping_mul(747_796_405).wrapping_add((t * 1000.0) as u32));
                    let s1 = fast_hash_f32(p.seed.wrapping_mul(2_891_336_453).wrapping_add(19));
                    let s2 = fast_hash_f32(p.seed.wrapping_mul(1_664_525).wrapping_add(53));
                    let ang = s0 * std::f32::consts::TAU;
                    let rad = s1.sqrt() * 1.15 * inst.scale;
                    p.age = 0.0;
                    p.life = (0.7 + s2 * 1.6) / inst.speed.max(0.2);
                    p.size = (0.055 + s1 * 0.11) * inst.scale;
                    p.pos = inst.origin + Vec3::new(ang.cos() * rad, (s2 - 0.2) * 1.1 * inst.scale, ang.sin() * rad);
                    p.vel = Vec3::new(ang.cos() * 1.4, 1.8 + s2 * 2.5, ang.sin() * 1.4);
                } else {
                    let rel = p.pos - inst.origin;
                    let vortex = Vec3::new(-rel.z, 0.0, rel.x) * 2.2;
                    let turb = Vec3::new(
                        (p.pos.y * 2.7 + t * 4.0).sin(),
                        (p.pos.x * 2.3 + t * 3.5).cos(),
                        (p.pos.z * 2.9 - t * 4.2).sin(),
                    ) * 1.2;
                    p.vel = (p.vel + (vortex + turb + Vec3::new(0.0, -1.8, 0.0)) * eff_dt) * (1.0 - 0.4 * eff_dt).max(0.0);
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
            for p in &inst.particles {
                let u = (p.age / p.life.max(0.01)).clamp(0.0, 1.0);
                let sz = p.size * (1.0 - 0.55 * u);
                let r = inst.primary_color[0] + (inst.secondary_color[0] - inst.primary_color[0]) * u;
                let g = inst.primary_color[1] + (inst.secondary_color[1] - inst.primary_color[1]) * u;
                let b = inst.primary_color[2] + (inst.secondary_color[2] - inst.primary_color[2]) * u;
                let a = (1.0 - u).clamp(0.0, 1.0);
                let hdr = (inst.intensity * 0.35).clamp(0.6, 3.0);
                let col = [(r * hdr).min(1.0), (g * hdr).min(1.0), (b * hdr).min(1.0), a];
                let rx = cam_right * sz;
                let uy = cam_up * sz;
                let base = verts.len() as u32;
                verts.push(Vertex { position: (p.pos - rx - uy).to_array(), normal: [0.0, 1.0, 0.0], uv: [0.0, 0.0], color: col });
                verts.push(Vertex { position: (p.pos + rx - uy).to_array(), normal: [0.0, 1.0, 0.0], uv: [1.0, 0.0], color: col });
                verts.push(Vertex { position: (p.pos + rx + uy).to_array(), normal: [0.0, 1.0, 0.0], uv: [1.0, 1.0], color: col });
                verts.push(Vertex { position: (p.pos - rx + uy).to_array(), normal: [0.0, 1.0, 0.0], uv: [0.0, 1.0], color: col });
                inds.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
            }
        }
        MeshData::new("dragonfx_live_particles", verts, inds)
    }

    fn build_ui(&mut self, win_w: f32, win_h: f32, ppp: f32) -> (Vec<egui::ClippedPrimitive>, egui::TexturesDelta) {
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
        let mut env_changed = false;
        let mut params_changed = false;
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
                    ui.label(egui::RichText::new(format!("Effetti Attivi ({})", self.active_effects.len())).strong());
                    for inst in &mut self.active_effects {
                        ui.checkbox(&mut inst.enabled, &inst.title);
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

        if clear_req {
            self.skill_phases.clear();
            self.clear_all_effects();
            self.status_toast = "Tutti gli effetti rimossi.".into();
        }
        if let Some(meta) = spawn_req {
            let offset = if self.multi_effect_mode {
                let k = self.active_effects.len() as f32;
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
        if params_changed {
            if let Some(last) = self.active_effects.last_mut() {
                last.primary_color = self.edit_primary;
                last.secondary_color = self.edit_secondary;
                last.intensity = self.edit_intensity;
                last.scale = self.edit_scale;
                last.speed = self.edit_speed;
                last.duration_s = self.edit_duration;
            }
        }
        if quality_changed {
            let mul = self.quality_density_multiplier();
            for inst in &mut self.active_effects {
                let target = ((inst.base_budget as f32 * mul) as usize).clamp(80, 4500);
                inst.particles.truncate(target);
            }
            self.status_toast = format!("Qualità impostata su {:?}", self.quality);
        }
        if screenshot_req {
            let p = PathBuf::from(format!("docs/screenshots/dragonfx_demo_capture_{}.png", self.frame_counter));
            if let Some(r) = self.renderer.as_mut() {
                if let Some(parent) = p.parent() { let _ = std::fs::create_dir_all(parent); }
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
        let win = Arc::new(event_loop.create_window(attrs).expect("create dragonfx-demo window"));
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
        let renderer = VulkanRenderer::new_with_pacing(win.as_ref(), sz.width.max(1), sz.height.max(1), pacing)
            .expect("VulkanRenderer init");
        self.gpu_name = renderer.gpu_name.clone();
        self.renderer = Some(renderer);

        self.build_arena_scene();

        // Spawn flagship Hero VFX immediately so the 3D scene is alive on frame 1!
        if let Some(hero) = self.vault.get("rde.official.hero_vfx.celestial_energy_charge").cloned()
            .or_else(|| self.vault.all_records().first().cloned())
        {
            self.spawn_vault_asset(&hero, Vec3::ZERO);
        }

        // In headless `--capture-demo <dir>` mode, render frames directly inside `resumed()`
        // because Win32 suppresses WM_PAINT (`RedrawRequested`) on hidden windows!
        if let Some(dir) = self.capture_dir.clone() {
            let _ = std::fs::create_dir_all(&dir);
            let win_w = sz.width.max(1) as f32;
            let win_h = sz.height.max(1) as f32;
            let ppp = win.scale_factor() as f32;
            let dt = 1.0 / 60.0;
            if self.capture_catalog {
                let mut records: Vec<_> = self.vault.all_records().iter()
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
                        renderer.request_screenshot_png(&self.ctx, &dir.join(filename))
                            .expect("request catalog screenshot");
                        renderer.update_egui_textures(&tex_delta).expect("upload catalog UI textures");
                        renderer.render_frame(&self.ctx, &self.camera, None, Some(&niagara_mesh), &prims, ppp, dt)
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
                        let _ = r.request_screenshot_png(&self.ctx, &dir.join("dragonfx_demo_lab.png"));
                    }
                } else if f == 16 {
                    self.multi_effect_mode = true;
                    if let Some(m2) = self.vault.get("rde.official.hero_vfx.phantom_crescent_slash").cloned() {
                        self.spawn_vault_asset(&m2, Vec3::new(-2.4, 0.2, -1.2));
                    }
                    if let Some(m3) = self.vault.get("rde.official.hero_vfx.astral_energy_beam").cloned() {
                        self.spawn_vault_asset(&m3, Vec3::new(2.2, 0.3, -1.0));
                    }
                    self.trigger_target_dummy_impact();
                } else if f == 24 {
                    if let Some(r) = self.renderer.as_mut() {
                        let _ = r.request_screenshot_png(&self.ctx, &dir.join("dragonfx_demo_multi_combat.png"));
                    }
                } else if f == 27 {
                    self.multi_effect_mode = false;
                    if let Some(vortex) = self.vault.get("rde.official.hero_vfx.water_vortex_hero").cloned() {
                        self.spawn_vault_asset(&vortex, Vec3::ZERO);
                    }
                } else if f == 36 {
                    if let Some(r) = self.renderer.as_mut() {
                        let _ = r.request_screenshot_png(&self.ctx, &dir.join("dragonfx_demo_vortex.png"));
                    }
                } else if f == 39 {
                    if let Some(slash) = self.vault.get("rde.official.hero_vfx.phantom_crescent_slash").cloned() {
                        self.spawn_vault_asset(&slash, Vec3::ZERO);
                    }
                } else if f == 48 {
                    if let Some(r) = self.renderer.as_mut() {
                        let _ = r.request_screenshot_png(&self.ctx, &dir.join("dragonfx_demo_slash.png"));
                    }
                }
                if let Some(r) = self.renderer.as_mut() {
                    let _ = r.update_egui_textures(&tex_delta);
                    let _ = r.render_frame(&self.ctx, &self.camera, None, Some(&niagara_mesh), &prims, ppp, dt);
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
                let ppp = self.window.as_ref().map(|w| w.scale_factor() as f32).unwrap_or(1.0);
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
                    let ppp = self.window.as_ref().map(|w| w.scale_factor() as f32).unwrap_or(1.0);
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
            WindowEvent::KeyboardInput { event: KeyEvent { physical_key: PhysicalKey::Code(code), state, text, .. }, .. } => {
                let pressed = state == ElementState::Pressed;
                if pressed {
                    self.keys_held.insert(code);
                    if code == KeyCode::Escape { event_loop.exit(); }
                    if code == KeyCode::Space && !self.egui_ctx.wants_keyboard_input() {
                        self.trigger_target_dummy_impact();
                    }
                    if code == KeyCode::F12 {
                        let p = PathBuf::from(format!("docs/screenshots/dragonfx_demo_capture_{}.png", self.frame_counter));
                        if let Some(r) = self.renderer.as_mut() {
                            if let Some(parent) = p.parent() { let _ = std::fs::create_dir_all(parent); }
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
                        (s.width.max(1) as f32, s.height.max(1) as f32, w.scale_factor() as f32)
                    })
                    .unwrap_or((1280.0, 720.0, 1.0));
                let (prims, tex_delta) = self.build_ui(win_w, win_h, ppp);
                self.last_cpu_ms = t_cpu.elapsed().as_secs_f32() * 1000.0;

                // Optional automated multi-shot capture mode (--capture-demo <dir>)
                if let Some(dir) = self.capture_dir.clone() {
                    let _ = std::fs::create_dir_all(&dir);
                    if self.frame_counter == 12 {
                        if let Some(r) = self.renderer.as_mut() {
                            let _ = r.request_screenshot_png(&self.ctx, &dir.join("dragonfx_demo_lab.png"));
                        }
                    } else if self.frame_counter == 18 {
                        self.multi_effect_mode = true;
                        if let Some(m2) = self.vault.get("rde.official.hero_vfx.phantom_crescent_slash").cloned() {
                            self.spawn_vault_asset(&m2, Vec3::new(-2.4, 0.2, -1.2));
                        }
                        if let Some(m3) = self.vault.get("rde.official.hero_vfx.astral_energy_beam").cloned() {
                            self.spawn_vault_asset(&m3, Vec3::new(2.2, 0.3, -1.0));
                        }
                        self.trigger_target_dummy_impact();
                    } else if self.frame_counter == 26 {
                        if let Some(r) = self.renderer.as_mut() {
                            let _ = r.request_screenshot_png(&self.ctx, &dir.join("dragonfx_demo_multi_combat.png"));
                        }
                    } else if self.frame_counter >= 30 {
                        event_loop.exit();
                        return;
                    }
                }

                if let Some(r) = self.renderer.as_mut() {
                    let _ = r.update_egui_textures(&tex_delta);
                    let _ = r.render_frame(&self.ctx, &self.camera, None, Some(&niagara_mesh), &prims, ppp, dt);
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
    fn vault_effects_resolve_their_layers_and_skill_phases() {
        let vault = open_default_dragonvault(None).unwrap();
        let mut counts = [0; 4];
        let mut phases_seen = 0;
        for meta in vault.all_records() {
            let payload = DragonFxDemoApp::read_vault_payload(meta).unwrap();
            match meta.content_type.as_str() {
                "vfx" => {
                    counts[0] += 1;
                    let layers = payload["layers"].as_array().unwrap();
                    assert!(!layers.is_empty(), "{}", meta.id);
                    for layer in layers {
                        assert!(layer["shape"].is_string() && layer["renderer"].is_string());
                        if let Some(id) = layer["material_ref"].as_str() {
                            assert_eq!(vault.get(id).unwrap().content_type, "vfx_material");
                        }
                        for module in layer["modules"].as_array().unwrap() {
                            assert_eq!(vault.get(module.as_str().unwrap()).unwrap().content_type, "vfx_module");
                        }
                    }
                }
                "skill" => {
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
                "vfx_material" => counts[2] += 1,
                "vfx_module" => counts[3] += 1,
                _ => {}
            }
        }
        assert_eq!(counts, [192, 30, 40, 24]);
        assert_eq!(phases_seen, 46);
    }

    #[test]
    fn reported_hero_effects_keep_distinct_particle_silhouettes() {
        for seed in 1..=200 {
            for phase in [0.0, 0.3, 0.8] {
                let slash = ParticleProfile::for_layer("ProceduralSurface", "Arc")
                    .local_position(seed, phase).unwrap();
                let angle = slash.z.atan2(slash.x);
                let taper = ((angle / CRESCENT_ANGLE + 0.5) * std::f32::consts::PI).sin();
                let radius = Vec3::new(slash.x, 0.0, slash.z).length();
                assert!(angle.abs() <= CRESCENT_ANGLE * 0.5 + 0.0001);
                assert!(radius >= CRESCENT_INNER - 0.0001);
                assert!(radius <= CRESCENT_INNER + (CRESCENT_OUTER - CRESCENT_INNER) * taper + 0.0001);

                let beam = ParticleProfile::for_layer("Beam", "Cylinder")
                    .local_position(seed, phase).unwrap();
                assert!((-9.0..=0.0).contains(&beam.z));
                assert!(beam.truncate().length() < 0.52);

                let sphere = ParticleProfile::for_layer("ProceduralSurface", "Sphere")
                    .local_position(seed, phase).unwrap();
                assert!((1.05..1.27).contains(&sphere.length()));

                let vortex = ParticleProfile::for_layer("Ribbon", "Helix")
                    .local_position(seed, phase).unwrap();
                let height = (vortex.y + 0.5) / 3.4;
                let radius = Vec3::new(vortex.x, 0.0, vortex.z).length();
                assert!((0.0..=1.0).contains(&height));
                assert!((radius - helix_radius(height)).abs() <= 0.116);
            }
        }
    }
}

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let capture_dir = args
        .windows(2)
        .find(|w| w[0] == "--capture-demo" || w[0] == "--capture-catalog")
        .map(|w| PathBuf::from(&w[1]));

    let event_loop = EventLoop::new()?;
    event_loop.set_control_flow(ControlFlow::Poll);
    let capture_catalog = args.iter().any(|arg| arg == "--capture-catalog");
    let mut app = DragonFxDemoApp::new(capture_dir, capture_catalog);
    event_loop.run_app(&mut app)?;
    Ok(())
}
