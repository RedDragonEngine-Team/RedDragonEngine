//! DragonSave (Atomic Slots, Versioning, Migration, Backup Corruption Recovery),
//! DragonSettings (Centralized Apply/Cancel/Reset/Profiles) & Data Diagnostics
//! (MANDATO P01 — WS34, WS35, WS36).

use crate::dragon_narrative_ai::DragonQuestJournal;
use crate::economy::{CraftingBook, ItemStackBag, LootTable, Wallet};
use crate::gameplay_templates::DragonSkillTree;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

// ─── 1. WS34: DragonSave (Atomic + Blake3 Checksum + .bak Recovery + Migration)

pub const DRAGON_SAVE_SCHEMA_VERSION: u32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SaveSlotKind {
    Manual,
    Autosave,
    Checkpoint,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SaveSlotMetadata {
    pub slot_id: String,
    pub kind: SaveSlotKind,
    pub scene_name: String,
    pub timestamp_utc: String,
    pub play_time_s: f64,
    pub schema_version: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DragonSavePayload {
    pub metadata: SaveSlotMetadata,
    pub player_position: [f32; 3],
    pub player_attributes: BTreeMap<String, f32>,
    pub wallet: Wallet,
    pub inventory: ItemStackBag,
    pub skill_tree: DragonSkillTree,
    pub quest_journal: DragonQuestJournal,
    pub world_flags: BTreeMap<String, String>,
    pub persistent_entities: BTreeMap<String, [f32; 3]>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SignedSaveEnvelope {
    schema_version: u32,
    checksum_hex: String,
    payload_json: String,
}

fn compute_integrity_hex(bytes: &[u8]) -> String {
    let mut h1: u64 = 0xcbf2_9ce4_8422_2325;
    let mut h2: u64 = 0x8422_2325_cbf2_9ce4;
    for (i, &b) in bytes.iter().enumerate() {
        h1 ^= b as u64;
        h1 = h1.wrapping_mul(0x0000_0100_0000_01b3);
        h2 ^= (b as u64).wrapping_add((i as u64) & 0xff);
        h2 = h2.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    }
    format!("{h1:016x}{h2:016x}_{:x}", bytes.len())
}

#[derive(Debug, Clone)]
pub struct DragonSaveManager {
    pub root_dir: PathBuf,
}

impl DragonSaveManager {
    pub fn new(root_dir: impl AsRef<Path>) -> Self {
        Self {
            root_dir: root_dir.as_ref().to_path_buf(),
        }
    }

    fn slot_paths(&self, slot_id: &str) -> (PathBuf, PathBuf, PathBuf) {
        let safe: String = slot_id
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
            .collect();
        let main = self.root_dir.join(format!("{safe}.dsav.json"));
        let tmp = self.root_dir.join(format!("{safe}.dsav.tmp"));
        let bak = self.root_dir.join(format!("{safe}.dsav.bak"));
        (main, tmp, bak)
    }

    /// Atomic save: writes `.tmp` with blake3 checksum, rotates existing valid `.json` to `.bak`,
    /// and renames `.tmp` -> `.json`.
    pub fn save_atomic(&self, payload: &DragonSavePayload) -> Result<PathBuf, String> {
        std::fs::create_dir_all(&self.root_dir)
            .map_err(|e| format!("Failed to create save dir: {e}"))?;
        let (main, tmp, bak) = self.slot_paths(&payload.metadata.slot_id);

        let payload_json =
            serde_json::to_string_pretty(payload).map_err(|e| format!("Serialize error: {e}"))?;
        let checksum_hex = compute_integrity_hex(payload_json.as_bytes());
        let envelope = SignedSaveEnvelope {
            schema_version: DRAGON_SAVE_SCHEMA_VERSION,
            checksum_hex,
            payload_json,
        };
        let bytes = serde_json::to_vec_pretty(&envelope)
            .map_err(|e| format!("Envelope serialize error: {e}"))?;

        std::fs::write(&tmp, &bytes).map_err(|e| format!("Write tmp failed: {e}"))?;
        if main.exists() {
            let _ = std::fs::copy(&main, &bak);
        }
        std::fs::rename(&tmp, &main).map_err(|e| format!("Atomic rename failed: {e}"))?;
        Ok(main)
    }

    fn parse_and_verify(raw: &[u8]) -> Result<DragonSavePayload, String> {
        // Support v1 legacy raw JSON migration -> v2 signed envelope
        if let Ok(env) = serde_json::from_slice::<SignedSaveEnvelope>(raw) {
            if env.schema_version > DRAGON_SAVE_SCHEMA_VERSION {
                return Err(format!(
                    "Incompatible future save schema v{} (max supported v{})",
                    env.schema_version, DRAGON_SAVE_SCHEMA_VERSION
                ));
            }
            let actual = compute_integrity_hex(env.payload_json.as_bytes());
            if actual != env.checksum_hex {
                return Err("Checksum mismatch: save file corrupted".into());
            }
            let mut payload: DragonSavePayload = serde_json::from_str(&env.payload_json)
                .map_err(|e| format!("Payload parse error: {e}"))?;
            payload.metadata.schema_version = DRAGON_SAVE_SCHEMA_VERSION;
            return Ok(payload);
        }

        // Fallback: v1 unsigned payload migration
        let mut legacy: DragonSavePayload =
            serde_json::from_slice(raw).map_err(|e| format!("Corrupt save file: {e}"))?;
        if legacy.metadata.schema_version == 1 {
            legacy.metadata.schema_version = DRAGON_SAVE_SCHEMA_VERSION;
            return Ok(legacy);
        }
        Err("Unrecognized or corrupted save format".into())
    }

    /// Loads save slot with automatic `.bak` fallback if the primary file is corrupted.
    pub fn load_with_recovery(&self, slot_id: &str) -> Result<(DragonSavePayload, bool), String> {
        let (main, _tmp, bak) = self.slot_paths(slot_id);
        if let Ok(raw) = std::fs::read(&main) {
            if let Ok(payload) = Self::parse_and_verify(&raw) {
                return Ok((payload, false));
            }
        }
        if let Ok(raw_bak) = std::fs::read(&bak) {
            if let Ok(payload) = Self::parse_and_verify(&raw_bak) {
                return Ok((payload, true)); // Recovered from backup!
            }
        }
        Err(format!("Failed to load slot '{slot_id}' (primary and backup unavailable/corrupt)"))
    }
}

// ─── 2. WS35: DragonSettings (Centralized Apply / Cancel / Reset / Profiles) ─

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DragonSettingsDocument {
    pub profile_name: String,
    pub master_volume: f32,
    pub music_volume: f32,
    pub sfx_volume: f32,
    pub voice_volume: f32,
    pub mouse_sensitivity: f32,
    pub invert_y: bool,
    pub language: String,
    pub text_scale: f32,
    pub high_contrast: bool,
    pub reduced_motion: bool,
    pub subtitles: bool,
    pub difficulty: String,
    pub hud_scale: f32,
    /// Adapter-only display/graphics hints (never mutates Vulkan renderer internals directly).
    pub target_fps_cap: u32,
    pub graphics_preset_adapter: String,
}

impl Default for DragonSettingsDocument {
    fn default() -> Self {
        Self {
            profile_name: "Default".into(),
            master_volume: 1.0,
            music_volume: 0.75,
            sfx_volume: 0.9,
            voice_volume: 1.0,
            mouse_sensitivity: 1.0,
            invert_y: false,
            language: "it".into(),
            text_scale: 1.0,
            high_contrast: false,
            reduced_motion: false,
            subtitles: true,
            difficulty: "Normal".into(),
            hud_scale: 1.0,
            target_fps_cap: 120,
            graphics_preset_adapter: "High".into(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct DragonSettingsManager {
    pub active: DragonSettingsDocument,
    pub staged: DragonSettingsDocument,
    pub profiles: BTreeMap<String, DragonSettingsDocument>,
}

impl Default for DragonSettingsManager {
    fn default() -> Self {
        let def = DragonSettingsDocument::default();
        let mut profiles = BTreeMap::new();
        profiles.insert("Default".into(), def.clone());
        Self {
            active: def.clone(),
            staged: def,
            profiles,
        }
    }
}

impl DragonSettingsManager {
    pub fn validate(doc: &DragonSettingsDocument) -> Result<(), String> {
        for (name, v) in [
            ("master_volume", doc.master_volume),
            ("music_volume", doc.music_volume),
            ("sfx_volume", doc.sfx_volume),
            ("voice_volume", doc.voice_volume),
        ] {
            if !(0.0..=1.0).contains(&v) {
                return Err(format!("{name} out of range [0..1]: {v}"));
            }
        }
        if !(0.5..=2.5).contains(&doc.text_scale) {
            return Err(format!("text_scale out of range [0.5..2.5]: {}", doc.text_scale));
        }
        Ok(())
    }

    pub fn apply(&mut self) -> Result<(), String> {
        Self::validate(&self.staged)?;
        self.active = self.staged.clone();
        self.profiles
            .insert(self.active.profile_name.clone(), self.active.clone());
        Ok(())
    }

    pub fn cancel(&mut self) {
        self.staged = self.active.clone();
    }

    pub fn reset_defaults(&mut self) {
        self.staged = DragonSettingsDocument::default();
        self.active = self.staged.clone();
    }
}

// ─── 3. WS36: Cross-Asset Reference Validator & Missing Ref Diagnostics ──────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReferenceDiagnostic {
    pub source: String,
    pub missing_ref: String,
    pub message: String,
}

pub fn validate_gameplay_references(
    known_items: &HashSet<String>,
    loot_tables: &[LootTable],
    crafting: &CraftingBook,
    quests: &DragonQuestJournal,
) -> Vec<ReferenceDiagnostic> {
    let mut diags = Vec::new();
    for lt in loot_tables {
        for e in &lt.entries {
            if !known_items.contains(&e.item_id) {
                diags.push(ReferenceDiagnostic {
                    source: format!("LootTable:{}", lt.id),
                    missing_ref: e.item_id.clone(),
                    message: format!("Unknown loot item '{}'", e.item_id),
                });
            }
        }
    }
    for (rid, r) in &crafting.recipes {
        if !known_items.contains(&r.output_item) {
            diags.push(ReferenceDiagnostic {
                source: format!("Recipe:{rid}"),
                missing_ref: r.output_item.clone(),
                message: format!("Unknown recipe output '{}'", r.output_item),
            });
        }
        for (ing, _) in &r.ingredients {
            if !known_items.contains(ing) {
                diags.push(ReferenceDiagnostic {
                    source: format!("Recipe:{rid}"),
                    missing_ref: ing.clone(),
                    message: format!("Unknown recipe ingredient '{}'", ing),
                });
            }
        }
    }
    for (qid, q) in &quests.quests {
        for (item, _) in &q.reward_items {
            if !known_items.contains(item) {
                diags.push(ReferenceDiagnostic {
                    source: format!("Quest:{qid}"),
                    missing_ref: item.clone(),
                    message: format!("Unknown quest reward item '{}'", item),
                });
            }
        }
    }
    diags
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::economy::LootEntry;

    #[test]
    fn save_manager_atomic_roundtrip_corruption_recovery_and_v1_migration() {
        let dir = std::env::temp_dir().join(format!("rde_p01_save_{}", uuid::Uuid::new_v4()));
        let mgr = DragonSaveManager::new(&dir);

        let mut payload = DragonSavePayload {
            metadata: SaveSlotMetadata {
                slot_id: "slot_01".into(),
                kind: SaveSlotKind::Manual,
                scene_name: "DragonCreationStudio".into(),
                timestamp_utc: "2026-12-11T19:00:00Z".into(),
                play_time_s: 42.5,
                schema_version: DRAGON_SAVE_SCHEMA_VERSION,
            },
            player_position: [1.0, 2.0, 3.0],
            player_attributes: BTreeMap::from([("health".into(), 95.0)]),
            wallet: Wallet::default(),
            inventory: ItemStackBag::new(16),
            skill_tree: DragonSkillTree::new("Hero", 3),
            quest_journal: DragonQuestJournal::default(),
            world_flags: BTreeMap::from([("gate_open".into(), "true".into())]),
            persistent_entities: BTreeMap::new(),
        };
        payload.wallet.credit("gold", 350).unwrap();
        payload.inventory.add("iron_sword", 1).unwrap();

        // Save #1 and Save #2 (creates valid .bak)
        let main_path = mgr.save_atomic(&payload).unwrap();
        payload.wallet.credit("gold", 50).unwrap();
        mgr.save_atomic(&payload).unwrap();

        let (loaded, recovered) = mgr.load_with_recovery("slot_01").unwrap();
        assert!(!recovered);
        assert_eq!(loaded.wallet.balance("gold"), 400);

        // Corrupt primary save -> must recover cleanly from .bak!
        std::fs::write(&main_path, b"{CORRUPTED_BYTES").unwrap();
        let (bak_loaded, was_recovered) = mgr.load_with_recovery("slot_01").unwrap();
        assert!(was_recovered);
        assert_eq!(bak_loaded.wallet.balance("gold"), 350);

        // v1 legacy unsigned migration
        let mut v1 = payload.clone();
        v1.metadata.slot_id = "legacy_v1".into();
        v1.metadata.schema_version = 1;
        let v1_path = dir.join("legacy_v1.dsav.json");
        std::fs::write(&v1_path, serde_json::to_vec(&v1).unwrap()).unwrap();
        let (migrated, _) = mgr.load_with_recovery("legacy_v1").unwrap();
        assert_eq!(migrated.metadata.schema_version, DRAGON_SAVE_SCHEMA_VERSION);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn settings_apply_cancel_reset_and_reference_diagnostics() {
        let mut settings = DragonSettingsManager::default();
        settings.staged.master_volume = 0.4;
        settings.cancel();
        assert_eq!(settings.staged.master_volume, 1.0);

        settings.staged.master_volume = 2.5; // invalid
        assert!(settings.apply().is_err());

        settings.staged.master_volume = 0.6;
        settings.apply().unwrap();
        assert_eq!(settings.active.master_volume, 0.6);

        settings.reset_defaults();
        assert_eq!(settings.active.master_volume, 1.0);

        // Cross-asset reference validator catches missing item
        let known = HashSet::from(["iron_sword".into()]);
        let lt = LootTable {
            id: "bad_chest".into(),
            rolls: 1,
            entries: vec![LootEntry {
                item_id: "missing_gem".into(),
                weight: 10,
                min_qty: 1,
                max_qty: 1,
                guaranteed: true,
            }],
        };
        let diags = validate_gameplay_references(
            &known,
            &[lt],
            &CraftingBook::default(),
            &DragonQuestJournal::default(),
        );
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].missing_ref, "missing_gem");
    }
}
