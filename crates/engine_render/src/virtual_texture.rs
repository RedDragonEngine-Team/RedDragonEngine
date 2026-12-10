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

    /// Mandato 30 §8: Computes BCn-compressed VRAM footprint & residency occupancy diagnostics.
    pub fn residency_diagnostics(&self) -> VtResidencyDiagnostics {
        let resident_tiles = self.resident.len();
        let capacity_tiles = self.max_physical_tiles.max(1);
        // BC7 = 1 byte per texel (4:1 compression vs RGBA8)
        let bc7_bytes_per_tile = (self.tile_size_px * self.tile_size_px) as usize;
        VtResidencyDiagnostics {
            resident_tiles,
            capacity_tiles,
            occupancy_ratio: resident_tiles as f32 / capacity_tiles as f32,
            bcn_compressed_vram_kb: (resident_tiles * bc7_bytes_per_tile) / 1024,
            page_faults: self.page_faults,
            evictions: self.evictions,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct VtResidencyDiagnostics {
    pub resident_tiles: usize,
    pub capacity_tiles: usize,
    pub occupancy_ratio: f32,
    pub bcn_compressed_vram_kb: usize,
    pub page_faults: u64,
    pub evictions: u64,
}

/// Mandato 30 §8: WGSL Compute Shader for Virtual Texture indirection page-table translation,
/// coarser-mip fallback on unmapped tiles, and GPU feedback request emission (validated via naga).
pub const VT_PAGE_TRANSLATE_WGSL: &str = r#"
struct VtSampleRequest {
    virtual_uv_mip_grid: vec4<f32>, // xy = virtual_uv, z = requested_mip, w = grid_tiles_dim
    indirection_entry: vec4<u32>,   // x = resident (1/0), y = atlas_x, z = atlas_y, w = fallback_mip
    out_phys_uv_fb: vec4<f32>,      // xy = physical_atlas_uv, z = active_mip, w = feedback_fault (1/0)
};

@group(0) @binding(0) var<storage, read_write> reqs: array<VtSampleRequest>;

@compute @workgroup_size(64)
fn vt_page_translate_main(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= arrayLength(&reqs)) { return; }
    let r = reqs[id.x];
    let grid = max(r.virtual_uv_mip_grid.w, 1.0);
    let in_tile_uv = fract(clamp(r.virtual_uv_mip_grid.xy, vec2<f32>(0.0), vec2<f32>(0.99999)) * grid);
    if (r.indirection_entry.x == 0u) {
        // Unmapped high-res page -> fallback to resident coarse mip (tile 0,0) and emit feedback fault
        let coarse_uv = in_tile_uv / 64.0;
        reqs[id.x].out_phys_uv_fb = vec4<f32>(coarse_uv, f32(r.indirection_entry.w), 1.0);
        return;
    }
    let phys_uv = (vec2<f32>(f32(r.indirection_entry.y), f32(r.indirection_entry.z)) + in_tile_uv) / 64.0;
    reqs[id.x].out_phys_uv_fb = vec4<f32>(phys_uv, r.virtual_uv_mip_grid.z, 0.0);
}
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shaders::{compile_wgsl_to_spirv, ShaderStage};

    #[test]
    fn virtual_texture_cache_diagnostics_and_wgsl_page_translation() {
        let spv = compile_wgsl_to_spirv(VT_PAGE_TRANSLATE_WGSL, "vt_page_translate_main", ShaderStage::Compute)
            .expect("VT_PAGE_TRANSLATE_WGSL must compile to SPIR-V");
        assert!(!spv.is_empty());

        let mut vt = VirtualTextureCache::new(128, 1); // 1 MB RGBA8 = 16 physical tiles
        let batch: Vec<VtPageId> = (0..20)
            .map(|i| VtPageId { texture_id: 1, mip: 0, tile_x: i, tile_y: 0 })
            .collect();
        let loaded = vt.request_pages(&batch, 1);
        assert_eq!(loaded, 20);
        let diag = vt.residency_diagnostics();
        assert_eq!(diag.resident_tiles, 16);
        assert_eq!(diag.evictions, 4);
        assert_eq!(diag.bcn_compressed_vram_kb, 256); // 16 * 16KB BC7
    }
}
