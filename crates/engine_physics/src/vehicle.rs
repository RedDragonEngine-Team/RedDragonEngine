//! Generalist Raycast Vehicle & Suspension Dynamics coupled to `MaterialInteractionMatrix` (`engine_physics::vehicle`).

use crate::materials::{
    MaterialInteractionMatrix, MaterialKind, AIR_DENSITY_KG_M3, STANDARD_GRAVITY_M_S2,
};
use glam::Vec3;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WheelSpec {
    pub local_anchor: Vec3,
    pub radius_m: f32,
    pub rest_length_m: f32,
    pub spring_stiffness_n_m: f32,
    pub damper_n_s_m: f32,
    pub steerable: bool,
    pub driven: bool,
    pub damage_factor: f32, // 0.0 = intact, 1.0 = flat/destroyed
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VehicleConfig {
    pub mass_kg: f32,
    #[serde(default = "default_vehicle_max_speed_m_s")]
    pub max_speed_m_s: f32,
    #[serde(default = "default_vehicle_reverse_speed_m_s")]
    pub max_reverse_speed_m_s: f32,
    pub max_engine_torque_nm: f32,
    pub max_brake_force_n: f32,
    pub max_steer_deg: f32,
    pub drag_coefficient: f32,
    pub frontal_area_m2: f32,
    pub gear_ratios: Vec<f32>,
    pub final_drive: f32,
    pub tire_material: MaterialKind,
    pub wheels: Vec<WheelSpec>,
}

fn default_vehicle_max_speed_m_s() -> f32 {
    55.0
}
fn default_vehicle_reverse_speed_m_s() -> f32 {
    9.0
}

impl VehicleConfig {
    /// Returns the distance between the steering axle and the rearmost axle.
    /// Wheel anchors use local +Z as forward, matching the vehicle mesh presets.
    /// Falls back to the full axle span for vehicles without steerable wheels
    /// (for example rail vehicles) and to a compact-car value for malformed or
    /// single-axle configurations.
    pub fn wheelbase_m(&self) -> f32 {
        const MIN_WHEELBASE_M: f32 = 0.2;
        const FALLBACK_WHEELBASE_M: f32 = 2.65;

        let (min_z, max_z, wheel_count, steering_front_z) = self
            .wheels
            .iter()
            .filter(|wheel| wheel.local_anchor.z.is_finite())
            .fold(
                (f32::INFINITY, f32::NEG_INFINITY, 0usize, f32::NEG_INFINITY),
                |(min_z, max_z, count, steering_front_z), wheel| {
                    (
                        min_z.min(wheel.local_anchor.z),
                        max_z.max(wheel.local_anchor.z),
                        count + 1,
                        if wheel.steerable {
                            steering_front_z.max(wheel.local_anchor.z)
                        } else {
                            steering_front_z
                        },
                    )
                },
            );
        if wheel_count == 0 {
            return FALLBACK_WHEELBASE_M;
        }

        let wheelbase = if !steering_front_z.is_finite() {
            max_z - min_z
        } else if steering_front_z >= max_z - 0.1 {
            // Front steering or four-wheel steering: measure from the front
            // steering axle to the rearmost wheel in the same pass.
            steering_front_z - min_z
        } else {
            // Rear steering only or an unusual layout: use the axle span.
            max_z - min_z
        };

        if wheelbase.is_finite() && wheelbase >= MIN_WHEELBASE_M {
            wheelbase
        } else {
            FALLBACK_WHEELBASE_M
        }
    }
}

impl Default for VehicleConfig {
    fn default() -> Self {
        let w = |x: f32, z: f32, steerable: bool, driven: bool| WheelSpec {
            local_anchor: Vec3::new(x, 0.35, z),
            radius_m: 0.34,
            rest_length_m: 0.32,
            spring_stiffness_n_m: 28_000.0,
            damper_n_s_m: 3_200.0,
            steerable,
            driven,
            damage_factor: 0.0,
        };
        Self {
            mass_kg: 1350.0,
            max_speed_m_s: default_vehicle_max_speed_m_s(),
            max_reverse_speed_m_s: default_vehicle_reverse_speed_m_s(),
            max_engine_torque_nm: 340.0,
            max_brake_force_n: 14_000.0,
            max_steer_deg: 32.0,
            drag_coefficient: 0.31,
            frontal_area_m2: 2.25,
            gear_ratios: vec![3.4, 2.1, 1.45, 1.05, 0.82],
            final_drive: 3.7,
            tire_material: MaterialKind::Rubber,
            wheels: vec![
                w(-0.82, 1.35, true, false),
                w(0.82, 1.35, true, false),
                w(-0.82, -1.30, false, true),
                w(0.82, -1.30, false, true),
            ],
        }
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct VehicleInput {
    pub throttle: f32, // 0..1
    pub brake: f32,    // 0..1
    pub steer: f32,    // -1..1
    pub handbrake: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VehicleState {
    pub position: Vec3,
    pub velocity: Vec3,
    pub yaw_rad: f32,
    pub speed_m_s: f32,
    pub speed_kmh: f32,
    pub rpm: f32,
    pub gear: usize,
    pub grounded_wheels: usize,
    pub prev_compression: Vec<f32>,
    #[serde(default)]
    pub suspension_initialized: bool,
}

impl VehicleState {
    pub fn new(start_pos: Vec3, wheel_count: usize) -> Self {
        Self {
            position: start_pos,
            velocity: Vec3::ZERO,
            yaw_rad: 0.0,
            speed_m_s: 0.0,
            speed_kmh: 0.0,
            rpm: 900.0,
            gear: 1,
            grounded_wheels: wheel_count,
            prev_compression: vec![0.15; wheel_count],
            suspension_initialized: false,
        }
    }
}

/// Steps vehicle longitudinal, lateral, suspension & aerodynamic physics for fixed `dt`
/// using the real `MaterialInteractionMatrix` for the current ground surface!
pub fn step_vehicle_dynamics(
    cfg: &VehicleConfig,
    state: &mut VehicleState,
    input: VehicleInput,
    surface: MaterialKind,
    matrix: &MaterialInteractionMatrix,
    dt: f32,
) {
    step_vehicle_dynamics_inner(cfg, state, input, surface, matrix, None, dt);
}

/// Steps the vehicle using suspension compression samples from wheel-ground
/// raycasts. Each value is in metres and must be ordered like `cfg.wheels`;
/// zero means the wheel is fully extended or airborne. Missing or non-finite
/// samples use the static-load compression so callers can stream partial data.
///
/// The legacy [`step_vehicle_dynamics`] entry point remains suitable for flat
/// ground and keeps its stable static suspension. Runtime integrations should
/// call this function after sampling the ground under each wheel.
pub fn step_vehicle_dynamics_with_compression(
    cfg: &VehicleConfig,
    state: &mut VehicleState,
    input: VehicleInput,
    surface: MaterialKind,
    matrix: &MaterialInteractionMatrix,
    wheel_compression_m: &[f32],
    dt: f32,
) {
    step_vehicle_dynamics_inner(
        cfg,
        state,
        input,
        surface,
        matrix,
        Some(wheel_compression_m),
        dt,
    );
}

fn step_vehicle_dynamics_inner(
    cfg: &VehicleConfig,
    state: &mut VehicleState,
    input: VehicleInput,
    surface: MaterialKind,
    matrix: &MaterialInteractionMatrix,
    wheel_compression_m: Option<&[f32]>,
    dt: f32,
) {
    let dt = dt.clamp(1e-4, 0.05);
    let forward = Vec3::new(state.yaw_rad.sin(), 0.0, state.yaw_rad.cos());
    let right = Vec3::new(forward.z, 0.0, -forward.x);

    let v_fwd = state.velocity.dot(forward);
    let v_lat = state.velocity.dot(right);
    let inter = matrix.resolve(cfg.tire_material, surface);

    // 1. Suspension spring-damper normal load per wheel
    let wheel_load_n = (cfg.mass_kg * STANDARD_GRAVITY_M_S2) / cfg.wheels.len().max(1) as f32;
    let mut driven_wheels = 0usize;
    let mut avg_wheel_radius = 0.34f32;
    let mut suspension_support_n = 0.0f32;
    let mut grounded_wheels = 0usize;
    let mut suspension_velocity_y = state.velocity.y;
    let dynamic_suspension = wheel_compression_m.is_some();
    for (i, wh) in cfg.wheels.iter().enumerate() {
        let static_compression =
            (wheel_load_n / wh.spring_stiffness_n_m.max(1.0)).clamp(0.0, wh.rest_length_m.max(0.0));
        let comp = wheel_compression_m
            .and_then(|samples| samples.get(i).copied())
            .filter(|sample| sample.is_finite())
            .unwrap_or(static_compression)
            .clamp(0.0, wh.rest_length_m.max(0.0));
        if comp > 1e-4 {
            grounded_wheels += 1;
        }
        if dynamic_suspension {
            let compression_speed =
                if state.suspension_initialized && i < state.prev_compression.len() {
                    (comp - state.prev_compression[i]) / dt
                } else {
                    0.0
                };
            let spring_n = wh.spring_stiffness_n_m.max(0.0) * comp;
            let damper_n = wh.damper_n_s_m.max(0.0) * compression_speed;
            suspension_support_n += (spring_n + damper_n)
                .clamp(0.0, cfg.mass_kg.max(0.0) * 8.0 * STANDARD_GRAVITY_M_S2);
        }
        if i < state.prev_compression.len() {
            state.prev_compression[i] = comp;
        } else if dynamic_suspension {
            suspension_support_n += wh.spring_stiffness_n_m.max(0.0) * comp;
        }
        if wh.driven && wh.damage_factor < 0.95 {
            driven_wheels += 1;
            avg_wheel_radius = wh.radius_m.max(0.1);
        }
    }

    // Apply spring/damper response to sprung mass only when the caller provides
    // wheel-ground samples. The static legacy path remains deterministic.
    if dynamic_suspension && cfg.mass_kg.is_finite() && cfg.mass_kg > 0.0 {
        state.suspension_initialized = true;
        state.grounded_wheels = grounded_wheels;
        let gravity_n = cfg.mass_kg * STANDARD_GRAVITY_M_S2;
        let vertical_accel = ((suspension_support_n - gravity_n) / cfg.mass_kg)
            .clamp(-8.0 * STANDARD_GRAVITY_M_S2, 8.0 * STANDARD_GRAVITY_M_S2);
        suspension_velocity_y = (suspension_velocity_y + vertical_accel * dt).clamp(-30.0, 30.0);
    }

    // 2. Auto-gearbox + Engine Torque Curve
    let speed_abs = v_fwd.abs();
    let gear_idx = ((speed_abs / 11.0) as usize).min(cfg.gear_ratios.len().saturating_sub(1));
    state.gear = gear_idx + 1;
    let ratio = cfg.gear_ratios.get(gear_idx).copied().unwrap_or(1.0) * cfg.final_drive;
    state.rpm = (900.0 + (speed_abs / avg_wheel_radius) * ratio * 9.55).clamp(850.0, 7200.0);

    let torque_curve = 0.65 + 0.35 * ((state.rpm - 1000.0) / 3800.0).clamp(0.0, 1.0);
    let max_grip_n = cfg.mass_kg * STANDARD_GRAVITY_M_S2 * inter.dynamic_friction;
    let raw_drive_n = if driven_wheels > 0 {
        (input.throttle.clamp(0.0, 1.0) * cfg.max_engine_torque_nm * torque_curve * ratio)
            / avg_wheel_radius
    } else {
        0.0
    };
    let drive_force_n = raw_drive_n.min(max_grip_n);

    // 3. Braking, Rolling Resistance & Aerodynamic Drag
    let brake_n = input.brake.clamp(0.0, 1.0) * cfg.max_brake_force_n.min(max_grip_n);
    let rolling_n = inter.rolling_resistance * cfg.mass_kg * STANDARD_GRAVITY_M_S2;
    let aero_n = 0.5
        * AIR_DENSITY_KG_M3
        * cfg.drag_coefficient
        * cfg.frontal_area_m2
        * speed_abs
        * speed_abs;

    let resist_dir = if v_fwd > 0.05 {
        -1.0
    } else if v_fwd < -0.05 {
        1.0
    } else {
        0.0
    };
    let net_fwd_n = drive_force_n + resist_dir * (brake_n + rolling_n + aero_n);
    let mut new_v_fwd = v_fwd + (net_fwd_n / cfg.mass_kg.max(1.0)) * dt;
    if v_fwd > 0.0 && new_v_fwd < 0.0 && input.throttle <= 0.01 {
        new_v_fwd = 0.0;
    }
    let forward_limit = if cfg.max_speed_m_s.is_finite() {
        cfg.max_speed_m_s.max(0.0)
    } else {
        0.0
    };
    let reverse_limit = if cfg.max_reverse_speed_m_s.is_finite() {
        cfg.max_reverse_speed_m_s.max(0.0)
    } else {
        0.0
    };
    new_v_fwd = new_v_fwd.clamp(-reverse_limit, forward_limit);

    // 4. Lateral grip & Bicycle-model steering yaw rate
    let lat_grip =
        (inter.static_friction * if input.handbrake { 0.35 } else { 1.0 }).clamp(0.05, 1.5);
    let new_v_lat = v_lat * (1.0 - (lat_grip * 6.0 * dt).clamp(0.0, 0.95));

    let steer_rad = input.steer.clamp(-1.0, 1.0) * cfg.max_steer_deg.to_radians();
    let wheelbase = cfg.wheelbase_m();
    if new_v_fwd.abs() > 0.1 {
        let yaw_rate = (new_v_fwd / wheelbase) * steer_rad.tan() * lat_grip.min(1.0);
        state.yaw_rad += yaw_rate * dt;
    }

    let new_fwd = Vec3::new(state.yaw_rad.sin(), 0.0, state.yaw_rad.cos());
    let new_right = Vec3::new(new_fwd.z, 0.0, -new_fwd.x);
    state.velocity = new_fwd * new_v_fwd + new_right * new_v_lat;
    state.velocity.y = suspension_velocity_y;
    state.position += state.velocity * dt;
    state.speed_m_s = Vec3::new(state.velocity.x, 0.0, state.velocity.z).length();
    state.speed_kmh = state.speed_m_s * 3.6;
}
