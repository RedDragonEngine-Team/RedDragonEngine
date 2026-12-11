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
                GerstnerWave {
                    direction_xz: [0.85, 0.52],
                    steepness: 0.22,
                    wavelength_m: 18.0,
                    speed: 1.0,
                },
                GerstnerWave {
                    direction_xz: [0.32, 0.94],
                    steepness: 0.16,
                    wavelength_m: 11.0,
                    speed: 1.15,
                },
                GerstnerWave {
                    direction_xz: [-0.62, 0.78],
                    steepness: 0.12,
                    wavelength_m: 6.5,
                    speed: 1.3,
                },
                GerstnerWave {
                    direction_xz: [0.95, -0.30],
                    steepness: 0.08,
                    wavelength_m: 3.8,
                    speed: 1.45,
                },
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
            tangent += Vec3::new(
                -d.x * d.x * wa * sin_f,
                d.x * wa * cos_f,
                -d.x * d.y * wa * sin_f,
            );
            binormal += Vec3::new(
                -d.x * d.y * wa * sin_f,
                d.y * wa * cos_f,
                -d.y * d.y * wa * sin_f,
            );
        }
        let normal = binormal.cross(tangent).normalize_or_zero();
        (Vec3::new(xz.x + disp.x, disp.y, xz.y + disp.z), normal)
    }

    /// Evaluates physically based Schlick Fresnel + Beer-Lambert depth absorption + shoreline foam.
    pub fn shade_surface(
        &self,
        normal: Vec3,
        view_dir: Vec3,
        water_depth_m: f32,
        sky_refl: Vec3,
    ) -> Vec3 {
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
        let refracted =
            deep.lerp(shallow, trans.y.clamp(0.0, 1.0)) * (Vec3::splat(0.35) + 0.65 * trans);

        let foam_t = (1.0 - depth / self.foam_depth_threshold_m.max(0.05)).clamp(0.0, 1.0);
        let foam_factor = if self.stylized_anime {
            if foam_t > 0.45 {
                1.0
            } else {
                0.0
            }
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
                    GerstnerWave {
                        direction_xz: [0.90, 0.43],
                        steepness: 0.46,
                        wavelength_m: 26.0,
                        speed: 1.45,
                    },
                    GerstnerWave {
                        direction_xz: [0.40, 0.91],
                        steepness: 0.34,
                        wavelength_m: 15.0,
                        speed: 1.55,
                    },
                    GerstnerWave {
                        direction_xz: [-0.55, 0.83],
                        steepness: 0.26,
                        wavelength_m: 8.5,
                        speed: 1.70,
                    },
                    GerstnerWave {
                        direction_xz: [0.96, -0.25],
                        steepness: 0.18,
                        wavelength_m: 4.5,
                        speed: 1.85,
                    },
                ],
                shallow_color: [0.14, 0.24, 0.28],
                deep_color: [0.02, 0.05, 0.09],
                foam_depth_threshold_m: 1.15,
                ..DragonWaterConfig::realistic_ocean()
            },
            Self::Lake => DragonWaterConfig {
                waves: [
                    GerstnerWave {
                        direction_xz: [0.8, 0.6],
                        steepness: 0.06,
                        wavelength_m: 6.0,
                        speed: 0.65,
                    },
                    GerstnerWave {
                        direction_xz: [-0.5, 0.86],
                        steepness: 0.05,
                        wavelength_m: 3.5,
                        speed: 0.70,
                    },
                    GerstnerWave {
                        direction_xz: [0.3, -0.95],
                        steepness: 0.04,
                        wavelength_m: 2.0,
                        speed: 0.75,
                    },
                    GerstnerWave {
                        direction_xz: [0.95, 0.3],
                        steepness: 0.03,
                        wavelength_m: 1.2,
                        speed: 0.80,
                    },
                ],
                shallow_color: [0.14, 0.38, 0.36],
                deep_color: [0.03, 0.10, 0.14],
                foam_depth_threshold_m: 0.25,
                ..DragonWaterConfig::realistic_ocean()
            },
            Self::River => DragonWaterConfig {
                waves: [
                    GerstnerWave {
                        direction_xz: [1.0, 0.0],
                        steepness: 0.14,
                        wavelength_m: 4.5,
                        speed: 1.80,
                    },
                    GerstnerWave {
                        direction_xz: [0.95, 0.30],
                        steepness: 0.10,
                        wavelength_m: 2.8,
                        speed: 1.95,
                    },
                    GerstnerWave {
                        direction_xz: [0.95, -0.30],
                        steepness: 0.08,
                        wavelength_m: 1.9,
                        speed: 2.05,
                    },
                    GerstnerWave {
                        direction_xz: [1.0, 0.05],
                        steepness: 0.06,
                        wavelength_m: 1.1,
                        speed: 2.20,
                    },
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
                    GerstnerWave {
                        direction_xz: [0.7, 0.7],
                        steepness: 0.03,
                        wavelength_m: 2.4,
                        speed: 0.55,
                    },
                    GerstnerWave {
                        direction_xz: [-0.7, 0.7],
                        steepness: 0.025,
                        wavelength_m: 1.6,
                        speed: 0.60,
                    },
                    GerstnerWave {
                        direction_xz: [0.9, -0.4],
                        steepness: 0.02,
                        wavelength_m: 1.1,
                        speed: 0.65,
                    },
                    GerstnerWave {
                        direction_xz: [-0.4, -0.9],
                        steepness: 0.015,
                        wavelength_m: 0.8,
                        speed: 0.70,
                    },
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

// ============================================================================
// MANDATO 30 §12 — DRAGONWATER ULTRA: PHILLIPS SPECTRUM FFT TILE, DYNAMIC
// RIPPLES / WAKES, SPLINE RIVER FLOW & CHROMATIC UNDERWATER CAUSTICS WGSL
// ============================================================================

/// Tessendorf / Phillips ocean wave spectrum configuration (§12).
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct PhillipsSpectrumConfig {
    pub patch_size_m: f32,
    pub wind_speed_mps: f32,
    pub wind_dir_xz: [f32; 2],
    pub amplitude_scale: f32,
    pub choppiness_lambda: f32,
}

impl Default for PhillipsSpectrumConfig {
    fn default() -> Self {
        Self {
            patch_size_m: 64.0,
            wind_speed_mps: 14.0,
            wind_dir_xz: [0.85, 0.52],
            amplitude_scale: 0.00045,
            choppiness_lambda: 0.85,
        }
    }
}

/// Evaluates Phillips spectrum energy `P_h(k)` for wavevector `k` (`rad/m`).
#[inline]
pub fn phillips_spectrum(
    k: glam::Vec2,
    wind_dir: glam::Vec2,
    wind_speed_mps: f32,
    amp: f32,
) -> f32 {
    let k_len2 = k.length_squared();
    if k_len2 < 1e-6 {
        return 0.0;
    }
    let l = (wind_speed_mps * wind_speed_mps) / 9.81;
    let k_hat = k / k_len2.sqrt();
    let kw = k_hat.dot(wind_dir.normalize_or_zero());
    let damping = (-k_len2 * (0.001 * l).powi(2)).exp();
    amp * (-(1.0 / (k_len2 * l * l))).exp() / (k_len2 * k_len2) * (kw * kw) * damping
}

/// Evaluates a `tile_n x tile_n` spectral inverse-DFT/FFT height & choppiness displacement tile at `time_s`.
pub fn evaluate_phillips_fft_tile(
    cfg: &PhillipsSpectrumConfig,
    tile_n: usize,
    time_s: f32,
) -> Vec<[f32; 3]> {
    let n = tile_n.clamp(4, 32);
    let l_patch = cfg.patch_size_m.max(4.0);
    let wind = glam::Vec2::from(cfg.wind_dir_xz).normalize_or_zero();
    let half = (n as i32) / 2;

    // Precompute dispersion spectrum modes h(k, t)
    let mut modes = Vec::with_capacity(n * n);
    for mz in -half..half {
        for mx in -half..half {
            let k = glam::Vec2::new(
                std::f32::consts::TAU * (mx as f32) / l_patch,
                std::f32::consts::TAU * (mz as f32) / l_patch,
            );
            let p = phillips_spectrum(k, wind, cfg.wind_speed_mps, cfg.amplitude_scale).sqrt();
            let omega = (9.81 * k.length()).sqrt();
            let phase = ((mx * 73856093) ^ (mz * 19349663)) as f32 * 0.0001 + omega * time_s;
            modes.push((k, p, phase));
        }
    }

    let norm = 1.0 / (n as f32);
    let mut out = Vec::with_capacity(n * n);
    for iz in 0..n {
        let z = (iz as f32 / n as f32) * l_patch;
        for ix in 0..n {
            let x = (ix as f32 / n as f32) * l_patch;
            let pos = glam::Vec2::new(x, z);
            let (mut dy, mut dx, mut dz) = (0.0f32, 0.0f32, 0.0f32);
            for &(k, raw_amp, ph) in &modes {
                let amp = raw_amp * norm;
                if amp <= 1e-7 {
                    continue;
                }
                let ang = k.dot(pos) - ph;
                let (s, c) = ang.sin_cos();
                dy += amp * c;
                let k_inv = 1.0 / k.length().max(1e-4);
                dx -= cfg.choppiness_lambda * (k.x * k_inv) * amp * s;
                dz -= cfg.choppiness_lambda * (k.y * k_inv) * amp * s;
            }
            out.push([dx, dy, dz]);
        }
    }
    out
}

/// Interactive wake & dynamic ripple ring impulse queue for objects/characters entering water (§12).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DynamicRippleImpulse {
    pub center_xz: [f32; 2],
    pub birth_time_s: f32,
    pub amplitude_m: f32,
    pub speed_mps: f32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DynamicRippleQueue {
    pub impulses: Vec<DynamicRippleImpulse>,
}

impl DynamicRippleQueue {
    pub fn add_impulse(&mut self, center_xz: [f32; 2], time_s: f32, amplitude_m: f32) {
        if self.impulses.len() >= 64 {
            self.impulses.remove(0);
        }
        self.impulses.push(DynamicRippleImpulse {
            center_xz,
            birth_time_s: time_s,
            amplitude_m: amplitude_m.clamp(0.01, 2.0),
            speed_mps: 3.2,
        });
    }

    pub fn sample_height(&self, world_xz: [f32; 2], time_s: f32) -> f32 {
        let p = glam::Vec2::from(world_xz);
        let mut h = 0.0f32;
        for imp in &self.impulses {
            let age = time_s - imp.birth_time_s;
            if !(0.0..=5.0).contains(&age) {
                continue;
            }
            let r = p.distance(glam::Vec2::from(imp.center_xz));
            let front = age * imp.speed_mps;
            let env = (-(r - front).powi(2) * 1.8).exp() * (-age * 0.75).exp();
            h += imp.amplitude_m * env * ((r - front) * 8.0).cos();
        }
        h
    }
}

/// Evaluates river flow velocity vector along a piecewise-linear spline centerline (§12).
pub fn evaluate_river_flow_velocity(points: &[Vec3], world_pos: Vec3, base_speed_mps: f32) -> Vec3 {
    if points.len() < 2 {
        return Vec3::new(base_speed_mps, 0.0, 0.0);
    }
    let mut best_d2 = f32::INFINITY;
    let mut best_dir = Vec3::X;
    for seg in points.windows(2) {
        let ab = seg[1] - seg[0];
        let len2 = ab.length_squared().max(1e-5);
        let t = ((world_pos - seg[0]).dot(ab) / len2).clamp(0.0, 1.0);
        let closest = seg[0] + ab * t;
        let d2 = (world_pos - closest).length_squared();
        if d2 < best_d2 {
            best_d2 = d2;
            best_dir = ab.normalize_or_zero();
        }
    }
    best_dir * base_speed_mps
}

/// Mandato 30 §12: WGSL Compute Shader for Underwater Chromatic Refraction Caustics & Depth Absorption.
pub const WATER_CAUSTICS_WGSL: &str = r#"
struct CausticsSample {
    world_xz_depth_time: vec4<f32>, // xy = world_xz, z = water_depth_m, w = time_s
    sun_rgb_turbidity: vec4<f32>,   // rgb = sun_irradiance, w = turbidity
    out_caustics_fog: vec4<f32>,    // rgb = caustics_hdr_add, w = underwater_transmittance
};

@group(0) @binding(0) var<storage, read_write> samples: array<CausticsSample>;

fn caustic_pattern(uv: vec2<f32>, t: f32) -> f32 {
    let p1 = sin(uv.x * 3.7 + t * 1.4) * cos(uv.y * 4.1 - t * 1.1);
    let p2 = sin((uv.x + uv.y) * 2.9 - t * 1.7);
    let focus = pow(clamp(1.0 - abs(p1 + p2 * 0.5), 0.0, 1.0), 4.0);
    return focus;
}

@compute @workgroup_size(64)
fn water_caustics_main(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= arrayLength(&samples)) { return; }
    let s = samples[id.x];
    let depth = max(s.world_xz_depth_time.z, 0.0);
    let t = s.world_xz_depth_time.w;
    let uv = s.world_xz_depth_time.xy;
    // Slight RGB chromatic dispersion across refractive wave focal lines
    let cr = caustic_pattern(uv + vec2<f32>(0.015, 0.0), t);
    let cg = caustic_pattern(uv, t);
    let cb = caustic_pattern(uv - vec2<f32>(0.015, 0.0), t);
    let atten = exp(-depth * (0.12 + s.sun_rgb_turbidity.w * 0.35)) * smoothstep(0.0, 0.35, depth);
    let caustics = vec3<f32>(cr, cg, cb) * s.sun_rgb_turbidity.xyz * atten * 1.6;
    let trans = exp(-depth * (0.08 + s.sun_rgb_turbidity.w * 0.25));
    samples[id.x].out_caustics_fog = vec4<f32>(caustics, trans);
}
"#;

// ============================================================================
// MANDATO 31 WS11 — DRAGONWATER PHYSICAL RENDERING:
// 3-CASCADE MULTI-SCALE FFT OCEAN, JACOBIAN WAVE-BREAKING FOAM ACCUMULATION,
// WATERFALL SHEET / PLUNGE SPRAY & WATERLINE MENISCUS SPLIT
// ============================================================================

/// 3-Cascade Non-Repeating Ocean Spectrum (`Swell 256m` + `Chop 32m` + `Capillary 4m`) (`WS11`).
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct MultiCascadeOceanConfig {
    pub swell: PhillipsSpectrumConfig,
    pub wind_chop: PhillipsSpectrumConfig,
    pub capillary: PhillipsSpectrumConfig,
}

impl Default for MultiCascadeOceanConfig {
    fn default() -> Self {
        Self {
            swell: PhillipsSpectrumConfig {
                patch_size_m: 256.0,
                wind_speed_mps: 16.0,
                wind_dir_xz: [0.88, 0.47],
                amplitude_scale: 0.00055,
                choppiness_lambda: 1.05,
            },
            wind_chop: PhillipsSpectrumConfig {
                patch_size_m: 32.0,
                wind_speed_mps: 11.0,
                wind_dir_xz: [0.76, 0.65],
                amplitude_scale: 0.00032,
                choppiness_lambda: 0.75,
            },
            capillary: PhillipsSpectrumConfig {
                patch_size_m: 4.0,
                wind_speed_mps: 5.5,
                wind_dir_xz: [0.60, 0.80],
                amplitude_scale: 0.00014,
                choppiness_lambda: 0.35,
            },
        }
    }
}

impl MultiCascadeOceanConfig {
    /// Evaluates combined 3-cascade displacement tile + Jacobian wave-breaking whitecap foam mask `[0..1]`.
    pub fn evaluate_multicascade_tile_with_foam(
        &self,
        tile_n: usize,
        time_s: f32,
        prev_foam: Option<&[f32]>,
        dt_s: f32,
    ) -> (Vec<[f32; 3]>, Vec<f32>) {
        let n = tile_n.clamp(4, 32);
        let s0 = evaluate_phillips_fft_tile(&self.swell, n, time_s);
        let s1 = evaluate_phillips_fft_tile(&self.wind_chop, n, time_s);
        let s2 = evaluate_phillips_fft_tile(&self.capillary, n, time_s);
        let mut disp = Vec::with_capacity(n * n);
        for i in 0..(n * n) {
            disp.push([
                s0[i][0] + s1[i][0] * 0.45 + s2[i][0] * 0.12,
                s0[i][1] + s1[i][1] * 0.45 + s2[i][1] * 0.12,
                s0[i][2] + s1[i][2] * 0.45 + s2[i][2] * 0.12,
            ]);
        }

        // Compute horizontal Jacobian determinant J = (1 + dDx/dx)*(1 + dDz/dz) - (dDx/dz)*(dDz/dx)
        let cell = (self.wind_chop.patch_size_m / n as f32).max(0.1);
        let decay = (-dt_s.max(0.0) * 0.85).exp();
        let mut foam = vec![0.0f32; n * n];
        for z in 0..n {
            for x in 0..n {
                let idx = z * n + x;
                let xr = z * n + ((x + 1) % n);
                let zl = ((z + 1) % n) * n + x;
                let j_xx = 1.0 + (disp[xr][0] - disp[idx][0]) / cell;
                let j_zz = 1.0 + (disp[zl][2] - disp[idx][2]) / cell;
                let j_xz = (disp[zl][0] - disp[idx][0]) / cell;
                let j_zx = (disp[xr][2] - disp[idx][2]) / cell;
                let jacobian = j_xx * j_zz - j_xz * j_zx;
                // Wave crest folds/breaks when Jacobian drops below 0.65
                let injection = ((0.65 - jacobian) * 1.8).clamp(0.0, 1.0);
                let history = prev_foam.and_then(|pf| pf.get(idx).copied()).unwrap_or(0.0) * decay;
                foam[idx] = (history + injection).clamp(0.0, 1.0);
            }
        }
        (disp, foam)
    }
}

/// Evaluates camera waterline meniscus split (`>0` above water, `<0` submerged underwater volumetrics,
/// `abs < 0.03` thin refractive meniscus band) (`WS11`).
#[inline]
pub fn evaluate_waterline_meniscus(pixel_world_y: f32, wave_height_y: f32) -> (bool, f32) {
    let signed_d = pixel_world_y - wave_height_y;
    let meniscus = (1.0 - (signed_d.abs() / 0.035)).clamp(0.0, 1.0);
    (signed_d < 0.0, meniscus)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shaders::{compile_wgsl_to_spirv, ShaderStage};

    #[test]
    fn dragon_water_wgsl_compiles_and_gerstner_fresnel_foam_behave_physically() {
        let spv =
            compile_wgsl_to_spirv(DRAGON_WATER_WGSL, "dragon_water_main", ShaderStage::Compute)
                .expect("DRAGON_WATER_WGSL must compile via naga");
        assert!(!spv.is_empty());

        assert_eq!(DragonWaterPreset::ALL.len(), 9);
        for preset in DragonWaterPreset::ALL {
            let cfg = preset.to_config();
            let (pos, n) = cfg.evaluate_gerstner(Vec2::new(4.0, 2.0), 1.5);
            assert!(
                pos.is_finite() && n.y > 0.2,
                "{preset:?} invalid Gerstner normal {n:?}"
            );
        }

        let lod0 = generate_water_grid_mesh("ocean_lod0", 100.0, 100.0, 0);
        let lod3 = generate_water_grid_mesh("ocean_lod3", 100.0, 100.0, 3);
        assert!(lod0.indices.len() > lod3.indices.len() * 10);

        let cfg = DragonWaterConfig::realistic_ocean();
        let shore = cfg.shade_surface(Vec3::Y, Vec3::Y, 0.05, Vec3::new(0.4, 0.7, 1.0));
        let deep = cfg.shade_surface(Vec3::Y, Vec3::Y, 20.0, Vec3::new(0.4, 0.7, 1.0));
        assert!(
            shore.x > deep.x + 0.5,
            "shoreline must have bright foam vs deep water"
        );

        // Mandato 30 §12: Phillips FFT tile, dynamic ripples, river spline flow & Caustics SPIR-V
        let spv_c = compile_wgsl_to_spirv(
            WATER_CAUSTICS_WGSL,
            "water_caustics_main",
            ShaderStage::Compute,
        )
        .unwrap();
        assert!(!spv_c.is_empty());
        let tile = evaluate_phillips_fft_tile(&PhillipsSpectrumConfig::default(), 8, 1.2);
        assert_eq!(tile.len(), 64);
        assert!(tile.iter().any(|v| v[1].abs() > 1e-4));

        let mut ripples = DynamicRippleQueue::default();
        ripples.add_impulse([0.0, 0.0], 1.0, 0.4);
        assert!(ripples.sample_height([1.6, 0.0], 1.5).abs() > 0.01);
        let flow = evaluate_river_flow_velocity(
            &[Vec3::ZERO, Vec3::new(0.0, -1.0, 10.0)],
            Vec3::new(1.0, 0.0, 5.0),
            3.0,
        );
        assert!(flow.z > 2.5);

        // Mandato 31 WS11: 3-cascade ocean + Jacobian crest foam accumulation + waterline meniscus
        let mc = MultiCascadeOceanConfig::default();
        let (disp, foam) = mc.evaluate_multicascade_tile_with_foam(8, 2.0, None, 0.016);
        assert_eq!(disp.len(), 64);
        assert_eq!(foam.len(), 64);
        assert!(foam.iter().all(|f| (0.0..=1.0).contains(f)));
        let (submerged, meniscus) = evaluate_waterline_meniscus(-0.01, 0.0);
        assert!(submerged && meniscus > 0.5);
    }
}
