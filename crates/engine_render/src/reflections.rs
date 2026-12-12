//! Mandato 26 — Phase D: DragonReflections (Hierarchical Screen-Space Reflections,
//! Karis Split-Sum GGX BRDF Integration LUT, and Probe/Sky/RT Fallback Compositor).
//!
//! 100% engine-generic, Vulkan 1.3+ compute shader validated via naga WGSL → SPIR-V.

use crate::probes::LightProbeFramework;
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3, Vec4};
use serde::{Deserialize, Serialize};

/// Uniform block for the Hierarchical Screen-Space Reflection (SSR) compute pass.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct SsrUniformsPod {
    pub view: [[f32; 4]; 4],
    pub proj: [[f32; 4]; 4],
    pub inv_proj: [[f32; 4]; 4],
    pub screen_size: [f32; 4], // (w, h, 1/w, 1/h)
    /// (max_steps, thickness, max_roughness, fade_edge_margin)
    pub ray_params: [f32; 4],
    /// (stride_px, max_distance_m, temporal_weight, frame_index_f32)
    pub quality_params: [f32; 4],
    /// Active view rectangle in framebuffer pixels.
    pub viewport: [f32; 4],
}

impl Default for SsrUniformsPod {
    fn default() -> Self {
        Self {
            view: Mat4::IDENTITY.to_cols_array_2d(),
            proj: Mat4::IDENTITY.to_cols_array_2d(),
            inv_proj: Mat4::IDENTITY.to_cols_array_2d(),
            screen_size: [1920.0, 1080.0, 1.0 / 1920.0, 1.0 / 1080.0],
            ray_params: [64.0, 0.25, 0.55, 0.08],
            quality_params: [2.0, 64.0, 0.90, 0.0],
            viewport: [0.0, 0.0, 1920.0, 1080.0],
        }
    }
}

/// Diagnostic screen-space reflection ray march against scene depth.
/// Output carries hit UV, roughness fade and confidence; it is not radiance.
/// The symbol retains its existing name; this viewport pass uses fixed steps
/// and binary hit refinement, not a hierarchical depth traversal.
pub const SSR_HIERARCHICAL_WGSL: &str = r#"
struct SsrUniforms {
    view: mat4x4<f32>,
    proj: mat4x4<f32>,
    inv_proj: mat4x4<f32>,
    screen_size: vec4<f32>,
    ray_params: vec4<f32>,
    quality_params: vec4<f32>,
    viewport: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u: SsrUniforms;
@group(0) @binding(2) var normal_rough_tex: texture_2d<f32>;
@group(0) @binding(3) var depth_tex: texture_depth_2d;
@group(0) @binding(5) var surface_tex: texture_2d<f32>;
@group(0) @binding(6) var environment_tex: texture_2d<f32>;
@group(0) @binding(4) var ssr_out: texture_storage_2d<rgba16float, write>;

fn reconstruct_view_pos(pixel: vec2<f32>, depth: f32) -> vec3<f32> {
    // Vulkan projection already flips Y; viewport height is positive.
    let local = (pixel - u.viewport.xy) / u.viewport.zw;
    let ndc = vec4<f32>(local * 2.0 - vec2<f32>(1.0), depth, 1.0);
    let vp = u.inv_proj * ndc;
    return vp.xyz / max(abs(vp.w), 1e-6);
}

fn project_to_pixel(view_pos: vec3<f32>) -> vec2<f32> {
    let clip = u.proj * vec4<f32>(view_pos, 1.0);
    let inv_w = 1.0 / max(abs(clip.w), 1e-6);
    let ndc = clip.xyz * inv_w;
    return u.viewport.xy + (ndc.xy * 0.5 + vec2<f32>(0.5)) * u.viewport.zw;
}

fn in_view(pixel: vec2<f32>) -> bool {
    return all(pixel >= u.viewport.xy) && all(pixel < u.viewport.xy + u.viewport.zw)
        && all(pixel >= vec2<f32>(0.0)) && all(pixel < u.screen_size.xy);
}

fn decode_oct(encoded: vec2<f32>) -> vec3<f32> {
    let xy = encoded * 2.0 - vec2<f32>(1.0);
    let z = 1.0 - abs(xy.x) - abs(xy.y);
    let signs = select(vec2<f32>(-1.0), vec2<f32>(1.0), xy >= vec2<f32>(0.0));
    let reflected = (vec2<f32>(1.0) - abs(xy.yx)) * signs;
    return normalize(vec3<f32>(select(xy, reflected, z < 0.0), z));
}

fn edge_fade(uv: vec2<f32>, margin: f32) -> f32 {
    let d = min(min(uv.x, 1.0 - uv.x), min(uv.y, 1.0 - uv.y));
    return clamp(d / max(margin, 1e-4), 0.0, 1.0);
}

@compute @workgroup_size(8, 8, 1)
fn ssr_trace_main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let w = u32(u.screen_size.x);
    let h = u32(u.screen_size.y);
    if (gid.x >= w || gid.y >= h) {
        return;
    }

    let pix = vec2<i32>(i32(gid.x), i32(gid.y));
    let max_pix = vec2<i32>(i32(w) - 1, i32(h) - 1);
    let pixel = vec2<f32>(pix) + vec2<f32>(0.5);
    let depth = textureLoad(depth_tex, pix, 0);
    if (!in_view(pixel) || depth >= 0.9999 || depth <= 0.0) {
        textureStore(ssr_out, pix, vec4<f32>(0.0, 0.0, 0.0, 0.0));
        return;
    }

    let is_beauty_mode = u.quality_params.z < 0.0;
    var nr: vec4<f32>;
    if is_beauty_mode {
        nr = textureLoad(surface_tex, pix, 0);
    } else {
        nr = textureLoad(normal_rough_tex, pix, 0);
    }
    let roughness = clamp(nr.b, 0.0, 1.0);
    let max_rough = u.ray_params.z;
    if roughness >= max_rough {
        textureStore(ssr_out, pix, vec4<f32>(0.0));
        return;
    }
    let view_pos = reconstruct_view_pos(pixel, depth);
    let view_n = normalize((u.view * vec4<f32>(decode_oct(nr.rg), 0.0)).xyz);
    let view_dir = normalize(view_pos);
    let refl_dir = reflect(view_dir, view_n);

    let max_steps = u32(clamp(u.ray_params.x, 8.0, 96.0));
    // Mandato 44 WS07: Roughness-adaptive SSR step count!
    // Mirrors & smooth surfaces get full 64 crisp steps; rougher glossy surfaces adapt down to 20 steps (~40% faster!).
    let rough_ratio = clamp(roughness / max(max_rough, 0.01), 0.0, 1.0);
    let eff_steps = select(
        max_steps,
        u32(clamp(mix(f32(max_steps), 20.0, rough_ratio), 20.0, f32(max_steps))),
        is_beauty_mode,
    );
    let bisect_steps = select(6u, 4u, is_beauty_mode && rough_ratio > 0.45);
    let thickness = max(u.ray_params.y, 0.02);
    let max_dist = max(u.quality_params.y, 4.0);

    var hit = false;
    var hit_pixel = vec2<f32>(0.0);
    var hit_t = max_dist;
    var thick_conf = 1.0;
    let start = view_pos + view_n * 0.025;
    var prev_pos = start;
    var was_in_front = false;
    // Gentle 0.32-step IGN offset eliminates staircase banding WITHOUT fraying grazing sphere/furniture silhouettes!
    let ign = fract(52.9829189 * fract(0.06711056 * pixel.x + 0.00583715 * pixel.y));
    let stbn = select(0.0, (ign - 0.5) * 0.32, is_beauty_mode);
    let t_near = 0.035;
    let log_ratio = log(max(max_dist / t_near, 2.0));

    for (var i = 1u; i <= eff_steps; i = i + 1u) {
        let s_norm = clamp((f32(i) - 0.5 + stbn) / f32(eff_steps), 0.0, 1.0);
        let t = mix(t_near * exp(log_ratio * s_norm), s_norm * max_dist, 0.28);
        let sample_pos = start + refl_dir * t;
        if (sample_pos.z >= -0.001) { break; }
        let projected = project_to_pixel(sample_pos);
        if (!in_view(projected)) {
            break;
        }
        let scene_depth = textureLoad(depth_tex, vec2<i32>(projected), 0);
        let scene_pos = reconstruct_view_pos(projected, scene_depth);
        let delta_z = scene_pos.z - sample_pos.z;
        let eff_thickness = thickness * (0.55 + 0.065 * t);
        if (scene_depth < 1.0 && delta_z >= 0.0 && was_in_front) {
            var lo = prev_pos;
            var hi = sample_pos;
            var penetration = delta_z;
            hit_pixel = projected;
            hit_t = t;
            for (var r = 0u; r < bisect_steps; r = r + 1u) {
                let mid = (lo + hi) * 0.5;
                let m_pixel = project_to_pixel(mid);
                let m_depth = textureLoad(depth_tex, vec2<i32>(m_pixel), 0);
                let m_scene = reconstruct_view_pos(m_pixel, m_depth);
                if (m_depth < 1.0 && m_scene.z - mid.z >= 0.0) {
                    hi = mid;
                    hit_pixel = m_pixel;
                    hit_t = length(mid - start);
                    penetration = m_scene.z - mid.z;
                } else {
                    lo = mid;
                }
            }
            // Smooth thickness falloff instead of hard binary cliff eliminates ragged silhouette fringes on floor reflections!
            if (penetration <= eff_thickness * 1.25 && distance(hit_pixel, pixel) >= 1.5) {
                thick_conf = 1.0 - smoothstep(eff_thickness * 0.45, eff_thickness * 1.25, penetration);
                hit = thick_conf > 0.01;
                if hit { break; }
            }
        }
        was_in_front = scene_depth >= 1.0 || delta_z < 0.0;
        prev_pos = sample_pos;
    }

    if (!hit) {
        textureStore(ssr_out, pix, vec4<f32>(0.0, 0.0, 0.0, 0.0));
        return;
    }

    let hit_uv = (hit_pixel - u.viewport.xy) / u.viewport.zw;
    let rough_fade = clamp(1.0 - (roughness / max(max_rough, 1e-4)), 0.0, 1.0);
    let screen_fade = edge_fade(hit_uv, u.ray_params.w);
    let confidence = rough_fade * screen_fade * thick_conf;
    if (is_beauty_mode) {
        // 9-Tap Bilateral Depth- & Karis-Weighted Anisotropic Grazing Ray-Cone Glossy Filter:
        // Crisp at contact (`hit_t -> 0`), naturally elongated along grazing reflections (wet streets / wood floors),
        // and bilaterally guarded against foreground silhouette depth bleeding & single-pixel HDR fireflies!
        let hp = clamp(vec2<i32>(hit_pixel), vec2<i32>(0), max_pix);
        let center_d = textureLoad(depth_tex, hp, 0);
        let center_vz = reconstruct_view_pos(vec2<f32>(hp) + vec2<f32>(0.5), center_d).z;
        let cone_r = clamp(hit_t * roughness * 4.2, 0.0, 8.5);
        var hit_rgb = max(textureLoad(normal_rough_tex, hp, 0).rgb -
                          textureLoad(environment_tex, hp, 0).rgb, vec3<f32>(0.0));
        if (cone_r >= 0.75) {
            let ndv_view = clamp(dot(-view_dir, view_n), 0.05, 1.0);
            let screen_ray = hit_pixel - pixel;
            let ray_axis = select(vec2<f32>(0.0, 1.0), normalize(screen_ray), dot(screen_ray, screen_ray) > 1.0);
            let ray_perp = vec2<f32>(-ray_axis.y, ray_axis.x);
            let graze_elong = mix(1.85, 1.0, ndv_view);
            let center_luma = dot(hit_rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
            let center_kw = 1.0 / (1.0 + center_luma * 0.25);
            var acc = hit_rgb * (1.8 * center_kw);
            var wsum = 1.8 * center_kw;
            let rot_ang = ign * 6.2831853;
            for (var k = 0u; k < 8u; k = k + 1u) {
                let rk = sqrt((f32(k) + 0.5) / 8.0) * cone_r;
                let th = f32(k) * 2.3999632 + rot_ang;
                let local_off = vec2<f32>(cos(th) * graze_elong, sin(th) * (1.0 / graze_elong)) * rk;
                let screen_off = ray_axis * local_off.x + ray_perp * local_off.y;
                // Renormalise the visible footprint instead of repeating edge texels.
                let sp = vec2<i32>(round(hit_pixel + screen_off));
                if (any(sp < vec2<i32>(0)) || any(sp > max_pix)) { continue; }
                let sd = textureLoad(depth_tex, sp, 0);
                if (sd < 0.9999) {
                    let svz = reconstruct_view_pos(vec2<f32>(sp) + vec2<f32>(0.5), sd).z;
                    let dz_w = exp(-abs(svz - center_vz) * 2.4);
                    if (dz_w > 0.05) {
                        let c = max(textureLoad(normal_rough_tex, sp, 0).rgb -
                                    textureLoad(environment_tex, sp, 0).rgb, vec3<f32>(0.0));
                        let clum = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
                        let kw = dz_w / (1.0 + clum * 0.25);
                        acc += c * kw;
                        wsum += kw;
                    }
                }
            }
            hit_rgb = acc / max(wsum, 1e-4);
        }
        let distance_weight = 1.0 - smoothstep(0.68 * max_dist, max_dist, hit_t);
        let facing = 1.0 - smoothstep(0.15, 0.98, refl_dir.z);
        textureStore(ssr_out, pix, vec4<f32>(hit_rgb, confidence * distance_weight * facing));
    } else {
        // Diagnostic only: hit UV + material fade + confidence.
        textureStore(ssr_out, pix, vec4<f32>(hit_uv, rough_fade, confidence));
    }
}
"#;

/// Configuration for the DragonReflections multi-tier reflection hierarchy:
/// `RT Reflections (optional in Hybrid)` → `Hi-Z SSR` → `Local Box-Parallax Probes` → `Sky IBL`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReflectionSystemConfig {
    pub ssr_enabled: bool,
    pub ssr_max_steps: u32,
    pub ssr_thickness: f32,
    pub ssr_max_roughness: f32,
    pub ssr_edge_fade: f32,
    pub rt_reflections_enabled: bool,
    pub rt_max_roughness: f32,
    pub probe_fallback_enabled: bool,
    pub sky_ibl_intensity: f32,
}

impl Default for ReflectionSystemConfig {
    fn default() -> Self {
        Self {
            ssr_enabled: true,
            ssr_max_steps: 64,
            ssr_thickness: 0.25,
            ssr_max_roughness: 0.55,
            ssr_edge_fade: 0.08,
            rt_reflections_enabled: false,
            rt_max_roughness: 0.65,
            probe_fallback_enabled: true,
            sky_ibl_intensity: 1.0,
        }
    }
}

impl ReflectionSystemConfig {
    /// Composites reflection radiance along the physically ordered fallback chain:
    /// `SSR/RT (weighted by confidence)` → `Local Reflection Probe` → `Sky IBL`.
    pub fn composite_reflection(
        &self,
        world_pos: Vec3,
        normal: Vec3,
        refl_dir: Vec3,
        roughness: f32,
        ssr_rgba: Vec4,
        probes: &LightProbeFramework,
        sky_ibl_rgb: Vec3,
    ) -> Vec3 {
        let mut fallback = sky_ibl_rgb * self.sky_ibl_intensity;
        if self.probe_fallback_enabled {
            if let Some((probe_irr, _corr_r, weight)) =
                probes.sample_at(world_pos, normal, refl_dir)
            {
                fallback = fallback.lerp(probe_irr, weight.clamp(0.0, 1.0));
            }
        }
        if !self.ssr_enabled || roughness > self.ssr_max_roughness {
            return fallback;
        }
        let conf = ssr_rgba.w.clamp(0.0, 1.0);
        let ssr_rgb = Vec3::new(ssr_rgba.x, ssr_rgba.y, ssr_rgba.z);
        fallback.lerp(ssr_rgb, conf)
    }
}

/// Karis 2013 Split-Sum GGX BRDF Integration LUT (`RG16F` / `[f32; 2]` per texel: `(scale, bias)`).
#[derive(Debug, Clone)]
pub struct BrdfIntegrationLut {
    pub size: u32,
    /// Row-major `size * size` entries indexed by `[roughness_y * size + ndotv_x]`.
    pub data: Vec<[f32; 2]>,
}

#[inline]
fn radical_inverse_vdc(mut bits: u32) -> f32 {
    bits = bits.rotate_right(16);
    bits = ((bits & 0x5555_5555) << 1) | ((bits & 0xAAAA_AAAA) >> 1);
    bits = ((bits & 0x3333_3333) << 2) | ((bits & 0xCCCC_CCCC) >> 2);
    bits = ((bits & 0x0F0F_0F0F) << 4) | ((bits & 0xF0F0_F0F0) >> 4);
    bits = ((bits & 0x00FF_00FF) << 8) | ((bits & 0xFF00_FF00) >> 8);
    (bits as f32) * 2.328_306_4e-10
}

#[inline]
fn geometry_schlick_ggx_ibl(n_dot_v: f32, roughness: f32) -> f32 {
    let a = roughness;
    let k = (a * a) * 0.5;
    n_dot_v / (n_dot_v * (1.0 - k) + k).max(1e-6)
}

#[inline]
fn geometry_smith_ibl(n_dot_v: f32, n_dot_l: f32, roughness: f32) -> f32 {
    geometry_schlick_ggx_ibl(n_dot_v, roughness) * geometry_schlick_ggx_ibl(n_dot_l, roughness)
}

impl BrdfIntegrationLut {
    /// Generates a physically accurate Karis GGX Split-Sum BRDF LUT of `size x size` texels.
    pub fn generate(size: u32, sample_count: u32) -> Self {
        let size = size.max(16);
        let samples = sample_count.max(16);
        let mut data = vec![[0.0f32; 2]; (size * size) as usize];

        for y in 0..size {
            let roughness = ((y as f32 + 0.5) / size as f32).clamp(0.02, 1.0);
            let a = roughness * roughness;
            let a2 = a * a;
            for x in 0..size {
                let n_dot_v = ((x as f32 + 0.5) / size as f32).clamp(0.001, 1.0);
                let v = Vec3::new((1.0 - n_dot_v * n_dot_v).max(0.0).sqrt(), 0.0, n_dot_v);

                let mut scale = 0.0f32;
                let mut bias = 0.0f32;
                for i in 0..samples {
                    let xi_x = i as f32 / samples as f32;
                    let xi_y = radical_inverse_vdc(i);
                    let phi = 2.0 * std::f32::consts::PI * xi_x;
                    let cos_theta = ((1.0 - xi_y) / (1.0 + (a2 - 1.0) * xi_y).max(1e-6))
                        .clamp(0.0, 1.0)
                        .sqrt();
                    let sin_theta = (1.0 - cos_theta * cos_theta).max(0.0).sqrt();
                    let h = Vec3::new(phi.cos() * sin_theta, phi.sin() * sin_theta, cos_theta);
                    let l = (2.0 * v.dot(h) * h - v).normalize_or_zero();

                    let n_dot_l = l.z.max(0.0);
                    let n_dot_h = h.z.max(0.0);
                    let v_dot_h = v.dot(h).max(0.0);
                    if n_dot_l > 0.0 {
                        let g = geometry_smith_ibl(n_dot_v, n_dot_l, roughness);
                        let g_vis = (g * v_dot_h) / (n_dot_h * n_dot_v).max(1e-6);
                        let fc = (1.0 - v_dot_h).powi(5);
                        scale += (1.0 - fc) * g_vis;
                        bias += fc * g_vis;
                    }
                }
                let inv_n = 1.0 / samples as f32;
                data[(y * size + x) as usize] = [
                    (scale * inv_n).clamp(0.0, 1.0),
                    (bias * inv_n).clamp(0.0, 1.0),
                ];
            }
        }
        Self { size, data }
    }

    /// Bilinear lookup of `(scale, bias)` for `(n_dot_v, roughness)`.
    pub fn sample(&self, n_dot_v: f32, roughness: f32) -> [f32; 2] {
        let max_i = (self.size - 1) as f32;
        let fx = (n_dot_v.clamp(0.0, 1.0) * max_i).clamp(0.0, max_i);
        let fy = (roughness.clamp(0.0, 1.0) * max_i).clamp(0.0, max_i);
        let x0 = fx.floor() as u32;
        let y0 = fy.floor() as u32;
        let x1 = (x0 + 1).min(self.size - 1);
        let y1 = (y0 + 1).min(self.size - 1);
        let tx = fx - x0 as f32;
        let ty = fy - y0 as f32;
        let c00 = self.data[(y0 * self.size + x0) as usize];
        let c10 = self.data[(y0 * self.size + x1) as usize];
        let c01 = self.data[(y1 * self.size + x0) as usize];
        let c11 = self.data[(y1 * self.size + x1) as usize];
        let top = [
            c00[0] + (c10[0] - c00[0]) * tx,
            c00[1] + (c10[1] - c00[1]) * tx,
        ];
        let bot = [
            c01[0] + (c11[0] - c01[0]) * tx,
            c01[1] + (c11[1] - c01[1]) * tx,
        ];
        [
            top[0] + (bot[0] - top[0]) * ty,
            top[1] + (bot[1] - top[1]) * ty,
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::probes::ReflectionProbe;
    use crate::shaders::compile_wgsl_to_spirv;

    #[test]
    fn ssr_hierarchical_wgsl_compiles_to_spirv() {
        let spv = compile_wgsl_to_spirv(
            SSR_HIERARCHICAL_WGSL,
            "ssr_trace_main",
            naga::ShaderStage::Compute,
        )
        .expect("SSR_HIERARCHICAL_WGSL must compile cleanly via naga");
        assert!(!spv.is_empty());
    }

    #[test]
    fn brdf_integration_lut_energy_conservation() {
        let lut = BrdfIntegrationLut::generate(32, 64);
        // Smooth surface at grazing angle has higher Fresnel bias, near-normal has high scale.
        let normal_smooth = lut.sample(0.95, 0.05);
        let grazing_smooth = lut.sample(0.05, 0.05);
        assert!(
            normal_smooth[0] > 0.85 && normal_smooth[0] <= 1.0,
            "smooth normal scale should be close to 1.0, got {normal_smooth:?}"
        );
        assert!(
            grazing_smooth[1] > normal_smooth[1],
            "grazing angle should have higher Fresnel bias than normal: {grazing_smooth:?} vs {normal_smooth:?}"
        );
        // Energy conservation: F0 * scale + bias <= 1.0 for F0 = 1.0
        for &[s, b] in &lut.data {
            assert!(
                s + b <= 1.05,
                "BRDF LUT must conserve energy: scale={s}, bias={b}"
            );
        }
    }

    #[test]
    fn reflection_compositor_falls_back_cleanly_from_ssr_to_probe_to_sky() {
        let cfg = ReflectionSystemConfig::default();
        let mut probes = LightProbeFramework::new();
        let p = ReflectionProbe::box_probe(1, "Hall", Vec3::ZERO, Vec3::splat(6.0));
        probes.add_reflection_probe(p);
        let sky = Vec3::new(0.2, 0.4, 0.8);

        // High confidence SSR overrides fallback
        let ssr_hit = cfg.composite_reflection(
            Vec3::ZERO,
            Vec3::Y,
            Vec3::Z,
            0.1,
            Vec4::new(1.0, 0.5, 0.25, 1.0),
            &probes,
            sky,
        );
        assert!((ssr_hit - Vec3::new(1.0, 0.5, 0.25)).length() < 1e-4);

        // Rough surface bypasses SSR and falls back to sky/probe
        let rough = cfg.composite_reflection(
            Vec3::new(100.0, 0.0, 0.0),
            Vec3::Y,
            Vec3::Z,
            0.9,
            Vec4::new(1.0, 0.0, 0.0, 1.0),
            &probes,
            sky,
        );
        assert!((rough - sky).length() < 1e-4);
    }
}
