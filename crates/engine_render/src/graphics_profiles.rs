//! Mandato 21 — Graphics Profiles (Low, High, RTX Hybrid, Ultra, Cinematic),
//! Cross-Vendor Upscaler Abstraction & A/B Split-Screen Comparison (`engine_render::graphics_profiles`).

use crate::color_grading::{ColorGradingPreset, ToneMapperKind};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum GraphicsProfileKind {
    Low,
    #[default]
    High,
    RtxHybrid,
    Ultra,
    Cinematic,
}

impl GraphicsProfileKind {
    pub const ALL: [Self; 5] = [
        Self::Low,
        Self::High,
        Self::RtxHybrid,
        Self::Ultra,
        Self::Cinematic,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Low => "Low (Raster Fast)",
            Self::High => "High (Discrete PBR+GI)",
            Self::RtxHybrid => "RTX Hybrid (RT Reflections/Shadows)",
            Self::Ultra => "Ultra (Max Realtime)",
            Self::Cinematic => "Cinematic (Path-Traced Reference)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum UpscalerMode {
    #[default]
    Native,
    DragonTsr,
    FsrSpatialFallback,
    XessFallback,
    DlssSuperResolutionOptional,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphicsProfileConfig {
    pub kind: GraphicsProfileKind,
    pub render_scale: f32,
    pub shadow_resolution: u32,
    pub gi_quality: u32,
    pub ao_enabled: bool,
    pub ssr_enabled: bool,
    pub volumetrics_enabled: bool,
    pub taa_enabled: bool,
    pub rt_reflections: bool,
    pub rt_shadows: bool,
    pub rt_gi: bool,
    pub path_tracing_spp: u32,
    pub tone_mapper: ToneMapperKind,
    pub grading_preset: ColorGradingPreset,
    pub upscaler: UpscalerMode,
    pub bloom_intensity: f32,
}

impl GraphicsProfileConfig {
    pub fn from_kind(kind: GraphicsProfileKind) -> Self {
        match kind {
            GraphicsProfileKind::Low => Self {
                kind,
                render_scale: 0.85,
                shadow_resolution: 1024,
                gi_quality: 0,
                ao_enabled: true,
                ssr_enabled: false,
                volumetrics_enabled: false,
                taa_enabled: false,
                rt_reflections: false,
                rt_shadows: false,
                rt_gi: false,
                path_tracing_spp: 0,
                tone_mapper: ToneMapperKind::AcesFilmic,
                grading_preset: ColorGradingPreset::Natural,
                upscaler: UpscalerMode::Native,
                bloom_intensity: 0.25,
            },
            GraphicsProfileKind::High => Self {
                kind,
                render_scale: 1.0,
                shadow_resolution: 2048,
                gi_quality: 2,
                ao_enabled: true,
                ssr_enabled: true,
                volumetrics_enabled: true,
                taa_enabled: true,
                rt_reflections: false,
                rt_shadows: false,
                rt_gi: false,
                path_tracing_spp: 0,
                tone_mapper: ToneMapperKind::AgX,
                grading_preset: ColorGradingPreset::Cinematic,
                upscaler: UpscalerMode::Native,
                bloom_intensity: 0.34,
            },
            GraphicsProfileKind::RtxHybrid => Self {
                kind,
                render_scale: 0.75,
                shadow_resolution: 2048,
                gi_quality: 3,
                ao_enabled: true,
                ssr_enabled: true,
                volumetrics_enabled: true,
                taa_enabled: true,
                rt_reflections: true,
                rt_shadows: true,
                rt_gi: true,
                path_tracing_spp: 0,
                tone_mapper: ToneMapperKind::AgX,
                grading_preset: ColorGradingPreset::Photorealistic,
                upscaler: UpscalerMode::DragonTsr,
                bloom_intensity: 0.32,
            },
            GraphicsProfileKind::Ultra => Self {
                kind,
                render_scale: 1.0,
                shadow_resolution: 4096,
                gi_quality: 3,
                ao_enabled: true,
                ssr_enabled: true,
                volumetrics_enabled: true,
                taa_enabled: true,
                rt_reflections: true,
                rt_shadows: true,
                rt_gi: true,
                path_tracing_spp: 0,
                tone_mapper: ToneMapperKind::AgX,
                grading_preset: ColorGradingPreset::Cinematic,
                upscaler: UpscalerMode::Native,
                bloom_intensity: 0.36,
            },
            GraphicsProfileKind::Cinematic => Self {
                kind,
                render_scale: 1.0,
                shadow_resolution: 4096,
                gi_quality: 3,
                ao_enabled: true,
                ssr_enabled: true,
                volumetrics_enabled: true,
                taa_enabled: false,
                rt_reflections: true,
                rt_shadows: true,
                rt_gi: true,
                path_tracing_spp: 64,
                tone_mapper: ToneMapperKind::AgX,
                grading_preset: ColorGradingPreset::FilmNeutral,
                upscaler: UpscalerMode::Native,
                bloom_intensity: 0.28,
            },
        }
    }
}

/// Interactive split-screen A/B comparison state (Mandato 21 §71).
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct AbComparisonState {
    pub enabled: bool,
    pub divider_01: f32,
    pub left_label: &'static str,
    pub right_label: &'static str,
}

impl Default for AbComparisonState {
    fn default() -> Self {
        Self {
            enabled: false,
            divider_01: 0.5,
            left_label: "Legacy Raster",
            right_label: "DragonRender Ultimate (AgX + GI)",
        }
    }
}

// ============================================================================
// MANDATO 30 §6 — DRAGONTEMPORAL ULTRA: TSR RECONSTRUCTION & OFFICIAL SDK PLUGIN TRAIT
// ============================================================================

/// Temporal Super Resolution (TSR) arbitrary render-scale reconstruction configuration (§6).
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct TemporalSuperResolutionConfig {
    pub internal_scale: f32,
    pub reactive_mask_strength: f32,
    pub transparency_mask_strength: f32,
    pub anti_flicker_thin_geometry: f32,
    pub adaptive_sharpening: f32,
}

impl Default for TemporalSuperResolutionConfig {
    fn default() -> Self {
        Self {
            internal_scale: 0.67, // Quality TSR (1440p -> 4K / 720p -> 1080p)
            reactive_mask_strength: 0.85,
            transparency_mask_strength: 0.70,
            anti_flicker_thin_geometry: 0.75,
            adaptive_sharpening: 0.28,
        }
    }
}

impl TemporalSuperResolutionConfig {
    /// Computes recommended Halton jitter phase length `8 * ceil((1 / scale)^2)` (e.g. 18->32 phases at 50% scale).
    pub fn recommended_jitter_phases(&self) -> u32 {
        let s = self.internal_scale.clamp(0.5, 1.0);
        let mult = (1.0 / (s * s)).ceil() as u32;
        (8 * mult).clamp(8, 32)
    }

    /// Generates sub-pixel Halton(2, 3) jitter offset in `[-0.5, +0.5]` internal pixel units.
    pub fn halton_jitter_px(&self, frame_index: u32) -> [f32; 2] {
        fn radical_inv(mut n: u32, base: u32) -> f32 {
            let mut val = 0.0f32;
            let inv_b = 1.0 / base as f32;
            let mut f = inv_b;
            while n > 0 {
                val += (n % base) as f32 * f;
                n /= base;
                f *= inv_b;
            }
            val
        }
        let phase = (frame_index % self.recommended_jitter_phases()) + 1;
        [radical_inv(phase, 2) - 0.5, radical_inv(phase, 3) - 0.5]
    }
}

/// Official vendor upscaler plugin boundary (DLSS / FSR / XeSS) — strictly prohibits fake simulation (§6).
/// Returns `is_sdk_linked() == false` unless a genuine vendor SDK plugin is registered at runtime.
pub trait ExternalUpscalerPlugin: Send + Sync {
    fn vendor_name(&self) -> &'static str;
    fn is_sdk_linked(&self) -> bool;
    fn supports_frame_generation(&self) -> bool;
}

pub struct UnlinkedVendorUpscalerStub(pub &'static str);

impl ExternalUpscalerPlugin for UnlinkedVendorUpscalerStub {
    fn vendor_name(&self) -> &'static str {
        self.0
    }
    fn is_sdk_linked(&self) -> bool {
        false
    }
    fn supports_frame_generation(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tsr_jitter_scales_phase_count_and_vendor_stubs_never_fake_availability() {
        let native = TemporalSuperResolutionConfig {
            internal_scale: 1.0,
            ..Default::default()
        };
        let perf = TemporalSuperResolutionConfig {
            internal_scale: 0.5,
            ..Default::default()
        };
        assert_eq!(native.recommended_jitter_phases(), 8);
        assert_eq!(perf.recommended_jitter_phases(), 32);
        let j = perf.halton_jitter_px(3);
        assert!(j[0].abs() <= 0.5 && j[1].abs() <= 0.5);

        let dlss = UnlinkedVendorUpscalerStub("NVIDIA DLSS");
        assert!(
            !dlss.is_sdk_linked(),
            "must never simulate unlinked proprietary SDKs"
        );
    }
}
