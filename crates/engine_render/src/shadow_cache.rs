//! Modular Shadow Atlas Cache (`ShadowAtlasCache`).
//! Computes fast deterministic FNV-1a fingerprints of each shadow tile's light view-proj matrix
//! and active shadow-casting entity transforms so static/unchanged shadow tiles can skip redundant
//! depth passes, boosting GPU performance on complex scenes (e.g. Crytek Sponza).

use glam::Mat4;

const FNV_OFFSET: u64 = 0xcbf29ce484222325;
const FNV_PRIME: u64 = 0x100000001b3;

#[inline]
fn fnv_mix_u32(mut hash: u64, val: u32) -> u64 {
    for b in val.to_le_bytes() {
        hash ^= b as u64;
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    hash
}

#[inline]
fn fnv_mix_mat4(mut hash: u64, m: &Mat4) -> u64 {
    for f in m.to_cols_array() {
        // Quantize slightly to ignore 1e-6 float noise
        let q = (f * 1000.0).round() as i32 as u32;
        hash = fnv_mix_u32(hash, q);
    }
    hash
}

/// Tracks per-tile shadow fingerprints for the 2x2 (4-tile) Vulkan Shadow Atlas.
#[derive(Debug, Clone, Default)]
pub struct ShadowAtlasCache {
    tile_hashes: [u64; 4],
    pub(crate) initialized: bool,
    pub hits: u64,
    pub rebuilds: u64,
}

impl ShadowAtlasCache {
    /// Compute a single hash representing all shadow-casting entity model matrices this frame.
    pub fn hash_scene_casters<'a>(models: impl Iterator<Item = &'a Mat4>) -> u64 {
        let mut h = FNV_OFFSET;
        for m in models {
            h = fnv_mix_mat4(h, m);
        }
        h
    }

    /// Returns `true` if tile `tile_idx` (`0..4`) needs to be re-rendered this frame,
    /// and updates the stored fingerprint.
    pub fn needs_rebuild(&mut self, tile_idx: usize, light_vp: &Mat4, scene_hash: u64) -> bool {
        if tile_idx >= 4 {
            return true;
        }
        let mut h = fnv_mix_mat4(FNV_OFFSET, light_vp);
        h ^= scene_hash;
        h = h.wrapping_mul(FNV_PRIME);
        if h == 0 {
            h = 1;
        }
        if self.tile_hashes[tile_idx] == h {
            self.hits += 1;
            false
        } else {
            self.tile_hashes[tile_idx] = h;
            self.rebuilds += 1;
            true
        }
    }

    pub fn invalidate_all(&mut self) {
        self.tile_hashes = [0; 4];
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    #[test]
    fn test_shadow_atlas_cache_hits_and_dirty_detection() {
        let mut cache = ShadowAtlasCache::default();
        let vp = Mat4::from_translation(Vec3::new(0.0, 10.0, 0.0));
        let m1 = Mat4::from_translation(Vec3::new(1.0, 0.0, 2.0));
        let h1 = ShadowAtlasCache::hash_scene_casters([&m1].into_iter());

        // First frame must rebuild
        assert!(cache.needs_rebuild(0, &vp, h1));
        // Second identical frame is a cache hit!
        assert!(!cache.needs_rebuild(0, &vp, h1));
        assert_eq!(cache.hits, 1);

        // Moving an actor invalidates the tile
        let m2 = Mat4::from_translation(Vec3::new(2.5, 0.0, 2.0));
        let h2 = ShadowAtlasCache::hash_scene_casters([&m2].into_iter());
        assert!(cache.needs_rebuild(0, &vp, h2));
        assert_eq!(cache.rebuilds, 2);
    }

    #[test]
    fn changing_one_tile_keeps_the_other_tile_valid() {
        let mut cache = ShadowAtlasCache::default();
        let light_vp = Mat4::IDENTITY;
        assert!(cache.needs_rebuild(0, &light_vp, 1));
        assert!(cache.needs_rebuild(1, &light_vp, 1));

        let moved = Mat4::from_translation(Vec3::X);
        assert!(cache.needs_rebuild(0, &moved, 1));
        assert!(!cache.needs_rebuild(1, &light_vp, 1));
    }
}

/// Mandato 29 §5: Virtual Shadow Map (VSM) Page Table (`128x128` physical pages) with
/// on-demand allocation, selective dynamic-caster dirty invalidation, and LRU eviction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct VsmPageKey {
    pub clipmap_level: u8,
    pub page_x: i32,
    pub page_y: i32,
}

#[derive(Debug, Clone)]
pub struct VsmPhysicalPage {
    pub physical_slot: u32,
    pub dirty: bool,
    pub last_used_frame: u64,
}

#[derive(Debug, Clone)]
pub struct VirtualShadowMapPageTable {
    pub page_size_px: u32,
    pub max_physical_pages: u32,
    pub pages: std::collections::HashMap<VsmPageKey, VsmPhysicalPage>,
    pub cache_hits: u64,
    pub cache_misses: u64,
}

impl Default for VirtualShadowMapPageTable {
    fn default() -> Self {
        Self {
            page_size_px: 128,
            max_physical_pages: 1024,
            pages: std::collections::HashMap::new(),
            cache_hits: 0,
            cache_misses: 0,
        }
    }
}

impl VirtualShadowMapPageTable {
    /// Requests a VSM page; returns `(physical_slot, needs_render)`.
    pub fn request_page(&mut self, key: VsmPageKey, frame: u64) -> (u32, bool) {
        if let Some(entry) = self.pages.get_mut(&key) {
            entry.last_used_frame = frame;
            let needs_render = entry.dirty;
            entry.dirty = false;
            if needs_render {
                self.cache_misses += 1;
            } else {
                self.cache_hits += 1;
            }
            return (entry.physical_slot, needs_render);
        }
        self.cache_misses += 1;
        let slot = if (self.pages.len() as u32) < self.max_physical_pages {
            self.pages.len() as u32
        } else {
            // Evict least-recently-used physical page
            let lru_key = *self
                .pages
                .iter()
                .min_by_key(|(_, v)| v.last_used_frame)
                .map(|(k, _)| k)
                .unwrap();
            self.pages.remove(&lru_key).unwrap().physical_slot
        };
        self.pages.insert(
            key,
            VsmPhysicalPage {
                physical_slot: slot,
                dirty: false,
                last_used_frame: frame,
            },
        );
        (slot, true)
    }

    /// Selectively invalidates only VSM pages overlapped by a moving dynamic caster.
    pub fn invalidate_region(
        &mut self,
        clipmap_level: u8,
        min_page: [i32; 2],
        max_page: [i32; 2],
    ) -> usize {
        let mut invalidated = 0;
        for (k, v) in &mut self.pages {
            if k.clipmap_level == clipmap_level
                && k.page_x >= min_page[0]
                && k.page_x <= max_page[0]
                && k.page_y >= min_page[1]
                && k.page_y <= max_page[1]
            {
                v.dirty = true;
                invalidated += 1;
            }
        }
        invalidated
    }

    pub fn hit_rate(&self) -> f32 {
        let total = self.cache_hits + self.cache_misses;
        if total == 0 {
            0.0
        } else {
            self.cache_hits as f32 / total as f32
        }
    }
}

/// Mandato 30 §5: PCSS (Percentage-Closer Soft Shadows) physical variable penumbra radius.
#[inline]
pub fn pcss_penumbra_radius(
    receiver_depth: f32,
    avg_blocker_depth: f32,
    light_world_radius: f32,
) -> f32 {
    let d_rec = receiver_depth.max(1e-4);
    let d_blk = avg_blocker_depth.clamp(1e-4, d_rec);
    ((d_rec - d_blk) / d_blk) * light_world_radius.max(0.0)
}

/// Mandato 31 WS06: Evaluates semi-transparent optical shadow transmittance for vegetation canopies,
/// hair strands, and tinted alpha-masked surfaces (`0.0` = fully shadowed, `1.0` = unoccluded).
#[inline]
pub fn evaluate_foliage_hair_shadow_transmittance(
    alpha_coverage: f32,
    optical_density: f32,
    layer_count: f32,
) -> f32 {
    let tau = alpha_coverage.clamp(0.0, 1.0) * optical_density.max(0.0) * layer_count.max(0.0);
    (-tau).exp().clamp(0.0, 1.0)
}

/// Mandato 31 WS06: Temporal Shadow Stabilization with variance clamp & disocclusion reset,
/// eliminating sub-texel PCSS / ray-traced shadow shimmer on distant vegetation and thin geometry.
#[inline]
pub fn stabilize_shadow_temporal(
    current_vis: f32,
    history_vis: f32,
    neighborhood_min: f32,
    neighborhood_max: f32,
    disoccluded: bool,
) -> f32 {
    let cur = current_vis.clamp(0.0, 1.0);
    if disoccluded {
        return cur;
    }
    let clamped_hist = history_vis.clamp(
        (neighborhood_min - 0.05).max(0.0),
        (neighborhood_max + 0.05).min(1.0),
    );
    clamped_hist * 0.82 + cur * 0.18
}

/// Mandato 30 §5: WGSL Compute Shader for Virtual Shadow Map (VSM) GPU page-table lookup,
/// page-fault feedback marking, and physical shadow atlas coordinate translation (validated via naga).
pub const VSM_ATLAS_SAMPLE_WGSL: &str = r#"
struct VsmLookup {
    virtual_uv_level: vec4<f32>, // xy = virtual_uv [0..1], z = page_grid_dim (e.g. 64), w = receiver_z
    page_entry: vec4<u32>,       // x = resident (1/0), y = phys_tile_x, z = phys_tile_y, w = atlas_tiles_per_row
    out_atlas_uv_fault: vec4<f32>, // xy = physical atlas UV, z = page_fault (1/0), w = penumbra
};

@group(0) @binding(0) var<storage, read_write> lookups: array<VsmLookup>;

@compute @workgroup_size(64)
fn vsm_atlas_translate_main(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= arrayLength(&lookups)) { return; }
    let l = lookups[id.x];
    let grid = max(l.virtual_uv_level.z, 1.0);
    let local_uv = fract(clamp(l.virtual_uv_level.xy, vec2<f32>(0.0), vec2<f32>(0.99999)) * grid);
    if (l.page_entry.x == 0u) {
        // Page fault -> emit feedback bit (z = 1.0)
        lookups[id.x].out_atlas_uv_fault = vec4<f32>(0.0, 0.0, 1.0, 0.0);
        return;
    }
    let tiles_row = f32(max(l.page_entry.w, 1u));
    let atlas_uv = (vec2<f32>(f32(l.page_entry.y), f32(l.page_entry.z)) + local_uv) / tiles_row;
    let penumbra = max((l.virtual_uv_level.w - 0.35) / 0.35, 0.0) * 0.025;
    lookups[id.x].out_atlas_uv_fault = vec4<f32>(atlas_uv, 0.0, penumbra);
}
"#;

#[cfg(test)]
mod tests_vsm {
    use super::*;

    #[test]
    fn vsm_page_table_caches_selectively_invalidates_and_evicts_lru() {
        let mut vsm = VirtualShadowMapPageTable {
            max_physical_pages: 2,
            ..Default::default()
        };
        let k0 = VsmPageKey {
            clipmap_level: 0,
            page_x: 0,
            page_y: 0,
        };
        let k1 = VsmPageKey {
            clipmap_level: 0,
            page_x: 1,
            page_y: 0,
        };
        let k2 = VsmPageKey {
            clipmap_level: 0,
            page_x: 2,
            page_y: 0,
        };

        assert_eq!(vsm.request_page(k0, 1), (0, true));
        assert_eq!(vsm.request_page(k0, 2), (0, false)); // cache hit
        assert_eq!(vsm.request_page(k1, 3), (1, true));
        assert_eq!(vsm.invalidate_region(0, [1, 0], [1, 0]), 1);
        assert_eq!(vsm.request_page(k0, 4), (0, false)); // k0 untouched!
        assert_eq!(vsm.request_page(k1, 4), (1, true)); // k1 invalidated!
                                                        // LRU eviction when requesting 3rd page with max_physical_pages = 2
        let (_, needs_r) = vsm.request_page(k2, 5);
        assert!(needs_r && vsm.pages.len() == 2 && vsm.hit_rate() > 0.25);
    }
}
