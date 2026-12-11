//! Fixed-Timestep Accumulator, Gravity/Wind/Fluid Environmental Volumes & Physics Telemetry (`engine_physics::simulation`).

use crate::materials::{AIR_DENSITY_KG_M3, STANDARD_GRAVITY_M_S2, WATER_DENSITY_KG_M3};
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

// ============================================================================
// 1. FIXED TIMESTEP ACCUMULATOR (30 / 60 / 120 / 144 FPS CONSISTENT)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FixedTimestepClock {
    pub fixed_dt: f32,
    pub max_catchup_steps: u32,
    pub time_scale: f32,
    pub paused: bool,
    accumulator: f32,
    pub total_steps: u64,
}

impl Default for FixedTimestepClock {
    fn default() -> Self {
        Self {
            fixed_dt: 1.0 / 60.0,
            max_catchup_steps: 4,
            time_scale: 1.0,
            paused: false,
            accumulator: 0.0,
            total_steps: 0,
        }
    }
}

impl FixedTimestepClock {
    /// Feeds variable render `frame_dt` and returns `(steps_to_run, render_interpolation_alpha)`.
    /// Clamps catch-up steps to `max_catchup_steps` to prevent spiral-of-death stalls!
    pub fn advance(&mut self, frame_dt: f32) -> (u32, f32) {
        if self.paused || !frame_dt.is_finite() || frame_dt <= 0.0 {
            return (
                0,
                (self.accumulator / self.fixed_dt.max(1e-5)).clamp(0.0, 1.0),
            );
        }
        let max_dt = self.fixed_dt * self.max_catchup_steps.max(1) as f32;
        let scaled = (frame_dt * self.time_scale.max(0.0)).min(max_dt);
        self.accumulator += scaled;

        let mut steps = 0u32;
        while self.accumulator >= self.fixed_dt && steps < self.max_catchup_steps {
            self.accumulator -= self.fixed_dt;
            steps += 1;
            self.total_steps += 1;
        }
        let alpha = (self.accumulator / self.fixed_dt.max(1e-5)).clamp(0.0, 1.0);
        (steps, alpha)
    }

    /// Executes exactly 1 deterministic physics step even while paused (Editor Step-Forward).
    pub fn single_step(&mut self) -> f32 {
        self.total_steps += 1;
        self.fixed_dt
    }
}

// ============================================================================
// 2. GRAVITY, WIND & FLUID VOLUMES (COMPOSABLE & DETERMINISTIC PRIORITY)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum GravityFieldKind {
    Directional(Vec3),
    RadialPoint {
        center: Vec3,
        surface_gravity: f32,
        reference_radius: f32,
    },
    ZeroGravity,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GravityVolume {
    pub name: String,
    pub priority: i32,
    pub min: Vec3,
    pub max: Vec3,
    pub field: GravityFieldKind,
}

impl GravityVolume {
    pub fn contains(&self, p: Vec3) -> bool {
        p.x >= self.min.x
            && p.x <= self.max.x
            && p.y >= self.min.y
            && p.y <= self.max.y
            && p.z >= self.min.z
            && p.z <= self.max.z
    }

    pub fn sample_accel(&self, p: Vec3) -> Vec3 {
        match self.field {
            GravityFieldKind::Directional(g) => g,
            GravityFieldKind::ZeroGravity => Vec3::ZERO,
            GravityFieldKind::RadialPoint {
                center,
                surface_gravity,
                reference_radius,
            } => {
                let to_center = center - p;
                let dist = to_center.length().max(0.25);
                let r = reference_radius.max(0.5);
                let mag = surface_gravity * (r * r) / (dist * dist).max(r * r * 0.25);
                (to_center / dist) * mag
            }
        }
    }
}

/// Evaluates deterministic gravity acceleration at `pos` across overlapping `volumes` (highest priority wins).
pub fn evaluate_gravity_at(pos: Vec3, global_gravity: Vec3, volumes: &[GravityVolume]) -> Vec3 {
    volumes
        .iter()
        .filter(|v| v.contains(pos))
        .max_by_key(|v| v.priority)
        .map(|v| v.sample_accel(pos))
        .unwrap_or(global_gravity)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindVolume {
    pub direction: Vec3,
    pub base_speed_m_s: f32,
    pub gust_amplitude_m_s: f32,
    pub gust_frequency_hz: f32,
    pub drag_coefficient: f32,
}

impl WindVolume {
    /// Computes aerodynamic drag force in Newtons: `F = 0.5 * rho_air * Cd * A * |v_rel| * v_rel`.
    pub fn aerodynamic_force(&self, body_vel: Vec3, cross_section_m2: f32, time_s: f32) -> Vec3 {
        let dir = self.direction.normalize_or_zero();
        let gust = (time_s * self.gust_frequency_hz * std::f32::consts::TAU).sin()
            * self.gust_amplitude_m_s;
        let wind_vel = dir * (self.base_speed_m_s + gust).max(0.0);
        let rel = wind_vel - body_vel;
        let speed = rel.length();
        0.5 * AIR_DENSITY_KG_M3 * self.drag_coefficient * cross_section_m2.max(0.01) * speed * rel
    }
}

/// Physically based fluid volume applying Archimedes buoyancy (`F = rho_fluid * V_sub * g`)
/// and hydrodynamic linear/angular drag WITHOUT modifying body mass!
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FluidVolume {
    pub surface_y: f32,
    pub fluid_density_kg_m3: f32,
    pub current_velocity: Vec3,
    pub linear_drag: f32,
    pub angular_drag: f32,
}

impl Default for FluidVolume {
    fn default() -> Self {
        Self {
            surface_y: 0.0,
            fluid_density_kg_m3: WATER_DENSITY_KG_M3,
            current_velocity: Vec3::ZERO,
            linear_drag: 1.8,
            angular_drag: 1.2,
        }
    }
}

impl FluidVolume {
    /// Returns `(buoyancy_plus_drag_force_N, submerged_fraction_0_to_1)` for a body of `volume_m3` & `half_height`.
    pub fn compute_forces(
        &self,
        body_y: f32,
        half_height: f32,
        volume_m3: f32,
        body_vel: Vec3,
    ) -> (Vec3, f32) {
        let bottom = body_y - half_height.max(0.05);
        let top = body_y + half_height.max(0.05);
        if bottom >= self.surface_y {
            return (Vec3::ZERO, 0.0);
        }
        let submerged = ((self.surface_y - bottom) / (top - bottom)).clamp(0.0, 1.0);
        let displaced_mass = self.fluid_density_kg_m3 * (volume_m3.max(1e-5) * submerged);
        let buoyancy = Vec3::Y * (displaced_mass * STANDARD_GRAVITY_M_S2);
        let rel_vel = self.current_velocity - body_vel;
        let drag = rel_vel * (self.linear_drag * submerged * displaced_mass.sqrt().max(1.0));
        (buoyancy + drag, submerged)
    }
}

// ============================================================================
// 3. PHYSICS TELEMETRY & PERCENTILES
// ============================================================================

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PhysicsTelemetry {
    pub active_bodies: usize,
    pub sleeping_bodies: usize,
    pub collider_count: usize,
    pub joint_count: usize,
    pub fragment_count: usize,
    pub last_step_ms: f64,
    #[serde(skip)]
    step_history_ms: VecDeque<f64>,
}

impl PhysicsTelemetry {
    pub fn record_step(&mut self, step_ms: f64) {
        self.last_step_ms = step_ms;
        if self.step_history_ms.len() >= 240 {
            self.step_history_ms.pop_front();
        }
        self.step_history_ms.push_back(step_ms);
    }

    /// Returns `(p50_ms, p95_ms, p99_ms)` over the recent physics tick window.
    pub fn percentiles_ms(&self) -> (f64, f64, f64) {
        if self.step_history_ms.is_empty() {
            return (0.0, 0.0, 0.0);
        }
        let mut s: Vec<f64> = self.step_history_ms.iter().copied().collect();
        s.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let pct = |p: f64| s[(((s.len() - 1) as f64) * p).round() as usize];
        (pct(0.50), pct(0.95), pct(0.99))
    }
}
