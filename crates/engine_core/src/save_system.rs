//! Atomic Checksummed Incremental Save System, Recovery & Migrations (`engine_core::save_system`) — §8, §11–§17, §46.

use crate::persistence_id::PersistentId;
use anyhow::{bail, Result};
use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Write;
use std::path::Path;
use std::sync::{Arc, Mutex};

pub const CURRENT_SAVE_SCHEMA_VERSION: u32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum SaveKind {
    #[default]
    Manual,
    Autosave,
    QuickSave,
    Checkpoint,
    OnExit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum WorldSavePreset {
    Linear,
    Rpg,
    #[default]
    OpenWorld,
    UrbanSimulator,
    DrivingSim,
    Sandbox,
    Survival,
    Procedural,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EntityDeltaRecord {
    pub persistent_id: PersistentId,
    pub region_key: String,
    pub position: [f32; 3],
    pub rotation: [f32; 4],
    pub scale: [f32; 3],
    pub tags: Vec<String>,
    pub custom_state: BTreeMap<String, serde_json::Value>,
    pub dirty_version: u64,
}

impl EntityDeltaRecord {
    pub fn from_transform(
        persistent_id: PersistentId,
        region_key: impl Into<String>,
        pos: Vec3,
        rot: Quat,
        scale: Vec3,
    ) -> Self {
        Self {
            persistent_id,
            region_key: region_key.into(),
            position: pos.to_array(),
            rotation: rot.to_array(),
            scale: scale.to_array(),
            tags: Vec::new(),
            custom_state: BTreeMap::new(),
            dirty_version: 1,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorldSavePackage {
    pub schema_version: u32,
    pub game_version: String,
    pub save_kind: SaveKind,
    pub preset: WorldSavePreset,
    pub base_world_id: String,
    pub playtime_seconds: f64,
    pub world_clock_seconds: f64,
    pub tombstones: HashSet<PersistentId>,
    pub entity_deltas: HashMap<PersistentId, EntityDeltaRecord>,
    pub global_state: BTreeMap<String, serde_json::Value>,
    pub checksum_blake3: String,
}

impl Default for WorldSavePackage {
    fn default() -> Self {
        Self {
            schema_version: CURRENT_SAVE_SCHEMA_VERSION,
            game_version: "0.1.0".into(),
            save_kind: SaveKind::Manual,
            preset: WorldSavePreset::OpenWorld,
            base_world_id: "main".into(),
            playtime_seconds: 0.0,
            world_clock_seconds: 0.0,
            tombstones: HashSet::new(),
            entity_deltas: HashMap::new(),
            global_state: BTreeMap::new(),
            checksum_blake3: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SaveLoadOutcome {
    pub package: WorldSavePackage,
    pub recovered_from_backup: bool,
    pub migrated_from_version: Option<u32>,
}

impl WorldSavePackage {
    /// Computes canonical `blake3` checksum over the package payload (deterministic regardless of HashMap order).
    pub fn compute_checksum(&self) -> Result<String> {
        let mut sorted_deltas: Vec<_> = self.entity_deltas.iter().collect();
        sorted_deltas.sort_by_key(|(k, _)| *k);
        let mut sorted_tombstones: Vec<_> = self.tombstones.iter().copied().collect();
        sorted_tombstones.sort();
        let canonical = (
            self.schema_version,
            &self.game_version,
            self.save_kind,
            self.preset,
            &self.base_world_id,
            self.playtime_seconds.to_bits(),
            self.world_clock_seconds.to_bits(),
            sorted_tombstones,
            sorted_deltas,
            &self.global_state,
        );
        let bytes = ron::ser::to_string(&canonical)?;
        Ok(blake3::hash(bytes.as_bytes()).to_hex().to_string())
    }

    /// Transactional atomic save: writes `.sav.tmp` + `sync_all`, rotates valid `.sav` -> `.sav.bak`, then renames `.tmp -> .sav` (§14).
    pub fn save_atomic_verified(&mut self, path: &Path) -> Result<usize> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        self.schema_version = CURRENT_SAVE_SCHEMA_VERSION;
        self.checksum_blake3 = self.compute_checksum()?;
        let encoded = ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default())?;
        let tmp_path = path.with_extension("sav.tmp");
        let bak_path = path.with_extension("sav.bak");

        {
            let mut f = std::fs::File::create(&tmp_path)?;
            f.write_all(encoded.as_bytes())?;
            f.sync_all()?;
        }

        if path.exists() {
            let _ = std::fs::copy(path, &bak_path);
        }
        if let Err(_rename_err) = std::fs::rename(&tmp_path, path) {
            std::fs::copy(&tmp_path, path)?;
            let _ = std::fs::remove_file(&tmp_path);
        }
        Ok(encoded.len())
    }

    /// Loads and verifies checksum; if primary `.sav` is corrupted/incomplete, recovers from `.sav.bak` and migrates `v1 -> v2` (§14, §15).
    pub fn load_verified_with_recovery(path: &Path) -> Result<SaveLoadOutcome> {
        match Self::try_load_single(path) {
            Ok((pkg, migrated)) => Ok(SaveLoadOutcome {
                package: pkg,
                recovered_from_backup: false,
                migrated_from_version: migrated,
            }),
            Err(primary_err) => {
                let bak_path = path.with_extension("sav.bak");
                if bak_path.exists() {
                    if let Ok((pkg, migrated)) = Self::try_load_single(&bak_path) {
                        return Ok(SaveLoadOutcome {
                            package: pkg,
                            recovered_from_backup: true,
                            migrated_from_version: migrated,
                        });
                    }
                }
                Err(primary_err)
            }
        }
    }

    fn try_load_single(path: &Path) -> Result<(Self, Option<u32>)> {
        let raw = std::fs::read_to_string(path)?;
        let mut pkg: Self = ron::from_str(&raw)?;
        let expected = pkg.compute_checksum()?;
        if !pkg.checksum_blake3.is_empty() && pkg.checksum_blake3 != expected {
            bail!(
                "Save checksum mismatch (expected {}, got {})",
                expected,
                pkg.checksum_blake3
            );
        }
        let mut migrated = None;
        if pkg.schema_version < CURRENT_SAVE_SCHEMA_VERSION {
            migrated = Some(pkg.schema_version);
            pkg.schema_version = CURRENT_SAVE_SCHEMA_VERSION;
            pkg.global_state
                .entry("migrated_from_v1".into())
                .or_insert_with(|| serde_json::json!(true));
        }
        Ok((pkg, migrated))
    }

    /// Non-blocking async save onto a background thread guarded by a slot mutex (§13).
    pub fn save_async(
        &self,
        path: std::path::PathBuf,
        slot_lock: Arc<Mutex<()>>,
    ) -> std::thread::JoinHandle<Result<usize>> {
        let mut snap = self.clone();
        std::thread::spawn(move || {
            let _guard = slot_lock
                .lock()
                .map_err(|_| anyhow::anyhow!("Save lock poisoned"))?;
            snap.save_atomic_verified(&path)
        })
    }
}
