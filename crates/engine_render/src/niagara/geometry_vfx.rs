//! Ribbon, Trail, Procedural Lightning Beam & Bounded Surface Decal Engine (`engine_render::niagara::geometry_vfx`).

use crate::niagara::soa_sim::FastRng;
use engine_core::mesh::{MeshData, Vertex};
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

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
        if let Some(front) = self.nodes.front() {
            if front.position.distance(pos) < self.min_segment_dist {
                return;
            }
        }
        if self.nodes.len() >= self.max_nodes {
            self.nodes.pop_back();
        }
        self.nodes.push_front(TrailNode { position: pos, age: 0.0, width });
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

    /// Generates a continuous camera-facing triangle-strip ribbon mesh with UV & color fade.
    pub fn build_ribbon_mesh(&self, cam_pos: Vec3) -> MeshData {
        let count = self.nodes.len();
        if count < 2 {
            return MeshData::new("RibbonEmpty", Vec::new(), Vec::new());
        }
        let mut verts = Vec::with_capacity(count * 2);
        let mut indices = Vec::with_capacity((count - 1) * 6);
        for (i, node) in self.nodes.iter().enumerate() {
            let prev = if i > 0 { self.nodes[i - 1].position } else { node.position };
            let next = if i + 1 < count { self.nodes[i + 1].position } else { node.position };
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
            verts.push(Vertex { position: (node.position - side * hw).to_array(), normal: to_cam.to_array(), uv: [u, 0.0], color: col });
            verts.push(Vertex { position: (node.position + side * hw).to_array(), normal: to_cam.to_array(), uv: [u, 1.0], color: col });
            if i + 1 < count {
                let b = (i * 2) as u32;
                indices.extend_from_slice(&[b, b + 1, b + 2, b + 1, b + 3, b + 2]);
            }
        }
        MeshData::new("RibbonTrail", verts, indices)
    }
}

// ============================================================================
// 2. PROCEDURAL LIGHTNING / ELECTRICAL BEAM GENERATOR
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
    let mut segs = vec![LightningSegment { start, end, thickness: 0.08 }];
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
            next.push(LightningSegment { start: s.start, end: displaced, thickness: s.thickness });
            next.push(LightningSegment { start: displaced, end: s.end, thickness: s.thickness });
            if rng.next_f32() < branch_chance {
                let dir = (displaced - s.start).normalize_or_zero();
                let b_end = displaced + (dir + Vec3::new(rng.range(-0.6, 0.6), rng.range(-0.6, 0.6), rng.range(-0.6, 0.6))) * (s.start.distance(s.end) * 0.45);
                next.push(LightningSegment { start: displaced, end: b_end, thickness: s.thickness * 0.5 });
            }
        }
        segs = next;
        cur_jitter *= 0.55;
    }
    segs
}

// ============================================================================
// 3. BOUNDED SURFACE DECAL MANAGER (IMPACTS, SCORCH, FOOTPRINTS, TIRE TRACKS)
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
        Self { max_decals: 256, decals: VecDeque::with_capacity(256) }
    }
}

impl DecalBudgetManager {
    pub fn spawn(&mut self, decal: SurfaceDecal) {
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
}
