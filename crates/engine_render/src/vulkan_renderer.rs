//! Pure Vulkan 1.3 Renderer for Windows (ash + ash-window + naga SPIR-V).
//! Renders the 3D Unreal-style Viewport (Lit, Unlit, Wireframe, LightingOnly, Normals, Depth,
//! Dynamic GI, configurable video effects, Niagara particles) and the native egui editor UI in a single
//! clean Vulkan render pass.

use crate::gi::DynamicGiSystem;
use crate::view_mode::RenderSettings;
use crate::vulkan_helpers::*;
use anyhow::{Context, Result};
use ash::vk;
use bytemuck::{Pod, Zeroable};
use engine_core::mesh::MeshData;
use glam::Mat4;
use raw_window_handle::{HasDisplayHandle, HasWindowHandle};
use std::collections::{HashMap, HashSet};
use std::ffi::CStr;
use std::num::NonZeroU64;

pub(crate) const SHADOW_MAP_SIZE: u32 = 2048;
#[path = "vulkan/async_upload.rs"]
pub mod async_upload;
#[cfg(all(windows,target_pointer_width="64"))]
#[path = "vulkan/xess_probe.rs"]
mod xess_probe;
#[path = "vulkan/compute_skinning.rs"]
mod compute_skinning;
#[path = "vulkan/dragon_fluid_pass.rs"]
pub mod dragon_fluid_pass;
#[path = "vulkan/env_ibl.rs"]
pub(crate) mod env_ibl;
#[path = "vulkan/gpu_driven_pass.rs"]
pub mod gpu_driven_pass;
#[path = "vulkan/gpu_vfx_pass.rs"]
pub mod gpu_vfx_pass;
#[path = "vulkan/growable_buffer.rs"]
mod growable_buffer;
#[path = "vulkan/hiz_pass.rs"]
pub mod hiz_pass;
#[path = "vulkan/live_passes.rs"]
pub mod live_passes;
#[path = "vulkan/clustered_lighting_pass.rs"]
pub mod clustered_lighting_pass;
#[path = "vulkan/material_sampler.rs"]
mod material_sampler;
#[path = "vulkan/mesh_clusters.rs"]
mod mesh_clusters;
#[path = "vulkan/raster_resolve.rs"]
mod raster_resolve;
#[path = "vulkan/render_frame.rs"]
mod render_frame;
#[path = "vulkan/sun_pages.rs"]
mod sun_pages;
#[path = "vulkan/resource_manager.rs"]
mod resource_manager;
#[path = "vulkan/rtx_accel.rs"]
pub mod rtx_accel;
#[path = "vulkan/rtx_hybrid_compose.rs"]
pub mod rtx_hybrid_compose;
#[path = "vulkan/rtx_pipeline.rs"]
pub mod rtx_pipeline;
#[path = "vulkan/rtx_production.rs"]
pub mod rtx_production;
#[path = "vulkan/scene_cache.rs"]
pub mod scene_cache;
#[path = "vulkan/screenshot.rs"]
mod screenshot;
#[path = "vulkan/textures.rs"]
mod textures;
pub use async_upload::{AsyncUploadScheduler, UploadBudget, UploadStatus, UploadTicket};
pub use compute_skinning::{ComputeSkinningStats, SkinningMode};
use growable_buffer::GrowableGpuBuffer;
use render_frame::UiDraw;
pub use resource_manager::GpuMemoryStats;
use resource_manager::{AllocatedBuffer, VulkanMemoryManager};
pub use scene_cache::{MaterialId, MeshId, RenderSceneCache};
pub use textures::{
    alpha_coverage_cutoff, material_pbr_batch, MaterialPbrBatchItem, PbrTextureBatchReport,
    PbrTextureMapIssue,
};

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct SceneUniforms {
    view_proj: [[f32; 4]; 4],
    light_view_proj: [[f32; 4]; 4],
    sun_dir_int: [f32; 4],
    sky_gi: [f32; 4],
    ground_and_color_levels: [f32; 4],
    cam_pos_exp: [f32; 4],
    mode_snap: [f32; 4],
    point_pos_rad: [[f32; 4]; 32],
    point_col_int: [[f32; 4]; 32],
    point_dir_type: [[f32; 4]; 32],
    point_spot_rect: [[f32; 4]; 32],
    post_fx: [f32; 4],
    gi_px: [f32; 4],
    gi_nx: [f32; 4],
    gi_pz: [f32; 4],
    gi_nz: [f32; 4],
    local_shadow_vp: [[[f32; 4]; 4]; 3],
    local_shadow_idx: [f32; 4],
    sun_color_sh: [f32; 4],
    character_contact_ao: [f32; 4],
    grading_wb_contrast: [f32; 4],
    grading_lift_vib: [f32; 4],
    grading_gamma_ab: [f32; 4],
    grading_gain_flags: [f32; 4],
    rt_and_viewport: [f32; 4],
    sky_environment: [f32; 4],
    ground_environment: [f32; 4],
    /// Mandato 34 WS21: SH9 irradiance of the bound HDRI (rgb in xyz).
    env_sh: [[f32; 4]; 9],
    /// x = raster HDRI enabled (0/1), y = lighting intensity, z = rotation (rad), w = max specular mip.
    env_params: [f32; 4],
    /// x = background intensity, y = specular intensity, z = diffuse intensity, w = reserved.
    env_params2: [f32; 4],
    inverse_vp: [[f32;4];4],
    gi_probe_pos_rad: [[f32; 4]; 32],
    gi_probe_col_nrm: [[f32; 4]; 32],
    gi_occ_min: [[f32; 4]; 16],
    gi_occ_max: [[f32; 4]; 16],
    sun_pages: [[u32; 4]; 16],
    /// Mandato 58: DragonSky, DragonClouds, DragonWeather, Celestial & Artistic Style uniforms.
    dragon_cloud_params: [f32; 4],
    dragon_weather_params: [f32; 4],
    dragon_celestial_params: [f32; 4],
    dragon_style_params: [f32; 4],
    dragon_wind_stars: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct ObjectPush {
    model: [[f32; 4]; 4],
    base_color: [f32; 4],
    pbr_params: [f32; 4],
    emissive_flags: [f32; 4],
    alpha_params: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct ShadowPush {
    light_mvp: [[f32; 4]; 4],
    alpha_params: [f32; 4],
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

pub(crate) use engine_ui::paint::UiPaintVertex as UiVertex;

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
    source: std::sync::Weak<MeshData>,
    vb: AllocatedBuffer,
    skin: Option<Box<SkinVertexUpdates>>,
    ib: AllocatedBuffer,
    index_type: vk::IndexType,
    index_count: u32,
    lod_ranges: Vec<GpuLodRange>,
    clusters: Vec<mesh_clusters::MeshCluster>,
    hierarchy: Option<engine_core::dragon_geometry::ClusterHierarchy>,
}

struct SkinVertexUpdates {
    vertex_count: usize,
    latest: Vec<engine_core::mesh::Vertex>,
    buffers: [Option<AllocatedBuffer>; MAX_FRAMES_IN_FLIGHT],
    previous_pose: Vec<engine_core::mesh::Vertex>,
    previous_buffers: [Option<AllocatedBuffer>; MAX_FRAMES_IN_FLIGHT],
    pose_frame: Option<u64>,
    pending_slots: u8,
    compute: Option<Box<compute_skinning::ComputeSkinMesh>>,
    compute_unsupported: bool,
    gpu_active: bool,
    backend_history_cut: bool,
    auto_frame: Option<u64>,
}

impl GpuMesh {
    fn vertex_buffer(&self, slot: usize) -> vk::Buffer {
        if let Some(skin) = self.skin.as_ref().filter(|skin| skin.gpu_active) {
            return skin.compute.as_ref().unwrap().buffer(slot);
        }
        self.skin
            .as_ref()
            .and_then(|skin| skin.buffers[slot].as_ref())
            .map_or(self.vb.buffer, |buffer| buffer.buffer)
    }

    /// `(buffer, packed)`: only the GPU history stream uses a position-only stride.
    fn previous_motion_buffer(&self, slot: usize, frame: u64) -> (vk::Buffer, bool) {
        if let Some(skin) = self.skin.as_ref().filter(|skin| skin.gpu_active) {
            let compute = skin.compute.as_ref().unwrap();
            return compute
                .previous_positions(slot)
                .map_or_else(|| (compute.buffer(slot), false), |buffer| (buffer, true));
        }
        let buffer = match self
            .skin
            .as_ref()
            .filter(|skin| skin.pose_frame == Some(frame))
        {
            Some(skin) if skin.previous_pose.is_empty() => self.vb.buffer,
            Some(skin) => skin.previous_buffers[slot]
                .as_ref()
                .map_or(self.vb.buffer, |b| b.buffer),
            None => self.vertex_buffer(slot),
        };
        (buffer, false)
    }

    /// Selects a LOD range using screen-size-adjusted distance with ±15% hysteresis to prevent threshold oscillation.
    pub(crate) fn select_lod_with_hysteresis(
        &self,
        effective_dist: f32,
        prev_lod: usize,
    ) -> (usize, GpuLodRange) {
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

pub const MAX_FRAMES_IN_FLIGHT: usize = 3;
const FRAME_TIMESTAMP_COUNT: u32 = 10;
const COMPUTE_SKINNING_TIMESTAMP: u32 = 8;

/// Per-frame-in-flight synchronization and dynamic-geometry ring slot (Mandato 11 P2).
/// Immutable GPU assets (pipelines, static meshes, textures, samplers) are shared across all slots.
pub(crate) struct FrameContext {
    pub command_buffer: vk::CommandBuffer,
    pub image_available: vk::Semaphore,
    pub in_flight: vk::Fence,
    pub particle_vb: GrowableGpuBuffer,
    pub particle_ib: GrowableGpuBuffer,
    pub particle_add_vb: GrowableGpuBuffer,
    pub particle_add_ib: GrowableGpuBuffer,
    pub ui_vb: GrowableGpuBuffer,
    pub ui_ib: GrowableGpuBuffer,
    ui_vertex_shadow: Vec<u8>,
    ui_index_shadow: Vec<u8>,
    ui_geometry_revision: Option<NonZeroU64>,
    pub query_base: u32,
    /// Frame serial assigned only after a successful graphics queue submission.
    pub(crate) submission_frame: u64,
    compute_skinning_dispatched: bool,
    screenshot: Option<screenshot::ScreenshotReadback>,
}

pub struct VulkanRenderer {
    pub last_dragon_geometry: engine_core::dragon_geometry::ClusterSelection,
    dragon_geometry_enabled: bool,
    _entry: ash::Entry,
    instance: ash::Instance,
    debug_utils_loader: Option<ash::ext::debug_utils::Instance>,
    debug_messenger: vk::DebugUtilsMessengerEXT,
    validation_counters: Option<Box<ValidationCounters>>,
    surface_loader: Option<ash::khr::surface::Instance>,
    surface: vk::SurfaceKHR,
    physical_device: vk::PhysicalDevice,
    pub gpu_name: String,
    pub rt_hw_enabled: bool,
    xess_capable: bool,
    /// Opt-in until animated RTX coverage is qualified beyond the native diagnostic.
    rtx_dynamic_geometry: bool,
    rtx_force_blas_rebuild: bool,
    viewport_rtx_fallback: Option<String>,
    pending_rt_environment: Option<crate::ibl::HdriImage>,
    pub prod_rtx: Option<rtx_production::PersistentRtxEngine>,
    device: ash::Device,
    graphics_queue: vk::Queue,
    _queue_family_index: u32,

    swapchain_loader: Option<ash::khr::swapchain::Device>,
    swapchain: vk::SwapchainKHR,
    swapchain_format: vk::Format,
    pub extent: vk::Extent2D,
    swapchain_images: Vec<vk::Image>,
    swapchain_views: Vec<vk::ImageView>,
    headless_offscreen_memories: Vec<vk::DeviceMemory>,
    pub supported_present_modes: Vec<vk::PresentModeKHR>,
    pub active_present_mode: vk::PresentModeKHR,
    pub present_mode_limitation: Option<String>,
    pub frame_pacing: engine_core::perf_budget::FramePacingConfig,
    screenshot_requests: std::collections::VecDeque<screenshot::ScreenshotRequest>,
    depth_image: vk::Image,
    depth_memory: vk::DeviceMemory,
    depth_view: vk::ImageView,
    render_pass: vk::RenderPass,
    ui_overlay_render_pass: vk::RenderPass,
    raster_resolve: Option<raster_resolve::RasterResolve>,
    raster_resolve_error: Option<String>,
    live_compute_passes: Option<live_passes::LiveFrameComputePasses>,
    clustered_lighting_pass: Option<clustered_lighting_pass::ClusteredLightingPass>,
    raster_adaptation: crate::adaptive_quality::AdaptiveQualityController,
    pub raster_internal_extent: vk::Extent2D,
    framebuffers: Vec<vk::Framebuffer>,

    command_pool: vk::CommandPool,
    /// Multi-frame-in-flight ring (`MAX_FRAMES_IN_FLIGHT` slots; active count configurable 1..=3).
    pub(crate) frames: Vec<FrameContext>,
    pub(crate) active_frames_in_flight: usize,
    pub(crate) current_frame: usize,
    /// Per-swapchain-image present semaphores & in-flight fence tracking (Vulkan validation clean).
    pub(crate) render_finished_sems: Vec<vk::Semaphore>,
    pub(crate) images_in_flight: Vec<vk::Fence>,
    // Set after acquisition and cleared only after present and any required swapchain recreation.
    // A renderer that cannot account for its acquired image and binary semaphores must be rebuilt.
    frame_recovery_required: bool,
    // Set when the Win32/OS window is minimized (0x0 extent) so render_frame skips cleanly
    // without destroying the swapchain or triggering ERROR_OUT_OF_DATE_KHR -> 0x0 swapchain UB.
    pub(crate) surface_minimized: bool,

    // Directional Shadow Map (2048x2048 D32_SFLOAT + PCF comparison sampler)
    shadow_image: vk::Image,
    shadow_memory: vk::DeviceMemory,
    shadow_view: vk::ImageView,
    shadow_sampler: vk::Sampler,
    shadow_render_pass: vk::RenderPass,
    shadow_retained_render_pass: vk::RenderPass,
    shadow_framebuffer: vk::Framebuffer,
    shadow_pipeline_layout: vk::PipelineLayout,
    shadow_pipeline: vk::Pipeline,
    shadow_masked_pipeline: vk::Pipeline,
    pub paged_sun_enabled: bool,
    sun_pages: sun_pages::SunPages,
    pub shadow_cache: crate::shadow_cache::ShadowAtlasCache,

    // 3D Scene pipeline (Fill + Wireframe)
    scene_desc_layout: vk::DescriptorSetLayout,
    scene_desc_pool: vk::DescriptorPool,
    scene_desc_set: vk::DescriptorSet,
    scene_ubo: GpuBuffer,
    pub(crate) scene_ubo_stride: u32,
    scene_pipeline_layout: vk::PipelineLayout,
    pipeline_fill: vk::Pipeline,
    pipeline_wireframe: vk::Pipeline,
    pipeline_vfx_alpha: vk::Pipeline,
    pipeline_vfx_additive: vk::Pipeline,
    pipeline_vfx_overlay_alpha: vk::Pipeline,
    pipeline_vfx_overlay_additive: vk::Pipeline,
    sky_pipeline_layout: vk::PipelineLayout,
    sky_pipeline: vk::Pipeline,
    mesh_cache: HashMap<String, GpuMesh>,
    pending_skin_meshes: HashSet<String>,
    pub skinning_mode: SkinningMode,
    auto_skinning: compute_skinning::AutoSkinning,
    compute_skinning: Option<compute_skinning::ComputeSkinningPipeline>,
    compute_skin_sources: Option<compute_skinning::SkinSourceCache>,
    compute_skinning_unavailable: bool,
    max_compute_skin_vertices: usize,
    last_compute_skinning: ComputeSkinningStats,
    pub last_compute_skinning_gpu_ms: Option<f64>,
    retired_compute_skins: Vec<(u64, Box<compute_skinning::ComputeSkinMesh>)>,
    pending_skin_slots: u8,
    pub scene_cache: RenderSceneCache,
    /// Mandato 22.01 Final Fase C: Zero-allocation frustum/distance/importance light culler (up to 4,096 lights).
    pub light_culler: crate::area_lights::LightCullingSystem,
    light_cull_inputs: Vec<crate::area_lights::CullLightInput>,
    pub gpu_driven_pass: Option<gpu_driven_pass::GpuDrivenVulkanPass>,
    /// When `true` and `gpu_driven_pass` is active, executes live GPU compute frustum cull + batched instanced multi-draw indirect.
    pub gpu_driven_indirect_enabled: bool,
    /// Adaptive render path mode (`Auto`, `TraditionalCpu`, `GpuDrivenInstanced`, Mandato 11D §10).
    pub render_path_mode: gpu_driven_pass::RenderPathMode,
    /// Whether `VK_LAYER_KHRONOS_validation` was actually activated at Vulkan instance creation (Mandato 11D §3).
    pub validation_layers_active: bool,
    /// Mandato 34 WS27: `VK_EXT_memory_budget` enabled at device creation (per-heap OS budget + process usage).
    pub memory_budget_ext_enabled: bool,
    /// Mandato 34 WS21: persistent raster HDRI IBL (GGX-prefiltered equirect + SH9).
    pub(crate) raster_env: env_ibl::RasterEnvironment,
    /// Mandato 34 WS21: provenance / statistics / sun extraction of the bound raster HDRI.
    pub raster_env_info: Option<crate::hdri_studio::HdriEnvironmentBakeReport>,
    pub last_render_graph_passes: Vec<String>,
    /// Topology cache key `(width, height, gpu_driven, prerendered_mode)` avoiding per-frame RenderGraph recompilation (Mandato 11C §5).
    pub(crate) cached_render_graph_key: Option<(u32, u32, bool, bool)>,
    pub render_graph_compilations: u64,
    pub upload_scheduler: AsyncUploadScheduler,
    pub staging_ring: async_upload::VulkanStagingRing,
    transfer_fence: vk::Fence,
    deferred_ui_textures: Vec<(u64, UiTexture)>,
    entity_lod_state: HashMap<engine_core::world::EntityId, usize>,
    mem_mgr: VulkanMemoryManager,
    pipeline_cache: vk::PipelineCache,
    timestamp_query_pool: vk::QueryPool,
    timestamp_period_ns: f32,
    pub last_gpu_frame_ms: f64,
    pub last_ui_gpu_ms: f64,
    pub profile_gpu_passes: bool,
    /// GPU milliseconds for setup/culling, shadows, sky, scene geometry and particles.
    pub last_shadow_atlas_status: &'static str,
    shadow_status_by_slot: [&'static str; MAX_FRAMES_IN_FLIGHT],
    pub last_raster_pass_ms: Option<[f64; 5]>,
    pub last_raster_resolve_ms: f64,
    pub last_fence_wait_ms: f64,
    pub last_acquire_wait_ms: f64,
    pub last_present_wait_ms: f64,
    pub last_frame_signature: crate::render_graph::FrameGraphExecutionSignature,
    /// Mandato 34 WS01/WS36: raw per-iteration GPU timestamps (ms) of the last offscreen raster benchmark.
    pub last_offscreen_gpu_samples_ms: Vec<f64>,
    /// Mandato 43 WS02: Temporal hysteresis state for 8 world-space dynamic GI bounce probes `(pos, rgb)`.
    pub(crate) dynamic_gi_probe_history: [([f32; 3], [f32; 3]); 32],
    /// Mandato 48 WS15: Non-RTX Cascaded / Multi-Volume DragonGI Irradiance Volume Fallback Controller.
    pub raster_dragon_gi: crate::dragon_gi::DragonGiController,
    pub(crate) raster_dgi_world_id: u64,
    /// Mandato 43 WS19: Hardware GPU milliseconds measured for RTX Hybrid / Hardware RT & XeSS dispatches.
    pub last_rtx_gpu_ms: f64,
    pub last_xess_gpu_ms: f64,
    #[cfg(all(windows, target_pointer_width = "64"))]
    pub(crate) xess_upscaler: Option<xess_probe::XessProductionUpscaler>,
    last_requested_extent: (u32, u32),
    frame_counter: u64,

    // PBR Albedo + Normal + Metallic/Roughness + Emissive fallback textures + GPU Skinning UBO
    pbr_albedo_image: vk::Image,
    pbr_albedo_memory: vk::DeviceMemory,
    pbr_albedo_view: vk::ImageView,
    pbr_albedo_sampler: vk::Sampler,
    pbr_samplers: HashMap<engine_core::material::MaterialSampler, vk::Sampler>,
    pbr_bc_formats: [bool; 4],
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
    pub(crate) skin_ubo_stride: u32,
    skin_uniform: crate::gpu_skinning::GpuSkinningUniform,
    pending_skin_uniform_slots: u8,
    pub post_process: crate::post_process::PostProcessSettings,

    // Per-Material GPU PBR Textures (material_name -> (image, memory, view, descriptor_set))
    material_textures: HashMap<
        String,
        (
            vk::Image,
            vk::DeviceMemory,
            vk::ImageView,
            vk::DescriptorSet,
        ),
    >,
    /// Mandato 33 WS27: Recycled material descriptor sets so infinite scene switches allocate zero extra pool slots.
    recycled_material_ds: Vec<vk::DescriptorSet>,
    extra_pbr_textures: Vec<(vk::Image, vk::DeviceMemory, vk::ImageView)>,
    managed_pbr_images: HashMap<(std::path::PathBuf, u8, u8), resource_manager::AllocatedImage>,

    // Pre-rendered background and depth-mask GPU pass.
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
    pre_plate_cache: HashMap<
        String,
        (
            vk::Image,
            vk::DeviceMemory,
            vk::ImageView,
            vk::DescriptorSet,
        ),
    >,
    pre_pipeline_layout: vk::PipelineLayout,
    pre_pipeline: vk::Pipeline,
    pub prerendered_mode: bool,

    // Dynamic per-frame Niagara additive mesh & dynamic GI lights
    pub vfx_additive_mesh: Option<MeshData>,
    pub vfx_dynamic_lights: Vec<crate::gi::PointLight>,

    // egui UI overlay pipeline
    ui_desc_layout: vk::DescriptorSetLayout,
    ui_desc_pool: vk::DescriptorPool,
    ui_sampler: vk::Sampler,
    ui_pipeline_layout: vk::PipelineLayout,
    ui_pipeline: vk::Pipeline,
    ui_textures: HashMap<egui::TextureId, UiTexture>,
    ui_scratch_vertices: Vec<UiVertex>,
    ui_scratch_indices: Vec<u32>,
    ui_scratch_draws: Vec<UiDraw>,

    pub settings: RenderSettings,
    pub gi: DynamicGiSystem,
    pub elapsed_time: f32,
}

impl VulkanRenderer {
    /// Reports why an optional raster resolve could not be initialized for this swapchain.
    pub fn raster_resolve_error(&self) -> Option<&str> {
        self.raster_resolve_error.as_deref()
    }

    /// Mandato 34 WS26: returns `(errors, warnings, perf_warnings)` captured by the live
    /// `VK_EXT_debug_utils` messenger when `VK_LAYER_KHRONOS_validation` is active.
    pub fn validation_counts(&self) -> Option<(u64, u64, u64)> {
        use std::sync::atomic::Ordering::Relaxed;
        self.validation_counters.as_ref().map(|c| {
            (
                c.errors.load(Relaxed),
                c.warnings.load(Relaxed),
                c.perf.load(Relaxed),
            )
        })
    }

    /// Mandato 34 WS27: Queries `VK_EXT_memory_budget` per-heap budget (what the OS lets this process use)
    /// and usage (what this process currently has resident). Returns `None` if the extension is unavailable.
    pub fn query_memory_budget(&self) -> Option<Vec<GpuHeapBudget>> {
        if !self.memory_budget_ext_enabled {
            return None;
        }
        unsafe {
            let mut budget = vk::PhysicalDeviceMemoryBudgetPropertiesEXT::default();
            let mut props2 = vk::PhysicalDeviceMemoryProperties2::default().push_next(&mut budget);
            self.instance
                .get_physical_device_memory_properties2(self.physical_device, &mut props2);
            let heaps = props2.memory_properties.memory_heaps;
            let count = props2.memory_properties.memory_heap_count as usize;
            Some(
                (0..count)
                    .map(|i| GpuHeapBudget {
                        heap_index: i as u32,
                        device_local: heaps[i].flags.contains(vk::MemoryHeapFlags::DEVICE_LOCAL),
                        size_bytes: heaps[i].size,
                        budget_bytes: budget.heap_budget[i],
                        usage_bytes: budget.heap_usage[i],
                    })
                    .collect(),
            )
        }
    }

    /// Sum of process usage over DEVICE_LOCAL heaps (MiB), from `VK_EXT_memory_budget`.
    pub fn device_local_usage_mib(&self) -> Option<f64> {
        self.query_memory_budget().map(|h| {
            h.iter()
                .filter(|x| x.device_local)
                .map(|x| x.usage_bytes as f64)
                .sum::<f64>()
                / (1024.0 * 1024.0)
        })
    }

    /// Mandato 34 WS27: computes the active [`VramBudgetProfile`] from the live `VK_EXT_memory_budget`
    /// DEVICE_LOCAL heap (falls back to `VkPhysicalDeviceMemoryProperties` heap size if extension absent).
    pub fn vram_budget_profile(&self) -> VramBudgetProfile {
        let budget_bytes = self
            .query_memory_budget()
            .map(|h| {
                h.iter()
                    .filter(|x| x.device_local)
                    .map(|x| x.budget_bytes)
                    .sum::<u64>()
            })
            .unwrap_or_else(|| unsafe {
                let props = self
                    .instance
                    .get_physical_device_memory_properties(self.physical_device);
                (0..props.memory_heap_count as usize)
                    .filter(|&i| {
                        props.memory_heaps[i]
                            .flags
                            .contains(vk::MemoryHeapFlags::DEVICE_LOCAL)
                    })
                    .map(|i| props.memory_heaps[i].size)
                    .sum()
            });
        VramBudgetProfile::from_device_local_bytes(budget_bytes)
    }

    pub fn raster_resolve_stats(&self) -> crate::view_mode::RasterResolveStats {
        self.raster_resolve
            .as_ref()
            .map(|r| r.stats)
            .unwrap_or_default()
    }

    unsafe fn create_headless_color_targets(
        instance: &ash::Instance,
        pd: vk::PhysicalDevice,
        device: &ash::Device,
        extent: vk::Extent2D,
        count: usize,
    ) -> Result<(
        vk::Format,
        Vec<vk::Image>,
        Vec<vk::DeviceMemory>,
        Vec<vk::ImageView>,
    )> {
        let format = vk::Format::R8G8B8A8_UNORM;
        let mut images = Vec::with_capacity(count);
        let mut memories = Vec::with_capacity(count);
        let mut views = Vec::with_capacity(count);
        for _ in 0..count {
            let img = device.create_image(
                &vk::ImageCreateInfo::default()
                    .image_type(vk::ImageType::TYPE_2D)
                    .format(format)
                    .extent(vk::Extent3D {
                        width: extent.width,
                        height: extent.height,
                        depth: 1,
                    })
                    .mip_levels(1)
                    .array_layers(1)
                    .samples(vk::SampleCountFlags::TYPE_1)
                    .tiling(vk::ImageTiling::OPTIMAL)
                    .usage(
                        vk::ImageUsageFlags::COLOR_ATTACHMENT
                            | vk::ImageUsageFlags::TRANSFER_SRC
                            | vk::ImageUsageFlags::SAMPLED,
                    )
                    .sharing_mode(vk::SharingMode::EXCLUSIVE)
                    .initial_layout(vk::ImageLayout::UNDEFINED),
                None,
            )?;
            let req = device.get_image_memory_requirements(img);
            let mem_type = find_memory_type(
                instance,
                pd,
                req.memory_type_bits,
                vk::MemoryPropertyFlags::DEVICE_LOCAL,
            )?;
            let mem = device.allocate_memory(
                &vk::MemoryAllocateInfo::default()
                    .allocation_size(req.size)
                    .memory_type_index(mem_type),
                None,
            )?;
            device.bind_image_memory(img, mem, 0)?;
            let view = device.create_image_view(
                &vk::ImageViewCreateInfo::default()
                    .image(img)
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
            images.push(img);
            memories.push(mem);
            views.push(view);
        }
        Ok((format, images, memories, views))
    }

    pub fn new<W: HasWindowHandle + HasDisplayHandle>(
        window: &W,
        width: u32,
        height: u32,
    ) -> Result<Self> {
        Self::new_with_pacing(
            window,
            width,
            height,
            engine_core::perf_budget::FramePacingConfig::default(),
        )
    }

    pub fn new_with_pacing<W: HasWindowHandle + HasDisplayHandle>(
        window: &W,
        width: u32,
        height: u32,
        frame_pacing: engine_core::perf_budget::FramePacingConfig,
    ) -> Result<Self> {
        let display_handle = window.display_handle()?.as_raw();
        let window_handle = window.window_handle()?.as_raw();
        Self::new_internal(Some((display_handle, window_handle)), width, height, frame_pacing)
    }

    /// Windowless Vulkan 1.3 offscreen renderer (zero `winit` window, zero `VkSurfaceKHR`, zero `VkSwapchainKHR`).
    pub fn new_headless(width: u32, height: u32) -> Result<Self> {
        Self::new_internal(
            None,
            width.max(1),
            height.max(1),
            engine_core::perf_budget::FramePacingConfig::default(),
        )
    }

    fn new_internal(
        window_handles: Option<(
            raw_window_handle::RawDisplayHandle,
            raw_window_handle::RawWindowHandle,
        )>,
        width: u32,
        height: u32,
        frame_pacing: engine_core::perf_budget::FramePacingConfig,
    ) -> Result<Self> {
        unsafe {
            let entry = ash::Entry::load().context("Failed to load vulkan-1.dll")?;
            let app_info = vk::ApplicationInfo::default()
                .application_name(c"Engine")
                .engine_name(c"Engine Vulkan 1.3")
                .api_version(vk::API_VERSION_1_3);

            let mut instance_exts: Vec<*const i8> = if let Some((display_handle, _)) = window_handles {
                ash_window::enumerate_required_extensions(display_handle)?.to_vec()
            } else {
                Vec::new()
            };

            // Optional Vulkan Validation Layers + Synchronization Validation when requested via RDE_VK_VALIDATION=1 (Mandato 11D §3)
            let want_validation = std::env::var("RDE_VK_VALIDATION")
                .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
                .unwrap_or(false);
            let mut enabled_layers: Vec<*const i8> = Vec::new();
            let mut validation_layers_active = false;
            if want_validation {
                let avail_layers = entry
                    .enumerate_instance_layer_properties()
                    .unwrap_or_default();
                let khronos_name = c"VK_LAYER_KHRONOS_validation";
                let has_khronos = avail_layers
                    .iter()
                    .any(|l| CStr::from_ptr(l.layer_name.as_ptr()) == khronos_name);
                if has_khronos {
                    enabled_layers.push(khronos_name.as_ptr());
                    validation_layers_active = true;
                    let avail_inst_exts = entry
                        .enumerate_instance_extension_properties(None)
                        .unwrap_or_default();
                    let has_debug_utils = avail_inst_exts.iter().any(|e| {
                        CStr::from_ptr(e.extension_name.as_ptr()) == ash::ext::debug_utils::NAME
                    });
                    if has_debug_utils
                        && !instance_exts.contains(&ash::ext::debug_utils::NAME.as_ptr())
                    {
                        instance_exts.push(ash::ext::debug_utils::NAME.as_ptr());
                    }
                } else {
                    eprintln!("[Vulkan][§3] RDE_VK_VALIDATION=1 requested, but VK_LAYER_KHRONOS_validation is NOT installed on this system.");
                }
            }

            let instance_info = vk::InstanceCreateInfo::default()
                .application_info(&app_info)
                .enabled_layer_names(&enabled_layers)
                .enabled_extension_names(&instance_exts);
            let instance = entry.create_instance(&instance_info, None)?;

            // Mandato 34 WS26: attach a real VK_EXT_debug_utils messenger when validation is active so every
            // error/warning/perf message is counted atomically and logged to stderr.
            let mut debug_utils_loader = None;
            let mut debug_messenger = vk::DebugUtilsMessengerEXT::null();
            let mut validation_counters: Option<Box<ValidationCounters>> = None;
            if validation_layers_active
                && instance_exts.contains(&ash::ext::debug_utils::NAME.as_ptr())
            {
                let mut counters = Box::new(ValidationCounters::default());
                let user_data =
                    (&mut *counters as *mut ValidationCounters).cast::<std::ffi::c_void>();
                let loader = ash::ext::debug_utils::Instance::new(&entry, &instance);
                let create_info = vk::DebugUtilsMessengerCreateInfoEXT::default()
                    .message_severity(
                        vk::DebugUtilsMessageSeverityFlagsEXT::ERROR
                            | vk::DebugUtilsMessageSeverityFlagsEXT::WARNING,
                    )
                    .message_type(
                        vk::DebugUtilsMessageTypeFlagsEXT::GENERAL
                            | vk::DebugUtilsMessageTypeFlagsEXT::VALIDATION
                            | vk::DebugUtilsMessageTypeFlagsEXT::PERFORMANCE,
                    )
                    .pfn_user_callback(Some(vulkan_debug_utils_callback))
                    .user_data(user_data);
                if let Ok(m) = loader.create_debug_utils_messenger(&create_info, None) {
                    debug_utils_loader = Some(loader);
                    debug_messenger = m;
                    validation_counters = Some(counters);
                }
            }

            let (surface_loader, surface) = if let Some((display_handle, window_handle)) = window_handles {
                let sl = ash::khr::surface::Instance::new(&entry, &instance);
                let s = ash_window::create_surface(&entry, &instance, display_handle, window_handle, None)?;
                (Some(sl), s)
            } else {
                (None, vk::SurfaceKHR::null())
            };

            // Pick best GPU (prefer discrete GPU such as NVIDIA RTX)
            let pdevices = instance.enumerate_physical_devices()?;
            let mut chosen = None;
            for pd in pdevices {
                let props = instance.get_physical_device_properties(pd);
                let qfamilies = instance.get_physical_device_queue_family_properties(pd);
                for (idx, qf) in qfamilies.iter().enumerate() {
                    let supports_gfx = qf.queue_flags.contains(vk::QueueFlags::GRAPHICS);
                    let supports_present = if let Some(ref sl) = surface_loader {
                        sl.get_physical_device_surface_support(pd, idx as u32, surface)?
                    } else {
                        qf.queue_flags.contains(vk::QueueFlags::COMPUTE)
                    };
                    if supports_gfx && supports_present {
                        let score = if props.device_type == vk::PhysicalDeviceType::DISCRETE_GPU {
                            2
                        } else {
                            1
                        };
                        let name = CStr::from_ptr(props.device_name.as_ptr())
                            .to_string_lossy()
                            .into_owned();
                        if chosen
                            .as_ref()
                            .map(|(s, _, _, _)| score > *s)
                            .unwrap_or(true)
                        {
                            chosen = Some((score, pd, idx as u32, name));
                        }
                    }
                }
            }
            let (_, physical_device, queue_family_index, gpu_name) = chosen.ok_or_else(|| {
                anyhow::anyhow!("No Vulkan GPU with graphics+present support found")
            })?;

            let priorities = [1.0_f32];
            let queue_info = [vk::DeviceQueueCreateInfo::default()
                .queue_family_index(queue_family_index)
                .queue_priorities(&priorities)];
            let available_exts = instance
                .enumerate_device_extension_properties(physical_device)
                .unwrap_or_default();
            let has_ext = |target: &CStr| {
                available_exts
                    .iter()
                    .any(|e| CStr::from_ptr(e.extension_name.as_ptr()) == target)
            };
            let rt_exts_present = has_ext(ash::khr::acceleration_structure::NAME)
                && has_ext(ash::khr::deferred_host_operations::NAME)
                && has_ext(ash::khr::ray_query::NAME);
            let mut q_vk12 = vk::PhysicalDeviceVulkan12Features::default();
            let mut q_as = vk::PhysicalDeviceAccelerationStructureFeaturesKHR::default();
            let mut q_rq = vk::PhysicalDeviceRayQueryFeaturesKHR::default();
            let mut q_feats2 = vk::PhysicalDeviceFeatures2::default()
                .push_next(&mut q_vk12)
                .push_next(&mut q_as)
                .push_next(&mut q_rq);
            if rt_exts_present {
                instance.get_physical_device_features2(physical_device, &mut q_feats2);
            }
            let rt_hw_enabled = rt_exts_present
                && q_vk12.buffer_device_address == vk::TRUE
                && q_vk12.descriptor_indexing == vk::TRUE
                && q_vk12.shader_sampled_image_array_non_uniform_indexing == vk::TRUE
                && q_as.acceleration_structure == vk::TRUE
                && q_rq.ray_query == vk::TRUE
                && instance
                    .get_physical_device_properties(physical_device)
                    .limits
                    .max_per_stage_descriptor_sampled_images
                    >= rtx_production::RT_TEXTURE_DESCRIPTOR_COUNT
                && instance
                    .get_physical_device_properties(physical_device)
                    .limits
                    .max_descriptor_set_sampled_images
                    >= rtx_production::RT_TEXTURE_DESCRIPTOR_COUNT;

            let mut device_exts: Vec<*const i8> = if surface_loader.is_some() {
                vec![ash::khr::swapchain::NAME.as_ptr()]
            } else {
                Vec::new()
            };
            // Mandato 34 WS27: real OS-reported VRAM budget/usage instead of internal byte counters only.
            let memory_budget_ext_enabled = has_ext(ash::ext::memory_budget::NAME);
            if memory_budget_ext_enabled {
                device_exts.push(ash::ext::memory_budget::NAME.as_ptr());
            }
            if rt_hw_enabled {
                device_exts.push(ash::khr::acceleration_structure::NAME.as_ptr());
                device_exts.push(ash::khr::deferred_host_operations::NAME.as_ptr());
                device_exts.push(ash::khr::ray_query::NAME.as_ptr());
            }
            let supported_feats = instance.get_physical_device_features(physical_device);
            let aniso_ok = supported_feats.sampler_anisotropy == vk::TRUE;
            let bc_textures = supported_feats.texture_compression_bc == vk::TRUE;
            let pbr_bc_features = vk::FormatFeatureFlags::SAMPLED_IMAGE
                | vk::FormatFeatureFlags::SAMPLED_IMAGE_FILTER_LINEAR
                | vk::FormatFeatureFlags::TRANSFER_DST;
            let pbr_bc_formats = [
                vk::Format::BC1_RGBA_UNORM_BLOCK,
                vk::Format::BC5_UNORM_BLOCK,
                vk::Format::UNDEFINED, // Metallic/roughness uses RGBA8 to preserve both data channels.
                vk::Format::BC1_RGBA_SRGB_BLOCK,
            ]
            .map(|format| {
                bc_textures
                    && format != vk::Format::UNDEFINED
                    && instance
                        .get_physical_device_format_properties(physical_device, format)
                        .optimal_tiling_features
                        .contains(pbr_bc_features)
            });
            let mdi_ok = supported_feats.multi_draw_indirect == vk::TRUE;
            let first_inst_ok = supported_feats.draw_indirect_first_instance == vk::TRUE;
            // Mandato 43 WS06: Enable Intel XeSS-SR 2.0.2 Vulkan 1.3 device features automatically when supported by hardware.
            let mut mutable = vk::PhysicalDeviceMutableDescriptorTypeFeaturesEXT::default();
            let mut en_vk13 = vk::PhysicalDeviceVulkan13Features::default();
            let mut xess_capable = false;
            if cfg!(all(windows,target_pointer_width="64"))
                && rt_hw_enabled && has_ext(ash::ext::mutable_descriptor_type::NAME) {
                let mut query=vk::PhysicalDeviceFeatures2::default().push_next(&mut mutable).push_next(&mut en_vk13);
                instance.get_physical_device_features2(physical_device,&mut query);
                xess_capable=mutable.mutable_descriptor_type==vk::TRUE && en_vk13.shader_integer_dot_product==vk::TRUE
                    && q_vk12.shader_int8==vk::TRUE && q_vk12.scalar_block_layout==vk::TRUE
                    && supported_feats.shader_storage_image_write_without_format==vk::TRUE;
                if xess_capable {
                    device_exts.push(ash::ext::mutable_descriptor_type::NAME.as_ptr());
                    en_vk13=vk::PhysicalDeviceVulkan13Features::default().shader_integer_dot_product(true);
                    mutable=vk::PhysicalDeviceMutableDescriptorTypeFeaturesEXT::default().mutable_descriptor_type(true);
                }
            }
            let features = vk::PhysicalDeviceFeatures::default()
                .independent_blend(supported_feats.independent_blend == vk::TRUE)
                .shader_storage_image_write_without_format(xess_capable)
                .fill_mode_non_solid(true)
                .sampler_anisotropy(aniso_ok)
                .texture_compression_bc(bc_textures)
                .multi_draw_indirect(mdi_ok)
                .draw_indirect_first_instance(first_inst_ok);
            let mut en_vk12 = vk::PhysicalDeviceVulkan12Features::default()
                .shader_int8(xess_capable).scalar_block_layout(xess_capable)
                .buffer_device_address(true)
                .descriptor_indexing(true)
                .shader_sampled_image_array_non_uniform_indexing(true);
            let mut en_as = vk::PhysicalDeviceAccelerationStructureFeaturesKHR::default()
                .acceleration_structure(true);
            let mut en_rq = vk::PhysicalDeviceRayQueryFeaturesKHR::default().ray_query(true);
            let mut device_info = vk::DeviceCreateInfo::default()
                .queue_create_infos(&queue_info)
                .enabled_extension_names(&device_exts)
                .enabled_features(&features);
            if rt_hw_enabled {
                device_info = device_info
                    .push_next(&mut en_vk12)
                    .push_next(&mut en_as)
                    .push_next(&mut en_rq);
            }
            if xess_capable {
                device_info = device_info.push_next(&mut mutable).push_next(&mut en_vk13);
            }
            let device = instance.create_device(physical_device, &device_info, None)?;
            let graphics_queue = device.get_device_queue(queue_family_index, 0);

            let (
                supported_present_modes,
                active_present_mode,
                present_mode_limitation,
                swapchain_loader,
                swapchain,
                swapchain_format,
                extent,
                swapchain_images,
                headless_offscreen_memories,
                swapchain_views,
            ) = if let Some(ref sl) = surface_loader {
                let modes = query_supported_present_modes(sl, physical_device, surface)?;
                let (active, lim) = select_present_mode(&modes, &frame_pacing);
                if let Some(ref note) = lim {
                    eprintln!("[Vulkan][P1] {}", note);
                }
                let scl = ash::khr::swapchain::Device::new(&instance, &device);
                let (sc, fmt, ext, imgs, views) = create_swapchain(
                    sl,
                    &scl,
                    physical_device,
                    &device,
                    surface,
                    width.max(1),
                    height.max(1),
                    active,
                )?;
                (modes, active, lim, Some(scl), sc, fmt, ext, imgs, Vec::new(), views)
            } else {
                let ext = vk::Extent2D {
                    width: width.max(1),
                    height: height.max(1),
                };
                let (fmt, imgs, mems, views) = Self::create_headless_color_targets(
                    &instance,
                    physical_device,
                    &device,
                    ext,
                    MAX_FRAMES_IN_FLIGHT,
                )?;
                (
                    vec![vk::PresentModeKHR::FIFO],
                    vk::PresentModeKHR::FIFO,
                    None,
                    None,
                    vk::SwapchainKHR::null(),
                    fmt,
                    ext,
                    imgs,
                    mems,
                    views,
                )
            };

            let (depth_image, depth_memory, depth_view) =
                create_depth_resources(&instance, physical_device, &device, extent)?;

            let render_pass = create_render_pass(&device, swapchain_format)?;
            let ui_overlay_render_pass = create_ui_overlay_render_pass(&device, swapchain_format)?;
            let framebuffers =
                create_framebuffers(&device, render_pass, &swapchain_views, depth_view, extent)?;

            let pool_info = vk::CommandPoolCreateInfo::default()
                .queue_family_index(queue_family_index)
                .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER);
            let command_pool = device.create_command_pool(&pool_info, None)?;
            let cmd_alloc = vk::CommandBufferAllocateInfo::default()
                .command_pool(command_pool)
                .level(vk::CommandBufferLevel::PRIMARY)
                .command_buffer_count(MAX_FRAMES_IN_FLIGHT as u32);
            let command_buffers = device.allocate_command_buffers(&cmd_alloc)?;

            let sem_info = vk::SemaphoreCreateInfo::default();
            let fence_info = vk::FenceCreateInfo::default().flags(vk::FenceCreateFlags::SIGNALED);
            let mut frames = Vec::with_capacity(MAX_FRAMES_IN_FLIGHT);
            for i in 0..MAX_FRAMES_IN_FLIGHT {
                frames.push(FrameContext {
                    command_buffer: command_buffers[i],
                    image_available: device.create_semaphore(&sem_info, None)?,
                    in_flight: device.create_fence(&fence_info, None)?,
                    particle_vb: GrowableGpuBuffer::new(vk::BufferUsageFlags::VERTEX_BUFFER),
                    particle_ib: GrowableGpuBuffer::new(vk::BufferUsageFlags::INDEX_BUFFER),
                    particle_add_vb: GrowableGpuBuffer::new(vk::BufferUsageFlags::VERTEX_BUFFER),
                    particle_add_ib: GrowableGpuBuffer::new(vk::BufferUsageFlags::INDEX_BUFFER),
                    ui_vb: GrowableGpuBuffer::new(vk::BufferUsageFlags::VERTEX_BUFFER),
                    ui_ib: GrowableGpuBuffer::new(vk::BufferUsageFlags::INDEX_BUFFER),
                    ui_vertex_shadow: Vec::new(),
                    ui_index_shadow: Vec::new(),
                    ui_geometry_revision: None,
                    query_base: (i as u32) * FRAME_TIMESTAMP_COUNT,
                    submission_frame: 0,
                    compute_skinning_dispatched: false,
                    screenshot: None,
                });
            }
            let transfer_fence = device.create_fence(&vk::FenceCreateInfo::default(), None)?;
            let staging_ring = async_upload::VulkanStagingRing::new(
                &instance,
                physical_device,
                &device,
                command_pool,
            )?;
            let mut render_finished_sems = Vec::with_capacity(swapchain_images.len());
            for _ in 0..swapchain_images.len() {
                render_finished_sems.push(device.create_semaphore(&sem_info, None)?);
            }
            let images_in_flight = vec![vk::Fence::null(); swapchain_images.len()];
            let active_frames_in_flight = frame_pacing.clamped_frames_in_flight();

            // Load the persistent Vulkan pipeline cache before creating pipelines.
            let pd_props = instance.get_physical_device_properties(physical_device);
            let graphics_supports_compute = instance
                .get_physical_device_queue_family_properties(physical_device)
                [queue_family_index as usize]
                .queue_flags
                .contains(vk::QueueFlags::COMPUTE);
            let max_compute_skin_vertices = if graphics_supports_compute {
                (pd_props.limits.max_storage_buffer_range as usize
                    / std::mem::size_of::<engine_core::mesh::Vertex>())
                .min(pd_props.limits.max_compute_work_group_count[0] as usize * 64)
            } else {
                0
            };
            let cache_path =
                engine_core::storage::derived_data_cache_dir().join("vk_pipeline_cache.bin");
            let cache_bytes = std::fs::read(cache_path)
                .ok()
                .filter(|bytes| pipeline_cache_header_matches(bytes, &pd_props))
                .unwrap_or_default();
            let pipeline_cache = device.create_pipeline_cache(
                &vk::PipelineCacheCreateInfo::default().initial_data(&cache_bytes),
                None,
            )?;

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
                &instance,
                physical_device,
                &device,
                command_pool,
                graphics_queue,
                1,
                1,
                &[128, 128, 255, 255],
            )?;
            let (pbr_mr_image, pbr_mr_memory, pbr_mr_view) = create_rgba_texture(
                &instance,
                physical_device,
                &device,
                command_pool,
                graphics_queue,
                1,
                1,
                &[255, 255, 255, 255],
            )?;
            let (pbr_emissive_image, pbr_emissive_memory, pbr_emissive_view) = create_rgba_texture(
                &instance,
                physical_device,
                &device,
                command_pool,
                graphics_queue,
                1,
                1,
                &[255, 255, 255, 255],
            )?;
            let min_ubo_align = pd_props.limits.min_uniform_buffer_offset_alignment.max(16);
            let scene_ubo_stride =
                align_up_u64(std::mem::size_of::<SceneUniforms>() as u64, min_ubo_align) as u32;
            let skin_ubo_stride = align_up_u64(
                std::mem::size_of::<crate::gpu_skinning::GpuSkinningUniform>() as u64,
                min_ubo_align,
            ) as u32;

            let skin_ubo = create_buffer(
                &instance,
                physical_device,
                &device,
                (skin_ubo_stride as vk::DeviceSize) * (MAX_FRAMES_IN_FLIGHT as vk::DeviceSize),
                vk::BufferUsageFlags::UNIFORM_BUFFER,
            )?;
            let identity_skin = crate::gpu_skinning::GpuSkinningUniform::identity();
            for slot in 0..MAX_FRAMES_IN_FLIGHT {
                upload_to_buffer_offset(
                    &device,
                    &skin_ubo,
                    (slot as vk::DeviceSize) * (skin_ubo_stride as vk::DeviceSize),
                    bytemuck::bytes_of(&identity_skin),
                )?;
            }

            // Scene descriptor (0=Dynamic Scene UBO, 1=shadow, 2=shadow_samp, 3=albedo, 4=samp, 5=normal, 6=mr, 7=emissive, 8=Dynamic Skin UBO, 9=normal samp, 10=mr samp, 11=emissive samp)
            let scene_bindings = [
                vk::DescriptorSetLayoutBinding::default()
                    .binding(0)
                    .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER_DYNAMIC)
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
                    .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER_DYNAMIC)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::VERTEX),
                vk::DescriptorSetLayoutBinding::default()
                    .binding(9)
                    .descriptor_type(vk::DescriptorType::SAMPLER)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::FRAGMENT),
                vk::DescriptorSetLayoutBinding::default()
                    .binding(10)
                    .descriptor_type(vk::DescriptorType::SAMPLER)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::FRAGMENT),
                vk::DescriptorSetLayoutBinding::default()
                    .binding(11)
                    .descriptor_type(vk::DescriptorType::SAMPLER)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::FRAGMENT),
                // Mandato 34 WS21: 12 = raster HDRI env (GGX pyramid), 13 = env sampler
                vk::DescriptorSetLayoutBinding::default()
                    .binding(12)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::FRAGMENT),
                vk::DescriptorSetLayoutBinding::default()
                    .binding(13)
                    .descriptor_type(vk::DescriptorType::SAMPLER)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::FRAGMENT),
            ];
            let scene_desc_layout = device.create_descriptor_set_layout(
                &vk::DescriptorSetLayoutCreateInfo::default().bindings(&scene_bindings),
                None,
            )?;
            // Directional Shadow Map (2048x2048)
            let (
                shadow_image,
                shadow_memory,
                shadow_view,
                shadow_sampler,
                shadow_render_pass,
                shadow_retained_render_pass,
                shadow_framebuffer,
                shadow_pipeline_layout,
                shadow_pipeline,
                shadow_masked_pipeline,
            ) = create_shadow_resources(
                &instance,
                physical_device,
                &device,
                pipeline_cache,
                scene_desc_layout,
            )?;

            let scene_pool_sizes = [
                vk::DescriptorPoolSize::default()
                    .ty(vk::DescriptorType::UNIFORM_BUFFER_DYNAMIC)
                    .descriptor_count(1024),
                vk::DescriptorPoolSize::default()
                    .ty(vk::DescriptorType::SAMPLED_IMAGE)
                    .descriptor_count(4096),
                vk::DescriptorPoolSize::default()
                    .ty(vk::DescriptorType::SAMPLER)
                    .descriptor_count(4096),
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
                (scene_ubo_stride as vk::DeviceSize) * (MAX_FRAMES_IN_FLIGHT as vk::DeviceSize),
                vk::BufferUsageFlags::UNIFORM_BUFFER,
            )?;
            let mut mem_mgr =
                VulkanMemoryManager::new(&instance, &device, physical_device, rt_hw_enabled)?;
            let raster_env = env_ibl::RasterEnvironment::new(
                &device,
                command_pool,
                graphics_queue,
                &mut mem_mgr,
            )?;
            let env_img_info = [vk::DescriptorImageInfo::default()
                .image_view(raster_env.view())
                .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
            let env_samp_info = [vk::DescriptorImageInfo::default().sampler(raster_env.sampler)];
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
                .range(
                    std::mem::size_of::<crate::gpu_skinning::GpuSkinningUniform>()
                        as vk::DeviceSize,
                )];
            device.update_descriptor_sets(
                &[
                    vk::WriteDescriptorSet::default()
                        .dst_set(scene_desc_set)
                        .dst_binding(0)
                        .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER_DYNAMIC)
                        .buffer_info(&ubo_info),
                    vk::WriteDescriptorSet::default()
                        .dst_set(scene_desc_set)
                        .dst_binding(1)
                        .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                        .image_info(&shadow_img_info),
                    vk::WriteDescriptorSet::default()
                        .dst_set(scene_desc_set)
                        .dst_binding(2)
                        .descriptor_type(vk::DescriptorType::SAMPLER)
                        .image_info(&shadow_samp_info),
                    vk::WriteDescriptorSet::default()
                        .dst_set(scene_desc_set)
                        .dst_binding(3)
                        .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                        .image_info(&albedo_img_info),
                    vk::WriteDescriptorSet::default()
                        .dst_set(scene_desc_set)
                        .dst_binding(4)
                        .descriptor_type(vk::DescriptorType::SAMPLER)
                        .image_info(&albedo_samp_info),
                    vk::WriteDescriptorSet::default()
                        .dst_set(scene_desc_set)
                        .dst_binding(5)
                        .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                        .image_info(&normal_img_info),
                    vk::WriteDescriptorSet::default()
                        .dst_set(scene_desc_set)
                        .dst_binding(6)
                        .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                        .image_info(&mr_img_info),
                    vk::WriteDescriptorSet::default()
                        .dst_set(scene_desc_set)
                        .dst_binding(7)
                        .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                        .image_info(&emissive_img_info),
                    vk::WriteDescriptorSet::default()
                        .dst_set(scene_desc_set)
                        .dst_binding(8)
                        .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER_DYNAMIC)
                        .buffer_info(&skin_ubo_info),
                    vk::WriteDescriptorSet::default()
                        .dst_set(scene_desc_set)
                        .dst_binding(9)
                        .descriptor_type(vk::DescriptorType::SAMPLER)
                        .image_info(&albedo_samp_info),
                    vk::WriteDescriptorSet::default()
                        .dst_set(scene_desc_set)
                        .dst_binding(10)
                        .descriptor_type(vk::DescriptorType::SAMPLER)
                        .image_info(&albedo_samp_info),
                    vk::WriteDescriptorSet::default()
                        .dst_set(scene_desc_set)
                        .dst_binding(11)
                        .descriptor_type(vk::DescriptorType::SAMPLER)
                        .image_info(&albedo_samp_info),
                    vk::WriteDescriptorSet::default()
                        .dst_set(scene_desc_set)
                        .dst_binding(12)
                        .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                        .image_info(&env_img_info),
                    vk::WriteDescriptorSet::default()
                        .dst_set(scene_desc_set)
                        .dst_binding(13)
                        .descriptor_type(vk::DescriptorType::SAMPLER)
                        .image_info(&env_samp_info),
                ],
                &[],
            );

            // Pre-rendered background and depth-mask GPU resources.
            let (pre_bg_px, pre_depth_px) = generate_demo_prerendered_mansion_plates(256, 256);
            let (pre_bg_image, pre_bg_memory, pre_bg_view) = create_rgba_texture(
                &instance,
                physical_device,
                &device,
                command_pool,
                graphics_queue,
                256,
                256,
                &pre_bg_px,
            )?;
            let (pre_depth_image, pre_depth_memory, pre_depth_view) = create_rgba_texture(
                &instance,
                physical_device,
                &device,
                command_pool,
                graphics_queue,
                256,
                256,
                &pre_depth_px,
            )?;
            let far_depth_px = vec![255u8; 4 * 4 * 4];
            let (pre_far_depth_image, pre_far_depth_memory, pre_far_depth_view) =
                create_rgba_texture(
                    &instance,
                    physical_device,
                    &device,
                    command_pool,
                    graphics_queue,
                    4,
                    4,
                    &far_depth_px,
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
                vk::DescriptorPoolSize::default()
                    .ty(vk::DescriptorType::SAMPLED_IMAGE)
                    .descriptor_count(64),
                vk::DescriptorPoolSize::default()
                    .ty(vk::DescriptorType::SAMPLER)
                    .descriptor_count(32),
            ];
            let pre_desc_pool = device.create_descriptor_pool(
                &vk::DescriptorPoolCreateInfo::default()
                    .max_sets(32)
                    .pool_sizes(&pre_pool_sizes),
                None,
            )?;
            let pre_desc_set = device.allocate_descriptor_sets(
                &vk::DescriptorSetAllocateInfo::default()
                    .descriptor_pool(pre_desc_pool)
                    .set_layouts(&[pre_desc_layout]),
            )?[0];
            let pre_bg_info = [vk::DescriptorImageInfo::default()
                .image_view(pre_bg_view)
                .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
            let pre_depth_info = [vk::DescriptorImageInfo::default()
                .image_view(pre_depth_view)
                .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
            device.update_descriptor_sets(
                &[
                    vk::WriteDescriptorSet::default()
                        .dst_set(pre_desc_set)
                        .dst_binding(0)
                        .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                        .image_info(&pre_bg_info),
                    vk::WriteDescriptorSet::default()
                        .dst_set(pre_desc_set)
                        .dst_binding(1)
                        .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                        .image_info(&pre_depth_info),
                    vk::WriteDescriptorSet::default()
                        .dst_set(pre_desc_set)
                        .dst_binding(2)
                        .descriptor_type(vk::DescriptorType::SAMPLER)
                        .image_info(&albedo_samp_info),
                ],
                &[],
            );
            let (pre_pipeline_layout, pre_pipeline) =
                create_prerendered_pipeline(&device, render_pass, pre_desc_layout, pipeline_cache)?;

            let gpu_driven_pass = match gpu_driven_pass::GpuDrivenVulkanPass::new(
                &instance,
                physical_device,
                &device,
                pipeline_cache,
            ) {
                Ok(pass) => Some(pass),
                Err(e) => {
                    eprintln!(
                        "[Vulkan][§1] GPU-driven compute pass fallback to traditional: {}",
                        e
                    );
                    None
                }
            };
            let (
                scene_pipeline_layout,
                pipeline_fill,
                pipeline_wireframe,
                pipeline_vfx_alpha,
                pipeline_vfx_additive,
            ) = create_scene_pipelines(
                &device,
                render_pass,
                scene_desc_layout,
                gpu_driven_pass.as_ref().map(|p| p.graphics_desc_layout),
                pipeline_cache, false,
            )?;
            let (pipeline_vfx_overlay_alpha, pipeline_vfx_overlay_additive) =
                crate::vulkan_helpers::create_vfx_overlay_pipelines(
                    &device,
                    ui_overlay_render_pass,
                    scene_pipeline_layout,
                    pipeline_cache,
                )?;
            let (sky_pipeline_layout, sky_pipeline) =
                create_sky_pipeline(&device, render_pass, scene_desc_layout, pipeline_cache, false)?;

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

            // Hardware GPU Timestamp Query Pool (3 queries per FrameContext slot: 0=frame start, 1=UI start, 2=frame end)
            let timestamp_period_ns = pd_props.limits.timestamp_period;
            let timestamp_query_pool = device.create_query_pool(
                &vk::QueryPoolCreateInfo::default()
                    .query_type(vk::QueryType::TIMESTAMP)
                    .query_count(MAX_FRAMES_IN_FLIGHT as u32 * FRAME_TIMESTAMP_COUNT),
                None,
            )?;

            Ok(Self {
                _entry: entry,
                instance,
                debug_utils_loader,
                debug_messenger,
                validation_counters,
                surface_loader,
                surface,
                physical_device,
                gpu_name,
                rt_hw_enabled,
                xess_capable,
                rtx_force_blas_rebuild: std::env::var_os("RDE_RTX_FORCE_BLAS_REBUILD")
                    .is_some_and(|value| value == "1"),
                rtx_dynamic_geometry: rt_hw_enabled
                    && std::env::var_os("RDE_RTX_DYNAMIC_GEOMETRY")
                        .is_some_and(|value| value == "1"),
                pending_rt_environment: None,
                prod_rtx: None,
                last_dragon_geometry: Default::default(),
                dragon_geometry_enabled: std::env::var_os("RDE_DRAGON_GEOMETRY")
                    .is_none_or(|v| v != "0"),
                viewport_rtx_fallback: None,
                device,
                graphics_queue,
                _queue_family_index: queue_family_index,
                swapchain_loader,
                swapchain,
                swapchain_format,
                extent,
                swapchain_images,
                swapchain_views,
                headless_offscreen_memories,
                supported_present_modes,
                active_present_mode,
                present_mode_limitation,
                frame_pacing,
                screenshot_requests: std::collections::VecDeque::new(),
                depth_image,
                depth_memory,
                depth_view,
                render_pass,
                ui_overlay_render_pass,
                raster_resolve: None,
                raster_resolve_error: None,
                live_compute_passes: None,
                clustered_lighting_pass: None,
                raster_adaptation: Default::default(),
                raster_dragon_gi: crate::dragon_gi::DragonGiController::new(),
                raster_dgi_world_id: 0,
                raster_internal_extent: extent,
                framebuffers,
                command_pool,
                frames,
                active_frames_in_flight,
                current_frame: 0,
                render_finished_sems,
                images_in_flight,
                frame_recovery_required: false,
                surface_minimized: false,
                shadow_image,
                shadow_memory,
                shadow_view,
                shadow_sampler,
                shadow_render_pass,
                shadow_retained_render_pass,
                shadow_framebuffer,
                shadow_pipeline_layout,
                shadow_pipeline,
                shadow_masked_pipeline,
                paged_sun_enabled: std::env::var_os("RDE_VSM").is_some(),
                sun_pages: sun_pages::SunPages::default(),
                shadow_cache: crate::shadow_cache::ShadowAtlasCache::default(),
                scene_desc_layout,
                scene_desc_pool,
                scene_desc_set,
                scene_ubo,
                scene_ubo_stride,
                scene_pipeline_layout,
                pipeline_fill,
                pipeline_wireframe,
                pipeline_vfx_alpha,
                pipeline_vfx_additive,
                pipeline_vfx_overlay_alpha,
                pipeline_vfx_overlay_additive,
                sky_pipeline_layout,
                sky_pipeline,
                mesh_cache: HashMap::new(),
                pending_skin_meshes: HashSet::new(),
                skinning_mode: SkinningMode::from_environment(),
                auto_skinning: Default::default(),
                compute_skinning: None,
                compute_skin_sources: std::env::var_os("RDE_SKIN_SOURCE_SHARING")
                    .is_some_and(|value| value == "1")
                    .then(compute_skinning::SkinSourceCache::default),
                compute_skinning_unavailable: !graphics_supports_compute,
                max_compute_skin_vertices,
                last_compute_skinning: ComputeSkinningStats::default(),
                last_compute_skinning_gpu_ms: None,
                retired_compute_skins: Vec::new(),
                pending_skin_slots: 0,
                scene_cache: RenderSceneCache::default(),
                light_culler: crate::area_lights::LightCullingSystem::default(),
                light_cull_inputs: Vec::new(),
                gpu_driven_pass,
                gpu_driven_indirect_enabled: true,
                render_path_mode: gpu_driven_pass::RenderPathMode::Auto,
                validation_layers_active,
                memory_budget_ext_enabled,
                raster_env,
                raster_env_info: None,
                last_render_graph_passes: Vec::new(),
                cached_render_graph_key: None,
                render_graph_compilations: 0,
                upload_scheduler: AsyncUploadScheduler::default(),
                staging_ring,
                transfer_fence,
                deferred_ui_textures: Vec::new(),
                entity_lod_state: HashMap::new(),
                mem_mgr,
                pipeline_cache,
                timestamp_query_pool,
                timestamp_period_ns,
                last_gpu_frame_ms: 0.0,
                last_ui_gpu_ms: 0.0,
                profile_gpu_passes: std::env::var("RDE_PROFILE_GPU_PASSES").as_deref() == Ok("1"),
                last_raster_pass_ms: None,
                last_shadow_atlas_status: "NOT_APPLICABLE",
                shadow_status_by_slot: ["NOT_APPLICABLE"; MAX_FRAMES_IN_FLIGHT],
                last_raster_resolve_ms: 0.0,
                last_fence_wait_ms: 0.0,
                last_acquire_wait_ms: 0.0,
                last_present_wait_ms: 0.0,
                last_frame_signature: crate::render_graph::FrameGraphExecutionSignature::default(),
                last_offscreen_gpu_samples_ms: Vec::new(),
                dynamic_gi_probe_history: [([0.0; 3], [0.0; 3]); 32],
                last_rtx_gpu_ms: 0.0,
                last_xess_gpu_ms: 0.0,
                #[cfg(all(windows, target_pointer_width = "64"))]
                xess_upscaler: None,
                last_requested_extent: (extent.width, extent.height),
                frame_counter: 0,
                pbr_albedo_image,
                pbr_albedo_memory,
                pbr_albedo_view,
                pbr_albedo_sampler,
                pbr_samplers: HashMap::new(),
                pbr_bc_formats,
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
                skin_ubo_stride,
                skin_uniform: identity_skin,
                pending_skin_uniform_slots: 0,
                post_process: crate::post_process::PostProcessSettings::default(),
                material_textures: HashMap::new(),
                recycled_material_ds: Vec::new(),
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
                vfx_additive_mesh: None,
                vfx_dynamic_lights: Vec::new(),
                ui_desc_layout,
                ui_desc_pool,
                ui_sampler,
                ui_pipeline_layout,
                ui_pipeline,
                ui_textures: HashMap::new(),
                ui_scratch_vertices: Vec::new(),
                ui_scratch_indices: Vec::new(),
                ui_scratch_draws: Vec::new(),
                settings: RenderSettings::default(),
                gi: DynamicGiSystem::new(),
                elapsed_time: 0.0,
            })
        }
    }

    pub fn vram_stats(&self) -> GpuMemoryStats {
        self.mem_mgr.stats()
    }

    /// Loads or reuses a high-resolution
    /// 2D pre-rendered color plate + optional grayscale Z-depth occlusion mask.
    pub fn load_prerendered_plate(
        &mut self,
        color_path: &std::path::Path,
        depth_path: Option<&std::path::Path>,
    ) -> Result<()> {
        let cache_key = format!(
            "{}|{}",
            color_path.display(),
            depth_path
                .map(|p| p.display().to_string())
                .unwrap_or_default()
        );
        if let Some((_, _, _, ds)) = self.pre_plate_cache.get(&cache_key) {
            self.pre_desc_set = *ds;
            return Ok(());
        }

        let img = image::open(color_path)
            .map_err(|e| {
                anyhow::anyhow!(
                    "Failed loading pre-rendered plate {}: {}",
                    color_path.display(),
                    e
                )
            })?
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
            self.pre_plate_cache
                .insert(cache_key, (bg_img, bg_mem, bg_view, ds));
            self.pre_desc_set = ds;
        }
        Ok(())
    }

    pub fn present_mode_label(&self) -> &'static str {
        present_mode_name(self.active_present_mode)
    }

    pub fn swapchain_extent(&self) -> (u32, u32) {
        (self.extent.width, self.extent.height)
    }

    pub fn viewport_rtx_fallback(&self) -> Option<&str> {
        self.viewport_rtx_fallback.as_deref()
    }

    /// Returns the last steady-state GPU metrics from the Production `DEVICE_LOCAL` RTX Engine.
    pub fn last_rtx_production_metrics(
        &self,
    ) -> Option<&rtx_production::RtxProductionFrameMetrics> {
        self.prod_rtx.as_ref().map(|p| &p.last_metrics)
    }

    /// Resets temporal SVGF-lite history (call on scene switch or camera teleport).
    pub fn reset_rtx_temporal_history(&mut self) {
        if let Some(ref mut p) = self.prod_rtx {
            p.reset_temporal_history();
        }
    }

    /// Mandato 33 WS09: Uploads a real Radiance `.hdr` equirectangular environment map to the
    /// Hardware RTX pipeline (`R16G16B16A16_SFLOAT`) with real-time rotation & intensity controls.
    pub fn load_rtx_hdri_environment(
        &mut self,
        path: &std::path::Path,
        rotation_deg: f32,
        intensity: f32,
    ) -> Result<(u32, u32)> {
        self.settings.hdri_rotation_deg = rotation_deg;
        self.settings.hdri_intensity = intensity;
        anyhow::ensure!(
            self.rt_hw_enabled,
            "Hardware RTX ray queries are unavailable on this GPU ({})",
            self.gpu_name
        );
        if self.prod_rtx.is_none() {
            self.prod_rtx = Some(rtx_production::PersistentRtxEngine::new(
                &self.device,
                self.command_pool,
                &mut self.mem_mgr,
                self.pbr_albedo_view,
            )?);
        }
        self.pending_rt_environment = None;
        let p = self.prod_rtx.as_mut().unwrap();
        p.load_hdri_environment(
            &self.instance,
            self.physical_device,
            &self.device,
            self.command_pool,
            self.graphics_queue,
            &mut self.mem_mgr,
            path,
        )
    }

    /// Clears any bound `.hdr` equirectangular environment and returns to procedural Rayleigh/Mie sky.
    pub fn clear_rtx_hdri_environment(&mut self) {
        self.pending_rt_environment=None;
        if let Some(ref mut p) = self.prod_rtx {
            p.clear_hdri_environment(&self.device, &mut self.mem_mgr);
        }
    }

    /// Executes 1 steady-state frame of the Production `DEVICE_LOCAL` Hybrid RTX Engine
    /// (zero per-frame allocations, persistent BLAS/TLAS cache, FP16 HDR, Temporal SVGF-lite,
    /// GPU atomic ray counter, and mathematically exact GPU timestamps).
    #[allow(clippy::too_many_arguments)]
    pub fn render_production_rtx_frame(
        &mut self,
        ctx: &engine_core::EngineContext,
        camera: &engine_core::camera::Camera,
        width: u32,
        height: u32,
        budget: rtx_production::RayBudgetPreset,
        temporal_enabled: bool,
        force_tlas_refit: bool,
        save_png_path: Option<&std::path::Path>,
    ) -> Result<rtx_production::RtxProductionFrameMetrics> {
        self.render_production_rtx_with_skins(
            ctx,
            camera,
            width,
            height,
            budget,
            temporal_enabled,
            force_tlas_refit,
            save_png_path,
            None,
        )
    }

    pub fn uses_rtx_dynamic_geometry(&self) -> bool {
        self.rtx_dynamic_geometry
            && self.settings.rtx_production_mode != rtx_production::RtxProductionMode::Raster
    }

    pub fn readback_rtx_hit(
        &mut self,
        x: u32,
        y: u32,
    ) -> Result<Option<rtx_production::RtxHitSample>> {
        self.prod_rtx
            .as_ref()
            .context("RTX not initialized")?
            .readback_hit(&self.device, self.graphics_queue, &mut self.mem_mgr, x, y)
    }

    #[allow(clippy::too_many_arguments)]
    fn render_production_rtx_with_skins(
        &mut self,
        ctx: &engine_core::EngineContext,
        camera: &engine_core::camera::Camera,
        width: u32,
        height: u32,
        budget: rtx_production::RayBudgetPreset,
        temporal_enabled: bool,
        force_tlas_refit: bool,
        save_png_path: Option<&std::path::Path>,
        skin_slot: Option<usize>,
    ) -> Result<rtx_production::RtxProductionFrameMetrics> {
        anyhow::ensure!(
            self.rt_hw_enabled,
            "Hardware RTX ray queries with non-uniform sampled-texture indexing are unavailable on this GPU ({})",
            self.gpu_name
        );
        if self.prod_rtx.is_none() {
            self.prod_rtx = Some(rtx_production::PersistentRtxEngine::new(
                &self.device,
                self.command_pool,
                &mut self.mem_mgr,
                self.pbr_albedo_view,
            )?);
        }
        self.upload_pending_rt_environment()?;
        let skinning = skin_slot
            .filter(|_| self.uses_rtx_dynamic_geometry())
            .and_then(|slot| {
                Some(rtx_production::RtxSkinning {
                    slot,
                    meshes: &self.mesh_cache,
                    pipeline: self.compute_skinning.as_ref()?,
                    force_rebuild: self.rtx_force_blas_rebuild,
                })
            });
        let eng = self.prod_rtx.as_mut().unwrap();
        eng.render_frame_device_local(
            &self.instance,
            self.physical_device,
            &self.device,
            self.graphics_queue,
            self.command_pool,
            &mut self.mem_mgr,
            self.timestamp_period_ns,
            ctx,
            camera,
            &self.settings,
            width,
            height,
            budget,
            temporal_enabled,
            force_tlas_refit,
            save_png_path,
            skinning,
        )
    }

    /// Mandato 31 WS18 / WS20 / WS27: Executes 1 steady-state DragonTSR-Reconstructed Production RTX frame
    /// (e.g. internal 1080p/1440p jittered ray tracing + temporal SVGF -> native 3840x2160 4K output >= 60 FPS),
    /// reporting internal and reconstructed timings explicitly without conflating with native 4K.
    #[allow(clippy::too_many_arguments)]
    pub fn render_production_rtx_tsr_reconstructed_frame(
        &mut self,
        ctx: &engine_core::EngineContext,
        camera: &engine_core::camera::Camera,
        output_width: u32,
        output_height: u32,
        internal_scale: f32,
        sharpening: f32,
        budget: rtx_production::RayBudgetPreset,
        save_png_path: Option<&std::path::Path>,
    ) -> Result<rtx_production::RtxTsrReconstructedFrameMetrics> {
        anyhow::ensure!(
            self.rt_hw_enabled,
            "Hardware RTX ray queries are unavailable on this GPU ({})",
            self.gpu_name
        );
        if self.prod_rtx.is_none() {
            self.prod_rtx = Some(rtx_production::PersistentRtxEngine::new(
                &self.device,
                self.command_pool,
                &mut self.mem_mgr,
                self.pbr_albedo_view,
            )?);
        }
        self.upload_pending_rt_environment()?;
        let eng = self.prod_rtx.as_mut().unwrap();
        eng.render_frame_tsr_reconstructed(
            &self.instance,
            self.physical_device,
            &self.device,
            self.graphics_queue,
            self.command_pool,
            &mut self.mem_mgr,
            self.timestamp_period_ns,
            ctx,
            camera,
            &self.settings,
            output_width,
            output_height,
            internal_scale,
            sharpening,
            budget,
            save_png_path,
        )
    }

    /// Mandato 22.01 Final §6: Pre-tonemap linear HDR patch readback from the RTX FP16 buffer.
    pub fn readback_rtx_hdr_linear_patch(
        &mut self,
        cx_frac: f32,
        cy_frac: f32,
        half_radius_px: i32,
    ) -> Result<([f32; 3], f32, usize)> {
        let eng = self
            .prod_rtx
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("PersistentRtxEngine not initialized"))?;
        eng.readback_hdr_patch_linear(
            &self.device,
            self.graphics_queue,
            &mut self.mem_mgr,
            cx_frac,
            cy_frac,
            half_radius_px,
        )
    }

    /// Mandato 35 WS09/WS27: Pre-tonemap full-image scene-linear HDR readback (`(width, height, linear_rgb, nan_inf_count)`).
    pub fn readback_rtx_hdr_linear_image(&mut self) -> Result<(u32, u32, Vec<[f32; 3]>, usize)> {
        let eng = self
            .prod_rtx
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("PersistentRtxEngine not initialized"))?;
        eng.readback_hdr_full_linear(&self.device, self.graphics_queue, &mut self.mem_mgr)
    }

    /// Linear radiance BEFORE the temporal denoiser (noisy estimator output; used to measure estimator bias).
    pub fn readback_rtx_hdr_linear_image_raw(&mut self) -> Result<(u32, u32, Vec<[f32; 3]>, usize)> {
        let eng = self
            .prod_rtx
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("PersistentRtxEngine not initialized"))?;
        eng.readback_hdr_full_linear_src(&self.device, self.graphics_queue, &mut self.mem_mgr, true)
    }

    /// Mandato 35 WS20-WS25 & WS39: Live hardware RTX BLAS/TLAS/Compaction/VRAM profiler snapshot.
    pub fn rtx_profiler_telemetry(&self) -> Option<rtx_production::RtxProfilerTelemetry> {
        self.prod_rtx.as_ref().map(|p| p.last_profiler.clone())
    }

    /// Executes the REAL per-pixel Hardware Vulkan Ray Query pipeline (`VK_KHR_ray_query` +
    /// `VK_KHR_acceleration_structure` + Bilateral Denoiser + HDR Bloom + Complete AgX) at exact
    /// resolution `(width, height)` on the live `World` scene!
    #[allow(clippy::too_many_arguments)]
    pub fn render_scene_hardware_rtx(
        &mut self,
        ctx: &engine_core::EngineContext,
        camera: &engine_core::camera::Camera,
        width: u32,
        height: u32,
        debug_mode: rtx_pipeline::RtxDebugMode,
        ablation_flags: u32,
        gi_samples: u32,
        shadow_samples: u32,
        save_png_path: Option<&std::path::Path>,
    ) -> Result<rtx_pipeline::RtxRenderStats> {
        anyhow::ensure!(
            self.rt_hw_enabled,
            "Hardware Vulkan Ray Query is not enabled on this GPU ({})",
            self.gpu_name
        );
        rtx_pipeline::render_scene_hardware_rtx(
            &self.instance,
            &self.device,
            self.graphics_queue,
            self.command_pool,
            &mut self.mem_mgr,
            self.timestamp_period_ns,
            ctx,
            camera,
            &self.settings,
            width,
            height,
            debug_mode,
            ablation_flags,
            gi_samples,
            shadow_samples,
            save_png_path,
        )
    }

    pub fn active_frames_in_flight(&self) -> usize {
        self.active_frames_in_flight
    }

    /// Updates presentation, V-Sync, frame-cap and frames-in-flight settings at runtime (Mandato 11 P1/P2).
    /// Recreates the swapchain only when the resolved `vk::PresentModeKHR` changes.
    pub fn set_frame_pacing(
        &mut self,
        config: engine_core::perf_budget::FramePacingConfig,
    ) -> Result<bool> {
        let (next_mode, note) = select_present_mode(&self.supported_present_modes, &config);
        let next_fif = config.clamped_frames_in_flight();
        let mode_changed = next_mode != self.active_present_mode;
        let fif_changed = next_fif != self.active_frames_in_flight;
        self.frame_pacing = config;
        self.present_mode_limitation = note;
        if fif_changed {
            unsafe {
                self.device.device_wait_idle()?;
                self.finish_all_screenshots(Ok(()));
                self.resize_compute_skin_slots(next_fif)?;
            }
            self.active_frames_in_flight = next_fif;
            self.current_frame %= self.active_frames_in_flight;
        }
        if mode_changed {
            self.active_present_mode = next_mode;
            let (w, h) = (self.extent.width, self.extent.height);
            if w > 0 && h > 0 {
                self.resize(w, h)?;
            }
            return Ok(true);
        }
        Ok(fif_changed)
    }

    pub fn resize(&mut self, width: u32, height: u32) -> Result<()> {
        if width == 0 || height == 0 {
            self.surface_minimized = true;
            return Ok(());
        }
        unsafe {
            // Check live surface capabilities BEFORE destroying the current swapchain:
            // on Windows minimize / DWM transitions, current_extent becomes 0x0 even if
            // the caller passed the previous extent from acquire_next_image(OUT_OF_DATE).
            if let Some(ref sl) = self.surface_loader {
                let caps = sl.get_physical_device_surface_capabilities(
                    self.physical_device,
                    self.surface,
                )?;
                let eff_w = if caps.current_extent.width != u32::MAX {
                    caps.current_extent.width
                } else {
                    width.clamp(caps.min_image_extent.width, caps.max_image_extent.width)
                };
                let eff_h = if caps.current_extent.height != u32::MAX {
                    caps.current_extent.height
                } else {
                    height.clamp(caps.min_image_extent.height, caps.max_image_extent.height)
                };
                if eff_w == 0 || eff_h == 0 {
                    self.surface_minimized = true;
                    return Ok(());
                }
            }

            self.last_requested_extent = (width, height);
            self.device.device_wait_idle()?;
            self.finish_all_screenshots(Ok(()));
            // Reclaim all completed async staging transfers and retired streaming meshes
            // while the device is already idle for swapchain recreation.
            self.staging_ring.poll_completed(&self.device);
            self.mem_mgr.drain_deferred(&self.device, u64::MAX);
            self.retired_compute_skins.clear();

            self.frame_recovery_required = true;
            self.destroy_swapchain_targets();

            let (sc, fmt, ext, imgs, mems, views) =
                if let (Some(ref sl), Some(ref scl)) = (&self.surface_loader, &self.swapchain_loader) {
                    let (sc, fmt, ext, imgs, views) = create_swapchain(
                        sl,
                        scl,
                        self.physical_device,
                        &self.device,
                        self.surface,
                        width,
                        height,
                        self.active_present_mode,
                    )?;
                    (sc, fmt, ext, imgs, Vec::new(), views)
                } else {
                    let ext = vk::Extent2D { width, height };
                    let (fmt, imgs, mems, views) = Self::create_headless_color_targets(
                        &self.instance,
                        self.physical_device,
                        &self.device,
                        ext,
                        MAX_FRAMES_IN_FLIGHT,
                    )?;
                    (vk::SwapchainKHR::null(), fmt, ext, imgs, mems, views)
                };
            self.swapchain = sc;
            self.headless_offscreen_memories = mems;
            self.swapchain_views = views;
            anyhow::ensure!(
                fmt == self.swapchain_format,
                "Surface format changed. Recreate the Vulkan renderer and its pipelines."
            );
            let (di, dm, dv) =
                create_depth_resources(&self.instance, self.physical_device, &self.device, ext)?;
            self.depth_image = di;
            self.depth_memory = dm;
            self.depth_view = dv;
            self.framebuffers = create_framebuffers(
                &self.device,
                self.render_pass,
                &self.swapchain_views,
                dv,
                ext,
            )?;
            let sem_info = vk::SemaphoreCreateInfo::default();
            for _ in 0..imgs.len() {
                self.render_finished_sems
                    .push(self.device.create_semaphore(&sem_info, None)?);
            }
            // Refresh per-slot acquire semaphores so no acquired-but-unsubmitted semaphore
            // can stay signaled across a swapchain recreation.
            for frame in &mut self.frames {
                let fresh = self.device.create_semaphore(&sem_info, None)?;
                let old = std::mem::replace(&mut frame.image_available, fresh);
                self.device.destroy_semaphore(old, None);
            }
            self.images_in_flight = vec![vk::Fence::null(); imgs.len()];
            self.extent = ext;
            self.swapchain_images = imgs;
            self.surface_minimized = false;
            self.frame_recovery_required = false;
        }
        Ok(())
    }

    /// The Vulkan device must be idle and the surface must still exist.
    unsafe fn destroy_swapchain_targets(&mut self) {
        if let Some(lp) = self.live_compute_passes.take() {
            lp.destroy();
        }
        if let Some(clp) = self.clustered_lighting_pass.take() {
            clp.destroy();
        }
        self.raster_resolve.take();
        self.raster_resolve_error = None;
        for fb in self.framebuffers.drain(..) {
            self.device.destroy_framebuffer(fb, None);
        }
        for sem in self.render_finished_sems.drain(..) {
            self.device.destroy_semaphore(sem, None);
        }
        for view in self.swapchain_views.drain(..) {
            self.device.destroy_image_view(view, None);
        }
        self.device
            .destroy_image_view(std::mem::take(&mut self.depth_view), None);
        self.device
            .destroy_image(std::mem::take(&mut self.depth_image), None);
        self.device
            .free_memory(std::mem::take(&mut self.depth_memory), None);
        if let Some(ref scl) = self.swapchain_loader {
            if self.swapchain != vk::SwapchainKHR::null() {
                scl.destroy_swapchain(std::mem::take(&mut self.swapchain), None);
            }
        } else {
            for img in self.swapchain_images.drain(..) {
                self.device.destroy_image(img, None);
            }
            for mem in self.headless_offscreen_memories.drain(..) {
                self.device.free_memory(mem, None);
            }
        }
        self.images_in_flight.clear();
        self.swapchain_images.clear();
    }

    /// Renders one frame headlessly through the production render graph and saves a PNG to `out_path`.
    pub fn render_headless_to_png(
        &mut self,
        ctx: &engine_core::EngineContext,
        camera: &engine_core::camera::Camera,
        out_path: &std::path::Path,
    ) -> Result<()> {
        self.request_screenshot_png(ctx, out_path)?;
        self.render_frame(ctx, camera, None, None, &[], 1.0, 1.0 / 60.0)?;
        let _ = self.flush_frame_captures();
        Ok(())
    }

    /// Renders one frame headlessly through the production Vulkan render graph WITHOUT CPU readback
    /// or PNG encoding, for pure GPU frame-time benchmarking (Mandato 66 §29).
    pub fn render_headless_pure_gpu(
        &mut self,
        ctx: &engine_core::EngineContext,
        camera: &engine_core::camera::Camera,
    ) -> Result<()> {
        self.render_frame(ctx, camera, None, None, &[], 1.0, 1.0 / 60.0)?;
        Ok(())
    }

    /// Executes REAL end-to-end Vulkan 1.3 GPU Particle Compute + Alive Compaction + `vkCmdDrawIndirect`
    /// Additive HDR Billboard Graphics Pass with separate hardware GPU timestamps (Mandato 15B P0 §4 & §56).
    /// Returns `(avg_compute_ms, avg_graphics_ms, workgroups, vram_bytes, per_frame_upload_bytes)`.
    pub fn benchmark_gpu_vfx_compute(
        &self,
        particle_count: usize,
        warmup: usize,
        iterations: usize,
    ) -> Result<(f64, f64, u32, usize, usize)> {
        self.benchmark_gpu_vfx_with_graph(None, particle_count, warmup, iterations)
    }

    /// Runs a REAL Vulkan 1.3 GPU VFX benchmark, optionally compiling & swapping a custom `VfxGraph`
    /// dynamically into `GpuVfxComputePass` (Mandato 16 §27, §62).
    pub fn benchmark_gpu_vfx_with_graph(
        &self,
        custom_graph: Option<&crate::niagara::graph::VfxGraph>,
        particle_count: usize,
        warmup: usize,
        iterations: usize,
    ) -> Result<(f64, f64, u32, usize, usize)> {
        self.benchmark_gpu_vfx_with_graph_mode(
            custom_graph,
            crate::niagara::dragonfx_ultra::VfxQualityMode::FixedQuality,
            particle_count,
            warmup,
            iterations,
        )
    }

    pub fn benchmark_gpu_vfx_with_graph_mode(
        &self,
        custom_graph: Option<&crate::niagara::graph::VfxGraph>,
        quality_mode: crate::niagara::dragonfx_ultra::VfxQualityMode,
        particle_count: usize,
        warmup: usize,
        iterations: usize,
    ) -> Result<(f64, f64, u32, usize, usize)> {
        let mut pass = gpu_vfx_pass::GpuVfxComputePass::new(
            &self.instance,
            self.physical_device,
            &self.device,
            Some(self.render_pass),
            particle_count,
        )?;
        if let Some(g) = custom_graph {
            let _ = pass.swap_compute_graph_with_mode(&self.device, g, quality_mode)?;
        }
        let cmd_alloc = vk::CommandBufferAllocateInfo::default()
            .command_pool(self.command_pool)
            .level(vk::CommandBufferLevel::PRIMARY)
            .command_buffer_count(1);
        let cmd = unsafe { self.device.allocate_command_buffers(&cmd_alloc)?[0] };
        let fence = unsafe {
            self.device
                .create_fence(&vk::FenceCreateInfo::default(), None)?
        };
        let query_pool = unsafe {
            self.device.create_query_pool(
                &vk::QueryPoolCreateInfo::default()
                    .query_type(vk::QueryType::TIMESTAMP)
                    .query_count(3),
                None,
            )?
        };
        let props = unsafe {
            self.instance
                .get_physical_device_properties(self.physical_device)
        };
        let ns_per_tick = props.limits.timestamp_period as f64;
        let fb = self.framebuffers[0];
        let aspect = (self.extent.width as f32 / self.extent.height.max(1) as f32).max(0.1);
        let view = Mat4::look_at_rh(
            glam::Vec3::new(0.0, 3.0, 9.0),
            glam::Vec3::new(0.0, 1.5, 0.0),
            glam::Vec3::Y,
        );
        let mut proj = Mat4::perspective_rh(60.0_f32.to_radians(), aspect, 0.1, 200.0);
        proj.y_axis.y *= -1.0;
        let draw_push = gpu_vfx_pass::GpuVfxDrawPush {
            view_proj: (proj * view).to_cols_array_2d(),
            cam_right: [1.0, 0.0, 0.0, 0.0],
            cam_up: [0.0, 1.0, 0.0, 0.0],
        };
        let clears = [
            vk::ClearValue {
                color: vk::ClearColorValue {
                    float32: [0.02, 0.02, 0.04, 1.0],
                },
            },
            vk::ClearValue {
                depth_stencil: vk::ClearDepthStencilValue {
                    depth: 1.0,
                    stencil: 0,
                },
            },
        ];
        let viewport = vk::Viewport {
            x: 0.0,
            y: 0.0,
            width: self.extent.width as f32,
            height: self.extent.height as f32,
            min_depth: 0.0,
            max_depth: 1.0,
        };
        let scissor = vk::Rect2D {
            offset: vk::Offset2D { x: 0, y: 0 },
            extent: self.extent,
        };

        let mut total_compute_ms = 0.0f64;
        let mut total_gfx_ms = 0.0f64;
        let total_runs = warmup + iterations.max(1);
        for i in 0..total_runs {
            let uniforms = gpu_vfx_pass::GpuVfxSimUniforms {
                dt_time_count_spawn: [
                    1.0 / 60.0,
                    i as f32 * (1.0 / 60.0),
                    particle_count as f32,
                    1.8,
                ],
                emitter_origin_height: [0.0, 0.2, 0.0, 2.8],
                gravity_drag: [0.0, -4.5, 0.0, 0.25],
                vortex_turb_bounce: [4.2, 1.8, 0.0, 0.45],
                color_start_hdr: [4.5, 3.6, 0.5, 0.9],
                color_end_hdr: [1.5, 0.4, 0.05, 0.0],
            };
            unsafe {
                self.device.reset_fences(&[fence])?;
                self.device
                    .reset_command_buffer(cmd, vk::CommandBufferResetFlags::empty())?;
                self.device.begin_command_buffer(
                    cmd,
                    &vk::CommandBufferBeginInfo::default()
                        .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
                )?;
                self.device.cmd_reset_query_pool(cmd, query_pool, 0, 3);
                self.device.cmd_write_timestamp(
                    cmd,
                    vk::PipelineStageFlags::TOP_OF_PIPE,
                    query_pool,
                    0,
                );
            }
            pass.record_dispatch(&self.device, cmd, &uniforms, particle_count)?;
            unsafe {
                self.device.cmd_write_timestamp(
                    cmd,
                    vk::PipelineStageFlags::COMPUTE_SHADER,
                    query_pool,
                    1,
                );
                let rp_info = vk::RenderPassBeginInfo::default()
                    .render_pass(self.render_pass)
                    .framebuffer(fb)
                    .render_area(scissor)
                    .clear_values(&clears);
                self.device
                    .cmd_begin_render_pass(cmd, &rp_info, vk::SubpassContents::INLINE);
                self.device.cmd_set_viewport(cmd, 0, &[viewport]);
                self.device.cmd_set_scissor(cmd, 0, &[scissor]);
            }
            pass.record_indirect_draw(&self.device, cmd, &draw_push);
            unsafe {
                self.device.cmd_end_render_pass(cmd);
                self.device.cmd_write_timestamp(
                    cmd,
                    vk::PipelineStageFlags::BOTTOM_OF_PIPE,
                    query_pool,
                    2,
                );
                self.device.end_command_buffer(cmd)?;
                let cmds = [cmd];
                let submit = [vk::SubmitInfo::default().command_buffers(&cmds)];
                self.device
                    .queue_submit(self.graphics_queue, &submit, fence)?;
                self.device.wait_for_fences(&[fence], true, u64::MAX)?;
            }
            if i >= warmup {
                let mut ts = [0u64; 3];
                let ok = unsafe {
                    self.device.get_query_pool_results(
                        query_pool,
                        0,
                        &mut ts,
                        vk::QueryResultFlags::TYPE_64 | vk::QueryResultFlags::WAIT,
                    )
                };
                if ok.is_ok() && ts[2] >= ts[1] && ts[1] >= ts[0] {
                    total_compute_ms += ((ts[1] - ts[0]) as f64 * ns_per_tick) / 1_000_000.0;
                    total_gfx_ms += ((ts[2] - ts[1]) as f64 * ns_per_tick) / 1_000_000.0;
                }
            }
        }
        let n = iterations.max(1) as f64;
        let result = (
            total_compute_ms / n,
            total_gfx_ms / n,
            pass.last_workgroups,
            pass.vram_bytes(),
            pass.last_upload_bytes,
        );
        unsafe {
            self.device.destroy_query_pool(query_pool, None);
            self.device.destroy_fence(fence, None);
            self.device.free_command_buffers(self.command_pool, &[cmd]);
        }
        pass.destroy(&self.device);
        Ok(result)
    }

    /// Runs the REAL 32-Byte Compact Vulkan 1.3 GPU VFX Pipeline (`FixedQualityOptimized`) with
    /// full audit telemetry: `(avg_compute_ms, avg_draw_ms, p50_ms, p95_ms, p99_ms, visible_particles, vertices_processed, workgroups, real_vram_bytes, upload_bytes)` (Mandato 18 §4, §43).
    pub fn benchmark_gpu_vfx_compact_fixed_optimized(
        &self,
        particle_count: usize,
        warmup: usize,
        iterations: usize,
    ) -> Result<(f64, f64, f64, f64, f64, u32, u64, u32, usize, usize)> {
        let pass = gpu_vfx_pass::GpuVfxCompactPass::new(
            &self.instance,
            self.physical_device,
            &self.device,
            Some(self.render_pass),
            particle_count,
        )?;
        let cmd_alloc = vk::CommandBufferAllocateInfo::default()
            .command_pool(self.command_pool)
            .level(vk::CommandBufferLevel::PRIMARY)
            .command_buffer_count(1);
        let cmd = unsafe { self.device.allocate_command_buffers(&cmd_alloc)?[0] };
        let fence = unsafe {
            self.device
                .create_fence(&vk::FenceCreateInfo::default(), None)?
        };
        let query_pool = unsafe {
            self.device.create_query_pool(
                &vk::QueryPoolCreateInfo::default()
                    .query_type(vk::QueryType::TIMESTAMP)
                    .query_count(3),
                None,
            )?
        };
        let props = unsafe {
            self.instance
                .get_physical_device_properties(self.physical_device)
        };
        let ns_per_tick = props.limits.timestamp_period as f64;
        let fb = self.framebuffers[0];
        let aspect = (self.extent.width as f32 / self.extent.height.max(1) as f32).max(0.1);
        let view = Mat4::look_at_rh(
            glam::Vec3::new(0.0, 3.0, 9.0),
            glam::Vec3::new(0.0, 1.5, 0.0),
            glam::Vec3::Y,
        );
        let mut proj = Mat4::perspective_rh(60.0_f32.to_radians(), aspect, 0.1, 200.0);
        proj.y_axis.y *= -1.0;
        let vp = (proj * view).to_cols_array_2d();
        let draw_push = gpu_vfx_pass::GpuVfxDrawPush {
            view_proj: vp,
            cam_right: [1.0, 0.0, 0.0, 0.0],
            cam_up: [0.0, 1.0, 0.0, 0.0],
        };
        let clears = [
            vk::ClearValue {
                color: vk::ClearColorValue {
                    float32: [0.02, 0.02, 0.04, 1.0],
                },
            },
            vk::ClearValue {
                depth_stencil: vk::ClearDepthStencilValue {
                    depth: 1.0,
                    stencil: 0,
                },
            },
        ];
        let viewport = vk::Viewport {
            x: 0.0,
            y: 0.0,
            width: self.extent.width as f32,
            height: self.extent.height as f32,
            min_depth: 0.0,
            max_depth: 1.0,
        };
        let scissor = vk::Rect2D {
            offset: vk::Offset2D { x: 0, y: 0 },
            extent: self.extent,
        };

        let mut total_compute_ms = 0.0f64;
        let mut total_gfx_ms = 0.0f64;
        let mut samples_total: Vec<f64> = Vec::with_capacity(iterations.max(1));
        let mut last_groups = 0u32;
        let total_runs = warmup + iterations.max(1);
        for i in 0..total_runs {
            let uniforms = gpu_vfx_pass::GpuVfxCompactUniforms {
                sim: gpu_vfx_pass::GpuVfxSimUniforms {
                    dt_time_count_spawn: [
                        1.0 / 60.0,
                        i as f32 * (1.0 / 60.0),
                        particle_count as f32,
                        1.8,
                    ],
                    emitter_origin_height: [0.0, 0.5, 0.0, 2.2],
                    gravity_drag: [0.0, -4.5, 0.0, 0.4],
                    vortex_turb_bounce: [2.4, 1.2, 0.0, 0.55],
                    color_start_hdr: [1.0, 0.92, 0.65, 1.0],
                    color_end_hdr: [0.15, 0.65, 1.0, 0.0],
                },
                view_proj: vp,
            };
            unsafe {
                self.device.reset_fences(&[fence])?;
                self.device
                    .reset_command_buffer(cmd, vk::CommandBufferResetFlags::empty())?;
                self.device.begin_command_buffer(
                    cmd,
                    &vk::CommandBufferBeginInfo::default()
                        .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
                )?;
                self.device.cmd_reset_query_pool(cmd, query_pool, 0, 3);
                self.device.cmd_write_timestamp(
                    cmd,
                    vk::PipelineStageFlags::TOP_OF_PIPE,
                    query_pool,
                    0,
                );
            }
            last_groups = pass.record_dispatch(&self.device, cmd, &uniforms, particle_count)?;
            unsafe {
                self.device.cmd_write_timestamp(
                    cmd,
                    vk::PipelineStageFlags::COMPUTE_SHADER,
                    query_pool,
                    1,
                );
                let rp_bi = vk::RenderPassBeginInfo::default()
                    .render_pass(self.render_pass)
                    .framebuffer(fb)
                    .render_area(scissor)
                    .clear_values(&clears);
                self.device
                    .cmd_begin_render_pass(cmd, &rp_bi, vk::SubpassContents::INLINE);
                self.device.cmd_set_viewport(cmd, 0, &[viewport]);
                self.device.cmd_set_scissor(cmd, 0, &[scissor]);
            }
            pass.record_indirect_draw(&self.device, cmd, &draw_push);
            unsafe {
                self.device.cmd_end_render_pass(cmd);
                self.device.cmd_write_timestamp(
                    cmd,
                    vk::PipelineStageFlags::BOTTOM_OF_PIPE,
                    query_pool,
                    2,
                );
                self.device.end_command_buffer(cmd)?;
                let cmds = [cmd];
                self.device.queue_submit(
                    self.graphics_queue,
                    &[vk::SubmitInfo::default().command_buffers(&cmds)],
                    fence,
                )?;
                self.device.wait_for_fences(&[fence], true, u64::MAX)?;
            }
            if i >= warmup {
                let mut ts = [0u64; 3];
                if unsafe {
                    self.device.get_query_pool_results(
                        query_pool,
                        0,
                        &mut ts,
                        vk::QueryResultFlags::TYPE_64 | vk::QueryResultFlags::WAIT,
                    )
                }
                .is_ok()
                    && ts[2] >= ts[1]
                    && ts[1] >= ts[0]
                {
                    let c_ms = ((ts[1] - ts[0]) as f64 * ns_per_tick) / 1_000_000.0;
                    let g_ms = ((ts[2] - ts[1]) as f64 * ns_per_tick) / 1_000_000.0;
                    total_compute_ms += c_ms;
                    total_gfx_ms += g_ms;
                    samples_total.push(c_ms + g_ms);
                }
            }
        }
        let visible_particles = pass.readback_visible_count(&self.device).unwrap_or(0);
        let vertices_processed = (visible_particles as u64) * 12;
        samples_total.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let pct = |p: f64| -> f64 {
            if samples_total.is_empty() {
                return 0.0;
            }
            let idx = ((samples_total.len() as f64 - 1.0) * p).round() as usize;
            samples_total[idx.min(samples_total.len() - 1)]
        };
        let n = iterations.max(1) as f64;
        let result = (
            total_compute_ms / n,
            total_gfx_ms / n,
            pct(0.50),
            pct(0.95),
            pct(0.99),
            visible_particles,
            vertices_processed,
            last_groups,
            pass.real_vram_bytes(),
            std::mem::size_of::<gpu_vfx_pass::GpuVfxCompactUniforms>()
                + std::mem::size_of::<gpu_vfx_pass::GpuVfxIndirectCmd>(),
        );
        unsafe {
            self.device.destroy_query_pool(query_pool, None);
            self.device.destroy_fence(fence, None);
            self.device.free_command_buffers(self.command_pool, &[cmd]);
        }
        pass.destroy(&self.device);
        Ok(result)
    }

    /// Runs the REAL Vulkan 1.3 `DragonFluidGpuPass` + scientific readback validation (Mandato 18 §11).
    /// Returns `(avg_gpu_ms, real_vram_bytes, DragonFluidValidationMetrics)`.
    pub fn benchmark_dragon_fluid_gpu(
        &self,
        grid_size: u32,
        jacobi_iters: u32,
        warmup: usize,
        iterations: usize,
    ) -> Result<(f64, usize, dragon_fluid_pass::DragonFluidValidationMetrics)> {
        let pass = dragon_fluid_pass::DragonFluidGpuPass::new(
            &self.instance,
            self.physical_device,
            &self.device,
            grid_size,
            grid_size,
        )?;
        let cmd = unsafe {
            self.device.allocate_command_buffers(
                &vk::CommandBufferAllocateInfo::default()
                    .command_pool(self.command_pool)
                    .level(vk::CommandBufferLevel::PRIMARY)
                    .command_buffer_count(1),
            )?[0]
        };
        let fence = unsafe {
            self.device
                .create_fence(&vk::FenceCreateInfo::default(), None)?
        };
        let query_pool = unsafe {
            self.device.create_query_pool(
                &vk::QueryPoolCreateInfo::default()
                    .query_type(vk::QueryType::TIMESTAMP)
                    .query_count(2),
                None,
            )?
        };
        let ns_per_tick = unsafe {
            self.instance
                .get_physical_device_properties(self.physical_device)
        }
        .limits
        .timestamp_period as f64;
        let mut total_ms = 0.0f64;
        for i in 0..(warmup + iterations.max(1)) {
            let uniforms = dragon_fluid_pass::DragonFluidUniforms {
                grid_w: grid_size,
                grid_h: grid_size,
                dt: 1.0 / 60.0,
                dissipation: 0.992,
                buoyancy: 2.5,
                vorticity_strength: 1.4,
                time: i as f32 * (1.0 / 60.0),
                injector_radius: 0.06,
            };
            unsafe {
                self.device.reset_fences(&[fence])?;
                self.device
                    .reset_command_buffer(cmd, vk::CommandBufferResetFlags::empty())?;
                self.device.begin_command_buffer(
                    cmd,
                    &vk::CommandBufferBeginInfo::default()
                        .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
                )?;
                self.device.cmd_reset_query_pool(cmd, query_pool, 0, 2);
                self.device.cmd_write_timestamp(
                    cmd,
                    vk::PipelineStageFlags::TOP_OF_PIPE,
                    query_pool,
                    0,
                );
            }
            pass.record_step(&self.device, cmd, &uniforms, jacobi_iters)?;
            unsafe {
                self.device.cmd_write_timestamp(
                    cmd,
                    vk::PipelineStageFlags::COMPUTE_SHADER,
                    query_pool,
                    1,
                );
                self.device.end_command_buffer(cmd)?;
                let cmds = [cmd];
                self.device.queue_submit(
                    self.graphics_queue,
                    &[vk::SubmitInfo::default().command_buffers(&cmds)],
                    fence,
                )?;
                self.device.wait_for_fences(&[fence], true, u64::MAX)?;
            }
            if i >= warmup {
                let mut ts = [0u64; 2];
                if unsafe {
                    self.device.get_query_pool_results(
                        query_pool,
                        0,
                        &mut ts,
                        vk::QueryResultFlags::TYPE_64 | vk::QueryResultFlags::WAIT,
                    )
                }
                .is_ok()
                    && ts[1] >= ts[0]
                {
                    total_ms += ((ts[1] - ts[0]) as f64 * ns_per_tick) / 1_000_000.0;
                }
            }
        }
        let metrics = pass.readback_scientific_validation(&self.device)?;
        let res = (
            total_ms / iterations.max(1) as f64,
            pass.vram_bytes(),
            metrics,
        );
        unsafe {
            self.device.destroy_query_pool(query_pool, None);
            self.device.destroy_fence(fence, None);
            self.device.free_command_buffers(self.command_pool, &[cmd]);
        }
        pass.destroy(&self.device);
        Ok(res)
    }

    /// Executes a REAL Vulkan hardware BLAS + TLAS build (`vkCmdBuildAccelerationStructuresKHR`)
    /// on this live `VkDevice` and returns GPU hardware timestamped timings + real GPU device addresses!
    /// Gracefully returns `hw_rtx_executed = false` on non-RT GPUs (AMD/Intel/integrated fallback).
    pub fn verify_and_benchmark_hw_rtx_blas_tlas(
        &mut self,
        triangle_count: u32,
        instance_count: u32,
    ) -> Result<rtx_accel::RtxHwBenchmarkResult> {
        if !self.rt_hw_enabled {
            return Ok(rtx_accel::RtxHwBenchmarkResult {
                hw_rtx_executed: false,
                gpu_name: self.gpu_name.clone(),
                triangle_count,
                instance_count,
                blas_bytes: 0,
                tlas_bytes: 0,
                blas_device_address: 0,
                tlas_device_address: 0,
                gpu_blas_tlas_build_ms: 0.0,
            });
        }
        rtx_accel::run_real_gpu_blas_tlas_build(
            &self.instance,
            &self.device,
            self.graphics_queue,
            self.command_pool,
            &mut self.mem_mgr,
            self.timestamp_period_ns,
            &self.gpu_name,
            triangle_count,
            instance_count,
        )
    }

    /// Mandato 30 §2 & §25 (WS01b / WS18): Swapchain-independent native `DEVICE_LOCAL` offscreen
    /// Raster benchmark & PNG capture at exact `(req_w, req_h)` (e.g. 1280×720, 1920×1080, 2560×1440, 3840×2160).
    /// Programmatically rejects any extent mismatch (`swapchain_clamped == false` guaranteed).
    #[allow(clippy::too_many_arguments)]
    pub fn benchmark_offscreen_raster_native(
        &mut self,
        ctx: &engine_core::EngineContext,
        camera: &engine_core::camera::Camera,
        req_w: u32,
        req_h: u32,
        warmup: usize,
        iterations: usize,
        save_png: Option<&std::path::Path>,
    ) -> Result<OffscreenRasterBenchmarkMetrics> {
        anyhow::ensure!(
            req_w >= 64 && req_h >= 64,
            "Invalid offscreen benchmark dimensions {req_w}x{req_h}"
        );
        // Warmup 2 live frames so scene_cache, meshes, materials, shadows, and slot-0 UBOs are 100% resident.
        for _ in 0..2 {
            self.render_frame(ctx, camera, None, None, &[], 1.0, 1.0 / 60.0)?;
        }
        unsafe {
            self.wait_in_flight_graphics_fences()?;
        }

        let off_ext = vk::Extent2D {
            width: req_w,
            height: req_h,
        };
        anyhow::ensure!(
            off_ext.width == req_w && off_ext.height == req_h,
            "Offscreen extent mismatch: got {}x{}, requested {req_w}x{req_h}",
            off_ext.width,
            off_ext.height
        );

        unsafe {
            let (color_img, color_mem, color_view) = create_attachment(
                &self.instance,
                self.physical_device,
                &self.device,
                off_ext,
                self.swapchain_format,
                vk::ImageUsageFlags::COLOR_ATTACHMENT
                    | vk::ImageUsageFlags::TRANSFER_SRC
                    | vk::ImageUsageFlags::SAMPLED,
                vk::ImageAspectFlags::COLOR,
            )?;
            let (depth_img, depth_mem, depth_view) = create_depth_resources(
                &self.instance,
                self.physical_device,
                &self.device,
                off_ext,
            )?;
            let off_fb = create_framebuffers(
                &self.device,
                self.render_pass,
                &[color_view],
                depth_view,
                off_ext,
            )?[0];

            // Update slot-0 view_proj matrix for exact offscreen aspect ratio (req_w / req_h)
            let aspect = (req_w as f32 / req_h.max(1) as f32).max(0.1);
            let view_proj = camera.projection_matrix_vulkan(aspect) * camera.view_matrix();
            // First 64 bytes of SceneUniforms is `view_proj: [[f32; 4]; 4]`
            let vp_arr = view_proj.to_cols_array_2d();
            upload_to_buffer_offset(
                &self.device,
                &self.scene_ubo,
                0,
                bytemuck::bytes_of(&vp_arr),
            )?;
            let frustum_planes = extract_frustum_planes(view_proj);

            let cmd = self.device.allocate_command_buffers(
                &vk::CommandBufferAllocateInfo::default()
                    .command_pool(self.command_pool)
                    .level(vk::CommandBufferLevel::PRIMARY)
                    .command_buffer_count(1),
            )?[0];
            let fence = self
                .device
                .create_fence(&vk::FenceCreateInfo::default(), None)?;
            let qpool = self.device.create_query_pool(
                &vk::QueryPoolCreateInfo::default()
                    .query_type(vk::QueryType::TIMESTAMP)
                    .query_count(2),
                None,
            )?;
            let ns_per_tick = self.timestamp_period_ns as f64;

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
            let viewport = vk::Viewport {
                x: 0.0,
                y: 0.0,
                width: req_w as f32,
                height: req_h as f32,
                min_depth: 0.0,
                max_depth: 1.0,
            };
            let scissor = vk::Rect2D {
                offset: vk::Offset2D { x: 0, y: 0 },
                extent: off_ext,
            };
            let dyn_offsets = [0u32, 0u32];

            let total_runs = warmup + iterations.max(1);
            let mut gpu_samples = Vec::with_capacity(iterations.max(1));
            let mut cpu_rec_sum_ms = 0.0f64;
            let mut last_draws = 0u32;
            let mut last_tris = 0u64;

            for run_idx in 0..total_runs {
                let cpu_t0 = std::time::Instant::now();
                self.device.reset_fences(&[fence])?;
                self.device
                    .reset_command_buffer(cmd, vk::CommandBufferResetFlags::empty())?;
                self.device.begin_command_buffer(
                    cmd,
                    &vk::CommandBufferBeginInfo::default()
                        .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
                )?;
                self.device.cmd_reset_query_pool(cmd, qpool, 0, 2);
                self.device
                    .cmd_write_timestamp(cmd, vk::PipelineStageFlags::TOP_OF_PIPE, qpool, 0);

                let rp_info = vk::RenderPassBeginInfo::default()
                    .render_pass(self.render_pass)
                    .framebuffer(off_fb)
                    .render_area(scissor)
                    .clear_values(&clear_values);
                self.device
                    .cmd_begin_render_pass(cmd, &rp_info, vk::SubpassContents::INLINE);
                self.device.cmd_set_viewport(cmd, 0, &[viewport]);
                self.device.cmd_set_scissor(cmd, 0, &[scissor]);

                // 1. Atmospheric Sky Pass at native req_w x req_h
                self.device.cmd_bind_pipeline(
                    cmd,
                    vk::PipelineBindPoint::GRAPHICS,
                    self.sky_pipeline,
                );
                self.device.cmd_bind_descriptor_sets(
                    cmd,
                    vk::PipelineBindPoint::GRAPHICS,
                    self.sky_pipeline_layout,
                    0,
                    &[self.scene_desc_set],
                    &dyn_offsets,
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

                // 2. Full PBR Scene Geometry Pass at native req_w x req_h
                self.device.cmd_bind_pipeline(
                    cmd,
                    vk::PipelineBindPoint::GRAPHICS,
                    self.pipeline_fill,
                );
                self.device.cmd_bind_descriptor_sets(
                    cmd,
                    vk::PipelineBindPoint::GRAPHICS,
                    self.scene_pipeline_layout,
                    0,
                    &[self.scene_desc_set],
                    &dyn_offsets,
                );
                if let Some(ref gdp) = self.gpu_driven_pass {
                    self.device.cmd_bind_descriptor_sets(
                        cmd,
                        vk::PipelineBindPoint::GRAPHICS,
                        self.scene_pipeline_layout,
                        1,
                        &[gdp.graphics_desc_set(0)],
                        &[],
                    );
                }

                let mut draws = 1u32; // sky draw
                let mut tris = 1u64;
                let mut last_ds = self.scene_desc_set;
                let mut last_vb: Option<vk::Buffer> = None;
                let mut bound_translucent = false;

                for pass_translucent in [false, true] {
                    for item in &self.scene_cache.cached_draw_items {
                        if item.translucent != pass_translucent {
                            continue;
                        }
                        if !sphere_in_frustum(&frustum_planes, item.world_center, item.world_radius)
                        {
                            continue;
                        }
                        if pass_translucent != bound_translucent {
                            self.device.cmd_bind_pipeline(
                                cmd,
                                vk::PipelineBindPoint::GRAPHICS,
                                if pass_translucent {
                                    self.pipeline_vfx_alpha
                                } else {
                                    self.pipeline_fill
                                },
                            );
                            bound_translucent = pass_translucent;
                        }
                        if let Some(gm) = self.mesh_cache.get(&item.mesh_name) {
                            let ds = self
                                .material_textures
                                .get(&item.mat_name)
                                .map(|(_, _, _, d)| *d)
                                .unwrap_or(self.scene_desc_set);
                            if ds != last_ds {
                                self.device.cmd_bind_descriptor_sets(
                                    cmd,
                                    vk::PipelineBindPoint::GRAPHICS,
                                    self.scene_pipeline_layout,
                                    0,
                                    &[ds],
                                    &dyn_offsets,
                                );
                                last_ds = ds;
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
                            let vb = gm.vertex_buffer(0);
                            if last_vb != Some(vb) {
                                self.device.cmd_bind_vertex_buffers(cmd, 0, &[vb], &[0]);
                                self.device.cmd_bind_index_buffer(
                                    cmd,
                                    gm.ib.buffer,
                                    0,
                                    gm.index_type,
                                );
                                last_vb = Some(vb);
                            }
                            let dist = item.world_center.distance(camera.position);
                            let (_, lod_range) = gm.select_lod_with_hysteresis(dist, 0);
                            self.device.cmd_draw_indexed(
                                cmd,
                                lod_range.index_count,
                                1,
                                lod_range.first_index,
                                0,
                                0,
                            );
                            draws += 1;
                            tris += (lod_range.index_count / 3) as u64;
                        }
                    }
                }

                self.device.cmd_end_render_pass(cmd);
                self.device.cmd_write_timestamp(
                    cmd,
                    vk::PipelineStageFlags::BOTTOM_OF_PIPE,
                    qpool,
                    1,
                );

                // Optional native-resolution PNG readback on final measured frame
                let mut readback_buf: Option<GpuBuffer> = None;
                let is_last = run_idx + 1 == total_runs;
                if is_last && save_png.is_some() {
                    let byte_len = (req_w as u64) * (req_h as u64) * 4;
                    let stg = create_buffer(
                        &self.instance,
                        self.physical_device,
                        &self.device,
                        byte_len,
                        vk::BufferUsageFlags::TRANSFER_DST,
                    )?;
                    let sub = vk::ImageSubresourceRange::default()
                        .aspect_mask(vk::ImageAspectFlags::COLOR)
                        .level_count(1)
                        .layer_count(1);
                    let to_src = vk::ImageMemoryBarrier::default()
                        .old_layout(vk::ImageLayout::PRESENT_SRC_KHR)
                        .new_layout(vk::ImageLayout::TRANSFER_SRC_OPTIMAL)
                        .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                        .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                        .image(color_img)
                        .subresource_range(sub)
                        .src_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE)
                        .dst_access_mask(vk::AccessFlags::TRANSFER_READ);
                    self.device.cmd_pipeline_barrier(
                        cmd,
                        vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT,
                        vk::PipelineStageFlags::TRANSFER,
                        vk::DependencyFlags::empty(),
                        &[],
                        &[],
                        &[to_src],
                    );
                    let copy = vk::BufferImageCopy::default()
                        .image_subresource(
                            vk::ImageSubresourceLayers::default()
                                .aspect_mask(vk::ImageAspectFlags::COLOR)
                                .layer_count(1),
                        )
                        .image_extent(vk::Extent3D {
                            width: req_w,
                            height: req_h,
                            depth: 1,
                        });
                    self.device.cmd_copy_image_to_buffer(
                        cmd,
                        color_img,
                        vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                        stg.buffer,
                        &[copy],
                    );
                    readback_buf = Some(stg);
                }

                self.device.end_command_buffer(cmd)?;
                let rec_ms = cpu_t0.elapsed().as_secs_f64() * 1000.0;
                let cmds = [cmd];
                self.device.queue_submit(
                    self.graphics_queue,
                    &[vk::SubmitInfo::default().command_buffers(&cmds)],
                    fence,
                )?;
                self.device.wait_for_fences(&[fence], true, u64::MAX)?;

                if run_idx >= warmup {
                    cpu_rec_sum_ms += rec_ms;
                    last_draws = draws;
                    last_tris = tris;
                    let mut ts = [0u64; 2];
                    if self
                        .device
                        .get_query_pool_results(
                            qpool,
                            0,
                            &mut ts,
                            vk::QueryResultFlags::TYPE_64 | vk::QueryResultFlags::WAIT,
                        )
                        .is_ok()
                        && ts[1] >= ts[0]
                    {
                        gpu_samples.push(((ts[1] - ts[0]) as f64 * ns_per_tick) / 1_000_000.0);
                    }
                }

                if let (Some(stg), Some(path)) = (readback_buf, save_png) {
                    let byte_len = (req_w as usize) * (req_h as usize) * 4;
                    let ptr = self.device.map_memory(
                        stg.memory,
                        0,
                        byte_len as u64,
                        vk::MemoryMapFlags::empty(),
                    )?;
                    let mut pixels =
                        std::slice::from_raw_parts(ptr.cast::<u8>(), byte_len).to_vec();
                    self.device.unmap_memory(stg.memory);
                    let bgra = matches!(
                        self.swapchain_format,
                        vk::Format::B8G8R8A8_UNORM | vk::Format::B8G8R8A8_SRGB
                    );
                    for px in pixels.chunks_exact_mut(4) {
                        if bgra {
                            px.swap(0, 2);
                        }
                        px[3] = 255;
                    }
                    if let Some(parent) = path.parent() {
                        std::fs::create_dir_all(parent)?;
                    }
                    image::save_buffer_with_format(
                        path,
                        &pixels,
                        req_w,
                        req_h,
                        image::ColorType::Rgba8,
                        image::ImageFormat::Png,
                    )?;
                    destroy_buffer(&self.device, stg);
                }
            }

            self.device.destroy_query_pool(qpool, None);
            self.device.destroy_fence(fence, None);
            self.device.free_command_buffers(self.command_pool, &[cmd]);
            self.device.destroy_framebuffer(off_fb, None);
            self.device.destroy_image_view(depth_view, None);
            self.device.destroy_image(depth_img, None);
            self.device.free_memory(depth_mem, None);
            self.device.destroy_image_view(color_view, None);
            self.device.destroy_image(color_img, None);
            self.device.free_memory(color_mem, None);

            if gpu_samples.is_empty() {
                gpu_samples.push(0.01);
            }
            self.last_offscreen_gpu_samples_ms = gpu_samples.clone();
            gpu_samples.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            let n = gpu_samples.len();
            let avg_gpu = gpu_samples.iter().sum::<f64>() / n as f64;
            let p50 = gpu_samples[n / 2];
            let p95 = gpu_samples[((n * 95) / 100).min(n - 1)];
            let p99 = gpu_samples[((n * 99) / 100).min(n - 1)];
            let vram_mb = self.mem_mgr.stats().allocated_bytes as f64 / (1024.0 * 1024.0);

            Ok(OffscreenRasterBenchmarkMetrics {
                requested_width: req_w,
                requested_height: req_h,
                actual_width: off_ext.width,
                actual_height: off_ext.height,
                swapchain_clamped: false,
                pixels_rendered: (req_w as u64) * (req_h as u64),
                draw_calls: last_draws,
                triangles_submitted: last_tris,
                avg_gpu_ms: avg_gpu,
                p50_gpu_ms: p50,
                p95_gpu_ms: p95,
                p99_gpu_ms: p99,
                avg_cpu_record_ms: cpu_rec_sum_ms / iterations.max(1) as f64,
                effective_gpu_fps: 1000.0 / avg_gpu.max(0.001),
                low_1pct_gpu_fps: 1000.0 / p99.max(0.001),
                vram_allocated_mb: vram_mb,
            })
        }
    }

    /// Returns live DragonGI & Shared Radiance Cache telemetry (from hardware GPU RTX when active,
    /// or from the non-RTX Cascaded/Multi-Volume Irradiance Volume fallback in Raster mode).
    pub fn dragon_gi_telemetry(&self) -> crate::dragon_gi::DragonGiTelemetrySnapshot {
        if self.last_frame_signature.features.rt_rayquery_pass {
            if let Some(p) = self.prod_rtx.as_ref() {
                return p.dragon_gi_ctrl.last_telemetry;
            }
        }
        self.raster_dragon_gi.last_telemetry
    }

    /// Live ReSTIR DI telemetry of the last RTX frame (all zero when the hardware RTX path is inactive).
    pub fn restir_di_telemetry(&self) -> crate::restir_di::RestirDiTelemetry {
        self.prod_rtx.as_ref().map(|p| p.last_restir).unwrap_or_default()
    }

    /// Runtime switch (Traditional / ReSTIR DI / Reference) and tuning of ReSTIR DI; no-op without RTX hardware.
    pub fn set_restir_di_config(&mut self, cfg: crate::restir_di::RestirDiConfig) {
        if let Some(p) = self.prod_rtx.as_mut() {
            p.restir_cfg = cfg;
        }
    }

    pub fn restir_di_config(&self) -> crate::restir_di::RestirDiConfig {
        self.prod_rtx.as_ref().map(|p| p.restir_cfg.clone()).unwrap_or_default()
    }
}

/// Mandato 34 WS26: live Vulkan validation layer message counters.
#[derive(Default)]
struct ValidationCounters {
    errors: std::sync::atomic::AtomicU64,
    warnings: std::sync::atomic::AtomicU64,
    perf: std::sync::atomic::AtomicU64,
}

unsafe extern "system" fn vulkan_debug_utils_callback(
    severity: vk::DebugUtilsMessageSeverityFlagsEXT,
    msg_type: vk::DebugUtilsMessageTypeFlagsEXT,
    p_callback_data: *const vk::DebugUtilsMessengerCallbackDataEXT<'_>,
    p_user_data: *mut std::ffi::c_void,
) -> vk::Bool32 {
    use std::sync::atomic::Ordering::Relaxed;
    if !p_user_data.is_null() {
        let c = &*(p_user_data as *const ValidationCounters);
        if severity.contains(vk::DebugUtilsMessageSeverityFlagsEXT::ERROR) {
            let n = c.errors.fetch_add(1, Relaxed);
            if n < 32 && !p_callback_data.is_null() && !(*p_callback_data).p_message.is_null() {
                let msg = CStr::from_ptr((*p_callback_data).p_message).to_string_lossy();
                eprintln!("[VK_VALIDATION][ERROR #{n}] {msg}");
            }
        } else if msg_type.contains(vk::DebugUtilsMessageTypeFlagsEXT::PERFORMANCE) {
            let n = c.perf.fetch_add(1, Relaxed);
            if n < 16 && !p_callback_data.is_null() && !(*p_callback_data).p_message.is_null() {
                let msg = CStr::from_ptr((*p_callback_data).p_message).to_string_lossy();
                eprintln!("[VK_VALIDATION][PERF #{n}] {msg}");
            }
        } else if severity.contains(vk::DebugUtilsMessageSeverityFlagsEXT::WARNING) {
            let n = c.warnings.fetch_add(1, Relaxed);
            if n < 16 && !p_callback_data.is_null() && !(*p_callback_data).p_message.is_null() {
                let msg = CStr::from_ptr((*p_callback_data).p_message).to_string_lossy();
                eprintln!("[VK_VALIDATION][WARN #{n}] {msg}");
            }
        }
    }
    vk::FALSE
}

/// Mandato 34 WS25/WS27: what a scene unload released.
#[derive(Debug, Clone, Copy, Default, serde::Serialize, serde::Deserialize)]
pub struct SceneReleaseReport {
    pub meshes_evicted: usize,
    /// Mesh VB/IB bytes scheduled on the fence-backed deferred deletion queue.
    pub mesh_bytes: u64,
    /// RTX BLAS/TLAS/triangle buffer bytes released.
    pub accel_bytes: u64,
}

/// Mandato 34 WS27: adaptive VRAM budget tier derived from real `VK_EXT_memory_budget` (or physical heap size)
/// with mandatory OS headroom (never consumes 100% of physical VRAM).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum VramTier {
    Tier4Gb,
    Tier6Gb,
    Tier8Gb,
    Tier12Gb,
    Tier16Gb,
    Tier16PlusGb,
}

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct VramBudgetProfile {
    pub tier: VramTier,
    /// Total budget reported by OS/heap (MiB).
    pub reported_budget_mib: u64,
    /// Safe engine ceiling after reserving >=15% OS headroom (MiB).
    pub engine_ceiling_mib: u64,
    pub texture_pool_mib: u64,
    pub geometry_pool_mib: u64,
    pub rtx_accel_pool_mib: u64,
    pub max_texture_dim: u32,
    pub recommended_4k_allowed: bool,
}

impl VramBudgetProfile {
    pub fn from_device_local_bytes(budget_bytes: u64) -> Self {
        let mib = budget_bytes / (1024 * 1024);
        // Reserve 15% (minimum 512 MiB) for WDDM / OS compositor / other apps.
        let headroom = (mib * 15 / 100).max(512).min(mib / 2);
        let ceiling = mib.saturating_sub(headroom);
        let (tier, max_tex, allow_4k) = if mib <= 4_608 {
            (VramTier::Tier4Gb, 1024, false)
        } else if mib <= 6_656 {
            (VramTier::Tier6Gb, 2048, false)
        } else if mib <= 9_216 {
            (VramTier::Tier8Gb, 2048, false)
        } else if mib <= 13_312 {
            (VramTier::Tier12Gb, 4096, true)
        } else if mib <= 17_408 {
            (VramTier::Tier16Gb, 4096, true)
        } else {
            (VramTier::Tier16PlusGb, 8192, true)
        };
        Self {
            tier,
            reported_budget_mib: mib,
            engine_ceiling_mib: ceiling,
            texture_pool_mib: ceiling * 45 / 100,
            geometry_pool_mib: ceiling * 20 / 100,
            rtx_accel_pool_mib: ceiling * 25 / 100,
            max_texture_dim: max_tex,
            recommended_4k_allowed: allow_4k,
        }
    }
}

/// Mandato 34 WS27: one Vulkan memory heap as reported by `VK_EXT_memory_budget`.
#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct GpuHeapBudget {
    pub heap_index: u32,
    pub device_local: bool,
    pub size_bytes: u64,
    /// OS-provided budget for this process (accounts for other applications' usage).
    pub budget_bytes: u64,
    /// Memory currently used by this process on the heap (all allocations, not only engine counters).
    pub usage_bytes: u64,
}

/// Mandato 30 §2 & §25: Verifiable native offscreen Raster benchmark metrics.
#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct OffscreenRasterBenchmarkMetrics {
    pub requested_width: u32,
    pub requested_height: u32,
    pub actual_width: u32,
    pub actual_height: u32,
    pub swapchain_clamped: bool,
    pub pixels_rendered: u64,
    pub draw_calls: u32,
    pub triangles_submitted: u64,
    pub avg_gpu_ms: f64,
    pub p50_gpu_ms: f64,
    pub p95_gpu_ms: f64,
    pub p99_gpu_ms: f64,
    pub avg_cpu_record_ms: f64,
    pub effective_gpu_fps: f64,
    pub low_1pct_gpu_fps: f64,
    pub vram_allocated_mb: f64,
}

fn pipeline_cache_header_matches(bytes: &[u8], properties: &vk::PhysicalDeviceProperties) -> bool {
    // VkPipelineCacheHeaderVersionOne: all integers are 32-bit and little-endian.
    const HEADER_SIZE: usize = 16 + vk::UUID_SIZE;
    bytes.len() >= HEADER_SIZE
        && bytes[0..4] == (HEADER_SIZE as u32).to_le_bytes()
        && bytes[4..8] == vk::PipelineCacheHeaderVersion::ONE.as_raw().to_le_bytes()
        && bytes[8..12] == properties.vendor_id.to_le_bytes()
        && bytes[12..16] == properties.device_id.to_le_bytes()
        && bytes[16..HEADER_SIZE] == properties.pipeline_cache_uuid
}

#[cfg(test)]
mod m34_vram_tier_tests {
    use super::*;

    #[test]
    fn vram_budget_profiles_cover_all_six_tiers_with_os_headroom() {
        let gib = 1024u64 * 1024 * 1024;
        let cases = [
            (4 * gib, VramTier::Tier4Gb, 1024, false),
            (6 * gib, VramTier::Tier6Gb, 2048, false),
            (8 * gib, VramTier::Tier8Gb, 2048, false),
            (12 * gib, VramTier::Tier12Gb, 4096, true),
            (16 * gib, VramTier::Tier16Gb, 4096, true),
            (24 * gib, VramTier::Tier16PlusGb, 8192, true),
        ];
        for (bytes, expected_tier, expected_dim, expected_4k) in cases {
            let p = VramBudgetProfile::from_device_local_bytes(bytes);
            assert_eq!(p.tier, expected_tier);
            assert_eq!(p.max_texture_dim, expected_dim);
            assert_eq!(p.recommended_4k_allowed, expected_4k);
            // Must always reserve >=15% OS headroom
            assert!(
                p.engine_ceiling_mib * 100 <= p.reported_budget_mib * 85 + 100,
                "OS headroom violated for {:?}",
                p
            );
            assert!(
                p.texture_pool_mib + p.geometry_pool_mib + p.rtx_accel_pool_mib
                    <= p.engine_ceiling_mib
            );
        }
    }
}

#[cfg(test)]
mod pipeline_cache_tests {
    use super::*;

    #[test]
    fn pipeline_cache_header_filters_truncation_and_foreign_devices() {
        let props = vk::PhysicalDeviceProperties {
            vendor_id: 0x10de,
            device_id: 0x2d04,
            pipeline_cache_uuid: [0xa7; vk::UUID_SIZE],
            ..Default::default()
        };
        let mut cache = vec![0; 32];
        cache[..4].copy_from_slice(&32u32.to_le_bytes());
        cache[4..8].copy_from_slice(&1u32.to_le_bytes());
        cache[8..12].copy_from_slice(&props.vendor_id.to_le_bytes());
        cache[12..16].copy_from_slice(&props.device_id.to_le_bytes());
        cache[16..].copy_from_slice(&props.pipeline_cache_uuid);
        assert!(pipeline_cache_header_matches(&cache, &props));
        assert!(!pipeline_cache_header_matches(&cache[..31], &props));
        for offset in [0, 4, 8, 12, 16] {
            cache[offset] ^= 1;
            assert!(!pipeline_cache_header_matches(&cache, &props));
            cache[offset] ^= 1;
        }
    }
}
