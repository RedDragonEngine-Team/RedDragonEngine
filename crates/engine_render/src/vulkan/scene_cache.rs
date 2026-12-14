//! Persistent Incremental Render Scene Cache with Numeric Mesh/Material IDs, Cached AABBs,
//! Persistent Light Scene & Stable GPU Instance Slots (Mandato 11E §3, §5–§10, §13–§14).
//!
//! Eliminates recurring per-frame O(N) `World.entities` scans on static and partially-dynamic scenes:
//! - Static scenes (revision unchanged): O(1) cache hit (~0.01 ms CPU) — 0 world scans, 0 light scans,
//!   0 AABB recomputations, 0 sorts, 0 batch rebuilds!
//! - Partially dynamic scenes (1%–10% moving entities): O(dirty) in-place update via `World::drain_render_journal()`
//!   generating exact `dirty_gpu_slots` for partial SSBO upload!
//! - Full rebuilds (initial load / scene switch / bulk spawn): caches per-mesh local AABB once per unique mesh name.

use super::gpu_driven_pass::{GpuLodDraw, GpuObjectData};
use crate::gpu_driven::GpuInstanceRecord;
use ash::vk;
use engine_core::world::EntityId;
use glam::{Mat4, Vec3};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MeshId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MaterialId(pub u32);

/// Cached local light entry in `PersistentLightScene` (avoids scanning 100k entities every frame for 0–8 lights).
#[derive(Debug, Clone)]
pub struct PersistentLightEntry {
    pub pos: Vec3,
    pub radius: f32,
    pub color: [f32; 3],
    pub intensity: f32,
    pub forward: Vec3,
    pub light_type: f32, // 0=Point, 1=Spot, 2=Rect
    pub spot_rect: [f32; 4],
    pub cast_shadows: bool,
}

/// Persistent lighting scene extracted once per world revision (Mandato 11E §14).
#[derive(Debug, Default, Clone)]
pub struct PersistentLightScene {
    pub has_any_directional: bool,
    pub found_active_directional: bool,
    pub sun_direction: Vec3,
    pub sun_color: [f32; 3],
    pub sun_intensity: f32,
    pub sun_cast_shadows: bool,
    pub has_any_skylight: bool,
    pub found_active_skylight: bool,
    pub sky_color: [f32; 3],
    pub gi_intensity: f32,
    pub gi_points: Vec<crate::gi::PointLight>,
    pub local_lights: Vec<PersistentLightEntry>,
}

pub(super) struct FrameEnvironment {
    pub sun_direction: Vec3,
    pub sun_color: [f32; 3],
    pub sun_intensity: f32,
    pub sun_cast_shadows: bool,
    pub sky_color: [f32; 3],
    pub gi_intensity: f32,
}

impl PersistentLightScene {
    pub(super) fn environment(
        &self,
        defaults: &crate::view_mode::RenderSettings,
    ) -> FrameEnvironment {
        let mut environment = FrameEnvironment {
            sun_direction: defaults.sun_direction,
            sun_color: defaults.sun_color,
            sun_intensity: defaults.sun_intensity,
            sun_cast_shadows: true,
            sky_color: defaults.sky_color,
            gi_intensity: defaults.gi_intensity,
        };
        if self.found_active_directional {
            if self.sun_direction.length_squared() > 0.01 {
                environment.sun_direction = self.sun_direction;
            }
            environment.sun_color = self.sun_color;
            environment.sun_intensity = self.sun_intensity;
            environment.sun_cast_shadows = self.sun_cast_shadows;
        } else if self.has_any_directional {
            environment.sun_intensity = 0.0;
            environment.sun_cast_shadows = false;
        }
        if self.found_active_skylight {
            environment.sky_color = self.sky_color;
            environment.gi_intensity = self.gi_intensity;
        } else if self.has_any_skylight {
            environment.gi_intensity = 0.0;
        }
        environment
    }
}

#[cfg(test)]
mod environment_tests {
    use super::*;
    use crate::view_mode::RenderSettings;

    #[test]
    fn authored_and_inactive_lights_leave_project_defaults_available() {
        let defaults = RenderSettings {
            sun_direction: Vec3::Y,
            sun_intensity: 3.0,
            gi_intensity: 0.6,
            ..Default::default()
        };
        let mut lights = PersistentLightScene {
            has_any_directional: true,
            found_active_directional: true,
            sun_direction: Vec3::X,
            sun_intensity: 1.2,
            has_any_skylight: true,
            found_active_skylight: true,
            gi_intensity: 0.4,
            ..Default::default()
        };
        let authored = lights.environment(&defaults);
        assert_eq!(authored.sun_direction, Vec3::X);
        assert_eq!(authored.sun_intensity, 1.2);
        assert_eq!(authored.gi_intensity, 0.4);
        assert!(!authored.sun_cast_shadows);

        lights.found_active_directional = false;
        lights.found_active_skylight = false;
        let inactive = lights.environment(&defaults);
        assert_eq!(inactive.sun_intensity, 0.0);
        assert_eq!(inactive.gi_intensity, 0.0);
        assert!(!inactive.sun_cast_shadows);

        let fallback = PersistentLightScene::default().environment(&defaults);
        assert_eq!(fallback.sun_direction, Vec3::Y);
        assert_eq!(fallback.sun_intensity, 3.0);
        assert_eq!(fallback.gi_intensity, 0.6);
        assert!(fallback.sun_cast_shadows);
    }
}

/// Persistent extracted renderable item stored across frames (Mandato 11E §3).
#[derive(Debug, Clone)]
pub struct PersistentDrawItem {
    pub entity_id: EntityId,
    pub mesh_name: String,
    pub mat_name: String,
    pub model: Mat4,
    pub color: [f32; 4],
    pub pbr_params: [f32; 4],
    pub emissive_flags: [f32; 4],
    pub alpha_params: [f32; 4],
    pub world_center: Vec3,
    pub world_radius: f32,
    pub translucent: bool,
    pub cast_shadows: bool,
}

/// Persistent GPU-instanced render batch (Mandato 11E §10).
#[derive(Debug, Clone)]
pub struct PersistentGpuBatch {
    pub mat_name: String,
    pub is_transparent: bool,
    pub is_masked: bool,
    pub ds: vk::DescriptorSet,
    pub vb: vk::Buffer,
    pub(crate) skinned_mesh: Option<String>,
    pub ib: vk::Buffer,
    pub index_type: vk::IndexType,
}

/// Persistent incremental render scene & numeric-ID interning cache owned by `VulkanRenderer`.
#[derive(Debug, Default)]
pub struct RenderSceneCache {
    pub(super) pending_material_maps: HashMap<String, super::MaterialPbrBatchItem>,
    pub(super) resolved_missing_material_maps: std::collections::HashSet<String>,
    pub(super) material_project_root: Option<std::path::PathBuf>,
    mesh_to_id: HashMap<String, MeshId>,
    id_to_mesh: Vec<String>,
    mat_to_id: HashMap<String, MaterialId>,
    id_to_mat: Vec<String>,
    /// Legacy/auxiliary GPU instance records.
    pub gpu_instances: Vec<GpuInstanceRecord>,
    pub total_intern_lookups: u64,
    pub batch_state_transitions_saved: u64,

    // ── Mandato 11E Persistent Incremental Scene State ──
    pub synced_world_revision: u64,
    pub(crate) synced_world_instance_id: u64,
    pub synced_entity_count: usize,
    pub synced_material_revision: u64,
    pub synced_mesh_version: u64,
    pub synced_mesh_cache_len: usize,
    pub cached_lights: PersistentLightScene,
    /// Per-mesh local `(center, radius)` computed ONCE per unique mesh name (eliminates millions of vertex AABB loops!).
    pub cached_mesh_bounds: HashMap<String, (Vec3, f32)>,
    pub cached_draw_items: Vec<PersistentDrawItem>,
    pub entity_to_draw_slot: HashMap<EntityId, usize>,
    /// Persistent GPU-driven batches & stable `GpuObjectData` array.
    pub cached_batches: Vec<PersistentGpuBatch>,
    pub cached_fallback_indices: Vec<usize>,
    pub cached_gpu_objects: Vec<GpuObjectData>,
    pub cached_indirect_templates: Vec<GpuLodDraw>,
    pub gpu_visible_index_slots: usize,
    pub entity_to_gpu_slot: HashMap<EntityId, usize>,
    /// True whenever `cached_draw_items` changed structurally and `cached_batches` must be rebuilt before GPU-driven draw.
    pub batches_dirty: bool,
    /// GPU object slots modified during the last incremental update (for partial SSBO upload!).
    pub dirty_gpu_slots: Vec<usize>,
    /// Monotonic version of `cached_gpu_objects` (replaces full-array hashing every frame!).
    pub gpu_scene_version: u64,
    /// Monotonic version for ShadowAtlasCache (replaces hashing 100k matrices every frame!).
    pub shadow_caster_version: u64,

    // ── Mandato 48 WS02 Cached 3-Bounce World-Space GI Radiosity State ──
    pub(super) cached_world_gi_sig: Option<(u64, u64, u64, [u32; 4], u32)>,
    pub(super) cached_gi_occ_min: [[f32; 4]; 16],
    pub(super) cached_gi_occ_max: [[f32; 4]; 16],
    pub(super) cached_gi_probe_pos_rad: [[f32; 4]; 32],
    pub(super) cached_gi_probe_col_nrm: [[f32; 4]; 32],
    pub(super) cached_overflow_gi_probes: Vec<super::clustered_lighting_pass::ScalableGiProbePod>,
    pub(super) cached_all_gi_occs: Vec<super::clustered_lighting_pass::ScalableGiOccluderPod>,

    // ── Mandato 11E §25 Profiling Telemetry ──
    pub full_rebuilds: u64,
    pub incremental_updates: u64,
    pub static_cache_hits: u64,
    pub last_dirty_entities: usize,
    pub last_world_extract_ms: f64,
    pub last_batch_update_ms: f64,
    pub last_shadow_prep_ms: f64,
    pub last_shadow_tiles_drawn: u32,
    pub last_shadow_draw_calls: u32,
}

impl RenderSceneCache {
    pub fn intern_mesh(&mut self, name: &str) -> MeshId {
        self.total_intern_lookups += 1;
        if let Some(&id) = self.mesh_to_id.get(name) {
            return id;
        }
        let id = MeshId(self.id_to_mesh.len() as u32);
        self.id_to_mesh.push(name.to_string());
        self.mesh_to_id.insert(name.to_string(), id);
        id
    }

    pub fn intern_material(&mut self, name: &str) -> MaterialId {
        self.total_intern_lookups += 1;
        if let Some(&id) = self.mat_to_id.get(name) {
            return id;
        }
        let id = MaterialId(self.id_to_mat.len() as u32);
        self.id_to_mat.push(name.to_string());
        self.mat_to_id.insert(name.to_string(), id);
        id
    }

    pub fn mesh_count(&self) -> usize {
        self.id_to_mesh.len()
    }

    pub fn material_count(&self) -> usize {
        self.id_to_mat.len()
    }

    pub fn clear_frame_instances(&mut self) {
        self.gpu_instances.clear();
    }

    /// Invalidates cached mesh bounds & forces a clean full rebuild on next frame (e.g., on asset hot-reload).
    pub fn invalidate_all(&mut self) {
        self.synced_world_revision = 0;
        self.synced_world_instance_id = 0;
        self.cached_mesh_bounds.clear();
        self.cached_batches.clear();
        self.cached_gpu_objects.clear();
        self.cached_indirect_templates.clear();
        self.entity_to_draw_slot.clear();
        self.entity_to_gpu_slot.clear();
        self.dirty_gpu_slots.clear();
        self.cached_world_gi_sig = None;
    }

    pub fn push_gpu_instance(
        &mut self,
        model: Mat4,
        world_center: [f32; 3],
        world_radius: f32,
        mesh_id: MeshId,
        material_id: MaterialId,
        object_id: u32,
    ) {
        self.gpu_instances.push(GpuInstanceRecord {
            model_cols: model.to_cols_array_2d(),
            bound_sphere: [
                world_center[0],
                world_center[1],
                world_center[2],
                world_radius,
            ],
            lod_distances: [20.0, 50.0, 120.0, 300.0],
            mesh_id: mesh_id.0,
            material_id: material_id.0,
            object_id,
            flags: 3, // visible | casts_shadow
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scene_cache_interns_stable_numeric_ids_and_packs_gpu_instances() {
        let mut cache = RenderSceneCache::default();
        let m0 = cache.intern_mesh("cube");
        let m1 = cache.intern_mesh("sphere");
        assert_eq!(cache.intern_mesh("cube"), m0);
        assert_ne!(m0, m1);

        let mat0 = cache.intern_material("metal");
        let mat1 = cache.intern_material("wood");
        assert_eq!(cache.intern_material("metal"), mat0);
        assert_ne!(mat0, mat1);

        cache.clear_frame_instances();
        cache.push_gpu_instance(Mat4::IDENTITY, [1.0, 2.0, 3.0], 1.5, m0, mat0, 0);
        assert_eq!(cache.gpu_instances.len(), 1);
        assert_eq!(cache.gpu_instances[0].mesh_id, m0.0);
        assert_eq!(cache.gpu_instances[0].material_id, mat0.0);
    }
}
