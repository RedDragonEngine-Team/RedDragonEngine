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

    /// The atlas pass clears the entire image, including any unrendered tiles.
    pub fn invalidate_undrawn_tiles(&mut self, drawn_tiles: usize) {
        for tile in self.tile_hashes.iter_mut().skip(drawn_tiles) {
            *tile = 0;
        }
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
    fn cleared_inactive_tiles_rebuild_when_reenabled() {
        let mut cache = ShadowAtlasCache::default();
        let light_vp = Mat4::IDENTITY;
        assert!(cache.needs_rebuild(0, &light_vp, 1));
        assert!(cache.needs_rebuild(1, &light_vp, 1));

        cache.invalidate_undrawn_tiles(1);

        assert!(!cache.needs_rebuild(0, &light_vp, 1));
        assert!(cache.needs_rebuild(1, &light_vp, 1));
    }
}
