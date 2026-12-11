//! Multi-Track Cinematic Sequencer (Timecode, Cubic Hermite Curves, Cutscene Skip with
//! Essential State Events, Nested Cycle Detection), Deterministic Replay Recorder
//! (Ring-Buffer + Alternative Camera Playback), and Photo Mode Controller.

use crate::cinematic::optics::{CameraPose, CineLensSpec};
use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// Standard cinema & game frame rates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FrameRate {
    Fps24,
    Fps25,
    Fps30,
    Fps60,
    Fps120,
}

impl FrameRate {
    pub fn as_f32(&self) -> f32 {
        match self {
            Self::Fps24 => 24.0,
            Self::Fps25 => 25.0,
            Self::Fps30 => 30.0,
            Self::Fps60 => 60.0,
            Self::Fps120 => 120.0,
        }
    }

    pub fn format_timecode(&self, time_s: f32) -> String {
        let fps = self.as_f32().round() as u32;
        let total_frames = (time_s.max(0.0) * self.as_f32()).floor() as u32;
        let ff = total_frames % fps;
        let total_secs = total_frames / fps;
        let ss = total_secs % 60;
        let mm = (total_secs / 60) % 60;
        let hh = total_secs / 3600;
        format!("{hh:02}:{mm:02}:{ss:02}:{ff:02}")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CurveInterpolation {
    Step,
    Linear,
    CubicHermite,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FloatKeyframe {
    pub time_s: f32,
    pub value: f32,
    pub in_tangent: f32,
    pub out_tangent: f32,
    pub interp: CurveInterpolation,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FloatTrack {
    pub property_name: String,
    pub keyframes: Vec<FloatKeyframe>,
}

impl FloatTrack {
    pub fn evaluate(&self, time_s: f32) -> f32 {
        if self.keyframes.is_empty() {
            return 0.0;
        }
        if time_s <= self.keyframes[0].time_s {
            return self.keyframes[0].value;
        }
        let last = self.keyframes.len() - 1;
        if time_s >= self.keyframes[last].time_s {
            return self.keyframes[last].value;
        }
        let idx = self
            .keyframes
            .partition_point(|k| k.time_s <= time_s)
            .clamp(1, last);
        let a = self.keyframes[idx - 1];
        let b = self.keyframes[idx];
        let dt = (b.time_s - a.time_s).max(1e-6);
        let t = ((time_s - a.time_s) / dt).clamp(0.0, 1.0);
        match a.interp {
            CurveInterpolation::Step => a.value,
            CurveInterpolation::Linear => a.value + (b.value - a.value) * t,
            CurveInterpolation::CubicHermite => {
                let t2 = t * t;
                let t3 = t2 * t;
                let h00 = 2.0 * t3 - 3.0 * t2 + 1.0;
                let h10 = t3 - 2.0 * t2 + t;
                let h01 = -2.0 * t3 + 3.0 * t2;
                let h11 = t3 - t2;
                h00 * a.value + h10 * dt * a.out_tangent + h01 * b.value + h11 * dt * b.in_tangent
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TransformKeyframe {
    pub time_s: f32,
    pub position: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransformTrack {
    pub entity_name: String,
    pub keyframes: Vec<TransformKeyframe>,
}

impl TransformTrack {
    pub fn evaluate(&self, time_s: f32) -> (Vec3, Quat, Vec3) {
        if self.keyframes.is_empty() {
            return (Vec3::ZERO, Quat::IDENTITY, Vec3::ONE);
        }
        if time_s <= self.keyframes[0].time_s {
            let k = self.keyframes[0];
            return (k.position, k.rotation.normalize(), k.scale);
        }
        let last = self.keyframes.len() - 1;
        if time_s >= self.keyframes[last].time_s {
            let k = self.keyframes[last];
            return (k.position, k.rotation.normalize(), k.scale);
        }
        let idx = self
            .keyframes
            .partition_point(|k| k.time_s <= time_s)
            .clamp(1, last);
        let a = self.keyframes[idx - 1];
        let b = self.keyframes[idx];
        let t = ((time_s - a.time_s) / (b.time_s - a.time_s).max(1e-6)).clamp(0.0, 1.0);
        (
            a.position.lerp(b.position, t),
            a.rotation
                .normalize()
                .slerp(b.rotation.normalize(), t)
                .normalize(),
            a.scale.lerp(b.scale, t),
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CameraCutSegment {
    pub start_s: f32,
    pub end_s: f32,
    pub camera_id: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SequenceEvent {
    pub time_s: f32,
    pub event_name: String,
    pub payload: String,
    /// When `true`, skipping the cutscene MUST still fire this event so gameplay state stays valid.
    pub essential_on_skip: bool,
}

/// Complete serializable multi-track cinematic sequence.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CinematicSequence {
    pub name: String,
    pub frame_rate: FrameRate,
    pub duration_s: f32,
    pub looping: bool,
    pub camera_cuts: Vec<CameraCutSegment>,
    pub transform_tracks: Vec<TransformTrack>,
    pub float_tracks: Vec<FloatTrack>,
    pub events: Vec<SequenceEvent>,
    /// Names of nested sub-sequences referenced by this master sequence.
    pub nested_sequences: Vec<String>,
}

impl CinematicSequence {
    pub fn new(name: impl Into<String>, frame_rate: FrameRate, duration_s: f32) -> Self {
        Self {
            name: name.into(),
            frame_rate,
            duration_s: duration_s.max(0.01),
            looping: false,
            camera_cuts: Vec::new(),
            transform_tracks: Vec::new(),
            float_tracks: Vec::new(),
            events: Vec::new(),
            nested_sequences: Vec::new(),
        }
    }

    pub fn active_camera_at(&self, time_s: f32) -> Option<u32> {
        self.camera_cuts
            .iter()
            .find(|c| time_s >= c.start_s && time_s < c.end_s)
            .map(|c| c.camera_id)
    }

    pub fn to_ron_string(&self) -> Result<String, String> {
        ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default())
            .map_err(|e| e.to_string())
    }

    pub fn from_ron_str(src: &str) -> Result<Self, String> {
        ron::from_str(src).map_err(|e| e.to_string())
    }

    /// Detect cyclic references across a map of sequences before playback.
    pub fn validate_no_cycles(
        root_name: &str,
        library: &HashMap<String, CinematicSequence>,
    ) -> Result<(), String> {
        fn dfs(
            curr: &str,
            lib: &HashMap<String, CinematicSequence>,
            visiting: &mut HashSet<String>,
            visited: &mut HashSet<String>,
        ) -> Result<(), String> {
            if visiting.contains(curr) {
                return Err(format!("cyclic nested sequence detected: '{curr}'"));
            }
            if visited.contains(curr) {
                return Ok(());
            }
            visiting.insert(curr.to_string());
            if let Some(seq) = lib.get(curr) {
                for child in &seq.nested_sequences {
                    dfs(child, lib, visiting, visited)?;
                }
            }
            visiting.remove(curr);
            visited.insert(curr.to_string());
            Ok(())
        }
        let mut visiting = HashSet::new();
        let mut visited = HashSet::new();
        dfs(root_name, library, &mut visiting, &mut visited)
    }
}

/// Evaluation snapshot produced by `SequencePlayer::step` or `seek`.
#[derive(Debug, Clone, Default)]
pub struct SequenceEvalOutput {
    pub time_s: f32,
    pub timecode: String,
    pub active_camera_id: Option<u32>,
    pub fired_events: Vec<SequenceEvent>,
    pub float_values: Vec<(String, f32)>,
    pub transforms: Vec<(String, Vec3, Quat, Vec3)>,
    pub finished: bool,
}

/// Stateful playback controller with scrubbing, playback speed, and safe Cutscene Skip.
#[derive(Debug, Clone)]
pub struct SequencePlayer {
    pub time_s: f32,
    pub speed: f32,
    pub playing: bool,
}

impl Default for SequencePlayer {
    fn default() -> Self {
        Self {
            time_s: 0.0,
            speed: 1.0,
            playing: false,
        }
    }
}

impl SequencePlayer {
    pub fn play(&mut self) {
        self.playing = true;
    }

    pub fn pause(&mut self) {
        self.playing = false;
    }

    pub fn seek(&mut self, seq: &CinematicSequence, target_s: f32) -> SequenceEvalOutput {
        self.time_s = target_s.clamp(0.0, seq.duration_s);
        self.evaluate_at(
            seq,
            self.time_s,
            Vec::new(),
            self.time_s >= seq.duration_s && !seq.looping,
        )
    }

    pub fn step(&mut self, seq: &CinematicSequence, dt: f32) -> SequenceEvalOutput {
        let prev = self.time_s;
        let mut finished = false;
        if self.playing {
            self.time_s += dt * self.speed;
            if self.time_s >= seq.duration_s {
                if seq.looping {
                    self.time_s %= seq.duration_s;
                } else {
                    self.time_s = seq.duration_s;
                    self.playing = false;
                    finished = true;
                }
            }
        }
        let fired: Vec<SequenceEvent> = seq
            .events
            .iter()
            .filter(|e| e.time_s > prev && e.time_s <= self.time_s)
            .cloned()
            .collect();
        self.evaluate_at(seq, self.time_s, fired, finished)
    }

    /// Skip the cutscene cleanly to its end while emitting EVERY remaining `essential_on_skip`
    /// event in chronological order so quests, doors, inventory, and AI states stay valid.
    pub fn skip_to_end(&mut self, seq: &CinematicSequence) -> SequenceEvalOutput {
        let prev = self.time_s;
        let mut essential: Vec<SequenceEvent> = seq
            .events
            .iter()
            .filter(|e| e.essential_on_skip && e.time_s >= prev && e.time_s <= seq.duration_s)
            .cloned()
            .collect();
        essential.sort_by(|a, b| a.time_s.total_cmp(&b.time_s));
        self.time_s = seq.duration_s;
        self.playing = false;
        self.evaluate_at(seq, self.time_s, essential, true)
    }

    fn evaluate_at(
        &self,
        seq: &CinematicSequence,
        t: f32,
        fired_events: Vec<SequenceEvent>,
        finished: bool,
    ) -> SequenceEvalOutput {
        let float_values = seq
            .float_tracks
            .iter()
            .map(|tr| (tr.property_name.clone(), tr.evaluate(t)))
            .collect();
        let transforms = seq
            .transform_tracks
            .iter()
            .map(|tr| {
                let (p, r, s) = tr.evaluate(t);
                (tr.entity_name.clone(), p, r, s)
            })
            .collect();
        SequenceEvalOutput {
            time_s: t,
            timecode: seq.frame_rate.format_timecode(t),
            active_camera_id: seq.active_camera_at(t),
            fired_events,
            float_values,
            transforms,
            finished,
        }
    }
}

/// Entity transform snapshot stored per frame inside the Replay Ring Buffer.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct ReplayEntityState {
    pub entity_id: u64,
    pub position: Vec3,
    pub rotation: Quat,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReplayFrame {
    pub time_s: f32,
    pub original_camera: CameraPose,
    pub entities: Vec<ReplayEntityState>,
}

/// Bounded ring-buffer replay recorder supporting scrub/seek and alternative playback cameras.
#[derive(Debug, Clone)]
pub struct ReplayRecorder {
    max_frames: usize,
    frames: Vec<ReplayFrame>,
    write_cursor: usize,
    filled: bool,
}

impl ReplayRecorder {
    pub fn new(max_frames: usize) -> Self {
        Self {
            max_frames: max_frames.max(2),
            frames: Vec::with_capacity(max_frames.min(4096)),
            write_cursor: 0,
            filled: false,
        }
    }

    pub fn len(&self) -> usize {
        self.frames.len()
    }

    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }

    pub fn record_frame(&mut self, frame: ReplayFrame) {
        if self.frames.len() < self.max_frames {
            self.frames.push(frame);
            self.write_cursor = self.frames.len() % self.max_frames;
            if self.frames.len() == self.max_frames {
                self.filled = true;
            }
        } else {
            self.frames[self.write_cursor] = frame;
            self.write_cursor = (self.write_cursor + 1) % self.max_frames;
            self.filled = true;
        }
    }

    fn chronological_index(&self, logical_idx: usize) -> usize {
        if !self.filled {
            logical_idx
        } else {
            (self.write_cursor + logical_idx) % self.max_frames
        }
    }

    /// Sample the recorded scene at `time_s`, optionally viewing through an alternative camera
    /// (FreeCam, OrbitCam, or DirectorCam) instead of the original recorded gameplay camera.
    pub fn sample_at(
        &self,
        time_s: f32,
        override_camera: Option<CameraPose>,
    ) -> Option<ReplayFrame> {
        if self.frames.is_empty() {
            return None;
        }
        let n = self.frames.len();
        let mut chosen = self.chronological_index(n - 1);
        for i in 0..n {
            let idx = self.chronological_index(i);
            if self.frames[idx].time_s >= time_s {
                chosen = idx;
                break;
            }
        }
        let mut frame = self.frames[chosen].clone();
        if let Some(alt_cam) = override_camera {
            frame.original_camera = alt_cam;
        }
        Some(frame)
    }
}

/// Interactive Photo Mode controller with free-orbit bounds, lens/exposure overrides, and time pause.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PhotoModeController {
    pub active: bool,
    pub max_radius_from_anchor_m: f32,
    pub anchor: Vec3,
    pub pose: CameraPose,
    pub roll_deg: f32,
    pub show_rule_of_thirds_grid: bool,
    pub time_scale_override: f32,
}

impl Default for PhotoModeController {
    fn default() -> Self {
        Self {
            active: false,
            max_radius_from_anchor_m: 15.0,
            anchor: Vec3::ZERO,
            pose: CameraPose::default(),
            roll_deg: 0.0,
            show_rule_of_thirds_grid: true,
            time_scale_override: 0.0,
        }
    }
}

impl PhotoModeController {
    pub fn enter(&mut self, anchor: Vec3, current_pose: CameraPose) {
        self.active = true;
        self.anchor = anchor;
        self.pose = current_pose;
        self.roll_deg = 0.0;
    }

    pub fn move_bounded(&mut self, delta_world: Vec3) {
        let desired = self.pose.position + delta_world;
        let offset = desired - self.anchor;
        let clamped = if offset.length() > self.max_radius_from_anchor_m {
            self.anchor + offset.normalize() * self.max_radius_from_anchor_m
        } else {
            desired
        };
        self.pose.position = clamped;
    }

    pub fn set_lens_preset(&mut self, lens: CineLensSpec) {
        self.pose.lens = lens;
    }
}
