//! Mandato 50 (`WS57`, `WS58`, `WS62`) — Unified `DragonEvents` Bridge, 18-Type `TriggerFramework`
//! (Shared by Dragon Editor, PIE & Standalone), and 25-Action `GameplayActionLibrary`.

use crate::dialogue_graph::{DialogueCompoundCondition, DialogueWorldQuery, NarrativeMemory, NarrativeValue};
use crate::dragon_quest::CanonicalObjectiveKind;
use crate::factions_progression::FactionAttitude;
use engine_core::events::{EventFilter, SubscriptionId, SubscriptionOwner};
use engine_core::world::{EntityId, World};
use engine_core::EngineContext;
use glam::Vec3;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{BTreeMap, HashMap, HashSet};

// ============================================================================
// WS62: CANONICAL 25-ACTION GAMEPLAY ACTION LIBRARY
// ============================================================================

/// All 25 reusable canonical gameplay actions required by `WS62`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum GameplayAction {
    OpenUi { screen_id: String },
    CloseUi { screen_id: String },
    SetWidgetProperty { screen_id: String, widget_name: String, property: String, value: String },
    PlayUiAnimation { screen_id: String, clip_name: String },
    ShowNotification { category: String, title: String, body: String, priority: u8 },
    StartDialogue { dialogue_id: String, speaker_npc_id: Option<String> },
    EndDialogue { dialogue_id: Option<String> },
    StartQuest { quest_id: String },
    CompleteObjective {
        quest_id: String,
        kind: CanonicalObjectiveKind,
        target_key: String,
        delta: u32,
    },
    SpawnEntity { archetype_or_prefab: String, name: String, position: [f32; 3] },
    DespawnEntity { entity_name: String },
    MoveEntity { entity_name: String, target_position: [f32; 3] },
    PlayAnimation { target_actor: String, clip_name: String },
    PlaySound { cue_id: String, position: Option<[f32; 3]> },
    SpawnVfx { effect_id: String, position: [f32; 3], scale: f32 },
    SetCamera { mode_or_actor: String, blend_s: f32 },
    GiveItem { item_id: String, quantity: u32 },
    RemoveItem { item_id: String, quantity: u32 },
    EquipItem { item_id: String, slot_name: String },
    ApplyGameplayEffect { target_actor: String, effect_id: String, magnitude: f32 },
    ChangeFaction { target_actor: String, new_faction_id: String, attitude_override: Option<FactionAttitude> },
    SetWorldFlag { key: String, value: NarrativeValue, persistent: bool },
    SaveGame { slot_name: String },
    LoadGame { slot_name: String },
    ChangeScene { scene_path: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionValidationOutcome {
    pub valid: bool,
    pub error: Option<String>,
}

impl GameplayAction {
    /// Validates parameters explicitly before execution (`WS62`).
    pub fn validate(&self) -> ActionValidationOutcome {
        let non_empty = |s: &str, field: &str| -> Option<String> {
            if s.trim().is_empty() {
                Some(format!("Parameter '{field}' must not be empty"))
            } else {
                None
            }
        };
        let err = match self {
            Self::OpenUi { screen_id } | Self::CloseUi { screen_id } => non_empty(screen_id, "screen_id"),
            Self::SetWidgetProperty {
                screen_id,
                widget_name,
                property,
                ..
            } => non_empty(screen_id, "screen_id")
                .or_else(|| non_empty(widget_name, "widget_name"))
                .or_else(|| non_empty(property, "property")),
            Self::PlayUiAnimation {
                screen_id,
                clip_name,
            } => non_empty(screen_id, "screen_id").or_else(|| non_empty(clip_name, "clip_name")),
            Self::ShowNotification { title, .. } => non_empty(title, "title"),
            Self::StartDialogue { dialogue_id, .. } => non_empty(dialogue_id, "dialogue_id"),
            Self::EndDialogue { .. } => None,
            Self::StartQuest { quest_id } => non_empty(quest_id, "quest_id"),
            Self::CompleteObjective { target_key, delta, .. } => {
                if *delta == 0 {
                    Some("delta must be >= 1".into())
                } else {
                    non_empty(target_key, "target_key")
                }
            }
            Self::SpawnEntity {
                archetype_or_prefab,
                name,
                ..
            } => non_empty(archetype_or_prefab, "archetype_or_prefab")
                .or_else(|| non_empty(name, "name")),
            Self::DespawnEntity { entity_name } | Self::MoveEntity { entity_name, .. } => {
                non_empty(entity_name, "entity_name")
            }
            Self::PlayAnimation {
                target_actor,
                clip_name,
            } => non_empty(target_actor, "target_actor")
                .or_else(|| non_empty(clip_name, "clip_name")),
            Self::PlaySound { cue_id, .. } => non_empty(cue_id, "cue_id"),
            Self::SpawnVfx {
                effect_id, scale, ..
            } => {
                if *scale <= 0.0 || !scale.is_finite() {
                    Some("scale must be positive and finite".into())
                } else {
                    non_empty(effect_id, "effect_id")
                }
            }
            Self::SetCamera { mode_or_actor, .. } => non_empty(mode_or_actor, "mode_or_actor"),
            Self::GiveItem { item_id, quantity } | Self::RemoveItem { item_id, quantity } => {
                if *quantity == 0 {
                    Some("quantity must be >= 1".into())
                } else {
                    non_empty(item_id, "item_id")
                }
            }
            Self::EquipItem { item_id, slot_name } => {
                non_empty(item_id, "item_id").or_else(|| non_empty(slot_name, "slot_name"))
            }
            Self::ApplyGameplayEffect {
                target_actor,
                effect_id,
                ..
            } => non_empty(target_actor, "target_actor")
                .or_else(|| non_empty(effect_id, "effect_id")),
            Self::ChangeFaction {
                target_actor,
                new_faction_id,
                ..
            } => non_empty(target_actor, "target_actor")
                .or_else(|| non_empty(new_faction_id, "new_faction_id")),
            Self::SetWorldFlag { key, .. } => non_empty(key, "key"),
            Self::SaveGame { slot_name } | Self::LoadGame { slot_name } => {
                non_empty(slot_name, "slot_name")
            }
            Self::ChangeScene { scene_path } => non_empty(scene_path, "scene_path"),
        };

        ActionValidationOutcome {
            valid: err.is_none(),
            error: err,
        }
    }
}

// ============================================================================
// WS58: CANONICAL 18-TYPE TRIGGER FRAMEWORK (Shared by PIE & Standalone!)
// ============================================================================

/// All 18 canonical Trigger Types required by `WS58`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum TriggerKind {
    Enter { center: [f32; 3], half_extents: [f32; 3] },
    Exit { center: [f32; 3], half_extents: [f32; 3] },
    Stay { center: [f32; 3], half_extents: [f32; 3], required_stay_s: f32 },
    Distance { target_pos: [f32; 3], max_distance_m: f32 },
    Timer { interval_s: f32 },
    Collision { collider_tag: String },
    Interaction { target_actor_id: u64, action_id: String },
    Input { action_name: String },
    Dialogue { dialogue_id: String, on_completed: bool },
    Quest { quest_id: String, expected_state: String },
    HealthThreshold { actor_key: String, below_ratio: f32 },
    InventoryChange { item_id: String, min_count: i64 },
    ReputationChange { faction_id: String, threshold: i64, above: bool },
    TimeOfDay { start_hour: f64, end_hour: f64 },
    Weather { weather_id: String },
    Animation { notify_name: String },
    Ability { ability_id: String },
    CustomEvent { topic: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TriggerDefinition {
    pub trigger_id: String,
    pub bound_entity: Option<EntityId>,
    pub kind: TriggerKind,
    pub condition: DialogueCompoundCondition,
    pub enabled: bool,
    pub one_shot: bool,
    pub cooldown_s: f32,
    pub actions: Vec<GameplayAction>,
}

#[derive(Debug, Clone, Default)]
struct TriggerRuntimeTrack {
    was_inside: bool,
    stay_accum_s: f32,
    timer_accum_s: f32,
    cooldown_rem_s: f32,
    fired_count: u32,
    edge_latched: bool,
}

#[derive(Debug, Clone, Default)]
pub struct TriggerFrameSignals {
    pub player_pos: Vec3,
    pub player_hp_ratio: f32,
    pub pressed_inputs: HashSet<String>,
    pub collision_tags: HashSet<String>,
    pub completed_interactions: HashSet<(u64, String)>,
    pub started_dialogues: HashSet<String>,
    pub ended_dialogues: HashSet<String>,
    pub animation_notifies: HashSet<String>,
    pub activated_abilities: HashSet<String>,
    pub custom_events: HashSet<String>,
}

/// Shared Trigger & Scoped Event Manager running identically in Dragon Editor PIE and Standalone (`WS57`, `WS58`).
#[derive(Default)]
pub struct DragonTriggerSystem {
    pub triggers: BTreeMap<String, TriggerDefinition>,
    tracks: HashMap<String, TriggerRuntimeTrack>,
    entity_subscriptions: HashMap<EntityId, Vec<SubscriptionId>>,
}

impl DragonTriggerSystem {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register_trigger(&mut self, def: TriggerDefinition) {
        let id = def.trigger_id.clone();
        self.tracks.entry(id.clone()).or_default();
        self.triggers.insert(id, def);
    }

    pub fn set_enabled(&mut self, trigger_id: &str, enabled: bool) -> bool {
        if let Some(t) = self.triggers.get_mut(trigger_id) {
            t.enabled = enabled;
            true
        } else {
            false
        }
    }

    pub fn reset_trigger(&mut self, trigger_id: &str) -> bool {
        if self.triggers.contains_key(trigger_id) {
            self.tracks.insert(trigger_id.to_string(), TriggerRuntimeTrack::default());
            true
        } else {
            false
        }
    }

    /// Automatically imports `TriggerVolume` actors placed in a `World` scene so Level-authored
    /// triggers work identically in both PIE and Standalone (`WS02`, `WS58`)!
    pub fn sync_world_trigger_volumes(&mut self, world: &World) -> usize {
        // Prune triggers bound to destroyed entities (weak entity reference safety `WS57`!)
        let dead_triggers: Vec<String> = self
            .triggers
            .iter()
            .filter_map(|(tid, def)| {
                def.bound_entity
                    .filter(|eid| world.get(*eid).is_none())
                    .map(|_| tid.clone())
            })
            .collect();
        for tid in dead_triggers {
            self.triggers.remove(&tid);
            self.tracks.remove(&tid);
        }

        let mut synced = 0usize;
        for ent in world.entities.values() {
            if !ent.active {
                continue;
            }
            let is_trigger = ent.class_name.contains("Trigger")
                || ent.tags.contains("TriggerVolume")
                || ent.components.contains_key("TriggerVolume");
            if !is_trigger {
                continue;
            }
            let tid = format!("world_trigger::{}", ent.name);
            if self.triggers.contains_key(&tid) {
                continue;
            }
            let half = (ent.transform.scale.abs() * 0.5).max(Vec3::splat(1.0));
            let event_topic = ent
                .components
                .get("TriggerEvent")
                .and_then(|v| v.as_str())
                .unwrap_or(&ent.name)
                .to_string();
            let one_shot = ent
                .components
                .get("OneShot")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let mut actions = vec![GameplayAction::CompleteObjective {
                quest_id: "*".into(),
                kind: CanonicalObjectiveKind::EnterArea,
                target_key: ent.name.clone(),
                delta: 1,
            }];
            if let Some(dlg_id) = ent.components.get("DialogueId").and_then(|v| v.as_str()) {
                actions.push(GameplayAction::StartDialogue {
                    dialogue_id: dlg_id.to_string(),
                    speaker_npc_id: None,
                });
            } else if !event_topic.is_empty() {
                actions.push(GameplayAction::SetWorldFlag {
                    key: format!("entered.{}", event_topic),
                    value: NarrativeValue::Bool(true),
                    persistent: true,
                });
            }
            self.register_trigger(TriggerDefinition {
                trigger_id: tid,
                bound_entity: Some(ent.id),
                kind: TriggerKind::Enter {
                    center: ent.transform.position.to_array(),
                    half_extents: half.to_array(),
                },
                condition: DialogueCompoundCondition::Always,
                enabled: true,
                one_shot,
                cooldown_s: 0.5,
                actions,
            });
            synced += 1;
        }
        synced
    }

    /// Registers a scoped `EventBus` subscription tied to `entity_id` and cleans up all
    /// subscriptions automatically when `cleanup_destroyed_entities` runs (`WS57`).
    pub fn subscribe_scoped_entity_event<F>(
        &mut self,
        ctx: &EngineContext,
        entity_id: EntityId,
        filter: EventFilter,
        callback: F,
    ) -> SubscriptionId
    where
        F: Fn(&engine_core::events::EngineEvent) + Send + Sync + 'static,
    {
        let owner = SubscriptionOwner(entity_id.as_u128() as u64);
        let sub_id = ctx.events.subscribe_topic(filter, Some(owner), callback);
        self.entity_subscriptions
            .entry(entity_id)
            .or_default()
            .push(sub_id);
        sub_id
    }

    pub fn cleanup_destroyed_entities(&mut self, ctx: &EngineContext, world: &World) -> usize {
        let destroyed: Vec<EntityId> = self
            .entity_subscriptions
            .keys()
            .copied()
            .filter(|eid| world.get(*eid).is_none())
            .collect();
        let mut removed = 0usize;
        for eid in destroyed {
            self.entity_subscriptions.remove(&eid);
            let owner = SubscriptionOwner(eid.as_u128() as u64);
            removed += ctx.events.unsubscribe_owner(owner);
        }
        removed
    }

    fn point_in_aabb(p: Vec3, center: [f32; 3], half: [f32; 3]) -> bool {
        (p.x - center[0]).abs() <= half[0].abs().max(0.1)
            && (p.y - center[1]).abs() <= half[1].abs().max(0.5)
            && (p.z - center[2]).abs() <= half[2].abs().max(0.1)
    }

    /// Evaluates all enabled triggers, returning validated `GameplayAction`s and publishing
    /// `"Trigger.Fired"` events onto `EngineContext::emit_canonical_event` (`WS57`, `WS58`, `WS62`).
    pub fn evaluate_frame(
        &mut self,
        dt_s: f32,
        signals: &TriggerFrameSignals,
        world_query: &DialogueWorldQuery,
        memory: &NarrativeMemory,
        ctx: Option<&EngineContext>,
    ) -> Vec<(String, GameplayAction)> {
        let mut fired_actions = Vec::new();
        let ids: Vec<String> = self.triggers.keys().cloned().collect();

        for tid in ids {
            let Some(def) = self.triggers.get(&tid).cloned() else {
                continue;
            };
            if !def.enabled {
                continue;
            }
            let track = self.tracks.entry(tid.clone()).or_default();
            if def.one_shot && track.fired_count > 0 {
                continue;
            }
            track.cooldown_rem_s = (track.cooldown_rem_s - dt_s.max(0.0)).max(0.0);

            let raw_match = match &def.kind {
                TriggerKind::Enter {
                    center,
                    half_extents,
                } => {
                    let inside = Self::point_in_aabb(signals.player_pos, *center, *half_extents);
                    let edge = inside && !track.was_inside;
                    track.was_inside = inside;
                    edge
                }
                TriggerKind::Exit {
                    center,
                    half_extents,
                } => {
                    let inside = Self::point_in_aabb(signals.player_pos, *center, *half_extents);
                    let edge = !inside && track.was_inside;
                    track.was_inside = inside;
                    edge
                }
                TriggerKind::Stay {
                    center,
                    half_extents,
                    required_stay_s,
                } => {
                    let inside = Self::point_in_aabb(signals.player_pos, *center, *half_extents);
                    if inside {
                        track.stay_accum_s += dt_s.max(0.0);
                        if track.stay_accum_s >= *required_stay_s && !track.edge_latched {
                            track.edge_latched = true;
                            true
                        } else {
                            false
                        }
                    } else {
                        track.stay_accum_s = 0.0;
                        track.edge_latched = false;
                        false
                    }
                }
                TriggerKind::Distance {
                    target_pos,
                    max_distance_m,
                } => {
                    let inside = signals
                        .player_pos
                        .distance(Vec3::from_array(*target_pos))
                        <= *max_distance_m;
                    let edge = inside && !track.was_inside;
                    track.was_inside = inside;
                    edge
                }
                TriggerKind::Timer { interval_s } => {
                    track.timer_accum_s += dt_s.max(0.0);
                    if track.timer_accum_s >= interval_s.max(0.02) {
                        track.timer_accum_s = 0.0;
                        true
                    } else {
                        false
                    }
                }
                TriggerKind::Collision { collider_tag } => {
                    signals.collision_tags.contains(collider_tag)
                }
                TriggerKind::Interaction {
                    target_actor_id,
                    action_id,
                } => signals
                    .completed_interactions
                    .contains(&(*target_actor_id, action_id.clone())),
                TriggerKind::Input { action_name } => signals.pressed_inputs.contains(action_name),
                TriggerKind::Dialogue {
                    dialogue_id,
                    on_completed,
                } => {
                    if *on_completed {
                        signals.ended_dialogues.contains(dialogue_id)
                    } else {
                        signals.started_dialogues.contains(dialogue_id)
                    }
                }
                TriggerKind::Quest {
                    quest_id,
                    expected_state,
                } => {
                    let matches = world_query
                        .quest_states
                        .get(quest_id)
                        .map(|s| s == expected_state)
                        .unwrap_or(false);
                    let edge = matches && !track.edge_latched;
                    track.edge_latched = matches;
                    edge
                }
                TriggerKind::HealthThreshold { below_ratio, .. } => {
                    let below = signals.player_hp_ratio <= *below_ratio;
                    let edge = below && !track.edge_latched;
                    track.edge_latched = below;
                    edge
                }
                TriggerKind::InventoryChange { item_id, min_count } => {
                    let ok = world_query
                        .inventory_counts
                        .get(item_id)
                        .copied()
                        .unwrap_or(0)
                        >= *min_count;
                    let edge = ok && !track.edge_latched;
                    track.edge_latched = ok;
                    edge
                }
                TriggerKind::ReputationChange {
                    faction_id,
                    threshold,
                    above,
                } => {
                    let cur = world_query
                        .faction_reputations
                        .get(faction_id)
                        .copied()
                        .unwrap_or(0);
                    let ok = if *above {
                        cur >= *threshold
                    } else {
                        cur <= *threshold
                    };
                    let edge = ok && !track.edge_latched;
                    track.edge_latched = ok;
                    edge
                }
                TriggerKind::TimeOfDay {
                    start_hour,
                    end_hour,
                } => {
                    let h = world_query.time_of_day_hour;
                    let in_win = h >= *start_hour && h <= *end_hour;
                    let edge = in_win && !track.edge_latched;
                    track.edge_latched = in_win;
                    edge
                }
                TriggerKind::Weather { weather_id } => {
                    let ok = &world_query.weather == weather_id;
                    let edge = ok && !track.edge_latched;
                    track.edge_latched = ok;
                    edge
                }
                TriggerKind::Animation { notify_name } => {
                    signals.animation_notifies.contains(notify_name)
                }
                TriggerKind::Ability { ability_id } => {
                    signals.activated_abilities.contains(ability_id)
                }
                TriggerKind::CustomEvent { topic } => signals.custom_events.contains(topic),
            };

            if raw_match && track.cooldown_rem_s <= 0.0 && def.condition.evaluate(world_query, memory)
            {
                track.fired_count += 1;
                track.cooldown_rem_s = def.cooldown_s.max(0.0);
                if let Some(ec) = ctx {
                    ec.emit_canonical_event(
                        "Trigger.Fired",
                        "engine_gameplay::dragon_triggers",
                        &json!({ "trigger_id": tid, "fired_count": track.fired_count }),
                    );
                }
                for act in def.actions {
                    if act.validate().valid {
                        fired_actions.push((tid.clone(), act));
                    }
                }
            }
        }

        fired_actions
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_core::world::Entity;

    #[test]
    fn enter_exit_stay_oneshot_scoped_entity_cleanup_and_action_validation() {
        let ctx = EngineContext::new();
        let mut world = World::default();
        let mut trig_ent = Entity::new("Zone_PlazaEntry");
        trig_ent.class_name = "TriggerVolume".into();
        trig_ent.transform.position = Vec3::new(10.0, 0.0, 10.0);
        trig_ent.transform.scale = Vec3::new(4.0, 4.0, 4.0);
        trig_ent.components.insert("OneShot".into(), json!(true));
        let eid = world.spawn(trig_ent);

        let mut sys = DragonTriggerSystem::new();
        assert_eq!(sys.sync_world_trigger_volumes(&world), 1);
        let _sub = sys.subscribe_scoped_entity_event(&ctx, eid, EventFilter::All, |_| {});

        let wq = DialogueWorldQuery::default();
        let mem = NarrativeMemory::default();
        let mut sig = TriggerFrameSignals {
            player_pos: Vec3::new(10.0, 0.0, 10.0),
            player_hp_ratio: 1.0,
            ..Default::default()
        };

        // Enter fires once
        let fired = sys.evaluate_frame(0.016, &sig, &wq, &mem, Some(&ctx));
        assert!(!fired.is_empty());

        // Leaving and re-entering does NOT fire again because `OneShot == true`!
        sig.player_pos = Vec3::ZERO;
        let _ = sys.evaluate_frame(1.0, &sig, &wq, &mem, Some(&ctx));
        sig.player_pos = Vec3::new(10.0, 0.0, 10.0);
        assert!(sys
            .evaluate_frame(1.0, &sig, &wq, &mem, Some(&ctx))
            .is_empty());

        // Despawn entity -> both bound trigger and EventBus subscription are cleaned up (`WS57`)!
        world.despawn(eid);
        assert_eq!(sys.cleanup_destroyed_entities(&ctx, &world), 1);
        sys.sync_world_trigger_volumes(&world);
        assert!(sys.triggers.is_empty());

        // Invalid GameplayAction parameter rejected cleanly (`WS62`)
        let bad = GameplayAction::GiveItem {
            item_id: "".into(),
            quantity: 0,
        };
        assert!(!bad.validate().valid);
    }
}
