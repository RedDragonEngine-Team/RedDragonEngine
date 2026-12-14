//! Vulkan GPU Texture, Mesh Upload, PBR Map Binding & egui Font/Texture Manager.

use super::*;
pub use crate::texture_coverage::alpha_coverage_cutoff;
use crate::texture_coverage::coverage_mips;
use crate::texture_path::resolve_material_texture_path;
use engine_core::material::MaterialSampler;

/// Batch PBR texture assignment tuple `(material_name, albedo, normal, metallic_roughness, emissive, effective_alpha_cutoff, srgb_color_maps, samplers)`.
pub type MaterialPbrBatchItem = (
    String,
    Option<std::path::PathBuf>,
    Option<std::path::PathBuf>,
    Option<std::path::PathBuf>,
    Option<std::path::PathBuf>,
    u8,
    bool,
    [Option<MaterialSampler>; 4],
);

#[derive(Debug, Clone)]
pub struct PbrTextureMapIssue {
    pub material_name: String,
    pub semantic: String,
    pub requested_path: std::path::PathBuf,
    pub resolution: crate::texture_path::TexturePathResolutionError,
}

impl std::fmt::Display for PbrTextureMapIssue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "material '{}' {} map '{}': {}",
            self.material_name,
            self.semantic,
            self.requested_path.display(),
            self.resolution
        )
    }
}

#[derive(Debug, Clone, Default)]
pub struct PbrTextureBatchReport {
    pub uploaded_materials: usize,
    /// Maps that fell back to the renderer's default texture due to path errors.
    pub fallback_maps: Vec<PbrTextureMapIssue>,
}

/// Builds a deduplicated PBR texture upload batch from any iterator of `Material` references.
pub fn material_pbr_batch<'a>(
    materials: impl IntoIterator<Item = &'a engine_core::material::Material>,
) -> Vec<MaterialPbrBatchItem> {
    materials
        .into_iter()
        .map(|m| {
            (
                m.name.clone(),
                m.albedo_texture.as_ref().map(std::path::PathBuf::from),
                m.normal_texture.as_ref().map(std::path::PathBuf::from),
                m.metallic_roughness_texture
                    .as_ref()
                    .map(std::path::PathBuf::from),
                m.emissive_texture.as_ref().map(std::path::PathBuf::from),
                alpha_coverage_cutoff(m),
                m.linear_color_factors,
                m.texture_samplers,
            )
        })
        .collect()
}

impl VulkanRenderer {
    /// Keep a project's texture descriptions in CPU memory until an active mesh uses them.
    pub fn queue_scene_material_maps(
        &mut self,
        items: Vec<MaterialPbrBatchItem>,
        project_root: Option<&std::path::Path>,
    ) {
        self.scene_cache.pending_material_maps.clear();
        self.scene_cache.resolved_missing_material_maps.clear();
        for item in items {
            if item.1.is_some()
                || item.2.is_some()
                || item.3.is_some()
                || item.4.is_some()
                || self.material_textures.contains_key(&item.0)
            {
                self.scene_cache
                    .pending_material_maps
                    .insert(item.0.clone(), item);
            }
        }
        self.scene_cache.material_project_root = project_root.map(std::path::Path::to_path_buf);
        self.scene_cache.synced_world_instance_id = u64::MAX;
    }

    fn resolve_pbr_samplers(
        &mut self,
        states: [Option<MaterialSampler>; 4],
    ) -> Result<[vk::Sampler; 4]> {
        let mut handles = [self.pbr_albedo_sampler; 4];
        for (handle, state) in handles.iter_mut().zip(states) {
            let Some(state) = state else { continue };
            if let Some(&cached) = self.pbr_samplers.get(&state) {
                *handle = cached;
            } else {
                let sampler = unsafe {
                    self.device
                        .create_sampler(&super::material_sampler::sampler_info(state), None)?
                };
                self.pbr_samplers.insert(state, sampler);
                *handle = sampler;
            }
        }
        Ok(handles)
    }

    pub fn invalidate_mesh(&mut self, name: &str) {
        self.shadow_cache.invalidate_all();
        self.scene_cache.batches_dirty = true;
        self.scene_cache.cached_batches.clear();
        self.scene_cache.cached_mesh_bounds.remove(name);
        self.scene_cache.synced_mesh_version = 0;
        self.pending_skin_meshes.remove(name);
        if let Some(m) = self.mesh_cache.remove(name) {
            let safe_delay = (self.active_frames_in_flight as u64).max(3) + 4;
            let retire = self.frame_counter.wrapping_add(safe_delay);
            self.mem_mgr.defer_free_buffer(retire, m.vb);
            self.mem_mgr.defer_free_buffer(retire, m.ib);
            if let Some(skin) = m.skin {
                if let Some(compute) = skin.compute {
                    self.retired_compute_skins.push((retire, compute));
                }
                for buffer in skin
                    .buffers
                    .into_iter()
                    .chain(skin.previous_buffers)
                    .flatten()
                {
                    self.mem_mgr.defer_free_buffer(retire, buffer);
                }
            }
        }
    }

    /// Mandato 34 WS25/WS27: evicts GPU meshes (VB/IB/skin buffers) that the current world no longer
    /// references, through the fence-backed deferred deletion queue. Before this, every mesh of every
    /// previously loaded scene stayed resident forever (observed: 9.2 GiB VRAM on a 0.2M-tri scene after
    /// visiting a 15M-tri scene). Returns `(meshes_evicted, bytes_scheduled)`.
    pub fn evict_unreferenced_gpu_meshes(
        &mut self,
        ctx: &engine_core::EngineContext,
    ) -> (usize, u64) {
        let referenced: std::collections::HashSet<String> = {
            let w = ctx.world.read();
            w.entities.values().filter_map(|e| e.mesh.clone()).collect()
        };
        let victims: Vec<String> = self
            .mesh_cache
            .keys()
            .filter(|k| !referenced.contains(*k))
            .cloned()
            .collect();
        let mut bytes = 0u64;
        for name in &victims {
            if let Some(m) = self.mesh_cache.get(name) {
                bytes += m.vb.size + m.ib.size;
            }
            self.invalidate_mesh(name);
        }
        (victims.len(), bytes)
    }

    /// Mandato 34 WS25/WS27: full scene unload — managed textures + material descriptor recycling,
    /// unreferenced GPU meshes and the RTX acceleration structures of the previous scene.
    pub fn release_scene_gpu_resources(
        &mut self,
        ctx: &engine_core::EngineContext,
    ) -> SceneReleaseReport {
        unsafe {
            let _ = self.device.device_wait_idle();
        }
        self.clear_managed_textures();
        let (meshes, mesh_bytes) = self.evict_unreferenced_gpu_meshes(ctx);
        let accel_bytes = match self.prod_rtx.as_mut() {
            Some(p) => p.release_scene_accel(&self.instance, &self.device, &mut self.mem_mgr),
            None => 0,
        };
        // WS42 fix: drain deferred GPU deletion queues immediately after device_wait_idle() so evicted
        // meshes & BCn images return to gpu-allocator before the next scene uploads (no 2x VRAM spike).
        unsafe {
            self.mem_mgr.drain_deferred(&self.device, u64::MAX);
            self.retired_compute_skins.clear();
        }
        self.reset_rtx_temporal_history();
        SceneReleaseReport {
            meshes_evicted: meshes,
            mesh_bytes,
            accel_bytes,
        }
    }

    /// Retires all managed BCn PBR textures cleanly through the deferred GPU deletion queue,
    /// recycles `material_textures` descriptor sets (zero `ERROR_OUT_OF_POOL_MEMORY` across infinite
    /// scene switches), and invalidates cached batches (`Mandato 33 WS27` Vulkan lifetime fix).
    pub fn clear_managed_textures(&mut self) {
        let _ = unsafe { self.wait_in_flight_graphics_fences() };
        let retire = self.frame_counter.wrapping_add(3);
        for (_, (img, mem, view, ds)) in self.material_textures.drain() {
            unsafe {
                if view != vk::ImageView::null() {
                    self.device.destroy_image_view(view, None);
                }
                if img != vk::Image::null() {
                    self.device.destroy_image(img, None);
                }
                if mem != vk::DeviceMemory::null() {
                    self.device.free_memory(mem, None);
                }
            }
            if ds != vk::DescriptorSet::null() {
                self.recycled_material_ds.push(ds);
            }
        }
        // WS42 CRITICAL fix: pre_plate_cache descriptor sets reference depth textures stored in
        // extra_pbr_textures; clear pre_plate_cache first so no descriptor can reference a freed view.
        for (_, (img, mem, view, _ds)) in self.pre_plate_cache.drain() {
            unsafe {
                if view != vk::ImageView::null() {
                    self.device.destroy_image_view(view, None);
                }
                if img != vk::Image::null() {
                    self.device.destroy_image(img, None);
                }
                if mem != vk::DeviceMemory::null() {
                    self.device.free_memory(mem, None);
                }
            }
        }
        // Mandato 34 WS25/WS27: also free non-BCn extra PBR maps (normal/MR/emissive/alpha fallbacks)
        // which previously leaked until process shutdown (~1.2 GiB/scene-switch on 4K GLBs!).
        for (img, mem, view) in self.extra_pbr_textures.drain(..) {
            unsafe {
                if view != vk::ImageView::null() {
                    self.device.destroy_image_view(view, None);
                }
                if img != vk::Image::null() {
                    self.device.destroy_image(img, None);
                }
                if mem != vk::DeviceMemory::null() {
                    self.device.free_memory(mem, None);
                }
            }
        }
        self.scene_cache.synced_world_instance_id = u64::MAX;
        self.scene_cache.batches_dirty = true;
        for (_, img) in self.managed_pbr_images.drain() {
            self.mem_mgr.defer_free_image(retire, img);
        }
    }

    /// Queues the latest CPU skinning output for each frame slot's own mapped vertex buffer.
    pub fn update_mesh_vertices_in_place(
        &mut self,
        name: &str,
        vertices: &[engine_core::mesh::Vertex],
    ) {
        if let Some(output) = self.pending_skin_vertices(name, vertices.len()) {
            output.copy_from_slice(vertices);
        }
    }

    /// The caller fills every vertex before recording the frame. Each in-flight slot
    /// uploads this pose into its own mapped buffer after its submission fence signals.
    pub fn pending_skin_vertices(
        &mut self,
        name: &str,
        count: usize,
    ) -> Option<&mut [engine_core::mesh::Vertex]> {
        let skin = self.mesh_cache.get_mut(name)?.skin.as_mut()?;
        if count != skin.vertex_count {
            return None;
        }
        Self::deactivate_compute_skinning(skin);
        if self.settings.raster_aa == crate::view_mode::RasterAa::Taa
            && skin.pose_frame != Some(self.frame_counter)
        {
            skin.previous_pose.clone_from(&skin.latest);
            skin.pose_frame = Some(self.frame_counter);
        }
        skin.latest.resize_with(
            count,
            <engine_core::mesh::Vertex as bytemuck::Zeroable>::zeroed,
        );
        if skin.pending_slots == 0 {
            self.pending_skin_meshes.insert(name.to_owned());
        }
        skin.pending_slots = (1 << MAX_FRAMES_IN_FLIGHT) - 1;
        self.pending_skin_slots |= skin.pending_slots;
        Some(&mut skin.latest)
    }

    /// The caller has waited for this frame slot's fence. Only commands from this slot
    /// can bind its mutable vertex buffer.
    pub(super) unsafe fn apply_skin_vertex_updates(&mut self, slot: usize) -> Result<()> {
        let slot_mask = 1 << slot;
        if self.pending_skin_slots & slot_mask == 0 {
            return Ok(());
        }
        let mut updated = false;
        for name in &self.pending_skin_meshes {
            let skin = self
                .mesh_cache
                .get_mut(name)
                .and_then(|mesh| mesh.skin.as_mut())
                .expect("queued mesh skin update");
            if skin.pending_slots & slot_mask == 0 {
                continue;
            }
            let bytes = bytemuck::cast_slice(&skin.latest);
            if let Some(buffer) = skin.buffers[slot].as_mut() {
                anyhow::ensure!(
                    buffer.write_mapped(bytes),
                    "could not write skinned mesh {name}"
                );
            } else {
                skin.buffers[slot] = Some(self.mem_mgr.create_host_buffer(
                    &self.device,
                    name,
                    bytes,
                    vk::BufferUsageFlags::VERTEX_BUFFER,
                )?);
            }
            if skin.pose_frame == Some(self.frame_counter) && !skin.previous_pose.is_empty() {
                let previous = bytemuck::cast_slice(&skin.previous_pose);
                if let Some(buffer) = skin.previous_buffers[slot].as_mut() {
                    anyhow::ensure!(
                        buffer.write_mapped(previous),
                        "could not write previous pose for {name}"
                    );
                } else {
                    skin.previous_buffers[slot] = Some(self.mem_mgr.create_host_buffer(
                        &self.device,
                        name,
                        previous,
                        vk::BufferUsageFlags::VERTEX_BUFFER,
                    )?);
                }
            }
            skin.pending_slots &= !slot_mask;
            updated = true;
        }
        self.pending_skin_meshes.retain(|name| {
            self.mesh_cache[name]
                .skin
                .as_ref()
                .is_some_and(|skin| skin.pending_slots != 0)
        });
        self.pending_skin_slots &= !slot_mask;
        if updated {
            self.shadow_cache.invalidate_all();
        }
        Ok(())
    }

    /// Mandato 28 §9: Waits ONLY for active graphics in-flight fences instead of stalling the
    /// entire Vulkan device (`device_wait_idle`), guaranteeing descriptor/image lifetime safety
    /// without blocking async transfer/compute queues.
    pub(super) unsafe fn wait_in_flight_graphics_fences(&self) -> Result<()> {
        let fences: Vec<vk::Fence> = self
            .frames
            .iter()
            .map(|f| f.in_flight)
            .filter(|&f| f != vk::Fence::null())
            .collect();
        if !fences.is_empty() {
            self.device.wait_for_fences(&fences, true, u64::MAX)?;
        }
        Ok(())
    }

    /// Load a PNG/JPG/TGA/BMP texture from disk into Vulkan VRAM bound specifically to `material_name`!
    pub fn load_material_texture(
        &mut self,
        material_name: &str,
        path: &std::path::Path,
    ) -> Result<()> {
        let img = image::open(path)?.to_rgba8();
        let (w, h) = img.dimensions();
        unsafe {
            if self.material_textures.contains_key(material_name) {
                self.wait_in_flight_graphics_fences()?;
            }
            let reused_ds = if let Some((old_img, old_mem, old_view, old_ds)) =
                self.material_textures.remove(material_name)
            {
                if old_view != vk::ImageView::null() {
                    self.device.destroy_image_view(old_view, None);
                }
                if old_img != vk::Image::null() {
                    self.device.destroy_image(old_img, None);
                }
                if old_mem != vk::DeviceMemory::null() {
                    self.device.free_memory(old_mem, None);
                }
                Some(old_ds)
            } else {
                None
            };
            let (img_vk, mem_vk, view_vk) = create_rgba_texture(
                &self.instance,
                self.physical_device,
                &self.device,
                self.command_pool,
                self.graphics_queue,
                w,
                h,
                img.as_raw(),
            )?;
            let ds = match reused_ds {
                Some(existing) => existing,
                None => self.device.allocate_descriptor_sets(
                    &vk::DescriptorSetAllocateInfo::default()
                        .descriptor_pool(self.scene_desc_pool)
                        .set_layouts(&[self.scene_desc_layout]),
                )?[0],
            };
            let ubo_info = [vk::DescriptorBufferInfo::default()
                .buffer(self.scene_ubo.buffer)
                .offset(0)
                .range(std::mem::size_of::<SceneUniforms>() as vk::DeviceSize)];
            let shadow_img_info = [vk::DescriptorImageInfo::default()
                .image_view(self.shadow_view)
                .image_layout(vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL)];
            let shadow_samp_info =
                [vk::DescriptorImageInfo::default().sampler(self.shadow_sampler)];
            let albedo_img_info = [vk::DescriptorImageInfo::default()
                .image_view(view_vk)
                .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
            let albedo_samp_info =
                [vk::DescriptorImageInfo::default().sampler(self.pbr_albedo_sampler)];
            let normal_img_info = [vk::DescriptorImageInfo::default()
                .image_view(self.pbr_normal_view)
                .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
            let mr_img_info = [vk::DescriptorImageInfo::default()
                .image_view(self.pbr_mr_view)
                .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
            let emissive_img_info = [vk::DescriptorImageInfo::default()
                .image_view(self.pbr_emissive_view)
                .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
            let skin_ubo_info = [vk::DescriptorBufferInfo::default()
                .buffer(self.skin_ubo.buffer)
                .offset(0)
                .range(
                    std::mem::size_of::<crate::gpu_skinning::GpuSkinningUniform>()
                        as vk::DeviceSize,
                )];
            self.device.update_descriptor_sets(
                &[
                    vk::WriteDescriptorSet::default()
                        .dst_set(ds)
                        .dst_binding(0)
                        .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER_DYNAMIC)
                        .buffer_info(&ubo_info),
                    vk::WriteDescriptorSet::default()
                        .dst_set(ds)
                        .dst_binding(1)
                        .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                        .image_info(&shadow_img_info),
                    vk::WriteDescriptorSet::default()
                        .dst_set(ds)
                        .dst_binding(2)
                        .descriptor_type(vk::DescriptorType::SAMPLER)
                        .image_info(&shadow_samp_info),
                    vk::WriteDescriptorSet::default()
                        .dst_set(ds)
                        .dst_binding(3)
                        .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                        .image_info(&albedo_img_info),
                    vk::WriteDescriptorSet::default()
                        .dst_set(ds)
                        .dst_binding(4)
                        .descriptor_type(vk::DescriptorType::SAMPLER)
                        .image_info(&albedo_samp_info),
                    vk::WriteDescriptorSet::default()
                        .dst_set(ds)
                        .dst_binding(5)
                        .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                        .image_info(&normal_img_info),
                    vk::WriteDescriptorSet::default()
                        .dst_set(ds)
                        .dst_binding(6)
                        .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                        .image_info(&mr_img_info),
                    vk::WriteDescriptorSet::default()
                        .dst_set(ds)
                        .dst_binding(7)
                        .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                        .image_info(&emissive_img_info),
                    vk::WriteDescriptorSet::default()
                        .dst_set(ds)
                        .dst_binding(8)
                        .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER_DYNAMIC)
                        .buffer_info(&skin_ubo_info),
                    vk::WriteDescriptorSet::default()
                        .dst_set(ds)
                        .dst_binding(9)
                        .descriptor_type(vk::DescriptorType::SAMPLER)
                        .image_info(&albedo_samp_info),
                    vk::WriteDescriptorSet::default()
                        .dst_set(ds)
                        .dst_binding(10)
                        .descriptor_type(vk::DescriptorType::SAMPLER)
                        .image_info(&albedo_samp_info),
                    vk::WriteDescriptorSet::default()
                        .dst_set(ds)
                        .dst_binding(11)
                        .descriptor_type(vk::DescriptorType::SAMPLER)
                        .image_info(&albedo_samp_info),
                    vk::WriteDescriptorSet::default()
                        .dst_set(ds)
                        .dst_binding(12)
                        .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                        .image_info(&[vk::DescriptorImageInfo::default()
                            .image_view(self.raster_env.view())
                            .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)]),
                    vk::WriteDescriptorSet::default()
                        .dst_set(ds)
                        .dst_binding(13)
                        .descriptor_type(vk::DescriptorType::SAMPLER)
                        .image_info(&[
                            vk::DescriptorImageInfo::default().sampler(self.raster_env.sampler)
                        ]),
                ],
                &[],
            );
            self.material_textures
                .insert(material_name.to_string(), (img_vk, mem_vk, view_vk, ds));
        }
        self.shadow_cache.invalidate_all();
        Ok(())
    }

    /// Load full PBR texture maps (Albedo, Normal, Metallic-Roughness, Emissive) onto Vulkan VRAM for `material_name`!
    pub fn load_material_pbr_maps(
        &mut self,
        material_name: &str,
        albedo_path: Option<&std::path::Path>,
        normal_path: Option<&std::path::Path>,
        mr_path: Option<&std::path::Path>,
        emissive_path: Option<&std::path::Path>,
    ) -> Result<()> {
        if let Some(ap) = albedo_path {
            self.load_material_texture(material_name, ap)?;
        }
        let ds = match self.material_textures.get(material_name) {
            Some(&(_, _, _, ds)) => ds,
            None => return Ok(()),
        };
        let upload_extra = |this: &mut Self, p: &std::path::Path| -> Result<vk::ImageView> {
            let img = image::open(p)?.to_rgba8();
            let (w, h) = img.dimensions();
            let (img_vk, mem_vk, view_vk) = unsafe {
                create_rgba_texture(
                    &this.instance,
                    this.physical_device,
                    &this.device,
                    this.command_pool,
                    this.graphics_queue,
                    w,
                    h,
                    img.as_raw(),
                )?
            };
            this.extra_pbr_textures.push((img_vk, mem_vk, view_vk));
            Ok(view_vk)
        };
        let mut updates: Vec<(u32, vk::ImageView)> = Vec::new();
        if let Some(np) = normal_path {
            if let Ok(v) = upload_extra(self, np) {
                updates.push((5, v));
            }
        }
        if let Some(mp) = mr_path {
            if let Ok(v) = upload_extra(self, mp) {
                updates.push((6, v));
            }
        }
        if let Some(ep) = emissive_path {
            if let Ok(v) = upload_extra(self, ep) {
                updates.push((7, v));
            }
        }
        if !updates.is_empty() {
            unsafe {
                self.wait_in_flight_graphics_fences()?;
                for (binding, view) in updates {
                    let info = [vk::DescriptorImageInfo::default()
                        .image_view(view)
                        .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
                    self.device.update_descriptor_sets(
                        &[vk::WriteDescriptorSet::default()
                            .dst_set(ds)
                            .dst_binding(binding)
                            .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                            .image_info(&info)],
                        &[],
                    );
                }
            }
        }
        Ok(())
    }

    /// Ultra-fast parallel batch uploader for heavy multi-material projects (e.g. Crytek Sponza).
    /// - Deduplicates shared `(path, slot)` across materials & across scene reloads (`managed_pbr_images`)
    /// - Uses `.etex` DDC cache + multi-core `rayon` BC1 (opaque Albedo/Emissive, -87.5% VRAM) and BC5 (Normal, -75% VRAM) compression
    /// - Uploads pre-baked mip chains directly into `gpu-allocator` `DEVICE_LOCAL` VRAM (zero `vkCmdBlitImage`!)
    pub fn load_material_pbr_maps_batch(
        &mut self,
        items: &[MaterialPbrBatchItem],
    ) -> Result<usize> {
        self.load_material_pbr_maps_batch_detailed_with_project_root(items, None)
            .map(|report| report.uploaded_materials)
    }

    /// Resolves each relative PBR map against `project_root` first, then the shared
    /// workspace/project fallback rules, before uploading the batch.
    pub fn load_material_pbr_maps_batch_with_project_root(
        &mut self,
        items: &[MaterialPbrBatchItem],
        project_root: Option<&std::path::Path>,
    ) -> Result<usize> {
        self.load_material_pbr_maps_batch_detailed_with_project_root(items, project_root)
            .map(|report| report.uploaded_materials)
    }

    /// Loads all resolvable PBR maps and returns explicit diagnostics for paths that
    /// use a default texture fallback. One bad map does not cancel other uploads.
    pub fn load_material_pbr_maps_batch_detailed_with_project_root(
        &mut self,
        items: &[MaterialPbrBatchItem],
        project_root: Option<&std::path::Path>,
    ) -> Result<PbrTextureBatchReport> {
        let mut fallback_maps = Vec::new();
        let mut resolved_items = Vec::with_capacity(items.len());
        for (material_name, albedo, normal, metallic_roughness, emissive, cutoff, srgb, samplers) in
            items
        {
            let mut resolve_map =
                |semantic: &str, path: &Option<std::path::PathBuf>| -> Option<std::path::PathBuf> {
                    path.as_ref().and_then(|path| {
                        let raw = path.to_string_lossy();
                        match resolve_material_texture_path(&raw, project_root) {
                            Ok(path) => Some(path),
                            Err(resolution) => {
                                fallback_maps.push(PbrTextureMapIssue {
                                    material_name: material_name.clone(),
                                    semantic: semantic.to_owned(),
                                    requested_path: path.clone(),
                                    resolution,
                                });
                                None
                            }
                        }
                    })
                };
            resolved_items.push((
                material_name.clone(),
                resolve_map("albedo", albedo),
                resolve_map("normal", normal),
                resolve_map("metallic/roughness", metallic_roughness),
                resolve_map("emissive", emissive),
                *cutoff,
                *srgb,
                *samplers,
            ));
        }
        let uploaded_materials = self.load_resolved_material_pbr_maps_batch(&resolved_items)?;
        for item in items {
            self.scene_cache.pending_material_maps.remove(&item.0);
            if self.material_textures.contains_key(&item.0) {
                self.scene_cache
                    .resolved_missing_material_maps
                    .remove(&item.0);
            } else {
                self.scene_cache
                    .resolved_missing_material_maps
                    .insert(item.0.clone());
            }
        }
        let report = PbrTextureBatchReport {
            uploaded_materials,
            fallback_maps,
        };
        for issue in &report.fallback_maps {
            eprintln!("[Vulkan][PBR] fallback to default texture: {issue}");
        }
        Ok(report)
    }

    fn load_resolved_material_pbr_maps_batch(
        &mut self,
        items: &[MaterialPbrBatchItem],
    ) -> Result<usize> {
        use engine_assets::texture_bcn::{
            cook_rgba_to_bcn, load_cooked_bcn_file, save_cooked_bcn_file, CookedBcnTexture,
            TextureProfile,
        };
        use rayon::prelude::*;
        use std::collections::{HashMap, HashSet};
        use std::path::PathBuf;

        enum DecodedTex {
            Bcn(CookedBcnTexture),
            Masked([u32; 2], Vec<Vec<u8>>),
            Rgba(u32, u32, Vec<u8>),
        }

        // 1. Collect all unique existing (path, slot) pairs not yet cached in VRAM
        // Slots: 0 = legacy color, 1 = normal, 2 = metallic/roughness, 3 = native sRGB color.
        let mut to_load: HashSet<(PathBuf, u8, u8)> = HashSet::new();
        let mut uploaded_views: HashMap<(PathBuf, u8, u8), vk::ImageView> = HashMap::new();
        for (_, alb, norm, mr, em, cutoff, srgb, _) in items {
            let color_slot = if *srgb { 3 } else { 0 };
            for (opt, slot, alpha_cutoff) in [
                (alb, color_slot, *cutoff),
                (norm, 1, 0),
                (mr, 2, 0),
                (em, color_slot, 0),
            ] {
                if let Some(p) = opt {
                    let key = (p.clone(), slot, alpha_cutoff);
                    if let Some(existing) = self.managed_pbr_images.get(&key) {
                        uploaded_views.insert(key, existing.view);
                    } else {
                        to_load.insert(key);
                    }
                }
            }
        }
        // 2. Parallel multi-core DDC load or BCn compression.
        let ddc_tex_dir = engine_core::storage::derived_data_cache_dir().join("textures");
        let _ = std::fs::create_dir_all(&ddc_tex_dir);
        let pbr_bc_formats = self.pbr_bc_formats;
        let load_vec: Vec<(PathBuf, u8, u8)> = to_load.into_iter().collect();
        let decoded: Vec<((PathBuf, u8, u8), DecodedTex)> = load_vec
            .par_iter()
            .filter_map(|(p, slot, cutoff)| {
                let key = (p.clone(), *slot, *cutoff);
                if *cutoff != 0 {
                    let img = image::open(p).ok()?.to_rgba8();
                    let (w, h) = img.dimensions();
                    let mips = coverage_mips(img, *cutoff, *slot == 3);
                    return Some((key, DecodedTex::Masked([w, h], mips)));
                }
                if !pbr_bc_formats[usize::from(*slot)] {
                    let img = image::open(p).ok()?.to_rgba8();
                    let (w, h) = img.dimensions();
                    return Some((key, DecodedTex::Rgba(w, h, img.into_raw())));
                }
                let (profile, tag) = if *slot == 1 {
                    (TextureProfile::NormalMap, "bc5_norm_v1")
                } else {
                    (TextureProfile::AlbedoSrgb, "bc1_opaque_color_v2")
                };
                let etex_path = engine_assets::cooked::source_file_fingerprint(p, tag)
                    .ok()
                    .map(|h| {
                        let hex: String = h.iter().take(12).map(|b| format!("{:02x}", b)).collect();
                        ddc_tex_dir.join(format!("{}.etex", hex))
                    });
                if let Some(ref ep) = etex_path {
                    if ep.exists() {
                        if let Ok(cached) = load_cooked_bcn_file(ep) {
                            return Some((key, DecodedTex::Bcn(cached)));
                        }
                    }
                }
                let img = image::open(p).ok()?.to_rgba8();
                let (w, h) = img.dimensions();
                // BC1 RGB discards alpha. Preserve all alpha values so authored
                // cutoffs still work after texture upload and mip generation.
                let can_compress = *slot == 1 || img.pixels().all(|pixel| pixel[3] == 255);
                if can_compress && w >= 4 && h >= 4 {
                    if let Ok(cooked) = cook_rgba_to_bcn(img.as_raw(), w, h, profile) {
                        if let Some(ref ep) = etex_path {
                            let _ = save_cooked_bcn_file(ep, &cooked);
                        }
                        return Some((key, DecodedTex::Bcn(cooked)));
                    }
                }
                Some((key, DecodedTex::Rgba(w, h, img.into_raw())))
            })
            .collect();

        // Existing descriptor sets may still be bound by an in-flight submission.
        // First-use sets and newly allocated images cannot be in flight yet.
        let descriptor_work = items.iter().any(|(mat_name, alb, norm, mr, em, _, _, _)| {
            alb.is_some()
                || norm.is_some()
                || mr.is_some()
                || em.is_some()
                || self.material_textures.contains_key(mat_name)
        });
        unsafe {
            if items
                .iter()
                .any(|item| self.material_textures.contains_key(&item.0))
            {
                self.wait_in_flight_graphics_fences()?;
            }
            for (key, tex) in decoded {
                let label = format!("pbr_tex_s{}", key.1);
                let srgb = key.1 == 3;
                let rgba_format = if srgb {
                    vk::Format::R8G8B8A8_SRGB
                } else {
                    vk::Format::R8G8B8A8_UNORM
                };
                let (w, h, pixels) = match tex {
                    DecodedTex::Bcn(cooked) => {
                        match self.mem_mgr.create_bcn_image(
                            &self.device,
                            self.command_pool,
                            self.graphics_queue,
                            &label,
                            &cooked,
                            srgb,
                        ) {
                            Ok(alloc_img) => {
                                let view = alloc_img.view;
                                self.managed_pbr_images.insert(key.clone(), alloc_img);
                                uploaded_views.insert(key, view);
                                continue;
                            }
                            Err(error) => {
                                eprintln!(
                                    "[Vulkan][PBR] BC upload failed for '{}', retrying RGBA8: {error}",
                                    key.0.display()
                                );
                                let Ok(source) = image::open(&key.0) else {
                                    continue;
                                };
                                let source = source.into_rgba8();
                                let (w, h) = source.dimensions();
                                (w, h, source.into_raw())
                            }
                        }
                    }
                    DecodedTex::Masked(size, mips) => {
                        if let Ok(image) = self.mem_mgr.create_sampled_mip_image(
                            &self.device,
                            self.command_pool,
                            self.graphics_queue,
                            &label,
                            size,
                            rgba_format,
                            &mips,
                        ) {
                            uploaded_views.insert(key.clone(), image.view);
                            self.managed_pbr_images.insert(key, image);
                        }
                        continue;
                    }
                    DecodedTex::Rgba(w, h, pixels) => (w, h, pixels),
                };
                match create_rgba_texture_with_format(
                    &self.instance,
                    self.physical_device,
                    &self.device,
                    self.command_pool,
                    self.graphics_queue,
                    w,
                    h,
                    &pixels,
                    rgba_format,
                ) {
                    Ok((img_vk, mem_vk, view_vk)) => {
                        self.extra_pbr_textures.push((img_vk, mem_vk, view_vk));
                        uploaded_views.insert(key, view_vk);
                    }
                    Err(error) => {
                        eprintln!(
                            "[Vulkan][PBR] RGBA8 upload failed for '{}': {error}",
                            key.0.display()
                        );
                    }
                }
            }

            // 4. Bind maps, or reset an existing material set to defaults when no
            // assigned map resolved/uploaded. Count only materials with real maps.
            // Vulkan VUID-vkUpdateDescriptorSets-None-03047: never mutate an existing
            // descriptor set while it may still be bound in an in-flight command buffer.
            let mutates_existing_ds = items
                .iter()
                .any(|(mat_name, ..)| self.material_textures.contains_key(mat_name));
            if mutates_existing_ds {
                self.wait_in_flight_graphics_fences()?;
            }
            let mut bound_count = 0usize;
            for (mat_name, alb, norm, mr, em, cutoff, srgb, samplers) in items {
                let color_slot = if *srgb { 3 } else { 0 };
                let alb_opt = alb
                    .as_ref()
                    .and_then(|p| uploaded_views.get(&(p.clone(), color_slot, *cutoff)))
                    .copied();
                let norm_opt = norm
                    .as_ref()
                    .and_then(|p| uploaded_views.get(&(p.clone(), 1, 0)))
                    .copied();
                let mr_opt = mr
                    .as_ref()
                    .and_then(|p| uploaded_views.get(&(p.clone(), 2, 0)))
                    .copied();
                let em_opt = em
                    .as_ref()
                    .and_then(|p| uploaded_views.get(&(p.clone(), color_slot, 0)))
                    .copied();
                let has_actual_map =
                    alb_opt.is_some() || norm_opt.is_some() || mr_opt.is_some() || em_opt.is_some();
                let existing_ds = self
                    .material_textures
                    .get(mat_name)
                    .map(|&(_, _, _, descriptor_set)| descriptor_set);
                if !has_actual_map && existing_ds.is_none() {
                    continue;
                }
                let alb_v = alb_opt.unwrap_or(if *srgb {
                    self.pbr_mr_view
                } else {
                    self.pbr_albedo_view
                });
                let norm_v = norm_opt.unwrap_or(self.pbr_normal_view);
                let mr_v = mr_opt.unwrap_or(self.pbr_mr_view);
                let em_v = em_opt.unwrap_or(self.pbr_emissive_view);

                let ds = if let Some(existing_ds) = existing_ds {
                    existing_ds
                } else {
                    let new_ds = if let Some(recycled) = self.recycled_material_ds.pop() {
                        recycled
                    } else {
                        self.device.allocate_descriptor_sets(
                            &vk::DescriptorSetAllocateInfo::default()
                                .descriptor_pool(self.scene_desc_pool)
                                .set_layouts(&[self.scene_desc_layout]),
                        )?[0]
                    };
                    self.material_textures.insert(
                        mat_name.clone(),
                        (
                            vk::Image::null(),
                            vk::DeviceMemory::null(),
                            vk::ImageView::null(),
                            new_ds,
                        ),
                    );
                    new_ds
                };

                let ubo_info = [vk::DescriptorBufferInfo::default()
                    .buffer(self.scene_ubo.buffer)
                    .offset(0)
                    .range(std::mem::size_of::<SceneUniforms>() as vk::DeviceSize)];
                let shadow_img_info = [vk::DescriptorImageInfo::default()
                    .image_view(self.shadow_view)
                    .image_layout(vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL)];
                let shadow_samp_info =
                    [vk::DescriptorImageInfo::default().sampler(self.shadow_sampler)];
                let albedo_img_info = [vk::DescriptorImageInfo::default()
                    .image_view(alb_v)
                    .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
                let [albedo_sampler, normal_sampler, mr_sampler, emissive_sampler] =
                    self.resolve_pbr_samplers(*samplers)?;
                let albedo_samp_info = [vk::DescriptorImageInfo::default().sampler(albedo_sampler)];
                let normal_samp_info = [vk::DescriptorImageInfo::default().sampler(normal_sampler)];
                let mr_samp_info = [vk::DescriptorImageInfo::default().sampler(mr_sampler)];
                let emissive_samp_info =
                    [vk::DescriptorImageInfo::default().sampler(emissive_sampler)];
                let normal_img_info = [vk::DescriptorImageInfo::default()
                    .image_view(norm_v)
                    .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
                let mr_img_info = [vk::DescriptorImageInfo::default()
                    .image_view(mr_v)
                    .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
                let emissive_img_info = [vk::DescriptorImageInfo::default()
                    .image_view(em_v)
                    .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
                let skin_ubo_info = [vk::DescriptorBufferInfo::default()
                    .buffer(self.skin_ubo.buffer)
                    .offset(0)
                    .range(
                        std::mem::size_of::<crate::gpu_skinning::GpuSkinningUniform>()
                            as vk::DeviceSize,
                    )];

                self.device.update_descriptor_sets(
                    &[
                        vk::WriteDescriptorSet::default()
                            .dst_set(ds)
                            .dst_binding(0)
                            .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER_DYNAMIC)
                            .buffer_info(&ubo_info),
                        vk::WriteDescriptorSet::default()
                            .dst_set(ds)
                            .dst_binding(1)
                            .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                            .image_info(&shadow_img_info),
                        vk::WriteDescriptorSet::default()
                            .dst_set(ds)
                            .dst_binding(2)
                            .descriptor_type(vk::DescriptorType::SAMPLER)
                            .image_info(&shadow_samp_info),
                        vk::WriteDescriptorSet::default()
                            .dst_set(ds)
                            .dst_binding(3)
                            .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                            .image_info(&albedo_img_info),
                        vk::WriteDescriptorSet::default()
                            .dst_set(ds)
                            .dst_binding(4)
                            .descriptor_type(vk::DescriptorType::SAMPLER)
                            .image_info(&albedo_samp_info),
                        vk::WriteDescriptorSet::default()
                            .dst_set(ds)
                            .dst_binding(5)
                            .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                            .image_info(&normal_img_info),
                        vk::WriteDescriptorSet::default()
                            .dst_set(ds)
                            .dst_binding(6)
                            .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                            .image_info(&mr_img_info),
                        vk::WriteDescriptorSet::default()
                            .dst_set(ds)
                            .dst_binding(7)
                            .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                            .image_info(&emissive_img_info),
                        vk::WriteDescriptorSet::default()
                            .dst_set(ds)
                            .dst_binding(8)
                            .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER_DYNAMIC)
                            .buffer_info(&skin_ubo_info),
                        vk::WriteDescriptorSet::default()
                            .dst_set(ds)
                            .dst_binding(9)
                            .descriptor_type(vk::DescriptorType::SAMPLER)
                            .image_info(&normal_samp_info),
                        vk::WriteDescriptorSet::default()
                            .dst_set(ds)
                            .dst_binding(10)
                            .descriptor_type(vk::DescriptorType::SAMPLER)
                            .image_info(&mr_samp_info),
                        vk::WriteDescriptorSet::default()
                            .dst_set(ds)
                            .dst_binding(11)
                            .descriptor_type(vk::DescriptorType::SAMPLER)
                            .image_info(&emissive_samp_info),
                        vk::WriteDescriptorSet::default()
                            .dst_set(ds)
                            .dst_binding(12)
                            .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                            .image_info(&[vk::DescriptorImageInfo::default()
                                .image_view(self.raster_env.view())
                                .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)]),
                        vk::WriteDescriptorSet::default()
                            .dst_set(ds)
                            .dst_binding(13)
                            .descriptor_type(vk::DescriptorType::SAMPLER)
                            .image_info(&[
                                vk::DescriptorImageInfo::default().sampler(self.raster_env.sampler)
                            ]),
                    ],
                    &[],
                );
                if has_actual_map {
                    bound_count += 1;
                }
            }
            if descriptor_work {
                self.shadow_cache.invalidate_all();
            }
            Ok(bound_count)
        }
    }

    /// Stage bone matrices for the next render of each frame slot.
    pub fn upload_skin_matrices(&mut self, mats: &[Mat4], enabled: bool) -> Result<()> {
        let enabled = enabled && !mats.is_empty();
        if enabled || self.skin_uniform.flags[0] != 0 {
            self.skin_uniform =
                crate::gpu_skinning::GpuSkinningUniform::from_matrices(mats, enabled);
            self.pending_skin_uniform_slots = (1 << MAX_FRAMES_IN_FLIGHT) - 1;
        }
        Ok(())
    }

    /// The caller has waited for this frame slot's fence before touching its UBO region.
    pub(super) unsafe fn apply_skin_uniform(&mut self, slot: usize) -> Result<()> {
        let slot_mask = 1 << slot;
        if self.pending_skin_uniform_slots & slot_mask != 0 {
            let offset = (slot as vk::DeviceSize) * (self.skin_ubo_stride as vk::DeviceSize);
            upload_to_buffer_offset(
                &self.device,
                &self.skin_ubo,
                offset,
                bytemuck::bytes_of(&self.skin_uniform),
            )?;
            self.pending_skin_uniform_slots &= !slot_mask;
        }
        Ok(())
    }

    /// Load a PNG/JPG/TGA/BMP texture from disk into Vulkan VRAM as the default global PBR Albedo map!
    pub fn load_pbr_albedo_texture(&mut self, path: &std::path::Path) -> Result<()> {
        let img = image::open(path)?.to_rgba8();
        let (w, h) = img.dimensions();
        unsafe {
            self.wait_in_flight_graphics_fences()?;
            self.device.destroy_image_view(self.pbr_albedo_view, None);
            self.device.destroy_image(self.pbr_albedo_image, None);
            self.device.free_memory(self.pbr_albedo_memory, None);

            let (img_vk, mem_vk, view_vk) = create_rgba_texture(
                &self.instance,
                self.physical_device,
                &self.device,
                self.command_pool,
                self.graphics_queue,
                w,
                h,
                img.as_raw(),
            )?;
            self.pbr_albedo_image = img_vk;
            self.pbr_albedo_memory = mem_vk;
            self.pbr_albedo_view = view_vk;
            if let Some(ref mut rtx) = self.prod_rtx {
                rtx.update_fallback_texture_view(&self.device, self.pbr_albedo_view)?;
            }

            let albedo_img_info = [vk::DescriptorImageInfo::default()
                .image_view(self.pbr_albedo_view)
                .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
            self.device.update_descriptor_sets(
                &[vk::WriteDescriptorSet::default()
                    .dst_set(self.scene_desc_set)
                    .dst_binding(3)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .image_info(&albedo_img_info)],
                &[],
            );
        }
        self.shadow_cache.invalidate_all();
        Ok(())
    }

    pub(super) fn ensure_mesh_uploaded(
        &mut self,
        name: &str,
        data: &std::sync::Arc<MeshData>,
    ) -> Result<()> {
        let source = std::sync::Arc::downgrade(data);
        if let Some(mesh) = self.mesh_cache.get(name) {
            if std::sync::Weak::ptr_eq(&mesh.source, &source) {
                return Ok(());
            }
            self.invalidate_mesh(name);
        }
        if data.vertices.is_empty() || data.indices.is_empty() {
            return Ok(());
        }
        unsafe {
            let vb_bytes = bytemuck::cast_slice(&data.vertices);
            // Concatenate LOD 0 + all QEM LOD index buffers into one contiguous DEVICE_LOCAL IB!
            let mut all_indices: Vec<u32> = Vec::with_capacity(
                data.indices.len()
                    + data
                        .lod_meshes
                        .iter()
                        .map(|(_, idx)| idx.len())
                        .sum::<usize>(),
            );
            let mut lod_ranges = Vec::with_capacity(1 + data.lod_meshes.len());
            all_indices.extend_from_slice(&data.indices);
            lod_ranges.push(GpuLodRange {
                first_index: 0,
                index_count: data.indices.len() as u32,
                threshold: 0.0,
            });
            for (dist, lod_idx) in &data.lod_meshes {
                if !lod_idx.is_empty() {
                    let first_index = all_indices.len() as u32;
                    all_indices.extend_from_slice(lod_idx);
                    lod_ranges.push(GpuLodRange {
                        first_index,
                        index_count: lod_idx.len() as u32,
                        threshold: *dist,
                    });
                }
            }
            lod_ranges.sort_by(|a, b| {
                a.threshold
                    .partial_cmp(&b.threshold)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });

            // Automatic u16 index buffer for all meshes <= 65,535 vertices (-50% IB VRAM & bandwidth!)
            let use_u16 = data.vertices.len() <= u16::MAX as usize;
            let (index_type, ib_storage_u16, ib_bytes): (vk::IndexType, Vec<u16>, &[u8]) =
                if use_u16 {
                    let u16_idx: Vec<u16> = all_indices.iter().map(|&i| i as u16).collect();
                    (vk::IndexType::UINT16, u16_idx, &[])
                } else {
                    (
                        vk::IndexType::UINT32,
                        Vec::new(),
                        bytemuck::cast_slice(&all_indices),
                    )
                };
            let ib_slice: &[u8] = if use_u16 {
                bytemuck::cast_slice(&ib_storage_u16)
            } else {
                ib_bytes
            };

            let is_dynamic_skinned = !data.skin_weights.is_empty()
                || !data.morph_targets.is_empty()
                || name.contains("_Part_")
                || name.starts_with("SK_")
                || name.contains("Skinned");
            let hierarchy = if is_dynamic_skinned || !self.dragon_geometry_enabled {
                None
            } else {
                data.dragon_geometry.and_then(|settings| {
                    engine_core::dragon_geometry::ClusterHierarchy::build(
                        settings,
                        &data.vertices,
                        &data.indices,
                    )
                })
            };
            let (vb, ib) = if is_dynamic_skinned {
                let vb = self.mem_mgr.create_host_buffer(
                    &self.device,
                    &format!("vb_dyn_{}", name),
                    vb_bytes,
                    vk::BufferUsageFlags::VERTEX_BUFFER | vk::BufferUsageFlags::STORAGE_BUFFER,
                )?;
                let ib = self.mem_mgr.create_device_local_buffer(
                    &self.device,
                    self.command_pool,
                    self.graphics_queue,
                    &format!("ib_{}", name),
                    ib_slice,
                    vk::BufferUsageFlags::INDEX_BUFFER,
                )?;
                (vb, ib)
            } else {
                // Truly non-blocking async staging ring upload (0 wait_for_fences / 0 queue_wait_idle!)
                let gpu_vb = self.mem_mgr.alloc_device_local_buffer(
                    &self.device,
                    &format!("vb_static_{}", name),
                    vb_bytes.len(),
                    vk::BufferUsageFlags::VERTEX_BUFFER,
                )?;
                let gpu_ib = self.mem_mgr.alloc_device_local_buffer(
                    &self.device,
                    &format!("ib_{}", name),
                    ib_slice.len(),
                    vk::BufferUsageFlags::INDEX_BUFFER,
                )?;
                let submitted_async = self.staging_ring.submit_async_copies(
                    &self.device,
                    self.graphics_queue,
                    &[(vb_bytes, gpu_vb.buffer), (ib_slice, gpu_ib.buffer)],
                )?;
                if submitted_async {
                    (gpu_vb, gpu_ib)
                } else {
                    self.mem_mgr.free_buffer_immediate(&self.device, gpu_vb);
                    self.mem_mgr.free_buffer_immediate(&self.device, gpu_ib);
                    self.mem_mgr.create_device_local_buffer_pair_fenced(
                        &self.device,
                        self.command_pool,
                        self.graphics_queue,
                        self.transfer_fence,
                        &format!("vb_static_{}", name),
                        vb_bytes,
                        &format!("ib_{}", name),
                        ib_slice,
                    )?
                }
            };
            self.mesh_cache.insert(
                name.to_string(),
                GpuMesh {
                    source,
                    vb,
                    skin: is_dynamic_skinned.then(|| {
                        Box::new(SkinVertexUpdates {
                            vertex_count: data.vertices.len(),
                            latest: Vec::new(),
                            buffers: std::array::from_fn(|_| None),
                            previous_buffers: Default::default(),
                            previous_pose: Vec::new(),
                            pose_frame: None,
                            pending_slots: 0,
                            compute: None,
                            compute_unsupported: false,
                            gpu_active: false,
                            backend_history_cut: false,
                            auto_frame: None,
                        })
                    }),
                    ib,
                    index_type,
                    index_count: data.indices.len() as u32,
                    lod_ranges,
                    clusters: if is_dynamic_skinned || hierarchy.is_some() {
                        Vec::new()
                    } else {
                        super::mesh_clusters::build(&data.vertices, &data.indices)
                    },
                    hierarchy,
                },
            );
        }
        Ok(())
    }

    pub fn update_egui_textures(&mut self, delta: &egui::TexturesDelta) -> Result<()> {
        for (id, img_delta) in &delta.set {
            let (w, h, rgba) = match &img_delta.image {
                egui::ImageData::Color(c) => (
                    c.width() as u32,
                    c.height() as u32,
                    c.pixels
                        .iter()
                        .flat_map(|p| p.to_array())
                        .collect::<Vec<u8>>(),
                ),
                egui::ImageData::Font(f) => (
                    f.width() as u32,
                    f.height() as u32,
                    f.srgba_pixels(None)
                        .flat_map(|p| p.to_array())
                        .collect::<Vec<u8>>(),
                ),
            };

            if let Some(pos) = img_delta.pos {
                if let Some(existing) = self.ui_textures.get_mut(id) {
                    for y in 0..h {
                        for x in 0..w {
                            let dst_x = pos[0] as u32 + x;
                            let dst_y = pos[1] as u32 + y;
                            if dst_x < existing.width && dst_y < existing.height {
                                let si = ((y * w + x) * 4) as usize;
                                let di = ((dst_y * existing.width + dst_x) * 4) as usize;
                                existing.pixels[di..di + 4].copy_from_slice(&rgba[si..si + 4]);
                            }
                        }
                    }
                    let full_w = existing.width;
                    let full_h = existing.height;
                    let full_px = existing.pixels.clone();
                    self.upload_ui_texture(*id, full_w, full_h, full_px)?;
                    continue;
                }
            }
            self.upload_ui_texture(*id, w, h, rgba)?;
        }
        Ok(())
    }

    fn upload_ui_texture(
        &mut self,
        id: egui::TextureId,
        w: u32,
        h: u32,
        pixels: Vec<u8>,
    ) -> Result<()> {
        unsafe {
            // Defer old UI texture destruction safely across frames in flight instead of stalling with device_wait_idle() (Mandato 11 P8)
            if let Some(old) = self.ui_textures.remove(&id) {
                self.deferred_ui_textures
                    .push((self.frame_counter.wrapping_add(1), old));
            }

            let staging = create_buffer(
                &self.instance,
                self.physical_device,
                &self.device,
                pixels.len() as vk::DeviceSize,
                vk::BufferUsageFlags::TRANSFER_SRC,
            )?;
            upload_to_buffer(&self.device, &staging, &pixels)?;

            let img_info = vk::ImageCreateInfo::default()
                .image_type(vk::ImageType::TYPE_2D)
                .format(vk::Format::R8G8B8A8_UNORM)
                .extent(vk::Extent3D {
                    width: w,
                    height: h,
                    depth: 1,
                })
                .mip_levels(1)
                .array_layers(1)
                .samples(vk::SampleCountFlags::TYPE_1)
                .tiling(vk::ImageTiling::OPTIMAL)
                .usage(vk::ImageUsageFlags::TRANSFER_DST | vk::ImageUsageFlags::SAMPLED);
            let image = self.device.create_image(&img_info, None)?;
            let req = self.device.get_image_memory_requirements(image);
            let mem_type = find_memory_type(
                &self.instance,
                self.physical_device,
                req.memory_type_bits,
                vk::MemoryPropertyFlags::DEVICE_LOCAL,
            )?;
            let memory = self.device.allocate_memory(
                &vk::MemoryAllocateInfo::default()
                    .allocation_size(req.size)
                    .memory_type_index(mem_type),
                None,
            )?;
            self.device.bind_image_memory(image, memory, 0)?;

            // One-shot copy command
            let cmd = self.device.allocate_command_buffers(
                &vk::CommandBufferAllocateInfo::default()
                    .command_pool(self.command_pool)
                    .level(vk::CommandBufferLevel::PRIMARY)
                    .command_buffer_count(1),
            )?[0];
            self.device.begin_command_buffer(
                cmd,
                &vk::CommandBufferBeginInfo::default()
                    .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
            )?;
            let sub = vk::ImageSubresourceRange::default()
                .aspect_mask(vk::ImageAspectFlags::COLOR)
                .level_count(1)
                .layer_count(1);
            let to_dst = vk::ImageMemoryBarrier::default()
                .old_layout(vk::ImageLayout::UNDEFINED)
                .new_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
                .image(image)
                .subresource_range(sub)
                .dst_access_mask(vk::AccessFlags::TRANSFER_WRITE);
            self.device.cmd_pipeline_barrier(
                cmd,
                vk::PipelineStageFlags::TOP_OF_PIPE,
                vk::PipelineStageFlags::TRANSFER,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                &[to_dst],
            );
            let copy = vk::BufferImageCopy::default()
                .image_subresource(
                    vk::ImageSubresourceLayers::default()
                        .aspect_mask(vk::ImageAspectFlags::COLOR)
                        .layer_count(1),
                )
                .image_extent(vk::Extent3D {
                    width: w,
                    height: h,
                    depth: 1,
                });
            self.device.cmd_copy_buffer_to_image(
                cmd,
                staging.buffer,
                image,
                vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                &[copy],
            );
            let to_shader = vk::ImageMemoryBarrier::default()
                .old_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
                .new_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
                .image(image)
                .subresource_range(sub)
                .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                .dst_access_mask(vk::AccessFlags::SHADER_READ);
            self.device.cmd_pipeline_barrier(
                cmd,
                vk::PipelineStageFlags::TRANSFER,
                vk::PipelineStageFlags::FRAGMENT_SHADER,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                &[to_shader],
            );
            self.device.end_command_buffer(cmd)?;
            let cmds = [cmd];
            self.device.reset_fences(&[self.transfer_fence])?;
            self.device.queue_submit(
                self.graphics_queue,
                &[vk::SubmitInfo::default().command_buffers(&cmds)],
                self.transfer_fence,
            )?;
            self.device
                .wait_for_fences(&[self.transfer_fence], true, u64::MAX)?;
            self.device.free_command_buffers(self.command_pool, &[cmd]);
            destroy_buffer(&self.device, staging);

            let view = self.device.create_image_view(
                &vk::ImageViewCreateInfo::default()
                    .image(image)
                    .view_type(vk::ImageViewType::TYPE_2D)
                    .format(vk::Format::R8G8B8A8_UNORM)
                    .subresource_range(sub),
                None,
            )?;

            let ds = self.device.allocate_descriptor_sets(
                &vk::DescriptorSetAllocateInfo::default()
                    .descriptor_pool(self.ui_desc_pool)
                    .set_layouts(&[self.ui_desc_layout]),
            )?[0];
            let img_desc = [vk::DescriptorImageInfo::default()
                .image_view(view)
                .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
            let samp_desc = [vk::DescriptorImageInfo::default().sampler(self.ui_sampler)];
            self.device.update_descriptor_sets(
                &[
                    vk::WriteDescriptorSet::default()
                        .dst_set(ds)
                        .dst_binding(0)
                        .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                        .image_info(&img_desc),
                    vk::WriteDescriptorSet::default()
                        .dst_set(ds)
                        .dst_binding(1)
                        .descriptor_type(vk::DescriptorType::SAMPLER)
                        .image_info(&samp_desc),
                ],
                &[],
            );

            self.ui_textures.insert(
                id,
                UiTexture {
                    image,
                    memory,
                    view,
                    descriptor_set: ds,
                    width: w,
                    height: h,
                    pixels,
                },
            );
        }
        Ok(())
    }
}
