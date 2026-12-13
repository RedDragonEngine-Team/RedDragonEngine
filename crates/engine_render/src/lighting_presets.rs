//! Mandato 21 Part III §9 — Directional Art Lighting Presets (`engine_render::lighting_presets`).
//!
//! Coherently configures sun direction, intensity, color temperature, sky irradiance, GI bounce,
//! exposure, bloom, fog, tone mapper, and color grading preset. Editable live from the Editor and
//! Showcase without coupling any game-specific logic into the engine core.

use crate::color_grading::{ColorGradingPreset, ToneMapperKind};
use crate::view_mode::RenderSettings;
use glam::Vec3;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum DirectionalLightingPreset {
    MediterraneanDaylight,
    #[default]
    GoldenAfternoon,
    AnimeBlueSky,
    CinematicSunset,
    BlueHour,
    UrbanNight,
    RainyNight,
    Overcast,
    SurvivalHorrorInterior,
    WarmInterior,
    IndustrialLighting,
    AnimeDaylight,
    AnimeOvercast,
    AnimeGoldenHour,
    AnimeSunset,
    AnimeNight,
    AnimeUrbanNeon,
    AnimeRain,
    AnimeConcert,
    AnimeCombat,
    AnimeDialogue,
    AnimeCinematic,
    AnimeIndoor,
}

impl DirectionalLightingPreset {
    pub const ALL: [Self; 23] = [
        Self::MediterraneanDaylight,
        Self::GoldenAfternoon,
        Self::AnimeBlueSky,
        Self::CinematicSunset,
        Self::BlueHour,
        Self::UrbanNight,
        Self::RainyNight,
        Self::Overcast,
        Self::SurvivalHorrorInterior,
        Self::WarmInterior,
        Self::IndustrialLighting,
        Self::AnimeDaylight,
        Self::AnimeOvercast,
        Self::AnimeGoldenHour,
        Self::AnimeSunset,
        Self::AnimeNight,
        Self::AnimeUrbanNeon,
        Self::AnimeRain,
        Self::AnimeConcert,
        Self::AnimeCombat,
        Self::AnimeDialogue,
        Self::AnimeCinematic,
        Self::AnimeIndoor,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::MediterraneanDaylight => "Mediterranean Daylight",
            Self::GoldenAfternoon => "Golden Afternoon",
            Self::AnimeBlueSky => "Anime Blue Sky",
            Self::CinematicSunset => "Cinematic Sunset",
            Self::BlueHour => "Blue Hour",
            Self::UrbanNight => "Urban Night",
            Self::RainyNight => "Rainy Night",
            Self::Overcast => "Overcast",
            Self::SurvivalHorrorInterior => "Survival Horror Interior",
            Self::WarmInterior => "Warm Interior",
            Self::IndustrialLighting => "Industrial Lighting",
            Self::AnimeDaylight => "Anime Daylight",
            Self::AnimeOvercast => "Anime Overcast",
            Self::AnimeGoldenHour => "Anime Golden Hour",
            Self::AnimeSunset => "Anime Sunset",
            Self::AnimeNight => "Anime Night",
            Self::AnimeUrbanNeon => "Anime Urban Neon",
            Self::AnimeRain => "Anime Rain",
            Self::AnimeConcert => "Anime Concert",
            Self::AnimeCombat => "Anime Combat",
            Self::AnimeDialogue => "Anime Dialogue",
            Self::AnimeCinematic => "Anime Cinematic",
            Self::AnimeIndoor => "Anime Indoor",
        }
    }

    pub fn apply_to(self, s: &mut RenderSettings) {
        match self {
            Self::AnimeDaylight => {
                Self::AnimeBlueSky.apply_to(s);
                s.sun_direction = Vec3::from_array([0.44, 0.82, 0.32]).normalize();
                s.sun_color = [1.0, 0.91, 0.8];
                s.sun_intensity = 2.08;
                s.sky_color = [0.41, 0.63, 1.0];
                s.gi_intensity = 0.86;
                s.exposure = 1.0;
                s.bloom_intensity = 0.14;
                s.fog_density = 0.0012;
                s.color_grading = ColorGradingPreset::Anime.to_settings();
            }
            Self::AnimeOvercast => {
                Self::Overcast.apply_to(s);
                s.sun_direction = Vec3::from_array([-0.3, 0.91, 0.37]).normalize();
                s.sun_color = [0.84, 0.89, 1.0];
                s.sun_intensity = 1.26;
                s.sky_color = [0.56, 0.64, 0.84];
                s.gi_intensity = 0.99;
                s.exposure = 1.04;
                s.bloom_intensity = 0.08;
                s.fog_density = 0.0038;
                s.color_grading = ColorGradingPreset::FilmNeutral.to_settings();
            }
            Self::AnimeGoldenHour => {
                Self::GoldenAfternoon.apply_to(s);
                s.sun_direction = Vec3::from_array([0.84, 0.38, 0.28]).normalize();
                s.sun_color = [1.0, 0.65, 0.34];
                s.sun_intensity = 2.35;
                s.sky_color = [0.38, 0.49, 0.82];
                s.gi_intensity = 0.78;
                s.exposure = 1.05;
                s.bloom_intensity = 0.21;
                s.fog_density = 0.0026;
                s.color_grading = ColorGradingPreset::WarmSunset.to_settings();
            }
            Self::AnimeSunset => {
                Self::CinematicSunset.apply_to(s);
                s.sun_direction = Vec3::from_array([-0.85, 0.21, 0.44]).normalize();
                s.sun_color = [1.0, 0.39, 0.2];
                s.sun_intensity = 2.08;
                s.sky_color = [0.36, 0.24, 0.68];
                s.gi_intensity = 0.68;
                s.exposure = 1.03;
                s.bloom_intensity = 0.28;
                s.fog_density = 0.0032;
                s.color_grading = ColorGradingPreset::WarmSunset.to_settings();
            }
            Self::AnimeNight => {
                Self::UrbanNight.apply_to(s);
                s.sun_direction = Vec3::from_array([0.31, 0.72, -0.61]).normalize();
                s.sun_color = [0.51, 0.64, 1.0];
                s.sun_intensity = 0.46;
                s.sky_color = [0.1, 0.14, 0.34];
                s.gi_intensity = 0.38;
                s.exposure = 1.03;
                s.bloom_intensity = 0.25;
                s.fog_density = 0.0037;
                s.color_grading = ColorGradingPreset::ColdNight.to_settings();
            }
            Self::AnimeUrbanNeon => {
                Self::UrbanNight.apply_to(s);
                s.sun_direction = Vec3::from_array([-0.61, 0.62, 0.49]).normalize();
                s.sun_color = [0.74, 0.5, 1.0];
                s.sun_intensity = 0.64;
                s.sky_color = [0.15, 0.12, 0.43];
                s.gi_intensity = 0.46;
                s.exposure = 0.98;
                s.bloom_intensity = 0.41;
                s.fog_density = 0.0032;
                s.color_grading = ColorGradingPreset::Urban.to_settings();
            }
            Self::AnimeRain => {
                Self::RainyNight.apply_to(s);
                s.sun_direction = Vec3::from_array([0.38, 0.86, 0.27]).normalize();
                s.sun_color = [0.56, 0.68, 0.96];
                s.sun_intensity = 0.78;
                s.sky_color = [0.16, 0.22, 0.38];
                s.gi_intensity = 0.58;
                s.exposure = 0.99;
                s.bloom_intensity = 0.24;
                s.fog_density = 0.006;
                s.color_grading = ColorGradingPreset::ColdNight.to_settings();
            }
            Self::AnimeConcert => {
                Self::UrbanNight.apply_to(s);
                s.sun_direction = Vec3::from_array([-0.64, 0.55, 0.49]).normalize();
                s.sun_color = [0.98, 0.59, 0.9];
                s.sun_intensity = 0.98;
                s.sky_color = [0.16, 0.1, 0.38];
                s.gi_intensity = 0.49;
                s.exposure = 1.04;
                s.bloom_intensity = 0.48;
                s.fog_density = 0.0028;
                s.color_grading = ColorGradingPreset::Anime.to_settings();
            }
            Self::AnimeCombat => {
                Self::AnimeBlueSky.apply_to(s);
                s.sun_direction = Vec3::from_array([0.48, 0.57, 0.67]).normalize();
                s.sun_color = [1.0, 0.83, 0.69];
                s.sun_intensity = 2.18;
                s.sky_color = [0.36, 0.39, 0.8];
                s.gi_intensity = 0.77;
                s.exposure = 0.97;
                s.bloom_intensity = 0.18;
                s.fog_density = 0.0013;
                s.color_grading = ColorGradingPreset::Anime.to_settings();
            }
            Self::AnimeDialogue => {
                Self::GoldenAfternoon.apply_to(s);
                s.sun_direction = Vec3::from_array([-0.3, 0.58, 0.77]).normalize();
                s.sun_color = [1.0, 0.83, 0.72];
                s.sun_intensity = 1.62;
                s.sky_color = [0.5, 0.51, 0.76];
                s.gi_intensity = 0.97;
                s.exposure = 1.05;
                s.bloom_intensity = 0.12;
                s.fog_density = 0.0018;
                s.color_grading = ColorGradingPreset::FilmNeutral.to_settings();
            }
            Self::AnimeCinematic => {
                Self::BlueHour.apply_to(s);
                s.sun_direction = Vec3::from_array([0.73, 0.34, -0.6]).normalize();
                s.sun_color = [1.0, 0.59, 0.42];
                s.sun_intensity = 1.42;
                s.sky_color = [0.21, 0.25, 0.55];
                s.gi_intensity = 0.65;
                s.exposure = 1.01;
                s.bloom_intensity = 0.26;
                s.fog_density = 0.0034;
                s.color_grading = ColorGradingPreset::Cinematic.to_settings();
            }
            Self::AnimeIndoor => {
                Self::WarmInterior.apply_to(s);
                s.sun_direction = Vec3::from_array([0.28, 0.78, 0.56]).normalize();
                s.sun_color = [1.0, 0.86, 0.68];
                s.sun_intensity = 1.18;
                s.sky_color = [0.42, 0.38, 0.52];
                s.gi_intensity = 1.05;
                s.exposure = 1.08;
                s.bloom_intensity = 0.16;
                s.fog_density = 0.0015;
                s.color_grading = ColorGradingPreset::Anime.to_settings();
            }
            Self::MediterraneanDaylight => {
                s.sun_direction = Vec3::new(0.42, 0.86, 0.28).normalize();
                s.sun_color = [1.0, 0.97, 0.90];
                s.sun_intensity = 2.6;
                s.sky_color = [0.38, 0.68, 1.0];
                s.ground_bounce_color = [0.42, 0.36, 0.28];
                s.gi_intensity = 0.95;
                s.gi_bounce_strength = 1.25;
                s.exposure = 1.06;
                s.bloom_intensity = 0.20;
                s.fog_density = 0.0014;
                s.tone_mapper = ToneMapperKind::AgX;
                s.color_grading = ColorGradingPreset::Natural.to_settings();
            }
            Self::GoldenAfternoon => {
                s.sun_direction = Vec3::new(0.56, 0.62, 0.55).normalize();
                s.sun_color = [1.0, 0.90, 0.72];
                s.sun_intensity = 2.45;
                s.sky_color = [0.46, 0.72, 1.0];
                s.ground_bounce_color = [0.46, 0.34, 0.22];
                s.gi_intensity = 0.92;
                s.gi_bounce_strength = 1.35;
                s.exposure = 1.08;
                s.bloom_intensity = 0.24;
                s.fog_density = 0.0018;
                s.tone_mapper = ToneMapperKind::AgX;
                s.color_grading = ColorGradingPreset::Anime.to_settings();
            }
            Self::AnimeBlueSky => {
                s.sun_direction = Vec3::new(0.48, 0.78, 0.40).normalize();
                s.sun_color = [1.0, 0.95, 0.84];
                s.sun_intensity = 2.55;
                s.sky_color = [0.28, 0.62, 1.0];
                s.ground_bounce_color = [0.38, 0.34, 0.30];
                s.gi_intensity = 0.98;
                s.gi_bounce_strength = 1.30;
                s.exposure = 1.10;
                s.bloom_intensity = 0.22;
                s.fog_density = 0.0015;
                s.tone_mapper = ToneMapperKind::Artistic;
                s.color_grading = ColorGradingPreset::Anime.to_settings();
            }
            Self::CinematicSunset => {
                s.sun_direction = Vec3::new(0.84, 0.24, 0.48).normalize();
                s.sun_color = [1.0, 0.58, 0.30];
                s.sun_intensity = 2.1;
                s.sky_color = [0.62, 0.42, 0.56];
                s.ground_bounce_color = [0.36, 0.20, 0.14];
                s.gi_intensity = 0.78;
                s.gi_bounce_strength = 1.35;
                s.exposure = 1.12;
                s.bloom_intensity = 0.32;
                s.fog_density = 0.0032;
                s.tone_mapper = ToneMapperKind::AgX;
                s.color_grading = ColorGradingPreset::WarmSunset.to_settings();
            }
            Self::BlueHour => {
                s.sun_direction = Vec3::new(0.75, 0.12, 0.65).normalize();
                s.sun_color = [0.64, 0.76, 1.0];
                s.sun_intensity = 0.85;
                s.sky_color = [0.18, 0.32, 0.64];
                s.ground_bounce_color = [0.14, 0.16, 0.24];
                s.gi_intensity = 0.62;
                s.gi_bounce_strength = 1.10;
                s.exposure = 1.18;
                s.bloom_intensity = 0.30;
                s.fog_density = 0.0040;
                s.tone_mapper = ToneMapperKind::AgX;
                s.color_grading = ColorGradingPreset::ColdNight.to_settings();
            }
            Self::UrbanNight => {
                s.sun_direction = Vec3::new(0.35, 0.55, 0.75).normalize();
                s.sun_color = [0.82, 0.86, 0.96];
                s.sun_intensity = 0.52;
                s.sky_color = [0.14, 0.20, 0.36];
                s.ground_bounce_color = [0.16, 0.13, 0.10];
                s.gi_intensity = 0.48;
                s.gi_bounce_strength = 1.15;
                s.exposure = 1.15;
                s.bloom_intensity = 0.34;
                s.fog_density = 0.0045;
                s.tone_mapper = ToneMapperKind::AgX;
                s.color_grading = ColorGradingPreset::Urban.to_settings();
            }
            Self::RainyNight => {
                s.sun_direction = Vec3::new(0.25, 0.65, 0.72).normalize();
                s.sun_color = [0.68, 0.78, 0.94];
                s.sun_intensity = 0.36;
                s.sky_color = [0.12, 0.18, 0.30];
                s.ground_bounce_color = [0.12, 0.14, 0.18];
                s.gi_intensity = 0.44;
                s.gi_bounce_strength = 1.10;
                s.exposure = 1.22;
                s.bloom_intensity = 0.40;
                s.fog_density = 0.0068;
                s.tone_mapper = ToneMapperKind::AgX;
                s.color_grading = ColorGradingPreset::ColdNight.to_settings();
            }
            Self::Overcast => {
                s.sun_direction = Vec3::new(0.25, 0.94, 0.22).normalize();
                s.sun_color = [0.92, 0.94, 0.98];
                s.sun_intensity = 1.15;
                s.sky_color = [0.58, 0.62, 0.68];
                s.ground_bounce_color = [0.28, 0.28, 0.28];
                s.gi_intensity = 1.05;
                s.gi_bounce_strength = 1.05;
                s.exposure = 1.08;
                s.bloom_intensity = 0.16;
                s.fog_density = 0.0042;
                s.tone_mapper = ToneMapperKind::Neutral;
                s.color_grading = ColorGradingPreset::FilmNeutral.to_settings();
            }
            Self::SurvivalHorrorInterior => {
                s.sun_direction = Vec3::new(0.20, 0.90, 0.35).normalize();
                s.sun_color = [0.76, 0.80, 0.88];
                s.sun_intensity = 0.14;
                s.sky_color = [0.08, 0.10, 0.14];
                s.ground_bounce_color = [0.09, 0.08, 0.07];
                s.gi_intensity = 0.28;
                s.gi_bounce_strength = 1.20;
                s.exposure = 1.04;
                s.bloom_intensity = 0.26;
                s.fog_density = 0.0090;
                s.vignette = 0.28;
                s.tone_mapper = ToneMapperKind::AgX;
                s.color_grading = ColorGradingPreset::SurvivalHorror.to_settings();
            }
            Self::WarmInterior => {
                s.sun_direction = Vec3::new(0.60, 0.55, 0.58).normalize();
                s.sun_color = [1.0, 0.86, 0.68];
                s.sun_intensity = 0.82;
                s.sky_color = [0.42, 0.38, 0.34];
                s.ground_bounce_color = [0.34, 0.24, 0.16];
                s.gi_intensity = 0.72;
                s.gi_bounce_strength = 1.35;
                s.exposure = 1.10;
                s.bloom_intensity = 0.24;
                s.fog_density = 0.0020;
                s.tone_mapper = ToneMapperKind::AgX;
                s.color_grading = ColorGradingPreset::Cinematic.to_settings();
            }
            Self::IndustrialLighting => {
                s.sun_direction = Vec3::new(0.35, 0.88, 0.32).normalize();
                s.sun_color = [0.90, 0.95, 1.0];
                s.sun_intensity = 1.25;
                s.sky_color = [0.36, 0.42, 0.50];
                s.ground_bounce_color = [0.22, 0.22, 0.24];
                s.gi_intensity = 0.66;
                s.gi_bounce_strength = 1.15;
                s.exposure = 1.06;
                s.bloom_intensity = 0.28;
                s.fog_density = 0.0038;
                s.tone_mapper = ToneMapperKind::AcesFilmic;
                s.color_grading = ColorGradingPreset::Urban.to_settings();
            }
        }
    }

    /// Applies this directional lighting preset to both `RenderSettings` AND any active
    /// `LightKind::Directional` / `LightKind::SkyLight` entities in `world` so the world light
    /// cache in `render_frame.rs` reflects the selected preset immediately on the next frame.
    pub fn apply_to_world(self, world: &mut engine_core::world::World, s: &mut RenderSettings) {
        self.apply_to(s);
        let light_dir = -s.sun_direction.normalize_or_zero();
        let sun_rot = if light_dir.length_squared() > 1e-4 {
            glam::Quat::from_rotation_arc(Vec3::NEG_Z, light_dir)
        } else {
            glam::Quat::IDENTITY
        };
        for entity in world.entities.values_mut() {
            if let Some(ref mut light) = entity.light {
                match light.kind {
                    engine_core::world::LightKind::Directional => {
                        light.color = s.sun_color;
                        light.intensity = s.sun_intensity;
                        entity.transform.rotation = sun_rot;
                    }
                    engine_core::world::LightKind::SkyLight => {
                        light.color = s.sky_color;
                        light.intensity = s.gi_intensity;
                    }
                    _ => {}
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AtmosphereScatteringParams {
    /// Rayleigh scattering coefficient (RGB, 1/m scaled for visual clarity).
    pub rayleigh_rgb: [f32; 3],
    /// Mie scattering coefficient (haze / sun halo).
    pub mie_scattering: f32,
    /// Henyey-Greenstein Mie asymmetry `g` in `[-0.99, 0.99]`.
    pub mie_anisotropy_g: f32,
    /// Atmospheric turbidity (`1.0` = crisp mountain air, `4.0+` = dusty/humid).
    pub turbidity: f32,
    /// Aerial perspective distance blend factor.
    pub aerial_perspective_scale: f32,
    /// Volumetric height fog density falloff (1/m).
    pub height_fog_falloff: f32,
}

impl Default for AtmosphereScatteringParams {
    fn default() -> Self {
        Self {
            rayleigh_rgb: [0.22, 0.52, 1.0],
            mie_scattering: 0.0045,
            mie_anisotropy_g: 0.76,
            turbidity: 2.0,
            aerial_perspective_scale: 1.0,
            height_fog_falloff: 0.08,
        }
    }
}

/// Mandato 26 §17 canonical high-level cinematic mood presets mapped cleanly onto
/// `DirectionalLightingPreset` + `AtmosphereScatteringParams` (100% engine-generic).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CinematicMoodPreset {
    AnimeCinematic,
    AnimeStylized,
    Realistic,
    Horror,
    Day,
    Night,
    Sunset,
}

impl CinematicMoodPreset {
    pub const ALL: [Self; 7] = [
        Self::AnimeCinematic,
        Self::AnimeStylized,
        Self::Realistic,
        Self::Horror,
        Self::Day,
        Self::Night,
        Self::Sunset,
    ];

    pub fn to_directional(self) -> DirectionalLightingPreset {
        match self {
            Self::AnimeCinematic => DirectionalLightingPreset::GoldenAfternoon,
            Self::AnimeStylized => DirectionalLightingPreset::AnimeBlueSky,
            Self::Realistic => DirectionalLightingPreset::MediterraneanDaylight,
            Self::Horror => DirectionalLightingPreset::SurvivalHorrorInterior,
            Self::Day => DirectionalLightingPreset::MediterraneanDaylight,
            Self::Night => DirectionalLightingPreset::UrbanNight,
            Self::Sunset => DirectionalLightingPreset::CinematicSunset,
        }
    }

    pub fn atmosphere(self) -> AtmosphereScatteringParams {
        match self {
            Self::AnimeCinematic => AtmosphereScatteringParams {
                rayleigh_rgb: [0.24, 0.58, 1.0],
                mie_scattering: 0.006,
                mie_anisotropy_g: 0.80,
                turbidity: 2.2,
                aerial_perspective_scale: 1.15,
                height_fog_falloff: 0.06,
            },
            Self::AnimeStylized => AtmosphereScatteringParams {
                rayleigh_rgb: [0.18, 0.54, 1.0],
                mie_scattering: 0.003,
                mie_anisotropy_g: 0.72,
                turbidity: 1.5,
                aerial_perspective_scale: 0.85,
                height_fog_falloff: 0.05,
            },
            Self::Realistic | Self::Day => AtmosphereScatteringParams::default(),
            Self::Horror => AtmosphereScatteringParams {
                rayleigh_rgb: [0.12, 0.16, 0.22],
                mie_scattering: 0.018,
                mie_anisotropy_g: 0.62,
                turbidity: 4.2,
                aerial_perspective_scale: 1.6,
                height_fog_falloff: 0.14,
            },
            Self::Night => AtmosphereScatteringParams {
                rayleigh_rgb: [0.06, 0.12, 0.26],
                mie_scattering: 0.009,
                mie_anisotropy_g: 0.68,
                turbidity: 2.4,
                aerial_perspective_scale: 1.1,
                height_fog_falloff: 0.10,
            },
            Self::Sunset => AtmosphereScatteringParams {
                rayleigh_rgb: [0.42, 0.28, 0.55],
                mie_scattering: 0.014,
                mie_anisotropy_g: 0.84,
                turbidity: 3.4,
                aerial_perspective_scale: 1.35,
                height_fog_falloff: 0.07,
            },
        }
    }

    pub fn apply_to(self, s: &mut RenderSettings) -> AtmosphereScatteringParams {
        self.to_directional().apply_to(s);
        self.atmosphere()
    }
}

/// Mandato 29 §7: Continuous Day/Night Cycle & Dynamic Weather Controller
/// (Clear, Cloudy, Rain, Storm, Fog, Snow) driving sun elevation, fog density, global wetness, and lightning.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum WeatherState {
    #[default]
    Clear,
    Cloudy,
    Rain,
    Storm,
    Fog,
    Snow,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DynamicWeatherController {
    /// Time of day in hours `[0.0..24.0)` (6.0 = dawn, 12.0 = noon, 18.5 = sunset, 0.0 = midnight).
    pub time_of_day_hours: f32,
    pub time_scale_hours_per_sec: f32,
    pub weather: WeatherState,
    pub global_wetness: f32,
    pub rain_intensity: f32,
    pub snow_intensity: f32,
    pub wind_strength: f32,
    pub lightning_flash: f32,
}

impl Default for DynamicWeatherController {
    fn default() -> Self {
        Self {
            time_of_day_hours: 14.5,
            time_scale_hours_per_sec: 0.0,
            weather: WeatherState::Clear,
            global_wetness: 0.0,
            rain_intensity: 0.0,
            snow_intensity: 0.0,
            wind_strength: 0.25,
            lightning_flash: 0.0,
        }
    }
}

impl DynamicWeatherController {
    pub fn tick(&mut self, dt_s: f32, settings: &mut RenderSettings) {
        let dt = dt_s.max(0.0);
        self.time_of_day_hours =
            (self.time_of_day_hours + self.time_scale_hours_per_sec * dt).rem_euclid(24.0);

        // Smooth physical sun arc from time_of_day_hours
        let angle = ((self.time_of_day_hours - 6.0) / 12.0) * std::f32::consts::PI;
        let sun_y = angle.sin();
        let sun_x = angle.cos();
        let day_factor = sun_y.clamp(0.0, 1.0);
        let dir = Vec3::new(sun_x * 0.85, sun_y.max(0.08), 0.42).normalize();
        settings.sun_direction = dir;

        let (target_wet, target_rain, target_snow, fog_mult, sun_mult) = match self.weather {
            WeatherState::Clear => (0.0, 0.0, 0.0, 1.0, 1.0),
            WeatherState::Cloudy => (0.1, 0.0, 0.0, 1.6, 0.65),
            WeatherState::Rain => (0.85, 0.75, 0.0, 2.4, 0.42),
            WeatherState::Storm => (1.0, 1.0, 0.0, 3.2, 0.28),
            WeatherState::Fog => (0.35, 0.0, 0.0, 5.5, 0.50),
            WeatherState::Snow => (0.25, 0.0, 0.85, 2.8, 0.58),
        };
        let blend = (dt * 0.8).clamp(0.0, 1.0);
        self.global_wetness += (target_wet - self.global_wetness) * blend;
        self.rain_intensity += (target_rain - self.rain_intensity) * blend;
        self.snow_intensity += (target_snow - self.snow_intensity) * blend;
        self.lightning_flash = (self.lightning_flash - dt * 5.0).max(0.0);

        settings.sun_intensity = (0.18 + 2.4 * day_factor) * sun_mult + self.lightning_flash * 4.0;
        settings.fog_density = 0.0014 * fog_mult;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_all_directional_lighting_presets_produce_valid_settings() {
        assert_eq!(DirectionalLightingPreset::ALL.len(), 23);
        for p in DirectionalLightingPreset::ALL {
            let mut s = RenderSettings::default();
            p.apply_to(&mut s);
            assert!(
                s.sun_direction.is_normalized(),
                "{:?} sun_dir must be normalized",
                p
            );
            assert!(s.exposure > 0.2 && s.exposure < 4.0);
        }
    }

    #[test]
    fn test_all_7_cinematic_mood_presets_and_atmosphere() {
        assert_eq!(CinematicMoodPreset::ALL.len(), 7);
        for m in CinematicMoodPreset::ALL {
            let mut s = RenderSettings::default();
            let atm = m.apply_to(&mut s);
            assert!(atm.mie_anisotropy_g > -0.99 && atm.mie_anisotropy_g < 0.99);
            assert!(atm.turbidity >= 1.0);
            assert!(s.sun_direction.is_normalized());
        }
    }
}
