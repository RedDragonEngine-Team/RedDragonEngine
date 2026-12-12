//! Mandato 26-C — Live Vulkan GPU Compute Passes integrated into `VulkanRenderer::render_frame`:
//! 1. Live Hi-Z Depth Pyramid (reads real scene `D32_SFLOAT` depth texture -> writes `R32_SFLOAT` Hi-Z)
//!    + Live GPU Occlusion Culling with atomic `HiZDebugCountersPod` readback (zero `device_wait_idle`).
//! 2. Live Hierarchical SSR (`SSR_HIERARCHICAL_WGSL`) reading real scene color + depth textures.
//! 3. Live Half-Res Bilateral VFX Upsample (`HALF_RES_BILATERAL_UPSAMPLE_WGSL`).
//!
//! All resources use proper Vulkan image layout transitions, memory barriers, and deterministic cleanup
//! so they run cleanly under `VK_LAYER_KHRONOS_validation`.

use crate::niagara::dragonfx_ultra::HALF_RES_BILATERAL_UPSAMPLE_WGSL;
use crate::reflections::{SsrUniformsPod, SSR_HIERARCHICAL_WGSL};
use crate::shaders::{compile_wgsl_to_spirv, ShaderStage};
use crate::vulkan_helpers::{create_buffer, destroy_buffer, find_memory_type, upload_to_buffer};
use crate::vulkan_renderer::hiz_pass::{HiZCameraGuard, HiZDebugCountersPod};
use crate::vulkan_renderer::rtx_hybrid_compose::{
    HybridComposeUniformsPod, HybridContributionConfig, HYBRID_COMPOSE_WGSL,
};
use crate::vulkan_renderer::GpuBuffer;
use anyhow::Result;
use ash::vk;
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};

const MAX_HIZ_OBJECTS: usize = 65_536;

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable, Default)]
pub struct LiveHiZObjectPod {
    pub sphere_world: [f32; 4],        // xyz = center, w = radius
    pub object_id_and_flags: [u32; 4], // x = id, y = is_dynamic (1/0)
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct LiveHiZUniformsPod {
    viewport: [f32; 4],
    view_proj: [[f32; 4]; 4],
    hiz_size_and_bias: [f32; 4], // x = hiz_w, y = hiz_h, z = src_w, w = depth_bias
    counts_and_flags: [u32; 4],  // x = obj_count, y = skip_occlusion, z = src_h, w = 0
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct HalfResUpsampleUniformsPod {
    full_size: [f32; 4],
    depth_sigma: [f32; 4],
}

/// Live Hi-Z conservative max-depth pyramid downsample directly from the real scene `D32_SFLOAT` texture.
const LIVE_HIZ_DOWNSAMPLE_TEX_WGSL: &str = r#"
@group(0) @binding(0) var scene_depth: texture_2d<f32>;
@group(0) @binding(1) var hiz_out: texture_storage_2d<r32float, write>;

@compute @workgroup_size(8, 8, 1)
fn live_hiz_downsample(@builtin(global_invocation_id) gid: vec3<u32>) {
    let dst_dim = textureDimensions(hiz_out);
    if (gid.x >= dst_dim.x || gid.y >= dst_dim.y) {
        return;
    }
    let src_dim = textureDimensions(scene_depth);
    let sx = min(gid.x * 2u, src_dim.x - 1u);
    let sy = min(gid.y * 2u, src_dim.y - 1u);
    let sx1 = min(sx + 1u, src_dim.x - 1u);
    let sy1 = min(sy + 1u, src_dim.y - 1u);

    let d00 = textureLoad(scene_depth, vec2<i32>(i32(sx), i32(sy)), 0).x;
    let d10 = textureLoad(scene_depth, vec2<i32>(i32(sx1), i32(sy)), 0).x;
    let d01 = textureLoad(scene_depth, vec2<i32>(i32(sx), i32(sy1)), 0).x;
    let d11 = textureLoad(scene_depth, vec2<i32>(i32(sx1), i32(sy1)), 0).x;
    let max_d = max(max(d00, d10), max(d01, d11));
    textureStore(hiz_out, vec2<i32>(i32(gid.x), i32(gid.y)), vec4<f32>(max_d, 0.0, 0.0, 1.0));
}
"#;

/// Live Hi-Z conservative occlusion culling against the live GPU `R32_SFLOAT` depth pyramid.
const LIVE_HIZ_CULL_TEX_WGSL: &str = r#"
struct LiveHiZUniforms {
    viewport: vec4<f32>,
    view_proj: mat4x4<f32>,
    hiz_size_and_bias: vec4<f32>,
    counts_and_flags: vec4<u32>,
};

struct LiveHiZObject {
    sphere_world: vec4<f32>,
    object_id_and_flags: vec4<u32>,
};

struct HiZDebugCounters {
    total_tested: atomic<u32>,
    visible_count: atomic<u32>,
    culled_frustum: atomic<u32>,
    culled_occluded: atomic<u32>,
};

@group(0) @binding(0) var<uniform> u: LiveHiZUniforms;
@group(0) @binding(1) var<storage, read> objects: array<LiveHiZObject>;
@group(0) @binding(2) var<storage, read_write> visibility: array<u32>;
@group(0) @binding(3) var<storage, read_write> counters: HiZDebugCounters;
@group(0) @binding(4) var hiz_tex: texture_2d<f32>;

@compute @workgroup_size(64, 1, 1)
fn live_hiz_cull(@builtin(global_invocation_id) gid: vec3<u32>) {
    let idx = gid.x;
    if (idx >= u.counts_and_flags.x) {
        return;
    }
    atomicAdd(&counters.total_tested, 1u);
    let obj = objects[idx];
    // Project all 8 corners of the sphere's enclosing world cube for conservative screen footprint!
    let center = obj.sphere_world.xyz;
    let radius = max(obj.sphere_world.w, 0.1);
    var lo = vec3<f32>(1e20);
    var hi = vec3<f32>(-1e20);
    for (var k = 0u; k < 8u; k = k + 1u) {
        let signs = select(
            vec3<f32>(-1.0),
            vec3<f32>(1.0),
            (vec3<u32>(k) & vec3<u32>(1u, 2u, 4u)) != vec3<u32>(0u),
        );
        let clip = u.view_proj * vec4<f32>(center + signs * radius, 1.0);
        if (clip.w <= 0.001 || clip.z <= 0.0) {
            visibility[idx] = 1u;
            atomicAdd(&counters.visible_count, 1u);
            return;
        }
        let ndc = clip.xyz / clip.w;
        lo = min(lo, ndc);
        hi = max(hi, ndc);
    }
    if (any(lo.xy > vec2<f32>(1.01)) || any(hi.xy < vec2<f32>(-1.01)) || lo.z > 1.0) {
        visibility[idx] = 0u;
        atomicAdd(&counters.culled_frustum, 1u);
        return;
    }
    if (obj.object_id_and_flags.y == 0u && u.counts_and_flags.y == 0u) {
        let limit = vec2<i32>(textureDimensions(hiz_tex)) - vec2<i32>(1);
        let a = u.viewport.xy + (lo.xy * 0.5 + 0.5) * u.viewport.zw;
        let b = u.viewport.xy + (hi.xy * 0.5 + 0.5) * u.viewport.zw;
        let first = clamp(vec2<i32>(floor((a - 1.0) * 0.5)), vec2<i32>(0), limit);
        let last = clamp(vec2<i32>(floor((b + 1.0) * 0.5)), vec2<i32>(0), limit);
        let span = last - first + vec2<i32>(1);
        if (span.x * span.y <= 4096) {
            var hidden = true;
            for (var y = first.y; y <= last.y && hidden; y = y + 1) {
                for (var x = first.x; x <= last.x; x = x + 1) {
                    if (lo.z <= textureLoad(hiz_tex, vec2<i32>(x, y), 0).x + u.hiz_size_and_bias.w) {
                        hidden = false;
                        break;
                    }
                }
            }
            if (hidden) {
                visibility[idx] = 0u;
                atomicAdd(&counters.culled_occluded, 1u);
                return;
            }
        }
    }
    visibility[idx] = 1u;
    atomicAdd(&counters.visible_count, 1u);
}
"#;

struct StorageImage2D {
    image: vk::Image,
    memory: vk::DeviceMemory,
    view: vk::ImageView,
    extent: vk::Extent2D,
    initialized: bool,
}

impl StorageImage2D {
    unsafe fn create(
        instance: &ash::Instance,
        pd: vk::PhysicalDevice,
        device: &ash::Device,
        format: vk::Format,
        width: u32,
        height: u32,
    ) -> Result<Self> {
        let w = width.max(1);
        let h = height.max(1);
        let info = vk::ImageCreateInfo::default()
            .image_type(vk::ImageType::TYPE_2D)
            .format(format)
            .extent(vk::Extent3D {
                width: w,
                height: h,
                depth: 1,
            })
            .mip_levels(1)
            .array_layers(1)
            .samples(vk::SampleCountFlags::TYPE_1)
            .tiling(vk::ImageTiling::OPTIMAL)
            .usage(vk::ImageUsageFlags::STORAGE | vk::ImageUsageFlags::SAMPLED)
            .initial_layout(vk::ImageLayout::UNDEFINED);
        let image = device.create_image(&info, None)?;
        let req = device.get_image_memory_requirements(image);
        let mem_type = find_memory_type(
            instance,
            pd,
            req.memory_type_bits,
            vk::MemoryPropertyFlags::DEVICE_LOCAL,
        )?;
        let memory = device.allocate_memory(
            &vk::MemoryAllocateInfo::default()
                .allocation_size(req.size)
                .memory_type_index(mem_type),
            None,
        )?;
        device.bind_image_memory(image, memory, 0)?;
        let view = device.create_image_view(
            &vk::ImageViewCreateInfo::default()
                .image(image)
                .view_type(vk::ImageViewType::TYPE_2D)
                .format(format)
                .subresource_range(vk::ImageSubresourceRange {
                    aspect_mask: vk::ImageAspectFlags::COLOR,
                    base_mip_level: 0,
                    level_count: 1,
                    base_array_layer: 0,
                    layer_count: 1,
                }),
            None,
        )?;
        Ok(Self {
            image,
            memory,
            view,
            extent: vk::Extent2D {
                width: w,
                height: h,
            },
            initialized: false,
        })
    }

    #[allow(clippy::too_many_arguments)]
    unsafe fn transition_layout(
        &mut self,
        device: &ash::Device,
        cmd: vk::CommandBuffer,
        old_layout: vk::ImageLayout,
        new_layout: vk::ImageLayout,
        src_access: vk::AccessFlags,
        dst_access: vk::AccessFlags,
        src_stage: vk::PipelineStageFlags,
        dst_stage: vk::PipelineStageFlags,
    ) {
        let barrier = vk::ImageMemoryBarrier::default()
            .old_layout(old_layout)
            .new_layout(new_layout)
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .image(self.image)
            .subresource_range(vk::ImageSubresourceRange {
                aspect_mask: vk::ImageAspectFlags::COLOR,
                base_mip_level: 0,
                level_count: 1,
                base_array_layer: 0,
                layer_count: 1,
            })
            .src_access_mask(src_access)
            .dst_access_mask(dst_access);
        device.cmd_pipeline_barrier(
            cmd,
            src_stage,
            dst_stage,
            vk::DependencyFlags::empty(),
            &[],
            &[],
            &[barrier],
        );
        self.initialized = true;
    }

    unsafe fn destroy(self, device: &ash::Device) {
        device.destroy_image_view(self.view, None);
        device.destroy_image(self.image, None);
        device.free_memory(self.memory, None);
    }
}

pub(super) unsafe fn create_compute_pipeline(
    device: &ash::Device,
    wgsl: &str,
    entry: &str,
    set_layout: vk::DescriptorSetLayout,
    cache: vk::PipelineCache,
) -> Result<(vk::PipelineLayout, vk::Pipeline)> {
    let spirv = compile_wgsl_to_spirv(wgsl, entry, ShaderStage::Compute)?;
    let module =
        device.create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&spirv), None)?;
    let layouts = [set_layout];
    let pipeline_layout = match device.create_pipeline_layout(
        &vk::PipelineLayoutCreateInfo::default().set_layouts(&layouts),
        None,
    ) {
        Ok(layout) => layout,
        Err(error) => {
            device.destroy_shader_module(module, None);
            return Err(error.into());
        }
    };
    let entry_c = std::ffi::CString::new(entry).expect("validated WGSL entry point");
    let stage = vk::PipelineShaderStageCreateInfo::default()
        .stage(vk::ShaderStageFlags::COMPUTE)
        .module(module)
        .name(&entry_c);
    let cp_info = vk::ComputePipelineCreateInfo::default()
        .stage(stage)
        .layout(pipeline_layout);
    let pipeline = device.create_compute_pipelines(cache, &[cp_info], None);
    device.destroy_shader_module(module, None);
    match pipeline {
        Ok(pipelines) => Ok((pipeline_layout, pipelines[0])),
        Err((partial, error)) => {
            for pipeline in partial {
                device.destroy_pipeline(pipeline, None);
            }
            device.destroy_pipeline_layout(pipeline_layout, None);
            anyhow::bail!("compute pipeline create failed ({entry}): {error}");
        }
    }
}

/// Live GPU compute passes executed directly inside `VulkanRenderer::render_frame`.
pub struct LiveFrameComputePasses {
    device: ash::Device,
    extent: vk::Extent2D,
    pool: vk::DescriptorPool,

    hiz_pyramid: StorageImage2D,
    hiz_ds_layout: vk::DescriptorSetLayout,
    hiz_ds_pipe_layout: vk::PipelineLayout,
    hiz_ds_pipe: vk::Pipeline,
    hiz_ds_set: vk::DescriptorSet,

    hiz_cull_layout: vk::DescriptorSetLayout,
    hiz_cull_pipe_layout: vk::PipelineLayout,
    hiz_cull_pipe: vk::Pipeline,
    hiz_cull_set: vk::DescriptorSet,
    hiz_ubo: GpuBuffer,
    hiz_objects_ssbo: GpuBuffer,
    hiz_visibility_ssbo: GpuBuffer,
    hiz_counters_ssbo: GpuBuffer,
    pub hiz_guard: HiZCameraGuard,
    pub last_hiz_counters: HiZDebugCountersPod,
    pub last_hiz_visibility: Vec<u32>,
    pub last_dispatched_hiz_count: u32,
    pub last_hiz_valid: bool,
    pub(super) last_hiz_viewport: [f32; 4],
    pub(super) last_hiz_frame: u64,

    ssr_out: StorageImage2D,
    ssr_layout: vk::DescriptorSetLayout,
    ssr_pipe_layout: vk::PipelineLayout,
    ssr_pipe: vk::Pipeline,
    ssr_set: vk::DescriptorSet,
    ssr_ubo: GpuBuffer,

    vfx_upsampled: StorageImage2D,
    vfx_layout: vk::DescriptorSetLayout,
    vfx_pipe_layout: vk::PipelineLayout,
    vfx_pipe: vk::Pipeline,
    vfx_set: vk::DescriptorSet,
    vfx_ubo: GpuBuffer,

    // 4. Live Linear-HDR Hybrid Compose
    hybrid_hdr_out: StorageImage2D,
    hybrid_layout: vk::DescriptorSetLayout,
    hybrid_pipe_layout: vk::PipelineLayout,
    hybrid_pipe: vk::Pipeline,
    hybrid_set: vk::DescriptorSet,
    hybrid_ubo: GpuBuffer,

    bound_color_view: vk::ImageView,
    bound_depth_view: vk::ImageView,
}

impl LiveFrameComputePasses {
    pub unsafe fn new(
        instance: &ash::Instance,
        pd: vk::PhysicalDevice,
        device: &ash::Device,
        extent: vk::Extent2D,
        cache: vk::PipelineCache,
    ) -> Result<Self> {
        let half_w = extent.width.div_ceil(2).max(1);
        let half_h = extent.height.div_ceil(2).max(1);
        let hiz_pyramid =
            StorageImage2D::create(instance, pd, device, vk::Format::R32_SFLOAT, half_w, half_h)?;
        let ssr_out = StorageImage2D::create(
            instance,
            pd,
            device,
            vk::Format::R16G16B16A16_SFLOAT,
            extent.width,
            extent.height,
        )?;
        let vfx_upsampled = StorageImage2D::create(
            instance,
            pd,
            device,
            vk::Format::R16G16B16A16_SFLOAT,
            extent.width,
            extent.height,
        )?;
        let hybrid_hdr_out = StorageImage2D::create(
            instance,
            pd,
            device,
            vk::Format::R16G16B16A16_SFLOAT,
            extent.width,
            extent.height,
        )?;

        let pool_sizes = [
            vk::DescriptorPoolSize {
                ty: vk::DescriptorType::UNIFORM_BUFFER,
                descriptor_count: 10,
            },
            vk::DescriptorPoolSize {
                ty: vk::DescriptorType::STORAGE_BUFFER,
                descriptor_count: 8,
            },
            vk::DescriptorPoolSize {
                ty: vk::DescriptorType::SAMPLED_IMAGE,
                descriptor_count: 24,
            },
            vk::DescriptorPoolSize {
                ty: vk::DescriptorType::STORAGE_IMAGE,
                descriptor_count: 10,
            },
        ];
        let pool = device.create_descriptor_pool(
            &vk::DescriptorPoolCreateInfo::default()
                .max_sets(10)
                .pool_sizes(&pool_sizes),
            None,
        )?;

        let cs = vk::ShaderStageFlags::COMPUTE;
        let hiz_ds_bindings = [
            vk::DescriptorSetLayoutBinding::default()
                .binding(0)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(cs),
            vk::DescriptorSetLayoutBinding::default()
                .binding(1)
                .descriptor_type(vk::DescriptorType::STORAGE_IMAGE)
                .descriptor_count(1)
                .stage_flags(cs),
        ];
        let hiz_ds_layout = device.create_descriptor_set_layout(
            &vk::DescriptorSetLayoutCreateInfo::default().bindings(&hiz_ds_bindings),
            None,
        )?;
        let (hiz_ds_pipe_layout, hiz_ds_pipe) = create_compute_pipeline(
            device,
            LIVE_HIZ_DOWNSAMPLE_TEX_WGSL,
            "live_hiz_downsample",
            hiz_ds_layout,
            cache,
        )?;

        let hiz_cull_bindings = [
            vk::DescriptorSetLayoutBinding::default()
                .binding(0)
                .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                .descriptor_count(1)
                .stage_flags(cs),
            vk::DescriptorSetLayoutBinding::default()
                .binding(1)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .descriptor_count(1)
                .stage_flags(cs),
            vk::DescriptorSetLayoutBinding::default()
                .binding(2)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .descriptor_count(1)
                .stage_flags(cs),
            vk::DescriptorSetLayoutBinding::default()
                .binding(3)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .descriptor_count(1)
                .stage_flags(cs),
            vk::DescriptorSetLayoutBinding::default()
                .binding(4)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(cs),
        ];
        let hiz_cull_layout = device.create_descriptor_set_layout(
            &vk::DescriptorSetLayoutCreateInfo::default().bindings(&hiz_cull_bindings),
            None,
        )?;
        let (hiz_cull_pipe_layout, hiz_cull_pipe) = create_compute_pipeline(
            device,
            LIVE_HIZ_CULL_TEX_WGSL,
            "live_hiz_cull",
            hiz_cull_layout,
            cache,
        )?;

        let ssr_bindings = [
            vk::DescriptorSetLayoutBinding::default()
                .binding(0)
                .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                .descriptor_count(1)
                .stage_flags(cs),
            vk::DescriptorSetLayoutBinding::default()
                .binding(2)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(cs),
            vk::DescriptorSetLayoutBinding::default()
                .binding(3)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(cs),
            vk::DescriptorSetLayoutBinding::default()
                .binding(4)
                .descriptor_type(vk::DescriptorType::STORAGE_IMAGE)
                .descriptor_count(1)
                .stage_flags(cs),
            vk::DescriptorSetLayoutBinding::default().binding(5)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE).descriptor_count(1).stage_flags(cs),
            vk::DescriptorSetLayoutBinding::default().binding(6)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE).descriptor_count(1).stage_flags(cs),
        ];
        let ssr_layout = device.create_descriptor_set_layout(
            &vk::DescriptorSetLayoutCreateInfo::default().bindings(&ssr_bindings),
            None,
        )?;
        let (ssr_pipe_layout, ssr_pipe) = create_compute_pipeline(
            device,
            SSR_HIERARCHICAL_WGSL,
            "ssr_trace_main",
            ssr_layout,
            cache,
        )?;

        let vfx_bindings = [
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
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(cs),
            vk::DescriptorSetLayoutBinding::default()
                .binding(4)
                .descriptor_type(vk::DescriptorType::STORAGE_IMAGE)
                .descriptor_count(1)
                .stage_flags(cs),
        ];
        let vfx_layout = device.create_descriptor_set_layout(
            &vk::DescriptorSetLayoutCreateInfo::default().bindings(&vfx_bindings),
            None,
        )?;
        let (vfx_pipe_layout, vfx_pipe) = create_compute_pipeline(
            device,
            HALF_RES_BILATERAL_UPSAMPLE_WGSL,
            "bilateral_upsample_vfx",
            vfx_layout,
            cache,
        )?;

        let hybrid_bindings = [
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
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(cs),
            vk::DescriptorSetLayoutBinding::default()
                .binding(4)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(cs),
            vk::DescriptorSetLayoutBinding::default()
                .binding(5)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(cs),
            vk::DescriptorSetLayoutBinding::default()
                .binding(6)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(cs),
            vk::DescriptorSetLayoutBinding::default()
                .binding(7)
                .descriptor_type(vk::DescriptorType::STORAGE_IMAGE)
                .descriptor_count(1)
                .stage_flags(cs),
        ];
        let hybrid_layout = device.create_descriptor_set_layout(
            &vk::DescriptorSetLayoutCreateInfo::default().bindings(&hybrid_bindings),
            None,
        )?;
        let (hybrid_pipe_layout, hybrid_pipe) = create_compute_pipeline(
            device,
            HYBRID_COMPOSE_WGSL,
            "hybrid_compose_main",
            hybrid_layout,
            cache,
        )?;

        let set_layouts = [
            hiz_ds_layout,
            hiz_cull_layout,
            ssr_layout,
            vfx_layout,
            hybrid_layout,
        ];
        let sets = device.allocate_descriptor_sets(
            &vk::DescriptorSetAllocateInfo::default()
                .descriptor_pool(pool)
                .set_layouts(&set_layouts),
        )?;

        let hiz_ubo = create_buffer(
            instance,
            pd,
            device,
            std::mem::size_of::<LiveHiZUniformsPod>() as u64,
            vk::BufferUsageFlags::UNIFORM_BUFFER,
        )?;
        let hiz_objects_ssbo = create_buffer(
            instance,
            pd,
            device,
            (MAX_HIZ_OBJECTS * std::mem::size_of::<LiveHiZObjectPod>()) as u64,
            vk::BufferUsageFlags::STORAGE_BUFFER,
        )?;
        let hiz_visibility_ssbo = create_buffer(
            instance,
            pd,
            device,
            (MAX_HIZ_OBJECTS * 4) as u64,
            vk::BufferUsageFlags::STORAGE_BUFFER,
        )?;
        let hiz_counters_ssbo = create_buffer(
            instance,
            pd,
            device,
            std::mem::size_of::<HiZDebugCountersPod>() as u64,
            vk::BufferUsageFlags::STORAGE_BUFFER,
        )?;
        let ssr_ubo = create_buffer(
            instance,
            pd,
            device,
            std::mem::size_of::<SsrUniformsPod>() as u64,
            vk::BufferUsageFlags::UNIFORM_BUFFER | vk::BufferUsageFlags::TRANSFER_DST,
        )?;
        let vfx_ubo = create_buffer(
            instance,
            pd,
            device,
            std::mem::size_of::<HalfResUpsampleUniformsPod>() as u64,
            vk::BufferUsageFlags::UNIFORM_BUFFER,
        )?;
        let hybrid_ubo = create_buffer(
            instance,
            pd,
            device,
            std::mem::size_of::<HybridComposeUniformsPod>() as u64,
            vk::BufferUsageFlags::UNIFORM_BUFFER,
        )?;

        upload_to_buffer(
            device,
            &hiz_counters_ssbo,
            bytemuck::bytes_of(&HiZDebugCountersPod::default()),
        )?;

        Ok(Self {
            device: device.clone(),
            extent,
            pool,
            hiz_pyramid,
            hiz_ds_layout,
            hiz_ds_pipe_layout,
            hiz_ds_pipe,
            hiz_ds_set: sets[0],
            hiz_cull_layout,
            hiz_cull_pipe_layout,
            hiz_cull_pipe,
            hiz_cull_set: sets[1],
            hiz_ubo,
            hiz_objects_ssbo,
            hiz_visibility_ssbo,
            hiz_counters_ssbo,
            hiz_guard: HiZCameraGuard::default(),
            last_hiz_counters: HiZDebugCountersPod::default(),
            last_hiz_visibility: Vec::new(),
            last_dispatched_hiz_count: 0,
            last_hiz_valid: false,
            last_hiz_viewport: [0.0; 4],
            last_hiz_frame: 0,
            ssr_out,
            ssr_layout,
            ssr_pipe_layout,
            ssr_pipe,
            ssr_set: sets[2],
            ssr_ubo,
            vfx_upsampled,
            vfx_layout,
            vfx_pipe_layout,
            vfx_pipe,
            vfx_set: sets[3],
            vfx_ubo,
            hybrid_hdr_out,
            hybrid_layout,
            hybrid_pipe_layout,
            hybrid_pipe,
            hybrid_set: sets[4],
            hybrid_ubo,
            bound_color_view: vk::ImageView::null(),
            bound_depth_view: vk::ImageView::null(),
        })
    }

    pub fn extent(&self) -> vk::Extent2D {
        self.extent
    }

    pub fn ssr_out_view(&self) -> vk::ImageView {
        self.ssr_out.view
    }

    pub fn hybrid_hdr_out_view(&self) -> vk::ImageView {
        self.hybrid_hdr_out.view
    }

    pub fn vfx_upsampled_view(&self) -> vk::ImageView {
        self.vfx_upsampled.view
    }

    /// Mandato 30 §2: Direct GPU-to-GPU Hi-Z visibility SSBO binding for `GpuDrivenVulkanPass`
    /// (`cs_cull_compact` reads `hiz_visibility_ssbo` directly in VRAM with zero CPU readback!).
    pub fn gpu_hiz_visibility_binding(&self) -> Option<(vk::Buffer, u32)> {
        if self.last_hiz_valid && self.last_dispatched_hiz_count > 0 {
            Some((
                self.hiz_visibility_ssbo.buffer,
                self.last_dispatched_hiz_count,
            ))
        } else {
            None
        }
    }

    unsafe fn ensure_descriptors(&mut self, color_view: vk::ImageView, depth_view: vk::ImageView, surfaces:[vk::ImageView;2]) {
        if self.bound_color_view == color_view && self.bound_depth_view == depth_view {
            return;
        }
        self.bound_color_view = color_view;
        self.bound_depth_view = depth_view;

        let depth_ro = [vk::DescriptorImageInfo::default()
            .image_view(depth_view)
            .image_layout(vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL)];
        let color_ro = [vk::DescriptorImageInfo::default()
            .image_view(color_view)
            .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
        let hiz_storage = [vk::DescriptorImageInfo::default()
            .image_view(self.hiz_pyramid.view)
            .image_layout(vk::ImageLayout::GENERAL)];
        let hiz_sampled = [vk::DescriptorImageInfo::default()
            .image_view(self.hiz_pyramid.view)
            .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
        let [normal, environment] = surfaces.map(|view|[vk::DescriptorImageInfo::default()
            .image_view(view).image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)]);
        let ssr_storage = [vk::DescriptorImageInfo::default()
            .image_view(self.ssr_out.view)
            .image_layout(vk::ImageLayout::GENERAL)];
        let vfx_storage = [vk::DescriptorImageInfo::default()
            .image_view(self.vfx_upsampled.view)
            .image_layout(vk::ImageLayout::GENERAL)];
        let hybrid_storage = [vk::DescriptorImageInfo::default()
            .image_view(self.hybrid_hdr_out.view)
            .image_layout(vk::ImageLayout::GENERAL)];

        let hiz_ubo_info = [vk::DescriptorBufferInfo::default()
            .buffer(self.hiz_ubo.buffer)
            .range(vk::WHOLE_SIZE)];
        let hiz_obj_info = [vk::DescriptorBufferInfo::default()
            .buffer(self.hiz_objects_ssbo.buffer)
            .range(vk::WHOLE_SIZE)];
        let hiz_vis_info = [vk::DescriptorBufferInfo::default()
            .buffer(self.hiz_visibility_ssbo.buffer)
            .range(vk::WHOLE_SIZE)];
        let hiz_cnt_info = [vk::DescriptorBufferInfo::default()
            .buffer(self.hiz_counters_ssbo.buffer)
            .range(vk::WHOLE_SIZE)];
        let ssr_ubo_info = [vk::DescriptorBufferInfo::default()
            .buffer(self.ssr_ubo.buffer)
            .range(vk::WHOLE_SIZE)];
        let vfx_ubo_info = [vk::DescriptorBufferInfo::default()
            .buffer(self.vfx_ubo.buffer)
            .range(vk::WHOLE_SIZE)];
        let hybrid_ubo_info = [vk::DescriptorBufferInfo::default()
            .buffer(self.hybrid_ubo.buffer)
            .range(vk::WHOLE_SIZE)];

        let writes = [
            vk::WriteDescriptorSet::default()
                .dst_set(self.hiz_ds_set)
                .dst_binding(0)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .image_info(&depth_ro),
            vk::WriteDescriptorSet::default()
                .dst_set(self.hiz_ds_set)
                .dst_binding(1)
                .descriptor_type(vk::DescriptorType::STORAGE_IMAGE)
                .image_info(&hiz_storage),
            vk::WriteDescriptorSet::default()
                .dst_set(self.hiz_cull_set)
                .dst_binding(0)
                .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                .buffer_info(&hiz_ubo_info),
            vk::WriteDescriptorSet::default()
                .dst_set(self.hiz_cull_set)
                .dst_binding(1)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .buffer_info(&hiz_obj_info),
            vk::WriteDescriptorSet::default()
                .dst_set(self.hiz_cull_set)
                .dst_binding(2)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .buffer_info(&hiz_vis_info),
            vk::WriteDescriptorSet::default()
                .dst_set(self.hiz_cull_set)
                .dst_binding(3)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .buffer_info(&hiz_cnt_info),
            vk::WriteDescriptorSet::default()
                .dst_set(self.hiz_cull_set)
                .dst_binding(4)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .image_info(&hiz_sampled),
            vk::WriteDescriptorSet::default()
                .dst_set(self.ssr_set)
                .dst_binding(0)
                .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                .buffer_info(&ssr_ubo_info),
            vk::WriteDescriptorSet::default()
                .dst_set(self.ssr_set)
                .dst_binding(2)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .image_info(&color_ro),
            vk::WriteDescriptorSet::default()
                .dst_set(self.ssr_set)
                .dst_binding(3)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .image_info(&depth_ro),
            vk::WriteDescriptorSet::default()
                .dst_set(self.ssr_set)
                .dst_binding(4)
                .descriptor_type(vk::DescriptorType::STORAGE_IMAGE)
                .image_info(&ssr_storage),
            vk::WriteDescriptorSet::default().dst_set(self.ssr_set).dst_binding(5)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE).image_info(&normal),
            vk::WriteDescriptorSet::default().dst_set(self.ssr_set).dst_binding(6)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE).image_info(&environment),
            vk::WriteDescriptorSet::default()
                .dst_set(self.vfx_set)
                .dst_binding(0)
                .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                .buffer_info(&vfx_ubo_info),
            vk::WriteDescriptorSet::default()
                .dst_set(self.vfx_set)
                .dst_binding(1)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .image_info(&color_ro),
            vk::WriteDescriptorSet::default()
                .dst_set(self.vfx_set)
                .dst_binding(2)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .image_info(&hiz_sampled),
            vk::WriteDescriptorSet::default()
                .dst_set(self.vfx_set)
                .dst_binding(3)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .image_info(&depth_ro),
            vk::WriteDescriptorSet::default()
                .dst_set(self.vfx_set)
                .dst_binding(4)
                .descriptor_type(vk::DescriptorType::STORAGE_IMAGE)
                .image_info(&vfx_storage),
            vk::WriteDescriptorSet::default()
                .dst_set(self.hybrid_set)
                .dst_binding(0)
                .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                .buffer_info(&hybrid_ubo_info),
            vk::WriteDescriptorSet::default()
                .dst_set(self.hybrid_set)
                .dst_binding(1)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .image_info(&color_ro),
            vk::WriteDescriptorSet::default()
                .dst_set(self.hybrid_set)
                .dst_binding(2)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .image_info(&color_ro),
            vk::WriteDescriptorSet::default()
                .dst_set(self.hybrid_set)
                .dst_binding(3)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .image_info(&color_ro),
            vk::WriteDescriptorSet::default()
                .dst_set(self.hybrid_set)
                .dst_binding(4)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .image_info(&color_ro),
            vk::WriteDescriptorSet::default()
                .dst_set(self.hybrid_set)
                .dst_binding(5)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .image_info(&color_ro),
            vk::WriteDescriptorSet::default()
                .dst_set(self.hybrid_set)
                .dst_binding(6)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .image_info(&color_ro),
            vk::WriteDescriptorSet::default()
                .dst_set(self.hybrid_set)
                .dst_binding(7)
                .descriptor_type(vk::DescriptorType::STORAGE_IMAGE)
                .image_info(&hybrid_storage),
        ];
        self.device.update_descriptor_sets(&writes, &[]);
    }

    pub unsafe fn poll_last_hiz_counters(&mut self) {
        if let Ok(ptr) = self.device.map_memory(
            self.hiz_counters_ssbo.memory,
            0,
            std::mem::size_of::<HiZDebugCountersPod>() as u64,
            vk::MemoryMapFlags::empty(),
        ) {
            self.last_hiz_counters = *(ptr as *const HiZDebugCountersPod);
            self.device.unmap_memory(self.hiz_counters_ssbo.memory);
        }
        let total = self
            .last_hiz_counters
            .visible
            .saturating_add(self.last_hiz_counters.frustum_culled)
            .saturating_add(self.last_hiz_counters.hiz_occluded);
        let n = (total as usize).min(MAX_HIZ_OBJECTS);
        if n > 0 {
            if let Ok(ptr) = self.device.map_memory(
                self.hiz_visibility_ssbo.memory,
                0,
                (n * 4) as u64,
                vk::MemoryMapFlags::empty(),
            ) {
                let slice = std::slice::from_raw_parts(ptr as *const u32, n);
                self.last_hiz_visibility.clear();
                self.last_hiz_visibility.extend_from_slice(slice);
                self.device.unmap_memory(self.hiz_visibility_ssbo.memory);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub unsafe fn record_live_passes(
        &mut self,
        cmd: vk::CommandBuffer,
        color_view: vk::ImageView,
        depth_view: vk::ImageView,
        surfaces:[vk::ImageView;2],
        view_proj: Mat4,
        view: Mat4,
        proj: Mat4,
        viewport: [f32; 4],
        cam_pos: Vec3,
        cam_fwd: Vec3,
        objects: &[LiveHiZObjectPod],
        run_ssr: bool,
        ssr_beauty_mode: bool,
        run_half_res_vfx: bool,
        run_hybrid_compose: bool,
        frame_index: u32,
    ) -> Result<(bool, bool, bool, bool)> {
        self.ensure_descriptors(color_view, depth_view,surfaces);

        let old_hiz = if self.hiz_pyramid.initialized {
            vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL
        } else {
            vk::ImageLayout::UNDEFINED
        };
        self.hiz_pyramid.transition_layout(
            &self.device,
            cmd,
            old_hiz,
            vk::ImageLayout::GENERAL,
            vk::AccessFlags::SHADER_READ,
            vk::AccessFlags::SHADER_WRITE,
            vk::PipelineStageFlags::COMPUTE_SHADER,
            vk::PipelineStageFlags::COMPUTE_SHADER,
        );
        self.device
            .cmd_bind_pipeline(cmd, vk::PipelineBindPoint::COMPUTE, self.hiz_ds_pipe);
        self.device.cmd_bind_descriptor_sets(
            cmd,
            vk::PipelineBindPoint::COMPUTE,
            self.hiz_ds_pipe_layout,
            0,
            &[self.hiz_ds_set],
            &[],
        );
        self.device.cmd_dispatch(
            cmd,
            self.hiz_pyramid.extent.width.div_ceil(8),
            self.hiz_pyramid.extent.height.div_ceil(8),
            1,
        );
        self.hiz_pyramid.transition_layout(
            &self.device,
            cmd,
            vk::ImageLayout::GENERAL,
            vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
            vk::AccessFlags::SHADER_WRITE,
            vk::AccessFlags::SHADER_READ,
            vk::PipelineStageFlags::COMPUTE_SHADER,
            vk::PipelineStageFlags::COMPUTE_SHADER,
        );

        let count = objects.len().min(MAX_HIZ_OBJECTS);
        let hiz_valid = self
            .hiz_guard
            .evaluate_and_update(cam_pos, cam_fwd, view_proj, false);
        self.last_hiz_viewport = viewport;
        let ubo = LiveHiZUniformsPod {
            viewport,
            view_proj: view_proj.to_cols_array_2d(),
            hiz_size_and_bias: [
                self.hiz_pyramid.extent.width as f32,
                self.hiz_pyramid.extent.height as f32,
                self.extent.width as f32,
                0.002,
            ],
            counts_and_flags: [
                count as u32,
                if hiz_valid { 0 } else { 1 },
                self.extent.height,
                0,
            ],
        };
        upload_to_buffer(&self.device, &self.hiz_ubo, bytemuck::bytes_of(&ubo))?;
        upload_to_buffer(
            &self.device,
            &self.hiz_counters_ssbo,
            bytemuck::bytes_of(&HiZDebugCountersPod::default()),
        )?;
        if count > 0 {
            upload_to_buffer(
                &self.device,
                &self.hiz_objects_ssbo,
                bytemuck::cast_slice(&objects[..count]),
            )?;
            self.device
                .cmd_bind_pipeline(cmd, vk::PipelineBindPoint::COMPUTE, self.hiz_cull_pipe);
            self.device.cmd_bind_descriptor_sets(
                cmd,
                vk::PipelineBindPoint::COMPUTE,
                self.hiz_cull_pipe_layout,
                0,
                &[self.hiz_cull_set],
                &[],
            );
            self.device
                .cmd_dispatch(cmd, (count as u32).div_ceil(64), 1, 1);
            let mem_b = [vk::MemoryBarrier::default()
                .src_access_mask(vk::AccessFlags::SHADER_WRITE)
                .dst_access_mask(vk::AccessFlags::SHADER_READ)];
            self.device.cmd_pipeline_barrier(
                cmd,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::DependencyFlags::empty(),
                &mem_b,
                &[],
                &[],
            );
        }
        self.last_dispatched_hiz_count = count as u32;
        self.last_hiz_valid = hiz_valid && count > 0;

        if run_ssr {
            let ssr_u = SsrUniformsPod {
                view: view.to_cols_array_2d(),
                proj: proj.to_cols_array_2d(),
                inv_proj: proj.inverse().to_cols_array_2d(),
                screen_size: [
                    self.extent.width as f32,
                    self.extent.height as f32,
                    1.0 / self.extent.width.max(1) as f32,
                    1.0 / self.extent.height.max(1) as f32,
                ],
                ray_params: [64.0, 0.20, 0.55, 0.08],
                quality_params: [2.0, 24.0, if ssr_beauty_mode { -1.0 } else { 0.90 }, frame_index as f32],
                viewport,
            };
            // The constants are shared by the frame slots. Update on the GPU
            // after previous dispatches read them, rather than mapping a UBO
            // that can still be in use by another submitted frame.
            let ubo_barrier = vk::BufferMemoryBarrier::default()
                .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .buffer(self.ssr_ubo.buffer)
                .size(vk::WHOLE_SIZE);
            self.device.cmd_pipeline_barrier(
                cmd,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::PipelineStageFlags::TRANSFER,
                vk::DependencyFlags::empty(),
                &[],
                &[ubo_barrier
                    .src_access_mask(vk::AccessFlags::UNIFORM_READ)
                    .dst_access_mask(vk::AccessFlags::TRANSFER_WRITE)],
                &[],
            );
            self.device
                .cmd_update_buffer(cmd, self.ssr_ubo.buffer, 0, bytemuck::bytes_of(&ssr_u));
            self.device.cmd_pipeline_barrier(
                cmd,
                vk::PipelineStageFlags::TRANSFER,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::DependencyFlags::empty(),
                &[],
                &[ubo_barrier
                    .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                    .dst_access_mask(vk::AccessFlags::UNIFORM_READ)],
                &[],
            );
            let old_ssr = if self.ssr_out.initialized {
                vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL
            } else {
                vk::ImageLayout::UNDEFINED
            };
            self.ssr_out.transition_layout(
                &self.device,
                cmd,
                old_ssr,
                vk::ImageLayout::GENERAL,
                vk::AccessFlags::SHADER_READ,
                vk::AccessFlags::SHADER_WRITE,
                vk::PipelineStageFlags::FRAGMENT_SHADER,
                vk::PipelineStageFlags::COMPUTE_SHADER,
            );
            self.device
                .cmd_bind_pipeline(cmd, vk::PipelineBindPoint::COMPUTE, self.ssr_pipe);
            self.device.cmd_bind_descriptor_sets(
                cmd,
                vk::PipelineBindPoint::COMPUTE,
                self.ssr_pipe_layout,
                0,
                &[self.ssr_set],
                &[],
            );
            let ssr_w = ((viewport[0] + viewport[2]).ceil().max(1.0) as u32).min(self.extent.width);
            let ssr_h = ((viewport[1] + viewport[3]).ceil().max(1.0) as u32).min(self.extent.height);
            self.device.cmd_dispatch(
                cmd,
                ssr_w.div_ceil(8),
                ssr_h.div_ceil(8),
                1,
            );
            // Transition ssr_out for live fragment sampling in raster_resolve.wgsl (Mandato 27 Phase A2)
            self.ssr_out.transition_layout(
                &self.device,
                cmd,
                vk::ImageLayout::GENERAL,
                vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
                vk::AccessFlags::SHADER_WRITE,
                vk::AccessFlags::SHADER_READ,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::PipelineStageFlags::FRAGMENT_SHADER,
            );
        }

        if run_half_res_vfx {
            let vfx_u = HalfResUpsampleUniformsPod {
                full_size: [
                    self.extent.width as f32,
                    self.extent.height as f32,
                    1.0 / self.extent.width.max(1) as f32,
                    1.0 / self.extent.height.max(1) as f32,
                ],
                depth_sigma: [0.015, 0.0, 0.0, 0.0],
            };
            upload_to_buffer(&self.device, &self.vfx_ubo, bytemuck::bytes_of(&vfx_u))?;
            let old_vfx = if self.vfx_upsampled.initialized {
                vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL
            } else {
                vk::ImageLayout::UNDEFINED
            };
            self.vfx_upsampled.transition_layout(
                &self.device,
                cmd,
                old_vfx,
                vk::ImageLayout::GENERAL,
                vk::AccessFlags::SHADER_READ,
                vk::AccessFlags::SHADER_WRITE,
                vk::PipelineStageFlags::FRAGMENT_SHADER,
                vk::PipelineStageFlags::COMPUTE_SHADER,
            );
            self.device
                .cmd_bind_pipeline(cmd, vk::PipelineBindPoint::COMPUTE, self.vfx_pipe);
            self.device.cmd_bind_descriptor_sets(
                cmd,
                vk::PipelineBindPoint::COMPUTE,
                self.vfx_pipe_layout,
                0,
                &[self.vfx_set],
                &[],
            );
            let ssr_w = ((viewport[0] + viewport[2]).ceil().max(1.0) as u32).min(self.extent.width);
            let ssr_h = ((viewport[1] + viewport[3]).ceil().max(1.0) as u32).min(self.extent.height);
            self.device.cmd_dispatch(
                cmd,
                ssr_w.div_ceil(8),
                ssr_h.div_ceil(8),
                1,
            );
            self.vfx_upsampled.transition_layout(
                &self.device,
                cmd,
                vk::ImageLayout::GENERAL,
                vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
                vk::AccessFlags::SHADER_WRITE,
                vk::AccessFlags::SHADER_READ,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::PipelineStageFlags::FRAGMENT_SHADER,
            );
        }

        if run_hybrid_compose {
            let hcfg = HybridContributionConfig::default();
            let hu = hcfg.to_uniforms(self.extent.width, self.extent.height, frame_index);
            upload_to_buffer(&self.device, &self.hybrid_ubo, bytemuck::bytes_of(&hu))?;
            let old_hyb = if self.hybrid_hdr_out.initialized {
                vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL
            } else {
                vk::ImageLayout::UNDEFINED
            };
            self.hybrid_hdr_out.transition_layout(
                &self.device,
                cmd,
                old_hyb,
                vk::ImageLayout::GENERAL,
                vk::AccessFlags::SHADER_READ,
                vk::AccessFlags::SHADER_WRITE,
                vk::PipelineStageFlags::FRAGMENT_SHADER,
                vk::PipelineStageFlags::COMPUTE_SHADER,
            );
            self.device
                .cmd_bind_pipeline(cmd, vk::PipelineBindPoint::COMPUTE, self.hybrid_pipe);
            self.device.cmd_bind_descriptor_sets(
                cmd,
                vk::PipelineBindPoint::COMPUTE,
                self.hybrid_pipe_layout,
                0,
                &[self.hybrid_set],
                &[],
            );
            let ssr_w = ((viewport[0] + viewport[2]).ceil().max(1.0) as u32).min(self.extent.width);
            let ssr_h = ((viewport[1] + viewport[3]).ceil().max(1.0) as u32).min(self.extent.height);
            self.device.cmd_dispatch(
                cmd,
                ssr_w.div_ceil(8),
                ssr_h.div_ceil(8),
                1,
            );
            self.hybrid_hdr_out.transition_layout(
                &self.device,
                cmd,
                vk::ImageLayout::GENERAL,
                vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
                vk::AccessFlags::SHADER_WRITE,
                vk::AccessFlags::SHADER_READ,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::PipelineStageFlags::FRAGMENT_SHADER,
            );
        }

        Ok((true, run_ssr, run_half_res_vfx, run_hybrid_compose))
    }

    pub unsafe fn destroy(self) {
        self.device.destroy_pipeline(self.hybrid_pipe, None);
        self.device
            .destroy_pipeline_layout(self.hybrid_pipe_layout, None);
        self.device
            .destroy_descriptor_set_layout(self.hybrid_layout, None);
        destroy_buffer(&self.device, self.hybrid_ubo);
        self.hybrid_hdr_out.destroy(&self.device);
        self.device.destroy_pipeline(self.hiz_ds_pipe, None);
        self.device
            .destroy_pipeline_layout(self.hiz_ds_pipe_layout, None);
        self.device
            .destroy_descriptor_set_layout(self.hiz_ds_layout, None);
        self.device.destroy_pipeline(self.hiz_cull_pipe, None);
        self.device
            .destroy_pipeline_layout(self.hiz_cull_pipe_layout, None);
        self.device
            .destroy_descriptor_set_layout(self.hiz_cull_layout, None);
        self.device.destroy_pipeline(self.ssr_pipe, None);
        self.device
            .destroy_pipeline_layout(self.ssr_pipe_layout, None);
        self.device
            .destroy_descriptor_set_layout(self.ssr_layout, None);
        self.device.destroy_pipeline(self.vfx_pipe, None);
        self.device
            .destroy_pipeline_layout(self.vfx_pipe_layout, None);
        self.device
            .destroy_descriptor_set_layout(self.vfx_layout, None);
        self.device.destroy_descriptor_pool(self.pool, None);
        destroy_buffer(&self.device, self.hiz_ubo);
        destroy_buffer(&self.device, self.hiz_objects_ssbo);
        destroy_buffer(&self.device, self.hiz_visibility_ssbo);
        destroy_buffer(&self.device, self.hiz_counters_ssbo);
        destroy_buffer(&self.device, self.ssr_ubo);
        destroy_buffer(&self.device, self.vfx_ubo);
        self.hiz_pyramid.destroy(&self.device);
        self.ssr_out.destroy(&self.device);
        self.vfx_upsampled.destroy(&self.device);
    }
}
