//! Optional Gameplay Framework Extensions: Factions, Relations, Reputation, Teams,
//! XP/Level Progression, Skill-Tree Grants, Missions/Objectives/Triggers/Rewards &
//! Victory/Defeat Rules (`engine_gameplay::factions_progression`) — Mandate §7.
//!
//! Designed strictly as optional, data-driven extensions of `engine_gameplay` (NEVER required by
//! `engine_core` or projects that don't use factions/progression).

use crate::foundation::{GameplayTagContainer, GameplayTagRegistry};
use crate::gas::AttributeSet;
use crate::items_inventory::SkillTree;
use crate::universal_gas::{UniversalAbilityAsset, UniversalAbilityRunner};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

// ============================================================================
// 1. FACTIONS, RELATIONS, REPUTATION & TEAMS (§7)
// ============================================================================

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Default,
)]
pub enum FactionAttitude {
    Hostile,
    Unfriendly,
    #[default]
    Neutral,
    Friendly,
    Allied,
}

impl FactionAttitude {
    pub fn is_hostile(self) -> bool {
        matches!(self, Self::Hostile)
    }

    pub fn is_friendly_or_allied(self) -> bool {
        matches!(self, Self::Friendly | Self::Allied)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FactionDefinition {
    pub id: String,
    pub display_name: String,
    pub default_team_id: u32,
    #[serde(default)]
    pub friendly_fire_enabled: bool,
    #[serde(default)]
    pub default_attitude_to_others: FactionAttitude,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FactionRelationEntry {
    pub faction_a: String,
    pub faction_b: String,
    pub attitude: FactionAttitude,
    #[serde(default = "default_true")]
    pub symmetric: bool,
}

fn default_true() -> bool {
    true
}

fn default_schema_v1() -> u32 {
    1
}

/// Configurable reputation thresholds mapping scalar standing `[-100.0 .. +100.0]` to dynamic attitude overrides.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct ReputationThresholds {
    pub hostile_below: f32,
    pub unfriendly_below: f32,
    pub friendly_at_least: f32,
    pub allied_at_least: f32,
}

impl Default for ReputationThresholds {
    fn default() -> Self {
        Self {
            hostile_below: -50.0,
            unfriendly_below: -15.0,
            friendly_at_least: 35.0,
            allied_at_least: 75.0,
        }
    }
}

/// Data-driven project Faction & Attitude Matrix (`Content/Data/factions.json`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FactionRegistry {
    #[serde(default = "default_schema_v1")]
    pub schema_version: u32,
    #[serde(default)]
    pub factions: BTreeMap<String, FactionDefinition>,
    #[serde(default)]
    pub relations: Vec<FactionRelationEntry>,
    #[serde(default)]
    pub thresholds: ReputationThresholds,
    /// Per-actor standing with each faction: `actor_id -> (faction_id -> standing_score)`.
    #[serde(default)]
    pub actor_reputation: HashMap<u64, HashMap<String, f32>>,
    #[serde(skip)]
    compiled_matrix: HashMap<(String, String), FactionAttitude>,
}

impl FactionRegistry {
    pub fn register_faction(&mut self, def: FactionDefinition) {
        self.factions.insert(def.id.clone(), def);
    }

    pub fn set_relation(
        &mut self,
        faction_a: impl Into<String>,
        faction_b: impl Into<String>,
        attitude: FactionAttitude,
        symmetric: bool,
    ) {
        let a = faction_a.into();
        let b = faction_b.into();
        self.relations.push(FactionRelationEntry {
            faction_a: a.clone(),
            faction_b: b.clone(),
            attitude,
            symmetric,
        });
        self.compiled_matrix
            .insert((a.clone(), b.clone()), attitude);
        if symmetric {
            self.compiled_matrix.insert((b, a), attitude);
        }
    }

    pub fn rebuild_matrix(&mut self) {
        self.compiled_matrix.clear();
        for r in &self.relations {
            self.compiled_matrix
                .insert((r.faction_a.clone(), r.faction_b.clone()), r.attitude);
            if r.symmetric {
                self.compiled_matrix
                    .insert((r.faction_b.clone(), r.faction_a.clone()), r.attitude);
            }
        }
    }

    pub fn attitude_between(&self, faction_a: &str, faction_b: &str) -> FactionAttitude {
        if faction_a == faction_b {
            return FactionAttitude::Allied;
        }
        if let Some(&att) = self
            .compiled_matrix
            .get(&(faction_a.to_string(), faction_b.to_string()))
        {
            return att;
        }
        for r in &self.relations {
            if r.faction_a == faction_a && r.faction_b == faction_b {
                return r.attitude;
            }
            if r.symmetric && r.faction_b == faction_a && r.faction_a == faction_b {
                return r.attitude;
            }
        }
        self.factions
            .get(faction_a)
            .map(|f| f.default_attitude_to_others)
            .unwrap_or(FactionAttitude::Neutral)
    }

    pub fn modify_reputation(&mut self, actor_id: u64, faction_id: &str, delta: f32) -> f32 {
        let entry = self
            .actor_reputation
            .entry(actor_id)
            .or_default()
            .entry(faction_id.to_string())
            .or_insert(0.0);
        *entry = (*entry + delta).clamp(-100.0, 100.0);
        *entry
    }

    /// Evaluates effective attitude of `target_faction` toward `(actor_id, actor_faction)`,
    /// factoring in personal reputation overrides!
    pub fn effective_attitude_toward_actor(
        &self,
        target_faction: &str,
        actor_id: u64,
        actor_faction: &str,
    ) -> FactionAttitude {
        if let Some(rep) = self
            .actor_reputation
            .get(&actor_id)
            .and_then(|m| m.get(target_faction))
            .copied()
        {
            if rep < self.thresholds.hostile_below {
                return FactionAttitude::Hostile;
            }
            if rep < self.thresholds.unfriendly_below {
                return FactionAttitude::Unfriendly;
            }
            if rep >= self.thresholds.allied_at_least {
                return FactionAttitude::Allied;
            }
            if rep >= self.thresholds.friendly_at_least {
                return FactionAttitude::Friendly;
            }
        }
        self.attitude_between(target_faction, actor_faction)
    }

    pub fn can_damage(
        &self,
        attacker_id: u64,
        attacker_faction: &str,
        defender_id: u64,
        defender_faction: &str,
    ) -> bool {
        if attacker_id == defender_id {
            return false;
        }
        if attacker_faction == defender_faction {
            return self
                .factions
                .get(attacker_faction)
                .is_some_and(|f| f.friendly_fire_enabled);
        }
        !self
            .effective_attitude_toward_actor(defender_faction, attacker_id, attacker_faction)
            .is_friendly_or_allied()
    }

    pub fn load_from_file(path: &Path) -> Result<Self, String> {
        let raw = std::fs::read_to_string(path)
            .map_err(|e| format!("Failed reading '{}': {e}", path.display()))?;
        let mut reg: Self = serde_json::from_str(&raw)
            .map_err(|e| format!("Failed parsing '{}': {e}", path.display()))?;
        reg.rebuild_matrix();
        Ok(reg)
    }
}

// ============================================================================
// 2. EXPERIENCE, LEVEL CURVES & SKILL-TREE ABILITY GRANTS (§7)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum XpProgressionCurve {
    Linear { base_xp: u64, per_level_xp: u64 },
    Exponential { base_xp: f32, growth_factor: f32 },
    Table(Vec<u64>),
}

impl Default for XpProgressionCurve {
    fn default() -> Self {
        Self::Linear {
            base_xp: 100,
            per_level_xp: 55,
        }
    }
}

impl XpProgressionCurve {
    pub fn xp_required_for_next_level(&self, current_level: u32) -> u64 {
        let lvl = current_level.max(1);
        match self {
            Self::Linear {
                base_xp,
                per_level_xp,
            } => base_xp + (lvl.saturating_sub(1) as u64) * per_level_xp,
            Self::Exponential {
                base_xp,
                growth_factor,
            } => (*base_xp * growth_factor.max(1.01).powi(lvl.saturating_sub(1) as i32)).round()
                as u64,
            Self::Table(table) => table
                .get(lvl.saturating_sub(1) as usize)
                .copied()
                .or_else(|| table.last().copied())
                .unwrap_or(100),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LevelUpRewardConfig {
    pub max_level: u32,
    pub skill_points_per_level: u32,
    /// Data-driven attribute base deltas applied on every level-up (zero hardcoded stats!).
    pub attribute_bonuses_per_level: Vec<(String, f32)>,
    /// Attributes automatically refilled to their dynamic max on level-up (e.g. `["Health", "Energy"]`).
    pub refill_attributes_on_level_up: Vec<String>,
}

impl Default for LevelUpRewardConfig {
    fn default() -> Self {
        Self {
            max_level: 99,
            skill_points_per_level: 1,
            attribute_bonuses_per_level: vec![
                ("MaxHealth".into(), 20.0),
                ("Strength".into(), 3.0),
                ("Defense".into(), 2.0),
            ],
            refill_attributes_on_level_up: vec!["Health".into(), "Stamina".into(), "Energy".into()],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProgressionTracker {
    pub level: u32,
    pub current_xp: u64,
    pub total_xp_earned: u64,
    pub curve: XpProgressionCurve,
    pub rewards: LevelUpRewardConfig,
}

impl Default for ProgressionTracker {
    fn default() -> Self {
        Self {
            level: 1,
            current_xp: 0,
            total_xp_earned: 0,
            curve: XpProgressionCurve::default(),
            rewards: LevelUpRewardConfig::default(),
        }
    }
}

impl ProgressionTracker {
    pub fn xp_to_next_level(&self) -> u64 {
        self.curve.xp_required_for_next_level(self.level)
    }

    /// Grants XP, processes multi-level-ups, applies data-driven attribute growth to `AttributeSet`,
    /// updates `"Experience"`, and awards points to `SkillTree`!
    pub fn grant_xp(
        &mut self,
        amount: u64,
        attrs: &mut AttributeSet,
        skill_tree: Option<&mut SkillTree>,
    ) -> u32 {
        if amount == 0 || self.level >= self.rewards.max_level {
            return 0;
        }
        self.current_xp += amount;
        self.total_xp_earned += amount;
        attrs.set_base("Experience", self.total_xp_earned as f32);

        let mut levels_gained = 0u32;
        while self.level < self.rewards.max_level {
            let req = self.xp_to_next_level();
            if self.current_xp < req {
                break;
            }
            self.current_xp -= req;
            self.level += 1;
            levels_gained += 1;
            for (attr_id, bonus) in &self.rewards.attribute_bonuses_per_level {
                attrs.modify_base(attr_id, *bonus);
            }
            for refill_id in &self.rewards.refill_attributes_on_level_up {
                if let Some(max_attr) = attrs.dynamic_max_bindings.get(refill_id).cloned() {
                    if let Some(max_v) = attrs.get(&max_attr) {
                        attrs.set_base(refill_id, max_v);
                    }
                }
            }
        }
        if levels_gained > 0 {
            if let Some(tree) = skill_tree {
                tree.available_points += levels_gained * self.rewards.skill_points_per_level;
            }
        }
        levels_gained
    }
}

/// Unlocks a rank in `SkillTree` and immediately applies its configured attribute bonuses & Universal GAS abilities!
#[allow(clippy::too_many_arguments)]
pub fn unlock_skill_and_apply_grants(
    skill_tree: &mut SkillTree,
    skill_id: &str,
    attrs: &mut AttributeSet,
    tags: &mut GameplayTagContainer,
    effects: &mut crate::gas::EffectContainer,
    ability_runner: &mut UniversalAbilityRunner,
    ability_library: &HashMap<String, UniversalAbilityAsset>,
    tag_reg: &mut GameplayTagRegistry,
) -> Result<u32, String> {
    let rank = skill_tree.unlock_rank(skill_id)?;
    if let Some((ab_ids, attr_bonuses)) = skill_tree.node_grants.get(skill_id).cloned() {
        for (attr_id, delta) in attr_bonuses {
            attrs.modify_base(&attr_id, delta);
        }
        for ab_id in ab_ids {
            if let Some(asset) = ability_library.get(&ab_id).cloned() {
                ability_runner.grant_asset(asset, tag_reg, tags, attrs, effects);
            }
        }
    }
    Ok(rank)
}

// ============================================================================
// 3. MISSIONS, OBJECTIVES, TRIGGERS, REWARDS & VICTORY/DEFEAT RULES (§7)
// ============================================================================

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum MissionTrigger {
    EnemyDefeated {
        faction_or_archetype: Option<String>,
    },
    ItemAcquired {
        item_id: String,
    },
    Interacted {
        target_or_action_id: String,
    },
    EnteredZone {
        zone_id: String,
    },
    TagGranted {
        tag_name: String,
    },
    SurvivedSeconds {
        duration_s: f32,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MissionObjectiveSpec {
    pub id: String,
    pub description: String,
    pub trigger: MissionTrigger,
    pub required_count: u32,
    #[serde(default)]
    pub current_count: u32,
    #[serde(default)]
    pub optional: bool,
}

impl MissionObjectiveSpec {
    pub fn is_completed(&self) -> bool {
        self.current_count >= self.required_count.max(1)
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MissionRewardSpec {
    #[serde(default)]
    pub xp: u64,
    #[serde(default)]
    pub items: Vec<(String, u32)>,
    #[serde(default)]
    pub faction_reputation: Vec<(String, f32)>,
    #[serde(default)]
    pub granted_abilities: Vec<String>,
    #[serde(default)]
    pub granted_tags: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MissionState {
    NotStarted,
    Active,
    Completed,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MissionDefinition {
    pub mission_id: String,
    pub title: String,
    #[serde(default)]
    pub region_or_district: String,
    pub objectives: Vec<MissionObjectiveSpec>,
    #[serde(default)]
    pub rewards: MissionRewardSpec,
    pub state: MissionState,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum VictoryRule {
    AllActiveMissionsCompleted,
    MissionCompleted(String),
    EliminateHostilesCount(u32),
    SurviveTimerSeconds(f32),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum DefeatRule {
    ProtagonistDefeated,
    TimeLimitSeconds(f32),
    ProtectedActorDefeated(u64),
    MissionFailed(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum MatchOutcome {
    #[default]
    InProgress,
    Victory {
        reason: String,
    },
    Defeat {
        reason: String,
    },
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MissionAndMatchDirector {
    pub missions: BTreeMap<String, MissionDefinition>,
    pub victory_rules: Vec<VictoryRule>,
    pub defeat_rules: Vec<DefeatRule>,
    pub outcome: MatchOutcome,
    pub elapsed_match_time_s: f32,
    pub total_hostiles_eliminated: u32,
}

impl MissionAndMatchDirector {
    pub fn add_mission(&mut self, mut mission: MissionDefinition, auto_start: bool) {
        if auto_start && mission.state == MissionState::NotStarted {
            mission.state = MissionState::Active;
        }
        self.missions.insert(mission.mission_id.clone(), mission);
    }

    /// Loads legacy `quest_*.json` files (such as `quest_battaglia_della_noce.json`) seamlessly into `MissionDefinition`!
    pub fn load_legacy_quest_json(&mut self, json_str: &str) -> Result<String, String> {
        let val: serde_json::Value =
            serde_json::from_str(json_str).map_err(|e| format!("Invalid quest JSON: {e}"))?;
        let mission_id = val
            .get("quest_id")
            .and_then(|v| v.as_str())
            .unwrap_or("quest.default")
            .to_string();
        let title = val
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or("Mission")
            .to_string();
        let district = val
            .get("district")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();

        let mut objectives = Vec::new();
        if let Some(arr) = val.get("objectives").and_then(|v| v.as_array()) {
            for obj in arr {
                let oid = obj
                    .get("id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("obj_1")
                    .to_string();
                let desc = obj
                    .get("desc")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Complete objective")
                    .to_string();
                let req = obj
                    .get("required_kills")
                    .or_else(|| obj.get("required_count"))
                    .and_then(|v| v.as_u64())
                    .unwrap_or(1) as u32;
                objectives.push(MissionObjectiveSpec {
                    id: oid,
                    description: desc,
                    trigger: MissionTrigger::EnemyDefeated {
                        faction_or_archetype: None,
                    },
                    required_count: req,
                    current_count: 0,
                    optional: false,
                });
            }
        }

        let mut rewards = MissionRewardSpec::default();
        if let Some(rew) = val.get("rewards") {
            rewards.xp = rew.get("xp").and_then(|v| v.as_u64()).unwrap_or(0);
            if let Some(item_id) = rew.get("item_id").and_then(|v| v.as_str()) {
                rewards.items.push((item_id.to_string(), 1));
            }
        }

        let id_copy = mission_id.clone();
        self.add_mission(
            MissionDefinition {
                mission_id,
                title,
                region_or_district: district,
                objectives,
                rewards,
                state: MissionState::Active,
            },
            true,
        );
        if self.victory_rules.is_empty() {
            self.victory_rules
                .push(VictoryRule::MissionCompleted(id_copy.clone()));
        }
        if self.defeat_rules.is_empty() {
            self.defeat_rules.push(DefeatRule::ProtagonistDefeated);
        }
        Ok(id_copy)
    }

    /// Broadcasts a gameplay event to all active mission objectives, returning IDs of missions completed this frame!
    pub fn notify_trigger(&mut self, event: &MissionTrigger) -> Vec<(String, MissionRewardSpec)> {
        if let MissionTrigger::EnemyDefeated { .. } = event {
            self.total_hostiles_eliminated += 1;
        }
        let mut newly_completed = Vec::new();
        for m in self.missions.values_mut() {
            if m.state != MissionState::Active {
                continue;
            }
            for obj in &mut m.objectives {
                if obj.is_completed() {
                    continue;
                }
                let matched = match (&obj.trigger, event) {
                    (
                        MissionTrigger::EnemyDefeated {
                            faction_or_archetype: req_f,
                        },
                        MissionTrigger::EnemyDefeated {
                            faction_or_archetype: ev_f,
                        },
                    ) => req_f.is_none() || req_f == ev_f,
                    _ => &obj.trigger == event,
                };
                if matched {
                    obj.current_count += 1;
                }
            }
            if m.objectives
                .iter()
                .filter(|o| !o.optional)
                .all(|o| o.is_completed())
            {
                m.state = MissionState::Completed;
                newly_completed.push((m.mission_id.clone(), m.rewards.clone()));
            }
        }
        newly_completed
    }

    /// Evaluates victory and defeat rules for the current match/encounter (`§7`).
    pub fn evaluate_outcome(
        &mut self,
        dt: f32,
        protagonist_alive: bool,
        defeated_actors: &[u64],
    ) -> &MatchOutcome {
        if self.outcome != MatchOutcome::InProgress {
            return &self.outcome;
        }
        self.elapsed_match_time_s += dt.max(0.0);

        for rule in &self.defeat_rules {
            match rule {
                DefeatRule::ProtagonistDefeated if !protagonist_alive => {
                    self.outcome = MatchOutcome::Defeat {
                        reason: "Protagonist defeated".into(),
                    };
                    return &self.outcome;
                }
                DefeatRule::TimeLimitSeconds(limit) if self.elapsed_match_time_s >= *limit => {
                    self.outcome = MatchOutcome::Defeat {
                        reason: "Time limit expired".into(),
                    };
                    return &self.outcome;
                }
                DefeatRule::ProtectedActorDefeated(vip) if defeated_actors.contains(vip) => {
                    self.outcome = MatchOutcome::Defeat {
                        reason: format!("Protected actor {} defeated", vip),
                    };
                    return &self.outcome;
                }
                DefeatRule::MissionFailed(mid)
                    if self
                        .missions
                        .get(mid)
                        .is_some_and(|m| m.state == MissionState::Failed) =>
                {
                    self.outcome = MatchOutcome::Defeat {
                        reason: format!("Mission '{}' failed", mid),
                    };
                    return &self.outcome;
                }
                _ => {}
            }
        }

        for rule in &self.victory_rules {
            match rule {
                VictoryRule::AllActiveMissionsCompleted
                    if !self.missions.is_empty()
                        && self
                            .missions
                            .values()
                            .all(|m| m.state == MissionState::Completed) =>
                {
                    self.outcome = MatchOutcome::Victory {
                        reason: "All missions completed".into(),
                    };
                    return &self.outcome;
                }
                VictoryRule::MissionCompleted(mid)
                    if self
                        .missions
                        .get(mid)
                        .is_some_and(|m| m.state == MissionState::Completed) =>
                {
                    self.outcome = MatchOutcome::Victory {
                        reason: format!("Mission '{}' completed", mid),
                    };
                    return &self.outcome;
                }
                VictoryRule::EliminateHostilesCount(req)
                    if self.total_hostiles_eliminated >= *req =>
                {
                    self.outcome = MatchOutcome::Victory {
                        reason: format!("Eliminated {} hostiles", req),
                    };
                    return &self.outcome;
                }
                VictoryRule::SurviveTimerSeconds(req) if self.elapsed_match_time_s >= *req => {
                    self.outcome = MatchOutcome::Victory {
                        reason: format!("Survived {:.0}s", req),
                    };
                    return &self.outcome;
                }
                _ => {}
            }
        }

        &self.outcome
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::items_inventory::SkillNodeDef;

    #[test]
    fn test_factions_reputation_progression_skill_grants_missions_and_victory_defeat() {
        let mut reg = GameplayTagRegistry::preset_common_gameplay_tags();
        let mut factions = FactionRegistry::default();
        factions.register_faction(FactionDefinition {
            id: "faction.defenders".into(),
            display_name: "Defenders".into(),
            default_team_id: 1,
            friendly_fire_enabled: false,
            default_attitude_to_others: FactionAttitude::Neutral,
        });
        factions.register_faction(FactionDefinition {
            id: "faction.raiders".into(),
            display_name: "Raiders".into(),
            default_team_id: 2,
            friendly_fire_enabled: false,
            default_attitude_to_others: FactionAttitude::Hostile,
        });
        factions.set_relation(
            "faction.defenders",
            "faction.raiders",
            FactionAttitude::Hostile,
            true,
        );

        assert!(factions
            .attitude_between("faction.defenders", "faction.raiders")
            .is_hostile());
        assert!(!factions.can_damage(1, "faction.defenders", 2, "faction.defenders"));
        assert!(factions.can_damage(1, "faction.defenders", 10, "faction.raiders"));

        // Reputation increase shifts neutral merchant faction to Allied
        factions.register_faction(FactionDefinition {
            id: "faction.merchants".into(),
            display_name: "Merchants".into(),
            default_team_id: 3,
            friendly_fire_enabled: false,
            default_attitude_to_others: FactionAttitude::Neutral,
        });
        factions.modify_reputation(1, "faction.merchants", 85.0);
        assert_eq!(
            factions.effective_attitude_toward_actor("faction.merchants", 1, "faction.defenders"),
            FactionAttitude::Allied
        );

        // XP Progression -> Level Up -> Attribute growth + Skill Point -> Unlock Skill Node granting Ability!
        let mut attrs = AttributeSet::from_template();
        let mut tags = GameplayTagContainer::default();
        let mut effects = crate::gas::EffectContainer::default();
        let mut runner = UniversalAbilityRunner::default();
        let mut tree = SkillTree::default();
        tree.add_node(SkillNodeDef {
            id: "skill.overdrive".into(),
            name: "Overdrive Mastery".into(),
            max_rank: 1,
            cost_per_rank: 1,
            prerequisites: vec![],
            exclusive_with: vec![],
        })
        .unwrap();
        tree.bind_node_grants(
            "skill.overdrive",
            vec!["ability.overdrive_burst".into()],
            vec![("Strength".into(), 5.0)],
        );

        let mut ab_lib = HashMap::new();
        ab_lib.insert(
            "ability.overdrive_burst".into(),
            UniversalAbilityAsset {
                id: "ability.overdrive_burst".into(),
                display_name: "Overdrive Burst".into(),
                category: "Energy".into(),
                activation_mode: crate::universal_gas::AbilityActivationMode::Manual,
                targeting: crate::universal_gas::AbilityTargetingMode::SelfOnly,
                priority: 10,
                interruptible: true,
                cooldown_sec: 5.0,
                global_cooldown_sec: 0.0,
                max_charges: 1,
                costs: vec![],
                activation_conditions: crate::foundation::TagQuerySpec::default(),
                granted_tags_while_active: vec![],
                cancel_abilities_with_tags: vec![],
                block_abilities_with_tags: vec![],
                ability_tags: vec![],
                phases: vec![],
                delivery: crate::universal_gas::AbilityDeliveryPayload::SelfOnly,
                timeline_cues: vec![],
                effects_on_self: vec![],
                effects_on_target: vec![],
                chained_ability_ids: vec![],
            },
        );

        let mut prog = ProgressionTracker::default();
        let gained = prog.grant_xp(120, &mut attrs, Some(&mut tree));
        assert_eq!(gained, 1);
        assert_eq!(prog.level, 2);
        assert_eq!(tree.available_points, 1);
        assert_eq!(attrs.get("MaxHealth"), Some(120.0));

        unlock_skill_and_apply_grants(
            &mut tree,
            "skill.overdrive",
            &mut attrs,
            &mut tags,
            &mut effects,
            &mut runner,
            &ab_lib,
            &mut reg,
        )
        .unwrap();
        assert!(runner.abilities.contains_key("ability.overdrive_burst"));
        assert_eq!(attrs.get("Strength"), Some(23.0)); // 15 base + 3 level-up + 5 skill grant!

        // Mission & Victory/Defeat evaluation
        let mut director = MissionAndMatchDirector::default();
        let mid = director
            .load_legacy_quest_json(
                r#"{"quest_id":"q.arena","title":"Clear Arena","objectives":[{"id":"o1","desc":"Defeat 2 raiders","required_kills":2}],"rewards":{"xp":200}}"#,
            )
            .unwrap();
        assert_eq!(
            *director.evaluate_outcome(0.1, true, &[]),
            MatchOutcome::InProgress
        );
        director.notify_trigger(&MissionTrigger::EnemyDefeated {
            faction_or_archetype: Some("faction.raiders".into()),
        });
        let done = director.notify_trigger(&MissionTrigger::EnemyDefeated {
            faction_or_archetype: Some("faction.raiders".into()),
        });
        assert_eq!(done.len(), 1);
        assert_eq!(done[0].0, mid);
        assert!(matches!(
            director.evaluate_outcome(0.1, true, &[]),
            MatchOutcome::Victory { .. }
        ));
    }
}
