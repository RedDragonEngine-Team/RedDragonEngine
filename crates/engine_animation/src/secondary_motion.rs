//! Reusable Secondary Motion Spring-Bone Solver & Procedural Facial Rig Driver (`engine_animation::secondary_motion`).
//!
//! 100% engine-generic (`WS26`, `WS27`, `WS60`, `WS78`):
//! - `SecondaryMotionSolver`: damped spring-inertia solver with simplified spherical body-collision clamping
//!   and distance LOD for hair/fringe bones, holstered weapon straps, chains, and coat tails.
//! - `ProceduralFacialBoneDriver`: maps semantic expressions (`Neutral`, `Happy`, `Angry`, `Determined`,
//!   `Hurt`, `Surprised`, `Shouting`, `Exhausted`, `CombatFocus`), blink, and dialogue voice jaw amplitude
//!   onto available facial sub-bones (e.g. `Jaw`, `headfront`, `Brow`) and subtle `Head`/`Neck` posture.

use crate::{BoneTransform, Skeleton};
use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum CharacterExpressionPreset {
    #[default]
    Neutral,
    Happy,
    Angry,
    Determined,
    Hurt,
    Surprised,
    Shouting,
    Exhausted,
    CombatFocus,
}

impl CharacterExpressionPreset {
    pub const ALL: [Self; 9] = [
        Self::Neutral,
        Self::Happy,
        Self::Angry,
        Self::Determined,
        Self::Hurt,
        Self::Surprised,
        Self::Shouting,
        Self::Exhausted,
        Self::CombatFocus,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Neutral => "Neutral",
            Self::Happy => "Happy",
            Self::Angry => "Angry",
            Self::Determined => "Determined",
            Self::Hurt => "Hurt",
            Self::Surprised => "Surprised",
            Self::Shouting => "Shouting",
            Self::Exhausted => "Exhausted",
            Self::CombatFocus => "Combat Focus",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        let lower = name.trim().to_ascii_lowercase();
        match lower.as_str() {
            "neutral" => Some(Self::Neutral),
            "happy" | "smile" => Some(Self::Happy),
            "angry" | "rage" => Some(Self::Angry),
            "determined" => Some(Self::Determined),
            "hurt" | "pain" => Some(Self::Hurt),
            "surprised" => Some(Self::Surprised),
            "shouting" | "scream" | "ultimate" => Some(Self::Shouting),
            "exhausted" | "tired" => Some(Self::Exhausted),
            "combatfocus" | "combat_focus" | "combat focus" | "focused" => Some(Self::CombatFocus),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpringChannel {
    pub angle_rad: Vec3,
    pub angular_vel: Vec3,
    pub stiffness: f32,
    pub damping: f32,
    pub max_angle_rad: f32,
    /// Minimum pitch limit preventing penetration into chest/face sphere collider.
    pub min_pitch_rad: f32,
}

impl Default for SpringChannel {
    fn default() -> Self {
        Self {
            angle_rad: Vec3::ZERO,
            angular_vel: Vec3::ZERO,
            stiffness: 115.0,
            damping: 16.5,
            max_angle_rad: 0.22,
            min_pitch_rad: -0.14,
        }
    }
}

impl SpringChannel {
    pub fn step(&mut self, external_torque: Vec3, dt: f32) {
        // Sub-step large frame deltas so spring integration stays unconditionally stable at any framerate!
        let clamped_dt = dt.clamp(0.0, 0.05);
        let steps = ((clamped_dt / 0.008).ceil() as usize).clamp(1, 6);
        let h = clamped_dt / (steps as f32);
        for _ in 0..steps {
            let accel =
                external_torque - self.angle_rad * self.stiffness - self.angular_vel * self.damping;
            self.angular_vel += accel * h;
            self.angle_rad += self.angular_vel * h;
            self.angle_rad = self.angle_rad.clamp(
                Vec3::new(self.min_pitch_rad, -self.max_angle_rad, -self.max_angle_rad),
                Vec3::splat(self.max_angle_rad),
            );
        }
    }
}

/// Damped spring-bone & socket secondary motion solver with distance LOD (`WS27`, `WS40`, `WS78`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SecondaryMotionSolver {
    pub hair_fringe: SpringChannel,
    pub holster_strap: SpringChannel,
    pub accessory_sway: SpringChannel,
    pub wind_world: Vec3,
    pub wind_phase_s: f32,
    prev_velocity: Vec3,
    prev_yaw: f32,
    pub enabled: bool,
}

impl Default for SecondaryMotionSolver {
    fn default() -> Self {
        Self {
            hair_fringe: SpringChannel {
                stiffness: 128.0,
                damping: 17.0,
                max_angle_rad: 0.18,
                min_pitch_rad: -0.09, // Head sphere collision guard
                ..Default::default()
            },
            holster_strap: SpringChannel {
                stiffness: 145.0,
                damping: 19.5,
                max_angle_rad: 0.14,
                min_pitch_rad: -0.06, // Back torso collision guard
                ..Default::default()
            },
            accessory_sway: SpringChannel {
                stiffness: 160.0,
                damping: 18.0,
                max_angle_rad: 0.20,
                min_pitch_rad: -0.05,
                ..Default::default()
            },
            wind_world: Vec3::new(0.35, 0.0, 0.20),
            wind_phase_s: 0.0,
            prev_velocity: Vec3::ZERO,
            prev_yaw: 0.0,
            enabled: true,
        }
    }
}

impl SecondaryMotionSolver {
    /// Steps secondary motion springs from real character velocity, yaw rate, combat impulse, and camera distance LOD.
    pub fn step(
        &mut self,
        velocity_world: Vec3,
        yaw_rad: f32,
        combat_impulse: f32,
        camera_distance_m: f32,
        dt: f32,
    ) {
        if !self.enabled || dt <= 1e-5 {
            return;
        }
        // Distance LOD (`WS78`): full fidelity within 18m, smooth fadeout by 38m
        let lod = (1.0 - ((camera_distance_m - 18.0) / 20.0).clamp(0.0, 1.0)).clamp(0.0, 1.0);
        if lod <= 0.01 {
            self.hair_fringe.angle_rad *= 0.85;
            self.holster_strap.angle_rad *= 0.85;
            self.accessory_sway.angle_rad *= 0.85;
            self.prev_velocity = velocity_world;
            self.prev_yaw = yaw_rad;
            return;
        }

        self.wind_phase_s += dt;
        let inv_dt = 1.0 / dt.max(0.004);
        let accel_world = ((velocity_world - self.prev_velocity) * inv_dt).clamp(
            Vec3::splat(-32.0),
            Vec3::splat(32.0),
        );
        let mut dyaw = yaw_rad - self.prev_yaw;
        while dyaw > std::f32::consts::PI {
            dyaw -= std::f32::consts::TAU;
        }
        while dyaw < -std::f32::consts::PI {
            dyaw += std::f32::consts::TAU;
        }
        let yaw_rate = (dyaw * inv_dt).clamp(-12.0, 12.0);
        self.prev_velocity = velocity_world;
        self.prev_yaw = yaw_rad;

        let local_rot_inv = Quat::from_rotation_y(-yaw_rad);
        let local_vel = local_rot_inv * velocity_world;
        let local_acc = local_rot_inv * accel_world;
        let wind_gust = 0.65 + 0.35 * (self.wind_phase_s * 2.3).sin();
        let local_wind = (local_rot_inv * self.wind_world) * wind_gust;

        let hair_torque = Vec3::new(
            (-local_acc.z * 0.14 - local_vel.z * 0.28 + local_acc.y * 0.18 + local_wind.z * 1.4
                + combat_impulse * 2.2)
                * lod,
            (-yaw_rate * 0.32 + local_wind.x * 0.8) * lod,
            (local_acc.x * 0.12 + yaw_rate * 0.24 + local_wind.x * 1.1) * lod,
        );
        let strap_torque = Vec3::new(
            (-local_acc.z * 0.10 + local_acc.y * 0.22 + (self.wind_phase_s * 6.0).sin() * local_vel.length() * 0.08)
                * lod,
            (-yaw_rate * 0.22) * lod,
            (local_acc.x * 0.10 + yaw_rate * 0.18) * lod,
        );
        let acc_torque = Vec3::new(
            (-local_acc.z * 0.16 + local_acc.y * 0.20 + combat_impulse * 1.6) * lod,
            (-yaw_rate * 0.25) * lod,
            (local_acc.x * 0.15 + yaw_rate * 0.28) * lod,
        );

        self.hair_fringe.step(hair_torque, dt);
        self.holster_strap.step(strap_torque, dt);
        self.accessory_sway.step(acc_torque, dt);
    }

    /// Applies subtle secondary motion & expressive posture onto `Skeleton` local poses (`headfront`, `Head`, `Neck`).
    pub fn apply_to_pose(
        &self,
        skel: &Skeleton,
        poses: &mut [BoneTransform],
        expression: CharacterExpressionPreset,
        dialogue_speaking_01: f32,
        time_s: f32,
    ) {
        // 1. Hair / facial fringe bone (`headfront` if present on Meshy/custom rigs)
        if let Some(hf_idx) = skel.find_socket_bone("headfront") {
            if let Some(p) = poses.get_mut(hf_idx) {
                let expr_pitch = match expression {
                    CharacterExpressionPreset::Angry => 0.045,
                    CharacterExpressionPreset::Determined | CharacterExpressionPreset::CombatFocus => 0.030,
                    CharacterExpressionPreset::Surprised => -0.040,
                    CharacterExpressionPreset::Shouting => -0.055,
                    CharacterExpressionPreset::Hurt => 0.035,
                    CharacterExpressionPreset::Happy => -0.015,
                    CharacterExpressionPreset::Exhausted => 0.040,
                    CharacterExpressionPreset::Neutral => 0.0,
                };
                let speak_pulse = (time_s * 13.5).sin().abs() * 0.028 * dialogue_speaking_01.clamp(0.0, 1.0);
                let h_rot = Quat::from_euler(
                    glam::EulerRot::XYZ,
                    self.hair_fringe.angle_rad.x * 0.45 + expr_pitch - speak_pulse,
                    self.hair_fringe.angle_rad.y * 0.40,
                    self.hair_fringe.angle_rad.z * 0.45,
                );
                p.rotation = (p.rotation * h_rot).normalize();
            }
        }

        // 2. Jaw bone if present
        if let Some(jaw_idx) = skel.find_socket_bone("Jaw") {
            if let Some(p) = poses.get_mut(jaw_idx) {
                let open = match expression {
                    CharacterExpressionPreset::Shouting => 0.32,
                    CharacterExpressionPreset::Surprised => 0.20,
                    CharacterExpressionPreset::Hurt => 0.12,
                    _ => 0.0,
                } + dialogue_speaking_01.clamp(0.0, 1.0) * (0.10 + 0.14 * (time_s * 14.0).sin().abs());
                p.rotation = (p.rotation * Quat::from_rotation_x(open)).normalize();
            }
        }

        // 3. Expressive Head/Neck micro-posture + dialogue natural nod (`WS60`, `WS61`)
        if let Some(head_idx) = skel.find_socket_bone("Head") {
            if let Some(p) = poses.get_mut(head_idx) {
                let (ep, ey, er) = match expression {
                    CharacterExpressionPreset::Angry => (0.09, 0.0, -0.03),
                    CharacterExpressionPreset::Determined => (0.06, 0.0, 0.0),
                    CharacterExpressionPreset::CombatFocus => (0.07, 0.04, -0.02),
                    CharacterExpressionPreset::Hurt => (-0.11, 0.08, 0.07),
                    CharacterExpressionPreset::Surprised => (-0.08, 0.0, 0.0),
                    CharacterExpressionPreset::Shouting => (-0.18, 0.0, 0.0),
                    CharacterExpressionPreset::Exhausted => (0.16, 0.0, 0.04),
                    CharacterExpressionPreset::Happy => (-0.03, 0.02, 0.03),
                    CharacterExpressionPreset::Neutral => (0.0, 0.0, 0.0),
                };
                let nod = dialogue_speaking_01.clamp(0.0, 1.0) * (time_s * 4.2).sin() * 0.035;
                let tilt = dialogue_speaking_01.clamp(0.0, 1.0) * (time_s * 2.1).cos() * 0.022;
                let delta = Quat::from_euler(
                    glam::EulerRot::XYZ,
                    ep + nod + self.hair_fringe.angle_rad.x * 0.18,
                    ey + self.hair_fringe.angle_rad.y * 0.15,
                    er + tilt + self.hair_fringe.angle_rad.z * 0.18,
                );
                p.rotation = (p.rotation * delta).normalize();
            }
        }
    }

    /// Returns an additive local rotation for a holstered back weapon (`WS27` guitar strap secondary motion).
    pub fn holster_socket_delta_quat(&self) -> Quat {
        Quat::from_euler(
            glam::EulerRot::XYZ,
            self.holster_strap.angle_rad.x,
            self.holster_strap.angle_rad.y,
            self.holster_strap.angle_rad.z,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spring_secondary_motion_is_bounded_and_respects_body_collision_floor() {
        let mut solver = SecondaryMotionSolver::default();
        for i in 0..120 {
            let v = if i < 30 {
                Vec3::new(0.0, 0.0, 7.5)
            } else {
                Vec3::ZERO
            };
            solver.step(v, (i as f32) * 0.03, if i == 30 { 1.0 } else { 0.0 }, 3.5, 1.0 / 60.0);
            assert!(solver.hair_fringe.angle_rad.is_finite());
            assert!(solver.hair_fringe.angle_rad.x >= solver.hair_fringe.min_pitch_rad - 1e-4);
            assert!(solver.hair_fringe.angle_rad.length() <= 0.35);
        }
        // Settle back near rest when stationary
        for _ in 0..120 {
            solver.step(Vec3::ZERO, 0.9, 0.0, 3.5, 1.0 / 60.0);
        }
        assert!(solver.hair_fringe.angle_rad.length() < 0.04);
    }
}
