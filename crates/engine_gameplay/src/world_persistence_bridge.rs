//! Persistent NPCs, Routines, Vehicles & World Events (`engine_gameplay::world_persistence_bridge`) — §22–§35.

use engine_core::persistence_id::PersistentId;
use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NpcRoutineSlot {
    pub start_hour: u8,
    pub activity: String,
    pub destination: [f32; 3],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PersistentNpcRecord {
    pub persistent_id: PersistentId,
    pub name: String,
    pub region_key: String,
    pub position: [f32; 3],
    pub health: f32,
    pub faction: String,
    pub reputation: f32,
    pub inventory: Vec<String>,
    pub current_activity: String,
    pub routine: Vec<NpcRoutineSlot>,
}

impl PersistentNpcRecord {
    /// Offscreen catch-up simulation without full physics/navmesh when region is unloaded (§21, §23).
    pub fn update_offscreen_routine(&mut self, current_hour: u8) {
        if let Some(slot) = self
            .routine
            .iter()
            .filter(|s| s.start_hour <= current_hour)
            .max_by_key(|s| s.start_hour)
            .or_else(|| self.routine.first())
        {
            self.current_activity = slot.activity.clone();
            self.position = slot.destination;
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PersistentVehicleRecord {
    pub persistent_id: PersistentId,
    pub model: String,
    pub region_key: String,
    pub position: Vec3,
    pub rotation: Quat,
    pub fuel_01: f32,
    pub damage_zones: BTreeMap<String, f32>,
    pub owner_id: Option<PersistentId>,
    pub parked: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorldEventRecord {
    pub id: String,
    pub region_key: String,
    pub priority: u8,
    pub cooldown_s: f64,
    pub last_triggered_s: f64,
    pub repeatable: bool,
    pub completed: bool,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct WorldEventRegistry {
    pub events: HashMap<String, WorldEventRecord>,
}

impl WorldEventRegistry {
    pub fn register(&mut self, ev: WorldEventRecord) {
        self.events.insert(ev.id.clone(), ev);
    }

    pub fn try_trigger(&mut self, id: &str, game_time_s: f64) -> bool {
        let Some(ev) = self.events.get_mut(id) else {
            return false;
        };
        if ev.completed && !ev.repeatable {
            return false;
        }
        if ev.last_triggered_s >= 0.0 && (game_time_s - ev.last_triggered_s) < ev.cooldown_s {
            return false;
        }
        ev.last_triggered_s = game_time_s;
        if !ev.repeatable {
            ev.completed = true;
        }
        true
    }
}
