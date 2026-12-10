//! Mandato 27 §20 — DragonWater: Generic Gerstner Wave Surface, Schlick Fresnel,
//! Beer-Lambert Depth Absorption, and Shoreline Foam (Realistic & Stylized/Anime presets).

use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct GerstnerWave {
    pub direction_xz: [f32; 2],
    pub steepness: f32,
    pub wavelength_m: f32,
    pub speed: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DragonWaterConfig {
    pub waves: [GerstnerWave; 4],
    pub shallow_color: [f32; 3],
    pub deep_color: [f32; 3],
    pub absorption_rgb: [f32; 3],
    pub foam_depth_threshold_m: f32,
    pub foam_color: [f32; 3],
    pub ior: f32,
    pub stylized_anime: bool,
}

impl Default for DragonWaterConfig {
    fn default() -> Self {
        Self::realistic_ocean()
    }
}

impl DragonWaterConfig {
    pub fn realistic_ocean() -> Self {
        Self {
            waves: [
                GerstnerWave { direction_xz: [0.85, 0.52], steepness: 0.22, wavelength_m: 18.0, speed: 1.0 },
                GerstnerWave { direction_xz: [0.32, 0.94], steepness: 0.16, wavelength_m: 11.0, speed: 1.15 },
                GerstnerWave { direction_xz: [-0.62, 0.78], steepness: 0.12, wavelength_m: 6.5, speed: 1.3 },
                GerstnerWave { direction_xz: [0.95, -0.30], steepness: 0.08, wavelength_m: 3.8, speed: 1.45 },
            ],
            shallow_color: [0.12, 0.54, 0.58],
            deep_color: [0.02, 0.11, 0.22],
            absorption_rgb: [0.42, 0.14, 0.06],
            foam_depth_threshold_m: 0.65,
            foam_color: [0.94, 0.97, 1.0],
            ior: 1.333,
            stylized_anime: false,
        }
    }

    pub fn anime_coastal() -> Self {
        Self {
            shallow_color: [0.18, 0.82, 0.92],
            deep_color: [0.05, 0.28, 0.68],
            absorption_rgb: [0.35, 0.10, 0.04],
            foam_depth_threshold_m: 0.85,
            stylized_anime: true,
            ..Self::realistic_ocean()
        }
    }

    /// Evaluates displaced world position & analytic surface normal for the 4-wave Gerstner stack.
    pub fn evaluate_gerstner(&self, xz: Vec2, time_s: f32) -> (Vec3, Vec3) {
        let mut disp = Vec3::ZERO;
        let mut tangent = Vec3::X;
        let mut binormal = Vec3::Z;

        for w in &self.waves {
            let d = Vec2::from(w.direction_xz).normalize_or_zero();
            let k = std::f32::consts::TAU / w.wavelength_m.max(0.5);
            let c = (9.81 / k).sqrt() * w.speed;
            let f = k * (d.dot(xz) - c * time_s);
            let a = w.steepness.clamp(0.0, 0.6) / k;
            let cos_f = f.cos();
            let sin_f = f.sin();

            disp.x += d.x * (a * cos_f);
            disp.y += a * sin_f;
            disp.z += d.y * (a * cos_f);

            let wa = k * a;
            tangent += Vec3::new(-d.x * d.x * wa * sin_f, d.x * wa * cos_f, -d.x * d.y * wa * sin_f);
            binormal += Vec3::new(-d.x * d.y * wa * sin_f, d.y * wa * cos_f, -d.y * d.y * wa * sin_f);
        }
        let normal = binormal.cross(tangent).normalize_or_zero();
        (Vec3::new(xz.x + disp.x, disp.y, xz.y + disp.z), normal)
    }

    /// Evaluates physically based Schlick Fresnel + Beer-Lambert depth absorption + shoreline foam.
    pub fn shade_surface(&self, normal: Vec3, view_dir: Vec3, water_depth_m: f32, sky_refl: Vec3) -> Vec3 {
        let n = normal.normalize_or_zero();
        let v = view_dir.normalize_or_zero();
        let ndv = n.dot(v).clamp(0.0, 1.0);
        let f0 = ((1.0 - self.ior) / (1.0 + self.ior)).powi(2);
        let fresnel = f0 + (1.0 - f0) * (1.0 - ndv).powi(5);

        let depth = water_depth_m.max(0.0);
        let trans = Vec3::new(
            (-depth * self.absorption_rgb[0]).exp(),
            (-depth * self.absorption_rgb[1]).exp(),
            (-depth * self.absorption_rgb[2]).exp(),
        );
        let shallow = Vec3::from(self.shallow_color);
        let deep = Vec3::from(self.deep_color);
        let refracted = deep.lerp(shallow, trans.y.clamp(0.0, 1.0)) * (Vec3::splat(0.35) + 0.65 * trans);

        let foam_t = (1.0 - depth / self.foam_depth_threshold_m.max(0.05)).clamp(0.0, 1.0);
        let foam_factor = if self.stylized_anime {
            if foam_t > 0.45 { 1.0 } else { 0.0 }
        } else {
            foam_t * foam_t
        };

        let body = refracted.lerp(sky_refl, fresnel.clamp(0.0, 1.0));
        body.lerp(Vec3::from(self.foam_color), foam_factor)
    }
}

/// WGSL compute shader for DragonWater Gerstner surface shading (validated via naga).
pub const DRAGON_WATER_WGSL: &str = r#"
struct WaterSample {
    xz_depth_time: vec4<f32>, // x, z, water_depth_m, time_s
    view_ior: vec4<f32>,      // xyz = view_dir, w = ior
    sky_refl: vec4<f32>,      // rgb = sky_refl
    out_rgb_y: vec4<f32>,     // rgb = shaded color, w = wave height y
};

@group(0) @binding(0) var<storage, read_write> samples: array<WaterSample>;

@compute @workgroup_size(64)
fn dragon_water_main(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= arrayLength(&samples)) { return; }
    let s = samples[id.x];
    let xz = s.xz_depth_time.xy;
    let depth = max(s.xz_depth_time.z, 0.0);
    let t = s.xz_depth_time.w;
    let d = normalize(vec2<f32>(0.85, 0.52));
    let k = 6.2831853 / 18.0;
    let c = sqrt(9.81 / k);
    let f = k * (dot(d, xz) - c * t);
    let a = 0.22 / k;
    let y = a * sin(f);
    let n = normalize(vec3<f32>(-d.x * 0.22 * cos(f), 1.0, -d.y * 0.22 * cos(f)));
    let v = normalize(s.view_ior.xyz);
    let ndv = clamp(dot(n, v), 0.0, 1.0);
    let ior = s.view_ior.w;
    let f0 = ((1.0 - ior) / (1.0 + ior)) * ((1.0 - ior) / (1.0 + ior));
    let fresnel = f0 + (1.0 - f0) * pow(1.0 - ndv, 5.0);
    let trans_g = exp(-depth * 0.14);
    let refr = mix(vec3<f32>(0.02, 0.11, 0.22), vec3<f32>(0.12, 0.54, 0.58), trans_g);
    let foam = clamp(1.0 - depth / 0.65, 0.0, 1.0);
    let col = mix(mix(refr, s.sky_refl.rgb, fresnel), vec3<f32>(0.94, 0.97, 1.0), foam * foam);
    samples[id.x].out_rgb_y = vec4<f32>(col, y);
}
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shaders::{compile_wgsl_to_spirv, ShaderStage};

    #[test]
    fn dragon_water_wgsl_compiles_and_gerstner_fresnel_foam_behave_physically() {
        let spv = compile_wgsl_to_spirv(DRAGON_WATER_WGSL, "dragon_water_main", ShaderStage::Compute)
            .expect("DRAGON_WATER_WGSL must compile via naga");
        assert!(!spv.is_empty());

        let cfg = DragonWaterConfig::realistic_ocean();
        let (pos, n) = cfg.evaluate_gerstner(Vec2::new(4.0, 2.0), 1.5);
        assert!(pos.is_finite() && n.y > 0.5);

        let shore = cfg.shade_surface(Vec3::Y, Vec3::Y, 0.05, Vec3::new(0.4, 0.7, 1.0));
        let deep = cfg.shade_surface(Vec3::Y, Vec3::Y, 20.0, Vec3::new(0.4, 0.7, 1.0));
        assert!(shore.x > deep.x + 0.5, "shoreline must have bright foam vs deep water");
    }
}
