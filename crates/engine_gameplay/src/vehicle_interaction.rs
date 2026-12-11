//! Generic Contextual Vehicle Approach, Door Articulation, Seat Alignment, Steering-Wheel Hand IK,
//! Pedal Foot IK & Interruptible Exit (`engine_gameplay::vehicle_interaction`) — Mandate §8.
//!
//! Replaces instant vehicle teleportation with a clean, interruptible state machine usable on
//! automobiles, buses, motorcycles, scooters, or any custom vehicle/interactive station:
//! 1. `ApproachingEntry`: walks/aligns character toward external door/mount entry anchor (interruptible!)
//! 2. `OpeningDoor`: reaches door handle with Hand IK while opening articulated vehicle door
//! 3. `EnteringSeat`: motion-warped cubic Hermite arc from entry anchor onto `driver_seat_local` + closes door
//! 4. `SeatedDriving`: computes live 3D world-space **Left & Right Hand IK targets on the rotating Steering Wheel**
//!    (or handlebars) + **Right & Left Foot IK targets on Throttle & Brake Pedals**!
//! 5. `ExitingVehicle`: opens door, steps smoothly out to unobstructed ground exit anchor, closes door.

use crate::vehicle::VehicleKind;
use engine_core::world::EntityId;
use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum VehicleMountPhase {
    #[default]
    None,
    ApproachingEntry,
    OpeningDoor,
    EnteringSeat,
    SeatedDriving,
    ExitingVehicle,
}

/// Complete per-frame IK & transform targets produced by `ContextualVehicleController`.
#[derive(Debug, Clone, Copy)]
pub struct VehicleCharacterPoseTargets {
    pub phase: VehicleMountPhase,
    pub character_world_pos: Vec3,
    pub character_world_rot: Quat,
    /// `(world_pos, world_rot, weight)` for Left Hand (9-o'clock wheel / left handlebar).
    pub left_hand_ik: Option<(Vec3, Quat, f32)>,
    /// `(world_pos, world_rot, weight)` for Right Hand (3-o'clock wheel / right handlebar / door handle).
    pub right_hand_ik: Option<(Vec3, Quat, f32)>,
    /// `(world_pos, weight)` for Left Foot (clutch / brake / footrest).
    pub left_foot_ik: Option<(Vec3, f32)>,
    /// `(world_pos, weight)` for Right Foot (throttle / brake pedal).
    pub right_foot_ik: Option<(Vec3, f32)>,
    /// `0.0` = standing upright, `1.0` = fully seated hips compression.
    pub seated_blend_01: f32,
    pub request_door_open: Option<bool>,
}

/// Configurable vehicle interaction anchor layout (derived automatically from `VehicleAsset` / `VehicleKind`
/// or overridden per vehicle prefab).
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct VehicleInteractionAnchors {
    pub has_hinged_door: bool,
    pub entry_stand_local: Vec3,
    pub door_handle_local: Vec3,
    pub seat_hips_local: Vec3,
    pub steering_center_local: Vec3,
    pub steering_radius_m: f32,
    pub steering_tilt_rad: f32,
    pub left_pedal_local: Vec3,
    pub right_pedal_local: Vec3,
}

impl VehicleInteractionAnchors {
    pub fn for_vehicle(kind: VehicleKind, driver_seat_local: Vec3) -> Self {
        match kind {
            VehicleKind::Motorcycle | VehicleKind::ElectricScooter => Self {
                has_hinged_door: false,
                entry_stand_local: driver_seat_local + Vec3::new(-0.68, -driver_seat_local.y, 0.0),
                door_handle_local: driver_seat_local + Vec3::new(-0.24, 0.34, 0.42),
                seat_hips_local: driver_seat_local,
                steering_center_local: driver_seat_local + Vec3::new(0.0, 0.36, 0.46),
                steering_radius_m: 0.26,
                steering_tilt_rad: -0.18,
                left_pedal_local: driver_seat_local + Vec3::new(-0.18, -0.46, 0.16),
                right_pedal_local: driver_seat_local + Vec3::new(0.18, -0.46, 0.16),
            },
            VehicleKind::UrbanBus => Self {
                has_hinged_door: true,
                entry_stand_local: driver_seat_local
                    + Vec3::new(-1.05, -driver_seat_local.y, -0.10),
                door_handle_local: driver_seat_local + Vec3::new(-0.58, 0.18, 0.35),
                seat_hips_local: driver_seat_local,
                steering_center_local: driver_seat_local + Vec3::new(0.0, 0.32, 0.46),
                steering_radius_m: 0.24,
                steering_tilt_rad: -0.62,
                left_pedal_local: driver_seat_local + Vec3::new(-0.14, -0.46, 0.50),
                right_pedal_local: driver_seat_local + Vec3::new(0.14, -0.46, 0.52),
            },
            _ => Self {
                has_hinged_door: true,
                entry_stand_local: Vec3::new(
                    driver_seat_local.x - 0.92,
                    0.0,
                    driver_seat_local.z - 0.05,
                ),
                door_handle_local: Vec3::new(
                    driver_seat_local.x - 0.48,
                    0.86,
                    driver_seat_local.z + 0.15,
                ),
                seat_hips_local: driver_seat_local,
                steering_center_local: driver_seat_local + Vec3::new(0.0, 0.30, 0.42),
                steering_radius_m: 0.19,
                steering_tilt_rad: -0.34,
                left_pedal_local: driver_seat_local + Vec3::new(-0.13, -0.42, 0.56),
                right_pedal_local: driver_seat_local + Vec3::new(0.13, -0.42, 0.58),
            },
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ContextualVehicleController {
    pub phase: VehicleMountPhase,
    pub vehicle_entity: Option<EntityId>,
    pub anchors: Option<VehicleInteractionAnchors>,
    pub phase_elapsed_s: f32,
    pub start_world_pos: Vec3,
    pub start_world_yaw: f32,
    pub exit_target_world_pos: Vec3,
    door_cmd_sent: bool,
}

impl ContextualVehicleController {
    pub fn is_active(&self) -> bool {
        self.phase != VehicleMountPhase::None
    }

    pub fn is_transitioning(&self) -> bool {
        matches!(
            self.phase,
            VehicleMountPhase::ApproachingEntry
                | VehicleMountPhase::OpeningDoor
                | VehicleMountPhase::EnteringSeat
                | VehicleMountPhase::ExitingVehicle
        )
    }

    pub fn is_interruptible(&self) -> bool {
        matches!(
            self.phase,
            VehicleMountPhase::ApproachingEntry | VehicleMountPhase::OpeningDoor
        )
    }

    /// Cancels an in-progress approach or door-opening interaction cleanly (e.g. if player dodges or takes damage!).
    pub fn interrupt(&mut self) -> Option<bool> {
        if self.is_interruptible() {
            let close_door = (self.phase == VehicleMountPhase::OpeningDoor).then_some(false);
            self.phase = VehicleMountPhase::None;
            self.vehicle_entity = None;
            self.anchors = None;
            self.phase_elapsed_s = 0.0;
            return close_door;
        }
        None
    }

    /// Begins contextual vehicle approach -> door open -> seat entry!
    pub fn begin_enter(
        &mut self,
        vehicle_id: EntityId,
        kind: VehicleKind,
        driver_seat_local: Vec3,
        char_pos: Vec3,
        char_yaw: f32,
        vehicle_pos: Vec3,
        vehicle_rot: Quat,
    ) {
        let anchors = VehicleInteractionAnchors::for_vehicle(kind, driver_seat_local);
        let entry_world = vehicle_pos + vehicle_rot * anchors.entry_stand_local;
        self.vehicle_entity = Some(vehicle_id);
        self.anchors = Some(anchors);
        self.start_world_pos = char_pos;
        self.start_world_yaw = char_yaw;
        self.phase_elapsed_s = 0.0;
        self.door_cmd_sent = false;
        self.phase = if char_pos.distance(entry_world) > 0.55 {
            VehicleMountPhase::ApproachingEntry
        } else if anchors.has_hinged_door {
            VehicleMountPhase::OpeningDoor
        } else {
            VehicleMountPhase::EnteringSeat
        };
    }

    /// Begins smooth vehicle exit toward `exit_world_pos`.
    pub fn begin_exit(&mut self, current_seat_world: Vec3, current_yaw: f32, exit_world_pos: Vec3) {
        self.start_world_pos = current_seat_world;
        self.start_world_yaw = current_yaw;
        self.exit_target_world_pos = exit_world_pos;
        self.phase_elapsed_s = 0.0;
        self.door_cmd_sent = false;
        self.phase = VehicleMountPhase::ExitingVehicle;
    }

    pub fn force_reset(&mut self) {
        *self = Self::default();
    }

    /// Advances the contextual vehicle interaction & computes exact world transform + Steering Wheel Hand IK
    /// + Pedal Foot IK targets for this frame!
    #[allow(clippy::too_many_arguments)]
    pub fn tick(
        &mut self,
        vehicle_pos: Vec3,
        vehicle_rot: Quat,
        steer_angle_rad: f32,
        throttle_01: f32,
        brake_01: f32,
        dt: f32,
    ) -> VehicleCharacterPoseTargets {
        let Some(anchors) = self.anchors else {
            return VehicleCharacterPoseTargets {
                phase: VehicleMountPhase::None,
                character_world_pos: vehicle_pos,
                character_world_rot: vehicle_rot,
                left_hand_ik: None,
                right_hand_ik: None,
                left_foot_ik: None,
                right_foot_ik: None,
                seated_blend_01: 0.0,
                request_door_open: None,
            };
        };

        self.phase_elapsed_s += dt.max(0.0);
        let entry_world = Vec3::new(
            (vehicle_pos + vehicle_rot * anchors.entry_stand_local).x,
            vehicle_pos.y,
            (vehicle_pos + vehicle_rot * anchors.entry_stand_local).z,
        );
        // `seat_hips_local` describes the anatomical pelvis anchor in the vehicle,
        // while `character_world_pos` is consumed as the actor/root transform by PIE.
        // Returning the pelvis point as the actor origin lifted the whole rig by the
        // seat height and made steering-wheel IK targets unreachable. Keep the root
        // on the vehicle floor plane; the seated pose supplies the pelvis compression.
        // The character origin is at the feet. Place it slightly forward of the
        // pelvis anchor so the chest/arms sit within reach of a conventional wheel.
        let seat_world = vehicle_pos
            + vehicle_rot
                * Vec3::new(
                    anchors.seat_hips_local.x + 0.12,
                    0.0,
                    anchors.seat_hips_local.z + 0.30,
                );
        let handle_world = vehicle_pos + vehicle_rot * anchors.door_handle_local;

        match self.phase {
            VehicleMountPhase::ApproachingEntry => {
                let dur = 0.26_f32;
                let u = (self.phase_elapsed_s / dur).clamp(0.0, 1.0);
                let pos = self.start_world_pos.lerp(entry_world, u);
                let to_door = (seat_world - pos).with_y(0.0).normalize_or_zero();
                let face_rot = if to_door.length_squared() > 0.1 {
                    Quat::from_rotation_y(to_door.x.atan2(to_door.z))
                } else {
                    vehicle_rot
                };
                if u >= 1.0 {
                    self.phase_elapsed_s = 0.0;
                    self.door_cmd_sent = false;
                    self.start_world_pos = entry_world;
                    self.phase = if anchors.has_hinged_door {
                        VehicleMountPhase::OpeningDoor
                    } else {
                        VehicleMountPhase::EnteringSeat
                    };
                }
                VehicleCharacterPoseTargets {
                    phase: self.phase,
                    character_world_pos: pos,
                    character_world_rot: Quat::from_rotation_y(self.start_world_yaw)
                        .slerp(face_rot, u),
                    left_hand_ik: None,
                    right_hand_ik: None,
                    left_foot_ik: None,
                    right_foot_ik: None,
                    seated_blend_01: 0.0,
                    request_door_open: None,
                }
            }
            VehicleMountPhase::OpeningDoor => {
                let dur = 0.24_f32;
                let u = (self.phase_elapsed_s / dur).clamp(0.0, 1.0);
                let mut door_cmd = None;
                if !self.door_cmd_sent {
                    self.door_cmd_sent = true;
                    door_cmd = Some(true);
                }
                let reach_w = (u * std::f32::consts::PI).sin().clamp(0.0, 1.0);
                let to_door = (seat_world - entry_world).with_y(0.0).normalize_or_zero();
                let face_rot = if to_door.length_squared() > 0.1 {
                    Quat::from_rotation_y(to_door.x.atan2(to_door.z))
                } else {
                    vehicle_rot
                };
                if u >= 1.0 {
                    self.phase_elapsed_s = 0.0;
                    self.door_cmd_sent = false;
                    self.start_world_pos = entry_world;
                    self.phase = VehicleMountPhase::EnteringSeat;
                }
                VehicleCharacterPoseTargets {
                    phase: self.phase,
                    character_world_pos: entry_world,
                    character_world_rot: face_rot,
                    left_hand_ik: Some((handle_world, face_rot, reach_w)),
                    right_hand_ik: None,
                    left_foot_ik: None,
                    right_foot_ik: None,
                    seated_blend_01: 0.0,
                    request_door_open: door_cmd,
                }
            }
            VehicleMountPhase::EnteringSeat => {
                let dur = 0.34_f32;
                let u = (self.phase_elapsed_s / dur).clamp(0.0, 1.0);
                let smooth = u * u * (3.0 - 2.0 * u);
                let apex = self.start_world_pos.lerp(seat_world, 0.5) + Vec3::Y * 0.14;
                let one_m = 1.0 - smooth;
                let pos = self.start_world_pos * (one_m * one_m)
                    + apex * (2.0 * one_m * smooth)
                    + seat_world * (smooth * smooth);
                let to_door = (seat_world - self.start_world_pos)
                    .with_y(0.0)
                    .normalize_or_zero();
                let start_rot = if to_door.length_squared() > 0.1 {
                    Quat::from_rotation_y(to_door.x.atan2(to_door.z))
                } else {
                    vehicle_rot
                };
                let rot = start_rot.slerp(vehicle_rot, smooth).normalize();
                let mut door_cmd = None;
                if u >= 0.85 && !self.door_cmd_sent && anchors.has_hinged_door {
                    self.door_cmd_sent = true;
                    door_cmd = Some(false); // Close door once seated!
                }
                if u >= 1.0 {
                    self.phase_elapsed_s = 0.0;
                    self.phase = VehicleMountPhase::SeatedDriving;
                }
                let (lh, rh, lf, rf) = Self::compute_wheel_and_pedal_ik(
                    &anchors,
                    vehicle_pos,
                    vehicle_rot,
                    steer_angle_rad,
                    throttle_01,
                    brake_01,
                    smooth,
                );
                VehicleCharacterPoseTargets {
                    phase: self.phase,
                    character_world_pos: pos,
                    character_world_rot: rot,
                    left_hand_ik: Some(lh),
                    right_hand_ik: Some(rh),
                    left_foot_ik: Some(lf),
                    right_foot_ik: Some(rf),
                    seated_blend_01: smooth,
                    request_door_open: door_cmd,
                }
            }
            VehicleMountPhase::SeatedDriving => {
                let (lh, rh, lf, rf) = Self::compute_wheel_and_pedal_ik(
                    &anchors,
                    vehicle_pos,
                    vehicle_rot,
                    steer_angle_rad,
                    throttle_01,
                    brake_01,
                    1.0,
                );
                VehicleCharacterPoseTargets {
                    phase: VehicleMountPhase::SeatedDriving,
                    character_world_pos: seat_world,
                    character_world_rot: vehicle_rot,
                    left_hand_ik: Some(lh),
                    right_hand_ik: Some(rh),
                    left_foot_ik: Some(lf),
                    right_foot_ik: Some(rf),
                    seated_blend_01: 1.0,
                    request_door_open: None,
                }
            }
            VehicleMountPhase::ExitingVehicle => {
                let dur = 0.36_f32;
                let u = (self.phase_elapsed_s / dur).clamp(0.0, 1.0);
                let smooth = u * u * (3.0 - 2.0 * u);
                let mut door_cmd = None;
                if !self.door_cmd_sent && anchors.has_hinged_door {
                    self.door_cmd_sent = true;
                    door_cmd = Some(true);
                }
                let pos = seat_world.lerp(self.exit_target_world_pos, smooth);
                let out_dir = (self.exit_target_world_pos - seat_world)
                    .with_y(0.0)
                    .normalize_or_zero();
                let end_rot = if out_dir.length_squared() > 0.1 {
                    Quat::from_rotation_y(out_dir.x.atan2(out_dir.z))
                } else {
                    vehicle_rot
                };
                let rot = vehicle_rot.slerp(end_rot, smooth).normalize();
                if u >= 1.0 {
                    if anchors.has_hinged_door {
                        door_cmd = Some(false);
                    }
                    self.phase = VehicleMountPhase::None;
                    self.vehicle_entity = None;
                }
                VehicleCharacterPoseTargets {
                    phase: self.phase,
                    character_world_pos: pos,
                    character_world_rot: rot,
                    left_hand_ik: None,
                    right_hand_ik: None,
                    left_foot_ik: None,
                    right_foot_ik: None,
                    seated_blend_01: 1.0 - smooth,
                    request_door_open: door_cmd,
                }
            }
            VehicleMountPhase::None => VehicleCharacterPoseTargets {
                phase: VehicleMountPhase::None,
                character_world_pos: self.exit_target_world_pos,
                character_world_rot: vehicle_rot,
                left_hand_ik: None,
                right_hand_ik: None,
                left_foot_ik: None,
                right_foot_ik: None,
                seated_blend_01: 0.0,
                request_door_open: None,
            },
        }
    }

    fn compute_wheel_and_pedal_ik(
        anchors: &VehicleInteractionAnchors,
        vehicle_pos: Vec3,
        vehicle_rot: Quat,
        steer_angle_rad: f32,
        throttle_01: f32,
        brake_01: f32,
        weight: f32,
    ) -> (
        (Vec3, Quat, f32),
        (Vec3, Quat, f32),
        (Vec3, f32),
        (Vec3, f32),
    ) {
        // `steer_angle_rad` is the steering-wheel angle in radians (PIE converts the
        // road-wheel input to wheel rotation before calling this controller). Apply
        // it once, matching the 3D wheel transform in `pie_loop.rs`.
        let wheel_spin = -steer_angle_rad.clamp(-1.45, 1.45);
        let wheel_local_rot =
            Quat::from_rotation_x(anchors.steering_tilt_rad) * Quat::from_rotation_z(wheel_spin);
        let wheel_world_rot = (vehicle_rot * wheel_local_rot).normalize();
        let wheel_center_world = vehicle_pos + vehicle_rot * anchors.steering_center_local;

        // 9-o'clock (`-X`) and 3-o'clock (`+X`) grip points on the steering wheel rim!
        let r = anchors.steering_radius_m;
        let left_grip_world = wheel_center_world + wheel_world_rot * Vec3::new(-r, 0.0, 0.0);
        let right_grip_world = wheel_center_world + wheel_world_rot * Vec3::new(r, 0.0, 0.0);

        // Depress throttle / brake pedals along forward/down axis based on live driver input
        let left_pedal_depress = Vec3::new(
            0.0,
            -0.025 * brake_01.clamp(0.0, 1.0),
            0.04 * brake_01.clamp(0.0, 1.0),
        );
        let right_pedal_depress = Vec3::new(
            0.0,
            -0.03 * throttle_01.clamp(0.0, 1.0),
            0.05 * throttle_01.clamp(0.0, 1.0),
        );
        let left_pedal_world =
            vehicle_pos + vehicle_rot * (anchors.left_pedal_local + left_pedal_depress);
        let right_pedal_world =
            vehicle_pos + vehicle_rot * (anchors.right_pedal_local + right_pedal_depress);

        (
            (left_grip_world, wheel_world_rot, weight),
            (right_grip_world, wheel_world_rot, weight),
            (left_pedal_world, weight * 0.85),
            (right_pedal_world, weight * 0.90),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contextual_vehicle_mount_runs_approach_door_seat_wheel_ik_interruption_and_exit() {
        let vid = EntityId::from_u128(42);
        let mut ctrl = ContextualVehicleController::default();

        // 1. Interruptible approach
        ctrl.begin_enter(
            vid,
            VehicleKind::Sedan,
            Vec3::new(-0.38, 0.60, 0.12),
            Vec3::new(-2.4, 0.0, 0.0),
            0.0,
            Vec3::ZERO,
            Quat::IDENTITY,
        );
        assert_eq!(ctrl.phase, VehicleMountPhase::ApproachingEntry);
        assert!(ctrl.is_interruptible());
        ctrl.interrupt();
        assert_eq!(ctrl.phase, VehicleMountPhase::None);

        // 2. Full mount sequence -> SeatedDriving with Steering-Wheel Hand IK & Pedal Foot IK
        ctrl.begin_enter(
            vid,
            VehicleKind::Sedan,
            Vec3::new(-0.38, 0.60, 0.12),
            Vec3::new(-2.0, 0.0, 0.0),
            0.0,
            Vec3::ZERO,
            Quat::IDENTITY,
        );
        let mut saw_door_open = false;
        let mut saw_door_close = false;
        let mut last = ctrl.tick(Vec3::ZERO, Quat::IDENTITY, 0.0, 0.0, 0.0, 0.016);
        for _ in 0..80 {
            last = ctrl.tick(Vec3::ZERO, Quat::IDENTITY, 0.35, 1.0, 0.0, 0.016);
            if last.request_door_open == Some(true) {
                saw_door_open = true;
            }
            if last.request_door_open == Some(false) {
                saw_door_close = true;
            }
        }
        assert!(saw_door_open && saw_door_close);
        assert_eq!(ctrl.phase, VehicleMountPhase::SeatedDriving);
        let (lh_pos, _, lh_w) = last.left_hand_ik.unwrap();
        let (rh_pos, _, rh_w) = last.right_hand_ik.unwrap();
        assert!(lh_w > 0.99 && rh_w > 0.99);
        // Turning wheel right (+steer_angle -> negative Z spin) raises left hand and lowers right hand!
        assert!((lh_pos.y - rh_pos.y).abs() > 0.08);
        assert!(last.right_foot_ik.is_some() && last.left_foot_ik.is_some());

        // 3. Smooth exit back to ground
        ctrl.begin_exit(last.character_world_pos, 0.0, Vec3::new(-1.65, 0.0, 0.12));
        for _ in 0..30 {
            last = ctrl.tick(Vec3::ZERO, Quat::IDENTITY, 0.0, 0.0, 0.0, 0.016);
        }
        assert_eq!(ctrl.phase, VehicleMountPhase::None);
        assert!(
            last.character_world_pos
                .distance(Vec3::new(-1.65, 0.0, 0.12))
                < 0.05
        );
    }
}
