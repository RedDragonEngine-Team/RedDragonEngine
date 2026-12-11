//! Semantic Cross-Skeleton Animation Retargeting & Interoperable BVH Export/Import (`engine_animation::retarget`).

use crate::{AnimationClip, Bone, BoneTransform, Keyframe, Skeleton};
use anyhow::{bail, Result};
use glam::{EulerRot, Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SemanticJoint {
    Hips,
    Spine,
    Chest,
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
    let n = bone_name.to_lowercase();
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

    if n.contains("hip") || n.contains("pelvis") {
        return Some(SemanticJoint::Hips);
    }
    if n.contains("head") {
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
    if n.contains("upperarm") || n.contains("arm") && !n.contains("fore") {
        if is_left {
            return Some(SemanticJoint::LeftUpperArm);
        }
        if is_right {
            return Some(SemanticJoint::RightUpperArm);
        }
    }
    if n.contains("forearm") || n.contains("lowerarm") {
        if is_left {
            return Some(SemanticJoint::LeftForearm);
        }
        if is_right {
            return Some(SemanticJoint::RightForearm);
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
    if n.contains("upleg") || n.contains("thigh") {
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

        // Exact normalized names take precedence. This preserves distinct spine,
        // hand, finger, and twist bones instead of collapsing them by category.
        for (si, sb) in src.bones.iter().enumerate() {
            let key = normalized_bone_key(&sb.name);
            if source_name_counts.get(&key) == Some(&1) {
                if let Some(Some(di)) = target_by_name.get(&key) {
                    bone_map.insert(si, *di);
                    used_targets.insert(*di);
                    if classify_semantic_joint(&sb.name) == Some(SemanticJoint::Hips) {
                        src_hip_y = sb.local_bind_pose.translation.y.abs().max(0.1);
                        dst_hip_y = dst.bones[*di].local_bind_pose.translation.y.abs().max(0.1);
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
                src_hip_y = src.bones[si].local_bind_pose.translation.y.abs().max(0.1);
                dst_hip_y = dst.bones[di].local_bind_pose.translation.y.abs().max(0.1);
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

        Self {
            bone_map,
            root_height_scale: (dst_hip_y / src_hip_y).clamp(0.25, 4.0),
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

/// Retargets `src_clip` onto `dst` skeleton preserving relative rotations & proportional root motion.
pub fn retarget_clip(
    src_clip: &AnimationClip,
    src: &Skeleton,
    dst: &Skeleton,
    profile: &RetargetProfile,
) -> AnimationClip {
    let mut tracks: HashMap<usize, Vec<Keyframe>> = HashMap::new();
    for (&src_bone_idx, src_kfs) in &src_clip.tracks {
        let Some(&dst_idx) = profile.bone_map.get(&src_bone_idx) else {
            continue;
        };
        let src_bind = src
            .bones
            .get(src_bone_idx)
            .map(|b| b.local_bind_pose)
            .unwrap_or_default();
        let dst_bind = dst
            .bones
            .get(dst_idx)
            .map(|b| b.local_bind_pose)
            .unwrap_or_default();
        let is_root = dst.bones.get(dst_idx).and_then(|b| b.parent).is_none();

        let keyframes = src_kfs
            .iter()
            .map(|kf| {
                // Transfer delta rotation relative to bind pose so T-pose/A-pose offsets stay clean!
                let delta_rot = src_bind.rotation.inverse() * kf.transform.rotation;
                let dst_rot = (dst_bind.rotation * delta_rot).normalize();
                let dst_trans = if is_root {
                    let delta_t = kf.transform.translation - src_bind.translation;
                    dst_bind.translation + delta_t * profile.root_height_scale
                } else {
                    dst_bind.translation
                };
                Keyframe {
                    time: kf.time,
                    transform: BoneTransform {
                        translation: dst_trans,
                        rotation: dst_rot,
                        scale: dst_bind.scale,
                    },
                }
            })
            .collect();
        tracks.insert(dst_idx, keyframes);
    }
    let mut retargeted = AnimationClip {
        name: format!("{}_Retargeted_{}", src_clip.name, dst.name),
        duration: src_clip.duration,
        looping: src_clip.looping,
        tracks,
        notifies: src_clip.notifies.clone(),
    };
    preserve_planted_foot_contacts(src_clip, src, dst, profile, &mut retargeted);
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
    for &(_, _, _, thigh, shin, _) in &feet {
        leg_keys.entry(thigh).or_default();
        leg_keys.entry(shin).or_default();
    }
    const CONTACT_HEIGHT_TOLERANCE_M: f32 = 0.08;
    const CONTACT_SPEED_TOLERANCE_MPS: f32 = 0.20;
    const VELOCITY_SAMPLE_DELTA_S: f32 = 0.05;

    for &time in &sample_times {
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

        retargeted.sample_pose_into(time, target, &mut target_pose);
        for &(source_foot, _, _, target_thigh, target_shin, target_foot) in &feet {
            let source_bind = source_bind_globals[source_foot].w_axis.truncate();
            let source_current = current_source_globals[source_foot].w_axis.truncate();
            let source_previous = previous_source_globals[source_foot].w_axis.truncate();
            let source_next = next_source_globals[source_foot].w_axis.truncate();
            let sample_span = ((time + VELOCITY_SAMPLE_DELTA_S).min(source_clip.duration)
                - (time - VELOCITY_SAMPLE_DELTA_S).max(0.0))
            .max(1e-4);
            let speed_mps = source_previous.distance(source_next) / sample_span;
            let near_bind_height = (source_current.y - source_bind.y).abs();
            if near_bind_height > CONTACT_HEIGHT_TOLERANCE_M
                || speed_mps > CONTACT_SPEED_TOLERANCE_MPS
            {
                continue;
            }
            legs_with_contact.insert((target_thigh, target_shin));

            let source_delta = source_current - source_bind;
            let desired_target = target_bind_globals[target_foot].w_axis.truncate()
                + source_delta * profile.root_height_scale;
            let globals = target.compute_global_bone_matrices(&target_pose);
            let knee = globals[target_shin].w_axis.truncate();
            let pole = knee;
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
                pole,
                None,
                1.0,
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
        .flat_map(|(thigh, shin)| [thigh, shin])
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
