//! Generic Skeletal Socket Attachment, Two-Handed Grip + Off-Hand IK, Alternate Stance Poses,
//! Smooth Transitions & Held-Object Wall/Sweep Collision (`engine_gameplay::equipment_attach`) — Mandate §6.
//!
//! 100% data-driven and game-agnostic: weapons/tools/instruments (such as an Explorer electric guitar,
//! rifle, greatsword, shield, or torch) configure primary socket, off-hand grip point, alternate poses
//! (`Holstered`, `RestCarry`, `CombatReady`, `ActiveUse`, custom named poses), transition blend speed,
//! and held-object physical collision capsule purely via `SocketAttachmentSpec` in `items.json`.

use crate::advanced_combat::compute_bone_socket_transform;
use crate::items_inventory::SocketAttachmentSpec;
use engine_core::world::EntityId;
use engine_physics::PhysicsWorld;
use glam::{Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum EquipmentGripMode {
    #[default]
    OneHanded,
    TwoHanded,
    DualWield,
    PropCarry,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum EquipmentStance {
    Holstered,
    #[default]
    RestCarry,
    CombatReady,
    ActiveUse,
    Alternate(String),
}

/// Authorable socket/offset override for a specific stance (e.g. `"Rest"`, `"CombatReady"`, `"Playing"`, `"Aiming"`, `"HolsteredHip"`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AttachmentPoseSpec {
    #[serde(default = "default_right_hand_str")]
    pub socket_bone: String,
    #[serde(default)]
    pub local_offset: [f32; 3],
    #[serde(default)]
    pub local_euler_rad: [f32; 3],
    /// Optional upper-body animation clip to blend while holding the item in this stance.
    #[serde(default)]
    pub pose_anim_clip: Option<String>,
    #[serde(default = "default_pose_weight")]
    pub pose_anim_weight: f32,
    #[serde(default = "default_one_f32")]
    pub off_hand_ik_weight: f32,
}

fn default_right_hand_str() -> String {
    "RightHand".into()
}
fn default_pose_weight() -> f32 {
    0.55
}
fn default_one_f32() -> f32 {
    1.0
}

/// Secondary / Off-Hand IK grip point authored in the attached object's local coordinate frame (§6).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SecondaryHandGripSpec {
    #[serde(default = "default_left_hand_str")]
    pub off_hand_bone: String,
    /// Grip position in the attached weapon/item's local space (e.g. guitar neck fret position `[0.0, 0.44, 0.02]`).
    pub local_grip_offset: [f32; 3],
    #[serde(default)]
    pub local_grip_euler_rad: [f32; 3],
    #[serde(default = "default_left_elbow_pole")]
    pub elbow_pole_character_local: [f32; 3],
    #[serde(default = "default_one_f32")]
    pub ik_weight: f32,
}

fn default_left_hand_str() -> String {
    "LeftHand".into()
}
fn default_left_elbow_pole() -> [f32; 3] {
    [-0.38, 0.95, -0.26]
}

/// Physical collision & swept-contact capsule authored in the held item's local space (§6).
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct HeldObjectColliderSpec {
    #[serde(default = "default_held_radius")]
    pub capsule_radius_m: f32,
    #[serde(default)]
    pub local_base: [f32; 3],
    #[serde(default = "default_held_tip")]
    pub local_tip: [f32; 3],
    /// Pulls/deflects held item smoothly back when pressing against solid world walls.
    #[serde(default = "default_true_b")]
    pub prevent_wall_penetration: bool,
}

fn default_held_radius() -> f32 {
    0.10
}
fn default_held_tip() -> [f32; 3] {
    [0.0, 0.95, 0.0]
}
fn default_true_b() -> bool {
    true
}

/// Evaluated world-space result of an equipped/holstered attachment for the current frame.
#[derive(Debug, Clone, Copy)]
pub struct EvaluatedAttachmentFrame {
    pub world_pos: Vec3,
    pub world_rot: Quat,
    pub off_hand_world_target: Option<(Vec3, Quat, Vec3, f32)>, // (grip_pos, grip_rot, local_pole, ik_weight)
    pub collision_base_world: Vec3,
    pub collision_tip_world: Vec3,
    pub collision_radius_m: f32,
    pub wall_deflection_01: f32,
}

/// Stateful attachment controller managing smooth Hermite transitions between Holstered, Rest, CombatReady,
/// ActiveUse, and Alternate stances, plus off-hand IK grip computation and wall-clip deflection (§6).
#[derive(Debug, Clone, Default)]
pub struct EquipmentAttachmentController {
    pub current_stance: EquipmentStance,
    pub previous_stance: EquipmentStance,
    pub transition_elapsed_s: f32,
    pub transition_duration_s: f32,
    pub smoothed_world_pos: Vec3,
    pub smoothed_world_rot: Quat,
    pub initialized: bool,
    pub smoothed_wall_deflection: f32,
}

impl EquipmentAttachmentController {
    pub fn set_stance(&mut self, next: EquipmentStance, duration_s: f32) {
        if self.current_stance != next {
            self.previous_stance = self.current_stance.clone();
            self.current_stance = next;
            self.transition_elapsed_s = 0.0;
            self.transition_duration_s = duration_s.max(0.04);
        }
    }

    pub fn transition_alpha(&self) -> f32 {
        if self.transition_duration_s <= 1e-4 {
            1.0
        } else {
            let u = (self.transition_elapsed_s / self.transition_duration_s).clamp(0.0, 1.0);
            u * u * (3.0 - 2.0 * u)
        }
    }

    /// Resolves `(socket_bone_name, local_offset, local_euler_rad, off_hand_ik_mult)` for a given `stance`.
    pub fn resolve_stance_pose<'a>(
        spec: &'a SocketAttachmentSpec,
        stance: &EquipmentStance,
    ) -> (&'a str, [f32; 3], [f32; 3], f32) {
        match stance {
            EquipmentStance::Holstered => {
                if let Some(alt) = spec.alternate_poses.get("Holstered") {
                    (
                        alt.socket_bone.as_str(),
                        alt.local_offset,
                        alt.local_euler_rad,
                        0.0,
                    )
                } else {
                    (
                        spec.holstered_socket_bone.as_deref().unwrap_or("Spine2"),
                        spec.holstered_local_offset,
                        spec.holstered_local_euler_rad,
                        0.0,
                    )
                }
            }
            EquipmentStance::RestCarry => {
                if let Some(alt) = spec.alternate_poses.get("Rest") {
                    (
                        alt.socket_bone.as_str(),
                        alt.local_offset,
                        alt.local_euler_rad,
                        alt.off_hand_ik_weight,
                    )
                } else {
                    let default_off_ik = if spec.grip_mode == EquipmentGripMode::TwoHanded {
                        0.85
                    } else {
                        0.0
                    };
                    (
                        spec.drawn_socket_bone.as_str(),
                        spec.drawn_local_offset,
                        spec.drawn_local_euler_rad,
                        default_off_ik,
                    )
                }
            }
            EquipmentStance::CombatReady => {
                if let Some(alt) = spec.alternate_poses.get("CombatReady") {
                    (
                        alt.socket_bone.as_str(),
                        alt.local_offset,
                        alt.local_euler_rad,
                        alt.off_hand_ik_weight,
                    )
                } else {
                    let default_off_ik = if spec.grip_mode == EquipmentGripMode::TwoHanded {
                        1.0
                    } else {
                        0.0
                    };
                    (
                        spec.drawn_socket_bone.as_str(),
                        spec.drawn_local_offset,
                        spec.drawn_local_euler_rad,
                        default_off_ik,
                    )
                }
            }
            EquipmentStance::ActiveUse => {
                if let Some(alt) = spec.alternate_poses.get("ActiveUse") {
                    (
                        alt.socket_bone.as_str(),
                        alt.local_offset,
                        alt.local_euler_rad,
                        alt.off_hand_ik_weight,
                    )
                } else {
                    // During wide one-arm melee follow-throughs, release off-hand slightly unless overridden
                    let swing_off_ik = if spec.grip_mode == EquipmentGripMode::TwoHanded {
                        0.55
                    } else {
                        0.0
                    };
                    (
                        spec.drawn_socket_bone.as_str(),
                        spec.drawn_local_offset,
                        spec.drawn_local_euler_rad,
                        swing_off_ik,
                    )
                }
            }
            EquipmentStance::Alternate(key) => {
                if let Some(alt) = spec.alternate_poses.get(key) {
                    (
                        alt.socket_bone.as_str(),
                        alt.local_offset,
                        alt.local_euler_rad,
                        alt.off_hand_ik_weight,
                    )
                } else {
                    (
                        spec.drawn_socket_bone.as_str(),
                        spec.drawn_local_offset,
                        spec.drawn_local_euler_rad,
                        1.0,
                    )
                }
            }
        }
    }

    /// Evaluates the exact primary world transform, smooth stance transition, secondary off-hand 3D IK target,
    /// and held-object wall-collision deflection + swept capsule endpoints.
    #[allow(clippy::too_many_arguments)]
    pub fn evaluate<F>(
        &mut self,
        spec: &SocketAttachmentSpec,
        character_pos: Vec3,
        character_rot: Quat,
        rig_scale: f32,
        mut find_bone_model_mat: F,
        physics: Option<&mut PhysicsWorld>,
        ignore_entity: Option<EntityId>,
        dt: f32,
    ) -> EvaluatedAttachmentFrame
    where
        F: FnMut(&str) -> Option<Mat4>,
    {
        self.transition_elapsed_s =
            (self.transition_elapsed_s + dt.max(0.0)).min(self.transition_duration_s.max(0.04));
        let alpha = self.transition_alpha();

        let (cur_bone, cur_off, cur_eul, cur_ik_mult) =
            Self::resolve_stance_pose(spec, &self.current_stance);
        let cur_mat = find_bone_model_mat(cur_bone);
        let (mut target_pos, mut target_rot) = compute_bone_socket_transform(
            character_pos,
            character_rot,
            rig_scale,
            cur_mat,
            cur_off,
            cur_eul,
        );

        let mut off_ik_mult = cur_ik_mult;
        if alpha < 0.999 {
            let (prev_bone, prev_off, prev_eul, prev_ik_mult) =
                Self::resolve_stance_pose(spec, &self.previous_stance);
            let prev_mat = find_bone_model_mat(prev_bone);
            let (p_pos, p_rot) = compute_bone_socket_transform(
                character_pos,
                character_rot,
                rig_scale,
                prev_mat,
                prev_off,
                prev_eul,
            );
            target_pos = p_pos.lerp(target_pos, alpha);
            target_rot = p_rot.slerp(target_rot, alpha).normalize();
            off_ik_mult = prev_ik_mult + (cur_ik_mult - prev_ik_mult) * alpha;
        }

        // Held-object collision segment & optional wall-penetration deflection
        let col_spec = spec.held_collision.unwrap_or(HeldObjectColliderSpec {
            capsule_radius_m: 0.10,
            local_base: [0.0, -0.20, 0.0],
            local_tip: [0.0, 0.92, 0.0],
            prevent_wall_penetration: true,
        });

        let mut target_deflection = 0.0_f32;
        if col_spec.prevent_wall_penetration && self.current_stance != EquipmentStance::Holstered {
            let raw_base = target_pos + target_rot * Vec3::from_array(col_spec.local_base);
            let raw_tip = target_pos + target_rot * Vec3::from_array(col_spec.local_tip);
            let seg = raw_tip - raw_base;
            let seg_len = seg.length();
            if seg_len > 0.05 {
                if let Some(pw) = physics {
                    if pw.metrics().total_colliders > 0 {
                        if let Some(hit) = pw
                            .raycast(raw_base, seg / seg_len, seg_len)
                            .filter(|h| ignore_entity.is_none() || h.entity != ignore_entity)
                        {
                            let overlap = (seg_len - hit.distance).max(0.0);
                            target_deflection = (overlap / seg_len).clamp(0.0, 0.85);
                        }
                    }
                }
            }
        }
        self.smoothed_wall_deflection +=
            (target_deflection - self.smoothed_wall_deflection) * (dt * 18.0).clamp(0.0, 1.0);
        if self.smoothed_wall_deflection > 0.005 {
            // Pull item slightly closer to chest & tilt upward when pressed against a wall
            let back = -(character_rot * Vec3::Z);
            target_pos += back * (0.28 * self.smoothed_wall_deflection);
            target_rot = (Quat::from_axis_angle(
                character_rot * Vec3::X,
                -0.45 * self.smoothed_wall_deflection,
            ) * target_rot)
                .normalize();
        }

        let smooth_k = if self.current_stance == EquipmentStance::ActiveUse {
            (dt * 42.0).clamp(0.0, 1.0)
        } else {
            (dt * 24.0).clamp(0.0, 1.0)
        };
        if !self.initialized {
            self.smoothed_world_pos = target_pos;
            self.smoothed_world_rot = target_rot;
            self.initialized = true;
        } else {
            self.smoothed_world_pos = self.smoothed_world_pos.lerp(target_pos, smooth_k);
            self.smoothed_world_rot = self
                .smoothed_world_rot
                .slerp(target_rot, smooth_k)
                .normalize();
        }

        let collision_base_world = self.smoothed_world_pos
            + self.smoothed_world_rot * Vec3::from_array(col_spec.local_base);
        let collision_tip_world = self.smoothed_world_pos
            + self.smoothed_world_rot * Vec3::from_array(col_spec.local_tip);

        // Compute secondary Off-Hand 3D world grip target when TwoHanded / configured!
        let off_hand_world_target = spec.off_hand_grip.as_ref().and_then(|grip| {
            let final_w = (grip.ik_weight * off_ik_mult).clamp(0.0, 1.0);
            if final_w <= 0.01 {
                return None;
            }
            let local_p = Vec3::from_array(grip.local_grip_offset);
            let local_q = Quat::from_euler(
                glam::EulerRot::XYZ,
                grip.local_grip_euler_rad[0],
                grip.local_grip_euler_rad[1],
                grip.local_grip_euler_rad[2],
            );
            let world_grip_p = self.smoothed_world_pos + self.smoothed_world_rot * local_p;
            let world_grip_q = (self.smoothed_world_rot * local_q).normalize();
            Some((
                world_grip_p,
                world_grip_q,
                Vec3::from_array(grip.elbow_pole_character_local),
                final_w,
            ))
        });

        EvaluatedAttachmentFrame {
            world_pos: self.smoothed_world_pos,
            world_rot: self.smoothed_world_rot,
            off_hand_world_target,
            collision_base_world,
            collision_tip_world,
            collision_radius_m: col_spec.capsule_radius_m,
            wall_deflection_01: self.smoothed_wall_deflection,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_handed_attachment_computes_exact_off_hand_neck_grip_and_smooth_holster_transitions() {
        let mut spec = SocketAttachmentSpec::default();
        spec.grip_mode = EquipmentGripMode::TwoHanded;
        spec.drawn_local_offset = [0.05, 0.02, 0.12];
        spec.off_hand_grip = Some(SecondaryHandGripSpec {
            off_hand_bone: "LeftHand".into(),
            local_grip_offset: [0.0, 0.46, 0.02], // Guitar neck fret grip!
            local_grip_euler_rad: [0.0, 0.0, 0.0],
            elbow_pole_character_local: [-0.38, 0.95, -0.25],
            ik_weight: 1.0,
        });

        let mut ctrl = EquipmentAttachmentController::default();
        ctrl.set_stance(EquipmentStance::CombatReady, 0.20);
        let frame = ctrl.evaluate(
            &spec,
            Vec3::ZERO,
            Quat::IDENTITY,
            1.0,
            |_| Some(Mat4::from_translation(Vec3::new(0.22, 1.05, 0.18))),
            None,
            None,
            0.25,
        );
        let (grip_pos, _, _, ik_w) = frame
            .off_hand_world_target
            .expect("TwoHanded weapon must emit off-hand IK target");
        assert!(ik_w > 0.95);
        assert!((grip_pos.distance(frame.world_pos) - 0.4604).abs() < 0.01);

        // Holstering smoothly fades off-hand IK to None
        ctrl.set_stance(EquipmentStance::Holstered, 0.15);
        let holstered = ctrl.evaluate(
            &spec,
            Vec3::ZERO,
            Quat::IDENTITY,
            1.0,
            |_| Some(Mat4::from_translation(Vec3::new(0.0, 1.25, -0.15))),
            None,
            None,
            0.20,
        );
        assert!(holstered.off_hand_world_target.is_none());
    }
}
