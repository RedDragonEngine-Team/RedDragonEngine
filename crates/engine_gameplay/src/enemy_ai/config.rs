//! Data-Driven Enemy AI Configuration Asset (mirrors UE5 `PDA_EnemyAIConfig` Primary Data Asset).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EnemyArchetype {
    Melee,
    Ranged,
    Support,
}

/// Configurable AI parameters externalized from Blueprint logic so new enemy variants
/// only swap a Data Asset without duplicating Behavior Trees or Controllers.
#[derive(Debug, Clone, Serialize, Deserialize)]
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
        }
    }
}

impl Default for EnemyAIConfig {
    fn default() -> Self {
        Self::melee_zombie()
    }
}
