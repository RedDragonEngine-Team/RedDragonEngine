//! Mandato 42/43 WS06 — Intel XeSS-SR Vulkan Integration (`xess_vk.h` ABI 2.0.2, Windows x64).
//!
//! Includes both:
//! 1. `XessProductionUpscaler`: Persistent per-frame realtime Vulkan upscaler integrated directly
//!    into `VulkanRenderer::render_frame` with dynamic `xessGetInputResolution`, 16-phase Halton
//!    subpixel jitter, GPU 3x3 depth-dilated high-res motion vectors (`R16G16_SFLOAT`), camera-cut
//!    history reset, hardware `vk::QueryType::TIMESTAMP` profiling, live viewport/PNG output, and
//!    graceful fallback to `DragonTemporal`.
//! 2. `probe_xess_static`: Retained single-frame diagnostic probe from M42.

use super::*;
use crate::shaders::{compile_wgsl_to_spirv, ShaderStage};
use anyhow::{bail, ensure, Context};
use bytemuck::{Pod, Zeroable};
use glam::Mat4;
use libloading::Library;
use std::ffi::c_void;
use std::path::{Path, PathBuf};

type Handle = *mut c_void;
type GetVersionFn = unsafe extern "C" fn(*mut [u16; 4]) -> i32;
type CreateContextFn =
    unsafe extern "C" fn(vk::Instance, vk::PhysicalDevice, vk::Device, *mut Handle) -> i32;
type GetInputResFn =
    unsafe extern "C" fn(Handle, *const vk::Extent2D, i32, *mut vk::Extent2D) -> i32;
type InitFn = unsafe extern "C" fn(Handle, *const Init) -> i32;
type ExecuteFn = unsafe extern "C" fn(Handle, vk::CommandBuffer, *const Execute) -> i32;
type DestroyFn = unsafe extern "C" fn(Handle) -> i32;

/// XeSS quality settings (`xess_quality_settings_t` in `xess.h`).
#[allow(dead_code)]
pub const XESS_QUALITY_ULTRA_PERFORMANCE: i32 = 100;
#[allow(dead_code)]
pub const XESS_QUALITY_PERFORMANCE: i32 = 101;
#[allow(dead_code)]
pub const XESS_QUALITY_BALANCED: i32 = 102;
#[allow(dead_code)]
pub const XESS_QUALITY_QUALITY: i32 = 103;
#[allow(dead_code)]
pub const XESS_QUALITY_ULTRA_QUALITY: i32 = 104;
#[allow(dead_code)]
pub const XESS_QUALITY_ULTRA_QUALITY_PLUS: i32 = 105;
#[allow(dead_code)]
pub const XESS_QUALITY_AA: i32 = 106;

/// `XESS_INIT_FLAG_HIGH_RES_MV` (`1 << 0`): target-resolution dilated motion vectors in pixels.
const XESS_INIT_FLAG_HIGH_RES_MV: u32 = 1 << 0;

#[repr(C)]
#[derive(Default, Copy, Clone)]
struct ImageInfo {
    view: vk::ImageView,
    image: vk::Image,
    range: vk::ImageSubresourceRange,
    format: vk::Format,
    extent: vk::Extent2D,
}

#[repr(C)]
#[derive(Default)]
struct Init {
    output: vk::Extent2D,
    quality: i32,
    flags: u32,
    node_masks: [u32; 2],
    heaps_offsets_cache: [u64; 5],
}

#[repr(C)]
#[derive(Default)]
struct Execute {
    color: ImageInfo,
    velocity: ImageInfo,
    depth: ImageInfo,
    exposure: ImageInfo,
    responsive: ImageInfo,
    output: ImageInfo,
    jitter: [f32; 2],
    scale: f32,
    reset: u32,
    input: vk::Extent2D,
    offsets: [[u32; 2]; 6],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct VelocityUniformsPod {
    clip_to_previous: [[f32; 4]; 4],
    /// xy = input size, zw = output size
    sizes: [f32; 4],
}

/// GPU 3x3 closest-depth dilated target-resolution pixel velocity generator for XeSS-SR (`XESS_INIT_FLAG_HIGH_RES_MV`).
/// Matches Intel `basic_sample_super_resolution_vk` convention: `velocity = prev_pixel - curr_pixel` in target pixels.
const XESS_HIGHRES_VELOCITY_WGSL: &str = r#"
struct VelUniforms {
    clip_to_previous: mat4x4<f32>,
    sizes: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u: VelUniforms;
@group(0) @binding(1) var depth_tex: texture_depth_2d;
@group(0) @binding(2) var object_motion_tex: texture_2d<f32>;
@group(0) @binding(3) var velocity_out: texture_storage_2d<rg16float, write>;

@compute @workgroup_size(8, 8, 1)
fn xess_velocity_main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let out_w = i32(u.sizes.z);
    let out_h = i32(u.sizes.w);
    if (i32(gid.x) >= out_w || i32(gid.y) >= out_h) {
        return;
    }
    let in_dim = vec2<i32>(i32(u.sizes.x), i32(u.sizes.y));
    let out_px = vec2<f32>(f32(gid.x) + 0.5, f32(gid.y) + 0.5);
    let in_pos = out_px * u.sizes.xy / max(u.sizes.zw, vec2<f32>(1.0));
    let center_in = clamp(vec2<i32>(in_pos), vec2<i32>(0), in_dim - vec2<i32>(1));
    let hi = in_dim - vec2<i32>(1);

    var closest_z = textureLoad(depth_tex, center_in, 0);
    var closest_px = center_in;
    for (var dy = -1; dy <= 1; dy++) {
        for (var dx = -1; dx <= 1; dx++) {
            let sp = clamp(center_in + vec2<i32>(dx, dy), vec2<i32>(0), hi);
            let sz = textureLoad(depth_tex, sp, 0);
            if (sz < closest_z) {
                closest_z = sz;
                closest_px = sp;
            }
        }
    }

    let ndc = 2.0 * (out_px / max(u.sizes.zw, vec2<f32>(1.0))) - vec2<f32>(1.0);
    var prev = u.clip_to_previous * vec4<f32>(ndc, closest_z, 1.0);
    let motion = textureLoad(object_motion_tex, closest_px, 0);
    if (motion.a > 0.5 && motion.a <= 1.5) {
        prev = vec4<f32>(ndc + motion.xy, 1.0 - motion.z, 1.0);
    }
    var vel_px = vec2<f32>(0.0, 0.0);
    if (prev.w > 0.00001) {
        let prev_ndc = prev.xy / prev.w;
        vel_px = (prev_ndc - ndc) * 0.5 * u.sizes.zw;
    }
    textureStore(velocity_out, vec2<i32>(i32(gid.x), i32(gid.y)), vec4<f32>(vel_px, 0.0, 0.0));
}
"#;

/// Halton (2, 3) subpixel jitter offset in `[-0.5, 0.5]` with sequence length scaled for upscaling (32 phases).
pub(crate) fn halton_jitter_offset(step: usize, phase_count: usize) -> [f32; 2] {
    let idx = (step % phase_count.max(8)) + 1;
    let radical = |mut n: usize, base: usize| -> f32 {
        let mut f = 1.0_f32;
        let mut r = 0.0_f32;
        let inv_b = 1.0 / base as f32;
        while n > 0 {
            f *= inv_b;
            r += f * (n % base) as f32;
            n /= base;
        }
        r
    };
    [radical(idx, 2) - 0.5, radical(idx, 3) - 0.5]
}

fn check(call: &str, result: i32) -> Result<()> {
    ensure!(result >= 0, "{call} failed ({result})");
    Ok(())
}

pub(crate) struct XessProductionUpscaler {
    _lib: Library,
    device: ash::Device,
    context: Handle,
    destroy_fn: DestroyFn,
    get_input_fn: GetInputResFn,
    init_fn: InitFn,
    execute_fn: ExecuteFn,
    #[allow(dead_code)]
    pub runtime_path: PathBuf,
    pub version: [u16; 4],
    pub quality: i32,
    initialized_output: vk::Extent2D,
    required_input: vk::Extent2D,
    needs_reset: bool,
    velocity_img: Option<(vk::Image, vk::DeviceMemory, vk::ImageView)>,
    output_img: Option<(vk::Image, vk::DeviceMemory, vk::ImageView)>,
    vel_set_layout: vk::DescriptorSetLayout,
    vel_pipe_layout: vk::PipelineLayout,
    vel_pipe: vk::Pipeline,
    vel_pool: vk::DescriptorPool,
    vel_set: vk::DescriptorSet,
    vel_ubo: Option<GpuBuffer>,
    bound_views: Option<(vk::ImageView, vk::ImageView, vk::ImageView)>,
    query_pool: vk::QueryPool,
    query_ready: bool,
    pub frames_executed: u64,
}

impl XessProductionUpscaler {
    pub unsafe fn new(
        instance: &ash::Instance,
        pd: vk::PhysicalDevice,
        device: &ash::Device,
        runtime: &Path,
        quality: i32,
        pipeline_cache: vk::PipelineCache,
    ) -> Result<Self> {
        ensure!(runtime.is_absolute(), "Expected absolute Intel XeSS DLL path");
        let lib = Library::new(runtime)
            .with_context(|| format!("Failed to load XeSS library {}", runtime.display()))?;
        let get_version = *lib.get::<GetVersionFn>(b"xessGetVersion")?;
        let create_ctx = *lib.get::<CreateContextFn>(b"xessVKCreateContext")?;
        let get_input_fn = *lib.get::<GetInputResFn>(b"xessGetInputResolution")?;
        let init_fn = *lib.get::<InitFn>(b"xessVKInit")?;
        let execute_fn = *lib.get::<ExecuteFn>(b"xessVKExecute")?;
        let destroy_fn = *lib.get::<DestroyFn>(b"xessDestroyContext")?;

        let mut version = [0u16; 4];
        check("xessGetVersion", get_version(&mut version))?;
        ensure!(version[0] == 2, "Unsupported XeSS major ABI {version:?}");

        let mut context: Handle = std::ptr::null_mut();
        check(
            "xessVKCreateContext",
            create_ctx(instance.handle(), pd, device.handle(), &mut context),
        )?;

        let cs = vk::ShaderStageFlags::COMPUTE;
        let bindings = [
            vk::DescriptorSetLayoutBinding::default()
                .binding(0)
                .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                .descriptor_count(1)
                .stage_flags(cs),
            vk::DescriptorSetLayoutBinding::default()
                .binding(1)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(cs),
            vk::DescriptorSetLayoutBinding::default()
                .binding(2)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(cs),
            vk::DescriptorSetLayoutBinding::default()
                .binding(3)
                .descriptor_type(vk::DescriptorType::STORAGE_IMAGE)
                .descriptor_count(1)
                .stage_flags(cs),
        ];
        let vel_set_layout = match device.create_descriptor_set_layout(
            &vk::DescriptorSetLayoutCreateInfo::default().bindings(&bindings),
            None,
        ) {
            Ok(l) => l,
            Err(e) => {
                let _ = destroy_fn(context);
                return Err(e.into());
            }
        };
        let vel_pipe_layout = device.create_pipeline_layout(
            &vk::PipelineLayoutCreateInfo::default().set_layouts(&[vel_set_layout]),
            None,
        )?;
        let spv = compile_wgsl_to_spirv(
            XESS_HIGHRES_VELOCITY_WGSL,
            "xess_velocity_main",
            ShaderStage::Compute,
        )?;
        let module =
            device.create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&spv), None)?;
        let stage = vk::PipelineShaderStageCreateInfo::default()
            .stage(cs)
            .module(module)
            .name(c"xess_velocity_main");
        let pipe_res = device.create_compute_pipelines(
            pipeline_cache,
            &[vk::ComputePipelineCreateInfo::default()
                .stage(stage)
                .layout(vel_pipe_layout)],
            None,
        );
        device.destroy_shader_module(module, None);
        let vel_pipe = pipe_res.map_err(|(_, e)| e)?[0];

        let pool_sizes = [
            vk::DescriptorPoolSize::default()
                .ty(vk::DescriptorType::UNIFORM_BUFFER)
                .descriptor_count(1),
            vk::DescriptorPoolSize::default()
                .ty(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(2),
            vk::DescriptorPoolSize::default()
                .ty(vk::DescriptorType::STORAGE_IMAGE)
                .descriptor_count(1),
        ];
        let vel_pool = device.create_descriptor_pool(
            &vk::DescriptorPoolCreateInfo::default()
                .max_sets(1)
                .pool_sizes(&pool_sizes),
            None,
        )?;
        let vel_set = device.allocate_descriptor_sets(
            &vk::DescriptorSetAllocateInfo::default()
                .descriptor_pool(vel_pool)
                .set_layouts(&[vel_set_layout]),
        )?[0];
        let vel_ubo = create_buffer(
            instance,
            pd,
            device,
            std::mem::size_of::<VelocityUniformsPod>() as u64,
            vk::BufferUsageFlags::UNIFORM_BUFFER | vk::BufferUsageFlags::TRANSFER_DST,
        )?;
        let ubo_info = [vk::DescriptorBufferInfo::default()
            .buffer(vel_ubo.buffer)
            .range(std::mem::size_of::<VelocityUniformsPod>() as u64)];
        device.update_descriptor_sets(
            &[vk::WriteDescriptorSet::default()
                .dst_set(vel_set)
                .dst_binding(0)
                .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                .buffer_info(&ubo_info)],
            &[],
        );
        let query_pool = device.create_query_pool(
            &vk::QueryPoolCreateInfo::default()
                .query_type(vk::QueryType::TIMESTAMP)
                .query_count(2),
            None,
        )?;

        Ok(Self {
            _lib: lib,
            device: device.clone(),
            context,
            destroy_fn,
            get_input_fn,
            init_fn,
            execute_fn,
            runtime_path: runtime.to_path_buf(),
            version,
            quality: quality.clamp(100, 106),
            initialized_output: vk::Extent2D::default(),
            required_input: vk::Extent2D::default(),
            needs_reset: true,
            velocity_img: None,
            output_img: None,
            vel_set_layout,
            vel_pipe_layout,
            vel_pipe,
            vel_pool,
            vel_set,
            vel_ubo: Some(vel_ubo),
            bound_views: None,
            query_pool,
            query_ready: false,
            frames_executed: 0,
        })
    }

    pub fn output_view(&self) -> Option<vk::ImageView> {
        self.output_img.map(|(_, _, v)| v)
    }

    pub fn required_input_extent(&self) -> vk::Extent2D {
        self.required_input
    }

    fn free_images(&mut self) {
        unsafe {
            for slot in [&mut self.velocity_img, &mut self.output_img] {
                if let Some((img, mem, view)) = slot.take() {
                    self.device.destroy_image_view(view, None);
                    self.device.destroy_image(img, None);
                    self.device.free_memory(mem, None);
                }
            }
            self.bound_views = None;
        }
    }

    /// Ensures XeSS is initialized for `output_extent` and `quality`, querying `xessGetInputResolution` dynamically.
    pub unsafe fn ensure_initialized(
        &mut self,
        instance: &ash::Instance,
        pd: vk::PhysicalDevice,
        output_extent: vk::Extent2D,
        quality: i32,
        pipeline_cache: vk::PipelineCache,
    ) -> Result<vk::Extent2D> {
        let q = quality.clamp(100, 106);
        if self.initialized_output == output_extent
            && self.quality == q
            && self.output_img.is_some()
            && self.required_input.width > 0
        {
            return Ok(self.required_input);
        }
        self.device.device_wait_idle()?;
        self.free_images();

        let mut req_input = vk::Extent2D::default();
        check(
            "xessGetInputResolution",
            (self.get_input_fn)(self.context, &output_extent, q, &mut req_input),
        )?;
        ensure!(
            req_input.width >= 64
                && req_input.height >= 64
                && req_input.width <= output_extent.width
                && req_input.height <= output_extent.height,
            "Invalid XeSS input extent {req_input:?} for output {output_extent:?}"
        );
        let mut init_params = Init {
            output: output_extent,
            quality: q,
            flags: XESS_INIT_FLAG_HIGH_RES_MV,
            ..Default::default()
        };
        init_params.heaps_offsets_cache[4] = vk::Handle::as_raw(pipeline_cache);
        check("xessVKInit", (self.init_fn)(self.context, &init_params))?;

        let vel = create_attachment(
            instance,
            pd,
            &self.device,
            output_extent,
            vk::Format::R16G16_SFLOAT,
            vk::ImageUsageFlags::STORAGE | vk::ImageUsageFlags::SAMPLED,
            vk::ImageAspectFlags::COLOR,
        )?;
        let out = create_attachment(
            instance,
            pd,
            &self.device,
            output_extent,
            vk::Format::R16G16B16A16_SFLOAT,
            vk::ImageUsageFlags::STORAGE
                | vk::ImageUsageFlags::SAMPLED
                | vk::ImageUsageFlags::TRANSFER_SRC,
            vk::ImageAspectFlags::COLOR,
        )?;
        self.velocity_img = Some(vel);
        self.output_img = Some(out);
        self.initialized_output = output_extent;
        self.required_input = req_input;
        self.quality = q;
        self.needs_reset = true;
        self.query_ready = false;
        Ok(req_input)
    }

    #[allow(clippy::too_many_arguments)]
    pub unsafe fn record_execute(
        &mut self,
        cmd: vk::CommandBuffer,
        color_image: vk::Image,
        color_view: vk::ImageView,
        color_full_extent: vk::Extent2D,
        depth_view: vk::ImageView,
        motion_view: vk::ImageView,
        input_extent: vk::Extent2D,
        output_extent: vk::Extent2D,
        clip_to_previous: Mat4,
        jitter_xy: [f32; 2],
        exposure_scale: f32,
        camera_cut: bool,
        timestamp_period_ns: f32,
    ) -> Result<f64> {
        ensure!(
            output_extent == self.initialized_output && input_extent == self.required_input,
            "XeSS extent mismatch: expected in={:?} out={:?}, got in={:?} out={:?}",
            self.required_input,
            self.initialized_output,
            input_extent,
            output_extent
        );
        let (vel_img, _, vel_view) = self.velocity_img.context("XeSS velocity missing")?;
        let (out_img, _, out_view) = self.output_img.context("XeSS output missing")?;

        let mut last_ms = 0.0;
        if self.query_ready {
            let mut ts = [0u64; 2];
            if self
                .device
                .get_query_pool_results(
                    self.query_pool,
                    0,
                    &mut ts,
                    vk::QueryResultFlags::TYPE_64,
                )
                .is_ok()
            {
                last_ms =
                    (ts[1].saturating_sub(ts[0]) as f64 * timestamp_period_ns as f64) / 1_000_000.0;
            }
        }

        if self.bound_views != Some((depth_view, motion_view, vel_view)) {
            let d_info = [vk::DescriptorImageInfo::default()
                .image_view(depth_view)
                .image_layout(vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL)];
            let m_info = [vk::DescriptorImageInfo::default()
                .image_view(motion_view)
                .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
            let v_info = [vk::DescriptorImageInfo::default()
                .image_view(vel_view)
                .image_layout(vk::ImageLayout::GENERAL)];
            self.device.update_descriptor_sets(
                &[
                    vk::WriteDescriptorSet::default()
                        .dst_set(self.vel_set)
                        .dst_binding(1)
                        .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                        .image_info(&d_info),
                    vk::WriteDescriptorSet::default()
                        .dst_set(self.vel_set)
                        .dst_binding(2)
                        .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                        .image_info(&m_info),
                    vk::WriteDescriptorSet::default()
                        .dst_set(self.vel_set)
                        .dst_binding(3)
                        .descriptor_type(vk::DescriptorType::STORAGE_IMAGE)
                        .image_info(&v_info),
                ],
                &[],
            );
            self.bound_views = Some((depth_view, motion_view, vel_view));
        }

        let range = vk::ImageSubresourceRange::default()
            .aspect_mask(vk::ImageAspectFlags::COLOR)
            .level_count(1)
            .layer_count(1);
        let barrier = |image, old, new, src_stage, dst_stage, src_acc, dst_acc| {
            self.device.cmd_pipeline_barrier(
                cmd,
                src_stage,
                dst_stage,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                &[vk::ImageMemoryBarrier::default()
                    .image(image)
                    .subresource_range(range)
                    .old_layout(old)
                    .new_layout(new)
                    .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                    .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                    .src_access_mask(src_acc)
                    .dst_access_mask(dst_acc)],
            );
        };

        self.device.cmd_reset_query_pool(cmd, self.query_pool, 0, 2);
        self.device.cmd_write_timestamp(
            cmd,
            vk::PipelineStageFlags::TOP_OF_PIPE,
            self.query_pool,
            0,
        );

        let vel_u = VelocityUniformsPod {
            clip_to_previous: clip_to_previous.to_cols_array_2d(),
            sizes: [
                input_extent.width as f32,
                input_extent.height as f32,
                output_extent.width as f32,
                output_extent.height as f32,
            ],
        };
        let vel_ubo_buf = self.vel_ubo.as_ref().context("XeSS vel_ubo missing")?.buffer;
        let ubo_bar = vk::BufferMemoryBarrier::default()
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .buffer(vel_ubo_buf)
            .size(vk::WHOLE_SIZE);
        self.device.cmd_pipeline_barrier(
            cmd,
            vk::PipelineStageFlags::COMPUTE_SHADER,
            vk::PipelineStageFlags::TRANSFER,
            vk::DependencyFlags::empty(),
            &[],
            &[ubo_bar
                .src_access_mask(vk::AccessFlags::UNIFORM_READ)
                .dst_access_mask(vk::AccessFlags::TRANSFER_WRITE)],
            &[],
        );
        self.device
            .cmd_update_buffer(cmd, vel_ubo_buf, 0, bytemuck::bytes_of(&vel_u));
        self.device.cmd_pipeline_barrier(
            cmd,
            vk::PipelineStageFlags::TRANSFER,
            vk::PipelineStageFlags::COMPUTE_SHADER,
            vk::DependencyFlags::empty(),
            &[],
            &[ubo_bar
                .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                .dst_access_mask(vk::AccessFlags::UNIFORM_READ)],
            &[],
        );

        barrier(
            vel_img,
            vk::ImageLayout::UNDEFINED,
            vk::ImageLayout::GENERAL,
            vk::PipelineStageFlags::TOP_OF_PIPE,
            vk::PipelineStageFlags::COMPUTE_SHADER,
            vk::AccessFlags::empty(),
            vk::AccessFlags::SHADER_WRITE,
        );
        self.device
            .cmd_bind_pipeline(cmd, vk::PipelineBindPoint::COMPUTE, self.vel_pipe);
        self.device.cmd_bind_descriptor_sets(
            cmd,
            vk::PipelineBindPoint::COMPUTE,
            self.vel_pipe_layout,
            0,
            &[self.vel_set],
            &[],
        );
        self.device.cmd_dispatch(
            cmd,
            output_extent.width.div_ceil(8),
            output_extent.height.div_ceil(8),
            1,
        );

        barrier(
            vel_img,
            vk::ImageLayout::GENERAL,
            vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
            vk::PipelineStageFlags::COMPUTE_SHADER,
            vk::PipelineStageFlags::COMPUTE_SHADER,
            vk::AccessFlags::SHADER_WRITE,
            vk::AccessFlags::SHADER_READ,
        );
        barrier(
            out_img,
            vk::ImageLayout::UNDEFINED,
            vk::ImageLayout::GENERAL,
            vk::PipelineStageFlags::FRAGMENT_SHADER | vk::PipelineStageFlags::COMPUTE_SHADER,
            vk::PipelineStageFlags::COMPUTE_SHADER,
            vk::AccessFlags::empty(),
            vk::AccessFlags::SHADER_WRITE,
        );
        barrier(
            color_image,
            vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
            vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
            vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT,
            vk::PipelineStageFlags::COMPUTE_SHADER,
            vk::AccessFlags::COLOR_ATTACHMENT_WRITE,
            vk::AccessFlags::SHADER_READ,
        );

        let reset = if camera_cut || self.needs_reset { 1 } else { 0 };
        let exec = Execute {
            color: ImageInfo {
                view: color_view,
                image: color_image,
                range,
                format: vk::Format::R16G16B16A16_SFLOAT,
                extent: color_full_extent,
            },
            velocity: ImageInfo {
                view: vel_view,
                image: vel_img,
                range,
                format: vk::Format::R16G16_SFLOAT,
                extent: output_extent,
            },
            output: ImageInfo {
                view: out_view,
                image: out_img,
                range,
                format: vk::Format::R16G16B16A16_SFLOAT,
                extent: output_extent,
            },
            // Intel Vulkan XeSS convention (`triangle.cpp`): jitterOffsetY is negated relative to Vulkan NDC Y-down shear!
            jitter: [jitter_xy[0], -jitter_xy[1]],
            scale: exposure_scale.max(0.05),
            reset,
            input: input_extent,
            ..Default::default()
        };
        check("xessVKExecute", (self.execute_fn)(self.context, cmd, &exec))?;

        barrier(
            out_img,
            vk::ImageLayout::GENERAL,
            vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
            vk::PipelineStageFlags::COMPUTE_SHADER,
            vk::PipelineStageFlags::FRAGMENT_SHADER,
            vk::AccessFlags::SHADER_WRITE,
            vk::AccessFlags::SHADER_READ,
        );
        self.device.cmd_write_timestamp(
            cmd,
            vk::PipelineStageFlags::BOTTOM_OF_PIPE,
            self.query_pool,
            1,
        );

        self.needs_reset = false;
        self.query_ready = true;
        self.frames_executed += 1;
        Ok(last_ms)
    }
}

impl Drop for XessProductionUpscaler {
    fn drop(&mut self) {
        unsafe {
            let _ = self.device.device_wait_idle();
            if !self.context.is_null() {
                let _ = (self.destroy_fn)(self.context);
                self.context = std::ptr::null_mut();
            }
            self.free_images();
            self.device.destroy_query_pool(self.query_pool, None);
            if let Some(ubo) = self.vel_ubo.take() {
                destroy_buffer(&self.device, ubo);
            }
            self.device.destroy_descriptor_pool(self.vel_pool, None);
            self.device.destroy_pipeline(self.vel_pipe, None);
            self.device
                .destroy_pipeline_layout(self.vel_pipe_layout, None);
            self.device
                .destroy_descriptor_set_layout(self.vel_set_layout, None);
        }
    }
}

struct Probe<'a> {
    renderer: &'a VulkanRenderer,
    context: Handle,
    destroy: DestroyFn,
    command: vk::CommandBuffer,
    images: Vec<(vk::Image, vk::DeviceMemory, vk::ImageView)>,
    staging: Option<GpuBuffer>,
}

impl Drop for Probe<'_> {
    fn drop(&mut self) {
        unsafe {
            let d = &self.renderer.device;
            let _ = d.device_wait_idle();
            if !self.context.is_null() {
                let code = (self.destroy)(self.context);
                eprintln!("xessDestroyContext = {code}");
            }
            if self.command != vk::CommandBuffer::null() {
                d.free_command_buffers(self.renderer.command_pool, &[self.command]);
            }
            if let Some(b) = self.staging.take() {
                destroy_buffer(d, b);
            }
            for (image, memory, view) in self.images.drain(..) {
                d.destroy_image_view(view, None);
                d.destroy_image(image, None);
                d.free_memory(memory, None);
            }
        }
    }
}

impl VulkanRenderer {
    /// Mandato 43 WS06: Enables persistent per-frame Intel XeSS-SR production upscaling in the viewport & beauty output.
    /// Automatically falls back to `DragonTemporal` if the DLL or GPU features are unavailable.
    pub unsafe fn enable_xess_production(&mut self, runtime: &Path, quality: i32) -> Result<()> {
        ensure!(self.xess_capable, "XeSS device features unavailable");
        self.device.device_wait_idle()?;
        self.xess_upscaler = None;
        let mut upscaler = XessProductionUpscaler::new(
            &self.instance,
            self.physical_device,
            &self.device,
            runtime,
            quality,
            self.pipeline_cache,
        )?;
        let req_in = upscaler.ensure_initialized(
            &self.instance,
            self.physical_device,
            self.extent,
            quality,
            self.pipeline_cache,
        )?;
        eprintln!(
            "[XeSS Production] Enabled v{}.{}.{} quality={} input={}x{} -> output={}x{}",
            upscaler.version[0],
            upscaler.version[1],
            upscaler.version[2],
            quality,
            req_in.width,
            req_in.height,
            self.extent.width,
            self.extent.height
        );
        self.xess_upscaler = Some(upscaler);
        Ok(())
    }

    pub fn disable_xess_production(&mut self) {
        if self.xess_upscaler.is_some() {
            unsafe {
                let _ = self.device.device_wait_idle();
            }
            self.xess_upscaler = None;
            self.last_xess_gpu_ms = 0.0;
        }
    }

    pub fn xess_active_input_extent(&self) -> Option<vk::Extent2D> {
        self.xess_upscaler
            .as_ref()
            .map(|x| x.required_input_extent())
    }

    /// Retained M42 single-frame diagnostic XeSS probe.
    pub unsafe fn probe_xess_static(&mut self, runtime: &Path, path: &Path) -> Result<()> {
        ensure!(self.xess_capable, "XeSS device features unavailable");
        ensure!(runtime.is_absolute(), "Expected absolute Intel SDK path");
        let d = &self.device;
        d.device_wait_idle()?;
        let source = self
            .raster_resolve
            .as_ref()
            .context("Raster HDR unavailable")?;
        let input = self.raster_internal_extent;
        ensure!(
            input == source.extent()
                && self.settings.view_mode == crate::view_mode::ViewportMode::Lit,
            "Requires full size Lit scene"
        );
        let lib = Library::new(runtime)?;
        let version = lib.get::<GetVersionFn>(b"xessGetVersion")?;
        let mut v = [0; 4];
        check("xessGetVersion", version(&mut v))?;
        ensure!(v[..3] == [2, 0, 2], "Unverified XeSS ABI {v:?}");
        let create = lib.get::<CreateContextFn>(b"xessVKCreateContext")?;
        let init = lib.get::<InitFn>(b"xessVKInit")?;
        let execute = lib.get::<ExecuteFn>(b"xessVKExecute")?;
        let mut probe = Probe {
            renderer: self,
            context: std::ptr::null_mut(),
            destroy: *lib.get::<DestroyFn>(b"xessDestroyContext")?,
            command: vk::CommandBuffer::null(),
            images: Vec::new(),
            staging: None,
        };
        check(
            "xessVKCreateContext",
            create(
                self.instance.handle(),
                self.physical_device,
                d.handle(),
                &mut probe.context,
            ),
        )?;
        let output = vk::Extent2D {
            width: input.width * 3 / 2,
            height: input.height * 3 / 2,
        };
        let config = Init {
            output,
            quality: 104,
            flags: 1,
            ..Default::default()
        };
        let get_input = lib.get::<GetInputResFn>(b"xessGetInputResolution")?;
        let mut required = vk::Extent2D::default();
        check(
            "xessGetInputResolution",
            get_input(probe.context, &output, config.quality, &mut required),
        )?;
        if required != input {
            bail!("XeSS expected {required:?} for {output:?}, got {input:?}");
        }
        check("xessVKInit", init(probe.context, &config))?;
        let range = vk::ImageSubresourceRange::default()
            .aspect_mask(vk::ImageAspectFlags::COLOR)
            .level_count(1)
            .layer_count(1);
        let fp16 = vk::Format::R16G16B16A16_SFLOAT;
        let mut allocate = |format, usage| -> Result<ImageInfo> {
            let (image, memory, view) = create_attachment(
                &self.instance,
                self.physical_device,
                d,
                output,
                format,
                usage,
                vk::ImageAspectFlags::COLOR,
            )?;
            probe.images.push((image, memory, view));
            Ok(ImageInfo {
                image,
                view,
                range,
                format,
                extent: output,
            })
        };
        let velocity = allocate(
            vk::Format::R16G16_SFLOAT,
            vk::ImageUsageFlags::TRANSFER_DST | vk::ImageUsageFlags::SAMPLED,
        )?;
        let dst = allocate(
            fp16,
            vk::ImageUsageFlags::STORAGE
                | vk::ImageUsageFlags::TRANSFER_SRC
                | vk::ImageUsageFlags::SAMPLED,
        )?;
        let size = u64::from(output.width) * u64::from(output.height) * 8;
        probe.staging = Some(create_buffer(
            &self.instance,
            self.physical_device,
            d,
            size,
            vk::BufferUsageFlags::TRANSFER_DST,
        )?);
        let buffer = probe.staging.as_ref().unwrap();
        let cmd = d.allocate_command_buffers(
            &vk::CommandBufferAllocateInfo::default()
                .command_pool(self.command_pool)
                .level(vk::CommandBufferLevel::PRIMARY)
                .command_buffer_count(1),
        )?[0];
        probe.command = cmd;
        d.begin_command_buffer(
            cmd,
            &vk::CommandBufferBeginInfo::default()
                .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
        )?;
        let barrier = |image, old, new, src, dest| {
            d.cmd_pipeline_barrier(
                cmd,
                vk::PipelineStageFlags::ALL_COMMANDS,
                vk::PipelineStageFlags::ALL_COMMANDS,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                &[vk::ImageMemoryBarrier::default()
                    .image(image)
                    .subresource_range(range)
                    .old_layout(old)
                    .new_layout(new)
                    .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                    .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                    .src_access_mask(src)
                    .dst_access_mask(dest)],
            );
        };
        use vk::{AccessFlags as A, ImageLayout as L};
        barrier(
            velocity.image,
            L::UNDEFINED,
            L::TRANSFER_DST_OPTIMAL,
            A::empty(),
            A::TRANSFER_WRITE,
        );
        d.cmd_clear_color_image(
            cmd,
            velocity.image,
            L::TRANSFER_DST_OPTIMAL,
            &vk::ClearColorValue { float32: [0.0; 4] },
            &[range],
        );
        barrier(
            velocity.image,
            L::TRANSFER_DST_OPTIMAL,
            L::SHADER_READ_ONLY_OPTIMAL,
            A::TRANSFER_WRITE,
            A::SHADER_READ,
        );
        barrier(
            dst.image,
            L::UNDEFINED,
            L::GENERAL,
            A::empty(),
            A::SHADER_WRITE,
        );
        let color = ImageInfo {
            image: source.hdr_image().context("HDR source unavailable")?,
            view: source.scene_color_view(),
            range,
            format: fp16,
            extent: input,
        };
        barrier(
            color.image,
            L::SHADER_READ_ONLY_OPTIMAL,
            L::SHADER_READ_ONLY_OPTIMAL,
            A::COLOR_ATTACHMENT_WRITE,
            A::SHADER_READ,
        );
        let params = Execute {
            color,
            velocity,
            output: dst,
            scale: 1.0,
            reset: 1,
            input,
            ..Default::default()
        };
        check("xessVKExecute", execute(probe.context, cmd, &params))?;
        barrier(
            dst.image,
            L::GENERAL,
            L::TRANSFER_SRC_OPTIMAL,
            A::SHADER_WRITE,
            A::TRANSFER_READ,
        );
        d.cmd_copy_image_to_buffer(
            cmd,
            dst.image,
            L::TRANSFER_SRC_OPTIMAL,
            buffer.buffer,
            &[vk::BufferImageCopy::default()
                .image_subresource(
                    vk::ImageSubresourceLayers::default()
                        .aspect_mask(vk::ImageAspectFlags::COLOR)
                        .layer_count(1),
                )
                .image_extent(vk::Extent3D {
                    width: output.width,
                    height: output.height,
                    depth: 1,
                })],
        );
        d.cmd_pipeline_barrier(
            cmd,
            vk::PipelineStageFlags::TRANSFER,
            vk::PipelineStageFlags::HOST,
            vk::DependencyFlags::empty(),
            &[vk::MemoryBarrier::default()
                .src_access_mask(A::TRANSFER_WRITE)
                .dst_access_mask(A::HOST_READ)],
            &[],
            &[],
        );
        d.end_command_buffer(cmd)?;
        d.queue_submit(
            self.graphics_queue,
            &[vk::SubmitInfo::default().command_buffers(&[cmd])],
            vk::Fence::null(),
        )?;
        d.queue_wait_idle(self.graphics_queue)?;
        let ptr = d.map_memory(buffer.memory, 0, size, vk::MemoryMapFlags::empty())?;
        let rgb = std::slice::from_raw_parts(ptr.cast::<u16>(), size as usize / 2)
            .chunks_exact(4)
            .flat_map(|p| p[..3].iter().map(|&x| half::f16::from_bits(x).to_f32()))
            .collect::<Vec<_>>();
        d.unmap_memory(buffer.memory);
        ensure!(
            rgb.iter().all(|v| v.is_finite()) && rgb.iter().any(|v| *v > 0.0),
            "Invalid XeSS result"
        );
        image::save_buffer_with_format(
            path,
            bytemuck::cast_slice(&rgb),
            output.width,
            output.height,
            image::ColorType::Rgb32F,
            image::ImageFormat::OpenExr,
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xess_highres_velocity_wgsl_compiles_to_spirv_and_halton_is_centered() {
        let spv = compile_wgsl_to_spirv(
            XESS_HIGHRES_VELOCITY_WGSL,
            "xess_velocity_main",
            ShaderStage::Compute,
        )
        .expect("XESS_HIGHRES_VELOCITY_WGSL must compile to SPIR-V");
        assert!(!spv.is_empty());
        for step in 0..32 {
            let [jx, jy] = halton_jitter_offset(step, 32);
            assert!((-0.5..=0.5).contains(&jx) && (-0.5..=0.5).contains(&jy));
        }
    }
}
