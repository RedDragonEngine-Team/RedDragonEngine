//! Priority-Based VFX Budget Manager, Distance/Visibility LOD & Effect Prefab Catalog (`engine_render::niagara::budget`).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum VfxPriority {
    Cosmetic = 0,
    Far = 1,
    Ambient = 2,
    Near = 3,
    Player = 4,
    GameplayCritical = 5,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OffscreenPolicy {
    Pause,
    ReducedUpdate,
    Continue,
    KillOnInactivity,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VfxLodTier {
    Ultra = 0,      // Full GPU particles + lighting + collisions
    High = 1,       // Standard GPU particles
    Medium = 2,     // Reduced spawn rate (50%)
    Low = 3,        // Simplified flipbook / 20% spawn rate
    Culled = 4,
}

impl VfxLodTier {
    pub const fn spawn_rate_multiplier(self) -> f32 {
        match self {
            Self::Ultra => 1.0,
            Self::High => 0.85,
            Self::Medium => 0.50,
            Self::Low => 0.20,
            Self::Culled => 0.0,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct VfxLodPolicy {
    pub high_dist_m: f32,
    pub medium_dist_m: f32,
    pub low_dist_m: f32,
    pub cull_dist_m: f32,
}

impl Default for VfxLodPolicy {
    fn default() -> Self {
        Self { high_dist_m: 15.0, medium_dist_m: 40.0, low_dist_m: 85.0, cull_dist_m: 140.0 }
    }
}

impl VfxLodPolicy {
    /// Selects VFX LOD with `±15%` hysteresis to prevent abrupt popping when camera oscillates.
    pub fn select(&self, dist_m: f32, current: VfxLodTier, priority: VfxPriority) -> VfxLodTier {
        if priority == VfxPriority::GameplayCritical {
            return VfxLodTier::Ultra;
        }
        let thresholds = [0.0, self.high_dist_m, self.medium_dist_m, self.low_dist_m, self.cull_dist_m];
        let mut idx = current as usize;
        while idx < 4 && dist_m > thresholds[idx + 1] * 1.15 {
            idx += 1;
        }
        while idx > 0 && dist_m < thresholds[idx] * 0.85 {
            idx -= 1;
        }
        match idx {
            0 => VfxLodTier::Ultra,
            1 => VfxLodTier::High,
            2 => VfxLodTier::Medium,
            3 => VfxLodTier::Low,
            _ => VfxLodTier::Culled,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ActiveEffectSlot {
    pub id: u64,
    pub name: String,
    pub priority: VfxPriority,
    pub particle_count: usize,
    pub dynamic_lights: usize,
}

/// Centralized priority-aware VFX Budget Coordinator (gracefully sheds lowest-priority cosmetic
/// effects before ever touching `GameplayCritical` or `Player` effects!).
#[derive(Debug, Clone)]
pub struct VfxBudgetManager {
    pub max_particles: usize,
    pub max_emitters: usize,
    pub max_dynamic_lights: usize,
    pub slots: Vec<ActiveEffectSlot>,
}

impl Default for VfxBudgetManager {
    fn default() -> Self {
        Self {
            max_particles: 250_000,
            max_emitters: 128,
            max_dynamic_lights: 8,
            slots: Vec::new(),
        }
    }
}

impl VfxBudgetManager {
    pub fn total_particles(&self) -> usize {
        self.slots.iter().map(|s| s.particle_count).sum()
    }

    /// Attempts to admit `slot`, evicting lower-priority effects if needed. Returns evicted IDs or `None` if rejected.
    pub fn admit(&mut self, slot: ActiveEffectSlot) -> Option<Vec<u64>> {
        let mut evicted = Vec::new();
        while self.slots.len() >= self.max_emitters
            || self.total_particles() + slot.particle_count > self.max_particles
        {
            // Find lowest-priority existing slot strictly lower than incoming priority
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
        self.slots.push(slot);
        Some(evicted)
    }
}
