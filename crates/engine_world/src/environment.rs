//! Advanced Environment, Weather, Astronomical Cycle, Atmospheric Scattering,
//! 3D Wind Fields, Indoor Shelters, and Persistent Surface Accumulation Grid.

use engine_core::surface_material::{EnvironmentSample, SurfaceDynamicState};
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WeatherPreset {
    Clear,
    MostlyClear,
    PartlyCloudy,
    Overcast,
    LightRain,
    ModerateRain,
    HeavyRain,
    Thunderstorm,
    Hail,
    Snow,
    HeavySnow,
    Blizzard,
    Fog,
    DenseFog,
    Sandstorm,
    DustStorm,
    Heatwave,
    MixedPrecipitation,
    Custom,
}

impl WeatherPreset {
    pub fn all() -> &'static [WeatherPreset] {
        &[
            Self::Clear,
            Self::MostlyClear,
            Self::PartlyCloudy,
            Self::Overcast,
            Self::LightRain,
            Self::ModerateRain,
            Self::HeavyRain,
            Self::Thunderstorm,
            Self::Fog,
            Self::DenseFog,
            Self::Snow,
            Self::HeavySnow,
            Self::Blizzard,
            Self::Hail,
            Self::Sandstorm,
            Self::DustStorm,
            Self::Heatwave,
            Self::MixedPrecipitation,
            Self::Custom,
        ]
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().replace([' ', '_', '-'], "").as_str() {
            "clear" => Some(Self::Clear),
            "mostlyclear" => Some(Self::MostlyClear),
            "partlycloudy" | "cloudy" => Some(Self::PartlyCloudy),
            "overcast" => Some(Self::Overcast),
            "lightrain" => Some(Self::LightRain),
            "moderaterain" | "rain" => Some(Self::ModerateRain),
            "heavyrain" => Some(Self::HeavyRain),
            "thunderstorm" | "storm" => Some(Self::Thunderstorm),
            "fog" => Some(Self::Fog),
            "densefog" => Some(Self::DenseFog),
            "snow" => Some(Self::Snow),
            "heavysnow" => Some(Self::HeavySnow),
            "blizzard" => Some(Self::Blizzard),
            "hail" => Some(Self::Hail),
            "sandstorm" => Some(Self::Sandstorm),
            "duststorm" | "dustyscirocco" => Some(Self::DustStorm),
            "heatwave" => Some(Self::Heatwave),
            "mixedprecipitation" => Some(Self::MixedPrecipitation),
            "custom" => Some(Self::Custom),
            _ => None,
        }
    }
}

/// Mandato 58 WS142: Artistic rendering style decoupled from physical weather simulation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ArtisticEnvironmentStyle {
    Realistic,
    PhotorealisticCinematic,
    #[default]
    AnimeCinematic,
    AnimeSoft,
    AnimeDramatic,
    Cartoon,
    LowPoly,
    Fantasy,
    DarkFantasy,
    Custom,
}

impl ArtisticEnvironmentStyle {
    pub fn all() -> &'static [Self] {
        &[
            Self::Realistic,
            Self::PhotorealisticCinematic,
            Self::AnimeCinematic,
            Self::AnimeSoft,
            Self::AnimeDramatic,
            Self::Cartoon,
            Self::LowPoly,
            Self::Fantasy,
            Self::DarkFantasy,
            Self::Custom,
        ]
    }

    /// Returns `(sky_saturation, cloud_rim_boost, sunset_pink_purple, stylization_01)` for GPU shaders.
    pub fn shader_params(self) -> [f32; 4] {
        match self {
            Self::Realistic => [1.0, 1.0, 0.0, 0.0],
            Self::PhotorealisticCinematic => [1.08, 1.15, 0.12, 0.0],
            Self::AnimeCinematic => [1.32, 1.65, 0.58, 0.72],
            Self::AnimeSoft => [1.18, 1.35, 0.42, 0.55],
            Self::AnimeDramatic => [1.45, 1.95, 0.78, 0.85],
            Self::Cartoon => [1.28, 1.40, 0.25, 0.92],
            Self::LowPoly => [1.15, 1.10, 0.15, 1.0],
            Self::Fantasy => [1.38, 1.75, 0.65, 0.45],
            Self::DarkFantasy => [0.78, 1.25, 0.35, 0.35],
            Self::Custom => [1.15, 1.30, 0.30, 0.40],
        }
    }
}

/// Mandato 58 §6 / WS073: Six-tier Environment Quality Profile (same weather simulation, scaled GPU cost).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum EnvironmentQualityProfile {
    Minimal,
    Low,
    Medium,
    #[default]
    High,
    Ultra,
    Cinematic,
}

impl EnvironmentQualityProfile {
    pub fn cloud_raymarch_steps(self) -> u32 {
        match self {
            Self::Minimal => 4,
            Self::Low => 8,
            Self::Medium => 14,
            Self::High => 22,
            Self::Ultra => 32,
            Self::Cinematic => 48,
        }
    }

    pub fn cloud_resolution_scale(self) -> f32 {
        match self {
            Self::Minimal => 0.25,
            Self::Low => 0.5,
            Self::Medium => 0.5,
            Self::High => 0.75,
            Self::Ultra => 1.0,
            Self::Cinematic => 1.0,
        }
    }
}

/// Mandato 58 WS047: Ten distinct meteorological cloud genera with distinct altitude, thickness, and density profiles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum CloudType {
    #[default]
    Cumulus,
    Stratocumulus,
    Stratus,
    Cirrus,
    Cirrostratus,
    Cirrocumulus,
    Altocumulus,
    Altostratus,
    Nimbostratus,
    Cumulonimbus,
}

impl CloudType {
    pub fn all() -> &'static [Self] {
        &[
            Self::Cumulus,
            Self::Stratocumulus,
            Self::Stratus,
            Self::Cirrus,
            Self::Cirrostratus,
            Self::Cirrocumulus,
            Self::Altocumulus,
            Self::Altostratus,
            Self::Nimbostratus,
            Self::Cumulonimbus,
        ]
    }
}

/// Mandato 58 WS046: Multi-layer cloud deck specification.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CloudLayerSpec {
    pub cloud_type: CloudType,
    pub base_altitude_m: f32,
    pub top_altitude_m: f32,
    pub density: f32,
    pub coverage: f32,
    pub erosion: f32,
    pub wind_speed_scale: f32,
    pub wind_shear_deg: f32,
    pub vertical_development: f32,
    pub silver_lining_g: f32,
    pub evolution_speed: f32,
    pub tint: [f32; 3],
}

impl CloudLayerSpec {
    pub fn from_type(cloud_type: CloudType) -> Self {
        match cloud_type {
            CloudType::Cumulus => Self {
                cloud_type,
                base_altitude_m: 1200.0,
                top_altitude_m: 3200.0,
                density: 0.048,
                coverage: 0.48,
                erosion: 0.42,
                wind_speed_scale: 1.0,
                wind_shear_deg: 0.0,
                vertical_development: 0.65,
                silver_lining_g: 0.74,
                evolution_speed: 0.18,
                tint: [1.0, 0.99, 0.97],
            },
            CloudType::Stratocumulus => Self {
                cloud_type,
                base_altitude_m: 900.0,
                top_altitude_m: 2100.0,
                density: 0.055,
                coverage: 0.68,
                erosion: 0.35,
                wind_speed_scale: 0.85,
                wind_shear_deg: 8.0,
                vertical_development: 0.35,
                silver_lining_g: 0.68,
                evolution_speed: 0.12,
                tint: [0.95, 0.96, 0.98],
            },
            CloudType::Stratus => Self {
                cloud_type,
                base_altitude_m: 450.0,
                top_altitude_m: 1200.0,
                density: 0.040,
                coverage: 0.86,
                erosion: 0.18,
                wind_speed_scale: 0.60,
                wind_shear_deg: 4.0,
                vertical_development: 0.15,
                silver_lining_g: 0.45,
                evolution_speed: 0.06,
                tint: [0.88, 0.90, 0.93],
            },
            CloudType::Cirrus => Self {
                cloud_type,
                base_altitude_m: 7500.0,
                top_altitude_m: 9800.0,
                density: 0.014,
                coverage: 0.32,
                erosion: 0.72,
                wind_speed_scale: 2.2,
                wind_shear_deg: 32.0,
                vertical_development: 0.08,
                silver_lining_g: 0.82,
                evolution_speed: 0.08,
                tint: [1.0, 0.98, 0.96],
            },
            CloudType::Cirrostratus => Self {
                cloud_type,
                base_altitude_m: 6800.0,
                top_altitude_m: 8600.0,
                density: 0.018,
                coverage: 0.62,
                erosion: 0.30,
                wind_speed_scale: 1.9,
                wind_shear_deg: 24.0,
                vertical_development: 0.10,
                silver_lining_g: 0.78,
                evolution_speed: 0.05,
                tint: [0.97, 0.98, 1.0],
            },
            CloudType::Cirrocumulus => Self {
                cloud_type,
                base_altitude_m: 6200.0,
                top_altitude_m: 7400.0,
                density: 0.022,
                coverage: 0.44,
                erosion: 0.64,
                wind_speed_scale: 1.75,
                wind_shear_deg: 20.0,
                vertical_development: 0.18,
                silver_lining_g: 0.76,
                evolution_speed: 0.14,
                tint: [1.0, 0.99, 0.98],
            },
            CloudType::Altocumulus => Self {
                cloud_type,
                base_altitude_m: 3200.0,
                top_altitude_m: 4800.0,
                density: 0.036,
                coverage: 0.54,
                erosion: 0.52,
                wind_speed_scale: 1.35,
                wind_shear_deg: 14.0,
                vertical_development: 0.32,
                silver_lining_g: 0.72,
                evolution_speed: 0.16,
                tint: [0.98, 0.98, 0.99],
            },
            CloudType::Altostratus => Self {
                cloud_type,
                base_altitude_m: 2800.0,
                top_altitude_m: 4600.0,
                density: 0.038,
                coverage: 0.78,
                erosion: 0.24,
                wind_speed_scale: 1.25,
                wind_shear_deg: 12.0,
                vertical_development: 0.20,
                silver_lining_g: 0.58,
                evolution_speed: 0.09,
                tint: [0.90, 0.92, 0.95],
            },
            CloudType::Nimbostratus => Self {
                cloud_type,
                base_altitude_m: 700.0,
                top_altitude_m: 3600.0,
                density: 0.078,
                coverage: 0.94,
                erosion: 0.22,
                wind_speed_scale: 1.1,
                wind_shear_deg: 10.0,
                vertical_development: 0.48,
                silver_lining_g: 0.52,
                evolution_speed: 0.15,
                tint: [0.64, 0.68, 0.74],
            },
            CloudType::Cumulonimbus => Self {
                cloud_type,
                base_altitude_m: 850.0,
                top_altitude_m: 10500.0,
                density: 0.095,
                coverage: 0.92,
                erosion: 0.48,
                wind_speed_scale: 1.45,
                wind_shear_deg: 22.0,
                vertical_development: 1.0,
                silver_lining_g: 0.80,
                evolution_speed: 0.32,
                tint: [0.58, 0.62, 0.70],
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Season {
    Spring,
    Summer,
    Autumn,
    Winter,
}

/// Complete parametric weather state (interpolable over time and across spatial weather volumes).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WeatherState {
    pub preset: WeatherPreset,
    pub cloud_coverage: f32,
    pub rain_intensity: f32,
    pub snow_intensity: f32,
    pub hail_intensity: f32,
    pub fog_density: f32,
    pub visibility_m: f32,
    pub temperature_c: f32,
    pub humidity: f32,
    pub pressure_hpa: f32,
    pub wind_speed_mps: f32,
    pub wind_direction: Vec3,
    pub gust_intensity: f32,
}

impl WeatherState {
    pub fn from_preset(preset: WeatherPreset) -> Self {
        match preset {
            WeatherPreset::Clear => Self {
                preset,
                cloud_coverage: 0.08,
                rain_intensity: 0.0,
                snow_intensity: 0.0,
                hail_intensity: 0.0,
                fog_density: 0.002,
                visibility_m: 20_000.0,
                temperature_c: 22.0,
                humidity: 0.42,
                pressure_hpa: 1018.0,
                wind_speed_mps: 3.0,
                wind_direction: Vec3::new(1.0, 0.0, 0.2).normalize(),
                gust_intensity: 0.1,
            },
            WeatherPreset::Thunderstorm => Self {
                preset,
                cloud_coverage: 0.96,
                rain_intensity: 0.95,
                snow_intensity: 0.0,
                hail_intensity: 0.15,
                fog_density: 0.035,
                visibility_m: 1_200.0,
                temperature_c: 14.0,
                humidity: 0.94,
                pressure_hpa: 992.0,
                wind_speed_mps: 18.0,
                wind_direction: Vec3::new(0.8, 0.0, -0.6).normalize(),
                gust_intensity: 0.85,
            },
            WeatherPreset::Snow => Self {
                preset,
                cloud_coverage: 0.85,
                rain_intensity: 0.0,
                snow_intensity: 0.80,
                hail_intensity: 0.0,
                fog_density: 0.025,
                visibility_m: 1_800.0,
                temperature_c: -3.0,
                humidity: 0.82,
                pressure_hpa: 1004.0,
                wind_speed_mps: 7.5,
                wind_direction: Vec3::new(-0.5, 0.0, 0.86).normalize(),
                gust_intensity: 0.35,
            },
            WeatherPreset::Fog => Self {
                preset,
                cloud_coverage: 0.65,
                rain_intensity: 0.0,
                snow_intensity: 0.0,
                hail_intensity: 0.0,
                fog_density: 0.12,
                visibility_m: 180.0,
                temperature_c: 11.0,
                humidity: 0.96,
                pressure_hpa: 1012.0,
                wind_speed_mps: 1.5,
                wind_direction: Vec3::X,
                gust_intensity: 0.05,
            },
            WeatherPreset::Sandstorm => Self {
                preset,
                cloud_coverage: 0.40,
                rain_intensity: 0.0,
                snow_intensity: 0.0,
                hail_intensity: 0.0,
                fog_density: 0.16,
                visibility_m: 120.0,
                temperature_c: 37.0,
                humidity: 0.14,
                pressure_hpa: 1002.0,
                wind_speed_mps: 24.0,
                wind_direction: Vec3::new(0.9, 0.0, 0.4).normalize(),
                gust_intensity: 0.95,
            },
            _ => {
                let mut base = Self::from_preset(WeatherPreset::Clear);
                base.preset = preset;
                match preset {
                    WeatherPreset::MostlyClear => {
                        base.cloud_coverage = 0.22;
                        base.visibility_m = 18_000.0;
                    }
                    WeatherPreset::PartlyCloudy => {
                        base.cloud_coverage = 0.46;
                        base.visibility_m = 15_000.0;
                        base.wind_speed_mps = 4.5;
                    }
                    WeatherPreset::Overcast => {
                        base.cloud_coverage = 0.88;
                        base.humidity = 0.72;
                        base.visibility_m = 8_500.0;
                        base.wind_speed_mps = 5.5;
                    }
                    WeatherPreset::LightRain => {
                        base.cloud_coverage = 0.72;
                        base.rain_intensity = 0.35;
                        base.humidity = 0.80;
                        base.visibility_m = 6_000.0;
                        base.wind_speed_mps = 6.0;
                    }
                    WeatherPreset::ModerateRain => {
                        base.cloud_coverage = 0.84;
                        base.rain_intensity = 0.62;
                        base.humidity = 0.88;
                        base.visibility_m = 3_500.0;
                        base.wind_speed_mps = 8.5;
                    }
                    WeatherPreset::HeavyRain => {
                        base.cloud_coverage = 0.92;
                        base.rain_intensity = 0.88;
                        base.humidity = 0.93;
                        base.fog_density = 0.028;
                        base.visibility_m = 1_800.0;
                        base.wind_speed_mps = 12.5;
                        base.gust_intensity = 0.55;
                    }
                    WeatherPreset::DenseFog => {
                        base.cloud_coverage = 0.78;
                        base.fog_density = 0.22;
                        base.humidity = 0.98;
                        base.visibility_m = 75.0;
                        base.wind_speed_mps = 0.8;
                    }
                    WeatherPreset::HeavySnow => {
                        base.cloud_coverage = 0.94;
                        base.snow_intensity = 0.92;
                        base.fog_density = 0.045;
                        base.visibility_m = 750.0;
                        base.temperature_c = -6.0;
                        base.humidity = 0.88;
                        base.wind_speed_mps = 10.0;
                    }
                    WeatherPreset::Blizzard => {
                        base.cloud_coverage = 1.0;
                        base.snow_intensity = 1.0;
                        base.fog_density = 0.095;
                        base.visibility_m = 140.0;
                        base.temperature_c = -12.0;
                        base.humidity = 0.90;
                        base.wind_speed_mps = 26.0;
                        base.gust_intensity = 0.95;
                    }
                    WeatherPreset::Hail => {
                        base.cloud_coverage = 0.95;
                        base.rain_intensity = 0.55;
                        base.hail_intensity = 0.85;
                        base.fog_density = 0.032;
                        base.visibility_m = 1_400.0;
                        base.temperature_c = 5.0;
                        base.wind_speed_mps = 15.0;
                        base.gust_intensity = 0.72;
                    }
                    WeatherPreset::DustStorm => {
                        base.cloud_coverage = 0.45;
                        base.fog_density = 0.085;
                        base.visibility_m = 450.0;
                        base.temperature_c = 34.0;
                        base.humidity = 0.22;
                        base.wind_speed_mps = 16.0;
                        base.gust_intensity = 0.70;
                    }
                    WeatherPreset::Heatwave => {
                        base.cloud_coverage = 0.05;
                        base.fog_density = 0.008;
                        base.visibility_m = 12_000.0;
                        base.temperature_c = 41.0;
                        base.humidity = 0.24;
                        base.wind_speed_mps = 2.5;
                    }
                    WeatherPreset::MixedPrecipitation => {
                        base.cloud_coverage = 0.90;
                        base.rain_intensity = 0.45;
                        base.snow_intensity = 0.40;
                        base.temperature_c = 0.5;
                        base.humidity = 0.92;
                        base.visibility_m = 1_600.0;
                    }
                    _ => {}
                }
                base
            }
        }
    }

    pub fn lerp(&self, other: &Self, t: f32) -> Self {
        let a = t.clamp(0.0, 1.0);
        let mix = |x: f32, y: f32| x + (y - x) * a;
        Self {
            preset: if a < 0.5 { self.preset } else { other.preset },
            cloud_coverage: mix(self.cloud_coverage, other.cloud_coverage),
            rain_intensity: mix(self.rain_intensity, other.rain_intensity),
            snow_intensity: mix(self.snow_intensity, other.snow_intensity),
            hail_intensity: mix(self.hail_intensity, other.hail_intensity),
            fog_density: mix(self.fog_density, other.fog_density),
            visibility_m: mix(self.visibility_m, other.visibility_m),
            temperature_c: mix(self.temperature_c, other.temperature_c),
            humidity: mix(self.humidity, other.humidity),
            pressure_hpa: mix(self.pressure_hpa, other.pressure_hpa),
            wind_speed_mps: mix(self.wind_speed_mps, other.wind_speed_mps),
            wind_direction: self
                .wind_direction
                .lerp(other.wind_direction, a)
                .normalize_or_zero(),
            gust_intensity: mix(self.gust_intensity, other.gust_intensity),
        }
    }
}

/// Astronomical day/night & seasonal solar/lunar ephemeris model.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AstronomicalClock {
    /// Hour of day in `0.0..24.0`.
    pub time_of_day_hours: f32,
    /// Day of year in `1..=365`.
    pub day_of_year: u16,
    /// Geographic latitude in degrees (`-90..90`).
    pub latitude_deg: f32,
    /// Time progression multiplier (1.0 = real time, 60.0 = 1 game hour per real minute).
    pub time_scale: f32,
    pub paused: bool,
    pub season: Season,
}

impl Default for AstronomicalClock {
    fn default() -> Self {
        Self {
            time_of_day_hours: 10.5,
            day_of_year: 172,
            latitude_deg: 38.12,
            time_scale: 1.0,
            paused: false,
            season: Season::Summer,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct SkyEphemeris {
    pub sun_direction: Vec3,
    pub moon_direction: Vec3,
    pub sun_elevation_deg: f32,
    pub sun_intensity: f32,
    pub color_temperature_k: f32,
    pub star_visibility: f32,
    pub rayleigh_beta: Vec3,
    pub mie_beta: f32,
    /// Mandato 58 WS013: Ozone absorption coefficients (Chappuis band, enhances sunset/blue hour).
    #[serde(default = "default_ozone_beta")]
    pub ozone_beta: Vec3,
    /// Mandato 58 WS032: Synodic lunar phase in `0.0..=1.0` (`0.0 = New`, `0.5 = Full`).
    #[serde(default)]
    pub lunar_phase_01: f32,
    /// Mandato 58 WS033: Moonlight intensity scaled by lunar elevation and phase illumination.
    #[serde(default)]
    pub moon_intensity: f32,
    /// Mandato 58 WS035: Sidereal celestial sphere rotation angle in radians.
    #[serde(default)]
    pub sidereal_angle_rad: f32,
}

fn default_ozone_beta() -> Vec3 {
    Vec3::new(0.65e-6, 1.881e-6, 0.085e-6)
}

/// Mandato 58 WS007: Canonical environment lifecycle & weather events.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum EnvironmentEvent {
    Sunrise { hour: f32 },
    Sunset { hour: f32 },
    DayStarted { day_of_year: u16 },
    NightStarted { hour: f32 },
    WeatherChanged { from: WeatherPreset, to: WeatherPreset },
    RainStarted { intensity: f32 },
    RainStopped,
    StormStarted { severity: f32 },
    LightningStrike { pos: [f32; 3], peak_intensity: f32 },
    WindChanged { speed_mps: f32 },
    SnowStarted { intensity: f32 },
    FogChanged { density: f32 },
}

/// Mandato 58 WS092: Approximate urban street canyon wind shielding & channeling volume (non-CFD).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UrbanWindChannel {
    pub name: String,
    pub min: Vec3,
    pub max: Vec3,
    pub channel_direction: Vec3,
    /// `< 1.0` = wind shielding behind buildings, `> 1.0` = Venturi street-canyon acceleration.
    pub speed_multiplier: f32,
}

impl UrbanWindChannel {
    pub fn contains(&self, p: Vec3) -> bool {
        p.x >= self.min.x
            && p.x <= self.max.x
            && p.y >= self.min.y
            && p.y <= self.max.y
            && p.z >= self.min.z
            && p.z <= self.max.z
    }
}

/// Mandato 58 WS126: Links dynamic surface weather to DragonPhysics friction & restitution multipliers.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SurfaceWeatherPhysicsResponse {
    pub friction_multiplier: f32,
    pub restitution_multiplier: f32,
    pub drag_multiplier: f32,
    pub slipperiness_01: f32,
}

impl SurfaceWeatherPhysicsResponse {
    pub fn from_surface(state: &SurfaceDynamicState) -> Self {
        let wet_slip = state.wetness.clamp(0.0, 1.0) * 0.28;
        let puddle_slip = (state.puddle_depth_m / 0.04).clamp(0.0, 1.0) * 0.14;
        let snow_slip = (state.snow_depth_m / 0.25).clamp(0.0, 1.0) * 0.22;
        let ice_slip = state.ice_layer.clamp(0.0, 1.0) * 0.65;
        let slipperiness = (wet_slip + puddle_slip + snow_slip + ice_slip).clamp(0.0, 0.88);
        Self {
            friction_multiplier: (1.0 - slipperiness).max(0.12),
            restitution_multiplier: (1.0 - snow_slip * 0.55 - puddle_slip * 0.35).max(0.25),
            drag_multiplier: 1.0 + snow_slip * 0.45 + puddle_slip * 0.30,
            slipperiness_01: slipperiness,
        }
    }
}

/// Mandato 58 WS081 / WS147: Keyframed Weather Timeline for cinematic & dynamic weather sequences.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WeatherTimelineKeyframe {
    pub time_s: f32,
    pub time_of_day_hours: f32,
    pub preset: WeatherPreset,
    pub cloud_coverage_override: Option<f32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WeatherTimeline {
    pub name: String,
    pub looping: bool,
    pub keyframes: Vec<WeatherTimelineKeyframe>,
    pub cursor_s: f32,
}

/// Mandato 58 WS008 / WS085: Versioned, deterministic serializable Environment Snapshot.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnvironmentSnapshot {
    pub schema_version: u32,
    pub deterministic_seed: u64,
    pub elapsed_s: f32,
    pub clock: AstronomicalClock,
    pub global_weather: WeatherState,
    pub target_weather: WeatherState,
    pub artistic_style: ArtisticEnvironmentStyle,
    pub quality_profile: EnvironmentQualityProfile,
    pub cloud_layers: Vec<CloudLayerSpec>,
    pub light_pollution_01: f32,
    pub milky_way_intensity: f32,
}

/// Mandato 58 WS130–WS141: Unified Environmental Lighting Bridge output consumed by Raster, RTX, GI, Reflections & Audio.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct UnifiedEnvironmentLightOutput {
    pub sun_direction: Vec3,
    pub sun_color_linear: [f32; 3],
    pub sun_intensity_occluded: f32,
    pub moon_direction: Vec3,
    pub moon_intensity: f32,
    pub lunar_phase_01: f32,
    pub sky_color: [f32; 3],
    pub ground_color: [f32; 3],
    pub cloud_transmittance: f32,
    pub cloud_coverage: f32,
    pub cloud_density: f32,
    pub cloud_silver_lining_g: f32,
    pub wind_xz: [f32; 2],
    pub global_wetness: f32,
    pub global_puddles: f32,
    pub global_snow: f32,
    pub fog_density: f32,
    pub lightning_flash: f32,
    pub star_visibility: f32,
    pub sidereal_angle_rad: f32,
    pub milky_way_intensity: f32,
    pub artistic_style_params: [f32; 4],
    pub cloud_raymarch_steps: u32,
    /// L0+L1 Sky Spherical Harmonics irradiance approximation for GI / IBL bridge.
    pub sky_irradiance_sh_l0: [f32; 3],
}

impl AstronomicalClock {
    pub fn step(&mut self, dt_s: f32) {
        if self.paused {
            return;
        }
        self.time_of_day_hours += (dt_s * self.time_scale) / 3600.0;
        while self.time_of_day_hours >= 24.0 {
            self.time_of_day_hours -= 24.0;
            self.day_of_year = (self.day_of_year % 365) + 1;
        }
    }

    /// Compute solar/lunar vector, Rayleigh/Mie scattering coefficients, and Kelvin color temperature.
    pub fn evaluate_ephemeris(&self) -> SkyEphemeris {
        let decl_rad = 23.44_f32.to_radians()
            * ((2.0 * std::f32::consts::PI * (self.day_of_year as f32 - 81.0)) / 365.0).sin();
        let lat_rad = self.latitude_deg.clamp(-89.0, 89.0).to_radians();
        let hour_angle = ((self.time_of_day_hours - 12.0) * 15.0).to_radians();

        let sin_alt = (lat_rad.sin() * decl_rad.sin()
            + lat_rad.cos() * decl_rad.cos() * hour_angle.cos())
        .clamp(-1.0, 1.0);
        let alt_rad = sin_alt.asin();
        let cos_alt = alt_rad.cos().max(1e-4);

        let sun_dir = Vec3::new(
            -hour_angle.sin() * decl_rad.cos(),
            sin_alt,
            (lat_rad.cos() * decl_rad.sin() - lat_rad.sin() * decl_rad.cos() * hour_angle.cos())
                / cos_alt.max(0.25),
        )
        .normalize_or_zero();

        let elev_deg = alt_rad.to_degrees();
        let sun_intensity = ((elev_deg + 4.0) / 35.0).clamp(0.0, 1.0);
        // Dawn/dusk ~2500K, noon ~5800K, night moonlight ~4100K
        let color_temperature_k = if elev_deg > 0.0 {
            2400.0 + 3400.0 * (elev_deg / 45.0).clamp(0.0, 1.0)
        } else {
            4100.0
        };
        let star_visibility = ((-elev_deg - 4.0) / 14.0).clamp(0.0, 1.0);
        // Synodic lunar cycle (~29.53059 days) -> phase 0..1 (0.5 = Full Moon)
        let synodic_days = 29.53059_f32;
        let lunar_phase_01 = ((self.day_of_year as f32 + self.time_of_day_hours / 24.0) / synodic_days).fract();
        let lunar_illum = (1.0 - (lunar_phase_01 * std::f32::consts::TAU).cos()) * 0.5;
        // Moon offset by phase angle relative to anti-solar direction
        let phase_angle = (lunar_phase_01 - 0.5) * std::f32::consts::TAU;
        let moon_hour_angle = hour_angle + std::f32::consts::PI + phase_angle * 0.5;
        let moon_decl = -decl_rad * 0.85;
        let moon_sin_alt = (lat_rad.sin() * moon_decl.sin()
            + lat_rad.cos() * moon_decl.cos() * moon_hour_angle.cos())
        .clamp(-1.0, 1.0);
        let moon_dir = Vec3::new(
            -moon_hour_angle.sin() * moon_decl.cos(),
            moon_sin_alt,
            (lat_rad.cos() * moon_decl.sin() - lat_rad.sin() * moon_decl.cos() * moon_hour_angle.cos())
                .clamp(-1.0, 1.0),
        )
        .normalize_or_zero();
        let moon_intensity = (moon_sin_alt.max(0.0) * (0.15 + 0.85 * lunar_illum) * (1.0 - sun_intensity * 0.85))
            .clamp(0.0, 0.35);
        let sidereal_angle_rad =
            ((self.day_of_year as f32 / 365.25) + (self.time_of_day_hours / 24.0)) * std::f32::consts::TAU;

        SkyEphemeris {
            sun_direction: sun_dir,
            moon_direction: if moon_dir.length_squared() > 0.1 { moon_dir } else { -sun_dir },
            sun_elevation_deg: elev_deg,
            sun_intensity,
            color_temperature_k,
            star_visibility,
            rayleigh_beta: Vec3::new(5.8e-6, 13.5e-6, 33.1e-6),
            mie_beta: 21e-6,
            ozone_beta: default_ozone_beta(),
            lunar_phase_01,
            moon_intensity,
            sidereal_angle_rad,
        }
    }
}

/// Local spatial weather microclimate volume.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WeatherVolume {
    pub name: String,
    pub min: Vec3,
    pub max: Vec3,
    pub blend_margin_m: f32,
    pub priority: i32,
    pub state: WeatherState,
}

impl WeatherVolume {
    pub fn weight_at(&self, pos: Vec3) -> f32 {
        let clamped = pos.clamp(self.min, self.max);
        let d = pos.distance(clamped);
        if d <= 1e-5 {
            1.0
        } else if self.blend_margin_m > 1e-4 && d < self.blend_margin_m {
            1.0 - d / self.blend_margin_m
        } else {
            0.0
        }
    }
}

/// Indoor shelter bounding volume preventing rain/snow inside buildings unless an opening (e.g. broken window) breaches it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IndoorShelterVolume {
    pub name: String,
    pub min: Vec3,
    pub max: Vec3,
    /// Dynamic breach exposure in `0.0..=1.0` (e.g., rises when a window shatters).
    pub breach_exposure: f32,
}

impl IndoorShelterVolume {
    pub fn contains(&self, p: Vec3) -> bool {
        p.x >= self.min.x
            && p.x <= self.max.x
            && p.y >= self.min.y
            && p.y <= self.max.y
            && p.z >= self.min.z
            && p.z <= self.max.z
    }
}

/// Active lightning strike with flash decay and physical speed-of-sound thunder delay (`d / 343 m/s`).
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct LightningEvent {
    pub strike_pos: Vec3,
    pub age_s: f32,
    pub peak_intensity: f32,
}

impl LightningEvent {
    pub fn flash_intensity(&self) -> f32 {
        if self.age_s < 0.0 || self.age_s > 0.45 {
            0.0
        } else {
            self.peak_intensity * (1.0 - self.age_s / 0.45).powi(2)
        }
    }

    /// Physical arrival time (seconds after flash) of the thunder wave at `listener_pos`.
    pub fn thunder_delay_s(&self, listener_pos: Vec3) -> f32 {
        self.strike_pos.distance(listener_pos) / 343.0
    }
}

/// Local 3D wind vortex or directional gust emitter.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct LocalWindVortex {
    pub center: Vec3,
    pub radius_m: f32,
    pub swirl_speed_mps: f32,
}

/// Unified Environment & Weather Engine with 3D Wind Field, Lightning/Thunder, Shelters,
/// Multi-Layer Clouds, Event Bus, Deterministic Snapshots, and Unified Lighting Bridge.
#[derive(Debug, Clone)]
pub struct EnvironmentEngine {
    pub global_weather: WeatherState,
    pub target_weather: WeatherState,
    pub transition_speed: f32,
    pub clock: AstronomicalClock,
    pub weather_volumes: Vec<WeatherVolume>,
    pub shelters: Vec<IndoorShelterVolume>,
    pub vortices: Vec<LocalWindVortex>,
    pub active_lightning: Vec<LightningEvent>,
    pub elapsed_s: f32,
    /// Persistent surface accumulation cells keyed by quantized `(ix, iz)` meters (`cell_size_m`).
    pub cell_size_m: f32,
    pub surface_cells: HashMap<(i32, i32), SurfaceDynamicState>,
    /// Mandato 58: Decoupled artistic style & 6-tier quality profile.
    pub artistic_style: ArtisticEnvironmentStyle,
    pub quality_profile: EnvironmentQualityProfile,
    /// Mandato 58 WS046: Multi-layer cloud decks (e.g., low cumulus + high cirrus).
    pub cloud_layers: Vec<CloudLayerSpec>,
    /// Mandato 58 WS092: Approximate urban street canyon wind volumes.
    pub urban_wind_channels: Vec<UrbanWindChannel>,
    /// Mandato 58 WS007: Canonical environment event queue (drained by gameplay/audio/blueprints).
    pub events: Vec<EnvironmentEvent>,
    /// Mandato 58 WS008: Deterministic simulation seed.
    pub deterministic_seed: u64,
    /// Mandato 58 WS036-WS037: Urban light pollution `[0..1]` and Milky Way visibility `[0..1]`.
    pub light_pollution_01: f32,
    pub milky_way_intensity: f32,
    /// Mandato 58 WS081: Optional keyframed weather timeline.
    pub timeline: Option<WeatherTimeline>,
    /// Global surface wetness/puddle/snow scalars for uniform shader binding.
    pub global_wetness: f32,
    pub global_puddles: f32,
    pub global_snow: f32,
    last_sun_elev_deg: f32,
    last_rain_active: bool,
    last_snow_active: bool,
    last_storm_active: bool,
}

impl Default for EnvironmentEngine {
    fn default() -> Self {
        let clear = WeatherState::from_preset(WeatherPreset::Clear);
        Self {
            global_weather: clear,
            target_weather: clear,
            transition_speed: 0.25,
            clock: AstronomicalClock::default(),
            weather_volumes: Vec::new(),
            shelters: Vec::new(),
            vortices: Vec::new(),
            active_lightning: Vec::new(),
            elapsed_s: 0.0,
            cell_size_m: 4.0,
            surface_cells: HashMap::new(),
            artistic_style: ArtisticEnvironmentStyle::AnimeCinematic,
            quality_profile: EnvironmentQualityProfile::High,
            cloud_layers: vec![
                CloudLayerSpec::from_type(CloudType::Cumulus),
                CloudLayerSpec::from_type(CloudType::Cirrus),
            ],
            urban_wind_channels: Vec::new(),
            events: Vec::new(),
            deterministic_seed: 0x58D2_A901,
            light_pollution_01: 0.22,
            milky_way_intensity: 0.65,
            timeline: None,
            global_wetness: 0.0,
            global_puddles: 0.0,
            global_snow: 0.0,
            last_sun_elev_deg: 35.0,
            last_rain_active: false,
            last_snow_active: false,
            last_storm_active: false,
        }
    }
}

impl EnvironmentEngine {
    pub fn set_weather_preset(&mut self, preset: WeatherPreset, instant: bool) {
        let prev = self.global_weather.preset;
        self.target_weather = WeatherState::from_preset(preset);
        if instant {
            self.global_weather = self.target_weather;
        }
        if prev != preset {
            self.events.push(EnvironmentEvent::WeatherChanged {
                from: prev,
                to: preset,
            });
        }
    }

    pub fn trigger_lightning(&mut self, strike_pos: Vec3, peak_intensity: f32) -> LightningEvent {
        let ev = LightningEvent {
            strike_pos,
            age_s: 0.0,
            peak_intensity: peak_intensity.max(0.1),
        };
        self.active_lightning.push(ev);
        self.events.push(EnvironmentEvent::LightningStrike {
            pos: [strike_pos.x, strike_pos.y, strike_pos.z],
            peak_intensity: ev.peak_intensity,
        });
        ev
    }

    pub fn drain_events(&mut self) -> Vec<EnvironmentEvent> {
        std::mem::take(&mut self.events)
    }

    /// Mandato 58 WS008 / WS085: Export deterministic versioned snapshot for savegames & replay.
    pub fn snapshot(&self) -> EnvironmentSnapshot {
        EnvironmentSnapshot {
            schema_version: 58,
            deterministic_seed: self.deterministic_seed,
            elapsed_s: self.elapsed_s,
            clock: self.clock.clone(),
            global_weather: self.global_weather,
            target_weather: self.target_weather,
            artistic_style: self.artistic_style,
            quality_profile: self.quality_profile,
            cloud_layers: self.cloud_layers.clone(),
            light_pollution_01: self.light_pollution_01,
            milky_way_intensity: self.milky_way_intensity,
        }
    }

    pub fn restore_snapshot(&mut self, snap: &EnvironmentSnapshot) {
        self.deterministic_seed = snap.deterministic_seed;
        self.elapsed_s = snap.elapsed_s;
        self.clock = snap.clock.clone();
        self.global_weather = snap.global_weather;
        self.target_weather = snap.target_weather;
        self.artistic_style = snap.artistic_style;
        self.quality_profile = snap.quality_profile;
        if !snap.cloud_layers.is_empty() {
            self.cloud_layers = snap.cloud_layers.clone();
        }
        self.light_pollution_01 = snap.light_pollution_01;
        self.milky_way_intensity = snap.milky_way_intensity;
    }

    /// Mandato 58 WS130–WS141: Unified Environmental Lighting Bridge evaluated from the single
    /// canonical environment state (drives Raster, RTX, GI, Reflections, Fog, Clouds & Audio).
    pub fn evaluate_lighting_bridge(&self) -> UnifiedEnvironmentLightOutput {
        let ephem = self.clock.evaluate_ephemeris();
        let w = self.global_weather;
        let primary_cloud = self
            .cloud_layers
            .first()
            .copied()
            .unwrap_or_else(|| CloudLayerSpec::from_type(CloudType::Cumulus));

        // Cloud coverage modulates direct solar irradiance (WS067: overcast sky != clear sky!)
        let effective_cov = (w.cloud_coverage * 0.72 + primary_cloud.coverage * 0.28).clamp(0.0, 1.0);
        let cloud_transmittance = (1.0 - effective_cov * (0.52 + primary_cloud.density * 3.5)).clamp(0.14, 1.0);
        let flash = self
            .active_lightning
            .iter()
            .map(LightningEvent::flash_intensity)
            .fold(0.0_f32, f32::max);

        // Color temperature to RGB approximation + ozone twilight warmth
        let sun_elev = ephem.sun_elevation_deg;
        let sunset_f = ((1.0 - ((sun_elev - 2.0) / 22.0).clamp(0.0, 1.0))
            * ((sun_elev + 10.0) / 14.0).clamp(0.0, 1.0))
            .clamp(0.0, 1.0);
        let day_f = ((sun_elev + 4.0) / 18.0).clamp(0.0, 1.0);
        let style_p = self.artistic_style.shader_params();
        let anime_pink = style_p[2];

        let sun_color = [
            (1.0 + sunset_f * 0.12).min(1.15),
            (0.95 - sunset_f * 0.42).clamp(0.32, 1.0),
            (0.88 - sunset_f * 0.62 + anime_pink * sunset_f * 0.14).clamp(0.16, 1.0),
        ];

        // Sky color responds to day/sunset/night, cloud overcast desaturation, and artistic style
        let clear_day_sky = [0.24, 0.56, 0.96];
        let sunset_sky = [
            0.94,
            0.44 + anime_pink * 0.08,
            0.34 + anime_pink * 0.36,
        ];
        let night_sky = [0.04, 0.07, 0.16];
        let overcast_sky = [0.42, 0.46, 0.52];
        let mut sky = [0.0_f32; 3];
        for i in 0..3 {
            let base = night_sky[i] * (1.0 - day_f)
                + (clear_day_sky[i] * (1.0 - sunset_f) + sunset_sky[i] * sunset_f) * day_f;
            sky[i] = base * (1.0 - effective_cov * 0.58)
                + overcast_sky[i] * day_f * effective_cov * 0.58
                + flash * 0.18;
        }
        let ground = [
            (0.16 * day_f + 0.025) * (1.0 - self.global_wetness * 0.25),
            (0.15 * day_f + 0.025) * (1.0 - self.global_wetness * 0.25),
            (0.14 * day_f + 0.032) * (1.0 - self.global_wetness * 0.20),
        ];

        let sun_intensity_occluded =
            (ephem.sun_intensity * 3.4 * cloud_transmittance + flash * 0.65).max(0.0);
        // Star visibility modulated by sun elevation, cloud coverage, light pollution & fog (WS036)
        let star_vis = ephem.star_visibility
            * (1.0 - effective_cov * 0.88).max(0.0)
            * (1.0 - self.light_pollution_01 * 0.65).max(0.0)
            * (1.0 - (w.fog_density * 6.0).clamp(0.0, 0.9));

        let sky_sh_l0 = [
            sky[0] * (0.55 + 0.45 * cloud_transmittance) + ephem.moon_intensity * 0.18,
            sky[1] * (0.55 + 0.45 * cloud_transmittance) + ephem.moon_intensity * 0.22,
            sky[2] * (0.55 + 0.45 * cloud_transmittance) + ephem.moon_intensity * 0.30,
        ];

        UnifiedEnvironmentLightOutput {
            sun_direction: ephem.sun_direction,
            sun_color_linear: sun_color,
            sun_intensity_occluded,
            moon_direction: ephem.moon_direction,
            moon_intensity: ephem.moon_intensity * cloud_transmittance,
            lunar_phase_01: ephem.lunar_phase_01,
            sky_color: sky,
            ground_color: ground,
            cloud_transmittance,
            cloud_coverage: effective_cov,
            cloud_density: primary_cloud.density,
            cloud_silver_lining_g: primary_cloud.silver_lining_g,
            wind_xz: [
                w.wind_direction.x * w.wind_speed_mps,
                w.wind_direction.z * w.wind_speed_mps,
            ],
            global_wetness: self.global_wetness,
            global_puddles: self.global_puddles,
            global_snow: self.global_snow,
            fog_density: w.fog_density,
            lightning_flash: flash,
            star_visibility: star_vis.clamp(0.0, 1.0),
            sidereal_angle_rad: ephem.sidereal_angle_rad,
            milky_way_intensity: self.milky_way_intensity * star_vis,
            artistic_style_params: style_p,
            cloud_raymarch_steps: self.quality_profile.cloud_raymarch_steps(),
            sky_irradiance_sh_l0: sky_sh_l0,
        }
    }

    /// Advance weather interpolation, astronomical clock, timeline, events, lightning decay, and surface accumulation.
    pub fn step(&mut self, dt_s: f32) {
        let dt = dt_s.max(0.0);
        let prev_day = self.clock.day_of_year;
        self.elapsed_s += dt;
        self.clock.step(dt);

        // Advance optional keyframed WeatherTimeline (WS081 / WS147)
        if let Some(ref mut tl) = self.timeline {
            if !tl.keyframes.is_empty() {
                tl.cursor_s += dt;
                let max_t = tl.keyframes.last().map(|k| k.time_s).unwrap_or(0.0);
                if tl.looping && max_t > 0.0 && tl.cursor_s > max_t {
                    tl.cursor_s %= max_t;
                }
                if let Some(kf) = tl.keyframes.iter().rev().find(|k| k.time_s <= tl.cursor_s) {
                    let mut target = WeatherState::from_preset(kf.preset);
                    if let Some(cov) = kf.cloud_coverage_override {
                        target.cloud_coverage = cov.clamp(0.0, 1.0);
                    }
                    self.target_weather = target;
                }
            }
        }

        let alpha = (self.transition_speed * dt).clamp(0.0, 1.0);
        self.global_weather = self.global_weather.lerp(&self.target_weather, alpha);

        // Emit canonical EnvironmentEvents (WS007)
        let ephem = self.clock.evaluate_ephemeris();
        if self.clock.day_of_year != prev_day {
            self.events.push(EnvironmentEvent::DayStarted {
                day_of_year: self.clock.day_of_year,
            });
        }
        if self.last_sun_elev_deg <= 0.0 && ephem.sun_elevation_deg > 0.0 {
            self.events.push(EnvironmentEvent::Sunrise {
                hour: self.clock.time_of_day_hours,
            });
        } else if self.last_sun_elev_deg >= 0.0 && ephem.sun_elevation_deg < 0.0 {
            self.events.push(EnvironmentEvent::Sunset {
                hour: self.clock.time_of_day_hours,
            });
            self.events.push(EnvironmentEvent::NightStarted {
                hour: self.clock.time_of_day_hours,
            });
        }
        self.last_sun_elev_deg = ephem.sun_elevation_deg;

        let rain_now = self.global_weather.rain_intensity > 0.08;
        if rain_now && !self.last_rain_active {
            self.events.push(EnvironmentEvent::RainStarted {
                intensity: self.global_weather.rain_intensity,
            });
        } else if !rain_now && self.last_rain_active {
            self.events.push(EnvironmentEvent::RainStopped);
        }
        self.last_rain_active = rain_now;

        let snow_now = self.global_weather.snow_intensity > 0.08;
        if snow_now && !self.last_snow_active {
            self.events.push(EnvironmentEvent::SnowStarted {
                intensity: self.global_weather.snow_intensity,
            });
        }
        self.last_snow_active = snow_now;

        let storm_now = self.global_weather.preset == WeatherPreset::Thunderstorm
            || (self.global_weather.rain_intensity > 0.75 && self.global_weather.wind_speed_mps > 14.0);
        if storm_now && !self.last_storm_active {
            self.events.push(EnvironmentEvent::StormStarted {
                severity: self.global_weather.rain_intensity,
            });
        }
        self.last_storm_active = storm_now;

        for l in &mut self.active_lightning {
            l.age_s += dt;
        }
        self.active_lightning.retain(|l| l.age_s < 15.0);

        // Update global wetness/puddles/snow scalars smoothly (WS117–WS123)
        let rain = self.global_weather.rain_intensity;
        let snow = self.global_weather.snow_intensity;
        let temp = self.global_weather.temperature_c;
        if rain > 0.01 {
            self.global_wetness = (self.global_wetness + rain * 0.10 * dt).clamp(0.0, 1.0);
            if self.global_wetness > 0.55 {
                self.global_puddles = (self.global_puddles + rain * 0.06 * dt).clamp(0.0, 1.0);
            }
        } else {
            let evap = (0.018 + temp.max(0.0) * 0.0018) * dt;
            self.global_puddles = (self.global_puddles - evap * 0.9).max(0.0);
            self.global_wetness = (self.global_wetness - evap).max(0.0);
        }
        if snow > 0.01 && temp <= 1.0 {
            self.global_snow = (self.global_snow + snow * 0.05 * dt).clamp(0.0, 1.0);
        } else if temp > 1.5 {
            self.global_snow = (self.global_snow - 0.02 * (temp - 1.5) * dt).max(0.0);
            if self.global_snow > 0.0 {
                self.global_wetness = (self.global_wetness + 0.02 * dt).min(0.85);
            }
        }
        for cell in self.surface_cells.values_mut() {
            cell.temperature_c = temp;
            if rain > 0.01 {
                cell.wetness = (cell.wetness + rain * 0.12 * dt).clamp(0.0, 1.0);
                if cell.wetness > 0.65 {
                    cell.puddle_depth_m = (cell.puddle_depth_m + rain * 0.002 * dt).min(0.04);
                }
            } else {
                let evap = (0.02 + (temp.max(0.0) * 0.002)) * dt;
                cell.puddle_depth_m = (cell.puddle_depth_m - evap * 0.01).max(0.0);
                cell.wetness = (cell.wetness - evap).max(0.0);
            }
            if snow > 0.01 && temp <= 1.0 {
                cell.snow_depth_m = (cell.snow_depth_m + snow * 0.004 * dt).min(0.5);
            } else if temp > 1.5 {
                cell.snow_depth_m = (cell.snow_depth_m - 0.003 * (temp - 1.5) * dt).max(0.0);
            }
            if temp < 0.0 && cell.wetness > 0.25 {
                cell.ice_layer = (cell.ice_layer + 0.08 * dt).min(1.0);
            } else if temp > 1.0 {
                cell.ice_layer = (cell.ice_layer - 0.05 * dt).max(0.0);
            }
        }
    }

    /// Query 3D wind vector (m/s) including altitude profile, gusts, vortices, and indoor shelter attenuation.
    pub fn sample_wind(&self, pos: Vec3) -> Vec3 {
        let exposure = self.outdoor_exposure_at(pos);
        if exposure <= 1e-4 {
            return Vec3::ZERO;
        }
        let alt_factor = 1.0 + (pos.y.max(0.0) / 50.0).min(1.2);
        let gust = 1.0
            + self.global_weather.gust_intensity
                * 0.5
                * (self.elapsed_s * 1.7 + pos.x * 0.07 + pos.z * 0.05).sin();
        let mut wind = self.global_weather.wind_direction
            * self.global_weather.wind_speed_mps
            * alt_factor
            * gust;

        for v in &self.vortices {
            let rel = pos - v.center;
            let dist = rel.length();
            if dist > 1e-3 && dist < v.radius_m {
                let falloff = 1.0 - dist / v.radius_m;
                let tangent = Vec3::new(-rel.z, 0.0, rel.x).normalize_or_zero();
                wind += tangent * v.swirl_speed_mps * falloff;
            }
        }
        // Approximate urban street-canyon shielding / Venturi channeling (WS092)
        for ch in &self.urban_wind_channels {
            if ch.contains(pos) {
                let speed = wind.length() * ch.speed_multiplier.max(0.0);
                let dir = ch.channel_direction.normalize_or_zero();
                if dir.length_squared() > 0.5 {
                    wind = wind.normalize_or_zero().lerp(dir, 0.65).normalize_or_zero() * speed;
                } else {
                    wind *= ch.speed_multiplier.max(0.0);
                }
            }
        }
        wind * exposure
    }

    pub fn outdoor_exposure_at(&self, pos: Vec3) -> f32 {
        let mut exposure = 1.0_f32;
        for s in &self.shelters {
            if s.contains(pos) {
                exposure = exposure.min(s.breach_exposure.clamp(0.0, 1.0));
            }
        }
        exposure
    }

    /// Sample the complete `EnvironmentSample` at any 3D world point (used by Materials, Audio, Physics, VFX).
    pub fn sample_environment_at(&self, pos: Vec3) -> EnvironmentSample {
        let mut weather = self.global_weather;
        let mut best_prio = i32::MIN;
        for vol in &self.weather_volumes {
            let w = vol.weight_at(pos);
            if w > 0.0 && vol.priority >= best_prio {
                best_prio = vol.priority;
                weather = weather.lerp(&vol.state, w);
            }
        }
        let exposure = self.outdoor_exposure_at(pos);
        let ephem = self.clock.evaluate_ephemeris();
        let flash = self
            .active_lightning
            .iter()
            .map(LightningEvent::flash_intensity)
            .fold(0.0_f32, f32::max);

        EnvironmentSample {
            rain_intensity: weather.rain_intensity * exposure,
            snow_intensity: weather.snow_intensity * exposure,
            wind_vector_mps: self.sample_wind(pos),
            temperature_c: weather.temperature_c,
            humidity: weather.humidity,
            visibility_m: weather.visibility_m,
            sun_direction: ephem.sun_direction,
            sun_intensity: ephem.sun_intensity,
            lightning_flash: flash,
            outdoor_exposure: exposure,
        }
    }

    /// Touch or query the persistent surface accumulation state for the spatial cell containing `pos`.
    pub fn surface_state_at_mut(&mut self, pos: Vec3) -> &mut SurfaceDynamicState {
        let key = (
            (pos.x / self.cell_size_m).floor() as i32,
            (pos.z / self.cell_size_m).floor() as i32,
        );
        self.surface_cells.entry(key).or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_weather_shelter_lightning_thunder_and_accumulation() {
        let mut env = EnvironmentEngine::default();
        env.set_weather_preset(WeatherPreset::Thunderstorm, true);
        env.shelters.push(IndoorShelterVolume {
            name: "InteriorRoom".into(),
            min: Vec3::new(-5.0, 0.0, -5.0),
            max: Vec3::new(5.0, 4.0, 5.0),
            breach_exposure: 0.0,
        });

        let outdoor = env.sample_environment_at(Vec3::new(20.0, 1.0, 0.0));
        let indoor = env.sample_environment_at(Vec3::new(0.0, 1.0, 0.0));
        assert!(outdoor.rain_intensity > 0.8);
        assert_eq!(indoor.rain_intensity, 0.0);
        assert_eq!(indoor.wind_vector_mps, Vec3::ZERO);

        // Shattering a window breaches the shelter
        env.shelters[0].breach_exposure = 0.45;
        let breached = env.sample_environment_at(Vec3::new(0.0, 1.0, 0.0));
        assert!(breached.rain_intensity > 0.35);

        // Lightning flash + physical thunder delay (686m / 343m/s = 2.0s)
        let bolt = env.trigger_lightning(Vec3::new(686.0, 0.0, 0.0), 4.0);
        assert!((bolt.thunder_delay_s(Vec3::ZERO) - 2.0).abs() < 1e-3);
        assert!(env.sample_environment_at(Vec3::ZERO).lightning_flash > 3.5);

        // Surface wetness & puddles accumulate over time
        let _ = env.surface_state_at_mut(Vec3::new(20.0, 0.0, 0.0));
        for _ in 0..10 {
            env.step(1.0);
        }
        let s = *env.surface_state_at_mut(Vec3::new(20.0, 0.0, 0.0));
        assert!(s.wetness > 0.8);
        assert!(s.puddle_depth_m > 0.0);
    }

    #[test]
    fn m58_environment_presets_clouds_events_snapshot_and_lighting_bridge() {
        let mut env = EnvironmentEngine::default();
        assert_eq!(WeatherPreset::all().len(), 19);
        assert_eq!(CloudType::all().len(), 10);
        assert_eq!(ArtisticEnvironmentStyle::all().len(), 10);

        // Cloud occlusion reduces direct solar irradiance (WS067)
        env.clock.time_of_day_hours = 12.5;
        env.set_weather_preset(WeatherPreset::Clear, true);
        let clear_bridge = env.evaluate_lighting_bridge();
        env.set_weather_preset(WeatherPreset::Thunderstorm, true);
        let storm_bridge = env.evaluate_lighting_bridge();
        assert!(
            storm_bridge.sun_intensity_occluded < clear_bridge.sun_intensity_occluded * 0.65,
            "overcast thunderstorm must meaningfully occlude direct solar irradiance"
        );
        assert!(storm_bridge.cloud_transmittance < clear_bridge.cloud_transmittance);

        // Rain & storm events + global wetness/puddle accumulation + drying
        for _ in 0..12 {
            env.step(1.0);
        }
        let events = env.drain_events();
        assert!(events.iter().any(|e| matches!(e, EnvironmentEvent::RainStarted { .. })));
        assert!(env.global_wetness > 0.7);
        assert!(env.global_puddles > 0.1);

        // Surface physics friction response drops when wet/icy (WS126)
        let phys_resp = SurfaceWeatherPhysicsResponse::from_surface(&SurfaceDynamicState {
            wetness: 0.9,
            puddle_depth_m: 0.02,
            snow_depth_m: 0.0,
            ice_layer: 0.5,
            temperature_c: -1.0,
            ..Default::default()
        });
        assert!(phys_resp.friction_multiplier < 0.5);

        // Deterministic snapshot round-trip (WS008 / WS085)
        let snap = env.snapshot();
        let json = serde_json::to_string(&snap).expect("serialize EnvironmentSnapshot");
        let parsed: EnvironmentSnapshot = serde_json::from_str(&json).expect("deserialize");
        let mut env2 = EnvironmentEngine::default();
        env2.restore_snapshot(&parsed);
        assert_eq!(env2.deterministic_seed, env.deterministic_seed);
        assert_eq!(env2.artistic_style, env.artistic_style);
        assert_eq!(env2.cloud_layers.len(), env.cloud_layers.len());
    }
}
