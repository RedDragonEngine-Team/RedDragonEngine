//! UE5-Style EQS (`Run EQS Query`) & `AC_CombatCoordinator` (Attack Tokens + Flanking Tactical Slots).

use engine_core::world::EntityId;
use glam::Vec3;
use std::collections::HashSet;

/// Equivalent of UE5 `AC_CombatCoordinator` + `AC_TacticalSlot`:
/// limits how many enemies can simultaneously hold an Attack Token against the same target
/// and prevents enemies from stacking on top of each other.
#[derive(Debug, Clone)]
pub struct CombatCoordinator {
    pub max_attack_tokens: usize,
    active_attackers: HashSet<EntityId>,
}

impl CombatCoordinator {
    pub fn new(max_attack_tokens: usize) -> Self {
        Self {
            max_attack_tokens: max_attack_tokens.max(1),
            active_attackers: HashSet::new(),
        }
    }

    /// Requests an Attack Token for `enemy_id`. Returns `true` if granted or already held.
    pub fn request_attack_token(&mut self, enemy_id: EntityId) -> bool {
        if self.active_attackers.contains(&enemy_id) {
            return true;
        }
        if self.active_attackers.len() < self.max_attack_tokens {
            self.active_attackers.insert(enemy_id);
            true
        } else {
            false
        }
    }

    pub fn release_attack_token(&mut self, enemy_id: EntityId) {
        self.active_attackers.remove(&enemy_id);
    }

    pub fn has_token(&self, enemy_id: EntityId) -> bool {
        self.active_attackers.contains(&enemy_id)
    }

    pub fn active_token_count(&self) -> usize {
        self.active_attackers.len()
    }
}

impl Default for CombatCoordinator {
    fn default() -> Self {
        Self::new(2)
    }
}

/// Lightweight UE5 Environment Query System (`EQS`) ring generator & scorer:
/// evaluates candidate positions around `EnvQueryContext_Target` scoring ideal distance,
/// proximity to `EnvQueryContext_Self`, and separation from allied enemies (flanking!).
pub struct EqsQuery;

impl EqsQuery {
    pub fn find_tactical_position(
        self_pos: Vec3,
        target_pos: Vec3,
        preferred_radius: f32,
        ally_positions: &[Vec3],
    ) -> Vec3 {
        let ring_samples = 12usize;
        let mut best_pos = target_pos;
        let mut best_score = f32::NEG_INFINITY;

        for i in 0..ring_samples {
            let angle = (i as f32 / ring_samples as f32) * std::f32::consts::TAU;
            let cand = Vec3::new(
                target_pos.x + angle.cos() * preferred_radius,
                self_pos.y,
                target_pos.z + angle.sin() * preferred_radius,
            );
            // Score 1: Prefer positions closer to current enemy location (smooth movement)
            let dist_self = self_pos.distance(cand);
            let mut score = -dist_self * 0.65;

            // Score 2: Strongly penalize crowding near other allies -> natural UE5 flanking!
            for ally in ally_positions {
                let d_ally = cand.distance(*ally);
                if d_ally < 1.8 {
                    score -= (1.8 - d_ally) * 6.0;
                }
            }

            if score > best_score {
                best_score = score;
                best_pos = cand;
            }
        }
        best_pos
    }
}
