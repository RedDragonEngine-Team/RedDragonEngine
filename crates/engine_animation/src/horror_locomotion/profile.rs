//! Data-Driven Survival Horror Locomotion Profiles, Ground Query Trait & Events (`horror_locomotion/profile.rs`).
//! Shared cleanly between Protagonist and Zombie archetypes with zero duplicated logic.

use engine_core::material::PhysicalSurfaceType;
use glam::Vec3;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FootSide {
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TurnInPlaceKind {
    Turn90Left,
    Turn90Right,
    Turn180Left,
    Turn180Right,
}

impl TurnInPlaceKind {
    pub fn target_angle_deg(self) -> f32 {
        match self {
            Self::Turn90Left => 90.0,
            Self::Turn90Right => -90.0,
            Self::Turn180Left => 180.0,
            Self::Turn180Right => -180.0,
        }
    }

    pub fn clip_name(self) -> &'static str {
        match self {
            Self::Turn90Left => "Turn90Left",
            Self::Turn90Right => "Turn90Right",
            Self::Turn180Left => "Turn180Left",
            Self::Turn180Right => "Turn180Right",
        }
    }
}

/// Ground trace sample returned by any terrain/physics implementation (`GroundQuery`).
#[derive(Debug, Clone, Copy)]
pub struct GroundSample {
    pub height_y: f32,
    pub normal: Vec3,
    pub surface: PhysicalSurfaceType,
}

impl Default for GroundSample {
    fn default() -> Self {
        Self {
            height_y: 0.0,
            normal: Vec3::Y,
            surface: PhysicalSurfaceType::Rock,
        }
    }
}

/// Decoupled ground raycast/height interface for `FootIkSolver`.
pub trait GroundQuery {
    fn sample_ground(&self, world_xz: Vec3) -> GroundSample;
}

/// Lightweight flat-floor implementation of `GroundQuery`.
#[derive(Debug, Clone, Copy)]
pub struct FlatGround {
    pub floor_y: f32,
    pub surface: PhysicalSurfaceType,
}

impl Default for FlatGround {
    fn default() -> Self {
        Self {
            floor_y: 0.0,
            surface: PhysicalSurfaceType::Rock,
        }
    }
}

impl GroundQuery for FlatGround {
    fn sample_ground(&self, _world_xz: Vec3) -> GroundSample {
        GroundSample {
            height_y: self.floor_y,
            normal: Vec3::Y,
            surface: self.surface,
        }
    }
}

/// Closure-backed `GroundQuery` so terrain/Rapier3D/Sponza floors plug in without coupling crates.
pub struct FnGroundQuery<F: Fn(Vec3) -> GroundSample>(pub F);

impl<F: Fn(Vec3) -> GroundSample> GroundQuery for FnGroundQuery<F> {
    fn sample_ground(&self, world_xz: Vec3) -> GroundSample {
        (self.0)(world_xz)
    }
}

/// Gameplay & audio/VFX events emitted deterministically by `HorrorLocomotionController`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum LocomotionEvent {
    Footstep {
        foot: FootSide,
        world_pos: Vec3,
        surface: PhysicalSurfaceType,
        weight: f32,
        camera_shake: f32,
    },
    TurnStarted {
        kind: TurnInPlaceKind,
    },
    TurnCompleted {
        kind: TurnInPlaceKind,
    },
    PivotTriggered {
        delta_angle_deg: f32,
    },
}

/// Data-Driven Survival Horror Locomotion Profile shared by Protagonist and Zombie variants.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocomotionProfile {
    pub name: String,
    // Heavy Inertia & Physics
    pub walk_speed: f32,
    pub run_speed: f32,
    pub acceleration: f32,
    pub deceleration: f32,
    pub ground_friction: f32,
    pub pivot_brake_factor: f32,
    // Distance Matching & Stride Warping
    pub reference_cycle_speed: f32,
    pub reference_stride_length: f32,
    pub start_distance_m: f32,
    // Turn-in-Place (90° & 180°)
    pub turn_90_threshold_deg: f32,
    pub turn_180_threshold_deg: f32,
    pub turn_90_duration_s: f32,
    pub turn_180_duration_s: f32,
    /// `true` for Zombie clumsy stepped/dragged rotation curve, `false` for smooth human S-curve.
    pub clumsy_stepped_turn: bool,
    // Body Weight, Leaning & Zombie Asymmetry
    pub accel_pitch_lean_deg: f32,
    pub turn_bank_lean_deg: f32,
    /// Speed (rad/s) at which upper torso catches up to pelvis rotation (lower = heavier zombie torso lag).
    pub torso_lag_speed: f32,
    /// Asymmetric limp factor (`0.0` = symmetric human gait, `0.35..0.65` = zombie dragging leg).
    pub limp_asymmetry: f32,
    // Foot IK & Weighted Impacts
    pub foot_trace_offset_up: f32,
    pub max_pelvis_drop: f32,
    pub foot_lock_blend_speed: f32,
    pub footstep_weight: f32,
    pub footstep_camera_shake: f32,
}

impl LocomotionProfile {
    /// Survival Horror Protagonist: heavy, deliberate, grounded steps with crisp 90°/180° turns.
    pub fn protagonist() -> Self {
        Self {
            name: "PDA_Loco_Protagonist".into(),
            walk_speed: 2.35,
            run_speed: 4.15,
            acceleration: 7.5,
            deceleration: 9.2,
            ground_friction: 6.5,
            pivot_brake_factor: 12.0,
            reference_cycle_speed: 2.35,
            reference_stride_length: 1.18,
            start_distance_m: 0.55,
            turn_90_threshold_deg: 52.0,
            turn_180_threshold_deg: 132.0,
            turn_90_duration_s: 0.48,
            turn_180_duration_s: 0.72,
            clumsy_stepped_turn: false,
            accel_pitch_lean_deg: 5.5,
            turn_bank_lean_deg: 7.0,
            torso_lag_speed: 11.0,
            limp_asymmetry: 0.0,
            foot_trace_offset_up: 0.55,
            max_pelvis_drop: 0.36,
            foot_lock_blend_speed: 16.0,
            footstep_weight: 0.75,
            footstep_camera_shake: 0.018,
        }
    }

    /// Classic Zombie Shambler: heavy asymmetric limp, delayed torso response & clumsy dragged turns.
    pub fn zombie_shambler() -> Self {
        Self {
            name: "PDA_Loco_ZombieShambler".into(),
            walk_speed: 1.15,
            run_speed: 1.95,
            acceleration: 3.4,
            deceleration: 4.8,
            ground_friction: 4.2,
            pivot_brake_factor: 6.0,
            reference_cycle_speed: 1.15,
            reference_stride_length: 0.82,
            start_distance_m: 0.38,
            turn_90_threshold_deg: 58.0,
            turn_180_threshold_deg: 135.0,
            turn_90_duration_s: 0.78,
            turn_180_duration_s: 1.18,
            clumsy_stepped_turn: true,
            accel_pitch_lean_deg: 9.5,
            turn_bank_lean_deg: 11.0,
            torso_lag_speed: 3.2,
            limp_asymmetry: 0.38,
            foot_trace_offset_up: 0.50,
            max_pelvis_drop: 0.34,
            foot_lock_blend_speed: 14.0,
            footstep_weight: 0.92,
            footstep_camera_shake: 0.010,
        }
    }

    /// Injured / Crippled Zombie variant: severe leg drag & heavy lurching cadence.
    pub fn zombie_injured_limp() -> Self {
        Self {
            name: "PDA_Loco_ZombieInjured".into(),
            walk_speed: 0.78,
            run_speed: 1.25,
            limp_asymmetry: 0.62,
            torso_lag_speed: 2.4,
            turn_90_duration_s: 0.95,
            turn_180_duration_s: 1.45,
            ..Self::zombie_shambler()
        }
    }

    /// Aggressive / Crimson-style Pursuit Zombie: faster forward lunge & heavy foot impacts.
    pub fn zombie_aggressive_chase() -> Self {
        Self {
            name: "PDA_Loco_ZombieAggressive".into(),
            walk_speed: 1.75,
            run_speed: 3.35,
            acceleration: 5.8,
            accel_pitch_lean_deg: 14.0,
            limp_asymmetry: 0.20,
            footstep_weight: 1.15,
            ..Self::zombie_shambler()
        }
    }
}
