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
    name_lower.contains("shoulder") || name_lower.contains("arm") || name_lower.contains("hand")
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

/// Generates expressive 7-phase `JumpStart`, `Jump` (ascent), `JumpApex`, `Fall`, `LandLight`, `LandHeavy`,
/// `Knockdown`, `GetUpSupine`, `GetUpProne`, and `GuitarCarryIdle` locomotion clips directly on Remy's
/// 67-bone Mixamo skeleton from his real imported `Idle` / `FastRun` clips without any mid-air Hips Y drop!
pub fn install_locomotion_jump_and_fall_clips(
    skel: &Skeleton,
    clips: &mut HashMap<String, AnimationClip>,
) {
    let idle_clip = clips
        .get("Idle")
        .or_else(|| {
            clips
                .iter()
                .find(|(k, _)| k.to_lowercase().contains("idle"))
                .map(|(_, v)| v)
        })
        .cloned();
    let Some(idle) = idle_clip else { return };
    let run_clip = clips
        .get("FastRun")
        .cloned()
        .unwrap_or_else(|| idle.clone());
    let aim_clip = clips
        .get("PistolIdle")
        .cloned()
        .unwrap_or_else(|| idle.clone());
    let bone_lowers: Vec<String> = skel.bones.iter().map(|b| b.name.to_lowercase()).collect();

    // 0. `JumpStart` (0.14s, non-looping): Coiled athletic anticipation crouch + arm backswing
    {
        let dur = 0.14f32;
        let steps = 8usize;
        let mut tracks: HashMap<usize, Vec<Keyframe>> = HashMap::new();
        for (bi, b) in skel.bones.iter().enumerate() {
            let nl = &bone_lowers[bi];
            let mut keys = Vec::with_capacity(steps + 1);
            let base_p = sample_or_bind(Some(&idle), bi, 0.0, b.local_bind_pose);
            for s in 0..=steps {
                let u = s as f32 / steps as f32;
                let crouch = (u * std::f32::consts::PI).sin();
                let mut pose = base_p;
                if nl.ends_with("spine1") || nl == "spine" {
                    pose.rotation =
                        (pose.rotation * Quat::from_rotation_x(crouch * 0.22)).normalize();
                } else if nl.contains("leftupleg") || nl.contains("rightupleg") {
                    pose.rotation =
                        (pose.rotation * Quat::from_rotation_x(-crouch * 0.48)).normalize();
                } else if nl.contains("leftleg") || nl.contains("rightleg") {
                    pose.rotation =
                        (pose.rotation * Quat::from_rotation_x(crouch * 0.78)).normalize();
                } else if nl.contains("leftarm") || nl.contains("rightarm") {
                    pose.rotation =
                        (pose.rotation * Quat::from_rotation_x(crouch * 0.40)).normalize();
                }
                keys.push(Keyframe {
                    time: u * dur,
                    transform: pose,
                });
            }
            tracks.insert(bi, keys);
        }
        clips.insert(
            "JumpStart".into(),
            AnimationClip {
                name: "JumpStart".into(),
                duration: dur,
                looping: false,
                tracks,
                notifies: vec![engine_animation::AnimNotify {
                    time: 0.05,
                    hook_name: "anim.jump_takeoff".into(),
                    payload: serde_json::json!({}),
                }],
            },
        );
    }

    // 1. `Jump` (0.48s, non-looping): Crisp upward ascent pose — ZERO Hips.translation.y drop so physics
    // cleanly owns vertical height without the visual mesh dipping mid-ascent!
    let dur = 0.48f32;
    let steps = 18usize;
    let mut jump_tracks: HashMap<usize, Vec<Keyframe>> = HashMap::new();
    for (bi, b) in skel.bones.iter().enumerate() {
        let nl = &bone_lowers[bi];
        let mut keys = Vec::with_capacity(steps + 1);
        let base_p = sample_or_bind(Some(&idle), bi, 0.0, b.local_bind_pose);
        let run_p = sample_or_bind(
            Some(&run_clip),
            bi,
            run_clip.duration * 0.22,
            b.local_bind_pose,
        );
        for s in 0..=steps {
            let u = s as f32 / steps as f32;
            let t = u * dur;
            // Monotonically rising athletic drive (0 -> 1 smoothly, never dropping back down during ascent!)
            let drive = (u * std::f32::consts::FRAC_PI_2).sin();
            let mut pose = base_p.lerp(run_p, drive * 0.45);

            if nl.contains("hips") || nl.contains("pelvis") {
                pose.translation = base_p.translation;
            } else if nl.ends_with("spine1") || nl == "spine" {
                pose.rotation = (pose.rotation * Quat::from_rotation_x(-drive * 0.07)).normalize();
            } else if nl.contains("leftupleg") {
                pose.rotation = (pose.rotation * Quat::from_rotation_x(-drive * 0.78)).normalize();
            } else if nl.contains("leftleg") {
                pose.rotation = (pose.rotation * Quat::from_rotation_x(drive * 1.05)).normalize();
            } else if nl.contains("rightupleg") {
                pose.rotation = (pose.rotation * Quat::from_rotation_x(-drive * 0.28)).normalize();
            } else if nl.contains("rightleg") {
                pose.rotation = (pose.rotation * Quat::from_rotation_x(drive * 0.45)).normalize();
            } else if nl.contains("leftarm") {
                pose.rotation = (pose.rotation
                    * Quat::from_rotation_x(-drive * 0.55)
                    * Quat::from_rotation_z(-drive * 0.24))
                .normalize();
            } else if nl.contains("rightarm") {
                pose.rotation = (pose.rotation
                    * Quat::from_rotation_x(-drive * 0.45)
                    * Quat::from_rotation_z(drive * 0.24))
                .normalize();
            }
            keys.push(Keyframe {
                time: t,
                transform: pose,
            });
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
                time: 0.04,
                hook_name: "anim.jump_takeoff".into(),
                payload: serde_json::json!({}),
            }],
        },
    );

    // 1b. `JumpApex` (0.34s, non-looping): Weightless apex suspension bridging ascent -> descent
    {
        let apex_dur = 0.34f32;
        let apex_steps = 12usize;
        let mut tracks: HashMap<usize, Vec<Keyframe>> = HashMap::new();
        for (bi, b) in skel.bones.iter().enumerate() {
            let nl = &bone_lowers[bi];
            let mut keys = Vec::with_capacity(apex_steps + 1);
            let base_p = sample_or_bind(Some(&idle), bi, 0.0, b.local_bind_pose);
            for s in 0..=apex_steps {
                let u = s as f32 / apex_steps as f32;
                let mut pose = base_p;
                let relax = 1.0 - u * 0.35;
                if nl.contains("hips") || nl.contains("pelvis") {
                    pose.translation = base_p.translation;
                } else if nl.contains("leftupleg") {
                    pose.rotation =
                        (pose.rotation * Quat::from_rotation_x(-0.62 * relax)).normalize();
                } else if nl.contains("leftleg") {
                    pose.rotation =
                        (pose.rotation * Quat::from_rotation_x(0.85 * relax)).normalize();
                } else if nl.contains("rightupleg") {
                    pose.rotation = (pose.rotation * Quat::from_rotation_x(-0.26)).normalize();
                } else if nl.contains("rightleg") {
                    pose.rotation = (pose.rotation * Quat::from_rotation_x(0.45)).normalize();
                } else if nl.contains("leftarm") {
                    pose.rotation = (pose.rotation * Quat::from_rotation_z(-0.38)).normalize();
                } else if nl.contains("rightarm") {
                    pose.rotation = (pose.rotation * Quat::from_rotation_z(0.38)).normalize();
                }
                keys.push(Keyframe {
                    time: u * apex_dur,
                    transform: pose,
                });
            }
            tracks.insert(bi, keys);
        }
        clips.insert(
            "JumpApex".into(),
            AnimationClip {
                name: "JumpApex".into(),
                duration: apex_dur,
                looping: false,
                tracks,
                notifies: Vec::new(),
            },
        );
    }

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
            keys.push(Keyframe {
                time: t,
                transform: pose,
            });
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

    // 3. `LandLight` (0.24s) & `LandHeavy` (0.52s): Shock-absorbing knee flex + torso brace -> stand recovery
    for (land_name, land_dur, flex_scale, hook_name) in [
        ("LandLight", 0.24f32, 0.48f32, "anim.land_light"),
        ("LandHeavy", 0.52f32, 1.05f32, "anim.land_heavy"),
    ] {
        let l_steps = 14usize;
        let mut tracks: HashMap<usize, Vec<Keyframe>> = HashMap::new();
        for (bi, b) in skel.bones.iter().enumerate() {
            let nl = &bone_lowers[bi];
            let mut keys = Vec::with_capacity(l_steps + 1);
            let base_p = sample_or_bind(Some(&idle), bi, 0.0, b.local_bind_pose);
            for s in 0..=l_steps {
                let u = s as f32 / l_steps as f32;
                let impact = if u <= 0.28 {
                    (u / 0.28 * std::f32::consts::FRAC_PI_2).sin()
                } else {
                    ((1.0 - u) / 0.72 * std::f32::consts::FRAC_PI_2)
                        .sin()
                        .max(0.0)
                };
                let mut pose = base_p;
                if nl.ends_with("spine1") || nl == "spine" {
                    pose.rotation = (pose.rotation
                        * Quat::from_rotation_x(0.24 * flex_scale * impact))
                    .normalize();
                } else if nl.contains("leftupleg") || nl.contains("rightupleg") {
                    pose.rotation = (pose.rotation
                        * Quat::from_rotation_x(-0.62 * flex_scale * impact))
                    .normalize();
                } else if nl.contains("leftleg") || nl.contains("rightleg") {
                    pose.rotation = (pose.rotation
                        * Quat::from_rotation_x(1.02 * flex_scale * impact))
                    .normalize();
                } else if nl.contains("leftarm") {
                    pose.rotation = (pose.rotation
                        * Quat::from_rotation_z(-0.26 * flex_scale * impact))
                    .normalize();
                } else if nl.contains("rightarm") {
                    pose.rotation = (pose.rotation
                        * Quat::from_rotation_z(0.26 * flex_scale * impact))
                    .normalize();
                }
                keys.push(Keyframe {
                    time: u * land_dur,
                    transform: pose,
                });
            }
            tracks.insert(bi, keys);
        }
        clips.insert(
            land_name.into(),
            AnimationClip {
                name: land_name.into(),
                duration: land_dur,
                looping: false,
                tracks,
                notifies: vec![engine_animation::AnimNotify {
                    time: 0.02,
                    hook_name: hook_name.into(),
                    payload: serde_json::json!({"heavy": flex_scale > 0.8}),
                }],
            },
        );
    }

    // 4. `Knockdown` (0.68s), `GetUpSupine` (0.65s), `GetUpProne` (0.65s): Smooth grounded knockdown & pose-matched recovery
    for (rec_name, rec_dur, is_getup, is_prone) in [
        ("Knockdown", 0.68f32, false, false),
        ("GetUpSupine", 0.65f32, true, false),
        ("GetUpProne", 0.65f32, true, true),
    ] {
        let r_steps = 16usize;
        let mut tracks: HashMap<usize, Vec<Keyframe>> = HashMap::new();
        for (bi, b) in skel.bones.iter().enumerate() {
            let nl = &bone_lowers[bi];
            let mut keys = Vec::with_capacity(r_steps + 1);
            let base_p = sample_or_bind(Some(&idle), bi, 0.0, b.local_bind_pose);
            for s in 0..=r_steps {
                let u = s as f32 / r_steps as f32;
                let down_w = if is_getup {
                    1.0 - (u * u * (3.0 - 2.0 * u))
                } else {
                    u * u * (3.0 - 2.0 * u)
                };
                let pitch_sign = if is_prone { 1.0f32 } else { -1.0f32 };
                let mut pose = base_p;
                if nl.contains("hips") || nl.contains("pelvis") {
                    pose.rotation = (pose.rotation
                        * Quat::from_rotation_x(pitch_sign * 1.38 * down_w))
                    .normalize();
                } else if nl.ends_with("spine1") || nl == "spine" {
                    pose.rotation = (pose.rotation
                        * Quat::from_rotation_x(
                            -pitch_sign * 0.25 * (down_w * std::f32::consts::PI).sin(),
                        ))
                    .normalize();
                } else if nl.contains("leftupleg") || nl.contains("rightupleg") {
                    let tuck = (down_w * std::f32::consts::PI).sin();
                    pose.rotation =
                        (pose.rotation * Quat::from_rotation_x(-0.65 * tuck)).normalize();
                } else if nl.contains("leftleg") || nl.contains("rightleg") {
                    let tuck = (down_w * std::f32::consts::PI).sin();
                    pose.rotation =
                        (pose.rotation * Quat::from_rotation_x(1.05 * tuck)).normalize();
                }
                keys.push(Keyframe {
                    time: u * rec_dur,
                    transform: pose,
                });
            }
            tracks.insert(bi, keys);
        }
        clips.insert(
            rec_name.into(),
            AnimationClip {
                name: rec_name.into(),
                duration: rec_dur,
                looping: false,
                tracks,
                notifies: Vec::new(),
            },
        );
    }

    // 5. `GuitarCarryIdle` (1.6s, looping): Two-handed low-ready Explorer guitar / heavy weapon carry stance
    {
        let g_dur = idle.duration.max(1.4);
        let g_steps = 24usize;
        let mut tracks: HashMap<usize, Vec<Keyframe>> = HashMap::new();
        for (bi, b) in skel.bones.iter().enumerate() {
            let nl = &bone_lowers[bi];
            let mut keys = Vec::with_capacity(g_steps + 1);
            for s in 0..=g_steps {
                let u = s as f32 / g_steps as f32;
                let t = u * g_dur;
                let mut pose = sample_or_bind(Some(&idle), bi, t, b.local_bind_pose);
                let aim_p = sample_or_bind(Some(&aim_clip), bi, t, b.local_bind_pose);
                let groove = (u * std::f32::consts::TAU).sin() * 0.03;
                if nl.contains("spine1") || nl.contains("spine2") {
                    pose.rotation =
                        (pose.rotation * Quat::from_rotation_x(0.04 + groove)).normalize();
                } else if nl.contains("rightarm") || nl.contains("rightforearm") {
                    pose = pose.lerp(aim_p, 0.34);
                    if nl.contains("rightarm") {
                        pose.rotation = (pose.rotation * Quat::from_rotation_x(0.28)).normalize();
                    }
                } else if nl.contains("leftarm") || nl.contains("leftforearm") {
                    pose = pose.lerp(aim_p, 0.42);
                    if nl.contains("leftarm") {
                        pose.rotation = (pose.rotation
                            * Quat::from_rotation_x(0.18)
                            * Quat::from_rotation_z(-0.14))
                        .normalize();
                    }
                }
                keys.push(Keyframe {
                    time: t,
                    transform: pose,
                });
            }
            tracks.insert(bi, keys);
        }
        clips.insert(
            "GuitarCarryIdle".into(),
            AnimationClip {
                name: "GuitarCarryIdle".into(),
                duration: g_dur,
                looping: true,
                tracks,
                notifies: Vec::new(),
            },
        );
    }

    install_combat_melee_clips(skel, clips);
}

/// Synthesizes upright, snappy, Remy-bind-pose-exact glTF-space unarmed & weapon combat clips
/// (`PunchLeft`, `PunchRight`, `KickRight`, `UppercutRight`, `GuitarSlashRight`, `MeleeHorizontal`,
/// `GuitarBackhand`, `GuitarOverheadSlam`, `GuitarPlaying`, `DeathBackward`) so combat NEVER relies
/// on unaligned raw FBX Hips tracks that tip the character onto the ground!
pub fn install_combat_melee_clips(skel: &Skeleton, clips: &mut HashMap<String, AnimationClip>) {
    let idle_clip = clips
        .get("Idle")
        .or_else(|| {
            clips
                .iter()
                .find(|(k, _)| {
                    k.to_lowercase().contains("idle") && !k.to_lowercase().contains("pistol")
                })
                .map(|(_, v)| v)
        })
        .cloned();
    let Some(idle) = idle_clip else { return };
    let aim_clip = clips
        .get("PistolIdle")
        .cloned()
        .unwrap_or_else(|| idle.clone());
    let shoot_clip = clips
        .get("Shooting")
        .cloned()
        .unwrap_or_else(|| aim_clip.clone());
    let bone_lowers: Vec<String> = skel.bones.iter().map(|b| b.name.to_lowercase()).collect();

    // Smooth strike envelope: quick explosive windup -> peak extension at `peak_u` -> clean recovery
    let strike_env = |u: f32, peak_u: f32| -> f32 {
        if u <= peak_u {
            (u / peak_u.max(0.05) * std::f32::consts::FRAC_PI_2).sin()
        } else {
            ((1.0 - u) / (1.0 - peak_u).max(0.05) * std::f32::consts::FRAC_PI_2)
                .sin()
                .max(0.0)
        }
    };

    // 1. `PunchLeft` (0.34s): Snappy Left Jab + Right Guard
    {
        let dur = 0.34_f32;
        let steps = 16usize;
        let mut tracks: HashMap<usize, Vec<Keyframe>> = HashMap::new();
        for (bi, b) in skel.bones.iter().enumerate() {
            let nl = &bone_lowers[bi];
            let mut keys = Vec::with_capacity(steps + 1);
            let base_p = sample_or_bind(Some(&idle), bi, 0.0, b.local_bind_pose);
            let shoot_p = sample_or_bind(Some(&shoot_clip), bi, 0.08, b.local_bind_pose);
            let guard_p = sample_or_bind(Some(&aim_clip), bi, 0.0, b.local_bind_pose);
            for s in 0..=steps {
                let u = s as f32 / steps as f32;
                let w = strike_env(u, 0.35);
                let mut pose = base_p;
                if nl.ends_with("spine1") || nl == "spine" {
                    pose.rotation = (pose.rotation
                        * Quat::from_rotation_y(-0.28 * w)
                        * Quat::from_rotation_x(0.08 * w))
                    .normalize();
                } else if nl.contains("leftshoulder")
                    || nl.contains("leftarm")
                    || nl.contains("leftforearm")
                    || nl.contains("lefthand")
                {
                    pose = base_p.lerp(shoot_p, (0.20 + 0.80 * w).clamp(0.0, 1.0));
                    if nl.contains("leftarm") {
                        pose.rotation =
                            (pose.rotation * Quat::from_rotation_x(-0.22 * w)).normalize();
                    }
                } else if nl.contains("rightarm") || nl.contains("rightforearm") {
                    pose = base_p.lerp(guard_p, 0.55 * w);
                }
                keys.push(Keyframe {
                    time: u * dur,
                    transform: pose,
                });
            }
            tracks.insert(bi, keys);
        }
        clips.insert(
            "PunchLeft".into(),
            AnimationClip {
                name: "PunchLeft".into(),
                duration: dur,
                looping: false,
                tracks,
                notifies: Vec::new(),
            },
        );
    }

    // 2. `PunchRight` (0.40s): Power Right Cross with Hip & Torso Twist
    {
        let dur = 0.40_f32;
        let steps = 18usize;
        let mut tracks: HashMap<usize, Vec<Keyframe>> = HashMap::new();
        for (bi, b) in skel.bones.iter().enumerate() {
            let nl = &bone_lowers[bi];
            let mut keys = Vec::with_capacity(steps + 1);
            let base_p = sample_or_bind(Some(&idle), bi, 0.0, b.local_bind_pose);
            let shoot_p = sample_or_bind(Some(&shoot_clip), bi, 0.08, b.local_bind_pose);
            let guard_p = sample_or_bind(Some(&aim_clip), bi, 0.0, b.local_bind_pose);
            for s in 0..=steps {
                let u = s as f32 / steps as f32;
                let w = strike_env(u, 0.38);
                let mut pose = base_p;
                if nl.contains("hips") {
                    pose.rotation = (pose.rotation * Quat::from_rotation_y(0.18 * w)).normalize();
                } else if nl.ends_with("spine1") || nl == "spine" {
                    pose.rotation = (pose.rotation
                        * Quat::from_rotation_y(0.34 * w)
                        * Quat::from_rotation_x(0.12 * w))
                    .normalize();
                } else if nl.contains("rightshoulder")
                    || nl.contains("rightarm")
                    || nl.contains("rightforearm")
                    || nl.contains("righthand")
                {
                    pose = base_p.lerp(shoot_p, (0.18 + 0.82 * w).clamp(0.0, 1.0));
                    if nl.contains("rightarm") {
                        pose.rotation =
                            (pose.rotation * Quat::from_rotation_x(-0.26 * w)).normalize();
                    }
                } else if nl.contains("leftarm") || nl.contains("leftforearm") {
                    pose = base_p.lerp(guard_p, 0.55 * w);
                }
                keys.push(Keyframe {
                    time: u * dur,
                    transform: pose,
                });
            }
            tracks.insert(bi, keys);
        }
        clips.insert(
            "PunchRight".into(),
            AnimationClip {
                name: "PunchRight".into(),
                duration: dur,
                looping: false,
                tracks,
                notifies: Vec::new(),
            },
        );
    }

    // 3. `KickRight` (0.48s): Athletic Roundhouse Kick (Planted Left Leg, High Whipping Right Kick)
    {
        let dur = 0.48_f32;
        let steps = 20usize;
        let mut tracks: HashMap<usize, Vec<Keyframe>> = HashMap::new();
        for (bi, b) in skel.bones.iter().enumerate() {
            let nl = &bone_lowers[bi];
            let mut keys = Vec::with_capacity(steps + 1);
            let base_p = sample_or_bind(Some(&idle), bi, 0.0, b.local_bind_pose);
            let guard_p = sample_or_bind(Some(&aim_clip), bi, 0.0, b.local_bind_pose);
            for s in 0..=steps {
                let u = s as f32 / steps as f32;
                let w = strike_env(u, 0.42);
                let chamber = if u < 0.28 {
                    (u / 0.28 * std::f32::consts::PI).sin()
                } else {
                    0.0
                };
                let mut pose = base_p;
                if nl.contains("hips") {
                    pose.rotation = (pose.rotation * Quat::from_rotation_y(0.46 * w)).normalize();
                } else if nl.ends_with("spine1") || nl == "spine" {
                    pose.rotation = (pose.rotation
                        * Quat::from_rotation_x(-0.18 * w)
                        * Quat::from_rotation_y(0.22 * w))
                    .normalize();
                } else if nl.contains("rightupleg") {
                    pose.rotation = (pose.rotation
                        * Quat::from_rotation_x(-1.32 * w)
                        * Quat::from_rotation_z(-0.36 * w))
                    .normalize();
                } else if nl.contains("rightleg") {
                    let knee = chamber * 1.10 + (1.0 - w) * 0.12;
                    pose.rotation =
                        (pose.rotation * Quat::from_rotation_x(knee * w.max(chamber))).normalize();
                } else if nl.contains("leftarm")
                    || nl.contains("rightarm")
                    || nl.contains("leftforearm")
                    || nl.contains("rightforearm")
                {
                    pose = base_p.lerp(guard_p, 0.65 * w);
                }
                keys.push(Keyframe {
                    time: u * dur,
                    transform: pose,
                });
            }
            tracks.insert(bi, keys);
        }
        clips.insert(
            "KickRight".into(),
            AnimationClip {
                name: "KickRight".into(),
                duration: dur,
                looping: false,
                tracks,
                notifies: Vec::new(),
            },
        );
    }

    // 4. `UppercutRight` (0.56s): Crouch Dip -> Explosive Rising Metal Uppercut
    {
        let dur = 0.56_f32;
        let steps = 20usize;
        let mut tracks: HashMap<usize, Vec<Keyframe>> = HashMap::new();
        for (bi, b) in skel.bones.iter().enumerate() {
            let nl = &bone_lowers[bi];
            let mut keys = Vec::with_capacity(steps + 1);
            let base_p = sample_or_bind(Some(&idle), bi, 0.0, b.local_bind_pose);
            let shoot_p = sample_or_bind(Some(&shoot_clip), bi, 0.08, b.local_bind_pose);
            for s in 0..=steps {
                let u = s as f32 / steps as f32;
                let dip = if u < 0.25 {
                    (u / 0.25 * std::f32::consts::PI).sin()
                } else {
                    0.0
                };
                let rise = strike_env((u - 0.14).max(0.0) / 0.86, 0.36);
                let mut pose = base_p;
                if nl.contains("hips") {
                    pose.translation.y += rise * 0.08 - dip * 0.09;
                    pose.rotation =
                        (pose.rotation * Quat::from_rotation_y(0.28 * rise)).normalize();
                } else if nl.ends_with("spine1") || nl == "spine" {
                    pose.rotation = (pose.rotation
                        * Quat::from_rotation_x(dip * 0.18 - rise * 0.14)
                        * Quat::from_rotation_y(0.36 * rise))
                    .normalize();
                } else if nl.contains("rightshoulder")
                    || nl.contains("rightarm")
                    || nl.contains("rightforearm")
                {
                    pose = base_p.lerp(shoot_p, rise.clamp(0.0, 1.0));
                    if nl.contains("rightarm") {
                        pose.rotation =
                            (pose.rotation * Quat::from_rotation_x(-0.55 * rise)).normalize();
                    } else if nl.contains("rightforearm") {
                        pose.rotation =
                            (pose.rotation * Quat::from_rotation_x(-0.45 * rise)).normalize();
                    }
                }
                keys.push(Keyframe {
                    time: u * dur,
                    transform: pose,
                });
            }
            tracks.insert(bi, keys);
        }
        clips.insert(
            "UppercutRight".into(),
            AnimationClip {
                name: "UppercutRight".into(),
                duration: dur,
                looping: false,
                tracks,
                notifies: Vec::new(),
            },
        );
    }

    // Helper for sweeping weapon attacks (`dir = +1.0` Forehand Right-to-Left, `dir = -1.0` Backhand Left-to-Right)
    let build_weapon_sweep = |name: &str, dur: f32, dir: f32| -> AnimationClip {
        let steps = 20usize;
        let mut tracks: HashMap<usize, Vec<Keyframe>> = HashMap::new();
        for (bi, b) in skel.bones.iter().enumerate() {
            let nl = &bone_lowers[bi];
            let mut keys = Vec::with_capacity(steps + 1);
            let base_p = sample_or_bind(Some(&idle), bi, 0.0, b.local_bind_pose);
            let shoot_p = sample_or_bind(Some(&shoot_clip), bi, 0.08, b.local_bind_pose);
            for s in 0..=steps {
                let u = s as f32 / steps as f32;
                // Wind up (-0.55*dir) -> whip across (+0.85*dir) -> settle back (0.0)
                let sweep = if u < 0.22 {
                    -(u / 0.22) * 0.52 * dir
                } else if u < 0.58 {
                    let k = (u - 0.22) / 0.36;
                    (-0.52 + k * 1.40) * dir
                } else {
                    let k = 1.0 - (u - 0.58) / 0.42;
                    0.88 * k * dir
                };
                let arm_up = strike_env(u, 0.42);
                let mut pose = base_p;
                if nl.contains("hips") {
                    pose.rotation =
                        (pose.rotation * Quat::from_rotation_y(sweep * 0.30)).normalize();
                } else if nl.ends_with("spine1") || nl == "spine" {
                    pose.rotation = (pose.rotation
                        * Quat::from_rotation_y(sweep * 0.48)
                        * Quat::from_rotation_x(0.10 * arm_up))
                    .normalize();
                } else if nl.contains("rightshoulder")
                    || nl.contains("rightarm")
                    || nl.contains("rightforearm")
                    || nl.contains("righthand")
                {
                    pose = base_p.lerp(shoot_p, (0.25 + 0.75 * arm_up).clamp(0.0, 1.0));
                    if nl.contains("rightarm") {
                        pose.rotation = (pose.rotation
                            * Quat::from_rotation_y(sweep * 0.45)
                            * Quat::from_rotation_x(-0.18 * arm_up))
                        .normalize();
                    }
                } else if nl.contains("leftarm") || nl.contains("leftforearm") {
                    pose = base_p.lerp(shoot_p, 0.45 * arm_up);
                }
                keys.push(Keyframe {
                    time: u * dur,
                    transform: pose,
                });
            }
            tracks.insert(bi, keys);
        }
        AnimationClip {
            name: name.into(),
            duration: dur,
            looping: false,
            tracks,
            notifies: Vec::new(),
        }
    };

    let slash_r = build_weapon_sweep("GuitarSlashRight", 0.44, 1.0);
    let mut melee_horiz = slash_r.clone();
    melee_horiz.name = "MeleeHorizontal".into();
    clips.insert("GuitarSlashRight".into(), slash_r);
    clips.insert("MeleeHorizontal".into(), melee_horiz);
    clips.insert(
        "GuitarBackhand".into(),
        build_weapon_sweep("GuitarBackhand", 0.48, -1.0),
    );

    // 5. `GuitarOverheadSlam` (0.62s): High Two-Handed Overhead Raise -> Crushing Downward Power-Chord Smash!
    {
        let dur = 0.62_f32;
        let steps = 22usize;
        let mut tracks: HashMap<usize, Vec<Keyframe>> = HashMap::new();
        for (bi, b) in skel.bones.iter().enumerate() {
            let nl = &bone_lowers[bi];
            let mut keys = Vec::with_capacity(steps + 1);
            let base_p = sample_or_bind(Some(&idle), bi, 0.0, b.local_bind_pose);
            let shoot_p = sample_or_bind(Some(&shoot_clip), bi, 0.08, b.local_bind_pose);
            for s in 0..=steps {
                let u = s as f32 / steps as f32;
                let arm_w = strike_env(u, 0.45);
                // Pitch: negative leans/raises up during windup (u < 0.34), positive slams downward (0.34..0.68)
                let pitch = if u < 0.34 {
                    -(u / 0.34 * std::f32::consts::FRAC_PI_2).sin() * 0.65
                } else if u < 0.65 {
                    let k = (u - 0.34) / 0.31;
                    -0.65 + k * 1.25
                } else {
                    (1.0 - (u - 0.65) / 0.35) * 0.60
                };
                let mut pose = base_p;
                if nl.contains("hips") {
                    pose.translation.y -= pitch.max(0.0) * 0.10;
                } else if nl.ends_with("spine1") || nl == "spine" {
                    pose.rotation =
                        (pose.rotation * Quat::from_rotation_x(pitch * 0.34)).normalize();
                } else if nl.contains("rightarm")
                    || nl.contains("leftarm")
                    || nl.contains("rightforearm")
                    || nl.contains("leftforearm")
                {
                    pose = base_p.lerp(shoot_p, (0.25 + 0.75 * arm_w).clamp(0.0, 1.0));
                    if nl.contains("rightarm") || nl.contains("leftarm") {
                        pose.rotation =
                            (pose.rotation * Quat::from_rotation_x(pitch * 0.75)).normalize();
                    }
                } else if nl.contains("leftupleg") || nl.contains("rightupleg") {
                    pose.rotation =
                        (pose.rotation * Quat::from_rotation_x(-pitch.max(0.0) * 0.40)).normalize();
                } else if nl.contains("leftleg") || nl.contains("rightleg") {
                    pose.rotation =
                        (pose.rotation * Quat::from_rotation_x(pitch.max(0.0) * 0.65)).normalize();
                }
                keys.push(Keyframe {
                    time: u * dur,
                    transform: pose,
                });
            }
            tracks.insert(bi, keys);
        }
        clips.insert(
            "GuitarOverheadSlam".into(),
            AnimationClip {
                name: "GuitarOverheadSlam".into(),
                duration: dur,
                looping: false,
                tracks,
                notifies: Vec::new(),
            },
        );
    }

    // 6. `GuitarPlaying` (1.0s looping): Upright Metal Riff Strumming + Headbanging for Skill Cinematics
    {
        let dur = 1.0_f32;
        let steps = 20usize;
        let mut tracks: HashMap<usize, Vec<Keyframe>> = HashMap::new();
        for (bi, b) in skel.bones.iter().enumerate() {
            let nl = &bone_lowers[bi];
            let mut keys = Vec::with_capacity(steps + 1);
            let base_p = sample_or_bind(Some(&idle), bi, 0.0, b.local_bind_pose);
            let guard_p = sample_or_bind(Some(&aim_clip), bi, 0.0, b.local_bind_pose);
            for s in 0..=steps {
                let u = s as f32 / steps as f32;
                let strum = (u * std::f32::consts::TAU * 3.0).sin();
                let headbang = (u * std::f32::consts::TAU * 2.0).sin();
                let mut pose = base_p;
                if nl.contains("head") || nl.contains("neck") {
                    pose.rotation =
                        (pose.rotation * Quat::from_rotation_x(headbang * 0.24)).normalize();
                } else if nl.ends_with("spine1") || nl == "spine" {
                    pose.rotation =
                        (pose.rotation * Quat::from_rotation_x(0.08 + headbang * 0.06)).normalize();
                } else if nl.contains("leftarm") || nl.contains("leftforearm") {
                    pose = base_p.lerp(guard_p, 0.72);
                } else if nl.contains("rightarm") || nl.contains("rightforearm") {
                    pose = base_p.lerp(guard_p, 0.58);
                    if nl.contains("rightforearm") {
                        pose.rotation =
                            (pose.rotation * Quat::from_rotation_x(strum * 0.28)).normalize();
                    }
                }
                keys.push(Keyframe {
                    time: u * dur,
                    transform: pose,
                });
            }
            tracks.insert(bi, keys);
        }
        clips.insert(
            "GuitarPlaying".into(),
            AnimationClip {
                name: "GuitarPlaying".into(),
                duration: dur,
                looping: true,
                tracks,
                notifies: Vec::new(),
            },
        );
    }

    // 7. `DeathBackward` (1.05s): Clean glTF-aligned knockdown onto the ground
    {
        let dur = 1.05_f32;
        let steps = 18usize;
        let mut tracks: HashMap<usize, Vec<Keyframe>> = HashMap::new();
        for (bi, b) in skel.bones.iter().enumerate() {
            let nl = &bone_lowers[bi];
            let mut keys = Vec::with_capacity(steps + 1);
            let base_p = sample_or_bind(Some(&idle), bi, 0.0, b.local_bind_pose);
            for s in 0..=steps {
                let u = s as f32 / steps as f32;
                let fall = (u * std::f32::consts::FRAC_PI_2).sin();
                let mut pose = base_p;
                if nl.contains("hips") {
                    pose.translation.y -= fall * 0.82;
                    pose.rotation =
                        (pose.rotation * Quat::from_rotation_x(-fall * 1.42)).normalize();
                } else if nl.contains("leftarm") {
                    pose.rotation =
                        (pose.rotation * Quat::from_rotation_z(-fall * 0.55)).normalize();
                } else if nl.contains("rightarm") {
                    pose.rotation =
                        (pose.rotation * Quat::from_rotation_z(fall * 0.55)).normalize();
                }
                keys.push(Keyframe {
                    time: u * dur,
                    transform: pose,
                });
            }
            tracks.insert(bi, keys);
        }
        clips.insert(
            "DeathBackward".into(),
            AnimationClip {
                name: "DeathBackward".into(),
                duration: dur,
                looping: false,
                tracks,
                notifies: Vec::new(),
            },
        );
    }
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
                .find(|(k, _)| {
                    k.to_lowercase().contains("idle") && !k.to_lowercase().contains("pistol")
                })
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
                keys.push(Keyframe {
                    time: t,
                    transform: pose,
                });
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
                keys.push(Keyframe {
                    time: t,
                    transform: pose,
                });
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
                keys.push(Keyframe {
                    time: t,
                    transform: pose,
                });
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
                        p.rotation =
                            (p.rotation * Quat::from_rotation_y(dir_sign * 0.08)).normalize();
                    }
                    p
                };
                pose.rotation = pose.rotation.normalize();
                keys.push(Keyframe {
                    time: t,
                    transform: pose,
                });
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

    // 5. `RE_DefensiveStab` (1.05s, non-looping): Authentic Resident Evil Remake Defensive Dagger Counter-Stab!
    //    - Phase 1 (0.00..0.24): Grapple brace & left-arm stiff-arm hold + right-arm high dagger draw/chamber
    //    - Phase 2 (0.24..0.52): Explosive torso twist & plunging downward-forward skull/neck stab (+ brief buried hit-stop)
    //    - Phase 3 (0.52..0.82): Wrench blade free & violent two-handed shove pushing the zombie backward
    //    - Phase 4 (0.82..1.05): Clean tactical recovery to RE_Idle guard
    {
        let shoot = clips
            .get("Shooting")
            .cloned()
            .unwrap_or_else(|| aim.clone());
        let dur = 1.05_f32;
        let steps = 34usize;
        let mut tracks: HashMap<usize, Vec<Keyframe>> = HashMap::new();

        for (bi, b) in skel.bones.iter().enumerate() {
            let nl = &bone_lowers[bi];
            let mut keys = Vec::with_capacity(steps + 1);
            let base_p = sample_or_bind(Some(&idle), bi, 0.0, b.local_bind_pose);
            let shoot_p = sample_or_bind(Some(&shoot), bi, 0.08, b.local_bind_pose);
            let aim_p = sample_or_bind(Some(&aim), bi, 0.0, b.local_bind_pose);

            for s in 0..=steps {
                let u = s as f32 / steps as f32;
                let t = u * dur;

                // Envelope 1: Left-arm defensive grapple hold (braces zombie chest from u=0.06..0.78)
                let hold_w = if u < 0.16 {
                    (u / 0.16 * std::f32::consts::FRAC_PI_2).sin()
                } else if u < 0.74 {
                    1.0
                } else {
                    ((1.0 - u) / 0.26 * std::f32::consts::FRAC_PI_2)
                        .sin()
                        .max(0.0)
                };

                // Envelope 2: Right-arm high dagger chamber windup (peaks at u=0.20)
                let chamber_w = if u < 0.26 {
                    (u / 0.26 * std::f32::consts::PI).sin()
                } else {
                    0.0
                };

                // Envelope 3: Explosive plunging stab into zombie neck/skull (peaks at u=0.38, holds buried until u=0.52)
                let plunge_w = if u < 0.20 {
                    0.0
                } else if u < 0.38 {
                    ((u - 0.20) / 0.18 * std::f32::consts::FRAC_PI_2).sin()
                } else if u < 0.52 {
                    1.0
                } else if u < 0.76 {
                    1.0 - (u - 0.52) / 0.24
                } else {
                    0.0
                };

                // Envelope 4: Violent shove-off push after wrenching blade free (u=0.54..0.84)
                let shove_w = if (0.52..0.86).contains(&u) {
                    ((u - 0.52) / 0.34 * std::f32::consts::PI).sin()
                } else {
                    0.0
                };

                let mut pose = base_p;

                if nl.contains("hips") {
                    // Athletic forward lunge on stab + slight drop for grounded power
                    pose.translation.y -= 0.055 * hold_w + 0.035 * plunge_w;
                    pose.translation.z += 0.11 * plunge_w + 0.07 * shove_w - 0.04 * chamber_w;
                    let yaw_twist = -0.22 * chamber_w + 0.32 * plunge_w + 0.10 * shove_w;
                    pose.rotation = (pose.rotation * Quat::from_rotation_y(yaw_twist)).normalize();
                } else if nl.ends_with("spine1") || nl == "spine" {
                    let twist = -0.26 * chamber_w + 0.38 * plunge_w + 0.12 * shove_w;
                    let lean = -0.14 * chamber_w + 0.24 * plunge_w + 0.18 * shove_w;
                    pose.rotation = (pose.rotation
                        * Quat::from_rotation_y(twist * 0.55)
                        * Quat::from_rotation_x(lean * 0.55))
                    .normalize();
                } else if nl.contains("neck") || nl.contains("head") {
                    // Keep eyes locked fiercely onto the zombie's head during stab
                    let focus_pitch = 0.12 * plunge_w - 0.06 * chamber_w;
                    pose.rotation =
                        (pose.rotation * Quat::from_rotation_x(focus_pitch)).normalize();
                } else if nl.contains("leftshoulder")
                    || nl.contains("leftarm")
                    || nl.contains("leftforearm")
                    || nl.contains("lefthand")
                {
                    // Left arm shoots forward to stiff-arm/pin the zombie's shoulder, then shoves hard!
                    let w_arm = (hold_w * 0.88 + shove_w * 0.25).clamp(0.0, 1.0);
                    pose = base_p.lerp(shoot_p, w_arm);
                    if nl.contains("leftarm") {
                        let push_pitch = -0.14 * hold_w - 0.22 * shove_w;
                        pose.rotation = (pose.rotation
                            * Quat::from_rotation_x(push_pitch)
                            * Quat::from_rotation_y(-0.14 * hold_w))
                        .normalize();
                    }
                } else if nl.contains("rightshoulder")
                    || nl.contains("rightarm")
                    || nl.contains("rightforearm")
                    || nl.contains("righthand")
                {
                    // Right arm chambers dagger high & back, then drives a brutal downward-forward stab into the zombie!
                    let raise = (chamber_w * 0.85 + plunge_w + shove_w * 0.70).clamp(0.0, 1.0);
                    let target_arm =
                        aim_p.lerp(shoot_p, (plunge_w + shove_w * 0.6).clamp(0.0, 1.0));
                    pose = base_p.lerp(target_arm, raise);
                    if nl.contains("rightarm") {
                        // Negative X raises high during chamber; positive X plunges downward into zombie collar/skull!
                        let arc_pitch = -0.68 * chamber_w + 0.26 * plunge_w - 0.12 * shove_w;
                        let arc_yaw = -0.32 * chamber_w + 0.18 * plunge_w;
                        pose.rotation = (pose.rotation
                            * Quat::from_rotation_x(arc_pitch)
                            * Quat::from_rotation_y(arc_yaw))
                        .normalize();
                    } else if nl.contains("rightforearm") {
                        // Cock elbow during windup, snap straight on stab impact
                        let elbow = -0.45 * chamber_w + 0.14 * plunge_w;
                        pose.rotation = (pose.rotation * Quat::from_rotation_x(elbow)).normalize();
                    } else if nl.contains("righthand") {
                        // Angle wrist downward on plunge so dagger blade drives cleanly into target
                        let wrist = -0.20 * chamber_w + 0.34 * plunge_w;
                        pose.rotation = (pose.rotation * Quat::from_rotation_x(wrist)).normalize();
                    }
                } else if nl.contains("leftupleg") {
                    // Front lead leg steps into braced combat stance
                    let flex = -0.28 * hold_w - 0.18 * plunge_w;
                    pose.rotation = (pose.rotation * Quat::from_rotation_x(flex)).normalize();
                } else if nl.contains("leftleg") {
                    let knee = 0.42 * hold_w + 0.22 * plunge_w;
                    pose.rotation = (pose.rotation * Quat::from_rotation_x(knee)).normalize();
                } else if nl.contains("rightupleg") {
                    // Rear drive leg pushes off ground during plunge & shove
                    let drive = 0.18 * plunge_w + 0.14 * shove_w;
                    pose.rotation = (pose.rotation * Quat::from_rotation_x(drive)).normalize();
                } else if nl.contains("rightleg") {
                    let knee = 0.22 * hold_w;
                    pose.rotation = (pose.rotation * Quat::from_rotation_x(knee)).normalize();
                }

                pose.rotation = pose.rotation.normalize();
                keys.push(Keyframe {
                    time: t,
                    transform: pose,
                });
            }
            tracks.insert(bi, keys);
        }

        clips.insert(
            "RE_DefensiveStab".into(),
            AnimationClip {
                name: "RE_DefensiveStab".into(),
                duration: dur,
                looping: false,
                tracks,
                notifies: vec![
                    engine_animation::AnimNotify {
                        time: 0.40,
                        hook_name: "anim.defensive_dagger_impact".into(),
                        payload: serde_json::json!({ "weapon": "DefenseDagger" }),
                    },
                    engine_animation::AnimNotify {
                        time: 0.62,
                        hook_name: "anim.defensive_dagger_shove".into(),
                        payload: serde_json::json!({ "weapon": "DefenseDagger" }),
                    },
                ],
            },
        );
    }

    // 7. `RE_WakeUpFromFloor` (4.60s): Opening Cutscene — Protagonist lies on the dark hotel floor,
    //    braces hand against the carpet, pushes upright, kneels, rises to standing posture, and
    //    turns head left-then-right in disorientation ("Dove mi trovo?").
    {
        let dur = 4.60_f32;
        let steps = 46usize;
        let smoothstep = |e0: f32, e1: f32, x: f32| -> f32 {
            let t = ((x - e0) / (e1 - e0).max(1e-4)).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };
        let mut tracks: HashMap<usize, Vec<Keyframe>> = HashMap::new();
        for (bi, b) in skel.bones.iter().enumerate() {
            let nl = &bone_lowers[bi];
            let mut keys = Vec::with_capacity(steps + 1);
            let base_p = sample_or_bind(Some(&idle), bi, 0.0, b.local_bind_pose);
            for s in 0..=steps {
                let u = s as f32 / steps as f32;
                // lying: 1.0 at start (0.0..0.18), transitions down to 0.0 by u=0.72
                let lying = 1.0 - smoothstep(0.14, 0.56, u);
                // kneel / crouch mid-phase peak around u=0.52..0.68
                let kneel = smoothstep(0.24, 0.52, u) * (1.0 - smoothstep(0.60, 0.84, u));
                // hand-brace push off floor around u=0.22..0.55
                let brace = smoothstep(0.16, 0.36, u) * (1.0 - smoothstep(0.48, 0.68, u));
                // groggy head look left -> right after standing (u=0.78..1.0)
                let look_phase = smoothstep(0.76, 0.98, u);
                let look_yaw =
                    (look_phase * std::f32::consts::TAU * 0.85).sin() * 0.42 * look_phase;

                let mut pose = base_p;
                if nl.contains("hips") {
                    // Lower hips near the floor while lying, then rise through kneel to standing!
                    let drop_cm = b.local_bind_pose.translation.y.abs().max(0.85);
                    pose.translation.y -= drop_cm * (0.82 * lying + 0.36 * kneel);
                    // Lie back on floor (-PI/2 pitch + slight side roll) -> upright
                    pose.rotation = (pose.rotation
                        * Quat::from_rotation_x(-1.42 * lying + 0.24 * kneel)
                        * Quat::from_rotation_z(0.22 * lying + 0.12 * brace))
                    .normalize();
                } else if nl.ends_with("spine1") || nl == "spine" {
                    let hunch = 0.28 * kneel + 0.14 * brace - 0.10 * lying;
                    pose.rotation = (pose.rotation
                        * Quat::from_rotation_x(hunch)
                        * Quat::from_rotation_y(-0.18 * brace + look_yaw * 0.22))
                    .normalize();
                } else if nl.contains("neck") || nl.contains("head") {
                    let lift = 0.32 * lying + 0.12 * kneel;
                    pose.rotation = (pose.rotation
                        * Quat::from_rotation_x(lift)
                        * Quat::from_rotation_y(look_yaw * 0.78))
                    .normalize();
                } else if nl.contains("rightarm") && !nl.contains("forearm") {
                    pose.rotation = (pose.rotation
                        * Quat::from_rotation_x(-0.85 * brace - 0.25 * lying)
                        * Quat::from_rotation_z(-0.45 * lying - 0.25 * brace))
                    .normalize();
                } else if nl.contains("rightforearm") {
                    pose.rotation = (pose.rotation
                        * Quat::from_rotation_x(-0.55 * brace - 0.25 * kneel))
                    .normalize();
                } else if nl.contains("leftarm") && !nl.contains("forearm") {
                    pose.rotation = (pose.rotation
                        * Quat::from_rotation_x(-0.45 * brace - 0.30 * lying)
                        * Quat::from_rotation_z(0.42 * lying + 0.18 * brace))
                    .normalize();
                } else if nl.contains("leftforearm") {
                    pose.rotation = (pose.rotation
                        * Quat::from_rotation_x(-0.40 * kneel - 0.30 * lying))
                    .normalize();
                } else if nl.contains("rightupleg") {
                    pose.rotation = (pose.rotation
                        * Quat::from_rotation_x(-1.15 * kneel - 0.22 * lying))
                    .normalize();
                } else if nl.contains("rightleg") {
                    pose.rotation = (pose.rotation
                        * Quat::from_rotation_x(1.35 * kneel + 0.35 * lying))
                    .normalize();
                } else if nl.contains("leftupleg") {
                    pose.rotation = (pose.rotation
                        * Quat::from_rotation_x(-0.78 * kneel - 0.15 * lying))
                    .normalize();
                } else if nl.contains("leftleg") {
                    pose.rotation = (pose.rotation
                        * Quat::from_rotation_x(1.10 * kneel + 0.25 * lying))
                    .normalize();
                }
                keys.push(Keyframe {
                    time: u * dur,
                    transform: pose,
                });
            }
            tracks.insert(bi, keys);
        }
        clips.insert(
            "RE_WakeUpFromFloor".into(),
            AnimationClip {
                name: "RE_WakeUpFromFloor".into(),
                duration: dur,
                looping: false,
                tracks,
                notifies: Vec::new(),
            },
        );
    }
}

/// Applies smooth Resident Evil Remake 3-level Aim Pitch (`aim_pitch_rad` in `-0.45..+0.45`:
/// positive = Aim Up, negative = Aim Down) across Remy's upper spine and neck while aiming/shooting.
pub fn apply_aim_pitch_to_poses(skel: &Skeleton, poses: &mut [BoneTransform], aim_pitch_rad: f32) {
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
