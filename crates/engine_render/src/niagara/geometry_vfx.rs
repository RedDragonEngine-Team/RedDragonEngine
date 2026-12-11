//! Ribbon, Trail, Procedural Lightning/Energy Beam, SDF Shockwave/Magic-Circle,
//! Procedural 3D Mesh Particle & Bounded Surface Decal Engine (`engine_render::niagara::geometry_vfx`).

use crate::niagara::soa_sim::FastRng;
use engine_core::mesh::{MeshData, Vertex};
use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

/// GPU VFX procedural shader modes encoded in `Vertex::normal[0]` for Niagara draw batches:
/// - `0.0`: Soft Volumetric Glow / Smoke / Fog Wisp
/// - `1.0`: Realistic Curl-Turbulent Blackbody Fire Tongue (§7)
/// - `2.0`: Anime Cel/Fresnel Slash & Ribbon Trail (§8)
/// - `3.0`: High-Voltage Electric Arc & Mega Energy Beam (§8)
/// - `4.0`: Analytical SDF Shockwave Ring & Rotating Magic Circle (§8)
/// - `5.0`: Crisp Directional Spark / Ember / Rain Streak
/// - `6.0`: Surface Impact / Scorch / Crack Decal
/// - `7.0`: Anime Speed-Line Wedge & Thermal Distortion Shimmer
pub mod vfx_shader_mode {
    pub const SOFT_VOLUMETRIC: f32 = 0.0;
    pub const REALISTIC_FIRE: f32 = 1.0;
    pub const ANIME_RIBBON_SLASH: f32 = 2.0;
    pub const ELECTRIC_BEAM: f32 = 3.0;
    pub const SDF_RING_MAGIC_CIRCLE: f32 = 4.0;
    pub const SPARK_STREAK: f32 = 5.0;
    pub const SURFACE_DECAL: f32 = 6.0;
    pub const SPEEDLINE_DISTORTION: f32 = 7.0;
}

// ============================================================================
// 1. RIBBON & TRAIL ENGINE (WEAPON SLASHES, VEHICLE TRAILS, MAGIC ARCS)
// ============================================================================

#[derive(Debug, Clone, Copy)]
pub struct TrailNode {
    pub position: Vec3,
    pub age: f32,
    pub width: f32,
}

#[derive(Debug, Clone)]
pub struct RibbonTrail {
    pub max_nodes: usize,
    pub lifetime_s: f32,
    pub min_segment_dist: f32,
    pub start_color: [f32; 4],
    pub end_color: [f32; 4],
    pub nodes: VecDeque<TrailNode>,
}

impl RibbonTrail {
    pub fn new(max_nodes: usize, lifetime_s: f32, min_segment_dist: f32) -> Self {
        Self {
            max_nodes: max_nodes.max(2),
            lifetime_s: lifetime_s.max(0.05),
            min_segment_dist: min_segment_dist.max(0.01),
            start_color: [0.35, 0.85, 1.0, 1.0],
            end_color: [0.1, 0.2, 0.9, 0.0],
            nodes: VecDeque::with_capacity(max_nodes),
        }
    }

    pub fn push_sample(&mut self, pos: Vec3, width: f32) {
        if !pos.is_finite() {
            return;
        }
        if let Some(front) = self.nodes.front() {
            if front.position.distance(pos) < self.min_segment_dist {
                return;
            }
        }
        if self.nodes.len() >= self.max_nodes {
            self.nodes.pop_back();
        }
        self.nodes.push_front(TrailNode {
            position: pos,
            age: 0.0,
            width,
        });
    }

    pub fn update(&mut self, dt: f32) {
        for n in &mut self.nodes {
            n.age += dt;
        }
        while let Some(back) = self.nodes.back() {
            if back.age >= self.lifetime_s {
                self.nodes.pop_back();
            } else {
                break;
            }
        }
    }

    /// Appends a continuous camera-facing triangle-strip ribbon into existing vertex/index buffers.
    pub fn append_ribbon_geometry(
        &self,
        cam_pos: Vec3,
        verts: &mut Vec<Vertex>,
        indices: &mut Vec<u32>,
    ) {
        let count = self.nodes.len();
        if count < 2 {
            return;
        }
        let base_v = verts.len() as u32;
        for (i, node) in self.nodes.iter().enumerate() {
            let prev = if i > 0 {
                self.nodes[i - 1].position
            } else {
                node.position
            };
            let next = if i + 1 < count {
                self.nodes[i + 1].position
            } else {
                node.position
            };
            let tangent = (next - prev).normalize_or_zero();
            let to_cam = (cam_pos - node.position).normalize_or_zero();
            let side = tangent.cross(to_cam).normalize_or_zero();
            let u = i as f32 / (count - 1) as f32;
            let fade = (1.0 - node.age / self.lifetime_s).clamp(0.0, 1.0);
            let hw = node.width * 0.5 * fade;
            let col = [
                self.start_color[0] + (self.end_color[0] - self.start_color[0]) * u,
                self.start_color[1] + (self.end_color[1] - self.start_color[1]) * u,
                self.start_color[2] + (self.end_color[2] - self.start_color[2]) * u,
                (self.start_color[3] + (self.end_color[3] - self.start_color[3]) * u) * fade,
            ];
            let nrm = [vfx_shader_mode::ANIME_RIBBON_SLASH, 1.0, u];
            verts.push(Vertex {
                position: (node.position - side * hw).to_array(),
                normal: nrm,
                uv: [u, 0.0],
                color: col,
            });
            verts.push(Vertex {
                position: (node.position + side * hw).to_array(),
                normal: nrm,
                uv: [u, 1.0],
                color: col,
            });
            if i + 1 < count {
                let b = base_v + (i * 2) as u32;
                indices.extend_from_slice(&[b, b + 1, b + 2, b + 1, b + 3, b + 2]);
            }
        }
    }

    /// Generates a continuous camera-facing triangle-strip ribbon mesh with UV & color fade.
    pub fn build_ribbon_mesh(&self, cam_pos: Vec3) -> MeshData {
        let count = self.nodes.len();
        if count < 2 {
            return MeshData::new("RibbonEmpty", Vec::new(), Vec::new());
        }
        let mut verts = Vec::with_capacity(count * 2);
        let mut indices = Vec::with_capacity((count - 1) * 6);
        self.append_ribbon_geometry(cam_pos, &mut verts, &mut indices);
        MeshData::new("RibbonTrail", verts, indices)
    }
}

// ============================================================================
// 2. PROCEDURAL LIGHTNING / ELECTRICAL & MEGA ENERGY BEAM GENERATOR (§6, §8, §15)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LightningSegment {
    pub start: Vec3,
    pub end: Vec3,
    pub thickness: f32,
}

/// Generates deterministic branched lightning/electrical arcs via recursive midpoint displacement.
pub fn generate_lightning_bolt(
    start: Vec3,
    end: Vec3,
    subdivisions: u32,
    jitter: f32,
    branch_chance: f32,
    seed: u32,
) -> Vec<LightningSegment> {
    let mut rng = FastRng::new(seed);
    let mut segs = vec![LightningSegment {
        start,
        end,
        thickness: 0.09,
    }];
    let mut cur_jitter = jitter;

    for _ in 0..subdivisions.clamp(1, 7) {
        let mut next = Vec::with_capacity(segs.len() * 2);
        for s in segs {
            let mid = (s.start + s.end) * 0.5;
            let offset = Vec3::new(
                rng.range(-cur_jitter, cur_jitter),
                rng.range(-cur_jitter, cur_jitter),
                rng.range(-cur_jitter, cur_jitter),
            );
            let displaced = mid + offset;
            next.push(LightningSegment {
                start: s.start,
                end: displaced,
                thickness: s.thickness,
            });
            next.push(LightningSegment {
                start: displaced,
                end: s.end,
                thickness: s.thickness,
            });
            if rng.next_f32() < branch_chance {
                let dir = (displaced - s.start).normalize_or_zero();
                let b_end = displaced
                    + (dir
                        + Vec3::new(
                            rng.range(-0.6, 0.6),
                            rng.range(-0.6, 0.6),
                            rng.range(-0.6, 0.6),
                        ))
                        * (s.start.distance(s.end) * 0.45);
                next.push(LightningSegment {
                    start: displaced,
                    end: b_end,
                    thickness: s.thickness * 0.5,
                });
            }
        }
        segs = next;
        cur_jitter *= 0.55;
    }
    segs
}

/// Appends camera-oriented glowing beam / lightning quads (`ELECTRIC_BEAM` shader mode!) into vertex/index buffers.
pub fn append_beam_segments(
    segments: &[LightningSegment],
    cam_pos: Vec3,
    color: [f32; 4],
    verts: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    for seg in segments {
        let axis = seg.end - seg.start;
        let len = axis.length();
        if len < 1e-4 {
            continue;
        }
        let dir = axis / len;
        let mid = (seg.start + seg.end) * 0.5;
        let to_cam = (cam_pos - mid).normalize_or_zero();
        let mut side = dir.cross(to_cam).normalize_or_zero();
        if side.length_squared() < 0.01 {
            side = dir.cross(Vec3::Y).normalize_or_zero();
        }
        let hw = seg.thickness.max(0.01);
        let base = verts.len() as u32;
        let nrm = [vfx_shader_mode::ELECTRIC_BEAM, 1.0, 0.0];
        for (pos, uv) in [
            (seg.start - side * hw, [0.0, 0.0]),
            (seg.end - side * hw, [1.0, 0.0]),
            (seg.end + side * hw, [1.0, 1.0]),
            (seg.start + side * hw, [0.0, 1.0]),
        ] {
            verts.push(Vertex {
                position: pos.to_array(),
                normal: nrm,
                uv,
                color,
            });
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
}

// ============================================================================
// 3. ANALYTICAL SDF SHOCKWAVE RINGS, MAGIC CIRCLES & MESH PARTICLES (§3, §8)
// ============================================================================

/// Appends an oriented 3D Shockwave Ring or Rotating Anime Magic Circle (`SDF_RING_MAGIC_CIRCLE` shader mode!).
/// `rune_variant`: `0.0` = clean shockwave ring, `1.0` = arcane/energy 6-spoke magic circle with concentric runes!
pub fn append_sdf_ring_or_magic_circle(
    center: Vec3,
    normal: Vec3,
    radius: f32,
    rotation_rad: f32,
    rune_variant: f32,
    color: [f32; 4],
    verts: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    let n = normal.normalize_or_zero();
    let n = if n.length_squared() > 0.5 { n } else { Vec3::Y };
    let ref_up = if n.y.abs() < 0.92 { Vec3::Y } else { Vec3::X };
    let t0 = n.cross(ref_up).normalize_or_zero();
    let b0 = n.cross(t0).normalize_or_zero();
    let rot_q = Quat::from_axis_angle(n, rotation_rad);
    let t = (rot_q * t0) * radius;
    let b = (rot_q * b0) * radius;
    let lifted = center + n * 0.03;

    let base = verts.len() as u32;
    let nrm = [
        vfx_shader_mode::SDF_RING_MAGIC_CIRCLE,
        rune_variant,
        rotation_rad,
    ];
    for (pos, uv) in [
        (lifted - t - b, [0.0, 0.0]),
        (lifted + t - b, [1.0, 0.0]),
        (lifted + t + b, [1.0, 1.0]),
        (lifted - t + b, [0.0, 1.0]),
    ] {
        verts.push(Vertex {
            position: pos.to_array(),
            normal: nrm,
            uv,
            color,
        });
    }
    indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
}

/// Appends a compact 3D octahedral Mesh Particle (crystal shard, rock debris chunk, energy orb, hail)
/// at `center` rotated by `rot_rad` with `size` (`§3` Mesh Particles).
pub fn append_octahedron_mesh_particle(
    center: Vec3,
    size: f32,
    rot_rad: f32,
    elongation_y: f32,
    color: [f32; 4],
    verts: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    let q = Quat::from_euler(glam::EulerRot::YXZ, rot_rad, rot_rad * 0.7, rot_rad * 0.35);
    let r = size.max(0.005);
    let hy = r * elongation_y.max(0.4);
    let pts = [
        center + q * Vec3::new(0.0, hy, 0.0),  // 0 top
        center + q * Vec3::new(0.0, -hy, 0.0), // 1 bottom
        center + q * Vec3::new(r, 0.0, 0.0),   // 2 +X
        center + q * Vec3::new(-r, 0.0, 0.0),  // 3 -X
        center + q * Vec3::new(0.0, 0.0, r),   // 4 +Z
        center + q * Vec3::new(0.0, 0.0, -r),  // 5 -Z
    ];
    let uvs = [
        [0.5, 0.5],
        [0.5, 0.5],
        [0.85, 0.5],
        [0.15, 0.5],
        [0.5, 0.85],
        [0.5, 0.15],
    ];
    let base = verts.len() as u32;
    let nrm = [vfx_shader_mode::SOFT_VOLUMETRIC, 1.2, 0.0];
    for i in 0..6 {
        verts.push(Vertex {
            position: pts[i].to_array(),
            normal: nrm,
            uv: uvs[i],
            color,
        });
    }
    let tris: [u32; 24] = [
        0, 4, 2, 0, 2, 5, 0, 5, 3, 0, 3, 4, 1, 2, 4, 1, 5, 2, 1, 3, 5, 1, 4, 3,
    ];
    for idx in tris {
        indices.push(base + idx);
    }
}

// ============================================================================
// 4. BOUNDED SURFACE DECAL MANAGER (IMPACTS, SCORCH, CRACKS, SPLASHES) (§3, §12, §15)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SurfaceDecal {
    pub position: Vec3,
    pub normal: Vec3,
    pub size: f32,
    pub material_tag: String,
    pub remaining_life_s: f32,
    pub fade_duration_s: f32,
}

#[derive(Debug, Clone)]
pub struct DecalBudgetManager {
    pub max_decals: usize,
    pub decals: VecDeque<SurfaceDecal>,
}

impl Default for DecalBudgetManager {
    fn default() -> Self {
        Self {
            max_decals: 256,
            decals: VecDeque::with_capacity(256),
        }
    }
}

impl DecalBudgetManager {
    pub fn spawn(&mut self, decal: SurfaceDecal) {
        if !decal.position.is_finite() {
            return;
        }
        if self.decals.len() >= self.max_decals.max(1) {
            self.decals.pop_front();
        }
        self.decals.push_back(decal);
    }

    pub fn tick(&mut self, dt: f32) {
        for d in &mut self.decals {
            d.remaining_life_s -= dt;
        }
        self.decals.retain(|d| d.remaining_life_s > 0.0);
    }

    /// Appends surface-aligned 3D decal quads (`SURFACE_DECAL` SDF crack/scorch/splash shader) into alpha VFX batch.
    pub fn append_decal_quads(&self, verts: &mut Vec<Vertex>, indices: &mut Vec<u32>) {
        for d in &self.decals {
            let n = d.normal.normalize_or_zero();
            let n = if n.length_squared() > 0.5 { n } else { Vec3::Y };
            let ref_up = if n.y.abs() < 0.92 { Vec3::Y } else { Vec3::X };
            let t = n.cross(ref_up).normalize_or_zero() * (d.size * 0.5);
            let b = n.cross(t).normalize_or_zero() * (d.size * 0.5);
            let lifted = d.position + n * 0.018;
            let fade = (d.remaining_life_s / d.fade_duration_s.max(0.05)).clamp(0.0, 1.0);
            let (col, kind_flag) = match d.material_tag.as_str() {
                "Crack" | "ConcreteCrack" => ([0.14, 0.13, 0.12, 0.82 * fade], 1.0),
                "WaterSplash" | "Wet" => ([0.25, 0.58, 0.86, 0.55 * fade], 2.0),
                "Blood" => ([0.42, 0.03, 0.04, 0.85 * fade], 0.0),
                "EnergyScorch" => ([0.18, 0.52, 0.96, 0.78 * fade], 1.0),
                _ => ([0.08, 0.07, 0.07, 0.80 * fade], 0.0), // Scorch
            };
            let base = verts.len() as u32;
            let nrm = [vfx_shader_mode::SURFACE_DECAL, kind_flag, 0.0];
            for (pos, uv) in [
                (lifted - t - b, [0.0, 0.0]),
                (lifted + t - b, [1.0, 0.0]),
                (lifted + t + b, [1.0, 1.0]),
                (lifted - t + b, [0.0, 1.0]),
            ] {
                verts.push(Vertex {
                    position: pos.to_array(),
                    normal: nrm,
                    uv,
                    color: col,
                });
            }
            indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    }
}
