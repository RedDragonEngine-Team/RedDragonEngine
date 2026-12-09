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
