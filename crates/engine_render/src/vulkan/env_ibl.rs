//! Mandato 34 WS21 / WS09 — Raster HDRI image-based lighting resources.
//!
//! A single persistent `R16G16B16A16_SFLOAT` equirectangular image (1024×512, 6 mips) holds the
//! GGX-prefiltered specular pyramid (mip `k` = perceptual roughness `k/5`) produced by
//! [`crate::hdri_studio::prefilter_ggx_pyramid`]. Because the image (and its view) never changes,
//! every material descriptor set binds it once at creation (bindings 12/13) and HDRI swaps never
//! rewrite descriptors: new contents are copied in after all in-flight frames have retired.
//! Diffuse irradiance is carried as SH9 coefficients in the scene UBO.

use super::resource_manager::{AllocatedImage, VulkanMemoryManager};
use anyhow::Result;
use ash::vk;

pub const ENV_BASE_W: u32 = 1024;
pub const ENV_BASE_H: u32 = 512;
pub const ENV_LEVELS: u32 = 6;
pub const ENV_FORMAT: vk::Format = vk::Format::R16G16B16A16_SFLOAT;

pub(crate) struct RasterEnvironment {
    pub image: Option<AllocatedImage>,
    pub sampler: vk::Sampler,
    pub loaded: bool,
    /// SH9 irradiance coefficients (rgb in xyz) of the sun-extracted environment.
    pub sh9: [[f32; 4]; 9],
    pub source: Option<String>,
    pub uploads: u64,
}

impl super::VulkanRenderer {
    /// Mandato 34 WS21: loads an `.exr`/`.hdr` environment for **both** the raster path (SH9 diffuse +
    /// GGX-prefiltered specular + HDRI background) and, when available, the hardware RTX path (miss
    /// shader), so both renderers light the scene from the same data. With `extract_sun` the solar disc
    /// is removed from the map and returned in the report so the caller can drive a shadowed
    /// directional light with it (see [`crate::hdri_studio::sun_to_directional_light`]).
    pub fn load_hdri_environment(
        &mut self,
        path: &std::path::Path,
        rotation_deg: f32,
        intensity: f32,
        extract_sun: bool,
    ) -> Result<crate::hdri_studio::HdriEnvironmentBakeReport> {
        let t0 = std::time::Instant::now();
        let ddc = crate::hdri_studio::default_ddc_dir();
        let bake = crate::hdri_studio::bake_environment(
            path,
            ENV_BASE_W,
            ENV_LEVELS as usize,
            96,
            extract_sun,
            Some(&ddc),
        )?;
        let levels: Vec<Vec<u8>> = bake
            .pyramid
            .iter()
            .map(crate::hdri_studio::to_rgba16f_bytes)
            .collect();
        let t_up = std::time::Instant::now();
        unsafe {
            // No in-flight raster frame may sample the persistent env image while it is rewritten.
            self.wait_in_flight_graphics_fences()?;
            self.raster_env.upload(
                &self.device,
                self.command_pool,
                self.graphics_queue,
                &mut self.mem_mgr,
                &levels,
            )?;
        }
        for (i, c) in bake.sh9.coeffs.iter().enumerate() {
            self.raster_env.sh9[i] = [c[0], c[1], c[2], 0.0];
        }
        self.raster_env.loaded = true;
        self.raster_env.source = Some(path.display().to_string());
        self.settings.hdri_rotation_deg = rotation_deg;
        self.settings.hdri_intensity = intensity;
        // A raster-only load must not create persistent RTX objects. Retain the exact
        // linear base level for first use by either of the production RTX entry points.
        self.pending_rt_environment = if self.rt_hw_enabled {
            bake.pyramid.into_iter().next()
        } else { None };
        let mut report = bake.report;
        report.upload_ms = t_up.elapsed().as_secs_f64() * 1e3;
        report.total_ms = t0.elapsed().as_secs_f64() * 1e3;
        self.raster_env_info = Some(report.clone());
        Ok(report)
    }

    pub(super) fn upload_pending_rt_environment(&mut self) -> Result<()> {
        if let Some(img) = &self.pending_rt_environment {
            self.prod_rtx.as_mut().ok_or_else(||anyhow::anyhow!("RTX engine not initialized"))?
                .load_hdri_environment_image(&self.instance,self.physical_device,&self.device,
                    self.command_pool,self.graphics_queue,&mut self.mem_mgr,img)?;
            self.pending_rt_environment = None;
        }
        Ok(())
    }

    /// Unbinds the HDRI from raster (back to the analytic sky/ambient) and RTX (procedural sky).
    pub fn clear_hdri_environment(&mut self) {
        self.pending_rt_environment = None;
        self.raster_env.loaded = false;
        self.raster_env.source = None;
        self.raster_env_info = None;
        if let Some(ref mut p) = self.prod_rtx {
            p.clear_hdri_environment(&self.device, &mut self.mem_mgr);
        }
    }

    /// Path of the HDRI bound to the raster IBL, if any.
    pub fn raster_hdri_source(&self) -> Option<&str> {
        self.raster_env.source.as_deref()
    }

    /// Number of HDRI uploads into the persistent raster environment image (soak / lifetime telemetry).
    pub fn raster_hdri_upload_count(&self) -> u64 {
        self.raster_env.uploads
    }
}

impl RasterEnvironment {
    /// # Safety
    /// Must be called with a valid device/queue; performs one blocking upload at renderer creation.
    pub unsafe fn new(
        device: &ash::Device,
        command_pool: vk::CommandPool,
        queue: vk::Queue,
        mem: &mut VulkanMemoryManager,
    ) -> Result<Self> {
        let levels: Vec<Vec<u8>> = (0..ENV_LEVELS)
            .map(|k| vec![0u8; ((ENV_BASE_W >> k).max(1) * (ENV_BASE_H >> k).max(1) * 8) as usize])
            .collect();
        let image = mem.create_sampled_mip_image(
            device,
            command_pool,
            queue,
            "m34_raster_hdri_env",
            [ENV_BASE_W, ENV_BASE_H],
            ENV_FORMAT,
            &levels,
        )?;
        let sampler = device.create_sampler(
            &vk::SamplerCreateInfo::default()
                .mag_filter(vk::Filter::LINEAR)
                .min_filter(vk::Filter::LINEAR)
                .mipmap_mode(vk::SamplerMipmapMode::LINEAR)
                .address_mode_u(vk::SamplerAddressMode::REPEAT)
                .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_EDGE)
                .address_mode_w(vk::SamplerAddressMode::CLAMP_TO_EDGE)
                .min_lod(0.0)
                .max_lod(ENV_LEVELS as f32),
            None,
        )?;
        Ok(Self {
            image: Some(image),
            sampler,
            loaded: false,
            sh9: [[0.0; 4]; 9],
            source: None,
            uploads: 0,
        })
    }

    pub fn view(&self) -> vk::ImageView {
        self.image
            .as_ref()
            .map(|i| i.view)
            .unwrap_or(vk::ImageView::null())
    }

    /// Copies a full mip chain (`levels[k]` = RGBA16F bytes of `(W>>k) x (H>>k)`) into the persistent image.
    ///
    /// # Safety
    /// The caller must guarantee no in-flight command buffer samples the image (wait all frame fences first).
    pub unsafe fn upload(
        &mut self,
        device: &ash::Device,
        command_pool: vk::CommandPool,
        queue: vk::Queue,
        mem: &mut VulkanMemoryManager,
        levels: &[Vec<u8>],
    ) -> Result<()> {
        anyhow::ensure!(
            levels.len() == ENV_LEVELS as usize,
            "expected {ENV_LEVELS} env mip levels, got {}",
            levels.len()
        );
        for (k, l) in levels.iter().enumerate() {
            let expect = ((ENV_BASE_W >> k).max(1) * (ENV_BASE_H >> k).max(1) * 8) as usize;
            anyhow::ensure!(
                l.len() == expect,
                "env level {k}: {} bytes, expected {expect}",
                l.len()
            );
        }
        let image = self
            .image
            .as_ref()
            .map(|i| i.image)
            .ok_or_else(|| anyhow::anyhow!("env image missing"))?;
        let mut flat = Vec::with_capacity(levels.iter().map(|l| l.len()).sum());
        let mut regions = Vec::with_capacity(levels.len());
        for (k, l) in levels.iter().enumerate() {
            let off = flat.len() as vk::DeviceSize;
            flat.extend_from_slice(l);
            regions.push(
                vk::BufferImageCopy::default()
                    .buffer_offset(off)
                    .image_subresource(
                        vk::ImageSubresourceLayers::default()
                            .aspect_mask(vk::ImageAspectFlags::COLOR)
                            .mip_level(k as u32)
                            .layer_count(1),
                    )
                    .image_extent(vk::Extent3D {
                        width: (ENV_BASE_W >> k).max(1),
                        height: (ENV_BASE_H >> k).max(1),
                        depth: 1,
                    }),
            );
        }
        let staging = mem.create_host_buffer(
            device,
            "m34_env_staging",
            &flat,
            vk::BufferUsageFlags::TRANSFER_SRC,
        )?;
        let cmd = device.allocate_command_buffers(
            &vk::CommandBufferAllocateInfo::default()
                .command_pool(command_pool)
                .level(vk::CommandBufferLevel::PRIMARY)
                .command_buffer_count(1),
        )?[0];
        device.begin_command_buffer(
            cmd,
            &vk::CommandBufferBeginInfo::default()
                .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
        )?;
        let range = vk::ImageSubresourceRange::default()
            .aspect_mask(vk::ImageAspectFlags::COLOR)
            .level_count(ENV_LEVELS)
            .layer_count(1);
        let to_dst = vk::ImageMemoryBarrier::default()
            .old_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
            .new_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .image(image)
            .subresource_range(range)
            .src_access_mask(vk::AccessFlags::SHADER_READ)
            .dst_access_mask(vk::AccessFlags::TRANSFER_WRITE);
        device.cmd_pipeline_barrier(
            cmd,
            vk::PipelineStageFlags::FRAGMENT_SHADER | vk::PipelineStageFlags::COMPUTE_SHADER,
            vk::PipelineStageFlags::TRANSFER,
            vk::DependencyFlags::empty(),
            &[],
            &[],
            &[to_dst],
        );
        device.cmd_copy_buffer_to_image(
            cmd,
            staging.buffer,
            image,
            vk::ImageLayout::TRANSFER_DST_OPTIMAL,
            &regions,
        );
        let to_read = vk::ImageMemoryBarrier::default()
            .old_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
            .new_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .image(image)
            .subresource_range(range)
            .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
            .dst_access_mask(vk::AccessFlags::SHADER_READ);
        device.cmd_pipeline_barrier(
            cmd,
            vk::PipelineStageFlags::TRANSFER,
            vk::PipelineStageFlags::FRAGMENT_SHADER | vk::PipelineStageFlags::COMPUTE_SHADER,
            vk::DependencyFlags::empty(),
            &[],
            &[],
            &[to_read],
        );
        device.end_command_buffer(cmd)?;
        let fence = device.create_fence(&vk::FenceCreateInfo::default(), None)?;
        let cmds = [cmd];
        let res = device.queue_submit(
            queue,
            &[vk::SubmitInfo::default().command_buffers(&cmds)],
            fence,
        );
        let wait = res.and_then(|_| device.wait_for_fences(&[fence], true, u64::MAX));
        device.destroy_fence(fence, None);
        device.free_command_buffers(command_pool, &cmds);
        mem.free_buffer_immediate(device, staging);
        wait?;
        self.uploads += 1;
        Ok(())
    }

    /// # Safety
    /// Device must be idle.
    pub unsafe fn destroy(&mut self, device: &ash::Device, mem: &mut VulkanMemoryManager) {
        if let Some(img) = self.image.take() {
            mem.free_image_immediate(device, img);
        }
        if self.sampler != vk::Sampler::null() {
            device.destroy_sampler(self.sampler, None);
            self.sampler = vk::Sampler::null();
        }
    }
}
