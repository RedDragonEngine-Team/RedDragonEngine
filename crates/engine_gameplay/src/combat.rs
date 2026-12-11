//! Independent Damage Pipeline & Multi-Mode Combat Foundation (`engine_gameplay::combat`).
//!
//! Demonstrates strict modularity:
//! - `DamagePipeline` operates independently of any specific Combat mode (usable by physics falls, traps, spells, melee, turn-based)
//! - `MeleeAttackRunner` handles real-time WindUp -> HitWindow -> Recovery with duplicate-hit prevention per swing
//! - `TurnBasedCombatEncounter` resolves initiative turns & actions using the exact same Damage/GAS foundations with zero animations

use crate::foundation::{GameplayTagContainer, GameplayTagRegistry, TagId};
use crate::gas::AttributeSet;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

// ============================================================================
// 1. INDEPENDENT DAMAGE PLUGIN (§42-§44)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DamageContext {
    pub correlation_id: u64,
    pub source_entity: u64,
    pub target_entity: u64,
    pub base_damage: f32,
    pub damage_type: String,
    pub tags: Vec<TagId>,
    pub hit_region: String,
    pub physical_impulse: f32,
    pub is_critical: bool,
    pub crit_multiplier: f32,
}

impl DamageContext {
    pub fn simple(source: u64, target: u64, amount: f32, damage_type: impl Into<String>) -> Self {
        Self {
            correlation_id: 1,
            source_entity: source,
            target_entity: target,
            base_damage: amount,
            damage_type: damage_type.into(),
            tags: Vec::new(),
            hit_region: "Body".into(),
            physical_impulse: 0.0,
            is_critical: false,
            crit_multiplier: 1.5,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DamageResult {
    pub final_damage: f32,
    pub mitigated_damage: f32,
    pub was_immune: bool,
    pub was_critical: bool,
    pub target_defeated: bool,
}

/// Configurable, data-driven Damage calculation pipeline (§44).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DamagePipeline {
    pub target_health_attribute: String,
    pub armor_attribute: Option<String>,
    /// Maps hit_region (e.g. "Head", "Limb") -> damage multiplier.
    pub hit_region_multipliers: HashMap<String, f32>,
    /// Maps damage_type -> resistance attribute name (0.0..1.0 fraction).
    pub resistance_attributes: HashMap<String, String>,
    /// If target has any immunity tag matching the damage tags, damage becomes 0.
    pub immunity_tag: Option<TagId>,
}

impl Default for DamagePipeline {
    fn default() -> Self {
        let mut regions = HashMap::new();
        regions.insert("Head".into(), 2.0);
        regions.insert("Body".into(), 1.0);
        regions.insert("Limb".into(), 0.75);
        Self {
            target_health_attribute: "Health".into(),
            armor_attribute: Some("Armor".into()),
            hit_region_multipliers: regions,
            resistance_attributes: HashMap::new(),
            immunity_tag: None,
        }
    }
}

impl DamagePipeline {
    pub fn evaluate_and_apply(
        &self,
        ctx: &DamageContext,
        tag_reg: &GameplayTagRegistry,
        target_tags: &GameplayTagContainer,
        target_attrs: &mut AttributeSet,
    ) -> DamageResult {
        if let Some(imm) = self.immunity_tag {
            if target_tags.has_hierarchical(tag_reg, imm) {
                return DamageResult {
                    final_damage: 0.0,
                    mitigated_damage: ctx.base_damage,
                    was_immune: true,
                    was_critical: false,
                    target_defeated: false,
                };
            }
        }

        let mut dmg = ctx.base_damage.max(0.0);
        if ctx.is_critical {
            dmg *= ctx.crit_multiplier.max(1.0);
        }
        let region_mul = self
            .hit_region_multipliers
            .get(&ctx.hit_region)
            .copied()
            .unwrap_or(1.0);
        dmg *= region_mul;

        let pre_mitigation = dmg;

        if let Some(res_attr) = self.resistance_attributes.get(&ctx.damage_type) {
            let res = target_attrs.get(res_attr).unwrap_or(0.0).clamp(-1.0, 0.95);
            dmg *= 1.0 - res;
        }
        if let Some(armor_attr) = &self.armor_attribute {
            let armor = target_attrs.get(armor_attr).unwrap_or(0.0).max(0.0);
            // Smooth diminishing-returns armor formula: 100 / (100 + armor)
            dmg *= 100.0 / (100.0 + armor);
        }

        let final_damage = dmg.max(0.0);
        target_attrs.modify_base(&self.target_health_attribute, -final_damage);
        let remaining_hp = target_attrs
            .get(&self.target_health_attribute)
            .unwrap_or(1.0);

        DamageResult {
            final_damage,
            mitigated_damage: (pre_mitigation - final_damage).max(0.0),
            was_immune: false,
            was_critical: ctx.is_critical,
            target_defeated: remaining_hp <= 0.0,
        }
    }
}

// ============================================================================
// 2. MELEE COMBAT PLUGIN (PHASES + DUPLICATE-HIT PREVENTION) (§45-§49)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AttackPhase {
    Idle,
    WindUp,
    HitWindow,
    Recovery,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MeleeAttackDef {
    pub id: String,
    pub windup_sec: f32,
    pub hit_window_sec: f32,
    pub recovery_sec: f32,
    pub base_damage: f32,
    pub damage_type: String,
    pub max_hits_per_target: u32,
}

#[derive(Debug, Clone, Default)]
pub struct MeleeAttackRunner {
    pub active_attack: Option<MeleeAttackDef>,
    pub phase: AttackPhase,
    pub elapsed: f32,
    hit_counts: HashMap<u64, u32>,
}

impl Default for AttackPhase {
    fn default() -> Self {
        Self::Idle
    }
}

impl MeleeAttackRunner {
    pub fn start_attack(&mut self, def: MeleeAttackDef) -> bool {
        if self.phase != AttackPhase::Idle {
            return false;
        }
        self.active_attack = Some(def);
        self.phase = AttackPhase::WindUp;
        self.elapsed = 0.0;
        self.hit_counts.clear();
        true
    }

    pub fn cancel_attack(&mut self) {
        self.active_attack = None;
        self.phase = AttackPhase::Idle;
        self.elapsed = 0.0;
        self.hit_counts.clear();
    }

    pub fn tick(&mut self, dt: f32) -> AttackPhase {
        let Some(def) = &self.active_attack else {
            self.phase = AttackPhase::Idle;
            return AttackPhase::Idle;
        };
        self.elapsed += dt;
        if self.elapsed < def.windup_sec {
            self.phase = AttackPhase::WindUp;
        } else if self.elapsed < def.windup_sec + def.hit_window_sec {
            self.phase = AttackPhase::HitWindow;
        } else if self.elapsed < def.windup_sec + def.hit_window_sec + def.recovery_sec {
            self.phase = AttackPhase::Recovery;
        } else {
            self.cancel_attack();
        }
        self.phase
    }

    /// Registers a contact during `HitWindow`, preventing duplicate hits beyond `max_hits_per_target` (§47, §115).
    pub fn try_register_hit(&mut self, attacker_id: u64, target_id: u64) -> Option<DamageContext> {
        if self.phase != AttackPhase::HitWindow || attacker_id == target_id {
            return None;
        }
        let def = self.active_attack.as_ref()?;
        let count = self.hit_counts.entry(target_id).or_insert(0);
        if *count >= def.max_hits_per_target.max(1) {
            return None;
        }
        *count += 1;
        Some(DamageContext::simple(
            attacker_id,
            target_id,
            def.base_damage,
            def.damage_type.clone(),
        ))
    }
}

// ============================================================================
// 3. TURN-BASED COMBAT PLUGIN (HEADLESS / ZERO-ANIMATION MODE) (§49, §92)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TurnParticipant {
    pub entity_id: u64,
    pub team_id: u32,
    pub initiative: i32,
    pub alive: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TurnBasedCombatEncounter {
    pub round: u32,
    pub turn_index: usize,
    pub participants: Vec<TurnParticipant>,
    pub defeated_entities: HashSet<u64>,
}

impl TurnBasedCombatEncounter {
    pub fn start(mut participants: Vec<TurnParticipant>) -> Self {
        participants.sort_by(|a, b| {
            b.initiative
                .cmp(&a.initiative)
                .then(a.entity_id.cmp(&b.entity_id))
        });
        Self {
            round: 1,
            turn_index: 0,
            participants,
            defeated_entities: HashSet::new(),
        }
    }

    pub fn active_actor(&self) -> Option<u64> {
        self.participants
            .get(self.turn_index)
            .filter(|p| p.alive)
            .map(|p| p.entity_id)
    }

    pub fn mark_defeated(&mut self, entity_id: u64) {
        self.defeated_entities.insert(entity_id);
        for p in &mut self.participants {
            if p.entity_id == entity_id {
                p.alive = false;
            }
        }
    }

    pub fn end_turn(&mut self) -> Option<u64> {
        let len = self.participants.len();
        if len == 0 {
            return None;
        }
        for _ in 0..len {
            self.turn_index += 1;
            if self.turn_index >= len {
                self.turn_index = 0;
                self.round += 1;
            }
            if self.participants[self.turn_index].alive {
                return Some(self.participants[self.turn_index].entity_id);
            }
        }
        None
    }

    /// Returns `Some(winning_team_id)` if only one team has surviving participants.
    pub fn check_winner_team(&self) -> Option<u32> {
        let alive_teams: HashSet<u32> = self
            .participants
            .iter()
            .filter(|p| p.alive)
            .map(|p| p.team_id)
            .collect();
        if alive_teams.len() == 1 {
            alive_teams.into_iter().next()
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gas::AttributeDef;

    #[test]
    fn test_melee_hit_window_prevents_duplicate_hits_and_applies_armor() {
        let reg = GameplayTagRegistry::new();
        let target_tags = GameplayTagContainer::default();
        let mut target_attrs = AttributeSet::default();
        target_attrs.define(AttributeDef {
            id: "Health".into(),
            base_value: 100.0,
            min_value: 0.0,
            max_value: 100.0,
            regen_per_sec: 0.0,
        });
        target_attrs.define(AttributeDef {
            id: "Armor".into(),
            base_value: 100.0, // 50% mitigation
            min_value: 0.0,
            max_value: 500.0,
            regen_per_sec: 0.0,
        });

        let mut runner = MeleeAttackRunner::default();
        runner.start_attack(MeleeAttackDef {
            id: "slash".into(),
            windup_sec: 0.2,
            hit_window_sec: 0.3,
            recovery_sec: 0.2,
            base_damage: 40.0,
            damage_type: "Physical".into(),
            max_hits_per_target: 1,
        });
        assert_eq!(runner.tick(0.1), AttackPhase::WindUp);
        assert!(runner.try_register_hit(1, 2).is_none());

        assert_eq!(runner.tick(0.15), AttackPhase::HitWindow);
        let hit1 = runner.try_register_hit(1, 2).expect("first hit in window");
        assert!(
            runner.try_register_hit(1, 2).is_none(),
            "duplicate hit must be rejected"
        );

        let pipeline = DamagePipeline::default();
        let res = pipeline.evaluate_and_apply(&hit1, &reg, &target_tags, &mut target_attrs);
        assert!((res.final_damage - 20.0).abs() < 1e-4);
        assert!((target_attrs.get("Health").unwrap() - 80.0).abs() < 1e-4);
    }
}
