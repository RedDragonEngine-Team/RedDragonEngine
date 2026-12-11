//! Next-Gen Graphics Pipeline (`engine_render::nextgen_pipeline`).
//! Extends virtualized geometry (Nanite-style WPO/Tessellation/RVT/POM), dynamic GI (Lumen-style
//! HW/SW Ray Tracing + VSM + MegaLights), Atmospheric/Volumetric Director (`BP_AtmosphereAndLightingDirector`),
//! Material Parameter Collection (`MPC_Environment`), and `PDA_BiomeRenderProfile` scalability.

use crate::gi::GiQuality;
use crate::view_mode::RenderSettings;
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::f32::consts::PI;

/// Quality levels for the atmosphere and lighting director.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NextGenScalabilityProfile {
    Cinematic,
    Epic,
    High,
    Performance,
}

impl NextGenScalabilityProfile {
    pub const ALL: [Self; 4] = [Self::Cinematic, Self::Epic, Self::High, Self::Performance];

    pub fn label(self) -> &'static str {
        match self {
            Self::Cinematic => "Cinematic (Native + HW RT)",
            Self::Epic => "Epic (TSR 85% + Lumen High)",
            Self::High => "High (TSR 75% + Lumen Med)",
            Self::Performance => "Performance (TSR 62% + Fast GI)",
        }
    }

    pub fn gi_quality(self) -> GiQuality {
        match self {
            Self::Cinematic => GiQuality::Ultra,
            Self::Epic => GiQuality::High,
            Self::High => GiQuality::Medium,
            Self::Performance => GiQuality::Low,
        }
    }

    pub fn tsr_screen_percentage(self) -> f32 {
        match self {
            Self::Cinematic => 100.0,
            Self::Epic => 85.0,
            Self::High => 75.0,
            Self::Performance => 62.0,
        }
    }

    pub fn vsm_resolution(self) -> u32 {
        match self {
            Self::Cinematic => 4096,
            Self::Epic => 2048,
            Self::High => 1024,
            Self::Performance => 512,
        }
    }

    pub fn megalights_budget(self) -> usize {
        match self {
            Self::Cinematic => 64,
            Self::Epic => 32,
            Self::High => 16,
            Self::Performance => 8,
        }
    }
}

/// Virtualized Geometry & Micro-Surface configuration (Nanite Tessellation, WPO Distance Cull, RVT, POM).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VirtualizedGeometryConfig {
    pub nanite_clusters_enabled: bool,
    pub tessellation_displacement_scale: f32,
    pub wpo_disable_distance: f32,
    pub rvt_virtual_texturing: bool,
    pub triplanar_world_aligned: bool,
    pub pom_max_steps: u32,
}

impl Default for VirtualizedGeometryConfig {
    fn default() -> Self {
        Self {
            nanite_clusters_enabled: true,
            tessellation_displacement_scale: 0.15,
            wpo_disable_distance: 45.0,
            rvt_virtual_texturing: true,
            triplanar_world_aligned: true,
            pom_max_steps: 16,
        }
    }
}

/// Global Material Parameter Collection (`MPC_Environment`) driving `M_Master_PBR_NextGen` at runtime.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct MaterialParameterCollection {
    /// Dynamic rain wetness (0..1): darkens albedo, reduces roughness, adds puddle speculars.
    pub wetness: f32,
    /// Procedural upward-facing snow/frost accumulation (0..1).
    pub snow_accumulation: f32,
    /// Procedural moss/dust accumulation on weathered surfaces (0..1).
    pub moss_and_dust: f32,
    /// Curvature / AO procedural edge wear strength (0..1).
    pub edge_wear_strength: f32,
    /// Subsurface Scattering (SSS) multiplier for skin/foliage (0..2).
    pub sss_strength: f32,
    /// Global wind strength driving WPO foliage/cloth sway (0..3).
    pub wind_strength: f32,
}

impl Default for MaterialParameterCollection {
    fn default() -> Self {
        Self {
            wetness: 0.15,
            snow_accumulation: 0.0,
            moss_and_dust: 0.25,
            edge_wear_strength: 0.40,
            sss_strength: 1.0,
            wind_strength: 0.45,
        }
    }
}

impl MaterialParameterCollection {
    pub fn lerp(self, other: Self, t: f32) -> Self {
        let a = t.clamp(0.0, 1.0);
        let l = |x: f32, y: f32| x + (y - x) * a;
        Self {
            wetness: l(self.wetness, other.wetness),
            snow_accumulation: l(self.snow_accumulation, other.snow_accumulation),
            moss_and_dust: l(self.moss_and_dust, other.moss_and_dust),
            edge_wear_strength: l(self.edge_wear_strength, other.edge_wear_strength),
            sss_strength: l(self.sss_strength, other.sss_strength),
            wind_strength: l(self.wind_strength, other.wind_strength),
        }
    }
}

/// UE5 Primary Data Asset (`PDA_BiomeRenderProfile`): complete atmosphere, GI, post-process & MPC preset.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BiomeRenderProfile {
    pub name: String,
    /// Time of day in 24h format (`0.0..=24.0`, 12.0 = solar noon, 22.0 = night).
    pub time_of_day_hours: f32,
    pub cloud_coverage: f32,
    pub volumetric_fog_density: f32,
    pub gi_intensity: f32,
    pub exposure: f32,
    pub bloom_intensity: f32,
    pub saturation: f32,
    pub vignette: f32,
    pub sky_tint: [f32; 3],
    pub mpc: MaterialParameterCollection,
}

impl BiomeRenderProfile {
    pub fn preset_mansion_storm() -> Self {
        Self {
            name: "PDA_Biome_MansionStorm".into(),
            time_of_day_hours: 22.5,
            cloud_coverage: 0.85,
            volumetric_fog_density: 0.022,
            gi_intensity: 0.48,
            exposure: 0.92,
            bloom_intensity: 0.28,
            saturation: 0.78,
            vignette: 0.42,
            sky_tint: [0.16, 0.22, 0.36],
            mpc: MaterialParameterCollection {
                wetness: 0.85,
                snow_accumulation: 0.0,
                moss_and_dust: 0.55,
                edge_wear_strength: 0.65,
                sss_strength: 0.9,
                wind_strength: 1.6,
            },
        }
    }

    pub fn preset_mediterranean_noon() -> Self {
        Self {
            name: "PDA_Biome_MediterraneanNoon".into(),
            time_of_day_hours: 13.5,
            cloud_coverage: 0.22,
            volumetric_fog_density: 0.004,
            gi_intensity: 0.88,
            exposure: 1.08,
            bloom_intensity: 0.22,
            saturation: 1.12,
            vignette: 0.14,
            sky_tint: [0.38, 0.62, 0.95],
            mpc: MaterialParameterCollection {
                wetness: 0.05,
                snow_accumulation: 0.0,
                moss_and_dust: 0.20,
                edge_wear_strength: 0.35,
                sss_strength: 1.15,
                wind_strength: 0.35,
            },
        }
    }

    pub fn preset_alpine_snow() -> Self {
        Self {
            name: "PDA_Biome_AlpineSnow".into(),
            time_of_day_hours: 10.0,
            cloud_coverage: 0.50,
            volumetric_fog_density: 0.014,
            gi_intensity: 0.95,
            exposure: 0.96,
            bloom_intensity: 0.34,
            saturation: 0.90,
            vignette: 0.20,
            sky_tint: [0.58, 0.74, 0.96],
            mpc: MaterialParameterCollection {
                wetness: 0.20,
                snow_accumulation: 0.92,
                moss_and_dust: 0.10,
                edge_wear_strength: 0.50,
                sss_strength: 1.25,
                wind_strength: 1.25,
            },
        }
    }

    pub fn preset_cyber_rain_noir() -> Self {
        Self {
            name: "PDA_Biome_CyberRainNoir".into(),
            time_of_day_hours: 23.5,
            cloud_coverage: 0.95,
            volumetric_fog_density: 0.028,
            gi_intensity: 0.65,
            exposure: 1.02,
            bloom_intensity: 0.62,
            saturation: 1.24,
            vignette: 0.36,
            sky_tint: [0.14, 0.24, 0.48],
            mpc: MaterialParameterCollection {
                wetness: 0.98,
                snow_accumulation: 0.0,
                moss_and_dust: 0.15,
                edge_wear_strength: 0.55,
                sss_strength: 1.0,
                wind_strength: 1.1,
            },
        }
    }

    /// Cave/Canyon Mood 1: Mezzogiorno Zenitale (overhead skylight shaft + warm ochre rock bounce vs cool shadow cavities).
    pub fn preset_cave_zenith_noon() -> Self {
        Self {
            name: "PDA_Mood_CaveZenithNoon".into(),
            time_of_day_hours: 12.2,
            cloud_coverage: 0.12,
            volumetric_fog_density: 0.015,
            gi_intensity: 0.86,
            exposure: 0.98,
            bloom_intensity: 0.26,
            saturation: 1.04,
            vignette: 0.28,
            sky_tint: [0.36, 0.54, 0.84],
            mpc: MaterialParameterCollection {
                wetness: 0.28,
                snow_accumulation: 0.0,
                moss_and_dust: 0.45,
                edge_wear_strength: 0.68,
                sss_strength: 0.85,
                wind_strength: 0.15,
            },
        }
    }

    /// Cave/Canyon Mood 2: Pomeriggio Caldo (grazing golden-hour sunlight carving rock micro-relief).
    pub fn preset_cave_warm_afternoon() -> Self {
        Self {
            name: "PDA_Mood_CaveWarmAfternoon".into(),
            time_of_day_hours: 16.2,
            cloud_coverage: 0.18,
            volumetric_fog_density: 0.018,
            gi_intensity: 0.78,
            exposure: 0.95,
            bloom_intensity: 0.30,
            saturation: 1.12,
            vignette: 0.32,
            sky_tint: [0.52, 0.42, 0.38],
            mpc: MaterialParameterCollection {
                wetness: 0.22,
                snow_accumulation: 0.0,
                moss_and_dust: 0.48,
                edge_wear_strength: 0.70,
                sss_strength: 0.90,
                wind_strength: 0.20,
            },
        }
    }

    /// Cave/Canyon Mood 3: Nuvoloso / Diffuso (soft overcast skylight, low contrast, gentle volumetric haze).
    pub fn preset_cave_overcast() -> Self {
        Self {
            name: "PDA_Mood_CaveOvercast".into(),
            time_of_day_hours: 13.0,
            cloud_coverage: 0.85,
            volumetric_fog_density: 0.020,
            gi_intensity: 0.68,
            exposure: 1.04,
            bloom_intensity: 0.18,
            saturation: 0.88,
            vignette: 0.24,
            sky_tint: [0.44, 0.50, 0.58],
            mpc: MaterialParameterCollection {
                wetness: 0.52,
                snow_accumulation: 0.0,
                moss_and_dust: 0.50,
                edge_wear_strength: 0.62,
                sss_strength: 0.80,
                wind_strength: 0.25,
            },
        }
    }

    /// Cave/Canyon Mood 4: Crepuscolo (deep cool indigo zenith opening contrasting against shadowed rock walls).
    pub fn preset_cave_twilight() -> Self {
        Self {
            name: "PDA_Mood_CaveTwilight".into(),
            time_of_day_hours: 19.4,
            cloud_coverage: 0.35,
            volumetric_fog_density: 0.022,
            gi_intensity: 0.52,
            exposure: 0.90,
            bloom_intensity: 0.24,
            saturation: 0.92,
            vignette: 0.40,
            sky_tint: [0.18, 0.26, 0.52],
            mpc: MaterialParameterCollection {
                wetness: 0.35,
                snow_accumulation: 0.0,
                moss_and_dust: 0.42,
                edge_wear_strength: 0.65,
                sss_strength: 0.80,
                wind_strength: 0.12,
            },
        }
    }

    pub fn lerp(&self, other: &Self, t: f32) -> Self {
        let a = t.clamp(0.0, 1.0);
        let l = |x: f32, y: f32| x + (y - x) * a;
        Self {
            name: if a < 0.5 {
                self.name.clone()
            } else {
                other.name.clone()
            },
            time_of_day_hours: l(self.time_of_day_hours, other.time_of_day_hours),
            cloud_coverage: l(self.cloud_coverage, other.cloud_coverage),
            volumetric_fog_density: l(self.volumetric_fog_density, other.volumetric_fog_density),
            gi_intensity: l(self.gi_intensity, other.gi_intensity),
            exposure: l(self.exposure, other.exposure),
            bloom_intensity: l(self.bloom_intensity, other.bloom_intensity),
            saturation: l(self.saturation, other.saturation),
            vignette: l(self.vignette, other.vignette),
            sky_tint: [
                l(self.sky_tint[0], other.sky_tint[0]),
                l(self.sky_tint[1], other.sky_tint[1]),
                l(self.sky_tint[2], other.sky_tint[2]),
            ],
            mpc: self.mpc.lerp(other.mpc, a),
        }
    }
}

/// `BP_AtmosphereAndLightingDirector` + `BPI_VisualEnvironment`:
/// interpolates biomes, physically computes sun direction/color from Time-of-Day, and drives Vulkan `RenderSettings`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AtmosphereAndLightingDirector {
    pub scalability: NextGenScalabilityProfile,
    pub geometry: VirtualizedGeometryConfig,
    pub hw_raytracing_enabled: bool,
    pub current: BiomeRenderProfile,
    target: Option<(BiomeRenderProfile, f32, f32)>, // (target_profile, elapsed, duration)
}

impl Default for AtmosphereAndLightingDirector {
    fn default() -> Self {
        Self {
            scalability: NextGenScalabilityProfile::Epic,
            geometry: VirtualizedGeometryConfig::default(),
            hw_raytracing_enabled: true,
            current: BiomeRenderProfile::preset_mediterranean_noon(),
            target: None,
        }
    }
}

impl AtmosphereAndLightingDirector {
    /// Smoothly blends from the current biome profile to `profile` over `duration_s` seconds (zero frame hitch!).
    pub fn transition_to_profile(&mut self, profile: BiomeRenderProfile, duration_s: f32) {
        if duration_s <= 0.01 {
            self.current = profile;
            self.target = None;
        } else {
            self.target = Some((profile, 0.0, duration_s));
        }
    }

    pub fn tick(&mut self, dt: f32) {
        if let Some((tgt, mut elapsed, dur)) = self.target.take() {
            elapsed += dt;
            let alpha = (elapsed / dur.max(0.01)).clamp(0.0, 1.0);
            self.current = self.current.lerp(&tgt, alpha);
            if alpha < 1.0 {
                self.target = Some((tgt, elapsed, dur));
            }
        }
    }

    /// Computes physically plausible directional sun vector & intensity from `time_of_day_hours`.
    pub fn compute_sun_light(&self) -> (Vec3, [f32; 3], f32) {
        let h = self.current.time_of_day_hours.rem_euclid(24.0);
        // 6:00 sunrise (0 rad), 12:00 zenith (PI/2), 18:00 sunset (PI)
        let angle = ((h - 6.0) / 12.0) * PI;
        let elev = angle.sin();
        let azim = angle.cos();
        let dir = Vec3::new(azim * 0.85, elev.abs().max(0.18), 0.42).normalize();
        let cloud_atten = 1.0 - self.current.cloud_coverage * 0.55;

        if elev > 0.05 {
            // Day / Golden Hour sun
            let warmth = (1.0 - elev).clamp(0.0, 1.0);
            let col = [1.0, 0.96 - warmth * 0.28, 0.90 - warmth * 0.52];
            let intensity = (0.8 + elev * 2.4) * cloud_atten;
            (dir, col, intensity)
        } else {
            // Night moonlight
            (dir, [0.56, 0.68, 0.95], 0.65 * cloud_atten)
        }
    }

    /// Pushes the entire director state straight into the live Vulkan 1.3 `RenderSettings`.
    pub fn apply_to_render_settings(&self, s: &mut RenderSettings) {
        let (sun_dir, sun_col, sun_int) = self.compute_sun_light();
        s.gi_quality = self.scalability.gi_quality();
        s.sun_direction = sun_dir;
        s.sun_color = sun_col;
        s.sun_intensity = sun_int;
        s.sky_color = self.current.sky_tint;
        s.gi_intensity = self.current.gi_intensity;
        s.fog_density = self.current.volumetric_fog_density;
        s.exposure = self.current.exposure;
        s.bloom_intensity = self.current.bloom_intensity;
        s.saturation = self.current.saturation;
        s.vignette = self.current.vignette;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_nextgen_pipeline_biome_interpolation_time_of_day_and_scalability() {
        let mut director = AtmosphereAndLightingDirector::default();
        assert_eq!(director.scalability.vsm_resolution(), 2048);
        assert_eq!(director.scalability.tsr_screen_percentage(), 85.0);

        // Smooth transition from Mediterranean Noon -> Mansion Storm
        director.transition_to_profile(BiomeRenderProfile::preset_mansion_storm(), 1.0);
        director.tick(0.5);
        assert!(director.current.mpc.wetness > 0.35 && director.current.mpc.wetness < 0.75);
        director.tick(0.6);
        assert!((director.current.mpc.wetness - 0.85).abs() < 1e-3);

        // Apply to Vulkan RenderSettings
        let mut rs = RenderSettings::default();
        director.apply_to_render_settings(&mut rs);
        assert_eq!(rs.gi_quality, GiQuality::High);
        assert!((rs.fog_density - 0.022).abs() < 1e-4);
        assert!(
            rs.sun_color[2] > rs.sun_color[0],
            "Night moonlight should be cool blue"
        );
    }
}
