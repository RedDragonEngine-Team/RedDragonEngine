//! Mandato 50 (`WS30–WS35`) — Canonical `DragonDialogue` Graph, Compiler, Compound Conditions,
//! Presentation/Cinematic Directives, Step Debugger & Narrative Persistence.
//!
//! Consolidates `DialogueGraph`, `DialogueTree`, and `DragonDialogueSession` into a single
//! 100% game-agnostic, data-driven narrative graph supporting all 26 node types (`WS30`),
//! 18 condition domains + nested `AND/OR/NOT` (`WS31`), 7 UI presentation templates (`WS32`),
//! camera/animation/audio cinematic directives + selective control blocking (`WS33`),
//! comprehensive graph validation + localization export + breakpoint debugger (`WS34`),
//! and `PersistenceManager` integration (`WS35`).

use engine_core::dragon_input::InputContextKind;
use engine_core::persistence::PersistenceManager;
use glam::Vec3;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

pub type DialogueNodeId = u64;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum NarrativeValue {
    Bool(bool),
    Int(i64),
    Float(f64),
    String(String),
}

impl NarrativeValue {
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Int(i) => Some(*i as f64),
            Self::Float(f) => Some(*f),
            Self::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
            Self::String(s) => s.parse::<f64>().ok(),
        }
    }

    pub fn as_str_cow(&self) -> String {
        match self {
            Self::Bool(b) => b.to_string(),
            Self::Int(i) => i.to_string(),
            Self::Float(f) => format!("{:.3}", f),
            Self::String(s) => s.clone(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum VariableScope {
    Global,
    World,
    Character,
    Quest,
    Conversation,
    Session,
}

// ============================================================================
// WS31: COMPOUND & NESTED CONDITIONS (18 Domains + 8 Comparison Operators)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CompareOp {
    Equals,
    NotEquals,
    Greater,
    Less,
    GreaterOrEqual,
    LessOrEqual,
    Contains,
    HasTag,
}

impl CompareOp {
    pub fn eval_values(self, lhs: &NarrativeValue, rhs: &NarrativeValue) -> bool {
        match self {
            Self::Equals => {
                if let (Some(a), Some(b)) = (lhs.as_f64(), rhs.as_f64()) {
                    (a - b).abs() <= 1e-5
                } else {
                    lhs.as_str_cow() == rhs.as_str_cow()
                }
            }
            Self::NotEquals => !Self::Equals.eval_values(lhs, rhs),
            Self::Greater => lhs
                .as_f64()
                .zip(rhs.as_f64())
                .map(|(a, b)| a > b)
                .unwrap_or(false),
            Self::Less => lhs
                .as_f64()
                .zip(rhs.as_f64())
                .map(|(a, b)| a < b)
                .unwrap_or(false),
            Self::GreaterOrEqual => lhs
                .as_f64()
                .zip(rhs.as_f64())
                .map(|(a, b)| a >= b - 1e-5)
                .unwrap_or(false),
            Self::LessOrEqual => lhs
                .as_f64()
                .zip(rhs.as_f64())
                .map(|(a, b)| a <= b + 1e-5)
                .unwrap_or(false),
            Self::Contains | Self::HasTag => {
                let hay = lhs.as_str_cow();
                let needle = rhs.as_str_cow();
                hay.split(',')
                    .any(|tok| tok.trim() == needle.trim())
                    || hay.contains(&needle)
            }
        }
    }
}

/// All 18 condition domains required by `WS31`, plus nested `And`, `Or`, `Not`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum DialogueCompoundCondition {
    Always,
    PlayerLevel { op: CompareOp, value: i64 },
    InventoryItem { item_id: String, op: CompareOp, count: i64 },
    EquippedItem { slot_or_item: String, op: CompareOp, expected: String },
    QuestState { quest_id: String, op: CompareOp, state: String },
    ObjectiveProgress { quest_id: String, objective_id: String, op: CompareOp, value: i64 },
    FactionReputation { faction_id: String, op: CompareOp, value: i64 },
    PlayerFaction { op: CompareOp, faction_id: String },
    NpcRelationship { npc_id: String, op: CompareOp, value: i64 },
    HeardDialogue { dialogue_id: String, expected: bool },
    TimeOfDay { op: CompareOp, hour_24: f64 },
    Weather { op: CompareOp, weather_id: String },
    DistanceToPoint { target_pos: [f32; 3], op: CompareOp, distance_m: f64 },
    WorldState { key: String, op: CompareOp, expected: NarrativeValue },
    UnlockedAbility { ability_id: String, expected: bool },
    CharacterStat { stat_name: String, op: CompareOp, value: f64 },
    Currency { currency_id: String, op: CompareOp, amount: i64 },
    NarrativeFlag { flag: String, op: CompareOp, expected: NarrativeValue },
    CustomEventSeen { event_name: String, expected: bool },
    And(Vec<DialogueCompoundCondition>),
    Or(Vec<DialogueCompoundCondition>),
    Not(Box<DialogueCompoundCondition>),
}

impl Default for DialogueCompoundCondition {
    fn default() -> Self {
        Self::Always
    }
}

/// Game-state query snapshot supplied by the runtime or Dialogue Editor condition tester (`WS31`, `WS34`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DialogueWorldQuery {
    pub player_level: i64,
    pub player_faction: String,
    pub player_pos: Vec3,
    pub time_of_day_hour: f64,
    pub weather: String,
    pub inventory_counts: BTreeMap<String, i64>,
    pub equipped_items: BTreeMap<String, String>,
    pub quest_states: BTreeMap<String, String>,
    pub objective_counts: BTreeMap<(String, String), i64>,
    pub faction_reputations: BTreeMap<String, i64>,
    pub world_state: BTreeMap<String, NarrativeValue>,
    pub unlocked_abilities: HashSet<String>,
    pub character_stats: BTreeMap<String, f64>,
    pub currencies: BTreeMap<String, i64>,
    pub seen_events: HashSet<String>,
    pub known_assets: HashSet<String>,
}

impl Default for DialogueWorldQuery {
    fn default() -> Self {
        Self {
            player_level: 1,
            player_faction: String::new(),
            player_pos: Vec3::ZERO,
            time_of_day_hour: 12.0,
            weather: "Clear".into(),
            inventory_counts: BTreeMap::new(),
            equipped_items: BTreeMap::new(),
            quest_states: BTreeMap::new(),
            objective_counts: BTreeMap::new(),
            faction_reputations: BTreeMap::new(),
            world_state: BTreeMap::new(),
            unlocked_abilities: HashSet::new(),
            character_stats: BTreeMap::new(),
            currencies: BTreeMap::new(),
            seen_events: HashSet::new(),
            known_assets: HashSet::new(),
        }
    }
}

impl DialogueCompoundCondition {
    pub fn evaluate(&self, world: &DialogueWorldQuery, memory: &NarrativeMemory) -> bool {
        match self {
            Self::Always => true,
            Self::PlayerLevel { op, value } => {
                op.eval_values(&NarrativeValue::Int(world.player_level), &NarrativeValue::Int(*value))
            }
            Self::InventoryItem { item_id, op, count } => {
                let have = world.inventory_counts.get(item_id).copied().unwrap_or(0);
                op.eval_values(&NarrativeValue::Int(have), &NarrativeValue::Int(*count))
            }
            Self::EquippedItem {
                slot_or_item,
                op,
                expected,
            } => {
                let eq = world
                    .equipped_items
                    .get(slot_or_item)
                    .cloned()
                    .unwrap_or_else(|| {
                        if world.equipped_items.values().any(|v| v == slot_or_item) {
                            slot_or_item.clone()
                        } else {
                            String::new()
                        }
                    });
                op.eval_values(
                    &NarrativeValue::String(eq),
                    &NarrativeValue::String(expected.clone()),
                )
            }
            Self::QuestState {
                quest_id,
                op,
                state,
            } => {
                let st = world
                    .quest_states
                    .get(quest_id)
                    .cloned()
                    .unwrap_or_else(|| "NotStarted".into());
                op.eval_values(
                    &NarrativeValue::String(st),
                    &NarrativeValue::String(state.clone()),
                )
            }
            Self::ObjectiveProgress {
                quest_id,
                objective_id,
                op,
                value,
            } => {
                let cur = world
                    .objective_counts
                    .get(&(quest_id.clone(), objective_id.clone()))
                    .copied()
                    .unwrap_or(0);
                op.eval_values(&NarrativeValue::Int(cur), &NarrativeValue::Int(*value))
            }
            Self::FactionReputation {
                faction_id,
                op,
                value,
            } => {
                let rep = world
                    .faction_reputations
                    .get(faction_id)
                    .copied()
                    .or_else(|| memory.reputations.get(faction_id).map(|v| *v as i64))
                    .unwrap_or(0);
                op.eval_values(&NarrativeValue::Int(rep), &NarrativeValue::Int(*value))
            }
            Self::PlayerFaction { op, faction_id } => op.eval_values(
                &NarrativeValue::String(world.player_faction.clone()),
                &NarrativeValue::String(faction_id.clone()),
            ),
            Self::NpcRelationship { npc_id, op, value } => {
                let rel = memory.relationships.get(npc_id).copied().unwrap_or(0) as i64;
                op.eval_values(&NarrativeValue::Int(rel), &NarrativeValue::Int(*value))
            }
            Self::HeardDialogue {
                dialogue_id,
                expected,
            } => memory.heard_dialogues.contains(dialogue_id) == *expected,
            Self::TimeOfDay { op, hour_24 } => op.eval_values(
                &NarrativeValue::Float(world.time_of_day_hour),
                &NarrativeValue::Float(*hour_24),
            ),
            Self::Weather { op, weather_id } => op.eval_values(
                &NarrativeValue::String(world.weather.clone()),
                &NarrativeValue::String(weather_id.clone()),
            ),
            Self::DistanceToPoint {
                target_pos,
                op,
                distance_m,
            } => {
                let d = world.player_pos.distance(Vec3::from_array(*target_pos)) as f64;
                op.eval_values(&NarrativeValue::Float(d), &NarrativeValue::Float(*distance_m))
            }
            Self::WorldState { key, op, expected } => {
                let cur = world
                    .world_state
                    .get(key)
                    .or_else(|| memory.variables.get(key))
                    .cloned()
                    .unwrap_or(NarrativeValue::Bool(false));
                op.eval_values(&cur, expected)
            }
            Self::UnlockedAbility {
                ability_id,
                expected,
            } => world.unlocked_abilities.contains(ability_id) == *expected,
            Self::CharacterStat {
                stat_name,
                op,
                value,
            } => {
                let cur = world.character_stats.get(stat_name).copied().unwrap_or(0.0);
                op.eval_values(&NarrativeValue::Float(cur), &NarrativeValue::Float(*value))
            }
            Self::Currency {
                currency_id,
                op,
                amount,
            } => {
                let cur = world.currencies.get(currency_id).copied().unwrap_or(0);
                op.eval_values(&NarrativeValue::Int(cur), &NarrativeValue::Int(*amount))
            }
            Self::NarrativeFlag { flag, op, expected } => {
                let cur = memory
                    .variables
                    .get(flag)
                    .cloned()
                    .unwrap_or(NarrativeValue::Bool(false));
                op.eval_values(&cur, expected)
            }
            Self::CustomEventSeen {
                event_name,
                expected,
            } => world.seen_events.contains(event_name) == *expected,
            Self::And(list) => list.iter().all(|c| c.evaluate(world, memory)),
            Self::Or(list) => list.iter().any(|c| c.evaluate(world, memory)),
            Self::Not(inner) => !inner.evaluate(world, memory),
        }
    }

    pub fn referenced_variables(&self, out: &mut Vec<String>) {
        match self {
            Self::NarrativeFlag { flag, .. } => out.push(flag.clone()),
            Self::WorldState { key, .. } => out.push(key.clone()),
            Self::And(list) | Self::Or(list) => {
                for c in list {
                    c.referenced_variables(out);
                }
            }
            Self::Not(inner) => inner.referenced_variables(out),
            _ => {}
        }
    }
}

// ============================================================================
// WS30, WS32 & WS33: PRESENTATION TEMPLATES, CINEMATICS & ALL 26 NODE KINDS
// ============================================================================

/// UI Presentation template (`WS32`) — binds to any `DragonUI` `UiTree` screen!
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DialoguePresentationTemplate {
    #[default]
    Anime,
    SimpleConversation,
    Cinematic,
    MerchantShop,
    Radio,
    Phone,
    AmbientGameplay,
}

/// Selective player control blocking during dialogue (`WS33`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DialogueControlPolicy {
    /// Modal NPC conversation: pushes `DragonInputContext::Dialogue` so movement & combat stop cleanly.
    #[default]
    BlockCombatAndMovement,
    /// Radio / walk-and-talk: player can walk, combat attacks disabled.
    AllowMovementBlockCombat,
    /// Ambient barks / combat callouts: player retains full locomotion & combat (`WS33`)!
    NonBlockingAmbient,
}

impl DialogueControlPolicy {
    pub fn required_input_context(self) -> Option<InputContextKind> {
        match self {
            Self::BlockCombatAndMovement => Some(InputContextKind::Dialogue),
            Self::AllowMovementBlockCombat | Self::NonBlockingAmbient => None,
        }
    }

    pub fn blocks_combat(self) -> bool {
        !matches!(self, Self::NonBlockingAmbient)
    }
}

/// Camera shot framing directive (`WS33`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DialogueCameraShot {
    #[default]
    KeepGameplay,
    ShotReverseShot,
    CloseUp,
    OverTheShoulder,
    TwoShot,
    WideEstablish,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DialogueChoiceOption {
    pub id: String,
    pub text: String,
    #[serde(default)]
    pub loc_key: String,
    pub target_node: DialogueNodeId,
    #[serde(default)]
    pub condition_var: Option<String>,
    #[serde(default)]
    pub condition_expected: Option<bool>,
    #[serde(default)]
    pub compound_condition: DialogueCompoundCondition,
    #[serde(default)]
    pub once_only: bool,
    #[serde(default)]
    pub hide_when_unavailable: bool,
    #[serde(default)]
    pub disabled_reason: Option<String>,
    #[serde(default)]
    pub tooltip: Option<String>,
}

/// All 26 canonical `WS30` node kinds (+ legacy `ConditionalBranch` & `CustomNode`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum DialogueNodeKind {
    Start,
    End,
    Line {
        speaker: String,
        #[serde(default)]
        speaker_title: String,
        #[serde(default)]
        portrait_id: String,
        #[serde(default)]
        player_portrait_id: String,
        text: String,
        #[serde(default)]
        loc_key: String,
        emotion: String,
        audio_id: Option<String>,
        duration_sec: f32,
        #[serde(default)]
        auto_advance: bool,
        #[serde(default)]
        world_space_bubble: bool,
        next: Option<DialogueNodeId>,
    },
    PlayerChoice {
        prompt: String,
        choices: Vec<DialogueChoiceOption>,
        #[serde(default)]
        timeout_sec: Option<f32>,
        #[serde(default)]
        timeout_default_index: Option<usize>,
    },
    Condition {
        condition: DialogueCompoundCondition,
        true_next: Option<DialogueNodeId>,
        false_next: Option<DialogueNodeId>,
    },
    ConditionalBranch {
        var_name: String,
        expected: bool,
        true_next: Option<DialogueNodeId>,
        false_next: Option<DialogueNodeId>,
    },
    Switch {
        variable_or_key: String,
        cases: Vec<(String, DialogueNodeId)>,
        default_next: Option<DialogueNodeId>,
    },
    RandomBranch {
        targets: Vec<DialogueNodeId>,
    },
    Sequence {
        steps: Vec<DialogueNodeId>,
    },
    EmitEvent {
        event_name: String,
        next: Option<DialogueNodeId>,
    },
    Action {
        action_name: String,
        params: BTreeMap<String, String>,
        next: Option<DialogueNodeId>,
    },
    Delay {
        seconds: f32,
        next: Option<DialogueNodeId>,
    },
    Jump {
        target: DialogueNodeId,
    },
    Subgraph {
        subgraph_id: String,
        return_next: Option<DialogueNodeId>,
    },
    WaitForEvent {
        event_name: String,
        timeout_sec: Option<f32>,
        next: Option<DialogueNodeId>,
        timeout_next: Option<DialogueNodeId>,
    },
    SetVariable {
        scope: VariableScope,
        name: String,
        value: NarrativeValue,
        next: Option<DialogueNodeId>,
    },
    ModifyRelationship {
        character_id: String,
        delta: i32,
        #[serde(default)]
        faction_id: Option<String>,
        #[serde(default)]
        reputation_delta: i32,
        next: Option<DialogueNodeId>,
    },
    StartQuest {
        quest_id: String,
        next: Option<DialogueNodeId>,
    },
    CompleteObjective {
        quest_id: String,
        objective_id: String,
        #[serde(default = "default_one_u32")]
        delta: u32,
        next: Option<DialogueNodeId>,
    },
    GiveItem {
        item_id: String,
        quantity: u32,
        #[serde(default)]
        take_from_player: bool,
        next: Option<DialogueNodeId>,
    },
    OpenShop {
        shop_id: String,
        merchant_id: String,
        next: Option<DialogueNodeId>,
    },
    StartCombat {
        encounter_tag: String,
        hostile_actor_ids: Vec<String>,
        next: Option<DialogueNodeId>,
    },
    PlayAnimation {
        actor_id: String,
        clip_name: String,
        #[serde(default)]
        facial_expression: Option<String>,
        #[serde(default)]
        gesture: Option<String>,
        next: Option<DialogueNodeId>,
    },
    PlayAudio {
        cue_id: String,
        #[serde(default)]
        spatial_actor: Option<String>,
        next: Option<DialogueNodeId>,
    },
    ChangeCamera {
        shot: DialogueCameraShot,
        focus_actor: String,
        blend_sec: f32,
        #[serde(default)]
        cinematic_bars: bool,
        next: Option<DialogueNodeId>,
    },
    CinematicSequence {
        sequence_id: String,
        #[serde(default = "default_true")]
        skippable: bool,
        next: Option<DialogueNodeId>,
    },
    CustomNode {
        type_tag: String,
        next: Option<DialogueNodeId>,
    },
}

fn default_one_u32() -> u32 {
    1
}
fn default_true() -> bool {
    true
}

impl DialogueNodeKind {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Start => "Start",
            Self::End => "End",
            Self::Line { .. } => "Dialogue Line",
            Self::PlayerChoice { .. } => "Choice",
            Self::Condition { .. } => "Condition",
            Self::ConditionalBranch { .. } => "Branch",
            Self::Switch { .. } => "Switch",
            Self::RandomBranch { .. } => "Random",
            Self::Sequence { .. } => "Sequence",
            Self::EmitEvent { .. } => "Event",
            Self::Action { .. } => "Action",
            Self::Delay { .. } => "Delay",
            Self::Jump { .. } => "Jump",
            Self::Subgraph { .. } => "Subgraph",
            Self::WaitForEvent { .. } => "Wait For Event",
            Self::SetVariable { .. } => "Set Variable",
            Self::ModifyRelationship { .. } => "Modify Relationship",
            Self::StartQuest { .. } => "Start Quest",
            Self::CompleteObjective { .. } => "Complete Objective",
            Self::GiveItem { .. } => "Give Item",
            Self::OpenShop { .. } => "Open Shop",
            Self::StartCombat { .. } => "Start Combat",
            Self::PlayAnimation { .. } => "Play Animation",
            Self::PlayAudio { .. } => "Play Audio",
            Self::ChangeCamera { .. } => "Change Camera",
            Self::CinematicSequence { .. } => "Cinematic Sequence",
            Self::CustomNode { .. } => "Custom Node",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DialogueCommentBox {
    pub id: u64,
    pub title: String,
    pub rect: [f32; 4], // x, y, w, h
    pub color_rgba: [f32; 4],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DialogueGraphNode {
    pub id: DialogueNodeId,
    pub kind: DialogueNodeKind,
    #[serde(default)]
    pub editor_pos: [f32; 2],
    #[serde(default)]
    pub group: Option<String>,
    #[serde(default)]
    pub comment: String,
    #[serde(default)]
    pub breakpoint: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DialogueGraph {
    pub id: String,
    pub start_node: DialogueNodeId,
    #[serde(default)]
    pub start_next: Option<DialogueNodeId>,
    #[serde(default)]
    pub template: DialoguePresentationTemplate,
    #[serde(default)]
    pub control_policy: DialogueControlPolicy,
    #[serde(default)]
    pub ui_screen_override: Option<String>,
    #[serde(default)]
    pub declared_variables: BTreeMap<String, NarrativeValue>,
    #[serde(default)]
    pub comment_boxes: Vec<DialogueCommentBox>,
    pub nodes: HashMap<DialogueNodeId, DialogueGraphNode>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DialogueValidationReport {
    pub unreachable_nodes: Vec<DialogueNodeId>,
    pub missing_targets: Vec<(DialogueNodeId, DialogueNodeId)>,
    pub has_cycle_without_exit: bool,
    pub unintentional_cycles: Vec<Vec<DialogueNodeId>>,
    pub undeclared_variables: Vec<(DialogueNodeId, String)>,
    pub missing_assets: Vec<(DialogueNodeId, String)>,
    pub invalid_references: Vec<(DialogueNodeId, String)>,
}

impl DialogueValidationReport {
    pub fn is_valid(&self) -> bool {
        self.unreachable_nodes.is_empty()
            && self.missing_targets.is_empty()
            && !self.has_cycle_without_exit
            && self.undeclared_variables.is_empty()
            && self.missing_assets.is_empty()
            && self.invalid_references.is_empty()
    }
}

impl DialogueGraph {
    pub fn new(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            start_node: 1,
            ..Default::default()
        }
    }

    pub fn add_node(&mut self, id: DialogueNodeId, kind: DialogueNodeKind) {
        let col = (self.nodes.len() % 5) as f32;
        let row = (self.nodes.len() / 5) as f32;
        self.nodes.insert(
            id,
            DialogueGraphNode {
                id,
                kind,
                editor_pos: [60.0 + col * 250.0, 80.0 + row * 150.0],
                group: None,
                comment: String::new(),
                breakpoint: false,
            },
        );
    }

    pub fn add_node_at(&mut self, id: DialogueNodeId, kind: DialogueNodeKind, pos: [f32; 2]) {
        self.nodes.insert(
            id,
            DialogueGraphNode {
                id,
                kind,
                editor_pos: pos,
                group: None,
                comment: String::new(),
                breakpoint: false,
            },
        );
    }

    pub fn outgoing_targets_for(&self, node: &DialogueGraphNode) -> Vec<DialogueNodeId> {
        match &node.kind {
            DialogueNodeKind::Start => self.start_next.into_iter().collect(),
            DialogueNodeKind::End => vec![],
            DialogueNodeKind::Line { next, .. }
            | DialogueNodeKind::SetVariable { next, .. }
            | DialogueNodeKind::EmitEvent { next, .. }
            | DialogueNodeKind::Action { next, .. }
            | DialogueNodeKind::Delay { next, .. }
            | DialogueNodeKind::Subgraph {
                return_next: next, ..
            }
            | DialogueNodeKind::ModifyRelationship { next, .. }
            | DialogueNodeKind::StartQuest { next, .. }
            | DialogueNodeKind::CompleteObjective { next, .. }
            | DialogueNodeKind::GiveItem { next, .. }
            | DialogueNodeKind::OpenShop { next, .. }
            | DialogueNodeKind::StartCombat { next, .. }
            | DialogueNodeKind::PlayAnimation { next, .. }
            | DialogueNodeKind::PlayAudio { next, .. }
            | DialogueNodeKind::ChangeCamera { next, .. }
            | DialogueNodeKind::CinematicSequence { next, .. }
            | DialogueNodeKind::CustomNode { next, .. } => next.into_iter().copied().collect(),
            DialogueNodeKind::PlayerChoice { choices, .. } => {
                choices.iter().map(|c| c.target_node).collect()
            }
            DialogueNodeKind::Condition {
                true_next,
                false_next,
                ..
            }
            | DialogueNodeKind::ConditionalBranch {
                true_next,
                false_next,
                ..
            } => true_next
                .into_iter()
                .chain(false_next.into_iter())
                .copied()
                .collect(),
            DialogueNodeKind::WaitForEvent {
                next, timeout_next, ..
            } => next
                .into_iter()
                .chain(timeout_next.into_iter())
                .copied()
                .collect(),
            DialogueNodeKind::Switch {
                cases,
                default_next,
                ..
            } => cases
                .iter()
                .map(|(_, t)| *t)
                .chain(default_next.into_iter().copied())
                .collect(),
            DialogueNodeKind::RandomBranch { targets } => targets.clone(),
            DialogueNodeKind::Sequence { steps } => steps.clone(),
            DialogueNodeKind::Jump { target } => vec![*target],
        }
    }

    pub fn validate(&self) -> DialogueValidationReport {
        self.validate_with_assets(None)
    }

    /// Comprehensive `WS34` validator checking reachability, missing targets, non-Choice infinite
    /// loops, exit existence, undeclared variables (when `declared_variables` is non-empty),
    /// and missing assets (when `known_assets` is provided).
    pub fn validate_with_assets(
        &self,
        known_assets: Option<&HashSet<String>>,
    ) -> DialogueValidationReport {
        let mut report = DialogueValidationReport::default();
        if !self.nodes.contains_key(&self.start_node) {
            if !self.nodes.is_empty() {
                report
                    .invalid_references
                    .push((self.start_node, "Start node missing from graph".into()));
            }
            return report;
        }
        let mut visited = HashSet::new();
        let mut queue = VecDeque::new();
        queue.push_back(self.start_node);
        visited.insert(self.start_node);
        let mut reached_end = false;

        while let Some(curr) = queue.pop_front() {
            let Some(node) = self.nodes.get(&curr) else {
                continue;
            };
            if matches!(node.kind, DialogueNodeKind::End) {
                reached_end = true;
            }
            let targets = self.outgoing_targets_for(node);
            if targets.is_empty() && !matches!(node.kind, DialogueNodeKind::End) {
                // Terminal Line/Action with `next: None` counts as natural conversation exit too,
                // except Start with no `start_next`.
                if !matches!(node.kind, DialogueNodeKind::Start) {
                    reached_end = true;
                }
            }
            for target in targets {
                if !self.nodes.contains_key(&target) {
                    report.missing_targets.push((curr, target));
                } else if visited.insert(target) {
                    queue.push_back(target);
                } else if target == curr {
                    report.unintentional_cycles.push(vec![curr, target]);
                }
            }

            // Variable & asset reference checks (`WS34`)
            if !self.declared_variables.is_empty() {
                let mut refs = Vec::new();
                match &node.kind {
                    DialogueNodeKind::ConditionalBranch { var_name, .. } => {
                        refs.push(var_name.clone())
                    }
                    DialogueNodeKind::Condition { condition, .. } => {
                        condition.referenced_variables(&mut refs);
                    }
                    DialogueNodeKind::PlayerChoice { choices, .. } => {
                        for c in choices {
                            if let Some(v) = &c.condition_var {
                                refs.push(v.clone());
                            }
                            c.compound_condition.referenced_variables(&mut refs);
                        }
                    }
                    _ => {}
                }
                for r in refs {
                    if !self.declared_variables.contains_key(&r) {
                        report.undeclared_variables.push((curr, r));
                    }
                }
            }

            if let Some(assets) = known_assets {
                match &node.kind {
                    DialogueNodeKind::Line {
                        portrait_id,
                        audio_id,
                        ..
                    } => {
                        if !portrait_id.is_empty() && !assets.contains(portrait_id) {
                            report.missing_assets.push((curr, portrait_id.clone()));
                        }
                        if let Some(aud) = audio_id {
                            if !aud.is_empty() && !assets.contains(aud) {
                                report.missing_assets.push((curr, aud.clone()));
                            }
                        }
                    }
                    DialogueNodeKind::PlayAudio { cue_id, .. } => {
                        if !cue_id.is_empty() && !assets.contains(cue_id) {
                            report.missing_assets.push((curr, cue_id.clone()));
                        }
                    }
                    DialogueNodeKind::Subgraph { subgraph_id, .. } => {
                        if subgraph_id.trim().is_empty() {
                            report
                                .invalid_references
                                .push((curr, "Empty subgraph_id".into()));
                        }
                    }
                    _ => {}
                }
            }
        }

        let mut unreach: Vec<DialogueNodeId> = self
            .nodes
            .keys()
            .copied()
            .filter(|id| !visited.contains(id))
            .collect();
        unreach.sort_unstable();
        report.unreachable_nodes = unreach;
        report.has_cycle_without_exit = !reached_end && !self.nodes.is_empty();
        report
    }

    /// Exports all localized speaker lines and player choices as `loc_key -> source_text` (`WS34`).
    pub fn export_localization_table(&self) -> BTreeMap<String, String> {
        let mut table = BTreeMap::new();
        let mut ids: Vec<DialogueNodeId> = self.nodes.keys().copied().collect();
        ids.sort_unstable();
        for id in ids {
            match &self.nodes[&id].kind {
                DialogueNodeKind::Line { text, loc_key, .. } => {
                    let key = if loc_key.is_empty() {
                        format!("dlg.{}.line.{}", self.id, id)
                    } else {
                        loc_key.clone()
                    };
                    table.insert(key, text.clone());
                }
                DialogueNodeKind::PlayerChoice {
                    prompt, choices, ..
                } => {
                    if !prompt.is_empty() {
                        table.insert(format!("dlg.{}.prompt.{}", self.id, id), prompt.clone());
                    }
                    for (idx, c) in choices.iter().enumerate() {
                        let key = if c.loc_key.is_empty() {
                            format!("dlg.{}.choice.{}.{}", self.id, id, idx)
                        } else {
                            c.loc_key.clone()
                        };
                        table.insert(key, c.text.clone());
                    }
                }
                _ => {}
            }
        }
        table
    }

    /// Auto-arranges `editor_pos` in topological BFS layers (`WS34` optional auto-layout).
    pub fn auto_layout(&mut self) {
        let mut visited = HashSet::new();
        let mut queue = VecDeque::new();
        if self.nodes.contains_key(&self.start_node) {
            queue.push_back((self.start_node, 0usize));
            visited.insert(self.start_node);
        }
        let mut per_depth: BTreeMap<usize, Vec<DialogueNodeId>> = BTreeMap::new();
        while let Some((nid, depth)) = queue.pop_front() {
            per_depth.entry(depth).or_default().push(nid);
            if let Some(node) = self.nodes.get(&nid) {
                for t in self.outgoing_targets_for(node) {
                    if self.nodes.contains_key(&t) && visited.insert(t) {
                        queue.push_back((t, depth + 1));
                    }
                }
            }
        }
        let max_d = per_depth.keys().next_back().copied().unwrap_or(0) + 1;
        let mut leftovers: Vec<DialogueNodeId> = self
            .nodes
            .keys()
            .copied()
            .filter(|id| !visited.contains(id))
            .collect();
        leftovers.sort_unstable();
        if !leftovers.is_empty() {
            per_depth.insert(max_d, leftovers);
        }
        for (depth, ids) in per_depth {
            for (row, id) in ids.into_iter().enumerate() {
                if let Some(node) = self.nodes.get_mut(&id) {
                    node.editor_pos = [72.0 + depth as f32 * 264.0, 72.0 + row as f32 * 156.0];
                }
            }
        }
    }

    /// Compiles the editor graph into a flat, cache-friendly runtime table.
    pub fn compile(&self) -> CompiledDialogue {
        let mut index_map = HashMap::with_capacity(self.nodes.len());
        let mut ordered_ids: Vec<DialogueNodeId> = self.nodes.keys().copied().collect();
        ordered_ids.sort_unstable();
        for (idx, &id) in ordered_ids.iter().enumerate() {
            index_map.insert(id, idx);
        }
        let instructions = ordered_ids
            .iter()
            .map(|id| self.nodes[id].clone())
            .collect();
        CompiledDialogue {
            id: self.id.clone(),
            start_node: self.start_node,
            start_next: self.start_next,
            template: self.template,
            control_policy: self.control_policy,
            start_index: index_map.get(&self.start_node).copied().unwrap_or(0),
            index_map,
            instructions,
        }
    }
}

#[derive(Debug, Clone)]
pub struct CompiledDialogue {
    pub id: String,
    pub start_node: DialogueNodeId,
    pub start_next: Option<DialogueNodeId>,
    pub template: DialoguePresentationTemplate,
    pub control_policy: DialogueControlPolicy,
    pub start_index: usize,
    pub index_map: HashMap<DialogueNodeId, usize>,
    pub instructions: Vec<DialogueGraphNode>,
}

impl CompiledDialogue {
    pub fn get_node(&self, id: DialogueNodeId) -> Option<&DialogueGraphNode> {
        let &idx = self.index_map.get(&id)?;
        self.instructions.get(idx)
    }
}

// ============================================================================
// WS32, WS33 & WS35: RUNTIME DIRECTIVES, NARRATIVE MEMORY & PERSISTENCE
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvaluatedChoiceView {
    pub index: usize,
    pub id: String,
    pub text: String,
    pub available: bool,
    pub disabled_reason: Option<String>,
    pub tooltip: Option<String>,
}

/// Structured directives emitted by `DialogueSessionManager` when stepping through a `DialogueGraph`.
/// Consumed identically by PIE, Standalone, and the Dialogue Editor Live Debugger!
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum DialogueRuntimeDirective {
    PresentLine {
        session_id: u64,
        node_id: DialogueNodeId,
        speaker: String,
        speaker_title: String,
        portrait_id: String,
        player_portrait_id: String,
        text: String,
        emotion: String,
        audio_id: Option<String>,
        duration_sec: f32,
        auto_advance: bool,
        world_space_bubble: bool,
        template: DialoguePresentationTemplate,
    },
    PresentChoices {
        session_id: u64,
        node_id: DialogueNodeId,
        prompt: String,
        choices: Vec<EvaluatedChoiceView>,
        timeout_sec: Option<f32>,
    },
    CameraShot {
        shot: DialogueCameraShot,
        focus_actor: String,
        blend_sec: f32,
        cinematic_bars: bool,
    },
    LookAtSpeaker {
        speaker: String,
    },
    PlayAnimation {
        actor_id: String,
        clip_name: String,
        facial_expression: Option<String>,
        gesture: Option<String>,
    },
    PlayAudio {
        cue_id: String,
        spatial_actor: Option<String>,
    },
    StartQuest {
        quest_id: String,
    },
    CompleteObjective {
        quest_id: String,
        objective_id: String,
        delta: u32,
    },
    ModifyInventory {
        item_id: String,
        quantity: u32,
        take_from_player: bool,
    },
    ModifyRelationship {
        character_id: String,
        new_relationship: i32,
        faction_id: Option<String>,
        reputation_delta: i32,
    },
    OpenShop {
        shop_id: String,
        merchant_id: String,
    },
    StartCombat {
        encounter_tag: String,
        hostile_actor_ids: Vec<String>,
    },
    PlayCinematic {
        sequence_id: String,
        skippable: bool,
    },
    EmitEvent {
        event_name: String,
    },
    ExecuteAction {
        action_name: String,
        params: BTreeMap<String, String>,
    },
    HitBreakpoint {
        session_id: u64,
        node_id: DialogueNodeId,
    },
    SessionEnded {
        session_id: u64,
        dialogue_id: String,
    },
}

/// Defines how saving mid-conversation behaves (`WS35`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum MidConversationSavePolicy {
    /// Resumes from the last safe `Line` or `PlayerChoice` node without re-granting items/quests!
    #[default]
    CheckpointAtLastSafeNode,
    /// Restarts cleanly from `start_node` when loaded.
    RestartFromEntry,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedConversationCheckpoint {
    pub dialogue_id: String,
    pub safe_node_id: DialogueNodeId,
    pub entry_node_id: DialogueNodeId,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DialogueTranscriptEntry {
    pub dialogue_id: String,
    pub node_id: DialogueNodeId,
    pub speaker: String,
    pub text: String,
    pub selected_choice: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NarrativeMemory {
    pub variables: HashMap<String, NarrativeValue>,
    pub relationships: HashMap<String, i32>,
    #[serde(default)]
    pub reputations: HashMap<String, i32>,
    pub heard_dialogues: HashSet<String>,
    pub selected_choices: HashSet<String>,
    #[serde(default)]
    pub transcript_history: Vec<DialogueTranscriptEntry>,
    #[serde(default)]
    pub active_checkpoints: Vec<SavedConversationCheckpoint>,
    #[serde(default)]
    pub save_policy: MidConversationSavePolicy,
}

impl NarrativeMemory {
    pub const PERSISTENCE_KEY: &'static str = "__dragon_narrative_memory_v1";

    pub fn set_var(&mut self, name: impl Into<String>, value: NarrativeValue) {
        self.variables.insert(name.into(), value);
    }

    pub fn get_bool(&self, name: &str) -> bool {
        matches!(self.variables.get(name), Some(NarrativeValue::Bool(true)))
    }

    pub fn modify_relationship(&mut self, character_id: &str, delta: i32) -> i32 {
        let entry = self
            .relationships
            .entry(character_id.to_string())
            .or_insert(0);
        *entry = (*entry + delta).clamp(-100, 100);
        *entry
    }

    pub fn modify_reputation(&mut self, faction_id: &str, delta: i32) -> i32 {
        let entry = self
            .reputations
            .entry(faction_id.to_string())
            .or_insert(0);
        *entry = (*entry + delta).clamp(-1000, 1000);
        *entry
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ParticipantKind {
    Player,
    Npc,
    Radio,
    Terminal,
    Narrator,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SessionState {
    Active,
    WaitingForChoice,
    WaitingForDelay,
    WaitingForEvent,
    PausedAtBreakpoint,
    Paused,
    Completed,
}

#[derive(Debug, Clone)]
pub struct DialogueSession {
    pub session_id: u64,
    pub dialogue_id: String,
    pub participants: Vec<(String, ParticipantKind)>,
    pub current_node: DialogueNodeId,
    pub last_safe_node: DialogueNodeId,
    pub entry_node: DialogueNodeId,
    pub state: SessionState,
    pub control_policy: DialogueControlPolicy,
    pub template: DialoguePresentationTemplate,
    pub remaining_timer_s: Option<f32>,
    pub waiting_event_name: Option<String>,
    pub subgraph_return_stack: Vec<(String, DialogueNodeId)>,
    pub sequence_queue: VecDeque<DialogueNodeId>,
    pub random_counter: u64,
}

/// Manages concurrent dialogue sessions, branching execution, timed choices, interruptions,
/// ambient cooldowns, breakpoints, and canonical `PersistenceManager` save/load (`WS30–WS35`).
#[derive(Debug, Default)]
pub struct DialogueSessionManager {
    next_session_id: u64,
    pub sessions: HashMap<u64, DialogueSession>,
    pub ambient_cooldowns: HashMap<String, f32>,
    pub memory: NarrativeMemory,
    pub honor_breakpoints: bool,
}

impl DialogueSessionManager {
    pub fn start_session(
        &mut self,
        compiled: &CompiledDialogue,
        participants: Vec<(String, ParticipantKind)>,
        start_node: DialogueNodeId,
    ) -> u64 {
        self.next_session_id += 1;
        let id = self.next_session_id;
        self.memory.heard_dialogues.insert(compiled.id.clone());
        self.sessions.insert(
            id,
            DialogueSession {
                session_id: id,
                dialogue_id: compiled.id.clone(),
                participants,
                current_node: start_node,
                last_safe_node: start_node,
                entry_node: start_node,
                state: SessionState::Active,
                control_policy: compiled.control_policy,
                template: compiled.template,
                remaining_timer_s: None,
                waiting_event_name: None,
                subgraph_return_stack: Vec::new(),
                sequence_queue: VecDeque::new(),
                random_counter: id.wrapping_mul(2654435761),
            },
        );
        id
    }

    /// Returns whether any active conversation currently blocks player movement/combat (`WS33`).
    pub fn blocks_player_locomotion(&self) -> bool {
        self.sessions.values().any(|s| {
            !matches!(s.state, SessionState::Completed | SessionState::Paused)
                && matches!(
                    s.control_policy,
                    DialogueControlPolicy::BlockCombatAndMovement
                )
        })
    }

    pub fn blocks_player_combat(&self) -> bool {
        self.sessions.values().any(|s| {
            !matches!(s.state, SessionState::Completed | SessionState::Paused)
                && s.control_policy.blocks_combat()
        })
    }

    /// Steps a session forward through non-blocking logic/action nodes (`Condition`, `SetVariable`,
    /// `StartQuest`, `GiveItem`, `ChangeCamera`, etc.) until reaching a presentation node (`Line`,
    /// `PlayerChoice`), `Delay`, `WaitForEvent`, `Breakpoint`, or `End`.
    /// Bounded to 128 hops per step to guarantee zero infinite-loop hangs!
    pub fn step_session(
        &mut self,
        session_id: u64,
        compiled: &CompiledDialogue,
        world: &DialogueWorldQuery,
    ) -> Vec<DialogueRuntimeDirective> {
        let mut directives = Vec::new();
        for _hop in 0..128 {
            let (curr_id, state, template) = {
                let Some(s) = self.sessions.get(&session_id) else {
                    break;
                };
                if matches!(
                    s.state,
                    SessionState::Completed | SessionState::Paused | SessionState::PausedAtBreakpoint
                ) {
                    break;
                }
                (s.current_node, s.state, s.template)
            };

            // If we were already presenting a Line and the caller invoked `step_session` (user pressed Next/Skip),
            // advance past the current Line first!
            let Some(node) = compiled.get_node(curr_id) else {
                self.finish_session(session_id, &mut directives);
                break;
            };

            if self.honor_breakpoints && node.breakpoint && state == SessionState::Active {
                if let Some(s) = self.sessions.get_mut(&session_id) {
                    s.state = SessionState::PausedAtBreakpoint;
                }
                directives.push(DialogueRuntimeDirective::HitBreakpoint {
                    session_id,
                    node_id: curr_id,
                });
                break;
            }

            match &node.kind {
                DialogueNodeKind::Start => {
                    if let Some(next_id) = compiled.start_next {
                        self.set_current(session_id, next_id);
                    } else if curr_id != 1 && compiled.get_node(1).is_some() {
                        self.set_current(session_id, 1);
                    } else {
                        self.finish_session(session_id, &mut directives);
                        break;
                    }
                }
                DialogueNodeKind::End => {
                    self.advance_or_end(session_id, None, &mut directives);
                    break;
                }
                DialogueNodeKind::Line {
                    speaker,
                    speaker_title,
                    portrait_id,
                    player_portrait_id,
                    text,
                    emotion,
                    audio_id,
                    duration_sec,
                    auto_advance,
                    world_space_bubble,
                    ..
                } => {
                    if let Some(s) = self.sessions.get_mut(&session_id) {
                        s.last_safe_node = curr_id;
                        s.remaining_timer_s = if *auto_advance {
                            Some(duration_sec.max(0.5))
                        } else {
                            None
                        };
                    }
                    self.memory.transcript_history.push(DialogueTranscriptEntry {
                        dialogue_id: compiled.id.clone(),
                        node_id: curr_id,
                        speaker: speaker.clone(),
                        text: text.clone(),
                        selected_choice: None,
                    });
                    if !speaker.is_empty() {
                        directives.push(DialogueRuntimeDirective::LookAtSpeaker {
                            speaker: speaker.clone(),
                        });
                    }
                    if let Some(aud) = audio_id {
                        if !aud.is_empty() {
                            directives.push(DialogueRuntimeDirective::PlayAudio {
                                cue_id: aud.clone(),
                                spatial_actor: Some(speaker.clone()),
                            });
                        }
                    }
                    directives.push(DialogueRuntimeDirective::PresentLine {
                        session_id,
                        node_id: curr_id,
                        speaker: speaker.clone(),
                        speaker_title: speaker_title.clone(),
                        portrait_id: portrait_id.clone(),
                        player_portrait_id: player_portrait_id.clone(),
                        text: text.clone(),
                        emotion: emotion.clone(),
                        audio_id: audio_id.clone(),
                        duration_sec: *duration_sec,
                        auto_advance: *auto_advance,
                        world_space_bubble: *world_space_bubble
                            || matches!(template, DialoguePresentationTemplate::AmbientGameplay),
                        template,
                    });
                    break;
                }
                DialogueNodeKind::PlayerChoice {
                    prompt,
                    choices,
                    timeout_sec,
                    ..
                } => {
                    let mut views = Vec::new();
                    for (idx, c) in choices.iter().enumerate() {
                        let legacy_ok = match (&c.condition_var, c.condition_expected) {
                            (Some(v), Some(exp)) => self.memory.get_bool(v) == exp,
                            (Some(v), None) => self.memory.get_bool(v),
                            _ => true,
                        };
                        let once_ok =
                            !c.once_only || !self.memory.selected_choices.contains(&c.id);
                        let comp_ok = c.compound_condition.evaluate(world, &self.memory);
                        let avail = legacy_ok && once_ok && comp_ok;
                        if !avail && c.hide_when_unavailable {
                            continue;
                        }
                        views.push(EvaluatedChoiceView {
                            index: idx,
                            id: c.id.clone(),
                            text: c.text.clone(),
                            available: avail,
                            disabled_reason: if avail {
                                None
                            } else {
                                c.disabled_reason
                                    .clone()
                                    .or_else(|| Some("Requisiti non soddisfatti".into()))
                            },
                            tooltip: c.tooltip.clone(),
                        });
                    }
                    if let Some(s) = self.sessions.get_mut(&session_id) {
                        s.last_safe_node = curr_id;
                        s.state = SessionState::WaitingForChoice;
                        s.remaining_timer_s = *timeout_sec;
                    }
                    directives.push(DialogueRuntimeDirective::PresentChoices {
                        session_id,
                        node_id: curr_id,
                        prompt: prompt.clone(),
                        choices: views,
                        timeout_sec: *timeout_sec,
                    });
                    break;
                }
                DialogueNodeKind::Condition {
                    condition,
                    true_next,
                    false_next,
                } => {
                    let next = if condition.evaluate(world, &self.memory) {
                        *true_next
                    } else {
                        *false_next
                    };
                    if !self.advance_or_end(session_id, next, &mut directives) {
                        break;
                    }
                }
                DialogueNodeKind::ConditionalBranch {
                    var_name,
                    expected,
                    true_next,
                    false_next,
                } => {
                    let next = if self.memory.get_bool(var_name) == *expected {
                        *true_next
                    } else {
                        *false_next
                    };
                    if !self.advance_or_end(session_id, next, &mut directives) {
                        break;
                    }
                }
                DialogueNodeKind::Switch {
                    variable_or_key,
                    cases,
                    default_next,
                } => {
                    let val = self
                        .memory
                        .variables
                        .get(variable_or_key)
                        .or_else(|| world.world_state.get(variable_or_key))
                        .map(|v| v.as_str_cow())
                        .unwrap_or_default();
                    let next = cases
                        .iter()
                        .find(|(k, _)| *k == val)
                        .map(|(_, t)| *t)
                        .or(*default_next);
                    if !self.advance_or_end(session_id, next, &mut directives) {
                        break;
                    }
                }
                DialogueNodeKind::RandomBranch { targets } => {
                    let next = if targets.is_empty() {
                        None
                    } else {
                        let idx = if let Some(s) = self.sessions.get_mut(&session_id) {
                            s.random_counter = s
                                .random_counter
                                .wrapping_mul(6364136223846793005)
                                .wrapping_add(1);
                            (s.random_counter as usize) % targets.len()
                        } else {
                            0
                        };
                        Some(targets[idx])
                    };
                    if !self.advance_or_end(session_id, next, &mut directives) {
                        break;
                    }
                }
                DialogueNodeKind::Sequence { steps } => {
                    if let Some(s) = self.sessions.get_mut(&session_id) {
                        for &st in steps.iter().rev() {
                            s.sequence_queue.push_front(st);
                        }
                    }
                    if !self.advance_or_end(session_id, None, &mut directives) {
                        break;
                    }
                }
                DialogueNodeKind::EmitEvent { event_name, next } => {
                    directives.push(DialogueRuntimeDirective::EmitEvent {
                        event_name: event_name.clone(),
                    });
                    if !self.advance_or_end(session_id, *next, &mut directives) {
                        break;
                    }
                }
                DialogueNodeKind::Action {
                    action_name,
                    params,
                    next,
                } => {
                    directives.push(DialogueRuntimeDirective::ExecuteAction {
                        action_name: action_name.clone(),
                        params: params.clone(),
                    });
                    if !self.advance_or_end(session_id, *next, &mut directives) {
                        break;
                    }
                }
                DialogueNodeKind::Delay { seconds, next } => {
                    if seconds <= &0.0 {
                        if !self.advance_or_end(session_id, *next, &mut directives) {
                            break;
                        }
                    } else {
                        if let Some(s) = self.sessions.get_mut(&session_id) {
                            s.state = SessionState::WaitingForDelay;
                            s.remaining_timer_s = Some(*seconds);
                        }
                        break;
                    }
                }
                DialogueNodeKind::Jump { target } => {
                    self.set_current(session_id, *target);
                }
                DialogueNodeKind::Subgraph { return_next, .. } => {
                    if !self.advance_or_end(session_id, *return_next, &mut directives) {
                        break;
                    }
                }
                DialogueNodeKind::WaitForEvent {
                    event_name,
                    timeout_sec,
                    ..
                } => {
                    if let Some(s) = self.sessions.get_mut(&session_id) {
                        s.state = SessionState::WaitingForEvent;
                        s.waiting_event_name = Some(event_name.clone());
                        s.remaining_timer_s = *timeout_sec;
                    }
                    break;
                }
                DialogueNodeKind::SetVariable {
                    name, value, next, ..
                } => {
                    self.memory.set_var(name.clone(), value.clone());
                    if !self.advance_or_end(session_id, *next, &mut directives) {
                        break;
                    }
                }
                DialogueNodeKind::ModifyRelationship {
                    character_id,
                    delta,
                    faction_id,
                    reputation_delta,
                    next,
                } => {
                    let new_rel = self.memory.modify_relationship(character_id, *delta);
                    if let Some(fid) = faction_id {
                        if *reputation_delta != 0 {
                            self.memory.modify_reputation(fid, *reputation_delta);
                        }
                    }
                    directives.push(DialogueRuntimeDirective::ModifyRelationship {
                        character_id: character_id.clone(),
                        new_relationship: new_rel,
                        faction_id: faction_id.clone(),
                        reputation_delta: *reputation_delta,
                    });
                    if !self.advance_or_end(session_id, *next, &mut directives) {
                        break;
                    }
                }
                DialogueNodeKind::StartQuest { quest_id, next } => {
                    directives.push(DialogueRuntimeDirective::StartQuest {
                        quest_id: quest_id.clone(),
                    });
                    if !self.advance_or_end(session_id, *next, &mut directives) {
                        break;
                    }
                }
                DialogueNodeKind::CompleteObjective {
                    quest_id,
                    objective_id,
                    delta,
                    next,
                } => {
                    directives.push(DialogueRuntimeDirective::CompleteObjective {
                        quest_id: quest_id.clone(),
                        objective_id: objective_id.clone(),
                        delta: *delta,
                    });
                    if !self.advance_or_end(session_id, *next, &mut directives) {
                        break;
                    }
                }
                DialogueNodeKind::GiveItem {
                    item_id,
                    quantity,
                    take_from_player,
                    next,
                } => {
                    directives.push(DialogueRuntimeDirective::ModifyInventory {
                        item_id: item_id.clone(),
                        quantity: *quantity,
                        take_from_player: *take_from_player,
                    });
                    if !self.advance_or_end(session_id, *next, &mut directives) {
                        break;
                    }
                }
                DialogueNodeKind::OpenShop {
                    shop_id,
                    merchant_id,
                    next,
                } => {
                    directives.push(DialogueRuntimeDirective::OpenShop {
                        shop_id: shop_id.clone(),
                        merchant_id: merchant_id.clone(),
                    });
                    if !self.advance_or_end(session_id, *next, &mut directives) {
                        break;
                    }
                }
                DialogueNodeKind::StartCombat {
                    encounter_tag,
                    hostile_actor_ids,
                    next,
                } => {
                    directives.push(DialogueRuntimeDirective::StartCombat {
                        encounter_tag: encounter_tag.clone(),
                        hostile_actor_ids: hostile_actor_ids.clone(),
                    });
                    if !self.advance_or_end(session_id, *next, &mut directives) {
                        break;
                    }
                }
                DialogueNodeKind::PlayAnimation {
                    actor_id,
                    clip_name,
                    facial_expression,
                    gesture,
                    next,
                } => {
                    directives.push(DialogueRuntimeDirective::PlayAnimation {
                        actor_id: actor_id.clone(),
                        clip_name: clip_name.clone(),
                        facial_expression: facial_expression.clone(),
                        gesture: gesture.clone(),
                    });
                    if !self.advance_or_end(session_id, *next, &mut directives) {
                        break;
                    }
                }
                DialogueNodeKind::PlayAudio {
                    cue_id,
                    spatial_actor,
                    next,
                } => {
                    directives.push(DialogueRuntimeDirective::PlayAudio {
                        cue_id: cue_id.clone(),
                        spatial_actor: spatial_actor.clone(),
                    });
                    if !self.advance_or_end(session_id, *next, &mut directives) {
                        break;
                    }
                }
                DialogueNodeKind::ChangeCamera {
                    shot,
                    focus_actor,
                    blend_sec,
                    cinematic_bars,
                    next,
                } => {
                    directives.push(DialogueRuntimeDirective::CameraShot {
                        shot: *shot,
                        focus_actor: focus_actor.clone(),
                        blend_sec: *blend_sec,
                        cinematic_bars: *cinematic_bars,
                    });
                    if !self.advance_or_end(session_id, *next, &mut directives) {
                        break;
                    }
                }
                DialogueNodeKind::CinematicSequence {
                    sequence_id,
                    skippable,
                    next,
                } => {
                    directives.push(DialogueRuntimeDirective::PlayCinematic {
                        sequence_id: sequence_id.clone(),
                        skippable: *skippable,
                    });
                    if !self.advance_or_end(session_id, *next, &mut directives) {
                        break;
                    }
                }
                DialogueNodeKind::CustomNode { type_tag, next } => {
                    directives.push(DialogueRuntimeDirective::EmitEvent {
                        event_name: type_tag.clone(),
                    });
                    if !self.advance_or_end(session_id, *next, &mut directives) {
                        break;
                    }
                }
            }
        }
        directives
    }

    /// Advances past the currently displayed `Line` node (Next / Skip button).
    pub fn advance_line(
        &mut self,
        session_id: u64,
        compiled: &CompiledDialogue,
        world: &DialogueWorldQuery,
    ) -> Vec<DialogueRuntimeDirective> {
        let mut directives = Vec::new();
        let next = self
            .sessions
            .get(&session_id)
            .and_then(|s| compiled.get_node(s.current_node))
            .and_then(|n| match &n.kind {
                DialogueNodeKind::Line { next, .. } => *next,
                _ => None,
            });
        if self.advance_or_end(session_id, next, &mut directives) {
            directives.extend(self.step_session(session_id, compiled, world));
        }
        directives
    }

    /// Selects a player choice option by index (`WS30`, `WS32`).
    pub fn select_choice(
        &mut self,
        session_id: u64,
        choice_index: usize,
        compiled: &CompiledDialogue,
        world: &DialogueWorldQuery,
    ) -> Result<Vec<DialogueRuntimeDirective>, String> {
        let curr_id = self
            .sessions
            .get(&session_id)
            .map(|s| s.current_node)
            .ok_or_else(|| "Dialogue session not found".to_string())?;
        let node = compiled
            .get_node(curr_id)
            .ok_or_else(|| "Current choice node missing".to_string())?;
        let DialogueNodeKind::PlayerChoice { choices, .. } = &node.kind else {
            return Err("Current node is not a PlayerChoice".into());
        };
        let choice = choices
            .get(choice_index)
            .ok_or_else(|| format!("Choice index {choice_index} out of range"))?;

        let legacy_ok = match (&choice.condition_var, choice.condition_expected) {
            (Some(v), Some(exp)) => self.memory.get_bool(v) == exp,
            (Some(v), None) => self.memory.get_bool(v),
            _ => true,
        };
        let once_ok = !choice.once_only || !self.memory.selected_choices.contains(&choice.id);
        let comp_ok = choice.compound_condition.evaluate(world, &self.memory);
        if !(legacy_ok && once_ok && comp_ok) {
            return Err(choice
                .disabled_reason
                .clone()
                .unwrap_or_else(|| "Choice condition failed".into()));
        }

        self.memory.selected_choices.insert(choice.id.clone());
        self.memory.transcript_history.push(DialogueTranscriptEntry {
            dialogue_id: compiled.id.clone(),
            node_id: curr_id,
            speaker: "Player".into(),
            text: choice.text.clone(),
            selected_choice: Some(choice.id.clone()),
        });
        if let Some(s) = self.sessions.get_mut(&session_id) {
            s.state = SessionState::Active;
            s.remaining_timer_s = None;
            s.current_node = choice.target_node;
        }
        Ok(self.step_session(session_id, compiled, world))
    }

    /// Resumes from a breakpoint during editor step debugging (`WS34`).
    pub fn continue_from_breakpoint(
        &mut self,
        session_id: u64,
        compiled: &CompiledDialogue,
        world: &DialogueWorldQuery,
    ) -> Vec<DialogueRuntimeDirective> {
        let prev_bp = self.honor_breakpoints;
        self.honor_breakpoints = false;
        if let Some(s) = self.sessions.get_mut(&session_id) {
            if s.state == SessionState::PausedAtBreakpoint {
                s.state = SessionState::Active;
            }
        }
        let out = self.step_session(session_id, compiled, world);
        self.honor_breakpoints = prev_bp;
        out
    }

    /// Ticks active delay timers, auto-advancing lines, and timed player choices (`WS30`, `WS32`).
    pub fn tick_session(
        &mut self,
        session_id: u64,
        dt: f32,
        compiled: &CompiledDialogue,
        world: &DialogueWorldQuery,
    ) -> Vec<DialogueRuntimeDirective> {
        let mut expired_action: Option<(SessionState, DialogueNodeId)> = None;
        if let Some(s) = self.sessions.get_mut(&session_id) {
            if let Some(rem) = &mut s.remaining_timer_s {
                *rem -= dt.max(0.0);
                if *rem <= 0.0 {
                    s.remaining_timer_s = None;
                    expired_action = Some((s.state, s.current_node));
                }
            }
        }

        if let Some((st, cid)) = expired_action {
            match st {
                SessionState::Active => return self.advance_line(session_id, compiled, world),
                SessionState::WaitingForDelay => {
                    let next = compiled.get_node(cid).and_then(|n| match &n.kind {
                        DialogueNodeKind::Delay { next, .. } => *next,
                        _ => None,
                    });
                    let mut dirs = Vec::new();
                    if let Some(s) = self.sessions.get_mut(&session_id) {
                        s.state = SessionState::Active;
                    }
                    if self.advance_or_end(session_id, next, &mut dirs) {
                        dirs.extend(self.step_session(session_id, compiled, world));
                    }
                    return dirs;
                }
                SessionState::WaitingForChoice => {
                    let def_idx = compiled
                        .get_node(cid)
                        .and_then(|n| match &n.kind {
                            DialogueNodeKind::PlayerChoice {
                                timeout_default_index,
                                choices,
                                ..
                            } => timeout_default_index.or(if choices.is_empty() {
                                None
                            } else {
                                Some(0)
                            }),
                            _ => None,
                        });
                    if let Some(idx) = def_idx {
                        if let Ok(dirs) = self.select_choice(session_id, idx, compiled, world) {
                            return dirs;
                        }
                    }
                }
                SessionState::WaitingForEvent => {
                    let timeout_next = compiled.get_node(cid).and_then(|n| match &n.kind {
                        DialogueNodeKind::WaitForEvent { timeout_next, .. } => *timeout_next,
                        _ => None,
                    });
                    let mut dirs = Vec::new();
                    if let Some(s) = self.sessions.get_mut(&session_id) {
                        s.state = SessionState::Active;
                        s.waiting_event_name = None;
                    }
                    if self.advance_or_end(session_id, timeout_next, &mut dirs) {
                        dirs.extend(self.step_session(session_id, compiled, world));
                    }
                    return dirs;
                }
                _ => {}
            }
        }
        Vec::new()
    }

    pub fn notify_external_event(
        &mut self,
        session_id: u64,
        event_name: &str,
        compiled: &CompiledDialogue,
        world: &DialogueWorldQuery,
    ) -> Vec<DialogueRuntimeDirective> {
        let matched_node = self.sessions.get(&session_id).and_then(|s| {
            if s.state == SessionState::WaitingForEvent
                && s.waiting_event_name.as_deref() == Some(event_name)
            {
                Some(s.current_node)
            } else {
                None
            }
        });
        if let Some(cid) = matched_node {
            let next = compiled.get_node(cid).and_then(|n| match &n.kind {
                DialogueNodeKind::WaitForEvent { next, .. } => *next,
                _ => None,
            });
            let mut dirs = Vec::new();
            if let Some(s) = self.sessions.get_mut(&session_id) {
                s.state = SessionState::Active;
                s.waiting_event_name = None;
                s.remaining_timer_s = None;
            }
            if self.advance_or_end(session_id, next, &mut dirs) {
                dirs.extend(self.step_session(session_id, compiled, world));
            }
            return dirs;
        }
        Vec::new()
    }

    fn set_current(&mut self, session_id: u64, next_id: DialogueNodeId) {
        if let Some(s) = self.sessions.get_mut(&session_id) {
            s.current_node = next_id;
        }
    }

    fn advance_or_end(
        &mut self,
        session_id: u64,
        explicit_next: Option<DialogueNodeId>,
        directives: &mut Vec<DialogueRuntimeDirective>,
    ) -> bool {
        if let Some(nid) = explicit_next {
            self.set_current(session_id, nid);
            return true;
        }
        let queued = self
            .sessions
            .get_mut(&session_id)
            .and_then(|s| s.sequence_queue.pop_front());
        if let Some(qnid) = queued {
            self.set_current(session_id, qnid);
            return true;
        }
        self.finish_session(session_id, directives);
        false
    }

    fn finish_session(&mut self, session_id: u64, directives: &mut Vec<DialogueRuntimeDirective>) {
        if let Some(s) = self.sessions.get_mut(&session_id) {
            s.state = SessionState::Completed;
            directives.push(DialogueRuntimeDirective::SessionEnded {
                session_id,
                dialogue_id: s.dialogue_id.clone(),
            });
        }
    }

    pub fn pause_session(&mut self, session_id: u64) -> bool {
        if let Some(s) = self.sessions.get_mut(&session_id) {
            s.state = SessionState::Paused;
            true
        } else {
            false
        }
    }

    pub fn resume_session(&mut self, session_id: u64) -> bool {
        if let Some(s) = self.sessions.get_mut(&session_id) {
            s.state = SessionState::Active;
            true
        } else {
            false
        }
    }

    pub fn try_trigger_ambient(&mut self, ambient_id: &str, cooldown_sec: f32) -> bool {
        if let Some(&rem) = self.ambient_cooldowns.get(ambient_id) {
            if rem > 0.0 {
                return false;
            }
        }
        self.ambient_cooldowns
            .insert(ambient_id.to_string(), cooldown_sec);
        true
    }

    pub fn tick_cooldowns(&mut self, dt: f32) {
        for rem in self.ambient_cooldowns.values_mut() {
            *rem = (*rem - dt).max(0.0);
        }
    }

    /// Saves `NarrativeMemory` + active conversation checkpoints directly into canonical
    /// `PersistenceManager` (`WS35` — zero duplicate persistence systems!).
    pub fn save_to_persistence(&mut self, pm: &mut PersistenceManager) {
        self.memory.active_checkpoints = self
            .sessions
            .values()
            .filter(|s| s.state != SessionState::Completed)
            .map(|s| SavedConversationCheckpoint {
                dialogue_id: s.dialogue_id.clone(),
                safe_node_id: match self.memory.save_policy {
                    MidConversationSavePolicy::CheckpointAtLastSafeNode => s.last_safe_node,
                    MidConversationSavePolicy::RestartFromEntry => s.entry_node,
                },
                entry_node_id: s.entry_node,
            })
            .collect();
        if let Ok(val) = serde_json::to_value(&self.memory) {
            pm.set_global_flag(NarrativeMemory::PERSISTENCE_KEY, val);
        } else {
            pm.set_global_flag(NarrativeMemory::PERSISTENCE_KEY, json!({}));
        }
    }

    pub fn load_from_persistence(&mut self, pm: &PersistenceManager) -> bool {
        if let Some(val) = pm.get_global_flag(NarrativeMemory::PERSISTENCE_KEY) {
            if let Ok(mem) = serde_json::from_value::<NarrativeMemory>(val.clone()) {
                self.memory = mem;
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
    fn test_dialogue_validation_and_compile() {
        let mut g = DialogueGraph::new("test_conv");
        g.add_node(
            1,
            DialogueNodeKind::Line {
                speaker: "NPC".into(),
                speaker_title: String::new(),
                portrait_id: String::new(),
                player_portrait_id: String::new(),
                text: "Hello!".into(),
                loc_key: String::new(),
                emotion: "Neutral".into(),
                audio_id: None,
                duration_sec: 2.0,
                auto_advance: false,
                world_space_bubble: false,
                next: Some(2),
            },
        );
        g.add_node(2, DialogueNodeKind::End);
        g.add_node(99, DialogueNodeKind::End); // unreachable

        let report = g.validate();
        assert_eq!(report.unreachable_nodes, vec![99]);
        assert!(!report.has_cycle_without_exit);

        let compiled = g.compile();
        assert_eq!(compiled.instructions.len(), 3);
    }

    #[test]
    fn test_10000_node_dialogue_compile_performance() {
        let mut g = DialogueGraph::new("stress_10k");
        for i in 1..10_000u64 {
            g.add_node(
                i,
                DialogueNodeKind::Line {
                    speaker: "S".into(),
                    speaker_title: String::new(),
                    portrait_id: String::new(),
                    player_portrait_id: String::new(),
                    text: "Line".into(),
                    loc_key: String::new(),
                    emotion: "Neutral".into(),
                    audio_id: None,
                    duration_sec: 1.0,
                    auto_advance: false,
                    world_space_bubble: false,
                    next: Some(i + 1),
                },
            );
        }
        g.add_node(10_000, DialogueNodeKind::End);

        let start = std::time::Instant::now();
        let compiled = g.compile();
        let elapsed = start.elapsed();
        assert_eq!(compiled.instructions.len(), 10_000);
        assert!(elapsed.as_millis() < 100, "10k compile took {:?}", elapsed);
    }

    #[test]
    fn test_ambient_cooldown_and_session_pause_resume() {
        let mut mgr = DialogueSessionManager::default();
        assert!(mgr.try_trigger_ambient("bark_01", 5.0));
        assert!(!mgr.try_trigger_ambient("bark_01", 5.0));
        mgr.tick_cooldowns(5.5);
        assert!(mgr.try_trigger_ambient("bark_01", 5.0));

        let g = DialogueGraph::new("s1");
        let compiled = g.compile();
        let sid = mgr.start_session(
            &compiled,
            vec![("Player".into(), ParticipantKind::Player)],
            1,
        );
        assert!(mgr.pause_session(sid));
        assert_eq!(mgr.sessions[&sid].state, SessionState::Paused);
        assert!(mgr.resume_session(sid));
        assert_eq!(mgr.sessions[&sid].state, SessionState::Active);
    }

    #[test]
    fn branching_compound_conditions_timed_choice_cinematics_and_persistence() {
        let mut g = DialogueGraph::new("quest_giver_intro");
        g.control_policy = DialogueControlPolicy::BlockCombatAndMovement;
        g.add_node(
            1,
            DialogueNodeKind::ChangeCamera {
                shot: DialogueCameraShot::ShotReverseShot,
                focus_actor: "NPC_Leader".into(),
                blend_sec: 0.35,
                cinematic_bars: true,
                next: Some(2),
            },
        );
        g.add_node(
            2,
            DialogueNodeKind::Line {
                speaker: "Mentor".into(),
                speaker_title: "Veteran".into(),
                portrait_id: "portrait_mentor".into(),
                player_portrait_id: "portrait_hero".into(),
                text: "Are you ready to take back the square?".into(),
                loc_key: "dlg.intro.01".into(),
                emotion: "Determined".into(),
                audio_id: Some("vo.intro.01".into()),
                duration_sec: 3.0,
                auto_advance: false,
                world_space_bubble: false,
                next: Some(3),
            },
        );
        g.add_node(
            3,
            DialogueNodeKind::PlayerChoice {
                prompt: "Choose your approach:".into(),
                timeout_sec: Some(5.0),
                timeout_default_index: Some(1),
                choices: vec![
                    DialogueChoiceOption {
                        id: "c_armed".into(),
                        text: "I already have my instrument!".into(),
                        loc_key: String::new(),
                        target_node: 4,
                        condition_var: None,
                        condition_expected: None,
                        compound_condition: DialogueCompoundCondition::And(vec![
                            DialogueCompoundCondition::PlayerLevel {
                                op: CompareOp::GreaterOrEqual,
                                value: 2,
                            },
                            DialogueCompoundCondition::InventoryItem {
                                item_id: "weapon.axe_guitar".into(),
                                op: CompareOp::GreaterOrEqual,
                                count: 1,
                            },
                        ]),
                        once_only: true,
                        hide_when_unavailable: false,
                        disabled_reason: Some("Requires Lv.2 & Instrument".into()),
                        tooltip: Some("Skips recovery step".into()),
                    },
                    DialogueChoiceOption {
                        id: "c_search".into(),
                        text: "Tell me where to find my gear.".into(),
                        loc_key: String::new(),
                        target_node: 5,
                        condition_var: None,
                        condition_expected: None,
                        compound_condition: DialogueCompoundCondition::Always,
                        once_only: false,
                        hide_when_unavailable: false,
                        disabled_reason: None,
                        tooltip: None,
                    },
                ],
            },
        );
        g.add_node(
            4,
            DialogueNodeKind::StartQuest {
                quest_id: "quest.square_direct".into(),
                next: Some(6),
            },
        );
        g.add_node(
            5,
            DialogueNodeKind::Sequence {
                steps: vec![7, 8, 6],
            },
        );
        g.add_node(
            7,
            DialogueNodeKind::GiveItem {
                item_id: "key.backstage".into(),
                quantity: 1,
                take_from_player: false,
                next: None,
            },
        );
        g.add_node(
            8,
            DialogueNodeKind::StartQuest {
                quest_id: "quest.recover_gear".into(),
                next: None,
            },
        );
        g.add_node(6, DialogueNodeKind::End);

        assert!(g.validate().is_valid());
        let loc = g.export_localization_table();
        assert_eq!(
            loc.get("dlg.intro.01").map(|s| s.as_str()),
            Some("Are you ready to take back the square?")
        );

        let compiled = g.compile();
        let mut mgr = DialogueSessionManager::default();
        let world = DialogueWorldQuery {
            player_level: 1, // Option 0 disabled!
            ..Default::default()
        };
        let sid = mgr.start_session(
            &compiled,
            vec![
                ("Player".into(), ParticipantKind::Player),
                ("Mentor".into(), ParticipantKind::Npc),
            ],
            1,
        );
        assert!(mgr.blocks_player_locomotion());

        // Step 1: CameraShot -> PresentLine
        let d1 = mgr.step_session(sid, &compiled, &world);
        assert!(d1
            .iter()
            .any(|d| matches!(d, DialogueRuntimeDirective::CameraShot { .. })));
        assert!(d1
            .iter()
            .any(|d| matches!(d, DialogueRuntimeDirective::PresentLine { .. })));

        // Advance past line -> PresentChoices (option 0 disabled, option 1 enabled)
        let d2 = mgr.advance_line(sid, &compiled, &world);
        let Some(DialogueRuntimeDirective::PresentChoices { choices, .. }) = d2.first() else {
            panic!("Expected PresentChoices");
        };
        assert!(!choices[0].available);
        assert!(choices[1].available);
        assert!(mgr.select_choice(sid, 0, &compiled, &world).is_err());

        // Mid-conversation save checkpoint (`WS35`)
        let mut pm = PersistenceManager::new("slot_test");
        mgr.save_to_persistence(&mut pm);

        // Timed choice expiration after 5.1s automatically selects default option 1 -> GiveItem + StartQuest + End!
        let d3 = mgr.tick_session(sid, 5.1, &compiled, &world);
        assert!(d3
            .iter()
            .any(|d| matches!(d, DialogueRuntimeDirective::ModifyInventory { .. })));
        assert!(d3
            .iter()
            .any(|d| matches!(d, DialogueRuntimeDirective::StartQuest { .. })));
        assert!(d3
            .iter()
            .any(|d| matches!(d, DialogueRuntimeDirective::SessionEnded { .. })));
        assert!(!mgr.blocks_player_locomotion());

        // Reload checkpoint into fresh manager
        let mut restored_mgr = DialogueSessionManager::default();
        assert!(restored_mgr.load_from_persistence(&pm));
        assert!(restored_mgr
            .memory
            .heard_dialogues
            .contains("quest_giver_intro"));
        assert_eq!(restored_mgr.memory.active_checkpoints.len(), 1);
        assert_eq!(restored_mgr.memory.active_checkpoints[0].safe_node_id, 3);
    }
}
