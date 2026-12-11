//! Heavy Inertia Movement, Turn-in-Place (90°/180° + Root Yaw Offset), Distance Matching & Warping.

use super::profile::{LocomotionEvent, LocomotionProfile, TurnInPlaceKind};
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::f32::consts::TAU;

/// Wraps an angle in degrees into `[-180.0, 180.0]`.
pub fn wrap_angle_deg(deg: f32) -> f32 {
    let mut a = (deg + 180.0).rem_euclid(360.0) - 180.0;
    if a <= -180.0 {
        a += 360.0;
    }
    a
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HeavyLocomotionState {
    Idle,
    TurnInPlace(TurnInPlaceKind),
    Start,
    MoveLoop,
    Pivot,
    Stop,
}

/// Input fed each frame from either `PlayerController` or `EnemyAIController` (zero duplicated code!).
#[derive(Debug, Clone, Copy, Default)]
pub struct LocomotionInput {
    /// Desired world-space movement direction (`length 0..1`).
    pub move_input: Vec3,
    /// Desired look / aim yaw in degrees.
    pub desired_facing_yaw_deg: f32,
    pub wants_run: bool,
}

/// Manages Root Yaw Offset, Head/Spine Anticipation & Curve-Driven 90°/180° Turn-in-Place without foot slip.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TurnInPlaceSolver {
    pub root_yaw_deg: f32,
    pub root_yaw_offset_deg: f32,
    pub spine_anticipation_deg: f32,
    pub head_anticipation_deg: f32,
    pub active_turn: Option<TurnInPlaceKind>,
    pub turn_elapsed: f32,
    pub turn_duration: f32,
    prev_curve_alpha: f32,
}

impl Default for TurnInPlaceSolver {
    fn default() -> Self {
        Self {
            root_yaw_deg: 0.0,
            root_yaw_offset_deg: 0.0,
            spine_anticipation_deg: 0.0,
            head_anticipation_deg: 0.0,
            active_turn: None,
            turn_elapsed: 0.0,
            turn_duration: 0.5,
            prev_curve_alpha: 0.0,
        }
    }
}

impl TurnInPlaceSolver {
    pub fn step(
        &mut self,
        desired_yaw_deg: f32,
        is_moving: bool,
        profile: &LocomotionProfile,
        dt: f32,
        events: &mut Vec<LocomotionEvent>,
    ) {
        if is_moving {
            // While walking/running, smoothly align root yaw toward movement/facing direction
            self.active_turn = None;
            let diff = wrap_angle_deg(desired_yaw_deg - self.root_yaw_deg);
            let turn_rate = if profile.clumsy_stepped_turn {
                145.0
            } else {
                240.0
            };
            let step = diff.clamp(-turn_rate * dt, turn_rate * dt);
            self.root_yaw_deg = wrap_angle_deg(self.root_yaw_deg + step);
            self.root_yaw_offset_deg = wrap_angle_deg(desired_yaw_deg - self.root_yaw_deg);
        } else {
            // Stationary: keep root planted (`root_yaw_deg` frozen!) and accumulate Root Yaw Offset!
            self.root_yaw_offset_deg = wrap_angle_deg(desired_yaw_deg - self.root_yaw_deg);

            if self.active_turn.is_none() {
                let abs_off = self.root_yaw_offset_deg.abs();
                if abs_off >= profile.turn_180_threshold_deg {
                    let kind = if self.root_yaw_offset_deg > 0.0 {
                        TurnInPlaceKind::Turn180Left
                    } else {
                        TurnInPlaceKind::Turn180Right
                    };
                    self.start_turn(kind, profile.turn_180_duration_s, events);
                } else if abs_off >= profile.turn_90_threshold_deg {
                    let kind = if self.root_yaw_offset_deg > 0.0 {
                        TurnInPlaceKind::Turn90Left
                    } else {
                        TurnInPlaceKind::Turn90Right
                    };
                    self.start_turn(kind, profile.turn_90_duration_s, events);
                }
            }

            // Consume Root Yaw via monotonic animation curve delta (zero foot sliding!)
            if let Some(kind) = self.active_turn {
                self.turn_elapsed += dt;
                let t = (self.turn_elapsed / self.turn_duration.max(0.05)).clamp(0.0, 1.0);
                let curve_alpha = eval_turn_curve(t, profile.clumsy_stepped_turn);
                let delta_alpha = (curve_alpha - self.prev_curve_alpha).max(0.0);
                self.prev_curve_alpha = curve_alpha;

                let yaw_step = kind.target_angle_deg() * delta_alpha;
                self.root_yaw_deg = wrap_angle_deg(self.root_yaw_deg + yaw_step);
                self.root_yaw_offset_deg = wrap_angle_deg(desired_yaw_deg - self.root_yaw_deg);

                if t >= 1.0 {
                    self.active_turn = None;
                    events.push(LocomotionEvent::TurnCompleted { kind });
                }
            }
        }

        // Upper-body look anticipation: head & chest subtly lead the root yaw offset
        self.spine_anticipation_deg = (self.root_yaw_offset_deg * 0.35).clamp(-32.0, 32.0);
        self.head_anticipation_deg = (self.root_yaw_offset_deg * 0.65).clamp(-58.0, 58.0);
    }

    fn start_turn(
        &mut self,
        kind: TurnInPlaceKind,
        duration: f32,
        events: &mut Vec<LocomotionEvent>,
    ) {
        self.active_turn = Some(kind);
        self.turn_elapsed = 0.0;
        self.turn_duration = duration.max(0.1);
        self.prev_curve_alpha = 0.0;
        events.push(LocomotionEvent::TurnStarted { kind });
    }
}

/// Smooth human S-curve vs clumsy Zombie two-step dragged turn curve (`0..1 -> 0..1`).
fn eval_turn_curve(t: f32, clumsy_stepped: bool) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if clumsy_stepped {
        // Zombie hesitation -> lurch -> brief drag -> final plant
        let smooth = t * t * (3.0 - 2.0 * t);
        (smooth + (t * TAU).sin() * 0.055).clamp(0.0, 1.0)
    } else {
        // Smooth cubic Hermite S-curve
        t * t * (3.0 - 2.0 * t)
    }
}

/// Computes Distance Matching (`Start` traveled distance & `Stop` predicted braking distance `v² / 2a`),
/// Stride Warping (`stride_scale`), Orientation Warping, and Heavy Torso Lean/Lag.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DistanceAndWarpingState {
    pub distance_traveled_in_state: f32,
    pub predicted_stop_distance: f32,
    /// Normalized clip time (`0.0..=1.0`) driven by Distance Matching during `Start` & `Stop`, or gait cycle phase in `MoveLoop`.
    pub matched_anim_phase: f32,
    /// Stride Warping multiplier (`0.0..=1.4`) scaling step length to match exact ground speed (zero foot slip!).
    pub stride_scale: f32,
    /// Pelvis Orientation Warping angle (degrees) aligning legs to actual travel direction.
    pub orientation_warp_deg: f32,
    /// Forward/backward torso pitch lean from acceleration/braking (degrees).
    pub pitch_lean_deg: f32,
    /// Lateral torso bank angle on curves (degrees).
    pub bank_lean_deg: f32,
    /// Lagged upper-torso world yaw (degrees) — creates authentic Zombie shamble torso delay!
    pub lagged_torso_yaw_deg: f32,
}

impl DistanceAndWarpingState {
    #[allow(clippy::too_many_arguments)]
    pub fn update(
        &mut self,
        state: HeavyLocomotionState,
        velocity: Vec3,
        accel_vec: Vec3,
        root_yaw_deg: f32,
        prev_root_yaw_deg: f32,
        profile: &LocomotionProfile,
        dt: f32,
    ) {
        let speed = Vec3::new(velocity.x, 0.0, velocity.z).length();
        let step_dist = speed * dt;
        self.distance_traveled_in_state += step_dist;

        // Exact physics stopping distance under constant deceleration: d = v^2 / (2 * a)
        let decel = profile.deceleration.max(0.5);
        self.predicted_stop_distance = (speed * speed) / (2.0 * decel);

        // Stride Warping + optional asymmetric Zombie leg limp modulation!
        let base_stride = if speed < 0.05 {
            0.0
        } else {
            (speed / profile.reference_cycle_speed.max(0.25)).clamp(0.32, 1.35)
        };
        let limp_mod =
            1.0 - profile.limp_asymmetry * (self.matched_anim_phase * TAU).sin().max(0.0) * 0.45;
        self.stride_scale = base_stride * limp_mod;

        // Distance-Matched phase progression:
        // advancing phase by `step_dist / effective_stride_length` guarantees feet travel at exact ground speed!
        match state {
            HeavyLocomotionState::Start => {
                self.matched_anim_phase = (self.distance_traveled_in_state
                    / profile.start_distance_m.max(0.1))
                .clamp(0.0, 1.0);
            }
            HeavyLocomotionState::Stop => {
                let ref_stop = profile.start_distance_m.max(0.25);
                self.matched_anim_phase =
                    (1.0 - (self.predicted_stop_distance / ref_stop)).clamp(0.0, 1.0);
            }
            HeavyLocomotionState::MoveLoop | HeavyLocomotionState::Pivot => {
                let eff_stride =
                    (profile.reference_stride_length * self.stride_scale.max(0.25)).max(0.15);
                self.matched_anim_phase =
                    (self.matched_anim_phase + step_dist / eff_stride).fract();
            }
            HeavyLocomotionState::Idle | HeavyLocomotionState::TurnInPlace(_) => {}
        }

        // Orientation Warping: angle between travel vector and root yaw
        if speed > 0.12 {
            let move_yaw_deg = velocity.x.atan2(velocity.z).to_degrees();
            self.orientation_warp_deg =
                wrap_angle_deg(move_yaw_deg - root_yaw_deg).clamp(-65.0, 65.0);
        } else {
            self.orientation_warp_deg *= (1.0 - dt * 8.0).clamp(0.0, 1.0);
        }

        // Heavy Survival Horror Torso Lean (acceleration pitch + turn banking) & Zombie Torso Lag
        let fwd_rad = root_yaw_deg.to_radians();
        let fwd_dir = Vec3::new(fwd_rad.sin(), 0.0, fwd_rad.cos());
        let signed_fwd_accel = accel_vec.dot(fwd_dir);
        let target_pitch = (signed_fwd_accel / profile.acceleration.max(1.0)).clamp(-1.0, 1.0)
            * profile.accel_pitch_lean_deg;
        self.pitch_lean_deg += (target_pitch - self.pitch_lean_deg) * (dt * 6.0).clamp(0.0, 1.0);

        let yaw_rate = if dt > 1e-4 {
            wrap_angle_deg(root_yaw_deg - prev_root_yaw_deg) / dt
        } else {
            0.0
        };
        let target_bank = (yaw_rate / 140.0).clamp(-1.0, 1.0) * profile.turn_bank_lean_deg;
        self.bank_lean_deg += (target_bank - self.bank_lean_deg) * (dt * 6.0).clamp(0.0, 1.0);

        let lag_diff = wrap_angle_deg(root_yaw_deg - self.lagged_torso_yaw_deg);
        self.lagged_torso_yaw_deg = wrap_angle_deg(
            self.lagged_torso_yaw_deg + lag_diff * (profile.torso_lag_speed * dt).clamp(0.0, 1.0),
        );
    }
}
