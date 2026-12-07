//! Subsystem Memory Tracker, Bottleneck Classifier, Power Modes & Frame Pacing Analytics (`engine_core::perf_budget`).
//!
//! Covers §7, §52–§57, §68:
//! - Per-subsystem RAM & VRAM accounting with memory pressure levels (`Normal`, `Elevated`, `Critical`)
//! - Real-time `BottleneckKind` classification (`CpuBound`, `GpuBound`, `MemoryBound`, `IoBound`, `Balanced`)
//! - `PowerMode` (`MaxPerformance`, `Balanced`, `PowerSaving`, `BackgroundThrottled`)
//! - Exact `FramePacingReport` computing Median (P50), P95, P99, 1% Low & 0.1% Low FPS

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum MemorySubsystem {
    Geometry,
    Textures,
    Shaders,
    Audio,
    Vfx,
    Physics,
    Ui,
    Scripts,
    Streaming,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct SubsystemMemUsage {
    pub ram_bytes: u64,
    pub vram_bytes: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MemoryPressure {
    Normal,
    Elevated,
    Critical,
}

/// Centralized per-subsystem RAM & VRAM tracker with pressure detection (§7).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryBudgetTracker {
    pub ram_budget_bytes: u64,
    pub vram_budget_bytes: u64,
    pub subsystems: BTreeMap<MemorySubsystem, SubsystemMemUsage>,
}

impl Default for MemoryBudgetTracker {
    fn default() -> Self {
        Self {
            ram_budget_bytes: 4 * 1024 * 1024 * 1024,  // 4 GiB
            vram_budget_bytes: 4 * 1024 * 1024 * 1024, // 4 GiB
            subsystems: BTreeMap::new(),
        }
    }
}

impl MemoryBudgetTracker {
    pub fn record(&mut self, sub: MemorySubsystem, ram_bytes: u64, vram_bytes: u64) {
        self.subsystems.insert(sub, SubsystemMemUsage { ram_bytes, vram_bytes });
    }

    pub fn total_ram(&self) -> u64 {
        self.subsystems.values().map(|s| s.ram_bytes).sum()
    }

    pub fn total_vram(&self) -> u64 {
        self.subsystems.values().map(|s| s.vram_bytes).sum()
    }

    pub fn pressure(&self) -> MemoryPressure {
        let ram_ratio = self.total_ram() as f64 / self.ram_budget_bytes.max(1) as f64;
        let vram_ratio = self.total_vram() as f64 / self.vram_budget_bytes.max(1) as f64;
        let max_r = ram_ratio.max(vram_ratio);
        if max_r >= 0.92 {
            MemoryPressure::Critical
        } else if max_r >= 0.78 {
            MemoryPressure::Elevated
        } else {
            MemoryPressure::Normal
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BottleneckKind {
    Balanced,
    CpuBound,
    GpuBound,
    MemoryBound,
    IoBound,
}

/// Classifies the primary performance bottleneck without conflating parallel CPU/GPU time (§54–§55).
pub fn classify_bottleneck(
    cpu_ms: f32,
    gpu_ms: f32,
    io_wait_ms: f32,
    target_frame_ms: f32,
    mem_pressure: MemoryPressure,
) -> BottleneckKind {
    if mem_pressure == MemoryPressure::Critical {
        return BottleneckKind::MemoryBound;
    }
    if io_wait_ms > target_frame_ms * 0.35 {
        return BottleneckKind::IoBound;
    }
    let over_budget = cpu_ms > target_frame_ms || gpu_ms > target_frame_ms;
    if !over_budget {
        return BottleneckKind::Balanced;
    }
    if gpu_ms > cpu_ms * 1.15 {
        BottleneckKind::GpuBound
    } else if cpu_ms > gpu_ms * 1.15 {
        BottleneckKind::CpuBound
    } else {
        BottleneckKind::Balanced
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PowerMode {
    MaxPerformance,
    Balanced,
    PowerSaving,
    BackgroundThrottled,
}

impl PowerMode {
    pub fn target_fps_cap(self, window_focused: bool) -> u32 {
        if !window_focused {
            return 15; // Energy-efficient background throttle (§57)
        }
        match self {
            Self::MaxPerformance => 240,
            Self::Balanced => 120,
            Self::PowerSaving => 60,
            Self::BackgroundThrottled => 30,
        }
    }
}

/// Comprehensive frame pacing report including Median, P95, P99, 1% Low & 0.1% Low FPS (§56, §68).
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct FramePacingReport {
    pub sample_count: usize,
    pub avg_ms: f32,
    pub p50_ms: f32,
    pub p95_ms: f32,
    pub p99_ms: f32,
    pub one_percent_low_fps: f32,
    pub point_one_percent_low_fps: f32,
}

pub fn analyze_frame_pacing(frame_times_ms: &[f32]) -> FramePacingReport {
    if frame_times_ms.is_empty() {
        return FramePacingReport::default();
    }
    let mut sorted: Vec<f32> = frame_times_ms
        .iter()
        .copied()
        .filter(|v| v.is_finite() && *v > 0.0)
        .collect();
    if sorted.is_empty() {
        return FramePacingReport::default();
    }
    sorted.sort_by(|a, b| a.total_cmp(b));
    let n = sorted.len();
    let pct = |p: f32| -> f32 {
        let idx = (((n - 1) as f32) * p).round() as usize;
        sorted[idx.min(n - 1)]
    };
    let avg_ms = sorted.iter().sum::<f32>() / n as f32;
    let p50_ms = pct(0.50);
    let p95_ms = pct(0.95);
    let p99_ms = pct(0.99);
    let p999_ms = pct(0.999);
    FramePacingReport {
        sample_count: n,
        avg_ms,
        p50_ms,
        p95_ms,
        p99_ms,
        one_percent_low_fps: 1000.0 / p99_ms.max(0.01),
        point_one_percent_low_fps: 1000.0 / p999_ms.max(0.01),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_memory_pressure_bottleneck_and_frame_pacing_percentiles() {
        let mut mem = MemoryBudgetTracker {
            ram_budget_bytes: 1000,
            vram_budget_bytes: 1000,
            ..Default::default()
        };
        mem.record(MemorySubsystem::Textures, 300, 950);
        assert_eq!(mem.pressure(), MemoryPressure::Critical);
        assert_eq!(
            classify_bottleneck(12.0, 14.0, 1.0, 16.67, mem.pressure()),
            BottleneckKind::MemoryBound
        );
        assert_eq!(
            classify_bottleneck(8.0, 22.0, 0.5, 16.67, MemoryPressure::Normal),
            BottleneckKind::GpuBound
        );
        assert_eq!(
            classify_bottleneck(21.0, 9.0, 0.5, 16.67, MemoryPressure::Normal),
            BottleneckKind::CpuBound
        );
        assert_eq!(PowerMode::MaxPerformance.target_fps_cap(false), 15);

        let mut frames = vec![16.0f32; 98];
        frames.push(25.0);
        frames.push(33.33);
        let report = analyze_frame_pacing(&frames);
        assert_eq!(report.sample_count, 100);
        assert!((report.p50_ms - 16.0).abs() < 0.01);
        assert!(report.p99_ms >= 25.0);
        assert!(report.one_percent_low_fps <= 40.5);
    }
}
