//! MetaSound Node Definitions, Typed Pins, Submix Buses, Parameters & StereoBuffer.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub type SoundNodeId = Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SoundPinType {
    Audio,
    Float,
    Trigger,
}

#[derive(Debug, Clone)]
pub struct SoundPinDef {
    pub name: &'static str,
    pub label: &'static str,
    pub pin_type: SoundPinType,
}

impl SoundPinDef {
    pub const fn new(name: &'static str, label: &'static str, pin_type: SoundPinType) -> Self {
        Self {
            name,
            label,
            pin_type,
        }
    }
}

/// Target Audio Submix Bus for a MetaSound Patch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AudioBus {
    Master,
    Sfx,
    Music,
    Ambient,
    Ui,
    Voice,
    Foley,
    Vehicle,
}

impl AudioBus {
    pub const COUNT: usize = 8;
    pub const ALL: [AudioBus; 8] = [
        AudioBus::Master,
        AudioBus::Sfx,
        AudioBus::Music,
        AudioBus::Ambient,
        AudioBus::Ui,
        AudioBus::Voice,
        AudioBus::Foley,
        AudioBus::Vehicle,
    ];

    pub const fn index(self) -> usize {
        match self {
            AudioBus::Master => 0,
            AudioBus::Sfx => 1,
            AudioBus::Music => 2,
            AudioBus::Ambient => 3,
            AudioBus::Ui => 4,
            AudioBus::Voice => 5,
            AudioBus::Foley => 6,
            AudioBus::Vehicle => 7,
        }
    }

    pub fn from_core(bus: &engine_core::audio_types::AudioBusId) -> Self {
        match bus {
            engine_core::audio_types::AudioBusId::Master => AudioBus::Master,
            engine_core::audio_types::AudioBusId::Sfx => AudioBus::Sfx,
            engine_core::audio_types::AudioBusId::Music => AudioBus::Music,
            engine_core::audio_types::AudioBusId::Ambient => AudioBus::Ambient,
            engine_core::audio_types::AudioBusId::Ui => AudioBus::Ui,
            engine_core::audio_types::AudioBusId::Voice => AudioBus::Voice,
            engine_core::audio_types::AudioBusId::Foley => AudioBus::Foley,
            engine_core::audio_types::AudioBusId::Vehicle => AudioBus::Vehicle,
            engine_core::audio_types::AudioBusId::Custom(_) => AudioBus::Sfx,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            AudioBus::Master => "Master",
            AudioBus::Sfx => "SFX",
            AudioBus::Music => "Music",
            AudioBus::Ambient => "Ambient",
            AudioBus::Ui => "UI",
            AudioBus::Voice => "Voice",
            AudioBus::Foley => "Foley",
            AudioBus::Vehicle => "Vehicle",
        }
    }
}

/// Exposed MetaSound input parameter (controllable from Editor UI, Blueprints, Hooks, or MCP).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MetaSoundParam {
    pub name: String,
    pub value: f32,
    pub min: f32,
    pub max: f32,
    pub unit: String,
}

impl MetaSoundParam {
    pub fn new(
        name: impl Into<String>,
        value: f32,
        min: f32,
        max: f32,
        unit: impl Into<String>,
    ) -> Self {
        Self {
            name: name.into(),
            value,
            min,
            max,
            unit: unit.into(),
        }
    }
}

/// All 44 Modular MetaSound DSP Nodes (UE5-Grade Audio Synthesis & Middleware).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum DspNodeKind {
    // --- Generators ---
    SineOsc {
        freq_hz: f32,
        gain: f32,
    },
    SawOsc {
        freq_hz: f32,
        gain: f32,
    },
    SquareOsc {
        freq_hz: f32,
        duty: f32,
        gain: f32,
    },
    TriangleOsc {
        freq_hz: f32,
        gain: f32,
    },
    SuperSaw {
        freq_hz: f32,
        detune_cents: f32,
        voices: u8,
        gain: f32,
    },
    SubOscillator {
        freq_hz: f32,
        octave_down: u8,
        gain: f32,
    },
    WhiteNoise {
        gain: f32,
        seed: u32,
    },
    PinkNoise {
        gain: f32,
        seed: u32,
    },
    BrownNoise {
        gain: f32,
        seed: u32,
    },
    FmSynth {
        carrier_hz: f32,
        mod_hz: f32,
        mod_index: f32,
        gain: f32,
    },
    KarplusStrong {
        freq_hz: f32,
        decay: f32,
        damping: f32,
        gain: f32,
    },
    AdditiveBell {
        fundamental_hz: f32,
        inharmonicity: f32,
        decay_s: f32,
        gain: f32,
    },
    WavePlayer {
        sample_name: String,
        pitch_ratio: f32,
        looping: bool,
        gain: f32,
    },

    // --- Triggers, Math & Modulation ---
    AdsrEnvelope {
        attack_s: f32,
        decay_s: f32,
        sustain: f32,
        release_s: f32,
    },
    Lfo {
        rate_hz: f32,
        depth: f32,
        center: f32,
    },
    PitchEnvelope {
        start_hz: f32,
        end_hz: f32,
        decay_s: f32,
        gain: f32,
    },
    TriggerRepeat {
        rate_hz: f32,
        jitter: f32,
    },
    RandomFloat {
        min: f32,
        max: f32,
        seed: u32,
    },
    MidiToFreq {
        midi_note: f32,
    },
    MapRange {
        in_min: f32,
        in_max: f32,
        out_min: f32,
        out_max: f32,
    },

    // --- Filters & EQ ---
    BiquadLowPass {
        cutoff_hz: f32,
        q: f32,
    },
    BiquadHighPass {
        cutoff_hz: f32,
        q: f32,
    },
    BiquadBandPass {
        center_hz: f32,
        q: f32,
    },
    LadderLowPass {
        cutoff_hz: f32,
        resonance: f32,
        drive: f32,
    },
    ParametricEqBand {
        freq_hz: f32,
        q: f32,
        gain_db: f32,
    },
    StateVariableFilter {
        cutoff_hz: f32,
        resonance: f32,
        mode: u8,
    },
    CombFilter {
        delay_ms: f32,
        feedback: f32,
        wet: f32,
    },

    // --- Time & Space FX ---
    StereoDelay {
        delay_l_ms: f32,
        delay_r_ms: f32,
        feedback: f32,
        wet: f32,
    },
    PingPongDelay {
        delay_ms: f32,
        feedback: f32,
        wet: f32,
    },
    SchroederReverb {
        room_size: f32,
        damping: f32,
        wet: f32,
    },
    Chorus {
        rate_hz: f32,
        depth_ms: f32,
        wet: f32,
    },
    Flanger {
        rate_hz: f32,
        depth_ms: f32,
        feedback: f32,
        wet: f32,
    },
    Phaser {
        rate_hz: f32,
        depth: f32,
        wet: f32,
    },
    StereoWidener {
        width: f32,
    },

    // --- Dynamics & Shaping ---
    SoftClipper {
        drive: f32,
        mix: f32,
    },
    WaveFolder {
        drive: f32,
        symmetry: f32,
        mix: f32,
    },
    BitCrusher {
        bits: u8,
        downsample: u8,
    },
    Compressor {
        threshold_db: f32,
        ratio: f32,
        makeup_db: f32,
    },
    Limiter {
        ceiling_db: f32,
        release_ms: f32,
    },
    NoiseGate {
        threshold_db: f32,
        attenuation_db: f32,
    },
    RingModulator {
        freq_hz: f32,
        mix: f32,
    },

    // --- Routing & I/O ---
    AudioMixer {
        gain_a: f32,
        gain_b: f32,
        gain_c: f32,
        gain_d: f32,
    },
    StereoPanner {
        pan: f32,
    },
    Gain {
        gain: f32,
    },
    ParamInput {
        param_name: String,
    },
    AudioOutput {
        master_gain: f32,
    },
}

impl DspNodeKind {
    pub fn category(&self) -> &'static str {
        match self {
            Self::SineOsc { .. }
            | Self::SawOsc { .. }
            | Self::SquareOsc { .. }
            | Self::TriangleOsc { .. }
            | Self::SuperSaw { .. }
            | Self::SubOscillator { .. }
            | Self::WhiteNoise { .. }
            | Self::PinkNoise { .. }
            | Self::BrownNoise { .. }
            | Self::FmSynth { .. }
            | Self::KarplusStrong { .. }
            | Self::AdditiveBell { .. }
            | Self::WavePlayer { .. }
            | Self::PitchEnvelope { .. } => "Generator",
            Self::AdsrEnvelope { .. }
            | Self::Lfo { .. }
            | Self::TriggerRepeat { .. }
            | Self::RandomFloat { .. }
            | Self::MidiToFreq { .. }
            | Self::MapRange { .. } => "Envelope / Mod",
            Self::BiquadLowPass { .. }
            | Self::BiquadHighPass { .. }
            | Self::BiquadBandPass { .. }
            | Self::LadderLowPass { .. }
            | Self::ParametricEqBand { .. }
            | Self::StateVariableFilter { .. }
            | Self::CombFilter { .. } => "Filter",
            Self::StereoDelay { .. }
            | Self::PingPongDelay { .. }
            | Self::SchroederReverb { .. }
            | Self::Chorus { .. }
            | Self::Flanger { .. }
            | Self::Phaser { .. }
            | Self::StereoWidener { .. } => "Time / Space FX",
            Self::SoftClipper { .. }
            | Self::WaveFolder { .. }
            | Self::BitCrusher { .. }
            | Self::Compressor { .. }
            | Self::Limiter { .. }
            | Self::NoiseGate { .. }
            | Self::RingModulator { .. } => "Dynamics / FX",
            Self::AudioMixer { .. }
            | Self::StereoPanner { .. }
            | Self::Gain { .. }
            | Self::ParamInput { .. }
            | Self::AudioOutput { .. } => "Routing / Output",
        }
    }

    pub fn pins(&self) -> (Vec<SoundPinDef>, Vec<SoundPinDef>) {
        use SoundPinType::*;
        match self {
            Self::SineOsc { .. }
            | Self::SawOsc { .. }
            | Self::SquareOsc { .. }
            | Self::TriangleOsc { .. }
            | Self::SuperSaw { .. }
            | Self::SubOscillator { .. }
            | Self::KarplusStrong { .. }
            | Self::AdditiveBell { .. } => (
                vec![SoundPinDef::new("freq", "Freq", Float)],
                vec![SoundPinDef::new("out", "Audio", Audio)],
            ),
            Self::WhiteNoise { .. }
            | Self::PinkNoise { .. }
            | Self::BrownNoise { .. }
            | Self::WavePlayer { .. }
            | Self::PitchEnvelope { .. } => (vec![], vec![SoundPinDef::new("out", "Audio", Audio)]),
            Self::FmSynth { .. } => (
                vec![
                    SoundPinDef::new("freq", "Carrier", Float),
                    SoundPinDef::new("index", "Index", Float),
                ],
                vec![SoundPinDef::new("out", "Audio", Audio)],
            ),
            Self::Lfo { .. } | Self::RandomFloat { .. } => {
                (vec![], vec![SoundPinDef::new("value", "Value", Float)])
            }
            Self::TriggerRepeat { .. } => {
                (vec![], vec![SoundPinDef::new("value", "Pulse", Trigger)])
            }
            Self::MidiToFreq { .. } => (
                vec![SoundPinDef::new("note", "MIDI Note", Float)],
                vec![SoundPinDef::new("value", "Freq Hz", Float)],
            ),
            Self::MapRange { .. } => (
                vec![SoundPinDef::new("in", "Value", Float)],
                vec![SoundPinDef::new("value", "Mapped", Float)],
            ),
            Self::ParamInput { .. } => (vec![], vec![SoundPinDef::new("value", "Value", Float)]),
            Self::AdsrEnvelope { .. }
            | Self::CombFilter { .. }
            | Self::StereoDelay { .. }
            | Self::PingPongDelay { .. }
            | Self::SchroederReverb { .. }
            | Self::Chorus { .. }
            | Self::Flanger { .. }
            | Self::Phaser { .. }
            | Self::StereoWidener { .. }
            | Self::SoftClipper { .. }
            | Self::WaveFolder { .. }
            | Self::BitCrusher { .. }
            | Self::Compressor { .. }
            | Self::Limiter { .. }
            | Self::NoiseGate { .. }
            | Self::RingModulator { .. }
            | Self::StereoPanner { .. } => (
                vec![SoundPinDef::new("in", "Audio In", Audio)],
                vec![SoundPinDef::new("out", "Audio Out", Audio)],
            ),
            Self::BiquadLowPass { .. }
            | Self::BiquadHighPass { .. }
            | Self::BiquadBandPass { .. }
            | Self::LadderLowPass { .. }
            | Self::ParametricEqBand { .. }
            | Self::StateVariableFilter { .. } => (
                vec![
                    SoundPinDef::new("in", "Audio In", Audio),
                    SoundPinDef::new("cutoff", "Cutoff", Float),
                ],
                vec![SoundPinDef::new("out", "Audio Out", Audio)],
            ),
            Self::Gain { .. } => (
                vec![
                    SoundPinDef::new("in", "Audio In", Audio),
                    SoundPinDef::new("gain", "Gain", Float),
                ],
                vec![SoundPinDef::new("out", "Audio Out", Audio)],
            ),
            Self::AudioMixer { .. } => (
                vec![
                    SoundPinDef::new("in_a", "In A", Audio),
                    SoundPinDef::new("in_b", "In B", Audio),
                    SoundPinDef::new("in_c", "In C", Audio),
                    SoundPinDef::new("in_d", "In D", Audio),
                ],
                vec![SoundPinDef::new("out", "Mix Out", Audio)],
            ),
            Self::AudioOutput { .. } => (vec![SoundPinDef::new("in", "Stereo In", Audio)], vec![]),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DspNode {
    pub id: SoundNodeId,
    pub title: String,
    pub position: [f32; 2],
    pub kind: DspNodeKind,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SoundLink {
    pub from_node: SoundNodeId,
    pub from_pin: String,
    pub to_node: SoundNodeId,
    pub to_pin: String,
}

/// Rendered stereo PCM buffer + live metering stats.
#[derive(Debug, Clone)]
pub struct StereoBuffer {
    pub left: Vec<f32>,
    pub right: Vec<f32>,
    pub sample_rate: u32,
    pub peak_l: f32,
    pub peak_r: f32,
}

impl StereoBuffer {
    pub fn silence(len: usize, sample_rate: u32) -> Self {
        Self {
            left: vec![0.0; len],
            right: vec![0.0; len],
            sample_rate,
            peak_l: 0.0,
            peak_r: 0.0,
        }
    }

    pub fn from_mono(mono: Vec<f32>, sample_rate: u32) -> Self {
        let peak = mono.iter().fold(0.0_f32, |m, &s| m.max(s.abs()));
        Self {
            right: mono.clone(),
            left: mono,
            sample_rate,
            peak_l: peak,
            peak_r: peak,
        }
    }

    pub fn update_peaks(&mut self) {
        self.peak_l = self.left.iter().fold(0.0_f32, |m, &s| m.max(s.abs()));
        self.peak_r = self.right.iter().fold(0.0_f32, |m, &s| m.max(s.abs()));
    }

    /// Downsampled mono waveform preview (e.g. 128 points in `-1.0..1.0`) for Editor Oscilloscope.
    pub fn waveform_preview(&self, points: usize) -> Vec<f32> {
        if self.left.is_empty() || points == 0 {
            return vec![0.0; points];
        }
        let step = (self.left.len() as f32 / points as f32).max(1.0);
        (0..points)
            .map(|i| {
                let idx = ((i as f32 * step) as usize).min(self.left.len() - 1);
                0.5 * (self.left[idx] + self.right[idx])
            })
            .collect()
    }
}
