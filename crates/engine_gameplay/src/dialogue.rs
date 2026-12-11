//! Branching Dialogue System integrated with Engine Hooks & Persistence flags.

use engine_core::hooks::core_hooks;
use engine_core::EngineContext;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;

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

#[derive(Default)]
pub struct DialogueRunner {
    pub active_tree: Option<DialogueTree>,
    pub current_node_id: Option<String>,
}

impl DialogueRunner {
    pub fn start(&mut self, tree: DialogueTree, ctx: &EngineContext) {
        let start = tree.start_node.clone();
        ctx.hooks.do_action(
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
            if ctx.persistence.read().get_global_flag(flag).is_none() {
                return false;
            }
        }

        ctx.hooks.do_action(
            core_hooks::DIALOGUE_CHOICE,
            "engine_gameplay",
            &json!({ "label": choice.label, "next_node": choice.next_node }),
        );

        if let Some(hook) = &choice.on_select_hook {
            ctx.hooks
                .do_action(hook, "engine_gameplay::dialogue", &choice.hook_payload);
        }

        self.current_node_id = choice.next_node;
        if self.current_node_id.is_none() {
            self.active_tree = None;
        }
        true
    }
}
