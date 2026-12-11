//! Decoupled Media UI Controllers: VideoPlayer, MusicPlayer & MediaTimeline (`engine_ui::media`).
//!
//! Clean architectural boundary (§43–§46):
//! - `engine_ui::media` owns playback state, seek/loop/speed/volume/subtitles, playlist/shuffle,
//!   waveform/spectrum ring buffers, and chapter markers.
//! - Heavy video decoding & audio mixing remain in dedicated media/audio services (never on the UI thread,
//!   zero mandatory heavy codec dependency for games that don't play video).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MediaPlaybackStatus {
    Stopped,
    Loading,
    Buffering,
    Playing,
    Paused,
    Ended,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MediaFitMode {
    Contain,
    Cover,
    Stretch,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaChapter {
    pub title: String,
    pub time_s: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubtitleCue {
    pub start_s: f64,
    pub end_s: f64,
    pub text: String,
}

/// Reusable Media Timeline state shared by VideoPlayer, MusicPlayer & Sequencer.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaTimelineState {
    pub position_s: f64,
    pub duration_s: f64,
    pub buffered_end_s: f64,
    pub loop_region: Option<(f64, f64)>,
    pub chapters: Vec<MediaChapter>,
}

impl Default for MediaTimelineState {
    fn default() -> Self {
        Self {
            position_s: 0.0,
            duration_s: 0.0,
            buffered_end_s: 0.0,
            loop_region: None,
            chapters: Vec::new(),
        }
    }
}

impl MediaTimelineState {
    pub fn seek(&mut self, time_s: f64) {
        self.position_s = time_s.clamp(0.0, self.duration_s.max(0.0));
    }

    pub fn progress_norm(&self) -> f32 {
        if self.duration_s <= 1e-4 {
            0.0
        } else {
            (self.position_s / self.duration_s).clamp(0.0, 1.0) as f32
        }
    }
}

/// Screen-space & World-space Video Player UI controller with subtitle sync & frame-drop telemetry.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoPlayerController {
    pub asset_path: String,
    pub status: MediaPlaybackStatus,
    pub timeline: MediaTimelineState,
    pub playback_speed: f32,
    pub volume: f32,
    pub muted: bool,
    pub looping: bool,
    pub fullscreen: bool,
    pub fit_mode: MediaFitMode,
    pub subtitles_enabled: bool,
    pub subtitles: Vec<SubtitleCue>,
    pub dropped_frames: u64,
    pub error_message: Option<String>,
}

impl Default for VideoPlayerController {
    fn default() -> Self {
        Self {
            asset_path: String::new(),
            status: MediaPlaybackStatus::Stopped,
            timeline: MediaTimelineState::default(),
            playback_speed: 1.0,
            volume: 1.0,
            muted: false,
            looping: false,
            fullscreen: false,
            fit_mode: MediaFitMode::Contain,
            subtitles_enabled: true,
            subtitles: Vec::new(),
            dropped_frames: 0,
            error_message: None,
        }
    }
}

impl VideoPlayerController {
    pub fn play(&mut self) {
        if self.status != MediaPlaybackStatus::Error {
            self.status = MediaPlaybackStatus::Playing;
        }
    }
    pub fn pause(&mut self) {
        if self.status == MediaPlaybackStatus::Playing {
            self.status = MediaPlaybackStatus::Paused;
        }
    }
    pub fn stop(&mut self) {
        self.status = MediaPlaybackStatus::Stopped;
        self.timeline.position_s = 0.0;
    }

    pub fn tick(&mut self, dt_s: f64) {
        if self.status != MediaPlaybackStatus::Playing {
            return;
        }
        self.timeline.position_s += dt_s.max(0.0) * self.playback_speed.clamp(0.1, 4.0) as f64;
        if let Some((ls, le)) = self.timeline.loop_region {
            if self.timeline.position_s >= le && le > ls {
                self.timeline.position_s = ls;
                return;
            }
        }
        if self.timeline.duration_s > 0.0 && self.timeline.position_s >= self.timeline.duration_s {
            if self.looping {
                self.timeline.position_s %= self.timeline.duration_s;
            } else {
                self.timeline.position_s = self.timeline.duration_s;
                self.status = MediaPlaybackStatus::Ended;
            }
        }
    }

    pub fn active_subtitle(&self) -> Option<&str> {
        if !self.subtitles_enabled {
            return None;
        }
        let t = self.timeline.position_s;
        self.subtitles
            .iter()
            .find(|c| t >= c.start_s && t <= c.end_s)
            .map(|c| c.text.as_str())
    }
}

/// Music / Radio Player UI controller bound to an existing AudioBus (never blocks real-time audio thread!).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioTrackMetadata {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub cover_asset: Option<String>,
    pub duration_s: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MusicPlayerController {
    pub audio_bus: String,
    pub status: MediaPlaybackStatus,
    pub playlist: Vec<AudioTrackMetadata>,
    pub current_index: usize,
    pub timeline: MediaTimelineState,
    pub volume: f32,
    pub muted: bool,
    pub repeat: bool,
    pub shuffle: bool,
    pub spectrum_bins: Vec<f32>,
}

impl Default for MusicPlayerController {
    fn default() -> Self {
        Self {
            audio_bus: "Music".into(),
            status: MediaPlaybackStatus::Stopped,
            playlist: Vec::new(),
            current_index: 0,
            timeline: MediaTimelineState::default(),
            volume: 0.85,
            muted: false,
            repeat: true,
            shuffle: false,
            spectrum_bins: vec![0.0; 32],
        }
    }
}

impl MusicPlayerController {
    pub fn next_track(&mut self) {
        if self.playlist.is_empty() {
            return;
        }
        self.current_index = (self.current_index + 1) % self.playlist.len();
        self.timeline.position_s = 0.0;
        self.timeline.duration_s = self.playlist[self.current_index].duration_s;
    }

    pub fn previous_track(&mut self) {
        if self.playlist.is_empty() {
            return;
        }
        self.current_index = (self.current_index + self.playlist.len() - 1) % self.playlist.len();
        self.timeline.position_s = 0.0;
        self.timeline.duration_s = self.playlist[self.current_index].duration_s;
    }

    pub fn current_track(&self) -> Option<&AudioTrackMetadata> {
        self.playlist.get(self.current_index)
    }
}
