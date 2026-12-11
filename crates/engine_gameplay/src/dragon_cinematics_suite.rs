//! DragonCamera (11 Modes), Cinematic Sequencer & 10 Executable Templates
//! (MANDATO P01 — WS31, WS32, WS33).
//!
//! Zero direct modifications to Vulkan rendering, TAA projection, or motion vectors.

use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

// ─── 1. WS31: Universal Camera System (11 Modes + Collision Adapter) ─────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DragonCameraMode {
    FirstPerson,
    ThirdPerson,
    OverTheShoulder,
    TopDown,
    Isometric,
    SideScrolling,
    Fighting,
    Racing,
    Free,
    Spectator,
    Cinematic,
}

impl DragonCameraMode {
    pub const ALL: [DragonCameraMode; 11] = [
        Self::FirstPerson,
        Self::ThirdPerson,
        Self::OverTheShoulder,
        Self::TopDown,
        Self::Isometric,
        Self::SideScrolling,
        Self::Fighting,
        Self::Racing,
        Self::Free,
        Self::Spectator,
        Self::Cinematic,
    ];
}

/// Decoupled camera collision adapter (e.g. physics spring-arm sweep).
pub trait CameraCollisionAdapter {
    fn resolve_arm(&self, pivot: Vec3, desired_eye: Vec3) -> Vec3;
}

pub struct UnobstructedCameraAdapter;
impl CameraCollisionAdapter for UnobstructedCameraAdapter {
    fn resolve_arm(&self, _pivot: Vec3, desired_eye: Vec3) -> Vec3 {
        desired_eye
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DragonCameraState {
    pub mode: DragonCameraMode,
    pub eye: [f32; 3],
    pub target: [f32; 3],
    pub fov_deg: f32,
    pub arm_distance: f32,
    pub lag_speed: f32,
    pub shake_trauma: f32,
    pub recoil_pitch_deg: f32,
}

impl DragonCameraState {
    pub fn preset(mode: DragonCameraMode) -> Self {
        let (fov, dist, offset) = match mode {
            DragonCameraMode::FirstPerson => (90.0, 0.0, [0.0, 1.7, 0.0]),
            DragonCameraMode::ThirdPerson => (68.0, 4.5, [0.0, 2.2, -4.5]),
            DragonCameraMode::OverTheShoulder => (60.0, 2.4, [0.7, 1.7, -2.4]),
            DragonCameraMode::TopDown => (50.0, 16.0, [0.0, 16.0, -3.0]),
            DragonCameraMode::Isometric => (42.0, 18.0, [11.0, 14.0, -11.0]),
            DragonCameraMode::SideScrolling => (55.0, 10.0, [0.0, 2.0, -10.0]),
            DragonCameraMode::Fighting => (50.0, 7.5, [0.0, 2.0, -7.5]),
            DragonCameraMode::Racing => (78.0, 5.2, [0.0, 2.0, -5.2]),
            DragonCameraMode::Free => (75.0, 0.0, [0.0, 3.0, -5.0]),
            DragonCameraMode::Spectator => (75.0, 0.0, [0.0, 6.0, -8.0]),
            DragonCameraMode::Cinematic => (38.0, 4.0, [2.0, 1.8, -4.0]),
        };
        Self {
            mode,
            eye: offset,
            target: [0.0, 1.2, 0.0],
            fov_deg: fov,
            arm_distance: dist,
            lag_speed: 10.0,
            shake_trauma: 0.0,
            recoil_pitch_deg: 0.0,
        }
    }

    pub fn add_shake(&mut self, trauma: f32) {
        self.shake_trauma = (self.shake_trauma + trauma).clamp(0.0, 1.0);
    }

    pub fn add_recoil(&mut self, pitch_deg: f32) {
        self.recoil_pitch_deg = (self.recoil_pitch_deg + pitch_deg).clamp(-25.0, 25.0);
    }

    pub fn update_follow(
        &mut self,
        pivot: Vec3,
        dt: f32,
        collision: &dyn CameraCollisionAdapter,
    ) {
        let cur_eye = Vec3::from_array(self.eye);
        let desired = pivot + Vec3::new(0.0, 2.0, -self.arm_distance);
        let resolved = collision.resolve_arm(pivot, desired);
        let alpha = (dt * self.lag_speed).clamp(0.0, 1.0);
        let next = cur_eye.lerp(resolved, alpha);
        self.eye = next.to_array();
        self.target = pivot.to_array();
        self.shake_trauma = (self.shake_trauma - dt * 1.8).max(0.0);
        self.recoil_pitch_deg *= 1.0 - (dt * 12.0).clamp(0.0, 1.0);
    }

    pub fn frame_multi_target(&mut self, targets: &[Vec3]) {
        if targets.is_empty() {
            return;
        }
        let sum: Vec3 = targets.iter().copied().sum();
        let center = sum / targets.len() as f32;
        let max_spread = targets
            .iter()
            .map(|p| p.distance(center))
            .fold(2.0f32, f32::max);
        self.target = center.to_array();
        self.arm_distance = (max_spread * 2.2).clamp(4.0, 30.0);
        self.eye = (center + Vec3::new(0.0, 2.0, -self.arm_distance)).to_array();
    }
}

// ─── 2. WS32: Multi-Track Cinematic Sequencer with Skip & State Restore ──────

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SequenceTrackKind {
    CameraCut,
    Transform,
    AnimationCue,
    AudioCue,
    DialogueCue,
    Subtitle,
    UiToggle,
    GameplayEvent,
    VfxCue,
    Property,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SequenceCueKey {
    pub time_s: f32,
    pub track: SequenceTrackKind,
    pub label: String,
    pub payload: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DragonCinematicAsset {
    pub id: String,
    pub title: String,
    pub duration_s: f32,
    pub looping: bool,
    pub lock_gameplay_input: bool,
    pub keys: Vec<SequenceCueKey>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PreSequenceRestoreState {
    pub camera_mode: DragonCameraMode,
    pub gameplay_input_locked: bool,
    pub restored_flags: BTreeMap<String, String>,
}

#[derive(Debug, Clone)]
pub struct DragonSequencerPlayer {
    pub active: Option<DragonCinematicAsset>,
    pub cursor_s: f32,
    pub playing: bool,
    pub gameplay_input_locked: bool,
    pub pre_state: Option<PreSequenceRestoreState>,
    pub fired_keys: Vec<usize>,
    pub emitted_cues: Vec<SequenceCueKey>,
}

impl Default for DragonSequencerPlayer {
    fn default() -> Self {
        Self {
            active: None,
            cursor_s: 0.0,
            playing: false,
            gameplay_input_locked: false,
            pre_state: None,
            fired_keys: Vec::new(),
            emitted_cues: Vec::new(),
        }
    }
}

impl DragonSequencerPlayer {
    pub fn play(&mut self, asset: DragonCinematicAsset, restore_state: PreSequenceRestoreState) {
        self.gameplay_input_locked = asset.lock_gameplay_input;
        self.pre_state = Some(restore_state);
        self.active = Some(asset);
        self.cursor_s = 0.0;
        self.playing = true;
        self.fired_keys.clear();
        self.emitted_cues.clear();
    }

    pub fn scrub(&mut self, time_s: f32) {
        if let Some(ref seq) = self.active {
            self.cursor_s = time_s.clamp(0.0, seq.duration_s);
        }
    }

    pub fn step_frame(&mut self, fps: f32) -> Vec<SequenceCueKey> {
        self.advance(1.0 / fps.max(1.0))
    }

    pub fn advance(&mut self, dt: f32) -> Vec<SequenceCueKey> {
        let mut newly_fired = Vec::new();
        if !self.playing {
            return newly_fired;
        }
        let Some(ref seq) = self.active else {
            return newly_fired;
        };
        self.cursor_s += dt.max(0.0);

        for (idx, key) in seq.keys.iter().enumerate() {
            if key.time_s <= self.cursor_s && !self.fired_keys.contains(&idx) {
                self.fired_keys.push(idx);
                self.emitted_cues.push(key.clone());
                newly_fired.push(key.clone());
            }
        }

        if self.cursor_s >= seq.duration_s {
            if seq.looping {
                self.cursor_s = 0.0;
                self.fired_keys.clear();
            } else {
                self.finish_and_restore();
            }
        }
        newly_fired
    }

    /// Skips immediately to end, firing remaining mandatory gameplay events and restoring pre-cutscene state.
    pub fn skip(&mut self) -> Option<PreSequenceRestoreState> {
        if let Some(ref seq) = self.active {
            for (idx, key) in seq.keys.iter().enumerate() {
                if matches!(key.track, SequenceTrackKind::GameplayEvent)
                    && !self.fired_keys.contains(&idx)
                {
                    self.fired_keys.push(idx);
                    self.emitted_cues.push(key.clone());
                }
            }
        }
        self.finish_and_restore()
    }

    fn finish_and_restore(&mut self) -> Option<PreSequenceRestoreState> {
        self.playing = false;
        self.active = None;
        if let Some(ref pre) = self.pre_state {
            self.gameplay_input_locked = pre.gameplay_input_locked;
        } else {
            self.gameplay_input_locked = false;
        }
        self.pre_state.clone()
    }
}

// ─── 3. WS33: 10 Executable Cinematic Templates ──────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CinematicTemplateKind {
    GameIntro,
    CinematicConversation,
    CharacterPresentation,
    BossEntrance,
    SceneTransition,
    QuestCompletion,
    CameraFlyThrough,
    VehiclePresentation,
    CombatSequence,
    NarrativeEnding,
}

impl CinematicTemplateKind {
    pub const ALL: [CinematicTemplateKind; 10] = [
        Self::GameIntro,
        Self::CinematicConversation,
        Self::CharacterPresentation,
        Self::BossEntrance,
        Self::SceneTransition,
        Self::QuestCompletion,
        Self::CameraFlyThrough,
        Self::VehiclePresentation,
        Self::CombatSequence,
        Self::NarrativeEnding,
    ];
}

pub fn build_cinematic_template(kind: CinematicTemplateKind) -> DragonCinematicAsset {
    let (id, title, duration, sub, ev) = match kind {
        CinematicTemplateKind::GameIntro => ("seq_game_intro", "Game Introduction", 6.0, "Welcome to RedDragonEngine.", "intro.done"),
        CinematicTemplateKind::CinematicConversation => ("seq_conversation", "Cinematic Conversation", 5.0, "We must secure the citadel.", "conv.done"),
        CinematicTemplateKind::CharacterPresentation => ("seq_char_intro", "Character Presentation", 4.0, "Hero enters the arena.", "char.shown"),
        CinematicTemplateKind::BossEntrance => ("seq_boss_intro", "Boss Entrance", 5.5, "The Citadel Warden awakens!", "boss.fight_start"),
        CinematicTemplateKind::SceneTransition => ("seq_scene_trans", "Scene Transition", 3.0, "Travelling to High Citadel...", "scene.loaded"),
        CinematicTemplateKind::QuestCompletion => ("seq_quest_done", "Quest Completion", 4.0, "Quest Completed!", "quest.celebrated"),
        CinematicTemplateKind::CameraFlyThrough => ("seq_flythrough", "Camera Fly-Through", 8.0, "Overview of the world.", "flythrough.done"),
        CinematicTemplateKind::VehiclePresentation => ("seq_vehicle", "Vehicle Presentation", 4.5, "Prototype GT Ready.", "vehicle.ready"),
        CinematicTemplateKind::CombatSequence => ("seq_combat", "Combat Finisher Sequence", 3.5, "Decisive Strike!", "combat.finisher_done"),
        CinematicTemplateKind::NarrativeEnding => ("seq_ending", "Narrative Ending", 7.0, "A new dawn rises.", "ending.credits"),
    };

    DragonCinematicAsset {
        id: id.into(),
        title: title.into(),
        duration_s: duration,
        looping: false,
        lock_gameplay_input: true,
        keys: vec![
            SequenceCueKey {
                time_s: 0.0,
                track: SequenceTrackKind::CameraCut,
                label: "Establishing Shot".into(),
                payload: "cam_wide".into(),
            },
            SequenceCueKey {
                time_s: 0.25,
                track: SequenceTrackKind::AudioCue,
                label: "Stinger".into(),
                payload: format!("sfx_{id}"),
            },
            SequenceCueKey {
                time_s: 0.5,
                track: SequenceTrackKind::Subtitle,
                label: "Subtitle".into(),
                payload: sub.into(),
            },
            SequenceCueKey {
                time_s: duration - 0.1,
                track: SequenceTrackKind::GameplayEvent,
                label: "Completion Event".into(),
                payload: ev.into(),
            },
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_11_camera_modes_and_multi_target_framing_work() {
        assert_eq!(DragonCameraMode::ALL.len(), 11);
        let adapter = UnobstructedCameraAdapter;
        for mode in DragonCameraMode::ALL {
            let mut cam = DragonCameraState::preset(mode);
            cam.add_shake(0.5);
            cam.add_recoil(4.0);
            cam.update_follow(Vec3::new(10.0, 0.0, 5.0), 0.016, &adapter);
            assert!(cam.shake_trauma < 0.5);
            assert!(cam.recoil_pitch_deg < 4.0);
        }
        let mut fight = DragonCameraState::preset(DragonCameraMode::Fighting);
        fight.frame_multi_target(&[Vec3::new(-4.0, 0.0, 0.0), Vec3::new(4.0, 0.0, 0.0)]);
        assert!((fight.target[0]).abs() < 1e-4);
    }

    #[test]
    fn all_10_cinematic_templates_play_skip_serialize_and_restore_state() {
        assert_eq!(CinematicTemplateKind::ALL.len(), 10);
        let restore = PreSequenceRestoreState {
            camera_mode: DragonCameraMode::ThirdPerson,
            gameplay_input_locked: false,
            restored_flags: BTreeMap::new(),
        };

        for kind in CinematicTemplateKind::ALL {
            let asset = build_cinematic_template(kind);
            // Round-trip serialization
            let json = serde_json::to_string(&asset).unwrap();
            let loaded: DragonCinematicAsset = serde_json::from_str(&json).unwrap();

            // Full playback
            let mut player = DragonSequencerPlayer::default();
            player.play(loaded.clone(), restore.clone());
            assert!(player.gameplay_input_locked);
            while player.playing {
                player.advance(0.5);
            }
            assert!(!player.gameplay_input_locked);
            assert_eq!(player.emitted_cues.len(), 4);

            // Skip mid-sequence still fires mandatory GameplayEvent and restores input lock
            let mut skipper = DragonSequencerPlayer::default();
            skipper.play(loaded, restore.clone());
            skipper.advance(0.3);
            let restored = skipper.skip().unwrap();
            assert_eq!(restored.camera_mode, DragonCameraMode::ThirdPerson);
            assert!(!skipper.gameplay_input_locked);
            assert!(skipper
                .emitted_cues
                .iter()
                .any(|c| c.track == SequenceTrackKind::GameplayEvent));
        }
    }
}
