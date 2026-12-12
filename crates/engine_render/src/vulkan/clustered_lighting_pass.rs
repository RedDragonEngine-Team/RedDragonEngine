//! Mandato 45 WS02 + WS03 + WS04 — Real GPU Compute Tiled/Clustered Lighting (up to 1,024 Lights)
//! & Scalable World-Space GI (up to 256 Probes / 64 Occluders) reading the live M42/M45 GBuffer.
//!
//! Dispatched directly in the live Vulkan frame graph (`render_frame.rs`) whenever a scene has
//! overflow lights beyond the 32-slot shadowed UBO (`32..8192`) or overflow GI probes (`32..256`),
//! compositing scene-linear HDR radiance before DragonTemporal / Intel XeSS-SR and AgX tone mapping.

use super::live_passes::create_compute_pipeline;
use crate::vulkan_helpers::{create_buffer_with_memory, find_memory_type};
use anyhow::Result;
use ash::vk;
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};

pub const MAX_CLUSTERED_LIGHTS: usize = 8192;
pub const MAX_SCALABLE_GI_PROBES: usize = 256;
pub const MAX_SCALABLE_GI_OCCLUDERS: usize = 64;

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct ClusteredLightPod {
    pub pos_radius: [f32; 4],
    pub color_intensity: [f32; 4],
    pub dir_type: [f32; 4],
    pub shape_params: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct ScalableGiProbePod {
    pub pos_radius: [f32; 4],
    pub color_axis: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct ScalableGiOccluderPod {
    pub bmin: [f32; 4],
    pub bmax: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct ClusteredUniformsPod {
    inv_view_proj: [[f32; 4]; 4],
    view: [[f32; 4]; 4],
    inv_proj: [[f32; 4]; 4],
    cam_pos_and_pad: [f32; 4],
    viewport: [f32; 4],
    counts: [u32; 4], // x=light_count, y=probe_count, z=occ_count, w=flags
}

pub const TILED_CLUSTERED_LIGHTING_WGSL: &str = r#"
struct ClusteredUniforms {
    inv_view_proj: mat4x4<f32>,
    view: mat4x4<f32>,
    inv_proj: mat4x4<f32>,
    cam_pos_and_pad: vec4<f32>,
    viewport: vec4<f32>,
    counts: vec4<u32>,
};

struct ClusteredLight {
    pos_radius: vec4<f32>,
    color_intensity: vec4<f32>,
    dir_type: vec4<f32>,
    shape_params: vec4<f32>,
};

struct GiProbe {
    pos_radius: vec4<f32>,
    color_axis: vec4<f32>,
};

struct GiOccluder {
    bmin: vec4<f32>,
    bmax: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u: ClusteredUniforms;
@group(0) @binding(1) var depth_tex: texture_depth_2d;
@group(0) @binding(2) var surface_tex: texture_2d<f32>;
@group(0) @binding(3) var diffuse_tex: texture_2d<f32>;
@group(0) @binding(4) var specular_tex: texture_2d<f32>;
@group(0) @binding(5) var<storage, read> lights: array<ClusteredLight>;
@group(0) @binding(6) var<storage, read> probes: array<GiProbe>;
@group(0) @binding(7) var<storage, read> occluders: array<GiOccluder>;
@group(0) @binding(8) var out_hdr: texture_storage_2d<rgba16float, write>;
@group(0) @binding(9) var<storage, read_write> tile_counts: array<u32>;

var<workgroup> wg_min_z: atomic<u32>;
var<workgroup> wg_max_z: atomic<u32>;
// One bit per uploaded light. Compaction preserves CPU importance order
// even when more than 128 influence volumes intersect a tile.
var<workgroup> light_mask: array<atomic<u32>, 256>;
var<workgroup> group_counts: array<u32, 32>;
var<workgroup> selected: array<u32, 512>;
var<workgroup> wg_light_count: atomic<u32>;

fn decode_oct(e: vec2<f32>) -> vec3<f32> {
    let f = e * 2.0 - 1.0;
    var n = vec3<f32>(f.x, f.y, 1.0 - abs(f.x) - abs(f.y));
    let t = max(-n.z, 0.0);
    n.x += select(t, -t, n.x >= 0.0);
    n.y += select(t, -t, n.y >= 0.0);
    return normalize(n);
}

fn world_pos_from_depth(pixel: vec2<i32>, z: f32) -> vec3<f32> {
    let uv = (vec2<f32>(pixel) + vec2<f32>(0.5) - u.viewport.xy) / max(u.viewport.zw, vec2<f32>(1.0));
    let ndc = vec2<f32>(uv.x * 2.0 - 1.0, uv.y * 2.0 - 1.0);
    let w = u.inv_view_proj * vec4<f32>(ndc, z, 1.0);
    return w.xyz / max(w.w, 1e-5);
}

fn view_pos_from_ndc(ndc_xy: vec2<f32>, z: f32) -> vec3<f32> {
    let vp = u.inv_proj * vec4<f32>(ndc_xy, z, 1.0);
    return vp.xyz / max(vp.w, 1e-5);
}

fn d_ggx(ndh: f32, r: f32) -> f32 {
    let a = max(r * r, 0.002);
    let a2 = a * a;
    let d = ndh * ndh * (a2 - 1.0) + 1.0;
    return a2 / max(3.14159265 * d * d, 1e-5);
}

fn g_schlick_ggx(ndv: f32, ndl: f32, r: f32) -> f32 {
    let k = (r + 1.0) * (r + 1.0) * 0.125;
    let gv = ndv / max(ndv * (1.0 - k) + k, 1e-4);
    let gl = ndl / max(ndl * (1.0 - k) + k, 1e-4);
    return gv * gl;
}

// Mandato 46 WS00/WS01: Burley Diffuse + Turquin GGX Multi-Scattering parity with fragment PBR!
fn burley_diffuse(ndv: f32, ndl: f32, hdv: f32, r: f32) -> f32 {
    let fd90 = 0.5 + 2.0 * hdv * hdv * r;
    let fl = 1.0 + (fd90 - 1.0) * pow(clamp(1.0 - ndl, 0.0, 1.0), 5.0);
    let fv = 1.0 + (fd90 - 1.0) * pow(clamp(1.0 - ndv, 0.0, 1.0), 5.0);
    return fl * fv;
}

fn multiscatter_comp(ndv: f32, r: f32, f0: vec3<f32>) -> vec3<f32> {
    let ess = 1.0 - r * (0.28 + 0.18 * (1.0 - ndv));
    let f_avg = f0 + (vec3<f32>(1.0) - f0) * 0.047619;
    return vec3<f32>(1.0) + f_avg * max((1.0 - ess) / max(ess, 0.2), 0.0);
}

fn decode_probe_axis(code: f32) -> vec3<f32> {
    let c = i32(round(code));
    if (c == 1) { return vec3<f32>(1.0, 0.0, 0.0); }
    if (c == 2) { return vec3<f32>(-1.0, 0.0, 0.0); }
    if (c == 3) { return vec3<f32>(0.0, 1.0, 0.0); }
    if (c == 4) { return vec3<f32>(0.0, -1.0, 0.0); }
    if (c == 5) { return vec3<f32>(0.0, 0.0, 1.0); }
    if (c == 6) { return vec3<f32>(0.0, 0.0, -1.0); }
    return vec3<f32>(0.0);
}

fn gi_occluded(p0: vec3<f32>, p1: vec3<f32>, occ_count: u32) -> bool {
    let dir = p1 - p0;
    if (dot(dir, dir) < 0.0064) { return false; }
    let inv_d = vec3<f32>(1.0) / select(dir, vec3<f32>(1e-6), abs(dir) < vec3<f32>(1e-6));
    for (var o = 0u; o < occ_count; o = o + 1u) {
        let bmin = occluders[o].bmin.xyz;
        let bmax = occluders[o].bmax.xyz;
        let t1 = (bmin - p0) * inv_d;
        let t2 = (bmax - p0) * inv_d;
        let tmin_v = min(t1, t2);
        let tmax_v = max(t1, t2);
        let t_enter = max(max(tmin_v.x, tmin_v.y), max(tmin_v.z, 0.03));
        let t_exit = min(min(tmax_v.x, tmax_v.y), min(tmax_v.z, 0.97));
        if (t_enter < t_exit) {
            return true;
        }
    }
    return false;
}

@compute @workgroup_size(16, 16, 1)
fn cs_tiled_clustered_lighting(
    @builtin(global_invocation_id) gid: vec3<u32>,
    @builtin(workgroup_id) wid: vec3<u32>,
    @builtin(local_invocation_index) lid: u32,
) {
    if (lid == 0u) {
        atomicStore(&wg_min_z, 0x7F7FFFFFu);
        atomicStore(&wg_max_z, 0u);
        atomicStore(&wg_light_count, 0u);
    }
    atomicStore(&light_mask[lid], 0u);
    workgroupBarrier();

    let dims = textureDimensions(out_hdr);
    let tiles_x = (dims.x + 15u) / 16u;
    let tile_id = wid.y * tiles_x + wid.x;
    let in_bounds = gid.x < dims.x && gid.y < dims.y;
    let pix = vec2<i32>(i32(min(gid.x, dims.x - 1u)), i32(min(gid.y, dims.y - 1u)));
    var z = 1.0;
    var wpos = vec3<f32>(0.0);
    if (in_bounds) {
        z = textureLoad(depth_tex, pix, 0);
        if (z < 0.9999 && z > 0.0) {
            wpos = world_pos_from_depth(pix, z);
            let vpos = (u.view * vec4<f32>(wpos, 1.0)).xyz;
            let lin_z = max(-vpos.z, 0.01);
            let z_bits = bitcast<u32>(lin_z);
            atomicMin(&wg_min_z, z_bits);
            atomicMax(&wg_max_z, z_bits);
        }
    }
    workgroupBarrier();

    let min_z_bits = atomicLoad(&wg_min_z);
    let max_z_bits = atomicLoad(&wg_max_z);
    let has_geometry = min_z_bits <= max_z_bits && max_z_bits > 0u;
    let light_count = u.counts.x;
    // M48 WS22: tile light budget (counts.w): 0 = default 128, 16..512 = explicit, 0xFFFF = zero-drop REFERENCE
    // (every uploaded light is evaluated per pixel; used only to measure the contribution lost by the budget).
    let reference_all = u.counts.w == 0xFFFFu;
    let tile_cap = select(clamp(u.counts.w, 16u, 512u), 128u, u.counts.w == 0u || reference_all);

    // Step 2: Build 3D view-space cluster AABB for this 16x16 screen tile and cull all lights in parallel!
    if (has_geometry && light_count > 0u) {
        let z_near = bitcast<f32>(min_z_bits);
        let z_far = bitcast<f32>(max_z_bits);
        let tile_px_min = vec2<f32>(f32(wid.x * 16u), f32(wid.y * 16u));
        let tile_px_max = min(tile_px_min + vec2<f32>(16.0), vec2<f32>(dims));
        let uv0 = (tile_px_min - u.viewport.xy) / max(u.viewport.zw, vec2<f32>(1.0));
        let uv1 = (tile_px_max - u.viewport.xy) / max(u.viewport.zw, vec2<f32>(1.0));
        let ndc0 = uv0 * 2.0 - vec2<f32>(1.0);
        let ndc1 = uv1 * 2.0 - vec2<f32>(1.0);

        let ray00 = view_pos_from_ndc(vec2<f32>(ndc0.x, ndc0.y), 0.5);
        let ray10 = view_pos_from_ndc(vec2<f32>(ndc1.x, ndc0.y), 0.5);
        let ray01 = view_pos_from_ndc(vec2<f32>(ndc0.x, ndc1.y), 0.5);
        let ray11 = view_pos_from_ndc(vec2<f32>(ndc1.x, ndc1.y), 0.5);
        let s00 = ray00.xy / max(-ray00.z, 1e-4);
        let s10 = ray10.xy / max(-ray10.z, 1e-4);
        let s01 = ray01.xy / max(-ray01.z, 1e-4);
        let s11 = ray11.xy / max(-ray11.z, 1e-4);
        let xy_min_s = min(min(s00, s10), min(s01, s11));
        let xy_max_s = max(max(s00, s10), max(s01, s11));
        let c_min = vec3<f32>(min(xy_min_s * z_near, xy_min_s * z_far), -z_far);
        let c_max = vec3<f32>(max(xy_max_s * z_near, xy_max_s * z_far), -z_near);

        for (var li = lid; li < light_count; li = li + 256u) {
            let lpr = lights[li].pos_radius;
            let rad = lpr.w;
            if (rad <= 0.01) { continue; }
            let lv = (u.view * vec4<f32>(lpr.xyz, 1.0)).xyz;
            let clamped = clamp(lv, c_min, c_max);
            let d = lv - clamped;
            if (dot(d, d) <= rad * rad) {
                atomicOr(&light_mask[li >> 5u], 1u << (li & 31u));
            }
        }
    }
    workgroupBarrier();

    if (lid < 32u) {
        var count = 0u;
        for (var k = lid * 8u; k < min(lid * 8u + 8u, (light_count + 31u) / 32u); k++) {
            count += countOneBits(atomicLoad(&light_mask[k]));
        }
        group_counts[lid] = count;
        atomicAdd(&wg_light_count, count);
    }
    workgroupBarrier();
    var bits = atomicLoad(&light_mask[lid]);
    if (bits != 0u) {
        var rank = 0u;
        for (var j = 0u; j < lid / 8u; j++) { rank += group_counts[j]; }
        for (var j = (lid / 8u) * 8u; j < lid; j++) {
            rank += countOneBits(atomicLoad(&light_mask[j]));
        }
        while (bits != 0u && rank < tile_cap) {
            selected[rank] = lid * 32u + firstTrailingBit(bits);
            bits &= bits - 1u;
            rank++;
        }
    }
    if (lid == 0u) { tile_counts[tile_id] = atomicLoad(&wg_light_count); }
    workgroupBarrier();
    if (!in_bounds) { return; }
    if (z >= 0.9999 || z <= 0.0) {
        textureStore(out_hdr, pix, vec4<f32>(0.0));
        return;
    }

    let surf = textureLoad(surface_tex, pix, 0);
    let n = decode_oct(surf.rg);
    let roughness = clamp(surf.b, 0.04, 1.0);
    let albedo = textureLoad(diffuse_tex, pix, 0).rgb;
    let f0 = textureLoad(specular_tex, pix, 0).rgb;
    let v = normalize(u.cam_pos_and_pad.xyz - wpos);
    let ndv = max(dot(n, v), 0.001);

    var total_hdr = vec3<f32>(0.0);

    // Step 3: Evaluate ONLY this tile's culled lights (scales to 1,024+ scene lights!)
    let tile_lights = select(min(atomicLoad(&wg_light_count), tile_cap), light_count, reference_all);
    for (var ti = 0u; ti < tile_lights; ti = ti + 1u) {
        let lg = lights[select(selected[ti], ti, reference_all)];
        let to_l = lg.pos_radius.xyz - wpos;
        let rad = max(lg.pos_radius.w, 0.1);
        let d2 = dot(to_l, to_l);
        if (d2 >= rad * rad || d2 < 1e-4) { continue; }
        let dist = sqrt(d2);
        let ldir = to_l / dist;
        let ndl = max(dot(n, ldir), 0.0);
        if (ndl <= 0.001) { continue; }

        let ltype = lg.dir_type.w;
        let is_physical = ltype >= 10.0;
        let base_type = select(ltype, ltype - 10.0, is_physical);
        var shape_att = 1.0;
        if (abs(base_type - 1.0) < 0.25) {
            // Spot cone falloff
            let cos_a = dot(-ldir, normalize(lg.dir_type.xyz));
            shape_att = smoothstep(lg.shape_params.y, max(lg.shape_params.x, lg.shape_params.y + 0.01), cos_a);
        } else if (base_type >= 1.75 && base_type <= 3.25) {
            // Rect / Disk emitter facing (match `shaders.rs` smoothstep(0.0, 0.25, front))
            let facing = dot(-ldir, normalize(lg.dir_type.xyz));
            let front = select(max(facing, 0.0), abs(facing), lg.shape_params.y > 0.5);
            let area_boost = select(1.0, 1.25, !is_physical && abs(base_type - 2.0) < 0.25);
            shape_att = smoothstep(0.0, 0.25, front) * area_boost;
        }
        if (shape_att <= 0.001) { continue; }

        var base_att: f32;
        if (is_physical) {
            let sr = max(select(lg.shape_params.x, lg.shape_params.w, abs(base_type - 1.0) < 0.25), 0.05);
            let q2 = (dist / rad) * (dist / rad);
            let win = clamp(1.0 - q2 * q2, 0.0, 1.0);
            base_att = (win * win) / max(d2, sr * sr);
        } else {
            let q = clamp(1.0 - dist / rad, 0.0, 1.0);
            base_att = (q * q) / (1.0 + d2 * 0.16);
        }
        let att = base_att * shape_att;
        let h = normalize(v + ldir);
        let ndh = max(dot(n, h), 0.0);
        let hdv = max(dot(h, v), 0.0);
        // `specular_tex.rgb` stores pre-integrated split-sum response, while `diffuse_tex.rgb` already stores `kd_ibl * albedo`.
        let fres = f0 + (vec3<f32>(1.0) - f0) * pow(1.0 - hdv, 5.0);
        let ms = multiscatter_comp(ndv, roughness, f0);
        let eff_r = select(roughness, max(roughness, 0.10), base_type >= 1.75);
        let spec = (d_ggx(ndh, eff_r) * g_schlick_ggx(ndv, ndl, eff_r) * fres * ms) / max(4.0 * ndv * ndl, 0.001);
        let b_diff = burley_diffuse(ndv, ndl, hdv, eff_r);
        let diff = albedo * (b_diff * 0.318309886);
        let raw_c = clamp(lg.color_intensity.xyz, vec3<f32>(0.0), vec3<f32>(65504.0));
        let srgb_decoded = select(
            pow((min(raw_c, vec3<f32>(1.0)) + 0.055) / 1.055, vec3<f32>(2.4)),
            min(raw_c, vec3<f32>(1.0)) / 12.92,
            min(raw_c, vec3<f32>(1.0)) <= vec3<f32>(0.04045),
        );
        let light_rgb = select(srgb_decoded * (3.14159265 * 1.35), raw_c, is_physical);
        total_hdr += (diff + spec) * light_rgb * (lg.color_intensity.w * att * ndl);
    }

    // Step 4: Evaluate overflow Scalable GI Probes (up to 256 probes / 64 occluders!)
    let probe_count = u.counts.y;
    let occ_count = u.counts.z;
    if (probe_count > 0u) {
        var gi_irr = vec3<f32>(0.0);
        for (var pi = 0u; pi < probe_count; pi = pi + 1u) {
            let pr = probes[pi].pos_radius;
            let rad = pr.w;
            if (rad <= 0.05) { break; }
            let to_p = pr.xyz - wpos;
            let d2 = dot(to_p, to_p);
            if (d2 < 0.002 || d2 >= rad * rad) { continue; }
            let wi = to_p * inverseSqrt(d2);
            let ndl_g = max(dot(n, wi), 0.0);
            if (ndl_g <= 0.001) { continue; }
            let cn = probes[pi].color_axis;
            var e_cos = 1.0;
            if (cn.w >= 0.5) {
                e_cos = max(dot(decode_probe_axis(cn.w), -wi), 0.0);
                if (e_cos <= 0.001) { continue; }
            }
            let q2 = clamp(d2 / (rad * rad), 0.0, 1.0);
            let att = (1.0 - q2) * (1.0 - q2) / (1.0 + d2 * 0.35);
            let w_unocc = ndl_g * e_cos * att;
            if (max(cn.x, max(cn.y, cn.z)) * w_unocc <= 0.008) { continue; }
            if (occ_count > 0u && gi_occluded(wpos + n * 0.04, pr.xyz, occ_count)) { continue; }
            gi_irr += cn.xyz * w_unocc;
        }
        total_hdr += albedo * gi_irr * 0.318309886;
    }

    textureStore(out_hdr, pix, vec4<f32>(total_hdr, 1.0));
}
"#;

/// M48 WS22 adaptive per-tile light budget. `requested == 0` selects the policy `clamp(lights / 16, 128, 512)` (rounded
/// to 16): measured on the stress scene it cuts the lost luminance at 4,096 / 8,192 lights from 13.4% / 31.7% (fixed
/// 128) to ~7% / ~5.7% for +1.2 / +3 ms; scenes with <= 2,048 lights keep the M47 budget of 128. Explicit values and the
/// `0xFFFF` zero-drop reference are passed through unchanged.
pub fn adaptive_tile_budget(requested: u32, n_lights: u32) -> u32 {
    if requested == 0 {
        ((n_lights / 16).clamp(128, 512) + 15) & !15
    } else {
        requested
    }
}

pub struct ClusteredLightingPass {
    device: ash::Device,
    extent: vk::Extent2D,
    set_layout: vk::DescriptorSetLayout,
    pool: vk::DescriptorPool,
    set: vk::DescriptorSet,
    pipe_layout: vk::PipelineLayout,
    pipe: vk::Pipeline,
    ubo: (vk::Buffer, vk::DeviceMemory),
    lights_ssbo: (vk::Buffer, vk::DeviceMemory),
    probes_ssbo: (vk::Buffer, vk::DeviceMemory),
    occs_ssbo: (vk::Buffer, vk::DeviceMemory),
    tile_counts_ssbo: (vk::Buffer, vk::DeviceMemory),
    out_image: vk::Image,
    out_memory: vk::DeviceMemory,
    out_view: vk::ImageView,
    out_initialized: bool,
    bound_views: Option<[vk::ImageView; 4]>,
    pub last_dispatched_lights: u32,
    pub last_dispatched_probes: u32,
    /// M48 WS22 tile light budget: 0 = default 128, 16..=512 explicit, 0xFFFF = zero-drop reference (diagnostic).
    pub tile_cap: u32,
}

impl super::VulkanRenderer {
    /// Blocking diagnostic only. Returns candidate references, budgeted references,
    /// overflowing tiles and peak occupancy for the overflow-light pass.
    pub fn read_cluster_counts(&self) -> Result<Option<[u64; 4]>> {
        let Some(pass) = &self.clustered_lighting_pass else { return Ok(None); };
        if !self.last_frame_signature.executed_passes.iter().any(|name| name == "ClusteredLighting") {
            return Ok(None);
        }
        let count = (pass.extent.width.div_ceil(16) * pass.extent.height.div_ceil(16)) as usize;
        let mut stats = [0u64; 4];
        let cap: u32 = match pass.tile_cap {
            0xFFFF => 128,
            c => adaptive_tile_budget(c, pass.last_dispatched_lights).clamp(16, 512),
        };
        unsafe {
            pass.device.device_wait_idle()?;
            let memory = pass.tile_counts_ssbo.1;
            let ptr = pass.device.map_memory(memory, 0, (count * 4) as u64, vk::MemoryMapFlags::empty())?;
            for &n in std::slice::from_raw_parts(ptr.cast::<u32>(), count) {
                stats[0] += n as u64;
                stats[1] += n.min(cap) as u64;
                stats[2] += u64::from(n > cap);
                stats[3] = stats[3].max(n as u64);
            }
            pass.device.unmap_memory(memory);
        }
        Ok(Some(stats))
    }
}

impl ClusteredLightingPass {
    pub unsafe fn new(
        instance: &ash::Instance,
        pd: vk::PhysicalDevice,
        device: &ash::Device,
        extent: vk::Extent2D,
        pipeline_cache: vk::PipelineCache,
    ) -> Result<Self> {
        let w = extent.width.max(1);
        let h = extent.height.max(1);

        let bindings = [
            vk::DescriptorSetLayoutBinding::default()
                .binding(0)
                .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE),
            vk::DescriptorSetLayoutBinding::default()
                .binding(1)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE),
            vk::DescriptorSetLayoutBinding::default()
                .binding(2)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE),
            vk::DescriptorSetLayoutBinding::default()
                .binding(3)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE),
            vk::DescriptorSetLayoutBinding::default()
                .binding(4)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE),
            vk::DescriptorSetLayoutBinding::default()
                .binding(5)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE),
            vk::DescriptorSetLayoutBinding::default()
                .binding(6)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE),
            vk::DescriptorSetLayoutBinding::default()
                .binding(7)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE),
            vk::DescriptorSetLayoutBinding::default()
                .binding(8)
                .descriptor_type(vk::DescriptorType::STORAGE_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE),
            vk::DescriptorSetLayoutBinding::default()
                .binding(9)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE),
        ];
        let set_layout = device.create_descriptor_set_layout(
            &vk::DescriptorSetLayoutCreateInfo::default().bindings(&bindings),
            None,
        )?;
        let (pipe_layout, pipe) = create_compute_pipeline(
            device,
            TILED_CLUSTERED_LIGHTING_WGSL,
            "cs_tiled_clustered_lighting",
            set_layout,
            pipeline_cache,
        )?;

        let pool_sizes = [
            vk::DescriptorPoolSize::default()
                .ty(vk::DescriptorType::UNIFORM_BUFFER)
                .descriptor_count(1),
            vk::DescriptorPoolSize::default()
                .ty(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(4),
            vk::DescriptorPoolSize::default()
                .ty(vk::DescriptorType::STORAGE_BUFFER)
                .descriptor_count(4),
            vk::DescriptorPoolSize::default()
                .ty(vk::DescriptorType::STORAGE_IMAGE)
                .descriptor_count(1),
        ];
        let pool = device.create_descriptor_pool(
            &vk::DescriptorPoolCreateInfo::default()
                .max_sets(1)
                .pool_sizes(&pool_sizes),
            None,
        )?;
        let set = device.allocate_descriptor_sets(
            &vk::DescriptorSetAllocateInfo::default()
                .descriptor_pool(pool)
                .set_layouts(&[set_layout]),
        )?[0];

        let host_flags =
            vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT;
        let mk_buf = |size: usize, usage: vk::BufferUsageFlags| -> Result<(vk::Buffer, vk::DeviceMemory)> {
            let gb = create_buffer_with_memory(instance, pd, device, size as u64, usage, host_flags)?;
            Ok((gb.buffer, gb.memory))
        };
        let ubo = mk_buf(
            std::mem::size_of::<ClusteredUniformsPod>(),
            vk::BufferUsageFlags::UNIFORM_BUFFER,
        )?;
        let lights_ssbo = mk_buf(
            std::mem::size_of::<ClusteredLightPod>() * MAX_CLUSTERED_LIGHTS,
            vk::BufferUsageFlags::STORAGE_BUFFER,
        )?;
        let probes_ssbo = mk_buf(
            std::mem::size_of::<ScalableGiProbePod>() * MAX_SCALABLE_GI_PROBES,
            vk::BufferUsageFlags::STORAGE_BUFFER,
        )?;
        let occs_ssbo = mk_buf(
            std::mem::size_of::<ScalableGiOccluderPod>() * MAX_SCALABLE_GI_OCCLUDERS,
            vk::BufferUsageFlags::STORAGE_BUFFER,
        )?;
        let tile_count = (w.div_ceil(16) as usize) * (h.div_ceil(16) as usize);
        let tile_gb = create_buffer_with_memory(
            instance,
            pd,
            device,
            (tile_count.max(1) * 4) as u64,
            vk::BufferUsageFlags::STORAGE_BUFFER,
            host_flags,
        )?;
        let tile_counts_ssbo = (tile_gb.buffer, tile_gb.memory);

        let img_info = vk::ImageCreateInfo::default()
            .image_type(vk::ImageType::TYPE_2D)
            .format(vk::Format::R16G16B16A16_SFLOAT)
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
        let out_image = device.create_image(&img_info, None)?;
        let req = device.get_image_memory_requirements(out_image);
        let mem_type = find_memory_type(
            instance,
            pd,
            req.memory_type_bits,
            vk::MemoryPropertyFlags::DEVICE_LOCAL,
        )?;
        let out_memory = device.allocate_memory(
            &vk::MemoryAllocateInfo::default()
                .allocation_size(req.size)
                .memory_type_index(mem_type),
            None,
        )?;
        device.bind_image_memory(out_image, out_memory, 0)?;
        let out_view = device.create_image_view(
            &vk::ImageViewCreateInfo::default()
                .image(out_image)
                .view_type(vk::ImageViewType::TYPE_2D)
                .format(vk::Format::R16G16B16A16_SFLOAT)
                .subresource_range(vk::ImageSubresourceRange {
                    aspect_mask: vk::ImageAspectFlags::COLOR,
                    base_mip_level: 0,
                    level_count: 1,
                    base_array_layer: 0,
                    layer_count: 1,
                }),
            None,
        )?;

        // Bind static buffer & storage image descriptors once
        let ubo_i = [vk::DescriptorBufferInfo::default()
            .buffer(ubo.0)
            .range(vk::WHOLE_SIZE)];
        let l_i = [vk::DescriptorBufferInfo::default()
            .buffer(lights_ssbo.0)
            .range(vk::WHOLE_SIZE)];
        let p_i = [vk::DescriptorBufferInfo::default()
            .buffer(probes_ssbo.0)
            .range(vk::WHOLE_SIZE)];
        let o_i = [vk::DescriptorBufferInfo::default()
            .buffer(occs_ssbo.0)
            .range(vk::WHOLE_SIZE)];
        let out_i = [vk::DescriptorImageInfo::default()
            .image_view(out_view)
            .image_layout(vk::ImageLayout::GENERAL)];
        let t_i = [vk::DescriptorBufferInfo::default()
            .buffer(tile_counts_ssbo.0)
            .range(vk::WHOLE_SIZE)];
        device.update_descriptor_sets(
            &[
                vk::WriteDescriptorSet::default()
                    .dst_set(set)
                    .dst_binding(0)
                    .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                    .buffer_info(&ubo_i),
                vk::WriteDescriptorSet::default()
                    .dst_set(set)
                    .dst_binding(5)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&l_i),
                vk::WriteDescriptorSet::default()
                    .dst_set(set)
                    .dst_binding(6)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&p_i),
                vk::WriteDescriptorSet::default()
                    .dst_set(set)
                    .dst_binding(7)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&o_i),
                vk::WriteDescriptorSet::default()
                    .dst_set(set)
                    .dst_binding(8)
                    .descriptor_type(vk::DescriptorType::STORAGE_IMAGE)
                    .image_info(&out_i),
                vk::WriteDescriptorSet::default()
                    .dst_set(set)
                    .dst_binding(9)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&t_i),
            ],
            &[],
        );

        Ok(Self {
            device: device.clone(),
            extent: vk::Extent2D {
                width: w,
                height: h,
            },
            set_layout,
            pool,
            set,
            pipe_layout,
            pipe,
            ubo,
            lights_ssbo,
            probes_ssbo,
            occs_ssbo,
            tile_counts_ssbo,
            out_image,
            out_memory,
            out_view,
            out_initialized: false,
            bound_views: None,
            last_dispatched_lights: 0,
            last_dispatched_probes: 0,
            tile_cap: match std::env::var("RDE_TILE_CAP").ok().as_deref() {
                Some("ref") | Some("reference") => 0xFFFF,
                Some(v) => v.parse::<u32>().unwrap_or(0),
                None => 0,
            },
        })
    }

    pub fn extent(&self) -> vk::Extent2D {
        self.extent
    }

    pub fn output_view(&self) -> vk::ImageView {
        self.out_view
    }

    #[allow(clippy::too_many_arguments)]
    pub unsafe fn record(
        &mut self,
        cmd: vk::CommandBuffer,
        depth_view: vk::ImageView,
        surface_view: vk::ImageView,
        diffuse_view: vk::ImageView,
        specular_view: vk::ImageView,
        view_proj: Mat4,
        view: Mat4,
        proj: Mat4,
        cam_pos: Vec3,
        viewport: [f32; 4],
        lights: &[ClusteredLightPod],
        probes: &[ScalableGiProbePod],
        occluders: &[ScalableGiOccluderPod],
    ) -> Result<()> {
        let views = [depth_view, surface_view, diffuse_view, specular_view];
        if self.bound_views != Some(views) {
            let layouts = [
                vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL,
                vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
                vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
                vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
            ];
            let infos: [[vk::DescriptorImageInfo; 1]; 4] = std::array::from_fn(|i| {
                [vk::DescriptorImageInfo::default()
                    .image_view(views[i])
                    .image_layout(layouts[i])]
            });
            let writes = [
                vk::WriteDescriptorSet::default()
                    .dst_set(self.set)
                    .dst_binding(1)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .image_info(&infos[0]),
                vk::WriteDescriptorSet::default()
                    .dst_set(self.set)
                    .dst_binding(2)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .image_info(&infos[1]),
                vk::WriteDescriptorSet::default()
                    .dst_set(self.set)
                    .dst_binding(3)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .image_info(&infos[2]),
                vk::WriteDescriptorSet::default()
                    .dst_set(self.set)
                    .dst_binding(4)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .image_info(&infos[3]),
            ];
            self.device.update_descriptor_sets(&writes, &[]);
            self.bound_views = Some(views);
        }

        let n_lights = lights.len().min(MAX_CLUSTERED_LIGHTS);
        let n_probes = probes.len().min(MAX_SCALABLE_GI_PROBES);
        let n_occs = occluders.len().min(MAX_SCALABLE_GI_OCCLUDERS);
        self.last_dispatched_lights = n_lights as u32;
        self.last_dispatched_probes = n_probes as u32;

        let ubo_pod = ClusteredUniformsPod {
            inv_view_proj: view_proj.inverse().to_cols_array_2d(),
            view: view.to_cols_array_2d(),
            inv_proj: proj.inverse().to_cols_array_2d(),
            cam_pos_and_pad: [cam_pos.x, cam_pos.y, cam_pos.z, 0.0],
            viewport,
            counts: [n_lights as u32, n_probes as u32, n_occs as u32, adaptive_tile_budget(self.tile_cap, n_lights as u32)],
        };
        let upload = |mem: vk::DeviceMemory, bytes: &[u8]| -> Result<()> {
            if bytes.is_empty() {
                return Ok(());
            }
            let ptr = self.device.map_memory(
                mem,
                0,
                bytes.len() as u64,
                vk::MemoryMapFlags::empty(),
            )?;
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr as *mut u8, bytes.len());
            self.device.unmap_memory(mem);
            Ok(())
        };
        upload(self.ubo.1, bytemuck::bytes_of(&ubo_pod))?;
        if n_lights > 0 {
            upload(self.lights_ssbo.1, bytemuck::cast_slice(&lights[..n_lights]))?;
        }
        if n_probes > 0 {
            upload(self.probes_ssbo.1, bytemuck::cast_slice(&probes[..n_probes]))?;
        }
        if n_occs > 0 {
            upload(self.occs_ssbo.1, bytemuck::cast_slice(&occluders[..n_occs]))?;
        }

        let old_layout = if self.out_initialized {
            vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL
        } else {
            vk::ImageLayout::UNDEFINED
        };
        let to_gen = [vk::ImageMemoryBarrier::default()
            .old_layout(old_layout)
            .new_layout(vk::ImageLayout::GENERAL)
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .image(self.out_image)
            .subresource_range(vk::ImageSubresourceRange {
                aspect_mask: vk::ImageAspectFlags::COLOR,
                base_mip_level: 0,
                level_count: 1,
                base_array_layer: 0,
                layer_count: 1,
            })
            .src_access_mask(vk::AccessFlags::SHADER_READ)
            .dst_access_mask(vk::AccessFlags::SHADER_WRITE)];
        self.device.cmd_pipeline_barrier(
            cmd,
            vk::PipelineStageFlags::FRAGMENT_SHADER,
            vk::PipelineStageFlags::COMPUTE_SHADER,
            vk::DependencyFlags::empty(),
            &[],
            &[],
            &to_gen,
        );
        self.out_initialized = true;

        self.device
            .cmd_bind_pipeline(cmd, vk::PipelineBindPoint::COMPUTE, self.pipe);
        self.device.cmd_bind_descriptor_sets(
            cmd,
            vk::PipelineBindPoint::COMPUTE,
            self.pipe_layout,
            0,
            &[self.set],
            &[],
        );
        self.device.cmd_dispatch(
            cmd,
            self.extent.width.div_ceil(16),
            self.extent.height.div_ceil(16),
            1,
        );

        let to_ro = [vk::ImageMemoryBarrier::default()
            .old_layout(vk::ImageLayout::GENERAL)
            .new_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .image(self.out_image)
            .subresource_range(vk::ImageSubresourceRange {
                aspect_mask: vk::ImageAspectFlags::COLOR,
                base_mip_level: 0,
                level_count: 1,
                base_array_layer: 0,
                layer_count: 1,
            })
            .src_access_mask(vk::AccessFlags::SHADER_WRITE)
            .dst_access_mask(vk::AccessFlags::SHADER_READ)];
        self.device.cmd_pipeline_barrier(
            cmd,
            vk::PipelineStageFlags::COMPUTE_SHADER,
            vk::PipelineStageFlags::FRAGMENT_SHADER | vk::PipelineStageFlags::HOST,
            vk::DependencyFlags::empty(),
            &[vk::MemoryBarrier::default().src_access_mask(vk::AccessFlags::SHADER_WRITE)
                .dst_access_mask(vk::AccessFlags::HOST_READ)],
            &[],
            &to_ro,
        );
        Ok(())
    }

    pub unsafe fn destroy(self) {
        self.device.destroy_pipeline(self.pipe, None);
        self.device.destroy_pipeline_layout(self.pipe_layout, None);
        self.device.destroy_descriptor_pool(self.pool, None);
        self.device
            .destroy_descriptor_set_layout(self.set_layout, None);
        self.device.destroy_image_view(self.out_view, None);
        self.device.destroy_image(self.out_image, None);
        self.device.free_memory(self.out_memory, None);
        for (buf, mem) in [
            self.ubo,
            self.lights_ssbo,
            self.probes_ssbo,
            self.occs_ssbo,
            self.tile_counts_ssbo,
        ] {
            self.device.destroy_buffer(buf, None);
            self.device.free_memory(mem, None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shaders::{compile_wgsl_to_spirv, ShaderStage};

    #[test]
    fn adaptive_tile_budget_policy_is_monotonic_bounded_and_preserves_m47_defaults() {
        assert_eq!(adaptive_tile_budget(0, 32), 128);
        assert_eq!(adaptive_tile_budget(0, 1024), 128);
        assert_eq!(adaptive_tile_budget(0, 2048), 128);
        assert_eq!(adaptive_tile_budget(0, 4096), 256);
        assert_eq!(adaptive_tile_budget(0, 8192), 512);
        let mut prev = 0;
        for n in (0..=16384).step_by(64) {
            let c = adaptive_tile_budget(0, n);
            assert!(c >= prev && (128..=512).contains(&c) && c % 16 == 0);
            prev = c;
        }
        assert_eq!(adaptive_tile_budget(192, 8192), 192);
        assert_eq!(adaptive_tile_budget(0xFFFF, 8192), 0xFFFF);
    }

    #[test]
    fn tiled_clustered_lighting_1024_lights_256_probes_compiles_to_spirv() {
        let spv = compile_wgsl_to_spirv(
            TILED_CLUSTERED_LIGHTING_WGSL,
            "cs_tiled_clustered_lighting",
            ShaderStage::Compute,
        )
        .expect("Tiled clustered lighting WGSL must compile to SPIR-V");
        assert!(spv.len() > 100);
    }
}
