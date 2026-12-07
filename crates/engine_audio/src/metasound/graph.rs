//! `MetaSoundPatch`: Directed Acyclic Graph (DAG) Compiler & Stereo PCM Renderer.

use super::dsp::{apply_biquad, apply_chorus, apply_comb, apply_schroeder_reverb, BiquadMode};
use super::nodes::{AudioBus, DspNode, DspNodeKind, MetaSoundParam, SoundLink, SoundNodeId, StereoBuffer};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};
use std::f32::consts::{PI, TAU};
use uuid::Uuid;

/// Complete UE5-style Modular MetaSound Patch (serializable to JSON).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MetaSoundPatch {
    pub name: String,
    pub description: String,
    pub bus: AudioBus,
    pub duration_s: f32,
    pub spatial_3d: bool,
    pub max_distance: f32,
    pub nodes: HashMap<SoundNodeId, DspNode>,
    pub links: Vec<SoundLink>,
    pub params: Vec<MetaSoundParam>,
}

impl MetaSoundPatch {
    pub fn new(name: impl Into<String>, bus: AudioBus, duration_s: f32) -> Self {
        Self {
            name: name.into(),
            description: "Custom Modular MetaSound Patch".into(),
            bus,
            duration_s,
            spatial_3d: true,
            max_distance: 35.0,
            nodes: HashMap::new(),
            links: Vec::new(),
            params: Vec::new(),
        }
    }

    pub fn add_node(&mut self, title: impl Into<String>, pos: [f32; 2], kind: DspNodeKind) -> SoundNodeId {
        let id = Uuid::new_v4();
        self.nodes.insert(
            id,
            DspNode {
                id,
                title: title.into(),
                position: pos,
                kind,
            },
        );
        id
    }

    pub fn connect(&mut self, from_node: SoundNodeId, from_pin: &str, to_node: SoundNodeId, to_pin: &str) {
        if from_node == to_node {
            return;
        }
        self.links.retain(|l| !(l.to_node == to_node && l.to_pin == to_pin));
        self.links.push(SoundLink {
            from_node,
            from_pin: from_pin.into(),
            to_node,
            to_pin: to_pin.into(),
        });
    }

    pub fn remove_node(&mut self, id: SoundNodeId) {
        self.nodes.remove(&id);
        self.links.retain(|l| l.from_node != id && l.to_node != id);
    }

    pub fn set_param(&mut self, name: &str, val: f32) {
        if let Some(p) = self.params.iter_mut().find(|p| p.name == name) {
            p.value = val.clamp(p.min, p.max);
        }
    }

    /// Topological sort of the DAG (Kahn's algorithm) so upstream nodes always render before downstream nodes.
    pub fn compile_order(&self) -> Vec<SoundNodeId> {
        let mut in_deg: HashMap<SoundNodeId, usize> = self.nodes.keys().map(|&id| (id, 0)).collect();
        let mut adj: HashMap<SoundNodeId, Vec<SoundNodeId>> = HashMap::new();
        for l in &self.links {
            if self.nodes.contains_key(&l.from_node) && self.nodes.contains_key(&l.to_node) {
                adj.entry(l.from_node).or_default().push(l.to_node);
                *in_deg.entry(l.to_node).or_insert(0) += 1;
            }
        }
        let mut q: VecDeque<SoundNodeId> = in_deg
            .iter()
            .filter(|(_, &deg)| deg == 0)
            .map(|(&id, _)| id)
            .collect();
        let mut order = Vec::with_capacity(self.nodes.len());
        let mut visited = HashSet::new();
        while let Some(u) = q.pop_front() {
            if !visited.insert(u) {
                continue;
            }
            order.push(u);
            if let Some(neighbors) = adj.get(&u) {
                for &v in neighbors {
                    if let Some(d) = in_deg.get_mut(&v) {
                        *d = d.saturating_sub(1);
                        if *d == 0 {
                            q.push_back(v);
                        }
                    }
                }
            }
        }
        for &id in self.nodes.keys() {
            if !visited.contains(&id) {
                order.push(id);
            }
        }
        order
    }

    fn incoming_audio(
        &self,
        node_id: SoundNodeId,
        pin: &str,
        total: usize,
        audio_out: &HashMap<SoundNodeId, (Vec<f32>, Vec<f32>)>,
    ) -> (Vec<f32>, Vec<f32>) {
        for l in &self.links {
            if l.to_node == node_id && l.to_pin == pin {
                if let Some(buf) = audio_out.get(&l.from_node) {
                    return buf.clone();
                }
            }
        }
        (vec![0.0; total], vec![0.0; total])
    }

    fn incoming_float(
        &self,
        node_id: SoundNodeId,
        pin: &str,
        float_out: &HashMap<SoundNodeId, Vec<f32>>,
    ) -> Option<Vec<f32>> {
        for l in &self.links {
            if l.to_node == node_id && l.to_pin == pin {
                if let Some(buf) = float_out.get(&l.from_node) {
                    return Some(buf.clone());
                }
            }
        }
        None
    }

    /// Render the entire MetaSound DAG to a stereo PCM buffer at `sample_rate`.
    pub fn render_stereo(&self, sample_rate: u32, samples_lib: &HashMap<String, Vec<f32>>) -> StereoBuffer {
        let total = ((self.duration_s.clamp(0.05, 12.0)) * sample_rate as f32) as usize;
        let sr = sample_rate as f32;
        let mut audio_out: HashMap<SoundNodeId, (Vec<f32>, Vec<f32>)> = HashMap::new();
        let mut float_out: HashMap<SoundNodeId, Vec<f32>> = HashMap::new();
        let mut final_output: Option<(Vec<f32>, Vec<f32>)> = None;

        for nid in self.compile_order() {
            let Some(node) = self.nodes.get(&nid) else { continue };
            match &node.kind {
                DspNodeKind::ParamInput { param_name } => {
                    let val = self.params.iter().find(|p| p.name == *param_name).map(|p| p.value).unwrap_or(1.0);
                    float_out.insert(nid, vec![val; total]);
                }
                DspNodeKind::Lfo { rate_hz, depth, center } => {
                    let out: Vec<f32> = (0..total).map(|i| *center + (*rate_hz * TAU * i as f32 / sr).sin() * *depth).collect();
                    float_out.insert(nid, out);
                }
                DspNodeKind::SineOsc { freq_hz, gain } => {
                    let f_mod = self.incoming_float(nid, "freq", &float_out);
                    let mut out = vec![0.0; total];
                    let mut phase = 0.0_f32;
                    for (i, s) in out.iter_mut().enumerate() {
                        let f = f_mod.as_ref().map(|m| m[i].max(1.0)).unwrap_or(*freq_hz);
                        phase = (phase + f * TAU / sr) % TAU;
                        *s = phase.sin() * *gain;
                    }
                    audio_out.insert(nid, (out.clone(), out));
                }
                DspNodeKind::SawOsc { freq_hz, gain } => {
                    let f_mod = self.incoming_float(nid, "freq", &float_out);
                    let mut out = vec![0.0; total];
                    let mut phase = 0.0_f32;
                    for (i, s) in out.iter_mut().enumerate() {
                        let f = f_mod.as_ref().map(|m| m[i].max(1.0)).unwrap_or(*freq_hz);
                        phase = (phase + f / sr) % 1.0;
                        *s = (phase * 2.0 - 1.0) * *gain;
                    }
                    audio_out.insert(nid, (out.clone(), out));
                }
                DspNodeKind::SquareOsc { freq_hz, duty, gain } => {
                    let f_mod = self.incoming_float(nid, "freq", &float_out);
                    let d = duty.clamp(0.05, 0.95);
                    let mut out = vec![0.0; total];
                    let mut phase = 0.0_f32;
                    for (i, s) in out.iter_mut().enumerate() {
                        let f = f_mod.as_ref().map(|m| m[i].max(1.0)).unwrap_or(*freq_hz);
                        phase = (phase + f / sr) % 1.0;
                        *s = if phase < d { *gain } else { -*gain };
                    }
                    audio_out.insert(nid, (out.clone(), out));
                }
                DspNodeKind::TriangleOsc { freq_hz, gain } => {
                    let f_mod = self.incoming_float(nid, "freq", &float_out);
                    let mut out = vec![0.0; total];
                    let mut phase = 0.0_f32;
                    for (i, s) in out.iter_mut().enumerate() {
                        let f = f_mod.as_ref().map(|m| m[i].max(1.0)).unwrap_or(*freq_hz);
                        phase = (phase + f / sr) % 1.0;
                        *s = (1.0 - 4.0 * (phase - 0.5).abs()) * *gain;
                    }
                    audio_out.insert(nid, (out.clone(), out));
                }
                DspNodeKind::SuperSaw { freq_hz, detune_cents, voices, gain } => {
                    let f_mod = self.incoming_float(nid, "freq", &float_out);
                    let n = (*voices).clamp(2, 7) as usize;
                    let (mut out_l, mut out_r) = (vec![0.0; total], vec![0.0; total]);
                    let mut phases = vec![0.0_f32; n];
                    let norm = *gain / (n as f32).sqrt();
                    for i in 0..total {
                        let base_f = f_mod.as_ref().map(|m| m[i].max(1.0)).unwrap_or(*freq_hz);
                        let (mut sl, mut sr_acc) = (0.0, 0.0);
                        for (v, ph) in phases.iter_mut().enumerate() {
                            let frac = (v as f32 / (n - 1).max(1) as f32) * 2.0 - 1.0;
                            let ratio = 2.0_f32.powf((frac * detune_cents) / 1200.0);
                            *ph = (*ph + (base_f * ratio) / sr) % 1.0;
                            let sample = (*ph * 2.0 - 1.0) * norm;
                            let pan = frac * 0.7;
                            sl += sample * (1.0 - pan) * 0.5;
                            sr_acc += sample * (1.0 + pan) * 0.5;
                        }
                        out_l[i] = sl;
                        out_r[i] = sr_acc;
                    }
                    audio_out.insert(nid, (out_l, out_r));
                }
                DspNodeKind::WhiteNoise { gain, seed } => {
                    let mut state = (*seed).max(1);
                    let mut out = vec![0.0; total];
                    for s in out.iter_mut() {
                        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
                        *s = ((state as f32 / u32::MAX as f32) * 2.0 - 1.0) * *gain;
                    }
                    audio_out.insert(nid, (out.clone(), out));
                }
                DspNodeKind::PinkNoise { gain, seed } => {
                    let mut state = (*seed).max(1);
                    let mut b = [0.0_f32; 7];
                    let mut out = vec![0.0; total];
                    for s in out.iter_mut() {
                        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
                        let w = (state as f32 / u32::MAX as f32) * 2.0 - 1.0;
                        b[0] = 0.99886 * b[0] + w * 0.0555179;
                        b[1] = 0.99332 * b[1] + w * 0.0750759;
                        b[2] = 0.96900 * b[2] + w * 0.153_852;
                        b[3] = 0.86650 * b[3] + w * 0.3104856;
                        b[4] = 0.55000 * b[4] + w * 0.5329522;
                        b[5] = -0.7616 * b[5] - w * 0.0168980;
                        let pink = (b[0] + b[1] + b[2] + b[3] + b[4] + b[5] + b[6] + w * 0.5362) * 0.11;
                        b[6] = w * 0.115926;
                        *s = pink * *gain;
                    }
                    audio_out.insert(nid, (out.clone(), out));
                }
                DspNodeKind::FmSynth { carrier_hz, mod_hz, mod_index, gain } => {
                    let f_mod = self.incoming_float(nid, "freq", &float_out);
                    let idx_mod = self.incoming_float(nid, "index", &float_out);
                    let mut out = vec![0.0; total];
                    let (mut c_ph, mut m_ph) = (0.0_f32, 0.0_f32);
                    for (i, s) in out.iter_mut().enumerate() {
                        let cf = f_mod.as_ref().map(|m| m[i].max(1.0)).unwrap_or(*carrier_hz);
                        let idx = idx_mod.as_ref().map(|m| m[i]).unwrap_or(*mod_index);
                        m_ph = (m_ph + *mod_hz * TAU / sr) % TAU;
                        c_ph = (c_ph + cf * TAU / sr) % TAU;
                        *s = (c_ph + idx * m_ph.sin()).sin() * *gain;
                    }
                    audio_out.insert(nid, (out.clone(), out));
                }
                DspNodeKind::WavePlayer { sample_name, pitch_ratio, looping, gain } => {
                    let mut out = vec![0.0; total];
                    if let Some(src) = samples_lib.get(sample_name) {
                        if !src.is_empty() {
                            let step = pitch_ratio.max(0.05);
                            for (i, s) in out.iter_mut().enumerate() {
                                let pos = i as f32 * step;
                                let idx = if *looping { (pos as usize) % src.len() } else { pos as usize };
                                if idx < src.len() {
                                    *s = src[idx] * *gain;
                                }
                            }
                        }
                    }
                    audio_out.insert(nid, (out.clone(), out));
                }
                DspNodeKind::PitchEnvelope { start_hz, end_hz, decay_s, gain } => {
                    let mut out = vec![0.0; total];
                    let mut phase = 0.0_f32;
                    let dec = decay_s.max(0.005);
                    for (i, s) in out.iter_mut().enumerate() {
                        let env = (-(i as f32 / sr) / dec).exp();
                        let freq = *end_hz + (*start_hz - *end_hz) * env;
                        phase = (phase + freq * TAU / sr) % TAU;
                        *s = phase.sin() * *gain;
                    }
                    audio_out.insert(nid, (out.clone(), out));
                }
                DspNodeKind::AdsrEnvelope { attack_s, decay_s, sustain, release_s } => {
                    let (mut l, mut r) = self.incoming_audio(nid, "in", total, &audio_out);
                    let dur = self.duration_s.max(0.01);
                    for i in 0..total {
                        let t = i as f32 / sr;
                        let env = if t < *attack_s && *attack_s > 0.0 {
                            t / attack_s
                        } else if t < attack_s + decay_s && *decay_s > 0.0 {
                            1.0 + (*sustain - 1.0) * ((t - attack_s) / decay_s)
                        } else if t > dur - release_s && *release_s > 0.0 {
                            *sustain * ((dur - t).max(0.0) / release_s)
                        } else {
                            *sustain
                        }
                        .clamp(0.0, 1.0);
                        l[i] *= env;
                        r[i] *= env;
                    }
                    audio_out.insert(nid, (l, r));
                }
                DspNodeKind::BiquadLowPass { cutoff_hz, q } => {
                    let (l, r) = self.incoming_audio(nid, "in", total, &audio_out);
                    let c = self.incoming_float(nid, "cutoff", &float_out).and_then(|v| v.first().copied()).unwrap_or(*cutoff_hz);
                    audio_out.insert(nid, (apply_biquad(&l, sr, BiquadMode::LowPass, c, *q), apply_biquad(&r, sr, BiquadMode::LowPass, c, *q)));
                }
                DspNodeKind::BiquadHighPass { cutoff_hz, q } => {
                    let (l, r) = self.incoming_audio(nid, "in", total, &audio_out);
                    let c = self.incoming_float(nid, "cutoff", &float_out).and_then(|v| v.first().copied()).unwrap_or(*cutoff_hz);
                    audio_out.insert(nid, (apply_biquad(&l, sr, BiquadMode::HighPass, c, *q), apply_biquad(&r, sr, BiquadMode::HighPass, c, *q)));
                }
                DspNodeKind::BiquadBandPass { center_hz, q } => {
                    let (l, r) = self.incoming_audio(nid, "in", total, &audio_out);
                    let c = self.incoming_float(nid, "cutoff", &float_out).and_then(|v| v.first().copied()).unwrap_or(*center_hz);
                    audio_out.insert(nid, (apply_biquad(&l, sr, BiquadMode::BandPass, c, *q), apply_biquad(&r, sr, BiquadMode::BandPass, c, *q)));
                }
                DspNodeKind::CombFilter { delay_ms, feedback, wet } => {
                    let (l, r) = self.incoming_audio(nid, "in", total, &audio_out);
                    let d = ((delay_ms * 0.001 * sr) as usize).clamp(1, (sr as usize).min(total.max(2)));
                    audio_out.insert(nid, (apply_comb(&l, d, feedback.clamp(-0.95, 0.95), *wet), apply_comb(&r, d, feedback.clamp(-0.95, 0.95), *wet)));
                }
                DspNodeKind::StereoDelay { delay_l_ms, delay_r_ms, feedback, wet } => {
                    let (l, r) = self.incoming_audio(nid, "in", total, &audio_out);
                    let dl = ((delay_l_ms * 0.001 * sr) as usize).clamp(1, sample_rate as usize * 2);
                    let dr = ((delay_r_ms * 0.001 * sr) as usize).clamp(1, sample_rate as usize * 2);
                    let (fb, w) = (feedback.clamp(0.0, 0.92), wet.clamp(0.0, 1.0));
                    audio_out.insert(nid, (apply_comb(&l, dl, fb, w), apply_comb(&r, dr, fb, w)));
                }
                DspNodeKind::SchroederReverb { room_size, damping, wet } => {
                    let (l, r) = self.incoming_audio(nid, "in", total, &audio_out);
                    audio_out.insert(nid, (apply_schroeder_reverb(&l, sr, *room_size, *damping, *wet, 0), apply_schroeder_reverb(&r, sr, *room_size, *damping, *wet, 23)));
                }
                DspNodeKind::Chorus { rate_hz, depth_ms, wet } => {
                    let (l, r) = self.incoming_audio(nid, "in", total, &audio_out);
                    audio_out.insert(nid, (apply_chorus(&l, sr, *rate_hz, *depth_ms, *wet, 0.0), apply_chorus(&r, sr, *rate_hz, *depth_ms, *wet, PI * 0.5)));
                }
                DspNodeKind::SoftClipper { drive, mix } => {
                    let (mut l, mut r) = self.incoming_audio(nid, "in", total, &audio_out);
                    let (d, m) = (drive.clamp(0.5, 25.0), mix.clamp(0.0, 1.0));
                    for i in 0..total {
                        l[i] = l[i] * (1.0 - m) + (l[i] * d).tanh() * m;
                        r[i] = r[i] * (1.0 - m) + (r[i] * d).tanh() * m;
                    }
                    audio_out.insert(nid, (l, r));
                }
                DspNodeKind::BitCrusher { bits, downsample } => {
                    let (mut l, mut r) = self.incoming_audio(nid, "in", total, &audio_out);
                    let steps = (1u32 << (*bits).clamp(2, 16)) as f32;
                    let ds = (*downsample).max(1) as usize;
                    let (mut hl, mut hr) = (0.0, 0.0);
                    for i in 0..total {
                        if i % ds == 0 {
                            hl = (l[i] * steps).round() / steps;
                            hr = (r[i] * steps).round() / steps;
                        }
                        l[i] = hl;
                        r[i] = hr;
                    }
                    audio_out.insert(nid, (l, r));
                }
                DspNodeKind::Compressor { threshold_db, ratio, makeup_db } => {
                    let (mut l, mut r) = self.incoming_audio(nid, "in", total, &audio_out);
                    let thresh = 10.0_f32.powf(threshold_db / 20.0);
                    let makeup = 10.0_f32.powf(makeup_db / 20.0);
                    let rat = ratio.max(1.0);
                    let mut env = 0.0_f32;
                    for i in 0..total {
                        let level = l[i].abs().max(r[i].abs());
                        env = if level > env { env * 0.9 + level * 0.1 } else { env * 0.998 + level * 0.002 };
                        let gain = if env > thresh { (thresh + (env - thresh) / rat) / env.max(1e-6) } else { 1.0 };
                        l[i] = (l[i] * gain * makeup).clamp(-1.0, 1.0);
                        r[i] = (r[i] * gain * makeup).clamp(-1.0, 1.0);
                    }
                    audio_out.insert(nid, (l, r));
                }
                DspNodeKind::RingModulator { freq_hz, mix } => {
                    let (mut l, mut r) = self.incoming_audio(nid, "in", total, &audio_out);
                    let m = mix.clamp(0.0, 1.0);
                    for i in 0..total {
                        let mod_s = (*freq_hz * TAU * i as f32 / sr).sin();
                        l[i] = l[i] * (1.0 - m) + (l[i] * mod_s) * m;
                        r[i] = r[i] * (1.0 - m) + (r[i] * mod_s) * m;
                    }
                    audio_out.insert(nid, (l, r));
                }
                DspNodeKind::AudioMixer { gain_a, gain_b, gain_c, gain_d } => {
                    let a = self.incoming_audio(nid, "in_a", total, &audio_out);
                    let b = self.incoming_audio(nid, "in_b", total, &audio_out);
                    let c = self.incoming_audio(nid, "in_c", total, &audio_out);
                    let d = self.incoming_audio(nid, "in_d", total, &audio_out);
                    let (mut ol, mut or) = (vec![0.0; total], vec![0.0; total]);
                    for i in 0..total {
                        ol[i] = a.0[i] * gain_a + b.0[i] * gain_b + c.0[i] * gain_c + d.0[i] * gain_d;
                        or[i] = a.1[i] * gain_a + b.1[i] * gain_b + c.1[i] * gain_c + d.1[i] * gain_d;
                    }
                    audio_out.insert(nid, (ol, or));
                }
                DspNodeKind::StereoPanner { pan } => {
                    let (mut l, mut r) = self.incoming_audio(nid, "in", total, &audio_out);
                    let p = pan.clamp(-1.0, 1.0);
                    let (gl, gr) = (((1.0 - p) * 0.5).sqrt(), ((1.0 + p) * 0.5).sqrt());
                    for i in 0..total {
                        let mono = 0.5 * (l[i] + r[i]);
                        l[i] = mono * gl;
                        r[i] = mono * gr;
                    }
                    audio_out.insert(nid, (l, r));
                }
                DspNodeKind::Gain { gain } => {
                    let (mut l, mut r) = self.incoming_audio(nid, "in", total, &audio_out);
                    let g_mod = self.incoming_float(nid, "gain", &float_out);
                    for i in 0..total {
                        let g = g_mod.as_ref().map(|m| m[i]).unwrap_or(*gain);
                        l[i] *= g;
                        r[i] *= g;
                    }
                    audio_out.insert(nid, (l, r));
                }
                DspNodeKind::AudioOutput { master_gain } => {
                    let (mut l, mut r) = self.incoming_audio(nid, "in", total, &audio_out);
                    for i in 0..total {
                        l[i] = (l[i] * *master_gain).clamp(-1.0, 1.0);
                        r[i] = (r[i] * *master_gain).clamp(-1.0, 1.0);
                    }
                    final_output = Some((l, r));
                }
            }
        }

        let (left, right) = final_output.unwrap_or_else(|| (vec![0.0; total], vec![0.0; total]));
        let mut buf = StereoBuffer { left, right, sample_rate, peak_l: 0.0, peak_r: 0.0 };
        buf.update_peaks();
        buf
    }
}
