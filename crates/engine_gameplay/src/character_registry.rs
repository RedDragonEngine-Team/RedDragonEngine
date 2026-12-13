//! Mandato 52 (`WS03`) — Canonical Data-Driven Character Registry.
//!
//! Separates `character_id`, `display_name`, `role`, `model_asset`, `skeleton_profile`,
//! `animation_profile`, `faction_id`, `combat_profile`, `dialogue_id`, `ai_profile`,
//! `initial_equipment`, and `spawn_config` so game projects remain 100% data-driven
//! (including future unspawned band/roster slots with `available = false`).

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum CharacterRole {
    Protagonist,
    Companion,
    Boss,
    Enemy,
    #[default]
    Civilian,
    FutureSlot,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CharacterSpawnSpec {
    pub area_id: String,
    pub count_min: u32,
    pub count_max: u32,
    pub default_position: [f32; 3],
    pub respawnable: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CharacterRegistryEntry {
    pub character_id: String,
    pub display_name: String,
    pub role: CharacterRole,
    /// When `false`, the slot is reserved for future production assets and never spawned.
    pub available: bool,
    #[serde(default)]
    pub model_asset: Option<String>,
    /// Optional welded-edge weight smoothing on the derived NPC mesh only.
    #[serde(default)]
    pub skin_smoothing_passes: u8,
    #[serde(default = "default_target_height")]
    pub target_height_m: f32,
    #[serde(default = "default_capsule_radius")]
    pub capsule_radius_m: f32,
    #[serde(default)]
    pub skeleton_profile: String,
    #[serde(default)]
    pub animation_profile: String,
    #[serde(default)]
    pub faction_id: String,
    #[serde(default)]
    pub combat_profile: Option<String>,
    #[serde(default)]
    pub dialogue_id: Option<String>,
    #[serde(default)]
    pub ai_profile: Option<String>,
    /// Protagonist must keep this empty when spawning unarmed until acquiring weapons in-world.
    #[serde(default)]
    pub initial_equipment: Vec<String>,
    #[serde(default)]
    pub spawn_config: CharacterSpawnSpec,
}

fn default_target_height() -> f32 {
    1.80
}
fn default_capsule_radius() -> f32 {
    0.36
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CharacterRegistryAsset {
    #[serde(default = "default_schema_v1")]
    pub schema_version: u32,
    #[serde(default)]
    pub entries: Vec<CharacterRegistryEntry>,
    #[serde(skip)]
    by_id: HashMap<String, usize>,
}

fn default_schema_v1() -> u32 {
    1
}

impl CharacterRegistryAsset {
    pub fn load_from_project_dir(project_dir: &Path) -> Self {
        let candidates = [
            project_dir.join("Content/Data/Characters/character_registry.json"),
            project_dir.join("Content/Data/character_registry.json"),
        ];
        for path in candidates {
            if path.is_file() {
                if let Ok(raw) = std::fs::read_to_string(&path) {
                    if let Ok(mut parsed) = serde_json::from_str::<Self>(&raw) {
                        parsed.rebuild_index();
                        return parsed;
                    }
                }
            }
        }
        Self::default()
    }

    pub fn rebuild_index(&mut self) {
        self.by_id.clear();
        for (idx, e) in self.entries.iter().enumerate() {
            self.by_id.insert(e.character_id.clone(), idx);
        }
    }

    pub fn get(&self, character_id: &str) -> Option<&CharacterRegistryEntry> {
        self.by_id
            .get(character_id)
            .and_then(|&idx| self.entries.get(idx))
    }

    pub fn available_entries(&self) -> impl Iterator<Item = &CharacterRegistryEntry> {
        self.entries
            .iter()
            .filter(|e| e.available && e.model_asset.is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_filters_future_unspawned_slots_and_preserves_unarmed_protagonist() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../projects")
            .join(["Metallari", "VsTruzzi"].concat());
        let reg = CharacterRegistryAsset::load_from_project_dir(&dir);
        assert!(
            reg.entries.len() >= 9,
            "Expected all 9 canonical registry entries, got {}",
            reg.entries.len()
        );
        let active_ids: Vec<&str> = reg
            .available_entries()
            .map(|e| e.character_id.as_str())
            .collect();
        assert_eq!(active_ids.len(), 9, "All 9 canonical characters must be active (M54 WS02)");
        assert!(active_ids.contains(&"mvt.protagonist"));
        assert!(active_ids.contains(&"band.andrea"));
        assert!(active_ids.contains(&"band.davide"));
        assert!(active_ids.contains(&"band.salvatore"));

        // Verify exact WS02 band identities
        assert_eq!(
            reg.get("band.andrea").and_then(|e| e.model_asset.as_deref()),
            Some("Content/Characters/Band/Band_Chitarrista.glb")
        );
        assert_eq!(
            reg.get("band.davide").and_then(|e| e.model_asset.as_deref()),
            Some("Content/Characters/Band/Band_Bassista.glb")
        );
        assert_eq!(
            reg.get("band.salvatore").and_then(|e| e.model_asset.as_deref()),
            Some("Content/Characters/Band/Band_Batterista.glb")
        );

        let lorenzo = reg.get("mvt.protagonist").expect("Protagonist slot");
        assert!(lorenzo.display_name.contains("Lorenzo"));
        assert!(
            lorenzo.initial_equipment.is_empty(),
            "Protagonist MUST spawn unarmed with empty initial_equipment!"
        );
    }
}
