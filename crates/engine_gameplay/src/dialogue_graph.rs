//! Advanced Dialogue Graph, Compiler, Narrative Memory & Multi-Participant Session Manager.
//!
//! 100% game-agnostic, data-driven, and optimized for zero-allocation runtime execution.

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};

pub type DialogueNodeId = u64;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum NarrativeValue {
    Bool(bool),
    Int(i64),
    Float(f64),
    String(String),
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DialogueChoiceOption {
    pub id: String,
    pub text: String,
    pub target_node: DialogueNodeId,
    pub condition_var: Option<String>,
    pub condition_expected: Option<bool>,
    pub once_only: bool,
    pub disabled_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum DialogueNodeKind {
    Start,
    End,
    Line {
        speaker: String,
        text: String,
        emotion: String,
        audio_id: Option<String>,
        duration_sec: f32,
        next: Option<DialogueNodeId>,
    },
    PlayerChoice {
        prompt: String,
        choices: Vec<DialogueChoiceOption>,
    },
    ConditionalBranch {
        var_name: String,
        expected: bool,
        true_next: Option<DialogueNodeId>,
        false_next: Option<DialogueNodeId>,
    },
    RandomBranch {
        targets: Vec<DialogueNodeId>,
    },
    SetVariable {
        scope: VariableScope,
        name: String,
        value: NarrativeValue,
        next: Option<DialogueNodeId>,
    },
    EmitEvent {
        event_name: String,
        next: Option<DialogueNodeId>,
    },
    Jump {
        target: DialogueNodeId,
    },
    CustomNode {
        type_tag: String,
        next: Option<DialogueNodeId>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DialogueGraphNode {
    pub id: DialogueNodeId,
    pub kind: DialogueNodeKind,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DialogueGraph {
    pub id: String,
    pub start_node: DialogueNodeId,
    pub nodes: HashMap<DialogueNodeId, DialogueGraphNode>,
}

#[derive(Debug, Clone, Default)]
pub struct DialogueValidationReport {
    pub unreachable_nodes: Vec<DialogueNodeId>,
    pub missing_targets: Vec<(DialogueNodeId, DialogueNodeId)>,
    pub has_cycle_without_exit: bool,
}

impl DialogueValidationReport {
    pub fn is_valid(&self) -> bool {
        self.unreachable_nodes.is_empty()
            && self.missing_targets.is_empty()
            && !self.has_cycle_without_exit
    }
}

impl DialogueGraph {
    pub fn new(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            start_node: 1,
            nodes: HashMap::new(),
        }
    }

    pub fn add_node(&mut self, id: DialogueNodeId, kind: DialogueNodeKind) {
        self.nodes.insert(id, DialogueGraphNode { id, kind });
    }

    fn outgoing_targets(node: &DialogueGraphNode) -> Vec<DialogueNodeId> {
        match &node.kind {
            DialogueNodeKind::Start => vec![],
            DialogueNodeKind::End => vec![],
            DialogueNodeKind::Line { next, .. }
            | DialogueNodeKind::SetVariable { next, .. }
            | DialogueNodeKind::EmitEvent { next, .. }
            | DialogueNodeKind::CustomNode { next, .. } => next.into_iter().copied().collect(),
            DialogueNodeKind::PlayerChoice { choices, .. } => {
                choices.iter().map(|c| c.target_node).collect()
            }
            DialogueNodeKind::ConditionalBranch {
                true_next,
                false_next,
                ..
            } => true_next
                .into_iter()
                .chain(false_next.into_iter())
                .copied()
                .collect(),
            DialogueNodeKind::RandomBranch { targets } => targets.clone(),
            DialogueNodeKind::Jump { target } => vec![*target],
        }
    }

    pub fn validate(&self) -> DialogueValidationReport {
        let mut report = DialogueValidationReport::default();
        if !self.nodes.contains_key(&self.start_node) {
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
            for target in Self::outgoing_targets(node) {
                if !self.nodes.contains_key(&target) {
                    report.missing_targets.push((curr, target));
                } else if visited.insert(target) {
                    queue.push_back(target);
                }
            }
        }

        for &id in self.nodes.keys() {
            if !visited.contains(&id) {
                report.unreachable_nodes.push(id);
            }
        }
        report.has_cycle_without_exit = !reached_end && !self.nodes.is_empty();
        report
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
            start_index: index_map.get(&self.start_node).copied().unwrap_or(0),
            index_map,
            instructions,
        }
    }
}

#[derive(Debug, Clone)]
pub struct CompiledDialogue {
    pub id: String,
    pub start_index: usize,
    pub index_map: HashMap<DialogueNodeId, usize>,
    pub instructions: Vec<DialogueGraphNode>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NarrativeMemory {
    pub variables: HashMap<String, NarrativeValue>,
    pub relationships: HashMap<String, i32>,
    pub heard_dialogues: HashSet<String>,
    pub selected_choices: HashSet<String>,
}

impl NarrativeMemory {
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
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ParticipantKind {
    Player,
    Npc,
    Radio,
    Terminal,
    Narrator,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionState {
    Active,
    Paused,
    Completed,
}

#[derive(Debug, Clone)]
pub struct DialogueSession {
    pub session_id: u64,
    pub dialogue_id: String,
    pub participants: Vec<(String, ParticipantKind)>,
    pub current_node: DialogueNodeId,
    pub state: SessionState,
}

/// Manages concurrent dialogue sessions, interruptions, and ambient cooldowns.
#[derive(Debug, Default)]
pub struct DialogueSessionManager {
    next_session_id: u64,
    pub sessions: HashMap<u64, DialogueSession>,
    pub ambient_cooldowns: HashMap<String, f32>,
    pub memory: NarrativeMemory,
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
                state: SessionState::Active,
            },
        );
        id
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
                text: "Hello!".into(),
                emotion: "Neutral".into(),
                audio_id: None,
                duration_sec: 2.0,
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
                    text: "Line".into(),
                    emotion: "Neutral".into(),
                    audio_id: None,
                    duration_sec: 1.0,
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
}
