//! Advanced Multi-Domain Time, Earth & Custom Fantasy Calendars, Astronomical/Fantasy Sky,
//! Moving Weather Fronts, Regional Climates, Altitude Snowline & Accessibility (`engine_world::time_climate`).
//!
//! Complements `engine_world::environment` without duplicating `WeatherPreset`, `WeatherState`,
//! `WindField`, or `SurfaceAccumulationGrid`.

use crate::environment::{WeatherPreset, WeatherState};
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::f32::consts::TAU;

// ============================================================================
// 1. MULTI-DOMAIN TIME SYSTEM & LOCAL TIME DILATION (§5)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum TimeDomain {
    RealUnscaled,
    World,
    Gameplay,
    Physics,
    Animation,
    Cinematic,
    Ui,
    Audio,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimeDilationZone {
    pub id: String,
    pub center: [f32; 3],
    pub radius_m: f32,
    pub dilation: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimeDomainManager {
    pub paused_domains: BTreeMap<TimeDomain, bool>,
    pub domain_scales: BTreeMap<TimeDomain, f32>,
    pub elapsed_seconds: BTreeMap<TimeDomain, f64>,
    pub local_dilation_zones: Vec<TimeDilationZone>,
}

impl Default for TimeDomainManager {
    fn default() -> Self {
        let mut scales = BTreeMap::new();
        for d in [
            TimeDomain::RealUnscaled,
            TimeDomain::World,
            TimeDomain::Gameplay,
            TimeDomain::Physics,
            TimeDomain::Animation,
            TimeDomain::Cinematic,
            TimeDomain::Ui,
            TimeDomain::Audio,
        ] {
            scales.insert(d, 1.0);
        }
        Self {
            paused_domains: BTreeMap::new(),
            domain_scales: scales,
            elapsed_seconds: BTreeMap::new(),
            local_dilation_zones: Vec::new(),
        }
    }
}

impl TimeDomainManager {
    pub fn set_scale(&mut self, domain: TimeDomain, scale: f32) {
        if domain != TimeDomain::RealUnscaled {
            self.domain_scales.insert(domain, scale.clamp(0.0, 1000.0));
        }
    }

    pub fn set_paused(&mut self, domain: TimeDomain, paused: bool) {
        if domain != TimeDomain::RealUnscaled {
            self.paused_domains.insert(domain, paused);
        }
    }

    /// Computes effective `dt` for a specific `TimeDomain` (respecting pause & scale independently).
    pub fn step_domain(&mut self, domain: TimeDomain, raw_dt: f32) -> f32 {
        let dt = raw_dt.max(0.0);
        if domain == TimeDomain::RealUnscaled {
            *self.elapsed_seconds.entry(domain).or_insert(0.0) += dt as f64;
            return dt;
        }
        if self.paused_domains.get(&domain).copied().unwrap_or(false) {
            return 0.0;
        }
        let scale = self.domain_scales.get(&domain).copied().unwrap_or(1.0);
        let eff = dt * scale;
        *self.elapsed_seconds.entry(domain).or_insert(0.0) += eff as f64;
        eff
    }

    /// Samples local spatial time dilation at `pos` (e.g., slow-motion ability bubble).
    pub fn local_dilation_at(&self, pos: Vec3) -> f32 {
        let mut factor = 1.0f32;
        for z in &self.local_dilation_zones {
            if Vec3::from_array(z.center).distance(pos) <= z.radius_m {
                factor *= z.dilation.clamp(0.0, 10.0);
            }
        }
        factor
    }
}

// ============================================================================
// 2. EARTH GREGORIAN & CUSTOM FANTASY CALENDAR SYSTEM (§6)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CalendarConfig {
    pub name: String,
    pub hours_per_day: u32,
    pub days_per_week: u32,
    pub month_names: Vec<String>,
    pub month_days: Vec<u32>,
    pub season_names: Vec<String>,
    pub enable_gregorian_leap_years: bool,
    /// Real seconds per 1 in-game day (e.g. 1200.0 = 20 real minutes, 86400.0 = 1:1 realtime).
    pub real_seconds_per_game_day: f64,
}

impl CalendarConfig {
    pub fn earth_gregorian(real_seconds_per_game_day: f64) -> Self {
        Self {
            name: "Earth Gregorian".into(),
            hours_per_day: 24,
            days_per_week: 7,
            month_names: vec![
                "January",
                "February",
                "March",
                "April",
                "May",
                "June",
                "July",
                "August",
                "September",
                "October",
                "November",
                "December",
            ]
            .into_iter()
            .map(String::from)
            .collect(),
            month_days: vec![31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31],
            season_names: vec!["Winter", "Spring", "Summer", "Autumn"]
                .into_iter()
                .map(String::from)
                .collect(),
            enable_gregorian_leap_years: true,
            real_seconds_per_game_day: real_seconds_per_game_day.max(1.0),
        }
    }

    /// Fantasy calendar example (§6): 30 hours/day, 10 months/year, 5 seasons!
    pub fn fantasy_custom() -> Self {
        Self {
            name: "Aethelgard 30h".into(),
            hours_per_day: 30,
            days_per_week: 8,
            month_names: (1..=10).map(|i| format!("MoonCycle_{}", i)).collect(),
            month_days: vec![36; 10],
            season_names: vec!["Bloom", "Highsun", "Ember", "Frostfall", "Voidtide"]
                .into_iter()
                .map(String::from)
                .collect(),
            enable_gregorian_leap_years: false,
            real_seconds_per_game_day: 1800.0,
        }
    }

    pub fn is_leap_year(&self, year: i32) -> bool {
        self.enable_gregorian_leap_years && (year % 4 == 0 && (year % 100 != 0 || year % 400 == 0))
    }

    pub fn days_in_month(&self, year: i32, month_idx: usize) -> u32 {
        let base = self.month_days.get(month_idx).copied().unwrap_or(30).max(1);
        if self.is_leap_year(year) && month_idx == 1 {
            base + 1
        } else {
            base
        }
    }

    pub fn days_in_year(&self, year: i32) -> u32 {
        (0..self.month_days.len())
            .map(|m| self.days_in_month(year, m))
            .sum::<u32>()
            .max(1)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorldClock {
    pub calendar: CalendarConfig,
    pub year: i32,
    pub month_idx: usize,  // 0-based
    pub day_of_month: u32, // 1-based
    pub hour_of_day: f64,  // 0.0..hours_per_day
}

impl WorldClock {
    pub fn new(
        calendar: CalendarConfig,
        year: i32,
        month_1based: u32,
        day_1based: u32,
        hour: f64,
    ) -> Self {
        let month_idx = (month_1based.saturating_sub(1) as usize)
            .min(calendar.month_days.len().saturating_sub(1));
        Self {
            calendar,
            year,
            month_idx,
            day_of_month: day_1based.max(1),
            hour_of_day: hour.max(0.0),
        }
    }

    /// Advances the clock by `game_hours` (supports sleep/time-skip & leap years cleanly!).
    pub fn advance_hours(&mut self, game_hours: f64) {
        if !game_hours.is_finite() || game_hours <= 0.0 {
            return;
        }
        let hpd = self.calendar.hours_per_day.max(1) as f64;
        self.hour_of_day += game_hours;
        while self.hour_of_day >= hpd {
            self.hour_of_day -= hpd;
            self.day_of_month += 1;
            let dim = self.calendar.days_in_month(self.year, self.month_idx);
            if self.day_of_month > dim {
                self.day_of_month = 1;
                self.month_idx += 1;
                if self.month_idx >= self.calendar.month_days.len() {
                    self.month_idx = 0;
                    self.year += 1;
                }
            }
        }
    }

    pub fn advance_real_seconds(&mut self, real_dt_sec: f64) {
        let hpd = self.calendar.hours_per_day.max(1) as f64;
        let hours = (real_dt_sec / self.calendar.real_seconds_per_game_day) * hpd;
        self.advance_hours(hours);
    }

    pub fn day_of_year(&self) -> u32 {
        let prev_days: u32 = (0..self.month_idx)
            .map(|m| self.calendar.days_in_month(self.year, m))
            .sum();
        prev_days + self.day_of_month
    }

    pub fn current_season_name(&self) -> &str {
        if self.calendar.season_names.is_empty() {
            return "Default";
        }
        let frac = (self.day_of_year().saturating_sub(1) as f32)
            / (self.calendar.days_in_year(self.year) as f32);
        let idx = ((frac * self.calendar.season_names.len() as f32).floor() as usize)
            .min(self.calendar.season_names.len() - 1);
        &self.calendar.season_names[idx]
    }
}

// ============================================================================
// 3. ASTRONOMICAL & MULTI-MOON FANTASY CELESTIAL SYSTEM (§7–§10)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DayPhase {
    DeepNight,
    AstronomicalTwilight,
    NauticalTwilight,
    CivilTwilight,
    GoldenHour,
    Daytime,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CelestialBody {
    pub name: String,
    pub is_sun: bool,
    pub orbital_period_days: f32,
    pub phase_offset: f32,
    pub color: [f32; 3],
    pub intensity: f32,
    pub apparent_radius_deg: f32,
    pub casts_shadows: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct SolarPosition {
    pub elevation_deg: f32,
    pub azimuth_deg: f32,
    pub direction: [f32; 3],
    pub phase: DayPhase,
}

/// Computes astronomical solar elevation, azimuth & DayPhase from latitude, day-of-year, hour & axial tilt (§9).
pub fn compute_solar_position(
    latitude_deg: f32,
    day_of_year: u32,
    days_in_year: u32,
    hour_fraction: f32, // 0.0..1.0 (0.5 = solar noon)
    axial_tilt_deg: f32,
) -> SolarPosition {
    let year_angle = TAU * ((day_of_year as f32 - 81.0) / days_in_year.max(1) as f32);
    let decl = (axial_tilt_deg.to_radians().sin() * year_angle.sin()).asin();
    let lat = latitude_deg.clamp(-89.9, 89.9).to_radians();
    let hour_angle = (hour_fraction - 0.5) * TAU;

    let sin_elev =
        (lat.sin() * decl.sin() + lat.cos() * decl.cos() * hour_angle.cos()).clamp(-1.0, 1.0);
    let elev = sin_elev.asin();
    let cos_az =
        ((decl.sin() - lat.sin() * sin_elev) / (lat.cos() * elev.cos()).max(1e-4)).clamp(-1.0, 1.0);
    let mut az = cos_az.acos();
    if hour_angle > 0.0 {
        az = TAU - az;
    }

    let elev_deg = elev.to_degrees();
    let phase = if elev_deg < -18.0 {
        DayPhase::DeepNight
    } else if elev_deg < -12.0 {
        DayPhase::AstronomicalTwilight
    } else if elev_deg < -6.0 {
        DayPhase::NauticalTwilight
    } else if elev_deg < 0.0 {
        DayPhase::CivilTwilight
    } else if elev_deg < 10.0 {
        DayPhase::GoldenHour
    } else {
        DayPhase::Daytime
    };

    let dir =
        Vec3::new(elev.cos() * az.sin(), elev.sin(), -elev.cos() * az.cos()).normalize_or_zero();
    SolarPosition {
        elevation_deg: elev_deg,
        azimuth_deg: az.to_degrees(),
        direction: dir.to_array(),
        phase,
    }
}

/// Computes moon illumination phase (`0.0` = New Moon, `0.5` = Full Moon, `1.0` = New Moon) for any moon.
pub fn compute_moon_phase(total_days: f32, body: &CelestialBody) -> f32 {
    let p = body.orbital_period_days.max(0.1);
    ((total_days / p + body.phase_offset) % 1.0 + 1.0) % 1.0
}

// ============================================================================
// 4. MOVING WEATHER FRONTS, ALTITUDE SNOWLINE, CLIMATE & ACCESSIBILITY (§12–§15, §41)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WeatherFront {
    pub id: String,
    pub position: [f32; 3],
    pub velocity_mps: [f32; 3],
    pub radius_m: f32,
    pub falloff_m: f32,
    pub state: WeatherState,
}

impl WeatherFront {
    pub fn tick(&mut self, dt: f32) {
        self.position[0] += self.velocity_mps[0] * dt;
        self.position[1] += self.velocity_mps[1] * dt;
        self.position[2] += self.velocity_mps[2] * dt;
    }

    /// Smooth `0.0..=1.0` blend weight of this moving front at `world_pos`.
    pub fn weight_at(&self, world_pos: Vec3) -> f32 {
        let d = Vec3::new(
            self.position[0] - world_pos.x,
            0.0,
            self.position[2] - world_pos.z,
        )
        .length();
        if d <= self.radius_m {
            1.0
        } else if d >= self.radius_m + self.falloff_m.max(1.0) {
            0.0
        } else {
            let t = (d - self.radius_m) / self.falloff_m.max(1.0);
            1.0 - (t * t * (3.0 - 2.0 * t))
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnvironmentAccessibility {
    pub disable_intense_lightning_flashes: bool,
    pub disable_camera_rain_droplets: bool,
    pub disable_weather_camera_shake: bool,
    pub thunder_volume_scale: f32,
}

impl Default for EnvironmentAccessibility {
    fn default() -> Self {
        Self {
            disable_intense_lightning_flashes: false,
            disable_camera_rain_droplets: false,
            disable_weather_camera_shake: false,
            thunder_volume_scale: 1.0,
        }
    }
}

/// Complete serializable World Environment Director (Time + Calendar + Celestials + Fronts + Altitude Snowline + Accessibility).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorldEnvironmentDirector {
    pub clock: WorldClock,
    pub latitude_deg: f32,
    pub axial_tilt_deg: f32,
    pub base_weather: WeatherState,
    pub snowline_altitude_m: f32,
    pub fronts: Vec<WeatherFront>,
    pub celestials: Vec<CelestialBody>,
    pub accessibility: EnvironmentAccessibility,
}

impl Default for WorldEnvironmentDirector {
    fn default() -> Self {
        Self::palermo_mediterranean()
    }
}

impl WorldEnvironmentDirector {
    pub fn palermo_mediterranean() -> Self {
        Self {
            clock: WorldClock::new(CalendarConfig::earth_gregorian(1200.0), 2026, 8, 15, 18.5),
            latitude_deg: 38.1157,
            axial_tilt_deg: 23.44,
            base_weather: WeatherState::from_preset(WeatherPreset::Clear),
            snowline_altitude_m: 1500.0,
            fronts: Vec::new(),
            celestials: vec![
                CelestialBody {
                    name: "Sun".into(),
                    is_sun: true,
                    orbital_period_days: 365.25,
                    phase_offset: 0.0,
                    color: [1.0, 0.95, 0.85],
                    intensity: 1.0,
                    apparent_radius_deg: 0.53,
                    casts_shadows: true,
                },
                CelestialBody {
                    name: "Moon".into(),
                    is_sun: false,
                    orbital_period_days: 29.53,
                    phase_offset: 0.25,
                    color: [0.75, 0.82, 1.0],
                    intensity: 0.18,
                    apparent_radius_deg: 0.52,
                    casts_shadows: false,
                },
            ],
            accessibility: EnvironmentAccessibility::default(),
        }
    }

    pub fn tick(&mut self, world_dt_sec: f32) {
        self.clock.advance_real_seconds(world_dt_sec as f64);
        for f in &mut self.fronts {
            f.tick(world_dt_sec);
        }
    }

    /// Samples localized weather at `world_pos`: blends moving `WeatherFront`s AND converts rain -> snow above `snowline_altitude_m` (§15, §32)!
    pub fn sample_weather_at(&self, world_pos: Vec3) -> WeatherState {
        let mut out = self.base_weather;
        for f in &self.fronts {
            let w = f.weight_at(world_pos);
            if w > 0.001 {
                let lerp = |a: f32, b: f32| a + (b - a) * w;
                out.cloud_coverage = lerp(out.cloud_coverage, f.state.cloud_coverage);
                out.rain_intensity = lerp(out.rain_intensity, f.state.rain_intensity);
                out.snow_intensity = lerp(out.snow_intensity, f.state.snow_intensity);
                out.fog_density = lerp(out.fog_density, f.state.fog_density);
                out.wind_speed_mps = lerp(out.wind_speed_mps, f.state.wind_speed_mps);
                out.temperature_c = lerp(out.temperature_c, f.state.temperature_c);
            }
        }
        // Altitude lapse rate (-6.5 C per 1000m) & snowline conversion
        let alt_km = (world_pos.y / 1000.0).max(0.0);
        out.temperature_c -= alt_km * 6.5;
        if world_pos.y >= self.snowline_altitude_m && out.rain_intensity > 0.0 {
            out.snow_intensity = (out.snow_intensity + out.rain_intensity).min(1.0);
            out.rain_intensity = 0.0;
        }
        out
    }

    pub fn current_solar_position(&self) -> SolarPosition {
        let hpd = self.clock.calendar.hours_per_day.max(1) as f32;
        compute_solar_position(
            self.latitude_deg,
            self.clock.day_of_year(),
            self.clock.calendar.days_in_year(self.clock.year),
            (self.clock.hour_of_day as f32) / hpd,
            self.axial_tilt_deg,
        )
    }
}

// ============================================================================
// 5. ALL 8 MANDATORY DEMOS (1–8 §44) & STRESS BENCHMARK
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    /// Demos 1, 6, 7: Day/Night Astronomical Cycle (Palermo + Polar Midnight Sun), Leap Years & Fantasy 30h/2-Moon World.
    #[test]
    fn test_demos_1_6_7_time_domains_calendars_astronomy_and_fantasy_world() {
        // Multi-domain time: World paused during cutscene while UI runs at 1.0x!
        let mut tdm = TimeDomainManager::default();
        tdm.set_paused(TimeDomain::World, true);
        tdm.set_scale(TimeDomain::Gameplay, 0.25); // Slow-mo
        assert_eq!(tdm.step_domain(TimeDomain::World, 0.016), 0.0);
        assert!((tdm.step_domain(TimeDomain::Ui, 0.016) - 0.016).abs() < 1e-6);
        assert!((tdm.step_domain(TimeDomain::Gameplay, 0.016) - 0.004).abs() < 1e-6);

        // Leap year check: 2024 Feb 28 + 24h -> Feb 29; 2025 Feb 28 + 24h -> Mar 1
        let mut c2024 = WorldClock::new(CalendarConfig::earth_gregorian(1200.0), 2024, 2, 28, 12.0);
        c2024.advance_hours(24.0);
        assert_eq!((c2024.month_idx, c2024.day_of_month), (1, 29));
        let mut c2025 = WorldClock::new(CalendarConfig::earth_gregorian(1200.0), 2025, 2, 28, 12.0);
        c2025.advance_hours(24.0);
        assert_eq!((c2025.month_idx, c2025.day_of_month), (2, 1));

        // Astronomical check: Palermo summer noon sun is high (>60 deg), polar summer midnight sun > 0 deg!
        let palermo_noon = compute_solar_position(38.12, 172, 365, 0.5, 23.44);
        assert!(palermo_noon.elevation_deg > 65.0 && palermo_noon.phase == DayPhase::Daytime);
        let arctic_midnight = compute_solar_position(78.0, 172, 365, 0.0, 23.44);
        assert!(
            arctic_midnight.elevation_deg > 0.0,
            "Arctic summer solstice must exhibit Midnight Sun"
        );

        // Demo 6: Fantasy 30h calendar with 2 red moons & 5 seasons
        let mut fantasy = WorldClock::new(CalendarConfig::fantasy_custom(), 1000, 1, 1, 29.0);
        fantasy.advance_hours(2.0);
        assert_eq!(fantasy.day_of_month, 2);
        assert!((fantasy.hour_of_day - 1.0).abs() < 1e-4);
        let red_moon_a = CelestialBody {
            name: "CrimsonA".into(),
            is_sun: false,
            orbital_period_days: 14.0,
            phase_offset: 0.0,
            color: [1.0, 0.2, 0.2],
            intensity: 0.3,
            apparent_radius_deg: 1.5,
            casts_shadows: false,
        };
        let red_moon_b = CelestialBody {
            name: "CrimsonB".into(),
            is_sun: false,
            orbital_period_days: 40.0,
            phase_offset: 0.5,
            color: [0.9, 0.1, 0.3],
            intensity: 0.2,
            apparent_radius_deg: 0.9,
            casts_shadows: false,
        };
        assert!((compute_moon_phase(7.0, &red_moon_a) - 0.5).abs() < 1e-4);
        assert!(compute_moon_phase(7.0, &red_moon_b) > 0.6);
    }

    /// Demos 2, 3, 4, 5, 8: Moving Storm Front, Altitude Snowline (>1500m), Persistence Roundtrip & 10k-Sample Stress Test.
    #[test]
    fn test_demos_2_3_4_5_8_moving_fronts_snowline_persistence_and_stress() {
        let mut dir = WorldEnvironmentDirector::palermo_mediterranean();
        dir.fronts.push(WeatherFront {
            id: "med_storm_01".into(),
            position: [-1000.0, 0.0, 0.0],
            velocity_mps: [20.0, 0.0, 0.0],
            radius_m: 400.0,
            falloff_m: 300.0,
            state: WeatherState::from_preset(WeatherPreset::Thunderstorm),
        });

        // Initially clear at city center (0, 0, 0)
        assert!(dir.sample_weather_at(Vec3::ZERO).rain_intensity < 0.05);

        // Advance 50 seconds -> storm front moves +1000m right over the city!
        dir.tick(50.0);
        let city_w = dir.sample_weather_at(Vec3::ZERO);
        assert!(
            city_w.rain_intensity > 0.85,
            "Approaching storm front must drench city"
        );
        assert_eq!(city_w.snow_intensity, 0.0);

        // Same storm at mountain peak (y = 1800m >= 1500m snowline) -> converts rain into SNOW!
        let mtn_w = dir.sample_weather_at(Vec3::new(0.0, 1800.0, 0.0));
        assert_eq!(mtn_w.rain_intensity, 0.0);
        assert!(
            mtn_w.snow_intensity > 0.85,
            "Precipitation above 1500m must fall as snow"
        );

        // Persistence roundtrip (§36)
        let saved = serde_json::to_string(&dir).unwrap();
        let restored: WorldEnvironmentDirector = serde_json::from_str(&saved).unwrap();
        assert_eq!(restored.fronts.len(), 1);
        assert!((restored.fronts[0].position[0] - dir.fronts[0].position[0]).abs() < 1e-3);

        // Demo 8 Stress Test: 10,000 spatial weather samples across 20 active fronts
        for i in 1..20 {
            dir.fronts.push(WeatherFront {
                id: format!("front_{}", i),
                position: [i as f32 * 250.0, 0.0, (i % 5) as f32 * 200.0],
                velocity_mps: [5.0, 0.0, 2.0],
                radius_m: 150.0,
                falloff_m: 100.0,
                state: WeatherState::from_preset(WeatherPreset::Fog),
            });
        }
        let t0 = Instant::now();
        let mut accum = 0.0f32;
        for i in 0..10_000 {
            accum += dir
                .sample_weather_at(Vec3::new(
                    (i % 200) as f32 * 10.0,
                    (i % 20) as f32 * 100.0,
                    0.0,
                ))
                .rain_intensity;
        }
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        assert!(accum.is_finite());
        assert!(
            ms < 50.0,
            "10,000 localized weather samples over 20 fronts took {:.2}ms",
            ms
        );
    }
}
