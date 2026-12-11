//! Repeatable Release-Mode Audio Engine Benchmark (`engine-cli bench-audio`) — Mandate §21, §24.
//!
//! Benchmarks:
//! 1. Zero-Allocation Real-Time Audio Block Mixing (64 active voices + 3-Band EQ + Aux Reverb + Delay + Snapshot LPF)
//! 2. 1,000-Emitter Spatial & Acoustic LOD Cached Evaluation (cold vs warm budget cache)
//! 3. `.eaudio` Cook/Decode Roundtrip, Resampling (48kHz -> 44.1kHz) & 64-Bin Waveform Analysis

use anyhow::{ensure, Result};
use engine_audio::acoustics::{
    AcousticBudgetCache, AcousticEnvironmentPreset, AcousticRoom, AcousticWorld,
};
use engine_audio::metasound::{AudioBus, MetaSoundPatch, StereoBuffer};
use engine_audio::streaming::{
    analyze_audio, cook_audio_to_bytes, load_cooked_audio_from_bytes, resample_stereo,
};
use engine_audio::LiveAudioMixer;
use engine_core::surface_material::SurfaceKind;
use glam::Vec3;
use serde_json::{json, Value};
use std::path::Path;
use std::time::Instant;

fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let idx = ((sorted.len() - 1) as f64 * p).round() as usize;
    sorted[idx.min(sorted.len() - 1)]
}

fn measure_mixer(mixer: &LiveAudioMixer) -> Result<Value> {
    const WARMUP: usize = 20;
    const SAMPLES: usize = 200;
    for _ in 0..WARMUP {
        let _ = mixer.render_offline_block(512);
    }
    let mut block_us = Vec::with_capacity(SAMPLES);
    for _ in 0..SAMPLES {
        let t0 = Instant::now();
        let out = mixer.render_offline_block(512);
        ensure!(out.len() == 1024);
        std::hint::black_box(out);
        block_us.push(t0.elapsed().as_secs_f64() * 1_000_000.0);
    }
    block_us.sort_by(f64::total_cmp);
    let avg = block_us.iter().sum::<f64>() / SAMPLES as f64;
    let stddev = (block_us
        .iter()
        .map(|sample| (sample - avg).powi(2))
        .sum::<f64>()
        / SAMPLES as f64)
        .sqrt();
    let budget = 512.0 * 1_000_000.0 / mixer.sample_rate as f64;
    Ok(json!({
        "sample_rate_hz": mixer.sample_rate,
        "warmup_blocks": WARMUP,
        "measured_blocks": SAMPLES,
        "rt_budget_us": budget,
        "avg_block_us": avg,
        "median_block_us": percentile(&block_us, 0.5),
        "stddev_block_us": stddev,
        "p95_block_us": percentile(&block_us, 0.95),
        "p99_block_us": percentile(&block_us, 0.99),
        "cpu_load_pct": avg * 100.0 / budget,
        "active_voices": mixer.active_voice_count(),
        "virtual_voices": mixer.virtual_voice_count(),
    }))
}

pub fn run_audio_benchmarks(out_path: Option<&Path>) -> Result<Value> {
    let t_total = Instant::now();

    // 1. RT Block Mixing Benchmark (64 active + 32 virtualized voices, 512-frame blocks)
    let mixer = LiveAudioMixer::start_headless();
    let idle_mixer = measure_mixer(&mixer)?;
    let buf = StereoBuffer::from_mono(vec![0.15; 44_100], 44_100);
    for i in 0..96 {
        mixer.push_voice_ex(
            buf.left.clone(),
            buf.right.clone(),
            if i % 4 == 0 {
                AudioBus::Music
            } else {
                AudioBus::Sfx
            },
            0.4,
            0.4,
            1.0,
            (i % 200) as u8,
            true,
            None,
        );
    }
    let loaded_mixer = measure_mixer(&mixer)?;

    // 2. 1,000-Emitter Acoustic LOD Cache Benchmark
    let mut acoustic = AcousticWorld::default();
    acoustic.rooms.push(AcousticRoom {
        id: 1,
        name: "MainHall".into(),
        min: Vec3::splat(-30.0),
        max: Vec3::splat(30.0),
        preset: AcousticEnvironmentPreset::Gallery,
        wall_material: SurfaceKind::Concrete,
    });
    let mut cache = AcousticBudgetCache::default();
    let t_cold = Instant::now();
    for i in 0..1_000u64 {
        let pos = Vec3::new(
            (i % 50) as f32 * 1.5 - 25.0,
            1.5,
            (i / 50) as f32 * 2.0 - 15.0,
        );
        let _ = acoustic.evaluate_propagation_cached(
            i,
            pos,
            Vec3::ZERO,
            Vec3::ZERO,
            Vec3::X,
            Vec3::ZERO,
            60.0,
            false,
            0,
            &mut cache,
        );
    }
    let acoustic_1k_cold_us = t_cold.elapsed().as_secs_f64() * 1_000_000.0;

    let t_warm = Instant::now();
    for i in 0..1_000u64 {
        let pos = Vec3::new(
            (i % 50) as f32 * 1.5 - 25.0,
            1.5,
            (i / 50) as f32 * 2.0 - 15.0,
        );
        let _ = acoustic.evaluate_propagation_cached(
            i,
            pos,
            Vec3::ZERO,
            Vec3::ZERO,
            Vec3::X,
            Vec3::ZERO,
            60.0,
            false,
            2,
            &mut cache,
        );
    }
    let acoustic_1k_warm_us = t_warm.elapsed().as_secs_f64() * 1_000_000.0;

    // 3. Preset Render + .eaudio Cook + Resample + Waveform Analysis
    let t_cook = Instant::now();
    let patch = MetaSoundPatch::preset_explosion();
    let rendered = patch.render_stereo(48_000, &Default::default());
    let (res_l, res_r) = resample_stereo(&rendered.left, &rendered.right, 48_000, 44_100);
    let cooked = cook_audio_to_bytes(&res_l, &res_r, 44_100);
    let decoded = load_cooked_audio_from_bytes(&cooked)?;
    let analysis = analyze_audio(&decoded.left, &decoded.right, decoded.sample_rate, 64);
    let cook_resample_analyze_ms = t_cook.elapsed().as_secs_f64() * 1000.0;
    ensure!(analysis.waveform_peaks.len() == 64);

    let report = json!({
        "build_profile": if cfg!(debug_assertions) { "debug" } else { "release" },
        "rt_mixer_512_frames": loaded_mixer,
        "idle_mixer_512_frames": idle_mixer,
        "acoustic_lod_1k_emitters": {
            "cold_us": acoustic_1k_cold_us,
            "warm_cached_us": acoustic_1k_warm_us,
            "speedup": acoustic_1k_cold_us / acoustic_1k_warm_us.max(1.0),
        },
        "streaming_and_cooking": {
            "eaudio_bytes": cooked.len(),
            "cook_resample_analyze_ms": cook_resample_analyze_ms,
            "peak_db": analysis.peak_db,
            "rms_db": analysis.rms_db,
        },
        "total_benchmark_ms": t_total.elapsed().as_secs_f64() * 1000.0,
    });

    if let Some(p) = out_path {
        if let Some(parent) = p.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        std::fs::write(p, serde_json::to_string_pretty(&report)?)?;
    }
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(report)
}
