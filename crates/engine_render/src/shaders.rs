//! Pure-Rust WGSL -> SPIR-V shader compiler using `naga` (zero external glslc SDK required!).
//! Contains:
//! 1. Unified 3D Scene Shader (PBR Metallic-Roughness + Dynamic GI + viewport modes and configurable video effects)
//! 2. Native Vulkan egui Overlay Shader for the Unreal-style Editor UI

use anyhow::Result;
use engine_core::asset_governance::blake3_hex;
use engine_core::storage::{derived_data_cache_dir, write_atomic};
pub use naga::ShaderStage;
use std::collections::HashMap;
use std::io::Write;
use std::sync::{Mutex, OnceLock};

static SPIRV_MEM_CACHE: OnceLock<Mutex<HashMap<String, Vec<u32>>>> = OnceLock::new();

// Naga 28 decorates fixed WGSL arrays with ArrayStride even when the array
// is only used in Workgroup memory. Vulkan forbids this without explicit
// workgroup layout. Restricted to the tiled shader, whose storage arrays
// are all runtime-sized and therefore have distinct SPIR-V type IDs.
fn clustered_workgroup_layout(words: &[u32]) -> Vec<u32> {
    let instructions = || {
        let mut tail = &words[5..];
        std::iter::from_fn(move || {
            let count = (*tail.first()? >> 16) as usize;
            let (op, rest) = tail.split_at(count);
            tail = rest;
            Some(op)
        })
    };
    let arrays: Vec<_> = instructions()
        .filter(|op| op[0] & 0xffff == 32 && op[2] == 4) // OpTypePointer Workgroup
        .map(|op| op[3])
        .collect();
    let mut result = words[..5].to_vec();
    for op in instructions() {
        if op[0] & 0xffff == 71 && op[2] == 6 && arrays.contains(&op[1]) {
            continue; // OpDecorate ArrayStride
        }
        result.extend_from_slice(op);
    }
    result
}

pub fn compile_wgsl_to_spirv(
    wgsl_src: &str,
    entry_point: &str,
    stage: naga::ShaderStage,
) -> Result<Vec<u32>> {
    // Include the code generator and target in the key. Older cached modules contain
    // SPIR-V atomic operands rejected by Vulkan's relaxed-memory validation.
    let key = format!(
        "naga28-spv13_{}_{:?}_{}",
        blake3_hex(wgsl_src.as_bytes()),
        stage,
        entry_point
    );
    let tiled = entry_point == "cs_tiled_clustered_lighting";
    let key = if tiled { format!("{key}_workgroup_v1") } else { key };
    let mem_cache = SPIRV_MEM_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = mem_cache.lock() {
        if let Some(cached) = guard.get(&key) {
            return Ok(cached.clone());
        }
    }
    let disk_path = derived_data_cache_dir()
        .join("shaders")
        .join(format!("{key}.spv"));
    if let Ok(bytes) = std::fs::read(&disk_path) {
        if bytes.len() >= 4 && bytes.len() % 4 == 0 {
            let words: Vec<u32> = bytes
                .chunks_exact(4)
                .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
                .collect();
            if words.first().copied() == Some(0x0723_0203) {
                if let Ok(mut guard) = mem_cache.lock() {
                    guard.insert(key, words.clone());
                }
                return Ok(words);
            }
        }
    }

    let module = naga::front::wgsl::parse_str(wgsl_src)
        .map_err(|e| anyhow::anyhow!("WGSL parse error: {}", e.emit_to_string(wgsl_src)))?;
    let info = naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::IMMEDIATES
            | naga::valid::Capabilities::SHADER_FLOAT16_IN_FLOAT32,
    )
    .validate(&module)
    .map_err(|e| anyhow::anyhow!("WGSL validation error: {:?}", e))?;

    let options = naga::back::spv::Options {
        lang_version: (1, 3),
        flags: naga::back::spv::WriterFlags::empty(),
        ..Default::default()
    };
    let pipeline_opts = naga::back::spv::PipelineOptions {
        shader_stage: stage,
        entry_point: entry_point.to_string(),
    };
    let spv = naga::back::spv::write_vec(&module, &info, &options, Some(&pipeline_opts))
        .map_err(|e| anyhow::anyhow!("SPIR-V codegen error: {:?}", e))?;

    let spv = if tiled { clustered_workgroup_layout(&spv) } else { spv };
    let mut raw = Vec::with_capacity(spv.len() * 4);
    for w in &spv {
        raw.extend_from_slice(&w.to_le_bytes());
    }
    let _ = write_atomic(&disk_path, |writer| Ok(writer.write_all(&raw)?));
    if let Ok(mut guard) = mem_cache.lock() {
        guard.insert(key, spv.clone());
    }
    Ok(spv)
}

/// Compiles a WGSL shader using SPIR-V 1.4 + `VK_KHR_ray_query` (`Capabilities::RAY_QUERY`)
/// for hardware-accelerated per-pixel ray tracing on RTX / RDNA2+ / Arc GPUs.
pub fn compile_wgsl_to_spirv_rtx(
    wgsl_src: &str,
    entry_point: &str,
    stage: naga::ShaderStage,
) -> Result<Vec<u32>> {
    let strip_wg = entry_point == "cs_probe_update";
    let key = format!(
        "naga28-spv14-rtx_{}_{:?}_{}{}",
        blake3_hex(wgsl_src.as_bytes()),
        stage,
        entry_point,
        if strip_wg { "_wg_v1" } else { "" }
    );
    let mem_cache = SPIRV_MEM_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = mem_cache.lock() {
        if let Some(cached) = guard.get(&key) {
            return Ok(cached.clone());
        }
    }
    let module = naga::front::wgsl::parse_str(wgsl_src)
        .map_err(|e| anyhow::anyhow!("WGSL RTX parse error: {}", e.emit_to_string(wgsl_src)))?;
    let caps = naga::valid::Capabilities::IMMEDIATES
        | naga::valid::Capabilities::RAY_QUERY
        | naga::valid::Capabilities::SHADER_INT64
        | naga::valid::Capabilities::SHADER_FLOAT16_IN_FLOAT32
        | naga::valid::Capabilities::STORAGE_TEXTURE_16BIT_NORM_FORMATS
        | naga::valid::Capabilities::TEXTURE_AND_SAMPLER_BINDING_ARRAY
        | naga::valid::Capabilities::TEXTURE_AND_SAMPLER_BINDING_ARRAY_NON_UNIFORM_INDEXING;
    let info = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), caps)
        .validate(&module)
        .map_err(|e| anyhow::anyhow!("WGSL RTX validation error: {:?}", e))?;

    let options = naga::back::spv::Options {
        lang_version: (1, 4),
        flags: naga::back::spv::WriterFlags::empty(),
        ..Default::default()
    };
    let pipeline_opts = naga::back::spv::PipelineOptions {
        shader_stage: stage,
        entry_point: entry_point.to_string(),
    };
    let spv = naga::back::spv::write_vec(&module, &info, &options, Some(&pipeline_opts))
        .map_err(|e| anyhow::anyhow!("SPIR-V 1.4 RTX codegen error: {:?}", e))?;
    let spv = if strip_wg {
        clustered_workgroup_layout(&spv)
    } else {
        spv
    };
    if let Ok(mut guard) = mem_cache.lock() {
        guard.insert(key, spv.clone());
    }
    Ok(spv)
}

/// Unified Vulkan 3D PBR + Dynamic GI + viewport modes and configurable video effects.
/// Uses a per-frame Uniform Buffer (@group(0) @binding(0)) + 96-byte PushConstants (100% Vulkan 1.3 spec compliant).
pub const SCENE_WGSL: &str = concat!(
    include_str!("scene_uniforms.wgsl"),
    r#"
const HDR_TARGET: bool = false;
"#,
    include_str!("surface_output.wgsl"),
    r#"


@group(0) @binding(0)
var<uniform> scene: SceneUniforms;

@group(0) @binding(1)
var shadow_map: texture_depth_2d;

@group(0) @binding(2)
var shadow_sampler: sampler_comparison;

@group(0) @binding(3)
var albedo_tex: texture_2d<f32>;

@group(0) @binding(4)
var albedo_sampler: sampler;

@group(0) @binding(9) var normal_sampler: sampler;
@group(0) @binding(10) var mr_sampler: sampler;
@group(0) @binding(11) var emissive_sampler: sampler;
@group(0) @binding(12) var env_tex: texture_2d<f32>;
@group(0) @binding(13) var env_sampler: sampler;

@group(0) @binding(5)
var normal_tex: texture_2d<f32>;

@group(0) @binding(6)
var mr_tex: texture_2d<f32>;

@group(0) @binding(7)
var emissive_tex: texture_2d<f32>;

struct SkinningUniform {
    bones: array<mat4x4<f32>, 64>,
    flags: vec4<u32>,
};

@group(0) @binding(8)
var<uniform> skin: SkinningUniform;

struct ObjectPush {
    model: mat4x4<f32>,
    base_color: vec4<f32>,
    pbr_params: vec4<f32>,     // x=metallic, y=roughness, z=emissive_strength, w=ao
    emissive_flags: vec4<f32>, // xyz=emissive_rgb, w=shading_model (< -0.5 => use instance data)
    alpha_params: vec4<f32>, // x=cutoff, y=masked, z=linear factors, w=sample albedo
};

var<immediate> obj: ObjectPush;

// Set 1: GPU-Driven Per-Instance Object SSBO + Compacted Visible Instance Indices (Mandato 11D §4 & §7)
struct GpuObjectData {
    model: mat4x4<f32>,
    base_color: vec4<f32>,
    pbr_params: vec4<f32>,
    emissive_flags: vec4<f32>,
    alpha_params: vec4<f32>,
    bound_sphere: vec4<f32>,
    batch_id: u32,
    material_id: u32,
    skin_offset: u32,
    flags: u32,
};

@group(1) @binding(0)
var<storage, read> gpu_objects: array<GpuObjectData>;

@group(1) @binding(1)
var<storage, read> visible_indices: array<u32>;

const VFX_SHADING_MODEL: u32 = 6u;

struct VsIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) color: vec4<f32>,
};

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) color: vec4<f32>,
    @location(4) @interpolate(flat) inst_id: u32,
};

@vertex
fn vs_main(in: VsIn, @builtin(instance_index) instance_index: u32) -> VsOut {
    var out: VsOut;
    var model_mat = obj.model;
    var resolved_id: u32 = 0xFFFFFFFFu;
    if (obj.emissive_flags.w < -0.5) {
        resolved_id = visible_indices[instance_index];
        model_mat = gpu_objects[resolved_id].model;
    }
    let wp = model_mat * vec4<f32>(in.pos, 1.0);
    var clip = scene.view_proj * wp;

    // Optional screen-space vertex snapping. Zero leaves vertices unsnapped.
    if (scene.mode_snap.y > 1.0 && abs(clip.w) > 0.0001) {
        let grid = scene.mode_snap.y;
        let ndc = clip.xy / clip.w;
        let snapped = floor(ndc * grid + 0.5) / grid;
        clip.x = snapped.x * clip.w;
        clip.y = snapped.y * clip.w;
    }

    out.clip_pos = clip;
    out.world_pos = wp.xyz;
    // The Niagara draw stores mode, variant, and phase in the normal attribute.
    // Preserve those attributes verbatim for particles and transform actual mesh normals.
    if (obj.emissive_flags.w == f32(VFX_SHADING_MODEL)) {
        out.world_normal = in.normal;
    } else {
        let x = model_mat[0].xyz;
        let y = model_mat[1].xyz;
        let z = model_mat[2].xyz;
        let c0 = cross(y, z);
        // Cofactors give the inverse-transpose direction without dividing by the
        // determinant. Its sign still matters for mirrored meshes.
        let parity = select(1.0, -1.0, dot(x, c0) < 0.0);
        let n3 = parity * (mat3x3<f32>(c0, cross(z, x), cross(x, y)) * in.normal);
        // Keep relative vertex lengths; the fragment shader normalizes after interpolation.
        out.world_normal = n3;
    }
    out.uv = in.uv;
    out.color = in.color;
    out.inst_id = resolved_id;
    return out;
}

fn pc_exp_or_default(e: f32) -> f32 {
    return max(e, 0.05);
}

// Karis 2014 Split-Sum EnvBRDF analytical LUT (energy-conserving F0 * scale + bias)
fn env_brdf_approx(f0: vec3<f32>, roughness: f32, ndv: f32) -> vec3<f32> {
    let c0 = vec4<f32>(-1.0, -0.0275, -0.572, 0.022);
    let c1 = vec4<f32>(1.0, 0.0425, 1.04, -0.04);
    let r = roughness * c0 + c1;
    let a004 = min(r.x * r.x, exp2(-9.28 * ndv)) * r.x + r.y;
    let ab = vec2<f32>(-1.04, 1.04) * a004 + r.zw;
    return f0 * ab.x + vec3<f32>(ab.y);
}

// Analytic environment reflection when a geometry-based reflection is unavailable.
fn evaluate_hdr_ibl_env(
    dir: vec3<f32>,
    roughness: f32,
    sun_dir: vec3<f32>,
    sun_col: vec3<f32>,
    sun_int: f32,
    sky_col: vec3<f32>,
    ground_col: vec3<f32>,
) -> vec3<f32> {
    // The direct sun lobe is already included by the scene's direct GGX pass.
    let horizon_width = mix(0.035, 0.42, clamp(roughness, 0.02, 1.0));
    return environment_gradient(
        dir.y, sun_dir.y, sun_int, sky_col, sun_col, ground_col, horizon_width,
    );
}

fn sample_ambient_cube(dir: vec3<f32>) -> vec3<f32> {
    let n2 = dir * dir;
    let cx = select(scene.gi_nx.xyz, scene.gi_px.xyz, dir.x >= 0.0);
    let cy = select(scene.ground_and_color_levels.xyz, scene.sky_gi.xyz, dir.y >= 0.0);
    let cz = select(scene.gi_nz.xyz, scene.gi_pz.xyz, dir.z >= 0.0);
    return cx * n2.x + cy * n2.y + cz * n2.z;
}

// Physical Cook-Torrance GGX Microfacet PBR functions (UE5 / Filament standard)
const PI: f32 = 3.14159265;

fn f_schlick_roughness(cos_theta: f32, f0: vec3<f32>, roughness: f32) -> vec3<f32> {
    let t = clamp(1.0 - cos_theta, 0.0, 1.0);
    let t2 = t * t;
    let max_f = max(vec3<f32>(1.0 - roughness), f0);
    return f0 + (max_f - f0) * (t2 * t2 * t);
}

// Jiménez / GTAO Multi-Bounce Colored Ambient Occlusion (keeps shadowed crevices rich & realistic!)
fn gtao_multi_bounce(ao: f32, albedo: vec3<f32>) -> vec3<f32> {
    let a =  2.0404 * albedo - vec3<f32>(0.3324);
    let b = -4.7951 * albedo + vec3<f32>(0.6417);
    let c =  2.7552 * albedo + vec3<f32>(0.6903);
    return max(vec3<f32>(ao), ((ao * a + b) * ao + c) * ao);
}

// Lagarde / Frostbite Specular Occlusion (prevents fake bright specular inside dark occluded corners)
fn compute_specular_occlusion(ndv: f32, ao: f32, roughness: f32) -> f32 {
    return clamp(pow(ndv + ao, exp2(-16.0 * roughness - 1.0)) - 1.0 + ao, 0.0, 1.0);
}

// Fast per-pixel Interleaved Gradient Noise (for noise-free rotated Poisson soft shadows!)
fn ign_noise(pixel: vec2<f32>) -> f32 {
    let m = vec3<f32>(0.06711056, 0.00583715, 52.9829189);
    return fract(m.z * fract(dot(pixel, m.xy)));
}

// Chan 2018 / Call of Duty Normal-Map & Cavity Micro-Shadowing:
// Self-shadows micro-crevices at grazing angles where tangent-space normal maps and material AO indicate horizon occlusion.
fn eval_micro_shadow(ndl: f32, ao: f32) -> f32 {
    let aperture = 2.0 * ao * ao;
    return clamp(abs(ndl) + aperture - 1.0, 0.0, 1.0);
}

// Directional virtual page coordinates are per tap so PCSS can cross page boundaries.
fn sun_address(uv: vec2<f32>) -> vec3<f32> {
    if (scene.sun_pages[0].x == 0xffffffffu) { return vec3<f32>(uv, 1.0); }
    let grid = uv * 16.0;
    let page = vec2<u32>(grid);
    let i = page.y * 8u + page.x;
    let entry = scene.sun_pages[i / 4u][i % 4u];
    if (entry == 0u) { return vec3<f32>(0.0); }
    let slot = entry - 1u;
    let offset = vec2<f32>(vec2<u32>(slot % 8u, slot / 8u)) * 128.0;
    return vec3<f32>((offset + 1.0 + fract(grid) * 126.0) / 2048.0, 1.0);
}

fn sun_compare(uv: vec2<f32>, depth: f32) -> f32 {
    let addr = sun_address(uv);
    if (addr.z == 0.0) { return 1.0; }
    return textureSampleCompareLevel(shadow_map, shadow_sampler, addr.xy, depth);
}

// Mandato 48 WS02/WS44: Lightweight 4-tap rotated Vogel PCF for thin sheer glass & translucent overlays.
// Cuts 24 redundant shadow-atlas fetches per overdrawn glass fragment while keeping crisp window-frame shadows.
fn sample_shadow_pcf_translucent(world_pos: vec3<f32>, normal: vec3<f32>, sun_dir: vec3<f32>, clip_xy: vec2<f32>) -> vec2<f32> {
    let ndl_s = clamp(dot(normal, sun_dir), 0.0, 1.0);
    let bias_pos = world_pos + normal * (0.0055 + 0.019 * (1.0 - ndl_s));
    let light_clip = scene.light_view_proj * vec4<f32>(bias_pos, 1.0);
    let ndc = light_clip.xyz / max(light_clip.w, 0.0001);
    let uv01 = vec2<f32>(ndc.x * 0.5 + 0.5, ndc.y * 0.5 + 0.5);
    let depth = ndc.z;
    if (uv01.x < 0.004 || uv01.x > 0.996 || uv01.y < 0.004 || uv01.y > 0.996 || depth <= 0.0 || depth >= 1.0) {
        return vec2<f32>(1.0, 1.0);
    }
    let uv = uv01 * 0.5;
    let ref_z = depth - max(0.0017 * (1.0 - ndl_s), 0.00045);
    let spread = (1.0 / 2048.0) * 1.45;
    let base_angle = ign_noise(clip_xy) * 6.2831853;
    var vis = 0.0;
    for (var i: u32 = 0u; i < 4u; i = i + 1u) {
        let r_v = sqrt((f32(i) + 0.5) * 0.25);
        let th_v = f32(i) * 2.3999632 + base_angle;
        let suv = clamp(uv + vec2<f32>(cos(th_v), sin(th_v)) * (r_v * spread), vec2<f32>(0.001), vec2<f32>(0.499));
        vis = vis + sun_compare(suv, ref_z);
    }
    let v4 = vis * 0.25;
    return vec2<f32>(v4, mix(0.65, 1.0, v4));
}

fn sample_shadow_pcf(world_pos: vec3<f32>, normal: vec3<f32>, sun_dir: vec3<f32>, clip_xy: vec2<f32>) -> vec2<f32> {
    // Tile 0 of the 2x2 2048x2048 Shadow Atlas: UV in [0.0..0.5, 0.0..0.5]
    // Tighter contact normal-offset bias + receiver-plane slope guard (zero Peter-panning + zero grazing acne).
    let ndl_s = clamp(dot(normal, sun_dir), 0.0, 1.0);
    let bias_pos = world_pos + normal * (0.0055 + 0.019 * (1.0 - ndl_s));
    let light_clip = scene.light_view_proj * vec4<f32>(bias_pos, 1.0);
    let ndc = light_clip.xyz / max(light_clip.w, 0.0001);
    let uv01 = vec2<f32>(ndc.x * 0.5 + 0.5, ndc.y * 0.5 + 0.5);
    let depth = ndc.z;
    if (uv01.x < 0.004 || uv01.x > 0.996 || uv01.y < 0.004 || uv01.y > 0.996 || depth <= 0.0 || depth >= 1.0) {
        return vec2<f32>(1.0, 1.0);
    }
    let uv = uv01 * 0.5;
    let slope_bias = max(0.0017 * (1.0 - ndl_s), 0.00045);
    let ref_z = depth - slope_bias;
    let texel = 1.0 / 2048.0;
    let quality = scene.sky_environment.w;

    // Low: single-tap shadow
    if (quality < 0.5) {
        let s = sun_compare(uv, ref_z);
        return vec2<f32>(s, mix(0.72, 1.0, s));
    }

    // Per-pixel IGN-rotated Golden-Angle Vogel Disk (16-tap silky contact-hardening penumbra without grid/ring banding!)
    let base_angle = ign_noise(clip_xy) * 6.2831853;
    let taps = select(select(6u, 12u, quality >= 1.5), 16u, quality >= 2.5);
    var spread = 1.35 * texel;
    if quality >= 1.5 {
        var blockers = 0.0;
        var depth_sum = 0.0;
        let size = vec2<f32>(textureDimensions(shadow_map));
        for (var k = 0u; k < 8u; k++) {
            let r_b = sqrt((f32(k) + 0.5) / 8.0);
            let th_b = f32(k) * 2.3999632 + base_angle;
            let brot = vec2<f32>(cos(th_b), sin(th_b)) * r_b;
            let at = clamp(uv + brot * (6.0 / size), 1.0 / size, 0.5 - 1.0 / size);
            let addr = sun_address(at);
            if (addr.z == 0.0) { continue; }
            let d = textureLoad(shadow_map, vec2<i32>(addr.xy * size), 0);
            if d < ref_z {
                blockers += 1.0;
                depth_sum += d;
            }
        }
        if (blockers < 0.5) {
            return vec2<f32>(1.0, 1.0);
        }
        let separation = max(ref_z - depth_sum / blockers, 0.0);
        spread = clamp(0.65 + separation * 54.0, 0.65, 6.5) * texel;
    }
    var vis = 0.0;
    var wide_vis = 0.0;
    let inv_taps = 1.0 / f32(taps);
    for (var i: u32 = 0u; i < taps; i = i + 1u) {
        let r_v = sqrt((f32(i) + 0.5) * inv_taps);
        let th_v = f32(i) * 2.3999632 + base_angle;
        let rot = vec2<f32>(cos(th_v), sin(th_v)) * r_v;
        let suv = clamp(uv + rot * spread, vec2<f32>(0.001), vec2<f32>(0.499));
        vis = vis + sun_compare(suv, ref_z);
        if (i < 4u) {
            let wuv = clamp(uv + rot * (texel * 8.0), vec2<f32>(0.001), vec2<f32>(0.499));
            wide_vis = wide_vis + sun_compare(wuv, ref_z - 0.002);
        }
    }
    let direct_vis = vis * inv_taps;
    let macro_ao = mix(0.28, 1.0, wide_vis * 0.25);
    return vec2<f32>(direct_vis, macro_ao);
}

// Noise-free deterministic 5x5 (25-tap) Gaussian PCF shadow sampler for Pre-Rendered Shadow-Catcher floors.
// Eliminates internal striping, shadow acne, and IGN stippling so 3D character shadows blend silky-smooth onto 2D plates!
fn sample_shadow_catcher_smooth(world_pos: vec3<f32>, normal: vec3<f32>, sun_dir: vec3<f32>) -> f32 {
    let bias_pos = world_pos + normal * 0.012;
    let light_clip = scene.light_view_proj * vec4<f32>(bias_pos, 1.0);
    let ndc = light_clip.xyz / max(light_clip.w, 0.0001);
    let uv01 = vec2<f32>(ndc.x * 0.5 + 0.5, ndc.y * 0.5 + 0.5);
    let depth = ndc.z;
    if (uv01.x < 0.005 || uv01.x > 0.995 || uv01.y < 0.005 || uv01.y > 0.995 || depth <= 0.0 || depth >= 1.0) {
        return 1.0;
    }
    let uv = uv01 * 0.5;
    let slope_bias = max(0.0009 * (1.0 - max(dot(normal, sun_dir), 0.0)), 0.00035);
    let ref_z = depth - slope_bias;
    let texel = (1.0 / 2048.0) * 1.15;
    var weights: array<f32, 5> = array<f32, 5>(1.0, 4.0, 6.0, 4.0, 1.0);
    var sum = 0.0;
    for (var dy: i32 = -2; dy <= 2; dy = dy + 1) {
        let wy = weights[dy + 2];
        for (var dx: i32 = -2; dx <= 2; dx = dx + 1) {
            let w = wy * weights[dx + 2];
            let suv = clamp(
                uv + vec2<f32>(f32(dx) * texel, f32(dy) * texel),
                vec2<f32>(0.001),
                vec2<f32>(0.499),
            );
            sum = sum + sun_compare(suv, ref_z) * w;
        }
    }
    return sum / 256.0;
}

// Dynamic Contact-Hardening PCSS Shadow Sampling for Local Lights (Point, Spot, Rect) from Atlas Tiles 1, 2, 3!
fn sample_local_shadow_pcf(world_pos: vec3<f32>, normal: vec3<f32>, ldir: vec3<f32>, slot: u32, clip_xy: vec2<f32>) -> f32 {
    let vp = scene.local_shadow_vp[slot];
    let ndl_loc = clamp(dot(normal, ldir), 0.0, 1.0);
    // Slope-adaptive normal offset (5x tighter at contact than legacy 4cm fixed bias -> eliminates Peter-panning on small objects!)
    let bias_pos = world_pos + normal * (0.0075 + 0.022 * (1.0 - ndl_loc));
    let light_clip = vp * vec4<f32>(bias_pos, 1.0);
    if (light_clip.w <= 0.05) {
        return 1.0;
    }
    let ndc = light_clip.xyz / light_clip.w;
    let uv01 = vec2<f32>(ndc.x * 0.5 + 0.5, ndc.y * 0.5 + 0.5);
    let depth = ndc.z;
    if (uv01.x < 0.008 || uv01.x > 0.992 || uv01.y < 0.008 || uv01.y > 0.992 || depth <= 0.0 || depth >= 1.0) {
        return 1.0;
    }
    // Tile 1 -> (0.5, 0.0), Tile 2 -> (0.0, 0.5), Tile 3 -> (0.5, 0.5)
    let tile_off = select(
        select(vec2<f32>(0.5, 0.0), vec2<f32>(0.0, 0.5), slot == 1u),
        vec2<f32>(0.5, 0.5),
        slot == 2u,
    );
    let uv = tile_off + uv01 * 0.5;
    let slope_bias = max(0.0020 * (1.0 - ndl_loc), 0.00055);
    let ref_z = depth - slope_bias;
    let quality = scene.sky_environment.w;
    if (quality < 0.5) {
        return textureSampleCompare(shadow_map, shadow_sampler, uv, ref_z);
    }
    let texel = 1.0 / 2048.0;
    let base_angle = ign_noise(clip_xy + vec2<f32>(f32(slot) * 17.0, 9.0)) * 6.2831853;
    let min_b = tile_off + vec2<f32>(0.001);
    let max_b = tile_off + vec2<f32>(0.499);

    // 6-tap IGN Vogel PCSS blocker search for realistic perspective local-light contact hardening!
    var spread = texel * 1.5;
    if (quality >= 1.5) {
        let size = vec2<f32>(textureDimensions(shadow_map));
        var blockers = 0.0;
        var depth_sum = 0.0;
        for (var b = 0u; b < 6u; b = b + 1u) {
            let r_b = sqrt((f32(b) + 0.5) / 6.0);
            let th_b = f32(b) * 2.3999632 + base_angle;
            let brot = vec2<f32>(cos(th_b), sin(th_b)) * r_b;
            let at = clamp(uv + brot * (5.5 * texel), min_b, max_b);
            let d = textureLoad(shadow_map, vec2<i32>(at * size), 0);
            if (d < ref_z) {
                blockers += 1.0;
                depth_sum += d;
            }
        }
        if (blockers < 0.5) {
            return 1.0;
        }
        let avg_blocker = max(depth_sum / blockers, 0.001);
        let penumbra_ratio = clamp((ref_z - avg_blocker) / avg_blocker, 0.0, 1.5);
        spread = clamp(0.65 + penumbra_ratio * 9.5, 0.65, 6.2) * texel;
    }

    let taps = select(6u, 12u, quality >= 1.5);
    let inv_taps = 1.0 / f32(taps);
    var vis = 0.0;
    for (var k: u32 = 0u; k < taps; k = k + 1u) {
        let r_v = sqrt((f32(k) + 0.5) * inv_taps);
        let th_v = f32(k) * 2.3999632 + base_angle;
        let rot = vec2<f32>(cos(th_v), sin(th_v)) * r_v;
        let suv = clamp(uv + rot * spread, min_b, max_b);
        vis = vis + textureSampleCompare(shadow_map, shadow_sampler, suv, ref_z);
    }
    return vis * inv_taps;
}

// Mandato 46 WS04: Equatorial-seam-blended Dual-Paraboloid hemisphere helper.
fn sample_dp_hemi(d: vec3<f32>, is_front: bool, ref_z: f32, spread: f32, base_angle: f32, quality: f32) -> f32 {
    let tile_off = select(vec2<f32>(0.0, 0.5), vec2<f32>(0.5, 0.0), is_front);
    let dz = select(-d.z, d.z, is_front);
    let denom = max(dz + 1.0, 0.15);
    let uv01 = (d.xy / denom) * 0.5 + vec2<f32>(0.5);
    if (uv01.x < 0.004 || uv01.x > 0.996 || uv01.y < 0.004 || uv01.y > 0.996) {
        return 1.0;
    }
    let uv = tile_off + uv01 * 0.5;
    if (quality < 0.5) {
        return textureSampleCompare(shadow_map, shadow_sampler, uv, ref_z);
    }
    let min_b = tile_off + vec2<f32>(0.002);
    let max_b = tile_off + vec2<f32>(0.498);
    let taps = select(6u, 8u, quality >= 1.5);
    let inv_taps = 1.0 / f32(taps);
    var vis = 0.0;
    for (var k: u32 = 0u; k < taps; k = k + 1u) {
        let r_v = sqrt((f32(k) + 0.5) * inv_taps);
        let th_v = f32(k) * 2.3999632 + base_angle;
        let rot = vec2<f32>(cos(th_v), sin(th_v)) * r_v;
        let suv = clamp(uv + rot * spread, min_b, max_b);
        vis = vis + textureSampleCompare(shadow_map, shadow_sampler, suv, ref_z);
    }
    return vis * inv_taps;
}

// Mandato 44/46 WS04: True 360-degree Omnidirectional Dual-Paraboloid Point Light Shadow Sampler (seam-blended, 100% camera-independent!).
fn sample_point_omnidirectional_shadow(
    world_pos: vec3<f32>,
    normal: vec3<f32>,
    light_pos: vec3<f32>,
    light_rad: f32,
    clip_xy: vec2<f32>,
) -> f32 {
    let raw_v = world_pos - light_pos;
    let raw_dist = length(raw_v);
    if (raw_dist >= light_rad || raw_dist < 0.02) {
        return 1.0;
    }
    let ldir = -raw_v / raw_dist;
    let ndl_loc = clamp(dot(normal, ldir), 0.0, 1.0);
    let scale_bias = clamp(light_rad * 0.0022, 0.006, 0.028);
    let biased = (world_pos + normal * (scale_bias * (0.45 + 1.15 * (1.0 - ndl_loc)))) - light_pos;
    let dist = length(biased);
    let d = biased / max(dist, 0.0001);
    let slope_bias = max(0.0032 * (1.0 - ndl_loc), 0.0009);
    let ref_z = clamp(dist / max(light_rad, 0.05), 0.0, 1.0) - slope_bias;
    let quality = scene.sky_environment.w;
    let texel = 1.0 / 2048.0;
    let base_angle = ign_noise(clip_xy + vec2<f32>(31.0, 17.0)) * 6.2831853;
    let spread = clamp(1.1 + (dist / max(light_rad, 1.0)) * 2.4, 1.1, 3.6) * texel;
    if (abs(d.z) < 0.08) {
        let vf = sample_dp_hemi(d, true, ref_z, spread, base_angle, quality);
        let vb = sample_dp_hemi(d, false, ref_z, spread, base_angle, quality);
        return mix(vb, vf, smoothstep(-0.08, 0.08, d.z));
    }
    return sample_dp_hemi(d, d.z >= 0.0, ref_z, spread, base_angle, quality);
}

// Mandato 44 WS01: Exact segment-AABB intersection test across up to 16 dynamic wall, floor & door GI occluders.
fn gi_segment_occluded(p0: vec3<f32>, p1: vec3<f32>) -> bool {
    let dir = p1 - p0;
    let seg_len = length(dir);
    if (seg_len < 0.08) {
        return false;
    }
    let inv_d = vec3<f32>(1.0) / select(dir, vec3<f32>(1e-6), abs(dir) < vec3<f32>(1e-6));
    for (var o = 0u; o < 16u; o = o + 1u) {
        if (scene.gi_occ_min[o].w < 0.5) {
            break;
        }
        let bmin = scene.gi_occ_min[o].xyz;
        let bmax = scene.gi_occ_max[o].xyz;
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

fn decode_probe_axis(code: f32) -> vec3<f32> {
    let c = i32(round(code));
    if (c == 1) { return vec3<f32>(1.0, 0.0, 0.0); }
    if (c == 2) { return vec3<f32>(-1.0, 0.0, 0.0); }
    if (c == 3) { return vec3<f32>(0.0, 1.0, 0.0); }
    if (c == 4) { return vec3<f32>(0.0, -1.0, 0.0); }
    if (c == 5) { return vec3<f32>(0.0, 0.0, 1.0); }
    if (c == 6) { return vec3<f32>(0.0, 0.0, -1.0); }
    return vec3<f32>(0.0, 0.0, 0.0);
}

// Mandato 44 WS01/WS02: Scalable 32-Probe World-Space Multi-Bounce Dynamic GI Volume (physically energy-conserving, zero arbitrary white-point hack).
fn eval_world_dynamic_gi(world_pos: vec3<f32>, normal: vec3<f32>) -> vec3<f32> {
    var total_gi = vec3<f32>(0.0);
    for (var k = 0u; k < 32u; k = k + 1u) {
        let pr = scene.gi_probe_pos_rad[k];
        if (pr.w <= 0.05) {
            break;
        }
        let to_p = pr.xyz - world_pos;
        let dist2 = dot(to_p, to_p);
        let max_r = pr.w;
        if (dist2 < 0.002 || dist2 >= max_r * max_r) {
            continue;
        }
        let inv_dist = inverseSqrt(dist2);
        let wi = to_p * inv_dist;
        let ndl_gi = max(dot(normal, wi), 0.0);
        if (ndl_gi <= 0.001) {
            continue;
        }
        let cn = scene.gi_probe_col_nrm[k];
        var emitter_cos = 1.0;
        if (cn.w >= 0.5) {
            let p_axis = decode_probe_axis(cn.w);
            emitter_cos = max(dot(p_axis, -wi), 0.0);
            if (emitter_cos <= 0.001) {
                continue;
            }
        }
        let q2 = clamp(dist2 / (max_r * max_r), 0.0, 1.0);
        let one_m_q2 = 1.0 - q2;
        let atten = (one_m_q2 * one_m_q2) / (1.0 + dist2 * 0.35);
        // Mandato 48 WS03: Complementary near-field fade when screen-space `local_bounce` (bit 128) is active
        // so near-field bounce (`0..1.55m`) is never double-counted between screen-space and world probes.
        let screen_bounce_on = (u32(scene.grading_gain_flags.w + 0.5) & 128u) != 0u && scene.gi_px.w >= 1.5;
        let far_w = select(1.0, smoothstep(0.45, 1.55, dist2 * inv_dist), screen_bounce_on);
        let w_unocc = ndl_gi * emitter_cos * atten * far_w;
        let peak = max(cn.x, max(cn.y, cn.z));
        if (peak * w_unocc <= 0.008) {
            continue;
        }
        if (gi_segment_occluded(world_pos + normal * 0.04, pr.xyz)) {
            continue;
        }
        total_gi += cn.xyz * w_unocc;
    }
    return total_gi;
}

// Off-Screen World-Space GI Specular Cone Fallback:
// Intersects the specular reflection cone `(world_pos, refl_dir, roughness)` against visible 3D world-space
// bounce probes (occluded by walls/doors) so indoor glossy floors, tables, and metals reflect warm off-screen
// walls and lamps instead of leaking infinite outdoor sky when SSR rays exit the screen!
fn eval_world_specular_gi_cone(world_pos: vec3<f32>, refl_dir: vec3<f32>, roughness: f32) -> vec4<f32> {
    var spec_acc = vec3<f32>(0.0);
    var weight_acc = 0.0;
    let r2 = max(roughness * roughness, 0.015);
    for (var k = 0u; k < 4u; k = k + 1u) {
        let pr = scene.gi_probe_pos_rad[k];
        if (pr.w <= 0.05) {
            break;
        }
        let to_p = pr.xyz - world_pos;
        let dist2 = dot(to_p, to_p);
        let max_r = pr.w * 1.25;
        if (dist2 < 0.01 || dist2 >= max_r * max_r) {
            continue;
        }
        let inv_dist = inverseSqrt(dist2);
        let dir_p = to_p * inv_dist;
        let align = max(dot(refl_dir, dir_p), 0.0);
        if (align <= 0.20) {
            continue;
        }
        let cn = scene.gi_probe_col_nrm[k];
        var emit_w = 1.0;
        if (cn.w >= 0.5) {
            let p_axis = decode_probe_axis(cn.w);
            emit_w = max(dot(p_axis, -dir_p), 0.0);
            if (emit_w <= 0.01) {
                continue;
            }
        }
        if (gi_segment_occluded(world_pos + refl_dir * 0.05, pr.xyz)) {
            continue;
        }
        // Fast rational GGX-SG lobe (eliminates 4x transcendental pow() per fragment!)
        let a2 = align * align;
        let lobe = (a2 * a2) / (r2 + (1.0 - a2) * 1.45 + 0.02);
        let q2 = clamp(dist2 / (max_r * max_r), 0.0, 1.0);
        let one_m_q2 = 1.0 - q2;
        let att = (one_m_q2 * one_m_q2) / (1.0 + dist2 * 0.22);
        let w = min(lobe, 6.0) * emit_w * att;
        spec_acc += cn.xyz * (w * 1.55);
        weight_acc += w;
    }
    let cov = clamp(weight_acc * 0.85, 0.0, 0.68);
    let col = select(vec3<f32>(0.0), spec_acc / max(weight_acc, 0.05), weight_acc > 0.001);
    return vec4<f32>(col, cov);
}

var<private> surface: SurfaceOutput;

@fragment
fn fs_hdr(in: VsOut, @builtin(front_facing) front: bool) -> SurfaceOutput {
    surface.normal_rough = vec4<f32>(0.5,0.5,1.0,1.0);
    surface.environment = vec4<f32>(0.0,0.0,0.0,1.0);
    surface.specular = vec4<f32>(0.0);
    surface.diffuse = vec4<f32>(0.0);
    let color = shade_surface(in, front);
    surface.color = color;
    return surface;
}

@fragment
fn fs_main(in: VsOut, @builtin(front_facing) front_facing: bool) -> @location(0) vec4<f32> {
    return shade_surface(in, front_facing);
}

fn shade_surface(in: VsOut, front_facing: bool) -> vec4<f32> {
    let mode = u32(scene.mode_snap.x + 0.5);
    let normal_scale = max(max(abs(in.world_normal.x), abs(in.world_normal.y)), abs(in.world_normal.z));
    var n_geom = vec3<f32>(0.0, 1.0, 0.0);
    if (normal_scale > 0.0) {
        n_geom = normalize(in.world_normal / normal_scale);
    }

    // Resolve per-instance properties from Set 1 GPU SSBO when instanced, or from ObjectPush in traditional path (Mandato 11D §4)
    var obj_base_color = obj.base_color;
    var obj_pbr_params = obj.pbr_params;
    var obj_emissive_flags = obj.emissive_flags;
    var alpha_params = obj.alpha_params;
    if (in.inst_id != 0xFFFFFFFFu) {
        let go = gpu_objects[in.inst_id];
        obj_base_color = go.base_color;
        obj_pbr_params = go.pbr_params;
        obj_emissive_flags = go.emissive_flags;
        alpha_params = go.alpha_params;
    }

    // Dynamic shadow-catcher material (`0.001 < base_color.a < 0.05`):
    // Handled BEFORE the `alpha < 0.02` cutout discard so IEEE-754 vertex-color interpolation
    // can NEVER randomly discard striped scanlines on the floor!
    let masked = alpha_params.y > 0.5;
    if (!masked && obj_base_color.a > 0.001 && obj_base_color.a < 0.05) {
        let l = normalize(scene.sun_dir_int.xyz);
        let smooth_dir_vis = sample_shadow_catcher_smooth(in.world_pos, n_geom, l);
        let dir_shadow = (1.0 - smooth_dir_vis) * 0.72;
        var char_contact = 1.0;
        if (scene.character_contact_ao.w > 0.01 && n_geom.y > 0.45) {
            let foot = scene.character_contact_ao.xyz;
            let dy = foot.y - in.world_pos.y;
            if (dy > -0.10 && dy < 2.2) {
                let d_xz = length(in.world_pos.xz - foot.xz);
                let h_fade = exp(-max(dy, 0.0) * 1.35);
                let core_ao = 1.0 - 0.68 * exp(-(d_xz * d_xz) / (0.24 * 0.24)) * h_fade;
                let soft_ao = 1.0 - 0.34 * exp(-(d_xz * d_xz) / (0.62 * 0.62)) * h_fade;
                char_contact = mix(1.0, core_ao * soft_ao, scene.character_contact_ao.w);
            }
        }
        let contact_shadow = (1.0 - char_contact) * 0.85;
        let raw_s = clamp(max(dir_shadow, contact_shadow), 0.0, 1.0);
        let shadow_alpha = smoothstep(0.02, 0.94, raw_s) * 0.74;
        if (shadow_alpha < 0.004) {
            /*EARLY_Z_DISCARD*/ discard;
        }
        return vec4<f32>(0.010, 0.012, 0.020, shadow_alpha);
    }

    let linear_factors = alpha_params.z > 0.5;
    // Mandato 35 WS11: Decode compact per-material texture presence/skip mask from `alpha_params.w`
    // (`bit0=sample_albedo, bit1=skip_normal, bit2=skip_mr, bit3=skip_emissive, bit4=packed_orm_ao`).
    let tex_flags = u32(max(alpha_params.w, 0.0) + 0.5);
    let sample_albedo = !linear_factors || ((tex_flags & 1u) != 0u);
    let skip_normal_tex = (tex_flags & 2u) != 0u;
    let skip_mr_tex = (tex_flags & 4u) != 0u;
    let skip_emissive_tex = (tex_flags & 8u) != 0u;
    let has_packed_orm_ao = (tex_flags & 16u) != 0u;

    let dp1 = dpdx(in.world_pos);
    let dp2 = dpdy(in.world_pos);
    let duv1 = dpdx(in.uv);
    let duv2 = dpdy(in.uv);
    var tex_sample = vec4<f32>(1.0);
    if (sample_albedo) {
        tex_sample = textureSampleBias(albedo_tex, albedo_sampler, in.uv, scene.ground_environment.w);
    }
    let raw_albedo = obj_base_color.rgb * in.color.rgb * tex_sample.rgb;
    let surface_alpha = material_surface_alpha(obj_base_color.a, in.color.a, tex_sample.a);
    if (surface_alpha < select(0.02, alpha_params.x, masked)) {
        /*EARLY_Z_DISCARD*/ discard;
    }
    let alpha = select(surface_alpha, 1.0, masked);

    // Decode live Feature Ablation & A/B Split-Screen flags from GPU uniform!
    let ablation_mask = u32(scene.grading_gain_flags.w + 0.5);
    let enable_normal_maps = (ablation_mask & 1u) != 0u;
    let enable_contact_shadows = (ablation_mask & 2u) != 0u;
    let enable_environment_reflections = (ablation_mask & 4u) != 0u;
    let enable_gi_bounce = (ablation_mask & 8u) != 0u;
    let enable_anti_tiling = (ablation_mask & 32u) != 0u;
    let enable_editor_floor_grid = (ablation_mask & 64u) != 0u;
    let ab_split_x = scene.grading_gamma_ab.w;
    let is_ab_legacy_left = ab_split_x >= 0.0 && in.clip_pos.x < ab_split_x;

    // Tangent-space Normal Map perturbation (skipped completely when material has no normal map!)
    let gi_quality = scene.gi_px.w;
    var n = n_geom;
    if (enable_normal_maps && !skip_normal_tex && !is_ab_legacy_left) {
        let mip_scale = exp2(scene.ground_environment.w);
        let texel = textureSampleGrad(normal_tex, normal_sampler, in.uv, duv1 * mip_scale, duv2 * mip_scale).rgb;
        let map_normal = decode_material_normal(texel);
        if (any(abs(map_normal.xy) > vec2<f32>(0.004))
            && max(max(abs(duv1.x), abs(duv1.y)), max(abs(duv2.x), abs(duv2.y))) <= 0.25)
        {
            n = perturb_material_normal(n_geom, map_normal, dp1, dp2, duv1, duv2);
        }
    }

    // Metallic-Roughness Map (glTF 2.0: R=ORM AO, G=Roughness, B=Metallic) & Emissive Map (skipped when absent!)
    // M49 Anime PBR safety: glTF 2.0 exports metallicFactor=1.0, roughnessFactor=1.0 whenever an ORM map is referenced;
    // if the ORM texture is not yet resident (`skip_mr_tex`), default to dielectric (B=0.0, G=0.78) instead of 100% chrome!
    var mr_sample = select(
        vec4<f32>(1.0),
        vec4<f32>(1.0, 0.78, 0.0, 1.0),
        skip_mr_tex && obj_pbr_params.x >= 0.99 && obj_pbr_params.y >= 0.99,
    );
    if (!skip_mr_tex) {
        mr_sample = textureSampleBias(mr_tex, mr_sampler, in.uv, scene.ground_environment.w);
    }
    var emissive_sample = vec3<f32>(1.0);
    if (!skip_emissive_tex) {
        emissive_sample = textureSampleBias(emissive_tex, emissive_sampler, in.uv, scene.ground_environment.w).rgb;
    }

    // Convert sRGB albedo to true Linear light space for photorealistic PBR contrast!
    let albedo = material_albedo(obj_base_color.rgb, in.color.rgb, tex_sample.rgb, linear_factors);

    // 1 = Unlit viewport mode OR Material Unlit shading model
    let tm_id = u32(floor(max(scene.sun_color_sh.w, 0.0) / 10.0));
    let shading_model = u32(obj_emissive_flags.w + 0.5);
    if (shading_model == VFX_SHADING_MODEL) {
        // Advanced Multi-Mode Procedural VFX Shader (§7 Fire, §8 Anime/SDF/Ribbons/Beams, §15 Soft Fade & Decals)
        // `in.world_normal.x` = vfx_mode (0..7), `in.world_normal.y` = variant/temp, `in.world_normal.z` = phase/rot
        let vfx_mode = u32(clamp(in.world_normal.x, 0.0, 7.0) + 0.5);
        let centered = in.uv * 2.0 - vec2<f32>(1.0, 1.0);
        let r_len = length(centered);
        let t_anim = scene.mode_snap.z;
        let cam_dist = length(in.world_pos - scene.cam_pos_exp.xyz);
        // Near-camera soft depth fade prevents harsh clipping when flying through smoke/fire/auras (§15)
        let near_fade = clamp((cam_dist - 0.18) / 0.45, 0.0, 1.0);

        var p_alpha = 0.0;
        var hdr_rgb = srgb_to_linear(in.color.rgb);

        if (vfx_mode == 1u) {
            // Mode 1: Realistic Curl-Turbulent Blackbody Fire Tongue (§7)
            let v_up = 1.0 - in.uv.y; // 0 at base -> 1 at flame tip
            let scroll = t_anim * 5.2 + in.world_normal.z * 6.28;
            let curl1 = sin(centered.x * 4.8 + scroll + in.world_pos.y * 3.2) * 0.22 * (0.35 + v_up);
            let curl2 = cos(centered.y * 7.5 - scroll * 1.35 + in.world_pos.x * 4.1) * 0.14 * v_up;
            let taper = max(1.0 - v_up * 0.68, 0.18);
            let flame_d = abs(centered.x + curl1 + curl2) / taper + max(abs(centered.y) - 0.15, 0.0) * 0.72;
            let mask = pow(clamp(1.0 - flame_d, 0.0, 1.0), 1.45) * (1.0 - pow(v_up, 2.6));
            p_alpha = clamp(in.color.a * mask * near_fade, 0.0, 1.0);
            // Hot white-yellow inner core -> orange mid -> deep ember rim
            let core_heat = pow(clamp(1.0 - flame_d * 1.25, 0.0, 1.0), 2.8) * (1.0 - v_up * 0.55);
            hdr_rgb = hdr_rgb * (1.15 + core_heat * 2.8) + vec3<f32>(1.0, 0.92, 0.68) * (core_heat * 1.65);
        } else if (vfx_mode == 2u) {
            // Mode 2: Anime Cel-Stepped Slash / Dual-Socket Weapon Ribbon Trail (§8, §15)
            let edge_v = 1.0 - abs(centered.y);
            let streak = 0.75 + 0.25 * sin(in.uv.x * 22.0 - t_anim * 18.0);
            let cel_core = smoothstep(0.58, 0.88, edge_v * streak);
            let rim = smoothstep(0.08, 0.45, edge_v);
            p_alpha = clamp(in.color.a * rim * (1.0 - in.uv.x * 0.82) * near_fade, 0.0, 1.0);
            hdr_rgb = hdr_rgb * (1.2 + cel_core * 2.4) + vec3<f32>(0.95, 0.98, 1.0) * (cel_core * 1.35);
        } else if (vfx_mode == 3u) {
            // Mode 3: High-Voltage Electric Arc & Continuous Mega Energy Beam (§6, §8)
            let jitter = sin(in.uv.x * 34.0 - t_anim * 28.0) * 0.08;
            let d_axis = abs(centered.y + jitter);
            let core = exp(-d_axis * 9.5);
            let corona = pow(clamp(1.0 - d_axis, 0.0, 1.0), 2.0);
            p_alpha = clamp(in.color.a * (corona * 0.85 + core) * near_fade, 0.0, 1.0);
            hdr_rgb = hdr_rgb * (1.4 + corona * 1.8) + vec3<f32>(0.92, 0.97, 1.0) * (core * 3.2);
        } else if (vfx_mode == 4u) {
            // Mode 4: Analytical SDF Shockwave Ring & Rotating Anime Magic Circle (§8)
            let ring_outer = abs(r_len - 0.82);
            let ring_inner = abs(r_len - 0.54);
            var sdf_mask = exp(-ring_outer * 18.0) + 0.55 * exp(-ring_inner * 22.0) * clamp(in.world_normal.y, 0.0, 1.0);
            if (in.world_normal.y > 0.5 && r_len < 0.84) {
                let ang = atan2(centered.y, centered.x) + t_anim * 1.2;
                let spokes = pow(abs(cos(ang * 3.0)), 14.0) * step(0.18, r_len);
                let runes = step(0.65, sin(ang * 12.0)) * exp(-abs(r_len - 0.68) * 26.0);
                sdf_mask = sdf_mask + (spokes * 0.65 + runes * 0.85);
            }
            p_alpha = clamp(in.color.a * sdf_mask * near_fade, 0.0, 1.0);
            hdr_rgb = hdr_rgb * (1.35 + sdf_mask * 2.1);
        } else if (vfx_mode == 5u) {
            // Mode 5: Crisp Directional Spark / Ember / Rain Streak
            let d_capsule = length(vec2<f32>(centered.x * 2.1, centered.y));
            let spark = pow(clamp(1.0 - d_capsule, 0.0, 1.0), 2.2);
            p_alpha = clamp(in.color.a * spark * near_fade, 0.0, 1.0);
            hdr_rgb = hdr_rgb * (1.5 + pow(spark, 2.0) * 2.6);
        } else if (vfx_mode == 6u) {
            // Mode 6: Surface Scorch / Impact Crack / Liquid Decal (§12, §15)
            let ang = atan2(centered.y, centered.x);
            let jag = 0.12 * sin(ang * 7.0) + 0.07 * cos(ang * 13.0);
            let d_dec = clamp(r_len + jag, 0.0, 1.0);
            var dec_mask = pow(1.0 - d_dec, 1.4);
            if (in.world_normal.y > 0.5 && in.world_normal.y < 1.5) {
                let cracks = pow(abs(sin(ang * 5.0 + r_len * 4.0)), 18.0) * (1.0 - r_len);
                dec_mask = clamp(dec_mask * 0.55 + cracks * 1.25, 0.0, 1.0);
            }
            p_alpha = clamp(in.color.a * dec_mask, 0.0, 1.0);
        } else if (vfx_mode == 7u) {
            // Mode 7: Anime Speed-Line Spike & Spatial Distortion Shimmer (§8)
            let spike = pow(clamp(1.0 - abs(centered.x) * 3.0, 0.0, 1.0), 1.8) * (1.0 - abs(centered.y));
            p_alpha = clamp(in.color.a * spike * near_fade, 0.0, 1.0);
            hdr_rgb = hdr_rgb * (1.6 + spike * 2.2);
        } else {
            // Mode 0: Soft Volumetric Glow / Smoke / Atmospheric Wisp
            let wisp = sin(centered.x * 5.2 + t_anim * 3.2 + in.world_pos.y * 4.0)
                     * cos(centered.y * 4.8 - t_anim * 2.6 + in.world_pos.x * 3.5) * 0.14;
            let dist = clamp(r_len + wisp, 0.0, 1.0);
            let radial = pow(max(1.0 - dist, 0.0), 1.85);
            p_alpha = clamp(in.color.a * radial * near_fade, 0.0, 1.0);
            let core_boost = 1.0 + pow(max(1.0 - dist, 0.0), 3.5) * 1.45;
            hdr_rgb = hdr_rgb * core_boost;
        }

        if (p_alpha < 0.015) {
            /*EARLY_Z_DISCARD*/ discard;
        }
        if (HDR_TARGET && mode == 0u) { return vec4<f32>(hdr_rgb, p_alpha); }
        let exposed = hdr_rgb * pc_exp_or_default(scene.cam_pos_exp.w);
        return vec4<f32>(linear_to_srgb(apply_tonemap(exposed, tm_id)), p_alpha);
    }
    if (shading_model == 5u) {
        // Procedural Atmospheric Sky Dome (Night Starfield + Luminous Moon + Drifting Clouds + Horizon Glow!)
        let d = normalize(in.world_pos - scene.cam_pos_exp.xyz);
        let up = clamp(d.y, -0.1, 1.0);
        let h_pow = pow(clamp(up, 0.0, 1.0), 0.55);
        let t = scene.mode_snap.z;

        let is_night = clamp(1.0 - (scene.sun_dir_int.w - 0.35) * 1.1, 0.0, 1.0);
        // Deep clear nocturnal Palermo midnight sky (zero milky fog!)
        let n_zenith = vec3<f32>(0.005, 0.008, 0.032);
        let n_mid = vec3<f32>(0.018, 0.020, 0.075);
        let n_horiz = vec3<f32>(0.065, 0.032, 0.125);
        let night_sky = mix(mix(n_horiz, n_mid, smoothstep(0.0, 0.22, up)), n_zenith, smoothstep(0.16, 0.78, h_pow));

        // Day palette fallback for daytime projects
        let day_sky = mix(vec3<f32>(0.62, 0.78, 0.96), srgb_to_linear(scene.sky_gi.xyz) * 1.15, h_pow);
        var sky = mix(day_sky, night_sky, is_night);

        // Subtle dark drifting night clouds (kept sparse so the starfield shines brightly!)
        if (up > 0.02) {
            let uv_c = d.xz / (up + 0.25);
            let c1 = sin(uv_c.x * 1.35 + t * 0.018) * cos(uv_c.y * 1.25 - t * 0.014);
            let c2 = sin((uv_c.x * 2.8 - uv_c.y * 2.3) + t * 0.028) * 0.5;
            let cloud = smoothstep(0.45, 0.95, (c1 + c2) * 0.5 + 0.32) * smoothstep(0.02, 0.22, up) * (1.0 - smoothstep(0.48, 0.90, up) * 0.65);
            let cloud_night = vec3<f32>(0.06, 0.045, 0.14);
            let cloud_col = mix(vec3<f32>(0.92, 0.94, 0.98), cloud_night, is_night);
            sky = mix(sky, cloud_col, cloud * 0.35);
        }

        // Rich 2-layer twinkling nocturnal Starfield (fine stars + bright constellation stars!)
        if (is_night > 0.2 && up > 0.03) {
            let horiz_fade = smoothstep(0.03, 0.16, up) * is_night;
            // Layer 1: bright crisp stars
            let sg1 = floor(d * 145.0);
            let sf1 = fract(d * 145.0) - vec3<f32>(0.5);
            let sh1 = fract(sin(dot(sg1, vec3<f32>(12.9898, 78.233, 37.719))) * 43758.5453);
            if (sh1 > 0.965) {
                let d_dot = clamp(1.0 - length(sf1) * 2.4, 0.0, 1.0);
                let tw = 0.65 + 0.35 * sin(t * 2.8 + sh1 * 900.0);
                let sb = smoothstep(0.965, 0.996, sh1) * d_dot * d_dot * tw * horiz_fade;
                let st = mix(vec3<f32>(0.76, 0.88, 1.0), vec3<f32>(1.0, 0.94, 0.78), fract(sh1 * 73.1));
                sky = sky + st * sb * 3.4;
            }
            // Layer 2: dense sparkling background stars
            let sg2 = floor(d * 290.0);
            let sh2 = fract(sin(dot(sg2, vec3<f32>(41.231, 19.713, 83.417))) * 29431.7123);
            if (sh2 > 0.982) {
                let tw2 = 0.55 + 0.45 * sin(t * 3.6 + sh2 * 600.0);
                let sb2 = smoothstep(0.982, 0.998, sh2) * tw2 * horiz_fade;
                sky = sky + vec3<f32>(0.85, 0.90, 1.0) * sb2 * 1.9;
            }
        }

        // Full Moon disc + Lunar Corona (visible above Piazza Noce's skyline!)
        let moon_dir = normalize(vec3<f32>(0.42, 0.25, 0.87));
        let cel_dir = mix(normalize(scene.sun_dir_int.xyz), moon_dir, is_night);
        let cos_m = max(dot(d, cel_dir), 0.0);
        let halo = pow(cos_m, 18.0) * 0.22 + pow(cos_m, 110.0) * 0.72;
        let disc = smoothstep(0.9986, 0.9993, cos_m);
        let cel_col = mix(vec3<f32>(1.0, 0.92, 0.72), vec3<f32>(0.92, 0.95, 1.0), is_night);
        sky = sky + cel_col * (halo * 0.80 + disc * 2.6);

        if (HDR_TARGET && mode == 0u) { return vec4<f32>(sky, 1.0); }
        return vec4<f32>(linear_to_srgb(apply_tonemap(sky * pc_exp_or_default(scene.cam_pos_exp.w), tm_id)), 1.0);
    }
    if (mode == 1u || shading_model == 1u) {
        if (mode == 20u) { return vec4<f32>(0.5, 0.5, 1.0, 1.0); }
        let unlit_emissive = select(vec3<f32>(1.0), emissive_sample, linear_factors);
        let unlit_col = (albedo + material_emissive(obj_emissive_flags.xyz, unlit_emissive, obj_pbr_params.z, linear_factors)) * pc_exp_or_default(scene.cam_pos_exp.w);
        if (HDR_TARGET && mode == 0u) { return vec4<f32>(unlit_col / pc_exp_or_default(scene.cam_pos_exp.w), alpha); }
        return vec4<f32>(linear_to_srgb(apply_tonemap(unlit_col, tm_id)), alpha);
    }
    // 2 = Wireframe
    if (mode == 2u) {
        return vec4<f32>(0.22, 0.88, 1.0, 1.0);
    }
    // 4 = World Normals
    if (mode == 4u) {
        return vec4<f32>(n * 0.5 + 0.5, 1.0);
    }
    // 5 = Depth Buffer visualization
    if (mode == 5u) {
        let d = clamp(in.clip_pos.z * 20.0, 0.0, 1.0);
        let vis = 1.0 - d;
        return vec4<f32>(vis, vis, vis, 1.0);
    }

    // Lit (0), LightingOnly (3), GiOnly (6), AoOnly (7), BaseColor (8), Metallic (9), Roughness (10), DirectLighting (11), LightComplexity (12)
    var base_albedo = select(albedo, vec3<f32>(0.48, 0.48, 0.48), mode == 3u);
    let metallic = clamp(obj_pbr_params.x * mr_sample.b, 0.0, 1.0);
    var roughness = clamp(obj_pbr_params.y * mr_sample.g, 0.045, 1.0);
    let orm_ao = select(1.0, clamp(mr_sample.r, 0.08, 1.0), has_packed_orm_ao);
    let mat_ao = clamp(obj_pbr_params.w * orm_ao, 0.08, 1.0);

    // Diagnostic Buffer Views (UE5 Buffer Visualization!)
    if (mode == 8u) {
        return vec4<f32>(select(raw_albedo, material_linear_to_srgb(albedo), linear_factors), 1.0);
    }
    if (mode == 9u) {
        return vec4<f32>(vec3<f32>(metallic), 1.0);
    }
    if (mode == 10u) {
        return vec4<f32>(vec3<f32>(roughness), 1.0);
    }

    // Real-time Animated Water / Liquid Wave Normals (when translucent + low roughness)
    if (alpha < 0.92 && roughness < 0.18 && n_geom.y > 0.6) {
        let t_w = scene.mode_snap.z * 1.4;
        let wx = sin(in.world_pos.x * 2.3 + t_w) * cos(in.world_pos.z * 1.9 - t_w * 0.7);
        let wz = cos(in.world_pos.z * 2.7 + t_w * 1.1) * sin(in.world_pos.x * 1.6 + t_w * 0.5);
        n = normalize(n + vec3<f32>(wx * 0.09, 0.0, wz * 0.09));
    }

    // Mandato 58 WS117–WS123: Porosity-aware dynamic surface wetness, upward puddles with rain ripples, and snow accumulation
    let w_wet = scene.dragon_weather_params.x;
    let w_puddle = scene.dragon_weather_params.y;
    let w_snow = scene.dragon_weather_params.z;
    if (w_wet > 0.01 && shading_model != 3u) {
        let porosity = (1.0 - metallic) * clamp(roughness, 0.15, 1.0);
        let wet_up = clamp(n_geom.y * 0.65 + 0.35, 0.0, 1.0);
        let wet_eff = w_wet * wet_up;
        base_albedo = base_albedo * mix(1.0, 0.64, wet_eff * porosity);
        roughness = mix(roughness, max(roughness * 0.32, 0.08), wet_eff * (0.35 + 0.65 * porosity));
        if (w_puddle > 0.02 && n_geom.y > 0.86) {
            let p_n = ds_value_noise3(vec3<f32>(in.world_pos.x * 0.28, 0.0, in.world_pos.z * 0.28));
            let puddle_mask = smoothstep(0.62 - w_puddle * 0.36, 0.78 - w_puddle * 0.28, p_n) * w_puddle;
            if (puddle_mask > 0.02) {
                roughness = mix(roughness, 0.055, puddle_mask);
                let t_r = scene.mode_snap.z * 5.2;
                let rip_x = sin(in.world_pos.x * 11.0 + t_r) * cos(in.world_pos.z * 9.5 - t_r * 0.8);
                let rip_z = cos(in.world_pos.z * 10.5 + t_r * 1.1) * sin(in.world_pos.x * 8.5 + t_r * 0.6);
                n = normalize(mix(n, normalize(vec3<f32>(rip_x * 0.045, 1.0, rip_z * 0.045)), puddle_mask * 0.75));
            }
        }
    }
    if (w_snow > 0.02 && n_geom.y > 0.58 && shading_model != 3u) {
        let snow_n = ds_value_noise3(in.world_pos * 0.45);
        let snow_mask = smoothstep(0.58, 0.84, n_geom.y) * smoothstep(0.35, 0.75, snow_n + w_snow * 0.55) * w_snow;
        base_albedo = mix(base_albedo, vec3<f32>(0.88, 0.92, 0.98), snow_mask * 0.85);
        roughness = mix(roughness, 0.42, snow_mask * 0.75);
    }

    let l = normalize(scene.sun_dir_int.xyz);
    let v = normalize(scene.cam_pos_exp.xyz - in.world_pos);
    // WS42 fix: guard half-vector normalization when l == -v (backlit grazing) to prevent NaN.
    let hv_sun = l + v;
    let h = select(n, normalize(hv_sun), dot(hv_sun, hv_sun) > 1e-8);

    let ndl = max(dot(n, l), 0.0);
    let ndh = max(dot(n, h), 0.0);
    let ndv = max(dot(n, v), 0.001);
    let hdv = max(dot(h, v), 0.0);

    // Physical Cook-Torrance GGX Microfacet Direct Sun Lighting + Kaplanyan Specular Anti-Aliasing (§9)
    // Human skin (shading_model == 3 Subsurface) uses dielectric F0 = 0.028 (IOR ~1.40) and natural micro-roughness floor!
    let is_skin = shading_model == 3u;
    let is_aniso = shading_model == 7u;
    let is_sheen = shading_model == 8u;
    let is_iridescent = shading_model == 9u || shading_model == 12u;
    let is_transmissive = shading_model == 10u;
    let is_foliage = shading_model == 11u;
    let base_rough = select(roughness, max(roughness, 0.58), is_skin);
    let dndu = dpdx(n);
    let dndv = dpdy(n);
    let spec_aa_var = min(0.25 * (dot(dndu, dndu) + dot(dndv, dndv)), 0.16);
    // Mandato 41 WS12: Toksvig + Kaplanyan combined specular anti-aliasing
    let toksvig_len = clamp(1.0 - spec_aa_var * 1.5, 0.5, 1.0);
    let toksvig_r = toksvig_roughness_aa(base_rough, toksvig_len);
    let eff_roughness = clamp(max(sqrt(base_rough * base_rough + spec_aa_var), toksvig_r), 0.045, 1.0);
    if (mode == 20u) {
        // Keep alpha at one: it controls the forward pipeline's blending.
        // RG octahedral world normal, B effective GGX roughness. Exclude StylizedAnime (4u) from SSR mirror glitter!
        if (alpha < 0.999 || is_transmissive || is_foliage || shading_model == 4u) {
            return vec4<f32>(0.5, 0.5, 1.0, 1.0);
        }
        let unit_l1 = n / max(abs(n.x) + abs(n.y) + abs(n.z), 1e-6);
        let signs = select(vec2<f32>(-1.0), vec2<f32>(1.0), unit_l1.xy >= vec2<f32>(0.0));
        let oct = select(unit_l1.xy, (vec2<f32>(1.0) - abs(unit_l1.yx)) * signs, unit_l1.z < 0.0);
        return vec4<f32>(oct * 0.5 + vec2<f32>(0.5), eff_roughness, 1.0);
    }
    let dielectric = select(vec3<f32>(0.04), vec3<f32>(0.028), is_skin);
    let base_f0 = mix(dielectric, base_albedo, metallic);
    // Mandato 35 WS08/WS11: Evaluate thin-film iridescence with `hdv` ONLY on iridescent materials (`sm = 9/12`).
    var f0 = base_f0;
    if (is_iridescent) {
        let irid_tint = eval_thin_film_iridescence(hdv, 420.0, 1.38);
        f0 = mix(base_f0, irid_tint, 0.55);
    }
    let f_sun = f_schlick(hdv, f0);
    let split_ab = approx_ggx_directional_albedo(ndv, eff_roughness);
    let ms_comp = turquin_multiscatter_comp(ndv, eff_roughness, f0);
    var spec_sun: vec3<f32>;
    if (is_aniso) {
        // Mandato 35 WS08/WS10: Continuous UV-derived tangent frame + height-correlated anisotropic Smith visibility.
        let dp2perp = cross(dp2, n);
        let dp1perp = cross(n, dp1);
        let raw_t = dp2perp * duv1.x + dp1perp * duv2.x;
        var t_vec: vec3<f32>;
        if (dot(raw_t, raw_t) > 1e-10) {
            t_vec = normalize(raw_t - n * dot(n, raw_t));
        } else {
            // Frisvad/Duff continuous orthonormal basis fallback (zero seam!)
            let sgn = select(-1.0, 1.0, n.z >= 0.0);
            let a_ob = -1.0 / (sgn + n.z);
            let b_ob = n.x * n.y * a_ob;
            t_vec = normalize(vec3<f32>(1.0 + sgn * n.x * n.x * a_ob, sgn * b_ob, -sgn * n.x));
        }
        let b_vec = cross(n, t_vec);
        let d_aniso = d_ggx_aniso(ndh, dot(t_vec, h), dot(b_vec, h), eff_roughness, 0.72);
        let v_aniso = v_smith_ggx_aniso(
            ndv, max(ndl, 0.001), dot(t_vec, v), dot(b_vec, v), dot(t_vec, l), dot(b_vec, l), eff_roughness, 0.72
        );
        spec_sun = (d_aniso * v_aniso * f_sun) * ms_comp;
    } else {
        let d_term = d_ggx(ndh, eff_roughness);
        let v_term = v_smith_ggx_correlated(ndv, max(ndl, 0.001), eff_roughness);
        spec_sun = (d_term * v_term * f_sun) * ms_comp;
    }
    // Mandato 34 WS07: Estevez & Kulla Charlie sheen lobe live in Raster for velvet/cloth (shading_model 8).
    var sheen_atten = 1.0;
    if (is_sheen) {
        let sheen_d = d_charlie_sheen(ndh, clamp(eff_roughness * 0.75, 0.15, 0.85));
        let sheen_vis = 1.0 / max(4.0 * (ndl + ndv - ndl * ndv), 0.05);
        let sheen_tint = mix(base_albedo, vec3<f32>(1.0), 0.45);
        spec_sun = spec_sun * 0.85 + sheen_tint * (sheen_d * sheen_vis * 0.35);
        sheen_atten = 0.82;
    }
    // Mandato 48 WS04: Kulla & Conty (2017) reciprocal hemispherical specular-diffuse energy coupling!
    let e_spec_v = compensated_ibl(split_ab, dielectric);
    let e_spec_l = compensated_ibl(approx_ggx_directional_albedo(max(ndl, 0.001), eff_roughness), dielectric);
    let e_avg_diel = dielectric + (vec3<f32>(1.0) - dielectric) * (1.0 / 21.0);
    let kd_sun = ((vec3<f32>(1.0) - e_spec_v) * (vec3<f32>(1.0) - e_spec_l) / max(vec3<f32>(1.0) - e_avg_diel, vec3<f32>(0.05))) * (1.0 - metallic);
    // Mandato 48 WS04: Energy-normalized Frostbite/Burley diffuse BRDF
    let burley_factor = burley_diffuse_brdf(ndv, max(ndl, 0.001), hdv, eff_roughness);
    var diff_sun = kd_sun * base_albedo * burley_factor * ndl * sheen_atten;
    var sss_contrib = vec3<f32>(0.0);
    // The GGX lobe already contains Fresnel. Avoid amplifying it again at grazing angles.
    if (is_transmissive) { diff_sun *= 0.15; }

    // Subsurface Scattering dermis wrap & warm blood-scatter terminator (shading_model == 3)
    if (is_skin) {
        let raw_ndl = dot(n, l);
        let wrap = max((raw_ndl + 0.42) / 1.42, 0.0);
        let terminator = smoothstep(-0.38, 0.12, raw_ndl) * (1.0 - smoothstep(0.08, 0.55, raw_ndl));
        let sss_warm = vec3<f32>(0.96, 0.32, 0.20) * terminator * 0.28;
        let back_scatter = pow(max(dot(v, -l), 0.0), 3.0) * vec3<f32>(0.92, 0.28, 0.18) * 0.22;
        sss_contrib = kd_sun * base_albedo * (1.0 / PI) * (sss_warm + back_scatter);
        diff_sun = kd_sun * base_albedo * (1.0 / PI) * vec3<f32>(wrap) + sss_contrib;
    }
    // Mandato 34 WS18: Dedicated TwoSidedFoliage backlit subsurface leaf transmission (shading_model == 11).
    if (is_foliage) {
        let raw_ndl = dot(n, l);
        let wrap_leaf = max((raw_ndl + 0.35) / 1.35, 0.0);
        let trans_lobe = pow(max(dot(v, -l), 0.0), 4.0) * 0.55 + max(-raw_ndl, 0.0) * 0.25;
        let leaf_tint = min(base_albedo * vec3<f32>(0.92, 1.0, 0.68), vec3<f32>(1.0));
        sss_contrib = kd_sun * (leaf_tint * trans_lobe * 0.55) * (1.0 / PI);
        diff_sun = kd_sun * (base_albedo * wrap_leaf * 0.75) * (1.0 / PI) + sss_contrib;
    }

    let sun_casts_sh = (scene.sun_color_sh.w - f32(tm_id) * 10.0) > 0.5;
    let is_thin_translucent_sh = alpha < 0.88 && !masked && (is_transmissive || metallic < 0.25);
    var sh_res: vec2<f32>;
    if (is_thin_translucent_sh) {
        sh_res = sample_shadow_pcf_translucent(in.world_pos, n_geom, l, in.clip_pos.xy);
    } else {
        sh_res = sample_shadow_pcf(in.world_pos, n_geom, l, in.clip_pos.xy);
    }
    let micro_sun = eval_micro_shadow(ndl, mat_ao);
    let cloud_sh = dragon_cloud_shadow(
        in.world_pos,
        l,
        scene.dragon_cloud_params,
        scene.dragon_wind_stars.xy,
        scene.mode_snap.z,
    );
    let shadow_vis = select(1.0, sh_res.x, sun_casts_sh) * mix(1.0, micro_sun, 0.85) * cloud_sh;
    let macro_ao = select(1.0, sh_res.y, sun_casts_sh);
    let horizon_fade = smoothstep(-0.08, 0.08, l.y);
    let sun_col = srgb_to_linear(max(scene.sun_color_sh.xyz, vec3<f32>(0.0)));
    let lightning_boost = vec3<f32>(0.78, 0.88, 1.0) * scene.dragon_weather_params.w * 0.55;
    let sun_radiance = sun_col * scene.sun_dir_int.w * PI * 1.15 * horizon_fade + lightning_boost;
    var direct_diff_acc = diff_sun * sun_radiance * shadow_vis;
    var direct_spec_acc = (spec_sun * ndl) * sun_radiance * shadow_vis;
    sss_contrib = sss_contrib * sun_radiance * shadow_vis;
    var direct = direct_diff_acc + direct_spec_acc;

    // ClearCoat secondary dielectric GGX lobe (shading_model == 2 or 12) with base-layer Fresnel attenuation.
    if (shading_model == 2u || shading_model == 12u) {
        let coat = clear_coat_specular(ndh, hdv, ndv, max(ndl, 0.001));
        let f_coat = 0.04 + 0.96 * pow(1.0 - hdv, 5.0);
        let coat_rad = coat * ndl * sun_radiance * shadow_vis;
        direct_diff_acc = direct_diff_acc * (1.0 - f_coat);
        direct_spec_acc = direct_spec_acc * (1.0 - f_coat) + coat_rad;
        direct = direct_diff_acc + direct_spec_acc;
    }

    // Generic Stylized Anime Character & World Shading (shading_model == 4) — M51-P2 Multi-Domain Anime BRDF:
    // Smoothly differentiates Anime Skin/Face (warm SSS ramp + stabilized face normal), Eyes (dual cornea highlight),
    // Hair (dual-shifted Kajiya-Kay anisotropic tangent bands), Supple Leather, Matte Fabric, and Stylized Metal!
    if (shading_model == 4u) {
        let diel_mask = 1.0 - metallic;
        let warm_skin_hue = clamp((base_albedo.r - base_albedo.g * 1.08) * 6.5, 0.0, 1.0)
                          * clamp((base_albedo.g - base_albedo.b * 1.02) * 8.0, 0.0, 1.0);
        let anime_skin_w = diel_mask * warm_skin_hue * smoothstep(0.62, 0.75, roughness);
        let anime_eye_w = diel_mask * (1.0 - smoothstep(0.08, 0.22, roughness));
        let anime_hair_w = diel_mask * (1.0 - anime_skin_w) * smoothstep(0.38, 0.48, roughness) * (1.0 - smoothstep(0.54, 0.62, roughness));
        let anime_leather_w = diel_mask * (1.0 - anime_skin_w) * (1.0 - anime_hair_w) * smoothstep(0.42, 0.52, roughness) * (1.0 - smoothstep(0.60, 0.72, roughness));
        let anime_cloth_w = diel_mask * (1.0 - anime_skin_w) * smoothstep(0.76, 0.88, roughness);

        // WS13 + M53 Fase 2.1 Anime Face Shading: soften micro-normal chatter on warm skin toward smooth sculptural head curvature
        let n_face_smooth = normalize(mix(n, normalize(vec3<f32>(n_geom.x * 0.72, n_geom.y * 0.62 + 0.16, n_geom.z)), 0.50));
        let n_anime = normalize(mix(n, n_face_smooth, anime_skin_w));
        let raw_ndl_a = dot(n_anime, l);
        // Subsurface wrap on skin keeps cheek/nose transitions soft while clothes/metal stay crisp!
        let wrapped_ndl = clamp((raw_ndl_a + 0.24 * anime_skin_w) / (1.0 + 0.24 * anime_skin_w), 0.0, 1.0);
        let lit_factor = wrapped_ndl * mix(shadow_vis, smoothstep(0.15, 0.85, shadow_vis), anime_skin_w * 0.58);
        let edge_soft = mix(0.048, 0.16, anime_skin_w);
        let cel_ramp = eval_anime_cel_ramp(lit_factor, 0.19, 0.63, edge_soft);

        // Domain-aware shadow tint (Mandato 59 DarkAnimeCinematic):
        // Warm rose-terracotta on skin, deep Midnight Blue (#18283F) on garments, high-contrast Obsidian on metal.
        let base_sh_tint = mix(vec3<f32>(0.24, 0.28, 0.42), vec3<f32>(0.16, 0.19, 0.30), metallic);
        let skin_sh_tint = vec3<f32>(0.62, 0.41, 0.37);
        let shadow_tint = mix(base_sh_tint, skin_sh_tint, anime_skin_w);
        // Subtle subsurface terminator blush band on skin shadow boundary
        let sss_band = anime_skin_w * smoothstep(0.08, 0.36, lit_factor) * (1.0 - smoothstep(0.36, 0.70, lit_factor));
        let sss_glow = base_albedo * vec3<f32>(0.24, 0.08, 0.06) * sss_band;
        // Prevent bright daylight washout on pale clothes & faces
        let lit_gain = mix(0.95, 0.89, anime_skin_w);

        // Mandato 59 WS065: Black Clothing Fidelity — preserve crisp Obsidian/Charcoal micro-fold contrast
        // on dark jackets/boots/metalhead apparel without plastic sheen or flat black crushing!
        let max_c_a = max(max(base_albedo.r, base_albedo.g), base_albedo.b);
        let min_c_a = min(min(base_albedo.r, base_albedo.g), base_albedo.b);
        let sat_a = (max_c_a - min_c_a) / max(max_c_a, 0.001);
        let is_black_apparel = diel_mask * (1.0 - anime_skin_w) * (1.0 - smoothstep(0.08, 0.18, max_c_a));
        let fold_lobe = smoothstep(0.22, 0.78, ndl) * (1.0 - smoothstep(0.0, 0.65, abs(n_anime.y - 0.5)));
        let black_cloth_lift = vec3<f32>(0.028, 0.032, 0.044) * (0.45 + 0.55 * fold_lobe) * is_black_apparel;
        let toon_lit = mix(base_albedo * shadow_tint, base_albedo * lit_gain, cel_ramp) + sss_glow + black_cloth_lift;

        // WS14 Eyes + WS15 Dual-Band Kajiya-Kay Anisotropic Hair + WS16 Leather/Cloth/Metal Specular:
        // Gate hair anisotropy by non-achromatic hair hue + positive `ndh` lobe so dark leather/boots stay deep obsidian!
        let hair_hue_gate = smoothstep(0.20, 0.40, sat_a) * smoothstep(0.02, 0.08, max_c_a);
        let eff_hair_w = anime_hair_w * hair_hue_gate;

        let up_axis = vec3<f32>(0.0, 1.0, 0.0);
        let bitan_a = cross(up_axis, n_anime);
        let strand_t = normalize(select(vec3<f32>(1.0, 0.0, 0.0), cross(n_anime, bitan_a), dot(bitan_a, bitan_a) > 1e-5));
        let tdh1 = dot(strand_t, h) - 0.16;
        let tdh2 = dot(strand_t, h) + 0.10;
        let sin_th1 = sqrt(max(1.0 - tdh1 * tdh1, 0.0));
        let sin_th2 = sqrt(max(1.0 - tdh2 * tdh2, 0.0));
        let hair_ndh_gate = smoothstep(0.48, 0.82, ndh) * smoothstep(0.14, 0.48, lit_factor);
        let hair_spec = (pow(sin_th1, 60.0) * 0.30 + pow(sin_th2, 26.0) * 0.14) * eff_hair_w * hair_ndh_gate;
        let hair_spec_col = (base_albedo * 1.52 + vec3<f32>(0.22, 0.16, 0.11)) * hair_spec;

        let eye_spec = (smoothstep(0.965, 0.988, ndh) * 0.80 + smoothstep(0.88, 0.93, ndh) * 0.16) * anime_eye_w;
        // Tight non-plastic specular on dark leather/boots (WS040/WS064: zero toy/plastic glare)
        let leather_spec = smoothstep(0.90, 0.97, ndh) * 0.042 * anime_leather_w * smoothstep(0.20, 0.60, lit_factor);
        let cloth_sheen = pow(clamp(1.0 - ndv, 0.0, 1.0), 4.8) * 0.024 * anime_cloth_w;
        let metal_spec_s = (smoothstep(0.76, 0.86, ndh) * 0.52 + smoothstep(0.935, 0.975, ndh) * 1.02) * metallic;
        let metal_spec_col = mix(vec3<f32>(1.0), base_albedo + vec3<f32>(0.26), 0.65) * metal_spec_s;

        // Keep all anime specular terms in the same `(1.0 / PI)` radiometric scale as `toon_lit`
        let spec_total = (vec3<f32>(eye_spec + leather_spec + cloth_sheen) + hair_spec_col + metal_spec_col) * shadow_vis;

        // Controlled selective silhouette rim light (WS066: crisp Steel/Moonlight edge on dark apparel, subtle warm edge on skin)
        let vert_rim = 1.0 - smoothstep(0.55, 0.86, abs(n_anime.y));
        let rim_strength = mix(mix(0.16, 0.24, is_black_apparel), 0.07, anime_skin_w);
        let rim_fresnel = pow(clamp(1.0 - ndv, 0.0, 1.0), 3.6) * smoothstep(0.08, 0.44, ndl + 0.20) * rim_strength * vert_rim;
        let rim_tint = mix(vec3<f32>(0.76, 0.86, 1.0), vec3<f32>(1.0, 0.86, 0.76), anime_skin_w);

        // Mandato 59 WS069–WS070: Adaptive distance & curvature-gated Obsidian ink silhouette contour (never thick cartoon blotches!)
        let cam_dist_a = length(scene.cam_pos_exp.xyz - in.world_pos);
        let dist_outline_fade = 1.0 - smoothstep(14.0, 38.0, cam_dist_a);
        let curv_edge = clamp(length(fwidth(n_geom)) * 1.4, 0.0, 1.0);
        let sil_mask = (1.0 - smoothstep(0.14, 0.30, ndv)) * vert_rim * dist_outline_fade * (0.45 + 0.55 * curv_edge);
        let ink_atten = mix(1.0, 0.28, sil_mask * mix(0.65, 0.25, anime_skin_w));

        direct = (((toon_lit + spec_total) * ink_atten) * (1.0 / PI) + rim_tint * (rim_fresnel * (1.0 / PI))) * sun_radiance;
    }

    let is_glass_like = is_transmissive || (alpha < 0.92 && metallic < 0.35 && !is_foliage);
    let trans_diff_scale = select(1.0, clamp(alpha * 0.25, 0.02, 0.20), is_glass_like);

    // Real-time Dynamic Local & Area Lights (Mandato 44 WS03: up to 32 simultaneous Point, Spot, Rect, Disk, Sphere & Tube lights!)
    let pl_count = min(u32(scene.mode_snap.w + 0.5), 32u);
    let omni_light_idx = select(-1.0, scene.local_shadow_idx.w - 100.0, scene.local_shadow_idx.w >= 99.5);
    var local_shadow_acc: f32 = 0.0;
    var local_weight_acc: f32 = 0.0;
    for (var i: u32 = 0u; i < pl_count; i = i + 1u) {
        let lp = scene.point_pos_rad[i].xyz;
        let rad = max(scene.point_pos_rad[i].w, 0.05);
        // Fast squared-distance light cull before area-light projection math (keeps 32-light pass ultra fast!)
        let rough_d = lp - in.world_pos;
        let max_cull_r = rad + 3.0;
        if (dot(rough_d, rough_d) > max_cull_r * max_cull_r) {
            continue;
        }
        let raw_type = u32(scene.point_dir_type[i].w + 0.5);
        let is_physical = raw_type >= 10u;
        let ltype = select(raw_type, raw_type - 10u, is_physical);
        let lfwd = normalize(scene.point_dir_type[i].xyz + vec3<f32>(0.0, 0.0001, 0.0));

        // Mandato 22.01 Final Fase B: Area Lights (2=Rect LTC/MRP, 3=Disk, 4=Sphere, 5=Tube/Line)
        var sample_pos = lp;
        var spec_pos = lp;
        var area_boost = 1.0;
        var area_spec_norm = 1.0;
        var ltc_two_sided = scene.point_spot_rect[i].y > 0.5;
        if (ltype == 2u) {
            let up_ref = select(vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(1.0, 0.0, 0.0), abs(lfwd.y) > 0.95);
            let r_right = normalize(cross(up_ref, lfwd));
            let r_up = normalize(cross(lfwd, r_right));
            let half_w = max(scene.point_spot_rect[i].z * 0.5, 0.05);
            let half_h = max(scene.point_spot_rect[i].w * 0.5, 0.05);
            let rel = in.world_pos - lp;
            let cx = clamp(dot(rel, r_right), -half_w, half_w);
            let cy = clamp(dot(rel, r_up), -half_h, half_h);
            sample_pos = lp + r_right * cx + r_up * cy;
            area_boost = 1.25;
            // Intersect reflection ray `refl_v` with rect plane for crisp LTC-consistent rectangular specular!
            let refl_v = reflect(-v, n);
            let denom = dot(refl_v, lfwd);
            if (abs(denom) > 0.001) {
                let t_plane = dot(lp - in.world_pos, lfwd) / denom;
                if (t_plane > 0.0) {
                    let hit_p = in.world_pos + refl_v * t_plane - lp;
                    let sx = clamp(dot(hit_p, r_right), -half_w, half_w);
                    let sy = clamp(dot(hit_p, r_up), -half_h, half_h);
                    spec_pos = lp + r_right * sx + r_up * sy;
                    let solid_r = sqrt(half_w * half_h) / max(length(spec_pos - in.world_pos), 0.25);
                    area_spec_norm = clamp(1.0 / (1.0 + solid_r * 0.65), 0.30, 1.0);
                } else {
                    spec_pos = sample_pos;
                }
            } else {
                spec_pos = sample_pos;
            }
        } else if (ltype == 3u) {
            // Disk Area Light: project onto circular disk of radius `source_r`
            let up_ref = select(vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(1.0, 0.0, 0.0), abs(lfwd.y) > 0.95);
            let d_right = normalize(cross(up_ref, lfwd));
            let d_up = normalize(cross(lfwd, d_right));
            let disk_r = max(scene.point_spot_rect[i].x, 0.05);
            let rel = in.world_pos - lp;
            var proj = vec2<f32>(dot(rel, d_right), dot(rel, d_up));
            let plen = length(proj);
            if (plen > disk_r) { proj = proj * (disk_r / plen); }
            sample_pos = lp + d_right * proj.x + d_up * proj.y;
            let refl_v = reflect(-v, n);
            let denom = dot(refl_v, lfwd);
            if (abs(denom) > 0.001) {
                let t_plane = dot(lp - in.world_pos, lfwd) / denom;
                if (t_plane > 0.0) {
                    let hit_p = in.world_pos + refl_v * t_plane - lp;
                    var sp = vec2<f32>(dot(hit_p, d_right), dot(hit_p, d_up));
                    let sl = length(sp);
                    if (sl > disk_r) { sp = sp * (disk_r / sl); }
                    spec_pos = lp + d_right * sp.x + d_up * sp.y;
                    let solid_r = disk_r / max(length(spec_pos - in.world_pos), 0.2);
                    area_spec_norm = clamp(1.0 / (1.0 + solid_r * 0.7), 0.30, 1.0);
                } else {
                    spec_pos = sample_pos;
                }
            } else {
                spec_pos = sample_pos;
            }
        } else if (ltype == 4u) {
            // Sphere Area Light (Karis 2013 spherical MRP along reflection ray + energy normalization)
            let sph_r = max(scene.point_spot_rect[i].x, 0.05);
            let refl_v = reflect(-v, n);
            let l_vec = lp - in.world_pos;
            let center_to_ray = dot(l_vec, refl_v) * refl_v - l_vec;
            let closest = l_vec + center_to_ray * clamp(sph_r / max(length(center_to_ray), 0.001), 0.0, 1.0);
            spec_pos = in.world_pos + closest;
            let alpha_p = clamp(eff_roughness * eff_roughness + sph_r / max(2.0 * length(l_vec), 0.2), 0.02, 1.0);
            let a0 = max(eff_roughness * eff_roughness, 0.02);
            area_spec_norm = clamp((a0 / alpha_p) * (a0 / alpha_p), 0.20, 1.0);
        } else if (ltype == 5u) {
            // Tube / Line Area Light: closest point on segment `[lp - axis*hl, lp + axis*hl]`
            let half_len = max(scene.point_spot_rect[i].z * 0.5, 0.05);
            let tube_r = max(scene.point_spot_rect[i].x, 0.03);
            let p0 = lp - lfwd * half_len;
            let p1 = lp + lfwd * half_len;
            let seg = p1 - p0;
            let t_diff = clamp(dot(in.world_pos - p0, seg) / max(dot(seg, seg), 0.0001), 0.0, 1.0);
            sample_pos = p0 + seg * t_diff;
            let refl_v = reflect(-v, n);
            let l0 = p0 - in.world_pos;
            let ld = p1 - p0;
            let r_dot_ld = dot(refl_v, ld);
            let num = dot(refl_v, l0) * r_dot_ld - dot(l0, ld);
            let den = dot(ld, ld) - r_dot_ld * r_dot_ld;
            let t_spec = clamp(num / max(den, 0.0001), 0.0, 1.0);
            spec_pos = p0 + ld * t_spec;
            let solid_r = tube_r / max(length(spec_pos - in.world_pos), 0.2);
            area_spec_norm = clamp(1.0 / (1.0 + solid_r * 0.8), 0.25, 1.0);
        }

        let to_l = sample_pos - in.world_pos;
        let dist = length(to_l);
        if (dist < rad) {
            let ldir = to_l / max(dist, 0.0001);
            var att: f32;
            if (is_physical) {
                let source_r = max(select(scene.point_spot_rect[i].x, scene.point_spot_rect[i].w, ltype == 1u), 0.05);
                let ratio = dist / rad;
                let ratio2 = ratio * ratio;
                let win = clamp(1.0 - ratio2 * ratio2, 0.0, 1.0);
                att = (win * win) / max(dist * dist, source_r * source_r);
            } else {
                att = pow(1.0 - dist / rad, 2.0) / (1.0 + dist * dist * 0.16);
            }

            // Spot Light (type == 1): smoothstep inner/outer cone falloff!
            if (ltype == 1u) {
                let cos_ang = dot(-ldir, lfwd);
                let cos_inner = scene.point_spot_rect[i].x;
                let cos_outer = scene.point_spot_rect[i].y;
                att = att * smoothstep(cos_outer, cos_inner, cos_ang);
            } else if (ltype == 2u || ltype == 3u) {
                // Rect / Disk Area Light: one-sided along forward normal unless `two_sided` is enabled!
                let cos_emit = dot(-ldir, lfwd);
                let front = select(max(cos_emit, 0.0), abs(cos_emit), ltc_two_sided);
                att = att * smoothstep(0.0, 0.25, front) * select(area_boost, 1.0, is_physical);
            }

            if (att > 0.00001) {
                // Sample real-time Shadow Atlas:
                // - True 360-degree Dual-Paraboloid Omnidirectional shadow (Tiles 1 & 2) when `i == omni_light_idx`!
                // - Otherwise perspective PCSS Vogel shadow map from Atlas Tile 1, 2, or 3!
                var local_vis = 1.0;
                let fi = f32(i);
                if (!is_thin_translucent_sh) {
                    if (omni_light_idx >= -0.25 && abs(omni_light_idx - fi) < 0.25) {
                        local_vis = sample_point_omnidirectional_shadow(in.world_pos, n_geom, lp, rad, in.clip_pos.xy);
                    } else if (omni_light_idx < -0.25 && abs(scene.local_shadow_idx.x - fi) < 0.25) {
                        local_vis = sample_local_shadow_pcf(in.world_pos, n_geom, ldir, 0u, in.clip_pos.xy);
                    } else if (omni_light_idx < -0.25 && abs(scene.local_shadow_idx.y - fi) < 0.25) {
                        local_vis = sample_local_shadow_pcf(in.world_pos, n_geom, ldir, 1u, in.clip_pos.xy);
                    } else if (abs(scene.local_shadow_idx.z - fi) < 0.25) {
                        local_vis = sample_local_shadow_pcf(in.world_pos, n_geom, ldir, 2u, in.clip_pos.xy);
                    }
                }
                let l_w = clamp(att * scene.point_col_int[i].w * 0.45, 0.0, 1.0);
                local_shadow_acc = local_shadow_acc + (1.0 - local_vis) * l_w;
                local_weight_acc = local_weight_acc + l_w;

                let p_ndl = max(dot(n, ldir), 0.0);
                let p_micro = mix(1.0, eval_micro_shadow(p_ndl, mat_ao), 0.80);
                let ldir_spec = select(ldir, normalize(spec_pos - in.world_pos), ltype >= 2u);
                let p_hv = ldir_spec + v;
                let p_h = select(n, normalize(p_hv), dot(p_hv, p_hv) > 1e-8);
                let p_ndh = max(dot(n, p_h), 0.0);
                let p_hdv = max(dot(p_h, v), 0.0);
                let p_f = f_schlick(p_hdv, f0);
                let eff_r = select(eff_roughness, max(eff_roughness, 0.10), ltype >= 2u);
                // Full Multi-Scattering GGX (`ms_comp`) + Height-Correlated Smith + Burley Diffuse + Sheen + Skin SSS + ClearCoat parity!
                var p_spec = (d_ggx(p_ndh, eff_r) * v_smith_ggx_correlated(ndv, max(p_ndl, 0.001), eff_r) * p_f * area_spec_norm) * ms_comp;
                var p_sheen_atten = 1.0;
                if (is_sheen) {
                    let sh_d = d_charlie_sheen(p_ndh, clamp(eff_r * 0.75, 0.15, 0.85));
                    let sh_v = 1.0 / max(4.0 * (p_ndl + ndv - p_ndl * ndv), 0.05);
                    let sh_tint = mix(base_albedo, vec3<f32>(1.0), 0.45);
                    p_spec = p_spec * 0.85 + sh_tint * (sh_d * sh_v * 0.35);
                    p_sheen_atten = 0.82;
                }
                let p_espec_l = compensated_ibl(approx_ggx_directional_albedo(max(p_ndl, 0.001), eff_r), dielectric);
                let p_kd = ((vec3<f32>(1.0) - e_spec_v) * (vec3<f32>(1.0) - p_espec_l) / max(vec3<f32>(1.0) - e_avg_diel, vec3<f32>(0.05))) * (1.0 - metallic);
                let p_burley = burley_diffuse_brdf(ndv, max(p_ndl, 0.001), p_hdv, eff_r);
                var p_diff = p_kd * base_albedo * p_burley * p_ndl * p_sheen_atten;
                var p_sss = vec3<f32>(0.0);
                if (is_skin) {
                    let raw_p = dot(n, ldir);
                    let wrap_p = max((raw_p + 0.42) / 1.42, 0.0);
                    let term_p = smoothstep(-0.38, 0.12, raw_p) * (1.0 - smoothstep(0.08, 0.55, raw_p));
                    p_sss = p_kd * base_albedo * (1.0 / PI) * (vec3<f32>(0.96, 0.32, 0.20) * term_p * 0.26);
                    p_diff = p_kd * base_albedo * (1.0 / PI) * vec3<f32>(wrap_p) + p_sss;
                }
                if (is_glass_like) {
                    p_diff *= trans_diff_scale;
                }
                let eff_local_vis = local_vis * p_micro;
                let p_col = select(
                    srgb_to_linear(scene.point_col_int[i].xyz) * scene.point_col_int[i].w * att * eff_local_vis * PI * 1.35,
                    scene.point_col_int[i].xyz * scene.point_col_int[i].w * att * eff_local_vis,
                    is_physical
                );
                var p_diff_rad = p_diff * p_col;
                var p_spec_rad = (p_spec * p_ndl) * p_col;
                if (shading_model == 4u) {
                    // WS18/WS19: Cel-step local neon/stage lights on StylizedAnime surfaces & suppress plastic dielectric glare!
                    let p_cel = smoothstep(0.06, 0.48, p_ndl) * 0.78 + p_ndl * 0.22;
                    p_diff_rad = (p_kd * base_albedo * (1.0 / PI) * p_cel) * p_col;
                    let p_spec_gate = mix(1.0 - smoothstep(0.22, 0.58, roughness), 1.0, metallic);
                    p_spec_rad = p_spec_rad * p_spec_gate * 0.45;
                }
                sss_contrib = sss_contrib + p_sss * p_col;
                if (shading_model == 2u || shading_model == 12u) {
                    let p_coat = clear_coat_specular(p_ndh, p_hdv, ndv, max(p_ndl, 0.001)) * area_spec_norm;
                    let pf_coat = 0.04 + 0.96 * pow(1.0 - p_hdv, 5.0);
                    p_diff_rad = p_diff_rad * (1.0 - pf_coat);
                    p_spec_rad = p_spec_rad * (1.0 - pf_coat) + p_coat * p_ndl * p_col;
                }
                direct_diff_acc = direct_diff_acc + p_diff_rad;
                direct_spec_acc = direct_spec_acc + p_spec_rad;
                direct = direct + p_diff_rad + p_spec_rad;
            }
        }
    }

    // Photorealistic Multi-Scale Ambient Occlusion (Noise-Free Deep Vaults, Arches & Sky Occlusion!)
    let ao_str = clamp(scene.gi_nz.w, 0.0, 1.0);
    let height_ao = mix(1.0, clamp(0.58 + in.world_pos.y * 0.09, 0.48, 1.0), ao_str * 0.65);
    let geom_macro_ao = mix(1.0, macro_ao, ao_str);

    // Smooth analytic sky & underside occlusion (zero 2x2 quad-derivative noise!)
    let sky_vis = clamp(n_geom.y * 0.5 + 0.5, 0.0, 1.0);
    let sky_occ = mix(1.0, mix(0.46, 1.0, sky_vis), ao_str * 0.85);

    // UE5-style Analytical Character Capsule & Foot Contact Shadow (anchors character firmly to any floor!)
    var char_contact = 1.0;
    if (enable_contact_shadows && !is_ab_legacy_left && scene.character_contact_ao.w > 0.01 && n_geom.y > 0.45) {
        let foot = scene.character_contact_ao.xyz;
        let dy = foot.y - in.world_pos.y;
        if (dy > -0.10 && dy < 2.2) {
            let d_xz = length(in.world_pos.xz - foot.xz);
            let h_fade = exp(-max(dy, 0.0) * 1.35);
            let core_ao = 1.0 - 0.68 * exp(-(d_xz * d_xz) / (0.24 * 0.24)) * h_fade;
            let soft_ao = 1.0 - 0.34 * exp(-(d_xz * d_xz) / (0.62 * 0.62)) * h_fade;
            char_contact = mix(1.0, core_ao * soft_ao, scene.character_contact_ao.w);
        }
    }
    direct = direct * mix(1.0, char_contact, 0.72);

    let eff_ao_height = select(1.0, height_ao, enable_contact_shadows && !is_ab_legacy_left);
    let scalar_ao = clamp(eff_ao_height * geom_macro_ao * sky_occ * mat_ao * char_contact, 0.10, 1.0);

    // 7 = Ambient Occlusion Only Debug View
    if (mode == 7u) {
        return vec4<f32>(vec3<f32>(scalar_ao), 1.0);
    }

    // Jiménez Multi-Bounce Colored AO + Jiménez Ground Truth Specular Occlusion (GTSO, Mandato 43 WS05)
    let colored_ao = gtao_multi_bounce(scalar_ao, base_albedo);
    let gtso = clamp(pow(ndv + scalar_ao, exp2(-16.0 * eff_roughness - 1.0)) - 1.0 + scalar_ao, 0.0, 1.0);
    let spec_occ = min(compute_specular_occlusion(ndv, scalar_ao, roughness), gtso);

    // 6-axis probe irradiance plus split-sum environment reflection (Mandato 35 WS11: true uniform branches
    // eliminate eager `OpSelect` evaluation of both HDRI texture/SH9 and analytic `12x pow` sky on every pixel!).
    // Mix BSDF endpoints. A partially metallic texel must not attenuate the
    // diffuse fraction by both its metal Fresnel and its dielectric coverage.
    let f_ibl = compensated_ibl(split_ab, dielectric);
    let kd_ibl = (vec3<f32>(1.0) - f_ibl) * (1.0 - metallic);
    let env_on = env_enabled();
    var gi_irrad: vec3<f32>;
    let sky_lin_amb = srgb_to_linear(max(scene.sky_environment.xyz, vec3<f32>(0.0)));
    let gnd_lin_amb = srgb_to_linear(max(scene.ground_environment.xyz, vec3<f32>(0.0)));
    let hemi_sky = mix(gnd_lin_amb, sky_lin_amb, clamp(n.y * 0.5 + 0.5, 0.0, 1.0));
    if (env_on) {
        let sh_irrad = env_sh_irradiance(n) * (1.0 / PI) * scene.env_params.y * scene.env_params2.z;
        gi_irrad = max(sh_irrad, hemi_sky * 0.32 * scene.sky_gi.w);
    } else {
        // The 6-axis ambient cube already encodes linear hemispherical sky/ground radiance.
        let cube_irrad = sample_ambient_cube(n);
        gi_irrad = max(cube_irrad * 0.72, hemi_sky * 0.42) * scene.sky_gi.w;
    }
    let is_sheer_translucent = alpha < 0.96 && !masked;
    var env_diff_contrib = kd_ibl * base_albedo * gi_irrad * colored_ao * trans_diff_scale;
    var indirect_bounce_diff = vec3<f32>(0.0);
    var ambient_gi = vec3<f32>(0.0);
    if (enable_gi_bounce && !is_ab_legacy_left) {
        // Mandato 46 WS08: Skip heavy 32-probe AABB-occluded GI on multi-layer sheer curtains/translucent overlays (-30% transparency cost!)
        let world_dyn_gi = select(
            eval_world_dynamic_gi(in.world_pos, n) * clamp(scene.gi_pz.w, 0.0, 2.0),
            vec3<f32>(0.0),
            is_sheer_translucent,
        );
        indirect_bounce_diff = kd_ibl * base_albedo * world_dyn_gi * colored_ao * trans_diff_scale;
        ambient_gi = env_diff_contrib + indirect_bounce_diff;
    }

    var spec_response = vec3<f32>(0.0);
    var ibl_spec = vec3<f32>(0.0);
    var trans_contrib = vec3<f32>(0.0);
    var env_spec_contrib = vec3<f32>(0.0);
    if (enable_environment_reflections && !is_ab_legacy_left) {
        let refl = reflect(-v, n);
        var ibl_env: vec3<f32>;
        if (env_on) {
            ibl_env = env_specular(refl, eff_roughness) * scene.env_params.y * scene.env_params2.y;
        } else {
            let hdr_env_analytic = evaluate_hdr_ibl_env(
                refl,
                eff_roughness,
                l,
                srgb_to_linear(scene.sun_color_sh.xyz),
                scene.sun_dir_int.w,
                srgb_to_linear(scene.sky_environment.xyz),
                srgb_to_linear(scene.ground_environment.xyz),
            );
            let probe_env = sample_ambient_cube(refl);
            ibl_env = mix(hdr_env_analytic, probe_env, clamp(eff_roughness * 0.55, 0.05, 0.55));
        }
        let pure_sky_env = ibl_env;
        if (enable_gi_bounce && !is_ab_legacy_left && !is_sheer_translucent && (eff_roughness < 0.70 || metallic > 0.12)) {
            let world_spec_cone = eval_world_specular_gi_cone(in.world_pos, refl, eff_roughness);
            if (world_spec_cone.w > 0.005) {
                ibl_env = mix(ibl_env, ibl_env * (1.0 - world_spec_cone.w * 0.55) + world_spec_cone.xyz, world_spec_cone.w);
            }
        }
        let env_brdf = select(mix(f_ibl, compensated_ibl(split_ab, base_albedo), metallic),
                              compensated_ibl(split_ab, f0), is_iridescent);
        // Mandato 48 WS03/WS04: Remove fake 1.35x `rt_enabled` specular multiplier that violated White Furnace energy conservation!
        let ibl_scale = select(clamp(scene.sky_gi.w, 0.0, 2.0), 1.0, env_on);
        spec_response = clamp(env_brdf * spec_occ, vec3<f32>(0.0), vec3<f32>(1.0));
        let ibl_spec_raw = ibl_env * spec_response * ibl_scale;
        env_spec_contrib = pure_sky_env * spec_response * ibl_scale;

        // Mandato 46 WS06: Physically plausible Snell refraction + Cauchy RGB Chromatic Dispersion + Beer-Lambert tint!
        var trans_ibl = vec3<f32>(0.0);
        if (is_transmissive) {
            let n_refr = select(-n, n, front_facing);
            let eta = select(1.50, 1.0 / 1.50, front_facing);
            let cos_i = clamp(dot(v, n_refr), 0.0, 1.0);
            let f_diel = f_dielectric_exact(cos_i, eta);
            let raw_refr = refract(-v, n_refr, eta);
            let refr_dir = select(raw_refr, reflect(-v, n_refr), dot(raw_refr, raw_refr) < 1e-6);
            var refr_env: vec3<f32>;
            if (env_on) {
                if (eff_roughness < 0.25) {
                    let dr_raw = refract(-v, n_refr, eta * 0.982);
                    let db_raw = refract(-v, n_refr, eta * 1.020);
                    let dr = select(dr_raw, refr_dir, dot(dr_raw, dr_raw) < 1e-6);
                    let db = select(db_raw, refr_dir, dot(db_raw, db_raw) < 1e-6);
                    let e_r = env_specular(dr, eff_roughness * 0.40).r;
                    let e_g = env_specular(refr_dir, eff_roughness * 0.40).g;
                    let e_b = env_specular(db, eff_roughness * 0.40).b;
                    refr_env = vec3<f32>(e_r, e_g, e_b) * scene.env_params.y * scene.env_params2.y;
                } else {
                    refr_env = env_specular(refr_dir, eff_roughness * 0.45) * scene.env_params.y * scene.env_params2.y;
                }
            } else {
                refr_env = evaluate_hdr_ibl_env(
                    refr_dir,
                    eff_roughness * 0.45,
                    l,
                    srgb_to_linear(scene.sun_color_sh.xyz),
                    scene.sun_dir_int.w,
                    srgb_to_linear(scene.sky_environment.xyz),
                    srgb_to_linear(scene.ground_environment.xyz),
                );
            }
            let beer_tint = pow(clamp(base_albedo, vec3<f32>(0.04), vec3<f32>(1.0)), vec3<f32>(0.65));
            trans_ibl = refr_env * beer_tint * (1.0 - f_diel);
        }
        trans_contrib = trans_ibl;
        ibl_spec = (ibl_spec_raw + trans_ibl) * select(1.0, 0.08, shading_model == 4u);
    }

    // Subtle World-Space Stochastic Anti-Tiling micro-variation on large textured surfaces
    var anti_tile_mod = 1.0;
    if (enable_anti_tiling && !is_ab_legacy_left) {
        let w_n = sin(in.world_pos.x * 0.43 + in.world_pos.z * 0.31) * cos(in.world_pos.z * 0.57 - in.world_pos.x * 0.27);
        anti_tile_mod = 1.0 + w_n * 0.045;
    }

    // 6 = GI & Indirect Only Debug View (UE5 Lumen Overview!)
    if (mode == 6u) {
        let gi_vis = linear_to_srgb(apply_tonemap((ambient_gi + ibl_spec) * pc_exp_or_default(scene.cam_pos_exp.w), tm_id));
        return vec4<f32>(gi_vis, 1.0);
    }

    // 11 = Direct Lighting Only | 12 = Light Complexity | 13 = Indirect Diffuse | 14 = Indirect Specular (IBL) | 15 = Shadow Visibility
    if (mode == 11u) {
        let d_vis = linear_to_srgb(apply_tonemap(direct * pc_exp_or_default(scene.cam_pos_exp.w), tm_id));
        return vec4<f32>(d_vis, 1.0);
    }
    if (mode == 12u) {
        let lc_ratio = clamp(f32(pl_count) / 32.0, 0.0, 1.0);
        let heat = mix(vec3<f32>(0.08, 0.28, 0.85), vec3<f32>(0.95, 0.22, 0.12), lc_ratio);
        return vec4<f32>(heat, 1.0);
    }
    if (mode == 13u) {
        let id_vis = linear_to_srgb(apply_tonemap(ambient_gi * pc_exp_or_default(scene.cam_pos_exp.w), tm_id));
        return vec4<f32>(id_vis, 1.0);
    }
    if (mode == 14u) {
        let is_vis = linear_to_srgb(apply_tonemap(ibl_spec * pc_exp_or_default(scene.cam_pos_exp.w), tm_id));
        return vec4<f32>(is_vis, 1.0);
    }
    if (mode == 15u) {
        let loc_sh = select(1.0, 1.0 - clamp(local_shadow_acc / max(local_weight_acc, 0.001), 0.0, 1.0), local_weight_acc > 0.01);
        return vec4<f32>(vec3<f32>(min(shadow_vis, loc_sh)), 1.0);
    }
    // Mandato 48 WS03 & WS47: Explicit Separated Light Transport Channel Debug Views (modes 21..25)
    if (mode == 21u) {
        let dd_vis = linear_to_srgb(apply_tonemap(direct_diff_acc * pc_exp_or_default(scene.cam_pos_exp.w), tm_id));
        return vec4<f32>(dd_vis, 1.0);
    }
    if (mode == 22u) {
        let ds_vis = linear_to_srgb(apply_tonemap(direct_spec_acc * pc_exp_or_default(scene.cam_pos_exp.w), tm_id));
        return vec4<f32>(ds_vis, 1.0);
    }
    if (mode == 23u) {
        let tr_vis = linear_to_srgb(apply_tonemap(trans_contrib * pc_exp_or_default(scene.cam_pos_exp.w), tm_id));
        return vec4<f32>(tr_vis, 1.0);
    }
    if (mode == 24u) {
        let ss_vis = linear_to_srgb(apply_tonemap(sss_contrib * pc_exp_or_default(scene.cam_pos_exp.w), tm_id));
        return vec4<f32>(ss_vis, 1.0);
    }
    if (mode == 25u) {
        let env_vis = linear_to_srgb(apply_tonemap((env_diff_contrib + env_spec_contrib) * pc_exp_or_default(scene.cam_pos_exp.w), tm_id));
        return vec4<f32>(env_vis, 1.0);
    }
    // Mandato 48 WS15 & WS47: Live DragonGI & Anti-Leak Diagnostic Views in Raster/Fallback Mode (modes 26..33, 41)
    if (mode >= 26u && mode <= 33u) {
        let cam_d = length(in.world_pos - scene.cam_pos_exp.xyz);
        if (mode == 26u || mode == 33u) {
            let p_vis = linear_to_srgb(apply_tonemap(ambient_gi * pc_exp_or_default(scene.cam_pos_exp.w), tm_id));
            return vec4<f32>(p_vis, 1.0);
        }
        if (mode == 27u) {
            var min_pd = 32.0;
            for (var pi: u32 = 0u; pi < 32u; pi = pi + 1u) {
                let pr = scene.gi_probe_pos_rad[pi];
                if (pr.w > 0.05) {
                    min_pd = min(min_pd, length(in.world_pos - pr.xyz));
                }
            }
            return vec4<f32>(clamp(min_pd / 16.0, 0.0, 1.0), clamp(1.0 - min_pd / 12.0, 0.0, 1.0), 0.35, 1.0);
        }
        if (mode == 28u) {
            // Active vs Occluded vs Far-LowPriority probe coverage classification
            let has_near = select(0.0, 1.0, dot(max(ambient_gi - env_diff_contrib, vec3<f32>(0.0)), vec3<f32>(1.0)) > 0.002);
            return vec4<f32>(mix(vec3<f32>(0.25, 0.45, 0.85), vec3<f32>(0.15, 0.85, 0.28), has_near), 1.0);
        }
        if (mode == 29u || mode == 30u || mode == 32u) {
            return vec4<f32>(clamp(scalar_ao, 0.0, 1.0), clamp(1.0 - cam_d / 32.0, 0.0, 1.0), 0.45, 1.0);
        }
        if (mode == 31u) {
            // 3-Level Near (5.25m) / Mid (15.75m) / Far (49m) Clipmap Cascade Bands
            let c_col = select(
                select(vec3<f32>(0.85, 0.35, 1.0), vec3<f32>(0.25, 0.65, 1.0), cam_d < 15.75),
                vec3<f32>(0.20, 0.95, 0.35),
                cam_d < 5.25
            );
            return vec4<f32>(c_col, 1.0);
        }
    }
    if (mode == 41u) {
        let ind_luma = dot(ambient_gi, vec3<f32>(0.2126, 0.7152, 0.0722));
        let dir_luma = dot(direct, vec3<f32>(0.2126, 0.7152, 0.0722));
        let dark_zone = select(0.0, 1.0, dir_luma < 0.002);
        return vec4<f32>(clamp(vec3<f32>(ind_luma * 12.0 * dark_zone, ind_luma * 2.0, dir_luma * 0.25), vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
    }

    // Emissive RGB contribution (modulated by optional emissive_tex) — NEVER attenuated by AO (§42)!
    let emissive = material_emissive(obj_emissive_flags.xyz, emissive_sample, obj_pbr_params.z, linear_factors);

    // Mode 16 = Emissive Only Debug View (§70)
    if (mode == 16u) {
        return vec4<f32>(linear_to_srgb(apply_tonemap(emissive, tm_id)), 1.0);
    }

    // Combine direct GGX + Multi-Bounce 6-Axis GI + Occluded Specular IBL + Emissive
    let legacy_amb = base_albedo * 0.14;
    var combined_lin = select(
        (direct + ambient_gi + ibl_spec) * anti_tile_mod,
        direct + legacy_amb,
        is_ab_legacy_left,
    );
    // M49 + M51-P2 Dragon Anime Character & World Rendering (shading_model == 4u):
    // Distance-compensated, temporal-stable outer silhouette outline (attenuated on normal-map micro-creases
    // so hair strands and facial features stay clean!) + nocturnal character readability fill & rim (WS17–WS18).
    if (shading_model == 4u && !is_ab_legacy_left) {
        let cam_dist_a = length(scene.cam_pos_exp.xyz - in.world_pos);
        let ndv_geom = max(dot(n_geom, v), 0.001);
        let vert_rim_a = 1.0 - smoothstep(0.60, 0.90, abs(n_geom.y));
        // Use geometric normal `ndv_geom` for outer silhouette stability (eliminates normal-map hair/face blotches & shimmer!)
        let edge_lo_a = clamp(0.065 + cam_dist_a * 0.0028, 0.065, 0.165);
        let ink_outline = mix(1.0, smoothstep(edge_lo_a, edge_lo_a + 0.065, ndv_geom), vert_rim_a);
        // Subtle nocturnal character fill floor so dark leather folds & skin remain readable in night presets without glowing
        let scene_luma = dot(combined_lin, vec3<f32>(0.2126, 0.7152, 0.0722));
        let dark_rescue = (1.0 - smoothstep(0.004, 0.045, scene_luma)) * scalar_ao;
        let char_fill = base_albedo * vec3<f32>(0.024, 0.022, 0.032) * dark_rescue;
        let anime_rim = pow(clamp(1.0 - ndv_geom, 0.0, 1.0), 3.6) * 0.11 * vert_rim_a * mix(vec3<f32>(0.76, 0.60, 1.0), vec3<f32>(1.0, 0.86, 0.76), 1.0 - metallic);
        let ink_col = base_albedo * vec3<f32>(0.04, 0.025, 0.065);
        combined_lin = mix(ink_col, combined_lin + char_fill + anime_rim, ink_outline);
    }
    let linear_target = HDR_TARGET && mode == 0u;
    var color = (combined_lin + emissive) * select(pc_exp_or_default(scene.cam_pos_exp.w), 1.0, linear_target);

    // Mandato 22.01 Final Fase I (§43–§46): Physical Beer-Lambert Transmittance + Dual-Lobe Henyey-Greenstein Volumetric Scattering!
    let fog_d = scene.gi_nx.w;
    var fog_visibility = 1.0;
    var vol_scatter_vis = vec3<f32>(0.0);
    if (gi_quality >= 1.5 && fog_d > 0.0002 && (mode == 0u || mode == 17u)) {
        let ray_length = length(scene.cam_pos_exp.xyz - in.world_pos);
        let cam_dist = min(ray_length, 140.0);
        let cam_y = scene.cam_pos_exp.y;
        let end_y = select(in.world_pos.y, cam_y - v.y * cam_dist, ray_length > cam_dist);
        let optical_length = fog_height_optical_length(cam_y, end_y, cam_dist, 0.045);
        let cos_th = dot(-v, l);
        let sun_vol_col = srgb_to_linear(scene.sun_color_sh.xyz) * scene.sun_dir_int.w * mix(0.25, 1.0, shadow_vis) * 0.85;
        let sky_vol_col = srgb_to_linear(scene.sky_environment.xyz) * 0.48;
        // Mandato 41 WS18: Physical Rayleigh + Mie aerial perspective inscatter & transmittance
        let aerial = aerial_perspective_inscatter(optical_length, cos_th, sun_vol_col, sky_vol_col, 0.62, fog_d);
        let transmittance = clamp(aerial.w, 0.35, 1.0);
        vol_scatter_vis = aerial.xyz;
        fog_visibility = transmittance;
        color = color * transmittance + vol_scatter_vis;
    }
    if (mode == 17u) {
        return vec4<f32>(linear_to_srgb(apply_tonemap(vol_scatter_vis * 2.5, tm_id)), 1.0);
    }
    // Mode 18 = HDR Luminance | Mode 19 = False Color / Exposure Heatmap (§70)
    if (mode == 18u) {
        let h_lum = dot(color, vec3<f32>(0.2126, 0.7152, 0.0722));
        return vec4<f32>(vec3<f32>(clamp(h_lum / 4.0, 0.0, 1.0)), 1.0);
    }
    if (mode == 19u) {
        let h_lum = max(dot(color, vec3<f32>(0.2126, 0.7152, 0.0722)), 0.0001);
        let ev = clamp((log2(h_lum / 0.18) + 4.0) / 8.0, 0.0, 1.0);
        let fc = select(
            mix(vec3<f32>(0.05, 0.18, 0.85), vec3<f32>(0.15, 0.82, 0.28), ev * 2.0),
            mix(vec3<f32>(0.15, 0.82, 0.28), vec3<f32>(0.98, 0.16, 0.08), (ev - 0.5) * 2.0),
            ev > 0.5
        );
        return vec4<f32>(fc, 1.0);
    }
    // Draw subtle 1m reference grid ONLY when `enable_editor_floor_grid` is active (disabled in scientific comparisons & showcases!)
    let is_untextured_fallback = dot(abs(tex_sample.rgb - vec3<f32>(1.0)), vec3<f32>(1.0)) < 0.005;
    if (enable_editor_floor_grid && is_untextured_fallback && abs(in.world_pos.y) < 0.08 && n_geom.y > 0.85 && mode == 0u) {
        let gx = abs(fract(in.world_pos.x + 0.5) - 0.5);
        let gz = abs(fract(in.world_pos.z + 0.5) - 0.5);
        let line = 1.0 - smoothstep(0.015, 0.035, min(gx, gz));
        let fade = clamp(1.0 - length(in.world_pos.xz - scene.cam_pos_exp.xz) / 38.0, 0.0, 1.0);
        color = mix(color, vec3<f32>(0.18, 0.21, 0.26), line * fade * 0.32);
    }
    if (linear_target && alpha >= 0.999 && !is_transmissive && !is_foliage) {
        let q = n / max(dot(abs(n), vec3<f32>(1.0)), 1e-6);
        let signs = select(vec2<f32>(-1.0), vec2<f32>(1.0), q.xy >= vec2<f32>(0.0));
        let oct = select(q.xy, (1.0 - abs(q.yx)) * signs, q.z < 0.0);
        surface.normal_rough = vec4<f32>(oct * 0.5 + 0.5, eff_roughness, 1.0);
        surface.environment = vec4<f32>(ibl_spec * anti_tile_mod * fog_visibility, 1.0);
        // The two UNORM alpha channels carry non-environment luminance shares.
        // Leave emission unattenuated on light sources and exclude fog in-scatter.
        let luma = vec3<f32>(0.2126, 0.7152, 0.0722);
        let non_env_y = max(dot(max(color - surface.environment.rgb, vec3<f32>(0.0)), luma), 1e-5);
        let coverage = select(anti_tile_mod * fog_visibility / non_env_y, 0.0,
            is_ab_legacy_left || dot(emissive, luma) > 0.001);
        let direct_share = clamp(dot(direct, luma) * coverage, 0.0, 1.0);
        let ambient_share = clamp(dot(ambient_gi, luma) * coverage, 0.0, 1.0 - direct_share);
        surface.specular = vec4<f32>(spec_response * fog_visibility, direct_share);
        if (enable_gi_bounce && !is_ab_legacy_left) {
            surface.diffuse = vec4<f32>(kd_ibl * base_albedo * fog_visibility, ambient_share);
        }
    }
    if (linear_target) {
        // Mandato 43 WS10: Physical dielectric glass blending — preserves 100% of crisp Fresnel reflections
        // without SRC_ALPHA dimming highlights to 14%, and eliminates the opaque gray diffuse veil!
        if (is_glass_like && alpha < 0.98) {
            let f_glass = clamp(0.04 + 0.96 * pow(1.0 - ndv, 5.0), 0.04, 0.96);
            let eff_glass_a = clamp(max(alpha * 0.45, f_glass), 0.04, 0.98);
            let spec_only = max((ibl_spec + spec_sun * ndl * sun_radiance * shadow_vis) * anti_tile_mod * fog_visibility + emissive, vec3<f32>(0.0));
            let diff_only = max(color - spec_only, vec3<f32>(0.0));
            let glass_rgb = (diff_only * (alpha * 0.40) + spec_only) / eff_glass_a;
            return vec4<f32>(clamp(glass_rgb, vec3<f32>(0.0), vec3<f32>(65504.0)), eff_glass_a);
        }
        return vec4<f32>(clamp(color, vec3<f32>(0.0), vec3<f32>(65504.0)), alpha);
    }
    // Real-time Post-Processing: HDR Bloom glow + White Balance + Lift/Gamma/Gain + Tone Mapping + Contrast/Vibrance/Vignette
    let luma = dot(color, vec3<f32>(0.2126, 0.7152, 0.0722));
    if (luma > 1.0 && scene.post_fx.x > 0.001) {
        color = color + color * (luma - 1.0) * scene.post_fx.x;
    }
    if (!is_ab_legacy_left) {
        // Linear White Balance + Lift/Gain/Gamma grading + Mandato 41 WS17 Filmic Highlight Roll-Off
        color = max(color * scene.grading_wb_contrast.xyz * scene.grading_gain_flags.xyz + scene.grading_lift_vib.xyz, vec3<f32>(0.0));
        color = pow(color, vec3<f32>(1.0) / max(scene.grading_gamma_ab.xyz, vec3<f32>(0.25)));
        color = filmic_highlight_rolloff(color, 1.25, 12.0);
        color = apply_tonemap(color, tm_id);
    } else {
        color = reinhard_tonemap(color);
    }
    color = linear_to_srgb(color);

    if (!is_ab_legacy_left) {
        // Filmic Contrast around mid-grey (0.5)
        color = clamp((color - vec3<f32>(0.5)) * scene.grading_wb_contrast.w + vec3<f32>(0.5), vec3<f32>(0.0), vec3<f32>(1.0));
        // Saturation & Vibrance
        let grey = vec3<f32>(dot(color, vec3<f32>(0.299, 0.587, 0.114)));
        let max_c = max(color.r, max(color.g, color.b));
        let min_c = min(color.r, min(color.g, color.b));
        let sat_est = max_c - min_c;
        let vib_boost = 1.0 + (scene.grading_lift_vib.w - 1.0) * (1.0 - sat_est);
        color = clamp(mix(grey, color, max(scene.post_fx.z * vib_boost, 0.0)), vec3<f32>(0.0), vec3<f32>(1.0));
        // Real Screen-Space Vignette (`scene.post_fx.y`)
        if (scene.post_fx.y > 0.005) {
            let vp_uv = in.clip_pos.xy / max(scene.rt_and_viewport.xy, vec2<f32>(1.0));
            let dv = vp_uv - vec2<f32>(0.5, 0.5);
            let vig = clamp(1.0 - dot(dv, dv) * scene.post_fx.y * 1.45, 0.25, 1.0);
            color = color * vig;
        }
    }

    // Crisp 2px golden split-screen divider when A/B comparison is active!
    if (ab_split_x >= 0.0 && abs(in.clip_pos.x - ab_split_x) < 1.5) {
        color = vec3<f32>(0.98, 0.78, 0.24);
    }

    if (scene.post_fx.w > 0.01) {
        let scan = 1.0 - scene.post_fx.w * (0.5 + 0.5 * sin(in.clip_pos.y * 3.14159));
        color = color * scan;
    }

    // Optional per-channel color quantization
    if (scene.ground_and_color_levels.w > 1.0) {
        let levels = scene.ground_and_color_levels.w;
        color = floor(color * levels + 0.5) / levels;
    }

    return vec4<f32>(color, alpha);
}
"#,
    include_str!("material_brdf.wgsl"),
    include_str!("material_alpha.wgsl"),
    include_str!("material_normal.wgsl"),
    include_str!("atmosphere_fog.wgsl"),
    include_str!("sky_environment.wgsl"),
    include_str!("tonemap.wgsl"),
    include_str!("hdri_env.wgsl")
);

/// Fullscreen Procedural Atmospheric Sky Dome shader (Zenith -> Horizon -> sun disk and optional color quantization).
pub const SKY_WGSL: &str = concat!(
    r#"
const HDR_TARGET: bool = false;
"#,
    include_str!("surface_output.wgsl"),
    include_str!("scene_uniforms.wgsl"),
    r#"
@group(0) @binding(0)
var<uniform> scene: SceneUniforms;
@group(0) @binding(12) var env_tex: texture_2d<f32>;
@group(0) @binding(13) var env_sampler: sampler;

struct SkyPush {
    inv_view_proj: mat4x4<f32>,
};
var<immediate> sky_pc: SkyPush;

struct SkyOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) ndc: vec2<f32>,
};

@vertex
fn vs_sky(@builtin(vertex_index) vid: u32) -> SkyOut {
    var pts = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 3.0, -1.0),
        vec2<f32>(-1.0,  3.0),
    );
    var out: SkyOut;
    let p = pts[vid];
    out.pos = vec4<f32>(p, 0.9999, 1.0);
    out.ndc = p;
    return out;
}

@fragment
fn fs_sky_hdr(in: SkyOut) -> SurfaceOutput {
    let zero = vec4<f32>(0.0,0.0,0.0,1.0);
    return SurfaceOutput(shade_sky(in),vec4<f32>(0.5,0.5,1.0,1.0),zero,zero,zero);
}

@fragment
fn fs_sky(in: SkyOut) -> @location(0) vec4<f32> {
    return shade_sky(in);
}

fn shade_sky(in: SkyOut) -> vec4<f32> {
    let far_h = sky_pc.inv_view_proj * vec4<f32>(in.ndc, 1.0, 1.0);
    let world_far = far_h.xyz / max(abs(far_h.w), 0.0001);
    let dir = normalize(world_far - scene.cam_pos_exp.xyz);

    // Mandato 34 WS21: HDRI backdrop with independent background intensity, same exposure & tonemapper
    // as the scene pass, plus the analytic disc of an extracted sun so the sky stays consistent with it.
    if (env_enabled()) {
        let tm_id_bg = u32(floor(max(scene.sun_color_sh.w, 0.0) / 10.0));
        var bg = env_background(dir) * scene.env_params2.x;
        if (scene.env_params2.w > 0.5) {
            let sdir = normalize(scene.sun_dir_int.xyz);
            let disc = smoothstep(0.99996, 0.999985, dot(dir, sdir));
            // Irradiance spread over a 0.53 deg solar disc (6.8e-5 sr).
            let e_sun = srgb_to_linear(max(scene.sun_color_sh.xyz, vec3<f32>(0.0))) * scene.sun_dir_int.w * ENV_PI * 1.15;
            bg = bg + e_sun * (disc / 6.8e-5);
        }
        if (HDR_TARGET && scene.mode_snap.x == 0.0) {
            return vec4<f32>(min(bg, vec3<f32>(65504.0)), 1.0);
        }
        let mapped = linear_to_srgb(apply_tonemap(bg * max(scene.cam_pos_exp.w, 0.05), tm_id_bg));
        return vec4<f32>(mapped, 1.0);
    }

    let sun_dir = normalize(scene.sun_dir_int.xyz);
    let sun_elev = clamp(sun_dir.y, -0.35, 1.0);
    let sun_intensity = scene.sun_dir_int.w;
    let day = environment_day_weight(sun_elev, sun_intensity);
    let night_f = 1.0 - day;
    let sunset_f = (1.0 - smoothstep(-0.04, 0.32, sun_elev)) * smoothstep(-0.32, 0.02, sun_elev) * day;
    let sky_color = max(scene.sky_environment.xyz, vec3<f32>(0.0));
    let sun_color = max(scene.sun_color_sh.xyz, vec3<f32>(0.0));
    let ground_color = max(scene.ground_environment.xyz, vec3<f32>(0.0));
    let sky_lin = pow(sky_color, vec3<f32>(2.2));
    let sun_lin = pow(sun_color, vec3<f32>(2.2));
    let ground_lin = pow(ground_color, vec3<f32>(2.2));

    // Mandato 58 WS010–WS022 & WS143: Physical Rayleigh + Mie + Ozone + Anime Cinematic Atmosphere
    var radiance = dragon_physical_sky(
        dir,
        sun_dir,
        sun_intensity,
        sky_lin,
        sun_lin,
        ground_lin,
        scene.dragon_style_params,
    );
    // Coherent HDR lightning sky illumination (WS110)
    radiance = radiance + vec3<f32>(0.68, 0.82, 1.0) * scene.dragon_weather_params.w * 0.28;

    // Mandato 58 WS042–WS072: Live 3D Volumetric Cloud Raymarching (Beer-Powder + Silver Lining + Cirrus + Anime style)
    let cloud_res = dragon_raymarch_clouds(
        dir,
        sun_dir,
        sun_lin,
        sky_lin,
        scene.dragon_cloud_params,
        scene.dragon_style_params,
        scene.dragon_wind_stars.xy,
        scene.mode_snap.z,
    );
    let cloud_trans = cloud_res.w;
    let cloud_mask = 1.0 - cloud_trans;

    // Sun disk & Rayleigh/Mie atmospheric halo occluded by volumetric cloud transmittance!
    let sdot = max(dot(dir, sun_dir), 0.0);
    let mie_halo = pow(sdot, 10.0) * (0.36 + sunset_f * 0.55) * (1.0 - night_f);
    let disk = smoothstep(0.9980, 0.9993, sdot) * 3.2 * (1.0 - night_f) * cloud_trans;
    radiance = radiance + sun_lin * (mie_halo * mix(0.25, 1.0, cloud_trans) + disk) * clamp(sun_intensity, 0.0, 2.5);

    // Composite volumetric clouds in linear HDR before sRGB/tonemap
    radiance = radiance * cloud_trans + cloud_res.xyz;
    var col = pow(max(radiance, vec3<f32>(0.0)), vec3<f32>(1.0 / 2.2));

    // Stars & Milky Way with sidereal rotation + cloud occlusion + lunar ephemeris & phase (WS031–WS037)
    let background_luma = dot(col, vec3<f32>(0.2126, 0.7152, 0.0722));
    let celestial_visibility = night_f * (1.0 - smoothstep(0.06, 0.28, background_luma));
    if (celestial_visibility > 0.015 && dir.y > 0.02) {
        let t = scene.mode_snap.z;
        let h_fade = smoothstep(0.02, 0.16, dir.y) * celestial_visibility * cloud_trans;
        // Sidereal celestial sphere rotation (WS035)
        let sid = scene.dragon_wind_stars.z;
        let cs = cos(sid);
        let sn = sin(sid);
        let sdir = vec3<f32>(dir.x * cs - dir.z * sn, dir.y, dir.x * sn + dir.z * cs);
        // Layer 1: Primary bright constellation stars
        let sg1 = floor(sdir * 115.0);
        let sf1 = fract(sdir * 115.0) - vec3<f32>(0.5);
        let sh1 = fract(sin(dot(sg1, vec3<f32>(12.9898, 78.233, 37.719))) * 43758.5453);
        if (sh1 > 0.962) {
            let d_dot = clamp(1.0 - length(sf1) * 2.2, 0.0, 1.0);
            let tw = 0.72 + 0.28 * sin(t * 2.4 + sh1 * 900.0);
            let sb = smoothstep(0.962, 0.996, sh1) * d_dot * d_dot * tw * h_fade;
            let st = mix(vec3<f32>(0.68, 0.84, 1.0), vec3<f32>(1.0, 0.90, 0.72), fract(sh1 * 73.1));
            col = col + st * sb * 3.8;
        }
        // Layer 2: Medium crisp stars
        let sg2 = floor(sdir * 210.0);
        let sf2 = fract(sdir * 210.0) - vec3<f32>(0.5);
        let sh2 = fract(sin(dot(sg2, vec3<f32>(41.231, 19.713, 83.417))) * 29431.7123);
        if (sh2 > 0.968) {
            let d2 = clamp(1.0 - length(sf2) * 2.5, 0.0, 1.0);
            let tw2 = 0.65 + 0.35 * sin(t * 3.2 + sh2 * 600.0);
            col = col + vec3<f32>(0.84, 0.90, 1.0) * smoothstep(0.968, 0.998, sh2) * d2 * d2 * tw2 * h_fade * 2.2;
        }
        // Layer 3: Milky Way galactic band + star dust (WS037)
        let mw_plane = abs(dot(sdir, normalize(vec3<f32>(0.42, 0.55, -0.72))));
        let mw_band = exp(-mw_plane * 5.2) * scene.dragon_wind_stars.w;
        let mw_noise = ds_value_noise3(sdir * 6.5) * 0.6 + ds_value_noise3(sdir * 14.0) * 0.4;
        col = col + vec3<f32>(0.42, 0.52, 0.82) * mw_band * mw_noise * h_fade * 0.34;
        // Dynamic Moon with Astronomical Phase Shading + Lunar Corona (WS031–WS033)
        let moon_raw = scene.dragon_celestial_params.xyz;
        let moon_dir = select(normalize(vec3<f32>(0.48, 0.28, 0.83)), normalize(moon_raw), dot(moon_raw, moon_raw) > 0.05);
        let mdot = max(dot(dir, moon_dir), 0.0);
        let phase_angle = (scene.dragon_celestial_params.w - 0.5) * 6.2831853;
        let moon_right = normalize(cross(vec3<f32>(0.0, 1.0, 0.0), moon_dir) + vec3<f32>(1e-4, 0.0, 0.0));
        let local_x = dot(dir - moon_dir, moon_right) / 0.042;
        let lit_side = smoothstep(-0.35, 0.35, local_x * sin(phase_angle) + cos(phase_angle));
        let m_halo = (pow(mdot, 16.0) * 0.045 + pow(mdot, 110.0) * 0.35) * (0.25 + 0.75 * max(cos(phase_angle) * 0.5 + 0.5, 0.1));
        let m_disc = smoothstep(0.9984, 0.9991, mdot) * 2.2 * lit_side;
        col = col + vec3<f32>(0.90, 0.94, 1.0) * (m_halo + m_disc) * celestial_visibility * cloud_trans;
    }

    if (HDR_TARGET && scene.mode_snap.x == 0.0) {
        return vec4<f32>(pow(max(col, vec3<f32>(0.0)), vec3<f32>(2.2)), 1.0);
    }
    // Optional sky color quantization
    if (scene.ground_and_color_levels.w > 1.0) {
        let levels = scene.ground_and_color_levels.w;
        col = floor(col * levels + 0.5) / levels;
    }
    return vec4<f32>(clamp(col, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
}
"#,
    include_str!("sky_environment.wgsl"),
    include_str!("tonemap.wgsl"),
    include_str!("hdri_env.wgsl")
);

/// Pre-rendered background and depth-mask occlusion shader.
/// Renders a 2D pre-rendered room plate AND writes its matching depth-mask value to `frag_depth`,
/// allowing 3D characters to walk *behind* foreground pillars/furniture in hardware Vulkan Z-buffer!
pub const PRERENDERED_WGSL: &str = r#"
@group(0) @binding(0) var bg_plate: texture_2d<f32>;
@group(0) @binding(1) var depth_plate: texture_2d<f32>;
@group(0) @binding(2) var plate_sampler: sampler;

struct PreOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_prerendered(@builtin(vertex_index) vid: u32) -> PreOut {
    var pts = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 3.0, -1.0),
        vec2<f32>(-1.0,  3.0),
    );
    var out: PreOut;
    let p = pts[vid];
    out.pos = vec4<f32>(p, 0.5, 1.0);
    out.uv = vec2<f32>(p.x * 0.5 + 0.5, p.y * 0.5 + 0.5);
    return out;
}

struct FragOut {
    @location(0) color: vec4<f32>,
    @builtin(frag_depth) depth: f32,
};

@fragment
fn fs_prerendered(in: PreOut) -> FragOut {
    let col = textureSample(bg_plate, plate_sampler, in.uv);
    let d = textureSample(depth_plate, plate_sampler, in.uv).r;
    var out: FragOut;
    out.color = vec4<f32>(col.rgb, 1.0);
    out.depth = clamp(d, 0.01, 0.9999);
    return out;
}
"#;

/// Vulkan depth shaders for opaque and alpha masked shadow casters.
pub const SHADOW_WGSL: &str = concat!(
    r#"
struct ShadowPush {
    light_mvp: mat4x4<f32>,
    alpha_params: vec4<f32>, // x=opacity, y=cutoff, z=sample albedo
};
var<immediate> spc: ShadowPush;

struct VsIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) color: vec4<f32>,
};

fn project_shadow_vertex(pos: vec3<f32>) -> vec4<f32> {
    let dp_signed_r = spc.alpha_params.w;
    if (abs(dp_signed_r) <= 0.001) {
        return spc.light_mvp * vec4<f32>(pos, 1.0);
    }
    // Mandato 44 WS04: True 360-degree Dual-Paraboloid Omnidirectional Hemisphere Projection (100% camera-independent!)
    let hemi = select(-1.0, 1.0, dp_signed_r > 0.0);
    let max_r = abs(dp_signed_r);
    let lp = (spc.light_mvp * vec4<f32>(pos, 1.0)).xyz;
    let dist = length(lp);
    let d = lp / max(dist, 0.0001);
    let dz = d.z * hemi;
    let denom = max(dz + 1.0, 0.08);
    let xy = d.xy / denom;
    let z = select(clamp(dist / max_r, 0.0, 1.0), 1.5, dz < -0.25);
    return vec4<f32>(xy, z, 1.0);
}

@vertex
fn vs_shadow(in: VsIn) -> @builtin(position) vec4<f32> {
    return project_shadow_vertex(in.pos);
}

struct MaskedShadowVertex {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) alpha: f32,
};

@group(0) @binding(3) var shadow_albedo: texture_2d<f32>;
@group(0) @binding(4) var shadow_albedo_sampler: sampler;

@vertex
fn vs_shadow_masked(in: VsIn) -> MaskedShadowVertex {
    return MaskedShadowVertex(project_shadow_vertex(in.pos), in.uv, in.color.a);
}

@fragment
fn fs_shadow_masked(in: MaskedShadowVertex) {
    let sampled_alpha = textureSample(shadow_albedo, shadow_albedo_sampler, in.uv).a;
    let tex_alpha = select(1.0, sampled_alpha, spc.alpha_params.z > 0.5);
    if (material_surface_alpha(spc.alpha_params.x, in.alpha, tex_alpha) < spc.alpha_params.y) {
        discard;
    }
}
"#,
    include_str!("material_alpha.wgsl")
);

/// Native Vulkan egui UI overlay shader (renders the Unreal-style Editor UI directly on Vulkan).
pub const EGUI_WGSL: &str = r#"
struct UiPush {
    screen_size: vec2<f32>,
};
var<immediate> ui_pc: UiPush;

@group(0) @binding(0) var font_tex: texture_2d<f32>;
@group(0) @binding(1) var font_sampler: sampler;

struct VsIn {
    @location(0) pos: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>,
};

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
};

@vertex
fn vs_ui(in: VsIn) -> VsOut {
    var out: VsOut;
    let x = 2.0 * in.pos.x / ui_pc.screen_size.x - 1.0;
    let y = 2.0 * in.pos.y / ui_pc.screen_size.y - 1.0;
    out.clip_pos = vec4<f32>(x, y, 0.0, 1.0);
    out.uv = in.uv;
    out.color = in.color;
    return out;
}

@fragment
fn fs_ui(in: VsOut) -> @location(0) vec4<f32> {
    let tex = textureSample(font_tex, font_sampler, in.uv);
    return in.color * tex;
}
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_shaders_compile_to_spirv() {
        let vs = compile_wgsl_to_spirv(SCENE_WGSL, "vs_main", naga::ShaderStage::Vertex).unwrap();
        let fs = compile_wgsl_to_spirv(SCENE_WGSL, "fs_main", naga::ShaderStage::Fragment).unwrap();
        assert!(!vs.is_empty() && !fs.is_empty());

        let uvs = compile_wgsl_to_spirv(EGUI_WGSL, "vs_ui", naga::ShaderStage::Vertex).unwrap();
        let ufs = compile_wgsl_to_spirv(EGUI_WGSL, "fs_ui", naga::ShaderStage::Fragment).unwrap();
        assert!(!uvs.is_empty() && !ufs.is_empty());

        let svs =
            compile_wgsl_to_spirv(SHADOW_WGSL, "vs_shadow", naga::ShaderStage::Vertex).unwrap();
        let masked_vs =
            compile_wgsl_to_spirv(SHADOW_WGSL, "vs_shadow_masked", naga::ShaderStage::Vertex)
                .unwrap();
        let masked_fs =
            compile_wgsl_to_spirv(SHADOW_WGSL, "fs_shadow_masked", naga::ShaderStage::Fragment)
                .unwrap();
        assert!(!svs.is_empty() && !masked_vs.is_empty() && !masked_fs.is_empty());

        let sky_v = compile_wgsl_to_spirv(SKY_WGSL, "vs_sky", naga::ShaderStage::Vertex).unwrap();
        let sky_f = compile_wgsl_to_spirv(SKY_WGSL, "fs_sky", naga::ShaderStage::Fragment).unwrap();
        assert!(!sky_v.is_empty() && !sky_f.is_empty());

        let pre_v = compile_wgsl_to_spirv(
            PRERENDERED_WGSL,
            "vs_prerendered",
            naga::ShaderStage::Vertex,
        )
        .unwrap();
        let pre_f = compile_wgsl_to_spirv(
            PRERENDERED_WGSL,
            "fs_prerendered",
            naga::ShaderStage::Fragment,
        )
        .unwrap();
        assert!(!pre_v.is_empty() && !pre_f.is_empty());

        let cull_cs = compile_wgsl_to_spirv(
            crate::gpu_driven::GPU_CULL_COMPACT_WGSL,
            "cs_cull_compact",
            naga::ShaderStage::Compute,
        )
        .unwrap();
        assert!(!cull_cs.is_empty());
    }

    #[test]
    fn test_naga28_ray_query_spirv14_compiles() {
        const RT_PROBE_WGSL: &str = r#"
enable wgpu_ray_query;

@group(0) @binding(0) var acc_struct: acceleration_structure;
@group(0) @binding(1) var<storage, read_write> out_hits: array<vec4<f32>>;

@compute @workgroup_size(8, 8, 1)
fn cs_rt_probe(@builtin(global_invocation_id) gid: vec3<u32>) {
    var rq: ray_query;
    let desc = RayDesc(0u, 0xFFu, 0.01, 100.0, vec3<f32>(0.0, 1.5, 5.0), vec3<f32>(0.0, 0.0, -1.0));
    rayQueryInitialize(&rq, acc_struct, desc);
    while (rayQueryProceed(&rq)) {}
    let hit = rayQueryGetCommittedIntersection(&rq);
    let idx = gid.y * 8u + gid.x;
    out_hits[idx] = vec4<f32>(hit.t, f32(hit.kind), f32(hit.instance_custom_data), f32(hit.primitive_index));
}
"#;
        let spv =
            compile_wgsl_to_spirv_rtx(RT_PROBE_WGSL, "cs_rt_probe", naga::ShaderStage::Compute)
                .expect("Naga 28 must compile wgpu_ray_query to SPIR-V 1.4");
        assert!(
            spv.len() > 64,
            "SPIR-V 1.4 ray query module must be non-empty"
        );
    }
}
