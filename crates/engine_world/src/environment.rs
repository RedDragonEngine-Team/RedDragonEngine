//! Advanced Environment, Weather, Astronomical Cycle, Atmospheric Scattering,
//! 3D Wind Fields, Indoor Shelters, and Persistent Surface Accumulation Grid.

use engine_core::surface_material::{EnvironmentSample, SurfaceDynamicState};
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WeatherPreset {
    Clear,
    PartlyCloudy,
    Overcast,
    LightRain,
    HeavyRain,
    Thunderstorm,
    Hail,
    Snow,
    Fog,
    Sandstorm,
    MixedPrecipitation,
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
                if preset == WeatherPreset::LightRain {
                    base.cloud_coverage = 0.72;
                    base.rain_intensity = 0.35;
                    base.humidity = 0.80;
                    base.visibility_m = 6_000.0;
                } else if preset == WeatherPreset::HeavyRain {
                    base.cloud_coverage = 0.92;
                    base.rain_intensity = 0.85;
                    base.humidity = 0.92;
                    base.visibility_m = 2_000.0;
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

        SkyEphemeris {
            sun_direction: sun_dir,
            moon_direction: -sun_dir,
            sun_elevation_deg: elev_deg,
            sun_intensity,
            color_temperature_k,
            star_visibility,
            rayleigh_beta: Vec3::new(5.8e-6, 13.5e-6, 33.1e-6),
            mie_beta: 21e-6,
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

/// Unified Environment & Weather Engine with 3D Wind Field, Lightning/Thunder, Shelters, and Surface Accumulation Grid.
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
        }
    }
}

impl EnvironmentEngine {
    pub fn set_weather_preset(&mut self, preset: WeatherPreset, instant: bool) {
        self.target_weather = WeatherState::from_preset(preset);
        if instant {
            self.global_weather = self.target_weather;
        }
    }

    pub fn trigger_lightning(&mut self, strike_pos: Vec3, peak_intensity: f32) -> LightningEvent {
        let ev = LightningEvent {
            strike_pos,
            age_s: 0.0,
            peak_intensity: peak_intensity.max(0.1),
        };
        self.active_lightning.push(ev);
        ev
    }

    /// Advance weather interpolation, astronomical clock, lightning decay, and surface accumulation.
    pub fn step(&mut self, dt_s: f32) {
        let dt = dt_s.max(0.0);
        self.elapsed_s += dt;
        self.clock.step(dt);
        let alpha = (self.transition_speed * dt).clamp(0.0, 1.0);
        self.global_weather = self.global_weather.lerp(&self.target_weather, alpha);

        for l in &mut self.active_lightning {
            l.age_s += dt;
        }
        self.active_lightning.retain(|l| l.age_s < 15.0);

        // Update tracked surface accumulation cells (wetness, puddles, snow, ice, evaporation).
        let rain = self.global_weather.rain_intensity;
        let snow = self.global_weather.snow_intensity;
        let temp = self.global_weather.temperature_c;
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
}
