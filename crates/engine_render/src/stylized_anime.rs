//! Generic Stylized Anime & Illustrative Rendering Plugin (`engine_render::stylized_anime`).
//!
//! 100% engine-generic (usable by anime action games, stylized RPGs, cel-shaded adventures, etc.):
//! - Configurable cel-shading bands, color/shadow ramps, colored shadows, rim light
//! - Distance-adaptive outline thickness & selective per-material ink outlines
//! - Specialized material profiles (AnimeSkin, AnimeHair, AnimeEye, StylizedLeather, Metal, Energy)
//! - Dynamic Impact Frames, Speed Lines, Halftone & Gameplay Event Color Grading + Accessibility caps.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AnimeMaterialClass {
    Skin,
    Hair,
    Eye,
    Leather,
    Fabric,
    Metal,
    Plastic,
    Wood,
    Stone,
    Concrete,
    Asphalt,
    Glass,
    Water,
    Vegetation,
    UrbanArchitecture,
    EnergyEmissive,
    StylizedPbr,
}

impl AnimeMaterialClass {
    pub const ALL: [Self; 17] = [
        Self::Skin,
        Self::Hair,
        Self::Eye,
        Self::Leather,
        Self::Fabric,
        Self::Metal,
        Self::Plastic,
        Self::Wood,
        Self::Stone,
        Self::Concrete,
        Self::Asphalt,
        Self::Glass,
        Self::Water,
        Self::Vegetation,
        Self::UrbanArchitecture,
        Self::EnergyEmissive,
        Self::StylizedPbr,
    ];
}

/// Mandato 59 §5 & WS157–WS166: Generic DarkAnimeCinematic Art Direction Profile
/// (mature high-contrast cinematic anime look, reusable across any game).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DarkAnimeCinematicProfile {
    pub profile_id: String,
    pub obsidian_black_hex: String,
    pub charcoal_hex: String,
    pub steel_gray_hex: String,
    pub warm_stone_hex: String,
    pub ivory_hex: String,
    pub crimson_hex: String,
    pub blood_red_hex: String,
    pub deep_violet_hex: String,
    pub midnight_blue_hex: String,
    pub moonlight_blue_hex: String,
    pub amber_light_hex: String,
    pub energy_white_hex: String,
    pub black_clothing_fold_lift: f32,
    pub selective_rim_strength: f32,
    pub curvature_outline_strength: f32,
    pub max_bloom_intensity: f32,
    pub reactive_combat_light_boost: f32,
    pub accessibility_strobe_cap: bool,
}

impl Default for DarkAnimeCinematicProfile {
    fn default() -> Self {
        Self {
            profile_id: "DarkAnimeCinematic".into(),
            obsidian_black_hex: "#101117".into(),
            charcoal_hex: "#242631".into(),
            steel_gray_hex: "#59616F".into(),
            warm_stone_hex: "#C0AD96".into(),
            ivory_hex: "#E8DFD2".into(),
            crimson_hex: "#A91835".into(),
            blood_red_hex: "#D12C45".into(),
            deep_violet_hex: "#573580".into(),
            midnight_blue_hex: "#18283F".into(),
            moonlight_blue_hex: "#91A9D0".into(),
            amber_light_hex: "#E8A45D".into(),
            energy_white_hex: "#F3F4FF".into(),
            black_clothing_fold_lift: 0.032,
            selective_rim_strength: 0.24,
            curvature_outline_strength: 0.65,
            max_bloom_intensity: 0.26,
            reactive_combat_light_boost: 1.45,
            accessibility_strobe_cap: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnimeMaterialProfile {
    pub class: AnimeMaterialClass,
    pub light_bands: u8,
    pub shadow_tint_rgb: [f32; 3],
    pub rim_light_color: [f32; 3],
    pub rim_light_strength: f32,
    pub specular_sharpness: f32,
    pub outline_thickness_px: f32,
    pub outline_color_rgb: [f32; 3],
    pub face_shadow_softness: f32,
    pub halftone_strength: f32,
}

impl AnimeMaterialProfile {
    pub fn preset(class: AnimeMaterialClass) -> Self {
        match class {
            AnimeMaterialClass::Skin => Self {
                class,
                light_bands: 2,
                shadow_tint_rgb: [0.76, 0.48, 0.56],
                rim_light_color: [1.0, 0.88, 0.82],
                rim_light_strength: 0.35,
                specular_sharpness: 0.25,
                outline_thickness_px: 1.4,
                outline_color_rgb: [0.16, 0.08, 0.12],
                face_shadow_softness: 0.18,
                halftone_strength: 0.0,
            },
            AnimeMaterialClass::Hair => Self {
                class,
                light_bands: 3,
                shadow_tint_rgb: [0.22, 0.14, 0.30],
                rim_light_color: [0.75, 0.55, 1.0],
                rim_light_strength: 0.65,
                specular_sharpness: 0.88,
                outline_thickness_px: 1.8,
                outline_color_rgb: [0.06, 0.04, 0.09],
                face_shadow_softness: 0.05,
                halftone_strength: 0.0,
            },
            AnimeMaterialClass::Leather => Self {
                class,
                light_bands: 3,
                shadow_tint_rgb: [0.10, 0.07, 0.18],
                rim_light_color: [0.68, 0.32, 1.0],
                rim_light_strength: 0.85,
                specular_sharpness: 0.82,
                outline_thickness_px: 2.0,
                outline_color_rgb: [0.03, 0.02, 0.05],
                face_shadow_softness: 0.0,
                halftone_strength: 0.05,
            },
            AnimeMaterialClass::EnergyEmissive => Self {
                class,
                light_bands: 2,
                shadow_tint_rgb: [0.55, 0.15, 0.95],
                rim_light_color: [1.0, 0.85, 1.0],
                rim_light_strength: 1.2,
                specular_sharpness: 0.95,
                outline_thickness_px: 0.0,
                outline_color_rgb: [0.0; 3],
                face_shadow_softness: 0.0,
                halftone_strength: 0.15,
            },
            _ => Self {
                class,
                light_bands: 3,
                shadow_tint_rgb: [0.18, 0.14, 0.28],
                rim_light_color: [0.95, 0.72, 0.42],
                rim_light_strength: 0.30,
                specular_sharpness: 0.55,
                outline_thickness_px: 1.2,
                outline_color_rgb: [0.08, 0.06, 0.10],
                face_shadow_softness: 0.0,
                halftone_strength: 0.0,
            },
        }
    }

    /// Distance-attenuated outline thickness so distant architecture never turns black/aliased.
    pub fn effective_outline_px(&self, camera_distance_m: f32) -> f32 {
        let fade = (1.0 - ((camera_distance_m - 12.0).max(0.0) / 48.0)).clamp(0.15, 1.0);
        self.outline_thickness_px * fade
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StylizedAnimeRenderConfig {
    pub enabled: bool,
    pub global_band_count: u8,
    pub shadow_tint_rgb: [f32; 3],
    pub bloom_clamp_max: f32,
    pub speed_lines_intensity: f32,
    pub halftone_overlay_strength: f32,
    pub reduce_flashes_accessibility: bool,
}

impl Default for StylizedAnimeRenderConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            global_band_count: 3,
            shadow_tint_rgb: [0.14, 0.09, 0.24],
            bloom_clamp_max: 0.75,
            speed_lines_intensity: 0.0,
            halftone_overlay_strength: 0.0,
            reduce_flashes_accessibility: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ImpactFrameMode {
    None,
    HighContrastMono,
    InvertedSilhouette,
    ChromaticAccent,
}

/// Real-time Anime Impact Frame & Speed-Line Controller (zero static images!).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ImpactFrameController {
    pub mode: ImpactFrameMode,
    pub remaining_s: f32,
    pub speed_lines: f32,
    pub tint_rgb: [f32; 3],
}

impl Default for ImpactFrameMode {
    fn default() -> Self {
        Self::None
    }
}

impl ImpactFrameController {
    pub fn trigger(
        &mut self,
        mode: ImpactFrameMode,
        duration_s: f32,
        speed_lines: f32,
        tint_rgb: [f32; 3],
        reduce_flashes: bool,
    ) {
        if reduce_flashes {
            self.mode = ImpactFrameMode::None;
            self.remaining_s = 0.0;
            self.speed_lines = (speed_lines * 0.25).clamp(0.0, 0.35);
            self.tint_rgb = tint_rgb;
            return;
        }
        self.mode = mode;
        self.remaining_s = duration_s.clamp(0.016, 0.20);
        self.speed_lines = speed_lines.clamp(0.0, 1.0);
        self.tint_rgb = tint_rgb;
    }

    pub fn tick(&mut self, dt_s: f32) {
        if self.remaining_s > 0.0 {
            self.remaining_s = (self.remaining_s - dt_s.max(0.0)).max(0.0);
            if self.remaining_s <= 0.0 {
                self.mode = ImpactFrameMode::None;
            }
        }
        self.speed_lines = (self.speed_lines - dt_s.max(0.0) * 3.0).max(0.0);
    }
}

/// Mandato 30 §11: Evaluates artist-authored SDF Face Shadow threshold so anime facial shadows
/// sweep cleanly across nose/cheeks without polygon self-shadowing artifacts.
#[inline]
pub fn evaluate_sdf_face_shadow(sdf_sample: f32, light_forward_dot: f32, softness: f32) -> f32 {
    let threshold = (0.5 - 0.5 * light_forward_dot.clamp(-1.0, 1.0)).clamp(0.0, 1.0);
    let half_w = softness.clamp(0.005, 0.35);
    let t = ((sdf_sample - (threshold - half_w)) / (2.0 * half_w)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Mandato 30 §11: WGSL Compute Shader for Depth + Normal-Aware Screen-Space Anime Ink Outline,
/// SDF Face Shadow thresholding, and Manga Halftone dot shading (validated via naga).
pub const ANIME_OUTLINE_HALFTONE_WGSL: &str = r#"
struct AnimePixelCase {
    // x = center_depth, y = neighbor_max_depth_diff, z = normal_dot_neighbor, w = halftone_strength
    depth_norm_ht: vec4<f32>,
    // x = sdf_sample, y = light_forward_dot, z = sdf_softness, w = pixel_phase [0..1]
    sdf_params: vec4<f32>,
    lit_rgb_outline_w: vec4<f32>,
    outline_rgb_pad: vec4<f32>,
    out_rgba: vec4<f32>,
};

@group(0) @binding(0) var<storage, read_write> pixels: array<AnimePixelCase>;

@compute @workgroup_size(64)
fn anime_outline_sdf_main(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= arrayLength(&pixels)) { return; }
    let p = pixels[id.x];
    // Depth + Normal discontinuity edge detector
    let rel_depth_edge = p.depth_norm_ht.y / max(p.depth_norm_ht.x, 0.1);
    let normal_edge = 1.0 - clamp(p.depth_norm_ht.z, -1.0, 1.0);
    let edge_mask = clamp(smoothstep(0.04, 0.10, rel_depth_edge) + smoothstep(0.35, 0.70, normal_edge), 0.0, 1.0)
        * clamp(p.lit_rgb_outline_w.w, 0.0, 1.0);

    // SDF Face shadow factor
    let thresh = clamp(0.5 - 0.5 * clamp(p.sdf_params.y, -1.0, 1.0), 0.0, 1.0);
    let hw = clamp(p.sdf_params.z, 0.005, 0.35);
    let sdf_lit = smoothstep(thresh - hw, thresh + hw, p.sdf_params.x);

    // Manga halftone dot modulation in shadow regions
    let dot_wave = 0.5 + 0.5 * cos(p.sdf_params.w * 6.2831853);
    let halftone = mix(1.0, step(0.45, dot_wave), (1.0 - sdf_lit) * clamp(p.depth_norm_ht.w, 0.0, 1.0));

    let shaded = p.lit_rgb_outline_w.xyz * mix(0.48, 1.0, sdf_lit) * mix(0.65, 1.0, halftone);
    let final_rgb = mix(shaded, p.outline_rgb_pad.xyz, edge_mask);
    pixels[id.x].out_rgba = vec4<f32>(final_rgb, edge_mask);
}
"#;

/// Mandato 31 WS13: Evaluates Anime Interior Crease Ink Lines, Character-Specific 4-Stop Shadow Ramp,
/// Dual-Angle Manga Cross-Hatching (`45°` + `135°`), and Brush-Edge Shadow Modulation.
pub fn evaluate_anime_artistic_surface(
    ndl: f32,
    normal_laplacian: f32,
    screen_uv: [f32; 2],
    ramp_stops_rgb: [[f32; 3]; 4],
    hatching_density: f32,
    brush_grain_01: f32,
) -> ([f32; 3], f32) {
    let brush_shift = (brush_grain_01 - 0.5) * 0.12;
    let lit = (ndl + brush_shift).clamp(0.0, 1.0);
    let ramp_pos = lit * 3.0;
    let idx = (ramp_pos.floor() as usize).min(2);
    let frac = (ramp_pos - idx as f32).clamp(0.0, 1.0);
    // Crisp artistic band transition within each ramp interval
    let step_t = ((frac - 0.38) / 0.24).clamp(0.0, 1.0);
    let smooth = step_t * step_t * (3.0 - 2.0 * step_t);
    let c0 = ramp_stops_rgb[idx];
    let c1 = ramp_stops_rgb[idx + 1];
    let mut rgb = [
        c0[0] + (c1[0] - c0[0]) * smooth,
        c0[1] + (c1[1] - c0[1]) * smooth,
        c0[2] + (c1[2] - c0[2]) * smooth,
    ];

    // Dual-angle Manga Cross-Hatching in deep/mid shadows
    if hatching_density > 0.01 && lit < 0.55 {
        let freq = 40.0 + hatching_density * 120.0;
        let h1 = ((screen_uv[0] + screen_uv[1]) * freq).sin().abs();
        let h2 = ((screen_uv[0] - screen_uv[1]) * freq).sin().abs();
        let mut ink = 1.0f32;
        if lit < 0.55 && h1 < 0.22 {
            ink *= 0.62;
        }
        if lit < 0.25 && h2 < 0.24 {
            ink *= 0.52;
        }
        for ch in &mut rgb {
            *ch *= ink;
        }
    }

    // Interior geometric normal-crease line mask (cloth folds, armor panel lines)
    let interior_line = ((normal_laplacian - 0.22) / 0.28).clamp(0.0, 1.0);
    for ch in &mut rgb {
        *ch *= 1.0 - 0.82 * interior_line;
    }
    (rgb, interior_line)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_stylized_anime_profiles_outline_fade_and_accessibility_impact_frames() {
        let leather = AnimeMaterialProfile::preset(AnimeMaterialClass::Leather);
        assert!(leather.effective_outline_px(5.0) > leather.effective_outline_px(55.0));

        let mut fx = ImpactFrameController::default();
        fx.trigger(
            ImpactFrameMode::HighContrastMono,
            0.06,
            0.95,
            [0.7, 0.1, 1.0],
            false,
        );
        assert_eq!(fx.mode, ImpactFrameMode::HighContrastMono);
        fx.tick(0.08);
        assert_eq!(fx.mode, ImpactFrameMode::None);

        // Accessibility mode suppresses strobe impact frames while preserving mild readable speed lines
        fx.trigger(
            ImpactFrameMode::InvertedSilhouette,
            0.08,
            1.0,
            [1.0, 0.2, 0.8],
            true,
        );
        assert_eq!(fx.mode, ImpactFrameMode::None);
        assert!(fx.speed_lines <= 0.35);

        // SDF Face Shadow & Anime Outline WGSL SPIR-V verification
        assert!(evaluate_sdf_face_shadow(0.85, 0.8, 0.05) > 0.95);
        assert!(evaluate_sdf_face_shadow(0.15, -0.8, 0.05) < 0.05);
        let spv = crate::shaders::compile_wgsl_to_spirv(
            ANIME_OUTLINE_HALFTONE_WGSL,
            "anime_outline_sdf_main",
            crate::shaders::ShaderStage::Compute,
        )
        .expect("ANIME_OUTLINE_HALFTONE_WGSL must compile to SPIR-V");
        assert!(!spv.is_empty());

        // Mandato 59: 17 material domains + DarkAnimeCinematicProfile serialization
        assert_eq!(AnimeMaterialClass::ALL.len(), 17);
        let dac = DarkAnimeCinematicProfile::default();
        assert_eq!(dac.obsidian_black_hex, "#101117");
        let json = serde_json::to_string(&dac).expect("serialize DarkAnimeCinematicProfile");
        assert!(json.contains("#A91835") && json.contains("#18283F"));
    }
}
