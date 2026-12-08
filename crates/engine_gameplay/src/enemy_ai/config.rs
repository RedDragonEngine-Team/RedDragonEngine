//! Data-Driven Enemy AI Configuration Asset (mirrors UE5 `PDA_EnemyAIConfig` Primary Data Asset).

use serde::{Deserialize, Serialize};

/// Entity recognition rules shared by perception implementations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RecognitionConfig {
    /// Matching this tag marks an entity hostile even when its faction is unknown.
    pub hostile_tags: Vec<String>,
    /// These tags exclude entities from hostile target selection.
    pub ignored_tags: Vec<String>,
    /// Explicit hostile factions; an empty list falls back to hostile tags/unknown policy.
    pub hostile_factions: Vec<String>,
    pub allow_unknown_faction: bool,
}

impl Default for RecognitionConfig {
    fn default() -> Self {
        Self {
            hostile_tags: vec!["Hostile".into(), "Enemy".into()],
            ignored_tags: vec!["Friendly".into(), "Neutral".into(), "Invulnerable".into()],
            hostile_factions: Vec::new(),
            allow_unknown_faction: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PerceptionMemoryConfig {
    /// Confidence lost per second while a target is not currently visible.
    pub confidence_decay_per_sec: f32,
    /// A target memory is discarded when its confidence drops below this value.
    pub forget_confidence_below: f32,
    /// Hard upper bound on a memory's age, including memories with nonzero confidence.
    pub max_memory_age_sec: f32,
    /// After this many seconds out of sight, the remembered threat contributes less to decisions.
    pub stale_after_sec: f32,
    pub stale_threat_multiplier: f32,
    /// Radius hysteresis duration after the last visible observation.
    pub sight_hysteresis_sec: f32,
}

impl Default for PerceptionMemoryConfig {
    fn default() -> Self {
        Self {
            confidence_decay_per_sec: 0.12,
            forget_confidence_below: 0.04,
            max_memory_age_sec: 90.0,
            stale_after_sec: 12.0,
            stale_threat_multiplier: 0.45,
            sight_hysteresis_sec: 0.40,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NpcCommunicationConfig {
    pub enabled: bool,
    pub group_id: String,
    pub max_range_m: f32,
    pub require_same_faction: bool,
    pub confidence_loss: f32,
    pub min_confidence_to_share: f32,
    pub max_messages_per_tick: usize,
}

impl Default for NpcCommunicationConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            group_id: "default".into(),
            max_range_m: 25.0,
            require_same_faction: true,
            confidence_loss: 0.12,
            min_confidence_to_share: 0.35,
            max_messages_per_tick: 4,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AcousticPerceptionConfig {
    /// Scales hearing radius by stimulus loudness and transmission through environment/materials.
    pub minimum_transmission: f32,
    /// Maximum radius of physical impact stimuli relative to hearing radius.
    pub impact_radius_multiplier: f32,
}

impl Default for AcousticPerceptionConfig {
    fn default() -> Self {
        Self {
            minimum_transmission: 0.04,
            impact_radius_multiplier: 0.85,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EnemyArchetype {
    Melee,
    Ranged,
    Support,
}

/// Configurable AI parameters externalized from Blueprint logic so new enemy variants
/// only swap a Data Asset without duplicating Behavior Trees or Controllers.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct EnemyAIConfig {
    pub archetype: EnemyArchetype,
    pub sight_radius: f32,
    pub lose_sight_radius: f32,
    pub sight_fov_deg: f32,
    pub hearing_radius: f32,
    pub walk_speed: f32,
    pub chase_speed: f32,
    pub preferred_attack_range: f32,
    pub attack_cooldown: f32,
    pub investigate_duration: f32,
    pub threat_decay_per_sec: f32,
    pub retreat_hp_ratio: f32,
    pub recognition: RecognitionConfig,
    pub memory: PerceptionMemoryConfig,
    pub communication: NpcCommunicationConfig,
    pub acoustics: AcousticPerceptionConfig,
}

impl EnemyAIConfig {
    pub fn melee_zombie() -> Self {
        Self {
            archetype: EnemyArchetype::Melee,
            sight_radius: 12.0,
            lose_sight_radius: 15.0,
            sight_fov_deg: 115.0,
            hearing_radius: 18.0,
            walk_speed: 0.95,
            chase_speed: 1.25,
            preferred_attack_range: 1.45,
            attack_cooldown: 1.6,
            investigate_duration: 6.0,
            threat_decay_per_sec: 8.0,
            retreat_hp_ratio: 0.0, // Zombies never retreat
            recognition: RecognitionConfig::default(),
            memory: PerceptionMemoryConfig::default(),
            communication: NpcCommunicationConfig::default(),
            acoustics: AcousticPerceptionConfig::default(),
        }
    }

    pub fn ranged_shooter() -> Self {
        Self {
            archetype: EnemyArchetype::Ranged,
            sight_radius: 22.0,
            lose_sight_radius: 26.0,
            sight_fov_deg: 95.0,
            hearing_radius: 20.0,
            walk_speed: 2.2,
            chase_speed: 3.6,
            preferred_attack_range: 10.0,
            attack_cooldown: 1.2,
            investigate_duration: 8.0,
            threat_decay_per_sec: 6.0,
            retreat_hp_ratio: 0.25,
            recognition: RecognitionConfig::default(),
            memory: PerceptionMemoryConfig::default(),
            communication: NpcCommunicationConfig::default(),
            acoustics: AcousticPerceptionConfig::default(),
        }
    }

    pub fn support_medic() -> Self {
        Self {
            archetype: EnemyArchetype::Support,
            sight_radius: 18.0,
            lose_sight_radius: 22.0,
            sight_fov_deg: 120.0,
            hearing_radius: 22.0,
            walk_speed: 2.4,
            chase_speed: 3.2,
            preferred_attack_range: 12.0,
            attack_cooldown: 3.0,
            investigate_duration: 5.0,
            threat_decay_per_sec: 10.0,
            retreat_hp_ratio: 0.40,
            recognition: RecognitionConfig::default(),
            memory: PerceptionMemoryConfig::default(),
            communication: NpcCommunicationConfig::default(),
            acoustics: AcousticPerceptionConfig::default(),
        }
    }
}

impl Default for EnemyAIConfig {
    fn default() -> Self {
        Self::melee_zombie()
    }
}
