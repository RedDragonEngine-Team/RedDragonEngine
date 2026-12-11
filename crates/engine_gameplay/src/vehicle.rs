//! Generic Vehicle & Driving Physics System (`engine_gameplay`).
//!
//! 100% game-agnostic, deterministic, zero-allocation arcade-sim vehicle physics
//! supporting 3-wheelers, motorcycles, cars, vans, trams, and boats.

use engine_core::world::EntityId;
use engine_physics::PhysicsWorld;
use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};

/// A rejected exit leaves the occupant and vehicle state unchanged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VehicleExitError {
    Moving,
    Obstructed,
}

/// Sweep the vehicle's configured oriented box through a requested translation,
/// stop just before the first obstruction, and reconcile forward velocity.
pub fn resolve_vehicle_motion(
    physics: &mut PhysicsWorld,
    entity: EntityId,
    spec: &VehicleSpec,
    state: &mut VehicleState,
    from: Vec3,
    requested_motion: Vec3,
    rotation: Quat,
) -> (Vec3, Option<engine_physics::RaycastHit>) {
    resolve_vehicle_motion_limited(
        physics,
        entity,
        spec,
        state,
        from,
        requested_motion,
        rotation,
        requested_motion.length(),
    )
}

/// Variant for callers that cap the cast distance against another swept shape
/// (for example a pedestrian capsule) but still need impulses based on the full
/// frame motion distance.
pub fn resolve_vehicle_motion_limited(
    physics: &mut PhysicsWorld,
    entity: EntityId,
    spec: &VehicleSpec,
    state: &mut VehicleState,
    from: Vec3,
    requested_motion: Vec3,
    rotation: Quat,
    impact_reference_distance: f32,
) -> (Vec3, Option<engine_physics::RaycastHit>) {
    let distance = requested_motion.length();
    if !distance.is_finite() || distance <= 1e-4 || !impact_reference_distance.is_finite() {
        return (from, None);
    }
    let extents = spec.collision_half_extents();
    let origin = spec.collision_center(from, rotation);
    let direction = requested_motion / distance;
    let incoming_velocity = Vec3::from_array(state.velocity);
    let hit = physics.box_cast(origin, rotation, extents, direction, distance, Some(entity));
    let resolved_motion = hit.as_ref().map_or(requested_motion, |h| {
        direction * (h.distance - 0.06).clamp(0.0, distance)
    });
    if let Some(target) = hit.as_ref().and_then(|h| h.entity) {
        let blocked_fraction = (1.0
            - resolved_motion.length() / impact_reference_distance.max(distance))
        .clamp(0.0, 1.0);
        if blocked_fraction > 0.0 {
            if let Some((target_mass, target_velocity)) =
                physics.dynamic_body_mass_and_velocity(target)
            {
                let vehicle_mass = spec.effective_mass_kg();
                let reduced_mass = vehicle_mass * target_mass / (vehicle_mass + target_mass);
                let relative_speed = (incoming_velocity - target_velocity)
                    .dot(direction)
                    .max(0.0);
                physics.apply_impulse(
                    target,
                    direction * (reduced_mass * relative_speed * blocked_fraction),
                );
            }
        }
    }
    if (resolved_motion - requested_motion).length_squared() > 1e-6 {
        state.reconcile_blocked_motion(requested_motion, resolved_motion);
    }
    (from + resolved_motion, hit)
}

/// Conservative continuous sweep of the vehicle OBB against an upright character
/// capsule. Returns travel distance to the first overlap, if any.
pub fn vehicle_capsule_sweep_toi(
    spec: &VehicleSpec,
    from: Vec3,
    requested_motion: Vec3,
    rotation: Quat,
    capsule_foot: Vec3,
    capsule_radius: f32,
    capsule_height: f32,
) -> Option<f32> {
    let distance = requested_motion.length();
    if !from.is_finite()
        || !requested_motion.is_finite()
        || !rotation.is_finite()
        || !capsule_foot.is_finite()
        || !distance.is_finite()
        || distance <= 1e-4
        || capsule_radius <= 0.0
        || capsule_height <= capsule_radius * 2.0
    {
        return None;
    }
    let rotation = rotation.normalize();
    let extents = spec.collision_half_extents();
    let vehicle_center = spec.collision_center(from, rotation);
    let character_center = capsule_foot + Vec3::Y * (capsule_height * 0.5);
    let start = rotation.inverse() * (character_center - vehicle_center);
    let relative_delta = -(rotation.inverse() * requested_motion);
    let expanded = extents + Vec3::new(capsule_radius, capsule_height * 0.5, capsule_radius);

    let mut entry = 0.0_f32;
    let mut exit = 1.0_f32;
    for axis in 0..3 {
        let p = start[axis];
        let v = relative_delta[axis];
        let e = expanded[axis];
        if v.abs() < 1e-7 {
            if p.abs() > e {
                return None;
            }
            continue;
        }
        let mut t0 = (-e - p) / v;
        let mut t1 = (e - p) / v;
        if t0 > t1 {
            std::mem::swap(&mut t0, &mut t1);
        }
        entry = entry.max(t0);
        exit = exit.min(t1);
        if entry > exit {
            return None;
        }
    }
    (exit >= 0.0 && entry <= 1.0).then_some(entry.clamp(0.0, 1.0) * distance)
}

/// Choose the first reachable, unoccupied exit from world-space foot positions.
/// The vehicle is ignored during the sweep from the seat but is included in the
/// destination clearance check. Candidates must already be projected onto ground.
pub fn find_vehicle_exit(
    physics: &mut PhysicsWorld,
    vehicle: EntityId,
    vehicle_position: Vec3,
    speed_mps: f32,
    candidates: &[Vec3],
    dt: f32,
) -> Result<Vec3, VehicleExitError> {
    if !speed_mps.is_finite() || speed_mps.abs() > 0.5 {
        return Err(VehicleExitError::Moving);
    }
    for &candidate in candidates {
        if !candidate.is_finite() || (candidate.y - vehicle_position.y).abs() > 0.35 {
            continue;
        }
        // A slightly inset box avoids considering a supporting floor an obstruction.
        let clearance = physics.overlap_box(
            candidate + Vec3::Y * 0.9,
            Quat::IDENTITY,
            Vec3::new(0.34, 0.84, 0.34),
            None,
        );
        if !clearance.is_empty() {
            continue;
        }
        let moved = physics.move_character_capsule(
            vehicle_position,
            candidate - vehicle_position,
            0.36,
            1.75,
            0.35,
            45.0,
            dt,
            Some(vehicle),
        );
        let horizontal_error = Vec3::new(
            moved.position.x - candidate.x,
            0.0,
            moved.position.z - candidate.z,
        );
        if !moved.hit_wall
            && horizontal_error.length_squared() <= 0.05 * 0.05
            && (moved.position.y - candidate.y).abs() <= 0.35
        {
            return Ok(candidate);
        }
    }
    Err(VehicleExitError::Obstructed)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VehicleKind {
    ThreeWheeler,
    Motorcycle,
    ElectricScooter,
    CompactCar,
    Sedan,
    Van,
    UrbanBus,
    Tram,
    Boat,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VehicleSpec {
    pub kind: VehicleKind,
    /// Vehicle mass in kilograms; nonpositive legacy values use the kind preset.
    #[serde(default)]
    pub mass_kg: f32,
    pub max_speed_mps: f32,
    pub reverse_speed_mps: f32,
    pub acceleration: f32,
    pub brake_force: f32,
    pub steer_rate_rad: f32,
    pub lean_factor: f32,
    pub drag: f32,
    pub wheel_base: f32,
    /// Vehicle collision half-extents in local space. Zero values in legacy
    /// serialized specs select the kind-specific default in `collision_half_extents`.
    #[serde(default)]
    pub collision_half_extents_m: [f32; 3],
    /// Local collider center relative to the vehicle origin. Missing on legacy assets.
    #[serde(default)]
    pub collision_center_local_m: Option<[f32; 3]>,
}

impl VehicleSpec {
    pub fn collision_center(&self, origin: Vec3, rotation: Quat) -> Vec3 {
        match self.collision_center_local_m.map(Vec3::from_array) {
            Some(center)
                if center.is_finite()
                    && rotation.is_finite()
                    && rotation.length_squared() > 1e-8 =>
            {
                origin + rotation.normalize() * center
            }
            _ => origin + Vec3::Y * (self.collision_half_extents().y + 0.05),
        }
    }
    pub fn wheel_count(&self) -> usize {
        match self.kind {
            VehicleKind::Motorcycle | VehicleKind::ElectricScooter => 2,
            VehicleKind::ThreeWheeler => 3,
            VehicleKind::Van | VehicleKind::UrbanBus => 6,
            VehicleKind::Tram => 8,
            VehicleKind::Boat => 0,
            VehicleKind::CompactCar | VehicleKind::Sedan => 4,
        }
    }

    pub fn effective_mass_kg(&self) -> f32 {
        let fallback = match self.kind {
            VehicleKind::ThreeWheeler => 650.0,
            VehicleKind::Motorcycle => 210.0,
            VehicleKind::ElectricScooter => 95.0,
            VehicleKind::CompactCar => 1120.0,
            VehicleKind::Sedan => 1520.0,
            VehicleKind::Van => 2450.0,
            VehicleKind::UrbanBus => 12_500.0,
            VehicleKind::Tram => 28_000.0,
            VehicleKind::Boat => 1850.0,
        };
        if self.mass_kg.is_finite() && (40.0..=100_000.0).contains(&self.mass_kg) {
            self.mass_kg
        } else {
            fallback
        }
    }

    pub fn collision_half_extents(&self) -> Vec3 {
        let fallback = match self.kind {
            VehicleKind::ThreeWheeler => Vec3::new(0.75, 0.90, 1.15),
            VehicleKind::Motorcycle => Vec3::new(0.50, 0.95, 1.10),
            VehicleKind::ElectricScooter => Vec3::new(0.38, 0.78, 0.68),
            VehicleKind::CompactCar => Vec3::new(0.92, 0.78, 2.10),
            VehicleKind::Sedan => Vec3::new(0.98, 0.82, 2.50),
            VehicleKind::Van => Vec3::new(1.05, 1.35, 3.00),
            VehicleKind::UrbanBus => Vec3::new(1.24, 1.45, 6.60),
            VehicleKind::Tram => Vec3::new(1.50, 1.75, 8.00),
            VehicleKind::Boat => Vec3::new(1.50, 1.00, 4.00),
        };
        let configured = Vec3::from_array(self.collision_half_extents_m);
        if configured.is_finite() && configured.min_element() > 0.0 {
            configured.clamp(Vec3::splat(0.15), Vec3::splat(20.0))
        } else {
            fallback
        }
    }

    pub fn preset(kind: VehicleKind) -> Self {
        match kind {
            VehicleKind::ThreeWheeler => Self {
                kind,
                mass_kg: 650.0,
                max_speed_mps: 20.0,
                reverse_speed_mps: 6.0,
                acceleration: 9.5,
                brake_force: 18.0,
                steer_rate_rad: 2.6,
                lean_factor: 0.35,
                drag: 0.45,
                wheel_base: 1.9,
                collision_half_extents_m: [0.75, 0.90, 1.15],
                collision_center_local_m: None,
            },
            VehicleKind::Motorcycle => Self {
                kind,
                mass_kg: 210.0,
                max_speed_mps: 46.0,
                reverse_speed_mps: 3.0,
                acceleration: 16.5,
                brake_force: 24.0,
                steer_rate_rad: 2.8,
                lean_factor: 0.68,
                drag: 0.34,
                wheel_base: 1.44,
                collision_half_extents_m: [0.50, 0.95, 1.10],
                collision_center_local_m: None,
            },
            VehicleKind::ElectricScooter => Self {
                kind,
                mass_kg: 95.0,
                max_speed_mps: 8.33, // ~30 km/h urban electric kick-scooter
                reverse_speed_mps: 1.5,
                acceleration: 6.2,
                brake_force: 14.5, // disc + regenerative hub braking
                steer_rate_rad: 3.4,
                lean_factor: 0.42,
                drag: 0.55,
                wheel_base: 0.86,
                collision_half_extents_m: [0.38, 0.78, 0.68],
                collision_center_local_m: None,
            },
            VehicleKind::CompactCar => Self {
                kind,
                mass_kg: 1120.0,
                max_speed_mps: 34.0,
                reverse_speed_mps: 9.0,
                acceleration: 12.0,
                brake_force: 22.0,
                steer_rate_rad: 2.1,
                lean_factor: 0.12,
                drag: 0.38,
                wheel_base: 2.45,
                collision_half_extents_m: [0.92, 0.78, 2.10],
                collision_center_local_m: None,
            },
            VehicleKind::Sedan => Self {
                kind,
                mass_kg: 1520.0,
                max_speed_mps: 42.0,
                reverse_speed_mps: 10.0,
                acceleration: 13.5,
                brake_force: 24.0,
                steer_rate_rad: 1.9,
                lean_factor: 0.10,
                drag: 0.32,
                wheel_base: 2.67,
                collision_half_extents_m: [0.98, 0.82, 2.50],
                collision_center_local_m: None,
            },
            VehicleKind::Van => Self {
                kind,
                mass_kg: 2450.0,
                max_speed_mps: 28.0,
                reverse_speed_mps: 8.0,
                acceleration: 8.5,
                brake_force: 18.0,
                steer_rate_rad: 1.6,
                lean_factor: 0.15,
                drag: 0.50,
                wheel_base: 3.1,
                collision_half_extents_m: [1.05, 1.35, 3.00],
                collision_center_local_m: None,
            },
            VehicleKind::UrbanBus => Self {
                kind,
                mass_kg: 12_500.0,
                max_speed_mps: 22.2, // ~80 km/h 12m transit bus
                reverse_speed_mps: 6.0,
                acceleration: 4.2,
                brake_force: 15.5,
                steer_rate_rad: 1.15,
                lean_factor: 0.14,
                drag: 0.62,
                wheel_base: 5.85,
                collision_half_extents_m: [1.24, 1.45, 6.60],
                collision_center_local_m: None,
            },
            VehicleKind::Tram => Self {
                kind,
                mass_kg: 28_000.0,
                max_speed_mps: 18.0,
                reverse_speed_mps: 10.0,
                acceleration: 5.0,
                brake_force: 14.0,
                steer_rate_rad: 0.8,
                lean_factor: 0.0,
                drag: 0.25,
                wheel_base: 6.0,
                collision_half_extents_m: [1.50, 1.75, 8.00],
                collision_center_local_m: None,
            },
            VehicleKind::Boat => Self {
                kind,
                mass_kg: 1850.0,
                max_speed_mps: 24.0,
                reverse_speed_mps: 6.0,
                acceleration: 7.5,
                brake_force: 10.0,
                steer_rate_rad: 1.4,
                lean_factor: 0.25,
                drag: 0.85,
                wheel_base: 3.5,
                collision_half_extents_m: [1.50, 1.00, 4.00],
                collision_center_local_m: None,
            },
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct VehicleInput {
    pub throttle: f32,
    pub brake: f32,
    pub steer: f32,
    pub handbrake: bool,
    pub horn: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VehicleState {
    pub position: [f32; 3],
    pub velocity: [f32; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub roll: f32,
    pub forward_speed: f32,
    pub steer_angle: f32,
    pub grounded: bool,
    pub in_water: bool,
    pub horn_active: bool,
    pub headlights_on: bool,
    pub occupied: bool,
    #[serde(default)]
    pub suspension_compressions: Vec<f32>,
}

/// Applies the vertical spring and damper forces measured at each wheel to the
/// vehicle's sprung mass. The first call seeds the damper history to avoid an
/// artificial impulse; missing wheels are treated as airborne.
pub fn apply_vehicle_suspension_forces(
    asset: &VehicleAsset,
    state: &mut VehicleState,
    compression_samples: &[f32],
    dt: f32,
) {
    if !dt.is_finite() || dt <= 0.0 || !asset.mass_kg.is_finite() || asset.mass_kg <= 0.0 {
        return;
    }
    let dt = dt.min(0.05);
    let history_valid = state.suspension_compressions.len() == asset.wheels.len();
    let mut support_n = 0.0_f32;
    let mut grounded = 0usize;
    let max_support_n = asset.mass_kg * 8.0 * 9.80665;
    for (index, wheel) in asset.wheels.iter().enumerate() {
        let rest = wheel.suspension_rest.max(0.0);
        let compression = compression_samples
            .get(index)
            .copied()
            .filter(|value| value.is_finite())
            .unwrap_or(0.0)
            .clamp(0.0, rest);
        if compression > 1e-4 {
            grounded += 1;
        }
        let compression_speed = if history_valid {
            (compression - state.suspension_compressions[index]) / dt
        } else {
            0.0
        };
        let spring = wheel.suspension_stiffness.max(0.0) * compression;
        let damper = wheel.suspension_damping.max(0.0) * compression_speed;
        support_n = (support_n + (spring + damper).max(0.0)).min(max_support_n);
    }
    let acceleration = ((support_n - asset.mass_kg * 9.80665) / asset.mass_kg)
        .clamp(-8.0 * 9.80665, 8.0 * 9.80665);
    let vertical_velocity = (state.velocity[1] + acceleration * dt).clamp(-30.0, 30.0);
    state.velocity[1] = vertical_velocity;
    state.position[1] += vertical_velocity * dt;
    state.grounded = grounded > 0;
    state.suspension_compressions.clear();
    state
        .suspension_compressions
        .extend(asset.wheels.iter().enumerate().map(|(index, wheel)| {
            compression_samples
                .get(index)
                .copied()
                .filter(|value| value.is_finite())
                .unwrap_or(0.0)
                .clamp(0.0, wheel.suspension_rest.max(0.0))
        }));
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DrivingProfile {
    Arcade,
    SemiRealistic,
    Simulation,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WheelSpec {
    pub local_pos: [f32; 3],
    pub radius: f32,
    pub width: f32,
    pub driven: bool,
    pub steerable: bool,
    pub braked: bool,
    pub suspension_rest: f32,
    pub suspension_stiffness: f32,
    pub suspension_damping: f32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WheelState {
    pub compression: f32,
    pub slip_ratio: f32,
    pub surface_friction: f32,
    pub spin_angle: f32,
    #[serde(default)]
    pub steer_angle_rad: f32,
}

/// Samples vertical wheel-ray distances into spring compression values. The ray
/// starts one suspension-rest length above each authored wheel center and
/// ignores vehicle geometry through the caller-supplied query. A flat surface
/// at the wheel's nominal center height yields static-load compression.
pub fn sample_vehicle_suspension_compression(
    asset: &VehicleAsset,
    vehicle_position: Vec3,
    vehicle_rotation: Quat,
    mut raycast_down: impl FnMut(Vec3, f32) -> Option<f32>,
) -> Vec<f32> {
    let count = asset.wheels.len().max(1) as f32;
    asset
        .wheels
        .iter()
        .map(|wheel| {
            let radius = wheel.radius.max(0.05);
            let rest = wheel.suspension_rest.max(0.0);
            let stiffness = wheel.suspension_stiffness.max(1.0);
            let static_load =
                (asset.mass_kg.max(0.0) * 9.80665 / count / stiffness).clamp(0.0, rest);
            let anchor = vehicle_position + vehicle_rotation * Vec3::from_array(wheel.local_pos);
            let ray_origin = anchor + Vec3::Y * rest;
            let ray_length = rest + radius * 2.0;
            let Some(hit_distance) = raycast_down(ray_origin, ray_length)
                .filter(|distance| distance.is_finite() && *distance >= 0.0)
            else {
                return 0.0;
            };
            let neutral_distance = rest + radius;
            (static_load + neutral_distance - hit_distance).clamp(0.0, rest)
        })
        .collect()
}

/// Batched physics-backed version of [`sample_vehicle_suspension_compression`].
/// The physics query index is refreshed once for the complete wheel set.
pub fn sample_vehicle_suspension_from_physics(
    asset: &VehicleAsset,
    vehicle_id: EntityId,
    vehicle_position: Vec3,
    vehicle_rotation: Quat,
    physics: &mut PhysicsWorld,
) -> Vec<f32> {
    let rays = asset
        .wheels
        .iter()
        .map(|wheel| {
            let radius = wheel.radius.max(0.05);
            let rest = wheel.suspension_rest.max(0.0);
            let anchor = vehicle_position + vehicle_rotation * Vec3::from_array(wheel.local_pos);
            (anchor + Vec3::Y * rest, Vec3::NEG_Y, rest + radius * 2.0)
        })
        .collect::<Vec<_>>();
    let hits = physics.raycast_closest_batch(&rays, Some(vehicle_id));
    let count = asset.wheels.len().max(1) as f32;
    asset
        .wheels
        .iter()
        .zip(hits)
        .map(|(wheel, hit)| {
            let radius = wheel.radius.max(0.05);
            let rest = wheel.suspension_rest.max(0.0);
            let stiffness = wheel.suspension_stiffness.max(1.0);
            let static_load =
                (asset.mass_kg.max(0.0) * 9.80665 / count / stiffness).clamp(0.0, rest);
            let Some(hit_distance) = hit
                .map(|hit| hit.distance)
                .filter(|distance| distance.is_finite() && *distance >= 0.0)
            else {
                return 0.0;
            };
            (static_load + rest + radius - hit_distance).clamp(0.0, rest)
        })
        .collect()
}

/// Estimates chassis pitch and roll from the terrain sampled at the configured
/// wheel contact points. Coordinates follow the vehicle convention: X is
/// lateral and positive Z is forward. Returns `None` for incomplete or invalid
/// wheel layouts so callers can retain their current attitude.
pub fn sample_vehicle_ground_attitude(
    asset: &VehicleAsset,
    yaw: f32,
    mut sample_height: impl FnMut(f32, f32) -> f32,
) -> Option<(f32, Option<f32>)> {
    if asset.wheels.len() < 2 || !yaw.is_finite() {
        return None;
    }
    let (sin_yaw, cos_yaw) = yaw.sin_cos();
    let (mut front_sum, mut rear_sum, mut left_sum, mut right_sum) = (0.0, 0.0, 0.0, 0.0);
    let (mut front_count, mut rear_count, mut left_count, mut right_count) = (0, 0, 0, 0);
    let (mut min_x, mut max_x, mut min_z, mut max_z) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
    for wheel in &asset.wheels {
        let [local_x, _, local_z] = wheel.local_pos;
        if !local_x.is_finite() || !local_z.is_finite() {
            return None;
        }
        let world_x = local_x * cos_yaw + local_z * sin_yaw;
        let world_z = local_z * cos_yaw - local_x * sin_yaw;
        let height = sample_height(world_x, world_z);
        if !height.is_finite() {
            return None;
        }
        min_x = min_x.min(local_x);
        max_x = max_x.max(local_x);
        min_z = min_z.min(local_z);
        max_z = max_z.max(local_z);
        if local_z > 0.02 {
            front_sum += height;
            front_count += 1;
        } else if local_z < -0.02 {
            rear_sum += height;
            rear_count += 1;
        }
        if local_x < -0.02 {
            left_sum += height;
            left_count += 1;
        } else if local_x > 0.02 {
            right_sum += height;
            right_count += 1;
        }
    }
    if front_count == 0 || rear_count == 0 {
        return None;
    }
    let front = front_sum / front_count as f32;
    let rear = rear_sum / rear_count as f32;
    let wheelbase = max_z - min_z;
    let track = max_x - min_x;
    if wheelbase <= 0.05 {
        return None;
    }
    let pitch = ((front - rear) / wheelbase).atan().clamp(-0.25, 0.25);
    let roll = if track > 0.05 && left_count > 0 && right_count > 0 {
        let left = left_sum / left_count as f32;
        let right = right_sum / right_count as f32;
        Some(((right - left) / track).atan().clamp(-0.25, 0.25))
    } else {
        None
    };
    Some((pitch, roll))
}

/// Updates the visual state for each wheel without allocating. The caller owns
/// wheel state storage so it can keep animation data beside its render entities.
/// Wheel arrays must follow the same order as `asset.wheels`.
pub fn update_vehicle_wheel_animation(
    asset: &VehicleAsset,
    state: &VehicleState,
    wheel_states: &mut [WheelState],
    dt: f32,
) {
    if !dt.is_finite() || dt <= 0.0 || !state.forward_speed.is_finite() {
        return;
    }
    let dt = dt.min(0.1);
    let steer = if state.steer_angle.is_finite() {
        state.steer_angle
    } else {
        0.0
    };
    for (spec, wheel) in asset.wheels.iter().zip(wheel_states.iter_mut()) {
        let radius = spec.radius.max(0.05);
        wheel.spin_angle = (wheel.spin_angle - state.forward_speed * dt / radius)
            .rem_euclid(std::f32::consts::TAU);
        wheel.steer_angle_rad = if spec.steerable { steer } else { 0.0 };
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SeatKind {
    Driver,
    Passenger,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VehicleSeat {
    pub kind: SeatKind,
    pub local_pos: [f32; 3],
    pub exit_offset: [f32; 3],
    pub occupant_id: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VehicleSimLod {
    Full,       // LOD 0: full physics + wheels + suspension
    Simplified, // LOD 1: reduced frequency physics
    Kinematic,  // LOD 2: lane-following kinematic
    Logical,    // LOD 3: route progress only
    Dormant,    // LOD 4: serialized/off-screen
}

/// Selects Simulation LOD with hysteresis to prevent oscillation.
pub fn select_vehicle_sim_lod(distance_m: f32, current: VehicleSimLod) -> VehicleSimLod {
    let h = 5.0; // 5m hysteresis band
    let distance_m = if distance_m.is_finite() {
        distance_m.max(0.0)
    } else {
        f32::INFINITY
    };
    match current {
        VehicleSimLod::Full if distance_m < 60.0 + h => VehicleSimLod::Full,
        VehicleSimLod::Simplified if distance_m >= 60.0 - h && distance_m < 160.0 + h => {
            VehicleSimLod::Simplified
        }
        VehicleSimLod::Kinematic if distance_m >= 160.0 - h && distance_m < 400.0 + h => {
            VehicleSimLod::Kinematic
        }
        VehicleSimLod::Logical if distance_m >= 400.0 - h && distance_m < 900.0 + h => {
            VehicleSimLod::Logical
        }
        VehicleSimLod::Dormant if distance_m > 900.0 - h => VehicleSimLod::Dormant,
        _ => {
            if distance_m < 60.0 {
                VehicleSimLod::Full
            } else if distance_m < 160.0 {
                VehicleSimLod::Simplified
            } else if distance_m < 400.0 {
                VehicleSimLod::Kinematic
            } else if distance_m < 900.0 {
                VehicleSimLod::Logical
            } else {
                VehicleSimLod::Dormant
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TrafficBehaviorProfile {
    Cautious,
    Normal,
    Aggressive,
    Emergency,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum TrafficSignalState {
    #[default]
    Green,
    Yellow,
    Red,
    Disabled,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct TrafficObservation {
    pub lead_distance_m: Option<f32>,
    pub lead_speed_mps: f32,
    pub speed_limit_mps: Option<f32>,
    pub stop_line_distance_m: Option<f32>,
    pub signal: TrafficSignalState,
    pub has_right_of_way: bool,
}

impl Default for TrafficObservation {
    fn default() -> Self {
        Self {
            lead_distance_m: None,
            lead_speed_mps: 0.0,
            speed_limit_mps: None,
            stop_line_distance_m: None,
            signal: TrafficSignalState::Green,
            has_right_of_way: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrafficAgent {
    pub id: u64,
    pub desired_speed_mps: f32,
    pub safe_distance_m: f32,
    pub profile: TrafficBehaviorProfile,
    pub sim_lod: VehicleSimLod,
    pub state: VehicleState,
}

impl TrafficAgent {
    /// Backward-compatible observation adapter for simple lead-gap and red-light callers.
    pub fn step_ai(&mut self, lead_distance_m: Option<f32>, red_light_ahead: bool, dt: f32) {
        let current_speed = self.state.forward_speed.max(0.0);
        let signal = if red_light_ahead {
            TrafficSignalState::Red
        } else {
            TrafficSignalState::Green
        };
        self.step_ai_with_observation(
            TrafficObservation {
                lead_distance_m,
                lead_speed_mps: 0.0,
                speed_limit_mps: None,
                stop_line_distance_m: red_light_ahead
                    .then_some(self.safe_distance_m.max(1.0) + current_speed * 0.6),
                signal,
                has_right_of_way: true,
            },
            dt,
        );
    }

    /// IDM car following with profile-based reaction time, posted speed limits,
    /// traffic signals, stop controls and explicit junction right-of-way.
    pub fn step_ai_with_observation(&mut self, observation: TrafficObservation, dt_s: f32) {
        let dt = dt_s.clamp(0.0, 0.1);
        if dt <= 0.0 {
            return;
        }
        let (reaction_s, accel_max, comfortable_brake, desired_speed_mult): (f32, f32, f32, f32) =
            match self.profile {
                TrafficBehaviorProfile::Cautious => (1.55, 1.6, 4.5, 0.78),
                TrafficBehaviorProfile::Normal => (1.05, 2.0, 6.0, 1.0),
                TrafficBehaviorProfile::Aggressive => (0.65, 3.2, 8.5, 1.08),
                TrafficBehaviorProfile::Emergency => (0.45, 4.0, 9.5, 1.15),
            };
        let speed = self.state.forward_speed.max(0.0);
        let stop_required =
            matches!(observation.signal, TrafficSignalState::Red) || !observation.has_right_of_way;
        let yellow_requires_stop = if observation.signal == TrafficSignalState::Yellow {
            observation.stop_line_distance_m.unwrap_or(f32::INFINITY)
                > speed * speed / (2.0_f32 * comfortable_brake).max(0.1_f32)
                    + self.safe_distance_m.max(0.0_f32)
        } else {
            false
        };
        let stop_for_signal = stop_required || yellow_requires_stop;
        // A stop control is a zero-speed target. The legacy adapter does not
        // receive changing stop-line distance, so retain braking until stopped.
        let desired = if stop_for_signal {
            0.0
        } else {
            (self.desired_speed_mps.max(0.0) * desired_speed_mult).min(
                observation
                    .speed_limit_mps
                    .filter(|v| v.is_finite() && *v >= 0.0)
                    .unwrap_or(f32::INFINITY),
            )
        };

        let mut gap = f32::INFINITY;
        let mut lead_speed = speed;
        if let Some(d) = observation
            .lead_distance_m
            .filter(|d| d.is_finite() && *d >= 0.0)
        {
            gap = d.max(0.1);
            lead_speed = observation.lead_speed_mps.max(0.0);
        }
        if stop_for_signal {
            if let Some(d) = observation
                .stop_line_distance_m
                .filter(|d| d.is_finite() && *d >= 0.0)
            {
                if d < gap {
                    gap = d.max(0.1);
                    lead_speed = 0.0;
                }
            } else {
                // Conservative compatibility fallback if a caller reports a stop
                // signal without a stop-line distance.
                gap = gap.min(self.safe_distance_m.max(1.0));
                lead_speed = 0.0;
            }
        }

        let accel = if desired <= 0.01 {
            -comfortable_brake * 1.5
        } else {
            let free_road = 1.0 - (speed / desired.max(0.1)).powi(4);
            let interaction = if gap.is_finite() {
                let delta_v = speed - lead_speed;
                let s0 = self.safe_distance_m.max(0.5);
                let desired_gap = s0
                    + speed * reaction_s
                    + (speed * delta_v
                        / (2.0_f32 * (accel_max * comfortable_brake).sqrt().max(0.1_f32)))
                    .max(0.0_f32);
                (desired_gap / gap).powi(2)
            } else {
                0.0
            };
            (accel_max * (free_road - interaction)).clamp(-comfortable_brake * 1.6, accel_max)
        };
        let old_speed = speed;
        self.state.forward_speed = (speed + accel * dt).clamp(0.0, desired.max(speed));
        if stop_for_signal && gap < 0.4 {
            self.state.forward_speed = 0.0;
        }
        let travel_speed = (old_speed + self.state.forward_speed) * 0.5;
        self.state.position[0] += self.state.yaw.sin() * travel_speed * dt;
        self.state.position[2] += self.state.yaw.cos() * travel_speed * dt;
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PowertrainSpec {
    pub idle_rpm: f32,
    pub redline_rpm: f32,
    pub peak_torque_nm: f32,
    pub is_electric: bool,
    pub fuel_capacity_l: f32,
}

impl Default for PowertrainSpec {
    fn default() -> Self {
        Self {
            idle_rpm: 850.0,
            redline_rpm: 6500.0,
            peak_torque_nm: 220.0,
            is_electric: false,
            fuel_capacity_l: 50.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransmissionSpec {
    pub automatic: bool,
    pub gear_ratios: Vec<f32>,
    pub final_drive: f32,
}

impl Default for TransmissionSpec {
    fn default() -> Self {
        Self {
            automatic: true,
            gear_ratios: vec![3.5, 2.2, 1.5, 1.1, 0.85],
            final_drive: 3.7,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DrivingAssists {
    pub abs: bool,
    pub traction_control: bool,
    pub esc: bool,
}

impl Default for DrivingAssists {
    fn default() -> Self {
        Self {
            abs: true,
            traction_control: true,
            esc: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VehicleDamageState {
    pub engine_health: f32,
    pub body_health: f32,
    pub wheels_health: Vec<f32>,
}

impl VehicleDamageState {
    pub fn healthy(wheel_count: usize) -> Self {
        Self {
            engine_health: 1.0,
            body_health: 1.0,
            wheels_health: vec![1.0; wheel_count],
        }
    }

    pub fn apply_impact(&mut self, impact_speed_mps: f32) {
        let dmg = ((impact_speed_mps - 4.0).max(0.0) * 0.04).clamp(0.0, 0.8);
        self.body_health = (self.body_health - dmg).max(0.0);
        self.engine_health = (self.engine_health - dmg * 0.5).max(0.0);
        let wheel_damage = dmg * 0.25;
        for health in &mut self.wheels_health {
            *health = (*health - wheel_damage).max(0.0);
        }
    }

    pub fn average_wheel_health(&self) -> f32 {
        if self.wheels_health.is_empty() {
            1.0
        } else {
            self.wheels_health.iter().copied().sum::<f32>() / self.wheels_health.len() as f32
        }
    }
}

/// Complete data-driven Vehicle Asset (serializable, game-agnostic).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VehicleAsset {
    pub id: String,
    pub display_name: String,
    pub mass_kg: f32,
    pub spec: VehicleSpec,
    pub profile: DrivingProfile,
    pub powertrain: PowertrainSpec,
    pub transmission: TransmissionSpec,
    pub assists: DrivingAssists,
    pub wheels: Vec<WheelSpec>,
    pub seats: Vec<VehicleSeat>,
}

impl VehicleAsset {
    pub fn driver_seat(&self) -> Option<&VehicleSeat> {
        self.seats.iter().find(|seat| seat.kind == SeatKind::Driver)
    }

    pub fn from_preset(id: impl Into<String>, kind: VehicleKind) -> Self {
        let (wheel_positions, wheel_radius, wheel_width): (Vec<[f32; 3]>, f32, f32) = match kind {
            VehicleKind::Motorcycle => (vec![[0.0, 0.31, 0.72], [0.0, 0.31, -0.72]], 0.31, 0.15),
            VehicleKind::ElectricScooter => {
                (vec![[0.0, 0.125, 0.43], [0.0, 0.125, -0.43]], 0.125, 0.065)
            }
            VehicleKind::ThreeWheeler => (
                vec![[0.0, 0.25, 0.95], [-0.6, 0.25, -0.95], [0.6, 0.25, -0.95]],
                0.25,
                0.14,
            ),
            VehicleKind::UrbanBus => (
                vec![
                    [-1.12, 0.52, 3.25],
                    [1.12, 0.52, 3.25],
                    [-1.12, 0.52, -1.15],
                    [1.12, 0.52, -1.15],
                    [-1.12, 0.52, -2.60],
                    [1.12, 0.52, -2.60],
                ],
                0.52,
                0.31,
            ),
            VehicleKind::Van => {
                let front_z = 1.35;
                let rear_z = front_z - VehicleSpec::preset(kind).wheel_base;
                (
                    vec![
                        [-0.88, 0.42, front_z],
                        [0.88, 0.42, front_z],
                        [-0.88, 0.42, -0.35],
                        [0.88, 0.42, -0.35],
                        [-0.88, 0.42, rear_z],
                        [0.88, 0.42, rear_z],
                    ],
                    0.42,
                    0.25,
                )
            }
            VehicleKind::Tram => (
                vec![
                    [-1.18, 0.46, 3.0],
                    [1.18, 0.46, 3.0],
                    [-1.18, 0.46, 1.0],
                    [1.18, 0.46, 1.0],
                    [-1.18, 0.46, -1.0],
                    [1.18, 0.46, -1.0],
                    [-1.18, 0.46, -3.0],
                    [1.18, 0.46, -3.0],
                ],
                0.46,
                0.28,
            ),
            _ => {
                let front_z = 1.35;
                let rear_z = front_z - VehicleSpec::preset(kind).wheel_base;
                (
                    vec![
                        [-0.82, 0.34, front_z],
                        [0.82, 0.34, front_z],
                        [-0.82, 0.34, rear_z],
                        [0.82, 0.34, rear_z],
                    ],
                    0.34,
                    0.23,
                )
            }
        };
        let front_axle_z = wheel_positions
            .iter()
            .map(|position| position[2])
            .fold(f32::NEG_INFINITY, f32::max);
        let wheels = wheel_positions
            .into_iter()
            .enumerate()
            .map(|(i, pos)| WheelSpec {
                local_pos: pos,
                radius: wheel_radius,
                width: wheel_width,
                driven: i >= 2
                    || matches!(kind, VehicleKind::Motorcycle | VehicleKind::ElectricScooter),
                steerable: (pos[2] - front_axle_z).abs() <= 0.02,
                braked: true,
                suspension_rest: if kind == VehicleKind::ElectricScooter {
                    0.06
                } else {
                    0.28
                },
                suspension_stiffness: if kind == VehicleKind::UrbanBus {
                    95000.0
                } else {
                    28000.0
                },
                suspension_damping: if kind == VehicleKind::UrbanBus {
                    9200.0
                } else {
                    3200.0
                },
            })
            .collect();
        let seats = match kind {
            VehicleKind::ElectricScooter => vec![VehicleSeat {
                kind: SeatKind::Driver,
                local_pos: [0.0, 0.18, -0.05], // standing deck rider anchor
                exit_offset: [-0.65, 0.0, 0.0],
                occupant_id: None,
            }],
            VehicleKind::Motorcycle => vec![
                VehicleSeat {
                    kind: SeatKind::Driver,
                    local_pos: [0.0, 0.78, -0.10],
                    exit_offset: [-0.85, 0.0, -0.10],
                    occupant_id: None,
                },
                VehicleSeat {
                    kind: SeatKind::Passenger,
                    local_pos: [0.0, 0.84, -0.52],
                    exit_offset: [0.85, 0.0, -0.52],
                    occupant_id: None,
                },
            ],
            VehicleKind::UrbanBus => {
                let mut bus_seats = vec![VehicleSeat {
                    kind: SeatKind::Driver,
                    local_pos: [-0.82, 1.15, 4.45],
                    exit_offset: [1.45, 0.0, 4.10],
                    occupant_id: None,
                }];
                for row in 0..8 {
                    let z = 2.4 - row as f32 * 0.85;
                    bus_seats.push(VehicleSeat {
                        kind: SeatKind::Passenger,
                        local_pos: [-0.88, 0.95, z],
                        exit_offset: [1.45, 0.0, 0.0],
                        occupant_id: None,
                    });
                    bus_seats.push(VehicleSeat {
                        kind: SeatKind::Passenger,
                        local_pos: [0.88, 0.95, z],
                        exit_offset: [1.45, 0.0, 0.0],
                        occupant_id: None,
                    });
                }
                bus_seats
            }
            _ => vec![
                VehicleSeat {
                    kind: SeatKind::Driver,
                    local_pos: [-0.38, 0.62, 0.12],
                    exit_offset: [-1.42, 0.0, 0.12],
                    occupant_id: None,
                },
                VehicleSeat {
                    kind: SeatKind::Passenger,
                    local_pos: [0.38, 0.62, 0.12],
                    exit_offset: [1.42, 0.0, 0.12],
                    occupant_id: None,
                },
                VehicleSeat {
                    kind: SeatKind::Passenger,
                    local_pos: [-0.38, 0.64, -0.78],
                    exit_offset: [-1.42, 0.0, -0.78],
                    occupant_id: None,
                },
                VehicleSeat {
                    kind: SeatKind::Passenger,
                    local_pos: [0.38, 0.64, -0.78],
                    exit_offset: [1.42, 0.0, -0.78],
                    occupant_id: None,
                },
            ],
        };
        let is_electric = matches!(kind, VehicleKind::ElectricScooter | VehicleKind::Tram);
        Self {
            id: id.into(),
            display_name: format!("{kind:?}"),
            mass_kg: match kind {
                VehicleKind::ElectricScooter => 18.5,
                VehicleKind::Motorcycle => 192.0,
                VehicleKind::ThreeWheeler => 320.0,
                VehicleKind::Van => 2200.0,
                VehicleKind::UrbanBus => 11800.0,
                VehicleKind::Tram => 28000.0,
                _ => 1380.0,
            },
            spec: VehicleSpec::preset(kind),
            profile: DrivingProfile::Arcade,
            powertrain: PowertrainSpec {
                is_electric,
                idle_rpm: if is_electric { 0.0 } else { 850.0 },
                redline_rpm: if kind == VehicleKind::Motorcycle {
                    11500.0
                } else {
                    6800.0
                },
                peak_torque_nm: match kind {
                    VehicleKind::ElectricScooter => 38.0,
                    VehicleKind::Motorcycle => 115.0,
                    VehicleKind::UrbanBus => 1250.0,
                    _ => 260.0,
                },
                fuel_capacity_l: match kind {
                    VehicleKind::ElectricScooter => 0.55, // kWh equivalent
                    VehicleKind::Motorcycle => 16.0,
                    VehicleKind::UrbanBus => 280.0,
                    _ => 52.0,
                },
            },
            transmission: TransmissionSpec::default(),
            assists: DrivingAssists::default(),
            wheels,
            seats,
        }
    }

    pub fn try_enter(&mut self, character_id: u64) -> Option<usize> {
        if let Some(existing) = self
            .seats
            .iter()
            .position(|s| s.occupant_id == Some(character_id))
        {
            return Some(existing);
        }
        if let Some((idx, seat)) = self
            .seats
            .iter_mut()
            .enumerate()
            .find(|(_, s)| s.occupant_id.is_none())
        {
            seat.occupant_id = Some(character_id);
            Some(idx)
        } else {
            None
        }
    }

    pub fn is_occupied_by(&self, character_id: u64) -> bool {
        self.seats
            .iter()
            .any(|s| s.occupant_id == Some(character_id))
    }

    pub fn driver_id(&self) -> Option<u64> {
        self.seats.first().and_then(|s| s.occupant_id)
    }

    pub fn try_exit(&mut self, character_id: u64) -> Option<[f32; 3]> {
        if let Some(seat) = self
            .seats
            .iter_mut()
            .find(|s| s.occupant_id == Some(character_id))
        {
            seat.occupant_id = None;
            Some(seat.exit_offset)
        } else {
            None
        }
    }
}

/// Persistent vehicle snapshot compatible with Save/Load and World Streaming.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VehicleSaveState {
    pub persistent_id: u64,
    pub asset_id: String,
    pub state: VehicleState,
    pub damage: VehicleDamageState,
    pub fuel_l: f32,
}

impl Default for VehicleState {
    fn default() -> Self {
        Self {
            position: [0.0, 0.0, 0.0],
            velocity: [0.0, 0.0, 0.0],
            yaw: 0.0,
            pitch: 0.0,
            roll: 0.0,
            forward_speed: 0.0,
            steer_angle: 0.0,
            grounded: true,
            in_water: false,
            horn_active: false,
            headlights_on: false,
            occupied: false,
            suspension_compressions: Vec::new(),
        }
    }
}

impl VehicleState {
    pub fn speed_kmh(&self) -> f32 {
        self.forward_speed.abs() * 3.6
    }

    /// Reduce arcade forward velocity when collision resolution blocks travel.
    pub fn reconcile_blocked_motion(&mut self, attempted: Vec3, resolved: Vec3) {
        let attempted = Vec3::new(attempted.x, 0.0, attempted.z);
        let resolved = Vec3::new(resolved.x, 0.0, resolved.z);
        if !attempted.is_finite() || !resolved.is_finite() {
            return;
        }
        let length_sq = attempted.length_squared();
        if length_sq <= 1e-10 {
            return;
        }
        let fraction = (resolved.dot(attempted) / length_sq).clamp(0.0, 1.0);
        self.forward_speed *= fraction;
        self.velocity[0] *= fraction;
        self.velocity[2] *= fraction;
    }
}

/// Advances vehicle physics by `dt` seconds.
pub fn step_vehicle_physics(
    spec: &VehicleSpec,
    state: &mut VehicleState,
    input: &VehicleInput,
    dt: f32,
) {
    let dt = dt.clamp(0.0, 0.05);
    state.horn_active = input.horn;

    let throttle = input.throttle.clamp(0.0, 1.0);
    let brake = input.brake.clamp(0.0, 1.0);
    let steer = input.steer.clamp(-1.0, 1.0);

    // Acceleration & braking
    if throttle > 0.0 {
        state.forward_speed += throttle * spec.acceleration * dt;
    }
    if brake > 0.0 {
        if state.forward_speed > 0.5 {
            state.forward_speed -= brake * spec.brake_force * dt;
        } else {
            state.forward_speed -= brake * (spec.acceleration * 0.6) * dt;
        }
    }
    if input.handbrake {
        let sign = state.forward_speed.signum();
        state.forward_speed =
            (state.forward_speed.abs() - spec.brake_force * 1.4 * dt).max(0.0) * sign;
    }

    // Aerodynamic / rolling drag
    state.forward_speed *= (1.0 - spec.drag * dt).max(0.0);
    state.forward_speed = state
        .forward_speed
        .clamp(-spec.reverse_speed_mps, spec.max_speed_mps);

    // Speed-sensitive steering
    let speed_factor = (state.forward_speed.abs() / 4.0).clamp(0.0, 1.0);
    let high_speed_damp = 1.0 / (1.0 + 0.025 * state.forward_speed.abs());
    let turn_dir = if state.forward_speed >= -0.1 {
        1.0
    } else {
        -1.0
    };
    state.steer_angle = steer * 0.65;
    state.yaw += steer * spec.steer_rate_rad * speed_factor * high_speed_damp * turn_dir * dt;

    // Body lean on turns
    let target_roll = -steer * spec.lean_factor * speed_factor;
    state.roll += (target_roll - state.roll) * (8.0 * dt).min(1.0);

    // Integrate position
    let fwd_x = state.yaw.sin();
    let fwd_z = state.yaw.cos();
    state.velocity[0] = fwd_x * state.forward_speed;
    state.velocity[2] = fwd_z * state.forward_speed;
    state.position[0] += state.velocity[0] * dt;
    state.position[2] += state.velocity[2] * dt;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocked_motion_reduces_vehicle_speed_without_reversing_it() {
        let mut state = VehicleState {
            forward_speed: 10.0,
            velocity: [0.0, 0.0, 10.0],
            ..Default::default()
        };
        state.reconcile_blocked_motion(Vec3::Z, Vec3::new(0.5, 0.0, 0.25));
        assert!((state.forward_speed - 2.5).abs() < 1e-5);
        state.reconcile_blocked_motion(Vec3::Z, Vec3::ZERO);
        assert_eq!(state.forward_speed, 0.0);
        assert_eq!(state.velocity[2], 0.0);
    }

    #[test]
    fn terrain_attitude_uses_vehicle_wheel_layout_and_yaw() {
        let asset = VehicleAsset::from_preset("test_sedan", VehicleKind::Sedan);
        let attitude = sample_vehicle_ground_attitude(&asset, 0.0, |x, z| 0.08 * z + 0.04 * x)
            .expect("four-wheel layout provides front, rear and side samples");
        assert!(
            attitude.0 > 0.05,
            "front-up terrain should pitch the chassis up"
        );
        let roll = attitude.1.expect("four wheels expose a track width");
        assert!(roll.abs() > 0.01, "cross-slope should roll the chassis");

        let rotated =
            sample_vehicle_ground_attitude(&asset, std::f32::consts::FRAC_PI_2, |x, z| {
                0.08 * z + 0.04 * x
            })
            .unwrap();
        assert!((roll - rotated.0).abs() < 0.01);
        assert!((attitude.0 + rotated.1.unwrap()).abs() < 0.01);

        let scooter = VehicleAsset::from_preset("test_scooter", VehicleKind::ElectricScooter);
        let scooter_attitude =
            sample_vehicle_ground_attitude(&scooter, 0.0, |_, z| 0.1 * z).unwrap();
        assert!(scooter_attitude.0 > 0.05);
        assert_eq!(scooter_attitude.1, None);
    }

    #[test]
    fn vehicle_exit_checks_speed_both_sides_and_clearance() {
        use engine_core::{world::Entity, EngineContext};
        use engine_physics::{BodyKind, ColliderShapeDesc, RigidBodyDesc};

        let ctx = EngineContext::new();
        let mut physics = PhysicsWorld::default();
        let vehicle = ctx.world.write().spawn(Entity::new("Vehicle"));
        let floor = ctx.world.write().spawn(Entity::new("Floor"));
        let left_wall = ctx.world.write().spawn(Entity::new("LeftWall"));
        let right_wall = ctx.world.write().spawn(Entity::new("RightWall"));
        let wall = RigidBodyDesc {
            kind: BodyKind::Static,
            shape: ColliderShapeDesc::Box {
                half_extents: [0.2, 1.0, 1.0],
            },
            ..Default::default()
        };
        let candidates = [Vec3::new(-1.65, 0.0, 0.0), Vec3::new(1.65, 0.0, 0.0)];
        physics.add_body(
            vehicle,
            Vec3::new(0.0, 0.5, 0.0),
            Quat::IDENTITY,
            &RigidBodyDesc {
                kind: BodyKind::Static,
                shape: ColliderShapeDesc::Box {
                    half_extents: [0.8, 0.5, 1.0],
                },
                ..Default::default()
            },
        );
        physics.add_body(
            floor,
            Vec3::new(0.0, -0.5, 0.0),
            Quat::IDENTITY,
            &RigidBodyDesc {
                kind: BodyKind::Static,
                shape: ColliderShapeDesc::Box {
                    half_extents: [10.0, 0.5, 10.0],
                },
                ..Default::default()
            },
        );
        let try_exit = |physics: &mut PhysicsWorld, speed| {
            find_vehicle_exit(physics, vehicle, Vec3::ZERO, speed, &candidates, 1.0 / 60.0)
        };
        assert_eq!(try_exit(&mut physics, 2.0), Err(VehicleExitError::Moving));
        assert_eq!(try_exit(&mut physics, 0.0), Ok(candidates[0]));
        assert_eq!(
            find_vehicle_exit(
                &mut physics,
                vehicle,
                Vec3::ZERO,
                0.0,
                &[Vec3::new(-1.65, 3.0, 0.0)],
                1.0 / 60.0
            ),
            Err(VehicleExitError::Obstructed),
        );
        physics.add_body(left_wall, Vec3::new(-1.65, 1.0, 0.0), Quat::IDENTITY, &wall);
        assert_eq!(try_exit(&mut physics, 0.0), Ok(candidates[1]));
        physics.add_body(right_wall, Vec3::new(1.65, 1.0, 0.0), Quat::IDENTITY, &wall);
        assert_eq!(
            try_exit(&mut physics, 0.0),
            Err(VehicleExitError::Obstructed)
        );
        physics.remove_body(left_wall);
        // A wall between the seat and an otherwise empty destination also blocks exit.
        physics.add_body(left_wall, Vec3::new(-0.8, 1.0, 0.0), Quat::IDENTITY, &wall);
        assert_eq!(
            try_exit(&mut physics, 0.0),
            Err(VehicleExitError::Obstructed)
        );
    }

    #[test]
    fn vehicle_collision_extents_are_class_specific_and_legacy_safe() {
        let sedan = VehicleSpec::preset(VehicleKind::Sedan);
        let bus = VehicleSpec::preset(VehicleKind::UrbanBus);
        let motorcycle = VehicleSpec::preset(VehicleKind::Motorcycle);
        let sedan_extents = sedan.collision_half_extents();
        assert!(sedan_extents.is_finite() && sedan_extents.min_element() > 0.0);
        assert!(bus.collision_half_extents().z > sedan_extents.z * 2.0);
        assert!(motorcycle.collision_half_extents().x < sedan_extents.x);
        assert!(bus.effective_mass_kg() > sedan.effective_mass_kg() * 5.0);

        let mut legacy = serde_json::to_value(&sedan).unwrap();
        legacy
            .as_object_mut()
            .unwrap()
            .remove("collision_half_extents_m");
        legacy
            .as_object_mut()
            .unwrap()
            .remove("collision_center_local_m");
        legacy.as_object_mut().unwrap().remove("mass_kg");
        let loaded: VehicleSpec = serde_json::from_value(legacy).unwrap();
        assert_eq!(loaded.collision_half_extents(), sedan_extents);
        assert_eq!(loaded.effective_mass_kg(), sedan.effective_mass_kg());
        assert_eq!(
            loaded.collision_center(Vec3::ZERO, Quat::IDENTITY),
            Vec3::Y * (sedan_extents.y + 0.05)
        );
    }

    #[test]
    fn authored_collision_center_rotates_with_vehicle_for_character_sweep() {
        let mut spec = VehicleSpec::preset(VehicleKind::Sedan);
        spec.collision_half_extents_m = [0.5, 0.5, 1.0];
        spec.collision_center_local_m = Some([0.0, 0.5, 2.0]);
        let rotation = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
        let center = spec.collision_center(Vec3::ZERO, rotation);
        assert!((center - Vec3::new(2.0, 0.5, 0.0)).length() < 1e-5);
        let hit = vehicle_capsule_sweep_toi(
            &spec,
            Vec3::ZERO,
            Vec3::X * 4.0,
            rotation,
            Vec3::new(5.0, 0.0, 0.0),
            0.3,
            1.8,
        )
        .unwrap();
        assert!(
            hit < 2.0,
            "authored forward offset must bring contact closer: {hit}"
        );
    }

    #[test]
    fn vehicle_motion_sweep_stops_before_wall_and_reconciles_speed() {
        use engine_core::{world::Entity, EngineContext};
        use engine_physics::{BodyKind, ColliderShapeDesc, RigidBodyDesc};

        let ctx = EngineContext::new();
        let mut physics = PhysicsWorld::default();
        let vehicle = ctx.world.write().spawn(Entity::new("TestVehicle"));
        let wall = ctx.world.write().spawn(Entity::new("TestCrate"));
        physics.add_body(
            wall,
            Vec3::new(0.0, 0.9, 5.0),
            Quat::IDENTITY,
            &RigidBodyDesc {
                kind: BodyKind::Dynamic,
                mass: 30.0,
                shape: ColliderShapeDesc::Box {
                    half_extents: [4.0, 2.0, 0.5],
                },
                ..Default::default()
            },
        );
        let spec = VehicleSpec::preset(VehicleKind::Sedan);
        let mut state = VehicleState {
            forward_speed: 10.0,
            velocity: [0.0, 0.0, 10.0],
            ..Default::default()
        };

        let (resolved, hit) = resolve_vehicle_motion(
            &mut physics,
            vehicle,
            &spec,
            &mut state,
            Vec3::ZERO,
            Vec3::Z * 5.0,
            Quat::IDENTITY,
        );

        assert_eq!(hit.and_then(|h| h.entity), Some(wall));
        assert!(
            resolved.z > 1.8 && resolved.z < 2.0,
            "unexpected stopped position: {resolved:?}"
        );
        assert!(state.forward_speed > 0.0 && state.forward_speed < 4.0);
        assert!((state.velocity[2] - state.forward_speed).abs() < 1e-5);
        let (_, crate_velocity) = physics.dynamic_body_mass_and_velocity(wall).unwrap();
        assert!(
            crate_velocity.z > 0.0 && crate_velocity.z < 10.0,
            "unexpected impact response: {crate_velocity:?}"
        );
    }

    #[test]
    fn vehicle_capsule_sweep_finds_character_without_world_collider() {
        let spec = VehicleSpec::preset(VehicleKind::Sedan);
        let hit = vehicle_capsule_sweep_toi(
            &spec,
            Vec3::ZERO,
            Vec3::Z * 5.0,
            Quat::IDENTITY,
            Vec3::new(0.0, 0.0, 6.0),
            0.36,
            1.78,
        )
        .expect("character in vehicle path");
        assert!(hit > 3.0 && hit < 3.5, "unexpected character TOI: {hit}");
        assert!(vehicle_capsule_sweep_toi(
            &spec,
            Vec3::ZERO,
            Vec3::Z * 5.0,
            Quat::IDENTITY,
            Vec3::new(4.0, 0.0, 6.0),
            0.36,
            1.78,
        )
        .is_none());
    }

    #[test]
    fn vehicle_impact_damage_affects_body_engine_and_wheels() {
        let mut damage = VehicleDamageState::healthy(4);
        damage.apply_impact(3.0);
        assert_eq!(
            damage.body_health, 1.0,
            "sub-threshold impacts should not damage the vehicle"
        );

        damage.apply_impact(20.0);
        assert!((damage.body_health - 0.36).abs() < 1e-5);
        assert!((damage.engine_health - 0.68).abs() < 1e-5);
        assert!((damage.average_wheel_health() - 0.84).abs() < 1e-5);
    }

    #[test]
    fn test_vehicle_acceleration_and_braking() {
        let spec = VehicleSpec::preset(VehicleKind::ThreeWheeler);
        let mut state = VehicleState::default();
        let gas = VehicleInput {
            throttle: 1.0,
            ..Default::default()
        };
        for _ in 0..60 {
            step_vehicle_physics(&spec, &mut state, &gas, 1.0 / 60.0);
        }
        assert!(state.forward_speed > 5.0);
        assert!(state.speed_kmh() > 18.0);

        let brake = VehicleInput {
            handbrake: true,
            ..Default::default()
        };
        for _ in 0..60 {
            step_vehicle_physics(&spec, &mut state, &brake, 1.0 / 60.0);
        }
        assert!(state.forward_speed.abs() < 0.5);
    }

    #[test]
    fn test_vehicle_steering_and_lean() {
        let spec = VehicleSpec::preset(VehicleKind::Motorcycle);
        let mut state = VehicleState::default();
        let input = VehicleInput {
            throttle: 1.0,
            steer: 1.0,
            ..Default::default()
        };
        for _ in 0..60 {
            step_vehicle_physics(&spec, &mut state, &input, 1.0 / 60.0);
        }
        assert!(state.yaw.abs() > 0.2);
        assert!(state.roll.abs() > 0.1);
    }

    #[test]
    fn test_traffic_ai_red_light_and_car_following() {
        let mut agent = TrafficAgent {
            id: 1,
            desired_speed_mps: 13.8,
            safe_distance_m: 8.0,
            profile: TrafficBehaviorProfile::Normal,
            sim_lod: VehicleSimLod::Kinematic,
            state: VehicleState {
                forward_speed: 10.0,
                ..Default::default()
            },
        };
        for _ in 0..60 {
            agent.step_ai(None, true, 1.0 / 60.0);
        }
        assert!(
            agent.state.forward_speed < 3.0,
            "Agent must brake for red light: speed={}",
            agent.state.forward_speed
        );
    }

    #[test]
    fn test_1000_vehicles_simulation_lod_benchmark() {
        let mut agents: Vec<TrafficAgent> = (0..1000u64)
            .map(|i| TrafficAgent {
                id: i,
                desired_speed_mps: 13.8,
                safe_distance_m: 8.0,
                profile: TrafficBehaviorProfile::Normal,
                sim_lod: select_vehicle_sim_lod((i as f32) * 1.2, VehicleSimLod::Dormant),
                state: VehicleState::default(),
            })
            .collect();

        let start = std::time::Instant::now();
        for a in &mut agents {
            if a.sim_lod != VehicleSimLod::Dormant {
                a.step_ai(Some(12.0), false, 1.0 / 60.0);
            }
        }
        let elapsed = start.elapsed();
        assert!(
            elapsed.as_millis() < 20,
            "1000-vehicle SimLOD step took {:?}",
            elapsed
        );
    }

    #[test]
    fn reproducible_progressive_traffic_stress_reports_lod_and_step_counts() {
        // Deterministic synthetic distance distribution. Elapsed time is printed
        // as a measurement only; this test does not claim machine capacity.
        for population in [100usize, 1_000, 5_000] {
            let mut agents: Vec<TrafficAgent> = (0..population)
                .map(|i| {
                    let distance = (i % 1_200) as f32;
                    let lod = select_vehicle_sim_lod(distance, VehicleSimLod::Dormant);
                    TrafficAgent {
                        id: i as u64,
                        desired_speed_mps: 13.8,
                        safe_distance_m: 8.0,
                        profile: TrafficBehaviorProfile::Normal,
                        sim_lod: lod,
                        state: VehicleState::default(),
                    }
                })
                .collect();
            let mut lod_counts = [0usize; 5];
            let start = std::time::Instant::now();
            let mut updated = 0usize;
            for agent in &mut agents {
                let slot = match agent.sim_lod {
                    VehicleSimLod::Full => 0,
                    VehicleSimLod::Simplified => 1,
                    VehicleSimLod::Kinematic => 2,
                    VehicleSimLod::Logical => 3,
                    VehicleSimLod::Dormant => 4,
                };
                lod_counts[slot] += 1;
                if agent.sim_lod != VehicleSimLod::Dormant {
                    agent.step_ai_with_observation(TrafficObservation::default(), 1.0 / 60.0);
                    updated += 1;
                }
            }
            let elapsed = start.elapsed();
            assert_eq!(lod_counts.iter().sum::<usize>(), population);
            assert_eq!(updated, population - lod_counts[4]);
            eprintln!("traffic-stress population={population} updated={updated} lod(full/simplified/kinematic/logical/dormant)={}/{}/{}/{}/{} elapsed={elapsed:?}",
                lod_counts[0], lod_counts[1], lod_counts[2], lod_counts[3], lod_counts[4]);
        }
    }

    #[test]
    fn traffic_idm_respects_speed_limit_lead_vehicle_signal_and_profile() {
        let mut cautious = TrafficAgent {
            id: 21,
            desired_speed_mps: 20.0,
            safe_distance_m: 7.0,
            profile: TrafficBehaviorProfile::Cautious,
            sim_lod: VehicleSimLod::Full,
            state: VehicleState::default(),
        };
        for _ in 0..120 {
            cautious.step_ai_with_observation(
                TrafficObservation {
                    lead_distance_m: None,
                    lead_speed_mps: 0.0,
                    speed_limit_mps: Some(5.0),
                    stop_line_distance_m: None,
                    signal: TrafficSignalState::Green,
                    has_right_of_way: true,
                },
                1.0 / 60.0,
            );
        }
        assert!(
            cautious.state.forward_speed <= 5.2,
            "speed limit should constrain cruise speed"
        );
        let before = cautious.state.forward_speed;
        for _ in 0..45 {
            cautious.step_ai_with_observation(
                TrafficObservation {
                    lead_distance_m: Some(4.0),
                    lead_speed_mps: 0.0,
                    speed_limit_mps: Some(5.0),
                    stop_line_distance_m: None,
                    signal: TrafficSignalState::Green,
                    has_right_of_way: true,
                },
                1.0 / 60.0,
            );
        }
        assert!(
            cautious.state.forward_speed < before,
            "IDM should brake behind a stopped lead vehicle"
        );
        for _ in 0..120 {
            cautious.step_ai_with_observation(
                TrafficObservation {
                    lead_distance_m: None,
                    lead_speed_mps: 0.0,
                    speed_limit_mps: Some(5.0),
                    stop_line_distance_m: Some(4.0),
                    signal: TrafficSignalState::Red,
                    has_right_of_way: false,
                },
                1.0 / 60.0,
            );
        }
        assert!(
            cautious.state.forward_speed < 0.1,
            "red signal/right-of-way must stop vehicle"
        );
    }

    #[test]
    fn simulation_lod_hysteresis_stabilizes_dormant_boundary() {
        assert_eq!(
            select_vehicle_sim_lod(900.0, VehicleSimLod::Logical),
            VehicleSimLod::Logical
        );
        assert_eq!(
            select_vehicle_sim_lod(906.0, VehicleSimLod::Logical),
            VehicleSimLod::Dormant
        );
        assert_eq!(
            select_vehicle_sim_lod(897.0, VehicleSimLod::Dormant),
            VehicleSimLod::Dormant
        );
        assert_eq!(
            select_vehicle_sim_lod(890.0, VehicleSimLod::Dormant),
            VehicleSimLod::Logical
        );
    }

    #[test]
    fn try_enter_is_idempotent_and_tracks_driver() {
        let mut car = VehicleAsset::from_preset("sedan", VehicleKind::Sedan);
        assert_eq!(car.driver_id(), None);
        assert!(!car.is_occupied_by(42));

        assert_eq!(car.try_enter(42), Some(0));
        assert_eq!(car.try_enter(42), Some(0)); // idempotent: doesn't take a second seat
        assert!(car.is_occupied_by(42));
        assert_eq!(car.driver_id(), Some(42));

        assert_eq!(car.try_enter(99), Some(1)); // second character gets passenger seat
        assert!(car.try_exit(42).is_some());
        assert!(!car.is_occupied_by(42));
        assert_eq!(car.driver_id(), None);
    }

    #[test]
    fn preset_wheel_anchors_match_configured_wheelbase() {
        let kinds = [
            VehicleKind::ThreeWheeler,
            VehicleKind::Motorcycle,
            VehicleKind::ElectricScooter,
            VehicleKind::CompactCar,
            VehicleKind::Sedan,
            VehicleKind::Van,
            VehicleKind::UrbanBus,
            VehicleKind::Tram,
            VehicleKind::Boat,
        ];
        for kind in kinds {
            let vehicle = VehicleAsset::from_preset("wheelbase-check", kind);
            if kind != VehicleKind::Boat {
                assert_eq!(vehicle.wheels.len(), vehicle.spec.wheel_count(), "{kind:?}");
            }
            let min_z = vehicle
                .wheels
                .iter()
                .map(|wheel| wheel.local_pos[2])
                .fold(f32::INFINITY, f32::min);
            let max_z = vehicle
                .wheels
                .iter()
                .map(|wheel| wheel.local_pos[2])
                .fold(f32::NEG_INFINITY, f32::max);
            let span = max_z - min_z;
            let expected = vehicle.spec.wheel_base;
            assert!(
                (span - expected).abs() < 1e-4,
                "{kind:?} wheel anchors span {span:.2} m but spec declares {expected:.2} m"
            );
        }
        for kind in [VehicleKind::Van, VehicleKind::UrbanBus, VehicleKind::Tram] {
            let vehicle = VehicleAsset::from_preset("axle-check", kind);
            let steerable = vehicle
                .wheels
                .iter()
                .filter(|wheel| wheel.steerable)
                .count();
            assert_eq!(steerable, 2, "only the forward axle steers for {kind:?}");
        }
    }

    #[test]
    fn every_vehicle_preset_exposes_a_valid_driver_anchor() {
        for kind in [
            VehicleKind::ThreeWheeler,
            VehicleKind::Motorcycle,
            VehicleKind::ElectricScooter,
            VehicleKind::CompactCar,
            VehicleKind::Sedan,
            VehicleKind::Van,
            VehicleKind::UrbanBus,
            VehicleKind::Tram,
            VehicleKind::Boat,
        ] {
            let vehicle = VehicleAsset::from_preset("seat-anchor", kind);
            let seat = vehicle
                .driver_seat()
                .expect("preset must provide a driver anchor");
            assert!(seat
                .local_pos
                .iter()
                .all(|coordinate| coordinate.is_finite()));
        }
    }

    #[test]
    fn wheel_animation_tracks_rolling_distance_and_front_steering() {
        let asset = VehicleAsset::from_preset("car", VehicleKind::Sedan);
        let mut state = VehicleState::default();
        state.forward_speed = 8.0;
        state.steer_angle = 0.4;
        let mut wheels = vec![WheelState::default(); asset.wheels.len()];

        update_vehicle_wheel_animation(&asset, &state, &mut wheels, 1.0 / 60.0);

        for (spec, wheel) in asset.wheels.iter().zip(wheels.iter()) {
            let expected_spin = (-(8.0 / spec.radius) / 60.0).rem_euclid(std::f32::consts::TAU);
            assert!((wheel.spin_angle - expected_spin).abs() < 1e-5);
            assert_eq!(
                wheel.steer_angle_rad,
                if spec.steerable { 0.4 } else { 0.0 }
            );
        }
    }

    #[test]
    fn suspension_raycast_samples_track_terrain_height() {
        let asset = VehicleAsset::from_preset("suspension-sample", VehicleKind::Sedan);
        let flat = sample_vehicle_suspension_compression(
            &asset,
            Vec3::ZERO,
            Quat::IDENTITY,
            |origin, _| Some(origin.y),
        );
        let bump = sample_vehicle_suspension_compression(
            &asset,
            Vec3::ZERO,
            Quat::IDENTITY,
            |origin, _| Some(origin.y - 0.04),
        );
        let dip = sample_vehicle_suspension_compression(
            &asset,
            Vec3::ZERO,
            Quat::IDENTITY,
            |origin, _| Some(origin.y + 0.04),
        );
        assert_eq!(flat.len(), asset.wheels.len());
        assert!(bump.iter().zip(&flat).all(|(b, f)| b > f));
        assert!(dip.iter().zip(&flat).all(|(d, f)| d < f));
        assert!(sample_vehicle_suspension_compression(
            &asset,
            Vec3::ZERO,
            Quat::IDENTITY,
            |_, _| None
        )
        .iter()
        .all(|compression| *compression == 0.0));
    }

    #[test]
    fn suspension_forces_hold_flat_vehicle_and_move_sprung_mass_on_bump() {
        let asset = VehicleAsset::from_preset("sprung-mass", VehicleKind::Sedan);
        let nominal = asset
            .wheels
            .iter()
            .map(|wheel| {
                (asset.mass_kg * 9.80665
                    / asset.wheels.len() as f32
                    / wheel.suspension_stiffness.max(1.0))
                .clamp(0.0, wheel.suspension_rest)
            })
            .collect::<Vec<_>>();
        let mut state = VehicleState::default();
        apply_vehicle_suspension_forces(&asset, &mut state, &nominal, 1.0 / 60.0);
        assert!(state.grounded);
        assert!(
            state.velocity[1].abs() < 1e-5,
            "static spring load should balance gravity"
        );
        let raised = nominal
            .iter()
            .map(|compression| compression + 0.04)
            .collect::<Vec<_>>();
        apply_vehicle_suspension_forces(&asset, &mut state, &raised, 1.0 / 60.0);
        assert!(
            state.velocity[1] > 0.0 && state.position[1] > 0.0,
            "bump should transfer spring force to the chassis"
        );
        let airborne = vec![0.0; asset.wheels.len()];
        for _ in 0..5 {
            apply_vehicle_suspension_forces(&asset, &mut state, &airborne, 1.0 / 60.0);
        }
        assert!(!state.grounded);
        assert!(
            state.velocity[1] < 0.0,
            "airborne chassis should accelerate under gravity"
        );
    }

    #[test]
    fn physics_suspension_sampling_ignores_the_vehicle_and_hits_road() {
        use engine_physics::{BodyKind, ColliderShapeDesc, RigidBodyDesc};

        let asset = VehicleAsset::from_preset("physics-suspension", VehicleKind::Sedan);
        let vehicle = EntityId::new_v4();
        let floor = EntityId::new_v4();
        let mut physics = PhysicsWorld::default();
        physics.add_body(
            floor,
            Vec3::new(0.0, -0.1, 0.0),
            Quat::IDENTITY,
            &RigidBodyDesc {
                kind: BodyKind::Static,
                shape: ColliderShapeDesc::Box {
                    half_extents: [10.0, 0.1, 10.0],
                },
                ..Default::default()
            },
        );
        physics.add_body(
            vehicle,
            Vec3::new(0.0, 0.5, 0.0),
            Quat::IDENTITY,
            &RigidBodyDesc {
                kind: BodyKind::Kinematic,
                shape: ColliderShapeDesc::Box {
                    half_extents: [1.0, 0.5, 2.0],
                },
                ..Default::default()
            },
        );
        let compression = sample_vehicle_suspension_from_physics(
            &asset,
            vehicle,
            Vec3::ZERO,
            Quat::IDENTITY,
            &mut physics,
        );
        assert_eq!(compression.len(), asset.wheels.len());
        for (sample, wheel) in compression.iter().zip(&asset.wheels) {
            let expected = (asset.mass_kg * 9.80665
                / asset.wheels.len() as f32
                / wheel.suspension_stiffness.max(1.0))
            .clamp(0.0, wheel.suspension_rest);
            assert!(
                (sample - expected).abs() < 1e-4,
                "vehicle collider must be ignored and ground contact retained"
            );
        }
    }
}
