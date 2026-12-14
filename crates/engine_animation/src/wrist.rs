//! Bake wrist constraints once, before cross-fades, preview sampling and gameplay IK.
use crate::retarget::{classify_semantic_joint, SemanticJoint::*};
use crate::{AnimationClip, Keyframe, Skeleton};
use glam::{Quat, Vec3};

/// Angles in radians. A rig can override the clip defaults before baking.
#[derive(Clone, Copy, Debug)]
pub struct WristProfile {
    pub max_swing: f32,
    pub max_twist: f32,
    pub max_transfer: f32,
    pub forearm_share: f32,
}

impl WristProfile {
    pub fn locomotion(tag: &str, articulated: bool) -> Option<Self> {
        // Open, rigid hands exaggerate the same bend that reads as a relaxed
        // hand on a rig with curled fingers. Keep more range on dynamic clips.
        let swing: f32 = match tag {
            "Idle" | "IdleRelaxed" | "Walk" | "WalkStandard" | "WalkStrut" | "WalkBack"
            | "WalkArcRight" | "WalkStrafeL" | "WalkStrafeR" | "CrouchWalk" | "CrouchIdle" => 12.,
            "Run" | "FastRun" | "Jog" | "Sprint" | "SprintStart" | "RunBack" | "RunStairs"
            | "RunStrafeL" | "RunStrafeR" | "WalkStop" | "RunStop" | "TurnLeft" | "TurnRight"
            | "TurnLeft90" | "Turn180" | "PivotLeft" | "PivotRight" | "ChangeDirection" => 21.,
            "Jump" | "JumpDown" | "JumpApex" | "Landing" | "LandSoft" | "HardLanding"
            | "FallingToLanding" => 38.,
            _ => return None,
        };
        Some(Self {
            max_swing: (swing * if articulated { 1.4 } else { 1. }).to_radians(),
            max_twist: 18_f32.to_radians(),
            max_transfer: 55_f32.to_radians(),
            forearm_share: 0.65,
        })
    }
}

fn soften(angle: f32, limit: f32) -> f32 {
    let zone = limit * 0.5;
    if angle.abs() <= zone {
        return angle;
    }
    angle.signum() * zone * (1. + ((angle.abs() - zone) / zone).tanh())
}

fn constrain(
    arm: Quat,
    hand: Quat,
    bind: Quat,
    axis: Vec3,
    profile: WristProfile,
    previous: &mut Option<f32>,
) -> (Quat, Quat) {
    // Decompose in forearm space (twist * swing), not the wrist's local axes.
    // Moving twist across the joint leaves the wrist position and, below
    // the soft limits, the full world-space palm orientation unchanged.
    let delta = (hand * bind.inverse()).normalize();
    let delta = if delta.w < 0. { -delta } else { delta };
    let projection = delta.xyz().dot(axis);
    // Unwrap before splitting: +179 and -179 degrees must not put the
    // forearm on opposite sides. A pure half-turn swing has undefined roll.
    let mut angle = if projection * projection + delta.w * delta.w < 1e-8 {
        previous.unwrap_or(0.)
    } else {
        2. * projection.atan2(delta.w)
    };
    if let Some(last) = *previous {
        let tau = std::f32::consts::TAU;
        angle += ((last - angle) / tau).round() * tau;
    }
    *previous = Some(angle);
    let swing = (Quat::from_axis_angle(axis, -angle) * delta).normalize();
    let (direction, bend) = (if swing.w < 0. { -swing } else { swing }).to_axis_angle();
    let roll = soften(
        angle * profile.forearm_share.clamp(0., 1.),
        profile.max_transfer.max(1e-4),
    );
    let residual = soften(angle - roll, profile.max_twist.max(1e-4));
    let limited = soften(bend, profile.max_swing.max(1e-4));
    (
        (arm * Quat::from_axis_angle(axis, roll)).normalize(),
        (Quat::from_axis_angle(axis, residual) * Quat::from_axis_angle(direction, limited) * bind)
            .normalize(),
    )
}

/// Returns `true` if `arm` already owns a twist/roll child bone with non-bind animated keys.
fn has_authored_twist_track(skel: &Skeleton, clip: &AnimationClip, arm: usize) -> bool {
    skel.bones.iter().enumerate().any(|(bi, b)| {
        let nl = b.name.to_ascii_lowercase();
        b.parent == Some(arm)
            && (nl.contains("twist") || nl.contains("roll"))
            && clip.tracks.get(&bi).is_some_and(|kfs| {
                kfs.iter()
                    .any(|k| k.transform.rotation.angle_between(b.local_bind_pose.rotation) > 0.01)
            })
    })
}

/// Finds a passive distal forearm twist helper leaf bone under `arm` (sibling of `hand` placed >= 35% toward the wrist).
fn find_distal_forearm_twist_helper(skel: &Skeleton, arm: usize, hand: usize) -> Option<usize> {
    let hand_dist = skel.bones.get(hand)?.local_bind_pose.translation.length();
    if hand_dist < 1e-4 {
        return None;
    }
    skel.bones.iter().enumerate().find_map(|(bi, b)| {
        let nl = b.name.to_ascii_lowercase();
        let is_leaf = !skel.bones.iter().any(|child| child.parent == Some(bi));
        (bi != hand
            && b.parent == Some(arm)
            && is_leaf
            && (nl.contains("twist") || nl.contains("roll"))
            && b.local_bind_pose.translation.length() >= 0.35 * hand_dist)
            .then_some(bi)
    })
}

/// Call once on each resolved catalog entry, including aliases. Missing finger
/// tracks keep the rig's neutral bind transforms via AnimationClip::sample_bone.
pub fn prepare_locomotion(skel: &Skeleton, tag: &str, clip: &mut AnimationClip) {
    for (hand, bone) in skel.bones.iter().enumerate() {
        let expected = match classify_semantic_joint(&bone.name) {
            Some(LeftHand) => LeftForearm,
            Some(RightHand) => RightForearm,
            _ => continue,
        };
        let Some(arm) = bone.parent.filter(|&p| {
            skel.bones
                .get(p)
                .is_some_and(|b| classify_semantic_joint(&b.name) == Some(expected))
        }) else {
            continue;
        };
        if has_authored_twist_track(skel, clip, arm) {
            continue;
        }
        let articulated = skel.bones.iter().filter(|b| b.parent == Some(hand)).count() > 1;
        if let Some(profile) = WristProfile::locomotion(tag, articulated) {
            bake_wrist(skel, clip, arm, hand, profile);
        }
    }
}

pub fn bake_wrist(
    skel: &Skeleton,
    clip: &mut AnimationClip,
    arm: usize,
    hand: usize,
    profile: WristProfile,
) {
    let Some(wrist) = skel.bones.get(hand).filter(|b| b.parent == Some(arm)) else {
        return;
    };
    let Some(forearm) = skel.bones.get(arm) else {
        return;
    };
    let Some(axis) = wrist.local_bind_pose.translation.try_normalize() else {
        return;
    };
    let Some(keys) = clip.tracks.get(&hand).filter(|v| !v.is_empty()) else {
        return;
    };
    // Imported tracks can have different sampling rates. Reconstruct both at
    // their union so a sparse forearm track cannot drop the wrist's roll.
    let mut times: Vec<_> = keys
        .iter()
        .chain(clip.tracks.get(&arm).into_iter().flatten())
        .map(|k| k.time)
        .collect();
    times.sort_by(f32::total_cmp);
    times.dedup();
    let distal_twist = (!has_authored_twist_track(skel, clip, arm))
        .then(|| find_distal_forearm_twist_helper(skel, arm, hand))
        .flatten();
    let mut arms = Vec::with_capacity(times.len());
    let mut hands = Vec::with_capacity(times.len());
    let mut twists = distal_twist.map(|_| Vec::with_capacity(times.len()));
    let mut previous = None;
    for time in times {
        let mut a = clip.sample_bone(arm, time, forearm.local_bind_pose);
        let mut h = clip.sample_bone(hand, time, wrist.local_bind_pose);
        (a.rotation, h.rotation) = constrain(
            a.rotation,
            h.rotation,
            wrist.local_bind_pose.rotation,
            axis,
            profile,
            &mut previous,
        );
        for (track, mut transform) in [(&mut arms, a), (&mut hands, h)] {
            if track
                .last()
                .is_some_and(|k: &Keyframe| k.transform.rotation.dot(transform.rotation) < 0.)
            {
                transform.rotation = -transform.rotation;
            }
            track.push(Keyframe { time, transform });
        }
        if let (Some(tw_idx), Some(ref mut tw_track)) = (distal_twist, &mut twists) {
            let tw_bind = skel.bones[tw_idx].local_bind_pose;
            let hand_rel = (h.rotation * wrist.local_bind_pose.rotation.inverse()).normalize();
            let hand_rel = if hand_rel.w < 0.0 { -hand_rel } else { hand_rel };
            let proj = axis * hand_rel.xyz().dot(axis);
            let twist_q = Quat::from_xyzw(proj.x, proj.y, proj.z, hand_rel.w);
            let mut tw_tf = tw_bind;
            if twist_q.length_squared() > 1e-8 {
                let half_follow = Quat::IDENTITY.slerp(twist_q.normalize(), 0.5);
                tw_tf.rotation = (half_follow * tw_bind.rotation).normalize();
            }
            if tw_track
                .last()
                .is_some_and(|k: &Keyframe| k.transform.rotation.dot(tw_tf.rotation) < 0.)
            {
                tw_tf.rotation = -tw_tf.rotation;
            }
            tw_track.push(Keyframe {
                time,
                transform: tw_tf,
            });
        }
    }
    clip.tracks.insert(arm, arms);
    clip.tracks.insert(hand, hands);
    if let (Some(tw_idx), Some(tw_track)) = (distal_twist, twists) {
        clip.tracks.insert(tw_idx, tw_track);
    }
}
