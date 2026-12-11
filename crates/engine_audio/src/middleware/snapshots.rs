//! UE5 Sound Mix / Wwise State Snapshots (`Default`, `Combat`, `Stealth`, `Underwater`, `Cathedral`, `PauseMenu`)
//! with smooth real-time interpolation (`SnapshotBlender`).

use crate::metasound::AudioBus;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SnapshotPreset {
    Default,
    Combat,
    Stealth,
    Underwater,
    Cathedral,
    PauseMenu,
}

impl SnapshotPreset {
    pub const ALL: [SnapshotPreset; 6] = [
        SnapshotPreset::Default,
        SnapshotPreset::Combat,
        SnapshotPreset::Stealth,
        SnapshotPreset::Underwater,
        SnapshotPreset::Cathedral,
        SnapshotPreset::PauseMenu,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Default => "Default Mix",
            Self::Combat => "Combat (Punchy)",
            Self::Stealth => "Stealth (Focused)",
            Self::Underwater => "Underwater (LPF)",
            Self::Cathedral => "Cathedral (Reverb)",
            Self::PauseMenu => "Pause Menu (Ducked)",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioSnapshot {
    pub preset: SnapshotPreset,
    pub sfx_mult: f32,
    pub music_mult: f32,
    pub ambient_mult: f32,
    pub ui_mult: f32,
    pub voice_mult: f32,
    pub global_lowpass_hz: f32,
    pub reverb_send: f32,
}

impl AudioSnapshot {
    pub fn from_preset(preset: SnapshotPreset) -> Self {
        match preset {
            SnapshotPreset::Default => Self {
                preset,
                sfx_mult: 1.0,
                music_mult: 1.0,
                ambient_mult: 1.0,
                ui_mult: 1.0,
                voice_mult: 1.0,
                global_lowpass_hz: 18_000.0,
                reverb_send: 0.15,
            },
            SnapshotPreset::Combat => Self {
                preset,
                sfx_mult: 1.2,
                music_mult: 1.15,
                ambient_mult: 0.45,
                ui_mult: 0.9,
                voice_mult: 1.1,
                global_lowpass_hz: 18_000.0,
                reverb_send: 0.22,
            },
            SnapshotPreset::Stealth => Self {
                preset,
                sfx_mult: 1.1,
                music_mult: 0.55,
                ambient_mult: 1.15,
                ui_mult: 0.85,
                voice_mult: 1.0,
                global_lowpass_hz: 12_000.0,
                reverb_send: 0.30,
            },
            SnapshotPreset::Underwater => Self {
                preset,
                sfx_mult: 0.75,
                music_mult: 0.65,
                ambient_mult: 1.25,
                ui_mult: 1.0,
                voice_mult: 0.6,
                global_lowpass_hz: 680.0,
                reverb_send: 0.68,
            },
            SnapshotPreset::Cathedral => Self {
                preset,
                sfx_mult: 1.0,
                music_mult: 1.05,
                ambient_mult: 1.1,
                ui_mult: 1.0,
                voice_mult: 1.0,
                global_lowpass_hz: 14_500.0,
                reverb_send: 0.82,
            },
            SnapshotPreset::PauseMenu => Self {
                preset,
                sfx_mult: 0.2,
                music_mult: 0.35,
                ambient_mult: 0.25,
                ui_mult: 1.15,
                voice_mult: 0.3,
                global_lowpass_hz: 1_800.0,
                reverb_send: 0.10,
            },
        }
    }

    pub fn bus_multiplier(&self, bus: AudioBus) -> f32 {
        match bus {
            AudioBus::Master => 1.0,
            AudioBus::Sfx => self.sfx_mult,
            AudioBus::Music => self.music_mult,
            AudioBus::Ambient => self.ambient_mult,
            AudioBus::Ui => self.ui_mult,
            AudioBus::Voice => self.voice_mult,
            AudioBus::Foley | AudioBus::Vehicle => self.sfx_mult,
        }
    }
}

/// Smoothly interpolates between Audio Snapshots over time (`blend_speed`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapshotBlender {
    pub current: AudioSnapshot,
    pub target: AudioSnapshot,
    pub blend_speed: f32,
}

impl Default for SnapshotBlender {
    fn default() -> Self {
        let def = AudioSnapshot::from_preset(SnapshotPreset::Default);
        Self {
            current: def.clone(),
            target: def,
            blend_speed: 4.5,
        }
    }
}

impl SnapshotBlender {
    pub fn set_preset(&mut self, preset: SnapshotPreset) {
        self.target = AudioSnapshot::from_preset(preset);
    }

    pub fn update(&mut self, dt: f32) {
        let a = (dt * self.blend_speed).clamp(0.0, 1.0);
        let lerp = |c: f32, t: f32| c + (t - c) * a;
        self.current.sfx_mult = lerp(self.current.sfx_mult, self.target.sfx_mult);
        self.current.music_mult = lerp(self.current.music_mult, self.target.music_mult);
        self.current.ambient_mult = lerp(self.current.ambient_mult, self.target.ambient_mult);
        self.current.ui_mult = lerp(self.current.ui_mult, self.target.ui_mult);
        self.current.voice_mult = lerp(self.current.voice_mult, self.target.voice_mult);
        self.current.global_lowpass_hz = lerp(
            self.current.global_lowpass_hz,
            self.target.global_lowpass_hz,
        );
        self.current.reverb_send = lerp(self.current.reverb_send, self.target.reverb_send);
        if a >= 0.99 {
            self.current.preset = self.target.preset;
        }
    }
}
