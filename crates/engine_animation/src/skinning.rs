//! Skeleton Validation, Volume-Preserving Dual Quaternion Skinning (DQS), Morph Targets & Weight Normalization (`engine_animation::skinning`).

use crate::Skeleton;
use anyhow::{bail, Result};
use engine_core::mesh::{MeshData, SkinWeight, Vertex};
use glam::{Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};

/// Validates a `Skeleton` for hierarchy cycles, out-of-range parents, NaN/Inf transforms, and zero scales.
pub fn validate_skeleton(skel: &Skeleton) -> Result<()> {
    let n = skel.bones.len();
    for (i, b) in skel.bones.iter().enumerate() {
        if !b.local_bind_pose.translation.is_finite()
            || !b.local_bind_pose.rotation.is_finite()
            || !b.local_bind_pose.scale.is_finite()
        {
            bail!("Bone '{}' ({}) has non-finite bind transform", b.name, i);
        }
        if b.local_bind_pose.scale.x.abs() < 1e-6
            || b.local_bind_pose.scale.y.abs() < 1e-6
            || b.local_bind_pose.scale.z.abs() < 1e-6
        {
            bail!("Bone '{}' ({}) has degenerate zero scale", b.name, i);
        }
        // Cycle detection via parent walk
        let mut cur = b.parent;
        let mut steps = 0usize;
        while let Some(p) = cur {
            if p >= n {
                bail!("Bone '{}' ({}) has out-of-range parent {}", b.name, i, p);
            }
            if p == i || steps > n {
                bail!("Hierarchy cycle detected at bone '{}' ({})", b.name, i);
            }
            cur = skel.bones[p].parent;
            steps += 1;
        }
    }
    Ok(())
}

/// Unit Dual Quaternion `(real, dual)` for volume-preserving rigid transformations (eliminates candy-wrapper collapse!).
#[derive(Debug, Clone, Copy)]
pub struct DualQuat {
    pub real: Quat,
    pub dual: Quat,
}

impl DualQuat {
    pub const IDENTITY: Self = Self {
        real: Quat::IDENTITY,
        dual: Quat::from_xyzw(0.0, 0.0, 0.0, 0.0),
    };

    pub fn from_rotation_translation(rot: Quat, t: Vec3) -> Self {
        let r = rot.normalize();
        let tq = Quat::from_xyzw(t.x, t.y, t.z, 0.0);
        let d = (tq * r) * 0.5;
        Self { real: r, dual: d }
    }

    pub fn from_mat4(m: Mat4) -> Self {
        let (_s, rot, trans) = m.to_scale_rotation_translation();
        Self::from_rotation_translation(rot, trans)
    }

    pub fn normalize(self) -> Self {
        let len = self.real.length().max(1e-6);
        let inv = 1.0 / len;
        let r = self.real * inv;
        let d = self.dual * inv;
        // Enforce orthogonality: real · dual == 0
        let dot = r.dot(d);
        Self {
            real: r,
            dual: Quat::from_xyzw(
                d.x - r.x * dot,
                d.y - r.y * dot,
                d.z - r.z * dot,
                d.w - r.w * dot,
            ),
        }
    }

    pub fn transform_point(self, p: Vec3) -> Vec3 {
        let r = self.real;
        let d = self.dual;
        let t = (d * r.conjugate()) * 2.0;
        r * p + Vec3::new(t.x, t.y, t.z)
    }

    pub fn transform_normal(self, n: Vec3) -> Vec3 {
        (self.real * n).normalize_or_zero()
    }
}

/// Volume-preserving Dual Quaternion Skinning (DQS) with antipodal hemisphere alignment.
pub fn apply_dual_quaternion_skinning_vertices(
    mesh: &MeshData,
    skin_matrices: &[Mat4],
) -> Vec<Vertex> {
    if mesh.skin_weights.len() != mesh.vertices.len() || skin_matrices.is_empty() {
        return mesh.vertices.clone();
    }
    let dqs: Vec<DualQuat> = skin_matrices
        .iter()
        .map(|&m| DualQuat::from_mat4(m))
        .collect();
    let mut out = Vec::with_capacity(mesh.vertices.len());

    for (v, sw) in mesh.vertices.iter().zip(mesh.skin_weights.iter()) {
        let mut r_sum = Quat::from_xyzw(0.0, 0.0, 0.0, 0.0);
        let mut d_sum = Quat::from_xyzw(0.0, 0.0, 0.0, 0.0);
        let mut first_real: Option<Quat> = None;

        for k in 0..4 {
            let w = sw.weights[k];
            if w <= 1e-5 {
                continue;
            }
            let ji = (sw.joints[k] as usize).min(dqs.len() - 1);
            let dq = dqs[ji];
            // Antipodal sign alignment prevents shortest-path cancellation at 180° twists!
            let sign = match first_real {
                Some(ref r0) if r0.dot(dq.real) < 0.0 => -1.0,
                None => {
                    first_real = Some(dq.real);
                    1.0
                }
                _ => 1.0,
            };
            let ws = w * sign;
            r_sum = Quat::from_xyzw(
                r_sum.x + dq.real.x * ws,
                r_sum.y + dq.real.y * ws,
                r_sum.z + dq.real.z * ws,
                r_sum.w + dq.real.w * ws,
            );
            d_sum = Quat::from_xyzw(
                d_sum.x + dq.dual.x * ws,
                d_sum.y + dq.dual.y * ws,
                d_sum.z + dq.dual.z * ws,
                d_sum.w + dq.dual.w * ws,
            );
        }

        let blended = if first_real.is_some() {
            DualQuat {
                real: r_sum,
                dual: d_sum,
            }
            .normalize()
        } else {
            DualQuat::IDENTITY
        };
        let pos = blended.transform_point(Vec3::from_array(v.position));
        let norm = blended.transform_normal(Vec3::from_array(v.normal));
        out.push(Vertex {
            position: pos.to_array(),
            normal: norm.to_array(),
            uv: v.uv,
            color: v.color,
        });
    }
    out
}

/// Morph Target / Blend Shape delta (facial expressions, corrective pose-space shapes).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MorphTarget {
    pub name: String,
    pub position_deltas: Vec<[f32; 3]>,
    pub normal_deltas: Vec<[f32; 3]>,
}

/// Applies weighted morph targets in-place (combinable before LBS/DQS skeletal skinning).
pub fn apply_morph_targets(vertices: &mut [Vertex], targets: &[MorphTarget], weights: &[f32]) {
    for (target, &w) in targets.iter().zip(weights.iter()) {
        if w.abs() < 1e-4 {
            continue;
        }
        let n = vertices.len().min(target.position_deltas.len());
        for i in 0..n {
            let dp = target.position_deltas[i];
            vertices[i].position[0] += dp[0] * w;
            vertices[i].position[1] += dp[1] * w;
            vertices[i].position[2] += dp[2] * w;
            if i < target.normal_deltas.len() {
                let dn = target.normal_deltas[i];
                let nn = Vec3::new(
                    vertices[i].normal[0] + dn[0] * w,
                    vertices[i].normal[1] + dn[1] * w,
                    vertices[i].normal[2] + dn[2] * w,
                )
                .normalize_or_zero();
                vertices[i].normal = nn.to_array();
            }
        }
    }
}

/// Normalizes skin weights so every vertex sums strictly to `1.0` with finite non-negative influences.
pub fn normalize_skin_weights(weights: &mut [SkinWeight], bone_count: usize) {
    let max_j = bone_count.saturating_sub(1) as u16;
    for sw in weights {
        let mut sum = 0.0f32;
        for k in 0..4 {
            sw.joints[k] = sw.joints[k].min(max_j);
            if !sw.weights[k].is_finite() || sw.weights[k] < 0.0 {
                sw.weights[k] = 0.0;
            }
            sum += sw.weights[k];
        }
        if sum > 1e-6 {
            let inv = 1.0 / sum;
            for w in &mut sw.weights {
                *w *= inv;
            }
        } else {
            sw.weights = [1.0, 0.0, 0.0, 0.0];
        }
    }
}
