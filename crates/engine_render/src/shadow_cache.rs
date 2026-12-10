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
#[derive(Debug, Clone)]
#[derive(Default)]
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
    pub fn invalidate_region(&mut self, clipmap_level: u8, min_page: [i32; 2], max_page: [i32; 2]) -> usize {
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

#[cfg(test)]
mod tests_vsm {
    use super::*;

    #[test]
    fn vsm_page_table_caches_selectively_invalidates_and_evicts_lru() {
        let mut vsm = VirtualShadowMapPageTable { max_physical_pages: 2, ..Default::default() };
        let k0 = VsmPageKey { clipmap_level: 0, page_x: 0, page_y: 0 };
        let k1 = VsmPageKey { clipmap_level: 0, page_x: 1, page_y: 0 };
        let k2 = VsmPageKey { clipmap_level: 0, page_x: 2, page_y: 0 };

        assert_eq!(vsm.request_page(k0, 1), (0, true));
        assert_eq!(vsm.request_page(k0, 2), (0, false)); // cache hit
        assert_eq!(vsm.request_page(k1, 3), (1, true));
        assert_eq!(vsm.invalidate_region(0, [1, 0], [1, 0]), 1);
        assert_eq!(vsm.request_page(k0, 4), (0, false)); // k0 untouched!
        assert_eq!(vsm.request_page(k1, 4), (1, true));  // k1 invalidated!
        // LRU eviction when requesting 3rd page with max_physical_pages = 2
        let (_, needs_r) = vsm.request_page(k2, 5);
        assert!(needs_r && vsm.pages.len() == 2 && vsm.hit_rate() > 0.25);
    }
}
