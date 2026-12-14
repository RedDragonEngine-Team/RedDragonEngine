//! Unreal Engine 5-Layout Windows Vulkan 1.3 Editor.
//! Matches the exact UE5 Editor structure:
//! - Top Menu Bar + Level Tab + Main Toolbar
//! - Left: Place Actors (with search & actor cards) / Landscape Sculpt
//! - Center: Live Vulkan 3D Viewport with floating UE5 Perspective/Lit/Show & Gizmo pills
//! - Inner-Right: Details Panel (Actor header, RGB Transform, Mobility, Materials, Lumen GI)
//! - Far-Right: Outliner (Visibility eye, hierarchical tree, Type column, actor count)
//! - Bottom: Content Browser (Favorites/Tree + Golden Folders) + Blueprint Graph + Output Log + Profiler + AI MCP
//! - Very Bottom: UE5 Status Bar with live `Cmd` Console

mod action_rpg_pie;
mod app;
mod behavior_tree_editor;
mod blueprint_editor;
mod blueprint_minimap;
mod blueprint_palette;
mod blueprint_viewport;
mod character_debug;
mod class_picker;
mod combat_editor;
pub(crate) mod creation_wizards;
mod dialogue_editor;
mod docking;
mod dragon_graphics_studio;
mod enhanced_input_editor;
mod export_dialog;
mod gizmo;
mod import_dialog;
mod landscape_tools;
mod material_editor;
mod metasound;
mod npc_targeting_editor;
mod packager;
mod pro_editor_tools;
mod profiler_panel;
mod project_browser;
mod quest_editor;
mod templates;
mod theme;
mod ue5_panels;
mod ui_design_system;
mod ui_designer;
mod unified_graph;
mod urban_world_editor;
mod vehicle_editor;
mod viewport_helpers;

use engine_ai::{McpServer, MultiAgentCoordinator};
use engine_animation::{AnimStateMachine, AnimationClip, Skeleton};
use engine_audio::LiveAudioMixer;
use engine_core::hooks::core_hooks;
use engine_core::material::PhysicalSurfaceType;
use engine_core::plugin::PluginManager;
use engine_core::project::ProjectManifest;
use engine_core::world::{Entity, EntityId, Transform};
use engine_core::EngineContext;
use engine_gameplay::camera::{Camera, CameraKeyframe, CutsceneTimeline};
use engine_gameplay::dialogue::{DialogueChoice, DialogueNode, DialogueRunner, DialogueTree};
use engine_gameplay::player_controller::PlayerController;
use engine_gameplay::quest::{Quest, QuestManager, QuestObjective, QuestStatus};
use engine_physics::impact::ImpactReport;
use engine_physics::materials::MaterialKind;
use engine_physics::{BodyKind, ColliderShapeDesc, PhysicsWorld, RigidBodyDesc};
use engine_render::particles::{NiagaraSystem, ParticleEmitterConfig};
use engine_render::vulkan_renderer::VulkanRenderer;
use engine_scripting::{BlueprintGraph, BlueprintLibrary, BlueprintNodeKind};
use engine_ui::{UiRect, UiTree, Widget, WidgetKind};
use engine_world::blockout::blockout_stairs;
use engine_world::geo_lidar::{import_geojson_city, sample_palermo_geojson, GeoOrigin};
use engine_world::navmesh::{NavAgent, NavGrid};
use engine_world::optimization::ChunkStreamer;
use engine_world::terrain::{Terrain, TerrainBrush};
use engine_world::tiled_navmesh::{NavTileCoord, TiledNavMesh, TiledNavMeshConfig};
use gizmo::{GizmoHandle, GizmoTool};
use glam::{Quat, Vec3};
#[cfg(feature = "plugin_prerendered_bg")]
use plugin_prerendered_bg::PreRenderedBgPlugin;
#[cfg(feature = "plugin_survival_horror")]
use plugin_survival_horror::SurvivalHorrorPlugin;
use serde_json::json;
use std::collections::HashSet;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use winit::event_loop::{ControlFlow, EventLoop};
use winit::keyboard::KeyCode;
use winit::window::{Window, WindowId};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EditorMode {
    Select,
    Landscape,
    Blockout,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BottomTab {
    ContentBrowser,
    Blueprints,
    OutputLog,
    Profiler,
    AiAgents,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct SceneCameraDirectorState {
    pub active_camera_name: Option<String>,
    pub previous_camera_name: Option<String>,
    pub active_trigger_id: Option<EntityId>,
    pub fired_one_shots: std::collections::HashSet<EntityId>,
    pub current_rot: Option<Quat>,
    pub blend_from: Option<(Vec3, Vec3, f32)>,
    pub blend_elapsed: f32,
    pub blend_duration: f32,
    pub loaded_plate_key: Option<String>,
}

impl SceneCameraDirectorState {
    pub fn reset(&mut self) {
        self.active_camera_name = None;
        self.previous_camera_name = None;
        self.active_trigger_id = None;
        self.fired_one_shots.clear();
        self.current_rot = None;
        self.blend_from = None;
        self.blend_elapsed = 0.0;
        self.blend_duration = 0.0;
        self.loaded_plate_key = None;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PlaceActorKind {
    CameraActor,
    TriggerVolume,
    CutsceneActor,
    PlayerStart,
    HorrorSurvivor,
    ZombieEnemy,
    Cube,
    Sphere,
    Stairs,
    DirectionalLight,
    PointLight,
    SpotLight,
    RectLight,
    SkyLight,
    NiagaraEmitter,
    AmbientSound,
    EmptyActor,
    PalermoGeoJson,
}

impl PlaceActorKind {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::CameraActor => "Camera Actor",
            Self::TriggerVolume => "Trigger Volume",
            Self::CutsceneActor => "Cutscene Actor (Sequencer)",
            Self::PlayerStart => "Player Start",
            Self::HorrorSurvivor => "BP_HorrorSurvivor",
            Self::ZombieEnemy => "BP_ZombieEnemy",
            Self::Cube => "Static Mesh (Cube)",
            Self::Sphere => "Sphere",
            Self::Stairs => "Blockout Stairs",
            Self::DirectionalLight => "Directional Light",
            Self::PointLight => "Point Light",
            Self::SpotLight => "Spot Light",
            Self::RectLight => "Rect Light",
            Self::SkyLight => "Sky Light",
            Self::NiagaraEmitter => "Niagara Emitter",
            Self::AmbientSound => "Ambient Sound",
            Self::EmptyActor => "Empty Actor",
            Self::PalermoGeoJson => "Palermo GeoJSON",
        }
    }

    pub(crate) fn icon_and_color(self) -> (ue5_panels::ActorIconKind, egui::Color32) {
        use egui::Color32;
        use ue5_panels::ActorIconKind;
        match self {
            Self::CameraActor => (ActorIconKind::Camera, Color32::from_rgb(76, 174, 248)),
            Self::TriggerVolume => (ActorIconKind::Volume, Color32::from_rgb(168, 120, 246)),
            Self::CutsceneActor => (ActorIconKind::Camera, Color32::from_rgb(245, 168, 48)),
            Self::PlayerStart => (ActorIconKind::PlayerStart, theme::UE5_PLAY_GREEN),
            Self::HorrorSurvivor => (ActorIconKind::Character, Color32::from_rgb(56, 168, 250)),
            Self::ZombieEnemy => (ActorIconKind::Enemy, theme::UE5_BRAND_RED),
            Self::Cube => (ActorIconKind::Cube, Color32::from_rgb(205, 210, 220)),
            Self::Sphere => (ActorIconKind::Sphere, theme::UE5_ASSET_MESH),
            Self::Stairs => (ActorIconKind::Stairs, Color32::from_rgb(170, 178, 192)),
            Self::DirectionalLight => (
                ActorIconKind::DirectionalLight,
                Color32::from_rgb(245, 205, 72),
            ),
            Self::PointLight => (ActorIconKind::PointLight, Color32::from_rgb(248, 192, 68)),
            Self::SpotLight => (ActorIconKind::SpotLight, Color32::from_rgb(245, 175, 80)),
            Self::RectLight => (ActorIconKind::RectLight, Color32::from_rgb(138, 198, 245)),
            Self::SkyLight => (ActorIconKind::SkyLight, Color32::from_rgb(96, 178, 246)),
            Self::NiagaraEmitter => (ActorIconKind::Niagara, theme::UE5_ASSET_VFX),
            Self::AmbientSound => (ActorIconKind::Audio, Color32::from_rgb(176, 120, 245)),
            Self::EmptyActor => (ActorIconKind::EmptyActor, Color32::from_rgb(118, 174, 232)),
            Self::PalermoGeoJson => (ActorIconKind::GeoCity, theme::UE5_ASSET_PROP),
        }
    }

    pub(crate) fn spawn_y_offset(self) -> f32 {
        match self {
            Self::CameraActor
            | Self::PointLight
            | Self::SpotLight
            | Self::RectLight
            | Self::AmbientSound => 1.8,
            Self::DirectionalLight | Self::SkyLight => 5.5,
            Self::TriggerVolume | Self::CutsceneActor | Self::NiagaraEmitter | Self::EmptyActor => {
                1.0
            }
            Self::Cube | Self::Sphere => 0.5,
            Self::PlayerStart
            | Self::HorrorSurvivor
            | Self::ZombieEnemy
            | Self::Stairs
            | Self::PalermoGeoJson => 0.0,
        }
    }
}

#[derive(Debug, Clone)]
enum DraggedAsset {
    Blueprint(String),
    Mesh(String),
    Material(String),
    Prefab(String),
    Particle(String),
    PlaceActor(PlaceActorKind),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum DetachablePanel {
    PlaceActors,
    Details,
    Outliner,
    BlueprintEditor,
    UiDesigner,
    MaterialEditor,
}

impl DetachablePanel {
    fn title(self) -> &'static str {
        match self {
            Self::PlaceActors => "Place Actors (External Window)",
            Self::Details => "Details Inspector (External Window)",
            Self::Outliner => "World Outliner (External Window)",
            Self::BlueprintEditor => "Blueprint Editor (External Window)",
            Self::UiDesigner => "UMG Widget Blueprint Designer (External Window)",
            Self::MaterialEditor => "Material Editor (External Window)",
        }
    }

    fn default_size(self) -> (f64, f64) {
        match self {
            Self::PlaceActors => (300.0, 560.0),
            Self::Details => (360.0, 620.0),
            Self::Outliner => (320.0, 580.0),
            Self::BlueprintEditor => (960.0, 600.0),
            Self::UiDesigner => (960.0, 600.0),
            Self::MaterialEditor => (920.0, 580.0),
        }
    }
}

pub(crate) struct ExternalPanelWindow {
    panel: DetachablePanel,
    window: Arc<Window>,
    renderer: VulkanRenderer,
    egui_ctx: egui::Context,
    egui_events: Vec<egui::Event>,
    mouse_pos: egui::Pos2,
}

struct PieSceneSnapshot {
    world: engine_core::world::World,
    active_level_path: Option<std::path::PathBuf>,
    level_name: String,
    cam_pos: Vec3,
    cam_target: Vec3,
    cam_fov: f32,
    player_pos: Vec3,
    player_yaw: f32,
    player_cam_yaw: f32,
    player_cam_pitch: f32,
    player_cam_distance: f32,
    #[cfg(feature = "plugin_survival_horror")]
    remake_inventory: plugin_survival_horror::RemakeInventory,
}

pub(crate) struct EditorApp {
    window: Option<Arc<Window>>,
    renderer: Option<VulkanRenderer>,
    egui_ctx: egui::Context,
    egui_events: Vec<egui::Event>,
    mouse_pos: egui::Pos2,
    right_mouse_down: bool,
    middle_mouse_down: bool,
    left_mouse_down: bool,
    pie_lmb_attack_queued: bool,
    pie_rmb_attack_queued: bool,
    active_gizmo_handle: Option<GizmoHandle>,
    prev_mouse_logical: egui::Pos2,
    last_mouse: Option<(f64, f64)>,
    keys_held: HashSet<KeyCode>,
    viewport_rect_logical: egui::Rect,
    viewport_bar_rect: egui::Rect,
    pointer_in_3d_viewport: bool,

    ctx: EngineContext,
    audio_mixer: Arc<LiveAudioMixer>,
    plugins: PluginManager,
    physics: PhysicsWorld,
    interaction_material_a: MaterialKind,
    interaction_material_b: MaterialKind,
    fracture_queue: Arc<Mutex<Vec<ImpactReport>>>,
    impact_vfx_queue: Arc<Mutex<Vec<ImpactReport>>>,
    game_session: engine_gameplay::session::GameSession,
    niagara: NiagaraSystem,
    camera: Camera,
    sequencer: CutsceneTimeline,
    dialogue: DialogueRunner,
    quests: QuestManager,
    re_fixed_camera_mode: bool,
    horror_weapon_enabled: bool,
    horror_pistol_equipped: bool,
    horror_ammo: u32,
    #[cfg(feature = "plugin_survival_horror")]
    remake_inventory: plugin_survival_horror::RemakeInventory,
    horror_main_menu: crate::app::horror_main_menu::HorrorMainMenuState,
    horror_intro_cutscene: crate::app::horror_intro_cutscene::HorrorIntroCutsceneState,
    /// UE5-style On-Screen Debug Log messages pushed by Blueprint `Print String` (`PrintLog`) nodes during PIE.
    pub(crate) screen_debug_logs: Arc<parking_lot::Mutex<Vec<(String, [u8; 3], f32)>>>,
    /// Queued `CutsceneActor` names triggered by Level Blueprint `PlayCutscene` nodes during PIE.
    pub(crate) pending_cutscene_triggers: Arc<parking_lot::Mutex<Vec<String>>>,
    /// Queued UE5 UMG Blueprint commands (`AddToViewport`, `RemoveFromParent`, `SetShowMouseCursor`).
    pub(crate) pending_ui_bp_commands: Arc<parking_lot::Mutex<Vec<(String, String, bool)>>>,
    scene_cam_director: SceneCameraDirectorState,
    player_hp: f32,
    cached_obstacles: Vec<engine_gameplay::collision::ObstacleBox>,
    cached_obstacles_entity_count: usize,
    shoot_anim_timer: f32,
    defensive_stab_timer: f32,
    defensive_stab_target: Option<usize>,
    defensive_stab_impact_done: bool,
    muzzle_flash_timer: f32,
    horror_aim_pitch: f32,
    quick_turn_remaining: f32,
    pistol_muzzle_pos: Option<Vec3>,
    pistol_muzzle_dir: Option<Vec3>,
    zombie_enemies: Vec<app::zombie_enemy::ZombieEnemyRig>,
    zombie_pos_scratch: Vec<(EntityId, Vec3)>,
    zombie_allies_scratch: Vec<Vec3>,
    combat_coordinator: engine_gameplay::enemy_ai::CombatCoordinator,
    // Live Skeletal Animation character rig (Remy from Remy.glb with Idle & Walking, or fallback Mannequin)
    instrument_grip: Option<engine_animation::instrument_grip::InstrumentGrip>,
    player_limiters: std::collections::HashMap<String, engine_animation::player_skin::StrainLimiter>,
    player_rig_parts: Vec<(String, engine_core::mesh::MeshData, String)>,
    player_rig_scale: f32,
    mannequin_skel: Skeleton,
    mannequin_upper_body_mask: Vec<f32>,
    mannequin_full_body_mask: Vec<f32>,
    mannequin_bone_roles: Vec<crate::app::pie_loop::BoneRole>,
    mannequin_clips: std::collections::HashMap<String, AnimationClip>,
    mannequin_sm: AnimStateMachine,
    use_blendspace: bool,
    upper_body_layer: Option<String>,
    upper_body_weight: f32,
    mannequin_speed: f32,
    // MARCO-A02-RECOVERY: Runtime-parity locomotion state for Editor PIE (A01/A02/A02-BIS)
    pie_prev_player_pose: Option<Vec<engine_animation::BoneTransform>>,
    pie_prev_player_yaw: f32,
    pie_stride_speeds: std::collections::HashMap<String, f32>,
    pie_smoothed_foot_ik_weight: f32,
    pie_landing_elapsed_s: f32,
    pie_attack_segments_s: std::collections::BTreeMap<String, [f32; 2]>,
    // Play-In-Editor (PIE) Player Controller + NavMesh NPC + Chunk Streamer
    pie_active: bool,
    pie_mouse_captured: bool,
    pie_snapshot: Option<PieSceneSnapshot>,
    player_ctrl: PlayerController,
    nav_grid: NavGrid,
    tiled_nav_mesh: TiledNavMesh,
    tiled_nav_selected: Option<NavTileCoord>,
    tiled_nav_message: String,
    npc_agent: NavAgent,
    chunk_streamer: ChunkStreamer,
    show_navmesh_window: bool,
    show_tiled_navmesh_window: bool,
    show_enhanced_input_debugger: bool,
    blueprints: Arc<parking_lot::RwLock<BlueprintLibrary>>,
    active_blueprint_name: String,
    bp_state: blueprint_editor::BlueprintEditorState,
    ui_widgets: std::collections::BTreeMap<String, UiTree>,
    widget_graphs: std::collections::BTreeMap<String, BlueprintGraph>,
    active_widget_name: String,
    ui_designer_state: ui_designer::UiDesignerState,
    pub(crate) urban_world_editor: urban_world_editor::UrbanWorldEditorState,
    pub(crate) vehicle_editor: vehicle_editor::VehicleEditorState,
    pub(crate) combat_editor: combat_editor::CombatEditorState,
    pub(crate) dialogue_editor_state: dialogue_editor::DialogueEditorState,
    pub(crate) npc_targeting_state: npc_targeting_editor::NpcTargetingEditorState,
    pub(crate) quest_editor_state: quest_editor::QuestEditorState,
    pub(crate) dragon_graphics_studio: dragon_graphics_studio::DragonGraphicsStudioState,
    widget_bp_state: blueprint_editor::BlueprintEditorState,
    class_picker: class_picker::ClassPickerState,
    mat_editor_state: material_editor::MaterialEditorState,
    project_browser: project_browser::ProjectBrowserState,
    export_dialog: export_dialog::ExportDialogState,
    #[cfg(feature = "plugin_prerendered_bg")]
    pub(crate) prerendered_bg: plugin_prerendered_bg::PreRenderedBgPlugin,
    current_project: ProjectManifest,
    active_level_path: Option<std::path::PathBuf>,
    project_name: String,
    content_folders: Vec<String>,
    new_folder_name: String,
    show_new_folder_input: bool,
    renaming_folder: Option<(String, String)>,
    cb_list_view: bool,
    status_toast: Option<(String, Instant)>,
    dragged_asset: Option<DraggedAsset>,
    // Real Native Windows OS Pop-Out Windows (can leave the main Editor & go to any monitor!)
    external_windows: std::collections::HashMap<WindowId, ExternalPanelWindow>,
    pending_popouts: Vec<DetachablePanel>,
    pending_redocks: Vec<WindowId>,
    terrain: Terrain,
    ai_coord: Arc<MultiAgentCoordinator>,

    editor_mode: EditorMode,
    gizmo_tool: GizmoTool,
    gizmo_space: gizmo::GizmoSpace,
    grid_snap: f32,
    rot_snap_deg: f32,
    scale_snap: f32,
    camera_fly_speed: f32,
    uniform_scale_lock: bool,
    selected_entity: Option<EntityId>,
    place_search: String,
    outliner_search: String,
    details_search: String,
    content_search: String,
    selected_folder: String,
    selected_asset_name: Option<String>,
    cmd_input: String,
    bottom_tab: BottomTab,
    show_bottom_drawer: bool,
    // Modular Panel Visibility & Detachable / Floating Window states (UE5 modern docking)
    show_place_actors: bool,
    show_details: bool,
    show_outliner: bool,
    show_blueprint_window: bool,
    place_actors_floating: bool,
    details_floating: bool,
    outliner_floating: bool,
    content_floating: bool,
    pub(crate) dock_layout: docking::DockLayoutState,
    show_sequencer_window: bool,
    show_quests_window: bool,
    show_ui_designer_window: bool,
    show_dialogue_window: bool,
    show_anim_window: bool,
    show_persistence_window: bool,
    show_physics_window: bool,
    show_material_editor: bool,
    show_metasound_window: bool,
    show_plugins_window: bool,
    show_dragonvault_window: bool,
    dragonvault_state: app::panels::dragonvault_panel::DragonVaultPanelState,
    show_bt_window: bool,
    show_engine_settings_window: bool,
    pub(crate) project_dirty: bool,
    pub(crate) saved_fingerprint: u64,
    pub(crate) show_exit_save_dialog: bool,
    pub(crate) confirmed_exit: bool,
    open_tabs: Vec<app::editor_tabs::EditorTab>,
    active_tab: app::editor_tabs::EditorTab,
    active_niagara_system: String,
    niagara_ui: app::panels::niagara::NiagaraEditorState,
    abp: engine_animation::abp::AnimationBlueprint,
    abp_locomotion_data: engine_animation::abp::LocomotionData,
    hero_loco: engine_animation::horror_locomotion::HorrorLocomotionController,
    sm_editor: app::panels::static_mesh_editor::StaticMeshEditorState,
    atmosphere_director: engine_render::nextgen_pipeline::AtmosphereAndLightingDirector,
    preview_biome_fog: bool,
    engine_settings: engine_core::settings::EngineSettings,
    settings_tab: app::panels::engine_settings_window::SettingsCategory,
    bt_editor: behavior_tree_editor::BehaviorTreeEditorState,
    ai_hub_state: app::panels::ai_agents_hub::AiAgentsHubState,
    metasound_state: metasound::MetaSoundEditorState,
    audio_samples: std::collections::HashMap<String, Vec<f32>>,
    bevel_amount: f32,
    lod_report: String,
    playing: bool,
    show_hud_overlay: bool,
    show_gizmo: bool,
    mobility_idx: usize,
    sun_angle: f32,
    brush_kind: TerrainBrush,
    brush_radius: f32,
    brush_strength: f32,
    landscape_state: landscape_tools::LandscapeToolState,
    import_dialog: import_dialog::ImportDialogState,
    pub(crate) action_rpg: action_rpg_pie::ActionRpgPieState,
    pub(crate) m50_session: Option<engine_gameplay::m50_unified_session::UnifiedGameplaySession>,
    pub(crate) m50_ui_backend: engine_ui::egui_backend::DragonUiEguiBackend,
    pub(crate) creation_wizards: creation_wizards::CreationWizardHubState,
    pub(crate) m50_hot_reload: creation_wizards::PieHotReloadWatcher,
    pub(crate) pie_single_step_pending: bool,
    pub(crate) pie_time_scale: f32,
    pub(crate) character_debug: character_debug::CharacterDebugState,
    pub(crate) pro_editor: pro_editor_tools::ProEditorToolsState,
    pub(crate) unified_graph: unified_graph::UnifiedGraphStudioState,
    pub(crate) profiler_panel: profiler_panel::ProfilerPanelState,
    pub(crate) city_stream_worker: Option<engine_world::urban_stream_worker::UrbanStreamWorker>,
    pub(crate) city_streamer: engine_world::urban_tile_importer::CityStreamingManager,
    pub(crate) m66_world: Option<engine_world::world_doc_m66::EditableWorldDocument>,
    pub(crate) universal_undo: app::universal_undo::UniversalUndoManager,
    app_start: Instant,
    last_frame: Instant,
    window_focused: bool,
}

impl EditorApp {
    fn new(args: &[String], start_live_bridge: bool) -> Self {
        let ctx = EngineContext::new();
        ctx.logger.info(
            "Engine",
            "Initializing AI-Native Rust + Vulkan 1.3 Engine (UE5 Interface)",
        );

        let audio_mixer = LiveAudioMixer::start();
        let fracture_queue = Arc::new(Mutex::new(Vec::new()));
        let fracture_queue_hook = Arc::clone(&fracture_queue);
        ctx.hooks.add_action(
            "physics.fracture",
            20,
            "runtime_fracture_queue",
            move |_, payload| {
                if let Ok(report) = serde_json::from_value::<ImpactReport>(payload.clone()) {
                    if let Ok(mut queue) = fracture_queue_hook.lock() {
                        queue.push(report);
                    }
                }
            },
        );
        let impact_vfx_queue = Arc::new(Mutex::new(Vec::new()));
        let impact_vfx_queue_hook = Arc::clone(&impact_vfx_queue);
        ctx.hooks.add_action(
            "physics.impact_report",
            20,
            "niagara_physics_impact",
            move |_, payload| {
                if let Ok(report) = serde_json::from_value::<ImpactReport>(payload.clone()) {
                    if let Ok(mut queue) = impact_vfx_queue_hook.lock() {
                        if queue.len() < 128 {
                            queue.push(report);
                        }
                    }
                }
            },
        );
        let mixer_hook = Arc::clone(&audio_mixer);
        ctx.hooks.add_action(
            core_hooks::PHYSICS_IMPACT,
            10,
            "metasound_impact",
            move |_, payload| {
                let surface_a = payload.get("surface_a").and_then(|value| value.as_str());
                let surface_b = payload.get("surface_b").and_then(|value| value.as_str());
                let mass_a = payload
                    .get("mass_a_kg")
                    .and_then(|value| value.as_f64())
                    .unwrap_or(0.0);
                let mass_b = payload
                    .get("mass_b_kg")
                    .and_then(|value| value.as_f64())
                    .unwrap_or(0.0);
                let dynamic_surface = if mass_a > mass_b {
                    surface_a
                } else {
                    surface_b
                };
                let surface_name = dynamic_surface
                    .or(surface_a)
                    .or(surface_b)
                    .unwrap_or("Wood");
                let surface = PhysicalSurfaceType::from_name(surface_name)
                    .unwrap_or(PhysicalSurfaceType::Custom);
                let speed = payload
                    .get("relative_speed_m_s")
                    .and_then(|value| value.as_f64())
                    .unwrap_or(0.0) as f32;
                mixer_hook.play_surface_impact_scaled(surface, speed / 18.0);
            },
        );
        let mixer_bp = Arc::clone(&audio_mixer);
        ctx.hooks.add_action(
            "blueprint.play_sound",
            10,
            "metasound_blueprint",
            move |_, payload| {
                let st = payload
                    .get("surface")
                    .and_then(|value| value.as_str())
                    .and_then(PhysicalSurfaceType::from_name)
                    .unwrap_or(PhysicalSurfaceType::Wood);
                mixer_bp.play_surface_impact(st);
            },
        );
        let mixer_3d = Arc::clone(&audio_mixer);
        ctx.hooks.add_action(
            "audio.play_3d",
            10,
            "spatial_blueprint",
            move |_, payload| {
                let preset_name = payload
                    .get("sound")
                    .and_then(|v| v.as_str())
                    .unwrap_or("MS_Impact_Metal");
                let patch = engine_audio::MetaSoundPatch::preset_by_name(preset_name)
                    .unwrap_or_else(|| {
                        engine_audio::MetaSoundPatch::preset_surface_impact(
                            PhysicalSurfaceType::Metal,
                        )
                    });
                let pos = Vec3::new(
                    payload.get("x").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32,
                    payload.get("y").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32,
                    payload.get("z").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32,
                );
                let spatial = engine_audio::SpatialAudioEngine::default();
                let params = engine_audio::SpatialParams {
                    position: pos,
                    max_distance: payload
                        .get("max_distance")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(35.0) as f32,
                    ..Default::default()
                };
                let _ = mixer_3d.play_patch_spatial(
                    &patch,
                    &std::collections::HashMap::new(),
                    &spatial,
                    &params,
                );
            },
        );
        let ctx_portal = ctx.clone();
        ctx.hooks.add_action(
            "audio.set_portal",
            10,
            "portal_blueprint",
            move |_, payload| {
                let portal_name = payload
                    .get("portal")
                    .and_then(|v| v.as_str())
                    .unwrap_or("MainDoor")
                    .to_string();
                let openness = payload
                    .get("openness")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(1.0) as f32;
                ctx_portal.audio_commands.push(
                    engine_core::audio_types::AudioCommand::SetPortalOpenness {
                        portal_name,
                        openness,
                    },
                );
            },
        );

        #[allow(unused_mut)]
        let mut plugins = PluginManager::new();
        #[cfg(feature = "plugin_prerendered_bg")]
        {
            let _ = plugins.register(Box::new(PreRenderedBgPlugin::new()), &ctx);
            ctx.editor_extensions
                .write()
                .register(engine_core::plugin_sdk::RegisteredExtension {
                    plugin_id: "plugin_prerendered_bg".into(),
                    extension_id: "prerendered_bg.inspector".into(),
                    kind: engine_core::plugin_sdk::EditorExtensionKind::Inspector,
                    title: "Pre-Rendered Background Inspector".into(),
                    menu_path: Some("Window/Pre-Rendered Background".into()),
                    icon: Some("CAM".into()),
                });
        }
        #[cfg(feature = "plugin_survival_horror")]
        {
            let _ = plugins.register(Box::new(SurvivalHorrorPlugin::default()), &ctx);
            ctx.editor_extensions
                .write()
                .register(engine_core::plugin_sdk::RegisteredExtension {
                    plugin_id: "plugin_survival_horror".into(),
                    extension_id: "survival_horror.inventory_overlay".into(),
                    kind: engine_core::plugin_sdk::EditorExtensionKind::Panel,
                    title: "Survival Horror Inventory & Menu".into(),
                    menu_path: Some("Window/Survival Horror".into()),
                    icon: Some("SH".into()),
                });
        }

        let mut physics = PhysicsWorld::default();
        let mut terrain = Terrain::new("Minimal_Floor", 36, 36, 0.8);
        terrain.apply_brush(TerrainBrush::Raise, -7.5, -6.5, 5.5, 1.8);
        terrain.apply_brush(TerrainBrush::Smooth, -7.5, -6.5, 6.0, 0.5);
        ctx.insert_mutable_mesh("terrain", terrain.to_mesh());
        ctx.insert_mesh("stairs", blockout_stairs(2.4, 1.8, 3.6, 7));

        let initial_sel;
        {
            let mut w = ctx.world.write();
            w.level_name = "Minimal_Default".into();
            let floor = w.spawn(
                Entity::new("Floor_Terrain")
                    .with_transform(Transform::from_xyz(0.0, 0.0, 0.0))
                    .with_mesh("terrain", "default")
                    .with_tag("Landscape"),
            );
            physics.add_body(
                floor,
                Vec3::new(0.0, -0.5, 0.0),
                Quat::IDENTITY,
                &RigidBodyDesc {
                    kind: BodyKind::Static,
                    shape: ColliderShapeDesc::Box {
                        half_extents: [30.0, 0.5, 30.0],
                    },
                    ..Default::default()
                },
            );

            w.spawn(
                Entity::new("SM_Chrome_Orb")
                    .with_transform(Transform {
                        position: Vec3::new(-2.2, 1.2, 0.0),
                        rotation: Quat::IDENTITY,
                        scale: Vec3::splat(1.6),
                    })
                    .with_mesh("sphere", "metal")
                    .with_tag("StaticMesh"),
            );

            let crate_id = w.spawn(
                Entity::new("BP_Physics_Crate")
                    .with_transform(Transform::from_xyz(0.0, 3.4, 0.0))
                    .with_mesh("cube", "wood")
                    .with_tag("StaticMesh"),
            );
            physics.add_body(
                crate_id,
                Vec3::new(0.0, 3.4, 0.0),
                Quat::IDENTITY,
                &RigidBodyDesc::default(),
            );
            initial_sel = Some(crate_id);

            w.spawn(
                Entity::new("BP_Spinning_Obelisk")
                    .with_transform(Transform {
                        position: Vec3::new(2.8, 1.4, -0.6),
                        rotation: Quat::IDENTITY,
                        scale: Vec3::new(1.1, 2.2, 1.1),
                    })
                    .with_mesh("cube", "rock")
                    .with_tag("Blueprint"),
            );

            w.spawn(
                Entity::new("Blockout_Stairs_01")
                    .with_transform(Transform::from_xyz(0.0, 0.0, -4.8))
                    .with_mesh("stairs", "iron")
                    .with_tag("StaticMesh"),
            );
        }

        let mut niagara = NiagaraSystem::new();
        niagara.add_emitter(ParticleEmitterConfig {
            name: "NS_BrazierFire".into(),
            position: Vec3::new(-2.2, 2.2, 0.0),
            ..Default::default()
        });

        let mut blueprint = BlueprintGraph::new("BP_MinimalDefault");
        let n_begin = blueprint.add_node(
            "Event BeginPlay",
            [18.0, 14.0],
            BlueprintNodeKind::EventBeginPlay,
        );
        let n_log = blueprint.add_node(
            "Print Log (Level Ready)",
            [250.0, 14.0],
            BlueprintNodeKind::PrintLog {
                message: "UE5 Blueprint BeginPlay executed!".into(),
            },
        );
        blueprint.connect(n_begin, "exec_out", n_log, "exec_in");
        let n_tick = blueprint.add_node("Event Tick", [18.0, 82.0], BlueprintNodeKind::EventTick);
        let n_rot = blueprint.add_node(
            "Rotate Yaw (BP_Spinning_Obelisk)",
            [250.0, 82.0],
            BlueprintNodeKind::RotateEntityYaw {
                entity_name: "BP_Spinning_Obelisk".into(),
                degrees_per_sec: 35.0,
            },
        );
        blueprint.connect(n_tick, "exec_out", n_rot, "exec_in");
        blueprint.add_variable(engine_scripting::BlueprintVariable::new(
            "RotationSpeed",
            engine_scripting::PinType::Float,
        ));
        blueprint.add_variable(engine_scripting::BlueprintVariable::new(
            "bIsActive",
            engine_scripting::PinType::Bool,
        ));
        blueprint.add_function("PulseObelisk");
        blueprint.add_macro("LogAndShake");
        blueprint.add_dispatcher("OnLevelStarted");
        blueprint.add_comment(
            "Level Startup & Tick Loop",
            [4.0, -14.0],
            [450.0, 175.0],
            [38, 92, 165],
        );
        blueprint.compile();

        let blueprints = BlueprintLibrary::new();
        BlueprintLibrary::install_communication_hooks(blueprints.clone(), &ctx);
        let screen_debug_logs: Arc<parking_lot::Mutex<Vec<(String, [u8; 3], f32)>>> =
            Arc::new(parking_lot::Mutex::new(Vec::new()));
        let screen_logs_hook = Arc::clone(&screen_debug_logs);
        ctx.hooks.add_action(
            "blueprint.print_screen",
            10,
            "ue5_print_screen",
            move |_, payload| {
                let bp = payload
                    .get("blueprint")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Blueprint");
                let text = payload.get("text").and_then(|v| v.as_str()).unwrap_or("");
                let dur = payload
                    .get("duration")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(3.5) as f32;
                let col = payload
                    .get("color")
                    .and_then(|v| v.as_array())
                    .map(|a| {
                        [
                            a.first().and_then(|x| x.as_u64()).unwrap_or(0) as u8,
                            a.get(1).and_then(|x| x.as_u64()).unwrap_or(186) as u8,
                            a.get(2).and_then(|x| x.as_u64()).unwrap_or(255) as u8,
                        ]
                    })
                    .unwrap_or([0, 186, 255]);
                let mut logs = screen_logs_hook.lock();
                logs.insert(0, (format!("{}: {}", bp, text), col, dur.clamp(0.5, 30.0)));
                if logs.len() > 24 {
                    logs.truncate(24);
                }
            },
        );
        let pending_cutscene_triggers: Arc<parking_lot::Mutex<Vec<String>>> =
            Arc::new(parking_lot::Mutex::new(Vec::new()));
        let cs_hook_q = Arc::clone(&pending_cutscene_triggers);
        ctx.hooks.add_action(
            "cutscene.play",
            10,
            "ue5_level_bp_cutscene",
            move |_, payload| {
                let actor = payload
                    .get("cutscene_actor")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string();
                if !actor.is_empty() {
                    cs_hook_q.lock().push(actor);
                }
            },
        );
        let pending_ui_bp_commands: Arc<parking_lot::Mutex<Vec<(String, String, bool)>>> =
            Arc::new(parking_lot::Mutex::new(Vec::new()));
        let ui_add_q = Arc::clone(&pending_ui_bp_commands);
        ctx.hooks
            .add_action("ui.add_to_viewport", 10, "ue5_umg_bp", move |_, payload| {
                let wc = payload
                    .get("widget_class")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                if !wc.is_empty() {
                    ui_add_q.lock().push(("add".into(), wc, true));
                }
            });
        let ui_rem_q = Arc::clone(&pending_ui_bp_commands);
        ctx.hooks.add_action(
            "ui.remove_from_parent",
            10,
            "ue5_umg_bp",
            move |_, payload| {
                let wc = payload
                    .get("widget_class")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                if !wc.is_empty() {
                    ui_rem_q.lock().push(("remove".into(), wc, false));
                }
            },
        );
        let ui_cur_q = Arc::clone(&pending_ui_bp_commands);
        ctx.hooks.add_action(
            "ui.set_show_mouse_cursor",
            10,
            "ue5_umg_bp",
            move |_, payload| {
                let show = payload
                    .get("show")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(true);
                ui_cur_q.lock().push(("cursor".into(), String::new(), show));
            },
        );
        blueprints.write().insert(blueprint);

        // Preload a second Blueprint demonstrating WordPress-style Hook -> CameraShake + MetaSound!
        let mut bp_impact = BlueprintGraph::new("BP_ImpactFX");
        let h_node = bp_impact.add_node(
            "On physics.impact",
            [18.0, 24.0],
            BlueprintNodeKind::EventOnHook {
                hook_name: "physics.impact".into(),
            },
        );
        let shake = bp_impact.add_node(
            "Camera Shake (0.15)",
            [255.0, 24.0],
            BlueprintNodeKind::CameraShake { intensity: 0.15 },
        );
        bp_impact.connect(h_node, "exec_out", shake, "exec_in");
        blueprints.write().insert(bp_impact);

        // Auto-bridge WordPress `physics.impact` hook to every Blueprint listening on `EventOnHook`!
        let bp_for_hook = Arc::clone(&blueprints);
        let ctx_for_hook = ctx.clone();
        ctx.hooks.add_action(
            core_hooks::PHYSICS_IMPACT,
            20,
            "bp_hook_bridge",
            move |_, _| {
                bp_for_hook
                    .write()
                    .dispatch_hook(core_hooks::PHYSICS_IMPACT, &ctx_for_hook);
            },
        );
        let bp_for_vehicle_impact = Arc::clone(&blueprints);
        let ctx_for_vehicle_impact = ctx.clone();
        ctx.hooks.add_action(
            "gameplay.vehicle_character_impact",
            20,
            "bp_vehicle_character_impact_bridge",
            move |_, _| {
                bp_for_vehicle_impact
                    .write()
                    .dispatch_hook("gameplay.vehicle_character_impact", &ctx_for_vehicle_impact);
            },
        );
        for hook_name in ["physics.impact_report", "physics.fracture"] {
            let blueprints_for_impact = Arc::clone(&blueprints);
            let context_for_impact = ctx.clone();
            ctx.hooks.add_action(
                hook_name,
                20,
                format!("bp_{}_bridge", hook_name.replace('.', "_")),
                move |_, _| {
                    blueprints_for_impact
                        .write()
                        .dispatch_hook(hook_name, &context_for_impact);
                },
            );
        }

        let mut ui_widgets = std::collections::BTreeMap::new();
        let mut widget_graphs = std::collections::BTreeMap::new();
        let mut main_hud = UiTree::new();
        main_hud.create_default_hud();
        ui_widgets.insert("WBP_MainHUD".into(), main_hud);
        widget_graphs.insert(
            "WBP_MainHUD".into(),
            Self::make_default_widget_graph("WBP_MainHUD"),
        );

        let mut inv_widget = UiTree::new();
        inv_widget.create_inventory_modal();
        ui_widgets.insert("WBP_Inventory".into(), inv_widget);
        let mut inv_graph = Self::make_default_widget_graph("WBP_Inventory");
        let ev_use = inv_graph.add_node(
            "OnClicked (Btn_UseItem)",
            [24.0, 140.0],
            BlueprintNodeKind::EventOnHook {
                hook_name: "ui.inventory_use".into(),
            },
        );
        let snd = inv_graph.add_node(
            "Play MetaSound (glass)",
            [260.0, 140.0],
            BlueprintNodeKind::PlaySoundSurface {
                surface: "glass".into(),
            },
        );
        inv_graph.connect(ev_use, "exec_out", snd, "exec_in");
        inv_graph.compile();
        widget_graphs.insert("WBP_Inventory".into(), inv_graph);

        let ai_coord = Arc::new(MultiAgentCoordinator::new());
        let mcp = Arc::new(McpServer::with_blueprints(
            ctx.clone(),
            Arc::clone(&ai_coord),
            Arc::clone(&blueprints),
        ));
        if start_live_bridge {
            let mcp_port: u16 = std::env::var("RDE_MCP_PORT")
                .ok()
                .and_then(|s| s.parse().ok())
                .unwrap_or(7777);
            let bind_addr = format!("127.0.0.1:{mcp_port}");
            if let Err(e) = mcp.spawn_live_tcp_bridge(&bind_addr) {
                ctx.logger
                    .warn("AI-MCP", format!("Could not bind {bind_addr}: {e}"));
            }
        }

        // Bridge `blueprint.camera_shake` & `blueprint.quest_event` hooks into the live Editor!
        let coord_shake = Arc::clone(&ai_coord);
        ctx.hooks.add_action(
            "blueprint.camera_shake",
            10,
            "editor_cam_shake",
            move |_, payload| {
                let intensity = payload
                    .get("intensity")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.2);
                coord_shake.pending_editor_actions.write().push_back(json!({
                    "action": "camera_shake", "intensity": intensity
                }));
            },
        );
        let coord_quest = Arc::clone(&ai_coord);
        ctx.hooks.add_action(
            "blueprint.quest_event",
            10,
            "editor_quest_event",
            move |_, payload| {
                let mut p = payload.clone();
                p["action"] = json!("quest_event");
                coord_quest.pending_editor_actions.write().push_back(p);
            },
        );
        let coord_m50 = Arc::clone(&ai_coord);
        ctx.hooks.add_action(
            "m50.studio_control",
            10,
            "editor_m50_studio_control",
            move |_, payload| {
                let mut p = payload.clone();
                p["action"] = json!("m50_studio_control");
                coord_m50.pending_editor_actions.write().push_back(p);
            },
        );
        for (hook_name, act_name) in [
            ("blueprint.physics_impulse", "bp_physics_impulse"),
            ("blueprint.play_animation", "bp_play_animation"),
            ("blueprint.ai_move_to", "bp_ai_move_to"),
            ("blueprint.ui_set_text", "bp_ui_set_text"),
            ("vfx.register_generated", "vfx_register_generated"),
            ("vfx.open_lab", "vfx_open_lab"),
            ("locomotion.control", "locomotion_control"),
        ]
        .into_iter()
        .chain(engine_render::niagara::commands::HOOK_ACTIONS)
        {
            let coord_h = Arc::clone(&ai_coord);
            ctx.hooks
                .add_action(hook_name, 10, act_name, move |_, payload| {
                    let mut p = payload.clone();
                    p["action"] = json!(act_name);
                    coord_h.pending_editor_actions.write().push_back(p);
                });
        }

        let mut sequencer = CutsceneTimeline::new("Intro_CameraFlythrough", 6.0);
        sequencer.looping = true;
        sequencer.camera_track = vec![
            CameraKeyframe {
                time: 0.0,
                position: Vec3::new(7.5, 4.5, 8.5),
                target: Vec3::new(0.0, 1.2, 0.0),
                fov_degrees: 60.0,
            },
            CameraKeyframe {
                time: 3.0,
                position: Vec3::new(-6.5, 3.2, 7.0),
                target: Vec3::new(0.0, 1.4, -1.0),
                fov_degrees: 50.0,
            },
            CameraKeyframe {
                time: 6.0,
                position: Vec3::new(7.5, 4.5, 8.5),
                target: Vec3::new(0.0, 1.2, 0.0),
                fov_degrees: 60.0,
            },
        ];

        let mut quests = QuestManager::default();
        quests.register(Quest {
            id: "q_palermo_explore".into(),
            title: "Esplora la Scena di Palermo".into(),
            summary: "Importa un edificio GeoJSON e testa la fisica/audio.".into(),
            status: QuestStatus::Active,
            objectives: vec![
                QuestObjective {
                    id: "obj_geo".into(),
                    description: "Importa edifici GeoJSON".into(),
                    trigger_event: "geojson_imported".into(),
                    target_count: 1,
                    current_count: 0,
                    optional: false,
                },
                QuestObjective {
                    id: "obj_move".into(),
                    description: "Sposta un oggetto col Gizmo 3D".into(),
                    trigger_event: "gizmo_moved".into(),
                    target_count: 1,
                    current_count: 0,
                    optional: false,
                },
            ],
            on_complete_hook: Some("quest.palermo_done".into()),
            rewards: json!({ "xp": 250 }),
        });

        let mut dialogue = DialogueRunner::default();
        let mut d_nodes = std::collections::HashMap::new();
        d_nodes.insert(
            "start".into(),
            DialogueNode {
                id: "start".into(),
                speaker: "Architetto AI".into(),
                text: "Benvenuto in RedDragonEngine! Puoi generare un isolato di Palermo o personalizzare le impostazioni video.".into(),
                emotion: "friendly".into(),
                voice_clip: None,
                choices: vec![
                    DialogueChoice {
                        label: "Genera edifici GeoJSON di Palermo".into(),
                        next_node: Some("done".into()),
                        required_flag: None,
                        on_select_hook: Some("dialogue.spawn_palermo".into()),
                        hook_payload: json!({}),
                    },
                    DialogueChoice {
                        label: "Testa il suono MetaSound (Vetro)".into(),
                        next_node: Some("done".into()),
                        required_flag: None,
                        on_select_hook: Some("dialogue.play_glass".into()),
                        hook_payload: json!({}),
                    },
                ],
            },
        );
        d_nodes.insert(
            "done".into(),
            DialogueNode {
                id: "done".into(),
                speaker: "Architetto AI".into(),
                text: "Fatto! L'azione è stata eseguita tramite WordPress-style Hook senza dipendenze dirette.".into(),
                emotion: "happy".into(),
                voice_clip: None,
                choices: vec![DialogueChoice {
                    label: "Ricomincia dialogo".into(),
                    next_node: Some("start".into()),
                    required_flag: None,
                    on_select_hook: None,
                    hook_payload: serde_json::Value::Null,
                }],
            },
        );
        dialogue.start(
            DialogueTree {
                id: "intro_palermo".into(),
                start_node: "start".into(),
                nodes: d_nodes,
            },
            &ctx,
        );

        let mixer_dlg = Arc::clone(&audio_mixer);
        ctx.hooks
            .add_action("dialogue.play_glass", 10, "dialogue_audio", move |_, _| {
                mixer_dlg.play_surface_impact(PhysicalSurfaceType::Glass);
            });
        let ctx_dlg = ctx.clone();
        ctx.hooks.add_action(
            "dialogue.spawn_palermo",
            10,
            "dialogue_palermo",
            move |_, _| {
                let _ = import_geojson_city(
                    &sample_palermo_geojson(),
                    GeoOrigin::palermo(),
                    0.35,
                    &ctx_dlg,
                );
            },
        );

        let mixer_anim = Arc::clone(&audio_mixer);
        ctx.hooks
            .add_action("anim.footstep", 10, "metasound_footstep", move |_, _| {
                mixer_anim.play_surface_impact(PhysicalSurfaceType::Dirt);
            });
        let (player_rig_parts, player_rig_scale, mannequin_skel, mannequin_clips, mannequin_sm) =
            Self::load_remy_or_fallback_rig(&ctx);
        let (mannequin_upper_body_mask, mannequin_full_body_mask) =
            Self::build_mannequin_masks(&mannequin_skel);
        let mannequin_bone_roles = Self::build_mannequin_bone_roles(&mannequin_skel);

        Self::spawn_player_character_into_world(
            &ctx,
            &player_rig_parts,
            player_rig_scale,
            Vec3::new(0.0, 0.0, 2.5),
        );
        ctx.world.write().spawn(
            Entity::new("NPC_Guard_01")
                .with_class("Character")
                .with_transform(Transform {
                    position: Vec3::new(4.0, 0.9, 3.0),
                    rotation: Quat::IDENTITY,
                    scale: Vec3::new(0.6, 1.8, 0.5),
                })
                .with_mesh("cube", "metal")
                .with_tag("NPC"),
        );

        let mut nav_grid = NavGrid::new(-16.0, -16.0, 64, 64, 0.5);
        nav_grid.bake_from_world(&ctx.world.read(), 0.45);
        // Small starter region for the tiled inspector. It rasterizes indexed static meshes and
        // tagged obstacle boxes from the same world data used by the editor.
        let mut tiled_nav_mesh = TiledNavMesh::new(TiledNavMeshConfig::default());
        let tiled_region_min = Vec3::new(-16.0, 0.0, -16.0);
        let tiled_region_max = Vec3::new(16.0, 0.0, 16.0);
        {
            let world = ctx.world.read();
            let meshes = ctx.asset_registry.read();
            tiled_nav_mesh.rebuild_region_from_geometry(
                &world,
                &meshes,
                tiled_region_min,
                tiled_region_max,
                0,
                45.0,
            );
        }
        let tiled_nav_selected = tiled_nav_mesh.tiles.keys().next().copied();
        let npc_agent = NavAgent::new("NPC_Guard_01", 2.8);
        let chunk_streamer = ChunkStreamer::new(16.0, 2);

        let egui_ctx = egui::Context::default();
        theme::apply_ue5_theme(&egui_ctx);

        let mut character_debug = character_debug::CharacterDebugState::new(&mannequin_skel);
        let init_mesh_min_y = player_rig_parts
            .iter()
            .map(|(_, mesh, _)| mesh.aabb().min.y)
            .filter(|y| y.is_finite())
            .reduce(f32::min);
        character_debug.rebind_skeleton_with_mesh_bounds(&mannequin_skel, init_mesh_min_y);
        let mut app = Self {
            window: None,
            renderer: None,
            egui_ctx,
            egui_events: Vec::new(),
            mouse_pos: egui::Pos2::ZERO,
            right_mouse_down: false,
            middle_mouse_down: false,
            left_mouse_down: false,
            pie_lmb_attack_queued: false,
            pie_rmb_attack_queued: false,
            active_gizmo_handle: None,
            prev_mouse_logical: egui::Pos2::ZERO,
            last_mouse: None,
            keys_held: HashSet::new(),
            viewport_rect_logical: egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 500.0),
            ),
            viewport_bar_rect: egui::Rect::NOTHING,
            pointer_in_3d_viewport: false,
            ctx: ctx.clone(),
            audio_mixer,
            plugins,
            physics,
            interaction_material_a: MaterialKind::TireRubber,
            interaction_material_b: MaterialKind::AsphaltWet,
            fracture_queue,
            impact_vfx_queue,
            game_session: engine_gameplay::session::GameSession::new(
                engine_gameplay::session::SessionMode::PlayInEditor,
            ),
            niagara,
            camera: Camera::default(),
            sequencer,
            dialogue,
            quests,
            re_fixed_camera_mode: false,
            horror_weapon_enabled: false,
            horror_pistol_equipped: false,
            horror_ammo: 12,
            #[cfg(feature = "plugin_survival_horror")]
            remake_inventory: plugin_survival_horror::RemakeInventory::default_mansion_loadout(),
            horror_main_menu: crate::app::horror_main_menu::HorrorMainMenuState::default(),
            horror_intro_cutscene:
                crate::app::horror_intro_cutscene::HorrorIntroCutsceneState::default(),
            screen_debug_logs,
            pending_cutscene_triggers,
            pending_ui_bp_commands,
            scene_cam_director: SceneCameraDirectorState::default(),
            player_hp: 100.0,
            cached_obstacles: Vec::new(),
            cached_obstacles_entity_count: 0,
            shoot_anim_timer: 0.0,
            defensive_stab_timer: 0.0,
            defensive_stab_target: None,
            defensive_stab_impact_done: false,
            muzzle_flash_timer: 0.0,
            horror_aim_pitch: 0.0,
            quick_turn_remaining: 0.0,
            pistol_muzzle_pos: None,
            pistol_muzzle_dir: None,
            zombie_enemies: Vec::new(),
            zombie_pos_scratch: Vec::with_capacity(16),
            zombie_allies_scratch: Vec::with_capacity(16),
            combat_coordinator: engine_gameplay::enemy_ai::CombatCoordinator::new(2),
            instrument_grip: None,
            player_limiters: Default::default(),
            player_rig_parts,
            player_rig_scale,
            mannequin_skel,
            mannequin_upper_body_mask,
            mannequin_full_body_mask,
            mannequin_bone_roles,
            mannequin_clips,
            mannequin_sm,
            use_blendspace: true,
            upper_body_layer: None,
            upper_body_weight: 0.85,
            mannequin_speed: 0.8,
            pie_prev_player_pose: None,
            pie_prev_player_yaw: 0.0,
            pie_stride_speeds: std::collections::HashMap::new(),
            pie_smoothed_foot_ik_weight: 0.0,
            pie_landing_elapsed_s: 10.0,
            pie_attack_segments_s: std::collections::BTreeMap::new(),
            pie_active: false,
            pie_mouse_captured: false,
            pie_snapshot: None,
            player_ctrl: PlayerController::default(),
            nav_grid,
            tiled_nav_mesh,
            tiled_nav_selected,
            tiled_nav_message: String::new(),
            npc_agent,
            chunk_streamer,
            show_navmesh_window: false,
            show_tiled_navmesh_window: false,
            show_enhanced_input_debugger: false,
            blueprints,
            active_blueprint_name: "BP_MinimalDefault".into(),
            bp_state: blueprint_editor::BlueprintEditorState::default(),
            ui_widgets,
            widget_graphs,
            active_widget_name: "WBP_MainHUD".into(),
            ui_designer_state: ui_designer::UiDesignerState::default(),
            urban_world_editor: urban_world_editor::UrbanWorldEditorState::default(),
            vehicle_editor: vehicle_editor::VehicleEditorState::default(),
            combat_editor: combat_editor::CombatEditorState::default(),
            dialogue_editor_state: dialogue_editor::DialogueEditorState::default(),
            npc_targeting_state: npc_targeting_editor::NpcTargetingEditorState::default(),
            quest_editor_state: quest_editor::QuestEditorState::default(),
            dragon_graphics_studio: dragon_graphics_studio::DragonGraphicsStudioState::default(),
            widget_bp_state: blueprint_editor::BlueprintEditorState::for_widget(),
            class_picker: class_picker::ClassPickerState::default(),
            mat_editor_state: material_editor::MaterialEditorState::default(),
            project_browser: project_browser::ProjectBrowserState::default(),
            export_dialog: export_dialog::ExportDialogState::default(),
            #[cfg(feature = "plugin_prerendered_bg")]
            prerendered_bg: plugin_prerendered_bg::PreRenderedBgPlugin::new(),
            current_project: ProjectManifest::new("EngineProject", "StarterBase"),
            active_level_path: None,
            project_name: "EngineProject".into(),
            content_folders: vec![
                "Blueprints".into(),
                "Meshes".into(),
                "Materials".into(),
                "Audio".into(),
                "Particles".into(),
                "Maps".into(),
                "UI".into(),
                "Props".into(),
            ],
            new_folder_name: "NewFolder".into(),
            show_new_folder_input: false,
            renaming_folder: None,
            cb_list_view: false,
            status_toast: None,
            dragged_asset: None,
            external_windows: std::collections::HashMap::new(),
            pending_popouts: Vec::new(),
            pending_redocks: Vec::new(),
            terrain,
            ai_coord,
            editor_mode: EditorMode::Select,
            gizmo_tool: GizmoTool::Translate,
            gizmo_space: gizmo::GizmoSpace::World,
            grid_snap: 0.0,
            rot_snap_deg: 0.0,
            scale_snap: 0.0,
            camera_fly_speed: 10.0,
            uniform_scale_lock: false,
            selected_entity: initial_sel,
            place_search: String::new(),
            outliner_search: String::new(),
            details_search: String::new(),
            content_search: String::new(),
            selected_folder: "All Content".into(),
            selected_asset_name: None,
            cmd_input: String::new(),
            bottom_tab: BottomTab::ContentBrowser,
            show_bottom_drawer: true,
            show_place_actors: true,
            show_details: true,
            show_outliner: true,
            show_blueprint_window: false,
            place_actors_floating: false,
            details_floating: false,
            outliner_floating: false,
            content_floating: false,
            dock_layout: docking::DockLayoutState::default(),
            show_sequencer_window: false,
            show_quests_window: false,
            show_ui_designer_window: false,
            show_dialogue_window: false,
            show_engine_settings_window: false,
            open_tabs: vec![app::editor_tabs::EditorTab::Level],
            active_tab: app::editor_tabs::EditorTab::Level,
            active_niagara_system: "NS_Impact_MetalSparks".into(),
            niagara_ui: app::panels::niagara::NiagaraEditorState::default(),
            abp: engine_animation::abp::AnimationBlueprint::new(
                "ABP_BaseCharacter",
                engine_animation::abp::AnimLayerSet::preset_unarmed(),
            ),
            abp_locomotion_data: engine_animation::abp::LocomotionData::default(),
            hero_loco: engine_animation::horror_locomotion::HorrorLocomotionController::new(
                engine_animation::horror_locomotion::LocomotionProfile::protagonist(),
                Vec3::ZERO,
                0.0,
            ),
            sm_editor: app::panels::static_mesh_editor::StaticMeshEditorState::default(),
            atmosphere_director:
                engine_render::nextgen_pipeline::AtmosphereAndLightingDirector::default(),
            preview_biome_fog: false,
            engine_settings: engine_core::settings::EngineSettings::default(),
            settings_tab: app::panels::engine_settings_window::SettingsCategory::Gameplay,
            show_anim_window: false,
            show_persistence_window: false,
            show_physics_window: false,
            show_material_editor: false,
            show_metasound_window: false,
            show_plugins_window: false,
            show_dragonvault_window: false,
            dragonvault_state: app::panels::dragonvault_panel::DragonVaultPanelState::default(),
            show_bt_window: false,
            project_dirty: false,
            saved_fingerprint: 0,
            show_exit_save_dialog: false,
            confirmed_exit: false,
            bt_editor: behavior_tree_editor::BehaviorTreeEditorState::default(),
            ai_hub_state: app::panels::ai_agents_hub::AiAgentsHubState::default(),
            metasound_state: metasound::MetaSoundEditorState::default(),
            audio_samples: std::collections::HashMap::new(),
            bevel_amount: 0.45,
            lod_report: String::new(),
            playing: true,
            show_hud_overlay: false,
            show_gizmo: true,
            mobility_idx: 2,
            sun_angle: 0.75,
            brush_kind: TerrainBrush::Raise,
            brush_radius: 4.5,
            brush_strength: 0.85,
            landscape_state: landscape_tools::LandscapeToolState::default(),
            import_dialog: import_dialog::ImportDialogState::default(),
            action_rpg: action_rpg_pie::ActionRpgPieState::default(),
            m50_session: None,
            m50_ui_backend: engine_ui::egui_backend::DragonUiEguiBackend::new(None),
            creation_wizards: creation_wizards::CreationWizardHubState::default(),
            m50_hot_reload: creation_wizards::PieHotReloadWatcher::new(),
            pie_single_step_pending: false,
            pie_time_scale: 1.0,
            character_debug,
            pro_editor: pro_editor_tools::ProEditorToolsState::default(),
            unified_graph: unified_graph::UnifiedGraphStudioState::default(),
            profiler_panel: profiler_panel::ProfilerPanelState::default(),
            city_stream_worker: None,
            city_streamer: engine_world::urban_tile_importer::CityStreamingManager::default(),
            m66_world: std::env::var_os("RDE_PROJECT_DIR").and_then(|p| {
                let doc = engine_world::world_doc_m66::EditableWorldDocument::try_load_from_project(
                    std::path::Path::new(&p),
                )?;
                {
                    let mut mats = ctx.materials.write();
                    for pm in engine_world::geometry_m65::GlbPbrMaterial::default_palette() {
                        if mats.get(&pm.name).is_none() {
                            let mut m = engine_core::material::Material::preset(
                                &pm.name,
                                engine_core::material::PhysicalSurfaceType::Concrete,
                            );
                            m.base_color = pm.base_color;
                            m.metallic = pm.metallic;
                            m.roughness = pm.roughness;
                            mats.insert(m);
                        }
                    }
                }
                let dist = doc.materialize_around([0.0, 0.0], 220.0, 80, 35);
                for mb in &dist.buildings {
                    let pos = glam::Vec3::from_array(mb.local_translation);
                    for (pi, (mat, mesh)) in mb.parts.iter().enumerate() {
                        let mid = format!("Building_{}_p{}", mb.building_id, pi);
                        ctx.insert_mesh(&mid, mesh.clone());
                        let mut ent = engine_core::world::Entity::new(&mid).with_mesh(&mid, mat);
                        ent.transform.position = pos;
                        ctx.world.write().spawn(ent);
                    }
                }
                ctx.logger.info(
                    "M67AEditorWorld",
                    format!(
                        "Loaded {} in Editor: materialized {}/{} buildings around Piazza Noce [0,0]",
                        doc.world_name,
                        dist.buildings.len(),
                        doc.active_building_count()
                    ),
                );
                Some(doc)
            }),
            universal_undo: app::universal_undo::UniversalUndoManager::default(),
            app_start: Instant::now(),
            last_frame: Instant::now(),
            window_focused: true,
        };
        let mut loaded_from_cli = false;
        if let Some(pos) = args.iter().position(|a| a == "--project") {
            if let Some(proj_name) = args.get(pos + 1) {
                let direct = std::path::Path::new(proj_name);
                let res = if direct.is_file() {
                    ProjectManifest::load_from_manifest_file(direct)
                } else {
                    let dir =
                        std::path::Path::new(engine_core::project::PROJECTS_ROOT).join(proj_name);
                    ProjectManifest::load_from_dir(&dir)
                };
                if let Ok(manifest) = res {
                    app.load_project(manifest);
                    app.project_browser.open = false;
                    loaded_from_cli = true;
                }
            }
        }
        // Support OS double-click file association (`engine-editor.exe "C:\...\MyGame.eproj"`).
        if !loaded_from_cli {
            for arg in args.iter().skip(1) {
                let p = std::path::Path::new(arg);
                if p.is_file() && (arg.ends_with(".eproj") || arg.ends_with(".eproj.json")) {
                    if let Ok(manifest) = ProjectManifest::load_from_manifest_file(p) {
                        app.load_project(manifest);
                        app.project_browser.open = false;
                        break;
                    }
                }
            }
        }
        app
    }

    fn apply_layout_preset(&mut self, preset: &str) {
        match preset {
            "blueprint" => {
                self.show_place_actors = false;
                self.show_details = false;
                self.show_outliner = false;
                self.show_bottom_drawer = true;
                self.bottom_tab = BottomTab::ContentBrowser;
                self.selected_folder = "Blueprints".into();
                self.show_blueprint_window = true;
            }
            "level" => {
                self.show_place_actors = true;
                self.show_details = true;
                self.show_outliner = true;
                self.show_bottom_drawer = false;
                self.show_blueprint_window = false;
            }
            "cinema" => {
                self.show_place_actors = false;
                self.show_details = false;
                self.show_outliner = false;
                self.show_bottom_drawer = false;
                self.show_blueprint_window = false;
            }
            _ => {
                self.show_place_actors = true;
                self.show_details = true;
                self.show_outliner = true;
                self.show_bottom_drawer = true;
                self.bottom_tab = BottomTab::ContentBrowser;
                self.place_actors_floating = false;
                self.details_floating = false;
                self.outliner_floating = false;
                self.content_floating = false;
                self.dock_layout = docking::DockLayoutState::default();
            }
        }
    }

    fn make_default_widget_graph(widget_name: &str) -> BlueprintGraph {
        let mut g = BlueprintGraph::new(widget_name);
        let c = g.add_node(
            "Event Construct",
            [24.0, 32.0],
            BlueprintNodeKind::EventBeginPlay,
        );
        let l = g.add_node(
            "Print Log",
            [250.0, 32.0],
            BlueprintNodeKind::PrintLog {
                message: format!("Widget '{}' Constructed!", widget_name),
            },
        );
        g.connect(c, "exec_out", l, "exec_in");
        g.add_variable(engine_scripting::BlueprintVariable::new(
            "bIsVisible",
            engine_scripting::PinType::Bool,
        ));
        g.add_function("UpdateWidget");
        g.compile();
        g
    }

    /// Processes a `+ OnClicked (Graph)` button press from the UMG Designer Details panel,
    /// spawning the Event node in the active Widget Blueprint's embedded Graph and switching to Graph mode!
    fn handle_pending_widget_graph_event(&mut self) {
        if let Some((ev_title, hook_name)) = self.ui_designer_state.pending_graph_event.take() {
            let wname = self.active_widget_name.clone();
            let g = self
                .widget_graphs
                .entry(wname.clone())
                .or_insert_with(|| Self::make_default_widget_graph(&wname));
            let y = 130.0 + (g.nodes.len() as f32 * 26.0) % 180.0;
            let ev_id = g.add_node(
                ev_title.clone(),
                [28.0, y],
                BlueprintNodeKind::EventOnHook {
                    hook_name: hook_name.clone(),
                },
            );
            let log_id = g.add_node(
                "Print Log",
                [265.0, y],
                BlueprintNodeKind::PrintLog {
                    message: format!("{} triggered ({})", ev_title, hook_name),
                },
            );
            g.connect(ev_id, "exec_out", log_id, "exec_in");
            g.compile();
            self.widget_bp_state.selection = blueprint_editor::BpSelection::Node(ev_id);
            self.widget_bp_state.active_tab = blueprint_editor::ActiveGraphTab::EventGraph;
            self.ui_designer_state.mode = ui_designer::WidgetEditorMode::Graph;
        }
    }

    fn create_and_open_widget(&mut self) -> String {
        let mut idx = self.ui_widgets.len() + 1;
        let mut name = format!("WBP_Widget_{}", idx);
        while self.ui_widgets.contains_key(&name) {
            idx += 1;
            name = format!("WBP_Widget_{}", idx);
        }
        let mut tree = UiTree::new();
        tree.add_root(
            Widget::new(
                format!("{}_Canvas", name),
                WidgetKind::Canvas,
                UiRect {
                    x: 0.0,
                    y: 0.0,
                    width: 1280.0,
                    height: 720.0,
                },
            )
            .with_anchor(engine_ui::Anchor::Stretch),
        );
        self.ui_widgets.insert(name.clone(), tree);
        self.widget_graphs
            .insert(name.clone(), Self::make_default_widget_graph(&name));
        self.active_widget_name = name.clone();
        self.ui_designer_state.selected_widget = None;
        self.ui_designer_state.mode = ui_designer::WidgetEditorMode::Designer;
        let _ = self.current_project.create_content_folder("UI");
        self.content_folders = self.current_project.list_content_folders();
        self.selected_folder = "UI".into();
        self.show_ui_designer_window = true;
        self.ctx.logger.info(
            "UI",
            format!("Created & opened new Widget Blueprint '{}'", name),
        );
        name
    }

    /// Raycasts a screen logical coordinate onto the ground plane `y = 0` for UE5 Drag-and-Drop placement.
    fn screen_to_ground(&self, mouse: egui::Pos2) -> Vec3 {
        let vp = self.viewport_rect_logical;
        let (origin, dir) = self.camera.screen_ray(
            mouse.x - vp.left(),
            mouse.y - vp.top(),
            vp.width().max(1.0),
            vp.height().max(1.0),
        );
        if dir.y.abs() > 1e-4 {
            let t = -origin.y / dir.y;
            if t > 0.0 && t < 120.0 {
                let hit = origin + dir * t;
                return Vec3::new(hit.x.clamp(-60.0, 60.0), 0.0, hit.z.clamp(-60.0, 60.0));
            }
        }
        Vec3::new(0.0, 0.0, 2.0)
    }

    /// Smart UE5 surface raycast for Drag-and-Drop: snaps onto the top surface of any underlying
    /// scene mesh (floors, stairs, tables, platforms) under the cursor, falling back cleanly to `y = 0`.
    pub(crate) fn screen_to_surface_drop(&self, mouse: egui::Pos2) -> Vec3 {
        let vp = self.viewport_rect_logical;
        let (origin, dir) = self.camera.screen_ray(
            mouse.x - vp.left(),
            mouse.y - vp.top(),
            vp.width().max(1.0),
            vp.height().max(1.0),
        );
        let world = self.ctx.world.read();
        let meshes = self.ctx.asset_registry.read();
        let mut best_hit: Option<(f32, Vec3)> = None;

        for ent in world.entities.values() {
            if !ent.active
                || ent.tags.contains("ZombiePart")
                || ent.tags.contains("RemyPart")
                || ent.tags.contains("PlayerPart")
                || ent.tags.contains("InvisibleWall")
            {
                continue;
            }
            let Some(m) = ent
                .mesh
                .as_deref()
                .and_then(|n| meshes.peek_mesh_by_name(n))
            else {
                continue;
            };
            let mut aabb = m.aabb();
            let ext = aabb.extents();
            let pad = Vec3::new(
                if ext.x < 0.04 { 0.04 } else { 0.0 },
                if ext.y < 0.04 { 0.04 } else { 0.0 },
                if ext.z < 0.04 { 0.04 } else { 0.0 },
            );
            aabb.min -= pad;
            aabb.max += pad;

            let mat = world.world_matrix(ent.id);
            let inv = mat.inverse();
            let lo = inv.transform_point3(origin);
            let ld = inv.transform_vector3(dir);
            if ld.length_squared() < 1e-10 {
                continue;
            }
            let mut tmin = 0.0_f32;
            let mut tmax = f32::INFINITY;
            let mut hit = true;
            for axis in 0..3 {
                let o = lo[axis];
                let d = ld[axis];
                if d.abs() < 1e-6 {
                    if o < aabb.min[axis] || o > aabb.max[axis] {
                        hit = false;
                        break;
                    }
                } else {
                    let inv_d = 1.0 / d;
                    let mut t1 = (aabb.min[axis] - o) * inv_d;
                    let mut t2 = (aabb.max[axis] - o) * inv_d;
                    if t1 > t2 {
                        std::mem::swap(&mut t1, &mut t2);
                    }
                    tmin = tmin.max(t1);
                    tmax = tmax.min(t2);
                    if tmin > tmax {
                        hit = false;
                        break;
                    }
                }
            }
            if hit && tmax >= 0.0 {
                let hit_w = mat.transform_point3(lo + ld * tmin);
                let dist = (hit_w - origin).length();
                if dist > 0.25 && dist < 120.0 && best_hit.map(|(bd, _)| dist < bd).unwrap_or(true)
                {
                    best_hit = Some((dist, hit_w));
                }
            }
        }
        if let Some((_, p)) = best_hit {
            p
        } else {
            self.screen_to_ground(mouse)
        }
    }

    /// Spawns a clean UE5 non-mesh helper Actor (Camera, TriggerVolume, AmbientSound, EmptyActor)
    /// represented in the 3D Viewport by its crisp clickable UE5 Billboard Sprite (no dummy cube!).
    pub(crate) fn spawn_billboard_actor(
        &mut self,
        name: &str,
        class_name: &str,
        pos: Vec3,
        rot: Quat,
        scale: Vec3,
        tag: &str,
    ) -> EntityId {
        self.ctx.undo.write().push_snapshot(&self.ctx.world.read());
        let mut ent = Entity::new(name)
            .with_class(class_name)
            .with_transform(Transform {
                position: pos,
                rotation: rot,
                scale,
            })
            .with_tag(tag);
        if class_name == "CameraActor" {
            ent.camera = Some(engine_core::world::CameraComponent::default());
        } else if class_name == "TriggerVolume" {
            ent.trigger = Some(engine_core::world::TriggerComponent::default());
        }
        let id = self.ctx.world.write().spawn(ent);
        self.selected_entity = Some(id);
        id
    }

    /// Generic asset directory resolver (works via `cargo run`, standalone `.exe`, or `CARGO_MANIFEST_DIR`).
    fn resolve_asset_dir(rel_dir: &str, probe_file: &str) -> std::path::PathBuf {
        let rel = Path::new(rel_dir);
        if rel.join(probe_file).exists() {
            return rel.to_path_buf();
        }
        if let Ok(exe) = std::env::current_exe() {
            if let Some(root) = exe
                .parent()
                .and_then(|p| p.parent())
                .and_then(|p| p.parent())
            {
                let candidate = root.join(rel_dir);
                if candidate.join(probe_file).exists() {
                    return candidate;
                }
            }
        }
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(rel_dir)
    }

    fn resolve_remy_dir() -> std::path::PathBuf {
        Self::resolve_asset_dir("assets/characters/remy", "Remy.glb")
    }

    fn is_panel_external(&self, panel: DetachablePanel) -> bool {
        self.external_windows.values().any(|w| w.panel == panel)
    }

    fn show_toast(&mut self, msg: impl Into<String>) {
        let m = msg.into();
        self.ctx.logger.info("Project", &m);
        self.status_toast = Some((m, Instant::now()));
    }
}

fn main() -> anyhow::Result<()> {
    let prev_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let bt = std::backtrace::Backtrace::force_capture();
        let msg = format!("[ENGINE-EDITOR PANIC] {info}\nBacktrace:\n{bt}\n");
        eprintln!("{msg}");
        let _ = std::fs::write("editor_panic.log", &msg);
        prev_hook(info);
    }));
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).is_some_and(|s| s == "--export-project") {
        anyhow::ensure!(
            args.len() == 4,
            "Usage: engine-editor --export-project MANIFEST OUTPUT_PARENT"
        );
        let project = ProjectManifest::load_from_manifest_file(std::path::Path::new(&args[2]))?;
        let mut app = EditorApp::new(&[], false);
        app.load_project(project);
        let mut settings =
            packager::ExportSettings::load_preset_from(&app.current_project.project_dir())
                .unwrap_or_else(|| packager::ExportSettings {
                    game_name: app.current_project.name.clone(),
                    frame_pacing: app.engine_settings.frame_pacing.clone(),
                    ..Default::default()
                });
        settings.output_parent_dir = args[3].clone();
        settings.clean_output_dir = false;
        settings.open_folder_after_export = false;
        settings.launch_after_export = false;
        settings.compile_runtime_exe = true;
        let job = app.start_project_export(settings);
        loop {
            let status = job.lock().status.clone();
            match status {
                packager::ExportStatus::Succeeded { exe_path, .. } => {
                    println!("{}", exe_path.display());
                    return Ok(());
                }
                packager::ExportStatus::Failed { error } => anyhow::bail!("{error}"),
                _ => std::thread::sleep(std::time::Duration::from_millis(250)),
            }
        }
    }
    let event_loop = EventLoop::new()?;
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = Box::new(EditorApp::new(&args, true));
    event_loop.run_app(&mut *app)?;
    Ok(())
}
