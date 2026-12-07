//! Unreal-style Viewport Modes & Unified PS1-to-PS5 Render Settings.

use crate::color_grading::{ColorGradingSettings, ToneMapperKind};
use crate::gi::GiQuality;
use glam::Vec3;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u32)]
pub enum ViewportMode {
    Lit = 0,
    Unlit = 1,
    Wireframe = 2,
    LightingOnly = 3,
    Normals = 4,
    Depth = 5,
    GiOnly = 6,
    AoOnly = 7,
    BaseColor = 8,
    Metallic = 9,
    Roughness = 10,
    DirectLighting = 11,
    LightComplexity = 12,
}

impl ViewportMode {
    pub const ALL: [ViewportMode; 13] = [
        ViewportMode::Lit,
        ViewportMode::Unlit,
        ViewportMode::Wireframe,
        ViewportMode::LightingOnly,
        ViewportMode::Normals,
        ViewportMode::Depth,
        ViewportMode::GiOnly,
        ViewportMode::AoOnly,
        ViewportMode::BaseColor,
        ViewportMode::Metallic,
        ViewportMode::Roughness,
        ViewportMode::DirectLighting,
        ViewportMode::LightComplexity,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ViewportMode::Lit => "Lit (PBR + GI)",
            ViewportMode::Unlit => "Unlit",
            ViewportMode::Wireframe => "Wireframe",
            ViewportMode::LightingOnly => "Lighting Only",
            ViewportMode::Normals => "World Normals",
            ViewportMode::Depth => "Depth Buffer",
            ViewportMode::GiOnly => "GI & Indirect Only",
            ViewportMode::AoOnly => "Ambient Occlusion",
            ViewportMode::BaseColor => "Buffer: Base Color",
            ViewportMode::Metallic => "Buffer: Metallic",
            ViewportMode::Roughness => "Buffer: Roughness",
            ViewportMode::DirectLighting => "Direct Lighting Only",
            ViewportMode::LightComplexity => "Light Complexity",
        }
    }
}

/// Unified Visual Style settings (no split HD/SD backends — seamlessly spans PS1 to PS5/PC!).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenderSettings {
    pub view_mode: ViewportMode,
    /// 0.0 = Modern PS5/PC smooth vertices; > 0.0 (e.g. 160.0) = Classic PS1 vertex snapping!
    pub ps1_vertex_snap: f32,
    /// 0.0 = Full HDR + ACES tone mapping; 32.0 = PS1 15-bit color quantization!
    pub ps1_color_levels: f32,
    /// Dynamic Global Illumination bounce strength (0.0..2.0).
    pub gi_intensity: f32,
    #[serde(default)]
    pub gi_quality: GiQuality,
    /// Multi-bounce surface color bleeding strength (0.0..2.0).
    #[serde(default = "default_one")]
    pub gi_bounce_strength: f32,
    /// Sky & Cavity Ambient Occlusion strength (0.0..1.0).
    #[serde(default = "default_ao")]
    pub gi_ao_strength: f32,
    /// Atmospheric distance haze / sun in-scattering density (0.0..0.05).
    #[serde(default = "default_fog")]
    pub fog_density: f32,
    pub sun_direction: Vec3,
    pub sun_color: [f32; 3],
    pub sun_intensity: f32,
    pub sky_color: [f32; 3],
    pub ground_bounce_color: [f32; 3],
    pub exposure: f32,
    pub bloom_intensity: f32,
    pub vignette: f32,
    pub saturation: f32,
    pub crt_scanlines: f32,
    #[serde(default)]
    pub tone_mapper: ToneMapperKind,
    #[serde(default)]
    pub color_grading: ColorGradingSettings,
    #[serde(default)]
    pub auto_exposure: bool,
    #[serde(default = "default_one")]
    pub render_scale: f32,
}

impl Default for RenderSettings {
    fn default() -> Self {
        Self::modern_ps5_preset()
    }
}

impl RenderSettings {
    pub fn modern_ps5_preset() -> Self {
        Self {
            view_mode: ViewportMode::Lit,
            ps1_vertex_snap: 0.0,
            ps1_color_levels: 0.0,
            gi_intensity: 0.95,
            gi_quality: GiQuality::High,
            gi_bounce_strength: 1.15,
            gi_ao_strength: 0.72,
            fog_density: 0.008,
            sun_direction: Vec3::new(0.55, 0.82, 0.42).normalize(),
            sun_color: [1.0, 0.96, 0.88],
            sun_intensity: 2.4,
            sky_color: [0.32, 0.52, 0.82],
            ground_bounce_color: [0.22, 0.18, 0.14],
            exposure: 1.15,
            bloom_intensity: 0.22,
            vignette: 0.14,
            saturation: 1.08,
            crt_scanlines: 0.0,
            tone_mapper: ToneMapperKind::AcesFilmic,
            color_grading: ColorGradingSettings::default(),
            auto_exposure: false,
            render_scale: 1.0,
        }
    }

    pub fn retro_ps1_preset() -> Self {
        Self {
            view_mode: ViewportMode::Lit,
            ps1_vertex_snap: 160.0,
            ps1_color_levels: 24.0,
            gi_intensity: 0.45,
            gi_quality: GiQuality::Low,
            gi_bounce_strength: 0.5,
            gi_ao_strength: 0.35,
            fog_density: 0.004,
            sun_direction: Vec3::new(0.4, 0.85, 0.35).normalize(),
            sun_color: [0.95, 0.92, 0.85],
            sun_intensity: 1.6,
            sky_color: [0.18, 0.22, 0.30],
            ground_bounce_color: [0.10, 0.09, 0.10],
            exposure: 1.0,
            bloom_intensity: 0.05,
            vignette: 0.28,
            saturation: 0.92,
            crt_scanlines: 0.32,
            tone_mapper: ToneMapperKind::Filmic,
            color_grading: ColorGradingSettings::default(),
            auto_exposure: false,
            render_scale: 1.0,
        }
    }
}

fn default_one() -> f32 { 1.0 }
fn default_ao() -> f32 { 0.65 }
fn default_fog() -> f32 { 0.008 }
