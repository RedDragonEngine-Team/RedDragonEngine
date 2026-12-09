//! Pure kernel audio contracts (`engine_core::audio_types`).
//!
//! Zero audio backend (`cpal`/`hound`) dependencies so ECS, physics, gameplay,
//! world, scripting, and AI crates can attach audio components and emit audio
//! commands without coupling to `engine_audio`.

use glam::Vec3;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum AudioBusId {
    #[default]
    Sfx,
    Master,
    Music,
    Ambient,
    Ui,
    Voice,
    Foley,
    Vehicle,
    Custom(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum AcousticMaterialKind {
    #[default]
    Concrete,
    Wood,
    Glass,
    Metal,
    Water,
    Soil,
    Fabric,
    Foliage,
}

impl AcousticMaterialKind {
    /// Returns `(absorption, transmission, scattering)` in `[0.0, 1.0]`.
    pub const fn acoustic_properties(self) -> (f32, f32, f32) {
        match self {
            Self::Concrete => (0.04, 0.05, 0.25),
            Self::Wood => (0.18, 0.22, 0.35),
            Self::Glass => (0.08, 0.32, 0.10),
            Self::Metal => (0.03, 0.08, 0.15),
            Self::Water => (0.12, 0.45, 0.20),
            Self::Soil => (0.62, 0.04, 0.65),
            Self::Fabric => (0.72, 0.38, 0.50),
            Self::Foliage => (0.48, 0.65, 0.80),
        }
    }
}

/// ECS / Entity component describing an attached 3D or 2D audio emitter.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioSourceComponent {
    pub event_or_asset: String,
    pub bus: AudioBusId,
    pub gain: f32,
    pub pitch: f32,
    pub looping: bool,
    pub spatialize: bool,
    pub hrtf_binaural: bool,
    pub min_distance_m: f32,
    pub max_distance_m: f32,
    pub cone_inner_deg: f32,
    pub cone_outer_deg: f32,
    pub cone_outer_gain: f32,
    pub priority: u8,
    pub occlusion_enabled: bool,
    pub doppler_scale: f32,
    pub volumetric_radius_m: f32,
    pub auto_play: bool,
}

impl Default for AudioSourceComponent {
    fn default() -> Self {
        Self {
            event_or_asset: String::new(),
            bus: AudioBusId::Sfx,
            gain: 1.0,
            pitch: 1.0,
            looping: false,
            spatialize: true,
            hrtf_binaural: true,
            min_distance_m: 1.5,
            max_distance_m: 45.0,
            cone_inner_deg: 360.0,
            cone_outer_deg: 360.0,
            cone_outer_gain: 0.25,
            priority: 128,
            occlusion_enabled: true,
            doppler_scale: 1.0,
            volumetric_radius_m: 0.0,
            auto_play: false,
        }
    }
}

/// ECS / Entity component marking the active 3D Audio Listener (camera or character head).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioListenerComponent {
    pub active: bool,
    pub master_gain: f32,
    pub hrtf_enabled: bool,
    pub underwater: bool,
}

impl Default for AudioListenerComponent {
    fn default() -> Self {
        Self {
            active: true,
            master_gain: 1.0,
            hrtf_enabled: true,
            underwater: false,
        }
    }
}

/// Thread-safe, non-blocking command pushed by gameplay/physics/world/scripting into the audio runtime.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum AudioCommand {
    PlayEvent {
        event_id: String,
        position: Option<Vec3>,
        velocity: Vec3,
        gain: f32,
        pitch: f32,
        tag: Option<String>,
    },
    PlaySpatial {
        asset_or_preset: String,
        bus: AudioBusId,
        position: Vec3,
        velocity: Vec3,
        gain: f32,
        pitch: f32,
        max_distance: f32,
    },
    StopByTag {
        tag: String,
    },
    SetBusGainMute {
        bus: AudioBusId,
        gain: f32,
        muted: bool,
    },
    SetBusSolo {
        bus: AudioBusId,
        solo: bool,
    },
    SetSnapshot {
        name: String,
        blend_time_s: f32,
    },
    SetMusicState {
        state: String,
    },
    SetPortalOpenness {
        portal_name: String,
        openness: f32,
    },
    SetListenerPose {
        position: Vec3,
        forward: Vec3,
        up: Vec3,
        velocity: Vec3,
        underwater: bool,
    },
    SwitchOutputDevice {
        device_name: Option<String>,
    },
}

/// Bounded command queue on `EngineContext` drained each frame by the audio runtime.
#[derive(Debug, Default)]
pub struct AudioCommandQueue {
    queue: Mutex<VecDeque<AudioCommand>>,
}

impl AudioCommandQueue {
    pub const MAX_PENDING: usize = 2048;

    pub fn push(&self, cmd: AudioCommand) {
        let mut q = self.queue.lock();
        if q.len() >= Self::MAX_PENDING {
            q.pop_front();
        }
        q.push_back(cmd);
    }

    pub fn drain(&self) -> Vec<AudioCommand> {
        self.queue.lock().drain(..).collect()
    }

    pub fn len(&self) -> usize {
        self.queue.lock().len()
    }

    pub fn is_empty(&self) -> bool {
        self.queue.lock().is_empty()
    }
}
