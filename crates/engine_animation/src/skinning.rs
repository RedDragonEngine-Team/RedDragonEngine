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
        let len = self.real.length();
        if !len.is_finite() || len <= 1e-6 {
            return Self::IDENTITY;
        }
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

/// Zero-allocation volume-preserving Dual Quaternion Skinning (DQS) directly into `out`.
pub fn skin_vertices_dqs_into(mesh: &MeshData, skin_matrices: &[Mat4], out: &mut [Vertex]) {
    let n = out.len().min(mesh.vertices.len());
    if mesh.skin_weights.len() != mesh.vertices.len() || skin_matrices.is_empty() {
        out[..n].copy_from_slice(&mesh.vertices[..n]);
        return;
    }
    let has_secondary = mesh.secondary_skin_weights.len() == mesh.vertices.len();
    let dqs: Vec<(DualQuat, Vec3, bool)> = skin_matrices
        .iter()
        .map(|&m| {
            let det = m.determinant();
            if m.is_finite() && det.is_finite() && det.abs() > 1e-6 {
                let (s, rot, trans) = m.to_scale_rotation_translation();
                let rigid_ok = s.is_finite()
                    && rot.is_finite()
                    && trans.is_finite()
                    && s.min_element() > 0.05
                    && s.max_element() < 2.0
                    && (s.x - s.y).abs() < 0.08
                    && (s.y - s.z).abs() < 0.08;
                (
                    DualQuat::from_rotation_translation(rot, trans),
                    s,
                    rigid_ok,
                )
            } else {
                (DualQuat::IDENTITY, Vec3::ZERO, false)
            }
        })
        .collect();

    for (vi, (dst, (v, sw))) in out[..n]
        .iter_mut()
        .zip(mesh.vertices[..n].iter().zip(mesh.skin_weights[..n].iter()))
        .enumerate()
    {
        let sw2 = has_secondary.then(|| &mesh.secondary_skin_weights[vi]);
        let mut r_sum = Quat::from_xyzw(0.0, 0.0, 0.0, 0.0);
        let mut d_sum = Quat::from_xyzw(0.0, 0.0, 0.0, 0.0);
        let mut s_sum = Vec3::ZERO;
        let mut w_tot = 0.0_f32;
        let mut first_real: Option<Quat> = None;
        let mut use_lbs_fallback = false;

        for slot in [Some(sw), sw2].into_iter().flatten() {
            for k in 0..4 {
                let w = slot.weights[k];
                if w <= 1e-5 {
                    continue;
                }
                let ji = (slot.joints[k] as usize).min(dqs.len() - 1);
                let (dq, sc, rigid_ok) = dqs[ji];
                if !rigid_ok {
                    use_lbs_fallback = true;
                }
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
                s_sum += sc * w;
                w_tot += w;
            }
        }

        if use_lbs_fallback {
            let mut m_sum = Mat4::ZERO;
            let mut w_lbs = 0.0_f32;
            for slot in [Some(sw), sw2].into_iter().flatten() {
                for k in 0..4 {
                    let w = slot.weights[k];
                    if w > 1e-5 {
                        let ji = (slot.joints[k] as usize).min(skin_matrices.len() - 1);
                        m_sum += skin_matrices[ji] * w;
                        w_lbs += w;
                    }
                }
            }
            if w_lbs > 1e-4 {
                let inv_w = 1.0 / w_lbs;
                let mat = m_sum * inv_w;
                let pos = mat.transform_point3(Vec3::from_array(v.position));
                // Use cofactor matrix so normals remain valid under non-uniform or mirrored scales.
                let x = mat.x_axis.truncate();
                let y = mat.y_axis.truncate();
                let z = mat.z_axis.truncate();
                let cof = glam::Mat3::from_cols(y.cross(z), z.cross(x), x.cross(y));
                let raw_n = cof * Vec3::from_array(v.normal);
                let norm = if raw_n.length_squared() > 1e-10 {
                    raw_n.normalize()
                } else {
                    Vec3::Y
                };
                *dst = Vertex {
                    position: pos.to_array(),
                    normal: norm.to_array(),
                    uv: v.uv,
                    color: v.color,
                };
            } else {
                *dst = *v;
            }
            continue;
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
        let scale = if w_tot > 1e-4 { s_sum / w_tot } else { Vec3::ONE };
        let scaled_pos = Vec3::from_array(v.position) * scale;
        let pos = blended.transform_point(scaled_pos);
        let inv_scale_n = Vec3::new(
            v.normal[0] / scale.x.abs().max(1e-4),
            v.normal[1] / scale.y.abs().max(1e-4),
            v.normal[2] / scale.z.abs().max(1e-4),
        );
        let norm = blended.transform_normal(inv_scale_n);
        *dst = Vertex {
            position: pos.to_array(),
            normal: norm.to_array(),
            uv: v.uv,
            color: v.color,
        };
    }
}

/// Volume-preserving Dual Quaternion Skinning (DQS) with antipodal hemisphere alignment.
pub fn apply_dual_quaternion_skinning_vertices(
    mesh: &MeshData,
    skin_matrices: &[Mat4],
) -> Vec<Vertex> {
    if mesh.vertices.is_empty() {
        return Vec::new();
    }
    let mut out = vec![mesh.vertices[0]; mesh.vertices.len()];
    skin_vertices_dqs_into(mesh, skin_matrices, &mut out);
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

/// Summary report produced by `repair_humanoid_torso_shoulder_weights` (`WS22`, `WS74`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SkinWeightRepairReport {
    pub vertices_inspected: usize,
    pub contralateral_leaks_fixed: usize,
    pub midline_torso_rebalanced: usize,
    pub spine2_influenced_before: usize,
    pub spine2_influenced_after: usize,
    pub left_shoulder_influenced_before: usize,
    pub left_shoulder_influenced_after: usize,
    pub right_shoulder_influenced_before: usize,
    pub right_shoulder_influenced_after: usize,
}

/// Repairs auto-rigger (e.g. Meshy/Mixamo) shoulder-to-torso skin weight leakage generically on any humanoid mesh (`WS22`).
///
/// Specifically:
/// 1. Removes contralateral shoulder/arm influence across the sagittal plane (`RightShoulder`/`RightArm` leaking onto `x < -0.015`,
///    or `LeftShoulder`/`LeftArm` leaking onto `x > +0.015` inside the torso column).
/// 2. Smoothly transfers excess shoulder/arm weight near the central sternum/spine column (`|x| < shoulder_x * 0.65`)
///    onto `Spine2` (upper chest) or `Spine1` (mid torso), preventing chest/jacket collapse during overhead swings & punches.
pub fn repair_humanoid_torso_shoulder_weights(
    mesh: &mut MeshData,
    skel: &Skeleton,
) -> SkinWeightRepairReport {
    let mut rep = SkinWeightRepairReport {
        vertices_inspected: mesh.vertices.len(),
        ..Default::default()
    };
    if mesh.skin_weights.len() != mesh.vertices.len() || skel.bones.is_empty() {
        return rep;
    }
    let Some(spine2_idx) = skel.find_socket_bone("Spine2") else {
        return rep;
    };
    let spine1_idx = skel.find_socket_bone("Spine1").unwrap_or(spine2_idx);
    let Some(l_sh_idx) = skel.find_socket_bone("LeftShoulder") else {
        return rep;
    };
    let Some(r_sh_idx) = skel.find_socket_bone("RightShoulder") else {
        return rep;
    };
    let l_arm_idx = skel.find_socket_bone("LeftArm");
    let r_arm_idx = skel.find_socket_bone("RightArm");

    let count_influenced = |weights: &[SkinWeight], target_bone: usize| -> usize {
        weights
            .iter()
            .filter(|sw| {
                (0..4).any(|k| sw.joints[k] as usize == target_bone && sw.weights[k] > 0.05)
            })
            .count()
    };
    rep.spine2_influenced_before = count_influenced(&mesh.skin_weights, spine2_idx);
    rep.left_shoulder_influenced_before = count_influenced(&mesh.skin_weights, l_sh_idx);
    rep.right_shoulder_influenced_before = count_influenced(&mesh.skin_weights, r_sh_idx);

    let bind_poses: Vec<crate::BoneTransform> =
        skel.bones.iter().map(|b| b.local_bind_pose).collect();
    let globals = skel.compute_global_bone_matrices(&bind_poses);
    let pos_of = |bi: usize| globals[bi].transform_point3(Vec3::ZERO);
    let p_spine1 = pos_of(spine1_idx);
    let p_spine2 = pos_of(spine2_idx);
    let p_l_arm = pos_of(l_arm_idx.unwrap_or(l_sh_idx));
    let p_r_arm = pos_of(r_arm_idx.unwrap_or(r_sh_idx));
    let arm_half_span = ((p_l_arm.x.abs() + p_r_arm.x.abs()) * 0.5).max(0.14);
    let l_is_positive_x = p_l_arm.x >= p_r_arm.x;
    let neck_y = skel
        .find_socket_bone("Neck")
        .map(pos_of)
        .map(|p| p.y)
        .unwrap_or(p_spine2.y + 0.22);
    let _hips_y = skel
        .find_socket_bone("Hips")
        .map(pos_of)
        .map(|p| p.y)
        .unwrap_or(p_spine1.y - 0.18);

    let add_bone_weight = |sw: &mut SkinWeight, bone_id: u16, add_w: f32| {
        if add_w <= 1e-6 {
            return;
        }
        if let Some(slot) = (0..4).find(|&k| sw.joints[k] == bone_id && sw.weights[k] > 0.0) {
            sw.weights[slot] += add_w;
            return;
        }
        let min_slot = (0..4)
            .min_by(|&a, &b| {
                sw.weights[a]
                    .partial_cmp(&sw.weights[b])
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .unwrap_or(3);
        sw.joints[min_slot] = bone_id;
        sw.weights[min_slot] = add_w;
    };

    let min_upper_chest_y = p_spine2.y - 0.05;
    for (v, sw) in mesh.vertices.iter().zip(mesh.skin_weights.iter_mut()) {
        let vx = v.position[0];
        let vy = v.position[1];
        // Restrict repair strictly to the upper chest/pectoral band (`vy >= p_spine2.y - 0.05`)
        // and strictly to clavicle/shoulder bones (`LeftShoulder`/`RightShoulder`), never pulling
        // lower sleeve, waist hem, or belt vertices onto the spine.
        if vy < min_upper_chest_y || vy > neck_y + 0.03 || vx.abs() > arm_half_span * 0.85 {
            continue;
        }
        let target_spine = if vy >= p_spine2.y - 0.02 {
            spine2_idx as u16
        } else {
            spine1_idx as u16
        };
        let midline_factor = (1.0 - (vx.abs() / (arm_half_span * 0.62)).clamp(0.0, 1.0)).powi(2);
        let mut transferred = 0.0f32;
        let mut had_contra = false;

        for k in 0..4 {
            let j = sw.joints[k] as usize;
            let w = sw.weights[k];
            if w <= 1e-5 {
                continue;
            }
            let is_left_limb = j == l_sh_idx;
            let is_right_limb = j == r_sh_idx;
            if !is_left_limb && !is_right_limb {
                continue;
            }
            let on_contra_side = if is_left_limb {
                if l_is_positive_x {
                    vx < -0.012
                } else {
                    vx > 0.012
                }
            } else if l_is_positive_x {
                vx > 0.012
            } else {
                vx < -0.012
            };

            if on_contra_side {
                transferred += w;
                sw.weights[k] = 0.0;
                had_contra = true;
            } else if midline_factor > 0.04 {
                let take = w * (midline_factor * 0.78);
                sw.weights[k] -= take;
                transferred += take;
            }
        }

        if transferred > 1e-5 {
            add_bone_weight(sw, target_spine, transferred);
            if had_contra {
                rep.contralateral_leaks_fixed += 1;
            } else {
                rep.midline_torso_rebalanced += 1;
            }
        }
    }

    normalize_skin_weights(&mut mesh.skin_weights, skel.bones.len());
    rep.spine2_influenced_after = count_influenced(&mesh.skin_weights, spine2_idx);
    rep.left_shoulder_influenced_after = count_influenced(&mesh.skin_weights, l_sh_idx);
    rep.right_shoulder_influenced_after = count_influenced(&mesh.skin_weights, r_sh_idx);
    rep
}

/// Deformation quality inspection metrics comparing a posed vertex buffer against bind-pose edge lengths (`WS28`, `WS37`).
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct DeformationInspectionMetrics {
    pub triangle_count: usize,
    pub mean_edge_stretch_ratio: f32,
    pub max_edge_stretch_ratio: f32,
    pub min_edge_compression_ratio: f32,
    pub extreme_stretched_edges: usize,
}

pub fn inspect_mesh_deformation(
    bind_mesh: &MeshData,
    posed_vertices: &[Vertex],
) -> DeformationInspectionMetrics {
    if posed_vertices.len() != bind_mesh.vertices.len() || bind_mesh.indices.len() < 3 {
        return DeformationInspectionMetrics::default();
    }
    let mut sum_ratio = 0.0f32;
    let mut max_ratio = 1.0f32;
    let mut min_ratio = 1.0f32;
    let mut extreme = 0usize;
    let mut edge_cnt = 0usize;

    for tri in bind_mesh.indices.chunks_exact(3) {
        let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if i0 >= posed_vertices.len() || i1 >= posed_vertices.len() || i2 >= posed_vertices.len() {
            continue;
        }
        for (a, b) in [(i0, i1), (i1, i2), (i2, i0)] {
            let b0 = Vec3::from_array(bind_mesh.vertices[a].position);
            let b1 = Vec3::from_array(bind_mesh.vertices[b].position);
            let bind_len = b0.distance(b1);
            if bind_len < 1e-4 {
                continue;
            }
            let p0 = Vec3::from_array(posed_vertices[a].position);
            let p1 = Vec3::from_array(posed_vertices[b].position);
            let ratio = p0.distance(p1) / bind_len;
            sum_ratio += ratio;
            max_ratio = max_ratio.max(ratio);
            min_ratio = min_ratio.min(ratio);
            if !(0.35..=2.35).contains(&ratio) {
                extreme += 1;
            }
            edge_cnt += 1;
        }
    }
    DeformationInspectionMetrics {
        triangle_count: bind_mesh.indices.len() / 3,
        mean_edge_stretch_ratio: if edge_cnt > 0 {
            sum_ratio / edge_cnt as f32
        } else {
            1.0
        },
        max_edge_stretch_ratio: max_ratio,
        min_edge_compression_ratio: min_ratio,
        extreme_stretched_edges: extreme,
    }
}

/// Computes per-vertex RGBA heatmap colors for `selected_bone` (`None` = multi-bone influence count heatmap) (`WS28`).
pub fn compute_skin_weight_heatmap_colors(
    mesh: &MeshData,
    selected_bone: Option<usize>,
) -> Vec<[f32; 4]> {
    mesh.skin_weights
        .iter()
        .map(|sw| {
            let val = if let Some(bi) = selected_bone {
                (0..4)
                    .filter(|&k| sw.joints[k] as usize == bi)
                    .map(|k| sw.weights[k])
                    .sum::<f32>()
                    .clamp(0.0, 1.0)
            } else {
                let active = (0..4).filter(|&k| sw.weights[k] > 0.02).count();
                (active as f32 / 4.0).clamp(0.0, 1.0)
            };
            // Turbo-inspired blue -> cyan -> green -> yellow -> red heatmap
            let r = ((val - 0.5) * 2.0).clamp(0.0, 1.0);
            let g = (1.0 - ((val - 0.5).abs() * 2.0)).clamp(0.0, 1.0);
            let b = ((0.5 - val) * 2.0).clamp(0.0, 1.0);
            [0.12 + 0.88 * r, 0.12 + 0.88 * g, 0.18 + 0.82 * b, 1.0]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dqs_handles_zero_scale_bones_and_secondary_weights_without_nan() {
        let mut mesh = MeshData::cube(1.0);
        mesh.skin_weights = vec![
            SkinWeight {
                joints: [0, 1, 0, 0],
                weights: [0.5, 0.5, 0.0, 0.0],
            };
            mesh.vertices.len()
        ];
        // Include an 8-bone secondary influence on bone 2
        mesh.secondary_skin_weights = vec![
            SkinWeight {
                joints: [2, 0, 0, 0],
                weights: [0.25, 0.0, 0.0, 0.0],
            };
            mesh.vertices.len()
        ];
        // Normal rigid + 8-bone path
        let mats_rigid = [
            Mat4::IDENTITY,
            Mat4::from_translation(Vec3::new(0.0, 0.5, 0.0)),
            Mat4::from_translation(Vec3::new(0.4, 0.0, 0.0)),
        ];
        let out_rigid = apply_dual_quaternion_skinning_vertices(&mesh, &mats_rigid);
        assert_eq!(out_rigid.len(), mesh.vertices.len());
        assert!(out_rigid.iter().all(|v| {
            v.position.iter().all(|f| f.is_finite()) && v.normal.iter().all(|f| f.is_finite())
        }));

        // Bone 1 scaled to zero (simulating hide_head_cockpit): must fall back to LBS cleanly without NaN/panic!
        let mats_zero = [
            Mat4::IDENTITY,
            Mat4::from_scale_rotation_translation(Vec3::ZERO, Quat::IDENTITY, Vec3::new(0.0, 1.6, 0.0)),
            Mat4::IDENTITY,
        ];
        let out_zero = apply_dual_quaternion_skinning_vertices(&mesh, &mats_zero);
        assert!(out_zero.iter().all(|v| {
            v.position.iter().all(|f| f.is_finite()) && v.normal.iter().all(|f| f.is_finite())
        }));
    }
}
