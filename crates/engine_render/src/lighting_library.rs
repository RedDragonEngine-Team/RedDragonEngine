//! Mandato 22.01 Final — Fase K/L/M/N (DragonLighting Library):
//! - 24 Physically-Based Light Presets (§67)
//! - 12 Lighting Environment Presets (§68)
//! - 8 Genre Lighting Profiles (§58) & Character Light Rig (§57)
//! - Interpolable Lighting Scenarios (§66)
//! - DragonFX Particle Light Clustering (§59–§60) & DragonFluid Fire/Smoke Lighting (§61)

use crate::color_grading::{ColorGradingPreset, ToneMapperKind};
use crate::ibl::HdriEnvironmentId;
use crate::view_mode::RenderSettings;
use engine_core::world::{LightComponent, LightPhotometricUnit};
use glam::Vec3;
use serde::{Deserialize, Serialize};

/// 24 distinct, reusable, physically-calibrated Light Presets (§67).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LightPresetKind {
    Candle,
    Torch,
    HouseholdBulb,
    DeskLamp,
    LedCeilingPanel,
    RectLedPanel,
    FluorescentTube,
    NeonTube,
    StreetLamp,
    CarHeadlight,
    StageSpotlight,
    Projector,
    IndustrialHighBay,
    EmergencyLight,
    Moonlight,
    MiddaySun,
    AfternoonSun,
    SunsetSun,
    Fire,
    MagicOrb,
    AnimeEnergyBurst,
    StudioSoftbox,
    StudioFillLight,
    StudioRimLight,
}

impl LightPresetKind {
    pub const ALL: [Self; 24] = [
        Self::Candle,
        Self::Torch,
        Self::HouseholdBulb,
        Self::DeskLamp,
        Self::LedCeilingPanel,
        Self::RectLedPanel,
        Self::FluorescentTube,
        Self::NeonTube,
        Self::StreetLamp,
        Self::CarHeadlight,
        Self::StageSpotlight,
        Self::Projector,
        Self::IndustrialHighBay,
        Self::EmergencyLight,
        Self::Moonlight,
        Self::MiddaySun,
        Self::AfternoonSun,
        Self::SunsetSun,
        Self::Fire,
        Self::MagicOrb,
        Self::AnimeEnergyBurst,
        Self::StudioSoftbox,
        Self::StudioFillLight,
        Self::StudioRimLight,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Candle => "Candela (1900K · 12 lm)",
            Self::Torch => "Torcia (2200K · 450 lm)",
            Self::HouseholdBulb => "Lampadina Domestica (2700K · 800 lm)",
            Self::DeskLamp => "Lampada Scrivania (3000K · 550 lm)",
            Self::LedCeilingPanel => "Plafoniera LED (4000K · 3600 lm)",
            Self::RectLedPanel => "Pannello LED Rettangolare (5000K · 4200 lm)",
            Self::FluorescentTube => "Tubo Fluorescente (4200K · 2800 lm)",
            Self::NeonTube => "Neon Urbano (Artistico · 1800 lm)",
            Self::StreetLamp => "Lampione Stradale (2800K · 3400 lm)",
            Self::CarHeadlight => "Faro Auto (5800K · 3200 lm)",
            Self::StageSpotlight => "Faretto Teatrale (3400K · 14000 lm)",
            Self::Projector => "Proiettore (6500K · 8000 lm)",
            Self::IndustrialHighBay => "Luce Industriale High-Bay (5000K · 16000 lm)",
            Self::EmergencyLight => "Luce d'Emergenza (Rosso · 900 lm)",
            Self::Moonlight => "Luce Lunare (8200K · 8500 Lux art.)",
            Self::MiddaySun => "Sole Mezzogiorno (5600K · 100000 Lux)",
            Self::AfternoonSun => "Sole Pomeridiano (4900K · 60000 Lux)",
            Self::SunsetSun => "Sole al Tramonto (3000K · 22000 Lux)",
            Self::Fire => "Fuoco / Falò (1850K · 1400 lm)",
            Self::MagicOrb => "Luce Magica (Artistico · 2400 lm)",
            Self::AnimeEnergyBurst => "Energia Anime (Artistico · 4800 lm)",
            Self::StudioSoftbox => "Studio Softbox (5500K · 4500 lm)",
            Self::StudioFillLight => "Studio Fill Light (5600K · 1800 lm)",
            Self::StudioRimLight => "Studio Rim Light (6800K · 3200 lm)",
        }
    }

    pub fn to_light_component(self) -> LightComponent {
        match self {
            Self::Candle => LightComponent::point([1.0; 3], 12.0, 4.5)
                .with_physical(LightPhotometricUnit::Lumen, 12.0)
                .with_temperature(1900.0)
                .with_source_radius(0.03),
            Self::Torch => LightComponent::point([1.0; 3], 450.0, 9.0)
                .with_physical(LightPhotometricUnit::Lumen, 450.0)
                .with_temperature(2200.0)
                .with_source_radius(0.08),
            Self::HouseholdBulb => LightComponent::sphere([1.0; 3], 800.0, 12.0, 0.06)
                .with_physical(LightPhotometricUnit::Lumen, 800.0)
                .with_temperature(2700.0),
            Self::DeskLamp => LightComponent::spot([1.0; 3], 550.0, 8.0, 22.0, 44.0)
                .with_physical(LightPhotometricUnit::Lumen, 550.0)
                .with_temperature(3000.0)
                .with_source_radius(0.06),
            Self::LedCeilingPanel => LightComponent::rect([1.0; 3], 3600.0, 16.0, 1.2, 1.2)
                .with_physical(LightPhotometricUnit::Lumen, 3600.0)
                .with_temperature(4000.0)
                .with_source_radius(0.30),
            Self::RectLedPanel => LightComponent::rect([1.0; 3], 4200.0, 18.0, 2.0, 0.8)
                .with_physical(LightPhotometricUnit::Lumen, 4200.0)
                .with_temperature(5000.0)
                .with_source_radius(0.25),
            Self::FluorescentTube => LightComponent::tube([1.0; 3], 2800.0, 14.0, 1.4, 0.04)
                .with_physical(LightPhotometricUnit::Lumen, 2800.0)
                .with_temperature(4200.0),
            Self::NeonTube => LightComponent::tube([1.0, 0.18, 0.72], 1800.0, 12.0, 1.6, 0.04)
                .with_physical(LightPhotometricUnit::Lumen, 1800.0),
            Self::StreetLamp => LightComponent::point([1.0; 3], 3400.0, 16.0)
                .with_physical(LightPhotometricUnit::Lumen, 3400.0)
                .with_temperature(2800.0)
                .with_source_radius(0.14),
            Self::CarHeadlight => LightComponent::spot([1.0; 3], 3200.0, 38.0, 12.0, 28.0)
                .with_physical(LightPhotometricUnit::Lumen, 3200.0)
                .with_temperature(5800.0)
                .with_source_radius(0.08),
            Self::StageSpotlight => LightComponent::spot([1.0; 3], 14000.0, 32.0, 10.0, 22.0)
                .with_physical(LightPhotometricUnit::Lumen, 14000.0)
                .with_temperature(3400.0)
                .with_source_radius(0.12),
            Self::Projector => LightComponent::spot([1.0; 3], 8000.0, 28.0, 18.0, 24.0)
                .with_physical(LightPhotometricUnit::Lumen, 8000.0)
                .with_temperature(6500.0)
                .with_source_radius(0.08),
            Self::IndustrialHighBay => LightComponent::disk([1.0; 3], 16000.0, 28.0, 0.35)
                .with_physical(LightPhotometricUnit::Lumen, 16000.0)
                .with_temperature(5000.0),
            Self::EmergencyLight => LightComponent::point([1.0, 0.08, 0.05], 900.0, 12.0)
                .with_physical(LightPhotometricUnit::Lumen, 900.0)
                .with_source_radius(0.07),
            Self::Moonlight => LightComponent::directional()
                .with_physical(LightPhotometricUnit::Lux, 8500.0)
                .with_temperature(8200.0),
            Self::MiddaySun => LightComponent::directional()
                .with_physical(LightPhotometricUnit::Lux, 100_000.0)
                .with_temperature(5600.0),
            Self::AfternoonSun => LightComponent::directional()
                .with_physical(LightPhotometricUnit::Lux, 60_000.0)
                .with_temperature(4900.0),
            Self::SunsetSun => LightComponent::directional()
                .with_physical(LightPhotometricUnit::Lux, 22_000.0)
                .with_temperature(3000.0),
            Self::Fire => LightComponent::sphere([1.0; 3], 1400.0, 12.0, 0.18)
                .with_physical(LightPhotometricUnit::Lumen, 1400.0)
                .with_temperature(1850.0),
            Self::MagicOrb => LightComponent::sphere([0.45, 0.32, 1.0], 2400.0, 14.0, 0.20)
                .with_physical(LightPhotometricUnit::Lumen, 2400.0),
            Self::AnimeEnergyBurst => LightComponent::sphere([0.18, 0.78, 1.0], 4800.0, 18.0, 0.25)
                .with_physical(LightPhotometricUnit::Lumen, 4800.0),
            Self::StudioSoftbox => LightComponent::rect([1.0; 3], 4500.0, 18.0, 1.8, 1.2)
                .with_physical(LightPhotometricUnit::Lumen, 4500.0)
                .with_temperature(5500.0)
                .with_source_radius(0.35),
            Self::StudioFillLight => LightComponent::rect([1.0; 3], 1800.0, 16.0, 2.2, 1.4)
                .with_physical(LightPhotometricUnit::Lumen, 1800.0)
                .with_temperature(5600.0)
                .with_source_radius(0.40),
            Self::StudioRimLight => LightComponent::spot([1.0; 3], 3200.0, 16.0, 14.0, 30.0)
                .with_physical(LightPhotometricUnit::Lumen, 3200.0)
                .with_temperature(6800.0)
                .with_source_radius(0.10),
        }
    }
}

/// 12 Lighting Environment Presets configuring sun, sky, HDRI, GI, volumetrics & exposure (§68).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LightingEnvironmentPreset {
    NeutralPbrStudio,
    MediterraneanMidday,
    MediterraneanAfternoon,
    MediterraneanGoldenHour,
    CinematicAnimeDay,
    CinematicAnimeSunset,
    OvercastSoftLighting,
    RealisticNight,
    Moonlight,
    RealisticInterior,
    SurvivalHorrorInterior,
    IndustrialCinematic,
}

impl LightingEnvironmentPreset {
    pub const ALL: [Self; 12] = [
        Self::NeutralPbrStudio,
        Self::MediterraneanMidday,
        Self::MediterraneanAfternoon,
        Self::MediterraneanGoldenHour,
        Self::CinematicAnimeDay,
        Self::CinematicAnimeSunset,
        Self::OvercastSoftLighting,
        Self::RealisticNight,
        Self::Moonlight,
        Self::RealisticInterior,
        Self::SurvivalHorrorInterior,
        Self::IndustrialCinematic,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::NeutralPbrStudio => "1. Neutral PBR Studio",
            Self::MediterraneanMidday => "2. Mediterranean Midday",
            Self::MediterraneanAfternoon => "3. Mediterranean Afternoon",
            Self::MediterraneanGoldenHour => "4. Mediterranean Golden Hour",
            Self::CinematicAnimeDay => "5. Cinematic Anime Day",
            Self::CinematicAnimeSunset => "6. Cinematic Anime Sunset",
            Self::OvercastSoftLighting => "7. Overcast Soft Lighting",
            Self::RealisticNight => "8. Realistic Night",
            Self::Moonlight => "9. Moonlight",
            Self::RealisticInterior => "10. Realistic Interior",
            Self::SurvivalHorrorInterior => "11. Survival Horror Interior",
            Self::IndustrialCinematic => "12. Industrial Cinematic",
        }
    }

    pub fn hdri(self) -> HdriEnvironmentId {
        match self {
            Self::NeutralPbrStudio => HdriEnvironmentId::NeutralStudio,
            Self::MediterraneanMidday | Self::MediterraneanAfternoon | Self::CinematicAnimeDay => {
                HdriEnvironmentId::MediterraneanDaylight
            }
            Self::MediterraneanGoldenHour | Self::CinematicAnimeSunset => {
                HdriEnvironmentId::GoldenHour
            }
            Self::OvercastSoftLighting => HdriEnvironmentId::Overcast,
            Self::RealisticNight | Self::Moonlight => HdriEnvironmentId::Night,
            Self::RealisticInterior | Self::SurvivalHorrorInterior => {
                HdriEnvironmentId::InteriorStudio
            }
            Self::IndustrialCinematic => HdriEnvironmentId::IndustrialInterior,
        }
    }

    pub fn apply_to(self, s: &mut RenderSettings) {
        match self {
            Self::NeutralPbrStudio => {
                s.sun_direction = Vec3::new(0.45, 0.80, 0.38).normalize();
                s.sun_color = [1.0, 0.99, 0.98];
                s.sun_intensity = 1.8;
                s.sky_color = [0.55, 0.56, 0.58];
                s.ground_bounce_color = [0.22, 0.22, 0.22];
                s.gi_intensity = 0.85;
                s.fog_density = 0.0;
                s.exposure = 1.0;
                s.tone_mapper = ToneMapperKind::Neutral;
                s.color_grading = ColorGradingPreset::FilmNeutral.to_settings();
            }
            Self::MediterraneanMidday => {
                s.sun_direction = Vec3::new(0.32, 0.90, 0.28).normalize();
                s.sun_color = [1.0, 0.97, 0.91];
                s.sun_intensity = 3.6;
                s.sky_color = [0.34, 0.66, 1.0];
                s.ground_bounce_color = [0.42, 0.36, 0.28];
                s.gi_intensity = 0.95;
                s.fog_density = 0.0014;
                s.exposure = 0.95;
                s.tone_mapper = ToneMapperKind::AgX;
                s.color_grading = ColorGradingPreset::Natural.to_settings();
            }
            Self::MediterraneanAfternoon => {
                s.sun_direction = Vec3::new(0.56, 0.64, 0.52).normalize();
                s.sun_color = [1.0, 0.92, 0.78];
                s.sun_intensity = 2.6;
                s.sky_color = [0.42, 0.70, 1.0];
                s.ground_bounce_color = [0.44, 0.34, 0.24];
                s.gi_intensity = 0.92;
                s.fog_density = 0.0020;
                s.exposure = 1.02;
                s.tone_mapper = ToneMapperKind::AgX;
                s.color_grading = ColorGradingPreset::Natural.to_settings();
            }
            Self::MediterraneanGoldenHour => {
                s.sun_direction = Vec3::new(0.84, 0.22, 0.49).normalize();
                s.sun_color = [1.0, 0.64, 0.34];
                s.sun_intensity = 2.2;
                s.sky_color = [0.58, 0.42, 0.56];
                s.ground_bounce_color = [0.34, 0.20, 0.14];
                s.gi_intensity = 0.78;
                s.fog_density = 0.0042;
                s.exposure = 1.08;
                s.tone_mapper = ToneMapperKind::AgX;
                s.color_grading = ColorGradingPreset::WarmSunset.to_settings();
            }
            Self::CinematicAnimeDay => {
                s.sun_direction = Vec3::new(0.48, 0.78, 0.40).normalize();
                s.sun_color = [1.0, 0.95, 0.85];
                s.sun_intensity = 2.8;
                s.sky_color = [0.28, 0.64, 1.0];
                s.ground_bounce_color = [0.38, 0.34, 0.28];
                s.gi_intensity = 0.98;
                s.fog_density = 0.0018;
                s.exposure = 1.05;
                s.tone_mapper = ToneMapperKind::Artistic;
                s.color_grading = ColorGradingPreset::Anime.to_settings();
            }
            Self::CinematicAnimeSunset => {
                s.sun_direction = Vec3::new(0.82, 0.26, 0.50).normalize();
                s.sun_color = [1.0, 0.56, 0.28];
                s.sun_intensity = 2.4;
                s.sky_color = [0.68, 0.38, 0.58];
                s.ground_bounce_color = [0.36, 0.18, 0.16];
                s.gi_intensity = 0.82;
                s.fog_density = 0.0038;
                s.exposure = 1.10;
                s.tone_mapper = ToneMapperKind::Artistic;
                s.color_grading = ColorGradingPreset::Anime.to_settings();
            }
            Self::OvercastSoftLighting => {
                s.sun_direction = Vec3::new(0.22, 0.95, 0.20).normalize();
                s.sun_color = [0.92, 0.94, 0.98];
                s.sun_intensity = 1.15;
                s.sky_color = [0.58, 0.62, 0.68];
                s.ground_bounce_color = [0.26, 0.26, 0.27];
                s.gi_intensity = 1.05;
                s.fog_density = 0.0055;
                s.exposure = 1.05;
                s.tone_mapper = ToneMapperKind::Neutral;
                s.color_grading = ColorGradingPreset::FilmNeutral.to_settings();
            }
            Self::RealisticNight => {
                s.sun_direction = Vec3::new(0.35, 0.55, 0.75).normalize();
                s.sun_color = [0.65, 0.76, 0.96];
                s.sun_intensity = 0.28;
                s.sky_color = [0.06, 0.10, 0.20];
                s.ground_bounce_color = [0.06, 0.06, 0.08];
                s.gi_intensity = 0.36;
                s.fog_density = 0.0055;
                s.exposure = 1.18;
                s.tone_mapper = ToneMapperKind::AgX;
                s.color_grading = ColorGradingPreset::ColdNight.to_settings();
            }
            Self::Moonlight => {
                s.sun_direction = Vec3::new(-0.42, 0.68, 0.60).normalize();
                s.sun_color = [0.72, 0.82, 1.0];
                s.sun_intensity = 0.48;
                s.sky_color = [0.10, 0.16, 0.32];
                s.ground_bounce_color = [0.08, 0.10, 0.14];
                s.gi_intensity = 0.44;
                s.fog_density = 0.0048;
                s.exposure = 1.15;
                s.tone_mapper = ToneMapperKind::AgX;
                s.color_grading = ColorGradingPreset::ColdNight.to_settings();
            }
            Self::RealisticInterior => {
                s.sun_direction = Vec3::new(0.40, 0.70, 0.58).normalize();
                s.sun_color = [1.0, 0.94, 0.84];
                s.sun_intensity = 0.35;
                s.sky_color = [0.24, 0.22, 0.20];
                s.ground_bounce_color = [0.16, 0.14, 0.12];
                s.gi_intensity = 0.62;
                s.fog_density = 0.0012;
                s.exposure = 1.05;
                s.tone_mapper = ToneMapperKind::AgX;
                s.color_grading = ColorGradingPreset::Natural.to_settings();
            }
            Self::SurvivalHorrorInterior => {
                s.sun_direction = Vec3::new(0.20, 0.90, 0.35).normalize();
                s.sun_color = [0.72, 0.78, 0.88];
                s.sun_intensity = 0.08;
                s.sky_color = [0.04, 0.05, 0.08];
                s.ground_bounce_color = [0.04, 0.04, 0.04];
                s.gi_intensity = 0.22;
                s.fog_density = 0.014;
                s.exposure = 1.02;
                s.tone_mapper = ToneMapperKind::AgX;
                s.color_grading = ColorGradingPreset::SurvivalHorror.to_settings();
            }
            Self::IndustrialCinematic => {
                s.sun_direction = Vec3::new(0.65, 0.55, 0.52).normalize();
                s.sun_color = [0.92, 0.96, 1.0];
                s.sun_intensity = 1.35;
                s.sky_color = [0.22, 0.26, 0.32];
                s.ground_bounce_color = [0.14, 0.13, 0.12];
                s.gi_intensity = 0.58;
                s.fog_density = 0.0085;
                s.exposure = 1.06;
                s.tone_mapper = ToneMapperKind::AgX;
                s.color_grading = ColorGradingPreset::Cinematic.to_settings();
            }
        }
    }
}

/// 8 Genre Lighting Profiles (§58).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GenreLightingProfile {
    AnimeActionRpg,
    Mmorpg,
    SurvivalHorror,
    Fantasy,
    RealisticOpenWorld,
    Racing,
    FightingGame,
    CinematicScene,
}

impl GenreLightingProfile {
    pub const ALL: [Self; 8] = [
        Self::AnimeActionRpg,
        Self::Mmorpg,
        Self::SurvivalHorror,
        Self::Fantasy,
        Self::RealisticOpenWorld,
        Self::Racing,
        Self::FightingGame,
        Self::CinematicScene,
    ];

    pub fn recommended_environment(self) -> LightingEnvironmentPreset {
        match self {
            Self::AnimeActionRpg => LightingEnvironmentPreset::CinematicAnimeDay,
            Self::Mmorpg => LightingEnvironmentPreset::MediterraneanAfternoon,
            Self::SurvivalHorror => LightingEnvironmentPreset::SurvivalHorrorInterior,
            Self::Fantasy => LightingEnvironmentPreset::MediterraneanGoldenHour,
            Self::RealisticOpenWorld => LightingEnvironmentPreset::MediterraneanMidday,
            Self::Racing => LightingEnvironmentPreset::MediterraneanGoldenHour,
            Self::FightingGame => LightingEnvironmentPreset::IndustrialCinematic,
            Self::CinematicScene => LightingEnvironmentPreset::CinematicAnimeSunset,
        }
    }
}

/// Interpolable Lighting Scenario snapshot (§66: Day/Afternoon/Sunset/Night/Overcast/Interior/Emergency).
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct LightingScenario {
    pub sun_direction: Vec3,
    pub sun_color: [f32; 3],
    pub sun_intensity: f32,
    pub sky_color: [f32; 3],
    pub gi_intensity: f32,
    pub fog_density: f32,
    pub exposure: f32,
}

impl LightingScenario {
    pub fn from_preset(preset: LightingEnvironmentPreset) -> Self {
        let mut s = RenderSettings::default();
        preset.apply_to(&mut s);
        Self {
            sun_direction: s.sun_direction,
            sun_color: s.sun_color,
            sun_intensity: s.sun_intensity,
            sky_color: s.sky_color,
            gi_intensity: s.gi_intensity,
            fog_density: s.fog_density,
            exposure: s.exposure,
        }
    }

    pub fn lerp(self, other: Self, t: f32) -> Self {
        let u = t.clamp(0.0, 1.0);
        let l3 = |a: [f32; 3], b: [f32; 3]| {
            [
                a[0] + (b[0] - a[0]) * u,
                a[1] + (b[1] - a[1]) * u,
                a[2] + (b[2] - a[2]) * u,
            ]
        };
        Self {
            sun_direction: self
                .sun_direction
                .lerp(other.sun_direction, u)
                .normalize_or_zero(),
            sun_color: l3(self.sun_color, other.sun_color),
            sun_intensity: self.sun_intensity + (other.sun_intensity - self.sun_intensity) * u,
            sky_color: l3(self.sky_color, other.sky_color),
            gi_intensity: self.gi_intensity + (other.gi_intensity - self.gi_intensity) * u,
            fog_density: self.fog_density + (other.fog_density - self.fog_density) * u,
            exposure: self.exposure + (other.exposure - self.exposure) * u,
        }
    }

    pub fn apply_to(self, s: &mut RenderSettings) {
        s.sun_direction = self.sun_direction;
        s.sun_color = self.sun_color;
        s.sun_intensity = self.sun_intensity;
        s.sky_color = self.sky_color;
        s.gi_intensity = self.gi_intensity;
        s.fog_density = self.fog_density;
        s.exposure = self.exposure;
    }
}

/// DragonFX particle emitter light sample for energy-conserving clustering (§59–§60).
#[derive(Debug, Clone, Copy)]
pub struct ParticleLightSample {
    pub position: Vec3,
    pub color: [f32; 3],
    pub intensity: f32,
    pub radius: f32,
}

/// Clusters up to thousands of DragonFX particle emitters into `max_lights` representative energy-conserving lights
/// using spatial cell aggregation so particle bursts never blow up the GPU light budget (§60).
pub fn cluster_vfx_particle_lights(
    samples: &[ParticleLightSample],
    cell_size_m: f32,
    max_lights: usize,
) -> Vec<crate::gi::PointLight> {
    use std::collections::HashMap;
    if samples.is_empty() || max_lights == 0 {
        return Vec::new();
    }
    let inv_cell = 1.0 / cell_size_m.max(0.5);
    let mut cells: HashMap<(i32, i32, i32), (Vec3, [f32; 3], f32, f32)> = HashMap::new();
    for s in samples {
        if s.intensity <= 1e-4 {
            continue;
        }
        let key = (
            (s.position.x * inv_cell).floor() as i32,
            (s.position.y * inv_cell).floor() as i32,
            (s.position.z * inv_cell).floor() as i32,
        );
        let e = cells.entry(key).or_insert((Vec3::ZERO, [0.0; 3], 0.0, 0.0));
        e.0 += s.position * s.intensity;
        e.1[0] += s.color[0] * s.intensity;
        e.1[1] += s.color[1] * s.intensity;
        e.1[2] += s.color[2] * s.intensity;
        e.2 += s.intensity;
        e.3 = e.3.max(s.radius);
    }
    let mut out: Vec<crate::gi::PointLight> = cells
        .into_values()
        .map(|(wpos, wcol, wsum, max_r)| {
            let inv = 1.0 / wsum.max(1e-5);
            crate::gi::PointLight {
                position: wpos * inv,
                color: [wcol[0] * inv, wcol[1] * inv, wcol[2] * inv],
                intensity: wsum.min(24.0),
                radius: (max_r * 1.15).clamp(1.0, 28.0),
            }
        })
        .collect();
    out.sort_by(|a, b| b.intensity.total_cmp(&a.intensity));
    out.truncate(max_lights);
    out
}

/// DragonFluid fire emission & smoke optical absorption/scattering evaluation (§61).
#[inline]
pub fn evaluate_fluid_fire_smoke_lighting(
    temperature_k: f32,
    smoke_density: f32,
    thickness_m: f32,
) -> ([f32; 3], f32) {
    let fire_t = ((temperature_k - 900.0) / 1400.0).clamp(0.0, 1.0);
    let fire_rgb = if fire_t > 0.01 {
        let base =
            crate::physical_lighting::kelvin_to_linear_rgb(temperature_k.clamp(1500.0, 3200.0));
        let power = fire_t * fire_t * 6.0;
        [base[0] * power, base[1] * power, base[2] * power]
    } else {
        [0.0, 0.0, 0.0]
    };
    let transmittance = crate::volumetric::beer_lambert_transmittance(
        smoke_density.max(0.0) * 1.4,
        thickness_m.max(0.0),
    );
    (fire_rgb, transmittance)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_24_light_presets_12_env_presets_scenarios_and_vfx_clustering() {
        assert_eq!(LightPresetKind::ALL.len(), 24);
        assert_eq!(LightingEnvironmentPreset::ALL.len(), 12);
        assert_eq!(GenreLightingProfile::ALL.len(), 8);

        for p in LightPresetKind::ALL {
            let lc = p.to_light_component();
            assert!(lc.physical_mode, "Preset {:?} must be physical", p);
            let ev = crate::physical_lighting::evaluate_light_component(&lc);
            assert!(
                ev.intensity > 0.0 && ev.intensity.is_finite(),
                "Preset {:?} invalid intensity",
                p
            );
        }

        // Scenario interpolation Day -> Night
        let day = LightingScenario::from_preset(LightingEnvironmentPreset::MediterraneanMidday);
        let night = LightingScenario::from_preset(LightingEnvironmentPreset::RealisticNight);
        let dusk = day.lerp(night, 0.5);
        assert!(dusk.sun_intensity < day.sun_intensity && dusk.sun_intensity > night.sun_intensity);

        // Cluster 500 particle emitters into at most 4 representative lights
        let samples: Vec<ParticleLightSample> = (0..500)
            .map(|i| ParticleLightSample {
                position: Vec3::new((i % 10) as f32 * 0.2, 1.0, (i / 50) as f32 * 3.0),
                color: [1.0, 0.45, 0.12],
                intensity: 0.25,
                radius: 4.0,
            })
            .collect();
        let clustered = cluster_vfx_particle_lights(&samples, 2.5, 4);
        assert!(!clustered.is_empty() && clustered.len() <= 4);

        // DragonFluid fire & smoke
        let (fire, trans) = evaluate_fluid_fire_smoke_lighting(1900.0, 0.8, 1.5);
        assert!(fire[0] > fire[2] * 2.0 && trans > 0.05 && trans < 0.8);
    }
}
