#[cfg(test)]
use crate::shaders::ShaderStage;
use crate::view_mode::{RasterAa, RasterTemporalDebug};
use crate::vulkan_helpers::{
    create_attachment, create_fullscreen_pipeline, create_sampled_scene_pass_with_formats,
};
use anyhow::Result;
use ash::vk;
use glam::{Mat4, Vec3};

const HISTORY_FORMAT: vk::Format = vk::Format::R16G16B16A16_SFLOAT;
const SHADER: &str = concat!(
    include_str!("../scene_uniforms.wgsl"),
    include_str!("../tonemap.wgsl"),
    include_str!("raster_resolve.wgsl")
);
type Image = (vk::Image, vk::DeviceMemory, vk::ImageView);

#[derive(Clone, Copy)]
pub(super) struct HistoryCamera {
    pub matrix: Mat4,
    pub stable: Mat4,
    pub viewport: [f32; 4],
    pub eye: Vec3,
    pub direction: Vec3,
    pub fov: f32,
    pub world: u64,
    pub configuration: [u32; 4],
    pub asset_versions: [u64; 2],
    pub lighting: [f32; 4],
}

impl HistoryCamera {
    // History is stored on the output pixel grid, independent of the sampling phase.
    fn reproject(&self, previous: Self) -> Mat4 {
        if self.stable == previous.stable {
            Mat4::IDENTITY
        } else {
            previous.stable * self.stable.inverse()
        }
    }

    fn continuous(&self, current: &Self) -> bool {
        self.world == current.world
            && self.configuration == current.configuration
            && self.asset_versions == current.asset_versions
            && self.viewport == current.viewport
            && self.eye.distance_squared(current.eye) < 0.04
            && self.direction.dot(current.direction) > 0.985
            && (self.fov - current.fov).abs() < 1.5
            && self
                .lighting
                .iter()
                .zip(current.lighting)
                .all(|(&a, b)| (a - b).abs() < 0.2 * (a.abs() + 0.1))
    }
}

pub(super) fn jitter_with_offset(matrix: Mat4, jx: f32, jy: f32, width: f32, height: f32) -> Mat4 {
    Mat4::from_translation(Vec3::new(
        (2.0 * jx) / width.max(1.0),
        (2.0 * jy) / height.max(1.0),
        0.0,
    )) * matrix
}

pub(super) fn jitter(matrix: Mat4, step: usize, width: f32, height: f32) -> Mat4 {
    // Halton (2,3) pairs centred on the pixel, in physical viewport pixels.
    let x = [0.5, 0.25, 0.75, 0.125, 0.625, 0.375, 0.875, 0.0625][step % 8];
    let y = [3., 6., 1., 4., 7., 2., 5., 8.][step % 8] / 9.0;
    Mat4::from_translation(Vec3::new(
        (2.0 * x - 1.0) / width,
        (2.0 * y - 1.0) / height,
        0.0,
    )) * matrix
}

#[repr(C)]
#[derive(bytemuck::Pod, bytemuck::Zeroable, Copy, Clone)]
struct Push {
    clip_to_previous: [[f32; 4]; 4],
    viewport: [f32; 4],
    options: [f32; 4],
    output_viewport: [f32; 4],
    internal: [f32; 4],
}

pub(super) struct RasterResolve {
    device: ash::Device,
    extent: vk::Extent2D,
    images: Vec<Image>,
    pub hdr_fill: vk::Pipeline,
    pub hdr_depth_prepass: vk::Pipeline,
    pub hdr_fill_early_z: vk::Pipeline,
    pub hdr_wire: vk::Pipeline,
    pub hdr_alpha: vk::Pipeline,
    pub hdr_add: vk::Pipeline,
    pub hdr_sky: vk::Pipeline,
    hdr_scene_layout: vk::PipelineLayout,
    hdr_depth_layout: vk::PipelineLayout,
    hdr_sky_layout: vk::PipelineLayout,
    pub scene_pass: vk::RenderPass,
    pub scene_fb: vk::Framebuffer,
    motion_pass: vk::RenderPass,
    motion_fb: vk::Framebuffer,
    motion_dump_supported: bool,
    motion_layout: vk::PipelineLayout,
    motion_pipeline: vk::Pipeline,
    packed_motion_layout: vk::PipelineLayout,
    packed_motion_pipeline: vk::Pipeline,
    reactive_motion_layout: vk::PipelineLayout,
    reactive_motion_pipeline: vk::Pipeline,
    models: std::collections::HashMap<engine_core::world::EntityId, Mat4>,
    next_models: std::collections::HashMap<engine_core::world::EntityId, Mat4>,
    contains_skinned: bool,
    contains_translucent: bool,
    resolve_pass: vk::RenderPass,
    outputs: Vec<vk::Framebuffer>,
    sets: Vec<vk::DescriptorSet>,
    live_outputs: [Option<vk::ImageView>; 3],
    pool: vk::DescriptorPool,
    set_layout: vk::DescriptorSetLayout,
    layout: vk::PipelineLayout,
    pipeline: vk::Pipeline,
    initialized: bool,
    output_side: usize,
    pub sequence: usize,
    pub previous: Option<HistoryCamera>,
    pub stats: crate::view_mode::RasterResolveStats,
}

impl RasterResolve {
    pub fn hdr_image(&self) -> Option<vk::Image> {
        self.motion_dump_supported.then(||self.images[0].0)
    }

    /// Mandato 43 WS01: Post-composition, post-temporal-resolve linear HDR image (`next_history`).
    pub fn resolved_hdr_image(&self) -> Option<vk::Image> {
        self.motion_dump_supported
            .then(|| self.images[2 + (self.output_side ^ 1)].0)
    }

    pub fn surface_views(&self) -> [vk::ImageView;2] {
        [self.images[5].2,self.images[6].2]
    }

    pub fn diffuse_specular_views(&self) -> [vk::ImageView; 2] {
        [self.images[7].2, self.images[8].2]
    }

    pub fn scene_color_view(&self) -> vk::ImageView {
        self.images[0].2
    }

    pub fn scene_depth_view(&self) -> vk::ImageView {
        self.images[1].2
    }

    pub fn extent(&self) -> vk::Extent2D {
        self.extent
    }

    pub(super) fn motion_image(&self) -> Option<vk::Image> {
        self.motion_dump_supported.then(|| self.images[4].0)
    }

    pub unsafe fn bind_live_outputs(
        &mut self,
        ssr_view: Option<vk::ImageView>,
        hybrid_view: Option<vk::ImageView>,
        vfx_view: Option<vk::ImageView>,
        frames: &[super::FrameContext],
    ) -> Result<()> {
        let outputs = [ssr_view, hybrid_view, vfx_view];
        if self.live_outputs == outputs {
            return Ok(());
        }
        // Both ping-pong descriptor sets can still be referenced by other frame slots.
        let fences: Vec<_> = frames.iter().map(|frame| frame.in_flight).collect();
        self.device.wait_for_fences(&fences, true, u64::MAX)?;
        let fallback = self.images[0].2;
        for side in 0..2 {
            for (binding, view) in [
                (4, ssr_view.unwrap_or(fallback)),
                (5, hybrid_view.unwrap_or(fallback)),
                (6, vfx_view.unwrap_or(fallback)),
            ] {
                let info = [vk::DescriptorImageInfo::default()
                    .image_view(view)
                    .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
                self.device.update_descriptor_sets(
                    &[vk::WriteDescriptorSet::default()
                        .dst_set(self.sets[side])
                        .dst_binding(binding)
                        .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                        .image_info(&info)],
                    &[],
                );
            }
        }
        self.live_outputs = outputs;
        Ok(())
    }

    pub unsafe fn new(
        instance: &ash::Instance,
        pd: vk::PhysicalDevice,
        device: &ash::Device,
        format: vk::Format,
        extent: vk::Extent2D,
        views: &[vk::ImageView],
        pipeline_cache: vk::PipelineCache,
        scene_layout: vk::DescriptorSetLayout,
        inst_layout: Option<vk::DescriptorSetLayout>,
        ubo: vk::Buffer,
    ) -> Result<Self> {
        anyhow::ensure!(instance.get_physical_device_properties(pd).limits.max_color_attachments >= 5,
            "Lit HDR requires five color attachments");
        let color =
            vk::FormatFeatureFlags::COLOR_ATTACHMENT | vk::FormatFeatureFlags::SAMPLED_IMAGE;
        for (fmt, features) in [
            (format, color),
            (HISTORY_FORMAT, color),
            (
                vk::Format::D32_SFLOAT,
                vk::FormatFeatureFlags::DEPTH_STENCIL_ATTACHMENT
                    | vk::FormatFeatureFlags::SAMPLED_IMAGE,
            ),
        ] {
            anyhow::ensure!(
                instance
                    .get_physical_device_format_properties(pd, fmt)
                    .optimal_tiling_features
                    .contains(features),
                "Raster resolve attachment format unsupported: {fmt:?}"
            );
        }
        let mut r = Self {
            device: device.clone(),
            extent,
            images: Vec::new(),
            hdr_fill: vk::Pipeline::null(),
            hdr_depth_prepass: vk::Pipeline::null(),
            hdr_fill_early_z: vk::Pipeline::null(),
            hdr_wire: vk::Pipeline::null(),
            hdr_alpha: vk::Pipeline::null(),
            hdr_add: vk::Pipeline::null(),
            hdr_sky: vk::Pipeline::null(),
            hdr_scene_layout: vk::PipelineLayout::null(),
            hdr_depth_layout: vk::PipelineLayout::null(),
            hdr_sky_layout: vk::PipelineLayout::null(),
            scene_pass: vk::RenderPass::null(),
            scene_fb: vk::Framebuffer::null(),
            motion_pass: vk::RenderPass::null(),
            motion_fb: vk::Framebuffer::null(),
            motion_dump_supported: instance
                .get_physical_device_format_properties(pd, HISTORY_FORMAT)
                .optimal_tiling_features
                .contains(vk::FormatFeatureFlags::TRANSFER_SRC),
            motion_layout: vk::PipelineLayout::null(),
            motion_pipeline: vk::Pipeline::null(),
            packed_motion_layout: vk::PipelineLayout::null(),
            packed_motion_pipeline: vk::Pipeline::null(),
            reactive_motion_layout: vk::PipelineLayout::null(),
            reactive_motion_pipeline: vk::Pipeline::null(),
            models: Default::default(),
            next_models: Default::default(),
            contains_skinned: false,
            contains_translucent: false,
            resolve_pass: vk::RenderPass::null(),
            outputs: Vec::new(),
            sets: Vec::new(),
            live_outputs: [None; 3],
            pool: vk::DescriptorPool::null(),
            set_layout: vk::DescriptorSetLayout::null(),
            layout: vk::PipelineLayout::null(),
            pipeline: vk::Pipeline::null(),
            initialized: false,
            output_side: 0,
            sequence: 0,
            previous: None,
            stats: Default::default(),
        };
        let color_usage = vk::ImageUsageFlags::COLOR_ATTACHMENT | vk::ImageUsageFlags::SAMPLED;
        let motion_usage = if r.motion_dump_supported {
            color_usage | vk::ImageUsageFlags::TRANSFER_SRC
        } else {
            color_usage
        };
        // Mandato 43 WS01: Compact 24 B/px 5-MRT GBuffer (-25% bandwidth vs 32 B/px):
        // MRT1 normal_rough = A2B10G10R10_UNORM_PACK32 (4 B/px, 0.09° oct-normal + 10-bit roughness)
        // MRT2 environment  = B10G11R11_UFLOAT_PACK32  (4 B/px, non-negative HDR IBL radiance)
        let supports_color = |f: vk::Format| {
            instance
                .get_physical_device_format_properties(pd, f)
                .optimal_tiling_features
                .contains(color)
        };
        let normal_fmt = if supports_color(vk::Format::A2B10G10R10_UNORM_PACK32) {
            vk::Format::A2B10G10R10_UNORM_PACK32
        } else {
            HISTORY_FORMAT
        };
        let env_fmt = if supports_color(vk::Format::B10G11R11_UFLOAT_PACK32) {
            vk::Format::B10G11R11_UFLOAT_PACK32
        } else {
            HISTORY_FORMAT
        };
        for (fmt, usage, aspect) in [
            (HISTORY_FORMAT, motion_usage, vk::ImageAspectFlags::COLOR),
            (
                vk::Format::D32_SFLOAT,
                vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT | vk::ImageUsageFlags::SAMPLED,
                vk::ImageAspectFlags::DEPTH,
            ),
            (HISTORY_FORMAT, motion_usage, vk::ImageAspectFlags::COLOR),
            (HISTORY_FORMAT, motion_usage, vk::ImageAspectFlags::COLOR),
            (HISTORY_FORMAT, motion_usage, vk::ImageAspectFlags::COLOR),
            (normal_fmt, color_usage, vk::ImageAspectFlags::COLOR),
            (env_fmt, color_usage, vk::ImageAspectFlags::COLOR),
            (vk::Format::R8G8B8A8_UNORM, color_usage, vk::ImageAspectFlags::COLOR),
            (vk::Format::R8G8B8A8_UNORM, color_usage, vk::ImageAspectFlags::COLOR),
        ] {
            r.images.push(create_attachment(
                instance, pd, device, extent, fmt, usage, aspect,
            )?);
        }
        r.scene_pass = create_sampled_scene_pass_with_formats(device, HISTORY_FORMAT, normal_fmt, env_fmt)?;
        // Keep pipeline layouts alive for the full lifetime of their HDR pipelines
        // (prevents NVIDIA driver UAF on vkCmdDraw* when layouts are destroyed prematurely).
        let (layout, fill, wire, alpha, add) = crate::vulkan_helpers::create_scene_pipelines(
            device, r.scene_pass, scene_layout, inst_layout, pipeline_cache, true)?;
        r.hdr_scene_layout = layout;
        (r.hdr_fill, r.hdr_wire, r.hdr_alpha, r.hdr_add) = (fill, wire, alpha, add);
        let (depth_layout, depth_pre, early_z) = crate::vulkan_helpers::create_depth_prepass_and_early_z_pipelines(
            device, r.scene_pass, scene_layout, inst_layout, pipeline_cache)?;
        r.hdr_depth_layout = depth_layout;
        (r.hdr_depth_prepass, r.hdr_fill_early_z) = (depth_pre, early_z);
        let (sky_layout, sky) = crate::vulkan_helpers::create_sky_pipeline(
            device, r.scene_pass, scene_layout, pipeline_cache, true)?;
        r.hdr_sky_layout = sky_layout;
        r.hdr_sky = sky;
        let views_hdr = [0,1,5,6,7,8].map(|i|r.images[i].2);
        r.scene_fb = device.create_framebuffer(&vk::FramebufferCreateInfo::default()
            .render_pass(r.scene_pass).attachments(&views_hdr)
            .width(extent.width).height(extent.height).layers(1),None)?;
        let attachment = |fmt, final_layout| {
            vk::AttachmentDescription::default()
                .format(fmt)
                .samples(vk::SampleCountFlags::TYPE_1)
                .load_op(vk::AttachmentLoadOp::DONT_CARE)
                .store_op(vk::AttachmentStoreOp::STORE)
                .initial_layout(vk::ImageLayout::UNDEFINED)
                .final_layout(final_layout)
        };
        let attachments = [
            attachment(format, vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL),
            attachment(HISTORY_FORMAT, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL),
        ];
        let refs = [0, 1].map(|i| {
            vk::AttachmentReference::default()
                .attachment(i)
                .layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
        });
        let subpasses = [vk::SubpassDescription::default()
            .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
            .color_attachments(&refs)];
        // Include acquire's semaphore wait and earlier history sampling before either
        // attachment's implicit layout transition (including a discarded old layout).
        let deps = [vk::SubpassDependency::default()
            .src_subpass(vk::SUBPASS_EXTERNAL)
            .dst_subpass(0)
            .src_stage_mask(
                vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT
                    | vk::PipelineStageFlags::FRAGMENT_SHADER
                    | vk::PipelineStageFlags::EARLY_FRAGMENT_TESTS
                    | vk::PipelineStageFlags::LATE_FRAGMENT_TESTS,
            )
            .dst_stage_mask(vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT)
            .src_access_mask(vk::AccessFlags::SHADER_READ | vk::AccessFlags::COLOR_ATTACHMENT_WRITE)
            .dst_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE)];
        r.resolve_pass = device.create_render_pass(
            &vk::RenderPassCreateInfo::default()
                .attachments(&attachments)
                .subpasses(&subpasses)
                .dependencies(&deps),
            None,
        )?;
        for &view in views {
            for side in 0..2 {
                let attachments = [view, r.images[2 + side].2];
                r.outputs.push(
                    device.create_framebuffer(
                        &vk::FramebufferCreateInfo::default()
                            .render_pass(r.resolve_pass)
                            .attachments(&attachments)
                            .width(extent.width)
                            .height(extent.height)
                            .layers(1),
                        None,
                    )?,
                );
            }
        }
        let motion_attachment =
            [
                attachment(HISTORY_FORMAT, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
                    .load_op(vk::AttachmentLoadOp::CLEAR),
            ];
        let subpasses = [vk::SubpassDescription::default()
            .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
            .color_attachments(&refs[..1])];
        r.motion_pass = device.create_render_pass(
            &vk::RenderPassCreateInfo::default()
                .attachments(&motion_attachment)
                .subpasses(&subpasses)
                .dependencies(&deps),
            None,
        )?;
        r.motion_fb = device.create_framebuffer(
            &vk::FramebufferCreateInfo::default()
                .render_pass(r.motion_pass)
                .attachments(&[r.images[4].2])
                .width(extent.width)
                .height(extent.height)
                .layers(1),
            None,
        )?;
        let bindings = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11].map(|binding| {
            vk::DescriptorSetLayoutBinding::default()
                .binding(binding)
                .descriptor_type(if binding == 7 { vk::DescriptorType::UNIFORM_BUFFER_DYNAMIC } else { vk::DescriptorType::SAMPLED_IMAGE })
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT)
        });
        r.set_layout = device.create_descriptor_set_layout(
            &vk::DescriptorSetLayoutCreateInfo::default().bindings(&bindings),
            None,
        )?;
        let sizes = [vk::DescriptorPoolSize::default()
            .ty(vk::DescriptorType::SAMPLED_IMAGE)
            .descriptor_count(22), vk::DescriptorPoolSize::default().ty(vk::DescriptorType::UNIFORM_BUFFER_DYNAMIC).descriptor_count(2)];
        r.pool = device.create_descriptor_pool(
            &vk::DescriptorPoolCreateInfo::default()
                .max_sets(2)
                .pool_sizes(&sizes),
            None,
        )?;
        r.sets = device.allocate_descriptor_sets(
            &vk::DescriptorSetAllocateInfo::default()
                .descriptor_pool(r.pool)
                .set_layouts(&[r.set_layout; 2]),
        )?;
        for side in 0..2 {
            let buffer = [vk::DescriptorBufferInfo::default().buffer(ubo)
                .range(std::mem::size_of::<super::SceneUniforms>() as u64)];
            device.update_descriptor_sets(&[vk::WriteDescriptorSet::default().dst_set(r.sets[side])
                .dst_binding(7).descriptor_type(vk::DescriptorType::UNIFORM_BUFFER_DYNAMIC).buffer_info(&buffer)], &[]);
            for (binding, image, layout) in [
                (0, 0, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL),
                (1, 1, vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL),
                (2, 3 - side, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL),
                (3, 4, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL),
                (4, 0, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL),
                (5, 0, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL),
                (6, 0, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL),
                (8, 5, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL),
                (9, 6, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL),
                (10, 7, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL),
                (11, 8, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL),
            ] {
                let info = [vk::DescriptorImageInfo::default()
                    .image_view(r.images[image].2)
                    .image_layout(layout)];
                device.update_descriptor_sets(
                    &[vk::WriteDescriptorSet::default()
                        .dst_set(r.sets[side])
                        .dst_binding(binding)
                        .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                        .image_info(&info)],
                    &[],
                );
            }
        }
        (r.layout, r.pipeline) = create_fullscreen_pipeline(
            device,
            r.resolve_pass,
            r.set_layout,
            pipeline_cache,
            SHADER,
            c"vs_resolve",
            c"fs_resolve",
            std::mem::size_of::<Push>() as u32,
            2,
            None,
        )?;
        (r.motion_layout, r.motion_pipeline) = create_fullscreen_pipeline(
            device,
            r.motion_pass,
            r.set_layout,
            pipeline_cache,
            include_str!("raster_motion.wgsl"),
            c"vs_motion",
            c"fs_motion",
            128,
            1,
            Some(std::mem::size_of::<engine_core::mesh::Vertex>() as u32),
        )?;
        (r.packed_motion_layout, r.packed_motion_pipeline) = create_fullscreen_pipeline(
            device,
            r.motion_pass,
            r.set_layout,
            pipeline_cache,
            include_str!("raster_motion.wgsl"),
            c"vs_motion",
            c"fs_motion",
            128,
            1,
            Some(crate::gpu_skinning::SKIN_POSITION_STRIDE),
        )?;
        (r.reactive_motion_layout, r.reactive_motion_pipeline) = create_fullscreen_pipeline(
            device,
            r.motion_pass,
            r.set_layout,
            pipeline_cache,
            include_str!("raster_motion.wgsl"),
            c"vs_motion",
            c"fs_reactive",
            128,
            1,
            Some(std::mem::size_of::<engine_core::mesh::Vertex>() as u32),
        )?;
        Ok(r)
    }

    pub unsafe fn begin_scene(&mut self, cmd: vk::CommandBuffer) {
        // The intermediate attachments live across in-flight submissions on one graphics queue.
        let stages = vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT
            | vk::PipelineStageFlags::EARLY_FRAGMENT_TESTS
            | vk::PipelineStageFlags::LATE_FRAGMENT_TESTS;
        self.device.cmd_pipeline_barrier(
            cmd,
            vk::PipelineStageFlags::COMPUTE_SHADER | vk::PipelineStageFlags::FRAGMENT_SHADER | stages,
            stages,
            vk::DependencyFlags::empty(),
            &[vk::MemoryBarrier::default()
                .src_access_mask(
                    vk::AccessFlags::SHADER_READ
                        | vk::AccessFlags::COLOR_ATTACHMENT_WRITE
                        | vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE,
                )
                .dst_access_mask(
                    vk::AccessFlags::COLOR_ATTACHMENT_WRITE
                        | vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE,
                )],
            &[],
            &[],
        );
        if !self.initialized {
            let init = vk::ImageMemoryBarrier::default()
                .image(self.images[3].0)
                .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .old_layout(vk::ImageLayout::UNDEFINED)
                .new_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
                .subresource_range(
                    vk::ImageSubresourceRange::default()
                        .aspect_mask(vk::ImageAspectFlags::COLOR)
                        .level_count(1)
                        .layer_count(1),
                )
                .dst_access_mask(vk::AccessFlags::SHADER_READ);
            self.device.cmd_pipeline_barrier(
                cmd,
                vk::PipelineStageFlags::TOP_OF_PIPE,
                vk::PipelineStageFlags::FRAGMENT_SHADER,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                &[init],
            );
            self.initialized = true;
        }
    }

    pub unsafe fn record(
        &mut self,
        cmd: vk::CommandBuffer,
        image: usize,
        mode: RasterAa,
        debug: RasterTemporalDebug,
        current: HistoryCamera,
        sharpen: f32,
        scene_changed: bool,
        items: &[super::scene_cache::PersistentDrawItem],
        meshes: &std::collections::HashMap<String, super::GpuMesh>,
        slot: usize,
        frame: u64,
        snap: bool,
        output_viewport: [f32; 4],
        internal: vk::Extent2D,
        ssr_diagnostic: bool,
        ssr_blend_weight: f32,
        hybrid_blend_weight: f32,
        vfx_blend_weight: f32,
        scene_offset: u32,
        #[cfg(all(windows, target_pointer_width = "64"))]
        mut xess_exec: Option<(
            &mut super::xess_probe::XessProductionUpscaler,
            [f32; 2],
            f32,
            f32,
            &mut f64,
        )>,
    ) {
        let d = &self.device;
        let prev = self.previous.filter(|p| p.continuous(&current));
        self.stats = crate::view_mode::RasterResolveStats {
            history_used: mode == RasterAa::Taa && prev.is_some(),
            ..Default::default()
        };
        let has_translucent =
            self.contains_translucent || items.iter().any(|item| item.translucent);
        let clip_to_prev_mat = current.reproject(prev.unwrap_or(current));
        let mut push = Push {
            clip_to_previous: clip_to_prev_mat.to_cols_array_2d(),
            viewport: current.viewport,
            output_viewport,
            internal: [
                internal.width as f32,
                internal.height as f32,
                hybrid_blend_weight.clamp(0.0, 1.0),
                vfx_blend_weight.clamp(0.0, 1.0),
            ],
            options: [
                prev.is_some() as u32 as f32,
                sharpen.clamp(0.0, 1.0),
                if ssr_diagnostic {
                    5.0
                } else {
                    match mode {
                        RasterAa::Native => 0.,
                        RasterAa::Fxaa => 1.,
                        RasterAa::Taa => match debug {
                            RasterTemporalDebug::Off => 2.,
                            RasterTemporalDebug::MotionVectors => 3.,
                            RasterTemporalDebug::HistoryRejection => 4.,
                        },
                    }
                },
                ssr_blend_weight.clamp(0.0, 1.0),
            ],
        };
        d.cmd_pipeline_barrier(
            cmd,
            vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT
                | vk::PipelineStageFlags::LATE_FRAGMENT_TESTS
                | vk::PipelineStageFlags::EARLY_FRAGMENT_TESTS
                | vk::PipelineStageFlags::FRAGMENT_SHADER,
            vk::PipelineStageFlags::FRAGMENT_SHADER
                | vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT,
            vk::DependencyFlags::empty(),
            &[vk::MemoryBarrier::default()
                .src_access_mask(
                    vk::AccessFlags::COLOR_ATTACHMENT_WRITE
                        | vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE
                        | vk::AccessFlags::SHADER_READ,
                )
                .dst_access_mask(
                    vk::AccessFlags::SHADER_READ | vk::AccessFlags::COLOR_ATTACHMENT_WRITE,
                )],
            &[],
            &[],
        );
        let rect = vk::Rect2D::default().extent(self.extent);
        let clear = [vk::ClearValue {
            color: vk::ClearColorValue { float32: [0.; 4] },
        }];
        d.cmd_begin_render_pass(
            cmd,
            &vk::RenderPassBeginInfo::default()
                .render_pass(self.motion_pass)
                .framebuffer(self.motion_fb)
                .render_area(vk::Rect2D::default().extent(internal))
                .clear_values(&clear),
            vk::SubpassContents::INLINE,
        );
        let need_model_scan = scene_changed || self.contains_skinned || prev.is_none();
        if mode == RasterAa::Taa && (need_model_scan || has_translucent) {
            let [x, y, width, height] = current.viewport;
            d.cmd_set_viewport(
                cmd,
                0,
                &[vk::Viewport {
                    x,
                    y,
                    width,
                    height,
                    min_depth: 0.,
                    max_depth: 1.,
                }],
            );
            d.cmd_set_scissor(cmd, 0, &[rect]);
            if need_model_scan {
                d.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, self.motion_pipeline);
                d.cmd_bind_descriptor_sets(
                    cmd,
                    vk::PipelineBindPoint::GRAPHICS,
                    self.motion_layout,
                    0,
                    &[self.sets[self.output_side]],
                    &[scene_offset],
                );
                if prev.is_none() {
                    self.models.clear();
                }
                self.next_models.clear();
                self.contains_skinned = false;
                self.contains_translucent = false;
                let mut packed_bound = false;
                for item in items {
                    self.contains_translucent |= item.translucent;
                    self.stats.translucent_items += u32::from(item.translucent);
                    let Some(mesh) = meshes.get(&item.mesh_name) else {
                        continue;
                    };
                    self.contains_skinned |= mesh.skin.is_some();
                    self.next_models.insert(item.entity_id, item.model);
                    let Some(camera) = prev else {
                        continue;
                    };
                    if snap || item.translucent {
                        continue;
                    }
                    let previous_model = self.models.get(&item.entity_id).copied().filter(|old| {
                        if mesh
                            .skin
                            .as_ref()
                            .is_some_and(|skin| skin.backend_history_cut)
                        {
                            return false;
                        }
                        // Treat hard transform jumps as a local history cut.
                        old.w_axis
                            .truncate()
                            .distance_squared(item.model.w_axis.truncate())
                            < 9.0
                    });
                    let model_changed = previous_model != Some(item.model);
                    if !model_changed && mesh.skin.is_none() {
                        continue;
                    }
                    let vb = mesh.vertex_buffer(slot);
                    let (previous_vb, packed) = mesh.previous_motion_buffer(slot, frame);
                    if vb == previous_vb && !model_changed {
                        continue;
                    }
                    self.stats.moving_draws += u32::from(previous_model.is_some());
                    self.stats.skinned_draws +=
                        u32::from(previous_model.is_some() && vb != previous_vb);
                    if packed != packed_bound {
                        let pipeline = if packed {
                            self.packed_motion_pipeline
                        } else {
                            self.motion_pipeline
                        };
                        // Both motion pipelines have identical descriptor and push constant layouts.
                        d.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, pipeline);
                        packed_bound = packed;
                    }
                    let matrices = [
                        (current.matrix * item.model).to_cols_array_2d(),
                        previous_model
                            .map_or(Mat4::ZERO, |model| camera.matrix * model)
                            .to_cols_array_2d(),
                    ];
                    d.cmd_push_constants(
                        cmd,
                        self.motion_layout,
                        vk::ShaderStageFlags::VERTEX,
                        0,
                        bytemuck::bytes_of(&matrices),
                    );
                    d.cmd_bind_vertex_buffers(cmd, 0, &[vb, previous_vb], &[0, 0]);
                    d.cmd_bind_index_buffer(cmd, mesh.ib.buffer, 0, mesh.index_type);
                    let count = mesh
                        .lod_ranges
                        .first()
                        .map_or(mesh.index_count, |lod| lod.index_count);
                    d.cmd_draw_indexed(
                        cmd,
                        count,
                        1,
                        mesh.lod_ranges.first().map_or(0, |lod| lod.first_index),
                        0,
                        0,
                    );
                }
                std::mem::swap(&mut self.models, &mut self.next_models);
            } else {
                self.contains_translucent = has_translucent;
            }

            // Transparent color is blended into the current frame but has no reliable
            // opaque-surface velocity. Mark only visible frustum-culled translucent fragments!
            if self.contains_translucent {
                let planes = super::extract_frustum_planes(current.stable);
                d.cmd_bind_pipeline(
                    cmd,
                    vk::PipelineBindPoint::GRAPHICS,
                    self.reactive_motion_pipeline,
                );
                d.cmd_bind_descriptor_sets(
                    cmd,
                    vk::PipelineBindPoint::GRAPHICS,
                    self.reactive_motion_layout,
                    0,
                    &[self.sets[self.output_side]],
                    &[scene_offset],
                );
                for item in items.iter().filter(|item| item.translucent) {
                    if !super::sphere_in_frustum(&planes, item.world_center, item.world_radius) {
                        continue;
                    }
                    let Some(mesh) = meshes.get(&item.mesh_name) else {
                        continue;
                    };
                    self.stats.translucent_items += u32::from(!need_model_scan);
                    let current_model = current.matrix * item.model;
                    let matrices = [
                        current_model.to_cols_array_2d(),
                        current_model.to_cols_array_2d(),
                    ];
                    d.cmd_push_constants(
                        cmd,
                        self.reactive_motion_layout,
                        vk::ShaderStageFlags::VERTEX,
                        0,
                        bytemuck::bytes_of(&matrices),
                    );
                    let vb = mesh.vertex_buffer(slot);
                    d.cmd_bind_vertex_buffers(cmd, 0, &[vb, vb], &[0, 0]);
                    d.cmd_bind_index_buffer(cmd, mesh.ib.buffer, 0, mesh.index_type);
                    let count = mesh
                        .lod_ranges
                        .first()
                        .map_or(mesh.index_count, |lod| lod.index_count);
                    d.cmd_draw_indexed(
                        cmd,
                        count,
                        1,
                        mesh.lod_ranges.first().map_or(0, |lod| lod.first_index),
                        0,
                        0,
                    );
                    self.stats.reactive_draws += 1;
                }
            }
        }
        d.cmd_end_render_pass(cmd);
        #[cfg(all(windows, target_pointer_width = "64"))]
        let mut xess_ran = false;
        #[cfg(all(windows, target_pointer_width = "64"))]
        if !ssr_diagnostic && mode == RasterAa::Taa && debug == RasterTemporalDebug::Off {
            if let Some((xess_up, jitter_xy, exp_scale, ts_ns, out_ms)) = xess_exec.as_mut() {
                match xess_up.record_execute(
                    cmd,
                    self.images[0].0,
                    self.images[0].2,
                    self.extent,
                    self.images[1].2,
                    self.images[4].2,
                    internal,
                    self.extent,
                    clip_to_prev_mat,
                    *jitter_xy,
                    *exp_scale,
                    prev.is_none(),
                    *ts_ns,
                ) {
                    Ok(ms) => {
                        **out_ms = ms;
                        push.options[2] = 6.0;
                        xess_ran = true;
                    }
                    Err(e) => {
                        eprintln!("[XeSS Warning] Falling back to DragonTemporal: {e:#}");
                    }
                }
            }
        }
        #[cfg(all(windows, target_pointer_width = "64"))]
        let _ = xess_ran;
        d.cmd_pipeline_barrier(
            cmd,
            vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT | vk::PipelineStageFlags::COMPUTE_SHADER,
            vk::PipelineStageFlags::FRAGMENT_SHADER,
            vk::DependencyFlags::empty(),
            &[vk::MemoryBarrier::default()
                .src_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE)
                .dst_access_mask(vk::AccessFlags::SHADER_READ)],
            &[],
            &[],
        );
        d.cmd_begin_render_pass(
            cmd,
            &vk::RenderPassBeginInfo::default()
                .render_pass(self.resolve_pass)
                .framebuffer(self.outputs[2 * image + self.output_side])
                .render_area(rect),
            vk::SubpassContents::INLINE,
        );
        d.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, self.pipeline);
        d.cmd_bind_descriptor_sets(
            cmd,
            vk::PipelineBindPoint::GRAPHICS,
            self.layout,
            0,
            &[self.sets[self.output_side]],
            &[scene_offset],
        );
        d.cmd_push_constants(
            cmd,
            self.layout,
            vk::ShaderStageFlags::FRAGMENT,
            0,
            bytemuck::bytes_of(&push),
        );
        d.cmd_set_viewport(
            cmd,
            0,
            &[vk::Viewport {
                x: 0.,
                y: 0.,
                width: self.extent.width as f32,
                height: self.extent.height as f32,
                min_depth: 0.,
                max_depth: 1.,
            }],
        );
        d.cmd_set_scissor(cmd, 0, &[rect]);
        d.cmd_draw(cmd, 3, 1, 0, 0);
        d.cmd_end_render_pass(cmd);
        d.cmd_pipeline_barrier(
            cmd,
            vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT,
            vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT,
            vk::DependencyFlags::empty(),
            &[vk::MemoryBarrier::default()
                .src_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE)
                .dst_access_mask(
                    vk::AccessFlags::COLOR_ATTACHMENT_WRITE
                        | vk::AccessFlags::COLOR_ATTACHMENT_READ,
                )],
            &[],
            &[],
        );
        self.output_side ^= 1;
        self.sequence = self.sequence.wrapping_add(1);
        self.previous = (mode == RasterAa::Taa).then_some(current);
    }
}

impl Drop for RasterResolve {
    fn drop(&mut self) {
        unsafe {
            let d = &self.device;
            for pipe in [self.hdr_fill,self.hdr_depth_prepass,self.hdr_fill_early_z,self.hdr_wire,self.hdr_alpha,self.hdr_add,self.hdr_sky] {
                d.destroy_pipeline(pipe,None);
            }
            for layout in [self.hdr_scene_layout, self.hdr_depth_layout, self.hdr_sky_layout] {
                if layout != vk::PipelineLayout::null() {
                    d.destroy_pipeline_layout(layout, None);
                }
            }
            d.destroy_pipeline(self.motion_pipeline, None);
            d.destroy_pipeline_layout(self.motion_layout, None);
            d.destroy_pipeline(self.packed_motion_pipeline, None);
            d.destroy_pipeline_layout(self.packed_motion_layout, None);
            d.destroy_pipeline(self.reactive_motion_pipeline, None);
            d.destroy_pipeline_layout(self.reactive_motion_layout, None);
            d.destroy_framebuffer(self.motion_fb, None);
            d.destroy_render_pass(self.motion_pass, None);
            d.destroy_pipeline(self.pipeline, None);
            d.destroy_pipeline_layout(self.layout, None);
            d.destroy_descriptor_pool(self.pool, None);
            d.destroy_descriptor_set_layout(self.set_layout, None);
            for fb in self.outputs.drain(..) {
                d.destroy_framebuffer(fb, None);
            }
            d.destroy_framebuffer(self.scene_fb, None);
            d.destroy_render_pass(self.scene_pass, None);
            d.destroy_render_pass(self.resolve_pass, None);
            for (image, memory, view) in self.images.drain(..) {
                d.destroy_image_view(view, None);
                d.destroy_image(image, None);
                d.free_memory(memory, None);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn production_resolve_compiles_to_spirv() {
        for (entry, stage) in [
            ("vs_resolve", ShaderStage::Vertex),
            ("fs_resolve", ShaderStage::Fragment),
        ] {
            crate::shaders::compile_wgsl_to_spirv(SHADER, entry, stage).unwrap();
        }
        for (entry, stage) in [
            ("vs_motion", ShaderStage::Vertex),
            ("fs_motion", ShaderStage::Fragment),
            ("fs_reactive", ShaderStage::Fragment),
        ] {
            crate::shaders::compile_wgsl_to_spirv(include_str!("raster_motion.wgsl"), entry, stage)
                .unwrap();
        }
    }

    #[test]
    fn cuts_resize_and_scene_changes_reset_history_but_jitter_does_not() {
        let camera = HistoryCamera {
            matrix: Mat4::IDENTITY,
            stable: Mat4::IDENTITY,
            viewport: [0., 0., 640., 360.],
            eye: Vec3::ZERO,
            direction: Vec3::Z,
            fov: 60.,
            world: 1,
            configuration: [0; 4],
            asset_versions: [1; 2],
            lighting: [1.; 4],
        };
        assert_eq!(camera.reproject(HistoryCamera {
            matrix: jitter(camera.matrix, 4, 640., 360.),
            ..camera
        }), Mat4::IDENTITY);
        assert!(camera.continuous(&HistoryCamera {
            matrix: jitter(camera.matrix, 4, 640., 360.),
            ..camera
        }));
        for changed in [
            HistoryCamera { world: 2, ..camera },
            HistoryCamera {
                direction: Vec3::X,
                ..camera
            },
            HistoryCamera {
                eye: Vec3::splat(4.),
                ..camera
            },
            HistoryCamera {
                viewport: [0., 0., 320., 180.],
                ..camera
            },
            HistoryCamera {
                configuration: [1; 4],
                ..camera
            },
            HistoryCamera {
                lighting: [2.; 4],
                ..camera
            },
        ] {
            assert!(!camera.continuous(&changed));
        }
    }
}
