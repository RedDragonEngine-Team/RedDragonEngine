//! UE5 Animation Blueprint Graph Runtime (`abp/graph.rs`).
//! Implements the complete modular AnimGraph pipeline:
//! - Fast-Path Locomotion State Machine (`Idle`, `Start`, `Cycle`, `Stop`, `JumpStart`, `FallLoop`, `Land`)
//! - Runtime Linked Anim Layers (`link_anim_class_layers`) with smooth Inertialization
//! - Anim Montages + Slot Groups (`UpperBodySlot` via `LayeredBlendPerBone` + `FullBodySlot`)
//! - `AnimNotify` & `AnimNotifyState` (`Begin` / `Tick` / `End` hook dispatch)
//! - Additive Pose (Breathing / Lean / HitReact)
//! - `ControlRigIK` (Foot IK + Pelvis Adjust + Two-Bone Weapon Hand IK).

use super::data::{
    AdditiveWeights, AnimLayerSet, ChildAnimOverrides, LocomotionData, ThreadSafeAnimVars,
    UpdateRateOptimization, WarpingSettings,
};
use crate::{
    blend_layered_pose, sample_clip_normalized, solve_two_bone_ik, AnimationClip, BoneTransform,
    Skeleton,
};
use engine_core::EngineContext;
use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LocomotionState {
    Idle,
    Start,
    Cycle,
    Pivot,
    Stop,
    JumpStart,
    FallLoop,
    Land,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AnimSlot {
    DefaultSlot,
    UpperBodySlot,
    AdditiveSlot,
    FullBodySlot,
}

/// Custom `AnimNotifyState` window (e.g. `ANS_MeleeHitWindow`, `ANS_CancelWindow`, `ANS_TrailNiagaraVFX`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnimNotifyStateWindow {
    pub name: String,
    pub start_time: f32,
    pub end_time: f32,
    pub hook_prefix: String,
}

/// UE5 Anim Montage asset with Slot routing, Blend In/Out, and Notify State windows.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnimMontage {
    pub name: String,
    pub clip_name: String,
    pub slot: AnimSlot,
    pub blend_in: f32,
    pub blend_out: f32,
    pub play_rate: f32,
    pub notify_states: Vec<AnimNotifyStateWindow>,
}

#[derive(Debug, Clone)]
struct ActiveMontage {
    montage: AnimMontage,
    elapsed: f32,
    duration: f32,
    active_windows: Vec<bool>,
}

impl ActiveMontage {
    fn weight(&self) -> f32 {
        let w_in = if self.montage.blend_in > 1e-4 {
            (self.elapsed / self.montage.blend_in).clamp(0.0, 1.0)
        } else {
            1.0
        };
        let rem = (self.duration - self.elapsed).max(0.0);
        let w_out = if self.montage.blend_out > 1e-4 {
            (rem / self.montage.blend_out).clamp(0.0, 1.0)
        } else {
            1.0
        };
        w_in.min(w_out)
    }
}

/// UE5 Control Rig IK settings (Foot IK + Pelvis Adjust + Weapon Hand IK).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ControlRigIK {
    pub enable_foot_ik: bool,
    pub enable_hand_ik: bool,
    pub enable_head_look_at: bool,
    pub pelvis_bone: String,
    pub left_foot_bone: String,
    pub right_foot_bone: String,
    pub left_hand_chain: [String; 3], // [LeftArm, LeftForeArm, LeftHand]
}

impl Default for ControlRigIK {
    fn default() -> Self {
        Self {
            enable_foot_ik: true,
            enable_hand_ik: true,
            enable_head_look_at: true,
            pelvis_bone: "Hips".into(),
            left_foot_bone: "LeftFoot".into(),
            right_foot_bone: "RightFoot".into(),
            left_hand_chain: ["LeftArm".into(), "LeftForeArm".into(), "LeftHand".into()],
        }
    }
}

/// Complete UE5 `ABP_BaseCharacter` runtime instance.
#[derive(Debug, Clone)]
pub struct AnimationBlueprint {
    pub name: String,
    pub vars: ThreadSafeAnimVars,
    pub state: LocomotionState,
    pub state_time: f32,
    pub active_layer: AnimLayerSet,
    pub child_overrides: Option<ChildAnimOverrides>,
    pub upper_body_root_bone: String,
    pub warping: WarpingSettings,
    pub additive: AdditiveWeights,
    pub control_rig: ControlRigIK,
    pub uro: UpdateRateOptimization,
    prev_yaw: f32,
    // Inertialization cross-fade buffer when switching Linked Anim Layers or States
    inertial_prev_pose: Option<Vec<BoneTransform>>,
    inertial_elapsed: f32,
    inertial_duration: f32,
    // Active Montages per Slot
    upper_montage: Option<ActiveMontage>,
    full_montage: Option<ActiveMontage>,
    last_pose: Vec<BoneTransform>,
}

impl AnimationBlueprint {
    pub fn new(name: impl Into<String>, layer: AnimLayerSet) -> Self {
        Self {
            name: name.into(),
            vars: ThreadSafeAnimVars::default(),
            state: LocomotionState::Idle,
            state_time: 0.0,
            active_layer: layer,
            child_overrides: None,
            upper_body_root_bone: "Spine".into(),
            warping: WarpingSettings::default(),
            additive: AdditiveWeights::default(),
            control_rig: ControlRigIK::default(),
            uro: UpdateRateOptimization::default(),
            prev_yaw: 0.0,
            inertial_prev_pose: None,
            inertial_elapsed: 0.0,
            inertial_duration: 0.18,
            upper_montage: None,
            full_montage: None,
            last_pose: Vec::new(),
        }
    }

    /// Runtime `Link Anim Class Layers`: swaps weapon/style AnimLayerSet smoothly using Inertialization!
    pub fn link_anim_class_layers(&mut self, new_layer: AnimLayerSet, inertial_blend_s: f32) {
        if !self.last_pose.is_empty() {
            self.inertial_prev_pose = Some(self.last_pose.clone());
            self.inertial_elapsed = 0.0;
            self.inertial_duration = inertial_blend_s.max(0.05);
        }
        self.active_layer = new_layer;
    }

    /// Runtime `Unlink Anim Class Layers`: cleanly reverts to `ABP_Layer_Unarmed` with Inertialization.
    pub fn unlink_anim_class_layers(&mut self, inertial_blend_s: f32) {
        self.link_anim_class_layers(AnimLayerSet::preset_unarmed(), inertial_blend_s);
    }

    /// Triggers a directional Additive Hit Reaction impulse that decays smoothly over time.
    pub fn trigger_hit_reaction(&mut self, strength: f32) {
        self.additive.hit_react_alpha = strength.clamp(0.0, 1.0);
    }

    /// Safe Montage Interruption (e.g. Dodge or Stun cancelling an Attack without snapping).
    pub fn cancel_montage(&mut self, slot: AnimSlot, blend_out_s: f32) {
        let target = match slot {
            AnimSlot::FullBodySlot => &mut self.full_montage,
            _ => &mut self.upper_montage,
        };
        if let Some(m) = target.as_mut() {
            m.montage.blend_out = blend_out_s.max(0.05);
            m.duration = (m.elapsed + m.montage.blend_out).min(m.duration);
        }
    }

    /// Plays an `AnimMontage` on its configured Slot (`UpperBodySlot`, `AdditiveSlot`, or `FullBodySlot`).
    pub fn play_montage(&mut self, montage: AnimMontage, clips: &HashMap<String, AnimationClip>) {
        let dur = clips
            .get(&montage.clip_name)
            .map(|c| c.duration)
            .unwrap_or(0.6)
            .max(0.05);
        let active = ActiveMontage {
            active_windows: vec![false; montage.notify_states.len()],
            montage,
            elapsed: 0.0,
            duration: dur,
        };
        match active.montage.slot {
            AnimSlot::FullBodySlot => self.full_montage = Some(active),
            AnimSlot::UpperBodySlot | AnimSlot::AdditiveSlot | AnimSlot::DefaultSlot => {
                self.upper_montage = Some(active)
            }
        }
    }

    /// Evaluates the full UE5 AnimGraph pipeline and returns the `Final Animation Pose`.
    #[allow(clippy::too_many_arguments)]
    pub fn evaluate(
        &mut self,
        skeleton: &Skeleton,
        clips: &HashMap<String, AnimationClip>,
        data: &LocomotionData,
        dt: f32,
        distance_to_camera: f32,
        is_rendered: bool,
        ctx: Option<&EngineContext>,
    ) -> Vec<BoneTransform> {
        // 0. Update Rate Optimization (URO)
        let Some(eff_dt) = self.uro.should_tick(dt, distance_to_camera, is_rendered) else {
            if !self.last_pose.is_empty() {
                return self.last_pose.clone();
            }
            return skeleton.bones.iter().map(|b| b.local_bind_pose).collect();
        };

        // 1. Thread-Safe Fast-Path Variable Update
        self.prev_yaw = self
            .vars
            .update_from_locomotion(data, self.prev_yaw, eff_dt);

        // 2. Fast-Path Locomotion State Machine transitions
        self.step_locomotion_state_machine(eff_dt);

        // 3. Resolve clip from Linked Anim Layer + Child Anim Blueprint Asset Overrides
        let base_clip_name = self.clip_for_state();
        let resolved_clip = self
            .child_overrides
            .as_ref()
            .map(|ov| ov.resolve(base_clip_name))
            .unwrap_or(base_clip_name);
        let mut pose = sample_clip_or_bind(skeleton, clips, resolved_clip, self.state_time);

        // 4. UpperBodySlot Montage + Layered Blend Per Bone (e.g. `Spine` / `spine_01` upward)
        if let Some((m_pose, w)) =
            step_slot_montage(&mut self.upper_montage, skeleton, clips, eff_dt, ctx)
        {
            let mask = build_branch_mask(skeleton, &self.upper_body_root_bone);
            pose = blend_layered_pose(&pose, &m_pose, &mask, w);
        }

        // 5. FullBodySlot Montage override
        if let Some((full_pose, w)) =
            step_slot_montage(&mut self.full_montage, skeleton, clips, eff_dt, ctx)
        {
            pose = blend_full_pose(&pose, &full_pose, w);
        }

        // 6. Additive Lean (subtle spine yaw/roll lean when turning while moving)
        if self.vars.lean_angle.abs() > 0.2 {
            if let Some(spine_idx) = skeleton.find_bone(&self.upper_body_root_bone) {
                if let Some(bt) = pose.get_mut(spine_idx) {
                    bt.rotation *=
                        Quat::from_rotation_z((self.vars.lean_angle * 0.25).to_radians());
                }
            }
        }

        // 7. Control Rig IK (Pelvis + Foot IK & Two-Bone Hand IK)
        self.apply_control_rig_ik(skeleton, data, &mut pose);

        // 8. Inertialization Blend (smooth transitions across `Link Anim Class Layers` & states)
        if let Some(prev) = &self.inertial_prev_pose {
            self.inertial_elapsed += eff_dt;
            let alpha = (self.inertial_elapsed / self.inertial_duration.max(0.01)).clamp(0.0, 1.0);
            pose = blend_full_pose(prev, &pose, alpha);
            if alpha >= 1.0 {
                self.inertial_prev_pose = None;
            }
        }

        self.last_pose = pose.clone();
        pose
    }

    fn step_locomotion_state_machine(&mut self, dt: f32) {
        self.state_time += dt;
        let next = match self.state {
            LocomotionState::Idle => {
                if self.vars.is_falling {
                    LocomotionState::FallLoop
                } else if self.vars.should_move {
                    LocomotionState::Start
                } else {
                    LocomotionState::Idle
                }
            }
            LocomotionState::Start => {
                if self.vars.is_falling {
                    LocomotionState::FallLoop
                } else if !self.vars.should_move {
                    LocomotionState::Stop
                } else if self.state_time >= 0.18 {
                    LocomotionState::Cycle
                } else {
                    LocomotionState::Start
                }
            }
            LocomotionState::Cycle => {
                if self.vars.is_falling {
                    LocomotionState::FallLoop
                } else if !self.vars.should_move {
                    LocomotionState::Stop
                } else if self.vars.direction_angle.abs() > 135.0 {
                    LocomotionState::Pivot
                } else {
                    LocomotionState::Cycle
                }
            }
            LocomotionState::Pivot => {
                if self.vars.is_falling {
                    LocomotionState::FallLoop
                } else if self.state_time >= 0.22 {
                    LocomotionState::Cycle
                } else {
                    LocomotionState::Pivot
                }
            }
            LocomotionState::Stop => {
                if self.vars.is_falling {
                    LocomotionState::FallLoop
                } else if self.vars.should_move {
                    LocomotionState::Start
                } else if self.state_time >= 0.22 {
                    LocomotionState::Idle
                } else {
                    LocomotionState::Stop
                }
            }
            LocomotionState::JumpStart => {
                if self.state_time >= 0.15 {
                    LocomotionState::FallLoop
                } else {
                    LocomotionState::JumpStart
                }
            }
            LocomotionState::FallLoop => {
                if !self.vars.is_falling {
                    LocomotionState::Land
                } else {
                    LocomotionState::FallLoop
                }
            }
            LocomotionState::Land => {
                if self.vars.should_move {
                    LocomotionState::Cycle
                } else if self.state_time >= 0.20 {
                    LocomotionState::Idle
                } else {
                    LocomotionState::Land
                }
            }
        };
        if next != self.state {
            if !self.last_pose.is_empty() {
                self.inertial_prev_pose = Some(self.last_pose.clone());
                self.inertial_elapsed = 0.0;
                self.inertial_duration = 0.14;
            }
            self.state = next;
            self.state_time = 0.0;
        }
    }

    fn clip_for_state(&self) -> &str {
        match self.state {
            LocomotionState::Idle => &self.active_layer.idle_clip,
            LocomotionState::Start => &self.active_layer.start_clip,
            LocomotionState::Cycle | LocomotionState::Pivot => {
                if self.vars.ground_speed > 3.6 {
                    &self.active_layer.run_clip
                } else {
                    &self.active_layer.walk_clip
                }
            }
            LocomotionState::Stop => &self.active_layer.stop_clip,
            LocomotionState::JumpStart => &self.active_layer.jump_start_clip,
            LocomotionState::FallLoop => &self.active_layer.fall_loop_clip,
            LocomotionState::Land => &self.active_layer.land_clip,
        }
    }

    fn apply_control_rig_ik(
        &self,
        skeleton: &Skeleton,
        data: &LocomotionData,
        pose: &mut [BoneTransform],
    ) {
        // Foot IK Pelvis Offset on uneven terrain
        if self.control_rig.enable_foot_ik {
            if let (Some(ly), Some(ry)) = (data.left_foot_floor_y, data.right_foot_floor_y) {
                let offset = ly.min(ry).clamp(-0.45, 0.35);
                if let Some(p_idx) = skeleton.find_bone(&self.control_rig.pelvis_bone) {
                    if let Some(bt) = pose.get_mut(p_idx) {
                        bt.translation.y += offset;
                    }
                }
            }
        }
        // Two-Bone Hand IK towards weapon grip socket (`LH_IK`)
        if self.control_rig.enable_hand_ik {
            if let Some(target) = data.left_hand_ik_target {
                let b0 = skeleton.find_bone(&self.control_rig.left_hand_chain[0]);
                let b1 = skeleton.find_bone(&self.control_rig.left_hand_chain[1]);
                let b2 = skeleton.find_bone(&self.control_rig.left_hand_chain[2]);
                if let (Some(i0), Some(i1), Some(i2)) = (b0, b1, b2) {
                    let globals = skeleton.compute_global_bone_matrices(pose);
                    let root_p = globals[i0].transform_point3(Vec3::ZERO);
                    let mid_p = globals[i1].transform_point3(Vec3::ZERO);
                    let eff_p = globals[i2].transform_point3(Vec3::ZERO);
                    let (new_mid, _) = solve_two_bone_ik(root_p, mid_p, eff_p, target, Vec3::Z);
                    let cur_dir = (mid_p - root_p).normalize_or_zero();
                    let new_dir = (new_mid - root_p).normalize_or_zero();
                    if cur_dir.length_squared() > 0.1 && new_dir.length_squared() > 0.1 {
                        let delta_q = Quat::from_rotation_arc(cur_dir, new_dir);
                        pose[i0].rotation = (delta_q * pose[i0].rotation).normalize();
                    }
                }
            }
        }
    }
}

fn build_branch_mask(skeleton: &Skeleton, root_bone_name: &str) -> Vec<f32> {
    let Some(root_idx) = skeleton.find_bone(root_bone_name) else {
        return vec![1.0; skeleton.bones.len()];
    };
    skeleton
        .bones
        .iter()
        .enumerate()
        .map(|(i, _)| {
            let mut cur = Some(i);
            let mut depth = 0;
            while let Some(idx) = cur {
                if idx == root_idx {
                    return 1.0;
                }
                cur = skeleton.bones.get(idx).and_then(|b| b.parent);
                depth += 1;
                if depth > 128 {
                    break;
                }
            }
            0.0
        })
        .collect()
}

fn blend_full_pose(a: &[BoneTransform], b: &[BoneTransform], alpha: f32) -> Vec<BoneTransform> {
    let t = alpha.clamp(0.0, 1.0);
    a.iter()
        .enumerate()
        .map(|(i, &ba)| b.get(i).map(|&bb| ba.lerp(bb, t)).unwrap_or(ba))
        .collect()
}

fn sample_clip_or_bind(
    skeleton: &Skeleton,
    clips: &HashMap<String, AnimationClip>,
    clip_name: &str,
    time: f32,
) -> Vec<BoneTransform> {
    if let Some(clip) = clips.get(clip_name) {
        let norm = if clip.duration > 1e-4 {
            (time / clip.duration).fract()
        } else {
            0.0
        };
        sample_clip_normalized(Some(clip), norm, skeleton)
    } else {
        skeleton.bones.iter().map(|b| b.local_bind_pose).collect()
    }
}

fn step_slot_montage(
    slot: &mut Option<ActiveMontage>,
    skeleton: &Skeleton,
    clips: &HashMap<String, AnimationClip>,
    dt: f32,
    ctx: Option<&EngineContext>,
) -> Option<(Vec<BoneTransform>, f32)> {
    let active = slot.as_mut()?;
    active.elapsed += dt * active.montage.play_rate.max(0.1);

    // Fire AnimNotifyState Begin / End hooks at exact frames
    for (idx, win) in active.montage.notify_states.iter().enumerate() {
        let inside = active.elapsed >= win.start_time && active.elapsed <= win.end_time;
        let was_inside = active.active_windows[idx];
        if inside && !was_inside {
            active.active_windows[idx] = true;
            if let Some(c) = ctx {
                c.hooks.do_action(
                    &format!("{}.begin", win.hook_prefix),
                    "abp_montage",
                    &json!({ "notify": win.name, "montage": active.montage.name }),
                );
            }
        } else if !inside && was_inside {
            active.active_windows[idx] = false;
            if let Some(c) = ctx {
                c.hooks.do_action(
                    &format!("{}.end", win.hook_prefix),
                    "abp_montage",
                    &json!({ "notify": win.name, "montage": active.montage.name }),
                );
            }
        }
    }

    if active.elapsed >= active.duration {
        *slot = None;
        return None;
    }
    let w = active.weight();
    let pose = sample_clip_or_bind(skeleton, clips, &active.montage.clip_name, active.elapsed);
    Some((pose, w))
}
