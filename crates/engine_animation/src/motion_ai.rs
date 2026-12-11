//! Motion Matching Database, ARKit/FACS Facial & Lip-Sync Engine, and Offline/Extensible AI Motion Engine (`engine_animation::motion_ai`).

use crate::{AnimationClip, Keyframe, Skeleton};
use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

// ============================================================================
// 1. MOTION MATCHING DATABASE (NEAREST-NEIGHBOR POSE + TRAJECTORY SEARCH)
// ============================================================================

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct MotionFeature {
    pub clip_index: usize,
    pub time_s: f32,
    pub root_vel: Vec3,
    pub future_pos_05s: Vec3,
    pub left_foot_local: Vec3,
    pub right_foot_local: Vec3,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MotionDatabase {
    pub features: Vec<MotionFeature>,
}

impl MotionDatabase {
    /// Finds the lowest-cost `(clip_index, time_s, cost)` matching current feet & desired trajectory.
    pub fn query(
        &self,
        desired_vel: Vec3,
        desired_future_pos: Vec3,
        cur_l_foot: Vec3,
        cur_r_foot: Vec3,
    ) -> Option<(usize, f32, f32)> {
        let mut best: Option<(usize, f32, f32)> = None;
        for f in &self.features {
            let cost = (f.root_vel - desired_vel).length_squared() * 2.0
                + (f.future_pos_05s - desired_future_pos).length_squared() * 1.5
                + (f.left_foot_local - cur_l_foot).length_squared()
                + (f.right_foot_local - cur_r_foot).length_squared();
            if best.map(|b| cost < b.2).unwrap_or(true) {
                best = Some((f.clip_index, f.time_s, cost));
            }
        }
        best
    }
}

// ============================================================================
// 2. FACIAL ANIMATION & PHONEME-TO-VISEME LIP SYNC (ARKit / FACS COMPATIBLE)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FacialExpression {
    Neutral,
    Smile,
    Sad,
    Angry,
    Surprised,
    Fear,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FacialRigState {
    pub blendshapes: BTreeMap<String, f32>,
    pub eye_yaw_deg: f32,
    pub eye_pitch_deg: f32,
    pub blink_timer_s: f32,
}

impl FacialRigState {
    pub fn apply_expression(&mut self, expr: FacialExpression, intensity: f32) {
        let w = intensity.clamp(0.0, 1.0);
        match expr {
            FacialExpression::Neutral => self.blendshapes.clear(),
            FacialExpression::Smile => {
                self.blendshapes.insert("mouthSmileLeft".into(), w);
                self.blendshapes.insert("mouthSmileRight".into(), w);
                self.blendshapes.insert("cheekSquintLeft".into(), w * 0.5);
            }
            FacialExpression::Sad => {
                self.blendshapes.insert("mouthFrownLeft".into(), w);
                self.blendshapes.insert("browInnerUp".into(), w * 0.8);
            }
            FacialExpression::Angry => {
                self.blendshapes.insert("browDownLeft".into(), w);
                self.blendshapes.insert("browDownRight".into(), w);
                self.blendshapes.insert("jawForward".into(), w * 0.4);
            }
            FacialExpression::Surprised => {
                self.blendshapes.insert("eyeWideLeft".into(), w);
                self.blendshapes.insert("eyeWideRight".into(), w);
                self.blendshapes.insert("jawOpen".into(), w * 0.65);
            }
            FacialExpression::Fear => {
                self.blendshapes.insert("browInnerUp".into(), w);
                self.blendshapes.insert("mouthStretchLeft".into(), w * 0.7);
            }
        }
    }

    /// Maps speech phonemes (`"AA"`, `"EE"`, `"OO"`, `"MBP"`, `"FV"`) to ARKit mouth visemes with coarticulation smoothing.
    pub fn apply_phoneme_viseme(&mut self, phoneme: &str, smoothing_alpha: f32) {
        let (jaw, funnel, press) = match phoneme.to_uppercase().as_str() {
            "AA" | "AH" => (0.80, 0.10, 0.0),
            "EE" | "IH" => (0.25, 0.0, 0.0),
            "OO" | "UW" => (0.35, 0.85, 0.0),
            "MBP" | "M" | "B" | "P" => (0.05, 0.0, 0.90),
            "FV" | "F" | "V" => (0.15, 0.20, 0.45),
            _ => (0.0, 0.0, 0.0),
        };
        let a = smoothing_alpha.clamp(0.05, 1.0);
        let lerp_bs = |map: &mut BTreeMap<String, f32>, key: &str, target: f32| {
            let cur = map.get(key).copied().unwrap_or(0.0);
            map.insert(key.into(), cur + (target - cur) * a);
        };
        lerp_bs(&mut self.blendshapes, "jawOpen", jaw);
        lerp_bs(&mut self.blendshapes, "mouthFunnel", funnel);
        lerp_bs(&mut self.blendshapes, "mouthPressLeft", press);
    }

    /// Procedural natural blinking + eye-tracking convergence.
    pub fn tick_procedural(&mut self, dt: f32, look_dir_local: Vec3) {
        self.blink_timer_s = (self.blink_timer_s + dt) % 4.2;
        let blink = if self.blink_timer_s > 4.05 {
            ((self.blink_timer_s - 4.05) / 0.15 * std::f32::consts::PI)
                .sin()
                .clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.blendshapes.insert("eyeBlinkLeft".into(), blink);
        self.blendshapes.insert("eyeBlinkRight".into(), blink);
        let d = look_dir_local.normalize_or_zero();
        self.eye_yaw_deg = d.x.atan2(d.z.max(0.1)).to_degrees().clamp(-30.0, 30.0);
        self.eye_pitch_deg = (-d.y.clamp(-1.0, 1.0).asin())
            .to_degrees()
            .clamp(-20.0, 20.0);
    }
}

// ============================================================================
// 3. LOCAL DETERMINISTIC AI MOTION ENGINE (TEXT-TO-ANIMATION & CLIP EDITING)
// ============================================================================

/// Generates a real validated `AnimationClip` from natural-language motion prompts (offline, zero cloud dependency).
pub fn generate_clip_from_prompt(
    skel: &Skeleton,
    prompt: &str,
    duration_s: f32,
    fps: f32,
) -> AnimationClip {
    let p = prompt.to_lowercase();
    let duration = duration_s.clamp(0.25, 30.0);
    let frames = ((duration * fps.clamp(15.0, 60.0)).ceil() as usize).max(4);
    let is_run = p.contains("run") || p.contains("corsa") || p.contains("sprint");
    let is_wave = p.contains("wave") || p.contains("salut");
    let is_limp = p.contains("limp") || p.contains("zoppic");
    let freq = if is_run { 3.0 } else { 1.5 };
    let swing = if is_run { 0.85 } else { 0.45 };

    let mut tracks: HashMap<usize, Vec<Keyframe>> = HashMap::new();
    for (bi, b) in skel.bones.iter().enumerate() {
        let lower = b.name.to_lowercase();
        let mut kfs = Vec::with_capacity(frames + 1);
        for f in 0..=frames {
            let u = f as f32 / frames as f32;
            let time = u * duration;
            let phase = u * std::f32::consts::TAU * freq;
            let mut tr = b.local_bind_pose;

            if lower.contains("hip") || lower.contains("pelvis") {
                let bob = phase.sin().abs() * if is_run { 0.08 } else { 0.03 };
                tr.translation.y += bob;
                if is_limp {
                    tr.rotation *= Quat::from_rotation_z(phase.sin().max(0.0) * 0.14);
                }
            } else if lower.contains("thigh") || lower.contains("upleg") {
                let is_left = lower.contains("left") || lower.ends_with("_l");
                let sign = if is_left { 1.0 } else { -1.0 };
                let amp = if is_limp && is_left {
                    swing * 0.45
                } else {
                    swing
                };
                tr.rotation *= Quat::from_rotation_x(phase.sin() * amp * sign);
            } else if is_wave
                && (lower.contains("right") || lower.ends_with("_r"))
                && lower.contains("arm")
            {
                tr.rotation *= Quat::from_rotation_z(1.2 + (phase * 2.0).sin() * 0.35);
            } else if lower.contains("arm") {
                let is_left = lower.contains("left") || lower.ends_with("_l");
                let sign = if is_left { -1.0 } else { 1.0 };
                tr.rotation *= Quat::from_rotation_x(phase.sin() * (swing * 0.6) * sign);
            }
            kfs.push(Keyframe {
                time,
                transform: tr,
            });
        }
        tracks.insert(bi, kfs);
    }

    AnimationClip {
        name: format!(
            "AI_Generated_{}",
            if is_wave {
                "Wave"
            } else if is_run {
                "Run"
            } else if is_limp {
                "Limp"
            } else {
                "Walk"
            }
        ),
        duration,
        looping: true,
        tracks,
        notifies: Vec::new(),
    }
}

/// Applies non-destructive natural-language edits to an existing `AnimationClip`
/// (e.g. `"slow down 20%"`, `"make seamless loop"`, `"speed up 25%"`).
pub fn edit_clip_by_instruction(clip: &AnimationClip, instruction: &str) -> AnimationClip {
    let mut out = clip.clone();
    let ins = instruction.to_lowercase();

    if ins.contains("slow") || ins.contains("rallenta") {
        let factor = 1.25_f32;
        out.duration *= factor;
        for kfs in out.tracks.values_mut() {
            for kf in kfs {
                kf.time *= factor;
            }
        }
    } else if ins.contains("fast") || ins.contains("speed") || ins.contains("velociz") {
        let factor = 0.80_f32;
        out.duration *= factor;
        for kfs in out.tracks.values_mut() {
            for kf in kfs {
                kf.time *= factor;
            }
        }
    }

    if ins.contains("loop") {
        out.looping = true;
        for kfs in out.tracks.values_mut() {
            if kfs.len() >= 2 {
                let first = kfs[0].transform;
                if let Some(last) = kfs.last_mut() {
                    last.transform = first;
                }
            }
        }
    }
    out
}
