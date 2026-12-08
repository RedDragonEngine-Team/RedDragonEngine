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
    UrbanArchitecture,
    EnergyEmissive,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_stylized_anime_profiles_outline_fade_and_accessibility_impact_frames() {
        let leather = AnimeMaterialProfile::preset(AnimeMaterialClass::Leather);
        assert!(leather.effective_outline_px(5.0) > leather.effective_outline_px(55.0));

        let mut fx = ImpactFrameController::default();
        fx.trigger(ImpactFrameMode::HighContrastMono, 0.06, 0.95, [0.7, 0.1, 1.0], false);
        assert_eq!(fx.mode, ImpactFrameMode::HighContrastMono);
        fx.tick(0.08);
        assert_eq!(fx.mode, ImpactFrameMode::None);

        // Accessibility mode suppresses strobe impact frames while preserving mild readable speed lines
        fx.trigger(ImpactFrameMode::InvertedSilhouette, 0.08, 1.0, [1.0, 0.2, 0.8], true);
        assert_eq!(fx.mode, ImpactFrameMode::None);
        assert!(fx.speed_lines <= 0.35);
    }
}
