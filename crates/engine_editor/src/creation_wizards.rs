//! Mandato 50 (`WS80`, `WS82`, `WS83`, `WS84`) — Dragon Editor Creation Wizards,
//! Universal Property Reflection Inspector, Complete Prefab Visual Overrides & PIE Live Hot-Reload Watcher.
//!
//! All tools in this module are 100% generic and data-driven:
//! - Wizards generate standard, human-readable JSON assets on disk (`Content/Data/npcs/*.npc.json`,
//!   `Content/Dialogues/*.dlg.json`, `Content/Quests/*.quest.json`, `Content/Data/interactables.json`,
//!   `Content/Data/abilities.json`, `Content/Data/items.json`, `Content/Data/triggers.json`,
//!   `Content/Blueprints/*.bp.json`, `Content/UI/*.ui.json`) that remain freely editable afterwards.
//! - `CreationWizardService` exposes the exact same creation & validation pipeline programmatically
//!   and interactively from the Dragon Editor Creation Studio modal.

use egui::{Color32, RichText, Rounding, Stroke};
use engine_core::prefab::{
    ConflictPolicy, NestedPrefabRef, Prefab, PrefabInstanceLink, PrefabLibrary,
};
use engine_core::reflection::{
    ReflectedComponentSchema, ReflectedParamType, ReflectedPropertyMeta, ReflectionRegistry,
};
use engine_core::world::{Entity, EntityId, World};
use engine_gameplay::action_combat::{AttackData, HitReaction, HitboxShape};
use engine_gameplay::dialogue_graph::{
    CompareOp, DialogueChoiceOption, DialogueCompoundCondition, DialogueGraph, DialogueNodeKind,
    DialoguePresentationTemplate, NarrativeValue,
};
use engine_gameplay::dragon_npc::{
    NpcBaseStats, NpcDefinition, NpcPerceptionSpec, NpcRole, NpcSpawnConfig,
};
use engine_gameplay::dragon_quest::{
    CanonicalObjectiveKind, QuestCategory, QuestGraphAsset, QuestGraphNodeKind,
    QuestObjectiveSpec, QuestRewardSpec,
};
use engine_gameplay::dragon_triggers::{GameplayAction, TriggerDefinition, TriggerKind};
use engine_gameplay::items_inventory::{ItemCapabilityFlags, ItemDefinition, ProjectItemCatalog};
use engine_gameplay::m50_unified_session::ProjectInteractableSpec;
use engine_scripting::{BlueprintGraph, BlueprintNodeKind};
use engine_ui::advanced_system::{
    BindingConverter, BindingTargetProperty, CanonicalUiEventType, GaugeConfig, GaugeLabelMode,
    GradientStop, PropertyBindingSpec, UiEventBindingAction, WidgetEventRule,
};
use engine_ui::binding::BindingMode;
use engine_ui::screen_templates::{
    build_action_hud_tree, build_inventory_tree, build_npc_dialogue_tree, build_quest_journal_tree,
    build_shop_tree, build_world_map_tree, UiScreenWizardParams,
};
use engine_ui::style::{StateStyleOverride, ThemeTokens};
use engine_ui::{Anchor, UiColor, UiRect, UiTree, Widget, WidgetKind};
use glam::Vec3;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CreationWizardTab {
    Npc,
    Dialogue,
    Quest,
    Interaction,
    PickupItem,
    Enemy,
    Ability,
    UiWindowAndWidgets,
    Hud,
    EventAndBlueprint,
}

impl CreationWizardTab {
    pub const ALL: [Self; 10] = [
        Self::Npc,
        Self::Dialogue,
        Self::Quest,
        Self::Interaction,
        Self::PickupItem,
        Self::Enemy,
        Self::Ability,
        Self::UiWindowAndWidgets,
        Self::Hud,
        Self::EventAndBlueprint,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Npc => "🧑 Create NPC",
            Self::Dialogue => "💬 Create Dialogue",
            Self::Quest => "📜 Create Quest",
            Self::Interaction => "🖐 Create Interaction",
            Self::PickupItem => "🎒 Create Pickup Item",
            Self::Enemy => "⚔ Create Enemy",
            Self::Ability => "⚡ Create Ability",
            Self::UiWindowAndWidgets => "🖼 Create UI / Custom HP",
            Self::Hud => "🎯 Create HUD",
            Self::EventAndBlueprint => "📘 Event & Blueprint",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiWizardPreset {
    CustomInteractiveWindowWithHpGauge,
    ModalWindow,
    CustomTrapezoidHpBarPrefab,
    InventoryScreen,
    DialogueScreen,
    QuestJournalScreen,
    MerchantShopScreen,
    WorldMapScreen,
}

impl UiWizardPreset {
    pub const ALL: [Self; 8] = [
        Self::CustomInteractiveWindowWithHpGauge,
        Self::ModalWindow,
        Self::CustomTrapezoidHpBarPrefab,
        Self::InventoryScreen,
        Self::DialogueScreen,
        Self::QuestJournalScreen,
        Self::MerchantShopScreen,
        Self::WorldMapScreen,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::CustomInteractiveWindowWithHpGauge => {
                "Interactive Window + Custom Trapezoid HP Gauge + Hover/Focus/Click/Leave Widget"
            }
            Self::ModalWindow => "Angular Modal Window",
            Self::CustomTrapezoidHpBarPrefab => "Custom Trapezoidal HP Bar + Delayed Damage Trail",
            Self::InventoryScreen => "Virtualized Inventory & Equipment Screen",
            Self::DialogueScreen => "NPC Branching Dialogue Screen",
            Self::QuestJournalScreen => "Quest Journal & Objective Tracker Screen",
            Self::MerchantShopScreen => "Merchant Buy/Sell Shop Screen",
            Self::WorldMapScreen => "Cartographic World Map Screen",
        }
    }
}

/// Interactive state for Dragon Editor's guided Creation Wizards (`WS80`).
#[derive(Debug, Clone)]
pub struct CreationWizardHubState {
    pub open: bool,
    pub active_tab: CreationWizardTab,
    pub template_search: String,
    pub last_status: Option<(String, bool)>,

    // NPC Wizard
    pub npc_id: String,
    pub npc_name: String,
    pub npc_faction: String,
    pub npc_role_idx: usize,
    pub npc_dialogue_id: String,
    pub npc_shop_id: String,
    pub npc_offset: [f32; 3],
    pub npc_spawn_in_scene: bool,

    // Dialogue Wizard
    pub dlg_id: String,
    pub dlg_title: String,
    pub dlg_speaker: String,
    pub dlg_choice_1: String,
    pub dlg_choice_2: String,
    pub dlg_choice_3: String,
    pub dlg_starts_quest_id: String,
    pub dlg_grants_item_id: String,
    pub dlg_required_flag: String,

    // Quest Wizard
    pub quest_id: String,
    pub quest_title: String,
    pub quest_branching: bool,
    pub quest_talk_npc_id: String,
    pub quest_collect_item_id: String,
    pub quest_alt_interact_id: String,
    pub quest_defeat_target_id: String,
    pub quest_defeat_count: u32,
    pub quest_reward_xp: u64,
    pub quest_reward_item_id: String,

    // Interaction Wizard
    pub inter_actor_id: u64,
    pub inter_name: String,
    pub inter_archetype_idx: usize,
    pub inter_required_key_id: String,
    pub inter_grant_item_id: String,
    pub inter_hold_ms: u32,
    pub inter_examine_text: String,
    pub inter_quest_id: String,
    pub inter_objective_id: String,
    pub inter_offset: [f32; 3],

    // Pickup Item Wizard
    pub item_id: String,
    pub item_name: String,
    pub item_category_idx: usize,
    pub item_weight_kg: f32,
    pub item_spawn_pickup: bool,
    pub item_offset: [f32; 3],

    // Enemy Wizard
    pub enemy_id: String,
    pub enemy_name: String,
    pub enemy_faction: String,
    pub enemy_is_boss: bool,
    pub enemy_level: u32,
    pub enemy_hp: f32,
    pub enemy_damage: f32,
    pub enemy_sight_m: f32,
    pub enemy_patrol_radius_m: f32,
    pub enemy_offset: [f32; 3],

    // Ability Wizard
    pub ability_id: String,
    pub ability_name: String,
    pub ability_damage: f32,
    pub ability_energy_cost: f32,
    pub ability_cooldown_s: f32,
    pub ability_range_m: f32,
    pub ability_aoe_shockwave: bool,

    // UI & HUD Wizards
    pub ui_asset_name: String,
    pub ui_preset: UiWizardPreset,
    pub ui_window_title: String,
    pub ui_button_event_name: String,
    pub hud_asset_name: String,
    pub hud_energy_segments: u32,

    // Custom Event & Visual Blueprint Wizard
    pub event_trigger_id: String,
    pub event_name: String,
    pub event_toast_text: String,
    pub event_quest_id: String,
    pub event_objective_id: String,
    pub bp_asset_name: String,

    // Inspector helper state
    pub selected_add_component_key: String,
    pub show_advanced_reflection: bool,
    pub prefab_variant_name: String,
    pub nested_prefab_to_add: String,
    pub nested_prefab_offset: [f32; 3],
    pub prefab_conflict_overwrite: bool,
}

impl Default for CreationWizardHubState {
    fn default() -> Self {
        Self {
            open: false,
            active_tab: CreationWizardTab::Npc,
            template_search: String::new(),
            last_status: None,
            npc_id: "npc.authored_mentor".into(),
            npc_name: "Mentor".into(),
            npc_faction: "FriendlyFaction".into(),
            npc_role_idx: 1,
            npc_dialogue_id: "dlg.authored_mentor".into(),
            npc_shop_id: String::new(),
            npc_offset: [3.5, 0.0, -4.0],
            npc_spawn_in_scene: true,
            dlg_id: "dlg.authored_mentor".into(),
            dlg_title: "Branching Mentor Conversation".into(),
            dlg_speaker: "Mentor".into(),
            dlg_choice_1: "Accetto la missione!".into(),
            dlg_choice_2: "Dimmi di piu sulla situazione nel quartiere.".into(),
            dlg_choice_3: "Non ancora, torno tra poco.".into(),
            dlg_starts_quest_id: "quest.authored_branching".into(),
            dlg_grants_item_id: String::new(),
            dlg_required_flag: String::new(),
            quest_id: "quest.authored_branching".into(),
            quest_title: "Operazione Quartiere".into(),
            quest_branching: true,
            quest_talk_npc_id: "npc.authored_mentor".into(),
            quest_collect_item_id: "item.authored_pass".into(),
            quest_alt_interact_id: "obj_alt_console".into(),
            quest_defeat_target_id: "enemy.authored_bruiser".into(),
            quest_defeat_count: 1,
            quest_reward_xp: 300,
            quest_reward_item_id: String::new(),
            inter_actor_id: 7100,
            inter_name: "Cancello Bloccato".into(),
            inter_archetype_idx: 0,
            inter_required_key_id: "item.authored_pass".into(),
            inter_grant_item_id: String::new(),
            inter_hold_ms: 650,
            inter_examine_text: "Serve il pass magnetico per aprire il cancello.".into(),
            inter_quest_id: "quest.authored_branching".into(),
            inter_objective_id: "obj_alt_console".into(),
            inter_offset: [5.0, 0.0, -6.0],
            item_id: "item.authored_pass".into(),
            item_name: "Pass Magnetico Backstage".into(),
            item_category_idx: 2,
            item_weight_kg: 0.2,
            item_spawn_pickup: true,
            item_offset: [2.0, 0.4, -3.0],
            enemy_id: "enemy.authored_bruiser".into(),
            enemy_name: "Guardia Ostile".into(),
            enemy_faction: "HostileFaction".into(),
            enemy_is_boss: false,
            enemy_level: 15,
            enemy_hp: 190.0,
            enemy_damage: 18.0,
            enemy_sight_m: 18.0,
            enemy_patrol_radius_m: 6.0,
            enemy_offset: [8.0, 0.0, -10.0],
            ability_id: "skill.authored_riff_blast".into(),
            ability_name: "Riff Blast".into(),
            ability_damage: 68.0,
            ability_energy_cost: 25.0,
            ability_cooldown_s: 3.0,
            ability_range_m: 4.5,
            ability_aoe_shockwave: true,
            ui_asset_name: "WBP_AuthoredChallengeWindow".into(),
            ui_preset: UiWizardPreset::CustomInteractiveWindowWithHpGauge,
            ui_window_title: "TACTICAL STATUS PANEL".into(),
            ui_button_event_name: "evt.authored_custom_pulse".into(),
            hud_asset_name: "WBP_CustomActionHUD".into(),
            hud_energy_segments: 5,
            event_trigger_id: "trg.authored_custom_pulse".into(),
            event_name: "evt.authored_custom_pulse".into(),
            event_toast_text: "Evento Personalizzato Attivato!".into(),
            event_quest_id: "quest.authored_branching".into(),
            event_objective_id: "obj_alt_console".into(),
            bp_asset_name: "BP_AuthoredChallengeLogic".into(),
            selected_add_component_key: "DragonNpc".into(),
            show_advanced_reflection: false,
            prefab_variant_name: "PF_Variant_01".into(),
            nested_prefab_to_add: "PF_UrbanStreetLamp".into(),
            nested_prefab_offset: [1.5, 0.0, 0.0],
            prefab_conflict_overwrite: false,
        }
    }
}

fn sanitize_slug(raw: &str, fallback: &str) -> String {
    let s: String = raw
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if s.is_empty() {
        fallback.to_string()
    } else {
        s
    }
}

fn file_stem_slug(raw: &str, fallback: &str) -> String {
    sanitize_slug(raw, fallback).replace('.', "_")
}

/// Pure data-driven asset generator backing all Dragon Editor Creation Wizards (`WS79`, `WS80`).
pub struct CreationWizardService;

impl CreationWizardService {
    pub fn create_npc_asset(
        project_dir: &Path,
        persistent_id: &str,
        display_name: &str,
        faction_id: &str,
        role: NpcRole,
        dialogue_id: Option<String>,
        shop_id: Option<String>,
        relative_offset: [f32; 3],
    ) -> Result<PathBuf, String> {
        let pid = sanitize_slug(persistent_id, "npc.new_npc");
        if display_name.trim().is_empty() {
            return Err("Display Name non puo essere vuoto.".into());
        }
        let dir = project_dir.join("Content/Data/npcs");
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let def = NpcDefinition {
            persistent_id: pid.clone(),
            display_name: display_name.trim().to_string(),
            description: format!("{} [relative_player_start]", display_name.trim()),
            faction_id: faction_id.trim().to_string(),
            role,
            dialogue_id: dialogue_id.filter(|s| !s.trim().is_empty()),
            shop_id: shop_id.filter(|s| !s.trim().is_empty()),
            spawn: NpcSpawnConfig {
                spawn_position: relative_offset,
                spawn_yaw_deg: 180.0,
                persistent: true,
                respawn_after_s: None,
                stream_distance_m: 220.0,
                district_id: "AuthoredDistrict".into(),
            },
            ..NpcDefinition::default()
        };
        let path = dir.join(format!("{}.npc.json", file_stem_slug(&pid, "npc_new")));
        let json = serde_json::to_string_pretty(&def).map_err(|e| e.to_string())?;
        std::fs::write(&path, json).map_err(|e| e.to_string())?;
        Ok(path)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn create_enemy_asset(
        project_dir: &Path,
        persistent_id: &str,
        display_name: &str,
        faction_id: &str,
        is_boss: bool,
        level: u32,
        max_hp: f32,
        base_damage: f32,
        sight_range_m: f32,
        patrol_radius_m: f32,
        relative_offset: [f32; 3],
    ) -> Result<PathBuf, String> {
        let pid = sanitize_slug(persistent_id, "enemy.new_hostile");
        let dir = project_dir.join("Content/Data/npcs");
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let r = patrol_radius_m.max(1.5);
        let [ox, oy, oz] = relative_offset;
        let patrol = vec![
            [ox, oy, oz],
            [ox + r, oy, oz],
            [ox + r, oy, oz - r],
            [ox, oy, oz - r],
        ];
        let def = NpcDefinition {
            persistent_id: pid.clone(),
            display_name: display_name.trim().to_string(),
            description: format!("{} [relative_player_start]", display_name.trim()),
            faction_id: faction_id.trim().to_string(),
            role: if is_boss { NpcRole::Boss } else { NpcRole::Hostile },
            stats: NpcBaseStats {
                level: level.max(1),
                max_hp: max_hp.max(10.0),
                max_stamina: 120.0,
                walk_speed_m_s: 2.5,
                run_speed_m_s: 5.0,
                base_damage: base_damage.max(1.0),
                defense: if is_boss { 14.0 } else { 5.0 },
                attack_range_m: 2.3,
                attack_cooldown_s: 1.25,
            },
            perception: NpcPerceptionSpec {
                vision_range_m: sight_range_m.max(4.0),
                vision_fov_deg: 115.0,
                hearing_range_m: (sight_range_m * 0.75).max(5.0),
                proximity_sense_m: 3.5,
                ..NpcPerceptionSpec::default()
            },
            patrol_route: patrol,
            patrol_loop: true,
            spawn: NpcSpawnConfig {
                spawn_position: relative_offset,
                spawn_yaw_deg: 0.0,
                persistent: true,
                respawn_after_s: None,
                stream_distance_m: 220.0,
                district_id: "AuthoredDistrict".into(),
            },
            ..NpcDefinition::default()
        };
        let path = dir.join(format!("{}.npc.json", file_stem_slug(&pid, "enemy_new")));
        let json = serde_json::to_string_pretty(&def).map_err(|e| e.to_string())?;
        std::fs::write(&path, json).map_err(|e| e.to_string())?;
        Ok(path)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn create_branching_dialogue_asset(
        project_dir: &Path,
        dialogue_id: &str,
        _title: &str,
        speaker: &str,
        choice_accept_text: &str,
        choice_lore_text: &str,
        choice_decline_text: &str,
        starts_quest_id: Option<&str>,
        grants_item_id: Option<&str>,
        optional_flag_gate: Option<&str>,
    ) -> Result<PathBuf, String> {
        let did = sanitize_slug(dialogue_id, "dlg.new_dialogue");
        let dir = project_dir.join("Content/Dialogues");
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;

        let mut g = DialogueGraph::new(&did);
        g.template = DialoguePresentationTemplate::Anime;
        g.start_node = 1;
        g.start_next = Some(2);
        g.add_node_at(1, DialogueNodeKind::Start, [60.0, 160.0]);
        g.add_node_at(
            2,
            DialogueNodeKind::Line {
                speaker: speaker.trim().to_string(),
                speaker_title: String::new(),
                portrait_id: String::new(),
                player_portrait_id: String::new(),
                text: format!(
                    "{}: ascolta, abbiamo bisogno di intervenire subito nel quartiere.",
                    speaker.trim()
                ),
                loc_key: format!("{did}.opening"),
                emotion: "focused".into(),
                audio_id: None,
                duration_sec: 4.0,
                auto_advance: false,
                world_space_bubble: false,
                next: Some(3),
            },
            [280.0, 160.0],
        );

        let mut lore_cond = DialogueCompoundCondition::Always;
        if let Some(flag) = optional_flag_gate.filter(|s| !s.trim().is_empty()) {
            g.declared_variables
                .insert(flag.trim().to_string(), NarrativeValue::Bool(false));
            lore_cond = DialogueCompoundCondition::NarrativeFlag {
                flag: flag.trim().to_string(),
                op: CompareOp::Equals,
                expected: NarrativeValue::Bool(true),
            };
        }

        let has_item = grants_item_id.filter(|s| !s.trim().is_empty()).is_some();
        let has_quest = starts_quest_id.filter(|s| !s.trim().is_empty()).is_some();
        let accept_target = if has_item {
            4
        } else if has_quest {
            5
        } else {
            6
        };

        g.add_node_at(
            3,
            DialogueNodeKind::PlayerChoice {
                prompt: "Scegli come rispondere:".into(),
                timeout_sec: None,
                timeout_default_index: Some(0),
                choices: vec![
                    DialogueChoiceOption {
                        id: "accept".into(),
                        text: choice_accept_text.trim().to_string(),
                        loc_key: format!("{did}.accept"),
                        target_node: accept_target,
                        condition_var: None,
                        condition_expected: None,
                        compound_condition: DialogueCompoundCondition::Always,
                        once_only: false,
                        hide_when_unavailable: false,
                        disabled_reason: None,
                        tooltip: Some("Avvia la missione".into()),
                    },
                    DialogueChoiceOption {
                        id: "lore".into(),
                        text: choice_lore_text.trim().to_string(),
                        loc_key: format!("{did}.lore"),
                        target_node: 7,
                        condition_var: None,
                        condition_expected: None,
                        compound_condition: lore_cond,
                        once_only: false,
                        hide_when_unavailable: false,
                        disabled_reason: Some("Richiede informazioni aggiuntive.".into()),
                        tooltip: Some("Chiedi dettagli".into()),
                    },
                    DialogueChoiceOption {
                        id: "decline".into(),
                        text: choice_decline_text.trim().to_string(),
                        loc_key: format!("{did}.decline"),
                        target_node: 8,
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
            [540.0, 160.0],
        );

        let after_item = if has_quest { 5 } else { 6 };
        if let Some(iid) = grants_item_id.filter(|s| !s.trim().is_empty()) {
            g.add_node_at(
                4,
                DialogueNodeKind::GiveItem {
                    item_id: iid.trim().to_string(),
                    quantity: 1,
                    take_from_player: false,
                    next: Some(after_item),
                },
                [780.0, 60.0],
            );
        }
        if let Some(qid) = starts_quest_id.filter(|s| !s.trim().is_empty()) {
            g.add_node_at(
                5,
                DialogueNodeKind::StartQuest {
                    quest_id: qid.trim().to_string(),
                    next: Some(6),
                },
                [980.0, 60.0],
            );
        }
        g.add_node_at(
            6,
            DialogueNodeKind::Line {
                speaker: speaker.trim().to_string(),
                speaker_title: String::new(),
                portrait_id: String::new(),
                player_portrait_id: String::new(),
                text: "Perfetto! Conto su di te.".into(),
                loc_key: format!("{did}.accepted"),
                emotion: "confident".into(),
                audio_id: None,
                duration_sec: 3.0,
                auto_advance: false,
                world_space_bubble: false,
                next: Some(9),
            },
            [1180.0, 60.0],
        );
        g.add_node_at(
            7,
            DialogueNodeKind::Line {
                speaker: speaker.trim().to_string(),
                speaker_title: String::new(),
                portrait_id: String::new(),
                player_portrait_id: String::new(),
                text: "Hanno occupato i punti chiave della piazza e bloccato l'accesso secondario."
                    .into(),
                loc_key: format!("{did}.lore_reply"),
                emotion: "serious".into(),
                audio_id: None,
                duration_sec: 4.0,
                auto_advance: false,
                world_space_bubble: false,
                next: Some(3),
            },
            [780.0, 200.0],
        );
        g.add_node_at(
            8,
            DialogueNodeKind::Line {
                speaker: speaker.trim().to_string(),
                speaker_title: String::new(),
                portrait_id: String::new(),
                player_portrait_id: String::new(),
                text: "Va bene, preparati pure e torna quando sei pronto.".into(),
                loc_key: format!("{did}.declined"),
                emotion: "neutral".into(),
                audio_id: None,
                duration_sec: 3.0,
                auto_advance: false,
                world_space_bubble: false,
                next: Some(9),
            },
            [780.0, 320.0],
        );
        g.add_node_at(9, DialogueNodeKind::End, [1380.0, 160.0]);

        let report = g.validate();
        if !report.unreachable_nodes.is_empty() || !report.missing_targets.is_empty() {
            return Err(format!("DialogueGraph validation failed: {:?}", report));
        }

        let path = dir.join(format!("{}.dlg.json", file_stem_slug(&did, "dlg_new")));
        let json = serde_json::to_string_pretty(&g).map_err(|e| e.to_string())?;
        std::fs::write(&path, json).map_err(|e| e.to_string())?;
        Ok(path)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn create_quest_asset(
        project_dir: &Path,
        quest_id: &str,
        title: &str,
        branching_race: bool,
        collect_item_id: &str,
        alt_interact_objective_id: &str,
        defeat_target_id: &str,
        defeat_count: u32,
        reward_xp: u64,
        reward_item_id: Option<&str>,
    ) -> Result<PathBuf, String> {
        let qid = sanitize_slug(quest_id, "quest.new_quest");
        let dir = project_dir.join("Content/Quests");
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;

        let mut q = QuestGraphAsset::new(&qid, title.trim());
        q.category = QuestCategory::SideQuest;
        q.summary = format!("Missione creata con Dragon Quest Wizard: {}", title.trim());
        q.start_node = 1;

        if branching_race {
            q.add_node(1, QuestGraphNodeKind::Start { next: Some(2) }, [60.0, 160.0]);
            q.add_node(
                2,
                QuestGraphNodeKind::Race {
                    candidates: vec![
                        ("collect_branch".into(), 3),
                        ("alt_interact_branch".into(), 4),
                    ],
                    converge_next: Some(5),
                },
                [240.0, 160.0],
            );
            q.add_node(
                3,
                QuestGraphNodeKind::Objective {
                    objective: QuestObjectiveSpec {
                        objective_id: "collect_primary".into(),
                        kind: CanonicalObjectiveKind::CollectItem,
                        target_key: collect_item_id.trim().to_string(),
                        description: format!("Recupera l'oggetto '{}'", collect_item_id.trim()),
                        required_count: 1,
                        current_count: 0,
                        optional: false,
                        hidden: false,
                        assigned_npc_id: None,
                        marker_pos: None,
                        marker_radius_m: 6.0,
                        timeout_s: None,
                        elapsed_s: 0.0,
                        extra_condition: DialogueCompoundCondition::Always,
                    },
                    next: None,
                },
                [480.0, 70.0],
            );
            q.add_node(
                4,
                QuestGraphNodeKind::Objective {
                    objective: QuestObjectiveSpec {
                        objective_id: alt_interact_objective_id.trim().to_string(),
                        kind: CanonicalObjectiveKind::Interact,
                        target_key: alt_interact_objective_id.trim().to_string(),
                        description: "Percorso alternativo: sblocca l'accesso secondario".into(),
                        required_count: 1,
                        current_count: 0,
                        optional: false,
                        hidden: false,
                        assigned_npc_id: None,
                        marker_pos: None,
                        marker_radius_m: 6.0,
                        timeout_s: None,
                        elapsed_s: 0.0,
                        extra_condition: DialogueCompoundCondition::Always,
                    },
                    next: None,
                },
                [480.0, 250.0],
            );
        } else {
            q.add_node(1, QuestGraphNodeKind::Start { next: Some(5) }, [60.0, 160.0]);
        }

        q.add_node(
            5,
            QuestGraphNodeKind::Objective {
                objective: QuestObjectiveSpec {
                    objective_id: "defeat_targets".into(),
                    kind: CanonicalObjectiveKind::DefeatEnemy,
                    target_key: defeat_target_id.trim().to_string(),
                    description: format!("Sconfiggi bersaglio ({})", defeat_target_id.trim()),
                    required_count: defeat_count.max(1),
                    current_count: 0,
                    optional: false,
                    hidden: false,
                    assigned_npc_id: None,
                    marker_pos: None,
                    marker_radius_m: 10.0,
                    timeout_s: None,
                    elapsed_s: 0.0,
                    extra_condition: DialogueCompoundCondition::Always,
                },
                next: Some(6),
            },
            [760.0, 160.0],
        );

        let mut rewards = vec![QuestRewardSpec::Experience(reward_xp.max(10))];
        if let Some(ri) = reward_item_id.filter(|s| !s.trim().is_empty()) {
            rewards.push(QuestRewardSpec::Item {
                item_id: ri.trim().to_string(),
                quantity: 1,
            });
        }
        q.add_node(
            6,
            QuestGraphNodeKind::Reward {
                transaction_id: format!("{qid}::reward_tx"),
                rewards,
                next: Some(7),
            },
            [1020.0, 160.0],
        );
        q.add_node(7, QuestGraphNodeKind::Success, [1260.0, 160.0]);

        let report = q.validate();
        if !report.is_valid() {
            return Err(format!("QuestGraph validation failed: {:?}", report));
        }

        let path = dir.join(format!("{}.quest.json", file_stem_slug(&qid, "quest_new")));
        let json = serde_json::to_string_pretty(&q).map_err(|e| e.to_string())?;
        std::fs::write(&path, json).map_err(|e| e.to_string())?;
        Ok(path)
    }

    pub fn upsert_pickup_item(
        project_dir: &Path,
        item_id: &str,
        display_name: &str,
        category_name: &str,
        weight_kg: f32,
        spawn_pickup_interactable: bool,
        relative_offset: [f32; 3],
    ) -> Result<PathBuf, String> {
        let iid = sanitize_slug(item_id, "item.new_pickup");
        let data_dir = project_dir.join("Content/Data");
        std::fs::create_dir_all(&data_dir).map_err(|e| e.to_string())?;
        let items_path = data_dir.join("items.json");

        let mut catalog: ProjectItemCatalog = std::fs::read_to_string(&items_path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_else(|| ProjectItemCatalog {
                schema_version: 1,
                equipment_slots: ProjectItemCatalog::default_slots(),
                items: Vec::new(),
                world_placements: Vec::new(),
            });

        catalog.items.retain(|i| i.id != iid);
        let mut def = ItemDefinition::simple(&iid, display_name.trim(), weight_kg.max(0.01), 1);
        def.category = category_name.trim().to_string();
        def.capabilities = ItemCapabilityFlags {
            usable: category_name.eq_ignore_ascii_case("Consumable"),
            equippable: matches!(category_name, "Weapon" | "Armor" | "Accessory"),
            carriable: true,
            interactable: true,
            destructible: false,
        };
        catalog.items.push(def);

        let json = serde_json::to_string_pretty(&catalog).map_err(|e| e.to_string())?;
        std::fs::write(&items_path, json).map_err(|e| e.to_string())?;

        if spawn_pickup_interactable {
            let actor_id = 7800 + (catalog.items.len() as u64);
            let _ = Self::upsert_interactable(
                project_dir,
                ProjectInteractableSpec {
                    actor_id,
                    entity_name: format!("Pickup_{}", file_stem_slug(&iid, "item")),
                    display_name: display_name.trim().to_string(),
                    archetype: "Pickup".into(),
                    position: relative_offset,
                    relative_to_player_start: true,
                    item_id: Some(iid),
                    quantity: 1,
                    required_key_id: None,
                    examine_text: format!("Raccogli {}", display_name.trim()),
                    dialogue_id: None,
                    shop_id: None,
                    quest_id: None,
                    objective_id: None,
                    hold_ms: None,
                    mesh_primitive: Some("cube".into()),
                    material_name: Some("gold".into()),
                    scale: [0.35, 0.25, 0.35],
                },
            )?;
        }
        Ok(items_path)
    }

    pub fn upsert_interactable(
        project_dir: &Path,
        spec: ProjectInteractableSpec,
    ) -> Result<PathBuf, String> {
        let data_dir = project_dir.join("Content/Data");
        std::fs::create_dir_all(&data_dir).map_err(|e| e.to_string())?;
        let path = data_dir.join("interactables.json");
        let mut list: Vec<ProjectInteractableSpec> = std::fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        list.retain(|x| x.actor_id != spec.actor_id && x.entity_name != spec.entity_name);
        list.push(spec);
        let json = serde_json::to_string_pretty(&list).map_err(|e| e.to_string())?;
        std::fs::write(&path, json).map_err(|e| e.to_string())?;
        Ok(path)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn upsert_ability(
        project_dir: &Path,
        ability_id: &str,
        display_name: &str,
        base_damage: f32,
        energy_cost: f32,
        cooldown_s: f32,
        range_m: f32,
        radial_shockwave: bool,
    ) -> Result<PathBuf, String> {
        let aid = sanitize_slug(ability_id, "skill.new_ability");
        let data_dir = project_dir.join("Content/Data");
        std::fs::create_dir_all(&data_dir).map_err(|e| e.to_string())?;
        let path = data_dir.join("abilities.json");
        let mut list: Vec<AttackData> = std::fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        list.retain(|a| a.attack_id != aid);
        let mm = (range_m.max(1.0) * 1000.0) as i32;
        list.push(AttackData {
            attack_id: aid.clone(),
            display_name: display_name.trim().to_string(),
            animation_tag: "anim.combat.special_strike".into(),
            startup_s: 0.12,
            active_s: 0.24,
            recovery_s: 0.24,
            base_damage: base_damage.max(1.0),
            stamina_cost: 12.0,
            energy_cost: energy_cost.max(0.0),
            cooldown_s: cooldown_s.max(0.1),
            hitbox: if radial_shockwave {
                HitboxShape::RadialShockwave { max_radius_mm: mm }
            } else {
                HitboxShape::ArcSweep {
                    range_mm: mm,
                    half_angle_deg: 95,
                }
            },
            max_targets: if radial_shockwave { 10 } else { 4 },
            knockback_impulse: 11.0,
            launch_up_impulse: 3.5,
            reaction: HitReaction::Knockback,
            hitstop_s: 0.08,
            camera_shake: 0.55,
            vfx_tag: Some("vfx.special.burst".into()),
            audio_tag: Some(aid),
            next_combo_ids: Vec::new(),
            cinematic_fov_deg: Some(58.0),
            cinematic_time_scale: Some(0.65),
        });
        let json = serde_json::to_string_pretty(&list).map_err(|e| e.to_string())?;
        std::fs::write(&path, json).map_err(|e| e.to_string())?;
        Ok(path)
    }

    pub fn create_ui_screen_asset(
        project_dir: &Path,
        asset_name: &str,
        preset: UiWizardPreset,
        window_title: &str,
        custom_event_name: &str,
    ) -> Result<PathBuf, String> {
        let stem = file_stem_slug(asset_name, "WBP_CustomScreen");
        let ui_dir = project_dir.join("Content/UI");
        std::fs::create_dir_all(&ui_dir).map_err(|e| e.to_string())?;

        let theme = ThemeTokens::metal_anime();
        let params = UiScreenWizardParams {
            title: window_title.trim().to_string(),
            subtitle: "Authored via Dragon UI Wizard".into(),
            theme: theme.clone(),
            ..UiScreenWizardParams::default()
        };

        let bind_one = |target: BindingTargetProperty, path: &str| PropertyBindingSpec {
            target,
            path: path.to_string(),
            mode: BindingMode::OneWay,
            converter: BindingConverter::Identity,
            fallback_text: None,
            fallback_float: None,
        };

        let tree = match preset {
            UiWizardPreset::InventoryScreen => build_inventory_tree(&params),
            UiWizardPreset::DialogueScreen => build_npc_dialogue_tree(&params),
            UiWizardPreset::QuestJournalScreen => build_quest_journal_tree(&params),
            UiWizardPreset::MerchantShopScreen => build_shop_tree(&params),
            UiWizardPreset::WorldMapScreen => build_world_map_tree(&params),
            UiWizardPreset::ModalWindow => {
                let mut t = UiTree::new();
                let win = Widget::new(
                    format!("{stem}_RootModal"),
                    WidgetKind::Modal {
                        title: window_title.trim().to_string(),
                        backdrop_opacity: 0.72,
                    },
                    UiRect {
                        x: 0.0,
                        y: 0.0,
                        width: 560.0,
                        height: 360.0,
                    },
                )
                .with_anchor(Anchor::Center);
                t.add_root(win);
                t
            }
            UiWizardPreset::CustomTrapezoidHpBarPrefab => {
                let mut t = UiTree::new();
                let cfg = GaugeConfig {
                    value: 150.0,
                    min: 0.0,
                    max: 180.0,
                    skew_x: -16.0,
                    chamfer: [6.0, 2.0, 8.0, 2.0],
                    fill_color: theme.primary,
                    fill_gradient: vec![
                        GradientStop::new(0.0, UiColor::rgba(0.62, 0.05, 0.16, 1.0)),
                        GradientStop::new(1.0, theme.primary),
                    ],
                    trail_value: Some(172.0),
                    trail_color: theme.warning,
                    critical_threshold: 0.25,
                    critical_pulse_hz: 3.5,
                    label_mode: GaugeLabelMode::Fraction,
                    ..GaugeConfig::default()
                };
                let mut gauge = Widget::new(
                    format!("{stem}_TrapezoidHP"),
                    WidgetKind::GaugeBar { config: cfg },
                    UiRect {
                        x: 40.0,
                        y: 40.0,
                        width: 380.0,
                        height: 28.0,
                    },
                )
                .with_property_binding(bind_one(BindingTargetProperty::Value, "Player.Health"))
                .with_property_binding(bind_one(
                    BindingTargetProperty::MaxValue,
                    "Player.MaxHealth",
                ))
                .with_property_binding(bind_one(
                    BindingTargetProperty::TrailValue,
                    "Player.HealthTrail",
                ));
                gauge.style.skew_x = -16.0;
                gauge.style.chamfer = [6.0, 2.0, 8.0, 2.0];
                gauge.style.background = theme.background;
                gauge.style.border_color = theme.border;
                gauge.style.border_width = 2.0;
                t.add_root(gauge);
                t
            }
            UiWizardPreset::CustomInteractiveWindowWithHpGauge => {
                let mut t = UiTree::new();
                t.theme_name = Some(theme.name.clone());
                let mut win = Widget::new(
                    format!("{stem}_Window"),
                    WidgetKind::Window {
                        title: window_title.trim().to_string(),
                        draggable: true,
                        closable: true,
                    },
                    UiRect {
                        x: 0.0,
                        y: 0.0,
                        width: 580.0,
                        height: 340.0,
                    },
                )
                .with_anchor(Anchor::Center);
                win.style.background = theme.background;
                win.style.border_color = theme.accent;
                win.style.border_width = 2.0;
                win.style.chamfer = [14.0, 4.0, 14.0, 4.0];
                win.style.skew_x = -4.0;
                let win_id = t.add_root(win);

                // Custom non-rectangular Trapezoidal/Chamfered HP bar inside the authored window (`WS79 #8`)
                let hp_cfg = GaugeConfig {
                    value: 160.0,
                    min: 0.0,
                    max: 180.0,
                    skew_x: -18.0,
                    chamfer: [8.0, 2.0, 10.0, 2.0],
                    fill_color: theme.primary,
                    fill_gradient: vec![
                        GradientStop::new(0.0, UiColor::rgba(0.65, 0.06, 0.16, 1.0)),
                        GradientStop::new(0.55, theme.primary),
                        GradientStop::new(1.0, UiColor::rgba(1.0, 0.35, 0.44, 1.0)),
                    ],
                    trail_value: Some(176.0),
                    trail_color: theme.warning,
                    critical_threshold: 0.25,
                    critical_pulse_hz: 3.5,
                    label_mode: GaugeLabelMode::Fraction,
                    ..GaugeConfig::default()
                };
                let mut hp_bar = Widget::new(
                    "Authored_CustomTrapezoidHPBar",
                    WidgetKind::GaugeBar { config: hp_cfg },
                    UiRect {
                        x: 34.0,
                        y: 68.0,
                        width: 480.0,
                        height: 30.0,
                    },
                )
                .with_property_binding(bind_one(BindingTargetProperty::Value, "Player.Health"))
                .with_property_binding(bind_one(
                    BindingTargetProperty::MaxValue,
                    "Player.MaxHealth",
                ))
                .with_property_binding(bind_one(
                    BindingTargetProperty::TrailValue,
                    "Player.HealthTrail",
                ));
                hp_bar.style.skew_x = -18.0;
                hp_bar.style.chamfer = [8.0, 2.0, 10.0, 2.0];
                hp_bar.style.background = theme.surface;
                hp_bar.style.border_color = theme.border;
                hp_bar.style.border_width = 2.0;
                t.add_child(win_id, hp_bar);

                // Interactive widget with explicit Hover, Focus, Click, and Leave rules + Custom Event (`WS79 #10, #11`)
                let ev_topic = custom_event_name.trim().to_string();
                let mut action_btn = Widget::new(
                    "Authored_InteractivePulseButton",
                    WidgetKind::Button {
                        label: "ACTIVATE TACTICAL OVERDRIVE".into(),
                        on_click_hook: ev_topic.clone(),
                    },
                    UiRect {
                        x: 34.0,
                        y: 138.0,
                        width: 320.0,
                        height: 46.0,
                    },
                );
                action_btn.focusable = true;
                action_btn.style.chamfer = [12.0, 3.0, 12.0, 3.0];
                action_btn.style.skew_x = -8.0;
                action_btn.style.background = theme.surface;
                action_btn.style.border_color = theme.accent;
                action_btn.style.border_width = 1.8;
                action_btn.style.state_overrides.insert(
                    "Hovered".into(),
                    StateStyleOverride {
                        background: Some(theme.secondary),
                        border_color: Some(theme.accent),
                        scale: Some([1.03, 1.03]),
                        border_width: Some(2.4),
                        ..Default::default()
                    },
                );
                action_btn.style.state_overrides.insert(
                    "Focused".into(),
                    StateStyleOverride {
                        border_color: Some(theme.warning),
                        border_width: Some(2.6),
                        ..Default::default()
                    },
                );
                action_btn.style.state_overrides.insert(
                    "Pressed".into(),
                    StateStyleOverride {
                        background: Some(theme.primary),
                        border_color: Some(theme.text_primary),
                        scale: Some([0.97, 0.97]),
                        ..Default::default()
                    },
                );
                action_btn.event_rules = vec![
                    WidgetEventRule {
                        event_type: CanonicalUiEventType::OnHoverStart,
                        capture_phase: false,
                        actions: vec![UiEventBindingAction::PlayAudioCue {
                            cue_id: "ui.hover".into(),
                        }],
                    },
                    WidgetEventRule {
                        event_type: CanonicalUiEventType::OnFocus,
                        capture_phase: false,
                        actions: vec![UiEventBindingAction::PlayUiAnimation {
                            clip_name: "FocusPulse".into(),
                        }],
                    },
                    WidgetEventRule {
                        event_type: CanonicalUiEventType::OnClick,
                        capture_phase: false,
                        actions: vec![UiEventBindingAction::EmitCustomEvent {
                            topic: ev_topic,
                            payload: json!({"source": "DragonUI"}),
                        }],
                    },
                    WidgetEventRule {
                        event_type: CanonicalUiEventType::OnPointerLeave,
                        capture_phase: false,
                        actions: vec![UiEventBindingAction::PlayUiAnimation {
                            clip_name: "ReturnNormal".into(),
                        }],
                    },
                ];
                t.add_child(win_id, action_btn);
                t
            }
        };

        let path = ui_dir.join(format!("{stem}.ui.json"));
        let json = serde_json::to_string_pretty(&tree).map_err(|e| e.to_string())?;
        std::fs::write(&path, json).map_err(|e| e.to_string())?;
        Ok(path)
    }

    pub fn create_hud_asset(
        project_dir: &Path,
        asset_name: &str,
        title: &str,
        energy_segments: u32,
    ) -> Result<PathBuf, String> {
        let stem = file_stem_slug(asset_name, "WBP_CustomHUD");
        let ui_dir = project_dir.join("Content/UI");
        std::fs::create_dir_all(&ui_dir).map_err(|e| e.to_string())?;
        let params = UiScreenWizardParams {
            title: title.trim().to_string(),
            energy_segments: energy_segments.clamp(1, 12),
            theme: ThemeTokens::metal_anime(),
            ..UiScreenWizardParams::default()
        };
        let tree = build_action_hud_tree(&params);
        let path = ui_dir.join(format!("{stem}.ui.json"));
        let json = serde_json::to_string_pretty(&tree).map_err(|e| e.to_string())?;
        std::fs::write(&path, json).map_err(|e| e.to_string())?;
        Ok(path)
    }

    pub fn upsert_custom_event_trigger(
        project_dir: &Path,
        trigger_id: &str,
        event_name: &str,
        toast_message: &str,
        quest_id: Option<&str>,
        objective_id: Option<&str>,
    ) -> Result<PathBuf, String> {
        let tid = sanitize_slug(trigger_id, "trg.custom_event");
        let data_dir = project_dir.join("Content/Data");
        std::fs::create_dir_all(&data_dir).map_err(|e| e.to_string())?;
        let path = data_dir.join("triggers.json");
        let mut list: Vec<TriggerDefinition> = std::fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        list.retain(|t| t.trigger_id != tid);

        let mut actions = vec![GameplayAction::ShowNotification {
            category: "CustomEvent".into(),
            title: event_name.trim().to_string(),
            body: toast_message.trim().to_string(),
            priority: 2,
        }];
        if let (Some(q), Some(o)) = (
            quest_id.filter(|s| !s.trim().is_empty()),
            objective_id.filter(|s| !s.trim().is_empty()),
        ) {
            actions.push(GameplayAction::CompleteObjective {
                quest_id: q.trim().to_string(),
                kind: CanonicalObjectiveKind::Interact,
                target_key: o.trim().to_string(),
                delta: 1,
            });
        }

        let td = TriggerDefinition {
            trigger_id: tid,
            bound_entity: None,
            kind: TriggerKind::CustomEvent {
                topic: event_name.trim().to_string(),
            },
            condition: DialogueCompoundCondition::Always,
            enabled: true,
            one_shot: false,
            cooldown_s: 0.2,
            actions,
        };
        list.push(td);

        let json = serde_json::to_string_pretty(&list).map_err(|e| e.to_string())?;
        std::fs::write(&path, json).map_err(|e| e.to_string())?;
        Ok(path)
    }

    pub fn create_visual_blueprint_behavior(
        project_dir: &Path,
        bp_name: &str,
        custom_event_name: &str,
        linked_quest_id: &str,
        linked_ability_id: &str,
    ) -> Result<(PathBuf, BlueprintGraph), String> {
        let stem = file_stem_slug(bp_name, "BP_CustomBehavior");
        let bp_dir = project_dir.join("Content/Blueprints");
        std::fs::create_dir_all(&bp_dir).map_err(|e| e.to_string())?;

        let mut g = BlueprintGraph::new(&stem);
        g.parent_class = "Actor".into();
        let n_evt = g.add_node(
            "Event BeginPlay",
            [60.0, 100.0],
            BlueprintNodeKind::EventBeginPlay,
        );
        let n_ui = g.add_node(
            "M50.UI.BindViewModel",
            [320.0, 100.0],
            BlueprintNodeKind::FireHook {
                hook_name: "Blueprint.DragonUI.OpenScreen".into(),
                payload: json!({ "screen_id": "HUD" }),
            },
        );
        let n_quest = g.add_node(
            "M50.Quest.StartQuest",
            [600.0, 100.0],
            BlueprintNodeKind::FireHook {
                hook_name: "Blueprint.DragonQuest.StartQuest".into(),
                payload: json!({ "quest_id": linked_quest_id.trim() }),
            },
        );
        let n_evt_emit = g.add_node(
            "M50.Events.EmitCanonicalEvent",
            [880.0, 100.0],
            BlueprintNodeKind::FireHook {
                hook_name: custom_event_name.trim().to_string(),
                payload: json!({
                    "event_name": custom_event_name.trim(),
                    "ability_id": linked_ability_id.trim()
                }),
            },
        );
        g.connect(n_evt, "exec_out", n_ui, "exec_in");
        g.connect(n_ui, "exec_out", n_quest, "exec_in");
        g.connect(n_quest, "exec_out", n_evt_emit, "exec_in");
        g.compile();

        let path = bp_dir.join(format!("{stem}.bp.json"));
        let json = serde_json::to_string_pretty(&g).map_err(|e| e.to_string())?;
        std::fs::write(&path, json).map_err(|e| e.to_string())?;
        Ok((path, g))
    }
}

/// Renders the Dragon Editor Creation Wizards modal (`WS80`).
pub fn draw_creation_wizards_modal(
    ui_ctx: &egui::Context,
    state: &mut CreationWizardHubState,
    project_dir: &Path,
    world: &mut World,
    blueprints: &mut BTreeMap<String, BlueprintGraph>,
) -> Option<String> {
    if !state.open {
        return None;
    }
    let mut created_toast: Option<String> = None;
    let mut keep_open = state.open;

    egui::Window::new("✨ Dragon Creation Wizards & Template Library (Zero-Rust Authoring)")
        .open(&mut keep_open)
        .default_size(egui::vec2(820.0, 560.0))
        .resizable(true)
        .show(ui_ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Crea asset normali JSON (.npc, .dlg, .quest, .ui, .bp, interactables, abilities) modificabili liberamente negli editor visuali.")
                        .small()
                        .color(Color32::from_rgb(180, 190, 210)),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut state.template_search)
                            .desired_width(180.0)
                            .hint_text("🔍 Filtra wizard..."),
                    );
                });
            });
            ui.separator();

            let q = state.template_search.trim().to_lowercase();
            ui.horizontal_wrapped(|ui| {
                for tab in CreationWizardTab::ALL {
                    if !q.is_empty() && !tab.label().to_lowercase().contains(&q) {
                        continue;
                    }
                    let selected = state.active_tab == tab;
                    if ui.selectable_label(selected, tab.label()).clicked() {
                        state.active_tab = tab;
                    }
                }
            });
            ui.separator();

            egui::ScrollArea::vertical().max_height(400.0).show(ui, |ui| {
                match state.active_tab {
                    CreationWizardTab::Npc => {
                        ui.heading("🧑 Create NPC Wizard");
                        egui::Grid::new("wiz_npc_grid").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                            ui.label("Persistent NPC ID:").on_hover_text("Slug univoco salvato in Content/Data/npcs/*.npc.json");
                            ui.text_edit_singleline(&mut state.npc_id);
                            ui.end_row();
                            ui.label("Display Name:");
                            ui.text_edit_singleline(&mut state.npc_name);
                            ui.end_row();
                            ui.label("Faction ID:");
                            ui.text_edit_singleline(&mut state.npc_faction);
                            ui.end_row();
                            ui.label("Role:");
                            let roles = ["Friendly", "QuestGiver", "Merchant", "Ambient"];
                            egui::ComboBox::from_id_salt("wiz_npc_role")
                                .selected_text(roles[state.npc_role_idx.min(3)])
                                .show_ui(ui, |ui| {
                                    for (i, r) in roles.iter().enumerate() {
                                        ui.selectable_value(&mut state.npc_role_idx, i, *r);
                                    }
                                });
                            ui.end_row();
                            ui.label("Dialogue Asset ID:");
                            ui.text_edit_singleline(&mut state.npc_dialogue_id);
                            ui.end_row();
                            ui.label("Merchant Shop ID (opzionale):");
                            ui.text_edit_singleline(&mut state.npc_shop_id);
                            ui.end_row();
                            ui.label("Spawn Offset (X, Y, Z m):");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(&mut state.npc_offset[0]).speed(0.25));
                                ui.add(egui::DragValue::new(&mut state.npc_offset[1]).speed(0.25));
                                ui.add(egui::DragValue::new(&mut state.npc_offset[2]).speed(0.25));
                            });
                            ui.end_row();
                            ui.label("Spawna anche Actor in Scena:");
                            ui.checkbox(&mut state.npc_spawn_in_scene, "Aggiungi entita con componente riflesso DragonNpc");
                            ui.end_row();
                        });
                        if state.npc_name.trim().is_empty() {
                            ui.horizontal(|ui| {
                                ui.colored_label(Color32::from_rgb(245, 165, 80), "⚠ Display Name vuoto.");
                                if ui.small_button("⚡ Quick Fix").clicked() {
                                    state.npc_name = "Nuovo NPC".into();
                                }
                            });
                        }
                        ui.add_space(8.0);
                        if ui.button("✓ Genera NPC (.npc.json)").clicked() {
                            let role = match state.npc_role_idx {
                                0 => NpcRole::Friendly,
                                1 => NpcRole::QuestGiver,
                                2 => NpcRole::Merchant,
                                _ => NpcRole::Ambient,
                            };
                            match CreationWizardService::create_npc_asset(
                                project_dir,
                                &state.npc_id,
                                &state.npc_name,
                                &state.npc_faction,
                                role,
                                Some(state.npc_dialogue_id.clone()),
                                Some(state.npc_shop_id.clone()),
                                state.npc_offset,
                            ) {
                                Ok(p) => {
                                    if state.npc_spawn_in_scene {
                                        let mut ent = Entity::new(state.npc_name.trim())
                                            .with_mesh("capsule", "default")
                                            .with_tag("DragonNpc");
                                        ent.transform.position = Vec3::from_array(state.npc_offset);
                                        ent.components.insert(
                                            "DragonNpc".into(),
                                            json!({
                                                "persistent_id": state.npc_id,
                                                "display_name": state.npc_name,
                                                "role": format!("{:?}", role),
                                                "faction_id": state.npc_faction,
                                                "level": 12,
                                                "max_hp": 180.0,
                                                "dialogue_id": state.npc_dialogue_id,
                                                "shop_id": state.npc_shop_id,
                                                "sight_range_m": 16.0,
                                                "patrol_anchor": ""
                                            }),
                                        );
                                        world.spawn(ent);
                                    }
                                    let msg = format!("✓ NPC creato: {}", p.display());
                                    state.last_status = Some((msg.clone(), true));
                                    created_toast = Some(msg);
                                }
                                Err(e) => state.last_status = Some((e, false)),
                            }
                        }
                    }
                    CreationWizardTab::Dialogue => {
                        ui.heading("💬 Create Branching Dialogue Wizard (>= 3 Scelte)");
                        egui::Grid::new("wiz_dlg_grid").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                            ui.label("Dialogue ID:");
                            ui.text_edit_singleline(&mut state.dlg_id);
                            ui.end_row();
                            ui.label("Titolo Dialogo:");
                            ui.text_edit_singleline(&mut state.dlg_title);
                            ui.end_row();
                            ui.label("Nome Speaker:");
                            ui.text_edit_singleline(&mut state.dlg_speaker);
                            ui.end_row();
                            ui.label("Scelta 1 (Accetta / Azione):");
                            ui.text_edit_singleline(&mut state.dlg_choice_1);
                            ui.end_row();
                            ui.label("Scelta 2 (Approfondimento / Condizionale):");
                            ui.text_edit_singleline(&mut state.dlg_choice_2);
                            ui.end_row();
                            ui.label("Scelta 3 (Rifiuta / Congedo):");
                            ui.text_edit_singleline(&mut state.dlg_choice_3);
                            ui.end_row();
                            ui.label("Avvia Quest ID (opzionale):");
                            ui.text_edit_singleline(&mut state.dlg_starts_quest_id);
                            ui.end_row();
                            ui.label("Consegna Item ID (opzionale):");
                            ui.text_edit_singleline(&mut state.dlg_grants_item_id);
                            ui.end_row();
                            ui.label("Flag Condizionale Scelta 2 (opz.):");
                            ui.text_edit_singleline(&mut state.dlg_required_flag);
                            ui.end_row();
                        });
                        ui.add_space(8.0);
                        if ui.button("✓ Genera DialogueGraph (.dlg.json)").clicked() {
                            match CreationWizardService::create_branching_dialogue_asset(
                                project_dir,
                                &state.dlg_id,
                                &state.dlg_title,
                                &state.dlg_speaker,
                                &state.dlg_choice_1,
                                &state.dlg_choice_2,
                                &state.dlg_choice_3,
                                Some(&state.dlg_starts_quest_id),
                                Some(&state.dlg_grants_item_id),
                                Some(&state.dlg_required_flag),
                            ) {
                                Ok(p) => {
                                    let msg = format!("✓ Dialogo ramificato creato: {}", p.display());
                                    state.last_status = Some((msg.clone(), true));
                                    created_toast = Some(msg);
                                }
                                Err(e) => state.last_status = Some((e, false)),
                            }
                        }
                    }
                    CreationWizardTab::Quest => {
                        ui.heading("📜 Create Quest Wizard (Lineare o Ramificata Race)");
                        egui::Grid::new("wiz_q_grid").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                            ui.label("Quest ID:");
                            ui.text_edit_singleline(&mut state.quest_id);
                            ui.end_row();
                            ui.label("Titolo Missione:");
                            ui.text_edit_singleline(&mut state.quest_title);
                            ui.end_row();
                            ui.label("Percorsi Alternativi (Race Node):");
                            ui.checkbox(&mut state.quest_branching, "Abilita scelta ramificata (Raccogli Oggetto OPPURE Interazione Alternativa)");
                            ui.end_row();
                            ui.label("Ramo A — Collect Item ID:");
                            ui.text_edit_singleline(&mut state.quest_collect_item_id);
                            ui.end_row();
                            ui.label("Ramo B — Interact Objective ID:");
                            ui.text_edit_singleline(&mut state.quest_alt_interact_id);
                            ui.end_row();
                            ui.label("Fase Finale — Defeat Target ID:");
                            ui.text_edit_singleline(&mut state.quest_defeat_target_id);
                            ui.end_row();
                            ui.label("Numero Nemici:");
                            ui.add(egui::DragValue::new(&mut state.quest_defeat_count).range(1..=50));
                            ui.end_row();
                            ui.label("Ricompensa XP:");
                            ui.add(egui::DragValue::new(&mut state.quest_reward_xp).range(10..=50000));
                            ui.end_row();
                            ui.label("Ricompensa Item ID (opz.):");
                            ui.text_edit_singleline(&mut state.quest_reward_item_id);
                            ui.end_row();
                        });
                        ui.add_space(8.0);
                        if ui.button("✓ Genera QuestGraph (.quest.json)").clicked() {
                            match CreationWizardService::create_quest_asset(
                                project_dir,
                                &state.quest_id,
                                &state.quest_title,
                                state.quest_branching,
                                &state.quest_collect_item_id,
                                &state.quest_alt_interact_id,
                                &state.quest_defeat_target_id,
                                state.quest_defeat_count,
                                state.quest_reward_xp,
                                Some(&state.quest_reward_item_id),
                            ) {
                                Ok(p) => {
                                    let msg = format!("✓ Missione creata: {}", p.display());
                                    state.last_status = Some((msg.clone(), true));
                                    created_toast = Some(msg);
                                }
                                Err(e) => state.last_status = Some((e, false)),
                            }
                        }
                    }
                    CreationWizardTab::Interaction => {
                        ui.heading("🖐 Create Conditional Interaction Wizard");
                        let archetypes = ["Door", "Pickup", "Examine"];
                        egui::Grid::new("wiz_int_grid").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                            ui.label("Actor ID:");
                            ui.add(egui::DragValue::new(&mut state.inter_actor_id).range(1000..=999999));
                            ui.end_row();
                            ui.label("Nome Prompt:");
                            ui.text_edit_singleline(&mut state.inter_name);
                            ui.end_row();
                            ui.label("Archetipo:");
                            egui::ComboBox::from_id_salt("wiz_int_arch")
                                .selected_text(archetypes[state.inter_archetype_idx.min(2)])
                                .show_ui(ui, |ui| {
                                    for (i, a) in archetypes.iter().enumerate() {
                                        ui.selectable_value(&mut state.inter_archetype_idx, i, *a);
                                    }
                                });
                            ui.end_row();
                            ui.label("Chiave / Item Richiesto (Condizione):");
                            ui.text_edit_singleline(&mut state.inter_required_key_id);
                            ui.end_row();
                            ui.label("Hold Duration (ms):");
                            ui.add(egui::DragValue::new(&mut state.inter_hold_ms).range(0..=5000));
                            ui.end_row();
                            ui.label("Testo Esamina / Bloccato:");
                            ui.text_edit_singleline(&mut state.inter_examine_text);
                            ui.end_row();
                            ui.label("Quest ID Collegata:");
                            ui.text_edit_singleline(&mut state.inter_quest_id);
                            ui.end_row();
                            ui.label("Objective ID Collegato:");
                            ui.text_edit_singleline(&mut state.inter_objective_id);
                            ui.end_row();
                        });
                        ui.add_space(8.0);
                        if ui.button("✓ Aggiungi a interactables.json").clicked() {
                            let arch = archetypes[state.inter_archetype_idx.min(2)].to_string();
                            let spec = ProjectInteractableSpec {
                                actor_id: state.inter_actor_id,
                                entity_name: file_stem_slug(&state.inter_name, "Interactable"),
                                display_name: state.inter_name.trim().to_string(),
                                archetype: arch,
                                position: state.inter_offset,
                                relative_to_player_start: true,
                                item_id: (!state.inter_grant_item_id.trim().is_empty())
                                    .then(|| state.inter_grant_item_id.trim().to_string()),
                                quantity: 1,
                                required_key_id: (!state.inter_required_key_id.trim().is_empty())
                                    .then(|| state.inter_required_key_id.trim().to_string()),
                                examine_text: state.inter_examine_text.trim().to_string(),
                                dialogue_id: None,
                                shop_id: None,
                                quest_id: (!state.inter_quest_id.trim().is_empty())
                                    .then(|| state.inter_quest_id.trim().to_string()),
                                objective_id: (!state.inter_objective_id.trim().is_empty())
                                    .then(|| state.inter_objective_id.trim().to_string()),
                                hold_ms: (state.inter_hold_ms > 0).then_some(state.inter_hold_ms),
                                mesh_primitive: Some("cube".into()),
                                material_name: Some("iron".into()),
                                scale: [1.1, 2.1, 0.25],
                            };
                            match CreationWizardService::upsert_interactable(project_dir, spec) {
                                Ok(p) => {
                                    let msg = format!("✓ Interazione salvata: {}", p.display());
                                    state.last_status = Some((msg.clone(), true));
                                    created_toast = Some(msg);
                                }
                                Err(e) => state.last_status = Some((e, false)),
                            }
                        }
                    }
                    CreationWizardTab::PickupItem => {
                        ui.heading("🎒 Create Pickup Item Wizard");
                        let cats = ["Consumable", "Weapon", "KeyItem", "Accessory"];
                        egui::Grid::new("wiz_item_grid").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                            ui.label("Item ID:");
                            ui.text_edit_singleline(&mut state.item_id);
                            ui.end_row();
                            ui.label("Nome Oggetto:");
                            ui.text_edit_singleline(&mut state.item_name);
                            ui.end_row();
                            ui.label("Categoria:");
                            egui::ComboBox::from_id_salt("wiz_item_cat")
                                .selected_text(cats[state.item_category_idx.min(3)])
                                .show_ui(ui, |ui| {
                                    for (i, c) in cats.iter().enumerate() {
                                        ui.selectable_value(&mut state.item_category_idx, i, *c);
                                    }
                                });
                            ui.end_row();
                            ui.label("Peso (kg):");
                            ui.add(egui::DragValue::new(&mut state.item_weight_kg).speed(0.05).range(0.01..=50.0));
                            ui.end_row();
                            ui.label("Spawna Pickup nel Mondo:");
                            ui.checkbox(&mut state.item_spawn_pickup, "Registra punto di raccolta 3D");
                            ui.end_row();
                        });
                        ui.add_space(8.0);
                        if ui.button("✓ Salva Oggetto in items.json").clicked() {
                            let cat = cats[state.item_category_idx.min(3)];
                            match CreationWizardService::upsert_pickup_item(
                                project_dir,
                                &state.item_id,
                                &state.item_name,
                                cat,
                                state.item_weight_kg,
                                state.item_spawn_pickup,
                                state.item_offset,
                            ) {
                                Ok(p) => {
                                    let msg = format!("✓ Oggetto creato: {}", p.display());
                                    state.last_status = Some((msg.clone(), true));
                                    created_toast = Some(msg);
                                }
                                Err(e) => state.last_status = Some((e, false)),
                            }
                        }
                    }
                    CreationWizardTab::Enemy => {
                        ui.heading("⚔ Create Enemy Wizard (Patrol + Perception + Combat)");
                        egui::Grid::new("wiz_enemy_grid").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                            ui.label("Enemy Persistent ID:");
                            ui.text_edit_singleline(&mut state.enemy_id);
                            ui.end_row();
                            ui.label("Display Name:");
                            ui.text_edit_singleline(&mut state.enemy_name);
                            ui.end_row();
                            ui.label("Hostile Faction ID:");
                            ui.text_edit_singleline(&mut state.enemy_faction);
                            ui.end_row();
                            ui.label("Boss Crown & Boss Frame:");
                            ui.checkbox(&mut state.enemy_is_boss, "Classifica come Boss");
                            ui.end_row();
                            ui.label("Livello / Max HP / Danno:");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(&mut state.enemy_level).range(1..=99).prefix("Lv."));
                                ui.add(egui::DragValue::new(&mut state.enemy_hp).range(20.0..=20000.0).prefix("HP "));
                                ui.add(egui::DragValue::new(&mut state.enemy_damage).range(1.0..=500.0).prefix("ATK "));
                            });
                            ui.end_row();
                            ui.label("Sight Range / Patrol Radius (m):");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(&mut state.enemy_sight_m).range(4.0..=80.0));
                                ui.add(egui::DragValue::new(&mut state.enemy_patrol_radius_m).range(1.0..=40.0));
                            });
                            ui.end_row();
                        });
                        ui.add_space(8.0);
                        if ui.button("✓ Genera Nemico (.npc.json)").clicked() {
                            match CreationWizardService::create_enemy_asset(
                                project_dir,
                                &state.enemy_id,
                                &state.enemy_name,
                                &state.enemy_faction,
                                state.enemy_is_boss,
                                state.enemy_level,
                                state.enemy_hp,
                                state.enemy_damage,
                                state.enemy_sight_m,
                                state.enemy_patrol_radius_m,
                                state.enemy_offset,
                            ) {
                                Ok(p) => {
                                    let msg = format!("✓ Nemico creato: {}", p.display());
                                    state.last_status = Some((msg.clone(), true));
                                    created_toast = Some(msg);
                                }
                                Err(e) => state.last_status = Some((e, false)),
                            }
                        }
                    }
                    CreationWizardTab::Ability => {
                        ui.heading("⚡ Create Ability Wizard (GAS Swept Combat)");
                        egui::Grid::new("wiz_ab_grid").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                            ui.label("Ability ID:");
                            ui.text_edit_singleline(&mut state.ability_id);
                            ui.end_row();
                            ui.label("Banner Display Name:");
                            ui.text_edit_singleline(&mut state.ability_name);
                            ui.end_row();
                            ui.label("Base Damage:");
                            ui.add(egui::DragValue::new(&mut state.ability_damage).range(1.0..=999.0));
                            ui.end_row();
                            ui.label("Energy Cost:");
                            ui.add(egui::DragValue::new(&mut state.ability_energy_cost).range(0.0..=100.0));
                            ui.end_row();
                            ui.label("Cooldown (s):");
                            ui.add(egui::DragValue::new(&mut state.ability_cooldown_s).speed(0.1).range(0.1..=60.0));
                            ui.end_row();
                            ui.label("Hitbox Range (m):");
                            ui.add(egui::DragValue::new(&mut state.ability_range_m).speed(0.2).range(1.0..=25.0));
                            ui.end_row();
                            ui.label("Forma Hitbox:");
                            ui.checkbox(&mut state.ability_aoe_shockwave, "Radial Shockwave 360° (altrimenti ArcSweep frontale)");
                            ui.end_row();
                        });
                        ui.add_space(8.0);
                        if ui.button("✓ Aggiungi Abilita a abilities.json").clicked() {
                            match CreationWizardService::upsert_ability(
                                project_dir,
                                &state.ability_id,
                                &state.ability_name,
                                state.ability_damage,
                                state.ability_energy_cost,
                                state.ability_cooldown_s,
                                state.ability_range_m,
                                state.ability_aoe_shockwave,
                            ) {
                                Ok(p) => {
                                    let msg = format!("✓ Abilita aggiunta: {}", p.display());
                                    state.last_status = Some((msg.clone(), true));
                                    created_toast = Some(msg);
                                }
                                Err(e) => state.last_status = Some((e, false)),
                            }
                        }
                    }
                    CreationWizardTab::UiWindowAndWidgets => {
                        ui.heading("🖼 Create UI Window, Custom Trapezoid HP Bar & State Widget");
                        egui::Grid::new("wiz_ui_grid").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                            ui.label("UI Asset Name:");
                            ui.text_edit_singleline(&mut state.ui_asset_name);
                            ui.end_row();
                            ui.label("Template Preset:");
                            egui::ComboBox::from_id_salt("wiz_ui_preset")
                                .selected_text(state.ui_preset.label())
                                .width(420.0)
                                .show_ui(ui, |ui| {
                                    for p in UiWizardPreset::ALL {
                                        ui.selectable_value(&mut state.ui_preset, p, p.label());
                                    }
                                });
                            ui.end_row();
                            ui.label("Titolo Finestra:");
                            ui.text_edit_singleline(&mut state.ui_window_title);
                            ui.end_row();
                            ui.label("Custom Event su Click:");
                            ui.text_edit_singleline(&mut state.ui_button_event_name);
                            ui.end_row();
                        });
                        ui.add_space(8.0);
                        if ui.button("✓ Genera DragonUI Screen (.ui.json)").clicked() {
                            match CreationWizardService::create_ui_screen_asset(
                                project_dir,
                                &state.ui_asset_name,
                                state.ui_preset,
                                &state.ui_window_title,
                                &state.ui_button_event_name,
                            ) {
                                Ok(p) => {
                                    let msg = format!("✓ UI Screen creata: {}", p.display());
                                    state.last_status = Some((msg.clone(), true));
                                    created_toast = Some(msg);
                                }
                                Err(e) => state.last_status = Some((e, false)),
                            }
                        }
                    }
                    CreationWizardTab::Hud => {
                        ui.heading("🎯 Create Action HUD Wizard");
                        egui::Grid::new("wiz_hud_grid").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                            ui.label("HUD Asset Name:");
                            ui.text_edit_singleline(&mut state.hud_asset_name);
                            ui.end_row();
                            ui.label("Segmenti Barra Energia:");
                            ui.add(egui::DragValue::new(&mut state.hud_energy_segments).range(1..=10));
                            ui.end_row();
                        });
                        ui.add_space(8.0);
                        if ui.button("✓ Genera Action HUD (.ui.json)").clicked() {
                            match CreationWizardService::create_hud_asset(
                                project_dir,
                                &state.hud_asset_name,
                                &state.hud_asset_name,
                                state.hud_energy_segments,
                            ) {
                                Ok(p) => {
                                    let msg = format!("✓ HUD creato: {}", p.display());
                                    state.last_status = Some((msg.clone(), true));
                                    created_toast = Some(msg);
                                }
                                Err(e) => state.last_status = Some((e, false)),
                            }
                        }
                    }
                    CreationWizardTab::EventAndBlueprint => {
                        ui.heading("📘 Create Custom Event Trigger & Visual Blueprint Behavior");
                        egui::Grid::new("wiz_bp_grid").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                            ui.label("Trigger ID:");
                            ui.text_edit_singleline(&mut state.event_trigger_id);
                            ui.end_row();
                            ui.label("Custom Event Name:");
                            ui.text_edit_singleline(&mut state.event_name);
                            ui.end_row();
                            ui.label("Toast Notification:");
                            ui.text_edit_singleline(&mut state.event_toast_text);
                            ui.end_row();
                            ui.label("Advance Quest / Objective:");
                            ui.horizontal(|ui| {
                                ui.text_edit_singleline(&mut state.event_quest_id);
                                ui.text_edit_singleline(&mut state.event_objective_id);
                            });
                            ui.end_row();
                            ui.label("Visual Blueprint Name:");
                            ui.text_edit_singleline(&mut state.bp_asset_name);
                            ui.end_row();
                        });
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            if ui.button("✓ Registra Custom Event Trigger").clicked() {
                                match CreationWizardService::upsert_custom_event_trigger(
                                    project_dir,
                                    &state.event_trigger_id,
                                    &state.event_name,
                                    &state.event_toast_text,
                                    Some(&state.event_quest_id),
                                    Some(&state.event_objective_id),
                                ) {
                                    Ok(p) => {
                                        let msg = format!("✓ Trigger evento salvato: {}", p.display());
                                        state.last_status = Some((msg.clone(), true));
                                        created_toast = Some(msg);
                                    }
                                    Err(e) => state.last_status = Some((e, false)),
                                }
                            }
                            if ui.button("✓ Genera Visual Blueprint (.bp.json)").clicked() {
                                match CreationWizardService::create_visual_blueprint_behavior(
                                    project_dir,
                                    &state.bp_asset_name,
                                    &state.event_name,
                                    &state.quest_id,
                                    &state.ability_id,
                                ) {
                                    Ok((p, graph)) => {
                                        blueprints.insert(graph.name.clone(), graph);
                                        let msg = format!("✓ Visual Blueprint creato: {}", p.display());
                                        state.last_status = Some((msg.clone(), true));
                                        created_toast = Some(msg);
                                    }
                                    Err(e) => state.last_status = Some((e, false)),
                                }
                            }
                        });
                    }
                }
            });

            if let Some((ref msg, ok)) = state.last_status {
                ui.separator();
                ui.colored_label(
                    if ok {
                        Color32::from_rgb(120, 235, 155)
                    } else {
                        Color32::from_rgb(245, 110, 110)
                    },
                    msg,
                );
            }
        });

    state.open = keep_open;
    created_toast
}

/// Discovers candidate project asset IDs for `AssetRef` pickers in the Universal Reflection Inspector (`WS80`, `WS82`).
fn collect_project_asset_options(project_dir: &Path, asset_type: &str) -> Vec<String> {
    let mut out = Vec::new();
    let content = project_dir.join("Content");
    match asset_type {
        "DialogueGraph" => {
            if let Ok(rd) = std::fs::read_dir(content.join("Dialogues")) {
                for e in rd.flatten() {
                    if let Ok(raw) = std::fs::read_to_string(e.path()) {
                        if let Ok(v) = serde_json::from_str::<Value>(&raw) {
                            if let Some(id) = v.get("id").and_then(Value::as_str) {
                                out.push(id.to_string());
                            }
                        }
                    }
                }
            }
        }
        "QuestGraph" => {
            if let Ok(rd) = std::fs::read_dir(content.join("Quests")) {
                for e in rd.flatten() {
                    if let Ok(raw) = std::fs::read_to_string(e.path()) {
                        if let Ok(v) = serde_json::from_str::<Value>(&raw) {
                            if let Some(id) = v.get("quest_id").and_then(Value::as_str) {
                                out.push(id.to_string());
                            }
                        }
                    }
                }
            }
        }
        "ItemDefinition" => {
            if let Ok(raw) = std::fs::read_to_string(content.join("Data/items.json")) {
                if let Ok(v) = serde_json::from_str::<Value>(&raw) {
                    if let Some(arr) = v.get("items").and_then(Value::as_array) {
                        for it in arr {
                            if let Some(id) = it.get("id").and_then(Value::as_str) {
                                out.push(id.to_string());
                            }
                        }
                    }
                }
            }
        }
        "ShopDefinition" => {
            if let Ok(raw) = std::fs::read_to_string(content.join("Data/shops.json")) {
                if let Ok(arr) = serde_json::from_str::<Vec<Value>>(&raw) {
                    for sh in arr {
                        if let Some(id) = sh.get("shop_id").and_then(Value::as_str) {
                            out.push(id.to_string());
                        }
                    }
                }
            }
        }
        "WidgetBlueprint" => {
            if let Ok(rd) = std::fs::read_dir(content.join("UI")) {
                for e in rd.flatten() {
                    let fname = e.file_name().to_string_lossy().to_string();
                    if let Some(stem) = fname.strip_suffix(".ui.json") {
                        out.push(stem.to_string());
                    }
                }
            }
        }
        _ => {}
    }
    out.sort();
    out.dedup();
    out
}

/// Renders the Universal Property Reflection Inspector (`WS82`) for all reflected gameplay/UI components on `ent`.
pub fn draw_universal_reflected_components_inspector(
    ui: &mut egui::Ui,
    ent: &mut Entity,
    reflection: &ReflectionRegistry,
    project_dir: &Path,
    actor_names: &[String],
    wiz_state: &mut CreationWizardHubState,
) {
    egui::CollapsingHeader::new(
        RichText::new("🧬 Universal Reflected Gameplay Components (Dragon Reflection)")
            .color(Color32::from_rgb(130, 220, 250)),
    )
    .default_open(true)
    .show(ui, |ui| {
        ui.horizontal(|ui| {
            let schema_keys: Vec<String> = reflection.component_schemas.keys().cloned().collect();
            if !schema_keys.is_empty() {
                if !schema_keys.contains(&wiz_state.selected_add_component_key) {
                    wiz_state.selected_add_component_key = schema_keys[0].clone();
                }
                egui::ComboBox::from_id_salt("refl_add_comp_combo")
                    .selected_text(&wiz_state.selected_add_component_key)
                    .show_ui(ui, |ui| {
                        for k in &schema_keys {
                            ui.selectable_value(
                                &mut wiz_state.selected_add_component_key,
                                k.clone(),
                                k,
                            );
                        }
                    });
                if ui.small_button("➕ Add Component").clicked() {
                    if let Some(schema) = reflection
                        .component_schemas
                        .get(&wiz_state.selected_add_component_key)
                    {
                        ent.components
                            .insert(schema.component_key.clone(), schema.default_instance_json());
                        if ent.components.contains_key("PrefabInstance") {
                            Prefab::mark_instance_override(
                                ent,
                                &format!("component:{}", schema.component_key),
                            );
                        }
                    }
                }
            }
            ui.checkbox(&mut wiz_state.show_advanced_reflection, "Advanced");
        });

        let present_schemas: Vec<ReflectedComponentSchema> = reflection
            .component_schemas
            .values()
            .filter(|s| ent.components.contains_key(&s.component_key))
            .cloned()
            .collect();

        if present_schemas.is_empty() {
            ui.small("Nessun componente riflesso attivo su questa entita. Usa '+ Add Component' per collegare NPC, Interazioni, Trigger o Widget 3D.");
            return;
        }

        for schema in present_schemas {
            let mut remove_comp = false;
            let mut modified_comp = false;
            egui::Frame::none()
                .fill(Color32::from_rgb(21, 25, 33))
                .stroke(Stroke::new(1.0_f32, Color32::from_rgb(56, 72, 96)))
                .rounding(Rounding::same(5.0))
                .inner_margin(egui::Margin::same(7.0))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.strong(format!("📦 {} ({})", schema.display_name, schema.category))
                            .on_hover_text(&schema.description);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .small_button("🗑")
                                .on_hover_text("Rimuovi componente")
                                .clicked()
                            {
                                remove_comp = true;
                            }
                        });
                    });

                    let val = ent
                        .components
                        .entry(schema.component_key.clone())
                        .or_insert_with(|| schema.default_instance_json());
                    if !val.is_object() {
                        *val = schema.default_instance_json();
                    }

                    let mut categories: BTreeMap<String, Vec<&ReflectedPropertyMeta>> =
                        BTreeMap::new();
                    for prop in &schema.properties {
                        if prop.advanced && !wiz_state.show_advanced_reflection {
                            continue;
                        }
                        categories
                            .entry(prop.category.clone())
                            .or_default()
                            .push(prop);
                    }

                    for (cat, props) in categories {
                        ui.small(
                            RichText::new(cat)
                                .color(Color32::from_rgb(150, 175, 215))
                                .strong(),
                        );
                        egui::Grid::new(format!(
                            "refl_grid_{}_{}",
                            schema.component_key, props[0].name
                        ))
                        .num_columns(2)
                        .spacing([8.0, 4.0])
                        .show(ui, |ui| {
                            for prop in props {
                                let mut label_txt = prop.display_name.clone();
                                if let Some(ref u) = prop.units {
                                    label_txt.push_str(&format!(" ({u})"));
                                }
                                let tip = format!(
                                    "{}\nField: {}.{}\nBindable: {} | Animatable: {}",
                                    prop.description,
                                    schema.component_key,
                                    prop.name,
                                    prop.bindable,
                                    prop.animatable
                                );
                                ui.label(label_txt).on_hover_text(tip);

                                let obj = val.as_object_mut().unwrap();
                                let entry = obj
                                    .entry(prop.name.clone())
                                    .or_insert_with(|| prop.default_value.clone());

                                ui.add_enabled_ui(!prop.read_only && prop.editable, |ui| {
                                    match prop.param_type {
                                        ReflectedParamType::Bool => {
                                            let mut b = entry.as_bool().unwrap_or(false);
                                            if ui.checkbox(&mut b, "").changed() {
                                                *entry = Value::Bool(b);
                                                modified_comp = true;
                                            }
                                        }
                                        ReflectedParamType::Int => {
                                            let mut n = entry.as_i64().unwrap_or(0);
                                            let min = prop.min_value.unwrap_or(-1_000_000.0) as i64;
                                            let max = prop.max_value.unwrap_or(1_000_000.0) as i64;
                                            if ui
                                                .add(egui::DragValue::new(&mut n).range(min..=max))
                                                .changed()
                                            {
                                                *entry = json!(n);
                                                modified_comp = true;
                                            }
                                        }
                                        ReflectedParamType::Float => {
                                            let mut f = entry.as_f64().unwrap_or(0.0);
                                            let step = prop.step.unwrap_or(0.1);
                                            let changed = if let (Some(min), Some(max)) =
                                                (prop.min_value, prop.max_value)
                                            {
                                                ui.add(
                                                    egui::Slider::new(&mut f, min..=max)
                                                        .step_by(step),
                                                )
                                                .changed()
                                            } else {
                                                ui.add(egui::DragValue::new(&mut f).speed(step))
                                                    .changed()
                                            };
                                            if changed {
                                                *entry = json!(f);
                                                modified_comp = true;
                                            }
                                        }
                                        ReflectedParamType::Enum => {
                                            let mut cur =
                                                entry.as_str().unwrap_or("").to_string();
                                            egui::ComboBox::from_id_salt(format!(
                                                "enum_{}_{}",
                                                schema.component_key, prop.name
                                            ))
                                            .selected_text(&cur)
                                            .show_ui(ui, |ui| {
                                                for opt in &prop.enum_options {
                                                    if ui
                                                        .selectable_value(&mut cur, opt.clone(), opt)
                                                        .changed()
                                                    {
                                                        *entry = Value::String(cur.clone());
                                                        modified_comp = true;
                                                    }
                                                }
                                            });
                                        }
                                        ReflectedParamType::AssetRef => {
                                            let mut cur =
                                                entry.as_str().unwrap_or("").to_string();
                                            let candidates = collect_project_asset_options(
                                                project_dir,
                                                prop.asset_type.as_deref().unwrap_or(""),
                                            );
                                            ui.horizontal(|ui| {
                                                if ui
                                                    .add(
                                                        egui::TextEdit::singleline(&mut cur)
                                                            .desired_width(135.0),
                                                    )
                                                    .changed()
                                                {
                                                    *entry = Value::String(cur.clone());
                                                    modified_comp = true;
                                                }
                                                if !candidates.is_empty() {
                                                    egui::ComboBox::from_id_salt(format!(
                                                        "asset_{}_{}",
                                                        schema.component_key, prop.name
                                                    ))
                                                    .selected_text("📁")
                                                    .width(44.0)
                                                    .show_ui(ui, |ui| {
                                                        for c in &candidates {
                                                            if ui
                                                                .selectable_label(cur == *c, c)
                                                                .clicked()
                                                            {
                                                                *entry = Value::String(c.clone());
                                                                modified_comp = true;
                                                            }
                                                        }
                                                    });
                                                }
                                            });
                                        }
                                        ReflectedParamType::EntityRef => {
                                            let mut cur =
                                                entry.as_str().unwrap_or("").to_string();
                                            ui.horizontal(|ui| {
                                                if ui
                                                    .add(
                                                        egui::TextEdit::singleline(&mut cur)
                                                            .desired_width(135.0),
                                                    )
                                                    .changed()
                                                {
                                                    *entry = Value::String(cur.clone());
                                                    modified_comp = true;
                                                }
                                                if !actor_names.is_empty() {
                                                    egui::ComboBox::from_id_salt(format!(
                                                        "entref_{}_{}",
                                                        schema.component_key, prop.name
                                                    ))
                                                    .selected_text("🎯")
                                                    .width(44.0)
                                                    .show_ui(ui, |ui| {
                                                        for a in actor_names.iter().take(60) {
                                                            if ui
                                                                .selectable_label(cur == *a, a)
                                                                .clicked()
                                                            {
                                                                *entry = Value::String(a.clone());
                                                                modified_comp = true;
                                                            }
                                                        }
                                                    });
                                                }
                                            });
                                        }
                                        ReflectedParamType::Vec3 => {
                                            let arr = entry.as_array().cloned().unwrap_or_else(
                                                || vec![json!(0.0), json!(0.0), json!(0.0)],
                                            );
                                            let mut v = [
                                                arr.first()
                                                    .and_then(Value::as_f64)
                                                    .unwrap_or(0.0)
                                                    as f32,
                                                arr.get(1)
                                                    .and_then(Value::as_f64)
                                                    .unwrap_or(0.0)
                                                    as f32,
                                                arr.get(2)
                                                    .and_then(Value::as_f64)
                                                    .unwrap_or(0.0)
                                                    as f32,
                                            ];
                                            let mut ch = false;
                                            ui.horizontal(|ui| {
                                                ch |= ui
                                                    .add(
                                                        egui::DragValue::new(&mut v[0]).speed(0.05),
                                                    )
                                                    .changed();
                                                ch |= ui
                                                    .add(
                                                        egui::DragValue::new(&mut v[1]).speed(0.05),
                                                    )
                                                    .changed();
                                                ch |= ui
                                                    .add(
                                                        egui::DragValue::new(&mut v[2]).speed(0.05),
                                                    )
                                                    .changed();
                                            });
                                            if ch {
                                                *entry = json!(v);
                                                modified_comp = true;
                                            }
                                        }
                                        _ => {
                                            let mut s = if let Some(st) = entry.as_str() {
                                                st.to_string()
                                            } else {
                                                entry.to_string()
                                            };
                                            if ui.text_edit_singleline(&mut s).changed() {
                                                *entry = Value::String(s);
                                                modified_comp = true;
                                            }
                                        }
                                    }
                                });
                                ui.end_row();
                            }
                        });
                    }

                    let errs = schema.validate_instance(val);
                    for err in errs {
                        ui.horizontal(|ui| {
                            ui.colored_label(Color32::from_rgb(245, 130, 95), format!("⚠ {err}"));
                            if ui.small_button("⚡ Reset Default").clicked() {
                                *val = schema.default_instance_json();
                                modified_comp = true;
                            }
                        });
                    }
                });

            if remove_comp {
                ent.components.remove(&schema.component_key);
                modified_comp = true;
            }
            if modified_comp && ent.components.contains_key("PrefabInstance") {
                Prefab::mark_instance_override(ent, &format!("component:{}", schema.component_key));
            }
            ui.add_space(4.0);
        }
    });
}

/// Loads all `.prefab.json` assets from `Content/Prefabs` into a `PrefabLibrary` (`WS84`).
pub fn load_project_prefab_library(project_dir: &Path) -> PrefabLibrary {
    let mut lib = PrefabLibrary::with_defaults();
    let dir = project_dir.join("Content/Prefabs");
    if let Ok(rd) = std::fs::read_dir(&dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.to_string_lossy().ends_with(".prefab.json") {
                if let Ok(pf) = Prefab::load_from_file(&p) {
                    lib.insert(pf);
                } else if let Ok(raw) = std::fs::read_to_string(&p) {
                    if let Ok(legacy_ent) = serde_json::from_str::<Entity>(&raw) {
                        let name = p
                            .file_name()
                            .and_then(|s| s.to_str())
                            .and_then(|s| s.strip_suffix(".prefab.json"))
                            .unwrap_or(&legacy_ent.name);
                        lib.insert(Prefab::from_entity(name, "Project", &legacy_ent));
                    }
                }
            }
        }
    }
    lib
}

/// Deferred scene-wide Prefab actions executed after releasing the mutable borrow on the selected entity (`WS84`).
pub enum DeferredPrefabWorldAction {
    Propagate {
        prefab: Prefab,
        library: PrefabLibrary,
        policy: ConflictPolicy,
    },
    SpawnNestedChild {
        parent_id: EntityId,
        child_prefab_name: String,
        local_offset: Vec3,
        library: PrefabLibrary,
    },
}

/// Complete Visual Prefab Overrides Inspector (`WS84`).
pub fn draw_complete_prefab_overrides_inspector(
    ui: &mut egui::Ui,
    ent: &mut Entity,
    project_dir: &Path,
    wiz_state: &mut CreationWizardHubState,
) -> Option<DeferredPrefabWorldAction> {
    let mut deferred_action = None;
    let prefabs_dir = project_dir.join("Content/Prefabs");
    let mut lib = load_project_prefab_library(project_dir);

    if !ent.components.contains_key("PrefabInstance") {
        if let Some(legacy_src) = ent
            .components
            .get("PrefabSource")
            .and_then(Value::as_str)
            .map(String::from)
        {
            let link = PrefabInstanceLink {
                prefab_name: legacy_src,
                template_index: 0,
                prefab_version: 1,
                overridden_fields: BTreeSet::new(),
            };
            if let Ok(v) = serde_json::to_value(link) {
                ent.components.insert("PrefabInstance".into(), v);
            }
        }
    }

    let active_link = ent
        .components
        .get("PrefabInstance")
        .and_then(|v| serde_json::from_value::<PrefabInstanceLink>(v.clone()).ok());

    if let Some(ref link) = active_link {
        ui.horizontal(|ui| {
            ui.colored_label(
                Color32::from_rgb(140, 230, 175),
                format!(
                    "🧩 Prefab Instance: {} (v{})",
                    link.prefab_name, link.prefab_version
                ),
            );
            if let Some(pf) = lib.get(&link.prefab_name) {
                if let Some(ref base) = pf.base_prefab {
                    ui.small(format!("↳ Variant of {base}"));
                }
            }
        });
    } else {
        ui.small("Entita locale (nessun Prefab collegato). Crea un Prefab per abilitare Diff, Override, Varianti e Nested Prefabs.");
    }

    ui.horizontal_wrapped(|ui| {
        if ui.small_button("➕ Create Prefab").clicked() {
            let safe_name = file_stem_slug(&ent.name, "PF_Actor");
            let pf = Prefab::from_entity(&safe_name, "Project", ent);
            let _ = pf.save_to_file(&prefabs_dir.join(format!("{safe_name}.prefab.json")));
            let link = PrefabInstanceLink {
                prefab_name: safe_name.clone(),
                template_index: 0,
                prefab_version: pf.version,
                overridden_fields: BTreeSet::new(),
            };
            ent.tags.insert("PrefabInstance".into());
            if let Ok(v) = serde_json::to_value(link) {
                ent.components.insert("PrefabInstance".into(), v);
            }
            lib.insert(pf);
        }

        if let Some(ref link) = active_link {
            if let Some(mut pf) = lib.get(&link.prefab_name).cloned() {
                if ui.small_button("⬆ Apply All Overrides").clicked() {
                    pf.apply_instance_overrides_to_prefab(ent, None);
                    let _ = pf.save_to_file(&prefabs_dir.join(format!("{}.prefab.json", pf.name)));
                    lib.insert(pf.clone());
                }
                if ui.small_button("↩ Revert All").clicked() {
                    pf.revert_instance_overrides(ent, &lib, None);
                }
                if ui.small_button("📡 Propagate to Scene").clicked() {
                    let policy = if wiz_state.prefab_conflict_overwrite {
                        ConflictPolicy::OverwriteWithPrefab
                    } else {
                        ConflictPolicy::PreserveInstanceOverride
                    };
                    deferred_action = Some(DeferredPrefabWorldAction::Propagate {
                        prefab: pf.clone(),
                        library: lib,
                        policy,
                    });
                }
            }
            if ui.small_button("🔓 Unpack").clicked() {
                ent.components.remove("PrefabInstance");
                ent.components.remove("PrefabSource");
                ent.tags.remove("PrefabInstance");
            }
        }
    });

    let lib = load_project_prefab_library(project_dir);
    if let Some(link) = ent
        .components
        .get("PrefabInstance")
        .and_then(|v| serde_json::from_value::<PrefabInstanceLink>(v.clone()).ok())
    {
        ui.checkbox(
            &mut wiz_state.prefab_conflict_overwrite,
            "Propagazione: sovrascrivi anche override locali delle altre istanze",
        );

        if let Some(mut pf) = lib.get(&link.prefab_name).cloned() {
            let diffs = pf.compare_instance(ent, &lib);
            ui.separator();
            ui.strong(format!(
                "🔍 Compare Instance Overrides ({} differenze)",
                diffs.len()
            ));
            if diffs.is_empty() {
                ui.small(
                    RichText::new("✓ Istanza allineata al template Prefab.")
                        .color(Color32::from_rgb(130, 210, 155)),
                );
            } else {
                let mut field_to_apply: Option<String> = None;
                let mut field_to_revert: Option<String> = None;
                egui::Grid::new("prefab_diff_table")
                    .striped(true)
                    .num_columns(5)
                    .spacing([6.0, 4.0])
                    .show(ui, |ui| {
                        ui.small(RichText::new("Campo / Componente").strong());
                        ui.small(RichText::new("Prefab").strong());
                        ui.small(RichText::new("Istanza").strong());
                        ui.small("");
                        ui.small("");
                        ui.end_row();
                        for d in &diffs {
                            ui.small(&d.field_path);
                            ui.small(truncate_str(&d.prefab_value_summary, 20));
                            ui.small(
                                RichText::new(truncate_str(&d.instance_value_summary, 20))
                                    .color(Color32::from_rgb(250, 205, 110)),
                            );
                            if ui
                                .small_button("Apply")
                                .on_hover_text("Salva questo override nel Prefab")
                                .clicked()
                            {
                                field_to_apply = Some(d.field_path.clone());
                            }
                            if ui
                                .small_button("Revert")
                                .on_hover_text("Ripristina dal Prefab")
                                .clicked()
                            {
                                field_to_revert = Some(d.field_path.clone());
                            }
                            ui.end_row();
                        }
                    });
                if let Some(ref f) = field_to_apply {
                    pf.apply_instance_overrides_to_prefab(ent, Some(f));
                    let _ = pf.save_to_file(&prefabs_dir.join(format!("{}.prefab.json", pf.name)));
                }
                if let Some(ref f) = field_to_revert {
                    pf.revert_instance_overrides(ent, &lib, Some(f));
                }
            }

            ui.separator();
            ui.horizontal(|ui| {
                ui.small("🧬 Variant:");
                ui.add(
                    egui::TextEdit::singleline(&mut wiz_state.prefab_variant_name)
                        .desired_width(120.0),
                );
                if ui.small_button("Create Variant").clicked() {
                    let vname = file_stem_slug(&wiz_state.prefab_variant_name, "PF_Variant");
                    let variant = pf.create_variant_from_instance(&vname, ent, &lib);
                    let _ = variant.save_to_file(&prefabs_dir.join(format!("{vname}.prefab.json")));
                    let new_link = PrefabInstanceLink {
                        prefab_name: vname,
                        template_index: 0,
                        prefab_version: 1,
                        overridden_fields: BTreeSet::new(),
                    };
                    if let Ok(v) = serde_json::to_value(new_link) {
                        ent.components.insert("PrefabInstance".into(), v);
                    }
                }
            });

            ui.horizontal(|ui| {
                ui.small("📦 Nested:");
                let all_pf_names: Vec<String> = lib
                    .list()
                    .into_iter()
                    .map(|p| p.name.clone())
                    .filter(|n| n != &pf.name)
                    .collect();
                if !all_pf_names.is_empty() {
                    if !all_pf_names.contains(&wiz_state.nested_prefab_to_add) {
                        wiz_state.nested_prefab_to_add = all_pf_names[0].clone();
                    }
                    egui::ComboBox::from_id_salt("nested_pf_picker")
                        .selected_text(&wiz_state.nested_prefab_to_add)
                        .width(125.0)
                        .show_ui(ui, |ui| {
                            for n in &all_pf_names {
                                ui.selectable_value(
                                    &mut wiz_state.nested_prefab_to_add,
                                    n.clone(),
                                    n,
                                );
                            }
                        });
                    if ui.small_button("+ Nest").clicked() {
                        let offset = Vec3::from_array(wiz_state.nested_prefab_offset);
                        pf.child_prefabs.push(NestedPrefabRef {
                            prefab_name: wiz_state.nested_prefab_to_add.clone(),
                            local_offset: offset,
                            local_rotation: glam::Quat::IDENTITY,
                            local_scale: Vec3::ONE,
                            tag_override: Some("NestedPrefabChild".into()),
                        });
                        pf.version += 1;
                        let _ =
                            pf.save_to_file(&prefabs_dir.join(format!("{}.prefab.json", pf.name)));
                        deferred_action = Some(DeferredPrefabWorldAction::SpawnNestedChild {
                            parent_id: ent.id,
                            child_prefab_name: wiz_state.nested_prefab_to_add.clone(),
                            local_offset: offset,
                            library: load_project_prefab_library(project_dir),
                        });
                    }
                }
            });
        }
    }

    deferred_action
}

fn truncate_str(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars).collect();
        out.push('…');
        out
    }
}

/// Polls modified project data/UI/dialogue/quest/NPC files during PIE (`WS83`) and invokes
/// `UnifiedGameplaySession::reload_asset_file` with safe rollback on syntax errors.
pub struct PieHotReloadWatcher {
    known_mtimes: HashMap<PathBuf, SystemTime>,
    last_poll: Instant,
    pub reload_count: u64,
    pub last_event_summary: String,
}

impl Default for PieHotReloadWatcher {
    fn default() -> Self {
        Self::new()
    }
}

impl PieHotReloadWatcher {
    pub fn new() -> Self {
        Self {
            known_mtimes: HashMap::new(),
            last_poll: Instant::now(),
            reload_count: 0,
            last_event_summary: String::new(),
        }
    }

    pub fn prime_from_project(&mut self, project_dir: &Path) {
        self.known_mtimes.clear();
        for p in Self::collect_watched_files(project_dir) {
            if let Ok(meta) = std::fs::metadata(&p) {
                if let Ok(mtime) = meta.modified() {
                    self.known_mtimes.insert(p, mtime);
                }
            }
        }
        self.last_poll = Instant::now();
    }

    pub fn poll_and_reload(
        &mut self,
        project_dir: &Path,
        session: &mut engine_gameplay::m50_unified_session::UnifiedGameplaySession,
    ) -> Vec<Result<String, String>> {
        if self.last_poll.elapsed().as_secs_f32() < 0.45 {
            return Vec::new();
        }
        self.last_poll = Instant::now();
        let mut outcomes = Vec::new();
        for p in Self::collect_watched_files(project_dir) {
            let Ok(meta) = std::fs::metadata(&p) else {
                continue;
            };
            let Ok(mtime) = meta.modified() else {
                continue;
            };
            let changed = match self.known_mtimes.get(&p) {
                Some(prev) => *prev != mtime,
                None => true,
            };
            if changed {
                self.known_mtimes.insert(p.clone(), mtime);
                match session.reload_asset_file(&p) {
                    Ok(msg) => {
                        self.reload_count += 1;
                        self.last_event_summary = msg.clone();
                        outcomes.push(Ok(msg));
                    }
                    Err(err) => {
                        let msg = format!(
                            "Hot-Reload Rollback ({}): {}",
                            p.file_name().and_then(|s| s.to_str()).unwrap_or("asset"),
                            err
                        );
                        self.last_event_summary = msg.clone();
                        outcomes.push(Err(msg));
                    }
                }
            }
        }
        outcomes
    }

    fn collect_watched_files(project_dir: &Path) -> Vec<PathBuf> {
        let mut files = Vec::new();
        let dirs = [
            project_dir.join("Content/UI"),
            project_dir.join("Content/UI/Themes"),
            project_dir.join("Saved/ui"),
            project_dir.join("Content/Dialogues"),
            project_dir.join("Content/Quests"),
            project_dir.join("Content/Data"),
            project_dir.join("Content/Data/npcs"),
        ];
        for dir in dirs {
            if let Ok(rd) = std::fs::read_dir(dir) {
                for e in rd.flatten() {
                    let p = e.path();
                    if p.is_file() && p.extension().and_then(|s| s.to_str()) == Some("json") {
                        files.push(p);
                    }
                }
            }
        }
        files
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_rust_creation_wizards_generate_all_12_ws79_linked_assets_and_load_in_unified_session() {
        let stamp = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(1);
        let tmp = std::env::temp_dir().join(format!("rde_m50_ws79_challenge_{stamp}"));
        std::fs::create_dir_all(&tmp).unwrap();

        // 1. Pickup item (#4)
        CreationWizardService::upsert_pickup_item(
            &tmp,
            "item.challenge_keycard",
            "Keycard Backstage",
            "KeyItem",
            0.15,
            true,
            [1.5, 0.3, -2.0],
        )
        .unwrap();

        // 2. Conditional interaction (#5)
        CreationWizardService::upsert_interactable(
            &tmp,
            ProjectInteractableSpec {
                actor_id: 8801,
                entity_name: "Door_ChallengeGate".into(),
                display_name: "Cancello Backstage".into(),
                archetype: "Door".into(),
                position: [4.0, 0.0, -5.0],
                relative_to_player_start: true,
                item_id: None,
                quantity: 1,
                required_key_id: Some("item.challenge_keycard".into()),
                examine_text: "Serve la Keycard Backstage.".into(),
                dialogue_id: None,
                shop_id: None,
                quest_id: Some("quest.challenge_branching".into()),
                objective_id: Some("unlock_gate_alt".into()),
                hold_ms: Some(600),
                mesh_primitive: Some("cube".into()),
                material_name: Some("iron".into()),
                scale: [1.2, 2.2, 0.25],
            },
        )
        .unwrap();

        // 3. New enemy (#6)
        CreationWizardService::create_enemy_asset(
            &tmp,
            "enemy.challenge_bouncer",
            "Guardia Backstage",
            "HostileCrew",
            false,
            18,
            210.0,
            20.0,
            18.0,
            5.0,
            [7.0, 0.0, -9.0],
        )
        .unwrap();

        // 4. New ability (#7)
        CreationWizardService::upsert_ability(
            &tmp,
            "skill.challenge_chord_nova",
            "Chord Nova",
            74.0,
            25.0,
            3.2,
            5.0,
            true,
        )
        .unwrap();

        // 5. Branching quest (#3)
        CreationWizardService::create_quest_asset(
            &tmp,
            "quest.challenge_branching",
            "Accesso al Backstage",
            true,
            "item.challenge_keycard",
            "unlock_gate_alt",
            "enemy.challenge_bouncer",
            1,
            350,
            None,
        )
        .unwrap();

        // 6. Dialogue with >= 3 choices (#2)
        CreationWizardService::create_branching_dialogue_asset(
            &tmp,
            "dlg.challenge_roadie",
            "Dialogo Tecnico Luci",
            "Marco il Fonico",
            "Vado a liberare il passaggio!",
            "Quali sono gli ingressi al palco?",
            "Aspetta un attimo.",
            Some("quest.challenge_branching"),
            None,
            None,
        )
        .unwrap();

        // 7. New NPC (#1)
        CreationWizardService::create_npc_asset(
            &tmp,
            "npc.challenge_roadie",
            "Marco il Fonico",
            "FriendlyCrew",
            NpcRole::QuestGiver,
            Some("dlg.challenge_roadie".into()),
            None,
            [2.0, 0.0, -3.0],
        )
        .unwrap();

        // 8, 9, 10. Custom-shaped HP bar (#8), New UI window (#9), Widget with hover/focus/click/leave (#10)
        let ui_path = CreationWizardService::create_ui_screen_asset(
            &tmp,
            "WBP_ChallengeTacticalWindow",
            UiWizardPreset::CustomInteractiveWindowWithHpGauge,
            "BACKSTAGE TACTICAL WINDOW",
            "evt.challenge_tactical_pulse",
        )
        .unwrap();
        let ui_raw = std::fs::read_to_string(&ui_path).unwrap();
        let ui_tree: UiTree = serde_json::from_str(&ui_raw).unwrap();
        assert!(ui_tree
            .widgets
            .values()
            .any(|w| w.name == "Authored_CustomTrapezoidHPBar" && w.style.skew_x.abs() > 10.0));
        assert!(ui_tree.widgets.values().any(|w| {
            w.style.state_overrides.contains_key("Hovered")
                && w.style.state_overrides.contains_key("Focused")
                && w.style.state_overrides.contains_key("Pressed")
                && w.event_rules.len() == 4
        }));

        // 11. Custom event trigger (#11)
        CreationWizardService::upsert_custom_event_trigger(
            &tmp,
            "trg.challenge_pulse",
            "evt.challenge_tactical_pulse",
            "Impulso Backstage Attivo!",
            Some("quest.challenge_branching"),
            Some("unlock_gate_alt"),
        )
        .unwrap();

        // 12. Visual Blueprint behavior (#12)
        let (bp_path, bp) = CreationWizardService::create_visual_blueprint_behavior(
            &tmp,
            "BP_ChallengeStageController",
            "evt.challenge_tactical_pulse",
            "quest.challenge_branching",
            "skill.challenge_chord_nova",
        )
        .unwrap();
        assert!(bp_path.exists());
        assert_eq!(bp.nodes.len(), 4);

        // Reload full project into UnifiedGameplaySession (proving PIE & Standalone parity!)
        let ctx = engine_core::EngineContext::new();
        let sess =
            engine_gameplay::m50_unified_session::UnifiedGameplaySession::load_from_project_dir(
                &tmp,
                &ctx,
                false,
            );
        assert!(sess.npcs.definitions.contains_key("npc.challenge_roadie"));
        assert!(sess
            .npcs
            .definitions
            .contains_key("enemy.challenge_bouncer"));
        assert!(sess.dialogue_graphs.contains_key("dlg.challenge_roadie"));
        assert_eq!(
            sess.dialogue_graphs["dlg.challenge_roadie"]
                .nodes
                .values()
                .filter_map(|n| match &n.kind {
                    DialogueNodeKind::PlayerChoice { choices, .. } => Some(choices.len()),
                    _ => None,
                })
                .next(),
            Some(3)
        );
        assert!(sess.quests.assets.contains_key("quest.challenge_branching"));
        assert!(sess.item_defs.contains_key("item.challenge_keycard"));
        assert!(sess
            .abilities
            .iter()
            .any(|a| a.attack_id == "skill.challenge_chord_nova"));
        assert!(sess
            .triggers
            .triggers
            .contains_key("trg.challenge_pulse"));

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn verify_external_project_vertical_slice_and_ws79_assets_when_env_set() {
        let Ok(proj_str) = std::env::var("RDE_VERIFY_PROJECT_DIR") else {
            return;
        };
        let proj_dir = PathBuf::from(proj_str);
        assert!(proj_dir.is_dir(), "RDE_VERIFY_PROJECT_DIR must exist");

        let ui_name = std::env::var("RDE_WS79_UI_NAME")
            .unwrap_or_else(|_| "WBP_WS79_StageTacticalWindow".into());
        let ev_name = std::env::var("RDE_WS79_EVENT_NAME")
            .unwrap_or_else(|_| "evt.ws79_stage_overdrive".into());
        let bp_name =
            std::env::var("RDE_WS79_BP_NAME").unwrap_or_else(|_| "BP_WS79_StageOverdrive".into());
        let bp_quest = std::env::var("RDE_WS79_QUEST_ID")
            .unwrap_or_else(|_| "quest.soundcheck_politeama_ws79".into());
        let bp_skill = std::env::var("RDE_WS79_SKILL_ID")
            .unwrap_or_else(|_| "skill.authored_overdrive".into());

        // Generate WS79 UI Window (with custom trapezoid HP bar + hover/focus/click/leave widget) & Visual Blueprint via CreationWizardService
        let ui_p = CreationWizardService::create_ui_screen_asset(
            &proj_dir,
            &ui_name,
            UiWizardPreset::CustomInteractiveWindowWithHpGauge,
            "STAGE TACTICAL OVERDRIVE",
            &ev_name,
        )
        .unwrap();
        assert!(ui_p.is_file());

        let (bp_p, bp_g) = CreationWizardService::create_visual_blueprint_behavior(
            &proj_dir,
            &bp_name,
            &ev_name,
            &bp_quest,
            &bp_skill,
        )
        .unwrap();
        assert!(bp_p.is_file());
        assert_eq!(bp_g.nodes.len(), 4);

        // Load full real project in UnifiedGameplaySession (identical code path to PIE & Standalone!)
        let ctx = engine_core::EngineContext::new();
        let sess =
            engine_gameplay::m50_unified_session::UnifiedGameplaySession::load_from_project_dir(
                &proj_dir,
                &ctx,
                false,
            );

        assert!(
            sess.npcs.active_npcs.len() >= 8,
            "Expected >= 8 active authored NPCs/enemies, got {}",
            sess.npcs.active_npcs.len()
        );
        assert!(
            sess.dialogue_graphs.len() >= 5,
            "Expected >= 5 dialogue graphs, got {}",
            sess.dialogue_graphs.len()
        );
        for (did, dg) in &sess.dialogue_graphs {
            let rep = dg.validate();
            assert!(
                rep.unreachable_nodes.is_empty() && rep.missing_targets.is_empty(),
                "Dialogue '{}' failed validation: {:?}",
                did,
                rep
            );
        }
        assert!(
            sess.quests.assets.len() >= 2,
            "Expected >= 2 quest graphs, got {}",
            sess.quests.assets.len()
        );
        for (qid, qg) in &sess.quests.assets {
            let rep = qg.validate();
            assert!(
                rep.is_valid(),
                "Quest '{}' failed validation: {:?}",
                qid,
                rep
            );
        }
        assert!(
            !sess.shops.is_empty(),
            "Expected authored merchant shop definition"
        );
        assert!(
            sess.interactable_specs.len() >= 5,
            "Expected >= 5 authored interactables (doors, pickups, examinables)"
        );
        assert!(
            sess.triggers.triggers.len() >= 3,
            "Expected >= 3 authored triggers"
        );
        assert!(
            !sess.ui.cartography.roads.is_empty() && !sess.ui.cartography.buildings.is_empty(),
            "Expected real GIS roads & building footprints loaded into DragonUI cartography"
        );
    }
}
