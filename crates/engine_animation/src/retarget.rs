//! Semantic Cross-Skeleton Animation Retargeting & Interoperable BVH Export/Import (`engine_animation::retarget`).

use crate::{AnimationClip, Bone, BoneTransform, Keyframe, Skeleton};
use anyhow::{bail, Result};
use glam::{EulerRot, Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SemanticJoint {
    Root,
    Hips,
    Spine,
    Chest,
    UpperChest,
    LeftClavicle,
    RightClavicle,
    LeftToe,
    RightToe,
    Jaw,
    LeftEye,
    RightEye,
    Neck,
    Head,
    LeftUpperArm,
    LeftForearm,
    LeftHand,
    RightUpperArm,
    RightForearm,
    RightHand,
    LeftThigh,
    LeftShin,
    LeftFoot,
    RightThigh,
    RightShin,
    RightFoot,
}

/// Automatic semantic classifier supporting Mixamo (`mixamorig:*`), Unreal Mannequin/Manny (`pelvis`, `thigh_l`),
/// Unity Humanoid, and Blender Rigify bone names!
pub fn classify_semantic_joint(bone_name: &str) -> Option<SemanticJoint> {
    let n = bone_name.rsplit([':', '|']).next()?.to_ascii_lowercase();
    // Auxiliary deformation joints only match by unique normalized name.
    if n.contains("twist") || n.contains("roll") || n.ends_with("end") {
        return None;
    }
    // Finger and thumb joints contain "hand" in Mixamo/Blender names, but must
    // never collapse onto the wrist when semantic fallback is used.
    if [
        "thumb", "index", "middle", "ring", "pinky", "little", "finger",
    ]
    .iter()
    .any(|part| n.contains(part))
    {
        return None;
    }
    let is_left =
        n.contains("left") || n.ends_with("_l") || n.ends_with(".l") || n.starts_with("l_");
    let is_right =
        n.contains("right") || n.ends_with("_r") || n.ends_with(".r") || n.starts_with("r_");

    let sided = |left, right| match (is_left, is_right) {
        (true, false) => Some(left),
        (false, true) => Some(right),
        _ => None,
    };
    if n == "root" {
        return Some(SemanticJoint::Root);
    }
    if n.contains("shoulder") || n.contains("clavicle") || n.contains("collar") {
        return sided(SemanticJoint::LeftClavicle, SemanticJoint::RightClavicle);
    }
    if n.contains("toe") || n.starts_with("ball_") {
        return sided(SemanticJoint::LeftToe, SemanticJoint::RightToe);
    }
    if n.contains("eye") && !n.contains("lid") && !n.contains("brow") {
        return sided(SemanticJoint::LeftEye, SemanticJoint::RightEye);
    }
    if n == "jaw" {
        return Some(SemanticJoint::Jaw);
    }
    if n.contains("upperchest") || n.contains("upper_chest") || n == "spine_03" {
        return Some(SemanticJoint::UpperChest);
    }
    if n.contains("hip") || n.contains("pelvis") {
        return Some(SemanticJoint::Hips);
    }
    if n.contains("head")
        && !n.contains("end")
        && !n.contains("front")
        && !n.contains("top")
        && !n.contains("tip")
    {
        return Some(SemanticJoint::Head);
    }
    if n.contains("neck") {
        return Some(SemanticJoint::Neck);
    }
    if n.contains("chest") || n.contains("spine2") || n.contains("spine_02") {
        return Some(SemanticJoint::Chest);
    }
    if n.contains("spine") {
        return Some(SemanticJoint::Spine);
    }
    if n.contains("lowerarm") || n.contains("lower_arm") || n.contains("forearm") {
        return sided(SemanticJoint::LeftForearm, SemanticJoint::RightForearm);
    }
    if n.contains("arm") && !n.contains("fore") {
        if is_left {
            return Some(SemanticJoint::LeftUpperArm);
        }
        if is_right {
            return Some(SemanticJoint::RightUpperArm);
        }
    }
    if n.contains("hand") {
        if is_left {
            return Some(SemanticJoint::LeftHand);
        }
        if is_right {
            return Some(SemanticJoint::RightHand);
        }
    }
    if n.contains("upleg") || n.contains("upperleg") || n.contains("upper_leg") || n.contains("thigh") {
        if is_left {
            return Some(SemanticJoint::LeftThigh);
        }
        if is_right {
            return Some(SemanticJoint::RightThigh);
        }
    }
    if n.contains("leg") || n.contains("shin") || n.contains("calf") {
        if is_left {
            return Some(SemanticJoint::LeftShin);
        }
        if is_right {
            return Some(SemanticJoint::RightShin);
        }
    }
    if n.contains("foot") || n.contains("ankle") {
        if is_left {
            return Some(SemanticJoint::LeftFoot);
        }
        if is_right {
            return Some(SemanticJoint::RightFoot);
        }
    }
    None
}

/// Retargeting mapping between source bone indices and target bone indices + proportional root height ratio.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RetargetProfile {
    pub bone_map: HashMap<usize, usize>, // src_idx -> dst_idx
    pub root_height_scale: f32,
}

impl RetargetProfile {
    pub fn build_auto(src: &Skeleton, dst: &Skeleton) -> Self {
        let mut target_by_name: HashMap<String, Option<usize>> = HashMap::new();
        for (i, b) in dst.bones.iter().enumerate() {
            let key = normalized_bone_key(&b.name);
            target_by_name
                .entry(key)
                .and_modify(|index| *index = None)
                .or_insert(Some(i));
        }
        let mut source_name_counts = HashMap::new();
        for bone in &src.bones {
            *source_name_counts
                .entry(normalized_bone_key(&bone.name))
                .or_insert(0usize) += 1;
        }
        let mut bone_map = HashMap::new();
        let mut used_targets = HashSet::new();
        let mut src_hip_y = 1.0f32;
        let mut dst_hip_y = 1.0f32;

        let src_bind_pose: Vec<BoneTransform> =
            src.bones.iter().map(|b| b.local_bind_pose).collect();
        let src_bind_globals = src.compute_global_bone_matrices(&src_bind_pose);
        let dst_bind_pose: Vec<BoneTransform> =
            dst.bones.iter().map(|b| b.local_bind_pose).collect();
        let dst_bind_globals = dst.compute_global_bone_matrices(&dst_bind_pose);

        // Exact normalized names take precedence. This preserves distinct spine,
        // hand, finger, and twist bones instead of collapsing them by category.
        for (si, sb) in src.bones.iter().enumerate() {
            let key = normalized_bone_key(&sb.name);
            if source_name_counts.get(&key) == Some(&1) {
                if let Some(Some(di)) = target_by_name.get(&key) {
                    bone_map.insert(si, *di);
                    used_targets.insert(*di);
                    if classify_semantic_joint(&sb.name) == Some(SemanticJoint::Hips) {
                        src_hip_y = src_bind_globals[si].w_axis.y.abs().max(0.05);
                        dst_hip_y = dst_bind_globals[*di].w_axis.y.abs().max(0.05);
                    }
                }
            }
        }

        // Semantic fallback is only safe when a category has exactly one
        // unmapped source and target. Ambiguous categories are left unmapped
        // rather than silently overwriting one animated track with another.
        let mut source_by_semantic: HashMap<SemanticJoint, Vec<usize>> = HashMap::new();
        let mut target_by_semantic: HashMap<SemanticJoint, Vec<usize>> = HashMap::new();
        for (si, bone) in src.bones.iter().enumerate() {
            if bone_map.contains_key(&si) {
                continue;
            }
            if let Some(joint) = classify_semantic_joint(&bone.name) {
                source_by_semantic.entry(joint).or_default().push(si);
            }
        }
        for (di, bone) in dst.bones.iter().enumerate() {
            if used_targets.contains(&di) {
                continue;
            }
            if let Some(joint) = classify_semantic_joint(&bone.name) {
                target_by_semantic.entry(joint).or_default().push(di);
            }
        }
        for (joint, sources) in source_by_semantic {
            let Some(targets) = target_by_semantic.get(&joint) else {
                continue;
            };
            if sources.len() != 1 || targets.len() != 1 {
                continue;
            }
            let si = sources[0];
            let di = targets[0];
            bone_map.insert(si, di);
            used_targets.insert(di);
            if joint == SemanticJoint::Hips {
                src_hip_y = src_bind_globals[si].w_axis.y.abs().max(0.05);
                dst_hip_y = dst_bind_globals[di].w_axis.y.abs().max(0.05);
            }
        }

        // Bone names such as `LeftLeg` are ambiguous across common rigs: they
        // can denote the thigh on one skeleton and the shin on another. When
        // both sides contain a complete foot chain, hierarchy is stronger
        // evidence than the shared label, so align the three connected joints.
        for (thigh_joint, shin_joint, foot_joint) in [
            (
                SemanticJoint::LeftThigh,
                SemanticJoint::LeftShin,
                SemanticJoint::LeftFoot,
            ),
            (
                SemanticJoint::RightThigh,
                SemanticJoint::RightShin,
                SemanticJoint::RightFoot,
            ),
        ] {
            let Some(source_chain) = unique_leg_chain(src, foot_joint) else {
                continue;
            };
            let Some(target_chain) = unique_leg_chain(dst, foot_joint) else {
                continue;
            };
            let source_indices = [source_chain.0, source_chain.1, source_chain.2];
            let target_indices = [target_chain.0, target_chain.1, target_chain.2];
            if source_indices.iter().copied().collect::<HashSet<_>>().len() != 3
                || target_indices.iter().copied().collect::<HashSet<_>>().len() != 3
                || classify_semantic_joint(&dst.bones[target_chain.0].name) != Some(thigh_joint)
                || classify_semantic_joint(&dst.bones[target_chain.1].name) != Some(shin_joint)
            {
                continue;
            }
            for source_index in source_indices {
                bone_map.remove(&source_index);
            }
            bone_map.retain(|_, target_index| !target_indices.contains(target_index));
            for (source_index, target_index) in source_indices.into_iter().zip(target_indices) {
                bone_map.insert(source_index, target_index);
            }
        }

        // Align torso spine chain topologically from Hips -> ... -> Neck so rigs with
        // inverted naming (`Spine02 -> Spine01 -> Spine`) or fewer spine bones (`Spine1` only)
        // receive accurate cumulative torso orientation instead of label-mismatched twisting.
        align_spine_chain(src, dst, &mut bone_map);

        Self {
            bone_map,
            root_height_scale: (dst_hip_y / src_hip_y).clamp(0.25, 4.0),
        }
    }
}

fn unique_spine_chain(skeleton: &Skeleton) -> Option<(usize, Vec<usize>, usize)> {
    let mut hips_iter = skeleton
        .bones
        .iter()
        .enumerate()
        .filter(|(_, b)| classify_semantic_joint(&b.name) == Some(SemanticJoint::Hips));
    let (hips_idx, _) = hips_iter.next()?;
    if hips_iter.next().is_some() {
        return None;
    }
    let mut neck_iter = skeleton
        .bones
        .iter()
        .enumerate()
        .filter(|(_, b)| classify_semantic_joint(&b.name) == Some(SemanticJoint::Neck));
    let (neck_idx, _) = neck_iter.next()?;
    if neck_iter.next().is_some() {
        return None;
    }
    let mut spines_top_down = Vec::new();
    let mut cur = skeleton.bones[neck_idx].parent;
    let mut steps = 0usize;
    while let Some(p) = cur {
        if p == hips_idx {
            spines_top_down.reverse();
            return Some((hips_idx, spines_top_down, neck_idx));
        }
        spines_top_down.push(p);
        cur = skeleton.bones[p].parent;
        steps += 1;
        if steps > skeleton.bones.len() {
            return None;
        }
    }
    None
}

fn align_spine_chain(src: &Skeleton, dst: &Skeleton, bone_map: &mut HashMap<usize, usize>) {
    let Some((src_hips, src_spines, src_neck)) = unique_spine_chain(src) else {
        return;
    };
    let Some((dst_hips, dst_spines, dst_neck)) = unique_spine_chain(dst) else {
        return;
    };
    // Enforce exact Hips & Neck endpoint correspondence
    bone_map.insert(src_hips, dst_hips);
    bone_map.insert(src_neck, dst_neck);
    if src_spines.is_empty() || dst_spines.is_empty() {
        return;
    }
    for &si in &src_spines {
        bone_map.remove(&si);
    }
    bone_map.retain(|_, di| !dst_spines.contains(di));

    if src_spines.len() == dst_spines.len() {
        for (si, di) in src_spines.into_iter().zip(dst_spines) {
            bone_map.insert(si, di);
        }
    } else if dst_spines.len() == 1 {
        // Single-spine rig (e.g. 51-bone SmartRig with only `Spine1`): map top chest (`Spine2`)
        // so world-space retargeting transfers full cumulative pelvis->chest lean/twist.
        bone_map.insert(*src_spines.last().unwrap(), dst_spines[0]);
    } else if dst_spines.len() == 2 {
        bone_map.insert(src_spines[0], dst_spines[0]);
        bone_map.insert(*src_spines.last().unwrap(), dst_spines[1]);
    } else {
        for (i, &di) in dst_spines.iter().enumerate() {
            let si = src_spines[(i * (src_spines.len() - 1)) / (dst_spines.len() - 1)];
            bone_map.insert(si, di);
        }
    }
}

fn unique_leg_chain(
    skeleton: &Skeleton,
    foot_joint: SemanticJoint,
) -> Option<(usize, usize, usize)> {
    let mut feet = skeleton
        .bones
        .iter()
        .enumerate()
        .filter(|(_, bone)| classify_semantic_joint(&bone.name) == Some(foot_joint));
    let (foot_index, _) = feet.next()?;
    if feet.next().is_some() {
        return None;
    }
    let shin_index = skeleton.bones[foot_index].parent?;
    let thigh_index = skeleton.bones[shin_index].parent?;
    Some((thigh_index, shin_index, foot_index))
}

fn normalized_bone_key(name: &str) -> String {
    name.rsplit([':', '|'])
        .next()
        .unwrap_or(name)
        .chars()
        .filter(|character| character.is_ascii_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn is_limb_alignment_bone(bone_name: &str) -> bool {
    let lower = bone_name.to_ascii_lowercase();
    if lower.contains("shoulder") || lower.contains("clavicle") || lower.contains("toe") {
        return true;
    }
    matches!(
        classify_semantic_joint(bone_name),
        Some(
            SemanticJoint::LeftUpperArm
                | SemanticJoint::LeftForearm
                | SemanticJoint::LeftHand
                | SemanticJoint::RightUpperArm
                | SemanticJoint::RightForearm
                | SemanticJoint::RightHand
                | SemanticJoint::LeftThigh
                | SemanticJoint::LeftShin
                | SemanticJoint::LeftFoot
                | SemanticJoint::RightThigh
                | SemanticJoint::RightShin
                | SemanticJoint::RightFoot
        )
    )
}

fn dst_bone_depth(dst: &Skeleton, mut idx: usize) -> usize {
    let mut depth = 0usize;
    let max_steps = dst.bones.len();
    while let Some(p) = dst.bones.get(idx).and_then(|b| b.parent) {
        if p == idx || depth >= max_steps {
            break;
        }
        idx = p;
        depth += 1;
    }
    depth
}

/// Retargets `src_clip` onto `dst` skeleton using world-space pose-aligned rotation transfer
/// (cleanly bridging T-pose vs A-pose rest postures and mismatched local joint axes) and world-scaled root motion.
pub fn retarget_clip(
    src_clip: &AnimationClip,
    src: &Skeleton,
    dst: &Skeleton,
    profile: &RetargetProfile,
) -> AnimationClip {
    let src_bind_pose: Vec<BoneTransform> = src.bones.iter().map(|b| b.local_bind_pose).collect();
    let src_bind_globals = src.compute_global_bone_matrices(&src_bind_pose);
    let dst_bind_pose: Vec<BoneTransform> = dst.bones.iter().map(|b| b.local_bind_pose).collect();
    let dst_bind_globals = dst.compute_global_bone_matrices(&dst_bind_pose);

    let g_src_bind_rot: Vec<Quat> = src_bind_globals
        .iter()
        .map(|m| m.to_scale_rotation_translation().1.normalize())
        .collect();
    let p_src_bind: Vec<Vec3> = src_bind_globals.iter().map(|m| m.w_axis.truncate()).collect();
    let g_dst_bind_rot: Vec<Quat> = dst_bind_globals
        .iter()
        .map(|m| m.to_scale_rotation_translation().1.normalize())
        .collect();
    let p_dst_bind: Vec<Vec3> = dst_bind_globals.iter().map(|m| m.w_axis.truncate()).collect();

    let mut all_mapped: Vec<(usize, usize)> = profile
        .bone_map
        .iter()
        .filter(|(&si, &di)| si < src.bones.len() && di < dst.bones.len())
        .map(|(&si, &di)| (si, di))
        .collect();
    all_mapped.sort_by_key(|&(_, di)| dst_bone_depth(dst, di));

    // Precompute bind limb-direction alignment (e.g. lifting A-pose target arms/legs into T-pose source reference frame)
    let mut r_align = vec![Quat::IDENTITY; dst.bones.len()];
    for &(si, di) in &all_mapped {
        if !is_limb_alignment_bone(&dst.bones[di].name) {
            continue;
        }
        // Foot-to-toe vectors vary steeply with ankle height and heel/boot thickness
        // (e.g. -49 deg on boots vs -31 deg on Mixamo Y-bot). Inherit the shin's alignment
        // rather than pitching flat bind-pose boots upward onto the source ankle-to-toe angle.
        let lower_dst = dst.bones[di].name.to_ascii_lowercase();
        if lower_dst.contains("foot") || lower_dst.contains("ankle") || lower_dst.contains("toe") {
            if let Some(parent_di) = dst.bones[di].parent {
                r_align[di] = r_align[parent_di];
            }
            continue;
        }
        let mapped_children: Vec<(usize, usize)> = src
            .bones
            .iter()
            .enumerate()
            .filter(|(_, sb)| sb.parent == Some(si))
            .filter_map(|(sc, _)| {
                let &dc = profile.bone_map.get(&sc)?;
                (dst.bones.get(dc)?.parent == Some(di)).then_some((sc, dc))
            })
            .collect();

        if mapped_children.len() == 1 {
            let (sc, dc) = mapped_children[0];
            let v_src = p_src_bind[sc] - p_src_bind[si];
            let v_dst = p_dst_bind[dc] - p_dst_bind[di];
            if v_src.length() > 1e-3 && v_dst.length() > 1e-3 {
                let dir_s = v_src.normalize();
                let dir_d = v_dst.normalize();
                let mut align_q = if dir_d.dot(dir_s) <= -0.98 {
                    let ortho = dir_d.any_orthogonal_vector().normalize_or_zero();
                    if ortho.length_squared() > 0.5 {
                        Quat::from_axis_angle(ortho, std::f32::consts::PI)
                    } else {
                        Quat::IDENTITY
                    }
                } else {
                    Quat::from_rotation_arc(dir_d, dir_s).normalize()
                };
                if dir_d.dot(dir_s) < 0.26 {
                    if let Some((sgc, dgc)) = src
                        .bones
                        .iter()
                        .enumerate()
                        .find(|(_, sb)| sb.parent == Some(sc))
                        .and_then(|(sgc, _)| {
                            let &dgc = profile.bone_map.get(&sgc)?;
                            (dst.bones.get(dgc)?.parent == Some(dc)).then_some((sgc, dgc))
                        })
                    {
                        let v_src_child = p_src_bind[sgc] - p_src_bind[sc];
                        let v_dst_child = p_dst_bind[dgc] - p_dst_bind[dc];
                        let n_src = dir_s.cross(v_src_child);
                        let n_dst = (align_q * dir_d).cross(align_q * v_dst_child);
                        if n_src.length() > 1e-3 && n_dst.length() > 1e-3 {
                            let ns = n_src.normalize();
                            let nd = n_dst.normalize();
                            let twist = if nd.dot(ns) < -0.999 {
                                Quat::from_axis_angle(dir_s, std::f32::consts::PI)
                            } else {
                                Quat::from_rotation_arc(nd, ns)
                            };
                            if twist.is_finite() {
                                align_q = (twist * align_q).normalize();
                            }
                        }
                    }
                }
                r_align[di] = align_q;
            }
        } else if mapped_children.is_empty() {
            // Leaf limb joints without mapped finger/toe children (e.g. 24-bone `LeftHand`/`RightHand`)
            // inherit their limb parent's rest alignment so wrists/ankles stay anatomically straight!
            if let Some(parent_di) = dst.bones[di].parent {
                r_align[di] = r_align[parent_di];
            }
        }
    }

    let mut offset_q = vec![Quat::IDENTITY; dst.bones.len()];
    for &(si, di) in &all_mapped {
        offset_q[di] = (g_src_bind_rot[si].inverse() * r_align[di] * g_dst_bind_rot[di]).normalize();
    }

    let (_, dst_root_rot, _) = dst.root_transform.to_scale_rotation_translation();
    let dst_root_rot = dst_root_rot.normalize();
    let mut animated_mapped: Vec<(usize, usize)> = all_mapped
        .into_iter()
        .filter(|(si, _)| src_clip.tracks.contains_key(si))
        .collect();
    animated_mapped.sort_by_key(|&(_, di)| dst_bone_depth(dst, di));

    let mut retargeted = AnimationClip {
        name: format!("{}_Retargeted_{}", src_clip.name, dst.name),
        duration: src_clip.duration,
        looping: src_clip.looping,
        tracks: HashMap::new(),
        notifies: src_clip.notifies.clone(),
    };
    let mut src_pose_buf: Vec<BoneTransform> = Vec::new();

    for (src_bone_idx, dst_idx) in animated_mapped {
        let Some(src_kfs) = src_clip.tracks.get(&src_bone_idx) else {
            continue;
        };
        let dst_bind = dst.bones[dst_idx].local_bind_pose;
        let transfers_motion = dst.bones[dst_idx].parent.is_none()
            || classify_semantic_joint(&dst.bones[dst_idx].name) == Some(SemanticJoint::Hips);

        // Build ancestor chain from root down to `dst_idx`'s immediate parent
        let mut ancestors = Vec::new();
        let mut cur_p = dst.bones[dst_idx].parent;
        let max_steps = dst.bones.len();
        while let Some(p) = cur_p {
            if ancestors.len() >= max_steps {
                break;
            }
            ancestors.push(p);
            cur_p = dst.bones[p].parent;
        }
        ancestors.reverse();

        let mut keyframes = Vec::with_capacity(src_kfs.len());
        let mut prev_dst_rot: Option<Quat> = None;
        for kf in src_kfs {
            src_clip.sample_pose_into(kf.time, src, &mut src_pose_buf);
            let src_globals = src.compute_global_bone_matrices(&src_pose_buf);
            let raw_src_q = src_globals[src_bone_idx].to_scale_rotation_translation().1;
            let g_src_anim = if raw_src_q.is_finite() && raw_src_q.length_squared() > 1e-8 {
                raw_src_q.normalize()
            } else {
                g_src_bind_rot[src_bone_idx]
            };
            let g_dst_desired = (g_src_anim * offset_q[dst_idx]).normalize();

            let mut g_dst_parent = dst_root_rot;
            let mut parent_matrix = dst.root_transform;
            for &anc in &ancestors {
                let local = retargeted.sample_bone(anc, kf.time, dst.bones[anc].local_bind_pose);
                g_dst_parent = (g_dst_parent * local.rotation).normalize();
                if transfers_motion {
                    parent_matrix *= local.to_mat4();
                }
            }
            let raw_dst_rot = g_dst_parent.inverse() * g_dst_desired;
            let mut dst_rot = if raw_dst_rot.is_finite() && raw_dst_rot.length_squared() > 1e-8 {
                raw_dst_rot.normalize()
            } else {
                dst_bind.rotation
            };
            // Enforce shortest-arc hemisphere continuity across consecutive keyframes to prevent slerp flips.
            if let Some(pq) = prev_dst_rot {
                if dst_rot.dot(pq) < 0.0 {
                    dst_rot = -dst_rot;
                }
            }
            prev_dst_rot = Some(dst_rot);

            // Imported armatures can sit above Hips. Convert the desired model-space
            // position through the animated parent exactly once, including its unit scale.
            let dst_trans = if transfers_motion && parent_matrix.determinant().abs() > 1e-12 {
                let src_world_pos = src_globals[src_bone_idx].w_axis.truncate();
                let dst_world_pos = p_dst_bind[dst_idx]
                    + (src_world_pos - p_src_bind[src_bone_idx]) * profile.root_height_scale;
                let candidate = parent_matrix.inverse().transform_point3(dst_world_pos);
                if candidate.is_finite() {
                    candidate
                } else {
                    dst_bind.translation
                }
            } else {
                dst_bind.translation
            };
            keyframes.push(Keyframe {
                time: kf.time,
                transform: BoneTransform {
                    translation: dst_trans,
                    rotation: dst_rot,
                    scale: dst_bind.scale,
                },
            });
        }
        retargeted.tracks.insert(dst_idx, keyframes);
    }

    preserve_planted_foot_contacts(src_clip, src, dst, profile, &mut retargeted);
    for kfs in retargeted.tracks.values_mut() {
        let mut prev: Option<Quat> = None;
        for kf in kfs.iter_mut() {
            let mut q = kf.transform.rotation;
            if q.is_finite() && q.length_squared() > 1e-8 {
                q = q.normalize();
                if let Some(pq) = prev {
                    if q.dot(pq) < 0.0 {
                        q = -q;
                    }
                }
                kf.transform.rotation = q;
                prev = Some(q);
            }
        }
    }
    retargeted
}

/// Adds baked two-bone leg IK keys while mapped source feet are planted.
fn preserve_planted_foot_contacts(
    source_clip: &AnimationClip,
    source: &Skeleton,
    target: &Skeleton,
    profile: &RetargetProfile,
    retargeted: &mut AnimationClip,
) {
    let feet: Vec<_> = source
        .bones
        .iter()
        .enumerate()
        .filter(|(_, bone)| {
            let name = bone.name.to_ascii_lowercase();
            name.contains("foot") || name.contains("ankle")
        })
        .filter_map(|(source_index, _)| {
            let source_shin = source.bones[source_index].parent?;
            let source_thigh = source.bones[source_shin].parent?;
            let target_foot = *profile.bone_map.get(&source_index)?;
            let target_shin = *profile.bone_map.get(&source_shin)?;
            let target_thigh = *profile.bone_map.get(&source_thigh)?;
            (target.bones.get(target_foot)?.parent == Some(target_shin)
                && target.bones.get(target_shin)?.parent == Some(target_thigh))
            .then_some((
                source_index,
                source_thigh,
                source_shin,
                target_thigh,
                target_shin,
                target_foot,
            ))
        })
        .collect();
    if feet.is_empty() {
        return;
    }

    let mut sample_times: Vec<_> = source_clip
        .tracks
        .values()
        .flat_map(|keys| keys.iter().map(|key| key.time))
        .collect();
    sample_times.push(0.0);
    sample_times.push(source_clip.duration);
    let bake_frames = (source_clip.duration * 30.0).ceil() as usize;
    for frame in 1..bake_frames {
        sample_times.push(frame as f32 / 30.0);
    }
    sample_times.extend(source_clip.notifies.iter().map(|notify| notify.time));
    sample_times.sort_by(f32::total_cmp);
    sample_times.dedup_by(|a, b| (*a - *b).abs() < 1e-4);
    if sample_times.is_empty() {
        return;
    }

    let source_bind_pose: Vec<_> = source
        .bones
        .iter()
        .map(|bone| bone.local_bind_pose)
        .collect();
    let source_bind_globals = source.compute_global_bone_matrices(&source_bind_pose);
    let target_bind_pose: Vec<_> = target
        .bones
        .iter()
        .map(|bone| bone.local_bind_pose)
        .collect();
    let target_bind_globals = target.compute_global_bone_matrices(&target_bind_pose);
    let mut current_source_pose = Vec::new();
    let mut previous_source_pose = Vec::new();
    let mut next_source_pose = Vec::new();
    let mut target_pose = Vec::new();
    let mut leg_keys: HashMap<usize, Vec<Keyframe>> = HashMap::new();
    let mut legs_with_contact = HashSet::new();
    for &(_, _, _, thigh, shin, foot) in &feet {
        leg_keys.entry(thigh).or_default();
        leg_keys.entry(shin).or_default();
        leg_keys.entry(foot).or_default();
    }
    const CONTACT_HEIGHT_TOLERANCE_M: f32 = 0.08;
    const CONTACT_SPEED_TOLERANCE_MPS: f32 = 0.20;
    const VELOCITY_SAMPLE_DELTA_S: f32 = 0.05;

    // Pass 1: Evaluate raw contact confidence per (foot_idx, time_idx) and feather across +/-2 frames
    // to eliminate 1-frame baked foot-IK pops when transitioning between stance and swing.
    let num_t = sample_times.len();
    let num_f = feet.len();
    let mut raw_weights = vec![vec![0.0_f32; num_t]; num_f];
    let mut source_offsets = vec![vec![Vec3::ZERO; num_t]; num_f];
    for (ti, &time) in sample_times.iter().enumerate() {
        source_clip.sample_pose_into(time, source, &mut current_source_pose);
        source_clip.sample_pose_into(
            (time - VELOCITY_SAMPLE_DELTA_S).max(0.0),
            source,
            &mut previous_source_pose,
        );
        source_clip.sample_pose_into(
            (time + VELOCITY_SAMPLE_DELTA_S).min(source_clip.duration),
            source,
            &mut next_source_pose,
        );
        let current_source_globals = source.compute_global_bone_matrices(&current_source_pose);
        let previous_source_globals = source.compute_global_bone_matrices(&previous_source_pose);
        let next_source_globals = source.compute_global_bone_matrices(&next_source_pose);
        let sample_span = ((time + VELOCITY_SAMPLE_DELTA_S).min(source_clip.duration)
            - (time - VELOCITY_SAMPLE_DELTA_S).max(0.0))
        .max(1e-4);
        for (fi, &(source_foot, _, _, _, _, _)) in feet.iter().enumerate() {
            let source_bind = source_bind_globals[source_foot].w_axis.truncate();
            let source_current = current_source_globals[source_foot].w_axis.truncate();
            let source_previous = previous_source_globals[source_foot].w_axis.truncate();
            let source_next = next_source_globals[source_foot].w_axis.truncate();
            let speed_mps = source_previous.distance(source_next) / sample_span;
            let near_bind_height = (source_current.y - source_bind.y).abs();
            source_offsets[fi][ti] = source_current - source_bind;
            if near_bind_height <= CONTACT_HEIGHT_TOLERANCE_M
                && speed_mps <= CONTACT_SPEED_TOLERANCE_MPS
            {
                let h_score = 1.0 - (near_bind_height / CONTACT_HEIGHT_TOLERANCE_M).clamp(0.0, 1.0);
                let s_score = 1.0 - (speed_mps / CONTACT_SPEED_TOLERANCE_MPS).clamp(0.0, 1.0);
                raw_weights[fi][ti] = (h_score.min(s_score) * 2.0).clamp(0.0, 1.0);
            }
        }
    }
    let mut smooth_weights = raw_weights.clone();
    for fi in 0..num_f {
        for ti in 0..num_t {
            let mut sum = 0.0_f32;
            let mut wsum = 0.0_f32;
            for (k_off, k_w) in [(-2isize, 0.15_f32), (-1, 0.22), (0, 0.26), (1, 0.22), (2, 0.15)] {
                let idx = (ti as isize + k_off).clamp(0, (num_t as isize) - 1) as usize;
                sum += raw_weights[fi][idx] * k_w;
                wsum += k_w;
            }
            smooth_weights[fi][ti] = if wsum > 0.0 { sum / wsum } else { 0.0 };
        }
    }

    // Pass 2: Solve feathered 2-bone leg IK preserving the target foot's authored orientation.
    for (ti, &time) in sample_times.iter().enumerate() {
        retargeted.sample_pose_into(time, target, &mut target_pose);
        for (fi, &(_, _, _, target_thigh, target_shin, target_foot)) in feet.iter().enumerate() {
            let contact_w = smooth_weights[fi][ti];
            if contact_w <= 0.02 {
                continue;
            }
            legs_with_contact.insert((target_thigh, target_shin, target_foot));

            let source_delta = source_offsets[fi][ti];
            let desired_target = target_bind_globals[target_foot].w_axis.truncate()
                + source_delta * profile.root_height_scale;
            let globals = target.compute_global_bone_matrices(&target_pose);
            let thigh_p = globals[target_thigh].w_axis.truncate();
            let raw_knee = globals[target_shin].w_axis.truncate();
            let leg_dir = (globals[target_foot].w_axis.truncate() - thigh_p).normalize_or_zero();
            let knee = if leg_dir.length_squared() > 0.5
                && (raw_knee - thigh_p).cross(leg_dir).length() < 0.025
            {
                // Straight-leg fallback: bend forward (+Z) rather than letting any_orthogonal_vector pop sideways
                let perp_fwd = (Vec3::Z - leg_dir * leg_dir.dot(Vec3::Z)).normalize_or_zero();
                let pole_dir = if perp_fwd.length_squared() > 0.1 {
                    perp_fwd
                } else {
                    leg_dir.any_orthogonal_vector().normalize_or_zero()
                };
                (thigh_p + raw_knee) * 0.5 + pole_dir * 0.35
            } else {
                raw_knee
            };
            let orig_foot_rot = globals[target_foot].to_scale_rotation_translation().1.normalize();
            crate::procedural_ik::solve_two_bone_ik_chain(
                target,
                &mut target_pose,
                Vec3::ZERO,
                Quat::IDENTITY,
                1.0,
                crate::procedural_ik::TwoBoneChain {
                    root_idx: target_thigh,
                    mid_idx: target_shin,
                    end_idx: target_foot,
                    min_bend_rad: 0.05,
                    max_bend_rad: 2.9,
                },
                desired_target,
                knee,
                Some(orig_foot_rot),
                contact_w,
            );
        }
        for (&bone_index, keys) in &mut leg_keys {
            keys.push(Keyframe {
                time,
                transform: target_pose[bone_index],
            });
        }
    }

    let ik_bones: HashSet<_> = legs_with_contact
        .into_iter()
        .flat_map(|(thigh, shin, foot)| [thigh, shin, foot])
        .collect();
    for (bone_index, keys) in leg_keys {
        if ik_bones.contains(&bone_index) {
            retargeted.tracks.insert(bone_index, keys);
        }
    }
}

// ============================================================================
// INTEROPERABLE BVH EXPORT & IMPORT (BLENDER / MOTIONBUILDER / MOCAP)
// ============================================================================

/// Exports a `Skeleton` + `AnimationClip` to standard `.bvh` text format (ZXY Euler degrees).
pub fn export_clip_to_bvh(skel: &Skeleton, clip: &AnimationClip, fps: f32) -> Result<String> {
    if skel.bones.is_empty() {
        bail!("Cannot export empty skeleton to BVH");
    }
    let fps = fps.clamp(10.0, 240.0);
    let frame_time = 1.0 / fps;
    let frame_count = ((clip.duration * fps).ceil() as usize).max(1);

    let mut children: HashMap<Option<usize>, Vec<usize>> = HashMap::new();
    for (i, b) in skel.bones.iter().enumerate() {
        children.entry(b.parent).or_default().push(i);
    }

    let mut out = String::from("HIERARCHY\n");
    let mut order = Vec::new();
    fn write_joint(
        idx: usize,
        depth: usize,
        skel: &Skeleton,
        children: &HashMap<Option<usize>, Vec<usize>>,
        order: &mut Vec<usize>,
        out: &mut String,
    ) {
        let indent = "  ".repeat(depth);
        let b = &skel.bones[idx];
        let kw = if depth == 0 { "ROOT" } else { "JOINT" };
        out.push_str(&format!("{}{} {}\n{}{{\n", indent, kw, b.name, indent));
        let t = b.local_bind_pose.translation;
        out.push_str(&format!(
            "{}  OFFSET {:.5} {:.5} {:.5}\n",
            indent, t.x, t.y, t.z
        ));
        if depth == 0 {
            out.push_str(&format!(
                "{}  CHANNELS 6 Xposition Yposition Zposition Zrotation Xrotation Yrotation\n",
                indent
            ));
        } else {
            out.push_str(&format!(
                "{}  CHANNELS 3 Zrotation Xrotation Yrotation\n",
                indent
            ));
        }
        order.push(idx);
        if let Some(ch) = children.get(&Some(idx)) {
            for &c in ch {
                write_joint(c, depth + 1, skel, children, order, out);
            }
        } else {
            out.push_str(&format!(
                "{}  End Site\n{}  {{\n{}    OFFSET 0.0 0.1 0.0\n{}  }}\n",
                indent, indent, indent, indent
            ));
        }
        out.push_str(&format!("{}}}\n", indent));
    }

    let roots = children.get(&None).cloned().unwrap_or_else(|| vec![0]);
    write_joint(roots[0], 0, skel, &children, &mut order, &mut out);

    out.push_str(&format!(
        "MOTION\nFrames: {}\nFrame Time: {:.6}\n",
        frame_count, frame_time
    ));
    for f in 0..frame_count {
        let t = (f as f32 * frame_time).min(clip.duration);
        let mut row = Vec::new();
        for (oi, &bi) in order.iter().enumerate() {
            let tr = clip.sample_bone(bi, t, skel.bones[bi].local_bind_pose);
            let (rz, rx, ry) = tr.rotation.to_euler(EulerRot::ZXY);
            if oi == 0 {
                row.push(format!(
                    "{:.5} {:.5} {:.5}",
                    tr.translation.x, tr.translation.y, tr.translation.z
                ));
            }
            row.push(format!(
                "{:.4} {:.4} {:.4}",
                rz.to_degrees(),
                rx.to_degrees(),
                ry.to_degrees()
            ));
        }
        out.push_str(&row.join(" "));
        out.push('\n');
    }
    Ok(out)
}

/// Imports a `.bvh` text buffer back into a `Skeleton` + `AnimationClip`.
pub fn import_bvh(text: &str, name: &str) -> Result<(Skeleton, AnimationClip)> {
    let mut bones: Vec<Bone> = Vec::new();
    let mut stack: Vec<usize> = Vec::new();
    let mut in_end_site = false;
    let mut in_motion = false;
    let mut frame_time = 1.0 / 30.0;
    let mut frames_data: Vec<Vec<f32>> = Vec::new();

    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if line == "MOTION" {
            in_motion = true;
            continue;
        }
        if !in_motion {
            if let Some(rest) = line
                .strip_prefix("ROOT ")
                .or_else(|| line.strip_prefix("JOINT "))
            {
                let parent = stack.last().copied();
                let idx = bones.len();
                bones.push(Bone {
                    name: rest.trim().into(),
                    parent,
                    local_bind_pose: BoneTransform::default(),
                    inverse_bind_matrix: Mat4::IDENTITY,
                });
                stack.push(idx);
            } else if line.starts_with("End Site") {
                in_end_site = true;
            } else if let Some(off) = line.strip_prefix("OFFSET ") {
                if !in_end_site {
                    let nums: Vec<f32> = off
                        .split_whitespace()
                        .filter_map(|s| s.parse().ok())
                        .collect();
                    if nums.len() >= 3 {
                        if let Some(&idx) = stack.last() {
                            bones[idx].local_bind_pose.translation =
                                Vec3::new(nums[0], nums[1], nums[2]);
                        }
                    }
                }
            } else if line == "}" {
                if in_end_site {
                    in_end_site = false;
                } else {
                    stack.pop();
                }
            }
        } else if let Some(ft) = line.strip_prefix("Frame Time:") {
            if let Ok(v) = ft.trim().parse::<f32>() {
                frame_time = v.max(1e-4);
            }
        } else if !line.starts_with("Frames:") {
            let vals: Vec<f32> = line
                .split_whitespace()
                .filter_map(|s| s.parse().ok())
                .collect();
            if !vals.is_empty() {
                frames_data.push(vals);
            }
        }
    }

    if bones.is_empty() {
        bail!("BVH contained no joints");
    }
    let mut tracks: HashMap<usize, Vec<Keyframe>> = (0..bones.len())
        .map(|bi| (bi, Vec::with_capacity(frames_data.len())))
        .collect();

    for (fi, row) in frames_data.iter().enumerate() {
        let time = fi as f32 * frame_time;
        let mut cursor = 0usize;
        for (bi, b) in bones.iter().enumerate() {
            let mut t = b.local_bind_pose.translation;
            if bi == 0 && cursor + 3 <= row.len() {
                t = Vec3::new(row[cursor], row[cursor + 1], row[cursor + 2]);
                cursor += 3;
            }
            let rot = if cursor + 3 <= row.len() {
                let (rz, rx, ry) = (
                    row[cursor].to_radians(),
                    row[cursor + 1].to_radians(),
                    row[cursor + 2].to_radians(),
                );
                cursor += 3;
                Quat::from_euler(EulerRot::ZXY, rz, rx, ry)
            } else {
                Quat::IDENTITY
            };
            tracks.get_mut(&bi).unwrap().push(Keyframe {
                time,
                transform: BoneTransform {
                    translation: t,
                    rotation: rot,
                    scale: Vec3::ONE,
                },
            });
        }
    }

    let duration = (frames_data.len().saturating_sub(1) as f32 * frame_time).max(frame_time);
    Ok((
        Skeleton {
            name: name.into(),
            bones,
            root_transform: Mat4::IDENTITY,
        },
        AnimationClip {
            name: format!("{}_BVH", name),
            duration,
            looping: true,
            tracks,
            notifies: Vec::new(),
        },
    ))
}

/// Required core semantic joints for any Universal Humanoid rig (Mixamo, Meshy, UE5 Mannequin).
pub const CORE_HUMANOID_JOINTS: &[SemanticJoint] = &[
    SemanticJoint::Hips,
    SemanticJoint::Spine,
    SemanticJoint::Head,
    SemanticJoint::LeftUpperArm,
    SemanticJoint::LeftForearm,
    SemanticJoint::LeftHand,
    SemanticJoint::RightUpperArm,
    SemanticJoint::RightForearm,
    SemanticJoint::RightHand,
    SemanticJoint::LeftThigh,
    SemanticJoint::LeftShin,
    SemanticJoint::LeftFoot,
    SemanticJoint::RightThigh,
    SemanticJoint::RightShin,
    SemanticJoint::RightFoot,
];

/// Structured import-time validation report for Universal Humanoid rigs (no silent fallbacks).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HumanoidRigValidationReport {
    pub rig_name: String,
    pub bone_count: usize,
    pub mapped_core_bones: usize,
    pub missing_core_bones: Vec<SemanticJoint>,
    pub has_clavicles: bool,
    pub has_twist_bones: bool,
    pub has_articulated_fingers: bool,
    pub unnormalized_weight_vertices: usize,
    pub out_of_range_joint_vertices: usize,
    pub hand_leg_leakage_vertices: usize,
    pub non_finite_bind_bones: usize,
    pub inverted_scale_bones: usize,
}

impl HumanoidRigValidationReport {
    /// Strict validation: fails on any missing core bone, non-finite transform, or invalid joint index.
    pub fn is_valid(&self) -> bool {
        self.missing_core_bones.is_empty()
            && self.non_finite_bind_bones == 0
            && self.out_of_range_joint_vertices == 0
    }

    pub fn ensure_valid(&self) -> Result<()> {
        if !self.missing_core_bones.is_empty() {
            bail!(
                "Rig '{}' missing {} core humanoid bones: {:?}",
                self.rig_name,
                self.missing_core_bones.len(),
                self.missing_core_bones
            );
        }
        if self.non_finite_bind_bones > 0 {
            bail!(
                "Rig '{}' has {} non-finite bind/inverse-bind bone transforms",
                self.rig_name,
                self.non_finite_bind_bones
            );
        }
        if self.out_of_range_joint_vertices > 0 {
            bail!(
                "Rig '{}' has {} vertices referencing out-of-range joint indices (>= {})",
                self.rig_name,
                self.out_of_range_joint_vertices,
                self.bone_count
            );
        }
        Ok(())
    }
}

/// Validates any imported humanoid skeleton + skinned meshes immediately at import time:
/// reports missing core bones, clavicles/twists/fingers availability, unnormalized weights,
/// out-of-range joint indices, hand/forearm-to-leg weight leakage, and non-finite/inverted bind matrices.
pub fn validate_humanoid_rig_import(
    skeleton: &Skeleton,
    meshes: &[engine_core::mesh::MeshData],
) -> HumanoidRigValidationReport {
    let mut found = HashSet::new();
    let mut has_twist_bones = false;
    let mut has_articulated_fingers = false;
    let mut non_finite_bind_bones = 0usize;
    let mut inverted_scale_bones = 0usize;

    for bone in &skeleton.bones {
        let lower = bone.name.to_ascii_lowercase();
        if lower.contains("twist") || lower.contains("roll") {
            has_twist_bones = true;
        }
        if ["thumb", "index", "middle", "ring", "pinky", "finger"]
            .iter()
            .any(|f| lower.contains(f))
        {
            has_articulated_fingers = true;
        }
        if let Some(sj) = classify_semantic_joint(&bone.name) {
            found.insert(sj);
        }
        let lb = bone.local_bind_pose;
        if !lb.translation.is_finite()
            || !lb.rotation.is_finite()
            || !lb.scale.is_finite()
            || !bone.inverse_bind_matrix.is_finite()
        {
            non_finite_bind_bones += 1;
        }
        if lb.scale.x < 0.0 || lb.scale.y < 0.0 || lb.scale.z < 0.0 {
            inverted_scale_bones += 1;
        }
    }

    let missing_core_bones: Vec<SemanticJoint> = CORE_HUMANOID_JOINTS
        .iter()
        .copied()
        .filter(|j| !found.contains(j))
        .collect();
    let mapped_core_bones = CORE_HUMANOID_JOINTS.len() - missing_core_bones.len();
    let has_clavicles =
        found.contains(&SemanticJoint::LeftClavicle) && found.contains(&SemanticJoint::RightClavicle);

    let mut limb_group = vec![0u8; skeleton.bones.len()];
    for (i, bone) in skeleton.bones.iter().enumerate() {
        match classify_semantic_joint(&bone.name) {
            Some(SemanticJoint::LeftHand | SemanticJoint::RightHand | SemanticJoint::LeftForearm | SemanticJoint::RightForearm) => {
                limb_group[i] = 1;
            }
            Some(SemanticJoint::LeftThigh | SemanticJoint::RightThigh | SemanticJoint::LeftShin | SemanticJoint::RightShin) => {
                limb_group[i] = 2;
            }
            _ => {}
        }
    }

    let mut unnormalized_weight_vertices = 0usize;
    let mut out_of_range_joint_vertices = 0usize;
    let mut hand_leg_leakage_vertices = 0usize;
    let bone_count = skeleton.bones.len();

    for mesh in meshes {
        for sw in &mesh.skin_weights {
            let sum: f32 = sw.weights.iter().sum();
            if !sum.is_finite() || (sum - 1.0).abs() > 0.015 {
                unnormalized_weight_vertices += 1;
            }
            let mut has_arm = false;
            let mut has_leg = false;
            let mut bad_idx = false;
            for (&j, &w) in sw.joints.iter().zip(&sw.weights) {
                if w > 1e-4 {
                    if (j as usize) >= bone_count {
                        bad_idx = true;
                    } else {
                        match limb_group[j as usize] {
                            1 => has_arm = true,
                            2 => has_leg = true,
                            _ => {}
                        }
                    }
                }
            }
            if bad_idx {
                out_of_range_joint_vertices += 1;
            }
            if has_arm && has_leg {
                hand_leg_leakage_vertices += 1;
            }
        }
    }

    HumanoidRigValidationReport {
        rig_name: skeleton.name.clone(),
        bone_count,
        mapped_core_bones,
        missing_core_bones,
        has_clavicles,
        has_twist_bones,
        has_articulated_fingers,
        unnormalized_weight_vertices,
        out_of_range_joint_vertices,
        hand_leg_leakage_vertices,
        non_finite_bind_bones,
        inverted_scale_bones,
    }
}

#[cfg(test)]
mod rig_validation_tests {
    use super::*;
    use engine_core::mesh::{MeshData, SkinWeight, Vertex};

    #[test]
    fn humanoid_rig_import_validator_catches_missing_bones_weight_leakage_and_nans() {
        let mut skel = Skeleton {
            name: "IncompleteTestRig".into(),
            root_transform: Mat4::IDENTITY,
            bones: vec![
                Bone { name: "Hips".into(), parent: None, local_bind_pose: BoneTransform::default(), inverse_bind_matrix: Mat4::IDENTITY },
                Bone { name: "LeftHand".into(), parent: Some(0), local_bind_pose: BoneTransform::default(), inverse_bind_matrix: Mat4::IDENTITY },
                Bone { name: "LeftUpLeg".into(), parent: Some(0), local_bind_pose: BoneTransform::default(), inverse_bind_matrix: Mat4::IDENTITY },
            ],
        };
        let mut mesh = MeshData::new(
            "m",
            vec![Vertex { position: [0.0; 3], normal: [0.0, 1.0, 0.0], uv: [0.0; 2], color: [1.0; 4] }],
            vec![],
        );
        mesh.skin_weights = vec![SkinWeight { joints: [1, 2, 99, 0], weights: [0.5, 0.4, 0.3, 0.0] }];
        let rep = validate_humanoid_rig_import(&skel, &[mesh]);
        assert!(!rep.is_valid());
        assert!(rep.ensure_valid().is_err());
        assert!(!rep.missing_core_bones.is_empty());
        assert_eq!(rep.hand_leg_leakage_vertices, 1);
        assert_eq!(rep.out_of_range_joint_vertices, 1);
        assert_eq!(rep.unnormalized_weight_vertices, 1);

        skel.bones[0].local_bind_pose.translation = Vec3::splat(f32::NAN);
        let rep_nan = validate_humanoid_rig_import(&skel, &[]);
        assert_eq!(rep_nan.non_finite_bind_bones, 1);
        assert!(rep_nan.ensure_valid().is_err());
    }
}
