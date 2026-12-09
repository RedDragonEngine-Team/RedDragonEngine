//! Mandato 21 Part III §9 — 11 Directional Art Lighting Presets (`engine_render::lighting_presets`).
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
}

impl DirectionalLightingPreset {
    pub const ALL: [Self; 11] = [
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
        }
    }

    pub fn apply_to(self, s: &mut RenderSettings) {
        match self {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_all_11_directional_lighting_presets_produce_valid_settings() {
        assert_eq!(DirectionalLightingPreset::ALL.len(), 11);
        for p in DirectionalLightingPreset::ALL {
            let mut s = RenderSettings::default();
            p.apply_to(&mut s);
            assert!(s.sun_direction.is_normalized(), "{:?} sun_dir must be normalized", p);
            assert!(s.exposure > 0.2 && s.exposure < 4.0);
        }
    }
}
