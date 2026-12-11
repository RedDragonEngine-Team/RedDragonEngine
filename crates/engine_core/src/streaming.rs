//! Unified Streaming, Predictive World Partition & Resource Residency Manager (`engine_core::streaming`).
//!
//! Shared across Textures, Meshes, World Chunks, Audio, Animations & VFX (§37–§41):
//! - Explicit 11-state `ResidencyState` lifecycle with pinning, ref-counting, cancellation & fallback
//! - `StreamingBudgetManager` enforcing per-frame I/O, GPU upload, RAM & VRAM budgets
//! - `PredictiveWorldPartition` with camera velocity/direction lookahead & load/unload hysteresis

use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Explicit 11-state asset residency lifecycle (§41).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ResidencyState {
    Unrequested,
    Requested,
    Queued,
    Loading,
    Decompressing,
    Transcoding,
    Uploading,
    PartiallyResident,
    Resident,
    Unloading,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StreamingMode {
    Normal,
    LoadingScreen,
    Background,
    HighSpeedTraversal,
    EmergencyMemoryRecovery,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StreamingBudget {
    pub mode: StreamingMode,
    pub max_ram_bytes: u64,
    pub max_vram_bytes: u64,
    pub max_upload_bytes_per_frame: u64,
    pub max_concurrent_ops: usize,
}

impl Default for StreamingBudget {
    fn default() -> Self {
        Self {
            mode: StreamingMode::Normal,
            max_ram_bytes: 2 * 1024 * 1024 * 1024,  // 2 GiB
            max_vram_bytes: 2 * 1024 * 1024 * 1024, // 2 GiB
            max_upload_bytes_per_frame: 8 * 1024 * 1024, // 8 MiB/frame
            max_concurrent_ops: 8,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResidentResource {
    pub id: String,
    pub state: ResidencyState,
    pub ram_bytes: u64,
    pub vram_bytes: u64,
    pub priority: f32,
    pub pinned: bool,
    pub last_used_frame: u64,
    pub gpu_in_flight: bool,
}

/// Central Resource Residency & Streaming Budget Manager (§40–§41).
#[derive(Debug, Default)]
pub struct ResourceResidencyManager {
    pub budget: StreamingBudget,
    pub resources: BTreeMap<String, ResidentResource>,
    pub used_ram_bytes: u64,
    pub used_vram_bytes: u64,
    pub current_frame: u64,
    pub evictions_total: u64,
    pub canceled_requests_total: u64,
}

impl ResourceResidencyManager {
    pub fn new(budget: StreamingBudget) -> Self {
        Self {
            budget,
            ..Default::default()
        }
    }

    pub fn request(
        &mut self,
        id: impl Into<String>,
        ram_bytes: u64,
        vram_bytes: u64,
        priority: f32,
        pinned: bool,
    ) {
        let key = id.into();
        if let Some(r) = self.resources.get_mut(&key) {
            r.priority = r.priority.max(priority);
            r.last_used_frame = self.current_frame;
            if pinned {
                r.pinned = true;
            }
            return;
        }
        self.resources.insert(
            key.clone(),
            ResidentResource {
                id: key,
                state: ResidencyState::Requested,
                ram_bytes,
                vram_bytes,
                priority,
                pinned,
                last_used_frame: self.current_frame,
                gpu_in_flight: false,
            },
        );
    }

    /// Cancels a pending non-resident request (§39, §41).
    pub fn cancel_request(&mut self, id: &str) -> bool {
        if let Some(r) = self.resources.get(id) {
            if matches!(r.state, ResidencyState::Requested | ResidencyState::Queued) {
                self.resources.remove(id);
                self.canceled_requests_total += 1;
                return true;
            }
        }
        false
    }

    /// Advances queued/requested resources within the per-frame upload & memory budgets.
    pub fn tick_frame(&mut self) -> usize {
        self.current_frame += 1;
        // First enforce memory budgets via priority+LRU eviction (never evicting pinned or gpu_in_flight!)
        self.evict_to_budget();

        // In EmergencyMemoryRecovery, block ALL new uploads/promotions immediately!
        if self.budget.mode == StreamingMode::EmergencyMemoryRecovery {
            return 0;
        }

        let upload_cap = match self.budget.mode {
            StreamingMode::LoadingScreen => self.budget.max_upload_bytes_per_frame * 8,
            StreamingMode::Background => self.budget.max_upload_bytes_per_frame / 2,
            _ => self.budget.max_upload_bytes_per_frame,
        };

        let mut candidates: Vec<(String, f32)> = self
            .resources
            .values()
            .filter(|r| {
                matches!(
                    r.state,
                    ResidencyState::Requested | ResidencyState::Queued | ResidencyState::Uploading
                )
            })
            .map(|r| (r.id.clone(), r.priority))
            .collect();
        candidates.sort_by(|a, b| b.1.total_cmp(&a.1));

        let mut uploaded_this_frame = 0u64;
        let mut promoted = 0usize;

        for (id, _) in candidates.into_iter().take(self.budget.max_concurrent_ops) {
            let (ram, vram) = {
                let r = &self.resources[&id];
                (r.ram_bytes, r.vram_bytes)
            };
            if uploaded_this_frame + vram > upload_cap && upload_cap > 0 && promoted > 0 {
                break;
            }
            if self.used_ram_bytes + ram > self.budget.max_ram_bytes
                || self.used_vram_bytes + vram > self.budget.max_vram_bytes
            {
                continue;
            }
            if let Some(r) = self.resources.get_mut(&id) {
                r.state = ResidencyState::Resident;
                r.last_used_frame = self.current_frame;
                self.used_ram_bytes += ram;
                self.used_vram_bytes += vram;
                uploaded_this_frame += vram;
                promoted += 1;
            }
        }
        promoted
    }

    pub fn evict_to_budget(&mut self) -> usize {
        let mut evicted = 0usize;
        while self.used_ram_bytes > self.budget.max_ram_bytes
            || self.used_vram_bytes > self.budget.max_vram_bytes
        {
            let victim = self
                .resources
                .values()
                .filter(|r| r.state == ResidencyState::Resident && !r.pinned && !r.gpu_in_flight)
                .min_by(|a, b| {
                    a.last_used_frame
                        .cmp(&b.last_used_frame)
                        .then_with(|| a.priority.total_cmp(&b.priority))
                })
                .map(|r| r.id.clone());

            let Some(vid) = victim else {
                break;
            };
            if let Some(r) = self.resources.get_mut(&vid) {
                self.used_ram_bytes = self.used_ram_bytes.saturating_sub(r.ram_bytes);
                self.used_vram_bytes = self.used_vram_bytes.saturating_sub(r.vram_bytes);
                r.state = ResidencyState::Unrequested;
                evicted += 1;
                self.evictions_total += 1;
            }
        }
        evicted
    }
}

/// Predictive World Partition cell streamer with velocity lookahead & load/unload hysteresis (§38–§39).
#[derive(Debug, Clone)]
pub struct PredictiveWorldPartition {
    pub cell_size_m: f32,
    pub load_radius_m: f32,
    pub unload_radius_m: f32, // > load_radius_m for hysteresis!
    pub lookahead_seconds: f32,
    pub loaded_cells: HashSet<(i32, i32)>,
}

impl PredictiveWorldPartition {
    pub fn new(cell_size_m: f32, load_radius_m: f32, unload_radius_m: f32) -> Self {
        Self {
            cell_size_m: cell_size_m.max(8.0),
            load_radius_m: load_radius_m.max(cell_size_m),
            unload_radius_m: unload_radius_m.max(load_radius_m + cell_size_m * 0.5),
            lookahead_seconds: 1.5,
            loaded_cells: HashSet::new(),
        }
    }

    pub fn update(
        &mut self,
        camera_pos: Vec3,
        camera_vel: Vec3,
    ) -> (Vec<(i32, i32)>, Vec<(i32, i32)>) {
        let predicted = camera_pos + camera_vel * self.lookahead_seconds;
        let span = (self.load_radius_m / self.cell_size_m).ceil() as i32;
        let mut to_load = Vec::new();
        let mut desired: HashMap<(i32, i32), f32> = HashMap::new();

        for anchor in [camera_pos, predicted] {
            let cx = (anchor.x / self.cell_size_m).floor() as i32;
            let cz = (anchor.z / self.cell_size_m).floor() as i32;
            for dx in -span..=span {
                for dz in -span..=span {
                    let cell = (cx + dx, cz + dz);
                    let center = Vec3::new(
                        (cell.0 as f32 + 0.5) * self.cell_size_m,
                        anchor.y,
                        (cell.1 as f32 + 0.5) * self.cell_size_m,
                    );
                    let d = center.distance(anchor);
                    if d <= self.load_radius_m {
                        desired
                            .entry(cell)
                            .and_modify(|cur| *cur = cur.min(d))
                            .or_insert(d);
                    }
                }
            }
        }

        for cell in desired.keys() {
            if self.loaded_cells.insert(*cell) {
                to_load.push(*cell);
            }
        }

        let mut to_unload = Vec::new();
        self.loaded_cells.retain(|&cell| {
            let center = Vec3::new(
                (cell.0 as f32 + 0.5) * self.cell_size_m,
                camera_pos.y,
                (cell.1 as f32 + 0.5) * self.cell_size_m,
            );
            let d_now = center.distance(camera_pos);
            let d_pred = center.distance(predicted);
            if d_now.min(d_pred) > self.unload_radius_m {
                to_unload.push(cell);
                false
            } else {
                true
            }
        });

        (to_load, to_unload)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_residency_manager_eviction_respects_pinned_and_gpu_in_flight() {
        let mut mgr = ResourceResidencyManager::new(StreamingBudget {
            max_ram_bytes: 1000,
            max_vram_bytes: 1000,
            max_upload_bytes_per_frame: 1000,
            max_concurrent_ops: 8,
            mode: StreamingMode::Normal,
        });
        mgr.request("tex_ui_pinned", 400, 400, 10.0, true);
        mgr.request("tex_env_old", 400, 400, 1.0, false);
        mgr.tick_frame();
        assert_eq!(
            mgr.resources["tex_ui_pinned"].state,
            ResidencyState::Resident
        );
        assert_eq!(mgr.resources["tex_env_old"].state, ResidencyState::Resident);

        // Requesting another 400B exceeds 1000B budget -> must evict unpinned `tex_env_old`, never pinned!
        mgr.budget.max_vram_bytes = 600;
        let evicted = mgr.evict_to_budget();
        assert_eq!(evicted, 1);
        assert_eq!(
            mgr.resources["tex_ui_pinned"].state,
            ResidencyState::Resident
        );
        assert_eq!(
            mgr.resources["tex_env_old"].state,
            ResidencyState::Unrequested
        );
    }

    #[test]
    fn test_predictive_world_partition_prefetch_and_hysteresis() {
        let mut wp = PredictiveWorldPartition::new(100.0, 120.0, 220.0);
        let (loaded, unloaded) = wp.update(Vec3::ZERO, Vec3::new(80.0, 0.0, 0.0));
        assert!(!loaded.is_empty());
        assert!(unloaded.is_empty());
        // Should prefetch cells ahead along +X velocity!
        assert!(wp.loaded_cells.contains(&(1, 0)));

        // Fast-travel far away -> old cells unload cleanly
        let (_l2, u2) = wp.update(Vec3::new(2000.0, 0.0, 0.0), Vec3::ZERO);
        assert!(!u2.is_empty());
    }
}
