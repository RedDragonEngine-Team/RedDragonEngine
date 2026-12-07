//! Interactive Music Director & UE5 Quartz-Style Musical Clock.
//! Tracks BPM, Bar, Beat, Beat-Phase, and smooth vertical stem layering (`Explore`, `Tension`, `Combat`, `Boss`).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MusicState {
    Explore,
    Tension,
    Combat,
    Boss,
}

impl MusicState {
    pub const ALL: [MusicState; 4] = [
        MusicState::Explore,
        MusicState::Tension,
        MusicState::Combat,
        MusicState::Boss,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Explore => "Explore",
            Self::Tension => "Tension",
            Self::Combat => "Combat",
            Self::Boss => "Boss",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuartzClock {
    pub bpm: f32,
    pub beats_per_bar: u32,
    pub running: bool,
    pub total_beats: f64,
    pub current_bar: u32,
    pub current_beat: u32,
    pub beat_phase: f32,
}

impl Default for QuartzClock {
    fn default() -> Self {
        Self {
            bpm: 120.0,
            beats_per_bar: 4,
            running: true,
            total_beats: 0.0,
            current_bar: 1,
            current_beat: 1,
            beat_phase: 0.0,
        }
    }
}

impl QuartzClock {
    /// Advance the musical clock by `dt` seconds. Returns `(beat_triggered, bar_triggered)`.
    pub fn tick(&mut self, dt: f32) -> (bool, bool) {
        if !self.running {
            return (false, false);
        }
        let prev_beat_i = self.total_beats.floor() as u64;
        let bpb = self.beats_per_bar.max(1) as u64;
        let prev_bar_i = prev_beat_i / bpb;

        self.total_beats += (dt as f64) * (self.bpm.clamp(40.0, 240.0) as f64 / 60.0);
        let cur_beat_i = self.total_beats.floor() as u64;
        let cur_bar_i = cur_beat_i / bpb;

        self.current_bar = (cur_bar_i + 1) as u32;
        self.current_beat = ((cur_beat_i % bpb) + 1) as u32;
        self.beat_phase = (self.total_beats - self.total_beats.floor()) as f32;

        (cur_beat_i > prev_beat_i, cur_bar_i > prev_bar_i)
    }

    pub fn reset(&mut self) {
        self.total_beats = 0.0;
        self.current_bar = 1;
        self.current_beat = 1;
        self.beat_phase = 0.0;
    }
}

/// Adaptive Music Director with beat-quantized state transitions & smooth 4-stem vertical mixing.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InteractiveMusicDirector {
    pub clock: QuartzClock,
    pub state: MusicState,
    pub pending_state: Option<MusicState>,
    /// Smoothly blended stem gains `[Explore, Tension, Combat, Boss]` in `0.0..1.0`.
    pub stem_weights: [f32; 4],
    pub crossfade_speed: f32,
}

impl Default for InteractiveMusicDirector {
    fn default() -> Self {
        Self {
            clock: QuartzClock::default(),
            state: MusicState::Explore,
            pending_state: None,
            stem_weights: [1.0, 0.0, 0.0, 0.0],
            crossfade_speed: 2.5,
        }
    }
}

impl InteractiveMusicDirector {
    /// Queue a state change that commits cleanly on the next Bar boundary (UE5 Quartz quantization!).
    pub fn request_state(&mut self, next: MusicState) {
        if next != self.state {
            self.pending_state = Some(next);
        }
    }

    /// Advance clock & blend vertical music stems. Returns `(beat_hit, bar_hit)`.
    pub fn update(&mut self, dt: f32) -> (bool, bool) {
        let (beat, bar) = self.clock.tick(dt);
        if bar {
            if let Some(next) = self.pending_state.take() {
                self.state = next;
            }
        }
        let target = match self.state {
            MusicState::Explore => [1.0, 0.0, 0.0, 0.0],
            MusicState::Tension => [0.6, 1.0, 0.0, 0.0],
            MusicState::Combat => [0.3, 0.7, 1.0, 0.0],
            MusicState::Boss => [0.2, 0.8, 1.0, 1.0],
        };
        let a = (dt * self.crossfade_speed).clamp(0.0, 1.0);
        for i in 0..4 {
            self.stem_weights[i] += (target[i] - self.stem_weights[i]) * a;
        }
        (beat, bar)
    }
}
