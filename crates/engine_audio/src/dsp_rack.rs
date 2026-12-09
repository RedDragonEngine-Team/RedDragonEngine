//! Real-Time Zero-Allocation Audio DSP Rack (`engine_audio::dsp_rack`) — §4.
//!
//! All filters, compressors, reverb tanks, and delay lines pre-allocate their delay
//! buffers at mixer startup so the real-time audio callback performs zero heap allocations.

use std::f32::consts::TAU;

#[derive(Debug, Clone, Copy)]
pub struct RtBiquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1_l: f32,
    z2_l: f32,
    z1_r: f32,
    z2_r: f32,
}

impl Default for RtBiquad {
    fn default() -> Self {
        Self {
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
            z1_l: 0.0,
            z2_l: 0.0,
            z1_r: 0.0,
            z2_r: 0.0,
        }
    }
}

impl RtBiquad {
    pub fn set_low_shelf(&mut self, sr: f32, freq: f32, db: f32) {
        if db.abs() < 0.05 {
            self.b0 = 1.0;
            self.b1 = 0.0;
            self.b2 = 0.0;
            self.a1 = 0.0;
            self.a2 = 0.0;
            return;
        }
        let a = 10.0_f32.powf(db / 40.0);
        let w0 = TAU * (freq.clamp(20.0, sr * 0.45) / sr.max(1.0));
        let cos_w = w0.cos();
        let sin_w = w0.sin();
        let alpha = sin_w / 2.0 * 2.0_f32.sqrt();
        let two_sqrt_a_alpha = 2.0 * a.sqrt() * alpha;
        let a0 = (a + 1.0) + (a - 1.0) * cos_w + two_sqrt_a_alpha;
        self.b0 = (a * ((a + 1.0) - (a - 1.0) * cos_w + two_sqrt_a_alpha)) / a0;
        self.b1 = (2.0 * a * ((a - 1.0) - (a + 1.0) * cos_w)) / a0;
        self.b2 = (a * ((a + 1.0) - (a - 1.0) * cos_w - two_sqrt_a_alpha)) / a0;
        self.a1 = (-2.0 * ((a - 1.0) + (a + 1.0) * cos_w)) / a0;
        self.a2 = ((a + 1.0) + (a - 1.0) * cos_w - two_sqrt_a_alpha) / a0;
    }

    pub fn set_high_shelf(&mut self, sr: f32, freq: f32, db: f32) {
        if db.abs() < 0.05 {
            self.b0 = 1.0;
            self.b1 = 0.0;
            self.b2 = 0.0;
            self.a1 = 0.0;
            self.a2 = 0.0;
            return;
        }
        let a = 10.0_f32.powf(db / 40.0);
        let w0 = TAU * (freq.clamp(20.0, sr * 0.45) / sr.max(1.0));
        let cos_w = w0.cos();
        let sin_w = w0.sin();
        let alpha = sin_w / 2.0 * 2.0_f32.sqrt();
        let two_sqrt_a_alpha = 2.0 * a.sqrt() * alpha;
        let a0 = (a + 1.0) - (a - 1.0) * cos_w + two_sqrt_a_alpha;
        self.b0 = (a * ((a + 1.0) + (a - 1.0) * cos_w + two_sqrt_a_alpha)) / a0;
        self.b1 = (-2.0 * a * ((a - 1.0) + (a + 1.0) * cos_w)) / a0;
        self.b2 = (a * ((a + 1.0) + (a - 1.0) * cos_w - two_sqrt_a_alpha)) / a0;
        self.a1 = (2.0 * ((a - 1.0) - (a + 1.0) * cos_w)) / a0;
        self.a2 = ((a + 1.0) - (a - 1.0) * cos_w - two_sqrt_a_alpha) / a0;
    }

    #[inline(always)]
    pub fn process_stereo(&mut self, l: f32, r: f32) -> (f32, f32) {
        let yl = self.b0 * l + self.z1_l;
        self.z1_l = self.b1 * l - self.a1 * yl + self.z2_l;
        self.z2_l = self.b2 * l - self.a2 * yl;

        let yr = self.b0 * r + self.z1_r;
        self.z1_r = self.b1 * r - self.a1 * yr + self.z2_r;
        self.z2_r = self.b2 * r - self.a2 * yr;
        (yl, yr)
    }
}

/// Pre-allocated Schroeder / Freeverb stereo aux reverb tank (zero RT heap allocations).
pub struct RtReverbTank {
    comb_l: [Vec<f32>; 4],
    comb_r: [Vec<f32>; 4],
    comb_idx: [usize; 4],
    comb_lp_l: [f32; 4],
    comb_lp_r: [f32; 4],
    ap_l: [Vec<f32>; 2],
    ap_r: [Vec<f32>; 2],
    ap_idx: [usize; 2],
    pub feedback: f32,
    pub damping: f32,
    pub wet: f32,
}

impl RtReverbTank {
    pub fn new(sample_rate: u32) -> Self {
        let scale = (sample_rate as f32 / 44_100.0).max(0.5);
        let comb_lens = [1116, 1188, 1277, 1356];
        let ap_lens = [556, 441];
        Self {
            comb_l: comb_lens.map(|n| vec![0.0; ((n as f32 * scale) as usize).max(32)]),
            comb_r: comb_lens.map(|n| vec![0.0; (((n + 23) as f32 * scale) as usize).max(32)]),
            comb_idx: [0; 4],
            comb_lp_l: [0.0; 4],
            comb_lp_r: [0.0; 4],
            ap_l: ap_lens.map(|n| vec![0.0; ((n as f32 * scale) as usize).max(16)]),
            ap_r: ap_lens.map(|n| vec![0.0; (((n + 23) as f32 * scale) as usize).max(16)]),
            ap_idx: [0; 2],
            feedback: 0.78,
            damping: 0.35,
            wet: 0.25,
        }
    }

    #[inline]
    pub fn process_stereo(&mut self, in_l: f32, in_r: f32) -> (f32, f32) {
        let mut out_l = 0.0_f32;
        let mut out_r = 0.0_f32;
        let damp1 = self.damping;
        let damp2 = 1.0 - damp1;
        let fb = self.feedback.clamp(0.0, 0.96);

        for c in 0..4 {
            let idx = self.comb_idx[c];
            let dl = self.comb_l[c][idx];
            self.comb_lp_l[c] = dl * damp2 + self.comb_lp_l[c] * damp1;
            self.comb_l[c][idx] = in_l + self.comb_lp_l[c] * fb;
            out_l += dl;

            let r_len = self.comb_r[c].len();
            let dr = self.comb_r[c][idx % r_len];
            self.comb_lp_r[c] = dr * damp2 + self.comb_lp_r[c] * damp1;
            self.comb_r[c][idx % r_len] = in_r + self.comb_lp_r[c] * fb;
            out_r += dr;

            self.comb_idx[c] = (idx + 1) % self.comb_l[c].len();
        }
        out_l *= 0.25;
        out_r *= 0.25;

        for a in 0..2 {
            let idx = self.ap_idx[a];
            let buf_l = self.ap_l[a][idx];
            let next_l = -out_l + buf_l;
            self.ap_l[a][idx] = out_l + buf_l * 0.5;
            out_l = next_l;

            let r_len = self.ap_r[a].len();
            let buf_r = self.ap_r[a][idx % r_len];
            let next_r = -out_r + buf_r;
            self.ap_r[a][idx % r_len] = out_r + buf_r * 0.5;
            out_r = next_r;

            self.ap_idx[a] = (idx + 1) % self.ap_l[a].len();
        }
        (out_l * self.wet, out_r * self.wet)
    }
}

/// Pre-allocated stereo delay/echo line.
pub struct RtDelayLine {
    buf_l: Vec<f32>,
    buf_r: Vec<f32>,
    idx: usize,
    pub delay_samples: usize,
    pub feedback: f32,
    pub wet: f32,
}

impl RtDelayLine {
    pub fn new(sample_rate: u32, max_delay_s: f32) -> Self {
        let len = ((sample_rate as f32 * max_delay_s) as usize).max(256);
        Self {
            buf_l: vec![0.0; len],
            buf_r: vec![0.0; len],
            idx: 0,
            delay_samples: ((sample_rate as f32 * 0.28) as usize).min(len - 1),
            feedback: 0.35,
            wet: 0.15,
        }
    }

    #[inline]
    pub fn process_stereo(&mut self, in_l: f32, in_r: f32) -> (f32, f32) {
        let len = self.buf_l.len();
        let read_idx = (self.idx + len - self.delay_samples.min(len - 1)) % len;
        let dl = self.buf_l[read_idx];
        let dr = self.buf_r[read_idx];
        self.buf_l[self.idx] = in_l + dr * self.feedback.clamp(0.0, 0.9);
        self.buf_r[self.idx] = in_r + dl * self.feedback.clamp(0.0, 0.9);
        self.idx = (self.idx + 1) % len;
        (dl * self.wet, dr * self.wet)
    }
}

#[inline(always)]
pub fn soft_saturate(x: f32, drive: f32) -> f32 {
    if drive <= 1.001 {
        x
    } else {
        (x * drive).tanh() / drive.tanh().max(0.1)
    }
}
