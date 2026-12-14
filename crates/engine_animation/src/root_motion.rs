//! Root Motion Extraction/Locking, Motion Warping & Sync Groups (`engine_animation::root_motion`) — Mandate §2, §4.
//!
//! Eliminates conflicts between skeletal root/Hips tracks and physics capsule movement:
//! - `RootMotionMode`: `InPlace` (locks Hips offset to bind pose), `ExtractHorizontal` (extracts XZ + yaw delta,
//!   locks vertical drift so jump clips NEVER drop the mesh during ascent!), or `ExtractFull3D`.
//! - `MotionWarper`: dynamically scales/rotates root displacement across `[warp_start_s, warp_end_s]` so melee
//!   lunges, parkour vaults/mantles, and vehicle entries land accurately on moving/variable-distance targets.
//! - `SyncGroup`: leader-driven normalized phase (`0.0..1.0`) synchronization across `Walk` / `Run` / `Sprint` / `Strafe`
//!   blend trees so left/right foot phases never cross-cancel during speed transitions!

use crate::{AnimationClip, BoneTransform, Skeleton};
use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum RootMotionMode {
    /// Strips root bone translation drift so physics capsule owns 100% of world position.
    #[default]
    InPlace,
    /// Extracts horizontal XZ + yaw delta into world space while locking vertical Y drift to bind pose.
    ExtractHorizontal,
    /// Extracts full 3D root delta + yaw delta into world space.
    ExtractFull3D,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct RootMotionDelta {
    pub world_translation: Vec3,
    pub yaw_delta_rad: f32,
}

/// Identifies the primary root / pelvis bone index (`Hips` / `Pelvis` / bone 0).
pub fn find_pelvis_or_root_bone(skeleton: &Skeleton) -> Option<usize> {
    skeleton
        .bones
        .iter()
        .position(|b| {
            let nl = b.name.to_ascii_lowercase();
            nl.ends_with("hips") || nl.ends_with("pelvis") || nl == "root"
        })
        .or_else(|| (!skeleton.bones.is_empty()).then_some(0))
}

/// Extracts world-space root motion delta over `[prev_time, curr_time]` (handling loop wrap-around cleanly).
pub fn extract_clip_root_motion(
    clip: &AnimationClip,
    skeleton: &Skeleton,
    prev_time: f32,
    curr_time: f32,
    rig_scale: f32,
    actor_rotation: Quat,
    mode: RootMotionMode,
) -> RootMotionDelta {
    if mode == RootMotionMode::InPlace || clip.duration <= 1e-4 {
        return RootMotionDelta::default();
    }
    let Some(root_idx) = find_pelvis_or_root_bone(skeleton) else {
        return RootMotionDelta::default();
    };
    let bind = skeleton.bones[root_idx].local_bind_pose;
    let sample_model_pos = |t: f32| -> (Vec3, Quat) {
        let bt = clip.sample_bone(root_idx, t, bind);
        // Transform through any parent armature nodes (e.g. glTF 90° X root rotation)
        let mut mat = bt.to_mat4();
        let mut p = skeleton.bones[root_idx].parent;
        while let Some(pi) = p {
            mat = skeleton.bones[pi].local_bind_pose.to_mat4() * mat;
            p = skeleton.bones[pi].parent;
        }
        mat = skeleton.root_transform * mat;
        let (_, rot, pos) = mat.to_scale_rotation_translation();
        (pos * rig_scale, rot)
    };

    let (local_delta, rot_a, rot_b) = if clip.looping && curr_time < prev_time {
        let (p_prev, r_prev) = sample_model_pos(prev_time);
        let (p_end, _) = sample_model_pos(clip.duration);
        let (p_zero, _) = sample_model_pos(0.0);
        let (p_curr, r_curr) = sample_model_pos(curr_time);
        ((p_end - p_prev) + (p_curr - p_zero), r_prev, r_curr)
    } else {
        let (p_prev, r_prev) = sample_model_pos(prev_time);
        let (p_curr, r_curr) = sample_model_pos(curr_time);
        (p_curr - p_prev, r_prev, r_curr)
    };

    let mut world_d = actor_rotation * local_delta;
    if mode == RootMotionMode::ExtractHorizontal {
        world_d.y = 0.0;
    }
    let (yaw_a, _, _) = rot_a.to_euler(glam::EulerRot::YXZ);
    let (yaw_b, _, _) = rot_b.to_euler(glam::EulerRot::YXZ);
    let mut dyaw = yaw_b - yaw_a;
    while dyaw > std::f32::consts::PI {
        dyaw -= std::f32::consts::TAU;
    }
    while dyaw < -std::f32::consts::PI {
        dyaw += std::f32::consts::TAU;
    }

    RootMotionDelta {
        world_translation: world_d,
        yaw_delta_rad: dyaw,
    }
}

/// Estimates natural forward/horizontal stride speed (m/s) of a locomotion clip by measuring
/// backward ankle travel relative to Hips during planted stance samples (`WS17`, `WS87`).
pub fn compute_clip_natural_stride_speed(
    skeleton: &Skeleton,
    clip: &AnimationClip,
    rig_scale: f32,
) -> Option<f32> {
    if clip.duration < 0.15 {
        return None;
    }
    let foot_l = skeleton.find_socket_bone("LeftFoot")?;
    let foot_r = skeleton.find_socket_bone("RightFoot")?;
    let hips = find_pelvis_or_root_bone(skeleton)?;

    // Sample at >= 60 Hz across the clip duration so multi-cycle clips (e.g. 6s takes) never alias!
    let samples = ((clip.duration * 60.0).ceil() as usize).clamp(48, 600);
    let dt = clip.duration / samples as f32;
    let mut pose = Vec::with_capacity(skeleton.bones.len());
    let mut l_pos = Vec::with_capacity(samples);
    let mut r_pos = Vec::with_capacity(samples);
    let mut h_pos = Vec::with_capacity(samples);

    for i in 0..samples {
        let t = (i as f32 + 0.5) * dt;
        clip.sample_pose_into(t, skeleton, &mut pose);
        let globals = skeleton.compute_global_bone_matrices(&pose);
        l_pos.push(globals[foot_l].w_axis.truncate() * rig_scale);
        r_pos.push(globals[foot_r].w_axis.truncate() * rig_scale);
        h_pos.push(globals[hips].w_axis.truncate() * rig_scale);
    }

    // 1. If the clip carries authored horizontal root motion, use its direct horizontal speed.
    if let (Some(h0), Some(h1)) = (h_pos.first(), h_pos.last()) {
        let root_xz = Vec3::new(h1.x - h0.x, 0.0, h1.z - h0.z).length();
        let root_speed = root_xz / clip.duration.max(0.1);
        if root_speed > 0.35 && root_speed < 12.0 {
            return Some(root_speed);
        }
    }

    // 2. Otherwise (in-place clip), measure stance-phase ankle horizontal velocity relative to Hips.
    //    Use the 75th percentile of stance speeds so heel-strike / toe-off deceleration frames do not
    //    under-estimate the true stride speed (especially on short-stance Run/Sprint cycles).
    let min_ly = l_pos.iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
    let min_ry = r_pos.iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
    let mut speeds = Vec::with_capacity(samples * 2);

    for (pos_seq, min_y) in [(&l_pos, min_ly), (&r_pos, min_ry)] {
        for i in 0..samples {
            let j = (i + 1) % samples;
            let p0 = pos_seq[i] - h_pos[i];
            let p1 = pos_seq[j] - h_pos[j];
            if (pos_seq[i].y - min_y) < 0.065 && (pos_seq[j].y - min_y) < 0.065 {
                let d_xz = Vec3::new(p1.x - p0.x, 0.0, p1.z - p0.z).length();
                let v = d_xz / dt;
                if v > 0.25 && v < 12.0 {
                    speeds.push(v);
                }
            }
        }
    }
    if speeds.len() < 4 {
        return None;
    }
    speeds.sort_by(|a, b| a.total_cmp(b));
    let p75_idx = ((speeds.len() as f32) * 0.75) as usize;
    Some(speeds[p75_idx.min(speeds.len() - 1)])
}

/// Locks the root/Hips bone translation in model space to prevent visual drift or downward jumping drop
/// when root motion is extracted or when physics owns vertical capsule motion (§2, §3).
pub fn lock_root_bone_in_place(
    skeleton: &Skeleton,
    poses: &mut [BoneTransform],
    lock_horizontal_xz: bool,
    lock_vertical_y: bool,
) {
    lock_root_bone_with_vertical_limit(skeleton, poses, lock_horizontal_xz, lock_vertical_y, None);
}

/// Locks root/Hips horizontal XZ and/or vertical Y in model space, optionally clamping
/// grounded vertical Hips excursion around bind height to prevent FBX root-Y teleports on landing.
pub fn lock_root_bone_with_vertical_limit(
    skeleton: &Skeleton,
    poses: &mut [BoneTransform],
    lock_horizontal_xz: bool,
    lock_vertical_y: bool,
    max_vertical_offset_m: Option<f32>,
) {
    if !lock_horizontal_xz && !lock_vertical_y && max_vertical_offset_m.is_none() {
        return;
    }
    let Some(root_idx) = find_pelvis_or_root_bone(skeleton) else {
        return;
    };
    if root_idx >= poses.len() {
        return;
    }
    let bind = skeleton.bones[root_idx].local_bind_pose;
    // Compute parent-chain global rotation so we lock TRUE world/model X, Y, Z axes even when
    // Armature has a 90° X or 0.01 scale transform!
    let mut parent_mat = skeleton.root_transform;
    let mut chain = Vec::new();
    let mut p = skeleton.bones[root_idx].parent;
    while let Some(pi) = p {
        chain.push(pi);
        p = skeleton.bones[pi].parent;
    }
    for &pi in chain.iter().rev() {
        parent_mat *= poses[pi].to_mat4();
    }
    let bind_model = parent_mat.transform_point3(bind.translation);
    let cur_model = parent_mat.transform_point3(poses[root_idx].translation);
    let clamped_y = if lock_vertical_y {
        bind_model.y
    } else if let Some(max_off) = max_vertical_offset_m {
        let off = max_off.abs();
        cur_model.y.clamp(bind_model.y - off, bind_model.y + off)
    } else {
        cur_model.y
    };
    let locked_model = Vec3::new(
        if lock_horizontal_xz {
            bind_model.x
        } else {
            cur_model.x
        },
        clamped_y,
        if lock_horizontal_xz {
            bind_model.z
        } else {
            cur_model.z
        },
    );
    let inv_parent = parent_mat.inverse();
    poses[root_idx].translation = inv_parent.transform_point3(locked_model);
}

// ============================================================================
/// Blend in controller-relative space. Capture the last evaluated pose before IK
/// so an interrupted jump never imports ballistic Y or reapplies pelvis compression.
/// Returns the outgoing sample time and weight of the destination for morph tracks.
pub fn blend_locomotion_pose(
    skeleton: &Skeleton,
    pose: &mut [BoneTransform],
    sm: &mut crate::AnimStateMachine,
    outgoing: Option<&AnimationClip>,
    previous_pre_ik: Option<&[BoneTransform]>,
    strict_y: bool,
    dt: f32,
) -> Option<(f32, f32)> {
    lock_root_bone_with_vertical_limit(skeleton, pose, true, strict_y, Some(0.18));
    if sm.blend_from_state.is_none() && sm.blend_from_pose.is_none() {
        return None;
    }
    let from_jump = matches!(
        sm.blend_from_state.as_deref(),
        Some(
            "Jump"
                | "Jumping"
                | "JumpApex"
                | "JumpDown"
                | "FallingToLanding"
                | "Landing"
                | "LandSoft"
                | "HardLanding"
        )
    );
    if sm.blend_elapsed == 0.0 && (strict_y || from_jump) && sm.blend_from_pose.is_none() {
        sm.blend_from_pose = previous_pre_ik.map(<[_]>::to_vec);
    }
    sm.blend_elapsed += dt;
    let alpha = sm.blend_alpha();
    if alpha >= 1.0 {
        sm.blend_from_state = None;
        sm.blend_from_pose = None;
        return None;
    }
    let time = outgoing.map(|clip| {
        let t = sm.blend_from_time + sm.blend_elapsed;
        if clip.looping && clip.duration > 0.0 {
            t % clip.duration
        } else {
            t.min(clip.duration)
        }
    });
    let mut sampled = Vec::new();
    let source = if let Some(snapshot) = &sm.blend_from_pose {
        snapshot
    } else {
        outgoing?.sample_pose_cyclic_into(time?, skeleton, &mut sampled, 0.08);
        lock_root_bone_with_vertical_limit(skeleton, &mut sampled, true, from_jump, Some(0.18));
        &sampled
    };
    for (dst, src) in pose.iter_mut().zip(source) {
        *dst = src.lerp(*dst, alpha);
    }
    time.map(|t| (t, alpha))
}

// MOTION WARPING (MELEE LUNGES, PARKOUR VAULTS/MANTLES, CONTEXTUAL ALIGNMENT)
// ============================================================================

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct MotionWarpTarget {
    pub target_pos: Vec3,
    pub target_yaw_rad: f32,
    pub warp_start_s: f32,
    pub warp_end_s: f32,
    pub warp_translation: bool,
    pub warp_rotation: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MotionWarper {
    pub active_target: Option<MotionWarpTarget>,
}

impl MotionWarper {
    pub fn set_target(&mut self, target: MotionWarpTarget) {
        self.active_target = Some(target);
    }

    pub fn clear(&mut self) {
        self.active_target = None;
    }

    /// Computes warped root translation delta and new yaw over `[prev_time_s, curr_time_s]`,
    /// smoothly converging onto `target_pos` & `target_yaw_rad` by `warp_end_s`.
    pub fn evaluate_step(
        &mut self,
        current_pos: Vec3,
        current_yaw_rad: f32,
        base_root_delta: Vec3,
        prev_time_s: f32,
        curr_time_s: f32,
    ) -> (Vec3, f32) {
        let Some(wt) = self.active_target else {
            return (base_root_delta, current_yaw_rad);
        };
        if curr_time_s < wt.warp_start_s || wt.warp_end_s <= wt.warp_start_s + 1e-4 {
            return (base_root_delta, current_yaw_rad);
        }
        let rem_before = (wt.warp_end_s - prev_time_s.max(wt.warp_start_s)).max(1e-4);
        let step_s = (curr_time_s.min(wt.warp_end_s) - prev_time_s.max(wt.warp_start_s)).max(0.0);
        let fraction = (step_s / rem_before).clamp(0.0, 1.0);

        let out_delta = if wt.warp_translation {
            (wt.target_pos - current_pos) * fraction
        } else {
            base_root_delta
        };
        let out_yaw = if wt.warp_rotation {
            let mut diff = wt.target_yaw_rad - current_yaw_rad;
            while diff > std::f32::consts::PI {
                diff -= std::f32::consts::TAU;
            }
            while diff < -std::f32::consts::PI {
                diff += std::f32::consts::TAU;
            }
            current_yaw_rad + diff * fraction
        } else {
            current_yaw_rad
        };

        if curr_time_s >= wt.warp_end_s {
            self.active_target = None;
        }
        (out_delta, out_yaw)
    }
}

// ============================================================================
// SYNC GROUPS (PHASE-LOCKED LOCOMOTION BLEND TREES)
// ============================================================================

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SyncGroup {
    /// Normalized cycle phase in `[0.0, 1.0)` shared across all synced locomotion clips (`Walk`, `Run`, `Sprint`, `Strafe`).
    pub normalized_phase: f32,
    pub effective_cycle_duration_s: f32,
}

impl SyncGroup {
    /// Advances the sync group using weighted clip durations `[(clip_duration_s, blend_weight)]`
    /// and returns the updated normalized phase `0.0..1.0`.
    pub fn advance(
        &mut self,
        weighted_durations: &[(f32, f32)],
        playback_rate: f32,
        dt: f32,
    ) -> f32 {
        let mut w_sum = 0.0_f32;
        let mut dur_sum = 0.0_f32;
        for &(dur, w) in weighted_durations {
            if dur > 0.01 && w > 0.001 {
                dur_sum += dur * w;
                w_sum += w;
            }
        }
        let eff_dur = if w_sum > 1e-4 {
            (dur_sum / w_sum).max(0.05)
        } else {
            1.0
        };
        self.effective_cycle_duration_s = eff_dur;
        if dt > 0.0 {
            self.normalized_phase =
                (self.normalized_phase + (dt * playback_rate.max(0.0)) / eff_dur).rem_euclid(1.0);
        }
        self.normalized_phase
    }

    pub fn clip_time(&self, clip_duration_s: f32) -> f32 {
        self.normalized_phase * clip_duration_s.max(0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Bone, Keyframe};
    use glam::Mat4;
    use std::collections::HashMap;

    #[test]
    fn root_lock_eliminates_vertical_hips_drift_even_under_rotated_armature() {
        // Simulate Mixamo 90-deg X rotated armature where bone local Z maps to model Y!
        let skel = Skeleton {
            name: "RotatedMixamo".into(),
            root_transform: Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2),
            bones: vec![Bone {
                name: "mixamorig:Hips".into(),
                parent: None,
                local_bind_pose: BoneTransform {
                    translation: Vec3::new(0.0, 0.0, -1.0), // maps to model Y = +1.0!
                    rotation: Quat::IDENTITY,
                    scale: Vec3::ONE,
                },
                inverse_bind_matrix: Mat4::IDENTITY,
            }],
        };
        let mut poses = vec![BoneTransform {
            translation: Vec3::new(0.5, 0.4, -0.7), // drifted in both XZ and model Y
            rotation: Quat::IDENTITY,
            scale: Vec3::ONE,
        }];
        lock_root_bone_in_place(&skel, &mut poses, false, true);
        let model_pt = skel.root_transform.transform_point3(poses[0].translation);
        assert!(
            (model_pt.y - 1.0).abs() < 1e-4,
            "Model Y must stay locked to bind height 1.0, got {}",
            model_pt.y
        );
    }

    #[test]
    fn motion_warper_and_sync_group_converge_exact_target_and_phase() {
        let mut warper = MotionWarper::default();
        warper.set_target(MotionWarpTarget {
            target_pos: Vec3::new(0.0, 0.0, 3.2),
            target_yaw_rad: 1.2,
            warp_start_s: 0.1,
            warp_end_s: 0.5,
            warp_translation: true,
            warp_rotation: true,
        });
        let mut pos = Vec3::ZERO;
        let mut yaw = 0.0;
        let mut t = 0.0;
        for _ in 0..36 {
            let next_t = t + 1.0 / 60.0;
            let (dp, ny) = warper.evaluate_step(pos, yaw, Vec3::ZERO, t, next_t);
            pos += dp;
            yaw = ny;
            t = next_t;
        }
        assert!(pos.distance(Vec3::new(0.0, 0.0, 3.2)) < 0.02);
        assert!((yaw - 1.2).abs() < 0.02);

        // Root motion loop-wrap extraction
        let skel = Skeleton {
            name: "Simple".into(),
            root_transform: Mat4::IDENTITY,
            bones: vec![Bone {
                name: "Hips".into(),
                parent: None,
                local_bind_pose: BoneTransform::default(),
                inverse_bind_matrix: Mat4::IDENTITY,
            }],
        };
        let mut tracks = HashMap::new();
        tracks.insert(
            0,
            vec![
                Keyframe {
                    time: 0.0,
                    transform: BoneTransform {
                        translation: Vec3::ZERO,
                        ..Default::default()
                    },
                },
                Keyframe {
                    time: 1.0,
                    transform: BoneTransform {
                        translation: Vec3::new(0.0, 0.5, 2.0),
                        ..Default::default()
                    },
                },
            ],
        );
        let clip = AnimationClip {
            name: "Lunge".into(),
            duration: 1.0,
            looping: true,
            tracks,
            notifies: Vec::new(),
        };
        let rm = extract_clip_root_motion(
            &clip,
            &skel,
            0.9,
            0.1,
            1.0,
            Quat::IDENTITY,
            RootMotionMode::ExtractHorizontal,
        );
        assert!((rm.world_translation.z - 0.4).abs() < 1e-3);
        assert_eq!(rm.world_translation.y, 0.0);

        let mut sg = SyncGroup::default();
        let p = sg.advance(&[(1.0, 0.5), (0.5, 0.5)], 1.0, 0.375);
        assert!((p - 0.5).abs() < 1e-3);
    }
}
