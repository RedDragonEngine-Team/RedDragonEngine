//! Real-time CPU/GPU/Object Profiler with bottleneck detection.

use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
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

pub struct Profiler {
    frame_index: RwLock<u64>,
    frame_start: RwLock<Instant>,
    current_scopes: RwLock<HashMap<(String, String), (f64, u32)>>,
    history: RwLock<VecDeque<FrameMetrics>>,
    max_history: usize,
    draw_calls: RwLock<u32>,
    state_binds: RwLock<u32>,
    culled_entities: RwLock<u32>,
    triangles: RwLock<u64>,
    gpu_frame_ms: RwLock<f64>,
    ui_gpu_ms: RwLock<f64>,
    vram_allocated_mb: RwLock<f64>,
    vram_device_local_mb: RwLock<f64>,
    entity_count: RwLock<usize>,
    physics_bodies: RwLock<usize>,
    active_particles: RwLock<usize>,
}

impl Profiler {
    pub fn new(max_history: usize) -> Arc<Self> {
        Arc::new(Self {
            frame_index: RwLock::new(0),
            frame_start: RwLock::new(Instant::now()),
            current_scopes: RwLock::new(HashMap::new()),
            history: RwLock::new(VecDeque::with_capacity(max_history)),
            max_history,
            draw_calls: RwLock::new(0),
            state_binds: RwLock::new(0),
            culled_entities: RwLock::new(0),
            triangles: RwLock::new(0),
            gpu_frame_ms: RwLock::new(0.0),
            ui_gpu_ms: RwLock::new(0.0),
            vram_allocated_mb: RwLock::new(0.0),
            vram_device_local_mb: RwLock::new(0.0),
            entity_count: RwLock::new(0),
            physics_bodies: RwLock::new(0),
            active_particles: RwLock::new(0),
        })
    }

    pub fn begin_frame(&self) {
        *self.frame_start.write() = Instant::now();
        self.current_scopes.write().clear();
        *self.draw_calls.write() = 0;
        *self.state_binds.write() = 0;
        *self.culled_entities.write() = 0;
        *self.triangles.write() = 0;
    }

    pub fn record_scope(&self, name: &str, category: &str, duration_ms: f64) {
        let mut scopes = self.current_scopes.write();
        let entry = scopes
            .entry((name.to_string(), category.to_string()))
            .or_insert((0.0, 0));
        entry.0 += duration_ms;
        entry.1 += 1;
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
        *self.draw_calls.write() = draw_calls;
        *self.triangles.write() = triangles;
    }

    pub fn set_render_batch_stats(
        &self,
        draw_calls: u32,
        triangles: u64,
        state_binds: u32,
        culled_entities: u32,
    ) {
        *self.draw_calls.write() = draw_calls;
        *self.triangles.write() = triangles;
        *self.state_binds.write() = state_binds;
        *self.culled_entities.write() = culled_entities;
    }

    pub fn set_gpu_stats(&self, gpu_frame_ms: f64, vram_allocated_bytes: u64, vram_device_local_bytes: u64) {
        *self.gpu_frame_ms.write() = gpu_frame_ms;
        *self.vram_allocated_mb.write() = vram_allocated_bytes as f64 / (1024.0 * 1024.0);
        *self.vram_device_local_mb.write() = vram_device_local_bytes as f64 / (1024.0 * 1024.0);
    }

    pub fn set_ui_gpu_ms(&self, ui_gpu_ms: f64) {
        *self.ui_gpu_ms.write() = ui_gpu_ms;
    }

    pub fn set_world_stats(&self, entity_count: usize, physics_bodies: usize, active_particles: usize) {
        *self.entity_count.write() = entity_count;
        *self.physics_bodies.write() = physics_bodies;
        *self.active_particles.write() = active_particles;
    }

    pub fn end_frame(&self) -> FrameMetrics {
        let total_ms = self.frame_start.read().elapsed().as_secs_f64() * 1000.0;
        let mut idx = self.frame_index.write();
        *idx += 1;
        let frame_index = *idx;

        let mut scopes: Vec<ScopeSample> = self
            .current_scopes
            .read()
            .iter()
            .map(|((name, cat), (ms, calls))| ScopeSample {
                name: name.clone(),
                category: cat.clone(),
                duration_ms: *ms,
                calls: *calls,
            })
            .collect();
        scopes.sort_by(|a, b| b.duration_ms.partial_cmp(&a.duration_ms).unwrap_or(std::cmp::Ordering::Equal));

        let mut bottlenecks = Vec::new();
        for s in &scopes {
            if s.duration_ms > 4.0 {
                bottlenecks.push(format!(
                    "{} [{}] took {:.2} ms ({} calls)",
                    s.name, s.category, s.duration_ms, s.calls
                ));
            }
        }
        let draw_calls = *self.draw_calls.read();
        if draw_calls > 2000 {
            bottlenecks.push(format!("High draw call count: {} (consider instancing/batching)", draw_calls));
        }

        let metrics = FrameMetrics {
            frame_index,
            total_frame_ms: total_ms,
            gpu_frame_ms: *self.gpu_frame_ms.read(),
            ui_gpu_ms: *self.ui_gpu_ms.read(),
            fps: if total_ms > 0.0001 { 1000.0 / total_ms } else { 0.0 },
            draw_calls,
            state_binds: *self.state_binds.read(),
            culled_entities: *self.culled_entities.read(),
            triangles: *self.triangles.read(),
            vram_allocated_mb: *self.vram_allocated_mb.read(),
            vram_device_local_mb: *self.vram_device_local_mb.read(),
            entity_count: *self.entity_count.read(),
            physics_bodies: *self.physics_bodies.read(),
            active_particles: *self.active_particles.read(),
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
            p.set_render_batch_stats(100, 50_000, 12, 35);
            p.set_gpu_stats(i as f64 * 0.5, 64 * 1024 * 1024, 48 * 1024 * 1024);
            let m = p.end_frame();
            assert_eq!(m.draw_calls, 100);
            assert_eq!(m.state_binds, 12);
            assert_eq!(m.culled_entities, 35);
            assert!((m.vram_allocated_mb - 64.0).abs() < 0.01);
        }
        let pct = p.percentiles();
        assert_eq!(pct.sample_count, 20);
        assert!(pct.gpu_p95_ms >= pct.gpu_avg_ms);
        assert!(pct.gpu_p99_ms >= pct.gpu_p95_ms);
        assert!(pct.cpu_p99_ms >= pct.cpu_p50_ms);
    }
}
