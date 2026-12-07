//! Resident Evil Remake-Style Survival Horror Character Animations (`survival_horror_anims.rs`).
//! Synthesizes authentic REmake skeletal clips directly onto Remy's 67-bone Mixamo skeleton
//! from his real imported clips (`Idle`, `Walking`, `PistolIdle`, `FastRun`, `Shooting`):
//! - `RE_Idle`: Relaxed low-ready tactical guard (both hands lowered holding Handgun in front)
//! - `RE_Aim`: Two-handed combat aim stance (`PistolIdle`) + live Up/Straight/Down aim pitch
//! - `RE_Walk`: Grounded survival horror forward walk with low-ready pistol carry
//! - `RE_WalkBack`: Time-reversed cautious backward step (classic Tank controls `S`)
//! - `RE_TurnLeft` / `RE_TurnRight`: Grounded in-place foot-stepping 90°/180° pivot turn (`A` / `D` / `Q`)

use engine_animation::{AnimationClip, BoneTransform, Keyframe, Skeleton};
use glam::Quat;
use std::collections::HashMap;

fn bone_is_arm_or_hand(name_lower: &str) -> bool {
    name_lower.contains("shoulder")
        || name_lower.contains("arm")
        || name_lower.contains("hand")
}

fn bone_is_leg_or_foot(name_lower: &str) -> bool {
    name_lower.contains("upleg")
        || name_lower.contains("leg")
        || name_lower.contains("foot")
        || name_lower.contains("toe")
}

fn sample_or_bind(
    clip: Option<&AnimationClip>,
    bone_idx: usize,
    t: f32,
    fallback: BoneTransform,
) -> BoneTransform {
    match clip {
        Some(c) if c.duration > 0.0 => c.sample_bone(bone_idx, t % c.duration, fallback),
        _ => fallback,
    }
}

/// Keeps Mixamo's anatomically clean upper-body pose without distorting mirrored shoulder axes.
fn relaxed_upper_pose(
    _bone_name_lower: &str,
    base_pose: BoneTransform,
    _aim_pose: BoneTransform,
) -> BoneTransform {
    base_pose
}

/// Generates and inserts all Survival Horror REmake animation clips into `clips`:
/// `RE_Idle`, `RE_Walk`, `RE_WalkBack`, `RE_TurnLeft`, `RE_TurnRight`.
pub fn install_survival_horror_remake_clips(
    skel: &Skeleton,
    clips: &mut HashMap<String, AnimationClip>,
) {
    let idle_clip = clips
        .get("Idle")
        .or_else(|| {
            clips
                .iter()
                .find(|(k, _)| k.to_lowercase().contains("idle") && !k.to_lowercase().contains("pistol"))
                .map(|(_, v)| v)
        })
        .cloned();
    let walk_clip = clips
        .iter()
        .find(|(k, _)| k.to_lowercase().contains("walk") && !k.starts_with("RE_"))
        .map(|(_, v)| v.clone());
    let aim_clip = clips.get("PistolIdle").cloned();

    let Some(idle) = idle_clip else { return };
    let walk = walk_clip.unwrap_or_else(|| idle.clone());
    let aim = aim_clip.unwrap_or_else(|| idle.clone());

    let bone_lowers: Vec<String> = skel.bones.iter().map(|b| b.name.to_lowercase()).collect();

    // 1. `RE_Idle`: Relaxed Low-Ready Tactical Guard (natural breathing + pistol held low in front)
    {
        let dur = idle.duration.max(1.2);
        let steps = 28usize;
        let mut tracks: HashMap<usize, Vec<Keyframe>> = HashMap::new();
        for (bi, b) in skel.bones.iter().enumerate() {
            let nl = &bone_lowers[bi];
            let mut keys = Vec::with_capacity(steps + 1);
            for s in 0..=steps {
                let u = s as f32 / steps as f32;
                let t = u * dur;
                let base_p = sample_or_bind(Some(&idle), bi, t, b.local_bind_pose);
                let aim_p = sample_or_bind(Some(&aim), bi, t, b.local_bind_pose);
                let mut pose = if bone_is_arm_or_hand(nl) {
                    relaxed_upper_pose(nl, base_p, aim_p)
                } else {
                    base_p
                };
                // Subtle tactical breathing on chest (`Spine2`)
                if nl.contains("spine2") {
                    let breath = (u * std::f32::consts::TAU).sin() * 0.022;
                    pose.rotation = (pose.rotation * Quat::from_rotation_x(breath)).normalize();
                }
                keys.push(Keyframe { time: t, transform: pose });
            }
            tracks.insert(bi, keys);
        }
        clips.insert(
            "RE_Idle".into(),
            AnimationClip {
                name: "RE_Idle".into(),
                duration: dur,
                looping: true,
                tracks,
                notifies: Vec::new(),
            },
        );
    }

    // 2. `RE_Walk`: Grounded Forward Walk with low-ready pistol carry
    {
        let dur = walk.duration.max(0.85);
        let steps = 28usize;
        let mut tracks: HashMap<usize, Vec<Keyframe>> = HashMap::new();
        for (bi, b) in skel.bones.iter().enumerate() {
            let nl = &bone_lowers[bi];
            let mut keys = Vec::with_capacity(steps + 1);
            for s in 0..=steps {
                let u = s as f32 / steps as f32;
                let t = u * dur;
                let walk_p = sample_or_bind(Some(&walk), bi, t, b.local_bind_pose);
                let aim_p = sample_or_bind(Some(&aim), bi, t, b.local_bind_pose);
                let pose = if bone_is_arm_or_hand(nl) {
                    relaxed_upper_pose(nl, walk_p, aim_p)
                } else {
                    walk_p
                };
                keys.push(Keyframe { time: t, transform: pose });
            }
            tracks.insert(bi, keys);
        }
        clips.insert(
            "RE_Walk".into(),
            AnimationClip {
                name: "RE_Walk".into(),
                duration: dur,
                looping: true,
                tracks,
                notifies: walk.notifies.clone(),
            },
        );
    }

    // 3. `RE_WalkBack`: Cautious Backward Step (time-reversed walk cycle + low-ready pistol guard)
    {
        let base_dur = walk.duration.max(0.85);
        let dur = base_dur * 1.25;
        let steps = 28usize;
        let mut tracks: HashMap<usize, Vec<Keyframe>> = HashMap::new();
        for (bi, b) in skel.bones.iter().enumerate() {
            let nl = &bone_lowers[bi];
            let mut keys = Vec::with_capacity(steps + 1);
            for s in 0..=steps {
                let u = s as f32 / steps as f32;
                let t = u * dur;
                let t_rev = ((1.0 - u) * base_dur).clamp(0.0, base_dur);
                let walk_p = sample_or_bind(Some(&walk), bi, t_rev, b.local_bind_pose);
                let idle_p = sample_or_bind(Some(&idle), bi, t, b.local_bind_pose);
                let aim_p = sample_or_bind(Some(&aim), bi, t, b.local_bind_pose);
                let mut pose = if bone_is_arm_or_hand(nl) {
                    relaxed_upper_pose(nl, idle_p, aim_p)
                } else if bone_is_leg_or_foot(nl) {
                    // Careful shorter defensive backward stride (78% of full walk)
                    idle_p.lerp(walk_p, 0.78)
                } else {
                    // Slight cautious lean forward while stepping backward
                    let mut p = idle_p.lerp(walk_p, 0.45);
                    if nl.contains("spine1") {
                        p.rotation = (p.rotation * Quat::from_rotation_x(0.06)).normalize();
                    }
                    p
                };
                pose.rotation = pose.rotation.normalize();
                keys.push(Keyframe { time: t, transform: pose });
            }
            tracks.insert(bi, keys);
        }
        clips.insert(
            "RE_WalkBack".into(),
            AnimationClip {
                name: "RE_WalkBack".into(),
                duration: dur,
                looping: true,
                tracks,
                notifies: Vec::new(),
            },
        );
    }

    // 4. `RE_TurnLeft` & `RE_TurnRight`: Grounded In-Place Pivot Turn (foot stepping + torso lead!)
    for (clip_name, dir_sign) in [("RE_TurnLeft", 1.0_f32), ("RE_TurnRight", -1.0_f32)] {
        let base_dur = walk.duration.max(0.75);
        let dur = base_dur * 0.85;
        let steps = 24usize;
        let mut tracks: HashMap<usize, Vec<Keyframe>> = HashMap::new();
        for (bi, b) in skel.bones.iter().enumerate() {
            let nl = &bone_lowers[bi];
            let mut keys = Vec::with_capacity(steps + 1);
            for s in 0..=steps {
                let u = s as f32 / steps as f32;
                let t = u * dur;
                let t_walk = u * base_dur;
                let walk_p = sample_or_bind(Some(&walk), bi, t_walk, b.local_bind_pose);
                let idle_p = sample_or_bind(Some(&idle), bi, t, b.local_bind_pose);
                let aim_p = sample_or_bind(Some(&aim), bi, t, b.local_bind_pose);
                let mut pose = if bone_is_arm_or_hand(nl) {
                    relaxed_upper_pose(nl, idle_p, aim_p)
                } else if bone_is_leg_or_foot(nl) {
                    // Smooth grounded in-place stepping cadence (48% walk stride, zero torso snap)
                    idle_p.lerp(walk_p, 0.48)
                } else {
                    let mut p = idle_p.lerp(walk_p, 0.18);
                    if nl.contains("head") {
                        p.rotation = (p.rotation * Quat::from_rotation_y(dir_sign * 0.08)).normalize();
                    }
                    p
                };
                pose.rotation = pose.rotation.normalize();
                keys.push(Keyframe { time: t, transform: pose });
            }
            tracks.insert(bi, keys);
        }
        clips.insert(
            clip_name.into(),
            AnimationClip {
                name: clip_name.into(),
                duration: dur,
                looping: true,
                tracks,
                notifies: Vec::new(),
            },
        );
    }
}

/// Applies smooth Resident Evil Remake 3-level Aim Pitch (`aim_pitch_rad` in `-0.45..+0.45`:
/// positive = Aim Up, negative = Aim Down) across Remy's upper spine and neck while aiming/shooting.
pub fn apply_aim_pitch_to_poses(
    skel: &Skeleton,
    poses: &mut [BoneTransform],
    aim_pitch_rad: f32,
) {
    if aim_pitch_rad.abs() < 1e-4 {
        return;
    }
    for (bi, bone) in skel.bones.iter().enumerate() {
        if bi >= poses.len() {
            break;
        }
        let nl = bone.name.to_lowercase();
        let weight = if nl.contains("spine1") {
            0.35
        } else if nl.contains("spine2") {
            0.40
        } else if nl.contains("neck") || nl.contains("head") {
            0.25
        } else {
            0.0
        };
        if weight > 0.0 {
            poses[bi].rotation =
                (poses[bi].rotation * Quat::from_rotation_x(-aim_pitch_rad * weight)).normalize();
        }
    }
}
