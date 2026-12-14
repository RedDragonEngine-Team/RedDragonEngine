//! Per-Frame Vulkan 1.3 Command Buffer Recording, Frustum Culling, Shadows, Scene, Sky, Particles & Egui UI.

use super::{
    extract_frustum_planes, sphere_in_frustum, ObjectPush, SceneUniforms, ShadowPush, UiVertex,
    VulkanRenderer, SHADOW_MAP_SIZE,
};
use crate::view_mode::ViewportMode;
use crate::vulkan_helpers::*;
use anyhow::Result;
use ash::vk;
use engine_core::camera::Camera;
use engine_core::material::MaterialBlendMode;
use engine_core::mesh::MeshData;
use engine_core::profiler::UiGeometryUpload;
use engine_core::EngineContext;
use engine_ui::paint::UiPaintCompiler;
use glam::Mat4;

// Meshless actor roots own the visibility of their skinned children.
// Check the same hierarchy for both incremental and full scene updates.
fn raster_visible(world: &engine_core::world::World, entity: &engine_core::world::Entity) -> bool {
    let mut node = entity;
    for _ in 0..=world.entities.len() {
        if !node.active {
            return false;
        }
        let Some(parent) = node.parent.and_then(|id| world.get(id)) else {
            return true;
        };
        node = parent;
    }
    false // Malformed parent cycle.
}

#[test]
fn streamed_out_skeletal_children_leave_the_raster_scene() {
    use engine_core::world::{Entity, World};
    let mut world = World::new("Streaming");
    let actor = world.spawn(Entity::new("NPC"));
    let mut part = Entity::new("SkeletalNpc_1_Part_0").with_mesh("body", "cloth");
    part.parent = Some(actor);
    let child = world.spawn(part);
    assert!(raster_visible(&world, world.get(child).unwrap()));
    world.get_mut(actor).unwrap().active = false;
    assert!(!raster_visible(&world, world.get(child).unwrap()));
    world.get_mut(actor).unwrap().active = true;
    assert!(raster_visible(&world, world.get(child).unwrap()));
}

enum UiFrame<'a> {
    Egui(&'a [egui::ClippedPrimitive]),
    Retained {
        paint: &'a UiPaintCompiler,
        textures: &'a [(u32, egui::TextureId)],
    },
}

#[derive(Clone, Copy)]
pub(super) struct UiDraw {
    clip: [f32; 4],
    texture: egui::TextureId,
    index_count: u32,
    first_index: u32,
    vertex_offset: i32,
}

fn ui_scissor(clip: [f32; 4], scale: f32, extent: vk::Extent2D) -> vk::Rect2D {
    let [min_x, min_y, max_x, max_y] = clip;
    let x = (min_x * scale).clamp(0.0, extent.width as f32) as u32;
    let y = (min_y * scale).clamp(0.0, extent.height as f32) as u32;
    let right = (max_x * scale).clamp(0.0, extent.width as f32) as u32;
    let bottom = (max_y * scale).clamp(0.0, extent.height as f32) as u32;
    vk::Rect2D {
        offset: vk::Offset2D {
            x: x as i32,
            y: y as i32,
        },
        extent: vk::Extent2D {
            width: right.saturating_sub(x),
            height: bottom.saturating_sub(y),
        },
    }
}

impl VulkanRenderer {
    #[allow(clippy::too_many_arguments)]
    pub fn render_frame(
        &mut self,
        ctx: &EngineContext,
        camera: &Camera,
        viewport_rect: Option<[f32; 4]>, // [x, y, width, height] in physical pixels
        niagara_mesh: Option<&MeshData>,
        egui_primitives: &[egui::ClippedPrimitive],
        pixels_per_point: f32,
        dt: f32,
    ) -> Result<()> {
        self.render_frame_internal(
            ctx,
            camera,
            viewport_rect,
            niagara_mesh,
            UiFrame::Egui(egui_primitives),
            pixels_per_point,
            dt,
        )
    }

    /// Renders compiled UI geometry directly using the same Vulkan pass as the egui adapter.
    /// Draw batches with unresolved texture bindings are skipped.
    #[allow(clippy::too_many_arguments)]
    pub fn render_frame_with_paint(
        &mut self,
        ctx: &EngineContext,
        camera: &Camera,
        paint: &UiPaintCompiler,
        textures: &[(u32, egui::TextureId)],
        pixels_per_point: f32,
        dt: f32,
    ) -> Result<()> {
        self.render_frame_internal(
            ctx,
            camera,
            None,
            None,
            UiFrame::Retained { paint, textures },
            pixels_per_point,
            dt,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn render_frame_internal(
        &mut self,
        ctx: &EngineContext,
        camera: &Camera,
        viewport_rect: Option<[f32; 4]>,
        niagara_mesh: Option<&MeshData>,
        ui: UiFrame<'_>,
        pixels_per_point: f32,
        dt: f32,
    ) -> Result<()> {
        // Guard against Windows minimized 0x0 swapchain (prevents VK_ERROR_OUT_OF_DATE_KHR -> 0x0 UB)
        if self.surface_minimized {
            if let Some(ref sl) = self.surface_loader {
                let caps = unsafe {
                    sl.get_physical_device_surface_capabilities(
                        self.physical_device,
                        self.surface,
                    )
                };
                if let Ok(caps) = caps {
                    let w = if caps.current_extent.width != u32::MAX {
                        caps.current_extent.width
                    } else {
                        self.last_requested_extent.0
                    };
                    let h = if caps.current_extent.height != u32::MAX {
                        caps.current_extent.height
                    } else {
                        self.last_requested_extent.1
                    };
                    if w > 0 && h > 0 {
                        self.resize(w, h)?;
                    }
                }
            }
            if self.surface_minimized {
                return Ok(());
            }
        }
        if self.swapchain_loader.is_some() && self.swapchain == vk::SwapchainKHR::null() {
            let (rw, rh) = self.last_requested_extent;
            self.resize(rw.max(1), rh.max(1))?;
            if self.surface_minimized || self.swapchain == vk::SwapchainKHR::null() {
                return Ok(());
            }
        }
        anyhow::ensure!(!self.frame_recovery_required, "A previous Vulkan frame failed after acquiring a swapchain image. Recreate the renderer.");
        if self.extent.width == 0 || self.extent.height == 0 {
            return Ok(());
        }
        let _guard = ctx.profiler.scope("vulkan.render_frame", "Render");
        self.elapsed_time += dt;

        // Mandato 11E §3–§10, §13–§14: Persistent Incremental RenderScene + Persistent LightScene + Cached Mesh Bounds!
        // Static frames: O(1) (~0.01 ms) — ZERO World.entities scans, ZERO light scans, ZERO AABB loops, ZERO sorts!
        // Dynamic frames (1%-10% dirty): O(dirty) in-place update + partial GPU SSBO upload!
        let extract_t0 = std::time::Instant::now();
        let (world_id, world_rev, entity_count, mat_rev, mesh_ver) = {
            let w = ctx.world.read();
            let m = ctx.materials.read();
            let r = ctx.asset_registry.read();
            (
                w.instance_id(),
                w.effective_scene_revision(),
                w.entities.len(),
                m.revision(),
                r.mesh_version(),
            )
        };
        let world_changed = self.scene_cache.synced_world_instance_id != world_id;
        let mesh_assets_changed = self.scene_cache.synced_mesh_version != mesh_ver;
        if mesh_assets_changed || world_changed {
            self.scene_cache.cached_mesh_bounds.clear();
        }
        let scene_unchanged = self.scene_cache.synced_world_revision == world_rev
            && self.scene_cache.synced_entity_count == entity_count
            && self.scene_cache.synced_material_revision == mat_rev
            && !world_changed
            && !mesh_assets_changed;

        self.scene_cache.dirty_gpu_slots.clear();

        if scene_unchanged {
            self.scene_cache.static_cache_hits += 1;
            self.scene_cache.last_dirty_entities = 0;
        } else {
            let (dirty_ids, removed_ids, force_full) = ctx.world.read().drain_render_journal();
            let can_incremental = !force_full
                && !world_changed
                && !mesh_assets_changed
                && removed_ids.is_empty()
                && self.scene_cache.synced_entity_count == entity_count
                && self.scene_cache.synced_material_revision == mat_rev
                && !dirty_ids.is_empty()
                && dirty_ids.len() * 4 < entity_count.max(1)
                && !self.scene_cache.cached_batches.is_empty();

            let mut incremental_ok = false;
            if can_incremental {
                let world = ctx.world.read();
                let mut structural_change = false;
                let mut touched = 0usize;
                for &eid in &dirty_ids {
                    let Some(ent) = world.get(eid) else {
                        structural_change = true;
                        break;
                    };
                    if ent.light.is_some() {
                        structural_change = true;
                        break;
                    }
                    let Some(&d_slot) = self.scene_cache.entity_to_draw_slot.get(&eid) else {
                        if ent.mesh.is_some() && raster_visible(&world, ent) {
                            structural_change = true;
                            break;
                        }
                        continue;
                    };
                    let item = &mut self.scene_cache.cached_draw_items[d_slot];
                    let cur_mat = ent.material.as_deref().unwrap_or("default");
                    if !raster_visible(&world, ent)
                        || ent.mesh.as_deref() != Some(item.mesh_name.as_str())
                        || cur_mat != item.mat_name.as_str()
                    {
                        structural_change = true;
                        break;
                    }
                    let model = world.world_matrix(eid);
                    let (local_center, local_radius) = self
                        .scene_cache
                        .cached_mesh_bounds
                        .get(&item.mesh_name)
                        .copied()
                        .unwrap_or((glam::Vec3::ZERO, 1.5));
                    let world_center = model.transform_point3(local_center);
                    let scale_max = ent.transform.scale.abs().max_element().max(1.0);
                    let world_radius = (local_radius * scale_max).max(1.5);
                    item.model = model;
                    item.world_center = world_center;
                    item.world_radius = world_radius;
                    if let Some(&g_slot) = self.scene_cache.entity_to_gpu_slot.get(&eid) {
                        let go = &mut self.scene_cache.cached_gpu_objects[g_slot];
                        go.model = model.to_cols_array_2d();
                        go.bound_sphere =
                            [world_center.x, world_center.y, world_center.z, world_radius];
                        self.scene_cache.dirty_gpu_slots.push(g_slot);
                    }
                    touched += 1;
                }
                if !structural_change {
                    incremental_ok = true;
                    self.scene_cache.synced_world_revision = world_rev;
                    self.scene_cache.gpu_scene_version =
                        self.scene_cache.gpu_scene_version.wrapping_add(1).max(1);
                    self.scene_cache.shadow_caster_version = self
                        .scene_cache
                        .shadow_caster_version
                        .wrapping_add(1)
                        .max(1);
                    self.scene_cache.incremental_updates += 1;
                    self.scene_cache.last_dirty_entities = touched;
                } else {
                    self.scene_cache.dirty_gpu_slots.clear();
                }
            }

            if !incremental_ok {
                // Single-pass full scene & light extraction using cached per-mesh local AABBs (Mandato 11E §3, §5, §14)
                let mut lights = super::scene_cache::PersistentLightScene::default();
                let mut material_uploads = Vec::new();
                let mut seen_meshes: std::collections::HashSet<String> =
                    std::collections::HashSet::with_capacity(32);
                self.scene_cache.cached_draw_items.clear();
                self.scene_cache.entity_to_draw_slot.clear();
                {
                    let world = ctx.world.read();
                    let mats = ctx.materials.read();
                    let registry = ctx.asset_registry.read();
                    self.scene_cache
                        .cached_draw_items
                        .reserve(world.entities.len());
                    self.scene_cache
                        .entity_to_draw_slot
                        .reserve(world.entities.len());
                    // Mandato 48 WS02: Sort entities deterministically by `EntityId` so draw-item slots
                    // and light extraction never vary with randomized per-process HashMap SipHash seeds!
                    let mut sorted_entities: Vec<_> = world.entities.values().collect();
                    sorted_entities.sort_unstable_by_key(|e| e.id);
                    for ent in sorted_entities {
                        if let Some(ref lc) = ent.light {
                            if lc.kind == engine_core::world::LightKind::Directional {
                                lights.has_any_directional = true;
                            } else if lc.kind == engine_core::world::LightKind::SkyLight {
                                lights.has_any_skylight = true;
                            }
                        }
                        if !raster_visible(&world, ent) {
                            continue;
                        }
                        if let Some(ref lc) = ent.light {
                            let model = world.world_matrix(ent.id);
                            let position = model.w_axis.truncate();
                            let fwd = model.transform_vector3(-glam::Vec3::Z).normalize_or_zero();
                            let ev = crate::physical_lighting::evaluate_light_component(lc);
                            let phys_offset = if ev.physical_mode { 10.0 } else { 0.0 };
                            let gpu_col = if ev.physical_mode {
                                ev.linear_color
                            } else {
                                ev.srgb_color
                            };
                            match lc.kind {
                                engine_core::world::LightKind::Directional => {
                                    lights.found_active_directional = true;
                                    let sdir = (-fwd).normalize_or_zero();
                                    if sdir.length_squared() > 0.01 {
                                        lights.sun_direction = sdir;
                                    }
                                    lights.sun_color = ev.srgb_color;
                                    lights.sun_intensity = ev.intensity;
                                    lights.sun_cast_shadows = lc.cast_shadows;
                                }
                                engine_core::world::LightKind::SkyLight => {
                                    lights.found_active_skylight = true;
                                    lights.sky_color = ev.srgb_color;
                                    lights.gi_intensity = ev.intensity;
                                }
                                engine_core::world::LightKind::Point => {
                                    lights.gi_points.push(crate::gi::PointLight {
                                        position,
                                        color: ev.srgb_color,
                                        intensity: ev.indirect_intensity,
                                        radius: lc.radius,
                                    });
                                    lights.local_lights.push(
                                        super::scene_cache::PersistentLightEntry {
                                            pos: position,
                                            radius: lc.radius,
                                            color: gpu_col,
                                            intensity: ev.intensity,
                                            forward: fwd,
                                            light_type: 0.0 + phys_offset,
                                            spot_rect: [ev.source_radius, 0.0, 0.0, 0.0],
                                            cast_shadows: lc.cast_shadows,
                                        },
                                    );
                                }
                                engine_core::world::LightKind::Spot => {
                                    lights.gi_points.push(crate::gi::PointLight {
                                        position,
                                        color: ev.srgb_color,
                                        intensity: ev.indirect_intensity * 0.7,
                                        radius: lc.radius,
                                    });
                                    let [inner_c, outer_c] = if ev.physical_mode {
                                        crate::physical_lighting::physical_spot_cosines(
                                            lc.inner_cone_deg,
                                            lc.outer_cone_deg,
                                        )
                                    } else {
                                        [
                                            lc.inner_cone_deg.clamp(1.0, 85.0).to_radians().cos(),
                                            lc.outer_cone_deg
                                                .max(lc.inner_cone_deg + 1.0)
                                                .clamp(2.0, 89.0)
                                                .to_radians()
                                                .cos(),
                                        ]
                                    };
                                    lights.local_lights.push(
                                        super::scene_cache::PersistentLightEntry {
                                            pos: position,
                                            radius: lc.radius,
                                            color: gpu_col,
                                            intensity: ev.intensity,
                                            forward: fwd,
                                            light_type: 1.0 + phys_offset,
                                            spot_rect: [
                                                inner_c,
                                                outer_c,
                                                lc.outer_cone_deg,
                                                ev.source_radius,
                                            ],
                                            cast_shadows: lc.cast_shadows,
                                        },
                                    );
                                }
                                engine_core::world::LightKind::Rect => {
                                    lights.gi_points.push(crate::gi::PointLight {
                                        position,
                                        color: ev.srgb_color,
                                        intensity: ev.indirect_intensity * 0.8,
                                        radius: lc.radius,
                                    });
                                    lights.local_lights.push(
                                        super::scene_cache::PersistentLightEntry {
                                            pos: position,
                                            radius: lc.radius,
                                            color: gpu_col,
                                            intensity: ev.intensity,
                                            forward: fwd,
                                            light_type: 2.0 + phys_offset,
                                            spot_rect: [
                                                ev.source_radius,
                                                if lc.two_sided { 1.0 } else { 0.0 },
                                                lc.rect_width.max(0.1),
                                                lc.rect_height.max(0.1),
                                            ],
                                            cast_shadows: lc.cast_shadows,
                                        },
                                    );
                                }
                                engine_core::world::LightKind::Disk => {
                                    lights.gi_points.push(crate::gi::PointLight {
                                        position,
                                        color: ev.srgb_color,
                                        intensity: ev.indirect_intensity * 0.8,
                                        radius: lc.radius,
                                    });
                                    lights.local_lights.push(
                                        super::scene_cache::PersistentLightEntry {
                                            pos: position,
                                            radius: lc.radius,
                                            color: gpu_col,
                                            intensity: ev.intensity,
                                            forward: fwd,
                                            light_type: 3.0 + phys_offset,
                                            spot_rect: [
                                                ev.source_radius,
                                                if lc.two_sided { 1.0 } else { 0.0 },
                                                ev.source_radius * 2.0,
                                                ev.source_radius * 2.0,
                                            ],
                                            cast_shadows: lc.cast_shadows,
                                        },
                                    );
                                }
                                engine_core::world::LightKind::Sphere => {
                                    lights.gi_points.push(crate::gi::PointLight {
                                        position,
                                        color: ev.srgb_color,
                                        intensity: ev.indirect_intensity,
                                        radius: lc.radius,
                                    });
                                    lights.local_lights.push(
                                        super::scene_cache::PersistentLightEntry {
                                            pos: position,
                                            radius: lc.radius,
                                            color: gpu_col,
                                            intensity: ev.intensity,
                                            forward: fwd,
                                            light_type: 4.0 + phys_offset,
                                            spot_rect: [
                                                ev.source_radius,
                                                0.0,
                                                ev.source_radius,
                                                0.0,
                                            ],
                                            cast_shadows: lc.cast_shadows,
                                        },
                                    );
                                }
                                engine_core::world::LightKind::Tube => {
                                    lights.gi_points.push(crate::gi::PointLight {
                                        position,
                                        color: ev.srgb_color,
                                        intensity: ev.indirect_intensity,
                                        radius: lc.radius,
                                    });
                                    let right =
                                        model.transform_vector3(glam::Vec3::X).normalize_or_zero();
                                    lights.local_lights.push(
                                        super::scene_cache::PersistentLightEntry {
                                            pos: position,
                                            radius: lc.radius,
                                            color: gpu_col,
                                            intensity: ev.intensity,
                                            forward: if right.length_squared() > 0.01 {
                                                right
                                            } else {
                                                glam::Vec3::X
                                            },
                                            light_type: 5.0 + phys_offset,
                                            spot_rect: [
                                                ev.source_radius,
                                                0.0,
                                                lc.tube_length.max(0.1),
                                                ev.source_radius,
                                            ],
                                            cast_shadows: lc.cast_shadows,
                                        },
                                    );
                                }
                            }
                        }
                        if let Some(mesh_name) = &ent.mesh {
                            // Compute local AABB ONCE per unique mesh name (eliminates 10M+ vertex iterations!)
                            let bounds = if let Some(&b) =
                                self.scene_cache.cached_mesh_bounds.get(mesh_name)
                            {
                                b
                            } else if let Some(md) = registry.peek_mesh_by_name(mesh_name) {
                                let aabb = md.aabb();
                                let mut radius = aabb.extents().length();
                                // Conservative AABB envelope for GPU-skinned & morph-target deformable meshes:
                                // prevents false frustum/Hi-Z/shadow culling when bones or morph weights deform vertices!
                                if !md.morph_targets.is_empty() {
                                    let max_morph = md
                                        .morph_targets
                                        .iter()
                                        .flat_map(|mt| mt.position_deltas.iter())
                                        .map(|d| glam::Vec3::from_array(*d).length())
                                        .fold(0.0_f32, f32::max);
                                    radius += max_morph;
                                }
                                if !md.skin_weights.is_empty() {
                                    radius = radius * 1.75 + 0.50;
                                }
                                let b = (aabb.center(), radius);
                                self.scene_cache
                                    .cached_mesh_bounds
                                    .insert(mesh_name.clone(), b);
                                b
                            } else {
                                continue;
                            };
                            seen_meshes.insert(mesh_name.clone());
                            let mat_name = ent.material.as_deref().unwrap_or("default");
                            let mat = mats.get(mat_name).or_else(|| mats.get("default"));
                            if let Some(item) =
                                self.scene_cache.pending_material_maps.remove(mat_name)
                            {
                                material_uploads.push(item);
                            } else if let Some(m) = mat {
                                let has_any_tex = m.albedo_texture.is_some()
                                    || m.normal_texture.is_some()
                                    || m.metallic_roughness_texture.is_some()
                                    || m.emissive_texture.is_some();
                                if has_any_tex
                                    && !self.material_textures.contains_key(mat_name)
                                    && !self
                                        .scene_cache
                                        .resolved_missing_material_maps
                                        .contains(mat_name)
                                    && !material_uploads.iter().any(|u| u.0 == mat_name)
                                {
                                    material_uploads.extend(
                                        crate::vulkan_renderer::material_pbr_batch(
                                            std::iter::once(m),
                                        ),
                                    );
                                }
                            }
                            let (color, pbr_params, emissive_flags, alpha_params, translucent) =
                                match mat {
                                    Some(m) => {
                                        let sem = crate::unified_scene::CanonicalMaterialSemantic::from_material(m);
                                        let sm = sem.shading_model_code as f32;
                                        let col = [
                                            m.base_color[0],
                                            m.base_color[1],
                                            m.base_color[2],
                                            m.opacity,
                                        ];
                                        let masked = m.blend_mode == MaterialBlendMode::Masked;
                                        let trans = !masked
                                            && (m.opacity < 0.98
                                                || sem.transmission > 0.05
                                                || matches!(
                                                    m.blend_mode,
                                                    MaterialBlendMode::Translucent
                                                        | MaterialBlendMode::Additive
                                                ));
                                        let alpha_params = [
                                            m.alpha_cutoff.clamp(0.0, 1.0),
                                            u32::from(masked) as f32,
                                            u32::from(m.linear_color_factors) as f32,
                                            sem.raster_tex_skip_flags as f32,
                                        ];
                                        (
                                            col,
                                            [
                                                m.metallic,
                                                sem.effective_roughness,
                                                m.emissive_strength,
                                                m.ambient_occlusion,
                                            ],
                                            [m.emissive[0], m.emissive[1], m.emissive[2], sm],
                                            alpha_params,
                                            trans,
                                        )
                                    }
                                    None => (
                                        [0.75, 0.75, 0.75, 1.0],
                                        [0.0, 0.5, 0.0, 1.0],
                                        [0.0; 4],
                                        [0.0, 0.0, 0.0, 14.0],
                                        false,
                                    ),
                                };
                            let model = world.world_matrix(ent.id);
                            let world_center = model.transform_point3(bounds.0);
                            let scale_max = ent.transform.scale.abs().max_element().max(1.0);
                            let world_radius = (bounds.1 * scale_max).max(1.5);
                            let d_slot = self.scene_cache.cached_draw_items.len();
                            self.scene_cache.entity_to_draw_slot.insert(ent.id, d_slot);
                            let cast_shadows = !ent.tags.iter().any(|t| t == "NoShadow");
                            self.scene_cache.cached_draw_items.push(
                                super::scene_cache::PersistentDrawItem {
                                    entity_id: ent.id,
                                    mesh_name: mesh_name.clone(),
                                    mat_name: mat_name.to_string(),
                                    model,
                                    color,
                                    pbr_params,
                                    emissive_flags,
                                    alpha_params,
                                    world_center,
                                    world_radius,
                                    translucent,
                                    cast_shadows,
                                },
                            );
                        }
                    }
                }
                if !material_uploads.is_empty() {
                    let root = self.scene_cache.material_project_root.clone();
                    if let Err(error) = self.load_material_pbr_maps_batch_with_project_root(
                        &material_uploads,
                        root.as_deref(),
                    ) {
                        for item in material_uploads {
                            self.scene_cache
                                .pending_material_maps
                                .insert(item.0.clone(), item);
                        }
                        return Err(error);
                    }
                }
                // Sync native residency after registry changes. Outstanding submissions can
                // still reference the old buffers and keep them alive through the retirement queue.
                if mesh_assets_changed || world_changed {
                    let registry = ctx.asset_registry.read();
                    let removed: Vec<_> = self
                        .mesh_cache
                        .keys()
                        .filter(|name| !registry.contains_mesh(name))
                        .cloned()
                        .collect();
                    for name in removed {
                        self.invalidate_mesh(&name);
                    }
                }
                // Snapshot the unique payloads before starting uploads so Vulkan queue work
                // never holds the registry lock.
                let meshes: Vec<_> = {
                    let registry = ctx.asset_registry.read();
                    seen_meshes
                        .into_iter()
                        .filter_map(|name| {
                            registry.peek_mesh_by_name(&name).map(|data| (name, data))
                        })
                        .collect()
                };
                for (name, data) in meshes {
                    self.ensure_mesh_uploaded(&name, &data)?;
                }
                self.scene_cache.cached_lights = lights;
                self.scene_cache.synced_world_instance_id = world_id;
                self.scene_cache.synced_world_revision = world_rev;
                self.scene_cache.synced_entity_count = entity_count;
                self.scene_cache.synced_material_revision = mat_rev;
                self.scene_cache.synced_mesh_version = mesh_ver;
                self.scene_cache.synced_mesh_cache_len = self.mesh_cache.len();
                self.scene_cache.full_rebuilds += 1;
                self.scene_cache.last_dirty_entities = entity_count;
                self.scene_cache.shadow_caster_version = self
                    .scene_cache
                    .shadow_caster_version
                    .wrapping_add(1)
                    .max(1);
                self.scene_cache.batches_dirty = true;
            }
        }
        self.scene_cache.last_world_extract_ms = extract_t0.elapsed().as_secs_f64() * 1000.0;

        // Preserve the light upload buffers across frames, including VFX emissions.
        use crate::area_lights::{CullLightInput, GpuLightRecord};
        let cached_lights = &self.scene_cache.cached_lights;
        self.light_cull_inputs.clear();
        self.light_cull_inputs
            .extend(
                cached_lights
                    .local_lights
                    .iter()
                    .map(|light| CullLightInput {
                        record: GpuLightRecord {
                            pos_radius: [light.pos.x, light.pos.y, light.pos.z, light.radius],
                            color_intensity: [
                                light.color[0],
                                light.color[1],
                                light.color[2],
                                light.intensity,
                            ],
                            dir_type: [
                                light.forward.x,
                                light.forward.y,
                                light.forward.z,
                                light.light_type,
                            ],
                            shape_params: light.spot_rect,
                        },
                        layer_mask: u32::MAX,
                        cast_shadows: light.cast_shadows,
                    }),
            );
        self.gi.point_lights.clear();
        self.gi
            .point_lights
            .extend_from_slice(&cached_lights.gi_points);
        self.gi
            .point_lights
            .extend_from_slice(&self.vfx_dynamic_lights);
        self.light_cull_inputs
            .extend(self.vfx_dynamic_lights.iter().map(|light| CullLightInput {
                record: GpuLightRecord {
                    pos_radius: [
                        light.position.x,
                        light.position.y,
                        light.position.z,
                        light.radius,
                    ],
                    color_intensity: [
                        light.color[0],
                        light.color[1],
                        light.color[2],
                        light.intensity,
                    ],
                    dir_type: [0.0, -1.0, 0.0, 0.0],
                    shape_params: [1.0, 0.0, 0.0, 0.0],
                },
                layer_mask: u32::MAX,
                cast_shadows: false,
            }));
        let environment = cached_lights.environment(&self.settings);
        let sun_cast_shadows = environment.sun_cast_shadows;

        // Update Dynamic 6-Axis Global Illumination probes ONLY when consumed by the active raster sky path!
        // Mandato 48 WS02: Skip CPU probe ray-tracing when RTX mode or loaded HDRI SH9 irradiance supersedes `ambient_cube`.
        let need_cpu_ambient_cube = self.settings.gi_enabled
            && !(self.raster_env.loaded && self.settings.raster_hdri_enabled)
            && !(self.rt_hw_enabled
                && self.settings.rtx_production_mode
                    != super::rtx_production::RtxProductionMode::Raster);
        if need_cpu_ambient_cube {
            let _scope = ctx.profiler.scope("vulkan.gi_probes", "Render");
            self.gi.update_probes_with_world(
                ctx,
                camera.target,
                environment.sun_direction,
                glam::Vec3::from_array(environment.sun_color),
                environment.sun_intensity,
                glam::Vec3::from_array(environment.sky_color),
                glam::Vec3::from_array(self.settings.ground_bounce_color),
                self.settings.gi_bounce_strength,
                self.settings.gi_quality,
            );
        }

        let cam_pos = camera.position;

        // Adapt editor and existing runtime egui meshes into the shared compact GPU format.
        // Retained native paint already owns these slices, so it bypasses this step.
        self.ui_scratch_vertices.clear();
        self.ui_scratch_indices.clear();
        self.ui_scratch_draws.clear();
        if let UiFrame::Egui(primitives) = &ui {
            for primitive in *primitives {
                let egui::epaint::Primitive::Mesh(mesh) = &primitive.primitive else {
                    continue;
                };
                if mesh.vertices.is_empty() || mesh.indices.is_empty() {
                    continue;
                }
                let clip = primitive.clip_rect;
                self.ui_scratch_draws.push(UiDraw {
                    clip: [clip.min.x, clip.min.y, clip.max.x, clip.max.y],
                    texture: mesh.texture_id,
                    index_count: mesh.indices.len() as u32,
                    first_index: self.ui_scratch_indices.len() as u32,
                    vertex_offset: self.ui_scratch_vertices.len() as i32,
                });
                self.ui_scratch_vertices
                    .extend(mesh.vertices.iter().map(|vertex| UiVertex {
                        pos: [vertex.pos.x, vertex.pos.y],
                        uv: [vertex.uv.x, vertex.uv.y],
                        color: vertex.color.to_array(),
                    }));
                self.ui_scratch_indices.extend_from_slice(&mesh.indices);
            }
        }
        unsafe {
            let active_fif = self.active_frames_in_flight.max(1).min(self.frames.len());
            let slot = self.current_frame % active_fif;
            let in_flight_fence = self.frames[slot].in_flight;
            let image_available_sem = self.frames[slot].image_available;
            let cmd = self.frames[slot].command_buffer;
            let query_base = self.frames[slot].query_base;

            let fence_t0 = std::time::Instant::now();
            self.device
                .wait_for_fences(&[in_flight_fence], true, u64::MAX)?;
            let mut fence_wait_ms = fence_t0.elapsed().as_secs_f64() * 1000.0;
            if let Some(readback) = self.frames[slot].screenshot.take() {
                self.finish_screenshot(readback, Ok(()));
            }
            if !self.pending_skin_meshes.is_empty() {
                self.shadow_cache.invalidate_all();
                for sk_name in self.pending_skin_meshes.iter() {
                    self.scene_cache.cached_mesh_bounds.remove(sk_name);
                }
                if let Some(lp) = self.live_compute_passes.as_mut() {
                    lp.last_hiz_valid = false;
                }
            }
            if !scene_unchanged {
                if let Some(lp) = self.live_compute_passes.as_mut() {
                    lp.last_hiz_valid = false;
                }
            }
            let pose_frame = self.frame_counter;
            self.apply_skin_vertex_updates(slot)?;
            self.apply_skin_uniform(slot)?;

            let completed_frame = self.frames[slot].submission_frame;
            let mut completed_gpu_ms = None;
            self.last_raster_pass_ms = None;
            self.last_shadow_atlas_status = if !self.profile_gpu_passes || completed_frame == 0 {
                "NOT_APPLICABLE"
            } else {
                "INVALID_MEASUREMENT"
            };
            self.last_gpu_frame_ms = 0.0;
            self.last_raster_resolve_ms = 0.0;
            self.last_ui_gpu_ms = 0.0;
            if completed_frame != 0 && self.timestamp_period_ns > 0.0 {
                self.last_compute_skinning_gpu_ms = None;
                if self.frames[slot].compute_skinning_dispatched {
                    let mut timestamps = [0u64; 2];
                    if self
                        .device
                        .get_query_pool_results(
                            self.timestamp_query_pool,
                            query_base + super::COMPUTE_SKINNING_TIMESTAMP,
                            &mut timestamps,
                            vk::QueryResultFlags::TYPE_64,
                        )
                        .is_ok()
                    {
                        self.last_compute_skinning_gpu_ms = Some(
                            timestamps[1].saturating_sub(timestamps[0]) as f64
                                * self.timestamp_period_ns as f64
                                / 1_000_000.0,
                        );
                    }
                }
                let mut ts = [0u64; 3];
                if self
                    .device
                    .get_query_pool_results(
                        self.timestamp_query_pool,
                        query_base,
                        &mut ts,
                        vk::QueryResultFlags::TYPE_64,
                    )
                    .is_ok()
                {
                    let ns_per_tick = self.timestamp_period_ns as f64;
                    self.last_gpu_frame_ms =
                        (ts[2].saturating_sub(ts[0]) as f64 * ns_per_tick) / 1_000_000.0
                            + self.last_rtx_gpu_ms;
                    completed_gpu_ms = Some(self.last_gpu_frame_ms);
                    self.last_ui_gpu_ms =
                        (ts[2].saturating_sub(ts[1]) as f64 * ns_per_tick) / 1_000_000.0;
                    if self.profile_gpu_passes {
                        let mut boundaries = [0u64; 5];
                        if self
                            .device
                            .get_query_pool_results(
                                self.timestamp_query_pool,
                                query_base + 3,
                                &mut boundaries,
                                vk::QueryResultFlags::TYPE_64,
                            )
                            .is_ok()
                        {
                            let ticks = [
                                ts[0],
                                boundaries[0],
                                boundaries[1],
                                boundaries[2],
                                boundaries[3],
                                boundaries[4],
                            ];
                            self.last_raster_resolve_ms =
                                ts[1].saturating_sub(boundaries[4]) as f64 * ns_per_tick
                                    / 1_000_000.0;
                            self.last_shadow_atlas_status = match self.shadow_status_by_slot[slot] {
                                "EXECUTED" if boundaries[1] <= boundaries[0] => "INVALID_MEASUREMENT",
                                state => state,
                            };
                            self.last_raster_pass_ms = Some(std::array::from_fn(|i| {
                                ticks[i + 1].saturating_sub(ticks[i]) as f64 * ns_per_tick
                                    / 1_000_000.0
                            }));
                        }
                    }
                }
            }
            self.frame_counter = self.frame_counter.wrapping_add(1);
            self.staging_ring.poll_completed(&self.device);
            self.mem_mgr.drain_deferred(&self.device, completed_frame);
            self.retired_compute_skins
                .retain(|(retire, _)| completed_frame < *retire);
            self.upload_scheduler.poll_completions(self.frame_counter);
            ctx.profiler
                .add_upload_wait_ms(self.staging_ring.last_wait_ms);
            // A signaled graphics fence proves completion of earlier work on the same queue.
            // Acquire retries can advance frame_counter without submitting any work.
            self.deferred_ui_textures.retain(|(retire_at, old_tex)| {
                if completed_frame >= *retire_at {
                    let _ = self
                        .device
                        .free_descriptor_sets(self.ui_desc_pool, &[old_tex.descriptor_set]);
                    self.device.destroy_image_view(old_tex.view, None);
                    self.device.destroy_image(old_tex.image, None);
                    self.device.free_memory(old_tex.memory, None);
                    return false;
                }
                true
            });
            let mem_stats = self.mem_mgr.stats();
            ctx.profiler.set_gpu_stats(
                self.last_gpu_frame_ms,
                mem_stats.allocated_bytes,
                mem_stats.device_local_bytes,
            );
            ctx.profiler.set_ui_gpu_ms(self.last_ui_gpu_ms);
            if let Some(times) = self.last_raster_pass_ms {
                ctx.profiler
                    .set_raster_pass_ms(times, self.last_raster_resolve_ms);
            }

            let mut particle_index_count = 0u32;
            if let Some(pm) = niagara_mesh.filter(|_| self.settings.raster_detail.particles) {
                if !pm.vertices.is_empty() && !pm.indices.is_empty() {
                    let pvb_bytes = bytemuck::cast_slice(&pm.vertices);
                    let pib_bytes = bytemuck::cast_slice(&pm.indices);
                    self.frames[slot].particle_vb.upload(
                        &self.instance,
                        self.physical_device,
                        &self.device,
                        pvb_bytes,
                    )?;
                    self.frames[slot].particle_ib.upload(
                        &self.instance,
                        self.physical_device,
                        &self.device,
                        pib_bytes,
                    )?;
                    particle_index_count = pm.indices.len() as u32;
                }
            }
            let mut particle_add_index_count = 0u32;
            if let Some(am) = self
                .vfx_additive_mesh
                .as_ref()
                .filter(|_| self.settings.raster_detail.particles)
            {
                if !am.vertices.is_empty() && !am.indices.is_empty() {
                    let avb_bytes = bytemuck::cast_slice(&am.vertices);
                    let aib_bytes = bytemuck::cast_slice(&am.indices);
                    self.frames[slot].particle_add_vb.upload(
                        &self.instance,
                        self.physical_device,
                        &self.device,
                        avb_bytes,
                    )?;
                    self.frames[slot].particle_add_ib.upload(
                        &self.instance,
                        self.physical_device,
                        &self.device,
                        aib_bytes,
                    )?;
                    particle_add_index_count = am.indices.len() as u32;
                }
            }

            let (ui_vertices, ui_indices, ui_revision) = match &ui {
                UiFrame::Egui(_) => (
                    &self.ui_scratch_vertices[..],
                    &self.ui_scratch_indices[..],
                    None,
                ),
                UiFrame::Retained { paint, .. } => {
                    (paint.vertices(), paint.indices(), paint.geometry_revision())
                }
            };
            let has_ui_geometry = !ui_vertices.is_empty() && !ui_indices.is_empty();
            if has_ui_geometry {
                let frame = &mut self.frames[slot];
                let vertices = bytemuck::cast_slice(ui_vertices);
                let indices = bytemuck::cast_slice(ui_indices);
                let total_bytes = vertices.len() + indices.len();
                let mut upload = UiGeometryUpload {
                    bytes_avoided: total_bytes,
                    ..Default::default()
                };
                if ui_revision.is_none() || ui_revision != frame.ui_geometry_revision {
                    // This slot's fence has signaled. Other slots never use these buffers.
                    // Clear the stamp before either operation so a partial failure cannot hit it.
                    frame.ui_geometry_revision = None;
                    let _upload_scope = ctx.profiler.scope("vulkan.ui_geometry_upload", "Render");
                    let vertex_delta = frame.ui_vb.upload_delta(
                        &self.instance,
                        self.physical_device,
                        &self.device,
                        &mut frame.ui_vertex_shadow,
                        vertices,
                    )?;
                    let index_delta = frame.ui_ib.upload_delta(
                        &self.instance,
                        self.physical_device,
                        &self.device,
                        &mut frame.ui_index_shadow,
                        indices,
                    )?;
                    frame.ui_geometry_revision = ui_revision;
                    upload = UiGeometryUpload {
                        vertex_bytes: vertex_delta.bytes,
                        index_bytes: index_delta.bytes,
                        bytes_avoided: total_bytes - vertex_delta.bytes - index_delta.bytes,
                        copies: vertex_delta.copies + index_delta.copies,
                        allocations: usize::from(vertex_delta.allocation)
                            + usize::from(index_delta.allocation),
                    };
                }
                ctx.profiler.record_ui_geometry_upload(upload);
            }

            use crate::view_mode::{RasterAa, RasterTemporalDebug};
            let ssr_diagnostic =
                !self.prerendered_mode && self.settings.view_mode == ViewportMode::SsrConfidence;
            let requested_rtx = !ssr_diagnostic
                && self.rt_hw_enabled
                && self.settings.rtx_production_mode
                    != super::rtx_production::RtxProductionMode::Raster;
            let dynamic_rtx = self.uses_rtx_dynamic_geometry();
            let rtx_fallback = if requested_rtx {
                let world = ctx.world.read();
                world
                    .entities
                    .values()
                    .filter(|entity| entity.active)
                    .filter_map(|entity| {
                        let name = entity.mesh.as_deref()?;
                        let skin = self.mesh_cache.get(name)?.skin.as_ref()?;
                        let posed = skin.gpu_active || !skin.latest.is_empty();
                        (posed
                            && (!dynamic_rtx || !skin.gpu_active)
                            && super::rtx_production::live_hierarchical_world_matrix(
                                &world, entity.id,
                            )
                            .1)
                            .then_some(name)
                    })
                    .min()
                    .map(|name| {
                        if dynamic_rtx {
                            format!("{name}: CPU-deformed pose has no RTX geometry stream")
                        } else {
                            format!("{name}: dynamic RTX geometry is disabled")
                        }
                    })
            } else {
                None
            };
            if self.viewport_rtx_fallback != rtx_fallback {
                self.reset_rtx_temporal_history();
                if let Some(reason) = &rtx_fallback {
                    ctx.logger
                        .warn("RTX", &format!("Viewport using Raster: {reason}"));
                }
                self.viewport_rtx_fallback = rtx_fallback;
            }
            let render_rtx = requested_rtx && self.viewport_rtx_fallback.is_none();
            let raster_3d = !self.prerendered_mode && !render_rtx;
            let aa = if raster_3d && !ssr_diagnostic {
                if self.settings.raster_temporal_debug == RasterTemporalDebug::Off {
                    self.settings.raster_aa
                } else {
                    RasterAa::Taa
                }
            } else {
                RasterAa::Native
            };
            let scale = if raster_3d && !ssr_diagnostic {
                self.raster_adaptation.resolution(
                    self.settings.render_scale,
                    self.settings.raster_target_fps,
                    completed_gpu_ms,
                )
            } else {
                1.0
            };
            let needs_resolve = raster_3d || ssr_diagnostic;
            if needs_resolve && self.raster_resolve.is_none() && self.raster_resolve_error.is_none()
            {
                match super::raster_resolve::RasterResolve::new(
                    &self.instance,
                    self.physical_device,
                    &self.device,
                    self.swapchain_format,
                    self.extent,
                    &self.swapchain_views,
                    self.pipeline_cache,
                    self.scene_desc_layout,
                    self.gpu_driven_pass.as_ref().map(|p| p.graphics_desc_layout),
                    self.scene_ubo.buffer,
                ) {
                    Ok(resolve) => self.raster_resolve = Some(resolve),
                    Err(error) => {
                        eprintln!("Raster AA unavailable: {error:#}");
                        self.raster_resolve_error = Some(format!("{error:#}"));
                    }
                }
            }
            let resolve_enabled = needs_resolve && self.raster_resolve.is_some();
            let scale = if resolve_enabled { scale } else { 1.0 };
            #[cfg(all(windows, target_pointer_width = "64"))]
            let xess_active_extent = if resolve_enabled
                && aa == RasterAa::Taa
                && !ssr_diagnostic
                && self.settings.view_mode == ViewportMode::Lit
                && viewport_rect.is_none()
            {
                if let Some(xess) = self.xess_upscaler.as_mut() {
                    let q = xess.quality;
                    match xess.ensure_initialized(
                        &self.instance,
                        self.physical_device,
                        self.extent,
                        q,
                        self.pipeline_cache,
                    ) {
                        Ok(req_in) => Some(req_in),
                        Err(e) => {
                            eprintln!("[XeSS Init Warning] Disabling XeSS, using DragonTemporal: {e:#}");
                            self.xess_upscaler = None;
                            None
                        }
                    }
                } else {
                    None
                }
            } else {
                None
            };
            #[cfg(not(all(windows, target_pointer_width = "64")))]
            let xess_active_extent: Option<vk::Extent2D> = None;

            let internal = xess_active_extent.unwrap_or(vk::Extent2D {
                width: ((self.extent.width as f32 * scale).round() as u32).max(1),
                height: ((self.extent.height as f32 * scale).round() as u32).max(1),
            });
            self.raster_internal_extent = internal;
            if !resolve_enabled {
                if let Some(resolve) = self.raster_resolve.as_mut() {
                    resolve.previous = None;
                    resolve.sequence = 0;
                    resolve.stats = Default::default();
                }
            }
            let acquire_t0 = std::time::Instant::now();
            let (image_index, acquire_suboptimal) = if let Some(ref scl) = self.swapchain_loader {
                match scl.acquire_next_image(
                    self.swapchain,
                    u64::MAX,
                    image_available_sem,
                    vk::Fence::null(),
                ) {
                    Ok(v) => v,
                    Err(vk::Result::ERROR_OUT_OF_DATE_KHR) => {
                        return self.resize(self.extent.width, self.extent.height);
                    }
                    Err(e) => return Err(e.into()),
                }
            } else {
                ((self.current_frame % self.swapchain_images.len().max(1)) as u32, false)
            };
            self.frame_recovery_required = self.swapchain_loader.is_some();
            let acquire_wait_ms = acquire_t0.elapsed().as_secs_f64() * 1000.0;

            let img_idx = image_index as usize;
            if img_idx < self.images_in_flight.len() {
                let prev_fence = self.images_in_flight[img_idx];
                if prev_fence != vk::Fence::null() && prev_fence != in_flight_fence {
                    let t_img = std::time::Instant::now();
                    self.device.wait_for_fences(&[prev_fence], true, u64::MAX)?;
                    fence_wait_ms += t_img.elapsed().as_secs_f64() * 1000.0;
                }
            }

            let [vp_x, vp_y, vp_w, vp_h] = viewport_rect.unwrap_or([
                0.0,
                0.0,
                self.extent.width as f32,
                self.extent.height as f32,
            ]);
            let vp_w = vp_w.max(1.0);
            let vp_h = vp_h.max(1.0);
            let aspect = vp_w / vp_h;
            let output_viewport = [vp_x, vp_y, vp_w, vp_h];
            let sx = internal.width as f32 / self.extent.width as f32;
            let sy = internal.height as f32 / self.extent.height as f32;
            let (vp_x, vp_y, vp_w, vp_h) = (vp_x * sx, vp_y * sy, vp_w * sx, vp_h * sy);
            let mut raster_camera = camera.clone();
            let cap = self.settings.raster_detail.draw_distance;
            if raster_3d && cap > raster_camera.near {
                raster_camera.far = raster_camera.far.min(cap);
            }
            let stable_view_proj =
                raster_camera.projection_matrix_vulkan(aspect) * camera.view_matrix();
            let lod_distance_scale = (camera.fov_degrees / 60.0).clamp(0.4, 2.0)
                * self.settings.raster_detail.lod_bias.clamp(-2.0, 2.0).exp2();
            let shadow_quality = self
                .settings
                .raster_detail
                .shadow_quality
                .unwrap_or(self.settings.gi_quality);
            #[cfg(all(windows, target_pointer_width = "64"))]
            let xess_jitter_xy = match (self.raster_resolve.as_ref(), xess_active_extent) {
                (Some(resolve), Some(_)) => {
                    Some(super::xess_probe::halton_jitter_offset(resolve.sequence, 32))
                }
                _ => None,
            };
            let view_proj = match self.raster_resolve.as_ref() {
                Some(resolve) if resolve_enabled && aa == RasterAa::Taa => {
                    #[cfg(all(windows, target_pointer_width = "64"))]
                    if let Some([jx, jy]) = xess_jitter_xy {
                        super::raster_resolve::jitter_with_offset(stable_view_proj, jx, jy, vp_w, vp_h)
                    } else {
                        super::raster_resolve::jitter(stable_view_proj, resolve.sequence, vp_w, vp_h)
                    }
                    #[cfg(not(all(windows, target_pointer_width = "64")))]
                    {
                        super::raster_resolve::jitter(stable_view_proj, resolve.sequence, vp_w, vp_h)
                    }
                }
                _ => stable_view_proj,
            };
            let gi_cube = self.gi.sample_cube(camera.target);
            let gi_up = gi_cube.pos_y;
            let gi_down = gi_cube.neg_y;

            let mut point_pos_rad = [[0.0_f32; 4]; 32];
            let mut point_col_int = [[0.0_f32; 4]; 32];
            let mut point_dir_type = [[0.0_f32; 4]; 32];
            let mut point_spot_rect = [[0.0_f32; 4]; 32];
            let mut local_shadow_vp_mat = [Mat4::IDENTITY; 3];
            let mut local_shadow_idx = [-1.0_f32, -1.0, -1.0, 0.0];
            // Mandato 44 WS04: Per-tile Dual-Paraboloid radius (+R = front +Z hemi, -R = back -Z hemi, 0 = standard matrix)
            let mut tile_dp_radius = [0.0_f32; 4];
            let mut tile_dp_light_pos = [glam::Vec3::ZERO; 4];
            let max_local_shadows: usize = match shadow_quality {
                crate::gi::GiQuality::Low => 1,
                crate::gi::GiQuality::Medium => 2,
                crate::gi::GiQuality::High | crate::gi::GiQuality::Ultra => 3,
            };
            let mut local_shadow_count = 0usize;

            let mut overflow_clustered_lights: Vec<super::clustered_lighting_pass::ClusteredLightPod> =
                Vec::new();
            let pl_count = if !self.light_cull_inputs.is_empty() {
                // Mandato 45 WS03: Frustum + distance + importance culling for up to 4,096 lights ->
                // top 32 shadowed UBO slots + up to 1,024 GPU Compute Tiled/Clustered SSBO lights!
                let frustum_planes_vec = extract_frustum_planes(stable_view_proj);
                let frustum_planes: [[f32; 4]; 6] = [
                    frustum_planes_vec[0].to_array(),
                    frustum_planes_vec[1].to_array(),
                    frustum_planes_vec[2].to_array(),
                    frustum_planes_vec[3].to_array(),
                    frustum_planes_vec[4].to_array(),
                    frustum_planes_vec[5].to_array(),
                ];
                self.light_culler.config.max_shadow_lights = max_local_shadows;
                self.light_culler.config.max_visible_lights =
                    super::clustered_lighting_pass::MAX_CLUSTERED_LIGHTS + 32;
                self.light_culler.cull_and_prioritize(
                    &self.light_cull_inputs,
                    camera.position,
                    &frustum_planes,
                    super::clustered_lighting_pass::MAX_CLUSTERED_LIGHTS + 32,
                );

                let cnt = self.light_culler.gpu_records.len().min(32);
                for (i, rec) in self.light_culler.gpu_records.iter().take(32).enumerate() {
                    point_pos_rad[i] = rec.pos_radius;
                    point_col_int[i] = rec.color_intensity;
                    point_dir_type[i] = rec.dir_type;
                    point_spot_rect[i] = rec.shape_params;
                }
                if self.light_culler.gpu_records.len() > 32 {
                    overflow_clustered_lights.extend(
                        self.light_culler
                            .gpu_records
                            .iter()
                            .skip(32)
                            .take(super::clustered_lighting_pass::MAX_CLUSTERED_LIGHTS)
                            .map(|rec| super::clustered_lighting_pass::ClusteredLightPod {
                                pos_radius: rec.pos_radius,
                                color_intensity: rec.color_intensity,
                                dir_type: rec.dir_type,
                                shape_params: rec.shape_params,
                            }),
                    );
                }

                // Mandato 44 WS04: True 360-degree Omnidirectional Dual-Paraboloid Point Light Shadows!
                // If the primary shadow-casting light is a Point/Sphere/Tube light and >= 2 local tiles are available,
                // allocate Tile 1 (+Z hemisphere) & Tile 2 (-Z hemisphere) for 100% camera-independent 360° shadows,
                // and leave Tile 3 available for a secondary Spot/Rect shadow caster!
                let mut omni_light_slot: Option<usize> = None;
                let mut next_tile = 0usize;
                if max_local_shadows >= 2 {
                    if let Some(&primary_i) = self.light_culler.shadow_caster_indices.iter().find(|&&idx| {
                        let lt = self.light_culler.gpu_records[idx].dir_type[3];
                        let bt = if lt >= 10.0 { lt - 10.0 } else { lt };
                        bt < 0.5 || bt > 3.5
                    }) {
                        let rec = &self.light_culler.gpu_records[primary_i];
                        let lpos = glam::Vec3::new(rec.pos_radius[0], rec.pos_radius[1], rec.pos_radius[2]);
                        let lrad = rec.pos_radius[3].max(2.0);
                        let light_space = Mat4::from_translation(-lpos);
                        local_shadow_vp_mat[0] = light_space;
                        local_shadow_vp_mat[1] = light_space;
                        local_shadow_idx[0] = primary_i as f32;
                        local_shadow_idx[1] = primary_i as f32;
                        tile_dp_radius[1] = lrad;
                        tile_dp_radius[2] = -lrad;
                        tile_dp_light_pos[1] = lpos;
                        tile_dp_light_pos[2] = lpos;
                        omni_light_slot = Some(primary_i);
                        next_tile = 2;
                    }
                }

                // Remaining shadow-casting lights (Spot / Rect / Disk, or Low-quality fallback) use perspective tiles.
                for &i in &self.light_culler.shadow_caster_indices {
                    if Some(i) == omni_light_slot || next_tile >= max_local_shadows {
                        continue;
                    }
                    let rec = &self.light_culler.gpu_records[i];
                    let lpos =
                        glam::Vec3::new(rec.pos_radius[0], rec.pos_radius[1], rec.pos_radius[2]);
                    let lrad = rec.pos_radius[3];
                    let lfwd = glam::Vec3::new(rec.dir_type[0], rec.dir_type[1], rec.dir_type[2]);
                    let ltype = rec.dir_type[3];
                    let base_type = if ltype >= 10.0 { ltype - 10.0 } else { ltype };
                    let aim_dir = if base_type < 0.5 || base_type > 3.5 {
                        glam::Vec3::NEG_Y
                    } else {
                        let d = lfwd.normalize_or_zero();
                        if d.length_squared() > 0.05 {
                            d
                        } else {
                            glam::Vec3::NEG_Y
                        }
                    };
                    let up_ref = if aim_dir.y.abs() > 0.95 {
                        glam::Vec3::Z
                    } else {
                        glam::Vec3::Y
                    };
                    let lview = Mat4::look_at_rh(lpos, lpos + aim_dir, up_ref);
                    let fov_deg = if (base_type - 1.0).abs() < 0.25 {
                        (rec.shape_params[2] * 2.05).clamp(24.0, 145.0)
                    } else {
                        118.0
                    };
                    let mut lproj =
                        Mat4::perspective_rh(fov_deg.to_radians(), 1.0, 0.2, lrad.max(2.0));
                    lproj.y_axis.y *= -1.0;
                    local_shadow_vp_mat[next_tile] = lproj * lview;
                    local_shadow_idx[next_tile] = i as f32;
                    next_tile += 1;
                }
                local_shadow_count = next_tile;
                local_shadow_idx[3] = if let Some(oi) = omni_light_slot {
                    100.0 + oi as f32
                } else {
                    local_shadow_count as f32
                };
                cnt
            } else {
                let cnt = self.gi.point_lights.len().min(32);
                for (i, pl) in self.gi.point_lights.iter().take(32).enumerate() {
                    point_pos_rad[i] = [pl.position.x, pl.position.y, pl.position.z, pl.radius];
                    point_col_int[i] = [pl.color[0], pl.color[1], pl.color[2], pl.intensity];
                }
                cnt
            };

            // Compute Texel-Snapped Directional Sun Shadow Matrix:
            // Tight 24m x 24m high-res frustum in Pre-Rendered GC mode (2.3cm/texel crisp character shadows!), 60m x 60m otherwise.
            let sun_dir = environment.sun_direction.normalize_or_zero();
            let shadow_radius = if self.prerendered_mode {
                12.0_f32
            } else {
                30.0_f32
            };
            let tile_res = (SHADOW_MAP_SIZE / 2) as f32; // 1024.0
            let world_units_per_texel = (shadow_radius * 2.0) / tile_res;
            let light_up = if sun_dir.y.abs() > 0.95 {
                glam::Vec3::Z
            } else {
                glam::Vec3::Y
            };
            let basis_view = Mat4::look_at_rh(sun_dir * 40.0, glam::Vec3::ZERO, light_up);
            let focus_ls = basis_view.transform_point3(camera.target);
            let snapped_x = (focus_ls.x / world_units_per_texel).floor() * world_units_per_texel;
            let snapped_y = (focus_ls.y / world_units_per_texel).floor() * world_units_per_texel;
            let snapped_focus = basis_view
                .inverse()
                .transform_point3(glam::Vec3::new(snapped_x, snapped_y, focus_ls.z));

            let light_pos = snapped_focus + sun_dir * 42.0;
            let light_view = Mat4::look_at_rh(light_pos, snapped_focus, light_up);
            let mut light_proj = Mat4::orthographic_rh(
                -shadow_radius,
                shadow_radius,
                -shadow_radius,
                shadow_radius,
                0.5,
                110.0,
            );
            light_proj.y_axis.y *= -1.0;
            let light_view_proj = light_proj * light_view;

            let sky_color = environment.sky_color;
            let ground_color = self.settings.ground_bounce_color;

            // Mandato 44 WS01+WS02: Scalable Dynamic Off-Screen 3D World-Space GI 2.0 (32 Probes + 16 Occluders + 3-Bounce Convergent Radiosity!).
            // Operates on the full world scene cache (`cached_draw_items` + `light_scene.local_lights`),
            // 100% independent of camera frustum so multi-room, multi-story, off-screen lights, colored walls, and doors work persistently!
            let mut gi_occ_min = [[0.0_f32; 4]; 16];
            let mut gi_occ_max = [[0.0_f32; 4]; 16];
            let mut gi_probe_pos_rad = [[0.0_f32; 4]; 32];
            let mut gi_probe_col_nrm = [[0.0_f32; 4]; 32];
            let mut overflow_gi_probes: Vec<super::clustered_lighting_pass::ScalableGiProbePod> =
                Vec::new();
            let mut all_gi_occs: Vec<super::clustered_lighting_pass::ScalableGiOccluderPod> =
                Vec::new();
            if self.settings.gi_enabled && self.settings.screen_bounce && !render_rtx {
                let world_gi_sig = (
                    self.scene_cache.synced_world_instance_id,
                    self.scene_cache.synced_world_revision,
                    self.scene_cache.synced_material_revision,
                    [
                        environment.sun_direction.x.to_bits(),
                        environment.sun_direction.y.to_bits(),
                        environment.sun_direction.z.to_bits(),
                        environment.sun_intensity.to_bits(),
                    ],
                    self.settings.gi_bounce_strength.to_bits(),
                );
                if scene_unchanged && self.scene_cache.cached_world_gi_sig == Some(world_gi_sig) {
                    gi_occ_min = self.scene_cache.cached_gi_occ_min;
                    gi_occ_max = self.scene_cache.cached_gi_occ_max;
                    gi_probe_pos_rad = self.scene_cache.cached_gi_probe_pos_rad;
                    gi_probe_col_nrm = self.scene_cache.cached_gi_probe_col_nrm;
                    overflow_gi_probes.clone_from(&self.scene_cache.cached_overflow_gi_probes);
                    all_gi_occs.clone_from(&self.scene_cache.cached_all_gi_occs);
                } else {
                use glam::Vec3;
                // 1. Collect up to 16 dynamic / interior wall, floor-slab & door occluders (supports multi-room & multi-story!)
                let mut occ_candidates: Vec<(i32, Vec3, Vec3)> = Vec::new();
                for item in &self.scene_cache.cached_draw_items {
                    if item.translucent {
                        continue;
                    }
                    let sx = item.model.x_axis.truncate().length();
                    let sy = item.model.y_axis.truncate().length();
                    let sz = item.model.z_axis.truncate().length();
                    let mname = item.mat_name.to_ascii_lowercase();
                    let is_named_occ = mname.contains("door")
                        || mname.contains("divider")
                        || mname.contains("partition")
                        || mname.contains("occluder")
                        || mname.contains("slab");
                    let is_vertical_slab = sy >= 2.1
                        && ((sx <= 0.50 && sz >= 2.0) || (sz <= 0.50 && sx >= 2.0))
                        && sx.max(sz) <= 24.0;
                    let is_floor_slab = sy <= 0.55 && sx >= 3.0 && sz >= 3.0 && sx.max(sz) <= 24.0 && item.world_center.y > 2.2;
                    if is_named_occ || is_vertical_slab || is_floor_slab {
                        let half = Vec3::new(sx * 0.5, sy * 0.5, sz * 0.5).max(Vec3::splat(0.04));
                        let prio = if mname.contains("door") {
                            0
                        } else if is_named_occ {
                            1
                        } else if is_floor_slab {
                            2
                        } else {
                            3
                        };
                        occ_candidates.push((
                            prio,
                            item.world_center - half,
                            item.world_center + half,
                        ));
                    }
                }
                occ_candidates.sort_by_key(|c| c.0);
                let mut active_occs: Vec<(Vec3, Vec3)> = Vec::with_capacity(64);
                for (_, mn, mx) in occ_candidates {
                    if active_occs.len() >= super::clustered_lighting_pass::MAX_SCALABLE_GI_OCCLUDERS {
                        break;
                    }
                    let c = (mn + mx) * 0.5;
                    if active_occs
                        .iter()
                        .any(|&(omn, omx)| ((omn + omx) * 0.5).distance_squared(c) < 0.25)
                    {
                        continue;
                    }
                    active_occs.push((mn, mx));
                }
                for (oi, (mn, mx)) in active_occs.iter().take(16).enumerate() {
                    gi_occ_min[oi] = [mn.x, mn.y, mn.z, 1.0];
                    gi_occ_max[oi] = [mx.x, mx.y, mx.z, 0.0];
                }
                all_gi_occs.extend(active_occs.iter().map(|&(mn, mx)| {
                    super::clustered_lighting_pass::ScalableGiOccluderPod {
                        bmin: [mn.x, mn.y, mn.z, 1.0],
                        bmax: [mx.x, mx.y, mx.z, 0.0],
                    }
                }));

                let cpu_seg_occluded = |p0: Vec3, p1: Vec3| -> bool {
                    let d = p1 - p0;
                    if d.length_squared() < 0.01 {
                        return false;
                    }
                    let inv = Vec3::new(
                        if d.x.abs() > 1e-6 { 1.0 / d.x } else { 1e6 },
                        if d.y.abs() > 1e-6 { 1.0 / d.y } else { 1e6 },
                        if d.z.abs() > 1e-6 { 1.0 / d.z } else { 1e6 },
                    );
                    for &(bmin, bmax) in &active_occs {
                        let t1 = (bmin - p0) * inv;
                        let t2 = (bmax - p0) * inv;
                        let tmin_v = t1.min(t2);
                        let tmax_v = t1.max(t2);
                        let t_enter = tmin_v.x.max(tmin_v.y).max(tmin_v.z).max(0.04);
                        let t_exit = tmax_v.x.min(tmax_v.y).min(tmax_v.z).min(0.96);
                        if t_enter < t_exit {
                            return true;
                        }
                    }
                    false
                };

                // 2. Build candidate world-space GI bounce probes from emissive meshes + lit diffuse walls/floors
                let mut probe_cands: Vec<(f32, Vec3, f32, Vec3, f32, Vec3)> = Vec::new();
                let all_lights = &self.scene_cache.cached_lights.local_lights;
                for item in self.scene_cache.cached_draw_items.iter().take(512) {
                    if item.translucent || item.world_radius > 60.0 || item.world_radius < 0.12 {
                        continue;
                    }
                    let em_str = item.pbr_params[2].max(0.0);
                    let em_col = Vec3::new(
                        item.emissive_flags[0],
                        item.emissive_flags[1],
                        item.emissive_flags[2],
                    ) * em_str;
                    if em_col.max_element() > 0.25 {
                        let rad = (item.world_radius * 5.5).clamp(3.0, 18.0);
                        let bounce = em_col * (item.world_radius.clamp(0.20, 2.2) * 0.32);
                        let power = (bounce.x * 0.2126 + bounce.y * 0.7152 + bounce.z * 0.0722) * rad;
                        probe_cands.push((power, item.world_center, rad, bounce, 0.0, Vec3::ZERO));
                        continue;
                    }
                    let metallic = item.pbr_params[1].clamp(0.0, 1.0);
                    if metallic > 0.75 {
                        continue;
                    }
                    let albedo = Vec3::new(
                        item.color[0].powf(2.2),
                        item.color[1].powf(2.2),
                        item.color[2].powf(2.2),
                    ) * (1.0 - metallic);
                    if albedo.max_element() < 0.03 {
                        continue;
                    }
                    // Determine dominant surface normal for slab walls/floors, or omnidirectional for props
                    let ax = item.model.x_axis.truncate();
                    let ay = item.model.y_axis.truncate();
                    let az = item.model.z_axis.truncate();
                    let (lx, ly, lz) = (ax.length(), ay.length(), az.length());
                    let (mut surf_n, mut axis_code) = if lx <= ly * 0.35 && lx <= lz * 0.35 {
                        let n = ax.normalize_or_zero();
                        (n, if n.x >= 0.0 { 1.0 } else { 2.0 })
                    } else if ly <= lx * 0.35 && ly <= lz * 0.35 {
                        let n = ay.normalize_or_zero();
                        (n, if n.y >= 0.0 { 3.0 } else { 4.0 })
                    } else if lz <= lx * 0.35 && lz <= ly * 0.35 {
                        let n = az.normalize_or_zero();
                        (n, if n.z >= 0.0 { 5.0 } else { 6.0 })
                    } else {
                        (Vec3::ZERO, 0.0)
                    };

                    let mut incident = Vec3::ZERO;
                    let mut dominant_light_dir = Vec3::ZERO;
                    for l in all_lights {
                        let to_l = l.pos - item.world_center;
                        let d2 = to_l.length_squared();
                        if d2 < 0.01 || d2 > l.radius * l.radius {
                            continue;
                        }
                        let dist = d2.sqrt();
                        let ldir = to_l / dist;
                        if surf_n.length_squared() > 0.5 && surf_n.dot(ldir) < 0.0 {
                            // Flip two-sided wall normal toward the illuminating room!
                            surf_n = -surf_n;
                            axis_code = match axis_code as i32 {
                                1 => 2.0,
                                2 => 1.0,
                                3 => 4.0,
                                4 => 3.0,
                                5 => 6.0,
                                6 => 5.0,
                                _ => 0.0,
                            };
                        }
                        let cos_i = if surf_n.length_squared() > 0.5 {
                            surf_n.dot(ldir).max(0.0)
                        } else {
                            0.65
                        };
                        if cos_i <= 0.01 {
                            continue;
                        }
                        let p_start = item.world_center + surf_n * 0.08;
                        if cpu_seg_occluded(p_start, l.pos) {
                            continue;
                        }
                        let q: f32 = (dist / l.radius.max(0.1)).clamp(0.0, 1.0);
                        let win = (1.0_f32 - q * q).max(0.0).powi(2);
                        let att = win / (1.0 + d2 * 0.5);
                        let lcol = Vec3::from_array(l.color) * (l.intensity * cos_i * att);
                        incident += lcol;
                        dominant_light_dir += ldir * lcol.length();
                    }
                    if environment.sun_intensity > 0.05 {
                        let cos_s = if surf_n.length_squared() > 0.5 {
                            surf_n.dot(sun_dir).abs().max(0.2)
                        } else {
                            0.5
                        };
                        incident += Vec3::from_array(environment.sun_color)
                            * (environment.sun_intensity * 0.18 * cos_s);
                    }
                    if incident.max_element() < 0.02 {
                        continue;
                    }
                    let offset_n = if surf_n.length_squared() > 0.5 {
                        surf_n
                    } else {
                        dominant_light_dir.normalize_or_zero()
                    };
                    let probe_pos = item.world_center + offset_n * 0.14;
                    let rad = (item.world_radius * 2.6).clamp(3.2, 16.0);
                    let area_factor = (item.world_radius * 0.35).clamp(0.18, 0.95);
                    let bounce = albedo * incident * (std::f32::consts::FRAC_1_PI * area_factor);
                    let sat_boost = 1.0 + (albedo.max_element() - albedo.min_element()) * 0.85;
                    let power = (bounce.x * 0.2126 + bounce.y * 0.7152 + bounce.z * 0.0722)
                        * rad
                        * sat_boost;
                    probe_cands.push((power, probe_pos, rad, bounce, axis_code, albedo));
                }
                probe_cands.sort_by(|a, b| b.0.total_cmp(&a.0));
                // Mandato 44 WS01: Spatial deduplication (1.25 m minimum spacing per orientation) prevents
                // 32 overlapping furniture items in a single room from saturating fragment shader loops,
                // while allowing full 32-probe coverage across multi-room / multi-story environments!
                let min_probe_sep2 = if self.scene_cache.cached_draw_items.len() > 256 {
                    6.25 // 2.5 m spacing in dense single-room scenes keeps ~8-10 strongest probes for 60+ FPS
                } else {
                    1.56 // 1.25 m spacing in multi-room / multi-story architectural scenes
                };
                let max_total_probes = 32 + super::clustered_lighting_pass::MAX_SCALABLE_GI_PROBES;
                let mut dedup_probes: Vec<(f32, Vec3, f32, Vec3, f32, Vec3)> = Vec::with_capacity(64);
                for cand in probe_cands {
                    if dedup_probes.len() >= max_total_probes {
                        break;
                    }
                    let pos_c = cand.1;
                    let ax_c = cand.4;
                    if dedup_probes
                        .iter()
                        .any(|p| (p.4 - ax_c).abs() < 0.5 && p.1.distance_squared(pos_c) < min_probe_sep2)
                    {
                        continue;
                    }
                    dedup_probes.push(cand);
                }
                if dedup_probes.len() > 32 {
                    overflow_gi_probes.extend(dedup_probes.iter().skip(32).map(
                        |&(_, pos_i, rad_i, rgb_i, axis_i, _)| {
                            super::clustered_lighting_pass::ScalableGiProbePod {
                                pos_radius: [pos_i.x, pos_i.y, pos_i.z, rad_i],
                                color_axis: [rgb_i.x, rgb_i.y, rgb_i.z, axis_i],
                            }
                        },
                    ));
                }
                dedup_probes.truncate(32);
                let probe_cands = dedup_probes;

                // 3. Mandato 44 WS02: 3-Bounce Convergent Inter-Probe Radiosity Exchange (O(32x32) visibility-checked!):
                // Strictly energy-conserving (albedo clamped <= 0.82, zero arbitrary white-point hack) with 2 iterative
                // inter-probe propagation steps (direct -> 1st bounce -> 2nd & 3rd bounce across multi-room corridors!).
                let decode_axis_cpu = |code: f32| -> Vec3 {
                    match code.round() as i32 {
                        1 => Vec3::X,
                        2 => Vec3::NEG_X,
                        3 => Vec3::Y,
                        4 => Vec3::NEG_Y,
                        5 => Vec3::Z,
                        6 => Vec3::NEG_Z,
                        _ => Vec3::ZERO,
                    }
                };
                let n_probes = probe_cands.len();
                let base_rgb: Vec<Vec3> = probe_cands.iter().map(|c| c.3).collect();
                let mut cur_rgb = base_rgb.clone();
                let mut next_rgb = vec![Vec3::ZERO; n_probes];
                for _bounce in 0..2 {
                    for pi in 0..n_probes {
                        let (_, pos_i, _rad_i, _, axis_i, alb_i) = probe_cands[pi];
                        let alb_safe = alb_i.clamp(Vec3::ZERO, Vec3::splat(0.82));
                        if alb_safe.max_element() <= 0.02 {
                            next_rgb[pi] = base_rgb[pi];
                            continue;
                        }
                        let n_i = decode_axis_cpu(axis_i);
                        let mut incoming = Vec3::ZERO;
                        for pj in 0..n_probes {
                            if pi == pj {
                                continue;
                            }
                            let (_, pos_j, rad_j, _, axis_j, _) = probe_cands[pj];
                            let rgb_j = cur_rgb[pj];
                            if rgb_j.max_element() < 0.002 {
                                continue;
                            }
                            let to_j = pos_j - pos_i;
                            let d2 = to_j.length_squared();
                            if d2 < 0.09 || d2 >= rad_j * rad_j {
                                continue;
                            }
                            let dist = d2.sqrt();
                            let wi = to_j / dist;
                            let cos_i = if n_i.length_squared() > 0.5 {
                                n_i.dot(wi).max(0.0)
                            } else {
                                0.55
                            };
                            if cos_i <= 0.01 {
                                continue;
                            }
                            let n_j = decode_axis_cpu(axis_j);
                            let cos_j = if n_j.length_squared() > 0.5 {
                                n_j.dot(-wi).max(0.0)
                            } else {
                                1.0
                            };
                            if cos_j <= 0.01 || cpu_seg_occluded(pos_i, pos_j) {
                                continue;
                            }
                            let q = (dist / rad_j).clamp(0.0, 1.0);
                            let att = (1.0 - q * q).powi(2) / (1.0 + d2 * 0.42);
                            incoming += rgb_j * (cos_i * cos_j * att);
                        }
                        // Convergent Neumann series: L_{k+1} = L_1 + rho/pi * T(L_k)
                        next_rgb[pi] = base_rgb[pi] + alb_safe * incoming * (std::f32::consts::FRAC_1_PI * 0.58);
                    }
                    std::mem::swap(&mut cur_rgb, &mut next_rgb);
                }
                for (pi, &(_, pos_i, rad_i, _, axis_i, _)) in probe_cands.iter().enumerate() {
                    let rgb_i = cur_rgb[pi];
                    let (prev_pos_arr, prev_rgb_arr) = self.dynamic_gi_probe_history[pi];
                    let prev_pos = Vec3::from_array(prev_pos_arr);
                    let prev_rgb = Vec3::from_array(prev_rgb_arr);
                    let smoothed = if prev_rgb.max_element() > 0.0001
                        && prev_pos.distance_squared(pos_i) < 0.09
                    {
                        rgb_i.lerp(prev_rgb, 0.72)
                    } else {
                        rgb_i
                    };
                    self.dynamic_gi_probe_history[pi] = (pos_i.to_array(), smoothed.to_array());
                    gi_probe_pos_rad[pi] = [pos_i.x, pos_i.y, pos_i.z, rad_i];
                    gi_probe_col_nrm[pi] = [smoothed.x, smoothed.y, smoothed.z, axis_i];
                }

                // Mandato 48 WS15: Step non-RTX DragonGI Irradiance Volume Fallback (toroidal clipmaps + authored OBBs + relocation + anti-leak Chebyshev)
                if self.raster_dgi_world_id != world_id {
                    self.raster_dgi_world_id = world_id;
                    self.raster_dragon_gi.reset_all();
                }
                let mut dgi_boxes = Vec::with_capacity(all_gi_occs.len().min(32));
                for occ in all_gi_occs.iter().take(32) {
                    let omin = Vec3::from_slice(&occ.bmin[0..3]);
                    let omax = Vec3::from_slice(&occ.bmax[0..3]);
                    dgi_boxes.push(crate::ddgi::DdgiSceneBox {
                        center: (omin + omax) * 0.5,
                        half_extents: ((omax - omin) * 0.5).max(Vec3::splat(0.1)),
                        albedo: Vec3::splat(0.68),
                        emissive: Vec3::ZERO,
                    });
                }
                let mut dgi_lights = Vec::with_capacity(16);
                for (li, ll) in self.scene_cache.cached_lights.local_lights.iter().take(16).enumerate() {
                    dgi_lights.push(crate::dragon_gi::TrackedLightSnapshot {
                        id_hash: (li as u64) + 100,
                        pos: ll.pos,
                        range: ll.radius.max(1.0),
                        color: Vec3::from_array(ll.color),
                        intensity: ll.intensity,
                    });
                }
                let mut raster_dgi_cfg = self.settings.dragon_gi.clone();
                raster_dgi_cfg.max_probes_per_frame = raster_dgi_cfg.max_probes_per_frame.min(48);
                let cam_fwd_n = (camera.target - camera.position).normalize_or_zero();
                let dgi_hdr = self.raster_dragon_gi.build_frame_header(
                    &raster_dgi_cfg,
                    camera.position,
                    cam_fwd_n,
                    &dgi_lights,
                    &[],
                    0,
                    None,
                    24,
                    0,
                );
                let sky_lin = Vec3::new(
                    sky_color[0].powf(2.2),
                    sky_color[1].powf(2.2),
                    sky_color[2].powf(2.2),
                ) * environment.gi_intensity;
                let sun_rad = Vec3::new(
                    self.settings.sun_color[0].powf(2.2),
                    self.settings.sun_color[1].powf(2.2),
                    self.settings.sun_color[2].powf(2.2),
                ) * environment.sun_intensity;
                self.raster_dragon_gi.step_cpu_fallback(
                    &dgi_hdr,
                    &dgi_boxes,
                    &dgi_lights,
                    environment.sun_direction,
                    sun_rad,
                    sky_lin,
                );
                // Export active high-confidence Near-clipmap & Authored-OBB relocated DragonGI probes into `overflow_gi_probes` (`<= 256` total)
                if dgi_hdr.counts[0] > 0 && overflow_gi_probes.len() < super::clustered_lighting_pass::MAX_SCALABLE_GI_PROBES {
                    let v0 = &dgi_hdr.volumes[0];
                    let base0 = v0.anchor_and_base[3] as usize;
                    let rad0 = (v0.spacing_and_flags[0] * 2.2).clamp(2.0, 12.0);
                    for lz in (0..crate::dragon_gi::DRAGON_GI_GRID_Z).step_by(2) {
                        for ly in (0..crate::dragon_gi::DRAGON_GI_GRID_Y).step_by(2) {
                            for lx in (0..crate::dragon_gi::DRAGON_GI_GRID_X).step_by(2) {
                                if overflow_gi_probes.len() >= super::clustered_lighting_pass::MAX_SCALABLE_GI_PROBES {
                                    break;
                                }
                                let (slot, _tag, bpos) = crate::dragon_gi::volume_logical_to_slot_and_world(v0, [lx, ly, lz]);
                                let gp = &self.raster_dragon_gi.cpu_probes[base0 + slot];
                                if gp.reloc_conf[3] > 0.25 {
                                    let p_world = bpos + Vec3::from_slice(&gp.reloc_conf[0..3]);
                                    let avg_irr = (Vec3::from_slice(&gp.irrad[0][0..3])
                                        + Vec3::from_slice(&gp.irrad[1][0..3])
                                        + Vec3::from_slice(&gp.irrad[2][0..3])
                                        + Vec3::from_slice(&gp.irrad[3][0..3])
                                        + Vec3::from_slice(&gp.irrad[4][0..3])
                                        + Vec3::from_slice(&gp.irrad[5][0..3]))
                                        * (1.0 / 6.0)
                                        * 0.35;
                                    if avg_irr.max_element() > 0.01 {
                                        overflow_gi_probes.push(super::clustered_lighting_pass::ScalableGiProbePod {
                                            pos_radius: [p_world.x, p_world.y, p_world.z, rad0],
                                            color_axis: [avg_irr.x, avg_irr.y, avg_irr.z, 0.0],
                                        });
                                    }
                                }
                            }
                        }
                    }
                }

                self.scene_cache.cached_world_gi_sig = Some(world_gi_sig);
                self.scene_cache.cached_gi_occ_min = gi_occ_min;
                self.scene_cache.cached_gi_occ_max = gi_occ_max;
                self.scene_cache.cached_gi_probe_pos_rad = gi_probe_pos_rad;
                self.scene_cache.cached_gi_probe_col_nrm = gi_probe_col_nrm;
                self.scene_cache
                    .cached_overflow_gi_probes
                    .clone_from(&overflow_gi_probes);
                self.scene_cache.cached_all_gi_occs.clone_from(&all_gi_occs);
                }
            }

            let paged_sun = !render_rtx && !self.prerendered_mode
                && self.paged_sun_enabled;
            let (sun_pages, mut shadow_draws) = self.prepare_sun_pages(light_view_proj, paged_sun);
            let de = self.settings.dragon_environment;
            let cloud_steps = if de.enabled {
                de.cloud_raymarch_steps.clamp(4, 48) as f32
            } else {
                0.0
            };
            let cloud_cov = if de.enabled {
                de.cloud_coverage.clamp(0.0, 1.0)
            } else {
                0.0
            };
            let cloud_shadow_sign = if de.enabled && de.cloud_shadows_enabled {
                1.0
            } else {
                -1.0
            };
            let uniforms = SceneUniforms {
                sun_pages,
                dragon_cloud_params: [
                    cloud_cov,
                    de.cloud_density.clamp(0.004, 0.25) * cloud_shadow_sign,
                    de.cloud_silver_lining_g.clamp(0.05, 0.92),
                    cloud_steps,
                ],
                dragon_weather_params: [
                    de.global_wetness.clamp(0.0, 1.0),
                    de.global_puddles.clamp(0.0, 1.0),
                    de.global_snow.clamp(0.0, 1.0),
                    de.lightning_flash.clamp(0.0, 12.0),
                ],
                dragon_celestial_params: [
                    de.moon_direction[0],
                    de.moon_direction[1],
                    de.moon_direction[2],
                    de.lunar_phase_01.clamp(0.0, 1.0),
                ],
                dragon_style_params: [
                    de.sky_saturation.clamp(0.2, 2.5),
                    de.cloud_rim_boost.clamp(0.2, 3.0),
                    de.sunset_pink_purple.clamp(0.0, 1.0),
                    de.stylization_01.clamp(0.0, 1.0),
                ],
                dragon_wind_stars: [
                    de.wind_xz[0],
                    de.wind_xz[1],
                    de.sidereal_angle_rad,
                    de.milky_way_intensity.clamp(0.0, 2.0),
                ],
                view_proj: view_proj.to_cols_array_2d(),
                light_view_proj: light_view_proj.to_cols_array_2d(),
                sun_dir_int: [
                    environment.sun_direction.x,
                    environment.sun_direction.y,
                    environment.sun_direction.z,
                    environment.sun_intensity,
                ],
                sky_gi: [
                    gi_up.x,
                    gi_up.y,
                    gi_up.z,
                    if self.settings.gi_enabled {
                        environment.gi_intensity
                    } else {
                        0.0
                    },
                ],
                sky_environment: [
                    sky_color[0],
                    sky_color[1],
                    sky_color[2],
                    shadow_quality as u32 as f32,
                ],
                ground_environment: [
                    ground_color[0],
                    ground_color[1],
                    ground_color[2],
                    self.settings
                        .raster_detail
                        .texture_mip_bias
                        .clamp(-1.0, 3.0),
                ],
                env_sh: self.raster_env.sh9,
                env_params: [
                    if self.raster_env.loaded && self.settings.raster_hdri_enabled {
                        1.0
                    } else {
                        0.0
                    },
                    self.settings.hdri_intensity.max(0.0),
                    self.settings.hdri_rotation_deg.to_radians(),
                    (super::env_ibl::ENV_LEVELS - 1) as f32,
                ],
                inverse_vp: view_proj.inverse().to_cols_array_2d(),
                gi_probe_pos_rad,
                gi_probe_col_nrm,
                gi_occ_min,
                gi_occ_max,
                env_params2: [
                    self.settings.hdri_background_intensity.max(0.0),
                    self.settings.hdri_specular_intensity.max(0.0),
                    self.settings.hdri_diffuse_intensity.max(0.0),
                    if self
                        .raster_env_info
                        .as_ref()
                        .is_some_and(|r| r.sun.is_some())
                    {
                        1.0
                    } else {
                        0.0
                    },
                ],
                ground_and_color_levels: [
                    gi_down.x,
                    gi_down.y,
                    gi_down.z,
                    self.settings.color_levels,
                ],
                cam_pos_exp: [
                    camera.position.x,
                    camera.position.y,
                    camera.position.z,
                    self.settings.effective_exposure(),
                ],
                mode_snap: [
                    self.settings.view_mode as u32 as f32,
                    self.settings.vertex_snap_grid,
                    self.elapsed_time,
                    pl_count as f32,
                ],
                point_pos_rad,
                point_col_int,
                point_dir_type,
                point_spot_rect,
                post_fx: [
                    self.settings.bloom_intensity,
                    self.settings.vignette,
                    self.settings.saturation,
                    self.settings.crt_scanlines,
                ],
                gi_px: [
                    gi_cube.pos_x.x,
                    gi_cube.pos_x.y,
                    gi_cube.pos_x.z,
                    self.settings.gi_quality as u32 as f32,
                ],
                gi_nx: [
                    gi_cube.neg_x.x,
                    gi_cube.neg_x.y,
                    gi_cube.neg_x.z,
                    self.settings.fog_density,
                ],
                gi_pz: [
                    gi_cube.pos_z.x,
                    gi_cube.pos_z.y,
                    gi_cube.pos_z.z,
                    self.settings.gi_bounce_strength,
                ],
                gi_nz: [
                    gi_cube.neg_z.x,
                    gi_cube.neg_z.y,
                    gi_cube.neg_z.z,
                    self.settings.gi_ao_strength,
                ],
                local_shadow_vp: [
                    local_shadow_vp_mat[0].to_cols_array_2d(),
                    local_shadow_vp_mat[1].to_cols_array_2d(),
                    local_shadow_vp_mat[2].to_cols_array_2d(),
                ],
                local_shadow_idx,
                sun_color_sh: [
                    environment.sun_color[0],
                    environment.sun_color[1],
                    environment.sun_color[2],
                    (if sun_cast_shadows { 1.0 } else { 0.0 })
                        + (self.settings.tone_mapper as u32 as f32) * 10.0,
                ],
                character_contact_ao: {
                    let w = ctx.world.read();
                    w.find_by_tag("Player")
                        .into_iter()
                        .find(|e| e.active)
                        .or_else(|| w.find_by_name("SK_Mannequin_01").filter(|e| e.active))
                        .map(|e| {
                            [
                                e.transform.position.x,
                                e.transform.position.y,
                                e.transform.position.z,
                                1.0,
                            ]
                        })
                        .unwrap_or([0.0, -999.0, 0.0, 0.0])
                },
                grading_wb_contrast: {
                    let wb = self.settings.color_grading.white_balance_rgb();
                    [
                        wb[0],
                        wb[1],
                        wb[2],
                        self.settings.color_grading.contrast.clamp(0.5, 2.0),
                    ]
                },
                grading_lift_vib: [
                    self.settings.color_grading.lift[0],
                    self.settings.color_grading.lift[1],
                    self.settings.color_grading.lift[2],
                    self.settings.color_grading.vibrance.clamp(0.0, 2.0),
                ],
                grading_gamma_ab: [
                    self.settings.color_grading.gamma[0].max(0.25),
                    self.settings.color_grading.gamma[1].max(0.25),
                    self.settings.color_grading.gamma[2].max(0.25),
                    if self.settings.ab_comparison.enabled {
                        internal.width as f32
                            * self.settings.ab_comparison.divider_01.clamp(0.05, 0.95)
                    } else {
                        -1.0
                    },
                ],
                grading_gain_flags: [
                    self.settings.color_grading.gain[0],
                    self.settings.color_grading.gain[1],
                    self.settings.color_grading.gain[2],
                    self.settings.ablation_bitmask() as f32,
                ],
                rt_and_viewport: [
                    internal.width as f32,
                    internal.height as f32,
                    if self.settings.rt_enabled { 1.35 } else { 1.0 },
                    if self.settings.rt_enabled { 1.25 } else { 1.0 },
                ],
            };
            let scene_dyn_off = (slot as u32) * self.scene_ubo_stride;
            let skin_dyn_off = (slot as u32) * self.skin_ubo_stride;
            let scene_dynamic_offsets = [scene_dyn_off, skin_dyn_off];
            upload_to_buffer_offset(
                &self.device,
                &self.scene_ubo,
                scene_dyn_off as vk::DeviceSize,
                bytemuck::bytes_of(&uniforms),
            )?;

            self.device
                .reset_command_buffer(cmd, vk::CommandBufferResetFlags::empty())?;
            self.device
                .begin_command_buffer(cmd, &vk::CommandBufferBeginInfo::default())?;
            self.device.cmd_reset_query_pool(
                cmd,
                self.timestamp_query_pool,
                query_base,
                super::FRAME_TIMESTAMP_COUNT,
            );
            self.device.cmd_write_timestamp(
                cmd,
                vk::PipelineStageFlags::TOP_OF_PIPE,
                self.timestamp_query_pool,
                query_base,
            );
            let compute_skinning = if render_rtx && dynamic_rtx {
                // The RTX queue records deformation before AS/shading and submits before this cmd.
                Default::default()
            } else {
                self.record_compute_skinning(
                    slot,
                    cmd,
                    query_base + super::COMPUTE_SKINNING_TIMESTAMP,
                )?
            };

            let frustum_planes = extract_frustum_planes(stable_view_proj);
            let frustum_planes_arr: [[f32; 4]; 6] =
                std::array::from_fn(|i| frustum_planes[i].to_array());

            // Cached authoritative RenderGraph compilation (Mandato 11C §5):
            // Only recompiles when viewport extent or pipeline topology changes (0 recompiles in steady state!).
            let rg_key = (
                self.extent.width,
                self.extent.height,
                self.gpu_driven_indirect_enabled,
                self.prerendered_mode,
            );
            if self.cached_render_graph_key != Some(rg_key) {
                let rg = crate::render_graph::RenderGraph::default_pbr_pipeline(
                    self.extent.width,
                    self.extent.height,
                );
                if let Ok(plan) = rg.compile() {
                    self.last_render_graph_passes = plan.execution_order;
                    self.cached_render_graph_key = Some(rg_key);
                    self.render_graph_compilations += 1;
                }
            }

            // Adaptive RenderPath selection (Mandato 11D §10, 11E §22)
            let draw_len = self.scene_cache.cached_draw_items.len();
            let want_gpu_instanced = match self.render_path_mode {
                super::gpu_driven_pass::RenderPathMode::TraditionalCpu => false,
                super::gpu_driven_pass::RenderPathMode::GpuDrivenInstanced => {
                    self.gpu_driven_indirect_enabled
                        && self
                            .gpu_driven_pass
                            .as_ref()
                            .map(|p| p.enabled)
                            .unwrap_or(false)
                }
                super::gpu_driven_pass::RenderPathMode::Auto => {
                    self.gpu_driven_indirect_enabled
                        && draw_len >= 32
                        && self
                            .gpu_driven_pass
                            .as_ref()
                            .map(|p| p.enabled)
                            .unwrap_or(false)
                }
            };

            // Persistent Incremental GPU Batching (Mandato 11E §10):
            // Rebuilds batches ONLY on structural scene change (0 ms on static & transform-only incremental frames!)
            let batch_t0 = std::time::Instant::now();
            let mut gpu_driven_active = false;
            let reusable_hiz = scene_unchanged
                && self.pending_skin_meshes.is_empty()
                && std::env::var_os("RDE_HIZ_REFERENCE").is_none()
                && self.live_compute_passes.as_ref().is_some_and(|lp| {
                    lp.last_hiz_valid
                        && lp.hiz_guard.prev_view_proj == stable_view_proj
                        && lp.last_hiz_viewport == [vp_x, vp_y, vp_w, vp_h]
                        && lp.last_hiz_frame.wrapping_add(1) == self.frame_counter
                });
            if want_gpu_instanced {
                if self.scene_cache.batches_dirty || self.scene_cache.cached_batches.is_empty() {
                    let mut bucket_map: std::collections::HashMap<(String, String, bool), usize> =
                        std::collections::HashMap::with_capacity(64);
                    struct TempBatch {
                        mat_name: String,
                        is_transparent: bool,
                        is_masked: bool,
                        ds: vk::DescriptorSet,
                        vb: vk::Buffer,
                        skinned_mesh: Option<String>,
                        ib: vk::Buffer,
                        index_type: vk::IndexType,
                        lods: Vec<super::GpuLodRange>,
                        member_indices: Vec<usize>,
                    }
                    let mut temp_batches: Vec<TempBatch> = Vec::new();
                    self.scene_cache.cached_fallback_indices.clear();
                    for (idx, item) in self.scene_cache.cached_draw_items.iter().enumerate() {
                        let Some(gm) = self.mesh_cache.get(&item.mesh_name) else {
                            continue;
                        };
                        // Transparent instances must be ordered per camera, outside indirect batches.
                        if gm.hierarchy.is_some() || item.translucent {
                            self.scene_cache.cached_fallback_indices.push(idx);
                            continue;
                        }
                        if item.alpha_params[1] < 0.5
                            && item.color[3] > 0.001
                            && item.color[3] < 0.05
                        {
                            self.scene_cache.cached_fallback_indices.push(idx);
                            continue;
                        }
                        let is_transparent = item.translucent;
                        let is_masked = item.alpha_params[1] > 0.5;
                        let key = (
                            item.mat_name.clone(),
                            item.mesh_name.clone(),
                            is_transparent,
                        );
                        if let Some(&b_idx) = bucket_map.get(&key) {
                            temp_batches[b_idx].member_indices.push(idx);
                            if is_masked {
                                temp_batches[b_idx].is_masked = true;
                            }
                        } else {
                            let ds = self
                                .material_textures
                                .get(&item.mat_name)
                                .map(|(_, _, _, d)| *d)
                                .unwrap_or(self.scene_desc_set);
                            let b_idx = temp_batches.len();
                            bucket_map.insert(key, b_idx);
                            temp_batches.push(TempBatch {
                                mat_name: item.mat_name.clone(),
                                is_transparent,
                                is_masked,
                                ds,
                                vb: gm.vb.buffer,
                                skinned_mesh: gm.skin.is_some().then(|| item.mesh_name.clone()),
                                ib: gm.ib.buffer,
                                index_type: gm.index_type,
                                lods: if gm.lod_ranges.is_empty() {
                                    vec![super::GpuLodRange {
                                        first_index: 0,
                                        index_count: gm.index_count,
                                        threshold: 0.0,
                                    }]
                                } else {
                                    gm.lod_ranges.clone()
                                },
                                member_indices: vec![idx],
                            });
                        }
                    }
                    temp_batches.sort_by_key(|b| {
                        (
                            b.is_transparent,
                            b.is_masked,
                            vk::Handle::as_raw(b.ds),
                            vk::Handle::as_raw(b.vb),
                        )
                    });

                    self.scene_cache.cached_batches.clear();
                    self.scene_cache.cached_gpu_objects.clear();
                    self.scene_cache.cached_indirect_templates.clear();
                    self.scene_cache.entity_to_gpu_slot.clear();
                    self.scene_cache.cached_gpu_objects.reserve(draw_len);
                    self.scene_cache.entity_to_gpu_slot.reserve(draw_len);

                    let mut running_first_inst = 0u32;
                    for tb in temp_batches {
                        let member_count = tb.member_indices.len() as u32;
                        let mat_id = self.scene_cache.intern_material(&tb.mat_name).0;
                        let batch_id = self.scene_cache.cached_batches.len() as u32;
                        let lod_count = tb.lods.len() as u32;
                        for lod in tb.lods {
                            self.scene_cache.cached_indirect_templates.push(
                                super::gpu_driven_pass::GpuLodDraw {
                                    command: crate::gpu_driven::DrawIndexedIndirectCmd {
                                        index_count: lod.index_count,
                                        instance_count: 0,
                                        first_index: lod.first_index,
                                        vertex_offset: 0,
                                        first_instance: running_first_inst,
                                    },
                                    threshold: lod.threshold,
                                },
                            );
                            self.scene_cache.cached_batches.push(
                                super::scene_cache::PersistentGpuBatch {
                                    mat_name: tb.mat_name.clone(),
                                    is_transparent: tb.is_transparent,
                                    is_masked: tb.is_masked,
                                    ds: tb.ds,
                                    vb: tb.vb,
                                    skinned_mesh: tb.skinned_mesh.clone(),
                                    ib: tb.ib,
                                    index_type: tb.index_type,
                                },
                            );
                            // Each LOD can receive every member of its material/mesh batch.
                            running_first_inst += member_count;
                        }
                        for draw_idx in tb.member_indices {
                            let item = &self.scene_cache.cached_draw_items[draw_idx];
                            let g_slot = self.scene_cache.cached_gpu_objects.len();
                            self.scene_cache
                                .entity_to_gpu_slot
                                .insert(item.entity_id, g_slot);
                            self.scene_cache.cached_gpu_objects.push(
                                super::gpu_driven_pass::GpuObjectData {
                                    model: item.model.to_cols_array_2d(),
                                    base_color: item.color,
                                    pbr_params: item.pbr_params,
                                    emissive_flags: item.emissive_flags,
                                    alpha_params: item.alpha_params,
                                    bound_sphere: [
                                        item.world_center.x,
                                        item.world_center.y,
                                        item.world_center.z,
                                        item.world_radius,
                                    ],
                                    batch_id,
                                    material_id: mat_id,
                                    skin_offset: draw_idx as u32,
                                    flags: 1
                                        | (lod_count.min(32767) << 1)
                                        | (1u32 << 16),
                                },
                            );
                        }
                    }
                    self.scene_cache.gpu_visible_index_slots = running_first_inst as usize;
                    self.scene_cache.gpu_scene_version =
                        self.scene_cache.gpu_scene_version.wrapping_add(1).max(1);
                    self.scene_cache.batches_dirty = false;
                }

                if let Some(ref mut gdp) = self.gpu_driven_pass {
                    let _ = gdp.readback_completed_slot(&self.device, slot);
                    let gpu_hiz_vis = if reusable_hiz {
                        self.live_compute_passes
                            .as_ref()
                            .and_then(|lp| lp.gpu_hiz_visibility_binding())
                    } else {
                        None
                    };
                    if gdp
                        .record_compute_cull(
                            &self.instance,
                            self.physical_device,
                            &self.device,
                            cmd,
                            slot,
                            frustum_planes_arr,
                            cam_pos.to_array(),
                            &self.scene_cache.cached_gpu_objects,
                            &self.scene_cache.cached_indirect_templates,
                            self.scene_cache.gpu_visible_index_slots,
                            lod_distance_scale,
                            self.scene_cache.gpu_scene_version,
                            &self.scene_cache.dirty_gpu_slots,
                            gpu_hiz_vis,
                        )
                        .is_ok()
                        && gdp.last_dispatched_instances > 0
                    {
                        gdp.last_batch_count = self.scene_cache.cached_batches.len() as u32;
                        gpu_driven_active = true;
                    }
                }
            }
            self.scene_cache.last_batch_update_ms = batch_t0.elapsed().as_secs_f64() * 1000.0;

            // 0. Unified 2x2 Shadow Atlas Pass (Tile 0 = Sun, Tiles 1..3 = Dynamic Local Lights!)
            // Uses O(1) `shadow_caster_version` (ZERO 100k matrix hashing!) + per-tile frustum culling (Mandato 11E §13)!
            if self.profile_gpu_passes {
                self.device.cmd_write_timestamp(
                    cmd,
                    vk::PipelineStageFlags::BOTTOM_OF_PIPE,
                    self.timestamp_query_pool,
                    query_base + 3,
                );
            }
            let shadow_t0 = std::time::Instant::now();
            let half_sh = SHADOW_MAP_SIZE / 2;
            let atlas_tiles: [(i32, i32, Mat4); 4] = [
                (0, 0, light_view_proj),
                (half_sh as i32, 0, local_shadow_vp_mat[0]),
                (0, half_sh as i32, local_shadow_vp_mat[1]),
                (half_sh as i32, half_sh as i32, local_shadow_vp_mat[2]),
            ];
            let active_tiles = 1 + local_shadow_count;
            let scene_caster_hash = self.scene_cache.shadow_caster_version;
            let initialize_atlas = !self.shadow_cache.initialized;
            let mut dirty_tiles = [false; 4];
            if !render_rtx {
                for (idx, (_, _, tile_vp)) in atlas_tiles.iter().take(active_tiles).enumerate() {
                    let dp_r = tile_dp_radius[idx];
                    let cache_key_mat = if dp_r.abs() > 0.01 {
                        *tile_vp * Mat4::from_scale(glam::Vec3::splat(dp_r))
                    } else {
                        *tile_vp
                    };
                    let changed = self
                        .shadow_cache
                        .needs_rebuild(idx, &cache_key_mat, scene_caster_hash);
                    dirty_tiles[idx] = initialize_atlas || self.prerendered_mode || changed;
                }
            }
            self.scene_cache.last_shadow_tiles_drawn = 0;
            self.scene_cache.last_shadow_draw_calls = 0;
            let mut shadow_triangles = 0u64;
            if paged_sun {
                dirty_tiles[0] = initialize_atlas || !shadow_draws.is_empty();
            }
            let redraw = dirty_tiles.iter().any(|&dirty| dirty);
            self.shadow_status_by_slot[slot] = if render_rtx {
                "NOT_APPLICABLE"
            } else if redraw {
                "EXECUTED"
            } else if self.shadow_cache.initialized {
                "CACHED"
            } else {
                "SKIPPED"
            };
            if redraw {
                let mut render_area = vk::Rect2D::default().extent(vk::Extent2D {
                    width: SHADOW_MAP_SIZE,
                    height: SHADOW_MAP_SIZE,
                });
                if !initialize_atlas {
                    let mut min = [SHADOW_MAP_SIZE as i32; 2];
                    let mut max = [0; 2];
                    for (&(x, y, _), dirty) in atlas_tiles.iter().zip(dirty_tiles) {
                        if dirty {
                            min = [min[0].min(x), min[1].min(y)];
                            max = [
                                max[0].max(x + half_sh as i32),
                                max[1].max(y + half_sh as i32),
                            ];
                        }
                    }
                    render_area.offset = vk::Offset2D {
                        x: min[0],
                        y: min[1],
                    };
                    render_area.extent = vk::Extent2D {
                        width: (max[0] - min[0]) as u32,
                        height: (max[1] - min[1]) as u32,
                    };
                }
                let shadow_clear = [vk::ClearValue {
                    depth_stencil: vk::ClearDepthStencilValue {
                        depth: 1.0,
                        stencil: 0,
                    },
                }];
                let mut shadow_rp_info = vk::RenderPassBeginInfo::default()
                    .render_pass(if initialize_atlas {
                        self.shadow_render_pass
                    } else {
                        self.shadow_retained_render_pass
                    })
                    .framebuffer(self.shadow_framebuffer)
                    .render_area(render_area);
                if initialize_atlas {
                    shadow_rp_info = shadow_rp_info.clear_values(&shadow_clear);
                }
                self.device.cmd_begin_render_pass(
                    cmd,
                    &shadow_rp_info,
                    vk::SubpassContents::INLINE,
                );
                let mut last_shadow_pipeline = vk::Pipeline::null();
                let mut last_shadow_set = vk::DescriptorSet::null();
                for (i, &(x, y, vp)) in atlas_tiles.iter().enumerate() {
                    if dirty_tiles[i] && (i != 0 || !paged_sun) {
                        shadow_draws.push((i, x, y, half_sh, vp));
                    }
                }
                for &(tile_idx, ref tx, ref ty, side, ref tile_vp) in &shadow_draws {
                    let dp_r = tile_dp_radius[tile_idx];
                    let is_dp = dp_r.abs() > 0.01;
                    let dp_lpos = tile_dp_light_pos[tile_idx];
                    self.scene_cache.last_shadow_tiles_drawn += 1;
                    let tile_rect = vk::Rect2D {
                        offset: vk::Offset2D { x: *tx, y: *ty },
                        extent: vk::Extent2D {
                            width: side,
                            height: side,
                        },
                    };
                    if !initialize_atlas {
                        self.device.cmd_clear_attachments(
                            cmd,
                            &[vk::ClearAttachment::default()
                                .aspect_mask(vk::ImageAspectFlags::DEPTH)
                                .clear_value(shadow_clear[0])],
                            &[vk::ClearRect::default().rect(tile_rect).layer_count(1)],
                        );
                    }
                    self.device.cmd_set_viewport(
                        cmd,
                        0,
                        &[vk::Viewport {
                            x: *tx as f32,
                            y: *ty as f32,
                            width: side as f32,
                            height: side as f32,
                            min_depth: 0.0,
                            max_depth: 1.0,
                        }],
                    );
                    self.device.cmd_set_scissor(cmd, 0, &[tile_rect]);
                    let shadow_planes = extract_frustum_planes(*tile_vp);
                    let mut last_shadow_vb: Option<vk::Buffer> = None;
                    for item in &self.scene_cache.cached_draw_items {
                        if !item.cast_shadows {
                            continue;
                        }
                        let masked = item.alpha_params[1] > 0.5;
                        if (item.emissive_flags[3] >= 4.5 && item.emissive_flags[3] <= 6.5)
                            || (!masked && item.color[3] < 0.05)
                        {
                            continue;
                        }
                        if is_dp {
                            let max_d = dp_r.abs() + item.world_radius;
                            if (item.world_center - dp_lpos).length_squared() > max_d * max_d {
                                continue;
                            }
                        } else if !sphere_in_frustum(
                            &shadow_planes,
                            item.world_center,
                            item.world_radius,
                        ) {
                            continue;
                        }
                        if let Some(gm) = self.mesh_cache.get(&item.mesh_name) {
                            let pipeline = if masked {
                                self.shadow_masked_pipeline
                            } else {
                                self.shadow_pipeline
                            };
                            if pipeline != last_shadow_pipeline {
                                self.device.cmd_bind_pipeline(
                                    cmd,
                                    vk::PipelineBindPoint::GRAPHICS,
                                    pipeline,
                                );
                                last_shadow_pipeline = pipeline;
                            }
                            if masked {
                                let set = self
                                    .material_textures
                                    .get(&item.mat_name)
                                    .map_or(self.scene_desc_set, |entry| entry.3);
                                if set != last_shadow_set {
                                    self.device.cmd_bind_descriptor_sets(
                                        cmd,
                                        vk::PipelineBindPoint::GRAPHICS,
                                        self.shadow_pipeline_layout,
                                        0,
                                        &[set],
                                        &scene_dynamic_offsets,
                                    );
                                    last_shadow_set = set;
                                }
                            }
                            let sample_albedo_bit =
                                ((item.alpha_params[3].max(0.0) as u32) & 1) as f32;
                            let push = ShadowPush {
                                light_mvp: (*tile_vp * item.model).to_cols_array_2d(),
                                alpha_params: [
                                    item.color[3],
                                    item.alpha_params[0],
                                    sample_albedo_bit,
                                    dp_r,
                                ],
                            };
                            self.device.cmd_push_constants(
                                cmd,
                                self.shadow_pipeline_layout,
                                vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT,
                                0,
                                bytemuck::bytes_of(&push),
                            );
                            let vb = gm.vertex_buffer(slot);
                            if last_shadow_vb != Some(vb) {
                                self.device.cmd_bind_vertex_buffers(cmd, 0, &[vb], &[0]);
                                self.device.cmd_bind_index_buffer(
                                    cmd,
                                    gm.ib.buffer,
                                    0,
                                    gm.index_type,
                                );
                                last_shadow_vb = Some(vb);
                            }
                            let sh_lod =
                                gm.lod_ranges
                                    .first()
                                    .copied()
                                    .unwrap_or(super::GpuLodRange {
                                        first_index: 0,
                                        index_count: gm.index_count,
                                        threshold: 0.0,
                                    });
                            let (calls, triangle_count) = if is_dp {
                                self.device.cmd_draw_indexed(
                                    cmd,
                                    sh_lod.index_count,
                                    1,
                                    sh_lod.first_index,
                                    0,
                                    0,
                                );
                                (1u32, (sh_lod.index_count / 3) as u64)
                            } else {
                                super::mesh_clusters::draw_mesh_ranges(
                                    gm,
                                    sh_lod,
                                    &shadow_planes,
                                    item.model,
                                    true,
                                    &mut Default::default(),
                                    |first, count| {
                                        self.device.cmd_draw_indexed(cmd, count, 1, first, 0, 0)
                                    },
                                )
                            };
                            self.scene_cache.last_shadow_draw_calls += calls;
                            shadow_triangles += triangle_count;
                        }
                    }
                }
                self.device.cmd_end_render_pass(cmd);
                self.shadow_cache.initialized = true;
            }
            if self.profile_gpu_passes {
                self.device.cmd_write_timestamp(
                    cmd,
                    vk::PipelineStageFlags::BOTTOM_OF_PIPE,
                    self.timestamp_query_pool,
                    query_base + 4,
                );
            }
            self.scene_cache.last_shadow_prep_ms = shadow_t0.elapsed().as_secs_f64() * 1000.0;
            ctx.profiler.record_scope(
                "vulkan.world_extract",
                "Render",
                self.scene_cache.last_world_extract_ms,
            );
            ctx.profiler.record_scope(
                "vulkan.batch_update",
                "Render",
                self.scene_cache.last_batch_update_ms,
            );
            ctx.profiler.record_scope(
                "vulkan.shadow_record",
                "Render",
                self.scene_cache.last_shadow_prep_ms,
            );

            let clear_values = [
                vk::ClearValue {
                    color: vk::ClearColorValue {
                        float32: [
                            self.settings.sky_color[0] * 0.35,
                            self.settings.sky_color[1] * 0.35,
                            self.settings.sky_color[2] * 0.45,
                            1.0,
                        ],
                    },
                },
                vk::ClearValue {
                    depth_stencil: vk::ClearDepthStencilValue {
                        depth: 1.0,
                        stencil: 0,
                    },
                },
            ];

            ctx.profiler
                .set_shadow_work(shadow_triangles, self.scene_cache.last_shadow_draw_calls);
            let hdr = self.raster_resolve.as_ref().filter(|_|resolve_enabled);
            let pipeline_fill = hdr.map_or(self.pipeline_fill, |r|r.hdr_fill);
            let pipeline_depth_prepass = hdr.map(|r| r.hdr_depth_prepass);
            let pipeline_fill_early_z = hdr.map(|r| r.hdr_fill_early_z);
            let pipeline_wireframe = hdr.map_or(self.pipeline_wireframe, |r|r.hdr_wire);
            let pipeline_vfx_alpha = hdr.map_or(self.pipeline_vfx_alpha, |r|r.hdr_alpha);
            let pipeline_vfx_additive = hdr.map_or(self.pipeline_vfx_additive, |r|r.hdr_add);
            let sky_pipeline = hdr.map_or(self.sky_pipeline, |r|r.hdr_sky);
            let (scene_pass, scene_fb) =
                match self.raster_resolve.as_mut().filter(|_| resolve_enabled) {
                    Some(resolve) => {
                        resolve.begin_scene(cmd);
                        (resolve.scene_pass, resolve.scene_fb)
                    }
                    None => (self.render_pass, self.framebuffers[img_idx]),
                };
            let rp_info = vk::RenderPassBeginInfo::default()
                .render_pass(scene_pass)
                .framebuffer(scene_fb)
                .render_area(vk::Rect2D {
                    offset: vk::Offset2D { x: 0, y: 0 },
                    extent: internal,
                })
                .clear_values(&clear_values);

            self.device
                .cmd_begin_render_pass(cmd, &rp_info, vk::SubpassContents::INLINE);

            let scene_viewport = vk::Viewport {
                x: vp_x,
                y: vp_y,
                width: vp_w,
                height: vp_h,
                min_depth: 0.0,
                max_depth: 1.0,
            };
            let scene_scissor = vk::Rect2D {
                offset: vk::Offset2D {
                    x: vp_x.max(0.0) as i32,
                    y: vp_y.max(0.0) as i32,
                },
                extent: vk::Extent2D {
                    width: (vp_w as u32).min(self.extent.width),
                    height: (vp_h as u32).min(self.extent.height),
                },
            };
            let full_viewport = vk::Viewport {
                x: 0.0,
                y: 0.0,
                width: self.extent.width as f32,
                height: self.extent.height as f32,
                min_depth: 0.0,
                max_depth: 1.0,
            };
            self.device.cmd_set_viewport(cmd, 0, &[scene_viewport]);
            self.device.cmd_set_scissor(cmd, 0, &[scene_scissor]);

            // Draw the pre-rendered plate with its depth mask, or draw the atmospheric sky.
            if self.prerendered_mode {
                self.device.cmd_bind_pipeline(
                    cmd,
                    vk::PipelineBindPoint::GRAPHICS,
                    self.pre_pipeline,
                );
                self.device.cmd_bind_descriptor_sets(
                    cmd,
                    vk::PipelineBindPoint::GRAPHICS,
                    self.pre_pipeline_layout,
                    0,
                    &[self.pre_desc_set],
                    &[],
                );
                self.device.cmd_draw(cmd, 3, 1, 0, 0);
            } else if !render_rtx && self.settings.view_mode != ViewportMode::Wireframe {
                self.device.cmd_bind_pipeline(
                    cmd,
                    vk::PipelineBindPoint::GRAPHICS,
                    sky_pipeline,
                );
                self.device.cmd_bind_descriptor_sets(
                    cmd,
                    vk::PipelineBindPoint::GRAPHICS,
                    self.sky_pipeline_layout,
                    0,
                    &[self.scene_desc_set],
                    &scene_dynamic_offsets,
                );
                let inv_vp = view_proj.inverse().to_cols_array_2d();
                self.device.cmd_push_constants(
                    cmd,
                    self.sky_pipeline_layout,
                    vk::ShaderStageFlags::FRAGMENT,
                    0,
                    bytemuck::bytes_of(&inv_vp),
                );
                self.device.cmd_draw(cmd, 3, 1, 0, 0);
            }

            if self.profile_gpu_passes {
                self.device.cmd_write_timestamp(
                    cmd,
                    vk::PipelineStageFlags::BOTTOM_OF_PIPE,
                    self.timestamp_query_pool,
                    query_base + 5,
                );
            }
            // 1. Draw 3D Scene (Fill or Wireframe pipeline depending on ViewportMode)
            let active_pipeline = if self.settings.view_mode == ViewportMode::Wireframe {
                pipeline_wireframe
            } else {
                pipeline_fill
            };
            self.device
                .cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, active_pipeline);
            self.device.cmd_bind_descriptor_sets(
                cmd,
                vk::PipelineBindPoint::GRAPHICS,
                self.scene_pipeline_layout,
                0,
                &[self.scene_desc_set],
                &scene_dynamic_offsets,
            );

            let mut draw_calls = 0u32;
            let mut dragon_geometry = Default::default();
            let mut state_binds = 0u32;
            let mut culled_entities = 0u32;
            let mut triangles = 0u64;
            let mut last_bound_ds = self.scene_desc_set;
            let mut last_bound_vb: Option<vk::Buffer> = None;
            // Always bind Set 1 (GpuObjectData + visible_indices) once per frame when pipeline layout includes Set 1
            // so Vulkan descriptor validity holds across GPU-driven, traditional fallback, and VFX draws (Mandato 11D §2 & §3).
            if let Some(ref gdp) = self.gpu_driven_pass {
                let set1 = gdp.graphics_desc_set(slot);
                self.device.cmd_bind_descriptor_sets(
                    cmd,
                    vk::PipelineBindPoint::GRAPHICS,
                    self.scene_pipeline_layout,
                    1,
                    &[set1],
                    &[],
                );
            }

            // Mandato 45 WS01: Adaptive Vertex-Only Depth Prepass + 100% Hardware Early-Z Opaque PBR!
            if !render_rtx && gpu_driven_active {
                if let Some(ref mut gdp) = self.gpu_driven_pass {
                    let inst_pc = ObjectPush {
                        model: Mat4::IDENTITY.to_cols_array_2d(),
                        base_color: [1.0, 1.0, 1.0, 1.0],
                        pbr_params: [0.0, 0.5, 0.0, 1.0],
                        alpha_params: [0.0; 4],
                        emissive_flags: [0.0, 0.0, 0.0, -1.0], // < -0.5 => read per-instance GpuObjectData from Set 1!
                    };
                    self.device.cmd_push_constants(
                        cmd,
                        self.scene_pipeline_layout,
                        vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT,
                        0,
                        bytemuck::bytes_of(&inst_pc),
                    );

                    let batches = &self.scene_cache.cached_batches;
                    let use_depth_prepass = self.settings.view_mode != ViewportMode::Wireframe
                        && pipeline_depth_prepass.is_some()
                        && self.scene_cache.cached_gpu_objects.len() >= 128;

                    if use_depth_prepass {
                        if let Some(pre_pipe) = pipeline_depth_prepass {
                            self.device.cmd_bind_pipeline(
                                cmd,
                                vk::PipelineBindPoint::GRAPHICS,
                                pre_pipe,
                            );
                            let mut bi = 0usize;
                            while bi < batches.len() {
                                let b = &batches[bi];
                                if b.is_transparent || b.is_masked {
                                    bi += 1;
                                    continue;
                                }
                                let mut run_len = 1u32;
                                if gdp.multi_draw_indirect_supported {
                                    while bi + (run_len as usize) < batches.len() {
                                        let next = &batches[bi + (run_len as usize)];
                                        if !next.is_transparent
                                            && !next.is_masked
                                            && next.vb == b.vb
                                            && next.ib == b.ib
                                            && next.index_type == b.index_type
                                        {
                                            run_len += 1;
                                        } else {
                                            break;
                                        }
                                    }
                                }
                                let vb = b
                                    .skinned_mesh
                                    .as_ref()
                                    .and_then(|name| self.mesh_cache.get(name))
                                    .map_or(b.vb, |mesh| mesh.vertex_buffer(slot));
                                if last_bound_vb != Some(vb) {
                                    self.device.cmd_bind_vertex_buffers(cmd, 0, &[vb], &[0]);
                                    self.device
                                        .cmd_bind_index_buffer(cmd, b.ib, 0, b.index_type);
                                    last_bound_vb = Some(vb);
                                }
                                gdp.record_draw_indexed_indirect(
                                    &self.device,
                                    cmd,
                                    slot,
                                    bi as u32,
                                    run_len,
                                );
                                bi += run_len as usize;
                            }
                            last_bound_vb = None;
                        }
                    }

                    let opaque_pipe = if self.settings.view_mode != ViewportMode::Wireframe {
                        pipeline_fill_early_z.unwrap_or(active_pipeline)
                    } else {
                        active_pipeline
                    };
                    let mut cur_pipe = vk::Pipeline::null();
                    let mut bi = 0usize;
                    while bi < batches.len() {
                        let b = &batches[bi];
                        let want_pipe = if b.is_masked || b.is_transparent {
                            active_pipeline
                        } else {
                            opaque_pipe
                        };
                        if cur_pipe != want_pipe {
                            self.device.cmd_bind_pipeline(
                                cmd,
                                vk::PipelineBindPoint::GRAPHICS,
                                want_pipe,
                            );
                            cur_pipe = want_pipe;
                            state_binds += 1;
                        }
                        // Merge consecutive batches with identical (is_masked, ds, vb, ib, index_type) into a SINGLE Multi-Draw Indirect call!
                        let mut run_len = 1u32;
                        if gdp.multi_draw_indirect_supported {
                            while bi + (run_len as usize) < batches.len() {
                                let next = &batches[bi + (run_len as usize)];
                                if next.is_masked == b.is_masked
                                    && next.is_transparent == b.is_transparent
                                    && next.ds == b.ds
                                    && next.vb == b.vb
                                    && next.ib == b.ib
                                    && next.index_type == b.index_type
                                {
                                    run_len += 1;
                                } else {
                                    break;
                                }
                            }
                        }
                        if b.ds != last_bound_ds {
                            self.device.cmd_bind_descriptor_sets(
                                cmd,
                                vk::PipelineBindPoint::GRAPHICS,
                                self.scene_pipeline_layout,
                                0,
                                &[b.ds],
                                &scene_dynamic_offsets,
                            );
                            last_bound_ds = b.ds;
                            state_binds += 1;
                        }
                        let vb = b
                            .skinned_mesh
                            .as_ref()
                            .and_then(|name| self.mesh_cache.get(name))
                            .map_or(b.vb, |mesh| mesh.vertex_buffer(slot));
                        if last_bound_vb != Some(vb) {
                            self.device.cmd_bind_vertex_buffers(cmd, 0, &[vb], &[0]);
                            self.device
                                .cmd_bind_index_buffer(cmd, b.ib, 0, b.index_type);
                            last_bound_vb = Some(vb);
                            state_binds += 1;
                        }
                        gdp.record_draw_indexed_indirect(
                            &self.device,
                            cmd,
                            slot,
                            bi as u32,
                            run_len,
                        );
                        draw_calls += 1;
                        bi += run_len as usize;
                    }
                    if cur_pipe != active_pipeline {
                        self.device.cmd_bind_pipeline(
                            cmd,
                            vk::PipelineBindPoint::GRAPHICS,
                            active_pipeline,
                        );
                    }
                    // Readback reflects a completed frame slot. Candidate counts
                    // across all LOD commands would double-count the same objects.
                    triangles += gdp.last_gpu_drawn_triangles;
                    gdp.last_vulkan_draw_calls = draw_calls;
                    gdp.last_state_binds = state_binds;
                    culled_entities = gdp
                        .last_dispatched_instances
                        .saturating_sub(gdp.last_gpu_visible_instances);
                }

            }

            // Preserve cached indices for Hi-Z. Order only the transparent tail by
            // camera-space depth, including direct draws on the indirect path.
            let items = &self.scene_cache.cached_draw_items;
            let fallback = &self.scene_cache.cached_fallback_indices;
            let count = if render_rtx { 0 } else if gpu_driven_active { fallback.len() } else { items.len() };
            let index_at = |i: usize| if gpu_driven_active { fallback[i] } else { i };
            let direction = (camera.target - cam_pos).normalize_or_zero();
            let mut transparent = Vec::new();
            for pass in 0..2 {
                if pass == 1 {
                    if self.profile_gpu_passes {
                        self.device.cmd_write_timestamp(
                            cmd,
                            vk::PipelineStageFlags::BOTTOM_OF_PIPE,
                            self.timestamp_query_pool,
                            query_base + 6,
                        );
                    }
                    if transparent.is_empty() {
                        break;
                    }
                    transparent.sort_by(|a: &(f32, usize), b| b.0.total_cmp(&a.0));
                    if self.settings.view_mode != ViewportMode::Wireframe {
                        self.device.cmd_bind_pipeline(
                            cmd,
                            vk::PipelineBindPoint::GRAPHICS,
                            pipeline_vfx_alpha,
                        );
                        state_binds += 1;
                    }
                }
                let prev_hiz_vis: &[u32] = self
                    .live_compute_passes
                    .as_ref()
                    .filter(|_| reusable_hiz)
                    .map(|lp| lp.last_hiz_visibility.as_slice())
                    .unwrap_or(&[]);
                let draws = if pass == 0 { count } else { transparent.len() };
                for i in 0..draws {
                    let item_idx = if pass == 0 { index_at(i) } else { transparent[i].1 };
                    let item = &items[item_idx];
                    if pass == 0 && item.translucent {
                        transparent.push(((item.world_center - cam_pos).dot(direction), item_idx));
                        continue;
                    }
                    if !sphere_in_frustum(&frustum_planes, item.world_center, item.world_radius) {
                        culled_entities += 1;
                        continue;
                    }
                    // Mandato 29 §2: Real Hi-Z GPU occlusion draw culling from completed previous frame!
                    if !gpu_driven_active && !item.translucent && !prev_hiz_vis.is_empty() {
                        if let Some(&vis) = prev_hiz_vis.get(item_idx) {
                            if vis == 0 {
                                culled_entities += 1;
                                continue;
                            }
                        }
                    }
                    if let Some(gm) = self.mesh_cache.get(&item.mesh_name) {
                        let ds = self
                            .material_textures
                            .get(&item.mat_name)
                            .map(|(_, _, _, d)| *d)
                            .unwrap_or(self.scene_desc_set);
                        if ds != last_bound_ds {
                            self.device.cmd_bind_descriptor_sets(
                                cmd,
                                vk::PipelineBindPoint::GRAPHICS,
                                self.scene_pipeline_layout,
                                0,
                                &[ds],
                                &scene_dynamic_offsets,
                            );
                            last_bound_ds = ds;
                            state_binds += 1;
                        }
                        let pc = ObjectPush {
                            model: item.model.to_cols_array_2d(),
                            base_color: item.color,
                            pbr_params: item.pbr_params,
                            emissive_flags: item.emissive_flags,
                            alpha_params: item.alpha_params,
                        };
                        self.device.cmd_push_constants(
                            cmd,
                            self.scene_pipeline_layout,
                            vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT,
                            0,
                            bytemuck::bytes_of(&pc),
                        );
                        let dist = item.world_center.distance(cam_pos);
                        let fov_scale = lod_distance_scale;
                        let prev_lod = self
                            .entity_lod_state
                            .get(&item.entity_id)
                            .copied()
                            .unwrap_or(0);
                        let (chosen_lod, lod_range) =
                            gm.select_lod_with_hysteresis(dist * fov_scale, prev_lod);
                        self.entity_lod_state.insert(item.entity_id, chosen_lod);

                        let vb = gm.vertex_buffer(slot);
                        if last_bound_vb != Some(vb) {
                            self.device.cmd_bind_vertex_buffers(cmd, 0, &[vb], &[0]);
                            self.device
                                .cmd_bind_index_buffer(cmd, gm.ib.buffer, 0, gm.index_type);
                            last_bound_vb = Some(vb);
                            state_binds += 1;
                        }
                        let (calls, submitted) = super::mesh_clusters::draw_mesh_ranges(
                            gm,
                            lod_range,
                            &frustum_planes,
                            item.model,
                            self.settings.vertex_snap_grid <= 0.0,
                            &mut dragon_geometry,
                            |first, count| self.device.cmd_draw_indexed(cmd, count, 1, first, 0, 0),
                        );
                        draw_calls += calls;
                        triangles += submitted;
                    }
                }
            }

            // 1b. Draw Niagara VFX Alpha Batch (Depth-Read-Only, Soft Smoke/Dust/Water/Decals)
            let vfx_pc = ObjectPush {
                model: Mat4::IDENTITY.to_cols_array_2d(),
                base_color: [1.0, 1.0, 1.0, 1.0],
                pbr_params: [0.0, 1.0, 1.0, 1.0],
                alpha_params: [0.0; 4],
                emissive_flags: [0.0, 0.0, 0.0, 6.0], // VFX_SHADING_MODEL in SCENE_WGSL
            };
            if let (Some(pvb), Some(pib)) = (
                self.frames[slot].particle_vb.raw(),
                self.frames[slot].particle_ib.raw(),
            ) {
                if !render_rtx && particle_index_count > 0 && !ssr_diagnostic {
                    self.device.cmd_bind_pipeline(
                        cmd,
                        vk::PipelineBindPoint::GRAPHICS,
                        if self.settings.view_mode == ViewportMode::Wireframe {
                            pipeline_wireframe
                        } else {
                            pipeline_vfx_alpha
                        },
                    );
                    self.device.cmd_push_constants(
                        cmd,
                        self.scene_pipeline_layout,
                        vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT,
                        0,
                        bytemuck::bytes_of(&vfx_pc),
                    );
                    self.device.cmd_bind_vertex_buffers(cmd, 0, &[pvb], &[0]);
                    self.device
                        .cmd_bind_index_buffer(cmd, pib, 0, vk::IndexType::UINT32);
                    self.device
                        .cmd_draw_indexed(cmd, particle_index_count, 1, 0, 0, 0);
                    draw_calls += 1;
                    state_binds += 1;
                    triangles += (particle_index_count / 3) as u64;
                }
            }

            // 1c. Draw Niagara VFX Order-Independent Additive Batch (Fire, Sparks, Beams, Ribbons, Anime Auras & SDF Magic Circles)
            if let (Some(avb), Some(aib)) = (
                self.frames[slot].particle_add_vb.raw(),
                self.frames[slot].particle_add_ib.raw(),
            ) {
                if !render_rtx && particle_add_index_count > 0 && !ssr_diagnostic {
                    self.device.cmd_bind_pipeline(
                        cmd,
                        vk::PipelineBindPoint::GRAPHICS,
                        if self.settings.view_mode == ViewportMode::Wireframe {
                            pipeline_wireframe
                        } else {
                            pipeline_vfx_additive
                        },
                    );
                    self.device.cmd_push_constants(
                        cmd,
                        self.scene_pipeline_layout,
                        vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT,
                        0,
                        bytemuck::bytes_of(&vfx_pc),
                    );
                    self.device.cmd_bind_vertex_buffers(cmd, 0, &[avb], &[0]);
                    self.device
                        .cmd_bind_index_buffer(cmd, aib, 0, vk::IndexType::UINT32);
                    self.device
                        .cmd_draw_indexed(cmd, particle_add_index_count, 1, 0, 0, 0);
                    draw_calls += 1;
                    state_binds += 1;
                    triangles += (particle_add_index_count / 3) as u64;
                }
            }
            ctx.profiler.set_render_batch_stats(
                draw_calls,
                triangles,
                state_binds,
                culled_entities,
            );

            if self.profile_gpu_passes {
                self.device.cmd_write_timestamp(
                    cmd,
                    vk::PipelineStageFlags::BOTTOM_OF_PIPE,
                    self.timestamp_query_pool,
                    query_base + 7,
                );
            }
            let mut live_hiz_ran = false;
            let mut live_ssr_ran = false;
            let mut live_half_res_vfx_ran = false;
            let mut live_clustered = false;
            let mut live_hybrid_compose_ran = false;
            if let Some(resolve) = self.raster_resolve.as_mut().filter(|_| resolve_enabled) {
                self.device.cmd_end_render_pass(cmd);
                // Mandato 26-C P1/P2/P5: Dispatch live GPU Hi-Z, SSR, and Half-Res Bilateral VFX passes
                // directly on the live scene color + depth buffers before temporal resolve!
                let res_ext = resolve.extent();
                let need_new = self
                    .live_compute_passes
                    .as_ref()
                    .map(|lp| lp.extent() != res_ext)
                    .unwrap_or(true);
                if need_new {
                    if let Some(old) = self.live_compute_passes.take() {
                        resolve.bind_live_outputs(None, None, None, &self.frames)?;
                        let fences: Vec<_> =
                            self.frames.iter().map(|frame| frame.in_flight).collect();
                        self.device.wait_for_fences(&fences, true, u64::MAX)?;
                        old.destroy();
                    }
                    if let Ok(lp) = super::live_passes::LiveFrameComputePasses::new(
                        &self.instance,
                        self.physical_device,
                        &self.device,
                        res_ext,
                        self.pipeline_cache,
                    ) {
                        self.live_compute_passes = Some(lp);
                    }
                }
                if let Some(lp) = self.live_compute_passes.as_mut() {
                    lp.poll_last_hiz_counters();
                    let hiz_objs: Vec<super::live_passes::LiveHiZObjectPod> = self
                        .scene_cache
                        .cached_draw_items
                        .iter()
                        .take(65_536)
                        .enumerate()
                        .map(|(i, item)| super::live_passes::LiveHiZObjectPod {
                            sphere_world: [
                                item.world_center.x,
                                item.world_center.y,
                                item.world_center.z,
                                item.world_radius.max(0.25),
                            ],
                            object_id_and_flags: [
                                i as u32,
                                if item.translucent
                                    || self
                                        .mesh_cache
                                        .get(&item.mesh_name)
                                        .is_some_and(|m| m.skin.is_some())
                                {
                                    1
                                } else {
                                    0
                                },
                                0,
                                0,
                            ],
                        })
                        .collect();
                    // Mandato 41 WS06: Run SSR both in diagnostic mode (SsrConfidence) and in real beauty mode when enabled!
                    let run_ssr_live = ssr_diagnostic || (self.settings.ssr_enabled && self.settings.raster_detail.reflections && raster_3d && self.settings.view_mode == ViewportMode::Lit);
                    let ssr_beauty_mode = run_ssr_live && !ssr_diagnostic;
                    if let Ok((h_ok, s_ok, v_ok, hyb_ok)) = lp.record_live_passes(
                        cmd,
                        resolve.scene_color_view(),
                        resolve.scene_depth_view(),
                        resolve.surface_views(),
                        stable_view_proj,
                        camera.view_matrix(),
                        camera.projection_matrix_vulkan(vp_w / vp_h.max(1.0)),
                        [vp_x, vp_y, vp_w, vp_h],
                        camera.position,
                        (camera.target - camera.position).normalize_or_zero(),
                        &hiz_objs,
                        run_ssr_live,
                        ssr_beauty_mode,
                        false,
                        false,
                        self.frame_counter as u32,
                    ) {
                        live_hiz_ran = h_ok;
                        lp.last_hiz_frame = self.frame_counter;
                        live_ssr_ran = s_ok;
                        live_half_res_vfx_ran = v_ok;
                        live_hybrid_compose_ran = hyb_ok;
                        #[cfg(all(windows, target_pointer_width = "64"))]
                        let xess_out_view = if xess_active_extent.is_some() {
                            self.xess_upscaler.as_ref().and_then(|x| x.output_view())
                        } else {
                            None
                        };
                        #[cfg(not(all(windows, target_pointer_width = "64")))]
                        let xess_out_view: Option<vk::ImageView> = None;

                        // Mandato 45 WS02+WS03+WS04: Dispatch GPU Compute Tiled/Clustered Lighting (32..1024 lights)
                        // & Scalable GI (32..256 probes / 64 occluders) when overflow entries exist!
                        let mut clustered_out_view: Option<vk::ImageView> = None;
                        if (!overflow_clustered_lights.is_empty() || !overflow_gi_probes.is_empty())
                            && self.settings.view_mode == ViewportMode::Lit
                            && !ssr_diagnostic
                        {
                            let need_clp = self
                                .clustered_lighting_pass
                                .as_ref()
                                .map(|c| c.extent() != res_ext)
                                .unwrap_or(true);
                            if need_clp {
                                if let Some(old_c) = self.clustered_lighting_pass.take() {
                                    resolve.bind_live_outputs(None, None, None, &self.frames)?;
                                    let fences: Vec<_> =
                                        self.frames.iter().map(|frame| frame.in_flight).collect();
                                    self.device.wait_for_fences(&fences, true, u64::MAX)?;
                                    old_c.destroy();
                                }
                                if let Ok(clp) =
                                    super::clustered_lighting_pass::ClusteredLightingPass::new(
                                        &self.instance,
                                        self.physical_device,
                                        &self.device,
                                        res_ext,
                                        self.pipeline_cache,
                                    )
                                {
                                    self.clustered_lighting_pass = Some(clp);
                                }
                            }
                            if let Some(clp) = self.clustered_lighting_pass.as_mut() {
                                let [diff_v, spec_v] = resolve.diffuse_specular_views();
                                if clp
                                    .record(
                                        cmd,
                                        resolve.scene_depth_view(),
                                        resolve.surface_views()[0],
                                        diff_v,
                                        spec_v,
                                        stable_view_proj,
                                        camera.view_matrix(),
                                        camera.projection_matrix_vulkan(vp_w / vp_h.max(1.0)),
                                        camera.position,
                                        [vp_x, vp_y, vp_w, vp_h],
                                        &overflow_clustered_lights,
                                        &overflow_gi_probes,
                                        &all_gi_occs,
                                    )
                                    .is_ok()
                                {
                                    clustered_out_view = Some(clp.output_view());
                                    live_clustered = true;
                                }
                            }
                        }

                        resolve.bind_live_outputs(
                            if s_ok { Some(lp.ssr_out_view()) } else { None },
                            xess_out_view.or_else(|| {
                                if hyb_ok {
                                    Some(lp.hybrid_hdr_out_view())
                                } else {
                                    None
                                }
                            }),
                            clustered_out_view.or_else(|| {
                                if v_ok {
                                    Some(lp.vfx_upsampled_view())
                                } else {
                                    None
                                }
                            }),
                            &self.frames,
                        )?;
                    }
                }
                let current = super::raster_resolve::HistoryCamera {
                    matrix: view_proj,
                    stable: stable_view_proj,
                    viewport: [vp_x, vp_y, vp_w, vp_h],
                    eye: camera.position,
                    direction: (camera.target - camera.position).normalize_or_zero(),
                    fov: camera.fov_degrees,
                    configuration: [
                        self.settings.view_mode as u32,
                        self.settings.tone_mapper as u32,
                        self.settings.ablation_bitmask(),
                        self.settings.vertex_snap_grid.to_bits(),
                    ],
                    asset_versions: [mesh_ver, mat_rev],
                    world: world_id,
                    lighting: [
                        self.settings.effective_exposure(),
                        environment.sun_intensity,
                        environment.gi_intensity,
                        self.settings.fog_density,
                    ],
                };
                let ssr_weight = if live_ssr_ran {
                    1.0
                } else {
                    0.0
                };
                let hybrid_weight = if xess_active_extent.is_some() {
                    0.0
                } else if live_hybrid_compose_ran {
                    0.35
                } else {
                    0.0
                };
                let vfx_weight = if live_clustered || live_half_res_vfx_ran { 1.0 } else { 0.0 };
                let eff_exp = self.settings.effective_exposure();
                let ts_ns = self.timestamp_period_ns;
                self.last_xess_gpu_ms = 0.0;
                #[cfg(all(windows, target_pointer_width = "64"))]
                let xess_arg = match (self.xess_upscaler.as_mut(), xess_jitter_xy) {
                    (Some(xup), Some(jxy)) if xess_active_extent.is_some() => {
                        Some((xup, jxy, eff_exp, ts_ns, &mut self.last_xess_gpu_ms))
                    }
                    _ => None,
                };
                resolve.record(
                    cmd,
                    img_idx,
                    aa,
                    self.settings.raster_temporal_debug,
                    current,
                    self.settings.temporal_sharpen,
                    !scene_unchanged,
                    &self.scene_cache.cached_draw_items,
                    &self.mesh_cache,
                    slot,
                    pose_frame,
                    self.settings.vertex_snap_grid > 1.0,
                    output_viewport,
                    internal,
                    ssr_diagnostic,
                    ssr_weight,
                    hybrid_weight,
                    vfx_weight,
                    scene_dyn_off,
                    #[cfg(all(windows, target_pointer_width = "64"))]
                    xess_arg,
                );
                let overlay = vk::RenderPassBeginInfo::default()
                    .render_pass(self.ui_overlay_render_pass)
                    .framebuffer(self.framebuffers[img_idx])
                    .render_area(vk::Rect2D::default().extent(self.extent));
                self.device
                    .cmd_begin_render_pass(cmd, &overlay, vk::SubpassContents::INLINE);
            }
            // 2. Draw UI overlays through the shared Vulkan pipeline (full window viewport).
            self.device.cmd_write_timestamp(
                cmd,
                vk::PipelineStageFlags::BOTTOM_OF_PIPE,
                self.timestamp_query_pool,
                query_base + 1,
            );
            self.device.cmd_set_viewport(cmd, 0, &[full_viewport]);
            if let (true, Some(vb), Some(ib)) = (
                has_ui_geometry,
                self.frames[slot].ui_vb.raw(),
                self.frames[slot].ui_ib.raw(),
            ) {
                self.device.cmd_bind_pipeline(
                    cmd,
                    vk::PipelineBindPoint::GRAPHICS,
                    self.ui_pipeline,
                );
                self.device.cmd_bind_vertex_buffers(cmd, 0, &[vb], &[0]);
                self.device
                    .cmd_bind_index_buffer(cmd, ib, 0, vk::IndexType::UINT32);
                let screen = [
                    self.extent.width as f32 / pixels_per_point,
                    self.extent.height as f32 / pixels_per_point,
                ];
                self.device.cmd_push_constants(
                    cmd,
                    self.ui_pipeline_layout,
                    vk::ShaderStageFlags::VERTEX,
                    0,
                    bytemuck::bytes_of(&screen),
                );
                let retained_draws = match ui {
                    UiFrame::Egui(_) => None,
                    UiFrame::Retained { paint, textures } => Some((paint.batches(), textures)),
                };
                let native_draws = retained_draws.into_iter().flat_map(|(batches, textures)| {
                    batches.iter().filter_map(move |batch| {
                        let &(_, texture) =
                            textures.iter().find(|&(id, _)| *id == batch.texture_id)?;
                        let clip = batch.clip_rect;
                        Some(UiDraw {
                            clip: [clip.x, clip.y, clip.x + clip.width, clip.y + clip.height],
                            texture,
                            index_count: batch.index_count,
                            first_index: batch.index_offset,
                            vertex_offset: 0,
                        })
                    })
                });
                for draw in self.ui_scratch_draws.iter().copied().chain(native_draws) {
                    let scissor = ui_scissor(draw.clip, pixels_per_point, self.extent);
                    if scissor.extent.width == 0 || scissor.extent.height == 0 {
                        continue;
                    }
                    if let Some(tex) = self.ui_textures.get(&draw.texture) {
                        self.device.cmd_set_scissor(cmd, 0, &[scissor]);
                        self.device.cmd_bind_descriptor_sets(
                            cmd,
                            vk::PipelineBindPoint::GRAPHICS,
                            self.ui_pipeline_layout,
                            0,
                            &[tex.descriptor_set],
                            &[],
                        );
                        self.device.cmd_draw_indexed(
                            cmd,
                            draw.index_count,
                            1,
                            draw.first_index,
                            draw.vertex_offset,
                            0,
                        );
                    }
                }
            }

            self.device.cmd_end_render_pass(cmd);
            // Mandato 21 Part VII P0 #1 — Live Production Hybrid/Full RTX Composition directly in the main frame loop!
            // Always active even when UI/HUD/Gizmos are present (never gated on `ui_scratch_draws.is_empty()`!).
            let mut rtx_frame = None;
            self.last_rtx_gpu_ms = 0.0;
            if render_rtx {
                let budget = match self.settings.rtx_production_mode {
                    super::rtx_production::RtxProductionMode::FullRtReference => {
                        super::rtx_production::RayBudgetPreset::HighQuality
                    }
                    _ => self.settings.rtx_ray_budget,
                };
                let (rw, rh) = (self.extent.width, self.extent.height);
                let rtx_scale = self.settings.render_scale.clamp(0.35, 1.0);
                let use_rtx_upscale = rtx_scale < 0.995 && !self.uses_rtx_dynamic_geometry();
                let rtx_result = if use_rtx_upscale {
                    self.render_production_rtx_tsr_reconstructed_frame(
                        ctx,
                        camera,
                        rw,
                        rh,
                        rtx_scale,
                        0.25,
                        budget,
                        None,
                    )
                    .map(|m| (m.gpu_total_ms, m.internal_metrics.gpu_actual_rays_traced, m.internal_metrics.profiler.active_local_lights))
                } else {
                    self.render_production_rtx_with_skins(
                        ctx,
                        camera,
                        rw,
                        rh,
                        budget,
                        self.settings.rtx_temporal_denoise,
                        false,
                        None,
                        Some(slot),
                    )
                    .map(|m| (m.gpu_total_ms, m.gpu_actual_rays_traced, m.profiler.active_local_lights))
                };
                let rtx_metrics = match rtx_result {
                    Ok(metrics) => Some(metrics),
                    // Never fall through to vertex buffers that were not written.
                    Err(error) if self.uses_rtx_dynamic_geometry() => return Err(error),
                    Err(_) => None,
                };
                if let Some((gpu_total_ms, rays_traced, active_lights)) = rtx_metrics {
                    self.last_rtx_gpu_ms = gpu_total_ms;
                    let src_opt = if use_rtx_upscale {
                        self.prod_rtx.as_ref().and_then(|p| p.tsr_output_buffer())
                    } else {
                        self.prod_rtx.as_ref().and_then(|p| p.bgra_output_buffer())
                    };
                    if let Some((src_buf, bw, bh)) = src_opt {
                        if bw == rw && bh == rh {
                            rtx_frame = Some((rays_traced, active_lights));
                            let sc_img = self.swapchain_images[img_idx];
                            let to_dst = [vk::ImageMemoryBarrier::default()
                                .old_layout(vk::ImageLayout::PRESENT_SRC_KHR)
                                .new_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
                                .src_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE)
                                .dst_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                                .image(sc_img)
                                .subresource_range(vk::ImageSubresourceRange {
                                    aspect_mask: vk::ImageAspectFlags::COLOR,
                                    base_mip_level: 0,
                                    level_count: 1,
                                    base_array_layer: 0,
                                    layer_count: 1,
                                })];
                            self.device.cmd_pipeline_barrier(
                                cmd,
                                vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT,
                                vk::PipelineStageFlags::TRANSFER,
                                vk::DependencyFlags::empty(),
                                &[],
                                &[],
                                &to_dst,
                            );
                            let region = [vk::BufferImageCopy::default()
                                .image_subresource(vk::ImageSubresourceLayers {
                                    aspect_mask: vk::ImageAspectFlags::COLOR,
                                    mip_level: 0,
                                    base_array_layer: 0,
                                    layer_count: 1,
                                })
                                .image_extent(vk::Extent3D {
                                    width: rw,
                                    height: rh,
                                    depth: 1,
                                })];
                            // The earlier RTX submit on this graphics queue makes src_buf visible to transfer reads.
                            self.device.cmd_copy_buffer_to_image(
                                cmd,
                                src_buf,
                                sc_img,
                                vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                                &region,
                            );
                            let to_pres = [vk::ImageMemoryBarrier::default()
                                .old_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
                                .new_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
                                .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                                .dst_access_mask(
                                    vk::AccessFlags::COLOR_ATTACHMENT_WRITE
                                        | vk::AccessFlags::COLOR_ATTACHMENT_READ,
                                )
                                .image(sc_img)
                                .subresource_range(vk::ImageSubresourceRange {
                                    aspect_mask: vk::ImageAspectFlags::COLOR,
                                    base_mip_level: 0,
                                    level_count: 1,
                                    base_array_layer: 0,
                                    layer_count: 1,
                                })];
                            self.device.cmd_pipeline_barrier(
                                cmd,
                                vk::PipelineStageFlags::TRANSFER,
                                vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT,
                                vk::DependencyFlags::empty(),
                                &[],
                                &[],
                                &to_pres,
                            );
                            // Composite UI / HUD / Gizmos directly OVER the RTX frame using LOAD_OP_LOAD!
                            let ov_rp = vk::RenderPassBeginInfo::default()
                                .render_pass(self.ui_overlay_render_pass)
                                .framebuffer(self.framebuffers[img_idx])
                                .render_area(vk::Rect2D {
                                    offset: vk::Offset2D { x: 0, y: 0 },
                                    extent: self.extent,
                                });
                            self.device.cmd_begin_render_pass(
                                cmd,
                                &ov_rp,
                                vk::SubpassContents::INLINE,
                            );
                            let vp = vk::Viewport {
                                x: 0.0,
                                y: 0.0,
                                width: self.extent.width as f32,
                                height: self.extent.height as f32,
                                min_depth: 0.0,
                                max_depth: 1.0,
                            };
                            self.device.cmd_set_viewport(cmd, 0, &[vp]);
                            if !ssr_diagnostic
                                && (particle_index_count > 0 || particle_add_index_count > 0)
                            {
                                let vx = output_viewport[0].max(0.0);
                                let vy = output_viewport[1].max(0.0);
                                let vw = output_viewport[2].clamp(1.0, self.extent.width as f32);
                                let vh = output_viewport[3].clamp(1.0, self.extent.height as f32);
                                let vfx_vp = vk::Viewport {
                                    x: vx,
                                    y: vy,
                                    width: vw,
                                    height: vh,
                                    min_depth: 0.0,
                                    max_depth: 1.0,
                                };
                                let sc_x = (vx.floor() as i32).clamp(0, self.extent.width as i32);
                                let sc_y = (vy.floor() as i32).clamp(0, self.extent.height as i32);
                                let sc_w = (vw.round() as u32).min(self.extent.width.saturating_sub(sc_x as u32)).max(1);
                                let sc_h = (vh.round() as u32).min(self.extent.height.saturating_sub(sc_y as u32)).max(1);
                                let vfx_sc = vk::Rect2D {
                                    offset: vk::Offset2D { x: sc_x, y: sc_y },
                                    extent: vk::Extent2D { width: sc_w, height: sc_h },
                                };
                                self.device.cmd_set_viewport(cmd, 0, &[vfx_vp]);
                                self.device.cmd_set_scissor(cmd, 0, &[vfx_sc]);
                                self.device.cmd_bind_descriptor_sets(
                                    cmd,
                                    vk::PipelineBindPoint::GRAPHICS,
                                    self.scene_pipeline_layout,
                                    0,
                                    &[self.scene_desc_set],
                                    &scene_dynamic_offsets,
                                );
                                if let Some(ref gdp) = self.gpu_driven_pass {
                                    self.device.cmd_bind_descriptor_sets(
                                        cmd,
                                        vk::PipelineBindPoint::GRAPHICS,
                                        self.scene_pipeline_layout,
                                        1,
                                        &[gdp.graphics_desc_set(slot)],
                                        &[],
                                    );
                                }
                                self.device.cmd_push_constants(
                                    cmd,
                                    self.scene_pipeline_layout,
                                    vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT,
                                    0,
                                    bytemuck::bytes_of(&vfx_pc),
                                );
                                if let (Some(pvb), Some(pib)) = (
                                    self.frames[slot].particle_vb.raw(),
                                    self.frames[slot].particle_ib.raw(),
                                ) {
                                    if particle_index_count > 0 {
                                        self.device.cmd_bind_pipeline(
                                            cmd,
                                            vk::PipelineBindPoint::GRAPHICS,
                                            self.pipeline_vfx_overlay_alpha,
                                        );
                                        self.device.cmd_bind_vertex_buffers(cmd, 0, &[pvb], &[0]);
                                        self.device.cmd_bind_index_buffer(
                                            cmd,
                                            pib,
                                            0,
                                            vk::IndexType::UINT32,
                                        );
                                        self.device.cmd_draw_indexed(
                                            cmd,
                                            particle_index_count,
                                            1,
                                            0,
                                            0,
                                            0,
                                        );
                                    }
                                }
                                if let (Some(avb), Some(aib)) = (
                                    self.frames[slot].particle_add_vb.raw(),
                                    self.frames[slot].particle_add_ib.raw(),
                                ) {
                                    if particle_add_index_count > 0 {
                                        self.device.cmd_bind_pipeline(
                                            cmd,
                                            vk::PipelineBindPoint::GRAPHICS,
                                            self.pipeline_vfx_overlay_additive,
                                        );
                                        self.device.cmd_bind_vertex_buffers(cmd, 0, &[avb], &[0]);
                                        self.device.cmd_bind_index_buffer(
                                            cmd,
                                            aib,
                                            0,
                                            vk::IndexType::UINT32,
                                        );
                                        self.device.cmd_draw_indexed(
                                            cmd,
                                            particle_add_index_count,
                                            1,
                                            0,
                                            0,
                                            0,
                                        );
                                    }
                                }
                                self.device.cmd_set_viewport(cmd, 0, &[vp]);
                                let full_sc = vk::Rect2D {
                                    offset: vk::Offset2D { x: 0, y: 0 },
                                    extent: self.extent,
                                };
                                self.device.cmd_set_scissor(cmd, 0, &[full_sc]);
                            }
                            if !self.ui_scratch_draws.is_empty() {
                                if let (Some(vb), Some(ib)) =
                                    (self.frames[slot].ui_vb.raw(), self.frames[slot].ui_ib.raw())
                                {
                                    self.device.cmd_bind_pipeline(
                                        cmd,
                                        vk::PipelineBindPoint::GRAPHICS,
                                        self.ui_pipeline,
                                    );
                                    self.device.cmd_bind_vertex_buffers(cmd, 0, &[vb], &[0]);
                                    self.device.cmd_bind_index_buffer(
                                        cmd,
                                        ib,
                                        0,
                                        vk::IndexType::UINT32,
                                    );
                                    let screen = [
                                        self.extent.width as f32 / pixels_per_point,
                                        self.extent.height as f32 / pixels_per_point,
                                    ];
                                    self.device.cmd_push_constants(
                                        cmd,
                                        self.ui_pipeline_layout,
                                        vk::ShaderStageFlags::VERTEX,
                                        0,
                                        bytemuck::bytes_of(&screen),
                                    );
                                    for draw in self.ui_scratch_draws.iter().copied() {
                                        let scissor =
                                            ui_scissor(draw.clip, pixels_per_point, self.extent);
                                        if scissor.extent.width == 0 || scissor.extent.height == 0 {
                                            continue;
                                        }
                                        if let Some(tex) = self.ui_textures.get(&draw.texture) {
                                            self.device.cmd_set_scissor(cmd, 0, &[scissor]);
                                            self.device.cmd_bind_descriptor_sets(
                                                cmd,
                                                vk::PipelineBindPoint::GRAPHICS,
                                                self.ui_pipeline_layout,
                                                0,
                                                &[tex.descriptor_set],
                                                &[],
                                            );
                                            self.device.cmd_draw_indexed(
                                                cmd,
                                                draw.index_count,
                                                1,
                                                draw.first_index,
                                                draw.vertex_offset,
                                                0,
                                            );
                                        }
                                    }
                                }
                            }
                            self.device.cmd_end_render_pass(cmd);
                        }
                    }
                }
            }
            self.device.cmd_write_timestamp(
                cmd,
                vk::PipelineStageFlags::BOTTOM_OF_PIPE,
                self.timestamp_query_pool,
                query_base + 2,
            );
            let motion_source = self
                .raster_resolve
                .as_ref()
                .filter(|_| resolve_enabled && aa == RasterAa::Taa)
                .and_then(|resolve| resolve.motion_image().map(|image| (image, internal)));
            let hdr_source = self.raster_resolve.as_ref()
                .filter(|_|resolve_enabled && self.settings.view_mode == ViewportMode::Lit)
                .and_then(|r|r.hdr_image().map(|image|(image,internal)));
            let resolved_hdr_source = self.raster_resolve.as_ref()
                .filter(|_|resolve_enabled && self.settings.view_mode == ViewportMode::Lit)
                .and_then(|r|r.resolved_hdr_image().map(|image|(image, self.extent)));
            let screenshot = self.record_screenshot_copy(cmd, img_idx, hdr_source, resolved_hdr_source, motion_source);

            let cmds = [cmd];
            let (wait_sems_vec, sig_sems_vec) = if self.swapchain_loader.is_some() {
                (
                    vec![image_available_sem],
                    vec![self.render_finished_sems[img_idx % self.render_finished_sems.len()]],
                )
            } else {
                (Vec::new(), Vec::new())
            };
            let wait_stages = vec![vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT; wait_sems_vec.len()];
            let mut submit = vk::SubmitInfo::default().command_buffers(&cmds);
            if !wait_sems_vec.is_empty() {
                submit = submit
                    .wait_semaphores(&wait_sems_vec)
                    .wait_dst_stage_mask(&wait_stages)
                    .signal_semaphores(&sig_sems_vec);
            }
            // Only a submit can signal this fence again. Recording failures leave it signaled.
            let submit_result = self
                .device
                .end_command_buffer(cmd)
                .and_then(|_| self.device.reset_fences(&[in_flight_fence]))
                .and_then(|_| {
                    self.device
                        .queue_submit(self.graphics_queue, &[submit], in_flight_fence)
                });
            if let Err(error) = submit_result {
                if let Some(readback) = screenshot {
                    self.finish_screenshot(readback, Err(error));
                }
                return Err(error.into());
            }
            self.frames[slot].screenshot = screenshot;
            self.frames[slot].submission_frame = self.frame_counter;
            self.frames[slot].compute_skinning_dispatched = compute_skinning.dispatches > 0;
            self.finish_compute_skinning(slot, compute_skinning, render_rtx && dynamic_rtx);
            self.images_in_flight[img_idx] = in_flight_fence;

            let present_t0 = std::time::Instant::now();
            let present_res = if let Some(ref scl) = self.swapchain_loader {
                let swapchains = [self.swapchain];
                let indices = [image_index];
                let present = vk::PresentInfoKHR::default()
                    .wait_semaphores(&sig_sems_vec)
                    .swapchains(&swapchains)
                    .image_indices(&indices);
                scl.queue_present(self.graphics_queue, &present)
            } else {
                Ok(false)
            };
            let present_wait_ms = present_t0.elapsed().as_secs_f64() * 1000.0;

            self.last_fence_wait_ms = fence_wait_ms;
            self.last_acquire_wait_ms = acquire_wait_ms;
            self.last_present_wait_ms = present_wait_ms;
            ctx.profiler
                .set_vulkan_wait_timings(fence_wait_ms, acquire_wait_ms, present_wait_ms);

            // Mandato 26-B §4: Populate truthful FrameGraphExecutionSignature for this frame.
            let (req_w, req_h) = self.last_requested_extent;
            let sw_w = self.extent.width;
            let sw_h = self.extent.height;
            let rscale = if render_rtx { self.settings.render_scale.clamp(0.25, 2.0) } else { scale };
            let int_w = ((sw_w as f32 * rscale).round() as u32).max(1);
            let int_h = ((sw_h as f32 * rscale).round() as u32).max(1);
            let mut sig = crate::render_graph::FrameGraphExecutionSignature {
                profile_label: self.settings.graphics_profile.label().to_string(),
                requested_extent: [req_w, req_h],
                actual_swapchain_extent: [sw_w, sw_h],
                internal_render_extent: [int_w, int_h],
                render_scale: rscale,
                pixels_shaded: (int_w as u64) * (int_h as u64),
                swapchain_clamped: req_w != sw_w || req_h != sw_h,
                executed_passes: Vec::with_capacity(8),
                draw_calls,
                triangles,
                visible_objects: self.scene_cache.gpu_visible_index_slots as u32,
                active_lights: rtx_frame.map_or(
                    (pl_count + overflow_clustered_lights.len()) as u32,
                    |(_, lights)| lights,
                ) + u32::from(environment.sun_intensity > 0.0),
                rays_traced: rtx_frame.map_or(0, |(rays, _)| rays),
                particles_rendered: (particle_index_count + particle_add_index_count) / 6,
                gpu_frame_ms: self.last_gpu_frame_ms,
                features: crate::render_graph::ExecutedFeatureFlags {
                    shadow_pass: self.scene_cache.last_shadow_draw_calls > 0,
                    main_lit_pass: true,
                    hiz_cull_pass: live_hiz_ran,
                    ssr_pass: live_ssr_ran,
                    taa_resolve_pass: resolve_enabled && aa == RasterAa::Taa && !ssr_diagnostic,
                    rt_rayquery_pass: rtx_frame.is_some(),
                    hybrid_compose_pass: live_hybrid_compose_ran,
                    half_res_vfx_pass: live_half_res_vfx_ran,
                },
                resources_written: Vec::new(),
                resources_consumed: Vec::new(),
                unused_produced_resources: Vec::new(),
                ssr_output_consumed: live_ssr_ran,
            };
            sig.resources_written.push("scene_color".into());
            sig.resources_written.push("scene_depth".into());
            sig.resources_consumed.push("scene_color".into());
            sig.resources_consumed.push("scene_depth".into());
            if live_hiz_ran {
                sig.resources_written.push("hiz_pyramid".into());
                sig.resources_consumed.push("hiz_pyramid".into());
                sig.resources_written.push("hiz_visibility".into());
                // Read back on next frame via poll_last_hiz_counters() without GPU stall
                sig.resources_consumed.push("hiz_visibility".into());
            }
            if live_ssr_ran {
                sig.resources_written.push("ssr_out".into());
                sig.resources_consumed.push("ssr_out".into());
            }
            if live_hybrid_compose_ran {
                sig.resources_written.push("hybrid_hdr_out".into());
                sig.resources_consumed.push("hybrid_hdr_out".into());
            }
            if live_clustered {
                sig.record_pass("ClusteredLighting");
                sig.resources_written.push("clustered_hdr".into());
                sig.resources_consumed.push("clustered_hdr".into());
            }
            if live_half_res_vfx_ran {
                sig.resources_written.push("vfx_upsampled".into());
                sig.resources_consumed.push("vfx_upsampled".into());
            }
            if paged_sun {
                if self.sun_pages.updated > 0 { sig.record_pass("SunShadowPageUpdate"); }
                sig.resources_written.push("sun_page_table".into());
                sig.resources_consumed.push("sun_page_table".into());
            }
            if sig.features.shadow_pass {
                sig.record_pass("ShadowMapPass");
            }
            sig.record_pass("MainLitRasterPass");
            if sig.features.hiz_cull_pass {
                sig.record_pass("HiZDepthPyramidPass");
                sig.record_pass("HiZOcclusionCullPass");
            }
            if sig.features.ssr_pass {
                sig.record_pass(if ssr_diagnostic {"SsrConfidenceDiagnostic"} else {"SsrTrace"});
                sig.record_pass(if ssr_diagnostic {"SsrConfidenceResolve"} else {"SsrEnvironmentReplacement"});
            }
            if sig.features.hybrid_compose_pass {
                sig.record_pass("DragonRtxHybridComposePass");
            }
            if sig.particles_rendered > 0 {
                sig.record_pass("ParticlesPass");
            }
            if sig.features.half_res_vfx_pass {
                sig.record_pass("DragonFxHalfResBilateralPass");
            }
            if sig.features.rt_rayquery_pass {
                if self.prod_rtx.as_ref().is_some_and(|p| p.last_probe_dispatch) {
                    sig.record_pass("RayQueryProbeUpdate");
                    sig.resources_written.push("probe_radiance_moments".into());
                    sig.resources_consumed.push("probe_radiance_moments".into());
                }
                sig.record_pass("ProductionRayQuery");
                sig.record_pass("RtxViewportComposite");
                sig.resources_written.push("rtx_bgra".into());
                sig.resources_consumed.push("rtx_bgra".into());
            }
            if sig.features.taa_resolve_pass {
                sig.record_pass("DragonTemporal2ResolvePass");
            }
            if resolve_enabled && self.settings.view_mode == ViewportMode::Lit {
                sig.record_pass("HdrDisplayTransform");
            }
            sig.record_pass("EguiOverlayPresentPass");
            self.last_frame_signature = sig;
            self.last_dragon_geometry = dragon_geometry;

            self.current_frame = (slot + 1) % active_fif;

            match present_res {
                Ok(present_suboptimal) => {
                    if present_suboptimal || acquire_suboptimal {
                        self.resize(self.extent.width, self.extent.height)?;
                    }
                }
                Err(vk::Result::ERROR_OUT_OF_DATE_KHR) | Err(vk::Result::SUBOPTIMAL_KHR) => {
                    self.resize(self.extent.width, self.extent.height)?;
                }
                Err(error) => return Err(error.into()),
            }
            self.frame_recovery_required = false;
        }
        Ok(())
    }
}
