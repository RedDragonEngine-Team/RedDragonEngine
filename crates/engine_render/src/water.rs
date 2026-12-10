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

/// Mandato 28 §6: All 9 canonical DragonWater presets (100% engine-generic).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DragonWaterPreset {
    RealisticOcean,
    TropicalSea,
    MediterraneanSea,
    StormyOcean,
    Lake,
    River,
    AnimeStylized,
    MurkyWater,
    Pool,
}

impl DragonWaterPreset {
    pub const ALL: [Self; 9] = [
        Self::RealisticOcean,
        Self::TropicalSea,
        Self::MediterraneanSea,
        Self::StormyOcean,
        Self::Lake,
        Self::River,
        Self::AnimeStylized,
        Self::MurkyWater,
        Self::Pool,
    ];

    pub fn to_config(self) -> DragonWaterConfig {
        match self {
            Self::RealisticOcean => DragonWaterConfig::realistic_ocean(),
            Self::TropicalSea => DragonWaterConfig {
                shallow_color: [0.10, 0.86, 0.84],
                deep_color: [0.02, 0.24, 0.48],
                absorption_rgb: [0.28, 0.08, 0.04],
                foam_depth_threshold_m: 0.55,
                ..DragonWaterConfig::realistic_ocean()
            },
            Self::MediterraneanSea => DragonWaterConfig {
                shallow_color: [0.10, 0.66, 0.72],
                deep_color: [0.02, 0.14, 0.36],
                absorption_rgb: [0.36, 0.11, 0.05],
                foam_depth_threshold_m: 0.60,
                ..DragonWaterConfig::realistic_ocean()
            },
            Self::StormyOcean => DragonWaterConfig {
                waves: [
                    GerstnerWave { direction_xz: [0.90, 0.43], steepness: 0.46, wavelength_m: 26.0, speed: 1.45 },
                    GerstnerWave { direction_xz: [0.40, 0.91], steepness: 0.34, wavelength_m: 15.0, speed: 1.55 },
                    GerstnerWave { direction_xz: [-0.55, 0.83], steepness: 0.26, wavelength_m: 8.5, speed: 1.70 },
                    GerstnerWave { direction_xz: [0.96, -0.25], steepness: 0.18, wavelength_m: 4.5, speed: 1.85 },
                ],
                shallow_color: [0.14, 0.24, 0.28],
                deep_color: [0.02, 0.05, 0.09],
                foam_depth_threshold_m: 1.15,
                ..DragonWaterConfig::realistic_ocean()
            },
            Self::Lake => DragonWaterConfig {
                waves: [
                    GerstnerWave { direction_xz: [0.8, 0.6], steepness: 0.06, wavelength_m: 6.0, speed: 0.65 },
                    GerstnerWave { direction_xz: [-0.5, 0.86], steepness: 0.05, wavelength_m: 3.5, speed: 0.70 },
                    GerstnerWave { direction_xz: [0.3, -0.95], steepness: 0.04, wavelength_m: 2.0, speed: 0.75 },
                    GerstnerWave { direction_xz: [0.95, 0.3], steepness: 0.03, wavelength_m: 1.2, speed: 0.80 },
                ],
                shallow_color: [0.14, 0.38, 0.36],
                deep_color: [0.03, 0.10, 0.14],
                foam_depth_threshold_m: 0.25,
                ..DragonWaterConfig::realistic_ocean()
            },
            Self::River => DragonWaterConfig {
                waves: [
                    GerstnerWave { direction_xz: [1.0, 0.0], steepness: 0.14, wavelength_m: 4.5, speed: 1.80 },
                    GerstnerWave { direction_xz: [0.95, 0.30], steepness: 0.10, wavelength_m: 2.8, speed: 1.95 },
                    GerstnerWave { direction_xz: [0.95, -0.30], steepness: 0.08, wavelength_m: 1.9, speed: 2.05 },
                    GerstnerWave { direction_xz: [1.0, 0.05], steepness: 0.06, wavelength_m: 1.1, speed: 2.20 },
                ],
                shallow_color: [0.18, 0.50, 0.46],
                deep_color: [0.05, 0.18, 0.20],
                foam_depth_threshold_m: 0.45,
                ..DragonWaterConfig::realistic_ocean()
            },
            Self::AnimeStylized => DragonWaterConfig::anime_coastal(),
            Self::MurkyWater => DragonWaterConfig {
                shallow_color: [0.22, 0.26, 0.14],
                deep_color: [0.05, 0.07, 0.03],
                absorption_rgb: [0.85, 0.72, 0.92],
                foam_depth_threshold_m: 0.30,
                ..DragonWaterConfig::realistic_ocean()
            },
            Self::Pool => DragonWaterConfig {
                waves: [
                    GerstnerWave { direction_xz: [0.7, 0.7], steepness: 0.03, wavelength_m: 2.4, speed: 0.55 },
                    GerstnerWave { direction_xz: [-0.7, 0.7], steepness: 0.025, wavelength_m: 1.6, speed: 0.60 },
                    GerstnerWave { direction_xz: [0.9, -0.4], steepness: 0.02, wavelength_m: 1.1, speed: 0.65 },
                    GerstnerWave { direction_xz: [-0.4, -0.9], steepness: 0.015, wavelength_m: 0.8, speed: 0.70 },
                ],
                shallow_color: [0.22, 0.88, 0.96],
                deep_color: [0.08, 0.56, 0.78],
                absorption_rgb: [0.18, 0.05, 0.03],
                foam_depth_threshold_m: 0.10,
                ..DragonWaterConfig::realistic_ocean()
            },
        }
    }
}

/// Serializable Water Surface Component for scene authoring & editor inspection (§6).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WaterSurfaceComponent {
    pub name: String,
    pub preset: DragonWaterPreset,
    pub config: DragonWaterConfig,
    pub size_xz_m: [f32; 2],
    pub water_level_y: f32,
    pub underwater_fog_density: f32,
}

/// Generates a subdivided LOD water surface `MeshData` ready for runtime rendering (`lod: 0..=3`).
pub fn generate_water_grid_mesh(
    name: impl Into<String>,
    width_m: f32,
    depth_m: f32,
    lod: u8,
) -> engine_core::mesh::MeshData {
    let segs: u32 = match lod {
        0 => 64,
        1 => 32,
        2 => 16,
        _ => 4,
    };
    let verts_per_row = segs + 1;
    let mut vertices = Vec::with_capacity((verts_per_row * verts_per_row) as usize);
    let mut indices = Vec::with_capacity((segs * segs * 6) as usize);
    let hw = width_m.max(1.0) * 0.5;
    let hd = depth_m.max(1.0) * 0.5;

    for z in 0..=segs {
        let vz = z as f32 / segs as f32;
        let pz = -hd + vz * depth_m;
        for x in 0..=segs {
            let vx = x as f32 / segs as f32;
            let px = -hw + vx * width_m;
            vertices.push(engine_core::mesh::Vertex {
                position: [px, 0.0, pz],
                normal: [0.0, 1.0, 0.0],
                uv: [vx, vz],
                color: [1.0, 1.0, 1.0, 1.0],
            });
        }
    }
    for z in 0..segs {
        for x in 0..segs {
            let i00 = z * verts_per_row + x;
            let i10 = i00 + 1;
            let i01 = i00 + verts_per_row;
            let i11 = i01 + 1;
            indices.extend_from_slice(&[i00, i01, i10, i10, i01, i11]);
        }
    }
    engine_core::mesh::MeshData::new(name, vertices, indices)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shaders::{compile_wgsl_to_spirv, ShaderStage};

    #[test]
    fn dragon_water_wgsl_compiles_and_gerstner_fresnel_foam_behave_physically() {
        let spv = compile_wgsl_to_spirv(DRAGON_WATER_WGSL, "dragon_water_main", ShaderStage::Compute)
            .expect("DRAGON_WATER_WGSL must compile via naga");
        assert!(!spv.is_empty());

        assert_eq!(DragonWaterPreset::ALL.len(), 9);
        for preset in DragonWaterPreset::ALL {
            let cfg = preset.to_config();
            let (pos, n) = cfg.evaluate_gerstner(Vec2::new(4.0, 2.0), 1.5);
            assert!(pos.is_finite() && n.y > 0.2, "{preset:?} invalid Gerstner normal {n:?}");
        }

        let lod0 = generate_water_grid_mesh("ocean_lod0", 100.0, 100.0, 0);
        let lod3 = generate_water_grid_mesh("ocean_lod3", 100.0, 100.0, 3);
        assert!(lod0.indices.len() > lod3.indices.len() * 10);

        let cfg = DragonWaterConfig::realistic_ocean();
        let shore = cfg.shade_surface(Vec3::Y, Vec3::Y, 0.05, Vec3::new(0.4, 0.7, 1.0));
        let deep = cfg.shade_surface(Vec3::Y, Vec3::Y, 20.0, Vec3::new(0.4, 0.7, 1.0));
        assert!(shore.x > deep.x + 0.5, "shoreline must have bright foam vs deep water");
    }
}
