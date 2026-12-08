//! Real-time CPU/GPU/Object Profiler with lock-free atomic counters & low-allocation scope table.
//!
//! Optimized for Mandate §7:
//! - Replaces 12 separate `RwLock` scalar fields with lock-free `AtomicU64` / `AtomicU32` / `AtomicUsize`
//! - Uses a compact reusable `Vec<ScopeAccum>` slot table so repeated `record_scope` calls within
//!   a frame perform zero heap `String` allocations and zero `HashMap` rehashing!

use parking_lot::{Mutex, RwLock};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Instant;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScopeSample {
    pub name: String,
    pub category: String,
    pub duration_ms: f64,
    pub calls: u32,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct FramePercentiles {
    pub sample_count: usize,
    pub cpu_avg_ms: f64,
    pub cpu_p50_ms: f64,
    pub cpu_p95_ms: f64,
    pub cpu_p99_ms: f64,
    pub cpu_max_ms: f64,
    pub gpu_avg_ms: f64,
    pub gpu_p95_ms: f64,
    pub gpu_p99_ms: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FrameMetrics {
    pub frame_index: u64,
    pub total_frame_ms: f64,
    #[serde(default)]
    pub gpu_frame_ms: f64,
    #[serde(default)]
    pub ui_gpu_ms: f64,
    pub fps: f64,
    pub draw_calls: u32,
    #[serde(default)]
    pub state_binds: u32,
    #[serde(default)]
    pub culled_entities: u32,
    pub triangles: u64,
    #[serde(default)]
    pub vram_allocated_mb: f64,
    #[serde(default)]
    pub vram_device_local_mb: f64,
    pub entity_count: usize,
    pub physics_bodies: usize,
    pub active_particles: usize,
    pub scopes: Vec<ScopeSample>,
    pub bottlenecks: Vec<String>,
}

struct ScopeAccum {
    name: String,
    category: String,
    duration_ms: f64,
    calls: u32,
}

struct ActiveFrameState {
    frame_start: Instant,
    /// Persistent slot table: entries keep their `String` capacity across frames (only `calls` is zeroed!).
    scopes: Vec<ScopeAccum>,
}

pub struct Profiler {
    frame_index: AtomicU64,
    active: Mutex<ActiveFrameState>,
    history: RwLock<VecDeque<FrameMetrics>>,
    max_history: usize,
    draw_calls: AtomicU32,
    state_binds: AtomicU32,
    culled_entities: AtomicU32,
    triangles: AtomicU64,
    gpu_frame_ms_bits: AtomicU64,
    ui_gpu_ms_bits: AtomicU64,
    vram_allocated_mb_bits: AtomicU64,
    vram_device_local_mb_bits: AtomicU64,
    entity_count: AtomicUsize,
    physics_bodies: AtomicUsize,
    active_particles: AtomicUsize,
}

impl Profiler {
    pub fn new(max_history: usize) -> Arc<Self> {
        Arc::new(Self {
            frame_index: AtomicU64::new(0),
            active: Mutex::new(ActiveFrameState {
                frame_start: Instant::now(),
                scopes: Vec::with_capacity(32),
            }),
            history: RwLock::new(VecDeque::with_capacity(max_history)),
            max_history,
            draw_calls: AtomicU32::new(0),
            state_binds: AtomicU32::new(0),
            culled_entities: AtomicU32::new(0),
            triangles: AtomicU64::new(0),
            gpu_frame_ms_bits: AtomicU64::new(0.0f64.to_bits()),
            ui_gpu_ms_bits: AtomicU64::new(0.0f64.to_bits()),
            vram_allocated_mb_bits: AtomicU64::new(0.0f64.to_bits()),
            vram_device_local_mb_bits: AtomicU64::new(0.0f64.to_bits()),
            entity_count: AtomicUsize::new(0),
            physics_bodies: AtomicUsize::new(0),
            active_particles: AtomicUsize::new(0),
        })
    }

    pub fn begin_frame(&self) {
        {
            let mut active = self.active.lock();
            active.frame_start = Instant::now();
            for s in &mut active.scopes {
                s.duration_ms = 0.0;
                s.calls = 0;
            }
        }
        self.draw_calls.store(0, Ordering::Relaxed);
        self.state_binds.store(0, Ordering::Relaxed);
        self.culled_entities.store(0, Ordering::Relaxed);
        self.triangles.store(0, Ordering::Relaxed);
    }

    /// Records a scope sample with zero `String` heap allocation once a scope name has been seen once!
    pub fn record_scope(&self, name: &str, category: &str, duration_ms: f64) {
        let mut active = self.active.lock();
        if let Some(slot) = active
            .scopes
            .iter_mut()
            .find(|s| s.name == name && s.category == category)
        {
            slot.duration_ms += duration_ms;
            slot.calls += 1;
            return;
        }
        active.scopes.push(ScopeAccum {
            name: name.to_string(),
            category: category.to_string(),
            duration_ms,
            calls: 1,
        });
    }

    pub fn scope(self: &Arc<Self>, name: impl Into<String>, category: impl Into<String>) -> ProfileGuard {
        ProfileGuard {
            profiler: Arc::clone(self),
            name: name.into(),
            category: category.into(),
            start: Instant::now(),
        }
    }

    pub fn set_render_stats(&self, draw_calls: u32, triangles: u64) {
        self.draw_calls.store(draw_calls, Ordering::Relaxed);
        self.triangles.store(triangles, Ordering::Relaxed);
    }

    pub fn set_render_batch_stats(
        &self,
        draw_calls: u32,
        triangles: u64,
        state_binds: u32,
        culled_entities: u32,
    ) {
        self.draw_calls.store(draw_calls, Ordering::Relaxed);
        self.triangles.store(triangles, Ordering::Relaxed);
        self.state_binds.store(state_binds, Ordering::Relaxed);
        self.culled_entities.store(culled_entities, Ordering::Relaxed);
    }

    pub fn set_gpu_stats(&self, gpu_frame_ms: f64, vram_allocated_bytes: u64, vram_device_local_bytes: u64) {
        self.gpu_frame_ms_bits
            .store(gpu_frame_ms.to_bits(), Ordering::Relaxed);
        self.vram_allocated_mb_bits.store(
            (vram_allocated_bytes as f64 / (1024.0 * 1024.0)).to_bits(),
            Ordering::Relaxed,
        );
        self.vram_device_local_mb_bits.store(
            (vram_device_local_bytes as f64 / (1024.0 * 1024.0)).to_bits(),
            Ordering::Relaxed,
        );
    }

    pub fn set_ui_gpu_ms(&self, ui_gpu_ms: f64) {
        self.ui_gpu_ms_bits
            .store(ui_gpu_ms.to_bits(), Ordering::Relaxed);
    }

    pub fn set_world_stats(&self, entity_count: usize, physics_bodies: usize, active_particles: usize) {
        self.entity_count.store(entity_count, Ordering::Relaxed);
        self.physics_bodies.store(physics_bodies, Ordering::Relaxed);
        self.active_particles.store(active_particles, Ordering::Relaxed);
    }

    pub fn end_frame(&self) -> FrameMetrics {
        let frame_index = self.frame_index.fetch_add(1, Ordering::Relaxed) + 1;
        let (total_ms, mut scopes) = {
            let active = self.active.lock();
            let elapsed = active.frame_start.elapsed().as_secs_f64() * 1000.0;
            let active_scopes: Vec<ScopeSample> = active
                .scopes
                .iter()
                .filter(|s| s.calls > 0)
                .map(|s| ScopeSample {
                    name: s.name.clone(),
                    category: s.category.clone(),
                    duration_ms: s.duration_ms,
                    calls: s.calls,
                })
                .collect();
            (elapsed, active_scopes)
        };

        scopes.sort_by(|a, b| {
            b.duration_ms
                .partial_cmp(&a.duration_ms)
                .unwrap_or(std::cmp::Ordering::Equal)
        });

        let mut bottlenecks = Vec::new();
        for s in &scopes {
            if s.duration_ms > 4.0 {
                bottlenecks.push(format!(
                    "{} [{}] took {:.2} ms ({} calls)",
                    s.name, s.category, s.duration_ms, s.calls
                ));
            }
        }
        let draw_calls = self.draw_calls.load(Ordering::Relaxed);
        if draw_calls > 2000 {
            bottlenecks.push(format!(
                "High draw call count: {} (consider instancing/batching)",
                draw_calls
            ));
        }

        let metrics = FrameMetrics {
            frame_index,
            total_frame_ms: total_ms,
            gpu_frame_ms: f64::from_bits(self.gpu_frame_ms_bits.load(Ordering::Relaxed)),
            ui_gpu_ms: f64::from_bits(self.ui_gpu_ms_bits.load(Ordering::Relaxed)),
            fps: if total_ms > 0.0001 { 1000.0 / total_ms } else { 0.0 },
            draw_calls,
            state_binds: self.state_binds.load(Ordering::Relaxed),
            culled_entities: self.culled_entities.load(Ordering::Relaxed),
            triangles: self.triangles.load(Ordering::Relaxed),
            vram_allocated_mb: f64::from_bits(self.vram_allocated_mb_bits.load(Ordering::Relaxed)),
            vram_device_local_mb: f64::from_bits(
                self.vram_device_local_mb_bits.load(Ordering::Relaxed),
            ),
            entity_count: self.entity_count.load(Ordering::Relaxed),
            physics_bodies: self.physics_bodies.load(Ordering::Relaxed),
            active_particles: self.active_particles.load(Ordering::Relaxed),
            scopes,
            bottlenecks,
        };

        let mut hist = self.history.write();
        if hist.len() >= self.max_history.max(1) {
            hist.pop_front();
        }
        hist.push_back(metrics.clone());
        metrics
    }

    pub fn latest(&self) -> Option<FrameMetrics> {
        self.history.read().back().cloned()
    }

    pub fn history(&self) -> Vec<FrameMetrics> {
        self.history.read().iter().cloned().collect()
    }

    /// Computes exact P50 / P95 / P99 / Avg / Max CPU and GPU frame time percentiles from history.
    pub fn percentiles(&self) -> FramePercentiles {
        let hist = self.history.read();
        if hist.is_empty() {
            return FramePercentiles::default();
        }
        let mut cpu: Vec<f64> = hist.iter().map(|m| m.total_frame_ms).collect();
        let mut gpu: Vec<f64> = hist.iter().map(|m| m.gpu_frame_ms).collect();
        cpu.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        gpu.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let pct = |sorted: &[f64], p: f64| -> f64 {
            let idx = (((sorted.len() - 1) as f64) * p).round() as usize;
            sorted[idx.min(sorted.len() - 1)]
        };
        let n = cpu.len() as f64;
        FramePercentiles {
            sample_count: cpu.len(),
            cpu_avg_ms: cpu.iter().sum::<f64>() / n,
            cpu_p50_ms: pct(&cpu, 0.50),
            cpu_p95_ms: pct(&cpu, 0.95),
            cpu_p99_ms: pct(&cpu, 0.99),
            cpu_max_ms: *cpu.last().unwrap_or(&0.0),
            gpu_avg_ms: gpu.iter().sum::<f64>() / n,
            gpu_p95_ms: pct(&gpu, 0.95),
            gpu_p99_ms: pct(&gpu, 0.99),
        }
    }
}

pub struct ProfileGuard {
    profiler: Arc<Profiler>,
    name: String,
    category: String,
    start: Instant,
}

impl Drop for ProfileGuard {
    fn drop(&mut self) {
        let ms = self.start.elapsed().as_secs_f64() * 1000.0;
        self.profiler.record_scope(&self.name, &self.category, ms);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profiler_percentiles_and_gpu_telemetry() {
        let p = Profiler::new(64);
        for i in 1..=20 {
            p.begin_frame();
            p.record_scope("physics.step", "Physics", 0.45);
            p.record_scope("physics.step", "Physics", 0.15);
            p.set_render_batch_stats(100, 50_000, 12, 35);
            p.set_gpu_stats(i as f64 * 0.5, 64 * 1024 * 1024, 48 * 1024 * 1024);
            let m = p.end_frame();
            assert_eq!(m.draw_calls, 100);
            assert_eq!(m.state_binds, 12);
            assert_eq!(m.culled_entities, 35);
            assert_eq!(m.scopes.len(), 1);
            assert_eq!(m.scopes[0].calls, 2);
            assert!((m.vram_allocated_mb - 64.0).abs() < 0.01);
        }
        let pct = p.percentiles();
        assert_eq!(pct.sample_count, 20);
        assert!(pct.gpu_p95_ms >= pct.gpu_avg_ms);
        assert!(pct.gpu_p99_ms >= pct.gpu_p95_ms);
        assert!(pct.cpu_p99_ms >= pct.cpu_p50_ms);
    }
}
