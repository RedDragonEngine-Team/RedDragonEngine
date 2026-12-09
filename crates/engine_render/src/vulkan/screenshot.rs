//! Vulkan Live Framebuffer Screenshot Capture & Clean GPU Resource Teardown (Drop).

use super::*;

impl VulkanRenderer {
    pub fn capture_screenshot_png(&self, path: &std::path::Path) -> Result<()> {
        let w = self.extent.width;
        let h = self.extent.height;
        if w == 0 || h == 0 || self.swapchain_images.is_empty() {
            anyhow::bail!("Swapchain not ready for screenshot");
        }
        let src_image = self.swapchain_images[self.last_presented_image.min(self.swapchain_images.len() - 1)];
        let byte_size = (w * h * 4) as vk::DeviceSize;

        unsafe {
            self.device.device_wait_idle()?;
            let staging = create_buffer(
                &self.instance,
                self.physical_device,
                &self.device,
                byte_size,
                vk::BufferUsageFlags::TRANSFER_DST,
            )?;

            let cmd = self.device.allocate_command_buffers(
                &vk::CommandBufferAllocateInfo::default()
                    .command_pool(self.command_pool)
                    .level(vk::CommandBufferLevel::PRIMARY)
                    .command_buffer_count(1),
            )?[0];
            self.device.begin_command_buffer(
                cmd,
                &vk::CommandBufferBeginInfo::default().flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
            )?;
            let sub = vk::ImageSubresourceRange::default()
                .aspect_mask(vk::ImageAspectFlags::COLOR)
                .level_count(1)
                .layer_count(1);
            let to_src = vk::ImageMemoryBarrier::default()
                .old_layout(vk::ImageLayout::PRESENT_SRC_KHR)
                .new_layout(vk::ImageLayout::TRANSFER_SRC_OPTIMAL)
                .image(src_image)
                .subresource_range(sub)
                .dst_access_mask(vk::AccessFlags::TRANSFER_READ);
            self.device.cmd_pipeline_barrier(
                cmd,
                vk::PipelineStageFlags::TRANSFER,
                vk::PipelineStageFlags::TRANSFER,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                &[to_src],
            );
            let region = vk::BufferImageCopy::default()
                .image_subresource(
                    vk::ImageSubresourceLayers::default()
                        .aspect_mask(vk::ImageAspectFlags::COLOR)
                        .layer_count(1),
                )
                .image_extent(vk::Extent3D { width: w, height: h, depth: 1 });
            self.device.cmd_copy_image_to_buffer(
                cmd,
                src_image,
                vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                staging.buffer,
                &[region],
            );
            let to_present = vk::ImageMemoryBarrier::default()
                .old_layout(vk::ImageLayout::TRANSFER_SRC_OPTIMAL)
                .new_layout(vk::ImageLayout::PRESENT_SRC_KHR)
                .image(src_image)
                .subresource_range(sub)
                .src_access_mask(vk::AccessFlags::TRANSFER_READ);
            self.device.cmd_pipeline_barrier(
                cmd,
                vk::PipelineStageFlags::TRANSFER,
                vk::PipelineStageFlags::BOTTOM_OF_PIPE,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                &[to_present],
            );
            self.device.end_command_buffer(cmd)?;
            let cmds = [cmd];
            self.device
                .queue_submit(self.graphics_queue, &[vk::SubmitInfo::default().command_buffers(&cmds)], vk::Fence::null())?;
            self.device.queue_wait_idle(self.graphics_queue)?;
            self.device.free_command_buffers(self.command_pool, &[cmd]);

            let ptr = self.device.map_memory(staging.memory, 0, byte_size, vk::MemoryMapFlags::empty())?;
            let raw = std::slice::from_raw_parts(ptr as *const u8, byte_size as usize);
            let mut rgba = vec![0u8; byte_size as usize];
            let is_bgra = matches!(
                self.swapchain_format,
                vk::Format::B8G8R8A8_UNORM | vk::Format::B8G8R8A8_SRGB
            );
            for i in (0..rgba.len()).step_by(4) {
                if is_bgra {
                    rgba[i] = raw[i + 2];
                    rgba[i + 1] = raw[i + 1];
                    rgba[i + 2] = raw[i];
                    rgba[i + 3] = 255;
                } else {
                    rgba[i..i + 4].copy_from_slice(&raw[i..i + 4]);
                }
            }
            self.device.unmap_memory(staging.memory);
            destroy_buffer(&self.device, staging);

            if let Some(parent) = path.parent() {
                if !parent.as_os_str().is_empty() {
                    std::fs::create_dir_all(parent)?;
                }
            }
            image::save_buffer(path, &rgba, w, h, image::ColorType::Rgba8)?;
        }
        Ok(())
    }
}

impl Drop for VulkanRenderer {
    fn drop(&mut self) {
        unsafe {
            let _ = self.device.device_wait_idle();
            for (_, m) in self.mesh_cache.drain() {
                self.mem_mgr.free_buffer_immediate(&self.device, m.vb);
                self.mem_mgr.free_buffer_immediate(&self.device, m.ib);
            }
            for (_, img) in self.managed_pbr_images.drain() {
                self.mem_mgr.free_image_immediate(&self.device, img);
            }
            self.mem_mgr.shutdown(&self.device);
            for f in &mut self.frames {
                f.particle_vb.destroy(&self.device);
                f.particle_ib.destroy(&self.device);
                f.particle_add_vb.destroy(&self.device);
                f.particle_add_ib.destroy(&self.device);
                f.ui_vb.destroy(&self.device);
                f.ui_ib.destroy(&self.device);
            }
            for (_, t) in self.ui_textures.drain() {
                self.device.destroy_image_view(t.view, None);
                self.device.destroy_image(t.image, None);
                self.device.free_memory(t.memory, None);
            }
            for (_, t) in self.deferred_ui_textures.drain(..) {
                self.device.destroy_image_view(t.view, None);
                self.device.destroy_image(t.image, None);
                self.device.free_memory(t.memory, None);
            }
            destroy_buffer(&self.device, GpuBuffer {
                buffer: self.scene_ubo.buffer,
                memory: self.scene_ubo.memory,
                size: self.scene_ubo.size,
            });
            self.device.destroy_pipeline(self.pre_pipeline, None);
            self.device.destroy_pipeline_layout(self.pre_pipeline_layout, None);
            self.device.destroy_descriptor_pool(self.pre_desc_pool, None);
            self.device.destroy_descriptor_set_layout(self.pre_desc_layout, None);
            self.device.destroy_image_view(self.pre_bg_view, None);
            self.device.destroy_image(self.pre_bg_image, None);
            self.device.free_memory(self.pre_bg_memory, None);
            self.device.destroy_image_view(self.pre_depth_view, None);
            self.device.destroy_image(self.pre_depth_image, None);
            self.device.free_memory(self.pre_depth_memory, None);
            self.device.destroy_image_view(self.pre_far_depth_view, None);
            self.device.destroy_image(self.pre_far_depth_image, None);
            self.device.free_memory(self.pre_far_depth_memory, None);
            for (_, (img, mem, view, _)) in self.pre_plate_cache.drain() {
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

            for (_, (img, mem, view, _)) in self.material_textures.drain() {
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
            if let Ok(cache_data) = self.device.get_pipeline_cache_data(self.pipeline_cache) {
                if !cache_data.is_empty() {
                    let _ = std::fs::create_dir_all("Saved/DDC");
                    let _ = std::fs::write("Saved/DDC/vk_pipeline_cache.bin", &cache_data);
                }
            }
            self.device.destroy_pipeline_cache(self.pipeline_cache, None);
            self.device.destroy_query_pool(self.timestamp_query_pool, None);
            for (img, mem, view) in self.extra_pbr_textures.drain(..) {
                self.device.destroy_image_view(view, None);
                self.device.destroy_image(img, None);
                self.device.free_memory(mem, None);
            }
            self.device.destroy_sampler(self.pbr_albedo_sampler, None);
            self.device.destroy_image_view(self.pbr_albedo_view, None);
            self.device.destroy_image(self.pbr_albedo_image, None);
            self.device.free_memory(self.pbr_albedo_memory, None);
            for (v, img, mem) in [
                (self.pbr_normal_view, self.pbr_normal_image, self.pbr_normal_memory),
                (self.pbr_mr_view, self.pbr_mr_image, self.pbr_mr_memory),
                (self.pbr_emissive_view, self.pbr_emissive_image, self.pbr_emissive_memory),
            ] {
                self.device.destroy_image_view(v, None);
                self.device.destroy_image(img, None);
                self.device.free_memory(mem, None);
            }
            self.device.destroy_buffer(self.skin_ubo.buffer, None);
            self.device.free_memory(self.skin_ubo.memory, None);

            self.device.destroy_pipeline(self.shadow_pipeline, None);
            self.device.destroy_pipeline_layout(self.shadow_pipeline_layout, None);
            self.device.destroy_framebuffer(self.shadow_framebuffer, None);
            self.device.destroy_render_pass(self.shadow_render_pass, None);
            self.device.destroy_sampler(self.shadow_sampler, None);
            self.device.destroy_image_view(self.shadow_view, None);
            self.device.destroy_image(self.shadow_image, None);
            self.device.free_memory(self.shadow_memory, None);

            self.device.destroy_pipeline(self.sky_pipeline, None);
            self.device.destroy_pipeline_layout(self.sky_pipeline_layout, None);
            self.device.destroy_pipeline(self.pipeline_fill, None);
            self.device.destroy_pipeline(self.pipeline_wireframe, None);
            self.device.destroy_pipeline(self.pipeline_vfx_alpha, None);
            self.device.destroy_pipeline(self.pipeline_vfx_additive, None);
            self.device.destroy_pipeline_layout(self.scene_pipeline_layout, None);
            self.device.destroy_descriptor_pool(self.scene_desc_pool, None);
            self.device.destroy_descriptor_set_layout(self.scene_desc_layout, None);

            self.device.destroy_pipeline(self.ui_pipeline, None);
            self.device.destroy_pipeline_layout(self.ui_pipeline_layout, None);
            self.device.destroy_sampler(self.ui_sampler, None);
            self.device.destroy_descriptor_pool(self.ui_desc_pool, None);
            self.device.destroy_descriptor_set_layout(self.ui_desc_layout, None);

            if let Some(ref mut gdp) = self.gpu_driven_pass {
                gdp.destroy(&self.device);
            }
            self.staging_ring.destroy(&self.device);
            self.device.destroy_fence(self.transfer_fence, None);
            for f in self.frames.drain(..) {
                self.device.destroy_fence(f.in_flight, None);
                self.device.destroy_semaphore(f.image_available, None);
            }
            for sem in self.render_finished_sems.drain(..) {
                self.device.destroy_semaphore(sem, None);
            }
            self.device.destroy_command_pool(self.command_pool, None);
            for fb in self.framebuffers.drain(..) {
                self.device.destroy_framebuffer(fb, None);
            }
            self.device.destroy_render_pass(self.render_pass, None);
            self.device.destroy_image_view(self.depth_view, None);
            self.device.destroy_image(self.depth_image, None);
            self.device.free_memory(self.depth_memory, None);
            for iv in self.swapchain_views.drain(..) {
                self.device.destroy_image_view(iv, None);
            }
            self.swapchain_loader.destroy_swapchain(self.swapchain, None);
            self.device.destroy_device(None);
            self.surface_loader.destroy_surface(self.surface, None);
            self.instance.destroy_instance(None);
        }
    }
}

