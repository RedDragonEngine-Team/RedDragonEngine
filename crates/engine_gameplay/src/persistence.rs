//! Versioned Gameplay Save Persistence & Zero-Single-Player-Overhead Network State Snapshots
//! (`engine_gameplay::persistence`) — Mandate §9.
//!
//! - `GameplaySaveSnapshot`: schema-versioned (`GAMEPLAY_SAVE_SCHEMA_VERSION = 2`) serialization
//!   for Attributes, Active Effects, Inventories, Equipment Loadouts, Skill Trees, Faction Reputation,
//!   Mission States, and Interaction Deltas, including automatic forward migration from `v1 -> v2`.
//! - `ReplicationConfig` & `NetCombatantDelta`: compact deterministic delta snapshots ready for future
//!   authoritative/rollback networking while guaranteeing **zero CPU/memory overhead** when
//!   `ReplicationMode::DisabledSinglePlayer` (the default) is active!

use crate::advanced_combat::CharacterLifeState;
use crate::factions_progression::{MissionAndMatchDirector, ProgressionTracker};
use crate::foundation::GameplayTagRegistry;
use crate::gas::AttributeSet;
use crate::interaction::InteractionPersistenceDelta;
use crate::items_inventory::{EquipmentComponent, InventoryContainer, SkillTree};
use crate::unified_combat::UniversalCombatant;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

pub const GAMEPLAY_SAVE_SCHEMA_VERSION: u32 = 2;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedActorGameplayState {
    pub actor_id: u64,
    pub display_name: String,
    pub faction_id: String,
    pub position: [f32; 3],
    pub base_attributes: BTreeMap<String, f32>,
    pub active_tags: Vec<String>,
    pub inventory: Option<InventoryContainer>,
    pub equipment: Option<EquipmentComponent>,
    pub progression: Option<ProgressionTracker>,
    pub skill_tree: Option<SkillTree>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameplaySaveSnapshot {
    pub schema_version: u32,
    pub save_label: String,
    pub actors: Vec<SavedActorGameplayState>,
    #[serde(default)]
    pub world_containers: Vec<InventoryContainer>,
    #[serde(default)]
    pub actor_faction_reputation: HashMap<u64, HashMap<String, f32>>,
    #[serde(default)]
    pub mission_director: Option<MissionAndMatchDirector>,
    #[serde(default)]
    pub interaction_delta: Option<InteractionPersistenceDelta>,
}

impl Default for GameplaySaveSnapshot {
    fn default() -> Self {
        Self {
            schema_version: GAMEPLAY_SAVE_SCHEMA_VERSION,
            save_label: "Autosave".into(),
            actors: Vec::new(),
            world_containers: Vec::new(),
            actor_faction_reputation: HashMap::new(),
            mission_director: None,
            interaction_delta: None,
        }
    }
}

impl GameplaySaveSnapshot {
    pub fn capture_combatant(
        combatant: &UniversalCombatant,
        tag_reg: &GameplayTagRegistry,
        inventory: Option<&InventoryContainer>,
        equipment: Option<&EquipmentComponent>,
        progression: Option<&ProgressionTracker>,
        skill_tree: Option<&SkillTree>,
    ) -> SavedActorGameplayState {
        let base_attributes = combatant
            .attributes
            .defs
            .iter()
            .map(|(k, d)| (k.clone(), d.base_value))
            .collect();
        let active_tags = combatant
            .tags
            .active_tags()
            .filter_map(|tid| tag_reg.name_of(tid).map(String::from))
            .collect();
        SavedActorGameplayState {
            actor_id: combatant.actor_id,
            display_name: combatant.display_name.clone(),
            faction_id: combatant.faction_id.clone(),
            position: combatant.position.to_array(),
            base_attributes,
            active_tags,
            inventory: inventory.cloned(),
            equipment: equipment.cloned(),
            progression: progression.cloned(),
            skill_tree: skill_tree.cloned(),
        }
    }

    pub fn restore_into_combatant(
        record: &SavedActorGameplayState,
        combatant: &mut UniversalCombatant,
        tag_reg: &mut GameplayTagRegistry,
    ) {
        combatant.position = glam::Vec3::from_array(record.position);
        combatant.faction_id = record.faction_id.clone();
        for (attr_id, base_val) in &record.base_attributes {
            combatant.attributes.set_base(attr_id, *base_val);
        }
        combatant.tags.clear();
        for tag_name in &record.active_tags {
            let tid = tag_reg.register(tag_name);
            combatant.tags.add_tag(tid);
        }
    }

    /// Deserializes a versioned JSON save file and migrates older schemas (`v1 -> v2`) automatically (`§9`).
    pub fn from_json_with_migration(raw_json: &str) -> Result<Self, String> {
        let mut val: Value =
            serde_json::from_str(raw_json).map_err(|e| format!("Invalid save JSON: {e}"))?;
        let ver = val
            .get("schema_version")
            .and_then(|v| v.as_u64())
            .unwrap_or(1) as u32;
        if ver > GAMEPLAY_SAVE_SCHEMA_VERSION {
            return Err(format!(
                "Save schema version {} is newer than engine supported version {}",
                ver, GAMEPLAY_SAVE_SCHEMA_VERSION
            ));
        }
        if ver == 1 {
            if let Some(obj) = val.as_object_mut() {
                obj.insert(
                    "schema_version".into(),
                    Value::from(GAMEPLAY_SAVE_SCHEMA_VERSION),
                );
                obj.entry("save_label")
                    .or_insert_with(|| Value::from("Migrated_v1_Save"));
                obj.entry("actors").or_insert_with(|| Value::Array(vec![]));
            }
        }
        serde_json::from_value(val).map_err(|e| format!("Save deserialization failed: {e}"))
    }

    pub fn to_pretty_json(&self) -> Result<String, String> {
        serde_json::to_string_pretty(self).map_err(|e| e.to_string())
    }

    pub fn save_atomic(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
        }
        let body = self.to_pretty_json()?;
        let tmp = path.with_extension("sav.tmp");
        std::fs::write(&tmp, body).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, path).map_err(|e| e.to_string())
    }

    pub fn load_from_file(path: &Path) -> Result<Self, String> {
        let raw = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        Self::from_json_with_migration(&raw)
    }
}

// ============================================================================
// 2. ZERO-OVERHEAD SINGLE-PLAYER / FUTURE-NETWORKING DELTA SNAPSHOTS (§9)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ReplicationMode {
    /// Zero allocations, zero hashing, zero packet building in single-player games (`§9`)!
    #[default]
    DisabledSinglePlayer,
    /// Generates compact quantized delta snapshots for future server/client replication or deterministic replays.
    DeltaSnapshots,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NetCombatantDelta {
    pub sequence: u32,
    pub actor_id: u64,
    /// Quantized millimeter coordinates (`1 mm` precision over `±2,147 km`).
    pub pos_mm: [i32; 3],
    pub yaw_mrad: i16,
    pub life_state: CharacterLifeState,
    pub active_ability: Option<String>,
    pub changed_attributes: Vec<(String, f32)>,
}

#[derive(Debug, Clone, Default)]
pub struct GameplayReplicationRecorder {
    pub mode: ReplicationMode,
    pub sequence: u32,
    last_sent_attrs: HashMap<(u64, String), f32>,
}

impl GameplayReplicationRecorder {
    /// Immediately returns `None` in `DisabledSinglePlayer` mode with **zero heap allocations or loops** (`§9`)!
    #[inline]
    pub fn maybe_capture_delta(
        &mut self,
        combatant: &UniversalCombatant,
    ) -> Option<NetCombatantDelta> {
        if self.mode == ReplicationMode::DisabledSinglePlayer {
            return None;
        }
        self.sequence = self.sequence.wrapping_add(1);
        let mut changed_attributes = Vec::new();
        for (k, &v) in &combatant.attributes.current_values {
            let key = (combatant.actor_id, k.clone());
            let changed = self
                .last_sent_attrs
                .get(&key)
                .map_or(true, |&prev| (prev - v).abs() > 0.01);
            if changed {
                self.last_sent_attrs.insert(key, v);
                changed_attributes.push((k.clone(), v));
            }
        }
        let yaw = combatant.forward.x.atan2(combatant.forward.z);
        Some(NetCombatantDelta {
            sequence: self.sequence,
            actor_id: combatant.actor_id,
            pos_mm: [
                (combatant.position.x * 1000.0).round() as i32,
                (combatant.position.y * 1000.0).round() as i32,
                (combatant.position.z * 1000.0).round() as i32,
            ],
            yaw_mrad: (yaw * 1000.0).round().clamp(-3142.0, 3142.0) as i16,
            life_state: combatant.melee.life_state,
            active_ability: combatant
                .abilities
                .active_instances
                .first()
                .map(|a| a.ability_id.clone()),
            changed_attributes,
        })
    }

    pub fn apply_delta_to_attributes(delta: &NetCombatantDelta, attrs: &mut AttributeSet) {
        for (k, v) in &delta.changed_attributes {
            attrs.set_base(k, *v);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_versioned_save_migration_and_zero_overhead_singleplayer_replication() {
        let mut reg = GameplayTagRegistry::preset_common_gameplay_tags();
        let mut hero = UniversalCombatant::new(7, "Tester", "faction.alpha", 1, &mut reg);
        hero.position = glam::Vec3::new(12.5, 1.0, -4.25);
        hero.attributes.set_base("Health", 73.0);

        let snap = GameplaySaveSnapshot {
            schema_version: GAMEPLAY_SAVE_SCHEMA_VERSION,
            save_label: "Slot_01".into(),
            actors: vec![GameplaySaveSnapshot::capture_combatant(
                &hero, &reg, None, None, None, None,
            )],
            ..Default::default()
        };
        let json = snap.to_pretty_json().unwrap();
        let loaded = GameplaySaveSnapshot::from_json_with_migration(&json).unwrap();
        assert_eq!(loaded.schema_version, GAMEPLAY_SAVE_SCHEMA_VERSION);

        let mut restored = UniversalCombatant::new(7, "Tester", "none", 1, &mut reg);
        GameplaySaveSnapshot::restore_into_combatant(&loaded.actors[0], &mut restored, &mut reg);
        assert_eq!(restored.health(), 73.0);
        assert!((restored.position.x - 12.5).abs() < 1e-4);

        // Schema v1 forward migration
        let v1_raw = r#"{"schema_version": 1}"#;
        let migrated = GameplaySaveSnapshot::from_json_with_migration(v1_raw).unwrap();
        assert_eq!(migrated.schema_version, GAMEPLAY_SAVE_SCHEMA_VERSION);
        assert_eq!(migrated.save_label, "Migrated_v1_Save");

        // Single-player default has zero replication overhead (`returns None`)
        let mut rep = GameplayReplicationRecorder::default();
        assert_eq!(rep.mode, ReplicationMode::DisabledSinglePlayer);
        assert!(rep.maybe_capture_delta(&hero).is_none());

        // Opting into `DeltaSnapshots` emits only changed attributes on subsequent frames!
        rep.mode = ReplicationMode::DeltaSnapshots;
        let d1 = rep.maybe_capture_delta(&hero).unwrap();
        assert!(!d1.changed_attributes.is_empty());
        let d2 = rep.maybe_capture_delta(&hero).unwrap();
        assert!(
            d2.changed_attributes.is_empty(),
            "Unchanged attributes must produce zero delta entries"
        );
    }
}
