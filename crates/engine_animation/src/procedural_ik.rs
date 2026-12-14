//! Hierarchical Quaternion IK & Procedural Adaptation (`engine_animation::procedural_ik`) — Mandate §5.
//!
//! Solves true local-space `Quat` joint rotations directly on any `Skeleton` + `&mut [BoneTransform]`
//! regardless of bone axis convention (`mixamorig:`, `mixamorig5:`, UE5 Mannequin, Quadruped/Creature):
//! - `solve_two_bone_ik_chain`: analytic Law-of-Cosines + hinge angle limits + pole vector -> exact parent,
//!   mid, and optional end-effector local `Quat` rotations.
//! - `FootPlacementIkSolver`: N-leg ground adaptation (2 legs for humanoids, 4+ legs for quadrupeds/creatures)
//!   with Pelvis lowering, Slope ankle alignment, and Stance Foot world X/Z anti-sliding lock.
//! - `apply_hand_ik`: precise world-space hand reaching (two-handed guitar neck, steering wheel 9 & 3 o'clock,
//!   door handles, weapons, ledges) with smooth weight & wrist orientation blending.
//! - `apply_aim_offset_and_look_at`: anatomical Spine/Neck/Head aim pitch/yaw & target tracking.

use crate::{BoneTransform, Skeleton};
use glam::{Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct TwoBoneChain {
    pub root_idx: usize,
    pub mid_idx: usize,
    pub end_idx: usize,
    pub min_bend_rad: f32,
    pub max_bend_rad: f32,
}

/// Evaluates world-space bone matrices given `actor_world = Mat4::from_scale_rotation_translation(scale, rot, pos)`.
#[inline]
pub fn compute_world_bone_matrices(
    skeleton: &Skeleton,
    poses: &[BoneTransform],
    actor_world: Mat4,
) -> Vec<Mat4> {
    let model_mats = skeleton.compute_global_bone_matrices(poses);
    model_mats.into_iter().map(|m| actor_world * m).collect()
}

/// Solves a Two-Bone IK chain directly into `poses[root_idx]`, `poses[mid_idx]`, and optionally `poses[end_idx]`
/// in **exact hierarchical quaternion space**, independent of bone local axis conventions!
/// Returns `(solved_mid_world, solved_end_world)`.
#[allow(clippy::too_many_arguments)]
pub fn solve_two_bone_ik_chain(
    skeleton: &Skeleton,
    poses: &mut [BoneTransform],
    actor_pos: Vec3,
    actor_rot: Quat,
    rig_scale: f32,
    chain: TwoBoneChain,
    world_target: Vec3,
    world_pole: Vec3,
    target_end_world_rot: Option<Quat>,
    weight: f32,
) -> (Vec3, Vec3) {
    let w = weight.clamp(0.0, 1.0);
    let actor_world =
        Mat4::from_scale_rotation_translation(Vec3::splat(rig_scale), actor_rot, actor_pos);
    let mut world_mats = compute_world_bone_matrices(skeleton, poses, actor_world);
    let n = skeleton.bones.len();
    if chain.root_idx >= n || chain.mid_idx >= n || chain.end_idx >= n {
        return (actor_pos, actor_pos);
    }

    let p_root = world_mats[chain.root_idx].transform_point3(Vec3::ZERO);
    let p_mid = world_mats[chain.mid_idx].transform_point3(Vec3::ZERO);
    let p_end = world_mats[chain.end_idx].transform_point3(Vec3::ZERO);
    if w <= 1e-4 {
        return (p_mid, p_end);
    }

    let l1 = p_root.distance(p_mid);
    let l2 = p_mid.distance(p_end);
    if !w.is_finite() || !world_target.is_finite() || !world_pole.is_finite()
        || !chain.min_bend_rad.is_finite() || !chain.max_bend_rad.is_finite()
        || !l1.is_finite() || !l2.is_finite() || l1 < 1e-4 || l2 < 1e-4
    {
        return (p_mid, p_end);
    }
    // Blend from the authored world orientation, before changing either parent.
    let original_end = extract_world_quat(world_mats[chain.end_idx]);

    // Enforce joint hinge angle limits [min_bend_rad, max_bend_rad] via reachable chord distance!
    let min_bend = chain.min_bend_rad.clamp(0.02, std::f32::consts::PI - 0.15);
    let max_bend = chain
        .max_bend_rad
        .clamp(min_bend + 0.05, std::f32::consts::PI - 0.02);
    // Interior knee/elbow angle = pi - bend_rad -> chord^2 = l1^2 + l2^2 + 2*l1*l2*cos(bend)
    let max_reach = (l1 * l1 + l2 * l2 + 2.0 * l1 * l2 * min_bend.cos())
        .max(1e-5)
        .sqrt()
        .min(l1 + l2 - 1e-4);
    let min_reach = (l1 * l1 + l2 * l2 + 2.0 * l1 * l2 * max_bend.cos())
        .max(1e-5)
        .sqrt()
        .max((l1 - l2).abs() + 1e-4);

    let to_target = world_target - p_root;
    let raw_dist = to_target.length();
    let clamped_dist = raw_dist.clamp(min_reach, max_reach.max(min_reach + 1e-4));
    let dir = if raw_dist > 1e-5 {
        to_target / raw_dist
    } else {
        (p_end - p_root).try_normalize().unwrap_or((p_mid - p_root) / l1)
    };

    let cos_a = ((l1 * l1 + clamped_dist * clamped_dist - l2 * l2) / (2.0 * l1 * clamped_dist))
        .clamp(-1.0, 1.0);
    let sin_a = (1.0 - cos_a * cos_a).max(0.0).sqrt();

    let pole_vec = world_pole - p_root;
    let mut bend_axis = pole_vec - dir * pole_vec.dot(dir);
    if bend_axis.length_squared() < 1e-6 {
        let cur_bend = (p_mid - p_root) - dir * (p_mid - p_root).dot(dir);
        bend_axis = if cur_bend.length_squared() > 1e-6 {
            cur_bend
        } else {
            dir.any_orthogonal_vector()
        };
    }
    let bend_dir = bend_axis.normalize_or_zero();

    let desired_mid = p_root + dir * (l1 * cos_a) + bend_dir * (l1 * sin_a);
    let desired_end = p_root + dir * clamped_dist;

    let orig_root_rot = poses[chain.root_idx].rotation;
    let orig_mid_rot = poses[chain.mid_idx].rotation;

    // 1. Solve full (weight = 1.0) Two-Bone IK so upper and mid joints stay strictly coplanar,
    //    then slerp BOTH joints symmetrically by `w`.
    let cur_upper_dir = (p_mid - p_root).normalize_or_zero();
    let new_upper_dir = (desired_mid - p_root).normalize_or_zero();
    if cur_upper_dir.length_squared() > 0.25 && new_upper_dir.length_squared() > 0.25 {
        let world_delta_root = Quat::from_rotation_arc(cur_upper_dir, new_upper_dir);
        let parent_world_rot = skeleton.bones[chain.root_idx]
            .parent
            .map(|pi| extract_world_quat(world_mats[pi]))
            .unwrap_or_else(|| extract_world_quat(actor_world * skeleton.root_transform));
        let cur_root_world_rot = extract_world_quat(world_mats[chain.root_idx]);
        let new_root_world_rot = (world_delta_root * cur_root_world_rot).normalize();
        poses[chain.root_idx].rotation =
            (parent_world_rot.inverse() * new_root_world_rot).normalize();
    }

    // Recompute world matrices after root update so mid joint rotates in the exact updated parent frame!
    world_mats = compute_world_bone_matrices(skeleton, poses, actor_world);
    let p_mid_after = world_mats[chain.mid_idx].transform_point3(Vec3::ZERO);
    let p_end_after = world_mats[chain.end_idx].transform_point3(Vec3::ZERO);

    // 2. Rotate mid bone (`Leg` / `ForeArm`) so `(p_end_after - p_mid_after)` aligns with `(desired_end - p_mid_after)`
    let cur_lower_dir = (p_end_after - p_mid_after).normalize_or_zero();
    let new_lower_dir = (desired_end - p_mid_after).normalize_or_zero();
    if cur_lower_dir.length_squared() > 0.25 && new_lower_dir.length_squared() > 0.25 {
        let world_delta_mid = Quat::from_rotation_arc(cur_lower_dir, new_lower_dir);
        let parent_mid_world_rot = skeleton.bones[chain.mid_idx]
            .parent
            .map(|pi| extract_world_quat(world_mats[pi]))
            .unwrap_or_else(|| extract_world_quat(actor_world * skeleton.root_transform));
        let cur_mid_world_rot = extract_world_quat(world_mats[chain.mid_idx]);
        let new_mid_world_rot = (world_delta_mid * cur_mid_world_rot).normalize();
        poses[chain.mid_idx].rotation =
            (parent_mid_world_rot.inverse() * new_mid_world_rot).normalize();
    }

    if w < 0.9999 {
        let full_root_rot = poses[chain.root_idx].rotation;
        let full_mid_rot = poses[chain.mid_idx].rotation;
        poses[chain.root_idx].rotation = orig_root_rot.slerp(full_root_rot, w).normalize();
        poses[chain.mid_idx].rotation = orig_mid_rot.slerp(full_mid_rot, w).normalize();
    }

    // 3. Optional end-effector world orientation (`Hand` grip rotation / `Foot` slope alignment)
    world_mats = compute_world_bone_matrices(skeleton, poses, actor_world);
    if let Some(target_rot) = target_end_world_rot.filter(|q| q.is_finite() && q.length_squared() > 1e-8) {
        let parent_end_world_rot = skeleton.bones[chain.end_idx]
            .parent
            .map(|pi| extract_world_quat(world_mats[pi]))
            .unwrap_or_else(|| extract_world_quat(actor_world * skeleton.root_transform));
        let blended_rot = original_end
            .slerp(target_rot.normalize(), w)
            .normalize();
        poses[chain.end_idx].rotation = (parent_end_world_rot.inverse() * blended_rot).normalize();
        world_mats = compute_world_bone_matrices(skeleton, poses, actor_world);
    }

    (
        world_mats[chain.mid_idx].transform_point3(Vec3::ZERO),
        world_mats[chain.end_idx].transform_point3(Vec3::ZERO),
    )
}

#[inline]
fn extract_world_quat(m: Mat4) -> Quat {
    let (_, r, _) = m.to_scale_rotation_translation();
    r.normalize()
}

// ============================================================================
// GROUND-ADAPTIVE FOOT IK + PELVIS LOWERING + SLOPE ALIGNMENT + STANCE LOCK
// ============================================================================

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct FootGroundContact {
    pub ground_y: f32,
    pub ground_normal: Vec3,
    pub stance_phase: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(default)]
pub struct FootIkProfile {
    pub stance_enter_clearance_m: f32,
    pub stance_exit_clearance_m: f32,
    pub max_lock_drift_m: f32,
    pub max_lock_yaw_deg: f32,
    pub release_duration_s: f32,
    pub pelvis_smooth_rate: f32,
    pub pelvis_max_speed_m_s: f32,
    pub pelvis_step_max_speed_m_s: f32,
    pub pelvis_max_accel_m_s2: f32,
    pub pelvis_hover_blend_rate: f32,
    pub ankle_smooth_rate: f32,
    pub max_ankle_slope_deg: f32,
    pub step_smoothing_enabled: bool,
    pub max_step_absorb_m: f32,
}

impl Default for FootIkProfile {
    fn default() -> Self {
        Self {
            stance_enter_clearance_m: 0.038,
            stance_exit_clearance_m: 0.055,
            max_lock_drift_m: 0.42,
            max_lock_yaw_deg: 55.0,
            release_duration_s: 0.105,
            pelvis_smooth_rate: 18.0,
            pelvis_max_speed_m_s: 0.84,
            pelvis_step_max_speed_m_s: 1.35,
            pelvis_max_accel_m_s2: 18.0,
            pelvis_hover_blend_rate: 18.0,
            ankle_smooth_rate: 18.0,
            max_ankle_slope_deg: 32.0,
            step_smoothing_enabled: true,
            max_step_absorb_m: 0.45,
        }
    }
}

#[inline]
fn exp_smooth_alpha(rate: f32, dt: f32) -> f32 {
    if dt <= 0.0 {
        return 0.0;
    }
    (1.0 - (-rate.max(0.01) * dt.clamp(0.0, 0.1)).exp()).clamp(0.0, 1.0)
}

#[inline]
fn smoothstep01(x: f32) -> f32 {
    let t = x.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LimbIkState {
    pub label: String,
    pub chain: TwoBoneChain,
    pub pole_local_dir: Vec3,
    pub smoothed_offset_y: f32,
    pub locked_world_xz: Option<[f32; 2]>,
    #[serde(default = "default_bind_ankle_h")]
    pub bind_ankle_height_m: f32,
    pub last_target_world: Vec3,
    pub last_pole_world: Vec3,
    #[serde(skip)]
    pub prev_solved_stance_xz: Option<[f32; 2]>,
    #[serde(skip)]
    pub release_remaining_s: f32,
    #[serde(skip)]
    pub release_total_s: f32,
    #[serde(skip)]
    pub release_speed_m_s: Option<f32>,
    #[serde(skip)]
    pub smoothed_slope_tilt: Quat,
    #[serde(skip)]
    pub locked_actor_yaw_rad: Option<f32>,
}

fn default_bind_ankle_h() -> f32 {
    0.15
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FootPlacementIkSolver {
    pub pelvis_idx: Option<usize>,
    pub legs: Vec<LimbIkState>,
    pub pelvis_offset_y: f32,
    pub max_pelvis_drop_m: f32,
    pub max_step_lift_m: f32,
    pub foot_sole_height_m: f32,
    pub enabled: bool,
    #[serde(default)]
    pub profile: FootIkProfile,
    #[serde(skip)]
    pub slip_samples: Vec<f32>,
    #[serde(skip)]
    pub last_actor_y: Option<f32>,
    #[serde(skip)]
    pub pelvis_velocity_y: f32,
    #[serde(skip)]
    pub smoothed_hover_drop_y: f32,
    #[serde(skip)]
    pub step_absorb_timer_s: f32,
    #[serde(skip)]
    pub landing_drop_m: f32,
    #[serde(skip)]
    pub landing_remaining_s: f32,
}

impl FootPlacementIkSolver {
    /// Auto-discovers humanoid legs (`LeftUpLeg -> LeftLeg -> LeftFoot`, `RightUpLeg -> RightLeg -> RightFoot`)
    /// on any Mixamo / UE5 / standard skeleton.
    pub fn from_humanoid_skeleton(skeleton: &Skeleton) -> Self {
        let pelvis_idx = crate::root_motion::find_pelvis_or_root_bone(skeleton);
        let bind_pose: Vec<BoneTransform> =
            skeleton.bones.iter().map(|b| b.local_bind_pose).collect();
        let bind_globals = skeleton.compute_global_bone_matrices(&bind_pose);
        let mut avg_ankle_h = 0.0f32;
        let mut legs = Vec::new();
        for (label, up, mid, foot) in [
            ("LeftLeg", "LeftUpLeg", "LeftLeg", "LeftFoot"),
            ("RightLeg", "RightUpLeg", "RightLeg", "RightFoot"),
        ] {
            if let (Some(r), Some(m), Some(e)) = (
                skeleton.find_socket_bone(up).or_else(|| {
                    skeleton.find_socket_bone(if label == "LeftLeg" {
                        "thigh_l"
                    } else {
                        "thigh_r"
                    })
                }),
                skeleton.find_socket_bone(mid).or_else(|| {
                    skeleton.find_socket_bone(if label == "LeftLeg" {
                        "calf_l"
                    } else {
                        "calf_r"
                    })
                }),
                skeleton.find_socket_bone(foot).or_else(|| {
                    skeleton.find_socket_bone(if label == "LeftLeg" {
                        "foot_l"
                    } else {
                        "foot_r"
                    })
                }),
            ) {
                let ankle_h = bind_globals[e].w_axis.y.abs().clamp(0.06, 0.28);
                avg_ankle_h += ankle_h;
                legs.push(LimbIkState {
                    label: label.into(),
                    chain: TwoBoneChain {
                        root_idx: r,
                        mid_idx: m,
                        end_idx: e,
                        min_bend_rad: 0.06,
                        max_bend_rad: 2.55,
                    },
                    pole_local_dir: Vec3::new(0.0, 0.15, 1.0), // Humanoid knees bend forward (+Z)
                    smoothed_offset_y: 0.0,
                    locked_world_xz: None,
                    bind_ankle_height_m: ankle_h,
                    last_target_world: Vec3::ZERO,
                    last_pole_world: Vec3::ZERO,
                    prev_solved_stance_xz: None,
                    release_remaining_s: 0.0,
                    release_total_s: 0.0,
                    release_speed_m_s: None,
                    smoothed_slope_tilt: Quat::IDENTITY,
                    locked_actor_yaw_rad: None,
                });
            }
        }
        let foot_sole_height_m = if !legs.is_empty() {
            avg_ankle_h / legs.len() as f32
        } else {
            0.14
        };
        Self {
            pelvis_idx,
            legs,
            pelvis_offset_y: 0.0,
            max_pelvis_drop_m: 0.42,
            max_step_lift_m: 0.45,
            foot_sole_height_m,
            enabled: true,
            profile: FootIkProfile::default(),
            slip_samples: Vec::with_capacity(256),
            last_actor_y: None,
            pelvis_velocity_y: 0.0,
            smoothed_hover_drop_y: 0.0,
            step_absorb_timer_s: 0.0,
            landing_drop_m: 0.0,
            landing_remaining_s: 0.0,
        }
    }

    /// Rebuilds a fresh `FootPlacementIkSolver` for `skeleton` and optionally calibrates
    /// per-leg sole heights from the character mesh's bind-pose minimum Y (`mesh_min_y`).
    pub fn rebind_for_rig(skeleton: &Skeleton, mesh_min_y: Option<f32>) -> Self {
        let mut solver = Self::from_humanoid_skeleton(skeleton);
        if let Some(min_y) = mesh_min_y {
            solver.calibrate_sole_heights_from_mesh_min_y(skeleton, min_y);
        }
        solver
    }

    /// Resets all transient runtime solver state (pelvis offset, velocity, foot locks,
    /// release timers, landing compression, and slip samples) for clean spawn / respawn / PIE entry.
    pub fn reset_runtime_state(&mut self) {
        self.pelvis_offset_y = 0.0;
        self.pelvis_velocity_y = 0.0;
        self.smoothed_hover_drop_y = 0.0;
        self.last_actor_y = None;
        self.step_absorb_timer_s = 0.0;
        self.landing_drop_m = 0.0;
        self.landing_remaining_s = 0.0;
        self.slip_samples.clear();
        for leg in &mut self.legs {
            leg.smoothed_offset_y = 0.0;
            leg.locked_world_xz = None;
            leg.locked_actor_yaw_rad = None;
            leg.prev_solved_stance_xz = None;
            leg.release_remaining_s = 0.0;
            leg.release_total_s = 0.0;
            leg.release_speed_m_s = None;
            leg.smoothed_slope_tilt = Quat::IDENTITY;
            leg.last_target_world = Vec3::ZERO;
            leg.last_pole_world = Vec3::ZERO;
        }
    }

    /// Calibrates per-leg `bind_ankle_height_m` using the character mesh's actual bind-pose lowest Y
    /// so characters with different proportions or non-zero mesh origins never float or sink.
    pub fn calibrate_sole_heights_from_mesh_min_y(&mut self, skeleton: &Skeleton, mesh_min_y: f32) {
        if !mesh_min_y.is_finite() {
            return;
        }
        let bind_pose: Vec<BoneTransform> =
            skeleton.bones.iter().map(|b| b.local_bind_pose).collect();
        let bind_globals = skeleton.compute_global_bone_matrices(&bind_pose);
        let mut avg = 0.0f32;
        for leg in &mut self.legs {
            if let Some(m) = bind_globals.get(leg.chain.end_idx) {
                let h = (m.w_axis.y - mesh_min_y).clamp(0.04, 0.28);
                leg.bind_ankle_height_m = h;
                avg += h;
            }
        }
        if !self.legs.is_empty() {
            self.foot_sole_height_m = avg / self.legs.len() as f32;
        }
    }

    /// Returns the world XZ coordinate where ground height should be raycast for `leg_idx`:
    /// uses the locked stance anchor when planted so slopes/steps sample true ground under the planted foot.
    #[inline]
    pub fn ground_query_xz(&self, leg_idx: usize, anim_foot_world: Vec3) -> [f32; 2] {
        self.legs
            .get(leg_idx)
            .and_then(|l| l.locked_world_xz)
            .unwrap_or([anim_foot_world.x, anim_foot_world.z])
    }

    /// Triggers natural knee/pelvis impact absorption on physical landing without ankle teleportation.
    pub fn trigger_landing_compression(&mut self, impact_speed_m_s: f32, max_compress_m: f32) {
        let imp = impact_speed_m_s.abs();
        if !imp.is_finite() || imp < 1.5 {
            return;
        }
        let target_compress = ((imp / 10.0).clamp(0.15, 1.0) * max_compress_m.clamp(0.02, 0.20))
            .min(self.max_pelvis_drop_m);
        // A short-lived target lets the existing acceleration-limited solver
        // absorb impact and recover without a velocity discontinuity.
        self.landing_drop_m = target_compress;
        self.landing_remaining_s = 0.20;
        self.step_absorb_timer_s = self.step_absorb_timer_s.max(0.22);
    }

    /// Shifts all active world-space foot anchors by a moving platform's horizontal frame displacement
    /// so locked feet stay planted relative to the platform surface (zero platform dragging).
    pub fn advance_platform_anchors(&mut self, platform_delta_xz: glam::Vec2) {
        if !platform_delta_xz.is_finite() || platform_delta_xz.length_squared() <= 1e-10 {
            return;
        }
        for leg in &mut self.legs {
            if let Some(ref mut anchor) = leg.locked_world_xz {
                anchor[0] += platform_delta_xz.x;
                anchor[1] += platform_delta_xz.y;
            }
            if let Some(ref mut prev) = leg.prev_solved_stance_xz {
                prev[0] += platform_delta_xz.x;
                prev[1] += platform_delta_xz.y;
            }
            leg.last_target_world.x += platform_delta_xz.x;
            leg.last_target_world.z += platform_delta_xz.y;
        }
    }

    /// Reusable stance-phase contact detector using clearance hysteresis, hover normalization,
    /// and trailing-leg reach gating. `ground_samples` provides `(ground_y, ground_normal)` per leg.
    #[allow(clippy::too_many_arguments)]
    pub fn detect_stance_contacts(
        &mut self,
        skeleton: &Skeleton,
        poses: &[BoneTransform],
        actor_pos: Vec3,
        actor_rot: Quat,
        rig_scale: f32,
        horizontal_speed_m_s: f32,
        travel_dir_xz: Vec3,
        ground_samples: &[(f32, Vec3)],
    ) -> Vec<FootGroundContact> {
        let actor_world =
            Mat4::from_scale_rotation_translation(Vec3::splat(rig_scale), actor_rot, actor_pos);
        let wm = compute_world_bone_matrices(skeleton, poses, actor_world);
        let mut raw_clearances = Vec::with_capacity(self.legs.len());
        let mut min_clearance = f32::INFINITY;
        for (li, leg) in self.legs.iter().enumerate() {
            let (gy, gn) = ground_samples
                .get(li)
                .copied()
                .unwrap_or((actor_pos.y, Vec3::Y));
            let f_world = wm[leg.chain.end_idx].transform_point3(Vec3::ZERO);
            let sole_h = leg.bind_ankle_height_m * rig_scale;
            let clearance = f_world.y - (gy + sole_h);
            if clearance.is_finite() {
                min_clearance = min_clearance.min(clearance);
            }
            raw_clearances.push((gy, gn, clearance));
        }

        let hover_base = if horizontal_speed_m_s < 2.8
            && min_clearance.is_finite()
            && min_clearance > 0.0
            && min_clearance < 0.14
        {
            let taper = (1.0 - ((min_clearance - 0.08).max(0.0) / 0.06)).clamp(0.0, 1.0);
            min_clearance * taper
        } else {
            0.0
        };

        let enter_c = self.profile.stance_enter_clearance_m;
        let exit_c = self.profile.stance_exit_clearance_m;
        let travel = Vec3::new(travel_dir_xz.x, 0.0, travel_dir_xz.z).normalize_or_zero();
        let pelvis_off = self.pelvis_offset_y;

        let mut contacts = Vec::with_capacity(self.legs.len());
        for (leg, (gy, gn, clearance)) in self.legs.iter_mut().zip(raw_clearances) {
            leg.release_speed_m_s = Some((horizontal_speed_m_s * 2.4).max(3.9));
            let rel_clearance = clearance - hover_base;
            let mut stance = rel_clearance
                < if leg.locked_world_xz.is_some() {
                    exit_c
                } else {
                    enter_c
                };
            if stance && horizontal_speed_m_s > 0.3 {
                let hip = wm[leg.chain.root_idx].w_axis.truncate();
                let knee = wm[leg.chain.mid_idx].w_axis.truncate();
                let ankle = wm[leg.chain.end_idx].w_axis.truncate();
                let reach = (hip.distance(knee) + knee.distance(ankle)) * 0.985;
                let anchor = leg.locked_world_xz.unwrap_or([ankle.x, ankle.z]);
                let target = Vec3::new(
                    anchor[0],
                    gy + leg.bind_ankle_height_m * rig_scale,
                    anchor[1],
                );
                let offset = target - (hip + Vec3::Y * pelvis_off);
                if offset.length() > reach {
                    stance = false;
                } else if travel.length_squared() > 0.25 && offset.dot(travel) < -0.08 {
                    stance = leg.locked_world_xz.is_some();
                }
                let drift = (target - ankle).with_y(0.0);
                // A sprint can advance more than 20 cm per tick at 30 Hz.
                // Keep a reachable support through compression up to the normal lock limit.
                let drift_limit = if self.landing_remaining_s > 0.0 {
                    self.profile.max_lock_drift_m
                } else {
                    0.20
                };
                stance &= drift.length() <= drift_limit && leg.release_remaining_s <= 0.0;
            }
            contacts.push(FootGroundContact {
                ground_y: gy,
                ground_normal: gn,
                stance_phase: stance,
            });
        }
        contacts
    }

    /// Returns the live P95 stance-phase foot slip (in meters) across recent frames.
    pub fn p95_foot_slip_m(&self) -> f32 {
        self.foot_sliding_stats().p95_m
    }

    /// Computes full statistical breakdown (mean, median, P95, P99, max, sample count) of stance-phase foot slip.
    pub fn foot_sliding_stats(&self) -> FootSlidingStats {
        if self.slip_samples.is_empty() {
            return FootSlidingStats::default();
        }
        let mut sorted = self.slip_samples.clone();
        sorted.sort_by(|a, b| a.total_cmp(b));
        let n = sorted.len();
        let sum: f32 = sorted.iter().sum();
        let pct = |p: f32| sorted[((n as f32 * p) as usize).min(n - 1)];
        FootSlidingStats {
            mean_m: sum / n as f32,
            median_m: pct(0.50),
            p95_m: pct(0.95),
            p99_m: pct(0.99),
            max_m: sorted[n - 1],
            sample_count: n,
        }
    }

    /// Applies Pelvis height adjustment, Stance Foot anti-slide X/Z lock, Two-Bone Knee IK,
    /// and Slope Ankle normal tilt across all configured legs (2 for humanoid, 4+ for quadruped!).
    #[allow(clippy::too_many_arguments)]
    pub fn solve_onto_poses(
        &mut self,
        skeleton: &Skeleton,
        poses: &mut [BoneTransform],
        actor_pos: Vec3,
        actor_rot: Quat,
        rig_scale: f32,
        grounded: bool,
        contacts: &[FootGroundContact],
        ik_weight: f32,
        dt: f32,
    ) {
        let dt_clamped = dt.clamp(1e-4, 0.1);
        let decay_alpha = exp_smooth_alpha(12.0, dt_clamped);
        if !grounded || !self.enabled || ik_weight <= 1e-3 || !ik_weight.is_finite() {
            self.last_actor_y = None;
            self.landing_remaining_s = 0.0;
            self.step_absorb_timer_s = 0.0;
            self.smoothed_hover_drop_y += (0.0 - self.smoothed_hover_drop_y) * decay_alpha;
            let max_spd = (self.profile.pelvis_max_speed_m_s * 0.55).max(0.15);
            let desired_vel = ((0.0 - self.pelvis_offset_y) * (self.profile.pelvis_smooth_rate * 0.5).max(4.0))
                .clamp(-max_spd, max_spd);
            let max_dv = self.profile.pelvis_max_accel_m_s2.max(1.0) * dt_clamped;
            self.pelvis_velocity_y += (desired_vel - self.pelvis_velocity_y).clamp(-max_dv, max_dv);
            self.pelvis_offset_y += self.pelvis_velocity_y * dt_clamped;
            if self.pelvis_offset_y.abs() <= 1e-4 && self.pelvis_velocity_y.abs() <= 1e-3 {
                self.pelvis_offset_y = 0.0;
                self.pelvis_velocity_y = 0.0;
            }
            if self.pelvis_offset_y.abs() > 1e-4 {
                if let Some(p_idx) = self.pelvis_idx.filter(|&i| i < poses.len()) {
                    let actor_world = Mat4::from_scale_rotation_translation(
                        Vec3::splat(rig_scale),
                        actor_rot,
                        actor_pos,
                    );
                    apply_world_translation_offset_to_bone(
                        skeleton,
                        poses,
                        actor_world,
                        p_idx,
                        Vec3::Y * self.pelvis_offset_y,
                    );
                }
            }
            for leg in &mut self.legs {
                leg.smoothed_offset_y += (0.0 - leg.smoothed_offset_y) * decay_alpha;
                leg.locked_world_xz = None;
                leg.locked_actor_yaw_rad = None;
                leg.prev_solved_stance_xz = None;
                leg.release_remaining_s = 0.0;
                leg.release_total_s = 0.0;
                leg.smoothed_slope_tilt = leg
                    .smoothed_slope_tilt
                    .slerp(Quat::IDENTITY, decay_alpha)
                    .normalize();
            }
            return;
        }

        // Step-up / step-down pelvis continuity: absorb instantaneous actor Y step jumps
        // into `pelvis_offset_y` so world pelvis height eases smoothly instead of popping.
        if self.step_absorb_timer_s > 0.0 {
            self.step_absorb_timer_s = (self.step_absorb_timer_s - dt_clamped).max(0.0);
        }
        if self.profile.step_smoothing_enabled {
            if let Some(prev_y) = self.last_actor_y {
                let dy = actor_pos.y - prev_y;
                if dy.is_finite() && dy.abs() > 0.025 && dy.abs() <= self.profile.max_step_absorb_m {
                    self.pelvis_offset_y = (self.pelvis_offset_y - dy)
                        .clamp(-self.max_pelvis_drop_m, self.max_step_lift_m);
                    self.step_absorb_timer_s = 0.35;
                }
            }
        }
        self.last_actor_y = Some(actor_pos.y);

        let actor_world =
            Mat4::from_scale_rotation_translation(Vec3::splat(rig_scale), actor_rot, actor_pos);
        let world_mats = compute_world_bone_matrices(skeleton, poses, actor_world);

        // 1. Measure per-foot vertical delta against real ground height and compute lowest pelvis drop
        //    plus reach-guaranteed pelvis drop for slopes/steps so planted legs never over-extend.
        let mut lowest_delta = 0.0_f32;
        let mut reach_drop_needed = 0.0_f32;
        let mut support_ceiling = f32::INFINITY;
        let mut min_foot_float = f32::INFINITY;
        let mut anim_foot_positions = Vec::with_capacity(self.legs.len());
        let leg_smooth_alpha = exp_smooth_alpha(18.0, dt);
        for (li, leg) in self.legs.iter_mut().enumerate() {
            let anim_foot = world_mats[leg.chain.end_idx].transform_point3(Vec3::ZERO);
            anim_foot_positions.push(anim_foot);
            let Some(c) = contacts.get(li) else {
                leg.locked_world_xz = None;
                leg.prev_solved_stance_xz = None;
                leg.release_remaining_s = 0.0;
                leg.release_total_s = 0.0;
                leg.smoothed_offset_y = 0.0;
                continue;
            };
            let leg_sole_h = leg.bind_ankle_height_m * rig_scale;
            // Measure animation float in actor space (`actor_pos.y + leg_sole_h`), NOT relative to
            // `c.ground_y`, because `delta_y = c.ground_y - actor_pos.y` already captures the
            // terrain/capsule offset. Adding both caused a 2x pelvis double-drop when hovering/creeping.
            let foot_float = anim_foot.y - (actor_pos.y + leg_sole_h);
            if foot_float.is_finite() {
                min_foot_float = min_foot_float.min(foot_float);
            }
            let delta_y =
                (c.ground_y - actor_pos.y).clamp(-self.max_pelvis_drop_m, self.max_step_lift_m);
            leg.smoothed_offset_y += (delta_y - leg.smoothed_offset_y) * leg_smooth_alpha;
            lowest_delta = lowest_delta.min(leg.smoothed_offset_y);

            // Reach check for planted feet (slopes/steps/wide strides): compute pelvis drop
            // needed so planted legs never over-extend or drag their locked anchor.
            if c.stance_phase {
                let p_hip = world_mats[leg.chain.root_idx].transform_point3(Vec3::ZERO);
                let p_mid = world_mats[leg.chain.mid_idx].transform_point3(Vec3::ZERO);
                let l1 = p_hip.distance(p_mid);
                let l2 = p_mid.distance(anim_foot);
                let safe_reach = (l1 + l2) * 0.992;
                let anchor_xz = leg
                    .locked_world_xz
                    .unwrap_or([anim_foot.x, anim_foot.z]);
                let target_pt = Vec3::new(anchor_xz[0], c.ground_y + leg_sole_h, anchor_xz[1]);
                // A fixed anchor also limits how fast the pelvis can recover
                // from a crouch. Filtering the target alone lags behind rising hips.
                if leg.locked_world_xz.is_some() {
                    let horizontal_sq = (p_hip - target_pt).with_y(0.0).length_squared();
                    let reach_sq = l1 * l1 + l2 * l2 + 2.0 * l1 * l2 * leg.chain.min_bend_rad.cos();
                    let height = (reach_sq - horizontal_sq).max(0.0).sqrt();
                    support_ceiling = support_ceiling.min(target_pt.y + height - p_hip.y);
                }
                if p_hip.distance(target_pt) > safe_reach {
                    let horiz_sq = (target_pt.x - p_hip.x).powi(2) + (target_pt.z - p_hip.z).powi(2);
                    let max_vert = (safe_reach * safe_reach - horiz_sq).max(0.0).sqrt();
                    let cur_vert = p_hip.y - target_pt.y;
                    if cur_vert > max_vert {
                        reach_drop_needed = reach_drop_needed.min(-(cur_vert - max_vert));
                    }
                }
            }
        }

        // 2. Smoothly adjust pelvis in world Y with continuous hover filtering and rate/accel limiting
        //    (eliminates single-frame pops on stance/swing switches, reach clamps, and step-ups):
        let any_stance = contacts.iter().any(|c| c.stance_phase);
        let raw_hover_drop = if any_stance
            && min_foot_float.is_finite()
            && min_foot_float > 0.002
            && min_foot_float < 0.22
        {
            let ramp = (1.0 - ((min_foot_float - 0.14).max(0.0) / 0.08)).clamp(0.0, 1.0);
            -min_foot_float * ramp
        } else if min_foot_float.is_finite() && min_foot_float < -0.015 && min_foot_float > -0.18 {
            (-min_foot_float - 0.015).min(0.06)
        } else {
            0.0
        };
        if any_stance {
            let hover_alpha = exp_smooth_alpha(28.0, dt_clamped);
            self.smoothed_hover_drop_y += (raw_hover_drop - self.smoothed_hover_drop_y) * hover_alpha;
        } else {
            let hover_alpha = exp_smooth_alpha(8.0, dt_clamped);
            self.smoothed_hover_drop_y += (0.0 - self.smoothed_hover_drop_y) * hover_alpha;
        }

        let mut combined_drop = (lowest_delta + self.smoothed_hover_drop_y).min(reach_drop_needed);
        if self.landing_remaining_s > 0.0 {
            // Share the drop with ground adaptation instead of adding it twice.
            let weight = smoothstep01((self.landing_remaining_s / 0.13).min(1.0));
            combined_drop = combined_drop.min(-self.landing_drop_m * weight);
            self.landing_remaining_s = (self.landing_remaining_s - dt_clamped).max(0.0);
        }
        let target_pelvis =
            combined_drop.clamp(-self.max_pelvis_drop_m, 0.06) * ik_weight;
        let max_spd = if self.step_absorb_timer_s > 0.0 || reach_drop_needed < self.pelvis_offset_y - 0.004 {
            self.profile.pelvis_step_max_speed_m_s.max(0.25)
        } else {
            self.profile.pelvis_max_speed_m_s.max(0.15)
        };
        let desired_vel = ((target_pelvis - self.pelvis_offset_y) * self.profile.pelvis_smooth_rate)
            .clamp(-max_spd, max_spd);
        let max_dv = self.profile.pelvis_max_accel_m_s2.max(1.0) * dt_clamped;
        self.pelvis_velocity_y += (desired_vel - self.pelvis_velocity_y).clamp(-max_dv, max_dv);
        if ik_weight >= 0.8 && support_ceiling.is_finite() {
            // Contact is a unilateral constraint on the filtered velocity.
            // Retain the speed budget even if the target is out of reach.
            let limit = (support_ceiling - self.pelvis_offset_y) / dt_clamped;
            self.pelvis_velocity_y = self.pelvis_velocity_y.min(limit.max(-max_spd));
        }
        self.pelvis_offset_y = (self.pelvis_offset_y + self.pelvis_velocity_y * dt_clamped)
            .clamp(-self.max_pelvis_drop_m, self.max_step_lift_m);
        if let Some(p_idx) = self.pelvis_idx.filter(|&i| i < poses.len()) {
            if self.pelvis_offset_y.abs() > 1e-4 {
                apply_world_translation_offset_to_bone(
                    skeleton,
                    poses,
                    actor_world,
                    p_idx,
                    Vec3::Y * self.pelvis_offset_y,
                );
            }
        }

        // 3. Solve each leg's Two-Bone IK + Stance Lock + Progressive Release + Smooth Ground Normal Ankle Alignment
        let refreshed_mats = compute_world_bone_matrices(skeleton, poses, actor_world);
        let pelvis_fwd_xz = self
            .pelvis_idx
            .filter(|&pi| pi < refreshed_mats.len())
            .map(|pi| {
                let f = extract_world_quat(refreshed_mats[pi]) * Vec3::Z;
                Vec3::new(f.x, 0.0, f.z).normalize_or_zero()
            })
            .filter(|v| v.length_squared() > 0.25)
            .unwrap_or_else(|| {
                let f = actor_rot * Vec3::Z;
                Vec3::new(f.x, 0.0, f.z).normalize_or_zero()
            });
        let ankle_alpha = exp_smooth_alpha(self.profile.ankle_smooth_rate, dt);
        let max_slope_rad = self.profile.max_ankle_slope_deg.clamp(5.0, 55.0).to_radians();
        let max_drift = self.profile.max_lock_drift_m.clamp(0.18, 0.65);
        let max_yaw_rad = self.profile.max_lock_yaw_deg.clamp(15.0, 135.0).to_radians();
        let (actor_yaw_rad, _, _) = actor_rot.to_euler(glam::EulerRot::YXZ);
        let release_dur = self.profile.release_duration_s.clamp(0.04, 0.30);
        for (li, leg) in self.legs.iter_mut().enumerate() {
            let Some(c) = contacts.get(li) else { continue };
            let anim_foot = refreshed_mats[leg.chain.end_idx].transform_point3(Vec3::ZERO);
            let anim_hip = refreshed_mats[leg.chain.root_idx].transform_point3(Vec3::ZERO);

            // Release before the stride exceeds reach or when character turns past safe hip torsion.
            let animated = glam::Vec2::new(anim_foot.x, anim_foot.z);
            let held = leg.locked_world_xz.map(glam::Vec2::from_array);
            let yaw_exceeded = leg.locked_actor_yaw_rad.is_some_and(|lock_yaw| {
                let mut dy = (actor_yaw_rad - lock_yaw) % std::f32::consts::TAU;
                if dy > std::f32::consts::PI {
                    dy -= std::f32::consts::TAU;
                }
                if dy < -std::f32::consts::PI {
                    dy += std::f32::consts::TAU;
                }
                dy.abs() > max_yaw_rad
            });
            if let Some(anchor) = held {
                let error = anchor.distance(animated);
                if error > 1.8 {
                    leg.prev_solved_stance_xz = None;
                    leg.locked_world_xz = None;
                    leg.locked_actor_yaw_rad = None;
                    leg.release_remaining_s = 0.0;
                    leg.release_total_s = 0.0;
                } else if !c.stance_phase || error > max_drift || yaw_exceeded {
                    leg.release_remaining_s = release_dur;
                    leg.release_total_s = release_dur;
                    leg.locked_world_xz = None;
                    leg.locked_actor_yaw_rad = None;
                }
            }
            let releasing = leg.release_remaining_s > 0.0;
            let planted = c.stance_phase && !releasing;
            let mut release_blend_w = 1.0_f32;
            let horizontal = if releasing {
                let last = glam::Vec2::new(leg.last_target_world.x, leg.last_target_world.z);
                let alpha = (dt / leg.release_remaining_s.max(1e-4)).clamp(0.0, 1.0);
                leg.release_remaining_s = (leg.release_remaining_s - dt).max(0.0);
                let rem_ratio = (leg.release_remaining_s / leg.release_total_s.max(1e-4)).clamp(0.0, 1.0);
                release_blend_w = smoothstep01(rem_ratio);
                // Keep support through yaw release without reacquiring a lock.
                // A new contact during release starts at the animated foot.
                let requested = if c.stance_phase {
                    leg.prev_solved_stance_xz.map(glam::Vec2::from_array).unwrap_or(animated)
                } else {
                    last.lerp(animated, alpha)
                };
                if let Some(speed) = leg.release_speed_m_s {
                    let step = (speed * dt).max(0.0);
                    let delta = requested - last;
                    if delta.length() > step && delta.length() < 1.8 {
                        last + delta.normalize_or_zero() * step
                    } else {
                        requested
                    }
                } else {
                    requested
                }
            } else if planted {
                if leg.locked_world_xz.is_none() {
                    leg.locked_actor_yaw_rad = Some(actor_yaw_rad);
                }
                // On first plant choose the closest reachable point on the ground
                // disk, before fixing XZ. Never drag an existing anchor with the hip.
                let anchor = leg.locked_world_xz.get_or_insert_with(|| {
                    let knee = refreshed_mats[leg.chain.mid_idx].w_axis.truncate();
                    let a = anim_hip.distance(knee);
                    let b = knee.distance(anim_foot);
                    let reach_sq = a * a + b * b + 2.0 * a * b * leg.chain.min_bend_rad.cos();
                    let goal_xz = leg.prev_solved_stance_xz.unwrap_or(animated.to_array());
                    let plane = anim_foot.with_y(c.ground_y + leg.bind_ankle_height_m * rig_scale);
                    let normal = c.ground_normal.try_normalize().unwrap_or(Vec3::Y);
                    let height = (anim_hip - plane).dot(normal);
                    let center = anim_hip - normal * height;
                    let delta = Vec3::new(goal_xz[0] - plane.x, 0.0, goal_xz[1] - plane.z);
                    let goal = plane + delta.with_y(-delta.dot(normal) / normal.y.max(0.1));
                    let radius = (reach_sq - height * height).max(0.0).sqrt();
                    let point = center + (goal - center).clamp_length_max(radius);
                    [point.x, point.z]
                });
                glam::Vec2::from_array(*anchor)
            } else {
                leg.locked_actor_yaw_rad = None;
                animated
            };
            let (tx, tz) = (horizontal.x, horizontal.y);

            // Preserve natural animated foot lift during swing phase relative to this leg's bind ankle height,
            // strictly preventing any floor penetration during both stance and swing.
            let leg_sole_h = leg.bind_ankle_height_m * rig_scale;
            let signed_clearance =
                anim_foot_positions[li].y + self.pelvis_offset_y - c.ground_y - leg_sole_h;
            let raw_clearance = signed_clearance.max(0.0);
            let anim_clearance = if c.stance_phase {
                0.0
            } else if releasing {
                raw_clearance * (1.0 - release_blend_w)
            } else {
                raw_clearance
            };
            // Ground samples are taken at the anchor (or animated foot).
            // Re-evaluate the local tangent plane when acquisition or release shifts XZ.
            let query = held.unwrap_or(animated);
            let n = c.ground_normal;
            let slope_delta = if n.y > 0.1 {
                -(n.x * (tx - query.x) + n.z * (tz - query.y)) / n.y
            } else { 0.0 };
            let target_y = c.ground_y + slope_delta + leg_sole_h + anim_clearance;
            let target_world = Vec3::new(tx, target_y, tz);
            let actor_pole = (actor_rot * leg.pole_local_dir).normalize_or_zero();
            let pelvis_pole = (pelvis_fwd_xz + Vec3::Y * leg.pole_local_dir.y).normalize_or_zero();
            let blended_pole = actor_pole.lerp(pelvis_pole, 0.55).normalize_or_zero();
            let pole_world = anim_hip.lerp(target_world, 0.5) + blended_pole * 0.65;

            // Smooth, anatomically clamped ground-normal ankle alignment (zero snap on stance entry/exit).
            let gn = c.ground_normal.normalize_or_zero();
            let desired_slope_tilt = if planted && gn.y > 0.1 && gn.y < 0.9995 {
                let raw_tilt = Quat::from_rotation_arc(Vec3::Y, gn);
                let (axis, angle) = shortest_axis_angle(raw_tilt);
                if axis.is_finite() && angle.is_finite() && angle > 1e-4 {
                    Quat::from_axis_angle(axis, angle.min(max_slope_rad)).normalize()
                } else {
                    Quat::IDENTITY
                }
            } else {
                Quat::IDENTITY
            };
            if !leg.smoothed_slope_tilt.is_finite() || leg.smoothed_slope_tilt.length_squared() < 1e-6 {
                leg.smoothed_slope_tilt = Quat::IDENTITY;
            }
            leg.smoothed_slope_tilt = leg
                .smoothed_slope_tilt
                .slerp(desired_slope_tilt, ankle_alpha)
                .normalize();

            let target_foot_rot = if planted || releasing {
                let cur_foot_rot = extract_world_quat(refreshed_mats[leg.chain.end_idx]);
                Some((leg.smoothed_slope_tilt * cur_foot_rot).normalize())
            } else {
                None
            };

            // Full IK during stance, smooth progressive weight decay during release (zero pop!),
            // and strict anti-penetration floor clamp during swing whenever clearance < 0.
            let full_w = (ik_weight * 1.25).clamp(0.0, 1.0);
            let leg_weight = if c.stance_phase {
                full_w
            } else if releasing {
                let base_rel = full_w * release_blend_w;
                if signed_clearance < 0.0 {
                    base_rel.max(full_w)
                } else {
                    base_rel
                }
            } else if signed_clearance < 0.0 {
                full_w
            } else {
                0.0
            };
            leg.last_target_world = target_world;
            leg.last_pole_world = pole_world;
            let (_, solved_end) = solve_two_bone_ik_chain(
                skeleton,
                poses,
                actor_pos,
                actor_rot,
                rig_scale,
                leg.chain,
                target_world,
                pole_world,
                target_foot_rot,
                leg_weight,
            );
            if c.stance_phase {
                let cur_xz = [solved_end.x, solved_end.z];
                if let Some(prev_xz) = leg.prev_solved_stance_xz {
                    let slip = glam::Vec2::new(cur_xz[0] - prev_xz[0], cur_xz[1] - prev_xz[1]).length();
                    if slip.is_finite() {
                        if self.slip_samples.len() >= 256 {
                            self.slip_samples.remove(0);
                        }
                        self.slip_samples.push(slip);
                    }
                }
                leg.prev_solved_stance_xz = Some(cur_xz);
            } else {
                leg.prev_solved_stance_xz = None;
            }
        }
    }
}

pub fn apply_world_translation_offset_to_bone(
    skeleton: &Skeleton,
    poses: &mut [BoneTransform],
    actor_world: Mat4,
    bone_idx: usize,
    world_offset: Vec3,
) {
    let mut chain = Vec::new();
    let mut p = skeleton.bones[bone_idx].parent;
    while let Some(pi) = p {
        chain.push(pi);
        p = skeleton.bones[pi].parent;
    }
    let mut parent_world = actor_world * skeleton.root_transform;
    for &pi in chain.iter().rev() {
        parent_world *= poses[pi].to_mat4();
    }
    let cur_world = parent_world.transform_point3(poses[bone_idx].translation);
    let desired_world = cur_world + world_offset;
    poses[bone_idx].translation = parent_world.inverse().transform_point3(desired_world);
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct FootSlidingStats {
    pub mean_m: f32,
    pub median_m: f32,
    pub p95_m: f32,
    pub p99_m: f32,
    pub max_m: f32,
    pub sample_count: usize,
}

/// Soft anatomical joint limit specification (`WS19`): progressive `tanh` compression inside
/// `[max_swing_rad - soft_zone_rad, max_swing_rad]` prevents hard snapping and impossible poses.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct JointLimitSpec {
    pub max_swing_rad: f32,
    pub soft_zone_rad: f32,
}

pub fn soft_clamp_rotation(bind_rot: Quat, pose_rot: Quat, limit: JointLimitSpec) -> (Quat, bool) {
    let delta = (bind_rot.inverse() * pose_rot).normalize();
    let (axis, angle) = shortest_axis_angle(delta);
    if !axis.is_finite() || !angle.is_finite() {
        return (bind_rot, true);
    }
    let hard_start = (limit.max_swing_rad - limit.soft_zone_rad).max(0.05);
    if angle <= hard_start {
        return (pose_rot, false);
    }
    let excess = angle - hard_start;
    let soft = limit.soft_zone_rad.max(0.05);
    let compressed = hard_start + soft * (excess / soft).tanh();
    let clamped = (bind_rot * Quat::from_axis_angle(axis, compressed)).normalize();
    (clamped, true)
}

// Matrix decomposition can switch between q and -q on consecutive frames.
// Applying a limit to the long arc would undo IK even for a small joint bend.
fn shortest_axis_angle(q: Quat) -> (Vec3, f32) {
    (if q.w < 0.0 { -q } else { q }).to_axis_angle()
}

#[test]
fn joint_limits_are_invariant_to_quaternion_sign() {
    let bind = Quat::from_rotation_y(1.2);
    for angle in [0.0, 0.3, 1.4, 2.8] {
        let q = bind * Quat::from_rotation_x(angle);
        let solve = |rot| soft_clamp_rotation(bind, rot, JointLimitSpec {
            max_swing_rad: 2.7,
            soft_zone_rad: 0.35,
        });
        let (a, limited) = solve(q);
        let (b, flipped_limited) = solve(-q);
        assert_eq!(limited, flipped_limited);
        assert!(a.dot(b).abs() > 0.99999);
        assert_eq!(limited, angle > 2.35);
    }
}

/// Configurable biomechanical bounds for coupled Playback-Rate + Stride-Warping speed sync.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct StrideWarpConfig {
    pub min_stride_scale: f32,
    pub max_stride_scale: f32,
    pub min_play_rate: f32,
    pub max_play_rate: f32,
    /// Fraction of speed ratio absorbed by stride length (`0.0..=1.0`); remainder is absorbed by playback rate.
    pub stride_share: f32,
}

impl Default for StrideWarpConfig {
    fn default() -> Self {
        Self {
            min_stride_scale: 0.58,
            max_stride_scale: 1.38,
            min_play_rate: 0.50,
            max_play_rate: 1.90,
            stride_share: 0.55,
        }
    }
}

/// Computes coupled `(play_rate, stride_scale)` so `natural_clip_speed * play_rate * stride_scale ≈ actual_speed`
/// within safe anatomical bounds without dumping excessive speed ratios purely into playback rate.
pub fn compute_stride_and_play_rate(
    actual_speed_m_s: f32,
    natural_clip_speed_m_s: f32,
    cfg: StrideWarpConfig,
) -> (f32, f32) {
    if !actual_speed_m_s.is_finite()
        || !natural_clip_speed_m_s.is_finite()
        || actual_speed_m_s <= 0.05
        || natural_clip_speed_m_s <= 0.05
    {
        return (1.0, 1.0);
    }
    let ratio = (actual_speed_m_s / natural_clip_speed_m_s).clamp(0.15, 4.0);
    let share = cfg.stride_share.clamp(0.0, 1.0);
    let min_s = cfg.min_stride_scale.clamp(0.35, 1.0);
    let max_s = cfg.max_stride_scale.clamp(1.0, 1.85);
    let min_r = cfg.min_play_rate.clamp(0.25, 1.0);
    let max_r = cfg.max_play_rate.clamp(1.0, 2.5);

    let ideal_stride = ratio.powf(share).clamp(min_s, max_s);
    let play_rate = (ratio / ideal_stride).clamp(min_r, max_r);
    let stride_scale = (ratio / play_rate).clamp(min_s, max_s);
    (play_rate, stride_scale)
}

/// Real-time Geometric Stride Warping along an arbitrary character-local horizontal travel direction:
/// scales each foot's horizontal stride displacement relative to the pelvis along `local_travel_dir_xz`
/// while preserving vertical foot clearance and solving exact Two-Bone Leg IK.
pub fn apply_stride_warping_directional(
    skeleton: &Skeleton,
    poses: &mut [BoneTransform],
    stride_scale: f32,
    local_travel_dir_xz: Vec3,
) {
    let s = stride_scale.clamp(0.55, 1.45);
    if !s.is_finite() || (s - 1.0).abs() < 0.015 {
        return;
    }
    let dir = Vec3::new(local_travel_dir_xz.x, 0.0, local_travel_dir_xz.z)
        .try_normalize()
        .unwrap_or(Vec3::Z);
    let n = skeleton.bones.len().min(poses.len());
    let pelvis_idx = crate::root_motion::find_pelvis_or_root_bone(skeleton).filter(|&i| i < n);
    let model_mats = skeleton.compute_global_bone_matrices(poses);
    let pelvis_pos = pelvis_idx
        .map(|pi| model_mats[pi].transform_point3(Vec3::ZERO))
        .unwrap_or(Vec3::ZERO);

    let mut chains = Vec::with_capacity(2);
    for (up, mid, foot, alt_up, alt_mid, alt_foot) in [
        ("LeftUpLeg", "LeftLeg", "LeftFoot", "thigh_l", "calf_l", "foot_l"),
        ("RightUpLeg", "RightLeg", "RightFoot", "thigh_r", "calf_r", "foot_r"),
    ] {
        let r = skeleton.find_socket_bone(up).or_else(|| skeleton.find_socket_bone(alt_up));
        let m = skeleton.find_socket_bone(mid).or_else(|| skeleton.find_socket_bone(alt_mid));
        let e = skeleton.find_socket_bone(foot).or_else(|| skeleton.find_socket_bone(alt_foot));
        if let (Some(ri), Some(mi), Some(ei)) = (r, m, e) {
            if ri < n && mi < n && ei < n {
                let p_hip = model_mats[ri].transform_point3(Vec3::ZERO);
                let p_knee = model_mats[mi].transform_point3(Vec3::ZERO);
                let p_foot = model_mats[ei].transform_point3(Vec3::ZERO);
                let rel = p_foot - pelvis_pos;
                let along = Vec3::new(rel.x, 0.0, rel.z).dot(dir);
                let warped_foot = p_foot + dir * (along * (s - 1.0));
                let orig_foot_rot = extract_world_quat(model_mats[ei]);
                let knee_pole = p_knee + Vec3::new(0.0, 0.08, 0.35);
                let reach = (p_hip.distance(p_knee) + p_knee.distance(p_foot)) * 0.97;
                chains.push((ri, mi, ei, p_hip, warped_foot, knee_pole, orig_foot_rot, reach));
            }
        }
    }

    for (ri, mi, ei, _, warped_foot, knee_pole, orig_foot_rot, _) in chains {
        solve_two_bone_ik_chain(
            skeleton,
            poses,
            Vec3::ZERO,
            Quat::IDENTITY,
            1.0,
            TwoBoneChain {
                root_idx: ri,
                mid_idx: mi,
                end_idx: ei,
                min_bend_rad: 0.06,
                max_bend_rad: 2.55,
            },
            warped_foot,
            knee_pole,
            Some(orig_foot_rot),
            1.0,
        );
    }
}

/// Real-time Stride Warping (`WS33`): adapts forward leg stride length to match
/// actual controller speed vs clip natural speed within safe biomechanical bounds.
pub fn apply_stride_warping(skeleton: &Skeleton, poses: &mut [BoneTransform], stride_scale: f32) {
    apply_stride_warping_directional(skeleton, poses, stride_scale, Vec3::Z);
}

/// Configurable upper/lower-body rotation distribution for directional movement & turn-in-place.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(default)]
pub struct DirectionalTurnWarpConfig {
    pub max_warped_yaw_rad: f32,
    pub hips_share: f32,
    pub spine_share: f32,
    pub chest_share: f32,
    pub upper_chest_share: f32,
}

impl Default for DirectionalTurnWarpConfig {
    fn default() -> Self {
        Self {
            max_warped_yaw_rad: 1.05, // ~60 deg safe anatomical twist
            hips_share: 0.48,
            spine_share: -0.22,
            chest_share: -0.16,
            upper_chest_share: -0.10,
        }
    }
}

/// Real-time Orientation Warping (`WS34` + `MARCO-A02`): smoothly distributes movement-vs-facing
/// or turn-anticipation yaw delta across pelvis, lower spine, chest, and upper chest.
pub fn apply_directional_turn_warping(
    skeleton: &Skeleton,
    poses: &mut [BoneTransform],
    move_vs_facing_yaw_rad: f32,
    cfg: DirectionalTurnWarpConfig,
) {
    let clamped = move_vs_facing_yaw_rad.clamp(-cfg.max_warped_yaw_rad, cfg.max_warped_yaw_rad);
    if !clamped.is_finite() || clamped.abs() < 0.015 {
        return;
    }
    let n = skeleton.bones.len().min(poses.len());
    let model_mats = skeleton.compute_global_bone_matrices(poses);
    for (name, share) in [
        ("Hips", cfg.hips_share),
        ("Spine", cfg.spine_share),
        ("Spine1", cfg.chest_share),
        ("Spine2", cfg.upper_chest_share),
    ] {
        if share.abs() < 1e-4 {
            continue;
        }
        if let Some(i) = skeleton.find_socket_bone(name).filter(|&idx| idx < n) {
            let parent_rot = skeleton.bones[i]
                .parent
                .filter(|&p| p < model_mats.len())
                .map(|p| extract_world_quat(model_mats[p]))
                .unwrap_or(Quat::IDENTITY);
            let local_up = (parent_rot.inverse() * Vec3::Y).normalize_or_zero();
            if local_up.length_squared() > 0.25 {
                let yaw_q = Quat::from_axis_angle(local_up, clamped * share);
                poses[i].rotation = (yaw_q * poses[i].rotation).normalize();
            }
        }
    }
}

/// Real-time Orientation Warping (`WS34`): smoothly distributes movement-vs-facing yaw delta
/// (`[-45 deg, +45 deg]`) across pelvis (45%), lower spine (35%), and chest (20%) for natural
/// diagonal, strafe, and lock-on locomotion without robotic leg twisting.
pub fn apply_orientation_warping(
    skeleton: &Skeleton,
    poses: &mut [BoneTransform],
    move_vs_facing_yaw_rad: f32,
) {
    apply_directional_turn_warping(
        skeleton,
        poses,
        move_vs_facing_yaw_rad.clamp(-0.785, 0.785),
        DirectionalTurnWarpConfig {
            max_warped_yaw_rad: 0.785,
            hips_share: 0.45,
            spine_share: -0.25,
            chest_share: -0.20,
            upper_chest_share: 0.0,
        },
    );
}

/// Sync-Group Phase Matcher (`WS35`): preserves normalized gait phase `[0.0, 1.0)` across
/// Walk <-> Run <-> Sprint <-> Strafe transitions so feet never crossfade out-of-phase.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct SyncGroupPhaseMatcher {
    pub normalized_phase: f32,
}

impl SyncGroupPhaseMatcher {
    pub fn advance(&mut self, dt_s: f32, active_clip_duration_s: f32) -> f32 {
        let dur = active_clip_duration_s.max(0.1);
        self.normalized_phase = (self.normalized_phase + dt_s / dur).rem_euclid(1.0);
        self.normalized_phase
    }

    /// Returns the exact sample time (in seconds) in `target_clip_duration_s` matching the current gait phase.
    pub fn matched_time_s(&self, target_clip_duration_s: f32) -> f32 {
        self.normalized_phase * target_clip_duration_s.max(0.1)
    }
}

/// Deterministic post-IK Twist Distribution & Anatomical Joint Constraints (Fase 2 / WS18-WS19):
/// 1. Distributes forearm/upper-arm axial pronation-supination twist onto Twist bones when present.
/// 2. Couples subtle clavicle elevation when the upper arm lifts overhead (prevents armpit/shoulder pinch).
/// 3. Applies progressive soft anatomical joint limits on neck/head/elbows/knees (zero snap, zero NaN).
pub fn apply_twist_and_anatomical_constraints(skeleton: &Skeleton, poses: &mut [BoneTransform]) {
    let n = skeleton.bones.len().min(poses.len());
    // 1. Sanitize any non-finite rotations immediately (zero NaN propagation)
    for i in 0..n {
        if !poses[i].rotation.is_finite() || poses[i].rotation.length_squared() < 1e-8 {
            poses[i].rotation = skeleton.bones[i].local_bind_pose.rotation;
        } else {
            poses[i].rotation = poses[i].rotation.normalize();
        }
    }

    // 2. Progressive soft anatomical limits on Neck / Head / Elbows / Knees
    for (name, max_deg, soft_deg) in [
        ("Neck", 68.0_f32, 16.0_f32),
        ("Head", 78.0_f32, 18.0_f32),
        ("LeftForeArm", 152.0_f32, 20.0_f32),
        ("RightForeArm", 152.0_f32, 20.0_f32),
        ("LeftLeg", 155.0_f32, 20.0_f32),
        ("RightLeg", 155.0_f32, 20.0_f32),
    ] {
        if let Some(idx) = skeleton.find_socket_bone(name).filter(|&i| i < n) {
            let bind = skeleton.bones[idx].local_bind_pose.rotation;
            let limit = JointLimitSpec {
                max_swing_rad: max_deg.to_radians(),
                soft_zone_rad: soft_deg.to_radians(),
            };
            // Pronation is not elbow flexion. Measure flexion independently
            // along the actual forearm, including rigs with a non-Y bone axis.
            let wrist = match name {
                "LeftForeArm" => skeleton.find_socket_bone("LeftHand"),
                "RightForeArm" => skeleton.find_socket_bone("RightHand"),
                _ => None,
            };
            let twist = wrist
                .filter(|&h| skeleton.bones[h].parent == Some(idx))
                .and_then(|h| skeleton.bones[h].local_bind_pose.translation.try_normalize())
                .and_then(|axis| axial_twist(bind.inverse() * poses[idx].rotation, axis))
                .unwrap_or(Quat::IDENTITY);
            let (clamped, _) = soft_clamp_rotation(bind, poses[idx].rotation * twist.inverse(), limit);
            poses[idx].rotation = (clamped * twist).normalize();
        }
    }

    // 2b. Model-space clavicle elevation coupling: only elevate subtly when upper arm rises ABOVE horizontal
    //     (arm_dir.y > 0.15, overhead reach/uppercut), rotating in clavicle parent space around `arm_horiz x Y`.
    //     Never triggers on lowered Idle/Walk/Run arms or horizontal hooks!
    let global_mats = skeleton.compute_global_bone_matrices(poses);
    for (clav_name, arm_name, forearm_name) in [
        ("LeftShoulder", "LeftArm", "LeftForeArm"),
        ("RightShoulder", "RightArm", "RightForeArm"),
    ] {
        if let (Some(ci), Some(ai), Some(fi)) = (
            skeleton.find_socket_bone(clav_name),
            skeleton.find_socket_bone(arm_name),
            skeleton.find_socket_bone(forearm_name),
        ) {
            if ci < n && ai < n && fi < global_mats.len() {
                let arm_pos = global_mats[ai].transform_point3(Vec3::ZERO);
                let forearm_pos = global_mats[fi].transform_point3(Vec3::ZERO);
                let arm_dir = (forearm_pos - arm_pos).normalize_or_zero();
                if arm_dir.is_finite() && arm_dir.y > 0.15 {
                    let elev_rad = ((arm_dir.y - 0.15) * 0.25).clamp(0.0, 0.21);
                    let horiz = Vec3::new(arm_dir.x, 0.0, arm_dir.z).normalize_or_zero();
                    let world_elev_axis = if horiz.length_squared() > 0.1 {
                        horiz.cross(Vec3::Y).normalize_or_zero()
                    } else {
                        Vec3::Z
                    };
                    if world_elev_axis.length_squared() > 0.25 && elev_rad > 1e-4 {
                        let parent_rot = skeleton.bones[ci]
                            .parent
                            .filter(|&p| p < global_mats.len())
                            .map(|p| extract_world_quat(global_mats[p]))
                            .unwrap_or(Quat::IDENTITY);
                        let local_axis = (parent_rot.inverse() * world_elev_axis).normalize_or_zero();
                        if local_axis.length_squared() > 0.25 {
                            let clav_boost = Quat::from_axis_angle(local_axis, elev_rad);
                            poses[ci].rotation = (clav_boost * poses[ci].rotation).normalize();
                        }
                    }
                }
            }
        }
    }

    // 3. Twist bone distribution (when ForeArmTwist / ArmTwist bones exist on the rig)
    for i in 0..n {
        let lower = skeleton.bones[i].name.to_ascii_lowercase();
        if !(lower.contains("twist") || lower.contains("roll")) {
            continue;
        }
        if let Some(parent_idx) = skeleton.bones[i].parent.filter(|&p| p < n) {
            let child_rot = poses[parent_idx].rotation;
            let bind_rot = skeleton.bones[parent_idx].local_bind_pose.rotation;
            let rel = (bind_rot.inverse() * child_rot).normalize();
            // Only drive passive helpers. An inline joint or a keyed helper
            // already contributes to the authored descendant orientation.
            let helper = skeleton.bones[i].local_bind_pose;
            if poses[i].rotation.dot(helper.rotation).abs() < 0.999999
                || skeleton.bones.iter().any(|b| b.parent == Some(i))
            {
                continue;
            }
            // Check whether this leaf twist bone is a distal forearm twist helper
            // (sibling of LeftHand/RightHand placed toward the wrist). Distal helpers
            // follow +50% of the sibling hand's axial twist so pronation increases monotonically
            // from elbow -> forearm twist -> wrist, whereas proximal helpers counter-twist -50%.
            let distal_hand = skeleton
                .bones
                .iter()
                .enumerate()
                .find_map(|(hi, hb)| {
                    if hi == i || hb.parent != Some(parent_idx) {
                        return None;
                    }
                    let is_hand = matches!(
                        crate::retarget::classify_semantic_joint(&hb.name),
                        Some(
                            crate::retarget::SemanticJoint::LeftHand
                                | crate::retarget::SemanticJoint::RightHand
                        )
                    );
                    let hand_dist = hb.local_bind_pose.translation.length();
                    (is_hand
                        && hand_dist > 1e-4
                        && helper.translation.length() >= 0.35 * hand_dist)
                        .then_some(hi)
                });
            if let Some(hand_idx) = distal_hand {
                let hand_bind = skeleton.bones[hand_idx].local_bind_pose;
                if let Some(axis) = hand_bind.translation.try_normalize() {
                    let hand_delta = (poses[hand_idx].rotation * hand_bind.rotation.inverse()).normalize();
                    if let Some(hand_twist) = axial_twist(hand_delta, axis) {
                        let follow = Quat::IDENTITY.slerp(hand_twist, 0.5);
                        poses[i].rotation = (follow * helper.rotation).normalize();
                    }
                }
            } else if let Some(twist) = helper.translation.try_normalize().and_then(|axis| axial_twist(rel, axis)) {
                // Proximal helper inherits the entire parent twist. Undo half in parent space.
                let counter = Quat::IDENTITY.slerp(twist.inverse(), 0.5);
                poses[i].rotation = (counter * helper.rotation).normalize();
            }
        }
    }
}

fn axial_twist(delta: Quat, axis: Vec3) -> Option<Quat> {
    let projected = axis * delta.xyz().dot(axis);
    let q = Quat::from_xyzw(projected.x, projected.y, projected.z, delta.w);
    (q.length_squared() > 1e-8).then(|| q.normalize())
}

// ============================================================================
// HAND IK (TWO-HANDED GUITAR NECK, STEERING WHEEL, DOOR HANDLES, OBJECTS)
// ============================================================================

/// Solves Two-Bone Arm -> ForeArm -> Hand IK so `left_side` or `right_side` hand reaches `world_grip_pos`
/// (with optional `world_grip_rot`) on any skeleton!
#[allow(clippy::too_many_arguments)]
pub fn apply_hand_ik(
    skeleton: &Skeleton,
    poses: &mut [BoneTransform],
    actor_pos: Vec3,
    actor_rot: Quat,
    rig_scale: f32,
    left_hand: bool,
    world_grip_pos: Vec3,
    world_grip_rot: Option<Quat>,
    local_elbow_pole_hint: Vec3,
    weight: f32,
) -> Option<(Vec3, Vec3)> {
    if weight <= 1e-3 {
        return None;
    }
    let (arm_n, fore_n, hand_n, alt_arm, alt_fore, alt_hand) = if left_hand {
        (
            "LeftArm",
            "LeftForeArm",
            "LeftHand",
            "upperarm_l",
            "lowerarm_l",
            "hand_l",
        )
    } else {
        (
            "RightArm",
            "RightForeArm",
            "RightHand",
            "upperarm_r",
            "lowerarm_r",
            "hand_r",
        )
    };
    let root_idx = skeleton
        .find_socket_bone(arm_n)
        .or_else(|| skeleton.find_socket_bone(alt_arm))?;
    let mid_idx = skeleton
        .find_socket_bone(fore_n)
        .or_else(|| skeleton.find_socket_bone(alt_fore))?;
    let end_idx = skeleton
        .find_socket_bone(hand_n)
        .or_else(|| skeleton.find_socket_bone(alt_hand))?;

    let actor_world =
        Mat4::from_scale_rotation_translation(Vec3::splat(rig_scale), actor_rot, actor_pos);
    let world_mats = compute_world_bone_matrices(skeleton, poses, actor_world);
    let shoulder_p = world_mats[root_idx].transform_point3(Vec3::ZERO);
    let pole_world = shoulder_p + actor_rot * local_elbow_pole_hint;

    Some(solve_two_bone_ik_chain(
        skeleton,
        poses,
        actor_pos,
        actor_rot,
        rig_scale,
        TwoBoneChain {
            root_idx,
            mid_idx,
            end_idx,
            min_bend_rad: 0.06,
            // Arms need a tighter folded configuration than legs during seated
            // steering and two-handed props. Keep this close to (but below) a
            // straight-through elbow so wheel rotation can lower one hand without
            // the endpoint being clamped away from its grip target.
            max_bend_rad: 3.02,
        },
        world_grip_pos,
        pole_world,
        world_grip_rot,
        weight,
    ))
}

// ============================================================================
// MULTI-BONE SPINE / NECK / HEAD AIM OFFSET & LOOK-AT
// ============================================================================

/// Distributes Aim Offset (`aim_yaw_rad`, `aim_pitch_rad`) and/or World Look-At target across
/// `Spine` (20%), `Spine1` (25%), `Spine2` (25%), `Neck` (15%), and `Head` (15%) in world space!
#[allow(clippy::too_many_arguments)]
pub fn apply_aim_offset_and_look_at(
    skeleton: &Skeleton,
    poses: &mut [BoneTransform],
    actor_pos: Vec3,
    actor_rot: Quat,
    rig_scale: f32,
    mut aim_yaw_rad: f32,
    mut aim_pitch_rad: f32,
    look_at_world_target: Option<Vec3>,
    weight: f32,
) {
    let w = weight.clamp(0.0, 1.0);
    if w <= 1e-3 {
        return;
    }
    let actor_world =
        Mat4::from_scale_rotation_translation(Vec3::splat(rig_scale), actor_rot, actor_pos);
    if let Some(target) = look_at_world_target {
        let head_origin = skeleton
            .find_socket_bone("Head")
            .map(|hi| {
                compute_world_bone_matrices(skeleton, poses, actor_world)[hi]
                    .transform_point3(Vec3::ZERO)
            })
            .unwrap_or(actor_pos + Vec3::Y * (1.62 * rig_scale.max(0.5)));
        let local_dir = (actor_rot.inverse() * (target - head_origin)).normalize_or_zero();
        if local_dir.length_squared() > 1e-4 {
            aim_yaw_rad += local_dir.x.atan2(local_dir.z);
            aim_pitch_rad += local_dir.y.clamp(-0.99, 0.99).asin();
        }
    }
    let clamped_yaw = aim_yaw_rad.clamp(-1.25, 1.25) * w;
    let clamped_pitch = aim_pitch_rad.clamp(-0.95, 0.95) * w;
    if clamped_yaw.abs() < 1e-4 && clamped_pitch.abs() < 1e-4 {
        return;
    }

    let right_world = actor_rot * Vec3::X;
    for (bone_hint, share) in [
        ("Spine", 0.20_f32),
        ("Spine1", 0.25),
        ("Spine2", 0.25),
        ("Neck", 0.15),
        ("Head", 0.15),
    ] {
        let Some(bi) = skeleton.find_socket_bone(bone_hint) else {
            continue;
        };
        let world_mats = compute_world_bone_matrices(skeleton, poses, actor_world);
        let world_delta = Quat::from_axis_angle(Vec3::Y, clamped_yaw * share)
            * Quat::from_axis_angle(right_world, -clamped_pitch * share);
        let parent_rot = skeleton.bones[bi]
            .parent
            .map(|pi| extract_world_quat(world_mats[pi]))
            .unwrap_or_else(|| extract_world_quat(actor_world * skeleton.root_transform));
        let cur_rot = extract_world_quat(world_mats[bi]);
        let next_rot = (world_delta * cur_rot).normalize();
        poses[bi].rotation = (parent_rot.inverse() * next_rot).normalize();
    }
}

/// Builds a procedural 18-bone Non-Humanoid Quadruped Creature Skeleton (`Pelvis`, `Spine`, `Chest`,
/// `Neck`, `Head`, `Tail1..2`, and 4 articulated 3-joint legs `FL`, `FR`, `BL`, `BR`) + `FootPlacementIkSolver`
/// for multi-skeleton locomotion & 4-legged Foot IK validation (§1, §5, §11)!
pub fn create_quadruped_creature_skeleton() -> (Skeleton, FootPlacementIkSolver) {
    use crate::Bone;
    let mut bones = Vec::with_capacity(18);
    let mut add = |name: &str, parent: Option<usize>, t: Vec3| -> usize {
        let idx = bones.len();
        bones.push(Bone {
            name: name.into(),
            parent,
            local_bind_pose: BoneTransform {
                translation: t,
                rotation: Quat::IDENTITY,
                scale: Vec3::ONE,
            },
            inverse_bind_matrix: Mat4::IDENTITY,
        });
        idx
    };
    let pelvis = add("Pelvis", None, Vec3::new(0.0, 0.72, -0.35));
    let spine = add("Spine", Some(pelvis), Vec3::new(0.0, 0.03, 0.36));
    let chest = add("Chest", Some(spine), Vec3::new(0.0, 0.02, 0.36));
    let neck = add("Neck", Some(chest), Vec3::new(0.0, 0.14, 0.22));
    let _head = add("Head", Some(neck), Vec3::new(0.0, 0.08, 0.18));
    let tail1 = add("Tail1", Some(pelvis), Vec3::new(0.0, 0.02, -0.24));
    let _tail2 = add("Tail2", Some(tail1), Vec3::new(0.0, -0.04, -0.24));

    let mut legs = Vec::new();
    for (lbl, parent, hip_off, knee_off, paw_off, pole) in [
        (
            "FrontLeft",
            chest,
            Vec3::new(-0.18, -0.05, 0.04),
            Vec3::new(0.0, -0.34, -0.04),
            Vec3::new(0.0, -0.34, 0.05),
            Vec3::new(0.0, 0.0, -1.0),
        ),
        (
            "FrontRight",
            chest,
            Vec3::new(0.18, -0.05, 0.04),
            Vec3::new(0.0, -0.34, -0.04),
            Vec3::new(0.0, -0.34, 0.05),
            Vec3::new(0.0, 0.0, -1.0),
        ),
        (
            "BackLeft",
            pelvis,
            Vec3::new(-0.18, -0.04, -0.02),
            Vec3::new(0.0, -0.34, 0.05),
            Vec3::new(0.0, -0.34, -0.04),
            Vec3::new(0.0, 0.0, 1.0),
        ),
        (
            "BackRight",
            pelvis,
            Vec3::new(0.18, -0.04, -0.02),
            Vec3::new(0.0, -0.34, 0.05),
            Vec3::new(0.0, -0.34, -0.04),
            Vec3::new(0.0, 0.0, 1.0),
        ),
    ] {
        let r = add(&format!("{lbl}Upper"), Some(parent), hip_off);
        let m = add(&format!("{lbl}Mid"), Some(r), knee_off);
        let e = add(&format!("{lbl}Paw"), Some(m), paw_off);
        legs.push(LimbIkState {
            label: lbl.into(),
            chain: TwoBoneChain {
                root_idx: r,
                mid_idx: m,
                end_idx: e,
                min_bend_rad: 0.08,
                max_bend_rad: 2.50,
            },
            pole_local_dir: pole,
            bind_ankle_height_m: 0.04,
            smoothed_offset_y: 0.0,
            locked_world_xz: None,
            last_target_world: Vec3::ZERO,
            last_pole_world: Vec3::ZERO,
            prev_solved_stance_xz: None,
            release_remaining_s: 0.0,
            release_total_s: 0.0,
            release_speed_m_s: None,
            smoothed_slope_tilt: Quat::IDENTITY,
            locked_actor_yaw_rad: None,
        });
    }

    let mut skel = Skeleton {
        name: "QuadrupedBeast18".into(),
        root_transform: Mat4::IDENTITY,
        bones,
    };
    let bind_poses: Vec<BoneTransform> = skel.bones.iter().map(|b| b.local_bind_pose).collect();
    let globals = skel.compute_global_bone_matrices(&bind_poses);
    for (i, g) in globals.into_iter().enumerate() {
        skel.bones[i].inverse_bind_matrix = g.inverse();
    }
    let solver = FootPlacementIkSolver {
        pelvis_idx: Some(pelvis),
        legs,
        pelvis_offset_y: 0.0,
        max_pelvis_drop_m: 0.30,
        max_step_lift_m: 0.35,
        foot_sole_height_m: 0.04,
        enabled: true,
        profile: FootIkProfile::default(),
        slip_samples: Vec::with_capacity(256),
        last_actor_y: None,
        pelvis_velocity_y: 0.0,
        smoothed_hover_drop_y: 0.0,
        step_absorb_timer_s: 0.0,
        landing_drop_m: 0.0,
        landing_remaining_s: 0.0,
    };
    (skel, solver)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Bone;

    #[test]
    fn planted_feet_keep_orientation_and_release_when_ik_is_bypassed() {
        let (skel, mut solver) = create_quadruped_creature_skeleton();
        let mut pose: Vec<_> = skel.bones.iter().map(|b| b.local_bind_pose).collect();
        let original = skel.compute_global_bone_matrices(&pose);
        let contacts = vec![FootGroundContact {
            ground_y: 0.1, ground_normal: Vec3::Y, stance_phase: true,
        }; solver.legs.len()];
        solver.solve_onto_poses(&skel, &mut pose, Vec3::ZERO, Quat::IDENTITY, 1.0,
            true, &contacts, 0.8, 1.0 / 60.0);
        let solved = skel.compute_global_bone_matrices(&pose);
        for leg in &solver.legs {
            assert!(leg.locked_world_xz.is_some());
            let i = leg.chain.end_idx;
            assert!(extract_world_quat(original[i]).dot(extract_world_quat(solved[i])).abs() > 0.99999);
        }
        solver.solve_onto_poses(&skel, &mut pose, Vec3::ZERO, Quat::IDENTITY, 1.0,
            false, &[], 0.0, 1.0 / 60.0);
        assert!(solver.legs.iter().all(|leg| leg.locked_world_xz.is_none()));
    }

    #[test]
    fn quaternion_hand_ik_reaches_exact_3d_grip_point_and_quadruped_4leg_foot_ik_adapts_to_slopes()
    {
        // 1. Build a 5-bone Mixamo-named arm chain (`Spine2 -> LeftShoulder -> LeftArm -> LeftForeArm -> LeftHand`)
        let bones = vec![
            Bone {
                name: "mixamorig:Spine2".into(),
                parent: None,
                local_bind_pose: BoneTransform {
                    translation: Vec3::new(0.0, 1.35, 0.0),
                    ..Default::default()
                },
                inverse_bind_matrix: Mat4::IDENTITY,
            },
            Bone {
                name: "mixamorig:LeftShoulder".into(),
                parent: Some(0),
                local_bind_pose: BoneTransform {
                    translation: Vec3::new(-0.08, 0.10, 0.0),
                    ..Default::default()
                },
                inverse_bind_matrix: Mat4::IDENTITY,
            },
            Bone {
                name: "mixamorig:LeftArm".into(),
                parent: Some(1),
                local_bind_pose: BoneTransform {
                    translation: Vec3::new(-0.12, 0.0, 0.0),
                    ..Default::default()
                },
                inverse_bind_matrix: Mat4::IDENTITY,
            },
            Bone {
                name: "mixamorig:LeftForeArm".into(),
                parent: Some(2),
                local_bind_pose: BoneTransform {
                    translation: Vec3::new(-0.28, 0.0, 0.0),
                    ..Default::default()
                },
                inverse_bind_matrix: Mat4::IDENTITY,
            },
            Bone {
                name: "mixamorig:LeftHand".into(),
                parent: Some(3),
                local_bind_pose: BoneTransform {
                    translation: Vec3::new(-0.26, 0.0, 0.0),
                    ..Default::default()
                },
                inverse_bind_matrix: Mat4::IDENTITY,
            },
        ];
        let skel = Skeleton {
            name: "ArmTest".into(),
            root_transform: Mat4::IDENTITY,
            bones,
        };
        let mut poses: Vec<BoneTransform> = skel.bones.iter().map(|b| b.local_bind_pose).collect();

        // Guitar neck grip target in front of chest (`(-0.22, 1.18, 0.38)` — well within 0.54m arm reach!)
        let guitar_neck_target = Vec3::new(-0.22, 1.18, 0.38);
        let (_, end_world) = apply_hand_ik(
            &skel,
            &mut poses,
            Vec3::ZERO,
            Quat::IDENTITY,
            1.0,
            true,
            guitar_neck_target,
            None,
            Vec3::new(-0.35, -0.25, -0.25),
            1.0,
        )
        .expect("Hand IK should find Mixamo LeftArm chain");
        assert!(
            end_world.distance(guitar_neck_target) < 0.002,
            "Hand IK missed guitar neck grip! got {:?}, expected {:?}",
            end_world,
            guitar_neck_target
        );

        // 2. Quadruped 4-leg Foot IK on uneven terrain (front paws higher on ramp, back paws lower)
        let (q_skel, mut q_ik) = create_quadruped_creature_skeleton();
        let mut q_poses: Vec<BoneTransform> =
            q_skel.bones.iter().map(|b| b.local_bind_pose).collect();
        let slope_n = Vec3::new(0.0, 0.94, -0.34).normalize();
        let contacts = [
            FootGroundContact {
                ground_y: 0.16,
                ground_normal: slope_n,
                stance_phase: true,
            },
            FootGroundContact {
                ground_y: 0.16,
                ground_normal: slope_n,
                stance_phase: true,
            },
            FootGroundContact {
                ground_y: -0.06,
                ground_normal: slope_n,
                stance_phase: true,
            },
            FootGroundContact {
                ground_y: -0.06,
                ground_normal: slope_n,
                stance_phase: true,
            },
        ];
        for _ in 0..10 {
            q_ik.solve_onto_poses(
                &q_skel,
                &mut q_poses,
                Vec3::ZERO,
                Quat::IDENTITY,
                1.0,
                true,
                &contacts,
                1.0,
                1.0 / 60.0,
            );
        }
        let wm = compute_world_bone_matrices(&q_skel, &q_poses, Mat4::IDENTITY);
        let fl_paw = wm[q_ik.legs[0].chain.end_idx].transform_point3(Vec3::ZERO);
        let bl_paw = wm[q_ik.legs[2].chain.end_idx].transform_point3(Vec3::ZERO);
        assert!(
            fl_paw.y > bl_paw.y + 0.15,
            "Front paw should step up onto higher ramp elevation"
        );
        assert!(
            q_ik.pelvis_offset_y < -0.01,
            "Pelvis should lower smoothly to reach back paws"
        );
    }

    #[test]
    fn foot_ik_stance_lock_keeps_p95_slip_under_3cm_on_lorenzo_and_npcs() {
        for (archetype, bind_ankle_h, walk_speed) in [
            ("Lorenzo_Meshy75", 0.1879_f32, 1.55_f32),
            ("Nicolo_Boss", 0.1386_f32, 1.45_f32),
        ] {
            let bones = vec![
                Bone {
                    name: "mixamorig:Hips".into(),
                    parent: None,
                    local_bind_pose: BoneTransform {
                        translation: Vec3::new(0.0, 0.98, 0.0),
                        ..Default::default()
                    },
                    inverse_bind_matrix: Mat4::IDENTITY,
                },
                Bone {
                    name: "mixamorig:LeftUpLeg".into(),
                    parent: Some(0),
                    local_bind_pose: BoneTransform {
                        translation: Vec3::new(-0.10, -0.06, 0.0),
                        ..Default::default()
                    },
                    inverse_bind_matrix: Mat4::IDENTITY,
                },
                Bone {
                    name: "mixamorig:LeftLeg".into(),
                    parent: Some(1),
                    local_bind_pose: BoneTransform {
                        translation: Vec3::new(0.0, -0.40, 0.0),
                        ..Default::default()
                    },
                    inverse_bind_matrix: Mat4::IDENTITY,
                },
                Bone {
                    name: "mixamorig:LeftFoot".into(),
                    parent: Some(2),
                    local_bind_pose: BoneTransform {
                        translation: Vec3::new(0.0, -(0.92 - bind_ankle_h - 0.40), 0.0),
                        ..Default::default()
                    },
                    inverse_bind_matrix: Mat4::IDENTITY,
                },
                Bone {
                    name: "mixamorig:RightUpLeg".into(),
                    parent: Some(0),
                    local_bind_pose: BoneTransform {
                        translation: Vec3::new(0.10, -0.06, 0.0),
                        ..Default::default()
                    },
                    inverse_bind_matrix: Mat4::IDENTITY,
                },
                Bone {
                    name: "mixamorig:RightLeg".into(),
                    parent: Some(4),
                    local_bind_pose: BoneTransform {
                        translation: Vec3::new(0.0, -0.40, 0.0),
                        ..Default::default()
                    },
                    inverse_bind_matrix: Mat4::IDENTITY,
                },
                Bone {
                    name: "mixamorig:RightFoot".into(),
                    parent: Some(5),
                    local_bind_pose: BoneTransform {
                        translation: Vec3::new(0.0, -(0.92 - bind_ankle_h - 0.40), 0.0),
                        ..Default::default()
                    },
                    inverse_bind_matrix: Mat4::IDENTITY,
                },
            ];
            let mut skel = Skeleton {
                name: archetype.into(),
                root_transform: Mat4::IDENTITY,
                bones,
            };
            let bp: Vec<BoneTransform> = skel.bones.iter().map(|b| b.local_bind_pose).collect();
            let globals = skel.compute_global_bone_matrices(&bp);
            for (i, g) in globals.into_iter().enumerate() {
                skel.bones[i].inverse_bind_matrix = g.inverse();
            }
            let mut ik = FootPlacementIkSolver::from_humanoid_skeleton(&skel);
            assert_eq!(ik.legs.len(), 2);
            ik.legs[0].bind_ankle_height_m = bind_ankle_h;
            ik.legs[1].bind_ankle_height_m = bind_ankle_h;
            ik.foot_sole_height_m = bind_ankle_h;

            let dt = 1.0_f32 / 60.0;
            let mut actor_pos = Vec3::ZERO;
            let mut left_prev_xz: Option<[f32; 2]> = None;
            let mut right_prev_xz: Option<[f32; 2]> = None;
            let mut slips = Vec::new();

            for frame in 0..120 {
                actor_pos.z += walk_speed * dt;
                let phase = (frame as f32 / 30.0) * std::f32::consts::TAU;
                let mut poses: Vec<BoneTransform> =
                    skel.bones.iter().map(|b| b.local_bind_pose).collect();
                // Simulate opposing hip swing (within physical reach envelope)
                poses[1].rotation = Quat::from_rotation_x(phase.sin() * 0.28);
                poses[4].rotation = Quat::from_rotation_x(-phase.sin() * 0.28);
                poses[2].rotation = Quat::from_rotation_x((-phase.sin()).max(0.0) * 0.35);
                poses[5].rotation = Quat::from_rotation_x((phase.sin()).max(0.0) * 0.35);

                let left_stance = phase.sin() <= 0.0;
                let right_stance = !left_stance;
                let contacts = [
                    FootGroundContact {
                        ground_y: 0.0,
                        ground_normal: Vec3::Y,
                        stance_phase: left_stance,
                    },
                    FootGroundContact {
                        ground_y: 0.0,
                        ground_normal: Vec3::Y,
                        stance_phase: right_stance,
                    },
                ];
                ik.solve_onto_poses(
                    &skel,
                    &mut poses,
                    actor_pos,
                    Quat::IDENTITY,
                    1.0,
                    true,
                    &contacts,
                    0.88,
                    dt,
                );
                let wm = compute_world_bone_matrices(&skel, &poses, Mat4::from_translation(actor_pos));
                let l_pos = wm[3].transform_point3(Vec3::ZERO);
                let r_pos = wm[6].transform_point3(Vec3::ZERO);

                if left_stance {
                    let cur = [l_pos.x, l_pos.z];
                    if let Some(prev) = left_prev_xz {
                        let drift = glam::Vec2::new(cur[0] - prev[0], cur[1] - prev[1]).length();
                        slips.push(drift);
                    }
                    left_prev_xz = Some(cur);
                } else {
                    left_prev_xz = None;
                }
                if right_stance {
                    let cur = [r_pos.x, r_pos.z];
                    if let Some(prev) = right_prev_xz {
                        let drift = glam::Vec2::new(cur[0] - prev[0], cur[1] - prev[1]).length();
                        slips.push(drift);
                    }
                    right_prev_xz = Some(cur);
                } else {
                    right_prev_xz = None;
                }
            }

            slips.sort_by(|a, b| a.partial_cmp(b).unwrap());
            let p95_idx = ((slips.len() as f32) * 0.95) as usize;
            let p95 = slips[p95_idx.min(slips.len().saturating_sub(1))];
            assert!(
                p95 < 0.01,
                "{archetype} P95 stance foot slip {p95:.4}m exceeded 0.01m (1cm) M54 target!"
            );
            let stats = ik.foot_sliding_stats();
            assert!(
                stats.p95_m < 0.01,
                "{archetype} live telemetry P95 slip {:.4}m exceeded 0.01m (1cm)!",
                stats.p95_m
            );
        }
    }

    #[test]
    fn phase1_clavicle_coupling_ignores_idle_arms_and_partial_two_bone_ik_stays_coplanar() {
        // Skeleton with skewed LeftShoulder/RightShoulder vs Arm local frames (~113 deg Y twist),
        // matching real Mixamo/Meshy glTF rigs like Lorenzo.
        let arm_rel_rot = Quat::from_xyzw(0.027, -0.833, 0.076, 0.548).normalize();
        let bones = vec![
            Bone {
                name: "Hips".into(),
                parent: None,
                local_bind_pose: BoneTransform { translation: Vec3::new(0.0, 0.95, 0.0), ..Default::default() },
                inverse_bind_matrix: Mat4::IDENTITY,
            },
            Bone {
                name: "Spine".into(),
                parent: Some(0),
                local_bind_pose: BoneTransform { translation: Vec3::new(0.0, 0.25, 0.0), ..Default::default() },
                inverse_bind_matrix: Mat4::IDENTITY,
            },
            Bone {
                name: "RightShoulder".into(),
                parent: Some(1),
                local_bind_pose: BoneTransform { translation: Vec3::new(-0.08, 0.25, 0.0), ..Default::default() },
                inverse_bind_matrix: Mat4::IDENTITY,
            },
            Bone {
                name: "RightArm".into(),
                parent: Some(2),
                local_bind_pose: BoneTransform {
                    translation: Vec3::new(-0.12, 0.0, 0.0),
                    rotation: arm_rel_rot,
                    scale: Vec3::ONE,
                },
                inverse_bind_matrix: Mat4::IDENTITY,
            },
            Bone {
                name: "RightForeArm".into(),
                parent: Some(3),
                local_bind_pose: BoneTransform { translation: Vec3::new(0.0, 0.28, 0.0), ..Default::default() },
                inverse_bind_matrix: Mat4::IDENTITY,
            },
            Bone {
                name: "RightUpLeg".into(),
                parent: Some(0),
                local_bind_pose: BoneTransform { translation: Vec3::new(-0.1, -0.05, 0.0), ..Default::default() },
                inverse_bind_matrix: Mat4::IDENTITY,
            },
            Bone {
                name: "RightLeg".into(),
                parent: Some(5),
                local_bind_pose: BoneTransform { translation: Vec3::new(0.0, -0.42, 0.0), ..Default::default() },
                inverse_bind_matrix: Mat4::IDENTITY,
            },
            Bone {
                name: "RightFoot".into(),
                parent: Some(6),
                local_bind_pose: BoneTransform { translation: Vec3::new(0.0, -0.42, 0.0), ..Default::default() },
                inverse_bind_matrix: Mat4::IDENTITY,
            },
        ];
        let skel = Skeleton {
            name: "TestSkewed".into(),
            root_transform: Mat4::IDENTITY,
            bones,
        };
        let mut poses: Vec<BoneTransform> = skel.bones.iter().map(|b| b.local_bind_pose).collect();
        // Rotate RightArm down to side (Idle): RightForeArm local +Y rotated in model space to -Y
        let gm0 = skel.compute_global_bone_matrices(&poses);
        let arm_dir0 = (gm0[4].transform_point3(Vec3::ZERO) - gm0[3].transform_point3(Vec3::ZERO)).normalize();
        poses[3].rotation = (poses[3].rotation * Quat::from_rotation_arc(Vec3::Y, Vec3::NEG_Y)).normalize();
        let clav_before = poses[2].rotation;
        apply_twist_and_anatomical_constraints(&skel, &mut poses);
        assert!(
            poses[2].rotation.angle_between(clav_before) < 1e-4,
            "Idle arm at side must NOT trigger clavicle distortion (arm_dir0={arm_dir0:?})"
        );

        // Partial-weight Two-Bone IK (w=0.5) must stay strictly in the pole plane (+Z)
        let mut leg_poses: Vec<BoneTransform> = skel.bones.iter().map(|b| b.local_bind_pose).collect();
        let chain = TwoBoneChain {
            root_idx: 5,
            mid_idx: 6,
            end_idx: 7,
            min_bend_rad: 0.05,
            max_bend_rad: 2.5,
        };
        let (mid_w, _) = solve_two_bone_ik_chain(
            &skel,
            &mut leg_poses,
            Vec3::ZERO,
            Quat::IDENTITY,
            1.0,
            chain,
            Vec3::new(-0.1, 0.20, 0.05),
            Vec3::new(-0.1, 0.55, 0.70),
            None,
            0.5,
        );
        assert!(
            (mid_w.x - (-0.1)).abs() < 0.015 && mid_w.z > 0.0,
            "Half-weight knee IK bent out of plane: {mid_w:?}"
        );
    }

    #[test]
    fn foot_ik_does_not_double_drop_pelvis_when_capsule_hovers_above_ground() {
        let mut skel = Skeleton {
            name: "HoverCheck".into(),
            root_transform: Mat4::IDENTITY,
            bones: vec![
                Bone {
                    name: "Hips".into(),
                    parent: None,
                    local_bind_pose: BoneTransform { translation: Vec3::new(0.0, 1.0, 0.0), ..Default::default() },
                    inverse_bind_matrix: Mat4::IDENTITY,
                },
                Bone {
                    name: "LeftUpLeg".into(),
                    parent: Some(0),
                    local_bind_pose: BoneTransform { translation: Vec3::new(0.1, -0.05, 0.0), ..Default::default() },
                    inverse_bind_matrix: Mat4::IDENTITY,
                },
                Bone {
                    name: "LeftLeg".into(),
                    parent: Some(1),
                    local_bind_pose: BoneTransform { translation: Vec3::new(0.0, -0.42, 0.04), ..Default::default() },
                    inverse_bind_matrix: Mat4::IDENTITY,
                },
                Bone {
                    name: "LeftFoot".into(),
                    parent: Some(2),
                    local_bind_pose: BoneTransform { translation: Vec3::new(0.0, -0.43, -0.04), ..Default::default() },
                    inverse_bind_matrix: Mat4::IDENTITY,
                },
                Bone {
                    name: "RightUpLeg".into(),
                    parent: Some(0),
                    local_bind_pose: BoneTransform { translation: Vec3::new(-0.1, -0.05, 0.0), ..Default::default() },
                    inverse_bind_matrix: Mat4::IDENTITY,
                },
                Bone {
                    name: "RightLeg".into(),
                    parent: Some(4),
                    local_bind_pose: BoneTransform { translation: Vec3::new(0.0, -0.42, 0.04), ..Default::default() },
                    inverse_bind_matrix: Mat4::IDENTITY,
                },
                Bone {
                    name: "RightFoot".into(),
                    parent: Some(5),
                    local_bind_pose: BoneTransform { translation: Vec3::new(0.0, -0.43, -0.04), ..Default::default() },
                    inverse_bind_matrix: Mat4::IDENTITY,
                },
            ],
        };
        let _ = &mut skel;
        let mut solver = FootPlacementIkSolver::rebind_for_rig(&skel, Some(0.0));
        let mut poses: Vec<BoneTransform> = skel.bones.iter().map(|b| b.local_bind_pose).collect();
        // Capsule hovers 2cm above ground (`actor_pos.y = 0.02`, `ground_y = 0.0`).
        // Pelvis offset must converge to -0.02m (not -0.04m double-drop!).
        let contacts = [
            FootGroundContact { ground_y: 0.0, ground_normal: Vec3::Y, stance_phase: true },
            FootGroundContact { ground_y: 0.0, ground_normal: Vec3::Y, stance_phase: true },
        ];
        for _ in 0..60 {
            for (p, b) in poses.iter_mut().zip(&skel.bones) {
                *p = b.local_bind_pose;
            }
            solver.solve_onto_poses(
                &skel,
                &mut poses,
                Vec3::new(0.0, 0.02, 0.0),
                Quat::IDENTITY,
                1.0,
                true,
                &contacts,
                0.92,
                1.0 / 60.0,
            );
        }
        assert!(
            (solver.pelvis_offset_y - (-0.0184)).abs() < 0.005,
            "Expected single-drop ~ -0.0184m (with 0.92 weight), got {:.4}m",
            solver.pelvis_offset_y
        );
        solver.reset_runtime_state();
        assert_eq!(solver.pelvis_offset_y, 0.0);
        assert!(solver.legs.iter().all(|l| l.locked_world_xz.is_none()));
    }

    #[test]
    fn distal_forearm_twist_follows_hand_monotonically_and_skips_when_already_keyed() {
        let skel = Skeleton {
            name: "TwistCheck".into(),
            root_transform: Mat4::IDENTITY,
            bones: vec![
                Bone {
                    name: "LeftForeArm".into(),
                    parent: None,
                    local_bind_pose: BoneTransform { translation: Vec3::ZERO, ..Default::default() },
                    inverse_bind_matrix: Mat4::IDENTITY,
                },
                Bone {
                    name: "LeftForeArmTwist".into(),
                    parent: Some(0),
                    local_bind_pose: BoneTransform { translation: Vec3::new(0.0, 0.18, 0.0), ..Default::default() },
                    inverse_bind_matrix: Mat4::IDENTITY,
                },
                Bone {
                    name: "LeftHand".into(),
                    parent: Some(0),
                    local_bind_pose: BoneTransform { translation: Vec3::new(0.0, 0.28, 0.0), ..Default::default() },
                    inverse_bind_matrix: Mat4::IDENTITY,
                },
            ],
        };
        // Unkeyed distal twist helper must follow +50% of hand pronation around forearm +Y axis.
        let mut poses: Vec<BoneTransform> = skel.bones.iter().map(|b| b.local_bind_pose).collect();
        poses[2].rotation = Quat::from_rotation_y(40.0_f32.to_radians());
        apply_twist_and_anatomical_constraints(&skel, &mut poses);
        let tw_angle = poses[1].rotation.angle_between(Quat::IDENTITY).to_degrees();
        assert!(
            (tw_angle - 20.0).abs() < 0.5,
            "Expected +20 deg distal twist follow, got {tw_angle:.2} deg"
        );
        assert!(poses[1].rotation.y > 0.0, "Distal twist sign inverted!");

        // Already-keyed twist helper must NOT be double-twisted.
        let authored = Quat::from_rotation_y(26.0_f32.to_radians());
        poses[1].rotation = authored;
        apply_twist_and_anatomical_constraints(&skel, &mut poses);
        assert!(
            poses[1].rotation.angle_between(authored) < 1e-4,
            "Keyed twist bone was overwritten/double-twisted!"
        );
    }
}
