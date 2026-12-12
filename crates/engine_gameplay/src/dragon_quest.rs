//! Mandato 50 (`WS50–WS56`) — Canonical `DragonQuest` Graph Runtime, 25 Objective Types,
//! Transactional Idempotent Rewards, `WorldStateStore` & Narrative World Mutation Engine.
//!
//! Consolidates `quest::QuestManager` and `dragon_narrative_ai::DragonQuestJournal` into a single
//! 100% game-agnostic quest & world-state architecture:
//! - **WS50**: All 12 Quest Categories (`MainQuest..AchievementObjective`) & 9+ States (`Locked..Rewarded` + `Custom`).
//! - **WS51**: All 25 Objective Types (`TalkToNpc..WaitForEvent` + `Custom`) with counters, timers,
//!   conditions, hidden/optional flags, assigned NPC, and 3D/map waypoint coordinates.
//! - **WS52**: Visual `QuestGraph` supporting `Sequence`, `Parallel`, `Branch`, `Condition`,
//!   `OptionalObjective`, `AndGate`, `OrGate`, `Race` (e.g. recover weapon OR fight bare-handed ->
//!   converging into the boss phase!), `Timer`, `EventListener`, `Failure`, `Success`, `Checkpoint`,
//!   `Reward`, `Subquest`, and `Subgraph`.
//! - **WS53**: All 14 `QuestRewardSpec` types with persistent transaction IDs guaranteeing **zero
//!   duplicate reward grants** across reloads, duplicate events, or converging paths.
//! - **WS55**: `QuestUiViewModel` feeding `DragonUI` (`QuestTracker`, `QuestJournal`, markers, notifications).
//! - **WS56**: `WorldStateStore` (typed persistent & transient variables across global, entity, area,
//!   quest, and player scopes + gameplay tags) & `WorldMutationRule`s that dynamically open shops,
//!   relocate NPCs, flip faction hostility, unlock doors, spawn enemy squads, and swap dialogues!

use crate::dialogue_graph::{
    CompareOp, DialogueCompoundCondition, DialogueWorldQuery, NarrativeMemory, NarrativeValue,
};
use crate::factions_progression::FactionAttitude;
use engine_core::persistence::PersistenceManager;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

pub type QuestNodeId = u64;

/// All 12 canonical quest categories (`WS50`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum QuestCategory {
    #[default]
    MainQuest,
    SideQuest,
    OptionalQuest,
    RepeatableQuest,
    TimedQuest,
    HiddenQuest,
    DynamicQuest,
    BranchingQuest,
    MultiStageQuest,
    WorldEvent,
    TutorialObjective,
    AchievementObjective,
}

/// All 9 canonical quest states + custom (`WS50`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum CanonicalQuestState {
    #[default]
    Locked,
    Available,
    Accepted,
    Active,
    Suspended,
    Completed,
    Failed,
    Abandoned,
    Rewarded,
    Custom(String),
}

impl CanonicalQuestState {
    pub fn is_in_progress(&self) -> bool {
        matches!(self, Self::Accepted | Self::Active)
    }

    pub fn is_finished_success(&self) -> bool {
        matches!(self, Self::Completed | Self::Rewarded)
    }
}

/// All 25 canonical objective types required by `WS51`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CanonicalObjectiveKind {
    TalkToNpc,
    ReachLocation,
    EnterArea,
    CollectItem,
    EquipItem,
    UseItem,
    DefeatEnemy,
    DefeatGroup,
    ProtectNpc,
    EscortNpc,
    Survive,
    Interact,
    Examine,
    ActivateSwitch,
    OpenDoor,
    DeliverItem,
    BuyItem,
    SellItem,
    UseAbility,
    PerformCombo,
    DriveVehicle,
    ReachReputation,
    CompleteQuest,
    WaitForEvent,
    Custom(String),
}

impl CanonicalObjectiveKind {
    pub fn label(&self) -> &str {
        match self {
            Self::TalkToNpc => "TalkToNpc",
            Self::ReachLocation => "ReachLocation",
            Self::EnterArea => "EnterArea",
            Self::CollectItem => "CollectItem",
            Self::EquipItem => "EquipItem",
            Self::UseItem => "UseItem",
            Self::DefeatEnemy => "DefeatEnemy",
            Self::DefeatGroup => "DefeatGroup",
            Self::ProtectNpc => "ProtectNpc",
            Self::EscortNpc => "EscortNpc",
            Self::Survive => "Survive",
            Self::Interact => "Interact",
            Self::Examine => "Examine",
            Self::ActivateSwitch => "ActivateSwitch",
            Self::OpenDoor => "OpenDoor",
            Self::DeliverItem => "DeliverItem",
            Self::BuyItem => "BuyItem",
            Self::SellItem => "SellItem",
            Self::UseAbility => "UseAbility",
            Self::PerformCombo => "PerformCombo",
            Self::DriveVehicle => "DriveVehicle",
            Self::ReachReputation => "ReachReputation",
            Self::CompleteQuest => "CompleteQuest",
            Self::WaitForEvent => "WaitForEvent",
            Self::Custom(s) => s.as_str(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuestObjectiveSpec {
    pub objective_id: String,
    pub kind: CanonicalObjectiveKind,
    pub target_key: String,
    pub description: String,
    pub required_count: u32,
    #[serde(default)]
    pub current_count: u32,
    #[serde(default)]
    pub optional: bool,
    #[serde(default)]
    pub hidden: bool,
    #[serde(default)]
    pub assigned_npc_id: Option<String>,
    #[serde(default)]
    pub marker_pos: Option<[f32; 3]>,
    #[serde(default = "default_marker_radius")]
    pub marker_radius_m: f32,
    #[serde(default)]
    pub timeout_s: Option<f32>,
    #[serde(default)]
    pub elapsed_s: f32,
    #[serde(default)]
    pub extra_condition: DialogueCompoundCondition,
}

fn default_marker_radius() -> f32 {
    4.0
}

impl QuestObjectiveSpec {
    pub fn is_complete(&self) -> bool {
        self.current_count >= self.required_count.max(1)
    }
}

/// All 14 canonical rewards & consequences (`WS53`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum QuestRewardSpec {
    Experience(u64),
    Currency { currency_id: String, amount: u64 },
    Item { item_id: String, quantity: u32 },
    Equipment { item_id: String, auto_equip_slot: Option<String> },
    UnlockAbility { ability_id: String },
    ModifyReputation { faction_id: String, delta: i32 },
    ModifyRelationship { npc_id: String, delta: i32 },
    UnlockQuest { quest_id: String },
    UnlockArea { area_id: String },
    UnlockDialogue { npc_id: String, dialogue_id: String },
    MutateWorldState { key: String, value: NarrativeValue },
    TriggerCinematic { sequence_id: String },
    UnlockAchievement { achievement_id: String },
    EmitCustomEvent { event_name: String, payload_json: String },
}

/// Visual `QuestGraph` node types (`WS52`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum QuestGraphNodeKind {
    Start {
        next: Option<QuestNodeId>,
    },
    Objective {
        objective: QuestObjectiveSpec,
        next: Option<QuestNodeId>,
    },
    OptionalObjective {
        objective: QuestObjectiveSpec,
        next: Option<QuestNodeId>,
    },
    Sequence {
        steps: Vec<QuestNodeId>,
        next: Option<QuestNodeId>,
    },
    Parallel {
        branches: Vec<QuestNodeId>,
        next: Option<QuestNodeId>,
    },
    Branch {
        condition: DialogueCompoundCondition,
        true_next: Option<QuestNodeId>,
        false_next: Option<QuestNodeId>,
    },
    Condition {
        condition: DialogueCompoundCondition,
        next: Option<QuestNodeId>,
    },
    AndGate {
        required_predecessors: Vec<QuestNodeId>,
        next: Option<QuestNodeId>,
    },
    OrGate {
        accepted_predecessors: Vec<QuestNodeId>,
        next: Option<QuestNodeId>,
    },
    /// Alternative-path race (`WS52` canonical example: recover the guitar OR fight bare-handed ->
    /// whichever path finishes first records `winning_branch_flag` and converges into `converge_next`!).
    Race {
        candidates: Vec<(String, QuestNodeId)>,
        converge_next: Option<QuestNodeId>,
    },
    Timer {
        duration_s: f32,
        on_survive: Option<QuestNodeId>,
        on_expire: Option<QuestNodeId>,
    },
    EventListener {
        event_name: String,
        next: Option<QuestNodeId>,
    },
    Checkpoint {
        checkpoint_id: String,
        next: Option<QuestNodeId>,
    },
    Reward {
        transaction_id: String,
        rewards: Vec<QuestRewardSpec>,
        next: Option<QuestNodeId>,
    },
    Subquest {
        subquest_id: String,
        next: Option<QuestNodeId>,
    },
    Subgraph {
        subgraph_id: String,
        next: Option<QuestNodeId>,
    },
    Success,
    Failure {
        reason: String,
    },
}

impl QuestGraphNodeKind {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Start { .. } => "Quest Start",
            Self::Objective { .. } => "Objective",
            Self::OptionalObjective { .. } => "Optional Objective",
            Self::Sequence { .. } => "Sequence",
            Self::Parallel { .. } => "Parallel",
            Self::Branch { .. } => "Branch",
            Self::Condition { .. } => "Condition",
            Self::AndGate { .. } => "AND Gate",
            Self::OrGate { .. } => "OR Gate",
            Self::Race { .. } => "Race (Alt Paths)",
            Self::Timer { .. } => "Timer",
            Self::EventListener { .. } => "Event Listener",
            Self::Checkpoint { .. } => "Checkpoint",
            Self::Reward { .. } => "Reward & Consequences",
            Self::Subquest { .. } => "Subquest",
            Self::Subgraph { .. } => "Subgraph",
            Self::Success => "Quest Success",
            Self::Failure { .. } => "Quest Failure",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuestGraphNode {
    pub id: QuestNodeId,
    pub kind: QuestGraphNodeKind,
    #[serde(default)]
    pub editor_pos: [f32; 2],
    #[serde(default)]
    pub comment: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct QuestGraphAsset {
    pub quest_id: String,
    pub title: String,
    pub summary: String,
    pub category: QuestCategory,
    pub giver_npc_id: Option<String>,
    pub prerequisites: Vec<String>,
    pub unlock_condition: DialogueCompoundCondition,
    pub start_node: QuestNodeId,
    pub nodes: BTreeMap<QuestNodeId, QuestGraphNode>,
}

#[derive(Debug, Clone, Default)]
pub struct QuestValidationReport {
    pub missing_targets: Vec<(QuestNodeId, QuestNodeId)>,
    pub unreachable_nodes: Vec<QuestNodeId>,
    pub has_cycle: bool,
    pub missing_success_exit: bool,
    pub impossible_objectives: Vec<(QuestNodeId, String)>,
}

impl QuestValidationReport {
    pub fn is_valid(&self) -> bool {
        self.missing_targets.is_empty()
            && self.unreachable_nodes.is_empty()
            && !self.has_cycle
            && !self.missing_success_exit
            && self.impossible_objectives.is_empty()
    }
}

impl QuestGraphAsset {
    pub fn new(quest_id: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            quest_id: quest_id.into(),
            title: title.into(),
            start_node: 1,
            ..Default::default()
        }
    }

    pub fn add_node(&mut self, id: QuestNodeId, kind: QuestGraphNodeKind, pos: [f32; 2]) {
        self.nodes.insert(
            id,
            QuestGraphNode {
                id,
                kind,
                editor_pos: pos,
                comment: String::new(),
            },
        );
    }

    pub fn outgoing_of(&self, node: &QuestGraphNode) -> Vec<QuestNodeId> {
        match &node.kind {
            QuestGraphNodeKind::Start { next }
            | QuestGraphNodeKind::Objective { next, .. }
            | QuestGraphNodeKind::OptionalObjective { next, .. }
            | QuestGraphNodeKind::Condition { next, .. }
            | QuestGraphNodeKind::AndGate { next, .. }
            | QuestGraphNodeKind::OrGate { next, .. }
            | QuestGraphNodeKind::EventListener { next, .. }
            | QuestGraphNodeKind::Checkpoint { next, .. }
            | QuestGraphNodeKind::Reward { next, .. }
            | QuestGraphNodeKind::Subquest { next, .. }
            | QuestGraphNodeKind::Subgraph { next, .. } => next.iter().copied().collect(),
            QuestGraphNodeKind::Sequence { steps, next } => {
                steps.iter().chain(next.iter()).copied().collect()
            }
            QuestGraphNodeKind::Parallel { branches, next } => {
                branches.iter().chain(next.iter()).copied().collect()
            }
            QuestGraphNodeKind::Branch {
                true_next,
                false_next,
                ..
            } => true_next.iter().chain(false_next.iter()).copied().collect(),
            QuestGraphNodeKind::Race {
                candidates,
                converge_next,
            } => candidates
                .iter()
                .map(|(_, nid)| *nid)
                .chain(converge_next.iter().copied())
                .collect(),
            QuestGraphNodeKind::Timer {
                on_survive,
                on_expire,
                ..
            } => on_survive.iter().chain(on_expire.iter()).copied().collect(),
            QuestGraphNodeKind::Success | QuestGraphNodeKind::Failure { .. } => vec![],
        }
    }

    /// Validates missing references, cycles, unreachable nodes, exit paths & impossible objectives (`WS54`).
    pub fn validate(&self) -> QuestValidationReport {
        let mut rep = QuestValidationReport::default();
        if !self.nodes.contains_key(&self.start_node) {
            rep.missing_success_exit = true;
            return rep;
        }
        let mut visited = HashSet::new();
        let mut q = VecDeque::new();
        q.push_back(self.start_node);
        visited.insert(self.start_node);
        let mut found_success = false;

        while let Some(nid) = q.pop_front() {
            let Some(node) = self.nodes.get(&nid) else {
                continue;
            };
            if matches!(node.kind, QuestGraphNodeKind::Success) {
                found_success = true;
            }
            if let QuestGraphNodeKind::Objective { objective, .. }
            | QuestGraphNodeKind::OptionalObjective { objective, .. } = &node.kind
            {
                if objective.required_count == 0 || objective.target_key.trim().is_empty() {
                    rep.impossible_objectives
                        .push((nid, "Objective has empty target_key or 0 count".into()));
                }
            }
            for tgt in self.outgoing_of(node) {
                if !self.nodes.contains_key(&tgt) {
                    rep.missing_targets.push((nid, tgt));
                } else if visited.insert(tgt) {
                    q.push_back(tgt);
                }
            }
        }

        // Standard DFS cycle check
        fn dfs_cycle(
            g: &QuestGraphAsset,
            u: QuestNodeId,
            color: &mut HashMap<QuestNodeId, u8>,
        ) -> bool {
            color.insert(u, 1);
            if let Some(node) = g.nodes.get(&u) {
                for v in g.outgoing_of(node) {
                    match color.get(&v).copied().unwrap_or(0) {
                        1 => return true,
                        0 => {
                            if dfs_cycle(g, v, color) {
                                return true;
                            }
                        }
                        _ => {}
                    }
                }
            }
            color.insert(u, 2);
            false
        }
        let mut colors = HashMap::new();
        rep.has_cycle = dfs_cycle(self, self.start_node, &mut colors);
        rep.missing_success_exit = !found_success;
        rep.unreachable_nodes = self
            .nodes
            .keys()
            .copied()
            .filter(|id| !visited.contains(id))
            .collect();
        rep
    }
}

// ============================================================================
// WS56: WORLD STATE STORE & DECLARATIVE WORLD MUTATION ENGINE
// ============================================================================

/// Live world mutation executed when a `WorldMutationRule` triggers (`WS56`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum WorldReactionDirective {
    SetShopOpen { shop_id: String, open: bool },
    RelocateNpc { npc_persistent_id: String, new_position: [f32; 3] },
    SetFactionAttitude { faction_a: String, faction_b: String, attitude: FactionAttitude },
    SetDoorLocked { door_actor_id: u64, locked: bool, open: bool },
    SetQuestAvailable { quest_id: String },
    SpawnEnemyGroup { encounter_id: String, archetype_id: String, positions: Vec<[f32; 3]> },
    OverrideNpcDialogue { npc_persistent_id: String, dialogue_id: String },
    SetEntityActive { entity_name: String, active: bool },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorldMutationRule {
    pub rule_id: String,
    pub once_only: bool,
    pub condition: DialogueCompoundCondition,
    pub reactions: Vec<WorldReactionDirective>,
}

/// Canonical Global + Scoped World State Store (`WS56`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WorldStateStore {
    pub persistent_global: BTreeMap<String, NarrativeValue>,
    #[serde(skip)]
    pub transient_session: BTreeMap<String, NarrativeValue>,
    pub gameplay_tags: HashSet<String>,
    pub entity_states: BTreeMap<String, BTreeMap<String, NarrativeValue>>,
    pub area_states: BTreeMap<String, BTreeMap<String, NarrativeValue>>,
    pub quest_states: BTreeMap<String, BTreeMap<String, NarrativeValue>>,
    pub player_states: BTreeMap<String, NarrativeValue>,
    pub rules: Vec<WorldMutationRule>,
    pub fired_once_rules: HashSet<String>,
}

impl WorldStateStore {
    pub const PERSISTENCE_KEY: &'static str = "__dragon_world_state_v1";

    pub fn set_persistent(&mut self, key: impl Into<String>, value: NarrativeValue) {
        self.persistent_global.insert(key.into(), value);
    }

    pub fn set_transient(&mut self, key: impl Into<String>, value: NarrativeValue) {
        self.transient_session.insert(key.into(), value);
    }

    pub fn get_value(&self, key: &str) -> Option<&NarrativeValue> {
        self.transient_session
            .get(key)
            .or_else(|| self.persistent_global.get(key))
    }

    pub fn set_entity_var(
        &mut self,
        entity_id: impl Into<String>,
        key: impl Into<String>,
        val: NarrativeValue,
    ) {
        self.entity_states
            .entry(entity_id.into())
            .or_default()
            .insert(key.into(), val);
    }

    pub fn set_area_var(
        &mut self,
        area_id: impl Into<String>,
        key: impl Into<String>,
        val: NarrativeValue,
    ) {
        self.area_states
            .entry(area_id.into())
            .or_default()
            .insert(key.into(), val);
    }

    /// Evaluates all `WorldMutationRule`s against current `DialogueWorldQuery` + `NarrativeMemory`,
    /// returning newly triggered `WorldReactionDirective`s (`WS56`).
    pub fn evaluate_world_mutations(
        &mut self,
        mut query: DialogueWorldQuery,
        memory: &NarrativeMemory,
    ) -> Vec<WorldReactionDirective> {
        for (k, v) in &self.persistent_global {
            query.world_state.insert(k.clone(), v.clone());
        }
        for (k, v) in &self.transient_session {
            query.world_state.insert(k.clone(), v.clone());
        }
        let mut out = Vec::new();
        for rule in &self.rules {
            if rule.once_only && self.fired_once_rules.contains(&rule.rule_id) {
                continue;
            }
            if rule.condition.evaluate(&query, memory) {
                if rule.once_only {
                    self.fired_once_rules.insert(rule.rule_id.clone());
                }
                out.extend(rule.reactions.clone());
            }
        }
        out
    }

    pub fn save_to_persistence(&self, pm: &mut PersistenceManager) {
        if let Ok(json_str) = serde_json::to_string(self) {
            pm.set_global_flag(Self::PERSISTENCE_KEY, serde_json::Value::String(json_str));
        } else if let Ok(val) = serde_json::to_value(self) {
            pm.set_global_flag(Self::PERSISTENCE_KEY, val);
        }
    }

    pub fn load_from_persistence(&mut self, pm: &PersistenceManager) -> bool {
        if let Some(v) = pm.get_global_flag(Self::PERSISTENCE_KEY) {
            let parsed = match v {
                serde_json::Value::String(s) => serde_json::from_str::<Self>(s),
                other => serde_json::from_value::<Self>(other.clone()),
            };
            if let Ok(restored) = parsed {
                *self = restored;
                return true;
            }
        }
        false
    }
}

// ============================================================================
// DRAGONQUEST RUNTIME EXECUTION & UI VIEWMODEL (`WS50–WS55`)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActiveQuestInstance {
    pub quest_id: String,
    pub state: CanonicalQuestState,
    pub active_nodes: Vec<QuestNodeId>,
    pub completed_nodes: HashSet<QuestNodeId>,
    pub live_objectives: BTreeMap<QuestNodeId, QuestObjectiveSpec>,
    pub live_timers: BTreeMap<QuestNodeId, f32>,
    pub race_owners: BTreeMap<QuestNodeId, (Vec<(String, QuestNodeId)>, Option<QuestNodeId>)>,
    pub winning_branches: BTreeMap<QuestNodeId, String>,
    pub last_checkpoint: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum QuestNotificationKind {
    NewQuestAccepted,
    ObjectiveUpdated,
    QuestCompleted,
    QuestFailed,
    RewardGranted,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuestNotificationEvent {
    pub quest_id: String,
    pub quest_title: String,
    pub kind: QuestNotificationKind,
    pub detail: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct QuestUiViewModel {
    pub tracked_quest_id: Option<String>,
    pub tracked_title: String,
    pub tracked_objectives: Vec<(String, u32, u32, bool)>, // (desc, cur, req, done)
    pub map_markers: Vec<(String, [f32; 3], f32)>,         // (label, pos, radius)
    pub journal_entries: Vec<(String, String, QuestCategory, CanonicalQuestState)>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DragonQuestRuntime {
    pub assets: BTreeMap<String, QuestGraphAsset>,
    pub instances: BTreeMap<String, ActiveQuestInstance>,
    pub tracked_quest_id: Option<String>,
    /// Guarantees idempotent reward transactions — a `transaction_id` is NEVER granted twice (`WS53`)!
    pub granted_reward_transactions: HashSet<String>,
    pub processed_event_uids: HashSet<String>,
    pub pending_rewards: Vec<(String, QuestRewardSpec)>,
    pub notifications: Vec<QuestNotificationEvent>,
}

impl DragonQuestRuntime {
    pub const PERSISTENCE_KEY: &'static str = "__dragon_quest_runtime_v1";

    pub fn new() -> Self {
        Self::default()
    }

    pub fn register_quest(&mut self, asset: QuestGraphAsset) {
        let qid = asset.quest_id.clone();
        let initial_state = if asset.prerequisites.is_empty() {
            CanonicalQuestState::Available
        } else {
            CanonicalQuestState::Locked
        };
        self.assets.insert(qid.clone(), asset);
        self.instances.entry(qid.clone()).or_insert_with(|| ActiveQuestInstance {
            quest_id: qid,
            state: initial_state,
            active_nodes: Vec::new(),
            completed_nodes: HashSet::new(),
            live_objectives: BTreeMap::new(),
            live_timers: BTreeMap::new(),
            race_owners: BTreeMap::new(),
            winning_branches: BTreeMap::new(),
            last_checkpoint: None,
        });
    }

    /// Starts / accepts a quest and enters its `start_node` (`WS50`, `WS52`).
    pub fn start_quest(
        &mut self,
        quest_id: &str,
        world: &DialogueWorldQuery,
        memory: &NarrativeMemory,
    ) -> Result<(), String> {
        let asset = self
            .assets
            .get(quest_id)
            .cloned()
            .ok_or_else(|| format!("Quest '{quest_id}' not registered"))?;
        for pre in &asset.prerequisites {
            let done = self
                .instances
                .get(pre)
                .map(|i| i.state.is_finished_success())
                .unwrap_or(false);
            if !done {
                return Err(format!("Prerequisite quest '{pre}' not completed"));
            }
        }
        if !asset.unlock_condition.evaluate(world, memory) {
            return Err(format!("Unlock condition failed for quest '{quest_id}'"));
        }
        if let Some(inst) = self.instances.get(quest_id) {
            if inst.state.is_finished_success() && asset.category != QuestCategory::RepeatableQuest
            {
                return Err(format!("Quest '{quest_id}' is already completed"));
            }
        }

        let inst = self.instances.entry(quest_id.to_string()).or_insert_with(|| {
            ActiveQuestInstance {
                quest_id: quest_id.to_string(),
                state: CanonicalQuestState::Active,
                active_nodes: Vec::new(),
                completed_nodes: HashSet::new(),
                live_objectives: BTreeMap::new(),
                live_timers: BTreeMap::new(),
                race_owners: BTreeMap::new(),
                winning_branches: BTreeMap::new(),
                last_checkpoint: None,
            }
        });
        inst.state = CanonicalQuestState::Active;
        inst.active_nodes.clear();
        inst.completed_nodes.clear();
        inst.live_objectives.clear();
        inst.live_timers.clear();
        inst.race_owners.clear();

        if self.tracked_quest_id.is_none() {
            self.tracked_quest_id = Some(quest_id.to_string());
        }
        self.notifications.push(QuestNotificationEvent {
            quest_id: quest_id.to_string(),
            quest_title: asset.title.clone(),
            kind: QuestNotificationKind::NewQuestAccepted,
            detail: asset.summary.clone(),
        });

        self.enter_node(quest_id, asset.start_node, world, memory, &mut WorldStateStore::default());
        Ok(())
    }

    fn enter_node(
        &mut self,
        quest_id: &str,
        node_id: QuestNodeId,
        world: &DialogueWorldQuery,
        memory: &NarrativeMemory,
        world_state: &mut WorldStateStore,
    ) {
        let Some(asset) = self.assets.get(quest_id).cloned() else {
            return;
        };
        let Some(node) = asset.nodes.get(&node_id).cloned() else {
            return;
        };

        match node.kind {
            QuestGraphNodeKind::Start { next } => {
                self.mark_node_done(quest_id, node_id);
                if let Some(nx) = next {
                    self.enter_node(quest_id, nx, world, memory, world_state);
                }
            }
            QuestGraphNodeKind::Objective { objective, .. }
            | QuestGraphNodeKind::OptionalObjective { objective, .. } => {
                if let Some(inst) = self.instances.get_mut(quest_id) {
                    if !inst.active_nodes.contains(&node_id) {
                        inst.active_nodes.push(node_id);
                    }
                    inst.live_objectives.insert(node_id, objective);
                }
            }
            QuestGraphNodeKind::Sequence { steps, .. } => {
                if let Some(&first) = steps.first() {
                    if let Some(inst) = self.instances.get_mut(quest_id) {
                        if !inst.active_nodes.contains(&node_id) {
                            inst.active_nodes.push(node_id);
                        }
                    }
                    self.enter_node(quest_id, first, world, memory, world_state);
                }
            }
            QuestGraphNodeKind::Parallel { branches, .. } => {
                if let Some(inst) = self.instances.get_mut(quest_id) {
                    if !inst.active_nodes.contains(&node_id) {
                        inst.active_nodes.push(node_id);
                    }
                }
                for b in branches {
                    self.enter_node(quest_id, b, world, memory, world_state);
                }
            }
            QuestGraphNodeKind::Branch {
                condition,
                true_next,
                false_next,
            } => {
                self.mark_node_done(quest_id, node_id);
                let chosen = if condition.evaluate(world, memory) {
                    true_next
                } else {
                    false_next
                };
                if let Some(nx) = chosen {
                    self.enter_node(quest_id, nx, world, memory, world_state);
                }
            }
            QuestGraphNodeKind::Condition { condition, next } => {
                if condition.evaluate(world, memory) {
                    self.mark_node_done(quest_id, node_id);
                    if let Some(nx) = next {
                        self.enter_node(quest_id, nx, world, memory, world_state);
                    }
                } else if let Some(inst) = self.instances.get_mut(quest_id) {
                    if !inst.active_nodes.contains(&node_id) {
                        inst.active_nodes.push(node_id);
                    }
                }
            }
            QuestGraphNodeKind::AndGate {
                required_predecessors,
                next,
            } => {
                let all_done = self
                    .instances
                    .get(quest_id)
                    .map(|i| {
                        required_predecessors
                            .iter()
                            .all(|p| i.completed_nodes.contains(p))
                    })
                    .unwrap_or(false);
                if all_done {
                    self.mark_node_done(quest_id, node_id);
                    if let Some(nx) = next {
                        self.enter_node(quest_id, nx, world, memory, world_state);
                    }
                }
            }
            QuestGraphNodeKind::OrGate {
                accepted_predecessors,
                next,
            } => {
                let already_completed = self
                    .instances
                    .get(quest_id)
                    .map(|i| i.completed_nodes.contains(&node_id))
                    .unwrap_or(false);
                let any_done = self
                    .instances
                    .get(quest_id)
                    .map(|i| {
                        accepted_predecessors
                            .iter()
                            .any(|p| i.completed_nodes.contains(p))
                    })
                    .unwrap_or(false);
                if !already_completed && any_done {
                    self.mark_node_done(quest_id, node_id);
                    if let Some(nx) = next {
                        self.enter_node(quest_id, nx, world, memory, world_state);
                    }
                }
            }
            QuestGraphNodeKind::Race {
                candidates,
                converge_next,
            } => {
                if let Some(inst) = self.instances.get_mut(quest_id) {
                    if !inst.active_nodes.contains(&node_id) {
                        inst.active_nodes.push(node_id);
                    }
                    inst.race_owners
                        .insert(node_id, (candidates.clone(), converge_next));
                }
                for (_label, cid) in candidates {
                    self.enter_node(quest_id, cid, world, memory, world_state);
                }
            }
            QuestGraphNodeKind::Timer { duration_s, .. } => {
                if let Some(inst) = self.instances.get_mut(quest_id) {
                    if !inst.active_nodes.contains(&node_id) {
                        inst.active_nodes.push(node_id);
                    }
                    inst.live_timers.insert(node_id, duration_s.max(0.1));
                }
            }
            QuestGraphNodeKind::EventListener { .. } => {
                if let Some(inst) = self.instances.get_mut(quest_id) {
                    if !inst.active_nodes.contains(&node_id) {
                        inst.active_nodes.push(node_id);
                    }
                }
            }
            QuestGraphNodeKind::Checkpoint {
                checkpoint_id,
                next,
            } => {
                if let Some(inst) = self.instances.get_mut(quest_id) {
                    inst.last_checkpoint = Some(checkpoint_id);
                }
                self.mark_node_done(quest_id, node_id);
                if let Some(nx) = next {
                    self.enter_node(quest_id, nx, world, memory, world_state);
                }
            }
            QuestGraphNodeKind::Reward {
                transaction_id,
                rewards,
                next,
            } => {
                let tx_key = format!("{}::{}", quest_id, transaction_id);
                if self.granted_reward_transactions.insert(tx_key.clone()) {
                    for r in &rewards {
                        if let QuestRewardSpec::MutateWorldState { key, value } = r {
                            world_state.set_persistent(key.clone(), value.clone());
                        }
                        self.pending_rewards.push((tx_key.clone(), r.clone()));
                    }
                    self.notifications.push(QuestNotificationEvent {
                        quest_id: quest_id.to_string(),
                        quest_title: asset.title.clone(),
                        kind: QuestNotificationKind::RewardGranted,
                        detail: format!("Granted {} rewards ({})", rewards.len(), transaction_id),
                    });
                }
                self.mark_node_done(quest_id, node_id);
                if let Some(nx) = next {
                    self.enter_node(quest_id, nx, world, memory, world_state);
                }
            }
            QuestGraphNodeKind::Subquest { subquest_id, next } => {
                let _ = self.start_quest(&subquest_id, world, memory);
                self.mark_node_done(quest_id, node_id);
                if let Some(nx) = next {
                    self.enter_node(quest_id, nx, world, memory, world_state);
                }
            }
            QuestGraphNodeKind::Subgraph { next, .. } => {
                self.mark_node_done(quest_id, node_id);
                if let Some(nx) = next {
                    self.enter_node(quest_id, nx, world, memory, world_state);
                }
            }
            QuestGraphNodeKind::Success => {
                self.mark_node_done(quest_id, node_id);
                if let Some(inst) = self.instances.get_mut(quest_id) {
                    inst.state = CanonicalQuestState::Completed;
                    inst.active_nodes.clear();
                    inst.live_objectives.clear();
                }
                self.notifications.push(QuestNotificationEvent {
                    quest_id: quest_id.to_string(),
                    quest_title: asset.title,
                    kind: QuestNotificationKind::QuestCompleted,
                    detail: "Quest completed!".into(),
                });
                self.refresh_unlocked_quests();
            }
            QuestGraphNodeKind::Failure { reason } => {
                if let Some(inst) = self.instances.get_mut(quest_id) {
                    inst.state = CanonicalQuestState::Failed;
                    inst.active_nodes.clear();
                }
                self.notifications.push(QuestNotificationEvent {
                    quest_id: quest_id.to_string(),
                    quest_title: asset.title,
                    kind: QuestNotificationKind::QuestFailed,
                    detail: reason,
                });
            }
        }
    }

    fn mark_node_done(&mut self, quest_id: &str, node_id: QuestNodeId) {
        if let Some(inst) = self.instances.get_mut(quest_id) {
            inst.active_nodes.retain(|&n| n != node_id);
            inst.live_objectives.remove(&node_id);
            inst.live_timers.remove(&node_id);
            inst.completed_nodes.insert(node_id);
        }
    }

    fn refresh_unlocked_quests(&mut self) {
        let completed: HashSet<String> = self
            .instances
            .values()
            .filter(|i| i.state.is_finished_success())
            .map(|i| i.quest_id.clone())
            .collect();
        for (qid, asset) in &self.assets {
            if let Some(inst) = self.instances.get_mut(qid) {
                if inst.state == CanonicalQuestState::Locked
                    && asset.prerequisites.iter().all(|p| completed.contains(p))
                {
                    inst.state = CanonicalQuestState::Available;
                }
            }
        }
    }

    /// Notifies all active quests of a gameplay objective/event (`WS51`, `WS52`) with optional
    /// `event_uid` deduplication so duplicate triggers never double-increment counters!
    pub fn notify_objective_event(
        &mut self,
        event_uid: Option<&str>,
        kind: &CanonicalObjectiveKind,
        target_key: &str,
        delta: u32,
        world: &DialogueWorldQuery,
        memory: &NarrativeMemory,
        world_state: &mut WorldStateStore,
    ) {
        if let Some(uid) = event_uid {
            if !self.processed_event_uids.insert(uid.to_string()) {
                return;
            }
        }

        let active_qids: Vec<String> = self
            .instances
            .values()
            .filter(|i| i.state.is_in_progress())
            .map(|i| i.quest_id.clone())
            .collect();

        for qid in active_qids {
            let Some(asset) = self.assets.get(&qid).cloned() else {
                continue;
            };
            let mut newly_completed_nodes = Vec::new();

            if let Some(inst) = self.instances.get_mut(&qid) {
                for (&nid, obj) in &mut inst.live_objectives {
                    if &obj.kind == kind
                        && (obj.target_key == target_key || obj.target_key == "*")
                        && obj.extra_condition.evaluate(world, memory)
                        && !obj.is_complete()
                    {
                        obj.current_count =
                            (obj.current_count + delta.max(1)).min(obj.required_count.max(1));
                        self.notifications.push(QuestNotificationEvent {
                            quest_id: qid.clone(),
                            quest_title: asset.title.clone(),
                            kind: QuestNotificationKind::ObjectiveUpdated,
                            detail: format!(
                                "{} ({}/{})",
                                obj.description, obj.current_count, obj.required_count
                            ),
                        });
                        if obj.is_complete() {
                            newly_completed_nodes.push(nid);
                        }
                    }
                }

                // EventListener nodes
                for &nid in &inst.active_nodes {
                    if let Some(QuestGraphNode {
                        kind: QuestGraphNodeKind::EventListener { event_name, .. },
                        ..
                    }) = asset.nodes.get(&nid)
                    {
                        if event_name == target_key {
                            newly_completed_nodes.push(nid);
                        }
                    }
                }
            }

            for done_nid in newly_completed_nodes {
                self.complete_and_propagate(&qid, done_nid, world, memory, world_state);
            }
        }
    }

    fn complete_and_propagate(
        &mut self,
        quest_id: &str,
        done_nid: QuestNodeId,
        world: &DialogueWorldQuery,
        memory: &NarrativeMemory,
        world_state: &mut WorldStateStore,
    ) {
        self.mark_node_done(quest_id, done_nid);
        let Some(asset) = self.assets.get(quest_id).cloned() else {
            return;
        };

        // 1. Direct outgoing transition
        if let Some(node) = asset.nodes.get(&done_nid) {
            match &node.kind {
                QuestGraphNodeKind::Objective { next: Some(nx), .. }
                | QuestGraphNodeKind::OptionalObjective { next: Some(nx), .. }
                | QuestGraphNodeKind::EventListener { next: Some(nx), .. } => {
                    self.enter_node(quest_id, *nx, world, memory, world_state);
                }
                _ => {}
            }
        }

        // 2. Check active Race, Parallel, Sequence, AndGate, OrGate containers!
        let active_containers: Vec<QuestNodeId> = self
            .instances
            .get(quest_id)
            .map(|i| i.active_nodes.clone())
            .unwrap_or_default();

        for cnid in active_containers {
            let Some(cnode) = asset.nodes.get(&cnid) else {
                continue;
            };
            match &cnode.kind {
                QuestGraphNodeKind::Race {
                    candidates,
                    converge_next,
                } => {
                    if let Some((branch_name, _)) =
                        candidates.iter().find(|(_, cid)| *cid == done_nid)
                    {
                        // Cancel losing race branches and record winning branch flag in WorldState!
                        if let Some(inst) = self.instances.get_mut(quest_id) {
                            for (_, loser_id) in candidates {
                                inst.active_nodes.retain(|&x| x != *loser_id);
                                inst.live_objectives.remove(loser_id);
                            }
                            inst.winning_branches.insert(cnid, branch_name.clone());
                            inst.race_owners.remove(&cnid);
                        }
                        world_state.set_persistent(
                            format!("quest.{}.race_{}", quest_id, cnid),
                            NarrativeValue::String(branch_name.clone()),
                        );
                        self.mark_node_done(quest_id, cnid);
                        if let Some(conv) = converge_next {
                            self.enter_node(quest_id, *conv, world, memory, world_state);
                        }
                    }
                }
                QuestGraphNodeKind::Parallel { branches, next } => {
                    let all_done = self
                        .instances
                        .get(quest_id)
                        .map(|i| branches.iter().all(|b| i.completed_nodes.contains(b)))
                        .unwrap_or(false);
                    if all_done {
                        self.mark_node_done(quest_id, cnid);
                        if let Some(nx) = next {
                            self.enter_node(quest_id, *nx, world, memory, world_state);
                        }
                    }
                }
                QuestGraphNodeKind::Sequence { steps, next } => {
                    if let Some(pos) = steps.iter().position(|&s| s == done_nid) {
                        if let Some(&next_step) = steps.get(pos + 1) {
                            self.enter_node(quest_id, next_step, world, memory, world_state);
                        } else {
                            self.mark_node_done(quest_id, cnid);
                            if let Some(nx) = next {
                                self.enter_node(quest_id, *nx, world, memory, world_state);
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }

    pub fn build_ui_view_model(&self) -> QuestUiViewModel {
        let mut vm = QuestUiViewModel {
            tracked_quest_id: self.tracked_quest_id.clone(),
            ..Default::default()
        };
        for (qid, inst) in &self.instances {
            if let Some(asset) = self.assets.get(qid) {
                if asset.category != QuestCategory::HiddenQuest
                    || inst.state != CanonicalQuestState::Locked
                {
                    vm.journal_entries.push((
                        qid.clone(),
                        asset.title.clone(),
                        asset.category,
                        inst.state.clone(),
                    ));
                }
                if self.tracked_quest_id.as_deref() == Some(qid.as_str()) {
                    vm.tracked_title = asset.title.clone();
                    for obj in inst.live_objectives.values() {
                        if !obj.hidden {
                            vm.tracked_objectives.push((
                                obj.description.clone(),
                                obj.current_count,
                                obj.required_count,
                                obj.is_complete(),
                            ));
                            if let Some(mp) = obj.marker_pos {
                                vm.map_markers.push((
                                    obj.description.clone(),
                                    mp,
                                    obj.marker_radius_m,
                                ));
                            }
                        }
                    }
                }
            }
        }
        vm
    }

    pub fn save_to_persistence(&self, pm: &mut PersistenceManager) {
        if let Ok(json_str) = serde_json::to_string(self) {
            pm.set_global_flag(Self::PERSISTENCE_KEY, serde_json::Value::String(json_str));
        } else if let Ok(val) = serde_json::to_value(self) {
            pm.set_global_flag(Self::PERSISTENCE_KEY, val);
        }
    }

    pub fn load_from_persistence(&mut self, pm: &PersistenceManager) -> bool {
        if let Some(val) = pm.get_global_flag(Self::PERSISTENCE_KEY) {
            let parsed = match val {
                serde_json::Value::String(s) => serde_json::from_str::<Self>(s),
                other => serde_json::from_value::<Self>(other.clone()),
            };
            if let Ok(restored) = parsed {
                let known_assets = std::mem::take(&mut self.assets);
                *self = restored;
                for (k, v) in known_assets {
                    self.assets.entry(k).or_insert(v);
                }
                return true;
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn branching_race_convergence_idempotent_rewards_and_world_state_mutations() {
        let mut q = QuestGraphAsset::new("quest.reclaim_square", "Reclaim the Square");
        q.category = QuestCategory::BranchingQuest;
        q.start_node = 1;
        q.add_node(1, QuestGraphNodeKind::Start { next: Some(2) }, [0.0, 0.0]);
        q.add_node(
            2,
            QuestGraphNodeKind::Objective {
                objective: QuestObjectiveSpec {
                    objective_id: "talk_mentor".into(),
                    kind: CanonicalObjectiveKind::TalkToNpc,
                    target_key: "npc.mentor".into(),
                    description: "Talk to the Mentor".into(),
                    required_count: 1,
                    current_count: 0,
                    optional: false,
                    hidden: false,
                    assigned_npc_id: Some("npc.mentor".into()),
                    marker_pos: Some([4.0, 0.0, -4.0]),
                    marker_radius_m: 3.0,
                    timeout_s: None,
                    elapsed_s: 0.0,
                    extra_condition: DialogueCompoundCondition::Always,
                },
                next: Some(3),
            },
            [200.0, 0.0],
        );
        // Node 3: Race between Path A ("armed": collect weapon) OR Path B ("brawler": defeat vanguard bare-handed)
        // Both converge into Node 6 (Boss objective)!
        q.add_node(
            3,
            QuestGraphNodeKind::Race {
                candidates: vec![("armed".into(), 4), ("brawler".into(), 5)],
                converge_next: Some(6),
            },
            [400.0, 0.0],
        );
        q.add_node(
            4,
            QuestGraphNodeKind::Objective {
                objective: QuestObjectiveSpec {
                    objective_id: "get_weapon".into(),
                    kind: CanonicalObjectiveKind::CollectItem,
                    target_key: "weapon.signature".into(),
                    description: "Recover your weapon".into(),
                    required_count: 1,
                    current_count: 0,
                    optional: false,
                    hidden: false,
                    assigned_npc_id: None,
                    marker_pos: Some([12.0, 0.0, -8.0]),
                    marker_radius_m: 2.5,
                    timeout_s: None,
                    elapsed_s: 0.0,
                    extra_condition: DialogueCompoundCondition::Always,
                },
                next: None,
            },
            [600.0, -80.0],
        );
        q.add_node(
            5,
            QuestGraphNodeKind::Objective {
                objective: QuestObjectiveSpec {
                    objective_id: "bare_handed".into(),
                    kind: CanonicalObjectiveKind::DefeatGroup,
                    target_key: "squad.vanguard".into(),
                    description: "Defeat vanguard bare-handed".into(),
                    required_count: 3,
                    current_count: 0,
                    optional: false,
                    hidden: false,
                    assigned_npc_id: None,
                    marker_pos: None,
                    marker_radius_m: 5.0,
                    timeout_s: None,
                    elapsed_s: 0.0,
                    extra_condition: DialogueCompoundCondition::Always,
                },
                next: None,
            },
            [600.0, 80.0],
        );
        q.add_node(
            6,
            QuestGraphNodeKind::Objective {
                objective: QuestObjectiveSpec {
                    objective_id: "defeat_boss".into(),
                    kind: CanonicalObjectiveKind::DefeatEnemy,
                    target_key: "boss.leader".into(),
                    description: "Defeat the Leader".into(),
                    required_count: 1,
                    current_count: 0,
                    optional: false,
                    hidden: false,
                    assigned_npc_id: None,
                    marker_pos: Some([0.0, 0.0, -20.0]),
                    marker_radius_m: 6.0,
                    timeout_s: None,
                    elapsed_s: 0.0,
                    extra_condition: DialogueCompoundCondition::Always,
                },
                next: Some(7),
            },
            [850.0, 0.0],
        );
        q.add_node(
            7,
            QuestGraphNodeKind::Reward {
                transaction_id: "tx_square_victory".into(),
                rewards: vec![
                    QuestRewardSpec::Experience(500),
                    QuestRewardSpec::Currency {
                        currency_id: "credits".into(),
                        amount: 250,
                    },
                    QuestRewardSpec::MutateWorldState {
                        key: "square_liberated".into(),
                        value: NarrativeValue::Bool(true),
                    },
                ],
                next: Some(8),
            },
            [1080.0, 0.0],
        );
        q.add_node(8, QuestGraphNodeKind::Success, [1280.0, 0.0]);

        assert!(q.validate().is_valid());

        let mut rt = DragonQuestRuntime::new();
        let mut ws = WorldStateStore::default();
        ws.rules.push(WorldMutationRule {
            rule_id: "open_district_shop_after_liberation".into(),
            once_only: true,
            condition: DialogueCompoundCondition::WorldState {
                key: "square_liberated".into(),
                op: CompareOp::Equals,
                expected: NarrativeValue::Bool(true),
            },
            reactions: vec![
                WorldReactionDirective::SetShopOpen {
                    shop_id: "shop.gear".into(),
                    open: true,
                },
                WorldReactionDirective::OverrideNpcDialogue {
                    npc_persistent_id: "npc.mentor".into(),
                    dialogue_id: "DLG_PostVictory".into(),
                },
            ],
        });

        let wq = DialogueWorldQuery::default();
        let mem = NarrativeMemory::default();
        rt.register_quest(q);
        rt.start_quest("quest.reclaim_square", &wq, &mem).unwrap();

        // Step 1: Talk to mentor -> activates Race (armed vs brawler)
        rt.notify_objective_event(
            Some("ev_1"),
            &CanonicalObjectiveKind::TalkToNpc,
            "npc.mentor",
            1,
            &wq,
            &mem,
            &mut ws,
        );
        assert_eq!(rt.instances["quest.reclaim_square"].live_objectives.len(), 2);

        // Step 2: Player chooses Path B ("brawler": defeats 3 vanguard bare-handed) -> converges to Node 6!
        rt.notify_objective_event(
            Some("ev_2"),
            &CanonicalObjectiveKind::DefeatGroup,
            "squad.vanguard",
            3,
            &wq,
            &mem,
            &mut ws,
        );
        assert_eq!(
            ws.get_value("quest.quest.reclaim_square.race_3"),
            Some(&NarrativeValue::String("brawler".into()))
        );
        assert!(rt.instances["quest.reclaim_square"]
            .live_objectives
            .contains_key(&6));

        // Step 3: Defeat boss -> grants Reward ONCE and reaches Success!
        rt.notify_objective_event(
            Some("ev_3"),
            &CanonicalObjectiveKind::DefeatEnemy,
            "boss.leader",
            1,
            &wq,
            &mem,
            &mut ws,
        );
        assert_eq!(
            rt.instances["quest.reclaim_square"].state,
            CanonicalQuestState::Completed
        );
        assert_eq!(rt.pending_rewards.len(), 3);

        // Attempt re-entering Reward node #7 -> idempotent guard prevents double reward grant!
        rt.enter_node("quest.reclaim_square", 7, &wq, &mem, &mut ws);
        assert_eq!(
            rt.pending_rewards.len(),
            3,
            "Reward transaction must NEVER be granted twice!"
        );

        // Evaluate WorldStateStore rules -> opens shop & updates mentor dialogue!
        let reactions = ws.evaluate_world_mutations(wq, &mem);
        assert_eq!(reactions.len(), 2);
    }
}
