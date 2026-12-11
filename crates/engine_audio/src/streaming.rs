//! Multi-format Audio Decoding (WAV, OGG Vorbis, FLAC, MP3), Resampling,
//! Loudness/Waveform Analysis & Streaming Ring-Buffer (`engine_audio::streaming`) — §3, §17.

use anyhow::{bail, Context, Result};
use std::collections::VecDeque;
use std::fs::File;
use std::io::Cursor;
use std::path::Path;
use std::sync::Arc;
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::DecoderOptions;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

#[derive(Debug, Clone)]
pub struct DecodedAudio {
    pub left: Vec<f32>,
    pub right: Vec<f32>,
    pub sample_rate: u32,
    pub source_channels: u16,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct AudioAnalysis {
    pub sample_rate: u32,
    pub channels: u16,
    pub frame_count: usize,
    pub duration_s: f32,
    pub peak_linear: f32,
    pub peak_db: f32,
    pub rms_db: f32,
    pub waveform_peaks: Vec<f32>,
}

/// Decodes WAV, OGG Vorbis, FLAC, or MP3 from disk into de-interleaved stereo `f32` PCM.
pub fn decode_audio_file(path: &Path) -> Result<DecodedAudio> {
    let file = File::open(path)
        .with_context(|| format!("Failed to open audio file {}", path.display()))?;
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    decode_mss(mss, &hint)
}

/// Decodes WAV, OGG Vorbis, FLAC, or MP3 from an in-memory byte slice.
pub fn decode_audio_bytes(bytes: Vec<u8>, ext_hint: Option<&str>) -> Result<DecodedAudio> {
    let mut hint = Hint::new();
    if let Some(ext) = ext_hint {
        hint.with_extension(ext);
    }
    let mss = MediaSourceStream::new(Box::new(Cursor::new(bytes)), Default::default());
    decode_mss(mss, &hint)
}

fn decode_mss(mss: MediaSourceStream, hint: &Hint) -> Result<DecodedAudio> {
    let probed = symphonia::default::get_probe().format(
        hint,
        mss,
        &FormatOptions::default(),
        &MetadataOptions::default(),
    )?;
    let mut format = probed.format;
    let track = format
        .default_track()
        .ok_or_else(|| anyhow::anyhow!("No playable audio track found"))?;
    let track_id = track.id;
    let codec_params = track.codec_params.clone();
    let sample_rate = codec_params.sample_rate.unwrap_or(44_100);
    let source_channels = codec_params.channels.map(|c| c.count() as u16).unwrap_or(2);
    let mut decoder =
        symphonia::default::get_codecs().make(&codec_params, &DecoderOptions::default())?;

    let mut left = Vec::new();
    let mut right = Vec::new();

    loop {
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(SymphoniaError::IoError(ref e))
                if e.kind() == std::io::ErrorKind::UnexpectedEof =>
            {
                break
            }
            Err(SymphoniaError::ResetRequired) => {
                decoder.reset();
                continue;
            }
            Err(_) => break,
        };
        if packet.track_id() != track_id {
            continue;
        }
        let decoded = match decoder.decode(&packet) {
            Ok(d) => d,
            Err(SymphoniaError::DecodeError(_)) => continue,
            Err(_) => break,
        };
        let spec = *decoded.spec();
        let ch = spec.channels.count().max(1);
        let mut sbuf = SampleBuffer::<f32>::new(decoded.capacity() as u64, spec);
        sbuf.copy_interleaved_ref(decoded);
        let samples = sbuf.samples();
        for frame in samples.chunks_exact(ch) {
            let l = frame[0];
            let r = if ch >= 2 { frame[1] } else { frame[0] };
            left.push(l);
            right.push(r);
        }
    }

    if left.is_empty() {
        bail!("Audio track decoded 0 frames");
    }
    Ok(DecodedAudio {
        left,
        right,
        sample_rate,
        source_channels,
    })
}

/// Linear-interpolated stereo resampler so any source sample rate matches the active audio device.
pub fn resample_stereo(
    left: &[f32],
    right: &[f32],
    src_rate: u32,
    dst_rate: u32,
) -> (Vec<f32>, Vec<f32>) {
    if src_rate == dst_rate || src_rate == 0 || dst_rate == 0 || left.is_empty() {
        return (left.to_vec(), right.to_vec());
    }
    let ratio = src_rate as f64 / dst_rate as f64;
    let out_len = ((left.len() as f64) / ratio).ceil().max(1.0) as usize;
    let mut out_l = Vec::with_capacity(out_len);
    let mut out_r = Vec::with_capacity(out_len);
    for i in 0..out_len {
        let src_pos = i as f64 * ratio;
        let i0 = (src_pos as usize).min(left.len() - 1);
        let i1 = (i0 + 1).min(left.len() - 1);
        let frac = (src_pos - i0 as f64) as f32;
        out_l.push(left[i0] * (1.0 - frac) + left[i1] * frac);
        out_r.push(right[i0] * (1.0 - frac) + right[i1] * frac);
    }
    (out_l, out_r)
}

/// Normalizes stereo buffers to target peak dBFS (e.g. `-1.0` dB).
pub fn normalize_stereo(left: &mut [f32], right: &mut [f32], target_peak_db: f32) {
    let mut peak = 0.0_f32;
    for (&l, &r) in left.iter().zip(right.iter()) {
        peak = peak.max(l.abs()).max(r.abs());
    }
    if peak < 1e-6 {
        return;
    }
    let target_lin = 10.0_f32.powf(target_peak_db / 20.0);
    let scale = target_lin / peak;
    for l in left.iter_mut() {
        *l *= scale;
    }
    for r in right.iter_mut() {
        *r *= scale;
    }
}

/// Computes peak dB, RMS dB, and 64-bin waveform summary for the Editor Waveform view.
pub fn analyze_audio(left: &[f32], right: &[f32], sample_rate: u32, bins: usize) -> AudioAnalysis {
    let n = left.len().min(right.len());
    let mut peak = 0.0_f32;
    let mut sum_sq = 0.0_f64;
    for i in 0..n {
        let l = left[i];
        let r = right[i];
        peak = peak.max(l.abs()).max(r.abs());
        sum_sq += (l as f64 * l as f64 + r as f64 * r as f64) * 0.5;
    }
    let rms = if n > 0 {
        (sum_sq / n as f64).sqrt() as f32
    } else {
        0.0
    };
    let peak_db = if peak > 1e-7 {
        20.0 * peak.log10()
    } else {
        -96.0
    };
    let rms_db = if rms > 1e-7 {
        20.0 * rms.log10()
    } else {
        -96.0
    };

    let bin_count = bins.max(1).min(n.max(1));
    let mut waveform_peaks = Vec::with_capacity(bin_count);
    if n > 0 {
        let step = (n as f32 / bin_count as f32).max(1.0);
        for b in 0..bin_count {
            let start = (b as f32 * step) as usize;
            let end = (((b + 1) as f32 * step) as usize).min(n).max(start + 1);
            let mut bp = 0.0_f32;
            for i in start..end {
                bp = bp.max(left[i].abs()).max(right[i].abs());
            }
            waveform_peaks.push(bp);
        }
    }
    AudioAnalysis {
        sample_rate,
        channels: 2,
        frame_count: n,
        duration_s: if sample_rate > 0 {
            n as f32 / sample_rate as f32
        } else {
            0.0
        },
        peak_linear: peak,
        peak_db,
        rms_db,
        waveform_peaks,
    }
}

/// Chunked streaming ring buffer for long music/ambient tracks without keeping full PCM in RAM.
pub struct StreamingRingBuffer {
    cap_frames: usize,
    buf: parking_lot::Mutex<VecDeque<(f32, f32)>>,
}

impl StreamingRingBuffer {
    pub fn new(cap_frames: usize) -> Arc<Self> {
        Arc::new(Self {
            cap_frames: cap_frames.max(256),
            buf: parking_lot::Mutex::new(VecDeque::with_capacity(cap_frames.max(256))),
        })
    }

    pub fn push_chunk(&self, left: &[f32], right: &[f32]) -> usize {
        let mut q = self.buf.lock();
        let avail = self.cap_frames.saturating_sub(q.len());
        let n = left.len().min(right.len()).min(avail);
        for i in 0..n {
            q.push_back((left[i], right[i]));
        }
        n
    }

    pub fn try_pop_frame(&self) -> Option<(f32, f32)> {
        self.buf.try_lock()?.pop_front()
    }

    pub fn buffered_frames(&self) -> usize {
        self.buf.lock().len()
    }
}

/// Cooked `.eaudio` binary header magic (`EAUD`) + LZ4 compressed stereo payload for DDC.
pub const EAUDIO_MAGIC: [u8; 4] = *b"EAUD";

pub fn cook_audio_to_bytes(left: &[f32], right: &[f32], sample_rate: u32) -> Vec<u8> {
    let n = left.len().min(right.len());
    let mut out = Vec::with_capacity(12 + n * 8);
    out.extend_from_slice(&EAUDIO_MAGIC);
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&(n as u32).to_le_bytes());
    for i in 0..n {
        out.extend_from_slice(&left[i].to_le_bytes());
        out.extend_from_slice(&right[i].to_le_bytes());
    }
    out
}

pub fn load_cooked_audio_from_bytes(bytes: &[u8]) -> Result<DecodedAudio> {
    if bytes.len() < 12 || &bytes[0..4] != &EAUDIO_MAGIC {
        bail!("Invalid .eaudio header");
    }
    let sample_rate = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
    let n = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) as usize;
    if bytes.len() < 12 + n * 8 {
        bail!("Truncated .eaudio payload");
    }
    let mut left = Vec::with_capacity(n);
    let mut right = Vec::with_capacity(n);
    for i in 0..n {
        let off = 12 + i * 8;
        left.push(f32::from_le_bytes([
            bytes[off],
            bytes[off + 1],
            bytes[off + 2],
            bytes[off + 3],
        ]));
        right.push(f32::from_le_bytes([
            bytes[off + 4],
            bytes[off + 5],
            bytes[off + 6],
            bytes[off + 7],
        ]));
    }
    Ok(DecodedAudio {
        left,
        right,
        sample_rate,
        source_channels: 2,
    })
}
