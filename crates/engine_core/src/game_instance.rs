//! UE5-Style Global `GameInstance` Singleton & `GameInstanceSubsystem` Store (`engine_core::game_instance`).
//! Persists all global variables (Bool, Int, Float, String, Vec3, Struct, Array, etc.) across every
//! `OpenLevel` / map transition, with atomic JSON disk persistence (`Saved/global_game_instance.json`).

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;

/// Global Singleton instance that survives every level/scene change.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct GlobalGameInstance {
    /// Active Blueprint/Class name selected in Project Settings -> Maps & Modes.
    pub class_name: String,
    /// Persistent global variables of any JSON-serializable type (Bool, Int, Float, String, Vec3, Struct...).
    pub variables: BTreeMap<String, Value>,
    /// Modular GameInstanceSubsystems: `SubsystemName -> (Key -> Value)`.
    pub subsystems: BTreeMap<String, BTreeMap<String, Value>>,
    /// Number of completed `OpenLevel` / map transitions in this session.
    pub travel_count: u64,
    /// Previous level name before the last transition.
    pub previous_level: String,
    /// Current active level name.
    pub current_level: String,
    /// Recent level travel audit trail (capped at 32 entries).
    pub travel_history: Vec<String>,
}

impl Default for GlobalGameInstance {
    fn default() -> Self {
        Self {
            class_name: "GI_GlobalGameInstance".into(),
            variables: BTreeMap::new(),
            subsystems: BTreeMap::new(),
            travel_count: 0,
            previous_level: String::new(),
            current_level: String::new(),
            travel_history: Vec::new(),
        }
    }
}

impl GlobalGameInstance {
    pub fn set_var(&mut self, key: impl Into<String>, value: Value) {
        self.variables.insert(key.into(), value);
    }

    pub fn get_var(&self, key: &str) -> Option<&Value> {
        self.variables.get(key)
    }

    pub fn remove_var(&mut self, key: &str) -> Option<Value> {
        self.variables.remove(key)
    }

    pub fn set_subsystem_var(
        &mut self,
        subsystem: impl Into<String>,
        key: impl Into<String>,
        value: Value,
    ) {
        self.subsystems
            .entry(subsystem.into())
            .or_default()
            .insert(key.into(), value);
    }

    pub fn get_subsystem_var(&self, subsystem: &str, key: &str) -> Option<&Value> {
        self.subsystems.get(subsystem)?.get(key)
    }

    /// Seeds default variables from a GameInstance Blueprint without overwriting existing runtime values.
    pub fn seed_defaults_if_missing(
        &mut self,
        class_name: &str,
        defaults: impl IntoIterator<Item = (String, Value)>,
    ) {
        if !class_name.trim().is_empty() {
            self.class_name = class_name.to_string();
        }
        for (k, v) in defaults {
            self.variables.entry(k).or_insert(v);
        }
    }

    /// Records a map transition while keeping 100% of `variables` and `subsystems` intact!
    pub fn record_level_travel(&mut self, from_level: &str, to_level: &str) {
        self.previous_level = from_level.to_string();
        self.current_level = to_level.to_string();
        self.travel_count += 1;
        self.travel_history.push(format!(
            "#{} {} -> {}",
            self.travel_count, from_level, to_level
        ));
        if self.travel_history.len() > 32 {
            self.travel_history.remove(0);
        }
    }

    /// Saves the Global GameInstance atomically to disk (`Saved/global_game_instance.json`).
    pub fn save_to_file(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, &json).map_err(|e| e.to_string())?;
        let _ = std::fs::remove_file(path);
        std::fs::rename(&tmp, path).map_err(|e| e.to_string())
    }

    /// Loads a persisted Global GameInstance from disk if present.
    pub fn load_from_file(path: &Path) -> Option<Self> {
        let raw = std::fs::read_to_string(path).ok()?;
        serde_json::from_str(&raw).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn test_game_instance_persists_across_level_travel_and_disk() {
        let mut gi = GlobalGameInstance::default();
        gi.set_var("PlayerScore", json!(4200));
        gi.set_var("HasMasterKey", json!(true));
        gi.set_var("PlayerName", json!("Jill"));
        gi.set_var("LastPos", json!([1.5, 0.0, -4.2]));
        gi.set_subsystem_var("SaveSubsystem", "InkRibbons", json!(3));

        // Simulate travelling across 2 maps
        gi.record_level_travel("Mansion_F1", "Mansion_F2");
        gi.record_level_travel("Mansion_F2", "Courtyard");

        assert_eq!(gi.travel_count, 2);
        assert_eq!(gi.previous_level, "Mansion_F2");
        assert_eq!(gi.current_level, "Courtyard");
        assert_eq!(gi.get_var("PlayerScore"), Some(&json!(4200)));
        assert_eq!(gi.get_var("HasMasterKey"), Some(&json!(true)));
        assert_eq!(
            gi.get_subsystem_var("SaveSubsystem", "InkRibbons"),
            Some(&json!(3))
        );

        // Verify atomic disk round-trip
        let tmp_path = std::env::temp_dir().join("test_global_gi_persist.json");
        gi.save_to_file(&tmp_path).expect("save GI");
        let loaded = GlobalGameInstance::load_from_file(&tmp_path).expect("load GI");
        let _ = std::fs::remove_file(&tmp_path);
        assert_eq!(loaded.get_var("PlayerScore"), Some(&json!(4200)));
        assert_eq!(
            loaded.get_subsystem_var("SaveSubsystem", "InkRibbons"),
            Some(&json!(3))
        );
        assert_eq!(loaded.travel_count, 2);
    }
}
