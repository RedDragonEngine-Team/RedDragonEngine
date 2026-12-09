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
    /// Returns the FPS cap (`0` = Unlimited, no artificial cap).
    pub fn target_fps_cap(self, window_focused: bool) -> u32 {
        if !window_focused {
            return 15; // Energy-efficient background throttle (§57)
        }
        match self {
            Self::MaxPerformance => 0, // Truly Unlimited — never impose arbitrary 60/120/240 caps
            Self::Balanced => 120,
            Self::PowerSaving => 60,
            Self::BackgroundThrottled => 30,
        }
    }
}

/// Requested Vulkan swapchain presentation mode preference (Mandato 11 P1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum PresentModePreference {
    /// Automatically choose based on `vsync` and `low_latency`:
    /// - `vsync == true`  -> `FIFO` (or `FIFO_RELAXED` if low_latency)
    /// - `vsync == false` -> `IMMEDIATE` (or `MAILBOX` when `low_latency` is enabled) falling back gracefully.
    #[default]
    Auto,
    /// Strict V-Sync (always supported by Vulkan specification).
    Fifo,
    /// Adaptive V-Sync (late frames tear instead of stalling to next vblank).
    FifoRelaxed,
    /// Triple-buffered low-latency non-tearing present mode.
    Mailbox,
    /// Uncapped immediate presentation (lowest latency, may tear).
    Immediate,
}

impl PresentModePreference {
    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Fifo => "FIFO (V-Sync)",
            Self::FifoRelaxed => "FIFO Relaxed",
            Self::Mailbox => "Mailbox (Fast)",
            Self::Immediate => "Immediate (Uncapped)",
        }
    }
}

/// Shared presentation, V-Sync, frame-cap, low-latency and frames-in-flight configuration
/// used identically across Editor, PIE, Packager, Standalone Runtime and VulkanRenderer (Mandato 11 P1/P2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FramePacingConfig {
    /// When `false`, selects a non-blocking present mode (`IMMEDIATE`/`MAILBOX`) if supported by device/driver.
    #[serde(default)]
    pub vsync: bool,
    /// Explicit present mode override or `Auto`.
    #[serde(default)]
    pub present_mode: PresentModePreference,
    /// Custom FPS cap. `0` = Unlimited (no software limiter, no arbitrary 60/120/240 cap).
    #[serde(default)]
    pub fps_cap: u32,
    /// Low-latency pacing preference (favors `MAILBOX` / `IMMEDIATE` and lower queue depth).
    #[serde(default)]
    pub low_latency: bool,
    /// Throttle framerate when window is unfocused / minimized.
    #[serde(default = "default_true_pacing")]
    pub background_throttling: bool,
    /// FPS cap used when unfocused and `background_throttling` is enabled.
    #[serde(default = "default_bg_fps_cap")]
    pub background_fps_cap: u32,
    /// Number of concurrent GPU frames in flight (clamped to `1..=3`, default `2`).
    #[serde(default = "default_frames_in_flight")]
    pub frames_in_flight: u32,
}

fn default_true_pacing() -> bool {
    true
}

fn default_bg_fps_cap() -> u32 {
    15
}

fn default_frames_in_flight() -> u32 {
    2
}

impl Default for FramePacingConfig {
    fn default() -> Self {
        Self {
            vsync: false,
            present_mode: PresentModePreference::Auto,
            fps_cap: 0, // Unlimited by default
            low_latency: false,
            background_throttling: true,
            background_fps_cap: 15,
            frames_in_flight: 2,
        }
    }
}

impl FramePacingConfig {
    /// Clamps `frames_in_flight` to the valid Vulkan ring range `1..=3`.
    pub fn clamped_frames_in_flight(&self) -> usize {
        self.frames_in_flight.clamp(1, 3) as usize
    }

    /// Computes the active software FPS cap (`0` = Unlimited).
    pub fn effective_fps_cap(&self, window_focused: bool) -> u32 {
        if !window_focused && self.background_throttling && self.background_fps_cap > 0 {
            if self.fps_cap > 0 {
                self.fps_cap.min(self.background_fps_cap)
            } else {
                self.background_fps_cap
            }
        } else {
            self.fps_cap
        }
    }
}

/// Hybrid OS-sleep + precision spin-wait frame pacer returning the exact wait time in milliseconds.
/// When `effective_fps_cap == 0` (Unlimited), returns `0.0` immediately without sleeping.
pub fn pace_frame_limiter(frame_start: std::time::Instant, effective_fps_cap: u32) -> f64 {
    if effective_fps_cap == 0 {
        return 0.0;
    }
    let target = std::time::Duration::from_secs_f64(1.0 / effective_fps_cap as f64);
    let elapsed = frame_start.elapsed();
    if elapsed >= target {
        return 0.0;
    }
    let wait_start = std::time::Instant::now();
    // Coarse sleep leaving a 1.5ms margin to avoid Windows timer-resolution overshoot, then spin-wait.
    let spin_margin = std::time::Duration::from_micros(1500);
    if let Some(sleep_dur) = target.checked_sub(elapsed).and_then(|r| r.checked_sub(spin_margin)) {
        if !sleep_dur.is_zero() {
            std::thread::sleep(sleep_dur);
        }
    }
    while frame_start.elapsed() < target {
        std::hint::spin_loop();
    }
    wait_start.elapsed().as_secs_f64() * 1000.0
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
        assert_eq!(PowerMode::MaxPerformance.target_fps_cap(true), 0);

        let mut cfg = FramePacingConfig::default();
        assert_eq!(cfg.effective_fps_cap(true), 0); // Truly unlimited
        assert_eq!(cfg.effective_fps_cap(false), 15); // Background throttled
        cfg.background_throttling = false;
        assert_eq!(cfg.effective_fps_cap(false), 0);
        cfg.fps_cap = 144;
        assert_eq!(cfg.effective_fps_cap(true), 144);
        assert_eq!(cfg.clamped_frames_in_flight(), 2);
        cfg.frames_in_flight = 99;
        assert_eq!(cfg.clamped_frames_in_flight(), 3);
        assert_eq!(pace_frame_limiter(std::time::Instant::now(), 0), 0.0);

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
