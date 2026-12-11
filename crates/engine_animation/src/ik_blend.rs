//! Generalist IK/FK Platform (Two-Bone Analytic IK, N-Bone FABRIK, Look-At) & Layered/Additive/2D Blending (`engine_animation::ik_blend`).

use crate::BoneTransform;
use glam::{Quat, Vec2, Vec3};
use serde::{Deserialize, Serialize};

// ============================================================================
// 1. ANALYTIC TWO-BONE IK (FEET ON STAIRS, HANDS ON STEERING WHEEL / HANDLES)
// ============================================================================

/// Exact Law-of-Cosines Two-Bone IK returning solved `(mid_pos, end_pos)` in world/model space.
pub fn solve_two_bone_ik(
    root: Vec3,
    mid: Vec3,
    end: Vec3,
    target: Vec3,
    pole_vector: Vec3,
) -> (Vec3, Vec3) {
    let l1 = root.distance(mid).max(1e-4);
    let l2 = mid.distance(end).max(1e-4);
    let to_target = target - root;
    let dist = to_target
        .length()
        .clamp((l1 - l2).abs() + 1e-4, l1 + l2 - 1e-4);
    let dir = to_target.normalize_or_zero();

    // Law of cosines for angle at root
    let cos_a = ((l1 * l1 + dist * dist - l2 * l2) / (2.0 * l1 * dist)).clamp(-1.0, 1.0);
    let sin_a = (1.0 - cos_a * cos_a).max(0.0).sqrt();

    // Bend plane defined by dir and pole_vector
    let pole_dir = (pole_vector - root).normalize_or_zero();
    let bend_axis = (pole_dir - dir * pole_dir.dot(dir)).normalize_or_zero();
    let bend_dir = if bend_axis.length_squared() > 1e-5 {
        bend_axis
    } else {
        dir.any_orthogonal_vector().normalize()
    };

    let solved_mid = root + dir * (l1 * cos_a) + bend_dir * (l1 * sin_a);
    let solved_end = root + dir * dist;
    (solved_mid, solved_end)
}

// ============================================================================
// 2. GENERAL N-BONE FABRIK SOLVER (ROBOT ARMS, QUADRUPEDS, TAILS, TENTACLES)
// ============================================================================

/// Forward And Backward Reaching Inverse Kinematics (FABRIK) for arbitrary N-bone chains.
/// Returns `(iterations_used, final_error_m)`.
pub fn solve_fabrik(
    joints: &mut [Vec3],
    target: Vec3,
    max_iters: usize,
    tolerance_m: f32,
) -> (usize, f32) {
    let n = joints.len();
    if n < 2 {
        return (0, 0.0);
    }
    let lengths: Vec<f32> = joints
        .windows(2)
        .map(|w| w[0].distance(w[1]).max(1e-5))
        .collect();
    let total_len: f32 = lengths.iter().sum();
    let root = joints[0];

    // Target unreachable -> stretch chain straight toward target
    if root.distance(target) >= total_len {
        let dir = (target - root).normalize_or_zero();
        for i in 1..n {
            joints[i] = joints[i - 1] + dir * lengths[i - 1];
        }
        return (1, joints[n - 1].distance(target));
    }

    let mut iters = 0usize;
    for it in 1..=max_iters.max(1) {
        iters = it;
        if joints[n - 1].distance(target) <= tolerance_m {
            break;
        }
        // Backward pass (end -> root)
        joints[n - 1] = target;
        for i in (0..n - 1).rev() {
            let d = (joints[i] - joints[i + 1]).normalize_or_zero();
            joints[i] = joints[i + 1] + d * lengths[i];
        }
        // Forward pass (root -> end)
        joints[0] = root;
        for i in 1..n {
            let d = (joints[i] - joints[i - 1]).normalize_or_zero();
            joints[i] = joints[i - 1] + d * lengths[i - 1];
        }
    }
    (iters, joints[n - 1].distance(target))
}

/// Anatomically clamped Look-At rotation solver (head/eyes tracking a target).
pub fn solve_look_at(origin: Vec3, target: Vec3, max_yaw_deg: f32, max_pitch_deg: f32) -> Quat {
    let d = (target - origin).normalize_or_zero();
    if d.length_squared() < 1e-6 {
        return Quat::IDENTITY;
    }
    let yaw =
        d.x.atan2(d.z)
            .clamp(-max_yaw_deg.to_radians(), max_yaw_deg.to_radians());
    let pitch = (-d.y.clamp(-1.0, 1.0).asin())
        .clamp(-max_pitch_deg.to_radians(), max_pitch_deg.to_radians());
    Quat::from_euler(glam::EulerRot::YXZ, yaw, pitch, 0.0)
}

// ============================================================================
// 3. LAYERED PER-BONE BLENDING, ADDITIVE BLENDING & 2D BLEND SPACE
// ============================================================================

/// Per-bone weight mask (`0.0` = base layer, `1.0` = override layer) enabling simultaneous
/// lower-body locomotion + upper-body wave/aim + head look-at without creating combinatoric clips!
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BoneMask {
    pub weights: Vec<f32>,
}

impl BoneMask {
    pub fn uniform(bone_count: usize, weight: f32) -> Self {
        Self {
            weights: vec![weight.clamp(0.0, 1.0); bone_count],
        }
    }
}

pub fn blend_poses_layered(
    base: &[BoneTransform],
    overlay: &[BoneTransform],
    mask: &BoneMask,
    layer_alpha: f32,
) -> Vec<BoneTransform> {
    let n = base.len().min(overlay.len());
    let a = layer_alpha.clamp(0.0, 1.0);
    (0..n)
        .map(|i| {
            let w = (mask.weights.get(i).copied().unwrap_or(0.0) * a).clamp(0.0, 1.0);
            base[i].lerp(overlay[i], w)
        })
        .collect()
}

pub fn blend_poses_additive(
    base: &[BoneTransform],
    additive_delta: &[BoneTransform],
    weight: f32,
) -> Vec<BoneTransform> {
    let n = base.len().min(additive_delta.len());
    let w = weight.clamp(0.0, 1.0);
    (0..n)
        .map(|i| BoneTransform {
            translation: base[i].translation + additive_delta[i].translation * w,
            rotation: (base[i].rotation * Quat::IDENTITY.slerp(additive_delta[i].rotation, w))
                .normalize(),
            scale: base[i].scale,
        })
        .collect()
}

/// 2D Blend Space (e.g., `(strafe_x, speed_y)` -> inverse-distance normalized weights across clips).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlendSpace2D {
    pub samples: Vec<(String, Vec2)>,
}

impl BlendSpace2D {
    pub fn evaluate_weights(&self, param: Vec2) -> Vec<(String, f32)> {
        if self.samples.is_empty() {
            return Vec::new();
        }
        let mut raw = Vec::with_capacity(self.samples.len());
        let mut sum = 0.0f32;
        for (name, pt) in &self.samples {
            let d = param.distance(*pt);
            if d < 1e-4 {
                return vec![(name.clone(), 1.0)];
            }
            let w = 1.0 / (d * d);
            raw.push((name.clone(), w));
            sum += w;
        }
        raw.into_iter()
            .map(|(n, w)| (n, w / sum.max(1e-6)))
            .collect()
    }
}
