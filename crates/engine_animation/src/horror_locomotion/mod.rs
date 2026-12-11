//! Unified Heavy Survival Horror Locomotion Controller (`engine_animation::horror_locomotion`).
//! Shared between Protagonist and Zombie rigs:
//! - Heavy acceleration/deceleration/friction + Pivot inertia
//! - 90° & 180° Turn-in-Place with Root Yaw Offset & head/spine anticipation
//! - Distance Matching (`Start` / `Stop`) + Stride & Orientation Warping + Asymmetric Zombie Limp
//! - Dual-Foot IK + Terrain Slope Normal Alignment + Pelvis Offset + World-Space Stance Foot Lock.

pub mod foot_ik;
pub mod profile;
pub mod solver;

pub use foot_ik::{FootIkChannel, FootIkSolver};
pub use profile::{
    FlatGround, FnGroundQuery, FootSide, GroundQuery, GroundSample, LocomotionEvent,
    LocomotionProfile, TurnInPlaceKind,
};
pub use solver::{
    wrap_angle_deg, DistanceAndWarpingState, HeavyLocomotionState, LocomotionInput,
    TurnInPlaceSolver,
};

use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};

/// Reusable ECS-friendly Heavy Locomotion Component shared by Protagonist and Zombie entities.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HorrorLocomotionController {
    pub profile: LocomotionProfile,
    pub state: HeavyLocomotionState,
    pub position: Vec3,
    pub velocity: Vec3,
    pub turn_solver: TurnInPlaceSolver,
    pub warping: DistanceAndWarpingState,
    pub foot_ik: FootIkSolver,
    #[serde(skip)]
    events_scratch: Vec<LocomotionEvent>,
}

impl HorrorLocomotionController {
    pub fn new(profile: LocomotionProfile, start_pos: Vec3, initial_yaw_deg: f32) -> Self {
        let mut turn_solver = TurnInPlaceSolver::default();
        turn_solver.root_yaw_deg = initial_yaw_deg;
        let warping = DistanceAndWarpingState {
            lagged_torso_yaw_deg: initial_yaw_deg,
            ..Default::default()
        };
        Self {
            profile,
            state: HeavyLocomotionState::Idle,
            position: start_pos,
            velocity: Vec3::ZERO,
            turn_solver,
            warping,
            foot_ik: FootIkSolver::default(),
            events_scratch: Vec::with_capacity(8),
        }
    }

    /// Steps heavy physics, state transitions, 90°/180° Turn-in-Place, Distance Matching, Warping & Stance Foot Lock.
    /// Zero per-frame heap allocations (reuses internal `events_scratch` slice!).
    pub fn tick(
        &mut self,
        input: LocomotionInput,
        ground: &dyn GroundQuery,
        dt: f32,
    ) -> &[LocomotionEvent] {
        self.events_scratch.clear();
        let dt = dt.clamp(1e-4, 0.1);
        let prev_vel = self.velocity;
        let prev_root_yaw = self.turn_solver.root_yaw_deg;

        // 1. Heavy Survival Horror Velocity Integration (Acceleration, Friction & Pivot Braking)
        let wish_dir = Vec3::new(input.move_input.x, 0.0, input.move_input.z);
        let wish_len = wish_dir.length().clamp(0.0, 1.0);
        let max_spd = if input.wants_run {
            self.profile.run_speed
        } else {
            self.profile.walk_speed
        };
        let target_vel = if wish_len > 0.05 {
            (wish_dir / wish_len) * (max_spd * wish_len)
        } else {
            Vec3::ZERO
        };

        let cur_speed = self.velocity.length();
        let is_pivoting = cur_speed > 0.45
            && wish_len > 0.15
            && self
                .velocity
                .normalize_or_zero()
                .dot(wish_dir.normalize_or_zero())
                < -0.45;

        if is_pivoting && self.state != HeavyLocomotionState::Pivot {
            let delta_deg = wrap_angle_deg(
                wish_dir.x.atan2(wish_dir.z).to_degrees()
                    - self.velocity.x.atan2(self.velocity.z).to_degrees(),
            );
            self.events_scratch.push(LocomotionEvent::PivotTriggered {
                delta_angle_deg: delta_deg,
            });
            self.transition_to(HeavyLocomotionState::Pivot);
        }

        let rate = if is_pivoting {
            self.profile.pivot_brake_factor
        } else if wish_len > 0.05 {
            self.profile.acceleration
        } else {
            self.profile.deceleration + self.profile.ground_friction * 0.35
        };
        let delta_v = target_vel - self.velocity;
        let max_step = rate * dt;
        if delta_v.length() <= max_step {
            self.velocity = target_vel;
        } else {
            self.velocity += delta_v.normalize_or_zero() * max_step;
        }

        self.position += self.velocity * dt;
        let floor_sample = ground.sample_ground(self.position);
        self.position.y = floor_sample.height_y;

        let new_speed = self.velocity.length();
        let accel_vec = (self.velocity - prev_vel) / dt;

        // 2. Turn-in-Place (90° / 180°) & Root Yaw Offset
        let has_move_intent = wish_len > 0.08;
        let is_translating = new_speed > 0.12 || has_move_intent;
        self.turn_solver.step(
            input.desired_facing_yaw_deg,
            is_translating,
            &self.profile,
            dt,
            &mut self.events_scratch,
        );

        // 3. Heavy Locomotion State Machine (`has_move_intent == false && new_speed > 0.08` -> Distance-Matched `Stop`!)
        let next_state = if has_move_intent {
            if self.state == HeavyLocomotionState::Pivot && new_speed < max_spd * 0.45 {
                HeavyLocomotionState::Pivot
            } else if matches!(
                self.state,
                HeavyLocomotionState::Idle
                    | HeavyLocomotionState::Stop
                    | HeavyLocomotionState::TurnInPlace(_)
            ) {
                HeavyLocomotionState::Start
            } else if (self.state == HeavyLocomotionState::Start
                && self.warping.distance_traveled_in_state >= self.profile.start_distance_m)
                || self.state == HeavyLocomotionState::Pivot
            {
                HeavyLocomotionState::MoveLoop
            } else {
                self.state
            }
        } else if new_speed > 0.08 {
            HeavyLocomotionState::Stop
        } else if let Some(tk) = self.turn_solver.active_turn {
            HeavyLocomotionState::TurnInPlace(tk)
        } else {
            HeavyLocomotionState::Idle
        };
        if next_state != self.state {
            self.transition_to(next_state);
        }

        // 4. Distance Matching, Stride/Orientation Warping & Torso Lean/Lag
        self.warping.update(
            self.state,
            self.velocity,
            accel_vec,
            self.turn_solver.root_yaw_deg,
            prev_root_yaw,
            &self.profile,
            dt,
        );

        // 5. Dual-Foot IK + World-Space Stance Lock (zero foot sliding!)
        let root_rot = self.root_rotation();
        let phase = self.warping.matched_anim_phase;
        let stride_half = 0.28 * self.warping.stride_scale;
        let l_swing = (phase * std::f32::consts::TAU).cos() * stride_half;
        let r_swing = -l_swing;
        let l_lift =
            (-(phase * std::f32::consts::TAU).sin()).max(0.0) * 0.14 * self.warping.stride_scale;
        let r_lift =
            ((phase * std::f32::consts::TAU).sin()).max(0.0) * 0.14 * self.warping.stride_scale;

        self.foot_ik.update(
            self.position,
            root_rot,
            Vec3::new(-0.16, l_lift, l_swing),
            Vec3::new(0.16, r_lift, r_swing),
            phase,
            !is_translating && new_speed <= 0.05,
            ground,
            &self.profile,
            dt,
            &mut self.events_scratch,
        );

        &self.events_scratch
    }

    pub fn root_rotation(&self) -> Quat {
        Quat::from_rotation_y(self.turn_solver.root_yaw_deg.to_radians())
    }

    fn transition_to(&mut self, next: HeavyLocomotionState) {
        self.state = next;
        self.warping.distance_traveled_in_state = 0.0;
        if matches!(
            next,
            HeavyLocomotionState::Start | HeavyLocomotionState::Stop
        ) {
            self.warping.matched_anim_phase = 0.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_turn_in_place_90_180_stance_lock_distance_matching_and_zombie_limp() {
        let ground = FlatGround::default();

        // 1. Protagonist 90° and 180° Turn-in-Place with Root Yaw Offset & Stance Foot Lock
        let mut hero =
            HorrorLocomotionController::new(LocomotionProfile::protagonist(), Vec3::ZERO, 0.0);
        hero.tick(
            LocomotionInput {
                desired_facing_yaw_deg: 0.0,
                ..Default::default()
            },
            &ground,
            0.016,
        );
        let locked_l = hero.foot_ik.left.target_world_pos;

        // Look 75° left while stationary -> triggers Turn90Left, head/spine anticipate, foot stays locked!
        let evs = hero.tick(
            LocomotionInput {
                desired_facing_yaw_deg: 75.0,
                ..Default::default()
            },
            &ground,
            0.016,
        );
        assert!(evs.iter().any(|e| matches!(
            e,
            LocomotionEvent::TurnStarted {
                kind: TurnInPlaceKind::Turn90Left
            }
        )));
        assert!(hero.turn_solver.head_anticipation_deg > 20.0);
        assert!(
            hero.foot_ik.left.target_world_pos.distance(locked_l) < 1e-4,
            "Planted stance foot must never slide!"
        );

        for _ in 0..40 {
            hero.tick(
                LocomotionInput {
                    desired_facing_yaw_deg: 90.0,
                    ..Default::default()
                },
                &ground,
                0.02,
            );
        }
        assert!(
            hero.turn_solver.root_yaw_offset_deg.abs() < 5.0,
            "Turn90Left should realign root yaw cleanly"
        );

        // Look -165° right -> triggers Turn180Right
        let evs180 = hero.tick(
            LocomotionInput {
                desired_facing_yaw_deg: -85.0,
                ..Default::default()
            },
            &ground,
            0.016,
        );
        assert!(evs180.iter().any(|e| matches!(
            e,
            LocomotionEvent::TurnStarted {
                kind: TurnInPlaceKind::Turn180Right
            }
        )));

        // 2. Heavy Walk -> Start Distance Matching -> MoveLoop -> Footsteps -> Stop Distance Matching
        let mut saw_footstep = false;
        for _ in 0..60 {
            let evs = hero.tick(
                LocomotionInput {
                    move_input: Vec3::Z,
                    desired_facing_yaw_deg: hero.turn_solver.root_yaw_deg,
                    wants_run: false,
                },
                &ground,
                0.02,
            );
            if evs
                .iter()
                .any(|e| matches!(e, LocomotionEvent::Footstep { .. }))
            {
                saw_footstep = true;
            }
        }
        assert!(
            saw_footstep,
            "Gait stance transitions should emit weighted Footstep events"
        );
        assert!(hero.warping.stride_scale > 0.85 && hero.warping.stride_scale < 1.15);

        // Release input -> enters Stop with positive predicted braking distance!
        hero.tick(
            LocomotionInput {
                move_input: Vec3::ZERO,
                desired_facing_yaw_deg: hero.turn_solver.root_yaw_deg,
                wants_run: false,
            },
            &ground,
            0.016,
        );
        assert_eq!(hero.state, HeavyLocomotionState::Stop);
        assert!(hero.warping.predicted_stop_distance > 0.05);

        // 3. Shared Zombie Shambler profile: slower speed, torso lag & asymmetric limp!
        let mut zed =
            HorrorLocomotionController::new(LocomotionProfile::zombie_shambler(), Vec3::ZERO, 0.0);
        for _ in 0..25 {
            zed.tick(
                LocomotionInput {
                    move_input: Vec3::X,
                    desired_facing_yaw_deg: 90.0,
                    wants_run: false,
                },
                &ground,
                0.02,
            );
        }
        assert!(
            (zed.turn_solver.root_yaw_deg - zed.warping.lagged_torso_yaw_deg).abs() > 1.0,
            "Zombie torso should lag noticeably behind pelvis rotation"
        );
    }
}
