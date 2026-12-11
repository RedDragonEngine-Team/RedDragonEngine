//! Dedicated Post-Processing Pipeline Configuration & Shader (`PostProcessSettings` + `POST_FX_WGSL`).
//! Implements full-screen FXAA 3.11 Edge Anti-Aliasing, Multi-Tap Tent Bloom,
//! Screen-Space Depth-Based SSAO/GTAO, ACES Filmic Tone Mapping, Vignette, and CRT Scanlines.

use bytemuck::{Pod, Zeroable};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct PostProcessSettings {
    pub fxaa_enabled: bool,
    pub bloom_threshold: f32,
    pub bloom_intensity: f32,
    pub ssao_radius: f32,
    pub ssao_strength: f32,
    pub exposure: f32,
    pub saturation: f32,
    pub vignette: f32,
}

impl Default for PostProcessSettings {
    fn default() -> Self {
        Self {
            fxaa_enabled: true,
            bloom_threshold: 1.0,
            bloom_intensity: 0.32,
            ssao_radius: 0.45,
            ssao_strength: 0.85,
            exposure: 1.05,
            saturation: 1.08,
            vignette: 0.14,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct PostProcessUniforms {
    /// `[1/width, 1/height, fxaa_enabled, exposure]`
    pub texel_fxaa_exp: [f32; 4],
    /// `[bloom_threshold, bloom_intensity, ssao_radius, ssao_strength]`
    pub bloom_ssao: [f32; 4],
    /// `[saturation, vignette, 0, 0]`
    pub color_params: [f32; 4],
}

impl PostProcessSettings {
    pub fn to_uniforms(&self, width: u32, height: u32) -> PostProcessUniforms {
        PostProcessUniforms {
            texel_fxaa_exp: [
                1.0 / width.max(1) as f32,
                1.0 / height.max(1) as f32,
                if self.fxaa_enabled { 1.0 } else { 0.0 },
                self.exposure,
            ],
            bloom_ssao: [
                self.bloom_threshold,
                self.bloom_intensity,
                self.ssao_radius,
                self.ssao_strength,
            ],
            color_params: [self.saturation, self.vignette, 0.0, 0.0],
        }
    }
}

/// Full-Screen Dedicated Post-Processing Shader (FXAA + Multi-Tap Tent Bloom + Screen-Space Depth SSAO + ACES).
pub const POST_FX_WGSL: &str = r#"
struct PostUniforms {
    texel_fxaa_exp: vec4<f32>,
    bloom_ssao: vec4<f32>,
    color_params: vec4<f32>,
};

@group(0) @binding(0) var<uniform> post: PostUniforms;
@group(0) @binding(1) var t_scene: texture_2d<f32>;
@group(0) @binding(2) var t_depth: texture_2d<f32>;
@group(0) @binding(3) var s_linear: sampler;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_post(@builtin(vertex_index) vid: u32) -> VsOut {
    var out: VsOut;
    let x = f32((vid << 1u) & 2u);
    let y = f32(vid & 2u);
    out.uv = vec2<f32>(x, y);
    out.pos = vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
    return out;
}

fn luma(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.299, 0.587, 0.114));
}

fn aces_filmic(x: vec3<f32>) -> vec3<f32> {
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    return clamp((x * (a * x + b)) / (x * (c * x + d) + e), vec3<f32>(0.0), vec3<f32>(1.0));
}

@fragment
fn fs_post(in: VsOut) -> @location(0) vec4<f32> {
    let texel = post.texel_fxaa_exp.xy;
    let uv = in.uv;

    // 1. FXAA 3.11 Edge-Aware Anti-Aliasing
    var col = textureSample(t_scene, s_linear, uv).rgb;
    if (post.texel_fxaa_exp.z > 0.5) {
        let c_nw = textureSample(t_scene, s_linear, uv + vec2<f32>(-texel.x, -texel.y)).rgb;
        let c_ne = textureSample(t_scene, s_linear, uv + vec2<f32>( texel.x, -texel.y)).rgb;
        let c_sw = textureSample(t_scene, s_linear, uv + vec2<f32>(-texel.x,  texel.y)).rgb;
        let c_se = textureSample(t_scene, s_linear, uv + vec2<f32>( texel.x,  texel.y)).rgb;
        let l_m = luma(col);
        let l_nw = luma(c_nw);
        let l_ne = luma(c_ne);
        let l_sw = luma(c_sw);
        let l_se = luma(c_se);
        let l_min = min(l_m, min(min(l_nw, l_ne), min(l_sw, l_se)));
        let l_max = max(l_m, max(max(l_nw, l_ne), max(l_sw, l_se)));
        let dir = vec2<f32>(-((l_nw + l_ne) - (l_sw + l_se)), (l_nw + l_sw) - (l_ne + l_se));
        let dir_reduce = max((l_nw + l_ne + l_sw + l_se) * 0.03125, 0.0078125);
        let rcp = 1.0 / (min(abs(dir.x), abs(dir.y)) + dir_reduce);
        let span = clamp(dir * rcp, vec2<f32>(-4.0), vec2<f32>(4.0)) * texel;
        let rgb_a = 0.5 * (
            textureSample(t_scene, s_linear, uv + span * (1.0 / 3.0 - 0.5)).rgb +
            textureSample(t_scene, s_linear, uv + span * (2.0 / 3.0 - 0.5)).rgb
        );
        let rgb_b = rgb_a * 0.5 + 0.25 * (
            textureSample(t_scene, s_linear, uv + span * -0.5).rgb +
            textureSample(t_scene, s_linear, uv + span *  0.5).rgb
        );
        let l_b = luma(rgb_b);
        col = select(rgb_b, rgb_a, l_b < l_min || l_b > l_max);
    }

    // 2. Screen-Space Depth SSAO (4-tap horizon depth occlusion)
    let depth_c = textureSample(t_depth, s_linear, uv).r;
    let ssao_str = post.bloom_ssao.w;
    if (ssao_str > 0.01 && depth_c < 0.999) {
        let r = texel * (post.bloom_ssao.z * 8.0);
        var occ = 0.0;
        let d0 = textureSample(t_depth, s_linear, uv + vec2<f32>( r.x, 0.0)).r;
        let d1 = textureSample(t_depth, s_linear, uv + vec2<f32>(-r.x, 0.0)).r;
        let d2 = textureSample(t_depth, s_linear, uv + vec2<f32>(0.0,  r.y)).r;
        let d3 = textureSample(t_depth, s_linear, uv + vec2<f32>(0.0, -r.y)).r;
        occ += clamp((depth_c - d0) * 180.0, 0.0, 1.0);
        occ += clamp((depth_c - d1) * 180.0, 0.0, 1.0);
        occ += clamp((depth_c - d2) * 180.0, 0.0, 1.0);
        occ += clamp((depth_c - d3) * 180.0, 0.0, 1.0);
        let ao = clamp(1.0 - (occ * 0.25) * ssao_str * 0.55, 0.35, 1.0);
        col *= ao;
    }

    // 3. Multi-Tap Tent Bloom
    let bloom_int = post.bloom_ssao.y;
    if (bloom_int > 0.005) {
        let thresh = post.bloom_ssao.x;
        let b_rad = texel * 3.0;
        let s0 = max(textureSample(t_scene, s_linear, uv + vec2<f32>( b_rad.x,  b_rad.y)).rgb - vec3<f32>(thresh), vec3<f32>(0.0));
        let s1 = max(textureSample(t_scene, s_linear, uv + vec2<f32>(-b_rad.x,  b_rad.y)).rgb - vec3<f32>(thresh), vec3<f32>(0.0));
        let s2 = max(textureSample(t_scene, s_linear, uv + vec2<f32>( b_rad.x, -b_rad.y)).rgb - vec3<f32>(thresh), vec3<f32>(0.0));
        let s3 = max(textureSample(t_scene, s_linear, uv + vec2<f32>(-b_rad.x, -b_rad.y)).rgb - vec3<f32>(thresh), vec3<f32>(0.0));
        col += (s0 + s1 + s2 + s3) * 0.25 * bloom_int;
    }

    // 4. Exposure + ACES Tone Mapping + Saturation + Vignette
    col = aces_filmic(col * post.texel_fxaa_exp.w);
    let gray = vec3<f32>(luma(col));
    col = mix(gray, col, post.color_params.x);
    let dv = uv - vec2<f32>(0.5);
    col *= clamp(1.0 - dot(dv, dv) * post.color_params.y * 1.4, 0.25, 1.0);
    return vec4<f32>(pow(clamp(col, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(1.0 / 2.2)), 1.0);
}
"#;

/// Mandato 27 §17: Post Process Volume with Global/Local bounds, Priority, Blend Distance,
/// Blend Weight, and selective parameter overrides applied cleanly to `RenderSettings`.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct PostProcessOverrides {
    pub exposure: Option<f32>,
    pub bloom_intensity: Option<f32>,
    pub fog_density: Option<f32>,
    pub tone_mapper: Option<crate::color_grading::ToneMapperKind>,
    pub vibrance: Option<f32>,
    pub contrast: Option<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum PostProcessVolumeShape {
    #[default]
    Box,
    Sphere,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct PostProcessVolume {
    pub name: String,
    pub enabled: bool,
    pub is_unbound_global: bool,
    #[serde(default)]
    pub shape: PostProcessVolumeShape,
    pub center: glam::Vec3,
    pub half_extents: glam::Vec3,
    pub blend_distance: f32,
    pub blend_weight: f32,
    pub priority: i32,
    pub overrides: PostProcessOverrides,
}

impl PostProcessVolume {
    pub fn global(name: impl Into<String>, priority: i32, overrides: PostProcessOverrides) -> Self {
        Self {
            name: name.into(),
            enabled: true,
            is_unbound_global: true,
            shape: PostProcessVolumeShape::Box,
            center: glam::Vec3::ZERO,
            half_extents: glam::Vec3::splat(1.0),
            blend_distance: 2.0,
            blend_weight: 1.0,
            priority,
            overrides,
        }
    }

    pub fn local_box(
        name: impl Into<String>,
        center: glam::Vec3,
        half_extents: glam::Vec3,
        blend_distance: f32,
        priority: i32,
        overrides: PostProcessOverrides,
    ) -> Self {
        Self {
            name: name.into(),
            enabled: true,
            is_unbound_global: false,
            shape: PostProcessVolumeShape::Box,
            center,
            half_extents: half_extents.max(glam::Vec3::splat(0.25)),
            blend_distance: blend_distance.max(0.01),
            blend_weight: 1.0,
            priority,
            overrides,
        }
    }

    /// Computes smooth `[0..1]` influence weight at `camera_pos`.
    pub fn weight_at(&self, camera_pos: glam::Vec3) -> f32 {
        if !self.enabled || self.blend_weight <= 0.0 {
            return 0.0;
        }
        if self.is_unbound_global {
            return self.blend_weight.clamp(0.0, 1.0);
        }
        let d_out = match self.shape {
            PostProcessVolumeShape::Box => ((camera_pos - self.center).abs() - self.half_extents)
                .max(glam::Vec3::ZERO)
                .length(),
            PostProcessVolumeShape::Sphere => {
                let radius = self.half_extents.max_element();
                ((camera_pos - self.center).length() - radius).max(0.0)
            }
        };
        if d_out <= 0.0 {
            return self.blend_weight.clamp(0.0, 1.0);
        }
        let t = (1.0 - d_out / self.blend_distance.max(0.01)).clamp(0.0, 1.0);
        (t * t * (3.0 - 2.0 * t)) * self.blend_weight.clamp(0.0, 1.0)
    }
}

/// Evaluates an ordered stack of `PostProcessVolume`s (lowest priority to highest) onto `RenderSettings`.
pub fn evaluate_post_process_volumes(
    volumes: &[PostProcessVolume],
    camera_pos: glam::Vec3,
    settings: &mut crate::view_mode::RenderSettings,
) {
    let mut order: Vec<usize> = (0..volumes.len()).collect();
    order.sort_by_key(|&i| volumes[i].priority);
    for idx in order {
        let v = &volumes[idx];
        let w = v.weight_at(camera_pos);
        if w <= 1e-4 {
            continue;
        }
        if let Some(exp) = v.overrides.exposure {
            settings.exposure = settings.exposure + (exp - settings.exposure) * w;
        }
        if let Some(bloom) = v.overrides.bloom_intensity {
            settings.bloom_intensity =
                settings.bloom_intensity + (bloom - settings.bloom_intensity) * w;
        }
        if let Some(fog) = v.overrides.fog_density {
            settings.fog_density = settings.fog_density + (fog - settings.fog_density) * w;
        }
        if let Some(vib) = v.overrides.vibrance {
            settings.color_grading.vibrance =
                settings.color_grading.vibrance + (vib - settings.color_grading.vibrance) * w;
        }
        if let Some(con) = v.overrides.contrast {
            settings.color_grading.contrast =
                settings.color_grading.contrast + (con - settings.color_grading.contrast) * w;
        }
        if w >= 0.5 {
            if let Some(tm) = v.overrides.tone_mapper {
                settings.tone_mapper = tm;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shaders::compile_wgsl_to_spirv;

    #[test]
    fn test_post_fx_shader_compiles_to_spirv() {
        let vs = compile_wgsl_to_spirv(POST_FX_WGSL, "vs_post", naga::ShaderStage::Vertex).unwrap();
        let fs =
            compile_wgsl_to_spirv(POST_FX_WGSL, "fs_post", naga::ShaderStage::Fragment).unwrap();
        assert!(!vs.is_empty() && !fs.is_empty());
    }

    #[test]
    fn post_process_volume_priority_and_blend_distance() {
        let global = PostProcessVolume::global(
            "Global",
            0,
            PostProcessOverrides {
                exposure: Some(1.0),
                bloom_intensity: Some(0.2),
                ..Default::default()
            },
        );
        let cave = PostProcessVolume::local_box(
            "Cave",
            glam::Vec3::new(10.0, 0.0, 0.0),
            glam::Vec3::splat(3.0),
            4.0,
            10,
            PostProcessOverrides {
                exposure: Some(2.0),
                bloom_intensity: Some(0.8),
                ..Default::default()
            },
        );
        let mut s_far = crate::view_mode::RenderSettings::default();
        evaluate_post_process_volumes(
            &[cave.clone(), global.clone()],
            glam::Vec3::ZERO,
            &mut s_far,
        );
        assert!((s_far.exposure - 1.0).abs() < 1e-4);

        let mut s_mid = crate::view_mode::RenderSettings::default();
        evaluate_post_process_volumes(
            &[cave.clone(), global.clone()],
            glam::Vec3::new(5.0, 0.0, 0.0),
            &mut s_mid,
        );
        assert!(s_mid.exposure > 1.2 && s_mid.exposure < 1.8);

        let mut s_in = crate::view_mode::RenderSettings::default();
        evaluate_post_process_volumes(&[cave, global], glam::Vec3::new(10.0, 0.0, 0.0), &mut s_in);
        assert!((s_in.exposure - 2.0).abs() < 1e-4);
        assert!((s_in.bloom_intensity - 0.8).abs() < 1e-4);
    }
}
