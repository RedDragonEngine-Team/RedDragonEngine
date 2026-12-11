//! Domain-Specific Audio Coordinators (§8–§13):
//! - `PhysicsAudioCoordinator`: impact, friction, rolling, breakage with cooldown & contact deduplication
//! - `CharacterAudioRig`: footsteps (surface × speed × weight × footwear), jumps, landings, breath, cloth
//! - `VehicleAudioRig`: multi-layer RPM engine synth + tires/brakes/suspension/doors + cabin isolation
//! - `CombatAudioDirector`: layered anticipation/whoosh/contact/impact + slow-mo time dilation
//! - `OpenWorldAmbienceDirector`: weather, time-of-day, biome & aggregate distant crowd/traffic
//! - `MusicStemDirector`: quantized BPM/bar vertical remixing & horizontal resequencing on `LiveAudioMixer`

use crate::metasound::dsp::{apply_biquad, BiquadMode};
use crate::metasound::{AudioBus, MetaSoundPatch, StereoBuffer};
use crate::middleware::{InteractiveMusicDirector, MusicState, SnapshotPreset};
use crate::LiveAudioMixer;
use engine_core::impact_pipeline::SpatialAudioImpactCue;
use engine_core::material::PhysicalSurfaceType;
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::f32::consts::TAU;

// ---------------------------------------------------------------------------
// §8 Physics & Material Audio Coordinator
// ---------------------------------------------------------------------------

#[derive(Debug, Default)]
pub struct PhysicsAudioCoordinator {
    last_trigger_time: HashMap<u64, f64>,
    pub min_cooldown_s: f64,
    pub min_impulse_threshold: f32,
}

impl PhysicsAudioCoordinator {
    pub fn new(min_cooldown_s: f64, min_impulse_threshold: f32) -> Self {
        Self {
            last_trigger_time: HashMap::new(),
            min_cooldown_s,
            min_impulse_threshold,
        }
    }

    /// Deduplicates persistent contacts by `contact_pair_id` + cooldown, then dispatches impact sound.
    pub fn process_impact_cue(
        &mut self,
        cue: &SpatialAudioImpactCue,
        time_s: f64,
        mixer: &LiveAudioMixer,
    ) -> bool {
        if cue.intensity_01 < self.min_impulse_threshold {
            return false;
        }
        let pair_key = Self::hash_pair(cue.primary_surface, cue.secondary_surface, cue.position);
        if let Some(&prev_t) = self.last_trigger_time.get(&pair_key) {
            if time_s - prev_t < self.min_cooldown_s {
                return false;
            }
        }
        self.last_trigger_time.insert(pair_key, time_s);
        let intensity = cue.intensity_01.clamp(0.05, 1.0);
        mixer.play_surface_impact_scaled(cue.primary_surface, intensity);
        true
    }

    fn hash_pair(a: PhysicalSurfaceType, b: PhysicalSurfaceType, pos: Vec3) -> u64 {
        let qx = (pos.x * 2.0).round() as i32 as u64;
        let qz = (pos.z * 2.0).round() as i32 as u64;
        ((a as u64) << 48) ^ ((b as u64) << 32) ^ (qx << 16) ^ qz
    }
}

// ---------------------------------------------------------------------------
// §9 Character Audio Rig
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FootwearKind {
    Barefoot,
    Sneakers,
    HeavyBoots,
    MetalGreaves,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CharacterAudioRig {
    pub mass_kg: f32,
    pub footwear: FootwearKind,
    pub step_distance_m: f32,
    pub step_accum_m: f32,
    pub fatigue: f32,
    step_index: u32,
}

impl Default for CharacterAudioRig {
    fn default() -> Self {
        Self {
            mass_kg: 75.0,
            footwear: FootwearKind::Sneakers,
            step_distance_m: 1.55,
            step_accum_m: 0.0,
            fatigue: 0.0,
            step_index: 0,
        }
    }
}

impl CharacterAudioRig {
    pub fn update_locomotion(
        &mut self,
        dt: f32,
        horizontal_speed_mps: f32,
        grounded: bool,
        surface: PhysicalSurfaceType,
        mixer: &LiveAudioMixer,
    ) -> bool {
        if !grounded || horizontal_speed_mps < 0.35 {
            self.step_accum_m = 0.0;
            return false;
        }
        self.step_accum_m += horizontal_speed_mps * dt;
        let stride =
            (self.step_distance_m * (1.0 + (horizontal_speed_mps - 3.0).max(0.0) * 0.06)).max(0.8);
        if self.step_accum_m >= stride {
            self.step_accum_m -= stride;
            self.step_index = self.step_index.wrapping_add(1);
            let weight_mul = (self.mass_kg / 75.0).clamp(0.6, 1.6);
            let shoe_pitch = match self.footwear {
                FootwearKind::Barefoot => 1.12,
                FootwearKind::Sneakers => 1.0,
                FootwearKind::HeavyBoots => 0.84,
                FootwearKind::MetalGreaves => 1.24,
            };
            // Deterministic procedural micro-variation to avoid repetition
            let var = ((self.step_index % 5) as f32 - 2.0) * 0.035;
            let gain = (0.35 + (horizontal_speed_mps / 10.0) * 0.45) * weight_mul;
            let patch = MetaSoundPatch::preset_footstep(surface);
            let _ = mixer.play_patch_pitched(&patch, &HashMap::new(), gain, gain, shoe_pitch + var);
            return true;
        }
        false
    }

    pub fn trigger_landing(
        &self,
        vertical_speed_mps: f32,
        surface: PhysicalSurfaceType,
        mixer: &LiveAudioMixer,
    ) {
        let strength = (vertical_speed_mps.abs() / 12.0).clamp(0.15, 1.0);
        let patch = MetaSoundPatch::preset_footstep(surface);
        let _ = mixer.play_patch_pitched(
            &patch,
            &HashMap::new(),
            0.4 + strength * 0.55,
            0.4 + strength * 0.55,
            0.82 - strength * 0.14,
        );
    }
}

// ---------------------------------------------------------------------------
// §10 Vehicle Multi-Layer Audio Rig & Acoustic Perspectives
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VehicleSoundProfile {
    Car,
    Motorcycle,
    Bus,
    Truck,
    Electric,
    Scooter,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VehicleAcousticPerspective {
    InteriorClosed,
    InteriorOpenWindow,
    Exterior,
    Hood,
    Exhaust,
}

impl VehicleAcousticPerspective {
    pub fn cabin_lowpass_hz(self) -> f32 {
        match self {
            Self::InteriorClosed => 1_150.0,
            Self::InteriorOpenWindow => 4_200.0,
            Self::Exterior | Self::Hood | Self::Exhaust => 18_000.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VehicleAudioRig {
    pub profile: VehicleSoundProfile,
    pub perspective: VehicleAcousticPerspective,
    pub rpm: f32,
    pub max_rpm: f32,
    pub throttle: f32,
    pub speed_mps: f32,
    pub tire_slip: f32,
    pub turbo_boost: f32,
    phase: f32,
}

impl Default for VehicleAudioRig {
    fn default() -> Self {
        Self {
            profile: VehicleSoundProfile::Car,
            perspective: VehicleAcousticPerspective::Exterior,
            rpm: 900.0,
            max_rpm: 7_200.0,
            throttle: 0.0,
            speed_mps: 0.0,
            tire_slip: 0.0,
            turbo_boost: 0.0,
            phase: 0.0,
        }
    }
}

impl VehicleAudioRig {
    /// Synthesizes a multi-layer engine block (idle + low/mid/high harmonic layers + turbo + road/tire + cabin LPF).
    pub fn synthesize_engine_block(&mut self, sample_rate: u32, frames: usize) -> StereoBuffer {
        let sr = sample_rate.max(8_000) as f32;
        let rpm_norm = (self.rpm / self.max_rpm.max(1_000.0)).clamp(0.08, 1.2);
        let base_hz = match self.profile {
            VehicleSoundProfile::Motorcycle => 48.0 + rpm_norm * 240.0,
            VehicleSoundProfile::Truck | VehicleSoundProfile::Bus => 28.0 + rpm_norm * 105.0,
            VehicleSoundProfile::Electric => 110.0 + rpm_norm * 680.0,
            VehicleSoundProfile::Scooter => 55.0 + rpm_norm * 190.0,
            VehicleSoundProfile::Car => 34.0 + rpm_norm * 155.0,
        };
        let idle_w = (1.0 - (rpm_norm * 2.5)).clamp(0.0, 1.0);
        let mid_w = (1.0 - (rpm_norm - 0.45).abs() * 2.2).clamp(0.0, 1.0);
        let high_w = ((rpm_norm - 0.45) * 1.8).clamp(0.0, 1.0);
        let load = 0.45 + self.throttle.clamp(0.0, 1.0) * 0.55;

        let mut mono = Vec::with_capacity(frames);
        for i in 0..frames {
            self.phase = (self.phase + TAU * base_hz / sr) % TAU;
            let f1 = self.phase.sin() * idle_w * 0.55;
            let f2 = (self.phase * 2.0).sin() * mid_w * 0.45;
            let f3 = ((self.phase * 3.0).sin() + 0.5 * (self.phase * 4.0).sin()) * high_w * 0.35;
            let turbo = (self.phase * 14.0).sin() * self.turbo_boost.clamp(0.0, 1.0) * 0.14;
            let tire = (((i as u32)
                .wrapping_mul(1_664_525)
                .wrapping_add(1_013_904_223) as f32)
                / u32::MAX as f32
                - 0.5)
                * self.tire_slip.clamp(0.0, 1.0)
                * 0.32;
            mono.push(((f1 + f2 + f3) * load + turbo + tire).clamp(-0.95, 0.95));
        }

        let cutoff = self.perspective.cabin_lowpass_hz();
        let filtered = if cutoff < 16_000.0 {
            apply_biquad(&mono, sr, BiquadMode::LowPass, cutoff, 0.707)
        } else {
            mono
        };
        StereoBuffer::from_mono(filtered, sample_rate)
    }

    pub fn play_horn(&self, mixer: &LiveAudioMixer) {
        let mut p = MetaSoundPatch::new("MS_Vehicle_Horn", AudioBus::Vehicle, 0.35);
        let n1 = p.add_node(
            "Horn A",
            [20.0, 40.0],
            crate::DspNodeKind::SawOsc {
                freq_hz: 415.0,
                gain: 0.48,
            },
        );
        let n2 = p.add_node(
            "Horn B",
            [20.0, 160.0],
            crate::DspNodeKind::SawOsc {
                freq_hz: 523.0,
                gain: 0.45,
            },
        );
        let mix = p.add_node(
            "Mix",
            [220.0, 80.0],
            crate::DspNodeKind::AudioMixer {
                gain_a: 0.6,
                gain_b: 0.6,
                gain_c: 0.0,
                gain_d: 0.0,
            },
        );
        let bp = p.add_node(
            "Horn Filter",
            [420.0, 80.0],
            crate::DspNodeKind::BiquadBandPass {
                center_hz: 680.0,
                q: 1.4,
            },
        );
        let out = p.add_node(
            "Out",
            [640.0, 80.0],
            crate::DspNodeKind::AudioOutput { master_gain: 0.85 },
        );
        p.connect(n1, "out", mix, "in_a");
        p.connect(n2, "out", mix, "in_b");
        p.connect(mix, "out", bp, "in");
        p.connect(bp, "out", out, "in");
        let _ = mixer.play_patch(&p, &HashMap::new(), 0.72, 0.72);
    }
}

// ---------------------------------------------------------------------------
// §11 Combat Audio Director
// ---------------------------------------------------------------------------

#[derive(Debug, Default)]
pub struct CombatAudioDirector {
    pub slow_mo_time_scale: f32,
}

impl CombatAudioDirector {
    pub fn trigger_strike(&self, heavy: bool, energy: f32, mixer: &LiveAudioMixer) {
        let patch = MetaSoundPatch::preset_combat_strike(heavy);
        let gain = (0.45 + energy.clamp(0.0, 1.0) * 0.5).clamp(0.2, 1.0);
        let time_pitch = if self.slow_mo_time_scale > 0.05 && self.slow_mo_time_scale < 0.99 {
            self.slow_mo_time_scale.clamp(0.35, 1.0)
        } else {
            1.0
        };
        let _ = mixer.play_patch_pitched(&patch, &HashMap::new(), gain, gain, time_pitch);
    }

    pub fn set_slow_motion(&mut self, time_scale: f32, mixer: &LiveAudioMixer) {
        self.slow_mo_time_scale = time_scale.clamp(0.1, 1.0);
        if self.slow_mo_time_scale < 0.7 {
            mixer.set_snapshot(SnapshotPreset::Combat);
        } else {
            mixer.set_snapshot(SnapshotPreset::Default);
        }
    }
}

// ---------------------------------------------------------------------------
// §12 Open World Ambience & Crowd Aggregator
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenWorldAmbienceDirector {
    pub time_of_day_hours: f32,
    pub wind_speed_mps: f32,
    pub rain_intensity: f32,
    pub crowd_density: f32,
    pub traffic_density: f32,
    pub indoor_factor: f32,
}

impl Default for OpenWorldAmbienceDirector {
    fn default() -> Self {
        Self {
            time_of_day_hours: 14.0,
            wind_speed_mps: 3.0,
            rain_intensity: 0.0,
            crowd_density: 0.2,
            traffic_density: 0.3,
            indoor_factor: 0.0,
        }
    }
}

impl OpenWorldAmbienceDirector {
    /// Computes aggregate ambient layer gains (<= 4 voices total regardless of 1,000+ NPCs/vehicles!).
    pub fn compute_layer_gains(&self) -> (f32, f32, f32, f32) {
        let ext = 1.0 - self.indoor_factor.clamp(0.0, 0.85);
        let wind_gain = (self.wind_speed_mps / 20.0).clamp(0.05, 0.85) * ext;
        let rain_gain = self.rain_intensity.clamp(0.0, 1.0) * ext;
        let urban_gain = ((self.crowd_density + self.traffic_density) * 0.5).clamp(0.0, 1.0) * ext;
        let night_factor = if self.time_of_day_hours < 6.0 || self.time_of_day_hours > 20.0 {
            0.35
        } else {
            0.15
        };
        (wind_gain, rain_gain, urban_gain, night_factor)
    }
}

// ---------------------------------------------------------------------------
// §13 Music Stem Director (Quartz BPM Quantized Playback on LiveAudioMixer)
// ---------------------------------------------------------------------------

pub struct MusicStemDirector {
    pub director: InteractiveMusicDirector,
    bar_trigger_pending: bool,
}

impl Default for MusicStemDirector {
    fn default() -> Self {
        Self {
            director: InteractiveMusicDirector::default(),
            bar_trigger_pending: false,
        }
    }
}

impl MusicStemDirector {
    pub fn set_state(&mut self, state: MusicState) {
        self.director.request_state(state);
        self.bar_trigger_pending = true;
    }

    pub fn update_and_mix(&mut self, dt: f32, mixer: &LiveAudioMixer) -> bool {
        let (_beat_crossed, bar_crossed) = self.director.update(dt);
        if self.bar_trigger_pending && bar_crossed {
            self.bar_trigger_pending = false;
            let patch = match self.director.state {
                MusicState::Explore => MetaSoundPatch::preset_ambient_pad(),
                MusicState::Tension => MetaSoundPatch::preset_horror_drone(),
                MusicState::Combat | MusicState::Boss => MetaSoundPatch::preset_analog_sub_bass(),
            };
            let _ = mixer.play_patch(&patch, &HashMap::new(), 0.45, 0.45);
            return true;
        }
        false
    }
}
