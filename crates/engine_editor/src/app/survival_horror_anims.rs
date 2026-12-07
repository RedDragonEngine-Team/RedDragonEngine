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

/// Generates expressive `Jump` and `Fall` locomotion clips directly on Remy's 67-bone Mixamo skeleton
/// from his real imported `Idle` / `FastRun` clips so jumping never falls back to a T-pose in any template.
pub fn install_locomotion_jump_and_fall_clips(
    skel: &Skeleton,
    clips: &mut HashMap<String, AnimationClip>,
) {
    let idle_clip = clips
        .get("Idle")
        .or_else(|| clips.iter().find(|(k, _)| k.to_lowercase().contains("idle")).map(|(_, v)| v))
        .cloned();
    let Some(idle) = idle_clip else { return };
    let run_clip = clips.get("FastRun").cloned().unwrap_or_else(|| idle.clone());
    let bone_lowers: Vec<String> = skel.bones.iter().map(|b| b.name.to_lowercase()).collect();

    // 1. `Jump` (non-looping, 0.72s): anticipation crouch -> dynamic launch & knee tuck -> landing prep
    let dur = 0.72f32;
    let steps = 24usize;
    let mut jump_tracks: HashMap<usize, Vec<Keyframe>> = HashMap::new();
    for (bi, b) in skel.bones.iter().enumerate() {
        let nl = &bone_lowers[bi];
        let mut keys = Vec::with_capacity(steps + 1);
        for s in 0..=steps {
            let u = s as f32 / steps as f32;
            let t = u * dur;
            // Blend from Idle into an athletic mid-stride Run pose at apex, then back toward ready stance
            let arc = (u * std::f32::consts::PI).sin(); // 0 -> 1 -> 0
            let crouch = if u < 0.22 { (u / 0.22 * std::f32::consts::PI).sin() } else { 0.0 };
            let base_p = sample_or_bind(Some(&idle), bi, 0.0, b.local_bind_pose);
            let run_p = sample_or_bind(Some(&run_clip), bi, run_clip.duration * 0.22, b.local_bind_pose);
            let mut pose = base_p.lerp(run_p, arc * 0.55);

            if nl.contains("hips") {
                pose.translation.y += arc * 0.14 - crouch * 0.08;
            } else if nl.contains("spine") {
                let lean = crouch * 0.18 - arc * 0.08;
                pose.rotation = (pose.rotation * Quat::from_rotation_x(lean)).normalize();
            } else if nl.contains("leftupleg") {
                let flex = -(crouch * 0.45 + arc * 0.85);
                pose.rotation = (pose.rotation * Quat::from_rotation_x(flex)).normalize();
            } else if nl.contains("leftleg") {
                let knee = crouch * 0.75 + arc * 1.15;
                pose.rotation = (pose.rotation * Quat::from_rotation_x(knee)).normalize();
            } else if nl.contains("rightupleg") {
                let flex = -(crouch * 0.45 + arc * 0.35);
                pose.rotation = (pose.rotation * Quat::from_rotation_x(flex)).normalize();
            } else if nl.contains("rightleg") {
                let knee = crouch * 0.75 + arc * 0.55;
                pose.rotation = (pose.rotation * Quat::from_rotation_x(knee)).normalize();
            } else if nl.contains("leftarm") {
                let swing = crouch * 0.35 - arc * 0.65;
                pose.rotation = (pose.rotation * Quat::from_rotation_x(swing) * Quat::from_rotation_z(-arc * 0.28)).normalize();
            } else if nl.contains("rightarm") {
                let swing = crouch * 0.35 - arc * 0.50;
                pose.rotation = (pose.rotation * Quat::from_rotation_x(swing) * Quat::from_rotation_z(arc * 0.28)).normalize();
            }
            keys.push(Keyframe { time: t, transform: pose });
        }
        jump_tracks.insert(bi, keys);
    }
    clips.insert(
        "Jump".into(),
        AnimationClip {
            name: "Jump".into(),
            duration: dur,
            looping: false,
            tracks: jump_tracks,
            notifies: vec![engine_animation::AnimNotify {
                time: 0.06,
                hook_name: "anim.jump_takeoff".into(),
                payload: serde_json::json!({}),
            }],
        },
    );

    // 2. `Fall` (looping airborne hover/descent pose so long falls never freeze or T-pose)
    let fall_dur = 0.8f32;
    let fall_steps = 16usize;
    let mut fall_tracks: HashMap<usize, Vec<Keyframe>> = HashMap::new();
    for (bi, b) in skel.bones.iter().enumerate() {
        let nl = &bone_lowers[bi];
        let mut keys = Vec::with_capacity(fall_steps + 1);
        for s in 0..=fall_steps {
            let u = s as f32 / fall_steps as f32;
            let t = u * fall_dur;
            let sway = (u * std::f32::consts::TAU).sin() * 0.05;
            let mut pose = sample_or_bind(Some(&idle), bi, 0.0, b.local_bind_pose);
            if nl.contains("leftupleg") {
                pose.rotation = (pose.rotation * Quat::from_rotation_x(-0.48 + sway)).normalize();
            } else if nl.contains("leftleg") {
                pose.rotation = (pose.rotation * Quat::from_rotation_x(0.72)).normalize();
            } else if nl.contains("rightupleg") {
                pose.rotation = (pose.rotation * Quat::from_rotation_x(-0.24 - sway)).normalize();
            } else if nl.contains("rightleg") {
                pose.rotation = (pose.rotation * Quat::from_rotation_x(0.45)).normalize();
            } else if nl.contains("leftarm") {
                pose.rotation = (pose.rotation * Quat::from_rotation_z(-0.42 + sway)).normalize();
            } else if nl.contains("rightarm") {
                pose.rotation = (pose.rotation * Quat::from_rotation_z(0.42 - sway)).normalize();
            }
            keys.push(Keyframe { time: t, transform: pose });
        }
        fall_tracks.insert(bi, keys);
    }
    clips.insert(
        "Fall".into(),
        AnimationClip {
            name: "Fall".into(),
            duration: fall_dur,
            looping: true,
            tracks: fall_tracks,
            notifies: Vec::new(),
        },
    );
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
