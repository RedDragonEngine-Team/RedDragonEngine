//! Modular UE5-Style MetaSound Audio Engine & AAA Audio Middleware (Windows WASAPI via cpal).
//!
//! Clean Object-Oriented Folder Architecture:
//! - `metasound/`  : DAG Node Graph, 26 DSP nodes, pure-Rust DSP kernels, 9 procedural presets
//! - `middleware/` : 3D Spatializer (Air-Absorption/Occlusion/Doppler), Submix Bus Rack (Solo/EQ/Ducking/Limiter),
//!   Audio Mix Snapshots, Interactive Music Director (Quartz BPM Clock), SoundCue Randomizer
//! - `mixer.rs`    : Real-Time 32-Voice Stereo WASAPI Mixer & 16-bit Stereo WAV Exporter

pub mod acoustics;
pub mod device;
pub mod dialogue_audio;
pub mod domain_systems;
pub mod dragon_audio_suite;
pub mod dsp_rack;
pub mod ecosystem;
pub mod metasound;
pub mod middleware;
pub mod mixer;
pub mod streaming;

pub use metasound::{
    AudioBus, DspNode, DspNodeKind, MetaSoundParam, MetaSoundPatch, SoundLink, SoundNodeId,
    SoundPinDef, SoundPinType, StereoBuffer,
};
pub use middleware::{
    AttenuationCurve, AudioSnapshot, BusEq, ConcurrencyRule, CuePlayMode, InteractiveMusicDirector,
    MusicState, QuartzClock, SnapshotBlender, SnapshotPreset, SoundCue, SoundCueSelection,
    SpatialAudioEngine, SpatialParams, SpatialResult, SubmixBusRack, SubmixBusState,
};
pub use mixer::{export_wav, LiveAudioMixer};

use engine_core::material::PhysicalSurfaceType;
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::f32::consts::TAU;
use std::path::Path;

/// Legacy linear MetaSound node enum kept for 100% backward compatibility.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum MetaSoundNode {
    SineOsc {
        freq_hz: f32,
        gain: f32,
    },
    Noise {
        gain: f32,
    },
    Adsr {
        attack_s: f32,
        decay_s: f32,
        sustain: f32,
        release_s: f32,
    },
    LowPass {
        cutoff_hz: f32,
    },
    Gain {
        multiplier: f32,
    },
    SampleBuffer {
        name: String,
        looping: bool,
    },
}

/// Legacy linear MetaSound graph wrapper (backward-compatible).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MetaSoundGraph {
    pub name: String,
    pub duration_s: f32,
    pub nodes: Vec<MetaSoundNode>,
    pub spatial_3d: bool,
    pub max_distance: f32,
}

impl MetaSoundGraph {
    pub fn impact_for_surface(surface: PhysicalSurfaceType) -> Self {
        let (freq, noise_gain, decay, cutoff) = match surface {
            PhysicalSurfaceType::Metal
            | PhysicalSurfaceType::Iron
            | PhysicalSurfaceType::Aluminum
            | PhysicalSurfaceType::StructuralSteel
            | PhysicalSurfaceType::HighStrengthSteel => (680.0, 0.25, 0.35, 6500.0),
            PhysicalSurfaceType::Copper => (520.0, 0.30, 0.28, 5200.0),
            PhysicalSurfaceType::Wood
            | PhysicalSurfaceType::WoodLight
            | PhysicalSurfaceType::WoodHard => (210.0, 0.35, 0.14, 1800.0),
            PhysicalSurfaceType::Plastic | PhysicalSurfaceType::Polycarbonate => {
                (390.0, 0.20, 0.10, 3200.0)
            }
            PhysicalSurfaceType::SoftPlastic => (300.0, 0.28, 0.12, 2600.0),
            PhysicalSurfaceType::Paper => (120.0, 0.55, 0.08, 4500.0),
            PhysicalSurfaceType::Cardboard => (150.0, 0.48, 0.13, 2100.0),
            PhysicalSurfaceType::Dirt
            | PhysicalSurfaceType::Sand
            | PhysicalSurfaceType::Gravel
            | PhysicalSurfaceType::Grass => (95.0, 0.65, 0.16, 900.0),
            PhysicalSurfaceType::Mud => (70.0, 0.72, 0.22, 700.0),
            PhysicalSurfaceType::Snow | PhysicalSurfaceType::Ice => (240.0, 0.50, 0.20, 1700.0),
            PhysicalSurfaceType::Fluid | PhysicalSurfaceType::Water => (320.0, 0.50, 0.28, 2200.0),
            PhysicalSurfaceType::Rock
            | PhysicalSurfaceType::Stone
            | PhysicalSurfaceType::Marble
            | PhysicalSurfaceType::Tuff
            | PhysicalSurfaceType::Concrete
            | PhysicalSurfaceType::ReinforcedConcrete
            | PhysicalSurfaceType::Brick
            | PhysicalSurfaceType::Ceramic
            | PhysicalSurfaceType::Asphalt
            | PhysicalSurfaceType::AsphaltWet => (145.0, 0.55, 0.18, 1600.0),
            PhysicalSurfaceType::Glass
            | PhysicalSurfaceType::TemperedGlass
            | PhysicalSurfaceType::LaminatedGlass => (1850.0, 0.45, 0.26, 9500.0),
            PhysicalSurfaceType::Flesh
            | PhysicalSurfaceType::Leather
            | PhysicalSurfaceType::Fabric
            | PhysicalSurfaceType::FoamPadding => (110.0, 0.30, 0.10, 800.0),
            PhysicalSurfaceType::Rubber | PhysicalSurfaceType::TireRubber => {
                (165.0, 0.12, 0.15, 1100.0)
            }
            PhysicalSurfaceType::CarbonFiber | PhysicalSurfaceType::Fiberglass => {
                (520.0, 0.28, 0.22, 4400.0)
            }
            _ => (260.0, 0.25, 0.15, 2500.0),
        };
        Self {
            name: format!("impact_{:?}", surface).to_lowercase(),
            duration_s: decay + 0.08,
            nodes: vec![
                MetaSoundNode::SineOsc {
                    freq_hz: freq,
                    gain: 0.6,
                },
                MetaSoundNode::Noise { gain: noise_gain },
                MetaSoundNode::Adsr {
                    attack_s: 0.003,
                    decay_s: decay,
                    sustain: 0.0,
                    release_s: 0.05,
                },
                MetaSoundNode::LowPass { cutoff_hz: cutoff },
                MetaSoundNode::Gain { multiplier: 0.8 },
            ],
            spatial_3d: true,
            max_distance: 35.0,
        }
    }

    pub fn render_mono(
        &self,
        sample_rate: u32,
        samples_lib: &HashMap<String, Vec<f32>>,
    ) -> Vec<f32> {
        let total = (self.duration_s * sample_rate as f32).max(1.0) as usize;
        let mut buf = vec![0.0_f32; total];
        let mut rng_state: u32 = 0x1234_5678;

        for node in &self.nodes {
            match node {
                MetaSoundNode::SineOsc { freq_hz, gain } => {
                    for (i, s) in buf.iter_mut().enumerate() {
                        *s += ((i as f32 / sample_rate as f32) * freq_hz * TAU).sin() * gain;
                    }
                }
                MetaSoundNode::Noise { gain } => {
                    for s in buf.iter_mut() {
                        rng_state = rng_state.wrapping_mul(1664525).wrapping_add(1013904223);
                        *s += ((rng_state as f32 / u32::MAX as f32) * 2.0 - 1.0) * gain;
                    }
                }
                MetaSoundNode::SampleBuffer { name, looping } => {
                    if let Some(src) = samples_lib.get(name) {
                        if !src.is_empty() {
                            for (i, s) in buf.iter_mut().enumerate() {
                                let idx = if *looping { i % src.len() } else { i };
                                if idx < src.len() {
                                    *s += src[idx];
                                }
                            }
                        }
                    }
                }
                MetaSoundNode::Adsr {
                    attack_s,
                    decay_s,
                    sustain,
                    release_s,
                } => {
                    let dur = self.duration_s.max(0.001);
                    for (i, s) in buf.iter_mut().enumerate() {
                        let t = i as f32 / sample_rate as f32;
                        let env = if t < *attack_s && *attack_s > 0.0 {
                            t / attack_s
                        } else if t < attack_s + decay_s && *decay_s > 0.0 {
                            1.0 + (*sustain - 1.0) * ((t - attack_s) / decay_s)
                        } else if t > dur - release_s && *release_s > 0.0 {
                            *sustain * ((dur - t).max(0.0) / release_s)
                        } else {
                            *sustain
                        };
                        *s *= env.clamp(0.0, 1.0);
                    }
                }
                MetaSoundNode::LowPass { cutoff_hz } => {
                    let rc = 1.0 / (TAU * cutoff_hz.max(20.0));
                    let dt = 1.0 / sample_rate as f32;
                    let alpha = dt / (rc + dt);
                    let mut prev = 0.0_f32;
                    for s in buf.iter_mut() {
                        prev += alpha * (*s - prev);
                        *s = prev;
                    }
                }
                MetaSoundNode::Gain { multiplier } => {
                    for s in buf.iter_mut() {
                        *s = (*s * multiplier).clamp(-1.0, 1.0);
                    }
                }
            }
        }
        buf
    }
}

/// Central MetaSound Patch Library, SoundCue Bank, Spatial 3D Engine & Music Director.
pub struct AudioEngine {
    pub sample_rate: u32,
    pub spatial: SpatialAudioEngine,
    pub music: InteractiveMusicDirector,
    pub patches: HashMap<String, MetaSoundPatch>,
    pub sound_cues: HashMap<String, SoundCue>,
    pub samples: HashMap<String, Vec<f32>>,
}

impl Default for AudioEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl AudioEngine {
    pub fn new() -> Self {
        let mut patches = HashMap::new();
        for p in MetaSoundPatch::default_library() {
            patches.insert(p.name.clone(), p);
        }
        let mut sound_cues = HashMap::new();
        for sc in SoundCue::default_cues() {
            sound_cues.insert(sc.name.clone(), sc);
        }
        Self {
            sample_rate: 44_100,
            spatial: SpatialAudioEngine::default(),
            music: InteractiveMusicDirector::default(),
            patches,
            sound_cues,
            samples: HashMap::new(),
        }
    }

    pub fn load_wav(&mut self, name: impl Into<String>, path: &Path) -> Result<(), String> {
        let mut reader = hound::WavReader::open(path).map_err(|e| e.to_string())?;
        let spec = reader.spec();
        let samples: Vec<f32> = match spec.sample_format {
            hound::SampleFormat::Float => reader.samples::<f32>().filter_map(Result::ok).collect(),
            hound::SampleFormat::Int => {
                let max = (1i64 << (spec.bits_per_sample - 1)) as f32;
                reader
                    .samples::<i32>()
                    .filter_map(Result::ok)
                    .map(|v| v as f32 / max)
                    .collect()
            }
        };
        self.samples.insert(name.into(), samples);
        Ok(())
    }

    /// Convenience 3D stereo gain helper backed by `SpatialAudioEngine`.
    pub fn spatial_gain(&self, source_pos: Vec3, max_dist: f32) -> (f32, f32) {
        let res = self.spatial.evaluate(&SpatialParams {
            position: source_pos,
            max_distance: max_dist,
            ..Default::default()
        });
        (res.gain_l, res.gain_r)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_metasound_dag_synthesis_presets_and_wav_export() {
        let sr = 44_100;
        let samples = HashMap::new();

        for patch in MetaSoundPatch::default_library() {
            assert_eq!(patch.compile_order().len(), patch.nodes.len());
            let buf = patch.render_stereo(sr, &samples);
            assert!(!buf.left.is_empty() && buf.left.len() == buf.right.len());
            assert!(buf.peak_l > 0.01 && buf.peak_l <= 1.001 && buf.peak_r <= 1.001);
        }

        let mut pad = MetaSoundPatch::preset_ambient_pad();
        let b1 = pad.render_stereo(sr, &samples);
        pad.set_param("Pitch", 220.0);
        pad.set_param("Cutoff", 4000.0);
        let b2 = pad.render_stereo(sr, &samples);
        let diff: f32 = b1
            .left
            .iter()
            .zip(b2.left.iter())
            .take(4096)
            .map(|(a, b)| (a - b).abs())
            .sum();
        assert!(diff > 10.0);

        let tmp = std::env::temp_dir().join("test_metasound_laser.wav");
        let laser = MetaSoundPatch::preset_scifi_laser().render_stereo(sr, &samples);
        export_wav(&laser, &tmp).unwrap();
        assert!(tmp.exists() && std::fs::metadata(&tmp).unwrap().len() > 44);
        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn test_audio_middleware_spatial_submix_snapshots_music_and_cues() {
        // 1. Spatial 3D: Pan, Occlusion LPF, Doppler
        let mut spatial = SpatialAudioEngine::default();
        spatial.update_listener(Vec3::ZERO, Vec3::X, Vec3::ZERO);
        let open = spatial.evaluate(&SpatialParams {
            position: Vec3::new(8.0, 0.0, 0.0),
            occlusion: 0.0,
            ..Default::default()
        });
        let occluded = spatial.evaluate(&SpatialParams {
            position: Vec3::new(8.0, 0.0, 0.0),
            occlusion: 0.9,
            ..Default::default()
        });
        assert!(open.gain_r > open.gain_l);
        assert!(occluded.lowpass_hz < open.lowpass_hz && occluded.gain_r < open.gain_r);

        // 2. Submix Solo + Sidechain Ducking + Master Soft-Limiter
        let mut rack = SubmixBusRack::default();
        let g_normal = rack.effective_bus_gain(AudioBus::Music, false, 1.0);
        let g_ducked = rack.effective_bus_gain(AudioBus::Music, true, 1.0);
        assert!(g_ducked < g_normal);
        rack.set_solo(AudioBus::Sfx, true);
        assert_eq!(rack.effective_bus_gain(AudioBus::Music, false, 1.0), 0.0);
        assert!(rack.effective_bus_gain(AudioBus::Sfx, false, 1.0) > 0.5);
        assert!(rack.limit_sample(2.5) <= 1.0);

        // 3. Audio Snapshots smooth interpolation (Underwater LPF)
        let mut blender = SnapshotBlender::default();
        blender.set_preset(SnapshotPreset::Underwater);
        for _ in 0..30 {
            blender.update(0.05);
        }
        assert!(blender.current.global_lowpass_hz < 1200.0);

        // 4. Interactive Music Director (Quartz BPM Clock + Bar-Quantized Transition)
        let mut director = InteractiveMusicDirector::default();
        director.request_state(MusicState::Combat);
        let mut saw_bar = false;
        for _ in 0..150 {
            let (_, bar) = director.update(0.02);
            if bar {
                saw_bar = true;
            }
        }
        assert!(saw_bar && director.state == MusicState::Combat);
        assert!(director.stem_weights[2] > 0.5);

        // 5. SoundCue ShuffleNoRepeat Variation
        let mut cue = SoundCue::default_cues().remove(0);
        let s1 = cue.select_next().unwrap();
        let s2 = cue.select_next().unwrap();
        assert_ne!(s1.patch_name, s2.patch_name);

        // 6. True 3-Band Biquad EQ frequency shaping
        let mut buf = MetaSoundPatch::preset_scifi_laser().render_stereo(44_100, &HashMap::new());
        let before = buf.left.clone();
        mixer::apply_3band_eq(
            &mut buf,
            BusEq {
                low_db: 6.0,
                mid_db: -6.0,
                high_db: 6.0,
            },
        );
        let eq_diff: f32 = before
            .iter()
            .zip(buf.left.iter())
            .take(2048)
            .map(|(a, b)| (a - b).abs())
            .sum();
        assert!(eq_diff > 5.0);
    }
}
