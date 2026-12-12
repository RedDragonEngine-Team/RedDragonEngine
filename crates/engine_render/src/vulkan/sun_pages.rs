//! Demand allocation for the directional quadrant. Local lights keep fixed tiles.
use super::{extract_frustum_planes, sphere_in_frustum, VulkanRenderer};
use crate::shadow_cache::{VirtualShadowMapPageTable, VsmPageKey};
use glam::{Mat4, Vec3};
use std::hash::{DefaultHasher, Hash, Hasher};

pub(super) type ShadowDraw = (usize, i32, i32, u32, Mat4);

#[derive(Default)]
pub(super) struct SunPages {
    table: VirtualShadowMapPageTable,
    hashes: Vec<Option<u64>>,
    pub active: bool,
    pub resident: usize,
    pub updated: usize,
}

// Reserve one physical texel on all edges for hardware comparison filtering.
fn crop(x: i32, y: i32) -> Mat4 {
    let scale = 126.0 / 128.0;
    Mat4::from_scale_rotation_translation(
        Vec3::new(8.0 * scale, 8.0 * scale, 1.0),
        glam::Quat::IDENTITY,
        Vec3::new((7 - x * 2) as f32 * scale, (7 - y * 2) as f32 * scale, 0.0),
    )
}

impl VulkanRenderer {
    pub fn sun_page_counts(&self) -> Option<(usize, usize)> {
        self.sun_pages
            .active
            .then_some((self.sun_pages.resident, self.sun_pages.updated))
    }

    pub(super) fn prepare_sun_pages(
        &mut self,
        vp: Mat4,
        enabled: bool,
    ) -> ([[u32; 4]; 16], Vec<ShadowDraw>) {
        let pages = &mut self.sun_pages;
        if enabled != pages.active {
            self.shadow_cache.invalidate_all();
            *pages = SunPages::default();
            pages.active = enabled;
        }
        if !enabled {
            return ([[u32::MAX; 4]; 16], Vec::new());
        }
        let mut map = [[0; 4]; 16];
        let mut draws = Vec::new();
        pages.hashes.resize(64, None);
        pages.table.max_physical_pages = 64;
        pages.resident = 0;
        let scene = &self.scene_cache;
        let mut base = DefaultHasher::new();
        scene.synced_world_instance_id.hash(&mut base);
        scene.synced_mesh_version.hash(&mut base);
        scene.synced_material_revision.hash(&mut base);
        vp.to_cols_array().map(f32::to_bits).hash(&mut base);
        for i in 0..64 {
            let x = (i % 8) as i32;
            let y = (i / 8) as i32;
            let matrix = crop(x, y) * vp;
            let planes = extract_frustum_planes(matrix);
            let mut hash = base.clone();
            let mut any = false;
            for item in &scene.cached_draw_items {
                if !sphere_in_frustum(&planes, item.world_center, item.world_radius) {
                    continue;
                }
                any = true;
                item.entity_id.hash(&mut hash);
                item.mesh_name.hash(&mut hash);
                item.mat_name.hash(&mut hash);
                item.model.to_cols_array().map(f32::to_bits).hash(&mut hash);
                item.alpha_params.map(f32::to_bits).hash(&mut hash);
                item.color[3].to_bits().hash(&mut hash);
                item.emissive_flags[3].to_bits().hash(&mut hash);
                if self
                    .mesh_cache
                    .get(&item.mesh_name)
                    .is_some_and(|mesh| mesh.skin.is_some())
                {
                    self.frame_counter.hash(&mut hash);
                }
            }
            if !any {
                pages.hashes[i] = None;
                continue;
            }
            let key = VsmPageKey {
                clipmap_level: 0,
                page_x: x,
                page_y: y,
            };
            let signature = hash.finish();
            if let Some(page) = pages.table.pages.get_mut(&key) {
                page.dirty |= !self.shadow_cache.initialized || pages.hashes[i] != Some(signature);
            }
            let (slot, dirty) = pages.table.request_page(key, self.frame_counter);
            pages.hashes[i] = Some(signature);
            map[i / 4][i % 4] = slot + 1;
            pages.resident += 1;
            if dirty {
                draws.push((
                    0,
                    (slot % 8) as i32 * 128,
                    (slot / 8) as i32 * 128,
                    128,
                    matrix,
                ));
            }
        }
        pages.updated = draws.len();
        (map, draws)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn page_projection_preserves_depth_and_filter_border() {
        for y in 0..8 {
            for x in 0..8 {
                let origin = Vec3::new(x as f32 / 4. - 1., y as f32 / 4. - 1., 0.35);
                let m = crop(x, y);
                let lo = m.transform_point3(origin);
                let hi = m.transform_point3(origin + Vec3::new(0.25, 0.25, 0.));
                assert_eq!(lo, Vec3::new(-126. / 128., -126. / 128., 0.35));
                assert_eq!(hi, Vec3::new(126. / 128., 126. / 128., 0.35));
            }
        }
    }
}
