//! Unified Level Design, Gameplay, Audio, Weather & Interior Volumes (`engine_world::volumes`).
//!
//! Covers §38 (Room Volumes, Portals, Weather Exclusion) and §39 (Trigger, Physics, Audio, Weather,
//! Navigation, Damage, Water, PostProcess, Lighting, Streaming, Spawn, CameraZone, Checkpoint, Teleport).

use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum VolumeKind {
    Trigger,
    Physics,
    AudioRoom,
    WeatherExclusion,
    Navigation,
    Damage,
    Water,
    PostProcess,
    Lighting,
    Streaming,
    Spawn,
    Interaction,
    CameraZone,
    Checkpoint,
    Teleport,
    Portal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorldVolume {
    pub name: String,
    pub kind: VolumeKind,
    pub priority: i32,
    pub min: Vec3,
    pub max: Vec3,
    pub enabled: bool,
    /// Extensible key-value properties (e.g. `damage_per_sec`, `reverb_preset`, `target_pos`).
    pub properties: HashMap<String, String>,
}

impl WorldVolume {
    pub fn aabb(name: impl Into<String>, kind: VolumeKind, min: Vec3, max: Vec3) -> Self {
        Self {
            name: name.into(),
            kind,
            priority: 0,
            min: min.min(max),
            max: min.max(max),
            enabled: true,
            properties: HashMap::new(),
        }
    }

    pub fn with_priority(mut self, priority: i32) -> Self {
        self.priority = priority;
        self
    }

    pub fn with_prop(mut self, k: impl Into<String>, v: impl Into<String>) -> Self {
        self.properties.insert(k.into(), v.into());
        self
    }

    pub fn contains(&self, p: Vec3) -> bool {
        self.enabled
            && p.x >= self.min.x
            && p.x <= self.max.x
            && p.y >= self.min.y
            && p.y <= self.max.y
            && p.z >= self.min.z
            && p.z <= self.max.z
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WorldVolumeRegistry {
    pub volumes: Vec<WorldVolume>,
}

impl WorldVolumeRegistry {
    pub fn add(&mut self, vol: WorldVolume) {
        self.volumes.push(vol);
    }

    pub fn volumes_at(&self, pos: Vec3) -> Vec<&WorldVolume> {
        let mut hits: Vec<&WorldVolume> = self.volumes.iter().filter(|v| v.contains(pos)).collect();
        hits.sort_by_key(|a| std::cmp::Reverse(a.priority));
        hits
    }

    pub fn highest_priority_of(&self, pos: Vec3, kind: VolumeKind) -> Option<&WorldVolume> {
        self.volumes
            .iter()
            .filter(|v| v.kind == kind && v.contains(pos))
            .max_by_key(|v| v.priority)
    }

    pub fn is_sheltered_from_weather(&self, pos: Vec3) -> bool {
        self.highest_priority_of(pos, VolumeKind::WeatherExclusion)
            .is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_world_volume_priority_and_weather_exclusion() {
        let mut reg = WorldVolumeRegistry::default();
        reg.add(
            WorldVolume::aabb(
                "Hallway_Audio",
                VolumeKind::AudioRoom,
                Vec3::new(-5.0, 0.0, -5.0),
                Vec3::new(5.0, 4.0, 5.0),
            )
            .with_priority(1)
            .with_prop("reverb", "stone_hall"),
        );
        reg.add(
            WorldVolume::aabb(
                "Inner_SafeRoom",
                VolumeKind::AudioRoom,
                Vec3::new(-2.0, 0.0, -2.0),
                Vec3::new(2.0, 3.0, 2.0),
            )
            .with_priority(5)
            .with_prop("reverb", "small_wood_room"),
        );
        reg.add(WorldVolume::aabb(
            "Interior_Shelter",
            VolumeKind::WeatherExclusion,
            Vec3::new(-5.0, 0.0, -5.0),
            Vec3::new(5.0, 4.0, 5.0),
        ));

        let best = reg
            .highest_priority_of(Vec3::new(0.0, 1.5, 0.0), VolumeKind::AudioRoom)
            .unwrap();
        assert_eq!(best.name, "Inner_SafeRoom");
        assert!(reg.is_sheltered_from_weather(Vec3::new(0.0, 1.5, 0.0)));
        assert!(!reg.is_sheltered_from_weather(Vec3::new(15.0, 1.5, 0.0)));
    }
}
