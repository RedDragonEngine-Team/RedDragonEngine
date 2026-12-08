//! Real-Time Windows WASAPI 32-Voice Stereo Audio Mixer (`LiveAudioMixer`).
//! Integrates:
//! - `SubmixBusRack` (Gain, Mute, Solo, 3-Band EQ, Voice->Music Sidechain Ducking, Master Limiter)
//! - `SnapshotBlender` (UE5 Sound Mix / Wwise States: Underwater LPF, Combat, Cathedral, PauseMenu)
//! - Real-time global snapshot low-pass filter on the master bus
//! - 3D Spatialized playback (`play_patch_spatial`) & 16-bit Stereo WAV export (`export_wav`).

use crate::metasound::dsp::{apply_biquad, BiquadMode};
use crate::metasound::{AudioBus, MetaSoundPatch, StereoBuffer};
use crate::middleware::{
    BusEq, SnapshotBlender, SnapshotPreset, SpatialAudioEngine, SpatialParams, SubmixBusRack,
    SubmixBusState,
};
use crate::MetaSoundGraph;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use engine_core::material::PhysicalSurfaceType;
use parking_lot::Mutex;
use std::collections::HashMap;
use std::f32::consts::TAU;
use std::path::Path;
use std::sync::Arc;

struct PlayingVoice {
    left: Vec<f32>,
    right: Vec<f32>,
    cursor_f: f32,
    pitch_rate: f32,
    gain_l: f32,
    gain_r: f32,
    bus: AudioBus,
}

struct MixerSharedState {
    voices: Vec<PlayingVoice>,
    rack: SubmixBusRack,
    snapshots: SnapshotBlender,
    peak_l: f32,
    peak_r: f32,
    lpf_prev_l: f32,
    lpf_prev_r: f32,
}

fn scaled_impact_mix(intensity: f32) -> Option<(f32, f32)> {
    let intensity = if intensity.is_finite() { intensity.clamp(0.0, 1.0) } else { 0.0 };
    if intensity < 0.04 {
        return None;
    }
    Some((0.18 + intensity * 0.72, 0.72 + intensity * 0.56))
}

/// Real-time Windows WASAPI Stereo Submix Audio Mixer for MetaSound patches.
pub struct LiveAudioMixer {
    state: Arc<Mutex<MixerSharedState>>,
    pub sample_rate: u32,
    _stream: Option<cpal::Stream>,
}

// Safety: `cpal::Stream` is kept alive for the lifetime of the mixer on Windows WASAPI.
unsafe impl Send for LiveAudioMixer {}
unsafe impl Sync for LiveAudioMixer {}

impl LiveAudioMixer {
    pub fn start() -> Arc<Self> {
        let state = Arc::new(Mutex::new(MixerSharedState {
            voices: Vec::new(),
            rack: SubmixBusRack::default(),
            snapshots: SnapshotBlender::default(),
            peak_l: 0.0,
            peak_r: 0.0,
            lpf_prev_l: 0.0,
            lpf_prev_r: 0.0,
        }));
        let mut sample_rate = 44_100u32;
        let mut stream_opt = None;

        let host = cpal::default_host();
        if let Some(device) = host.default_output_device() {
            if let Ok(config) = device.default_output_config() {
                sample_rate = config.sample_rate().0;
                let sr_f = sample_rate as f32;
                let channels = config.channels() as usize;
                let st_clone = Arc::clone(&state);

                if let Ok(stream) = device.build_output_stream(
                    &config.into(),
                    move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
                        // Non-blocking try_lock() so the real-time WASAPI thread NEVER stalls on UI contention!
                        let Some(mut st) = st_clone.try_lock() else {
                            for s in data.iter_mut() {
                                *s = 0.0;
                            }
                            return;
                        };
                        let frames = data.len() / channels.max(1);
                        let dt = frames as f32 / sr_f.max(1.0);
                        st.snapshots.update(dt);

                        let voice_active = st
                            .voices
                            .iter()
                            .any(|v| v.bus == AudioBus::Voice && (v.cursor_f as usize) < v.left.len());
                        let master_gain = st.rack.effective_bus_gain(AudioBus::Master, false, 1.0);

                        let mut bus_gains = [1.0_f32; 6];
                        for (idx, b) in AudioBus::ALL.iter().enumerate() {
                            let snap_m = st.snapshots.current.bus_multiplier(*b);
                            bus_gains[idx] = st.rack.effective_bus_gain(*b, voice_active, snap_m);
                        }

                        // Real-time 1-pole snapshot global low-pass (e.g. Underwater / PauseMenu)
                        let cutoff = st.snapshots.current.global_lowpass_hz.clamp(200.0, 18_000.0);
                        let use_lpf = cutoff < 16_500.0;
                        let rc = 1.0 / (TAU * cutoff);
                        let alpha = (1.0 / sr_f) / (rc + 1.0 / sr_f);

                        let mut block_peak_l = 0.0_f32;
                        let mut block_peak_r = 0.0_f32;
                        let mut prev_l = st.lpf_prev_l;
                        let mut prev_r = st.lpf_prev_r;

                        for frame in data.chunks_mut(channels.max(1)) {
                            let mut l = 0.0_f32;
                            let mut r = 0.0_f32;
                            for v in st.voices.iter_mut() {
                                let i0 = v.cursor_f as usize;
                                if i0 < v.left.len() {
                                    let i1 = (i0 + 1).min(v.left.len() - 1);
                                    let frac = v.cursor_f - i0 as f32;
                                    let sl = v.left[i0] * (1.0 - frac) + v.left[i1] * frac;
                                    let sr_s = v.right[i0] * (1.0 - frac) + v.right[i1] * frac;
                                    let bg = match v.bus {
                                        AudioBus::Master => bus_gains[0],
                                        AudioBus::Sfx => bus_gains[1],
                                        AudioBus::Music => bus_gains[2],
                                        AudioBus::Ambient => bus_gains[3],
                                        AudioBus::Ui => bus_gains[4],
                                        AudioBus::Voice => bus_gains[5],
                                    };
                                    l += sl * v.gain_l * bg;
                                    r += sr_s * v.gain_r * bg;
                                    v.cursor_f += v.pitch_rate;
                                }
                            }
                            if use_lpf {
                                prev_l += alpha * (l - prev_l);
                                prev_r += alpha * (r - prev_r);
                                l = prev_l;
                                r = prev_r;
                            }
                            l = st.rack.limit_sample(l * master_gain);
                            r = st.rack.limit_sample(r * master_gain);
                            block_peak_l = block_peak_l.max(l.abs());
                            block_peak_r = block_peak_r.max(r.abs());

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
                        st.voices.retain(|v| (v.cursor_f as usize) < v.left.len());
                        st.peak_l = (st.peak_l * 0.72).max(block_peak_l);
                        st.peak_r = (st.peak_r * 0.72).max(block_peak_r);
                    },
                    |_err| {},
                    None,
                ) {
                    if stream.play().is_ok() {
                        stream_opt = Some(stream);
                    }
                }
            }
        }

        Arc::new(Self {
            state,
            sample_rate,
            _stream: stream_opt,
        })
    }

    pub fn play_metasound(&self, graph: &MetaSoundGraph, gain_l: f32, gain_r: f32) {
        let pcm = graph.render_mono(self.sample_rate, &HashMap::new());
        self.push_voice(pcm.clone(), pcm, AudioBus::Sfx, gain_l, gain_r, 1.0);
    }

    pub fn play_surface_impact(&self, surface: PhysicalSurfaceType) {
        let patch = MetaSoundPatch::preset_surface_impact(surface);
        let _ = self.play_patch(&patch, &HashMap::new(), 0.9, 0.9);
    }

    /// Plays a material-specific impact with gain and pitch tied to normalized impact strength.
    pub fn play_surface_impact_scaled(&self, surface: PhysicalSurfaceType, intensity: f32) {
        let Some((gain, pitch)) = scaled_impact_mix(intensity) else { return; };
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

    /// Render and play a `MetaSoundPatch` with real-time pitch multiplier & active bus 3-Band EQ!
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

    /// Render and play a `MetaSoundPatch` with full 3D Spatialization (pan, distance attenuation, air absorption, wall occlusion & Doppler!).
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
        self.push_voice(
            buf.left.clone(),
            buf.right.clone(),
            bus,
            gain_l,
            gain_r,
            pitch_rate.clamp(0.25, 4.0),
        );
    }

    fn push_voice(
        &self,
        left: Vec<f32>,
        right: Vec<f32>,
        bus: AudioBus,
        gain_l: f32,
        gain_r: f32,
        pitch_rate: f32,
    ) {
        let mut st = self.state.lock();
        if st.voices.len() >= 32 {
            // Voice stealing: evict oldest voice so new sounds always play cleanly
            st.voices.remove(0);
        }
        st.voices.push(PlayingVoice {
            left,
            right,
            cursor_f: 0.0,
            pitch_rate,
            gain_l,
            gain_r,
            bus,
        });
    }

    pub fn stop_all(&self) {
        let mut st = self.state.lock();
        st.voices.clear();
        st.peak_l = 0.0;
        st.peak_r = 0.0;
    }

    pub fn active_voice_count(&self) -> usize {
        self.state.lock().voices.len()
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
        self.state.lock().rack.set_eq(bus, eq);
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
    use super::scaled_impact_mix;

    #[test]
    fn surface_impact_gain_and_pitch_follow_contact_strength() {
        assert!(scaled_impact_mix(0.0).is_none());
        assert!(scaled_impact_mix(f32::NAN).is_none());
        let light = scaled_impact_mix(0.2).unwrap();
        let heavy = scaled_impact_mix(0.9).unwrap();
        assert!(heavy.0 > light.0 && heavy.1 > light.1);
        assert!(heavy.0 <= 0.9 && heavy.1 <= 1.3);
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
