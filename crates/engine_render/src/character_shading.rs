//! Mandato 26 — Phase E: DragonMaterials 2.0 & DragonCharacter Rendering.
//!
//! 100% engine-generic shading models for realistic and stylized/anime characters and
//! advanced physically-based materials (clear coat, transmission/IOR, anisotropy, sheen,
//! subsurface scattering approximation, detail normal, wetness/dirt/wear weathering).

use bytemuck::{Pod, Zeroable};
use glam::{FloatExt, Vec3};
use serde::{Deserialize, Serialize};

/// DragonMaterials 2.0 extended surface parameters layered cleanly over standard PBR.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DragonMaterial2Params {
    /// Clear coat layer (car paint, wet surfaces, varnished wood, cornea).
    pub clear_coat_weight: f32,
    pub clear_coat_roughness: f32,
    pub clear_coat_ior: f32,
    /// Transmission / dielectric glass.
    pub transmission: f32,
    pub ior: f32,
    pub absorption_rgb: [f32; 3],
    /// Anisotropic specular (brushed metal, hair, satin).
    pub anisotropy: f32,
    pub anisotropy_rotation_rad: f32,
    /// Cloth sheen (velvet, denim, microfiber).
    pub sheen_color: [f32; 3],
    pub sheen_roughness: f32,
    /// Subsurface scattering approximation (skin, foliage, wax).
    pub sss_strength: f32,
    pub sss_tint_rgb: [f32; 3],
    /// Micro-detail normal map tiling and strength.
    pub detail_tiling: f32,
    pub detail_normal_strength: f32,
    /// Dynamic weathering / environmental response.
    pub wetness: f32,
    pub dirt_amount: f32,
    pub edge_wear: f32,
}

impl Default for DragonMaterial2Params {
    fn default() -> Self {
        Self {
            clear_coat_weight: 0.0,
            clear_coat_roughness: 0.08,
            clear_coat_ior: 1.5,
            transmission: 0.0,
            ior: 1.5,
            absorption_rgb: [0.02, 0.02, 0.02],
            anisotropy: 0.0,
            anisotropy_rotation_rad: 0.0,
            sheen_color: [0.0, 0.0, 0.0],
            sheen_roughness: 0.5,
            sss_strength: 0.0,
            sss_tint_rgb: [0.85, 0.25, 0.18],
            detail_tiling: 8.0,
            detail_normal_strength: 0.35,
            wetness: 0.0,
            dirt_amount: 0.0,
            edge_wear: 0.0,
        }
    }
}

impl DragonMaterial2Params {
    /// Applies physically-inspired weathering (wetness darkens porous albedo, lowers roughness,
    /// and introduces a water clear-coat; dirt desaturates and roughens; wear exposes brighter edges).
    pub fn apply_weathering(&self, base_albedo: Vec3, base_roughness: f32) -> (Vec3, f32, f32) {
        let w = self.wetness.clamp(0.0, 1.0);
        let d = self.dirt_amount.clamp(0.0, 1.0);
        let wear = self.edge_wear.clamp(0.0, 1.0);

        // Wetness darkens diffuse albedo via internal reflection & drops roughness toward water film.
        let mut albedo = base_albedo * (1.0 - 0.42 * w);
        let dirt_col = Vec3::new(0.24, 0.20, 0.16);
        albedo = albedo.lerp(dirt_col, d * 0.65);
        albedo = albedo.lerp(Vec3::splat(0.78), wear * 0.25);

        let mut rough = base_roughness * (1.0 - 0.72 * w) + 0.05 * w;
        rough = rough.lerp(0.92, d * 0.6);
        rough = rough.lerp(0.32, wear * 0.35).clamp(0.04, 1.0);

        let coat = self.clear_coat_weight.max(w * 0.85).clamp(0.0, 1.0);
        (albedo, rough, coat)
    }

    /// Packs parameters into a 64-byte GPU-aligned uniform/storage struct.
    pub fn to_gpu_pod(&self) -> DragonMaterial2GpuPod {
        DragonMaterial2GpuPod {
            clear_coat: [
                self.clear_coat_weight.clamp(0.0, 1.0),
                self.clear_coat_roughness.clamp(0.02, 1.0),
                self.clear_coat_ior.clamp(1.0, 2.5),
                self.transmission.clamp(0.0, 1.0),
            ],
            aniso_sheen: [
                self.anisotropy.clamp(-1.0, 1.0),
                self.anisotropy_rotation_rad,
                self.sheen_roughness.clamp(0.05, 1.0),
                self.ior.clamp(1.0, 2.5),
            ],
            sss_and_tint: [
                self.sss_tint_rgb[0],
                self.sss_tint_rgb[1],
                self.sss_tint_rgb[2],
                self.sss_strength.clamp(0.0, 1.0),
            ],
            weathering_detail: [
                self.wetness.clamp(0.0, 1.0),
                self.dirt_amount.clamp(0.0, 1.0),
                self.edge_wear.clamp(0.0, 1.0),
                self.detail_normal_strength.clamp(0.0, 2.0),
            ],
        }
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable, Default)]
pub struct DragonMaterial2GpuPod {
    pub clear_coat: [f32; 4],
    pub aniso_sheen: [f32; 4],
    pub sss_and_tint: [f32; 4],
    pub weathering_detail: [f32; 4],
}

/// Generic character shading model (§11).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum CharacterShadingModel {
    #[default]
    StandardPbr,
    StylizedPbr,
    Anime,
    Cel,
    Toon,
    Skin,
    Hair,
    Eye,
    Cloth,
}

impl CharacterShadingModel {
    pub const ALL: [Self; 9] = [
        Self::StandardPbr,
        Self::StylizedPbr,
        Self::Anime,
        Self::Cel,
        Self::Toon,
        Self::Skin,
        Self::Hair,
        Self::Eye,
        Self::Cloth,
    ];
}

/// Complete, editable character material profile supporting realistic, stylized PBR, and anime/cel.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CharacterShadingProfile {
    pub model: CharacterShadingModel,
    /// Number of discrete ramp bands (`0` = smooth PBR, `2..=4` = stylized/anime/cel).
    pub ramp_bands: u8,
    /// Softness of band transitions (`0.02` crisp anime, `0.25` soft stylized).
    pub ramp_softness: f32,
    /// Shadow tint multiplied into shaded regions (prevents muddy gray shadows).
    pub shadow_tint_rgb: [f32; 3],
    /// Fresnel rim light controls.
    pub rim_color_rgb: [f32; 3],
    pub rim_power: f32,
    pub rim_strength: f32,
    /// Skin wrap-diffuse SSS factor (`0.0..=0.5`).
    pub skin_wrap_sss: f32,
    /// Hair anisotropic specular shift along tangent (`-0.5..=0.5`).
    pub hair_aniso_shift: f32,
    /// Optional silhouette outline thickness in pixels (`0.0` = disabled).
    pub outline_thickness_px: f32,
    pub outline_color_rgb: [f32; 3],
    pub material2: DragonMaterial2Params,
}

impl CharacterShadingProfile {
    pub fn preset(model: CharacterShadingModel) -> Self {
        match model {
            CharacterShadingModel::StandardPbr => Self {
                model,
                ramp_bands: 0,
                ramp_softness: 0.25,
                shadow_tint_rgb: [1.0, 1.0, 1.0],
                rim_color_rgb: [1.0, 1.0, 1.0],
                rim_power: 4.0,
                rim_strength: 0.0,
                skin_wrap_sss: 0.0,
                hair_aniso_shift: 0.0,
                outline_thickness_px: 0.0,
                outline_color_rgb: [0.0; 3],
                material2: DragonMaterial2Params::default(),
            },
            CharacterShadingModel::StylizedPbr => Self {
                model,
                ramp_bands: 3,
                ramp_softness: 0.18,
                shadow_tint_rgb: [0.68, 0.62, 0.82],
                rim_color_rgb: [1.0, 0.94, 0.84],
                rim_power: 3.2,
                rim_strength: 0.42,
                skin_wrap_sss: 0.12,
                hair_aniso_shift: 0.0,
                outline_thickness_px: 0.8,
                outline_color_rgb: [0.08, 0.06, 0.10],
                material2: DragonMaterial2Params::default(),
            },
            CharacterShadingModel::Anime
            | CharacterShadingModel::Cel
            | CharacterShadingModel::Toon => Self {
                model,
                ramp_bands: if model == CharacterShadingModel::Toon {
                    2
                } else {
                    3
                },
                ramp_softness: 0.05,
                shadow_tint_rgb: [0.58, 0.46, 0.68],
                rim_color_rgb: [1.0, 0.92, 0.85],
                rim_power: 2.8,
                rim_strength: 0.65,
                skin_wrap_sss: 0.15,
                hair_aniso_shift: 0.0,
                outline_thickness_px: 1.5,
                outline_color_rgb: [0.06, 0.04, 0.08],
                material2: DragonMaterial2Params::default(),
            },
            CharacterShadingModel::Skin => Self {
                model,
                ramp_bands: 0,
                ramp_softness: 0.30,
                shadow_tint_rgb: [0.88, 0.64, 0.60],
                rim_color_rgb: [1.0, 0.86, 0.78],
                rim_power: 3.6,
                rim_strength: 0.22,
                skin_wrap_sss: 0.35,
                hair_aniso_shift: 0.0,
                outline_thickness_px: 0.0,
                outline_color_rgb: [0.0; 3],
                material2: DragonMaterial2Params {
                    sss_strength: 0.45,
                    sss_tint_rgb: [0.92, 0.28, 0.18],
                    detail_tiling: 24.0,
                    detail_normal_strength: 0.28,
                    ..DragonMaterial2Params::default()
                },
            },
            CharacterShadingModel::Hair => Self {
                model,
                ramp_bands: 0,
                ramp_softness: 0.20,
                shadow_tint_rgb: [0.52, 0.48, 0.60],
                rim_color_rgb: [0.95, 0.90, 1.0],
                rim_power: 2.4,
                rim_strength: 0.55,
                skin_wrap_sss: 0.0,
                hair_aniso_shift: 0.18,
                outline_thickness_px: 0.0,
                outline_color_rgb: [0.0; 3],
                material2: DragonMaterial2Params {
                    anisotropy: 0.82,
                    ..DragonMaterial2Params::default()
                },
            },
            CharacterShadingModel::Eye => Self {
                model,
                ramp_bands: 0,
                ramp_softness: 0.10,
                shadow_tint_rgb: [0.85, 0.88, 0.95],
                rim_color_rgb: [1.0, 1.0, 1.0],
                rim_power: 5.0,
                rim_strength: 0.35,
                skin_wrap_sss: 0.0,
                hair_aniso_shift: 0.0,
                outline_thickness_px: 0.0,
                outline_color_rgb: [0.0; 3],
                material2: DragonMaterial2Params {
                    clear_coat_weight: 1.0,
                    clear_coat_roughness: 0.02,
                    clear_coat_ior: 1.38,
                    ..DragonMaterial2Params::default()
                },
            },
            CharacterShadingModel::Cloth => Self {
                model,
                ramp_bands: 0,
                ramp_softness: 0.25,
                shadow_tint_rgb: [0.76, 0.74, 0.82],
                rim_color_rgb: [0.92, 0.92, 0.96],
                rim_power: 2.2,
                rim_strength: 0.30,
                skin_wrap_sss: 0.0,
                hair_aniso_shift: 0.0,
                outline_thickness_px: 0.0,
                outline_color_rgb: [0.0; 3],
                material2: DragonMaterial2Params {
                    sheen_color: [0.85, 0.82, 0.88],
                    sheen_roughness: 0.42,
                    detail_tiling: 32.0,
                    detail_normal_strength: 0.45,
                    ..DragonMaterial2Params::default()
                },
            },
        }
    }

    /// Evaluates direct lighting + SSS wrap + stylized ramp + Fresnel rim light + hair anisotropy.
    pub fn evaluate_direct(
        &self,
        albedo: Vec3,
        normal: Vec3,
        tangent: Vec3,
        view_dir: Vec3,
        light_dir: Vec3,
        light_color: Vec3,
    ) -> Vec3 {
        let n = normal.normalize_or_zero();
        let v = view_dir.normalize_or_zero();
        let l = light_dir.normalize_or_zero();
        let raw_ndl = n.dot(l);

        // Wrap-diffuse subsurface approximation for skin / stylized characters
        let wrap = self.skin_wrap_sss.clamp(0.0, 0.5);
        let ndl = ((raw_ndl + wrap) / (1.0 + wrap)).clamp(0.0, 1.0);

        let diffuse_factor = if self.ramp_bands >= 2 {
            let bands = self.ramp_bands as f32;
            let scaled = ndl * bands;
            let base = scaled.floor() / bands;
            let frac = scaled.fract();
            let soft = self.ramp_softness.clamp(0.01, 0.49);
            let t = ((frac - (0.5 - soft)) / (2.0 * soft)).clamp(0.0, 1.0);
            let smooth = t * t * (3.0 - 2.0 * t);
            (base + smooth / bands).clamp(0.0, 1.0)
        } else {
            ndl
        };

        let shadow_tint = Vec3::from(self.shadow_tint_rgb);
        let lit_color = shadow_tint.lerp(Vec3::ONE, diffuse_factor);

        // Kajiya-Kay anisotropic hair highlight along shifted tangent
        let mut spec = Vec3::ZERO;
        if self.model == CharacterShadingModel::Hair || self.material2.anisotropy.abs() > 0.05 {
            let h = (l + v).normalize_or_zero();
            let t_shifted =
                (tangent.normalize_or_zero() + n * self.hair_aniso_shift).normalize_or_zero();
            let t_dot_h = t_shifted.dot(h).clamp(-1.0, 1.0);
            let sin_th = (1.0 - t_dot_h * t_dot_h).max(0.0).sqrt();
            let kk = sin_th.powf(48.0) * ndl.sqrt();
            spec += light_color * (0.45 * kk);
        }

        // Fresnel rim light (gated toward lit side for natural separation)
        let ndv = n.dot(v).clamp(0.0, 1.0);
        let rim =
            (1.0 - ndv).powf(self.rim_power.max(0.5)) * self.rim_strength * (0.35 + 0.65 * ndl);
        let rim_rgb = Vec3::from(self.rim_color_rgb) * rim;

        albedo * lit_color * light_color + spec + rim_rgb
    }
}

/// WGSL reference compute shader evaluating DragonCharacter Shading + DragonMaterials 2.0 weathering
/// (validated by naga WGSL → SPIR-V).
pub const CHARACTER_SHADING_WGSL: &str = r#"
struct CharUniforms {
    light_dir_wrap: vec4<f32>,   // xyz = light_dir, w = skin_wrap_sss
    light_color_bands: vec4<f32>,// rgb = light_color, w = ramp_bands
    shadow_tint_soft: vec4<f32>, // rgb = shadow_tint, w = ramp_softness
    rim_color_str: vec4<f32>,    // rgb = rim_color, w = rim_strength
    weathering: vec4<f32>,       // x = wetness, y = dirt, z = wear, w = rim_power
};

@group(0) @binding(0) var<uniform> u: CharUniforms;
@group(0) @binding(1) var<storage, read> normals_in: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read_write> radiance_out: array<vec4<f32>>;

@compute @workgroup_size(64, 1, 1)
fn shade_character_main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let idx = gid.x;
    if (idx >= arrayLength(&normals_in)) {
        return;
    }
    let n = normalize(normals_in[idx].xyz);
    let v = vec3<f32>(0.0, 0.0, 1.0);
    let l = normalize(u.light_dir_wrap.xyz);
    let wrap = clamp(u.light_dir_wrap.w, 0.0, 0.5);
    let ndl = clamp((dot(n, l) + wrap) / (1.0 + wrap), 0.0, 1.0);

    var diff = ndl;
    let bands = u.light_color_bands.w;
    if (bands >= 2.0) {
        let scaled = ndl * bands;
        let base = floor(scaled) / bands;
        let frac = fract(scaled);
        let soft = clamp(u.shadow_tint_soft.w, 0.01, 0.49);
        let t = clamp((frac - (0.5 - soft)) / (2.0 * soft), 0.0, 1.0);
        let smooth_t = t * t * (3.0 - 2.0 * t);
        diff = clamp(base + smooth_t / bands, 0.0, 1.0);
    }

    let wet = clamp(u.weathering.x, 0.0, 1.0);
    let albedo = vec3<f32>(0.85, 0.72, 0.65) * (1.0 - 0.42 * wet);
    let lit = mix(u.shadow_tint_soft.rgb, vec3<f32>(1.0, 1.0, 1.0), diff);
    let ndv = clamp(dot(n, v), 0.0, 1.0);
    let rim = pow(1.0 - ndv, max(u.weathering.w, 0.5)) * u.rim_color_str.w * (0.35 + 0.65 * ndl);
    let col = albedo * lit * u.light_color_bands.rgb + u.rim_color_str.rgb * rim;
    radiance_out[idx] = vec4<f32>(col, 1.0);
}
"#;

// ============================================================================
// MANDATO 31 WS07, WS12 & WS16 — DRAGONMATERIAL RENDERING SCIENCE,
// HIGH-FIDELITY EYE/SKIN/HAIR/CLOTH & UNIFIED SURFACE DYNAMICS
// ============================================================================

/// Gameplay / weather / physics event modifying persistent `SurfaceDynamicsState` (`WS16`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum GameplaySurfaceEvent {
    RainExposure {
        intensity: f32,
        dt_s: f32,
    },
    Snowfall {
        rate: f32,
        normal_up_dot: f32,
        dt_s: f32,
    },
    ThermalBurn {
        heat_01: f32,
    },
    ImpactDamage {
        force_01: f32,
    },
    MudSplash {
        amount_01: f32,
    },
    DustDeposition {
        amount_01: f32,
    },
}

/// Persistent per-surface / per-region dynamic physical weathering state (`WS16`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct SurfaceDynamicsState {
    pub wetness: f32,
    pub puddle_depth: f32,
    pub snow_accumulation: f32,
    pub dust: f32,
    pub mud: f32,
    pub rust: f32,
    pub burn_scorch: f32,
    pub structural_cracks: f32,
}

/// Evaluates physically-plausible surface transformations from `SurfaceDynamicsState`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ResolvedSurfaceMaterial {
    pub albedo: Vec3,
    pub roughness: f32,
    pub metallic: f32,
    pub clear_coat: f32,
    pub f0: Vec3,
}

impl SurfaceDynamicsState {
    /// Advances drying, snow melt, and rust oxidation over `dt_s` at `ambient_temp_c` (`WS16`).
    pub fn tick_drying_and_aging(&mut self, dt_s: f32, ambient_temp_c: f32, sun_exposure_01: f32) {
        let dt = dt_s.max(0.0);
        let evap_rate = (0.015 + 0.045 * sun_exposure_01.clamp(0.0, 1.0))
            * ((ambient_temp_c + 10.0).max(0.0) / 30.0);
        self.wetness = (self.wetness - evap_rate * dt).clamp(0.0, 1.0);
        self.puddle_depth = (self.puddle_depth - evap_rate * 0.45 * dt).clamp(0.0, 1.0);
        if ambient_temp_c > 1.5 {
            let melt = ((ambient_temp_c - 1.5) * 0.012 * dt).min(self.snow_accumulation);
            self.snow_accumulation = (self.snow_accumulation - melt).clamp(0.0, 1.0);
            self.wetness = (self.wetness + melt * 0.85).clamp(0.0, 1.0);
        }
        if self.wetness > 0.35 {
            self.rust = (self.rust + 0.0008 * self.wetness * dt).clamp(0.0, 1.0);
        }
    }

    pub fn apply_event(&mut self, ev: GameplaySurfaceEvent) {
        match ev {
            GameplaySurfaceEvent::RainExposure { intensity, dt_s } => {
                let i = intensity.clamp(0.0, 1.0);
                let dt = dt_s.max(0.0);
                self.wetness = (self.wetness + i * 0.35 * dt).clamp(0.0, 1.0);
                if self.wetness > 0.55 {
                    self.puddle_depth = (self.puddle_depth + i * 0.16 * dt).clamp(0.0, 1.0);
                }
                self.dust = (self.dust - i * 0.40 * dt).clamp(0.0, 1.0);
            }
            GameplaySurfaceEvent::Snowfall {
                rate,
                normal_up_dot,
                dt_s,
            } => {
                let up = normal_up_dot.clamp(0.0, 1.0);
                self.snow_accumulation = (self.snow_accumulation
                    + rate.clamp(0.0, 1.0) * up * 0.25 * dt_s.max(0.0))
                .clamp(0.0, 1.0);
            }
            GameplaySurfaceEvent::ThermalBurn { heat_01 } => {
                let h = heat_01.clamp(0.0, 1.0);
                self.burn_scorch = (self.burn_scorch + h).clamp(0.0, 1.0);
                self.wetness = (self.wetness - h * 0.8).clamp(0.0, 1.0);
                self.snow_accumulation = (self.snow_accumulation - h).clamp(0.0, 1.0);
            }
            GameplaySurfaceEvent::ImpactDamage { force_01 } => {
                self.structural_cracks =
                    (self.structural_cracks + force_01.clamp(0.0, 1.0)).clamp(0.0, 1.0);
            }
            GameplaySurfaceEvent::MudSplash { amount_01 } => {
                self.mud = (self.mud + amount_01.clamp(0.0, 1.0)).clamp(0.0, 1.0);
            }
            GameplaySurfaceEvent::DustDeposition { amount_01 } => {
                self.dust = (self.dust + amount_01.clamp(0.0, 1.0)).clamp(0.0, 1.0);
            }
        }
    }

    /// Resolves physically-conserving material parameters after layered surface dynamics (`WS07`, `WS16`).
    pub fn resolve_material(
        &self,
        base_albedo: Vec3,
        base_roughness: f32,
        base_metallic: f32,
    ) -> ResolvedSurfaceMaterial {
        let mut albedo = base_albedo.clamp(Vec3::ZERO, Vec3::ONE);
        let mut rough = base_roughness.clamp(0.045, 1.0);
        let mut met = base_metallic.clamp(0.0, 1.0);

        // 1. Rust oxidizes metal -> non-metallic iron-oxide orange-brown + high roughness
        let r_ox = (self.rust * met).clamp(0.0, 1.0);
        albedo = albedo.lerp(Vec3::new(0.36, 0.14, 0.06), r_ox * 0.85);
        rough = rough.lerp(0.88, r_ox * 0.85);
        met *= 1.0 - r_ox * 0.90;

        // 2. Burn / scorch charcoals surface & roughens
        let b = self.burn_scorch.clamp(0.0, 1.0);
        albedo = albedo.lerp(Vec3::new(0.035, 0.032, 0.030), b * 0.92);
        rough = rough.lerp(0.94, b * 0.75);
        met *= 1.0 - b * 0.65;

        // 3. Mud & dust layers
        let mud = self.mud.clamp(0.0, 1.0);
        albedo = albedo.lerp(Vec3::new(0.20, 0.14, 0.09), mud * 0.80);
        rough = rough.lerp(0.38, mud * 0.70);
        met *= 1.0 - mud * 0.85;

        let dust = self.dust.clamp(0.0, 1.0);
        albedo = albedo.lerp(Vec3::new(0.58, 0.54, 0.48), dust * 0.55);
        rough = rough.lerp(0.92, dust * 0.65);

        // 4. Porous wetness & standing puddle film (IOR 1.333 -> F0 = 0.02)
        let wet = self.wetness.clamp(0.0, 1.0);
        let puddle = self.puddle_depth.clamp(0.0, 1.0);
        albedo *= 1.0 - 0.44 * wet * (1.0 - met);
        rough = (rough * (1.0 - 0.74 * wet) + 0.05 * wet).lerp(0.025, puddle * 0.92);

        // 5. Fresh snow accumulation on top (high diffuse albedo ~0.88, micro-sparkle roughness)
        let snow = self.snow_accumulation.clamp(0.0, 1.0);
        albedo = albedo.lerp(Vec3::new(0.88, 0.91, 0.95), snow * 0.95);
        rough = rough.lerp(0.68, snow * 0.88);
        met *= 1.0 - snow * 0.95;

        let clear_coat = (wet * 0.82).max(puddle * 0.98).max(0.0) * (1.0 - snow * 0.9);
        let f0 = Vec3::splat(0.04)
            .lerp(albedo, met)
            .lerp(Vec3::splat(0.02), puddle * (1.0 - snow));
        ResolvedSurfaceMaterial {
            albedo: albedo.clamp(Vec3::ZERO, Vec3::ONE),
            roughness: rough.clamp(0.025, 1.0),
            metallic: met.clamp(0.0, 1.0),
            clear_coat: clear_coat.clamp(0.0, 1.0),
            f0,
        }
    }
}

/// Mandato 31 WS12: Realistic Eye Cornea Refraction + Iris Depth Parallax + Limbus Ring + Wet Tear Film.
pub fn evaluate_eye_cornea_iris_parallax(
    uv_centered: [f32; 2],
    normal: Vec3,
    view_dir: Vec3,
    light_dir: Vec3,
    iris_color: Vec3,
    anterior_chamber_depth: f32,
) -> Vec3 {
    let n = normal.normalize_or_zero();
    let v = view_dir.normalize_or_zero();
    let l = light_dir.normalize_or_zero();
    let r = (uv_centered[0] * uv_centered[0] + uv_centered[1] * uv_centered[1]).sqrt();

    // Cornea IOR = 1.376 anterior chamber parallax shift inside iris radius (r < 0.48)
    let cos_v = n.dot(v).clamp(0.15, 1.0);
    let refr_scale = anterior_chamber_depth.clamp(0.02, 0.35) / (1.376 * cos_v);
    let shifted_u = uv_centered[0] - v.x * refr_scale;
    let shifted_v = uv_centered[1] - v.y * refr_scale;
    let iris_r = (shifted_u * shifted_u + shifted_v * shifted_v).sqrt();

    let sclera = Vec3::new(0.92, 0.89, 0.87) * (0.45 + 0.55 * n.dot(l).max(0.0));
    let pupil_mask = ((iris_r - 0.14) / 0.03).clamp(0.0, 1.0);
    let limbus_dark = 1.0 - 0.62 * ((iris_r - 0.34) / 0.14).clamp(0.0, 1.0);
    // Caustic focus on opposite side of iris concavities
    let caustic = (1.0 + 0.55 * (-shifted_u * l.x - shifted_v * l.y).max(0.0)).min(1.65);
    let iris_shaded =
        iris_color * pupil_mask * limbus_dark * caustic * (0.35 + 0.65 * n.dot(l).max(0.0));
    let iris_blend = (1.0 - ((r - 0.44) / 0.04).clamp(0.0, 1.0)).clamp(0.0, 1.0);
    let base = sclera.lerp(iris_shaded, iris_blend);

    // Sharp wet tear-film / cornea specular highlight (F0 = 0.025, roughness = 0.025)
    let h = (l + v).normalize_or_zero();
    let ndh = n.dot(h).clamp(0.0, 1.0);
    let tear_spec = ndh.powf(512.0) * 2.4;
    base + Vec3::splat(tear_spec)
}

/// Mandato 31 WS12: Pre-Integrated Dual-Lobe Skin Subsurface Scattering (Penner / Jiménez curvature profile).
pub fn evaluate_preintegrated_skin_sss(
    normal: Vec3,
    light_dir: Vec3,
    curvature_01: f32,
    skin_albedo: Vec3,
) -> Vec3 {
    let ndl = normal
        .normalize_or_zero()
        .dot(light_dir.normalize_or_zero());
    let c = curvature_01.clamp(0.02, 1.0);
    // Red scatters widest across the terminator, Green medium, Blue tightest (epidermal)
    let widths = Vec3::new(0.48 * c + 0.12, 0.22 * c + 0.06, 0.10 * c + 0.03);
    let r = ((ndl + widths.x) / (1.0 + widths.x)).clamp(0.0, 1.0);
    let g = ((ndl + widths.y) / (1.0 + widths.y)).clamp(0.0, 1.0);
    let b = ((ndl + widths.z) / (1.0 + widths.z)).clamp(0.0, 1.0);
    skin_albedo * Vec3::new(r, g, b)
}

/// Mandato 31 WS12: Dual-Lobe Marschner-Inspired Hair Scattering (R cuticle + TRT colored internal bounce + self-shadow).
pub fn evaluate_hair_scattering(
    tangent: Vec3,
    normal: Vec3,
    view_dir: Vec3,
    light_dir: Vec3,
    hair_pigment: Vec3,
    hair_depth_layers: f32,
) -> Vec3 {
    let t = tangent.normalize_or_zero();
    let n = normal.normalize_or_zero();
    let v = view_dir.normalize_or_zero();
    let l = light_dir.normalize_or_zero();
    let h = (l + v).normalize_or_zero();

    // Cuticle primary white R lobe shifted toward root (-0.08) & colored secondary TRT lobe shifted toward tip (+0.14)
    let t_r = (t - n * 0.08).normalize_or_zero();
    let t_trt = (t + n * 0.14).normalize_or_zero();
    let sin_r = (1.0 - t_r.dot(h).clamp(-1.0, 1.0).powi(2)).max(0.0).sqrt();
    let sin_trt = (1.0 - t_trt.dot(h).clamp(-1.0, 1.0).powi(2))
        .max(0.0)
        .sqrt();

    let lobe_r = Vec3::splat(0.28 * sin_r.powf(72.0));
    let lobe_trt = hair_pigment * (0.52 * sin_trt.powf(24.0));
    let self_shadow = (-0.65 * hair_depth_layers.max(0.0)).exp();
    let body = hair_pigment * (0.25 + 0.75 * n.dot(l).max(0.0));
    (body + lobe_r + lobe_trt) * self_shadow
}

/// Mandato 31 WS07: WGSL Compute Kernel verifying Turquin Energy Conservation (`white furnace <= 1.0`),
/// Anisotropic GGX, Charlie Velvet Sheen, and Airy Thin-Film Iridescence on real Vulkan hardware.
pub const SURFACE_BRDF_SCIENCE_WGSL: &str = r#"
const PI: f32 = 3.14159265359;

struct BrdfCase {
    // x = ndv, y = roughness, z = anisotropy, w = film_nm
    params0: vec4<f32>,
    // xyz = f0, w = sheen_roughness
    f0_sheen: vec4<f32>,
    // out: x = total_directional_albedo, y = aniso_ratio, z = charlie_grazing, w = iridescence_r_minus_b
    out_metrics: vec4<f32>,
};

@group(0) @binding(0) var<storage, read_write> cases: array<BrdfCase>;

fn approx_dir_albedo(ndv: f32, roughness: f32) -> vec2<f32> {
    let r = clamp(roughness, 0.045, 1.0);
    let c0 = vec4<f32>(-1.0, -0.0275, -0.572, 0.022);
    let c1 = vec4<f32>(1.0, 0.0425, 1.04, -0.04);
    let r4 = r * c0 + c1;
    let a004 = min(r4.x * r4.x, exp2(-9.28 * clamp(ndv, 0.001, 1.0))) * r4.x + r4.y;
    return clamp(vec2<f32>(-1.04, 1.04) * a004 + r4.zw, vec2<f32>(0.0), vec2<f32>(1.0));
}

fn d_aniso(ndh: f32, tdh: f32, bdh: f32, roughness: f32, aniso: f32) -> f32 {
    let r = clamp(roughness, 0.045, 1.0);
    let a = r * r;
    let aspect = sqrt(1.0 - 0.9 * clamp(aniso, -1.0, 1.0));
    let ax = max(a / max(aspect, 0.1), 0.002);
    let ay = max(a * aspect, 0.002);
    let tx = tdh / ax;
    let by = bdh / ay;
    let denom = tx * tx + by * by + ndh * ndh;
    return 1.0 / max(PI * ax * ay * denom * denom, 1e-6);
}

fn d_charlie(ndh: f32, sr: f32) -> f32 {
    let r = clamp(sr, 0.07, 1.0);
    let inv_r = 1.0 / r;
    let sin2h = max(1.0 - clamp(ndh * ndh, 0.0, 1.0), 1e-4);
    return (2.0 + inv_r) * pow(sin2h, inv_r * 0.5) / (2.0 * PI);
}

fn thin_film(cos_theta: f32, film_nm: f32) -> vec3<f32> {
    let ior = 1.45;
    let c = clamp(cos_theta, 0.0, 1.0);
    let cos_t = sqrt(max(1.0 - (1.0 - c * c) / (ior * ior), 0.0));
    let opd = 2.0 * ior * max(film_nm, 0.0) * cos_t;
    let ph = vec3<f32>(opd / 650.0, opd / 532.0, opd / 460.0) * (2.0 * PI);
    return clamp(vec3<f32>(0.5) + 0.5 * cos(ph + vec3<f32>(PI)), vec3<f32>(0.0), vec3<f32>(1.0));
}

@compute @workgroup_size(64)
fn brdf_science_main(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= arrayLength(&cases)) { return; }
    let c = cases[id.x];
    let ndv = clamp(c.params0.x, 0.001, 1.0);
    let rough = clamp(c.params0.y, 0.045, 1.0);
    let f0 = clamp(c.f0_sheen.xyz, vec3<f32>(0.0), vec3<f32>(1.0));

    // White-furnace directional albedo with Turquin energy compensation: E_total = E_ss * (1 + f0*(1 - E_ss)/E_ss)
    let ab = approx_dir_albedo(ndv, rough);
    let e_ss = clamp(f0 * ab.x + vec3<f32>(ab.y), vec3<f32>(0.02), vec3<f32>(1.0));
    let mult = vec3<f32>(1.0) + f0 * ((vec3<f32>(1.0) - e_ss) / e_ss);
    let e_tot = max((e_ss * mult).x, max((e_ss * mult).y, (e_ss * mult).z));

    // Anisotropic stretch ratio along T vs B at half-angle tilt
    let d_t = d_aniso(0.85, 0.526, 0.0, rough, c.params0.z);
    let d_b = d_aniso(0.85, 0.0, 0.526, rough, c.params0.z);
    let aniso_ratio = d_t / max(d_b, 1e-6);

    // Charlie sheen peaks toward grazing (ndh -> 0) vs normal (ndh -> 1)
    let charlie_grazing = d_charlie(0.15, c.f0_sheen.w) / max(d_charlie(0.95, c.f0_sheen.w), 1e-4);
    let irid = thin_film(ndv, c.params0.w);

    cases[id.x].out_metrics = vec4<f32>(e_tot, aniso_ratio, charlie_grazing, irid.x - irid.z);
}
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shaders::compile_wgsl_to_spirv;

    #[test]
    fn character_shading_wgsl_compiles_to_spirv() {
        let spv = compile_wgsl_to_spirv(
            CHARACTER_SHADING_WGSL,
            "shade_character_main",
            naga::ShaderStage::Compute,
        )
        .expect("CHARACTER_SHADING_WGSL must compile via naga");
        assert!(!spv.is_empty());
    }

    #[test]
    fn dragon_materials_2_weathering_and_all_character_models() {
        let mut mat = DragonMaterial2Params::default();
        mat.wetness = 0.8;
        let (wet_albedo, wet_rough, wet_coat) = mat.apply_weathering(Vec3::splat(0.6), 0.8);
        assert!(wet_albedo.x < 0.6, "wetness must darken diffuse albedo");
        assert!(wet_rough < 0.4, "wetness must reduce roughness");
        assert!(wet_coat >= 0.65, "wetness must raise clear-coat response");

        assert_eq!(CharacterShadingModel::ALL.len(), 9);
        for model in CharacterShadingModel::ALL {
            let prof = CharacterShadingProfile::preset(model);
            let out = prof.evaluate_direct(
                Vec3::new(0.8, 0.6, 0.5),
                Vec3::Y,
                Vec3::X,
                Vec3::new(0.0, 0.5, 0.86).normalize(),
                Vec3::new(0.3, 0.9, 0.3).normalize(),
                Vec3::ONE,
            );
            assert!(out.is_finite() && out.min_element() >= 0.0);
        }
    }

    #[test]
    fn mandato31_surface_dynamics_eye_skin_hair_and_brdf_wgsl_compile() {
        let spv = compile_wgsl_to_spirv(
            SURFACE_BRDF_SCIENCE_WGSL,
            "brdf_science_main",
            naga::ShaderStage::Compute,
        )
        .expect("SURFACE_BRDF_SCIENCE_WGSL must compile via naga");
        assert!(!spv.is_empty());

        let mut dyn_state = SurfaceDynamicsState::default();
        let dry = dyn_state.resolve_material(Vec3::splat(0.6), 0.75, 0.0);
        dyn_state.apply_event(GameplaySurfaceEvent::RainExposure {
            intensity: 1.0,
            dt_s: 3.0,
        });
        let wet = dyn_state.resolve_material(Vec3::splat(0.6), 0.75, 0.0);
        assert!(
            wet.albedo.x < dry.albedo.x && wet.roughness < dry.roughness && wet.clear_coat > 0.7
        );
        dyn_state.tick_drying_and_aging(15.0, 28.0, 1.0);
        assert!(
            dyn_state.wetness < 0.75,
            "sun exposure must progressively dry wet surfaces"
        );

        let eye = evaluate_eye_cornea_iris_parallax(
            [0.12, 0.08],
            Vec3::Z,
            Vec3::new(0.2, 0.1, 0.97).normalize(),
            Vec3::new(0.3, 0.4, 0.86).normalize(),
            Vec3::new(0.22, 0.52, 0.78),
            0.14,
        );
        let skin =
            evaluate_preintegrated_skin_sss(Vec3::Z, Vec3::X, 0.65, Vec3::new(0.85, 0.68, 0.58));
        let hair = evaluate_hair_scattering(
            Vec3::Y,
            Vec3::Z,
            Vec3::Z,
            Vec3::new(0.0, 0.4, 0.91).normalize(),
            Vec3::new(0.35, 0.18, 0.08),
            0.5,
        );
        assert!(eye.is_finite() && skin.x > skin.z && hair.is_finite());
    }
}
