//! Mandato 21â€“35 â€” Production Realtime `DEVICE_LOCAL` Hybrid/Full RTX Engine (Shared BLAS + Multi-Instance TLAS).
//!
//! Mandato 35 Fase E (`WS07`, `WS09`, `WS10`, `WS12`, `WS15`â€“`WS17`, `WS20`â€“`WS26`, `WS39`) Architecture:
//! 1. **Shared Per-Mesh Compacted BLAS Cache (`WS21`, `WS23`)**: Each unique `MeshData` is uploaded, built with
//!    `PREFER_FAST_TRACE | ALLOW_COMPACTION`, queried via `ACCELERATION_STRUCTURE_COMPACTED_SIZE_KHR`, compacted
//!    on GPU via `CopyAccelerationStructureModeKHR::COMPACT`, and its temporary build inputs are freed immediately.
//! 2. **Multi-Instance Hardware TLAS (`WS22`)**: Arbitrary instances (`1..10,000+`) reference shared compacted
//!    BLAS handles with row-major 3x4 `VkTransformMatrixKHR`, per-instance `FORCE_OPAQUE` vs `FORCE_NO_OPAQUE`,
//!    `RtxInstanceGpu` (`M^{-T}` normal matrix, material override index, stable `EntityId` SVGF history key),
//!    canonical `ProdMatGpu` (`CanonicalMaterialSemantic`), and `RtxLightGpu` (up to 64 punctual/area lights).
//! 3. **4-Tier Incremental Update Engine (`WS24`, `WS26`)**:
//!    - Tier 0/1 (Camera / Light / Settings): 0 BLAS builds, 0 TLAS builds, 0 buffer uploads.
//!    - Tier 2 (Material / Texture edit): updates `ProdMatGpu` & textures only â€” 0 BLAS builds, 0 TLAS builds.
//!    - Tier 3 (Transform / Instance spawn / despawn / opacity flag toggle): fast TLAS-only rebuild â€” 0 BLAS builds.
//!    - Tier 4 (New unique mesh geometry): builds & hardware-compacts only uncached meshes, reusing cached BLASes.
//!    Fast decoupled world/material signatures detect direct ECS, Editor, Script, and `EngineCommand` mutations
//!    with zero stale cache risk.
//! 4. **1024-Slot Bindless Texture Pool (`WS07`, `WS36`)**: Eliminates the 128-slot overflow that caused white
//!    untextured asphalt on dense scenes (`Cozy Stone Village House.glb`).
//! 5. **2-Interface Dielectric Refraction, Beer-Lambert Absorption & Transparent Shadows (`WS16`, `WS17`)**:
//!    Closed 3D glass refracts into the interior, attenuates by `exp(-sigma_a * t)`, and refracts (or TIR-reflects)
//!    out through the exit backface; single-sided architectural glass and `Translucent` surfaces pass straight
//!    through cleanly; shadow rays attenuate through non-opaque glass in a single `rayQuery`.

use super::resource_manager::{AllocatedBuffer, AllocatedImage, VulkanMemoryManager};
use crate::shaders::{compile_wgsl_to_spirv, compile_wgsl_to_spirv_rtx};
use crate::texture_coverage::{alpha_coverage_cutoff, coverage_mips};
use crate::texture_path::resolve_material_texture_path;
use crate::unified_scene::CanonicalMaterialSemantic;
use crate::view_mode::{RenderSettings, ViewportMode};
use crate::vulkan_helpers::create_rgba_texture_with_format;
use anyhow::{Context, Result};
use ash::vk;
use bytemuck::{Pod, Zeroable};
use engine_core::camera::Camera;
use engine_core::material::{MaterialBlendMode, MaterialSampler};
use engine_core::mesh::MeshData;
use engine_core::world::{EntityId, LightKind};
use engine_core::EngineContext;
use glam::{Mat3, Mat4, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

/// Mandato 35 WS07/WS36: Raised from 128 -> 1024 slots so multi-hundred-texture scenes never overflow to slot 0.
pub const RT_TEXTURE_DESCRIPTOR_COUNT: u32 = 1024;
/// Reserved descriptor slot for native equirectangular `R16G16B16A16_SFLOAT` `.hdr`/`.exr` IBL.
pub const RT_HDRI_TEXTURE_SLOT: u32 = 1023;
const RT_SAMPLER_DESCRIPTOR_COUNT: u32 = 16;
const MAX_RTX_LIGHTS: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum RtxProductionMode {
    #[default]
    Raster,
    HybridRtxRealtime,
    FullRtReference,
}

impl RtxProductionMode {
    pub const ALL: [Self; 3] = [Self::Raster, Self::HybridRtxRealtime, Self::FullRtReference];
    pub fn label(self) -> &'static str {
        match self {
            Self::Raster => "Raster (Fallback)",
            Self::HybridRtxRealtime => "Hybrid RTX (Realtime 1-SPP + Temporal)",
            Self::FullRtReference => "Full RT Reference (Multi-SPP)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum RayBudgetPreset {
    #[default]
    Performance1Spp,
    Balanced,
    HighQuality,
    Adaptive60Fps,
}

impl RayBudgetPreset {
    pub const ALL: [Self; 4] = [
        Self::Performance1Spp,
        Self::Balanced,
        Self::HighQuality,
        Self::Adaptive60Fps,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Performance1Spp => "1-SPP Performance (60 FPS Target)",
            Self::Balanced => "Balanced (2-SPP)",
            Self::HighQuality => "High Quality (4-SPP)",
            Self::Adaptive60Fps => "Adaptive (16.67ms Budget)",
        }
    }
    pub fn sample_counts(self) -> (u32, u32, u32, f32) {
        match self {
            Self::Performance1Spp => (1, 1, 1, 0.55),
            Self::Balanced => (2, 2, 2, 0.72),
            Self::HighQuality => (4, 3, 4, 0.92),
            Self::Adaptive60Fps => (1, 1, 1, 0.62),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SceneParityDiagnostics {
    pub raster_active_mesh_entities: u32,
    pub rtx_extracted_entities: u32,
    pub unique_meshes_resolved_from_registry: u32,
    pub missing_meshes_in_registry: Vec<String>,
    pub parity_100_percent: bool,
    #[serde(default)]
    pub raster_material_entities: u32,
    #[serde(default)]
    pub unassigned_material_entities: u32,
    #[serde(default)]
    pub resolved_material_entities: u32,
    #[serde(default)]
    pub missing_materials: Vec<String>,
    #[serde(default)]
    pub assigned_texture_maps: u32,
    #[serde(default)]
    pub resolved_texture_maps: u32,
    #[serde(default)]
    pub missing_texture_paths: Vec<String>,
    #[serde(default)]
    pub texture_descriptor_overflow: u32,
    #[serde(default)]
    pub sampler_descriptor_overflow: u32,
    #[serde(default)]
    pub material_parity_100_percent: bool,
}

/// Mandato 35 WS20â€“WS25 & WS39: Real hardware RTX acceleration-structure & memory profiler telemetry.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RtxProfilerTelemetry {
    pub blas_unique_count: u32,
    pub tlas_count: u32,
    pub tlas_instance_count: u32,
    pub shared_mesh_count: u32,
    pub unique_mesh_triangles: u32,
    pub instanced_scene_triangles: u32,
    pub geometry_duplication_ratio: f32,
    pub blas_uncompacted_bytes: u64,
    pub blas_compacted_bytes: u64,
    pub blas_compaction_ratio: f32,
    pub tlas_bytes: u64,
    pub mesh_tri_arena_bytes: u64,
    pub instance_material_light_bytes: u64,
    pub scratch_pool_bytes: u64,
    pub texture_vram_bytes: u64,
    pub render_target_vram_bytes: u64,
    pub blas_cache_hits: u64,
    pub blas_cache_misses: u64,
    pub active_local_lights: u32,
    pub update_tier: String,
    pub cpu_prepare_ms: f64,
    pub last_blas_build_cpu_ms: f64,
    pub gpu_tlas_build_ms: f64,
    pub gpu_rayquery_ms: f64,
    pub gpu_temporal_denoise_ms: f64,
    pub gpu_hdr_resolve_ms: f64,
    pub gpu_total_ms: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RtxProductionFrameMetrics {
    #[serde(default)]
    pub temporal_reset_for_lighting: bool,
    #[serde(default)]
    pub dynamic_blas_builds: u32,
    #[serde(default)]
    pub dynamic_blas_refits: u32,
    pub width: u32,
    pub height: u32,
    pub dispatch_groups: [u32; 2],
    pub scene_triangles: u32,
    pub scene_entities: u32,
    pub blas_rebuilt_this_frame: bool,
    pub tlas_updated_this_frame: bool,
    pub gpu_blas_tlas_ms: f64,
    #[serde(default)]
    pub gpu_skin_morph_ms: f64,
    #[serde(default)]
    pub gpu_attribute_gather_ms: f64,
    #[serde(default)]
    pub gpu_dynamic_blas_ms: f64,
    #[serde(default)]
    pub gpu_tlas_ms: f64,
    pub gpu_rayquery_ms: f64,
    pub gpu_temporal_denoise_ms: f64,
    pub gpu_hdr_resolve_ms: f64,
    pub gpu_total_ms: f64,
    pub gpu_actual_rays_traced: u64,
    #[serde(default)]
    pub updated_probe_count: u32,
    #[serde(default)]
    pub gpu_dragon_gi_ms: f64,
    #[serde(default)]
    pub dragon_gi: crate::dragon_gi::DragonGiTelemetrySnapshot,
    #[serde(default)]
    pub restir_di: crate::restir_di::RestirDiTelemetry,
    pub gpu_texture_samples: u64,
    #[serde(default)]
    pub gpu_rejected_alpha_candidates: u64,
    pub gpu_texture_vram_bytes: u64,
    pub actual_rays_per_pixel: f64,
    pub device_local_vram_bytes: u64,
    pub blas_tlas_vram_bytes: u64,
    pub frame_index: u32,
    pub hdr_format: String,
    pub scene_parity: SceneParityDiagnostics,
    #[serde(default)]
    pub profiler: RtxProfilerTelemetry,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct RtxHitSample {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub radiance: [f32; 3],
    pub entity: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RtxTsrReconstructedFrameMetrics {
    pub internal_width: u32,
    pub internal_height: u32,
    pub output_width: u32,
    pub output_height: u32,
    pub internal_scale: f32,
    pub gpu_rtx_internal_ms: f64,
    pub gpu_tsr_reconstruct_ms: f64,
    pub gpu_total_ms: f64,
    pub reconstructed_fps: f64,
    pub internal_metrics: RtxProductionFrameMetrics,
}

/// Mesh-local triangle attributes (128 B/tri, uploaded ONCE per unique mesh across all instances!).
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct MeshTriGpu {
    p0: [f32; 4],           // xyz = local p0, w = uv2.x
    p1: [f32; 4],           // xyz = local p1, w = uv2.y
    p2: [f32; 4],           // xyz = local p2, w = 0.0
    n0: [f32; 4],           // xyz = local n0, w = 0.0
    n1: [f32; 4],           // xyz = local n1, w = 0.0
    n2: [f32; 4],           // xyz = local n2, w = 0.0
    uv01: [f32; 4],         // xy = uv0, zw = uv1
    colors_rgba8: [u32; 4], // x = pack4x8unorm(c0), y = pack4x8unorm(c1), z = pack4x8unorm(c2), w = 0
}
const _: () = assert!(std::mem::size_of::<MeshTriGpu>() == 128);

/// Per-instance GPU metadata (64 B/instance) indexed by `hit.instance_index`.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct RtxInstanceGpu {
    normal_col0: [f32; 4], // col 0 of M^{-T}
    normal_col1: [f32; 4], // col 1 of M^{-T}
    normal_col2: [f32; 4], // col 2 of M^{-T}
    meta: [u32; 4], // x = tri_offset, y = mat_index, z = stable_svgf_entity_id, w = pattern_id
}
const _: () = assert!(std::mem::size_of::<RtxInstanceGpu>() == 64);

/// Canonical per-material GPU buffer entry (112 B/material = 7 x vec4).
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct ProdMatGpu {
    raw_base_met: [f32; 4],      // rgb = raw base_color factor, w = metallic
    raw_emiss_rough: [f32; 4],   // rgb = raw emissive factor, w = effective_roughness
    f0_opacity: [f32; 4],        // rgb = canonical dielectric_f0, w = opacity
    trans_ior_cut_ao: [f32; 4], // x = transmission, y = ior, z = alpha_cutoff, w = ambient_occlusion
    atten_sigma_thick: [f32; 4], // rgb = Beer-Lambert sigma_a (m^-1), w = thickness
    cc_emstr_aniso: [f32; 4], // x = clearcoat, y = clearcoat_roughness, z = emissive_strength, w = anisotropy
    tex_and_flags: [u32; 4], // x = alb | (norm << 16), y = mr | (em << 16), z = sampler_bits, w = flags
}
const _: () = assert!(std::mem::size_of::<ProdMatGpu>() == 112);

/// Canonical local/area light entry (64 B/light = 4 x vec4).
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct RtxLightGpu {
    pos_range: [f32; 4], // xyz = world pos, w = range
    col_int: [f32; 4],   // rgb = linear color, w = calibrated intensity
    dir_kind: [f32; 4], // xyz = emission dir, w = kind (1=Point, 2=Spot, 3=Rect, 4=Disk, 5=Sphere, 6=Tube)
    cone_phys: [f32; 4], // x = cos_inner/hw, y = cos_outer/hh, z = source_radius, w = flags_bits_as_f32
}
const _: () = assert!(std::mem::size_of::<RtxLightGpu>() == 64);

enum RtTextureAllocation {
    Dedicated(vk::Image, vk::DeviceMemory, vk::ImageView),
    Managed(AllocatedImage),
}

struct RtTextureImage {
    allocation: RtTextureAllocation,
    size_bytes: u64,
}

impl RtTextureImage {
    fn view(&self) -> vk::ImageView {
        match &self.allocation {
            RtTextureAllocation::Dedicated(_, _, view) => *view,
            RtTextureAllocation::Managed(image) => image.view,
        }
    }

    unsafe fn free(self, device: &ash::Device, mem: &mut VulkanMemoryManager) {
        match self.allocation {
            RtTextureAllocation::Dedicated(image, memory, view) => {
                device.destroy_image_view(view, None);
                device.destroy_image(image, None);
                device.free_memory(memory, None);
            }
            RtTextureAllocation::Managed(image) => mem.free_image_immediate(device, image),
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct ProdParamsGpu {
    cam_pos: [f32; 4],
    cam_right: [f32; 4],
    cam_up: [f32; 4],
    cam_fwd: [f32; 4],
    prev_view_proj: [[f32; 4]; 4],
    sun_dir_int: [f32; 4],
    sun_col_rad: [f32; 4],
    sky_col_gi: [f32; 4],
    ground_col_ao: [f32; 4],
    area_pos_rad: [f32; 4],
    area_col_int: [f32; 4],
    area_size_on: [f32; 4],
    point_pos_rad: [f32; 4],
    point_col_int: [f32; 4],
    point_phys_cfg: [f32; 4],
    spot_pos_rad: [f32; 4],
    spot_col_int: [f32; 4],
    spot_dir_fog: [f32; 4],
    spot_cone_phys: [f32; 4],
    grading_wb_con: [f32; 4],
    grading_lift_vib: [f32; 4],
    grading_gam_vig: [f32; 4],
    grading_gain_tm: [f32; 4],
    dims_flags: [u32; 4],
    geometry_bases: [u32; 4], // x=light_count, y=instance_count, z=material_count, w=tone_mapper_id
    budget_cfg: [u32; 4],
    prev_cam_pos: [f32; 4], // xyz=prev_eye, w=saturation
    hdri_cfg: [f32; 4],
}
const _: () = assert!(std::mem::size_of::<ProdParamsGpu>() == 496);

const PROD_RT_WGSL: &str = concat!(
    r#"
enable wgpu_ray_query;

struct MeshTri {
    p0: vec4<f32>,
    p1: vec4<f32>,
    p2: vec4<f32>,
    n0: vec4<f32>,
    n1: vec4<f32>,
    n2: vec4<f32>,
    uv01: vec4<f32>,
    colors_rgba8: vec4<u32>,
};

struct RtxInstance {
    normal_col0: vec4<f32>,
    normal_col1: vec4<f32>,
    normal_col2: vec4<f32>,
    inst_ids: vec4<u32>,
};

struct ProdMat {
    raw_base_met: vec4<f32>,
    raw_emiss_rough: vec4<f32>,
    f0_opacity: vec4<f32>,
    trans_ior_cut_ao: vec4<f32>,
    atten_sigma_thick: vec4<f32>,
    cc_emstr_aniso: vec4<f32>,
    tex_and_flags: vec4<u32>,
};

struct RtxLight {
    pos_range: vec4<f32>,
    col_int: vec4<f32>,
    dir_kind: vec4<f32>,
    cone_phys: vec4<f32>,
};

struct ProdParams {
    cam_pos: vec4<f32>,
    cam_right: vec4<f32>,
    cam_up: vec4<f32>,
    cam_fwd: vec4<f32>,
    prev_view_proj: mat4x4<f32>,
    sun_dir_int: vec4<f32>,
    sun_col_rad: vec4<f32>,
    sky_col_gi: vec4<f32>,
    ground_col_ao: vec4<f32>,
    area_pos_rad: vec4<f32>,
    area_col_int: vec4<f32>,
    area_size_on: vec4<f32>,
    point_pos_rad: vec4<f32>,
    point_col_int: vec4<f32>,
    point_phys_cfg: vec4<f32>,
    spot_pos_rad: vec4<f32>,
    spot_col_int: vec4<f32>,
    spot_dir_fog: vec4<f32>,
    spot_cone_phys: vec4<f32>,
    grading_wb_con: vec4<f32>,
    grading_lift_vib: vec4<f32>,
    grading_gam_vig: vec4<f32>,
    grading_gain_tm: vec4<f32>,
    dims_flags: vec4<u32>,
    geometry_bases: vec4<u32>,
    budget_cfg: vec4<u32>,
    prev_cam_pos: vec4<f32>,
    hdri_cfg: vec4<f32>,
};

@group(0) @binding(0) var tlas: acceleration_structure;
@group(0) @binding(1) var<storage, read> params: ProdParams;
@group(0) @binding(2) var<storage, read> mesh_tris: array<MeshTri>;
@group(0) @binding(3) var<storage, read_write> hdr_fp16_out: array<vec2<u32>>;
@group(0) @binding(4) var<storage, read_write> gbuf_curr: array<vec4<u32>>;
@group(0) @binding(5) var<storage, read_write> hit_positions: array<vec4<f32>>;
@group(0) @binding(6) var<storage, read_write> ray_counter: array<atomic<u32>>;
@group(0) @binding(7) var<storage, read_write> albedo_fp16_out: array<vec2<u32>>;
@group(0) @binding(8) var pbr_textures: binding_array<texture_2d<f32>, 1024>;
@group(0) @binding(9) var pbr_samplers: binding_array<sampler, 16>;
@group(0) @binding(10) var<storage, read> instances: array<RtxInstance>;
@group(0) @binding(11) var<storage, read> materials: array<ProdMat>;
@group(0) @binding(12) var<storage, read> lights: array<RtxLight>;
@group(0) @binding(13) var<storage, read> dgi_hdr: DragonGiHeaderGpu;
@group(0) @binding(14) var<storage, read_write> dgi_sched: DragonGiScheduleGpu;
@group(0) @binding(15) var<storage, read_write> dgi_probes: array<DragonGiProbeGpu>;
@group(0) @binding(16) var<storage, read_write> dgi_rc: array<RadianceCacheCellGpu>;

const PI: f32 = 3.14159265359;

// ============================================================================
// MANDATO 48 WS14 — SHARED WORLD-SPACE SPATIAL-HASH RADIANCE CACHE (GPU)
// ============================================================================
struct RcKeyInfo {
    base_slot: u32,
    tag: u32,
    cell_center: vec3<f32>,
    cell_size: f32,
    oct_lod: u32,
};

fn dgi_rc_make_key(pos: vec3<f32>, n: vec3<f32>) -> RcKeyInfo {
    let dist_cam = distance(pos, dgi_hdr.rc_and_cam.yzw);
    let lod = u32(clamp(floor(log2(max(dist_cam * 0.11, 1.0))), 0.0, 4.0));
    let cell_size = clamp(dgi_hdr.rc_and_cam.x, 0.20, 0.36) * f32(1u << lod);
    // Offset along normal so opposing faces of thin walls land in strictly disjoint spatial cells!
    let p_off = pos + n * (0.28 * cell_size);
    let c = vec3<i32>(floor(p_off / cell_size));
    let oct = select(0u, 1u, n.x >= 0.0)
        | select(0u, 2u, n.y >= 0.0)
        | select(0u, 4u, n.z >= 0.0);
    let h1 = (bitcast<u32>(c.x) * 73856093u)
        ^ (bitcast<u32>(c.y) * 19349663u)
        ^ (bitcast<u32>(c.z) * 83492791u)
        ^ (oct * 2654435761u)
        ^ (lod * 374761393u);
    let tag = max(dgi_pcg(h1 ^ 0x9E3779B9u), 1u);
    let base_slot = dgi_pcg(h1) & DGI_RC_MASK;
    let center = (vec3<f32>(c) + vec3<f32>(0.5)) * cell_size;
    return RcKeyInfo(base_slot, tag, center, cell_size, oct | (lod << 8u));
}

fn dgi_rc_fast_peek(pos: vec3<f32>, n: vec3<f32>) -> vec4<f32> {
    if ((dgi_hdr.flags_frame.x & 4u) == 0u) {
        return vec4<f32>(0.0);
    }
    let k = dgi_rc_make_key(pos, n);
    let slot = k.base_slot;
    if (atomicLoad(&dgi_rc[slot].tag_key) == k.tag) {
        let sp = vec3<f32>(
            bitcast<f32>(atomicLoad(&dgi_rc[slot].wx_bits)),
            bitcast<f32>(atomicLoad(&dgi_rc[slot].wy_bits)),
            bitcast<f32>(atomicLoad(&dgi_rc[slot].wz_bits)),
        );
        if (abs(dot(pos - sp, n)) <= 0.14 * k.cell_size && distance(pos, sp) <= 0.65 * k.cell_size) {
            if ((k.base_slot & 7u) == 0u) { atomicAdd(&dgi_sched.rc_telemetry[0], 1u); }
            let rg = unpack2x16float(atomicLoad(&dgi_rc[slot].rad_rg));
            let bc = unpack2x16float(atomicLoad(&dgi_rc[slot].rad_b_conf));
            return vec4<f32>(max(vec3<f32>(rg.x, rg.y, bc.x), vec3<f32>(0.0)), clamp(bc.y, 0.0, 1.0));
        }
    }
    if ((k.base_slot & 7u) == 0u) { atomicAdd(&dgi_sched.rc_telemetry[1], 1u); }
    return vec4<f32>(0.0);
}

fn pack_hdr16(c: vec3<f32>) -> vec2<u32> {
    let clamped = clamp(c, vec3<f32>(0.0), vec3<f32>(65000.0));
    return vec2<u32>(pack2x16float(clamped.rg), pack2x16float(vec2<f32>(clamped.b, 1.0)));
}

fn pack_hdr16_w(c: vec3<f32>, w: f32) -> vec2<u32> {
    let clamped = clamp(c, vec3<f32>(0.0), vec3<f32>(65000.0));
    return vec2<u32>(pack2x16float(clamped.rg), pack2x16float(vec2<f32>(clamped.b, w)));
}

fn probe_emissive_filter(e: vec3<f32>) -> vec3<f32> {
    if ((params.dims_flags.w & 1024u) != 0u && dot(e, vec3<f32>(0.2126, 0.7152, 0.0722)) >= 0.5) { return vec3<f32>(0.0); }
    return e;
}

fn clamp_secondary_firefly(c: vec3<f32>, max_luma: f32) -> vec3<f32> {
    let l = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
    if (l > max_luma && l > 0.0001) {
        return c * (max_luma / l);
    }
    return max(c, vec3<f32>(0.0));
}

fn pcg_hash(v_in: u32) -> u32 {
    let state = v_in * 747796405u + 2891336453u;
    let word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return (word >> 22u) ^ word;
}

fn r2_jitter(px: vec2<u32>, frame: u32, salt: u32) -> vec2<f32> {
    let n = f32((frame * 13u + salt * 7u) & 1023u);
    let h = f32(pcg_hash(px.x * 1664525u + px.y * 1013904223u + salt * 374761393u) & 65535u) / 65536.0;
    let u1 = fract(0.754877666 * n + h + f32(px.x & 15u) * 0.0625);
    let u2 = fract(0.569840291 * n + fract(h * 1.6180339) + f32(px.y & 15u) * 0.0625);
    return vec2<f32>(u1, u2);
}

fn rand01(seed: ptr<function, u32>) -> f32 {
    *seed = pcg_hash(*seed);
    return f32(*seed) / 4294967295.0;
}

fn build_onb(n: vec3<f32>) -> mat3x3<f32> {
    let up = select(vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(1.0, 0.0, 0.0), abs(n.y) > 0.92);
    let t = normalize(cross(up, n));
    let b = cross(n, t);
    return mat3x3<f32>(t, b, n);
}

fn sample_cosine_hemisphere(n: vec3<f32>, u1: f32, u2: f32) -> vec3<f32> {
    let r = sqrt(max(u1, 0.0));
    let phi = 2.0 * PI * u2;
    let local = vec3<f32>(r * cos(phi), r * sin(phi), sqrt(max(0.0, 1.0 - u1)));
    return normalize(build_onb(n) * local);
}

fn sample_ggx_half(n: vec3<f32>, roughness: f32, u1: f32, u2: f32) -> vec3<f32> {
    let a = max(roughness * roughness, 0.002);
    let phi = 2.0 * PI * u2;
    let cos_theta = sqrt((1.0 - u1) / max(1.0 + (a * a - 1.0) * u1, 0.0001));
    let sin_theta = sqrt(max(0.0, 1.0 - cos_theta * cos_theta));
    return normalize(build_onb(n) * vec3<f32>(sin_theta * cos(phi), sin_theta * sin(phi), cos_theta));
}

fn burley_diffuse_factor(ndv: f32, ndl: f32, hdv: f32, roughness: f32) -> f32 {
    let fd90 = 0.5 + 2.0 * hdv * hdv * roughness;
    let fl = 1.0 + (fd90 - 1.0) * pow(clamp(1.0 - ndl, 0.0, 1.0), 5.0);
    let fv = 1.0 + (fd90 - 1.0) * pow(clamp(1.0 - ndv, 0.0, 1.0), 5.0);
    return fl * fv;
}

fn tri_uv2(tri: MeshTri) -> vec2<f32> {
    return vec2<f32>(tri.p0.w, tri.p1.w);
}

fn interpolate_uv(tri: MeshTri, bary: vec2<f32>) -> vec2<f32> {
    let b0 = 1.0 - bary.x - bary.y;
    return tri.uv01.xy * b0 + tri.uv01.zw * bary.x + tri_uv2(tri) * bary.y;
}

fn interpolate_vertex_rgba(tri: MeshTri, bary: vec2<f32>) -> vec4<f32> {
    let b0 = 1.0 - bary.x - bary.y;
    let c0 = unpack4x8unorm(tri.colors_rgba8.x);
    let c1 = unpack4x8unorm(tri.colors_rgba8.y);
    let c2 = unpack4x8unorm(tri.colors_rgba8.z);
    return c0 * b0 + c1 * bary.x + c2 * bary.y;
}

fn mat_tex_slot(mat: ProdMat, slot: u32) -> u32 {
    if (slot == 0u) { return mat.tex_and_flags.x & 0xFFFFu; }
    if (slot == 1u) { return (mat.tex_and_flags.x >> 16u) & 0xFFFFu; }
    if (slot == 2u) { return mat.tex_and_flags.y & 0xFFFFu; }
    return (mat.tex_and_flags.y >> 16u) & 0xFFFFu;
}

fn mat_sampler_slot(mat: ProdMat, slot: u32) -> u32 {
    return (mat.tex_and_flags.z >> (4u * slot)) & 15u;
}

fn texture_lod_world(tri: MeshTri, dp1_world: vec3<f32>, dp2_world: vec3<f32>, texture_index: u32, ray_footprint_world: f32) -> f32 {
    if (texture_index == 0u) { return 0.0; }
    let uv0 = tri.uv01.xy;
    let uv1 = tri.uv01.zw;
    let uv2 = tri_uv2(tri);
    let duv1 = uv1 - uv0;
    let duv2 = uv2 - uv0;
    let det = duv1.x * duv2.y - duv1.y * duv2.x;
    if (abs(det) < 1e-8) { return 0.0; }
    let inv_det = 1.0 / det;
    let dpdu = (dp1_world * duv2.y - dp2_world * duv1.y) * inv_det;
    let dpdv = (dp2_world * duv1.x - dp1_world * duv2.x) * inv_det;
    let surface_area = length(cross(dpdu, dpdv));
    if (surface_area < 1e-12) { return 0.0; }
    let size = textureDimensions(pbr_textures[texture_index], 0);
    let texel_footprint = ray_footprint_world / surface_area
        * max(f32(size.x) * length(dpdv), f32(size.y) * length(dpdu));
    let max_lod = f32(max(textureNumLevels(pbr_textures[texture_index]), 1u) - 1u);
    return clamp(log2(max(texel_footprint, 1.0)), 0.0, max_lod);
}

var<workgroup> wg_rays: atomic<u32>;
var<workgroup> wg_tex: atomic<u32>;
var<private> local_tex_samples: u32 = 0u;

fn sample_pbr_texture(texture_index: u32, sampler_index: u32, uv: vec2<f32>, lod: f32) -> vec4<f32> {
    if (texture_index == 0u) { return vec4<f32>(1.0); }
    local_tex_samples = local_tex_samples + 1u;
    return textureSampleLevel(pbr_textures[texture_index], pbr_samplers[sampler_index], uv, lod);
}

struct RtMaterialSample {
    albedo: vec3<f32>,
    f0: vec3<f32>,
    roughness: f32,
    metallic: f32,
    emissive: vec3<f32>,
    normal: vec3<f32>,
    occlusion: f32,
    alpha: f32,
    transmission: f32,
    ior: f32,
    clearcoat: f32,
    clearcoat_roughness: f32,
    sigma_a: vec3<f32>,
    thickness: f32,
    blend_mode: u32,
    unlit: bool,
    thin_walled: bool,
    abbe: f32,
};

fn resolve_world_geom_normal(inst: RtxInstance, tri: MeshTri, bary: vec2<f32>, dp1_world: vec3<f32>, dp2_world: vec3<f32>, ray_dir: vec3<f32>) -> vec3<f32> {
    let w0 = 1.0 - bary.x - bary.y;
    let local_n = tri.n0.xyz * w0 + tri.n1.xyz * bary.x + tri.n2.xyz * bary.y;
    let n_mat = mat3x3<f32>(inst.normal_col0.xyz, inst.normal_col1.xyz, inst.normal_col2.xyz);
    let raw_wn = n_mat * local_n;
    let fallback_fn = cross(dp1_world, dp2_world);
    var n = select(
        select(vec3<f32>(0.0, 1.0, 0.0), normalize(fallback_fn), dot(fallback_fn, fallback_fn) > 1e-16),
        normalize(raw_wn),
        dot(raw_wn, raw_wn) > 1e-10
    );
    if (dot(n, ray_dir) > 0.0) { n = -n; }
    return n;
}

fn sample_hit_material(hit: RayIntersection, ray_dir: vec3<f32>, footprint: f32) -> RtMaterialSample {
    let inst = instances[hit.instance_index];
    let tri = mesh_tris[inst.inst_ids.x + hit.primitive_index];
    let mat = materials[inst.inst_ids.y];
    let o2w_lin = mat3x3<f32>(hit.object_to_world[0], hit.object_to_world[1], hit.object_to_world[2]);
    let dp1_world = o2w_lin * (tri.p1.xyz - tri.p0.xyz);
    let dp2_world = o2w_lin * (tri.p2.xyz - tri.p0.xyz);
    let geom_n = resolve_world_geom_normal(inst, tri, hit.barycentrics, dp1_world, dp2_world, ray_dir);

    let uv = interpolate_uv(tri, hit.barycentrics);
    let vcol = interpolate_vertex_rgba(tri, hit.barycentrics);

    let alb_idx = mat_tex_slot(mat, 0u);
    let nrm_idx = mat_tex_slot(mat, 1u);
    let mr_idx = mat_tex_slot(mat, 2u);
    let em_idx = mat_tex_slot(mat, 3u);

    var normal = geom_n;
    if (nrm_idx != 0u) {
        let n_lod = texture_lod_world(tri, dp1_world, dp2_world, nrm_idx, footprint);
        let n_texel = sample_pbr_texture(nrm_idx, mat_sampler_slot(mat, 1u), uv, n_lod).rgb;
        let duv1 = tri.uv01.zw - tri.uv01.xy;
        let duv2 = tri_uv2(tri) - tri.uv01.xy;
        normal = perturb_material_normal(geom_n, decode_material_normal(n_texel), dp1_world, dp2_world, duv1, duv2);
    }

    var albedo_tex = vec4<f32>(1.0);
    if (alb_idx != 0u) {
        let a_lod = texture_lod_world(tri, dp1_world, dp2_world, alb_idx, footprint);
        albedo_tex = sample_pbr_texture(alb_idx, mat_sampler_slot(mat, 0u), uv, a_lod);
    }
    var mr_tex = vec4<f32>(1.0);
    if (mr_idx != 0u) {
        let m_lod = texture_lod_world(tri, dp1_world, dp2_world, mr_idx, footprint);
        mr_tex = sample_pbr_texture(mr_idx, mat_sampler_slot(mat, 2u), uv, m_lod);
    }
    var em_tex = vec4<f32>(1.0);
    if (em_idx != 0u && mat.cc_emstr_aniso.z > 0.0) {
        let e_lod = texture_lod_world(tri, dp1_world, dp2_world, em_idx, footprint);
        em_tex = sample_pbr_texture(em_idx, mat_sampler_slot(mat, 3u), uv, e_lod);
    }

    let flags = mat.tex_and_flags.w;
    let linear_factors = (flags & 1u) != 0u;
    let blend_mode = (flags >> 1u) & 3u;
    let unlit = (flags & 16u) != 0u;
    let has_packed_orm = (flags & 32u) != 0u;
    let thin_walled = (flags & 64u) != 0u;

    let base_albedo = material_albedo(mat.raw_base_met.xyz, vcol.rgb, albedo_tex.rgb, linear_factors);
    let base_emissive = material_emissive(mat.raw_emiss_rough.xyz, em_tex.rgb, mat.cc_emstr_aniso.z, linear_factors);
    let metallic = clamp(mat.raw_base_met.w * mr_tex.b, 0.0, 1.0);
    let roughness = clamp(mat.raw_emiss_rough.w * mr_tex.g, 0.045, 1.0);
    let orm_ao = select(1.0, clamp(mr_tex.r, 0.08, 1.0), has_packed_orm && mr_idx != 0u);
    let occ = clamp(mat.trans_ior_cut_ao.w * orm_ao, 0.08, 1.0);
    let f0 = mix(mat.f0_opacity.xyz, base_albedo, metallic);
    let surf_alpha = material_surface_alpha(mat.f0_opacity.w, vcol.a, albedo_tex.a);

    return RtMaterialSample(
        base_albedo,
        f0,
        roughness,
        metallic,
        base_emissive,
        normal,
        occ,
        surf_alpha,
        mat.trans_ior_cut_ao.x,
        mat.trans_ior_cut_ao.y,
        mat.cc_emstr_aniso.x,
        mat.cc_emstr_aniso.y,
        mat.atten_sigma_thick.xyz,
        mat.atten_sigma_thick.w,
        blend_mode,
        unlit,
        thin_walled,
        f32((flags >> 8u) & 65535u) * 0.01,
    );
}

fn eval_physical_sky(dir: vec3<f32>) -> vec3<f32> {
    let d = normalize(dir);
    if (params.hdri_cfg.x > 0.5) {
        let ang = params.hdri_cfg.y;
        let ca = cos(ang);
        let sa = sin(ang);
        let rd = vec3<f32>(d.x * ca - d.z * sa, d.y, d.x * sa + d.z * ca);
        let u = fract(atan2(rd.z, rd.x) * (0.5 / PI) + 0.5);
        let v = acos(clamp(rd.y, -1.0, 1.0)) / PI;
        let hdr = textureSampleLevel(pbr_textures[1023u], pbr_samplers[0u], vec2<f32>(u, v), 0.0).rgb;
        return max(hdr * max(params.hdri_cfg.z, 0.01), vec3<f32>(0.0));
    }
    let sun_dir = normalize(params.sun_dir_int.xyz);
    let sun_col = params.sun_col_rad.xyz;
    let sun_int = max(params.sun_dir_int.w, 0.0);
    if (sun_int <= 0.0005) {
        return vec3<f32>(0.0);
    }
    let sky_energy = clamp(sun_int / 2.2, 0.0, 1.35);
    let sky_col = params.sky_col_gi.xyz;
    let up = d.y;
    let zenith = sky_col * vec3<f32>(0.36, 0.65, 1.32);
    let horizon = mix(sky_col * 1.25, sun_col * 0.80 + vec3<f32>(0.22, 0.24, 0.28), 0.36);
    let sky = mix(horizon, zenith, pow(clamp(up, 0.0, 1.0), 0.48));
    let lower_haze = mix(horizon * 0.88, sky_col * vec3<f32>(0.34, 0.42, 0.52), pow(clamp(-up, 0.0, 1.0), 0.55));
    var col = mix(lower_haze, sky, smoothstep(-0.08, 0.06, up));
    if (up > 0.02) {
        let p = d.xz / max(up + 0.16, 0.20);
        let c1 = sin(p.x * 1.5 + 0.5) * cos(p.y * 1.2 - 0.4);
        let c2 = sin(p.x * 3.1 - p.y * 2.3) * 0.45;
        let cloud = smoothstep(0.22, 0.82, (c1 + c2) * 0.5 + 0.38) * smoothstep(0.02, 0.26, up);
        col = mix(col, sun_col * 1.35 + sky_col * 0.42, cloud * 0.44);
    }
    let sdot = max(dot(d, sun_dir), 0.0);
    let mie = pow(sdot, 12.0) * 0.38 + pow(sdot, 160.0) * 4.0;
    let disc = smoothstep(0.9988, 0.9997, sdot) * 14.0;
    return max(col * sky_energy + sun_col * (mie + disc) * sun_int, vec3<f32>(0.0));
}

fn apply_procedural_pbr_detail(pos: vec3<f32>, albedo_in: vec3<f32>, rough_in: f32, pattern_id: u32) -> vec4<f32> {
    var alb = albedo_in;
    var rgh = rough_in;
    if (pattern_id == 1u) {
        let bx = abs(fract(pos.x * 1.8) - 0.5);
        let bz = abs(fract(pos.z * 1.8 + floor(pos.x * 1.8) * 0.5) - 0.5);
        let mortar = smoothstep(0.44, 0.49, max(bx, bz));
        let grain = sin(pos.x * 23.0 + pos.z * 19.0) * 0.04;
        alb = mix(alb * (1.0 + grain), alb * 0.48, mortar);
        rgh = mix(rgh, 0.94, mortar);
    } else if (pattern_id == 2u) {
        let grain = sin(pos.z * 16.0 + sin(pos.x * 9.0) * 1.8) * 0.07;
        alb = alb * (1.0 + grain);
        rgh = clamp(rgh + grain * 0.35, 0.06, 0.96);
    } else if (pattern_id == 4u) {
        let vein = pow(abs(sin(pos.x * 4.2 + pos.z * 3.1 + sin(pos.x * 8.5) * 0.8)), 10.0);
        alb = mix(alb, alb * 0.72, vein * 0.45);
        rgh = mix(rgh, rgh + 0.12, vein);
    } else {
        let micro = sin(pos.x * 18.0 + pos.z * 14.0) * cos(pos.y * 16.0 - pos.x * 11.0);
        alb = alb * (1.0 + micro * 0.032);
        rgh = clamp(rgh + micro * 0.03, 0.045, 0.98);
    }
    return vec4<f32>(clamp(alb, vec3<f32>(0.01), vec3<f32>(0.98)), rgh);
}

fn candidate_alpha(candidate: RayIntersection, mat: ProdMat, tri: MeshTri, lod: f32) -> f32 {
    let bary = candidate.barycentrics;
    let vcol_a = interpolate_vertex_rgba(tri, bary).a;
    let uv = interpolate_uv(tri, bary);
    let tex_a = sample_pbr_texture(mat_tex_slot(mat, 0u), mat_sampler_slot(mat, 0u), uv, lod).a;
    return material_surface_alpha(mat.f0_opacity.w, vcol_a, tex_a);
}

// Primary/reflection/refraction query: `FORCE_OPAQUE` instances commit in hardware.
// Skip invisible BLEND texels using the Raster coverage threshold; keep transmissive surfaces for refraction.
fn query_intersection(
    origin: vec3<f32>, dir: vec3<f32>, t_min: f32, t_max: f32,
    ray_flags: u32, cone_width: f32, cone_spread: f32,
) -> RayIntersection {
    var query: ray_query;
    rayQueryInitialize(&query, tlas, RayDesc(ray_flags, 0xFFu, t_min, t_max, origin, dir));
    while (rayQueryProceed(&query)) {
        let candidate = rayQueryGetCandidateIntersection(&query);
        if (candidate.kind == RAY_QUERY_INTERSECTION_TRIANGLE) {
            let inst = instances[candidate.instance_index];
            let mat = materials[inst.inst_ids.y];
            let blend_mode = (mat.tex_and_flags.w >> 1u) & 3u;
            if (blend_mode == 0u || (blend_mode == 2u && mat.trans_ior_cut_ao.x > 0.05)) {
                rayQueryConfirmIntersection(&query);
            } else {
                let tri = mesh_tris[inst.inst_ids.x + candidate.primitive_index];
                let o2w_lin = mat3x3<f32>(candidate.object_to_world[0], candidate.object_to_world[1], candidate.object_to_world[2]);
                let dp1_w = o2w_lin * (tri.p1.xyz - tri.p0.xyz);
                let dp2_w = o2w_lin * (tri.p2.xyz - tri.p0.xyz);
                let alb_idx = mat_tex_slot(mat, 0u);
                let lod = texture_lod_world(tri, dp1_w, dp2_w, alb_idx, cone_width + candidate.t * cone_spread);
                let cutoff = select(mat.trans_ior_cut_ao.z, 0.02, blend_mode == 2u);
                if (candidate_alpha(candidate, mat, tri, lod) >= cutoff) {
                    rayQueryConfirmIntersection(&query);
                } else {
                    atomicAdd(&ray_counter[2], 1u);
                }
            }
        }
    }
    return rayQueryGetCommittedIntersection(&query);
}

// WS16 Single-Query Transparent Shadow & AO Transmittance:
// Opaque instances terminate immediately; Masked foliage occludes when alpha >= cutoff;
// Glass / Translucent windows attenuate shadow transmittance by colored Beer-Lambert / opacity without blocking light!
fn trace_shadow_transmittance(origin: vec3<f32>, dir: vec3<f32>, t_min: f32, t_max: f32, local_rays: ptr<function, u32>) -> vec3<f32> {
    *local_rays = *local_rays + 1u;
    var trans = vec3<f32>(1.0);
    var query: ray_query;
    rayQueryInitialize(&query, tlas, RayDesc(RAY_FLAG_TERMINATE_ON_FIRST_HIT, 0xFFu, t_min, t_max, origin, dir));
    while (rayQueryProceed(&query)) {
        let candidate = rayQueryGetCandidateIntersection(&query);
        if (candidate.kind == RAY_QUERY_INTERSECTION_TRIANGLE) {
            let inst = instances[candidate.instance_index];
            let mat = materials[inst.inst_ids.y];
            let flags = mat.tex_and_flags.w;
            let blend_mode = (flags >> 1u) & 3u;
            let transmission = mat.trans_ior_cut_ao.x;
            if (transmission > 0.05) {
                // Mandato 46 WS07: Ray-Guided Colored Refractive Caustics + Fresnel Rim Focusing!
                // Smooth curved dielectric glass focuses light rays near the optical axis (`cos_inc -> 1`)
                // while grazing edges refract outward (Fresnel rim darkening), projecting real colored caustics!
                let d_eff = clamp(mat.atten_sigma_thick.w, 0.01, 0.25);
                let beer = exp(-mat.atten_sigma_thick.xyz * d_eff);
                let linear_f = (flags & 1u) != 0u;
                let base_lin = material_albedo(mat.raw_base_met.xyz, vec3<f32>(1.0), vec3<f32>(1.0), linear_f);
                let tint = mix(vec3<f32>(1.0), max(base_lin, vec3<f32>(0.08)), 0.45);
                let ior_c = clamp(mat.trans_ior_cut_ao.y, 1.02, 2.5);
                let tri_c = mesh_tris[inst.inst_ids.x + candidate.primitive_index];
                let o2w_c = mat3x3<f32>(candidate.object_to_world[0], candidate.object_to_world[1], candidate.object_to_world[2]);
                let fn_c = cross(o2w_c * (tri_c.p1.xyz - tri_c.p0.xyz), o2w_c * (tri_c.p2.xyz - tri_c.p0.xyz));
                let n_c = select(vec3<f32>(0.0, 1.0, 0.0), normalize(fn_c), dot(fn_c, fn_c) > 1e-12);
                let cos_inc = abs(dot(n_c, dir));
                let f_rim = f_dielectric_exact(cos_inc, 1.0 / ior_c);
                let smooth_g = clamp(1.0 - mat.raw_emiss_rough.w * 2.5, 0.0, 1.0);
                let focus_boost = 1.0 + pow(cos_inc, 5.0) * (ior_c - 1.0) * 2.4 * smooth_g;
                let caustic_att = (1.0 - f_rim * 0.78) * focus_boost;
                trans = trans * beer * tint * clamp(transmission * 0.92 + 0.05, 0.1, 0.96) * caustic_att;
                if (max(trans.r, max(trans.g, trans.b)) < 0.02) {
                    trans = vec3<f32>(0.0);
                    rayQueryConfirmIntersection(&query);
                }
            } else if (blend_mode == 2u) {
                let linear_f = (flags & 1u) != 0u;
                let base_lin = material_albedo(mat.raw_base_met.xyz, vec3<f32>(1.0), vec3<f32>(1.0), linear_f);
                let tri = mesh_tris[inst.inst_ids.x + candidate.primitive_index];
                let opacity = candidate_alpha(candidate, mat, tri, 0.0);
                let op = select(0.0, clamp(opacity, 0.0, 1.0), opacity >= 0.02);
                trans = trans * mix(vec3<f32>(1.0), base_lin, op * 0.5) * (1.0 - op);
                if (max(trans.r, max(trans.g, trans.b)) < 0.02) {
                    trans = vec3<f32>(0.0);
                    rayQueryConfirmIntersection(&query);
                }
            } else {
                let tri = mesh_tris[inst.inst_ids.x + candidate.primitive_index];
                if (candidate_alpha(candidate, mat, tri, 0.0) >= mat.trans_ior_cut_ao.z) {
                    trans = vec3<f32>(0.0);
                    rayQueryConfirmIntersection(&query);
                } else {
                    atomicAdd(&ray_counter[2], 1u);
                }
            }
        }
    }
    let committed = rayQueryGetCommittedIntersection(&query);
    if (committed.kind != RAY_QUERY_INTERSECTION_NONE) {
        return vec3<f32>(0.0);
    }
    return trans;
}

struct DirectSplit {
    diff: vec3<f32>,
    spec: vec3<f32>,
    sun_vis: f32,
};

fn eval_direct_split(
    pos: vec3<f32>,
    n: vec3<f32>,
    v: vec3<f32>,
    albedo: vec3<f32>,
    f0: vec3<f32>,
    metallic: f32,
    roughness: f32,
    transmission: f32,
    clearcoat: f32,
    clearcoat_roughness: f32,
    sh_spp: u32,
    enable_shadows: bool,
    seed: ptr<function, u32>,
    local_rays: ptr<function, u32>,
) -> DirectSplit {
    let ndv = max(dot(n, v), 0.001);
    let ms_comp = turquin_multiscatter_comp(ndv, roughness, f0);
    var total_diff = vec3<f32>(0.0);
    var total_spec = vec3<f32>(0.0);
    var sun_vis_scalar = 1.0;

    // 1. Directional Sun + Transparent-Aware RT Soft Shadows
    let sun_dir = normalize(params.sun_dir_int.xyz);
    let sun_int = params.sun_dir_int.w;
    let ndl = max(dot(n, sun_dir), 0.0);
    if (sun_int > 0.005 && ndl > 0.0005) {
        var sun_vis = vec3<f32>(1.0);
        if (enable_shadows && (params.dims_flags.w & 64u) == 0u) {
            let sun_onb = build_onb(sun_dir);
            let ang_rad = max(params.sun_col_rad.w, 0.02);
            var vis_acc = vec3<f32>(0.0);
            for (var s: u32 = 0u; s < sh_spp; s = s + 1u) {
                let r = sqrt(rand01(seed)) * ang_rad;
                let phi = 2.0 * PI * rand01(seed);
                let sdir = normalize(sun_onb * vec3<f32>(r * cos(phi), r * sin(phi), 1.0));
                vis_acc = vis_acc + trace_shadow_transmittance(pos + n * 0.004, sdir, 0.002, 180.0, local_rays);
            }
            sun_vis = vis_acc / f32(sh_spp);
        }
        sun_vis_scalar = dot(sun_vis, vec3<f32>(0.333333));
        let h = normalize(sun_dir + v);
        let ndh = max(dot(n, h), 0.0);
        let hdv = max(dot(h, v), 0.0);
        let f = f_schlick(hdv, f0);
        let spec = d_ggx(ndh, roughness) * v_smith_ggx_correlated(ndv, ndl, roughness) * f * ms_comp;
        let kd = (1.0 - metallic) * (1.0 - transmission);
        let diff_brdf = coupled_lambert_m48(ndv, ndl, roughness, f0);
        var cc_spec = vec3<f32>(0.0);
        var coat_atten = 1.0;
        if (clearcoat > 0.02) {
            let cc_r = clamp(clearcoat_roughness, 0.045, 0.6);
            let f_cc = (0.04 + 0.96 * pow(1.0 - hdv, 5.0)) * clearcoat;
            cc_spec = vec3<f32>(d_ggx(ndh, cc_r) * v_smith_ggx_correlated(ndv, ndl, cc_r) * f_cc);
            coat_atten = 1.0 - f_cc;
        }
        let li_sun = params.sun_col_rad.xyz * (sun_int * PI * 1.15) * sun_vis * ndl;
        total_diff += (kd * albedo * diff_brdf * coat_atten) * li_sun;
        total_spec += (spec * coat_atten + cc_spec) * li_sun;
    }

    // 2. Multi-Light Canonical Punctual & Area Lights (`@binding(12)`, up to 64 lights including all KHR_lights_punctual!)
    let light_count = min(params.geometry_bases.x, 64u);
    for (var li: u32 = 0u; li < light_count; li = li + 1u) {
        let lg = lights[li];
        let lint = lg.col_int.w;
        if (lint <= 0.0005) { continue; }
        let lpos = lg.pos_range.xyz;
        let lrange = max(lg.pos_range.w, 0.25);
        let kind = u32(lg.dir_kind.w + 0.5);
        let lflags = u32(lg.cone_phys.w + 0.5);
        let is_phys = (lflags & 1u) != 0u;
        let casts_sh = (lflags & 2u) != 0u;
        let two_sided = (lflags & 4u) != 0u;
        let sr = max(lg.cone_phys.z, 0.03);

        var sample_p = lpos;
        var ecos = 1.0;
        if (kind >= 3u) {
            let hw = max(lg.cone_phys.x, 0.05);
            let hh = max(lg.cone_phys.y, 0.05);
            let u1 = rand01(seed);
            let u2 = rand01(seed);
            let area_axis = normalize(lg.dir_kind.xyz + vec3<f32>(0.0, -1e-6, 0.0));
            let area_onb = build_onb(area_axis);
            if (kind == 3u) {
                sample_p = lpos + area_onb * vec3<f32>((u1 * 2.0 - 1.0) * hw, (u2 * 2.0 - 1.0) * hh, 0.0);
            } else if (kind == 4u) {
                let r_d = sqrt(u1) * hw;
                let phi_d = 2.0 * PI * u2;
                sample_p = lpos + area_onb * vec3<f32>(r_d * cos(phi_d), r_d * sin(phi_d), 0.0);
            } else if (kind == 5u) {
                let z_s = 1.0 - 2.0 * u1;
                let r_s = sqrt(max(1.0 - z_s * z_s, 0.0));
                let phi_s = 2.0 * PI * u2;
                sample_p = lpos + vec3<f32>(r_s * cos(phi_s), z_s, r_s * sin(phi_s)) * hw;
            } else {
                let phi_t = 2.0 * PI * u2;
                sample_p = lpos + area_onb * vec3<f32>((u1 * 2.0 - 1.0) * hw, hh * cos(phi_t), hh * sin(phi_t));
            }
        }

        // Emissive slab proxies are centred inside opaque geometry. End the
        // visibility segment on the receiver-facing surface, not inside it.
        if (kind == 3u && (lflags & 8u) != 0u) {
            let face = lg.dir_kind.xyz;
            sample_p += face * select(-lg.cone_phys.z, lg.cone_phys.z, dot(pos - lpos, face) > 0.0);
        }
        let to_l = sample_p - pos;
        let dist = length(to_l);
        if (dist >= lrange || dist <= 0.002) { continue; }
        let ldir = to_l / dist;
        let l_ndl = max(dot(n, ldir), 0.0);
        if (l_ndl <= 0.0005) { continue; }

        var cone = 1.0;
        if (kind == 2u) {
            let sfwd = normalize(lg.dir_kind.xyz + vec3<f32>(0.0, 1e-6, 0.0));
            let cos_ang = dot(-ldir, sfwd);
            cone = smoothstep(lg.cone_phys.y, max(lg.cone_phys.x, lg.cone_phys.y + 0.001), cos_ang);
            if (cone <= 0.0001) { continue; }
        } else if (kind == 3u || kind == 4u) {
            let afwd = normalize(lg.dir_kind.xyz + vec3<f32>(0.0, -1e-6, 0.0));
            let raw_e = dot(-ldir, afwd);
            ecos = select(max(raw_e, 0.0), abs(raw_e), two_sided);
            if (ecos <= 0.005) { continue; }
        }

        var att: f32;
        if (is_phys) {
            let ratio = dist / lrange;
            let ratio2 = ratio * ratio;
            let win = clamp(1.0 - ratio2 * ratio2, 0.0, 1.0);
            att = ((win * win) / select(max(dist * dist, sr * sr), dist * dist, kind == 3u || kind == 4u)) * cone * ecos;
        } else {
            let fall = clamp(1.0 - dist / lrange, 0.0, 1.0);
            att = ((fall * fall) / (1.0 + dist * dist * 0.16)) * cone * ecos;
        }

        let h = normalize(ldir + v);
        let ndh = max(dot(n, h), 0.0);
        let hdv = max(dot(h, v), 0.0);
        let f = f_schlick(hdv, f0);
        let eff_r = select(roughness, max(roughness, 0.06), kind >= 3u);
        let spec = d_ggx(ndh, eff_r) * v_smith_ggx_correlated(ndv, l_ndl, eff_r) * f * ms_comp;
        let kd = (1.0 - metallic) * (1.0 - transmission);
        let diff_brdf = coupled_lambert_m48(ndv, l_ndl, eff_r, f0);
        let scale = select(PI * 1.35, 1.0, is_phys);
        let li_base = lg.col_int.xyz * (lint * att * l_ndl * scale);
        let unsh_diff = kd * albedo * diff_brdf * li_base;
        let diffuse_only = (lflags & 8u) != 0u;
        let unsh_spec = select(spec * li_base, vec3<f32>(0.0), diffuse_only);
        let unshadowed = unsh_diff + unsh_spec;

        var vis = vec3<f32>(1.0);
        if (enable_shadows && casts_sh && max(unshadowed.r, max(unshadowed.g, unshadowed.b)) > 0.002) {
            vis = trace_shadow_transmittance(pos + n * 0.005, ldir, 0.003, max(dist - 0.03, 0.01), local_rays);
        }
        total_diff += unsh_diff * vis;
        total_spec += unsh_spec * vis;
    }

    return DirectSplit(total_diff, total_spec, sun_vis_scalar);
}

fn eval_direct(
    pos: vec3<f32>,
    n: vec3<f32>,
    v: vec3<f32>,
    albedo: vec3<f32>,
    f0: vec3<f32>,
    metallic: f32,
    roughness: f32,
    transmission: f32,
    clearcoat: f32,
    clearcoat_roughness: f32,
    sh_spp: u32,
    enable_shadows: bool,
    seed: ptr<function, u32>,
    local_rays: ptr<function, u32>,
) -> vec3<f32> {
    let s = eval_direct_split(pos, n, v, albedo, f0, metallic, roughness, transmission, clearcoat, clearcoat_roughness, sh_spp, enable_shadows, seed, local_rays);
    return s.diff + s.spec;
}

// M48 WS21: with emissive proxy lights active (flag 1024) first-hit emission seen by DIFFUSE sampling rays is removed
// (next-event estimation already supplies it) so emissive geometry is never counted twice. Specular/view rays keep it.
fn emissive_nee_filter(e: vec3<f32>, skip: bool) -> vec3<f32> {
    if (skip && dot(e, vec3<f32>(0.2126, 0.7152, 0.0722)) >= 0.5) { return vec3<f32>(0.0); }
    return e;
}

fn trace_secondary_with_dist(
    origin: vec3<f32>,
    dir: vec3<f32>,
    max_dist: f32,
    cone_width: f32,
    cone_spread: f32,
    enable_ibl: bool,
    seed: ptr<function, u32>,
    local_rays: ptr<function, u32>,
    probe_ray: bool,
    skip_emissive: bool,
) -> vec4<f32> {
    *local_rays = *local_rays + 1u;
    let hit = query_intersection(origin, dir, 0.004, max_dist, RAY_FLAG_NONE, cone_width, cone_spread);
    if (hit.kind == 0u) {
        return vec4<f32>(select(vec3<f32>(0.0), eval_physical_sky(dir), enable_ibl), max_dist);
    }
    let hpos = origin + dir * hit.t;
    let mat_s = sample_hit_material(hit, dir, cone_width + hit.t * cone_spread);
    if (mat_s.unlit) {
        return vec4<f32>(clamp_secondary_firefly(mat_s.albedo + emissive_nee_filter(mat_s.emissive, skip_emissive), 6.0), hit.t);
    }
    // If secondary ray hits glass/translucent window, let exterior sky/light pass through cleanly!
    if (mat_s.transmission > 0.05) {
        let sky_behind = select(vec3<f32>(0.0), eval_physical_sky(dir), enable_ibl);
        let beer = exp(-mat_s.sigma_a * clamp(mat_s.thickness, 0.01, 0.25));
        let tint = mix(vec3<f32>(1.0), max(mat_s.albedo, vec3<f32>(0.1)), 0.35);
        return vec4<f32>(clamp_secondary_firefly(sky_behind * beer * tint * mat_s.transmission + mat_s.emissive, 6.0), max_dist);
    }
    let hn = mat_s.normal;
    // M48 WS12: secondary hits must ALWAYS be shadowed. Unshadowed secondary direct light was the
    // dominant thin-wall leak (lit-room point light shading dark-room walls under half-res GI).
    let secondary_shadows = true;
    let d_res = eval_direct(hpos, hn, -dir, mat_s.albedo, mat_s.f0, mat_s.metallic, max(mat_s.roughness, 0.25), mat_s.transmission, mat_s.clearcoat, mat_s.clearcoat_roughness, 1u, secondary_shadows, seed, local_rays);
    let dgi_active = (params.dims_flags.w & 256u) != 0u;
    let has_env_sky = params.sun_dir_int.w > 0.001 || params.hdri_cfg.x > 0.5;
    let sky_fill = select(
        vec3<f32>(0.0),
        mat_s.albedo * params.sky_col_gi.xyz * params.sky_col_gi.w * 0.10 * clamp(params.sun_dir_int.w / 2.2 + params.hdri_cfg.x, 0.0, 1.0) * (0.4 + 0.6 * max(hn.y, 0.0)),
        enable_ibl && !dgi_active && has_env_sky,
    );

    var second_bounce = vec3<f32>(0.0);
    let gi_bounces = u32(round(dgi_hdr.params0.w));
    let diffuse_weight = (1.0 - mat_s.metallic) * (1.0 - mat_s.transmission);
    let safe_bounce_alb = clamp(mat_s.albedo, vec3<f32>(0.0), vec3<f32>(0.88)) * diffuse_weight;
    if (dgi_active && gi_bounces >= 2u) {
        let rc_hit = dgi_rc_fast_peek(hpos, hn);
        if (rc_hit.w > 0.05) {
            second_bounce = safe_bounce_alb * rc_hit.xyz * rc_hit.w;
        }
    }
    let indirect = (second_bounce + select(sky_fill, vec3<f32>(0.0), probe_ray)) * mat_s.occlusion;
    return vec4<f32>(clamp_secondary_firefly(d_res + emissive_nee_filter(mat_s.emissive, skip_emissive) + indirect, 4.8), hit.t);
}

fn trace_secondary(
    origin: vec3<f32>,
    dir: vec3<f32>,
    max_dist: f32,
    cone_width: f32,
    cone_spread: f32,
    enable_ibl: bool,
    seed: ptr<function, u32>,
    local_rays: ptr<function, u32>,
) -> vec3<f32> {
    return trace_secondary_with_dist(origin, dir, max_dist, cone_width, cone_spread, enable_ibl, seed, local_rays, false, false).xyz;
}

// WS16/WS17 2-Interface Solid & Thin Dielectric Glass Transmission + Beer-Lambert Volume Absorption + TIR:
fn trace_glass_transmission(
    entry_pos: vec3<f32>,
    entry_n: vec3<f32>,
    ray_dir: vec3<f32>,
    mat_s: RtMaterialSample,
    cone_width: f32,
    cone_spread: f32,
    enable_ibl: bool,
    seed: ptr<function, u32>,
    local_rays: ptr<function, u32>,
) -> vec3<f32> {
    let ior = clamp(mat_s.ior, 1.02, 2.5);
    let eta_in = 1.0 / ior;
    var tdir_in = refract(ray_dir, entry_n, eta_in);
    if (dot(tdir_in, tdir_in) < 1e-5) {
        tdir_in = ray_dir;
    } else {
        tdir_in = normalize(tdir_in);
    }

    let base_tint = mix(vec3<f32>(1.0), max(mat_s.albedo, vec3<f32>(0.04)), 0.42);
    if (mat_s.thin_walled) {
        let beer_thin = exp(-mat_s.sigma_a * max(mat_s.thickness, 0.005)) * base_tint;
        return trace_secondary(entry_pos + ray_dir * 0.008, ray_dir, 110.0, cone_width, cone_spread, enable_ibl, seed, local_rays) * beer_thin;
    }

    // Trace internal ray inside solid dielectric medium
    *local_rays = *local_rays + 1u;
    let hit_int = query_intersection(entry_pos - entry_n * 0.004, tdir_in, 0.002, 40.0, RAY_FLAG_NONE, cone_width, cone_spread);
    if (hit_int.kind == 0u) {
        // Single-sided architectural window opening straight to sky
        let beer_pane = exp(-mat_s.sigma_a * max(mat_s.thickness, 0.01)) * base_tint;
        return select(vec3<f32>(0.0), eval_physical_sky(tdir_in), enable_ibl) * beer_pane;
    }

    let int_pos = (entry_pos - entry_n * 0.004) + tdir_in * hit_int.t;
    let mat_exit = sample_hit_material(hit_int, tdir_in, cone_width + hit_int.t * cone_spread);

    if (mat_exit.transmission <= 0.05) {
        // Single-sided glass pane: internal ray directly hit the opaque room/object behind the glass!
        let beer_pane = exp(-mat_s.sigma_a * max(mat_s.thickness, 0.01)) * base_tint;
        let hn = mat_exit.normal;
        let d_res = eval_direct(int_pos, hn, -tdir_in, mat_exit.albedo, mat_exit.f0, mat_exit.metallic, max(mat_exit.roughness, 0.2), mat_exit.transmission, mat_exit.clearcoat, mat_exit.clearcoat_roughness, 1u, true, seed, local_rays);
        let rc_glass = select(vec4<f32>(0.0), dgi_rc_fast_peek(int_pos, hn), (params.dims_flags.w & 256u) != 0u);
        let gi_pane = mat_exit.albedo * (1.0 - mat_exit.metallic) * rc_glass.xyz * rc_glass.w;
        return clamp_secondary_firefly((d_res + mat_exit.emissive + gi_pane * mat_exit.occlusion) * beer_pane, 8.0);
    }

    // Closed 3D dielectric solid (sphere, bottle, lens, double-pane glass): hit_int is the exit interface!
    // `mat_exit.normal` was oriented against `tdir_in` (`dot(n, tdir_in) <= 0`), so it IS the inward normal facing the internal ray!
    let n_inward = mat_exit.normal;
    let n_outward = -n_inward;
    let optical_dist = clamp(hit_int.t, 0.002, 8.0);
    let has_volume_sigma = dot(mat_s.sigma_a, vec3<f32>(1.0)) > 1e-4;
    let beer_solid = select(base_tint, exp(-mat_s.sigma_a * optical_dist) * mix(vec3<f32>(1.0), base_tint, 0.35), has_volume_sigma);

    var tdir_out = refract(tdir_in, n_inward, ior);
    if (dot(tdir_out, tdir_out) < 1e-5) {
        // Total Internal Reflection (TIR) at critical angle!
        let tir_dir = normalize(reflect(tdir_in, n_inward));
        return trace_secondary(int_pos + n_inward * 0.005, tir_dir, 95.0, cone_width + hit_int.t * cone_spread, cone_spread + mat_s.roughness * 0.25, enable_ibl, seed, local_rays) * beer_solid;
    }
    tdir_out = normalize(tdir_out);
    // Mandato 46 WS06: Cauchy Wavelength-Dependent RGB Chromatic Dispersion on solid crystal/glass (`ior > 1.25 && roughness < 0.25`)!
    var red_dir = tdir_out;
    var blue_dir = tdir_out;
    var channel_count = 1u;
    if (ior > 1.25 && mat_s.roughness < 0.25) {
        // Fit n(lambda) = A + B/lambda^2 at the Fraunhofer C, d, F lines (micrometres).
        var red = ior - 0.024;
        var blue = ior + 0.028;
        if (mat_s.abbe >= 10.0) {
            let c = 1.0 / (0.6563 * 0.6563);
            let d = 1.0 / (0.5876 * 0.5876);
            let f = 1.0 / (0.4861 * 0.4861);
            let b = (ior - 1.0) / (mat_s.abbe * (f - c));
            red = ior + b * (c - d);
            blue = ior + b * (f - d);
        }
        let t_r_raw = refract(tdir_in, n_inward, max(red, 1.02));
        let t_b_raw = refract(tdir_in, n_inward, min(blue, 2.50));
        let t_r = select(tdir_out, normalize(t_r_raw), dot(t_r_raw, t_r_raw) > 1e-5);
        let t_b = select(tdir_out, normalize(t_b_raw), dot(t_b_raw, t_b_raw) > 1e-5);
        // Reuse green only when both spectral offsets fit within the ray footprint.
        // Keep full sampling near the critical angle and for the reference override.
        let footprint = max(cone_spread, params.cam_pos.w / f32(max(params.dims_flags.y, 1u)));
        let split2 = max(dot(t_r - tdir_out, t_r - tdir_out), dot(t_b - tdir_out, t_b - tdir_out));
        let unresolved = (params.dims_flags.w & 128u) != 0u && split2 < footprint * footprint &&
            dot(t_b_raw, t_b_raw) > 1e-5 && dot(t_r_raw, t_r_raw) > 1e-5;
        if (!unresolved) {
            channel_count = 3u;
            red_dir = t_r;
            blue_dir = t_b;
        }
    }

    // One trace site keeps the full material and direct-light code out of
    // three independent branches. Preserve the reference RNG order G,R,B.
    var transmitted = vec3<f32>(0.0);
    for (var channel = 0u; channel < channel_count; channel++) {
        let dir = select(select(tdir_out, red_dir, channel == 1u), blue_dir, channel == 2u);
        let sample_rgb = trace_secondary(int_pos + n_outward * 0.006, dir, 110.0,
            cone_width + hit_int.t * cone_spread, cone_spread + mat_s.roughness * 0.2,
            enable_ibl, seed, local_rays);
        if (channel == 0u) { transmitted = sample_rgb; }
        else if (channel == 1u) { transmitted.r = sample_rgb.r; }
        else { transmitted.b = sample_rgb.b; }
    }
    return transmitted * beer_solid;
}

@compute @workgroup_size(8, 8, 1)
fn cs_prod_rt(
    @builtin(global_invocation_id) gid: vec3<u32>,
    @builtin(local_invocation_index) lid: u32,
) {
    if (lid == 0u) {
        atomicStore(&wg_rays, 0u);
        atomicStore(&wg_tex, 0u);
    }
    workgroupBarrier();
    local_tex_samples = 0u;
    var local_rays: u32 = 0u;

    let w = params.dims_flags.x;
    let h = params.dims_flags.y;
    if (gid.x < w && gid.y < h) {
    let idx = gid.y * w + gid.x;
    let frame_idx = params.dims_flags.z;
    let flags = params.dims_flags.w;
    let enable_gi = (flags & 1u) != 0u;
    let enable_refl = (flags & 2u) != 0u;
    let enable_shadows = (flags & 4u) != 0u;
    let enable_ao = (flags & 8u) != 0u;
    let enable_ibl = (flags & 32u) != 0u;

    var seed = pcg_hash(gid.x * 1973u + gid.y * 9277u + frame_idx * 26699u + 7919u);
    local_rays = 1u;

    let ndc_x = ((f32(gid.x) + 0.5) / f32(w)) * 2.0 - 1.0;
    let ndc_y = 1.0 - ((f32(gid.y) + 0.5) / f32(h)) * 2.0;
    let ray_dir = normalize(
        params.cam_fwd.xyz
        + params.cam_right.xyz * (ndc_x * params.cam_right.w * params.cam_pos.w)
        + params.cam_up.xyz * (ndc_y * params.cam_pos.w)
    );
    let ray_orig = params.cam_pos.xyz;
    let primary_ray_spread = 2.0 * params.cam_pos.w / f32(max(h, 1u));

    let hit = query_intersection(ray_orig, ray_dir, 0.005, 500.0, RAY_FLAG_NONE, 0.0, primary_ray_spread);

    if (hit.kind == 0u) {
        gbuf_curr[idx] = svgf_pack_surface(vec3<f32>(0.0), -1.0, 0u);
        hit_positions[idx] = vec4<f32>(0.0, 0.0, 0.0, 0.0);
        hdr_fp16_out[idx] = pack_hdr16(eval_physical_sky(ray_dir));
        albedo_fp16_out[idx] = pack_hdr16_w(vec3<f32>(1.0), 0.0);
    } else {
    let inst = instances[hit.instance_index];
    let mat_raw = materials[inst.inst_ids.y];
    let hit_pos = ray_orig + ray_dir * hit.t;

    let material = sample_hit_material(hit, ray_dir, hit.t * primary_ray_spread);
    let n = material.normal;
    hit_positions[idx] = vec4<f32>(hit_pos, 1.0 + clamp(material.roughness, 0.0, 1.0));
    gbuf_curr[idx] = svgf_pack_surface_m(n, hit.t, inst.inst_ids.z, material.metallic);

    if (material.unlit) {
        hdr_fp16_out[idx] = pack_hdr16_w(material.albedo + material.emissive, 0.0);
        albedo_fp16_out[idx] = pack_hdr16_w(vec3<f32>(1.0), 0.0);
    } else {
    var albedo = material.albedo;
    var roughness = material.roughness;
    let alb_idx = mat_tex_slot(mat_raw, 0u);
    let mr_idx = mat_tex_slot(mat_raw, 2u);
    if ((mat_raw.tex_and_flags.w & 1u) == 0u && alb_idx == 0u && mr_idx == 0u && inst.inst_ids.w != 0u) {
        let detail = apply_procedural_pbr_detail(hit_pos, albedo, roughness, inst.inst_ids.w);
        albedo = detail.xyz;
        roughness = detail.w;
    }
    let metallic = material.metallic;
    let emissive = material.emissive;
    let v = -ray_dir;
    let ndv = max(dot(n, v), 0.001);
    let f0 = mix(mat_raw.f0_opacity.xyz, albedo, metallic);

    let gi_spp = max(params.budget_cfg.x, 1u);
    let sh_spp = max(params.budget_cfg.y, 1u);
    let ao_spp = max(params.budget_cfg.z, 1u);
    let refl_rough_max = f32(params.budget_cfg.w) * 0.001;

    // 1. Direct + RT Soft Shadows (separated into DirectDiffuse & DirectSpecular for WS03 Unified Light Transport!)
    let d_split = eval_direct_split(hit_pos, n, v, albedo, f0, metallic, roughness, material.transmission, material.clearcoat, material.clearcoat_roughness, sh_spp, enable_shadows, &seed, &local_rays);
    let direct = d_split.diff + d_split.spec;

    // 2+3. Mandato 44/48: Fused RT Diffuse GI + DragonGI Multi-Volume/Clipmap + Contact AO!
    var contact_ao = 1.0;
    var indirect_diff = vec3<f32>(0.0);
    let checker_half_res = params.hdri_cfg.w > 0.5;
    let checker_active = ((gid.x + gid.y + frame_idx) & 1u) == 0u;
    let trace_gi_this_pixel = !checker_half_res || checker_active;
    let gi_max_dist = select(40.0, 22.0, checker_half_res);

    var dgi_diff_tag = 0.0;
    if (enable_gi && metallic < 0.98 && material.transmission <= 0.05) {
        let kd = (vec3<f32>(1.0) - f_schlick(ndv, f0)) * (1.0 - metallic);
        let gi_scale = max(params.sky_col_gi.w, 0.35);
        if (trace_gi_this_pixel) {
            var gi_acc = vec3<f32>(0.0);
            var ao_unocc = 0.0;
            for (var i: u32 = 0u; i < gi_spp; i = i + 1u) {
                let u = r2_jitter(gid.xy, frame_idx, 31u + i);
                let bdir = sample_cosine_hemisphere(n, u.x, u.y);
                let res = trace_secondary_with_dist(hit_pos + n * 0.006, bdir, gi_max_dist, hit.t * primary_ray_spread, 0.35, enable_ibl, &seed, &local_rays, false, (flags & 1024u) != 0u);
                gi_acc = gi_acc + res.xyz;
                ao_unocc = ao_unocc + smoothstep(0.04, 0.80, res.w);
            }
            if (enable_ao) {
                contact_ao = mix(1.0, ao_unocc / f32(gi_spp), clamp(params.ground_col_ao.w, 0.0, 1.0));
            }
            contact_ao *= material.occlusion;
            // The first intersection already resolves visibility. A nearby lit wall
            // contributes radiance even when its distance makes contact AO zero.
            // Cosine sampling cancels Lambert's cosine / PI. Sky intensity belongs
            // to environment evaluation, never to a shadow-tested local emitter.
            let traced_gi = gi_acc / f32(gi_spp);
            indirect_diff = kd * albedo * traced_gi * material.occlusion;
            if ((flags & 256u) != 0u) {
                dgi_diff_tag = 0.24 * gi_scale * contact_ao * (1.0 - metallic);
            }
        } else {
            contact_ao = material.occlusion;
            let fill = select(vec3<f32>(0.0), eval_physical_sky(n) * 0.42, enable_ibl);
            if ((flags & 256u) != 0u) {
                // Dedicated `cs_dragon_gi_apply` pass supplies full multi-volume 8-corner trilinear + Chebyshev GI!
                dgi_diff_tag = 1.0 + gi_scale * contact_ao * (1.0 - metallic);
            } else {
                indirect_diff = kd * albedo * fill * gi_scale * contact_ao;
            }
        }
    } else {
        if (enable_ao && material.transmission <= 0.05 && trace_gi_this_pixel) {
            var ao_unocc = 0.0;
            for (var i: u32 = 0u; i < ao_spp; i = i + 1u) {
                let u = r2_jitter(gid.xy, frame_idx, 11u + i);
                let adir = sample_cosine_hemisphere(n, u.x, u.y);
                let tr_ao = trace_shadow_transmittance(hit_pos + n * 0.004, adir, 0.003, 0.80, &local_rays);
                ao_unocc = ao_unocc + dot(tr_ao, vec3<f32>(0.333333));
            }
            contact_ao = mix(1.0, ao_unocc / f32(ao_spp), clamp(params.ground_col_ao.w, 0.0, 1.0));
        }
        contact_ao *= material.occlusion;
    }

    // 4. Hardware RT Reflections + ClearCoat + 2-Interface Snell Glass Transmission + Shared Radiance Cache (`WS14`/`WS35`)
    var indirect_spec = vec3<f32>(0.0);
    var trans_rad_only = vec3<f32>(0.0);
    let transmission = material.transmission;
    let ior = clamp(material.ior, 1.02, 2.5);
    let ms_comp = turquin_multiscatter_comp(ndv, roughness, f0);
    let trace_refl_this_pixel = !checker_half_res || roughness <= 0.25 || metallic >= 0.35 || checker_active;
    if (enable_refl) {
        let f_spec = min(f_schlick(ndv, f0) * ms_comp, vec3<f32>(1.0));
        if (transmission > 0.05) {
            let f_glass = f_dielectric_exact(ndv, 1.0 / ior);
            let rdir = reflect(ray_dir, n);
            let r_rad = trace_secondary(hit_pos + n * 0.008, normalize(rdir), 95.0, hit.t * primary_ray_spread, 0.04 + roughness * 0.25, enable_ibl, &seed, &local_rays);
            let t_rad = trace_glass_transmission(hit_pos, n, ray_dir, material, hit.t * primary_ray_spread, roughness * 0.2, enable_ibl, &seed, &local_rays);
            trans_rad_only = t_rad * transmission * (1.0 - clamp(f_glass, 0.02, 0.98));
            indirect_spec = r_rad * clamp(f_glass, 0.02, 0.98) + trans_rad_only;
        } else if ((roughness <= refl_rough_max || metallic > 0.35) && trace_refl_this_pixel) {
            let u = r2_jitter(gid.xy, frame_idx, 67u);
            let h_vec = select(n, sample_ggx_half(n, roughness, u.x, u.y), roughness > 0.045);
            let rdir = reflect(-v, h_vec);
            if (dot(rdir, n) > 0.001) {
                let refl_dist = select(85.0, 48.0, checker_half_res && roughness > 0.25);
                let r_rad = trace_secondary(hit_pos + n * 0.006, normalize(rdir), refl_dist, hit.t * primary_ray_spread, roughness * 0.5, enable_ibl, &seed, &local_rays);
                indirect_spec = r_rad * f_spec * mix(0.45, 1.0, contact_ao);
            }
        } else if ((flags & 256u) != 0u) {
            let rc_refl = dgi_rc_fast_peek(hit_pos, n);
            indirect_spec = rc_refl.xyz * rc_refl.w * f_spec * 0.35 * contact_ao;
        } else if (enable_ibl && (params.sun_dir_int.w > 0.001 || params.hdri_cfg.x > 0.5)) {
            let reflection = reflect(-v, n);
            let incoming = eval_physical_sky(reflection);
            indirect_spec = incoming * f_spec * 0.28 * contact_ao;
        }

        if (material.clearcoat > 0.02 && transmission <= 0.05) {
            let f_cc = (0.04 + 0.96 * pow(1.0 - ndv, 5.0)) * material.clearcoat;
            let cc_dir = reflect(-v, n);
            if (dot(cc_dir, n) > 0.001) {
                let cc_rad = trace_secondary(hit_pos + n * 0.006, normalize(cc_dir), 85.0, hit.t * primary_ray_spread, max(material.clearcoat_roughness * 0.4, 0.03), enable_ibl, &seed, &local_rays);
                indirect_spec = indirect_spec * (1.0 - f_cc) + cc_rad * f_cc;
            }
        }
    }

    var total_rad = direct + indirect_diff + indirect_spec + emissive;

    // WS16 Non-refractive `Translucent` alpha blending (`opacity < 0.99`, `transmission <= 0.05`)
    let is_alpha_translucent = material.blend_mode == 2u && transmission <= 0.05 && material.alpha < 0.99;
    if (is_alpha_translucent) {
        let behind = trace_secondary(hit_pos + ray_dir * 0.008, ray_dir, 110.0, hit.t * primary_ray_spread, 0.05, enable_ibl, &seed, &local_rays);
        trans_rad_only = behind * (1.0 - clamp(material.alpha, 0.0, 1.0));
        total_rad = mix(behind, total_rad, clamp(material.alpha, 0.0, 1.0));
    }

    let dbg_mode = dgi_hdr.flags_frame.w;
    if (dbg_mode == 6u || dbg_mode == 13u) {
        hdr_fp16_out[idx] = pack_hdr16_w(indirect_diff, dgi_diff_tag);
        albedo_fp16_out[idx] = pack_hdr16_w(max(albedo, vec3<f32>(0.04)), 0.0);
    } else if (dbg_mode == 41u) {
        let dir_luma = dot(direct, vec3<f32>(0.2126, 0.7152, 0.0722));
        hdr_fp16_out[idx] = pack_hdr16_w(indirect_diff, dgi_diff_tag);
        albedo_fp16_out[idx] = pack_hdr16_w(max(albedo, vec3<f32>(0.04)), -1.0 - clamp(dir_luma, 0.0, 500.0));
    } else if (dbg_mode != 0u && (dbg_mode < 26u || dbg_mode > 33u)) {
        var dbg = total_rad;
        if (dbg_mode == 4u) { dbg = n * 0.5 + vec3<f32>(0.5); }
        else if (dbg_mode == 7u) { dbg = vec3<f32>(contact_ao); }
        else if (dbg_mode == 8u) { dbg = albedo; }
        else if (dbg_mode == 9u) { dbg = vec3<f32>(metallic); }
        else if (dbg_mode == 10u) { dbg = vec3<f32>(roughness); }
        else if (dbg_mode == 11u) { dbg = direct; }
        else if (dbg_mode == 14u) { dbg = max(indirect_spec - trans_rad_only, vec3<f32>(0.0)); }
        else if (dbg_mode == 15u) { dbg = vec3<f32>(d_split.sun_vis); }
        else if (dbg_mode == 16u) { dbg = emissive; }
        else if (dbg_mode == 21u) { dbg = d_split.diff; }
        else if (dbg_mode == 22u) { dbg = d_split.spec; }
        else if (dbg_mode == 23u) { dbg = trans_rad_only; }
        else if (dbg_mode == 25u) { dbg = select(vec3<f32>(0.0), eval_physical_sky(n), enable_ibl); }
        hdr_fp16_out[idx] = pack_hdr16_w(dbg, 0.0);
        albedo_fp16_out[idx] = pack_hdr16_w(vec3<f32>(1.0), 0.0);
    } else {
        let is_emissive = dot(emissive, vec3<f32>(1.0)) > 0.05;
        let safe_alb = max(albedo, vec3<f32>(0.06));
        if (metallic < 0.25 && !is_emissive && transmission <= 0.05 && !is_alpha_translucent) {
            hdr_fp16_out[idx] = pack_hdr16_w(total_rad / safe_alb, dgi_diff_tag);
            albedo_fp16_out[idx] = pack_hdr16_w(safe_alb, 1.0);
        } else {
            hdr_fp16_out[idx] = pack_hdr16_w(total_rad, dgi_diff_tag);
            albedo_fp16_out[idx] = pack_hdr16_w(safe_alb, 0.0);
        }
    }
    }
    }
    }

    if (local_rays > 0u) {
        atomicAdd(&wg_rays, local_rays);
    }
    if (local_tex_samples > 0u) {
        atomicAdd(&wg_tex, local_tex_samples);
    }
    workgroupBarrier();
    if (lid == 0u) {
        let wr = atomicLoad(&wg_rays);
        let wt = atomicLoad(&wg_tex);
        if (wr > 0u) { atomicAdd(&ray_counter[0], wr); }
        if (wt > 0u) { atomicAdd(&ray_counter[1], wt); }
    }
}
"#,
    include_str!("../material_brdf.wgsl"),
    include_str!("../material_alpha.wgsl"),
    include_str!("../material_normal.wgsl"),
    include_str!("svgf_reprojection.wgsl"),
    r#"
const DGI_GRID_X: i32 = 8;
const DGI_GRID_Y: i32 = 4;
const DGI_GRID_Z: i32 = 8;
const DGI_PROBES_PER_VOL: u32 = 256u;
const DGI_RC_MASK: u32 = 65535u;
const DGI_CLASS_PENDING: u32 = 0u;
const DGI_CLASS_ACTIVE: u32 = 1u;
const DGI_CLASS_RELOCATED: u32 = 2u;
const DGI_CLASS_INSIDE_GEOM: u32 = 3u;
const DGI_CLASS_INACTIVE: u32 = 4u;
const DGI_CLASS_INVALIDATED: u32 = 5u;

struct GiVolumeDescGpu {
    origin_or_center: vec4<f32>,
    spacing_and_flags: vec4<f32>,
    anchor_and_base: vec4<i32>,
    obb_axis_x: vec4<f32>,
    obb_axis_y: vec4<f32>,
    obb_axis_z: vec4<f32>,
};
struct GiDirtyRegionGpu {
    bmin_reason: vec4<f32>,
    bmax_strength: vec4<f32>,
};
struct DragonGiHeaderGpu {
    counts: vec4<u32>,
    params0: vec4<f32>,
    flags_frame: vec4<u32>,
    rc_and_cam: vec4<f32>,
    cam_fwd_dist: vec4<f32>,
    volumes: array<GiVolumeDescGpu, 8>,
    dirty_regions: array<GiDirtyRegionGpu, 16>,
};
struct DragonGiScheduleGpu {
    indirect_dispatch: array<atomic<u32>, 4>,
    telemetry: array<atomic<u32>, 12>,
    rc_telemetry: array<atomic<u32>, 4>,
    scheduled_probes: array<u32, 2048>,
};
struct DragonGiProbeGpu {
    reloc_conf: vec4<f32>,
    state_meta: vec4<u32>,
    irrad: array<vec4<f32>, 6>,
    moments: array<vec4<f32>, 6>,
};
struct RadianceCacheCellGpu {
    tag_key: atomic<u32>,
    cell_meta: atomic<u32>,
    rad_rg: atomic<u32>,
    rad_b_conf: atomic<u32>,
    wx_bits: atomic<u32>,
    wy_bits: atomic<u32>,
    wz_bits: atomic<u32>,
    normal_oct_lod: atomic<u32>,
};
fn dgi_pcg(v_in: u32) -> u32 {
    let state = v_in * 747796405u + 2891336453u;
    let word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return (word >> 22u) ^ word;
}
"#
);

const PROBE_RT_WGSL: &str = concat!(
    r#"
enable wgpu_ray_query;

struct MeshTri {
    p0: vec4<f32>,
    p1: vec4<f32>,
    p2: vec4<f32>,
    n0: vec4<f32>,
    n1: vec4<f32>,
    n2: vec4<f32>,
    uv01: vec4<f32>,
    colors_rgba8: vec4<u32>,
};

struct RtxInstance {
    normal_col0: vec4<f32>,
    normal_col1: vec4<f32>,
    normal_col2: vec4<f32>,
    inst_ids: vec4<u32>,
};

struct ProdMat {
    raw_base_met: vec4<f32>,
    raw_emiss_rough: vec4<f32>,
    f0_opacity: vec4<f32>,
    trans_ior_cut_ao: vec4<f32>,
    atten_sigma_thick: vec4<f32>,
    cc_emstr_aniso: vec4<f32>,
    tex_and_flags: vec4<u32>,
};

struct RtxLight {
    pos_range: vec4<f32>,
    col_int: vec4<f32>,
    dir_kind: vec4<f32>,
    cone_phys: vec4<f32>,
};

struct ProdParams {
    cam_pos: vec4<f32>,
    cam_right: vec4<f32>,
    cam_up: vec4<f32>,
    cam_fwd: vec4<f32>,
    prev_view_proj: mat4x4<f32>,
    sun_dir_int: vec4<f32>,
    sun_col_rad: vec4<f32>,
    sky_col_gi: vec4<f32>,
    ground_col_ao: vec4<f32>,
    area_pos_rad: vec4<f32>,
    area_col_int: vec4<f32>,
    area_size_on: vec4<f32>,
    point_pos_rad: vec4<f32>,
    point_col_int: vec4<f32>,
    point_phys_cfg: vec4<f32>,
    spot_pos_rad: vec4<f32>,
    spot_col_int: vec4<f32>,
    spot_dir_fog: vec4<f32>,
    spot_cone_phys: vec4<f32>,
    grading_wb_con: vec4<f32>,
    grading_lift_vib: vec4<f32>,
    grading_gam_vig: vec4<f32>,
    grading_gain_tm: vec4<f32>,
    dims_flags: vec4<u32>,
    geometry_bases: vec4<u32>,
    budget_cfg: vec4<u32>,
    prev_cam_pos: vec4<f32>,
    hdri_cfg: vec4<f32>,
};

@group(0) @binding(0) var tlas: acceleration_structure;
@group(0) @binding(1) var<storage, read> params: ProdParams;
@group(0) @binding(2) var<storage, read> mesh_tris: array<MeshTri>;
@group(0) @binding(3) var<storage, read_write> hdr_fp16_out: array<vec2<u32>>;
@group(0) @binding(4) var<storage, read_write> gbuf_curr: array<vec4<u32>>;
@group(0) @binding(5) var<storage, read_write> hit_positions: array<vec4<f32>>;
@group(0) @binding(6) var<storage, read_write> ray_counter: array<atomic<u32>>;
@group(0) @binding(7) var<storage, read_write> albedo_fp16_out: array<vec2<u32>>;
@group(0) @binding(8) var pbr_textures: binding_array<texture_2d<f32>, 1024>;
@group(0) @binding(9) var pbr_samplers: binding_array<sampler, 16>;
@group(0) @binding(10) var<storage, read> instances: array<RtxInstance>;
@group(0) @binding(11) var<storage, read> materials: array<ProdMat>;
@group(0) @binding(12) var<storage, read> lights: array<RtxLight>;
@group(0) @binding(13) var<storage, read> dgi_hdr: DragonGiHeaderGpu;
@group(0) @binding(14) var<storage, read_write> dgi_sched: DragonGiScheduleGpu;
@group(0) @binding(15) var<storage, read_write> dgi_probes: array<DragonGiProbeGpu>;
@group(0) @binding(16) var<storage, read_write> dgi_rc: array<RadianceCacheCellGpu>;

const PI: f32 = 3.14159265359;
var<workgroup> wg_rays: atomic<u32>;
var<workgroup> wg_tex: atomic<u32>;
var<private> local_tex_samples: u32 = 0u;
var<workgroup> wg_dgi_dir: array<vec3<f32>, 32>;
var<workgroup> wg_dgi_rad: array<vec3<f32>, 32>;
var<workgroup> wg_dgi_dist: array<f32, 32>;
var<workgroup> wg_dgi_flags: array<u32, 32>;

fn pcg_hash(v_in: u32) -> u32 {
    let state = v_in * 747796405u + 2891336453u;
    let word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return (word >> 22u) ^ word;
}

fn rand01(seed: ptr<function, u32>) -> f32 {
    *seed = pcg_hash(*seed);
    return f32(*seed) / 4294967295.0;
}

fn build_onb(n: vec3<f32>) -> mat3x3<f32> {
    let up = select(vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(1.0, 0.0, 0.0), abs(n.y) > 0.92);
    let t = normalize(cross(up, n));
    let b = cross(n, t);
    return mat3x3<f32>(t, b, n);
}

fn probe_emissive_filter(e: vec3<f32>) -> vec3<f32> {
    if ((params.dims_flags.w & 1024u) != 0u && dot(e, vec3<f32>(0.2126, 0.7152, 0.0722)) >= 0.5) { return vec3<f32>(0.0); }
    return e;
}

fn clamp_secondary_firefly(c: vec3<f32>, max_luma: f32) -> vec3<f32> {
    let l = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
    if (l > max_luma && l > 0.0001) {
        return c * (max_luma / l);
    }
    return max(c, vec3<f32>(0.0));
}

fn tri_uv2(tri: MeshTri) -> vec2<f32> { return vec2<f32>(tri.p0.w, tri.p1.w); }
fn interpolate_uv(tri: MeshTri, bary: vec2<f32>) -> vec2<f32> {
    let b0 = 1.0 - bary.x - bary.y;
    return tri.uv01.xy * b0 + tri.uv01.zw * bary.x + tri_uv2(tri) * bary.y;
}
fn interpolate_vertex_rgba(tri: MeshTri, bary: vec2<f32>) -> vec4<f32> {
    let b0 = 1.0 - bary.x - bary.y;
    return unpack4x8unorm(tri.colors_rgba8.x) * b0
        + unpack4x8unorm(tri.colors_rgba8.y) * bary.x
        + unpack4x8unorm(tri.colors_rgba8.z) * bary.y;
}
fn mat_tex_slot(mat: ProdMat, slot: u32) -> u32 {
    if (slot == 0u) { return mat.tex_and_flags.x & 0xFFFFu; }
    if (slot == 1u) { return (mat.tex_and_flags.x >> 16u) & 0xFFFFu; }
    if (slot == 2u) { return mat.tex_and_flags.y & 0xFFFFu; }
    return (mat.tex_and_flags.y >> 16u) & 0xFFFFu;
}
fn mat_sampler_slot(mat: ProdMat, slot: u32) -> u32 {
    return (mat.tex_and_flags.z >> (4u * slot)) & 15u;
}
fn sample_pbr_texture(texture_index: u32, sampler_index: u32, uv: vec2<f32>, lod: f32) -> vec4<f32> {
    if (texture_index == 0u) { return vec4<f32>(1.0); }
    local_tex_samples = local_tex_samples + 1u;
    return textureSampleLevel(pbr_textures[texture_index], pbr_samplers[sampler_index], uv, lod);
}
fn candidate_alpha(candidate: RayIntersection, mat: ProdMat, tri: MeshTri, lod: f32) -> f32 {
    let bary = candidate.barycentrics;
    let vcol_a = interpolate_vertex_rgba(tri, bary).a;
    let uv = interpolate_uv(tri, bary);
    let tex_a = sample_pbr_texture(mat_tex_slot(mat, 0u), mat_sampler_slot(mat, 0u), uv, lod).a;
    return material_surface_alpha(mat.f0_opacity.w, vcol_a, tex_a);
}

struct ProbeMatSample {
    albedo: vec3<f32>,
    f0: vec3<f32>,
    roughness: f32,
    metallic: f32,
    emissive: vec3<f32>,
    normal: vec3<f32>,
    occlusion: f32,
    transmission: f32,
    sigma_a: vec3<f32>,
    thickness: f32,
    unlit: bool,
};

fn sample_probe_hit_material(hit: RayIntersection, ray_dir: vec3<f32>) -> ProbeMatSample {
    let inst = instances[hit.instance_index];
    let tri = mesh_tris[inst.inst_ids.x + hit.primitive_index];
    let mat = materials[inst.inst_ids.y];
    let o2w_lin = mat3x3<f32>(hit.object_to_world[0], hit.object_to_world[1], hit.object_to_world[2]);
    let dp1_w = o2w_lin * (tri.p1.xyz - tri.p0.xyz);
    let dp2_w = o2w_lin * (tri.p2.xyz - tri.p0.xyz);
    let w0 = 1.0 - hit.barycentrics.x - hit.barycentrics.y;
    let local_n = tri.n0.xyz * w0 + tri.n1.xyz * hit.barycentrics.x + tri.n2.xyz * hit.barycentrics.y;
    let n_mat = mat3x3<f32>(inst.normal_col0.xyz, inst.normal_col1.xyz, inst.normal_col2.xyz);
    let raw_wn = n_mat * local_n;
    let fn_c = cross(dp1_w, dp2_w);
    var n = select(
        select(vec3<f32>(0.0, 1.0, 0.0), normalize(fn_c), dot(fn_c, fn_c) > 1e-16),
        normalize(raw_wn),
        dot(raw_wn, raw_wn) > 1e-10,
    );
    if (dot(n, ray_dir) > 0.0) { n = -n; }

    let uv = interpolate_uv(tri, hit.barycentrics);
    let vcol = interpolate_vertex_rgba(tri, hit.barycentrics);
    let alb_idx = mat_tex_slot(mat, 0u);
    let mr_idx = mat_tex_slot(mat, 2u);
    let em_idx = mat_tex_slot(mat, 3u);
    let albedo_tex = select(vec4<f32>(1.0), sample_pbr_texture(alb_idx, mat_sampler_slot(mat, 0u), uv, 2.0), alb_idx != 0u);
    let mr_tex = select(vec4<f32>(1.0), sample_pbr_texture(mr_idx, mat_sampler_slot(mat, 2u), uv, 2.0), mr_idx != 0u);
    let em_tex = select(vec4<f32>(1.0), sample_pbr_texture(em_idx, mat_sampler_slot(mat, 3u), uv, 2.0), em_idx != 0u && mat.cc_emstr_aniso.z > 0.0);

    let flags = mat.tex_and_flags.w;
    let linear_factors = (flags & 1u) != 0u;
    let unlit = (flags & 16u) != 0u;
    let has_packed_orm = (flags & 32u) != 0u;
    let base_albedo = material_albedo(mat.raw_base_met.xyz, vcol.rgb, albedo_tex.rgb, linear_factors);
    let base_emissive = material_emissive(mat.raw_emiss_rough.xyz, em_tex.rgb, mat.cc_emstr_aniso.z, linear_factors);
    let metallic = clamp(mat.raw_base_met.w * mr_tex.b, 0.0, 1.0);
    let roughness = clamp(mat.raw_emiss_rough.w * mr_tex.g, 0.25, 1.0);
    let orm_ao = select(1.0, clamp(mr_tex.r, 0.08, 1.0), has_packed_orm && mr_idx != 0u);
    let occ = clamp(mat.trans_ior_cut_ao.w * orm_ao, 0.08, 1.0);
    let f0 = mix(mat.f0_opacity.xyz, base_albedo, metallic);

    return ProbeMatSample(
        base_albedo, f0, roughness, metallic, base_emissive, n, occ,
        mat.trans_ior_cut_ao.x, mat.atten_sigma_thick.xyz, mat.atten_sigma_thick.w, unlit,
    );
}

fn eval_physical_sky(dir: vec3<f32>) -> vec3<f32> {
    let d = normalize(dir);
    if (params.hdri_cfg.x > 0.5) {
        let ang = params.hdri_cfg.y;
        let ca = cos(ang);
        let sa = sin(ang);
        let rd = vec3<f32>(d.x * ca - d.z * sa, d.y, d.x * sa + d.z * ca);
        let u = fract(atan2(rd.z, rd.x) * (0.5 / PI) + 0.5);
        let v = acos(clamp(rd.y, -1.0, 1.0)) / PI;
        let hdr = textureSampleLevel(pbr_textures[1023u], pbr_samplers[0u], vec2<f32>(u, v), 1.0).rgb;
        return max(hdr * max(params.hdri_cfg.z, 0.01), vec3<f32>(0.0));
    }
    let sun_dir = normalize(params.sun_dir_int.xyz);
    let sun_col = params.sun_col_rad.xyz;
    let sun_int = max(params.sun_dir_int.w, 0.0);
    if (sun_int <= 0.0005) {
        return vec3<f32>(0.0);
    }
    let sky_energy = clamp(sun_int / 2.2, 0.0, 1.35);
    let sky_col = params.sky_col_gi.xyz;
    let up = d.y;
    let zenith = sky_col * vec3<f32>(0.36, 0.65, 1.32);
    let horizon = mix(sky_col * 1.25, sun_col * 0.80 + vec3<f32>(0.22, 0.24, 0.28), 0.36);
    let sky = mix(horizon, zenith, pow(clamp(up, 0.0, 1.0), 0.48));
    let lower_haze = mix(horizon * 0.88, sky_col * vec3<f32>(0.34, 0.42, 0.52), pow(clamp(-up, 0.0, 1.0), 0.55));
    let col = mix(lower_haze, sky, smoothstep(-0.08, 0.06, up));
    let sdot = max(dot(d, sun_dir), 0.0);
    let mie = pow(sdot, 12.0) * 0.38;
    return max(col * sky_energy + sun_col * mie * sun_int, vec3<f32>(0.0));
}

fn probe_query_hit(origin: vec3<f32>, dir: vec3<f32>, t_min: f32, t_max: f32) -> RayIntersection {
    var query: ray_query;
    rayQueryInitialize(&query, tlas, RayDesc(RAY_FLAG_NONE, 0xFFu, t_min, t_max, origin, dir));
    while (rayQueryProceed(&query)) {
        let candidate = rayQueryGetCandidateIntersection(&query);
        if (candidate.kind == RAY_QUERY_INTERSECTION_TRIANGLE) {
            let inst = instances[candidate.instance_index];
            let mat = materials[inst.inst_ids.y];
            let blend_mode = (mat.tex_and_flags.w >> 1u) & 3u;
            if (blend_mode == 0u || (blend_mode == 2u && mat.trans_ior_cut_ao.x > 0.05)) {
                rayQueryConfirmIntersection(&query);
            } else {
                let tri = mesh_tris[inst.inst_ids.x + candidate.primitive_index];
                let cutoff = select(mat.trans_ior_cut_ao.z, 0.02, blend_mode == 2u);
                if (candidate_alpha(candidate, mat, tri, 2.0) >= cutoff) {
                    rayQueryConfirmIntersection(&query);
                }
            }
        }
    }
    return rayQueryGetCommittedIntersection(&query);
}

fn probe_shadow_vis(origin: vec3<f32>, dir: vec3<f32>, t_min: f32, t_max: f32, local_rays: ptr<function, u32>) -> vec3<f32> {
    *local_rays = *local_rays + 1u;
    var trans = vec3<f32>(1.0);
    var query: ray_query;
    rayQueryInitialize(&query, tlas, RayDesc(RAY_FLAG_TERMINATE_ON_FIRST_HIT, 0xFFu, t_min, t_max, origin, dir));
    while (rayQueryProceed(&query)) {
        let candidate = rayQueryGetCandidateIntersection(&query);
        if (candidate.kind == RAY_QUERY_INTERSECTION_TRIANGLE) {
            let inst = instances[candidate.instance_index];
            let mat = materials[inst.inst_ids.y];
            let flags = mat.tex_and_flags.w;
            let blend_mode = (flags >> 1u) & 3u;
            let transmission = mat.trans_ior_cut_ao.x;
            if (transmission > 0.05) {
                let beer = exp(-mat.atten_sigma_thick.xyz * clamp(mat.atten_sigma_thick.w, 0.01, 0.25));
                trans = trans * beer * clamp(transmission * 0.92 + 0.05, 0.1, 0.96);
                if (max(trans.r, max(trans.g, trans.b)) < 0.02) {
                    trans = vec3<f32>(0.0);
                    rayQueryConfirmIntersection(&query);
                }
            } else if (blend_mode == 2u) {
                let tri = mesh_tris[inst.inst_ids.x + candidate.primitive_index];
                let op = clamp(candidate_alpha(candidate, mat, tri, 2.0), 0.0, 1.0);
                trans = trans * (1.0 - op);
                if (max(trans.r, max(trans.g, trans.b)) < 0.02) {
                    trans = vec3<f32>(0.0);
                    rayQueryConfirmIntersection(&query);
                }
            } else {
                let tri = mesh_tris[inst.inst_ids.x + candidate.primitive_index];
                if (candidate_alpha(candidate, mat, tri, 2.0) >= mat.trans_ior_cut_ao.z) {
                    trans = vec3<f32>(0.0);
                    rayQueryConfirmIntersection(&query);
                }
            }
        }
    }
    let committed = rayQueryGetCommittedIntersection(&query);
    if (committed.kind != RAY_QUERY_INTERSECTION_NONE) {
        return vec3<f32>(0.0);
    }
    return trans;
}

fn eval_probe_direct(
    pos: vec3<f32>, n: vec3<f32>, v: vec3<f32>, albedo: vec3<f32>, f0: vec3<f32>,
    metallic: f32, roughness: f32, seed: ptr<function, u32>, local_rays: ptr<function, u32>,
) -> vec3<f32> {
    let ndv = max(dot(n, v), 0.001);
    var total = vec3<f32>(0.0);
    let kd_base = (1.0 - metallic);

    let sun_dir = normalize(params.sun_dir_int.xyz);
    let sun_int = params.sun_dir_int.w;
    let ndl = max(dot(n, sun_dir), 0.0);
    if (sun_int > 0.005 && ndl > 0.0005) {
        var sun_vis = vec3<f32>(1.0);
        if ((params.dims_flags.w & 64u) == 0u) {
            sun_vis = probe_shadow_vis(pos + n * 0.006, sun_dir, 0.003, 180.0, local_rays);
        }
        let h = normalize(sun_dir + v);
        let f = f_schlick(max(dot(h, v), 0.0), f0);
        let diff_brdf = coupled_lambert_m48(ndv, ndl, roughness, f0);
        let li_sun = params.sun_col_rad.xyz * (sun_int * PI * 1.15) * sun_vis * ndl;
        total += kd_base * albedo * diff_brdf * li_sun;
    }

    let light_count = min(params.geometry_bases.x, 64u);
    for (var li = 0u; li < light_count; li++) {
        let lg = lights[li];
        let lint = lg.col_int.w;
        if (lint <= 0.0005) { continue; }
        let lpos = lg.pos_range.xyz;
        let lrange = max(lg.pos_range.w, 0.25);
        let kind = u32(lg.dir_kind.w + 0.5);
        let lflags = u32(lg.cone_phys.w + 0.5);
        let is_phys = (lflags & 1u) != 0u;
        let casts_sh = (lflags & 2u) != 0u;
        let two_sided = (lflags & 4u) != 0u;
        let sr = max(lg.cone_phys.z, 0.03);

        var sample_p = lpos;
        var ecos = 1.0;
        if (kind == 3u) {
            let hw = max(lg.cone_phys.x, 0.05);
            let hh = max(lg.cone_phys.y, 0.05);
            let area_onb = build_onb(normalize(lg.dir_kind.xyz + vec3<f32>(0.0, -1e-6, 0.0)));
            sample_p = lpos + area_onb * vec3<f32>((rand01(seed) * 2.0 - 1.0) * hw, (rand01(seed) * 2.0 - 1.0) * hh, 0.0);
        }
        // Emissive slab proxies are centred inside opaque geometry. End the
        // visibility segment on the receiver-facing surface, not inside it.
        if (kind == 3u && (lflags & 8u) != 0u) {
            let face = lg.dir_kind.xyz;
            sample_p += face * select(-lg.cone_phys.z, lg.cone_phys.z, dot(pos - lpos, face) > 0.0);
        }
        let to_l = sample_p - pos;
        let dist = length(to_l);
        if (dist >= lrange || dist <= 0.002) { continue; }
        let ldir = to_l / dist;
        let l_ndl = max(dot(n, ldir), 0.0);
        if (l_ndl <= 0.0005) { continue; }

        var cone = 1.0;
        if (kind == 2u) {
            let sfwd = normalize(lg.dir_kind.xyz + vec3<f32>(0.0, 1e-6, 0.0));
            cone = smoothstep(lg.cone_phys.y, max(lg.cone_phys.x, lg.cone_phys.y + 0.001), dot(-ldir, sfwd));
            if (cone <= 0.0001) { continue; }
        } else if (kind == 3u || kind == 4u) {
            let afwd = normalize(lg.dir_kind.xyz + vec3<f32>(0.0, -1e-6, 0.0));
            let raw_e = dot(-ldir, afwd);
            ecos = select(max(raw_e, 0.0), abs(raw_e), two_sided);
            if (ecos <= 0.005) { continue; }
        }

        var att: f32;
        if (is_phys) {
            let ratio = dist / lrange;
            let ratio2 = ratio * ratio;
            let win = clamp(1.0 - ratio2 * ratio2, 0.0, 1.0);
            att = ((win * win) / select(max(dist * dist, sr * sr), dist * dist, kind == 3u || kind == 4u)) * cone * ecos;
        } else {
            let fall = clamp(1.0 - dist / lrange, 0.0, 1.0);
            att = ((fall * fall) / (1.0 + dist * dist * 0.16)) * cone * ecos;
        }
        let scale = select(PI * 1.35, 1.0, is_phys);
        let unsh = kd_base * albedo * coupled_lambert_m48(ndv, l_ndl, roughness, f0) * lg.col_int.xyz * (lint * att * l_ndl * scale);
        var vis = vec3<f32>(1.0);
        if (casts_sh && max(unsh.r, max(unsh.g, unsh.b)) > 0.003) {
            vis = probe_shadow_vis(pos + n * 0.006, ldir, 0.003, max(dist - 0.03, 0.01), local_rays);
        }
        total += unsh * vis;
    }
    return total;
}

struct RcKeyInfo {
    base_slot: u32,
    tag: u32,
    cell_center: vec3<f32>,
    cell_size: f32,
    oct_lod: u32,
};

fn dgi_rc_make_key(pos: vec3<f32>, n: vec3<f32>) -> RcKeyInfo {
    let dist_cam = distance(pos, dgi_hdr.rc_and_cam.yzw);
    let lod = u32(clamp(floor(log2(max(dist_cam * 0.11, 1.0))), 0.0, 4.0));
    let cell_size = clamp(dgi_hdr.rc_and_cam.x, 0.20, 0.36) * f32(1u << lod);
    let p_off = pos + n * (0.28 * cell_size);
    let c = vec3<i32>(floor(p_off / cell_size));
    let oct = select(0u, 1u, n.x >= 0.0)
        | select(0u, 2u, n.y >= 0.0)
        | select(0u, 4u, n.z >= 0.0);
    let h1 = (bitcast<u32>(c.x) * 73856093u)
        ^ (bitcast<u32>(c.y) * 19349663u)
        ^ (bitcast<u32>(c.z) * 83492791u)
        ^ (oct * 2654435761u)
        ^ (lod * 374761393u);
    let tag = max(dgi_pcg(h1 ^ 0x9E3779B9u), 1u);
    let base_slot = dgi_pcg(h1) & DGI_RC_MASK;
    let center = (vec3<f32>(c) + vec3<f32>(0.5)) * cell_size;
    return RcKeyInfo(base_slot, tag, center, cell_size, oct | (lod << 8u));
}

fn dgi_rc_inject(pos: vec3<f32>, n: vec3<f32>, radiance: vec3<f32>) {
    if ((dgi_hdr.flags_frame.x & 4u) == 0u) { return; }
    let safe_r = clamp(radiance, vec3<f32>(0.0), vec3<f32>(32.0));
    let k = dgi_rc_make_key(pos, n);
    let frame16 = (dgi_hdr.flags_frame.y & 0xFFFFu) << 16u;
    for (var step = 0u; step < 4u; step++) {
        let slot = (k.base_slot + step) & DGI_RC_MASK;
        let existing = atomicLoad(&dgi_rc[slot].tag_key);
        if (existing == k.tag) {
            let old_meta = atomicLoad(&dgi_rc[slot].cell_meta);
            let old_cnt = min((old_meta & 0xFFu) + 1u, 24u);
            let alpha = max(1.0 / f32(max(old_cnt, 1u)), 0.10);
            let rg_old = unpack2x16float(atomicLoad(&dgi_rc[slot].rad_rg));
            let bc_old = unpack2x16float(atomicLoad(&dgi_rc[slot].rad_b_conf));
            let blended = mix(vec3<f32>(rg_old.x, rg_old.y, bc_old.x), safe_r, alpha);
            let conf = clamp(f32(old_cnt) / 6.0, 0.20, 1.0);
            let sp_old = vec3<f32>(
                bitcast<f32>(atomicLoad(&dgi_rc[slot].wx_bits)),
                bitcast<f32>(atomicLoad(&dgi_rc[slot].wy_bits)),
                bitcast<f32>(atomicLoad(&dgi_rc[slot].wz_bits)),
            );
            let sp_new = mix(sp_old, pos, alpha);
            atomicStore(&dgi_rc[slot].wx_bits, bitcast<u32>(sp_new.x));
            atomicStore(&dgi_rc[slot].wy_bits, bitcast<u32>(sp_new.y));
            atomicStore(&dgi_rc[slot].wz_bits, bitcast<u32>(sp_new.z));
            atomicStore(&dgi_rc[slot].rad_rg, pack2x16float(blended.xy));
            atomicStore(&dgi_rc[slot].rad_b_conf, pack2x16float(vec2<f32>(blended.z, conf)));
            atomicStore(&dgi_rc[slot].cell_meta, old_cnt | frame16);
            return;
        }
        if (existing == 0u) {
            let ex = atomicCompareExchangeWeak(&dgi_rc[slot].tag_key, 0u, k.tag);
            if (ex.exchanged || ex.old_value == k.tag) {
                atomicStore(&dgi_rc[slot].wx_bits, bitcast<u32>(pos.x));
                atomicStore(&dgi_rc[slot].wy_bits, bitcast<u32>(pos.y));
                atomicStore(&dgi_rc[slot].wz_bits, bitcast<u32>(pos.z));
                atomicStore(&dgi_rc[slot].normal_oct_lod, k.oct_lod);
                atomicStore(&dgi_rc[slot].rad_rg, pack2x16float(safe_r.xy));
                atomicStore(&dgi_rc[slot].rad_b_conf, pack2x16float(vec2<f32>(safe_r.z, 0.25)));
                atomicStore(&dgi_rc[slot].cell_meta, 1u | frame16);
                atomicAdd(&dgi_sched.rc_telemetry[2], 1u);
                return;
            }
        }
    }
}

fn dgi_volume_coverage(vol: GiVolumeDescGpu, pos: vec3<f32>) -> f32 {
    let flags = bitcast<u32>(vol.spacing_and_flags.w);
    if ((flags & 1u) == 0u) { return 0.0; }
    let is_obb = (flags & 2u) != 0u;
    let spacing = max(vol.spacing_and_flags.xyz, vec3<f32>(0.1));
    if (is_obb) {
        let he = vec3<f32>(vol.obb_axis_x.w, vol.obb_axis_y.w, vol.obb_axis_z.w);
        let rel = pos - vol.origin_or_center.xyz;
        let local = vec3<f32>(dot(rel, vol.obb_axis_x.xyz), dot(rel, vol.obb_axis_y.xyz), dot(rel, vol.obb_axis_z.xyz));
        let margin = he - abs(local);
        let min_m = min(margin.x, min(margin.y, margin.z));
        if (min_m <= 0.0) { return 0.0; }
        let bw = clamp(min_m / max(vol.origin_or_center.w, 0.1), 0.0, 1.0);
        return bw * bw * (3.0 - 2.0 * bw);
    } else {
        let max_ext = vec3<f32>(7.0 * spacing.x, 3.0 * spacing.y, 7.0 * spacing.z);
        let local = pos - vol.origin_or_center.xyz;
        if (any(local < vec3<f32>(0.0)) || any(local > max_ext)) { return 0.0; }
        let m3 = min(local, max_ext - local);
        let min_m = min(m3.x, min(m3.y, m3.z));
        let bw = clamp(min_m / max(vol.origin_or_center.w, 0.1), 0.0, 1.0);
        return bw * bw * (3.0 - 2.0 * bw);
    }
}

fn dgi_sample_single_volume(vol_idx: u32, world_pos: vec3<f32>, normal: vec3<f32>, view_dir: vec3<f32>) -> vec4<f32> {
    let vol = dgi_hdr.volumes[vol_idx];
    let flags = bitcast<u32>(vol.spacing_and_flags.w);
    if ((flags & 1u) == 0u) { return vec4<f32>(0.0); }
    let is_obb = (flags & 2u) != 0u;
    let spacing = max(vol.spacing_and_flags.xyz, vec3<f32>(0.1));
    let min_s = min(spacing.x, min(spacing.y, spacing.z));
    let anti_leak = (dgi_hdr.flags_frame.x & 32u) != 0u;
    let eff_bs = select(min_s, min(min_s, 0.75), anti_leak);
    let biased = world_pos + normal * (dgi_hdr.params0.x * eff_bs) + view_dir * (dgi_hdr.params0.y * eff_bs);

    var grid_coord = vec3<f32>(0.0);
    var border_w = 0.0;
    if (is_obb) {
        let he = vec3<f32>(vol.obb_axis_x.w, vol.obb_axis_y.w, vol.obb_axis_z.w);
        let rel = biased - vol.origin_or_center.xyz;
        let local = vec3<f32>(dot(rel, vol.obb_axis_x.xyz), dot(rel, vol.obb_axis_y.xyz), dot(rel, vol.obb_axis_z.xyz));
        let margin = he - abs(local);
        let min_m = min(margin.x, min(margin.y, margin.z));
        if (min_m <= 0.0) { return vec4<f32>(0.0); }
        let obb_feather = min(max(vol.origin_or_center.w, 0.08), 0.25);
        let bw = clamp(min_m / obb_feather, 0.0, 1.0);
        border_w = bw * bw * (3.0 - 2.0 * bw);
        grid_coord = (local + he) / spacing;
    } else {
        let max_ext = vec3<f32>(7.0 * spacing.x, 3.0 * spacing.y, 7.0 * spacing.z);
        let local = biased - vol.origin_or_center.xyz;
        if (any(local < vec3<f32>(0.0)) || any(local > max_ext)) { return vec4<f32>(0.0); }
        let m3 = min(local, max_ext - local);
        let min_m = min(m3.x, min(m3.y, m3.z));
        let bw = clamp(min_m / max(vol.origin_or_center.w, 0.1), 0.0, 1.0);
        border_w = bw * bw * (3.0 - 2.0 * bw);
        grid_coord = local / spacing;
    }

    let bx = clamp(i32(floor(grid_coord.x)), 0, DGI_GRID_X - 2);
    let by = clamp(i32(floor(grid_coord.y)), 0, DGI_GRID_Y - 2);
    let bz = clamp(i32(floor(grid_coord.z)), 0, DGI_GRID_Z - 2);
    let f = clamp(grid_coord - vec3<f32>(f32(bx), f32(by), f32(bz)), vec3<f32>(0.0), vec3<f32>(1.0));
    let base_idx = u32(vol.anchor_and_base.w);

    var acc = vec3<f32>(0.0);
    var w_sum = 0.0;
    for (var c = 0; c < 8; c++) {
        let dx = c & 1;
        let dy = (c >> 1) & 1;
        let dz = (c >> 2) & 1;
        let sinfo = dgi_logical_to_slot(vol, bx + dx, by + dy, bz + dz);
        let p = dgi_probes[base_idx + sinfo.slot];
        let conf = p.reloc_conf.w;
        let cls = p.state_meta.x;
        if (conf <= 0.001 || p.state_meta.w != sinfo.tag || cls == DGI_CLASS_INSIDE_GEOM || cls == DGI_CLASS_INACTIVE) {
            continue;
        }
        let trilin = select(1.0 - f.x, f.x, dx == 1)
            * select(1.0 - f.y, f.y, dy == 1)
            * select(1.0 - f.z, f.z, dz == 1);
        if (trilin <= 1e-6) { continue; }
        let probe_pos = sinfo.base_pos + p.reloc_conf.xyz;
        var geom_w = 1.0;
        var vis = 1.0;
        if (anti_leak) {
            let true_to_p = probe_pos - world_pos;
            let true_dist = max(length(true_to_p), 1e-4);
            let ndp = dot(true_to_p / true_dist, normal);
            if (ndp <= 0.0) { continue; }
            geom_w = ndp * ndp;
            let b_vec = biased - probe_pos;
            let b_dist = max(length(b_vec), 1e-4);
            vis = dgi_eval_probe_vis(p, b_vec / b_dist, b_dist);
        }
        let w = trilin * geom_w * vis * conf;
        if (w > 1e-7) {
            acc += dgi_eval_probe_irrad(p, normal) * w;
            w_sum += w;
        }
    }
    if (w_sum > 1e-6) {
        let norm_w = select(w_sum, max(w_sum, 0.08), anti_leak);
        return vec4<f32>(acc / norm_w, select(max(border_w, 0.05), max(border_w, 0.999), is_obb && border_w > 0.25));
    }
    return vec4<f32>(0.0);
}

fn dgi_sample_one_level(world_pos: vec3<f32>, normal: vec3<f32>, view_dir: vec3<f32>) -> vec4<f32> {
    let vc = min(dgi_hdr.counts.x, 8u);
    for (var pass_obb = 0u; pass_obb < 2u; pass_obb++) {
        let want_obb = pass_obb == 0u;
        for (var i = 0u; i < vc; i++) {
            let vol = dgi_hdr.volumes[i];
            let is_obb = (bitcast<u32>(vol.spacing_and_flags.w) & 2u) != 0u;
            if (is_obb != want_obb) { continue; }
            if (dgi_volume_coverage(vol, world_pos) > 0.05) {
                return dgi_sample_single_volume(i, world_pos, normal, view_dir);
            }
        }
    }
    return vec4<f32>(0.0);
}

fn dgi_is_backface_hit(hit: RayIntersection, ray_dir: vec3<f32>) -> bool {
    let inst = instances[hit.instance_index];
    let mat = materials[inst.inst_ids.y];
    if ((mat.tex_and_flags.w & 64u) != 0u || mat.trans_ior_cut_ao.x > 0.05) {
        return false;
    }
    if (!hit.front_face) {
        return true;
    }
    let tri = mesh_tris[inst.inst_ids.x + hit.primitive_index];
    let w0 = 1.0 - hit.barycentrics.x - hit.barycentrics.y;
    let local_n = tri.n0.xyz * w0 + tri.n1.xyz * hit.barycentrics.x + tri.n2.xyz * hit.barycentrics.y;
    let n_mat = mat3x3<f32>(inst.normal_col0.xyz, inst.normal_col1.xyz, inst.normal_col2.xyz);
    let raw_wn = n_mat * local_n;
    if (dot(raw_wn, raw_wn) > 1e-8) {
        return dot(normalize(raw_wn), ray_dir) > 0.12;
    }
    return false;
}

@compute @workgroup_size(32, 1, 1)
fn cs_probe_update(
    @builtin(workgroup_id) wid: vec3<u32>,
    @builtin(local_invocation_index) lid: u32,
) {
    let sched_count = atomicLoad(&dgi_sched.indirect_dispatch[0]);
    if (wid.x >= sched_count) { return; }
    let p_idx = dgi_sched.scheduled_probes[wid.x];
    let v_idx = p_idx / DGI_PROBES_PER_VOL;
    let slot = p_idx % DGI_PROBES_PER_VOL;
    let vol = dgi_hdr.volumes[v_idx];
    let l_coord = dgi_slot_to_logical(vol, slot);
    let sinfo = dgi_logical_to_slot(vol, l_coord.x, l_coord.y, l_coord.z);
    let prev_p = dgi_probes[p_idx];
    let spacing = max(vol.spacing_and_flags.xyz, vec3<f32>(0.2));
    let ro = sinfo.base_pos + prev_p.reloc_conf.xyz;
    let frame = params.dims_flags.z;
    let max_dist = clamp(max(spacing.x, max(spacing.y, spacing.z)) * 4.5, 16.0, dgi_hdr.cam_fwd_dist.w);
    let enable_ibl = (params.dims_flags.w & 32u) != 0u;

    var seed = pcg_hash(p_idx * 7583u + lid * 1664525u + frame * 26699u + 113u);
    let rot_phi = fract(f32(frame & 1023u) * 0.6180339887) * 2.0 * PI;
    let y_fib = 1.0 - ((f32(lid) + 0.5) / 32.0) * 2.0;
    let r_fib = sqrt(max(1.0 - y_fib * y_fib, 0.0));
    let phi_fib = 2.39996323 * f32(lid) + rot_phi;
    let dir = normalize(vec3<f32>(cos(phi_fib) * r_fib, y_fib, sin(phi_fib) * r_fib));

    var rays = 1u;
    local_tex_samples = 0u;
    let hit = probe_query_hit(ro, dir, 0.008, max_dist);

    var rad = vec3<f32>(0.0);
    var dist_hit = max_dist;
    var rflags = 0u;

    if (hit.kind == 0u) {
        rad = select(vec3<f32>(0.0), eval_physical_sky(dir), enable_ibl);
    } else {
        rflags = 1u;
        dist_hit = hit.t;
        if (dgi_is_backface_hit(hit, dir)) {
            rflags = 3u;
        } else {
            let hpos = ro + dir * hit.t;
            let mat_s = sample_probe_hit_material(hit, dir);
            if (mat_s.unlit) {
                rad = clamp_secondary_firefly(mat_s.albedo + probe_emissive_filter(mat_s.emissive), 6.0);
            } else if (mat_s.transmission > 0.05) {
                let sky_b = select(vec3<f32>(0.0), eval_physical_sky(dir), enable_ibl);
                let beer = exp(-mat_s.sigma_a * clamp(mat_s.thickness, 0.01, 0.25));
                rad = clamp_secondary_firefly(sky_b * beer * mat_s.transmission + mat_s.emissive, 6.0);
                dist_hit = max_dist;
            } else {
                let hn = mat_s.normal;
                let d_res = eval_probe_direct(hpos, hn, -dir, mat_s.albedo, mat_s.f0, mat_s.metallic, mat_s.roughness, &seed, &rays);
                var multi_b = vec3<f32>(0.0);
                if (u32(round(dgi_hdr.params0.w)) >= 2u) {
                    let prev_gi = dgi_sample_one_level(hpos, hn, -dir);
                    let safe_alb = clamp(mat_s.albedo, vec3<f32>(0.0), vec3<f32>(0.88)) * (1.0 - mat_s.metallic);
                    multi_b = safe_alb * (1.0 / PI) * prev_gi.xyz * mat_s.occlusion;
                }
                rad = clamp_secondary_firefly(d_res + probe_emissive_filter(mat_s.emissive) + multi_b, 5.5);
                dgi_rc_inject(hpos, hn, rad);
            }
        }
    }

    wg_dgi_dir[lid] = dir;
    wg_dgi_rad[lid] = rad;
    wg_dgi_dist[lid] = dist_hit;
    wg_dgi_flags[lid] = rflags;
    if (lid == 0u) {
        atomicStore(&wg_rays, 0u);
        atomicStore(&wg_tex, 0u);
    }
    workgroupBarrier();
    atomicAdd(&wg_rays, rays);
    if (local_tex_samples > 0u) {
        atomicAdd(&wg_tex, local_tex_samples);
    }
    workgroupBarrier();

    if (lid == 0u) {
        let wr = atomicLoad(&wg_rays);
        let wt = atomicLoad(&wg_tex);
        atomicAdd(&ray_counter[0], wr);
        atomicAdd(&dgi_sched.telemetry[8], wr);
        if (wt > 0u) { atomicAdd(&ray_counter[1], wt); }

        let reloc_on = (dgi_hdr.flags_frame.x & 1u) != 0u;
        let classify_on = (dgi_hdr.flags_frame.x & 2u) != 0u;
        let min_s = min(spacing.x, min(spacing.y, spacing.z));
        let min_clear = min_s * 0.24;
        let max_off = spacing * 0.45;

        var backface_cnt = 0u;
        var hit_cnt = 0u;
        var closest_bf_t = 1e9;
        var closest_bf_dir = vec3<f32>(0.0);
        var closest_ff_t = 1e9;
        var closest_ff_dir = vec3<f32>(0.0);

        var irr_acc = array<vec3<f32>, 6>(vec3<f32>(0.0), vec3<f32>(0.0), vec3<f32>(0.0), vec3<f32>(0.0), vec3<f32>(0.0), vec3<f32>(0.0));
        var d_acc = array<f32, 6>(0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
        var d2_acc = array<f32, 6>(0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
        var min_d = array<f32, 6>(max_dist, max_dist, max_dist, max_dist, max_dist, max_dist);
        var bf_acc = array<f32, 6>(0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
        var w_acc = array<f32, 6>(0.0, 0.0, 0.0, 0.0, 0.0, 0.0);

        for (var k = 0u; k < 32u; k++) {
            let kd = wg_dgi_dir[k];
            let kr = wg_dgi_rad[k];
            let kt = wg_dgi_dist[k];
            let kf = wg_dgi_flags[k];
            let is_hit = (kf & 1u) != 0u;
            let is_bf = (kf & 2u) != 0u;
            if (is_hit) { hit_cnt += 1u; }
            if (is_bf) {
                backface_cnt += 1u;
                if (kt < closest_bf_t) {
                    closest_bf_t = kt;
                    closest_bf_dir = kd;
                }
            } else if (is_hit && kt < closest_ff_t) {
                closest_ff_t = kt;
                closest_ff_dir = kd;
            }

            let aw = array<f32, 6>(
                max(kd.x, 0.0), max(-kd.x, 0.0),
                max(kd.y, 0.0), max(-kd.y, 0.0),
                max(kd.z, 0.0), max(-kd.z, 0.0),
            );
            for (var ax = 0u; ax < 6u; ax++) {
                let w = aw[ax];
                if (w > 1e-4) {
                    if (!is_bf) {
                        // valid_w already normalises over this hemisphere. E = PI * mean_cos(L).
                        irr_acc[ax] += kr * (w * PI);
                        d_acc[ax] += kt * w;
                        d2_acc[ax] += (kt * kt) * w;
                        if (w > 0.16 && kt < min_d[ax]) {
                            min_d[ax] = kt;
                        }
                    } else {
                        bf_acc[ax] += w;
                    }
                    w_acc[ax] += w;
                }
            }
        }

        var reloc = prev_p.reloc_conf.xyz;
        let bf_ratio = f32(backface_cnt) / 32.0;
        if (reloc_on) {
            var push = vec3<f32>(0.0);
            if (bf_ratio > 0.18 && closest_bf_t < min_s * 1.5) {
                push += closest_bf_dir * min(closest_bf_t + min_clear * 0.65, min_s * 0.30);
            } else if (closest_ff_t < min_clear) {
                push -= closest_ff_dir * ((min_clear - closest_ff_t) * 0.65);
            }
            reloc = clamp(reloc + push, -max_off, max_off);
        } else {
            reloc = vec3<f32>(0.0);
        }

        var out_p = prev_p;
        out_p.state_meta.w = sinfo.tag;
        let prev_conf = prev_p.reloc_conf.w;
        let reason_b = prev_p.state_meta.z & 0xFFu;
        let reactive = select(0u, ((prev_p.state_meta.z >> 8u) & 0xFFu) - 1u, ((prev_p.state_meta.z >> 8u) & 0xFFu) > 0u);

        if (classify_on && bf_ratio > 0.52) {
            out_p.reloc_conf = vec4<f32>(reloc, 0.0);
            out_p.state_meta.x = DGI_CLASS_INSIDE_GEOM;
            out_p.state_meta.z = 8u | (reactive << 8u);
            dgi_probes[p_idx] = out_p;
            return;
        }

        let eff_hyst = select(select(dgi_hdr.params0.z, 0.20, reactive > 0u), 0.0, prev_conf < 0.05);
        let alpha = 1.0 - clamp(eff_hyst, 0.0, 0.96);
        var peak_irr = 0.0;

        for (var ax = 0u; ax < 6u; ax++) {
            let valid_w = max(w_acc[ax] - bf_acc[ax], 0.0);
            let bfr = bf_acc[ax] / max(w_acc[ax], 1e-4);
            if (valid_w > 1e-4) {
                let new_irr = irr_acc[ax] / valid_w;
                let new_d = d_acc[ax] / valid_w;
                let new_d2 = d2_acc[ax] / valid_w;
                let old_irr = prev_p.irrad[ax].xyz;
                let blended = select(mix(old_irr, new_irr, alpha), new_irr, prev_conf < 0.05);
                let err = length(new_irr - old_irr);
                out_p.irrad[ax] = vec4<f32>(blended, err);
                peak_irr = max(peak_irr, max(blended.x, max(blended.y, blended.z)));

                let old_m = prev_p.moments[ax];
                let bd = select(mix(old_m.x, new_d, alpha), new_d, prev_conf < 0.05);
                let bd2 = select(mix(old_m.y, new_d2, alpha), new_d2, prev_conf < 0.05);
                let bmin = select(mix(old_m.z, min_d[ax], max(alpha, 0.35)), min_d[ax], prev_conf < 0.05 || reactive > 0u);
                out_p.moments[ax] = vec4<f32>(bd, bd2, bmin, bfr);
            }
        }

        let new_conf = clamp(prev_conf + 0.34, 0.34, 1.0);
        out_p.reloc_conf = vec4<f32>(reloc, new_conf);
        if (classify_on && hit_cnt == 0u && peak_irr < 1e-5) {
            out_p.state_meta.x = DGI_CLASS_INACTIVE;
        } else if (length(reloc) > 0.02) {
            out_p.state_meta.x = DGI_CLASS_RELOCATED;
        } else {
            out_p.state_meta.x = DGI_CLASS_ACTIVE;
        }
        out_p.state_meta.z = reason_b | (reactive << 8u);
        dgi_probes[p_idx] = out_p;
    }
}
"#,
    include_str!("../material_brdf.wgsl"),
    include_str!("../material_alpha.wgsl"),
    r#"
const DGI_GRID_X: i32 = 8;
const DGI_GRID_Y: i32 = 4;
const DGI_GRID_Z: i32 = 8;
const DGI_PROBES_PER_VOL: u32 = 256u;
const DGI_RC_MASK: u32 = 65535u;
const DGI_CLASS_PENDING: u32 = 0u;
const DGI_CLASS_ACTIVE: u32 = 1u;
const DGI_CLASS_RELOCATED: u32 = 2u;
const DGI_CLASS_INSIDE_GEOM: u32 = 3u;
const DGI_CLASS_INACTIVE: u32 = 4u;
const DGI_CLASS_INVALIDATED: u32 = 5u;

struct GiVolumeDescGpu {
    origin_or_center: vec4<f32>,
    spacing_and_flags: vec4<f32>,
    anchor_and_base: vec4<i32>,
    obb_axis_x: vec4<f32>,
    obb_axis_y: vec4<f32>,
    obb_axis_z: vec4<f32>,
};
struct GiDirtyRegionGpu {
    bmin_reason: vec4<f32>,
    bmax_strength: vec4<f32>,
};
struct DragonGiHeaderGpu {
    counts: vec4<u32>,
    params0: vec4<f32>,
    flags_frame: vec4<u32>,
    rc_and_cam: vec4<f32>,
    cam_fwd_dist: vec4<f32>,
    volumes: array<GiVolumeDescGpu, 8>,
    dirty_regions: array<GiDirtyRegionGpu, 16>,
};
struct DragonGiScheduleGpu {
    indirect_dispatch: array<atomic<u32>, 4>,
    telemetry: array<atomic<u32>, 12>,
    rc_telemetry: array<atomic<u32>, 4>,
    scheduled_probes: array<u32, 2048>,
};
struct DragonGiProbeGpu {
    reloc_conf: vec4<f32>,
    state_meta: vec4<u32>,
    irrad: array<vec4<f32>, 6>,
    moments: array<vec4<f32>, 6>,
};
struct RadianceCacheCellGpu {
    tag_key: atomic<u32>,
    cell_meta: atomic<u32>,
    rad_rg: atomic<u32>,
    rad_b_conf: atomic<u32>,
    wx_bits: atomic<u32>,
    wy_bits: atomic<u32>,
    wz_bits: atomic<u32>,
    normal_oct_lod: atomic<u32>,
};
fn dgi_pcg(v_in: u32) -> u32 {
    let state = v_in * 747796405u + 2891336453u;
    let word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return (word >> 22u) ^ word;
}
fn dgi_pos_mod(a: i32, m: i32) -> i32 {
    let r = a % m;
    return select(r, r + m, r < 0);
}
struct DgiSlotInfo {
    slot: u32,
    tag: u32,
    base_pos: vec3<f32>,
};
fn dgi_logical_to_slot(vol: GiVolumeDescGpu, lx: i32, ly: i32, lz: i32) -> DgiSlotInfo {
    let flags = bitcast<u32>(vol.spacing_and_flags.w);
    let is_obb = (flags & 2u) != 0u;
    let spacing = vol.spacing_and_flags.xyz;
    if (is_obb) {
        let slot = u32((lz * DGI_GRID_Y + ly) * DGI_GRID_X + lx);
        let he = vec3<f32>(vol.obb_axis_x.w, vol.obb_axis_y.w, vol.obb_axis_z.w);
        let local_off = vec3<f32>(-he.x + f32(lx) * spacing.x, -he.y + f32(ly) * spacing.y, -he.z + f32(lz) * spacing.z);
        let wp = vol.origin_or_center.xyz
            + vol.obb_axis_x.xyz * local_off.x
            + vol.obb_axis_y.xyz * local_off.y
            + vol.obb_axis_z.xyz * local_off.z;
        let tag = max(dgi_pcg(u32(vol.anchor_and_base.x) * 73856093u + slot * 19349663u + 17u), 1u);
        return DgiSlotInfo(slot, tag, wp);
    } else {
        let wx = vol.anchor_and_base.x + lx;
        let wy = vol.anchor_and_base.y + ly;
        let wz = vol.anchor_and_base.z + lz;
        let tx = dgi_pos_mod(wx, DGI_GRID_X);
        let ty = dgi_pos_mod(wy, DGI_GRID_Y);
        let tz = dgi_pos_mod(wz, DGI_GRID_Z);
        let slot = u32((tz * DGI_GRID_Y + ty) * DGI_GRID_X + tx);
        let wp = vec3<f32>(f32(wx) * spacing.x, f32(wy) * spacing.y, f32(wz) * spacing.z);
        let h = (bitcast<u32>(wx) * 73856093u)
            ^ (bitcast<u32>(wy) * 19349663u)
            ^ (bitcast<u32>(wz) * 83492791u)
            ^ (bitcast<u32>(vol.anchor_and_base.w) * 2654435761u);
        return DgiSlotInfo(slot, max(dgi_pcg(h), 1u), wp);
    }
}
fn dgi_slot_to_logical(vol: GiVolumeDescGpu, slot: u32) -> vec3<i32> {
    let flags = bitcast<u32>(vol.spacing_and_flags.w);
    let is_obb = (flags & 2u) != 0u;
    let sx = i32(slot % 8u);
    let sy = i32((slot / 8u) % 4u);
    let sz = i32(slot / 32u);
    if (is_obb) { return vec3<i32>(sx, sy, sz); }
    let ax = dgi_pos_mod(vol.anchor_and_base.x, DGI_GRID_X);
    let ay = dgi_pos_mod(vol.anchor_and_base.y, DGI_GRID_Y);
    let az = dgi_pos_mod(vol.anchor_and_base.z, DGI_GRID_Z);
    return vec3<i32>(
        dgi_pos_mod(sx - ax, DGI_GRID_X),
        dgi_pos_mod(sy - ay, DGI_GRID_Y),
        dgi_pos_mod(sz - az, DGI_GRID_Z),
    );
}
fn dgi_eval_probe_irrad(p: DragonGiProbeGpu, n: vec3<f32>) -> vec3<f32> {
    let n2 = n * n;
    let ix = select(p.irrad[1].xyz, p.irrad[0].xyz, n.x >= 0.0);
    let iy = select(p.irrad[3].xyz, p.irrad[2].xyz, n.y >= 0.0);
    let iz = select(p.irrad[5].xyz, p.irrad[4].xyz, n.z >= 0.0);
    return ix * n2.x + iy * n2.y + iz * n2.z;
}
fn dgi_eval_probe_vis(p: DragonGiProbeGpu, dir_from_probe: vec3<f32>, dist: f32) -> f32 {
    let n2 = dir_from_probe * dir_from_probe;
    let mx = select(p.moments[1], p.moments[0], dir_from_probe.x >= 0.0);
    let my = select(p.moments[3], p.moments[2], dir_from_probe.y >= 0.0);
    let mz = select(p.moments[5], p.moments[4], dir_from_probe.z >= 0.0);
    let mean = mx.x * n2.x + my.x * n2.y + mz.x * n2.z;
    let mean2 = mx.y * n2.x + my.y * n2.y + mz.y * n2.z;
    let min_hit = mx.z * n2.x + my.z * n2.y + mz.z * n2.z;
    var vis = 1.0;
    if (dist > mean) {
        let variance = max(mean2 - mean * mean, 0.0002);
        let gap = dist - mean;
        let cheb = variance / (variance + gap * gap);
        let c3 = cheb * cheb * cheb;
        vis = c3 * c3;
    }
    if (dist > min_hit + 0.02) {
        let pen = clamp((dist - (min_hit + 0.02)) / 0.08, 0.0, 1.0);
        let g = 1.0 - pen;
        vis = vis * g * g * g;
    }
    return clamp(vis, 0.0, 1.0);
}
"#
);

/// Pure-compute (non-`rayQuery`) screen-space DragonGI multi-volume/clipmap evaluation,
/// Shared World-Space Radiance Cache query & injection (`WS14`), and live diagnostic views (`WS47`).
const PROD_DGI_APPLY_WGSL: &str = concat!(
    include_str!("svgf_reprojection.wgsl"),
    r#"
const PI: f32 = 3.14159265359;
const DGI_GRID_X: i32 = 8;
const DGI_GRID_Y: i32 = 4;
const DGI_GRID_Z: i32 = 8;
const DGI_PROBES_PER_VOL: u32 = 256u;
const DGI_RC_MASK: u32 = 65535u;
const DGI_CLASS_PENDING: u32 = 0u;
const DGI_CLASS_ACTIVE: u32 = 1u;
const DGI_CLASS_RELOCATED: u32 = 2u;
const DGI_CLASS_INSIDE_GEOM: u32 = 3u;
const DGI_CLASS_INACTIVE: u32 = 4u;
const DGI_CLASS_INVALIDATED: u32 = 5u;

struct ProdParams {
    cam_pos: vec4<f32>,
    cam_right: vec4<f32>,
    cam_up: vec4<f32>,
    cam_fwd: vec4<f32>,
    prev_view_proj: mat4x4<f32>,
    sun_dir_int: vec4<f32>,
    sun_col_rad: vec4<f32>,
    sky_col_gi: vec4<f32>,
    ground_col_ao: vec4<f32>,
    area_pos_rad: vec4<f32>,
    area_col_int: vec4<f32>,
    area_size_on: vec4<f32>,
    point_pos_rad: vec4<f32>,
    point_col_int: vec4<f32>,
    point_phys_cfg: vec4<f32>,
    spot_pos_rad: vec4<f32>,
    spot_col_int: vec4<f32>,
    spot_dir_fog: vec4<f32>,
    spot_cone_phys: vec4<f32>,
    grading_wb_con: vec4<f32>,
    grading_lift_vib: vec4<f32>,
    grading_gam_vig: vec4<f32>,
    grading_gain_tm: vec4<f32>,
    dims_flags: vec4<u32>,
    geometry_bases: vec4<u32>,
    budget_cfg: vec4<u32>,
    prev_cam_pos: vec4<f32>,
    hdri_cfg: vec4<f32>,
};

struct GiVolumeDescGpu {
    origin_or_center: vec4<f32>,
    spacing_and_flags: vec4<f32>,
    anchor_and_base: vec4<i32>,
    obb_axis_x: vec4<f32>,
    obb_axis_y: vec4<f32>,
    obb_axis_z: vec4<f32>,
};
struct GiDirtyRegionGpu {
    bmin_reason: vec4<f32>,
    bmax_strength: vec4<f32>,
};
struct DragonGiHeaderGpu {
    counts: vec4<u32>,
    params0: vec4<f32>,
    flags_frame: vec4<u32>,
    rc_and_cam: vec4<f32>,
    cam_fwd_dist: vec4<f32>,
    volumes: array<GiVolumeDescGpu, 8>,
    dirty_regions: array<GiDirtyRegionGpu, 16>,
};
struct DragonGiScheduleGpu {
    indirect_dispatch: array<atomic<u32>, 4>,
    telemetry: array<atomic<u32>, 12>,
    rc_telemetry: array<atomic<u32>, 4>,
    scheduled_probes: array<u32, 2048>,
};
struct DragonGiProbeGpu {
    reloc_conf: vec4<f32>,
    state_meta: vec4<u32>,
    irrad: array<vec4<f32>, 6>,
    moments: array<vec4<f32>, 6>,
};
struct RadianceCacheCellGpu {
    tag_key: atomic<u32>,
    cell_meta: atomic<u32>,
    rad_rg: atomic<u32>,
    rad_b_conf: atomic<u32>,
    wx_bits: atomic<u32>,
    wy_bits: atomic<u32>,
    wz_bits: atomic<u32>,
    normal_oct_lod: atomic<u32>,
};

@group(0) @binding(0) var<storage, read> params: ProdParams;
@group(0) @binding(1) var<storage, read_write> hdr_fp16: array<vec2<u32>>;
@group(0) @binding(2) var<storage, read_write> albedo_fp16: array<vec2<u32>>;
@group(0) @binding(3) var<storage, read> gbuf_curr: array<vec4<u32>>;
@group(0) @binding(4) var<storage, read> hit_positions: array<vec4<f32>>;
@group(0) @binding(5) var<storage, read> dgi_hdr: DragonGiHeaderGpu;
@group(0) @binding(6) var<storage, read_write> dgi_sched: DragonGiScheduleGpu;
@group(0) @binding(7) var<storage, read> dgi_probes: array<DragonGiProbeGpu>;
@group(0) @binding(8) var<storage, read_write> dgi_rc: array<RadianceCacheCellGpu>;

fn unpack_hdr16_w(p: vec2<u32>) -> vec4<f32> {
    let rg = unpack2x16float(p.x);
    let ba = unpack2x16float(p.y);
    return vec4<f32>(rg.x, rg.y, ba.x, ba.y);
}
fn pack_hdr16_w(c: vec3<f32>, w: f32) -> vec2<u32> {
    let clamped = clamp(c, vec3<f32>(0.0), vec3<f32>(65000.0));
    return vec2<u32>(pack2x16float(clamped.rg), pack2x16float(vec2<f32>(clamped.b, w)));
}
fn dgi_pcg(v_in: u32) -> u32 {
    let state = v_in * 747796405u + 2891336453u;
    let word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return (word >> 22u) ^ word;
}
fn dgi_pos_mod(a: i32, m: i32) -> i32 {
    let r = a % m;
    return select(r, r + m, r < 0);
}
struct DgiSlotInfo {
    slot: u32,
    tag: u32,
    base_pos: vec3<f32>,
};
fn dgi_logical_to_slot(vol: GiVolumeDescGpu, lx: i32, ly: i32, lz: i32) -> DgiSlotInfo {
    let flags = bitcast<u32>(vol.spacing_and_flags.w);
    let is_obb = (flags & 2u) != 0u;
    let spacing = vol.spacing_and_flags.xyz;
    if (is_obb) {
        let slot = u32((lz * DGI_GRID_Y + ly) * DGI_GRID_X + lx);
        let he = vec3<f32>(vol.obb_axis_x.w, vol.obb_axis_y.w, vol.obb_axis_z.w);
        let local_off = vec3<f32>(-he.x + f32(lx) * spacing.x, -he.y + f32(ly) * spacing.y, -he.z + f32(lz) * spacing.z);
        let wp = vol.origin_or_center.xyz
            + vol.obb_axis_x.xyz * local_off.x
            + vol.obb_axis_y.xyz * local_off.y
            + vol.obb_axis_z.xyz * local_off.z;
        let tag = max(dgi_pcg(u32(vol.anchor_and_base.x) * 73856093u + slot * 19349663u + 17u), 1u);
        return DgiSlotInfo(slot, tag, wp);
    } else {
        let wx = vol.anchor_and_base.x + lx;
        let wy = vol.anchor_and_base.y + ly;
        let wz = vol.anchor_and_base.z + lz;
        let tx = dgi_pos_mod(wx, DGI_GRID_X);
        let ty = dgi_pos_mod(wy, DGI_GRID_Y);
        let tz = dgi_pos_mod(wz, DGI_GRID_Z);
        let slot = u32((tz * DGI_GRID_Y + ty) * DGI_GRID_X + tx);
        let wp = vec3<f32>(f32(wx) * spacing.x, f32(wy) * spacing.y, f32(wz) * spacing.z);
        let h = (bitcast<u32>(wx) * 73856093u)
            ^ (bitcast<u32>(wy) * 19349663u)
            ^ (bitcast<u32>(wz) * 83492791u)
            ^ (bitcast<u32>(vol.anchor_and_base.w) * 2654435761u);
        return DgiSlotInfo(slot, max(dgi_pcg(h), 1u), wp);
    }
}
fn dgi_eval_probe_irrad(p: DragonGiProbeGpu, n: vec3<f32>) -> vec3<f32> {
    let n2 = n * n;
    let ix = select(p.irrad[1].xyz, p.irrad[0].xyz, n.x >= 0.0);
    let iy = select(p.irrad[3].xyz, p.irrad[2].xyz, n.y >= 0.0);
    let iz = select(p.irrad[5].xyz, p.irrad[4].xyz, n.z >= 0.0);
    return ix * n2.x + iy * n2.y + iz * n2.z;
}
fn dgi_eval_probe_moments(p: DragonGiProbeGpu, dir: vec3<f32>) -> vec3<f32> {
    let n2 = dir * dir;
    let mx = select(p.moments[1], p.moments[0], dir.x >= 0.0);
    let my = select(p.moments[3], p.moments[2], dir.y >= 0.0);
    let mz = select(p.moments[5], p.moments[4], dir.z >= 0.0);
    return vec3<f32>(
        mx.x * n2.x + my.x * n2.y + mz.x * n2.z,
        mx.y * n2.x + my.y * n2.y + mz.y * n2.z,
        mx.z * n2.x + my.z * n2.y + mz.z * n2.z,
    );
}
fn dgi_eval_probe_vis(p: DragonGiProbeGpu, dir_from_probe: vec3<f32>, dist: f32) -> f32 {
    let m = dgi_eval_probe_moments(p, dir_from_probe);
    let mean = m.x;
    let mean2 = m.y;
    let min_hit = m.z;
    var vis = 1.0;
    if (dist > mean) {
        let variance = max(mean2 - mean * mean, 0.0002);
        let gap = dist - mean;
        let cheb = variance / (variance + gap * gap);
        let c3 = cheb * cheb * cheb;
        vis = c3 * c3;
    }
    if (dist > min_hit + 0.02) {
        let pen = clamp((dist - (min_hit + 0.02)) / 0.08, 0.0, 1.0);
        let g = 1.0 - pen;
        vis = vis * g * g * g;
    }
    return clamp(vis, 0.0, 1.0);
}

fn dgi_sample_single_volume(vol_idx: u32, world_pos: vec3<f32>, normal: vec3<f32>, view_dir: vec3<f32>) -> vec4<f32> {
    let vol = dgi_hdr.volumes[vol_idx];
    let flags = bitcast<u32>(vol.spacing_and_flags.w);
    if ((flags & 1u) == 0u) { return vec4<f32>(0.0); }
    let is_obb = (flags & 2u) != 0u;
    let spacing = max(vol.spacing_and_flags.xyz, vec3<f32>(0.1));
    let min_s = min(spacing.x, min(spacing.y, spacing.z));
    let anti_leak = (dgi_hdr.flags_frame.x & 32u) != 0u;
    let eff_bs = select(min_s, min(min_s, 0.75), anti_leak);
    let biased = world_pos + normal * (dgi_hdr.params0.x * eff_bs) + view_dir * (dgi_hdr.params0.y * eff_bs);

    var grid_coord = vec3<f32>(0.0);
    var border_w = 0.0;
    if (is_obb) {
        let he = vec3<f32>(vol.obb_axis_x.w, vol.obb_axis_y.w, vol.obb_axis_z.w);
        let rel = biased - vol.origin_or_center.xyz;
        let local = vec3<f32>(dot(rel, vol.obb_axis_x.xyz), dot(rel, vol.obb_axis_y.xyz), dot(rel, vol.obb_axis_z.xyz));
        let margin = he - abs(local);
        let min_m = min(margin.x, min(margin.y, margin.z));
        if (min_m <= 0.0) { return vec4<f32>(0.0); }
        let obb_feather = min(max(vol.origin_or_center.w, 0.08), 0.25);
        let bw = clamp(min_m / obb_feather, 0.0, 1.0);
        border_w = bw * bw * (3.0 - 2.0 * bw);
        grid_coord = (local + he) / spacing;
    } else {
        let max_ext = vec3<f32>(7.0 * spacing.x, 3.0 * spacing.y, 7.0 * spacing.z);
        let local = biased - vol.origin_or_center.xyz;
        if (any(local < vec3<f32>(0.0)) || any(local > max_ext)) { return vec4<f32>(0.0); }
        let m3 = min(local, max_ext - local);
        let min_m = min(m3.x, min(m3.y, m3.z));
        let bw = clamp(min_m / max(vol.origin_or_center.w, 0.1), 0.0, 1.0);
        border_w = bw * bw * (3.0 - 2.0 * bw);
        grid_coord = local / spacing;
    }

    let bx = clamp(i32(floor(grid_coord.x)), 0, DGI_GRID_X - 2);
    let by = clamp(i32(floor(grid_coord.y)), 0, DGI_GRID_Y - 2);
    let bz = clamp(i32(floor(grid_coord.z)), 0, DGI_GRID_Z - 2);
    let f = clamp(grid_coord - vec3<f32>(f32(bx), f32(by), f32(bz)), vec3<f32>(0.0), vec3<f32>(1.0));
    let base_idx = u32(vol.anchor_and_base.w);

    var acc = vec3<f32>(0.0);
    var w_sum = 0.0;
    for (var c = 0; c < 8; c++) {
        let dx = c & 1;
        let dy = (c >> 1) & 1;
        let dz = (c >> 2) & 1;
        let sinfo = dgi_logical_to_slot(vol, bx + dx, by + dy, bz + dz);
        let p = dgi_probes[base_idx + sinfo.slot];
        let conf = p.reloc_conf.w;
        let cls = p.state_meta.x;
        if (conf <= 0.001 || p.state_meta.w != sinfo.tag || cls == DGI_CLASS_INSIDE_GEOM || cls == DGI_CLASS_INACTIVE) {
            continue;
        }
        let trilin = select(1.0 - f.x, f.x, dx == 1)
            * select(1.0 - f.y, f.y, dy == 1)
            * select(1.0 - f.z, f.z, dz == 1);
        if (trilin <= 1e-6) { continue; }
        let probe_pos = sinfo.base_pos + p.reloc_conf.xyz;
        var geom_w = 1.0;
        var vis = 1.0;
        if (anti_leak) {
            let true_to_p = probe_pos - world_pos;
            let true_dist = max(length(true_to_p), 1e-4);
            let ndp = dot(true_to_p / true_dist, normal);
            if (ndp <= 0.0) { continue; }
            geom_w = ndp * ndp;
            let b_vec = biased - probe_pos;
            let b_dist = max(length(b_vec), 1e-4);
            vis = dgi_eval_probe_vis(p, b_vec / b_dist, b_dist);
        }
        let w = trilin * geom_w * vis * conf;
        if (w > 1e-7) {
            acc += dgi_eval_probe_irrad(p, normal) * w;
            w_sum += w;
        }
    }
    if (w_sum > 1e-6) {
        let norm_w = select(w_sum, max(w_sum, 0.08), anti_leak);
        return vec4<f32>(acc / norm_w, select(max(border_w, 0.05), max(border_w, 0.999), is_obb && border_w > 0.25));
    }
    return vec4<f32>(0.0);
}

// Deterministic smooth multi-volume OBB + Near/Mid/Far toroidal clipmap blend (`WS08` + `WS09`)
fn dgi_sample_hierarchy_blend(world_pos: vec3<f32>, normal: vec3<f32>, view_dir: vec3<f32>) -> vec4<f32> {
    let vc = min(dgi_hdr.counts.x, 8u);
    var acc = vec3<f32>(0.0);
    var cov_acc = 0.0;
    for (var pass_obb = 0u; pass_obb < 2u; pass_obb++) {
        let want_obb = pass_obb == 0u;
        for (var i = 0u; i < vc; i++) {
            if (cov_acc >= 0.995) { break; }
            let vol = dgi_hdr.volumes[i];
            let is_obb = (bitcast<u32>(vol.spacing_and_flags.w) & 2u) != 0u;
            if (is_obb != want_obb) { continue; }
            let res = dgi_sample_single_volume(i, world_pos, normal, view_dir);
            if (res.w > 1e-4) {
                let w = min(1.0 - cov_acc, res.w);
                acc += res.xyz * w;
                cov_acc += w;
            }
        }
    }
    if (cov_acc > 1e-4) {
        return vec4<f32>(acc / cov_acc, clamp(cov_acc, 0.0, 1.0));
    }
    return vec4<f32>(0.0);
}

struct RcKeyInfo {
    base_slot: u32,
    tag: u32,
    cell_center: vec3<f32>,
    cell_size: f32,
    oct_lod: u32,
};
fn dgi_rc_make_key(pos: vec3<f32>, n: vec3<f32>) -> RcKeyInfo {
    let dist_cam = distance(pos, dgi_hdr.rc_and_cam.yzw);
    let lod = u32(clamp(floor(log2(max(dist_cam * 0.11, 1.0))), 0.0, 4.0));
    let cell_size = clamp(dgi_hdr.rc_and_cam.x, 0.20, 0.36) * f32(1u << lod);
    let p_off = pos + n * (0.28 * cell_size);
    let c = vec3<i32>(floor(p_off / cell_size));
    let oct = select(0u, 1u, n.x >= 0.0)
        | select(0u, 2u, n.y >= 0.0)
        | select(0u, 4u, n.z >= 0.0);
    let h1 = (bitcast<u32>(c.x) * 73856093u)
        ^ (bitcast<u32>(c.y) * 19349663u)
        ^ (bitcast<u32>(c.z) * 83492791u)
        ^ (oct * 2654435761u)
        ^ (lod * 374761393u);
    let tag = max(dgi_pcg(h1 ^ 0x9E3779B9u), 1u);
    let base_slot = dgi_pcg(h1) & DGI_RC_MASK;
    let center = (vec3<f32>(c) + vec3<f32>(0.5)) * cell_size;
    return RcKeyInfo(base_slot, tag, center, cell_size, oct | (lod << 8u));
}

fn dgi_rc_query(pos: vec3<f32>, n: vec3<f32>, record_stats: bool) -> vec4<f32> {
    if ((dgi_hdr.flags_frame.x & 4u) == 0u) { return vec4<f32>(0.0); }
    let k = dgi_rc_make_key(pos, n);
    for (var step = 0u; step < 4u; step++) {
        let slot = (k.base_slot + step) & DGI_RC_MASK;
        if (atomicLoad(&dgi_rc[slot].tag_key) == k.tag) {
            let sp = vec3<f32>(
                bitcast<f32>(atomicLoad(&dgi_rc[slot].wx_bits)),
                bitcast<f32>(atomicLoad(&dgi_rc[slot].wy_bits)),
                bitcast<f32>(atomicLoad(&dgi_rc[slot].wz_bits)),
            );
            if (abs(dot(pos - sp, n)) <= 0.14 * k.cell_size && distance(pos, sp) <= 0.65 * k.cell_size) {
                if (record_stats) { atomicAdd(&dgi_sched.rc_telemetry[0], 1u); }
                let rg = unpack2x16float(atomicLoad(&dgi_rc[slot].rad_rg));
                let bc = unpack2x16float(atomicLoad(&dgi_rc[slot].rad_b_conf));
                return vec4<f32>(max(vec3<f32>(rg.x, rg.y, bc.x), vec3<f32>(0.0)), clamp(bc.y, 0.0, 1.0));
            }
        }
    }
    if (record_stats) { atomicAdd(&dgi_sched.rc_telemetry[1], 1u); }
    return vec4<f32>(0.0);
}

fn dgi_rc_inject(pos: vec3<f32>, n: vec3<f32>, radiance: vec3<f32>) {
    if ((dgi_hdr.flags_frame.x & 4u) == 0u) { return; }
    let safe_r = clamp(radiance, vec3<f32>(0.0), vec3<f32>(32.0));
    let k = dgi_rc_make_key(pos, n);
    let frame16 = (dgi_hdr.flags_frame.y & 0xFFFFu) << 16u;
    for (var step = 0u; step < 4u; step++) {
        let slot = (k.base_slot + step) & DGI_RC_MASK;
        let existing = atomicLoad(&dgi_rc[slot].tag_key);
        if (existing == k.tag) {
            let old_meta = atomicLoad(&dgi_rc[slot].cell_meta);
            let old_cnt = min((old_meta & 0xFFu) + 1u, 24u);
            let alpha = max(1.0 / f32(max(old_cnt, 1u)), 0.10);
            let rg_old = unpack2x16float(atomicLoad(&dgi_rc[slot].rad_rg));
            let bc_old = unpack2x16float(atomicLoad(&dgi_rc[slot].rad_b_conf));
            let blended = mix(vec3<f32>(rg_old.x, rg_old.y, bc_old.x), safe_r, alpha);
            let conf = clamp(f32(old_cnt) / 6.0, 0.20, 1.0);
            let sp_old = vec3<f32>(
                bitcast<f32>(atomicLoad(&dgi_rc[slot].wx_bits)),
                bitcast<f32>(atomicLoad(&dgi_rc[slot].wy_bits)),
                bitcast<f32>(atomicLoad(&dgi_rc[slot].wz_bits)),
            );
            let sp_new = mix(sp_old, pos, alpha);
            atomicStore(&dgi_rc[slot].wx_bits, bitcast<u32>(sp_new.x));
            atomicStore(&dgi_rc[slot].wy_bits, bitcast<u32>(sp_new.y));
            atomicStore(&dgi_rc[slot].wz_bits, bitcast<u32>(sp_new.z));
            atomicStore(&dgi_rc[slot].rad_rg, pack2x16float(blended.xy));
            atomicStore(&dgi_rc[slot].rad_b_conf, pack2x16float(vec2<f32>(blended.z, conf)));
            atomicStore(&dgi_rc[slot].cell_meta, old_cnt | frame16);
            return;
        }
        if (existing == 0u) {
            let ex = atomicCompareExchangeWeak(&dgi_rc[slot].tag_key, 0u, k.tag);
            if (ex.exchanged || ex.old_value == k.tag) {
                atomicStore(&dgi_rc[slot].wx_bits, bitcast<u32>(pos.x));
                atomicStore(&dgi_rc[slot].wy_bits, bitcast<u32>(pos.y));
                atomicStore(&dgi_rc[slot].wz_bits, bitcast<u32>(pos.z));
                atomicStore(&dgi_rc[slot].normal_oct_lod, k.oct_lod);
                atomicStore(&dgi_rc[slot].rad_rg, pack2x16float(safe_r.xy));
                atomicStore(&dgi_rc[slot].rad_b_conf, pack2x16float(vec2<f32>(safe_r.z, 0.25)));
                atomicStore(&dgi_rc[slot].cell_meta, 1u | frame16);
                atomicAdd(&dgi_sched.rc_telemetry[2], 1u);
                return;
            }
        }
    }
}

struct NearestProbeInfo {
    found: bool,
    p_idx: u32,
    vol_idx: u32,
    is_obb: bool,
    base_pos: vec3<f32>,
    probe_pos: vec3<f32>,
    min_s: f32,
    border_w: f32,
};

fn dgi_find_nearest_probe(world_pos: vec3<f32>) -> NearestProbeInfo {
    let vc = min(dgi_hdr.counts.x, 8u);
    for (var pass_obb = 0u; pass_obb < 2u; pass_obb++) {
        let want_obb = pass_obb == 0u;
        for (var i = 0u; i < vc; i++) {
            let vol = dgi_hdr.volumes[i];
            let flags = bitcast<u32>(vol.spacing_and_flags.w);
            if ((flags & 1u) == 0u) { continue; }
            let is_obb = (flags & 2u) != 0u;
            if (is_obb != want_obb) { continue; }
            let spacing = max(vol.spacing_and_flags.xyz, vec3<f32>(0.1));
            let min_s = min(spacing.x, min(spacing.y, spacing.z));
            var gc = vec3<f32>(-1.0);
            var bw = 0.0;
            if (is_obb) {
                let he = vec3<f32>(vol.obb_axis_x.w, vol.obb_axis_y.w, vol.obb_axis_z.w);
                let rel = world_pos - vol.origin_or_center.xyz;
                let local = vec3<f32>(dot(rel, vol.obb_axis_x.xyz), dot(rel, vol.obb_axis_y.xyz), dot(rel, vol.obb_axis_z.xyz));
                let margin = he - abs(local);
                let min_m = min(margin.x, min(margin.y, margin.z));
                if (min_m > 0.0) {
                    gc = (local + he) / spacing;
                    bw = clamp(min_m / max(vol.origin_or_center.w, 0.1), 0.0, 1.0);
                }
            } else {
                let max_ext = vec3<f32>(7.0 * spacing.x, 3.0 * spacing.y, 7.0 * spacing.z);
                let local = world_pos - vol.origin_or_center.xyz;
                if (all(local >= vec3<f32>(0.0)) && all(local <= max_ext)) {
                    gc = local / spacing;
                    let m3 = min(local, max_ext - local);
                    let min_m = min(m3.x, min(m3.y, m3.z));
                    bw = clamp(min_m / max(vol.origin_or_center.w, 0.1), 0.0, 1.0);
                }
            }
            if (gc.x >= 0.0) {
                let lx = clamp(i32(round(gc.x)), 0, DGI_GRID_X - 1);
                let ly = clamp(i32(round(gc.y)), 0, DGI_GRID_Y - 1);
                let lz = clamp(i32(round(gc.z)), 0, DGI_GRID_Z - 1);
                let sinfo = dgi_logical_to_slot(vol, lx, ly, lz);
                let p_idx = u32(vol.anchor_and_base.w) + sinfo.slot;
                let p = dgi_probes[p_idx];
                return NearestProbeInfo(true, p_idx, i, is_obb, sinfo.base_pos, sinfo.base_pos + p.reloc_conf.xyz, min_s, bw);
            }
        }
    }
    return NearestProbeInfo(false, 0u, 0u, false, vec3<f32>(0.0), vec3<f32>(0.0), 1.0, 0.0);
}

@compute @workgroup_size(8, 8, 1)
fn cs_dragon_gi_apply(@builtin(global_invocation_id) gid: vec3<u32>) {
    let w = params.dims_flags.x;
    let h = params.dims_flags.y;
    if (gid.x >= w || gid.y >= h) { return; }
    let idx = gid.y * w + gid.x;
    let dbg_mode = dgi_hdr.flags_frame.w;
    let hp = hit_positions[idx];
    let curr_g = gbuf_curr[idx];
    let cd = svgf_surface_range(curr_g);

    if (!svgf_valid_range(cd) || hp.w <= 0.5) {
        if (dbg_mode >= 26u && dbg_mode <= 33u) {
            hdr_fp16[idx] = pack_hdr16_w(vec3<f32>(0.014, 0.018, 0.026), 0.0);
            albedo_fp16[idx] = pack_hdr16_w(vec3<f32>(1.0), 0.0);
        } else if (dbg_mode == 41u) {
            hdr_fp16[idx] = pack_hdr16_w(vec3<f32>(0.0), 0.0);
            albedo_fp16[idx] = pack_hdr16_w(vec3<f32>(1.0), 0.0);
        }
        return;
    }

    let hit_pos = hp.xyz;
    let roughness = clamp(hp.w - 1.0, 0.0, 1.0);
    let n = svgf_surface_normal(curr_g);
    let v = normalize(params.cam_pos.xyz - hit_pos);

    // Live DragonGI & Radiance Cache debug modes (`26..=33`, `WS47`)
    if (dbg_mode >= 26u && dbg_mode <= 33u) {
        var dbg = vec3<f32>(0.0);
        let np = dgi_find_nearest_probe(hit_pos);
        if (dbg_mode == 26u) {
            let gi = dgi_sample_hierarchy_blend(hit_pos, n, v);
            dbg = gi.xyz * (1.0 / PI);
            if (np.found && distance(hit_pos, np.probe_pos) < 0.22) {
                dbg = dgi_eval_probe_irrad(dgi_probes[np.p_idx], normalize(hit_pos - np.probe_pos + n * 0.1)) * (1.5 / PI) + vec3<f32>(0.08);
            }
        } else if (dbg_mode == 27u) {
            if (np.found) {
                let p = dgi_probes[np.p_idx];
                let m = dgi_eval_probe_moments(p, n);
                let std_d = sqrt(max(m.y - m.x * m.x, 0.0));
                dbg = vec3<f32>(clamp(m.x / 14.0, 0.0, 1.0), clamp(m.z / 7.0, 0.0, 1.0), clamp(std_d / 5.0, 0.0, 1.0));
            }
        } else if (dbg_mode == 28u) {
            if (np.found) {
                let cls = dgi_probes[np.p_idx].state_meta.x;
                if (cls == DGI_CLASS_ACTIVE) { dbg = vec3<f32>(0.10, 0.85, 0.32); }
                else if (cls == DGI_CLASS_RELOCATED) { dbg = vec3<f32>(0.12, 0.72, 0.96); }
                else if (cls == DGI_CLASS_INSIDE_GEOM) { dbg = vec3<f32>(0.95, 0.12, 0.16); }
                else if (cls == DGI_CLASS_INACTIVE) { dbg = vec3<f32>(0.24, 0.26, 0.30); }
                else if (cls == DGI_CLASS_INVALIDATED) { dbg = vec3<f32>(0.98, 0.62, 0.08); }
                else { dbg = vec3<f32>(0.68, 0.28, 0.94); }
                let marker = smoothstep(0.26, 0.10, distance(hit_pos, np.probe_pos));
                dbg = dbg * (0.45 + 0.55 * max(n.y * 0.5 + 0.5, 0.2)) + vec3<f32>(marker * 0.45);
            }
        } else if (dbg_mode == 29u) {
            if (np.found) {
                let rel = dgi_probes[np.p_idx].reloc_conf.xyz;
                let mag = clamp(length(rel) / max(np.min_s * 0.45, 0.05), 0.0, 1.0);
                let dir_c = select(vec3<f32>(0.12), normalize(rel) * 0.5 + vec3<f32>(0.5), length(rel) > 0.01);
                let orig_m = smoothstep(0.22, 0.08, distance(hit_pos, np.base_pos));
                let corr_m = smoothstep(0.22, 0.08, distance(hit_pos, np.probe_pos));
                dbg = mix(vec3<f32>(0.06, 0.08, 0.12), dir_c, mag)
                    + vec3<f32>(orig_m * 0.65, corr_m * 0.75, 0.0);
            }
        } else if (dbg_mode == 30u) {
            if (np.found) {
                let p = dgi_probes[np.p_idx];
                let conf = clamp(p.reloc_conf.w, 0.0, 1.0);
                let age = f32((p.state_meta.z >> 16u) & 0xFFFFu);
                let fresh = 1.0 - clamp(age / 48.0, 0.0, 1.0);
                dbg = vec3<f32>(1.0 - conf, conf * fresh, fresh * 0.65);
            }
        } else if (dbg_mode == 31u) {
            if (np.found) {
                var base_c = vec3<f32>(0.20, 0.45, 0.95);
                if (np.is_obb) { base_c = vec3<f32>(0.92, 0.25, 0.86); }
                else if (np.min_s < 2.2) { base_c = vec3<f32>(0.15, 0.90, 0.38); }
                else if (np.min_s < 7.0) { base_c = vec3<f32>(0.95, 0.72, 0.14); }
                let grid = abs(fract(hit_pos / max(np.min_s, 0.2)) - vec3<f32>(0.5));
                let edge = smoothstep(0.46, 0.495, max(grid.x, max(grid.y, grid.z)));
                dbg = base_c * (0.35 + 0.65 * np.border_w) + vec3<f32>(edge * 0.30);
            }
        } else if (dbg_mode == 32u) {
            let dc = min(dgi_hdr.counts.w, 16u);
            var heat = 0.0;
            for (var d = 0u; d < dc; d++) {
                let dr = dgi_hdr.dirty_regions[d];
                if (all(hit_pos >= dr.bmin_reason.xyz) && all(hit_pos <= dr.bmax_strength.xyz)) {
                    heat = max(heat, clamp(dr.bmax_strength.w, 0.25, 1.0));
                }
            }
            var react = 0.0;
            if (np.found) {
                react = clamp(f32((dgi_probes[np.p_idx].state_meta.z >> 8u) & 0xFFu) / 6.0, 0.0, 1.0);
            }
            dbg = vec3<f32>(max(heat, react * 0.85), heat * 0.32 + react * 0.45, 0.10 + (1.0 - max(heat, react)) * 0.16);
        } else if (dbg_mode == 33u) {
            let rc = dgi_rc_query(hit_pos, n, false);
            let k = dgi_rc_make_key(hit_pos, n);
            let g = abs(fract(hit_pos / max(k.cell_size, 0.1)) - vec3<f32>(0.5));
            let line = smoothstep(0.47, 0.498, max(g.x, max(g.y, g.z))) * 0.12;
            if (rc.w > 0.01) {
                dbg = rc.xyz * rc.w + vec3<f32>(0.0, line, line * 0.5);
            } else {
                dbg = vec3<f32>(0.05 + line, 0.03, 0.11 + line);
            }
        }
        hdr_fp16[idx] = pack_hdr16_w(dbg, 0.0);
        albedo_fp16[idx] = pack_hdr16_w(vec3<f32>(1.0), 0.0);
        return;
    }

    let hw = unpack_hdr16_w(hdr_fp16[idx]);
    let aw = unpack_hdr16_w(albedo_fp16[idx]);
    var rad = hw.xyz;
    let dgi_tag = hw.w;
    let surf_alb = max(aw.xyz, vec3<f32>(0.04));
    let demod = aw.w > 0.5;

    if ((params.dims_flags.w & 256u) != 0u && dgi_tag > 0.0005) {
        let is_checker_fill = dgi_tag >= 1.0;
        let scale = select(dgi_tag, dgi_tag - 1.0, is_checker_fill);
        let dgi_res = dgi_sample_hierarchy_blend(hit_pos, n, v);
        var gi_demod = (dgi_res.xyz * (1.0 / PI)) * dgi_res.w;
        if (is_checker_fill && dgi_res.w < 0.99 && (params.dims_flags.w & 32u) != 0u) {
            gi_demod += params.sky_col_gi.xyz * 0.24 * (1.0 - dgi_res.w);
        }
        let add_demod = gi_demod * scale;
        rad += select(add_demod * surf_alb, add_demod, demod);
    }

    if (dbg_mode == 41u) {
        let dir_luma = max(-aw.w - 1.0, 0.0);
        let ind_luma = dot(rad, vec3<f32>(0.2126, 0.7152, 0.0722));
        let dark_zone = select(0.0, 1.0, dir_luma < 0.002);
        let leak_dbg = vec3<f32>(ind_luma * 12.0 * dark_zone, ind_luma * 2.0, dir_luma * 0.25);
        hdr_fp16[idx] = pack_hdr16_w(leak_dbg, 0.0);
        albedo_fp16[idx] = pack_hdr16_w(vec3<f32>(1.0), 0.0);
        return;
    }

    let rc = dgi_rc_query(hit_pos, n, ((gid.x + gid.y) & 7u) == 0u);
    if (dbg_mode == 0u && (params.dims_flags.w & 256u) != 0u) {
        // WS14/WS35: Occlusion-safe rough reflection fill + Shared Radiance Cache primary injection
        if (roughness > 0.55) {
            let rdir = reflect(-v, n);
            let refl_gi = dgi_sample_hierarchy_blend(hit_pos, rdir, v);
            if (refl_gi.w > 0.05) {
                let add_spec = (refl_gi.xyz * (1.0 / PI)) * (refl_gi.w * 0.028 * (1.0 - roughness * 0.5));
                rad += select(add_spec, add_spec / surf_alb, demod);
            }
        }
        if (rc.w > 0.15 && dgi_tag > 0.0005 && dgi_tag < 1.0) {
            let rc_stabilize = rc.xyz * (rc.w * 0.04 * dgi_tag);
            rad += select(rc_stabilize * surf_alb, rc_stabilize, demod);
        }
        let frame = params.dims_flags.z;
        if ((gid.x & 3u) == (frame & 3u) && (gid.y & 3u) == ((frame >> 2u) & 3u)) {
            let full_rad = select(rad, rad * surf_alb, demod);
            dgi_rc_inject(hit_pos, n, full_rad);
        }
    }

    hdr_fp16[idx] = pack_hdr16_w(rad, 0.0);
}
"#
);

const PROD_TEMPORAL_SVGF_WGSL: &str = concat!(
    include_str!("svgf_reprojection.wgsl"),
    r#"
struct ProdParams {
    cam_pos: vec4<f32>,
    cam_right: vec4<f32>,
    cam_up: vec4<f32>,
    cam_fwd: vec4<f32>,
    prev_view_proj: mat4x4<f32>,
    sun_dir_int: vec4<f32>,
    sun_col_rad: vec4<f32>,
    sky_col_gi: vec4<f32>,
    ground_col_ao: vec4<f32>,
    area_pos_rad: vec4<f32>,
    area_col_int: vec4<f32>,
    area_size_on: vec4<f32>,
    point_pos_rad: vec4<f32>,
    point_col_int: vec4<f32>,
    point_phys_cfg: vec4<f32>,
    spot_pos_rad: vec4<f32>,
    spot_col_int: vec4<f32>,
    spot_dir_fog: vec4<f32>,
    spot_cone_phys: vec4<f32>,
    grading_wb_con: vec4<f32>,
    grading_lift_vib: vec4<f32>,
    grading_gam_vig: vec4<f32>,
    grading_gain_tm: vec4<f32>,
    dims_flags: vec4<u32>,
    geometry_bases: vec4<u32>,
    budget_cfg: vec4<u32>,
    prev_cam_pos: vec4<f32>,
    hdri_cfg: vec4<f32>,
};

@group(0) @binding(0) var<storage, read> params: ProdParams;
@group(0) @binding(1) var<storage, read> hdr_curr: array<vec2<u32>>;
@group(0) @binding(2) var<storage, read> gbuf_curr: array<vec4<u32>>;
@group(0) @binding(3) var<storage, read> hit_positions: array<vec4<f32>>;
@group(0) @binding(4) var<storage, read> history_in: array<vec2<u32>>;
@group(0) @binding(5) var<storage, read> gbuf_prev: array<vec4<u32>>;
@group(0) @binding(6) var<storage, read_write> history_out: array<vec2<u32>>;
@group(0) @binding(7) var<storage, read_write> denoised_out: array<vec2<u32>>;

fn unpack_hdr16_w(p: vec2<u32>) -> vec4<f32> {
    let rg = unpack2x16float(p.x);
    let ba = unpack2x16float(p.y);
    return vec4<f32>(rg.x, rg.y, ba.x, ba.y);
}

fn pack_hdr16_w(c: vec3<f32>, w: f32) -> vec2<u32> {
    let clamped = clamp(c, vec3<f32>(0.0), vec3<f32>(65000.0));
    return vec2<u32>(pack2x16float(clamped.rg), pack2x16float(vec2<f32>(clamped.b, clamp(w, 0.0, 64.0))));
}

fn fast_pow32(x: f32) -> f32 {
    let c = max(x, 0.0);
    let x2 = c * c;
    let x4 = x2 * x2;
    let x8 = x4 * x4;
    let x16 = x8 * x8;
    return x16 * x16;
}

@compute @workgroup_size(8, 8, 1)
fn cs_temporal_svgf(@builtin(global_invocation_id) gid: vec3<u32>) {
    let w = params.dims_flags.x;
    let h = params.dims_flags.y;
    if (gid.x >= w || gid.y >= h) { return; }
    let idx = gid.y * w + gid.x;
    let curr_c = unpack_hdr16_w(hdr_curr[idx]).xyz;
    let curr_g = gbuf_curr[idx];
    let cd = svgf_surface_range(curr_g);
    let frame_idx = params.dims_flags.z;
    let enable_temporal = (params.dims_flags.w & 16u) != 0u;

    if (!enable_temporal || !svgf_valid_range(cd)) {
        let pk = pack_hdr16_w(curr_c, 1.0);
        history_out[idx] = pk;
        denoised_out[idx] = pk;
        return;
    }

    let cn = svgf_surface_normal(curr_g);
    var has_history = false;
    var prev_c = curr_c;
    var hist_len = 1.0;
    var moving = false;
    if (frame_idx > 0u) {
        let hit_pos = hit_positions[idx].xyz;
        let prev_clip = params.prev_view_proj * vec4<f32>(hit_pos, 1.0);
        if (svgf_valid_range(prev_clip.w) && prev_clip.w > 0.001) {
            let prev_pixel = svgf_ndc_to_pixel(prev_clip.xy / prev_clip.w, vec2<u32>(w, h));
            let prev_u = prev_pixel.x;
            let prev_v = prev_pixel.y;
            if (prev_u >= 0.0 && prev_u < f32(w) && prev_v >= 0.0 && prev_v < f32(h)) {
                moving = svgf_is_moving(svgf_motion_px(prev_pixel, gid.xy));
                if (!moving) {
                    let pidx = u32(prev_v) * w + u32(prev_u);
                    if (svgf_history_matches(curr_g, gbuf_prev[pidx], cn, hit_pos, params.prev_cam_pos.xyz)) {
                        let prev_hw = unpack_hdr16_w(history_in[pidx]);
                        prev_c = prev_hw.xyz;
                        hist_len = clamp(prev_hw.w + 1.0, 2.0, 48.0);
                        has_history = true;
                    }
                } else {
                    // Reproject at texel centres. Reject invalid taps before normalising
                    // to prevent history from crossing disocclusions and entity boundaries.
                    let at = prev_pixel - vec2<f32>(0.5);
                    let corner = vec2<i32>(floor(at));
                    let frac = fract(at);
                    var weighted = vec4<f32>(0.0);
                    var support = 0.0;
                    for (var k = 0u; k < 4u; k++) {
                        let offset = vec2<i32>(i32(k & 1u), i32(k >> 1u));
                        let q = corner + offset;
                        let bilinear = select(1.0 - frac, frac, offset != vec2<i32>(0));
                        let weight = bilinear.x * bilinear.y;
                        if (weight < 0.001 || any(q < vec2<i32>(0)) || any(q >= vec2<i32>(i32(w), i32(h)))) {
                            continue;
                        }
                        let pidx = u32(q.y) * w + u32(q.x);
                        if (svgf_history_matches(curr_g, gbuf_prev[pidx], cn, hit_pos, params.prev_cam_pos.xyz)) {
                            weighted += unpack_hdr16_w(history_in[pidx]) * weight;
                            support += weight;
                        }
                    }
                    if (support >= 0.25) {
                        prev_c = weighted.xyz / support;
                        hist_len = clamp(weighted.w + 1.0, 2.0, 48.0);
                        has_history = true;
                    }
                }
            }
        }
    }

    let cl = dot(curr_c, vec3<f32>(0.2126, 0.7152, 0.0722));
    // Mandato 44 WS08/WS09: Checkerboard-aware SVGF reconstruction!
    // On untraced checkerboard parity pixels, weight the 4 cardinal traced neighbors strongly so frame-1 output is artifact-free.
    let checker_mode = params.hdri_cfg.w > 0.5;
    let center_traced = !checker_mode || (((gid.x + gid.y + params.dims_flags.z) & 1u) == 0u);
    let center_w = select(0.45, 1.0, center_traced);
    var spatial_sum = curr_c * center_w;
    var spatial_w = center_w;
    var m1 = curr_c * center_w;
    var m2 = curr_c * curr_c * center_w;
    var moments_w = center_w;
    let inv_depth_tol = 1.0 / max(cd * 0.06, 0.04);
    let inv_luma_tol = 1.0 / max(cl * select(1.25, 0.85, center_traced) + 0.28, 0.28);
    for (var dy: i32 = -1; dy <= 1; dy = dy + 1) {
        for (var dx: i32 = -1; dx <= 1; dx = dx + 1) {
            if (dx == 0 && dy == 0) { continue; }
            let nx = clamp(i32(gid.x) + dx, 0, i32(w) - 1);
            let ny = clamp(i32(gid.y) + dy, 0, i32(h) - 1);
            let nidx = u32(ny) * w + u32(nx);
            let ng = gbuf_curr[nidx];
            if (!svgf_same_entity(curr_g, ng)) { continue; }
            let neighbor_depth = svgf_surface_range(ng);
            if (!svgf_valid_range(neighbor_depth)) { continue; }
            let nc = unpack_hdr16_w(hdr_curr[nidx]).xyz;
            let nw = fast_pow32(max(dot(cn, svgf_surface_normal(ng)), 0.0));
            let dw = exp(-abs(cd - neighbor_depth) * inv_depth_tol);
            let nl = dot(nc, vec3<f32>(0.2126, 0.7152, 0.0722));
            let lw = exp(-abs(cl - nl) * inv_luma_tol);
            let is_cardinal = (dx == 0 || dy == 0);
            let kw = select(0.25, select(0.5, 0.90, !center_traced), is_cardinal);
            let geometry_w = nw * dw * kw;
            let wt = geometry_w * lw;
            spatial_sum = spatial_sum + nc * wt;
            spatial_w = spatial_w + wt;
            m1 = m1 + nc * geometry_w;
            m2 = m2 + nc * nc * geometry_w;
            moments_w = moments_w + geometry_w;
        }
    }

    let pre_mean = m1 / moments_w;
    let pre_sigma = sqrt(max(m2 / moments_w - pre_mean * pre_mean, vec3<f32>(0.0)));
    let rel_var = length(pre_sigma) / max(length(pre_mean), 0.08);
    if (hist_len < 6.0 || rel_var > 0.14) {
        let cross = array<vec2<i32>, 4>(vec2<i32>(-2, 0), vec2<i32>(2, 0), vec2<i32>(0, -2), vec2<i32>(0, 2));
        for (var k: u32 = 0u; k < 4u; k = k + 1u) {
            let nx = clamp(i32(gid.x) + cross[k].x, 0, i32(w) - 1);
            let ny = clamp(i32(gid.y) + cross[k].y, 0, i32(h) - 1);
            let nidx = u32(ny) * w + u32(nx);
            let ng = gbuf_curr[nidx];
            if (!svgf_same_entity(curr_g, ng)) { continue; }
            let neighbor_depth = svgf_surface_range(ng);
            if (!svgf_valid_range(neighbor_depth)) { continue; }
            let nc = unpack_hdr16_w(hdr_curr[nidx]).xyz;
            let nw = fast_pow32(max(dot(cn, svgf_surface_normal(ng)), 0.0));
            let dw = exp(-abs(cd - neighbor_depth) * inv_depth_tol);
            let nl = dot(nc, vec3<f32>(0.2126, 0.7152, 0.0722));
            let lw = exp(-abs(cl - nl) * inv_luma_tol);
            let wt = nw * dw * lw * 0.42;
            spatial_sum = spatial_sum + nc * wt;
            spatial_w = spatial_w + wt;
        }
    }

    let mean = pre_mean;
    let sigma = pre_sigma;
    let filtered = clamp(spatial_sum / max(spatial_w, 0.0001), max(mean - sigma * 2.2, vec3<f32>(0.0)), mean + sigma * 2.2);

    var accum = filtered;
    if (has_history) {
        let clamp_k = select(2.4, 1.45, moving);
        // Clip the history vector along its colour direction instead of
        // clipping RGB components independently around bright glass highlights.
        let delta = prev_c - mean;
        let excursion = abs(delta) / max(sigma * clamp_k, vec3<f32>(0.0001));
        let scale = max(1.0, max(excursion.x, max(excursion.y, excursion.z)));
        let clamped_prev = select(clamp(prev_c, max(mean - sigma * clamp_k, vec3<f32>(0.0)),
            mean + sigma * clamp_k), mean + delta / scale, moving);
        let static_alpha = max(1.0 / hist_len, 0.045);
        let alpha = select(static_alpha, max(static_alpha, 0.24), moving);
        accum = mix(clamped_prev, filtered, alpha);
    }

    let pk = pack_hdr16_w(accum, hist_len);
    history_out[idx] = pk;
    denoised_out[idx] = pk;
}
"#
);

const PROD_HDR_RESOLVE_WGSL: &str = concat!(
    r#"
struct ProdParams {
    cam_pos: vec4<f32>,
    cam_right: vec4<f32>,
    cam_up: vec4<f32>,
    cam_fwd: vec4<f32>,
    prev_view_proj: mat4x4<f32>,
    sun_dir_int: vec4<f32>,
    sun_col_rad: vec4<f32>,
    sky_col_gi: vec4<f32>,
    ground_col_ao: vec4<f32>,
    area_pos_rad: vec4<f32>,
    area_col_int: vec4<f32>,
    area_size_on: vec4<f32>,
    point_pos_rad: vec4<f32>,
    point_col_int: vec4<f32>,
    point_phys_cfg: vec4<f32>,
    spot_pos_rad: vec4<f32>,
    spot_col_int: vec4<f32>,
    spot_dir_fog: vec4<f32>,
    spot_cone_phys: vec4<f32>,
    grading_wb_con: vec4<f32>,
    grading_lift_vib: vec4<f32>,
    grading_gam_vig: vec4<f32>,
    grading_gain_tm: vec4<f32>,
    dims_flags: vec4<u32>,
    geometry_bases: vec4<u32>,
    budget_cfg: vec4<u32>,
    prev_cam_pos: vec4<f32>,
    hdri_cfg: vec4<f32>,
};

@group(0) @binding(0) var<storage, read> params: ProdParams;
@group(0) @binding(1) var<storage, read> hdr_in: array<vec2<u32>>;
@group(0) @binding(2) var<storage, read_write> rgba_out: array<u32>;
@group(0) @binding(3) var<storage, read> albedo_in: array<vec2<u32>>;
@group(0) @binding(4) var<storage, read> gbuf_curr: array<vec4<u32>>;
@group(0) @binding(5) var<storage, read> hit_positions: array<vec4<f32>>;

fn unpack_hdr16(p: vec2<u32>) -> vec3<f32> {
    let rg = unpack2x16float(p.x);
    let ba = unpack2x16float(p.y);
    return vec3<f32>(rg.x, rg.y, ba.x);
}

fn unpack_hdr16_w(p: vec2<u32>) -> vec4<f32> {
    let rg = unpack2x16float(p.x);
    let ba = unpack2x16float(p.y);
    return vec4<f32>(rg.x, rg.y, ba.x, ba.y);
}

fn sample_resolve_hdr(idx: u32) -> vec3<f32> {
    let alb_w = unpack_hdr16_w(albedo_in[idx]);
    let radiance = unpack_hdr16(hdr_in[idx]) * select(vec3<f32>(1.0), alb_w.xyz, alb_w.w > 0.5);
    let density = params.spot_dir_fog.w;
    if (density <= 0.0) { return radiance; }

    let hit_dist = svgf_surface_range(gbuf_curr[idx]);
    if (hit_dist <= 0.0) { return radiance; }
    let cam_pos = params.cam_pos.xyz;
    let ray_dir = (hit_positions[idx].xyz - cam_pos) / hit_dist;
    let fog_dist = min(hit_dist, 140.0);
    let end_y = cam_pos.y + ray_dir.y * fog_dist;
    let optical_length = fog_height_optical_length(cam_pos.y, end_y, fog_dist, 0.045);
    let transmittance = clamp(exp(-density * optical_length), 0.35, 1.0);

    let cos_th = clamp(dot(ray_dir, params.sun_dir_int.xyz), -1.0, 1.0);
    let g = 0.62;
    let gb = -0.18;
    let four_pi = 12.56637061436;
    let hg_fwd = (1.0 - g * g) / (four_pi * pow(1.0 + g * g - 2.0 * g * cos_th, 1.5));
    let hg_back = (1.0 - gb * gb) / (four_pi * pow(1.0 + gb * gb - 2.0 * gb * cos_th, 1.5));
    let phase = 0.72 * hg_fwd + 0.28 * hg_back;
    let sun_vol = params.sun_col_rad.xyz * max(params.sun_dir_int.w, 0.0) * phase * 0.85;
    let sky_vol = params.sky_col_gi.xyz * 0.48;
    return radiance * transmittance + (sky_vol + sun_vol) * (1.0 - transmittance);
}

fn iec_linear_to_srgb_ch(c: f32) -> f32 {
    let x = clamp(c, 0.0, 1.0);
    if (x <= 0.0031308) { return x * 12.92; }
    return 1.055 * pow(x, 1.0 / 2.4) - 0.055;
}

@compute @workgroup_size(8, 8, 1)
fn cs_prod_resolve(@builtin(global_invocation_id) gid: vec3<u32>) {
    let w = params.dims_flags.x;
    let h = params.dims_flags.y;
    if (gid.x >= w || gid.y >= h) { return; }
    let idx = gid.y * w + gid.x;
    let exp_v = params.cam_up.w;
    var col = sample_resolve_hdr(idx) * exp_v;

    let bloom_int = params.cam_fwd.w;
    if (bloom_int > 0.005) {
        let offsets = array<vec2<i32>, 4>(vec2<i32>(-3, 0), vec2<i32>(3, 0), vec2<i32>(0, -3), vec2<i32>(0, 3));
        var b_acc = vec3<f32>(0.0);
        for (var i: u32 = 0u; i < 4u; i = i + 1u) {
            let nx = clamp(i32(gid.x) + offsets[i].x, 0, i32(w) - 1);
            let ny = clamp(i32(gid.y) + offsets[i].y, 0, i32(h) - 1);
            let nidx = u32(ny) * w + u32(nx);
            let nc = sample_resolve_hdr(nidx) * exp_v;
            b_acc = b_acc + max(nc - vec3<f32>(1.05), vec3<f32>(0.0));
        }
        col = col + b_acc * (bloom_int * 0.16);
    }

    // WS09: Unified Color Management â€” honor dynamic ToneMapperKind (`params.geometry_bases.w`) + Saturation (`params.prev_cam_pos.w`)!
    let tm_id = params.geometry_bases.w;
    col = max(col * params.grading_wb_con.xyz * params.grading_gain_tm.xyz + params.grading_lift_vib.xyz, vec3<f32>(0.0));
    col = pow(col, vec3<f32>(1.0) / max(params.grading_gam_vig.xyz, vec3<f32>(0.25)));
    col = apply_tonemap(col, tm_id);
    col = vec3<f32>(
        iec_linear_to_srgb_ch(col.r),
        iec_linear_to_srgb_ch(col.g),
        iec_linear_to_srgb_ch(col.b),
    );
    col = clamp((col - vec3<f32>(0.5)) * params.grading_wb_con.w + vec3<f32>(0.5), vec3<f32>(0.0), vec3<f32>(1.0));
    let grey = vec3<f32>(dot(col, vec3<f32>(0.299, 0.587, 0.114)));
    let sat_est = max(col.r, max(col.g, col.b)) - min(col.r, min(col.g, col.b));
    let vib = 1.0 + (params.grading_lift_vib.w - 1.0) * (1.0 - sat_est);
    let sat_mult = max(params.prev_cam_pos.w, 0.0);
    col = clamp(mix(grey, col, max(sat_mult * vib, 0.0)), vec3<f32>(0.0), vec3<f32>(1.0));
    if (params.grading_gam_vig.w > 0.005) {
        let uv = vec2<f32>(f32(gid.x) / f32(w), f32(gid.y) / f32(h)) - vec2<f32>(0.5);
        col = col * clamp(1.0 - dot(uv, uv) * params.grading_gam_vig.w * 1.35, 0.28, 1.0);
    }

    let r8 = u32(clamp(col.r * 255.0 + 0.5, 0.0, 255.0));
    let g8 = u32(clamp(col.g * 255.0 + 0.5, 0.0, 255.0));
    let b8 = u32(clamp(col.b * 255.0 + 0.5, 0.0, 255.0));
    rgba_out[idx] = b8 | (g8 << 8u) | (r8 << 16u) | (255u << 24u);
}
"#,
    include_str!("../atmosphere_fog.wgsl"),
    include_str!("../tonemap.wgsl"),
    include_str!("svgf_reprojection.wgsl")
);

const PROD_TSR_RECONSTRUCT_WGSL: &str = r#"
struct TsrParams {
    dims: vec4<u32>,
    sharp_flags: vec4<f32>,
    prev_view_proj: mat4x4<f32>,
};

@group(0) @binding(0) var<storage, read> cfg: TsrParams;
@group(0) @binding(1) var<storage, read> low_bgra: array<u32>;
@group(0) @binding(2) var<storage, read_write> high_bgra: array<u32>;
@group(0) @binding(3) var<storage, read> high_history_in: array<u32>;
@group(0) @binding(4) var<storage, read> low_hit_pos: array<vec4<f32>>;

fn unpack_bgra(v: u32) -> vec3<f32> {
    let b = f32(v & 255u) / 255.0;
    let g = f32((v >> 8u) & 255u) / 255.0;
    let r = f32((v >> 16u) & 255u) / 255.0;
    return vec3<f32>(r, g, b);
}

fn rgb_to_ycocg(c: vec3<f32>) -> vec3<f32> {
    let co = c.r - c.b;
    let t = c.b + co * 0.5;
    let cg = c.g - t;
    let y = t + cg * 0.5;
    return vec3<f32>(y, co, cg);
}

fn ycocg_to_rgb(ycc: vec3<f32>) -> vec3<f32> {
    let t = ycc.x - ycc.z * 0.5;
    let g = ycc.z + t;
    let b = t - ycc.y * 0.5;
    let r = b + ycc.y;
    return clamp(vec3<f32>(r, g, b), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn sample_low_clamped(ix: i32, iy: i32, iw: i32, ih: i32) -> vec3<f32> {
    let cx = u32(clamp(ix, 0, iw - 1));
    let cy = u32(clamp(iy, 0, ih - 1));
    return unpack_bgra(low_bgra[cy * u32(iw) + cx]);
}

@compute @workgroup_size(8, 8, 1)
fn cs_prod_tsr_reconstruct(@builtin(global_invocation_id) gid: vec3<u32>) {
    let iw = i32(cfg.dims.x);
    let ih = i32(cfg.dims.y);
    let ow = cfg.dims.z;
    let oh = cfg.dims.w;
    if (gid.x >= ow || gid.y >= oh) { return; }

    let uv = (vec2<f32>(f32(gid.x), f32(gid.y)) + vec2<f32>(0.5)) / vec2<f32>(f32(ow), f32(oh));
    let src = uv * vec2<f32>(f32(iw), f32(ih)) - vec2<f32>(0.5) - cfg.sharp_flags.zw;
    let base = vec2<i32>(i32(floor(src.x)), i32(floor(src.y)));
    let f = clamp(fract(src), vec2<f32>(0.0), vec2<f32>(1.0));
    let sf = f * f * (vec2<f32>(3.0) - 2.0 * f);

    let c00 = sample_low_clamped(base.x, base.y, iw, ih);
    let c10 = sample_low_clamped(base.x + 1, base.y, iw, ih);
    let c01 = sample_low_clamped(base.x, base.y + 1, iw, ih);
    let c11 = sample_low_clamped(base.x + 1, base.y + 1, iw, ih);
    let curr_spatial = mix(mix(c00, c10, sf.x), mix(c01, c11, sf.x), sf.y);

    let near = vec2<i32>(clamp(i32(round(src.x)), 0, iw - 1), clamp(i32(round(src.y)), 0, ih - 1));
    var m1 = vec3<f32>(0.0);
    var m2 = vec3<f32>(0.0);
    var box_min = curr_spatial;
    var box_max = curr_spatial;
    for (var dy: i32 = -1; dy <= 1; dy = dy + 1) {
        for (var dx: i32 = -1; dx <= 1; dx = dx + 1) {
            let s = sample_low_clamped(near.x + dx, near.y + dy, iw, ih);
            box_min = min(box_min, s);
            box_max = max(box_max, s);
            let ycc = rgb_to_ycocg(s);
            m1 = m1 + ycc;
            m2 = m2 + ycc * ycc;
        }
    }
    let ycc_mean = m1 / 9.0;
    let ycc_sigma = sqrt(max(m2 / 9.0 - ycc_mean * ycc_mean, vec3<f32>(0.0)));
    let ycc_min = ycc_mean - ycc_sigma * 1.35;
    let ycc_max = ycc_mean + ycc_sigma * 1.35;

    var reconstructed = curr_spatial;
    if (cfg.sharp_flags.y > 0.5) {
        let hp = low_hit_pos[u32(near.y) * u32(iw) + u32(near.x)];
        if (hp.w > 0.001) {
            let prev_clip = cfg.prev_view_proj * vec4<f32>(hp.xyz, 1.0);
            if (prev_clip.w > 0.001) {
                let prev_ndc = prev_clip.xy / prev_clip.w;
                let prev_uv = vec2<f32>(prev_ndc.x * 0.5 + 0.5, prev_ndc.y * 0.5 + 0.5);
                if (prev_uv.x >= 0.0 && prev_uv.x < 1.0 && prev_uv.y >= 0.0 && prev_uv.y < 1.0) {
                    let px = u32(clamp(floor(prev_uv.x * f32(ow)), 0.0, f32(ow - 1u)));
                    let py = u32(clamp(floor(prev_uv.y * f32(oh)), 0.0, f32(oh - 1u)));
                    let hist_rgb = unpack_bgra(high_history_in[py * ow + px]);
                    let hist_ycc = clamp(rgb_to_ycocg(hist_rgb), ycc_min, ycc_max);
                    let clipped_hist = ycocg_to_rgb(hist_ycc);
                    let motion_px = length(vec2<f32>(f32(px) - f32(gid.x), f32(py) - f32(gid.y)));
                    let alpha = select(0.18, 0.38, motion_px > 1.25);
                    reconstructed = mix(clipped_hist, curr_spatial, alpha);
                }
            }
        }
    }

    let n_up = sample_low_clamped(near.x, near.y - 1, iw, ih);
    let n_dn = sample_low_clamped(near.x, near.y + 1, iw, ih);
    let n_lf = sample_low_clamped(near.x - 1, near.y, iw, ih);
    let n_rt = sample_low_clamped(near.x + 1, near.y, iw, ih);
    let lap = reconstructed * 4.0 - (n_up + n_dn + n_lf + n_rt);
    let sharp = clamp(reconstructed + lap * clamp(cfg.sharp_flags.x, 0.0, 0.35), box_min, box_max);

    let r8 = u32(clamp(sharp.r * 255.0 + 0.5, 0.0, 255.0));
    let g8 = u32(clamp(sharp.g * 255.0 + 0.5, 0.0, 255.0));
    let b8 = u32(clamp(sharp.b * 255.0 + 0.5, 0.0, 255.0));
    high_bgra[gid.y * ow + gid.x] = b8 | (g8 << 8u) | (r8 << 16u) | (255u << 24u);
}
"#;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct TsrParamsGpu {
    dims: [u32; 4],
    sharp_flags: [f32; 4],
    prev_view_proj: [[f32; 4]; 4],
}

unsafe fn bda(device: &ash::Device, buf: vk::Buffer) -> u64 {
    device.get_buffer_device_address(&vk::BufferDeviceAddressInfo::default().buffer(buf))
}

#[inline]
fn srgb_to_lin(c: f32) -> f32 {
    let x = c.clamp(0.0, 1.0);
    if x <= 0.04045 {
        x / 12.92
    } else {
        ((x + 0.055) / 1.055).powf(2.4)
    }
}

#[inline]
fn pack_rgba8_unorm(c: [f32; 4]) -> u32 {
    let r = (c[0].clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
    let g = (c[1].clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
    let b = (c[2].clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
    let a = (c[3].clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
    r | (g << 8) | (b << 16) | (a << 24)
}

#[inline]
fn stable_svgf_entity_id(eid: EntityId) -> u32 {
    let raw = eid.as_u128();
    let folded = (raw as u32) ^ ((raw >> 32) as u32) ^ ((raw >> 64) as u32) ^ ((raw >> 96) as u32);
    folded.max(1)
}

fn material_pattern_id(mat_name: Option<&str>) -> u32 {
    let Some(n) = mat_name else { return 0 };
    if n.contains("basolato") || n.contains("pietra") || n.contains("stone") {
        1
    } else if n.contains("legno") || n.contains("wood") {
        2
    } else if n.contains("marmo") || n.contains("marble") {
        4
    } else {
        0
    }
}

#[inline]
fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

/// Unique key for a shared per-mesh BLAS (`ptr == 0` for procedural primitives; pinned `Arc<MeshData>` prevents ABA).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct MeshBlasKey {
    mesh_name: String,
    data_ptr: usize,
    vertex_len: usize,
    index_len: usize,
    dynamic: bool,
}

struct CachedMeshBlas {
    blas: vk::AccelerationStructureKHR,
    blas_buf: AllocatedBuffer,
    blas_addr: u64,
    uncompacted_bytes: u64,
    compacted_bytes: u64,
    local_tris: Vec<MeshTriGpu>,
    tri_count: u32,
    _pin: Option<Arc<MeshData>>,
    dynamic: Option<dynamic_geometry::DynamicBlasGeometry>,
}

#[path = "rtx_dynamic_geometry.rs"]
mod dynamic_geometry;
pub(super) use dynamic_geometry::RtxSkinning;

/// Decoupled scene signatures for 4-tier incremental acceleration-structure & material updates (`WS24`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct DecoupledSceneSignatures {
    world_instance_id: u64,
    instances_sig: u64,
    materials_sig: u64,
    opacity_class_sig: u64,
    dynamic_sig: u64,
}

struct PersistentTlasState {
    sigs: DecoupledSceneSignatures,
    active_mesh_offsets: HashMap<MeshBlasKey, u32>,
    unique_tri_count: u32,
    instanced_tri_count: u32,
    ent_count: u32,
    shared_mesh_count: u32,
    parity: SceneParityDiagnostics,
    tlas: vk::AccelerationStructureKHR,
    tlas_buf: AllocatedBuffer,
    vk_inst_buf: AllocatedBuffer,
    rtx_inst_buf: AllocatedBuffer,
    materials_buf: AllocatedBuffer,
    mesh_tris_buf: AllocatedBuffer,
    need_gpu_tlas_build: bool,
    dynamic_tlas: bool,
    tlas_scratch_bytes: u64,
}

fn tlas_build_flags(dynamic: bool) -> vk::BuildAccelerationStructureFlagsKHR {
    let base = vk::BuildAccelerationStructureFlagsKHR::PREFER_FAST_TRACE;
    if dynamic {
        base | vk::BuildAccelerationStructureFlagsKHR::ALLOW_UPDATE
    } else {
        base
    }
}

struct PersistentFrameTargets {
    width: u32,
    height: u32,
    hdr_fp16: AllocatedBuffer,
    albedo_fp16: AllocatedBuffer,
    history_a: AllocatedBuffer,
    history_b: AllocatedBuffer,
    gbuf_a: AllocatedBuffer,
    gbuf_b: AllocatedBuffer,
    hit_positions: AllocatedBuffer,
    denoised_fp16: AllocatedBuffer,
    bgra_out: AllocatedBuffer,
    // M48 ReSTIR DI reservoirs (16 B/px each): ping-pong history + intermediate (post-temporal) buffer.
    reservoir_a: AllocatedBuffer,
    reservoir_b: AllocatedBuffer,
    reservoir_tmp: AllocatedBuffer,
    vram_bytes: u64,
}

/// Persistent `DEVICE_LOCAL` Production RTX Engine owned by `VulkanRenderer`.
pub struct PersistentRtxEngine {
    rt_dsl: vk::DescriptorSetLayout,
    rt_pl: vk::PipelineLayout,
    rt_pipe: vk::Pipeline,
    rt_sm: vk::ShaderModule,
    probe_pipeline: (vk::DescriptorSetLayout, vk::PipelineLayout, vk::Pipeline, vk::ShaderModule),
    dgi_rc_maint_pipeline: (vk::DescriptorSetLayout, vk::PipelineLayout, vk::Pipeline, vk::ShaderModule),
    dgi_sched_pipeline: (vk::DescriptorSetLayout, vk::PipelineLayout, vk::Pipeline, vk::ShaderModule),
    dgi_apply_pipeline: (vk::DescriptorSetLayout, vk::PipelineLayout, vk::Pipeline, vk::ShaderModule),
    temp_dsl: vk::DescriptorSetLayout,
    temp_pl: vk::PipelineLayout,
    temp_pipe: vk::Pipeline,
    temp_sm: vk::ShaderModule,
    res_dsl: vk::DescriptorSetLayout,
    res_pl: vk::PipelineLayout,
    res_pipe: vk::Pipeline,
    res_sm: vk::ShaderModule,
    tsr_dsl: vk::DescriptorSetLayout,
    tsr_pl: vk::PipelineLayout,
    tsr_pipe: vk::Pipeline,
    tsr_sm: vk::ShaderModule,
    dpool: vk::DescriptorPool,
    dsets: Vec<vk::DescriptorSet>,
    qpool: vk::QueryPool,
    cmd: vk::CommandBuffer,
    fence: vk::Fence,
    params_buf: AllocatedBuffer,
    lights_buf: AllocatedBuffer,
    tsr_params_buf: AllocatedBuffer,
    ray_counter_buf: AllocatedBuffer,
    dgi_header_buf: AllocatedBuffer,
    dgi_schedule_buf: AllocatedBuffer,
    dgi_probes_buf: AllocatedBuffer,
    dgi_radiance_cache_buf: AllocatedBuffer,
    // M48 ReSTIR DI (WS16-WS22): three compute entries of one module, tail-light buffers and config.
    restir_temporal_pipeline: (vk::DescriptorSetLayout, vk::PipelineLayout, vk::Pipeline, vk::ShaderModule),
    restir_spatial_pipeline: (vk::DescriptorSetLayout, vk::PipelineLayout, vk::Pipeline, vk::ShaderModule),
    restir_reference_pipeline: (vk::DescriptorSetLayout, vk::PipelineLayout, vk::Pipeline, vk::ShaderModule),
    restir_lights_buf: AllocatedBuffer,
    restir_alias_buf: AllocatedBuffer,
    restir_cfg_buf: AllocatedBuffer,
    restir_stats_buf: AllocatedBuffer,
    restir_cell_buf: AllocatedBuffer,
    restir_index_buf: AllocatedBuffer,
    restir_grid: Option<crate::restir_di::LightGrid>,
    restir_grid_stats: crate::restir_di::LightGridStats,
    pub restir_cfg: crate::restir_di::RestirDiConfig,
    restir_ran_last: bool,
    restir_last_tail_count: u32,
    restir_tail_hash: u64,
    pub last_restir: crate::restir_di::RestirDiTelemetry,
    dgi_gpu_cleared: bool,
    dgi_world_instance_id: u64,
    pub dragon_gi_ctrl: crate::dragon_gi::DragonGiController,
    cached_dgi_objects: Vec<crate::dragon_gi::TrackedObjectSnapshot>,
    last_dgi_gpu_ms: Option<f32>,
    scratch_pool: Option<AllocatedBuffer>,
    tsr_out_target: Option<(u32, u32, AllocatedBuffer)>,
    tsr_history_target: Option<(u32, u32, AllocatedBuffer)>,
    tsr_history_valid: bool,
    tsr_prev_vp: Mat4,
    texture_sampler: vk::Sampler,
    sampler_handles: HashMap<MaterialSampler, vk::Sampler>,
    sampler_descriptors: [vk::Sampler; RT_SAMPLER_DESCRIPTOR_COUNT as usize],
    fallback_texture_view: vk::ImageView,
    texture_views: Vec<vk::ImageView>,
    texture_images: HashMap<(PathBuf, u8, bool), RtTextureImage>,
    hdri_image: Option<RtTextureImage>,
    mesh_blas_cache: HashMap<MeshBlasKey, CachedMeshBlas>,
    dynamic_gather: Option<dynamic_geometry::GatherPipeline>,
    dynamic_scratch_alignment: Option<u64>,
    blas_cache_hits_total: u64,
    blas_cache_misses_total: u64,
    last_blas_build_cpu_ms: f64,
    tlas_state: Option<PersistentTlasState>,
    targets: Option<PersistentFrameTargets>,
    descriptors_dirty: bool,
    frame_index: u32,
    previous_lighting_signature: Option<u64>,
    prev_view_proj: Mat4,
    prev_cam_pos: Vec3,
    prev_fov: Option<f32>,
    pub(super) last_probe_dispatch: bool,
    last_probe_cell: Option<[i32; 3]>,
    pub last_metrics: RtxProductionFrameMetrics,
    pub last_profiler: RtxProfilerTelemetry,
}

/// Evaluates the live hierarchical world matrix directly from `w.entities` (`e.transform` + `e.parent` chain)
/// without relying on `World`'s cached matrix table, so direct `world.entities.get_mut(&id)` mutations on
/// either leaf entities OR meshless ancestor/group nodes are always reflected immediately without stale cache.
pub(super) fn live_hierarchical_world_matrix(
    w: &engine_core::world::World,
    eid: EntityId,
) -> (Mat4, bool) {
    let mut chain = [Mat4::IDENTITY; 16];
    let mut len = 0usize;
    let mut cur = Some(eid);
    while let Some(cid) = cur {
        if len >= chain.len() {
            break;
        }
        let Some(ce) = w.entities.get(&cid) else {
            break;
        };
        if !ce.active {
            return (Mat4::IDENTITY, false);
        }
        chain[len] = ce.transform.matrix();
        len += 1;
        cur = ce.parent;
    }
    let mut acc = Mat4::IDENTITY;
    for i in (0..len).rev() {
        acc *= chain[i];
    }
    (acc, len > 0)
}

impl PersistentRtxEngine {
    pub(crate) fn new(
        device: &ash::Device,
        command_pool: vk::CommandPool,
        mem: &mut VulkanMemoryManager,
        fallback_texture_view: vk::ImageView,
    ) -> Result<Self> {
        let rt_spv =
            compile_wgsl_to_spirv_rtx(PROD_RT_WGSL, "cs_prod_rt", naga::ShaderStage::Compute)?;
        let probe_spv =
            compile_wgsl_to_spirv_rtx(PROBE_RT_WGSL, "cs_probe_update", naga::ShaderStage::Compute)?;
        let dgi_apply_spv = compile_wgsl_to_spirv(
            PROD_DGI_APPLY_WGSL,
            "cs_dragon_gi_apply",
            naga::ShaderStage::Compute,
        )?;
        let temp_spv = compile_wgsl_to_spirv(
            PROD_TEMPORAL_SVGF_WGSL,
            "cs_temporal_svgf",
            naga::ShaderStage::Compute,
        )?;
        let res_spv = compile_wgsl_to_spirv(
            PROD_HDR_RESOLVE_WGSL,
            "cs_prod_resolve",
            naga::ShaderStage::Compute,
        )?;
        let tsr_spv = compile_wgsl_to_spirv(
            PROD_TSR_RECONSTRUCT_WGSL,
            "cs_prod_tsr_reconstruct",
            naga::ShaderStage::Compute,
        )?;
        let dgi_rc_maint_spv = compile_wgsl_to_spirv(
            crate::dragon_gi::DRAGON_GI_MAINTENANCE_AND_SCHEDULE_WGSL,
            "cs_radiance_cache_maintain",
            naga::ShaderStage::Compute,
        )?;
        let dgi_sched_spv = compile_wgsl_to_spirv(
            crate::dragon_gi::DRAGON_GI_MAINTENANCE_AND_SCHEDULE_WGSL,
            "cs_dragon_gi_schedule",
            naga::ShaderStage::Compute,
        )?;
        let restir_temporal_spv = compile_wgsl_to_spirv_rtx(
            crate::restir_di::RESTIR_DI_WGSL,
            "cs_restir_temporal",
            naga::ShaderStage::Compute,
        )?;
        let restir_spatial_spv = compile_wgsl_to_spirv_rtx(
            crate::restir_di::RESTIR_DI_WGSL,
            "cs_restir_spatial",
            naga::ShaderStage::Compute,
        )?;
        let restir_reference_spv = compile_wgsl_to_spirv_rtx(
            crate::restir_di::RESTIR_DI_WGSL,
            "cs_restir_reference",
            naga::ShaderStage::Compute,
        )?;

        let mk_cs = |spv: &[u32],
                     entry: &std::ffi::CStr,
                     b: &[vk::DescriptorSetLayoutBinding]|
         -> Result<(
            vk::DescriptorSetLayout,
            vk::PipelineLayout,
            vk::Pipeline,
            vk::ShaderModule,
        )> {
            unsafe {
                let dsl = device.create_descriptor_set_layout(
                    &vk::DescriptorSetLayoutCreateInfo::default().bindings(b),
                    None,
                )?;
                let pl = device.create_pipeline_layout(
                    &vk::PipelineLayoutCreateInfo::default().set_layouts(&[dsl]),
                    None,
                )?;
                let sm = device
                    .create_shader_module(&vk::ShaderModuleCreateInfo::default().code(spv), None)?;
                let st = vk::PipelineShaderStageCreateInfo::default()
                    .stage(vk::ShaderStageFlags::COMPUTE)
                    .module(sm)
                    .name(entry);
                let pipe = device
                    .create_compute_pipelines(
                        vk::PipelineCache::null(),
                        &[vk::ComputePipelineCreateInfo::default()
                            .stage(st)
                            .layout(pl)],
                        None,
                    )
                    .map_err(|(_, e)| anyhow::anyhow!("prod rtx compute pipe error: {e:?}"))?[0];
                Ok((dsl, pl, pipe, sm))
            }
        };

        let sb = |i: u32| {
            vk::DescriptorSetLayoutBinding::default()
                .binding(i)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE)
        };
        let rt_b = [
            vk::DescriptorSetLayoutBinding::default()
                .binding(0)
                .descriptor_type(vk::DescriptorType::ACCELERATION_STRUCTURE_KHR)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE),
            sb(1),
            sb(2),
            sb(3),
            sb(4),
            sb(5),
            sb(6),
            sb(7),
            vk::DescriptorSetLayoutBinding::default()
                .binding(8)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(RT_TEXTURE_DESCRIPTOR_COUNT)
                .stage_flags(vk::ShaderStageFlags::COMPUTE),
            vk::DescriptorSetLayoutBinding::default()
                .binding(9)
                .descriptor_type(vk::DescriptorType::SAMPLER)
                .descriptor_count(RT_SAMPLER_DESCRIPTOR_COUNT)
                .stage_flags(vk::ShaderStageFlags::COMPUTE),
            sb(10),
            sb(11),
            sb(12),
            sb(13),
            sb(14),
            sb(15),
            sb(16),
        ];
        let temp_b = [sb(0), sb(1), sb(2), sb(3), sb(4), sb(5), sb(6), sb(7)];
        let res_b = [sb(0), sb(1), sb(2), sb(3), sb(4), sb(5)];
        let tsr_b = [sb(0), sb(1), sb(2), sb(3), sb(4)];
        let dgi_b = [sb(0), sb(1), sb(2), sb(3)];
        let dgi_apply_b = [sb(0), sb(1), sb(2), sb(3), sb(4), sb(5), sb(6), sb(7), sb(8)];

        let probe_pipeline = mk_cs(&probe_spv, c"cs_probe_update", &rt_b)?;
        let dgi_rc_maint_pipeline = mk_cs(&dgi_rc_maint_spv, c"cs_radiance_cache_maintain", &dgi_b)?;
        let dgi_sched_pipeline = mk_cs(&dgi_sched_spv, c"cs_dragon_gi_schedule", &dgi_b)?;
        let dgi_apply_pipeline = mk_cs(&dgi_apply_spv, c"cs_dragon_gi_apply", &dgi_apply_b)?;
        // M48 ReSTIR DI: one module, three entries (own descriptor layout with the TLAS + 14 storage buffers).
        let restir_b = [
            vk::DescriptorSetLayoutBinding::default()
                .binding(0)
                .descriptor_type(vk::DescriptorType::ACCELERATION_STRUCTURE_KHR)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE),
            sb(1), sb(2), sb(3), sb(4), sb(5), sb(6), sb(7), sb(8), sb(9), sb(10), sb(11), sb(12), sb(13), sb(14), sb(15), sb(16), sb(17),
        ];
        let restir_temporal_pipeline = mk_cs(&restir_temporal_spv, c"cs_restir_temporal", &restir_b)?;
        let restir_spatial_pipeline = mk_cs(&restir_spatial_spv, c"cs_restir_spatial", &restir_b)?;
        let restir_reference_pipeline = mk_cs(&restir_reference_spv, c"cs_restir_reference", &restir_b)?;
        let (rt_dsl, rt_pl, rt_pipe, rt_sm) = mk_cs(&rt_spv, c"cs_prod_rt", &rt_b)?;
        let (temp_dsl, temp_pl, temp_pipe, temp_sm) =
            mk_cs(&temp_spv, c"cs_temporal_svgf", &temp_b)?;
        let (res_dsl, res_pl, res_pipe, res_sm) = mk_cs(&res_spv, c"cs_prod_resolve", &res_b)?;
        let (tsr_dsl, tsr_pl, tsr_pipe, tsr_sm) =
            mk_cs(&tsr_spv, c"cs_prod_tsr_reconstruct", &tsr_b)?;

        let pool_sizes = [
            vk::DescriptorPoolSize {
                ty: vk::DescriptorType::ACCELERATION_STRUCTURE_KHR,
                descriptor_count: 2,
            },
            vk::DescriptorPoolSize {
                ty: vk::DescriptorType::STORAGE_BUFFER,
                descriptor_count: 96,
            },
            vk::DescriptorPoolSize {
                ty: vk::DescriptorType::SAMPLED_IMAGE,
                descriptor_count: RT_TEXTURE_DESCRIPTOR_COUNT,
            },
            vk::DescriptorPoolSize {
                ty: vk::DescriptorType::SAMPLER,
                descriptor_count: RT_SAMPLER_DESCRIPTOR_COUNT,
            },
        ];
        let dpool = unsafe {
            device.create_descriptor_pool(
                &vk::DescriptorPoolCreateInfo::default()
                    .max_sets(7)
                    .pool_sizes(&pool_sizes),
                None,
            )?
        };
        let dsets = unsafe {
            device.allocate_descriptor_sets(
                &vk::DescriptorSetAllocateInfo::default()
                    .descriptor_pool(dpool)
                    .set_layouts(&[
                        rt_dsl,
                        temp_dsl,
                        res_dsl,
                        tsr_dsl,
                        dgi_sched_pipeline.0,
                        dgi_apply_pipeline.0,
                        restir_temporal_pipeline.0,
                    ]),
            )?
        };
        let qpool = unsafe {
            device.create_query_pool(
                &vk::QueryPoolCreateInfo::default()
                    .query_type(vk::QueryType::TIMESTAMP)
                    .query_count(11),
                None,
            )?
        };
        let cmd = unsafe {
            device.allocate_command_buffers(
                &vk::CommandBufferAllocateInfo::default()
                    .command_pool(command_pool)
                    .level(vk::CommandBufferLevel::PRIMARY)
                    .command_buffer_count(1),
            )?[0]
        };
        let fence = unsafe { device.create_fence(&vk::FenceCreateInfo::default(), None)? };

        let zero_params = vec![0u8; std::mem::size_of::<ProdParamsGpu>()];
        let params_buf = unsafe {
            mem.create_host_buffer(
                device,
                "prod_rtx_params",
                &zero_params,
                vk::BufferUsageFlags::STORAGE_BUFFER,
            )?
        };
        let zero_lights = vec![0u8; std::mem::size_of::<RtxLightGpu>() * MAX_RTX_LIGHTS];
        let lights_buf = unsafe {
            mem.create_host_buffer(
                device,
                "prod_rtx_lights",
                &zero_lights,
                vk::BufferUsageFlags::STORAGE_BUFFER,
            )?
        };
        let restir_lights_buf = unsafe {
            mem.create_host_buffer(
                device,
                "restir_tail_lights",
                &vec![0u8; std::mem::size_of::<RtxLightGpu>() * crate::restir_di::MAX_RESTIR_TAIL_LIGHTS],
                vk::BufferUsageFlags::STORAGE_BUFFER,
            )?
        };
        let restir_alias_buf = unsafe {
            mem.create_host_buffer(
                device,
                "restir_alias_table",
                &vec![0u8; 16 * crate::restir_di::MAX_RESTIR_TAIL_LIGHTS],
                vk::BufferUsageFlags::STORAGE_BUFFER,
            )?
        };
        let restir_cfg_buf = unsafe {
            mem.create_host_buffer(
                device,
                "restir_cfg",
                &[0u8; std::mem::size_of::<crate::restir_di::RestirCfgGpu>()],
                vk::BufferUsageFlags::STORAGE_BUFFER,
            )?
        };
        let restir_stats_buf = unsafe {
            mem.create_host_buffer(
                device,
                "restir_stats",
                &[0u8; 64],
                vk::BufferUsageFlags::STORAGE_BUFFER,
            )?
        };
        let restir_cell_buf = unsafe {
            mem.create_host_buffer(
                device,
                "restir_grid_cells",
                &vec![0u8; 8 * crate::restir_di::MAX_GRID_CELLS],
                vk::BufferUsageFlags::STORAGE_BUFFER,
            )?
        };
        let restir_index_buf = unsafe {
            mem.create_host_buffer(
                device,
                "restir_grid_indices",
                &vec![0u8; 4 * crate::restir_di::MAX_GRID_INDICES],
                vk::BufferUsageFlags::STORAGE_BUFFER,
            )?
        };
        let tsr_params_buf = unsafe {
            mem.create_host_buffer(
                device,
                "prod_tsr_params",
                &[0u8; std::mem::size_of::<TsrParamsGpu>()],
                vk::BufferUsageFlags::STORAGE_BUFFER,
            )?
        };
        let ray_counter_buf = unsafe {
            mem.create_host_buffer(
                device,
                "prod_rtx_ray_counter",
                &[0u8; 64],
                vk::BufferUsageFlags::STORAGE_BUFFER,
            )?
        };
        let dgi_header_buf = unsafe {
            mem.create_host_buffer(
                device,
                "dragon_gi_header",
                &vec![0u8; std::mem::size_of::<crate::dragon_gi::GpuDragonGiHeader>()],
                vk::BufferUsageFlags::STORAGE_BUFFER,
            )?
        };
        let dgi_schedule_buf = unsafe {
            mem.create_host_buffer(
                device,
                "dragon_gi_schedule_indirect",
                &vec![0u8; std::mem::size_of::<crate::dragon_gi::GpuDragonGiScheduleBuf>()],
                vk::BufferUsageFlags::STORAGE_BUFFER | vk::BufferUsageFlags::INDIRECT_BUFFER,
            )?
        };
        let dgi_probes_buf = unsafe {
            mem.create_device_local_empty_buffer(
                device,
                "dragon_gi_probes_device_local",
                (std::mem::size_of::<crate::dragon_gi::GpuDragonGiProbe>()
                    * crate::dragon_gi::MAX_TOTAL_GI_PROBES) as u64,
                vk::BufferUsageFlags::STORAGE_BUFFER | vk::BufferUsageFlags::TRANSFER_DST,
            )?
        };
        let dgi_radiance_cache_buf = unsafe {
            mem.create_device_local_empty_buffer(
                device,
                "dragon_gi_radiance_cache_device_local",
                (std::mem::size_of::<crate::dragon_gi::GpuRadianceCacheCell>()
                    * crate::dragon_gi::RADIANCE_CACHE_CELLS) as u64,
                vk::BufferUsageFlags::STORAGE_BUFFER | vk::BufferUsageFlags::TRANSFER_DST,
            )?
        };
        let texture_sampler = unsafe {
            device.create_sampler(
                &vk::SamplerCreateInfo::default()
                    .mag_filter(vk::Filter::LINEAR)
                    .min_filter(vk::Filter::LINEAR)
                    .mipmap_mode(vk::SamplerMipmapMode::LINEAR)
                    .address_mode_u(vk::SamplerAddressMode::REPEAT)
                    .address_mode_v(vk::SamplerAddressMode::REPEAT)
                    .address_mode_w(vk::SamplerAddressMode::REPEAT)
                    .min_lod(0.0)
                    .max_lod(vk::LOD_CLAMP_NONE),
                None,
            )?
        };

        Ok(Self {
            rt_dsl,
            rt_pl,
            rt_pipe,
            rt_sm,
            probe_pipeline,
            dgi_rc_maint_pipeline,
            dgi_sched_pipeline,
            dgi_apply_pipeline,
            temp_dsl,
            temp_pl,
            temp_pipe,
            temp_sm,
            res_dsl,
            res_pl,
            res_pipe,
            res_sm,
            tsr_dsl,
            tsr_pl,
            tsr_pipe,
            tsr_sm,
            dpool,
            dsets,
            qpool,
            cmd,
            fence,
            params_buf,
            lights_buf,
            tsr_params_buf,
            ray_counter_buf,
            dgi_header_buf,
            dgi_schedule_buf,
            dgi_probes_buf,
            dgi_radiance_cache_buf,
            restir_temporal_pipeline,
            restir_spatial_pipeline,
            restir_reference_pipeline,
            restir_lights_buf,
            restir_alias_buf,
            restir_cfg_buf,
            restir_stats_buf,
            restir_cell_buf,
            restir_index_buf,
            restir_grid: None,
            restir_grid_stats: crate::restir_di::LightGridStats::default(),
            restir_cfg: {
                let mut c = crate::restir_di::RestirDiConfig::default();
                if let Ok(v) = std::env::var("RDE_RESTIR_DI") {
                    c.mode = crate::restir_di::RestirDiMode::from_env_str(&v);
                }
                if let Some(v) = std::env::var("RDE_RESTIR_CANDIDATES").ok().and_then(|v| v.parse().ok()) {
                    c.candidates = v;
                }
                if let Some(v) = std::env::var("RDE_RESTIR_REF_CAP").ok().and_then(|v| v.parse().ok()) {
                    c.reference_light_cap = v;
                }
                if let Some(v) = std::env::var("RDE_RESTIR_SPATIAL_TAPS").ok().and_then(|v| v.parse().ok()) {
                    c.spatial_taps = v;
                }
                match std::env::var("RDE_EMISSIVE_PROXY").ok().as_deref() {
                    Some("off") => c.emissive_proxies = false,
                    Some("nofilter") => c.emissive_nee_filter = false,
                    _ => {}
                }
                if std::env::var_os("RDE_RESTIR_NO_GRID").is_some() {
                    c.use_light_grid = false;
                }
                if std::env::var_os("RDE_RESTIR_NO_TEMPORAL").is_some() {
                    c.temporal_reuse = false;
                }
                if std::env::var_os("RDE_RESTIR_UNIFORM").is_some() {
                    c.uniform_candidates = true;
                }
                if std::env::var_os("RDE_RESTIR_NO_VISIBILITY").is_some() {
                    c.visibility_rays = false;
                }
                c
            },
            restir_ran_last: false,
            restir_last_tail_count: 0,
            restir_tail_hash: 0,
            last_restir: crate::restir_di::RestirDiTelemetry::default(),
            dgi_gpu_cleared: false,
            dgi_world_instance_id: 0,
            dragon_gi_ctrl: crate::dragon_gi::DragonGiController::new(),
            cached_dgi_objects: Vec::new(),
            last_dgi_gpu_ms: None,
            scratch_pool: None,
            tsr_out_target: None,
            tsr_history_target: None,
            tsr_history_valid: false,
            tsr_prev_vp: Mat4::IDENTITY,
            texture_sampler,
            sampler_handles: HashMap::new(),
            sampler_descriptors: [texture_sampler; RT_SAMPLER_DESCRIPTOR_COUNT as usize],
            fallback_texture_view,
            texture_views: vec![fallback_texture_view; RT_TEXTURE_DESCRIPTOR_COUNT as usize],
            texture_images: HashMap::new(),
            hdri_image: None,
            mesh_blas_cache: HashMap::new(),
            dynamic_gather: None,
            dynamic_scratch_alignment: None,
            blas_cache_hits_total: 0,
            blas_cache_misses_total: 0,
            last_blas_build_cpu_ms: 0.0,
            tlas_state: None,
            targets: None,
            descriptors_dirty: true,
            frame_index: 0,
            prev_view_proj: Mat4::IDENTITY,
            previous_lighting_signature: None,
            prev_cam_pos: Vec3::ZERO,
            prev_fov: None,
            last_probe_dispatch: false,
            last_probe_cell: None,
            last_metrics: RtxProductionFrameMetrics::default(),
            last_profiler: RtxProfilerTelemetry::default(),
        })
    }

    pub(crate) fn reset_temporal_history(&mut self) {
        self.frame_index = 0;
        self.tsr_history_valid = false;
        self.restir_ran_last = false;
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn load_hdri_environment(
        &mut self,
        instance: &ash::Instance,
        physical_device: vk::PhysicalDevice,
        device: &ash::Device,
        command_pool: vk::CommandPool,
        graphics_queue: vk::Queue,
        mem: &mut VulkanMemoryManager,
        path: &Path,
    ) -> Result<(u32, u32)> {
        let ddc = crate::hdri_studio::default_ddc_dir();
        let (img, _report) = crate::hdri_studio::load_hdri_cached(path, 1024, Some(&ddc))
            .with_context(|| format!("failed to decode HDRI environment '{}'", path.display()))?;
        self.load_hdri_environment_image(
            instance,
            physical_device,
            device,
            command_pool,
            graphics_queue,
            mem,
            &img,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn load_hdri_environment_image(
        &mut self,
        instance: &ash::Instance,
        physical_device: vk::PhysicalDevice,
        device: &ash::Device,
        command_pool: vk::CommandPool,
        graphics_queue: vk::Queue,
        mem: &mut VulkanMemoryManager,
        img: &crate::ibl::HdriImage,
    ) -> Result<(u32, u32)> {
        let (dst_w, dst_h) = (img.width.max(1), img.height.max(1));
        let rgba16_bytes = crate::hdri_studio::to_rgba16f_bytes(img);
        let (image, memory, view) = unsafe {
            create_rgba_texture_with_format(
                instance,
                physical_device,
                device,
                command_pool,
                graphics_queue,
                dst_w,
                dst_h,
                &rgba16_bytes,
                vk::Format::R16G16B16A16_SFLOAT,
            )?
        };
        let bytes = unsafe { device.get_image_memory_requirements(image).size };
        if let Some(old) = self.hdri_image.take() {
            unsafe { old.free(device, mem) };
        }
        self.texture_views[RT_HDRI_TEXTURE_SLOT as usize] = view;
        self.hdri_image = Some(RtTextureImage {
            allocation: RtTextureAllocation::Dedicated(image, memory, view),
            size_bytes: bytes,
        });
        self.descriptors_dirty = true;
        self.reset_temporal_history();
        Ok((dst_w, dst_h))
    }

    pub(crate) fn clear_hdri_environment(
        &mut self,
        device: &ash::Device,
        mem: &mut VulkanMemoryManager,
    ) {
        if let Some(old) = self.hdri_image.take() {
            unsafe { old.free(device, mem) };
        }
        self.texture_views[RT_HDRI_TEXTURE_SLOT as usize] = self.fallback_texture_view;
        self.descriptors_dirty = true;
        self.reset_temporal_history();
    }

    /// Order-independent, decoupled O(entities + materials) signatures (`~12 us` for 500 entities!).
    /// Catches direct ECS `world.entities.get_mut`, direct `materials.write().get_mut`, Editor, and `EngineCommand` mutations!
    fn compute_decoupled_signatures(ctx: &EngineContext) -> DecoupledSceneSignatures {
        let w = ctx.world.read();
        let materials = ctx.materials.read();
        let reg = ctx.asset_registry.read();
        let mesh_ver = reg.mesh_version();

        let mut mat_acc: u64 = 0x517c_c1b7_2722_0a95;
        let mut seen_mats = HashSet::<&str>::new();
        for e in w.entities.values() {
            if !e.active || e.mesh.is_none() {
                continue;
            }
            let Some(name) = e.material.as_deref() else {
                continue;
            };
            if !seen_mats.insert(name) {
                continue;
            }
            let Some(m) = materials.get(name) else {
                let mut miss_h: u64 = 0xdead_beef_cafe_babe;
                for b in name.bytes() {
                    miss_h = (miss_h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
                }
                mat_acc = mat_acc.wrapping_add(splitmix64(miss_h));
                continue;
            };
            let mut h: u64 = 0xcbf2_9ce4_8422_2325;
            for b in name.bytes() {
                h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
            }
            h = (h ^ (m.shading_model as u64)).wrapping_mul(0x0100_0000_01b3);
            h = (h ^ (m.blend_mode as u64)).wrapping_mul(0x0100_0000_01b3);
            h = (h ^ u64::from(m.linear_color_factors)).wrapping_mul(0x0100_0000_01b3);
            h = (h ^ u64::from(m.double_sided)).wrapping_mul(0x0100_0000_01b3);
            for state in m.texture_samplers {
                let bits = state.map_or(0, |s| {
                    1 | ((s.wrap_u as u64) << 1)
                        | ((s.wrap_v as u64) << 3)
                        | ((s.mag_filter as u64) << 5)
                        | ((s.min_filter as u64) << 6)
                        | ((s.mip_filter as u64) << 7)
                });
                h = (h ^ bits).wrapping_mul(0x0100_0000_01b3);
            }
            for val in m
                .base_color
                .into_iter()
                .chain([
                    m.metallic,
                    m.effective_roughness(),
                    m.opacity,
                    m.emissive_strength,
                    m.alpha_cutoff,
                    m.ambient_occlusion,
                    m.pbr_ext.transmission,
                    m.pbr_ext.ior,
                    crate::physical_lighting::optical_abbe(&m.graph),
                    m.pbr_ext.thickness,
                    m.pbr_ext.attenuation_distance,
                    m.pbr_ext.clearcoat,
                    m.pbr_ext.clearcoat_roughness,
                    m.pbr_ext.anisotropy,
                    m.pbr_ext.specular_factor,
                ])
                .chain(m.emissive)
                .chain(m.pbr_ext.attenuation_color)
                .chain(m.pbr_ext.specular_color)
            {
                h = (h ^ u64::from(val.to_bits())).wrapping_mul(0x0100_0000_01b3);
            }
            for slot in [
                m.albedo_texture.as_deref(),
                m.normal_texture.as_deref(),
                m.metallic_roughness_texture.as_deref(),
                m.emissive_texture.as_deref(),
                m.pbr_ext.occlusion_texture.as_deref(),
            ] {
                let len_tag = slot.map_or(0, |p| p.len() as u64 + 1);
                h = (h ^ len_tag).wrapping_mul(0x0100_0000_01b3);
                if let Some(p) = slot {
                    for b in p.bytes() {
                        h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
                    }
                }
            }
            mat_acc = mat_acc.wrapping_add(splitmix64(h));
        }

        let mut inst_acc: u64 = splitmix64(mesh_ver);
        let mut op_acc: u64 = 0x9e37_79b9_7f4a_7c15;
        for (&eid, e) in &w.entities {
            if !e.active {
                continue;
            }
            let Some(ref mesh_name) = e.mesh else {
                continue;
            };
            if mesh_name == "sky_dome" {
                continue;
            }
            let mut h = eid.as_u128() as u64 ^ ((eid.as_u128() >> 64) as u64);
            if let Some(pid) = e.parent {
                h = (h ^ (pid.as_u128() as u64)).wrapping_mul(0x0100_0000_01b3);
            }
            let (live_world, hier_active) = live_hierarchical_world_matrix(&w, eid);
            if !hier_active {
                continue;
            }
            for f in live_world.to_cols_array() {
                h = (h ^ u64::from(f.to_bits())).wrapping_mul(0x0100_0000_01b3);
            }
            for b in mesh_name.bytes() {
                h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
            }
            if let Some(arc_m) = reg.peek_mesh_by_name(mesh_name) {
                h = (h ^ (Arc::as_ptr(&arc_m) as u64)).wrapping_mul(0x0100_0000_01b3);
            }
            let mut non_opaque = false;
            if let Some(ref mid) = e.material {
                h = (h ^ (mid.len() as u64 + 1)).wrapping_mul(0x0100_0000_01b3);
                for b in mid.bytes() {
                    h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
                }
                let exists = materials.get(mid).is_some();
                h = (h ^ (0xA5A5_5A5Au64.wrapping_mul(u64::from(exists) + 1)))
                    .wrapping_mul(0x0100_0000_01b3);
                if let Some(mat) = materials.get(mid) {
                    let sem = CanonicalMaterialSemantic::from_material(mat);
                    non_opaque = mat.blend_mode != MaterialBlendMode::Opaque
                        || sem.transmission > 0.05
                        || sem.opacity < 0.99;
                }
            }
            inst_acc = inst_acc.wrapping_add(splitmix64(h));
            op_acc = op_acc.wrapping_add(splitmix64(h ^ u64::from(non_opaque)));
        }

        DecoupledSceneSignatures {
            world_instance_id: w.instance_id(),
            instances_sig: inst_acc,
            materials_sig: mat_acc,
            opacity_class_sig: op_acc,
            dynamic_sig: 0,
        }
    }

    fn ensure_scratch_pool(
        &mut self,
        device: &ash::Device,
        mem: &mut VulkanMemoryManager,
        required_bytes: u64,
    ) -> Result<u64> {
        self.ensure_aligned_scratch_pool(device, mem, required_bytes, 256)
    }

    fn ensure_aligned_scratch_pool(
        &mut self,
        device: &ash::Device,
        mem: &mut VulkanMemoryManager,
        required_bytes: u64,
        alignment: u64,
    ) -> Result<u64> {
        let needed = required_bytes
            .max(4096)
            .checked_add(alignment)
            .context("RTX scratch allocation overflow")?;
        let recreate = self.scratch_pool.as_ref().is_none_or(|b| b.size < needed);
        if recreate {
            if let Some(old) = self.scratch_pool.take() {
                unsafe { mem.free_buffer_immediate(device, old) };
            }
            let buf = unsafe {
                mem.create_device_local_empty_buffer(
                    device,
                    "prod_rtx_scratch_pool",
                    needed,
                    vk::BufferUsageFlags::STORAGE_BUFFER
                        | vk::BufferUsageFlags::SHADER_DEVICE_ADDRESS,
                )?
            };
            self.scratch_pool = Some(buf);
        }
        let raw_addr = unsafe { bda(device, self.scratch_pool.as_ref().unwrap().buffer) };
        Ok(raw_addr.div_ceil(alignment) * alignment)
    }

    fn ensure_targets(
        &mut self,
        device: &ash::Device,
        mem: &mut VulkanMemoryManager,
        width: u32,
        height: u32,
    ) -> Result<()> {
        if let Some(ref t) = self.targets {
            if t.width == width && t.height == height {
                return Ok(());
            }
        }
        if let Some(old) = self.targets.take() {
            unsafe {
                device.device_wait_idle()?;
                for b in [
                    old.hdr_fp16,
                    old.albedo_fp16,
                    old.history_a,
                    old.history_b,
                    old.gbuf_a,
                    old.gbuf_b,
                    old.hit_positions,
                    old.denoised_fp16,
                    old.bgra_out,
                    old.reservoir_a,
                    old.reservoir_b,
                    old.reservoir_tmp,
                ] {
                    mem.free_buffer_immediate(device, b);
                }
            }
        }
        let px = (width as u64) * (height as u64);
        let fp16_bytes = px * 8;
        let vec4_bytes = px * 16;
        let bgra_bytes = px * 4;
        let su = vk::BufferUsageFlags::STORAGE_BUFFER;
        let targets = unsafe {
            PersistentFrameTargets {
                width,
                height,
                hdr_fp16: mem.create_device_local_empty_buffer(
                    device,
                    "prod_hdr_fp16",
                    fp16_bytes,
                    su | vk::BufferUsageFlags::TRANSFER_SRC,
                )?,
                albedo_fp16: mem.create_device_local_empty_buffer(
                    device,
                    "prod_albedo_fp16",
                    fp16_bytes,
                    su | vk::BufferUsageFlags::TRANSFER_SRC,
                )?,
                history_a: mem.create_device_local_empty_buffer(
                    device,
                    "prod_hist_a",
                    fp16_bytes,
                    su,
                )?,
                history_b: mem.create_device_local_empty_buffer(
                    device,
                    "prod_hist_b",
                    fp16_bytes,
                    su,
                )?,
                gbuf_a: mem.create_device_local_empty_buffer(
                    device,
                    "prod_gbuf_a",
                    vec4_bytes,
                    su | vk::BufferUsageFlags::TRANSFER_SRC,
                )?,
                gbuf_b: mem.create_device_local_empty_buffer(
                    device,
                    "prod_gbuf_b",
                    vec4_bytes,
                    su | vk::BufferUsageFlags::TRANSFER_SRC,
                )?,
                hit_positions: mem.create_device_local_empty_buffer(
                    device,
                    "prod_hit_positions",
                    vec4_bytes,
                    su | vk::BufferUsageFlags::TRANSFER_SRC,
                )?,
                denoised_fp16: mem.create_device_local_empty_buffer(
                    device,
                    "prod_den_fp16",
                    fp16_bytes,
                    su | vk::BufferUsageFlags::TRANSFER_SRC,
                )?,
                bgra_out: mem.create_device_local_empty_buffer(
                    device,
                    "prod_bgra_out",
                    bgra_bytes,
                    su | vk::BufferUsageFlags::TRANSFER_SRC,
                )?,
                reservoir_a: mem.create_device_local_empty_buffer(device, "prod_restir_res_a", vec4_bytes, su)?,
                reservoir_b: mem.create_device_local_empty_buffer(device, "prod_restir_res_b", vec4_bytes, su)?,
                reservoir_tmp: mem.create_device_local_empty_buffer(device, "prod_restir_res_tmp", vec4_bytes, su)?,
                vram_bytes: fp16_bytes * 5 + vec4_bytes * 6 + bgra_bytes,
            }
        };
        self.targets = Some(targets);
        self.frame_index = 0;
        self.descriptors_dirty = true;
        Ok(())
    }

    pub(crate) fn update_fallback_texture_view(
        &mut self,
        device: &ash::Device,
        new_view: vk::ImageView,
    ) -> Result<()> {
        unsafe {
            let _ = device.wait_for_fences(&[self.fence], true, 15_000_000_000);
        }
        let old = self.fallback_texture_view;
        self.fallback_texture_view = new_view;
        for slot in &mut self.texture_views {
            if *slot == old {
                *slot = new_view;
            }
        }
        self.descriptors_dirty = true;
        Ok(())
    }

    pub(crate) fn release_scene_accel(
        &mut self,
        instance: &ash::Instance,
        device: &ash::Device,
        mem: &mut VulkanMemoryManager,
    ) -> u64 {
        let mut bytes = 0u64;
        if self.tlas_state.is_some()
            || !self.mesh_blas_cache.is_empty()
            || !self.texture_images.is_empty()
            || self.scratch_pool.is_some()
        {
            unsafe {
                let _ = device.device_wait_idle();
            }
        }
        let as_loader = ash::khr::acceleration_structure::Device::new(instance, device);
        if let Some(old) = self.tlas_state.take() {
            unsafe {
                as_loader.destroy_acceleration_structure(old.tlas, None);
                for b in [
                    old.tlas_buf,
                    old.vk_inst_buf,
                    old.rtx_inst_buf,
                    old.materials_buf,
                    old.mesh_tris_buf,
                ] {
                    bytes += b.size;
                    mem.free_buffer_immediate(device, b);
                }
            }
        }
        for (_, cb) in self.mesh_blas_cache.drain() {
            bytes += cb.blas_buf.size;
            unsafe {
                as_loader.destroy_acceleration_structure(cb.blas, None);
                mem.free_buffer_immediate(device, cb.blas_buf);
                if let Some(dynamic) = cb.dynamic {
                    bytes += dynamic.buffer_bytes();
                    dynamic.destroy(mem);
                }
            }
        }
        if let Some(sc) = self.scratch_pool.take() {
            bytes += sc.size;
            unsafe { mem.free_buffer_immediate(device, sc) };
        }
        for (_, tex) in self.texture_images.drain() {
            bytes += tex.size_bytes;
            unsafe { tex.free(device, mem) };
        }
        self.texture_views.fill(self.fallback_texture_view);
        if let Some(hdri) = &self.hdri_image {
            self.texture_views[RT_HDRI_TEXTURE_SLOT as usize] = hdri.view();
        }
        self.descriptors_dirty = true;
        self.reset_temporal_history();
        bytes
    }

    /// Uploads deduplicated PBR textures (into up to 1022 slots, `1..=1022`) and builds `ProdMatGpu` table.
    #[allow(clippy::too_many_arguments)]
    fn build_material_table(
        &mut self,
        instance: &ash::Instance,
        physical_device: vk::PhysicalDevice,
        device: &ash::Device,
        command_pool: vk::CommandPool,
        graphics_queue: vk::Queue,
        mem: &mut VulkanMemoryManager,
        ctx: &EngineContext,
    ) -> Result<(
        Vec<ProdMatGpu>,
        HashMap<String, (u32, bool)>,
        SceneParityDiagnostics,
    )> {
        let w = ctx.world.read();
        let mats = ctx.materials.read();

        let mut parity = SceneParityDiagnostics::default();
        let mut sampler_indices = HashMap::<MaterialSampler, u32>::new();
        self.sampler_descriptors.fill(self.texture_sampler);
        let mut texture_indices = HashMap::<(PathBuf, u8, bool), u32>::new();
        let mut active_texture_paths = HashSet::<(PathBuf, u8, bool)>::new();
        self.texture_views.fill(self.fallback_texture_view);
        if let Some(hdri) = &self.hdri_image {
            self.texture_views[RT_HDRI_TEXTURE_SLOT as usize] = hdri.view();
        }

        // Material 0 = neutral default fallback for entities with `material: None` or missing ID
        let mut gpu_mats = vec![ProdMatGpu {
            raw_base_met: [0.75, 0.75, 0.75, 0.0],
            raw_emiss_rough: [0.0, 0.0, 0.0, 0.5],
            f0_opacity: [0.04, 0.04, 0.04, 1.0],
            trans_ior_cut_ao: [0.0, 1.5, 0.5, 1.0],
            atten_sigma_thick: [0.0, 0.0, 0.0, 0.0],
            cc_emstr_aniso: [0.0, 0.1, 0.0, 0.0],
            tex_and_flags: [0, 0, 0, 1], // linear_factors = true
        }];
        let mut mat_lookup: HashMap<String, (u32, bool)> = HashMap::new();

        for ent in w.entities.values() {
            if !ent.active {
                continue;
            }
            let Some(ref mesh_id) = ent.mesh else {
                continue;
            };
            if mesh_id == "sky_dome" {
                continue;
            }
            parity.raster_material_entities += 1;
            let Some(mat_id) = ent.material.as_deref() else {
                parity.unassigned_material_entities += 1;
                continue;
            };
            let Some(material) = mats.get(mat_id) else {
                if !parity.missing_materials.iter().any(|m| m == mat_id) {
                    parity.missing_materials.push(mat_id.to_string());
                }
                continue;
            };
            parity.resolved_material_entities += 1;
            if mat_lookup.contains_key(mat_id) {
                continue;
            }

            let sem = CanonicalMaterialSemantic::from_material(material);
            let paths = [
                material.albedo_texture.as_deref(),
                material.normal_texture.as_deref(),
                material.metallic_roughness_texture.as_deref(),
                material.emissive_texture.as_deref(),
            ];
            let mut slot_tex = [0u32; 4];
            let mut sampler_bits = 0u32;
            for (map_slot, raw_path) in paths.into_iter().enumerate() {
                let Some(raw_path) = raw_path else { continue };
                parity.assigned_texture_maps += 1;
                let path = match resolve_material_texture_path(raw_path, None) {
                    Ok(p) => p,
                    Err(err) => {
                        let item = format!("{raw_path} ({err})");
                        if !parity.missing_texture_paths.contains(&item) {
                            parity.missing_texture_paths.push(item);
                        }
                        continue;
                    }
                };
                let cutoff = if map_slot == 0 {
                    alpha_coverage_cutoff(material)
                } else {
                    0
                };
                // WS09: Only color/emissive maps (`0 | 3`) may use hardware sRGB decode; normal & MR/ORM (`1 | 2`) are strictly UNORM linear data!
                let srgb = material.linear_color_factors && matches!(map_slot, 0 | 3);
                let key = (path.clone(), cutoff, srgb);
                let format = if srgb {
                    vk::Format::R8G8B8A8_SRGB
                } else {
                    vk::Format::R8G8B8A8_UNORM
                };
                active_texture_paths.insert(key.clone());
                let texture_index = if let Some(&idx) = texture_indices.get(&key) {
                    Some(idx)
                } else if texture_indices.len() + 1 >= RT_HDRI_TEXTURE_SLOT as usize {
                    parity.texture_descriptor_overflow += 1;
                    None
                } else {
                    let uploaded = if let Some(tex) = self.texture_images.get(&key) {
                        Some(tex.view())
                    } else {
                        match image::open(&path) {
                            Ok(img) => {
                                let rgba = img.to_rgba8();
                                let (tw, th) = rgba.dimensions();
                                let up = unsafe {
                                    if cutoff == 0 {
                                        create_rgba_texture_with_format(
                                            instance,
                                            physical_device,
                                            device,
                                            command_pool,
                                            graphics_queue,
                                            tw,
                                            th,
                                            rgba.as_raw(),
                                            format,
                                        )
                                        .map(
                                            |(im, dm, vw)| {
                                                RtTextureAllocation::Dedicated(im, dm, vw)
                                            },
                                        )
                                    } else {
                                        let mips = coverage_mips(rgba, cutoff, srgb);
                                        mem.create_sampled_mip_image(
                                            device,
                                            command_pool,
                                            graphics_queue,
                                            "rt_masked_albedo",
                                            [tw, th],
                                            format,
                                            &mips,
                                        )
                                        .map(RtTextureAllocation::Managed)
                                    }
                                };
                                match up {
                                    Ok(allocation) => {
                                        let vk_im = match &allocation {
                                            RtTextureAllocation::Dedicated(im, _, _) => *im,
                                            RtTextureAllocation::Managed(im) => im.image,
                                        };
                                        let size_bytes = unsafe {
                                            device.get_image_memory_requirements(vk_im).size
                                        };
                                        let tex = RtTextureImage {
                                            allocation,
                                            size_bytes,
                                        };
                                        let vw = tex.view();
                                        self.texture_images.insert(key.clone(), tex);
                                        Some(vw)
                                    }
                                    Err(err) => {
                                        let item = format!(
                                            "{} (GPU upload failed: {err})",
                                            path.display()
                                        );
                                        if !parity.missing_texture_paths.contains(&item) {
                                            parity.missing_texture_paths.push(item);
                                        }
                                        None
                                    }
                                }
                            }
                            Err(err) => {
                                let item = format!("{} (decode failed: {err})", path.display());
                                if !parity.missing_texture_paths.contains(&item) {
                                    parity.missing_texture_paths.push(item);
                                }
                                None
                            }
                        }
                    };
                    uploaded.map(|vw| {
                        let idx = texture_indices.len() as u32 + 1;
                        texture_indices.insert(key, idx);
                        self.texture_views[idx as usize] = vw;
                        idx
                    })
                };

                if let Some(idx) = texture_index {
                    slot_tex[map_slot] = idx;
                    parity.resolved_texture_maps += 1;
                    if let Some(state) = material.texture_samplers[map_slot] {
                        let s_idx = if let Some(&slot) = sampler_indices.get(&state) {
                            slot
                        } else if sampler_indices.len() + 1 >= RT_SAMPLER_DESCRIPTOR_COUNT as usize
                        {
                            parity.sampler_descriptor_overflow += 1;
                            0
                        } else {
                            let handle = if let Some(&h) = self.sampler_handles.get(&state) {
                                h
                            } else {
                                let info = super::material_sampler::sampler_info(state);
                                let h = unsafe { device.create_sampler(&info, None)? };
                                self.sampler_handles.insert(state, h);
                                h
                            };
                            let slot = (sampler_indices.len() + 1) as u32;
                            sampler_indices.insert(state, slot);
                            self.sampler_descriptors[slot as usize] = handle;
                            slot
                        };
                        sampler_bits |= (s_idx & 15) << (4 * map_slot);
                    }
                }
            }

            let blend_code: u32 = match material.blend_mode {
                MaterialBlendMode::Opaque => 0,
                MaterialBlendMode::Masked => 1,
                MaterialBlendMode::Translucent | MaterialBlendMode::Additive => 2,
            };
            let unlit =
                material.shading_model == engine_core::material::MaterialShadingModel::Unlit;
            let has_packed_orm = (sem.raster_tex_skip_flags & (1 << 4)) != 0;
            let thin_walled = material.pbr_ext.thickness <= 0.002
                && material.pbr_ext.attenuation_distance >= 999_999.0;
            let clearcoat = if material.shading_model
                == engine_core::material::MaterialShadingModel::ClearCoat
            {
                material.pbr_ext.clearcoat.max(0.85)
            } else {
                material.pbr_ext.clearcoat.clamp(0.0, 1.0)
            };
            let flags = u32::from(material.linear_color_factors)
                | (blend_code << 1)
                | (u32::from(material.double_sided) << 3)
                | (u32::from(unlit) << 4)
                | (u32::from(has_packed_orm) << 5)
                | (u32::from(thin_walled) << 6)
                | (((crate::physical_lighting::optical_abbe(&material.graph) * 100.0).round() as u32) << 8);

            let mat_idx = gpu_mats.len() as u32;
            let is_non_opaque = blend_code != 0 || sem.transmission > 0.05 || sem.opacity < 0.99;
            gpu_mats.push(ProdMatGpu {
                raw_base_met: [
                    material.base_color[0],
                    material.base_color[1],
                    material.base_color[2],
                    sem.metallic,
                ],
                raw_emiss_rough: [
                    material.emissive[0],
                    material.emissive[1],
                    material.emissive[2],
                    sem.effective_roughness,
                ],
                f0_opacity: [
                    sem.dielectric_f0[0],
                    sem.dielectric_f0[1],
                    sem.dielectric_f0[2],
                    sem.opacity,
                ],
                trans_ior_cut_ao: [
                    sem.transmission,
                    sem.ior,
                    sem.alpha_cutoff,
                    sem.ambient_occlusion,
                ],
                atten_sigma_thick: [
                    sem.attenuation_sigma[0],
                    sem.attenuation_sigma[1],
                    sem.attenuation_sigma[2],
                    sem.thickness,
                ],
                cc_emstr_aniso: [
                    clearcoat,
                    sem.clearcoat_roughness.max(0.05),
                    material.emissive_strength.max(0.0),
                    sem.anisotropy,
                ],
                tex_and_flags: [
                    (slot_tex[0] & 0xFFFF) | ((slot_tex[1] & 0xFFFF) << 16),
                    (slot_tex[2] & 0xFFFF) | ((slot_tex[3] & 0xFFFF) << 16),
                    sampler_bits,
                    flags,
                ],
            });
            mat_lookup.insert(mat_id.to_string(), (mat_idx, is_non_opaque));
        }

        // Evict textures no longer referenced by any active entity
        let stale: Vec<_> = self
            .texture_images
            .keys()
            .filter(|k| !active_texture_paths.contains(*k))
            .cloned()
            .collect();
        if !stale.is_empty() {
            unsafe { device.device_wait_idle()? };
            for k in stale {
                if let Some(tex) = self.texture_images.remove(&k) {
                    unsafe { tex.free(device, mem) };
                }
            }
        }

        parity.material_parity_100_percent = parity.unassigned_material_entities == 0
            && parity.raster_material_entities == parity.resolved_material_entities
            && parity.resolved_texture_maps == parity.assigned_texture_maps
            && parity.missing_texture_paths.is_empty()
            && parity.texture_descriptor_overflow == 0
            && parity.sampler_descriptor_overflow == 0;

        Ok((gpu_mats, mat_lookup, parity))
    }

    /// Builds and hardware-compacts missing per-mesh BLASes in `self.mesh_blas_cache` (`WS21`, `WS23`).
    #[allow(clippy::too_many_arguments)]
    fn build_and_compact_missing_blases(
        &mut self,
        as_loader: &ash::khr::acceleration_structure::Device,
        device: &ash::Device,
        command_pool: vk::CommandPool,
        graphics_queue: vk::Queue,
        mem: &mut VulkanMemoryManager,
        pending_meshes: Vec<(MeshBlasKey, Arc<MeshData>, bool)>,
        skinning: Option<&RtxSkinning<'_>>,
    ) -> Result<()> {
        if pending_meshes.is_empty() {
            return Ok(());
        }
        let t_start = Instant::now();
        struct UncompactedEntry {
            key: MeshBlasKey,
            pin: Option<Arc<MeshData>>,
            local_tris: Vec<MeshTriGpu>,
            vbuf: AllocatedBuffer,
            ibuf: AllocatedBuffer,
            uncompacted_buf: AllocatedBuffer,
            uncompacted_blas: vk::AccelerationStructureKHR,
            uncompacted_bytes: u64,
            tri_count: u32,
            max_vertex: u32,
        }

        let mut entries = Vec::with_capacity(pending_meshes.len());
        let mut max_scratch = 4096u64;

        for (key, mesh_arc, keep_pin) in pending_meshes {
            let vlen = mesh_arc.vertices.len();
            if vlen == 0 || mesh_arc.indices.len() < 3 {
                continue;
            }
            let mut local_tris = Vec::with_capacity(mesh_arc.indices.len() / 3);
            let mut clean_indices = Vec::with_capacity(mesh_arc.indices.len());
            for ti in mesh_arc.indices.chunks_exact(3) {
                let (i0, i1, i2) = (ti[0] as usize, ti[1] as usize, ti[2] as usize);
                if i0 >= vlen || i1 >= vlen || i2 >= vlen {
                    continue;
                }
                let v0 = &mesh_arc.vertices[i0];
                let v1 = &mesh_arc.vertices[i1];
                let v2 = &mesh_arc.vertices[i2];
                clean_indices.extend_from_slice(&[ti[0], ti[1], ti[2]]);
                local_tris.push(MeshTriGpu {
                    p0: [v0.position[0], v0.position[1], v0.position[2], v2.uv[0]],
                    p1: [v1.position[0], v1.position[1], v1.position[2], v2.uv[1]],
                    p2: [v2.position[0], v2.position[1], v2.position[2], 0.0],
                    n0: [v0.normal[0], v0.normal[1], v0.normal[2], 0.0],
                    n1: [v1.normal[0], v1.normal[1], v1.normal[2], 0.0],
                    n2: [v2.normal[0], v2.normal[1], v2.normal[2], 0.0],
                    uv01: [v0.uv[0], v0.uv[1], v1.uv[0], v1.uv[1]],
                    colors_rgba8: [
                        pack_rgba8_unorm(v0.color),
                        pack_rgba8_unorm(v1.color),
                        pack_rgba8_unorm(v2.color),
                        0,
                    ],
                });
            }
            if local_tris.is_empty() {
                continue;
            }
            let tri_count = local_tris.len() as u32;
            if key.dynamic {
                let skinning = skinning.context("Dynamic BLAS needs an active skinning source")?;
                let source = skinning
                    .source(&key.mesh_name, key.data_ptr)
                    .context("Dynamic BLAS source no longer matches its rest mesh")?;
                let vertices = source.buffer(skinning.slot);
                let vertex_address = unsafe { bda(device, vertices) };
                anyhow::ensure!(
                    vertex_address != 0,
                    "Dynamic skin vertex buffer has no device address"
                );
                if self.dynamic_gather.is_none() {
                    self.dynamic_gather =
                        Some(unsafe { dynamic_geometry::GatherPipeline::new(device)? });
                }
                let mut dynamic = unsafe {
                    dynamic_geometry::DynamicBlasGeometry::new(
                        device,
                        mem,
                        command_pool,
                        graphics_queue,
                        self.dynamic_gather.as_ref().unwrap(),
                        &clean_indices,
                        vlen as u32,
                    )?
                };
                let geometry = [dynamic.geometry(vertex_address)];
                let query = vk::AccelerationStructureBuildGeometryInfoKHR::default()
                    .ty(vk::AccelerationStructureTypeKHR::BOTTOM_LEVEL)
                    .flags(dynamic_geometry::DYNAMIC_BUILD_FLAGS)
                    .mode(vk::BuildAccelerationStructureModeKHR::BUILD)
                    .geometries(&geometry);
                let mut sizes = vk::AccelerationStructureBuildSizesInfoKHR::default();
                unsafe {
                    as_loader.get_acceleration_structure_build_sizes(
                        vk::AccelerationStructureBuildTypeKHR::DEVICE,
                        &query,
                        &[tri_count],
                        &mut sizes,
                    );
                }
                dynamic.scratch_bytes = sizes.build_scratch_size.max(sizes.update_scratch_size);
                let bytes = sizes.acceleration_structure_size.max(256);
                let blas_buf = match unsafe {
                    mem.create_device_local_empty_buffer(
                        device,
                        "rtx_dynamic_blas",
                        bytes,
                        vk::BufferUsageFlags::ACCELERATION_STRUCTURE_STORAGE_KHR
                            | vk::BufferUsageFlags::SHADER_DEVICE_ADDRESS,
                    )
                } {
                    Ok(buffer) => buffer,
                    Err(error) => {
                        unsafe { dynamic.destroy(mem) };
                        return Err(error);
                    }
                };
                let blas = match unsafe {
                    as_loader.create_acceleration_structure(
                        &vk::AccelerationStructureCreateInfoKHR::default()
                            .buffer(blas_buf.buffer)
                            .size(bytes)
                            .ty(vk::AccelerationStructureTypeKHR::BOTTOM_LEVEL),
                        None,
                    )
                } {
                    Ok(blas) => blas,
                    Err(error) => {
                        unsafe {
                            mem.free_buffer_immediate(device, blas_buf);
                            dynamic.destroy(mem);
                        }
                        return Err(error.into());
                    }
                };
                let blas_addr = unsafe {
                    as_loader.get_acceleration_structure_device_address(
                        &vk::AccelerationStructureDeviceAddressInfoKHR::default()
                            .acceleration_structure(blas),
                    )
                };
                self.mesh_blas_cache.insert(
                    key,
                    CachedMeshBlas {
                        blas,
                        blas_buf,
                        blas_addr,
                        uncompacted_bytes: bytes,
                        compacted_bytes: bytes,
                        local_tris,
                        tri_count,
                        _pin: Some(mesh_arc),
                        dynamic: Some(dynamic),
                    },
                );
                continue;
            }
            let positions: Vec<[f32; 3]> = mesh_arc.vertices.iter().map(|v| v.position).collect();
            let max_vertex = (positions.len() - 1) as u32;

            let build_usage = vk::BufferUsageFlags::ACCELERATION_STRUCTURE_BUILD_INPUT_READ_ONLY_KHR
                | vk::BufferUsageFlags::SHADER_DEVICE_ADDRESS;
            let vbuf = unsafe {
                mem.create_device_local_buffer(
                    device,
                    command_pool,
                    graphics_queue,
                    "blas_tmp_vb",
                    bytemuck::cast_slice(&positions),
                    build_usage,
                )?
            };
            let ibuf = unsafe {
                mem.create_device_local_buffer(
                    device,
                    command_pool,
                    graphics_queue,
                    "blas_tmp_ib",
                    bytemuck::cast_slice(&clean_indices),
                    build_usage,
                )?
            };
            let vaddr = unsafe { bda(device, vbuf.buffer) };
            let iaddr = unsafe { bda(device, ibuf.buffer) };

            let triangles = vk::AccelerationStructureGeometryTrianglesDataKHR::default()
                .vertex_format(vk::Format::R32G32B32_SFLOAT)
                .vertex_data(vk::DeviceOrHostAddressConstKHR {
                    device_address: vaddr,
                })
                .vertex_stride(12)
                .max_vertex(max_vertex)
                .index_type(vk::IndexType::UINT32)
                .index_data(vk::DeviceOrHostAddressConstKHR {
                    device_address: iaddr,
                });
            let geom = [vk::AccelerationStructureGeometryKHR::default()
                .geometry_type(vk::GeometryTypeKHR::TRIANGLES)
                .flags(vk::GeometryFlagsKHR::NO_DUPLICATE_ANY_HIT_INVOCATION)
                .geometry(vk::AccelerationStructureGeometryDataKHR { triangles })];
            let build_q = vk::AccelerationStructureBuildGeometryInfoKHR::default()
                .ty(vk::AccelerationStructureTypeKHR::BOTTOM_LEVEL)
                .flags(
                    vk::BuildAccelerationStructureFlagsKHR::PREFER_FAST_TRACE
                        | vk::BuildAccelerationStructureFlagsKHR::ALLOW_COMPACTION,
                )
                .mode(vk::BuildAccelerationStructureModeKHR::BUILD)
                .geometries(&geom);
            let mut sz = vk::AccelerationStructureBuildSizesInfoKHR::default();
            unsafe {
                as_loader.get_acceleration_structure_build_sizes(
                    vk::AccelerationStructureBuildTypeKHR::DEVICE,
                    &build_q,
                    &[tri_count],
                    &mut sz,
                );
            }
            max_scratch = max_scratch.max(sz.build_scratch_size);
            let uncompacted_bytes = sz.acceleration_structure_size.max(256);
            let uncompacted_buf = unsafe {
                mem.create_device_local_empty_buffer(
                    device,
                    "blas_uncompacted",
                    uncompacted_bytes,
                    vk::BufferUsageFlags::ACCELERATION_STRUCTURE_STORAGE_KHR
                        | vk::BufferUsageFlags::SHADER_DEVICE_ADDRESS,
                )?
            };
            let uncompacted_blas = unsafe {
                as_loader.create_acceleration_structure(
                    &vk::AccelerationStructureCreateInfoKHR::default()
                        .buffer(uncompacted_buf.buffer)
                        .size(uncompacted_bytes)
                        .ty(vk::AccelerationStructureTypeKHR::BOTTOM_LEVEL),
                    None,
                )?
            };
            entries.push(UncompactedEntry {
                key,
                pin: if keep_pin { Some(mesh_arc) } else { None },
                local_tris,
                vbuf,
                ibuf,
                uncompacted_buf,
                uncompacted_blas,
                uncompacted_bytes,
                tri_count,
                max_vertex,
            });
        }

        if entries.is_empty() {
            return Ok(());
        }

        let scratch_addr = self.ensure_scratch_pool(device, mem, max_scratch)?;
        let count_u32 = entries.len() as u32;
        let compact_qp = unsafe {
            device.create_query_pool(
                &vk::QueryPoolCreateInfo::default()
                    .query_type(vk::QueryType::ACCELERATION_STRUCTURE_COMPACTED_SIZE_KHR)
                    .query_count(count_u32),
                None,
            )?
        };

        // Phase 1: Build uncompacted BLASes sequentially reusing pooled `scratch_pool` with strict WAW/RAW barriers,
        // and write compacted byte sizes into `compact_qp`.
        unsafe {
            device.reset_fences(&[self.fence])?;
            device.reset_command_buffer(self.cmd, vk::CommandBufferResetFlags::empty())?;
            device.begin_command_buffer(
                self.cmd,
                &vk::CommandBufferBeginInfo::default()
                    .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
            )?;
            device.cmd_reset_query_pool(self.cmd, compact_qp, 0, count_u32);

            let as_barrier = [vk::MemoryBarrier::default()
                .src_access_mask(vk::AccessFlags::ACCELERATION_STRUCTURE_WRITE_KHR)
                .dst_access_mask(
                    vk::AccessFlags::ACCELERATION_STRUCTURE_READ_KHR
                        | vk::AccessFlags::ACCELERATION_STRUCTURE_WRITE_KHR,
                )];

            for (i, e) in entries.iter().enumerate() {
                let vaddr = bda(device, e.vbuf.buffer);
                let iaddr = bda(device, e.ibuf.buffer);
                let triangles = vk::AccelerationStructureGeometryTrianglesDataKHR::default()
                    .vertex_format(vk::Format::R32G32B32_SFLOAT)
                    .vertex_data(vk::DeviceOrHostAddressConstKHR {
                        device_address: vaddr,
                    })
                    .vertex_stride(12)
                    .max_vertex(e.max_vertex)
                    .index_type(vk::IndexType::UINT32)
                    .index_data(vk::DeviceOrHostAddressConstKHR {
                        device_address: iaddr,
                    });
                let geom = [vk::AccelerationStructureGeometryKHR::default()
                    .geometry_type(vk::GeometryTypeKHR::TRIANGLES)
                    .flags(vk::GeometryFlagsKHR::NO_DUPLICATE_ANY_HIT_INVOCATION)
                    .geometry(vk::AccelerationStructureGeometryDataKHR { triangles })];
                let bi = [vk::AccelerationStructureBuildGeometryInfoKHR::default()
                    .ty(vk::AccelerationStructureTypeKHR::BOTTOM_LEVEL)
                    .flags(
                        vk::BuildAccelerationStructureFlagsKHR::PREFER_FAST_TRACE
                            | vk::BuildAccelerationStructureFlagsKHR::ALLOW_COMPACTION,
                    )
                    .mode(vk::BuildAccelerationStructureModeKHR::BUILD)
                    .dst_acceleration_structure(e.uncompacted_blas)
                    .geometries(&geom)
                    .scratch_data(vk::DeviceOrHostAddressKHR {
                        device_address: scratch_addr,
                    })];
                let br = [vk::AccelerationStructureBuildRangeInfoKHR::default()
                    .primitive_count(e.tri_count)];
                as_loader.cmd_build_acceleration_structures(self.cmd, &bi, &[&br]);
                device.cmd_pipeline_barrier(
                    self.cmd,
                    vk::PipelineStageFlags::ACCELERATION_STRUCTURE_BUILD_KHR,
                    vk::PipelineStageFlags::ACCELERATION_STRUCTURE_BUILD_KHR,
                    vk::DependencyFlags::empty(),
                    &as_barrier,
                    &[],
                    &[],
                );
                as_loader.cmd_write_acceleration_structures_properties(
                    self.cmd,
                    &[e.uncompacted_blas],
                    vk::QueryType::ACCELERATION_STRUCTURE_COMPACTED_SIZE_KHR,
                    compact_qp,
                    i as u32,
                );
            }

            device.end_command_buffer(self.cmd)?;
            device.queue_submit(
                graphics_queue,
                &[vk::SubmitInfo::default().command_buffers(&[self.cmd])],
                self.fence,
            )?;
            device.wait_for_fences(&[self.fence], true, 15_000_000_000)?;
        }

        let mut compacted_sizes = vec![0u64; entries.len()];
        unsafe {
            device.get_query_pool_results(
                compact_qp,
                0,
                &mut compacted_sizes,
                vk::QueryResultFlags::TYPE_64 | vk::QueryResultFlags::WAIT,
            )?;
            device.destroy_query_pool(compact_qp, None);
        }

        // Phase 2: Allocate exact compacted BLAS buffers, record hardware COMPACT copies, and free BOTH
        // temporary build VB/IB AND uncompacted BLAS allocations!
        let mut compacted_targets = Vec::with_capacity(entries.len());
        for (e, &csz) in entries.iter().zip(&compacted_sizes) {
            let final_sz = if csz > 0 {
                csz.max(256)
            } else {
                e.uncompacted_bytes
            };
            let cbuf = unsafe {
                mem.create_device_local_empty_buffer(
                    device,
                    "prod_blas_compacted",
                    final_sz,
                    vk::BufferUsageFlags::ACCELERATION_STRUCTURE_STORAGE_KHR
                        | vk::BufferUsageFlags::SHADER_DEVICE_ADDRESS,
                )?
            };
            let cblas = unsafe {
                as_loader.create_acceleration_structure(
                    &vk::AccelerationStructureCreateInfoKHR::default()
                        .buffer(cbuf.buffer)
                        .size(final_sz)
                        .ty(vk::AccelerationStructureTypeKHR::BOTTOM_LEVEL),
                    None,
                )?
            };
            compacted_targets.push((cblas, cbuf, final_sz));
        }

        unsafe {
            device.reset_fences(&[self.fence])?;
            device.reset_command_buffer(self.cmd, vk::CommandBufferResetFlags::empty())?;
            device.begin_command_buffer(
                self.cmd,
                &vk::CommandBufferBeginInfo::default()
                    .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
            )?;
            for (e, (cblas, _, _)) in entries.iter().zip(&compacted_targets) {
                as_loader.cmd_copy_acceleration_structure(
                    self.cmd,
                    &vk::CopyAccelerationStructureInfoKHR::default()
                        .src(e.uncompacted_blas)
                        .dst(*cblas)
                        .mode(vk::CopyAccelerationStructureModeKHR::COMPACT),
                );
            }
            let done_b = [vk::MemoryBarrier::default()
                .src_access_mask(vk::AccessFlags::ACCELERATION_STRUCTURE_WRITE_KHR)
                .dst_access_mask(vk::AccessFlags::ACCELERATION_STRUCTURE_READ_KHR)];
            device.cmd_pipeline_barrier(
                self.cmd,
                vk::PipelineStageFlags::ACCELERATION_STRUCTURE_BUILD_KHR,
                vk::PipelineStageFlags::ACCELERATION_STRUCTURE_BUILD_KHR,
                vk::DependencyFlags::empty(),
                &done_b,
                &[],
                &[],
            );
            device.end_command_buffer(self.cmd)?;
            device.queue_submit(
                graphics_queue,
                &[vk::SubmitInfo::default().command_buffers(&[self.cmd])],
                self.fence,
            )?;
            device.wait_for_fences(&[self.fence], true, 15_000_000_000)?;
        }

        for (e, (cblas, cbuf, final_sz)) in entries.into_iter().zip(compacted_targets) {
            let blas_addr = unsafe {
                as_loader.get_acceleration_structure_device_address(
                    &vk::AccelerationStructureDeviceAddressInfoKHR::default()
                        .acceleration_structure(cblas),
                )
            };
            unsafe {
                as_loader.destroy_acceleration_structure(e.uncompacted_blas, None);
                mem.free_buffer_immediate(device, e.uncompacted_buf);
                mem.free_buffer_immediate(device, e.vbuf);
                mem.free_buffer_immediate(device, e.ibuf);
            }
            self.mesh_blas_cache.insert(
                e.key,
                CachedMeshBlas {
                    blas: cblas,
                    blas_buf: cbuf,
                    blas_addr,
                    uncompacted_bytes: e.uncompacted_bytes,
                    compacted_bytes: final_sz,
                    local_tris: e.local_tris,
                    tri_count: e.tri_count,
                    _pin: e.pin,
                    dynamic: None,
                },
            );
        }

        self.last_blas_build_cpu_ms = t_start.elapsed().as_secs_f64() * 1000.0;
        Ok(())
    }

    /// 4-Tier Incremental Scene & Acceleration Structure Synchronizer (`WS21`â€“`WS24`).
    /// Returns `(tier_label, blas_built_this_frame, tlas_scheduled_this_frame)`.
    #[allow(clippy::too_many_arguments)]
    fn sync_scene_incremental(
        &mut self,
        instance: &ash::Instance,
        physical_device: vk::PhysicalDevice,
        device: &ash::Device,
        command_pool: vk::CommandPool,
        graphics_queue: vk::Queue,
        mem: &mut VulkanMemoryManager,
        ctx: &EngineContext,
        force_tlas_refit: bool,
        skinning: Option<&RtxSkinning<'_>>,
    ) -> Result<(&'static str, bool, bool)> {
        let mut sigs = Self::compute_decoupled_signatures(ctx);
        sigs.dynamic_sig = skinning.map_or(0, RtxSkinning::signature);
        let as_loader = ash::khr::acceleration_structure::Device::new(instance, device);

        // If `world.instance_id()` changed (full scene replacement!), evict unused BLASes from the previous scene
        // so multi-scene benchmarks/soak tests never accumulate stale scene BLASes.
        if let Some(ref prev) = self.tlas_state {
            if prev.sigs.world_instance_id != sigs.world_instance_id {
                self.release_scene_accel(instance, device, mem);
            }
        }

        // TIER 0 / TIER 1: Steady-state (Camera / Lights / RenderSettings only)
        if !force_tlas_refit {
            if let Some(ref mut state) = self.tlas_state {
                if state.sigs == sigs {
                    return Ok(("Tier0_SteadyState", false, state.need_gpu_tlas_build));
                }
            }
        }

        // TIER 2: Material / Texture-only edit (same entity transforms & meshes, same opacity class -> 0 BLAS, 0 TLAS!)
        let can_do_tier2 = !force_tlas_refit
            && self.tlas_state.as_ref().is_some_and(|st| {
                st.sigs.world_instance_id == sigs.world_instance_id
                    && st.sigs.instances_sig == sigs.instances_sig
                    && st.sigs.opacity_class_sig == sigs.opacity_class_sig
                    && st.sigs.dynamic_sig == sigs.dynamic_sig
                    && st.sigs.materials_sig != sigs.materials_sig
            });
        if can_do_tier2 {
            let (gpu_mats, _lookup, mat_parity) = self.build_material_table(
                instance,
                physical_device,
                device,
                command_pool,
                graphics_queue,
                mem,
                ctx,
            )?;
            let new_mat_buf = unsafe {
                mem.create_device_local_buffer(
                    device,
                    command_pool,
                    graphics_queue,
                    "prod_mats_dev",
                    bytemuck::cast_slice(&gpu_mats),
                    vk::BufferUsageFlags::STORAGE_BUFFER,
                )?
            };
            if let Some(ref mut st) = self.tlas_state {
                let old_mat = std::mem::replace(&mut st.materials_buf, new_mat_buf);
                unsafe {
                    device.device_wait_idle()?;
                    mem.free_buffer_immediate(device, old_mat);
                }
                st.sigs = sigs;
                st.parity.raster_material_entities = mat_parity.raster_material_entities;
                st.parity.unassigned_material_entities = mat_parity.unassigned_material_entities;
                st.parity.resolved_material_entities = mat_parity.resolved_material_entities;
                st.parity.missing_materials = mat_parity.missing_materials;
                st.parity.assigned_texture_maps = mat_parity.assigned_texture_maps;
                st.parity.resolved_texture_maps = mat_parity.resolved_texture_maps;
                st.parity.missing_texture_paths = mat_parity.missing_texture_paths;
                st.parity.texture_descriptor_overflow = mat_parity.texture_descriptor_overflow;
                st.parity.sampler_descriptor_overflow = mat_parity.sampler_descriptor_overflow;
                st.parity.material_parity_100_percent = mat_parity.material_parity_100_percent;
            }
            self.descriptors_dirty = true;
            return Ok(("Tier2_MaterialOnly", false, false));
        }

        // TIER 3 (TLAS-only) or TIER 4 (Shared BLAS build + compaction for new meshes):
        let (gpu_mats, mat_lookup, mut parity) = self.build_material_table(
            instance,
            physical_device,
            device,
            command_pool,
            graphics_queue,
            mem,
            ctx,
        )?;

        struct PendingEntity {
            eid: EntityId,
            mesh_key: MeshBlasKey,
            model: Mat4,
            mat_idx: u32,
            is_non_opaque: bool,
            pat: u32,
        }

        let mut pending_entities = Vec::new();
        let mut pending_new_meshes: Vec<(MeshBlasKey, Arc<MeshData>, bool)> = Vec::new();
        let mut queued_new_keys = HashSet::<MeshBlasKey>::new();
        let mut mesh_ref_counts = HashMap::<MeshBlasKey, u32>::new();
        let mut resolved_registry_names = HashSet::<String>::new();

        {
            let w = ctx.world.read();
            let reg = ctx.asset_registry.read();
            let mut fallback_cache: HashMap<&'static str, Arc<MeshData>> = HashMap::new();

            for (&eid, ent) in &w.entities {
                if !ent.active {
                    continue;
                }
                let Some(ref mesh_id) = ent.mesh else {
                    continue;
                };
                if mesh_id == "sky_dome" {
                    continue;
                }
                parity.raster_active_mesh_entities += 1;

                let (mesh_arc, is_registry) = if let Some(arc_m) = reg.peek_mesh_by_name(mesh_id) {
                    resolved_registry_names.insert(mesh_id.clone());
                    (arc_m, true)
                } else if mesh_id == "cube" {
                    (
                        Arc::clone(
                            fallback_cache
                                .entry("cube")
                                .or_insert_with(|| Arc::new(MeshData::cube(1.0))),
                        ),
                        false,
                    )
                } else if mesh_id == "sphere" {
                    (
                        Arc::clone(
                            fallback_cache
                                .entry("sphere")
                                .or_insert_with(|| Arc::new(MeshData::sphere(0.5, 24, 36))),
                        ),
                        false,
                    )
                } else if mesh_id == "plane" {
                    (
                        Arc::clone(
                            fallback_cache
                                .entry("plane")
                                .or_insert_with(|| Arc::new(MeshData::plane(1.0, 1.0, 1))),
                        ),
                        false,
                    )
                } else {
                    if !parity.missing_meshes_in_registry.contains(mesh_id) {
                        parity.missing_meshes_in_registry.push(mesh_id.clone());
                    }
                    continue;
                };

                if mesh_arc.vertices.is_empty() || mesh_arc.indices.len() < 3 {
                    continue;
                }
                let has_any_valid_tri = mesh_arc.indices.chunks_exact(3).any(|tri| {
                    tri.iter()
                        .all(|&ix| (ix as usize) < mesh_arc.vertices.len())
                });
                if !has_any_valid_tri {
                    continue;
                }

                let key = MeshBlasKey {
                    mesh_name: mesh_id.clone(),
                    data_ptr: if is_registry {
                        Arc::as_ptr(&mesh_arc) as usize
                    } else {
                        0
                    },
                    vertex_len: mesh_arc.vertices.len(),
                    index_len: mesh_arc.indices.len(),
                    dynamic: is_registry
                        && skinning.is_some_and(|skin| {
                            skin.source(mesh_id, Arc::as_ptr(&mesh_arc) as usize)
                                .is_some()
                        }),
                };
                if self.mesh_blas_cache.contains_key(&key) {
                    self.blas_cache_hits_total += 1;
                } else {
                    self.blas_cache_misses_total += 1;
                    if queued_new_keys.insert(key.clone()) {
                        pending_new_meshes.push((key.clone(), mesh_arc, is_registry));
                    }
                }
                *mesh_ref_counts.entry(key.clone()).or_insert(0) += 1;

                let (mat_idx, is_non_opaque) = ent
                    .material
                    .as_deref()
                    .and_then(|mid| mat_lookup.get(mid).copied())
                    .unwrap_or((0, false));
                let (live_world, hier_active) = live_hierarchical_world_matrix(&w, eid);
                if !hier_active {
                    continue;
                }
                pending_entities.push(PendingEntity {
                    eid,
                    mesh_key: key,
                    model: live_world,
                    mat_idx,
                    is_non_opaque,
                    pat: material_pattern_id(ent.material.as_deref()),
                });
            }
        }

        // Fallback dummy triangle if world has 0 mesh entities so Vulkan descriptors & TLAS stay valid
        if pending_entities.is_empty() {
            let dummy_arc = Arc::new(MeshData::plane(0.001, 0.001, 1));
            let key = MeshBlasKey {
                mesh_name: "__empty_world_dummy__".to_string(),
                data_ptr: 0,
                vertex_len: dummy_arc.vertices.len(),
                index_len: dummy_arc.indices.len(),
                dynamic: false,
            };
            if !self.mesh_blas_cache.contains_key(&key) {
                pending_new_meshes.push((key.clone(), dummy_arc, false));
            }
            pending_entities.push(PendingEntity {
                eid: EntityId::nil(),
                mesh_key: key,
                model: Mat4::from_translation(Vec3::new(0.0, -9999.0, 0.0)),
                mat_idx: 0,
                is_non_opaque: false,
                pat: 0,
            });
        }

        let built_new_blas = !pending_new_meshes.is_empty();
        if built_new_blas {
            self.build_and_compact_missing_blases(
                &as_loader,
                device,
                command_pool,
                graphics_queue,
                mem,
                pending_new_meshes,
                skinning,
            )?;
        }

        // Check whether existing `mesh_tris_buf` arena already covers all referenced `MeshBlasKey`s!
        let can_reuse_mesh_tris_arena = !built_new_blas
            && self.tlas_state.as_ref().is_some_and(|st| {
                mesh_ref_counts
                    .keys()
                    .all(|k| st.active_mesh_offsets.contains_key(k))
            });

        let (mut active_mesh_offsets, mesh_tris_buf, unique_tri_count) =
            if can_reuse_mesh_tris_arena {
                let prev = self.tlas_state.take().unwrap();
                let offsets = prev.active_mesh_offsets;
                let utris = prev.unique_tri_count;
                let mt_buf = prev.mesh_tris_buf;
                unsafe {
                    device.device_wait_idle()?;
                    as_loader.destroy_acceleration_structure(prev.tlas, None);
                    for b in [
                        prev.tlas_buf,
                        prev.vk_inst_buf,
                        prev.rtx_inst_buf,
                        prev.materials_buf,
                    ] {
                        mem.free_buffer_immediate(device, b);
                    }
                }
                (offsets, mt_buf, utris)
            } else {
                if let Some(prev) = self.tlas_state.take() {
                    unsafe {
                        device.device_wait_idle()?;
                        as_loader.destroy_acceleration_structure(prev.tlas, None);
                        for b in [
                            prev.tlas_buf,
                            prev.vk_inst_buf,
                            prev.rtx_inst_buf,
                            prev.materials_buf,
                            prev.mesh_tris_buf,
                        ] {
                            mem.free_buffer_immediate(device, b);
                        }
                    }
                }
                let mut offsets = HashMap::new();
                let mut packed_tris: Vec<MeshTriGpu> = Vec::new();
                let mut ordered_keys: Vec<MeshBlasKey> = mesh_ref_counts.keys().cloned().collect();
                if ordered_keys.is_empty() {
                    ordered_keys.extend(self.mesh_blas_cache.keys().take(1).cloned());
                }
                ordered_keys.sort_by(|a, b| {
                    a.mesh_name
                        .cmp(&b.mesh_name)
                        .then(a.data_ptr.cmp(&b.data_ptr))
                });
                for k in ordered_keys {
                    if let Some(cb) = self.mesh_blas_cache.get(&k) {
                        let off = packed_tris.len() as u32;
                        offsets.insert(k, off);
                        packed_tris.extend_from_slice(&cb.local_tris);
                    }
                }
                if packed_tris.is_empty() {
                    packed_tris.push(MeshTriGpu::zeroed());
                }
                let utris = packed_tris.len() as u32;
                let mt_buf = unsafe {
                    mem.create_device_local_buffer(
                        device,
                        command_pool,
                        graphics_queue,
                        "prod_mesh_tris_arena",
                        bytemuck::cast_slice(&packed_tris),
                        vk::BufferUsageFlags::STORAGE_BUFFER,
                    )?
                };
                (offsets, mt_buf, utris)
            };

        // The previous TLAS is now retired; dynamic meshes no longer referenced can be released.
        active_mesh_offsets.retain(|key, _| !key.dynamic || mesh_ref_counts.contains_key(key));
        for (_, cached) in self
            .mesh_blas_cache
            .extract_if(|key, _| key.dynamic && !mesh_ref_counts.contains_key(key))
        {
            unsafe {
                as_loader.destroy_acceleration_structure(cached.blas, None);
                mem.free_buffer_immediate(device, cached.blas_buf);
                if let Some(dynamic) = cached.dynamic {
                    dynamic.destroy(mem);
                }
            }
        }

        // Build `VkAccelerationStructureInstanceKHR` + `RtxInstanceGpu` arrays
        let mut vk_instances = Vec::with_capacity(pending_entities.len());
        let mut rtx_instances = Vec::with_capacity(pending_entities.len());
        let mut instanced_tri_count = 0u32;
        let mut extracted_real_entities = 0u32;

        for pe in &pending_entities {
            let Some(cb) = self.mesh_blas_cache.get(&pe.mesh_key) else {
                continue;
            };
            let Some(&tri_offset) = active_mesh_offsets.get(&pe.mesh_key) else {
                continue;
            };
            if pe.mesh_key.mesh_name != "__empty_world_dummy__" {
                extracted_real_entities += 1;
                instanced_tri_count = instanced_tri_count.saturating_add(cb.tri_count);
            }

            let c = pe.model.to_cols_array_2d();
            let transform = vk::TransformMatrixKHR {
                matrix: [
                    c[0][0], c[1][0], c[2][0], c[3][0], c[0][1], c[1][1], c[2][1], c[3][1],
                    c[0][2], c[1][2], c[2][2], c[3][2],
                ],
            };
            let lin3 = Mat3::from_mat4(pe.model);
            let det = lin3.determinant();
            let nmat = if det.abs() > 1e-12 {
                lin3.inverse().transpose()
            } else {
                Mat3::IDENTITY
            };
            let nc = nmat.to_cols_array_2d();

            let inst_flags = if pe.is_non_opaque {
                vk::GeometryInstanceFlagsKHR::TRIANGLE_FACING_CULL_DISABLE
                    | vk::GeometryInstanceFlagsKHR::FORCE_NO_OPAQUE
            } else {
                vk::GeometryInstanceFlagsKHR::TRIANGLE_FACING_CULL_DISABLE
                    | vk::GeometryInstanceFlagsKHR::FORCE_OPAQUE
            };
            let custom_idx = (rtx_instances.len() as u32).min(0x00FF_FFFF);
            vk_instances.push(vk::AccelerationStructureInstanceKHR {
                transform,
                instance_custom_index_and_mask: vk::Packed24_8::new(custom_idx, 0xFF),
                instance_shader_binding_table_record_offset_and_flags: vk::Packed24_8::new(
                    0,
                    inst_flags.as_raw() as u8,
                ),
                acceleration_structure_reference: vk::AccelerationStructureReferenceKHR {
                    device_handle: cb.blas_addr,
                },
            });
            rtx_instances.push(RtxInstanceGpu {
                normal_col0: [nc[0][0], nc[0][1], nc[0][2], 0.0],
                normal_col1: [nc[1][0], nc[1][1], nc[1][2], 0.0],
                normal_col2: [nc[2][0], nc[2][1], nc[2][2], 0.0],
                meta: [
                    tri_offset,
                    pe.mat_idx,
                    stable_svgf_entity_id(pe.eid),
                    pe.pat,
                ],
            });
        }

        let inst_count = vk_instances.len() as u32;
        let vk_inst_bytes = unsafe {
            std::slice::from_raw_parts(
                vk_instances.as_ptr() as *const u8,
                vk_instances.len() * std::mem::size_of::<vk::AccelerationStructureInstanceKHR>(),
            )
        };
        let vk_inst_buf = unsafe {
            mem.create_device_local_buffer(
                device,
                command_pool,
                graphics_queue,
                "prod_tlas_vk_inst",
                vk_inst_bytes,
                vk::BufferUsageFlags::ACCELERATION_STRUCTURE_BUILD_INPUT_READ_ONLY_KHR
                    | vk::BufferUsageFlags::SHADER_DEVICE_ADDRESS,
            )?
        };
        let rtx_inst_buf = unsafe {
            mem.create_device_local_buffer(
                device,
                command_pool,
                graphics_queue,
                "prod_rtx_inst_meta",
                bytemuck::cast_slice(&rtx_instances),
                vk::BufferUsageFlags::STORAGE_BUFFER,
            )?
        };
        let materials_buf = unsafe {
            mem.create_device_local_buffer(
                device,
                command_pool,
                graphics_queue,
                "prod_mats_dev",
                bytemuck::cast_slice(&gpu_mats),
                vk::BufferUsageFlags::STORAGE_BUFFER,
            )?
        };

        let iaddr = unsafe { bda(device, vk_inst_buf.buffer) };
        let tlas_geom = [vk::AccelerationStructureGeometryKHR::default()
            .geometry_type(vk::GeometryTypeKHR::INSTANCES)
            .flags(vk::GeometryFlagsKHR::empty())
            .geometry(vk::AccelerationStructureGeometryDataKHR {
                instances: vk::AccelerationStructureGeometryInstancesDataKHR::default()
                    .array_of_pointers(false)
                    .data(vk::DeviceOrHostAddressConstKHR {
                        device_address: iaddr,
                    }),
            })];
        let dynamic_tlas = active_mesh_offsets.keys().any(|key| key.dynamic);
        let tlas_flags = tlas_build_flags(dynamic_tlas);
        let tlas_q = vk::AccelerationStructureBuildGeometryInfoKHR::default()
            .ty(vk::AccelerationStructureTypeKHR::TOP_LEVEL)
            .flags(tlas_flags)
            .mode(vk::BuildAccelerationStructureModeKHR::BUILD)
            .geometries(&tlas_geom);
        let mut tlas_sz = vk::AccelerationStructureBuildSizesInfoKHR::default();
        unsafe {
            as_loader.get_acceleration_structure_build_sizes(
                vk::AccelerationStructureBuildTypeKHR::DEVICE,
                &tlas_q,
                &[inst_count],
                &mut tlas_sz,
            );
        }
        let _ = self.ensure_scratch_pool(
            device,
            mem,
            tlas_sz.build_scratch_size.max(tlas_sz.update_scratch_size),
        )?;
        let tlas_buf = unsafe {
            mem.create_device_local_empty_buffer(
                device,
                "prod_tlas",
                tlas_sz.acceleration_structure_size.max(256),
                vk::BufferUsageFlags::ACCELERATION_STRUCTURE_STORAGE_KHR
                    | vk::BufferUsageFlags::SHADER_DEVICE_ADDRESS,
            )?
        };
        let tlas = unsafe {
            as_loader.create_acceleration_structure(
                &vk::AccelerationStructureCreateInfoKHR::default()
                    .buffer(tlas_buf.buffer)
                    .size(tlas_sz.acceleration_structure_size.max(256))
                    .ty(vk::AccelerationStructureTypeKHR::TOP_LEVEL),
                None,
            )?
        };

        parity.rtx_extracted_entities = extracted_real_entities;
        parity.unique_meshes_resolved_from_registry = resolved_registry_names.len() as u32;
        parity.parity_100_percent = parity.missing_meshes_in_registry.is_empty()
            && extracted_real_entities == parity.raster_active_mesh_entities;

        let shared_mesh_count = mesh_ref_counts.values().filter(|&&c| c >= 2).count() as u32;
        let is_full_scene_switch = self.frame_index == 0 || built_new_blas;
        if is_full_scene_switch {
            self.frame_index = 0;
        }

        self.tlas_state = Some(PersistentTlasState {
            sigs,
            active_mesh_offsets,
            unique_tri_count,
            instanced_tri_count,
            ent_count: extracted_real_entities,
            shared_mesh_count,
            parity,
            tlas,
            tlas_buf,
            vk_inst_buf,
            rtx_inst_buf,
            materials_buf,
            mesh_tris_buf,
            need_gpu_tlas_build: true,
            dynamic_tlas,
            tlas_scratch_bytes: tlas_sz.build_scratch_size.max(tlas_sz.update_scratch_size),
        });
        self.descriptors_dirty = true;

        let tier_label = if built_new_blas {
            "Tier4_SharedBlasBuild"
        } else {
            "Tier3_TlasOnlyUpdate"
        };
        Ok((tier_label, built_new_blas, true))
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn render_frame_device_local(
        &mut self,
        instance: &ash::Instance,
        physical_device: vk::PhysicalDevice,
        device: &ash::Device,
        graphics_queue: vk::Queue,
        command_pool: vk::CommandPool,
        mem: &mut VulkanMemoryManager,
        timestamp_period_ns: f32,
        ctx: &EngineContext,
        camera: &Camera,
        settings: &RenderSettings,
        width: u32,
        height: u32,
        budget: RayBudgetPreset,
        temporal_enabled: bool,
        force_tlas_refit: bool,
        save_png_path: Option<&Path>,
        skinning: Option<RtxSkinning<'_>>,
    ) -> Result<RtxProductionFrameMetrics> {
        let t_cpu_start = Instant::now();
        // Reproject small zooms. Invalidate all screen histories on a lens cut.
        if self.prev_fov.is_some_and(|old| (old - camera.fov_degrees).abs() > 5.0) {
            self.reset_temporal_history();
        }
        self.ensure_targets(device, mem, width, height)?;
        let (tier_label, built_blas, scheduled_tlas) = self
            .sync_scene_incremental(
                instance,
                physical_device,
                device,
                command_pool,
                graphics_queue,
                mem,
                ctx,
                force_tlas_refit,
                skinning.as_ref(),
            )
            .context("Prepare RTX scene geometry and descriptors")?;

        let as_loader = ash::khr::acceleration_structure::Device::new(instance, device);
        let dynamic_keys: Vec<_> = self
            .tlas_state
            .as_ref()
            .context("missing TLAS")?
            .active_mesh_offsets
            .iter()
            .filter(|(key, _)| key.dynamic)
            .map(|(key, &offset)| (key.clone(), offset))
            .collect();
        let alignment = if dynamic_keys.is_empty() {
            256
        } else {
            *self.dynamic_scratch_alignment.get_or_insert_with(|| {
                let mut properties =
                    vk::PhysicalDeviceAccelerationStructurePropertiesKHR::default();
                unsafe {
                    instance.get_physical_device_properties2(
                        physical_device,
                        &mut vk::PhysicalDeviceProperties2::default().push_next(&mut properties),
                    )
                };
                u64::from(properties.min_acceleration_structure_scratch_offset_alignment).max(256)
            })
        };
        let mut tlas_scratch_offset = 0u64;
        let mut dynamic_scratch_offsets = Vec::with_capacity(dynamic_keys.len());
        for (key, _) in &dynamic_keys {
            let bytes = self
                .mesh_blas_cache
                .get(key)
                .and_then(|entry| entry.dynamic.as_ref())
                .context("Dynamic RTX scratch requirements missing")?
                .scratch_bytes;
            dynamic_scratch_offsets.push(tlas_scratch_offset);
            tlas_scratch_offset = tlas_scratch_offset
                .checked_add(bytes.div_ceil(alignment) * alignment)
                .context("Dynamic RTX scratch size overflow")?;
        }
        // Disjoint slices prevent scratch aliasing between asynchronous AS builds.
        let needed = tlas_scratch_offset
            .checked_add(self.tlas_state.as_ref().unwrap().tlas_scratch_bytes)
            .context("RTX scratch size overflow")?;
        let scratch_addr = self.ensure_aligned_scratch_pool(device, mem, needed, alignment)?;
        let mut dynamic_builds = 0;
        let mut dynamic_refits = 0;
        // Existing RTX velocity only knows about rigid transforms. Do not reuse
        // history for experimental deforming meshes until their history is wired.
        let temporal_enabled = temporal_enabled && skinning.is_none();

        // Extract directional sun, skylight, and up to 64 canonical local/area lights (NO `"Key"` Rect-light hack!)
        let mut sun_dir_world: Option<Vec3> = None;
        let mut sun_lin_col_world: Option<[f32; 3]> = None;
        let mut sun_int_world: Option<f32> = None;
        let mut sky_world = None;
        let mut has_directional = false;
        let mut has_skylight = false;
        let mut gpu_lights = [RtxLightGpu::zeroed(); MAX_RTX_LIGHTS];
        let mut light_count = 0usize;
        let mut tail_lights: Vec<RtxLightGpu> = Vec::new();
        let mut tail_weights: Vec<f32> = Vec::new();
        let mut tail_registered = 0u32;
        let mut sun_cast_shadows = true;
        let mut tracked_dgi_lights: Vec<crate::dragon_gi::TrackedLightSnapshot> = Vec::with_capacity(32);
        let cur_world_id = ctx.world.read().instance_id();
        if self.dgi_world_instance_id != cur_world_id {
            self.dgi_world_instance_id = cur_world_id;
            self.dgi_gpu_cleared = false;
            self.dragon_gi_ctrl.reset_all();
            self.cached_dgi_objects.clear();
            self.last_dgi_gpu_ms = None;
        }
        {
            let w = ctx.world.read();
            let mut sorted_ents: Vec<_> = w.entities.values().collect();
            sorted_ents.sort_unstable_by_key(|e| e.id);
            for ent in sorted_ents {
                let Some(ref l) = ent.light else { continue };
                has_directional |= l.kind == LightKind::Directional;
                has_skylight |= l.kind == LightKind::SkyLight;
                if !ent.active {
                    continue;
                }
                let ev = crate::physical_lighting::evaluate_light_component(l);
                let lc = ev.linear_color;
                let eff_int = ev.intensity;
                let model = w.world_matrix(ent.id);
                let wpos = model.w_axis.truncate();
                if eff_int > 0.001 && l.kind != LightKind::SkyLight {
                    tracked_dgi_lights.push(crate::dragon_gi::TrackedLightSnapshot {
                        id_hash: ent.id.as_u128() as u64,
                        pos: wpos,
                        range: if l.kind == LightKind::Directional { 96.0 } else { l.radius.max(1.0) },
                        color: Vec3::from_array(lc),
                        intensity: eff_int,
                    });
                }
                let local_axis = if l.kind == LightKind::Tube {
                    Vec3::X
                } else {
                    -Vec3::Z
                };
                let mut emit_dir = model.transform_vector3(local_axis).normalize_or_zero();
                if emit_dir.length_squared() < 1e-6 {
                    emit_dir = ent.transform.forward();
                }

                match l.kind {
                    LightKind::Directional => {
                        let sdir = (-emit_dir).normalize_or_zero();
                        if sdir.length_squared() > 0.01 {
                            sun_dir_world = Some(sdir);
                        }
                        sun_lin_col_world = Some(lc);
                        sun_int_world = Some(eff_int);
                        sun_cast_shadows = l.cast_shadows;
                    }
                    LightKind::SkyLight => sky_world = Some((ev.srgb_color, ev.intensity)),
                    LightKind::Point
                    | LightKind::Spot
                    | LightKind::Rect
                    | LightKind::Disk
                    | LightKind::Sphere
                    | LightKind::Tube => {
                        if eff_int > 0.0005 && !ent.name.contains("SkyFill") {
                            let (kind_code, p_x, p_y) = match l.kind {
                                LightKind::Point => (1.0f32, 0.0, 0.0),
                                LightKind::Spot => {
                                    if ev.physical_mode {
                                        let [ci, co] =
                                            crate::physical_lighting::physical_spot_cosines(
                                                l.inner_cone_deg,
                                                l.outer_cone_deg,
                                            );
                                        (2.0f32, ci, co)
                                    } else {
                                        let ci =
                                            l.inner_cone_deg.clamp(0.5, 88.0).to_radians().cos();
                                        let co = l
                                            .outer_cone_deg
                                            .max(l.inner_cone_deg + 0.5)
                                            .clamp(1.0, 89.5)
                                            .to_radians()
                                            .cos();
                                        (2.0f32, ci, co)
                                    }
                                }
                                LightKind::Rect => (
                                    3.0f32,
                                    l.rect_width.max(0.1) * 0.5,
                                    l.rect_height.max(0.1) * 0.5,
                                ),
                                LightKind::Disk => (4.0f32, ev.source_radius, ev.source_radius),
                                LightKind::Sphere => (5.0f32, ev.source_radius, ev.source_radius),
                                LightKind::Tube => {
                                    (6.0f32, l.tube_length.max(0.1) * 0.5, ev.source_radius)
                                }
                                _ => (1.0f32, 0.0, 0.0),
                            };
                            let lflags = u32::from(ev.physical_mode)
                                | (u32::from(l.cast_shadows) << 1)
                                | (u32::from(l.two_sided) << 2);
                            let packed = RtxLightGpu {
                                pos_range: [wpos.x, wpos.y, wpos.z, l.radius.max(0.25)],
                                col_int: [lc[0], lc[1], lc[2], eff_int],
                                dir_kind: [emit_dir.x, emit_dir.y, emit_dir.z, kind_code],
                                cone_phys: [p_x, p_y, ev.source_radius, lflags as f32],
                            };
                            if light_count < MAX_RTX_LIGHTS {
                                gpu_lights[light_count] = packed;
                                light_count += 1;
                            } else {
                                // M48 ReSTIR DI: lights beyond the 64 exact slots are no longer silently dropped.
                                tail_registered += 1;
                                if tail_lights.len() < crate::restir_di::MAX_RESTIR_TAIL_LIGHTS {
                                    tail_weights.push(crate::restir_di::light_importance(
                                        lc,
                                        eff_int,
                                        l.radius,
                                        ev.physical_mode,
                                        kind_code as u32,
                                    ));
                                    tail_lights.push(packed);
                                }
                            }
                        }
                    }
                }
            }
        }
        // ---- M48 WS21 Emissive mesh lighting: emissive entities become sphere-area light proxies (next-event
        // estimation). The strongest 16 occupy exact slots (so probes/GI shade with them too), the rest join the ReSTIR tail.
        // Diffuse-only (flag 8): specular reflections of emitters come from reflection rays, never from the proxy.
        let emissive_proxy_count: u32;
        {
            let w = ctx.world.read();
            let mats = ctx.materials.read();
            let reg = ctx.asset_registry.read();
            let mut proxies: Vec<(f32, RtxLightGpu)> = Vec::new();
            for (&eid, ent) in &w.entities {
                if !self.restir_cfg.emissive_proxies || !ent.active || ent.light.is_some() {
                    continue;
                }
                let (Some(mesh_id), Some(mat_id)) = (ent.mesh.as_ref(), ent.material.as_deref()) else {
                    continue;
                };
                if mesh_id == "sky_dome" {
                    continue;
                }
                let Some(mat) = mats.get(mat_id) else { continue };
                let es = mat.emissive_strength.max(0.0);
                let lin = |c: f32| if mat.linear_color_factors { c } else { srgb_to_lin(c) };
                let em = [lin(mat.emissive[0]) * es, lin(mat.emissive[1]) * es, lin(mat.emissive[2]) * es];
                let lum = 0.2126 * em[0] + 0.7152 * em[1] + 0.0722 * em[2];
                if lum < crate::restir_di::EMISSIVE_PROXY_MIN_LUMINANCE {
                    continue;
                }
                let (lmin, lmax) = if let Some(m) = reg.peek_mesh_by_name(mesh_id) {
                    let b = m.aabb();
                    (b.min, b.max)
                } else if mesh_id == "cube" || mesh_id == "sphere" {
                    (Vec3::splat(-0.5), Vec3::splat(0.5))
                } else {
                    continue;
                };
                if !(lmin.x <= lmax.x) {
                    continue;
                }
                let (model, ok) = live_hierarchical_world_matrix(&w, eid);
                if !ok {
                    continue;
                }
                let mut lo = Vec3::splat(f32::INFINITY);
                let mut hi = Vec3::splat(f32::NEG_INFINITY);
                for corner in 0..8u32 {
                    let c = Vec3::new(
                        if corner & 1 == 0 { lmin.x } else { lmax.x },
                        if corner & 2 == 0 { lmin.y } else { lmax.y },
                        if corner & 4 == 0 { lmin.z } else { lmax.z },
                    );
                    let wp = model.transform_point3(c);
                    lo = lo.min(wp);
                    hi = hi.max(wp);
                }
                let center = (lo + hi) * 0.5;
                let ext = (hi - lo).max(Vec3::splat(0.02));
                let px = crate::restir_di::emissive_proxy(em, [ext.x, ext.y, ext.z]);
                let two_sided_flag = if px.kind == 3 { 4u32 } else { 0 };
                proxies.push((
                    px.intensity,
                    RtxLightGpu {
                        pos_range: [center.x, center.y, center.z, px.range],
                        col_int: [px.color[0], px.color[1], px.color[2], px.intensity],
                        dir_kind: [px.axis[0], px.axis[1], px.axis[2], px.kind as f32],
                        cone_phys: [px.half_u, px.half_v, px.source_radius, (1u32 | 2 | 8 | two_sided_flag) as f32],
                    },
                ));
            }
            proxies.sort_by(|a, b| b.0.total_cmp(&a.0));
            proxies.truncate(4096);
            emissive_proxy_count = proxies.len() as u32;
            let n_exact = proxies.len().min(crate::restir_di::EMISSIVE_EXACT_SLOTS).min(MAX_RTX_LIGHTS);
            while light_count + n_exact > MAX_RTX_LIGHTS && light_count > 0 {
                light_count -= 1;
                let displaced = gpu_lights[light_count];
                gpu_lights[light_count] = RtxLightGpu::zeroed();
                tail_registered += 1;
                if tail_lights.len() < crate::restir_di::MAX_RESTIR_TAIL_LIGHTS {
                    tail_weights.push(crate::restir_di::light_importance(
                        [displaced.col_int[0], displaced.col_int[1], displaced.col_int[2]],
                        displaced.col_int[3],
                        displaced.pos_range[3],
                        (displaced.cone_phys[3] as u32) & 1 != 0,
                        displaced.dir_kind[3] as u32,
                    ));
                    tail_lights.push(displaced);
                }
            }
            for (i, (_, l)) in proxies.iter().enumerate() {
                if i < n_exact {
                    gpu_lights[light_count] = *l;
                    light_count += 1;
                } else {
                    tail_registered += 1;
                    if tail_lights.len() < crate::restir_di::MAX_RESTIR_TAIL_LIGHTS {
                        tail_weights.push(crate::restir_di::light_importance(
                            [l.col_int[0], l.col_int[1], l.col_int[2]],
                            l.col_int[3],
                            l.pos_range[3],
                            true,
                            5,
                        ));
                        tail_lights.push(*l);
                    }
                }
            }
        }
        self.lights_buf
            .write_mapped(bytemuck::cast_slice(&gpu_lights));

        let _aspect = width as f32 / height.max(1) as f32;
        let rig = crate::unified_scene::CanonicalCameraRig::from_camera(camera, width, height);
        let curr_vp = rig.projection_matrix_vulkan() * rig.view_matrix();
        let (gi_spp, sh_spp, ao_spp, refl_rough_max) = budget.sample_counts();
        let wb = settings.color_grading.white_balance_rgb();
        let sun_dir = sun_dir_world.unwrap_or_else(|| settings.sun_direction.normalize_or_zero());
        let sun_lin = sun_lin_col_world.unwrap_or([
            srgb_to_lin(settings.sun_color[0]),
            srgb_to_lin(settings.sun_color[1]),
            srgb_to_lin(settings.sun_color[2]),
        ]);
        let sun_int = sun_int_world.unwrap_or(if has_directional {
            0.0
        } else {
            settings.sun_intensity
        });
        let (sky_color, gi_intensity) = sky_world.unwrap_or((
            settings.sky_color,
            if has_skylight {
                0.0
            } else {
                settings.gi_intensity
            },
        ));
        let mut flags = 4u32;
        if std::env::var_os("RDE_FULL_DISPERSION").is_none() {
            flags |= 128;
        }
        if !sun_cast_shadows {
            flags |= 64;
        }
        if gi_intensity > 0.001 || self.hdri_image.is_some() {
            flags |= 32;
        }
        if settings.gi_enabled {
            flags |= 1;
        }
        if settings.ssr_enabled || settings.rt_enabled {
            flags |= 2;
        }
        if settings.contact_shadows_enabled {
            flags |= 8;
        }
        if temporal_enabled {
            flags |= 16;
        }
        let dgi_debug_active = matches!(
            settings.view_mode,
            ViewportMode::ProbeIrradiance
                | ViewportMode::ProbeDistance
                | ViewportMode::ProbeClassification
                | ViewportMode::ProbeRelocation
                | ViewportMode::ProbeAgeConfidence
                | ViewportMode::GiClipmaps
                | ViewportMode::GiInvalidation
                | ViewportMode::RadianceCache
                | ViewportMode::LightLeakingDiagnostic
        );
        let use_probes = ((flags & 1) != 0
            && !matches!(settings.gi_quality, engine_core::settings::GiQuality::Low))
            || dgi_debug_active;
        if use_probes {
            flags |= 256;
        }
        if emissive_proxy_count > 0 && self.restir_cfg.emissive_nee_filter {
            flags |= 1024;
        }
        let lighting_signature = temporal_enabled.then(|| {
            use std::hash::{Hash, Hasher};
            let mut hash = std::collections::hash_map::DefaultHasher::new();
            flags.hash(&mut hash);
            (settings.view_mode as u32).hash(&mut hash);
            [gi_spp, sh_spp, ao_spp, refl_rough_max.to_bits()].hash(&mut hash);
            settings.rtx_half_res_gi.hash(&mut hash);
            bytemuck::cast_slice::<_, u8>(&gpu_lights[..light_count]).hash(&mut hash);
            self.restir_cfg.mode.gpu_code().hash(&mut hash);
            for value in sun_dir
                .to_array()
                .into_iter()
                .chain(sun_lin)
                .chain(sky_color)
                .chain(settings.ground_bounce_color)
                .chain([
                    sun_int,
                    gi_intensity,
                    settings.hdri_intensity,
                    settings.hdri_rotation_deg,
                ])
            {
                value.to_bits().hash(&mut hash);
            }
            hash.finish()
        });
        // Static reprojection can still land on the same surface when its
        // lighting changes. That doesn't make the old radiance reusable.
        let temporal_reset_for_lighting =
            lighting_signature.is_some() && self.previous_lighting_signature != lighting_signature;
        if temporal_reset_for_lighting {
            self.reset_temporal_history();
        }
        let (prev_vp, prev_eye) = if self.frame_index == 0 {
            (curr_vp, camera.position)
        } else {
            (self.prev_view_proj, self.prev_cam_pos)
        };

        let fog_density =
            if settings.rtx_height_fog_enabled && settings.view_mode == ViewportMode::Lit {
                settings.fog_density.max(0.0)
            } else {
                0.0
            };

        let st = self.tlas_state.as_mut().context("tlas_state missing")?;
        let targets = self.targets.as_ref().context("targets missing")?;
        let build_tlas = st.need_gpu_tlas_build;
        let need_tlas_cmd = build_tlas || !dynamic_keys.is_empty();
        let inst_count_gpu = (st.vk_inst_buf.size
            / std::mem::size_of::<vk::AccelerationStructureInstanceKHR>() as u64)
            as u32;
        let mat_count_gpu =
            (st.materials_buf.size / std::mem::size_of::<ProdMatGpu>() as u64) as u32;

        let probe_cell = ((rig.position + rig.forward * 5.0) * 0.5).floor().as_ivec3().to_array();
        let reuse_probes = use_probes && temporal_enabled && self.frame_index != 0
            && self.last_probe_cell == Some(probe_cell) && !need_tlas_cmd
            && tier_label == "Tier0_SteadyState";
        if reuse_probes { flags |= 512; }

        let params = ProdParamsGpu {
            cam_pos: [
                rig.position.x,
                rig.position.y,
                rig.position.z,
                rig.tan_half_vfov,
            ],
            cam_right: [rig.right.x, rig.right.y, rig.right.z, rig.aspect],
            cam_up: [
                rig.ortho_up.x,
                rig.ortho_up.y,
                rig.ortho_up.z,
                settings.effective_exposure(),
            ],
            cam_fwd: [
                rig.forward.x,
                rig.forward.y,
                rig.forward.z,
                settings.bloom_intensity,
            ],
            prev_view_proj: prev_vp.to_cols_array_2d(),
            sun_dir_int: [sun_dir.x, sun_dir.y, sun_dir.z, sun_int],
            sun_col_rad: [sun_lin[0], sun_lin[1], sun_lin[2], 0.026],
            sky_col_gi: [
                srgb_to_lin(sky_color[0]),
                srgb_to_lin(sky_color[1]),
                srgb_to_lin(sky_color[2]),
                gi_intensity.max(0.0),
            ],
            ground_col_ao: [
                srgb_to_lin(settings.ground_bounce_color[0]),
                srgb_to_lin(settings.ground_bounce_color[1]),
                srgb_to_lin(settings.ground_bounce_color[2]),
                0.82,
            ],
            area_pos_rad: [0.0; 4],
            area_col_int: [0.0; 4],
            area_size_on: [0.0; 4],
            point_pos_rad: [0.0; 4],
            point_col_int: [0.0; 4],
            point_phys_cfg: [0.0; 4],
            spot_pos_rad: [0.0; 4],
            spot_col_int: [0.0; 4],
            spot_dir_fog: [0.0, -1.0, 0.0, fog_density],
            spot_cone_phys: [0.0; 4],
            grading_wb_con: [wb[0], wb[1], wb[2], settings.color_grading.contrast],
            grading_lift_vib: [
                settings.color_grading.lift[0],
                settings.color_grading.lift[1],
                settings.color_grading.lift[2],
                settings.color_grading.vibrance,
            ],
            grading_gam_vig: [
                settings.color_grading.gamma[0],
                settings.color_grading.gamma[1],
                settings.color_grading.gamma[2],
                settings.vignette,
            ],
            grading_gain_tm: [
                settings.color_grading.gain[0],
                settings.color_grading.gain[1],
                settings.color_grading.gain[2],
                settings.tone_mapper as u32 as f32,
            ],
            dims_flags: [width, height, self.frame_index, flags],
            geometry_bases: [
                light_count as u32,
                inst_count_gpu,
                mat_count_gpu,
                settings.tone_mapper as u32,
            ],
            budget_cfg: [gi_spp, sh_spp, ao_spp, (refl_rough_max * 1000.0) as u32],
            prev_cam_pos: [prev_eye.x, prev_eye.y, prev_eye.z, settings.saturation],
            hdri_cfg: [
                if self.hdri_image.is_some() { 1.0 } else { 0.0 },
                settings.hdri_rotation_deg.to_radians(),
                settings.hdri_intensity.max(0.01),
                if settings.rtx_half_res_gi
                    || (temporal_enabled
                        && matches!(
                            budget,
                            RayBudgetPreset::Performance1Spp | RayBudgetPreset::Balanced
                        ))
                {
                    1.0
                } else {
                    0.0
                },
            ],
        };
        self.params_buf.write_mapped(bytemuck::bytes_of(&params));
        self.ray_counter_buf.write_mapped(&[0u8; 16]);

        // ---- M48 ReSTIR DI (WS17-WS22): per-frame tail-light upload, alias table and pass configuration ----
        let restir_mode = self.restir_cfg.mode;
        let tail_count = tail_lights.len() as u32;
        let restir_active = restir_mode != crate::restir_di::RestirDiMode::Off && tail_count > 0;
        let restir_hist_valid = restir_mode == crate::restir_di::RestirDiMode::Restir
            && temporal_enabled
            && self.frame_index != 0
            && self.restir_ran_last
            && self.restir_cfg.temporal_reuse
            && self.restir_last_tail_count == tail_count;
        let restir_dbg = match settings.view_mode {
            ViewportMode::Lit => 0u32,
            other => other as u32,
        };
        if restir_active {
            let sig = {
                use std::hash::{Hash, Hasher};
                let mut h = std::collections::hash_map::DefaultHasher::new();
                bytemuck::cast_slice::<_, u8>(&tail_lights[..]).hash(&mut h);
                h.finish()
            };
            if sig != self.restir_tail_hash || !self.restir_ran_last {
                self.restir_lights_buf.write_mapped(bytemuck::cast_slice(&tail_lights));
                let alias = crate::restir_di::AliasTable::build(&tail_weights);
                self.restir_alias_buf.write_mapped(bytemuck::cast_slice(&alias.to_gpu()));
                let lr: Vec<([f32; 3], f32)> = tail_lights
                    .iter()
                    .map(|l| ([l.pos_range[0], l.pos_range[1], l.pos_range[2]], l.pos_range[3]))
                    .collect();
                self.restir_grid = if self.restir_cfg.use_light_grid && !self.restir_cfg.uniform_candidates {
                    crate::restir_di::LightGrid::build(&lr, crate::restir_di::MAX_GRID_CELLS, crate::restir_di::MAX_GRID_INDICES)
                } else {
                    None
                };
                if let Some(g) = self.restir_grid.as_ref() {
                    self.restir_cell_buf.write_mapped(bytemuck::cast_slice(&g.cells));
                    self.restir_index_buf.write_mapped(bytemuck::cast_slice(&g.indices));
                    self.restir_grid_stats = g.stats();
                } else {
                    self.restir_grid_stats = crate::restir_di::LightGridStats::default();
                }
                self.restir_tail_hash = sig;
            }
            let cfg_gpu = crate::restir_di::RestirCfgGpu::build(
                &self.restir_cfg,
                tail_count,
                restir_hist_valid,
                restir_dbg,
                self.frame_index,
            );
            let cfg_gpu = cfg_gpu.with_grid(self.restir_grid.as_ref());
            self.restir_cfg_buf.write_mapped(bytemuck::bytes_of(&cfg_gpu));
        }
        self.restir_stats_buf.write_mapped(&[0u8; 64]);

        // WS05-WS14: Prepare DragonGI frame header + localized dirty AABB diff + reset indirect dispatch header!
        if self.cached_dgi_objects.is_empty() || tier_label != "Tier0_SteadyState" {
            self.cached_dgi_objects.clear();
            let w = ctx.world.read();
            let mats = ctx.materials.read();
            for ent in w.entities.values() {
                if !ent.active || ent.mesh.is_none() {
                    continue;
                }
                let (m, ok) = live_hierarchical_world_matrix(&w, ent.id);
                if !ok {
                    continue;
                }
                let center = m.w_axis.truncate();
                let sc = Vec3::new(
                    m.x_axis.truncate().length(),
                    m.y_axis.truncate().length(),
                    m.z_axis.truncate().length(),
                )
                .max(Vec3::splat(0.25));
                let emiss = ent
                    .material
                    .as_deref()
                    .and_then(|mn| mats.get(mn))
                    .map(|mat| Vec3::from_array(mat.emissive) * mat.emissive_strength.max(1.0))
                    .unwrap_or(Vec3::ZERO);
                self.cached_dgi_objects.push(crate::dragon_gi::TrackedObjectSnapshot {
                    id_hash: ent.id.as_u128() as u64,
                    center,
                    half_extents: sc * 0.5,
                    emissive: emiss,
                });
            }
        }
        tracked_dgi_lights.push(crate::dragon_gi::TrackedLightSnapshot {
            id_hash: 1,
            pos: rig.position + sun_dir * 40.0,
            range: 120.0,
            color: Vec3::from_array(sun_lin),
            intensity: sun_int,
        });
        let hdri_sig = {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            self.hdri_image.is_some().hash(&mut h);
            settings.hdri_intensity.to_bits().hash(&mut h);
            settings.hdri_rotation_deg.to_bits().hash(&mut h);
            sky_color.map(f32::to_bits).hash(&mut h);
            gi_intensity.to_bits().hash(&mut h);
            h.finish()
        };
        let mut eff_dgi_settings = settings.dragon_gi.clone();
        match settings.gi_quality {
            engine_core::settings::GiQuality::Medium => {
                eff_dgi_settings.max_probes_per_frame = eff_dgi_settings.max_probes_per_frame.min(48);
                eff_dgi_settings.multi_bounce_count = 1;
            }
            engine_core::settings::GiQuality::High => {
                eff_dgi_settings.max_probes_per_frame = eff_dgi_settings.max_probes_per_frame.min(96);
            }
            engine_core::settings::GiQuality::Ultra => {
                eff_dgi_settings.max_probes_per_frame = eff_dgi_settings.max_probes_per_frame.max(128);
            }
            _ => {}
        }
        let dgi_dbg_code = match settings.view_mode {
            ViewportMode::Lit => 0u32,
            other => other as u32,
        };
        let dgi_header = self.dragon_gi_ctrl.build_frame_header(
            &eff_dgi_settings,
            rig.position,
            rig.forward,
            &tracked_dgi_lights,
            &self.cached_dgi_objects,
            hdri_sig,
            self.last_dgi_gpu_ms,
            32,
            dgi_dbg_code,
        );
        self.dgi_header_buf.write_mapped(bytemuck::bytes_of(&dgi_header));
        // Reset indirect_dispatch = [0, 1, 1, 0] + telemetry[0..12] + rc_telemetry[0..4] (first 80 bytes)
        let mut sched_init = [0u32; 20];
        sched_init[1] = 1;
        sched_init[2] = 1;
        self.dgi_schedule_buf.write_mapped(bytemuck::cast_slice(&sched_init));

        let ping = (self.frame_index & 1) == 0;
        let (hist_in, hist_out) = if ping {
            (targets.history_a.buffer, targets.history_b.buffer)
        } else {
            (targets.history_b.buffer, targets.history_a.buffer)
        };
        let (gb_curr, gb_prev) = if ping {
            (targets.gbuf_a.buffer, targets.gbuf_b.buffer)
        } else {
            (targets.gbuf_b.buffer, targets.gbuf_a.buffer)
        };

        let bi_gc = [vk::DescriptorBufferInfo::default()
            .buffer(gb_curr)
            .range(vk::WHOLE_SIZE)];
        let bi_gp = [vk::DescriptorBufferInfo::default()
            .buffer(gb_prev)
            .range(vk::WHOLE_SIZE)];
        let bi_hi = [vk::DescriptorBufferInfo::default()
            .buffer(hist_in)
            .range(vk::WHOLE_SIZE)];
        let bi_ho = [vk::DescriptorBufferInfo::default()
            .buffer(hist_out)
            .range(vk::WHOLE_SIZE)];

        if self.descriptors_dirty {
            let tlas_arr = [st.tlas];
            let mut as_write = vk::WriteDescriptorSetAccelerationStructureKHR::default()
                .acceleration_structures(&tlas_arr);
            let bi_p = [vk::DescriptorBufferInfo::default()
                .buffer(self.params_buf.buffer)
                .range(vk::WHOLE_SIZE)];
            let bi_mt = [vk::DescriptorBufferInfo::default()
                .buffer(st.mesh_tris_buf.buffer)
                .range(vk::WHOLE_SIZE)];
            let bi_hdr = [vk::DescriptorBufferInfo::default()
                .buffer(targets.hdr_fp16.buffer)
                .range(vk::WHOLE_SIZE)];
            let bi_alb = [vk::DescriptorBufferInfo::default()
                .buffer(targets.albedo_fp16.buffer)
                .range(vk::WHOLE_SIZE)];
            let bi_pos = [vk::DescriptorBufferInfo::default()
                .buffer(targets.hit_positions.buffer)
                .range(vk::WHOLE_SIZE)];
            let bi_rc = [vk::DescriptorBufferInfo::default()
                .buffer(self.ray_counter_buf.buffer)
                .range(vk::WHOLE_SIZE)];
            let bi_inst = [vk::DescriptorBufferInfo::default()
                .buffer(st.rtx_inst_buf.buffer)
                .range(vk::WHOLE_SIZE)];
            let bi_mat = [vk::DescriptorBufferInfo::default()
                .buffer(st.materials_buf.buffer)
                .range(vk::WHOLE_SIZE)];
            let bi_lg = [vk::DescriptorBufferInfo::default()
                .buffer(self.lights_buf.buffer)
                .range(vk::WHOLE_SIZE)];
            let bi_den = [vk::DescriptorBufferInfo::default()
                .buffer(targets.denoised_fp16.buffer)
                .range(vk::WHOLE_SIZE)];
            let bi_out = [vk::DescriptorBufferInfo::default()
                .buffer(targets.bgra_out.buffer)
                .range(vk::WHOLE_SIZE)];
            let bi_dgi_hdr = [vk::DescriptorBufferInfo::default()
                .buffer(self.dgi_header_buf.buffer)
                .range(vk::WHOLE_SIZE)];
            let bi_dgi_sch = [vk::DescriptorBufferInfo::default()
                .buffer(self.dgi_schedule_buf.buffer)
                .range(vk::WHOLE_SIZE)];
            let bi_dgi_prb = [vk::DescriptorBufferInfo::default()
                .buffer(self.dgi_probes_buf.buffer)
                .range(vk::WHOLE_SIZE)];
            let bi_dgi_rc = [vk::DescriptorBufferInfo::default()
                .buffer(self.dgi_radiance_cache_buf.buffer)
                .range(vk::WHOLE_SIZE)];
            let rt_texture_infos: Vec<vk::DescriptorImageInfo> = self
                .texture_views
                .iter()
                .map(|&view| {
                    vk::DescriptorImageInfo::default()
                        .image_view(view)
                        .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
                })
                .collect();
            let rt_sampler_info = self
                .sampler_descriptors
                .map(|sampler| vk::DescriptorImageInfo::default().sampler(sampler));

            let mut w0 = vk::WriteDescriptorSet::default()
                .dst_set(self.dsets[0])
                .dst_binding(0)
                .descriptor_type(vk::DescriptorType::ACCELERATION_STRUCTURE_KHR)
                .descriptor_count(1);
            w0.p_next = &mut as_write as *mut _ as *const std::ffi::c_void;
            let writes = [
                w0,
                vk::WriteDescriptorSet::default()
                    .dst_set(self.dsets[0])
                    .dst_binding(1)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&bi_p),
                vk::WriteDescriptorSet::default()
                    .dst_set(self.dsets[0])
                    .dst_binding(2)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&bi_mt),
                vk::WriteDescriptorSet::default()
                    .dst_set(self.dsets[0])
                    .dst_binding(3)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&bi_hdr),
                vk::WriteDescriptorSet::default()
                    .dst_set(self.dsets[0])
                    .dst_binding(4)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&bi_gc),
                vk::WriteDescriptorSet::default()
                    .dst_set(self.dsets[0])
                    .dst_binding(5)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&bi_pos),
                vk::WriteDescriptorSet::default()
                    .dst_set(self.dsets[0])
                    .dst_binding(6)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&bi_rc),
                vk::WriteDescriptorSet::default()
                    .dst_set(self.dsets[0])
                    .dst_binding(7)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&bi_alb),
                vk::WriteDescriptorSet::default()
                    .dst_set(self.dsets[0])
                    .dst_binding(8)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .descriptor_count(RT_TEXTURE_DESCRIPTOR_COUNT)
                    .image_info(&rt_texture_infos),
                vk::WriteDescriptorSet::default()
                    .dst_set(self.dsets[0])
                    .dst_binding(9)
                    .descriptor_type(vk::DescriptorType::SAMPLER)
                    .image_info(&rt_sampler_info),
                vk::WriteDescriptorSet::default()
                    .dst_set(self.dsets[0])
                    .dst_binding(10)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&bi_inst),
                vk::WriteDescriptorSet::default()
                    .dst_set(self.dsets[0])
                    .dst_binding(11)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&bi_mat),
                vk::WriteDescriptorSet::default()
                    .dst_set(self.dsets[0])
                    .dst_binding(12)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&bi_lg),
                vk::WriteDescriptorSet::default()
                    .dst_set(self.dsets[0])
                    .dst_binding(13)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&bi_dgi_hdr),
                vk::WriteDescriptorSet::default()
                    .dst_set(self.dsets[0])
                    .dst_binding(14)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&bi_dgi_sch),
                vk::WriteDescriptorSet::default()
                    .dst_set(self.dsets[0])
                    .dst_binding(15)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&bi_dgi_prb),
                vk::WriteDescriptorSet::default()
                    .dst_set(self.dsets[0])
                    .dst_binding(16)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&bi_dgi_rc),
                vk::WriteDescriptorSet::default()
                    .dst_set(self.dsets[4])
                    .dst_binding(0)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&bi_dgi_hdr),
                vk::WriteDescriptorSet::default()
                    .dst_set(self.dsets[4])
                    .dst_binding(1)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&bi_dgi_sch),
                vk::WriteDescriptorSet::default()
                    .dst_set(self.dsets[4])
                    .dst_binding(2)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&bi_dgi_prb),
                vk::WriteDescriptorSet::default()
                    .dst_set(self.dsets[4])
                    .dst_binding(3)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&bi_dgi_rc),
                vk::WriteDescriptorSet::default()
                    .dst_set(self.dsets[5])
                    .dst_binding(0)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&bi_p),
                vk::WriteDescriptorSet::default()
                    .dst_set(self.dsets[5])
                    .dst_binding(1)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&bi_hdr),
                vk::WriteDescriptorSet::default()
                    .dst_set(self.dsets[5])
                    .dst_binding(2)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&bi_alb),
                vk::WriteDescriptorSet::default()
                    .dst_set(self.dsets[5])
                    .dst_binding(3)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&bi_gc),
                vk::WriteDescriptorSet::default()
                    .dst_set(self.dsets[5])
                    .dst_binding(4)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&bi_pos),
                vk::WriteDescriptorSet::default()
                    .dst_set(self.dsets[5])
                    .dst_binding(5)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&bi_dgi_hdr),
                vk::WriteDescriptorSet::default()
                    .dst_set(self.dsets[5])
                    .dst_binding(6)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&bi_dgi_sch),
                vk::WriteDescriptorSet::default()
                    .dst_set(self.dsets[5])
                    .dst_binding(7)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&bi_dgi_prb),
                vk::WriteDescriptorSet::default()
                    .dst_set(self.dsets[5])
                    .dst_binding(8)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&bi_dgi_rc),
                vk::WriteDescriptorSet::default()
                    .dst_set(self.dsets[1])
                    .dst_binding(0)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&bi_p),
                vk::WriteDescriptorSet::default()
                    .dst_set(self.dsets[1])
                    .dst_binding(1)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&bi_hdr),
                vk::WriteDescriptorSet::default()
                    .dst_set(self.dsets[1])
                    .dst_binding(2)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&bi_gc),
                vk::WriteDescriptorSet::default()
                    .dst_set(self.dsets[1])
                    .dst_binding(3)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&bi_pos),
                vk::WriteDescriptorSet::default()
                    .dst_set(self.dsets[1])
                    .dst_binding(4)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&bi_hi),
                vk::WriteDescriptorSet::default()
                    .dst_set(self.dsets[1])
                    .dst_binding(5)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&bi_gp),
                vk::WriteDescriptorSet::default()
                    .dst_set(self.dsets[1])
                    .dst_binding(6)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&bi_ho),
                vk::WriteDescriptorSet::default()
                    .dst_set(self.dsets[1])
                    .dst_binding(7)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&bi_den),
                vk::WriteDescriptorSet::default()
                    .dst_set(self.dsets[2])
                    .dst_binding(0)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&bi_p),
                vk::WriteDescriptorSet::default()
                    .dst_set(self.dsets[2])
                    .dst_binding(1)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&bi_den),
                vk::WriteDescriptorSet::default()
                    .dst_set(self.dsets[2])
                    .dst_binding(2)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&bi_out),
                vk::WriteDescriptorSet::default()
                    .dst_set(self.dsets[2])
                    .dst_binding(3)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&bi_alb),
                vk::WriteDescriptorSet::default()
                    .dst_set(self.dsets[2])
                    .dst_binding(4)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&bi_gc),
                vk::WriteDescriptorSet::default()
                    .dst_set(self.dsets[5])
                    .dst_binding(3)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&bi_gc),
                vk::WriteDescriptorSet::default()
                    .dst_set(self.dsets[2])
                    .dst_binding(5)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&bi_pos),
            ];
            unsafe { device.update_descriptor_sets(&writes, &[]) };
            self.descriptors_dirty = false;
        } else {
            let ping_writes = [
                vk::WriteDescriptorSet::default()
                    .dst_set(self.dsets[0])
                    .dst_binding(4)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&bi_gc),
                vk::WriteDescriptorSet::default()
                    .dst_set(self.dsets[1])
                    .dst_binding(2)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&bi_gc),
                vk::WriteDescriptorSet::default()
                    .dst_set(self.dsets[1])
                    .dst_binding(4)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&bi_hi),
                vk::WriteDescriptorSet::default()
                    .dst_set(self.dsets[1])
                    .dst_binding(5)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&bi_gp),
                vk::WriteDescriptorSet::default()
                    .dst_set(self.dsets[1])
                    .dst_binding(6)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&bi_ho),
                vk::WriteDescriptorSet::default()
                    .dst_set(self.dsets[2])
                    .dst_binding(4)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&bi_gc),
                vk::WriteDescriptorSet::default()
                    .dst_set(self.dsets[5])
                    .dst_binding(3)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&bi_gc),
            ];
            unsafe { device.update_descriptor_sets(&ping_writes, &[]) };
        }

        // M48 ReSTIR DI descriptor set (rewritten every frame: ping-pong gbuf/reservoirs, current TLAS).
        {
            let restir_ping = (self.frame_index & 1) == 0;
            let (res_in, res_out) = if restir_ping {
                (targets.reservoir_a.buffer, targets.reservoir_b.buffer)
            } else {
                (targets.reservoir_b.buffer, targets.reservoir_a.buffer)
            };
            let bi = |b: vk::Buffer| [vk::DescriptorBufferInfo::default().buffer(b).range(vk::WHOLE_SIZE)];
            let r_p = bi(self.params_buf.buffer);
            let r_hdr = bi(targets.denoised_fp16.buffer);
            let r_alb = bi(targets.albedo_fp16.buffer);
            let r_gc = bi(gb_curr);
            let r_gp = bi(gb_prev);
            let r_pos = bi(targets.hit_positions.buffer);
            let r_tl = bi(self.restir_lights_buf.buffer);
            let r_al = bi(self.restir_alias_buf.buffer);
            let r_cfg = bi(self.restir_cfg_buf.buffer);
            let r_st = bi(self.restir_stats_buf.buffer);
            let r_hi = bi(res_in);
            let r_tmp = bi(targets.reservoir_tmp.buffer);
            let r_ho = bi(res_out);
            let r_inst = bi(st.rtx_inst_buf.buffer);
            let r_mat = bi(st.materials_buf.buffer);
            let r_cells = bi(self.restir_cell_buf.buffer);
            let r_gidx = bi(self.restir_index_buf.buffer);
            let r_tlas_arr = [st.tlas];
            let mut r_as = vk::WriteDescriptorSetAccelerationStructureKHR::default()
                .acceleration_structures(&r_tlas_arr);
            fn bw<'a>(set: vk::DescriptorSet, binding: u32, info: &'a [vk::DescriptorBufferInfo]) -> vk::WriteDescriptorSet<'a> {
                vk::WriteDescriptorSet::default()
                    .dst_set(set)
                    .dst_binding(binding)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(info)
            }
            let set6 = self.dsets[6];
            let restir_writes = [
                vk::WriteDescriptorSet::default()
                    .dst_set(self.dsets[6])
                    .dst_binding(0)
                    .descriptor_type(vk::DescriptorType::ACCELERATION_STRUCTURE_KHR)
                    .descriptor_count(1)
                    .push_next(&mut r_as),
                bw(set6, 1, &r_p),
                bw(set6, 2, &r_hdr),
                bw(set6, 3, &r_alb),
                bw(set6, 4, &r_gc),
                bw(set6, 5, &r_gp),
                bw(set6, 6, &r_pos),
                bw(set6, 7, &r_tl),
                bw(set6, 8, &r_al),
                bw(set6, 9, &r_cfg),
                bw(set6, 10, &r_st),
                bw(set6, 11, &r_hi),
                bw(set6, 12, &r_tmp),
                bw(set6, 13, &r_ho),
                bw(set6, 14, &r_inst),
                bw(set6, 15, &r_mat),
                bw(set6, 16, &r_cells),
                bw(set6, 17, &r_gidx),
            ];
            unsafe { device.update_descriptor_sets(&restir_writes, &[]) };
        }

        let cpu_prepare_ms = t_cpu_start.elapsed().as_secs_f64() * 1000.0;
        let gx = width.div_ceil(8);
        let gy = height.div_ceil(8);
        let vk_inst_addr = unsafe { bda(device, st.vk_inst_buf.buffer) };
        let tlas_handle = st.tlas;
        let tlas_flags = tlas_build_flags(st.dynamic_tlas);
        let triangle_arena = st.mesh_tris_buf.buffer;

        unsafe {
            device.reset_fences(&[self.fence])?;
            device.reset_command_buffer(self.cmd, vk::CommandBufferResetFlags::empty())?;
            device.begin_command_buffer(
                self.cmd,
                &vk::CommandBufferBeginInfo::default()
                    .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
            )?;
            device.cmd_reset_query_pool(self.cmd, self.qpool, 0, 11);
            device.cmd_write_timestamp(
                self.cmd,
                vk::PipelineStageFlags::TOP_OF_PIPE,
                self.qpool,
                0,
            );
            if !self.dgi_gpu_cleared {
                device.cmd_fill_buffer(self.cmd, self.dgi_probes_buf.buffer, 0, vk::WHOLE_SIZE, 0);
                device.cmd_fill_buffer(self.cmd, self.dgi_radiance_cache_buf.buffer, 0, vk::WHOLE_SIZE, 0);
                device.cmd_pipeline_barrier(
                    self.cmd,
                    vk::PipelineStageFlags::TRANSFER,
                    vk::PipelineStageFlags::COMPUTE_SHADER,
                    vk::DependencyFlags::empty(),
                    &[vk::MemoryBarrier::default()
                        .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                        .dst_access_mask(vk::AccessFlags::SHADER_READ | vk::AccessFlags::SHADER_WRITE)],
                    &[],
                    &[],
                );
                self.dgi_gpu_cleared = true;
            }

            if !dynamic_keys.is_empty() {
                let skin = skinning
                    .as_ref()
                    .context("Missing active dynamic skinning source")?;
                let gather = self
                    .dynamic_gather
                    .as_ref()
                    .context("Missing dynamic RTX gather pipeline")?;
                device.cmd_bind_pipeline(
                    self.cmd,
                    vk::PipelineBindPoint::COMPUTE,
                    skin.pipeline.pipeline,
                );
                for (key, _) in &dynamic_keys {
                    skin.source(&key.mesh_name, key.data_ptr)
                        .context("Missing dynamic mesh source")?
                        .record(skin.slot, self.cmd, skin.pipeline.layout)?;
                }
                device.cmd_pipeline_barrier(
                    self.cmd,
                    vk::PipelineStageFlags::COMPUTE_SHADER,
                    vk::PipelineStageFlags::COMPUTE_SHADER
                        | vk::PipelineStageFlags::ACCELERATION_STRUCTURE_BUILD_KHR
                        | vk::PipelineStageFlags::VERTEX_INPUT,
                    vk::DependencyFlags::empty(),
                    &[vk::MemoryBarrier::default()
                        .src_access_mask(vk::AccessFlags::SHADER_WRITE)
                        .dst_access_mask(
                            vk::AccessFlags::SHADER_READ
                                | vk::AccessFlags::VERTEX_ATTRIBUTE_READ
                                | vk::AccessFlags::ACCELERATION_STRUCTURE_READ_KHR,
                        )],
                    &[],
                    &[],
                );
                device.cmd_write_timestamp(
                    self.cmd,
                    vk::PipelineStageFlags::COMPUTE_SHADER,
                    self.qpool,
                    5,
                );
                for (key, offset) in &dynamic_keys {
                    let source = skin
                        .source(&key.mesh_name, key.data_ptr)
                        .context("Missing posed buffer")?;
                    let vertices = source.buffer(skin.slot);
                    let cached = self
                        .mesh_blas_cache
                        .get_mut(key)
                        .context("Dynamic BLAS was evicted before recording")?;
                    let dynamic = cached
                        .dynamic
                        .as_mut()
                        .context("Missing BLAS update metadata")?;
                    dynamic.bind(vertices, triangle_arena, *offset)?;
                    dynamic.record_gather(self.cmd, gather);
                    // The descriptor covers the arena; order gather writes before
                    // subsequent gather reads and ray shading.
                    device.cmd_pipeline_barrier(
                        self.cmd,
                        vk::PipelineStageFlags::COMPUTE_SHADER,
                        vk::PipelineStageFlags::COMPUTE_SHADER,
                        vk::DependencyFlags::empty(),
                        &[vk::MemoryBarrier::default()
                            .src_access_mask(vk::AccessFlags::SHADER_WRITE)
                            .dst_access_mask(
                                vk::AccessFlags::SHADER_READ | vk::AccessFlags::SHADER_WRITE,
                            )],
                        &[],
                        &[],
                    );
                }
                device.cmd_write_timestamp(
                    self.cmd,
                    vk::PipelineStageFlags::COMPUTE_SHADER,
                    self.qpool,
                    6,
                );
                device.cmd_pipeline_barrier(
                    self.cmd,
                    vk::PipelineStageFlags::COMPUTE_SHADER,
                    vk::PipelineStageFlags::ACCELERATION_STRUCTURE_BUILD_KHR,
                    vk::DependencyFlags::empty(),
                    &[],
                    &[],
                    &[],
                );
                for ((key, _), scratch_offset) in dynamic_keys.iter().zip(&dynamic_scratch_offsets)
                {
                    let vertices = skin
                        .source(&key.mesh_name, key.data_ptr)
                        .context("Missing posed buffer")?
                        .buffer(skin.slot);
                    let cached = self
                        .mesh_blas_cache
                        .get(key)
                        .context("Missing dynamic BLAS")?;
                    let dynamic = cached
                        .dynamic
                        .as_ref()
                        .context("Missing BLAS update metadata")?;
                    let geometry = [dynamic.geometry(bda(device, vertices))];
                    let update = dynamic.built && !skin.force_rebuild;
                    dynamic_builds += u32::from(!update);
                    dynamic_refits += u32::from(update);
                    let bi = [vk::AccelerationStructureBuildGeometryInfoKHR::default()
                        .ty(vk::AccelerationStructureTypeKHR::BOTTOM_LEVEL)
                        .flags(dynamic_geometry::DYNAMIC_BUILD_FLAGS)
                        .mode(if update {
                            vk::BuildAccelerationStructureModeKHR::UPDATE
                        } else {
                            vk::BuildAccelerationStructureModeKHR::BUILD
                        })
                        .src_acceleration_structure(if update {
                            cached.blas
                        } else {
                            vk::AccelerationStructureKHR::null()
                        })
                        .dst_acceleration_structure(cached.blas)
                        .geometries(&geometry)
                        .scratch_data(vk::DeviceOrHostAddressKHR {
                            device_address: scratch_addr + scratch_offset,
                        })];
                    let ranges = [vk::AccelerationStructureBuildRangeInfoKHR::default()
                        .primitive_count(cached.tri_count)];
                    as_loader.cmd_build_acceleration_structures(self.cmd, &bi, &[&ranges]);
                    // Complete the BLAS writes before downstream AS reads.
                    device.cmd_pipeline_barrier(
                        self.cmd,
                        vk::PipelineStageFlags::ACCELERATION_STRUCTURE_BUILD_KHR,
                        vk::PipelineStageFlags::ACCELERATION_STRUCTURE_BUILD_KHR
                            | vk::PipelineStageFlags::COMPUTE_SHADER,
                        vk::DependencyFlags::empty(),
                        &[vk::MemoryBarrier::default()
                            .src_access_mask(vk::AccessFlags::ACCELERATION_STRUCTURE_WRITE_KHR)
                            .dst_access_mask(
                                vk::AccessFlags::ACCELERATION_STRUCTURE_READ_KHR
                                    | vk::AccessFlags::ACCELERATION_STRUCTURE_WRITE_KHR,
                            )],
                        &[],
                        &[],
                    );
                }
            } else {
                for query in [5, 6] {
                    device.cmd_write_timestamp(
                        self.cmd,
                        vk::PipelineStageFlags::COMPUTE_SHADER,
                        self.qpool,
                        query,
                    );
                }
            }
            device.cmd_write_timestamp(
                self.cmd,
                vk::PipelineStageFlags::ACCELERATION_STRUCTURE_BUILD_KHR,
                self.qpool,
                7,
            );
            if need_tlas_cmd {
                let tg = [vk::AccelerationStructureGeometryKHR::default()
                    .geometry_type(vk::GeometryTypeKHR::INSTANCES)
                    .flags(vk::GeometryFlagsKHR::empty())
                    .geometry(vk::AccelerationStructureGeometryDataKHR {
                        instances: vk::AccelerationStructureGeometryInstancesDataKHR::default()
                            .array_of_pointers(false)
                            .data(vk::DeviceOrHostAddressConstKHR {
                                device_address: vk_inst_addr,
                            }),
                    })];
                let ti = vk::AccelerationStructureBuildGeometryInfoKHR::default()
                    .ty(vk::AccelerationStructureTypeKHR::TOP_LEVEL)
                    .flags(tlas_flags)
                    .mode(if build_tlas {
                        vk::BuildAccelerationStructureModeKHR::BUILD
                    } else {
                        vk::BuildAccelerationStructureModeKHR::UPDATE
                    })
                    .src_acceleration_structure(if build_tlas {
                        vk::AccelerationStructureKHR::null()
                    } else {
                        tlas_handle
                    })
                    .dst_acceleration_structure(tlas_handle)
                    .geometries(&tg)
                    .scratch_data(vk::DeviceOrHostAddressKHR {
                        device_address: scratch_addr + tlas_scratch_offset,
                    });
                let tr = [vk::AccelerationStructureBuildRangeInfoKHR::default()
                    .primitive_count(inst_count_gpu)];
                as_loader.cmd_build_acceleration_structures(self.cmd, &[ti], &[&tr]);
                let to_cs = [vk::MemoryBarrier::default()
                    .src_access_mask(vk::AccessFlags::ACCELERATION_STRUCTURE_WRITE_KHR)
                    .dst_access_mask(
                        vk::AccessFlags::ACCELERATION_STRUCTURE_READ_KHR
                            | vk::AccessFlags::SHADER_READ,
                    )];
                device.cmd_pipeline_barrier(
                    self.cmd,
                    vk::PipelineStageFlags::ACCELERATION_STRUCTURE_BUILD_KHR,
                    vk::PipelineStageFlags::COMPUTE_SHADER,
                    vk::DependencyFlags::empty(),
                    &to_cs,
                    &[],
                    &[],
                );
            }
            device.cmd_write_timestamp(
                self.cmd,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                self.qpool,
                1,
            );

            if use_probes {
                let dgi_cs_barrier = [vk::MemoryBarrier::default()
                    .src_access_mask(vk::AccessFlags::SHADER_WRITE)
                    .dst_access_mask(vk::AccessFlags::SHADER_READ | vk::AccessFlags::SHADER_WRITE)];
                // 1. Maintain Shared World-Space Radiance Cache (`WS14`: evict expired & dirty-AABB cells)
                if eff_dgi_settings.radiance_cache_enabled {
                    device.cmd_bind_pipeline(
                        self.cmd,
                        vk::PipelineBindPoint::COMPUTE,
                        self.dgi_rc_maint_pipeline.2,
                    );
                    device.cmd_bind_descriptor_sets(
                        self.cmd,
                        vk::PipelineBindPoint::COMPUTE,
                        self.dgi_rc_maint_pipeline.1,
                        0,
                        &[self.dsets[4]],
                        &[],
                    );
                    device.cmd_dispatch(self.cmd, (crate::dragon_gi::RADIANCE_CACHE_CELLS as u32) / 256, 1, 1);
                    device.cmd_pipeline_barrier(
                        self.cmd,
                        vk::PipelineStageFlags::COMPUTE_SHADER,
                        vk::PipelineStageFlags::COMPUTE_SHADER,
                        vk::DependencyFlags::empty(),
                        &dgi_cs_barrier,
                        &[],
                        &[],
                    );
                }
                // 2. GPU-driven Toroidal Clipmap Scroll, Classification & Adaptive Priority Scheduling (`WS07/WS08/WS10/WS13/WS40`)
                let total_vol_probes = dgi_header.counts[0] * (crate::dragon_gi::PROBES_PER_VOLUME as u32);
                if total_vol_probes > 0 {
                    device.cmd_bind_pipeline(
                        self.cmd,
                        vk::PipelineBindPoint::COMPUTE,
                        self.dgi_sched_pipeline.2,
                    );
                    device.cmd_bind_descriptor_sets(
                        self.cmd,
                        vk::PipelineBindPoint::COMPUTE,
                        self.dgi_sched_pipeline.1,
                        0,
                        &[self.dsets[4]],
                        &[],
                    );
                    device.cmd_dispatch(self.cmd, total_vol_probes.div_ceil(64), 1, 1);
                    device.cmd_pipeline_barrier(
                        self.cmd,
                        vk::PipelineStageFlags::COMPUTE_SHADER,
                        vk::PipelineStageFlags::DRAW_INDIRECT | vk::PipelineStageFlags::COMPUTE_SHADER,
                        vk::DependencyFlags::empty(),
                        &[vk::MemoryBarrier::default()
                            .src_access_mask(vk::AccessFlags::SHADER_WRITE)
                            .dst_access_mask(
                                vk::AccessFlags::INDIRECT_COMMAND_READ
                                    | vk::AccessFlags::SHADER_READ
                                    | vk::AccessFlags::SHADER_WRITE,
                            )],
                        &[],
                        &[],
                    );
                    // 3. Indirect Warp-Cooperative Hardware RayQuery Probe Update + Relocation (`WS05/WS06/WS11/WS40`)
                    device.cmd_bind_pipeline(
                        self.cmd,
                        vk::PipelineBindPoint::COMPUTE,
                        self.probe_pipeline.2,
                    );
                    device.cmd_bind_descriptor_sets(
                        self.cmd,
                        vk::PipelineBindPoint::COMPUTE,
                        self.probe_pipeline.1,
                        0,
                        &[self.dsets[0]],
                        &[],
                    );
                    device.cmd_dispatch_indirect(self.cmd, self.dgi_schedule_buf.buffer, 0);
                    device.cmd_pipeline_barrier(
                        self.cmd,
                        vk::PipelineStageFlags::COMPUTE_SHADER,
                        vk::PipelineStageFlags::COMPUTE_SHADER,
                        vk::DependencyFlags::empty(),
                        &dgi_cs_barrier,
                        &[],
                        &[],
                    );
                }
            }
            device.cmd_write_timestamp(
                self.cmd,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                self.qpool,
                8,
            );
            device.cmd_bind_pipeline(self.cmd, vk::PipelineBindPoint::COMPUTE, self.rt_pipe);
            device.cmd_bind_descriptor_sets(
                self.cmd,
                vk::PipelineBindPoint::COMPUTE,
                self.rt_pl,
                0,
                &[self.dsets[0]],
                &[],
            );
            device.cmd_dispatch(self.cmd, gx, gy, 1);
            let cs_b = [vk::MemoryBarrier::default()
                .src_access_mask(vk::AccessFlags::SHADER_WRITE)
                .dst_access_mask(vk::AccessFlags::SHADER_READ | vk::AccessFlags::SHADER_WRITE)];
            device.cmd_pipeline_barrier(
                self.cmd,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::DependencyFlags::empty(),
                &cs_b,
                &[],
                &[],
            );
            if use_probes || matches!(dgi_dbg_code, 6 | 13 | 26..=33 | 41) {
                device.cmd_bind_pipeline(
                    self.cmd,
                    vk::PipelineBindPoint::COMPUTE,
                    self.dgi_apply_pipeline.2,
                );
                device.cmd_bind_descriptor_sets(
                    self.cmd,
                    vk::PipelineBindPoint::COMPUTE,
                    self.dgi_apply_pipeline.1,
                    0,
                    &[self.dsets[5]],
                    &[],
                );
                device.cmd_dispatch(self.cmd, gx, gy, 1);
                device.cmd_pipeline_barrier(
                    self.cmd,
                    vk::PipelineStageFlags::COMPUTE_SHADER,
                    vk::PipelineStageFlags::COMPUTE_SHADER,
                    vk::DependencyFlags::empty(),
                    &cs_b,
                    &[],
                    &[],
                );
            }
            device.cmd_write_timestamp(
                self.cmd,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                self.qpool,
                2,
            );

            device.cmd_bind_pipeline(self.cmd, vk::PipelineBindPoint::COMPUTE, self.temp_pipe);
            device.cmd_bind_descriptor_sets(
                self.cmd,
                vk::PipelineBindPoint::COMPUTE,
                self.temp_pl,
                0,
                &[self.dsets[1]],
                &[],
            );
            device.cmd_dispatch(self.cmd, gx, gy, 1);
            device.cmd_pipeline_barrier(
                self.cmd,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::DependencyFlags::empty(),
                &cs_b,
                &[],
                &[],
            );
            // M48 WS29 signal separation: ReSTIR DI owns its temporal/spatial reuse, so its contribution is added to the
            // DENOISED radiance after SVGF (never to the SVGF history: sparse, heavy-weight samples would be clipped by
            // the history/variance clamps, which measured as a -24% energy loss vs a -1.2% estimator bias).
            device.cmd_write_timestamp(
                self.cmd,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                self.qpool,
                9,
            );
            if restir_active {
                let rs_barrier = [vk::MemoryBarrier::default()
                    .src_access_mask(vk::AccessFlags::SHADER_WRITE)
                    .dst_access_mask(vk::AccessFlags::SHADER_READ | vk::AccessFlags::SHADER_WRITE)];
                let rs_gx = width.div_ceil(8);
                let rs_gy = height.div_ceil(8);
                let sequence: &[&(vk::DescriptorSetLayout, vk::PipelineLayout, vk::Pipeline, vk::ShaderModule)] =
                    if restir_mode == crate::restir_di::RestirDiMode::Reference {
                        &[&self.restir_reference_pipeline]
                    } else {
                        &[&self.restir_temporal_pipeline, &self.restir_spatial_pipeline]
                    };
                for pipe in sequence {
                    device.cmd_bind_pipeline(self.cmd, vk::PipelineBindPoint::COMPUTE, pipe.2);
                    device.cmd_bind_descriptor_sets(
                        self.cmd,
                        vk::PipelineBindPoint::COMPUTE,
                        pipe.1,
                        0,
                        &[self.dsets[6]],
                        &[],
                    );
                    device.cmd_dispatch(self.cmd, rs_gx, rs_gy, 1);
                    device.cmd_pipeline_barrier(
                        self.cmd,
                        vk::PipelineStageFlags::COMPUTE_SHADER,
                        vk::PipelineStageFlags::COMPUTE_SHADER,
                        vk::DependencyFlags::empty(),
                        &rs_barrier,
                        &[],
                        &[],
                    );
                }
            }
            device.cmd_write_timestamp(
                self.cmd,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                self.qpool,
                10,
            );
            device.cmd_write_timestamp(
                self.cmd,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                self.qpool,
                3,
            );

            device.cmd_bind_pipeline(self.cmd, vk::PipelineBindPoint::COMPUTE, self.res_pipe);
            device.cmd_bind_descriptor_sets(
                self.cmd,
                vk::PipelineBindPoint::COMPUTE,
                self.res_pl,
                0,
                &[self.dsets[2]],
                &[],
            );
            device.cmd_dispatch(self.cmd, gx, gy, 1);
            device.cmd_write_timestamp(
                self.cmd,
                vk::PipelineStageFlags::BOTTOM_OF_PIPE,
                self.qpool,
                4,
            );

            let post_resolve_barriers = [
                vk::BufferMemoryBarrier::default()
                    .src_access_mask(vk::AccessFlags::SHADER_WRITE)
                    .dst_access_mask(vk::AccessFlags::TRANSFER_READ | vk::AccessFlags::SHADER_READ)
                    .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                    .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                    .buffer(targets.bgra_out.buffer)
                    .size(targets.bgra_out.size),
                vk::BufferMemoryBarrier::default()
                    .src_access_mask(vk::AccessFlags::SHADER_WRITE)
                    .dst_access_mask(vk::AccessFlags::TRANSFER_READ)
                    .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                    .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                    .buffer(targets.denoised_fp16.buffer)
                    .size(targets.denoised_fp16.size),
                vk::BufferMemoryBarrier::default()
                    .src_access_mask(vk::AccessFlags::SHADER_WRITE)
                    .dst_access_mask(vk::AccessFlags::TRANSFER_READ)
                    .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                    .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                    .buffer(targets.albedo_fp16.buffer)
                    .size(targets.albedo_fp16.size),
                vk::BufferMemoryBarrier::default()
                    .src_access_mask(vk::AccessFlags::SHADER_WRITE)
                    .dst_access_mask(vk::AccessFlags::SHADER_READ)
                    .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                    .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                    .buffer(targets.hit_positions.buffer)
                    .size(targets.hit_positions.size),
                vk::BufferMemoryBarrier::default()
                    .src_access_mask(vk::AccessFlags::SHADER_WRITE)
                    .dst_access_mask(vk::AccessFlags::HOST_READ)
                    .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                    .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                    .buffer(self.ray_counter_buf.buffer)
                    .size(self.ray_counter_buf.size),
                vk::BufferMemoryBarrier::default()
                    .src_access_mask(vk::AccessFlags::SHADER_WRITE)
                    .dst_access_mask(vk::AccessFlags::HOST_READ)
                    .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                    .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                    .buffer(self.dgi_schedule_buf.buffer)
                    .size(80),
                vk::BufferMemoryBarrier::default()
                    .src_access_mask(vk::AccessFlags::SHADER_WRITE)
                    .dst_access_mask(vk::AccessFlags::HOST_READ)
                    .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                    .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                    .buffer(self.restir_stats_buf.buffer)
                    .size(64),
            ];
            device.cmd_pipeline_barrier(
                self.cmd,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::PipelineStageFlags::TRANSFER
                    | vk::PipelineStageFlags::COMPUTE_SHADER
                    | vk::PipelineStageFlags::HOST,
                vk::DependencyFlags::empty(),
                &[],
                &post_resolve_barriers,
                &[],
            );

            device.end_command_buffer(self.cmd)?;
            device.queue_submit(
                graphics_queue,
                &[vk::SubmitInfo::default().command_buffers(&[self.cmd])],
                self.fence,
            )?;
            device
                .wait_for_fences(&[self.fence], true, 15_000_000_000)
                .context("Wait for RTX frame")?;
        }

        if need_tlas_cmd {
            self.tlas_state
                .as_mut()
                .context("missing completed TLAS")?
                .need_gpu_tlas_build = false;
        }
        for (key, _) in &dynamic_keys {
            self.mesh_blas_cache
                .get_mut(key)
                .unwrap()
                .dynamic
                .as_mut()
                .unwrap()
                .built = true;
        }
        let mut ts = [0u64; 11];
        unsafe {
            device.get_query_pool_results(
                self.qpool,
                0,
                &mut ts,
                vk::QueryResultFlags::TYPE_64 | vk::QueryResultFlags::WAIT,
            )?;
        }
        let to_ms = |a: u64, b: u64| {
            b.saturating_sub(a) as f64 * (timestamp_period_ns as f64) / 1_000_000.0
        };
        let build_ms = to_ms(ts[0], ts[1]);
        let dgi_ms = to_ms(ts[1], ts[8]);
        let rt_ms = to_ms(ts[8], ts[2]);
        let restir_ms = to_ms(ts[9], ts[10]);
        let temp_ms_total = to_ms(ts[2], ts[3]);
        let temp_ms = (temp_ms_total - to_ms(ts[9], ts[10])).max(0.0);
        let res_ms = to_ms(ts[3], ts[4]);
        let total_ms = to_ms(ts[0], ts[4]);
        if use_probes && dgi_ms > 0.0 {
            self.last_dgi_gpu_ms = Some(dgi_ms as f32);
        }

        let mut restir_telem = crate::restir_di::RestirDiTelemetry {
            mode: restir_mode.gpu_code(),
            tail_lights_registered: tail_registered,
            tail_lights_uploaded: if restir_active { tail_count } else { 0 },
            tail_lights_dropped_traditional: if restir_mode == crate::restir_di::RestirDiMode::Off {
                tail_registered
            } else {
                0
            },
            gpu_ms: if restir_active { restir_ms as f32 } else { 0.0 },
            history_valid: restir_hist_valid,
            grid_enabled: restir_active && self.restir_grid.is_some(),
            grid_cells_total: self.restir_grid_stats.cells_total,
            grid_cells_occupied: self.restir_grid_stats.cells_occupied,
            grid_index_entries: self.restir_grid_stats.index_entries,
            grid_max_lights_per_cell: self.restir_grid_stats.max_lights_per_cell,
            grid_avg_lights_per_occupied_cell: self.restir_grid_stats.avg_lights_per_occupied_cell,
            ..Default::default()
        };
        if restir_active {
            if let Some(sb) = self.restir_stats_buf.allocation.as_ref().and_then(|a| a.mapped_slice()) {
                let rd = |i: usize| u32::from_le_bytes([sb[i * 4], sb[i * 4 + 1], sb[i * 4 + 2], sb[i * 4 + 3]]);
                restir_telem.pixels_processed = rd(0);
                restir_telem.rays_traced = rd(1);
                restir_telem.temporal_reuse_hits = rd(2);
                restir_telem.spatial_samples_accepted = rd(3);
                restir_telem.occluded_final_samples = rd(4);
                restir_telem.pixels_shaded = rd(6);
                restir_telem.rays_per_pixel =
                    restir_telem.rays_traced as f32 / ((width as f32) * (height as f32)).max(1.0);
            }
        }
        self.restir_ran_last = restir_active && restir_mode == crate::restir_di::RestirDiMode::Restir;
        self.restir_last_tail_count = tail_count;
        self.last_restir = restir_telem;

        let mut dgi_telem = self.dragon_gi_ctrl.last_telemetry;
        if let Some(sb_bytes) = self
            .dgi_schedule_buf
            .allocation
            .as_ref()
            .and_then(|a| a.mapped_slice())
        {
            let rd_u32 = |word_idx: usize| -> u32 {
                let o = word_idx * 4;
                u32::from_le_bytes([sb_bytes[o], sb_bytes[o + 1], sb_bytes[o + 2], sb_bytes[o + 3]])
            };
            dgi_telem.scheduled_probes_this_frame = rd_u32(0);
            dgi_telem.active_probes = rd_u32(4);
            dgi_telem.relocated_probes = rd_u32(5);
            dgi_telem.inside_geometry_probes = rd_u32(6);
            dgi_telem.inactive_probes = rd_u32(7);
            dgi_telem.recently_invalidated_probes = rd_u32(8);
            dgi_telem.pending_update_probes = rd_u32(9);
            dgi_telem.high_priority_probes = rd_u32(10);
            dgi_telem.low_priority_probes = rd_u32(11);
            dgi_telem.probe_rays_traced = rd_u32(12);
            dgi_telem.probe_rays_saved_by_classification = rd_u32(13);
            dgi_telem.radiance_cache_hits = rd_u32(16);
            dgi_telem.radiance_cache_misses = rd_u32(17);
            dgi_telem.radiance_cache_active_cells = rd_u32(18);
            dgi_telem.radiance_cache_evicted_cells = rd_u32(19);
            dgi_telem.smoothed_gi_gpu_ms = self.dragon_gi_ctrl.scheduler.smoothed_gi_gpu_ms;
            self.dragon_gi_ctrl.last_telemetry = dgi_telem;
        }

        let actual_rays: u64 = self
            .ray_counter_buf
            .allocation
            .as_ref()
            .and_then(|a| a.mapped_slice())
            .map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]) as u64)
            .unwrap_or(0);
        let actual_texture_samples: u64 = self
            .ray_counter_buf
            .allocation
            .as_ref()
            .and_then(|a| a.mapped_slice())
            .map(|s| u32::from_le_bytes([s[4], s[5], s[6], s[7]]) as u64)
            .unwrap_or(0);
        let rejected_alpha_candidates: u64 = self
            .ray_counter_buf
            .allocation
            .as_ref()
            .and_then(|a| a.mapped_slice())
            .map(|s| u32::from_le_bytes([s[8], s[9], s[10], s[11]]) as u64)
            .unwrap_or(0);

        if let Some(out_path) = save_png_path {
            let byte_len = (width as usize) * (height as usize) * 4;
            let zero = vec![0u8; byte_len];
            let staging = unsafe {
                mem.create_host_buffer(
                    device,
                    "prod_png_readback",
                    &zero,
                    vk::BufferUsageFlags::TRANSFER_DST,
                )?
            };
            unsafe {
                device.reset_fences(&[self.fence])?;
                device.reset_command_buffer(self.cmd, vk::CommandBufferResetFlags::empty())?;
                device.begin_command_buffer(
                    self.cmd,
                    &vk::CommandBufferBeginInfo::default()
                        .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
                )?;
                let copy_reg = [vk::BufferCopy::default().size(byte_len as u64)];
                device.cmd_copy_buffer(
                    self.cmd,
                    targets.bgra_out.buffer,
                    staging.buffer,
                    &copy_reg,
                );
                let staging_to_host = [vk::BufferMemoryBarrier::default()
                    .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                    .dst_access_mask(vk::AccessFlags::HOST_READ)
                    .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                    .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                    .buffer(staging.buffer)
                    .size(byte_len as u64)];
                device.cmd_pipeline_barrier(
                    self.cmd,
                    vk::PipelineStageFlags::TRANSFER,
                    vk::PipelineStageFlags::HOST,
                    vk::DependencyFlags::empty(),
                    &[],
                    &staging_to_host,
                    &[],
                );
                device.end_command_buffer(self.cmd)?;
                device.queue_submit(
                    graphics_queue,
                    &[vk::SubmitInfo::default().command_buffers(&[self.cmd])],
                    self.fence,
                )?;
                device.wait_for_fences(&[self.fence], true, 15_000_000_000)?;
            }
            if let Some(bgra) = staging.allocation.as_ref().and_then(|a| a.mapped_slice()) {
                let mut rgba = vec![0u8; byte_len];
                for (dst, src) in rgba
                    .chunks_exact_mut(4)
                    .zip(bgra[..byte_len].chunks_exact(4))
                {
                    dst[0] = src[2];
                    dst[1] = src[1];
                    dst[2] = src[0];
                    dst[3] = 255;
                }
                if let Some(p) = out_path.parent() {
                    let _ = std::fs::create_dir_all(p);
                }
                if let Some(img) = image::RgbaImage::from_raw(width, height, rgba) {
                    let _ = img.save(out_path);
                }
            }
            unsafe { mem.free_buffer_immediate(device, staging) };
        }

        let st_ref = self.tlas_state.as_ref().unwrap();
        let blas_uncompacted_bytes: u64 = self
            .mesh_blas_cache
            .values()
            .map(|c| c.uncompacted_bytes)
            .sum();
        let blas_compacted_bytes: u64 = self
            .mesh_blas_cache
            .values()
            .map(|c| c.compacted_bytes)
            .sum();
        let scratch_pool_bytes = self.scratch_pool.as_ref().map_or(0, |b| b.size);
        let tex_vram: u64 = self
            .texture_images
            .values()
            .map(|t| t.size_bytes)
            .sum::<u64>()
            + self.hdri_image.as_ref().map_or(0, |h| h.size_bytes);
        let inst_mat_light_bytes = st_ref.vk_inst_buf.size
            + st_ref.rtx_inst_buf.size
            + st_ref.materials_buf.size
            + self.lights_buf.size;

        let profiler = RtxProfilerTelemetry {
            blas_unique_count: self.mesh_blas_cache.len() as u32,
            tlas_count: 1,
            tlas_instance_count: st_ref.ent_count,
            shared_mesh_count: st_ref.shared_mesh_count,
            unique_mesh_triangles: st_ref.unique_tri_count,
            instanced_scene_triangles: st_ref.instanced_tri_count,
            geometry_duplication_ratio: st_ref.instanced_tri_count as f32
                / st_ref.unique_tri_count.max(1) as f32,
            blas_uncompacted_bytes,
            blas_compacted_bytes,
            blas_compaction_ratio: if blas_uncompacted_bytes > 0 {
                blas_compacted_bytes as f32 / blas_uncompacted_bytes as f32
            } else {
                1.0
            },
            tlas_bytes: st_ref.tlas_buf.size,
            mesh_tri_arena_bytes: st_ref.mesh_tris_buf.size,
            instance_material_light_bytes: inst_mat_light_bytes,
            scratch_pool_bytes,
            texture_vram_bytes: tex_vram,
            render_target_vram_bytes: targets.vram_bytes,
            blas_cache_hits: self.blas_cache_hits_total,
            blas_cache_misses: self.blas_cache_misses_total,
            active_local_lights: light_count as u32,
            update_tier: tier_label.to_string(),
            cpu_prepare_ms,
            last_blas_build_cpu_ms: self.last_blas_build_cpu_ms,
            gpu_tlas_build_ms: build_ms,
            gpu_rayquery_ms: rt_ms,
            gpu_temporal_denoise_ms: temp_ms,
            gpu_hdr_resolve_ms: res_ms,
            gpu_total_ms: total_ms,
        };

        let dynamic_input_bytes: u64 = self
            .mesh_blas_cache
            .values()
            .filter_map(|entry| {
                entry
                    .dynamic
                    .as_ref()
                    .map(dynamic_geometry::DynamicBlasGeometry::buffer_bytes)
            })
            .sum();
        let accel_vram = blas_compacted_bytes
            + dynamic_input_bytes
            + st_ref.tlas_buf.size
            + st_ref.mesh_tris_buf.size
            + inst_mat_light_bytes
            + scratch_pool_bytes;

        let metrics = RtxProductionFrameMetrics {
            temporal_reset_for_lighting,
            dynamic_blas_builds: dynamic_builds,
            dynamic_blas_refits: dynamic_refits,
            width,
            height,
            dispatch_groups: [gx, gy],
            scene_triangles: st_ref.instanced_tri_count,
            scene_entities: st_ref.ent_count,
            blas_rebuilt_this_frame: built_blas,
            tlas_updated_this_frame: (scheduled_tlas || need_tlas_cmd) && !built_blas,
            gpu_blas_tlas_ms: build_ms,
            gpu_skin_morph_ms: if dynamic_keys.is_empty() {
                0.0
            } else {
                to_ms(ts[0], ts[5])
            },
            gpu_attribute_gather_ms: if dynamic_keys.is_empty() {
                0.0
            } else {
                to_ms(ts[5], ts[6])
            },
            gpu_dynamic_blas_ms: if dynamic_keys.is_empty() {
                0.0
            } else {
                to_ms(ts[6], ts[7])
            },
            gpu_tlas_ms: if need_tlas_cmd {
                to_ms(ts[7], ts[1])
            } else {
                0.0
            },
            gpu_rayquery_ms: rt_ms,
            gpu_temporal_denoise_ms: temp_ms,
            gpu_hdr_resolve_ms: res_ms,
            gpu_total_ms: total_ms,
            gpu_actual_rays_traced: actual_rays,
            updated_probe_count: dgi_telem.scheduled_probes_this_frame,
            gpu_dragon_gi_ms: dgi_ms,
            dragon_gi: dgi_telem,
            restir_di: restir_telem,
            gpu_texture_samples: actual_texture_samples,
            gpu_rejected_alpha_candidates: rejected_alpha_candidates,
            gpu_texture_vram_bytes: tex_vram,
            actual_rays_per_pixel: actual_rays as f64 / ((width as f64) * (height as f64)).max(1.0),
            device_local_vram_bytes: targets.vram_bytes
                + accel_vram
                + tex_vram
                + self.dgi_probes_buf.size
                + self.dgi_radiance_cache_buf.size,
            blas_tlas_vram_bytes: blas_compacted_bytes + st_ref.tlas_buf.size,
            frame_index: self.frame_index,
            hdr_format: "FP16_PACKED_DEMOD_SHARED_BLAS_COMPACTED (8 B/px)".to_string(),
            scene_parity: st_ref.parity.clone(),
            profiler: profiler.clone(),
        };
        self.prev_view_proj = curr_vp;
        self.previous_lighting_signature = lighting_signature;
        self.prev_cam_pos = camera.position;
        self.prev_fov = Some(camera.fov_degrees);
        self.frame_index = self.frame_index.wrapping_add(1);
        self.last_profiler = profiler;
        self.last_probe_dispatch = use_probes;
        self.last_probe_cell = use_probes.then_some(probe_cell);
        self.last_metrics = metrics.clone();
        Ok(metrics)
    }

    fn decode_f16(h: u16) -> f32 {
        let sign = ((h >> 15) as u32) << 31;
        let exp = ((h >> 10) & 0x1f) as u32;
        let mant = (h & 0x03ff) as u32;
        let bits = if exp == 0 {
            if mant == 0 {
                sign
            } else {
                let mut m = mant;
                let mut e = 127 - 14;
                while (m & 0x0400) == 0 {
                    m <<= 1;
                    e -= 1;
                }
                m &= 0x03ff;
                sign | (e << 23) | (m << 13)
            }
        } else if exp == 31 {
            sign | 0x7f80_0000 | (mant << 13)
        } else {
            sign | ((exp + 127 - 15) << 23) | (mant << 13)
        };
        f32::from_bits(bits)
    }

    /// Diagnostic only: read actual ray hits, the shading normal in SVGF, and
    /// raw radiance before denoising. No readback is needed by the frame loop.
    pub(super) fn readback_hit(
        &self,
        device: &ash::Device,
        queue: vk::Queue,
        mem: &mut VulkanMemoryManager,
        x: u32,
        y: u32,
    ) -> Result<Option<RtxHitSample>> {
        let targets = self.targets.as_ref().context("RTX targets unavailable")?;
        anyhow::ensure!(
            x < targets.width && y < targets.height && self.frame_index != 0,
            "invalid RTX hit sample"
        );
        let pixel = u64::from(y) * u64::from(targets.width) + u64::from(x);
        let geometry = if (self.frame_index - 1) & 1 == 0 {
            targets.gbuf_a.buffer
        } else {
            targets.gbuf_b.buffer
        };
        let copy = [
            (targets.hit_positions.buffer, pixel * 16, 0, 16),
            (geometry, pixel * 16, 16, 16),
            (targets.hdr_fp16.buffer, pixel * 8, 32, 8),
        ];
        let staging = unsafe {
            mem.create_host_buffer(
                device,
                "rtx_hit_diagnostic",
                &[0; 40],
                vk::BufferUsageFlags::TRANSFER_DST,
            )?
        };
        let result = (|| unsafe {
            device.reset_command_buffer(self.cmd, vk::CommandBufferResetFlags::empty())?;
            device.begin_command_buffer(
                self.cmd,
                &vk::CommandBufferBeginInfo::default()
                    .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
            )?;
            device.cmd_pipeline_barrier(
                self.cmd,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::PipelineStageFlags::TRANSFER,
                vk::DependencyFlags::empty(),
                &[vk::MemoryBarrier::default()
                    .src_access_mask(vk::AccessFlags::SHADER_WRITE)
                    .dst_access_mask(vk::AccessFlags::TRANSFER_READ)],
                &[],
                &[],
            );
            for (buffer, src, dst, len) in copy {
                device.cmd_copy_buffer(
                    self.cmd,
                    buffer,
                    staging.buffer,
                    &[vk::BufferCopy::default()
                        .src_offset(src)
                        .dst_offset(dst)
                        .size(len)],
                );
            }
            device.cmd_pipeline_barrier(
                self.cmd,
                vk::PipelineStageFlags::TRANSFER,
                vk::PipelineStageFlags::HOST,
                vk::DependencyFlags::empty(),
                &[vk::MemoryBarrier::default()
                    .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                    .dst_access_mask(vk::AccessFlags::HOST_READ)],
                &[],
                &[],
            );
            device.end_command_buffer(self.cmd)?;
            device.reset_fences(&[self.fence])?;
            device.queue_submit(
                queue,
                &[vk::SubmitInfo::default().command_buffers(&[self.cmd])],
                self.fence,
            )?;
            device.wait_for_fences(&[self.fence], true, u64::MAX)?;
            let bytes = staging
                .allocation
                .as_ref()
                .and_then(|a| a.mapped_slice())
                .context("unmapped RTX sample")?;
            let word = |i: usize| u32::from_le_bytes(bytes[i..i + 4].try_into().unwrap());
            if f32::from_bits(word(12)) == 0.0 {
                return Ok(None);
            }
            let snorm = |bits: u32| (bits as i16 as f32 / 32767.0).max(-1.0);
            Ok(Some(RtxHitSample {
                position: [word(0), word(4), word(8)].map(f32::from_bits),
                normal: [snorm(word(16)), snorm(word(16) >> 16), snorm(word(20))],
                radiance: [word(32) as u16, (word(32) >> 16) as u16, word(36) as u16]
                    .map(Self::decode_f16),
                entity: word(28),
            }))
        })();
        unsafe { mem.free_buffer_immediate(device, staging) };
        result
    }

    /// Mandato 35 WS09/WS27: Pre-tonemap scene-linear HDR full-image readback (`denoised_fp16 * albedo_fp16`)
    /// enabling direct radiometric comparison against `PtScene::render_hdr_linear_with_seed`!
    pub(crate) fn readback_hdr_full_linear(
        &self,
        device: &ash::Device,
        graphics_queue: vk::Queue,
        mem: &mut VulkanMemoryManager,
    ) -> Result<(u32, u32, Vec<[f32; 3]>, usize)> {
        self.readback_hdr_full_linear_src(device, graphics_queue, mem, false)
    }

    /// `raw = true` reads the pre-denoiser `hdr_fp16` (noisy radiance incl. ReSTIR DI), `false` the denoised image.
    pub(crate) fn readback_hdr_full_linear_src(
        &self,
        device: &ash::Device,
        graphics_queue: vk::Queue,
        mem: &mut VulkanMemoryManager,
        raw: bool,
    ) -> Result<(u32, u32, Vec<[f32; 3]>, usize)> {
        let targets = self
            .targets
            .as_ref()
            .context("RTX targets not initialized")?;
        let (width, height) = (targets.width, targets.height);
        let px_count = (width as usize) * (height as usize);
        let byte_len = px_count * 8;
        let zero = vec![0u8; byte_len];
        let st_hdr = unsafe {
            mem.create_host_buffer(
                device,
                "hdr_full_linear_rb",
                &zero,
                vk::BufferUsageFlags::TRANSFER_DST,
            )?
        };
        let st_alb = unsafe {
            mem.create_host_buffer(
                device,
                "alb_full_linear_rb",
                &zero,
                vk::BufferUsageFlags::TRANSFER_DST,
            )?
        };
        unsafe {
            device.reset_fences(&[self.fence])?;
            device.reset_command_buffer(self.cmd, vk::CommandBufferResetFlags::empty())?;
            device.begin_command_buffer(
                self.cmd,
                &vk::CommandBufferBeginInfo::default()
                    .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
            )?;
            let copy_reg = [vk::BufferCopy::default().size(byte_len as u64)];
            device.cmd_copy_buffer(
                self.cmd,
                if raw { targets.hdr_fp16.buffer } else { targets.denoised_fp16.buffer },
                st_hdr.buffer,
                &copy_reg,
            );
            device.cmd_copy_buffer(
                self.cmd,
                targets.albedo_fp16.buffer,
                st_alb.buffer,
                &copy_reg,
            );
            let hdr_to_host = [
                vk::BufferMemoryBarrier::default()
                    .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                    .dst_access_mask(vk::AccessFlags::HOST_READ)
                    .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                    .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                    .buffer(st_hdr.buffer)
                    .size(byte_len as u64),
                vk::BufferMemoryBarrier::default()
                    .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                    .dst_access_mask(vk::AccessFlags::HOST_READ)
                    .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                    .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                    .buffer(st_alb.buffer)
                    .size(byte_len as u64),
            ];
            device.cmd_pipeline_barrier(
                self.cmd,
                vk::PipelineStageFlags::TRANSFER,
                vk::PipelineStageFlags::HOST,
                vk::DependencyFlags::empty(),
                &[],
                &hdr_to_host,
                &[],
            );
            device.end_command_buffer(self.cmd)?;
            device.queue_submit(
                graphics_queue,
                &[vk::SubmitInfo::default().command_buffers(&[self.cmd])],
                self.fence,
            )?;
            device.wait_for_fences(&[self.fence], true, 15_000_000_000)?;
        }

        let mut out = vec![[0.0f32; 3]; px_count];
        let mut nan_inf = 0usize;
        if let (Some(hb), Some(ab)) = (
            st_hdr.allocation.as_ref().and_then(|a| a.mapped_slice()),
            st_alb.allocation.as_ref().and_then(|a| a.mapped_slice()),
        ) {
            for i in 0..px_count {
                let off = i * 8;
                let hr = Self::decode_f16(u16::from_le_bytes([hb[off], hb[off + 1]]));
                let hg = Self::decode_f16(u16::from_le_bytes([hb[off + 2], hb[off + 3]]));
                let hbl = Self::decode_f16(u16::from_le_bytes([hb[off + 4], hb[off + 5]]));
                let ar = Self::decode_f16(u16::from_le_bytes([ab[off], ab[off + 1]]));
                let ag = Self::decode_f16(u16::from_le_bytes([ab[off + 2], ab[off + 3]]));
                let abl = Self::decode_f16(u16::from_le_bytes([ab[off + 4], ab[off + 5]]));
                let aw = Self::decode_f16(u16::from_le_bytes([ab[off + 6], ab[off + 7]]));
                let mult = if aw > 0.5 {
                    [ar.max(0.0), ag.max(0.0), abl.max(0.0)]
                } else {
                    [1.0, 1.0, 1.0]
                };
                let rgb = [hr * mult[0], hg * mult[1], hbl * mult[2]];
                if !rgb[0].is_finite() || !rgb[1].is_finite() || !rgb[2].is_finite() {
                    nan_inf += 1;
                } else {
                    out[i] = [rgb[0].max(0.0), rgb[1].max(0.0), rgb[2].max(0.0)];
                }
            }
        }
        unsafe {
            mem.free_buffer_immediate(device, st_hdr);
            mem.free_buffer_immediate(device, st_alb);
        }
        Ok((width, height, out, nan_inf))
    }

    pub(crate) fn readback_hdr_patch_linear(
        &self,
        device: &ash::Device,
        graphics_queue: vk::Queue,
        mem: &mut VulkanMemoryManager,
        cx_frac: f32,
        cy_frac: f32,
        half_radius_px: i32,
    ) -> Result<([f32; 3], f32, usize)> {
        let (width, height, pixels, nan_inf) =
            self.readback_hdr_full_linear(device, graphics_queue, mem)?;
        let cx = ((width as f32) * cx_frac) as i32;
        let cy = ((height as f32) * cy_frac) as i32;
        let mut sum = [0.0f64; 3];
        let mut count = 0u64;
        for dy in -half_radius_px..=half_radius_px {
            for dx in -half_radius_px..=half_radius_px {
                let x = (cx + dx).clamp(0, width as i32 - 1) as usize;
                let y = (cy + dy).clamp(0, height as i32 - 1) as usize;
                let c = pixels[y * (width as usize) + x];
                sum[0] += c[0] as f64;
                sum[1] += c[1] as f64;
                sum[2] += c[2] as f64;
                count += 1;
            }
        }
        let n = count.max(1) as f64;
        let rgb = [
            (sum[0] / n) as f32,
            (sum[1] / n) as f32,
            (sum[2] / n) as f32,
        ];
        let lum = crate::physical_lighting::linear_luminance(rgb);
        Ok((rgb, lum, nan_inf))
    }

    pub(crate) fn bgra_output_buffer(&self) -> Option<(vk::Buffer, u32, u32)> {
        self.targets
            .as_ref()
            .map(|t| (t.bgra_out.buffer, t.width, t.height))
    }

    pub(crate) fn tsr_output_buffer(&self) -> Option<(vk::Buffer, u32, u32)> {
        self.tsr_out_target
            .as_ref()
            .map(|(w, h, b)| (b.buffer, *w, *h))
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn render_frame_tsr_reconstructed(
        &mut self,
        instance: &ash::Instance,
        physical_device: vk::PhysicalDevice,
        device: &ash::Device,
        graphics_queue: vk::Queue,
        command_pool: vk::CommandPool,
        mem: &mut VulkanMemoryManager,
        timestamp_period_ns: f32,
        ctx: &EngineContext,
        camera: &Camera,
        settings: &RenderSettings,
        output_width: u32,
        output_height: u32,
        internal_scale: f32,
        sharpening: f32,
        budget: RayBudgetPreset,
        save_png_path: Option<&Path>,
    ) -> Result<RtxTsrReconstructedFrameMetrics> {
        let scale = internal_scale.clamp(0.50, 1.0);
        let int_w = ((output_width as f32 * scale).round() as u32).max(64);
        let int_h = ((output_height as f32 * scale).round() as u32).max(64);

        let tsr_cfg = crate::graphics_profiles::TemporalSuperResolutionConfig {
            internal_scale: scale,
            adaptive_sharpening: sharpening,
            ..Default::default()
        };
        let jitter = tsr_cfg.halton_jitter_px(self.frame_index);
        let mut jittered_cam = camera.clone();
        let dist = (camera.target - camera.position).length().max(0.5);
        let fov_scale = (camera.fov_degrees.to_radians() * 0.5).tan() * 2.0 * dist;
        let rig = crate::unified_scene::CanonicalCameraRig::from_camera(camera, int_w, int_h);
        jittered_cam.target += rig.right * (jitter[0] / int_w as f32 * fov_scale * rig.aspect)
            + rig.ortho_up * (jitter[1] / int_h as f32 * fov_scale);

        let internal_metrics = self.render_frame_device_local(
            instance,
            physical_device,
            device,
            graphics_queue,
            command_pool,
            mem,
            timestamp_period_ns,
            ctx,
            &jittered_cam,
            settings,
            int_w,
            int_h,
            budget,
            true,
            false,
            None,
            None,
        )?;

        let out_bytes = (output_width as u64) * (output_height as u64) * 4;
        let recreate_out = self
            .tsr_out_target
            .as_ref()
            .map(|(w, h, _)| *w != output_width || *h != output_height)
            .unwrap_or(true);
        if recreate_out {
            if let Some((_, _, old)) = self.tsr_out_target.take() {
                unsafe { mem.free_buffer_immediate(device, old) };
            }
            if let Some((_, _, old_h)) = self.tsr_history_target.take() {
                unsafe { mem.free_buffer_immediate(device, old_h) };
            }
            let buf = unsafe {
                mem.create_device_local_empty_buffer(
                    device,
                    "prod_tsr_high_bgra",
                    out_bytes.max(256),
                    vk::BufferUsageFlags::STORAGE_BUFFER | vk::BufferUsageFlags::TRANSFER_SRC,
                )?
            };
            let hbuf = unsafe {
                mem.create_device_local_empty_buffer(
                    device,
                    "prod_tsr_high_history_bgra",
                    out_bytes.max(256),
                    vk::BufferUsageFlags::STORAGE_BUFFER | vk::BufferUsageFlags::TRANSFER_DST,
                )?
            };
            self.tsr_out_target = Some((output_width, output_height, buf));
            self.tsr_history_target = Some((output_width, output_height, hbuf));
            self.tsr_history_valid = false;
        }

        let out_rig = crate::unified_scene::CanonicalCameraRig::from_camera(
            camera,
            output_width,
            output_height,
        );
        let curr_unjittered_vp = out_rig.projection_matrix_vulkan() * out_rig.view_matrix();
        let tsr_p = TsrParamsGpu {
            dims: [int_w, int_h, output_width, output_height],
            sharp_flags: [
                sharpening.clamp(0.0, 0.35),
                if self.tsr_history_valid { 1.0 } else { 0.0 },
                jitter[0],
                jitter[1],
            ],
            prev_view_proj: self.tsr_prev_vp.to_cols_array_2d(),
        };
        self.tsr_params_buf.write_mapped(bytemuck::bytes_of(&tsr_p));

        let targets_ref = self.targets.as_ref().context("internal targets missing")?;
        let low_buf = targets_ref.bgra_out.buffer;
        let low_hit_buf = targets_ref.hit_positions.buffer;
        let high_buf = self.tsr_out_target.as_ref().unwrap().2.buffer;
        let hist_buf = self.tsr_history_target.as_ref().unwrap().2.buffer;
        let high_size = self.tsr_out_target.as_ref().unwrap().2.size;

        let bi_cfg = [vk::DescriptorBufferInfo::default()
            .buffer(self.tsr_params_buf.buffer)
            .range(vk::WHOLE_SIZE)];
        let bi_low = [vk::DescriptorBufferInfo::default()
            .buffer(low_buf)
            .range(vk::WHOLE_SIZE)];
        let bi_high = [vk::DescriptorBufferInfo::default()
            .buffer(high_buf)
            .range(vk::WHOLE_SIZE)];
        let bi_hist = [vk::DescriptorBufferInfo::default()
            .buffer(hist_buf)
            .range(vk::WHOLE_SIZE)];
        let bi_hit = [vk::DescriptorBufferInfo::default()
            .buffer(low_hit_buf)
            .range(vk::WHOLE_SIZE)];
        let writes = [
            vk::WriteDescriptorSet::default()
                .dst_set(self.dsets[3])
                .dst_binding(0)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .buffer_info(&bi_cfg),
            vk::WriteDescriptorSet::default()
                .dst_set(self.dsets[3])
                .dst_binding(1)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .buffer_info(&bi_low),
            vk::WriteDescriptorSet::default()
                .dst_set(self.dsets[3])
                .dst_binding(2)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .buffer_info(&bi_high),
            vk::WriteDescriptorSet::default()
                .dst_set(self.dsets[3])
                .dst_binding(3)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .buffer_info(&bi_hist),
            vk::WriteDescriptorSet::default()
                .dst_set(self.dsets[3])
                .dst_binding(4)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .buffer_info(&bi_hit),
        ];
        unsafe { device.update_descriptor_sets(&writes, &[]) };

        let gx = output_width.div_ceil(8);
        let gy = output_height.div_ceil(8);
        unsafe {
            device.reset_fences(&[self.fence])?;
            device.reset_command_buffer(self.cmd, vk::CommandBufferResetFlags::empty())?;
            device.begin_command_buffer(
                self.cmd,
                &vk::CommandBufferBeginInfo::default()
                    .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
            )?;
            device.cmd_reset_query_pool(self.cmd, self.qpool, 0, 2);
            device.cmd_write_timestamp(
                self.cmd,
                vk::PipelineStageFlags::TOP_OF_PIPE,
                self.qpool,
                0,
            );
            device.cmd_bind_pipeline(self.cmd, vk::PipelineBindPoint::COMPUTE, self.tsr_pipe);
            device.cmd_bind_descriptor_sets(
                self.cmd,
                vk::PipelineBindPoint::COMPUTE,
                self.tsr_pl,
                0,
                &[self.dsets[3]],
                &[],
            );
            device.cmd_dispatch(self.cmd, gx, gy, 1);
            let to_transfer = [vk::BufferMemoryBarrier::default()
                .src_access_mask(vk::AccessFlags::SHADER_WRITE)
                .dst_access_mask(vk::AccessFlags::TRANSFER_READ)
                .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .buffer(high_buf)
                .size(high_size)];
            device.cmd_pipeline_barrier(
                self.cmd,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::PipelineStageFlags::TRANSFER,
                vk::DependencyFlags::empty(),
                &[],
                &to_transfer,
                &[],
            );
            let hist_copy = [vk::BufferCopy::default().size(out_bytes)];
            device.cmd_copy_buffer(self.cmd, high_buf, hist_buf, &hist_copy);
            let hist_to_shader = [vk::BufferMemoryBarrier::default()
                .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                .dst_access_mask(vk::AccessFlags::SHADER_READ)
                .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .buffer(hist_buf)
                .size(out_bytes)];
            device.cmd_pipeline_barrier(
                self.cmd,
                vk::PipelineStageFlags::TRANSFER,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::DependencyFlags::empty(),
                &[],
                &hist_to_shader,
                &[],
            );
            device.cmd_write_timestamp(
                self.cmd,
                vk::PipelineStageFlags::BOTTOM_OF_PIPE,
                self.qpool,
                1,
            );
            device.end_command_buffer(self.cmd)?;
            device.queue_submit(
                graphics_queue,
                &[vk::SubmitInfo::default().command_buffers(&[self.cmd])],
                self.fence,
            )?;
            device.wait_for_fences(&[self.fence], true, 15_000_000_000)?;
        }
        self.tsr_prev_vp = curr_unjittered_vp;
        self.tsr_history_valid = true;

        let mut ts = [0u64; 2];
        unsafe {
            device.get_query_pool_results(
                self.qpool,
                0,
                &mut ts,
                vk::QueryResultFlags::TYPE_64 | vk::QueryResultFlags::WAIT,
            )?;
        }
        let tsr_ms =
            ts[1].saturating_sub(ts[0]) as f64 * (timestamp_period_ns as f64) / 1_000_000.0;

        if let Some(out_path) = save_png_path {
            let byte_len = out_bytes as usize;
            let zero = vec![0u8; byte_len];
            let staging = unsafe {
                mem.create_host_buffer(
                    device,
                    "prod_tsr_png_readback",
                    &zero,
                    vk::BufferUsageFlags::TRANSFER_DST,
                )?
            };
            unsafe {
                device.reset_fences(&[self.fence])?;
                device.reset_command_buffer(self.cmd, vk::CommandBufferResetFlags::empty())?;
                device.begin_command_buffer(
                    self.cmd,
                    &vk::CommandBufferBeginInfo::default()
                        .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
                )?;
                let copy_reg = [vk::BufferCopy::default().size(out_bytes)];
                device.cmd_copy_buffer(self.cmd, high_buf, staging.buffer, &copy_reg);
                let tsr_to_host = [vk::BufferMemoryBarrier::default()
                    .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                    .dst_access_mask(vk::AccessFlags::HOST_READ)
                    .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                    .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                    .buffer(staging.buffer)
                    .size(out_bytes)];
                device.cmd_pipeline_barrier(
                    self.cmd,
                    vk::PipelineStageFlags::TRANSFER,
                    vk::PipelineStageFlags::HOST,
                    vk::DependencyFlags::empty(),
                    &[],
                    &tsr_to_host,
                    &[],
                );
                device.end_command_buffer(self.cmd)?;
                device.queue_submit(
                    graphics_queue,
                    &[vk::SubmitInfo::default().command_buffers(&[self.cmd])],
                    self.fence,
                )?;
                device.wait_for_fences(&[self.fence], true, 15_000_000_000)?;
            }
            if let Some(bgra) = staging.allocation.as_ref().and_then(|a| a.mapped_slice()) {
                let mut rgba = vec![0u8; byte_len];
                for (dst, src) in rgba
                    .chunks_exact_mut(4)
                    .zip(bgra[..byte_len].chunks_exact(4))
                {
                    dst[0] = src[2];
                    dst[1] = src[1];
                    dst[2] = src[0];
                    dst[3] = 255;
                }
                if let Some(p) = out_path.parent() {
                    let _ = std::fs::create_dir_all(p);
                }
                if let Some(img) = image::RgbaImage::from_raw(output_width, output_height, rgba) {
                    let _ = img.save(out_path);
                }
            }
            unsafe { mem.free_buffer_immediate(device, staging) };
        }

        let total_ms = internal_metrics.gpu_total_ms + tsr_ms;
        Ok(RtxTsrReconstructedFrameMetrics {
            internal_width: int_w,
            internal_height: int_h,
            output_width,
            output_height,
            internal_scale: scale,
            gpu_rtx_internal_ms: internal_metrics.gpu_total_ms,
            gpu_tsr_reconstruct_ms: tsr_ms,
            gpu_total_ms: total_ms,
            reconstructed_fps: 1000.0 / total_ms.max(0.001),
            internal_metrics,
        })
    }

    pub(crate) unsafe fn destroy(
        mut self,
        instance: &ash::Instance,
        device: &ash::Device,
        command_pool: vk::CommandPool,
        mem: &mut VulkanMemoryManager,
    ) {
        let as_loader = ash::khr::acceleration_structure::Device::new(instance, device);
        if let Some(old) = self.tlas_state.take() {
            as_loader.destroy_acceleration_structure(old.tlas, None);
            for b in [
                old.tlas_buf,
                old.vk_inst_buf,
                old.rtx_inst_buf,
                old.materials_buf,
                old.mesh_tris_buf,
            ] {
                mem.free_buffer_immediate(device, b);
            }
        }
        for (_, cb) in self.mesh_blas_cache.drain() {
            as_loader.destroy_acceleration_structure(cb.blas, None);
            mem.free_buffer_immediate(device, cb.blas_buf);
            if let Some(dynamic) = cb.dynamic {
                dynamic.destroy(mem);
            }
        }
        if let Some(sc) = self.scratch_pool.take() {
            mem.free_buffer_immediate(device, sc);
        }
        if let Some(old) = self.targets.take() {
            for b in [
                old.hdr_fp16,
                old.albedo_fp16,
                old.history_a,
                old.history_b,
                old.gbuf_a,
                old.gbuf_b,
                old.hit_positions,
                old.denoised_fp16,
                old.bgra_out,
                old.reservoir_a,
                old.reservoir_b,
                old.reservoir_tmp,
            ] {
                mem.free_buffer_immediate(device, b);
            }
        }
        if let Some((_, _, tsr_buf)) = self.tsr_out_target.take() {
            mem.free_buffer_immediate(device, tsr_buf);
        }
        if let Some((_, _, tsr_hist)) = self.tsr_history_target.take() {
            mem.free_buffer_immediate(device, tsr_hist);
        }
        mem.free_buffer_immediate(device, self.params_buf);
        mem.free_buffer_immediate(device, self.lights_buf);
        mem.free_buffer_immediate(device, self.tsr_params_buf);
        mem.free_buffer_immediate(device, self.ray_counter_buf);
        mem.free_buffer_immediate(device, self.dgi_header_buf);
        mem.free_buffer_immediate(device, self.dgi_schedule_buf);
        mem.free_buffer_immediate(device, self.dgi_probes_buf);
        mem.free_buffer_immediate(device, self.dgi_radiance_cache_buf);
        mem.free_buffer_immediate(device, self.restir_lights_buf);
        mem.free_buffer_immediate(device, self.restir_alias_buf);
        mem.free_buffer_immediate(device, self.restir_cfg_buf);
        mem.free_buffer_immediate(device, self.restir_stats_buf);
        mem.free_buffer_immediate(device, self.restir_cell_buf);
        mem.free_buffer_immediate(device, self.restir_index_buf);
        device.destroy_descriptor_pool(self.dpool, None);
        for (_, texture) in self.texture_images.drain() {
            texture.free(device, mem);
        }
        if let Some(hdri) = self.hdri_image.take() {
            hdri.free(device, mem);
        }
        device.destroy_sampler(self.texture_sampler, None);
        for (_, sampler) in self.sampler_handles.drain() {
            device.destroy_sampler(sampler, None);
        }
        device.destroy_fence(self.fence, None);
        device.free_command_buffers(command_pool, &[self.cmd]);
        device.destroy_query_pool(self.qpool, None);
        for (dsl, pl, pipe, sm) in [
            self.probe_pipeline,
            self.dgi_rc_maint_pipeline,
            self.dgi_sched_pipeline,
            self.dgi_apply_pipeline,
            self.restir_temporal_pipeline,
            self.restir_spatial_pipeline,
            self.restir_reference_pipeline,
            (self.rt_dsl, self.rt_pl, self.rt_pipe, self.rt_sm),
            (self.temp_dsl, self.temp_pl, self.temp_pipe, self.temp_sm),
            (self.res_dsl, self.res_pl, self.res_pipe, self.res_sm),
            (self.tsr_dsl, self.tsr_pl, self.tsr_pipe, self.tsr_sm),
        ] {
            device.destroy_pipeline(pipe, None);
            device.destroy_pipeline_layout(pl, None);
            device.destroy_descriptor_set_layout(dsl, None);
            device.destroy_shader_module(sm, None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decoupled_signatures_detect_direct_ecs_transform_and_material_mutations() {
        use engine_core::material::{Material, PhysicalSurfaceType};
        use engine_core::world::Entity;

        let ctx = EngineContext::new();
        let material_id = "rtx_signature_test";
        ctx.materials
            .write()
            .insert(Material::preset(material_id, PhysicalSurfaceType::Metal));
        let eid = ctx
            .world
            .write()
            .spawn(Entity::new("textured cube").with_mesh("cube", material_id));

        let s0 = PersistentRtxEngine::compute_decoupled_signatures(&ctx);

        // 1. Direct material mutation (Tier 2): `materials_sig` must change while `instances_sig` stays identical!
        {
            let mut materials = ctx.materials.write();
            let material = materials.get_mut(material_id).unwrap();
            material.roughness = 0.77;
        }
        let s1 = PersistentRtxEngine::compute_decoupled_signatures(&ctx);
        assert_eq!(
            s0.instances_sig, s1.instances_sig,
            "Material edit must NOT invalidate TLAS instance sig"
        );
        assert_ne!(
            s0.materials_sig, s1.materials_sig,
            "Material edit MUST invalidate material sig"
        );

        // 2. Texture slot move must invalidate `materials_sig`
        let tex_sig = |albedo: Option<&str>, normal: Option<&str>| {
            {
                let mut materials = ctx.materials.write();
                let material = materials.get_mut(material_id).unwrap();
                material.albedo_texture = albedo.map(str::to_owned);
                material.normal_texture = normal.map(str::to_owned);
            }
            PersistentRtxEngine::compute_decoupled_signatures(&ctx).materials_sig
        };
        assert_ne!(
            tex_sig(Some("texture.png"), None),
            tex_sig(None, Some("texture.png"))
        );
        assert_ne!(tex_sig(None, None), tex_sig(Some(""), None));
        assert_ne!(
            tex_sig(Some("a"), Some("bc")),
            tex_sig(Some("ab"), Some("c"))
        );

        // 3. Direct ECS `world.entities.get_mut(&eid)` transform edit WITHOUT `mark_dirty()` MUST invalidate `instances_sig` (`WS24`)!
        let s2 = PersistentRtxEngine::compute_decoupled_signatures(&ctx);
        {
            let mut w = ctx.world.write();
            w.entities.get_mut(&eid).unwrap().transform.position.x += 1.25;
        }
        let s3 = PersistentRtxEngine::compute_decoupled_signatures(&ctx);
        assert_ne!(
            s2.instances_sig, s3.instances_sig,
            "Direct ECS entity transform mutation MUST invalidate instances_sig without stale cache"
        );
    }

    #[test]
    fn test_production_rtx_device_local_shaders_compile_spirv() {
        let prb = compile_wgsl_to_spirv_rtx(
            PROBE_RT_WGSL,
            "cs_probe_update",
            naga::ShaderStage::Compute,
        )
        .expect("PROBE_RT_WGSL must compile to SPIR-V 1.4");
        let dgi_app = compile_wgsl_to_spirv(
            PROD_DGI_APPLY_WGSL,
            "cs_dragon_gi_apply",
            naga::ShaderStage::Compute,
        )
        .expect("PROD_DGI_APPLY_WGSL must compile to SPIR-V");
        let rt = compile_wgsl_to_spirv_rtx(PROD_RT_WGSL, "cs_prod_rt", naga::ShaderStage::Compute)
            .expect("PROD_RT_WGSL must compile to SPIR-V 1.4");
        let temp = compile_wgsl_to_spirv(
            PROD_TEMPORAL_SVGF_WGSL,
            "cs_temporal_svgf",
            naga::ShaderStage::Compute,
        )
        .expect("PROD_TEMPORAL_SVGF_WGSL must compile to SPIR-V");
        let res = compile_wgsl_to_spirv(
            PROD_HDR_RESOLVE_WGSL,
            "cs_prod_resolve",
            naga::ShaderStage::Compute,
        )
        .expect("PROD_HDR_RESOLVE_WGSL must compile to SPIR-V");
        let tsr = compile_wgsl_to_spirv(
            PROD_TSR_RECONSTRUCT_WGSL,
            "cs_prod_tsr_reconstruct",
            naga::ShaderStage::Compute,
        )
        .expect("PROD_TSR_RECONSTRUCT_WGSL must compile to SPIR-V");
        assert!(
            prb.len() > 200
                && dgi_app.len() > 150
                && rt.len() > 200
                && temp.len() > 80
                && res.len() > 80
                && tsr.len() > 60
        );
    }

    #[test]
    #[ignore = "requires a Vulkan 1.1+ compute device"]
    fn svgf_reprojection_motion_on_vulkan() -> anyhow::Result<()> {
        let source = concat!(
            include_str!("svgf_reprojection.wgsl"),
            r#"
struct Sample {
    prev_ndc: vec2<f32>,
    distance_px: f32,
    moving: f32,
}
@group(0) @binding(0) var<storage, read_write> samples: array<Sample>;
@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.x < arrayLength(&samples) {
        let prev_pixel = svgf_ndc_to_pixel(samples[id.x].prev_ndc, vec2<u32>(2u, 8u));
        let motion_px = svgf_motion_px(prev_pixel, vec2<u32>(0u, 2u));
        samples[id.x].distance_px = motion_px;
        samples[id.x].moving = select(0.0, 1.0, svgf_is_moving(motion_px));
    }
}
"#
        );
        // Vulkan clip-space Y-down NDC: pixel (0, 2) center (0.5, 2.5) in (2, 8) -> ndc = (-0.5, -0.375)
        let cases = [
            ("static center", [-0.5, -0.375], 0.0, 0.0),
            ("half pixel", [0.0, -0.375], 0.5, 0.0),
            (
                "half pixel on both axes",
                [0.0, -0.25],
                std::f32::consts::FRAC_1_SQRT_2,
                1.0,
            ),
            ("one pixel right", [0.5, -0.375], 1.0, 1.0),
            ("one pixel up", [-0.5, -0.625], 1.0, 1.0),
            ("one pixel down", [-0.5, -0.125], 1.0, 1.0),
            ("below cutoff", [0.14, -0.375], 0.64, 0.0),
            ("at cutoff", [0.15, -0.375], 0.65, 0.0),
            ("above cutoff", [0.16, -0.375], 0.66, 1.0),
        ];
        let mut samples = cases.map(|(_, [x, y], _, _)| [x, y, f32::NAN, f32::NAN]);
        crate::shader_vulkan_tests::run_storage_compute(source, &mut samples)?;
        for ((name, _, expected_px, expected_moving), [_, _, px, moving]) in
            cases.into_iter().zip(samples)
        {
            assert!(
                (px - expected_px).abs() < 1e-5,
                "{name}: {px} px, expected {expected_px} px"
            );
            assert_eq!(moving, expected_moving, "{name}: classification at {px} px");
        }
        Ok(())
    }

    #[test]
    #[ignore = "requires a Vulkan 1.1+ compute device"]
    fn svgf_reprojection_depth_on_vulkan() -> anyhow::Result<()> {
        let source = concat!(
            include_str!("svgf_reprojection.wgsl"),
            r#"
struct Sample {
    hit_and_history_range: vec4<f32>,
    prev_eye_and_result: vec4<f32>,
}
@group(0) @binding(0) var<storage, read_write> samples: array<Sample>;
@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.x < arrayLength(&samples) {
        let test_case = samples[id.x];
        let hit = test_case.hit_and_history_range;
        let accepted = svgf_history_depth_matches(hit.xyz, test_case.prev_eye_and_result.xyz, hit.w);
        samples[id.x].prev_eye_and_result.w = select(0.0, 1.0, accepted);
    }
}
"#
        );
        let prev_eye = Vec3::ZERO;
        let curr_eye = Vec3::new(3.0, 0.0, 0.0);
        let hit = Vec3::new(3.0, 0.0, -4.0);
        let unrelated_hit = prev_eye.lerp(hit, 0.8);
        let curr_range = curr_eye.distance(hit);
        let prev_range = prev_eye.distance(hit);
        let unrelated_range = prev_eye.distance(unrelated_hit);
        let old_tolerance = (curr_range * 0.08).max(0.07);
        assert!((curr_range - unrelated_range).abs() < old_tolerance);
        assert!((curr_range - prev_range).abs() > old_tolerance);

        let cases = [
            ("translated eye, same hit", hit, prev_eye, prev_range, 1.0),
            (
                "translated eye, unrelated hit",
                hit,
                prev_eye,
                unrelated_range,
                0.0,
            ),
            ("static eye, same hit", hit, curr_eye, curr_range, 1.0),
            ("history miss", hit, prev_eye, -1.0, 0.0),
            ("zero history range", hit, prev_eye, 0.0, 0.0),
            ("NaN history range", hit, prev_eye, f32::NAN, 0.0),
            ("infinite history range", hit, prev_eye, f32::INFINITY, 0.0),
            (
                "non-finite previous eye",
                hit,
                Vec3::splat(f32::INFINITY),
                prev_range,
                0.0,
            ),
            ("hit at previous eye", prev_eye, prev_eye, 0.01, 0.0),
        ];
        let mut samples = cases.map(|(_, hit, eye, range, _)| {
            [hit.extend(range).to_array(), eye.extend(-1.0).to_array()]
        });
        crate::shader_vulkan_tests::run_storage_compute(source, &mut samples)?;
        for ((name, _, _, _, expected), [_, [_, _, _, accepted]]) in cases.into_iter().zip(samples)
        {
            assert_eq!(accepted, expected, "{name}");
        }
        Ok(())
    }

    #[test]
    #[ignore = "requires a Vulkan 1.1+ compute device"]
    fn svgf_reprojection_surface_on_vulkan() -> anyhow::Result<()> {
        let source = concat!(
            include_str!("svgf_reprojection.wgsl"),
            r#"
struct Sample {
    current: vec4<u32>,
    previous: vec4<u32>,
    result: vec4<u32>,
}
@group(0) @binding(0) var<storage, read_write> samples: array<Sample>;
@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.x >= arrayLength(&samples) { return; }
    let c = samples[id.x].current;
    let p = samples[id.x].previous;
    let source_normal = normalize(vec3<f32>(0.31, -0.82, 0.48));
    let prev_normal = select(source_normal, -source_normal, p.z == 1u);
    let packed = svgf_pack_surface(source_normal, bitcast<f32>(c.y), c.x);
    let history = svgf_pack_surface(prev_normal, bitcast<f32>(p.y), p.x);
    let normal = svgf_surface_normal(packed);
    let same_entity = svgf_same_entity(packed, history);
    let hit = vec3<f32>(0.0, 0.0, -bitcast<f32>(c.y));
    let accepted = svgf_history_matches(packed, history, normal, hit, vec3<f32>(0.0));
    samples[id.x].result = vec4<u32>(
        select(0u, 1u, same_entity),
        select(0u, 1u, accepted),
        select(0u, 1u, distance(normal, source_normal) < 0.00005),
        bitcast<u32>(svgf_surface_range(packed)),
    );
}
"#
        );
        let range = 5.123456f32;
        let cases = [
            ("same entity", 65_537, 65_537, range, 0, [1, 1]),
            (
                "distinct entities with matching low bits",
                65_537,
                1,
                range,
                0,
                [0, 0],
            ),
            (
                "full width of entity index",
                u32::MAX,
                u32::MAX,
                range,
                0,
                [1, 1],
            ),
            ("miss", 0, 0, -1.0, 0, [0, 0]),
            ("same entity, different depth", 1, 1, range + 1.0, 0, [1, 0]),
            ("same entity, opposing surface", 1, 1, range, 1, [1, 0]),
        ];
        let mut samples = cases.map(|(_, id, previous_id, previous_range, flip_normal, _)| {
            [
                [id, range.to_bits(), 0, 0],
                [previous_id, previous_range.to_bits(), flip_normal, 0],
                [0; 4],
            ]
        });
        crate::shader_vulkan_tests::run_storage_compute(source, &mut samples)?;
        for ((name, _, _, _, _, [same_entity, accepts_history]), [_, _, result]) in
            cases.into_iter().zip(samples)
        {
            assert_eq!(
                result,
                [same_entity, accepts_history, 1, range.to_bits()],
                "{name}"
            );
        }
        Ok(())
    }

    #[test]
    fn test_rt_nonuniform_sampled_texture_binding_array_compiles_spirv() {
        let wgsl = r#"
@group(0) @binding(0) var tex: binding_array<texture_2d<f32>, 8>;
@group(0) @binding(1) var tex_sampler: sampler;
@compute @workgroup_size(1)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let idx = gid.x & 7u;
    let sampled = textureSampleLevel(tex[idx], tex_sampler, vec2<f32>(0.5, 0.5), 0.0);
    if (sampled.x < 0.0) { return; }
}
"#;
        let spv = compile_wgsl_to_spirv_rtx(wgsl, "main", naga::ShaderStage::Compute)
            .expect("non-uniform sampled texture binding arrays must compile to SPIR-V");
        assert!(spv.len() > 16);
    }

    #[test]
    #[ignore = "requires a Vulkan RTX device with VK_KHR_ray_query"]
    fn shared_blas_multi_instance_compaction_and_incremental_tiers_on_vulkan() -> anyhow::Result<()>
    {
        use engine_core::material::{Material, PhysicalSurfaceType};
        use engine_core::world::Entity;
        use std::ffi::CStr;

        unsafe {
            let entry = ash::Entry::load()?;
            let app_info = vk::ApplicationInfo::default().api_version(vk::API_VERSION_1_2);
            let instance = entry.create_instance(
                &vk::InstanceCreateInfo::default().application_info(&app_info),
                None,
            )?;
            let pdevs = instance.enumerate_physical_devices()?;
            let mut chosen = None;
            for pd in pdevs {
                let exts = instance.enumerate_device_extension_properties(pd)?;
                let has_ext = |name: &CStr| {
                    exts.iter()
                        .any(|e| CStr::from_ptr(e.extension_name.as_ptr()) == name)
                };
                if !has_ext(ash::khr::acceleration_structure::NAME)
                    || !has_ext(ash::khr::ray_query::NAME)
                    || !has_ext(ash::khr::deferred_host_operations::NAME)
                {
                    continue;
                }
                let qf = instance
                    .get_physical_device_queue_family_properties(pd)
                    .iter()
                    .position(|q| {
                        q.queue_flags
                            .contains(vk::QueueFlags::COMPUTE | vk::QueueFlags::GRAPHICS)
                    });
                if let Some(qfi) = qf {
                    chosen = Some((pd, qfi as u32));
                    break;
                }
            }
            let Some((pdev, qfi)) = chosen else {
                instance.destroy_instance(None);
                return Ok(());
            };
            let ts_period = instance
                .get_physical_device_properties(pdev)
                .limits
                .timestamp_period;
            let prio = [1.0f32];
            let qinfo = [vk::DeviceQueueCreateInfo::default()
                .queue_family_index(qfi)
                .queue_priorities(&prio)];
            let exts = [
                ash::khr::acceleration_structure::NAME.as_ptr(),
                ash::khr::deferred_host_operations::NAME.as_ptr(),
                ash::khr::ray_query::NAME.as_ptr(),
            ];
            let mut vk12 = vk::PhysicalDeviceVulkan12Features::default()
                .buffer_device_address(true)
                .descriptor_indexing(true)
                .shader_sampled_image_array_non_uniform_indexing(true);
            let mut as_f = vk::PhysicalDeviceAccelerationStructureFeaturesKHR::default()
                .acceleration_structure(true);
            let mut rq_f = vk::PhysicalDeviceRayQueryFeaturesKHR::default().ray_query(true);
            let dinfo = vk::DeviceCreateInfo::default()
                .queue_create_infos(&qinfo)
                .enabled_extension_names(&exts)
                .push_next(&mut vk12)
                .push_next(&mut as_f)
                .push_next(&mut rq_f);
            let device = instance.create_device(pdev, &dinfo, None)?;
            let queue = device.get_device_queue(qfi, 0);
            let cpool = device.create_command_pool(
                &vk::CommandPoolCreateInfo::default()
                    .queue_family_index(qfi)
                    .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER),
                None,
            )?;
            let mut mem = VulkanMemoryManager::new(&instance, &device, pdev, true)?;
            let (fb_img, fb_mem, fb_view) = create_rgba_texture_with_format(
                &instance,
                pdev,
                &device,
                cpool,
                queue,
                1,
                1,
                &[255, 255, 255, 255],
                vk::Format::R8G8B8A8_UNORM,
            )?;

            let mut eng = PersistentRtxEngine::new(&device, cpool, &mut mem, fb_view)?;
            let ctx = EngineContext::new();
            ctx.register_mesh_shared("shared_sphere", MeshData::sphere(0.45, 20, 28), true);

            let mut mat_red = Material::preset("mat_red", PhysicalSurfaceType::Plastic);
            mat_red.base_color = [0.92, 0.12, 0.10, 1.0];
            mat_red.linear_color_factors = true;
            ctx.materials.write().insert(mat_red);

            let mut mat_glass = Material::preset("mat_glass", PhysicalSurfaceType::Glass);
            mat_glass.base_color = [0.20, 0.80, 0.98, 1.0];
            mat_glass.linear_color_factors = true;
            mat_glass.pbr_ext.transmission = 0.92;
            mat_glass.pbr_ext.ior = 1.52;
            mat_glass.pbr_ext.attenuation_color = [0.15, 0.75, 0.95];
            mat_glass.pbr_ext.attenuation_distance = 0.6;
            mat_glass.pbr_ext.thickness = 0.4;
            ctx.materials.write().insert(mat_glass);

            let mut cam = Camera::default();
            cam.position = Vec3::new(0.0, 1.5, 6.0);
            cam.target = Vec3::new(0.0, 0.5, 0.0);
            let settings = RenderSettings::default();

            // WS22 Scaling Test: 1, 10, 100, 1,000, and 10,000 instances sharing ONE compacted BLAS!
            let mut first_eid = None;
            for target_instances in [1usize, 10, 100, 1_000, 10_000] {
                {
                    let mut w = ctx.world.write();
                    while w.entities.len() < target_instances {
                        let idx = w.entities.len();
                        let mat_name = if idx % 2 == 0 { "mat_red" } else { "mat_glass" };
                        let mut e = Entity::new(&format!("inst_{idx}"))
                            .with_mesh("shared_sphere", mat_name);
                        let gx = (idx % 100) as f32 - 50.0;
                        let gz = (idx / 100) as f32;
                        e.transform.position = Vec3::new(gx * 1.1, 0.5, -gz * 1.1);
                        // Negative scale on every 3rd instance (`WS21`, `WS22`, `WS10`)!
                        if idx % 3 == 1 {
                            e.transform.scale = Vec3::new(-1.0, 1.0, 1.0);
                        }
                        let id = w.spawn(e);
                        if first_eid.is_none() {
                            first_eid = Some(id);
                        }
                    }
                }
                let m = eng.render_frame_device_local(
                    &instance,
                    pdev,
                    &device,
                    queue,
                    cpool,
                    &mut mem,
                    ts_period,
                    &ctx,
                    &cam,
                    &settings,
                    128,
                    128,
                    RayBudgetPreset::Performance1Spp,
                    true,
                    false,
                    None,
                    None,
                )?;
                assert_eq!(
                    m.profiler.blas_unique_count, 1,
                    "10k instances of 1 mesh must share 1 unique BLAS!"
                );
                assert_eq!(m.profiler.tlas_instance_count, target_instances as u32);
                assert!(
                    m.scene_parity.parity_100_percent,
                    "Geometry parity must be 100% at N={target_instances}"
                );
                assert!(
                    m.profiler.blas_compacted_bytes <= m.profiler.blas_uncompacted_bytes,
                    "Hardware BLAS compaction must never exceed uncompacted size ({} vs {})",
                    m.profiler.blas_compacted_bytes,
                    m.profiler.blas_uncompacted_bytes
                );
                if target_instances > 1 {
                    assert!(
                        !m.blas_rebuilt_this_frame,
                        "Adding instances of cached mesh must be Tier3 TLAS-only (0 BLAS builds)!"
                    );
                    assert_eq!(m.profiler.update_tier, "Tier3_TlasOnlyUpdate");
                } else {
                    assert_eq!(m.profiler.update_tier, "Tier4_SharedBlasBuild");
                }
            }

            // Tier 0 Steady-State test (camera movement only)
            cam.position.x += 0.25;
            let m_t0 = eng.render_frame_device_local(
                &instance,
                pdev,
                &device,
                queue,
                cpool,
                &mut mem,
                ts_period,
                &ctx,
                &cam,
                &settings,
                128,
                128,
                RayBudgetPreset::Performance1Spp,
                true,
                false,
                None,
                None,
            )?;
            assert_eq!(m_t0.profiler.update_tier, "Tier0_SteadyState");
            assert!(!m_t0.blas_rebuilt_this_frame && !m_t0.tlas_updated_this_frame);

            // Tier 2 Material-Only test (direct material color edit -> 0 BLAS, 0 TLAS!)
            ctx.materials.write().get_mut("mat_red").unwrap().base_color = [0.1, 0.9, 0.2, 1.0];
            let m_t2 = eng.render_frame_device_local(
                &instance,
                pdev,
                &device,
                queue,
                cpool,
                &mut mem,
                ts_period,
                &ctx,
                &cam,
                &settings,
                128,
                128,
                RayBudgetPreset::Performance1Spp,
                true,
                false,
                None,
                None,
            )?;
            assert_eq!(m_t2.profiler.update_tier, "Tier2_MaterialOnly");
            assert!(!m_t2.blas_rebuilt_this_frame && !m_t2.tlas_updated_this_frame);

            // Tier 3 Direct ECS mutation without `mark_dirty()` (`WS24`) -> must detect & rebuild TLAS only!
            let eid0 = first_eid.unwrap();
            ctx.world
                .write()
                .entities
                .get_mut(&eid0)
                .unwrap()
                .transform
                .position
                .y += 2.0;
            let m_t3 = eng.render_frame_device_local(
                &instance,
                pdev,
                &device,
                queue,
                cpool,
                &mut mem,
                ts_period,
                &ctx,
                &cam,
                &settings,
                128,
                128,
                RayBudgetPreset::Performance1Spp,
                true,
                false,
                None,
                None,
            )?;
            assert_eq!(m_t3.profiler.update_tier, "Tier3_TlasOnlyUpdate");
            assert!(!m_t3.blas_rebuilt_this_frame && m_t3.tlas_updated_this_frame);

            // Verify zero NaN/Inf in pre-tonemap scene-linear FP16 HDR output
            let (_w, _h, _hdr, nan_inf) = eng.readback_hdr_full_linear(&device, queue, &mut mem)?;
            assert_eq!(nan_inf, 0, "Hardware RTX output must have 0 NaN/Inf pixels");

            device.device_wait_idle()?;
            eng.destroy(&instance, &device, cpool, &mut mem);
            device.destroy_image_view(fb_view, None);
            device.destroy_image(fb_img, None);
            device.free_memory(fb_mem, None);
            mem.shutdown(&device);
            device.destroy_command_pool(cpool, None);
            device.destroy_device(None);
            instance.destroy_instance(None);
        }
        Ok(())
    }
}
