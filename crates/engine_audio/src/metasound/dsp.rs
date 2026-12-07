//! Pure-Rust DSP Kernels for the MetaSound Middleware.
//! Includes 2-pole Biquad filters (LowPass/HighPass/BandPass), Comb filter, AllPass diffuser,
//! Schroeder/Freeverb stereo reverb, and LFO-modulated Chorus.

use std::f32::consts::TAU;

#[derive(Clone, Copy)]
pub enum BiquadMode {
    LowPass,
    HighPass,
    BandPass,
}

pub fn apply_biquad(input: &[f32], sr: f32, mode: BiquadMode, freq_hz: f32, q: f32) -> Vec<f32> {
    let f0 = freq_hz.clamp(20.0, sr * 0.45);
    let q = q.clamp(0.1, 12.0);
    let w0 = TAU * f0 / sr;
    let cos_w0 = w0.cos();
    let alpha = w0.sin() / (2.0 * q);

    let (b0, b1, b2, a0, a1, a2) = match mode {
        BiquadMode::LowPass => (
            (1.0 - cos_w0) * 0.5,
            1.0 - cos_w0,
            (1.0 - cos_w0) * 0.5,
            1.0 + alpha,
            -2.0 * cos_w0,
            1.0 - alpha,
        ),
        BiquadMode::HighPass => (
            (1.0 + cos_w0) * 0.5,
            -(1.0 + cos_w0),
            (1.0 + cos_w0) * 0.5,
            1.0 + alpha,
            -2.0 * cos_w0,
            1.0 - alpha,
        ),
        BiquadMode::BandPass => (alpha, 0.0, -alpha, 1.0 + alpha, -2.0 * cos_w0, 1.0 - alpha),
    };

    let (b0, b1, b2, a1, a2) = (b0 / a0, b1 / a0, b2 / a0, a1 / a0, a2 / a0);
    let mut out = vec![0.0_f32; input.len()];
    let (mut x1, mut x2, mut y1, mut y2) = (0.0, 0.0, 0.0, 0.0);
    for (i, &x0) in input.iter().enumerate() {
        let y0 = b0 * x0 + b1 * x1 + b2 * x2 - a1 * y1 - a2 * y2;
        x2 = x1;
        x1 = x0;
        y2 = y1;
        y1 = y0;
        out[i] = y0;
    }
    out
}

pub fn apply_comb(input: &[f32], delay_samples: usize, feedback: f32, wet: f32) -> Vec<f32> {
    let d = delay_samples.max(1);
    let mut ring = vec![0.0_f32; d];
    let mut idx = 0usize;
    let mut out = vec![0.0_f32; input.len()];
    for (i, &x) in input.iter().enumerate() {
        let delayed = ring[idx];
        ring[idx] = x + delayed * feedback;
        idx = (idx + 1) % d;
        out[i] = x * (1.0 - wet) + delayed * wet;
    }
    out
}

pub fn apply_allpass(input: &[f32], delay_samples: usize, gain: f32) -> Vec<f32> {
    let d = delay_samples.max(1);
    let mut ring = vec![0.0_f32; d];
    let mut idx = 0usize;
    let mut out = vec![0.0_f32; input.len()];
    for (i, &x) in input.iter().enumerate() {
        let buf_out = ring[idx];
        let y = -x + buf_out;
        ring[idx] = x + buf_out * gain;
        idx = (idx + 1) % d;
        out[i] = y;
    }
    out
}

/// Classic Freeverb / Schroeder Reverb: 4 parallel damped comb filters + 2 series all-pass diffusers.
pub fn apply_schroeder_reverb(
    input: &[f32],
    sr: f32,
    room_size: f32,
    damping: f32,
    wet: f32,
    stereo_offset: usize,
) -> Vec<f32> {
    let scale = sr / 44_100.0;
    let fb = (0.55 + room_size.clamp(0.0, 1.0) * 0.36).clamp(0.5, 0.93);
    let damp = damping.clamp(0.05, 0.9);
    let w = wet.clamp(0.0, 1.0);
    let comb_lens = [
        ((1116.0 * scale) as usize + stereo_offset).max(8),
        ((1188.0 * scale) as usize + stereo_offset).max(8),
        ((1277.0 * scale) as usize + stereo_offset).max(8),
        ((1356.0 * scale) as usize + stereo_offset).max(8),
    ];

    let mut sum = vec![0.0_f32; input.len()];
    for &clen in &comb_lens {
        let mut ring = vec![0.0_f32; clen];
        let mut idx = 0usize;
        let mut lp = 0.0_f32;
        for (i, &x) in input.iter().enumerate() {
            let delayed = ring[idx];
            lp = delayed * (1.0 - damp) + lp * damp;
            ring[idx] = x + lp * fb;
            idx = (idx + 1) % clen;
            sum[i] += delayed * 0.25;
        }
    }
    let ap1 = apply_allpass(&sum, ((225.0 * scale) as usize + stereo_offset).max(4), 0.5);
    let ap2 = apply_allpass(&ap1, ((556.0 * scale) as usize + stereo_offset).max(4), 0.5);

    input
        .iter()
        .zip(ap2.iter())
        .map(|(&dry, &rev)| dry * (1.0 - w) + rev * w)
        .collect()
}

pub fn apply_chorus(
    input: &[f32],
    sr: f32,
    rate_hz: f32,
    depth_ms: f32,
    wet: f32,
    phase_offset: f32,
) -> Vec<f32> {
    let max_d = ((depth_ms * 0.002 + 0.025) * sr) as usize + 4;
    let mut ring = vec![0.0_f32; max_d.max(16)];
    let mut idx = 0usize;
    let base_d = 0.012 * sr;
    let depth_s = depth_ms * 0.001 * sr;
    let w = wet.clamp(0.0, 1.0);
    let mut out = vec![0.0_f32; input.len()];
    for (i, &x) in input.iter().enumerate() {
        ring[idx] = x;
        let lfo = (rate_hz * TAU * i as f32 / sr + phase_offset).sin();
        let d = (base_d + lfo * depth_s).clamp(1.0, (ring.len() - 2) as f32);
        let read_pos = (idx as f32 + ring.len() as f32 - d) % ring.len() as f32;
        let i0 = read_pos.floor() as usize;
        let i1 = (i0 + 1) % ring.len();
        let frac = read_pos - i0 as f32;
        let delayed = ring[i0] * (1.0 - frac) + ring[i1] * frac;
        idx = (idx + 1) % ring.len();
        out[i] = x * (1.0 - w) + delayed * w;
    }
    out
}
