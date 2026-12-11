//! Data-Driven UE5 Animation Blueprint Data Structures (`abp/data.rs`).
//! Covers:
//! - `LocomotionData` (`AC_LocomotionData` / `BPI_AnimationData`)
//! - `ThreadSafeAnimSnapshot` (pre-computed Fast Path variables)
//! - `AnimLayerSet` (`ALI_Locomotion` & `ALI_UpperBodyActions`)
//! - `BlendSpace2D` (Direction x Speed continuous blending)
//! - `ChildAnimOverrides` (UE5 Child Anim Blueprint Asset Override Editor)
//! - `UpdateRateOptimization` (URO tick throttling by distance & visibility).

use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum CharacterStance {
    #[default]
    Standing,
    Crouching,
    Sprinting,
    Aiming,
    Injured,
}

/// Procedural Locomotion Warping settings (Orientation, Stride & Slope Warping).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WarpingSettings {
    pub orientation_warping: bool,
    pub stride_warping: bool,
    pub slope_warping: bool,
    pub ground_slope_deg: f32,
}

impl Default for WarpingSettings {
    fn default() -> Self {
        Self {
            orientation_warping: true,
            stride_warping: true,
            slope_warping: true,
            ground_slope_deg: 0.0,
        }
    }
}

/// Controlled Additive Layer weights (Breathing, Lean, Aim Offset, Directional Hit React, Head Look-At).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdditiveWeights {
    pub breathing: f32,
    pub lean_scale: f32,
    pub aim_offset_alpha: f32,
    pub hit_react_alpha: f32,
    pub head_look_at_alpha: f32,
}

impl Default for AdditiveWeights {
    fn default() -> Self {
        Self {
            breathing: 0.35,
            lean_scale: 1.0,
            aim_offset_alpha: 1.0,
            hit_react_alpha: 0.0,
            head_look_at_alpha: 0.85,
        }
    }
}

/// Gameplay-side data gathered by `AC_LocomotionData` and exposed via `BPI_AnimationData`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocomotionData {
    pub velocity: Vec3,
    pub actor_rotation: Quat,
    pub is_accelerating: bool,
    pub is_in_air: bool,
    pub stance: CharacterStance,
    pub aim_pitch: f32,
    pub aim_yaw: f32,
    pub left_hand_ik_target: Option<Vec3>,
    pub left_foot_floor_y: Option<f32>,
    pub right_foot_floor_y: Option<f32>,
}

impl Default for LocomotionData {
    fn default() -> Self {
        Self {
            velocity: Vec3::ZERO,
            actor_rotation: Quat::IDENTITY,
            is_accelerating: false,
            is_in_air: false,
            stance: CharacterStance::Standing,
            aim_pitch: 0.0,
            aim_yaw: 0.0,
            left_hand_ik_target: None,
            left_foot_floor_y: None,
            right_foot_floor_y: None,
        }
    }
}

/// Pre-computed Fast-Path variables updated in `BlueprintThreadSafeUpdateAnimation` (worker thread safe!).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ThreadSafeAnimVars {
    pub ground_speed: f32,
    pub should_move: bool,
    pub is_falling: bool,
    /// Movement angle relative to actor forward in degrees (`-180.0..=180.0`).
    pub direction_angle: f32,
    /// Smooth body lean angle when turning while running.
    pub lean_angle: f32,
    pub aim_pitch: f32,
    pub aim_yaw: f32,
    pub stance: CharacterStance,
}

impl ThreadSafeAnimVars {
    /// Pure, thread-safe update equivalent to UE5 `BlueprintThreadSafeUpdateAnimation`.
    pub fn update_from_locomotion(&mut self, data: &LocomotionData, prev_yaw: f32, dt: f32) -> f32 {
        let horiz = Vec3::new(data.velocity.x, 0.0, data.velocity.z);
        self.ground_speed = horiz.length();
        self.should_move = self.ground_speed > 0.15 && data.is_accelerating;
        self.is_falling = data.is_in_air;
        self.stance = data.stance;
        self.aim_pitch = data.aim_pitch.clamp(-85.0, 85.0);
        self.aim_yaw = data.aim_yaw.clamp(-90.0, 90.0);

        let (yaw, _, _) = data.actor_rotation.to_euler(glam::EulerRot::YXZ);
        if self.ground_speed > 0.05 {
            let local_dir = data.actor_rotation.inverse() * (horiz / self.ground_speed);
            self.direction_angle = local_dir.x.atan2(local_dir.z).to_degrees();
        } else {
            self.direction_angle = 0.0;
        }

        let delta_yaw = (yaw - prev_yaw).clamp(-1.5, 1.5);
        let target_lean = if dt > 1e-4 {
            (delta_yaw / dt).clamp(-1.0, 1.0) * 18.0
        } else {
            0.0
        };
        self.lean_angle += (target_lean - self.lean_angle) * (dt * 6.0).clamp(0.0, 1.0);
        yaw
    }
}

/// Implementation of UE5 `ALI_Locomotion` + `ALI_UpperBodyActions` Linked Anim Layer Interface.
/// Swap at runtime via `link_anim_class_layers()` with zero changes to the base State Machine!
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnimLayerSet {
    pub layer_name: String,
    // ALI_Locomotion
    pub idle_clip: String,
    pub start_clip: String,
    pub walk_clip: String,
    pub run_clip: String,
    pub stop_clip: String,
    pub jump_start_clip: String,
    pub fall_loop_clip: String,
    pub land_clip: String,
    // ALI_UpperBodyActions
    pub aim_pose_clip: Option<String>,
    pub weapon_idle_clip: Option<String>,
    pub guard_pose_clip: Option<String>,
}

impl AnimLayerSet {
    pub fn preset_unarmed() -> Self {
        Self {
            layer_name: "ABP_Layer_Unarmed".into(),
            idle_clip: "Idle".into(),
            start_clip: "Walk".into(),
            walk_clip: "Walk".into(),
            run_clip: "Run".into(),
            stop_clip: "Idle".into(),
            jump_start_clip: "JumpStart".into(),
            fall_loop_clip: "FallLoop".into(),
            land_clip: "Land".into(),
            aim_pose_clip: None,
            weapon_idle_clip: None,
            guard_pose_clip: None,
        }
    }

    pub fn preset_pistol() -> Self {
        Self {
            layer_name: "ABP_Layer_Pistol".into(),
            idle_clip: "RE_Idle".into(),
            start_clip: "RE_Walk".into(),
            walk_clip: "RE_Walk".into(),
            run_clip: "Run".into(),
            stop_clip: "RE_Idle".into(),
            jump_start_clip: "JumpStart".into(),
            fall_loop_clip: "FallLoop".into(),
            land_clip: "Land".into(),
            aim_pose_clip: Some("PistolIdle".into()),
            weapon_idle_clip: Some("RE_Idle".into()),
            guard_pose_clip: None,
        }
    }

    pub fn preset_melee() -> Self {
        Self {
            layer_name: "ABP_Layer_Melee".into(),
            idle_clip: "Idle".into(),
            start_clip: "Walk".into(),
            walk_clip: "Walk".into(),
            run_clip: "Run".into(),
            stop_clip: "Idle".into(),
            jump_start_clip: "JumpStart".into(),
            fall_loop_clip: "FallLoop".into(),
            land_clip: "Land".into(),
            aim_pose_clip: None,
            weapon_idle_clip: Some("Idle".into()),
            guard_pose_clip: Some("PistolIdle".into()),
        }
    }

    pub fn preset_rifle() -> Self {
        Self {
            layer_name: "ABP_Layer_Rifle".into(),
            idle_clip: "RE_Idle".into(),
            start_clip: "RE_Walk".into(),
            walk_clip: "RE_Walk".into(),
            run_clip: "Run".into(),
            stop_clip: "RE_Idle".into(),
            jump_start_clip: "JumpStart".into(),
            fall_loop_clip: "FallLoop".into(),
            land_clip: "Land".into(),
            aim_pose_clip: Some("PistolIdle".into()),
            weapon_idle_clip: Some("RE_Idle".into()),
            guard_pose_clip: None,
        }
    }

    pub fn preset_injured() -> Self {
        Self {
            layer_name: "ABP_Layer_Injured".into(),
            idle_clip: "RE_Idle".into(),
            start_clip: "RE_Walk".into(),
            walk_clip: "RE_Walk".into(),
            run_clip: "RE_Walk".into(),
            stop_clip: "RE_Idle".into(),
            jump_start_clip: "JumpStart".into(),
            fall_loop_clip: "FallLoop".into(),
            land_clip: "Land".into(),
            aim_pose_clip: None,
            weapon_idle_clip: None,
            guard_pose_clip: None,
        }
    }
}

/// UE5 Primary Data Asset (`PDA_AnimProfile` / `PDA_WeaponAnimSet`) — JSON-serializable character/weapon profile.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnimProfileAsset {
    pub name: String,
    pub default_layer: AnimLayerSet,
    pub warping: WarpingSettings,
    pub additive: AdditiveWeights,
}

/// UE5 2D Blend Space (`Direction (-180..180)` x `Speed`) returning weighted clip samples.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlendSample2D {
    pub direction_deg: f32,
    pub speed: f32,
    pub clip_name: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BlendSpace2D {
    pub name: String,
    pub samples: Vec<BlendSample2D>,
}

impl BlendSpace2D {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            samples: Vec::new(),
        }
    }

    pub fn add_sample(&mut self, direction_deg: f32, speed: f32, clip_name: impl Into<String>) {
        self.samples.push(BlendSample2D {
            direction_deg,
            speed,
            clip_name: clip_name.into(),
        });
    }

    /// Evaluates normalized inverse-distance weights `(clip_name, weight)` for `(direction, speed)`.
    pub fn evaluate_weights(&self, direction_deg: f32, speed: f32) -> Vec<(&str, f32)> {
        if self.samples.is_empty() {
            return Vec::new();
        }
        let mut raw: Vec<(&str, f32)> = Vec::with_capacity(self.samples.len());
        let mut sum = 0.0_f32;
        for s in &self.samples {
            let dd = (direction_deg - s.direction_deg) / 180.0;
            let ds = (speed - s.speed) / 6.0;
            let dist = (dd * dd + ds * ds).sqrt();
            if dist < 1e-4 {
                return vec![(&s.clip_name, 1.0)];
            }
            let w = 1.0 / (dist * dist + 0.01);
            raw.push((&s.clip_name, w));
            sum += w;
        }
        if sum > 0.0 {
            for (_, w) in &mut raw {
                *w /= sum;
            }
        }
        raw
    }
}

/// UE5 Child Anim Blueprint Asset Override Editor: replaces clips without touching the parent AnimGraph.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ChildAnimOverrides {
    pub child_name: String,
    pub clip_overrides: HashMap<String, String>,
}

impl ChildAnimOverrides {
    pub fn resolve<'a>(&'a self, base_clip: &'a str) -> &'a str {
        self.clip_overrides
            .get(base_clip)
            .map(|s| s.as_str())
            .unwrap_or(base_clip)
    }
}

/// UE5 Update Rate Optimization (URO): reduces evaluation frequency for distant or off-screen skeletons.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateRateOptimization {
    pub enabled: bool,
    pub only_tick_when_rendered: bool,
    pub medium_dist: f32,
    pub far_dist: f32,
    accum_dt: f32,
    frame_counter: u32,
}

impl Default for UpdateRateOptimization {
    fn default() -> Self {
        Self {
            enabled: true,
            only_tick_when_rendered: true,
            medium_dist: 18.0,
            far_dist: 38.0,
            accum_dt: 0.0,
            frame_counter: 0,
        }
    }
}

impl UpdateRateOptimization {
    /// Returns `Some(effective_dt)` when this skeleton should evaluate this frame, or `None` to skip.
    pub fn should_tick(
        &mut self,
        dt: f32,
        distance_to_camera: f32,
        is_rendered: bool,
    ) -> Option<f32> {
        if !self.enabled {
            return Some(dt);
        }
        if self.only_tick_when_rendered && !is_rendered {
            return None;
        }
        self.accum_dt += dt;
        self.frame_counter = self.frame_counter.wrapping_add(1);
        let skip_n = if distance_to_camera > self.far_dist {
            4
        } else if distance_to_camera > self.medium_dist {
            2
        } else {
            1
        };
        if self.frame_counter.is_multiple_of(skip_n) {
            let eff = self.accum_dt;
            self.accum_dt = 0.0;
            Some(eff)
        } else {
            None
        }
    }
}
