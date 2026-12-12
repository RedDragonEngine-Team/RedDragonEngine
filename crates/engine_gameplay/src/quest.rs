//! Compatibility Adapter bridging legacy `Quest` / `QuestManager` onto canonical
//! [`crate::dragon_quest::DragonQuestRuntime`] & [`crate::dragon_quest::QuestGraphAsset`] (`WS01`, `WS50`).

use crate::dialogue_graph::{DialogueCompoundCondition, DialogueWorldQuery, NarrativeMemory};
use crate::dragon_quest::{
    CanonicalObjectiveKind, DragonQuestRuntime, QuestCategory, QuestGraphAsset, QuestGraphNodeKind,
    QuestObjectiveSpec, WorldStateStore,
};
use engine_core::hooks::core_hooks;
use engine_core::EngineContext;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum QuestStatus {
    Locked,
    Active,
    Completed,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuestObjective {
    pub id: String,
    pub description: String,
    pub trigger_event: String,
    pub target_count: u32,
    pub current_count: u32,
    pub optional: bool,
}

impl QuestObjective {
    pub fn is_done(&self) -> bool {
        self.current_count >= self.target_count
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Quest {
    pub id: String,
    pub title: String,
    pub summary: String,
    pub status: QuestStatus,
    pub objectives: Vec<QuestObjective>,
    pub on_complete_hook: Option<String>,
    pub rewards: Value,
}

impl Quest {
    /// Lossless conversion into canonical [`QuestGraphAsset`] (`WS50`, `WS52`).
    pub fn to_quest_graph(&self) -> QuestGraphAsset {
        let mut g = QuestGraphAsset::new(self.id.clone(), self.title.clone());
        g.summary = self.summary.clone();
        g.category = QuestCategory::MainQuest;
        g.start_node = 1;
        let first_next = if self.objectives.is_empty() { 2 } else { 2 };
        g.add_node(
            1,
            QuestGraphNodeKind::Start {
                next: Some(first_next),
            },
            [60.0, 120.0],
        );
        let mut cur_id = 2u64;
        for obj in &self.objectives {
            let next_id = cur_id + 1;
            let spec = QuestObjectiveSpec {
                objective_id: obj.id.clone(),
                kind: CanonicalObjectiveKind::Custom("LegacyEvent".into()),
                target_key: obj.trigger_event.clone(),
                description: obj.description.clone(),
                required_count: obj.target_count.max(1),
                current_count: obj.current_count,
                optional: obj.optional,
                hidden: false,
                assigned_npc_id: None,
                marker_pos: None,
                marker_radius_m: 4.0,
                timeout_s: None,
                elapsed_s: 0.0,
                extra_condition: DialogueCompoundCondition::Always,
            };
            let kind = if obj.optional {
                QuestGraphNodeKind::OptionalObjective {
                    objective: spec,
                    next: Some(next_id),
                }
            } else {
                QuestGraphNodeKind::Objective {
                    objective: spec,
                    next: Some(next_id),
                }
            };
            g.add_node(cur_id, kind, [60.0 + (cur_id as f32 - 1.0) * 240.0, 120.0]);
            cur_id = next_id;
        }
        g.add_node(
            cur_id,
            QuestGraphNodeKind::Success,
            [60.0 + (cur_id as f32 - 1.0) * 240.0, 120.0],
        );
        g
    }
}

#[derive(Default)]
pub struct QuestManager {
    pub quests: BTreeMap<String, Quest>,
    pub canonical_runtime: DragonQuestRuntime,
    pub world_state: WorldStateStore,
}

impl QuestManager {
    pub fn register(&mut self, quest: Quest) {
        self.canonical_runtime
            .register_quest(quest.to_quest_graph());
        self.quests.insert(quest.id.clone(), quest);
    }

    pub fn activate(&mut self, quest_id: &str, ctx: &EngineContext) {
        let _ = self.canonical_runtime.start_quest(
            quest_id,
            &DialogueWorldQuery::default(),
            &NarrativeMemory::default(),
        );
        if let Some(q) = self.quests.get_mut(quest_id) {
            q.status = QuestStatus::Active;
            ctx.emit_canonical_event(
                core_hooks::QUEST_UPDATED,
                "engine_gameplay::quest",
                &json!({ "quest_id": quest_id, "status": "Active" }),
            );
        }
    }

    pub fn notify_event(&mut self, event_key: &str, amount: u32, ctx: &EngineContext) {
        self.canonical_runtime.notify_objective_event(
            None,
            &CanonicalObjectiveKind::Custom("LegacyEvent".into()),
            event_key,
            amount,
            &DialogueWorldQuery::default(),
            &NarrativeMemory::default(),
            &mut self.world_state,
        );
        let mut completed_hooks = Vec::new();
        for q in self.quests.values_mut() {
            if q.status != QuestStatus::Active {
                continue;
            }
            let mut changed = false;
            for obj in &mut q.objectives {
                if obj.trigger_event == event_key && !obj.is_done() {
                    obj.current_count = (obj.current_count + amount).min(obj.target_count);
                    changed = true;
                }
            }
            if changed {
                let all_required_done = q
                    .objectives
                    .iter()
                    .filter(|o| !o.optional)
                    .all(|o| o.is_done());

                if all_required_done {
                    q.status = QuestStatus::Completed;
                    completed_hooks.push((
                        q.id.clone(),
                        q.on_complete_hook.clone(),
                        q.rewards.clone(),
                    ));
                } else {
                    ctx.emit_canonical_event(
                        core_hooks::QUEST_UPDATED,
                        "engine_gameplay::quest",
                        &json!({ "quest_id": q.id, "event": event_key }),
                    );
                }
            }
        }

        for (qid, hook, rewards) in completed_hooks {
            ctx.emit_canonical_event(
                core_hooks::QUEST_COMPLETED,
                "engine_gameplay::quest",
                &json!({ "quest_id": qid, "rewards": rewards }),
            );
            if let Some(h) = hook {
                ctx.emit_canonical_event(&h, "engine_gameplay::quest", &rewards);
            }
        }
    }
}
