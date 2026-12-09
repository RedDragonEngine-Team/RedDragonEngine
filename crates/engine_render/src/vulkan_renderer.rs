//! Pure Vulkan 1.3 Renderer for Windows (ash + ash-window + naga SPIR-V).
//! Renders the 3D Unreal-style Viewport (Lit, Unlit, Wireframe, LightingOnly, Normals, Depth,
//! Dynamic GI, PS1-to-PS5 styles, Niagara Particles) AND the native egui Editor UI in a single
//! clean Vulkan render pass.

use crate::gi::DynamicGiSystem;
use crate::view_mode::RenderSettings;
use anyhow::{Context, Result};
use ash::vk;
use bytemuck::{Pod, Zeroable};
use engine_core::mesh::MeshData;
use glam::Mat4;
use crate::vulkan_helpers::*;
use raw_window_handle::{HasDisplayHandle, HasWindowHandle};
use std::collections::HashMap;
use std::ffi::CStr;

pub(crate) const SHADOW_MAP_SIZE: u32 = 2048;
#[path = "vulkan/growable_buffer.rs"]
mod growable_buffer;
#[path = "vulkan/resource_manager.rs"]
mod resource_manager;
#[path = "vulkan/textures.rs"]
mod textures;
#[path = "vulkan/screenshot.rs"]
mod screenshot;
#[path = "vulkan/render_frame.rs"]
mod render_frame;
use growable_buffer::GrowableGpuBuffer;
pub use resource_manager::GpuMemoryStats;
pub use textures::{material_pbr_batch, MaterialPbrBatchItem};
use resource_manager::{AllocatedBuffer, VulkanMemoryManager};

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct SceneUniforms {
    view_proj: [[f32; 4]; 4],
    light_view_proj: [[f32; 4]; 4],
    sun_dir_int: [f32; 4],
    sky_gi: [f32; 4],
    ground_ps1: [f32; 4],
    cam_pos_exp: [f32; 4],
    mode_snap: [f32; 4],
    point_pos_rad: [[f32; 4]; 8],
    point_col_int: [[f32; 4]; 8],
    point_dir_type: [[f32; 4]; 8],
    point_spot_rect: [[f32; 4]; 8],
    post_fx: [f32; 4],
    gi_px: [f32; 4],
    gi_nx: [f32; 4],
    gi_pz: [f32; 4],
    gi_nz: [f32; 4],
    local_shadow_vp: [[[f32; 4]; 4]; 3],
    local_shadow_idx: [f32; 4],
    sun_color_sh: [f32; 4],
    character_contact_ao: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct ObjectPush {
    model: [[f32; 4]; 4],
    base_color: [f32; 4],
    pbr_params: [f32; 4],
    emissive_flags: [f32; 4],
}

pub(crate) struct DrawItem {
    entity_id: engine_core::world::EntityId,
    mesh_name: String,
    mat_name: String,
    model: Mat4,
    color: [f32; 4],
    pbr_params: [f32; 4],
    emissive_flags: [f32; 4],
    world_center: glam::Vec3,
    world_radius: f32,
    translucent: bool,
}

/// Extracts 6 Gribb-Hartmann frustum planes from a Vulkan `view_proj` matrix for fast sphere culling.
pub(crate) fn extract_frustum_planes(vp: Mat4) -> [glam::Vec4; 6] {
    let r0 = vp.row(0);
    let r1 = vp.row(1);
    let r2 = vp.row(2);
    let r3 = vp.row(3);
    let raw = [r3 + r0, r3 - r0, r3 + r1, r3 - r1, r2, r3 - r2];
    let mut planes = [glam::Vec4::ZERO; 6];
    for i in 0..6 {
        let len = raw[i].truncate().length().max(1e-6);
        planes[i] = raw[i] / len;
    }
    planes
}

pub(crate) fn sphere_in_frustum(planes: &[glam::Vec4; 6], center: glam::Vec3, radius: f32) -> bool {
    for p in planes {
        if p.truncate().dot(center) + p.w < -radius {
            return false;
        }
    }
    true
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct UiVertex {
    pos: [f32; 2],
    uv: [f32; 2],
    color: [f32; 4],
}

pub(crate) struct GpuBuffer {
    pub(crate) buffer: vk::Buffer,
    pub(crate) memory: vk::DeviceMemory,
    pub(crate) size: vk::DeviceSize,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct GpuLodRange {
    pub(crate) first_index: u32,
    pub(crate) index_count: u32,
    pub(crate) threshold: f32,
}

struct GpuMesh {
    vb: AllocatedBuffer,
    ib: AllocatedBuffer,
    index_type: vk::IndexType,
    index_count: u32,
    lod_ranges: Vec<GpuLodRange>,
}

impl GpuMesh {
    /// Selects a LOD range using screen-size-adjusted distance with ±15% hysteresis to prevent threshold oscillation.
    pub(crate) fn select_lod_with_hysteresis(&self, effective_dist: f32, prev_lod: usize) -> (usize, GpuLodRange) {
        if self.lod_ranges.len() <= 1 {
            return (
                0,
                GpuLodRange {
                    first_index: 0,
                    index_count: self.index_count,
                    threshold: 0.0,
                },
            );
        }
        let max_lod = self.lod_ranges.len() - 1;
        let mut cur = prev_lod.min(max_lod);
        // Step down to coarser LOD only when exceeding threshold * 1.15
        while cur < max_lod && effective_dist > self.lod_ranges[cur + 1].threshold * 1.15 {
            cur += 1;
        }
        // Step up to finer LOD only when closer than threshold * 0.85
        while cur > 0 && effective_dist < self.lod_ranges[cur].threshold * 0.85 {
            cur -= 1;
        }
        (cur, self.lod_ranges[cur])
    }
}

struct UiTexture {
    image: vk::Image,
    pub(crate) memory: vk::DeviceMemory,
    view: vk::ImageView,
    descriptor_set: vk::DescriptorSet,
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

pub struct VulkanRenderer {
    _entry: ash::Entry,
    instance: ash::Instance,
    surface_loader: ash::khr::surface::Instance,
    surface: vk::SurfaceKHR,
    physical_device: vk::PhysicalDevice,
    pub gpu_name: String,
    device: ash::Device,
    graphics_queue: vk::Queue,
    _queue_family_index: u32,

    swapchain_loader: ash::khr::swapchain::Device,
    swapchain: vk::SwapchainKHR,
    swapchain_format: vk::Format,
    pub extent: vk::Extent2D,
    swapchain_images: Vec<vk::Image>,
    swapchain_views: Vec<vk::ImageView>,
    last_presented_image: usize,
    depth_image: vk::Image,
    depth_memory: vk::DeviceMemory,
    depth_view: vk::ImageView,
    render_pass: vk::RenderPass,
    framebuffers: Vec<vk::Framebuffer>,

    command_pool: vk::CommandPool,
    command_buffer: vk::CommandBuffer,
    image_available: vk::Semaphore,
    render_finished: vk::Semaphore,
    in_flight: vk::Fence,

    // Directional Shadow Map (2048x2048 D32_SFLOAT + PCF comparison sampler)
    shadow_image: vk::Image,
    shadow_memory: vk::DeviceMemory,
    shadow_view: vk::ImageView,
    shadow_sampler: vk::Sampler,
    shadow_render_pass: vk::RenderPass,
    shadow_framebuffer: vk::Framebuffer,
    shadow_pipeline_layout: vk::PipelineLayout,
    shadow_pipeline: vk::Pipeline,
    pub shadow_cache: crate::shadow_cache::ShadowAtlasCache,

    // 3D Scene pipeline (Fill + Wireframe)
    scene_desc_layout: vk::DescriptorSetLayout,
    scene_desc_pool: vk::DescriptorPool,
    scene_desc_set: vk::DescriptorSet,
    scene_ubo: GpuBuffer,
    scene_pipeline_layout: vk::PipelineLayout,
    pipeline_fill: vk::Pipeline,
    pipeline_wireframe: vk::Pipeline,
    pipeline_vfx_alpha: vk::Pipeline,
    pipeline_vfx_additive: vk::Pipeline,
    sky_pipeline_layout: vk::PipelineLayout,
    sky_pipeline: vk::Pipeline,
    mesh_cache: HashMap<String, GpuMesh>,
    entity_lod_state: HashMap<engine_core::world::EntityId, usize>,
    mem_mgr: VulkanMemoryManager,
    pipeline_cache: vk::PipelineCache,
    timestamp_query_pool: vk::QueryPool,
    timestamp_period_ns: f32,
    pub last_gpu_frame_ms: f64,
    pub last_ui_gpu_ms: f64,
    frame_counter: u64,

    // PBR Albedo + Normal + Metallic/Roughness + Emissive fallback textures + GPU Skinning UBO
    pbr_albedo_image: vk::Image,
    pbr_albedo_memory: vk::DeviceMemory,
    pbr_albedo_view: vk::ImageView,
    pbr_albedo_sampler: vk::Sampler,
    pbr_normal_image: vk::Image,
    pbr_normal_memory: vk::DeviceMemory,
    pbr_normal_view: vk::ImageView,
    pbr_mr_image: vk::Image,
    pbr_mr_memory: vk::DeviceMemory,
    pbr_mr_view: vk::ImageView,
    pbr_emissive_image: vk::Image,
    pbr_emissive_memory: vk::DeviceMemory,
    pbr_emissive_view: vk::ImageView,
    skin_ubo: GpuBuffer,
    pub post_process: crate::post_process::PostProcessSettings,

    // Per-Material GPU PBR Textures (material_name -> (image, memory, view, descriptor_set))
    material_textures: HashMap<String, (vk::Image, vk::DeviceMemory, vk::ImageView, vk::DescriptorSet)>,
    extra_pbr_textures: Vec<(vk::Image, vk::DeviceMemory, vk::ImageView)>,
    managed_pbr_images: HashMap<(std::path::PathBuf, u8), resource_manager::AllocatedImage>,

    // Resident Evil GameCube Pre-Rendered Background + Depth-Mask GPU Pass
    pre_desc_layout: vk::DescriptorSetLayout,
    pre_desc_pool: vk::DescriptorPool,
    pre_desc_set: vk::DescriptorSet,
    pre_bg_image: vk::Image,
    pre_bg_memory: vk::DeviceMemory,
    pre_bg_view: vk::ImageView,
    pre_depth_image: vk::Image,
    pre_depth_memory: vk::DeviceMemory,
    pre_depth_view: vk::ImageView,
    pre_far_depth_image: vk::Image,
    pre_far_depth_memory: vk::DeviceMemory,
    pre_far_depth_view: vk::ImageView,
    pre_plate_cache: HashMap<String, (vk::Image, vk::DeviceMemory, vk::ImageView, vk::DescriptorSet)>,
    pre_pipeline_layout: vk::PipelineLayout,
    pre_pipeline: vk::Pipeline,
    pub prerendered_mode: bool,

    // Dynamic per-frame Niagara particle buffers (Alpha + Order-Independent Additive + Dynamic GI Lights)
    particle_vb: GrowableGpuBuffer,
    particle_ib: GrowableGpuBuffer,
    particle_add_vb: GrowableGpuBuffer,
    particle_add_ib: GrowableGpuBuffer,
    pub vfx_additive_mesh: Option<MeshData>,
    pub vfx_dynamic_lights: Vec<crate::gi::PointLight>,

    // egui UI overlay pipeline
    ui_desc_layout: vk::DescriptorSetLayout,
    ui_desc_pool: vk::DescriptorPool,
    ui_sampler: vk::Sampler,
    ui_pipeline_layout: vk::PipelineLayout,
    ui_pipeline: vk::Pipeline,
    ui_textures: HashMap<egui::TextureId, UiTexture>,
    ui_vb: GrowableGpuBuffer,
    ui_ib: GrowableGpuBuffer,

    pub settings: RenderSettings,
    pub gi: DynamicGiSystem,
    pub elapsed_time: f32,
}

impl VulkanRenderer {
    pub fn new<W: HasWindowHandle + HasDisplayHandle>(window: &W, width: u32, height: u32) -> Result<Self> {
        unsafe {
            let entry = ash::Entry::load().context("Failed to load vulkan-1.dll")?;
            let app_info = vk::ApplicationInfo::default()
                .application_name(c"Engine")
                .engine_name(c"Engine Vulkan 1.3")
                .api_version(vk::API_VERSION_1_3);

            let display_handle = window.display_handle()?.as_raw();
            let window_handle = window.window_handle()?.as_raw();
            let extensions = ash_window::enumerate_required_extensions(display_handle)?;

            let instance_info = vk::InstanceCreateInfo::default()
                .application_info(&app_info)
                .enabled_extension_names(extensions);
            let instance = entry.create_instance(&instance_info, None)?;

            let surface_loader = ash::khr::surface::Instance::new(&entry, &instance);
            let surface = ash_window::create_surface(&entry, &instance, display_handle, window_handle, None)?;

            // Pick best GPU (prefer discrete GPU such as NVIDIA RTX)
            let pdevices = instance.enumerate_physical_devices()?;
            let mut chosen = None;
            for pd in pdevices {
                let props = instance.get_physical_device_properties(pd);
                let qfamilies = instance.get_physical_device_queue_family_properties(pd);
                for (idx, qf) in qfamilies.iter().enumerate() {
                    let supports_gfx = qf.queue_flags.contains(vk::QueueFlags::GRAPHICS);
                    let supports_present =
                        surface_loader.get_physical_device_surface_support(pd, idx as u32, surface)?;
                    if supports_gfx && supports_present {
                        let score = if props.device_type == vk::PhysicalDeviceType::DISCRETE_GPU { 2 } else { 1 };
                        let name = CStr::from_ptr(props.device_name.as_ptr())
                            .to_string_lossy()
                            .into_owned();
                        if chosen.as_ref().map(|(s, _, _, _)| score > *s).unwrap_or(true) {
                            chosen = Some((score, pd, idx as u32, name));
                        }
                    }
                }
            }
            let (_, physical_device, queue_family_index, gpu_name) =
                chosen.ok_or_else(|| anyhow::anyhow!("No Vulkan GPU with graphics+present support found"))?;

            let priorities = [1.0_f32];
            let queue_info = [vk::DeviceQueueCreateInfo::default()
                .queue_family_index(queue_family_index)
                .queue_priorities(&priorities)];
            let device_exts = [ash::khr::swapchain::NAME.as_ptr()];
            let supported_feats = instance.get_physical_device_features(physical_device);
            let aniso_ok = supported_feats.sampler_anisotropy == vk::TRUE;
            let features = vk::PhysicalDeviceFeatures::default()
                .fill_mode_non_solid(true)
                .sampler_anisotropy(aniso_ok);
            let device_info = vk::DeviceCreateInfo::default()
                .queue_create_infos(&queue_info)
                .enabled_extension_names(&device_exts)
                .enabled_features(&features);
            let device = instance.create_device(physical_device, &device_info, None)?;
            let graphics_queue = device.get_device_queue(queue_family_index, 0);

            let swapchain_loader = ash::khr::swapchain::Device::new(&instance, &device);
            let (swapchain, swapchain_format, extent, swapchain_images, swapchain_views) = create_swapchain(
                &surface_loader,
                &swapchain_loader,
                physical_device,
                &device,
                surface,
                width.max(1),
                height.max(1),
            )?;

            let (depth_image, depth_memory, depth_view) =
                create_depth_resources(&instance, physical_device, &device, extent)?;

            let render_pass = create_render_pass(&device, swapchain_format)?;
            let framebuffers =
                create_framebuffers(&device, render_pass, &swapchain_views, depth_view, extent)?;

            let pool_info = vk::CommandPoolCreateInfo::default()
                .queue_family_index(queue_family_index)
                .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER);
            let command_pool = device.create_command_pool(&pool_info, None)?;
            let cmd_alloc = vk::CommandBufferAllocateInfo::default()
                .command_pool(command_pool)
                .level(vk::CommandBufferLevel::PRIMARY)
                .command_buffer_count(1);
            let command_buffer = device.allocate_command_buffers(&cmd_alloc)?[0];

            let sem_info = vk::SemaphoreCreateInfo::default();
            let image_available = device.create_semaphore(&sem_info, None)?;
            let render_finished = device.create_semaphore(&sem_info, None)?;
            let fence_info = vk::FenceCreateInfo::default().flags(vk::FenceCreateFlags::SIGNALED);
            let in_flight = device.create_fence(&fence_info, None)?;

            // Persistent VkPipelineCache (Saved/DDC/vk_pipeline_cache.bin) loaded BEFORE creating any pipelines!
            let cache_bytes = std::fs::read("Saved/DDC/vk_pipeline_cache.bin").unwrap_or_default();
            let pipeline_cache = device.create_pipeline_cache(
                &vk::PipelineCacheCreateInfo::default().initial_data(&cache_bytes),
                None,
            )?;

            // Directional Shadow Map (2048x2048)
            let (
                shadow_image,
                shadow_memory,
                shadow_view,
                shadow_sampler,
                shadow_render_pass,
                shadow_framebuffer,
                shadow_pipeline_layout,
                shadow_pipeline,
            ) = create_shadow_resources(&instance, physical_device, &device, pipeline_cache)?;

            // PBR Default Albedo Texture (128x128 subtle procedural surface grain so UVs & filtering shine)
            let mut pbr_px = vec![255u8; 128 * 128 * 4];
            for y in 0..128usize {
                for x in 0..128usize {
                    let checker = (((x / 16) + (y / 16)) & 1) as u8;
                    let v = if checker == 0 { 255u8 } else { 242u8 };
                    let idx = (y * 128 + x) * 4;
                    pbr_px[idx] = v;
                    pbr_px[idx + 1] = v;
                    pbr_px[idx + 2] = v;
                    pbr_px[idx + 3] = 255;
                }
            }
            let (pbr_albedo_image, pbr_albedo_memory, pbr_albedo_view) = create_rgba_texture(
                &instance,
                physical_device,
                &device,
                command_pool,
                graphics_queue,
                128,
                128,
                &pbr_px,
            )?;
            let pbr_albedo_sampler = device.create_sampler(
                &vk::SamplerCreateInfo::default()
                    .mag_filter(vk::Filter::LINEAR)
                    .min_filter(vk::Filter::LINEAR)
                    .mipmap_mode(vk::SamplerMipmapMode::LINEAR)
                    .max_lod(vk::LOD_CLAMP_NONE)
                    .anisotropy_enable(aniso_ok)
                    .max_anisotropy(if aniso_ok { 8.0 } else { 1.0 })
                    .address_mode_u(vk::SamplerAddressMode::REPEAT)
                    .address_mode_v(vk::SamplerAddressMode::REPEAT),
                None,
            )?;

            // Default 1x1 fallback Normal (flat 0,0,1), Metallic-Roughness (1,1,1), and Emissive (1,1,1) maps
            let (pbr_normal_image, pbr_normal_memory, pbr_normal_view) = create_rgba_texture(
                &instance, physical_device, &device, command_pool, graphics_queue, 1, 1, &[128, 128, 255, 255],
            )?;
            let (pbr_mr_image, pbr_mr_memory, pbr_mr_view) = create_rgba_texture(
                &instance, physical_device, &device, command_pool, graphics_queue, 1, 1, &[255, 255, 255, 255],
            )?;
            let (pbr_emissive_image, pbr_emissive_memory, pbr_emissive_view) = create_rgba_texture(
                &instance, physical_device, &device, command_pool, graphics_queue, 1, 1, &[255, 255, 255, 255],
            )?;
            let skin_ubo = create_buffer(
                &instance,
                physical_device,
                &device,
                std::mem::size_of::<crate::gpu_skinning::GpuSkinningUniform>() as vk::DeviceSize,
                vk::BufferUsageFlags::UNIFORM_BUFFER,
            )?;
            upload_to_buffer(
                &device,
                &skin_ubo,
                bytemuck::bytes_of(&crate::gpu_skinning::GpuSkinningUniform::identity()),
            )?;

            // Scene descriptor (0=UBO, 1=shadow, 2=shadow_samp, 3=albedo, 4=samp, 5=normal, 6=mr, 7=emissive, 8=skin_ubo)
            let scene_bindings = [
                vk::DescriptorSetLayoutBinding::default()
                    .binding(0)
                    .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT),
                vk::DescriptorSetLayoutBinding::default()
                    .binding(1)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::FRAGMENT),
                vk::DescriptorSetLayoutBinding::default()
                    .binding(2)
                    .descriptor_type(vk::DescriptorType::SAMPLER)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::FRAGMENT),
                vk::DescriptorSetLayoutBinding::default()
                    .binding(3)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::FRAGMENT),
                vk::DescriptorSetLayoutBinding::default()
                    .binding(4)
                    .descriptor_type(vk::DescriptorType::SAMPLER)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::FRAGMENT),
                vk::DescriptorSetLayoutBinding::default()
                    .binding(5)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::FRAGMENT),
                vk::DescriptorSetLayoutBinding::default()
                    .binding(6)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::FRAGMENT),
                vk::DescriptorSetLayoutBinding::default()
                    .binding(7)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::FRAGMENT),
                vk::DescriptorSetLayoutBinding::default()
                    .binding(8)
                    .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::VERTEX),
            ];
            let scene_desc_layout = device.create_descriptor_set_layout(
                &vk::DescriptorSetLayoutCreateInfo::default().bindings(&scene_bindings),
                None,
            )?;
            let scene_pool_sizes = [
                vk::DescriptorPoolSize::default()
                    .ty(vk::DescriptorType::UNIFORM_BUFFER)
                    .descriptor_count(1024),
                vk::DescriptorPoolSize::default()
                    .ty(vk::DescriptorType::SAMPLED_IMAGE)
                    .descriptor_count(2560),
                vk::DescriptorPoolSize::default()
                    .ty(vk::DescriptorType::SAMPLER)
                    .descriptor_count(1024),
            ];
            let scene_desc_pool = device.create_descriptor_pool(
                &vk::DescriptorPoolCreateInfo::default()
                    .flags(vk::DescriptorPoolCreateFlags::FREE_DESCRIPTOR_SET)
                    .max_sets(512)
                    .pool_sizes(&scene_pool_sizes),
                None,
            )?;
            let scene_desc_set = device.allocate_descriptor_sets(
                &vk::DescriptorSetAllocateInfo::default()
                    .descriptor_pool(scene_desc_pool)
                    .set_layouts(&[scene_desc_layout]),
            )?[0];

            let scene_ubo = create_buffer(
                &instance,
                physical_device,
                &device,
                std::mem::size_of::<SceneUniforms>() as vk::DeviceSize,
                vk::BufferUsageFlags::UNIFORM_BUFFER,
            )?;
            let mem_mgr = VulkanMemoryManager::new(&instance, &device, physical_device)?;
            let ubo_info = [vk::DescriptorBufferInfo::default()
                .buffer(scene_ubo.buffer)
                .offset(0)
                .range(std::mem::size_of::<SceneUniforms>() as vk::DeviceSize)];
            let shadow_img_info = [vk::DescriptorImageInfo::default()
                .image_view(shadow_view)
                .image_layout(vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL)];
            let shadow_samp_info = [vk::DescriptorImageInfo::default().sampler(shadow_sampler)];
            let albedo_img_info = [vk::DescriptorImageInfo::default()
                .image_view(pbr_albedo_view)
                .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
            let albedo_samp_info = [vk::DescriptorImageInfo::default().sampler(pbr_albedo_sampler)];
            let normal_img_info = [vk::DescriptorImageInfo::default()
                .image_view(pbr_normal_view)
                .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
            let mr_img_info = [vk::DescriptorImageInfo::default()
                .image_view(pbr_mr_view)
                .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
            let emissive_img_info = [vk::DescriptorImageInfo::default()
                .image_view(pbr_emissive_view)
                .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
            let skin_ubo_info = [vk::DescriptorBufferInfo::default()
                .buffer(skin_ubo.buffer)
                .offset(0)
                .range(std::mem::size_of::<crate::gpu_skinning::GpuSkinningUniform>() as vk::DeviceSize)];
            device.update_descriptor_sets(
                &[
                    vk::WriteDescriptorSet::default().dst_set(scene_desc_set).dst_binding(0).descriptor_type(vk::DescriptorType::UNIFORM_BUFFER).buffer_info(&ubo_info),
                    vk::WriteDescriptorSet::default().dst_set(scene_desc_set).dst_binding(1).descriptor_type(vk::DescriptorType::SAMPLED_IMAGE).image_info(&shadow_img_info),
                    vk::WriteDescriptorSet::default().dst_set(scene_desc_set).dst_binding(2).descriptor_type(vk::DescriptorType::SAMPLER).image_info(&shadow_samp_info),
                    vk::WriteDescriptorSet::default().dst_set(scene_desc_set).dst_binding(3).descriptor_type(vk::DescriptorType::SAMPLED_IMAGE).image_info(&albedo_img_info),
                    vk::WriteDescriptorSet::default().dst_set(scene_desc_set).dst_binding(4).descriptor_type(vk::DescriptorType::SAMPLER).image_info(&albedo_samp_info),
                    vk::WriteDescriptorSet::default().dst_set(scene_desc_set).dst_binding(5).descriptor_type(vk::DescriptorType::SAMPLED_IMAGE).image_info(&normal_img_info),
                    vk::WriteDescriptorSet::default().dst_set(scene_desc_set).dst_binding(6).descriptor_type(vk::DescriptorType::SAMPLED_IMAGE).image_info(&mr_img_info),
                    vk::WriteDescriptorSet::default().dst_set(scene_desc_set).dst_binding(7).descriptor_type(vk::DescriptorType::SAMPLED_IMAGE).image_info(&emissive_img_info),
                    vk::WriteDescriptorSet::default().dst_set(scene_desc_set).dst_binding(8).descriptor_type(vk::DescriptorType::UNIFORM_BUFFER).buffer_info(&skin_ubo_info),
                ],
                &[],
            );

            // Resident Evil GameCube Pre-Rendered Background + Z-Depth Mask GPU resources
            let (pre_bg_px, pre_depth_px) = generate_demo_prerendered_mansion_plates(256, 256);
            let (pre_bg_image, pre_bg_memory, pre_bg_view) = create_rgba_texture(
                &instance, physical_device, &device, command_pool, graphics_queue, 256, 256, &pre_bg_px,
            )?;
            let (pre_depth_image, pre_depth_memory, pre_depth_view) = create_rgba_texture(
                &instance, physical_device, &device, command_pool, graphics_queue, 256, 256, &pre_depth_px,
            )?;
            let far_depth_px = vec![255u8; 4 * 4 * 4];
            let (pre_far_depth_image, pre_far_depth_memory, pre_far_depth_view) = create_rgba_texture(
                &instance, physical_device, &device, command_pool, graphics_queue, 4, 4, &far_depth_px,
            )?;
            let pre_bindings = [
                vk::DescriptorSetLayoutBinding::default()
                    .binding(0)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::FRAGMENT),
                vk::DescriptorSetLayoutBinding::default()
                    .binding(1)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::FRAGMENT),
                vk::DescriptorSetLayoutBinding::default()
                    .binding(2)
                    .descriptor_type(vk::DescriptorType::SAMPLER)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::FRAGMENT),
            ];
            let pre_desc_layout = device.create_descriptor_set_layout(
                &vk::DescriptorSetLayoutCreateInfo::default().bindings(&pre_bindings),
                None,
            )?;
            let pre_pool_sizes = [
                vk::DescriptorPoolSize::default().ty(vk::DescriptorType::SAMPLED_IMAGE).descriptor_count(64),
                vk::DescriptorPoolSize::default().ty(vk::DescriptorType::SAMPLER).descriptor_count(32),
            ];
            let pre_desc_pool = device.create_descriptor_pool(
                &vk::DescriptorPoolCreateInfo::default().max_sets(32).pool_sizes(&pre_pool_sizes),
                None,
            )?;
            let pre_desc_set = device.allocate_descriptor_sets(
                &vk::DescriptorSetAllocateInfo::default().descriptor_pool(pre_desc_pool).set_layouts(&[pre_desc_layout]),
            )?[0];
            let pre_bg_info = [vk::DescriptorImageInfo::default()
                .image_view(pre_bg_view)
                .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
            let pre_depth_info = [vk::DescriptorImageInfo::default()
                .image_view(pre_depth_view)
                .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
            device.update_descriptor_sets(
                &[
                    vk::WriteDescriptorSet::default().dst_set(pre_desc_set).dst_binding(0).descriptor_type(vk::DescriptorType::SAMPLED_IMAGE).image_info(&pre_bg_info),
                    vk::WriteDescriptorSet::default().dst_set(pre_desc_set).dst_binding(1).descriptor_type(vk::DescriptorType::SAMPLED_IMAGE).image_info(&pre_depth_info),
                    vk::WriteDescriptorSet::default().dst_set(pre_desc_set).dst_binding(2).descriptor_type(vk::DescriptorType::SAMPLER).image_info(&albedo_samp_info),
                ],
                &[],
            );
            let (pre_pipeline_layout, pre_pipeline) =
                create_prerendered_pipeline(&device, render_pass, pre_desc_layout, pipeline_cache)?;

            let (
                scene_pipeline_layout,
                pipeline_fill,
                pipeline_wireframe,
                pipeline_vfx_alpha,
                pipeline_vfx_additive,
            ) = create_scene_pipelines(&device, render_pass, scene_desc_layout, pipeline_cache)?;
            let (sky_pipeline_layout, sky_pipeline) =
                create_sky_pipeline(&device, render_pass, scene_desc_layout, pipeline_cache)?;

            // UI (egui) descriptors & pipeline
            let ui_bindings = [
                vk::DescriptorSetLayoutBinding::default()
                    .binding(0)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::FRAGMENT),
                vk::DescriptorSetLayoutBinding::default()
                    .binding(1)
                    .descriptor_type(vk::DescriptorType::SAMPLER)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::FRAGMENT),
            ];
            let ui_desc_layout = device.create_descriptor_set_layout(
                &vk::DescriptorSetLayoutCreateInfo::default().bindings(&ui_bindings),
                None,
            )?;
            let ui_pool_sizes = [
                vk::DescriptorPoolSize::default()
                    .ty(vk::DescriptorType::SAMPLED_IMAGE)
                    .descriptor_count(32),
                vk::DescriptorPoolSize::default()
                    .ty(vk::DescriptorType::SAMPLER)
                    .descriptor_count(32),
            ];
            let ui_desc_pool = device.create_descriptor_pool(
                &vk::DescriptorPoolCreateInfo::default()
                    .max_sets(32)
                    .flags(vk::DescriptorPoolCreateFlags::FREE_DESCRIPTOR_SET)
                    .pool_sizes(&ui_pool_sizes),
                None,
            )?;
            let ui_sampler = device.create_sampler(
                &vk::SamplerCreateInfo::default()
                    .mag_filter(vk::Filter::LINEAR)
                    .min_filter(vk::Filter::LINEAR)
                    .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_EDGE)
                    .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_EDGE),
                None,
            )?;
            let (ui_pipeline_layout, ui_pipeline) =
                create_ui_pipeline(&device, render_pass, ui_desc_layout, pipeline_cache)?;

            // Hardware GPU Timestamp Query Pool (3 queries: 0=frame start, 1=UI pass start, 2=frame end)
            let pd_props = instance.get_physical_device_properties(physical_device);
            let timestamp_period_ns = pd_props.limits.timestamp_period;
            let timestamp_query_pool = device.create_query_pool(
                &vk::QueryPoolCreateInfo::default()
                    .query_type(vk::QueryType::TIMESTAMP)
                    .query_count(3),
                None,
            )?;

            Ok(Self {
                _entry: entry,
                instance,
                surface_loader,
                surface,
                physical_device,
                gpu_name,
                device,
                graphics_queue,
                _queue_family_index: queue_family_index,
                swapchain_loader,
                swapchain,
                swapchain_format,
                extent,
                swapchain_images,
                swapchain_views,
                last_presented_image: 0,
                depth_image,
                depth_memory,
                depth_view,
                render_pass,
                framebuffers,
                command_pool,
                command_buffer,
                image_available,
                render_finished,
                in_flight,
                shadow_image,
                shadow_memory,
                shadow_view,
                shadow_sampler,
                shadow_render_pass,
                shadow_framebuffer,
                shadow_pipeline_layout,
                shadow_pipeline,
                shadow_cache: crate::shadow_cache::ShadowAtlasCache::default(),
                scene_desc_layout,
                scene_desc_pool,
                scene_desc_set,
                scene_ubo,
                scene_pipeline_layout,
                pipeline_fill,
                pipeline_wireframe,
                pipeline_vfx_alpha,
                pipeline_vfx_additive,
                sky_pipeline_layout,
                sky_pipeline,
                mesh_cache: HashMap::new(),
                entity_lod_state: HashMap::new(),
                mem_mgr,
                pipeline_cache,
                timestamp_query_pool,
                timestamp_period_ns,
                last_gpu_frame_ms: 0.0,
                last_ui_gpu_ms: 0.0,
                frame_counter: 0,
                pbr_albedo_image,
                pbr_albedo_memory,
                pbr_albedo_view,
                pbr_albedo_sampler,
                pbr_normal_image,
                pbr_normal_memory,
                pbr_normal_view,
                pbr_mr_image,
                pbr_mr_memory,
                pbr_mr_view,
                pbr_emissive_image,
                pbr_emissive_memory,
                pbr_emissive_view,
                skin_ubo,
                post_process: crate::post_process::PostProcessSettings::default(),
                material_textures: HashMap::new(),
                extra_pbr_textures: Vec::new(),
                managed_pbr_images: HashMap::new(),
                pre_desc_layout,
                pre_desc_pool,
                pre_desc_set,
                pre_bg_image,
                pre_bg_memory,
                pre_bg_view,
                pre_depth_image,
                pre_depth_memory,
                pre_depth_view,
                pre_far_depth_image,
                pre_far_depth_memory,
                pre_far_depth_view,
                pre_plate_cache: HashMap::new(),
                pre_pipeline_layout,
                pre_pipeline,
                prerendered_mode: false,
                particle_vb: GrowableGpuBuffer::new(vk::BufferUsageFlags::VERTEX_BUFFER),
                particle_ib: GrowableGpuBuffer::new(vk::BufferUsageFlags::INDEX_BUFFER),
                particle_add_vb: GrowableGpuBuffer::new(vk::BufferUsageFlags::VERTEX_BUFFER),
                particle_add_ib: GrowableGpuBuffer::new(vk::BufferUsageFlags::INDEX_BUFFER),
                vfx_additive_mesh: None,
                vfx_dynamic_lights: Vec::new(),
                ui_desc_layout,
                ui_desc_pool,
                ui_sampler,
                ui_pipeline_layout,
                ui_pipeline,
                ui_textures: HashMap::new(),
                ui_vb: GrowableGpuBuffer::new(vk::BufferUsageFlags::VERTEX_BUFFER),
                ui_ib: GrowableGpuBuffer::new(vk::BufferUsageFlags::INDEX_BUFFER),
                settings: RenderSettings::default(),
                gi: DynamicGiSystem::new(),
                elapsed_time: 0.0,
            })
        }
    }

    pub fn vram_stats(&self) -> GpuMemoryStats {
        self.mem_mgr.stats()
    }

    /// Loads (or binds from GPU cache in 0 ms) a high-resolution Resident Evil GameCube-style
    /// 2D pre-rendered color plate + optional grayscale Z-depth occlusion mask.
    pub fn load_prerendered_plate(
        &mut self,
        color_path: &std::path::Path,
        depth_path: Option<&std::path::Path>,
    ) -> Result<()> {
        let cache_key = format!(
            "{}|{}",
            color_path.display(),
            depth_path.map(|p| p.display().to_string()).unwrap_or_default()
        );
        if let Some((_, _, _, ds)) = self.pre_plate_cache.get(&cache_key) {
            self.pre_desc_set = *ds;
            return Ok(());
        }

        let img = image::open(color_path)
            .map_err(|e| anyhow::anyhow!("Failed loading pre-rendered plate {}: {}", color_path.display(), e))?
            .to_rgba8();
        let (w, h) = img.dimensions();
        let px = img.into_raw();

        unsafe {
            let (bg_img, bg_mem, bg_view) = create_rgba_texture(
                &self.instance,
                self.physical_device,
                &self.device,
                self.command_pool,
                self.graphics_queue,
                w,
                h,
                &px,
            )?;

            let depth_view = if let Some(dp) = depth_path.filter(|p| p.exists()) {
                let dimg = image::open(dp)?.to_rgba8();
                let (dw, dh) = dimg.dimensions();
                let (di, dm, dv) = create_rgba_texture(
                    &self.instance,
                    self.physical_device,
                    &self.device,
                    self.command_pool,
                    self.graphics_queue,
                    dw,
                    dh,
                    &dimg.into_raw(),
                )?;
                self.extra_pbr_textures.push((di, dm, dv));
                dv
            } else {
                self.pre_far_depth_view
            };

            let ds = self.device.allocate_descriptor_sets(
                &vk::DescriptorSetAllocateInfo::default()
                    .descriptor_pool(self.pre_desc_pool)
                    .set_layouts(&[self.pre_desc_layout]),
            )?[0];
            let bg_info = [vk::DescriptorImageInfo::default()
                .image_view(bg_view)
                .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
            let depth_info = [vk::DescriptorImageInfo::default()
                .image_view(depth_view)
                .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
            let samp_info = [vk::DescriptorImageInfo::default().sampler(self.pbr_albedo_sampler)];
            self.device.update_descriptor_sets(
                &[
                    vk::WriteDescriptorSet::default()
                        .dst_set(ds)
                        .dst_binding(0)
                        .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                        .image_info(&bg_info),
                    vk::WriteDescriptorSet::default()
                        .dst_set(ds)
                        .dst_binding(1)
                        .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                        .image_info(&depth_info),
                    vk::WriteDescriptorSet::default()
                        .dst_set(ds)
                        .dst_binding(2)
                        .descriptor_type(vk::DescriptorType::SAMPLER)
                        .image_info(&samp_info),
                ],
                &[],
            );
            self.pre_plate_cache.insert(cache_key, (bg_img, bg_mem, bg_view, ds));
            self.pre_desc_set = ds;
        }
        Ok(())
    }

    pub fn resize(&mut self, width: u32, height: u32) -> Result<()> {
        if width == 0 || height == 0 {
            return Ok(());
        }
        unsafe {
            self.device.device_wait_idle()?;
            for fb in self.framebuffers.drain(..) {
                self.device.destroy_framebuffer(fb, None);
            }
            for iv in self.swapchain_views.drain(..) {
                self.device.destroy_image_view(iv, None);
            }
            self.device.destroy_image_view(self.depth_view, None);
            self.device.destroy_image(self.depth_image, None);
            self.device.free_memory(self.depth_memory, None);
            self.swapchain_loader.destroy_swapchain(self.swapchain, None);

            let (sc, fmt, ext, imgs, views) = create_swapchain(
                &self.surface_loader,
                &self.swapchain_loader,
                self.physical_device,
                &self.device,
                self.surface,
                width,
                height,
            )?;
            let (di, dm, dv) =
                create_depth_resources(&self.instance, self.physical_device, &self.device, ext)?;
            let fbs = create_framebuffers(&self.device, self.render_pass, &views, dv, ext)?;

            self.swapchain = sc;
            self.swapchain_format = fmt;
            self.extent = ext;
            self.swapchain_images = imgs;
            self.swapchain_views = views;
            self.last_presented_image = 0;
            self.depth_image = di;
            self.depth_memory = dm;
            self.depth_view = dv;
            self.framebuffers = fbs;
        }
        Ok(())
    }

}
