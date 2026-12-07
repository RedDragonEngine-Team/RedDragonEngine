//! World & Level Persistence System.
//! Preserves collected items, destroyed objects, character states, door states, and arbitrary
//! level deltas when transitioning between levels or saving/loading game slots.

use crate::world::{EntityId, Transform, World};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};
use std::path::Path;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct EntityDelta {
    pub transform: Option<Transform>,
    pub active: Option<bool>,
    pub components: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LevelPersistenceData {
    pub level_name: String,
    pub destroyed_entities: HashSet<String>,
    pub collected_items: HashSet<String>,
    pub entity_deltas: BTreeMap<String, EntityDelta>,
    pub level_flags: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SaveSlot {
    pub slot_name: String,
    pub current_level: String,
    pub global_flags: BTreeMap<String, Value>,
    pub character_states: BTreeMap<String, Value>,
    pub levels: BTreeMap<String, LevelPersistenceData>,
}

#[derive(Default)]
pub struct PersistenceManager {
    pub active_slot: SaveSlot,
}

impl PersistenceManager {
    pub fn new(slot_name: impl Into<String>) -> Self {
        Self {
            active_slot: SaveSlot {
                slot_name: slot_name.into(),
                ..Default::default()
            },
        }
    }

    pub fn mark_destroyed(&mut self, level: &str, entity_name: &str) {
        let lvl = self.level_mut(level);
        lvl.destroyed_entities.insert(entity_name.to_string());
    }

    pub fn mark_collected(&mut self, level: &str, item_name: &str) {
        let lvl = self.level_mut(level);
        lvl.collected_items.insert(item_name.to_string());
    }

    pub fn record_world_state(&mut self, world: &World) {
        self.active_slot.current_level = world.level_name.clone();
        let lvl = self.level_mut(&world.level_name);
        for entity in world.entities.values() {
            if !entity.persistent {
                continue;
            }
            lvl.entity_deltas.insert(
                entity.name.clone(),
                EntityDelta {
                    transform: Some(entity.transform),
                    active: Some(entity.active),
                    components: entity.components.clone(),
                },
            );
        }
    }

    /// Re-apply saved level deltas (removes destroyed/collected objects, restores positions & state).
    pub fn apply_to_world(&self, world: &mut World) {
        let Some(lvl) = self.active_slot.levels.get(&world.level_name) else {
            return;
        };

        let to_remove: Vec<EntityId> = world
            .entities
            .values()
            .filter(|e| {
                lvl.destroyed_entities.contains(&e.name) || lvl.collected_items.contains(&e.name)
            })
            .map(|e| e.id)
            .collect();

        for id in to_remove {
            world.despawn(id);
        }

        for entity in world.entities.values_mut() {
            if let Some(delta) = lvl.entity_deltas.get(&entity.name) {
                if let Some(t) = delta.transform {
                    entity.transform = t;
                }
                if let Some(a) = delta.active {
                    entity.active = a;
                }
                for (k, v) in &delta.components {
                    entity.components.insert(k.clone(), v.clone());
                }
            }
        }
    }

    pub fn set_global_flag(&mut self, key: impl Into<String>, value: Value) {
        self.active_slot.global_flags.insert(key.into(), value);
    }

    pub fn get_global_flag(&self, key: &str) -> Option<&Value> {
        self.active_slot.global_flags.get(key)
    }

    pub fn save_to_file(&self, path: &Path) -> anyhow::Result<()> {
        let json = serde_json::to_string_pretty(&self.active_slot)?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, json)?;
        Ok(())
    }

    pub fn load_from_file(&mut self, path: &Path) -> anyhow::Result<()> {
        let content = std::fs::read_to_string(path)?;
        self.active_slot = serde_json::from_str(&content)?;
        Ok(())
    }

    fn level_mut(&mut self, level: &str) -> &mut LevelPersistenceData {
        self.active_slot
            .levels
            .entry(level.to_string())
            .or_insert_with(|| LevelPersistenceData {
                level_name: level.to_string(),
                ..Default::default()
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::Entity;

    #[test]
    fn test_level_persistence_across_transitions() {
        let mut world = World::new("MansionHall");
        world.spawn(Entity::new("Medkit_01"));
        world.spawn(Entity::new("Door_Main"));

        let mut persistence = PersistenceManager::new("slot1");
        persistence.mark_collected("MansionHall", "Medkit_01");
        persistence.record_world_state(&world);

        // Reload fresh level from disk/template
        let mut reloaded = World::new("MansionHall");
        reloaded.spawn(Entity::new("Medkit_01"));
        reloaded.spawn(Entity::new("Door_Main"));

        persistence.apply_to_world(&mut reloaded);
        assert!(reloaded.find_by_name("Medkit_01").is_none());
        assert!(reloaded.find_by_name("Door_Main").is_some());
    }
}
