//! DragonAI Simulation LOD, Live Debugger Telemetry, DragonDialogue & DragonQuest
//! (MANDATO P01 — WS25, WS26, WS28, WS29, WS30).

use crate::economy::ItemStackBag;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

// ─── 1. WS25 / WS26 / WS28: 16 NPC Behaviors, Schedules, AI LOD & Live Debug ─

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum NpcBehaviorKind {
    Idle,
    Wander,
    Patrol,
    Investigate,
    Follow,
    Chase,
    Attack,
    Defend,
    Flee,
    Search,
    Retreat,
    Interact,
    Talk,
    Trade,
    AssistAllies,
    ReturnToPosition,
}

impl NpcBehaviorKind {
    pub const ALL: [NpcBehaviorKind; 16] = [
        Self::Idle,
        Self::Wander,
        Self::Patrol,
        Self::Investigate,
        Self::Follow,
        Self::Chase,
        Self::Attack,
        Self::Defend,
        Self::Flee,
        Self::Search,
        Self::Retreat,
        Self::Interact,
        Self::Talk,
        Self::Trade,
        Self::AssistAllies,
        Self::ReturnToPosition,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NpcAiLod {
    Full60Hz,
    Reduced15Hz,
    Background2Hz,
    Dormant,
}

impl NpcAiLod {
    pub fn update_interval_s(self) -> f32 {
        match self {
            Self::Full60Hz => 0.0,
            Self::Reduced15Hz => 1.0 / 15.0,
            Self::Background2Hz => 0.5,
            Self::Dormant => 2.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DailyScheduleEntry {
    pub start_hour: f32,
    pub end_hour: f32,
    pub behavior: NpcBehaviorKind,
    pub anchor_position: [f32; 3],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogicalNpc {
    pub id: u64,
    pub name: String,
    pub faction: String,
    pub position: [f32; 3],
    pub home_position: [f32; 3],
    pub health: f32,
    pub awareness: f32,
    pub suspicion: f32,
    pub aggro_target: Option<u64>,
    pub active_behavior: NpcBehaviorKind,
    pub lod: NpcAiLod,
    pub accumulator_s: f32,
    pub task_elapsed_s: f32,
    pub updates_executed: u64,
    pub blackboard: BTreeMap<String, String>,
    pub schedule: Vec<DailyScheduleEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NpcDebugSnapshot {
    pub npc_id: u64,
    pub active_behavior: NpcBehaviorKind,
    pub lod: NpcAiLod,
    pub aggro_target: Option<u64>,
    pub awareness: f32,
    pub task_elapsed_s: f32,
    pub updates_executed: u64,
    pub blackboard_keys: usize,
}

#[derive(Debug, Clone, Default)]
pub struct DragonAiCrowdSim {
    pub npcs: Vec<LogicalNpc>,
    pub world_hour: f32,
}

impl DragonAiCrowdSim {
    pub fn spawn_npc(&mut self, id: u64, name: impl Into<String>, faction: impl Into<String>, pos: [f32; 3]) {
        self.npcs.push(LogicalNpc {
            id,
            name: name.into(),
            faction: faction.into(),
            position: pos,
            home_position: pos,
            health: 100.0,
            awareness: 0.0,
            suspicion: 0.0,
            aggro_target: None,
            active_behavior: NpcBehaviorKind::Idle,
            lod: NpcAiLod::Full60Hz,
            accumulator_s: 0.0,
            task_elapsed_s: 0.0,
            updates_executed: 0,
            blackboard: BTreeMap::new(),
            schedule: Vec::new(),
        });
    }

    /// Ticks all logical NPCs with distance-based AI LOD, preserving high-priority combat events.
    /// Returns the number of NPCs actually evaluated this tick.
    pub fn tick(&mut self, dt: f32, player_pos: [f32; 3]) -> usize {
        self.world_hour = (self.world_hour + dt * 0.01) % 24.0;
        let mut evaluated = 0usize;

        for npc in &mut self.npcs {
            let dx = npc.position[0] - player_pos[0];
            let dy = npc.position[1] - player_pos[1];
            let dz = npc.position[2] - player_pos[2];
            let dist_sq = dx * dx + dy * dy + dz * dz;

            // Combat aggro overrides distance LOD so critical threats never freeze
            npc.lod = if npc.aggro_target.is_some() || dist_sq < 30.0 * 30.0 {
                NpcAiLod::Full60Hz
            } else if dist_sq < 90.0 * 90.0 {
                NpcAiLod::Reduced15Hz
            } else if dist_sq < 220.0 * 220.0 {
                NpcAiLod::Background2Hz
            } else {
                NpcAiLod::Dormant
            };

            npc.accumulator_s += dt;
            if npc.accumulator_s < npc.lod.update_interval_s() {
                continue;
            }
            let step_dt = npc.accumulator_s;
            npc.accumulator_s = 0.0;
            npc.task_elapsed_s += step_dt;
            npc.updates_executed += 1;
            evaluated += 1;

            // Perception & decision step
            if npc.health <= 20.0 && npc.aggro_target.is_some() {
                npc.active_behavior = NpcBehaviorKind::Retreat;
            } else if npc.aggro_target.is_some() {
                npc.active_behavior = if dist_sq < 9.0 {
                    NpcBehaviorKind::Attack
                } else {
                    NpcBehaviorKind::Chase
                };
            } else if npc.faction == "Hostile" && dist_sq < 18.0 * 18.0 {
                npc.awareness = (npc.awareness + step_dt * 1.5).min(1.0);
                if npc.awareness >= 0.8 {
                    npc.aggro_target = Some(1);
                    npc.active_behavior = NpcBehaviorKind::Chase;
                } else {
                    npc.active_behavior = NpcBehaviorKind::Investigate;
                }
            } else if let Some(sched) = npc
                .schedule
                .iter()
                .find(|s| self.world_hour >= s.start_hour && self.world_hour < s.end_hour)
            {
                npc.active_behavior = sched.behavior;
            } else {
                npc.active_behavior = NpcBehaviorKind::Patrol;
            }

            npc.blackboard
                .insert("behavior".into(), format!("{:?}", npc.active_behavior));
        }

        evaluated
    }

    pub fn debug_snapshots(&self) -> Vec<NpcDebugSnapshot> {
        self.npcs
            .iter()
            .map(|n| NpcDebugSnapshot {
                npc_id: n.id,
                active_behavior: n.active_behavior,
                lod: n.lod,
                aggro_target: n.aggro_target,
                awareness: n.awareness,
                task_elapsed_s: n.task_elapsed_s,
                updates_executed: n.updates_executed,
                blackboard_keys: n.blackboard.len(),
            })
            .collect()
    }
}

// ─── 2. WS29: DragonDialogue (Conditions, Portraits, Emotions, History) ──────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum DialogueCondition {
    Always,
    HasItem { item_id: String, min_qty: u32 },
    MinReputation { faction: String, min_rep: i32 },
    MinAttribute { attr: String, min_val: f32 },
    QuestState { quest_id: String, required_state: String },
    FlagEquals { key: String, expected: String },
}

#[derive(Debug, Clone, Default)]
pub struct DialogueEvalContext {
    pub bag: ItemStackBag,
    pub reputations: BTreeMap<String, i32>,
    pub attributes: BTreeMap<String, f32>,
    pub quest_states: BTreeMap<String, String>,
    pub flags: BTreeMap<String, String>,
}

impl DialogueCondition {
    pub fn evaluate(&self, ctx: &DialogueEvalContext) -> bool {
        match self {
            DialogueCondition::Always => true,
            DialogueCondition::HasItem { item_id, min_qty } => ctx.bag.count(item_id) >= *min_qty,
            DialogueCondition::MinReputation { faction, min_rep } => {
                ctx.reputations.get(faction).copied().unwrap_or(0) >= *min_rep
            }
            DialogueCondition::MinAttribute { attr, min_val } => {
                ctx.attributes.get(attr).copied().unwrap_or(0.0) >= *min_val
            }
            DialogueCondition::QuestState {
                quest_id,
                required_state,
            } => ctx.quest_states.get(quest_id).map(|s| s.as_str()) == Some(required_state.as_str()),
            DialogueCondition::FlagEquals { key, expected } => {
                ctx.flags.get(key).map(|s| s.as_str()) == Some(expected.as_str())
            }
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DialogueChoiceDef {
    pub id: String,
    pub loc_key: String,
    pub text: String,
    pub condition: DialogueCondition,
    pub next_node: Option<String>,
    pub emit_event: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DialogueNodeDef {
    pub id: String,
    pub speaker: String,
    pub portrait_id: String,
    pub emotion: String,
    pub loc_key: String,
    pub text: String,
    pub voice_cue: Option<String>,
    pub auto_advance_s: Option<f32>,
    pub choices: Vec<DialogueChoiceDef>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DialogueHistoryEntry {
    pub node_id: String,
    pub speaker: String,
    pub text: String,
    pub chosen_option: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DragonDialogueSession {
    pub dialogue_id: String,
    pub nodes: BTreeMap<String, DialogueNodeDef>,
    pub current_node: Option<String>,
    pub history: Vec<DialogueHistoryEntry>,
    pub emitted_events: Vec<String>,
}

impl DragonDialogueSession {
    pub fn start(
        dialogue_id: impl Into<String>,
        nodes: BTreeMap<String, DialogueNodeDef>,
        entry_node: impl Into<String>,
    ) -> Self {
        Self {
            dialogue_id: dialogue_id.into(),
            nodes,
            current_node: Some(entry_node.into()),
            history: Vec::new(),
            emitted_events: Vec::new(),
        }
    }

    pub fn available_choices<'a>(&'a self, ctx: &DialogueEvalContext) -> Vec<&'a DialogueChoiceDef> {
        let Some(ref cur_id) = self.current_node else {
            return Vec::new();
        };
        let Some(node) = self.nodes.get(cur_id) else {
            return Vec::new();
        };
        node.choices
            .iter()
            .filter(|c| c.condition.evaluate(ctx))
            .collect()
    }

    pub fn select_choice(&mut self, choice_id: &str, ctx: &DialogueEvalContext) -> Result<(), String> {
        let cur_id = self
            .current_node
            .clone()
            .ok_or_else(|| "Dialogue session already finished".to_string())?;
        let node = self
            .nodes
            .get(&cur_id)
            .ok_or_else(|| format!("Dialogue node '{cur_id}' missing"))?
            .clone();
        let choice = node
            .choices
            .iter()
            .find(|c| c.id == choice_id)
            .ok_or_else(|| format!("Choice '{choice_id}' not found on node '{cur_id}'"))?;
        if !choice.condition.evaluate(ctx) {
            return Err(format!("Condition failed for choice '{choice_id}'"));
        }
        self.history.push(DialogueHistoryEntry {
            node_id: cur_id,
            speaker: node.speaker,
            text: node.text,
            chosen_option: Some(choice.text.clone()),
        });
        if let Some(ref ev) = choice.emit_event {
            self.emitted_events.push(ev.clone());
        }
        self.current_node = choice.next_node.clone();
        Ok(())
    }

    pub fn is_finished(&self) -> bool {
        self.current_node.is_none()
    }
}

// ─── 3. WS30: DragonQuest (12 Objective Types, Idempotent Events, Journal) ───

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum QuestObjectiveKind {
    TalkToNpc,
    ReachLocation,
    CollectItem,
    DeliverItem,
    DefeatEnemies,
    Interact,
    Explore,
    Survive,
    Protect,
    Escort,
    CompleteSequence,
    TriggerEvent,
}

impl QuestObjectiveKind {
    pub const ALL: [QuestObjectiveKind; 12] = [
        Self::TalkToNpc,
        Self::ReachLocation,
        Self::CollectItem,
        Self::DeliverItem,
        Self::DefeatEnemies,
        Self::Interact,
        Self::Explore,
        Self::Survive,
        Self::Protect,
        Self::Escort,
        Self::CompleteSequence,
        Self::TriggerEvent,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum QuestStatus {
    Available,
    Active,
    Completed,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuestObjective {
    pub id: String,
    pub kind: QuestObjectiveKind,
    pub target_key: String,
    pub description: String,
    pub required_count: u32,
    pub current_count: u32,
    pub optional: bool,
    pub hidden: bool,
    pub time_limit_s: Option<f32>,
    pub elapsed_s: f32,
}

impl QuestObjective {
    pub fn is_complete(&self) -> bool {
        self.current_count >= self.required_count
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuestRecord {
    pub id: String,
    pub title: String,
    pub is_main_quest: bool,
    pub repeatable: bool,
    pub prerequisites: Vec<String>,
    pub status: QuestStatus,
    pub sequential: bool,
    pub objectives: Vec<QuestObjective>,
    pub reward_xp: u32,
    pub reward_gold: u64,
    pub reward_items: Vec<(String, u32)>,
}

/// Persistent Quest Journal with duplicate-event deduplication and all 12 objective types.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DragonQuestJournal {
    pub quests: BTreeMap<String, QuestRecord>,
    pub tracked_quest_id: Option<String>,
    pub processed_event_ids: HashSet<String>,
}

impl DragonQuestJournal {
    pub fn register_quest(&mut self, quest: QuestRecord) {
        self.quests.insert(quest.id.clone(), quest);
    }

    pub fn accept_quest(&mut self, quest_id: &str) -> Result<(), String> {
        let prereqs = self
            .quests
            .get(quest_id)
            .ok_or_else(|| format!("Quest '{quest_id}' not found"))?
            .prerequisites
            .clone();
        for pre in &prereqs {
            if self.quests.get(pre).map(|q| q.status) != Some(QuestStatus::Completed) {
                return Err(format!("Prerequisite quest '{pre}' not completed"));
            }
        }
        let q = self.quests.get_mut(quest_id).unwrap();
        if q.status == QuestStatus::Completed && !q.repeatable {
            return Err(format!("Quest '{quest_id}' is not repeatable"));
        }
        q.status = QuestStatus::Active;
        for obj in &mut q.objectives {
            obj.current_count = 0;
            obj.elapsed_s = 0.0;
        }
        if self.tracked_quest_id.is_none() {
            self.tracked_quest_id = Some(quest_id.to_string());
        }
        Ok(())
    }

    /// Processes a gameplay event with explicit `event_uid` deduplication so duplicate events
    /// never double-count quest progress. Returns IDs of quests completed on this call.
    pub fn notify_event(
        &mut self,
        event_uid: &str,
        kind: QuestObjectiveKind,
        target_key: &str,
        delta: u32,
    ) -> Vec<String> {
        if !self.processed_event_ids.insert(event_uid.to_string()) {
            return Vec::new(); // Duplicate event safely ignored!
        }

        let mut newly_completed = Vec::new();
        for quest in self.quests.values_mut() {
            if quest.status != QuestStatus::Active {
                continue;
            }
            for obj in &mut quest.objectives {
                if obj.is_complete() {
                    continue;
                }
                if obj.kind == kind && obj.target_key == target_key {
                    obj.current_count = obj.current_count.saturating_add(delta).min(obj.required_count);
                }
                if quest.sequential && !obj.optional {
                    break; // Only advance first incomplete mandatory objective
                }
            }
            let all_mandatory_done = quest
                .objectives
                .iter()
                .filter(|o| !o.optional)
                .all(|o| o.is_complete());
            if all_mandatory_done {
                quest.status = QuestStatus::Completed;
                newly_completed.push(quest.id.clone());
            }
        }
        newly_completed
    }

    pub fn tick_timers(&mut self, dt: f32) -> Vec<String> {
        let mut failed = Vec::new();
        for quest in self.quests.values_mut() {
            if quest.status != QuestStatus::Active {
                continue;
            }
            for obj in &mut quest.objectives {
                if !obj.is_complete() {
                    if let Some(limit) = obj.time_limit_s {
                        obj.elapsed_s += dt.max(0.0);
                        if obj.elapsed_s >= limit && !obj.optional {
                            quest.status = QuestStatus::Failed;
                            failed.push(quest.id.clone());
                            break;
                        }
                    }
                }
            }
        }
        failed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ai_crowd_sim_scales_to_1000_npcs_with_lod_and_live_debug_telemetry() {
        assert_eq!(NpcBehaviorKind::ALL.len(), 16);
        let mut sim = DragonAiCrowdSim::default();
        for i in 0..1_000u64 {
            let ring = (i as f32) * 0.4;
            sim.spawn_npc(i, format!("npc_{i}"), if i % 3 == 0 { "Hostile" } else { "Civilian" }, [ring, 0.0, 0.0]);
        }
        let first_eval = sim.tick(0.016, [0.0, 0.0, 0.0]);
        assert!(first_eval > 0 && first_eval < 1_000, "LOD should cull distant NPCs, evaluated={first_eval}");
        let snaps = sim.debug_snapshots();
        assert_eq!(snaps.len(), 1_000);
    }

    #[test]
    fn dialogue_conditions_history_and_quest_journal_idempotency() {
        assert_eq!(QuestObjectiveKind::ALL.len(), 12);

        let mut nodes = BTreeMap::new();
        nodes.insert(
            "start".into(),
            DialogueNodeDef {
                id: "start".into(),
                speaker: "Guild Master".into(),
                portrait_id: "portrait_gm".into(),
                emotion: "Serious".into(),
                loc_key: "dlg.gm.intro".into(),
                text: "The citadel gate is overrun. Will you help?".into(),
                voice_cue: Some("vo_gm_01".into()),
                auto_advance_s: None,
                choices: vec![
                    DialogueChoiceDef {
                        id: "accept".into(),
                        loc_key: "dlg.accept".into(),
                        text: "I will clear the gate.".into(),
                        condition: DialogueCondition::Always,
                        next_node: None,
                        emit_event: Some("quest.accept.citadel".into()),
                    },
                    DialogueChoiceDef {
                        id: "secret".into(),
                        loc_key: "dlg.secret".into(),
                        text: "Show Royal Seal".into(),
                        condition: DialogueCondition::HasItem {
                            item_id: "royal_seal".into(),
                            min_qty: 1,
                        },
                        next_node: None,
                        emit_event: Some("quest.bonus".into()),
                    },
                ],
            },
        );
        let mut ctx = DialogueEvalContext::default();
        let mut dlg = DragonDialogueSession::start("dlg_citadel", nodes, "start");
        assert_eq!(dlg.available_choices(&ctx).len(), 1);
        ctx.bag.add("royal_seal", 1).unwrap();
        assert_eq!(dlg.available_choices(&ctx).len(), 2);
        dlg.select_choice("accept", &ctx).unwrap();
        assert!(dlg.is_finished());
        assert_eq!(dlg.history.len(), 1);
        assert_eq!(dlg.emitted_events, vec!["quest.accept.citadel"]);

        // Quest journal duplicate-event idempotency & JSON persistence
        let mut journal = DragonQuestJournal::default();
        journal.register_quest(QuestRecord {
            id: "q_citadel".into(),
            title: "Defend the Citadel".into(),
            is_main_quest: true,
            repeatable: false,
            prerequisites: vec![],
            status: QuestStatus::Available,
            sequential: true,
            objectives: vec![QuestObjective {
                id: "kill_raiders".into(),
                kind: QuestObjectiveKind::DefeatEnemies,
                target_key: "raider".into(),
                description: "Defeat 2 Raiders".into(),
                required_count: 2,
                current_count: 0,
                optional: false,
                hidden: false,
                time_limit_s: None,
                elapsed_s: 0.0,
            }],
            reward_xp: 250,
            reward_gold: 100,
            reward_items: vec![("steel_blade".into(), 1)],
        });
        journal.accept_quest("q_citadel").unwrap();

        // Duplicate event_uid must NOT double-count!
        assert!(journal
            .notify_event("ev_1", QuestObjectiveKind::DefeatEnemies, "raider", 1)
            .is_empty());
        assert!(journal
            .notify_event("ev_1", QuestObjectiveKind::DefeatEnemies, "raider", 1)
            .is_empty());
        assert_eq!(journal.quests["q_citadel"].objectives[0].current_count, 1);

        let done = journal.notify_event("ev_2", QuestObjectiveKind::DefeatEnemies, "raider", 1);
        assert_eq!(done, vec!["q_citadel"]);
        assert_eq!(journal.quests["q_citadel"].status, QuestStatus::Completed);

        let saved = serde_json::to_string(&journal).unwrap();
        let loaded: DragonQuestJournal = serde_json::from_str(&saved).unwrap();
        assert_eq!(loaded.quests["q_citadel"].status, QuestStatus::Completed);
    }
}
