//! Virtual Texturing Page Table, Physical Tile Cache & Feedback Residency (`engine_render::virtual_texture`) — §11, §12.

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct VtPageId {
    pub texture_id: u32,
    pub mip: u8,
    pub tile_x: u16,
    pub tile_y: u16,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct VtPhysicalSlot {
    pub atlas_x: u16,
    pub atlas_y: u16,
    pub last_used_frame: u64,
}

/// Manages 128x128 virtual texture tiles with LRU physical cache eviction under a strict VRAM budget.
#[derive(Debug, Clone)]
pub struct VirtualTextureCache {
    pub tile_size_px: u32,
    pub max_physical_tiles: usize,
    resident: HashMap<VtPageId, VtPhysicalSlot>,
    lru: VecDeque<VtPageId>,
    pub page_faults: u64,
    pub evictions: u64,
}

impl VirtualTextureCache {
    pub fn new(tile_size_px: u32, vram_budget_mb: usize) -> Self {
        let bytes_per_tile = (tile_size_px * tile_size_px * 4).max(4096) as usize;
        let max_tiles = ((vram_budget_mb * 1024 * 1024) / bytes_per_tile).max(16);
        Self {
            tile_size_px,
            max_physical_tiles: max_tiles,
            resident: HashMap::with_capacity(max_tiles),
            lru: VecDeque::with_capacity(max_tiles),
            page_faults: 0,
            evictions: 0,
        }
    }

    pub fn request_pages(&mut self, feedback: &[VtPageId], frame: u64) -> usize {
        let mut loaded = 0usize;
        for &page in feedback {
            if let Some(slot) = self.resident.get_mut(&page) {
                slot.last_used_frame = frame;
                continue;
            }
            self.page_faults += 1;
            if self.resident.len() >= self.max_physical_tiles {
                if let Some(victim) = self.lru.pop_front() {
                    self.resident.remove(&victim);
                    self.evictions += 1;
                }
            }
            let slot_idx = self.resident.len();
            self.resident.insert(
                page,
                VtPhysicalSlot {
                    atlas_x: (slot_idx % 64) as u16,
                    atlas_y: (slot_idx / 64) as u16,
                    last_used_frame: frame,
                },
            );
            self.lru.push_back(page);
            loaded += 1;
        }
        loaded
    }

    pub fn resident_tile_count(&self) -> usize {
        self.resident.len()
    }
}
