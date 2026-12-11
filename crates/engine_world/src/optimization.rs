//! Spatial Culling & Lightweight Chunk Tracker (`engine_world::optimization`).
//! Note: QEM Auto-LOD lives in `engine_assets::mesh_opt` and multi-layer Async World Partition
//! lives in `engine_world::streaming` (legacy vertex-clustering LOD removed to eliminate duplication).

use engine_core::mesh::Aabb;
use glam::{Mat4, Vec3, Vec4};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// Delta of `(newly_loaded, unloaded)` 2D chunk coordinates returned by `ChunkStreamer::update`.
pub type ChunkDelta = (Vec<(i32, i32)>, Vec<(i32, i32)>);

/// Lightweight 2D Spatial Chunk Tracker with reused scratch set (zero per-frame HashSet reallocations).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChunkStreamer {
    pub chunk_size: f32,
    pub view_radius_chunks: i32,
    pub loaded_chunks: HashSet<(i32, i32)>,
    #[serde(skip)]
    desired_scratch: HashSet<(i32, i32)>,
}

impl ChunkStreamer {
    pub fn new(chunk_size: f32, view_radius_chunks: i32) -> Self {
        Self {
            chunk_size: chunk_size.max(8.0),
            view_radius_chunks: view_radius_chunks.max(1),
            loaded_chunks: HashSet::new(),
            desired_scratch: HashSet::new(),
        }
    }

    /// Returns `(newly_loaded, unloaded)` chunk coordinates around `viewer_pos`.
    pub fn update(&mut self, viewer_pos: Vec3) -> ChunkDelta {
        let cx = (viewer_pos.x / self.chunk_size).floor() as i32;
        let cz = (viewer_pos.z / self.chunk_size).floor() as i32;
        self.desired_scratch.clear();
        for dz in -self.view_radius_chunks..=self.view_radius_chunks {
            for dx in -self.view_radius_chunks..=self.view_radius_chunks {
                self.desired_scratch.insert((cx + dx, cz + dz));
            }
        }
        let to_load: Vec<_> = self
            .desired_scratch
            .difference(&self.loaded_chunks)
            .copied()
            .collect();
        let to_unload: Vec<_> = self
            .loaded_chunks
            .difference(&self.desired_scratch)
            .copied()
            .collect();
        if !to_load.is_empty() || !to_unload.is_empty() {
            std::mem::swap(&mut self.loaded_chunks, &mut self.desired_scratch);
        }
        (to_load, to_unload)
    }
}

/// Fast CPU Frustum Culling using View-Projection matrix and world-space AABBs (parallelized with Rayon).
pub fn frustum_cull_aabbs(view_proj: Mat4, bounds: &[Aabb]) -> Vec<bool> {
    let r0 = view_proj.row(0);
    let r1 = view_proj.row(1);
    let r2 = view_proj.row(2);
    let r3 = view_proj.row(3);
    let planes = [r3 + r0, r3 - r0, r3 + r1, r3 - r1, r2, r3 - r2];

    bounds
        .par_iter()
        .map(|aabb| {
            let center = aabb.center();
            let ext = aabb.extents();
            for p in &planes {
                let n = Vec3::new(p.x, p.y, p.z);
                let r = ext.dot(n.abs());
                let d = p.dot(Vec4::new(center.x, center.y, center.z, 1.0));
                if d + r < 0.0 {
                    return false;
                }
            }
            true
        })
        .collect()
}
