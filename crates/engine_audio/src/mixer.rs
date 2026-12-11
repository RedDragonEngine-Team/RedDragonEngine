//! Real-Time Zero-Allocation Stereo/Multichannel Audio Mixer (`LiveAudioMixer`) — §3, §4, §16, §21.
//!
//! Features:
//! - Fixed-capacity `MAX_RT_VOICES = 64` pre-allocated voice pool (zero RT heap allocations/drops)
//! - Deferred voice retirement queue (`retired_voices`) drained on non-RT threads
//! - Priority-based voice stealing + cursor-preserving voice virtualization
//! - Real-time per-bus 3-band EQ, saturation, Aux Reverb Tank, Aux Delay Line & sidechain ducking
//! - Lock-free atomic telemetry (callback duration, deadline misses, backend errors, and spectrum)
//! - Runtime output device hot-swap & automatic `NullHeadless` fallback

use crate::device::{select_output_device, AudioBackendStatus};
use crate::dsp_rack::{soft_saturate, RtBiquad, RtDelayLine, RtReverbTank};
use crate::metasound::dsp::{apply_biquad, BiquadMode};
use crate::metasound::{AudioBus, MetaSoundPatch, StereoBuffer};
use crate::middleware::{
    BusEq, SnapshotBlender, SnapshotPreset, SpatialAudioEngine, SpatialParams, SubmixBusRack,
    SubmixBusState,
};
use crate::MetaSoundGraph;
use cpal::traits::{DeviceTrait, StreamTrait};
use engine_core::material::PhysicalSurfaceType;
use parking_lot::Mutex;
use std::collections::HashMap;
use std::f32::consts::TAU;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{self, SyncSender};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Instant;

pub const MAX_RT_VOICES: usize = 64;
const MAX_VIRTUAL_VOICES: usize = 128;
const RETIREMENT_CAPACITY: usize = MAX_RT_VOICES;

struct PlayingVoice {
    active: bool,
    left: Vec<f32>,
    right: Vec<f32>,
    cursor_f: f32,
    pitch_rate: f32,
    gain_l: f32,
    gain_r: f32,
    bus: AudioBus,
    priority: u8,
    looping: bool,
    tag: Option<String>,
}

impl Default for PlayingVoice {
    fn default() -> Self {
        Self {
            active: false,
            left: Vec::new(),
            right: Vec::new(),
            cursor_f: 0.0,
            pitch_rate: 1.0,
            gain_l: 1.0,
            gain_r: 1.0,
            bus: AudioBus::Sfx,
            priority: 128,
            looping: false,
            tag: None,
        }
    }
}

/// Lock-free atomic real-time audio telemetry (§21).
#[derive(Default)]
pub struct AudioRtTelemetry {
    pub callback_count: AtomicU64,
    pub callback_us_last: AtomicU64,
    pub callback_us_max: AtomicU64,
    pub underruns: AtomicU64,
    pub backend_errors: AtomicU64,
    pub active_voices: AtomicU32,
    pub virtual_voices: AtomicU32,
    pub spectrum_bands: [AtomicU32; 8],
}

impl AudioRtTelemetry {
    pub fn snapshot(&self) -> AudioTelemetrySnapshot {
        let mut bands = [0.0_f32; 8];
        for (i, b) in self.spectrum_bands.iter().enumerate() {
            bands[i] = f32::from_bits(b.load(Ordering::Relaxed));
        }
        AudioTelemetrySnapshot {
            callback_count: self.callback_count.load(Ordering::Relaxed),
            callback_us_last: self.callback_us_last.load(Ordering::Relaxed),
            callback_us_max: self.callback_us_max.load(Ordering::Relaxed),
            underruns: self.underruns.load(Ordering::Relaxed),
            backend_errors: self.backend_errors.load(Ordering::Relaxed),
            active_voices: self.active_voices.load(Ordering::Relaxed),
            virtual_voices: self.virtual_voices.load(Ordering::Relaxed),
            spectrum_bands: bands,
        }
    }
}

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct AudioTelemetrySnapshot {
    pub callback_count: u64,
    pub callback_us_last: u64,
    pub callback_us_max: u64,
    pub underruns: u64,
    #[serde(default)]
    pub backend_errors: u64,
    pub active_voices: u32,
    pub virtual_voices: u32,
    pub spectrum_bands: [f32; 8],
}

struct MixerSharedState {
    voices: Vec<PlayingVoice>,
    virtual_voices: Vec<PlayingVoice>,
    retired_voices: Vec<PlayingVoice>,
    output_rate: u32,
    rack: SubmixBusRack,
    snapshots: SnapshotBlender,
    bus_low_eq: [RtBiquad; AudioBus::COUNT],
    bus_high_eq: [RtBiquad; AudioBus::COUNT],
    reverb: RtReverbTank,
    delay: RtDelayLine,
    peak_l: f32,
    peak_r: f32,
    lpf_prev_l: f32,
    lpf_prev_r: f32,
}

struct AudioOutput {
    name: String,
    failed: Arc<AtomicBool>,
}

impl AudioOutput {
    fn status(&self) -> AudioBackendStatus {
        if self.failed.load(Ordering::Relaxed) {
            AudioBackendStatus::NullHeadlessFallback
        } else {
            AudioBackendStatus::HardwareActive
        }
    }
}

struct SwitchOutput {
    preferred_name: Option<String>,
    done: SyncSender<AudioBackendStatus>,
}

fn scaled_impact_mix(intensity: f32) -> Option<(f32, f32)> {
    let intensity = if intensity.is_finite() {
        intensity.clamp(0.0, 1.0)
    } else {
        0.0
    };
    if intensity < 0.04 {
        return None;
    }
    Some((0.18 + intensity * 0.72, 0.72 + intensity * 0.56))
}

/// Real-time Stereo Submix Audio Mixer with zero-allocation RT callback.
pub struct LiveAudioMixer {
    state: Arc<Mutex<MixerSharedState>>,
    telemetry: Arc<AudioRtTelemetry>,
    /// Stable source rate for procedural PCM and raw voices, across device switches.
    pub sample_rate: u32,
    output: Arc<Mutex<Option<AudioOutput>>>,
    output_commands: Option<SyncSender<SwitchOutput>>,
    output_owner: Option<JoinHandle<()>>,
}

impl Drop for LiveAudioMixer {
    fn drop(&mut self) {
        // Closing the queue wakes the owner, which destroys its local Stream.
        drop(self.output_commands.take());
        if let Some(owner) = self.output_owner.take() {
            let _ = owner.join();
        }
    }
}

impl LiveAudioMixer {
    pub fn start() -> Arc<Self> {
        Self::start_inner(true)
    }

    /// Create a deterministic offline mixer without opening an audio device.
    pub fn start_headless() -> Arc<Self> {
        Self::start_inner(false)
    }

    fn start_inner(hardware: bool) -> Arc<Self> {
        let output = Arc::new(Mutex::new(None));
        let mut mixer = Self {
            state: Arc::new(Mutex::new(Self::initial_state())),
            telemetry: Arc::new(AudioRtTelemetry::default()),
            sample_rate: 44_100,
            output,
            output_commands: None,
            output_owner: None,
        };
        if hardware {
            mixer.start_output_owner();
        }
        Arc::new(mixer)
    }

    fn initial_state() -> MixerSharedState {
        let mut voices = Vec::with_capacity(MAX_RT_VOICES);
        for _ in 0..MAX_RT_VOICES {
            voices.push(PlayingVoice::default());
        }
        MixerSharedState {
            voices,
            virtual_voices: Vec::with_capacity(MAX_VIRTUAL_VOICES),
            retired_voices: Vec::with_capacity(RETIREMENT_CAPACITY),
            output_rate: 44_100,
            rack: SubmixBusRack::default(),
            snapshots: SnapshotBlender::default(),
            bus_low_eq: [RtBiquad::default(); AudioBus::COUNT],
            bus_high_eq: [RtBiquad::default(); AudioBus::COUNT],
            reverb: RtReverbTank::new(44_100),
            delay: RtDelayLine::new(44_100, 1.0),
            peak_l: 0.0,
            peak_r: 0.0,
            lpf_prev_l: 0.0,
            lpf_prev_r: 0.0,
        }
    }

    fn start_output_owner(&mut self) {
        let (commands, requests) = mpsc::sync_channel::<SwitchOutput>(0);
        let (ready, initial_rate) = mpsc::sync_channel(1);
        let state = Arc::clone(&self.state);
        let telemetry = Arc::clone(&self.telemetry);
        let output = Arc::clone(&self.output);
        if let Ok(owner) = thread::Builder::new()
            .name("rde-audio-output".into())
            .spawn(move || {
                // CPAL's platform Stream is !Send + !Sync. It never leaves this thread.
                let mut stream = Self::open_stream(None, &state, &telemetry, &output, None);
                let source_rate = state.lock().output_rate;
                let _ = ready.send(source_rate);
                for request in requests {
                    // Stop the previous callback before reconfiguring shared DSP state.
                    drop(stream.take());
                    stream = Self::open_stream(
                        request.preferred_name.as_deref(),
                        &state,
                        &telemetry,
                        &output,
                        Some(source_rate),
                    );
                    let status = output.lock().as_ref().map_or(
                        AudioBackendStatus::NullHeadlessFallback,
                        AudioOutput::status,
                    );
                    let _ = request.done.send(status);
                }
                drop(stream);
            })
        {
            self.sample_rate = initial_rate.recv().unwrap_or(44_100);
            self.output_commands = Some(commands);
            self.output_owner = Some(owner);
        }
    }

    fn set_output_rate(st: &mut MixerSharedState, sample_rate: u32) {
        if st.output_rate == sample_rate {
            return;
        }
        let mut reverb = RtReverbTank::new(sample_rate);
        reverb.feedback = st.reverb.feedback;
        reverb.damping = st.reverb.damping;
        reverb.wet = st.reverb.wet;
        st.reverb = reverb;
        let mut delay = RtDelayLine::new(sample_rate, 1.0);
        delay.delay_samples =
            st.delay.delay_samples * sample_rate as usize / st.output_rate as usize;
        delay.feedback = st.delay.feedback;
        delay.wet = st.delay.wet;
        st.delay = delay;
        for b in AudioBus::ALL {
            let eq = st.rack.get(b).eq;
            st.bus_low_eq[b.index()].set_low_shelf(sample_rate as f32, 220.0, eq.low_db);
            st.bus_high_eq[b.index()].set_high_shelf(sample_rate as f32, 3200.0, eq.high_db);
        }
        st.output_rate = sample_rate;
    }

    fn open_stream(
        preferred_device: Option<&str>,
        state: &Arc<Mutex<MixerSharedState>>,
        telemetry: &Arc<AudioRtTelemetry>,
        output: &Mutex<Option<AudioOutput>>,
        source_rate: Option<u32>,
    ) -> Option<cpal::Stream> {
        *output.lock() = None;
        if let Some(device) = select_output_device(preferred_device) {
            let dev_name = device.name().unwrap_or_else(|_| "Default Output".into());
            if let Ok(config) = device.default_output_config() {
                let sample_rate = config.sample_rate().0.max(1);
                Self::set_output_rate(&mut state.lock(), sample_rate);
                let sr_f = sample_rate as f32;
                let pitch_scale = source_rate.unwrap_or(sample_rate) as f32 / sr_f;
                let channels = config.channels() as usize;
                let st_clone = Arc::clone(state);
                let tel_clone = Arc::clone(telemetry);
                let tel_err = Arc::clone(telemetry);
                let failed = Arc::new(AtomicBool::new(false));
                let failed_callback = Arc::clone(&failed);

                if let Ok(stream) = device.build_output_stream(
                    &config.into(),
                    move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
                        let t0 = Instant::now();
                        tel_clone.callback_count.fetch_add(1, Ordering::Relaxed);
                        let Some(mut st) = st_clone.try_lock() else {
                            tel_clone.underruns.fetch_add(1, Ordering::Relaxed);
                            data.fill(0.0);
                            return;
                        };
                        Self::render_block_locked(
                            &mut st,
                            &tel_clone,
                            data,
                            channels,
                            sr_f,
                            pitch_scale,
                        );
                        drop(st);
                        let us = t0.elapsed().as_micros() as u64;
                        tel_clone.callback_us_last.store(us, Ordering::Relaxed);
                        tel_clone.callback_us_max.fetch_max(us, Ordering::Relaxed);
                        if us as f32 > (data.len() / channels.max(1)) as f32 * 1_000_000.0 / sr_f {
                            tel_clone.underruns.fetch_add(1, Ordering::Relaxed);
                        }
                    },
                    move |_err| {
                        tel_err.backend_errors.fetch_add(1, Ordering::Relaxed);
                        failed_callback.store(true, Ordering::Relaxed);
                    },
                    None,
                ) {
                    if stream.play().is_ok() {
                        *output.lock() = Some(AudioOutput {
                            name: dev_name,
                            failed,
                        });
                        return Some(stream);
                    }
                }
            }
        }
        Self::set_output_rate(&mut state.lock(), source_rate.unwrap_or(44_100));
        None
    }

    /// Zero-allocation audio block mixer (callable directly in RT callback and deterministic tests).
    fn render_block_locked(
        st: &mut MixerSharedState,
        telemetry: &AudioRtTelemetry,
        data: &mut [f32],
        channels: usize,
        sr_f: f32,
        pitch_scale: f32,
    ) {
        let channels = channels.max(1);
        let frames = data.len() / channels;
        let (output, tail) = data.split_at_mut(frames * channels);
        tail.fill(0.0);
        let dt = frames as f32 / sr_f.max(1.0);
        st.snapshots.update(dt);

        // Advance virtualized voices so they preserve exact playback position without mixing
        for vv in st.virtual_voices.iter_mut() {
            vv.cursor_f += vv.pitch_rate * pitch_scale * frames as f32;
            if vv.looping && !vv.left.is_empty() {
                vv.cursor_f %= vv.left.len() as f32;
            }
        }

        let voice_active = st
            .voices
            .iter()
            .any(|v| v.active && v.bus == AudioBus::Voice && (v.cursor_f as usize) < v.left.len());
        let master_gain = st.rack.effective_bus_gain(AudioBus::Master, false, 1.0);

        let mut bus_gains = [1.0_f32; AudioBus::COUNT];
        let mut bus_rev_send = [0.0_f32; AudioBus::COUNT];
        let mut bus_del_send = [0.0_f32; AudioBus::COUNT];
        let mut bus_sat = [1.0_f32; AudioBus::COUNT];
        for b in AudioBus::ALL {
            let idx = b.index();
            let snap_m = st.snapshots.current.bus_multiplier(b);
            bus_gains[idx] = st.rack.effective_bus_gain(b, voice_active, snap_m);
            let bs = st.rack.get(b);
            bus_rev_send[idx] = bs.reverb_send;
            bus_del_send[idx] = bs.delay_send;
            bus_sat[idx] = bs.saturation;
        }

        let cutoff = st
            .snapshots
            .current
            .global_lowpass_hz
            .clamp(200.0, 18_000.0);
        let use_lpf = cutoff < 16_500.0;
        let rc = 1.0 / (TAU * cutoff);
        let alpha = (1.0 / sr_f) / (rc + 1.0 / sr_f);

        let mut block_peak_l = 0.0_f32;
        let mut block_peak_r = 0.0_f32;
        let mut prev_l = st.lpf_prev_l;
        let mut prev_r = st.lpf_prev_r;
        let mut spec_accum = [0.0_f32; 8];

        // Voice promotion runs after the block. The active set can only shrink while
        // mixing, so avoid scanning every inactive slot for every output sample.
        let mut active_slots = [0; MAX_RT_VOICES];
        let mut active_len = 0;
        for (index, voice) in st.voices.iter().enumerate() {
            if voice.active {
                active_slots[active_len] = index;
                active_len += 1;
            }
        }
        let voices = &mut st.voices;
        let bus_low_eq = &mut st.bus_low_eq;
        let bus_high_eq = &mut st.bus_high_eq;
        let reverb = &mut st.reverb;
        let delay = &mut st.delay;
        let rack = &st.rack;

        for (frame_idx, frame) in output.chunks_exact_mut(channels).enumerate() {
            let mut bus_l = [0.0_f32; AudioBus::COUNT];
            let mut bus_r = [0.0_f32; AudioBus::COUNT];

            for &index in &active_slots[..active_len] {
                let v = &mut voices[index];
                if !v.active || v.left.is_empty() {
                    continue;
                }
                let mut i0 = v.cursor_f as usize;
                if i0 >= v.left.len() {
                    if v.looping {
                        v.cursor_f %= v.left.len() as f32;
                        i0 = v.cursor_f as usize;
                    } else {
                        v.active = false;
                        continue;
                    }
                }
                let i1 = if v.looping {
                    (i0 + 1) % v.left.len()
                } else {
                    (i0 + 1).min(v.left.len() - 1)
                };
                let frac = v.cursor_f - i0 as f32;
                let sl = v.left[i0] * (1.0 - frac) + v.left[i1] * frac;
                let sr_s = v.right[i0] * (1.0 - frac) + v.right[i1] * frac;
                let bi = v.bus.index();
                bus_l[bi] += sl * v.gain_l;
                bus_r[bi] += sr_s * v.gain_r;
                v.cursor_f += v.pitch_rate * pitch_scale;
            }

            let mut mix_l = 0.0_f32;
            let mut mix_r = 0.0_f32;
            let mut rev_in_l = 0.0_f32;
            let mut rev_in_r = 0.0_f32;
            let mut del_in_l = 0.0_f32;
            let mut del_in_r = 0.0_f32;

            for bi in 0..AudioBus::COUNT {
                let (el, er) = bus_low_eq[bi].process_stereo(bus_l[bi], bus_r[bi]);
                let (el, er) = bus_high_eq[bi].process_stereo(el, er);
                let sl = soft_saturate(el * bus_gains[bi], bus_sat[bi]);
                let sr_s = soft_saturate(er * bus_gains[bi], bus_sat[bi]);
                mix_l += sl;
                mix_r += sr_s;
                rev_in_l += sl * bus_rev_send[bi];
                rev_in_r += sr_s * bus_rev_send[bi];
                del_in_l += sl * bus_del_send[bi];
                del_in_r += sr_s * bus_del_send[bi];
            }

            let (rv_l, rv_r) = reverb.process_stereo(rev_in_l, rev_in_r);
            let (dl_l, dl_r) = delay.process_stereo(del_in_l, del_in_r);
            let mut l = mix_l + rv_l + dl_l;
            let mut r = mix_r + rv_r + dl_r;

            if use_lpf {
                prev_l += alpha * (l - prev_l);
                prev_r += alpha * (r - prev_r);
                l = prev_l;
                r = prev_r;
            }
            l = rack.limit_sample(l * master_gain);
            r = rack.limit_sample(r * master_gain);
            block_peak_l = block_peak_l.max(l.abs());
            block_peak_r = block_peak_r.max(r.abs());
            let band = (frame_idx * 8 / frames.max(1)).min(7);
            spec_accum[band] = spec_accum[band].max((l.abs() + r.abs()) * 0.5);

            if channels >= 2 {
                frame[0] = l;
                frame[1] = r;
                for ch in frame.iter_mut().skip(2) {
                    *ch = 0.0;
                }
            } else if !frame.is_empty() {
                frame[0] = (l + r) * 0.5;
            }
        }

        st.lpf_prev_l = prev_l;
        st.lpf_prev_r = prev_r;
        st.peak_l = (st.peak_l * 0.72).max(block_peak_l);
        st.peak_r = (st.peak_r * 0.72).max(block_peak_r);

        // Retire whole voices so PCM and tags are reclaimed on a control thread.
        let mut active_cnt = 0u32;
        for v in st.voices.iter_mut() {
            if v.active {
                active_cnt += 1;
            } else {
                if v.left.capacity() != 0 || v.right.capacity() != 0 || v.tag.is_some() {
                    if st.retired_voices.len() == RETIREMENT_CAPACITY {
                        continue;
                    }
                    st.retired_voices.push(std::mem::take(v));
                }
                // Re-promote highest-priority virtualized voice when a hardware slot frees
                if let Some((best_idx, _)) = st
                    .virtual_voices
                    .iter()
                    .enumerate()
                    .filter(|(_, vv)| vv.looping || (vv.cursor_f as usize) < vv.left.len())
                    .max_by_key(|(_, vv)| vv.priority)
                {
                    *v = st.virtual_voices.swap_remove(best_idx);
                    active_cnt += 1;
                }
            }
        }
        let mut i = 0;
        while i < st.virtual_voices.len() && st.retired_voices.len() < RETIREMENT_CAPACITY {
            let v = &st.virtual_voices[i];
            if !v.looping && (v.cursor_f as usize) >= v.left.len() {
                st.retired_voices.push(st.virtual_voices.swap_remove(i));
            } else {
                i += 1;
            }
        }
        telemetry.active_voices.store(active_cnt, Ordering::Relaxed);
        telemetry
            .virtual_voices
            .store(st.virtual_voices.len() as u32, Ordering::Relaxed);
        for (i, val) in spec_accum.iter().enumerate() {
            telemetry.spectrum_bands[i].store(val.to_bits(), Ordering::Relaxed);
        }
    }

    /// Deterministic offline block render helper for benchmarks & perceptual validation.
    pub fn render_offline_block(&self, frames: usize) -> Vec<f32> {
        let mut data = vec![0.0_f32; frames * 2];
        let mut st = self.state.lock();
        let output_rate = st.output_rate as f32;
        Self::render_block_locked(
            &mut st,
            &self.telemetry,
            &mut data,
            2,
            output_rate,
            self.sample_rate as f32 / output_rate,
        );
        drop(st);
        self.drain_retired();
        data
    }

    pub fn switch_output_device(&self, preferred_device: Option<&str>) -> AudioBackendStatus {
        let Some(commands) = &self.output_commands else {
            return AudioBackendStatus::NullHeadlessFallback;
        };
        let (done, status) = mpsc::sync_channel(1);
        if commands
            .send(SwitchOutput {
                preferred_name: preferred_device.map(str::to_owned),
                done,
            })
            .is_err()
        {
            return AudioBackendStatus::NullHeadlessFallback;
        }
        status
            .recv()
            .unwrap_or(AudioBackendStatus::NullHeadlessFallback)
    }

    pub fn backend_status(&self) -> AudioBackendStatus {
        self.output.lock().as_ref().map_or(
            AudioBackendStatus::NullHeadlessFallback,
            AudioOutput::status,
        )
    }

    pub fn device_name(&self) -> String {
        self.output
            .lock()
            .as_ref()
            .filter(|output| !output.failed.load(Ordering::Relaxed))
            .map_or_else(|| "NullHeadless".into(), |output| output.name.clone())
    }

    pub fn telemetry(&self) -> AudioTelemetrySnapshot {
        self.telemetry.snapshot()
    }

    fn drain_retired(&self) {
        let drained = {
            let mut st = self.state.lock();
            if st.retired_voices.is_empty() {
                return;
            }
            std::array::from_fn::<_, RETIREMENT_CAPACITY, _>(|_| st.retired_voices.pop())
        };
        drop(drained);
    }

    pub fn play_metasound(&self, graph: &MetaSoundGraph, gain_l: f32, gain_r: f32) {
        let pcm = graph.render_mono(self.sample_rate, &HashMap::new());
        self.push_voice_ex(
            pcm.clone(),
            pcm,
            AudioBus::Sfx,
            gain_l,
            gain_r,
            1.0,
            128,
            false,
            None,
        );
    }

    pub fn play_surface_impact(&self, surface: PhysicalSurfaceType) {
        let patch = MetaSoundPatch::preset_surface_impact(surface);
        let _ = self.play_patch(&patch, &HashMap::new(), 0.9, 0.9);
    }

    pub fn play_surface_impact_scaled(&self, surface: PhysicalSurfaceType, intensity: f32) {
        let Some((gain, pitch)) = scaled_impact_mix(intensity) else {
            return;
        };
        let patch = MetaSoundPatch::preset_surface_impact(surface);
        let _ = self.play_patch_pitched(&patch, &HashMap::new(), gain, gain, pitch);
    }

    pub fn play_patch(
        &self,
        patch: &MetaSoundPatch,
        samples_lib: &HashMap<String, Vec<f32>>,
        gain_l: f32,
        gain_r: f32,
    ) -> StereoBuffer {
        self.play_patch_pitched(patch, samples_lib, gain_l, gain_r, 1.0)
    }

    pub fn play_patch_pitched(
        &self,
        patch: &MetaSoundPatch,
        samples_lib: &HashMap<String, Vec<f32>>,
        gain_l: f32,
        gain_r: f32,
        pitch_rate: f32,
    ) -> StereoBuffer {
        let mut buf = patch.render_stereo(self.sample_rate, samples_lib);
        let eq = self.get_bus(patch.bus).eq;
        apply_3band_eq(&mut buf, eq);
        self.play_stereo_buffer_pitched(&buf, patch.bus, gain_l, gain_r, pitch_rate);
        buf
    }

    pub fn play_patch_spatial(
        &self,
        patch: &MetaSoundPatch,
        samples_lib: &HashMap<String, Vec<f32>>,
        spatial: &SpatialAudioEngine,
        params: &SpatialParams,
    ) -> StereoBuffer {
        let res = spatial.evaluate(params);
        let mut buf = patch.render_stereo(self.sample_rate, samples_lib);
        let eq = self.get_bus(patch.bus).eq;
        apply_3band_eq(&mut buf, eq);
        if res.lowpass_hz < 16_000.0 {
            let sr = buf.sample_rate as f32;
            buf.left = apply_biquad(&buf.left, sr, BiquadMode::LowPass, res.lowpass_hz, 0.707);
            buf.right = apply_biquad(&buf.right, sr, BiquadMode::LowPass, res.lowpass_hz, 0.707);
            buf.update_peaks();
        }
        self.play_stereo_buffer_pitched(&buf, patch.bus, res.gain_l, res.gain_r, res.doppler_pitch);
        buf
    }

    pub fn play_stereo_buffer(&self, buf: &StereoBuffer, bus: AudioBus, gain_l: f32, gain_r: f32) {
        self.play_stereo_buffer_pitched(buf, bus, gain_l, gain_r, 1.0);
    }

    pub fn play_stereo_buffer_pitched(
        &self,
        buf: &StereoBuffer,
        bus: AudioBus,
        gain_l: f32,
        gain_r: f32,
        pitch_rate: f32,
    ) {
        let sr_ratio = if buf.sample_rate > 0 && self.sample_rate > 0 {
            buf.sample_rate as f32 / self.sample_rate as f32
        } else {
            1.0
        };
        self.push_voice_ex(
            buf.left.clone(),
            buf.right.clone(),
            bus,
            gain_l,
            gain_r,
            (pitch_rate * sr_ratio).clamp(0.25, 4.0),
            128,
            false,
            None,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn push_voice_ex(
        &self,
        mut left: Vec<f32>,
        mut right: Vec<f32>,
        bus: AudioBus,
        gain_l: f32,
        gain_r: f32,
        pitch_rate: f32,
        priority: u8,
        looping: bool,
        tag: Option<String>,
    ) {
        let frames = left.len().min(right.len());
        if frames == 0 {
            return;
        }
        left.truncate(frames);
        right.truncate(frames);
        self.drain_retired();
        let mut st = self.state.lock();
        if let Some(slot) = st.voices.iter_mut().find(|v| !v.active) {
            *slot = PlayingVoice {
                active: true,
                left,
                right,
                cursor_f: 0.0,
                pitch_rate,
                gain_l,
                gain_r,
                bus,
                priority,
                looping,
                tag,
            };
            return;
        }
        // Priority-based voice stealing + virtualization of stolen voice
        if let Some((idx, _)) = st.voices.iter().enumerate().min_by(|(_, a), (_, b)| {
            a.priority
                .cmp(&b.priority)
                .then_with(|| (a.gain_l + a.gain_r).total_cmp(&(b.gain_l + b.gain_r)))
        }) {
            if priority >= st.voices[idx].priority {
                let stolen = std::mem::replace(
                    &mut st.voices[idx],
                    PlayingVoice {
                        active: true,
                        left,
                        right,
                        cursor_f: 0.0,
                        pitch_rate,
                        gain_l,
                        gain_r,
                        bus,
                        priority,
                        looping,
                        tag,
                    },
                );
                if st.virtual_voices.len() < MAX_VIRTUAL_VOICES
                    && (stolen.looping || (stolen.cursor_f as usize) < stolen.left.len())
                {
                    st.virtual_voices.push(stolen);
                }
            }
        }
    }

    pub fn stop_by_tag(&self, tag: &str) {
        let mut st = self.state.lock();
        for v in st.voices.iter_mut() {
            if v.active && v.tag.as_deref() == Some(tag) {
                v.active = false;
            }
        }
        st.virtual_voices.retain(|v| v.tag.as_deref() != Some(tag));
    }

    pub fn stop_all(&self) {
        let mut st = self.state.lock();
        for v in st.voices.iter_mut() {
            *v = PlayingVoice::default();
        }
        st.virtual_voices.clear();
        st.retired_voices.clear();
        st.peak_l = 0.0;
        st.peak_r = 0.0;
    }

    pub fn active_voice_count(&self) -> usize {
        self.state.lock().voices.iter().filter(|v| v.active).count()
    }

    pub fn virtual_voice_count(&self) -> usize {
        self.state.lock().virtual_voices.len()
    }

    pub fn peaks(&self) -> (f32, f32) {
        let st = self.state.lock();
        (st.peak_l, st.peak_r)
    }

    pub fn get_bus(&self, bus: AudioBus) -> SubmixBusState {
        self.state.lock().rack.get(bus)
    }

    pub fn set_bus(&self, bus: AudioBus, gain: f32, muted: bool) {
        self.state.lock().rack.set_gain_mute(bus, gain, muted);
    }

    pub fn set_bus_solo(&self, bus: AudioBus, solo: bool) {
        self.state.lock().rack.set_solo(bus, solo);
    }

    pub fn set_bus_eq(&self, bus: AudioBus, eq: BusEq) {
        let mut st = self.state.lock();
        st.rack.set_eq(bus, eq);
        let rate = st.output_rate as f32;
        st.bus_low_eq[bus.index()].set_low_shelf(rate, 220.0, eq.low_db);
        st.bus_high_eq[bus.index()].set_high_shelf(rate, 3200.0, eq.high_db);
    }

    pub fn set_bus_sends(&self, bus: AudioBus, reverb_send: f32, delay_send: f32) {
        self.state
            .lock()
            .rack
            .set_sends(bus, reverb_send, delay_send);
    }

    pub fn set_reverb_params(&self, feedback: f32, damping: f32, wet: f32) {
        let mut st = self.state.lock();
        st.reverb.feedback = feedback;
        st.reverb.damping = damping;
        st.reverb.wet = wet;
    }

    pub fn set_music_duck(&self, amount: f32) {
        self.state.lock().rack.music_duck_amount = amount.clamp(0.0, 0.85);
    }

    pub fn music_duck(&self) -> f32 {
        self.state.lock().rack.music_duck_amount
    }

    pub fn set_master_limiter(&self, enabled: bool) {
        self.state.lock().rack.master_limiter_enabled = enabled;
    }

    pub fn master_limiter_enabled(&self) -> bool {
        self.state.lock().rack.master_limiter_enabled
    }

    pub fn set_snapshot(&self, preset: SnapshotPreset) {
        self.state.lock().snapshots.set_preset(preset);
    }

    pub fn active_snapshot(&self) -> SnapshotPreset {
        self.state.lock().snapshots.target.preset
    }

    pub fn snapshot_lowpass_hz(&self) -> f32 {
        self.state.lock().snapshots.current.global_lowpass_hz
    }
}

#[cfg(test)]
mod tests {
    use super::{scaled_impact_mix, LiveAudioMixer, MAX_RT_VOICES, RETIREMENT_CAPACITY};
    use crate::metasound::{AudioBus, StereoBuffer};

    #[test]
    fn surface_impact_gain_and_pitch_follow_contact_strength() {
        assert!(scaled_impact_mix(0.0).is_none());
        assert!(scaled_impact_mix(f32::NAN).is_none());
        let light = scaled_impact_mix(0.2).unwrap();
        let heavy = scaled_impact_mix(0.9).unwrap();
        assert!(heavy.0 > light.0 && heavy.1 > light.1);
        assert!(heavy.0 <= 0.9 && heavy.1 <= 1.3);
    }

    #[test]
    fn rt_mixer_virtualizes_overflow_voices_without_dropping_high_priority() {
        let mixer = LiveAudioMixer::start_headless();
        let buf = StereoBuffer::from_mono(vec![0.25; 4096], 44_100);
        for i in 0..(MAX_RT_VOICES + 12) {
            let prio = if i < 8 { 250 } else { 32 };
            mixer.push_voice_ex(
                buf.left.clone(),
                buf.right.clone(),
                AudioBus::Sfx,
                0.5,
                0.5,
                1.0,
                prio,
                false,
                None,
            );
        }
        assert_eq!(mixer.active_voice_count(), MAX_RT_VOICES);
        assert!(mixer.virtual_voice_count() > 0);
        let out = mixer.render_offline_block(256);
        assert_eq!(out.len(), 512);
    }

    #[test]
    fn full_retirement_queue_preserves_storage_and_bounds() {
        let mixer = LiveAudioMixer::start_headless();
        let mut st = mixer.state.lock();
        for voice in &mut st.voices {
            voice.left = vec![0.25];
            voice.right = vec![0.25];
            voice.tag = Some("finished".into());
        }
        let mut samples = [0.0; 2];
        LiveAudioMixer::render_block_locked(
            &mut st,
            &mixer.telemetry,
            &mut samples,
            2,
            44_100.0,
            1.0,
        );
        assert_eq!(st.retired_voices.len(), RETIREMENT_CAPACITY);
        let storage = st.retired_voices.as_ptr();
        drop(st);
        mixer.drain_retired();
        let st = mixer.state.lock();
        assert!(st.retired_voices.is_empty());
        assert_eq!(st.retired_voices.as_ptr(), storage);
    }

    #[test]
    fn output_owner_survives_concurrent_device_switches_and_shutdown() {
        fn require_send_sync<T: Send + Sync>() {}
        require_send_sync::<LiveAudioMixer>();
        let cycles = std::env::var("RDE_AUDIO_STRESS_CYCLES")
            .ok()
            .and_then(|value| value.parse::<usize>().ok())
            .unwrap_or(5);
        let require_callback = std::env::var_os("RDE_AUDIO_REQUIRE_CALLBACK").is_some();
        for _ in 0..cycles {
            let mixer = LiveAudioMixer::start();
            std::thread::scope(|scope| {
                for _ in 0..3 {
                    scope.spawn(|| {
                        for _ in 0..3 {
                            mixer.switch_output_device(None);
                        }
                    });
                }
                scope.spawn(|| {
                    for _ in 0..20 {
                        mixer.push_voice_ex(
                            vec![0.0; 256],
                            vec![0.0; 128],
                            AudioBus::Sfx,
                            0.0,
                            0.0,
                            1.0,
                            100,
                            false,
                            Some("stress".into()),
                        );
                        mixer.stop_by_tag("stress");
                    }
                });
            });
            let deadline = std::time::Instant::now() + std::time::Duration::from_millis(250);
            while mixer.backend_status() == crate::device::AudioBackendStatus::HardwareActive
                && mixer.telemetry().callback_count == 0
                && std::time::Instant::now() < deadline
            {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            let snapshot = mixer.telemetry();
            eprintln!(
                "audio backend={:?} callbacks={} underruns={} backend_errors={}",
                mixer.backend_status(),
                snapshot.callback_count,
                snapshot.underruns,
                snapshot.backend_errors
            );
            assert!(!require_callback || snapshot.callback_count > 0);
            drop(mixer);
        }
    }
}

/// True 3-Band Biquad EQ (Low < 250 Hz, Mid 250..3000 Hz, High > 3000 Hz) applied to a StereoBuffer.
pub fn apply_3band_eq(buf: &mut StereoBuffer, eq: BusEq) {
    if eq.low_db.abs() < 0.05 && eq.mid_db.abs() < 0.05 && eq.high_db.abs() < 0.05 {
        return;
    }
    let sr = buf.sample_rate as f32;
    let gl = 10.0_f32.powf(eq.low_db / 20.0);
    let gm = 10.0_f32.powf(eq.mid_db / 20.0);
    let gh = 10.0_f32.powf(eq.high_db / 20.0);

    for ch in [&mut buf.left, &mut buf.right] {
        let low = apply_biquad(ch, sr, BiquadMode::LowPass, 250.0, 0.707);
        let mid = apply_biquad(ch, sr, BiquadMode::BandPass, 1100.0, 0.707);
        let high = apply_biquad(ch, sr, BiquadMode::HighPass, 3000.0, 0.707);
        for i in 0..ch.len() {
            ch[i] = (low[i] * gl + mid[i] * gm + high[i] * gh).clamp(-1.0, 1.0);
        }
    }
    buf.update_peaks();
}

/// Export any rendered `StereoBuffer` to a standard 16-bit PCM Stereo `.wav` file on disk.
pub fn export_wav(buf: &StereoBuffer, path: &Path) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: buf.sample_rate,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::create(path, spec).map_err(|e| e.to_string())?;
    let len = buf.left.len().min(buf.right.len());
    for i in 0..len {
        let l = (buf.left[i].clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
        let r = (buf.right[i].clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
        writer.write_sample(l).map_err(|e| e.to_string())?;
        writer.write_sample(r).map_err(|e| e.to_string())?;
    }
    writer.finalize().map_err(|e| e.to_string())
}
