//! Mandato 21 Part V — Production Realtime `DEVICE_LOCAL` Hybrid/Full RTX Engine.
//!
//! Solves all Part IV diagnostic bottlenecks:
//! 1. **100% `DEVICE_LOCAL` VRAM**: Persistent FP16 Packed HDR (`vec2<u32>` = 8 B/px, 50% less
//!    bandwidth than FP32), `DEVICE_LOCAL` G-Buffer, Temporal History, Denoised HDR, and RGBA8
//!    output (`TRANSFER_SRC` for direct GPU copy to swapchain — ZERO per-frame CPU readback!).
//! 2. **Persistent BLAS/TLAS Cache**: Static geometry built ONCE (`0.000 ms` steady-state build),
//!    dirty-tracked via scene signature, with sub-ms dynamic TLAS refit.
//! 3. **Adaptive Ray Budget**: `Performance1Spp` (target 60+ FPS @ 1080p on RTX 3060), `Balanced`,
//!    `HighQuality`, and `Adaptive` with roughness-based reflection ray skipping & R2/Golden-Ratio
//!    temporal jitter.
//! 4. **Temporal SVGF-Lite Reconstruction**: Motion-vector reprojection (`prev_view_proj * hit_pos`),
//!    depth + normal + instance disocclusion rejection, variance-guided history clamping, EMA
//!    accumulation, and 3x3 edge-aware À-trous spatial filter.
//! 5. **GPU Atomic Ray Counter & Mathematically Exact Timestamps**: Every traced hardware ray
//!    increments an `atomic<u32>` on the GPU; all 5 timestamps (`t0..t4`) come from the same
//!    frame query pool so `total_gpu_ms == blas_tlas_ms + rayquery_ms + temporal_ms + resolve_ms`.

use super::resource_manager::{AllocatedBuffer, VulkanMemoryManager};
use crate::texture_path::resolve_material_texture_path;
use crate::texture_coverage::{alpha_coverage_cutoff, coverage_mips};
use crate::vulkan_helpers::create_rgba_texture_with_format;
use super::resource_manager::AllocatedImage;
use crate::shaders::{compile_wgsl_to_spirv, compile_wgsl_to_spirv_rtx};
use crate::view_mode::{RenderSettings, ViewportMode};
use anyhow::{Context, Result};
use ash::vk;
use bytemuck::{Pod, Zeroable};
use engine_core::camera::Camera;
use engine_core::material::MaterialBlendMode;
use engine_core::mesh::MeshData;
use engine_core::world::LightKind;
use engine_core::EngineContext;
use glam::{Mat3, Mat4, Vec3};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::path::PathBuf;

use engine_core::material::MaterialSampler;

const RT_TEXTURE_DESCRIPTOR_COUNT: u32 = 128;
/// Mandato 33 WS09: Reserved descriptor slot for native equirectangular `R16G16B16A16_SFLOAT` `.hdr` IBL.
const RT_HDRI_TEXTURE_SLOT: u32 = 127;
// Vulkan guarantees at least 16 per-stage samplers. Slot 0 is the legacy default.
const RT_SAMPLER_DESCRIPTOR_COUNT: u32 = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum RtxProductionMode {
    /// Standard Vulkan Rasterization (AMD / Intel / Low-end fallback).
    #[default]
    Raster,
    /// Production Hybrid RTX: 1-SPP adaptive hardware ray tracing + Temporal SVGF-lite + FP16 HDR.
    HybridRtxRealtime,
    /// High-quality Multi-SPP Full RT Reference mode.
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
    /// 1 GI + 1 Shadow + Roughness-Skipped Reflections + 1 Contact AO (Target: 60+ FPS @ 1080p RTX 3060)
    #[default]
    Performance1Spp,
    /// 2 GI + 2 Shadow + Roughness-Aware Reflections + 2 Contact AO
    Balanced,
    /// 4 GI + 3 Shadow + Full Reflections + 4 Contact AO
    HighQuality,
    /// Dynamically adjusts roughness threshold & samples to stay within 16.67 ms budget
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
    /// Kept for compatibility; this reports geometry extraction only.
    pub parity_100_percent: bool,
    /// Material lookup is tracked separately from mesh extraction. `parity_100_percent`
    /// historically described only geometry and must not be used as material evidence.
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
    /// Assigned material-map references resolved to a resident RTX descriptor.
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

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RtxProductionFrameMetrics {
    pub width: u32,
    pub height: u32,
    pub dispatch_groups: [u32; 2],
    pub scene_triangles: u32,
    pub scene_entities: u32,
    pub blas_rebuilt_this_frame: bool,
    pub tlas_updated_this_frame: bool,
    pub gpu_blas_tlas_ms: f64,
    pub gpu_rayquery_ms: f64,
    pub gpu_temporal_denoise_ms: f64,
    pub gpu_hdr_resolve_ms: f64,
    pub gpu_total_ms: f64,
    pub gpu_actual_rays_traced: u64,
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
}

/// Mandato 31 WS04 / WS18 / WS20 / WS27: Explicit, non-conflated GPU metrics for TSR-Reconstructed
/// Production RTX (e.g. 1080p/1440p internal jittered RTX -> native 3840x2160 4K reconstructed output).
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

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct ProdTriGpu {
    n0: [f32; 4], // xyz = normal, w = material opacity
    n1: [f32; 4], // xyz = normal, w = alpha cutoff
    n2: [f32; 4], // xyz = normal, w = material ambient occlusion
    // UVs and vertex colors stay per-vertex so ray hits can interpolate them
    // with the same barycentrics as the shading normal. uv01 packs v0.xy/v1.xy.
    uv01: [f32; 4],
    uv2: [f32; 4], // xy = UV, z = emissive strength
    color0: [f32; 4],
    color1: [f32; 4],
    color2: [f32; 4],
    p0: [f32; 4],
    p1: [f32; 4],
    p2: [f32; 4],
    albedo_met: [f32; 4],
    emissive_rough: [f32; 4],
    inst_mat: [u32; 4], // x = entity index (one-based), y = pattern, z = clear coat, w = linear flags and packed samplers
    tex_indices: [u32; 4], // albedo, normal, metallic-roughness (G/B), emissive
}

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
    /// Mandato 22.01B: x=point_is_physical, y=point_source_radius, z=area_is_physical, w=area_source_radius
    point_phys_cfg: [f32; 4],
    /// Mandato 22.01B: Spot light position (xyz) and radius (w)
    spot_pos_rad: [f32; 4],
    /// Mandato 22.01B: Spot light linear RGB color (xyz) and calibrated intensity (w)
    spot_col_int: [f32; 4],
    /// Spot light normalized forward direction (xyz) and effective RTX fog density (w).
    spot_dir_fog: [f32; 4],
    /// Mandato 22.01B: x=cos_inner, y=cos_outer, z=spot_is_physical, w=spot_source_radius
    spot_cone_phys: [f32; 4],
    grading_wb_con: [f32; 4],
    grading_lift_vib: [f32; 4],
    grading_gam_vig: [f32; 4],
    grading_gain_tm: [f32; 4],
    dims_flags: [u32; 4],      // x=w, y=h, z=frame_idx, w=flags (bit0=GI, bit1=Refl, bit2=Sh, bit3=AO, bit4=Temporal, bit5=IBL)
    geometry_bases: [u32; 4],
    budget_cfg: [u32; 4],      // x=gi_spp, y=sh_spp, z=ao_spp, w=refl_rough_max_x1000
    prev_cam_pos: [f32; 4],
    /// Mandato 33 WS09/WS13: x=hdri_enabled (0/1), y=hdri_rotation_rad, z=hdri_intensity, w=checkerboard_gi (0/1)
    hdri_cfg: [f32; 4],
}

const _: () = assert!(std::mem::size_of::<ProdParamsGpu>() == 496);

const PROD_RT_WGSL: &str = concat!(r#"
enable wgpu_ray_query;

struct ProdTri {
    n0: vec4<f32>,
    n1: vec4<f32>,
    n2: vec4<f32>,
    uv01: vec4<f32>,
    uv2: vec4<f32>,
    color0: vec4<f32>,
    color1: vec4<f32>,
    color2: vec4<f32>,
    p0: vec4<f32>,
    p1: vec4<f32>,
    p2: vec4<f32>,
    albedo_met: vec4<f32>,
    emissive_rough: vec4<f32>,
    inst_mat: vec4<u32>,
    tex_indices: vec4<u32>,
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
@group(0) @binding(2) var<storage, read> tris: array<ProdTri>;
// Packed FP16 HDR (8 bytes/pixel via pack2x16float — 50% VRAM bandwidth of FP32!)
@group(0) @binding(3) var<storage, read_write> hdr_fp16_out: array<vec2<u32>>;
// Packed shading normal, ray range (-1 on a miss), and entity index.
@group(0) @binding(4) var<storage, read_write> gbuf_curr: array<vec4<u32>>;
// World hit position for camera reprojection and fog.
@group(0) @binding(5) var<storage, read_write> hit_positions: array<vec4<f32>>;
// GPU Atomic Ray Counter (actual hardware rays executed — never a theoretical guess!)
@group(0) @binding(6) var<storage, read_write> ray_counter: array<atomic<u32>>;
// Albedo Modulation Buffer (FP16 packed: rgb = linear albedo, a = 1.0 if demodulated, 0.0 if direct)
@group(0) @binding(7) var<storage, read_write> albedo_fp16_out: array<vec2<u32>>;
@group(0) @binding(8) var pbr_textures: binding_array<texture_2d<f32>, 128>;
@group(0) @binding(9) var pbr_samplers: binding_array<sampler, 16>;

const PI: f32 = 3.14159265359;

fn pack_hdr16(c: vec3<f32>) -> vec2<u32> {
    let clamped = clamp(c, vec3<f32>(0.0), vec3<f32>(65000.0));
    return vec2<u32>(pack2x16float(clamped.rg), pack2x16float(vec2<f32>(clamped.b, 1.0)));
}

fn pack_hdr16_w(c: vec3<f32>, w: f32) -> vec2<u32> {
    let clamped = clamp(c, vec3<f32>(0.0), vec3<f32>(65000.0));
    return vec2<u32>(pack2x16float(clamped.rg), pack2x16float(vec2<f32>(clamped.b, w)));
}

// Firefly suppression on secondary bounces preserving hue/chromaticity (§8)
fn clamp_secondary_firefly(c: vec3<f32>, max_luma: f32) -> vec3<f32> {
    let l = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
    if (l > max_luma && l > 0.0001) {
        return c * (max_luma / l);
    }
    return max(c, vec3<f32>(0.0));
}

// R2 Low-Discrepancy Quasirandom sequence (Martin Roberts Golden Ratio, §9)
fn r2_jitter(px: vec2<u32>, frame: u32, salt: u32) -> vec2<f32> {
    let n = f32((frame * 13u + salt * 7u) & 1023u);
    let h = f32(pcg_hash(px.x * 1664525u + px.y * 1013904223u + salt * 374761393u) & 65535u) / 65536.0;
    let u1 = fract(0.754877666 * n + h + f32(px.x & 15u) * 0.0625);
    let u2 = fract(0.569840291 * n + fract(h * 1.6180339) + f32(px.y & 15u) * 0.0625);
    return vec2<f32>(u1, u2);
}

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

fn interpolate_uv(tri: ProdTri, bary: vec2<f32>) -> vec2<f32> {
    let b0 = 1.0 - bary.x - bary.y;
    return tri.uv01.xy * b0 + tri.uv01.zw * bary.x + tri.uv2.xy * bary.y;
}

fn interpolate_vertex_color(tri: ProdTri, bary: vec2<f32>) -> vec3<f32> {
    let b0 = 1.0 - bary.x - bary.y;
    return tri.color0.xyz * b0 + tri.color1.xyz * bary.x + tri.color2.xyz * bary.y;
}

fn texture_lod_for_hit(tri: ProdTri, texture_index: u32, ray_footprint_world: f32) -> f32 {
    if (texture_index == 0u) { return 0.0; }
    let uv0 = tri.uv01.xy;
    let uv1 = tri.uv01.zw;
    let uv2 = tri.uv2.xy;
    let duv1 = uv1 - uv0;
    let duv2 = uv2 - uv0;
    let dp1 = tri.p1.xyz - tri.p0.xyz;
    let dp2 = tri.p2.xyz - tri.p0.xyz;
    let det = duv1.x * duv2.y - duv1.y * duv2.x;
    if (abs(det) < 1e-8) { return 0.0; }
    let inv_det = 1.0 / det;
    let dpdu = (dp1 * duv2.y - dp2 * duv1.y) * inv_det;
    let dpdv = (dp2 * duv1.x - dp1 * duv2.x) * inv_det;
    let surface_area = length(cross(dpdu, dpdv));
    if (surface_area < 1e-12) { return 0.0; }
    let size = textureDimensions(pbr_textures[texture_index], 0);
    // UV gradient lengths account for skew between the surface tangents.
    let texel_footprint = ray_footprint_world / surface_area
        * max(f32(size.x) * length(dpdv), f32(size.y) * length(dpdu));
    let max_lod = f32(max(textureNumLevels(pbr_textures[texture_index]), 1u) - 1u);
    return clamp(log2(max(texel_footprint, 1.0)), 0.0, max_lod);
}

fn material_sampler_index(tri: ProdTri, slot: u32) -> u32 {
    return (tri.inst_mat.w >> (1u + 4u * slot)) & 15u;
}

fn sample_pbr_texture(texture_index: u32, sampler_index: u32, uv: vec2<f32>, lod: f32) -> vec4<f32> {
    if (texture_index == 0u) { return vec4<f32>(1.0); }
    atomicAdd(&ray_counter[1], 1u);
    return textureSampleLevel(pbr_textures[texture_index], pbr_samplers[sampler_index], uv, lod);
}

fn apply_normal_map(tri: ProdTri, n_geom: vec3<f32>, uv: vec2<f32>, footprint: f32) -> vec3<f32> {
    let texture_index = tri.tex_indices.y;
    if (texture_index == 0u) { return n_geom; }
    let lod = texture_lod_for_hit(tri, texture_index, footprint);
    let texel = sample_pbr_texture(texture_index, material_sampler_index(tri, 1u), uv, lod).rgb;
    let duv1 = tri.uv01.zw - tri.uv01.xy;
    let duv2 = tri.uv2.xy - tri.uv01.xy;
    let dp1 = tri.p1.xyz - tri.p0.xyz;
    let dp2 = tri.p2.xyz - tri.p0.xyz;
    return perturb_material_normal(n_geom, decode_material_normal(texel), dp1, dp2, duv1, duv2);
}

struct RtMaterialSample {
    albedo: vec3<f32>,
    roughness: f32,
    metallic: f32,
    emissive: vec3<f32>,
    normal: vec3<f32>,
    occlusion: f32,
};

fn sample_rt_material(tri: ProdTri, bary: vec2<f32>, geom_normal: vec3<f32>, footprint: f32) -> RtMaterialSample {
    let uv = interpolate_uv(tri, bary);
    let alb_lod = texture_lod_for_hit(tri, tri.tex_indices.x, footprint);
    let normal = apply_normal_map(tri, geom_normal, uv, footprint);
    let albedo_tex = sample_pbr_texture(tri.tex_indices.x, material_sampler_index(tri, 0u), uv, alb_lod);
    let mr_lod = texture_lod_for_hit(tri, tri.tex_indices.z, footprint);
    let mr_tex = sample_pbr_texture(tri.tex_indices.z, material_sampler_index(tri, 2u), uv, mr_lod);
    let em_lod = texture_lod_for_hit(tri, tri.tex_indices.w, footprint);
    let em_tex = sample_pbr_texture(tri.tex_indices.w, material_sampler_index(tri, 3u), uv, em_lod);
    let linear_factors = (tri.inst_mat.w & 1u) != 0u;
    let base_albedo = material_albedo(tri.albedo_met.xyz, interpolate_vertex_color(tri, bary), albedo_tex.rgb, linear_factors);
    let base_emissive = material_emissive(tri.emissive_rough.xyz, em_tex.rgb, tri.uv2.z, linear_factors);
    return RtMaterialSample(
        base_albedo,
        clamp(tri.emissive_rough.w * mr_tex.g, 0.03, 1.0),
        clamp(tri.albedo_met.w * mr_tex.b, 0.0, 1.0),
        base_emissive,
        normal,
        clamp(tri.n2.w, 0.1, 1.0),
    );
}

// Physically-based Sky + Native Equirectangular `.hdr` IBL (`WS09`: R16G16B16A16_SFLOAT in slot 127)
fn eval_physical_sky(dir: vec3<f32>) -> vec3<f32> {
    let d = normalize(dir);
    if (params.hdri_cfg.x > 0.5) {
        let ang = params.hdri_cfg.y;
        let ca = cos(ang);
        let sa = sin(ang);
        let rd = vec3<f32>(d.x * ca - d.z * sa, d.y, d.x * sa + d.z * ca);
        let u = fract(atan2(rd.z, rd.x) * (0.5 / PI) + 0.5);
        let v = acos(clamp(rd.y, -1.0, 1.0)) / PI;
        let hdr = textureSampleLevel(pbr_textures[127u], pbr_samplers[0u], vec2<f32>(u, v), 0.0).rgb;
        return max(hdr * max(params.hdri_cfg.z, 0.01), vec3<f32>(0.0));
    }
    let sun_dir = normalize(params.sun_dir_int.xyz);
    let sun_col = params.sun_col_rad.xyz;
    let sun_int = params.sun_dir_int.w;
    let sky_col = params.sky_col_gi.xyz;
    let up = d.y;
    let zenith = sky_col * vec3<f32>(0.36, 0.65, 1.32);
    let horizon = mix(sky_col * 1.25, sun_col * 0.80 + vec3<f32>(0.22, 0.24, 0.28), 0.36);
    let sky = mix(horizon, zenith, pow(clamp(up, 0.0, 1.0), 0.48));
    // Below horizon: smooth misty atmospheric aerial perspective fading into distant Mediterranean sea/haze (zero ugly brown!)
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
    return max(col + sun_col * (mie + disc) * max(sun_int, 0.05), vec3<f32>(0.0));
}

// Triplanar procedural micro-normal & micro-roughness modulation for AAA surface relief (shared PBR!)
fn apply_procedural_pbr_detail(
    pos: vec3<f32>,
    n_in: vec3<f32>,
    albedo_in: vec3<f32>,
    rough_in: f32,
    pattern_id: u32,
) -> vec4<f32> {
    var alb = albedo_in;
    var rgh = rough_in;
    // Pattern 1 = Basolato/Stone blocks; 2 = Wood grain; 3 = Plaster/Concrete; 4 = Marble veins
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
        rgh = clamp(rgh + micro * 0.03, 0.03, 0.98);
    }
    return vec4<f32>(clamp(alb, vec3<f32>(0.01), vec3<f32>(0.98)), rgh);
}

fn hit_triangle_index(hit: RayIntersection) -> u32 {
    return params.geometry_bases[hit.geometry_index] + hit.primitive_index;
}

// Opaque geometry commits in hardware. Only the masked geometry yields candidates.
fn query_intersection(
    origin: vec3<f32>, dir: vec3<f32>, t_min: f32, t_max: f32,
    ray_flags: u32, cone_width: f32, cone_spread: f32,
) -> RayIntersection {
    var query: ray_query;
    rayQueryInitialize(&query, tlas, RayDesc(ray_flags, 0xFFu, t_min, t_max, origin, dir));
    while (rayQueryProceed(&query)) {
        let candidate = rayQueryGetCandidateIntersection(&query);
        if (candidate.kind == RAY_QUERY_INTERSECTION_TRIANGLE) {
            let tri = tris[hit_triangle_index(candidate)];
            let bary = candidate.barycentrics;
            let vertex_alpha = tri.color0.a * (1.0 - bary.x - bary.y)
                + tri.color1.a * bary.x + tri.color2.a * bary.y;
            let uv = interpolate_uv(tri, bary);
            let footprint = cone_width + candidate.t * cone_spread;
            let lod = texture_lod_for_hit(tri, tri.tex_indices.x, footprint);
            let texture_alpha = sample_pbr_texture(tri.tex_indices.x, material_sampler_index(tri, 0u), uv, lod).a;
            if (material_surface_alpha(tri.n0.w, vertex_alpha, texture_alpha) >= tri.n1.w) {
                rayQueryConfirmIntersection(&query);
            } else {
                atomicAdd(&ray_counter[2], 1u);
            }
        }
    }
    return rayQueryGetCommittedIntersection(&query);
}

fn trace_any_hit(origin: vec3<f32>, dir: vec3<f32>, t_min: f32, t_max: f32, local_rays: ptr<function, u32>) -> bool {
    *local_rays = *local_rays + 1u;
    let hit = query_intersection(origin, dir, t_min, t_max, RAY_FLAG_TERMINATE_ON_FIRST_HIT, 0.0, 0.0);
    return hit.kind != RAY_QUERY_INTERSECTION_NONE;
}

fn eval_direct(
    pos: vec3<f32>,
    n: vec3<f32>,
    v: vec3<f32>,
    albedo: vec3<f32>,
    metallic: f32,
    roughness: f32,
    clear_coat: bool,
    sh_spp: u32,
    enable_shadows: bool,
    seed: ptr<function, u32>,
    local_rays: ptr<function, u32>,
) -> vec3<f32> {
    let ndv = max(dot(n, v), 0.001);
    let f0 = mix(vec3<f32>(0.04), albedo, metallic);
    var total_lit = vec3<f32>(0.0);

    // 1. Directional Sun + RT Soft Shadows
    let sun_dir = normalize(params.sun_dir_int.xyz);
    let sun_int = params.sun_dir_int.w;
    let ndl = max(dot(n, sun_dir), 0.0);
    if (sun_int > 0.005 && ndl > 0.0005) {
        var sun_vis = 1.0;
        if (enable_shadows) {
            let sun_onb = build_onb(sun_dir);
            let ang_rad = max(params.sun_col_rad.w, 0.02);
            var unocc = 0.0;
            for (var s: u32 = 0u; s < sh_spp; s = s + 1u) {
                let r = sqrt(rand01(seed)) * ang_rad;
                let phi = 2.0 * PI * rand01(seed);
                let sdir = normalize(sun_onb * vec3<f32>(r * cos(phi), r * sin(phi), 1.0));
                if (!trace_any_hit(pos + n * 0.004, sdir, 0.002, 180.0, local_rays)) {
                    unocc = unocc + 1.0;
                }
            }
            sun_vis = unocc / f32(sh_spp);
        }
        let h = normalize(sun_dir + v);
        let ndh = max(dot(n, h), 0.0);
        let hdv = max(dot(h, v), 0.0);
        let f = f_schlick(hdv, f0);
        let spec = (d_ggx(ndh, roughness) * g_smith(ndv, ndl, roughness) * f) / max(4.0 * ndv * ndl, 0.001);
        let kd = (vec3<f32>(1.0) - f) * (1.0 - metallic);
        var shaded_spec = spec;
        if (clear_coat) {
            shaded_spec = shaded_spec + clear_coat_specular(ndh, hdv, ndv, ndl);
        }
        total_lit = total_lit + (kd * albedo * (1.0 / PI) + shaded_spec) * params.sun_col_rad.xyz * sun_int * PI * sun_vis * ndl;
    }

    // 2. Extended Area Light (1=Rect, 2=Disk, 3=Sphere, 4=Tube) + Stratified Surface Sampling & RT Soft Penumbra!
    if (params.area_size_on.w > 0.5 && params.area_col_int.w > 0.005) {
        let lp = params.area_pos_rad.xyz;
        let lrange = max(params.area_pos_rad.w, 0.5);
        let hw = max(params.area_size_on.x, 0.05);
        let hh = max(params.area_size_on.y, 0.05);
        let two_sided = params.area_size_on.z > 0.5;
        let shape_id = u32(params.area_size_on.w + 0.5);
        var area_acc = vec3<f32>(0.0);
        for (var s: u32 = 0u; s < sh_spp; s = s + 1u) {
            let u1 = (f32(s) + rand01(seed)) / f32(sh_spp);
            let u2 = rand01(seed);
            var sample_p = lp;
            if (shape_id == 1u) {
                sample_p = lp + vec3<f32>((u1 * 2.0 - 1.0) * hw, -0.02, (u2 * 2.0 - 1.0) * hh);
            } else if (shape_id == 2u) {
                let r_d = sqrt(u1) * hw;
                let phi_d = 2.0 * PI * u2;
                sample_p = lp + vec3<f32>(r_d * cos(phi_d), -0.02, r_d * sin(phi_d));
            } else if (shape_id == 3u) {
                let z_s = 1.0 - 2.0 * u1;
                let r_s = sqrt(max(1.0 - z_s * z_s, 0.0));
                let phi_s = 2.0 * PI * u2;
                sample_p = lp + vec3<f32>(r_s * cos(phi_s), z_s, r_s * sin(phi_s)) * hw;
            } else {
                let phi_t = 2.0 * PI * u2;
                sample_p = lp + vec3<f32>((u1 * 2.0 - 1.0) * hw, hh * cos(phi_t), hh * sin(phi_t));
            }
            let to_l = sample_p - pos;
            let dist = length(to_l);
            if (dist < lrange && dist > 0.01) {
                let ldir = to_l / dist;
                let a_ndl = max(dot(n, ldir), 0.0);
                let raw_ecos = dot(-ldir, vec3<f32>(0.0, -1.0, 0.0));
                let ecos = select(select(max(raw_ecos, 0.0), abs(raw_ecos), two_sided), 1.0, shape_id >= 3u);
                if (a_ndl > 0.001 && ecos > 0.01) {
                    var occ = 1.0;
                    if (enable_shadows && trace_any_hit(pos + n * 0.005, ldir, 0.003, max(dist - 0.04, 0.01), local_rays)) {
                        occ = 0.0;
                    }
                    if (occ > 0.5) {
                        let is_phys_a = params.point_phys_cfg.z > 0.5;
                        var att: f32;
                        if (is_phys_a) {
                            let sr = max(params.point_phys_cfg.w, 0.05);
                            let ratio = dist / lrange;
                            let ratio2 = ratio * ratio;
                            let win = clamp(1.0 - ratio2 * ratio2, 0.0, 1.0);
                            att = (win * win) / max(dist * dist, sr * sr);
                        } else {
                            att = pow(1.0 - dist / lrange, 1.6) / (0.35 + dist * dist * 0.22);
                        }
                        let h = normalize(ldir + v);
                        let f = f_schlick(max(dot(h, v), 0.0), f0);
                        let spec = (d_ggx(max(dot(n, h), 0.0), max(roughness, 0.06)) * g_smith(ndv, a_ndl, max(roughness, 0.06)) * f)
                            / max(4.0 * ndv * a_ndl, 0.001);
                        let kd = (vec3<f32>(1.0) - f) * (1.0 - metallic);
                        let scale_a = select(PI, 1.0, is_phys_a);
                        area_acc = area_acc + (kd * albedo * (1.0 / PI) + spec) * params.area_col_int.xyz * params.area_col_int.w * att * ecos * a_ndl * scale_a;
                    }
                }
            }
        }
        total_lit = total_lit + area_acc / f32(sh_spp);
    }

    // 3. Point Light + RT Shadow (Legacy or Physical 1/d² Karis/Frostbite attenuation)
    if (params.point_col_int.w > 0.001) {
        let to_p = params.point_pos_rad.xyz - pos;
        let dist = length(to_p);
        let pr = max(params.point_pos_rad.w, 0.05);
        if (dist < pr && dist > 0.001) {
            let ldir = to_p / dist;
            let p_ndl = max(dot(n, ldir), 0.0);
            if (p_ndl > 0.0005) {
                var occ = 1.0;
                if (enable_shadows && trace_any_hit(pos + n * 0.005, ldir, 0.003, max(dist - 0.05, 0.01), local_rays)) {
                    occ = 0.0;
                }
                if (occ > 0.5) {
                    let is_phys = params.point_phys_cfg.x > 0.5;
                    var att: f32;
                    if (is_phys) {
                        let sr = max(params.point_phys_cfg.y, 0.05);
                        let ratio = dist / pr;
                        let ratio2 = ratio * ratio;
                        let win = clamp(1.0 - ratio2 * ratio2, 0.0, 1.0);
                        att = (win * win) / max(dist * dist, sr * sr);
                    } else {
                        att = pow(1.0 - dist / pr, 2.0) / (0.25 + dist * dist * 0.2);
                    }
                    let h = normalize(ldir + v);
                    let f = f_schlick(max(dot(h, v), 0.0), f0);
                    let spec = (d_ggx(max(dot(n, h), 0.0), roughness) * g_smith(ndv, p_ndl, roughness) * f) / max(4.0 * ndv * p_ndl, 0.001);
                    let kd = (vec3<f32>(1.0) - f) * (1.0 - metallic);
                    let scale = select(PI, 1.0, is_phys);
                    total_lit = total_lit + (kd * albedo * (1.0 / PI) + spec) * params.point_col_int.xyz * params.point_col_int.w * att * p_ndl * scale;
                }
            }
        }
    }

    // 4. Spot Light + RT Shadow (Mandato 22.01B: Physical 1/d² + smoothstep inner/outer cone)
    if (params.spot_col_int.w > 0.001) {
        let to_s = params.spot_pos_rad.xyz - pos;
        let dist = length(to_s);
        let sr_rad = max(params.spot_pos_rad.w, 0.05);
        if (dist < sr_rad && dist > 0.001) {
            let ldir = to_s / dist;
            let s_ndl = max(dot(n, ldir), 0.0);
            let sfwd = normalize(params.spot_dir_fog.xyz + vec3<f32>(0.0, 0.0001, 0.0));
            let cos_ang = dot(-ldir, sfwd);
            let cone = smoothstep(params.spot_cone_phys.y, params.spot_cone_phys.x, cos_ang);
            if (s_ndl > 0.0005 && cone > 0.0001) {
                var occ = 1.0;
                if (enable_shadows && trace_any_hit(pos + n * 0.005, ldir, 0.003, max(dist - 0.05, 0.01), local_rays)) {
                    occ = 0.0;
                }
                if (occ > 0.5) {
                    let is_phys = params.spot_cone_phys.z > 0.5;
                    var att: f32;
                    if (is_phys) {
                        let sr = max(params.spot_cone_phys.w, 0.05);
                        let ratio = dist / sr_rad;
                        let ratio2 = ratio * ratio;
                        let win = clamp(1.0 - ratio2 * ratio2, 0.0, 1.0);
                        att = ((win * win) / max(dist * dist, sr * sr)) * cone;
                    } else {
                        att = (pow(1.0 - dist / sr_rad, 2.0) / (1.0 + dist * dist * 0.16)) * cone;
                    }
                    let h = normalize(ldir + v);
                    let f = f_schlick(max(dot(h, v), 0.0), f0);
                    let spec = (d_ggx(max(dot(n, h), 0.0), roughness) * g_smith(ndv, s_ndl, roughness) * f) / max(4.0 * ndv * s_ndl, 0.001);
                    let kd = (vec3<f32>(1.0) - f) * (1.0 - metallic);
                    let scale = select(PI * 1.35, 1.0, is_phys);
                    total_lit = total_lit + (kd * albedo * (1.0 / PI) + spec) * params.spot_col_int.xyz * params.spot_col_int.w * att * s_ndl * scale;
                }
            }
        }
    }
    return total_lit;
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
    *local_rays = *local_rays + 1u;
    let hit = query_intersection(origin, dir, 0.004, max_dist, RAY_FLAG_NONE, cone_width, cone_spread);
    if (hit.kind == 0u) {
        return select(vec3<f32>(0.0), eval_physical_sky(dir), enable_ibl);
    }
    let tri = tris[hit_triangle_index(hit)];
    let b = hit.barycentrics;
    let w0 = 1.0 - b.x - b.y;
    var hn = normalize(tri.n0.xyz * w0 + tri.n1.xyz * b.x + tri.n2.xyz * b.y);
    if (dot(hn, dir) > 0.0) { hn = -hn; }
    let hpos = origin + dir * hit.t;
    let material = sample_rt_material(tri, b, hn, cone_width + hit.t * cone_spread);
    hn = material.normal;
    let d_res = eval_direct(hpos, hn, -dir, material.albedo, material.metallic, max(material.roughness, 0.28), tri.inst_mat.z != 0u, 1u, true, seed, local_rays);
    let sky_fill = select(vec3<f32>(0.0), material.albedo * params.sky_col_gi.xyz * params.sky_col_gi.w * 0.12 * (0.4 + 0.6 * max(hn.y, 0.0)), enable_ibl);

    // Mandato 22.01 Final §27 & §31: True 2nd-Bounce Multi-Bounce GI + Emissive Surface GI!
    // Activated on Balanced/Quality budgets (`gi_spp >= 2`) for genuine multi-bounce color bleeding without exponential blowup.
    var second_bounce = vec3<f32>(0.0);
    if (params.budget_cfg.x >= 2u) {
        let b2_dir = sample_cosine_hemisphere(hn, rand01(seed), rand01(seed));
        *local_rays = *local_rays + 1u;
        let hit2 = query_intersection(hpos + hn * 0.005, b2_dir, 0.004, 18.0, RAY_FLAG_NONE, cone_width + hit.t * cone_spread, cone_spread * 1.5);
        if (hit2.kind == 0u) {
            if (enable_ibl) {
                second_bounce = eval_physical_sky(b2_dir) * material.albedo * (1.0 / PI) * 0.65;
            }
        } else {
            let tri2 = tris[hit_triangle_index(hit2)];
            let b2 = hit2.barycentrics;
            let w02 = 1.0 - b2.x - b2.y;
            var hn2 = normalize(tri2.n0.xyz * w02 + tri2.n1.xyz * b2.x + tri2.n2.xyz * b2.y);
            if (dot(hn2, b2_dir) > 0.0) { hn2 = -hn2; }
            let hpos2 = hpos + b2_dir * hit2.t;
            let mat2 = sample_rt_material(tri2, b2, hn2, cone_width + (hit.t + hit2.t) * cone_spread);
            let d2 = eval_direct(hpos2, mat2.normal, -b2_dir, mat2.albedo, mat2.metallic, max(mat2.roughness, 0.35), false, 1u, false, seed, local_rays);
            second_bounce = (d2 + mat2.emissive) * material.albedo * (1.0 / PI);
        }
    }
    // Firefly suppression on secondary bounces (§38): preserves emissive/color bleeding while preventing 1-SPP spikes
    return clamp_secondary_firefly(d_res + material.emissive + second_bounce + sky_fill * material.occlusion, 4.2);
}

@compute @workgroup_size(8, 8, 1)
fn cs_prod_rt(@builtin(global_invocation_id) gid: vec3<u32>) {
    let w = params.dims_flags.x;
    let h = params.dims_flags.y;
    if (gid.x >= w || gid.y >= h) { return; }
    let idx = gid.y * w + gid.x;
    let frame_idx = params.dims_flags.z;
    let flags = params.dims_flags.w;
    let enable_gi = (flags & 1u) != 0u;
    let enable_refl = (flags & 2u) != 0u;
    let enable_shadows = (flags & 4u) != 0u;
    let enable_ao = (flags & 8u) != 0u;
    let enable_ibl = (flags & 32u) != 0u;

    var seed = pcg_hash(gid.x * 1973u + gid.y * 9277u + frame_idx * 26699u + 7919u);
    var local_rays: u32 = 1u; // Primary ray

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
        atomicAdd(&ray_counter[0], local_rays);
        return;
    }

    let tri = tris[hit_triangle_index(hit)];
    let b = hit.barycentrics;
    let w0 = 1.0 - b.x - b.y;
    var n = normalize(tri.n0.xyz * w0 + tri.n1.xyz * b.x + tri.n2.xyz * b.y);
    if (dot(n, ray_dir) > 0.0) { n = -n; }
    let hit_pos = ray_orig + ray_dir * hit.t;
    hit_positions[idx] = vec4<f32>(hit_pos, 0.0);

    let material = sample_rt_material(tri, b, n, hit.t * primary_ray_spread);
    n = material.normal;
    gbuf_curr[idx] = svgf_pack_surface(n, hit.t, tri.inst_mat.x);
    var albedo = material.albedo;
    var roughness = material.roughness;
    // Apply procedural detail ONLY on untextured surfaces (never superimpose procedural grid over real textures!)
    if ((tri.inst_mat.w & 1u) == 0u && tri.tex_indices.x == 0u && tri.tex_indices.z == 0u) {
        let detail = apply_procedural_pbr_detail(hit_pos, n, albedo, roughness, tri.inst_mat.y);
        albedo = detail.xyz;
        roughness = detail.w;
    }
    let metallic = material.metallic;
    let emissive = material.emissive;
    let v = -ray_dir;
    let ndv = max(dot(n, v), 0.001);
    let f0 = mix(vec3<f32>(0.04), albedo, metallic);

    let gi_spp = max(params.budget_cfg.x, 1u);
    let sh_spp = max(params.budget_cfg.y, 1u);
    let ao_spp = max(params.budget_cfg.z, 1u);
    let refl_rough_max = f32(params.budget_cfg.w) * 0.001;

    // 1. Direct + RT Soft Shadows
    let direct = eval_direct(hit_pos, n, v, albedo, metallic, roughness, tri.inst_mat.z != 0u, sh_spp, enable_shadows, &seed, &local_rays);

    // 2. Short-range RT Contact AO (R2 low-discrepancy stratified!)
    var contact_ao = 1.0;
    if (enable_ao) {
        var ao_unocc = 0.0;
        for (var i: u32 = 0u; i < ao_spp; i = i + 1u) {
            let u = r2_jitter(gid.xy, frame_idx, 11u + i);
            let adir = sample_cosine_hemisphere(n, u.x, u.y);
            if (!trace_any_hit(hit_pos + n * 0.004, adir, 0.003, 0.80, &local_rays)) {
                ao_unocc = ao_unocc + 1.0;
            }
        }
        contact_ao = mix(1.0, ao_unocc / f32(ao_spp), clamp(params.ground_col_ao.w, 0.0, 1.0));
    }
    contact_ao *= material.occlusion;

    // 3. 1-Bounce RT Diffuse GI (R2 low-discrepancy + firefly-clamped real Color Bleeding + WS13 Checkerboard Half-Res!)
    var indirect_diff = vec3<f32>(0.0);
    let checker_half_res = params.hdri_cfg.w > 0.5;
    let trace_gi_this_pixel = !checker_half_res || (((gid.x + gid.y + frame_idx) & 1u) == 0u);
    if (enable_gi && metallic < 0.98) {
        let kd = (vec3<f32>(1.0) - f_schlick(ndv, f0)) * (1.0 - metallic);
        if (trace_gi_this_pixel) {
            var gi_acc = vec3<f32>(0.0);
            for (var i: u32 = 0u; i < gi_spp; i = i + 1u) {
                let u = r2_jitter(gid.xy, frame_idx, 31u + i);
                let bdir = sample_cosine_hemisphere(n, u.x, u.y);
                gi_acc = gi_acc + trace_secondary(hit_pos + n * 0.006, bdir, 40.0, hit.t * primary_ray_spread, 0.35, enable_ibl, &seed, &local_rays);
            }
            indirect_diff = kd * albedo * (gi_acc / f32(gi_spp)) * max(params.sky_col_gi.w, 0.35) * contact_ao;
        } else if (enable_ibl) {
            indirect_diff = kd * albedo * eval_physical_sky(n) * 0.48 * max(params.sky_col_gi.w, 0.35) * contact_ao;
        }
    }

    // 4. Adaptive Roughness-Skipped Hardware RT Reflections + ClearCoat + Snell Glass Transmission (`WS07`/`WS11`/`WS16`)
    var indirect_spec = vec3<f32>(0.0);
    let transmission = clamp(tri.uv2.w, 0.0, 1.0);
    let ior = clamp(select(1.5, tri.p1.w, tri.p1.w > 1.01), 1.05, 2.4);
    if (enable_refl) {
        let f_spec = f_schlick(ndv, f0);
        if (transmission > 0.12) {
            let f0_die = pow((ior - 1.0) / (ior + 1.0), 2.0);
            let f_glass = f0_die + (1.0 - f0_die) * pow(1.0 - ndv, 5.0);
            let rdir = reflect(ray_dir, n);
            let r_rad = trace_secondary(hit_pos + n * 0.008, normalize(rdir), 85.0, hit.t * primary_ray_spread, 0.04, enable_ibl, &seed, &local_rays);
            let eta = 1.0 / ior;
            var tdir = refract(ray_dir, n, eta);
            if (length(tdir) < 0.01) {
                tdir = ray_dir;
            }
            let t_rad = trace_secondary(hit_pos - n * 0.012, normalize(tdir), 85.0, hit.t * primary_ray_spread, roughness * 0.25, enable_ibl, &seed, &local_rays);
            let tint = mix(vec3<f32>(1.0), max(albedo, vec3<f32>(0.25)), 0.32);
            indirect_spec = mix(t_rad * tint, r_rad, clamp(f_glass, 0.06, 0.94));
        } else if (roughness <= refl_rough_max || metallic > 0.35) {
            let u = r2_jitter(gid.xy, frame_idx, 67u);
            let h_vec = select(n, sample_ggx_half(n, roughness, u.x, u.y), roughness > 0.04);
            let rdir = reflect(-v, h_vec);
            if (dot(rdir, n) > 0.001) {
                let r_rad = trace_secondary(hit_pos + n * 0.006, normalize(rdir), 85.0, hit.t * primary_ray_spread, roughness * 0.5, enable_ibl, &seed, &local_rays);
                indirect_spec = r_rad * f_spec * mix(0.45, 1.0, contact_ao);
            }
        } else if (enable_ibl) {
            indirect_spec = eval_physical_sky(reflect(-v, n)) * f_spec * 0.25 * contact_ao;
        }
        // Dual-lobe Automotive ClearCoat reflection (`KHR_materials_clearcoat`)
        if (tri.inst_mat.z != 0u && transmission <= 0.12) {
            let f_cc = 0.04 + 0.96 * pow(1.0 - ndv, 5.0);
            let cc_dir = reflect(-v, n);
            if (dot(cc_dir, n) > 0.001) {
                let cc_rad = trace_secondary(hit_pos + n * 0.006, normalize(cc_dir), 85.0, hit.t * primary_ray_spread, 0.05, enable_ibl, &seed, &local_rays);
                indirect_spec = indirect_spec * (1.0 - f_cc * 0.45) + cc_rad * f_cc * 0.85;
            }
        }
    }

    // §6 Albedo Demodulation: demodulate diffuse dielectric surfaces so DragonDenoise 2.0 preserves 100% crisp texture detail!
    let is_emissive = dot(emissive, vec3<f32>(1.0)) > 0.05;
    let total_rad = select(direct + indirect_diff + indirect_spec + emissive, indirect_spec + direct * 0.20 + emissive, transmission > 0.12);
    if (metallic < 0.25 && !is_emissive && transmission <= 0.12) {
        let safe_alb = max(albedo, vec3<f32>(0.06));
        hdr_fp16_out[idx] = pack_hdr16_w(total_rad / safe_alb, 1.0);
        albedo_fp16_out[idx] = pack_hdr16_w(safe_alb, 1.0);
    } else {
        hdr_fp16_out[idx] = pack_hdr16_w(total_rad, 1.0);
        albedo_fp16_out[idx] = pack_hdr16_w(vec3<f32>(1.0), 0.0);
    }
    atomicAdd(&ray_counter[0], local_rays);
}
"#, include_str!("../material_brdf.wgsl"), include_str!("../material_alpha.wgsl"), include_str!("../material_normal.wgsl"), include_str!("svgf_reprojection.wgsl"));

const PROD_TEMPORAL_SVGF_WGSL: &str = concat!(include_str!("svgf_reprojection.wgsl"), r#"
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

// Mandato 31 WS04/WS20: 5-multiply squaring chain replaces SFU transcendental `pow(dot, 28/32)` at 4K!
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

    // 1. Reproject Temporal History FIRST so converged pixels (`hist_len >= 6.0`) skip the wide strided L2-thrashing ring!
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
                let pidx = u32(prev_v) * w + u32(prev_u);
                let pg = gbuf_prev[pidx];
                if (svgf_history_matches(curr_g, pg, cn, hit_pos, params.prev_cam_pos.xyz)) {
                    let prev_hw = unpack_hdr16_w(history_in[pidx]);
                    prev_c = prev_hw.xyz;
                    hist_len = min(max(prev_hw.w, 1.0) + 1.0, 48.0);
                    moving = svgf_is_moving(svgf_motion_px(prev_pixel, gid.xy));
                    has_history = true;
                }
            }
        }
    }

    // 2. Pass A: tight L1/L2-friendly 3x3 (step = 1) for variance moments & firefly suppression
    let cl = dot(curr_c, vec3<f32>(0.2126, 0.7152, 0.0722));
    var spatial_sum = curr_c;
    var spatial_w = 1.0;
    var m1 = curr_c;
    var m2 = curr_c * curr_c;
    var moments_w = 1.0;
    let inv_depth_tol = 1.0 / max(cd * 0.06, 0.04);
    let inv_luma_tol = 1.0 / max(cl * 0.85 + 0.25, 0.25);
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
            let nw = fast_pow32(dot(cn, svgf_surface_normal(ng)));
            let dw = exp(-abs(cd - neighbor_depth) * inv_depth_tol);
            let nl = dot(nc, vec3<f32>(0.2126, 0.7152, 0.0722));
            let lw = exp(-abs(cl - nl) * inv_luma_tol);
            let kw = select(0.5, 0.25, dx != 0 && dy != 0);
            let geometry_w = nw * dw * kw;
            let wt = geometry_w * lw;
            spatial_sum = spatial_sum + nc * wt;
            spatial_w = spatial_w + wt;
            m1 = m1 + nc * geometry_w;
            m2 = m2 + nc * nc * geometry_w;
            moments_w = moments_w + geometry_w;
        }
    }

    // 3. Pass B: Variance-Guided Adaptive 4-tap cardinal cross (step = 2) on unconverged OR noisy diffuse GI pixels (`WS11`)!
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
            let nw = fast_pow32(dot(cn, svgf_surface_normal(ng)));
            let dw = exp(-abs(cd - neighbor_depth) * inv_depth_tol);
            let nl = dot(nc, vec3<f32>(0.2126, 0.7152, 0.0722));
            let lw = exp(-abs(cl - nl) * inv_luma_tol);
            let wt = nw * dw * lw * 0.42;
            spatial_sum = spatial_sum + nc * wt;
            spatial_w = spatial_w + wt;
        }
    }

    let mean = m1 / moments_w;
    let sigma = sqrt(max(m2 / moments_w - mean * mean, vec3<f32>(0.0)));
    let filtered = clamp(spatial_sum / max(spatial_w, 0.0001), max(mean - sigma * 2.2, vec3<f32>(0.0)), mean + sigma * 2.2);

    var accum = filtered;
    if (has_history) {
        let clamp_k = select(2.4, 1.45, moving);
        let clamped_prev = clamp(prev_c, max(mean - sigma * clamp_k, vec3<f32>(0.0)), mean + sigma * clamp_k);
        let static_alpha = max(1.0 / hist_len, 0.045);
        let alpha = select(static_alpha, max(static_alpha, 0.24), moving);
        accum = mix(clamped_prev, filtered, alpha);
    }

    let pk = pack_hdr16_w(accum, hist_len);
    history_out[idx] = pk;
    denoised_out[idx] = pk;
}
"#);

const PROD_HDR_RESOLVE_WGSL: &str = concat!(r#"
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
    // Re-modulate denoised irradiance before adding atmospheric scattering.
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

    // Match raster's scattering lobes without tracing additional visibility rays.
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

fn agx_complete(x: vec3<f32>) -> vec3<f32> {
    let c = max(x, vec3<f32>(0.0));
    let inset = vec3<f32>(
        0.84247906 * c.r + 0.07843360 * c.g + 0.07922375 * c.b,
        0.04232824 * c.r + 0.87846864 * c.g + 0.07916613 * c.b,
        0.04237565 * c.r + 0.07843360 * c.g + 0.87914297 * c.b,
    );
    let lv = clamp((log2(max(inset, vec3<f32>(1e-6))) + 12.47393) / 16.5, vec3<f32>(0.0), vec3<f32>(1.0));
    let x2 = lv * lv;
    let x4 = x2 * x2;
    let s = clamp(
        15.5 * x4 * x2 - 40.14 * x4 * lv + 31.96 * x4 - 6.868 * x2 * lv + 0.4298 * x2 + 0.1191 * lv - 0.00232,
        vec3<f32>(0.0),
        vec3<f32>(1.0),
    );
    let outset = vec3<f32>(
        1.19687900 * s.r - 0.09802088 * s.g - 0.09902974 * s.b,
        -0.05289685 * s.r + 1.15190313 * s.g - 0.09896118 * s.b,
        -0.05297164 * s.r - 0.09804345 * s.g + 1.15107367 * s.b,
    );
    return pow(clamp(outset, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(2.2));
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

    // Fast 5-tap cross HDR Bloom on highlights > 1.05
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

    col = max(col * params.grading_wb_con.xyz * params.grading_gain_tm.xyz + params.grading_lift_vib.xyz, vec3<f32>(0.0));
    col = pow(col, vec3<f32>(1.0) / max(params.grading_gam_vig.xyz, vec3<f32>(0.25)));
    col = agx_complete(col);
    col = vec3<f32>(
        iec_linear_to_srgb_ch(col.r),
        iec_linear_to_srgb_ch(col.g),
        iec_linear_to_srgb_ch(col.b),
    );
    col = clamp((col - vec3<f32>(0.5)) * params.grading_wb_con.w + vec3<f32>(0.5), vec3<f32>(0.0), vec3<f32>(1.0));
    let grey = vec3<f32>(dot(col, vec3<f32>(0.299, 0.587, 0.114)));
    let sat_est = max(col.r, max(col.g, col.b)) - min(col.r, min(col.g, col.b));
    let vib = 1.0 + (params.grading_lift_vib.w - 1.0) * (1.0 - sat_est);
    col = clamp(mix(grey, col, max(vib, 0.0)), vec3<f32>(0.0), vec3<f32>(1.0));
    if (params.grading_gam_vig.w > 0.005) {
        let uv = vec2<f32>(f32(gid.x) / f32(w), f32(gid.y) / f32(h)) - vec2<f32>(0.5);
        col = col * clamp(1.0 - dot(uv, uv) * params.grading_gam_vig.w * 1.35, 0.28, 1.0);
    }

    // BGRA8 layout matches Vulkan swapchain `B8G8R8A8_UNORM` for zero-cost direct GPU copy!
    let r8 = u32(clamp(col.r * 255.0 + 0.5, 0.0, 255.0));
    let g8 = u32(clamp(col.g * 255.0 + 0.5, 0.0, 255.0));
    let b8 = u32(clamp(col.b * 255.0 + 0.5, 0.0, 255.0));
    rgba_out[idx] = b8 | (g8 << 8u) | (r8 << 16u) | (255u << 24u);
}
"#, include_str!("../atmosphere_fog.wgsl"), include_str!("svgf_reprojection.wgsl"));

// Mandato 32 WS13: Genuine Temporal DragonTSR Super-Resolution Reconstruction!
// Combines Halton(2,3) subpixel jitter, persistent high-resolution history buffer (`high_history_in`),
// world-space `prev_view_proj` motion-vector reprojection (`low_hit_pos`), depth/disocclusion rejection,
// YCoCg 3x3 neighborhood variance clipping (anti-ghosting), and controlled RCAS anti-ringing sharpening.
const PROD_TSR_RECONSTRUCT_WGSL: &str = r#"
struct TsrParams {
    dims: vec4<u32>,          // x = int_w, y = int_h, z = out_w, w = out_h
    sharp_flags: vec4<f32>,   // x = sharpening [0..0.45], y = history_valid (0/1), z = jitter_x, w = jitter_y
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

    // 3x3 YCoCg variance neighborhood for anti-ghosting temporal history clipping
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

    // World-space motion-vector reprojection into persistent high-res history buffer
    var reconstructed = curr_spatial;
    if (cfg.sharp_flags.y > 0.5) {
        let hp = low_hit_pos[u32(near.y) * u32(iw) + u32(near.x)];
        if (hp.w > 0.001) {
            let prev_clip = cfg.prev_view_proj * vec4<f32>(hp.xyz, 1.0);
            if (prev_clip.w > 0.001) {
                let prev_ndc = prev_clip.xy / prev_clip.w;
                let prev_uv = vec2<f32>(prev_ndc.x * 0.5 + 0.5, 0.5 - prev_ndc.y * 0.5);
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

    // Controlled RCAS sharpening clamped strictly to local neighborhood envelope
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
    if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) }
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

/// Keep opaque and masked triangles in separate geometries within one BLAS.
/// Within each geometry Vulkan reports primitive indices relative to its vertex address.
fn triangle_geometries(
    vertex_address: vk::DeviceAddress,
    opaque_count: u32,
    total_count: u32,
) -> (Vec<vk::AccelerationStructureGeometryKHR<'static>>, Vec<vk::AccelerationStructureBuildRangeInfoKHR>) {
    let vertex_stride = std::mem::size_of::<[f32; 3]>() as u64;
    let mut geometries = Vec::with_capacity(2);
    let mut ranges = Vec::with_capacity(2);
    for (first, count, flags) in [
        (0, opaque_count, vk::GeometryFlagsKHR::OPAQUE),
        (opaque_count, total_count - opaque_count, vk::GeometryFlagsKHR::NO_DUPLICATE_ANY_HIT_INVOCATION),
    ] {
        if count == 0 { continue; }
        let triangles = vk::AccelerationStructureGeometryTrianglesDataKHR::default()
            .vertex_format(vk::Format::R32G32B32_SFLOAT)
            .vertex_data(vk::DeviceOrHostAddressConstKHR {
                device_address: vertex_address + u64::from(first) * 3 * vertex_stride,
            })
            .vertex_stride(vertex_stride)
            .max_vertex(count * 3 - 1)
            .index_type(vk::IndexType::NONE_KHR);
        geometries.push(vk::AccelerationStructureGeometryKHR::default()
            .geometry_type(vk::GeometryTypeKHR::TRIANGLES)
            .flags(flags)
            .geometry(vk::AccelerationStructureGeometryDataKHR { triangles }));
        ranges.push(vk::AccelerationStructureBuildRangeInfoKHR::default().primitive_count(count));
    }
    (geometries, ranges)
}

struct PersistentAccel {
    scene_sig: u64,
    opaque_tri_count: u32,
    tri_count: u32,
    ent_count: u32,
    parity: SceneParityDiagnostics,
    blas: vk::AccelerationStructureKHR,
    tlas: vk::AccelerationStructureKHR,
    blas_buf: AllocatedBuffer,
    tlas_buf: AllocatedBuffer,
    vbuf: AllocatedBuffer,
    inst_buf: AllocatedBuffer,
    tris_buf: AllocatedBuffer,
    blas_scratch: AllocatedBuffer,
    tlas_scratch: AllocatedBuffer,
    vram_bytes: u64,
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
    bgra_out: AllocatedBuffer, // DEVICE_LOCAL | TRANSFER_SRC | STORAGE_BUFFER
    vram_bytes: u64,
}

/// Persistent `DEVICE_LOCAL` Production RTX Engine owned by `VulkanRenderer`.
/// Zero per-frame buffer allocations, persistent BLAS/TLAS cache, FP16 HDR, Temporal SVGF-lite.
pub struct PersistentRtxEngine {
    rt_dsl: vk::DescriptorSetLayout,
    rt_pl: vk::PipelineLayout,
    rt_pipe: vk::Pipeline,
    rt_sm: vk::ShaderModule,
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
    tsr_params_buf: AllocatedBuffer,
    ray_counter_buf: AllocatedBuffer,
    tsr_out_target: Option<(u32, u32, AllocatedBuffer)>,
    tsr_history_target: Option<(u32, u32, AllocatedBuffer)>,
    tsr_history_valid: bool,
    tsr_prev_vp: Mat4,
    texture_sampler: vk::Sampler,
    sampler_handles: std::collections::HashMap<MaterialSampler, vk::Sampler>,
    sampler_descriptors: [vk::Sampler; RT_SAMPLER_DESCRIPTOR_COUNT as usize],
    fallback_texture_view: vk::ImageView,
    texture_views: Vec<vk::ImageView>,
    texture_images: std::collections::HashMap<(PathBuf, u8, bool), RtTextureImage>,
    hdri_image: Option<RtTextureImage>,
    accel: Option<PersistentAccel>,
    targets: Option<PersistentFrameTargets>,
    /// Mandato 34 WS11/WS28: O(1) scene revision key `(world_id, world_rev, entity_count, mat_rev, mesh_ver)`
    /// avoiding per-frame full-world FNV hashing in `compute_scene_signature`.
    cached_scene_key: Option<(u64, u64, usize, u64, u64)>,
    /// Mandato 34 WS11/WS28: when false, only the 6 ping-pong history/gbuffer bindings are updated per frame
    /// instead of rewriting all 24 descriptor writes (including the 128-image bindless array).
    descriptors_dirty: bool,
    frame_index: u32,
    prev_view_proj: Mat4,
    prev_cam_pos: Vec3,
    pub last_metrics: RtxProductionFrameMetrics,
}

impl PersistentRtxEngine {
    pub(crate) fn new(
        device: &ash::Device,
        command_pool: vk::CommandPool,
        mem: &mut VulkanMemoryManager,
        fallback_texture_view: vk::ImageView,
    ) -> Result<Self> {
        let rt_spv = compile_wgsl_to_spirv_rtx(PROD_RT_WGSL, "cs_prod_rt", naga::ShaderStage::Compute)?;
        let temp_spv = compile_wgsl_to_spirv(PROD_TEMPORAL_SVGF_WGSL, "cs_temporal_svgf", naga::ShaderStage::Compute)?;
        let res_spv = compile_wgsl_to_spirv(PROD_HDR_RESOLVE_WGSL, "cs_prod_resolve", naga::ShaderStage::Compute)?;
        let tsr_spv = compile_wgsl_to_spirv(PROD_TSR_RECONSTRUCT_WGSL, "cs_prod_tsr_reconstruct", naga::ShaderStage::Compute)?;

        let mk_cs = |spv: &[u32], entry: &std::ffi::CStr, b: &[vk::DescriptorSetLayoutBinding]| -> Result<(vk::DescriptorSetLayout, vk::PipelineLayout, vk::Pipeline, vk::ShaderModule)> {
            unsafe {
                let dsl = device.create_descriptor_set_layout(&vk::DescriptorSetLayoutCreateInfo::default().bindings(b), None)?;
                let pl = device.create_pipeline_layout(&vk::PipelineLayoutCreateInfo::default().set_layouts(&[dsl]), None)?;
                let sm = device.create_shader_module(&vk::ShaderModuleCreateInfo::default().code(spv), None)?;
                let st = vk::PipelineShaderStageCreateInfo::default().stage(vk::ShaderStageFlags::COMPUTE).module(sm).name(entry);
                let pipe = device.create_compute_pipelines(vk::PipelineCache::null(), &[vk::ComputePipelineCreateInfo::default().stage(st).layout(pl)], None)
                    .map_err(|(_, e)| anyhow::anyhow!("prod rtx compute pipe error: {e:?}"))?[0];
                Ok((dsl, pl, pipe, sm))
            }
        };

        let sb = |i: u32| vk::DescriptorSetLayoutBinding::default().binding(i).descriptor_type(vk::DescriptorType::STORAGE_BUFFER).descriptor_count(1).stage_flags(vk::ShaderStageFlags::COMPUTE);
        let rt_b = [
            vk::DescriptorSetLayoutBinding::default().binding(0).descriptor_type(vk::DescriptorType::ACCELERATION_STRUCTURE_KHR).descriptor_count(1).stage_flags(vk::ShaderStageFlags::COMPUTE),
            sb(1), sb(2), sb(3), sb(4), sb(5), sb(6), sb(7),
            vk::DescriptorSetLayoutBinding::default().binding(8).descriptor_type(vk::DescriptorType::SAMPLED_IMAGE).descriptor_count(RT_TEXTURE_DESCRIPTOR_COUNT).stage_flags(vk::ShaderStageFlags::COMPUTE),
            vk::DescriptorSetLayoutBinding::default().binding(9).descriptor_type(vk::DescriptorType::SAMPLER).descriptor_count(RT_SAMPLER_DESCRIPTOR_COUNT).stage_flags(vk::ShaderStageFlags::COMPUTE),
        ];
        let temp_b = [sb(0), sb(1), sb(2), sb(3), sb(4), sb(5), sb(6), sb(7)];
        let res_b = [sb(0), sb(1), sb(2), sb(3), sb(4), sb(5)];
        let tsr_b = [sb(0), sb(1), sb(2), sb(3), sb(4)];

        let (rt_dsl, rt_pl, rt_pipe, rt_sm) = mk_cs(&rt_spv, c"cs_prod_rt", &rt_b)?;
        let (temp_dsl, temp_pl, temp_pipe, temp_sm) = mk_cs(&temp_spv, c"cs_temporal_svgf", &temp_b)?;
        let (res_dsl, res_pl, res_pipe, res_sm) = mk_cs(&res_spv, c"cs_prod_resolve", &res_b)?;
        let (tsr_dsl, tsr_pl, tsr_pipe, tsr_sm) = mk_cs(&tsr_spv, c"cs_prod_tsr_reconstruct", &tsr_b)?;

        let pool_sizes = [
            vk::DescriptorPoolSize { ty: vk::DescriptorType::ACCELERATION_STRUCTURE_KHR, descriptor_count: 2 },
            vk::DescriptorPoolSize { ty: vk::DescriptorType::STORAGE_BUFFER, descriptor_count: 42 },
            vk::DescriptorPoolSize { ty: vk::DescriptorType::SAMPLED_IMAGE, descriptor_count: RT_TEXTURE_DESCRIPTOR_COUNT },
            vk::DescriptorPoolSize { ty: vk::DescriptorType::SAMPLER, descriptor_count: RT_SAMPLER_DESCRIPTOR_COUNT },
        ];
        let dpool = unsafe {
            device.create_descriptor_pool(&vk::DescriptorPoolCreateInfo::default().max_sets(4).pool_sizes(&pool_sizes), None)?
        };
        let dsets = unsafe {
            device.allocate_descriptor_sets(
                &vk::DescriptorSetAllocateInfo::default()
                    .descriptor_pool(dpool)
                    .set_layouts(&[rt_dsl, temp_dsl, res_dsl, tsr_dsl]),
            )?
        };
        let qpool = unsafe {
            device.create_query_pool(&vk::QueryPoolCreateInfo::default().query_type(vk::QueryType::TIMESTAMP).query_count(5), None)?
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
            mem.create_host_buffer(device, "prod_rtx_params", &zero_params, vk::BufferUsageFlags::STORAGE_BUFFER)?
        };
        let tsr_params_buf = unsafe {
            mem.create_host_buffer(device, "prod_tsr_params", &[0u8; std::mem::size_of::<TsrParamsGpu>()], vk::BufferUsageFlags::STORAGE_BUFFER)?
        };
        let ray_counter_buf = unsafe {
            mem.create_host_buffer(device, "prod_rtx_ray_counter", &[0u8; 16], vk::BufferUsageFlags::STORAGE_BUFFER)?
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
            rt_dsl, rt_pl, rt_pipe, rt_sm,
            temp_dsl, temp_pl, temp_pipe, temp_sm,
            res_dsl, res_pl, res_pipe, res_sm,
            tsr_dsl, tsr_pl, tsr_pipe, tsr_sm,
            dpool, dsets, qpool, cmd, fence,
            params_buf, tsr_params_buf, ray_counter_buf,
            tsr_out_target: None,
            tsr_history_target: None,
            tsr_history_valid: false,
            tsr_prev_vp: Mat4::IDENTITY,
            texture_sampler,
            sampler_handles: std::collections::HashMap::new(),
            sampler_descriptors: [texture_sampler; RT_SAMPLER_DESCRIPTOR_COUNT as usize],
            fallback_texture_view,
            texture_views: vec![fallback_texture_view; RT_TEXTURE_DESCRIPTOR_COUNT as usize],
            texture_images: std::collections::HashMap::new(),
            hdri_image: None,
            accel: None,
            targets: None,
            cached_scene_key: None,
            descriptors_dirty: true,
            frame_index: 0,
            prev_view_proj: Mat4::IDENTITY,
            prev_cam_pos: Vec3::ZERO,
            last_metrics: RtxProductionFrameMetrics::default(),
        })
    }

    pub(crate) fn reset_temporal_history(&mut self) {
        self.frame_index = 0;
        self.tsr_history_valid = false;
    }

    /// Mandato 33 WS09 / Mandato 34 WS21: Decodes an equirectangular `.hdr` **or `.exr`** environment
    /// (energy-preserving solid-angle-weighted downsampling to `<= 1024x512` via `hdri_studio`, with a
    /// persistent DDC), converts to `R16G16B16A16_SFLOAT` and binds it to `RT_HDRI_TEXTURE_SLOT` (127).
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
        self.load_hdri_environment_image(instance, physical_device, device, command_pool, graphics_queue, mem, &img)
    }

    /// Uploads an already decoded linear equirect image (e.g. the sun-extracted base level shared with
    /// the raster IBL, so RTX and raster see the same environment).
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
            // RTX production frames are fence-synchronous (submit + wait), so no command buffer that
            // could reference the previous image is still executing when this is called.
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


    pub(crate) fn clear_hdri_environment(&mut self, device: &ash::Device, mem: &mut VulkanMemoryManager) {
        if let Some(old) = self.hdri_image.take() {
            unsafe { old.free(device, mem) };
        }
        self.texture_views[RT_HDRI_TEXTURE_SLOT as usize] = self.fallback_texture_view;
        self.descriptors_dirty = true;
        self.reset_temporal_history();
    }

    fn compute_scene_signature(ctx: &EngineContext) -> u64 {
        let w = ctx.world.read();
        let materials = ctx.materials.read();
        let mesh_ver = ctx.asset_registry.read().mesh_version();
        let mut h: u64 = 0xcbf2_9ce4_8422_2325 ^ mesh_ver.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        for (&id, e) in &w.entities {
            if !e.active || e.mesh.is_none() { continue; }
            h = h.wrapping_mul(0x0100_0000_01b3) ^ (id.as_u128() as u64);
            for value in w.world_matrix(id).to_cols_array() {
                h = h.wrapping_mul(0x0100_0000_01b3) ^ u64::from(value.to_bits());
            }
            if let Some(mesh_name) = &e.mesh {
                for byte in mesh_name.as_bytes() { h = h.wrapping_mul(0x0100_0000_01b3) ^ u64::from(*byte); }
            }
            if let Some(material_id) = &e.material {
                for byte in material_id.as_bytes() { h = h.wrapping_mul(0x0100_0000_01b3) ^ u64::from(*byte); }
                if let Some(material) = materials.get(material_id) {
                    h = h.wrapping_mul(0x0100_0000_01b3) ^ material.shading_model as u64;
                    h = h.wrapping_mul(0x0100_0000_01b3) ^ material.blend_mode as u64;
                    h = h.wrapping_mul(0x0100_0000_01b3) ^ u64::from(material.linear_color_factors);
                    for state in material.texture_samplers {
                        let bits = state.map_or(0, |state|
                            1 | (state.wrap_u as u64) << 1 | (state.wrap_v as u64) << 3
                                | (state.mag_filter as u64) << 5 | (state.min_filter as u64) << 6
                                | (state.mip_filter as u64) << 7
                        );
                        h = h.wrapping_mul(0x0100_0000_01b3) ^ bits;
                    }
                    for value in material.base_color.into_iter()
                        .chain([material.metallic, material.effective_roughness(), material.opacity, material.emissive_strength, material.alpha_cutoff, material.ambient_occlusion])
                        .chain(material.emissive)
                    {
                        h = h.wrapping_mul(0x0100_0000_01b3) ^ u64::from(value.to_bits());
                    }
                    for path in [
                        material.albedo_texture.as_deref(),
                        material.normal_texture.as_deref(),
                        material.metallic_roughness_texture.as_deref(),
                        material.emissive_texture.as_deref(),
                    ] {
                        // Frame each slot: zero for absent, byte length plus one for present.
                        let slot_len = path.map_or(0, |path| path.len() as u64 + 1);
                        h = h.wrapping_mul(0x0100_0000_01b3) ^ slot_len;
                        if let Some(path) = path {
                            for byte in path.bytes() {
                                h = h.wrapping_mul(0x0100_0000_01b3) ^ u64::from(byte);
                            }
                        }
                    }
                }
            }
        }
        h ^ (w.entities.len() as u64)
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
                for b in [old.hdr_fp16, old.albedo_fp16, old.history_a, old.history_b, old.gbuf_a, old.gbuf_b, old.hit_positions, old.denoised_fp16, old.bgra_out] {
                    mem.free_buffer_immediate(device, b);
                }
            }
        }
        let px = (width as u64) * (height as u64);
        let fp16_bytes = px * 8;   // vec2<u32> packed FP16 HDR!
        let vec4_bytes = px * 16;  // vec4<f32> G-buffer / world pos
        let bgra_bytes = px * 4;   // u32 BGRA8 output
        let su = vk::BufferUsageFlags::STORAGE_BUFFER;
        let targets = unsafe {
            PersistentFrameTargets {
                width,
                height,
                hdr_fp16: mem.create_device_local_empty_buffer(device, "prod_hdr_fp16", fp16_bytes, su)?,
                albedo_fp16: mem.create_device_local_empty_buffer(device, "prod_albedo_fp16", fp16_bytes, su)?,
                history_a: mem.create_device_local_empty_buffer(device, "prod_hist_a", fp16_bytes, su)?,
                history_b: mem.create_device_local_empty_buffer(device, "prod_hist_b", fp16_bytes, su)?,
                gbuf_a: mem.create_device_local_empty_buffer(device, "prod_gbuf_a", vec4_bytes, su)?,
                gbuf_b: mem.create_device_local_empty_buffer(device, "prod_gbuf_b", vec4_bytes, su)?,
                hit_positions: mem.create_device_local_empty_buffer(device, "prod_hit_positions", vec4_bytes, su)?,
                denoised_fp16: mem.create_device_local_empty_buffer(device, "prod_den_fp16", fp16_bytes, su)?,
                bgra_out: mem.create_device_local_empty_buffer(device, "prod_bgra_out", bgra_bytes, su | vk::BufferUsageFlags::TRANSFER_SRC)?,
                vram_bytes: fp16_bytes * 5 + vec4_bytes * 3 + bgra_bytes,
            }
        };
        self.targets = Some(targets);
        self.frame_index = 0;
        self.descriptors_dirty = true;
        Ok(())
    }

    /// Mandato 34 WS25/WS27: releases the scene-dependent acceleration structures and triangle/instance
    /// buffers (e.g. on scene unload) instead of keeping the previous scene's multi-GB BLAS resident until
    /// the next RTX frame. RTX frames are fence-synchronous; the device wait covers any external user.
    pub(crate) fn release_scene_accel(&mut self, instance: &ash::Instance, device: &ash::Device, mem: &mut VulkanMemoryManager) -> u64 {
        let mut bytes = 0u64;
        if self.accel.is_some() || !self.texture_images.is_empty() {
            unsafe {
                let _ = device.device_wait_idle();
            }
        }
        if let Some(old) = self.accel.take() {
            let as_loader = ash::khr::acceleration_structure::Device::new(instance, device);
            unsafe {
                as_loader.destroy_acceleration_structure(old.tlas, None);
                as_loader.destroy_acceleration_structure(old.blas, None);
                for b in [old.tlas_scratch, old.blas_scratch, old.tris_buf, old.inst_buf, old.vbuf, old.tlas_buf, old.blas_buf] {
                    bytes += b.size;
                    mem.free_buffer_immediate(device, b);
                }
            }
        }
        for (_, tex) in self.texture_images.drain() {
            bytes += tex.size_bytes;
            unsafe { tex.free(device, mem) };
        }
        self.texture_views.fill(self.fallback_texture_view);
        if let Some(hdri) = &self.hdri_image {
            self.texture_views[RT_HDRI_TEXTURE_SLOT as usize] = hdri.view();
        }
        self.cached_scene_key = None;
        self.descriptors_dirty = true;
        self.reset_temporal_history();
        bytes
    }

    /// Ensures persistent BLAS/TLAS is built for the current scene (0.000 ms steady-state!).
    /// Returns `true` if a hardware BLAS/TLAS build must be recorded in this frame's command buffer.
    fn ensure_persistent_accel(
        &mut self,
        instance: &ash::Instance,
        physical_device: vk::PhysicalDevice,
        device: &ash::Device,
        command_pool: vk::CommandPool,
        graphics_queue: vk::Queue,
        mem: &mut VulkanMemoryManager,
        ctx: &EngineContext,
        force_rebuild: bool,
    ) -> Result<bool> {
        let rev_key = {
            let w = ctx.world.read();
            let m = ctx.materials.read();
            let r = ctx.asset_registry.read();
            (w.instance_id(), w.effective_scene_revision(), w.entities.len(), m.revision(), r.mesh_version())
        };
        if !force_rebuild && self.accel.is_some() && self.cached_scene_key == Some(rev_key) {
            return Ok(false); // O(1) steady-state cache hit! Zero entity traversal!
        }
        let sig = Self::compute_scene_signature(ctx);
        if !force_rebuild {
            if let Some(ref a) = self.accel {
                if a.scene_sig == sig {
                    self.cached_scene_key = Some(rev_key);
                    return Ok(false); // Steady-state cache hit! ZERO rebuild!
                }
            }
        }
        self.cached_scene_key = Some(rev_key);
        self.descriptors_dirty = true;
        let as_loader = ash::khr::acceleration_structure::Device::new(instance, device);
        if let Some(old) = self.accel.take() {
            unsafe {
                device.device_wait_idle()?;
                as_loader.destroy_acceleration_structure(old.tlas, None);
                as_loader.destroy_acceleration_structure(old.blas, None);
                for b in [old.tlas_scratch, old.blas_scratch, old.tris_buf, old.inst_buf, old.vbuf, old.tlas_buf, old.blas_buf] {
                    mem.free_buffer_immediate(device, b);
                }
            }
        }

        // UNIFIED SCENE EXTRACTION (§3): Resolve EVERY entity mesh from the exact same `ctx.asset_registry`
        // used by the Rasterizer (`render_frame.rs`) — buildings, roads, terrain, vehicles, characters, palms!
        let w = ctx.world.read();
        let mats = ctx.materials.read();
        let registry = ctx.asset_registry.read();
        let cube_m = MeshData::cube(1.0);
        let sphere_m = MeshData::sphere(0.5, 16, 24);
        let plane_m = MeshData::plane(1.0, 1.0, 1);
        let mut masked_tris = Vec::new();
        let mut tris: Vec<ProdTriGpu> = Vec::new();
        let mut raster_mesh_entities = 0u32;
        let mut ent_count = 0u32;
        let mut resolved_names = std::collections::HashSet::<String>::new();
        let mut missing_meshes = Vec::<String>::new();
        let mut raster_material_entities = 0u32;
        let mut unassigned_material_entities = 0u32;
        let mut resolved_material_entities = 0u32;
        let mut missing_materials = Vec::<String>::new();
        let mut assigned_texture_maps = 0u32;
        let mut resolved_texture_maps = 0u32;
        let mut missing_texture_paths = Vec::<String>::new();
        let mut texture_descriptor_overflow = 0u32;
        let mut sampler_descriptor_overflow = 0u32;
        let mut sampler_indices = std::collections::HashMap::<MaterialSampler, u32>::new();
        self.sampler_descriptors.fill(self.texture_sampler);
        let mut texture_indices = std::collections::HashMap::<(PathBuf, u8, bool), u32>::new();
        let mut active_texture_paths = std::collections::HashSet::<(PathBuf, u8, bool)>::new();
        self.texture_views.fill(self.fallback_texture_view);
        if let Some(hdri) = &self.hdri_image {
            self.texture_views[RT_HDRI_TEXTURE_SLOT as usize] = hdri.view();
        }
        for (&eid, ent) in &w.entities {
            if !ent.active { continue; }
            let Some(ref mesh_id) = ent.mesh else { continue };
            // Skip sky_dome geometry in RT BLAS so miss rays evaluate physical sky cleanly!
            if mesh_id == "sky_dome" { continue; }
            raster_mesh_entities += 1;

            let mat = ent.material.as_deref().and_then(|id| mats.get(id));
            let mut material_tex_indices = [0u32; 4];
            let mut sampler_bits = 0u32;
            raster_material_entities += 1;
            if let Some(material_id) = ent.material.as_deref() {
                if let Some(material) = mat {
                    resolved_material_entities += 1;
                    assigned_texture_maps += [
                        material.albedo_texture.as_ref(),
                        material.normal_texture.as_ref(),
                        material.metallic_roughness_texture.as_ref(),
                        material.emissive_texture.as_ref(),
                    ]
                    .iter()
                    .filter(|map| map.is_some())
                    .count() as u32;
                    let paths = [
                        material.albedo_texture.as_deref(),
                        material.normal_texture.as_deref(),
                        material.metallic_roughness_texture.as_deref(),
                        material.emissive_texture.as_deref(),
                    ];
                    for (map_slot, raw_path) in paths.into_iter().enumerate() {
                        let Some(raw_path) = raw_path else { continue };
                        let path = match resolve_material_texture_path(raw_path, None) {
                            Ok(path) => path,
                            Err(error) => {
                                let item = format!("{raw_path} ({error})");
                                if !missing_texture_paths.contains(&item) { missing_texture_paths.push(item); }
                                continue;
                            }
                        };
                        let cutoff = if map_slot == 0 { alpha_coverage_cutoff(material) } else { 0 };
                        let srgb = material.linear_color_factors && matches!(map_slot, 0 | 3);
                        let key = (path.clone(), cutoff, srgb);
                        let format = if srgb { vk::Format::R8G8B8A8_SRGB } else { vk::Format::R8G8B8A8_UNORM };
                        active_texture_paths.insert(key.clone());
                        let texture_index = if let Some(index) = texture_indices.get(&key) {
                            Some(*index)
                        } else if texture_indices.len() + 1 >= RT_HDRI_TEXTURE_SLOT as usize {
                            texture_descriptor_overflow += 1;
                            None
                        } else {
                            let uploaded = if let Some(texture) = self.texture_images.get(&key) {
                                Some(texture.view())
                            } else {
                                match image::open(&path) {
                                    Ok(image) => {
                                        let image = image.to_rgba8();
                                        let (width, height) = image.dimensions();
                                        let uploaded = unsafe {
                                            if cutoff == 0 {
                                                create_rgba_texture_with_format(instance, physical_device, device, command_pool, graphics_queue, width, height, image.as_raw(), format)
                                                    .map(|(image, memory, view)| RtTextureAllocation::Dedicated(image, memory, view))
                                            } else {
                                                let mips = coverage_mips(image, cutoff, srgb);
                                                mem.create_sampled_mip_image(
                                                    device, command_pool, graphics_queue, "rt_masked_albedo",
                                                    [width, height], format, &mips,
                                                ).map(RtTextureAllocation::Managed)
                                            }
                                        };
                                        match uploaded {
                                            Ok(allocation) => {
                                                let image = match &allocation {
                                                    RtTextureAllocation::Dedicated(image, _, _) => *image,
                                                    RtTextureAllocation::Managed(image) => image.image,
                                                };
                                                let size_bytes = unsafe { device.get_image_memory_requirements(image).size };
                                                let texture = RtTextureImage { allocation, size_bytes };
                                                let view = texture.view();
                                                self.texture_images.insert(key.clone(), texture);
                                                Some(view)
                                            }
                                            Err(error) => {
                                                let item = format!("{} (GPU upload failed: {error})", path.display());
                                                if !missing_texture_paths.contains(&item) { missing_texture_paths.push(item); }
                                                None
                                            }
                                        }
                                    }
                                    Err(error) => {
                                        let item = format!("{} (decode failed: {error})", path.display());
                                        if !missing_texture_paths.contains(&item) { missing_texture_paths.push(item); }
                                        None
                                    }
                                }
                            };
                            uploaded.map(|view| {
                                let index = texture_indices.len() as u32 + 1;
                                texture_indices.insert(key, index);
                                self.texture_views[index as usize] = view;
                                index
                            })
                        };
                        if let Some(index) = texture_index {
                            material_tex_indices[map_slot] = index;
                            resolved_texture_maps += 1;
                            if let Some(state) = material.texture_samplers[map_slot] {
                                let sampler_index = if let Some(&slot) = sampler_indices.get(&state) {
                                    slot
                                } else if sampler_indices.len() + 1 >= RT_SAMPLER_DESCRIPTOR_COUNT as usize {
                                    sampler_descriptor_overflow += 1;
                                    0
                                } else {
                                    let handle = if let Some(&handle) = self.sampler_handles.get(&state) {
                                        handle
                                    } else {
                                        let info = super::material_sampler::sampler_info(state);
                                        let handle = unsafe { device.create_sampler(&info, None)? };
                                        self.sampler_handles.insert(state, handle);
                                        handle
                                    };
                                    let slot = (sampler_indices.len() + 1) as u32;
                                    sampler_indices.insert(state, slot);
                                    self.sampler_descriptors[slot as usize] = handle;
                                    slot
                                };
                                sampler_bits |= sampler_index << (1 + map_slot * 4);
                            }
                        }
                    }
                } else if !missing_materials.iter().any(|missing| missing == material_id) {
                    missing_materials.push(material_id.to_string());
                }
            } else {
                unassigned_material_entities += 1;
            }

            let reg_mesh = registry.peek_mesh_by_name(mesh_id);
            let mesh_ref: &MeshData = if let Some(ref arc_m) = reg_mesh {
                resolved_names.insert(mesh_id.clone());
                arc_m.as_ref()
            } else if mesh_id == "sphere" {
                &sphere_m
            } else if mesh_id == "plane" {
                &plane_m
            } else if mesh_id == "cube" {
                &cube_m
            } else {
                if !missing_meshes.contains(mesh_id) {
                    missing_meshes.push(mesh_id.clone());
                }
                continue;
            };

            let (albedo_factor, met, rough, em, emiss_str) = if let Some(m) = mat {
                (m.base_color, m.metallic, m.effective_roughness(), m.emissive, m.emissive_strength)
            } else {
                ([0.75, 0.75, 0.75, 1.0], 0.0, 0.5, [0.0; 3], 0.0)
            };
            let clear_coat = mat.is_some_and(|m| {
                m.shading_model == engine_core::material::MaterialShadingModel::ClearCoat
                    || m.pbr_ext.clearcoat > 0.05
            });
            let transmission = mat.map_or(0.0, |m| m.pbr_ext.transmission.clamp(0.0, 1.0));
            let ior = mat.map_or(1.5, |m| m.pbr_ext.ior.clamp(1.0, 2.5));
            let masked = mat.is_some_and(|m| m.blend_mode == MaterialBlendMode::Masked);
            let opacity = mat.map_or(1.0, |m| m.opacity.clamp(0.0, 1.0));
            let alpha_cutoff = mat.map_or(0.5, |m| m.alpha_cutoff.clamp(0.0, 1.0));
            let occlusion = mat.map_or(1.0, |m| m.ambient_occlusion);
            let linear_factors = mat.is_some_and(|m| m.linear_color_factors);
            let model = w.world_matrix(eid);
            let nmat = Mat3::from_mat4(model).inverse().transpose();
            let pat = material_pattern_id(ent.material.as_deref());
            // These indices remain unique for the lifetime of the acceleration structure.
            // Building a new structure resets history before the indices can be reused.
            ent_count += 1;
            for ti in mesh_ref.indices.chunks_exact(3) {
                let (i0, i1, i2) = (ti[0] as usize, ti[1] as usize, ti[2] as usize);
                if i0 >= mesh_ref.vertices.len() || i1 >= mesh_ref.vertices.len() || i2 >= mesh_ref.vertices.len() {
                    continue;
                }
                let v0 = &mesh_ref.vertices[i0];
                let v1 = &mesh_ref.vertices[i1];
                let v2 = &mesh_ref.vertices[i2];
                let p0 = model.transform_point3(Vec3::from_array(v0.position));
                let p1 = model.transform_point3(Vec3::from_array(v1.position));
                let p2 = model.transform_point3(Vec3::from_array(v2.position));
                let n0 = (nmat * Vec3::from_array(v0.normal)).normalize_or_zero();
                let n1 = (nmat * Vec3::from_array(v1.normal)).normalize_or_zero();
                let n2 = (nmat * Vec3::from_array(v2.normal)).normalize_or_zero();
                // Preserve the raster PBR shader's raw vertex-color multiplier semantics.
                let vertex_color = |color: [f32; 4]| {
                    [
                        color[0].clamp(0.0, 1.0),
                        color[1].clamp(0.0, 1.0),
                        color[2].clamp(0.0, 1.0),
                        color[3].clamp(0.0, 1.0),
                    ]
                };
                let group = if masked { &mut masked_tris } else { &mut tris };
                group.push(ProdTriGpu {
                    n0: [n0.x, n0.y, n0.z, opacity],
                    n1: [n1.x, n1.y, n1.z, alpha_cutoff],
                    n2: [n2.x, n2.y, n2.z, occlusion],
                    uv01: [v0.uv[0], v0.uv[1], v1.uv[0], v1.uv[1]],
                    uv2: [v2.uv[0], v2.uv[1], emiss_str, transmission],
                    color0: vertex_color(v0.color),
                    color1: vertex_color(v1.color),
                    color2: vertex_color(v2.color),
                    p0: [p0.x, p0.y, p0.z, 0.0],
                    p1: [p1.x, p1.y, p1.z, ior],
                    p2: [p2.x, p2.y, p2.z, 0.0],
                    albedo_met: [albedo_factor[0], albedo_factor[1], albedo_factor[2], met],
                    emissive_rough: [em[0], em[1], em[2], rough],
                    inst_mat: [ent_count, pat, u32::from(clear_coat), u32::from(linear_factors) | sampler_bits],
                    tex_indices: material_tex_indices,
                });
            }
        }
        let current_texture_infos: Vec<vk::DescriptorImageInfo> = self.texture_views.iter()
            .map(|&view| vk::DescriptorImageInfo::default().image_view(view).image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL))
            .collect();
        let current_texture_write = [vk::WriteDescriptorSet::default()
            .dst_set(self.dsets[0])
            .dst_binding(8)
            .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
            .descriptor_count(RT_TEXTURE_DESCRIPTOR_COUNT)
            .image_info(&current_texture_infos)];
        unsafe { device.update_descriptor_sets(&current_texture_write, &[]) };
        let stale_texture_paths: Vec<_> = self.texture_images.keys()
            .filter(|path| !active_texture_paths.contains(*path))
            .cloned()
            .collect();
        for path in stale_texture_paths {
            if let Some(texture) = self.texture_images.remove(&path) {
                unsafe { texture.free(device, mem) };
            }
        }
        let parity = SceneParityDiagnostics {
            raster_active_mesh_entities: raster_mesh_entities,
            rtx_extracted_entities: ent_count,
            unique_meshes_resolved_from_registry: resolved_names.len() as u32,
            parity_100_percent: missing_meshes.is_empty() && ent_count == raster_mesh_entities,
            missing_meshes_in_registry: missing_meshes,
            raster_material_entities,
            unassigned_material_entities,
            resolved_material_entities,
            missing_materials,
            assigned_texture_maps,
            resolved_texture_maps,
            missing_texture_paths: missing_texture_paths.clone(),
            texture_descriptor_overflow,
            sampler_descriptor_overflow,
            material_parity_100_percent: unassigned_material_entities == 0
                && raster_material_entities == resolved_material_entities
                && resolved_texture_maps == assigned_texture_maps
                && missing_texture_paths.is_empty()
                && texture_descriptor_overflow == 0
                && sampler_descriptor_overflow == 0,
        };
        if tris.is_empty() && masked_tris.is_empty() {
            tris.push(ProdTriGpu {
                n0: [0.0, 1.0, 0.0, 0.0], n1: [0.0, 1.0, 0.0, 0.0], n2: [0.0, 1.0, 0.0, 1.0],
                uv01: [0.0; 4], uv2: [0.0; 4],
                color0: [1.0; 4], color1: [1.0; 4], color2: [1.0; 4],
                p0: [-1.0, 0.0, -1.0, 0.0], p1: [1.0, 0.0, -1.0, 0.0], p2: [0.0, 0.0, 1.0, 0.0],
                albedo_met: [0.5, 0.5, 0.5, 0.0], emissive_rough: [0.0, 0.0, 0.0, 0.5], inst_mat: [1, 0, 0, 0],
                tex_indices: [0; 4],
            });
        }
        let opaque_tri_count = tris.len() as u32;
        tris.append(&mut masked_tris);
        drop(masked_tris);
        let tri_count = tris.len() as u32;
        let positions: Vec<[f32; 3]> = tris.iter().flat_map(|tri| {
            [tri.p0, tri.p1, tri.p2].map(|p| [p[0], p[1], p[2]])
        }).collect();

        // Upload vertex & triangle buffers into DEVICE_LOCAL VRAM!
        let vbuf = unsafe {
            mem.create_device_local_buffer(
                device, command_pool, graphics_queue, "prod_blas_verts",
                bytemuck::cast_slice(&positions),
                vk::BufferUsageFlags::ACCELERATION_STRUCTURE_BUILD_INPUT_READ_ONLY_KHR | vk::BufferUsageFlags::SHADER_DEVICE_ADDRESS,
            )?
        };
        let tris_buf = unsafe {
            mem.create_device_local_buffer(
                device, command_pool, graphics_queue, "prod_tris_dev",
                bytemuck::cast_slice(&tris),
                vk::BufferUsageFlags::STORAGE_BUFFER,
            )?
        };
        let vbuf_addr = unsafe { bda(device, vbuf.buffer) };

        let (blas_geom, blas_ranges) = triangle_geometries(vbuf_addr, opaque_tri_count, tri_count);
        let blas_counts: Vec<_> = blas_ranges.iter().map(|range| range.primitive_count).collect();
        let blas_q = vk::AccelerationStructureBuildGeometryInfoKHR::default()
            .ty(vk::AccelerationStructureTypeKHR::BOTTOM_LEVEL)
            .flags(vk::BuildAccelerationStructureFlagsKHR::PREFER_FAST_TRACE | vk::BuildAccelerationStructureFlagsKHR::ALLOW_UPDATE)
            .mode(vk::BuildAccelerationStructureModeKHR::BUILD)
            .geometries(&blas_geom);
        let mut blas_sz = vk::AccelerationStructureBuildSizesInfoKHR::default();
        unsafe {
            as_loader.get_acceleration_structure_build_sizes(vk::AccelerationStructureBuildTypeKHR::DEVICE, &blas_q, &blas_counts, &mut blas_sz);
        }
        let blas_buf = unsafe {
            mem.create_device_local_empty_buffer(device, "prod_blas", blas_sz.acceleration_structure_size.max(256), vk::BufferUsageFlags::ACCELERATION_STRUCTURE_STORAGE_KHR | vk::BufferUsageFlags::SHADER_DEVICE_ADDRESS)?
        };
        let blas = unsafe {
            as_loader.create_acceleration_structure(&vk::AccelerationStructureCreateInfoKHR::default().buffer(blas_buf.buffer).size(blas_sz.acceleration_structure_size).ty(vk::AccelerationStructureTypeKHR::BOTTOM_LEVEL), None)?
        };
        let blas_addr = unsafe { as_loader.get_acceleration_structure_device_address(&vk::AccelerationStructureDeviceAddressInfoKHR::default().acceleration_structure(blas)) };
        let blas_scratch = unsafe {
            mem.create_device_local_empty_buffer(device, "prod_blas_scratch", blas_sz.build_scratch_size.max(256) + 256, vk::BufferUsageFlags::STORAGE_BUFFER | vk::BufferUsageFlags::SHADER_DEVICE_ADDRESS)?
        };

        let inst_raw = vk::AccelerationStructureInstanceKHR {
            transform: vk::TransformMatrixKHR { matrix: [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0] },
            instance_custom_index_and_mask: vk::Packed24_8::new(0, 0xFF),
            instance_shader_binding_table_record_offset_and_flags: vk::Packed24_8::new(0, vk::GeometryInstanceFlagsKHR::TRIANGLE_FACING_CULL_DISABLE.as_raw() as u8),
            acceleration_structure_reference: vk::AccelerationStructureReferenceKHR { device_handle: blas_addr },
        };
        let inst_bytes = unsafe { std::slice::from_raw_parts(&inst_raw as *const _ as *const u8, std::mem::size_of::<vk::AccelerationStructureInstanceKHR>()) };
        let inst_buf = unsafe {
            mem.create_device_local_buffer(device, command_pool, graphics_queue, "prod_tlas_inst", inst_bytes, vk::BufferUsageFlags::ACCELERATION_STRUCTURE_BUILD_INPUT_READ_ONLY_KHR | vk::BufferUsageFlags::SHADER_DEVICE_ADDRESS)?
        };
        let inst_addr = unsafe { bda(device, inst_buf.buffer) };
        let tlas_geom = [vk::AccelerationStructureGeometryKHR::default()
            .geometry_type(vk::GeometryTypeKHR::INSTANCES)
            .flags(vk::GeometryFlagsKHR::OPAQUE)
            .geometry(vk::AccelerationStructureGeometryDataKHR {
                instances: vk::AccelerationStructureGeometryInstancesDataKHR::default().array_of_pointers(false).data(vk::DeviceOrHostAddressConstKHR { device_address: inst_addr }),
            })];
        let tlas_q = vk::AccelerationStructureBuildGeometryInfoKHR::default()
            .ty(vk::AccelerationStructureTypeKHR::TOP_LEVEL)
            .flags(vk::BuildAccelerationStructureFlagsKHR::PREFER_FAST_TRACE | vk::BuildAccelerationStructureFlagsKHR::ALLOW_UPDATE)
            .mode(vk::BuildAccelerationStructureModeKHR::BUILD)
            .geometries(&tlas_geom);
        let mut tlas_sz = vk::AccelerationStructureBuildSizesInfoKHR::default();
        unsafe {
            as_loader.get_acceleration_structure_build_sizes(vk::AccelerationStructureBuildTypeKHR::DEVICE, &tlas_q, &[1], &mut tlas_sz);
        }
        let tlas_buf = unsafe {
            mem.create_device_local_empty_buffer(device, "prod_tlas", tlas_sz.acceleration_structure_size.max(256), vk::BufferUsageFlags::ACCELERATION_STRUCTURE_STORAGE_KHR | vk::BufferUsageFlags::SHADER_DEVICE_ADDRESS)?
        };
        let tlas = unsafe {
            as_loader.create_acceleration_structure(&vk::AccelerationStructureCreateInfoKHR::default().buffer(tlas_buf.buffer).size(tlas_sz.acceleration_structure_size).ty(vk::AccelerationStructureTypeKHR::TOP_LEVEL), None)?
        };
        let tlas_scratch = unsafe {
            mem.create_device_local_empty_buffer(device, "prod_tlas_scratch", tlas_sz.build_scratch_size.max(256) + 256, vk::BufferUsageFlags::STORAGE_BUFFER | vk::BufferUsageFlags::SHADER_DEVICE_ADDRESS)?
        };

        let vram_bytes = blas_buf.size + tlas_buf.size + vbuf.size + tris_buf.size + inst_buf.size + blas_scratch.size + tlas_scratch.size;
        self.accel = Some(PersistentAccel {
            scene_sig: sig, opaque_tri_count, tri_count, ent_count, parity, blas, tlas,
            blas_buf, tlas_buf, vbuf, inst_buf, tris_buf, blas_scratch, tlas_scratch, vram_bytes,
        });
        self.frame_index = 0;
        Ok(true)
    }

    /// Executes 1 steady-state frame of the Production `DEVICE_LOCAL` Hybrid RTX Engine.
    /// Zero per-frame buffer allocations, zero CPU readback (unless `save_png_path` is `Some`).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn render_frame_device_local(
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
    ) -> Result<RtxProductionFrameMetrics> {
        self.ensure_targets(device, mem, width, height)?;
        let need_build = self.ensure_persistent_accel(instance, physical_device, device, command_pool, graphics_queue, mem, ctx, false)?;

        let as_loader = ash::khr::acceleration_structure::Device::new(instance, device);
        let accel = self.accel.as_ref().context("accel missing")?;
        let targets = self.targets.as_ref().context("targets missing")?;

        // Extract lights (Mandato 22.01B: shared physical_lighting evaluation for Directional, Point, Spot & Rect)
        let mut sun_dir_world: Option<Vec3> = None;
        let mut sun_lin_col_world: Option<[f32; 3]> = None;
        let mut sun_int_world: Option<f32> = None;
        let mut sky_world = None;
        let mut has_directional = false;
        let mut has_skylight = false;
        let mut area_pos_rad = [0.0f32, 3.9, 0.0, 14.0];
        let mut area_col_int = [1.0f32, 0.94, 0.84, 0.0];
        let mut area_size_on = [1.0f32, 1.0, 0.0, 0.0];
        let mut point_pos_rad = [0.0f32, 4.0, 2.0, 18.0];
        let mut point_col_int = [1.0f32, 0.90, 0.78, 0.0];
        let mut point_phys_cfg = [0.0f32, 0.05, 0.0, 0.05];
        let mut spot_pos_rad = [0.0f32, 4.0, 0.0, 18.0];
        let mut spot_col_int = [1.0f32, 0.95, 0.88, 0.0];
        let mut spot_dir = Vec3::NEG_Y;
        let mut spot_cone_phys = [0.9f32, 0.8, 0.0, 0.05];
        {
            let w = ctx.world.read();
            for ent in w.entities.values() {
                let Some(ref l) = ent.light else { continue };
                has_directional |= l.kind == LightKind::Directional;
                has_skylight |= l.kind == LightKind::SkyLight;
                if !ent.active {
                    continue;
                }
                let ev = crate::physical_lighting::evaluate_light_component(l);
                let lc = ev.linear_color;
                match l.kind {
                    LightKind::Directional => {
                        let sdir = (-ent.transform.forward()).normalize_or_zero();
                        if sdir.length_squared() > 0.01 {
                            sun_dir_world = Some(sdir);
                        }
                        sun_lin_col_world = Some(lc);
                        sun_int_world = Some(ev.intensity);
                    }
                    LightKind::SkyLight => sky_world = Some((ev.srgb_color, ev.intensity)),
                    LightKind::Rect | LightKind::Disk | LightKind::Sphere | LightKind::Tube => {
                        let (hw, hh, shape_code) = match l.kind {
                            LightKind::Rect => (l.rect_width.max(0.2) * 0.5, l.rect_height.max(0.2) * 0.5, 1.0f32),
                            LightKind::Disk => (ev.source_radius, ev.source_radius, 2.0f32),
                            LightKind::Sphere => (ev.source_radius, ev.source_radius, 3.0f32),
                            LightKind::Tube => (l.tube_length.max(0.2) * 0.5, ev.source_radius, 4.0f32),
                            _ => (0.5, 0.5, 1.0),
                        };
                        area_pos_rad = [ent.transform.position.x, ent.transform.position.y, ent.transform.position.z, l.radius.max(0.5)];
                        area_col_int = [lc[0], lc[1], lc[2], ev.intensity];
                        area_size_on = [hw, hh, if l.two_sided { 1.0 } else { 0.0 }, shape_code];
                        point_phys_cfg[2] = if ev.physical_mode { 1.0 } else { 0.0 };
                        point_phys_cfg[3] = ev.source_radius;
                    }
                    LightKind::Point => {
                        if !ev.physical_mode && (ent.name.contains("Ceiling") || ent.name.contains("Softbox") || ent.name.contains("Key")) && area_size_on[3] < 0.5 {
                            area_pos_rad = [ent.transform.position.x, ent.transform.position.y, ent.transform.position.z, l.radius.max(10.0)];
                            area_col_int = [lc[0], lc[1], lc[2], ev.intensity];
                            area_size_on = [0.95, 0.95, 0.0, 1.0];
                        } else if point_col_int[3] <= 0.001 && !ent.name.contains("SkyFill") {
                            point_pos_rad = [ent.transform.position.x, ent.transform.position.y, ent.transform.position.z, l.radius.max(0.5)];
                            point_col_int = [lc[0], lc[1], lc[2], ev.intensity];
                            point_phys_cfg[0] = if ev.physical_mode { 1.0 } else { 0.0 };
                            point_phys_cfg[1] = ev.source_radius;
                        }
                    }
                    LightKind::Spot => {
                        if spot_col_int[3] <= 0.001 {
                            let sfwd = ent.transform.forward().normalize_or_zero();
                            spot_dir = if sfwd.length_squared() > 0.01 { sfwd } else { Vec3::NEG_Y };
                            let cos_inner = l.inner_cone_deg.clamp(1.0, 85.0).to_radians().cos();
                            let cos_outer = l.outer_cone_deg.max(l.inner_cone_deg + 1.0).clamp(2.0, 89.0).to_radians().cos();
                            spot_pos_rad = [ent.transform.position.x, ent.transform.position.y, ent.transform.position.z, l.radius.max(0.5)];
                            spot_col_int = [lc[0], lc[1], lc[2], ev.intensity];
                            spot_cone_phys = [cos_inner, cos_outer, if ev.physical_mode { 1.0 } else { 0.0 }, ev.source_radius];
                        }
                    }
                }
            }
        }

        // Camera basis + view-proj for temporal reprojection
        let fwd = (camera.target - camera.position).normalize_or_zero();
        let fwd = if fwd.length_squared() < 1e-4 { Vec3::NEG_Z } else { fwd };
        let right = fwd.cross(Vec3::Y).normalize_or_zero();
        let up = right.cross(fwd).normalize_or_zero();
        let aspect = width as f32 / height.max(1) as f32;
        let view = Mat4::look_at_rh(camera.position, camera.target, Vec3::Y);
        let proj = Mat4::perspective_rh(camera.fov_degrees.to_radians(), aspect, 0.05, 500.0);
        let curr_vp = proj * view;
        let (prev_vp, prev_eye) = if self.frame_index == 0 {
            (curr_vp, camera.position)
        } else {
            (self.prev_view_proj, self.prev_cam_pos)
        };

        let (gi_spp, sh_spp, ao_spp, refl_rough_max) = budget.sample_counts();
        let wb = settings.color_grading.white_balance_rgb();
        let sun_dir = sun_dir_world.unwrap_or_else(|| settings.sun_direction.normalize_or_zero());
        let sun_lin = sun_lin_col_world.unwrap_or([
            srgb_to_lin(settings.sun_color[0]),
            srgb_to_lin(settings.sun_color[1]),
            srgb_to_lin(settings.sun_color[2]),
        ]);
        let sun_int = sun_int_world.unwrap_or(if has_directional { 0.0 } else { settings.sun_intensity });
        let (sky_color, gi_intensity) = sky_world.unwrap_or((
            settings.sky_color,
            if has_skylight { 0.0 } else { settings.gi_intensity },
        ));
        let mut flags = 4u32; // Shadows
        if gi_intensity > 0.001 { flags |= 32; } // IBL only when sky/environment intensity > 0
        if settings.gi_enabled && gi_intensity > 0.001 { flags |= 1; }
        if settings.ssr_enabled || settings.rt_enabled { flags |= 2; }
        if settings.contact_shadows_enabled { flags |= 8; }
        if temporal_enabled { flags |= 16; }

        let fog_density = if settings.rtx_height_fog_enabled && settings.view_mode == ViewportMode::Lit {
            settings.fog_density.max(0.0)
        } else {
            0.0
        };
        let params = ProdParamsGpu {
            cam_pos: [camera.position.x, camera.position.y, camera.position.z, (camera.fov_degrees.to_radians() * 0.5).tan()],
            cam_right: [right.x, right.y, right.z, aspect],
            cam_up: [up.x, up.y, up.z, settings.effective_exposure()],
            cam_fwd: [fwd.x, fwd.y, fwd.z, settings.bloom_intensity],
            prev_view_proj: prev_vp.to_cols_array_2d(),
            sun_dir_int: [sun_dir.x, sun_dir.y, sun_dir.z, sun_int],
            sun_col_rad: [sun_lin[0], sun_lin[1], sun_lin[2], 0.026],
            sky_col_gi: [
                srgb_to_lin(sky_color[0]),
                srgb_to_lin(sky_color[1]),
                srgb_to_lin(sky_color[2]),
                gi_intensity.max(0.0),
            ],
            ground_col_ao: [srgb_to_lin(settings.ground_bounce_color[0]), srgb_to_lin(settings.ground_bounce_color[1]), srgb_to_lin(settings.ground_bounce_color[2]), 0.82],
            area_pos_rad,
            area_col_int,
            area_size_on,
            point_pos_rad,
            point_col_int,
            point_phys_cfg,
            spot_pos_rad,
            spot_col_int,
            spot_dir_fog: [spot_dir.x, spot_dir.y, spot_dir.z, fog_density],
            spot_cone_phys,
            grading_wb_con: [wb[0], wb[1], wb[2], settings.color_grading.contrast],
            grading_lift_vib: [settings.color_grading.lift[0], settings.color_grading.lift[1], settings.color_grading.lift[2], settings.color_grading.vibrance],
            grading_gam_vig: [settings.color_grading.gamma[0], settings.color_grading.gamma[1], settings.color_grading.gamma[2], settings.vignette],
            grading_gain_tm: [settings.color_grading.gain[0], settings.color_grading.gain[1], settings.color_grading.gain[2], settings.tone_mapper as u32 as f32],
            dims_flags: [width, height, self.frame_index, flags],
            geometry_bases: [0, accel.opaque_tri_count, 0, 0],
            budget_cfg: [gi_spp, sh_spp, ao_spp, (refl_rough_max * 1000.0) as u32],
            prev_cam_pos: prev_eye.extend(0.0).to_array(),
            hdri_cfg: [
                if self.hdri_image.is_some() { 1.0 } else { 0.0 },
                settings.hdri_rotation_deg.to_radians(),
                settings.hdri_intensity.max(0.01),
                if settings.rtx_half_res_gi { 1.0 } else { 0.0 },
            ],
        };
        self.params_buf.write_mapped(bytemuck::bytes_of(&params));
        self.ray_counter_buf.write_mapped(&[0u8; 16]);

        // Ping-pong history & gbuffer by frame_index parity!
        let ping = (self.frame_index & 1) == 0;
        let (hist_in, hist_out) = if ping { (targets.history_a.buffer, targets.history_b.buffer) } else { (targets.history_b.buffer, targets.history_a.buffer) };
        let (gb_curr, gb_prev) = if ping { (targets.gbuf_a.buffer, targets.gbuf_b.buffer) } else { (targets.gbuf_b.buffer, targets.gbuf_a.buffer) };

        let bi_gc = [vk::DescriptorBufferInfo::default().buffer(gb_curr).range(vk::WHOLE_SIZE)];
        let bi_gp = [vk::DescriptorBufferInfo::default().buffer(gb_prev).range(vk::WHOLE_SIZE)];
        let bi_hi = [vk::DescriptorBufferInfo::default().buffer(hist_in).range(vk::WHOLE_SIZE)];
        let bi_ho = [vk::DescriptorBufferInfo::default().buffer(hist_out).range(vk::WHOLE_SIZE)];
        if self.descriptors_dirty {
            let tlas_arr = [accel.tlas];
            let mut as_write = vk::WriteDescriptorSetAccelerationStructureKHR::default().acceleration_structures(&tlas_arr);
            let bi_p = [vk::DescriptorBufferInfo::default().buffer(self.params_buf.buffer).range(vk::WHOLE_SIZE)];
            let bi_t = [vk::DescriptorBufferInfo::default().buffer(accel.tris_buf.buffer).range(vk::WHOLE_SIZE)];
            let bi_hdr = [vk::DescriptorBufferInfo::default().buffer(targets.hdr_fp16.buffer).range(vk::WHOLE_SIZE)];
            let bi_alb = [vk::DescriptorBufferInfo::default().buffer(targets.albedo_fp16.buffer).range(vk::WHOLE_SIZE)];
            let bi_pos = [vk::DescriptorBufferInfo::default().buffer(targets.hit_positions.buffer).range(vk::WHOLE_SIZE)];
            let bi_rc = [vk::DescriptorBufferInfo::default().buffer(self.ray_counter_buf.buffer).range(vk::WHOLE_SIZE)];
            let bi_den = [vk::DescriptorBufferInfo::default().buffer(targets.denoised_fp16.buffer).range(vk::WHOLE_SIZE)];
            let bi_out = [vk::DescriptorBufferInfo::default().buffer(targets.bgra_out.buffer).range(vk::WHOLE_SIZE)];
            let rt_texture_infos: Vec<vk::DescriptorImageInfo> = self.texture_views.iter()
                .map(|&view| vk::DescriptorImageInfo::default().image_view(view).image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL))
                .collect();
            let rt_sampler_info = self.sampler_descriptors.map(|sampler|
                vk::DescriptorImageInfo::default().sampler(sampler)
            );

            let mut w0 = vk::WriteDescriptorSet::default().dst_set(self.dsets[0]).dst_binding(0).descriptor_type(vk::DescriptorType::ACCELERATION_STRUCTURE_KHR).descriptor_count(1);
            w0.p_next = &mut as_write as *mut _ as *const std::ffi::c_void;
            let writes = [
                w0,
                vk::WriteDescriptorSet::default().dst_set(self.dsets[0]).dst_binding(1).descriptor_type(vk::DescriptorType::STORAGE_BUFFER).buffer_info(&bi_p),
                vk::WriteDescriptorSet::default().dst_set(self.dsets[0]).dst_binding(2).descriptor_type(vk::DescriptorType::STORAGE_BUFFER).buffer_info(&bi_t),
                vk::WriteDescriptorSet::default().dst_set(self.dsets[0]).dst_binding(3).descriptor_type(vk::DescriptorType::STORAGE_BUFFER).buffer_info(&bi_hdr),
                vk::WriteDescriptorSet::default().dst_set(self.dsets[0]).dst_binding(4).descriptor_type(vk::DescriptorType::STORAGE_BUFFER).buffer_info(&bi_gc),
                vk::WriteDescriptorSet::default().dst_set(self.dsets[0]).dst_binding(5).descriptor_type(vk::DescriptorType::STORAGE_BUFFER).buffer_info(&bi_pos),
                vk::WriteDescriptorSet::default().dst_set(self.dsets[0]).dst_binding(6).descriptor_type(vk::DescriptorType::STORAGE_BUFFER).buffer_info(&bi_rc),
                vk::WriteDescriptorSet::default().dst_set(self.dsets[0]).dst_binding(7).descriptor_type(vk::DescriptorType::STORAGE_BUFFER).buffer_info(&bi_alb),
                vk::WriteDescriptorSet::default().dst_set(self.dsets[0]).dst_binding(8).descriptor_type(vk::DescriptorType::SAMPLED_IMAGE).descriptor_count(RT_TEXTURE_DESCRIPTOR_COUNT).image_info(&rt_texture_infos),
                vk::WriteDescriptorSet::default().dst_set(self.dsets[0]).dst_binding(9).descriptor_type(vk::DescriptorType::SAMPLER).image_info(&rt_sampler_info),
                vk::WriteDescriptorSet::default().dst_set(self.dsets[1]).dst_binding(0).descriptor_type(vk::DescriptorType::STORAGE_BUFFER).buffer_info(&bi_p),
                vk::WriteDescriptorSet::default().dst_set(self.dsets[1]).dst_binding(1).descriptor_type(vk::DescriptorType::STORAGE_BUFFER).buffer_info(&bi_hdr),
                vk::WriteDescriptorSet::default().dst_set(self.dsets[1]).dst_binding(2).descriptor_type(vk::DescriptorType::STORAGE_BUFFER).buffer_info(&bi_gc),
                vk::WriteDescriptorSet::default().dst_set(self.dsets[1]).dst_binding(3).descriptor_type(vk::DescriptorType::STORAGE_BUFFER).buffer_info(&bi_pos),
                vk::WriteDescriptorSet::default().dst_set(self.dsets[1]).dst_binding(4).descriptor_type(vk::DescriptorType::STORAGE_BUFFER).buffer_info(&bi_hi),
                vk::WriteDescriptorSet::default().dst_set(self.dsets[1]).dst_binding(5).descriptor_type(vk::DescriptorType::STORAGE_BUFFER).buffer_info(&bi_gp),
                vk::WriteDescriptorSet::default().dst_set(self.dsets[1]).dst_binding(6).descriptor_type(vk::DescriptorType::STORAGE_BUFFER).buffer_info(&bi_ho),
                vk::WriteDescriptorSet::default().dst_set(self.dsets[1]).dst_binding(7).descriptor_type(vk::DescriptorType::STORAGE_BUFFER).buffer_info(&bi_den),
                vk::WriteDescriptorSet::default().dst_set(self.dsets[2]).dst_binding(0).descriptor_type(vk::DescriptorType::STORAGE_BUFFER).buffer_info(&bi_p),
                vk::WriteDescriptorSet::default().dst_set(self.dsets[2]).dst_binding(1).descriptor_type(vk::DescriptorType::STORAGE_BUFFER).buffer_info(&bi_den),
                vk::WriteDescriptorSet::default().dst_set(self.dsets[2]).dst_binding(2).descriptor_type(vk::DescriptorType::STORAGE_BUFFER).buffer_info(&bi_out),
                vk::WriteDescriptorSet::default().dst_set(self.dsets[2]).dst_binding(3).descriptor_type(vk::DescriptorType::STORAGE_BUFFER).buffer_info(&bi_alb),
                vk::WriteDescriptorSet::default().dst_set(self.dsets[2]).dst_binding(4).descriptor_type(vk::DescriptorType::STORAGE_BUFFER).buffer_info(&bi_gc),
                vk::WriteDescriptorSet::default().dst_set(self.dsets[2]).dst_binding(5).descriptor_type(vk::DescriptorType::STORAGE_BUFFER).buffer_info(&bi_pos),
            ];
            unsafe { device.update_descriptor_sets(&writes, &[]) };
            self.descriptors_dirty = false;
        } else {
            let ping_writes = [
                vk::WriteDescriptorSet::default().dst_set(self.dsets[0]).dst_binding(4).descriptor_type(vk::DescriptorType::STORAGE_BUFFER).buffer_info(&bi_gc),
                vk::WriteDescriptorSet::default().dst_set(self.dsets[1]).dst_binding(2).descriptor_type(vk::DescriptorType::STORAGE_BUFFER).buffer_info(&bi_gc),
                vk::WriteDescriptorSet::default().dst_set(self.dsets[1]).dst_binding(4).descriptor_type(vk::DescriptorType::STORAGE_BUFFER).buffer_info(&bi_hi),
                vk::WriteDescriptorSet::default().dst_set(self.dsets[1]).dst_binding(5).descriptor_type(vk::DescriptorType::STORAGE_BUFFER).buffer_info(&bi_gp),
                vk::WriteDescriptorSet::default().dst_set(self.dsets[1]).dst_binding(6).descriptor_type(vk::DescriptorType::STORAGE_BUFFER).buffer_info(&bi_ho),
                vk::WriteDescriptorSet::default().dst_set(self.dsets[2]).dst_binding(4).descriptor_type(vk::DescriptorType::STORAGE_BUFFER).buffer_info(&bi_gc),
            ];
            unsafe { device.update_descriptor_sets(&ping_writes, &[]) };
        }

        let gx = width.div_ceil(8);
        let gy = height.div_ceil(8);
        let did_tlas_update = !need_build && force_tlas_refit;

        unsafe {
            device.reset_fences(&[self.fence])?;
            device.reset_command_buffer(self.cmd, vk::CommandBufferResetFlags::empty())?;
            device.begin_command_buffer(self.cmd, &vk::CommandBufferBeginInfo::default().flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT))?;
            device.cmd_reset_query_pool(self.cmd, self.qpool, 0, 5);
            device.cmd_write_timestamp(self.cmd, vk::PipelineStageFlags::TOP_OF_PIPE, self.qpool, 0);

            if need_build || did_tlas_update {
                if need_build {
                    let vaddr = bda(device, accel.vbuf.buffer);
                    let (bg, br) = triangle_geometries(vaddr, accel.opaque_tri_count, accel.tri_count);
                    let bsc = (bda(device, accel.blas_scratch.buffer) + 255) & !255;
                    let bi = [vk::AccelerationStructureBuildGeometryInfoKHR::default()
                        .ty(vk::AccelerationStructureTypeKHR::BOTTOM_LEVEL)
                        .flags(vk::BuildAccelerationStructureFlagsKHR::PREFER_FAST_TRACE | vk::BuildAccelerationStructureFlagsKHR::ALLOW_UPDATE)
                        .mode(vk::BuildAccelerationStructureModeKHR::BUILD)
                        .dst_acceleration_structure(accel.blas)
                        .geometries(&bg)
                        .scratch_data(vk::DeviceOrHostAddressKHR { device_address: bsc })];
                    as_loader.cmd_build_acceleration_structures(self.cmd, &bi, &[&br]);
                    let as_b = [vk::MemoryBarrier::default().src_access_mask(vk::AccessFlags::ACCELERATION_STRUCTURE_WRITE_KHR).dst_access_mask(vk::AccessFlags::ACCELERATION_STRUCTURE_READ_KHR | vk::AccessFlags::ACCELERATION_STRUCTURE_WRITE_KHR)];
                    device.cmd_pipeline_barrier(self.cmd, vk::PipelineStageFlags::ACCELERATION_STRUCTURE_BUILD_KHR, vk::PipelineStageFlags::ACCELERATION_STRUCTURE_BUILD_KHR, vk::DependencyFlags::empty(), &as_b, &[], &[]);
                }
                let iaddr = bda(device, accel.inst_buf.buffer);
                let tg = [vk::AccelerationStructureGeometryKHR::default()
                    .geometry_type(vk::GeometryTypeKHR::INSTANCES)
                    .flags(vk::GeometryFlagsKHR::OPAQUE)
                    .geometry(vk::AccelerationStructureGeometryDataKHR {
                        instances: vk::AccelerationStructureGeometryInstancesDataKHR::default().array_of_pointers(false).data(vk::DeviceOrHostAddressConstKHR { device_address: iaddr }),
                    })];
                let tsc = (bda(device, accel.tlas_scratch.buffer) + 255) & !255;
                let mut ti = vk::AccelerationStructureBuildGeometryInfoKHR::default()
                    .ty(vk::AccelerationStructureTypeKHR::TOP_LEVEL)
                    .flags(vk::BuildAccelerationStructureFlagsKHR::PREFER_FAST_TRACE | vk::BuildAccelerationStructureFlagsKHR::ALLOW_UPDATE)
                    .mode(if did_tlas_update { vk::BuildAccelerationStructureModeKHR::UPDATE } else { vk::BuildAccelerationStructureModeKHR::BUILD })
                    .dst_acceleration_structure(accel.tlas)
                    .geometries(&tg)
                    .scratch_data(vk::DeviceOrHostAddressKHR { device_address: tsc });
                if did_tlas_update {
                    ti = ti.src_acceleration_structure(accel.tlas);
                }
                let tr = [vk::AccelerationStructureBuildRangeInfoKHR::default().primitive_count(1)];
                as_loader.cmd_build_acceleration_structures(self.cmd, &[ti], &[&tr]);
                let to_cs = [vk::MemoryBarrier::default().src_access_mask(vk::AccessFlags::ACCELERATION_STRUCTURE_WRITE_KHR).dst_access_mask(vk::AccessFlags::ACCELERATION_STRUCTURE_READ_KHR | vk::AccessFlags::SHADER_READ)];
                device.cmd_pipeline_barrier(self.cmd, vk::PipelineStageFlags::ACCELERATION_STRUCTURE_BUILD_KHR, vk::PipelineStageFlags::COMPUTE_SHADER, vk::DependencyFlags::empty(), &to_cs, &[], &[]);
            }
            device.cmd_write_timestamp(self.cmd, vk::PipelineStageFlags::COMPUTE_SHADER, self.qpool, 1);

            // Pass 1: Hardware VK_KHR_ray_query (DEVICE_LOCAL FP16 HDR!)
            device.cmd_bind_pipeline(self.cmd, vk::PipelineBindPoint::COMPUTE, self.rt_pipe);
            device.cmd_bind_descriptor_sets(self.cmd, vk::PipelineBindPoint::COMPUTE, self.rt_pl, 0, &[self.dsets[0]], &[]);
            device.cmd_dispatch(self.cmd, gx, gy, 1);
            let cs_b = [vk::MemoryBarrier::default().src_access_mask(vk::AccessFlags::SHADER_WRITE).dst_access_mask(vk::AccessFlags::SHADER_READ | vk::AccessFlags::SHADER_WRITE)];
            device.cmd_pipeline_barrier(self.cmd, vk::PipelineStageFlags::COMPUTE_SHADER, vk::PipelineStageFlags::COMPUTE_SHADER, vk::DependencyFlags::empty(), &cs_b, &[], &[]);
            device.cmd_write_timestamp(self.cmd, vk::PipelineStageFlags::COMPUTE_SHADER, self.qpool, 2);

            // Pass 2: Temporal SVGF-lite Reprojection + Edge-Aware Spatial Filter
            device.cmd_bind_pipeline(self.cmd, vk::PipelineBindPoint::COMPUTE, self.temp_pipe);
            device.cmd_bind_descriptor_sets(self.cmd, vk::PipelineBindPoint::COMPUTE, self.temp_pl, 0, &[self.dsets[1]], &[]);
            device.cmd_dispatch(self.cmd, gx, gy, 1);
            device.cmd_pipeline_barrier(self.cmd, vk::PipelineStageFlags::COMPUTE_SHADER, vk::PipelineStageFlags::COMPUTE_SHADER, vk::DependencyFlags::empty(), &cs_b, &[], &[]);
            device.cmd_write_timestamp(self.cmd, vk::PipelineStageFlags::COMPUTE_SHADER, self.qpool, 3);

            // Pass 3: Multi-Tap HDR Bloom + Complete AgX Resolve -> DEVICE_LOCAL BGRA8
            device.cmd_bind_pipeline(self.cmd, vk::PipelineBindPoint::COMPUTE, self.res_pipe);
            device.cmd_bind_descriptor_sets(self.cmd, vk::PipelineBindPoint::COMPUTE, self.res_pl, 0, &[self.dsets[2]], &[]);
            device.cmd_dispatch(self.cmd, gx, gy, 1);
            device.cmd_write_timestamp(self.cmd, vk::PipelineStageFlags::BOTTOM_OF_PIPE, self.qpool, 4);

            // Both BGRA copies are submitted later on this same graphics queue.
            let bgra_to_transfer = [vk::BufferMemoryBarrier::default()
                .src_access_mask(vk::AccessFlags::SHADER_WRITE)
                .dst_access_mask(vk::AccessFlags::TRANSFER_READ)
                .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .buffer(targets.bgra_out.buffer)
                .size(targets.bgra_out.size)];
            device.cmd_pipeline_barrier(self.cmd, vk::PipelineStageFlags::COMPUTE_SHADER, vk::PipelineStageFlags::TRANSFER, vk::DependencyFlags::empty(), &[], &bgra_to_transfer, &[]);

            device.end_command_buffer(self.cmd)?;
            device.queue_submit(graphics_queue, &[vk::SubmitInfo::default().command_buffers(&[self.cmd])], self.fence)?;
            device.wait_for_fences(&[self.fence], true, 15_000_000_000)?;
        }

        // Readback 5 exact GPU timestamps from the SAME query pool (sum(passes) == total mathematically!)
        let mut ts = [0u64; 5];
        unsafe {
            device.get_query_pool_results(self.qpool, 0, &mut ts, vk::QueryResultFlags::TYPE_64 | vk::QueryResultFlags::WAIT)?;
        }
        let to_ms = |a: u64, b: u64| b.saturating_sub(a) as f64 * (timestamp_period_ns as f64) / 1_000_000.0;
        let build_ms = to_ms(ts[0], ts[1]);
        let rt_ms = to_ms(ts[1], ts[2]);
        let temp_ms = to_ms(ts[2], ts[3]);
        let res_ms = to_ms(ts[3], ts[4]);
        let total_ms = to_ms(ts[0], ts[4]);

        let actual_rays: u64 = self.ray_counter_buf.allocation.as_ref()
            .and_then(|a| a.mapped_slice())
            .map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]) as u64)
            .unwrap_or(0);
        let actual_texture_samples: u64 = self.ray_counter_buf.allocation.as_ref()
            .and_then(|a| a.mapped_slice())
            .map(|s| u32::from_le_bytes([s[4], s[5], s[6], s[7]]) as u64)
            .unwrap_or(0);

        let rejected_alpha_candidates = self.ray_counter_buf.allocation.as_ref()
            .and_then(|a| a.mapped_slice())
            .map(|s| u32::from_le_bytes([s[8], s[9], s[10], s[11]]) as u64)
            .unwrap_or(0);

        // Optional diagnostic PNG capture (only allocates staging when explicitly requested!)
        if let Some(out_path) = save_png_path {
            let byte_len = (width as usize) * (height as usize) * 4;
            let zero = vec![0u8; byte_len];
            let staging = unsafe { mem.create_host_buffer(device, "prod_png_readback", &zero, vk::BufferUsageFlags::TRANSFER_DST)? };
            unsafe {
                device.reset_fences(&[self.fence])?;
                device.reset_command_buffer(self.cmd, vk::CommandBufferResetFlags::empty())?;
                device.begin_command_buffer(self.cmd, &vk::CommandBufferBeginInfo::default().flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT))?;
                let copy_reg = [vk::BufferCopy::default().size(byte_len as u64)];
                device.cmd_copy_buffer(self.cmd, targets.bgra_out.buffer, staging.buffer, &copy_reg);
                let staging_to_host = [vk::BufferMemoryBarrier::default()
                    .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                    .dst_access_mask(vk::AccessFlags::HOST_READ)
                    .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                    .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                    .buffer(staging.buffer)
                    .size(byte_len as u64)];
                device.cmd_pipeline_barrier(self.cmd, vk::PipelineStageFlags::TRANSFER, vk::PipelineStageFlags::HOST, vk::DependencyFlags::empty(), &[], &staging_to_host, &[]);
                device.end_command_buffer(self.cmd)?;
                device.queue_submit(graphics_queue, &[vk::SubmitInfo::default().command_buffers(&[self.cmd])], self.fence)?;
                device.wait_for_fences(&[self.fence], true, 15_000_000_000)?;
            }
            if let Some(bgra) = staging.allocation.as_ref().and_then(|a| a.mapped_slice()) {
                let mut rgba = vec![0u8; byte_len];
                for (dst, src) in rgba.chunks_exact_mut(4).zip(bgra[..byte_len].chunks_exact(4)) {
                    dst[0] = src[2];
                    dst[1] = src[1];
                    dst[2] = src[0];
                    dst[3] = 255;
                }
                if let Some(p) = out_path.parent() { let _ = std::fs::create_dir_all(p); }
                if let Some(img) = image::RgbaImage::from_raw(width, height, rgba) {
                    let _ = img.save(out_path);
                }
            }
            unsafe { mem.free_buffer_immediate(device, staging); }
        }

        let metrics = RtxProductionFrameMetrics {
            width,
            height,
            dispatch_groups: [gx, gy],
            scene_triangles: accel.tri_count,
            scene_entities: accel.ent_count,
            blas_rebuilt_this_frame: need_build,
            tlas_updated_this_frame: did_tlas_update,
            gpu_blas_tlas_ms: build_ms,
            gpu_rayquery_ms: rt_ms,
            gpu_temporal_denoise_ms: temp_ms,
            gpu_hdr_resolve_ms: res_ms,
            gpu_total_ms: total_ms,
            gpu_actual_rays_traced: actual_rays,
            gpu_texture_samples: actual_texture_samples,
            gpu_rejected_alpha_candidates: rejected_alpha_candidates,
            gpu_texture_vram_bytes: self.texture_images.values().map(|texture| texture.size_bytes).sum(),
            actual_rays_per_pixel: actual_rays as f64 / ((width as f64) * (height as f64)).max(1.0),
            device_local_vram_bytes: targets.vram_bytes + accel.vram_bytes + self.texture_images.values().map(|texture| texture.size_bytes).sum::<u64>(),
            blas_tlas_vram_bytes: accel.blas_buf.size + accel.tlas_buf.size,
            frame_index: self.frame_index,
            hdr_format: "FP16_PACKED_DEMOD_DEVICE_LOCAL (8 B/px)".to_string(),
            scene_parity: accel.parity.clone(),
        };
        self.prev_view_proj = curr_vp;
        self.prev_cam_pos = camera.position;
        self.frame_index = self.frame_index.wrapping_add(1);
        self.last_metrics = metrics.clone();
        Ok(metrics)
    }

    /// Mandato 22.01 Final §6: Diagnostic pre-tonemap linear HDR readback from DEVICE_LOCAL FP16 buffers
    /// (`hdr_fp16` demodulated irradiance * `albedo_fp16`), returning `(mean_linear_rgb, mean_luminance, nan_inf_count)`.
    pub(crate) fn readback_hdr_patch_linear(
        &self,
        device: &ash::Device,
        graphics_queue: vk::Queue,
        mem: &mut VulkanMemoryManager,
        cx_frac: f32,
        cy_frac: f32,
        half_radius_px: i32,
    ) -> Result<([f32; 3], f32, usize)> {
        fn f16_to_f32(h: u16) -> f32 {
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

        let targets = self.targets.as_ref().context("RTX targets not initialized")?;
        let (width, height) = (targets.width, targets.height);
        let byte_len = (width as usize) * (height as usize) * 8;
        let zero = vec![0u8; byte_len];
        let st_hdr = unsafe { mem.create_host_buffer(device, "hdr_linear_readback", &zero, vk::BufferUsageFlags::TRANSFER_DST)? };
        let st_alb = unsafe { mem.create_host_buffer(device, "alb_linear_readback", &zero, vk::BufferUsageFlags::TRANSFER_DST)? };
        unsafe {
            device.reset_fences(&[self.fence])?;
            device.reset_command_buffer(self.cmd, vk::CommandBufferResetFlags::empty())?;
            device.begin_command_buffer(self.cmd, &vk::CommandBufferBeginInfo::default().flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT))?;
            let copy_reg = [vk::BufferCopy::default().size(byte_len as u64)];
            device.cmd_copy_buffer(self.cmd, targets.hdr_fp16.buffer, st_hdr.buffer, &copy_reg);
            device.cmd_copy_buffer(self.cmd, targets.albedo_fp16.buffer, st_alb.buffer, &copy_reg);
            device.end_command_buffer(self.cmd)?;
            device.queue_submit(graphics_queue, &[vk::SubmitInfo::default().command_buffers(&[self.cmd])], self.fence)?;
            device.wait_for_fences(&[self.fence], true, 15_000_000_000)?;
        }

        let cx = ((width as f32) * cx_frac) as i32;
        let cy = ((height as f32) * cy_frac) as i32;
        let mut sum = [0.0f64; 3];
        let mut count = 0u64;
        let mut nan_inf = 0usize;

        if let (Some(hb), Some(ab)) = (
            st_hdr.allocation.as_ref().and_then(|a| a.mapped_slice()),
            st_alb.allocation.as_ref().and_then(|a| a.mapped_slice()),
        ) {
            for dy in -half_radius_px..=half_radius_px {
                for dx in -half_radius_px..=half_radius_px {
                    let x = (cx + dx).clamp(0, width as i32 - 1) as usize;
                    let y = (cy + dy).clamp(0, height as i32 - 1) as usize;
                    let off = (y * (width as usize) + x) * 8;
                    let hr = f16_to_f32(u16::from_le_bytes([hb[off], hb[off + 1]]));
                    let hg = f16_to_f32(u16::from_le_bytes([hb[off + 2], hb[off + 3]]));
                    let hbl = f16_to_f32(u16::from_le_bytes([hb[off + 4], hb[off + 5]]));
                    let ar = f16_to_f32(u16::from_le_bytes([ab[off], ab[off + 1]]));
                    let ag = f16_to_f32(u16::from_le_bytes([ab[off + 2], ab[off + 3]]));
                    let abl = f16_to_f32(u16::from_le_bytes([ab[off + 4], ab[off + 5]]));
                    let r = hr * ar.max(0.0);
                    let g = hg * ag.max(0.0);
                    let b = hbl * abl.max(0.0);
                    if !r.is_finite() || !g.is_finite() || !b.is_finite() {
                        nan_inf += 1;
                    } else {
                        sum[0] += r as f64;
                        sum[1] += g as f64;
                        sum[2] += b as f64;
                        count += 1;
                    }
                }
            }
        }
        unsafe {
            mem.free_buffer_immediate(device, st_hdr);
            mem.free_buffer_immediate(device, st_alb);
        }
        let n = count.max(1) as f64;
        let rgb = [(sum[0] / n) as f32, (sum[1] / n) as f32, (sum[2] / n) as f32];
        let lum = crate::physical_lighting::linear_luminance(rgb);
        Ok((rgb, lum, nan_inf))
    }

    pub(crate) fn bgra_output_buffer(&self) -> Option<(vk::Buffer, u32, u32)> {
        self.targets.as_ref().map(|t| (t.bgra_out.buffer, t.width, t.height))
    }

    /// Mandato 31 WS18 / WS20 / WS27: Executes 1 steady-state TSR-Reconstructed Production RTX frame!
    /// Traces & temporally denoises at `(int_w, int_h)` (`output * internal_scale`) in `DEVICE_LOCAL` VRAM,
    /// then reconstructs to exact `(output_width, output_height)` (e.g. 3840x2160 4K >= 60 FPS!) via
    /// `cs_prod_tsr_reconstruct`, measuring both stages via GPU hardware timestamps.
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

        // Apply sub-pixel Halton(2,3) camera target jitter for temporal super-resolution coverage
        let tsr_cfg = crate::graphics_profiles::TemporalSuperResolutionConfig {
            internal_scale: scale,
            adaptive_sharpening: sharpening,
            ..Default::default()
        };
        let jitter = tsr_cfg.halton_jitter_px(self.frame_index);
        let mut jittered_cam = camera.clone();
        let dist = (camera.target - camera.position).length().max(0.5);
        let fov_scale = (camera.fov_degrees.to_radians() * 0.5).tan() * 2.0 * dist;
        let fwd = (camera.target - camera.position).normalize_or_zero();
        let right = fwd.cross(Vec3::Y).normalize_or_zero();
        let up = right.cross(fwd).normalize_or_zero();
        jittered_cam.target += right * (jitter[0] / int_w as f32 * fov_scale * (int_w as f32 / int_h as f32))
            + up * (jitter[1] / int_h as f32 * fov_scale);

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
        )?;

        let out_bytes = (output_width as u64) * (output_height as u64) * 4;
        let recreate_out = self
            .tsr_out_target
            .as_ref()
            .map(|(w, h, _)| *w != output_width || *h != output_height)
            .unwrap_or(true);
        if recreate_out {
            if let Some((_, _, old)) = self.tsr_out_target.take() {
                unsafe { mem.free_buffer_immediate(device, old); }
            }
            if let Some((_, _, old_h)) = self.tsr_history_target.take() {
                unsafe { mem.free_buffer_immediate(device, old_h); }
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

        let out_aspect = (output_width as f32 / output_height.max(1) as f32).max(0.1);
        let curr_unjittered_vp = camera.projection_matrix_vulkan(out_aspect) * camera.view_matrix();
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

        let bi_cfg = [vk::DescriptorBufferInfo::default().buffer(self.tsr_params_buf.buffer).range(vk::WHOLE_SIZE)];
        let bi_low = [vk::DescriptorBufferInfo::default().buffer(low_buf).range(vk::WHOLE_SIZE)];
        let bi_high = [vk::DescriptorBufferInfo::default().buffer(high_buf).range(vk::WHOLE_SIZE)];
        let bi_hist = [vk::DescriptorBufferInfo::default().buffer(hist_buf).range(vk::WHOLE_SIZE)];
        let bi_hit = [vk::DescriptorBufferInfo::default().buffer(low_hit_buf).range(vk::WHOLE_SIZE)];
        let writes = [
            vk::WriteDescriptorSet::default().dst_set(self.dsets[3]).dst_binding(0).descriptor_type(vk::DescriptorType::STORAGE_BUFFER).buffer_info(&bi_cfg),
            vk::WriteDescriptorSet::default().dst_set(self.dsets[3]).dst_binding(1).descriptor_type(vk::DescriptorType::STORAGE_BUFFER).buffer_info(&bi_low),
            vk::WriteDescriptorSet::default().dst_set(self.dsets[3]).dst_binding(2).descriptor_type(vk::DescriptorType::STORAGE_BUFFER).buffer_info(&bi_high),
            vk::WriteDescriptorSet::default().dst_set(self.dsets[3]).dst_binding(3).descriptor_type(vk::DescriptorType::STORAGE_BUFFER).buffer_info(&bi_hist),
            vk::WriteDescriptorSet::default().dst_set(self.dsets[3]).dst_binding(4).descriptor_type(vk::DescriptorType::STORAGE_BUFFER).buffer_info(&bi_hit),
        ];
        unsafe { device.update_descriptor_sets(&writes, &[]) };

        let gx = output_width.div_ceil(8);
        let gy = output_height.div_ceil(8);
        unsafe {
            device.reset_fences(&[self.fence])?;
            device.reset_command_buffer(self.cmd, vk::CommandBufferResetFlags::empty())?;
            device.begin_command_buffer(self.cmd, &vk::CommandBufferBeginInfo::default().flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT))?;
            device.cmd_reset_query_pool(self.cmd, self.qpool, 0, 2);
            device.cmd_write_timestamp(self.cmd, vk::PipelineStageFlags::TOP_OF_PIPE, self.qpool, 0);
            device.cmd_bind_pipeline(self.cmd, vk::PipelineBindPoint::COMPUTE, self.tsr_pipe);
            device.cmd_bind_descriptor_sets(self.cmd, vk::PipelineBindPoint::COMPUTE, self.tsr_pl, 0, &[self.dsets[3]], &[]);
            device.cmd_dispatch(self.cmd, gx, gy, 1);
            let to_transfer = [vk::BufferMemoryBarrier::default()
                .src_access_mask(vk::AccessFlags::SHADER_WRITE)
                .dst_access_mask(vk::AccessFlags::TRANSFER_READ)
                .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .buffer(high_buf)
                .size(high_size)];
            device.cmd_pipeline_barrier(self.cmd, vk::PipelineStageFlags::COMPUTE_SHADER, vk::PipelineStageFlags::TRANSFER, vk::DependencyFlags::empty(), &[], &to_transfer, &[]);
            // Persist reconstructed high-res frame into `tsr_history_target` for next frame's temporal reprojection (`WS13`)
            let hist_copy = [vk::BufferCopy::default().size(out_bytes)];
            device.cmd_copy_buffer(self.cmd, high_buf, hist_buf, &hist_copy);
            device.cmd_write_timestamp(self.cmd, vk::PipelineStageFlags::BOTTOM_OF_PIPE, self.qpool, 1);
            device.end_command_buffer(self.cmd)?;
            device.queue_submit(graphics_queue, &[vk::SubmitInfo::default().command_buffers(&[self.cmd])], self.fence)?;
            device.wait_for_fences(&[self.fence], true, 15_000_000_000)?;
        }
        self.tsr_prev_vp = curr_unjittered_vp;
        self.tsr_history_valid = true;

        let mut ts = [0u64; 2];
        unsafe {
            device.get_query_pool_results(self.qpool, 0, &mut ts, vk::QueryResultFlags::TYPE_64 | vk::QueryResultFlags::WAIT)?;
        }
        let tsr_ms = ts[1].saturating_sub(ts[0]) as f64 * (timestamp_period_ns as f64) / 1_000_000.0;

        if let Some(out_path) = save_png_path {
            let byte_len = out_bytes as usize;
            let zero = vec![0u8; byte_len];
            let staging = unsafe { mem.create_host_buffer(device, "prod_tsr_png_readback", &zero, vk::BufferUsageFlags::TRANSFER_DST)? };
            unsafe {
                device.reset_fences(&[self.fence])?;
                device.reset_command_buffer(self.cmd, vk::CommandBufferResetFlags::empty())?;
                device.begin_command_buffer(self.cmd, &vk::CommandBufferBeginInfo::default().flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT))?;
                let copy_reg = [vk::BufferCopy::default().size(out_bytes)];
                device.cmd_copy_buffer(self.cmd, high_buf, staging.buffer, &copy_reg);
                device.end_command_buffer(self.cmd)?;
                device.queue_submit(graphics_queue, &[vk::SubmitInfo::default().command_buffers(&[self.cmd])], self.fence)?;
                device.wait_for_fences(&[self.fence], true, 15_000_000_000)?;
            }
            if let Some(bgra) = staging.allocation.as_ref().and_then(|a| a.mapped_slice()) {
                let mut rgba = vec![0u8; byte_len];
                for (dst, src) in rgba.chunks_exact_mut(4).zip(bgra[..byte_len].chunks_exact(4)) {
                    dst[0] = src[2];
                    dst[1] = src[1];
                    dst[2] = src[0];
                    dst[3] = 255;
                }
                if let Some(p) = out_path.parent() { let _ = std::fs::create_dir_all(p); }
                if let Some(img) = image::RgbaImage::from_raw(output_width, output_height, rgba) {
                    let _ = img.save(out_path);
                }
            }
            unsafe { mem.free_buffer_immediate(device, staging); }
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
        if let Some(old) = self.accel.take() {
            as_loader.destroy_acceleration_structure(old.tlas, None);
            as_loader.destroy_acceleration_structure(old.blas, None);
            for b in [old.tlas_scratch, old.blas_scratch, old.tris_buf, old.inst_buf, old.vbuf, old.tlas_buf, old.blas_buf] {
                mem.free_buffer_immediate(device, b);
            }
        }
        if let Some(old) = self.targets.take() {
            for b in [old.hdr_fp16, old.albedo_fp16, old.history_a, old.history_b, old.gbuf_a, old.gbuf_b, old.hit_positions, old.denoised_fp16, old.bgra_out] {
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
        mem.free_buffer_immediate(device, self.tsr_params_buf);
        mem.free_buffer_immediate(device, self.ray_counter_buf);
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
    fn scene_signature_distinguishes_texture_slots_and_presence() {
        use engine_core::material::{Material, PhysicalSurfaceType};
        use engine_core::world::Entity;

        let ctx = EngineContext::new();
        let material_id = "rtx_signature_test";
        ctx.materials
            .write()
            .insert(Material::preset(material_id, PhysicalSurfaceType::Metal));
        ctx.world
            .write()
            .spawn(Entity::new("textured cube").with_mesh("cube", material_id));

        let signature = |albedo: Option<&str>, normal: Option<&str>| {
            {
                let mut materials = ctx.materials.write();
                let material = materials.get_mut(material_id).unwrap();
                material.albedo_texture = albedo.map(str::to_owned);
                material.normal_texture = normal.map(str::to_owned);
            }
            PersistentRtxEngine::compute_scene_signature(&ctx)
        };

        assert_ne!(
            signature(Some("texture.png"), None),
            signature(None, Some("texture.png")),
            "moving the same path to a different slot must invalidate the signature"
        );
        assert_ne!(
            signature(None, None),
            signature(Some(""), None),
            "an absent slot must differ from a present, empty path"
        );
        assert_ne!(
            signature(Some("a"), Some("bc")),
            signature(Some("ab"), Some("c")),
            "path boundaries must affect the signature"
        );
    }

    #[test]
    fn masked_blas_geometry_has_local_primitive_indices() {
        let (geometry, ranges) = triangle_geometries(4096, 3, 5);
        assert_eq!(ranges.iter().map(|r| r.primitive_count).collect::<Vec<_>>(), [3, 2]);
        assert!(geometry[0].flags.contains(vk::GeometryFlagsKHR::OPAQUE));
        assert!(!geometry[1].flags.contains(vk::GeometryFlagsKHR::OPAQUE));
        let masked = unsafe { geometry[1].geometry.triangles };
        assert_eq!(unsafe { masked.vertex_data.device_address }, 4096 + 3 * 3 * 12);
        assert_eq!(masked.max_vertex, 5);

        let (geometry, ranges) = triangle_geometries(4096, 0, 2);
        assert_eq!(ranges.len(), 1);
        assert!(!geometry[0].flags.contains(vk::GeometryFlagsKHR::OPAQUE));
        let masked = unsafe { geometry[0].geometry.triangles };
        assert_eq!(unsafe { masked.vertex_data.device_address }, 4096);
    }

    #[test]
    fn test_production_rtx_device_local_shaders_compile_spirv() {
        let rt = compile_wgsl_to_spirv_rtx(PROD_RT_WGSL, "cs_prod_rt", naga::ShaderStage::Compute)
            .expect("PROD_RT_WGSL must compile to SPIR-V 1.4");
        let temp = compile_wgsl_to_spirv(PROD_TEMPORAL_SVGF_WGSL, "cs_temporal_svgf", naga::ShaderStage::Compute)
            .expect("PROD_TEMPORAL_SVGF_WGSL must compile to SPIR-V");
        let res = compile_wgsl_to_spirv(PROD_HDR_RESOLVE_WGSL, "cs_prod_resolve", naga::ShaderStage::Compute)
            .expect("PROD_HDR_RESOLVE_WGSL must compile to SPIR-V");
        let tsr = compile_wgsl_to_spirv(PROD_TSR_RECONSTRUCT_WGSL, "cs_prod_tsr_reconstruct", naga::ShaderStage::Compute)
            .expect("PROD_TSR_RECONSTRUCT_WGSL must compile to SPIR-V");
        assert!(rt.len() > 200 && temp.len() > 80 && res.len() > 80 && tsr.len() > 60);
    }

    #[test]
    #[ignore = "requires a Vulkan 1.1+ compute device"]
    fn svgf_reprojection_motion_on_vulkan() -> anyhow::Result<()> {
        let source = concat!(include_str!("svgf_reprojection.wgsl"), r#"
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
"#);
        // In a 2x8 image, pixel (0, 2) has center NDC (-0.5, 0.375).
        let cases = [
            ("static center", [-0.5, 0.375], 0.0, 0.0),
            ("half pixel", [0.0, 0.375], 0.5, 0.0),
            ("half pixel on both axes", [0.0, 0.25], std::f32::consts::FRAC_1_SQRT_2, 1.0),
            ("one pixel right", [0.5, 0.375], 1.0, 1.0),
            ("one pixel up", [-0.5, 0.625], 1.0, 1.0),
            ("one pixel down", [-0.5, 0.125], 1.0, 1.0),
            ("below cutoff", [0.14, 0.375], 0.64, 0.0),
            ("at cutoff", [0.15, 0.375], 0.65, 0.0),
            ("above cutoff", [0.16, 0.375], 0.66, 1.0),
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
        let source = concat!(include_str!("svgf_reprojection.wgsl"), r#"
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
"#);
        let prev_eye = Vec3::ZERO;
        let curr_eye = Vec3::new(3.0, 0.0, 0.0);
        let hit = Vec3::new(3.0, 0.0, -4.0);
        let unrelated_hit = prev_eye.lerp(hit, 0.8);
        let curr_range = curr_eye.distance(hit);
        let prev_range = prev_eye.distance(hit);
        let unrelated_range = prev_eye.distance(unrelated_hit);
        // The unrelated hit projects to the same previous pixel and matches the old range test.
        let old_tolerance = (curr_range * 0.08).max(0.07);
        assert!((curr_range - unrelated_range).abs() < old_tolerance);
        assert!((curr_range - prev_range).abs() > old_tolerance);

        let cases = [
            ("translated eye, same hit", hit, prev_eye, prev_range, 1.0),
            ("translated eye, unrelated hit", hit, prev_eye, unrelated_range, 0.0),
            ("static eye, same hit", hit, curr_eye, curr_range, 1.0),
            ("history miss", hit, prev_eye, -1.0, 0.0),
            ("zero history range", hit, prev_eye, 0.0, 0.0),
            ("NaN history range", hit, prev_eye, f32::NAN, 0.0),
            ("infinite history range", hit, prev_eye, f32::INFINITY, 0.0),
            ("non-finite previous eye", hit, Vec3::splat(f32::INFINITY), prev_range, 0.0),
            ("hit at previous eye", prev_eye, prev_eye, 0.01, 0.0),
        ];
        let mut samples = cases.map(|(_, hit, eye, range, _)| {
            [hit.extend(range).to_array(), eye.extend(-1.0).to_array()]
        });
        crate::shader_vulkan_tests::run_storage_compute(source, &mut samples)?;
        for ((name, _, _, _, expected), [_, [_, _, _, accepted]]) in cases.into_iter().zip(samples) {
            assert_eq!(accepted, expected, "{name}");
        }
        Ok(())
    }

    #[test]
    #[ignore = "requires a Vulkan 1.1+ compute device"]
    fn svgf_reprojection_surface_on_vulkan() -> anyhow::Result<()> {
        let source = concat!(include_str!("svgf_reprojection.wgsl"), r#"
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
"#);
        let range = 5.123456f32;
        let cases = [
            ("same entity", 65_537, 65_537, range, 0, [1, 1]),
            ("distinct entities with matching low bits", 65_537, 1, range, 0, [0, 0]),
            ("full width of entity index", u32::MAX, u32::MAX, range, 0, [1, 1]),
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
        for ((name, _, _, _, _, [same_entity, accepts_history]), [_, _, result]) in cases.into_iter().zip(samples) {
            assert_eq!(result, [same_entity, accepts_history, 1, range.to_bits()], "{name}");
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
}
