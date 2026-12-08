//! Reusable Prefab System (save/load entity templates & spawn instances in 1 click).

use crate::world::{Entity, EntityId, Transform, World};
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Prefab {
    pub name: String,
    pub category: String,
    pub entities: Vec<Entity>,
}

impl Prefab {
    pub fn from_entity(name: impl Into<String>, category: impl Into<String>, entity: &Entity) -> Self {
        let mut e = entity.clone();
        e.transform.position = Vec3::ZERO;
        Self {
            name: name.into(),
            category: category.into(),
            entities: vec![e],
        }
    }

    pub fn spawn_into(&self, world: &mut World, origin: Vec3) -> Vec<EntityId> {
        let mut spawned = Vec::with_capacity(self.entities.len());
        let suffix = world.entities.len();
        for (i, template) in self.entities.iter().enumerate() {
            let mut inst = template.clone();
            inst.id = Uuid::new_v4();
            inst.name = format!("{}_{}_{}", self.name, suffix, i);
            inst.transform = Transform {
                position: origin + template.transform.position,
                rotation: template.transform.rotation,
                scale: template.transform.scale,
            };
            inst.tags.insert("PrefabInstance".into());
            spawned.push(world.spawn(inst));
        }
        spawned
    }

    pub fn save_to_file(&self, path: &Path) -> anyhow::Result<()> {
        if let Some(p) = path.parent() {
            if !p.as_os_str().is_empty() {
                std::fs::create_dir_all(p)?;
            }
        }
        std::fs::write(path, serde_json::to_string_pretty(self)?)?;
        Ok(())
    }

    pub fn load_from_file(path: &Path) -> anyhow::Result<Self> {
        Ok(serde_json::from_str(&std::fs::read_to_string(path)?)?)
    }
}

#[derive(Default)]
pub struct PrefabLibrary {
    pub prefabs: HashMap<String, Prefab>,
}

impl PrefabLibrary {
    pub fn with_defaults() -> Self {
        let mut lib = Self::default();
        lib.insert(Prefab::from_entity(
            "PF_UrbanStreetLamp",
            "City",
            &Entity::new("StreetLamp")
                .with_transform(Transform {
                    position: Vec3::ZERO,
                    rotation: glam::Quat::IDENTITY,
                    scale: Vec3::new(0.25, 4.0, 0.25),
                })
                .with_mesh("cube", "iron")
                .with_tag("CityProp"),
        ));
        lib.insert(Prefab::from_entity(
            "PF_WoodenCrate",
            "Props",
            &Entity::new("WoodenCrate")
                .with_mesh("cube", "wood")
                .with_tag("Prop"),
        ));
        lib.insert(Prefab::from_entity(
            "PF_MetalBarrel",
            "Props",
            &Entity::new("MetalBarrel")
                .with_transform(Transform {
                    position: Vec3::ZERO,
                    rotation: glam::Quat::IDENTITY,
                    scale: Vec3::new(0.7, 1.2, 0.7),
                })
                .with_mesh("sphere", "metal")
                .with_tag("Prop"),
        ));
        lib
    }

    pub fn get(&self, name: &str) -> Option<&Prefab> {
        self.prefabs.get(name).or_else(|| match name {
            "PF_StreetLamp_Palermo" => self.prefabs.get("PF_UrbanStreetLamp"),
            "PF_HorrorCrate" => self.prefabs.get("PF_WoodenCrate"),
            _ => None,
        })
    }

    pub fn insert(&mut self, prefab: Prefab) {
        self.prefabs.insert(prefab.name.clone(), prefab);
    }

    pub fn list(&self) -> Vec<&Prefab> {
        let mut v: Vec<_> = self.prefabs.values().collect();
        v.sort_by(|a, b| a.name.cmp(&b.name));
        v
    }
}
