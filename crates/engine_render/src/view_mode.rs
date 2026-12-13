//! Viewport visualization modes and video settings for the shared renderer.

use crate::color_grading::{ColorGradingSettings, PhysicalCameraSettings, ToneMapperKind};
use crate::gi::GiQuality;
use crate::graphics_profiles::{AbComparisonState, GraphicsProfileConfig, GraphicsProfileKind};
use engine_core::settings::{EngineSettings, VideoEffects};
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
    IndirectDiffuse = 13,
    IndirectSpecular = 14,
    ShadowVisibility = 15,
    EmissiveOnly = 16,
    VolumetricLighting = 17,
    HdrLuminance = 18,
    FalseColor = 19,
    SsrConfidence = 20,
    DirectDiffuse = 21,
    DirectSpecular = 22,
    TransmissionOnly = 23,
    SubsurfaceOnly = 24,
    EnvironmentOnly = 25,
    ProbeIrradiance = 26,
    ProbeDistance = 27,
    ProbeClassification = 28,
    ProbeRelocation = 29,
    ProbeAgeConfidence = 30,
    GiClipmaps = 31,
    GiInvalidation = 32,
    RadianceCache = 33,
    RestirReservoirWeight = 34,
    RestirReservoirAge = 35,
    RestirSelectedLight = 36,
    ClusterOccupancy = 37,
    ClusterTileOverflow = 38,
    DenoiserVariance = 39,
    DenoiserHistoryLength = 40,
    LightLeakingDiagnostic = 41,
}

impl ViewportMode {
    pub const ALL: [ViewportMode; 42] = [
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
        ViewportMode::IndirectDiffuse,
        ViewportMode::IndirectSpecular,
        ViewportMode::ShadowVisibility,
        ViewportMode::EmissiveOnly,
        ViewportMode::VolumetricLighting,
        ViewportMode::HdrLuminance,
        ViewportMode::FalseColor,
        ViewportMode::SsrConfidence,
        ViewportMode::DirectDiffuse,
        ViewportMode::DirectSpecular,
        ViewportMode::TransmissionOnly,
        ViewportMode::SubsurfaceOnly,
        ViewportMode::EnvironmentOnly,
        ViewportMode::ProbeIrradiance,
        ViewportMode::ProbeDistance,
        ViewportMode::ProbeClassification,
        ViewportMode::ProbeRelocation,
        ViewportMode::ProbeAgeConfidence,
        ViewportMode::GiClipmaps,
        ViewportMode::GiInvalidation,
        ViewportMode::RadianceCache,
        ViewportMode::RestirReservoirWeight,
        ViewportMode::RestirReservoirAge,
        ViewportMode::RestirSelectedLight,
        ViewportMode::ClusterOccupancy,
        ViewportMode::ClusterTileOverflow,
        ViewportMode::DenoiserVariance,
        ViewportMode::DenoiserHistoryLength,
        ViewportMode::LightLeakingDiagnostic,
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
            ViewportMode::IndirectDiffuse => "Indirect Diffuse (GI)",
            ViewportMode::IndirectSpecular => "Indirect Specular (IBL)",
            ViewportMode::ShadowVisibility => "Shadow Visibility",
            ViewportMode::EmissiveOnly => "Emissive Only",
            ViewportMode::VolumetricLighting => "Volumetric Scattering",
            ViewportMode::HdrLuminance => "HDR Luminance",
            ViewportMode::FalseColor => "False Color (Exposure EV)",
            ViewportMode::SsrConfidence => "SSR confidence (Raster diagnostic)",
            ViewportMode::DirectDiffuse => "Direct Diffuse",
            ViewportMode::DirectSpecular => "Direct Specular",
            ViewportMode::TransmissionOnly => "Transmission & Refraction",
            ViewportMode::SubsurfaceOnly => "Subsurface Contribution",
            ViewportMode::EnvironmentOnly => "Environment Lighting",
            ViewportMode::ProbeIrradiance => "GI: Probe Irradiance",
            ViewportMode::ProbeDistance => "GI: Probe Distance Moments",
            ViewportMode::ProbeClassification => "GI: Probe Classification",
            ViewportMode::ProbeRelocation => "GI: Probe Relocation",
            ViewportMode::ProbeAgeConfidence => "GI: Probe Age & Confidence",
            ViewportMode::GiClipmaps => "GI: Cascaded Clipmaps & Volumes",
            ViewportMode::GiInvalidation => "GI: Local Invalidation",
            ViewportMode::RadianceCache => "Radiance Cache",
            ViewportMode::RestirReservoirWeight => "ReSTIR: Reservoir Weight",
            ViewportMode::RestirReservoirAge => "ReSTIR: Reservoir Age & M Count",
            ViewportMode::RestirSelectedLight => "ReSTIR: Selected Light ID",
            ViewportMode::ClusterOccupancy => "Clustered: Tile Occupancy",
            ViewportMode::ClusterTileOverflow => "Clustered: Tile Overflow",
            ViewportMode::DenoiserVariance => "Denoiser: Variance & Moments",
            ViewportMode::DenoiserHistoryLength => "Denoiser: History Length & Disocclusion",
            ViewportMode::LightLeakingDiagnostic => "GI: Light Leaking Diagnostic",
        }
    }
}

pub use engine_core::settings::RasterAa;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RasterTemporalDebug {
    #[default]
    Off,
    MotionVectors,
    HistoryRejection,
}

impl RasterTemporalDebug {
    pub const ALL: [Self; 3] = [Self::Off, Self::MotionVectors, Self::HistoryRejection];

    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::MotionVectors => "Motion vectors",
            Self::HistoryRejection => "History rejection",
        }
    }
}

#[derive(Debug, Default, Clone, Copy, Serialize)]
pub struct RasterResolveStats {
    pub history_used: bool,
    pub moving_draws: u32,
    pub skinned_draws: u32,
    pub translucent_items: u32,
    pub reactive_draws: u32,
}

/// Scene lighting, viewport visualization and independent video effects.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenderSettings {
    pub view_mode: ViewportMode,
    #[serde(default)]
    pub raster_aa: RasterAa,
    #[serde(default)]
    pub raster_temporal_debug: RasterTemporalDebug,
    #[serde(default)]
    pub temporal_sharpen: f32,
    /// Screen-space vertex grid density. Zero disables vertex snapping.
    #[serde(default, alias = "ps1_vertex_snap")]
    pub vertex_snap_grid: f32,
    /// Number of quantized output levels per channel. Values below two disable quantization.
    #[serde(default, alias = "ps1_color_levels")]
    pub color_levels: f32,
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
    #[serde(default)]
    pub raster_target_fps: u32,
    #[serde(default)]
    pub raster_detail: engine_core::settings::RasterDetailSettings,
    #[serde(default)]
    pub physical_camera: PhysicalCameraSettings,
    #[serde(default)]
    pub use_physical_camera: bool,
    #[serde(skip)]
    pub ab_comparison: AbComparisonState,
    #[serde(default)]
    pub graphics_profile: GraphicsProfileKind,
    #[serde(default = "default_true")]
    pub normal_maps_enabled: bool,
    #[serde(default = "default_true")]
    pub contact_shadows_enabled: bool,
    #[serde(default = "default_true")]
    pub ssr_enabled: bool,
    #[serde(default = "default_true")]
    pub gi_enabled: bool,
    #[serde(default = "default_true")]
    pub screen_bounce: bool,
    #[serde(default)]
    pub rt_enabled: bool,
    #[serde(default = "default_true")]
    pub anti_tiling_enabled: bool,
    #[serde(default)]
    pub rtx_production_mode: crate::vulkan_renderer::rtx_production::RtxProductionMode,
    #[serde(default)]
    pub rtx_ray_budget: crate::vulkan_renderer::rtx_production::RayBudgetPreset,
    #[serde(default = "default_true")]
    pub rtx_temporal_denoise: bool,
    /// Apply height fog to production RTX surface hits in Lit mode.
    #[serde(default)]
    pub rtx_height_fog_enabled: bool,
    /// Mandato 33 WS09: Equirectangular HDRI environment rotation in degrees.
    #[serde(default)]
    pub hdri_rotation_deg: f32,
    /// Mandato 33 WS09: Equirectangular HDRI environment intensity multiplier.
    #[serde(default = "default_one")]
    pub hdri_intensity: f32,
    /// Mandato 33 WS13: Checkerboard half-resolution secondary GI/reflection ray optimization.
    #[serde(default)]
    pub rtx_half_res_gi: bool,
    /// Mandato 34 WS21: use the loaded HDRI for raster image-based lighting (SH9 diffuse + GGX specular)
    /// and as the raster background. Has no effect until an HDRI has been loaded.
    #[serde(default = "default_true")]
    pub raster_hdri_enabled: bool,
    /// Mandato 34 WS21: HDRI background (sky) intensity, independent from lighting intensity.
    #[serde(default = "default_one")]
    pub hdri_background_intensity: f32,
    /// Mandato 34 WS21: HDRI specular (reflection) contribution multiplier.
    #[serde(default = "default_one")]
    pub hdri_specular_intensity: f32,
    /// Mandato 34 WS21: HDRI diffuse irradiance contribution multiplier.
    #[serde(default = "default_one")]
    pub hdri_diffuse_intensity: f32,
    /// Mandato 35 WS06: Show 1 m editor reference grid on untextured `y = 0` ground planes.
    /// Must be disabled (`false`) during scientific Raster/RTX/PathTracer parity comparisons and showcases.
    #[serde(default = "default_true")]
    pub show_editor_floor_grid: bool,
    /// Mandato 35 WS12: Photometric calibration mode (locks EV100 neutral exposure & disables artistic bloom/vignette).
    #[serde(default)]
    pub photometric_calibration_mode: bool,
    /// Mandato 48 WS05-WS15: DragonGI production settings (clipmaps, relocation, classification, multi-volume, radiance cache).
    #[serde(default)]
    pub dragon_gi: crate::dragon_gi::DragonGiSettings,
    /// Mandato 58: DragonSky, DragonClouds & DragonWeather live GPU uniforms.
    #[serde(default)]
    pub dragon_environment: DragonSkyWeatherSettings,
}

/// Mandato 58: Live GPU parameters for DragonSky, Volumetric Clouds, Cloud Shadows,
/// Surface Wetness/Puddles/Snow, Celestial Ephemeris & Artistic Environment Styles.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct DragonSkyWeatherSettings {
    pub enabled: bool,
    pub cloud_coverage: f32,
    pub cloud_density: f32,
    pub cloud_silver_lining_g: f32,
    pub cloud_raymarch_steps: u32,
    pub cloud_shadows_enabled: bool,
    pub global_wetness: f32,
    pub global_puddles: f32,
    pub global_snow: f32,
    pub lightning_flash: f32,
    pub moon_direction: [f32; 3],
    pub lunar_phase_01: f32,
    pub sky_saturation: f32,
    pub cloud_rim_boost: f32,
    pub sunset_pink_purple: f32,
    pub stylization_01: f32,
    pub wind_xz: [f32; 2],
    pub sidereal_angle_rad: f32,
    pub milky_way_intensity: f32,
}

impl Default for DragonSkyWeatherSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            cloud_coverage: 0.48,
            cloud_density: 0.048,
            cloud_silver_lining_g: 0.74,
            cloud_raymarch_steps: 20,
            cloud_shadows_enabled: true,
            global_wetness: 0.0,
            global_puddles: 0.0,
            global_snow: 0.0,
            lightning_flash: 0.0,
            moon_direction: [0.48, 0.28, 0.83],
            lunar_phase_01: 0.5,
            sky_saturation: 1.24,
            cloud_rim_boost: 1.52,
            sunset_pink_purple: 0.52,
            stylization_01: 0.62,
            wind_xz: [10.0, 4.0],
            sidereal_angle_rad: 0.0,
            milky_way_intensity: 0.62,
        }
    }
}

impl Default for RenderSettings {
    fn default() -> Self {
        Self {
            view_mode: ViewportMode::Lit,
            raster_aa: RasterAa::Native,
            raster_temporal_debug: RasterTemporalDebug::Off,
            temporal_sharpen: 0.0,
            vertex_snap_grid: 0.0,
            color_levels: 0.0,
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
            tone_mapper: ToneMapperKind::AgX,
            color_grading: ColorGradingSettings::default(),
            auto_exposure: false,
            render_scale: 1.0,
            raster_target_fps: 0,
            raster_detail: Default::default(),
            physical_camera: PhysicalCameraSettings::default(),
            use_physical_camera: false,
            ab_comparison: AbComparisonState::default(),
            graphics_profile: GraphicsProfileKind::High,
            normal_maps_enabled: true,
            contact_shadows_enabled: true,
            ssr_enabled: true,
            gi_enabled: true,
            screen_bounce: true,
            rt_enabled: false,
            anti_tiling_enabled: true,
            rtx_production_mode: crate::vulkan_renderer::rtx_production::RtxProductionMode::Raster,
            rtx_ray_budget:
                crate::vulkan_renderer::rtx_production::RayBudgetPreset::Performance1Spp,
            rtx_temporal_denoise: true,
            rtx_height_fog_enabled: false,
            hdri_rotation_deg: 0.0,
            hdri_intensity: 1.0,
            rtx_half_res_gi: false,
            raster_hdri_enabled: true,
            hdri_background_intensity: 1.0,
            hdri_specular_intensity: 1.0,
            hdri_diffuse_intensity: 1.0,
            show_editor_floor_grid: true,
            photometric_calibration_mode: false,
            dragon_gi: crate::dragon_gi::DragonGiSettings::default(),
            dragon_environment: DragonSkyWeatherSettings::default(),
        }
    }
}

impl RenderSettings {
    pub fn effective_exposure(&self) -> f32 {
        if self.use_physical_camera {
            // Calibrate physical EV100 multiplier into our scene luminance range
            (self.physical_camera.exposure_multiplier() * 2048.0).clamp(0.15, 6.0)
        } else {
            self.exposure.clamp(0.1, 8.0)
        }
    }

    pub fn apply_graphics_profile(&mut self, kind: GraphicsProfileKind) {
        let cfg = GraphicsProfileConfig::from_kind(kind);
        self.graphics_profile = kind;
        self.render_scale = cfg.render_scale;
        self.gi_quality = match cfg.gi_quality {
            0 => GiQuality::Low,
            1 => GiQuality::Medium,
            2 => GiQuality::High,
            _ => GiQuality::Ultra,
        };
        self.gi_ao_strength = if cfg.ao_enabled { 0.75 } else { 0.0 };
        self.ssr_enabled = cfg.ssr_enabled;
        self.rt_enabled = cfg.rt_reflections || cfg.rt_shadows || cfg.rt_gi;
        self.tone_mapper = cfg.tone_mapper;
        self.color_grading = cfg.grading_preset.to_settings();
        self.bloom_intensity = cfg.bloom_intensity;
    }

    pub fn ablation_bitmask(&self) -> u32 {
        let mut mask = 0u32;
        if self.normal_maps_enabled {
            mask |= 1 << 0;
        }
        if self.contact_shadows_enabled {
            mask |= 1 << 1;
        }
        if self.raster_detail.reflections {
            mask |= 1 << 2;
        }
        if self.gi_enabled {
            mask |= 1 << 3;
        }
        if self.rt_enabled {
            mask |= 1 << 4;
        }
        if self.anti_tiling_enabled {
            mask |= 1 << 5;
        }
        if self.show_editor_floor_grid && !self.photometric_calibration_mode {
            mask |= 1 << 6;
        }
        if self.screen_bounce && self.gi_enabled { mask |= 1 << 7; }
        mask
    }
    pub fn apply_video_effects(&mut self, effects: &VideoEffects) {
        self.vertex_snap_grid = effects.vertex_snap_grid;
        self.color_levels = effects.color_levels;
        self.crt_scanlines = effects.crt_scanlines;
    }

    pub fn apply_engine_video_settings(&mut self, settings: &EngineSettings) {
        self.raster_aa = settings.raster_aa;
        self.render_scale = settings.raster_render_scale;
        self.raster_target_fps = settings.raster_target_fps;
        self.raster_detail = settings.raster_detail;
        self.temporal_sharpen = settings.temporal_sharpen.clamp(0.0, 1.0);
        self.gi_intensity = settings.gi_intensity;
        self.gi_quality = settings.gi_quality;
        self.gi_bounce_strength = settings.gi_bounce_strength;
        self.gi_ao_strength = settings.gi_ao_strength;
        self.sun_intensity = settings.sun_intensity;
        self.bloom_intensity = settings.bloom_intensity;
        self.exposure = settings.exposure;
        self.saturation = settings.saturation;
        self.vignette = settings.vignette;
        self.fog_density = settings.fog_density;
        self.rtx_height_fog_enabled = settings.rtx_height_fog_enabled;
        self.apply_video_effects(&settings.video_effects);
    }
}

fn default_one() -> f32 {
    1.0
}
fn default_ao() -> f32 {
    0.65
}
fn default_fog() -> f32 {
    0.008
}
fn default_true() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rtx_height_fog_is_opt_in_for_saved_projects() {
        let mut render = RenderSettings::default();
        for (json, enabled) in [
            (
                r#"{"fog_density":0.022,"rtx_height_fog_enabled":true}"#,
                true,
            ),
            (r#"{"fog_density":0.022}"#, false),
        ] {
            let project: EngineSettings = serde_json::from_str(json).unwrap();
            render.apply_engine_video_settings(&project);
            assert_eq!(render.fog_density, 0.022);
            assert_eq!(render.rtx_height_fog_enabled, enabled);
        }
    }
}
