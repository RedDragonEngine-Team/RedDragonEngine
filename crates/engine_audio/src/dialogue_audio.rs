//! Dialogue, Voice-Over, Auto-Ducking, Radio/Helmet Filter & Real-Time LipSync Visemes (§14).

use crate::metasound::dsp::{apply_biquad, BiquadMode};
use crate::metasound::{AudioBus, StereoBuffer};
use crate::LiveAudioMixer;
use serde::{Deserialize, Serialize};
use std::f32::consts::TAU;

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct VisemeWeights {
    pub a: f32,
    pub e: f32,
    pub i: f32,
    pub o: f32,
    pub u: f32,
    pub m_p_b: f32,
    pub f_v: f32,
    pub energy: f32,
}

/// Optional offline/local TTS adapter trait (never requires external network access).
pub trait OfflineTtsAdapter: Send + Sync {
    fn synthesize_speech(&self, text: &str, sample_rate: u32, pitch_hz: f32) -> StereoBuffer;
}

/// Pure-Rust formant-style offline speech cadence synthesizer (zero network dependency).
pub struct FormantOfflineTts;

impl OfflineTtsAdapter for FormantOfflineTts {
    fn synthesize_speech(&self, text: &str, sample_rate: u32, pitch_hz: f32) -> StereoBuffer {
        let dur_s = (text.len().max(4) as f32 * 0.055).clamp(0.3, 4.0);
        let frames = (sample_rate as f32 * dur_s) as usize;
        let sr = sample_rate as f32;
        let mut mono = Vec::with_capacity(frames);
        let f0 = pitch_hz.clamp(85.0, 320.0);
        for idx in 0..frames {
            let t = idx as f32 / sr;
            let syl = (t * 6.5 * TAU).sin().abs();
            let carrier = (t * f0 * TAU).sin() * 0.40
                + (t * f0 * 2.0 * TAU).sin() * 0.25
                + (t * 950.0 * TAU).sin() * 0.20
                + (t * 1550.0 * TAU).sin() * 0.15;
            mono.push((carrier * syl * 0.55).clamp(-0.9, 0.9));
        }
        StereoBuffer::from_mono(mono, sample_rate)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DialogueLine {
    pub speaker: String,
    pub text: String,
    pub subtitle_key: String,
    pub radio_filter: bool,
    pub priority: u8,
}

#[derive(Debug, Default)]
pub struct DialogueVoicePlayer {
    pub active_speaker: Option<String>,
    pub active_subtitle: Option<String>,
    pub current_visemes: VisemeWeights,
}

impl DialogueVoicePlayer {
    /// Extracts real-time viseme weights from a voice PCM window using energy + zero-crossing rate.
    pub fn extract_visemes(samples: &[f32]) -> VisemeWeights {
        if samples.is_empty() {
            return VisemeWeights::default();
        }
        let mut energy = 0.0_f32;
        let mut zcr = 0usize;
        for w in samples.windows(2) {
            energy += w[0] * w[0];
            if (w[0] >= 0.0) != (w[1] >= 0.0) {
                zcr += 1;
            }
        }
        let rms = (energy / samples.len() as f32).sqrt().clamp(0.0, 1.0);
        let zc_rate = zcr as f32 / samples.len() as f32;
        if rms < 0.02 {
            return VisemeWeights {
                m_p_b: 0.7,
                ..Default::default()
            };
        }
        VisemeWeights {
            a: (rms * (1.0 - zc_rate)).clamp(0.0, 1.0),
            e: (rms * 0.6).clamp(0.0, 1.0),
            i: (zc_rate * 2.5 * rms).clamp(0.0, 1.0),
            o: ((1.0 - zc_rate * 2.0).max(0.0) * rms).clamp(0.0, 1.0),
            u: ((0.5 - zc_rate).max(0.0) * rms).clamp(0.0, 1.0),
            m_p_b: (0.15 * (1.0 - rms)).clamp(0.0, 1.0),
            f_v: (zc_rate * 3.0).clamp(0.0, 1.0),
            energy: rms,
        }
    }

    pub fn play_line(
        &mut self,
        line: &DialogueLine,
        buf_opt: Option<StereoBuffer>,
        mixer: &LiveAudioMixer,
    ) {
        let mut buf = buf_opt.unwrap_or_else(|| {
            FormantOfflineTts.synthesize_speech(&line.text, mixer.sample_rate, 145.0)
        });
        if line.radio_filter {
            let sr = buf.sample_rate as f32;
            buf.left = apply_biquad(&buf.left, sr, BiquadMode::BandPass, 1450.0, 1.8);
            buf.right = apply_biquad(&buf.right, sr, BiquadMode::BandPass, 1450.0, 1.8);
        }
        self.active_speaker = Some(line.speaker.clone());
        self.active_subtitle = Some(line.text.clone());
        self.current_visemes = Self::extract_visemes(&buf.left);

        // AudioBus::Voice automatically triggers sidechain ducking on Music in SubmixBusRack
        mixer.push_voice_ex(
            buf.left,
            buf.right,
            AudioBus::Voice,
            0.92,
            0.92,
            1.0,
            line.priority.max(200),
            false,
            Some(format!("dialogue:{}", line.speaker)),
        );
    }
}
