//! AAA Audio Middleware Subsystems (UE5 MetaSound / Quartz / SoundMix / Wwise-style).
//! Organized into clean, single-responsibility OOP classes:
//! - `spatial`   : 3D Spatializer (Attenuation curves, Equal-Power Pan, Air Absorption, Occlusion, Doppler)
//! - `submix`    : Submix Bus Rack (Gain, Mute, Solo, 3-Band EQ, Sidechain Ducking, Master Limiter)
//! - `snapshots` : Audio Mix Snapshots (`Default`, `Combat`, `Stealth`, `Underwater`, `Cathedral`, `PauseMenu`)
//! - `music`     : Interactive Music Director (BPM Quartz Clock, Bar/Beat quantization, Vertical Stems)
//! - `sound_bank`: SoundCue Randomizer (Random/Shuffle/Sequential + Pitch/Gain jitter + Voice Concurrency)

pub mod music;
pub mod snapshots;
pub mod sound_bank;
pub mod spatial;
pub mod submix;

pub use music::{InteractiveMusicDirector, MusicState, QuartzClock};
pub use snapshots::{AudioSnapshot, SnapshotBlender, SnapshotPreset};
pub use sound_bank::{ConcurrencyRule, CuePlayMode, SoundCue, SoundCueSelection};
pub use spatial::{AttenuationCurve, SpatialAudioEngine, SpatialParams, SpatialResult};
pub use submix::{BusEq, SubmixBusRack, SubmixBusState};
