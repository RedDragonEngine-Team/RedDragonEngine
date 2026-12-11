//! General-Purpose Spatial World Partition Streamer & Floating Origin (LWC) (`engine_world::streaming`).
//!
//! Supports open worlds, urban environments, terrains, interiors, and multi-camera streaming:
//! - Multi-scale spatial grid layers (`Macro` 256m, `Medium` 64m, `Detail` 32m)
//! - Explicit per-cell lifecycle: `Unloaded -> QueuedIO -> PhysicsReady -> GpuUploading -> Resident -> Evicting`
//! - Predictive directional priority (viewer velocity + lookahead), teleport cancellation & per-frame upload budgets
//! - Collision safety barrier (`is_physics_ready_at`) preventing players from entering regions before colliders are ready
//! - Large World Coordinates (`DVec3`) + `FloatingOrigin` camera-relative `Vec3` conversion for >50 km worlds

use glam::{DVec3, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum StreamingLayer {
    /// Coarse 256 m cells (Terrain tiles, HLODs, macro landmarks).
    Macro,
    /// Medium 64 m cells (Buildings, essential static colliders, roads).
    Medium,
    /// Fine 32 m cells (Props, vegetation, high-res decorative details).
    Detail,
}

impl StreamingLayer {
    pub const fn cell_size_m(self) -> f64 {
        match self {
            Self::Macro => 256.0,
            Self::Medium => 64.0,
            Self::Detail => 32.0,
        }
    }

    pub const fn default_radius_cells(self) -> i32 {
        match self {
            Self::Macro => 3,
            Self::Medium => 3,
            Self::Detail => 2,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CellKey {
    pub layer: StreamingLayer,
    pub x: i32,
    pub z: i32,
}

impl CellKey {
    pub fn from_world(layer: StreamingLayer, pos: DVec3) -> Self {
        let s = layer.cell_size_m();
        Self {
            layer,
            x: (pos.x / s).floor() as i32,
            z: (pos.z / s).floor() as i32,
        }
    }

    pub fn center_world(self) -> DVec3 {
        let s = self.layer.cell_size_m();
        DVec3::new((self.x as f64 + 0.5) * s, 0.0, (self.z as f64 + 0.5) * s)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CellLoadState {
    Unloaded,
    QueuedIO,
    PhysicsReady,
    GpuUploading,
    Resident,
    Evicting,
}

/// Active viewer or streaming anchor (supports player + secondary cameras / portals simultaneously).
#[derive(Debug, Clone, Copy)]
pub struct StreamingSource {
    pub position: DVec3,
    pub velocity: Vec3,
    pub forward: Vec3,
    pub lookahead_seconds: f32,
}

/// Frame-budgeted streaming commands returned by `WorldPartitionStreamer::tick`.
#[derive(Debug, Default)]
pub struct StreamingTickCommands {
    /// Cells prioritized by distance + movement direction to dispatch to async I/O workers.
    pub dispatch_io: Vec<CellKey>,
    /// Cells whose physics/colliders are ready and can proceed to GPU upload within frame budget.
    pub upload_gpu: Vec<CellKey>,
    /// Obsolete in-flight requests to cancel immediately (e.g. after teleport or fast turn).
    pub cancel_io: Vec<CellKey>,
    /// Resident cells outside active radius ready for safe deferred eviction.
    pub evict: Vec<CellKey>,
}

/// Large World Coordinates (LWC) Floating Origin manager: keeps GPU `f32` coordinates near `(0, 0, 0)`
/// while world simulation maintains `f64` precision across >50 km maps.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct FloatingOrigin {
    pub origin_world: DVec3,
    pub recenter_threshold_m: f64,
}

impl Default for FloatingOrigin {
    fn default() -> Self {
        Self {
            origin_world: DVec3::ZERO,
            recenter_threshold_m: 1024.0,
        }
    }
}

impl FloatingOrigin {
    /// Converts a high-precision `f64` world position into camera/origin-relative `f32` render coordinates.
    #[inline]
    pub fn to_local_f32(&self, world_pos: DVec3) -> Vec3 {
        let rel = world_pos - self.origin_world;
        Vec3::new(rel.x as f32, rel.y as f32, rel.z as f32)
    }

    /// Re-centers the floating origin when `viewer_world` exceeds `recenter_threshold_m`, returning `true` if shifted.
    pub fn recenter_if_needed(&mut self, viewer_world: DVec3) -> bool {
        let delta = viewer_world - self.origin_world;
        if delta.x.abs() > self.recenter_threshold_m || delta.z.abs() > self.recenter_threshold_m {
            // Snap to 64m grid multiples to preserve world-aligned tiling/shadows without jitter
            self.origin_world = DVec3::new(
                (viewer_world.x / 64.0).floor() * 64.0,
                0.0,
                (viewer_world.z / 64.0).floor() * 64.0,
            );
            true
        } else {
            false
        }
    }
}

/// Multi-layer World Partition Streamer with predictive priority, collision barrier & per-frame budgets.
pub struct WorldPartitionStreamer {
    pub states: HashMap<CellKey, CellLoadState>,
    pub max_io_dispatches_per_frame: usize,
    pub max_gpu_uploads_per_frame: usize,
    pub floating_origin: FloatingOrigin,
    desired_scratch: HashSet<CellKey>,
    priority_scratch: Vec<(f64, CellKey)>,
}

impl Default for WorldPartitionStreamer {
    fn default() -> Self {
        Self {
            states: HashMap::new(),
            max_io_dispatches_per_frame: 4,
            max_gpu_uploads_per_frame: 2,
            floating_origin: FloatingOrigin::default(),
            desired_scratch: HashSet::new(),
            priority_scratch: Vec::new(),
        }
    }
}

impl WorldPartitionStreamer {
    /// Steps streaming across all active `sources` with zero per-frame HashSet reallocations.
    pub fn tick(&mut self, sources: &[StreamingSource]) -> StreamingTickCommands {
        let mut cmds = StreamingTickCommands::default();
        self.desired_scratch.clear();
        self.priority_scratch.clear();

        if let Some(primary) = sources.first() {
            self.floating_origin.recenter_if_needed(primary.position);
        }

        const LAYERS: [StreamingLayer; 3] = [
            StreamingLayer::Macro,
            StreamingLayer::Medium,
            StreamingLayer::Detail,
        ];

        for src in sources {
            let predicted = src.position
                + DVec3::new(src.velocity.x as f64, 0.0, src.velocity.z as f64)
                    * src.lookahead_seconds as f64;
            let fwd_xz =
                DVec3::new(src.forward.x as f64, 0.0, src.forward.z as f64).normalize_or_zero();

            for layer in LAYERS {
                let c = CellKey::from_world(layer, predicted);
                let r = layer.default_radius_cells();
                for dz in -r..=r {
                    for dx in -r..=r {
                        let key = CellKey {
                            layer,
                            x: c.x + dx,
                            z: c.z + dz,
                        };
                        if self.desired_scratch.insert(key) {
                            let state = self
                                .states
                                .get(&key)
                                .copied()
                                .unwrap_or(CellLoadState::Unloaded);
                            if state == CellLoadState::Unloaded {
                                let to_cell = key.center_world() - src.position;
                                let dist = to_cell.length();
                                // Prioritize cells in front of camera/movement direction and essential Medium/Macro layers
                                let dir_dot = if dist > 1.0 {
                                    to_cell.dot(fwd_xz) / dist
                                } else {
                                    1.0
                                };
                                let layer_bias = match layer {
                                    StreamingLayer::Medium => 0.0,
                                    StreamingLayer::Macro => 25.0,
                                    StreamingLayer::Detail => 80.0,
                                };
                                let score = dist * (1.25 - 0.35 * dir_dot) + layer_bias;
                                self.priority_scratch.push((score, key));
                            }
                        }
                    }
                }
            }
        }

        // Dispatch highest-priority I/O requests within per-frame budget
        self.priority_scratch
            .sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        for &(_, key) in self
            .priority_scratch
            .iter()
            .take(self.max_io_dispatches_per_frame)
        {
            self.states.insert(key, CellLoadState::QueuedIO);
            cmds.dispatch_io.push(key);
        }

        // Advance PhysicsReady -> GpuUploading within per-frame GPU upload budget & collect cancellations/evictions
        let mut gpu_budget = self.max_gpu_uploads_per_frame;
        for (&key, state) in self.states.iter_mut() {
            if !self.desired_scratch.contains(&key) {
                match *state {
                    CellLoadState::QueuedIO => {
                        *state = CellLoadState::Unloaded;
                        cmds.cancel_io.push(key);
                    }
                    CellLoadState::PhysicsReady
                    | CellLoadState::GpuUploading
                    | CellLoadState::Resident => {
                        *state = CellLoadState::Evicting;
                        cmds.evict.push(key);
                    }
                    CellLoadState::Unloaded | CellLoadState::Evicting => {}
                }
            } else if *state == CellLoadState::PhysicsReady && gpu_budget > 0 {
                *state = CellLoadState::GpuUploading;
                cmds.upload_gpu.push(key);
                gpu_budget -= 1;
            }
        }
        self.states
            .retain(|_, s| *s != CellLoadState::Unloaded && *s != CellLoadState::Evicting);
        cmds
    }

    pub fn mark_physics_ready(&mut self, key: CellKey) {
        if self.states.get(&key) == Some(&CellLoadState::QueuedIO) {
            self.states.insert(key, CellLoadState::PhysicsReady);
        }
    }

    pub fn mark_gpu_resident(&mut self, key: CellKey) {
        if matches!(
            self.states.get(&key),
            Some(CellLoadState::GpuUploading | CellLoadState::PhysicsReady)
        ) {
            self.states.insert(key, CellLoadState::Resident);
        }
    }

    /// Collision safety barrier: returns `true` only when essential Medium-layer colliders are loaded at `world_pos`.
    pub fn is_physics_ready_at(&self, world_pos: DVec3) -> bool {
        let key = CellKey::from_world(StreamingLayer::Medium, world_pos);
        matches!(
            self.states.get(&key),
            Some(
                CellLoadState::PhysicsReady | CellLoadState::GpuUploading | CellLoadState::Resident
            )
        )
    }

    /// Handles instant player teleports by re-centering Floating Origin and flushing stale queued I/O.
    pub fn on_teleport(&mut self, destination: DVec3) -> StreamingTickCommands {
        self.floating_origin.recenter_if_needed(destination);
        self.tick(&[StreamingSource {
            position: destination,
            velocity: Vec3::ZERO,
            forward: -Vec3::Z,
            lookahead_seconds: 0.0,
        }])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_world_partition_priority_collision_barrier_teleport_and_lwc() {
        let mut streamer = WorldPartitionStreamer::default();
        let start = DVec3::new(0.0, 0.0, 0.0);
        assert!(!streamer.is_physics_ready_at(start));

        let cmds = streamer.tick(&[StreamingSource {
            position: start,
            velocity: Vec3::new(0.0, 0.0, -10.0),
            forward: -Vec3::Z,
            lookahead_seconds: 1.0,
        }]);
        assert!(!cmds.dispatch_io.is_empty());
        assert!(cmds.dispatch_io.len() <= streamer.max_io_dispatches_per_frame);

        let home_cell = CellKey::from_world(StreamingLayer::Medium, start);
        streamer.states.insert(home_cell, CellLoadState::QueuedIO);
        streamer.mark_physics_ready(home_cell);
        assert!(
            streamer.is_physics_ready_at(start),
            "Collision barrier should open once PhysicsReady"
        );

        // Teleport 50 km away: FloatingOrigin shifts cleanly and cancels old in-flight cells
        let far_dest = DVec3::new(50_000.5, 1.8, -32_000.25);
        let tp_cmds = streamer.on_teleport(far_dest);
        assert!(!tp_cmds.evict.is_empty() || !tp_cmds.cancel_io.is_empty());
        let local = streamer.floating_origin.to_local_f32(far_dest);
        assert!(
            local.x.abs() < 64.0 && local.z.abs() < 64.0,
            "Camera-relative LWC must stay near origin: {:?}",
            local
        );
    }
}
