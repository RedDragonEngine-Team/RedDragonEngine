//! Unified Semantic Urban World Model & Non-Destructive Override Store.
//!
//! Provides a 100% game-agnostic hierarchical representation of urban environments
//! (`UrbanWorldModel` -> `UrbanDistrict` -> `UrbanBlock` -> `UrbanBuildingNode`,
//! `UrbanRoadNode`, `UrbanParkingStall`, `UrbanTrafficSign`, `UrbanTrafficLight`,
//! `UrbanPropNode`) with persistent IDs, non-destructive `UrbanOverrideStore`,
//! selective procedural regeneration, and JSON persistence.

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::Path;

pub type UrbanId = u64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum UrbanRoofStyle {
    Flat,
    Gable,
    Hip,
    Terrace,
    Dome,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum UrbanBalconyStyle {
    WroughtIron,
    StoneBalustrade,
    ModernGlass,
    Juliet,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UrbanBalconyNode {
    pub id: UrbanId,
    pub floor: u32,
    pub facade_index: u8,
    pub offset_u: f32,
    pub width: f32,
    pub depth: f32,
    pub style: UrbanBalconyStyle,
    pub locked: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UrbanWindowNode {
    pub id: UrbanId,
    pub floor: u32,
    pub facade_index: u8,
    pub offset_u: f32,
    pub width: f32,
    pub height: f32,
    pub has_shutters: bool,
    pub locked: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UrbanBuildingNode {
    pub id: UrbanId,
    pub name: String,
    pub district_id: UrbanId,
    pub block_id: UrbanId,
    pub center: [f32; 3],
    pub footprint_size: [f32; 2],
    pub rotation_y: f32,
    pub floors: u32,
    pub floor_height: f32,
    pub archetype: String,
    pub wall_color: [f32; 4],
    pub trim_color: [f32; 4],
    pub roof_style: UrbanRoofStyle,
    pub interior_level: u8,
    pub balconies: Vec<UrbanBalconyNode>,
    pub windows: Vec<UrbanWindowNode>,
    pub locked: bool,
    pub seed: u64,
}

impl UrbanBuildingNode {
    pub fn total_height(&self) -> f32 {
        self.floors as f32 * self.floor_height
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ParkingStallState {
    Free,
    Occupied,
    Reserved,
    Disabled,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UrbanParkingStall {
    pub id: UrbanId,
    pub road_id: UrbanId,
    pub position: [f32; 3],
    pub yaw: f32,
    pub length: f32,
    pub width: f32,
    pub state: ParkingStallState,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UrbanRoadNode {
    pub id: UrbanId,
    pub name: String,
    pub points: Vec<[f32; 3]>,
    pub width: f32,
    pub lanes: u8,
    pub speed_limit_kmh: u16,
    pub one_way: bool,
    pub has_sidewalks: bool,
    pub has_markings: bool,
    pub locked: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UrbanTrafficSign {
    pub id: UrbanId,
    pub sign_kind: String,
    pub position: [f32; 3],
    pub yaw: f32,
    pub road_id: Option<UrbanId>,
    pub locked: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TrafficLightPhase {
    Red,
    Yellow,
    Green,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UrbanTrafficLight {
    pub id: UrbanId,
    pub group_id: u32,
    pub position: [f32; 3],
    pub yaw: f32,
    pub current_phase: TrafficLightPhase,
    pub green_duration_sec: f32,
    pub yellow_duration_sec: f32,
    pub red_duration_sec: f32,
    pub locked: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UrbanPropNode {
    pub id: UrbanId,
    pub prop_kind: String,
    pub position: [f32; 3],
    pub yaw: f32,
    pub scale: [f32; 3],
    pub locked: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UrbanDistrict {
    pub id: UrbanId,
    pub name: String,
    pub style_profile: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UrbanBlock {
    pub id: UrbanId,
    pub district_id: UrbanId,
    pub name: String,
}

/// Non-destructive manual overrides keyed by `UrbanId` and property name.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UrbanOverrideStore {
    pub building_floors: HashMap<UrbanId, u32>,
    pub building_wall_color: HashMap<UrbanId, [f32; 4]>,
    pub building_trim_color: HashMap<UrbanId, [f32; 4]>,
    pub building_roof_style: HashMap<UrbanId, UrbanRoofStyle>,
    pub building_archetype: HashMap<UrbanId, String>,
    pub road_width: HashMap<UrbanId, f32>,
    pub road_lanes: HashMap<UrbanId, u8>,
    pub road_one_way: HashMap<UrbanId, bool>,
    pub locked_ids: HashSet<UrbanId>,
}

impl UrbanOverrideStore {
    pub fn clear_for_id(&mut self, id: UrbanId) {
        self.building_floors.remove(&id);
        self.building_wall_color.remove(&id);
        self.building_trim_color.remove(&id);
        self.building_roof_style.remove(&id);
        self.building_archetype.remove(&id);
        self.road_width.remove(&id);
        self.road_lanes.remove(&id);
        self.road_one_way.remove(&id);
        self.locked_ids.remove(&id);
    }

    pub fn apply_to_building(&self, b: &mut UrbanBuildingNode) {
        if let Some(&floors) = self.building_floors.get(&b.id) {
            b.floors = floors;
        }
        if let Some(&color) = self.building_wall_color.get(&b.id) {
            b.wall_color = color;
        }
        if let Some(&trim) = self.building_trim_color.get(&b.id) {
            b.trim_color = trim;
        }
        if let Some(&roof) = self.building_roof_style.get(&b.id) {
            b.roof_style = roof;
        }
        if let Some(arch) = self.building_archetype.get(&b.id) {
            b.archetype = arch.clone();
        }
        if self.locked_ids.contains(&b.id) {
            b.locked = true;
        }
    }

    pub fn apply_to_road(&self, r: &mut UrbanRoadNode) {
        if let Some(&w) = self.road_width.get(&r.id) {
            r.width = w;
        }
        if let Some(&lanes) = self.road_lanes.get(&r.id) {
            r.lanes = lanes;
        }
        if let Some(&one_way) = self.road_one_way.get(&r.id) {
            r.one_way = one_way;
        }
        if self.locked_ids.contains(&r.id) {
            r.locked = true;
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UrbanWorldModel {
    pub next_id: UrbanId,
    pub districts: Vec<UrbanDistrict>,
    pub blocks: Vec<UrbanBlock>,
    pub buildings: Vec<UrbanBuildingNode>,
    pub roads: Vec<UrbanRoadNode>,
    pub parking_stalls: Vec<UrbanParkingStall>,
    pub traffic_signs: Vec<UrbanTrafficSign>,
    pub traffic_lights: Vec<UrbanTrafficLight>,
    pub props: Vec<UrbanPropNode>,
    pub overrides: UrbanOverrideStore,
}

impl UrbanWorldModel {
    pub fn new() -> Self {
        Self {
            next_id: 1,
            ..Default::default()
        }
    }

    pub fn alloc_id(&mut self) -> UrbanId {
        let id = self.next_id.max(1);
        self.next_id = id + 1;
        id
    }

    pub fn add_building(&mut self, mut b: UrbanBuildingNode) -> UrbanId {
        if b.id == 0 {
            b.id = self.alloc_id();
        } else if b.id >= self.next_id {
            self.next_id = b.id + 1;
        }
        self.overrides.apply_to_building(&mut b);
        let id = b.id;
        self.buildings.push(b);
        id
    }

    pub fn add_road(&mut self, mut r: UrbanRoadNode) -> UrbanId {
        if r.id == 0 {
            r.id = self.alloc_id();
        } else if r.id >= self.next_id {
            self.next_id = r.id + 1;
        }
        self.overrides.apply_to_road(&mut r);
        let id = r.id;
        self.roads.push(r);
        id
    }

    pub fn set_building_floors(&mut self, id: UrbanId, floors: u32) -> bool {
        let clamped = floors.clamp(1, 64);
        if let Some(b) = self.buildings.iter_mut().find(|b| b.id == id) {
            b.floors = clamped;
            self.overrides.building_floors.insert(id, clamped);
            true
        } else {
            false
        }
    }

    pub fn set_building_wall_color(&mut self, id: UrbanId, color: [f32; 4]) -> bool {
        if let Some(b) = self.buildings.iter_mut().find(|b| b.id == id) {
            b.wall_color = color;
            self.overrides.building_wall_color.insert(id, color);
            true
        } else {
            false
        }
    }

    pub fn add_balcony_to_building(
        &mut self,
        building_id: UrbanId,
        floor: u32,
        facade_index: u8,
        style: UrbanBalconyStyle,
    ) -> Option<UrbanId> {
        let balcony_id = self.alloc_id();
        if let Some(b) = self.buildings.iter_mut().find(|b| b.id == building_id) {
            b.balconies.push(UrbanBalconyNode {
                id: balcony_id,
                floor,
                facade_index,
                offset_u: 0.5,
                width: 2.2,
                depth: 1.0,
                style,
                locked: false,
            });
            Some(balcony_id)
        } else {
            None
        }
    }

    /// Selectively regenerates a building's procedural details while preserving
    /// all non-destructive manual overrides in `UrbanOverrideStore`.
    pub fn regenerate_building(&mut self, id: UrbanId) -> bool {
        let Some(b) = self.buildings.iter_mut().find(|b| b.id == id) else {
            return false;
        };
        if b.locked {
            return false;
        }
        // Reset procedural defaults from seed
        b.floors = 2 + ((b.seed % 4) as u32);
        b.floor_height = 3.2;
        b.roof_style = match b.seed % 3 {
            0 => UrbanRoofStyle::Flat,
            1 => UrbanRoofStyle::Gable,
            _ => UrbanRoofStyle::Hip,
        };
        // Re-apply manual overrides
        self.overrides.apply_to_building(b);
        true
    }

    /// Clears manual overrides for `id` and regenerates it from its procedural seed.
    pub fn reset_building_to_procedural(&mut self, id: UrbanId) -> bool {
        self.overrides.clear_for_id(id);
        if let Some(b) = self.buildings.iter_mut().find(|b| b.id == id) {
            b.locked = false;
        }
        self.regenerate_building(id)
    }

    /// Selectively regenerates a road segment while preserving manual `UrbanOverrideStore` edits (`§7`).
    pub fn regenerate_road_preserving_overrides(&mut self, id: UrbanId) -> bool {
        let Some(r) = self.roads.iter_mut().find(|r| r.id == id) else {
            return false;
        };
        if r.locked {
            return false;
        }
        r.width = 9.0;
        r.lanes = 2;
        r.one_way = false;
        self.overrides.apply_to_road(r);
        true
    }

    /// Selectively regenerates all unlocked buildings/roads in a tile/district without wiping manual overrides (`§7`).
    pub fn regenerate_district_preserving_overrides(&mut self, district_id: UrbanId) -> usize {
        let b_ids: Vec<UrbanId> = self
            .buildings
            .iter()
            .filter(|b| b.district_id == district_id && !b.locked)
            .map(|b| b.id)
            .collect();
        let r_ids: Vec<UrbanId> = self
            .roads
            .iter()
            .filter(|r| !r.locked)
            .map(|r| r.id)
            .collect();
        let mut count = 0usize;
        for id in b_ids {
            if self.regenerate_building(id) {
                count += 1;
            }
        }
        for id in r_ids {
            if self.regenerate_road_preserving_overrides(id) {
                count += 1;
            }
        }
        count
    }

    pub fn save_to_file(&self, path: &std::path::Path) -> anyhow::Result<()> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        std::fs::write(path, serde_json::to_string_pretty(self)?)?;
        Ok(())
    }

    pub fn load_from_file(path: &std::path::Path) -> anyhow::Result<Self> {
        Ok(serde_json::from_str(&std::fs::read_to_string(path)?)?)
    }

    pub fn set_traffic_light_phase(&mut self, id: UrbanId, phase: TrafficLightPhase) -> bool {
        if let Some(tl) = self.traffic_lights.iter_mut().find(|t| t.id == id) {
            tl.current_phase = phase;
            true
        } else {
            false
        }
    }

    pub fn query_nearby_buildings(&self, center: [f32; 3], radius: f32) -> Vec<&UrbanBuildingNode> {
        let r2 = radius * radius;
        self.buildings
            .iter()
            .filter(|b| {
                let dx = b.center[0] - center[0];
                let dz = b.center[2] - center[2];
                dx * dx + dz * dz <= r2
            })
            .collect()
    }

    pub fn query_available_parking(
        &self,
        center: [f32; 3],
        radius: f32,
    ) -> Vec<&UrbanParkingStall> {
        let r2 = radius * radius;
        self.parking_stalls
            .iter()
            .filter(|p| {
                p.state == ParkingStallState::Free && {
                    let dx = p.position[0] - center[0];
                    let dz = p.position[2] - center[2];
                    dx * dx + dz * dz <= r2
                }
            })
            .collect()
    }

    pub fn save_to_json(&self, path: &Path) -> Result<(), String> {
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        std::fs::write(path, json).map_err(|e| e.to_string())
    }

    pub fn load_from_json(path: &Path) -> Result<Self, String> {
        let raw = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        serde_json::from_str(&raw).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_override_preserved_across_regeneration() {
        let mut model = UrbanWorldModel::new();
        let id = model.add_building(UrbanBuildingNode {
            id: 0,
            name: "Building_A".into(),
            district_id: 1,
            block_id: 1,
            center: [10.0, 0.0, 20.0],
            footprint_size: [12.0, 10.0],
            rotation_y: 0.0,
            floors: 3,
            floor_height: 3.2,
            archetype: "Residential".into(),
            wall_color: [0.8, 0.7, 0.6, 1.0],
            trim_color: [0.3, 0.3, 0.3, 1.0],
            roof_style: UrbanRoofStyle::Gable,
            interior_level: 0,
            balconies: vec![],
            windows: vec![],
            locked: false,
            seed: 42,
        });

        assert!(model.set_building_floors(id, 7));
        assert!(model.regenerate_building(id));
        let b = model.buildings.iter().find(|b| b.id == id).unwrap();
        assert_eq!(
            b.floors, 7,
            "Manual floor override must survive regeneration"
        );

        assert!(model.reset_building_to_procedural(id));
        let b = model.buildings.iter().find(|b| b.id == id).unwrap();
        assert_ne!(b.floors, 7, "Reset to procedural must clear override");
    }

    #[test]
    fn test_json_roundtrip_persistence() {
        let mut model = UrbanWorldModel::new();
        let id = model.add_building(UrbanBuildingNode {
            id: 0,
            name: "B_Persist".into(),
            district_id: 1,
            block_id: 1,
            center: [0.0, 0.0, 0.0],
            footprint_size: [8.0, 8.0],
            rotation_y: 0.0,
            floors: 4,
            floor_height: 3.0,
            archetype: "Commercial".into(),
            wall_color: [0.9, 0.9, 0.85, 1.0],
            trim_color: [0.2, 0.2, 0.2, 1.0],
            roof_style: UrbanRoofStyle::Flat,
            interior_level: 1,
            balconies: vec![],
            windows: vec![],
            locked: false,
            seed: 7,
        });
        model.add_balcony_to_building(id, 2, 0, UrbanBalconyStyle::WroughtIron);

        let tmp = std::env::temp_dir().join("urban_world_model_test.json");
        model.save_to_json(&tmp).unwrap();
        let loaded = UrbanWorldModel::load_from_json(&tmp).unwrap();
        let _ = std::fs::remove_file(&tmp);

        assert_eq!(loaded.buildings.len(), 1);
        assert_eq!(loaded.buildings[0].balconies.len(), 1);
        assert_eq!(loaded.buildings[0].floors, 4);
    }

    #[test]
    fn test_1000_buildings_query_performance() {
        let mut model = UrbanWorldModel::new();
        for i in 0..1000u64 {
            model.add_building(UrbanBuildingNode {
                id: 0,
                name: format!("B_{i}"),
                district_id: 1,
                block_id: 1,
                center: [(i % 50) as f32 * 20.0, 0.0, (i / 50) as f32 * 20.0],
                footprint_size: [10.0, 10.0],
                rotation_y: 0.0,
                floors: 3,
                floor_height: 3.2,
                archetype: "Residential".into(),
                wall_color: [0.8, 0.8, 0.8, 1.0],
                trim_color: [0.2, 0.2, 0.2, 1.0],
                roof_style: UrbanRoofStyle::Flat,
                interior_level: 0,
                balconies: vec![],
                windows: vec![],
                locked: false,
                seed: i,
            });
        }
        let start = std::time::Instant::now();
        let nearby = model.query_nearby_buildings([100.0, 0.0, 100.0], 60.0);
        let elapsed = start.elapsed();
        assert!(!nearby.is_empty());
        assert!(
            elapsed.as_millis() < 50,
            "1000-building query took {:?}",
            elapsed
        );
    }
}
