//! Mandato 50 (`WS02`, `WS68–WS85`) — Canonical Unified Gameplay & UI Session.
//!
//! Shared identically across:
//! 1. **Dragon Editor Play In Editor (PIE)**
//! 2. **Standalone Game Runtime (`engine_runtime`)**
//!
//! 100% engine-generic (zero game-specific hardcoding): loads UI screens (`Content/UI/*.ui.json`),
//! Design System themes (`Content/UI/Themes/*.theme.json`), protagonist/abilities/items/shops
//! (`Content/Data/`), NPCs (`Content/Data/npcs/*.npc.json`), Dialogue Graphs (`Content/Dialogues/*.dlg.json`),
//! Quest Graphs (`Content/Quests/*.quest.json`), Triggers, and GIS Cartography / NavMesh
//! (`Saved/gis_fused_navmesh.json`) and orchestrates `DragonUiRuntime`, `DragonInteractionController`,
//! `DialogueSessionManager`, `DragonNpcRuntime`, `DragonTargetingSystem`, `DragonQuestRuntime`,
//! `DragonTriggerSystem`, `DragonMapService`, `ShopDefinition`, `GameplayNotificationCenter`,
//! and atomic `UnifiedM50SavePayload` (`F5` QuickSave / `F9` QuickLoad).

use crate::action_combat::{AttackData, HitReaction};
use crate::dialogue::DialogueTree;
use crate::dialogue_graph::{
    CompareOp, CompiledDialogue, DialogueGraph, DialoguePresentationTemplate,
    DialogueRuntimeDirective, DialogueSessionManager, DialogueWorldQuery, EvaluatedChoiceView,
    NarrativeValue, ParticipantKind,
};
use crate::dragon_interaction::{
    DragonInteractionController, InteractableArchetype, InteractionActionExtension,
    InteractionResult, InteractorComponent,
};
use crate::dragon_npc::{
    bake_urban_navmesh_from_gis_json, CanonicalNpcBehavior, DragonNpcRuntime, NpcDefinition,
    NpcRole, NpcRuntimeId,
};
use crate::dragon_quest::{
    CanonicalObjectiveKind, CanonicalQuestState, DragonQuestRuntime, QuestCategory,
    QuestGraphAsset, QuestGraphNodeKind, QuestObjectiveSpec, QuestRewardSpec, WorldMutationRule,
    WorldReactionDirective, WorldStateStore,
};
use crate::dragon_rpg_systems::{
    DragonMapService, GameplayNotificationCategory, GameplayNotificationCenter, ShopDefinition,
    UnifiedM50SavePayload,
};
use crate::dragon_targeting::{
    DragonTargetingSystem, SweptAttackWindow, TargetCandidateInput, TargetEntityKind,
    TargetingProfileAsset,
};
use crate::dragon_triggers::{DragonTriggerSystem, GameplayAction, TriggerFrameSignals};
use crate::economy::Wallet;
use crate::factions_progression::{FactionAttitude, FactionRegistry};
use crate::interaction::{
    InteractableComponent, InteractionCondition, InteractionDefinition, InteractionInputMode,
    InteractionPersistenceDelta, InteractionQueryContext,
};
use crate::items_inventory::{
    EquipmentComponent, InventoryContainer, InventoryPolicy, ItemDefinition, ProjectItemCatalog,
};
use engine_core::camera::Camera;
use engine_core::dragon_input::InputContextKind;
use engine_core::save_system::SaveKind;
use engine_core::world::{Entity, EntityId};
use engine_core::EngineContext;
use engine_physics::dragon_physics::DragonPhysicsWorld;
use engine_physics::BodyKind;
use engine_ui::advanced_system::{
    MapBuildingFootprint, MapMarker, MapMarkerKind, MapPolyline, UiGameplayCommand,
};
use engine_ui::dragon_ui::DragonUiRuntime;
use engine_ui::egui_backend::ProjectedWorldUiItem;
use engine_ui::input_bridge::UiLayerKind;
use engine_ui::screen_templates::{
    build_action_hud_tree, build_inventory_tree, build_main_menu_tree, build_npc_dialogue_tree,
    build_pause_menu_tree, build_quest_journal_tree, build_shop_tree, build_world_map_tree,
    UiScreenWizardParams,
};
use engine_ui::style::ThemeTokens;
use engine_ui::{UiColor, UiRect, UiTree, Widget, WidgetKind};
use engine_world::tiled_navmesh::{TiledNavMesh, TiledNavMeshConfig};
use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

/// Data-driven interactable placement loaded from `Content/Data/interactables.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectInteractableSpec {
    pub actor_id: u64,
    pub entity_name: String,
    pub display_name: String,
    pub archetype: String, // "Door", "Pickup", "Examine", "QuestObject", "Vehicle", "Switch"
    pub position: [f32; 3],
    #[serde(default)]
    pub relative_to_player_start: bool,
    #[serde(default)]
    pub item_id: Option<String>,
    #[serde(default = "default_one_u32")]
    pub quantity: u32,
    #[serde(default)]
    pub required_key_id: Option<String>,
    #[serde(default)]
    pub examine_text: String,
    #[serde(default)]
    pub dialogue_id: Option<String>,
    #[serde(default)]
    pub shop_id: Option<String>,
    #[serde(default)]
    pub quest_id: Option<String>,
    #[serde(default)]
    pub objective_id: Option<String>,
    #[serde(default)]
    pub hold_ms: Option<u32>,
    #[serde(default)]
    pub mesh_primitive: Option<String>,
    #[serde(default)]
    pub material_name: Option<String>,
    #[serde(default = "default_unit_scale")]
    pub scale: [f32; 3],
}

fn default_one_u32() -> u32 {
    1
}
fn default_unit_scale() -> [f32; 3] {
    [1.0, 1.0, 1.0]
}

#[derive(Debug, Clone)]
pub struct FloatingDamageEntry {
    pub world_pos: Vec3,
    pub velocity: Vec3,
    pub amount: i32,
    pub is_critical: bool,
    pub age_s: f32,
    pub duration_s: f32,
}

#[derive(Debug, Clone)]
pub struct AmbientBubbleEntry {
    pub world_pos: Vec3,
    pub speaker: String,
    pub line: String,
    pub remaining_s: f32,
}

#[derive(Debug, Clone, Default)]
struct ActiveDialogueUiState {
    pub session_id: u64,
    pub dialogue_id: String,
    pub speaker: String,
    pub speaker_title: String,
    pub speaker_portrait: String,
    pub player_portrait: String,
    pub full_text: String,
    pub revealed_chars: f32,
    pub chars_per_sec: f32,
    pub choices: Vec<EvaluatedChoiceView>,
    pub selected_choice: usize,
    pub template: DialoguePresentationTemplate,
}

/// World-space Tekken-style combat VFX burst emitted by `UnifiedGameplaySession::tick`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CombatVfxBurst {
    pub preset: String,
    pub position: Vec3,
    pub impact_normal: Vec3,
    pub scale: f32,
    pub intensity: f32,
}

/// Frame output produced by `UnifiedGameplaySession::tick` for the host loop (PIE or Standalone).
#[derive(Debug, Clone, Default)]
pub struct UnifiedSessionFrameOutput {
    pub projected_world_ui: Vec<ProjectedWorldUiItem>,
    pub requested_teleport: Option<(Vec3, f32)>,
    pub requested_player_yaw: Option<f32>,
    pub requested_quit: bool,
    pub player_damage_taken: f32,
    pub audio_cues: Vec<String>,
    pub vfx_cues: Vec<(String, Vec3)>,
    pub combat_vfx_bursts: Vec<CombatVfxBurst>,
    pub hitstop_s: f32,
    pub camera_shake: f32,
    pub player_impulse_vel: Vec3,
    pub player_separation_delta: Vec3,
    pub gameplay_blocked_by_ui: bool,
    pub locomotion_blocked_by_dialogue: bool,
    pub dialogue_camera_focus: Option<(Vec3, Vec3)>,
    pub boss_status: Option<(String, f32, f32, u8)>,
    pub weapon_hud_label: String,
    pub demo_completed: bool,
}

/// External enemy mirror fed by PIE's 3D skeletal animated actors when running alongside `ActionRpgPieState`.
#[derive(Debug, Clone)]
pub struct ExternalCombatantMirror {
    pub id: u64,
    pub entity_id: Option<EntityId>,
    pub name: String,
    pub level: u32,
    pub position: Vec3,
    pub hp: f32,
    pub max_hp: f32,
    pub alive: bool,
    pub is_boss: bool,
}

/// Canonical M50 gameplay + `DragonUI` session shared across Dragon Editor PIE & Standalone (`WS02`, `WS68–WS85`).
pub struct UnifiedGameplaySession {
    pub project_dir: PathBuf,
    pub project_title: String,
    pub protagonist_name: String,
    pub protagonist_subtitle: String,
    pub player_faction: String,
    pub portrait_asset: String,
    pub district_title: String,
    pub street_subtitle: String,

    // Player stats & combat state
    pub player_actor_id: u64,
    pub player_level: u32,
    pub player_xp: u64,
    pub player_xp_to_next: u64,
    pub player_hp: f32,
    pub player_max_hp: f32,
    pub player_hp_trail: f32,
    pub player_shield: f32,
    pub player_energy: f32,
    pub player_max_energy: f32,
    pub player_strength: f32,
    pub player_defense: f32,
    pub player_spawn_origin: Vec3,
    pub last_known_player_pos: Vec3,
    pub last_known_player_yaw_deg: f32,
    pub playtime_s: f64,

    pub abilities: Vec<AttackData>,
    /// First numbered skill after the basic attack(s).
    pub first_skill: usize,
    pub ability_icons: HashMap<String, String>,
    pub ability_cooldowns: HashMap<String, f32>,
    pub active_swept_window: Option<SweptAttackWindow>,
    /// Bound by the renderer after retargeting. Headless sessions have no visual library.
    pub loaded_player_clips: Option<HashSet<String>>,
    pub active_attack_remaining_s: f32,
    pub player_flinch_remaining_s: f32,
    pub player_hit_reaction: engine_animation::combat_reactions::HitReactionController,
    pub player_last_hit_zone: crate::unified_combat::LocalizedHitZone,
    pub player_reaction_seq: u64,
    pub block_started_at_s: f32,
    pub hitstop_remaining_s: f32,
    pub attack_animation: Option<(String, f32)>,
    pub pending_attack_audio: Option<String>,
    pub pending_cast_vfx: Option<CombatVfxBurst>,
    pub combo_hits: u32,
    pub combo_decay_rem_s: f32,
    pub active_ability_banner: Option<(String, String, f32)>,

    // Canonical M50 Subsystems
    pub ui: DragonUiRuntime,
    pub interaction: DragonInteractionController,
    pub dialogues: DialogueSessionManager,
    pub compiled_dialogues: BTreeMap<String, CompiledDialogue>,
    pub dialogue_graphs: BTreeMap<String, DialogueGraph>,
    active_dialogue_ui: Option<ActiveDialogueUiState>,
    pub npcs: DragonNpcRuntime,
    pub navmesh: Option<TiledNavMesh>,
    pub targeting: DragonTargetingSystem,
    pub quests: DragonQuestRuntime,
    pub world_state: WorldStateStore,
    pub triggers: DragonTriggerSystem,
    pub map: DragonMapService,
    pub wallet: Wallet,
    pub item_defs: HashMap<String, ItemDefinition>,
    pub inventory: InventoryContainer,
    pub equipment: EquipmentComponent,
    pub shops: BTreeMap<String, ShopDefinition>,
    pub active_shop_id: Option<String>,
    pub selected_shop_idx: usize,
    pub selected_inventory_slot: usize,
    pub notifications: GameplayNotificationCenter,

    // World entity bindings & projected UI FX
    pub npc_world_entities: HashMap<NpcRuntimeId, EntityId>,
    pub interactable_world_entities: HashMap<u64, EntityId>,
    pub interactable_specs: Vec<ProjectInteractableSpec>,
    pub external_enemies: Vec<ExternalCombatantMirror>,
    pub floating_damage: Vec<FloatingDamageEntry>,
    pub ambient_bubbles: Vec<AmbientBubbleEntry>,
    pub weapons: Vec<crate::weapon_state::WeaponStateMachine>,
    pub active_weapon_idx: usize,
    pub character_registry: crate::character_registry::CharacterRegistryAsset,
    pub skeletal_npcs: crate::skeletal_npc_fleet::SkeletalNpcFleet,
    pub unarmed_combo_step: usize,
    pub kick_combo_step: usize,
    pub weapon_combo_step: usize,
    pub combo_step_window_s: f32,
    pub blocking_active: bool,
    pub dodge_remaining_s: f32,
    pub dodge_clip_tag: String,
    /// Brief invulnerability timer during high-tier special abilities (restored cleanly at recovery end).
    pub ability_invuln_rem_s: f32,
    /// Actual world-space `(base, tip)` of the equipped melee weapon from the skeleton/grip evaluation,
    /// used for real swept weapon trajectory hit detection (never fake forward rays when armed).
    pub last_weapon_base_tip: Option<(Vec3, Vec3)>,
    /// One final-pose sample, consumed once by the gameplay tick.
    pub rendered_strike: Option<(Vec3, Vec3, f32)>,
    pub radial_strike_radius: Option<f32>,
    pub boss_phase: u8,
    pub boss_stagger_rem_s: f32,
    pub boss_intro_triggered: bool,
    pub demo_completed: bool,
    pub possessed_npc_id: Option<u64>,
    buffered_attack_kind: Option<u8>,
    pending_align_yaw: Option<(f32, f32)>,
    pending_teleport: Option<(Vec3, f32)>,
    pending_quit: bool,
    npcs_ground_snapped: bool,
    toast_widget_id: Option<engine_ui::WidgetId>,
}

impl UnifiedGameplaySession {
    /// Returns true if `project_dir` contains data-driven Action RPG / Interactive Framework assets.
    pub fn project_uses_unified_session(project_dir: &Path) -> bool {
        project_dir.join("Content/Data/abilities.json").exists()
            || project_dir.join("Content/Data/protagonist.json").exists()
            || project_dir.join("Content/Quests").exists()
            || project_dir.join("Content/Dialogues").exists()
    }

    pub fn load_from_project_dir(
        project_dir: &Path,
        ctx: &EngineContext,
        show_main_menu_initially: bool,
    ) -> Self {
        let content_dir = project_dir.join("Content");
        let data_dir = content_dir.join("Data");
        let saved_dir = project_dir.join("Saved");

        // 1. Resolve PlayerStart origin from `ctx.world` if already loaded
        let player_spawn_origin = {
            let w = ctx.world.read();
            w.entities
                .values()
                .find(|e| e.class_name == "PlayerStart" || e.tags.contains("PlayerStart"))
                .map(|e| {
                    Vec3::new(
                        e.transform.position.x,
                        (e.transform.position.y - 0.9).max(0.0),
                        e.transform.position.z,
                    )
                })
                .or_else(|| {
                    w.find_by_tag("Player")
                        .into_iter()
                        .next()
                        .map(|e| e.transform.position)
                })
                .unwrap_or(Vec3::ZERO)
        };

        // 2. Protagonist & Progression (`Content/Data/protagonist.json`)
        let mut project_title = project_dir
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("RedDragon Project")
            .to_string();
        if let Some(eproj_path) = std::fs::read_dir(project_dir).ok().and_then(|mut rd| {
            rd.find_map(|e| {
                let p = e.ok()?.path();
                p.to_string_lossy().ends_with(".eproj.json").then_some(p)
            })
        }) {
            if let Ok(eproj_raw) = std::fs::read_to_string(eproj_path) {
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&eproj_raw) {
                    if let Some(n) = v.get("name").and_then(|x| x.as_str()) {
                        project_title = n.to_string();
                    }
                }
            }
        }

        let mut protagonist_name = "Protagonist".to_string();
        let mut protagonist_subtitle = String::new();
        let mut player_faction = "PlayerFaction".to_string();
        let mut portrait_asset = String::new();
        let mut district_title = "Settore Principale".to_string();
        let mut street_subtitle = String::new();
        let mut ability_icons = HashMap::new();
        let mut first_skill = 1;
        let mut player_level = 1u32;
        let mut player_xp = 0u64;
        let mut player_xp_to_next = 100u64;
        let mut player_max_hp = 180.0f32;
        let mut player_hp = 180.0f32;
        let mut player_max_energy = 100.0f32;
        let mut player_energy = 100.0f32;
        let mut player_strength = 22.0f32;
        let mut player_defense = 12.0f32;

        if let Ok(raw) = std::fs::read_to_string(data_dir.join("protagonist.json")) {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) {
                if v.get("dedicated_heavy_attack").and_then(|x| x.as_bool()) == Some(true) {
                    first_skill = 2;
                }
                if let Some(s) = v.get("name").and_then(|x| x.as_str()) {
                    protagonist_name = s.to_string();
                }
                if let Some(s) = v.get("subtitle").and_then(|x| x.as_str()) {
                    protagonist_subtitle = s.to_string();
                }
                if let Some(s) = v.get("faction").and_then(|x| x.as_str()) {
                    player_faction = s.to_string();
                }
                if let Some(s) = v.get("portrait_icon").and_then(|x| x.as_str()) {
                    portrait_asset = s.to_string();
                }
                if let Some(s) = v.get("minimap_title").and_then(|x| x.as_str()) {
                    district_title = s.to_string();
                }
                if let Some(s) = v.get("minimap_subtitle").and_then(|x| x.as_str()) {
                    street_subtitle = s.to_string();
                }
                if let Some(icons) = v.get("skill_icons").and_then(|x| x.as_object()) {
                    for (k, val) in icons {
                        if let Some(ip) = val.as_str() {
                            ability_icons.insert(k.clone(), ip.to_string());
                        }
                    }
                }
                if let Some(prog) = v.get("starting_progression") {
                    player_level = prog.get("level").and_then(|x| x.as_u64()).unwrap_or(1) as u32;
                    player_xp = prog.get("xp").and_then(|x| x.as_u64()).unwrap_or(0);
                    player_xp_to_next = prog
                        .get("xp_to_next")
                        .and_then(|x| x.as_u64())
                        .unwrap_or(100);
                    player_max_hp = prog
                        .get("max_hp")
                        .and_then(|x| x.as_f64())
                        .unwrap_or(180.0) as f32;
                    player_hp = prog
                        .get("hp")
                        .and_then(|x| x.as_f64())
                        .unwrap_or(player_max_hp as f64) as f32;
                    player_max_energy = prog
                        .get("max_energy")
                        .and_then(|x| x.as_f64())
                        .unwrap_or(100.0) as f32;
                    player_energy = prog
                        .get("energy")
                        .and_then(|x| x.as_f64())
                        .unwrap_or(player_max_energy as f64) as f32;
                    player_strength = prog
                        .get("strength")
                        .and_then(|x| x.as_f64())
                        .unwrap_or(22.0) as f32;
                    player_defense = prog
                        .get("defense")
                        .and_then(|x| x.as_f64())
                        .unwrap_or(12.0) as f32;
                }
            }
        }

        // 3. Abilities (`Content/Data/abilities.json`)
        let abilities: Vec<AttackData> = match std::fs::read_to_string(data_dir.join("abilities.json"))
        {
            Ok(s) => match serde_json::from_str(&s) {
                Ok(parsed) => parsed,
                Err(e) => {
                    eprintln!("[UnifiedGameplaySession] Failed to parse abilities.json: {e}");
                    Vec::new()
                }
            },
            Err(_) => Vec::new(),
        };

        // 4. Theme & DragonUiRuntime Screens (`Content/UI/*.ui.json`, `Saved/ui/*.ui.json`, `game.ui.json`)
        let mut theme = ThemeTokens::metal_anime();
        let themes_dir = content_dir.join("UI/Themes");
        if let Ok(entries) = std::fs::read_dir(&themes_dir) {
            for entry in entries.flatten() {
                if entry.path().to_string_lossy().ends_with(".theme.json") {
                    if let Ok(raw) = std::fs::read_to_string(entry.path()) {
                        if let Ok(loaded_theme) = serde_json::from_str::<ThemeTokens>(&raw) {
                            theme = loaded_theme;
                            break;
                        }
                    }
                }
            }
        }

        let special_skills: Vec<&AttackData> = abilities.iter().skip(first_skill).take(4).collect();
        let mut skill_names = [
            "Skill 1".to_string(),
            "Skill 2".to_string(),
            "Skill 3".to_string(),
            "Ultimate".to_string(),
        ];
        let mut skill_icons_arr = [String::new(), String::new(), String::new(), String::new()];
        for (idx, ab) in special_skills.iter().enumerate() {
            skill_names[idx] = ab.display_name.clone();
            if let Some(ic) = ability_icons.get(&ab.attack_id) {
                skill_icons_arr[idx] = ic.clone();
            }
        }

        let wizard_params = UiScreenWizardParams {
            title: project_title.to_uppercase(),
            subtitle: district_title.clone(),
            theme: theme.clone(),
            portrait_asset: portrait_asset.clone(),
            skill_icons: skill_icons_arr,
            skill_names,
            energy_segments: 5,
        };

        let mut ui = DragonUiRuntime::new();
        ui.themes.register_theme(theme.clone());
        let _ = ui.themes.set_active(&theme.name);
        ui.tokens.load_theme(&theme);

        let load_screen_file = |candidates: &[PathBuf]| -> Option<UiTree> {
            for p in candidates {
                if let Ok(raw) = std::fs::read_to_string(p) {
                    if let Ok(tree) = serde_json::from_str::<UiTree>(&raw) {
                        return Some(tree);
                    }
                }
            }
            None
        };

        let mut hud_candidates = Vec::new();
        for dir in [content_dir.join("UI"), saved_dir.join("ui")] {
            if let Ok(rd) = std::fs::read_dir(&dir) {
                for e in rd.flatten() {
                    let p = e.path();
                    let fname = p
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("")
                        .to_lowercase();
                    if fname.ends_with(".ui.json") && fname.contains("hud") {
                        hud_candidates.push(p);
                    }
                }
            }
        }
        hud_candidates.push(project_dir.join("game.ui.json"));

        let mut hud_tree = load_screen_file(&hud_candidates)
            .unwrap_or_else(|| build_action_hud_tree(&wizard_params));

        let existing_toast = hud_tree
            .widgets
            .values()
            .find(|w| w.name == "HUD_Gameplay_Toast")
            .map(|w| w.id);
        let toast_widget_id = if let Some(tid) = existing_toast {
            Some(tid)
        } else if let Some(&root_id) = hud_tree.roots.first() {
            let mut toast_w = Widget::new(
                "HUD_Gameplay_Toast",
                WidgetKind::NotificationToast {
                    title: String::new(),
                    subtitle: String::new(),
                    accent_color: theme.accent,
                },
                UiRect {
                    x: 0.0,
                    y: 26.0,
                    width: 420.0,
                    height: 54.0,
                },
            )
            .with_anchor(engine_ui::Anchor::TopCenter)
            .with_z(45);
            toast_w.visible = false;
            toast_w.style.background = UiColor::rgba(0.06, 0.06, 0.10, 0.94);
            toast_w.style.border_color = theme.accent;
            toast_w.style.border_width = 1.8;
            Some(hud_tree.add_child(root_id, toast_w))
        } else {
            None
        };
        ui.set_hud_tree(hud_tree);

        for (screen_key, stem, fallback_fn) in [
            (
                "MainMenu",
                "WBP_MainMenu.ui.json",
                build_main_menu_tree as fn(&UiScreenWizardParams) -> UiTree,
            ),
            ("Inventory", "WBP_Inventory.ui.json", build_inventory_tree),
            (
                "NpcDialogue",
                "WBP_NpcDialogue.ui.json",
                build_npc_dialogue_tree,
            ),
            (
                "QuestJournal",
                "WBP_QuestJournal.ui.json",
                build_quest_journal_tree,
            ),
            ("Shop", "WBP_Shop.ui.json", build_shop_tree),
            ("WorldMap", "WBP_WorldMap.ui.json", build_world_map_tree),
            ("Pause", "WBP_Pause.ui.json", build_pause_menu_tree),
        ] {
            let tree = load_screen_file(&[
                content_dir.join("UI").join(stem),
                saved_dir.join("ui").join(stem),
            ])
            .unwrap_or_else(|| fallback_fn(&wizard_params));
            ui.register_screen(screen_key, tree);
        }

        if show_main_menu_initially {
            ui.push_layer("MainMenu", UiLayerKind::Menu);
        }

        // 5. Items, Equipment, Wallet & Shops (`Content/Data/items.json`, `Content/Data/shops.json`)
        let item_catalog: ProjectItemCatalog =
            std::fs::read_to_string(data_dir.join("items.json"))
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_else(|| ProjectItemCatalog {
                    schema_version: 1,
                    equipment_slots: ProjectItemCatalog::default_slots(),
                    items: Vec::new(),
                    world_placements: Vec::new(),
                });
        let mut item_defs = HashMap::new();
        for def in &item_catalog.items {
            item_defs.insert(def.id.clone(), def.clone());
        }
        let mut inventory = InventoryContainer::new(
            "player_inventory",
            InventoryPolicy::Combined {
                max_slots: 32,
                max_weight_kg: 120.0,
            },
        );
        for def in &item_catalog.items {
            if def.capabilities.usable {
                let _ = inventory.add_item(def, 2, &item_defs);
                break;
            }
        }
        let equipment = EquipmentComponent::with_slots(if item_catalog.equipment_slots.is_empty() {
            ProjectItemCatalog::default_slots()
        } else {
            item_catalog.equipment_slots.clone()
        });
        let mut wallet = Wallet::default();
        let _ = wallet.credit("credits", 180);

        let mut shops = BTreeMap::new();
        if let Ok(raw_shops) = std::fs::read_to_string(data_dir.join("shops.json")) {
            if let Ok(list) = serde_json::from_str::<Vec<ShopDefinition>>(&raw_shops) {
                for sh in list {
                    shops.insert(sh.shop_id.clone(), sh);
                }
            }
        }

        // 6. GIS Vector Cartography (`DragonMapService`) & `TiledNavMesh` (`Saved/gis_fused_navmesh.json`)
        let mut map = DragonMapService::new();
        map.district_label = district_title.clone();
        map.nearest_street_label = street_subtitle.clone();
        let mut navmesh = None;

        let gis_candidates = [
            saved_dir.join("gis_fused_navmesh.json"),
            project_dir.join("gis_fused_navmesh.json"),
        ];
        for gp in &gis_candidates {
            if gp.is_file() {
                if let Ok(raw_gis) = std::fs::read_to_string(gp) {
                    let _ = map.load_cartography_from_gis_str(&raw_gis);
                }
                let mut nm = TiledNavMesh::new(TiledNavMeshConfig::default());
                if bake_urban_navmesh_from_gis_json(
                    &mut nm,
                    gp,
                    player_spawn_origin,
                    180.0,
                    &[],
                )
                .is_ok()
                {
                    navmesh = Some(nm);
                }
                break;
            }
        }

        let origin_xz = [player_spawn_origin.x, player_spawn_origin.z];
        map.streets.sort_by(|a, b| {
            let da = a
                .points_xz
                .first()
                .map(|p| (p[0] - origin_xz[0]).powi(2) + (p[1] - origin_xz[1]).powi(2))
                .unwrap_or(f32::MAX);
            let db = b
                .points_xz
                .first()
                .map(|p| (p[0] - origin_xz[0]).powi(2) + (p[1] - origin_xz[1]).powi(2))
                .unwrap_or(f32::MAX);
            da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
        });
        map.buildings.sort_by(|a, b| {
            let da =
                (a.center_xz[0] - origin_xz[0]).powi(2) + (a.center_xz[1] - origin_xz[1]).powi(2);
            let db =
                (b.center_xz[0] - origin_xz[0]).powi(2) + (b.center_xz[1] - origin_xz[1]).powi(2);
            da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
        });

        ui.cartography.roads = map
            .streets
            .iter()
            .take(2200)
            .map(|s| MapPolyline {
                points_xz: s.points_xz.clone(),
                width_m: s.width_m,
                is_primary_road: !s.pedestrian,
                street_name: if s.name.is_empty() {
                    None
                } else {
                    Some(s.name.clone())
                },
            })
            .collect();
        ui.cartography.buildings = map
            .buildings
            .iter()
            .take(1200)
            .map(|b| {
                let [cx, cz] = b.center_xz;
                let [hx, hz] = b.half_extents_xz;
                MapBuildingFootprint {
                    polygon_xz: vec![
                        [cx - hx, cz - hz],
                        [cx + hx, cz - hz],
                        [cx + hx, cz + hz],
                        [cx - hx, cz + hz],
                    ],
                    height_m: b.height_m,
                }
            })
            .collect();

        // 7. Dialogue Graphs (`Content/Dialogues/*.dlg.json`)
        let dialogues = DialogueSessionManager::default();
        let mut compiled_dialogues = BTreeMap::new();
        let mut dialogue_graphs = BTreeMap::new();
        let dlg_dir = content_dir.join("Dialogues");
        if let Ok(rd) = std::fs::read_dir(&dlg_dir) {
            for e in rd.flatten() {
                let p = e.path();
                if p.extension().and_then(|s| s.to_str()) == Some("json") {
                    if let Ok(raw) = std::fs::read_to_string(&p) {
                        if let Ok(g) = serde_json::from_str::<DialogueGraph>(&raw) {
                            let comp = g.compile();
                            compiled_dialogues.insert(g.id.clone(), comp);
                            dialogue_graphs.insert(g.id.clone(), g);
                        } else if let Ok(legacy) = serde_json::from_str::<DialogueTree>(&raw) {
                            let (g, _) = legacy.to_dialogue_graph();
                            let comp = g.compile();
                            compiled_dialogues.insert(g.id.clone(), comp);
                            dialogue_graphs.insert(g.id.clone(), g);
                        }
                    }
                }
            }
        }

        // 8. Quest Graphs (`Content/Quests/*.quest.json` + legacy `Content/Data/quest_*.json` + `world_mutations.json`)
        let mut quests = DragonQuestRuntime::new();
        let mut world_state = WorldStateStore::default();
        if let Ok(raw_wm) = std::fs::read_to_string(data_dir.join("world_mutations.json")) {
            if let Ok(rules) = serde_json::from_str::<Vec<WorldMutationRule>>(&raw_wm) {
                world_state.rules = rules;
            }
        }
        let quests_dir = content_dir.join("Quests");
        if let Ok(rd) = std::fs::read_dir(&quests_dir) {
            for e in rd.flatten() {
                let p = e.path();
                if p.extension().and_then(|s| s.to_str()) == Some("json") {
                    if let Ok(raw) = std::fs::read_to_string(&p) {
                        if let Ok(qg) = serde_json::from_str::<QuestGraphAsset>(&raw) {
                            quests.register_quest(qg);
                        }
                    }
                }
            }
        }
        if let Ok(rd) = std::fs::read_dir(&data_dir) {
            for e in rd.flatten() {
                let p = e.path();
                let fname = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
                if fname.starts_with("quest_") && fname.ends_with(".json") {
                    if let Ok(raw) = std::fs::read_to_string(&p) {
                        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) {
                            let qid = v
                                .get("quest_id")
                                .and_then(|x| x.as_str())
                                .unwrap_or("quest.main");
                            if !quests.assets.contains_key(qid) {
                                let title = v
                                    .get("title")
                                    .and_then(|x| x.as_str())
                                    .unwrap_or("Main Quest");
                                let mut qg = QuestGraphAsset::new(qid, title);
                                qg.category = QuestCategory::MainQuest;
                                qg.start_node = 1;
                                qg.add_node(
                                    1,
                                    QuestGraphNodeKind::Start { next: Some(2) },
                                    [60.0, 120.0],
                                );
                                let req_kills = v
                                    .get("objectives")
                                    .and_then(|o| o.as_array())
                                    .and_then(|a| a.first())
                                    .and_then(|o| o.get("required_kills"))
                                    .and_then(|x| x.as_u64())
                                    .unwrap_or(5) as u32;
                                let desc = v
                                    .get("objectives")
                                    .and_then(|o| o.as_array())
                                    .and_then(|a| a.first())
                                    .and_then(|o| o.get("desc"))
                                    .and_then(|x| x.as_str())
                                    .unwrap_or("Defeat hostile squad");
                                qg.add_node(
                                    2,
                                    QuestGraphNodeKind::Objective {
                                        objective: QuestObjectiveSpec {
                                            objective_id: "defeat_squad".into(),
                                            kind: CanonicalObjectiveKind::DefeatEnemy,
                                            target_key: "*".into(),
                                            description: desc.into(),
                                            required_count: req_kills.max(1),
                                            current_count: 0,
                                            optional: false,
                                            hidden: false,
                                            assigned_npc_id: None,
                                            marker_pos: Some([
                                                player_spawn_origin.x,
                                                player_spawn_origin.y,
                                                player_spawn_origin.z - 14.0,
                                            ]),
                                            marker_radius_m: 12.0,
                                            timeout_s: None,
                                            elapsed_s: 0.0,
                                            extra_condition: Default::default(),
                                        },
                                        next: Some(3),
                                    },
                                    [300.0, 120.0],
                                );
                                let xp = v
                                    .get("rewards")
                                    .and_then(|r| r.get("xp"))
                                    .and_then(|x| x.as_u64())
                                    .unwrap_or(250);
                                let mut rewards = vec![QuestRewardSpec::Experience(xp)];
                                if let Some(item_id) = v
                                    .get("rewards")
                                    .and_then(|r| r.get("item_id"))
                                    .and_then(|x| x.as_str())
                                {
                                    rewards.push(QuestRewardSpec::Item {
                                        item_id: item_id.into(),
                                        quantity: 1,
                                    });
                                }
                                qg.add_node(
                                    3,
                                    QuestGraphNodeKind::Reward {
                                        transaction_id: format!("{qid}::completion_reward"),
                                        rewards,
                                        next: Some(4),
                                    },
                                    [560.0, 120.0],
                                );
                                qg.add_node(4, QuestGraphNodeKind::Success, [800.0, 120.0]);
                                quests.register_quest(qg);
                            }
                        }
                    }
                }
            }
        }

        let has_quest_start_in_dialogue = dialogue_graphs.values().any(|g| {
            g.nodes.values().any(|n| {
                matches!(
                    n.kind,
                    crate::dialogue_graph::DialogueNodeKind::StartQuest { .. }
                )
            })
        });
        if !has_quest_start_in_dialogue {
            if let Some(qid) = quests.assets.keys().next().cloned() {
                let _ = quests.start_quest(
                    &qid,
                    &DialogueWorldQuery::default(),
                    &dialogues.memory,
                );
            }
        }

        // 9. NPCs & Hostile Archetypes (`Content/Data/npcs/*.npc.json` + `Content/Data/enemies_*.json`)
        let mut npcs = DragonNpcRuntime::new();
        let mut interaction = DragonInteractionController::new();
        let mut next_interact_actor_id = 5000u64;

        if let Ok(f_raw) = std::fs::read_to_string(data_dir.join("factions.json")) {
            if let Ok(reg) = serde_json::from_str::<FactionRegistry>(&f_raw) {
                npcs.social.registry = reg;
            } else if let Ok(fv) = serde_json::from_str::<serde_json::Value>(&f_raw) {
                if let Some(arr) = fv.get("relations").and_then(|x| x.as_array()) {
                    for rel in arr {
                        if let (Some(a), Some(b), Some(att)) = (
                            rel.get("a").and_then(|x| x.as_str()),
                            rel.get("b").and_then(|x| x.as_str()),
                            rel.get("attitude").and_then(|x| x.as_str()),
                        ) {
                            let parsed = if att.eq_ignore_ascii_case("hostile") {
                                FactionAttitude::Hostile
                            } else if att.eq_ignore_ascii_case("friendly") {
                                FactionAttitude::Friendly
                            } else if att.eq_ignore_ascii_case("allied") {
                                FactionAttitude::Allied
                            } else {
                                FactionAttitude::Neutral
                            };
                            npcs.social.registry.set_relation(a, b, parsed, true);
                        }
                    }
                }
            }
        }

        let npcs_dir = data_dir.join("npcs");
        let mut authored_npc_ids = Vec::new();
        if let Ok(rd) = std::fs::read_dir(&npcs_dir) {
            for e in rd.flatten() {
                let p = e.path();
                if p.extension().and_then(|s| s.to_str()) == Some("json") {
                    if let Ok(raw) = std::fs::read_to_string(&p) {
                        if let Ok(mut def) = serde_json::from_str::<NpcDefinition>(&raw) {
                            if def.description.contains("[relative_player_start]") {
                                def.spawn.spawn_position[0] += player_spawn_origin.x;
                                def.spawn.spawn_position[1] += player_spawn_origin.y;
                                def.spawn.spawn_position[2] += player_spawn_origin.z;
                            }
                            let pid = def.persistent_id.clone();
                            npcs.register_definition(def);
                            authored_npc_ids.push(pid);
                        }
                    }
                }
            }
        }

        if let Ok(rd) = std::fs::read_dir(&data_dir) {
            for e in rd.flatten() {
                let p = e.path();
                let fname = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
                if fname.starts_with("enemies_") && fname.ends_with(".json") {
                    if let Ok(raw) = std::fs::read_to_string(&p) {
                        let _ = npcs.import_archetype_bundle_json(&raw);
                    }
                }
            }
        }

        for pid in &authored_npc_ids {
            if let Ok(rid) = npcs.spawn_from_definition(pid, None, None) {
                if let Some(inst) = npcs.active_npcs.get(&rid) {
                    if matches!(
                        inst.def.role,
                        NpcRole::Friendly | NpcRole::QuestGiver | NpcRole::Merchant | NpcRole::Ambient
                    ) {
                        if let Some(ref dlg_id) = inst.def.dialogue_id {
                            let (comp, exts) = DragonInteractionController::build_npc_interactable(
                                rid,
                                &inst.def.display_name,
                                inst.position,
                                dlg_id.clone(),
                                inst.def.shop_id.clone(),
                            );
                            interaction.register_interactable(
                                if inst.def.shop_id.is_some() {
                                    InteractableArchetype::Shop
                                } else {
                                    InteractableArchetype::Npc
                                },
                                comp,
                                None,
                                exts,
                            );
                        }
                    }
                }
            }
        }

        let has_hostile_spawned = npcs
            .active_npcs
            .values()
            .any(|n| matches!(n.def.role, NpcRole::Hostile | NpcRole::Boss));
        if !has_hostile_spawned {
            let hostile_defs: Vec<String> = npcs
                .definitions
                .values()
                .filter(|d| matches!(d.role, NpcRole::Hostile | NpcRole::Boss))
                .map(|d| d.persistent_id.clone())
                .collect();
            for (idx, h_pid) in hostile_defs.iter().take(5).enumerate() {
                let angle = (idx as f32) * 0.65 - 1.3;
                let dist = 12.0 + (idx as f32 % 2.0) * 3.5;
                let pos = player_spawn_origin
                    + Vec3::new(angle.sin() * dist, 0.0, -dist.cos().abs() * dist);
                let _ = npcs.spawn_from_definition(h_pid, Some(pos), None);
            }
        }

        // 10. World Item Placements (`items.json`) + `Content/Data/interactables.json`
        for wp in &item_catalog.world_placements {
            next_interact_actor_id += 1;
            let base = if wp.relative_to_player_start {
                player_spawn_origin
            } else {
                Vec3::ZERO
            };
            let pos = base + Vec3::from_array(wp.position);
            let item_label = item_defs
                .get(&wp.item_def_id)
                .map(|d| d.name.clone())
                .unwrap_or_else(|| wp.entity_name.clone());
            let (comp, exts) = DragonInteractionController::build_item_pickup(
                next_interact_actor_id,
                &item_label,
                pos,
                &wp.item_def_id,
                wp.quantity.max(1),
                format!("{} — Oggetto equipaggiabile/utilizzabile.", item_label),
                None,
            );
            interaction.register_interactable(InteractableArchetype::ItemPickup, comp, None, exts);
        }

        let mut interactable_specs: Vec<ProjectInteractableSpec> =
            std::fs::read_to_string(data_dir.join("interactables.json"))
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_default();
        for spec in &mut interactable_specs {
            if spec.relative_to_player_start {
                spec.position[0] += player_spawn_origin.x;
                spec.position[1] += player_spawn_origin.y;
                spec.position[2] += player_spawn_origin.z;
                spec.relative_to_player_start = false;
            }
            let pos = Vec3::from_array(spec.position);
            match spec.archetype.as_str() {
                "Door" => {
                    let key_id = spec
                        .required_key_id
                        .clone()
                        .unwrap_or_else(|| "key.default".into());
                    let q_notify = spec.quest_id.clone().zip(spec.objective_id.clone());
                    let (comp, exts) = DragonInteractionController::build_key_locked_door(
                        spec.actor_id,
                        &spec.display_name,
                        pos,
                        key_id,
                        if spec.examine_text.is_empty() {
                            "Porta chiusa a chiave.".to_string()
                        } else {
                            spec.examine_text.clone()
                        },
                        q_notify,
                    );
                    interaction.register_interactable(InteractableArchetype::Door, comp, None, exts);
                }
                "Pickup" => {
                    let iid = spec.item_id.clone().unwrap_or_default();
                    let (comp, exts) = DragonInteractionController::build_item_pickup(
                        spec.actor_id,
                        &spec.display_name,
                        pos,
                        iid,
                        spec.quantity.max(1),
                        if spec.examine_text.is_empty() {
                            spec.display_name.clone()
                        } else {
                            spec.examine_text.clone()
                        },
                        spec.hold_ms,
                    );
                    interaction.register_interactable(
                        InteractableArchetype::ItemPickup,
                        comp,
                        None,
                        exts,
                    );
                }
                _ => {
                    let mut comp =
                        InteractableComponent::new(spec.actor_id, &spec.display_name, pos, 2.8);
                    comp.actions.push(InteractionDefinition {
                        action_id: "examine".into(),
                        display_label: "Esamina".into(),
                        input_mode: InteractionInputMode::SinglePress,
                        priority: 15,
                        visibility_condition: InteractionCondition::MaxDistance(3.0),
                        availability_condition: InteractionCondition::MaxDistance(3.0),
                        duration_s: 0.0,
                        cooldown_s: 0.2,
                        audio_event: None,
                        vfx_event: None,
                        animation_tag: None,
                    });
                    let mut results = vec![InteractionResult::ShowMessage {
                        speaker: Some(spec.display_name.clone()),
                        text: spec.examine_text.clone(),
                    }];
                    if let (Some(qid), Some(oid)) = (&spec.quest_id, &spec.objective_id) {
                        results.push(InteractionResult::AdvanceQuestObjective {
                            quest_id: qid.clone(),
                            objective_id: oid.clone(),
                            delta: 1,
                        });
                    }
                    let ext = InteractionActionExtension {
                        action_id: "examine".into(),
                        input_action: "Interact".into(),
                        on_complete: results,
                        icon_tag: "examine".into(),
                        ..Default::default()
                    };
                    interaction.register_interactable(
                        InteractableArchetype::ExaminableObject,
                        comp,
                        None,
                        vec![ext],
                    );
                }
            }
        }

        // 11. Triggers (`World` entities + optional `Content/Data/triggers.json`)
        let mut triggers = DragonTriggerSystem::new();
        {
            let w = ctx.world.read();
            triggers.sync_world_trigger_volumes(&w);
        }
        if let Ok(raw_tr) = std::fs::read_to_string(data_dir.join("triggers.json")) {
            if let Ok(list) =
                serde_json::from_str::<Vec<crate::dragon_triggers::TriggerDefinition>>(&raw_tr)
            {
                for mut td in list {
                    match &mut td.kind {
                        crate::dragon_triggers::TriggerKind::Enter { center, .. }
                        | crate::dragon_triggers::TriggerKind::Exit { center, .. }
                        | crate::dragon_triggers::TriggerKind::Stay { center, .. } => {
                            center[0] += player_spawn_origin.x;
                            center[1] += player_spawn_origin.y;
                            center[2] += player_spawn_origin.z;
                        }
                        crate::dragon_triggers::TriggerKind::Distance { target_pos, .. } => {
                            target_pos[0] += player_spawn_origin.x;
                            target_pos[1] += player_spawn_origin.y;
                            target_pos[2] += player_spawn_origin.z;
                        }
                        _ => {}
                    }
                    triggers.register_trigger(td);
                }
            }
        }

        // Load generic equippable weapons (`Content/Data/weapons/*.weapon.json`, fallback `Content/Data/weapon_socket.json`)
        let mut weapons = Vec::new();
        let weapons_dir = data_dir.join("weapons");
        if let Ok(entries) = std::fs::read_dir(&weapons_dir) {
            let mut paths: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.to_string_lossy().ends_with(".weapon.json"))
                .collect();
            paths.sort();
            for p in paths {
                if let Ok(raw) = std::fs::read_to_string(&p) {
                    if let Ok(spec) = serde_json::from_str::<crate::weapon_state::WeaponAuthoringSpec>(&raw) {
                        let (init_state, wpos) = if let Some(wp) = spec.initial_world_position {
                            (
                                crate::weapon_state::WeaponLifecycleState::World,
                                player_spawn_origin + Vec3::from_array(wp),
                            )
                        } else {
                            (
                                crate::weapon_state::WeaponLifecycleState::Holstered,
                                player_spawn_origin + Vec3::new(0.85, 0.20, 1.25),
                            )
                        };
                        weapons.push(crate::weapon_state::WeaponStateMachine::new(spec, init_state, wpos));
                    }
                }
            }
        }
        if weapons.is_empty() {
            if let Ok(raw) = std::fs::read_to_string(data_dir.join("weapon_socket.json")) {
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) {
                    if let Some(ename) = v.get("entity_name").and_then(|x| x.as_str()) {
                        let scale = v.get("scale").and_then(|x| x.as_f64()).unwrap_or(1.0) as f32;
                        let parse_v3 = |key: &str, def: [f32; 3]| -> [f32; 3] {
                            v.get(key)
                                .and_then(|a| a.as_array())
                                .filter(|a| a.len() == 3)
                                .map(|a| {
                                    [
                                        a[0].as_f64().unwrap_or(0.0) as f32,
                                        a[1].as_f64().unwrap_or(0.0) as f32,
                                        a[2].as_f64().unwrap_or(0.0) as f32,
                                    ]
                                })
                                .unwrap_or(def)
                        };
                        let spec = crate::weapon_state::WeaponAuthoringSpec {
                            weapon_id: "wpn_primary".into(),
                            item_id: "item.primary_weapon".into(),
                            entity_name: ename.to_string(),
                            display_name: ename.replace('_', " "),
                            mesh_name: None,
                            material_name: None,
                            back_socket: crate::weapon_state::WeaponSocketBinding {
                                bone_name: v
                                    .get("holster_bone")
                                    .and_then(|x| x.as_str())
                                    .unwrap_or("Spine2")
                                    .into(),
                                local_offset: parse_v3("holster_offset", [0.02, -0.08, -0.22]),
                                local_euler_deg: parse_v3("holster_euler_deg", [0.0, 180.0, 32.0]),
                                scale,
                            },
                            right_hand_socket: crate::weapon_state::WeaponSocketBinding {
                                bone_name: v
                                    .get("hand_bone")
                                    .and_then(|x| x.as_str())
                                    .unwrap_or("RightHand")
                                    .into(),
                                local_offset: parse_v3("hand_offset", [0.0, 0.04, 0.14]),
                                local_euler_deg: parse_v3("hand_euler_deg", [85.0, 15.0, -25.0]),
                                scale,
                            },
                            left_hand_grip_local_offset: [0.0, 0.44, -0.01],
                            left_elbow_pole_hint: [-0.34, -0.26, -0.22],
                            two_handed_grip: true,
                            supports_instrument_play: true,
                            pickup_radius_m: 2.35,
                            world_collider_half_extents: [0.24, 0.08, 0.54],
                            attack_reach_m: 2.35,
                            base_damage: 36.0,
                            pickup_clip: "WeaponPickup".into(),
                            draw_clip: "WeaponDraw".into(),
                            sheathe_clip: "WeaponSheathe".into(),
                            play_clip_primary: "GuitarPlaying".into(),
                            play_clip_solo: "GuitarPlayingSolo".into(),
                            initial_world_position: None,
                            initial_world_euler_deg: None,
                            grip_profiles: Default::default(),
                        };
                        weapons.push(crate::weapon_state::WeaponStateMachine::new(
                            spec,
                            crate::weapon_state::WeaponLifecycleState::Holstered,
                            player_spawn_origin + Vec3::new(0.85, 0.20, 1.25),
                        ));
                    }
                }
            }
        }

        let character_registry =
            crate::character_registry::CharacterRegistryAsset::load_from_project_dir(project_dir);

        let mut sess = Self {
            project_dir: project_dir.to_path_buf(),
            project_title,
            protagonist_name,
            protagonist_subtitle,
            player_faction,
            portrait_asset,
            district_title,
            street_subtitle,
            player_actor_id: 1,
            player_level,
            player_xp,
            player_xp_to_next,
            player_hp,
            player_max_hp,
            player_hp_trail: player_hp,
            player_shield: 0.0,
            player_energy,
            player_max_energy,
            player_strength,
            player_defense,
            player_spawn_origin,
            last_known_player_pos: player_spawn_origin,
            last_known_player_yaw_deg: 0.0,
            playtime_s: 0.0,
            abilities,
            ability_icons,
            first_skill,
            ability_cooldowns: HashMap::new(),
            active_swept_window: None,
            loaded_player_clips: None,
            active_attack_remaining_s: 0.0,
            player_flinch_remaining_s: 0.0,
            player_hit_reaction: engine_animation::combat_reactions::HitReactionController::default(),
            player_last_hit_zone: crate::unified_combat::LocalizedHitZone::Torso,
            player_reaction_seq: 0,
            block_started_at_s: -10.0,
            hitstop_remaining_s: 0.0,
            attack_animation: None,
            pending_attack_audio: None,
            pending_cast_vfx: None,
            combo_hits: 0,
            combo_decay_rem_s: 0.0,
            active_ability_banner: None,
            ui,
            interaction,
            dialogues,
            compiled_dialogues,
            dialogue_graphs,
            active_dialogue_ui: None,
            npcs,
            navmesh,
            targeting: DragonTargetingSystem::new(TargetingProfileAsset::default()),
            quests,
            world_state,
            triggers,
            map,
            wallet,
            item_defs,
            inventory,
            equipment,
            shops,
            active_shop_id: None,
            selected_shop_idx: 0,
            selected_inventory_slot: 0,
            notifications: GameplayNotificationCenter::new(3),
            npc_world_entities: HashMap::new(),
            interactable_world_entities: HashMap::new(),
            interactable_specs,
            external_enemies: Vec::new(),
            floating_damage: Vec::new(),
            ambient_bubbles: Vec::new(),
            weapons,
            active_weapon_idx: 0,
            character_registry,
            skeletal_npcs: crate::skeletal_npc_fleet::SkeletalNpcFleet::default(),
            unarmed_combo_step: 0,
            kick_combo_step: 0,
            weapon_combo_step: 0,
            combo_step_window_s: 0.0,
            blocking_active: false,
            dodge_remaining_s: 0.0,
            dodge_clip_tag: "Dodge".into(),
            ability_invuln_rem_s: 0.0,
            last_weapon_base_tip: None,
            rendered_strike: None,
            radial_strike_radius: None,
            boss_phase: 1,
            boss_stagger_rem_s: 0.0,
            boss_intro_triggered: false,
            demo_completed: false,
            possessed_npc_id: None,
            buffered_attack_kind: None,
            pending_align_yaw: None,
            pending_teleport: None,
            pending_quit: false,
            npcs_ground_snapped: false,
            toast_widget_id,
        };
        sess.sync_all_ui_bindings();
        sess
    }

    /// Ensures every friendly NPC, merchant, door, pickup, and (in Standalone) hostile enemy
    /// has a visible 3D `Entity` in `ctx.world` and a collider in `DragonPhysicsWorld`.
    pub fn ensure_world_entities_spawned(
        &mut self,
        ctx: &EngineContext,
        mut physics: Option<&mut DragonPhysicsWorld>,
        spawn_hostile_proxies: bool,
    ) {
        let npc_list: Vec<(NpcRuntimeId, String, String, String, NpcRole, Vec3, f32, bool)> = self
            .npcs
            .active_npcs
            .values()
            .map(|n| {
                (
                    n.runtime_id,
                    n.def.persistent_id.clone(),
                    n.def.model_asset.clone(),
                    n.def.display_name.clone(),
                    n.def.role,
                    n.position,
                    n.yaw_deg,
                    n.alive,
                )
            })
            .collect();

        for (rid, pid, model_asset, name, role, mut pos, yaw_deg, alive) in npc_list {
            if !alive {
                continue;
            }
            if matches!(role, NpcRole::Hostile | NpcRole::Boss) && !spawn_hostile_proxies {
                continue;
            }
            if self.npc_world_entities.contains_key(&rid) {
                continue;
            }

            if let Some(phys) = physics.as_deref_mut() {
                if let Some(hit) = phys.raycast(pos + Vec3::Y * 2.5, Vec3::NEG_Y, 6.0) {
                    if (hit.point.y - pos.y).abs() <= 2.5 {
                        pos.y = hit.point.y;
                        if let Some(inst) = self.npcs.active_npcs.get_mut(&rid) {
                            inst.position.y = hit.point.y;
                            inst.home_position.y = hit.point.y;
                        }
                    }
                }
            }

            let reg_entry = self.character_registry.get(&pid);
            let target_h = reg_entry
                .map(|r| r.target_height_m)
                .unwrap_or(if role == NpcRole::Boss { 2.04 } else { 1.80 });
            let resolved_glb = crate::skeletal_npc_fleet::SkeletalNpcFleet::resolve_model_path(
                &self.project_dir,
                &model_asset,
                &self.character_registry,
                &pid,
            );
            let spawned_skel_eid = resolved_glb.and_then(|path| {
                let skin_profile = reg_entry.or_else(|| {
                    self.character_registry.entries.iter().find(|entry| {
                        entry.available && entry.model_asset.as_deref()
                            .is_some_and(|asset| path.ends_with(asset))
                    })
                });
                let tpl_key = self.skeletal_npcs.ensure_template_with_skin_profile(
                    &self.project_dir, &path, ctx,
                    skin_profile.map_or(0, |entry| entry.skin_smoothing_passes),
                )?;
                let inst_snap = self.npcs.active_npcs.get(&rid)?.clone();
                self.skeletal_npcs
                    .spawn_skeletal_npc(&inst_snap, &tpl_key, target_h, pos.y, ctx)
            });

            let eid = if let Some(skel_id) = spawned_skel_eid {
                skel_id
            } else {
                let mut world = ctx.world.write();
                let safe_actor_name = format!("NPC_{}_{}", rid, name.replace(' ', "_"));
                let existing = world.find_by_name(&safe_actor_name).map(|e| e.id);
                if let Some(id) = existing {
                    id
                } else {
                    let mut e = Entity::new(safe_actor_name);
                    e.class_name = "CharacterActor".into();
                    e.persistent = false;
                    e.tags.insert("M50DynamicActor".into());
                    e.tags.insert(
                        match role {
                            NpcRole::Hostile | NpcRole::Boss => "Enemy",
                            NpcRole::Merchant => "Merchant",
                            _ => "FriendlyNPC",
                        }
                        .into(),
                    );
                    e.transform.position = pos + Vec3::Y * 0.9;
                    e.transform.rotation = Quat::from_rotation_y(yaw_deg.to_radians());
                    e.transform.scale = if role == NpcRole::Boss {
                        Vec3::new(0.85, 1.95, 0.85)
                    } else {
                        Vec3::new(0.68, 1.75, 0.68)
                    };
                    e.mesh = Some("cylinder".into());
                    e.material = Some(
                        match role {
                            NpcRole::Boss => "mat_iron_dark",
                            NpcRole::Hostile => "plastic",
                            NpcRole::Merchant => "structural_steel",
                            _ => "wood_hard",
                        }
                        .into(),
                    );
                    world.spawn(e)
                }
            };
            self.npc_world_entities.insert(rid, eid);
            if let Some(inst) = self.npcs.active_npcs.get_mut(&rid) {
                inst.physics_entity = Some(eid);
            }
        }

        let mut world = ctx.world.write();

        for spec in &self.interactable_specs {
            if self.interactable_world_entities.contains_key(&spec.actor_id) {
                continue;
            }
            let existing = world.find_by_name(&spec.entity_name).map(|e| e.id);
            let eid = if let Some(id) = existing {
                id
            } else {
                let mut e = Entity::new(spec.entity_name.clone());
                e.class_name = format!("{}Actor", spec.archetype);
                e.persistent = false;
                e.tags.insert("M50DynamicActor".into());
                e.tags.insert("Interactable".into());
                let pos = Vec3::from_array(spec.position);
                let scale = Vec3::from_array(spec.scale);
                e.transform.position = pos + Vec3::Y * (scale.y * 0.5);
                e.transform.scale = scale;
                e.mesh = Some(
                    spec.mesh_primitive
                        .clone()
                        .unwrap_or_else(|| "cube".into()),
                );
                e.material = Some(
                    spec.material_name
                        .clone()
                        .unwrap_or_else(|| "structural_steel".into()),
                );
                world.spawn(e)
            };
            self.interactable_world_entities.insert(spec.actor_id, eid);
            self.interaction.physics_entities.insert(spec.actor_id, eid);
            self.interaction.entity_to_actor.insert(eid, spec.actor_id);

            if spec.archetype == "Door" {
                if let Some(pw) = physics.as_deref_mut() {
                    if !pw.has_body(eid) {
                        let scale = Vec3::from_array(spec.scale);
                        let pos = Vec3::from_array(spec.position) + Vec3::Y * (scale.y * 0.5);
                        pw.add_mesh_aabb_collider(
                            eid,
                            pos,
                            Quat::IDENTITY,
                            scale,
                            engine_core::mesh::Aabb {
                                min: -Vec3::splat(0.5),
                                max: Vec3::splat(0.5),
                            },
                            BodyKind::Static,
                        );
                    }
                }
            }
        }

        // Ensure world-placed equippable weapons (`WS46`–`WS59`) exist as 3D entities in `ctx.world`
        for wsm in &self.weapons {
            if world.find_by_name(&wsm.spec.entity_name).is_none() {
                if let Some(ref mesh_n) = wsm.spec.mesh_name {
                    let mut we = Entity::new(wsm.spec.entity_name.clone());
                    we.transform.position = wsm.world_position;
                    we.transform.rotation = wsm.world_rotation;
                    we.transform.scale = if mesh_n == "cube" {
                        Vec3::new(0.08, 1.25, 0.08)
                    } else {
                        Vec3::splat(wsm.spec.right_hand_socket.scale)
                    };
                    we.class_name = "WeaponPickup".into();
                    we.tags.insert("Weapon".into());
                    we.tags.insert("NoCollision".into());
                    we.mesh = Some(mesh_n.clone());
                    we.material = Some(
                        wsm.spec
                            .material_name
                            .clone()
                            .unwrap_or_else(|| "metal".into()),
                    );
                    world.spawn(we);
                }
            }
        }
    }

    /// Non-destructive live asset hot-reload during PIE (`WS83`).
    pub fn reload_asset_file(&mut self, changed_path: &Path) -> Result<String, String> {
        let raw = std::fs::read_to_string(changed_path).map_err(|e| e.to_string())?;
        let fname = changed_path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("");
        let lower = fname.to_lowercase();

        if lower.ends_with(".theme.json") {
            let theme: ThemeTokens = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
            let tname = theme.name.clone();
            self.ui.themes.register_theme(theme);
            self.ui.switch_theme(&tname);
            return Ok(format!("Hot-reloaded UI Theme '{tname}'"));
        }
        if lower.ends_with(".ui.json") {
            let tree: UiTree = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
            if lower.contains("hud") {
                self.ui.set_hud_tree(tree);
                self.toast_widget_id = self
                    .ui
                    .tree
                    .widgets
                    .values()
                    .find(|w| w.name == "HUD_Gameplay_Toast")
                    .map(|w| w.id);
                self.sync_all_ui_bindings();
                return Ok(format!("Hot-reloaded HUD '{fname}'"));
            }
            let screen_key = if lower.contains("mainmenu") {
                "MainMenu"
            } else if lower.contains("inventory") {
                "Inventory"
            } else if lower.contains("dialogue") {
                "NpcDialogue"
            } else if lower.contains("quest") {
                "QuestJournal"
            } else if lower.contains("shop") {
                "Shop"
            } else if lower.contains("map") {
                "WorldMap"
            } else if lower.contains("pause") {
                "Pause"
            } else {
                fname.trim_end_matches(".ui.json")
            };
            self.ui.register_screen(screen_key, tree);
            self.sync_all_ui_bindings();
            return Ok(format!("Hot-reloaded UI Screen '{screen_key}'"));
        }
        if lower.ends_with(".dlg.json") {
            let g: DialogueGraph = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
            let did = g.id.clone();
            self.compiled_dialogues.insert(did.clone(), g.compile());
            self.dialogue_graphs.insert(did.clone(), g);
            return Ok(format!("Hot-reloaded DialogueGraph '{did}'"));
        }
        if lower.ends_with(".quest.json") {
            let qg: QuestGraphAsset = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
            let qid = qg.quest_id.clone();
            self.quests.assets.insert(qid.clone(), qg);
            self.sync_all_ui_bindings();
            return Ok(format!("Hot-reloaded QuestGraph '{qid}'"));
        }
        if lower.ends_with(".npc.json") {
            let def: NpcDefinition = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
            let pid = def.persistent_id.clone();
            for inst in self.npcs.active_npcs.values_mut() {
                if inst.def.persistent_id == pid {
                    inst.def.display_name = def.display_name.clone();
                    inst.def.stats = def.stats.clone();
                    inst.def.dialogue_id = def.dialogue_id.clone();
                    inst.def.shop_id = def.shop_id.clone();
                }
            }
            self.npcs.register_definition(def);
            return Ok(format!("Hot-reloaded NpcDefinition '{pid}'"));
        }
        if lower == "abilities.json" {
            let list: Vec<AttackData> = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
            self.abilities = list;
            self.sync_all_ui_bindings();
            return Ok("Hot-reloaded abilities.json".into());
        }
        if lower == "items.json" {
            let cat: ProjectItemCatalog = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
            for d in cat.items {
                self.item_defs.insert(d.id.clone(), d);
            }
            self.sync_all_ui_bindings();
            return Ok("Hot-reloaded items.json".into());
        }
        if lower == "shops.json" {
            let list: Vec<ShopDefinition> =
                serde_json::from_str(&raw).map_err(|e| e.to_string())?;
            for sh in list {
                self.shops.insert(sh.shop_id.clone(), sh);
            }
            self.sync_all_ui_bindings();
            return Ok("Hot-reloaded shops.json".into());
        }
        Err(format!("Unsupported hot-reload file '{fname}'"))
    }

    pub fn build_world_query(&self) -> DialogueWorldQuery {
        let mut q = DialogueWorldQuery::default();
        q.player_level = self.player_level as i64;
        q.player_faction = self.player_faction.clone();
        q.player_pos = self.last_known_player_pos;
        for inst in &self.inventory.items {
            *q.inventory_counts.entry(inst.def_id.clone()).or_insert(0) += inst.quantity as i64;
        }
        for (slot_name, item_id) in &self.equipment.equipped_slots {
            q.equipped_items.insert(slot_name.clone(), item_id.clone());
            *q.inventory_counts.entry(item_id.clone()).or_insert(0) += 1;
        }
        for (qid, inst) in &self.quests.instances {
            let st_str = match &inst.state {
                CanonicalQuestState::Locked => "Locked",
                CanonicalQuestState::Available => "Available",
                CanonicalQuestState::Accepted | CanonicalQuestState::Active => "Active",
                CanonicalQuestState::Suspended => "Suspended",
                CanonicalQuestState::Completed | CanonicalQuestState::Rewarded => "Completed",
                CanonicalQuestState::Failed => "Failed",
                CanonicalQuestState::Abandoned => "Abandoned",
                CanonicalQuestState::Custom(s) => s.as_str(),
            };
            q.quest_states.insert(qid.clone(), st_str.into());
            for obj in inst.live_objectives.values() {
                q.objective_counts.insert(
                    (qid.clone(), obj.objective_id.clone()),
                    obj.current_count as i64,
                );
            }
        }
        for (k, v) in &self.world_state.persistent_global {
            q.world_state.insert(k.clone(), v.clone());
        }
        for (k, v) in &self.world_state.transient_session {
            q.world_state.insert(k.clone(), v.clone());
        }
        if let Some(rep_map) = self
            .npcs
            .social
            .registry
            .actor_reputation
            .get(&self.player_actor_id)
        {
            for (fid, &val) in rep_map {
                q.faction_reputations
                    .insert(fid.clone(), val.round() as i64);
            }
        }
        q.unlocked_abilities = self.abilities.iter().map(|a| a.attack_id.clone()).collect();
        q.currencies
            .insert("credits".into(), self.wallet.balance("credits") as i64);
        q
    }

    pub fn notify_external_enemy_killed(&mut self, enemy_id: &str, xp_gain: u64, _world_pos: Vec3) {
        let wq = self.build_world_query();
        let uid_kill = format!("ext_kill::{enemy_id}::{}", self.playtime_s.to_bits());
        self.quests.notify_objective_event(
            Some(&uid_kill),
            &CanonicalObjectiveKind::DefeatEnemy,
            enemy_id,
            1,
            &wq,
            &self.dialogues.memory,
            &mut self.world_state,
        );
        let uid_grp = format!("ext_grp::{enemy_id}::{}", self.playtime_s.to_bits());
        self.quests.notify_objective_event(
            Some(&uid_grp),
            &CanonicalObjectiveKind::DefeatGroup,
            enemy_id,
            1,
            &wq,
            &self.dialogues.memory,
            &mut self.world_state,
        );
        self.grant_xp(xp_gain);
    }

    pub fn record_floating_damage(&mut self, world_pos: Vec3, amount: f32, is_critical: bool) {
        self.floating_damage.push(FloatingDamageEntry {
            world_pos: world_pos + Vec3::Y * 1.45,
            velocity: Vec3::new(0.0, 1.35, 0.0),
            amount: amount.round().max(1.0) as i32,
            is_critical,
            age_s: 0.0,
            duration_s: if is_critical { 1.15 } else { 0.85 },
        });
    }

    pub fn trigger_special_ability_banner(
        &mut self,
        title: impl Into<String>,
        hint: impl Into<String>,
    ) {
        self.active_ability_banner = Some((title.into(), hint.into(), 1.65));
        self.ui.timeline.play_clip("AbilityBannerEnter", 1.0);
    }

    fn grant_xp(&mut self, amount: u64) {
        if amount == 0 {
            return;
        }
        self.player_xp += amount;
        while self.player_xp >= self.player_xp_to_next {
            self.player_xp -= self.player_xp_to_next;
            self.player_level += 1;
            self.player_xp_to_next = (self.player_xp_to_next as f32 * 1.35).round() as u64;
            self.player_max_hp += 20.0;
            self.player_hp = self.player_max_hp;
            self.player_strength += 3.0;
            self.notifications.push(
                GameplayNotificationCategory::LevelIncreased,
                format!("lvl_{}", self.player_level),
                format!("LIVELLO {} RAGGIUNTO!", self.player_level),
                format!(
                    "Salute Max {:.0} • Forza {:.0}",
                    self.player_max_hp, self.player_strength
                ),
                90,
                3.6,
                Some("ui.level_up".into()),
            );
        }
    }

    pub fn start_dialogue_by_id(&mut self, dialogue_id: &str, entry_node: Option<u64>) -> bool {
        let Some(compiled) = self.compiled_dialogues.get(dialogue_id).cloned() else {
            return false;
        };
        let start_n = entry_node.unwrap_or(compiled.start_node);
        let sid = self.dialogues.start_session(
            &compiled,
            vec![("Player".into(), ParticipantKind::Player)],
            start_n,
        );
        let wq = self.build_world_query();
        let directives = self.dialogues.step_session(sid, &compiled, &wq);
        self.apply_dialogue_directives(sid, dialogue_id, directives);
        true
    }

    fn apply_dialogue_directives(
        &mut self,
        session_id: u64,
        dialogue_id: &str,
        directives: Vec<DialogueRuntimeDirective>,
    ) {
        for dir in directives {
            match dir {
                DialogueRuntimeDirective::PresentLine {
                    speaker,
                    speaker_title,
                    portrait_id,
                    player_portrait_id,
                    text,
                    world_space_bubble,
                    template,
                    ..
                } => {
                    if world_space_bubble {
                        let pos = self
                            .npcs
                            .active_npcs
                            .values()
                            .find(|n| n.def.display_name == speaker)
                            .map(|n| n.position + Vec3::Y * 2.15)
                            .unwrap_or(self.last_known_player_pos + Vec3::new(0.0, 2.0, -2.0));
                        self.ambient_bubbles.push(AmbientBubbleEntry {
                            world_pos: pos,
                            speaker,
                            line: text,
                            remaining_s: 3.8,
                        });
                        self.dialogues.sessions.remove(&session_id);
                    } else {
                        self.active_dialogue_ui = Some(ActiveDialogueUiState {
                            session_id,
                            dialogue_id: dialogue_id.to_string(),
                            speaker,
                            speaker_title,
                            speaker_portrait: portrait_id,
                            player_portrait: if player_portrait_id.is_empty() {
                                self.portrait_asset.clone()
                            } else {
                                player_portrait_id
                            },
                            full_text: text,
                            revealed_chars: 0.0,
                            chars_per_sec: 52.0,
                            choices: Vec::new(),
                            selected_choice: 0,
                            template,
                        });
                        self.ui.push_layer("NpcDialogue", UiLayerKind::Dialogue);
                    }
                }
                DialogueRuntimeDirective::PresentChoices {
                    prompt, choices, ..
                } => {
                    let st = self
                        .active_dialogue_ui
                        .get_or_insert_with(|| ActiveDialogueUiState {
                            session_id,
                            dialogue_id: dialogue_id.to_string(),
                            speaker: self.protagonist_name.clone(),
                            player_portrait: self.portrait_asset.clone(),
                            chars_per_sec: 52.0,
                            ..Default::default()
                        });
                    if !prompt.is_empty() {
                        st.full_text = prompt;
                        st.revealed_chars = st.full_text.chars().count() as f32;
                    }
                    st.choices = choices;
                    st.selected_choice = 0;
                    self.ui.push_layer("NpcDialogue", UiLayerKind::Dialogue);
                }
                DialogueRuntimeDirective::StartQuest { quest_id } => {
                    let wq = self.build_world_query();
                    if self
                        .quests
                        .start_quest(&quest_id, &wq, &self.dialogues.memory)
                        .is_ok()
                    {
                        self.quests.tracked_quest_id = Some(quest_id);
                    }
                }
                DialogueRuntimeDirective::CompleteObjective {
                    quest_id: _,
                    objective_id,
                    delta,
                } => {
                    let wq = self.build_world_query();
                    self.quests.notify_objective_event(
                        None,
                        &CanonicalObjectiveKind::TalkToNpc,
                        &objective_id,
                        delta.max(1),
                        &wq,
                        &self.dialogues.memory,
                        &mut self.world_state,
                    );
                }
                DialogueRuntimeDirective::ModifyInventory {
                    item_id,
                    quantity,
                    take_from_player,
                } => {
                    if take_from_player {
                        let _ = self.inventory.remove_item(&item_id, quantity);
                    } else {
                        self.give_item_to_player(&item_id, quantity);
                    }
                }
                DialogueRuntimeDirective::ModifyRelationship {
                    faction_id,
                    reputation_delta,
                    ..
                } => {
                    if let Some(fid) = faction_id {
                        let e = self
                            .npcs
                            .social
                            .registry
                            .actor_reputation
                            .entry(self.player_actor_id)
                            .or_default()
                            .entry(fid)
                            .or_insert(0.0);
                        *e = (*e + reputation_delta as f32).clamp(-100.0, 100.0);
                    }
                }
                DialogueRuntimeDirective::OpenShop { shop_id, .. } => {
                    self.ui.pop_layer("NpcDialogue");
                    self.active_dialogue_ui = None;
                    if self.shops.contains_key(&shop_id) {
                        self.active_shop_id = Some(shop_id);
                        self.ui.push_layer("Shop", UiLayerKind::Modal);
                    }
                }
                DialogueRuntimeDirective::SessionEnded { .. } => {
                    self.active_dialogue_ui = None;
                    self.ui.pop_layer("NpcDialogue");
                    let wq = self.build_world_query();
                    self.quests.notify_objective_event(
                        None,
                        &CanonicalObjectiveKind::TalkToNpc,
                        dialogue_id,
                        1,
                        &wq,
                        &self.dialogues.memory,
                        &mut self.world_state,
                    );
                }
                _ => {}
            }
        }
    }

    pub fn give_item_to_player(&mut self, item_id: &str, quantity: u32) {
        let def = self
            .item_defs
            .get(item_id)
            .cloned()
            .unwrap_or_else(|| ItemDefinition::simple(item_id, item_id, 0.25, 16));
        let item_name = def.name.clone();
        self.item_defs
            .entry(item_id.to_string())
            .or_insert_with(|| def.clone());
        match self
            .inventory
            .add_item(&def, quantity.max(1), &self.item_defs)
        {
            Ok(_) => {
                self.notifications.push(
                    GameplayNotificationCategory::ItemPickedUp,
                    format!("pickup::{item_id}"),
                    format!("OGGETTO OTTENUTO: {}", item_name),
                    format!("Quantità +{}", quantity.max(1)),
                    65,
                    2.8,
                    Some("sfx.item.pickup".into()),
                );
                let wq = self.build_world_query();
                self.quests.notify_objective_event(
                    None,
                    &CanonicalObjectiveKind::CollectItem,
                    item_id,
                    quantity.max(1),
                    &wq,
                    &self.dialogues.memory,
                    &mut self.world_state,
                );
            }
            Err(_) => {
                self.notifications.push(
                    GameplayNotificationCategory::InventoryFull,
                    "inv_full",
                    "INVENTARIO PIENO",
                    format!("Impossibile raccogliere {}", item_name),
                    80,
                    2.8,
                    None,
                );
            }
        }
    }

    pub fn equip_or_use_inventory_slot(&mut self, slot_idx: usize) -> Result<String, String> {
        let inst = self
            .inventory
            .items
            .get(slot_idx)
            .cloned()
            .ok_or_else(|| "Slot vuoto".to_string())?;
        let def = self
            .item_defs
            .get(&inst.def_id)
            .cloned()
            .ok_or_else(|| "Definizione oggetto mancante".to_string())?;

        if def.capabilities.equippable {
            let target_slot = def
                .equip_slot
                .clone()
                .or_else(|| def.compatible_slots.first().cloned())
                .unwrap_or_else(|| "MainHand".into());
            let _ = self.inventory.remove_item(&def.id, 1);
            if let Some(prev_id) = self
                .equipment
                .equipped_slots
                .insert(target_slot.clone(), def.id.clone())
            {
                if let Some(prev_def) = self.item_defs.get(&prev_id).cloned() {
                    let _ = self.inventory.add_item(&prev_def, 1, &self.item_defs);
                }
            }
            let wq = self.build_world_query();
            self.quests.notify_objective_event(
                None,
                &CanonicalObjectiveKind::EquipItem,
                &def.id,
                1,
                &wq,
                &self.dialogues.memory,
                &mut self.world_state,
            );
            self.notifications.push(
                GameplayNotificationCategory::ItemPickedUp,
                format!("equip::{}", def.id),
                format!("EQUIPAGGIATO: {}", def.name),
                format!("Slot {}", target_slot),
                70,
                2.5,
                None,
            );
            return Ok(format!("Equipaggiato {}", def.name));
        }

        if def.capabilities.usable {
            for eff in &def.consumable_effects {
                for (attr, delta) in &eff.base_deltas {
                    match attr.as_str() {
                        "Health" => {
                            self.player_hp =
                                (self.player_hp + *delta).clamp(0.0, self.player_max_hp)
                        }
                        "Energy" => {
                            self.player_energy =
                                (self.player_energy + *delta).clamp(0.0, self.player_max_energy)
                        }
                        _ => {}
                    }
                }
            }
            let _ = self.inventory.remove_item(&def.id, 1);
            let wq = self.build_world_query();
            self.quests.notify_objective_event(
                None,
                &CanonicalObjectiveKind::UseItem,
                &def.id,
                1,
                &wq,
                &self.dialogues.memory,
                &mut self.world_state,
            );
            return Ok(format!("Usato {}", def.name));
        }
        Err("Oggetto non utilizzabile direttamente".into())
    }

    pub fn save_quicksave(&mut self, save_path: &Path) -> Result<(), String> {
        if let Ok(w_json) = serde_json::to_string(&(&self.weapons, self.active_weapon_idx)) {
            self.world_state
                .set_persistent("dragon.weapons_state_json", NarrativeValue::String(w_json));
        }
        let mut modified_flags = HashMap::new();
        for (&tid, comp) in &self.interaction.system.targets {
            if !comp.state_flags.is_empty() {
                modified_flags.insert(tid, comp.state_flags.clone());
            }
        }
        let delta = InteractionPersistenceDelta {
            schema_version: 1,
            modified_flags,
        };
        let theme_name = self.ui.themes.active().name.clone();
        let payload = UnifiedM50SavePayload::capture_from_subsystems(
            self.last_known_player_pos,
            self.last_known_player_yaw_deg,
            self.player_level,
            self.player_xp,
            self.player_hp,
            self.player_energy,
            self.abilities.iter().map(|a| a.attack_id.clone()).collect(),
            &self.wallet,
            &self.inventory,
            &self.equipment,
            &mut self.npcs,
            &self.dialogues,
            &self.quests,
            &self.world_state,
            delta,
            &self.map,
            &theme_name,
        );
        payload.save_atomic_to_file(save_path, SaveKind::QuickSave, self.playtime_s)?;
        self.notifications.push(
            GameplayNotificationCategory::GameSaved,
            "save_ok",
            "PARTITA SALVATA",
            save_path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("quicksave.sav"),
            85,
            2.6,
            None,
        );
        Ok(())
    }

    pub fn load_quicksave(&mut self, save_path: &Path) -> Result<(Vec3, f32), String> {
        let (payload, outcome) = UnifiedM50SavePayload::load_verified_from_file(save_path)?;
        let pos = Vec3::from_array(payload.player_position);
        let yaw_deg = payload.player_yaw_deg;
        self.last_known_player_pos = pos;
        self.last_known_player_yaw_deg = yaw_deg;
        self.player_level = payload.player_level;
        self.player_xp = payload.player_xp;
        self.player_hp = payload.player_hp;
        self.player_hp_trail = payload.player_hp;
        self.player_energy = payload.player_energy;
        self.wallet = payload.wallet;
        self.inventory = payload.inventory;
        self.equipment = payload.equipment;
        self.npcs.persistent_records = payload.persistent_npcs.clone();
        for inst in self.npcs.active_npcs.values_mut() {
            if let Some(rec) = payload.persistent_npcs.get(&inst.def.persistent_id) {
                inst.position = Vec3::from_array(rec.last_position);
                inst.yaw_deg = rec.last_yaw_deg;
                inst.current_hp = rec.current_hp;
                inst.alive = rec.alive;
                inst.relationship_to_player = rec.relationship_to_player;
                inst.custom_flags = rec.custom_flags.clone();
                if let Some(ref d_ov) = rec.dialogue_override {
                    inst.def.dialogue_id = Some(d_ov.clone());
                }
            }
        }
        self.npcs.social.registry.actor_reputation = payload.faction_reputation;
        self.dialogues.memory = payload.narrative_memory;
        let known_assets = std::mem::take(&mut self.quests.assets);
        self.quests = payload.quest_runtime;
        for (k, v) in known_assets {
            self.quests.assets.entry(k).or_insert(v);
        }
        self.world_state = payload.world_state;
        if let Some(NarrativeValue::String(raw_w)) =
            self.world_state.get_value("dragon.weapons_state_json").cloned()
        {
            let migrated_raw = raw_w
                .replace("portrait_salvo_", "portrait_lorenzo_")
                .replace("Salvo_Meshy75.glb", "Lorenzo_Meshy75.glb");
            if let Ok((restored_weapons, restored_idx)) = serde_json::from_str::<(
                Vec<crate::weapon_state::WeaponStateMachine>,
                usize,
            )>(&migrated_raw)
            {
                if !restored_weapons.is_empty() {
                    self.weapons = restored_weapons;
                    self.active_weapon_idx = restored_idx.min(self.weapons.len() - 1);
                }
            }
        }
        // Save-file backward-compatible identity migration (Salvo -> Lorenzo WS02)
        if self.protagonist_name.contains("Salvo") {
            self.protagonist_name = self.protagonist_name.replace("Salvo", "Lorenzo");
        }
        if self.portrait_asset.contains("portrait_salvo_") {
            self.portrait_asset = self.portrait_asset.replace("portrait_salvo_", "portrait_lorenzo_");
        }
        for (tid, flags) in payload.interaction_delta.modified_flags {
            if let Some(comp) = self.interaction.system.targets.get_mut(&tid) {
                comp.state_flags = flags;
            }
        }
        self.map.discovered_fog_cells = payload.discovered_map_cells.into_iter().collect();
        let _ = self.ui.switch_theme(&payload.ui_theme_name);
        self.pending_teleport = Some((pos, yaw_deg.to_radians()));

        let detail = if outcome.recovered_from_backup {
            "Ripristinato da backup verificato (.bak)"
        } else {
            "Stato completo ripristinato"
        };
        self.notifications.push(
            GameplayNotificationCategory::GameSaved,
            "load_ok",
            "PARTITA CARICATA",
            detail,
            85,
            2.8,
            None,
        );
        self.sync_all_ui_bindings();
        Ok((pos, yaw_deg.to_radians()))
    }

    pub fn default_quicksave_path(&self) -> PathBuf {
        self.project_dir.join("Saved/Saves/quicksave.sav")
    }

    fn attack_clip_available(&self, tag: &str) -> bool {
        if self.loaded_player_clips.as_ref().is_some_and(|clips| !clips.contains(tag)) {
            eprintln!("AnimationContract: player attack blocked, missing clip '{tag}'");
            return false;
        }
        true
    }

    pub fn trigger_combat_attack(
        &mut self,
        ability_idx: usize,
        player_pos: Vec3,
        player_yaw_rad: f32,
    ) -> Option<String> {
        let ab = self.abilities.get(ability_idx)?.clone();
        if !self.attack_clip_available(&ab.animation_tag) {
            return None;
        }
        let cd = self
            .ability_cooldowns
            .get(&ab.attack_id)
            .copied()
            .unwrap_or(0.0);
        if cd > 0.01 || self.player_energy < ab.energy_cost {
            return None;
        }
        self.player_energy = (self.player_energy - ab.energy_cost).max(0.0);
        if ab.cooldown_s > 0.0 {
            self.ability_cooldowns
                .insert(ab.attack_id.clone(), ab.cooldown_s);
        }
        if ability_idx >= self.first_skill {
            let slot_num = ability_idx - self.first_skill + 1;
            self.active_ability_banner = Some((
                ab.display_name.to_uppercase(),
                format!("[{slot_num}]"),
                1.35,
            ));
        }
        let weapon_bonus = self
            .equipment
            .equipped_slots
            .get("MainHand")
            .and_then(|iid| self.item_defs.get(iid))
            .and_then(|d| d.melee_weapon_profile.as_ref())
            .map(|m| m.base_damage)
            .unwrap_or(0.0);
        let dmg = ab.base_damage + self.player_strength * 0.45 + weapon_bonus;
        let reach_m = match &ab.hitbox {
            crate::action_combat::HitboxShape::ArcSweep { range_mm, .. } => {
                (*range_mm as f32 / 1000.0).max(2.0)
            }
            crate::action_combat::HitboxShape::RadialShockwave { max_radius_mm } => {
                (*max_radius_mm as f32 / 1000.0).max(3.5)
            }
            crate::action_combat::HitboxShape::BoneSphere { radius_m } => {
                if *radius_m > 50 {
                    (*radius_m as f32 / 1000.0).max(2.2)
                } else {
                    (*radius_m as f32).max(2.2)
                }
            }
        };
        let mut win = SweptAttackWindow::new_single_hit(
            self.player_actor_id,
            &ab.attack_id,
            if self.loaded_player_clips.is_some() { ab.startup_s.max(0.0) } else { ab.startup_s.min(0.02) },
            ab.active_s.max(0.18),
            ab.recovery_s.max(0.1),
            reach_m * 0.55,
            dmg,
        );
        win.knockback_speed = ab.knockback_impulse;
        win.launch_up_speed = ab.launch_up_impulse;
        win.hitstop_s = ab.hitstop_s;
        win.reaction = if ab.knockback_impulse >= 18.0 {
            HitReaction::Knockdown
        } else if ab.launch_up_impulse >= 3.5 {
            HitReaction::LaunchAir
        } else {
            HitReaction::Flinch
        };
        let fwd = Vec3::new(player_yaw_rad.sin(), 0.0, player_yaw_rad.cos());
        let base_pt = player_pos + Vec3::Y * 1.05;
        win.prev_socket_start = Some(base_pt);
        win.prev_socket_tip = Some(base_pt + fwd * reach_m);
        self.rendered_strike = None;
        self.radial_strike_radius = match &ab.hitbox {
            crate::action_combat::HitboxShape::RadialShockwave { max_radius_mm } =>
                Some(*max_radius_mm as f32 * 0.001),
            _ => None,
        };
        self.active_swept_window = Some(win);
        self.active_attack_remaining_s = (ab.startup_s + ab.active_s + ab.recovery_s).max(0.45);
        self.pending_align_yaw = self.compute_soft_align_yaw(player_pos, 3.8)
            .map(|yaw| (yaw, ab.startup_s.clamp(0.0, 0.15)));

        self.pending_attack_audio = ab.audio_tag.clone();
        self.attack_animation = Some((ab.animation_tag.clone(), self.active_attack_remaining_s));
        if ability_idx >= self.first_skill {
            let cast_preset = ab
                .vfx_tag
                .clone()
                .filter(|v| v.starts_with("NS_"))
                .unwrap_or_else(|| "NS_Skill_MetalUppercut".to_string());
            self.pending_cast_vfx = Some(CombatVfxBurst {
                preset: cast_preset,
                position: player_pos + Vec3::Y * 1.05 + fwd * 0.9,
                impact_normal: -fwd,
                scale: if ab.energy_cost >= 35.0 { 1.45 } else { 1.2 },
                intensity: 1.35,
            });
            let hint = format!("[{}]", ability_idx - self.first_skill + 1);
            self.trigger_special_ability_banner(ab.display_name.to_uppercase(), hint);
            let wq = self.build_world_query();
            self.quests.notify_objective_event(
                None,
                &CanonicalObjectiveKind::UseAbility,
                &ab.attack_id,
                1,
                &wq,
                &self.dialogues.memory,
                &mut self.world_state,
            );
        }
        Some(ab.attack_id)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn launch_direct_melee_swing(
        &mut self,
        clip_tag: &str,
        base_damage: f32,
        reach_m: f32,
        duration_s: f32,
        knockback: f32,
        launch_up: f32,
        audio_tag: &str,
        player_pos: Vec3,
        player_yaw_rad: f32,
    ) {
        if !self.attack_clip_available(clip_tag) {
            return;
        }
        let dmg = base_damage + self.player_strength * 0.38;
        let mut win = SweptAttackWindow::new_single_hit(
            self.player_actor_id,
            clip_tag,
            0.12,
            (duration_s * 0.56).max(0.22),
            (duration_s * 0.28).max(0.14),
            reach_m * 0.58,
            dmg,
        );
        win.knockback_speed = knockback;
        win.launch_up_speed = launch_up;
        win.hitstop_s = if dmg >= 45.0 { 0.08 } else { 0.035 };
        win.reaction = if knockback >= 11.0 {
            HitReaction::Knockdown
        } else if launch_up >= 3.0 {
            HitReaction::LaunchAir
        } else {
            HitReaction::Flinch
        };
        let fwd = Vec3::new(player_yaw_rad.sin(), 0.0, player_yaw_rad.cos());
        let base_pt = player_pos + Vec3::Y * 1.05;
        win.prev_socket_start = Some(base_pt);
        win.prev_socket_tip = Some(base_pt + fwd * reach_m);
        self.pending_align_yaw = self.compute_soft_align_yaw(player_pos, 3.6)
            .map(|yaw| (yaw, win.startup_s));
        self.rendered_strike = None;
        self.radial_strike_radius = None;
        self.active_swept_window = Some(win);
        self.active_attack_remaining_s = duration_s.max(0.28);
        self.attack_animation = Some((clip_tag.to_string(), self.active_attack_remaining_s));
        self.pending_attack_audio = Some(audio_tag.to_string());
    }

    /// Main per-frame step shared identically across Dragon Editor PIE and Standalone Runtime!
    #[allow(clippy::too_many_arguments)]
    pub fn tick(
        &mut self,
        dt_s: f32,
        player_pos: Vec3,
        player_yaw_rad: f32,
        camera: &Camera,
        viewport_wh: [f32; 2],
        ctx: &EngineContext,
        mut physics: Option<&mut DragonPhysicsWorld>,
        run_internal_combat: bool,
    ) -> UnifiedSessionFrameOutput {
        let dt = dt_s.clamp(0.0, 0.1);
        self.player_flinch_remaining_s = (self.player_flinch_remaining_s - dt).max(0.0);
        let _ = self.player_hit_reaction.tick(dt);
        self.playtime_s += dt as f64;
        self.last_known_player_pos = player_pos;
        self.last_known_player_yaw_deg = player_yaw_rad.to_degrees();

        let mut out = UnifiedSessionFrameOutput::default();
        if let Some(cast_vfx) = self.pending_cast_vfx.take() {
            out.combat_vfx_bursts.push(cast_vfx);
        }

        // 1. Drain UI commands (`DragonUiRuntime` clicks, choices, drag-and-drop, hotbar clicks)
        let dialogue_was_open = self.active_dialogue_ui.is_some();
        let ui_cmds = self.ui.drain_commands();
        let dialogue_command = ui_cmds.iter().any(|cmd| match cmd {
            UiGameplayCommand::SelectDialogueChoice { .. } => true,
            UiGameplayCommand::CustomHook { hook_name, .. } => hook_name == "ui.dialogue.advance",
            _ => false,
        });
        for cmd in ui_cmds {
            self.handle_ui_command(cmd, player_pos, player_yaw_rad, &mut out);
        }

        // 2. Read edge-triggered UI & System shortcuts from `DragonInput`
        let (
            pause_pressed,
            inv_pressed,
            journal_pressed,
            map_pressed,
            save_pressed,
            load_pressed,
            lock_pressed,
            switch_pressed,
            interact_pressed,
            attack_pressed,
            heavy_pressed,
            ab_triggers,
            gameplay_blocked,
        ) = {
            let di = ctx.dragon_input.read();
            (
                di.is_pressed(InputContextKind::Pause, "Pause")
                    || di.is_pressed(InputContextKind::Gameplay, "Pause"),
                di.is_pressed(InputContextKind::Gameplay, "Inventory")
                    || di.is_pressed(InputContextKind::Ui, "Inventory"),
                di.is_pressed(InputContextKind::Gameplay, "QuestJournal")
                    || di.is_pressed(InputContextKind::Ui, "QuestJournal"),
                di.is_pressed(InputContextKind::Gameplay, "Map")
                    || di.is_pressed(InputContextKind::Ui, "Map"),
                di.is_pressed(InputContextKind::Gameplay, "QuickSave"),
                di.is_pressed(InputContextKind::Gameplay, "QuickLoad"),
                di.is_pressed(InputContextKind::Gameplay, "LockOn"),
                di.is_pressed(InputContextKind::Gameplay, "SwitchTarget"),
                di.is_pressed(InputContextKind::Dialogue, "Interact")
                    || di.is_pressed(InputContextKind::Gameplay, "Interact"),
                di.is_pressed(InputContextKind::Gameplay, "Attack"),
                di.is_pressed(InputContextKind::Gameplay, "HeavyAttack"),
                [
                    di.is_pressed(InputContextKind::Gameplay, "Ability1"),
                    di.is_pressed(InputContextKind::Gameplay, "Ability2"),
                    di.is_pressed(InputContextKind::Gameplay, "Ability3"),
                    di.is_pressed(InputContextKind::Gameplay, "Ability4"),
                ],
                di.is_gameplay_blocked(),
            )
        };

        if !gameplay_blocked && !self.ui.blocks_gameplay_input()
            && !self.dialogues.blocks_player_locomotion()
            && ctx.dragon_input.read().is_pressed(InputContextKind::Gameplay, "BandFollow")
            && self.npcs.active_npcs.values().any(|n| n.alive && n.def.role == NpcRole::Companion)
        {
            self.npcs.companion_follow_enabled = !self.npcs.companion_follow_enabled;
            let label = if self.npcs.companion_follow_enabled {
                "BAND · SEGUITEMI"
            } else {
                "BAND · ASPETTATE"
            };
            self.active_ability_banner = Some((label.into(), "[B]".into(), 1.3));
        }
        if pause_pressed && !self.ui.is_layer_open("MainMenu") {
            if self.ui.is_layer_open("Inventory") {
                self.ui.pop_layer("Inventory");
            } else if self.ui.is_layer_open("QuestJournal") {
                self.ui.pop_layer("QuestJournal");
            } else if self.ui.is_layer_open("Shop") {
                self.ui.pop_layer("Shop");
            } else if self.ui.is_layer_open("WorldMap") {
                self.ui.pop_layer("WorldMap");
            } else if self.ui.is_layer_open("NpcDialogue") {
                self.ui.pop_layer("NpcDialogue");
                self.active_dialogue_ui = None;
            } else {
                self.ui.toggle_layer("Pause", UiLayerKind::Menu);
            }
        }
        if inv_pressed
            && !self.ui.is_layer_open("MainMenu")
            && !self.ui.is_layer_open("NpcDialogue")
        {
            self.ui.toggle_layer("Inventory", UiLayerKind::Modal);
        }
        if journal_pressed
            && !self.ui.is_layer_open("MainMenu")
            && !self.ui.is_layer_open("NpcDialogue")
        {
            self.ui.toggle_layer("QuestJournal", UiLayerKind::Modal);
        }
        if map_pressed
            && !self.ui.is_layer_open("MainMenu")
            && !self.ui.is_layer_open("NpcDialogue")
        {
            self.ui.toggle_layer("WorldMap", UiLayerKind::Modal);
        }
        if save_pressed {
            let p = self.default_quicksave_path();
            let _ = self.save_quicksave(&p);
        }
        if load_pressed {
            let p = self.default_quicksave_path();
            let _ = self.load_quicksave(&p);
        }

        // 3. Step Active Dialogue Typewriter & Choices (`WS30–WS33`, `WS73`)
        let interact_pressed = interact_pressed && !dialogue_command;
        let mut choice = None;
        if let Some(st) = self.active_dialogue_ui.as_mut() {
            if !dialogue_command && !st.choices.is_empty() && !self.ui.is_layer_open("Pause") {
                let input = ctx.dragon_input.read();
                let pressed = |key| input.is_pressed(InputContextKind::Dialogue, key)
                    || input.is_pressed(InputContextKind::Ui, key);
                let len = st.choices.len();
                let up = pressed("ChoiceUp");
                if up || pressed("ChoiceDown") {
                    for offset in 1..=len {
                        let step = if up { len - offset } else { offset };
                        let next = (st.selected_choice + step) % len;
                        if st.choices[next].available {
                            st.selected_choice = next;
                            break;
                        }
                    }
                }
                let shortcut = ["Choice1", "Choice2", "Choice3", "Choice4"]
                    .iter().position(|key| pressed(key));
                let confirm = pressed("ChoiceConfirm")
                    || (interact_pressed && st.revealed_chars >= st.full_text.chars().count() as f32);
                choice = shortcut.or_else(|| confirm.then_some(st.selected_choice))
                    .filter(|&idx| st.choices.get(idx).is_some_and(|c| c.available));
            }
        }
        if let Some(choice_index) = choice {
            self.handle_ui_command(
                UiGameplayCommand::SelectDialogueChoice { choice_index },
                player_pos, player_yaw_rad, &mut out,
            );
        } else if let Some(mut dlg_st) = self.active_dialogue_ui.take() {
            let total_chars = dlg_st.full_text.chars().count() as f32;
            if dlg_st.revealed_chars < total_chars {
                dlg_st.revealed_chars =
                    (dlg_st.revealed_chars + dt * dlg_st.chars_per_sec).min(total_chars);
                if interact_pressed {
                    dlg_st.revealed_chars = total_chars;
                }
                self.active_dialogue_ui = Some(dlg_st);
            } else if interact_pressed && dlg_st.choices.is_empty() {
                let sid = dlg_st.session_id;
                let did = dlg_st.dialogue_id.clone();
                self.active_dialogue_ui = Some(dlg_st);
                if let Some(comp) = self.compiled_dialogues.get(&did).cloned() {
                    let wq = self.build_world_query();
                    let dirs = self.dialogues.advance_line(sid, &comp, &wq);
                    self.apply_dialogue_directives(sid, &did, dirs);
                }
            } else {
                let sid = dlg_st.session_id;
                let did = dlg_st.dialogue_id.clone();
                self.active_dialogue_ui = Some(dlg_st);
                if let Some(comp) = self.compiled_dialogues.get(&did).cloned() {
                    let wq = self.build_world_query();
                    let dirs = self.dialogues.tick_session(sid, dt, &comp, &wq);
                    if !dirs.is_empty() {
                        self.apply_dialogue_directives(sid, &did, dirs);
                    }
                }
            }
        }

        if self.ui.is_layer_open("MainMenu") || self.ui.is_layer_open("Pause") {
            out.gameplay_blocked_by_ui = true;
            if let Some(tp) = self.pending_teleport.take() {
                out.requested_teleport = Some(tp);
            }
            out.requested_quit = self.pending_quit;
            self.sync_all_ui_bindings();
            return out;
        }

        // 4. Cooldowns, Energy Regen, HP Trail & Banner Decay
        for cd in self.ability_cooldowns.values_mut() {
            *cd = (*cd - dt).max(0.0);
        }
        self.player_energy = (self.player_energy + dt * 9.5).min(self.player_max_energy);
        if self.player_hp_trail > self.player_hp {
            self.player_hp_trail = (self.player_hp_trail - dt * 36.0).max(self.player_hp);
        } else {
            self.player_hp_trail = self.player_hp;
        }
        if self.combo_decay_rem_s > 0.0 {
            self.combo_decay_rem_s = (self.combo_decay_rem_s - dt).max(0.0);
            if self.combo_decay_rem_s <= 0.0 {
                self.combo_hits = 0;
            }
        }
        if let Some((_, _, ref mut rem)) = self.active_ability_banner {
            *rem -= dt;
            if *rem <= 0.0 {
                self.active_ability_banner = None;
            }
        }
        for sh in self.shops.values_mut() {
            sh.tick_restock(dt);
        }
        self.notifications.tick(dt);
        for b in &mut self.ambient_bubbles {
            b.remaining_s -= dt;
        }
        self.ambient_bubbles.retain(|b| b.remaining_s > 0.0);
        for fd in &mut self.floating_damage {
            fd.age_s += dt;
            fd.world_pos += fd.velocity * dt;
            fd.velocity.y -= 2.2 * dt;
        }
        self.floating_damage.retain(|fd| fd.age_s < fd.duration_s);

        // 5. `DragonInteractionController` (`WS24–WS29`)
        if !dialogue_was_open && !self.ui.blocks_gameplay_input() {
            for (&rid, inst) in &self.npcs.active_npcs {
                if let Some(t) = self.interaction.system.targets.get_mut(&rid) {
                    t.position = inst.position;
                    t.enabled = inst.alive;
                }
            }
            let cam_fwd = (camera.target - camera.position).normalize_or_zero();
            let interactor = InteractorComponent {
                actor_id: self.player_actor_id,
                camera_origin: camera.position,
                camera_forward: cam_fwd,
                ..Default::default()
            };
            let mut owned_keys = HashSet::new();
            for inst in &self.inventory.items {
                owned_keys.insert(inst.def_id.clone());
            }
            let iq_ctx = InteractionQueryContext {
                source_id: self.player_actor_id,
                source_pos: player_pos,
                source_forward: Vec3::new(player_yaw_rad.sin(), 0.0, player_yaw_rad.cos()),
                has_line_of_sight: true,
                source_keys: owned_keys,
                ..Default::default()
            };
            let cands =
                self.interaction
                    .detect_candidates(&interactor, &iq_ctx, physics.as_deref_mut());
            let pres = {
                let di = ctx.dragon_input.read();
                let enh = ctx.enhanced_input.read();
                self.interaction
                    .build_presentation(self.player_actor_id, &cands, &di, &enh)
            };

            let near_world_weapon = self.weapons.iter().find(|w| {
                w.state.is_on_world_ground()
                    && w.world_position.distance(player_pos) <= w.spec.pickup_radius_m
            });
            let (e_pressed, f_pressed) = {
                let di = ctx.dragon_input.read();
                (
                    di.is_pressed(InputContextKind::Gameplay, "Interact"),
                    di.is_pressed(InputContextKind::Gameplay, "Examine"),
                )
            };
            if let Some(ref pr) = pres {
                if e_pressed && near_world_weapon.is_none() {
                    if let Err((_, fallback)) = self.interaction.try_start_action(
                        &iq_ctx,
                        pr.target_id,
                        &pr.primary_option.action_id,
                    ) {
                        self.apply_interaction_results(
                            pr.target_id,
                            fallback,
                            ctx,
                            physics.as_deref_mut(),
                            &mut out,
                        );
                    }
                } else if f_pressed {
                    if let Some(sec) = pr
                        .all_options
                        .iter()
                        .find(|o| o.action_id != pr.primary_option.action_id)
                    {
                        if let Err((_, fallback)) =
                            self.interaction
                                .try_start_action(&iq_ctx, pr.target_id, &sec.action_id)
                        {
                            self.apply_interaction_results(
                                pr.target_id,
                                fallback,
                                ctx,
                                physics.as_deref_mut(),
                                &mut out,
                            );
                        }
                    }
                }
            }

            let focused_tid = pres.as_ref().map(|p| p.target_id).unwrap_or(0);
            let completed_results = self.interaction.tick(dt);
            if !completed_results.is_empty() {
                self.apply_interaction_results(
                    focused_tid,
                    completed_results,
                    ctx,
                    physics.as_deref_mut(),
                    &mut out,
                );
            }
            self.update_interaction_prompt_widget(pres.as_ref());
            if let Some(near_w) = self.weapons.iter().find(|w| {
                w.state.is_on_world_ground()
                    && w.world_position.distance(player_pos) <= w.spec.pickup_radius_m
            }) {
                let lbl = format!("Raccogli {}", near_w.spec.display_name);
                self.set_custom_interaction_prompt("[E]", &lbl);
            }
        } else {
            self.update_interaction_prompt_widget(None);
        }

        for ie in self.interaction.canonical_events.drain(..) {
            ctx.emit_canonical_event(
                ie.event_topic(),
                "DragonInteraction",
                &serde_json::json!(format!("{:?}", ie)),
            );
        }

        // 6. `DragonNpcRuntime` AI + `TiledNavMesh` + `World` Transform Sync (`WS36–WS42`)
        if !self.npcs_ground_snapped {
            if let Some(phys) = physics.as_deref_mut() {
                if phys.metrics().total_colliders > 0 {
                    for inst in self.npcs.active_npcs.values_mut() {
                        let origin = inst.position + Vec3::new(0.0, 2.5, 0.0);
                        if let Some(hit) = phys.raycast(origin, Vec3::NEG_Y, 5.0) {
                            if (hit.point.y - inst.position.y).abs() <= 2.0 {
                                inst.position.y = hit.point.y;
                                inst.home_position.y = hit.point.y;
                            }
                        }
                    }
                    let mut world = ctx.world.write();
                    for (&aid, &eid) in &self.interactable_world_entities {
                        if let Some(ent) = world.get_mut(eid) {
                            let origin = ent.transform.position + Vec3::new(0.0, 2.5, 0.0);
                            if let Some(hit) = phys.raycast(origin, Vec3::NEG_Y, 5.0) {
                                let floor_delta = hit.point.y - ent.transform.position.y;
                                if floor_delta > 0.01 && floor_delta <= 1.2 {
                                    let is_unit_cube = ent.mesh.as_deref() == Some("cube");
                                    ent.transform.position.y = if is_unit_cube {
                                        hit.point.y + ent.transform.scale.y * 0.5
                                    } else {
                                        hit.point.y
                                    };
                                    if let Some(t) = self.interaction.system.targets.get_mut(&aid) {
                                        t.position.y = ent.transform.position.y;
                                    }
                                }
                            }
                        }
                    }
                    self.npcs_ground_snapped = true;
                }
            }
        }
        let pre_tick_npc_pos: HashMap<NpcRuntimeId, (Vec3, bool)> = self
            .npcs
            .active_npcs
            .iter()
            .filter(|(_, n)| n.alive)
            .map(|(&id, n)| (id, (n.position, n.grounded)))
            .collect();
        self.npcs.tick(
            dt,
            self.player_actor_id,
            &self.player_faction,
            player_pos,
            self.navmesh.as_ref(),
            physics.as_deref_mut(),
        );
        // Resolve ALL NPC movement, continuous knockback velocity, vertical launch gravity,
        // wall collision & wall-slam damage through Rapier capsule sweep (`PhysicsWorld`).
        let mut wall_slams: Vec<(Vec3, f32)> = Vec::new();
        let mut wall_slam_kills: Vec<(String, bool, Vec3)> = Vec::new();
        let has_rapier = physics.as_ref().is_some_and(|p| p.metrics().total_colliders > 0);
        for (&rid, inst) in &mut self.npcs.active_npcs {
            if !inst.alive {
                inst.knockback_vel = Vec3::ZERO;
                inst.vertical_vel = 0.0;
                continue;
            }
            let (prev_pos, prev_grounded) = pre_tick_npc_pos
                .get(&rid)
                .copied()
                .unwrap_or((inst.position, inst.grounded));
            let ai_delta_xz = Vec3::new(inst.position.x - prev_pos.x, 0.0, inst.position.z - prev_pos.z);
            let kb_delta_xz = Vec3::new(inst.knockback_vel.x, 0.0, inst.knockback_vel.z) * dt;
            if !inst.grounded || inst.vertical_vel > 0.05 {
                inst.vertical_vel = (inst.vertical_vel - 22.0 * dt).max(-28.0);
            } else {
                inst.vertical_vel = -0.35;
            }
            let total_disp = ai_delta_xz + kb_delta_xz + Vec3::Y * (inst.vertical_vel * dt);
            if has_rapier {
                if let Some(phys) = physics.as_deref_mut() {
                    let cap_r = if inst.def.role == NpcRole::Boss { 0.42 } else { 0.34 };
                    let res = phys.move_character_capsule_stateful(
                        prev_pos,
                        total_disp,
                        cap_r,
                        1.75,
                        0.40,
                        46.0,
                        prev_grounded,
                        dt,
                        inst.physics_entity,
                    );
                    inst.position = res.position;
                    inst.grounded = res.grounded;
                    if (res.grounded && inst.vertical_vel < 0.0)
                        || (res.hit_ceiling && inst.vertical_vel > 0.0)
                    {
                        inst.vertical_vel = 0.0;
                    }
                    let kb_speed = inst.knockback_vel.with_y(0.0).length();
                    if res.hit_wall && kb_speed >= 4.2 && !inst.wall_slammed {
                        inst.wall_slammed = true;
                        let slam_dmg = (kb_speed * 1.4).clamp(6.0, 22.0);
                        inst.current_hp = (inst.current_hp - slam_dmg).max(0.0);
                        if inst.current_hp <= 0.0 {
                            inst.alive = false;
                            inst.behavior = CanonicalNpcBehavior::Dead;
                            wall_slam_kills.push((
                                inst.def.persistent_id.clone(),
                                inst.def.role == NpcRole::Boss,
                                inst.position,
                            ));
                        } else {
                            inst.behavior = CanonicalNpcBehavior::Stagger;
                            inst.behavior_timer_s = inst.behavior_timer_s.max(0.65);
                        }
                        let _ = inst.hit_reaction.apply_hit(
                            inst.position,
                            inst.yaw_deg.to_radians(),
                            &engine_animation::combat_reactions::HitInfo {
                                origin_world: inst.position + res.hit_normal,
                                damage: slam_dmg,
                                posture_damage: 38.0,
                                knockback_force: 3.0,
                                is_critical: false,
                                is_lethal: !inst.alive,
                            },
                        );
                        inst.last_hit_zone = crate::unified_combat::LocalizedHitZone::Torso;
                        inst.reaction_seq = inst.reaction_seq.wrapping_add(1);
                        inst.knockback_vel = (inst.knockback_vel * -0.22).with_y(0.0);
                        wall_slams.push((res.position + Vec3::Y * 1.0, slam_dmg));
                    } else if res.hit_wall && kb_speed > 0.4 {
                        let wn = Vec3::new(res.hit_normal.x, 0.0, res.hit_normal.z).normalize_or_zero();
                        let vn = inst.knockback_vel.dot(wn);
                        if vn < 0.0 {
                            inst.knockback_vel -= wn * vn * 1.15;
                        }
                    }
                }
            } else {
                // Offline/headless fallback: integrate knockback & clamp against flat start floor
                inst.position = prev_pos + total_disp;
                if inst.position.y <= prev_pos.y && inst.vertical_vel <= 0.0 {
                    inst.position.y = prev_pos.y;
                    inst.vertical_vel = 0.0;
                    inst.grounded = true;
                }
            }
            let friction = if inst.grounded { 7.5 } else { 2.2 };
            inst.knockback_vel *= (1.0 - dt * friction).max(0.0);
            if inst.knockback_vel.length_squared() < 1.5 {
                inst.wall_slammed = false;
            }
        }
        for (slam_pos, slam_dmg) in wall_slams {
            self.record_floating_damage(slam_pos + Vec3::Y * 0.4, slam_dmg, false);
            out.combat_vfx_bursts.push(CombatVfxBurst {
                preset: "NS_Hit_LandingDust".into(),
                position: slam_pos - Vec3::Y * 0.6,
                impact_normal: Vec3::Y,
                scale: 1.35,
                intensity: 1.25,
            });
            out.combat_vfx_bursts.push(CombatVfxBurst {
                preset: "NS_Debris_MetalSparks".into(),
                position: slam_pos,
                impact_normal: Vec3::Y,
                scale: 1.15,
                intensity: 1.2,
            });
            out.hitstop_s = out.hitstop_s.max(0.045);
            out.camera_shake = out.camera_shake.max(0.22);
            out.audio_cues.push("combat.wall_slam".into());
        }
        for (pid, is_boss, kpos) in wall_slam_kills {
            self.notify_external_enemy_killed(&pid, if is_boss { 150 } else { 45 }, kpos);
        }
        {
            let mut world = ctx.world.write();
            for (&rid, inst) in &self.npcs.active_npcs {
                if self.skeletal_npcs.rigs.contains_key(&rid) {
                    continue;
                }
                if let Some(&eid) = self.npc_world_entities.get(&rid) {
                    if let Some(ent) = world.get_mut(eid) {
                        ent.active = inst.alive;
                        ent.transform.position = inst.position + Vec3::Y * 0.9;
                        ent.transform.rotation = Quat::from_rotation_y(inst.yaw_deg.to_radians());
                    }
                }
            }
        }
        // Mandato 60 Addendum P0-04: Ensure any newly streamed-in NPC immediately gets its skeletal rig!
        let needs_spawn = self
            .npcs
            .active_npcs
            .keys()
            .any(|rid| !self.npc_world_entities.contains_key(rid));
        if needs_spawn {
            self.ensure_world_entities_spawned(ctx, physics.as_deref_mut(), false);
        }
        // Civilian combat flee (`WS47`) + Nicolò 3-Phase Boss progression (`WS51`) + Possessed NPC sync (`WS65`)
        if self.boss_stagger_rem_s > 0.0 {
            self.boss_stagger_rem_s = (self.boss_stagger_rem_s - dt).max(0.0);
        }
        let mut active_combat_pos = None;
        for inst in self.npcs.active_npcs.values() {
            if inst.alive
                && matches!(inst.def.role, NpcRole::Hostile | NpcRole::Boss)
                && matches!(
                    inst.behavior,
                    CanonicalNpcBehavior::Chase | CanonicalNpcBehavior::Attack
                )
            {
                active_combat_pos = Some(inst.position);
                break;
            }
        }
        if let Some(threat_pos) = active_combat_pos {
            for inst in self.npcs.active_npcs.values_mut() {
                if inst.alive
                    && inst.def.role == NpcRole::Ambient
                    && inst.behavior != CanonicalNpcBehavior::Talk
                    && inst.position.distance(threat_pos) < 9.5
                {
                    inst.behavior = CanonicalNpcBehavior::Flee;
                    inst.behavior_timer_s = 1.0;
                }
            }
        }

        let mut boss_intro_npc_id = None;
        for (&rid, inst) in &mut self.npcs.active_npcs {
            if inst.def.role != NpcRole::Boss || !inst.alive {
                continue;
            }
            if !self.boss_intro_triggered
                && !dialogue_was_open
                && inst.position.distance(player_pos) <= 4.8
                && player_pos.z <= -9.5
                && self.compiled_dialogues.contains_key("dlg.nicolo_boss_intro")
                && !self.dialogues.memory.heard_dialogues.contains("dlg.nicolo_boss_intro")
            {
                boss_intro_npc_id = Some(rid);
            }
            let ratio = (inst.current_hp / inst.def.stats.max_hp.max(1.0)).clamp(0.0, 1.0);
            if ratio <= 0.66 && self.boss_phase < 2 {
                self.boss_phase = 2;
                inst.def.stats.run_speed_m_s *= 1.18;
                inst.def.stats.attack_cooldown_s = 0.90;
                inst.behavior = CanonicalNpcBehavior::Alert;
                self.notifications.push(
                    GameplayNotificationCategory::QuestUpdated,
                    "boss_p2",
                    "NICOLÒ — FASE 2",
                    "Furia Fluorescente: combo veloci!",
                    95,
                    3.2,
                    None,
                );
                out.audio_cues.push("mvt.growl_shockwave".into());
            } else if ratio <= 0.33 && self.boss_phase < 3 {
                self.boss_phase = 3;
                inst.def.stats.base_damage *= 1.35;
                inst.def.stats.attack_cooldown_s = 1.45;
                self.boss_stagger_rem_s = 1.65;
                inst.behavior = CanonicalNpcBehavior::Stagger;
                self.notifications.push(
                    GameplayNotificationCategory::QuestUpdated,
                    "boss_p3",
                    "NICOLÒ — FASE 3",
                    "Colpi Pesanti! Colpiscilo nella finestra di recupero!",
                    98,
                    3.6,
                    None,
                );
                out.audio_cues.push("mvt.scream_of_the_damned".into());
            }
            if self.boss_stagger_rem_s > 0.0 {
                inst.behavior = CanonicalNpcBehavior::Stagger;
            }
            // Streaming a distant boss into the city is not an encounter.
            if inst.target_actor_id.is_some() || self.targeting.hard_locked_target == Some(rid)
            {
                out.boss_status = Some((
                    inst.def.display_name.clone(),
                    inst.current_hp,
                    inst.def.stats.max_hp,
                    self.boss_phase,
                ));
            }
        }
        if let Some(boss_rid) = boss_intro_npc_id {
            self.boss_intro_triggered = true;
            let _ = self.apply_interaction_results(
                boss_rid,
                vec![InteractionResult::StartDialogue {
                    dialogue_id: "dlg.nicolo_boss_intro".into(),
                    entry_node: None,
                }],
                ctx,
                physics.as_deref_mut(),
                &mut out,
            );
        }

        // Bidirectional character-vs-character capsule separation resolved safely via Rapier wall sweeps
        if run_internal_combat && !self.ui.blocks_gameplay_input() {
            let mut npc_ids: Vec<u64> = self.npcs.active_npcs.keys().copied().collect();
            npc_ids.sort_unstable();
            let mut npc_nudges: HashMap<u64, Vec3> = HashMap::new();
            for &nid in &npc_ids {
                if let Some(inst) = self.npcs.active_npcs.get(&nid) {
                    if !inst.alive {
                        continue;
                    }
                    let min_sep = if inst.def.role == NpcRole::Boss { 0.78 } else { 0.68 };
                    let delta = Vec3::new(inst.position.x - player_pos.x, 0.0, inst.position.z - player_pos.z);
                    let dist = delta.length();
                    if dist < min_sep && (inst.position.y - player_pos.y).abs() < 1.65 {
                        let dir = delta.try_normalize().unwrap_or(Vec3::X);
                        let overlap = min_sep - dist;
                        *npc_nudges.entry(nid).or_default() += dir * (overlap * 0.55);
                        out.player_separation_delta -= dir * (overlap * 0.45);
                    }
                }
            }
            for i in 0..npc_ids.len() {
                for j in (i + 1)..npc_ids.len() {
                    let (a_id, b_id) = (npc_ids[i], npc_ids[j]);
                    if let Some((a, b)) = self.npcs.active_npcs.get(&a_id).zip(self.npcs.active_npcs.get(&b_id)) {
                        if !a.alive || !b.alive {
                            continue;
                        }
                        let d = Vec3::new(b.position.x - a.position.x, 0.0, b.position.z - a.position.z);
                        let dist = d.length();
                        let min_pair = if a.def.role == NpcRole::Boss || b.def.role == NpcRole::Boss {
                            0.74
                        } else {
                            0.64
                        };
                        if dist < min_pair && (a.position.y - b.position.y).abs() < 1.65 {
                            let half_push = d.try_normalize().unwrap_or(Vec3::Z) * ((min_pair - dist) * 0.5);
                            *npc_nudges.entry(a_id).or_default() -= half_push;
                            *npc_nudges.entry(b_id).or_default() += half_push;
                        }
                    }
                }
            }
            for (nid, nudge) in npc_nudges {
                if nudge.length_squared() < 1e-6 {
                    continue;
                }
                if let Some(inst) = self.npcs.active_npcs.get_mut(&nid) {
                    if let Some(phys) = physics.as_deref_mut().filter(|p| p.metrics().total_colliders > 0) {
                        let cap_r = if inst.def.role == NpcRole::Boss { 0.42 } else { 0.34 };
                        let res = phys.move_character_capsule_stateful(
                            inst.position,
                            nudge,
                            cap_r,
                            1.75,
                            0.40,
                            46.0,
                            inst.grounded,
                            dt.max(1.0 / 120.0),
                            inst.physics_entity,
                        );
                        inst.position = res.position;
                    } else {
                        inst.position += nudge;
                    }
                }
            }
        }

        self.skeletal_npcs
            .step_and_sync(&self.npcs, ctx, camera.position, dt);

        let combat_allowed = !dialogue_was_open
            && !gameplay_blocked
            && !self.ui.blocks_gameplay_input()
            && !self.dialogues.blocks_player_combat();
        if run_internal_combat && combat_allowed {
            let (dodge_pressed, block_held) = {
                let di = ctx.dragon_input.read();
                (
                    di.is_pressed(InputContextKind::Gameplay, "Dodge"),
                    di.is_held(InputContextKind::Gameplay, "Block"),
                )
            };
            if self.ability_invuln_rem_s > 0.0 {
                self.ability_invuln_rem_s = (self.ability_invuln_rem_s - dt).max(0.0);
            }
            if self.dodge_remaining_s > 0.0 {
                self.dodge_remaining_s = (self.dodge_remaining_s - dt).max(0.0);
            }
            if dodge_pressed
                && self.dodge_remaining_s <= 0.02
                && !self.player_hit_reaction.blocks_movement()
                && self.player_hp > 0.0
            {
                self.dodge_remaining_s = 0.42;
                self.blocking_active = false;
                let (mv_x, mv_y) = {
                    let di = ctx.dragon_input.read();
                    let ax = di.axis_2d(InputContextKind::Gameplay, "Move");
                    (ax[0], ax[1])
                };
                self.dodge_clip_tag = if mv_y < -0.25 {
                    "DodgeBack".into()
                } else if mv_x < -0.35 {
                    "DodgeLeft".into()
                } else if mv_x > 0.35 {
                    "DodgeRight".into()
                } else {
                    "DodgeRollForward".into()
                };
                let cam_fwd = (camera.target - camera.position).with_y(0.0).normalize_or_zero();
                let cam_fwd = if cam_fwd.length_squared() > 0.05 {
                    cam_fwd
                } else {
                    Vec3::new(player_yaw_rad.sin(), 0.0, player_yaw_rad.cos())
                };
                let cam_right = cam_fwd.cross(Vec3::Y).normalize_or_zero();
                let wish = (cam_fwd * mv_y + cam_right * mv_x).normalize_or_zero();
                let dodge_dir = if wish.length_squared() > 0.05 {
                    wish
                } else {
                    Vec3::new(player_yaw_rad.sin(), 0.0, player_yaw_rad.cos())
                };
                out.player_impulse_vel += dodge_dir * 7.8;
                self.active_attack_remaining_s = 0.0;
                self.attack_animation = None;
                self.active_swept_window = None;
                self.pending_align_yaw = None;
                self.buffered_attack_kind = None;
                out.audio_cues.push("locomotion.dodge".into());
            }
            let was_blocking = self.blocking_active;
            self.blocking_active = block_held
                && !self.player_hit_reaction.blocks_movement()
                && self.player_hp > 0.0
                && self.active_attack_remaining_s <= 0.0
                && self.dodge_remaining_s <= 0.0;
            if self.blocking_active && !was_blocking {
                self.block_started_at_s = self.playtime_s as f32;
            }
        } else {
            self.blocking_active = false;
        }

        if run_internal_combat && !self.ui.blocks_gameplay_input() {
            let player_fwd = Vec3::new(player_yaw_rad.sin(), 0.0, player_yaw_rad.cos()).normalize_or_zero();
            let mut parried_attackers: Vec<NpcRuntimeId> = Vec::new();
            let mut active_strike_ids: Vec<NpcRuntimeId> = Vec::new();
            for (&rid, inst) in &self.npcs.active_npcs {
                if self.player_hp > 0.0
                    && inst.strike_active()
                    && matches!(inst.def.role, NpcRole::Hostile | NpcRole::Boss)
                    && inst.position.distance(player_pos) <= inst.def.stats.attack_range_m + 0.15
                {
                    active_strike_ids.push(rid);
                }
            }
            for rid in active_strike_ids {
                let (inst_pos, inst_role, inst_dmg, inst_phys, inst_yaw) = {
                    let Some(inst) = self.npcs.active_npcs.get(&rid) else { continue };
                    (
                        inst.position,
                        inst.def.role,
                        inst.def.stats.base_damage,
                        inst.physics_entity,
                        inst.yaw_deg.to_radians(),
                    )
                };
                // Wall-obstruction check so enemies cannot punch through solid walls
                if let Some(phys) = physics.as_deref_mut().filter(|p| p.metrics().total_colliders > 0) {
                    let from = inst_pos + Vec3::Y * 1.15;
                    let to = player_pos + Vec3::Y * 1.15;
                    let dist = from.distance(to);
                    if dist > 0.25 {
                        let dir = (to - from) / dist;
                        if let Some(hit) = phys.raycast_closest(from, dir, dist - 0.15, inst_phys) {
                            if hit.distance < dist - 0.22 {
                                continue;
                            }
                        }
                    }
                }
                let contact = {
                    let Some(inst) = self.npcs.active_npcs.get(&rid) else { continue };
                    if self.loaded_player_clips.is_some() {
                        self.skeletal_npcs
                            .strike_contact_info(rid, inst, player_pos, player_yaw_rad)
                    } else {
                        Some(crate::skeletal_npc_fleet::NpcStrikeContact {
                            hit_point: player_pos + Vec3::Y * 1.15,
                            hit_zone: crate::unified_combat::LocalizedHitZone::Torso,
                            hit_direction: engine_animation::combat_reactions::compute_local_hit_direction(
                                player_pos,
                                player_yaw_rad,
                                inst_pos,
                            ),
                        })
                    }
                };
                let Some(contact) = contact else { continue };
                if let Some(inst) = self.npcs.active_npcs.get_mut(&rid) {
                    inst.attack_contact_spent = true;
                }
                let push_dir = (player_pos - inst_pos).with_y(0.0).normalize_or_zero();
                let to_attacker = -push_dir;
                let in_front_cone = to_attacker.dot(player_fwd) > -0.25;

                if self.dodge_remaining_s > 0.16 || self.ability_invuln_rem_s > 0.0 {
                    self.floating_damage.push(FloatingDamageEntry {
                        world_pos: player_pos + Vec3::Y * 1.9,
                        velocity: Vec3::new(0.0, 0.9, 0.0),
                        amount: 0,
                        is_critical: false,
                        age_s: 0.0,
                        duration_s: 0.65,
                    });
                    out.audio_cues.push("locomotion.dodge".into());
                } else if self.blocking_active && in_front_cone && (self.playtime_s as f32 - self.block_started_at_s) <= 0.22 {
                    // Timed Perfect Parry (`0.22s` startup window): 0 damage, energy gain, attacker Stagger!
                    self.player_energy = (self.player_energy + 12.0).min(self.player_max_energy);
                    self.floating_damage.push(FloatingDamageEntry {
                        world_pos: contact.hit_point + Vec3::Y * 0.25,
                        velocity: Vec3::new(0.0, 1.35, 0.0),
                        amount: 0,
                        is_critical: true,
                        age_s: 0.0,
                        duration_s: 0.75,
                    });
                    out.combat_vfx_bursts.push(CombatVfxBurst {
                        preset: "NS_Anime_EnergyShield".into(),
                        position: contact.hit_point,
                        impact_normal: to_attacker,
                        scale: 1.35,
                        intensity: 1.5,
                    });
                    out.combat_vfx_bursts.push(CombatVfxBurst {
                        preset: "NS_Debris_MetalSparks".into(),
                        position: contact.hit_point,
                        impact_normal: to_attacker,
                        scale: 1.25,
                        intensity: 1.4,
                    });
                    out.hitstop_s = out.hitstop_s.max(0.065);
                    out.camera_shake = out.camera_shake.max(0.18);
                    out.audio_cues.push("combat.parry".into());
                    parried_attackers.push(rid);
                } else if self.blocking_active && in_front_cone && self.player_energy >= 8.0 {
                    // Guarded Block: 80% damage mitigation + guard pushback + guard VFX (or Guard Break at 0 energy)
                    let raw_dmg = (inst_dmg - self.player_defense * 0.3).max(2.0);
                    let net_dmg = (raw_dmg * 0.20).max(1.0);
                    self.player_energy = (self.player_energy - 10.0).max(0.0);
                    self.player_hp = (self.player_hp - net_dmg).max(0.0);
                    out.player_damage_taken += net_dmg;
                    out.player_impulse_vel += push_dir * 2.8;
                    out.combat_vfx_bursts.push(CombatVfxBurst {
                        preset: "NS_Anime_EnergyShield".into(),
                        position: contact.hit_point,
                        impact_normal: to_attacker,
                        scale: 1.0,
                        intensity: 1.15,
                    });
                    out.hitstop_s = out.hitstop_s.max(0.035);
                    out.camera_shake = out.camera_shake.max(0.10);
                    out.audio_cues.push("combat.block".into());
                    if self.player_energy < 2.0 || self.player_hp <= 0.0 {
                        // Guard break -> Stagger!
                        self.blocking_active = false;
                        let _ = self.player_hit_reaction.apply_hit(
                            player_pos,
                            player_yaw_rad,
                            &engine_animation::combat_reactions::HitInfo {
                                origin_world: contact.hit_point,
                                damage: 30.0,
                                posture_damage: 100.0,
                                knockback_force: 4.5,
                                is_critical: false,
                                is_lethal: self.player_hp <= 0.0,
                            },
                        );
                        self.player_last_hit_zone = contact.hit_zone;
                        self.player_reaction_seq = self.player_reaction_seq.wrapping_add(1);
                    }
                    self.record_floating_damage(contact.hit_point, net_dmg, false);
                } else {
                    // Unguarded Hit on Player -> Directional/Zonal Hit Reaction + Physics Knockback + Tekken VFX
                    let raw_dmg = (inst_dmg - self.player_defense * 0.3).max(2.0);
                    let lethal = (self.player_hp - raw_dmg) <= 0.0;
                    self.player_hp = (self.player_hp - raw_dmg).max(0.0);
                    out.player_damage_taken += raw_dmg;
                    let is_boss = inst_role == NpcRole::Boss;
                    let kb_mag = if is_boss { 6.5 } else { 3.8 };
                    out.player_impulse_vel += push_dir * kb_mag;
                    if self.ability_invuln_rem_s <= 0.0 {
                        let _ = self.player_hit_reaction.apply_hit(
                            player_pos,
                            player_yaw_rad,
                            &engine_animation::combat_reactions::HitInfo {
                                origin_world: inst_pos,
                                damage: raw_dmg,
                                posture_damage: if is_boss { 42.0 } else { 22.0 },
                                knockback_force: kb_mag,
                                is_critical: is_boss,
                                is_lethal: lethal,
                            },
                        );
                        self.player_last_hit_zone = contact.hit_zone;
                        self.player_reaction_seq = self.player_reaction_seq.wrapping_add(1);
                        self.player_flinch_remaining_s =
                            self.player_hit_reaction.duration_s.max(0.32);
                    }
                    self.record_floating_damage(contact.hit_point, raw_dmg, is_boss);
                    out.combat_vfx_bursts.push(CombatVfxBurst {
                        preset: if is_boss { "NS_Hit_Shockwave".into() } else { "NS_Hit_Punch".into() },
                        position: contact.hit_point,
                        impact_normal: to_attacker,
                        scale: if is_boss { 1.3 } else { 1.1 },
                        intensity: if is_boss { 1.35 } else { 1.15 },
                    });
                    out.hitstop_s = out.hitstop_s.max(if is_boss { 0.065 } else { 0.045 });
                    out.camera_shake = out.camera_shake.max(if is_boss { 0.34 } else { 0.22 });
                    out.audio_cues.push("combat.player_hurt".into());
                    if is_boss && self.boss_phase == 3 {
                        self.boss_stagger_rem_s = 1.50;
                    }
                }
                let _ = inst_yaw;
            }
            for prid in parried_attackers {
                if let Some(inst) = self.npcs.active_npcs.get_mut(&prid) {
                    let push = (inst.position - player_pos).with_y(0.0).normalize_or_zero();
                    inst.knockback_vel = push * 5.5;
                    inst.behavior = CanonicalNpcBehavior::Stagger;
                    inst.behavior_timer_s = 1.25;
                    let _ = inst.hit_reaction.apply_hit(
                        inst.position,
                        inst.yaw_deg.to_radians(),
                        &engine_animation::combat_reactions::HitInfo {
                            origin_world: player_pos,
                            damage: 0.0,
                            posture_damage: 100.0,
                            knockback_force: 5.5,
                            is_critical: true,
                            is_lethal: false,
                        },
                    );
                    inst.last_hit_zone = crate::unified_combat::LocalizedHitZone::Torso;
                    inst.reaction_seq = inst.reaction_seq.wrapping_add(1);
                }
            }
        }

        // 7. `DragonTargetingSystem` + Internal Swept Combat (`WS43–WS48`)
        let candidates = self.collect_target_candidates(run_internal_combat);
        // Mandato 53 Fase 1.3: Never allow hard lock-on to stick to dead entities or non-hostile civilians!
        if let Some(locked_id) = self.targeting.hard_locked_target {
            if !candidates.iter().any(|c| c.id == locked_id) {
                self.targeting.hard_locked_target = None;
            }
        }
        let aspect = (viewport_wh[0].max(1.0)) / (viewport_wh[1].max(1.0));
        let view_proj = camera.projection_matrix_vulkan(aspect) * camera.view_matrix();
        let move_dir = Vec3::new(player_yaw_rad.sin(), 0.0, player_yaw_rad.cos());
        let cam_fwd_dir = (camera.target - camera.position).normalize_or_zero();

        self.targeting.update(
            dt,
            player_pos,
            None,
            camera.position,
            cam_fwd_dir,
            &view_proj,
            move_dir,
            &candidates,
            physics.as_deref_mut(),
        );
        // Defensive Block/Dodge state was resolved immediately before enemy melee strikes above.
        if combat_allowed && lock_pressed {
            if self.targeting.hard_locked_target.is_some() {
                self.targeting.hard_locked_target = None;
            } else {
                self.targeting.hard_locked_target = self.targeting.soft_target;
            }
        }
        if combat_allowed && switch_pressed && self.targeting.hard_locked_target.is_some() {
            if let Some(next_cand) = self
                .targeting
                .last_scored_candidates
                .iter()
                .find(|c| Some(c.id) != self.targeting.hard_locked_target)
            {
                self.targeting.hard_locked_target = Some(next_cand.id);
            }
        }

        if run_internal_combat && combat_allowed {
            let (
                draw_sheathe_pressed,
                play_instr_pressed,
                drop_wpn_pressed,
                kick_pressed,
            ) = {
                let di = ctx.dragon_input.read();
                (
                    di.is_pressed(InputContextKind::Gameplay, "DrawSheatheWeapon"),
                    di.is_pressed(InputContextKind::Gameplay, "PlayInstrument"),
                    di.is_pressed(InputContextKind::Gameplay, "DropWeapon"),
                    di.is_pressed(InputContextKind::Gameplay, "KickAttack"),
                )
            };
            if self.combo_step_window_s > 0.0 {
                self.combo_step_window_s = (self.combo_step_window_s - dt).max(0.0);
                if self.combo_step_window_s <= 0.0 {
                    self.unarmed_combo_step = 0;
                    self.kick_combo_step = 0;
                    self.weapon_combo_step = 0;
                }
            }

            // Step all equippable weapons & handle physical pickup (`[E]`), draw/sheathe (`[R]`), play (`[G]`), drop (`[X]`)
            let one_hand_override = self
                .attack_animation
                .as_ref()
                .is_some_and(|(tag, _)| tag.contains("Spin") || tag.contains("spin"))
                && self.active_attack_remaining_s > 0.0;
            for idx in 0..self.weapons.len() {
                let evs = self.weapons[idx].tick(dt, player_pos, one_hand_override);
                for ev in evs {
                    match ev {
                        crate::weapon_state::WeaponLifecycleEvent::GrabbedFromWorld => {
                            let item_id = self.weapons[idx].spec.item_id.clone();
                            let wpn_id = self.weapons[idx].spec.weapon_id.clone();
                            let dname = self.weapons[idx].spec.display_name.clone();
                            if self.inventory.count_of(&item_id) == 0 {
                                if let Some(def) = self.item_defs.get(&item_id).cloned() {
                                    let _ = self.inventory.add_item(&def, 1, &self.item_defs);
                                }
                            }
                            self.equipment.equipped_slots.insert("MainHand".into(), item_id.clone());
                            let wq = self.build_world_query();
                            for ok in [item_id.as_str(), wpn_id.as_str(), "wpn.heavy_metal_guitar"] {
                                self.quests.notify_objective_event(
                                    None,
                                    &CanonicalObjectiveKind::CollectItem,
                                    ok,
                                    1,
                                    &wq,
                                    &self.dialogues.memory,
                                    &mut self.world_state,
                                );
                            }
                            self.notifications.push(
                                GameplayNotificationCategory::ItemPickedUp,
                                "wpn_pickup",
                                "CHITARRA EXPLORER RACCOLTA!",
                                dname,
                                90,
                                2.8,
                                None,
                            );
                        }
                        crate::weapon_state::WeaponLifecycleEvent::PerformanceStarted(_) => {
                            out.audio_cues.push(["mvt.", "guitar_strike"].concat());
                            out.vfx_cues.push(("NS_Skill_PowerChordSlash".into(), player_pos + Vec3::Y));
                        }
                        _ => {}
                    }
                }
            }

            // Physical world weapon pickup when pressing `Interact` (`[E]`) near a dropped/world weapon (`WS47`)
            if interact_pressed {
                if let Some(near_idx) = self.weapons.iter().position(|w| {
                    matches!(
                        w.state,
                        crate::weapon_state::WeaponLifecycleState::AvailableForPickup
                            | crate::weapon_state::WeaponLifecycleState::World
                    ) && w.world_position.distance(player_pos) <= w.spec.pickup_radius_m
                }) {
                    if self.weapons[near_idx].begin_pickup(player_pos, true).is_some() {
                        self.active_weapon_idx = near_idx;
                        out.audio_cues.push("pickup".into());
                    }
                }
            }
            if draw_sheathe_pressed && !self.weapons.is_empty() {
                let aidx = self.active_weapon_idx.min(self.weapons.len() - 1);
                if self.weapons[aidx].toggle_draw_sheathe().is_some() {
                    out.audio_cues.push("equip".into());
                }
            }
            if play_instr_pressed && !self.weapons.is_empty() {
                let aidx = self.active_weapon_idx.min(self.weapons.len() - 1);
                let _ = self.weapons[aidx].toggle_instrument_performance(false);
            }
            if drop_wpn_pressed && !self.weapons.is_empty() {
                let aidx = self.active_weapon_idx.min(self.weapons.len() - 1);
                if self.weapons[aidx]
                    .drop_to_world(player_pos, player_yaw_rad, player_pos.y)
                    .is_some()
                {
                    let dropped_item = self.weapons[aidx].spec.item_id.clone();
                    if self.equipment.equipped_slots.get("MainHand") == Some(&dropped_item) {
                        self.equipment.equipped_slots.remove("MainHand");
                    }
                    self.notifications.push(
                        GameplayNotificationCategory::ItemPickedUp,
                        "wpn_drop",
                        "ARMA RILASCIATA",
                        self.weapons[aidx].spec.display_name.clone(),
                        70,
                        2.0,
                        None,
                    );
                }
            }

            let weapon_equipped = self
                .weapons
                .get(self.active_weapon_idx)
                .is_some_and(|w| w.state.is_in_hand());

            // Preserve a late input through the last 120 ms of a dodge. Do not
            // drain the buffer until both the swing and dodge have released.
            if self.active_attack_remaining_s > 0.02
                || (self.dodge_remaining_s > 0.0 && self.dodge_remaining_s <= 0.12)
            {
                if attack_pressed {
                    self.buffered_attack_kind = Some(0);
                } else if kick_pressed {
                    self.buffered_attack_kind = Some(1);
                } else if heavy_pressed {
                    self.buffered_attack_kind = Some(2);
                }
            }
            let ready = self.player_hp > 0.0 && self.active_attack_remaining_s <= 0.02 && self.dodge_remaining_s <= 0.0;
            let buffered = if ready {
                self.buffered_attack_kind.take()
            } else {
                None
            };
            let fire_light = ready && (attack_pressed || buffered == Some(0));
            let fire_kick = ready && (kick_pressed || buffered == Some(1));
            let fire_heavy = ready && (heavy_pressed || buffered == Some(2));

            if fire_light {
                // Stop instrument performance immediately when entering combat (`WS54`)
                if let Some(w) = self.weapons.get_mut(self.active_weapon_idx) {
                    w.performance = crate::weapon_state::InstrumentPerformanceMode::Inactive;
                }
                if weapon_equipped {
                    let armed_clips = [
                        ("GuitarLightSwing", 36.0_f32, 2.45_f32, 0.62_f32, 5.5_f32),
                        ("GuitarHeavySlash", 48.0, 2.55, 0.72, 8.5),
                        ("GuitarVerticalSmash", 62.0, 2.60, 0.78, 11.5),
                        ("GuitarSpinAttack", 74.0, 2.85, 0.80, 14.0),
                    ];
                    let (clip, dmg, reach, dur, kb) =
                        armed_clips[self.weapon_combo_step % armed_clips.len()];
                    self.weapon_combo_step = (self.weapon_combo_step + 1) % armed_clips.len();
                    self.combo_step_window_s = 1.45;
                    self.launch_direct_melee_swing(
                        clip,
                        dmg,
                        reach,
                        dur,
                        kb,
                        0.0,
                        &["mvt.", "guitar_strike"].concat(),
                        player_pos,
                        player_yaw_rad,
                    );
                } else {
                    let punch_clips = [
                        ("PunchJabLeft", 18.0_f32, 1.95_f32, 0.58_f32, 2.6_f32, 0.0_f32),
                        ("PunchCrossRight", 24.0, 2.05, 0.64, 3.8, 0.0),
                        ("PunchHookRight", 32.0, 2.15, 0.72, 5.8, 0.0),
                        ("PunchUppercut", 48.0, 2.20, 0.78, 8.2, 4.8),
                    ];
                    let (clip, dmg, reach, dur, kb, lu) =
                        punch_clips[self.unarmed_combo_step % punch_clips.len()];
                    self.unarmed_combo_step = (self.unarmed_combo_step + 1) % punch_clips.len();
                    self.combo_step_window_s = 1.40;
                    self.launch_direct_melee_swing(
                        clip,
                        dmg,
                        reach,
                        dur,
                        kb,
                        lu,
                        "sfx.combat.punch_light",
                        player_pos,
                        player_yaw_rad,
                    );
                }
            } else if fire_kick {
                let kick_clips = [
                    ("KickFront", 26.0_f32, 2.20_f32, 0.60_f32, 5.2_f32, 0.0_f32),
                    ("KickSide", 32.0, 2.30, 0.66, 6.8, 0.0),
                    ("KickRoundhouse", 38.0, 2.40, 0.72, 8.8, 0.0),
                    ("KickFlying", 50.0, 2.60, 0.82, 12.0, 3.2),
                ];
                let (clip, dmg, reach, dur, kb, lu) =
                    kick_clips[self.kick_combo_step % kick_clips.len()];
                self.kick_combo_step = (self.kick_combo_step + 1) % kick_clips.len();
                self.combo_step_window_s = 1.40;
                self.launch_direct_melee_swing(
                    clip,
                    dmg,
                    reach,
                    dur,
                    kb,
                    lu,
                    "sfx.combat.kick",
                    player_pos,
                    player_yaw_rad,
                );
            } else if fire_heavy && self.abilities.len() > 1 {
                if weapon_equipped {
                    self.launch_direct_melee_swing(
                        "GuitarVerticalSmash",
                        66.0,
                        2.60,
                        0.66,
                        12.5,
                        4.2,
                        &["mvt.", "guitar_strike"].concat(),
                        player_pos,
                        player_yaw_rad,
                    );
                } else if self.trigger_combat_attack(1, player_pos, player_yaw_rad).is_none() {
                    let ab1 = &self.abilities[1];
                    let cd = self.ability_cooldowns.get(&ab1.attack_id).copied().unwrap_or(0.0);
                    if cd <= 0.01 && self.player_energy < ab1.energy_cost {
                        self.launch_direct_melee_swing(
                            "HeavyPunch",
                            32.0,
                            2.35,
                            0.78,
                            7.5,
                            0.0,
                            "mvt.heavy_punch",
                            player_pos,
                            player_yaw_rad,
                        );
                    }
                }
            }
            for (idx, &trig) in ab_triggers.iter().enumerate() {
                if trig && self.dodge_remaining_s <= 0.0 && idx + self.first_skill < self.abilities.len() {
                    let ab_idx = idx + self.first_skill;
                    let is_guitar_skill = self.abilities[ab_idx].attack_id.contains("guitar");
                    if is_guitar_skill {
                        if let Some(w) = self.weapons.get_mut(self.active_weapon_idx) {
                            if w.state.is_on_world_ground() {
                                self.notifications.push(
                                    GameplayNotificationCategory::ItemPickedUp,
                                    "need_guitar",
                                    "CHITARRA RICHIESTA",
                                    "Raccogli prima la Chitarra Explorer in Piazza Noce [E]",
                                    80,
                                    2.2,
                                    None,
                                );
                                continue;
                            }
                            if w.state == crate::weapon_state::WeaponLifecycleState::Holstered {
                                w.state = crate::weapon_state::WeaponLifecycleState::Equipped;
                                w.hand_socket_blend = 1.0;
                                w.left_hand_ik_weight = 1.0;
                            }
                        }
                    }
                    if self.trigger_combat_attack(ab_idx, player_pos, player_yaw_rad).is_some() {
                        // High-tier special skills (energy >= 30) grant brief startup+active hyper-armor
                        // so trash mobs cannot interrupt ultimates mid-cast; control restores cleanly on recovery.
                        if self.abilities[ab_idx].energy_cost >= 30.0 {
                            self.ability_invuln_rem_s =
                                (self.abilities[ab_idx].startup_s + self.abilities[ab_idx].active_s * 0.75)
                                    .clamp(0.25, 0.75);
                        }
                    }
                }
            }

            if self.active_attack_remaining_s > 0.0 {
                self.active_attack_remaining_s = (self.active_attack_remaining_s - dt).max(0.0);
                if self.active_attack_remaining_s <= 0.0 {
                    // Stuck-state guard: guarantee attack animation & swept window always clear cleanly.
                    self.attack_animation = None;
                    self.active_swept_window = None;
                }
            }
            if let Some(mut win) = self.active_swept_window.take() {
                let fwd = Vec3::new(player_yaw_rad.sin(), 0.0, player_yaw_rad.cos());
                let weapon_in_hand = self
                    .weapons
                    .get(self.active_weapon_idx)
                    .is_some_and(|w| w.state.is_in_hand());
                let mut can_hit = true;
                let (base_pt, tip_pt) = if self.loaded_player_clips.is_some() {
                    if let Some((base, tip, radius)) = self.rendered_strike.take() {
                        win.weapon_radius_m = radius;
                        (base, tip)
                    } else {
                        // The input can arrive after this frame's pose has been evaluated.
                        // Never sweep from the synthetic headless reach to a rendered hand.
                        can_hit = false;
                        (player_pos, player_pos)
                    }
                } else if weapon_in_hand {
                    if let Some((wb, wt)) = self.last_weapon_base_tip {
                        (wb, wt)
                    } else {
                        let b = player_pos + Vec3::Y * 1.05;
                        (b, b + fwd * (win.weapon_radius_m * 1.9))
                    }
                } else {
                    let b = player_pos + Vec3::Y * 1.05;
                    (b, b + fwd * (win.weapon_radius_m * 1.9))
                };
                let hits = win.step_and_sweep(
                    dt,
                    base_pt,
                    tip_pt,
                    fwd,
                    &mut self.combo_hits,
                    if can_hit { &candidates } else { &[] },
                );
                if !can_hit {
                    win.prev_socket_start = None;
                    win.prev_socket_tip = None;
                }
                let mut kills = Vec::new();
                for h in hits {
                    // Reject melee hits obstructed by a solid world wall between attacker & target
                    let target_pos_opt = self.npcs.active_npcs.get(&h.target_id).map(|n| (n.position, n.physics_entity));
                    if let (Some((t_pos, t_phys)), Some(phys)) = (
                        target_pos_opt,
                        physics.as_deref_mut().filter(|p| p.metrics().total_colliders > 0),
                    ) {
                        let from = player_pos + Vec3::Y * 1.15;
                        let to = t_pos + Vec3::Y * 1.15;
                        let dist = from.distance(to);
                        if dist > 0.25 {
                            let dir = (to - from) / dist;
                            if let Some(wall_hit) = phys.raycast_closest(from, dir, dist - 0.15, t_phys) {
                                if wall_hit.distance < dist - 0.22 {
                                    continue;
                                }
                            }
                        }
                    }

                    self.combo_decay_rem_s = 4.2;
                    self.record_floating_damage(h.hit_point, h.damage, h.is_critical);

                    // Compute exact HitReactionController state BEFORE calling apply_damage_to_npc so
                    // NPCs smoothly play Knockdown / Stagger / HitHeadLight / HitBody instead of hardcoded HitReaction!
                    let mut desired_behavior = CanonicalNpcBehavior::HitReaction;
                    let mut was_knockdown = false;
                    if let Some(npc) = self.npcs.active_npcs.get_mut(&h.target_id) {
                        let kb_horiz = h.knockback_velocity.with_y(0.0).length();
                        let net_dmg = (h.damage - npc.def.stats.defense * 0.25).max(1.0);
                        let will_die = (npc.current_hp - net_dmg) <= 0.0;
                        let force_kd = matches!(
                            h.reaction,
                            HitReaction::Knockdown | HitReaction::LaunchAir
                        ) && kb_horiz >= 8.5;
                        npc.hit_reaction.apply_hit(
                            npc.position,
                            npc.yaw_deg.to_radians(),
                            &engine_animation::combat_reactions::HitInfo {
                                origin_world: player_pos,
                                damage: net_dmg,
                                posture_damage: if force_kd || h.is_critical { 48.0 } else { 22.0 },
                                knockback_force: if force_kd { 13.0 } else { kb_horiz },
                                is_critical: h.is_critical,
                                is_lethal: will_die,
                            },
                        );
                        npc.last_hit_zone = h.hit_zone;
                        npc.reaction_seq = npc.reaction_seq.wrapping_add(1);
                        use engine_animation::combat_reactions::ReactionPhase;
                        desired_behavior = match npc.hit_reaction.phase {
                            ReactionPhase::Defeated => CanonicalNpcBehavior::Dead,
                            ReactionPhase::KnockdownFall
                            | ReactionPhase::GroundedDown
                            | ReactionPhase::GetUpSupine
                            | ReactionPhase::GetUpProne => {
                                was_knockdown = true;
                                CanonicalNpcBehavior::Knockdown
                            }
                            ReactionPhase::Stagger => CanonicalNpcBehavior::Stagger,
                            _ => CanonicalNpcBehavior::HitReaction,
                        };
                    }

                    let died = self.npcs.apply_damage_to_npc(
                        h.target_id,
                        self.player_actor_id,
                        player_pos,
                        h.damage,
                        desired_behavior,
                    );
                    if let Some(npc) = self.npcs.active_npcs.get_mut(&h.target_id) {
                        // Feed continuous knockback & vertical launch into physics solver (zero teleport!)
                        npc.knockback_vel = Vec3::new(h.knockback_velocity.x, 0.0, h.knockback_velocity.z);
                        npc.vertical_vel = npc.vertical_vel.max(h.knockback_velocity.y);
                        npc.wall_slammed = false;
                        if npc.vertical_vel > 0.5 {
                            npc.grounded = false;
                        }
                        if died {
                            kills.push((
                                npc.def.persistent_id.clone(),
                                npc.def.role == NpcRole::Boss,
                                npc.position,
                            ));
                        }
                    }

                    // Tekken-style layered Impact VFX, Hitstop, Camera Shake & Audio Feedback
                    let is_kick = h.attack_id.contains("Kick") || h.attack_id.contains("kick");
                    let is_weapon = h.attack_id.contains("Guitar") || h.attack_id.contains("guitar");
                    let is_heavy = h.is_critical
                        || h.hit_zone == crate::unified_combat::LocalizedHitZone::Head
                        || win.knockback_speed >= 8.0
                        || was_knockdown;
                    let imp_norm = (player_pos - h.hit_point).with_y(0.15).normalize_or_zero();
                    let vfx_preset = if is_weapon {
                        "NS_Hit_Weapon"
                    } else if is_heavy {
                        "NS_Hit_Shockwave"
                    } else if is_kick {
                        "NS_Hit_Kick"
                    } else {
                        "NS_Hit_Punch"
                    };
                    out.combat_vfx_bursts.push(CombatVfxBurst {
                        preset: vfx_preset.into(),
                        position: h.hit_point,
                        impact_normal: imp_norm,
                        scale: if is_heavy { 1.35 } else if is_weapon { 1.25 } else { 1.0 },
                        intensity: if is_heavy { 1.4 } else { 1.15 },
                    });
                    if is_heavy || is_weapon {
                        out.combat_vfx_bursts.push(CombatVfxBurst {
                            preset: if is_weapon { "NS_Debris_MetalSparks".into() } else { "NS_Hit_Energy".into() },
                            position: h.hit_point,
                            impact_normal: imp_norm,
                            scale: 1.2,
                            intensity: 1.3,
                        });
                    }
                    if was_knockdown {
                        out.combat_vfx_bursts.push(CombatVfxBurst {
                            preset: "NS_Hit_LandingDust".into(),
                            position: h.hit_point.with_y(player_pos.y + 0.08),
                            impact_normal: Vec3::Y,
                            scale: 1.35,
                            intensity: 1.2,
                        });
                        out.audio_cues.push("combat.knockdown".into());
                    }
                    if died {
                        out.combat_vfx_bursts.push(CombatVfxBurst {
                            preset: "NS_Anime_Dissolve".into(),
                            position: h.hit_point,
                            impact_normal: Vec3::Y,
                            scale: 1.2,
                            intensity: 1.2,
                        });
                    }
                    out.hitstop_s = out.hitstop_s.max(win.hitstop_s.max(if is_heavy { 0.065 } else { 0.032 }));
                    out.camera_shake = out.camera_shake.max(win.camera_impulse.clamp(0.14, 0.45));
                    out.audio_cues.push(
                        if is_weapon {
                            "combat.hit_weapon"
                        } else if is_heavy {
                            "combat.hit_heavy"
                        } else {
                            "combat.hit_light"
                        }
                        .into(),
                    );
                }
                for (pid, is_boss, kpos) in kills {
                    self.notify_external_enemy_killed(&pid, if is_boss { 150 } else { 45 }, kpos);
                }
                if win.elapsed_s <= win.startup_s + win.active_s + 0.05 {
                    self.active_swept_window = Some(win);
                }
            }
        }

        // 8. `DragonTriggerSystem` + ReachLocation Quest Checks + World Mutations (`WS50–WS62`)
        let wq = self.build_world_query();
        let reach_checks: Vec<(String, CanonicalObjectiveKind)> = self
            .quests
            .instances
            .values()
            .filter(|i| i.state.is_in_progress())
            .flat_map(|i| i.live_objectives.values())
            .filter(|o| {
                !o.is_complete()
                    && matches!(
                        o.kind,
                        CanonicalObjectiveKind::ReachLocation | CanonicalObjectiveKind::EnterArea
                    )
                    && o.marker_pos
                        .map(|mp| {
                            player_pos.distance(Vec3::from_array(mp)) <= o.marker_radius_m.max(3.5)
                        })
                        .unwrap_or(false)
            })
            .map(|o| (o.target_key.clone(), o.kind.clone()))
            .collect();
        for (tkey, kind) in reach_checks {
            self.quests.notify_objective_event(
                None,
                &kind,
                &tkey,
                1,
                &wq,
                &self.dialogues.memory,
                &mut self.world_state,
            );
        }

        let trig_signals = TriggerFrameSignals {
            player_pos,
            player_hp_ratio: (self.player_hp / self.player_max_hp.max(1.0)).clamp(0.0, 1.0),
            ended_dialogues: self.dialogues.memory.heard_dialogues.clone(),
            ..Default::default()
        };
        let fired_actions = self.triggers.evaluate_frame(
            dt,
            &trig_signals,
            &wq,
            &self.dialogues.memory,
            Some(ctx),
        );
        for (_, act) in fired_actions {
            self.execute_gameplay_action(act, &mut out);
        }

        self.drain_quest_rewards_and_world_mutations(ctx, physics.as_deref_mut());

        // 9. `DragonMapService` -> `ui.cartography` + `ProjectedWorldUiItem`s + MVVM Push
        self.map.reveal_fog_around(player_pos, 48.0);
        self.update_cartography_and_projections(
            player_pos,
            player_yaw_rad,
            camera,
            viewport_wh,
            &candidates,
            &mut out,
        );
        self.sync_all_ui_bindings();

        out.gameplay_blocked_by_ui = self.ui.blocks_gameplay_input();
        out.locomotion_blocked_by_dialogue = self.dialogues.blocks_player_locomotion();
        if let Some(tp) = self.pending_teleport.take() {
            out.requested_teleport = Some(tp);
        }
        if let Some((goal, remaining)) = self.pending_align_yaw.take() {
            if combat_allowed && self.active_attack_remaining_s > 0.0
                && out.requested_teleport.is_none() && self.dodge_remaining_s <= 0.0
            {
                if let Some(yaw) = Self::assisted_facing(player_yaw_rad, goal, dt.min(remaining)) {
                    out.requested_player_yaw = Some(yaw);
                    if remaining > dt && (goal - yaw).sin().abs() > 1e-4 {
                        self.pending_align_yaw = Some((goal, remaining - dt));
                    }
                }
            }
        }
        out.weapon_hud_label = match self.weapons.get(self.active_weapon_idx) {
            Some(w) if w.state.is_in_hand() => format!("{} (IN MANO)", w.spec.display_name),
            Some(w) if !w.state.is_on_world_ground() => format!("{} (SCHIENA [R])", w.spec.display_name),
            _ => "DISARMATO (Mani Nude)".to_string(),
        };
        if self.dialogues.blocks_player_locomotion() {
            if let Some(npc) = self
                .npcs
                .active_npcs
                .values()
                .filter(|n| n.alive)
                .min_by(|a, b| {
                    a.position
                        .distance_squared(player_pos)
                        .partial_cmp(&b.position.distance_squared(player_pos))
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
            {
                if npc.position.distance(player_pos) < 7.0 {
                    let mid = (player_pos + npc.position) * 0.5 + Vec3::Y * 1.52;
                    let side = (npc.position - player_pos)
                        .cross(Vec3::Y)
                        .normalize_or_zero();
                    let cam_p = mid + side * 2.15 + Vec3::new(0.0, 0.25, 0.85);
                    out.dialogue_camera_focus = Some((cam_p, mid));
                }
            }
        }
        if !self.demo_completed {
            if let Some(q) = self.quests.instances.get("quest.battaglia_della_noce") {
                if q.state == CanonicalQuestState::Completed {
                    self.demo_completed = true;
                }
            }
        }
        out.demo_completed = self.demo_completed;
        out.requested_quit = self.pending_quit;
        out
    }

    // A soft target is a small startup correction, never permission to turn
    // around. Work across the +/-pi seam and consume only the startup interval.
    fn assisted_facing(current: f32, goal: f32, dt: f32) -> Option<f32> {
        let delta = goal - current;
        let angle = delta.sin().atan2(delta.cos());
        if !angle.is_finite() || !dt.is_finite() || dt <= 0.0 || angle.abs() > 60f32.to_radians() {
            return None;
        }
        let step = 240f32.to_radians() * dt;
        Some(current + angle.clamp(-step, step))
    }

    /// Shared pose-driven strike segment evaluation used identically by Standalone Runtime, PIE, and Headless.
    pub fn update_rendered_strike_from_pose(
        &mut self,
        skel: &engine_animation::Skeleton,
        pose: &[engine_animation::BoneTransform],
        actor_pos: Vec3,
        actor_rot: Quat,
        rig_scale: f32,
        current_state: &str,
    ) {
        self.rendered_strike = None;
        let Some((tag, _)) = self
            .attack_animation
            .as_ref()
            .filter(|(tag, _)| tag == current_state)
        else {
            return;
        };
        self.rendered_strike = if let Some(radius) = self.radial_strike_radius {
            let center = actor_pos + Vec3::Y;
            Some((center, center, radius))
        } else if tag.starts_with("Guitar") || tag.starts_with("anim.combat.guitar_") {
            self.last_weapon_base_tip.map(|(a, b)| (a, b, 0.16))
        } else {
            let actor = glam::Mat4::from_scale_rotation_translation(
                Vec3::splat(rig_scale),
                actor_rot,
                actor_pos,
            );
            let mats = engine_animation::procedural_ik::compute_world_bone_matrices(
                skel, pose, actor,
            );
            let joint = |name: &str| {
                skel.find_socket_bone(name)
                    .and_then(|i| mats.get(i))
                    .map(|m| m.w_axis.truncate())
            };
            let (base, end, radius) = match tag.as_str() {
                "KickRoundhouse" | "KickFlying" | "KickRoll" => ("LeftFoot", "LeftToeBase", 0.13),
                "KickFront" | "KickSide" => ("RightFoot", "RightToeBase", 0.13),
                "PunchJabLeft" | "anim.combat.light_1" => ("LeftForeArm", "LeftHand", 0.12),
                _ => ("RightForeArm", "RightHand", 0.12),
            };
            joint(base).zip(joint(end)).map(|(a, b)| {
                let tip = b + (b - a).normalize_or_zero() * 0.07;
                (a.lerp(b, 0.65), tip, radius)
            })
        };
    }

    pub fn compute_soft_align_yaw(&self, player_pos: Vec3, max_dist_m: f32) -> Option<f32> {
        let tgt = self
            .targeting
            .hard_locked_target
            .or(self.targeting.soft_target)
            .and_then(|id| self.npcs.active_npcs.get(&id))
            .filter(|n| n.alive && matches!(n.def.role, NpcRole::Hostile | NpcRole::Boss)
                && n.position.distance(player_pos) <= max_dist_m)
            .map(|n| n.position)
            .or_else(|| {
                self.npcs
                    .active_npcs
                    .values()
                    .filter(|n| n.alive && matches!(n.def.role, NpcRole::Hostile | NpcRole::Boss))
                    .min_by(|a, b| {
                        a.position
                            .distance_squared(player_pos)
                            .partial_cmp(&b.position.distance_squared(player_pos))
                            .unwrap_or(std::cmp::Ordering::Equal)
                    })
                    .filter(|n| n.position.distance(player_pos) <= max_dist_m)
                    .map(|n| n.position)
            })?;
        let dx = tgt.x - player_pos.x;
        let dz = tgt.z - player_pos.z;
        (dx * dx + dz * dz > 0.04).then(|| dx.atan2(dz))
    }

    fn set_custom_interaction_prompt(&mut self, glyph: &str, text: &str) {
        self.ui.viewmodel.set_bool("Interaction.Available", true);
        self.ui
            .viewmodel
            .set_text("Interaction.CurrentActionLabel", text.to_string());
        for w in self.ui.tree.widgets.values_mut() {
            if let WidgetKind::InteractionPrompt {
                ref mut key_glyph,
                ref mut label,
                ref mut hold_progress,
                ref mut secondary_options,
                ..
            } = w.kind
            {
                w.visible = true;
                *key_glyph = glyph.to_string();
                *label = text.to_string();
                *hold_progress = 0.0;
                secondary_options.clear();
            }
        }
    }

    /// Cycles generic character possession across active NPCs without mutating their HP/inventory (`WS65`).
    pub fn cycle_possession(&mut self, current_player_pos: Vec3) -> Option<(Vec3, f32, String)> {
        if self.possessed_npc_id.take().is_some() {
            return Some((
                self.last_known_player_pos,
                self.last_known_player_yaw_deg.to_radians(),
                self.protagonist_name.clone(),
            ));
        }
        // Prefer nearest active representative of one of the other archetypes
        let mut sorted: Vec<_> = self
            .npcs
            .active_npcs
            .values()
            .filter(|n| n.alive)
            .collect();
        sorted.sort_by(|a, b| {
            a.position
                .distance_squared(current_player_pos)
                .partial_cmp(&b.position.distance_squared(current_player_pos))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let target = sorted.first()?;
        self.possessed_npc_id = Some(target.runtime_id);
        let msg = format!("Possessione: {} (F7 per tornare a {})", target.def.display_name, self.protagonist_name);
        self.notifications.push(
            GameplayNotificationCategory::QuestUpdated,
            "possession",
            "POSSESSIONE PERSONAGGIO",
            msg,
            75,
            2.6,
            None,
        );
        Some((
            target.position,
            target.yaw_deg.to_radians(),
            target.def.display_name.clone(),
        ))
    }

    fn handle_ui_command(
        &mut self,
        cmd: UiGameplayCommand,
        player_pos: Vec3,
        player_yaw_rad: f32,
        out: &mut UnifiedSessionFrameOutput,
    ) {
        match cmd {
            UiGameplayCommand::SelectDialogueChoice { choice_index } => {
                if let Some(ref dlg_st) = self.active_dialogue_ui {
                    let sid = dlg_st.session_id;
                    let did = dlg_st.dialogue_id.clone();
                    let Some(choice) = dlg_st.choices.get(choice_index).filter(|c| c.available) else {
                        return;
                    };
                    let graph_choice_idx = choice.index;
                    if let Some(comp) = self.compiled_dialogues.get(&did).cloned() {
                        let wq = self.build_world_query();
                        if let Ok(dirs) =
                            self.dialogues
                                .select_choice(sid, graph_choice_idx, &comp, &wq)
                        {
                            self.apply_dialogue_directives(sid, &did, dirs);
                        }
                    }
                }
            }
            UiGameplayCommand::ActivateAbilitySlot { slot_index } => {
                if slot_index >= 4 || self.ui.blocks_gameplay_input() || self.dialogues.blocks_player_combat() {
                    return;
                }
                let _ = self.trigger_combat_attack(
                    (slot_index as usize) + self.first_skill,
                    player_pos,
                    player_yaw_rad,
                );
            }
            UiGameplayCommand::EquipFromInventory {
                from_slot,
                equip_slot,
                ..
            } => {
                let idx = from_slot as usize;
                if let Some(inst) = self.inventory.items.get(idx).cloned() {
                    let item_id = inst.def_id;
                    let logical_slot = if equip_slot.contains("Weapon") {
                        "MainHand".to_string()
                    } else if equip_slot.contains("Accessory") {
                        "Accessory1".to_string()
                    } else {
                        "Body".to_string()
                    };
                    let _ = self.inventory.remove_item(&item_id, 1);
                    if let Some(prev_id) = self
                        .equipment
                        .equipped_slots
                        .insert(logical_slot, item_id.clone())
                    {
                        if let Some(prev_def) = self.item_defs.get(&prev_id).cloned() {
                            let _ = self.inventory.add_item(&prev_def, 1, &self.item_defs);
                        }
                    }
                    let wq = self.build_world_query();
                    self.quests.notify_objective_event(
                        None,
                        &CanonicalObjectiveKind::EquipItem,
                        &item_id,
                        1,
                        &wq,
                        &self.dialogues.memory,
                        &mut self.world_state,
                    );
                }
            }
            UiGameplayCommand::MoveOrSwapInventorySlot {
                from_slot, to_slot, ..
            } => {
                let a = from_slot as usize;
                let b = to_slot as usize;
                if a < self.inventory.items.len() && b < self.inventory.items.len() && a != b {
                    self.inventory.items.swap(a, b);
                }
            }
            UiGameplayCommand::CustomHook { hook_name, payload } => match hook_name.as_str() {
                "ui.menu.continue" | "ui.menu.new_game" => {
                    self.ui.pop_layer("MainMenu");
                }
                "ui.menu.load_game" | "ui.pause.load" => {
                    let p = self.default_quicksave_path();
                    if self.load_quicksave(&p).is_ok() {
                        self.ui.pop_layer("MainMenu");
                        self.ui.pop_layer("Pause");
                    }
                }
                "ui.menu.quit" => {
                    self.pending_quit = true;
                    out.requested_quit = true;
                }
                "ui.pause.resume" => {
                    self.ui.pop_layer("Pause");
                }
                "ui.pause.save" => {
                    let p = self.default_quicksave_path();
                    let _ = self.save_quicksave(&p);
                }
                "ui.pause.inventory" => {
                    self.ui.pop_layer("Pause");
                    self.ui.push_layer("Inventory", UiLayerKind::Modal);
                }
                "ui.pause.main_menu" => {
                    self.ui.pop_layer("Pause");
                    self.ui.push_layer("MainMenu", UiLayerKind::Menu);
                }
                "ui.inventory.select_slot" => {
                    if let Some(sidx) = payload.get("slot_index").and_then(|v| v.as_u64()) {
                        if sidx < 100 {
                            self.selected_inventory_slot = sidx as usize;
                        }
                    }
                }
                "ui.inventory.use_selected" => {
                    let _ = self.equip_or_use_inventory_slot(self.selected_inventory_slot);
                }
                "ui.inventory.close" => {
                    self.ui.pop_layer("Inventory");
                }
                "ui.quest.select" => {
                    if let Some(idx) = payload.get("index").and_then(|v| v.as_u64()) {
                        // Hidden locked quests are filtered out of the visible list.
                        let journal = self.quests.build_ui_view_model();
                        if let Some((qid, ..)) = journal.journal_entries.get(idx as usize) {
                            self.quests.tracked_quest_id = Some(qid.clone());
                        }
                    }
                }
                "ui.quest.close" => {
                    self.ui.pop_layer("QuestJournal");
                }
                "ui.shop.select" => {
                    if let Some(idx) = payload.get("index").and_then(|v| v.as_u64()) {
                        self.selected_shop_idx = idx as usize;
                    }
                }
                "ui.shop.buy" => {
                    if let Some(ref sid) = self.active_shop_id.clone() {
                        let wq = self.build_world_query();
                        let rep = wq
                            .faction_reputations
                            .get(
                                self.shops
                                    .get(sid)
                                    .map(|s| s.faction_id.as_str())
                                    .unwrap_or(""),
                            )
                            .copied()
                            .unwrap_or(0) as i32;
                        if let Some(shop) = self.shops.get_mut(sid) {
                            if let Some(entry) = shop.entries.get(self.selected_shop_idx).cloned() {
                                match shop.buy_item(
                                    &entry.item_id,
                                    1,
                                    rep,
                                    &mut self.wallet,
                                    &mut self.inventory,
                                    &self.item_defs,
                                    &wq,
                                    &self.dialogues.memory,
                                ) {
                                    Ok(cost) => {
                                        self.notifications.push(
                                            GameplayNotificationCategory::RewardReceived,
                                            format!("buy::{}", entry.item_id),
                                            "ACQUISTO COMPLETATO",
                                            format!("-{} {}", cost, entry.currency_id),
                                            70,
                                            2.4,
                                            None,
                                        );
                                    }
                                    Err(err) => {
                                        self.notifications.push(
                                            GameplayNotificationCategory::InteractionFailed,
                                            "buy_err",
                                            "ACQUISTO NON RIUSCITO",
                                            err,
                                            80,
                                            2.6,
                                            None,
                                        );
                                    }
                                }
                            }
                        }
                    }
                }
                "ui.shop.sell" => {
                    if let Some(ref sid) = self.active_shop_id.clone() {
                        let item_opt = self
                            .inventory
                            .items
                            .get(self.selected_inventory_slot)
                            .map(|i| i.def_id.clone());
                        if let (Some(iid), Some(shop)) = (item_opt, self.shops.get_mut(sid)) {
                            if let Ok(gain) = shop.sell_item(
                                &iid,
                                1,
                                &mut self.wallet,
                                &mut self.inventory,
                                &self.item_defs,
                            ) {
                                self.notifications.push(
                                    GameplayNotificationCategory::RewardReceived,
                                    format!("sell::{iid}"),
                                    "OGGETTO VENDUTO",
                                    format!("+{} crediti", gain),
                                    65,
                                    2.2,
                                    None,
                                );
                            }
                        }
                    }
                }
                "ui.shop.close" => {
                    self.ui.pop_layer("Shop");
                }
                "ui.map.close" => {
                    self.ui.pop_layer("WorldMap");
                }
                "ui.dialogue.advance" => {
                    if let Some(mut st) = self.active_dialogue_ui.take() {
                        let total = st.full_text.chars().count() as f32;
                        if st.revealed_chars < total {
                            st.revealed_chars = total;
                            self.active_dialogue_ui = Some(st);
                        } else if st.choices.is_empty() {
                            let sid = st.session_id;
                            let did = st.dialogue_id.clone();
                            self.active_dialogue_ui = Some(st);
                            if let Some(comp) = self.compiled_dialogues.get(&did).cloned() {
                                let wq = self.build_world_query();
                                let dirs = self.dialogues.advance_line(sid, &comp, &wq);
                                self.apply_dialogue_directives(sid, &did, dirs);
                            }
                        } else {
                            self.active_dialogue_ui = Some(st);
                        }
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }

    fn apply_interaction_results(
        &mut self,
        target_id: u64,
        results: Vec<InteractionResult>,
        ctx: &EngineContext,
        mut physics: Option<&mut DragonPhysicsWorld>,
        out: &mut UnifiedSessionFrameOutput,
    ) {
        let target_name = self
            .interaction
            .system
            .targets
            .get(&target_id)
            .map(|t| t.name.clone())
            .unwrap_or_default();

        for res in results {
            match res {
                InteractionResult::StartDialogue {
                    dialogue_id,
                    entry_node,
                } => {
                    if let Some(npc) = self.npcs.active_npcs.get(&target_id) {
                        let npc_pid = npc.def.persistent_id.clone();
                        let wq = self.build_world_query();
                        self.quests.notify_objective_event(
                            None,
                            &CanonicalObjectiveKind::TalkToNpc,
                            &npc_pid,
                            1,
                            &wq,
                            &self.dialogues.memory,
                            &mut self.world_state,
                        );
                    }
                    self.start_dialogue_by_id(&dialogue_id, entry_node);
                }
                InteractionResult::ShowMessage { speaker, text } => {
                    self.notifications.push(
                        GameplayNotificationCategory::NewAreaDiscovered,
                        format!("msg::{target_id}"),
                        speaker.unwrap_or_else(|| {
                            if target_name.is_empty() {
                                "ESAMINA".into()
                            } else {
                                target_name.clone()
                            }
                        }),
                        text,
                        60,
                        3.2,
                        None,
                    );
                }
                InteractionResult::GrantItem { item_id, quantity } => {
                    self.give_item_to_player(&item_id, quantity);
                    if let Some(&eid) = self.interactable_world_entities.get(&target_id) {
                        if let Some(ent) = ctx.world.write().get_mut(eid) {
                            ent.active = false;
                        }
                    }
                }
                InteractionResult::ConsumeItem { item_id, quantity } => {
                    let _ = self.inventory.remove_item(&item_id, quantity);
                }
                InteractionResult::SetWorldFlag { key, value } => {
                    self.world_state
                        .set_persistent(key, NarrativeValue::String(value));
                }
                InteractionResult::ToggleDoor {
                    open,
                    update_collider,
                } => {
                    if let Some(&eid) = self.interactable_world_entities.get(&target_id) {
                        {
                            let mut w = ctx.world.write();
                            if let Some(ent) = w.get_mut(eid) {
                                ent.transform.rotation = if open {
                                    Quat::from_rotation_y(1.45)
                                } else {
                                    Quat::IDENTITY
                                };
                            }
                        }
                        if update_collider && open {
                            if let Some(pw) = physics.as_deref_mut() {
                                pw.remove_body(eid);
                            }
                        }
                    }
                    self.notifications.push(
                        GameplayNotificationCategory::NewAreaDiscovered,
                        format!("door::{target_id}"),
                        if open { "PORTA APERTA" } else { "PORTA CHIUSA" },
                        target_name.clone(),
                        68,
                        2.4,
                        None,
                    );
                }
                InteractionResult::StartQuest { quest_id } => {
                    let wq = self.build_world_query();
                    let _ = self
                        .quests
                        .start_quest(&quest_id, &wq, &self.dialogues.memory);
                }
                InteractionResult::AdvanceQuestObjective {
                    quest_id: _,
                    objective_id,
                    delta,
                } => {
                    let wq = self.build_world_query();
                    self.quests.notify_objective_event(
                        None,
                        &CanonicalObjectiveKind::OpenDoor,
                        &objective_id,
                        delta.max(1),
                        &wq,
                        &self.dialogues.memory,
                        &mut self.world_state,
                    );
                    self.quests.notify_objective_event(
                        None,
                        &CanonicalObjectiveKind::Interact,
                        &objective_id,
                        delta.max(1),
                        &wq,
                        &self.dialogues.memory,
                        &mut self.world_state,
                    );
                }
                InteractionResult::OpenShop { shop_id, .. } => {
                    if self.shops.contains_key(&shop_id) {
                        self.active_shop_id = Some(shop_id);
                        self.ui.push_layer("Shop", UiLayerKind::Modal);
                    }
                }
                InteractionResult::PlayAudio { cue_id } => {
                    out.audio_cues.push(cue_id);
                }
                InteractionResult::SpawnVfx { effect_id } => {
                    out.vfx_cues.push((effect_id, self.last_known_player_pos));
                }
                _ => {}
            }
        }
    }

    fn execute_gameplay_action(
        &mut self,
        action: GameplayAction,
        out: &mut UnifiedSessionFrameOutput,
    ) {
        if !action.validate().valid {
            return;
        }
        match action {
            GameplayAction::OpenUi { screen_id } => {
                self.ui.push_layer(screen_id, UiLayerKind::Modal);
            }
            GameplayAction::CloseUi { screen_id } => {
                self.ui.pop_layer(&screen_id);
            }
            GameplayAction::ShowNotification {
                title,
                body,
                priority,
                ..
            } => {
                self.notifications.push(
                    GameplayNotificationCategory::NewAreaDiscovered,
                    format!("trig::{}", title),
                    title,
                    body,
                    priority,
                    3.2,
                    None,
                );
            }
            GameplayAction::StartDialogue { dialogue_id, .. } => {
                self.start_dialogue_by_id(&dialogue_id, None);
            }
            GameplayAction::EndDialogue { .. } => {
                self.active_dialogue_ui = None;
                self.ui.pop_layer("NpcDialogue");
            }
            GameplayAction::StartQuest { quest_id } => {
                let wq = self.build_world_query();
                let _ = self
                    .quests
                    .start_quest(&quest_id, &wq, &self.dialogues.memory);
            }
            GameplayAction::CompleteObjective {
                kind,
                target_key,
                delta,
                ..
            } => {
                let wq = self.build_world_query();
                self.quests.notify_objective_event(
                    None,
                    &kind,
                    &target_key,
                    delta.max(1),
                    &wq,
                    &self.dialogues.memory,
                    &mut self.world_state,
                );
            }
            GameplayAction::GiveItem { item_id, quantity } => {
                self.give_item_to_player(&item_id, quantity);
            }
            GameplayAction::RemoveItem { item_id, quantity } => {
                let _ = self.inventory.remove_item(&item_id, quantity);
            }
            GameplayAction::SetWorldFlag {
                key,
                value,
                persistent,
            } => {
                if persistent {
                    self.world_state.set_persistent(key, value);
                } else {
                    self.world_state.set_transient(key, value);
                }
            }
            GameplayAction::PlaySound { cue_id, .. } => {
                out.audio_cues.push(cue_id);
            }
            GameplayAction::SpawnVfx {
                effect_id,
                position,
                ..
            } => {
                out.vfx_cues.push((effect_id, Vec3::from_array(position)));
            }
            GameplayAction::SaveGame { slot_name } => {
                let p = self
                    .project_dir
                    .join("Saved/Saves")
                    .join(format!("{slot_name}.sav"));
                let _ = self.save_quicksave(&p);
            }
            GameplayAction::LoadGame { slot_name } => {
                let p = self
                    .project_dir
                    .join("Saved/Saves")
                    .join(format!("{slot_name}.sav"));
                let _ = self.load_quicksave(&p);
            }
            _ => {}
        }
    }

    fn drain_quest_rewards_and_world_mutations(
        &mut self,
        ctx: &EngineContext,
        mut physics: Option<&mut DragonPhysicsWorld>,
    ) {
        for qn in self.quests.notifications.drain(..) {
            let (cat, prio) = match qn.kind {
                crate::dragon_quest::QuestNotificationKind::QuestCompleted => {
                    (GameplayNotificationCategory::QuestCompleted, 95)
                }
                crate::dragon_quest::QuestNotificationKind::NewQuestAccepted => {
                    (GameplayNotificationCategory::QuestUpdated, 82)
                }
                _ => (GameplayNotificationCategory::QuestUpdated, 72),
            };
            self.notifications.push(
                cat,
                format!("qnotif::{}::{:?}", qn.quest_id, qn.kind),
                qn.quest_title,
                qn.detail,
                prio,
                3.4,
                None,
            );
        }

        let rewards: Vec<(String, QuestRewardSpec)> =
            self.quests.pending_rewards.drain(..).collect();
        for (_qid, rew) in rewards {
            match rew {
                QuestRewardSpec::Experience(amount) => self.grant_xp(amount),
                QuestRewardSpec::Currency {
                    currency_id,
                    amount,
                } => {
                    let _ = self.wallet.credit(&currency_id, amount);
                }
                QuestRewardSpec::Item { item_id, quantity } => {
                    self.give_item_to_player(&item_id, quantity);
                }
                QuestRewardSpec::Equipment {
                    item_id,
                    auto_equip_slot,
                } => {
                    self.give_item_to_player(&item_id, 1);
                    if let Some(slot) = auto_equip_slot {
                        self.equipment.equipped_slots.insert(slot, item_id);
                    }
                }
                QuestRewardSpec::ModifyReputation { faction_id, delta } => {
                    let e = self
                        .npcs
                        .social
                        .registry
                        .actor_reputation
                        .entry(self.player_actor_id)
                        .or_default()
                        .entry(faction_id)
                        .or_insert(0.0);
                    *e = (*e + delta as f32).clamp(-100.0, 100.0);
                }
                QuestRewardSpec::UnlockDialogue {
                    npc_id,
                    dialogue_id,
                } => {
                    for (&rid, inst) in &mut self.npcs.active_npcs {
                        if inst.def.persistent_id == npc_id {
                            inst.def.dialogue_id = Some(dialogue_id.clone());
                            if let Some(ext) = self
                                .interaction
                                .extensions
                                .get_mut(&(rid, "talk".to_string()))
                            {
                                ext.on_complete = vec![InteractionResult::StartDialogue {
                                    dialogue_id: dialogue_id.clone(),
                                    entry_node: None,
                                }];
                            }
                        }
                    }
                }
                QuestRewardSpec::MutateWorldState { key, value } => {
                    self.world_state.set_persistent(key, value);
                }
                QuestRewardSpec::UnlockArea { area_id } => {
                    self.world_state
                        .set_area_var(area_id, "unlocked", NarrativeValue::Bool(true));
                }
                _ => {}
            }
        }

        // Evaluate `WorldMutationRule`s (`WS56`)
        let wq = self.build_world_query();
        let reactions = self
            .world_state
            .evaluate_world_mutations(wq, &self.dialogues.memory);
        for react in reactions {
            match react {
                WorldReactionDirective::SetShopOpen { shop_id, open } => {
                    if let Some(sh) = self.shops.get_mut(&shop_id) {
                        sh.open = open;
                    }
                }
                WorldReactionDirective::OverrideNpcDialogue {
                    npc_persistent_id,
                    dialogue_id,
                } => {
                    for (&rid, inst) in &mut self.npcs.active_npcs {
                        if inst.def.persistent_id == npc_persistent_id {
                            inst.def.dialogue_id = Some(dialogue_id.clone());
                            if let Some(ext) = self
                                .interaction
                                .extensions
                                .get_mut(&(rid, "talk".to_string()))
                            {
                                ext.on_complete = vec![InteractionResult::StartDialogue {
                                    dialogue_id: dialogue_id.clone(),
                                    entry_node: None,
                                }];
                            }
                        }
                    }
                }
                WorldReactionDirective::SetDoorLocked {
                    door_actor_id,
                    locked,
                    open,
                } => {
                    if let Some(t) = self.interaction.system.targets.get_mut(&door_actor_id) {
                        t.set_flag("locked", if locked { "true" } else { "false" });
                        t.set_flag("open", if open { "true" } else { "false" });
                    }
                    if open {
                        if let Some(&eid) = self.interactable_world_entities.get(&door_actor_id) {
                            if let Some(pw) = physics.as_deref_mut() {
                                pw.remove_body(eid);
                            }
                            if let Some(ent) = ctx.world.write().get_mut(eid) {
                                ent.transform.rotation = Quat::from_rotation_y(1.45);
                            }
                        }
                    }
                }
                WorldReactionDirective::RelocateNpc {
                    npc_persistent_id,
                    new_position,
                } => {
                    for inst in self.npcs.active_npcs.values_mut() {
                        if inst.def.persistent_id == npc_persistent_id {
                            inst.position = Vec3::from_array(new_position);
                        }
                    }
                }
                WorldReactionDirective::SetFactionAttitude {
                    faction_a,
                    faction_b,
                    attitude,
                } => {
                    self.npcs
                        .social
                        .registry
                        .set_relation(faction_a, faction_b, attitude, true);
                }
                WorldReactionDirective::SetEntityActive {
                    entity_name,
                    active,
                } => {
                    let mut w = ctx.world.write();
                    if let Some(id) = w.find_by_name(&entity_name).map(|e| e.id) {
                        if let Some(ent) = w.get_mut(id) {
                            ent.active = active;
                        }
                    }
                }
                _ => {}
            }
        }
        let _ = CompareOp::Equals;
    }

    pub fn collect_target_candidates(&self, include_internal_hostiles: bool) -> Vec<TargetCandidateInput> {
        let mut out = Vec::new();
        for ext in &self.external_enemies {
            if !ext.alive {
                continue;
            }
            out.push(TargetCandidateInput {
                id: ext.id,
                physics_entity: ext.entity_id,
                name: ext.name.clone(),
                level: ext.level,
                portrait_asset: String::new(),
                kind: if ext.is_boss {
                    TargetEntityKind::Boss
                } else {
                    TargetEntityKind::Enemy
                },
                attitude: FactionAttitude::Hostile,
                position: ext.position,
                velocity: Vec3::ZERO,
                hurtbox_radius_m: if ext.is_boss { 0.65 } else { 0.45 },
                hurtbox_height_m: if ext.is_boss { 2.05 } else { 1.8 },
                facing_yaw_rad: None,
                current_hp: ext.hp,
                max_hp: ext.max_hp,
                threat_score: if ext.is_boss { 95.0 } else { 45.0 },
                priority: if ext.is_boss { 2.0 } else { 1.0 },
                alive: ext.alive,
                invulnerable: false,
                status_debuffs: Vec::new(),
                tags: HashSet::new(),
                custom_blueprint_score: 0.0,
            });
        }

        if include_internal_hostiles || self.external_enemies.is_empty() {
            for (&rid, inst) in &self.npcs.active_npcs {
                if !inst.alive || !matches!(inst.def.role, NpcRole::Hostile | NpcRole::Boss) {
                    continue;
                }
                let is_boss = inst.def.role == NpcRole::Boss;
                out.push(TargetCandidateInput {
                    id: rid,
                    physics_entity: inst.physics_entity,
                    name: inst.def.display_name.clone(),
                    level: inst.def.stats.level,
                    portrait_asset: inst.def.portrait_asset.clone(),
                    kind: if is_boss {
                        TargetEntityKind::Boss
                    } else {
                        TargetEntityKind::Enemy
                    },
                    attitude: FactionAttitude::Hostile,
                    position: inst.position,
                    velocity: inst.velocity,
                    hurtbox_radius_m: if is_boss { 0.65 } else { 0.45 },
                    hurtbox_height_m: if is_boss { 2.05 } else { 1.8 },
                    facing_yaw_rad: Some(inst.yaw_deg.to_radians()),
                    current_hp: inst.current_hp,
                    max_hp: inst.def.stats.max_hp,
                    threat_score: if is_boss { 95.0 } else { 45.0 },
                    priority: if is_boss { 2.0 } else { 1.0 },
                    alive: inst.alive,
                    invulnerable: false,
                    status_debuffs: Vec::new(),
                    tags: HashSet::new(),
                    custom_blueprint_score: 0.0,
                });
            }
        }
        out
    }

    fn update_cartography_and_projections(
        &mut self,
        player_pos: Vec3,
        player_yaw_rad: f32,
        camera: &Camera,
        viewport_wh: [f32; 2],
        candidates: &[TargetCandidateInput],
        out: &mut UnifiedSessionFrameOutput,
    ) {
        let [vw, vh] = [viewport_wh[0].max(1.0), viewport_wh[1].max(1.0)];
        self.ui.cartography.player_xz = [player_pos.x, player_pos.z];
        self.ui.cartography.player_yaw_rad = player_yaw_rad;
        self.ui.cartography.district_name = self.district_title.clone();
        self.ui.cartography.street_name = self.street_subtitle.clone();
        self.ui.cartography.special_border_active = self.active_ability_banner.is_some();

        let mut markers = Vec::new();
        for c in candidates {
            if !c.alive {
                continue;
            }
            markers.push(MapMarker {
                id: format!("enemy_{}", c.id),
                label: c.name.clone(),
                world_xz: [c.position.x, c.position.z],
                kind: MapMarkerKind::Hostile,
                floor: 0,
            });
        }
        for (&rid, inst) in &self.npcs.active_npcs {
            if !inst.alive || matches!(inst.def.role, NpcRole::Hostile | NpcRole::Boss) {
                continue;
            }
            markers.push(MapMarker {
                id: format!("npc_{rid}"),
                label: inst.def.display_name.clone(),
                world_xz: [inst.position.x, inst.position.z],
                kind: if inst.def.shop_id.is_some() {
                    MapMarkerKind::Shop
                } else {
                    MapMarkerKind::FriendlyNpc
                },
                floor: 0,
            });
        }

        let qvm = self.quests.build_ui_view_model();
        for (idx, (lbl, mpos, _)) in qvm.map_markers.iter().enumerate() {
            markers.push(MapMarker {
                id: format!("qobj_{idx}"),
                label: lbl.clone(),
                world_xz: [mpos[0], mpos[2]],
                kind: MapMarkerKind::QuestObjective,
                floor: 0,
            });
            if let Some(sp) =
                camera.project_to_screen(Vec3::from_array(*mpos) + Vec3::Y * 2.2, vw, vh)
            {
                let dist = player_pos.distance(Vec3::from_array(*mpos));
                if dist > 2.5 && dist < 140.0 {
                    out.projected_world_ui.push(ProjectedWorldUiItem::QuestPin {
                        screen_pos: sp,
                        label: lbl.clone(),
                        distance_m: dist,
                    });
                }
            }
        }
        // Show world-placed uncollected weapons (e.g. Explorer Guitar) on minimap & world HUD pin (`WS69`)
        for (wi, w) in self.weapons.iter().enumerate() {
            if w.state.is_on_world_ground() {
                markers.push(MapMarker {
                    id: format!("wpn_world_{wi}"),
                    label: w.spec.display_name.clone(),
                    world_xz: [w.world_position.x, w.world_position.z],
                    kind: MapMarkerKind::QuestObjective,
                    floor: 0,
                });
                let dist = player_pos.distance(w.world_position);
                if dist > 2.2 && dist < 45.0 {
                    if let Some(sp) = camera.project_to_screen(w.world_position + Vec3::Y * 1.15, vw, vh) {
                        out.projected_world_ui.push(ProjectedWorldUiItem::QuestPin {
                            screen_pos: sp,
                            label: w.spec.display_name.clone(),
                            distance_m: dist,
                        });
                    }
                }
            }
        }
        self.ui.cartography.markers = markers;

        let locked_id = self.targeting.hard_locked_target;
        for c in candidates {
            let dist = player_pos.distance(c.position);
            if dist > 45.0 {
                continue;
            }
            let is_locked = locked_id == Some(c.id);
            let head_world = c.position + Vec3::Y * (c.hurtbox_height_m + 0.12);
            let center_world = c.position + Vec3::Y * (c.hurtbox_height_m * 0.52);
            if let (Some(head_sp), Some(body_sp)) = (
                camera.project_to_screen(head_world, vw, vh),
                camera.project_to_screen(center_world, vw, vh),
            ) {
                let h_px = (body_sp[1] - head_sp[1]).abs().clamp(32.0, 220.0);
                let scale = (1.15 - dist / 55.0).clamp(0.72, 1.2);
                out.projected_world_ui
                    .push(ProjectedWorldUiItem::EnemyNameplate {
                        entity_id: c.id,
                        screen_pos: [head_sp[0], head_sp[1] - 10.0],
                        body_center_pos: body_sp,
                        body_half_size: [h_px * 0.46, h_px * 0.85],
                        name: c.name.clone(),
                        level: c.level,
                        hp: c.current_hp,
                        max_hp: c.max_hp,
                        is_boss: c.kind == TargetEntityKind::Boss,
                        is_elite: c.max_hp >= 220.0 && c.kind != TargetEntityKind::Boss,
                        locked_on: is_locked,
                        scale,
                    });
            } else if dist <= 22.0 {
                let to_enemy = c.position - player_pos;
                let rel_angle = to_enemy.x.atan2(-to_enemy.z) - player_yaw_rad;
                let cx = vw * 0.5 + rel_angle.sin() * (vw * 0.44);
                let cy = vh * 0.5 - rel_angle.cos() * (vh * 0.40);
                out.projected_world_ui
                    .push(ProjectedWorldUiItem::OffscreenIndicator {
                        edge_pos: [
                            cx.clamp(24.0, (vw - 24.0).max(24.0)),
                            cy.clamp(24.0, (vh - 24.0).max(24.0)),
                        ],
                        angle_rad: rel_angle - std::f32::consts::FRAC_PI_2,
                        is_boss: c.kind == TargetEntityKind::Boss,
                    });
            }
        }

        for b in &self.ambient_bubbles {
            if let Some(sp) = camera.project_to_screen(b.world_pos, vw, vh) {
                out.projected_world_ui
                    .push(ProjectedWorldUiItem::AmbientBubble {
                        screen_pos: sp,
                        speaker: b.speaker.clone(),
                        line: b.line.clone(),
                    });
            }
        }

        for fd in &self.floating_damage {
            if let Some(sp) = camera.project_to_screen(fd.world_pos, vw, vh) {
                out.projected_world_ui
                    .push(ProjectedWorldUiItem::DamageNumber {
                        screen_pos: sp,
                        amount: fd.amount,
                        is_critical: fd.is_critical,
                        age_norm: (fd.age_s / fd.duration_s.max(0.01)).clamp(0.0, 1.0),
                    });
            }
        }
    }

    fn update_interaction_prompt_widget(
        &mut self,
        pres: Option<&crate::dragon_interaction::InteractionPresentationState>,
    ) {
        if let Some(pr) = pres {
            self.ui.viewmodel.set_bool("Interaction.Available", true);
            self.ui.viewmodel.set_text(
                "Interaction.CurrentActionLabel",
                format!("{} — {}", pr.primary_option.label, pr.target_name),
            );
            for w in self.ui.tree.widgets.values_mut() {
                if let WidgetKind::InteractionPrompt {
                    ref mut key_glyph,
                    ref mut label,
                    ref mut hold_progress,
                    ref mut secondary_options,
                    ..
                } = w.kind
                {
                    w.visible = true;
                    *key_glyph = pr.primary_option.badge.primary_glyph.clone();
                    *label = format!("{}  •  {}", pr.primary_option.label, pr.target_name);
                    *hold_progress = pr.hold_progress_01;
                    *secondary_options = pr
                        .all_options
                        .iter()
                        .skip(1)
                        .map(|o| (o.badge.primary_glyph.clone(), o.label.clone()))
                        .collect();
                }
            }
        } else {
            self.ui.viewmodel.set_bool("Interaction.Available", false);
            for w in self.ui.tree.widgets.values_mut() {
                if matches!(w.kind, WidgetKind::InteractionPrompt { .. }) {
                    w.visible = false;
                }
            }
        }
    }

    fn set_string_list_mvvm(&mut self, path: &str, strings: Vec<String>) {
        let rows: Vec<BTreeMap<String, serde_json::Value>> = strings
            .iter()
            .map(|s| {
                let mut m = BTreeMap::new();
                m.insert("label".into(), serde_json::json!(s));
                m
            })
            .collect();
        self.ui.viewmodel.set_collection(path.to_string(), rows);
        self.ui
            .viewmodel
            .set_value(path.to_string(), serde_json::json!(strings));
    }

    /// Synchronizes all live gameplay states into `DragonUiRuntime`'s incremental `MvvmViewModelStore`
    /// and structured widget properties (`TargetPanel`, `DialoguePanel`, `Inventory`, `Shop`, `Toast`).
    pub fn sync_all_ui_bindings(&mut self) {
        self.ui.viewmodel.set_f32("Player.Health", self.player_hp);
        self.ui
            .viewmodel
            .set_f32("Player.MaxHealth", self.player_max_hp);
        self.ui
            .viewmodel
            .set_f32("Player.HealthTrail", self.player_hp_trail);
        self.ui
            .viewmodel
            .set_f32("Player.Shield", self.player_shield);
        self.ui
            .viewmodel
            .set_f32("Player.Energy", self.player_energy);
        self.ui
            .viewmodel
            .set_f32("Player.MaxEnergy", self.player_max_energy);
        let mood = if self.player_hp <= self.player_max_hp * 0.28 {
            "critical"
        } else if self.active_ability_banner.is_some() {
            "ultimate"
        } else if self.combo_hits > 0 {
            "combat"
        } else {
            "normal"
        };
        self.ui.viewmodel.set_text("Player.PortraitMood", mood);
        let wpn_badge = match self.weapons.get(self.active_weapon_idx) {
            Some(w) if w.state.is_in_hand() => format!("🎸 {}", w.spec.display_name),
            Some(w) if !w.state.is_on_world_ground() => format!("🎸 {} [R]", w.spec.display_name),
            _ => "✊ DISARMATO (Mani Nude)".to_string(),
        };
        self.ui.viewmodel.set_text("Player.WeaponState", wpn_badge);

        let special_abs: Vec<AttackData> = self.abilities.iter().skip(self.first_skill).take(4).cloned().collect();
        for i in 0..4 {
            let (cd_frac, cd_rem, cd_tot, en_cost, is_ready, dname, icon) =
                if let Some(ab) = special_abs.get(i) {
                    let rem = self
                        .ability_cooldowns
                        .get(&ab.attack_id)
                        .copied()
                        .unwrap_or(0.0);
                    let tot = ab.cooldown_s.max(0.01);
                    let frac = if ab.cooldown_s > 0.01 {
                        (rem / tot).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    let rdy = rem <= 0.01 && self.player_energy >= ab.energy_cost;
                    let ic = self
                        .ability_icons
                        .get(&ab.attack_id)
                        .cloned()
                        .unwrap_or_default();
                    (
                        frac,
                        rem,
                        ab.cooldown_s,
                        ab.energy_cost,
                        rdy,
                        ab.display_name.clone(),
                        ic,
                    )
                } else {
                    (0.0, 0.0, 1.0, 0.0, false, String::new(), String::new())
                };
            self.ui
                .viewmodel
                .set_f32(format!("Abilities.{i}.RemainingCooldown"), cd_frac);
            for w in self.ui.tree.widgets.values_mut() {
                if let WidgetKind::AbilitySlot {
                    slot_index,
                    ref mut display_name,
                    ref mut icon_asset,
                    ref mut cooldown_remaining,
                    ref mut cooldown_total,
                    ref mut energy_cost,
                    ready: ref mut slot_ready,
                    ..
                } = w.kind
                {
                    if slot_index as usize == i && !dname.is_empty() {
                        *display_name = dname.clone();
                        if !icon.is_empty() {
                            *icon_asset = icon.clone();
                        }
                        *cooldown_remaining = cd_rem;
                        *cooldown_total = cd_tot;
                        *energy_cost = en_cost;
                        *slot_ready = is_ready;
                    }
                }
            }
        }

        let locked_cand = self.targeting.hard_locked_target.and_then(|tid| {
            self.collect_target_candidates(true)
                .into_iter()
                .find(|c| c.id == tid && c.alive)
        });
        if let Some(tc) = locked_cand {
            let show_target = self.active_ability_banner.is_none();
            self.ui
                .viewmodel
                .set_bool("Targeting.HasTarget", show_target);
            self.ui
                .viewmodel
                .set_text("Target.DisplayName", tc.name.clone());
            self.ui.viewmodel.set_f32("Target.Health", tc.current_hp);
            self.ui.viewmodel.set_f32("Target.MaxHealth", tc.max_hp);
            for w in self.ui.tree.widgets.values_mut() {
                if let WidgetKind::TargetPanel {
                    ref mut target_name,
                    ref mut level,
                    ref mut hp,
                    ref mut max_hp,
                    ref mut is_boss,
                    ref mut locked_on,
                    ..
                } = w.kind
                {
                    *target_name = tc.name.clone();
                    *level = tc.level;
                    *hp = tc.current_hp;
                    *max_hp = tc.max_hp;
                    *is_boss = tc.kind == TargetEntityKind::Boss;
                    *locked_on = true;
                }
            }
        } else {
            self.ui.viewmodel.set_bool("Targeting.HasTarget", false);
        }

        if let Some((ref title, ref hint, _)) = self.active_ability_banner {
            self.ui.viewmodel.set_bool("Combat.BannerActive", true);
            self.ui
                .viewmodel
                .set_text("Combat.BannerTitle", title.clone());
            self.ui
                .viewmodel
                .set_text("Combat.BannerHint", hint.clone());
        } else {
            self.ui.viewmodel.set_bool("Combat.BannerActive", false);
        }
        self.ui
            .viewmodel
            .set_f32("Combat.ComboHits", self.combo_hits as f32);
        let rank = match self.combo_hits {
            0..=2 => "",
            3..=5 => "C • ROCK",
            6..=9 => "B • HEAVY",
            10..=15 => "A • THRASH",
            16..=24 => "S • BRUTAL",
            _ => "SSS • METAL GOD",
        };
        self.ui.viewmodel.set_text("Combat.ComboRank", rank);

        let qvm = self.quests.build_ui_view_model();
        self.ui
            .viewmodel
            .set_text("Quest.Title", qvm.tracked_title.clone());
        let active_obj_lines: Vec<String> = qvm
            .tracked_objectives
            .iter()
            .map(|(desc, cur, req, done)| {
                if *done {
                    format!("✓ {desc}")
                } else {
                    format!("{desc} ({cur}/{req})")
                }
            })
            .collect();
        self.set_string_list_mvvm("Quest.ActiveObjectives", active_obj_lines);
        let all_entries: Vec<String> = qvm
            .journal_entries
            .iter()
            .map(|(_, title, _, st)| format!("[{:?}] {}", st, title))
            .collect();
        self.set_string_list_mvvm("Quest.AllEntries", all_entries);
        // Preview the first visible entry without changing tracking or quest progress.
        let preview = qvm.journal_entries.iter()
            .find(|(id, ..)| Some(id) == self.quests.tracked_quest_id.as_ref())
            .or_else(|| qvm.journal_entries.first());
        let title = preview.map(|(_, title, ..)| title.as_str()).unwrap_or_default();
        self.ui.viewmodel.set_text("Journal.Title", title.to_owned());
        let details = if qvm.tracked_objectives.is_empty() {
            preview.and_then(|(id, ..)| self.quests.assets.get(id))
                .map(|asset| asset.summary.clone()).unwrap_or_default()
        } else {
            qvm.tracked_objectives.iter()
                .map(|(text, done, total, _)| format!("{text} ({done}/{total})"))
                .collect::<Vec<_>>().join("\n")
        };
        self.ui.viewmodel.set_text("Journal.Details", details);


        let loc_str = if self.street_subtitle.is_empty() {
            self.district_title.clone()
        } else {
            format!("{} • {}", self.district_title, self.street_subtitle)
        };
        self.ui.viewmodel.set_text("Location.DisplayLabel", loc_str);

        if let Some(ref dlg) = self.active_dialogue_ui {
            self.ui
                .viewmodel
                .set_text("Dialogue.SpeakerName", dlg.speaker.clone());
            self.ui
                .viewmodel
                .set_text("Dialogue.Text", dlg.full_text.clone());
            if let Some(screen) = self.ui.screens.get_mut("NpcDialogue") {
                for w in screen.widgets.values_mut() {
                    if let WidgetKind::DialoguePanel {
                        ref mut speaker_name,
                        ref mut speaker_title,
                        ref mut protagonist_portrait,
                        ref mut speaker_portrait,
                        ref mut rich_text,
                        ref mut visible_chars,
                        ref mut choices,
                        ref mut selected_choice,
                        ..
                    } = w.kind
                    {
                        *speaker_name = dlg.speaker.clone();
                        *speaker_title = dlg.speaker_title.clone();
                        *protagonist_portrait = if !dlg.player_portrait.is_empty() {
                            dlg.player_portrait.clone()
                        } else {
                            self.portrait_asset.clone()
                        };
                        *speaker_portrait = dlg.speaker_portrait.clone();
                        *rich_text = dlg.full_text.clone();
                        *visible_chars = dlg.revealed_chars.ceil() as usize;
                        *choices = dlg
                            .choices
                            .iter()
                            .map(|c| (c.text.clone(), c.available, c.disabled_reason.clone()))
                            .collect();
                        *selected_choice = dlg.selected_choice;
                    }
                }
            }
        }

        let sel_desc = self
            .inventory
            .items
            .get(self.selected_inventory_slot)
            .and_then(|inst| {
                let d = self.item_defs.get(&inst.def_id)?;
                Some(format!(
                    "[b]{}[/b] (x{})\nCategoria: {} • Peso: {:.2} kg\nEquipaggiabile: {} • Usabile: {}",
                    d.name,
                    inst.quantity,
                    d.category,
                    d.weight_kg,
                    if d.capabilities.equippable { "Sì" } else { "No" },
                    if d.capabilities.usable { "Sì" } else { "No" }
                ))
            })
            .unwrap_or_else(|| {
                "Seleziona un oggetto nella griglia oppure trascinalo sugli slot equipaggiamento.".into()
            });
        self.ui
            .viewmodel
            .set_text("Inventory.SelectedDescription", sel_desc);

        if let Some(inv_screen) = self.ui.screens.get_mut("Inventory") {
            for w in inv_screen.widgets.values_mut() {
                if let WidgetKind::Slot {
                    slot_index,
                    ref mut item_id,
                    ref mut count,
                    ..
                } = w.kind
                {
                    if slot_index < 100 {
                        if let Some(inst) = self.inventory.items.get(slot_index as usize) {
                            *item_id = Some(inst.def_id.clone());
                            *count = inst.quantity;
                        } else {
                            *item_id = None;
                            *count = 0;
                        }
                    } else {
                        let eq_key = match slot_index {
                            100 => "MainHand",
                            101 => "Accessory1",
                            _ => "Body",
                        };
                        if let Some(eq_id) = self.equipment.equipped_slots.get(eq_key) {
                            *item_id = Some(eq_id.clone());
                            *count = 1;
                        } else {
                            *item_id = None;
                            *count = 0;
                        }
                    }
                }
            }
        }

        self.ui.viewmodel.set_text(
            "Shop.WalletLabel",
            format!("Crediti: {}", self.wallet.balance("credits")),
        );
        if let Some(ref sid) = self.active_shop_id.clone() {
            if let Some(shop) = self.shops.get(sid) {
                let rows: Vec<String> = shop
                    .entries
                    .iter()
                    .map(|e| {
                        let nm = self
                            .item_defs
                            .get(&e.item_id)
                            .map(|d| d.name.as_str())
                            .unwrap_or(&e.item_id);
                        let st_lbl = e
                            .stock
                            .map(|s| format!(" [Stock: {s}]"))
                            .unwrap_or_default();
                        format!("{nm} — {} {}{st_lbl}", e.base_price, e.currency_id)
                    })
                    .collect();
                self.set_string_list_mvvm("Shop.Items", rows);
            }
        }

        if let Some(tid) = self.toast_widget_id {
            if let Some(top_notif) = self.notifications.visible_slice().first().copied() {
                let title = if top_notif.grouped_count > 1 {
                    format!("{} (x{})", top_notif.title, top_notif.grouped_count)
                } else {
                    top_notif.title.clone()
                };
                let detail = top_notif.detail.clone();
                if let Some(w) = self.ui.tree.widgets.get_mut(&tid) {
                    w.visible = true;
                    if let WidgetKind::NotificationToast {
                        title: ref mut wt,
                        subtitle: ref mut ws,
                        ..
                    } = w.kind
                    {
                        *wt = title;
                        *ws = detail;
                    }
                }
            } else if let Some(w) = self.ui.tree.widgets.get_mut(&tid) {
                w.visible = false;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dialogue_graph::{DialogueChoiceOption, DialogueNodeKind};

    #[test]
    fn unified_session_end_to_end_dialogue_quest_door_combat_shop_save_and_hot_reload() {
        std::thread::Builder::new()
            .stack_size(16 * 1024 * 1024)
            .spawn(|| {
                let tmp = std::env::temp_dir().join(format!(
                    "rde_m50_unified_test_{}",
                    uuid::Uuid::new_v4()
                ));
                let data_dir = tmp.join("Content/Data");
                let dlg_dir = tmp.join("Content/Dialogues");
                let q_dir = tmp.join("Content/Quests");
                std::fs::create_dir_all(data_dir.join("npcs")).unwrap();
                std::fs::create_dir_all(&dlg_dir).unwrap();
                std::fs::create_dir_all(&q_dir).unwrap();

                std::fs::write(
                    data_dir.join("abilities.json"),
                    r#"[{"attack_id":"act.strike","display_name":"Strike","animation_tag":"a","startup_s":0.01,"active_s":0.2,"recovery_s":0.1,"base_damage":45.0,"stamina_cost":0.0,"energy_cost":0.0,"cooldown_s":0.0,"hitbox":{"ArcSweep":{"range_mm":3000,"half_angle_deg":90}},"max_targets":4,"knockback_impulse":5.0,"launch_up_impulse":0.0,"reaction":"Flinch","hitstop_s":0.02,"camera_shake":0.1,"vfx_tag":"","audio_tag":"","next_combo_ids":[],"cinematic_fov_deg":null,"cinematic_time_scale":null}]"#,
                )
                .unwrap();

                let mut key_item = ItemDefinition::simple("key.room", "Room Key", 0.1, 1);
                key_item.category = "Quest".into();
                let mut tonic = ItemDefinition::simple("cons.tonic", "Tonic", 0.2, 5);
                tonic.capabilities.usable = true;
                let catalog = ProjectItemCatalog {
                    schema_version: 1,
                    equipment_slots: ProjectItemCatalog::default_slots(),
                    items: vec![key_item, tonic],
                    world_placements: vec![],
                };
                std::fs::write(
                    data_dir.join("items.json"),
                    serde_json::to_string_pretty(&catalog).unwrap(),
                )
                .unwrap();

                let shop = ShopDefinition {
                    shop_id: "shop.gear".into(),
                    display_name: "Gear Shop".into(),
                    faction_id: "Allies".into(),
                    open: false,
                    access_condition: Default::default(),
                    sell_back_ratio: 0.5,
                    restock_interval_s: 60.0,
                    restock_elapsed_s: 0.0,
                    entries: vec![crate::dragon_rpg_systems::ShopStockEntry {
                        item_id: "cons.tonic".into(),
                        base_price: 25,
                        currency_id: "credits".into(),
                        stock: Some(5),
                        max_stock: Some(5),
                        min_reputation_required: 0,
                    }],
                    recipes: vec![],
                };
                std::fs::write(
                    data_dir.join("shops.json"),
                    serde_json::to_string_pretty(&vec![shop]).unwrap(),
                )
                .unwrap();

                let rule = WorldMutationRule {
                    rule_id: "open_shop_on_trial_complete".into(),
                    once_only: true,
                    condition: crate::dialogue_graph::DialogueCompoundCondition::QuestState {
                        quest_id: "quest.trial".into(),
                        op: CompareOp::Equals,
                        state: "Completed".into(),
                    },
                    reactions: vec![WorldReactionDirective::SetShopOpen {
                        shop_id: "shop.gear".into(),
                        open: true,
                    }],
                };
                std::fs::write(
                    data_dir.join("world_mutations.json"),
                    serde_json::to_string_pretty(&vec![rule]).unwrap(),
                )
                .unwrap();

                let mut dg = DialogueGraph::new("dlg.giver");
                dg.start_node = 1;
                dg.add_node(
                    1,
                    DialogueNodeKind::Line {
                        speaker: "Mentor".into(),
                        speaker_title: String::new(),
                        portrait_id: String::new(),
                        player_portrait_id: String::new(),
                        text: "Ready for the trial?".into(),
                        loc_key: String::new(),
                        emotion: String::new(),
                        audio_id: None,
                        duration_sec: 1.5,
                        auto_advance: false,
                        world_space_bubble: false,
                        next: Some(2),
                    },
                );
                dg.add_node(
                    2,
                    DialogueNodeKind::PlayerChoice {
                        prompt: "Choose:".into(),
                        choices: vec![DialogueChoiceOption {
                            id: "accept".into(),
                            text: "Accept".into(),
                            loc_key: String::new(),
                            target_node: 3,
                            condition_var: None,
                            condition_expected: None,
                            compound_condition: Default::default(),
                            hide_when_unavailable: false,
                            disabled_reason: None,
                            once_only: false,
                            tooltip: None,
                        }],
                        timeout_sec: None,
                        timeout_default_index: None,
                    },
                );
                dg.add_node(
                    3,
                    DialogueNodeKind::GiveItem {
                        item_id: "key.room".into(),
                        quantity: 1,
                        take_from_player: false,
                        next: Some(4),
                    },
                );
                dg.add_node(
                    4,
                    DialogueNodeKind::StartQuest {
                        quest_id: "quest.trial".into(),
                        next: Some(5),
                    },
                );
                dg.add_node(5, DialogueNodeKind::End);
                std::fs::write(
                    dlg_dir.join("dlg_giver.dlg.json"),
                    serde_json::to_string_pretty(&dg).unwrap(),
                )
                .unwrap();

                let mut qg = QuestGraphAsset::new("quest.trial", "Trial Quest");
                qg.start_node = 1;
                qg.add_node(1, QuestGraphNodeKind::Start { next: Some(2) }, [0.0, 0.0]);
                qg.add_node(
                    2,
                    QuestGraphNodeKind::Objective {
                        objective: QuestObjectiveSpec {
                            objective_id: "kill_one".into(),
                            kind: CanonicalObjectiveKind::DefeatEnemy,
                            target_key: "*".into(),
                            description: "Defeat foe".into(),
                            required_count: 1,
                            current_count: 0,
                            optional: false,
                            hidden: false,
                            assigned_npc_id: None,
                            marker_pos: Some([0.0, 0.0, -4.0]),
                            marker_radius_m: 3.0,
                            timeout_s: None,
                            elapsed_s: 0.0,
                            extra_condition: Default::default(),
                        },
                        next: Some(3),
                    },
                    [200.0, 0.0],
                );
                qg.add_node(
                    3,
                    QuestGraphNodeKind::Reward {
                        transaction_id: "tx_trial_done".into(),
                        rewards: vec![QuestRewardSpec::Experience(120)],
                        next: Some(4),
                    },
                    [400.0, 0.0],
                );
                qg.add_node(4, QuestGraphNodeKind::Success, [600.0, 0.0]);
                std::fs::write(
                    q_dir.join("quest_trial.quest.json"),
                    serde_json::to_string_pretty(&qg).unwrap(),
                )
                .unwrap();

                let mut enemy = NpcDefinition::default();
                enemy.persistent_id = "enemy.foe_1".into();
                enemy.display_name = "Foe".into();
                enemy.faction_id = "Hostiles".into();
                enemy.role = NpcRole::Hostile;
                enemy.stats.max_hp = 35.0;
                enemy.spawn.spawn_position = [0.0, 0.0, -1.6];
                std::fs::write(
                    data_dir.join("npcs/foe.npc.json"),
                    serde_json::to_string_pretty(&enemy).unwrap(),
                )
                .unwrap();

                let ctx = EngineContext::new();
                let mut sess = UnifiedGameplaySession::load_from_project_dir(&tmp, &ctx, false);

                assert_eq!(sess.first_skill, 1);
                std::fs::write(data_dir.join("protagonist.json"), r#"{"dedicated_heavy_attack":true}"#).unwrap();
                let configured = UnifiedGameplaySession::load_from_project_dir(&tmp, &ctx, false);
                assert_eq!(configured.first_skill, 2);

                assert!(sess.start_dialogue_by_id("dlg.giver", None));
                assert!(sess.ui.is_layer_open("NpcDialogue"));
                sess.ui.pending_commands.push(UiGameplayCommand::CustomHook {
                    hook_name: "ui.dialogue.advance".into(),
                    payload: serde_json::json!({}),
                });
                let cam = Camera::default();
                sess.tick(
                    0.1,
                    Vec3::ZERO,
                    0.0,
                    &cam,
                    [1920.0, 1080.0],
                    &ctx,
                    None,
                    true,
                );
                sess.ui.pending_commands.push(UiGameplayCommand::CustomHook {
                    hook_name: "ui.dialogue.advance".into(),
                    payload: serde_json::json!({}),
                });
                sess.tick(
                    0.1,
                    Vec3::ZERO,
                    0.0,
                    &cam,
                    [1920.0, 1080.0],
                    &ctx,
                    None,
                    true,
                );
                sess.ui
                    .pending_commands
                    .push(UiGameplayCommand::SelectDialogueChoice { choice_index: 0 });
                sess.tick(
                    0.1,
                    Vec3::ZERO,
                    0.0,
                    &cam,
                    [1920.0, 1080.0],
                    &ctx,
                    None,
                    true,
                );
                assert!(!sess.ui.is_layer_open("NpcDialogue"));
                assert_eq!(sess.quests.tracked_quest_id.as_deref(), Some("quest.trial"));

                sess.loaded_player_clips = Some(HashSet::from(["Idle".into()]));
                let energy = sess.player_energy;
                let timer = sess.active_attack_remaining_s;
                assert!(sess.trigger_combat_attack(0, Vec3::ZERO, 0.0).is_none());
                sess.launch_direct_melee_swing("KickFront", 10., 2., 0.6, 1., 0., "", Vec3::ZERO, 0.);
                assert_eq!(sess.player_energy, energy);
                assert_eq!(sess.active_attack_remaining_s, timer);
                sess.loaded_player_clips = Some(HashSet::from([sess.abilities[0].animation_tag.clone()]));
                assert!(sess.trigger_combat_attack(0, Vec3::ZERO, 0.0).is_some());
                // This fixture has a hostile at z=-1.6. Supply the final pose
                // contact explicitly, as a bound runtime no longer invents one.
                sess.rendered_strike = Some((
                    Vec3::new(0.0, 1.05, -1.05), Vec3::new(0.0, 1.05, -1.35), 0.12,
                ));
                sess.tick(
                    0.05,
                    Vec3::ZERO,
                    0.0,
                    &cam,
                    [1920.0, 1080.0],
                    &ctx,
                    None,
                    true,
                );
                assert!(sess.shops["shop.gear"].open);
                assert_eq!(sess.player_level, 2);

                let save_p = sess.default_quicksave_path();
                sess.save_quicksave(&save_p).unwrap();
                sess.player_level = 1;
                sess.load_quicksave(&save_p).unwrap();
                assert_eq!(sess.player_level, 2);

                let bad_path = tmp.join("Content/Data/abilities.json");
                std::fs::write(&bad_path, "{ broken json ").unwrap();
                assert!(sess.reload_asset_file(&bad_path).is_err());
                assert_eq!(sess.abilities.len(), 1);

                let _ = std::fs::remove_dir_all(&tmp);
            })
            .unwrap()
            .join()
            .unwrap();
    }

    #[test]
    fn startup_facing_is_bounded_and_frame_rate_independent() {
        let assist = UnifiedGameplaySession::assisted_facing;
        assert!(assist(0.0, std::f32::consts::PI, 0.033).is_none());
        let seam = assist(179f32.to_radians(), -179f32.to_radians(), 0.033).unwrap();
        assert!((seam.to_degrees() - 181.0).abs() < 1e-3);
        for fps in [30, 60, 120] {
            let mut yaw = 0.0;
            let mut remaining = 0.12_f32;
            while remaining > 0.0 {
                let dt = remaining.min(1.0 / fps as f32);
                yaw = assist(yaw, 50f32.to_radians(), dt).unwrap();
                remaining -= dt;
            }
            assert!((yaw.to_degrees() - 28.8).abs() < 1e-3);
        }
    }

    #[test]
    fn lorenzo_unarmed_spawn_and_save_migration_and_possession_work() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../projects")
            .join(["Metallari", "VsTruzzi"].concat());
        let ctx = EngineContext::new();
        let mut phys = DragonPhysicsWorld::default();
        let mut sess = UnifiedGameplaySession::load_from_project_dir(&dir, &ctx, false);
        sess.ensure_world_entities_spawned(&ctx, Some(&mut phys), false);

        assert!(sess.protagonist_name.contains("Lorenzo"), "Protagonist must be Lorenzo");
        assert_eq!(sess.inventory.count_of("item.chitarra_explorer_iron_vein"), 0, "Lorenzo must spawn unarmed with no guitar in inventory");
        assert!(sess.weapons.iter().all(|w| w.state.is_on_world_ground()), "Explorer guitar must spawn on world ground");
        assert!(sess.equipment.equipped_slots.is_empty(), "No weapon equipped initially");

        let sw = sess.cycle_possession(Vec3::ZERO).expect("Possession should find active NPC");
        assert_ne!(sw.2, sess.protagonist_name);
        let back = sess.cycle_possession(sw.0).expect("Second F7 should return to Lorenzo");
        assert_eq!(back.2, sess.protagonist_name);

        let save_p = std::env::temp_dir().join("m52_migration_test_quicksave.sav");
        sess.save_quicksave(&save_p).unwrap();
        let mut raw = std::fs::read_to_string(&save_p).unwrap();
        raw = raw.replace("Lorenzo", "Salvo").replace("portrait_lorenzo_", "portrait_salvo_");
        std::fs::write(&save_p, raw).unwrap();
        sess.load_quicksave(&save_p).unwrap();
        let _ = std::fs::remove_file(&save_p);
        assert!(sess.protagonist_name.contains("Lorenzo"), "Loaded protagonist name stays migrated to Lorenzo");
    }

    #[test]
    fn connected_combat_physics_knockback_wall_slam_parry_block_zones_and_tekken_vfx() {
        use engine_animation::combat_reactions::ReactionPhase;
        use engine_core::dragon_input::InputContextKind;
        use engine_core::mesh::MeshData;
        use engine_core::world::Entity;

        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../projects")
            .join(["Metallari", "VsTruzzi"].concat());
        let ctx = EngineContext::new();
        let mut phys = DragonPhysicsWorld::default();
        ctx.insert_mesh("arena_floor", MeshData::cube(1.0));
        ctx.insert_mesh("arena_wall", MeshData::cube(1.0));
        {
            let mut w = ctx.world.write();
            let mut floor = Entity::new("ArenaFloor").with_mesh("arena_floor", "default");
            floor.transform.position = Vec3::new(0.0, -0.5, 0.0);
            floor.transform.scale = Vec3::new(60.0, 1.0, 60.0);
            w.spawn(floor);

            // Solid wall at z = +2.8 to verify wall collision, wall slam & wall-obstructed melee rejection
            let mut wall = Entity::new("TestBrickWall").with_mesh("arena_wall", "default");
            wall.transform.position = Vec3::new(0.0, 1.5, 2.8);
            wall.transform.scale = Vec3::new(10.0, 3.0, 0.6);
            w.spawn(wall);
        }
        phys.sync_world_static_colliders(&ctx.world.read(), &ctx.asset_registry.read());

        let mut sess = UnifiedGameplaySession::load_from_project_dir(&dir, &ctx, false);
        sess.ensure_world_entities_spawned(&ctx, Some(&mut phys), false);
        sess.loaded_player_clips = None; // Use deterministic headless sweep geometry
        sess.player_energy = 100.0;

        // Place a single hostile Truzzo cleanly in front of player against the z=+2.8 wall
        let hostile_id = *sess
            .npcs
            .active_npcs
            .iter()
            .find(|(_, n)| n.def.role == NpcRole::Hostile)
            .map(|(id, _)| id)
            .expect("Must have hostile NPC");
        for (&id, n) in &mut sess.npcs.active_npcs {
            if id == hostile_id {
                n.position = Vec3::new(0.0, 0.0, 1.45);
                n.home_position = n.position;
                n.current_hp = 500.0;
                n.def.stats.max_hp = 500.0;
                n.yaw_deg = 180.0;
            } else {
                n.alive = false;
                n.position = Vec3::new(50.0, 0.0, 50.0);
            }
        }

        let cam = Camera {
            position: Vec3::new(0.0, 2.0, -4.5),
            target: Vec3::new(0.0, 1.2, 1.5),
            fov_degrees: 60.0,
            ..Default::default()
        };

        // 1. Trigger heavy punch against hostile -> must emit Tekken VFX, hitstop, shake, continuous knockback & wall slam!
        assert!(sess.trigger_combat_attack(1, Vec3::ZERO, 0.0).is_some());
        let mut saw_vfx = false;
        let mut saw_hitstop = false;
        let mut saw_shake = false;
        let mut saw_reaction = false;
        for _ in 0..28 {
            let out = sess.tick(
                1.0 / 60.0,
                Vec3::ZERO,
                0.0,
                &cam,
                [1280.0, 720.0],
                &ctx,
                Some(&mut phys),
                true,
            );
            if !out.combat_vfx_bursts.is_empty() {
                saw_vfx = true;
            }
            if out.hitstop_s > 0.0 {
                saw_hitstop = true;
            }
            if out.camera_shake > 0.0 {
                saw_shake = true;
            }
            if sess.npcs.active_npcs[&hostile_id].hit_reaction.phase != ReactionPhase::None {
                saw_reaction = true;
            }
        }
        assert!(saw_vfx, "Heavy strike must emit Tekken CombatVfxBurst");
        assert!(saw_hitstop, "Heavy strike must emit hitstop_s > 0");
        assert!(saw_shake, "Heavy strike must emit camera_shake > 0");
        assert!(saw_reaction, "Hostile must enter HitReactionController reaction phase");
        assert!(
            sess.npcs.active_npcs[&hostile_id].position.z < 2.55,
            "Continuous knockback must respect solid wall at z=2.8 (pos.z={})",
            sess.npcs.active_npcs[&hostile_id].position.z
        );

        // 2. Wall obstruction: put hostile on the FAR side of the wall (z=+3.8) -> melee MUST NOT hit through wall
        let hp_before_wall = sess.npcs.active_npcs[&hostile_id].current_hp;
        sess.npcs.active_npcs.get_mut(&hostile_id).unwrap().position = Vec3::new(0.0, 0.0, 3.8);
        sess.ability_cooldowns.clear();
        let _ = sess.trigger_combat_attack(0, Vec3::ZERO, 0.0);
        for _ in 0..20 {
            sess.tick(
                1.0 / 60.0,
                Vec3::ZERO,
                0.0,
                &cam,
                [1280.0, 720.0],
                &ctx,
                Some(&mut phys),
                true,
            );
        }
        assert_eq!(
            sess.npcs.active_npcs[&hostile_id].current_hp,
            hp_before_wall,
            "Melee swing must NOT hit enemies through a solid wall"
        );

        // 3. Directional Dodge -> emits real world velocity impulse in player_impulse_vel
        {
            let mut di = ctx.dragon_input.write();
            di.begin_frame();
            di.set_axis_2d("Move", [-1.0, 0.0]);
            di.feed_digital_action("Dodge", true, 0.12);
        }
        let dodge_out = sess.tick(
            1.0 / 60.0,
            Vec3::ZERO,
            0.0,
            &cam,
            [1280.0, 720.0],
            &ctx,
            Some(&mut phys),
            true,
        );
        assert!(
            dodge_out.player_impulse_vel.length() > 5.0,
            "Dodge must emit directional velocity impulse (got {:?})",
            dodge_out.player_impulse_vel
        );
        assert_eq!(sess.dodge_clip_tag, "DodgeLeft");

        // 4. Perfect Parry & Unguarded Player Hit Reaction
        sess.dodge_remaining_s = 0.0;
        {
            let n = sess.npcs.active_npcs.get_mut(&hostile_id).unwrap();
            n.position = Vec3::new(0.0, 0.0, 1.15);
            n.behavior = CanonicalNpcBehavior::Attack;
            n.behavior_timer_s = crate::dragon_npc::NPC_STRIKE_DURATION - 0.30;
            n.attack_contact_spent = false;
            n.hit_reaction = Default::default();
        }
        {
            let mut di = ctx.dragon_input.write();
            di.begin_frame();
            di.feed_digital_action("Dodge", false, 0.0);
            di.feed_digital_action("Block", true, 0.12);
        }
        let hp_pre_parry = sess.player_hp;
        let parry_out = sess.tick(
            1.0 / 60.0,
            Vec3::ZERO,
            0.0,
            &cam,
            [1280.0, 720.0],
            &ctx,
            Some(&mut phys),
            true,
        );
        assert_eq!(sess.player_hp, hp_pre_parry, "Perfect parry must deal 0 damage");
        assert!(
            parry_out
                .combat_vfx_bursts
                .iter()
                .any(|b| b.preset == "NS_Anime_EnergyShield"),
            "Perfect parry must emit NS_Anime_EnergyShield VFX"
        );
        assert_eq!(
            sess.npcs.active_npcs[&hostile_id].behavior,
            CanonicalNpcBehavior::Stagger,
            "Perfect parry must stagger the attacker"
        );

        // Unguarded hit from hostile -> deals damage, sets player_hit_reaction, knockback & VFX
        {
            let n = sess.npcs.active_npcs.get_mut(&hostile_id).unwrap();
            n.position = Vec3::new(0.0, 0.0, 1.05);
            n.knockback_vel = Vec3::ZERO;
            n.behavior = CanonicalNpcBehavior::Attack;
            n.behavior_timer_s = crate::dragon_npc::NPC_STRIKE_DURATION - 0.30;
            n.attack_contact_spent = false;
            n.hit_reaction = Default::default();
        }
        {
            let mut di = ctx.dragon_input.write();
            di.begin_frame();
            di.feed_digital_action("Block", false, 0.12);
        }
        sess.blocking_active = false;
        let hurt_out = sess.tick(
            1.0 / 60.0,
            Vec3::ZERO,
            0.0,
            &cam,
            [1280.0, 720.0],
            &ctx,
            Some(&mut phys),
            true,
        );
        let dbg_npc = &sess.npcs.active_npcs[&hostile_id];
        assert!(
            hurt_out.player_damage_taken > 0.0,
            "hurt_out dealt 0 dmg! pos={:?} alive={} behavior={:?} timer={:.3} strike_active={} spent={} range={:.2} block={} dodge={:.3} invuln={:.3} kb={:?}",
            dbg_npc.position,
            dbg_npc.alive,
            dbg_npc.behavior,
            dbg_npc.behavior_timer_s,
            dbg_npc.strike_active(),
            dbg_npc.attack_contact_spent,
            dbg_npc.def.stats.attack_range_m,
            sess.blocking_active,
            sess.dodge_remaining_s,
            sess.ability_invuln_rem_s,
            dbg_npc.knockback_vel
        );
        assert!(hurt_out.player_impulse_vel.length() > 1.5, "Enemy hit must knock player back");
        assert_ne!(sess.player_hit_reaction.phase, ReactionPhase::None);
        assert!(!hurt_out.combat_vfx_bursts.is_empty());

        // 5. Lethal wall slam -> sets Defeated reaction + emits wall_slam audio/VFX + advances quest kills
        let xp_before_slam = sess.player_xp;
        {
            let n = sess.npcs.active_npcs.get_mut(&hostile_id).unwrap();
            n.position = Vec3::new(0.0, 0.0, 2.05);
            n.current_hp = 5.0;
            n.alive = true;
            n.knockback_vel = Vec3::new(0.0, 0.0, 12.0);
            n.wall_slammed = false;
            n.hit_reaction = Default::default();
        }
        let mut saw_slam_kill_cue = false;
        for _ in 0..8 {
            let slam_out = sess.tick(
                1.0 / 60.0,
                Vec3::ZERO,
                0.0,
                &cam,
                [1280.0, 720.0],
                &ctx,
                Some(&mut phys),
                true,
            );
            if slam_out.audio_cues.iter().any(|c| c == "combat.wall_slam") {
                saw_slam_kill_cue = true;
            }
        }
        let slain_npc = &sess.npcs.active_npcs[&hostile_id];
        assert!(!slain_npc.alive, "Lethal wall slam must defeat low-HP NPC");
        assert_eq!(slain_npc.hit_reaction.phase, ReactionPhase::Defeated);
        assert!(saw_slam_kill_cue, "Wall slam must emit combat.wall_slam audio");
        assert!(sess.player_xp > xp_before_slam, "Lethal wall slam must award XP/kill notification");
        let _ = InputContextKind::Gameplay;
    }
}
