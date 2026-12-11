//! Dynamic Mission / Quest & World Event System.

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

#[derive(Default)]
pub struct QuestManager {
    pub quests: BTreeMap<String, Quest>,
}

impl QuestManager {
    pub fn register(&mut self, quest: Quest) {
        self.quests.insert(quest.id.clone(), quest);
    }

    pub fn activate(&mut self, quest_id: &str, ctx: &EngineContext) {
        if let Some(q) = self.quests.get_mut(quest_id) {
            q.status = QuestStatus::Active;
            ctx.hooks.do_action(
                core_hooks::QUEST_UPDATED,
                "engine_gameplay::quest",
                &json!({ "quest_id": quest_id, "status": "Active" }),
            );
        }
    }

    /// Notify the quest system of ANY game event (e.g. "item_collected:key_01", "reached:palermo_piazza").
    pub fn notify_event(&mut self, event_key: &str, amount: u32, ctx: &EngineContext) {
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
                    ctx.hooks.do_action(
                        core_hooks::QUEST_UPDATED,
                        "engine_gameplay::quest",
                        &json!({ "quest_id": q.id, "event": event_key }),
                    );
                }
            }
        }

        for (qid, hook, rewards) in completed_hooks {
            ctx.hooks.do_action(
                core_hooks::QUEST_COMPLETED,
                "engine_gameplay::quest",
                &json!({ "quest_id": qid, "rewards": rewards }),
            );
            if let Some(h) = hook {
                ctx.hooks.do_action(&h, "engine_gameplay::quest", &rewards);
            }
        }
    }
}
