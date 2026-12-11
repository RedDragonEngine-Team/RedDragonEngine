//! Centralized VFX Budget Manager, 5-Tier Dynamic LOD (`Ultra`..`Minimal` + `Culled`),
//! Integrated VFX Profiler & Optimization Advisor (`engine_render::niagara::budget`, §20, §21, §22, §24).

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum VfxPriority {
    Cosmetic = 0,
    Far = 1,
    Ambient = 2,
    Near = 3,
    Player = 4,
    GameplayCritical = 5,
}

impl VfxPriority {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Cosmetic => "Cosmetic",
            Self::Far => "Far",
            Self::Ambient => "Ambient",
            Self::Near => "Near",
            Self::Player => "Player",
            Self::GameplayCritical => "Gameplay Critical",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OffscreenPolicy {
    Pause,
    ReducedUpdate,
    Continue,
    KillOnInactivity,
}

/// 5 configurable quality levels (`Ultra`, `High`, `Medium`, `Low`, `Minimal`) plus `Culled` (§20).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum VfxLodTier {
    Ultra = 0,   // 100% particles + dynamic lights + volumetric wisps + collisions + distortion
    High = 1,    // 85% particles + dynamic lights + collisions
    Medium = 2,  // 55% particles + 30Hz sim + simplified secondary emitters
    Low = 3,     // 25% particles + 20Hz sim + no dynamic lights/distortion
    Minimal = 4, // 10% core readable silhouette only (no secondary emitters)
    Culled = 5,  // 0% spawned/rendered beyond cull range or offscreen policy
}

impl VfxLodTier {
    pub const ALL_VISIBLE: [Self; 5] = [
        Self::Ultra,
        Self::High,
        Self::Medium,
        Self::Low,
        Self::Minimal,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Ultra => "Ultra",
            Self::High => "High",
            Self::Medium => "Medium",
            Self::Low => "Low",
            Self::Minimal => "Minimal",
            Self::Culled => "Culled",
        }
    }

    pub const fn spawn_rate_multiplier(self) -> f32 {
        match self {
            Self::Ultra => 1.00,
            Self::High => 0.85,
            Self::Medium => 0.55,
            Self::Low => 0.25,
            Self::Minimal => 0.10,
            Self::Culled => 0.00,
        }
    }

    /// Adaptive simulation step divider (`1` = full 60+ Hz, `2` = half rate, `3` = third rate).
    pub const fn sim_substep_divider(self) -> u32 {
        match self {
            Self::Ultra | Self::High => 1,
            Self::Medium => 2,
            Self::Low | Self::Minimal => 3,
            Self::Culled => 8,
        }
    }

    pub const fn allows_dynamic_lights(self) -> bool {
        matches!(self, Self::Ultra | Self::High)
    }

    pub const fn allows_secondary_emitters(self) -> bool {
        matches!(self, Self::Ultra | Self::High | Self::Medium)
    }

    pub const fn allows_collisions(self) -> bool {
        !matches!(self, Self::Minimal | Self::Culled)
    }

    pub const fn allows_distortion(self) -> bool {
        matches!(self, Self::Ultra | Self::High)
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct VfxLodPolicy {
    pub high_dist_m: f32,
    pub medium_dist_m: f32,
    pub low_dist_m: f32,
    pub minimal_dist_m: f32,
    pub cull_dist_m: f32,
}

impl Default for VfxLodPolicy {
    fn default() -> Self {
        Self {
            high_dist_m: 15.0,
            medium_dist_m: 38.0,
            low_dist_m: 75.0,
            minimal_dist_m: 110.0,
            cull_dist_m: 145.0,
        }
    }
}

impl VfxLodPolicy {
    /// Selects VFX LOD with `±15%` hysteresis to prevent abrupt popping when camera oscillates (§20).
    pub fn select(&self, dist_m: f32, current: VfxLodTier, priority: VfxPriority) -> VfxLodTier {
        self.select_full(dist_m, 1.0, true, 0.0, current, priority)
    }

    /// Multi-factor dynamic LOD considering distance, screen-space projected size, visibility,
    /// gameplay importance, and current frame-time load pressure (§20).
    pub fn select_full(
        &self,
        dist_m: f32,
        screen_coverage_frac: f32,
        in_frustum: bool,
        frame_budget_pressure_01: f32,
        current: VfxLodTier,
        priority: VfxPriority,
    ) -> VfxLodTier {
        if priority == VfxPriority::GameplayCritical {
            return if frame_budget_pressure_01 > 0.95 && dist_m > self.medium_dist_m {
                VfxLodTier::High
            } else {
                VfxLodTier::Ultra
            };
        }
        if !in_frustum && priority <= VfxPriority::Ambient && dist_m > self.high_dist_m {
            return VfxLodTier::Minimal;
        }
        // Pressure shrinks effective thresholds gently for decorative effects under heavy load
        let pressure_scale = if priority >= VfxPriority::Player {
            1.0
        } else {
            (1.0 - frame_budget_pressure_01.clamp(0.0, 0.85) * 0.45).max(0.4)
        };
        let thresholds = [
            0.0,
            self.high_dist_m * pressure_scale,
            self.medium_dist_m * pressure_scale,
            self.low_dist_m * pressure_scale,
            self.minimal_dist_m * pressure_scale,
            self.cull_dist_m * pressure_scale,
        ];
        let mut idx = (current as usize).min(5);
        while idx < 5 && dist_m > thresholds[idx + 1] * 1.15 {
            idx += 1;
        }
        while idx > 0 && dist_m < thresholds[idx] * 0.85 {
            idx -= 1;
        }
        // Tiny screen-space footprint (< 0.8% screen height) clamps non-player effects to Low/Minimal
        if screen_coverage_frac < 0.008 && priority < VfxPriority::Player && idx < 3 {
            idx = 3;
        }
        match idx {
            0 => VfxLodTier::Ultra,
            1 => VfxLodTier::High,
            2 => VfxLodTier::Medium,
            3 => VfxLodTier::Low,
            4 => VfxLodTier::Minimal,
            _ => VfxLodTier::Culled,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActiveEffectSlot {
    pub id: u64,
    pub name: String,
    pub category: String,
    pub priority: VfxPriority,
    pub particle_count: usize,
    pub emitter_count: usize,
    pub dynamic_lights: usize,
    pub volumetric: bool,
    pub sim_time_ms: f32,
    pub render_time_ms: f32,
    pub overdraw_estimate: f32,
    pub lod_tier: VfxLodTier,
}

impl ActiveEffectSlot {
    pub fn simple(
        id: u64,
        name: impl Into<String>,
        priority: VfxPriority,
        particle_count: usize,
        dynamic_lights: usize,
    ) -> Self {
        Self {
            id,
            name: name.into(),
            category: "General".into(),
            priority,
            particle_count,
            emitter_count: 1,
            dynamic_lights,
            volumetric: false,
            sim_time_ms: 0.0,
            render_time_ms: 0.0,
            overdraw_estimate: 1.0,
            lod_tier: VfxLodTier::High,
        }
    }
}

/// Diagnostic visualization overlay modes for the integrated VFX Profiler (§22).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VfxDiagnosticView {
    None,
    ParticleDensity,
    OverdrawHeatmap,
    CollisionDebug,
    VelocityVectors,
    BoundingVolumes,
    LodVisualization,
    GpuMemoryAndTiming,
}

impl VfxDiagnosticView {
    pub const ALL: [Self; 8] = [
        Self::None,
        Self::ParticleDensity,
        Self::OverdrawHeatmap,
        Self::CollisionDebug,
        Self::VelocityVectors,
        Self::BoundingVolumes,
        Self::LodVisualization,
        Self::GpuMemoryAndTiming,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::None => "Lit Normal",
            Self::ParticleDensity => "Particle Density",
            Self::OverdrawHeatmap => "Overdraw Heatmap",
            Self::CollisionDebug => "Collision Contacts",
            Self::VelocityVectors => "Velocity Vectors",
            Self::BoundingVolumes => "Fixed AABB Bounds",
            Self::LodVisualization => "LOD Tier Colors",
            Self::GpuMemoryAndTiming => "GPU Timing & VRAM",
        }
    }
}

/// Real-time telemetry snapshot produced each frame by `VfxBudgetManager` for the Profiler UI (§21, §22).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct VfxTelemetrySnapshot {
    pub active_particles: usize,
    pub active_emitters: usize,
    pub active_effects: usize,
    pub draw_calls: u32,
    pub cpu_sim_ms: f32,
    pub gpu_render_ms: f32,
    pub ram_bytes: usize,
    pub vram_bytes: usize,
    pub cpu_to_gpu_upload_bytes: usize,
    pub overdraw_factor: f32,
    pub collisions_resolved: usize,
    pub dynamic_lights_active: usize,
    pub volumetric_sims_active: usize,
    pub shader_cache_hits: u64,
    pub shader_cache_misses: u64,
    pub budget_pressure_01: f32,
    pub degraded_effects_count: usize,
}

/// Concrete actionable recommendation emitted by the automated VFX Optimization Advisor (§5, §22).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VfxOptimizationAdvice {
    pub system_name: String,
    pub severity: &'static str, // "Info" | "Warning" | "Critical"
    pub issue: String,
    pub suggestion: String,
    pub estimated_gpu_saving_pct: f32,
}

/// Centralized priority-aware VFX Budget Coordinator (§21).
/// Enforces global, per-category, and per-effect budgets and progressively degrades cosmetic
/// effects under load so a single misconfigured emitter can NEVER stall the GPU or editor!
#[derive(Debug, Clone)]
pub struct VfxBudgetManager {
    pub max_particles: usize,
    pub max_per_effect_particles: usize,
    pub max_emitters: usize,
    pub max_draw_calls: u32,
    pub max_dynamic_lights: usize,
    pub max_volumetric_sims: usize,
    pub max_collisions_per_frame: usize,
    pub target_cpu_budget_ms: f32,
    pub target_gpu_budget_ms: f32,
    pub max_vram_bytes: usize,
    pub category_particle_caps: BTreeMap<String, usize>,
    pub slots: Vec<ActiveEffectSlot>,
    pub telemetry: VfxTelemetrySnapshot,
    pub diagnostic_view: VfxDiagnosticView,
}

impl Default for VfxBudgetManager {
    fn default() -> Self {
        let mut caps = BTreeMap::new();
        caps.insert("Environmental".into(), 120_000);
        caps.insert("SmokeAtmosphere".into(), 80_000);
        caps.insert("FireCombustion".into(), 90_000);
        caps.insert("AnimeEnergy".into(), 150_000);
        caps.insert("ImpactsDestruction".into(), 90_000);
        Self {
            max_particles: 300_000,
            max_per_effect_particles: 100_000,
            max_emitters: 192,
            max_draw_calls: 16,
            max_dynamic_lights: 12,
            max_volumetric_sims: 6,
            max_collisions_per_frame: 4_096,
            target_cpu_budget_ms: 1.5,
            target_gpu_budget_ms: 1.8, // 1–2 ms ordinary gameplay VFX budget (§25)
            max_vram_bytes: 64 * 1024 * 1024,
            category_particle_caps: caps,
            slots: Vec::new(),
            telemetry: VfxTelemetrySnapshot::default(),
            diagnostic_view: VfxDiagnosticView::None,
        }
    }
}

impl VfxBudgetManager {
    pub fn total_particles(&self) -> usize {
        self.slots.iter().map(|s| s.particle_count).sum()
    }

    pub fn total_lights(&self) -> usize {
        self.slots.iter().map(|s| s.dynamic_lights).sum()
    }

    pub fn category_particles(&self, category: &str) -> usize {
        self.slots
            .iter()
            .filter(|s| s.category == category)
            .map(|s| s.particle_count)
            .sum()
    }

    /// Computes `[0.0 .. 1.0]` load pressure across particle count, CPU ms, GPU ms & VRAM.
    pub fn compute_pressure(&self) -> f32 {
        let p_part = self.total_particles() as f32 / self.max_particles.max(1) as f32;
        let p_cpu = self.telemetry.cpu_sim_ms / self.target_cpu_budget_ms.max(0.1);
        let p_gpu = self.telemetry.gpu_render_ms / self.target_gpu_budget_ms.max(0.1);
        let p_vram = self.telemetry.vram_bytes as f32 / self.max_vram_bytes.max(1) as f32;
        p_part.max(p_cpu).max(p_gpu).max(p_vram).clamp(0.0, 1.5)
    }

    /// Attempts to admit `slot`, clamping single-effect particle floods (§24) and evicting lower-priority
    /// cosmetic effects if needed. Returns evicted IDs or `None` if rejected.
    pub fn admit(&mut self, mut slot: ActiveEffectSlot) -> Option<Vec<u64>> {
        slot.particle_count = slot.particle_count.min(self.max_per_effect_particles);
        let cat_cap = self
            .category_particle_caps
            .get(&slot.category)
            .copied()
            .unwrap_or(self.max_particles);

        let mut evicted = Vec::new();
        while self.slots.len() >= self.max_emitters
            || self.total_particles() + slot.particle_count > self.max_particles
            || self.category_particles(&slot.category) + slot.particle_count > cat_cap
        {
            let victim_idx = self
                .slots
                .iter()
                .enumerate()
                .filter(|(_, s)| s.priority < slot.priority)
                .min_by_key(|(_, s)| (s.priority, std::cmp::Reverse(s.particle_count)))
                .map(|(i, _)| i);
            let idx = victim_idx?;
            evicted.push(self.slots.swap_remove(idx).id);
        }
        if self.total_lights() + slot.dynamic_lights > self.max_dynamic_lights
            && slot.priority < VfxPriority::GameplayCritical
        {
            slot.dynamic_lights = 0;
        }
        self.slots.push(slot);
        Some(evicted)
    }

    /// Progressively degrades non-critical active slots when frame budget pressure > 0.80 (§21).
    pub fn apply_progressive_degradation(&mut self) -> usize {
        let pressure = self.compute_pressure();
        self.telemetry.budget_pressure_01 = pressure.clamp(0.0, 1.0);
        if pressure <= 0.80 {
            self.telemetry.degraded_effects_count = 0;
            return 0;
        }
        let mut degraded = 0usize;
        for slot in &mut self.slots {
            if slot.priority < VfxPriority::Player && slot.lod_tier < VfxLodTier::Low {
                slot.lod_tier = match slot.lod_tier {
                    VfxLodTier::Ultra => VfxLodTier::High,
                    VfxLodTier::High => VfxLodTier::Medium,
                    VfxLodTier::Medium => VfxLodTier::Low,
                    other => other,
                };
                slot.dynamic_lights = 0;
                degraded += 1;
            }
        }
        self.telemetry.degraded_effects_count = degraded;
        degraded
    }

    /// Analyzes live slots & emits concrete optimization recommendations (§22).
    pub fn analyze_inefficiencies(&self) -> Vec<VfxOptimizationAdvice> {
        let mut out = Vec::new();
        for s in &self.slots {
            if s.overdraw_estimate > 4.5 {
                out.push(VfxOptimizationAdvice {
                    system_name: s.name.clone(),
                    severity: "Warning",
                    issue: format!(
                        "Overdraw elevato ({:.1}x layer sovrapposti)",
                        s.overdraw_estimate
                    ),
                    suggestion:
                        "Riduci SpriteSize finale del 25% o attiva Alpha Cutoff / Flipbook trim."
                            .into(),
                    estimated_gpu_saving_pct: 32.0,
                });
            }
            if s.particle_count > 25_000 && s.priority <= VfxPriority::Ambient {
                out.push(VfxOptimizationAdvice {
                    system_name: s.name.clone(),
                    severity: "Critical",
                    issue: format!(
                        "Effetto ambientale '{}' usa {} particelle",
                        s.name, s.particle_count
                    ),
                    suggestion: "Abilita GPU Compute Sim + Distance LOD Policy (Medium a 35m)."
                        .into(),
                    estimated_gpu_saving_pct: 48.0,
                });
            }
            if s.dynamic_lights > 1 && s.priority < VfxPriority::Player {
                out.push(VfxOptimizationAdvice {
                    system_name: s.name.clone(),
                    severity: "Info",
                    issue: format!("{} luci dinamiche su effetto non-player", s.dynamic_lights),
                    suggestion: "Consolida in 1 PointLight con flicker curva LUT64.".into(),
                    estimated_gpu_saving_pct: 18.0,
                });
            }
        }
        out
    }
}
