//! Generic Data-Driven Action RPG Combat Runtime, 4-Hit Melee Weapon Combo, Sweep Hitboxes,
//! Weapon Ribbon Trail, World-Space Pooled Floating Combat Text, Combo Style Rank UI,
//! Compact MMORPG Action Bar (46x46 px + Radial Cooldown + Tooltips), Overhead Enemy HUD,
//! and Urban Radar Minimap (`engine_editor::action_rpg_pie`).
//!
//! 100% game-agnostic: activates automatically for any project shipping `Content/Data/abilities.json`.

use engine_core::camera::Camera;
use engine_gameplay::action_combat::{
    evaluate_attack_hits, AttackData, CharacterProgression, CinematicAbilityState, ComboTracker,
    StyleRank, TargetingSystem,
};
use engine_world::cartography::{
    AreaKind, CartographicMapData, GeographicLocation, GeographicLocationQuery, MapPoiKind,
    RoadClass,
};
use glam::{Quat, Vec3, Vec4};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use crate::ui_design_system::{
    draw_angled_panel, draw_compact_boss_bar, draw_segmented_energy_bar, draw_slanted_health_bar,
    MetalAnimePalette,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PortraitMood {
    Normal,
    Combat,
    Attack,
    Damaged,
    CriticalHp,
    Skill,
    Ultimate,
    Victory,
    Defeat,
}

impl PortraitMood {
    pub fn label(self) -> &'static str {
        match self {
            Self::Normal => "IN ESPLORAZIONE",
            Self::Combat => "IN COMBATTIMENTO",
            Self::Attack => "ATTACCO IN CORSO",
            Self::Damaged => "COLPITO",
            Self::CriticalHp => "SALUTE CRITICA",
            Self::Skill => "ABILITÀ ATTIVA",
            Self::Ultimate => "ULTIMATE!",
            Self::Victory => "VITTORIA",
            Self::Defeat => "SCONFITTA",
        }
    }

    pub fn border_color(self) -> egui::Color32 {
        match self {
            Self::Normal => MetalAnimePalette::STEEL_BORDER,
            Self::Combat | Self::Attack => MetalAnimePalette::AMBER,
            Self::Damaged | Self::CriticalHp | Self::Defeat => MetalAnimePalette::CRIMSON,
            Self::Skill => MetalAnimePalette::CYAN,
            Self::Ultimate | Self::Victory => MetalAnimePalette::GOLD,
        }
    }
}

#[derive(Debug, Clone)]
pub struct FullMapState {
    pub open: bool,
    pub pan_xz: [f32; 2],
    pub zoom_px_per_m: f32,
    pub search_query: String,
    pub show_buildings: bool,
    pub show_roads: bool,
    pub show_pois: bool,
    pub show_non_playable: bool,
    pub custom_waypoint_xz: Option<[f32; 2]>,
}

impl Default for FullMapState {
    fn default() -> Self {
        Self {
            open: false,
            pan_xz: [0.0, 0.0],
            zoom_px_per_m: 1.15,
            search_query: String::new(),
            show_buildings: true,
            show_roads: true,
            show_pois: true,
            show_non_playable: true,
            custom_waypoint_xz: None,
        }
    }
}

/// Visual category for World-Space Floating Combat Text palette.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum CombatTextKind {
    Normal,
    Heavy,
    Critical,
    Energy,
    Heal,
    EnergyGain,
    Blocked,
}

impl CombatTextKind {
    pub fn color(self) -> egui::Color32 {
        match self {
            Self::Normal => egui::Color32::WHITE,
            Self::Heavy => egui::Color32::from_rgb(255, 162, 52),
            Self::Critical => egui::Color32::from_rgb(255, 232, 48),
            Self::Energy => egui::Color32::from_rgb(198, 108, 255),
            Self::Heal => egui::Color32::from_rgb(82, 255, 138),
            Self::EnergyGain => egui::Color32::from_rgb(56, 232, 255),
            Self::Blocked => egui::Color32::from_rgb(172, 178, 194),
        }
    }
}

#[derive(Debug, Clone)]
pub struct FloatingCombatText {
    pub active: bool,
    pub text: String,
    pub world_pos: Vec3,
    pub vel: Vec3,
    pub age_s: f32,
    pub duration_s: f32,
    pub kind: CombatTextKind,
    pub scale_mult: f32,
}

impl Default for FloatingCombatText {
    fn default() -> Self {
        Self {
            active: false,
            text: String::new(),
            world_pos: Vec3::ZERO,
            vel: Vec3::ZERO,
            age_s: 0.0,
            duration_s: 1.0,
            kind: CombatTextKind::Normal,
            scale_mult: 1.0,
        }
    }
}

/// 4-Hit LMB Melee Weapon Combo State Machine with input buffering, active-frame sweep window,
/// duplicate-hit prevention (`attack_instance_id`) and smooth socket/stance interpolation.
#[derive(Debug, Clone, Default)]
#[allow(dead_code)]
pub struct MeleeComboState {
    /// 0 = idle/sheathed, 1..=4 = active combo step (1: Right Slash, 2: Left Backhand, 3: Overhead Slam, 4: 360 Finisher)
    pub step: u8,
    pub elapsed_s: f32,
    pub duration_s: f32,
    pub active_start_s: f32,
    pub active_end_s: f32,
    pub combo_window_s: f32,
    pub buffered_next: bool,
    pub attack_instance_id: u64,
    pub hit_enemies_this_swing: HashSet<u64>,
    pub prev_weapon_base: Option<Vec3>,
    pub prev_weapon_tip: Option<Vec3>,
    pub combat_stance_timer_s: f32,
    pub current_weapon_pos: Vec3,
    pub current_weapon_rot: Quat,
    pub initialized_weapon_pose: bool,
    pub hitstop_remaining_s: f32,
    pub debug_draw_hitbox: bool,
}

#[allow(dead_code)]
impl MeleeComboState {
    pub fn step_spec(step: u8) -> (&'static str, f32, f32, f32, f32, f32, [f32; 3]) {
        // (name, duration, active_start, active_end, base_damage, crit_chance, trail_rgb)
        match step {
            1 => (
                "Fendente Destro",
                0.34,
                0.08,
                0.22,
                24.0,
                0.16,
                [0.92, 0.88, 1.0],
            ),
            2 => (
                "Rovescio Sinistro",
                0.36,
                0.09,
                0.24,
                28.0,
                0.18,
                [0.85, 0.65, 1.0],
            ),
            3 => (
                "Fendente Verticale",
                0.44,
                0.12,
                0.29,
                42.0,
                0.24,
                [0.68, 0.22, 1.0],
            ),
            _ => (
                "Vortice Finale",
                0.56,
                0.14,
                0.40,
                64.0,
                0.36,
                [1.0, 0.16, 0.72],
            ),
        }
    }

    pub fn is_swinging(&self) -> bool {
        self.step > 0 && self.elapsed_s < self.duration_s
    }

    pub fn is_hitbox_active(&self) -> bool {
        self.step > 0
            && self.elapsed_s >= self.active_start_s
            && self.elapsed_s <= self.active_end_s
    }

    /// Triggers or buffers the next hit of the 4-hit melee combo. Returns `Some(step)` if a new swing started.
    pub fn request_attack(&mut self) -> Option<u8> {
        if self.is_swinging() {
            if self.elapsed_s >= self.active_start_s * 0.75 {
                self.buffered_next = true;
            }
            return None;
        }
        let next_step = if self.combo_window_s > 0.0 && self.step > 0 && self.step < 4 {
            self.step + 1
        } else {
            1
        };
        self.start_step(next_step);
        Some(next_step)
    }

    pub fn start_step(&mut self, step: u8) {
        let (_, dur, a0, a1, _, _, _) = Self::step_spec(step);
        self.step = step;
        self.elapsed_s = 0.0;
        self.duration_s = dur;
        self.active_start_s = a0;
        self.active_end_s = a1;
        self.combo_window_s = 1.05;
        self.buffered_next = false;
        self.attack_instance_id = self.attack_instance_id.wrapping_add(1);
        self.hit_enemies_this_swing.clear();
        self.prev_weapon_base = None;
        self.prev_weapon_tip = None;
        self.combat_stance_timer_s = 4.5;
    }

    pub fn tick(&mut self, dt: f32) -> Option<u8> {
        if self.hitstop_remaining_s > 0.0 {
            self.hitstop_remaining_s = (self.hitstop_remaining_s - dt).max(0.0);
        }
        self.combat_stance_timer_s = (self.combat_stance_timer_s - dt).max(0.0);
        if self.is_swinging() {
            self.elapsed_s += dt;
            if self.elapsed_s >= self.duration_s {
                self.prev_weapon_base = None;
                self.prev_weapon_tip = None;
                if self.buffered_next {
                    let next = if self.step < 4 { self.step + 1 } else { 1 };
                    self.start_step(next);
                    return Some(next);
                }
            }
        } else {
            self.combo_window_s = (self.combo_window_s - dt).max(0.0);
            if self.combo_window_s <= 0.0 {
                self.step = 0;
            }
        }
        None
    }
}

/// Project-specific data-driven VFX bindings loaded from `Content/Data/vfx_bindings.json` (`§2`, `§27`).
/// Keeps `engine_editor` and `engine_render` 100% free of hardcoded game or anime franchise names!
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct ProjectVfxBindings {
    pub light_hit_vfx: String,
    pub heavy_hit_vfx: String,
    pub weapon_hit_vfx: String,
    pub critical_hit_vfx: String,
    pub weapon_trail_color: [f32; 4],
    pub unarmed_trail_color: [f32; 4],
    pub dodge_vfx: String,
    pub parry_vfx: String,
    pub block_vfx: String,
    pub landing_vfx: String,
    pub enemy_stun_vfx: String,
    pub enemy_death_vfx: String,
    pub skill_slot_vfx: Vec<String>,
    pub vehicle_exhaust_vfx: String,
    pub vehicle_drift_vfx: String,
}

impl Default for ProjectVfxBindings {
    fn default() -> Self {
        Self {
            light_hit_vfx: "NS_Hit_Punch".into(),
            heavy_hit_vfx: "NS_Hit_Kick".into(),
            weapon_hit_vfx: "NS_Hit_Weapon".into(),
            critical_hit_vfx: "NS_Hit_Shockwave".into(),
            weapon_trail_color: [0.95, 0.25, 0.88, 0.95],
            unarmed_trail_color: [0.18, 0.88, 1.0, 0.90],
            dodge_vfx: "NS_Anime_Teleport".into(),
            parry_vfx: "NS_Debris_MetalSparks".into(),
            block_vfx: "NS_Anime_EnergyShield".into(),
            landing_vfx: "NS_Hit_LandingDust".into(),
            enemy_stun_vfx: "NS_Game_Stun".into(),
            enemy_death_vfx: "NS_Anime_Dissolve".into(),
            skill_slot_vfx: vec![
                "NS_Anime_EnergyWave".into(),
                "NS_Anime_ElectricAura".into(),
                "NS_Anime_DimensionSlash".into(),
                "COMP_CinematicEnergyBlast".into(),
            ],
            vehicle_exhaust_vfx: "NS_Env_ExhaustSmoke".into(),
            vehicle_drift_vfx: "NS_Env_TireSmoke".into(),
        }
    }
}

pub struct ActionRpgPieState {
    pub enabled: bool,
    pub player_entity_name: String,
    pub project_title: String,
    pub protagonist_name: String,
    pub protagonist_subtitle: String,
    pub minimap_title: String,
    pub minimap_subtitle: String,
    pub quest_title: String,
    pub quest_objective: String,
    pub enemies_total: usize,
    pub enemies_defeated: usize,
    pub quest_completed: bool,
    pub abilities: Vec<AttackData>,
    pub cooldowns: HashMap<String, f32>,
    pending_ability: Option<PendingAbility>,
    pub combo: ComboTracker,
    pub combo_total_damage: f32,
    pub combo_variety_score: f32,
    pub last_attack_tag: String,
    pub targeting: TargetingSystem,
    pub progression: CharacterProgression,
    pub cinematic: CinematicAbilityState,
    pub melee: MeleeComboState,
    pub minimap_roads: Vec<([f32; 2], [f32; 2])>,
    pub minimap_buildings: Vec<Vec<[f32; 2]>>,
    pub cartography: CartographicMapData,
    pub geo_query: GeographicLocationQuery,
    pub current_location: GeographicLocation,
    pub last_district_banner: Option<(String, f32)>,
    pub last_street_anim: f32,
    pub debug_geo_overlay: bool,
    pub minimap_square: bool,
    pub minimap_rotate_with_player: bool,
    pub minimap_zoom_m: f32,
    pub full_map: FullMapState,
    pub quest_waypoint_xz: Option<[f32; 2]>,
    pub quest_banner: Option<(String, String, f32)>,
    pub hp_trail_frac: f32,
    pub boss_hp_trail_frac: f32,
    pub last_damaged_timer_s: f32,
    pub portrait_mood: PortraitMood,
    pub protagonist_hit_reaction: engine_animation::combat_reactions::HitReactionController,
    pub jump_phase: engine_animation::combat_reactions::JumpPhaseMachine,
    pub hud_mode: engine_ui::contextual_ui::HudContextMode,
    pub vehicle_hud: engine_ui::contextual_ui::VehicleHudState,
    pub active_prompt: Option<engine_ui::contextual_ui::ContextualPromptModel>,
    pub active_prompt_entity: Option<engine_core::world::EntityId>,
    pub weapon_equipped: bool,
    pub radial_menu: engine_ui::contextual_ui::RadialMenuState,
    pub notifications: engine_ui::contextual_ui::NotificationQueue,
    #[allow(dead_code)]
    pub tutorials: engine_ui::contextual_ui::ContextualTutorialTracker,
    pub fct_pool: Vec<FloatingCombatText>,
    pub world_time: engine_core::world_time::WorldTimeState,
    #[allow(dead_code)]
    pub vehicle_audio_rig: engine_audio::domain_systems::VehicleAudioRig,
    #[allow(dead_code)]
    pub vehicle_audio_accum_s: f32,
    #[allow(dead_code)]
    pub combat_audio: engine_audio::domain_systems::CombatAudioDirector,
    pub music_director: engine_audio::domain_systems::MusicStemDirector,
    pub last_vfx_flash_s: f32,
    pub last_vfx_color: [f32; 3],
    pub equipped_item_entity_id: Option<engine_core::world::EntityId>,
    pub equipped_item_def_id: Option<String>,
    pub world_item_bindings: HashMap<engine_core::world::EntityId, String>,
    pub cinematic_pose_clip: String,
    pub tag_registry: engine_gameplay::foundation::GameplayTagRegistry,
    pub attribute_schema: engine_gameplay::gas::AttributeSchemaAsset,
    pub universal_abilities: Vec<engine_gameplay::universal_gas::UniversalAbilityAsset>,
    pub item_catalog: engine_gameplay::items_inventory::ProjectItemCatalog,
    pub item_defs: HashMap<String, engine_gameplay::items_inventory::ItemDefinition>,
    pub player_combatant: engine_gameplay::unified_combat::UniversalCombatant,
    pub player_inventory: engine_gameplay::items_inventory::InventoryContainer,
    pub player_equipment: engine_gameplay::items_inventory::EquipmentComponent,
    pub player_skill_tree: engine_gameplay::items_inventory::SkillTree,
    pub player_progression: engine_gameplay::factions_progression::ProgressionTracker,
    pub projectile_pool: engine_gameplay::unified_combat::ProjectilePool,
    pub interaction_system: engine_gameplay::interaction::InteractionSystem,
    pub factions: engine_gameplay::factions_progression::FactionRegistry,
    pub mission_director: engine_gameplay::factions_progression::MissionAndMatchDirector,
    pub event_tracer: engine_gameplay::validator_refs::GameplayEventTracer,
    pub npc_archetype_specs: Vec<(String, f32, f32, f32, Vec<String>)>,
    pub debug_draw_hitboxes: bool,
    pub debug_draw_actor_states: bool,
    pub active_swept_capsule_viz: Option<(Vec3, Vec3, f32)>,
    pub combat_ctrl: engine_gameplay::advanced_combat::CombatController,
    pub unarmed_combo: engine_gameplay::advanced_combat::ComboGraphAsset,
    pub weapon_combo: engine_gameplay::advanced_combat::ComboGraphAsset,
    pub combo_asset_dir: Option<PathBuf>,
    pub unarmed_combo_load_error: Option<String>,
    pub weapon_combo_load_error: Option<String>,
    pub active_vehicle_id: Option<engine_core::world::EntityId>,
    pub active_vehicle_spec: engine_gameplay::vehicle::VehicleSpec,
    pub active_vehicle_asset: engine_gameplay::vehicle::VehicleAsset,
    pub active_vehicle_state: engine_gameplay::vehicle::VehicleState,
    pub active_vehicle_damage: engine_gameplay::vehicle::VehicleDamageState,
    pub previous_vehicle_contact: Option<engine_core::world::EntityId>,
    pub vehicle_contacted_characters: HashSet<engine_core::world::EntityId>,
    pub active_vehicle_cameras: Vec<engine_gameplay::vehicle_hierarchy::VehicleCameraSocket>,
    pub vehicle_cam_idx: usize,
    pub socket_bone_globals: Vec<glam::Mat4>,
    pub portrait_icon_path: Option<PathBuf>,
    pub skill_icon_paths: HashMap<String, PathBuf>,
    pub skill_sfx: HashMap<String, engine_audio::StereoBuffer>,
    pub vfx_bindings: ProjectVfxBindings,
    pub vehicle_vfx_accum_s: f32,
    pub ui_scale: f32,
    portrait_tex: Option<egui::TextureHandle>,
    skill_tex: HashMap<String, egui::TextureHandle>,
    icons_attempted: bool,
    cached_gps_route: Option<([f32; 2], [f32; 2], engine_world::cartography::GpsRoute)>,
    key_was_down: [bool; 24],
    rng_seed: u64,
}

#[derive(Debug, Clone)]
struct PendingAbility {
    attack: AttackData,
    elapsed_s: f32,
    hit_evaluated: bool,
}

impl Default for ActionRpgPieState {
    fn default() -> Self {
        let mut tag_registry =
            engine_gameplay::foundation::GameplayTagRegistry::preset_common_gameplay_tags();
        let attribute_schema =
            engine_gameplay::gas::AttributeSchemaAsset::standard_universal_template();
        let player_combatant = engine_gameplay::unified_combat::UniversalCombatant::new(
            1,
            "Player",
            "PlayerFaction",
            1,
            &mut tag_registry,
        );
        Self {
            enabled: false,
            // Resolve the controlled actor through its generic Player tag in PIE.
            // Project-specific character names belong to project content, not this state.
            player_entity_name: String::new(),
            project_title: String::new(),
            protagonist_name: String::new(),
            protagonist_subtitle: String::new(),
            minimap_title: String::new(),
            minimap_subtitle: String::new(),
            quest_title: String::new(),
            quest_objective: String::new(),
            enemies_total: 0,
            enemies_defeated: 0,
            quest_completed: false,
            abilities: Vec::new(),
            cooldowns: HashMap::new(),
            pending_ability: None,
            combo: ComboTracker::default(),
            combo_total_damage: 0.0,
            combo_variety_score: 0.0,
            last_attack_tag: String::new(),
            targeting: TargetingSystem::new(28.0),
            progression: CharacterProgression::default(),
            cinematic: CinematicAbilityState::default(),
            melee: MeleeComboState::default(),
            minimap_roads: Vec::new(),
            minimap_buildings: Vec::new(),
            cartography: CartographicMapData::default(),
            geo_query: GeographicLocationQuery::new(4.5),
            current_location: GeographicLocation::default(),
            last_district_banner: None,
            last_street_anim: 0.0,
            debug_geo_overlay: false,
            minimap_square: false,
            minimap_rotate_with_player: false,
            minimap_zoom_m: 80.0,
            full_map: FullMapState::default(),
            quest_waypoint_xz: Some([0.0, 0.0]),
            quest_banner: None,
            hp_trail_frac: 1.0,
            boss_hp_trail_frac: 1.0,
            last_damaged_timer_s: 0.0,
            portrait_mood: PortraitMood::Normal,
            protagonist_hit_reaction:
                engine_animation::combat_reactions::HitReactionController::default(),
            jump_phase: engine_animation::combat_reactions::JumpPhaseMachine::default(),
            hud_mode: engine_ui::contextual_ui::HudContextMode::OnFoot,
            vehicle_hud: engine_ui::contextual_ui::VehicleHudState::default(),
            active_prompt: None,
            active_prompt_entity: None,
            weapon_equipped: false,
            radial_menu: engine_ui::contextual_ui::RadialMenuState::default(),
            notifications: engine_ui::contextual_ui::NotificationQueue::default(),
            tutorials: engine_ui::contextual_ui::ContextualTutorialTracker::default(),
            fct_pool: vec![FloatingCombatText::default(); 48],
            world_time: {
                let mut wt = engine_core::world_time::WorldTimeState::default();
                wt.calendar.hour = 22;
                wt.calendar.minute = 0;
                wt.calendar.total_game_seconds = 22.0 * 3600.0;
                wt
            },
            vehicle_audio_rig: engine_audio::domain_systems::VehicleAudioRig::default(),
            vehicle_audio_accum_s: 0.0,
            combat_audio: engine_audio::domain_systems::CombatAudioDirector::default(),
            music_director: engine_audio::domain_systems::MusicStemDirector::default(),
            last_vfx_flash_s: 0.0,
            last_vfx_color: [0.65, 0.16, 1.0],
            equipped_item_entity_id: None,
            equipped_item_def_id: None,
            world_item_bindings: HashMap::new(),
            cinematic_pose_clip: String::new(),
            tag_registry,
            attribute_schema,
            universal_abilities: Vec::new(),
            item_catalog: engine_gameplay::items_inventory::ProjectItemCatalog {
                schema_version: 1,
                equipment_slots:
                    engine_gameplay::items_inventory::ProjectItemCatalog::default_slots(),
                items: Vec::new(),
                world_placements: Vec::new(),
            },
            item_defs: HashMap::new(),
            player_combatant,
            player_inventory: engine_gameplay::items_inventory::InventoryContainer::new(
                "player_inventory",
                engine_gameplay::items_inventory::InventoryPolicy::Combined {
                    max_slots: 32,
                    max_weight_kg: 120.0,
                },
            ),
            player_equipment: engine_gameplay::items_inventory::EquipmentComponent::with_slots(
                engine_gameplay::items_inventory::ProjectItemCatalog::default_slots(),
            ),
            player_skill_tree: engine_gameplay::items_inventory::SkillTree::default(),
            player_progression: engine_gameplay::factions_progression::ProgressionTracker::default(
            ),
            projectile_pool: engine_gameplay::unified_combat::ProjectilePool::with_capacity(256),
            interaction_system: engine_gameplay::interaction::InteractionSystem::new(8.0),
            factions: engine_gameplay::factions_progression::FactionRegistry::default(),
            mission_director:
                engine_gameplay::factions_progression::MissionAndMatchDirector::default(),
            event_tracer: engine_gameplay::validator_refs::GameplayEventTracer::with_capacity(256),
            npc_archetype_specs: Vec::new(),
            debug_draw_hitboxes: false,
            debug_draw_actor_states: false,
            active_swept_capsule_viz: None,
            combat_ctrl: engine_gameplay::advanced_combat::CombatController::new(1),
            unarmed_combo:
                engine_gameplay::advanced_combat::ComboGraphAsset::preset_unarmed_brawler(),
            weapon_combo: engine_gameplay::advanced_combat::ComboGraphAsset::preset_heavy_weapon(),
            combo_asset_dir: None,
            unarmed_combo_load_error: None,
            weapon_combo_load_error: None,
            active_vehicle_id: None,
            active_vehicle_spec: engine_gameplay::vehicle::VehicleSpec::preset(
                engine_gameplay::vehicle::VehicleKind::Sedan,
            ),
            active_vehicle_asset: engine_gameplay::vehicle::VehicleAsset::from_preset(
                "pie_sedan",
                engine_gameplay::vehicle::VehicleKind::Sedan,
            ),
            active_vehicle_state: engine_gameplay::vehicle::VehicleState::default(),
            active_vehicle_damage: engine_gameplay::vehicle::VehicleDamageState::healthy(4),
            previous_vehicle_contact: None,
            vehicle_contacted_characters: HashSet::new(),
            active_vehicle_cameras: Vec::new(),
            vehicle_cam_idx: 0,
            socket_bone_globals: Vec::new(),
            portrait_icon_path: None,
            skill_icon_paths: HashMap::new(),
            skill_sfx: HashMap::new(),
            vfx_bindings: ProjectVfxBindings::default(),
            vehicle_vfx_accum_s: 0.0,
            ui_scale: 1.0,
            portrait_tex: None,
            skill_tex: HashMap::new(),
            icons_attempted: false,
            cached_gps_route: None,
            key_was_down: [false; 24],
            rng_seed: 0x1337_BEEF_CAFE_0042,
        }
    }
}

fn load_wav_stereo_buffer(path: &Path) -> Option<engine_audio::StereoBuffer> {
    let bytes = std::fs::read(path).ok()?;
    if bytes.len() < 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return None;
    }
    let channels = u16::from_le_bytes([bytes[22], bytes[23]]) as usize;
    let sr = u32::from_le_bytes([bytes[24], bytes[25], bytes[26], bytes[27]]);
    let mut off = 12usize;
    while off + 8 <= bytes.len() {
        let id = &bytes[off..off + 4];
        let sz = u32::from_le_bytes([
            bytes[off + 4],
            bytes[off + 5],
            bytes[off + 6],
            bytes[off + 7],
        ]) as usize;
        off += 8;
        if id == b"data" {
            let end = (off + sz).min(bytes.len());
            let pcm = &bytes[off..end];
            let frame_bytes = (channels.max(1)) * 2;
            let n = pcm.len() / frame_bytes;
            let mut left = Vec::with_capacity(n);
            let mut right = Vec::with_capacity(n);
            for i in 0..n {
                let p = i * frame_bytes;
                let l = i16::from_le_bytes([pcm[p], pcm[p + 1]]) as f32 / 32768.0;
                let r = if channels >= 2 {
                    i16::from_le_bytes([pcm[p + 2], pcm[p + 3]]) as f32 / 32768.0
                } else {
                    l
                };
                left.push(l);
                right.push(r);
            }
            let peak_l = left.iter().fold(0.0_f32, |m, &s| m.max(s.abs()));
            let peak_r = right.iter().fold(0.0_f32, |m, &s| m.max(s.abs()));
            return Some(engine_audio::StereoBuffer {
                left,
                right,
                sample_rate: sr,
                peak_l,
                peak_r,
            });
        }
        off += sz;
    }
    None
}

fn load_egui_icon_texture(
    ui_ctx: &egui::Context,
    key: &str,
    path: &Path,
) -> Option<egui::TextureHandle> {
    let img = image::open(path).ok()?;
    let small = img
        .resize_exact(128, 128, image::imageops::FilterType::Triangle)
        .to_rgba8();
    let (w, h) = small.dimensions();
    let color_img =
        egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], small.as_raw());
    Some(ui_ctx.load_texture(key, color_img, egui::TextureOptions::LINEAR))
}

fn project_world_to_viewport(
    world_pos: Vec3,
    camera: &Camera,
    vp: egui::Rect,
) -> Option<egui::Pos2> {
    let aspect = (vp.width() / vp.height().max(1.0)).max(0.01);
    let vp_mat = camera.projection_matrix_vulkan(aspect) * camera.view_matrix();
    let clip: Vec4 = vp_mat * world_pos.extend(1.0);
    if clip.w <= 0.05 {
        return None;
    }
    let ndc = clip.truncate() / clip.w;
    if ndc.z < 0.0 || ndc.z > 1.0 || ndc.x.abs() > 1.35 || ndc.y.abs() > 1.35 {
        return None;
    }
    let sx = vp.left() + (ndc.x * 0.5 + 0.5) * vp.width();
    let sy = vp.top() + (ndc.y * 0.5 + 0.5) * vp.height();
    Some(egui::pos2(sx, sy))
}

fn load_optional_combo(
    path: &Path,
) -> Result<Option<engine_gameplay::advanced_combat::ComboGraphAsset>, String> {
    match std::fs::metadata(path) {
        Ok(_) => engine_gameplay::advanced_combat::ComboGraphAsset::load_from_file(path).map(Some),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

impl ActionRpgPieState {
    /// Loads camera sockets from the selected reference vehicle prefab.
    pub fn set_active_vehicle_camera_preset(
        &mut self,
        kind: engine_gameplay::vehicle::VehicleKind,
    ) {
        use engine_gameplay::vehicle::VehicleKind;
        use engine_gameplay::vehicle_hierarchy::HighFidelityVehiclePrefab as Prefab;

        let prefab = match kind {
            VehicleKind::UrbanBus => Some(Prefab::build_reference_urban_bus()),
            VehicleKind::Motorcycle => Some(Prefab::build_reference_motorcycle()),
            VehicleKind::ElectricScooter => Some(Prefab::build_reference_electric_scooter()),
            VehicleKind::CompactCar | VehicleKind::Sedan => {
                Some(Prefab::build_reference_automobile())
            }
            VehicleKind::ThreeWheeler
            | VehicleKind::Van
            | VehicleKind::Tram
            | VehicleKind::Boat => None,
        };
        self.set_active_vehicle_cameras(prefab.map(|prefab| prefab.cameras).unwrap_or_default());
    }

    /// Installs authored camera sockets from a runtime vehicle prefab and
    /// chooses a usable chase view, adding a fallback only if one is missing.
    pub fn set_active_vehicle_cameras(
        &mut self,
        cameras: Vec<engine_gameplay::vehicle_hierarchy::VehicleCameraSocket>,
    ) {
        self.active_vehicle_cameras = cameras;
        let chase_index = self.active_vehicle_cameras.iter().position(|camera| {
            !camera.interior_view && camera.id.to_ascii_lowercase().contains("chase")
        });
        if chase_index.is_none() {
            self.active_vehicle_cameras.push(
                engine_gameplay::vehicle_hierarchy::VehicleCameraSocket {
                    id: "FallbackChase".into(),
                    local_pos: [0.0, 3.7, -5.8],
                    look_dir: [0.0, -0.15, 1.0],
                    fov_deg: 68.0,
                    interior_view: false,
                },
            );
        }
        self.vehicle_cam_idx = chase_index
            .or_else(|| self.active_vehicle_cameras.len().checked_sub(1))
            .unwrap_or(0);
    }

    pub fn cycle_active_vehicle_camera(&mut self) {
        if !self.active_vehicle_cameras.is_empty() {
            self.vehicle_cam_idx = (self.vehicle_cam_idx + 1) % self.active_vehicle_cameras.len();
        }
    }

    pub fn active_vehicle_camera(
        &self,
    ) -> Option<&engine_gameplay::vehicle_hierarchy::VehicleCameraSocket> {
        self.active_vehicle_cameras.get(self.vehicle_cam_idx)
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Clear transient held-item/combat state after restoring the editor scene.
    /// Authored combo graphs and project configuration remain intact.
    pub fn reset_pickup_session(&mut self) {
        let entity_uid = self.combat_ctrl.entity_uid;
        self.combat_ctrl = engine_gameplay::advanced_combat::CombatController::new(entity_uid);
        self.equipped_item_entity_id = None;
        self.equipped_item_def_id = None;
        self.weapon_equipped = false;
        self.melee = MeleeComboState::default();
        self.active_swept_capsule_viz = None;
        self.active_prompt = None;
        self.active_prompt_entity = None;
        self.hud_mode = engine_ui::contextual_ui::HudContextMode::OnFoot;
        self.key_was_down = [false; 24];
    }

    pub fn next_rand_01(&mut self) -> f32 {
        self.rng_seed = self
            .rng_seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.rng_seed >> 40) as f32) / ((1u64 << 24) as f32)
    }

    /// Spawns a pooled World-Space Floating Combat Text entry (zero per-hit heap allocations!).
    pub fn spawn_fct(
        &mut self,
        world_pos: Vec3,
        text: impl Into<String>,
        kind: CombatTextKind,
        scale_mult: f32,
    ) {
        let jitter_x = (self.next_rand_01() - 0.5) * 0.9;
        let jitter_z = (self.next_rand_01() - 0.5) * 0.9;
        let slot_idx = self
            .fct_pool
            .iter()
            .position(|f| !f.active)
            .unwrap_or_else(|| {
                self.fct_pool
                    .iter()
                    .enumerate()
                    .max_by(|a, b| {
                        a.1.age_s
                            .partial_cmp(&b.1.age_s)
                            .unwrap_or(std::cmp::Ordering::Equal)
                    })
                    .map(|(i, _)| i)
                    .unwrap_or(0)
            });
        let slot = &mut self.fct_pool[slot_idx];
        slot.active = true;
        slot.text = text.into();
        slot.world_pos = world_pos + Vec3::new(jitter_x * 0.35, 0.25, jitter_z * 0.35);
        slot.vel = Vec3::new(jitter_x * 0.8, 1.85, jitter_z * 0.8);
        slot.age_s = 0.0;
        slot.duration_s = if kind == CombatTextKind::Critical {
            1.35
        } else {
            1.05
        };
        slot.kind = kind;
        slot.scale_mult = scale_mult;
    }

    pub fn record_combo_hit(&mut self, attack_tag: &str, actual_damage: f32) {
        if self.combo.hit_count == 0 {
            self.combo_total_damage = 0.0;
            self.combo_variety_score = 0.0;
        }
        self.combo.start_attack(attack_tag);
        self.combo.hit_count += 1;
        self.combo.decay_timer_s = 4.2;
        self.combo_total_damage += actual_damage;
        // Variety-aware Style Rank: repeating the exact same attack gives diminishing style points!
        let gain = if self.last_attack_tag == attack_tag {
            0.35
        } else {
            1.25
        };
        self.combo_variety_score = (self.combo_variety_score + gain).min(18.0);
        self.last_attack_tag = attack_tag.to_string();
    }

    pub fn style_rank_label(&self) -> (StyleRank, &'static str, egui::Color32) {
        let s = self.combo_variety_score;
        if s >= 14.0 {
            (
                StyleRank::SSS,
                "SSS — LEGENDARY",
                egui::Color32::from_rgb(255, 38, 175),
            )
        } else if s >= 11.0 {
            (
                StyleRank::SS,
                "SS — EXTREME",
                egui::Color32::from_rgb(212, 58, 255),
            )
        } else if s >= 8.0 {
            (
                StyleRank::S,
                "S — SUPREME",
                egui::Color32::from_rgb(255, 72, 92),
            )
        } else if s >= 5.5 {
            (
                StyleRank::A,
                "A — SAVAGE",
                egui::Color32::from_rgb(255, 168, 42),
            )
        } else if s >= 3.5 {
            (
                StyleRank::B,
                "B — BRUTAL",
                egui::Color32::from_rgb(0, 224, 255),
            )
        } else if s >= 1.8 {
            (
                StyleRank::C,
                "C — HEAVY",
                egui::Color32::from_rgb(130, 235, 145),
            )
        } else {
            (
                StyleRank::D,
                "D — WEAK",
                egui::Color32::from_rgb(185, 192, 210),
            )
        }
    }

    pub fn load_from_project_dir(&mut self, project_dir: &Path, project_name: &str) {
        self.reset();
        let data_dir = project_dir.join("Content").join("Data");
        self.combo_asset_dir = Some(data_dir.clone());
        match load_optional_combo(&data_dir.join("combo_unarmed.json")) {
            Ok(Some(graph)) => self.unarmed_combo = graph,
            Ok(None) => {}
            Err(error) => self.unarmed_combo_load_error = Some(error),
        }
        match load_optional_combo(&data_dir.join("combo_weapon.json")) {
            Ok(Some(graph)) => self.weapon_combo = graph,
            Ok(None) => {}
            Err(error) => self.weapon_combo_load_error = Some(error),
        }
        let ab_path = data_dir.join("abilities.json");
        if let Ok(txt) = std::fs::read_to_string(&ab_path) {
            if let Ok(list) = serde_json::from_str::<Vec<AttackData>>(&txt) {
                if !list.is_empty() {
                    for atk in &list {
                        let uab = engine_gameplay::universal_gas::UniversalAbilityAsset::from_legacy_attack_data(atk);
                        self.universal_abilities.push(uab);
                    }
                    self.abilities = list;
                    self.enabled = true;
                    self.project_title = project_name.to_string();
                }
            }
        }
        let uab_path = data_dir.join("abilities_universal.json");
        if let Ok(txt) = std::fs::read_to_string(&uab_path) {
            if let Ok(list) = serde_json::from_str::<
                Vec<engine_gameplay::universal_gas::UniversalAbilityAsset>,
            >(&txt)
            {
                for uab in list {
                    self.universal_abilities.retain(|a| a.id != uab.id);
                    self.universal_abilities.push(uab);
                }
                if !self.universal_abilities.is_empty() {
                    self.enabled = true;
                    self.project_title = project_name.to_string();
                }
            }
        }
        let attr_path = data_dir.join("attributes.json");
        if let Ok(txt) = std::fs::read_to_string(&attr_path) {
            if let Ok(schema) =
                serde_json::from_str::<engine_gameplay::gas::AttributeSchemaAsset>(&txt)
            {
                if let Ok(built) = schema.build_attribute_set() {
                    self.player_combatant.attributes = built;
                }
                self.attribute_schema = schema;
            }
        }
        for uab in self.universal_abilities.clone() {
            self.player_combatant
                .grant_ability(uab, &mut self.tag_registry);
        }
        let items_path = data_dir.join("items.json");
        if let Ok(catalog) =
            engine_gameplay::items_inventory::ProjectItemCatalog::load_from_file(&items_path)
        {
            if !catalog.equipment_slots.is_empty() {
                self.player_equipment =
                    engine_gameplay::items_inventory::EquipmentComponent::with_slots(
                        catalog.equipment_slots.clone(),
                    );
            }
            self.item_defs = catalog.into_definition_map();
            self.item_catalog = catalog;
        }
        let factions_path = data_dir.join("factions.json");
        if let Ok(freg) =
            engine_gameplay::factions_progression::FactionRegistry::load_from_file(&factions_path)
        {
            self.factions = freg;
        }
        let vfx_bind_path = data_dir.join("vfx_bindings.json");
        if let Ok(txt) = std::fs::read_to_string(&vfx_bind_path) {
            if let Ok(bindings) = serde_json::from_str::<ProjectVfxBindings>(&txt) {
                self.vfx_bindings = bindings;
            }
        }
        let protag_path = data_dir.join("protagonist.json");
        if let Ok(txt) = std::fs::read_to_string(&protag_path) {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&txt) {
                if let Some(n) = v["name"].as_str() {
                    self.protagonist_name = n.into();
                    self.player_combatant.display_name = n.into();
                }
                if let Some(fac) = v["faction"].as_str() {
                    self.player_combatant.faction_id = fac.into();
                }
                if let Some(cc) = v["cinematic_clip"].as_str() {
                    self.cinematic_pose_clip = cc.into();
                }
                if let Some(sub) = v["subtitle"].as_str() {
                    self.protagonist_subtitle = sub.into();
                }
                if let Some(mt) = v["minimap_title"].as_str() {
                    self.minimap_title = mt.into();
                }
                if let Some(ms) = v["minimap_subtitle"].as_str() {
                    self.minimap_subtitle = ms.into();
                }
                if let Some(rel) = v["portrait_icon"].as_str() {
                    let p = project_dir.join(rel);
                    if p.exists() {
                        self.portrait_icon_path = Some(p);
                    }
                }
                if let Some(icons) = v["skill_icons"].as_object() {
                    for (ab_id, val) in icons {
                        if let Some(rel) = val.as_str() {
                            let p = project_dir.join(rel);
                            if p.exists() {
                                self.skill_icon_paths.insert(ab_id.clone(), p);
                            }
                        }
                    }
                }
                if let Some(sfx_map) = v["skill_audio"].as_object() {
                    for (ab_id, val) in sfx_map {
                        if let Some(rel) = val.as_str() {
                            let p = project_dir.join(rel);
                            if let Some(buf) = load_wav_stereo_buffer(&p) {
                                self.skill_sfx.insert(ab_id.clone(), buf);
                            }
                        }
                    }
                }
                if let Some(max_hp) = v["starting_progression"]["max_hp"].as_f64() {
                    self.progression.max_hp = max_hp as f32;
                    self.player_combatant
                        .attributes
                        .set_base("MaxHealth", max_hp as f32);
                    self.player_combatant
                        .attributes
                        .set_base("Health", max_hp as f32);
                }
            }
        }
        if let Ok(entries) = std::fs::read_dir(&data_dir) {
            for e in entries.flatten() {
                let fname = e.file_name().to_string_lossy().to_string();
                if fname.starts_with("enemies_") && fname.ends_with(".json") {
                    if let Ok(txt) = std::fs::read_to_string(e.path()) {
                        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&txt) {
                            if let Some(arr) = v["archetypes"].as_array() {
                                for arch in arr {
                                    let aname =
                                        arch["name"].as_str().unwrap_or("Enemy").to_string();
                                    let ahp = arch["hp"].as_f64().unwrap_or(85.0) as f32;
                                    let aspd = arch["speed"].as_f64().unwrap_or(4.2) as f32;
                                    let admg = arch["damage"].as_f64().unwrap_or(12.0) as f32;
                                    let gabs: Vec<String> = arch["granted_abilities"]
                                        .as_array()
                                        .map(|a| {
                                            a.iter()
                                                .filter_map(|s| s.as_str().map(String::from))
                                                .collect()
                                        })
                                        .unwrap_or_default();
                                    self.npc_archetype_specs
                                        .push((aname, ahp, aspd, admg, gabs));
                                }
                            }
                        }
                    }
                } else if fname.starts_with("quest_") && fname.ends_with(".json") {
                    if let Ok(txt) = std::fs::read_to_string(e.path()) {
                        let _ = self.mission_director.load_legacy_quest_json(&txt);
                        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&txt) {
                            self.quest_title =
                                v["title"].as_str().unwrap_or("Missione Attiva").into();
                            self.quest_objective = v["objectives"][0]["desc"]
                                .as_str()
                                .unwrap_or("Sconfiggi i nemici nell'area")
                                .into();
                        }
                    }
                }
            }
        }
    }

    fn ensure_icons_loaded(&mut self, ui_ctx: &egui::Context) {
        if self.icons_attempted {
            return;
        }
        self.icons_attempted = true;
        if let Some(ref p) = self.portrait_icon_path {
            self.portrait_tex = load_egui_icon_texture(ui_ctx, "action_rpg_portrait", p);
        }
        for (ab_id, p) in &self.skill_icon_paths {
            let key = format!("action_rpg_skill_{}", ab_id);
            if let Some(tex) = load_egui_icon_texture(ui_ctx, &key, p) {
                self.skill_tex.insert(ab_id.clone(), tex);
            }
        }
    }

    /// Populates `minimap_buildings`, `minimap_roads`, and landmark POIs directly from loaded 3D scene
    /// entities whenever GIS cartography tiles are not loaded, so the minimap is never empty when a map exists!
    pub fn populate_minimap_from_world(&mut self, world: &engine_core::world::World) {
        if !self.cartography.buildings.is_empty() || !self.minimap_buildings.is_empty() {
            return;
        }
        let mut bldgs: Vec<Vec<[f32; 2]>> = Vec::new();
        let mut roads: Vec<([f32; 2], [f32; 2])> = Vec::new();
        for e in world.entities.values() {
            if !e.active {
                continue;
            }
            let low = e.name.to_lowercase();
            let pos = e.transform.position;
            let scl = e.transform.scale;
            let is_building = low.contains("palazzo")
                || low.contains("edificio")
                || low.contains("building")
                || low.contains("casa")
                || low.contains("chiesa")
                || low.contains("negozio")
                || low.contains("bar_")
                || low.contains("muro")
                || low.contains("wall")
                || low.contains("balcon")
                || e.tags.contains("Building");
            let is_road = low.contains("road")
                || low.contains("strada")
                || low.contains("via_")
                || low.contains("corso")
                || low.contains("viale")
                || low.contains("asphalt")
                || low.contains("marciapiede")
                || e.tags.contains("Road");
            if is_building {
                let hx = (scl.x.abs() * 0.5).clamp(1.8, 22.0);
                let hz = (scl.z.abs() * 0.5).clamp(1.8, 22.0);
                let (sy, cy) = e
                    .transform
                    .rotation
                    .to_euler(glam::EulerRot::YXZ)
                    .0
                    .sin_cos();
                let corners = [(-hx, -hz), (hx, -hz), (hx, hz), (-hx, hz)];
                let poly: Vec<[f32; 2]> = corners
                    .iter()
                    .map(|&(lx, lz)| [pos.x + lx * cy - lz * sy, pos.z + lx * sy + lz * cy])
                    .collect();
                bldgs.push(poly);
            } else if is_road {
                let hx = (scl.x.abs() * 0.5).clamp(3.0, 60.0);
                let hz = (scl.z.abs() * 0.5).clamp(3.0, 60.0);
                let (sy, cy) = e
                    .transform
                    .rotation
                    .to_euler(glam::EulerRot::YXZ)
                    .0
                    .sin_cos();
                let (a, b) = if hx >= hz {
                    (
                        [pos.x - hx * cy, pos.z - hx * sy],
                        [pos.x + hx * cy, pos.z + hx * sy],
                    )
                } else {
                    (
                        [pos.x + hz * sy, pos.z - hz * cy],
                        [pos.x - hz * sy, pos.z + hz * cy],
                    )
                };
                roads.push((a, b));
            }
        }
        // If the scene uses merged district geometry with few separate building entities, synthesize
        // clean piazza perimeter & cross-street lines around the playable arena so the radar is legible.
        if roads.is_empty() {
            roads.push(([-42.0, 0.0], [42.0, 0.0]));
            roads.push(([0.0, -42.0], [0.0, 42.0]));
            roads.push(([-28.0, -28.0], [28.0, -28.0]));
            roads.push(([-28.0, 28.0], [28.0, 28.0]));
        }
        if bldgs.is_empty() {
            // Add bounding footprints for any large static mesh actors (e.g. merged urban blocks / piazza walls)
            for e in world.entities.values() {
                if !e.active || e.mesh.is_none() {
                    continue;
                }
                // Filter out characters, enemies, weapons and sky/ground planes using generic tags/classes (Mandato 11 P5)
                if e.tags.contains("Player")
                    || e.tags.contains("Enemy")
                    || e.tags.contains("NPC")
                    || e.tags.contains("Character")
                    || e.tags.contains("Weapon")
                    || e.tags.contains("Ground")
                    || e.tags.contains("Sky")
                {
                    continue;
                }
                let low = e.name.to_lowercase();
                if low.contains("player")
                    || low.contains("enemy")
                    || low.contains("boss")
                    || low.contains("ground")
                    || low.contains("sky")
                    || low.contains("sun")
                {
                    continue;
                }
                let sx = e.transform.scale.x.abs();
                let sz = e.transform.scale.z.abs();
                if sx >= 2.2 || sz >= 2.2 {
                    let hx = (sx * 0.5).clamp(1.6, 18.0);
                    let hz = (sz * 0.5).clamp(1.6, 18.0);
                    let p = e.transform.position;
                    bldgs.push(vec![
                        [p.x - hx, p.z - hz],
                        [p.x + hx, p.z - hz],
                        [p.x + hx, p.z + hz],
                        [p.x - hx, p.z + hz],
                    ]);
                }
            }
        }
        self.minimap_buildings = bldgs;
        self.minimap_roads = roads;
    }

    pub fn try_cast_ability(
        &mut self,
        slot_index: usize,
        player_pos: Vec3,
        player_fwd: Vec3,
        candidates: &[(u64, Vec3, bool)],
    ) -> Option<(AttackData, Vec<(u64, f32, Vec3)>)> {
        if self.pending_ability.is_some() {
            self.spawn_fct(
                player_pos + Vec3::Y * 2.0,
                "Abilità in corso",
                CombatTextKind::Blocked,
                0.9,
            );
            return None;
        }
        if self.active_vehicle_id.is_some() {
            self.spawn_fct(
                player_pos + Vec3::Y * 2.0,
                "Scendi dal veicolo!",
                CombatTextKind::Blocked,
                0.9,
            );
            return None;
        }
        if !self.combat_ctrl.life_state.can_act()
            || self.combat_ctrl.active_node_id.is_some()
            || self.combat_ctrl.dodge_timer_s > 0.0
            || self.combat_ctrl.defense
                != engine_gameplay::advanced_combat::DefenseActionState::None
            || self.protagonist_hit_reaction.blocks_movement()
        {
            self.spawn_fct(
                player_pos + Vec3::Y * 2.0,
                "Non puoi usare abilità ora",
                CombatTextKind::Blocked,
                0.9,
            );
            return None;
        }
        let ab = self.abilities.get(slot_index)?.clone();
        let cd = self.cooldowns.get(&ab.attack_id).copied().unwrap_or(0.0);
        if cd > 0.01 {
            self.spawn_fct(
                player_pos + Vec3::Y * 2.0,
                format!("Ricarica {:.1}s", cd),
                CombatTextKind::Blocked,
                0.9,
            );
            return None;
        }
        if self.progression.energy < ab.energy_cost {
            self.spawn_fct(
                player_pos + Vec3::Y * 2.0,
                "Energia insufficiente!",
                CombatTextKind::Blocked,
                0.9,
            );
            return None;
        }
        if self.combat_ctrl.stamina < ab.stamina_cost {
            self.spawn_fct(
                player_pos + Vec3::Y * 2.0,
                "Stamina insufficiente!",
                CombatTextKind::Blocked,
                0.9,
            );
            return None;
        }

        self.progression.energy = (self.progression.energy - ab.energy_cost).max(0.0);
        self.combat_ctrl.stamina = (self.combat_ctrl.stamina - ab.stamina_cost).max(0.0);
        self.cooldowns.insert(ab.attack_id.clone(), ab.cooldown_s);
        self.pending_ability = Some(PendingAbility {
            attack: ab.clone(),
            elapsed_s: 0.0,
            hit_evaluated: false,
        });

        // Major skill presentation banner (ONLY for skills [1]..[4], never basic melee!)
        if slot_index >= 1 {
            let dur = match slot_index {
                1 => 0.62,
                2 => 0.72,
                3 => 0.88,
                4 => 1.32,
                _ => 0.85,
            };
            let fov = ab.cinematic_fov_deg.unwrap_or(56.0);
            let ts = ab.cinematic_time_scale.unwrap_or(0.55);
            self.cinematic
                .trigger(&ab.display_name, dur, fov, ts, ab.hitstop_s);
            self.cinematic.ability_slot = slot_index;
        }
        self.melee.combat_stance_timer_s = 5.0;
        self.last_vfx_flash_s = if slot_index == 4 { 0.65 } else { 0.45 };
        self.last_vfx_color = match slot_index {
            1 => [0.08, 0.86, 1.0],
            2 => [1.0, 0.14, 0.42],
            3 => [0.62, 0.18, 1.0],
            4 => [0.95, 0.12, 0.85],
            _ => [0.20, 0.90, 1.0],
        };
        // Casting starts presentation and pays costs, but hit evaluation is deferred to the
        // active-window tick. Keep the existing return shape for callers that start VFX/audio.
        let _ = (player_fwd, candidates);
        Some((ab, Vec::new()))
    }

    /// Advances a cast and evaluates its hitbox once on the first frame interval overlapping
    /// `[startup_s, startup_s + active_s)`. The pending cast remains locked through recovery.
    pub fn tick_pending_ability(
        &mut self,
        dt_s: f32,
        player_pos: Vec3,
        player_fwd: Vec3,
        candidates: &[(u64, Vec3, bool)],
    ) -> Option<(AttackData, Vec<(u64, f32, Vec3)>)> {
        let mut pending = self.pending_ability.take()?;
        let frame_start = pending.elapsed_s;
        let dt = if dt_s.is_finite() { dt_s.max(0.0) } else { 0.0 };
        let frame_end = frame_start + dt;
        let active_start = pending.attack.startup_s.max(0.0);
        let active_end = active_start + pending.attack.active_s.max(0.0);
        let overlaps_active = frame_end > active_start && frame_start < active_end;

        let hit_event = if overlaps_active && !pending.hit_evaluated {
            pending.hit_evaluated = true;
            let attack = pending.attack.clone();
            let hits =
                evaluate_attack_hits(player_pos, player_fwd, &attack, &mut self.combo, candidates);
            if !hits.is_empty() {
                let total_damage = hits.iter().map(|(_, damage, _)| *damage).sum();
                self.record_combo_hit(&attack.attack_id, total_damage);
            }
            Some((attack, hits))
        } else {
            None
        };

        pending.elapsed_s = frame_end;
        let total_duration = active_end + pending.attack.recovery_s.max(0.0);
        if pending.elapsed_s < total_duration {
            self.pending_ability = Some(pending);
        }
        hit_event
    }

    pub fn has_pending_ability(&self) -> bool {
        self.pending_ability.is_some()
    }

    /// Cancels the current timed ability, for example when death or respawn interrupts gameplay.
    /// Resource costs and cooldown already paid at cast start are intentionally retained.
    pub fn cancel_pending_ability(&mut self) {
        self.pending_ability = None;
    }

    pub fn edge_trigger(&mut self, idx: usize, down: bool) -> bool {
        let was = self.key_was_down[idx];
        self.key_was_down[idx] = down;
        down && !was
    }

    /// Returns a cached A* GPS route, recomputing only when the player moves >6m or the waypoint changes >1m.
    pub fn gps_route_cached<'a>(
        cartography: &engine_world::cartography::CartographicMapData,
        cache: &'a mut Option<([f32; 2], [f32; 2], engine_world::cartography::GpsRoute)>,
        player_xz: [f32; 2],
        wp_xz: [f32; 2],
    ) -> Option<&'a engine_world::cartography::GpsRoute> {
        let needs_recompute = match cache {
            Some((s, g, _)) => {
                (s[0] - player_xz[0]).hypot(s[1] - player_xz[1]) > 6.0
                    || (g[0] - wp_xz[0]).hypot(g[1] - wp_xz[1]) > 1.0
            }
            None => true,
        };
        if needs_recompute {
            *cache = cartography
                .compute_gps_route(player_xz, wp_xz)
                .map(|r| (player_xz, wp_xz, r));
        }
        cache.as_ref().map(|(_, _, r)| r)
    }

    pub fn tick_timers(&mut self, dt_s: f32) {
        self.combo.tick(dt_s);
        if self.combo.hit_count == 0 {
            self.combo_total_damage = 0.0;
            self.combo_variety_score = 0.0;
        }
        self.cinematic.tick(dt_s);
        self.progression.energy =
            (self.progression.energy + dt_s * 9.5).min(self.progression.max_energy);
        for v in self.cooldowns.values_mut() {
            *v = (*v - dt_s).max(0.0);
        }
        self.last_vfx_flash_s = (self.last_vfx_flash_s - dt_s).max(0.0);
        self.last_damaged_timer_s = (self.last_damaged_timer_s - dt_s).max(0.0);
        self.last_street_anim = (self.last_street_anim - dt_s * 1.4).max(0.0);
        if let Some((_, ref mut t)) = self.last_district_banner {
            *t -= dt_s;
        }
        if self
            .last_district_banner
            .as_ref()
            .map_or(false, |(_, t)| *t <= 0.0)
        {
            self.last_district_banner = None;
        }
        if let Some((_, _, ref mut t)) = self.quest_banner {
            *t -= dt_s;
        }
        if self
            .quest_banner
            .as_ref()
            .map_or(false, |(_, _, t)| *t <= 0.0)
        {
            self.quest_banner = None;
        }
        self.notifications.tick(dt_s);
        // Step pooled world-space Floating Combat Text
        for f in &mut self.fct_pool {
            if f.active {
                f.age_s += dt_s;
                f.world_pos += f.vel * dt_s;
                f.vel.y *= (1.0 - dt_s * 2.4).max(0.0);
                if f.age_s >= f.duration_s {
                    f.active = false;
                }
            }
        }
    }

    /// Draws the complete Stylized Anime Action HUD, 3D Weapon Ribbon Trail, Overhead Enemy Bars,
    /// World-Space Floating Combat Text, Combo Style Rank UI, Compact MMORPG Action Bar + Tooltips,
    /// and Urban Radar Minimap!
    #[allow(clippy::too_many_arguments)]
    pub fn draw_hud(
        &mut self,
        ui_ctx: &egui::Context,
        viewport_rect: egui::Rect,
        camera: &Camera,
        player_pos: Vec3,
        player_yaw: f32,
        player_hp: f32,
        enemies: &[(u64, String, Vec3, f32, f32, bool)],
        npcs: &[(String, Vec3)],
    ) {
        if !self.enabled || viewport_rect.width() < 240.0 || viewport_rect.height() < 180.0 {
            return;
        }
        self.ensure_icons_loaded(ui_ctx);

        let painter = ui_ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("action_rpg_anime_hud"),
        ));
        let vp = viewport_rect;
        let t_now = ui_ctx.input(|i| i.time) as f32;
        let pointer_pos = ui_ctx.input(|i| i.pointer.hover_pos());

        // 0b. Overhead 3D-Projected Enemy Health Bars (culled by distance < 32m!)
        for &(eid, ref ename, epos, ehp, emax, alive) in enemies {
            if !alive {
                continue;
            }
            let dist = epos.distance(player_pos);
            if dist > 32.0 {
                continue;
            }
            let is_boss =
                ename.to_lowercase().contains("boss") || ename.to_lowercase().contains("capo");
            let is_locked = self.targeting.locked_target == Some(eid);
            if let Some(sp) = project_world_to_viewport(
                epos + Vec3::Y * if is_boss { 2.35 } else { 2.05 },
                camera,
                vp,
            ) {
                if !vp.contains(sp) {
                    continue;
                }
                let bw = if is_boss { 104.0 } else { 78.0 };
                let bar_r = egui::Rect::from_center_size(sp, egui::vec2(bw, 7.0));
                painter.rect_filled(
                    bar_r.expand(1.5),
                    egui::Rounding::same(2.0),
                    egui::Color32::from_rgba_unmultiplied(10, 8, 20, 215),
                );
                let frac = (ehp / emax.max(1.0)).clamp(0.0, 1.0);
                if frac > 0.005 {
                    painter.rect_filled(
                        egui::Rect::from_min_size(bar_r.min, egui::vec2(bw * frac, bar_r.height())),
                        egui::Rounding::same(1.5),
                        if is_boss {
                            egui::Color32::from_rgb(255, 175, 38)
                        } else {
                            egui::Color32::from_rgb(245, 42, 92)
                        },
                    );
                }
                if is_locked {
                    painter.rect_stroke(
                        bar_r.expand(2.0),
                        egui::Rounding::same(2.0),
                        egui::Stroke::new(1.3_f32, egui::Color32::from_rgb(0, 238, 255)),
                    );
                }
                let tag = if is_boss {
                    format!("★ {}", ename)
                } else {
                    format!("Lv.1 {}", ename)
                };
                painter.text(
                    egui::pos2(sp.x, bar_r.top() - 4.0),
                    egui::Align2::CENTER_BOTTOM,
                    tag,
                    egui::FontId::proportional(9.5),
                    if is_boss {
                        egui::Color32::from_rgb(255, 224, 110)
                    } else {
                        egui::Color32::from_rgb(240, 238, 248)
                    },
                );
            }
        }

        // 0c. Pooled World-Space Floating Combat Text (real damage numbers projected from 3D impact!)
        for (idx, f) in self.fct_pool.iter().enumerate() {
            if !f.active {
                continue;
            }
            if let Some(mut sp) = project_world_to_viewport(f.world_pos, camera, vp) {
                // Mild deterministic vertical stagger to prevent overlapping numbers
                sp.y -= (idx % 3) as f32 * 5.0;
                let progress = (f.age_s / f.duration_s).clamp(0.0, 1.0);
                let pop = if progress < 0.14 {
                    1.38 - (progress / 0.14) * 0.38
                } else {
                    1.0
                };
                let alpha = ((1.0 - ((progress - 0.62) / 0.38).clamp(0.0, 1.0)) * 255.0) as u8;
                let base_col = f.kind.color();
                let col = egui::Color32::from_rgba_unmultiplied(
                    base_col.r(),
                    base_col.g(),
                    base_col.b(),
                    alpha,
                );
                let shadow = egui::Color32::from_rgba_unmultiplied(8, 6, 16, alpha);
                let sz = (16.5 * f.scale_mult * pop).clamp(11.0, 30.0);
                painter.text(
                    sp + egui::vec2(1.5, 1.5),
                    egui::Align2::CENTER_CENTER,
                    &f.text,
                    egui::FontId::proportional(sz),
                    shadow,
                );
                painter.text(
                    sp,
                    egui::Align2::CENTER_CENTER,
                    &f.text,
                    egui::FontId::proportional(sz),
                    col,
                );
            }
        }

        // Subtle purple/magenta impact border flash on signature skills
        if self.last_vfx_flash_s > 0.01 {
            let a = ((self.last_vfx_flash_s / 0.55) * 120.0).clamp(0.0, 120.0) as u8;
            let col = egui::Color32::from_rgba_unmultiplied(
                (self.last_vfx_color[0] * 255.0) as u8,
                (self.last_vfx_color[1] * 255.0) as u8,
                (self.last_vfx_color[2] * 255.0) as u8,
                a,
            );
            painter.rect_stroke(vp.shrink(3.0), 0.0, egui::Stroke::new(5.0_f32, col));
        }

        // Keyboard shortcuts for Full Map (`M`), Debug Geo (`F3`), and Minimap Zoom (`+`/`-`)
        let (m_pressed, f3_pressed, dt_ui) = ui_ctx.input(|i| {
            (
                i.key_pressed(egui::Key::M),
                i.key_pressed(egui::Key::F3),
                i.stable_dt.clamp(0.001, 0.05),
            )
        });
        if m_pressed {
            self.full_map.open = !self.full_map.open;
            if self.full_map.open {
                self.full_map.pan_xz = [player_pos.x, player_pos.z];
            }
        }
        if f3_pressed {
            self.debug_geo_overlay = !self.debug_geo_overlay;
        }

        // Update live local Reverse Geocoding (District / Street / Piazza / Nearest POI)
        let prev_street = self.current_location.street.clone();
        let prev_district = self.current_location.district.clone();
        if !self.cartography.roads.is_empty() || !self.cartography.areas.is_empty() {
            self.current_location = self
                .geo_query
                .query_at(&self.cartography, [player_pos.x, player_pos.z]);
            if !prev_street.is_empty() && self.current_location.street != prev_street {
                self.last_street_anim = 1.0;
            }
            if !prev_district.is_empty() && self.current_location.district != prev_district {
                self.last_district_banner = Some((self.current_location.district.clone(), 3.6));
            }
        }

        // Update dynamic PortraitMood & delayed HP trail
        let hp_frac = (player_hp / self.progression.max_hp.max(1.0)).clamp(0.0, 1.0);
        if self.hp_trail_frac < hp_frac {
            self.hp_trail_frac = hp_frac;
        } else {
            if hp_frac + 0.02 < self.hp_trail_frac {
                self.last_damaged_timer_s = 0.45;
            }
            self.hp_trail_frac = (self.hp_trail_frac - dt_ui * 0.28).max(hp_frac);
        }
        let ult_ready = self.abilities.get(4).map_or(false, |u| {
            self.progression.energy >= u.energy_cost
                && self.cooldowns.get(&u.attack_id).copied().unwrap_or(0.0) <= 0.01
        });
        self.portrait_mood = if player_hp <= 0.0 {
            PortraitMood::Defeat
        } else if self.quest_completed {
            PortraitMood::Victory
        } else if self.cinematic.active {
            if self.last_vfx_color[0] > 0.8 && self.last_vfx_color[2] > 0.7 {
                PortraitMood::Ultimate
            } else {
                PortraitMood::Skill
            }
        } else if self.last_damaged_timer_s > 0.01 {
            PortraitMood::Damaged
        } else if hp_frac < 0.25 {
            PortraitMood::CriticalHp
        } else if self.melee.is_swinging() {
            PortraitMood::Attack
        } else if self.melee.combat_stance_timer_s > 0.1 || self.combo.hit_count > 0 {
            PortraitMood::Combat
        } else {
            PortraitMood::Normal
        };

        // 1. TOP-LEFT: Heavy-Metal Anime Asymmetric Protagonist HUD
        let s = (vp.width() / 1360.0).clamp(0.76, 1.25) * self.ui_scale;
        let tl = vp.min + egui::vec2(14.0, 52.0);
        let card = egui::Rect::from_min_size(tl, egui::vec2(356.0 * s, 102.0 * s));
        draw_angled_panel(
            &painter,
            card,
            18.0 * s,
            16.0 * s,
            MetalAnimePalette::CHARCOAL,
            self.portrait_mood.border_color(),
            1.8,
        );
        // Subtle warm streetlamp-amber hairline behind header
        painter.line_segment(
            [
                tl + egui::vec2(86.0 * s, 26.0 * s),
                tl + egui::vec2(342.0 * s, 26.0 * s),
            ],
            egui::Stroke::new(
                1.4_f32,
                egui::Color32::from_rgba_unmultiplied(255, 158, 61, 105),
            ),
        );

        // Integrated asymmetric portrait frame
        let port_r = egui::Rect::from_min_size(
            tl + egui::vec2(10.0 * s, 10.0 * s),
            egui::vec2(76.0 * s, 76.0 * s),
        );
        draw_angled_panel(
            &painter,
            port_r,
            10.0 * s,
            10.0 * s,
            MetalAnimePalette::ANTHRACITE,
            self.portrait_mood.border_color(),
            1.8,
        );
        if let Some(ref tex) = self.portrait_tex {
            let tint = match self.portrait_mood {
                PortraitMood::Damaged => egui::Color32::from_rgb(255, 140, 140),
                PortraitMood::CriticalHp => {
                    let p = 0.72 + 0.28 * (t_now * 7.0).sin().abs();
                    egui::Color32::from_rgb(255, (180.0 * p) as u8, (180.0 * p) as u8)
                }
                _ => egui::Color32::WHITE,
            };
            painter.image(
                tex.id(),
                port_r.shrink(2.0),
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                tint,
            );
        }
        // Level badge integrated on bottom-left corner of portrait
        let lvl_r = egui::Rect::from_min_size(
            egui::pos2(port_r.left() + 2.0, port_r.bottom() - 16.0 * s),
            egui::vec2(port_r.width() - 4.0, 17.0 * s),
        );
        draw_angled_panel(
            &painter,
            lvl_r,
            4.0,
            4.0,
            MetalAnimePalette::ANTHRACITE,
            MetalAnimePalette::GOLD,
            1.1,
        );
        painter.text(
            lvl_r.center(),
            egui::Align2::CENTER_CENTER,
            format!(
                "LIV.{} • {} ESP",
                self.progression.level, self.progression.xp
            ),
            egui::FontId::proportional(8.8 * s),
            MetalAnimePalette::WHITE,
        );

        let p_name = if self.protagonist_name.is_empty() {
            "PROTAGONISTA"
        } else {
            &self.protagonist_name
        };
        painter.text(
            tl + egui::vec2(96.0 * s, 9.0 * s),
            egui::Align2::LEFT_TOP,
            p_name.to_uppercase(),
            egui::FontId::proportional(13.0 * s),
            MetalAnimePalette::WHITE,
        );
        // Combat mood pill
        painter.text(
            egui::pos2(card.right() - 12.0 * s, tl.y + 10.0 * s),
            egui::Align2::RIGHT_TOP,
            self.portrait_mood.label(),
            egui::FontId::proportional(8.6 * s),
            self.portrait_mood.border_color(),
        );

        // Slanted Health Bar with delayed recent-damage trail + critical pulse
        let crit_pulse = if hp_frac < 0.25 {
            (t_now * 6.5).sin().abs()
        } else {
            0.0
        };
        let hp_bg = egui::Rect::from_min_size(
            tl + egui::vec2(94.0 * s, 31.0 * s),
            egui::vec2(242.0 * s, 18.0 * s),
        );
        draw_slanted_health_bar(
            &painter,
            hp_bg,
            7.0,
            hp_frac,
            self.hp_trail_frac,
            MetalAnimePalette::CRIMSON,
            MetalAnimePalette::AMBER,
            MetalAnimePalette::CRIMSON_DARK,
            egui::Color32::from_rgb(148, 38, 48),
            crit_pulse,
        );
        painter.text(
            hp_bg.center(),
            egui::Align2::CENTER_CENTER,
            format!(
                "HP  {:.0} / {:.0}  ({:.0}%)",
                player_hp.max(0.0),
                self.progression.max_hp,
                hp_frac * 100.0
            ),
            egui::FontId::proportional(10.0 * s),
            MetalAnimePalette::WHITE,
        );

        // Segmented Cyan/Purple Energy Bar + Ultimate indicator
        let en_frac =
            (self.progression.energy / self.progression.max_energy.max(1.0)).clamp(0.0, 1.0);
        let en_bg = egui::Rect::from_min_size(
            tl + egui::vec2(94.0 * s, 54.0 * s),
            egui::vec2(242.0 * s, 12.0 * s),
        );
        draw_segmented_energy_bar(&painter, en_bg, 5.0, en_frac, 8, ult_ready, t_now);

        let furia_lbl = if ult_ready {
            format!("⚡ ULTIMATE PRONTA!  ({:.0}%)", en_frac * 100.0)
        } else {
            format!("ENERGIA  {:.0}%", en_frac * 100.0)
        };
        painter.text(
            tl + egui::vec2(94.0 * s, 70.0 * s),
            egui::Align2::LEFT_TOP,
            furia_lbl,
            egui::FontId::proportional(8.8 * s),
            if ult_ready {
                MetalAnimePalette::GOLD
            } else {
                MetalAnimePalette::CYAN
            },
        );
        painter.text(
            tl + egui::vec2(94.0 * s, 84.0 * s),
            egui::Align2::LEFT_TOP,
            "LMB Attacco • 1-4 Skill • M Mappa • F5/F9 Salva/Carica",
            egui::FontId::proportional(8.0 * s),
            MetalAnimePalette::SILVER,
        );

        // 2. TOP-CENTER: Compact Boss / Target Bar (480x62 px scaled, never across whole screen!)
        let focused = self
            .targeting
            .locked_target
            .and_then(|tid| enemies.iter().find(|e| e.0 == tid && e.5))
            .or_else(|| {
                enemies.iter().find(|e| {
                    e.5 && (e.1.to_lowercase().contains("boss")
                        || e.1.to_lowercase().contains("capo"))
                })
            })
            .or_else(|| enemies.iter().find(|e| e.5));
        if let Some((_, ename, _, ehp, emax, _)) = focused {
            let is_boss =
                ename.to_lowercase().contains("boss") || ename.to_lowercase().contains("capo");
            let e_frac = (*ehp / (*emax).max(1.0)).clamp(0.0, 1.0);
            if self.boss_hp_trail_frac < e_frac {
                self.boss_hp_trail_frac = e_frac;
            } else {
                self.boss_hp_trail_frac = (self.boss_hp_trail_frac - dt_ui * 0.24).max(e_frac);
            }
            draw_compact_boss_bar(
                &painter,
                vp,
                s,
                ename,
                if is_boss { 5 } else { 1 },
                is_boss,
                *ehp,
                *emax,
                self.boss_hp_trail_frac,
                1.0,
            );
        } else {
            self.boss_hp_trail_frac = 1.0;
        }

        // 3. TOP-RIGHT: Mission Tracker (Compact, Legible, Objective Distance + Combo Rank)
        let q_w = 278.0 * s;
        let tr = egui::pos2(vp.right() - q_w - 14.0, vp.top() + 52.0);
        let q_card = egui::Rect::from_min_size(tr, egui::vec2(q_w, 96.0 * s));
        draw_angled_panel(
            &painter,
            q_card,
            12.0,
            14.0,
            MetalAnimePalette::CHARCOAL,
            if self.quest_completed {
                MetalAnimePalette::HEAL_FLASH
            } else {
                MetalAnimePalette::CYAN
            },
            1.5,
        );
        painter.text(
            tr + egui::vec2(14.0, 7.0),
            egui::Align2::LEFT_TOP,
            "MISSIONE PRINCIPALE",
            egui::FontId::proportional(8.6 * s),
            MetalAnimePalette::GOLD,
        );
        let q_title = if self.quest_title.is_empty() {
            "MISSIONE ATTIVA"
        } else {
            &self.quest_title
        };
        painter.text(
            tr + egui::vec2(14.0, 20.0 * s),
            egui::Align2::LEFT_TOP,
            q_title.to_uppercase(),
            egui::FontId::proportional(11.8 * s),
            MetalAnimePalette::WHITE,
        );
        let wp = self.quest_waypoint_xz.unwrap_or([0.0, 0.0]);
        let wp_dist = (player_pos.x - wp[0]).hypot(player_pos.z - wp[1]);
        let total = self.enemies_total.max(1);
        let wp_lbl = if self.minimap_title.is_empty() {
            "Obiettivo"
        } else {
            &self.minimap_title
        };
        let obj1 = format!("• {} — {:.0} m", wp_lbl, wp_dist);
        let obj2 = if self.quest_completed {
            "✓ Obiettivo completato!".to_string()
        } else if !self.quest_objective.is_empty() {
            format!(
                "• {} ({}/{})",
                self.quest_objective, self.enemies_defeated, total
            )
        } else {
            format!("• Nemici sconfitti — {} / {}", self.enemies_defeated, total)
        };
        painter.text(
            tr + egui::vec2(14.0, 39.0 * s),
            egui::Align2::LEFT_TOP,
            obj1,
            egui::FontId::proportional(9.8 * s),
            if wp_dist < 22.0 {
                MetalAnimePalette::HEAL_FLASH
            } else {
                MetalAnimePalette::SILVER
            },
        );
        painter.text(
            tr + egui::vec2(14.0, 56.0 * s),
            egui::Align2::LEFT_TOP,
            obj2,
            egui::FontId::proportional(10.2 * s),
            if self.quest_completed {
                MetalAnimePalette::HEAL_FLASH
            } else {
                MetalAnimePalette::WHITE
            },
        );
        let qp_bg =
            egui::Rect::from_min_size(tr + egui::vec2(14.0, 77.0 * s), egui::vec2(q_w - 28.0, 7.0));
        let q_frac = (self.enemies_defeated as f32 / total as f32).clamp(0.0, 1.0);
        draw_slanted_health_bar(
            &painter,
            qp_bg,
            4.0,
            q_frac,
            q_frac,
            MetalAnimePalette::CYAN,
            MetalAnimePalette::ELECTRIC_PURPLE,
            egui::Color32::from_rgb(20, 28, 48),
            MetalAnimePalette::CYAN,
            0.0,
        );

        // Stylized Combo & Style Rank Panel (`D — WEAK` .. `SSS — LEGENDARY METAL`)
        if self.combo.hit_count > 0 {
            let (_, rank_lbl, rank_col) = self.style_rank_label();
            let c_rect = egui::Rect::from_min_size(
                egui::pos2(vp.right() - 232.0, tr.y + 106.0 * s),
                egui::vec2(218.0, 66.0),
            );
            draw_angled_panel(
                &painter,
                c_rect,
                10.0,
                10.0,
                MetalAnimePalette::CHARCOAL,
                rank_col,
                1.6,
            );
            painter.text(
                c_rect.min + egui::vec2(12.0, 6.0),
                egui::Align2::LEFT_TOP,
                format!("{} COLPI", self.combo.hit_count),
                egui::FontId::proportional(20.0),
                MetalAnimePalette::WHITE,
            );
            painter.text(
                egui::pos2(c_rect.right() - 12.0, c_rect.top() + 10.0),
                egui::Align2::RIGHT_TOP,
                format!("{:.0} DANNO", self.combo_total_damage),
                egui::FontId::proportional(10.2),
                MetalAnimePalette::GOLD,
            );
            painter.text(
                c_rect.min + egui::vec2(12.0, 32.0),
                egui::Align2::LEFT_TOP,
                rank_lbl,
                egui::FontId::proportional(11.2),
                rank_col,
            );
            let t_frac = (self.combo.decay_timer_s / 4.2).clamp(0.0, 1.0);
            let tb = egui::Rect::from_min_size(
                c_rect.min + egui::vec2(12.0, 52.0),
                egui::vec2(194.0, 5.0),
            );
            painter.rect_filled(
                tb,
                egui::Rounding::same(2.0),
                egui::Color32::from_rgb(35, 24, 52),
            );
            painter.rect_filled(
                egui::Rect::from_min_size(tb.min, egui::vec2(tb.width() * t_frac, 5.0)),
                egui::Rounding::same(2.0),
                rank_col,
            );
        }

        // 4. BOTTOM-CENTER: Compact MMORPG Action Bar (46x46 px Square Slots + Radial Cooldown + Tooltips!)
        let skill_slots: Vec<(usize, &AttackData)> =
            self.abilities.iter().enumerate().skip(1).take(4).collect();
        if !skill_slots.is_empty() {
            let icon_px = (46.0 * s).clamp(40.0, 54.0);
            let gap = 5.0;
            let n_slots = 1 + skill_slots.len();
            let bar_w = n_slots as f32 * icon_px + (n_slots - 1) as f32 * gap + 18.0;
            let bar_h = icon_px + 14.0;
            let bar_rect = egui::Rect::from_min_size(
                egui::pos2(vp.center().x - bar_w * 0.5, vp.bottom() - bar_h - 12.0),
                egui::vec2(bar_w, bar_h),
            );
            draw_angled_panel(
                &painter,
                bar_rect,
                8.0,
                8.0,
                MetalAnimePalette::CHARCOAL,
                MetalAnimePalette::ELECTRIC_PURPLE,
                1.5,
            );

            let mut hovered_tooltip: Option<(egui::Pos2, String, String, f32, f32, f32, String)> =
                None;

            let s0 = egui::Rect::from_min_size(
                bar_rect.min + egui::vec2(9.0, 7.0),
                egui::vec2(icon_px, icon_px),
            );
            let s0_hov = pointer_pos.map(|p| s0.contains(p)).unwrap_or(false);
            painter.rect_filled(
                s0,
                egui::Rounding::same(4.0),
                egui::Color32::from_rgb(20, 14, 34),
            );
            if let Some(primary_ab) = self.abilities.first() {
                if let Some(tex) = self.skill_tex.get(&primary_ab.attack_id) {
                    painter.image(
                        tex.id(),
                        s0.shrink(1.5),
                        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                        egui::Color32::from_rgb(215, 210, 235),
                    );
                }
            }
            painter.rect_stroke(
                s0,
                egui::Rounding::same(4.0),
                egui::Stroke::new(
                    if s0_hov { 2.0_f32 } else { 1.3_f32 },
                    MetalAnimePalette::SILVER,
                ),
            );
            painter.text(
                s0.min + egui::vec2(3.0, 2.0),
                egui::Align2::LEFT_TOP,
                "LMB",
                egui::FontId::proportional(8.2),
                MetalAnimePalette::GOLD,
            );
            if self.melee.step > 0 {
                painter.text(
                    s0.max - egui::vec2(3.0, 2.0),
                    egui::Align2::RIGHT_BOTTOM,
                    format!("{}/4", self.melee.step),
                    egui::FontId::proportional(9.0),
                    MetalAnimePalette::CYAN,
                );
            }
            if s0_hov {
                let melee_name = self
                    .abilities
                    .first()
                    .map(|a| a.display_name.clone())
                    .unwrap_or_else(|| "Combo Corpo a Corpo (4 Colpi)".into());
                hovered_tooltip = Some((
                    s0.center_top(),
                    melee_name,
                    "Combo 4 colpi con finisher critico".into(),
                    24.0,
                    0.0,
                    0.0,
                    "Click Sinistro / J".into(),
                ));
            }

            for (vis_idx, (ab_idx, ab)) in skill_slots.iter().enumerate() {
                let x = bar_rect.left() + 9.0 + (vis_idx + 1) as f32 * (icon_px + gap);
                let sr = egui::Rect::from_min_size(
                    egui::pos2(x, bar_rect.top() + 7.0),
                    egui::vec2(icon_px, icon_px),
                );
                let hov = pointer_pos.map(|p| sr.contains(p)).unwrap_or(false);
                let cd = self.cooldowns.get(&ab.attack_id).copied().unwrap_or(0.0);
                let enough_en = self.progression.energy >= ab.energy_cost;
                let ready = cd <= 0.01 && enough_en;
                let is_ult = *ab_idx == 4;
                let accent = match *ab_idx {
                    4 => MetalAnimePalette::MAGENTA,
                    3 => MetalAnimePalette::ELECTRIC_PURPLE,
                    2 => MetalAnimePalette::CRIMSON,
                    _ => MetalAnimePalette::CYAN,
                };
                painter.rect_filled(
                    sr,
                    egui::Rounding::same(4.0),
                    egui::Color32::from_rgb(18, 12, 32),
                );
                if let Some(tex) = self.skill_tex.get(&ab.attack_id) {
                    let tint = if ready {
                        egui::Color32::WHITE
                    } else if !enough_en {
                        egui::Color32::from_rgba_unmultiplied(95, 95, 165, 210)
                    } else {
                        egui::Color32::from_rgba_unmultiplied(110, 110, 125, 200)
                    };
                    painter.image(
                        tex.id(),
                        sr.shrink(1.5),
                        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                        tint,
                    );
                }
                if cd > 0.01 && ab.cooldown_s > 0.01 {
                    let frac = (cd / ab.cooldown_s).clamp(0.0, 1.0);
                    let steps = 16usize;
                    let mut pie = Vec::with_capacity(steps + 2);
                    let c = sr.center();
                    let rad = icon_px * 0.68;
                    pie.push(c);
                    let max_ang = frac * std::f32::consts::TAU;
                    for k in 0..=steps {
                        let a = -std::f32::consts::FRAC_PI_2 + (k as f32 / steps as f32) * max_ang;
                        pie.push(c + egui::vec2(a.cos() * rad, a.sin() * rad));
                    }
                    let cp = painter.with_clip_rect(sr);
                    cp.add(egui::Shape::convex_polygon(
                        pie,
                        egui::Color32::from_rgba_unmultiplied(6, 5, 16, 185),
                        egui::Stroke::NONE,
                    ));
                    painter.text(
                        c,
                        egui::Align2::CENTER_CENTER,
                        format!("{:.1}", cd),
                        egui::FontId::proportional(13.0),
                        MetalAnimePalette::GOLD,
                    );
                }
                let border_w = if hov {
                    2.2_f32
                } else if is_ult && ready {
                    2.0_f32
                } else {
                    1.3_f32
                };
                let border_col = if ready {
                    if is_ult {
                        let p = 0.72 + 0.28 * (t_now * 5.0).sin();
                        egui::Color32::from_rgb((255.0 * p) as u8, 52, (210.0 * p) as u8)
                    } else {
                        accent
                    }
                } else {
                    egui::Color32::from_rgb(72, 72, 92)
                };
                painter.rect_stroke(
                    sr,
                    egui::Rounding::same(4.0),
                    egui::Stroke::new(border_w, border_col),
                );
                painter.text(
                    sr.min + egui::vec2(3.5, 2.0),
                    egui::Align2::LEFT_TOP,
                    format!("{}", vis_idx + 1),
                    egui::FontId::proportional(9.5),
                    MetalAnimePalette::WHITE,
                );
                painter.text(
                    sr.max - egui::vec2(3.0, 1.5),
                    egui::Align2::RIGHT_BOTTOM,
                    format!("{:.0}", ab.energy_cost),
                    egui::FontId::proportional(8.2),
                    if enough_en {
                        MetalAnimePalette::SILVER
                    } else {
                        MetalAnimePalette::CRIMSON
                    },
                );
                if hov {
                    hovered_tooltip = Some((
                        sr.center_top(),
                        ab.display_name.clone(),
                        format!(
                            "Abilità Speciale • Impatto {:.0} • Raggio/Arco attivo",
                            ab.base_damage
                        ),
                        ab.base_damage,
                        ab.energy_cost,
                        ab.cooldown_s,
                        format!("Tasto {}", vis_idx + 1),
                    ));
                }
            }

            if let Some((anchor, title, desc, dmg, en, cd_s, key)) = hovered_tooltip {
                let tw = 256.0;
                let th = 78.0;
                let tr_box = egui::Rect::from_min_size(
                    egui::pos2(
                        (anchor.x - tw * 0.5).clamp(vp.left() + 8.0, vp.right() - tw - 8.0),
                        anchor.y - th - 10.0,
                    ),
                    egui::vec2(tw, th),
                );
                draw_angled_panel(
                    &painter,
                    tr_box,
                    8.0,
                    8.0,
                    MetalAnimePalette::CHARCOAL,
                    MetalAnimePalette::ELECTRIC_PURPLE,
                    1.5,
                );
                painter.text(
                    tr_box.min + egui::vec2(10.0, 6.0),
                    egui::Align2::LEFT_TOP,
                    title,
                    egui::FontId::proportional(11.8),
                    MetalAnimePalette::WHITE,
                );
                painter.text(
                    egui::pos2(tr_box.right() - 10.0, tr_box.top() + 7.0),
                    egui::Align2::RIGHT_TOP,
                    key,
                    egui::FontId::proportional(9.5),
                    MetalAnimePalette::GOLD,
                );
                painter.text(
                    tr_box.min + egui::vec2(10.0, 24.0),
                    egui::Align2::LEFT_TOP,
                    desc,
                    egui::FontId::proportional(9.2),
                    MetalAnimePalette::SILVER,
                );
                painter.text(
                    tr_box.min + egui::vec2(10.0, 56.0),
                    egui::Align2::LEFT_TOP,
                    format!("DANNO {:.0}  •  ENERGIA {:.0}  •  CD {:.1}s", dmg, en, cd_s),
                    egui::FontId::proportional(9.5),
                    MetalAnimePalette::CYAN,
                );
            }
        }

        // 5. BOTTOM-RIGHT: Location UI Panel + Advanced Cartographic Minimap
        let mm_w = 196.0;
        let mm_h = 210.0;
        let mm_panel = egui::Rect::from_min_size(
            egui::pos2(vp.right() - mm_w - 14.0, vp.bottom() - mm_h - 12.0),
            egui::vec2(mm_w, mm_h),
        );

        // Location UI directly above minimap
        let loc_h = if self.debug_geo_overlay { 68.0 } else { 44.0 };
        let loc_rect = egui::Rect::from_min_size(
            egui::pos2(mm_panel.left(), mm_panel.top() - loc_h - 6.0),
            egui::vec2(mm_w, loc_h),
        );
        draw_angled_panel(
            &painter,
            loc_rect,
            8.0,
            8.0,
            MetalAnimePalette::CHARCOAL,
            MetalAnimePalette::CYAN,
            1.3,
        );
        let city_lbl = if self.current_location.city.is_empty() {
            "AREA DI GIOCO"
        } else {
            &self.current_location.city
        };
        let dist_lbl = if self.current_location.district.is_empty() {
            "ZONA ATTIVA"
        } else {
            &self.current_location.district
        };
        let circ_lbl = if self.current_location.circoscrizione.is_empty() {
            String::new()
        } else {
            format!(" · {}", self.current_location.circoscrizione)
        };
        painter.text(
            loc_rect.min + egui::vec2(10.0, 6.0),
            egui::Align2::LEFT_TOP,
            format!(
                "{} — {}{}",
                city_lbl.to_uppercase(),
                dist_lbl.to_uppercase(),
                circ_lbl.to_uppercase()
            ),
            egui::FontId::proportional(8.8),
            MetalAnimePalette::GOLD,
        );
        let st_lbl = if self.current_location.street.is_empty() {
            if self.minimap_title.is_empty() {
                "Settore Principale".to_string()
            } else {
                self.minimap_title.clone()
            }
        } else if let Some(ref hn) = self.current_location.nearest_house_number {
            format!("{} ({})", self.current_location.street, hn)
        } else {
            self.current_location.street.clone()
        };
        let st_col = if self.last_street_anim > 0.01 {
            MetalAnimePalette::CYAN
        } else {
            MetalAnimePalette::WHITE
        };
        painter.text(
            loc_rect.min + egui::vec2(10.0, 21.0),
            egui::Align2::LEFT_TOP,
            st_lbl,
            egui::FontId::proportional(10.5),
            st_col,
        );
        if self.debug_geo_overlay {
            painter.text(
                loc_rect.min + egui::vec2(10.0, 39.0),
                egui::Align2::LEFT_TOP,
                format!(
                    "WGS84: {:.5}, {:.5} | XZ: {:.0},{:.0}",
                    self.current_location.wgs84_lat_lon[0],
                    self.current_location.wgs84_lat_lon[1],
                    player_pos.x,
                    player_pos.z
                ),
                egui::FontId::proportional(7.8),
                MetalAnimePalette::SILVER,
            );
            painter.text(
                loc_rect.min + egui::vec2(10.0, 51.0),
                egui::Align2::LEFT_TOP,
                format!(
                    "Edifici 2D: {} | Strade: {}",
                    self.cartography.buildings.len(),
                    self.cartography.roads.len()
                ),
                egui::FontId::proportional(7.8),
                MetalAnimePalette::CYAN,
            );
        }

        // Minimap Card
        draw_angled_panel(
            &painter,
            mm_panel,
            10.0,
            10.0,
            MetalAnimePalette::CHARCOAL,
            MetalAnimePalette::ELECTRIC_PURPLE,
            1.6,
        );
        let radar_r = 78.0_f32;
        let mm_c = egui::pos2(mm_panel.center().x, mm_panel.top() + 22.0 + radar_r);
        let clip_rect =
            egui::Rect::from_center_size(mm_c, egui::vec2(radar_r * 2.0, radar_r * 2.0));

        // Interactive header controls: [M] Map, [O/□] Shape, [N/R] Rotate, [+/-] Zoom
        painter.text(
            egui::pos2(mm_panel.left() + 10.0, mm_panel.top() + 5.0),
            egui::Align2::LEFT_TOP,
            "[M] MAPPA",
            egui::FontId::proportional(8.8),
            MetalAnimePalette::CYAN,
        );
        let btn_rot = egui::Rect::from_min_size(
            egui::pos2(mm_panel.right() - 62.0, mm_panel.top() + 3.0),
            egui::vec2(18.0, 14.0),
        );
        let btn_shp = egui::Rect::from_min_size(
            egui::pos2(mm_panel.right() - 42.0, mm_panel.top() + 3.0),
            egui::vec2(18.0, 14.0),
        );
        let btn_zp = egui::Rect::from_min_size(
            egui::pos2(mm_panel.right() - 22.0, mm_panel.top() + 3.0),
            egui::vec2(16.0, 14.0),
        );
        for (br, lbl) in [
            (
                btn_rot,
                if self.minimap_rotate_with_player {
                    "R"
                } else {
                    "N"
                },
            ),
            (btn_shp, if self.minimap_square { "□" } else { "○" }),
            (btn_zp, "+"),
        ] {
            painter.rect_filled(
                br,
                egui::Rounding::same(2.0),
                MetalAnimePalette::ANTHRACITE_LIGHT,
            );
            painter.text(
                br.center(),
                egui::Align2::CENTER_CENTER,
                lbl,
                egui::FontId::proportional(8.5),
                MetalAnimePalette::WHITE,
            );
        }
        if ui_ctx.input(|i| i.pointer.primary_clicked()) {
            if let Some(p) = pointer_pos {
                if btn_rot.contains(p) {
                    self.minimap_rotate_with_player = !self.minimap_rotate_with_player;
                } else if btn_shp.contains(p) {
                    self.minimap_square = !self.minimap_square;
                } else if btn_zp.contains(p) {
                    self.minimap_zoom_m = if self.minimap_zoom_m > 55.0 {
                        48.0
                    } else {
                        110.0
                    };
                } else if mm_panel.top() <= p.y
                    && p.y <= mm_panel.top() + 20.0
                    && mm_panel.contains(p)
                {
                    self.full_map.open = !self.full_map.open;
                    self.full_map.pan_xz = [player_pos.x, player_pos.z];
                }
            }
        }

        let map_painter = painter.with_clip_rect(clip_rect);
        if self.minimap_square {
            map_painter.rect_filled(
                clip_rect,
                egui::Rounding::same(4.0),
                MetalAnimePalette::ANTHRACITE,
            );
        } else {
            map_painter.circle_filled(mm_c, radar_r, MetalAnimePalette::ANTHRACITE);
        }

        let zoom_m = self.minimap_zoom_m.clamp(35.0, 180.0);
        let rot_ang = if self.minimap_rotate_with_player {
            -player_yaw
        } else {
            0.0
        };
        let (sin_r, cos_r) = rot_ang.sin_cos();
        let to_mm = |wx: f32, wz: f32| -> egui::Pos2 {
            let dx = wx - player_pos.x;
            let dz = wz - player_pos.z;
            let rx = (dx * cos_r - dz * sin_r) / zoom_m;
            let rz = -(dx * sin_r + dz * cos_r) / zoom_m;
            egui::pos2(mm_c.x + rx * radar_r, mm_c.y + rz * radar_r)
        };

        if self.cartography.buildings.is_empty() && self.minimap_buildings.is_empty() {
            map_painter.text(
                mm_c,
                egui::Align2::CENTER_CENTER,
                "Nessun dato GIS\ncaricato",
                egui::FontId::proportional(9.5),
                MetalAnimePalette::GOLD,
            );
        } else {
            // Draw Parks / Piazzas / Water first
            for area in &self.cartography.areas {
                if area.kind == AreaKind::District {
                    continue;
                }
                if area.bbox_max[0] < player_pos.x - zoom_m - 20.0
                    || area.bbox_min[0] > player_pos.x + zoom_m + 20.0
                    || area.bbox_max[1] < player_pos.z - zoom_m - 20.0
                    || area.bbox_min[1] > player_pos.z + zoom_m + 20.0
                {
                    continue;
                }
                let col = match area.kind {
                    AreaKind::Park => egui::Color32::from_rgba_unmultiplied(36, 82, 54, 150),
                    AreaKind::Water => egui::Color32::from_rgba_unmultiplied(20, 52, 98, 175),
                    _ => egui::Color32::from_rgba_unmultiplied(54, 52, 74, 140),
                };
                if area.polygon_xz.len() >= 3 {
                    let mut pts: Vec<egui::Pos2> =
                        area.polygon_xz.iter().map(|p| to_mm(p[0], p[1])).collect();
                    pts.push(pts[0]);
                    map_painter.add(egui::Shape::line(pts, egui::Stroke::new(1.5_f32, col)));
                }
            }

            // Draw Unified Roads (styled by RoadClass!)
            if !self.cartography.roads.is_empty() {
                for r in &self.cartography.roads {
                    if r.bbox_max[0] < player_pos.x - zoom_m - 25.0
                        || r.bbox_min[0] > player_pos.x + zoom_m + 25.0
                        || r.bbox_max[1] < player_pos.z - zoom_m - 25.0
                        || r.bbox_min[1] > player_pos.z + zoom_m + 25.0
                    {
                        continue;
                    }
                    let (w, col) = match r.class {
                        RoadClass::Motorway | RoadClass::Primary => {
                            (4.5, egui::Color32::from_rgb(138, 148, 186))
                        }
                        RoadClass::Secondary | RoadClass::Tertiary => {
                            (3.2_f32, egui::Color32::from_rgb(108, 118, 154))
                        }
                        RoadClass::Railway => (2.0, egui::Color32::from_rgb(185, 130, 82)),
                        _ => (2.2, egui::Color32::from_rgb(82, 90, 122)),
                    };
                    let pts: Vec<egui::Pos2> =
                        r.points_xz.iter().map(|p| to_mm(p[0], p[1])).collect();
                    if pts.len() >= 2 {
                        map_painter.add(egui::Shape::line(pts, egui::Stroke::new(w, col)));
                    }
                }
            } else {
                let road_stroke =
                    egui::Stroke::new(3.0_f32, egui::Color32::from_rgb(104, 114, 158));
                for &(a, b) in &self.minimap_roads {
                    map_painter.line_segment([to_mm(a[0], a[1]), to_mm(b[0], b[1])], road_stroke);
                }
            }

            // Draw Pre-Triangulated Concave Buildings (ZERO missing buildings & ZERO concave glitches!)
            let b_fill = egui::Color32::from_rgb(64, 68, 92);
            let b_fill_vec = egui::Color32::from_rgba_unmultiplied(44, 46, 68, 140);
            let b_stroke = egui::Stroke::new(0.85_f32, egui::Color32::from_rgb(112, 118, 156));
            let mut mesh = egui::Mesh::default();
            for b in &self.cartography.buildings {
                if b.bbox_max[0] < player_pos.x - zoom_m - 15.0
                    || b.bbox_min[0] > player_pos.x + zoom_m + 15.0
                    || b.bbox_max[1] < player_pos.z - zoom_m - 15.0
                    || b.bbox_min[1] > player_pos.z + zoom_m + 15.0
                {
                    continue;
                }
                let col = if b.is_playable_3d { b_fill } else { b_fill_vec };
                let base_v = mesh.vertices.len() as u32;
                let mut pts: Vec<egui::Pos2> = Vec::with_capacity(b.polygon_xz.len() + 1);
                for p in &b.polygon_xz {
                    let sp = to_mm(p[0], p[1]);
                    pts.push(sp);
                    mesh.vertices.push(egui::epaint::Vertex {
                        pos: sp,
                        uv: egui::pos2(0.0, 0.0),
                        color: col,
                    });
                }
                for &idx in &b.tri_indices {
                    mesh.indices.push(base_v + idx);
                }
                if pts.len() >= 3 {
                    pts.push(pts[0]);
                    map_painter.add(egui::Shape::line(pts, b_stroke));
                }
            }
            if !mesh.indices.is_empty() {
                map_painter.add(egui::Shape::mesh(mesh));
            } else if !self.minimap_buildings.is_empty() {
                // Fallback rendering when buildings were synthesized directly from 3D scene entities!
                for poly in &self.minimap_buildings {
                    if poly.len() < 3 {
                        continue;
                    }
                    let mut pts: Vec<egui::Pos2> = poly.iter().map(|p| to_mm(p[0], p[1])).collect();
                    map_painter.add(egui::Shape::convex_polygon(pts.clone(), b_fill, b_stroke));
                    pts.push(pts[0]);
                    map_painter.add(egui::Shape::line(pts, b_stroke));
                }
            }
        }

        // Playable area boundary ring
        let play_r_px = (self.cartography.playable_radius_m / zoom_m) * radar_r;
        if play_r_px > 4.0 && play_r_px < radar_r * 3.0 {
            let play_c = to_mm(
                self.cartography.playable_center_xz[0],
                self.cartography.playable_center_xz[1],
            );
            map_painter.circle_stroke(
                play_c,
                play_r_px,
                egui::Stroke::new(
                    1.1_f32,
                    egui::Color32::from_rgba_unmultiplied(0, 226, 255, 110),
                ),
            );
        }

        // POIs, NPCs, Enemies, Boss, Quest Waypoint
        for poi in &self.cartography.pois {
            let p = to_mm(poi.xz[0], poi.xz[1]);
            if p.distance(mm_c) <= radar_r - 3.0 {
                let col = match poi.kind {
                    MapPoiKind::TransitStop | MapPoiKind::TrainStation => MetalAnimePalette::CYAN,
                    MapPoiKind::Landmark => MetalAnimePalette::GOLD,
                    _ => egui::Color32::from_rgb(170, 185, 220),
                };
                map_painter.circle_filled(p, 2.2, col);
            }
        }
        for (_, npos) in npcs {
            let p = to_mm(npos.x, npos.z);
            if p.distance(mm_c) <= radar_r - 4.0 {
                map_painter.circle_filled(p, 3.2, MetalAnimePalette::CYAN);
            }
        }
        for (eid, ename, epos, _, _, alive) in enemies {
            if !alive {
                continue;
            }
            let mut p = to_mm(epos.x, epos.z);
            let off = p - mm_c;
            if off.length() > radar_r - 6.0 {
                p = mm_c + off.normalized() * (radar_r - 6.0);
            }
            let is_boss =
                ename.to_lowercase().contains("boss") || ename.to_lowercase().contains("capo");
            if self.targeting.locked_target == Some(*eid) {
                let pr = 6.2 + 2.0 * (t_now * 6.0).sin().abs();
                map_painter.circle_stroke(
                    p,
                    pr,
                    egui::Stroke::new(1.4_f32, MetalAnimePalette::CYAN),
                );
            }
            if is_boss {
                let d = 5.5_f32;
                map_painter.add(egui::Shape::convex_polygon(
                    vec![
                        p + egui::vec2(0.0, -d),
                        p + egui::vec2(d, 0.0),
                        p + egui::vec2(0.0, d),
                        p + egui::vec2(-d, 0.0),
                    ],
                    MetalAnimePalette::CRIMSON,
                    egui::Stroke::new(1.3_f32, MetalAnimePalette::GOLD),
                ));
            } else {
                map_painter.circle_filled(p, 3.5, MetalAnimePalette::CRIMSON);
            }
        }
        // Waypoint marker (quest or custom)
        let active_wp = self.full_map.custom_waypoint_xz.or(self.quest_waypoint_xz);
        if let Some(wp_xz) = active_wp {
            // Draw cached live GPS street-following route on Minimap (zero per-frame A* cost!)
            if let Some(route) = Self::gps_route_cached(
                &self.cartography,
                &mut self.cached_gps_route,
                [player_pos.x, player_pos.z],
                wp_xz,
            ) {
                if route.waypoints_xz.len() >= 2 {
                    let rpts: Vec<egui::Pos2> = route
                        .waypoints_xz
                        .iter()
                        .map(|p| to_mm(p[0], p[1]))
                        .collect();
                    map_painter.add(egui::Shape::line(
                        rpts,
                        egui::Stroke::new(2.2_f32, MetalAnimePalette::CYAN),
                    ));
                }
            }
            let mut p = to_mm(wp_xz[0], wp_xz[1]);
            let off = p - mm_c;
            if off.length() > radar_r - 5.0 {
                p = mm_c + off.normalized() * (radar_r - 5.0);
            }
            map_painter.circle_stroke(p, 5.2, egui::Stroke::new(1.8_f32, MetalAnimePalette::GOLD));
            map_painter.circle_filled(p, 2.4, MetalAnimePalette::ELECTRIC_PURPLE);
        }

        // Player arrow + FOV cone
        let arrow_ang = if self.minimap_rotate_with_player {
            0.0
        } else {
            player_yaw
        };
        let cone_len = 26.0_f32;
        let c_left =
            mm_c + egui::vec2((arrow_ang - 0.44).sin(), -(arrow_ang - 0.44).cos()) * cone_len;
        let c_right =
            mm_c + egui::vec2((arrow_ang + 0.44).sin(), -(arrow_ang + 0.44).cos()) * cone_len;
        map_painter.add(egui::Shape::convex_polygon(
            vec![mm_c, c_left, c_right],
            egui::Color32::from_rgba_unmultiplied(0, 226, 255, 42),
            egui::Stroke::NONE,
        ));
        let p_dir = egui::vec2(arrow_ang.sin(), -arrow_ang.cos());
        let p_perp = egui::vec2(-p_dir.y, p_dir.x);
        map_painter.add(egui::Shape::convex_polygon(
            vec![
                mm_c + p_dir * 7.5,
                mm_c - p_dir * 4.2 + p_perp * 5.0,
                mm_c - p_dir * 4.2 - p_perp * 5.0,
            ],
            MetalAnimePalette::WHITE,
            egui::Stroke::new(1.2_f32, MetalAnimePalette::CYAN),
        ));

        if self.minimap_square {
            painter.rect_stroke(
                clip_rect,
                egui::Rounding::same(4.0),
                egui::Stroke::new(1.8_f32, MetalAnimePalette::ELECTRIC_PURPLE),
            );
        } else {
            painter.circle_stroke(
                mm_c,
                radar_r,
                egui::Stroke::new(1.8_f32, MetalAnimePalette::ELECTRIC_PURPLE),
            );
        }
        let n_off = egui::vec2(sin_r * radar_r, -cos_r * radar_r);
        let n_pos = mm_c + n_off;
        painter.circle_filled(n_pos, 6.8, MetalAnimePalette::CRIMSON);
        painter.text(
            n_pos,
            egui::Align2::CENTER_CENTER,
            "N",
            egui::FontId::proportional(8.8),
            MetalAnimePalette::WHITE,
        );

        // 6. CENTER-SCREEN: Stylized Skill / District / Quest Banner
        if self.cinematic.active {
            let ban = egui::Rect::from_center_size(
                egui::pos2(vp.center().x, vp.top() + vp.height() * 0.22),
                egui::vec2(440.0, 50.0),
            );
            draw_angled_panel(
                &painter,
                ban,
                16.0,
                16.0,
                MetalAnimePalette::CHARCOAL,
                MetalAnimePalette::MAGENTA,
                2.2,
            );
            painter.text(
                ban.center(),
                egui::Align2::CENTER_CENTER,
                self.cinematic.ability_title.to_uppercase(),
                egui::FontId::proportional(22.0),
                MetalAnimePalette::WHITE,
            );
        } else if let Some((ref dname, rem)) = self.last_district_banner {
            let a = (rem.min(0.8) / 0.8 * 235.0) as u8;
            let ban = egui::Rect::from_center_size(
                egui::pos2(vp.center().x, vp.top() + vp.height() * 0.18),
                egui::vec2(340.0, 54.0),
            );
            draw_angled_panel(
                &painter,
                ban,
                14.0,
                14.0,
                egui::Color32::from_rgba_unmultiplied(12, 10, 22, a),
                MetalAnimePalette::GOLD,
                1.8,
            );
            painter.text(
                ban.center() - egui::vec2(0.0, 11.0),
                egui::Align2::CENTER_CENTER,
                city_lbl.to_uppercase(),
                egui::FontId::proportional(10.0),
                MetalAnimePalette::GOLD,
            );
            painter.text(
                ban.center() + egui::vec2(0.0, 8.0),
                egui::Align2::CENTER_CENTER,
                dname.to_uppercase(),
                egui::FontId::proportional(19.0),
                MetalAnimePalette::WHITE,
            );
        }

        // 7. FULL-SCREEN INTERACTIVE WORLD MAP (`M` Key)
        if self.full_map.open {
            self.draw_full_world_map(ui_ctx, vp, player_pos, player_yaw, enemies);
        }

        // 8. UNIVERSAL CONTEXTUAL INTERACTION PROMPT (World-Space Anchored + Hold Progress Ring!)
        if let Some(ref prompt) = self.active_prompt {
            if let Some(sp) =
                project_world_to_viewport(Vec3::from_array(prompt.world_pos), camera, vp)
            {
                if vp.contains(sp) {
                    let pw = 210.0;
                    let ph = if prompt.primary_action.failure_reason.is_some() {
                        54.0
                    } else {
                        40.0
                    };
                    let pr = egui::Rect::from_center_size(
                        sp - egui::vec2(0.0, 26.0),
                        egui::vec2(pw, ph),
                    );
                    let border = match prompt.primary_action.availability {
                        engine_ui::contextual_ui::PromptAvailability::Available => {
                            MetalAnimePalette::CYAN
                        }
                        engine_ui::contextual_ui::PromptAvailability::InProgress => {
                            MetalAnimePalette::GOLD
                        }
                        engine_ui::contextual_ui::PromptAvailability::Locked
                        | engine_ui::contextual_ui::PromptAvailability::Unavailable
                        | engine_ui::contextual_ui::PromptAvailability::Failed => {
                            MetalAnimePalette::CRIMSON
                        }
                        _ => MetalAnimePalette::SILVER,
                    };
                    draw_angled_panel(
                        &painter,
                        pr,
                        8.0,
                        8.0,
                        MetalAnimePalette::CHARCOAL,
                        border,
                        1.5,
                    );
                    let badge = egui::Rect::from_min_size(
                        pr.min + egui::vec2(8.0, 8.0),
                        egui::vec2(24.0, 24.0),
                    );
                    painter.rect_filled(
                        badge,
                        egui::Rounding::same(4.0),
                        MetalAnimePalette::ELECTRIC_PURPLE,
                    );
                    painter.text(
                        badge.center(),
                        egui::Align2::CENTER_CENTER,
                        &prompt.primary_action.input_glyph,
                        egui::FontId::proportional(11.0),
                        MetalAnimePalette::WHITE,
                    );
                    painter.text(
                        pr.min + egui::vec2(38.0, 7.0),
                        egui::Align2::LEFT_TOP,
                        &prompt.primary_action.label,
                        egui::FontId::proportional(11.2),
                        MetalAnimePalette::WHITE,
                    );
                    painter.text(
                        pr.min + egui::vec2(38.0, 22.0),
                        egui::Align2::LEFT_TOP,
                        format!("{} • {:.1} m", prompt.entity_name, prompt.distance_m),
                        egui::FontId::proportional(8.6),
                        MetalAnimePalette::SILVER,
                    );
                    if let Some(ref reason) = prompt.primary_action.failure_reason {
                        painter.text(
                            pr.min + egui::vec2(38.0, 35.0),
                            egui::Align2::LEFT_TOP,
                            reason,
                            egui::FontId::proportional(8.4),
                            MetalAnimePalette::CRIMSON,
                        );
                    }
                    if prompt.hold_progress > 0.01 {
                        let pb = egui::Rect::from_min_size(
                            egui::pos2(pr.left() + 8.0, pr.bottom() - 5.0),
                            egui::vec2((pw - 16.0) * prompt.hold_progress.clamp(0.0, 1.0), 3.0),
                        );
                        painter.rect_filled(pb, egui::Rounding::same(1.5), MetalAnimePalette::GOLD);
                    }
                }
            }
        }

        // 9. UNIVERSAL NOTIFICATION QUEUE (Top-Center/Right stacked deduplicated toasts)
        for (ni, notif) in self.notifications.visible().iter().enumerate() {
            let nw = 264.0;
            let nh = 44.0;
            let nr = egui::Rect::from_min_size(
                egui::pos2(vp.left() + 14.0, vp.top() + 168.0 + ni as f32 * (nh + 6.0)),
                egui::vec2(nw, nh),
            );
            let accent = match notif.kind {
                engine_ui::contextual_ui::NotificationKind::Success
                | engine_ui::contextual_ui::NotificationKind::Quest => MetalAnimePalette::GOLD,
                engine_ui::contextual_ui::NotificationKind::Error
                | engine_ui::contextual_ui::NotificationKind::Warning => MetalAnimePalette::CRIMSON,
                _ => MetalAnimePalette::CYAN,
            };
            draw_angled_panel(
                &painter,
                nr,
                8.0,
                8.0,
                MetalAnimePalette::CHARCOAL,
                accent,
                1.4,
            );
            let title = if notif.count > 1 {
                format!("{} (x{})", notif.title, notif.count)
            } else {
                notif.title.clone()
            };
            painter.text(
                nr.min + egui::vec2(12.0, 7.0),
                egui::Align2::LEFT_TOP,
                title,
                egui::FontId::proportional(10.8),
                MetalAnimePalette::WHITE,
            );
            painter.text(
                nr.min + egui::vec2(12.0, 23.0),
                egui::Align2::LEFT_TOP,
                &notif.subtitle,
                egui::FontId::proportional(8.8),
                MetalAnimePalette::SILVER,
            );
        }

        // 10. CONTEXTUAL VEHICLE HUD (automatically shown when HudContextMode::InVehicle)
        if self.hud_mode == engine_ui::contextual_ui::HudContextMode::InVehicle {
            let vr = egui::Rect::from_center_size(
                egui::pos2(vp.center().x, vp.bottom() - 48.0),
                egui::vec2(260.0, 62.0),
            );
            draw_angled_panel(
                &painter,
                vr,
                12.0,
                12.0,
                MetalAnimePalette::CHARCOAL,
                MetalAnimePalette::CYAN,
                1.8,
            );
            painter.text(
                vr.min + egui::vec2(16.0, 8.0),
                egui::Align2::LEFT_TOP,
                format!("{:.0} KM/H", self.vehicle_hud.speed_kmh),
                egui::FontId::proportional(20.0),
                MetalAnimePalette::WHITE,
            );
            painter.text(
                egui::pos2(vr.right() - 16.0, vr.top() + 10.0),
                egui::Align2::RIGHT_TOP,
                format!("MARCIA {} • [E] ESCI", self.vehicle_hud.gear),
                egui::FontId::proportional(10.5),
                MetalAnimePalette::GOLD,
            );
            let ib =
                egui::Rect::from_min_size(vr.min + egui::vec2(16.0, 42.0), egui::vec2(228.0, 8.0));
            draw_slanted_health_bar(
                &painter,
                ib,
                4.0,
                self.vehicle_hud.integrity_norm,
                self.vehicle_hud.integrity_norm,
                MetalAnimePalette::CYAN,
                MetalAnimePalette::ELECTRIC_PURPLE,
                MetalAnimePalette::ANTHRACITE,
                MetalAnimePalette::CYAN,
                0.0,
            );
        }

        // 11. UNIVERSAL RADIAL MENU
        if self.radial_menu.open && !self.radial_menu.items.is_empty() {
            let rc = vp.center();
            let rad_out = 104.0_f32;
            let rad_in = 32.0_f32;
            if let Some(p) = pointer_pos {
                self.radial_menu.update_pointer(p.x - rc.x, p.y - rc.y);
            }
            painter.circle_filled(
                rc,
                rad_out,
                egui::Color32::from_rgba_unmultiplied(12, 10, 24, 224),
            );
            painter.circle_stroke(
                rc,
                rad_out,
                egui::Stroke::new(1.8_f32, MetalAnimePalette::ELECTRIC_PURPLE),
            );
            painter.circle_filled(rc, rad_in, MetalAnimePalette::ANTHRACITE);
            let n = self.radial_menu.items.len();
            for (idx, item) in self.radial_menu.items.iter().enumerate() {
                let mid_ang = -std::f32::consts::FRAC_PI_2
                    + ((idx as f32 + 0.5) / n as f32) * std::f32::consts::TAU;
                let lp =
                    rc + egui::vec2(mid_ang.cos(), mid_ang.sin()) * ((rad_in + rad_out) * 0.52);
                let is_hov = self.radial_menu.hovered_index == Some(idx);
                let col = if !item.enabled {
                    egui::Color32::from_rgb(100, 100, 120)
                } else if is_hov {
                    MetalAnimePalette::GOLD
                } else {
                    MetalAnimePalette::WHITE
                };
                painter.text(
                    lp,
                    egui::Align2::CENTER_CENTER,
                    &item.label,
                    egui::FontId::proportional(if is_hov { 12.0 } else { 10.5 }),
                    col,
                );
            }
            let center_lbl = self
                .radial_menu
                .hovered_index
                .and_then(|i| self.radial_menu.items.get(i))
                .map(|i| i.label.as_str())
                .unwrap_or(&self.radial_menu.title);
            painter.text(
                rc,
                egui::Align2::CENTER_CENTER,
                center_lbl,
                egui::FontId::proportional(10.0),
                MetalAnimePalette::CYAN,
            );
        }

        // 12. 3D VIEWPORT HITBOX / HURTBOX / PROJECTILE & LIVE STATE/TAG DEBUG VISUALIZER (§8)
        if self.debug_draw_hitboxes {
            let draw_wire_sphere =
                |center: Vec3, radius_m: f32, color: egui::Color32, lbl: Option<&str>| {
                    if let Some(sp) = project_world_to_viewport(center, camera, vp) {
                        let edge =
                            project_world_to_viewport(center + Vec3::Y * radius_m, camera, vp)
                                .map(|ep| (ep - sp).length().clamp(4.0, 140.0))
                                .unwrap_or(14.0);
                        painter.circle_stroke(sp, edge, egui::Stroke::new(1.6_f32, color));
                        if let Some(txt) = lbl {
                            painter.text(
                                sp - egui::vec2(0.0, edge + 6.0),
                                egui::Align2::CENTER_BOTTOM,
                                txt,
                                egui::FontId::monospace(8.5),
                                color,
                            );
                        }
                    }
                };
            // Player humanoid hurtboxes
            for hb in
                engine_gameplay::advanced_combat::CharacterHurtbox::humanoid_set(1, player_pos)
            {
                let col = match hb.zone {
                    engine_gameplay::advanced_combat::HurtboxZone::Head => MetalAnimePalette::GOLD,
                    engine_gameplay::advanced_combat::HurtboxZone::Torso => {
                        egui::Color32::from_rgb(70, 235, 130)
                    }
                    engine_gameplay::advanced_combat::HurtboxZone::Legs => MetalAnimePalette::CYAN,
                };
                draw_wire_sphere(hb.center, hb.radius, col, None);
            }
            // Enemy humanoid hurtboxes
            for (eid, _, epos, _, _, alive) in enemies {
                if !*alive {
                    continue;
                }
                for hb in
                    engine_gameplay::advanced_combat::CharacterHurtbox::humanoid_set(*eid, *epos)
                {
                    let col = match hb.zone {
                        engine_gameplay::advanced_combat::HurtboxZone::Head => {
                            MetalAnimePalette::GOLD
                        }
                        engine_gameplay::advanced_combat::HurtboxZone::Torso => {
                            egui::Color32::from_rgb(80, 220, 120)
                        }
                        engine_gameplay::advanced_combat::HurtboxZone::Legs => {
                            MetalAnimePalette::CYAN
                        }
                    };
                    draw_wire_sphere(hb.center, hb.radius, col, None);
                }
            }
            // Active swept melee capsule
            if let Some((b, t, rad)) = self.active_swept_capsule_viz {
                draw_wire_sphere(b, rad, MetalAnimePalette::CRIMSON, Some("HITBOX"));
                draw_wire_sphere(t, rad, MetalAnimePalette::CRIMSON, None);
                if let (Some(sb), Some(st)) = (
                    project_world_to_viewport(b, camera, vp),
                    project_world_to_viewport(t, camera, vp),
                ) {
                    painter.line_segment(
                        [sb, st],
                        egui::Stroke::new(2.4_f32, MetalAnimePalette::CRIMSON),
                    );
                }
            }
            // Active pooled projectiles
            for p in &self.projectile_pool.slots {
                if p.active {
                    draw_wire_sphere(
                        p.position,
                        p.radius_m.max(0.18),
                        egui::Color32::from_rgb(255, 155, 40),
                        Some("PROJ"),
                    );
                }
            }
        }
        if self.debug_draw_actor_states {
            if let Some(sp) = project_world_to_viewport(player_pos + Vec3::Y * 2.15, camera, vp) {
                let active_ab = self
                    .player_combatant
                    .abilities
                    .active_instances
                    .first()
                    .map(|a| format!("{} ({:?})", a.ability_id, a.state))
                    .or_else(|| self.combat_ctrl.active_node_id.clone())
                    .unwrap_or_else(|| "Idle".into());
                let badge = format!(
                    "[{:?}] {} | HP {:.0}/{:.0} | ST {:.0} | EN {:.0}",
                    self.combat_ctrl.life_state,
                    active_ab,
                    player_hp,
                    self.player_combatant.max_health(),
                    self.combat_ctrl.stamina,
                    self.progression.energy
                );
                painter.text(
                    sp,
                    egui::Align2::CENTER_BOTTOM,
                    badge,
                    egui::FontId::monospace(9.5),
                    MetalAnimePalette::CYAN,
                );
            }
            for (_, ename, epos, ehp, emax, alive) in enemies {
                if !*alive {
                    continue;
                }
                if let Some(sp) = project_world_to_viewport(*epos + Vec3::Y * 2.05, camera, vp) {
                    painter.text(
                        sp,
                        egui::Align2::CENTER_BOTTOM,
                        format!("{} [{:.0}/{:.0}]", ename, ehp, emax),
                        egui::FontId::monospace(9.0),
                        MetalAnimePalette::GOLD,
                    );
                }
            }
        }
    }

    fn draw_full_world_map(
        &mut self,
        ui_ctx: &egui::Context,
        vp: egui::Rect,
        player_pos: Vec3,
        player_yaw: f32,
        enemies: &[(u64, String, Vec3, f32, f32, bool)],
    ) {
        let map_rect = vp.shrink(28.0);
        let painter = ui_ctx.layer_painter(egui::LayerId::new(
            egui::Order::Tooltip,
            egui::Id::new("full_world_map_overlay"),
        ));
        draw_angled_panel(
            &painter,
            map_rect,
            20.0,
            20.0,
            egui::Color32::from_rgba_unmultiplied(12, 12, 22, 248),
            MetalAnimePalette::ELECTRIC_PURPLE,
            2.2,
        );

        // Interactive Pan & Zoom inside map canvas
        let canvas = egui::Rect::from_min_max(
            map_rect.min + egui::vec2(14.0, 48.0),
            map_rect.max - egui::vec2(230.0, 14.0),
        );
        let (scroll_y, drag_delta, right_click_pos) = ui_ctx.input(|i| {
            let hov = i.pointer.hover_pos().map_or(false, |p| canvas.contains(p));
            let sc = if hov { i.raw_scroll_delta.y } else { 0.0 };
            let dd = if hov && i.pointer.primary_down() {
                i.pointer.delta()
            } else {
                egui::Vec2::ZERO
            };
            let rc = if hov && i.pointer.secondary_clicked() {
                i.pointer.interact_pos()
            } else {
                None
            };
            (sc, dd, rc)
        });
        if scroll_y.abs() > 0.1 {
            let factor = if scroll_y > 0.0 { 1.15 } else { 0.87 };
            self.full_map.zoom_px_per_m = (self.full_map.zoom_px_per_m * factor).clamp(0.08, 4.5);
        }
        if drag_delta != egui::Vec2::ZERO {
            let z = self.full_map.zoom_px_per_m;
            self.full_map.pan_xz[0] -= drag_delta.x / z;
            self.full_map.pan_xz[1] += drag_delta.y / z;
        }
        let z = self.full_map.zoom_px_per_m;
        let to_scr = |wx: f32, wz: f32| -> egui::Pos2 {
            egui::pos2(
                canvas.center().x + (wx - self.full_map.pan_xz[0]) * z,
                canvas.center().y - (wz - self.full_map.pan_xz[1]) * z,
            )
        };
        if let Some(rc) = right_click_pos {
            let wx = self.full_map.pan_xz[0] + (rc.x - canvas.center().x) / z;
            let wz = self.full_map.pan_xz[1] - (rc.y - canvas.center().y) / z;
            self.full_map.custom_waypoint_xz = Some([wx, wz]);
        }

        // Header bar
        let map_city = if self.cartography.city_name.is_empty() {
            "MONDO DI GIOCO"
        } else {
            &self.cartography.city_name
        };
        painter.text(
            map_rect.min + egui::vec2(22.0, 14.0),
            egui::Align2::LEFT_TOP,
            format!(
                "MAPPA {}  —  RETE CARTOGRAFICA UNIFICATA",
                map_city.to_uppercase()
            ),
            egui::FontId::proportional(15.0),
            MetalAnimePalette::WHITE,
        );
        painter.text(
            egui::pos2(canvas.right(), map_rect.top() + 17.0),
            egui::Align2::RIGHT_TOP,
            "Trascina: Pan • Rotella: Zoom • Click Destro: Waypoint • [M] Chiudi",
            egui::FontId::proportional(10.0),
            MetalAnimePalette::CYAN,
        );

        // Clip map rendering inside canvas
        let mp = painter.with_clip_rect(canvas);
        mp.rect_filled(
            canvas,
            egui::Rounding::same(4.0),
            MetalAnimePalette::ANTHRACITE,
        );

        let vis_half_w = canvas.width() * 0.5 / z + 40.0;
        let vis_half_h = canvas.height() * 0.5 / z + 40.0;
        let (cx, cz) = (self.full_map.pan_xz[0], self.full_map.pan_xz[1]);

        // Areas (Parks, Water, Piazzas)
        for a in &self.cartography.areas {
            if a.kind == AreaKind::District {
                continue;
            }
            if a.bbox_max[0] < cx - vis_half_w
                || a.bbox_min[0] > cx + vis_half_w
                || a.bbox_max[1] < cz - vis_half_h
                || a.bbox_min[1] > cz + vis_half_h
            {
                continue;
            }
            let col = match a.kind {
                AreaKind::Park => egui::Color32::from_rgba_unmultiplied(40, 88, 58, 175),
                AreaKind::Water => egui::Color32::from_rgba_unmultiplied(18, 52, 98, 200),
                AreaKind::Piazza => egui::Color32::from_rgba_unmultiplied(68, 64, 86, 150),
                _ => egui::Color32::TRANSPARENT,
            };
            if a.polygon_xz.len() >= 3 {
                let mut pts: Vec<egui::Pos2> =
                    a.polygon_xz.iter().map(|p| to_scr(p[0], p[1])).collect();
                pts.push(pts[0]);
                mp.add(egui::Shape::line(pts, egui::Stroke::new(2.0_f32, col)));
            }
        }

        // Roads with zoom-based LOD
        if self.full_map.show_roads {
            for r in &self.cartography.roads {
                if z < 0.25
                    && !matches!(
                        r.class,
                        RoadClass::Motorway | RoadClass::Primary | RoadClass::Secondary
                    )
                {
                    continue;
                }
                if r.bbox_max[0] < cx - vis_half_w
                    || r.bbox_min[0] > cx + vis_half_w
                    || r.bbox_max[1] < cz - vis_half_h
                    || r.bbox_min[1] > cz + vis_half_h
                {
                    continue;
                }
                let (w, col) = match r.class {
                    RoadClass::Motorway | RoadClass::Primary => (
                        (3.5 * z).clamp(1.5, 6.0),
                        egui::Color32::from_rgb(155, 165, 205),
                    ),
                    RoadClass::Secondary | RoadClass::Tertiary => (
                        (2.4 * z).clamp(1.0, 4.5),
                        egui::Color32::from_rgb(112, 122, 160),
                    ),
                    RoadClass::Railway => (1.8, egui::Color32::from_rgb(190, 138, 80)),
                    _ => (
                        (1.6 * z).clamp(0.8, 3.2),
                        egui::Color32::from_rgb(76, 84, 115),
                    ),
                };
                let pts: Vec<egui::Pos2> = r.points_xz.iter().map(|p| to_scr(p[0], p[1])).collect();
                if pts.len() >= 2 {
                    mp.add(egui::Shape::line(pts, egui::Stroke::new(w, col)));
                }
            }
        }

        // Buildings (playable 3D vs non-playable vector city!)
        if self.full_map.show_buildings && z >= 0.28 {
            let mut mesh = egui::Mesh::default();
            for b in &self.cartography.buildings {
                if !b.is_playable_3d && !self.full_map.show_non_playable {
                    continue;
                }
                if b.bbox_max[0] < cx - vis_half_w
                    || b.bbox_min[0] > cx + vis_half_w
                    || b.bbox_max[1] < cz - vis_half_h
                    || b.bbox_min[1] > cz + vis_half_h
                {
                    continue;
                }
                let col = if b.is_playable_3d {
                    egui::Color32::from_rgb(92, 98, 132)
                } else {
                    egui::Color32::from_rgba_unmultiplied(46, 48, 70, 145)
                };
                let base_v = mesh.vertices.len() as u32;
                for p in &b.polygon_xz {
                    mesh.vertices.push(egui::epaint::Vertex {
                        pos: to_scr(p[0], p[1]),
                        uv: egui::pos2(0.0, 0.0),
                        color: col,
                    });
                }
                for &idx in &b.tri_indices {
                    mesh.indices.push(base_v + idx);
                }
            }
            if !mesh.indices.is_empty() {
                mp.add(egui::Shape::mesh(mesh));
            }
        }

        // Playable 3D area boundary highlight
        let play_c = to_scr(
            self.cartography.playable_center_xz[0],
            self.cartography.playable_center_xz[1],
        );
        let play_r = self.cartography.playable_radius_m * z;
        mp.circle_stroke(
            play_c,
            play_r,
            egui::Stroke::new(2.0_f32, MetalAnimePalette::CYAN),
        );
        mp.text(
            play_c + egui::vec2(0.0, -play_r - 12.0),
            egui::Align2::CENTER_BOTTOM,
            "AREA 3D GIOCABILE",
            egui::FontId::proportional(10.5),
            MetalAnimePalette::CYAN,
        );

        // District Labels
        for a in self
            .cartography
            .areas
            .iter()
            .filter(|a| a.kind == AreaKind::District)
        {
            let sp = to_scr(a.centroid_xz[0], a.centroid_xz[1]);
            if canvas.contains(sp) {
                mp.text(
                    sp,
                    egui::Align2::CENTER_CENTER,
                    a.name.to_uppercase(),
                    egui::FontId::proportional(12.0),
                    MetalAnimePalette::GOLD,
                );
            }
        }

        // POIs
        if self.full_map.show_pois && z >= 0.45 {
            for poi in &self.cartography.pois {
                let sp = to_scr(poi.xz[0], poi.xz[1]);
                if canvas.contains(sp) {
                    let col = match poi.kind {
                        MapPoiKind::TransitStop | MapPoiKind::TrainStation => {
                            MetalAnimePalette::CYAN
                        }
                        MapPoiKind::Landmark => MetalAnimePalette::GOLD,
                        _ => MetalAnimePalette::SILVER,
                    };
                    mp.circle_filled(sp, 3.0, col);
                    if z >= 1.1 {
                        mp.text(
                            sp + egui::vec2(5.0, 0.0),
                            egui::Align2::LEFT_CENTER,
                            &poi.name,
                            egui::FontId::proportional(8.8),
                            col,
                        );
                    }
                }
            }
        }

        // Enemies, Waypoint & Player
        for (_, ename, epos, _, _, alive) in enemies {
            if !alive {
                continue;
            }
            let p = to_scr(epos.x, epos.z);
            let is_boss =
                ename.to_lowercase().contains("boss") || ename.to_lowercase().contains("capo");
            mp.circle_filled(
                p,
                if is_boss { 5.5 } else { 3.5 },
                if is_boss {
                    MetalAnimePalette::GOLD
                } else {
                    MetalAnimePalette::CRIMSON
                },
            );
        }
        if let Some(wp) = self.full_map.custom_waypoint_xz.or(self.quest_waypoint_xz) {
            if let Some(route) = Self::gps_route_cached(
                &self.cartography,
                &mut self.cached_gps_route,
                [player_pos.x, player_pos.z],
                wp,
            ) {
                if route.waypoints_xz.len() >= 2 {
                    let rpts: Vec<egui::Pos2> = route
                        .waypoints_xz
                        .iter()
                        .map(|p| to_scr(p[0], p[1]))
                        .collect();
                    mp.add(egui::Shape::line(
                        rpts,
                        egui::Stroke::new(3.0_f32, MetalAnimePalette::CYAN),
                    ));
                }
            }
            let p = to_scr(wp[0], wp[1]);
            mp.circle_stroke(p, 7.0, egui::Stroke::new(2.0_f32, MetalAnimePalette::GOLD));
        }
        let pp = to_scr(player_pos.x, player_pos.z);
        let p_dir = egui::vec2(player_yaw.sin(), -player_yaw.cos());
        let p_perp = egui::vec2(-p_dir.y, p_dir.x);
        mp.add(egui::Shape::convex_polygon(
            vec![
                pp + p_dir * 9.0,
                pp - p_dir * 5.0 + p_perp * 6.0,
                pp - p_dir * 5.0 - p_perp * 6.0,
            ],
            MetalAnimePalette::WHITE,
            egui::Stroke::new(1.5_f32, MetalAnimePalette::CYAN),
        ));

        // Right Side Search, Filter & Legend Panel
        let side = egui::Rect::from_min_max(
            egui::pos2(canvas.right() + 12.0, canvas.top()),
            map_rect.max - egui::vec2(14.0, 14.0),
        );
        draw_angled_panel(
            &painter,
            side,
            8.0,
            8.0,
            MetalAnimePalette::ANTHRACITE,
            MetalAnimePalette::ELECTRIC_PURPLE,
            1.4,
        );
        egui::Area::new(egui::Id::new("full_map_side_controls"))
            .fixed_pos(side.min + egui::vec2(10.0, 10.0))
            .order(egui::Order::Tooltip)
            .show(ui_ctx, |ui| {
                ui.set_width(side.width() - 20.0);
                ui.colored_label(MetalAnimePalette::GOLD, "FILTRI & RICERCA");
                ui.text_edit_singleline(&mut self.full_map.search_query);
                ui.checkbox(&mut self.full_map.show_buildings, "Edifici");
                ui.checkbox(&mut self.full_map.show_roads, "Strade e Ferrovie");
                ui.checkbox(&mut self.full_map.show_pois, "Fermate Trasporto / POI");
                ui.checkbox(
                    &mut self.full_map.show_non_playable,
                    "Aree vettoriali extra-3D",
                );
                if ui.button("Centra sul Giocatore").clicked() {
                    self.full_map.pan_xz = [player_pos.x, player_pos.z];
                    self.full_map.zoom_px_per_m = 1.15;
                }
                if !self.full_map.search_query.trim().is_empty() {
                    let q = self.full_map.search_query.to_lowercase();
                    ui.separator();
                    let mut shown = 0usize;
                    for r in &self.cartography.roads {
                        if !r.name.is_empty() && r.name.to_lowercase().contains(&q) {
                            if ui.small_button(&r.name).clicked() {
                                let c = r.points_xz[r.points_xz.len() / 2];
                                self.full_map.pan_xz = c;
                                self.full_map.zoom_px_per_m = 1.6;
                            }
                            shown += 1;
                            if shown >= 5 {
                                break;
                            }
                        }
                    }
                    for p in &self.cartography.pois {
                        if shown >= 8 {
                            break;
                        }
                        if p.name.to_lowercase().contains(&q) {
                            if ui.small_button(format!("📍 {}", p.name)).clicked() {
                                self.full_map.pan_xz = p.xz;
                                self.full_map.zoom_px_per_m = 1.8;
                            }
                            shown += 1;
                        }
                    }
                }
                ui.separator();
                ui.colored_label(
                    MetalAnimePalette::CYAN,
                    format!("Edifici totali: {}", self.cartography.buildings.len()),
                );
                ui.colored_label(
                    MetalAnimePalette::SILVER,
                    format!(
                        "Strade: {} | POI: {}",
                        self.cartography.roads.len(),
                        self.cartography.pois.len()
                    ),
                );
                ui.label("— Bordo Ciano: Zona 3D");
                ui.label("— Grigio Scuro: Vettoriale");
            });
    }
}

#[cfg(test)]
mod combo_project_tests {
    use super::*;

    fn timed_test_ability() -> AttackData {
        AttackData {
            attack_id: "test.timed_slash".into(),
            display_name: "Timed Slash".into(),
            animation_tag: "anim.test".into(),
            startup_s: 0.10,
            active_s: 0.20,
            recovery_s: 0.30,
            base_damage: 25.0,
            stamina_cost: 12.0,
            energy_cost: 10.0,
            cooldown_s: 1.0,
            hitbox: engine_gameplay::action_combat::HitboxShape::ArcSweep {
                range_mm: 2400,
                half_angle_deg: 60,
            },
            max_targets: 3,
            knockback_impulse: 4.0,
            launch_up_impulse: 0.0,
            reaction: engine_gameplay::action_combat::HitReaction::Flinch,
            hitstop_s: 0.04,
            camera_shake: 0.2,
            vfx_tag: None,
            audio_tag: None,
            next_combo_ids: Vec::new(),
            cinematic_fov_deg: None,
            cinematic_time_scale: None,
        }
    }

    fn timed_test_state() -> ActionRpgPieState {
        let mut state = ActionRpgPieState::default();
        state.abilities.push(timed_test_ability());
        state.progression.energy = 100.0;
        state.combat_ctrl.stamina = 100.0;
        state
    }

    fn timed_test_candidates() -> [(u64, Vec3, bool); 1] {
        [(42, Vec3::new(0.0, 0.0, 1.5), true)]
    }

    #[test]
    fn timed_ability_does_not_evaluate_hits_during_startup() {
        let mut state = timed_test_state();
        let candidates = timed_test_candidates();
        assert!(state
            .try_cast_ability(0, Vec3::ZERO, Vec3::Z, &candidates)
            .is_some());
        assert!(state
            .tick_pending_ability(0.04, Vec3::ZERO, Vec3::Z, &candidates)
            .is_none());
        assert!(state
            .tick_pending_ability(0.05, Vec3::ZERO, Vec3::Z, &candidates)
            .is_none());
        assert_eq!(state.combo.hit_count, 0);
    }

    #[test]
    fn timed_ability_evaluates_hits_when_frame_overlaps_active_window() {
        let mut state = timed_test_state();
        let candidates = timed_test_candidates();
        assert!(state
            .try_cast_ability(0, Vec3::ZERO, Vec3::Z, &candidates)
            .is_some());
        assert!(state
            .tick_pending_ability(0.09, Vec3::ZERO, Vec3::Z, &candidates)
            .is_none());
        let hit_event = state.tick_pending_ability(0.02, Vec3::ZERO, Vec3::Z, &candidates);
        assert_eq!(hit_event.as_ref().map(|(_, hits)| hits.len()), Some(1));
        assert_eq!(hit_event.unwrap().1[0].0, 42);
    }

    #[test]
    fn timed_ability_finishes_only_after_recovery_and_blocks_another_cast() {
        let mut state = timed_test_state();
        let candidates = timed_test_candidates();
        assert!(state
            .try_cast_ability(0, Vec3::ZERO, Vec3::Z, &candidates)
            .is_some());
        assert!(state.has_pending_ability());
        assert!(state
            .try_cast_ability(0, Vec3::ZERO, Vec3::Z, &candidates)
            .is_none());
        assert!((state.combat_ctrl.stamina - 88.0).abs() < 1e-4);
        assert!((state.progression.energy - 90.0).abs() < 1e-4);
        assert!(state
            .tick_pending_ability(0.10, Vec3::ZERO, Vec3::Z, &candidates)
            .is_none());
        assert!(state
            .tick_pending_ability(0.20, Vec3::ZERO, Vec3::Z, &candidates)
            .is_some());
        assert!(state.has_pending_ability());
        assert!(state
            .tick_pending_ability(0.30, Vec3::ZERO, Vec3::Z, &candidates)
            .is_none());
        assert!(!state.has_pending_ability());
        state.tick_timers(1.1);
        assert!(state
            .try_cast_ability(0, Vec3::ZERO, Vec3::Z, &candidates)
            .is_some());
    }

    #[test]
    fn timed_ability_evaluates_its_active_window_only_once() {
        let mut state = timed_test_state();
        let candidates = timed_test_candidates();
        assert!(state
            .try_cast_ability(0, Vec3::ZERO, Vec3::Z, &candidates)
            .is_some());
        assert!(state
            .tick_pending_ability(0.11, Vec3::ZERO, Vec3::Z, &candidates)
            .is_some());
        let hit_count_after_first_active_tick = state.combo.hit_count;
        assert!(hit_count_after_first_active_tick > 0);
        assert!(state
            .tick_pending_ability(0.05, Vec3::ZERO, Vec3::Z, &candidates)
            .is_none());
        assert_eq!(state.combo.hit_count, hit_count_after_first_active_tick);
    }

    #[test]
    fn cancelling_pending_ability_releases_cast_lock() {
        let mut state = timed_test_state();
        let mut second_ability = timed_test_ability();
        second_ability.attack_id = "test.timed_crush".into();
        state.abilities.push(second_ability);
        let candidates = timed_test_candidates();

        assert!(state
            .try_cast_ability(0, Vec3::ZERO, Vec3::Z, &candidates)
            .is_some());
        assert!(state.has_pending_ability());
        state.cancel_pending_ability();
        assert!(!state.has_pending_ability());
        assert!(state
            .try_cast_ability(1, Vec3::ZERO, Vec3::Z, &candidates)
            .is_some());
        assert!(state.has_pending_ability());
    }

    #[test]
    fn stopping_pickup_session_clears_held_state_but_preserves_authored_graphs() {
        let mut state = ActionRpgPieState::default();
        let entry = state.unarmed_combo.entry_light.clone();
        state
            .unarmed_combo
            .nodes
            .get_mut(&entry)
            .unwrap()
            .animation_clip = "AuthoredClip".into();
        state.equipped_item_entity_id = Some(engine_core::world::EntityId::new_v4());
        state.weapon_equipped = true;
        state.combat_ctrl.weapon_in_inventory =
            Some(engine_gameplay::advanced_combat::MeleeWeaponAsset::preset_wooden_club_or_bat());
        state.combat_ctrl.weapon_drawn_in_hand = true;
        assert!(state.edge_trigger(6, true));
        state.reset_pickup_session();
        assert!(state.equipped_item_entity_id.is_none());
        assert!(state.combat_ctrl.weapon_in_inventory.is_none());
        assert!(!state.weapon_equipped);
        assert!(state.edge_trigger(6, true));
        assert_eq!(
            state.unarmed_combo.nodes[&entry].animation_clip,
            "AuthoredClip"
        );
    }

    #[test]
    fn project_load_restores_authored_combo_and_reports_corrupt_files() {
        let project = std::env::temp_dir().join(format!(
            "red-dragon-project-combo-test-{}",
            engine_core::world::EntityId::new_v4()
        ));
        let data = project.join("Content").join("Data");
        let mut graph = engine_gameplay::advanced_combat::ComboGraphAsset::preset_unarmed_brawler();
        graph
            .nodes
            .get_mut(&graph.entry_light)
            .unwrap()
            .animation_clip = "SavedPunch".into();
        graph
            .save_to_file(&data.join("combo_unarmed.json"))
            .unwrap();

        let mut state = ActionRpgPieState::default();
        state.load_from_project_dir(&project, "test");
        assert_eq!(
            state.unarmed_combo.nodes[&state.unarmed_combo.entry_light].animation_clip,
            "SavedPunch"
        );
        assert!(state.unarmed_combo_load_error.is_none());
        assert!(state.weapon_combo_load_error.is_none()); // absent file uses the default

        std::fs::write(data.join("combo_weapon.json"), b"not json").unwrap();
        state.load_from_project_dir(&project, "test");
        assert!(state.weapon_combo_load_error.is_some());
        assert_eq!(
            state.unarmed_combo.nodes[&state.unarmed_combo.entry_light].animation_clip,
            "SavedPunch"
        );
        std::fs::remove_dir_all(project).unwrap();
    }

    #[test]
    fn ability_cast_blocks_in_vehicle_and_enforces_stamina_cost() {
        let mut state = ActionRpgPieState::default();
        state.abilities.push(AttackData {
            attack_id: "test.slash".into(),
            display_name: "Test Slash".into(),
            animation_tag: "anim.test".into(),
            startup_s: 0.08,
            active_s: 0.12,
            recovery_s: 0.16,
            base_damage: 25.0,
            stamina_cost: 12.0,
            energy_cost: 10.0,
            cooldown_s: 1.0,
            hitbox: engine_gameplay::action_combat::HitboxShape::ArcSweep {
                range_mm: 2400,
                half_angle_deg: 60,
            },
            max_targets: 3,
            knockback_impulse: 4.0,
            launch_up_impulse: 0.0,
            reaction: engine_gameplay::action_combat::HitReaction::Flinch,
            hitstop_s: 0.04,
            camera_shake: 0.2,
            vfx_tag: None,
            audio_tag: None,
            next_combo_ids: Vec::new(),
            cinematic_fov_deg: None,
            cinematic_time_scale: None,
        });
        state.progression.energy = 100.0;
        state.combat_ctrl.stamina = 100.0;
        // Seated in vehicle -> cannot cast melee abilities
        state.active_vehicle_id = Some(engine_core::world::EntityId::new_v4());
        assert!(state
            .try_cast_ability(0, Vec3::ZERO, Vec3::Z, &[])
            .is_none());

        // On foot with insufficient stamina -> blocked
        state.active_vehicle_id = None;
        state.combat_ctrl.stamina = 0.0;
        assert!(state
            .try_cast_ability(0, Vec3::ZERO, Vec3::Z, &[])
            .is_none());

        // On foot with enough stamina & energy -> succeeds and consumes stamina
        state.combat_ctrl.stamina = 50.0;
        let cast = state.try_cast_ability(0, Vec3::ZERO, Vec3::Z, &[]);
        assert!(cast.is_some());
        assert!((state.combat_ctrl.stamina - 38.0).abs() < 1e-4);
        assert!((state.progression.energy - 90.0).abs() < 1e-4);
    }

    #[test]
    fn ability_cast_rejects_combat_lockouts_without_spending_resources() {
        let mut state = ActionRpgPieState::default();
        state.abilities.push(AttackData {
            attack_id: "test.lockout".into(),
            display_name: "Test Lockout".into(),
            animation_tag: "anim.test".into(),
            startup_s: 0.08,
            active_s: 0.12,
            recovery_s: 0.16,
            base_damage: 25.0,
            stamina_cost: 12.0,
            energy_cost: 10.0,
            cooldown_s: 1.0,
            hitbox: engine_gameplay::action_combat::HitboxShape::ArcSweep {
                range_mm: 2400,
                half_angle_deg: 60,
            },
            max_targets: 3,
            knockback_impulse: 4.0,
            launch_up_impulse: 0.0,
            reaction: engine_gameplay::action_combat::HitReaction::Flinch,
            hitstop_s: 0.04,
            camera_shake: 0.2,
            vfx_tag: None,
            audio_tag: None,
            next_combo_ids: Vec::new(),
            cinematic_fov_deg: None,
            cinematic_time_scale: None,
        });
        state.progression.energy = 100.0;
        state.combat_ctrl.stamina = 100.0;

        state.combat_ctrl.life_state =
            engine_gameplay::advanced_combat::CharacterLifeState::Stunned;
        assert!(state
            .try_cast_ability(0, Vec3::ZERO, Vec3::Z, &[])
            .is_none());
        state.combat_ctrl.life_state = engine_gameplay::advanced_combat::CharacterLifeState::Alive;

        state.combat_ctrl.active_node_id = Some("attack.light".into());
        assert!(state
            .try_cast_ability(0, Vec3::ZERO, Vec3::Z, &[])
            .is_none());
        state.combat_ctrl.active_node_id = None;

        state.combat_ctrl.dodge_timer_s = 0.2;
        assert!(state
            .try_cast_ability(0, Vec3::ZERO, Vec3::Z, &[])
            .is_none());
        state.combat_ctrl.dodge_timer_s = 0.0;

        assert!((state.combat_ctrl.stamina - 100.0).abs() < 1e-4);
        assert!((state.progression.energy - 100.0).abs() < 1e-4);
        assert!(!state.cooldowns.contains_key("test.lockout"));
    }

    #[test]
    fn ability_cast_during_movement_blocking_hit_reaction_spends_nothing() {
        let mut state = ActionRpgPieState::default();
        state.abilities.push(timed_test_ability());
        state.progression.energy = 100.0;
        state.combat_ctrl.stamina = 100.0;
        state.protagonist_hit_reaction.phase =
            engine_animation::combat_reactions::ReactionPhase::Stagger;

        assert!(state.protagonist_hit_reaction.blocks_movement());
        assert!(state
            .try_cast_ability(0, Vec3::ZERO, Vec3::Z, &[])
            .is_none());
        assert!((state.combat_ctrl.stamina - 100.0).abs() < 1e-4);
        assert!((state.progression.energy - 100.0).abs() < 1e-4);
        assert!(!state.cooldowns.contains_key("test.timed_slash"));
        assert!(!state.has_pending_ability());
    }

    #[test]
    fn vehicle_camera_preset_uses_prefab_sockets_and_starts_on_chase() {
        let mut state = ActionRpgPieState::default();
        state.set_active_vehicle_camera_preset(engine_gameplay::vehicle::VehicleKind::UrbanBus);
        assert_eq!(state.active_vehicle_cameras.len(), 4);
        assert_eq!(state.active_vehicle_camera().unwrap().id, "FarChase");
        state.cycle_active_vehicle_camera();
        assert_eq!(state.active_vehicle_camera().unwrap().id, "DriverCockpit");

        state.set_active_vehicle_camera_preset(engine_gameplay::vehicle::VehicleKind::Sedan);
        assert_eq!(state.active_vehicle_cameras.len(), 6);
        assert_eq!(state.active_vehicle_camera().unwrap().id, "CloseChase");
        state.cycle_active_vehicle_camera();
        assert_eq!(state.active_vehicle_camera().unwrap().id, "TopDownChase");
        assert_eq!(
            state
                .active_vehicle_cameras
                .iter()
                .filter(|cam| cam.interior_view)
                .count(),
            2
        );

        state.set_active_vehicle_camera_preset(engine_gameplay::vehicle::VehicleKind::Boat);
        assert_eq!(state.active_vehicle_cameras.len(), 1);
        assert_eq!(state.active_vehicle_camera().unwrap().id, "FallbackChase");
    }

    #[test]
    fn anime_character_material_tuning_eliminates_plastic_sheen() {
        let mut skin = engine_core::material::Material::preset(
            "Remy_Body_Mat",
            engine_core::material::PhysicalSurfaceType::Dirt,
        );
        skin.roughness = 0.1;
        skin.metallic = 0.5;
        crate::EditorApp::tune_character_anime_material(&mut skin);
        assert_eq!(
            skin.shading_model,
            engine_core::material::MaterialShadingModel::Subsurface
        );
        assert_eq!(skin.metallic, 0.0);
        assert!(skin.roughness >= 0.70);

        let mut shirt = engine_core::material::Material::preset(
            "Remy_Top_Mat",
            engine_core::material::PhysicalSurfaceType::Dirt,
        );
        shirt.roughness = 0.15;
        crate::EditorApp::tune_character_anime_material(&mut shirt);
        assert_eq!(shirt.metallic, 0.0);
        assert!(shirt.roughness >= 0.80);
    }

    #[test]
    fn bone_role_classification_identifies_driving_and_recoil_bones() {
        let skel = engine_animation::Skeleton {
            name: "test".into(),
            bones: vec![
                engine_animation::Bone {
                    name: "mixamorig:Hips".into(),
                    parent: None,
                    local_bind_pose: engine_animation::BoneTransform::default(),
                    inverse_bind_matrix: glam::Mat4::IDENTITY,
                },
                engine_animation::Bone {
                    name: "mixamorig:LeftUpLeg".into(),
                    parent: Some(0),
                    local_bind_pose: engine_animation::BoneTransform::default(),
                    inverse_bind_matrix: glam::Mat4::IDENTITY,
                },
                engine_animation::Bone {
                    name: "mixamorig:Head".into(),
                    parent: Some(0),
                    local_bind_pose: engine_animation::BoneTransform::default(),
                    inverse_bind_matrix: glam::Mat4::IDENTITY,
                },
            ],
            root_transform: glam::Mat4::IDENTITY,
        };
        let roles = crate::EditorApp::build_mannequin_bone_roles(&skel);
        assert_eq!(roles.len(), 3);
        assert_eq!(roles[0], crate::app::pie_loop::BoneRole::Hips);
        assert_eq!(roles[1], crate::app::pie_loop::BoneRole::LeftUpLeg);
        assert_eq!(roles[2], crate::app::pie_loop::BoneRole::Head);
    }

    #[test]
    fn project_vfx_bindings_load_and_resolve_in_vfx_controller() {
        let tmp = std::env::temp_dir().join("rde_vfx_bindings_fixture");
        let data_dir = tmp.join("Content").join("Data");
        let _ = std::fs::create_dir_all(&data_dir);
        let sample = serde_json::to_string_pretty(&ProjectVfxBindings::default()).unwrap();
        std::fs::write(data_dir.join("vfx_bindings.json"), sample).unwrap();

        let mut state = ActionRpgPieState::default();
        state.load_from_project_dir(&tmp, "GenericActionProject");
        let _ = std::fs::remove_dir_all(&tmp);
        let ctrl = engine_render::niagara::VfxController::default();

        for id in [
            &state.vfx_bindings.light_hit_vfx,
            &state.vfx_bindings.heavy_hit_vfx,
            &state.vfx_bindings.weapon_hit_vfx,
            &state.vfx_bindings.critical_hit_vfx,
            &state.vfx_bindings.dodge_vfx,
            &state.vfx_bindings.parry_vfx,
            &state.vfx_bindings.block_vfx,
            &state.vfx_bindings.landing_vfx,
            &state.vfx_bindings.enemy_stun_vfx,
            &state.vfx_bindings.enemy_death_vfx,
            &state.vfx_bindings.vehicle_exhaust_vfx,
            &state.vfx_bindings.vehicle_drift_vfx,
        ] {
            assert!(
                ctrl.library.contains_key(id.as_str()),
                "Bound VFX preset '{}' must exist in VfxController library",
                id
            );
        }
        assert_eq!(state.vfx_bindings.skill_slot_vfx.len(), 4);
        for slot_id in &state.vfx_bindings.skill_slot_vfx {
            if slot_id.starts_with("COMP_") {
                assert!(ctrl.compositions.contains_key(slot_id.as_str()));
            } else {
                assert!(ctrl.library.contains_key(slot_id.as_str()));
            }
        }
    }
}
