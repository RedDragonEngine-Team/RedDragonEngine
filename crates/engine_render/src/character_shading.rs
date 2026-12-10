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
            CharacterShadingModel::Anime | CharacterShadingModel::Cel | CharacterShadingModel::Toon => Self {
                model,
                ramp_bands: if model == CharacterShadingModel::Toon { 2 } else { 3 },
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
            let t_shifted = (tangent.normalize_or_zero() + n * self.hair_aniso_shift).normalize_or_zero();
            let t_dot_h = t_shifted.dot(h).clamp(-1.0, 1.0);
            let sin_th = (1.0 - t_dot_h * t_dot_h).max(0.0).sqrt();
            let kk = sin_th.powf(48.0) * ndl.sqrt();
            spec += light_color * (0.45 * kk);
        }

        // Fresnel rim light (gated toward lit side for natural separation)
        let ndv = n.dot(v).clamp(0.0, 1.0);
        let rim = (1.0 - ndv).powf(self.rim_power.max(0.5)) * self.rim_strength * (0.35 + 0.65 * ndl);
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
}
