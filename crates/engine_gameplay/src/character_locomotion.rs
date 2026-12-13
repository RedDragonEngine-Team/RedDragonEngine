//! Universal Character Controller, Configurable Movement Profiles, Physics/Animation Authority
//! & 7-Phase Jump/Fall/Landing Motor (`engine_gameplay::character_locomotion`) — Mandate §1, §2, §3.
//!
//! 100% game-agnostic and usable for players, NPCs, humanoids, quadrupeds, and creatures:
//! - `CharacterMovementProfile`: data-driven JSON-serializable locomotion asset with presets for
//!   athletic humanoids, heavy brawlers, tactical shooters, agile parkourists, survival horror, and quadrupeds.
//! - `MotionAuthorityMode`: explicit single-owner contract eliminating conflicts between Physics Capsule,
//!   Root Motion, Motion Warping, Ragdoll, Gameplay Abilities, AI, and Vehicles.
//! - Full movement domain coverage: Walk, Run, Sprint, Acceleration/Deceleration/Inertia, Smooth Rotation,
//!   Strafing / Multidirectional, 7-Phase Jump/Fall/Landing (Anticipation, Ascending, Apex, Descending,
//!   LightLanding, HeavyLanding, Fall Damage, Air Control, Jump Buffering, Coyote Time), Slopes, Stairs,
//!   Power-Slide, Directional Dodge & Roll, Crouch (with ceiling check), Climbing, Parkour (Step/Vault/Mantle/Ledge),
//!   Swimming (buoyancy + 3D water locomotion), Moving Platforms (linear + yaw carry), 1st & 3rd Person.

use crate::collision::{CharacterCollider, ObstacleBox};
use crate::traversal::{
    evaluate_traversal, TraversalAction, TraversalConfig, TraversalPlan, TraversalProbe,
};
use engine_core::world::EntityId;
use engine_physics::{CharacterMoveResult, PhysicsWorld};
use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};

/// Velocity-driven landing impact classification (`WS45`–`WS47`): selects `LandSoft`, `Landing`,
/// or `HardLanding` strictly from physical vertical impact speed (never a fixed timer).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LandingImpactTier {
    Soft,
    Normal,
    Hard,
}

impl LandingImpactTier {
    pub fn from_impact_speed(impact_speed_m_s: f32) -> Self {
        let v = impact_speed_m_s.abs();
        if v >= 9.5 {
            Self::Hard
        } else if v >= 4.5 {
            Self::Normal
        } else {
            Self::Soft
        }
    }

    pub fn canonical_clip_tag(self) -> &'static str {
        match self {
            Self::Soft => "LandSoft",
            Self::Normal => "Landing",
            Self::Hard => "HardLanding",
        }
    }
}

/// Explicit single-writer authority over character root position, rotation, and capsule state (§2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum MotionAuthorityMode {
    /// Capsule kinematics & physics own root translation; animations play in-place (root Hips locked).
    #[default]
    PhysicsDrivenInPlace,
    /// Animation Root Motion owns 3D displacement (swept through capsule collisions).
    RootMotionFull,
    /// Animation Root Motion drives horizontal (XZ) lunge/displacement; physics owns vertical (Y) & gravity.
    HybridRootHorizontalPhysicsVertical,
    /// Active Gameplay Ability / Traversal / Contextual Interaction warps root along an exact target curve.
    MotionWarpedAction,
    /// Articulated Ragdoll owns root pelvis world position; capsule tracks resting pelvis for seamless get-up.
    RagdollDriven,
    /// Seated inside a Vehicle; vehicle chassis owns root transform, Hand/Foot IK own limbs.
    VehicleSeated,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum MovementDomain {
    #[default]
    Grounded,
    Airborne,
    Crouching,
    Sliding,
    Dodging,
    Rolling,
    Climbing,
    ParkourTraversal,
    Swimming,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum LocomotionGait {
    #[default]
    Idle,
    Walk,
    Run,
    Sprint,
    Strafe,
    CrouchIdle,
    CrouchWalk,
}

/// 7-Phase Physics-Synchronized Jump, Fall & Landing Lifecycle (§3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum JumpPhase7 {
    #[default]
    Grounded,
    /// Brief pre-launch knee compression (configurable `0.0..0.12s`; `0.0` = instant launch).
    Anticipation,
    /// Upward ballistic ascent (`velocity.y > apex_velocity_threshold`).
    Ascending,
    /// Near-zero vertical velocity hang window (`|velocity.y| <= apex_velocity_threshold`).
    Apex,
    /// Downward ballistic fall (`velocity.y < -apex_velocity_threshold`).
    Descending,
    /// Crisp athletic landing compression (`impact_speed < heavy_landing_speed`).
    LightLanding,
    /// High-impact landing compression (`impact_speed >= heavy_landing_speed`).
    HeavyLanding,
}

/// Configurable data-driven locomotion profile usable across distinct characters, creatures, and genres (§1).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct CharacterMovementProfile {
    pub profile_id: String,
    pub display_name: String,
    // Capsule geometry
    pub capsule_radius_m: f32,
    pub standing_height_m: f32,
    pub crouched_height_m: f32,
    pub mass_kg: f32,
    // Ground gaits (m/s)
    pub walk_speed_m_s: f32,
    pub run_speed_m_s: f32,
    pub sprint_speed_m_s: f32,
    pub crouch_speed_m_s: f32,
    pub strafe_speed_mult: f32,
    pub backpedal_speed_mult: f32,
    // Acceleration, deceleration & inertia (m/s^2)
    pub ground_accel_m_s2: f32,
    pub ground_decel_m_s2: f32,
    pub braking_friction: f32,
    /// Extra acceleration multiplier when reversing direction (> 120° pivot) for snappy responsiveness.
    pub pivot_accel_mult: f32,
    pub max_turn_rate_deg_s: f32,
    pub orient_rotation_to_movement: bool,
    // Slopes & stairs
    pub max_walkable_slope_deg: f32,
    pub max_step_height_m: f32,
    pub slope_slide_accel_m_s2: f32,
    // Jump, gravity, apex, fall & landing (§3)
    pub jump_anticipation_s: f32,
    pub jump_velocity_m_s: f32,
    pub max_jumps: u8,
    pub gravity_up_m_s2: f32,
    pub gravity_apex_m_s2: f32,
    pub gravity_down_m_s2: f32,
    pub short_hop_gravity_mult: f32,
    pub apex_velocity_threshold_m_s: f32,
    pub terminal_fall_speed_m_s: f32,
    pub air_accel_m_s2: f32,
    pub air_control: f32,
    pub coyote_time_s: f32,
    pub jump_buffer_s: f32,
    pub light_landing_min_speed_m_s: f32,
    pub light_landing_recovery_s: f32,
    pub heavy_landing_min_speed_m_s: f32,
    pub heavy_landing_recovery_s: f32,
    pub fall_damage_threshold_speed_m_s: f32,
    pub fall_damage_per_m_s: f32,
    // Slide, dodge & roll
    pub slide_initial_speed_m_s: f32,
    pub slide_friction_m_s2: f32,
    pub slide_min_speed_m_s: f32,
    pub dodge_speed_m_s: f32,
    pub dodge_duration_s: f32,
    pub roll_speed_m_s: f32,
    pub roll_duration_s: f32,
    // Climbing, parkour & swimming
    pub climb_speed_m_s: f32,
    pub swim_speed_m_s: f32,
    pub swim_sprint_mult: f32,
    pub water_buoyancy_accel_m_s2: f32,
    pub traversal: TraversalConfig,
}

impl Default for CharacterMovementProfile {
    fn default() -> Self {
        Self::preset_humanoid_athletic()
    }
}

impl CharacterMovementProfile {
    pub fn preset_humanoid_athletic() -> Self {
        Self {
            profile_id: "humanoid_athletic".into(),
            display_name: "Humanoid Athletic (Action / Brawler)".into(),
            capsule_radius_m: 0.36,
            standing_height_m: 1.78,
            crouched_height_m: 1.16,
            mass_kg: 76.0,
            walk_speed_m_s: 2.6,
            run_speed_m_s: 4.8,
            sprint_speed_m_s: 7.9,
            crouch_speed_m_s: 2.2,
            strafe_speed_mult: 0.88,
            backpedal_speed_mult: 0.78,
            ground_accel_m_s2: 38.0,
            ground_decel_m_s2: 44.0,
            braking_friction: 8.5,
            pivot_accel_mult: 1.85,
            max_turn_rate_deg_s: 640.0,
            orient_rotation_to_movement: true,
            max_walkable_slope_deg: 46.0,
            max_step_height_m: 0.40,
            slope_slide_accel_m_s2: 14.0,
            jump_anticipation_s: 0.035,
            jump_velocity_m_s: 7.2,
            max_jumps: 1,
            gravity_up_m_s2: 22.0,
            gravity_apex_m_s2: 16.5,
            gravity_down_m_s2: 30.5,
            short_hop_gravity_mult: 1.65,
            apex_velocity_threshold_m_s: 1.15,
            terminal_fall_speed_m_s: 38.0,
            air_accel_m_s2: 20.0,
            air_control: 0.68,
            coyote_time_s: 0.12,
            jump_buffer_s: 0.14,
            light_landing_min_speed_m_s: 2.4,
            light_landing_recovery_s: 0.10,
            heavy_landing_min_speed_m_s: 14.5,
            heavy_landing_recovery_s: 0.28,
            fall_damage_threshold_speed_m_s: 15.5,
            fall_damage_per_m_s: 4.5,
            slide_initial_speed_m_s: 8.8,
            slide_friction_m_s2: 9.5,
            slide_min_speed_m_s: 2.4,
            dodge_speed_m_s: 9.8,
            dodge_duration_s: 0.28,
            roll_speed_m_s: 7.6,
            roll_duration_s: 0.46,
            climb_speed_m_s: 2.6,
            swim_speed_m_s: 3.4,
            swim_sprint_mult: 1.45,
            water_buoyancy_accel_m_s2: 16.0,
            traversal: TraversalConfig::default(),
        }
    }

    pub fn preset_heavy_brawler() -> Self {
        let mut p = Self::preset_humanoid_athletic();
        p.profile_id = "heavy_brawler".into();
        p.display_name = "Heavy Brawler / Boss".into();
        p.capsule_radius_m = 0.44;
        p.standing_height_m = 1.98;
        p.mass_kg = 108.0;
        p.walk_speed_m_s = 2.1;
        p.run_speed_m_s = 4.0;
        p.sprint_speed_m_s = 6.4;
        p.ground_accel_m_s2 = 24.0;
        p.ground_decel_m_s2 = 28.0;
        p.max_turn_rate_deg_s = 420.0;
        p.jump_anticipation_s = 0.06;
        p.jump_velocity_m_s = 6.2;
        p.heavy_landing_min_speed_m_s = 11.5;
        p
    }

    pub fn preset_agile_parkour() -> Self {
        let mut p = Self::preset_humanoid_athletic();
        p.profile_id = "agile_parkour".into();
        p.display_name = "Agile Parkour / Compact Scout".into();
        p.capsule_radius_m = 0.30;
        p.standing_height_m = 1.52;
        p.crouched_height_m = 0.98;
        p.mass_kg = 56.0;
        p.run_speed_m_s = 5.6;
        p.sprint_speed_m_s = 9.2;
        p.ground_accel_m_s2 = 48.0;
        p.max_turn_rate_deg_s = 820.0;
        p.jump_anticipation_s = 0.02;
        p.jump_velocity_m_s = 8.1;
        p.max_jumps = 2;
        p.air_control = 0.85;
        p
    }

    pub fn preset_tactical_strafe() -> Self {
        let mut p = Self::preset_humanoid_athletic();
        p.profile_id = "tactical_strafe".into();
        p.display_name = "Tactical Shooter (Strafe-Oriented)".into();
        p.orient_rotation_to_movement = false;
        p.strafe_speed_mult = 0.95;
        p.backpedal_speed_mult = 0.88;
        p
    }

    pub fn preset_quadruped_creature() -> Self {
        let mut p = Self::preset_humanoid_athletic();
        p.profile_id = "quadruped_creature".into();
        p.display_name = "Quadruped Beast / Non-Humanoid".into();
        p.capsule_radius_m = 0.42;
        p.standing_height_m = 1.15;
        p.crouched_height_m = 0.78;
        p.mass_kg = 64.0;
        p.walk_speed_m_s = 3.0;
        p.run_speed_m_s = 6.4;
        p.sprint_speed_m_s = 10.8;
        p.ground_accel_m_s2 = 42.0;
        p.max_turn_rate_deg_s = 520.0;
        p.jump_velocity_m_s = 7.8;
        p.max_step_height_m = 0.48;
        p
    }
}

/// Per-tick intent coming from Player Input, AI Behavior Tree, or Gameplay Ability System.
#[derive(Debug, Clone, Copy, Default)]
pub struct CharacterMoveIntent {
    /// World-space horizontal wish direction (magnitude `0.0..=1.0`; `< 0.55` selects Walk gait, `>= 0.55` Run).
    pub wish_dir_world: Vec3,
    /// Optional explicit look/aim direction in world XZ (used in 1st-person, lock-on, and strafing).
    pub aim_dir_world: Option<Vec3>,
    pub sprint: bool,
    pub walk_toggle: bool,
    pub jump_held: bool,
    pub crouch_held: bool,
    pub dodge_pressed: bool,
    pub roll_pressed: bool,
    pub climb_vertical: f32,
    pub in_climb_zone: bool,
    pub climb_zone_top_y: Option<f32>,
    pub water_surface_y: Option<f32>,
    pub swim_vertical: f32,
    pub root_motion_delta: Vec3,
    pub root_yaw_delta_rad: f32,
    /// Transient horizontal velocity supplied by reactions/abilities; swept by the motor but
    /// removed from persistent locomotion velocity after each substep.
    pub external_knockback_velocity: Vec3,
    pub traversal_probe: Option<TraversalProbe>,
}

/// Tracked dynamic/kinematic platform state for seamless moving-platform carry (linear + yaw rotation!).
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct MovingPlatformTracker {
    pub entity: Option<EntityId>,
    pub last_pos: Vec3,
    pub last_yaw: f32,
    pub last_linear_velocity: Vec3,
}

/// Complete, authoritative runtime state for a character's movement, capsule, jump lifecycle, and interpolation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UniversalCharacterMotor {
    pub profile: CharacterMovementProfile,
    pub authority: MotionAuthorityMode,
    pub domain: MovementDomain,
    pub gait: LocomotionGait,
    pub jump_phase: JumpPhase7,
    pub position: Vec3,
    pub velocity: Vec3,
    pub yaw_rad: f32,
    pub current_capsule_height_m: f32,
    pub grounded: bool,
    pub ground_normal: Vec3,
    pub slope_angle_deg: f32,
    pub hit_wall: bool,
    pub wall_normal: Vec3,
    pub hit_ceiling: bool,
    // Fixed-timestep interpolation state (§2)
    pub fixed_step_s: f32,
    pub accumulator_s: f32,
    pub prev_fixed_pos: Vec3,
    pub prev_fixed_yaw: f32,
    pub render_interp_alpha: f32,
    // Jump / air / landing timers (§3)
    pub anticipation_timer_s: f32,
    pub coyote_timer_s: f32,
    pub jump_buffer_timer_s: f32,
    pub jumps_used: u8,
    pub landing_recovery_timer_s: f32,
    pub last_landing_impact_speed_m_s: f32,
    pub last_fall_damage: f32,
    pub peak_airborne_y: f32,
    prev_jump_held: bool,
    // Action / Slide / Dodge / Roll / Parkour state
    pub action_timer_s: f32,
    pub action_duration_s: f32,
    pub action_dir: Vec3,
    pub active_traversal: Option<TraversalPlan>,
    pub traversal_start_pos: Vec3,
    // Moving platform carry
    pub platform: MovingPlatformTracker,
    /// Strafe direction angle in character local frame (`-180..180 deg`) for 2D Blend Spaces.
    pub local_move_angle_deg: f32,
    /// Forward/Right local velocity components (`m/s`) for 2D Strafe Blend Spaces.
    pub local_velocity_xz: [f32; 2],
}

impl Default for UniversalCharacterMotor {
    fn default() -> Self {
        Self::new(CharacterMovementProfile::default(), Vec3::ZERO, 0.0)
    }
}

fn wrap_angle_rad(mut a: f32) -> f32 {
    while a > std::f32::consts::PI {
        a -= std::f32::consts::TAU;
    }
    while a < -std::f32::consts::PI {
        a += std::f32::consts::TAU;
    }
    a
}

fn rotate_towards_angle(current: f32, target: f32, max_delta: f32) -> f32 {
    let diff = wrap_angle_rad(target - current);
    if diff.abs() <= max_delta {
        target
    } else {
        wrap_angle_rad(current + diff.signum() * max_delta)
    }
}

impl UniversalCharacterMotor {
    pub fn new(profile: CharacterMovementProfile, pos: Vec3, yaw_rad: f32) -> Self {
        let h = profile.standing_height_m;
        let coyote = profile.coyote_time_s;
        Self {
            profile,
            authority: MotionAuthorityMode::PhysicsDrivenInPlace,
            domain: MovementDomain::Grounded,
            gait: LocomotionGait::Idle,
            jump_phase: JumpPhase7::Grounded,
            position: pos,
            velocity: Vec3::ZERO,
            yaw_rad,
            current_capsule_height_m: h,
            grounded: true,
            ground_normal: Vec3::Y,
            slope_angle_deg: 0.0,
            hit_wall: false,
            wall_normal: Vec3::ZERO,
            hit_ceiling: false,
            fixed_step_s: 1.0 / 120.0,
            accumulator_s: 0.0,
            prev_fixed_pos: pos,
            prev_fixed_yaw: yaw_rad,
            render_interp_alpha: 1.0,
            anticipation_timer_s: 0.0,
            coyote_timer_s: coyote,
            jump_buffer_timer_s: 0.0,
            jumps_used: 0,
            landing_recovery_timer_s: 0.0,
            last_landing_impact_speed_m_s: 0.0,
            last_fall_damage: 0.0,
            peak_airborne_y: pos.y,
            prev_jump_held: false,
            action_timer_s: 0.0,
            action_duration_s: 0.0,
            action_dir: Vec3::Z,
            active_traversal: None,
            traversal_start_pos: pos,
            platform: MovingPlatformTracker::default(),
            local_move_angle_deg: 0.0,
            local_velocity_xz: [0.0, 0.0],
        }
    }

    pub fn horizontal_speed(&self) -> f32 {
        self.velocity.x.hypot(self.velocity.z)
    }

    pub fn rotation(&self) -> Quat {
        Quat::from_rotation_y(self.yaw_rad)
    }

    /// Interpolated render position between the last two fixed simulation steps (§2).
    pub fn interpolated_position(&self) -> Vec3 {
        self.prev_fixed_pos
            .lerp(self.position, self.render_interp_alpha.clamp(0.0, 1.0))
    }

    /// Predicted braking stop distance (`v^2 / (2 * decel)`) for Distance Matching & Debug Trajectory (§4, §9).
    pub fn predicted_stop_distance_m(&self) -> f32 {
        let v = self.horizontal_speed();
        let d = self.profile.ground_decel_m_s2.max(1.0);
        (v * v) / (2.0 * d)
    }

    /// Applies moving-platform delta (`linear_delta`, `yaw_delta`) around `platform_pivot` before capsule sweep.
    pub fn apply_moving_platform_carry(
        &mut self,
        platform_entity: EntityId,
        platform_pos: Vec3,
        platform_yaw: f32,
        dt: f32,
    ) {
        if self.grounded && self.platform.entity == Some(platform_entity) {
            let lin_delta = platform_pos - self.platform.last_pos;
            let yaw_delta = wrap_angle_rad(platform_yaw - self.platform.last_yaw);
            self.position += lin_delta;
            if yaw_delta.abs() > 1e-6 {
                let rel = self.position - platform_pos;
                let rot = Quat::from_rotation_y(yaw_delta);
                self.position = platform_pos + rot * rel;
                self.yaw_rad = wrap_angle_rad(self.yaw_rad + yaw_delta);
            }
            if dt > 1e-4 {
                self.platform.last_linear_velocity = lin_delta / dt;
            }
        } else {
            self.platform.last_linear_velocity = Vec3::ZERO;
        }
        self.platform.entity = Some(platform_entity);
        self.platform.last_pos = platform_pos;
        self.platform.last_yaw = platform_yaw;
    }

    /// Steps the motor over `dt` against optional `PhysicsWorld` (using `fallback_floor_y` only when
    /// `physics` is `None` or contains zero colliders).
    pub fn step(
        &mut self,
        intent: CharacterMoveIntent,
        physics: Option<&mut PhysicsWorld>,
        fallback_floor_y: Option<f32>,
        ignore_entity: Option<EntityId>,
        dt: f32,
    ) {
        self.step_internal(intent, physics, fallback_floor_y, ignore_entity, &[], dt);
    }

    /// Steps against Rapier when it has colliders, otherwise resolves against editor/world AABBs
    /// and the fallback floor through the same authoritative motor path.
    pub fn step_with_obstacles(
        &mut self,
        intent: CharacterMoveIntent,
        physics: Option<&mut PhysicsWorld>,
        fallback_floor_y: Option<f32>,
        ignore_entity: Option<EntityId>,
        obstacles: &[ObstacleBox],
        dt: f32,
    ) {
        self.step_internal(
            intent,
            physics,
            fallback_floor_y,
            ignore_entity,
            obstacles,
            dt,
        );
    }

    fn step_internal(
        &mut self,
        intent: CharacterMoveIntent,
        mut physics: Option<&mut PhysicsWorld>,
        fallback_floor_y: Option<f32>,
        ignore_entity: Option<EntityId>,
        obstacles: &[ObstacleBox],
        dt: f32,
    ) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        let total_dt = dt.clamp(0.0, 0.10);
        self.last_fall_damage = 0.0;

        // Seated / Ragdoll authority modes do not integrate capsule locomotion
        if matches!(
            self.authority,
            MotionAuthorityMode::VehicleSeated | MotionAuthorityMode::RagdollDriven
        ) {
            self.prev_fixed_pos = self.position;
            self.prev_fixed_yaw = self.yaw_rad;
            self.render_interp_alpha = 1.0;
            return;
        }

        // Edge-detect jump input before substepping so jump buffering works across any frame rate
        let jump_just_pressed = intent.jump_held && !self.prev_jump_held;
        self.prev_jump_held = intent.jump_held;
        if jump_just_pressed {
            self.jump_buffer_timer_s = self.profile.jump_buffer_s;
        }

        let step_dt_target = self.fixed_step_s.clamp(1.0 / 240.0, 1.0 / 60.0);
        let substeps = ((total_dt / step_dt_target).ceil() as usize).clamp(1, 12);
        let sub_dt = total_dt / substeps as f32;

        for s in 0..substeps {
            if s == substeps - 1 {
                self.prev_fixed_pos = self.position;
                self.prev_fixed_yaw = self.yaw_rad;
            }
            let first_sub = s == 0;
            let mut sub_intent = intent;
            // Root-motion values are frame deltas; distribute them over motor substeps so the
            // swept total remains exactly one frame's displacement and yaw.
            sub_intent.root_motion_delta /= substeps as f32;
            sub_intent.root_yaw_delta_rad /= substeps as f32;
            self.step_single(
                sub_intent,
                first_sub,
                physics.as_deref_mut(),
                fallback_floor_y,
                ignore_entity,
                obstacles,
                sub_dt,
            );
        }
        self.render_interp_alpha = 1.0;
        self.update_local_velocity_metrics();
    }

    fn step_single(
        &mut self,
        intent: CharacterMoveIntent,
        first_sub: bool,
        mut physics: Option<&mut PhysicsWorld>,
        fallback_floor_y: Option<f32>,
        ignore_entity: Option<EntityId>,
        obstacles: &[ObstacleBox],
        dt: f32,
    ) {
        // 1. Parkour Traversal (StepUp, Vault, Mantle, LedgeGrab) — MotionWarpedAction
        if first_sub && self.active_traversal.is_none() && intent.jump_held {
            if let Some(probe) = intent.traversal_probe {
                let fwd = self.rotation() * Vec3::Z;
                let plan = evaluate_traversal(self.position, fwd, probe, &self.profile.traversal);
                if plan.action != TraversalAction::None {
                    self.active_traversal = Some(plan);
                    self.traversal_start_pos = self.position;
                    self.action_timer_s = 0.0;
                    self.action_duration_s = plan.duration_s.max(0.15);
                    self.domain = MovementDomain::ParkourTraversal;
                    self.authority = MotionAuthorityMode::MotionWarpedAction;
                    self.jump_buffer_timer_s = 0.0;
                }
            }
        }
        if let Some(plan) = self.active_traversal {
            self.action_timer_s += dt;
            let u = (self.action_timer_s / self.action_duration_s.max(0.1)).clamp(0.0, 1.0);
            // Smooth 2-segment quadratic Bezier through `apex_pos` -> `landing_pos`
            let one_m = 1.0 - u;
            let next_p = self.traversal_start_pos * (one_m * one_m)
                + plan.apex_pos * (2.0 * one_m * u)
                + plan.landing_pos * (u * u);
            self.velocity = (next_p - self.position) / dt.max(1e-4);
            self.position = next_p;
            self.grounded = u >= 1.0;
            if u >= 1.0 {
                self.active_traversal = None;
                self.domain = MovementDomain::Grounded;
                self.authority = MotionAuthorityMode::PhysicsDrivenInPlace;
                self.velocity = Vec3::ZERO;
                self.jump_phase = JumpPhase7::Grounded;
            }
            return;
        }

        // 2. Water / Swimming Domain Check
        if let Some(water_y) = intent.water_surface_y {
            let immersion = water_y - self.position.y;
            if immersion > self.profile.standing_height_m * 0.58 {
                self.domain = MovementDomain::Swimming;
                self.grounded = false;
                self.jump_phase = JumpPhase7::Grounded;
                let wish_xz = Vec3::new(intent.wish_dir_world.x, 0.0, intent.wish_dir_world.z);
                let swim_spd = self.profile.swim_speed_m_s
                    * if intent.sprint {
                        self.profile.swim_sprint_mult
                    } else {
                        1.0
                    };
                let target_vel = Vec3::new(
                    wish_xz.x * swim_spd,
                    intent.swim_vertical * swim_spd * 0.75,
                    wish_xz.z * swim_spd,
                );
                self.velocity = self.velocity.lerp(target_vel, (dt * 6.5).clamp(0.0, 1.0));
                // Natural buoyancy pulling chest toward surface when vertical swim input is neutral
                if intent.swim_vertical.abs() < 0.05 {
                    let target_chest_y = water_y - self.profile.standing_height_m * 0.72;
                    let depth_err = target_chest_y - self.position.y;
                    self.velocity.y +=
                        (depth_err * self.profile.water_buoyancy_accel_m_s2 * dt).clamp(-4.0, 4.0);
                }
                if wish_xz.length_squared() > 1e-3 {
                    let target_yaw = wish_xz.x.atan2(wish_xz.z);
                    self.yaw_rad = rotate_towards_angle(
                        self.yaw_rad,
                        target_yaw,
                        self.profile.max_turn_rate_deg_s.to_radians() * 0.65 * dt,
                    );
                }
                self.sweep_and_resolve(
                    physics,
                    fallback_floor_y,
                    ignore_entity,
                    obstacles,
                    false,
                    dt,
                );
                self.domain = MovementDomain::Swimming;
                return;
            } else if self.domain == MovementDomain::Swimming {
                self.domain = MovementDomain::Grounded;
            }
        }

        // 3. Ladder / Wall Climbing Domain Check
        if intent.in_climb_zone
            && (self.domain == MovementDomain::Climbing || intent.climb_vertical.abs() > 0.1)
        {
            self.domain = MovementDomain::Climbing;
            self.grounded = false;
            self.jump_phase = JumpPhase7::Grounded;
            let lateral = Vec3::new(intent.wish_dir_world.x, 0.0, intent.wish_dir_world.z)
                * (self.profile.climb_speed_m_s * 0.55);
            self.velocity = Vec3::new(
                lateral.x,
                intent.climb_vertical * self.profile.climb_speed_m_s,
                lateral.z,
            );
            if self.jump_buffer_timer_s > 0.0 {
                // Wall / ladder jump dismount!
                self.jump_buffer_timer_s = 0.0;
                self.domain = MovementDomain::Airborne;
                let back = -(self.rotation() * Vec3::Z);
                self.velocity = back * 3.8 + Vec3::Y * (self.profile.jump_velocity_m_s * 0.82);
                self.jump_phase = JumpPhase7::Ascending;
            } else {
                self.sweep_and_resolve(
                    physics,
                    fallback_floor_y,
                    ignore_entity,
                    obstacles,
                    false,
                    dt,
                );
                if let Some(top_y) = intent.climb_zone_top_y {
                    if self.position.y >= top_y {
                        self.position.y = top_y;
                        self.position += (self.rotation() * Vec3::Z) * 0.42;
                        self.domain = MovementDomain::Grounded;
                        self.grounded = true;
                        self.velocity = Vec3::ZERO;
                    }
                }
                if self.grounded && intent.climb_vertical < -0.1 {
                    self.domain = MovementDomain::Grounded;
                } else {
                    self.domain = MovementDomain::Climbing;
                }
                return;
            }
        } else if self.domain == MovementDomain::Climbing && !intent.in_climb_zone {
            self.domain = MovementDomain::Airborne;
        }

        // 4. Crouch, Power-Slide, Dodge & Roll State Transitions
        let wish_flat = Vec3::new(intent.wish_dir_world.x, 0.0, intent.wish_dir_world.z);
        let wish_mag = wish_flat.length().clamp(0.0, 1.0);
        let wish_dir = if wish_mag > 1e-4 {
            wish_flat / wish_mag
        } else {
            Vec3::ZERO
        };

        if first_sub
            && self.grounded
            && !matches!(
                self.domain,
                MovementDomain::Dodging | MovementDomain::Rolling
            )
        {
            if intent.roll_pressed {
                self.domain = MovementDomain::Rolling;
                self.action_dir = if wish_mag > 0.1 {
                    wish_dir
                } else {
                    self.rotation() * Vec3::Z
                };
                self.action_timer_s = 0.0;
                self.action_duration_s = self.profile.roll_duration_s.max(0.2);
                self.yaw_rad = self.action_dir.x.atan2(self.action_dir.z);
            } else if intent.dodge_pressed {
                self.domain = MovementDomain::Dodging;
                self.action_dir = if wish_mag > 0.1 {
                    wish_dir
                } else {
                    -(self.rotation() * Vec3::Z)
                };
                self.action_timer_s = 0.0;
                self.action_duration_s = self.profile.dodge_duration_s.max(0.15);
            } else if intent.crouch_held
                && self.domain != MovementDomain::Sliding
                && self.horizontal_speed() >= self.profile.run_speed_m_s * 1.18
            {
                // High-speed crouch initiates Momentum Power-Slide!
                self.domain = MovementDomain::Sliding;
                let cur_h = Vec3::new(self.velocity.x, 0.0, self.velocity.z).normalize_or_zero();
                self.action_dir = if cur_h.length_squared() > 0.1 {
                    cur_h
                } else {
                    self.rotation() * Vec3::Z
                };
                let launch = self
                    .horizontal_speed()
                    .max(self.profile.slide_initial_speed_m_s);
                self.velocity.x = self.action_dir.x * launch;
                self.velocity.z = self.action_dir.z * launch;
            }
        }

        // Smooth capsule height adjustment + real overhead ceiling clearance check before standing up!
        // NOTE: Only check overhead clearance when actually trying to stand up from a crouch/slide/roll —
        // never force an already-standing character into a permanent crouch under indoor arches/chandeliers.
        let wants_low_capsule = matches!(
            self.domain,
            MovementDomain::Sliding | MovementDomain::Rolling
        ) || (self.grounded && intent.crouch_held);
        let was_crouched = self.domain == MovementDomain::Crouching;
        let can_stand = if wants_low_capsule {
            false
        } else if !was_crouched {
            true
        } else if let Some(pw) = physics.as_deref_mut() {
            if pw.metrics().total_colliders > 0 {
                pw.has_ceiling_clearance(
                    self.position,
                    self.profile.capsule_radius_m,
                    self.profile.standing_height_m,
                    ignore_entity,
                )
            } else {
                true
            }
        } else {
            true
        };
        let is_crouched = wants_low_capsule || (was_crouched && !can_stand);
        let target_h = if is_crouched {
            self.profile.crouched_height_m
        } else {
            self.profile.standing_height_m
        };
        self.current_capsule_height_m +=
            (target_h - self.current_capsule_height_m) * (dt * 16.0).clamp(0.0, 1.0);

        // 5. Horizontal Velocity Update (Authority-aware: RootMotion vs Dodge/Roll/Slide vs Inertia Accel/Decel)
        match self.authority {
            MotionAuthorityMode::RootMotionFull => {
                if dt > 1e-5 {
                    self.velocity = intent.root_motion_delta / dt;
                }
                self.yaw_rad = wrap_angle_rad(self.yaw_rad + intent.root_yaw_delta_rad);
            }
            MotionAuthorityMode::HybridRootHorizontalPhysicsVertical => {
                if dt > 1e-5 {
                    self.velocity.x = intent.root_motion_delta.x / dt;
                    self.velocity.z = intent.root_motion_delta.z / dt;
                }
                self.yaw_rad = wrap_angle_rad(self.yaw_rad + intent.root_yaw_delta_rad);
            }
            _ => match self.domain {
                MovementDomain::Dodging | MovementDomain::Rolling => {
                    self.action_timer_s += dt;
                    let u = (self.action_timer_s / self.action_duration_s.max(0.1)).clamp(0.0, 1.0);
                    let base_spd = if self.domain == MovementDomain::Rolling {
                        self.profile.roll_speed_m_s
                    } else {
                        self.profile.dodge_speed_m_s
                    };
                    // Fast burst curve tapering smoothly into locomotion speed at end
                    let envelope = (1.0 - u * u * 0.65).clamp(0.25, 1.0);
                    self.velocity.x = self.action_dir.x * base_spd * envelope;
                    self.velocity.z = self.action_dir.z * base_spd * envelope;
                    if u >= 1.0 {
                        self.domain = if is_crouched {
                            MovementDomain::Crouching
                        } else if self.grounded {
                            MovementDomain::Grounded
                        } else {
                            MovementDomain::Airborne
                        };
                    }
                }
                MovementDomain::Sliding => {
                    // Downhill slope boosts slide; flat/uphill bleeds speed smoothly into Crouch
                    let slope_tangent = (Vec3::NEG_Y
                        - self.ground_normal * Vec3::NEG_Y.dot(self.ground_normal))
                    .with_y(0.0);
                    let downhill_boost = slope_tangent.dot(self.action_dir) * 14.0;
                    let cur_spd = self.horizontal_speed();
                    let next_spd = (cur_spd
                        + (downhill_boost - self.profile.slide_friction_m_s2) * dt)
                        .max(0.0);
                    self.velocity.x = self.action_dir.x * next_spd;
                    self.velocity.z = self.action_dir.z * next_spd;
                    if !intent.crouch_held
                        || next_spd <= self.profile.slide_min_speed_m_s
                        || !self.grounded
                    {
                        self.domain = if is_crouched && self.grounded {
                            MovementDomain::Crouching
                        } else if self.grounded {
                            MovementDomain::Grounded
                        } else {
                            MovementDomain::Airborne
                        };
                    }
                }
                _ => {
                    if self.grounded {
                        self.domain = if is_crouched {
                            MovementDomain::Crouching
                        } else {
                            MovementDomain::Grounded
                        };
                    } else {
                        self.domain = MovementDomain::Airborne;
                    }

                    // Orientation & Strafe / Backpedal speed scaling
                    let max_turn = self.profile.max_turn_rate_deg_s.to_radians() * dt;
                    let strafe_mode =
                        intent.aim_dir_world.is_some() || !self.profile.orient_rotation_to_movement;
                    if let Some(aim) = intent.aim_dir_world {
                        if aim.x.hypot(aim.z) > 1e-3 {
                            self.yaw_rad = rotate_towards_angle(
                                self.yaw_rad,
                                aim.x.atan2(aim.z),
                                max_turn * 1.35,
                            );
                        }
                    } else if self.profile.orient_rotation_to_movement && wish_mag > 0.05 {
                        let target_yaw = wish_dir.x.atan2(wish_dir.z);
                        let air_turn_scale = if self.grounded {
                            1.0
                        } else {
                            self.profile.air_control.clamp(0.2, 1.0)
                        };
                        self.yaw_rad = rotate_towards_angle(
                            self.yaw_rad,
                            target_yaw,
                            max_turn * air_turn_scale,
                        );
                    }

                    // Select gait & max speed.
                    // In Tank / FirstPerson (`strafe_mode`), still allow forward sprinting when moving
                    // aligned with the character's facing direction, while blocking sideways/backpedal sprint.
                    let fwd_facing = Vec3::new(self.yaw_rad.sin(), 0.0, self.yaw_rad.cos());
                    let can_sprint_here = !strafe_mode || fwd_facing.dot(wish_dir) > 0.70;
                    let mut target_spd = if is_crouched {
                        self.gait = if wish_mag > 0.05 {
                            LocomotionGait::CrouchWalk
                        } else {
                            LocomotionGait::CrouchIdle
                        };
                        self.profile.crouch_speed_m_s * wish_mag
                    } else if wish_mag <= 0.05 {
                        self.gait = LocomotionGait::Idle;
                        0.0
                    } else if intent.sprint && can_sprint_here {
                        self.gait = LocomotionGait::Sprint;
                        self.profile.sprint_speed_m_s
                    } else if intent.walk_toggle || wish_mag < 0.55 {
                        self.gait = if strafe_mode {
                            LocomotionGait::Strafe
                        } else {
                            LocomotionGait::Walk
                        };
                        self.profile.walk_speed_m_s * (wish_mag / 0.55).min(1.0)
                    } else {
                        self.gait = if strafe_mode {
                            LocomotionGait::Strafe
                        } else {
                            LocomotionGait::Run
                        };
                        self.profile.run_speed_m_s * wish_mag
                    };

                    if strafe_mode && wish_mag > 0.05 {
                        let fwd = Vec3::new(self.yaw_rad.sin(), 0.0, self.yaw_rad.cos());
                        let align = fwd.dot(wish_dir); // +1 forward, 0 pure strafe, -1 backpedal
                        let dir_mult = if align >= 0.0 {
                            self.profile.strafe_speed_mult
                                + (1.0 - self.profile.strafe_speed_mult) * align
                        } else {
                            self.profile.strafe_speed_mult
                                + (self.profile.backpedal_speed_mult
                                    - self.profile.strafe_speed_mult)
                                    * (-align)
                        };
                        target_spd *= dir_mult;
                    }

                    // Heavy landing recovery brief momentum dampen
                    if self.grounded
                        && self.landing_recovery_timer_s > 0.0
                        && self.jump_phase == JumpPhase7::HeavyLanding
                    {
                        target_spd *= 0.38;
                    }

                    let target_vel_xz = wish_dir * target_spd;
                    let cur_vel_xz = Vec3::new(self.velocity.x, 0.0, self.velocity.z);
                    let new_vel_xz = if self.grounded {
                        if wish_mag <= 0.05 {
                            // Crisp ground deceleration + braking friction (zero ice-skating!)
                            let friction_drop =
                                cur_vel_xz * (self.profile.braking_friction * dt).clamp(0.0, 0.85);
                            let after_fric = cur_vel_xz - friction_drop;
                            let step = self.profile.ground_decel_m_s2 * dt;
                            if after_fric.length() <= step {
                                Vec3::ZERO
                            } else {
                                after_fric - after_fric.normalize_or_zero() * step
                            }
                        } else {
                            let reversing = cur_vel_xz.length_squared() > 0.25
                                && cur_vel_xz.normalize_or_zero().dot(wish_dir) < -0.35;
                            let accel = self.profile.ground_accel_m_s2
                                * if reversing {
                                    self.profile.pivot_accel_mult
                                } else {
                                    1.0
                                };
                            let delta = target_vel_xz - cur_vel_xz;
                            let max_step = accel * dt;
                            if delta.length() <= max_step {
                                target_vel_xz
                            } else {
                                cur_vel_xz + delta.normalize_or_zero() * max_step
                            }
                        }
                    } else {
                        // Airborne momentum preservation + responsive Air Control (§3)
                        let air_acc =
                            self.profile.air_accel_m_s2 * self.profile.air_control.clamp(0.05, 1.0);
                        let delta = target_vel_xz - cur_vel_xz;
                        let max_step = air_acc * dt;
                        if wish_mag > 0.05 {
                            if delta.length() <= max_step {
                                target_vel_xz
                            } else {
                                cur_vel_xz + delta.normalize_or_zero() * max_step
                            }
                        } else {
                            cur_vel_xz * (1.0 - 0.35 * dt).clamp(0.0, 1.0)
                        }
                    };
                    self.velocity.x = new_vel_xz.x;
                    self.velocity.z = new_vel_xz.z;
                }
            },
        }

        // 6. 7-Phase Jump, Coyote Time, Jump Buffer, Anticipation, Gravity & Steep Slope Sliding (§3)
        self.jump_buffer_timer_s = (self.jump_buffer_timer_s - dt).max(0.0);
        if self.grounded {
            self.coyote_timer_s = self.profile.coyote_time_s;
            self.jumps_used = 0;
            self.peak_airborne_y = self.position.y;

            if self.landing_recovery_timer_s > 0.0 {
                self.landing_recovery_timer_s = (self.landing_recovery_timer_s - dt).max(0.0);
                if self.landing_recovery_timer_s <= 0.0
                    && self.jump_phase != JumpPhase7::Anticipation
                {
                    self.jump_phase = JumpPhase7::Grounded;
                }
            }

            // Steep unwalkable slope sliding
            if self.slope_angle_deg > self.profile.max_walkable_slope_deg + 0.5 {
                let slide_dir = (Vec3::NEG_Y
                    - self.ground_normal * Vec3::NEG_Y.dot(self.ground_normal))
                .normalize_or_zero();
                self.velocity += slide_dir * (self.profile.slope_slide_accel_m_s2 * dt);
            }
        } else {
            self.coyote_timer_s = (self.coyote_timer_s - dt).max(0.0);
            self.peak_airborne_y = self.peak_airborne_y.max(self.position.y);
        }

        let walkable =
            !self.grounded || self.slope_angle_deg <= self.profile.max_walkable_slope_deg + 1.0;
        let can_ground_jump = (self.grounded || self.coyote_timer_s > 0.0) && walkable;
        let can_air_jump = !can_ground_jump
            && self.jumps_used > 0
            && self.jumps_used < self.profile.max_jumps.max(1);

        if self.jump_phase == JumpPhase7::Anticipation {
            self.anticipation_timer_s = (self.anticipation_timer_s - dt).max(0.0);
            if self.anticipation_timer_s <= 0.0 {
                self.launch_jump();
            }
        } else if self.jump_buffer_timer_s > 0.0 && (can_ground_jump || can_air_jump) {
            self.jump_buffer_timer_s = 0.0;
            self.coyote_timer_s = 0.0;
            self.landing_recovery_timer_s = 0.0;
            if self.grounded && self.profile.jump_anticipation_s > 0.005 {
                self.jump_phase = JumpPhase7::Anticipation;
                self.anticipation_timer_s = self.profile.jump_anticipation_s;
            } else {
                self.launch_jump();
            }
        }

        // Phase-shaped vertical gravity (eliminates floatiness while giving crisp apex readability & short-hop control!)
        if self.authority != MotionAuthorityMode::RootMotionFull && !self.grounded {
            let grav = if self.velocity.y.abs() <= self.profile.apex_velocity_threshold_m_s {
                self.profile.gravity_apex_m_s2
            } else if self.velocity.y > 0.0 {
                let cut = if !intent.jump_held {
                    self.profile.short_hop_gravity_mult
                } else {
                    1.0
                };
                self.profile.gravity_up_m_s2 * cut
            } else {
                self.profile.gravity_down_m_s2
            };
            self.velocity.y =
                (self.velocity.y - grav * dt).max(-self.profile.terminal_fall_speed_m_s);
        } else if self.grounded && self.velocity.y <= 0.0 {
            // Tiny downward hold-force only so Rapier detects ground contact cleanly without accumulating negative vy
            self.velocity.y = -0.05;
        }

        // 7. Authoritative Capsule Sweep & Collision Resolution
        let was_grounded = self.grounded && self.velocity.y <= 0.05;
        let pre_sweep_vy = self.velocity.y;
        let knockback = intent.external_knockback_velocity.with_y(0.0);
        self.velocity += knockback;
        self.sweep_and_resolve(
            physics,
            fallback_floor_y,
            ignore_entity,
            obstacles,
            was_grounded,
            dt,
        );
        self.velocity -= knockback;

        if self.hit_ceiling && self.velocity.y > 0.0 {
            self.velocity.y = 0.0;
        }

        if self.grounded {
            if !was_grounded && pre_sweep_vy < -0.25 {
                let impact_spd = (-pre_sweep_vy).max(0.0);
                self.on_landed(impact_spd);
            } else if !matches!(
                self.jump_phase,
                JumpPhase7::Anticipation | JumpPhase7::LightLanding | JumpPhase7::HeavyLanding
            ) {
                self.jump_phase = JumpPhase7::Grounded;
            }
            if self.velocity.y < 0.0 {
                self.velocity.y = 0.0;
            }
        } else {
            self.domain = MovementDomain::Airborne;
            self.platform.entity = None;
            self.jump_phase = if self.velocity.y > self.profile.apex_velocity_threshold_m_s {
                JumpPhase7::Ascending
            } else if self.velocity.y >= -self.profile.apex_velocity_threshold_m_s {
                JumpPhase7::Apex
            } else {
                JumpPhase7::Descending
            };
        }
    }

    fn launch_jump(&mut self) {
        self.velocity.y = self.profile.jump_velocity_m_s.max(2.5);
        self.grounded = false;
        self.coyote_timer_s = 0.0;
        self.anticipation_timer_s = 0.0;
        self.jumps_used = self.jumps_used.saturating_add(1).max(1);
        self.domain = MovementDomain::Airborne;
        self.jump_phase = JumpPhase7::Ascending;
        self.peak_airborne_y = self.position.y;
        self.platform.entity = None;
    }

    fn on_landed(&mut self, impact_speed_m_s: f32) {
        self.last_landing_impact_speed_m_s = impact_speed_m_s;
        if impact_speed_m_s >= self.profile.heavy_landing_min_speed_m_s {
            self.jump_phase = JumpPhase7::HeavyLanding;
            self.landing_recovery_timer_s = self.profile.heavy_landing_recovery_s;
        } else if impact_speed_m_s >= self.profile.light_landing_min_speed_m_s {
            self.jump_phase = JumpPhase7::LightLanding;
            self.landing_recovery_timer_s = self.profile.light_landing_recovery_s;
        } else {
            self.jump_phase = JumpPhase7::Grounded;
            self.landing_recovery_timer_s = 0.0;
        }
        if impact_speed_m_s > self.profile.fall_damage_threshold_speed_m_s {
            self.last_fall_damage = (impact_speed_m_s
                - self.profile.fall_damage_threshold_speed_m_s)
                * self.profile.fall_damage_per_m_s;
        }
    }

    fn sweep_and_resolve(
        &mut self,
        physics: Option<&mut PhysicsWorld>,
        fallback_floor_y: Option<f32>,
        ignore_entity: Option<EntityId>,
        obstacles: &[ObstacleBox],
        was_grounded: bool,
        dt: f32,
    ) {
        let desired_delta = self.velocity * dt;
        if let Some(pw) = physics {
            if pw.metrics().total_colliders > 0 {
                let res: CharacterMoveResult = pw.move_character_capsule_stateful(
                    self.position,
                    desired_delta,
                    self.profile.capsule_radius_m,
                    self.current_capsule_height_m,
                    self.profile.max_step_height_m,
                    self.profile.max_walkable_slope_deg,
                    was_grounded,
                    dt,
                    ignore_entity,
                );
                self.position = res.position;
                self.grounded = res.grounded && self.velocity.y <= 0.05;
                self.ground_normal = res.ground_normal;
                self.slope_angle_deg = res.slope_angle_deg;
                self.hit_wall = res.hit_wall;
                self.wall_normal = res.hit_normal;
                self.hit_ceiling = res.hit_ceiling;
                if self.grounded {
                    if self.platform.entity != res.support_entity {
                        self.platform.entity = res.support_entity;
                    }
                }
                return;
            }
        }

        // Headless / zero-collider fallback: preserve the legacy AABB wall-slide + stair solver
        // inside this motor so the editor never performs a second position write.
        self.position += desired_delta;
        let floor_y = fallback_floor_y.unwrap_or(f32::NEG_INFINITY);
        let col = CharacterCollider {
            radius: self.profile.capsule_radius_m,
            height: self.current_capsule_height_m,
            step_height: self.profile.max_step_height_m,
        }
        .resolve_with_ground(self.position, obstacles, floor_y);
        self.position = col.position;
        let supported_by_obstacle_top = obstacles.iter().any(|b| {
            let dx = self.position.x - self.position.x.clamp(b.min.x, b.max.x);
            let dz = self.position.z - self.position.z.clamp(b.min.z, b.max.z);
            (self.position.y - b.max.y).abs() <= 0.03
                && dx * dx + dz * dz <= self.profile.capsule_radius_m.powi(2)
        });
        self.grounded = col.grounded || supported_by_obstacle_top;
        self.hit_wall = col.hit_wall;
        self.hit_ceiling = false;
        self.ground_normal = Vec3::Y;
        self.slope_angle_deg = 0.0;
        if let Some(fy) = fallback_floor_y {
            if self.position.y <= fy && self.velocity.y <= 0.05 {
                self.position.y = fy;
                self.grounded = true;
            } else if !self.grounded {
                self.grounded = false;
            }
        }
        if self.grounded && self.velocity.y < 0.0 {
            self.velocity.y = 0.0;
        }
    }

    fn update_local_velocity_metrics(&mut self) {
        let fwd = Vec3::new(self.yaw_rad.sin(), 0.0, self.yaw_rad.cos());
        let right = Vec3::new(self.yaw_rad.cos(), 0.0, -self.yaw_rad.sin());
        let v_flat = Vec3::new(self.velocity.x, 0.0, self.velocity.z);
        let vf = v_flat.dot(fwd);
        let vr = v_flat.dot(right);
        self.local_velocity_xz = [vr, vf];
        self.local_move_angle_deg = if v_flat.length_squared() > 0.02 {
            vr.atan2(vf).to_degrees()
        } else {
            0.0
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_physics::{BodyKind, ColliderShapeDesc, RigidBodyDesc};

    #[test]
    fn seven_phase_jump_never_falls_during_ascent_and_never_snaps_24cm_midair() {
        let mut pw = PhysicsWorld::default();
        let floor_id = EntityId::from_u128(1);
        pw.add_body(
            floor_id,
            Vec3::new(0.0, -0.5, 0.0),
            Quat::IDENTITY,
            &RigidBodyDesc {
                kind: BodyKind::Static,
                shape: ColliderShapeDesc::Box {
                    half_extents: [25.0, 0.5, 25.0],
                },
                ..Default::default()
            },
        );

        let mut motor = UniversalCharacterMotor::new(
            CharacterMovementProfile::preset_humanoid_athletic(),
            Vec3::ZERO,
            0.0,
        );
        let dt = 1.0 / 60.0;

        // Trigger jump
        motor.step(
            CharacterMoveIntent {
                jump_held: true,
                ..Default::default()
            },
            Some(&mut pw),
            None,
            None,
            dt,
        );

        let mut saw_anticipation_or_ascend = matches!(
            motor.jump_phase,
            JumpPhase7::Anticipation | JumpPhase7::Ascending
        );
        let mut saw_apex = false;
        let mut saw_descending = false;
        let mut saw_landing = false;
        let mut prev_y = motor.position.y;
        let mut max_frame_drop = 0.0_f32;

        for frame in 0..90 {
            let was_ascending = motor.jump_phase == JumpPhase7::Ascending;
            motor.step(
                CharacterMoveIntent {
                    jump_held: frame < 18,
                    ..Default::default()
                },
                Some(&mut pw),
                None,
                None,
                dt,
            );
            if was_ascending && motor.jump_phase == JumpPhase7::Ascending {
                assert!(
                    motor.position.y >= prev_y - 1e-5,
                    "Character dropped during ascent! prev_y={prev_y}, y={}",
                    motor.position.y
                );
            }
            let drop = (prev_y - motor.position.y).max(0.0);
            max_frame_drop = max_frame_drop.max(drop);
            prev_y = motor.position.y;

            saw_anticipation_or_ascend |= motor.jump_phase == JumpPhase7::Ascending;
            saw_apex |= motor.jump_phase == JumpPhase7::Apex;
            saw_descending |= motor.jump_phase == JumpPhase7::Descending;
            saw_landing |= matches!(
                motor.jump_phase,
                JumpPhase7::LightLanding | JumpPhase7::HeavyLanding
            );
        }

        assert!(saw_anticipation_or_ascend && saw_apex && saw_descending && saw_landing);
        // At 60Hz, max ballistic fall step near landing (~8 m/s * 1/60s = ~0.133m) must NEVER be a 0.24m snap!
        assert!(
            max_frame_drop < 0.20,
            "Midair ground-snap detected! max_frame_drop={max_frame_drop:.3}m"
        );
        assert!(
            motor.position.y >= -0.005 && motor.position.y <= 0.025,
            "Final landed Y must rest cleanly on floor without penetration (within Rapier 0.02m skin): y={}",
            motor.position.y
        );
    }

    #[test]
    fn supports_negative_elevation_valleys_moving_platforms_slide_swim_climb_and_parkour() {
        let mut pw = PhysicsWorld::default();
        // Valley floor at Y = -2.5m (verifies zero artificial y >= 0.0 clamp!)
        pw.add_body(
            EntityId::from_u128(2),
            Vec3::new(0.0, -3.0, 0.0),
            Quat::IDENTITY,
            &RigidBodyDesc {
                kind: BodyKind::Static,
                shape: ColliderShapeDesc::Box {
                    half_extents: [30.0, 0.5, 30.0],
                },
                ..Default::default()
            },
        );
        let mut motor = UniversalCharacterMotor::new(
            CharacterMovementProfile::preset_humanoid_athletic(),
            Vec3::new(0.0, -2.5, 0.0),
            0.0,
        );

        // 1. Sprint -> Crouch Power-Slide at Y = -2.5m
        for _ in 0..25 {
            motor.step(
                CharacterMoveIntent {
                    wish_dir_world: Vec3::Z,
                    sprint: true,
                    ..Default::default()
                },
                Some(&mut pw),
                None,
                None,
                1.0 / 60.0,
            );
        }
        assert!(motor.horizontal_speed() > 6.5);
        assert!((motor.position.y - (-2.5)).abs() < 0.05);

        motor.step(
            CharacterMoveIntent {
                wish_dir_world: Vec3::Z,
                crouch_held: true,
                ..Default::default()
            },
            Some(&mut pw),
            None,
            None,
            1.0 / 60.0,
        );
        assert_eq!(motor.domain, MovementDomain::Sliding);

        // 2. Moving Platform linear + yaw carry
        let plat_id = EntityId::from_u128(3);
        motor.domain = MovementDomain::Grounded;
        motor.grounded = true;
        let p0 = motor.position;
        motor.apply_moving_platform_carry(plat_id, p0, 0.0, 1.0 / 60.0);
        motor.apply_moving_platform_carry(plat_id, p0 + Vec3::new(1.2, 0.0, 0.0), 0.25, 1.0 / 60.0);
        assert!((motor.position.x - (p0.x + 1.2)).abs() < 1e-3);
        assert!((motor.yaw_rad - 0.25).abs() < 1e-3);

        // 3. Swimming buoyancy
        motor.step(
            CharacterMoveIntent {
                wish_dir_world: Vec3::X,
                water_surface_y: Some(0.0),
                ..Default::default()
            },
            Some(&mut pw),
            None,
            None,
            1.0 / 60.0,
        );
        assert_eq!(motor.domain, MovementDomain::Swimming);

        // 4. Parkour Vault
        motor.domain = MovementDomain::Grounded;
        motor.grounded = true;
        motor.position = Vec3::new(0.0, -2.5, 0.0);
        motor.step(
            CharacterMoveIntent {
                jump_held: true,
                traversal_probe: Some(TraversalProbe {
                    obstacle_height_m: 1.05,
                    obstacle_depth_m: 0.55,
                    ceiling_clearance_m: 2.5,
                    has_landing_surface: true,
                }),
                ..Default::default()
            },
            Some(&mut pw),
            None,
            None,
            1.0 / 60.0,
        );
        assert_eq!(motor.domain, MovementDomain::ParkourTraversal);
        assert_eq!(motor.authority, MotionAuthorityMode::MotionWarpedAction);
    }

    #[test]
    fn external_reaction_displacement_uses_the_motor_capsule_sweep_without_persisting_velocity() {
        let mut physics = PhysicsWorld::default();
        physics.add_body(
            EntityId::from_u128(42),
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
        let mut motor =
            UniversalCharacterMotor::new(CharacterMovementProfile::default(), Vec3::ZERO, 0.0);
        motor.step(
            CharacterMoveIntent {
                external_knockback_velocity: Vec3::X * 5.0,
                ..Default::default()
            },
            Some(&mut physics),
            None,
            None,
            0.1,
        );
        assert!(
            motor.position.x > 0.35,
            "reaction must be resolved by the motor sweep, x={}",
            motor.position.x
        );
        assert!(
            motor.velocity.x.abs() < 0.1,
            "transient reaction must not remain as locomotion velocity"
        );
    }

    #[test]
    fn extracted_root_motion_delta_is_swept_once_across_fixed_substeps() {
        let mut motor =
            UniversalCharacterMotor::new(CharacterMovementProfile::default(), Vec3::ZERO, 0.0);
        motor.authority = MotionAuthorityMode::RootMotionFull;
        motor.step(
            CharacterMoveIntent {
                root_motion_delta: Vec3::new(0.6, 0.0, 0.0),
                root_yaw_delta_rad: 0.4,
                ..Default::default()
            },
            None,
            Some(0.0),
            None,
            1.0 / 30.0,
        );
        assert!(
            (motor.position.x - 0.6).abs() < 1e-4,
            "root delta applied more or less than once: {}",
            motor.position.x
        );
        assert!(
            (motor.yaw_rad - 0.4).abs() < 1e-4,
            "root yaw applied more or less than once: {}",
            motor.yaw_rad
        );
    }

    #[test]
    fn no_rapier_fallback_resolves_cached_walls_and_steps_inside_the_motor() {
        let profile = CharacterMovementProfile::preset_humanoid_athletic();
        let wall = ObstacleBox {
            min: Vec3::new(1.0, 0.0, -2.0),
            max: Vec3::new(2.0, 3.0, 2.0),
        };
        let mut against_wall = UniversalCharacterMotor::new(profile.clone(), Vec3::ZERO, 0.0);
        for _ in 0..90 {
            against_wall.step_with_obstacles(
                CharacterMoveIntent {
                    wish_dir_world: Vec3::X,
                    ..Default::default()
                },
                None,
                Some(0.0),
                None,
                &[wall],
                1.0 / 60.0,
            );
        }
        assert!(against_wall.hit_wall);
        assert!(
            against_wall.position.x <= 1.0 - profile.capsule_radius_m + 0.02,
            "fallback motor penetrated wall: x={}",
            against_wall.position.x
        );

        let step = ObstacleBox {
            min: Vec3::new(0.4, 0.0, -0.5),
            max: Vec3::new(1.4, 0.28, 0.5),
        };
        let mut onto_step = UniversalCharacterMotor::new(profile, Vec3::ZERO, 0.0);
        for _ in 0..24 {
            onto_step.step_with_obstacles(
                CharacterMoveIntent {
                    wish_dir_world: Vec3::X,
                    ..Default::default()
                },
                None,
                Some(0.0),
                None,
                &[step],
                1.0 / 60.0,
            );
            if onto_step.position.y >= 0.27 {
                break;
            }
        }
        assert!(
            onto_step.position.y >= 0.27,
            "fallback motor failed to step onto low obstacle: y={}",
            onto_step.position.y
        );
        assert!(onto_step.grounded, "motor should be grounded on step top at x={:.6}, y={:.6}, z={:.6}, radius={}, dx={}, dz={}, dy={}", onto_step.position.x, onto_step.position.y, onto_step.position.z, onto_step.profile.capsule_radius_m, onto_step.position.x - onto_step.position.x.clamp(step.min.x, step.max.x), onto_step.position.z - onto_step.position.z.clamp(step.min.z, step.max.z), onto_step.position.y-step.max.y);
    }

    /// Mandato 18 §3 — Regression Guardrail preserving Michele's Tank Sprint & Speed Authority Fixes (2dc4792 / f00657d):
    /// 1. In Tank/Strafe mode (`strafe_mode = true`), forward sprint MUST work (`gait == Sprint`).
    /// 2. Sideways or backpedal sprint in Tank mode MUST be blocked (no sideways sprint exploit).
    /// 3. Transient knockback / impact modifiers MUST NEVER permanently alter `profile` base speeds.
    #[test]
    fn michele_regression_tank_forward_sprint_and_profile_immutability() {
        let mut profile = CharacterMovementProfile::default();
        profile.orient_rotation_to_movement = false; // Tank / Strafe mode
        profile.run_speed_m_s = 1.7;
        profile.walk_speed_m_s = (1.7 * 0.65_f32).max(0.4);
        profile.sprint_speed_m_s = 1.7 * 1.8;
        let orig_run = profile.run_speed_m_s;
        let orig_sprint = profile.sprint_speed_m_s;

        // Character facing +Z (yaw = 0.0 -> fwd_facing = (0, 0, 1))
        let mut motor = UniversalCharacterMotor::new(profile, Vec3::ZERO, 0.0);
        for _ in 0..30 {
            motor.step(
                CharacterMoveIntent {
                    wish_dir_world: Vec3::Z,
                    sprint: true,
                    ..Default::default()
                },
                None,
                Some(0.0),
                None,
                1.0 / 60.0,
            );
        }
        assert_eq!(
            motor.gait,
            LocomotionGait::Sprint,
            "Tank forward sprint must NOT be locked out"
        );
        assert!(
            motor.velocity.z > orig_run + 0.5,
            "Tank forward sprint must exceed run speed: vz={}",
            motor.velocity.z
        );

        // Backpedal (-Z) with sprint held in Tank mode must NOT sprint
        for _ in 0..30 {
            motor.step(
                CharacterMoveIntent {
                    wish_dir_world: -Vec3::Z,
                    sprint: true,
                    ..Default::default()
                },
                None,
                Some(0.0),
                None,
                1.0 / 60.0,
            );
        }
        assert_ne!(
            motor.gait,
            LocomotionGait::Sprint,
            "Tank backpedal must not trigger Sprint gait"
        );

        // Apply strong transient knockback and confirm base profile speeds remain untouched
        motor.step(
            CharacterMoveIntent {
                external_knockback_velocity: Vec3::X * 8.0,
                ..Default::default()
            },
            None,
            Some(0.0),
            None,
            1.0 / 60.0,
        );
        assert!((motor.profile.run_speed_m_s - orig_run).abs() < 1e-6);
        assert!((motor.profile.sprint_speed_m_s - orig_sprint).abs() < 1e-6);
    }
}
