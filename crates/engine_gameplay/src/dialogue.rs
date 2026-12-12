//! Compatibility Adapter bridging `DialogueTree` onto canonical [`crate::dialogue_graph::DialogueGraph`]
//! & [`crate::dialogue_graph::DialogueSessionManager`] (`WS01`, `WS30`).

use crate::dialogue_graph::{
    CompiledDialogue, DialogueChoiceOption, DialogueCompoundCondition, DialogueGraph,
    DialogueNodeId, DialogueNodeKind, DialogueSessionManager, DialogueWorldQuery, NarrativeValue,
    ParticipantKind,
};
use engine_core::hooks::core_hooks;
use engine_core::EngineContext;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DialogueChoice {
    pub label: String,
    pub next_node: Option<String>,
    pub required_flag: Option<String>,
    pub on_select_hook: Option<String>,
    pub hook_payload: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DialogueNode {
    pub id: String,
    pub speaker: String,
    pub text: String,
    pub emotion: String,
    pub voice_clip: Option<String>,
    pub choices: Vec<DialogueChoice>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DialogueTree {
    pub id: String,
    pub start_node: String,
    pub nodes: HashMap<String, DialogueNode>,
}

impl DialogueTree {
    /// Lossless conversion into canonical [`DialogueGraph`] (`WS30`).
    pub fn to_dialogue_graph(&self) -> (DialogueGraph, BTreeMap<String, DialogueNodeId>) {
        let mut g = DialogueGraph::new(self.id.clone());
        let mut keys: Vec<String> = self.nodes.keys().cloned().collect();
        keys.sort();
        let mut id_map = BTreeMap::new();
        let mut next_num: DialogueNodeId = 1;
        for k in &keys {
            id_map.insert(k.clone(), next_num);
            next_num += 2; // Reserve `num + 1` for choice child node
        }
        let end_id = next_num;
        g.add_node(end_id, DialogueNodeKind::End);
        g.start_node = id_map.get(&self.start_node).copied().unwrap_or(end_id);

        for k in &keys {
            let src = &self.nodes[k];
            let line_id = id_map[k];
            let choice_node_id = if src.choices.is_empty() {
                end_id
            } else {
                let cid = line_id + 1;
                let opts = src
                    .choices
                    .iter()
                    .enumerate()
                    .map(|(idx, c)| DialogueChoiceOption {
                        id: format!("{}_{}", k, idx),
                        text: c.label.clone(),
                        loc_key: String::new(),
                        target_node: c
                            .next_node
                            .as_ref()
                            .and_then(|nk| id_map.get(nk).copied())
                            .unwrap_or(end_id),
                        condition_var: c.required_flag.clone(),
                        condition_expected: c.required_flag.as_ref().map(|_| true),
                        compound_condition: DialogueCompoundCondition::Always,
                        once_only: false,
                        hide_when_unavailable: false,
                        disabled_reason: None,
                        tooltip: None,
                    })
                    .collect();
                g.add_node(
                    cid,
                    DialogueNodeKind::PlayerChoice {
                        prompt: String::new(),
                        choices: opts,
                        timeout_sec: None,
                        timeout_default_index: None,
                    },
                );
                cid
            };
            g.add_node(
                line_id,
                DialogueNodeKind::Line {
                    speaker: src.speaker.clone(),
                    speaker_title: String::new(),
                    portrait_id: String::new(),
                    player_portrait_id: String::new(),
                    text: src.text.clone(),
                    loc_key: String::new(),
                    emotion: src.emotion.clone(),
                    audio_id: src.voice_clip.clone(),
                    duration_sec: 3.0,
                    auto_advance: false,
                    world_space_bubble: false,
                    next: Some(choice_node_id),
                },
            );
        }
        g.auto_layout();
        (g, id_map)
    }
}

/// Canonical-backed adapter preserving `DialogueRunner` API over [`DialogueSessionManager`].
#[derive(Default)]
pub struct DialogueRunner {
    pub active_tree: Option<DialogueTree>,
    pub current_node_id: Option<String>,
    pub session_manager: DialogueSessionManager,
    compiled: Option<CompiledDialogue>,
    active_session_id: Option<u64>,
}

impl DialogueRunner {
    pub fn start(&mut self, tree: DialogueTree, ctx: &EngineContext) {
        let start = tree.start_node.clone();
        let (graph, id_map) = tree.to_dialogue_graph();
        let compiled = graph.compile();
        let start_num = id_map.get(&start).copied().unwrap_or(compiled.start_node);
        let sid = self.session_manager.start_session(
            &compiled,
            vec![("Player".into(), ParticipantKind::Player)],
            start_num,
        );
        let _ = self
            .session_manager
            .step_session(sid, &compiled, &DialogueWorldQuery::default());
        self.compiled = Some(compiled);
        self.active_session_id = Some(sid);
        ctx.emit_canonical_event(
            core_hooks::DIALOGUE_STARTED,
            "engine_gameplay",
            &json!({ "dialogue_id": tree.id, "node": start }),
        );
        self.current_node_id = Some(start);
        self.active_tree = Some(tree);
    }

    pub fn current_node(&self) -> Option<&DialogueNode> {
        let tree = self.active_tree.as_ref()?;
        let nid = self.current_node_id.as_ref()?;
        tree.nodes.get(nid)
    }

    pub fn choose(&mut self, choice_idx: usize, ctx: &EngineContext) -> bool {
        let choice = {
            let Some(node) = self.current_node() else {
                return false;
            };
            let Some(c) = node.choices.get(choice_idx) else {
                return false;
            };
            c.clone()
        };

        if let Some(flag) = &choice.required_flag {
            let has_persisted = ctx.persistence.read().get_global_flag(flag).is_some();
            if !has_persisted && !self.session_manager.memory.get_bool(flag) {
                return false;
            }
            self.session_manager
                .memory
                .set_var(flag.clone(), NarrativeValue::Bool(true));
        }

        if let (Some(sid), Some(compiled)) = (self.active_session_id, self.compiled.as_ref()) {
            let world = DialogueWorldQuery::default();
            let _ = self.session_manager.advance_line(sid, compiled, &world);
            let _ = self
                .session_manager
                .select_choice(sid, choice_idx, compiled, &world);
        }

        ctx.emit_canonical_event(
            core_hooks::DIALOGUE_CHOICE,
            "engine_gameplay",
            &json!({ "label": choice.label, "next_node": choice.next_node }),
        );

        if let Some(hook) = &choice.on_select_hook {
            ctx.emit_canonical_event(
                hook,
                "engine_gameplay::dialogue",
                &choice.hook_payload,
            );
        }

        self.current_node_id = choice.next_node;
        if self.current_node_id.is_none() {
            self.active_tree = None;
            self.active_session_id = None;
        }
        true
    }
}
