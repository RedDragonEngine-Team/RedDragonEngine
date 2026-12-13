//! DragonVault Shared Animation Library Manifest, Retarget Cache Keys & Search (`WS08`–`WS14`).
//!
//! 100% engine-generic: stores versioned clip metadata, stable semantic IDs, source hashes,
//! root-motion/loop policies, natural speeds, stride lengths, quality gates, and retarget cache keys
//! so any project can share and reuse humanoid animation clips without duplicating assets or Rust code.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AnimationCategory {
    Locomotion,
    Transitions,
    TurnsAndPivots,
    UnarmedCombat,
    ArmedCombat,
    Defense,
    HitReactions,
    KnockdownAndRecovery,
    Interactions,
    Social,
    NpcBehaviors,
    SpecialMotion,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClipQualityStatus {
    Approved,
    ApprovedWithCorrections,
    LimitedUse,
    Duplicate,
    Rejected,
    RequiresManualReview,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnimationClipManifestEntry {
    pub asset_id: String,
    pub source_name: String,
    pub source_sha256: String,
    pub relative_path: String,
    pub category: AnimationCategory,
    #[serde(default)]
    pub tags: Vec<String>,
    pub duration_s: f32,
    pub looping: bool,
    pub sample_rate_hz: f32,
    pub rig_profile: String,
    pub root_motion_policy: String,
    pub natural_speed_m_s: f32,
    pub stride_length_m: f32,
    pub quality_status: ClipQualityStatus,
    pub license_note: String,
}

/// Deterministic invalidation key for cached retargeted clips (`WS12`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RetargetCacheKey {
    pub clip_hash: String,
    pub skeleton_hash: String,
    pub rig_profile: String,
    pub importer_version: u32,
    pub correction_version: u32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SharedAnimationLibraryManifest {
    pub schema_version: u32,
    pub entries: Vec<AnimationClipManifestEntry>,
    #[serde(default)]
    pub semantic_aliases: HashMap<String, String>,
}

impl SharedAnimationLibraryManifest {
    pub fn load_from_file(path: &Path) -> anyhow::Result<Self> {
        let raw = std::fs::read_to_string(path)?;
        Ok(serde_json::from_str(&raw)?)
    }

    pub fn save_to_file(&self, path: &Path) -> anyhow::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, serde_json::to_string_pretty(self)?)?;
        Ok(())
    }

    /// Resolves either a stable `asset_id` or a semantic alias (e.g. `locomotion.walk.swagger`).
    pub fn resolve(&self, id_or_alias: &str) -> Option<&AnimationClipManifestEntry> {
        let target = self
            .semantic_aliases
            .get(id_or_alias)
            .map(|s| s.as_str())
            .unwrap_or(id_or_alias);
        self.entries.iter().find(|e| e.asset_id == target)
    }

    /// DragonVault search filter (`WS13`): matches query text, optional category, loop flag, and approved-only status.
    pub fn search(
        &self,
        query: &str,
        category: Option<AnimationCategory>,
        looping: Option<bool>,
        approved_only: bool,
    ) -> Vec<&AnimationClipManifestEntry> {
        let q = query.trim().to_ascii_lowercase();
        self.entries
            .iter()
            .filter(|e| {
                if let Some(cat) = category {
                    if e.category != cat {
                        return false;
                    }
                }
                if let Some(lp) = looping {
                    if e.looping != lp {
                        return false;
                    }
                }
                if approved_only
                    && !matches!(
                        e.quality_status,
                        ClipQualityStatus::Approved | ClipQualityStatus::ApprovedWithCorrections
                    )
                {
                    return false;
                }
                if q.is_empty() {
                    return true;
                }
                e.asset_id.to_ascii_lowercase().contains(&q)
                    || e.source_name.to_ascii_lowercase().contains(&q)
                    || e.tags.iter().any(|t| t.to_ascii_lowercase().contains(&q))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ws14_shared_animation_library_reusable_in_generic_project_zero_code() {
        let mut lib = SharedAnimationLibraryManifest {
            schema_version: 1,
            entries: vec![
                AnimationClipManifestEntry {
                    asset_id: "locomotion.walk.swagger".into(),
                    source_name: "Swagger Walk.fbx".into(),
                    source_sha256: "abc123".into(),
                    relative_path: "MixamoM55/Swagger Walk.fbx".into(),
                    category: AnimationCategory::Locomotion,
                    tags: vec!["walk".into(), "swagger".into(), "humanoid".into()],
                    duration_s: 1.2,
                    looping: true,
                    sample_rate_hz: 30.0,
                    rig_profile: "MixamoHumanoid".into(),
                    root_motion_policy: "ControllerDriven".into(),
                    natural_speed_m_s: 1.52,
                    stride_length_m: 1.48,
                    quality_status: ClipQualityStatus::Approved,
                    license_note: "Adobe Mixamo local project asset (non-redistributable raw pack)".into(),
                },
                AnimationClipManifestEntry {
                    asset_id: "combat.unarmed.combo.jab_cross".into(),
                    source_name: "Jab Cross.fbx".into(),
                    source_sha256: "def456".into(),
                    relative_path: "MixamoM55/Jab Cross.fbx".into(),
                    category: AnimationCategory::UnarmedCombat,
                    tags: vec!["boxing".into(), "multi_hit".into()],
                    duration_s: 0.95,
                    looping: false,
                    sample_rate_hz: 30.0,
                    rig_profile: "MixamoHumanoid".into(),
                    root_motion_policy: "MotionWarped".into(),
                    natural_speed_m_s: 0.0,
                    stride_length_m: 0.0,
                    quality_status: ClipQualityStatus::Approved,
                    license_note: "Adobe Mixamo local project asset".into(),
                },
                AnimationClipManifestEntry {
                    asset_id: "interaction.pickup.item".into(),
                    source_name: "Pick Up Item.fbx".into(),
                    source_sha256: "ghi789".into(),
                    relative_path: "MixamoM55/Pick Up Item.fbx".into(),
                    category: AnimationCategory::Interactions,
                    tags: vec!["pickup".into(), "item".into()],
                    duration_s: 1.1,
                    looping: false,
                    sample_rate_hz: 30.0,
                    rig_profile: "MixamoHumanoid".into(),
                    root_motion_policy: "InPlace".into(),
                    natural_speed_m_s: 0.0,
                    stride_length_m: 0.0,
                    quality_status: ClipQualityStatus::Approved,
                    license_note: "Adobe Mixamo local project asset".into(),
                },
            ],
            semantic_aliases: HashMap::from([("GenericHero_Walk".into(), "locomotion.walk.swagger".into())]),
        };

        // Round-trip JSON in a completely generic project directory (zero game-specific code)
        let json = serde_json::to_string_pretty(&lib).unwrap();
        let reloaded: SharedAnimationLibraryManifest = serde_json::from_str(&json).unwrap();
        assert!(reloaded.resolve("GenericHero_Walk").is_some());
        assert_eq!(reloaded.search("jab", Some(AnimationCategory::UnarmedCombat), Some(false), true).len(), 1);
        assert_eq!(reloaded.search("", None, None, true).len(), 3);

        // Cache key invalidation check (WS12)
        let k1 = RetargetCacheKey {
            clip_hash: "abc123".into(),
            skeleton_hash: "skel_a".into(),
            rig_profile: "MixamoHumanoid".into(),
            importer_version: 2,
            correction_version: 1,
        };
        let mut k2 = k1.clone();
        k2.correction_version = 2;
        assert_ne!(k1, k2);
        lib.entries.clear();
    }
}
