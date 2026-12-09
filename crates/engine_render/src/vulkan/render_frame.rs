//! Per-Frame Vulkan 1.3 Command Buffer Recording, Frustum Culling, Shadows, Scene, Sky, Particles & Egui UI.

use super::{
    extract_frustum_planes, sphere_in_frustum, ObjectPush, SceneUniforms, UiVertex,
    VulkanRenderer, SHADOW_MAP_SIZE,
};
use crate::view_mode::ViewportMode;
use crate::vulkan_helpers::*;
use anyhow::Result;
use ash::vk;
use engine_core::camera::Camera;
use engine_core::mesh::MeshData;
use engine_core::EngineContext;
use glam::Mat4;

/// Typed local light entry collected per frame from the `World` (replaces raw 8-tuple).
struct LocalLightEntry {
    pos: glam::Vec3,
    radius: f32,
    color: [f32; 3],
    intensity: f32,
    forward: glam::Vec3,
    light_type: f32,
    spot_rect: [f32; 4],
    cast_shadows: bool,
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
        // Guard against Windows minimized 0x0 swapchain (prevents VK_ERROR_OUT_OF_DATE_KHR)
        if self.extent.width == 0 || self.extent.height == 0 {
            return Ok(());
        }
        let _guard = ctx.profiler.scope("vulkan.render_frame", "Render");
        self.elapsed_time += dt;

        // Mandato 11E §3–§10, §13–§14: Persistent Incremental RenderScene + Persistent LightScene + Cached Mesh Bounds!
        // Static frames: O(1) (~0.01 ms) — ZERO World.entities scans, ZERO light scans, ZERO AABB loops, ZERO sorts!
        // Dynamic frames (1%-10% dirty): O(dirty) in-place update + partial GPU SSBO upload!
        let extract_t0 = std::time::Instant::now();
        let (world_rev, entity_count, mat_rev, mesh_ver) = {
            let w = ctx.world.read();
            let m = ctx.materials.read();
            let r = ctx.asset_registry.read();
            (w.effective_scene_revision(), w.entities.len(), m.revision(), r.mesh_version())
        };
        let mesh_assets_changed = self.scene_cache.synced_mesh_version != mesh_ver;
        if mesh_assets_changed {
            self.scene_cache.cached_mesh_bounds.clear();
        }
        let scene_unchanged = self.scene_cache.synced_world_revision == world_rev
            && self.scene_cache.synced_entity_count == entity_count
            && self.scene_cache.synced_material_revision == mat_rev
            && !mesh_assets_changed
            && self.scene_cache.synced_world_revision != 0;

        self.scene_cache.dirty_gpu_slots.clear();

        if scene_unchanged {
            self.scene_cache.static_cache_hits += 1;
            self.scene_cache.last_dirty_entities = 0;
        } else {
            let (dirty_ids, removed_ids, force_full) = ctx.world.read().drain_render_journal();
            let can_incremental = !force_full
                && !mesh_assets_changed
                && removed_ids.is_empty()
                && self.scene_cache.synced_world_revision != 0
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
                        if ent.active && ent.mesh.is_some() {
                            structural_change = true;
                            break;
                        }
                        continue;
                    };
                    let item = &mut self.scene_cache.cached_draw_items[d_slot];
                    let cur_mat = ent.material.as_deref().unwrap_or("default");
                    if !ent.active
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
                        go.bound_sphere = [world_center.x, world_center.y, world_center.z, world_radius];
                        self.scene_cache.dirty_gpu_slots.push(g_slot);
                    }
                    touched += 1;
                }
                if !structural_change {
                    incremental_ok = true;
                    self.scene_cache.synced_world_revision = world_rev;
                    self.scene_cache.gpu_scene_version = self.scene_cache.gpu_scene_version.wrapping_add(1).max(1);
                    self.scene_cache.shadow_caster_version = self.scene_cache.shadow_caster_version.wrapping_add(1).max(1);
                    self.scene_cache.incremental_updates += 1;
                    self.scene_cache.last_dirty_entities = touched;
                } else {
                    self.scene_cache.dirty_gpu_slots.clear();
                }
            }

            if !incremental_ok {
                // Single-pass full scene & light extraction using cached per-mesh local AABBs (Mandato 11E §3, §5, §14)
                let mut lights = super::scene_cache::PersistentLightScene {
                    sun_direction: self.settings.sun_direction,
                    sun_color: self.settings.sun_color,
                    sun_intensity: self.settings.sun_intensity,
                    sun_cast_shadows: true,
                    sky_color: self.settings.sky_color,
                    gi_intensity: self.settings.gi_intensity,
                    ..Default::default()
                };
                let mut seen_meshes: std::collections::HashSet<String> = std::collections::HashSet::with_capacity(32);
                self.scene_cache.cached_draw_items.clear();
                self.scene_cache.entity_to_draw_slot.clear();
                {
                    let world = ctx.world.read();
                    let mats = ctx.materials.read();
                    let registry = ctx.asset_registry.read();
                    self.scene_cache.cached_draw_items.reserve(world.entities.len());
                    self.scene_cache.entity_to_draw_slot.reserve(world.entities.len());
                    for ent in world.entities.values() {
                        if let Some(ref lc) = ent.light {
                            if lc.kind == engine_core::world::LightKind::Directional {
                                lights.has_any_directional = true;
                            } else if lc.kind == engine_core::world::LightKind::SkyLight {
                                lights.has_any_skylight = true;
                            }
                        }
                        if !ent.active {
                            continue;
                        }
                        if let Some(ref lc) = ent.light {
                            let fwd = ent.transform.forward().normalize_or_zero();
                            match lc.kind {
                                engine_core::world::LightKind::Directional => {
                                    lights.found_active_directional = true;
                                    let sdir = (-fwd).normalize_or_zero();
                                    if sdir.length_squared() > 0.01 {
                                        lights.sun_direction = sdir;
                                    }
                                    lights.sun_color = lc.color;
                                    lights.sun_intensity = lc.intensity;
                                    lights.sun_cast_shadows = lc.cast_shadows;
                                }
                                engine_core::world::LightKind::SkyLight => {
                                    lights.found_active_skylight = true;
                                    lights.sky_color = lc.color;
                                    lights.gi_intensity = lc.intensity;
                                }
                                engine_core::world::LightKind::Point => {
                                    lights.gi_points.push(crate::gi::PointLight {
                                        position: ent.transform.position,
                                        color: lc.color,
                                        intensity: lc.intensity,
                                        radius: lc.radius,
                                    });
                                    lights.local_lights.push(super::scene_cache::PersistentLightEntry {
                                        pos: ent.transform.position,
                                        radius: lc.radius,
                                        color: lc.color,
                                        intensity: lc.intensity,
                                        forward: fwd,
                                        light_type: 0.0,
                                        spot_rect: [1.0, 0.0, 0.0, 0.0],
                                        cast_shadows: lc.cast_shadows,
                                    });
                                }
                                engine_core::world::LightKind::Spot => {
                                    lights.gi_points.push(crate::gi::PointLight {
                                        position: ent.transform.position,
                                        color: lc.color,
                                        intensity: lc.intensity * 0.7,
                                        radius: lc.radius,
                                    });
                                    let inner_c = lc.inner_cone_deg.clamp(1.0, 85.0).to_radians().cos();
                                    let outer_c = lc.outer_cone_deg.max(lc.inner_cone_deg + 1.0).clamp(2.0, 89.0).to_radians().cos();
                                    lights.local_lights.push(super::scene_cache::PersistentLightEntry {
                                        pos: ent.transform.position,
                                        radius: lc.radius,
                                        color: lc.color,
                                        intensity: lc.intensity,
                                        forward: fwd,
                                        light_type: 1.0,
                                        spot_rect: [inner_c, outer_c, lc.outer_cone_deg, 0.0],
                                        cast_shadows: lc.cast_shadows,
                                    });
                                }
                                engine_core::world::LightKind::Rect => {
                                    lights.gi_points.push(crate::gi::PointLight {
                                        position: ent.transform.position,
                                        color: lc.color,
                                        intensity: lc.intensity * 0.8,
                                        radius: lc.radius,
                                    });
                                    lights.local_lights.push(super::scene_cache::PersistentLightEntry {
                                        pos: ent.transform.position,
                                        radius: lc.radius,
                                        color: lc.color,
                                        intensity: lc.intensity,
                                        forward: fwd,
                                        light_type: 2.0,
                                        spot_rect: [1.0, 0.0, lc.rect_width.max(0.1), lc.rect_height.max(0.1)],
                                        cast_shadows: lc.cast_shadows,
                                    });
                                }
                            }
                        }
                        if let Some(mesh_name) = &ent.mesh {
                            // Compute local AABB ONCE per unique mesh name (eliminates 10M+ vertex iterations!)
                            let bounds = if let Some(&b) = self.scene_cache.cached_mesh_bounds.get(mesh_name) {
                                b
                            } else if let Some(md) = registry.peek_mesh_by_name(mesh_name) {
                                let aabb = md.aabb();
                                let b = (aabb.center(), aabb.extents().length());
                                self.scene_cache.cached_mesh_bounds.insert(mesh_name.clone(), b);
                                b
                            } else {
                                continue;
                            };
                            seen_meshes.insert(mesh_name.clone());
                            let mat_name = ent.material.as_deref().unwrap_or("default");
                            let mat = mats.get(mat_name).or_else(|| mats.get("default"));
                            let (color, pbr_params, emissive_flags, translucent) = match mat {
                                Some(m) => {
                                    let sm = match m.shading_model {
                                        engine_core::material::MaterialShadingModel::DefaultLit => 0.0,
                                        engine_core::material::MaterialShadingModel::Unlit => 1.0,
                                        engine_core::material::MaterialShadingModel::ClearCoat => 2.0,
                                        engine_core::material::MaterialShadingModel::Subsurface
                                        | engine_core::material::MaterialShadingModel::TwoSidedFoliage => 3.0,
                                        engine_core::material::MaterialShadingModel::StylizedAnime => 4.0,
                                        engine_core::material::MaterialShadingModel::SkyDome => 5.0,
                                    };
                                    let col = [m.base_color[0], m.base_color[1], m.base_color[2], m.opacity];
                                    let trans = m.opacity < 0.98
                                        || m.blend_mode == engine_core::material::MaterialBlendMode::Translucent
                                        || m.blend_mode == engine_core::material::MaterialBlendMode::Additive;
                                    (
                                        col,
                                        [m.metallic, m.effective_roughness(), m.emissive_strength, m.ambient_occlusion],
                                        [m.emissive[0], m.emissive[1], m.emissive[2], sm],
                                        trans,
                                    )
                                }
                                None => ([0.75, 0.75, 0.75, 1.0], [0.0, 0.5, 0.0, 1.0], [0.0; 4], false),
                            };
                            let model = world.world_matrix(ent.id);
                            let world_center = model.transform_point3(bounds.0);
                            let scale_max = ent.transform.scale.abs().max_element().max(1.0);
                            let world_radius = (bounds.1 * scale_max).max(1.5);
                            let d_slot = self.scene_cache.cached_draw_items.len();
                            self.scene_cache.entity_to_draw_slot.insert(ent.id, d_slot);
                            self.scene_cache.cached_draw_items.push(super::scene_cache::PersistentDrawItem {
                                entity_id: ent.id,
                                mesh_name: mesh_name.clone(),
                                mat_name: mat_name.to_string(),
                                model,
                                color,
                                pbr_params,
                                emissive_flags,
                                world_center,
                                world_radius,
                                translucent,
                            });
                        }
                    }
                }
                // Upload only unique meshes referenced by the scene (e.g. 5 meshes instead of 100,000 lookups!)
                {
                    let registry = ctx.asset_registry.read();
                    for mname in &seen_meshes {
                        if let Some(md_arc) = registry.peek_mesh_by_name(mname) {
                            self.ensure_mesh_uploaded(mname, &md_arc)?;
                        }
                    }
                }
                self.scene_cache.cached_lights = lights;
                self.scene_cache.synced_world_revision = world_rev;
                self.scene_cache.synced_entity_count = entity_count;
                self.scene_cache.synced_material_revision = mat_rev;
                self.scene_cache.synced_mesh_version = mesh_ver;
                self.scene_cache.synced_mesh_cache_len = self.mesh_cache.len();
                self.scene_cache.full_rebuilds += 1;
                self.scene_cache.last_dirty_entities = entity_count;
                self.scene_cache.shadow_caster_version = self.scene_cache.shadow_caster_version.wrapping_add(1).max(1);
                self.scene_cache.batches_dirty = true;
            }
        }
        self.scene_cache.last_world_extract_ms = extract_t0.elapsed().as_secs_f64() * 1000.0;

        // Apply cached PersistentLightScene + ephemeral VFX dynamic lights in O(lights) (ZERO 100k entity scans!)
        let mut world_local_lights: Vec<LocalLightEntry> = self
            .scene_cache
            .cached_lights
            .local_lights
            .iter()
            .map(|l| LocalLightEntry {
                pos: l.pos,
                radius: l.radius,
                color: l.color,
                intensity: l.intensity,
                forward: l.forward,
                light_type: l.light_type,
                spot_rect: l.spot_rect,
                cast_shadows: l.cast_shadows,
            })
            .collect();
        let mut gi_points = self.scene_cache.cached_lights.gi_points.clone();
        for vl in &self.vfx_dynamic_lights {
            gi_points.push(vl.clone());
            world_local_lights.push(LocalLightEntry {
                pos: vl.position,
                radius: vl.radius,
                color: vl.color,
                intensity: vl.intensity,
                forward: glam::Vec3::NEG_Y,
                light_type: 0.0,
                spot_rect: [1.0, 0.0, 0.0, 0.0],
                cast_shadows: false,
            });
        }
        let mut sun_cast_shadows = self.scene_cache.cached_lights.sun_cast_shadows;
        if self.scene_cache.cached_lights.found_active_directional {
            self.settings.sun_direction = self.scene_cache.cached_lights.sun_direction;
            self.settings.sun_color = self.scene_cache.cached_lights.sun_color;
            self.settings.sun_intensity = self.scene_cache.cached_lights.sun_intensity;
        } else if self.scene_cache.cached_lights.has_any_directional {
            self.settings.sun_intensity = 0.0;
            sun_cast_shadows = false;
        }
        if self.scene_cache.cached_lights.found_active_skylight {
            self.settings.sky_color = self.scene_cache.cached_lights.sky_color;
            self.settings.gi_intensity = self.scene_cache.cached_lights.gi_intensity;
        } else if self.scene_cache.cached_lights.has_any_skylight {
            self.settings.gi_intensity = 0.0;
        }
        self.gi.point_lights = gi_points;

        // Update Dynamic 6-Axis Global Illumination probes (amortized by GiQuality for low-end GPUs!)
        self.gi.update_probes_with_world(
            ctx,
            camera.target,
            self.settings.sun_direction,
            glam::Vec3::from_array(self.settings.sun_color),
            glam::Vec3::from_array(self.settings.sky_color),
            glam::Vec3::from_array(self.settings.ground_bounce_color),
            self.settings.gi_bounce_strength,
            self.settings.gi_quality,
        );

        let cam_pos = camera.position;

        // Flatten egui vertices/indices into single host-visible buffers for this frame
        let mut ui_verts = Vec::<UiVertex>::new();
        let mut ui_indices = Vec::<u32>::new();
        let mut ui_draws = Vec::<(vk::Rect2D, egui::TextureId, u32, u32, i32)>::new();
        for prim in egui_primitives {
            if let egui::epaint::Primitive::Mesh(mesh) = &prim.primitive {
                if mesh.vertices.is_empty() || mesh.indices.is_empty() {
                    continue;
                }
                let v_offset = ui_verts.len() as i32;
                let i_offset = ui_indices.len() as u32;
                for v in &mesh.vertices {
                    let c = v.color;
                    ui_verts.push(UiVertex {
                        pos: [v.pos.x, v.pos.y],
                        uv: [v.uv.x, v.uv.y],
                        color: [
                            c.r() as f32 / 255.0,
                            c.g() as f32 / 255.0,
                            c.b() as f32 / 255.0,
                            c.a() as f32 / 255.0,
                        ],
                    });
                }
                ui_indices.extend_from_slice(&mesh.indices);
                let clip = prim.clip_rect;
                let x = (clip.min.x * pixels_per_point).max(0.0) as i32;
                let y = (clip.min.y * pixels_per_point).max(0.0) as i32;
                let w = ((clip.max.x - clip.min.x) * pixels_per_point).max(0.0) as u32;
                let h = ((clip.max.y - clip.min.y) * pixels_per_point).max(0.0) as u32;
                let scissor = vk::Rect2D {
                    offset: vk::Offset2D { x, y },
                    extent: vk::Extent2D {
                        width: w.min(self.extent.width.saturating_sub(x as u32)),
                        height: h.min(self.extent.height.saturating_sub(y as u32)),
                    },
                };
                ui_draws.push((scissor, mesh.texture_id, mesh.indices.len() as u32, i_offset, v_offset));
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
            self.device.wait_for_fences(&[in_flight_fence], true, u64::MAX)?;
            let mut fence_wait_ms = fence_t0.elapsed().as_secs_f64() * 1000.0;

            if self.frames[slot].submitted_once && self.timestamp_period_ns > 0.0 {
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
                    self.last_gpu_frame_ms = (ts[2].saturating_sub(ts[0]) as f64 * ns_per_tick) / 1_000_000.0;
                    self.last_ui_gpu_ms = (ts[2].saturating_sub(ts[1]) as f64 * ns_per_tick) / 1_000_000.0;
                }
            }
            self.frame_counter = self.frame_counter.wrapping_add(1);
            self.mem_mgr.drain_deferred(&self.device, self.frame_counter);
            self.upload_scheduler.poll_completions(self.frame_counter);
            self.staging_ring.poll_completed(&self.device);
            ctx.profiler.add_upload_wait_ms(self.staging_ring.last_wait_ms);
            // Drain deferred egui UI textures safely after all in-flight frames have completed
            let cur_fc = self.frame_counter;
            let mut still_pending_ui = Vec::new();
            for (retire_at, old_tex) in self.deferred_ui_textures.drain(..) {
                if cur_fc >= retire_at {
                    let _ = self.device.free_descriptor_sets(self.ui_desc_pool, &[old_tex.descriptor_set]);
                    self.device.destroy_image_view(old_tex.view, None);
                    self.device.destroy_image(old_tex.image, None);
                    self.device.free_memory(old_tex.memory, None);
                } else {
                    still_pending_ui.push((retire_at, old_tex));
                }
            }
            self.deferred_ui_textures = still_pending_ui;
            let mem_stats = self.mem_mgr.stats();
            ctx.profiler.set_gpu_stats(
                self.last_gpu_frame_ms,
                mem_stats.allocated_bytes,
                mem_stats.device_local_bytes,
            );
            ctx.profiler.set_ui_gpu_ms(self.last_ui_gpu_ms);

            let mut particle_index_count = 0u32;
            if let Some(pm) = niagara_mesh {
                if !pm.vertices.is_empty() && !pm.indices.is_empty() {
                    let pvb_bytes = bytemuck::cast_slice(&pm.vertices);
                    let pib_bytes = bytemuck::cast_slice(&pm.indices);
                    self.frames[slot].particle_vb.upload(&self.instance, self.physical_device, &self.device, pvb_bytes)?;
                    self.frames[slot].particle_ib.upload(&self.instance, self.physical_device, &self.device, pib_bytes)?;
                    particle_index_count = pm.indices.len() as u32;
                }
            }
            let mut particle_add_index_count = 0u32;
            if let Some(ref am) = self.vfx_additive_mesh {
                if !am.vertices.is_empty() && !am.indices.is_empty() {
                    let avb_bytes = bytemuck::cast_slice(&am.vertices);
                    let aib_bytes = bytemuck::cast_slice(&am.indices);
                    self.frames[slot].particle_add_vb.upload(&self.instance, self.physical_device, &self.device, avb_bytes)?;
                    self.frames[slot].particle_add_ib.upload(&self.instance, self.physical_device, &self.device, aib_bytes)?;
                    particle_add_index_count = am.indices.len() as u32;
                }
            }

            if !ui_verts.is_empty() && !ui_indices.is_empty() {
                let vb_bytes = bytemuck::cast_slice(&ui_verts);
                let ib_bytes = bytemuck::cast_slice(&ui_indices);
                self.frames[slot].ui_vb.upload(&self.instance, self.physical_device, &self.device, vb_bytes)?;
                self.frames[slot].ui_ib.upload(&self.instance, self.physical_device, &self.device, ib_bytes)?;
            }

            let acquire_t0 = std::time::Instant::now();
            let (image_index, acquire_suboptimal) = match self.swapchain_loader.acquire_next_image(
                self.swapchain,
                u64::MAX,
                image_available_sem,
                vk::Fence::null(),
            ) {
                Ok(v) => v,
                Err(vk::Result::ERROR_OUT_OF_DATE_KHR) => {
                    let _ = self.resize(self.extent.width, self.extent.height);
                    return Ok(());
                }
                Err(e) => return Err(e.into()),
            };
            let acquire_wait_ms = acquire_t0.elapsed().as_secs_f64() * 1000.0;

            let img_idx = image_index as usize;
            if img_idx < self.images_in_flight.len() {
                let prev_fence = self.images_in_flight[img_idx];
                if prev_fence != vk::Fence::null() && prev_fence != in_flight_fence {
                    let t_img = std::time::Instant::now();
                    self.device.wait_for_fences(&[prev_fence], true, u64::MAX)?;
                    fence_wait_ms += t_img.elapsed().as_secs_f64() * 1000.0;
                }
                self.images_in_flight[img_idx] = in_flight_fence;
            }

            self.device.reset_fences(&[in_flight_fence])?;

            let [vp_x, vp_y, vp_w, vp_h] = viewport_rect.unwrap_or([
                0.0,
                0.0,
                self.extent.width as f32,
                self.extent.height as f32,
            ]);
            let vp_w = vp_w.max(1.0);
            let vp_h = vp_h.max(1.0);
            let aspect = vp_w / vp_h;
            let view_proj = camera.projection_matrix_vulkan(aspect) * camera.view_matrix();
            let gi_cube = self.gi.sample_cube(camera.target);
            let gi_up = gi_cube.pos_y;
            let gi_down = gi_cube.neg_y;

            let mut point_pos_rad = [[0.0_f32; 4]; 8];
            let mut point_col_int = [[0.0_f32; 4]; 8];
            let mut point_dir_type = [[0.0_f32; 4]; 8];
            let mut point_spot_rect = [[0.0_f32; 4]; 8];
            let mut local_shadow_vp_mat = [Mat4::IDENTITY; 3];
            let mut local_shadow_idx = [-1.0_f32, -1.0, -1.0, 0.0];
            let max_local_shadows: usize = match self.settings.gi_quality {
                crate::gi::GiQuality::Low => 1,
                crate::gi::GiQuality::Medium => 2,
                crate::gi::GiQuality::High | crate::gi::GiQuality::Ultra => 3,
            };
            let mut local_shadow_count = 0usize;

            let pl_count = if !world_local_lights.is_empty() {
                let cnt = world_local_lights.len().min(8);
                for (i, lt) in world_local_lights.iter().take(8).enumerate() {
                    point_pos_rad[i] = [lt.pos.x, lt.pos.y, lt.pos.z, lt.radius];
                    point_col_int[i] = [lt.color[0], lt.color[1], lt.color[2], lt.intensity];
                    point_dir_type[i] = [lt.forward.x, lt.forward.y, lt.forward.z, lt.light_type];
                    point_spot_rect[i] = lt.spot_rect;

                    // Assign Shadow Atlas Tile (1, 2, or 3) to up to 3 shadow-casting local lights!
                    if lt.cast_shadows && lt.intensity > 0.05 && local_shadow_count < max_local_shadows {
                        let aim_dir = if lt.light_type < 0.5 {
                            // Point light: fixed stable world aim (never chases camera, zero shadow popping!)
                            let to_floor = glam::Vec3::new(-lt.pos.x * 0.25, -2.5, -lt.pos.z * 0.25).normalize_or_zero();
                            if to_floor.length_squared() > 0.05 { to_floor } else { glam::Vec3::NEG_Y }
                        } else {
                            let d = lt.forward.normalize_or_zero();
                            if d.length_squared() > 0.05 { d } else { glam::Vec3::NEG_Y }
                        };
                        let up_ref = if aim_dir.y.abs() > 0.95 { glam::Vec3::Z } else { glam::Vec3::Y };
                        let lview = Mat4::look_at_rh(lt.pos, lt.pos + aim_dir, up_ref);
                        let fov_deg = if (lt.light_type - 1.0).abs() < 0.25 {
                            (lt.spot_rect[2] * 2.05).clamp(24.0, 145.0)
                        } else {
                            118.0
                        };
                        let mut lproj = Mat4::perspective_rh(fov_deg.to_radians(), 1.0, 0.2, lt.radius.max(2.0));
                        lproj.y_axis.y *= -1.0;
                        local_shadow_vp_mat[local_shadow_count] = lproj * lview;
                        local_shadow_idx[local_shadow_count] = i as f32;
                        local_shadow_count += 1;
                    }
                }
                local_shadow_idx[3] = local_shadow_count as f32;
                cnt
            } else {
                let cnt = self.gi.point_lights.len().min(8);
                for (i, pl) in self.gi.point_lights.iter().take(8).enumerate() {
                    point_pos_rad[i] = [pl.position.x, pl.position.y, pl.position.z, pl.radius];
                    point_col_int[i] = [pl.color[0], pl.color[1], pl.color[2], pl.intensity];
                }
                cnt
            };

            // Compute Texel-Snapped Directional Sun Shadow Matrix:
            // Tight 24m x 24m high-res frustum in Pre-Rendered GC mode (2.3cm/texel crisp character shadows!), 60m x 60m otherwise.
            let sun_dir = self.settings.sun_direction.normalize_or_zero();
            let shadow_radius = if self.prerendered_mode { 12.0_f32 } else { 30.0_f32 };
            let tile_res = (SHADOW_MAP_SIZE / 2) as f32; // 1024.0
            let world_units_per_texel = (shadow_radius * 2.0) / tile_res;
            let light_up = if sun_dir.y.abs() > 0.95 { glam::Vec3::Z } else { glam::Vec3::Y };
            let basis_view = Mat4::look_at_rh(sun_dir * 40.0, glam::Vec3::ZERO, light_up);
            let focus_ls = basis_view.transform_point3(camera.target);
            let snapped_x = (focus_ls.x / world_units_per_texel).floor() * world_units_per_texel;
            let snapped_y = (focus_ls.y / world_units_per_texel).floor() * world_units_per_texel;
            let snapped_focus = basis_view.inverse().transform_point3(glam::Vec3::new(snapped_x, snapped_y, focus_ls.z));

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

            let uniforms = SceneUniforms {
                view_proj: view_proj.to_cols_array_2d(),
                light_view_proj: light_view_proj.to_cols_array_2d(),
                sun_dir_int: [
                    self.settings.sun_direction.x,
                    self.settings.sun_direction.y,
                    self.settings.sun_direction.z,
                    self.settings.sun_intensity,
                ],
                sky_gi: [gi_up.x, gi_up.y, gi_up.z, self.settings.gi_intensity],
                ground_ps1: [gi_down.x, gi_down.y, gi_down.z, self.settings.ps1_color_levels],
                cam_pos_exp: [
                    camera.position.x,
                    camera.position.y,
                    camera.position.z,
                    self.settings.exposure,
                ],
                mode_snap: [
                    self.settings.view_mode as u32 as f32,
                    self.settings.ps1_vertex_snap,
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
                gi_px: [gi_cube.pos_x.x, gi_cube.pos_x.y, gi_cube.pos_x.z, self.settings.gi_quality as u32 as f32],
                gi_nx: [gi_cube.neg_x.x, gi_cube.neg_x.y, gi_cube.neg_x.z, self.settings.fog_density],
                gi_pz: [gi_cube.pos_z.x, gi_cube.pos_z.y, gi_cube.pos_z.z, self.settings.gi_bounce_strength],
                gi_nz: [gi_cube.neg_z.x, gi_cube.neg_z.y, gi_cube.neg_z.z, self.settings.gi_ao_strength],
                local_shadow_vp: [
                    local_shadow_vp_mat[0].to_cols_array_2d(),
                    local_shadow_vp_mat[1].to_cols_array_2d(),
                    local_shadow_vp_mat[2].to_cols_array_2d(),
                ],
                local_shadow_idx,
                sun_color_sh: [
                    self.settings.sun_color[0],
                    self.settings.sun_color[1],
                    self.settings.sun_color[2],
                    (if sun_cast_shadows { 1.0 } else { 0.0 }) + (self.settings.tone_mapper as u32 as f32) * 10.0,
                ],
                character_contact_ao: {
                    let w = ctx.world.read();
                    w.find_by_tag("Player")
                        .into_iter()
                        .find(|e| e.active)
                        .or_else(|| w.find_by_name("SK_Mannequin_01").filter(|e| e.active))
                        .map(|e| [e.transform.position.x, e.transform.position.y, e.transform.position.z, 1.0])
                        .unwrap_or([0.0, -999.0, 0.0, 0.0])
                },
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

            self.device.reset_command_buffer(cmd, vk::CommandBufferResetFlags::empty())?;
            self.device.begin_command_buffer(cmd, &vk::CommandBufferBeginInfo::default())?;
            self.device.cmd_reset_query_pool(cmd, self.timestamp_query_pool, query_base, 3);
            self.device.cmd_write_timestamp(
                cmd,
                vk::PipelineStageFlags::TOP_OF_PIPE,
                self.timestamp_query_pool,
                query_base,
            );

            let frustum_planes = extract_frustum_planes(view_proj);
            let frustum_planes_arr: [[f32; 4]; 6] = std::array::from_fn(|i| frustum_planes[i].to_array());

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
                        && self.gpu_driven_pass.as_ref().map(|p| p.enabled).unwrap_or(false)
                }
                super::gpu_driven_pass::RenderPathMode::Auto => {
                    self.gpu_driven_indirect_enabled
                        && draw_len >= 32
                        && self.gpu_driven_pass.as_ref().map(|p| p.enabled).unwrap_or(false)
                }
            };

            // Persistent Incremental GPU Batching (Mandato 11E §10):
            // Rebuilds batches ONLY on structural scene change (0 ms on static & transform-only incremental frames!)
            let batch_t0 = std::time::Instant::now();
            let mut gpu_driven_active = false;
            if want_gpu_instanced {
                if self.scene_cache.batches_dirty || self.scene_cache.cached_batches.is_empty() {
                    let mut bucket_map: std::collections::HashMap<(String, String, bool), usize> =
                        std::collections::HashMap::with_capacity(64);
                    struct TempBatch {
                        mat_name: String,
                        is_transparent: bool,
                        ds: vk::DescriptorSet,
                        vb: vk::Buffer,
                        ib: vk::Buffer,
                        index_type: vk::IndexType,
                        index_count: u32,
                        first_index: u32,
                        member_indices: Vec<usize>,
                    }
                    let mut temp_batches: Vec<TempBatch> = Vec::new();
                    self.scene_cache.cached_fallback_indices.clear();
                    for (idx, item) in self.scene_cache.cached_draw_items.iter().enumerate() {
                        if item.color[3] > 0.001 && item.color[3] < 0.05 {
                            self.scene_cache.cached_fallback_indices.push(idx);
                            continue;
                        }
                        let Some(gm) = self.mesh_cache.get(&item.mesh_name) else {
                            continue;
                        };
                        let is_transparent = item.color[3] < 0.99;
                        let lod_range = gm.lod_ranges.first().copied().unwrap_or(super::GpuLodRange {
                            first_index: 0,
                            index_count: gm.index_count,
                            threshold: 0.0,
                        });
                        let key = (item.mat_name.clone(), item.mesh_name.clone(), is_transparent);
                        if let Some(&b_idx) = bucket_map.get(&key) {
                            temp_batches[b_idx].member_indices.push(idx);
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
                                ds,
                                vb: gm.vb.buffer,
                                ib: gm.ib.buffer,
                                index_type: gm.index_type,
                                index_count: lod_range.index_count,
                                first_index: lod_range.first_index,
                                member_indices: vec![idx],
                            });
                        }
                    }
                    temp_batches.sort_by_key(|b| (b.is_transparent, vk::Handle::as_raw(b.ds), vk::Handle::as_raw(b.vb)));

                    self.scene_cache.cached_batches.clear();
                    self.scene_cache.cached_gpu_objects.clear();
                    self.scene_cache.cached_indirect_templates.clear();
                    self.scene_cache.entity_to_gpu_slot.clear();
                    self.scene_cache.cached_gpu_objects.reserve(draw_len);
                    self.scene_cache.entity_to_gpu_slot.reserve(draw_len);

                    let mut running_first_inst = 0u32;
                    for (b_id, tb) in temp_batches.into_iter().enumerate() {
                        let member_count = tb.member_indices.len() as u32;
                        let mat_id = self.scene_cache.intern_material(&tb.mat_name).0;
                        self.scene_cache.cached_indirect_templates.push(crate::gpu_driven::DrawIndexedIndirectCmd {
                            index_count: tb.index_count,
                            instance_count: 0,
                            first_index: tb.first_index,
                            vertex_offset: 0,
                            first_instance: running_first_inst,
                        });
                        self.scene_cache.cached_batches.push(super::scene_cache::PersistentGpuBatch {
                            mat_name: tb.mat_name,
                            is_transparent: tb.is_transparent,
                            ds: tb.ds,
                            vb: tb.vb,
                            ib: tb.ib,
                            index_type: tb.index_type,
                            index_count: tb.index_count,
                            first_index: tb.first_index,
                            first_instance: running_first_inst,
                            member_count,
                        });
                        for draw_idx in tb.member_indices {
                            let item = &self.scene_cache.cached_draw_items[draw_idx];
                            let g_slot = self.scene_cache.cached_gpu_objects.len();
                            self.scene_cache.entity_to_gpu_slot.insert(item.entity_id, g_slot);
                            self.scene_cache.cached_gpu_objects.push(super::gpu_driven_pass::GpuObjectData {
                                model: item.model.to_cols_array_2d(),
                                base_color: item.color,
                                pbr_params: item.pbr_params,
                                emissive_flags: item.emissive_flags,
                                bound_sphere: [item.world_center.x, item.world_center.y, item.world_center.z, item.world_radius],
                                batch_id: b_id as u32,
                                material_id: mat_id,
                                skin_offset: 0,
                                flags: 1,
                            });
                        }
                        running_first_inst += member_count;
                    }
                    self.scene_cache.gpu_scene_version = self.scene_cache.gpu_scene_version.wrapping_add(1).max(1);
                    self.scene_cache.batches_dirty = false;
                }

                if let Some(ref mut gdp) = self.gpu_driven_pass {
                    let _ = gdp.readback_completed_slot(&self.device, slot);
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
                            self.scene_cache.gpu_scene_version,
                            &self.scene_cache.dirty_gpu_slots,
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
            let mut any_tile_dirty = self.prerendered_mode;
            for (idx, (_, _, tile_vp)) in atlas_tiles.iter().take(active_tiles).enumerate() {
                if self.shadow_cache.needs_rebuild(idx, tile_vp, scene_caster_hash) {
                    any_tile_dirty = true;
                }
            }
            if any_tile_dirty {
                let shadow_clear = [vk::ClearValue {
                    depth_stencil: vk::ClearDepthStencilValue { depth: 1.0, stencil: 0 },
                }];
                let shadow_rp_info = vk::RenderPassBeginInfo::default()
                    .render_pass(self.shadow_render_pass)
                    .framebuffer(self.shadow_framebuffer)
                    .render_area(vk::Rect2D {
                        offset: vk::Offset2D { x: 0, y: 0 },
                        extent: vk::Extent2D { width: SHADOW_MAP_SIZE, height: SHADOW_MAP_SIZE },
                    })
                    .clear_values(&shadow_clear);
                self.device.cmd_begin_render_pass(cmd, &shadow_rp_info, vk::SubpassContents::INLINE);
                self.device.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, self.shadow_pipeline);
                for (tx, ty, tile_vp) in atlas_tiles.iter().take(active_tiles) {
                    self.device.cmd_set_viewport(
                        cmd,
                        0,
                        &[vk::Viewport {
                            x: *tx as f32,
                            y: *ty as f32,
                            width: half_sh as f32,
                            height: half_sh as f32,
                            min_depth: 0.0,
                            max_depth: 1.0,
                        }],
                    );
                    self.device.cmd_set_scissor(
                        cmd,
                        0,
                        &[vk::Rect2D {
                            offset: vk::Offset2D { x: *tx, y: *ty },
                            extent: vk::Extent2D { width: half_sh, height: half_sh },
                        }],
                    );
                    let shadow_planes = extract_frustum_planes(*tile_vp);
                    let mut last_shadow_vb: Option<vk::Buffer> = None;
                    for item in &self.scene_cache.cached_draw_items {
                        if item.emissive_flags[3] >= 4.5 || item.color[3] < 0.05 {
                            continue;
                        }
                        if !sphere_in_frustum(&shadow_planes, item.world_center, item.world_radius) {
                            continue;
                        }
                        if let Some(gm) = self.mesh_cache.get(&item.mesh_name) {
                            let light_mvp = (*tile_vp * item.model).to_cols_array_2d();
                            self.device.cmd_push_constants(
                                cmd,
                                self.shadow_pipeline_layout,
                                vk::ShaderStageFlags::VERTEX,
                                0,
                                bytemuck::bytes_of(&light_mvp),
                            );
                            if last_shadow_vb != Some(gm.vb.buffer) {
                                self.device.cmd_bind_vertex_buffers(cmd, 0, &[gm.vb.buffer], &[0]);
                                self.device.cmd_bind_index_buffer(cmd, gm.ib.buffer, 0, gm.index_type);
                                last_shadow_vb = Some(gm.vb.buffer);
                            }
                            let sh_lod = gm.lod_ranges.first().copied().unwrap_or(super::GpuLodRange {
                                first_index: 0,
                                index_count: gm.index_count,
                                threshold: 0.0,
                            });
                            self.device.cmd_draw_indexed(cmd, sh_lod.index_count, 1, sh_lod.first_index, 0, 0);
                        }
                    }
                }
                self.device.cmd_end_render_pass(cmd);
            }
            self.scene_cache.last_shadow_prep_ms = shadow_t0.elapsed().as_secs_f64() * 1000.0;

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
                    depth_stencil: vk::ClearDepthStencilValue { depth: 1.0, stencil: 0 },
                },
            ];

            let rp_info = vk::RenderPassBeginInfo::default()
                .render_pass(self.render_pass)
                .framebuffer(self.framebuffers[image_index as usize])
                .render_area(vk::Rect2D {
                    offset: vk::Offset2D { x: 0, y: 0 },
                    extent: self.extent,
                })
                .clear_values(&clear_values);

            self.device.cmd_begin_render_pass(cmd, &rp_info, vk::SubpassContents::INLINE);

            let scene_viewport = vk::Viewport {
                x: vp_x,
                y: vp_y,
                width: vp_w,
                height: vp_h,
                min_depth: 0.0,
                max_depth: 1.0,
            };
            let scene_scissor = vk::Rect2D {
                offset: vk::Offset2D { x: vp_x.max(0.0) as i32, y: vp_y.max(0.0) as i32 },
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

            // 0b. Draw either Resident Evil GameCube Pre-Rendered Background + Z-Depth Mask OR Atmospheric Sky Dome
            if self.prerendered_mode {
                self.device
                    .cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, self.pre_pipeline);
                self.device.cmd_bind_descriptor_sets(
                    cmd,
                    vk::PipelineBindPoint::GRAPHICS,
                    self.pre_pipeline_layout,
                    0,
                    &[self.pre_desc_set],
                    &[],
                );
                self.device.cmd_draw(cmd, 3, 1, 0, 0);
            } else if self.settings.view_mode != ViewportMode::Wireframe {
                self.device
                    .cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, self.sky_pipeline);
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

            // 1. Draw 3D Scene (Fill or Wireframe pipeline depending on ViewportMode)
            let active_pipeline = if self.settings.view_mode == ViewportMode::Wireframe {
                self.pipeline_wireframe
            } else {
                self.pipeline_fill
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

            if gpu_driven_active {
                // TRUE GPU-DRIVEN INSTANCED MULTI-DRAW INDIRECT PATH (Mandato 11D §4, §6, §7, §8):
                // 1. Set 1 (`gpu_objects`, `visible_indices`) is already bound ONCE for this `slot`
                // 2. Push sentinel `ObjectPush` (`emissive_flags.w = -1.0`) ONCE (ZERO per-entity push constants!)
                // 3. Emit ONE `vkCmdDrawIndexedIndirect` per compatible `(ds, vb)` batch run!
                if let Some(ref mut gdp) = self.gpu_driven_pass {
                    let inst_pc = ObjectPush {
                        model: Mat4::IDENTITY.to_cols_array_2d(),
                        base_color: [1.0, 1.0, 1.0, 1.0],
                        pbr_params: [0.0, 0.5, 0.0, 1.0],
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
                    let mut bi = 0usize;
                    while bi < batches.len() {
                        let b = &batches[bi];
                        // Merge consecutive batches with identical (ds, vb, ib, index_type) into a SINGLE Multi-Draw Indirect call!
                        let mut run_len = 1u32;
                        if gdp.multi_draw_indirect_supported {
                            while bi + (run_len as usize) < batches.len() {
                                let next = &batches[bi + (run_len as usize)];
                                if next.ds == b.ds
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
                        if last_bound_vb != Some(b.vb) {
                            self.device.cmd_bind_vertex_buffers(cmd, 0, &[b.vb], &[0]);
                            self.device.cmd_bind_index_buffer(cmd, b.ib, 0, b.index_type);
                            last_bound_vb = Some(b.vb);
                            state_binds += 1;
                        }
                        gdp.record_draw_indexed_indirect(&self.device, cmd, slot, bi as u32, run_len);
                        draw_calls += 1;
                        for r in 0..(run_len as usize) {
                            let rb = &batches[bi + r];
                            triangles += ((rb.index_count / 3) as u64) * (rb.member_count as u64);
                        }
                        bi += run_len as usize;
                    }
                    gdp.last_vulkan_draw_calls = draw_calls;
                    gdp.last_state_binds = state_binds;
                    culled_entities = gdp
                        .last_dispatched_instances
                        .saturating_sub(gdp.last_gpu_visible_instances);
                }

                // Render shadow-catcher fallback items in order
                for &idx in &self.scene_cache.cached_fallback_indices {
                    let item = &self.scene_cache.cached_draw_items[idx];
                    if !sphere_in_frustum(&frustum_planes, item.world_center, item.world_radius) {
                        culled_entities += 1;
                        continue;
                    }
                    if let Some(gm) = self.mesh_cache.get(&item.mesh_name) {
                        let ds = self
                            .material_textures
                            .get(&item.mat_name)
                            .map(|(_, _, _, d)| *d)
                            .unwrap_or(self.scene_desc_set);
                        if ds != last_bound_ds {
                            self.device.cmd_bind_descriptor_sets(cmd, vk::PipelineBindPoint::GRAPHICS, self.scene_pipeline_layout, 0, &[ds], &scene_dynamic_offsets);
                            last_bound_ds = ds;
                            state_binds += 1;
                        }
                        let pc = ObjectPush {
                            model: item.model.to_cols_array_2d(),
                            base_color: item.color,
                            pbr_params: item.pbr_params,
                            emissive_flags: item.emissive_flags,
                        };
                        self.device.cmd_push_constants(cmd, self.scene_pipeline_layout, vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT, 0, bytemuck::bytes_of(&pc));
                        let lod_range = gm.select_lod_with_hysteresis(0.0, 0).1;
                        if last_bound_vb != Some(gm.vb.buffer) {
                            self.device.cmd_bind_vertex_buffers(cmd, 0, &[gm.vb.buffer], &[0]);
                            self.device.cmd_bind_index_buffer(cmd, gm.ib.buffer, 0, gm.index_type);
                            last_bound_vb = Some(gm.vb.buffer);
                            state_binds += 1;
                        }
                        self.device.cmd_draw_indexed(cmd, lod_range.index_count, 1, lod_range.first_index, 0, 0);
                        draw_calls += 1;
                        triangles += (lod_range.index_count / 3) as u64;
                    }
                }
            } else {
                // Traditional CPU frustum-culled per-entity draw path (reliable fallback & optimal for tiny scenes)
                for item in &self.scene_cache.cached_draw_items {
                    if !sphere_in_frustum(&frustum_planes, item.world_center, item.world_radius) {
                        culled_entities += 1;
                        continue;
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
                        };
                        self.device.cmd_push_constants(
                            cmd,
                            self.scene_pipeline_layout,
                            vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT,
                            0,
                            bytemuck::bytes_of(&pc),
                        );
                        let dist = item.world_center.distance(cam_pos);
                        let fov_scale = (camera.fov_degrees / 60.0).clamp(0.4, 2.0);
                        let prev_lod = self.entity_lod_state.get(&item.entity_id).copied().unwrap_or(0);
                        let (chosen_lod, lod_range) = gm.select_lod_with_hysteresis(dist * fov_scale, prev_lod);
                        self.entity_lod_state.insert(item.entity_id, chosen_lod);

                        if last_bound_vb != Some(gm.vb.buffer) {
                            self.device.cmd_bind_vertex_buffers(cmd, 0, &[gm.vb.buffer], &[0]);
                            self.device.cmd_bind_index_buffer(cmd, gm.ib.buffer, 0, gm.index_type);
                            last_bound_vb = Some(gm.vb.buffer);
                            state_binds += 1;
                        }
                        self.device.cmd_draw_indexed(cmd, lod_range.index_count, 1, lod_range.first_index, 0, 0);
                        draw_calls += 1;
                        triangles += (lod_range.index_count / 3) as u64;
                    }
                }
            }

            // 1b. Draw Niagara VFX Alpha Batch (Depth-Read-Only, Soft Smoke/Dust/Water/Decals)
            let vfx_pc = ObjectPush {
                model: Mat4::IDENTITY.to_cols_array_2d(),
                base_color: [1.0, 1.0, 1.0, 1.0],
                pbr_params: [0.0, 1.0, 1.0, 1.0],
                emissive_flags: [0.0, 0.0, 0.0, 2.0],
            };
            if let (Some(pvb), Some(pib)) = (self.frames[slot].particle_vb.raw(), self.frames[slot].particle_ib.raw()) {
                if particle_index_count > 0 {
                    self.device.cmd_bind_pipeline(
                        cmd,
                        vk::PipelineBindPoint::GRAPHICS,
                        if self.settings.view_mode == ViewportMode::Wireframe {
                            self.pipeline_wireframe
                        } else {
                            self.pipeline_vfx_alpha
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
                    self.device.cmd_bind_index_buffer(cmd, pib, 0, vk::IndexType::UINT32);
                    self.device.cmd_draw_indexed(cmd, particle_index_count, 1, 0, 0, 0);
                    draw_calls += 1;
                    state_binds += 1;
                    triangles += (particle_index_count / 3) as u64;
                }
            }

            // 1c. Draw Niagara VFX Order-Independent Additive Batch (Fire, Sparks, Beams, Ribbons, Anime Auras & SDF Magic Circles)
            if let (Some(avb), Some(aib)) = (self.frames[slot].particle_add_vb.raw(), self.frames[slot].particle_add_ib.raw()) {
                if particle_add_index_count > 0 {
                    self.device.cmd_bind_pipeline(
                        cmd,
                        vk::PipelineBindPoint::GRAPHICS,
                        if self.settings.view_mode == ViewportMode::Wireframe {
                            self.pipeline_wireframe
                        } else {
                            self.pipeline_vfx_additive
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
                    self.device.cmd_bind_index_buffer(cmd, aib, 0, vk::IndexType::UINT32);
                    self.device.cmd_draw_indexed(cmd, particle_add_index_count, 1, 0, 0, 0);
                    draw_calls += 1;
                    state_binds += 1;
                    triangles += (particle_add_index_count / 3) as u64;
                }
            }
            ctx.profiler.set_render_batch_stats(draw_calls, triangles, state_binds, culled_entities);

            // 2. Draw egui Unreal-style Editor UI Overlay natively on Vulkan (full window viewport)
            self.device.cmd_write_timestamp(
                cmd,
                vk::PipelineStageFlags::BOTTOM_OF_PIPE,
                self.timestamp_query_pool,
                query_base + 1,
            );
            self.device.cmd_set_viewport(cmd, 0, &[full_viewport]);
            if let (Some(vb), Some(ib)) = (self.frames[slot].ui_vb.raw(), self.frames[slot].ui_ib.raw()) {
                self.device
                    .cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, self.ui_pipeline);
                self.device.cmd_bind_vertex_buffers(cmd, 0, &[vb], &[0]);
                self.device.cmd_bind_index_buffer(cmd, ib, 0, vk::IndexType::UINT32);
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
                for (scissor, tex_id, count, first_index, v_offset) in ui_draws {
                    if scissor.extent.width == 0 || scissor.extent.height == 0 {
                        continue;
                    }
                    if let Some(tex) = self.ui_textures.get(&tex_id) {
                        self.device.cmd_set_scissor(cmd, 0, &[scissor]);
                        self.device.cmd_bind_descriptor_sets(
                            cmd,
                            vk::PipelineBindPoint::GRAPHICS,
                            self.ui_pipeline_layout,
                            0,
                            &[tex.descriptor_set],
                            &[],
                        );
                        self.device.cmd_draw_indexed(cmd, count, 1, first_index, v_offset, 0);
                    }
                }
            }

            self.device.cmd_end_render_pass(cmd);
            self.device.cmd_write_timestamp(
                cmd,
                vk::PipelineStageFlags::BOTTOM_OF_PIPE,
                self.timestamp_query_pool,
                query_base + 2,
            );
            self.device.end_command_buffer(cmd)?;

            let render_finished_sem = self.render_finished_sems[img_idx % self.render_finished_sems.len()];
            let wait_sems = [image_available_sem];
            let wait_stages = [vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT];
            let sig_sems = [render_finished_sem];
            let cmds = [cmd];
            let submit = vk::SubmitInfo::default()
                .wait_semaphores(&wait_sems)
                .wait_dst_stage_mask(&wait_stages)
                .command_buffers(&cmds)
                .signal_semaphores(&sig_sems);
            self.device
                .queue_submit(self.graphics_queue, &[submit], in_flight_fence)?;
            self.frames[slot].submitted_once = true;

            let swapchains = [self.swapchain];
            let indices = [image_index];
            let present = vk::PresentInfoKHR::default()
                .wait_semaphores(&sig_sems)
                .swapchains(&swapchains)
                .image_indices(&indices);
            let present_t0 = std::time::Instant::now();
            let present_res = self.swapchain_loader.queue_present(self.graphics_queue, &present);
            let present_wait_ms = present_t0.elapsed().as_secs_f64() * 1000.0;

            self.last_fence_wait_ms = fence_wait_ms;
            self.last_acquire_wait_ms = acquire_wait_ms;
            self.last_present_wait_ms = present_wait_ms;
            ctx.profiler.set_vulkan_wait_timings(fence_wait_ms, acquire_wait_ms, present_wait_ms);
            self.last_presented_image = img_idx;
            self.current_frame = (slot + 1) % active_fif;

            match present_res {
                Ok(present_suboptimal) => {
                    if present_suboptimal || acquire_suboptimal {
                        let _ = self.resize(self.extent.width, self.extent.height);
                    }
                }
                Err(vk::Result::ERROR_OUT_OF_DATE_KHR) | Err(vk::Result::SUBOPTIMAL_KHR) => {
                    let _ = self.resize(self.extent.width, self.extent.height);
                }
                Err(_) => {}
            }
        }
        Ok(())
    }

}
