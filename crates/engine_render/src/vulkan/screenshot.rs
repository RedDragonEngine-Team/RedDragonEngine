//! Screenshot requests, frame-owned GPU readback, and renderer teardown.

use super::*;
use engine_core::{logging::Logger, EngineContext};
use std::path::{Path, PathBuf};
use std::sync::Arc;

const MAX_PENDING_SCREENSHOTS: usize = 8;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Capture { Display, Raw, Motion, Scene, ResolvedHdr }

pub(super) struct ScreenshotRequest {
    path: PathBuf,
    logger: Arc<Logger>,
    kind: Capture,
}

impl ScreenshotRequest {
    fn report(self, result: Result<()>) {
        match result {
            Ok(()) => self
                .logger
                .info("Screenshot", format!("Saved {}", self.path.display())),
            Err(error) => self.logger.error(
                "Screenshot",
                format!("Failed to save {}: {error:#}", self.path.display()),
            ),
        }
    }
}

pub(super) struct ScreenshotReadback {
    request: ScreenshotRequest,
    staging: GpuBuffer,
    extent: vk::Extent2D,
    byte_count: usize,
    bgra: bool,
}

impl ScreenshotReadback {
    /// The frame fence (or device idle) has completed the transfer and its host barrier.
    unsafe fn write(&self, device: &ash::Device) -> Result<()> {
        let ptr = device.map_memory(
            self.staging.memory,
            0,
            self.byte_count as u64,
            vk::MemoryMapFlags::empty(),
        )?;
        let mut pixels = std::slice::from_raw_parts(ptr.cast::<u8>(), self.byte_count).to_vec();
        device.unmap_memory(self.staging.memory);
        if matches!(self.request.kind, Capture::Scene | Capture::ResolvedHdr) {
            let rgb = pixels.chunks_exact(8).flat_map(|px| [0,2,4].map(|i|
                half::f16::from_le_bytes([px[i],px[i+1]]).to_f32())).collect::<Vec<_>>();
            anyhow::ensure!(rgb.iter().all(|v|v.is_finite()), "Non-finite raster radiance");
            image::save_buffer_with_format(&self.request.path, bytemuck::cast_slice(&rgb),
                self.extent.width,self.extent.height,image::ColorType::Rgb32F,image::ImageFormat::OpenExr)?;
            return Ok(());
        }
        if self.request.kind == Capture::Motion {
            return engine_core::storage::write_atomic(&self.request.path, |writer| {
                use std::io::Write;
                writer.write_all(&self.extent.width.to_le_bytes())?;
                writer.write_all(&self.extent.height.to_le_bytes())?;
                writer.write_all(&pixels)?;
                Ok(())
            });
        }
        for pixel in pixels.chunks_exact_mut(4) {
            if self.bgra {
                pixel.swap(0, 2);
            }
            pixel[3] = 255;
        }
        if let Some(parent) = self
            .request
            .path
            .parent()
            .filter(|path| !path.as_os_str().is_empty())
        {
            std::fs::create_dir_all(parent)?;
        }
        if self.request.kind == Capture::Raw {
            std::fs::write(&self.request.path, pixels)?;
            return Ok(());
        }
        image::save_buffer_with_format(
            &self.request.path,
            &pixels,
            self.extent.width,
            self.extent.height,
            image::ColorType::Rgba8,
            image::ImageFormat::Png,
        )?;
        Ok(())
    }
}

impl VulkanRenderer {
    /// Queues a PNG from the next rendered image. Completion is reported to the engine logger.
    pub fn request_screenshot_png(&mut self, ctx: &EngineContext, path: &Path) -> Result<()> {
        self.queue_frame_capture(ctx, path, Capture::Display)
    }

    /// Tightly packed display RGBA8 for continuous frame sequences without PNG compression.
    pub fn request_display_rgba(&mut self, ctx: &EngineContext, path: &Path) -> Result<()> {
        self.queue_frame_capture(ctx,path,Capture::Raw)
    }

    /// Unexposed Lit raster attachment before screen-space effects, reconstruction and UI.
    pub fn request_raster_exr(&mut self, ctx: &EngineContext, path: &Path) -> Result<()> {
        self.queue_frame_capture(ctx,path,Capture::Scene)
    }

    /// Mandato 43 WS01: Unexposed linear HDR output AFTER temporal reconstruction / composition and BEFORE display tone mapping.
    pub fn request_resolved_hdr_exr(&mut self, ctx: &EngineContext, path: &Path) -> Result<()> {
        self.queue_frame_capture(ctx, path, Capture::ResolvedHdr)
    }

    /// Diagnostic only: copy the next TAA velocity attachment. The file contains
    /// little-endian u32 width/height followed by RGBA16F texels, tightly packed.
    /// RG = previous minus current NDC, B = 1 minus previous depth, A = validity/reactivity.
    pub fn request_raster_motion_dump(&mut self, ctx: &EngineContext, path: &Path) -> Result<()> {
        self.queue_frame_capture(ctx, path, Capture::Motion)
    }

    /// Blocks for submitted diagnostic captures without simulating any extra frames.
    pub fn flush_frame_captures(&mut self) -> Result<()> {
        unsafe {
            let completed = self.device.device_wait_idle();
            self.finish_all_screenshots(completed);
            completed?;
        }
        Ok(())
    }

    fn queue_frame_capture(
        &mut self,
        ctx: &EngineContext,
        path: &Path,
        kind: Capture,
    ) -> Result<()> {
        anyhow::ensure!(
            !self.frame_recovery_required,
            "Recreate the Vulkan renderer before requesting a screenshot"
        );
        anyhow::ensure!(!path.as_os_str().is_empty(), "Screenshot path is empty");
        anyhow::ensure!(
            self.screenshot_requests.len() < MAX_PENDING_SCREENSHOTS,
            "Screenshot queue is full"
        );
        anyhow::ensure!(
            matches!(kind, Capture::Motion | Capture::Scene | Capture::ResolvedHdr)
                || matches!(
                    self.swapchain_format,
                    vk::Format::B8G8R8A8_UNORM
                        | vk::Format::B8G8R8A8_SRGB
                        | vk::Format::R8G8B8A8_UNORM
                        | vk::Format::R8G8B8A8_SRGB
                ),
            "Screenshot requires an 8-bit RGBA or BGRA swapchain",
        );
        anyhow::ensure!(
            !self
                .screenshot_requests
                .iter()
                .any(|request| request.path.as_path() == path)
                && !self.frames.iter().any(|frame| frame
                    .screenshot
                    .as_ref()
                    .is_some_and(|readback| readback.request.path.as_path() == path)),
            "Screenshot already pending for {}",
            path.display(),
        );
        self.screenshot_requests.push_back(ScreenshotRequest {
            path: path.into(),
            logger: Arc::clone(&ctx.logger),
            kind,
        });
        Ok(())
    }

    /// Called after the render pass ends, while this command buffer still owns the acquired image.
    pub(super) unsafe fn record_screenshot_copy(
        &mut self,
        cmd: vk::CommandBuffer,
        image_index: usize,
        hdr_source: Option<(vk::Image, vk::Extent2D)>,
        resolved_hdr_source: Option<(vk::Image, vk::Extent2D)>,
        motion_source: Option<(vk::Image, vk::Extent2D)>,
    ) -> Option<ScreenshotReadback> {
        let request = self.screenshot_requests.pop_front()?;
        let (image, extent, layout, pixel_bytes) = if matches!(request.kind, Capture::Motion | Capture::Scene | Capture::ResolvedHdr) {
            let source = match request.kind {
                Capture::Scene => hdr_source,
                Capture::ResolvedHdr => resolved_hdr_source,
                _ => motion_source,
            };
            let Some((image, extent)) = source else {
                request.report(Err(anyhow::anyhow!(
                    "Requested raster attachment unavailable for transfer"
                )));
                return None;
            };
            (image, extent, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL, 8)
        } else {
            (
                self.swapchain_images[image_index],
                self.extent,
                vk::ImageLayout::PRESENT_SRC_KHR,
                4,
            )
        };
        let byte_count = u64::from(extent.width)
            .checked_mul(u64::from(extent.height))
            .and_then(|pixels| pixels.checked_mul(pixel_bytes))
            .and_then(|bytes| usize::try_from(bytes).ok())
            .filter(|&bytes| bytes > 0 && bytes <= isize::MAX as usize);
        let Some(byte_count) = byte_count else {
            request.report(Err(anyhow::anyhow!("Invalid screenshot extent {extent:?}")));
            return None;
        };
        let staging = match create_buffer(
            &self.instance,
            self.physical_device,
            &self.device,
            byte_count as u64,
            vk::BufferUsageFlags::TRANSFER_DST,
        ) {
            Ok(buffer) => buffer,
            Err(error) => {
                request.report(Err(error));
                return None;
            }
        };
        let subresource = vk::ImageSubresourceRange::default()
            .aspect_mask(vk::ImageAspectFlags::COLOR)
            .level_count(1)
            .layer_count(1);
        let image_barrier = vk::ImageMemoryBarrier::default()
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .image(image)
            .subresource_range(subresource);
        let to_transfer = image_barrier
            .old_layout(layout)
            .new_layout(vk::ImageLayout::TRANSFER_SRC_OPTIMAL)
            .src_access_mask(if matches!(request.kind, Capture::Motion | Capture::Scene | Capture::ResolvedHdr) {
                vk::AccessFlags::COLOR_ATTACHMENT_WRITE | vk::AccessFlags::SHADER_READ
            } else {
                vk::AccessFlags::empty()
            })
            .dst_access_mask(vk::AccessFlags::TRANSFER_READ);
        // The render pass's outgoing dependency makes its attachment writes available
        // before the final layout transition. There are no writes in PRESENT_SRC_KHR.
        self.device.cmd_pipeline_barrier(
            cmd,
            vk::PipelineStageFlags::ALL_COMMANDS,
            vk::PipelineStageFlags::TRANSFER,
            vk::DependencyFlags::empty(),
            &[],
            &[],
            &[to_transfer],
        );
        let copy = vk::BufferImageCopy::default()
            .image_subresource(
                vk::ImageSubresourceLayers::default()
                    .aspect_mask(vk::ImageAspectFlags::COLOR)
                    .layer_count(1),
            )
            .image_extent(vk::Extent3D {
                width: extent.width,
                height: extent.height,
                depth: 1,
            });
        self.device.cmd_copy_image_to_buffer(
            cmd,
            image,
            vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
            staging.buffer,
            &[copy],
        );
        let restore = image_barrier
            .old_layout(vk::ImageLayout::TRANSFER_SRC_OPTIMAL)
            .new_layout(layout)
            .src_access_mask(vk::AccessFlags::TRANSFER_READ)
            .dst_access_mask(if matches!(request.kind, Capture::Motion | Capture::Scene | Capture::ResolvedHdr) {
                vk::AccessFlags::SHADER_READ | vk::AccessFlags::COLOR_ATTACHMENT_WRITE
            } else {
                vk::AccessFlags::empty()
            });
        let to_host = vk::BufferMemoryBarrier::default()
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .buffer(staging.buffer)
            .size(byte_count as u64)
            .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
            .dst_access_mask(vk::AccessFlags::HOST_READ);
        self.device.cmd_pipeline_barrier(
            cmd,
            vk::PipelineStageFlags::TRANSFER,
            vk::PipelineStageFlags::HOST
                | if matches!(request.kind, Capture::Motion | Capture::Scene | Capture::ResolvedHdr) {
                    vk::PipelineStageFlags::FRAGMENT_SHADER
                        | vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT
                } else {
                    vk::PipelineStageFlags::BOTTOM_OF_PIPE
                },
            vk::DependencyFlags::empty(),
            &[],
            &[to_host],
            &[restore],
        );
        let bgra = matches!(
            self.swapchain_format,
            vk::Format::B8G8R8A8_UNORM | vk::Format::B8G8R8A8_SRGB
        );
        Some(ScreenshotReadback {
            request,
            staging,
            extent,
            byte_count,
            bgra,
        })
    }

    pub(super) unsafe fn finish_screenshot(
        &self,
        readback: ScreenshotReadback,
        completed: std::result::Result<(), vk::Result>,
    ) {
        let result = completed
            .map_err(anyhow::Error::from)
            .and_then(|_| readback.write(&self.device));
        destroy_buffer(&self.device, readback.staging);
        readback.request.report(result);
    }

    pub(super) unsafe fn finish_all_screenshots(
        &mut self,
        completed: std::result::Result<(), vk::Result>,
    ) {
        for index in 0..self.frames.len() {
            if let Some(readback) = self.frames[index].screenshot.take() {
                self.finish_screenshot(readback, completed);
            }
        }
    }
}

impl Drop for VulkanRenderer {
    fn drop(&mut self) {
        unsafe {
            let completed = self.device.device_wait_idle();
            self.finish_all_screenshots(completed);
            #[cfg(all(windows, target_pointer_width = "64"))]
            {
                self.xess_upscaler = None;
            }
            for request in self.screenshot_requests.drain(..) {
                request.report(Err(anyhow::anyhow!(
                    "Renderer closed before a screenshot frame was acquired"
                )));
            }
            for (_, m) in self.mesh_cache.drain() {
                self.mem_mgr.free_buffer_immediate(&self.device, m.vb);
                self.mem_mgr.free_buffer_immediate(&self.device, m.ib);
                if let Some(skin) = m.skin {
                    for buffer in skin
                        .buffers
                        .into_iter()
                        .chain(skin.previous_buffers)
                        .flatten()
                    {
                        self.mem_mgr.free_buffer_immediate(&self.device, buffer);
                    }
                }
            }
            self.retired_compute_skins.clear();
            self.compute_skinning.take();
            for (_, img) in self.managed_pbr_images.drain() {
                self.mem_mgr.free_image_immediate(&self.device, img);
            }
            if let Some(rtx) = self.prod_rtx.take() {
                rtx.destroy(
                    &self.instance,
                    &self.device,
                    self.command_pool,
                    &mut self.mem_mgr,
                );
            }
            self.raster_env.destroy(&self.device, &mut self.mem_mgr);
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
            destroy_buffer(
                &self.device,
                GpuBuffer {
                    buffer: self.scene_ubo.buffer,
                    memory: self.scene_ubo.memory,
                    size: self.scene_ubo.size,
                },
            );
            self.device.destroy_pipeline(self.pre_pipeline, None);
            self.device
                .destroy_pipeline_layout(self.pre_pipeline_layout, None);
            self.device
                .destroy_descriptor_pool(self.pre_desc_pool, None);
            self.device
                .destroy_descriptor_set_layout(self.pre_desc_layout, None);
            self.device.destroy_image_view(self.pre_bg_view, None);
            self.device.destroy_image(self.pre_bg_image, None);
            self.device.free_memory(self.pre_bg_memory, None);
            self.device.destroy_image_view(self.pre_depth_view, None);
            self.device.destroy_image(self.pre_depth_image, None);
            self.device.free_memory(self.pre_depth_memory, None);
            self.device
                .destroy_image_view(self.pre_far_depth_view, None);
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
                    let path = engine_core::storage::derived_data_cache_dir()
                        .join("vk_pipeline_cache.bin");
                    let _ = engine_core::storage::write_atomic(&path, |writer| {
                        Ok(std::io::Write::write_all(writer, &cache_data)?)
                    });
                }
            }
            self.device
                .destroy_pipeline_cache(self.pipeline_cache, None);
            self.device
                .destroy_query_pool(self.timestamp_query_pool, None);
            for (img, mem, view) in self.extra_pbr_textures.drain(..) {
                self.device.destroy_image_view(view, None);
                self.device.destroy_image(img, None);
                self.device.free_memory(mem, None);
            }
            self.device.destroy_sampler(self.pbr_albedo_sampler, None);
            for (_, sampler) in self.pbr_samplers.drain() {
                self.device.destroy_sampler(sampler, None);
            }
            self.device.destroy_image_view(self.pbr_albedo_view, None);
            self.device.destroy_image(self.pbr_albedo_image, None);
            self.device.free_memory(self.pbr_albedo_memory, None);
            for (v, img, mem) in [
                (
                    self.pbr_normal_view,
                    self.pbr_normal_image,
                    self.pbr_normal_memory,
                ),
                (self.pbr_mr_view, self.pbr_mr_image, self.pbr_mr_memory),
                (
                    self.pbr_emissive_view,
                    self.pbr_emissive_image,
                    self.pbr_emissive_memory,
                ),
            ] {
                self.device.destroy_image_view(v, None);
                self.device.destroy_image(img, None);
                self.device.free_memory(mem, None);
            }
            self.device.destroy_buffer(self.skin_ubo.buffer, None);
            self.device.free_memory(self.skin_ubo.memory, None);

            self.device.destroy_pipeline(self.shadow_pipeline, None);
            self.device
                .destroy_pipeline(self.shadow_masked_pipeline, None);
            self.device
                .destroy_pipeline_layout(self.shadow_pipeline_layout, None);
            self.device
                .destroy_framebuffer(self.shadow_framebuffer, None);
            self.device
                .destroy_render_pass(self.shadow_render_pass, None);
            self.device
                .destroy_render_pass(self.shadow_retained_render_pass, None);
            self.device.destroy_sampler(self.shadow_sampler, None);
            self.device.destroy_image_view(self.shadow_view, None);
            self.device.destroy_image(self.shadow_image, None);
            self.device.free_memory(self.shadow_memory, None);

            self.device.destroy_pipeline(self.sky_pipeline, None);
            self.device
                .destroy_pipeline_layout(self.sky_pipeline_layout, None);
            self.device.destroy_pipeline(self.pipeline_fill, None);
            self.device.destroy_pipeline(self.pipeline_wireframe, None);
            self.device.destroy_pipeline(self.pipeline_vfx_alpha, None);
            self.device
                .destroy_pipeline(self.pipeline_vfx_additive, None);
            self.device
                .destroy_pipeline(self.pipeline_vfx_overlay_alpha, None);
            self.device
                .destroy_pipeline(self.pipeline_vfx_overlay_additive, None);
            self.device
                .destroy_pipeline_layout(self.scene_pipeline_layout, None);
            self.device
                .destroy_descriptor_pool(self.scene_desc_pool, None);
            self.device
                .destroy_descriptor_set_layout(self.scene_desc_layout, None);

            self.device.destroy_pipeline(self.ui_pipeline, None);
            self.device
                .destroy_pipeline_layout(self.ui_pipeline_layout, None);
            self.device.destroy_sampler(self.ui_sampler, None);
            self.device.destroy_descriptor_pool(self.ui_desc_pool, None);
            self.device
                .destroy_descriptor_set_layout(self.ui_desc_layout, None);

            if let Some(ref mut gdp) = self.gpu_driven_pass {
                gdp.destroy(&self.device);
            }
            self.staging_ring.destroy(&self.device);
            self.device.destroy_fence(self.transfer_fence, None);
            for f in self.frames.drain(..) {
                self.device.destroy_fence(f.in_flight, None);
                self.device.destroy_semaphore(f.image_available, None);
            }
            self.device.destroy_command_pool(self.command_pool, None);
            self.destroy_swapchain_targets();
            self.device.destroy_render_pass(self.render_pass, None);
            self.device
                .destroy_render_pass(self.ui_overlay_render_pass, None);
            self.device.destroy_device(None);
            if let Some(ref sl) = self.surface_loader {
                if self.surface != vk::SurfaceKHR::null() {
                    sl.destroy_surface(self.surface, None);
                }
            }
            if let Some(ref loader) = self.debug_utils_loader {
                if self.debug_messenger != vk::DebugUtilsMessengerEXT::null() {
                    loader.destroy_debug_utils_messenger(self.debug_messenger, None);
                }
            }
            self.instance.destroy_instance(None);
        }
    }
}
