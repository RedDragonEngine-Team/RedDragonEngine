//! Standalone Windows Vulkan 1.3 Game Runtime (`engine-runtime.exe`).
//! Zero Editor UI overhead — loads a complete packaged game directory:
//! - `game.scene.json` (World + Entities)
//! - `game.materials.json` (Custom PBR Materials & Material Instances)
//! - `game.blueprints.json` (Live Blueprint VM: BeginPlay, Tick, Input:<Key>, Physics)
//! - `game.ui.json` (Live UMG HUD Overlay)
//! - `assets/characters/remy/Remy.glb` (Playable Animated Character `Remy_Player`)

use engine_animation::{sample_clip_normalized, AnimStateMachine, AnimationClip, Skeleton};
use engine_assets::{import_gltf, import_gltf_animations_for_skeleton};
use engine_audio::LiveAudioMixer;
use engine_core::hooks::core_hooks;
use engine_core::material::{Material, PhysicalSurfaceType};
use engine_core::mesh::MeshData;
use engine_core::plugin::PluginManager;
use engine_core::settings::{EngineSettings, GameplayCameraMode};
use engine_core::world::{Entity, EntityId, Transform, World};
use engine_core::EngineContext;
use engine_gameplay::camera::Camera;
use engine_gameplay::player_controller::{PlayerController, PlayerInput};
use engine_physics::impact::ImpactReport;
use engine_physics::{BodyKind, ColliderShapeDesc, PhysicsWorld, RigidBodyDesc};
use engine_render::niagara::VfxImpactEvent;
use engine_render::particles::NiagaraSystem;
use engine_render::vulkan_renderer::VulkanRenderer;
use engine_scripting::{BlueprintGraph, BlueprintLibrary};
use engine_ui::{UiTree, WidgetKind};
use engine_world::blockout::blockout_stairs;
use engine_world::terrain::Terrain;
use glam::{Quat, Vec3};
#[cfg(feature = "plugin_prerendered_bg")]
use plugin_prerendered_bg::PreRenderedBgPlugin;
#[cfg(feature = "plugin_survival_horror")]
use plugin_survival_horror::{RemakeInventory, RemakeInventoryAction, SurvivalHorrorPlugin};

mod combat;
#[cfg(feature = "plugin_survival_horror")]
use plugin_survival_horror::ui as remake_inventory;
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalSize;
use winit::event::{DeviceEvent, DeviceId, ElementState, KeyEvent, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{CursorGrabMode, Fullscreen, Icon, Window, WindowId};

type VfxCommandQueue = Arc<Mutex<Vec<(&'static str, serde_json::Value)>>>;

fn sync_vfx_attachments(
    niagara: &mut NiagaraSystem,
    world: &World,
    player: Option<(EntityId, &Skeleton, &[engine_animation::BoneTransform])>,
) {
    let mut global_bones = None;
    niagara
        .vfx
        .sync_entity_attachments(world, |entity, socket| {
            let (id, skeleton, pose) = player?;
            if entity.id != id {
                return None;
            }
            let index = skeleton.find_socket_bone(socket)?;
            let matrix = *global_bones
                .get_or_insert_with(|| skeleton.compute_global_bone_matrices(pose))
                .get(index)?;
            let transform = entity.transform;
            Some(
                engine_gameplay::advanced_combat::compute_bone_socket_transform(
                    transform.position,
                    transform.rotation,
                    transform.scale.x,
                    Some(matrix),
                    [0.0; 3],
                    [0.0; 3],
                )
                .0,
            )
        });
}

fn register_vfx_commands(ctx: &EngineContext) -> VfxCommandQueue {
    let commands = VfxCommandQueue::default();
    for (hook, action) in engine_render::niagara::commands::HOOK_ACTIONS {
        let queue = Arc::clone(&commands);
        ctx.hooks.add_action(hook, 10, action, move |_, payload| {
            queue.lock().unwrap().push((action, payload.clone()));
        });
    }
    commands
}

fn apply_vfx_commands(
    commands: &VfxCommandQueue,
    niagara: &mut NiagaraSystem,
    ctx: &EngineContext,
    camera_target: Vec3,
    player_position: Vec3,
) {
    let pending = std::mem::take(&mut *commands.lock().unwrap());
    for (action, payload) in pending {
        engine_render::niagara::commands::apply(
            &mut niagara.vfx,
            ctx,
            action,
            &payload,
            &engine_render::niagara::commands::HostDefaults {
                spawn_position: camera_target,
                attachment_entity: "Remy_Player",
                attachment_position: player_position,
            },
        );
    }
}

fn sync_runtime_scene_colliders(
    ctx: &EngineContext,
    physics: &mut PhysicsWorld,
    phase: &str,
) -> engine_physics::CollisionValidationReport {
    let report = {
        let world = ctx.world.read();
        let meshes = ctx.asset_registry.read();
        let materials = ctx.materials.read();
        physics.sync_world_static_colliders_with_materials(&world, &meshes, &materials)
    };
    ctx.logger.info(
        "RuntimePhysics",
        format!(
            "Collider sync {phase}: checked {}, created {}, active {}, triangles {}, invalid transforms {}",
            report.entities_checked,
            report.missing_colliders_repaired,
            report.colliders_active,
            report.trimesh_triangles,
            report.invalid_transforms
        ),
    );
    report
}

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(default)]
struct GameRuntimeConfig {
    game_title: String,
    version: String,
    company_name: String,
    #[allow(dead_code)]
    description: String,
    project_template: String,
    window_width: u32,
    window_height: u32,
    fullscreen: bool,
    resizable: bool,
    #[serde(flatten)]
    frame_pacing: engine_core::perf_budget::FramePacingConfig,
    lock_cursor: bool,
    show_fps_overlay: bool,
    enable_splash_screen: bool,
    splash_duration_secs: f32,
    #[allow(dead_code)]
    master_volume: f32,
    icon_file: Option<String>,
    enabled_plugins: Option<Vec<String>>,
    engine_settings: EngineSettings,
    /// Optional authored NPC counts cycled by F6 in the standalone.
    crowd_density_steps: Vec<usize>,
    animation_lod_strides: Option<[u32; 4]>,
}

impl Default for GameRuntimeConfig {
    fn default() -> Self {
        Self {
            game_title: String::new(),
            version: "1.0.0".to_string(),
            company_name: "RedDragon Studio".to_string(),
            description: String::new(),
            project_template: String::new(),
            window_width: 1280,
            window_height: 720,
            fullscreen: false,
            resizable: true,
            frame_pacing: engine_core::perf_budget::FramePacingConfig::default(),
            lock_cursor: true,
            show_fps_overlay: false,
            enable_splash_screen: false,
            splash_duration_secs: 1.8,
            master_volume: 0.85,
            icon_file: None,
            enabled_plugins: None,
            engine_settings: EngineSettings::default(),
            crowd_density_steps: Vec::new(),
            animation_lod_strides: None,
        }
    }
}

pub(crate) struct RuntimeZombie {
    pub(crate) entity_id: EntityId,
    pub(crate) display_name: String,
    pub(crate) parts: Vec<(String, MeshData)>,
    pub(crate) skel: Skeleton,
    pub(crate) clips: BTreeMap<String, AnimationClip>,
    pub(crate) anim_time: f32,
    pub(crate) death_time: f32,
    pub(crate) walk_speed: f32,
    pub(crate) aggro_range: f32,
    pub(crate) hp: f32,
    pub(crate) max_hp: f32,
    pub(crate) alive: bool,
    pub(crate) spawn_pos: Vec3,
    pub(crate) attack_cooldown: f32,
    pub(crate) crowd_active: bool,
    visual_entities: Vec<EntityId>,
    animation_lod: Option<engine_animation::lod_scheduler::CharacterAnimLodCache>,
    previous_visual_state: Option<&'static str>,
}

#[derive(serde::Deserialize)]
struct CaptureView {
    /// Optional player teleport for verifying streamed districts independently of the camera.
    player_position: Option<Vec3>,
    position: Vec3,
    target: Vec3,
    fov: f32,
    /// Keep the fixed camera rendering this long after the eight-frame warm-up.
    #[serde(default)]
    soak_seconds: u32,
}

struct RuntimeCapture {
    view: CaptureView,
    file: PathBuf,
    frames: u64,
    soak_started: Option<Instant>,
    last_sample_interval: Option<u64>,
    screenshot_frame: Option<u64>,
    interruption: Option<&'static str>,
    posed_player_parts: usize,
    morph_animated_parts: usize,
}

struct RuntimeCity {
    manager: engine_world::urban_tile_importer::CityStreamingManager,
    worker: engine_world::urban_stream_worker::UrbanStreamWorker,
}

impl RuntimeCity {
    fn open(base: &Path) -> anyhow::Result<Option<Self>> {
        let path = base.join("game.urban.json");
        if !path.is_file() {
            return Ok(None);
        }
        let config: serde_json::Value = serde_json::from_slice(&std::fs::read(path)?)?;
        let mut manager =
            engine_world::urban_tile_importer::CityStreamingManager::from_config(&config, base)
                .filter(|manager| manager.enabled)
                .ok_or_else(|| anyhow::anyhow!("No tiles in packaged urban index"))?;
        // The serialized meshes and their colliders cover the editor's initial district.
        manager.last_stream_local_xz = [0.0, 0.0];
        let worker = manager.start_worker()?;
        Ok(Some(Self { manager, worker }))
    }
}

pub(crate) struct StandaloneGame {
    city: Option<RuntimeCity>,
    capture: Option<RuntimeCapture>,
    pub(crate) window: Option<Arc<Window>>,
    pub(crate) renderer: Option<VulkanRenderer>,
    pub(crate) egui_ctx: egui::Context,
    pub(crate) egui_events: Vec<egui::Event>,
    pub(crate) base_dir: PathBuf,
    pub(crate) ctx: EngineContext,
    pub(crate) config: GameRuntimeConfig,
    #[cfg(feature = "plugin_prerendered_bg")]
    pub(crate) prerendered_bg: PreRenderedBgPlugin,
    pub(crate) plugins: PluginManager,
    pub(crate) physics: PhysicsWorld,
    fracture_queue: Arc<Mutex<Vec<ImpactReport>>>,
    impact_vfx_queue: Arc<Mutex<Vec<ImpactReport>>>,
    game_session: engine_gameplay::session::GameSession,
    niagara: NiagaraSystem,
    pub(crate) blueprints: BlueprintLibrary,
    vfx_commands: VfxCommandQueue,
    last_synced_entity_count: usize,
    pub(crate) hud: Option<UiTree>,
    pub(crate) has_survival_inventory: bool,
    pub(crate) inventory_open: bool,
    pub(crate) action_rpg: Option<engine_gameplay::action_rpg_runtime::ActionRpgSession>,
    pub(crate) dragon_input: engine_core::dragon_input::DragonInput,
    pub(crate) tick_ctrl: engine_core::lifecycle::EngineTickController,
    pub(crate) action_rpg_rtx: bool,
    #[cfg(feature = "plugin_survival_horror")]
    pub(crate) remake_inventory: RemakeInventory,
    pub(crate) player_hp: f32,
    pub(crate) horror_pistol_equipped: bool,
    pub(crate) horror_ammo: u32,
    pub(crate) shoot_anim_timer: f32,
    pub(crate) shoot_anim_elapsed: f32,
    pub(crate) muzzle_flash_timer: f32,
    pub(crate) damage_flash_timer: f32,
    pub(crate) footstep_timer: f32,
    pub(crate) pistol_muzzle_pos: Option<Vec3>,
    pub(crate) pistol_muzzle_dir: Option<Vec3>,
    pub(crate) spawn_pos: Vec3,
    pub(crate) spawn_yaw: f32,
    pub(crate) toast: Option<(String, Instant)>,
    pub(crate) player_ctrl: PlayerController,
    pub(crate) remy_skel: Option<Skeleton>,
    pub(crate) remy_sm: Option<AnimStateMachine>,
    pub(crate) remy_clips: BTreeMap<String, AnimationClip>,
    remy_morph_tracks: BTreeMap<String, engine_assets::MorphTracksByMesh>,
    pub(crate) remy_parts: Vec<(String, MeshData)>,
    pub(crate) remy_dir: Option<PathBuf>,
    pub(crate) zombie_dir: Option<PathBuf>,
    pub(crate) zombies: Vec<RuntimeZombie>,
    #[allow(dead_code)]
    pub(crate) metasound_patches: Vec<engine_audio::MetaSoundPatch>,
    pub(crate) audio: Arc<LiveAudioMixer>,
    pub(crate) camera: Camera,
    pub(crate) keys: HashSet<KeyCode>,
    pub(crate) window_focused: bool,
    pub(crate) mouse_down: bool,
    pub(crate) last_mouse: Option<(f64, f64)>,
    pub(crate) last_frame: Instant,
    pub(crate) elapsed: f32,
}

impl StandaloneGame {
    fn tick_city(&mut self, viewer: [f32; 2], dt: f32) -> bool {
        let Some(city) = self.city.as_mut() else {
            return true;
        };
        let distance = 220.0_f32.min((city.manager.stream_radius_m * 0.5).max(1.0));
        match city.worker.tick(&mut city.manager, viewer, dt, distance) {
            Ok(Some(district)) => {
                let buildings = district.building_count;
                let names = engine_world::urban_scene::install_district(&self.ctx, district);
                if let Some(renderer) = self.renderer.as_mut() {
                    for name in &names {
                        renderer.invalidate_mesh(name);
                    }
                }
                for entity in self.ctx.world.read().entities.values() {
                    if entity
                        .mesh
                        .as_ref()
                        .is_some_and(|mesh| names.contains(mesh))
                    {
                        self.physics.remove_body(entity.id);
                    }
                }
                let report = sync_runtime_scene_colliders(
                    &self.ctx,
                    &mut self.physics,
                    "district replacement",
                );
                self.ctx.logger.info(
                    "CityStreaming",
                    format!(
                    "Installed {} tiles at {:?}: {} buildings, {} mesh groups, {} active colliders",
                    city.manager.active_tiles_loaded, city.manager.last_stream_local_xz,
                    buildings, names.len(), report.colliders_active,
                ),
                );
            }
            Err(error) => self
                .ctx
                .logger
                .warn("CityStreaming", format!("District refresh: {error}")),
            Ok(None) => {}
        }
        let [cx, cz] = city.manager.last_stream_local_xz;
        let coverage = city.manager.stream_radius_m + 40.0;
        (viewer[0] - cx).abs() <= coverage && (viewer[1] - cz).abs() <= coverage
    }

    fn process_impact_vfx_events(&mut self) {
        let (spawns, cam_cues) = self
            .game_session
            .drain_impact_vfx(&self.ctx, &self.impact_vfx_queue);
        for spawn in spawns {
            let _ = self.niagara.vfx.trigger_surface_impact(&VfxImpactEvent {
                surface: spawn.surface,
                location: spawn.location,
                normal: spawn.normal,
                intensity: spawn.intensity,
            });
        }
        for cam_cue in cam_cues {
            self.camera.shake_intensity = self.camera.shake_intensity.max(cam_cue.trauma_01 * 0.35);
        }
    }

    fn resolve_remy_dir(base_dir: &Path) -> Option<PathBuf> {
        let candidates = [
            base_dir.join("assets/characters/remy"),
            PathBuf::from("assets/characters/remy"),
        ];
        candidates.into_iter().find(|p| p.join("Remy.glb").exists())
    }

    fn resolve_zombie_dir(base_dir: &Path) -> Option<PathBuf> {
        let candidates = [
            base_dir.join("assets/characters/zombie"),
            PathBuf::from("assets/characters/zombie"),
        ];
        candidates
            .into_iter()
            .find(|p| p.join("Zombie.glb").exists())
    }

    fn new(scene_path: PathBuf) -> Self {
        let base_dir = scene_path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf();
        let mut config: GameRuntimeConfig =
            std::fs::read_to_string(base_dir.join("game.config.json"))
                .ok()
                .and_then(|raw| serde_json::from_str(&raw).ok())
                .unwrap_or_default();
        if let Some(value) = std::env::var_os("RDE_RUNTIME_ANIMATION_LOD") {
            config.animation_lod_strides = (value == "1").then_some([1, 2, 4, 8]);
        }
        if let Some(strides) = &mut config.animation_lod_strides {
            *strides = strides.map(|stride| stride.clamp(1, 32));
            strides[0] = 1;
        }
        let ctx = EngineContext::new();
        let vfx_commands = register_vfx_commands(&ctx);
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
            "runtime_niagara_physics_impact",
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
        let audio = LiveAudioMixer::start();
        let mixer = Arc::clone(&audio);
        ctx.hooks.add_action(
            core_hooks::PHYSICS_IMPACT,
            10,
            "runtime_audio",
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
                let surface_name = if mass_a > mass_b {
                    surface_a
                } else {
                    surface_b
                }
                .or(surface_a)
                .or(surface_b);
                let surface = surface_name
                    .and_then(PhysicalSurfaceType::from_name)
                    .unwrap_or(PhysicalSurfaceType::Wood);
                let speed = payload
                    .get("relative_speed_m_s")
                    .and_then(|value| value.as_f64())
                    .unwrap_or(0.0) as f32;
                mixer.play_surface_impact_scaled(surface, speed / 18.0);
            },
        );

        let mut plugins = PluginManager::new();
        #[cfg(feature = "plugin_prerendered_bg")]
        let _ = plugins.register(Box::new(PreRenderedBgPlugin::new()), &ctx);
        #[cfg(feature = "plugin_survival_horror")]
        let _ = plugins.register(Box::new(SurvivalHorrorPlugin::default()), &ctx);
        plugins.apply_project_plugin_filter(config.enabled_plugins.as_deref(), &ctx);
        ctx.reflection.write().sync_from_plugin_manager(&plugins);

        let terrain = Terrain::new("RuntimeTerrain", 36, 36, 0.8);
        ctx.insert_mesh("terrain", terrain.to_mesh());
        ctx.insert_mesh("stairs", blockout_stairs(2.4, 1.8, 3.6, 7));

        // 1. Load Packaged Materials (game.materials.json)
        let mats_path = base_dir.join("game.materials.json");
        if let Ok(text) = std::fs::read_to_string(&mats_path) {
            if let Ok(mats) = serde_json::from_str::<Vec<Material>>(&text) {
                let mut lib = ctx.materials.write();
                for m in mats {
                    lib.insert(m);
                }
                ctx.logger.info(
                    "Runtime",
                    format!("Loaded packaged materials from {}", mats_path.display()),
                );
            }
        }

        // 1b. Prefer the verified cooked package, with legacy JSON support for existing exports.
        let cooked_meshes = match engine_assets::cooked::read_packaged_meshes(&base_dir) {
            Ok(meshes) => meshes,
            Err(error) => {
                ctx.logger
                    .warn("Runtime", format!("Cooked meshes unavailable: {error:#}"));
                None
            }
        };
        let source = if cooked_meshes.is_some() {
            "cooked"
        } else {
            "legacy JSON"
        };
        let custom_meshes = cooked_meshes.or_else(|| {
            let bytes = std::fs::read(base_dir.join("game.meshes.json")).ok()?;
            serde_json::from_slice::<BTreeMap<String, MeshData>>(&bytes)
                .map_err(|error| {
                    ctx.logger
                        .warn("Runtime", format!("Legacy meshes unavailable: {error}"))
                })
                .ok()
        });
        if let Some(custom_meshes) = custom_meshes {
            let count = custom_meshes.len();
            let mut reg = ctx.asset_registry.write();
            for (name, md) in custom_meshes {
                reg.register_mesh(name, md, false);
            }
            ctx.logger.info(
                "Runtime",
                format!("Loaded {count} packaged mesh(es) from {source}"),
            );
        }

        // 1c. Load Packaged MetaSound Audio Patches if present (metasound_patches.json)
        let mut metasound_patches = Vec::new();
        let ms_path = base_dir.join("metasound_patches.json");
        if let Ok(raw) = std::fs::read_to_string(&ms_path) {
            if let Ok(patches) = serde_json::from_str::<Vec<engine_audio::MetaSoundPatch>>(&raw) {
                ctx.logger.info(
                    "Runtime",
                    format!("Loaded {} packaged MetaSound audio patches", patches.len()),
                );
                metasound_patches = patches;
            }
        }

        // 2. Load Packaged Scene (game.scene.json)
        let mut physics = PhysicsWorld::default();
        let interactions_path = base_dir.join("game.material_interactions.json");
        if let Ok(text) = std::fs::read_to_string(&interactions_path) {
            match physics.material_interactions.merge_json(&text) {
                Ok(()) => ctx.logger.info(
                    "Runtime",
                    format!(
                        "Loaded packaged material interaction matrix from {}",
                        interactions_path.display()
                    ),
                ),
                Err(error) => ctx.logger.error(
                    "Runtime",
                    format!("Invalid packaged material interaction matrix: {}", error),
                ),
            }
        }
        if let Ok(loaded) = World::load_from_file(&scene_path) {
            ctx.logger.info(
                "Runtime",
                format!("Loaded packaged level '{}'", scene_path.display()),
            );
            *ctx.world.write() = loaded;
        } else {
            ctx.logger.info(
                "Runtime",
                "No game.scene.json found; launching default playable demo level",
            );
            let mut w = ctx.world.write();
            let floor = w.spawn(Entity::new("Floor").with_mesh("terrain", "dirt"));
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
            let crate_id = w.spawn(
                Entity::new("Crate")
                    .with_transform(Transform::from_xyz(0.0, 3.5, 0.0))
                    .with_mesh("cube", "wood"),
            );
            physics.add_body(
                crate_id,
                Vec3::new(0.0, 3.5, 0.0),
                Quat::IDENTITY,
                &RigidBodyDesc::default(),
            );
        }

        // Ensure static floor collider exists
        if let Some(floor) = ctx.world.read().find_by_name("Floor_Terrain").map(|e| e.id) {
            physics.add_body(
                floor,
                Vec3::new(0.0, -0.5, 0.0),
                Quat::IDENTITY,
                &RigidBodyDesc {
                    kind: BodyKind::Static,
                    shape: ColliderShapeDesc::Box {
                        half_extents: [40.0, 0.5, 40.0],
                    },
                    ..Default::default()
                },
            );
        }

        // Packaged levels need the same mesh/material collision registration as
        // Play-in-Editor before BeginPlay scripts can issue physics operations.
        sync_runtime_scene_colliders(&ctx, &mut physics, "before BeginPlay");

        // 3. Load Packaged Blueprints (game.blueprints.json) & Run BeginPlay
        let mut blueprints = BlueprintLibrary::default();
        let bp_path = base_dir.join("game.blueprints.json");
        if let Ok(text) = std::fs::read_to_string(&bp_path) {
            if let Ok(map) = serde_json::from_str::<BTreeMap<String, BlueprintGraph>>(&text) {
                for (_, mut g) in map {
                    g.compile();
                    g.execute_event("BeginPlay", 0.016, &ctx);
                    blueprints.insert(g);
                }
                ctx.logger.info(
                    "Runtime",
                    format!("Loaded & started {} Blueprint(s)", blueprints.graphs.len()),
                );
            }
        }
        // Capture mesh actors spawned by BeginPlay without scanning the world per frame.
        sync_runtime_scene_colliders(&ctx, &mut physics, "after BeginPlay");

        // 4. Load Packaged UMG HUD (game.ui.json) & Detect Survival Horror Template Inventory
        let mut hud = None;
        let ui_path = base_dir.join("game.ui.json");
        if let Ok(text) = std::fs::read_to_string(&ui_path) {
            if let Ok(tree) = serde_json::from_str::<UiTree>(&text) {
                ctx.logger.info(
                    "Runtime",
                    format!("Loaded UMG HUD ({} widgets)", tree.widgets.len()),
                );
                hud = Some(tree);
            }
        }
        let has_survival_inventory = config.project_template == "SurvivalHorror"
            || base_dir.join("game.inventory_ui.json").exists();

        // 4b. Load Pre-Rendered Camera Zones if exported with this level (`game.prerendered_zones.json`)
        #[cfg(feature = "plugin_prerendered_bg")]
        let prerendered_bg =
            PreRenderedBgPlugin::load_from_file(&base_dir.join("game.prerendered_zones.json"))
                .unwrap_or_default();

        // 5. Enter Play State: Hide PlayerStart markers, spawn player at PlayerStart, and apply EngineSettings!
        let mut player_ctrl = PlayerController::default();
        player_ctrl.apply_engine_settings(&config.engine_settings);
        let show_third_person_body =
            config.engine_settings.camera_mode != GameplayCameraMode::FirstPerson;
        let start_tf = {
            let mut w = ctx.world.write();
            let mut found: Option<(Vec3, Quat)> = None;
            for e in w.entities.values_mut() {
                if e.class_name == "PlayerStart" || e.tags.iter().any(|t| t == "PlayerStart") {
                    if found.is_none() {
                        let mut p = e.transform.position;
                        p.y = (p.y - 0.9).max(0.0);
                        found = Some((p, e.transform.rotation));
                    }
                    e.active = false;
                }
            }
            let player_root = w.find_by_name("Remy_Player").map(|e| e.id);
            for e in w.entities.values_mut() {
                let is_player_root = player_root.is_some_and(|pid| e.id == pid);
                let is_player_child = player_root.is_some_and(|pid| e.parent == Some(pid));
                if e.name == "Remy_Pistol" {
                    e.active = false;
                } else if is_player_root
                    || is_player_child
                    || e.tags.iter().any(|t| t == "RemyPart")
                {
                    e.active = show_third_person_body;
                }
            }
            found
        };
        let mut spawn_pos = Vec3::ZERO;
        let mut spawn_yaw = 0.0_f32;
        if let Some((pos, rot)) = start_tf {
            let (yaw, _, _) = rot.to_euler(glam::EulerRot::YXZ);
            player_ctrl.position = pos;
            player_ctrl.yaw = yaw;
            player_ctrl.cam_yaw = yaw;
            spawn_pos = pos;
            spawn_yaw = yaw;
        }

        // 6. Load Animated Remy Rig if Remy_Player is in the packaged scene
        let remy_dir = Self::resolve_remy_dir(&base_dir);
        let mut remy_skel = None;
        let mut remy_sm = None;
        let mut remy_clips = BTreeMap::new();
        let mut remy_morph_tracks = BTreeMap::new();
        let mut remy_parts = Vec::new();
        if let Some(ref rdir) = remy_dir {
            if ctx.world.read().find_by_name("Remy_Player").is_some() {
                if let Ok(bundle) = import_gltf(&rdir.join("Remy.glb")).inspect_err(|error| {
                    ctx.logger.warn(
                        "Animation",
                        format!("Could not load packaged player rig: {error:#}"),
                    );
                }) {
                    {
                        let mut mats = ctx.materials.write();
                        for m in &bundle.materials {
                            mats.insert(m.clone());
                        }
                    }
                    if let Some(skel) = bundle.skeletons.into_iter().next() {
                        let mut sm = AnimStateMachine::new("Idle");
                        let mut morph_animations = bundle.morph_animations;
                        for mut clip in bundle.animations {
                            let cname = if clip.name.to_lowercase().contains("walk") {
                                "Walk".to_string()
                            } else if clip.name.to_lowercase().contains("idle") {
                                "Idle".to_string()
                            } else {
                                clip.name.clone()
                            };
                            if let Some(tracks) = morph_animations.remove(&clip.name) {
                                remy_morph_tracks.insert(cname.clone(), tracks);
                            } else {
                                remy_morph_tracks.remove(&cname);
                            }
                            clip.name = cname.clone();
                            sm.state_clips.insert(cname.clone(), cname.clone());
                            remy_clips.insert(cname, clip);
                        }
                        // Load companion Mixamo clips: FastRun, PistolIdle, Shooting
                        for (fname, canonical, looping) in [
                            ("FastRun.glb", "Run", true),
                            ("PistolIdle.glb", "PistolIdle", true),
                            ("Shooting.glb", "Shooting", false),
                        ] {
                            let cpath = rdir.join(fname);
                            if cpath.exists() {
                                if let Ok(extra) =
                                    import_gltf_animations_for_skeleton(&cpath, &skel)
                                {
                                    if let Some(mut clip) = extra.into_iter().next() {
                                        clip.name = canonical.into();
                                        clip.looping = looping;
                                        sm.state_clips.insert(canonical.into(), canonical.into());
                                        remy_morph_tracks.remove(canonical);
                                        remy_clips.insert(canonical.into(), clip);
                                    }
                                }
                            }
                        }
                        let mut reg = ctx.asset_registry.write();
                        for md in bundle.meshes {
                            // Match exact editor mesh key format `Remy_<mesh.name>`
                            let key = format!("Remy_{}", md.name);
                            reg.register_mutable_mesh(key.clone(), md.clone());
                            reg.register_mutable_mesh(md.name.clone(), md.clone());
                            remy_parts.push((key, md));
                        }
                        ctx.logger.info(
                            "Animation",
                            format!(
                                "Loaded player rig: {} parts, {} bones, {} clips",
                                remy_parts.len(),
                                skel.bones.len(),
                                remy_clips.len()
                            ),
                        );
                        remy_skel = Some(skel);
                        remy_sm = Some(sm);
                    }
                }
            }
        }

        // 7. Load Animated Zombie Enemy Rigs (`BP_ZombieEnemy_*`) if present in the packaged scene
        let zombie_dir = Self::resolve_zombie_dir(&base_dir);
        let mut zombies = Vec::new();
        if let Some(ref zdir) = zombie_dir {
            let zombie_roots: Vec<EntityId> = {
                let w = ctx.world.read();
                let mut roots = w
                    .entities
                    .values()
                    .filter(|e| {
                        e.class_name == "BP_ZombieEnemy" || e.name.starts_with("BP_ZombieEnemy")
                    })
                    .collect::<Vec<_>>();
                roots.sort_unstable_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
                roots.into_iter().map(|entity| entity.id).collect()
            };
            if !zombie_roots.is_empty() {
                if let Ok(bundle) = import_gltf(&zdir.join("Zombie.glb")) {
                    // Register Zombie materials with relative Albedo/Normal texture paths
                    {
                        let mut mats = ctx.materials.write();
                        for mut m in bundle.materials {
                            let safe_mat: String = m
                                .name
                                .chars()
                                .map(|c| {
                                    if c.is_alphanumeric() || c == '_' || c == '-' {
                                        c
                                    } else {
                                        '_'
                                    }
                                })
                                .collect();
                            let alb = zdir.join(format!("Zombie_{}_Albedo.png", safe_mat));
                            let norm = zdir.join(format!("Zombie_{}_Normal.png", safe_mat));
                            if alb.exists() {
                                m.albedo_texture = Some(alb.to_string_lossy().to_string());
                                m.base_color = [1.0, 1.0, 1.0, 1.0];
                            }
                            if norm.exists() {
                                m.normal_texture = Some(norm.to_string_lossy().to_string());
                            }
                            mats.insert(m);
                        }
                    }

                    if let Some(skel) = bundle.skeletons.into_iter().next() {
                        let mut base_clips = BTreeMap::new();
                        for (fname, canonical, looping) in [
                            ("ZombieIdle.glb", "Idle", true),
                            ("ZombieWalk.glb", "Walk", true),
                            ("ZombieAttack.glb", "Attack", false),
                            ("ZombieDeath.glb", "Death", false),
                        ] {
                            let cp = zdir.join(fname);
                            if cp.exists() {
                                if let Ok(extra) = import_gltf_animations_for_skeleton(&cp, &skel) {
                                    if let Some(mut clip) = extra.into_iter().next() {
                                        clip.name = canonical.into();
                                        clip.looping = looping;
                                        base_clips.insert(canonical.to_string(), clip);
                                    }
                                }
                            }
                        }
                        for c in bundle.animations {
                            base_clips.entry(c.name.clone()).or_insert(c);
                        }

                        for (z_idx, root_id) in zombie_roots.into_iter().enumerate() {
                            let (visual_entities, child_mesh_keys): (Vec<_>, Vec<_>) = {
                                let w = ctx.world.read();
                                w.entities
                                    .values()
                                    .filter(|e| e.parent == Some(root_id))
                                    .filter_map(|e| Some((e.id, e.mesh.clone()?)))
                                    .unzip()
                            };
                            let mut parts = Vec::new();
                            let mut reg = ctx.asset_registry.write();
                            for base_md in &bundle.meshes {
                                // Match child's exact mesh_id (e.g. `Zombie_1_<mesh.name>`)
                                let matched_key = child_mesh_keys
                                    .iter()
                                    .find(|k| k.ends_with(&base_md.name))
                                    .cloned()
                                    .unwrap_or_else(|| {
                                        format!("Zombie_{}_{}", z_idx + 1, base_md.name)
                                    });
                                reg.register_mutable_mesh(matched_key.clone(), base_md.clone());
                                parts.push((matched_key, base_md.clone()));
                            }
                            let (z_name, z_spawn, crowd_active) = {
                                let w = ctx.world.read();
                                w.get(root_id)
                                    .map(|e| (e.name.clone(), e.transform.position, e.active))
                                    .unwrap_or_else(|| {
                                        (
                                            format!("BP_ZombieEnemy_{:02}", z_idx + 1),
                                            Vec3::ZERO,
                                            true,
                                        )
                                    })
                            };
                            zombies.push(RuntimeZombie {
                                entity_id: root_id,
                                display_name: z_name,
                                parts,
                                skel: skel.clone(),
                                clips: base_clips.clone(),
                                anim_time: (z_idx as f32) * 0.7,
                                death_time: 0.0,
                                walk_speed: 1.25,
                                aggro_range: 11.0,
                                hp: 100.0,
                                max_hp: 100.0,
                                alive: true,
                                spawn_pos: z_spawn,
                                attack_cooldown: 0.6,
                                crowd_active,
                                visual_entities,
                                animation_lod: config.animation_lod_strides.map(|_| {
                                    engine_animation::lod_scheduler::CharacterAnimLodCache::new(
                                        &skel,
                                        z_idx as u32,
                                    )
                                }),
                                previous_visual_state: None,
                            });
                        }
                        ctx.logger.info(
                            "Runtime",
                            format!("Loaded {} animated Zombie enemy unit(s)", zombies.len()),
                        );
                    }
                }
            }
        }

        let last_synced_entity_count = ctx.world.read().entities.len();
        let mut niagara = NiagaraSystem::new();
        engine_render::niagara::interop::load_project_systems(
            &mut niagara.vfx,
            &base_dir.join("Content"),
            &ctx.logger,
        );
        let city = RuntimeCity::open(&base_dir).unwrap_or_else(|error| {
            ctx.logger.warn(
                "CityStreaming",
                format!("Could not open packaged city: {error}"),
            );
            None
        });
        if let Some(city) = &city {
            ctx.logger.info(
                "CityStreaming",
                format!(
                    "Indexed {} packaged city tiles",
                    city.manager.indexed_tiles.len()
                ),
            );
        }
        let action_rpg = if base_dir.join("Content").join("Data").join("abilities.json").exists() {
            let s = engine_gameplay::action_rpg_runtime::ActionRpgSession::load_from_project_dir(&base_dir);
            ctx.logger.info(
                "ActionRPG",
                format!(
                    "Loaded Action RPG session '{}' ({}, {} enemies, {} pickups)",
                    s.project_name,
                    s.zone_name,
                    s.enemies.len(),
                    s.pickups.len()
                ),
            );
            Some(s)
        } else {
            None
        };
        let game = Self {
            city,
            window: None,
            renderer: None,
            egui_ctx: egui::Context::default(),
            egui_events: Vec::new(),
            base_dir,
            ctx,
            config,
            #[cfg(feature = "plugin_prerendered_bg")]
            prerendered_bg,
            plugins,
            physics,
            fracture_queue,
            impact_vfx_queue,
            game_session: engine_gameplay::session::GameSession::new(
                engine_gameplay::session::SessionMode::Standalone,
            ),
            niagara,
            blueprints,
            vfx_commands,
            last_synced_entity_count,
            hud,
            has_survival_inventory,
            inventory_open: false,
            action_rpg,
            dragon_input: engine_core::dragon_input::DragonInput::new(),
            tick_ctrl: engine_core::lifecycle::EngineTickController::default(),
            action_rpg_rtx: false,
            #[cfg(feature = "plugin_survival_horror")]
            remake_inventory: RemakeInventory::default(),
            player_hp: 100.0,
            horror_pistol_equipped: false,
            horror_ammo: 15,
            shoot_anim_timer: 0.0,
            shoot_anim_elapsed: 0.0,
            muzzle_flash_timer: 0.0,
            damage_flash_timer: 0.0,
            footstep_timer: 0.0,
            pistol_muzzle_pos: None,
            pistol_muzzle_dir: None,
            spawn_pos,
            spawn_yaw,
            toast: None,
            player_ctrl,
            remy_skel,
            remy_sm,
            remy_clips,
            remy_morph_tracks,
            remy_parts,
            remy_dir,
            zombie_dir,
            zombies,
            metasound_patches,
            audio,
            camera: Camera::default(),
            capture: None,
            keys: HashSet::new(),
            window_focused: true,
            mouse_down: false,
            last_mouse: None,
            last_frame: Instant::now(),
            elapsed: 0.0,
        };
        if game.has_survival_inventory {
            game.ensure_pistol_entity();
        }
        game
    }
}

impl ApplicationHandler for StandaloneGame {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_none() {
            let title = if self.config.game_title.trim().is_empty() {
                format!(
                    "{} — Standalone Vulkan 1.3 Game",
                    self.ctx.world.read().level_name
                )
            } else {
                format!("{} v{}", self.config.game_title, self.config.version)
            };
            let mut attrs = Window::default_attributes()
                .with_title(title)
                .with_active(self.capture.is_none())
                .with_resizable(self.config.resizable)
                .with_inner_size(PhysicalSize::new(
                    self.config.window_width.max(1),
                    self.config.window_height.max(1),
                ));
            if self.config.fullscreen {
                attrs = attrs.with_fullscreen(Some(Fullscreen::Borderless(None)));
            }
            if let Some(ref icon_name) = self.config.icon_file {
                let icon_path = self.base_dir.join(icon_name);
                if let Ok(img) = image::open(&icon_path) {
                    let rgba = img
                        .resize_exact(64, 64, image::imageops::FilterType::Lanczos3)
                        .to_rgba8();
                    let (w, h) = rgba.dimensions();
                    if let Ok(icon) = Icon::from_rgba(rgba.into_raw(), w, h) {
                        attrs = attrs.with_window_icon(Some(icon));
                    }
                }
            }
            let win = Arc::new(event_loop.create_window(attrs).expect("create_window"));
            let s = win.inner_size();
            let mut renderer = VulkanRenderer::new_with_pacing(
                win.as_ref(),
                s.width,
                s.height,
                self.config.frame_pacing.clone(),
            )
            .expect("Failed to init Vulkan 1.3 Runtime");
            renderer
                .settings
                .apply_engine_video_settings(&self.config.engine_settings);
            if std::env::var_os("RDE_RUNTIME_RTX").is_some_and(|value| value == "1") {
                use engine_render::vulkan_renderer::rtx_production::{
                    RayBudgetPreset, RtxProductionMode,
                };
                if renderer.rt_hw_enabled {
                    renderer.settings.rtx_production_mode = RtxProductionMode::HybridRtxRealtime;
                    renderer.settings.rtx_ray_budget = RayBudgetPreset::Balanced;
                    renderer.settings.rt_enabled = true;
                } else {
                    self.ctx.logger.warn(
                        "Runtime",
                        "RDE_RUNTIME_RTX ignored: ray query backend unavailable",
                    );
                }
            }

            // Batch-upload PBR textures (Remy, Zombie, and any packaged Material textures)
            let mut pbr_batch: Vec<engine_render::vulkan_renderer::MaterialPbrBatchItem> =
                Vec::new();
            {
                let mut mats = self.ctx.materials.write();
                let mat_names: Vec<String> =
                    mats.list().into_iter().map(|m| m.name.clone()).collect();
                for mname in mat_names {
                    // 1) Remy diffuse + normal maps
                    if let Some(ref rdir) = self.remy_dir {
                        let lower = mname.to_lowercase();
                        let prefix = match lower.as_str() {
                            "bodymat" | "remy_body_mat" => Some("Remy_Body"),
                            "topmat" | "remy_top_mat" => Some("Remy_Top"),
                            "bottommat" | "remy_bottom_mat" => Some("Remy_Bottom"),
                            "shoesmat" | "remy_shoes_mat" => Some("Remy_Shoes"),
                            "hairmat" | "remy_hair_mat" => Some("Remy_Hair"),
                            _ => None,
                        };
                        if let Some(pref) = prefix {
                            let diff = rdir.join(format!("{}_Diffuse.png", pref));
                            let norm = rdir.join(format!("{}_Normal.png", pref));
                            let alb_opt = diff.exists().then_some(diff);
                            let norm_opt = norm.exists().then_some(norm);
                            if alb_opt.is_some() || norm_opt.is_some() {
                                if let Some(mat) = mats.get_mut(&mname) {
                                    if let Some(ref p) = alb_opt {
                                        mat.albedo_texture = Some(p.to_string_lossy().to_string());
                                    }
                                    if let Some(ref p) = norm_opt {
                                        mat.normal_texture = Some(p.to_string_lossy().to_string());
                                    }
                                }
                                let mat = mats.get(&mname).expect("material exists in the batch");
                                pbr_batch.push((
                                    mname,
                                    alb_opt,
                                    norm_opt,
                                    mat.metallic_roughness_texture.as_ref().map(PathBuf::from),
                                    mat.emissive_texture.as_ref().map(PathBuf::from),
                                    engine_render::vulkan_renderer::alpha_coverage_cutoff(mat),
                                    mat.linear_color_factors,
                                    mat.texture_samplers,
                                ));
                                continue;
                            }
                        }
                    }

                    // 2) Packaged PBR materials and legacy Zombie texture names.
                    if let Some(mat) = mats.get(&mname) {
                        let resolve_tex = |opt: &Option<String>| -> Option<PathBuf> {
                            let s = opt.as_deref()?;
                            let p = PathBuf::from(s);
                            if p.exists() {
                                return Some(p);
                            }
                            let rel = self.base_dir.join(s);
                            if rel.exists() {
                                return Some(rel);
                            }
                            None
                        };
                        let mut alb_opt = resolve_tex(&mat.albedo_texture);
                        let mut norm_opt = resolve_tex(&mat.normal_texture);
                        if alb_opt.is_none() {
                            if let Some(ref zdir) = self.zombie_dir {
                                let safe_mat: String = mname
                                    .chars()
                                    .map(|c| {
                                        if c.is_alphanumeric() || c == '_' || c == '-' {
                                            c
                                        } else {
                                            '_'
                                        }
                                    })
                                    .collect();
                                let z_alb = zdir.join(format!("Zombie_{}_Albedo.png", safe_mat));
                                let z_norm = zdir.join(format!("Zombie_{}_Normal.png", safe_mat));
                                if z_alb.exists() {
                                    alb_opt = Some(z_alb);
                                }
                                if z_norm.exists() {
                                    norm_opt = Some(z_norm);
                                }
                            }
                        }
                        let mr_opt = resolve_tex(&mat.metallic_roughness_texture);
                        let emissive_opt = resolve_tex(&mat.emissive_texture);
                        if [
                            alb_opt.as_ref(),
                            norm_opt.as_ref(),
                            mr_opt.as_ref(),
                            emissive_opt.as_ref(),
                        ]
                        .into_iter()
                        .any(|map| map.is_some())
                        {
                            pbr_batch.push((
                                mname,
                                alb_opt,
                                norm_opt,
                                mr_opt,
                                emissive_opt,
                                engine_render::vulkan_renderer::alpha_coverage_cutoff(mat),
                                mat.linear_color_factors,
                                mat.texture_samplers,
                            ));
                        }
                    }
                }
            }
            renderer.queue_scene_material_maps(pbr_batch, Some(&self.base_dir));

            // Enable pre-rendered backgrounds and load the initial camera plate if present.
            #[cfg(feature = "plugin_prerendered_bg")]
            if self.prerendered_bg.enabled {
                renderer.prerendered_mode = true;
                if let Some(zone) = self
                    .prerendered_bg
                    .active_zone()
                    .or_else(|| self.prerendered_bg.zones.first())
                {
                    let plate = self.base_dir.join(&zone.background_plate_path);
                    let depth = zone.depth_mask_path.as_ref().map(|d| self.base_dir.join(d));
                    if plate.exists() {
                        let _ = renderer.load_prerendered_plate(&plate, depth.as_deref());
                    }
                    self.camera.position = zone.camera_pos;
                    self.camera.target = zone.camera_target;
                    self.camera.fov_degrees = zone.fov_degrees;
                }
            }

            if self.config.lock_cursor {
                let _ = win
                    .set_cursor_grab(CursorGrabMode::Locked)
                    .or_else(|_| win.set_cursor_grab(CursorGrabMode::Confined));
                win.set_cursor_visible(false);
            }
            win.request_redraw();
            self.window = Some(win);
            self.renderer = Some(renderer);
        }
    }

    fn device_event(
        &mut self,
        _event_loop: &ActiveEventLoop,
        _device_id: DeviceId,
        event: DeviceEvent,
    ) {
        if self.inventory_open {
            return;
        }
        if let DeviceEvent::MouseMotion { delta: (dx, dy) } = event {
            self.player_ctrl.look(dx as f32, dy as f32);
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => {
                if let Some(capture) = self.capture.as_mut() {
                    capture.interruption = Some("window close requested");
                }
                self.plugins.unload_all(&self.ctx);
                event_loop.exit();
            }
            WindowEvent::Focused(focused) => {
                self.window_focused = focused;
            }
            WindowEvent::Resized(size) => {
                if let Some(r) = self.renderer.as_mut() {
                    let _ = r.resize(size.width, size.height);
                }
            }
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        physical_key: PhysicalKey::Code(code),
                        state,
                        repeat,
                        ..
                    },
                ..
            } => {
                if state == ElementState::Pressed {
                    self.keys.insert(code);
                    let key_str = format!("{:?}", code);
                    let short = key_str.strip_prefix("Key").unwrap_or(&key_str);
                    self.blueprints
                        .dispatch_hook(&format!("Input:{}", short), &self.ctx);
                    if code == KeyCode::F11 {
                        self.config.fullscreen = !self.config.fullscreen;
                        if let Some(w) = self.window.as_ref() {
                            w.set_fullscreen(if self.config.fullscreen {
                                Some(Fullscreen::Borderless(None))
                            } else {
                                None
                            });
                        }
                    }
                    if code == KeyCode::F6 && !repeat && !self.config.crowd_density_steps.is_empty()
                    {
                        let current = self.zombies.iter().filter(|z| z.crowd_active).count();
                        let candidates = self
                            .config
                            .crowd_density_steps
                            .iter()
                            .copied()
                            .filter(|&count| count <= self.zombies.len());
                        if let Some(count) = candidates
                            .clone()
                            .filter(|&count| count > current)
                            .min()
                            .or_else(|| candidates.min())
                        {
                            {
                                let mut world = self.ctx.world.write();
                                for (index, zombie) in self.zombies.iter_mut().enumerate() {
                                    let active = index < count;
                                    if zombie.crowd_active != active {
                                        zombie.crowd_active = active;
                                        zombie.previous_visual_state = None;
                                        if let Some(entity) = world.get_mut(zombie.entity_id) {
                                            entity.active = active;
                                        }
                                        for &id in &zombie.visual_entities {
                                            if let Some(entity) = world.get_mut(id) {
                                                entity.active = active;
                                            }
                                        }
                                    }
                                }
                            }
                            self.show_toast(&format!("NPC attivi: {count}"));
                        }
                    }
                    if (code == KeyCode::Tab || code == KeyCode::KeyI)
                        && self.has_survival_inventory
                        && self.player_hp > 0.0
                    {
                        self.inventory_open = !self.inventory_open;
                        self.play_ui_click_sfx();
                        if let Some(w) = self.window.as_ref() {
                            if self.inventory_open {
                                let _ = w.set_cursor_grab(CursorGrabMode::None);
                                w.set_cursor_visible(true);
                            } else if self.config.lock_cursor {
                                let _ = w
                                    .set_cursor_grab(CursorGrabMode::Locked)
                                    .or_else(|_| w.set_cursor_grab(CursorGrabMode::Confined));
                                w.set_cursor_visible(false);
                            }
                        }
                    }
                    if !self.inventory_open {
                        if code == KeyCode::KeyF {
                            self.fire_pistol();
                        } else if code == KeyCode::KeyR {
                            self.reload_or_restart();
                        }
                    }
                    if self.inventory_open {
                        let egui_k = match code {
                            KeyCode::ArrowUp => Some(egui::Key::ArrowUp),
                            KeyCode::ArrowDown => Some(egui::Key::ArrowDown),
                            KeyCode::ArrowLeft => Some(egui::Key::ArrowLeft),
                            KeyCode::ArrowRight => Some(egui::Key::ArrowRight),
                            KeyCode::Enter => Some(egui::Key::Enter),
                            KeyCode::Space => Some(egui::Key::Space),
                            KeyCode::Backspace => Some(egui::Key::Backspace),
                            _ => None,
                        };
                        if let Some(k) = egui_k {
                            self.egui_events.push(egui::Event::Key {
                                key: k,
                                physical_key: Some(k),
                                pressed: true,
                                repeat: false,
                                modifiers: egui::Modifiers::NONE,
                            });
                        }
                    }
                    if code == KeyCode::Escape {
                        if self.inventory_open {
                            self.inventory_open = false;
                            if let Some(w) = self.window.as_ref() {
                                if self.config.lock_cursor {
                                    let _ = w
                                        .set_cursor_grab(CursorGrabMode::Locked)
                                        .or_else(|_| w.set_cursor_grab(CursorGrabMode::Confined));
                                    w.set_cursor_visible(false);
                                }
                            }
                        } else {
                            if let Some(capture) = self.capture.as_mut() {
                                capture.interruption = Some("Escape pressed");
                            }
                            self.plugins.unload_all(&self.ctx);
                            event_loop.exit();
                        }
                    }
                } else {
                    self.keys.remove(&code);
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                if button == MouseButton::Right {
                    self.mouse_down = state == ElementState::Pressed;
                    if !self.mouse_down {
                        self.last_mouse = None;
                    }
                }
                if button == MouseButton::Left
                    && state == ElementState::Pressed
                    && !self.inventory_open
                {
                    self.fire_pistol();
                }
                if self.inventory_open {
                    let ebtn = match button {
                        MouseButton::Left => Some(egui::PointerButton::Primary),
                        MouseButton::Right => Some(egui::PointerButton::Secondary),
                        MouseButton::Middle => Some(egui::PointerButton::Middle),
                        _ => None,
                    };
                    if let Some(btn) = ebtn {
                        let ppp = self
                            .window
                            .as_ref()
                            .map(|w| w.scale_factor() as f32)
                            .unwrap_or(1.0);
                        let pos = self
                            .last_mouse
                            .map(|(x, y)| egui::pos2(x as f32 / ppp, y as f32 / ppp))
                            .unwrap_or(egui::Pos2::ZERO);
                        self.egui_events.push(egui::Event::PointerButton {
                            pos,
                            button: btn,
                            pressed: state == ElementState::Pressed,
                            modifiers: egui::Modifiers::NONE,
                        });
                    }
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                if self.inventory_open {
                    let ppp = self
                        .window
                        .as_ref()
                        .map(|w| w.scale_factor() as f32)
                        .unwrap_or(1.0);
                    self.egui_events.push(egui::Event::PointerMoved(egui::pos2(
                        position.x as f32 / ppp,
                        position.y as f32 / ppp,
                    )));
                } else if let Some((lx, ly)) = self.last_mouse {
                    let dx = (position.x - lx) as f32;
                    let dy = (position.y - ly) as f32;
                    self.player_ctrl.look(dx, dy);
                    if self.mouse_down {
                        self.camera.orbit(dx * 0.008, dy * 0.008);
                    }
                }
                self.last_mouse = Some((position.x, position.y));
            }
            WindowEvent::RedrawRequested => {
                let now = Instant::now();
                let dt = (now - self.last_frame).as_secs_f32().clamp(0.0001, 0.05);
                self.last_frame = now;
                self.elapsed += dt;
                self.ctx.profiler.begin_frame();
                self.ctx.profiler.set_sim_dt_ms(dt as f64 * 1000.0);

                // 0. Tick combat & FX timers + camera shake decay
                if self.shoot_anim_timer > 0.0 {
                    self.shoot_anim_timer = (self.shoot_anim_timer - dt).max(0.0);
                    self.shoot_anim_elapsed += dt;
                }
                if self.muzzle_flash_timer > 0.0 {
                    self.muzzle_flash_timer = (self.muzzle_flash_timer - dt).max(0.0);
                    if self.muzzle_flash_timer <= 0.0 {
                        let mut w = self.ctx.world.write();
                        if let Some(fid) = w.find_by_name("MuzzleFlash_FX").map(|e| e.id) {
                            if let Some(fe) = w.get_mut(fid) {
                                fe.active = false;
                            }
                        }
                    }
                }
                if self.damage_flash_timer > 0.0 {
                    self.damage_flash_timer = (self.damage_flash_timer - dt).max(0.0);
                }

                // 1. Update Playable Remy Character (paused while Inventory is open or Dead)
                let (fwd, right) = if self.inventory_open || self.player_hp <= 0.0 {
                    (0.0, 0.0)
                } else {
                    (
                        (self.keys.contains(&KeyCode::KeyW) as i32
                            - self.keys.contains(&KeyCode::KeyS) as i32)
                            as f32,
                        (self.keys.contains(&KeyCode::KeyD) as i32
                            - self.keys.contains(&KeyCode::KeyA) as i32)
                            as f32,
                    )
                };
                let remy_id = self
                    .ctx
                    .world
                    .read()
                    .find_by_name("Remy_Player")
                    .map(|e| e.id);
                let viewer = if remy_id.is_some()
                    || self.config.engine_settings.camera_mode == GameplayCameraMode::FirstPerson
                {
                    self.player_ctrl.position
                } else {
                    self.camera.position
                };
                let city_has_collision = self.tick_city([viewer.x, viewer.z], dt);
                let mut player_pose = None;
                let is_first_person =
                    self.config.engine_settings.camera_mode == GameplayCameraMode::FirstPerson;
                if city_has_collision && (remy_id.is_some() || is_first_person) {
                    // Live-sync BP_ThirdPersonCharacter or BP_FirstPersonCharacter exposed variables into PlayerController
                    let bp_opt = self
                        .blueprints
                        .graphs
                        .get("BP_FirstPersonCharacter")
                        .or_else(|| self.blueprints.graphs.get("BP_ThirdPersonCharacter"));
                    if let Some(bp) = bp_opt {
                        let get_f32 = |n: &str| {
                            bp.var_defs
                                .iter()
                                .find(|v| v.name == n)
                                .and_then(|v| v.default_value.as_f64())
                                .map(|v| v as f32)
                        };
                        if let Some(v) = get_f32("WalkSpeed") {
                            self.player_ctrl.walk_speed = v.clamp(0.5, 30.0);
                        }
                        if let Some(v) = get_f32("SprintMultiplier") {
                            self.player_ctrl.sprint_multiplier = v.clamp(1.0, 5.0);
                        }
                        if let Some(v) = get_f32("JumpVelocity") {
                            self.player_ctrl.jump_speed = v.clamp(1.0, 25.0);
                        }
                        if let Some(v) = get_f32("Gravity") {
                            self.player_ctrl.gravity = v.clamp(-60.0, -1.0);
                        }
                        if let Some(v) = get_f32("CameraDistance") {
                            self.player_ctrl.cam_distance = v.clamp(2.0, 12.0);
                        }
                    }
                    let inp = PlayerInput {
                        forward: fwd,
                        right,
                        sprint: self.keys.contains(&KeyCode::ShiftLeft),
                        jump: self.keys.contains(&KeyCode::Space),
                    };
                    let prev_pos = self.player_ctrl.position;
                    let was_grounded = self.player_ctrl.grounded;
                    let has_rapier = self.physics.metrics().total_colliders > 0;
                    self.player_ctrl.use_flat_ground_clamp = !has_rapier;
                    let speed = self.player_ctrl.update(inp, dt, &mut self.camera);
                    // Resolve 3D capsule wall sliding & stair step-up via stateful Rapier sweep (or AABB fallback)
                    if has_rapier {
                        let res = self.physics.move_character_capsule_stateful(
                            prev_pos,
                            self.player_ctrl.position - prev_pos,
                            0.36,
                            1.78,
                            0.40,
                            46.0,
                            was_grounded,
                            dt,
                            remy_id,
                        );
                        if res.hit_ceiling && self.player_ctrl.velocity_y > 0.0 {
                            self.player_ctrl.velocity_y = 0.0;
                        }
                        self.player_ctrl
                            .apply_collision_result(res.position, res.grounded);
                    } else {
                        let obstacles =
                            engine_gameplay::collision::CharacterCollider::gather_world_obstacles(
                                &self.ctx.world.read(),
                                &self.ctx.asset_registry.read(),
                            );
                        let col = engine_gameplay::collision::CharacterCollider::default()
                            .resolve(self.player_ctrl.position, &obstacles);
                        self.player_ctrl
                            .apply_collision_result(col.position, col.grounded);
                    }
                    // Apply Pre-Rendered Multi-Zone Fixed Camera (only when official.prerendered_bg plugin is enabled!)
                    #[cfg(feature = "plugin_prerendered_bg")]
                    if self.plugins.is_enabled("official.prerendered_bg")
                        && self.prerendered_bg.enabled
                    {
                        if let Some((zone, switched)) = self
                            .prerendered_bg
                            .evaluate_player_position(self.player_ctrl.position, &self.ctx)
                        {
                            let (cam_pos, cam_target) = zone.evaluate_camera_pose(
                                self.player_ctrl.position,
                                self.camera.position,
                                self.camera.target,
                                dt,
                            );
                            self.camera.position = cam_pos;
                            self.camera.target = cam_target;
                            self.camera.fov_degrees = zone.fov_degrees;
                            let plate_rel = zone.background_plate_path.clone();
                            let depth_rel = zone.depth_mask_path.clone();
                            let title = zone.display_title.clone();
                            let lights_snap = zone.dynamic_lights.clone();
                            if switched {
                                let plate = self.base_dir.join(&plate_rel);
                                let depth = depth_rel.as_ref().map(|d| self.base_dir.join(d));
                                if let Some(r) = self.renderer.as_mut() {
                                    r.prerendered_mode = true;
                                    let _ = r.load_prerendered_plate(&plate, depth.as_deref());
                                }
                                self.show_toast(format!("🎬 {}", title));
                            }
                            let t_now = self.elapsed;
                            let mut w = self.ctx.world.write();
                            for dl in &lights_snap {
                                if dl.flicker_amount > 0.001 {
                                    let target_name = if dl.name.contains("Lantern") {
                                        "PointLight_Lantern"
                                    } else if dl.name.contains("Fireplace") {
                                        "PointLight_Fireplace"
                                    } else {
                                        dl.name.as_str()
                                    };
                                    if let Some(eid) = w.find_by_name(target_name).map(|e| e.id) {
                                        if let Some(e) = w.get_mut(eid) {
                                            if let Some(ref mut lc) = e.light {
                                                lc.intensity = dl.sampled_intensity(t_now);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    } else if self.config.engine_settings.camera_mode
                        == GameplayCameraMode::FixedCamera
                    {
                        self.camera.position = Vec3::new(3.8, 3.1, 6.2);
                        self.camera.target = self.player_ctrl.position + Vec3::new(0.0, 1.15, 0.0);
                        self.camera.fov_degrees = 46.0;
                    }
                    self.camera.update_shake(dt);

                    // Footstep audio while walking/running
                    if speed > 0.45
                        && self.player_ctrl.grounded
                        && !self.inventory_open
                        && self.player_hp > 0.0
                    {
                        let sprinting = speed > 5.2;
                        let step_interval = if sprinting { 0.34 } else { 0.50 };
                        self.footstep_timer += dt;
                        if self.footstep_timer >= step_interval {
                            self.footstep_timer = 0.0;
                            self.play_footstep_sfx(sprinting);
                        }
                    } else {
                        self.footstep_timer = 0.0;
                    }

                    if let Some(rid) = remy_id {
                        if let Some(e) = self.ctx.world.write().get_mut(rid) {
                            e.transform.position = self.player_ctrl.position;
                            e.transform.rotation = Quat::from_rotation_y(self.player_ctrl.yaw);
                        }
                        if let (Some(skel), Some(sm)) =
                            (self.remy_skel.as_ref(), self.remy_sm.as_mut())
                        {
                            let target_state = if self.shoot_anim_timer > 0.0
                                && self.remy_clips.contains_key("Shooting")
                            {
                                "Shooting"
                            } else if !self.player_ctrl.grounded
                                && self.player_ctrl.velocity_y < -1.5
                                && self.remy_clips.contains_key("Fall")
                            {
                                "Fall"
                            } else if !self.player_ctrl.grounded
                                && self.remy_clips.contains_key("Jump")
                            {
                                "Jump"
                            } else if self.horror_pistol_equipped
                                && self.mouse_down
                                && self.remy_clips.contains_key("PistolIdle")
                            {
                                "PistolIdle"
                            } else if speed > 5.2 && self.remy_clips.contains_key("Run") {
                                "Run"
                            } else if speed > 0.15 {
                                "Walk"
                            } else {
                                "Idle"
                            };
                            if self.remy_clips.contains_key(target_state) {
                                sm.state_clips
                                    .entry(target_state.into())
                                    .or_insert_with(|| target_state.into());
                                sm.transition_to(target_state, 0.14, 0.0);
                            }
                            if let Some(clip) = self
                                .remy_clips
                                .get(&sm.current_state)
                                .or_else(|| self.remy_clips.values().next())
                            {
                                sm.current_time += dt;
                                let sample_t = if clip.looping && clip.duration > 0.0 {
                                    sm.current_time % clip.duration
                                } else {
                                    sm.current_time.min(clip.duration.max(0.0))
                                };
                                let mut pose = Vec::with_capacity(skel.bones.len());
                                clip.sample_pose_into(sample_t, skel, &mut pose);
                                let morph_tracks = self.remy_morph_tracks.get(&clip.name);
                                let mut morph_blend = None;
                                if let Some(ref prev_st) = sm.blend_from_state {
                                    sm.blend_elapsed += dt;
                                    let alpha = (sm.blend_elapsed / sm.blend_duration.max(0.01))
                                        .clamp(0.0, 1.0);
                                    if alpha < 1.0 {
                                        if let Some(pclip) = self.remy_clips.get(prev_st) {
                                            let pt = if pclip.looping && pclip.duration > 0.0 {
                                                (sm.blend_from_time + sm.blend_elapsed)
                                                    % pclip.duration
                                            } else {
                                                (sm.blend_from_time + sm.blend_elapsed)
                                                    .min(pclip.duration)
                                            };
                                            let mut p_from = Vec::with_capacity(skel.bones.len());
                                            pclip.sample_pose_into(pt, skel, &mut p_from);
                                            morph_blend = Some((
                                                self.remy_morph_tracks.get(&pclip.name),
                                                pt,
                                                alpha,
                                            ));
                                            for (dst, src) in pose.iter_mut().zip(p_from.iter()) {
                                                *dst = src.lerp(*dst, alpha);
                                            }
                                        }
                                    } else {
                                        sm.blend_from_state = None;
                                    }
                                }
                                engine_animation::root_motion::lock_root_bone_in_place(
                                    skel,
                                    &mut pose,
                                    true,
                                    !self.player_ctrl.grounded,
                                );
                                let skin_mats = skel.compute_skin_matrices(&pose);
                                if let Some(r) = self.renderer.as_mut() {
                                    // The draw binds each part's mutable vertex buffer, just like the editor.
                                    let mut posed_parts = 0;
                                    let mut morph_animated_parts = 0;
                                    let mut morphs = Vec::new();
                                    let mut previous_morphs = Vec::new();
                                    for (name, mesh) in &self.remy_parts {
                                        morphs.clear();
                                        morphs.extend_from_slice(&mesh.default_morph_weights);
                                        let track =
                                            morph_tracks.and_then(|tracks| tracks.get(&mesh.name));
                                        let mut track_used = track.is_some();
                                        if let Some(track) = track {
                                            track.sample_into(sample_t, &mut morphs);
                                        }
                                        if let Some((tracks, time, alpha)) = morph_blend {
                                            let previous =
                                                tracks.and_then(|tracks| tracks.get(&mesh.name));
                                            track_used |= previous.is_some();
                                            previous_morphs.clear();
                                            previous_morphs
                                                .extend_from_slice(&mesh.default_morph_weights);
                                            if let Some(track) = previous {
                                                track.sample_into(time, &mut previous_morphs);
                                            }
                                            if track_used {
                                                morphs.resize(mesh.morph_targets.len(), 0.0);
                                                previous_morphs
                                                    .resize(mesh.morph_targets.len(), 0.0);
                                                for (value, prev) in
                                                    morphs.iter_mut().zip(&previous_morphs)
                                                {
                                                    *value = prev * (1.0 - alpha) + *value * alpha;
                                                }
                                            }
                                        }
                                        if r.queue_skin_pose_with_morphs(
                                            name, mesh, &skin_mats, &morphs,
                                        ) {
                                            posed_parts += 1;
                                            morph_animated_parts += usize::from(track_used);
                                        }
                                    }
                                    if let Some(capture) = self.capture.as_mut() {
                                        capture.posed_player_parts = posed_parts;
                                        capture.morph_animated_parts = morph_animated_parts;
                                    }
                                }
                                player_pose = Some(pose);
                            }
                        }
                        if let Some(pose) = &player_pose {
                            self.update_attached_pistol_socket(pose);
                        }
                    }
                } else {
                    self.camera.fly_move(fwd, right, 0.0, dt * 8.0);
                }

                // 1b. Update Animated Zombie Enemies (Chase AI, Bite Damage & Death Animation)
                let mut total_bite_dmg = 0.0_f32;
                if !self.zombies.is_empty() && !self.inventory_open {
                    let player_pos = self.player_ctrl.position;
                    let player_alive = self.player_hp > 0.0;
                    for z in &mut self.zombies {
                        if !z.crowd_active {
                            continue;
                        }
                        if !z.alive {
                            // Play ZombieDeath once and hold final fallen pose
                            z.death_time += dt;
                            if let Some(clip) = z.clips.get("Death") {
                                let norm_t =
                                    (z.death_time / clip.duration.max(0.1)).clamp(0.0, 0.99);
                                let pose = sample_clip_normalized(Some(clip), norm_t, &z.skel);
                                let skin_mats = z.skel.compute_skin_matrices(&pose);
                                if let Some(r) = self.renderer.as_mut() {
                                    for (mname, base_md) in &z.parts {
                                        r.queue_skin_pose(mname, base_md, &skin_mats);
                                    }
                                }
                            }
                            continue;
                        }

                        z.anim_time += dt;
                        z.attack_cooldown = (z.attack_cooldown - dt).max(0.0);
                        let mut z_pos = {
                            self.ctx
                                .world
                                .read()
                                .get(z.entity_id)
                                .map(|e| e.transform.position)
                                .unwrap_or(Vec3::ZERO)
                        };
                        let to_player =
                            Vec3::new(player_pos.x - z_pos.x, 0.0, player_pos.z - z_pos.z);
                        let dist = to_player.length();
                        let mut moving = false;
                        if player_alive && dist > 1.35 && dist < z.aggro_range {
                            let dir = to_player / dist;
                            z_pos += dir * z.walk_speed * dt;
                            let yaw = dir.x.atan2(dir.z);
                            if let Some(e) = self.ctx.world.write().get_mut(z.entity_id) {
                                e.transform.position = z_pos;
                                e.transform.rotation = Quat::from_rotation_y(yaw);
                            }
                            moving = true;
                        } else if player_alive && dist <= 1.35 && dist > 0.01 {
                            let dir = to_player / dist;
                            let yaw = dir.x.atan2(dir.z);
                            if let Some(e) = self.ctx.world.write().get_mut(z.entity_id) {
                                e.transform.rotation = Quat::from_rotation_y(yaw);
                            }
                        }

                        // Deal bite damage to the player when in melee range!
                        if player_alive && dist <= 1.55 && z.attack_cooldown <= 0.0 {
                            total_bite_dmg += 18.0;
                            z.attack_cooldown = 1.35;
                        }

                        let clip_key =
                            if player_alive && dist <= 1.55 && z.clips.contains_key("Attack") {
                                "Attack"
                            } else if moving && z.clips.contains_key("Walk") {
                                "Walk"
                            } else {
                                "Idle"
                            };
                        if let Some(clip) =
                            z.clips.get(clip_key).or_else(|| z.clips.values().next())
                        {
                            if let Some(lod) = &mut z.animation_lod {
                                use engine_animation::lod_scheduler::AnimLodConfig;
                                let changed = z.previous_visual_state != Some(clip_key);
                                z.previous_visual_state = Some(clip_key);
                                if !lod.begin_visual_frame(
                                    &AnimLodConfig::default(),
                                    z_pos.distance(self.camera.position),
                                    self.config
                                        .animation_lod_strides
                                        .expect("LOD cache requires configured strides"),
                                    clip_key == "Attack" || dist <= 4.0,
                                    changed,
                                ) {
                                    continue;
                                }
                            }
                            let norm_t = (z.anim_time / clip.duration.max(0.1)).fract();
                            let pose = sample_clip_normalized(Some(clip), norm_t, &z.skel);
                            let skin_mats = z.skel.compute_skin_matrices(&pose);
                            if let Some(r) = self.renderer.as_mut() {
                                for (mname, base_md) in &z.parts {
                                    r.queue_skin_pose(mname, base_md, &skin_mats);
                                }
                            }
                        }
                    }
                }
                if total_bite_dmg > 0.0 && self.player_hp > 0.0 {
                    self.player_hp = (self.player_hp - total_bite_dmg).max(0.0);
                    self.damage_flash_timer = 0.45;
                    self.camera.shake_intensity = 0.18;
                    self.audio.play_surface_impact(PhysicalSurfaceType::Wood);
                    if self.player_hp <= 0.0 {
                        self.show_toast("SEI MORTO! Premi [R] per riprovare.");
                    } else {
                        self.show_toast(format!(
                            "Attacco Zombie! -{:.0} HP (HP: {:.0}/100)",
                            total_bite_dmg, self.player_hp
                        ));
                    }
                }

                // 2. Step Vehicles, Physics, Blueprints, Level Streaming & Enabled Plugins
                engine_gameplay::vehicle_hierarchy::step_world_vehicle_prefabs(
                    &mut self.ctx.world.write(),
                    dt,
                );
                self.physics.step(&self.ctx, dt);
                self.process_impact_vfx_events();
                self.game_session.step_after_physics(
                    &self.ctx,
                    &mut self.physics,
                    &self.fracture_queue,
                    dt,
                );
                self.blueprints.tick_all(dt, &self.ctx);
                self.plugins.update_all(&self.ctx, dt);
                let collision_dirty = !self
                    .ctx
                    .changes
                    .write()
                    .drain_subsystem(engine_core::command::DirtyFlags::COLLISION)
                    .is_empty();
                let entity_count = self.ctx.world.read().entities.len();
                if collision_dirty || entity_count != self.last_synced_entity_count {
                    sync_runtime_scene_colliders(
                        &self.ctx,
                        &mut self.physics,
                        "runtime change-tracker",
                    );
                    self.last_synced_entity_count = entity_count;
                }
                apply_vfx_commands(
                    &self.vfx_commands,
                    &mut self.niagara,
                    &self.ctx,
                    self.camera.target,
                    self.player_ctrl.position,
                );
                let player_rig = remy_id
                    .zip(self.remy_skel.as_ref())
                    .zip(player_pose.as_deref())
                    .map(|((id, skeleton), pose)| (id, skeleton, pose));
                sync_vfx_attachments(&mut self.niagara, &self.ctx.world.read(), player_rig);
                self.niagara.update_with_camera(dt, self.camera.position);
                for (_, tag) in self.niagara.vfx.finished_instance_ids.drain(..) {
                    self.blueprints.dispatch_vfx_finished(&tag, dt, &self.ctx);
                }
                for event in self.niagara.vfx.exported_events.drain(..) {
                    self.blueprints.dispatch_vfx_collision(
                        &event.system_name,
                        &event.hook_name,
                        event.position,
                        event.velocity,
                        dt,
                        &self.ctx,
                    );
                }

                // 3. Render Live UMG HUD, Interactive Inventory (when survival_horror plugin compiled), Damage Flash, Toast & FPS Overlay
                #[cfg(feature = "plugin_survival_horror")]
                let mut inv_action = RemakeInventoryAction::None;
                #[cfg(feature = "plugin_survival_horror")]
                let mut inv_play_sfx = false;
                let was_inv_open = self.inventory_open;
                let zombie_map_pts: Vec<(Vec3, bool)> = if self.inventory_open {
                    let w = self.ctx.world.read();
                    self.zombies
                        .iter()
                        .filter_map(|z| w.get(z.entity_id).map(|e| (e.transform.position, z.alive)))
                        .collect()
                } else {
                    Vec::new()
                };
                let dmg_flash = self.damage_flash_timer;
                let toast_text = self
                    .toast
                    .as_ref()
                    .filter(|(_, at)| at.elapsed().as_secs_f32() < 3.0)
                    .map(|(m, _)| m.clone());
                let (prims, ppp, tex_delta) = if let Some(win) = &self.window {
                    let show_splash = self.config.enable_splash_screen
                        && self.elapsed < self.config.splash_duration_secs;
                    if show_splash
                        || dmg_flash > 0.0
                        || toast_text.is_some()
                        || self.player_hp <= 0.0
                        || self.hud.is_some()
                        || self.has_survival_inventory
                        || self.config.show_fps_overlay
                    {
                        let ppp = win.scale_factor() as f32;
                        let sz = win.inner_size();
                        let raw = egui::RawInput {
                            screen_rect: Some(egui::Rect::from_min_size(
                                egui::Pos2::ZERO,
                                egui::vec2(sz.width as f32 / ppp, sz.height as f32 / ppp),
                            )),
                            events: std::mem::take(&mut self.egui_events),
                            ..Default::default()
                        };
                        let fps = if dt > 0.0001 {
                            (1.0 / dt).round() as u32
                        } else {
                            0
                        };
                        let frame_ms = dt * 1000.0;
                        let show_fps = self.config.show_fps_overlay;
                        let splash_t = if self.config.splash_duration_secs > 0.01 {
                            (self.elapsed / self.config.splash_duration_secs).clamp(0.0, 1.0)
                        } else {
                            1.0
                        };
                        let splash_title = if self.config.game_title.trim().is_empty() {
                            "RedDragon Game".to_string()
                        } else {
                            self.config.game_title.clone()
                        };
                        let splash_ver = self.config.version.clone();
                        let splash_studio = self.config.company_name.clone();
                        let hud_opt = &self.hud;
                        let has_inv = self.has_survival_inventory;
                        let player_hp = self.player_hp;
                        let player_pos = self.player_ctrl.position;
                        let player_yaw = self.player_ctrl.yaw;
                        let pistol_eq = self.horror_pistol_equipped;
                        let ammo = self.horror_ammo;
                        let inv_open = self.inventory_open;
                        #[cfg(feature = "plugin_survival_horror")]
                        let inv_ref = &mut self.remake_inventory;
                        #[cfg(feature = "plugin_survival_horror")]
                        let runtime_content_dir = if self.base_dir.join("Content").is_dir() {
                            self.base_dir.join("Content")
                        } else {
                            self.base_dir.clone()
                        };
                        let out = self.egui_ctx.run(raw, |ui_ctx| {
                            let scr = ui_ctx.screen_rect();
                            if inv_open {
                                #[cfg(feature = "plugin_survival_horror")]
                                egui::Area::new(egui::Id::new("runtime_remake_inventory"))
                                    .fixed_pos(scr.min)
                                    .show(ui_ctx, |ui| {
                                        let (act, sfx) = remake_inventory::overlay::draw_remake_inventory_overlay(
                                            ui,
                                            scr,
                                            &runtime_content_dir,
                                            inv_ref,
                                            player_hp,
                                            player_pos,
                                            player_yaw,
                                            &zombie_map_pts,
                                            dt,
                                        );
                                        inv_action = act;
                                        inv_play_sfx = sfx;
                                    });
                                #[cfg(not(feature = "plugin_survival_horror"))]
                                let _ = (player_pos, player_yaw, &zombie_map_pts);
                            } else {
                                if let Some(hud) = hud_opt {
                                    let sx = (scr.width() / 1280.0).clamp(0.5, 2.5);
                                    let sy = (scr.height() / 720.0).clamp(0.5, 2.5);
                                    let to_col = |c: &engine_ui::UiColor| {
                                        egui::Color32::from_rgba_unmultiplied(
                                            (c.r * 255.0) as u8,
                                            (c.g * 255.0) as u8,
                                            (c.b * 255.0) as u8,
                                            (c.a * 255.0) as u8,
                                        )
                                    };
                                    let mut ordered: Vec<_> = hud.widgets.values().filter(|w| w.visible).collect();
                                    ordered.sort_by_key(|w| w.style.z_index);
                                    egui::Area::new(egui::Id::new("runtime_umg_hud"))
                                        .fixed_pos(scr.min)
                                        .show(ui_ctx, |ui| {
                                            let p = ui.painter();
                                            for w in ordered {
                                                let r = egui::Rect::from_min_size(
                                                    egui::pos2(scr.left() + w.rect.x * sx, scr.top() + w.rect.y * sy),
                                                    egui::vec2(w.rect.width * sx, w.rect.height * sy),
                                                );
                                                let rad = w.style.corner_radius.max(4.0);
                                                match &w.kind {
                                                    WidgetKind::Panel { title } => {
                                                        p.rect_filled(r, rad, to_col(&w.style.background));
                                                        p.rect_stroke(r, rad, egui::Stroke::new(1.0_f32, to_col(&w.style.border_color)));
                                                        if let Some(t) = title {
                                                            p.text(
                                                                egui::pos2(r.left() + 8.0, r.top() + 10.0),
                                                                egui::Align2::LEFT_CENTER,
                                                                t,
                                                                egui::FontId::proportional((12.0 * sy).clamp(10.0, 20.0)),
                                                                egui::Color32::WHITE,
                                                            );
                                                        }
                                                    }
                                                    WidgetKind::Text { content, font_size, color } => {
                                                        p.text(
                                                            r.left_center(),
                                                            egui::Align2::LEFT_CENTER,
                                                            content,
                                                            egui::FontId::proportional((*font_size * sy).clamp(10.0, 42.0)),
                                                            to_col(color),
                                                        );
                                                    }
                                                    WidgetKind::ProgressBar { value, min, max, fill_color, show_label } => {
                                                        let frac = ((*value - *min) / (*max - *min).max(0.0001)).clamp(0.0, 1.0);
                                                        p.rect_filled(r, 4.0, egui::Color32::from_rgba_unmultiplied(16, 20, 28, 210));
                                                        let fill_r = egui::Rect::from_min_size(
                                                            r.min,
                                                            egui::vec2(r.width() * frac, r.height()),
                                                        );
                                                        p.rect_filled(fill_r, 4.0, to_col(fill_color));
                                                        p.rect_stroke(r, 4.0, egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(55, 65, 82)));
                                                        if *show_label {
                                                            p.text(
                                                                r.center(),
                                                                egui::Align2::CENTER_CENTER,
                                                                format!("{} {:.0}/{:.0}", w.name, value, max),
                                                                egui::FontId::proportional((12.0 * sy).clamp(10.0, 20.0)),
                                                                egui::Color32::WHITE,
                                                            );
                                                        }
                                                    }
                                                    WidgetKind::Button { label, .. } => {
                                                        p.rect_filled(r, 5.0, to_col(&w.style.background));
                                                        p.rect_stroke(r, 5.0, egui::Stroke::new(1.2_f32, egui::Color32::from_rgb(78, 128, 196)));
                                                        p.text(
                                                            r.center(),
                                                            egui::Align2::CENTER_CENTER,
                                                            label,
                                                            egui::FontId::proportional((12.5 * sy).clamp(10.0, 22.0)),
                                                            egui::Color32::WHITE,
                                                        );
                                                    }
                                                    WidgetKind::Image { tint, .. } => {
                                                        p.rect_filled(r, 3.0, to_col(tint));
                                                    }
                                                    _ => {}
                                                }
                                            }
                                        });
                                }
                                // Mandato 49 — Live Data-Driven Action RPG HUD (Palermo / MetallariVsTruzzi)
                                if let Some(ref mut arpg) = self.action_rpg {
                                    let plan = self.tick_ctrl.advance(dt);
                                    if self.inventory_open || arpg.active_dialogue.is_some() {
                                        self.dragon_input.push_context(engine_core::dragon_input::InputContextKind::Ui);
                                    } else {
                                        self.dragon_input.pop_context(engine_core::dragon_input::InputContextKind::Ui);
                                    }
                                    let mut mx = 0.0f32;
                                    let mut mz = 0.0f32;
                                    if self.keys.contains(&KeyCode::KeyA) { mx -= 1.0; }
                                    if self.keys.contains(&KeyCode::KeyD) { mx += 1.0; }
                                    if self.keys.contains(&KeyCode::KeyW) { mz -= 1.0; }
                                    if self.keys.contains(&KeyCode::KeyS) { mz += 1.0; }
                                    self.dragon_input.set_axis_2d("Move", [mx, mz]);
                                    if self.keys.contains(&KeyCode::KeyJ) {
                                        self.dragon_input.set_action("Attack", engine_core::dragon_input::ActionTriggerState::Pressed, 0.12);
                                    }
                                    if self.keys.contains(&KeyCode::KeyK) {
                                        self.dragon_input.set_action("HeavyAttack", engine_core::dragon_input::ActionTriggerState::Pressed, 0.12);
                                    }
                                    if self.keys.contains(&KeyCode::KeyE) {
                                        self.dragon_input.set_action("Interact", engine_core::dragon_input::ActionTriggerState::Pressed, 0.12);
                                    }
                                    if self.keys.contains(&KeyCode::F5) {
                                        let _ = arpg.save_atomic(&self.base_dir.join("Saves").join("quicksave.json"));
                                    }
                                    if self.keys.contains(&KeyCode::Digit1) { arpg.trigger_ability(0); }
                                    if self.keys.contains(&KeyCode::Digit2) { arpg.trigger_ability(1); }
                                    if self.keys.contains(&KeyCode::Digit3) { arpg.trigger_ability(2); }
                                    if self.keys.contains(&KeyCode::Digit4) { arpg.trigger_ability(3); }
                                    if self.keys.contains(&KeyCode::Tab) { arpg.cycle_lock_on(); }
                                    for _ in 0..plan.fixed_steps {
                                        arpg.step_fixed(&mut self.dragon_input, plan.fixed_dt);
                                    }

                                    // Top-Left: Metal Anime Protagonist HUD (Red HP + 5 Electric-Blue Energy Segments + Zone/Quest)
                                    egui::Area::new(egui::Id::new("runtime_arpg_quest"))
                                        .fixed_pos(egui::pos2(scr.left() + 14.0, scr.top() + 14.0))
                                        .show(ui_ctx, |ui| {
                                            egui::Frame::none()
                                                .fill(egui::Color32::from_rgba_unmultiplied(10, 10, 16, 225))
                                                .stroke(egui::Stroke::new(1.5_f32, egui::Color32::from_rgb(165, 55, 240)))
                                                .inner_margin(egui::Margin::symmetric(12.0, 8.0))
                                                .rounding(egui::Rounding::same(4.0))
                                                .show(ui, |ui| {
                                                    ui.set_min_width(270.0);
                                                    let hp_f = (arpg.health / arpg.max_health.max(1.0)).clamp(0.0, 1.0);
                                                    ui.add(egui::ProgressBar::new(hp_f).fill(egui::Color32::from_rgb(230, 35, 45)).text(format!("HP {:.0}/{:.0}", arpg.health, arpg.max_health)));
                                                    ui.add_space(4.0);
                                                    // 5 Electric-Blue Energy Segments (matches reference screenshots!)
                                                    ui.horizontal(|ui| {
                                                        let seg_val = arpg.max_energy / 5.0;
                                                        for s in 0..5 {
                                                            let filled = arpg.energy >= (s as f32 + 1.0) * seg_val - 0.5;
                                                            let col = if filled {
                                                                egui::Color32::from_rgb(35, 185, 255)
                                                            } else {
                                                                egui::Color32::from_rgb(28, 36, 52)
                                                            };
                                                            let (rect, _) = ui.allocate_exact_size(egui::vec2(46.0, 11.0), egui::Sense::hover());
                                                            ui.painter().rect_filled(rect, 2.0, col);
                                                            ui.painter().rect_stroke(rect, 2.0, egui::Stroke::new(1.0, egui::Color32::from_rgb(120, 220, 255)));
                                                        }
                                                    });
                                                    ui.add_space(5.0);
                                                    ui.colored_label(
                                                        egui::Color32::from_rgb(255, 195, 70),
                                                        egui::RichText::new(&arpg.zone_name).strong().size(13.0),
                                                    );
                                                    if let Some(ref q) = arpg.active_quest {
                                                        if let Some(obj) = q.objectives.get(q.current_step).or_else(|| q.objectives.last()) {
                                                            ui.colored_label(
                                                                egui::Color32::from_rgb(220, 228, 240),
                                                                egui::RichText::new(format!("{} — {} ({}/{})", q.title, obj.description, obj.progress, obj.required)).size(11.0),
                                                            );
                                                        }
                                                    }
                                                });
                                        });

                                    // Top-Right: Special Ability Banner OR Locked Target Panel
                                    egui::Area::new(egui::Id::new("runtime_arpg_topright"))
                                        .fixed_pos(egui::pos2(scr.right() - 280.0, scr.top() + 44.0))
                                        .show(ui_ctx, |ui| {
                                            if let Some((ref banner, _)) = arpg.active_ability_banner {
                                                egui::Frame::none()
                                                    .fill(egui::Color32::from_rgba_unmultiplied(24, 8, 42, 240))
                                                    .stroke(egui::Stroke::new(2.0_f32, egui::Color32::from_rgb(190, 75, 255)))
                                                    .inner_margin(egui::Margin::symmetric(16.0, 8.0))
                                                    .rounding(egui::Rounding::same(3.0))
                                                    .show(ui, |ui| {
                                                        ui.colored_label(
                                                            egui::Color32::WHITE,
                                                            egui::RichText::new(banner).strong().italics().size(18.0),
                                                        );
                                                    });
                                            } else if let Some(ref tid) = arpg.locked_target_id {
                                                if let Some(enemy) = arpg.enemies.iter().find(|e| &e.id == tid) {
                                                    egui::Frame::none()
                                                        .fill(egui::Color32::from_rgba_unmultiplied(12, 12, 18, 225))
                                                        .stroke(egui::Stroke::new(1.5_f32, egui::Color32::from_rgb(245, 200, 60)))
                                                        .inner_margin(egui::Margin::symmetric(10.0, 6.0))
                                                        .rounding(egui::Rounding::same(4.0))
                                                        .show(ui, |ui| {
                                                            ui.set_min_width(240.0);
                                                            ui.colored_label(egui::Color32::from_rgb(255, 210, 80), egui::RichText::new(format!("Target  •  {}", enemy.name)).strong().size(12.5));
                                                            let eh = (enemy.health / enemy.max_health.max(1.0)).clamp(0.0, 1.0);
                                                            ui.add(egui::ProgressBar::new(eh).fill(egui::Color32::from_rgb(220, 40, 50)).text(format!("{:.0}/{:.0}", enemy.health, enemy.max_health)));
                                                        });
                                                }
                                            }
                                        });

                                    // Bottom-Left: Circular Palermo Minimap (Player arrow + Red Enemy dots + N)
                                    egui::Area::new(egui::Id::new("runtime_arpg_minimap"))
                                        .fixed_pos(egui::pos2(scr.left() + 18.0, scr.bottom() - 156.0))
                                        .show(ui_ctx, |ui| {
                                            let r = 64.0f32;
                                            let (rect, _) = ui.allocate_exact_size(egui::vec2(r * 2.0, r * 2.0), egui::Sense::hover());
                                            let c = rect.center();
                                            let p = ui.painter();
                                            p.circle_filled(c, r, egui::Color32::from_rgba_unmultiplied(18, 22, 30, 225));
                                            p.circle_stroke(c, r, egui::Stroke::new(2.5, egui::Color32::from_rgb(155, 55, 235)));
                                            // Crossroad lines
                                            p.line_segment([egui::pos2(c.x - r + 4.0, c.y), egui::pos2(c.x + r - 4.0, c.y)], egui::Stroke::new(4.0, egui::Color32::from_rgba_unmultiplied(70, 76, 90, 160)));
                                            p.line_segment([egui::pos2(c.x, c.y - r + 4.0), egui::pos2(c.x, c.y + r - 4.0)], egui::Stroke::new(4.0, egui::Color32::from_rgba_unmultiplied(70, 76, 90, 160)));
                                            // Enemy red dots relative to player position
                                            let ppos = arpg.player_motion.position;
                                            for enemy in &arpg.enemies {
                                                if enemy.state == engine_gameplay::action_rpg_runtime::EnemyAiState::Dead { continue; }
                                                let dx = ((enemy.position.x - ppos.x) * 2.4).clamp(-(r - 8.0), r - 8.0);
                                                let dz = ((enemy.position.z - ppos.z) * 2.4).clamp(-(r - 8.0), r - 8.0);
                                                p.circle_filled(egui::pos2(c.x + dx, c.y + dz), 3.5, egui::Color32::from_rgb(240, 45, 55));
                                            }
                                            // Player white triangle at center
                                            p.circle_filled(c, 4.5, egui::Color32::WHITE);
                                            p.text(egui::pos2(c.x, c.y + r - 10.0), egui::Align2::CENTER_CENTER, "N", egui::FontId::proportional(11.0), egui::Color32::WHITE);
                                        });

                                    // Bottom-Right: Contextual Metal Action Prompts
                                    egui::Area::new(egui::Id::new("runtime_arpg_controls"))
                                        .fixed_pos(egui::pos2(scr.right() - 255.0, scr.bottom() - 115.0))
                                        .show(ui_ctx, |ui| {
                                            egui::Frame::none()
                                                .fill(egui::Color32::from_rgba_unmultiplied(10, 12, 18, 210))
                                                .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(75, 85, 105)))
                                                .inner_margin(egui::Margin::symmetric(10.0, 7.0))
                                                .rounding(egui::Rounding::same(5.0))
                                                .show(ui, |ui| {
                                                    let wpn = arpg.equipped_weapon.as_ref().map(|w| w.name.as_str()).unwrap_or("Pugni");
                                                    ui.colored_label(egui::Color32::from_rgb(255, 210, 90), egui::RichText::new(format!("{}  |  Combo x{}", wpn, arpg.combo_step)).strong().size(11.5));
                                                    ui.colored_label(egui::Color32::from_rgb(210, 220, 235), egui::RichText::new("[J] Attacco   [K] Pesante").size(10.5));
                                                    ui.colored_label(egui::Color32::from_rgb(175, 130, 255), egui::RichText::new("[1-4] Abilità Speciali").size(10.5));
                                                    ui.colored_label(egui::Color32::from_rgb(180, 195, 215), egui::RichText::new("[Tab] Aggancio   [E] Interagisci   [F5] Salva").size(10.5));
                                                });
                                        });

                                    // Center-Bottom: Active NPC Dialogue
                                    if let Some((speaker, line)) = arpg.active_dialogue.clone() {
                                        egui::Area::new(egui::Id::new("runtime_arpg_dialogue"))
                                            .fixed_pos(egui::pos2(scr.center().x - 240.0, scr.bottom() - 125.0))
                                            .show(ui_ctx, |ui| {
                                                egui::Frame::none()
                                                    .fill(egui::Color32::from_rgba_unmultiplied(15, 18, 26, 240))
                                                    .stroke(egui::Stroke::new(1.5_f32, egui::Color32::from_rgb(240, 185, 65)))
                                                    .inner_margin(egui::Margin::symmetric(14.0, 10.0))
                                                    .rounding(egui::Rounding::same(8.0))
                                                    .show(ui, |ui| {
                                                        ui.set_min_width(480.0);
                                                        ui.colored_label(egui::Color32::from_rgb(255, 200, 80), egui::RichText::new(speaker).strong().size(13.0));
                                                        ui.label(egui::RichText::new(line).color(egui::Color32::WHITE).size(12.5));
                                                        if ui.button("Chiudi dialogo").clicked() {
                                                            arpg.active_dialogue = None;
                                                        }
                                                    });
                                            });
                                    }
                                }
                                // Bottom-Right Survival Horror Status Bar (matches Editor PIE!)
                                if has_inv {
                                    egui::Area::new(egui::Id::new("runtime_survival_status"))
                                        .fixed_pos(egui::pos2(scr.right() - 255.0, scr.bottom() - 70.0))
                                        .show(ui_ctx, |ui| {
                                            egui::Frame::none()
                                                .fill(egui::Color32::from_rgba_unmultiplied(12, 16, 22, 220))
                                                .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(65, 76, 94)))
                                                .inner_margin(egui::Margin::symmetric(10.0, 7.0))
                                                .rounding(egui::Rounding::same(5.0))
                                                .show(ui, |ui| {
                                                    ui.set_min_width(230.0);
                                                    let hp_frac = (player_hp / 100.0).clamp(0.0, 1.0);
                                                    let bar_col = if hp_frac > 0.55 {
                                                        egui::Color32::from_rgb(52, 195, 92)
                                                    } else if hp_frac > 0.25 {
                                                        egui::Color32::from_rgb(225, 165, 38)
                                                    } else {
                                                        egui::Color32::from_rgb(215, 48, 52)
                                                    };
                                                    ui.add(
                                                        egui::ProgressBar::new(hp_frac)
                                                            .fill(bar_col)
                                                            .text(format!("HP {:.0}/100", player_hp)),
                                                    );
                                                    ui.add_space(3.0);
                                                    let status_txt = if pistol_eq {
                                                        format!("SIDEARM {}/15  |  [Tab / I] Inventario", ammo)
                                                    } else {
                                                        "DISARMATO  |  [Tab / I] Equipaggia".to_string()
                                                    };
                                                    ui.colored_label(
                                                        egui::Color32::from_rgb(210, 220, 232),
                                                        egui::RichText::new(status_txt).size(11.0).strong(),
                                                    );
                                                });
                                        });
                                }
                            }
                            if show_fps {
                                egui::Area::new(egui::Id::new("runtime_fps_badge"))
                                    .fixed_pos(egui::pos2(scr.right() - 142.0, scr.top() + 10.0))
                                    .show(ui_ctx, |ui| {
                                        egui::Frame::none()
                                            .fill(egui::Color32::from_rgba_unmultiplied(10, 14, 20, 195))
                                            .inner_margin(egui::Margin::symmetric(8.0, 4.0))
                                            .rounding(egui::Rounding::same(4.0))
                                            .show(ui, |ui| {
                                                ui.colored_label(
                                                    egui::Color32::from_rgb(110, 235, 130),
                                                    egui::RichText::new(format!("{} FPS ({:.1} ms)", fps, frame_ms))
                                                        .monospace()
                                                        .strong()
                                                        .size(11.5),
                                                );
                                            });
                                    });
                            }
                            if show_splash {
                                let fade = if splash_t > 0.78 {
                                    ((1.0 - splash_t) / 0.22).clamp(0.0, 1.0)
                                } else {
                                    (splash_t / 0.18).clamp(0.0, 1.0)
                                };
                                let alpha = (fade * 240.0) as u8;
                                egui::Area::new(egui::Id::new("runtime_splash_overlay"))
                                    .fixed_pos(scr.min)
                                    .order(egui::Order::Foreground)
                                    .show(ui_ctx, |ui| {
                                        let p = ui.painter();
                                        p.rect_filled(scr, 0.0, egui::Color32::from_rgba_unmultiplied(8, 10, 16, alpha));
                                        let c = scr.center();
                                        p.text(
                                            egui::pos2(c.x, c.y - 26.0),
                                            egui::Align2::CENTER_CENTER,
                                            &splash_title,
                                            egui::FontId::proportional(34.0),
                                            egui::Color32::from_rgba_unmultiplied(245, 248, 255, alpha),
                                        );
                                        p.text(
                                            egui::pos2(c.x, c.y + 8.0),
                                            egui::Align2::CENTER_CENTER,
                                            format!("{}  •  v{}", splash_studio, splash_ver),
                                            egui::FontId::proportional(14.0),
                                            egui::Color32::from_rgba_unmultiplied(160, 185, 220, alpha),
                                        );
                                        p.text(
                                            egui::pos2(c.x, c.y + 42.0),
                                            egui::Align2::CENTER_CENTER,
                                            "Powered by RedDragonEngine (Rust + Vulkan 1.3)",
                                            egui::FontId::proportional(11.5),
                                            egui::Color32::from_rgba_unmultiplied(115, 130, 155, alpha),
                                        );
                                    });
                            }
                            if dmg_flash > 0.0 {
                                let a = ((dmg_flash / 0.45).clamp(0.0, 1.0) * 110.0) as u8;
                                egui::Area::new(egui::Id::new("runtime_damage_flash"))
                                    .fixed_pos(scr.min)
                                    .order(egui::Order::Foreground)
                                    .show(ui_ctx, |ui| {
                                        ui.painter().rect_filled(
                                            scr,
                                            0.0,
                                            egui::Color32::from_rgba_unmultiplied(195, 20, 24, a),
                                        );
                                    });
                            }
                            if player_hp <= 0.0 {
                                egui::Area::new(egui::Id::new("runtime_game_over"))
                                    .fixed_pos(scr.min)
                                    .order(egui::Order::Foreground)
                                    .show(ui_ctx, |ui| {
                                        let p = ui.painter();
                                        p.rect_filled(
                                            scr,
                                            0.0,
                                            egui::Color32::from_rgba_unmultiplied(18, 4, 6, 210),
                                        );
                                        let c = scr.center();
                                        p.text(
                                            egui::pos2(c.x, c.y - 20.0),
                                            egui::Align2::CENTER_CENTER,
                                            "SEI MORTO",
                                            egui::FontId::proportional(44.0),
                                            egui::Color32::from_rgb(225, 42, 46),
                                        );
                                        p.text(
                                            egui::pos2(c.x, c.y + 26.0),
                                            egui::Align2::CENTER_CENTER,
                                            "Premi [R] per riprovare  •  [ESC] Esci",
                                            egui::FontId::proportional(16.0),
                                            egui::Color32::from_rgb(225, 228, 235),
                                        );
                                    });
                            }
                            if let Some(ref msg) = toast_text {
                                egui::Area::new(egui::Id::new("runtime_toast"))
                                    .anchor(egui::Align2::CENTER_TOP, [0.0, 18.0])
                                    .order(egui::Order::Tooltip)
                                    .show(ui_ctx, |ui| {
                                        egui::Frame::none()
                                            .fill(egui::Color32::from_rgba_unmultiplied(14, 18, 26, 225))
                                            .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(78, 128, 196)))
                                            .inner_margin(egui::Margin::symmetric(14.0, 6.0))
                                            .rounding(egui::Rounding::same(5.0))
                                            .show(ui, |ui| {
                                                ui.colored_label(
                                                    egui::Color32::WHITE,
                                                    egui::RichText::new(msg).strong().size(13.0),
                                                );
                                            });
                                    });
                            }
                        });
                        let prims = self.egui_ctx.tessellate(out.shapes, ppp);
                        (prims, ppp, Some(out.textures_delta))
                    } else {
                        (Vec::new(), 1.0, None)
                    }
                } else {
                    (Vec::new(), 1.0, None)
                };

                // Handle any RemakeInventory actions (Heal, Equip, Reload, Close) & UI SFX
                #[cfg(feature = "plugin_survival_horror")]
                {
                    if inv_play_sfx {
                        self.play_ui_click_sfx();
                    }
                    match inv_action {
                        RemakeInventoryAction::Healed { new_hp, .. } => {
                            self.player_hp = new_hp.clamp(0.0, 100.0);
                            self.show_toast(format!("Curato! HP: {:.0}/100", self.player_hp));
                        }
                        RemakeInventoryAction::WeaponEquipped { is_handgun, ammo } => {
                            self.horror_pistol_equipped = is_handgun;
                            self.horror_ammo = ammo;
                            if is_handgun {
                                self.ensure_pistol_entity();
                                self.show_toast(
                                    "Arma equipaggiata! [Click Sinistro / F] Spara | [R] Ricarica",
                                );
                            } else {
                                self.show_toast("Arma riposta");
                            }
                        }
                        RemakeInventoryAction::Reloaded { new_ammo } => {
                            self.horror_ammo = new_ammo;
                            self.show_toast(format!("Pistola ricaricata ({}/15)", new_ammo));
                        }
                        RemakeInventoryAction::CloseInventory => {
                            self.inventory_open = false;
                        }
                        _ => {}
                    }
                }
                if was_inv_open && !self.inventory_open {
                    if let Some(w) = self.window.as_ref() {
                        if self.config.lock_cursor {
                            let _ = w
                                .set_cursor_grab(CursorGrabMode::Locked)
                                .or_else(|_| w.set_cursor_grab(CursorGrabMode::Confined));
                            w.set_cursor_visible(false);
                        }
                    }
                }

                if let Some(capture) = self.capture.as_ref() {
                    self.camera.position = capture.view.position;
                    self.camera.target = capture.view.target;
                    self.camera.fov_degrees = capture.view.fov;
                }
                let forward = (self.camera.target - self.camera.position).normalize_or_zero();
                let cam_right = forward.cross(Vec3::Y).normalize_or_zero();
                let cam_up = cam_right.cross(forward).normalize_or_zero();
                let niagara_mesh = self.niagara.build_billboard_mesh(cam_right, cam_up);
                if let Some(r) = self.renderer.as_mut() {
                    if let Some(td) = tex_delta {
                        let _ = r.update_egui_textures(&td);
                    }
                    if let Some(capture) = self.capture.as_mut() {
                        let warmed = city_has_collision && capture.frames >= 8;
                        let elapsed = if warmed && capture.view.soak_seconds != 0 {
                            capture
                                .soak_started
                                .get_or_insert_with(Instant::now)
                                .elapsed()
                        } else {
                            std::time::Duration::ZERO
                        };
                        if warmed
                            && capture.screenshot_frame.is_none()
                            && elapsed.as_secs() >= u64::from(capture.view.soak_seconds)
                        {
                            r.request_screenshot_png(&self.ctx, &capture.file)
                                .expect("Queue standalone screenshot");
                            capture.screenshot_frame = Some(capture.frames);
                        }
                        r.render_frame(
                            &self.ctx,
                            &self.camera,
                            None,
                            Some(&niagara_mesh),
                            &prims,
                            ppp,
                            dt,
                        )
                        .expect("Render standalone capture frame");
                        if city_has_collision {
                            capture.frames += 1;
                        }
                        let finished = capture
                            .screenshot_frame
                            .is_some_and(|frame| capture.frames >= frame + 4);
                        if warmed && capture.view.soak_seconds != 0 {
                            let interval = elapsed.as_secs() / 30;
                            if finished || capture.last_sample_interval != Some(interval) {
                                let geometry = r.last_dragon_geometry;
                                println!(
                                    "SOAK {}",
                                    serde_json::json!({
                                        "elapsed_s": elapsed.as_secs_f64(),
                                        "frames": capture.frames - 8,
                                        "finished": finished,
                                        "device_local_mib": r.device_local_usage_mib(),
                                        "gpu_frame_ms": r.last_gpu_frame_ms,
                                        "geometry_draws": geometry.draws,
                                        "geometry_submitted_triangles": geometry.submitted_triangles,
                                        "validation": r.validation_counts(),
                                    })
                                );
                                capture.last_sample_interval = Some(interval);
                            }
                        }
                        if finished {
                            event_loop.exit();
                        }
                    } else {
                        let _ = r.render_frame(
                            &self.ctx,
                            &self.camera,
                            None,
                            Some(&niagara_mesh),
                            &prims,
                            ppp,
                            dt,
                        );
                    }
                }
                let effective_cap = self
                    .config
                    .frame_pacing
                    .effective_fps_cap(self.window_focused);
                let sleep_ms = engine_core::perf_budget::pace_frame_limiter(now, effective_cap);
                self.ctx.profiler.set_frame_limiter_sleep_ms(sleep_ms);
                self.ctx.profiler.end_frame();
                if let Some(w) = self.window.as_ref() {
                    w.request_redraw();
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod runtime_physics_tests {
    use super::*;

    #[test]
    fn runtime_reads_flat_video_settings_and_leaves_uncapped_defaults() {
        let defaults: GameRuntimeConfig = serde_json::from_str("{}").unwrap();
        assert_eq!(defaults.frame_pacing.effective_fps_cap(true), 0);
        assert_eq!(defaults.frame_pacing.effective_fps_cap(false), 0);

        let config: GameRuntimeConfig = serde_json::from_value(serde_json::json!({
            "fps_cap": 173,
            "window_width": 9611,
            "window_height": 191,
            "vsync": true,
            "present_mode": "Mailbox",
            "background_throttling": true,
            "background_fps_cap": 27,
            "engine_settings": { "color_levels": 32.0, "gi_quality": "Ultra" },
        }))
        .unwrap();
        assert_eq!(config.frame_pacing.effective_fps_cap(true), 173);
        assert_eq!((config.window_width, config.window_height), (9611, 191));
        assert_eq!(config.frame_pacing.effective_fps_cap(false), 27);
        assert_eq!(
            config.frame_pacing.present_mode,
            engine_core::perf_budget::PresentModePreference::Mailbox
        );
        assert!(config.frame_pacing.vsync);
        assert_eq!(config.engine_settings.video_effects.color_levels, 32.0);
        assert_eq!(config.engine_settings.video_effects.vertex_snap_grid, 0.0);
        let mut renderer_settings = engine_render::view_mode::RenderSettings::default();
        renderer_settings.apply_engine_video_settings(&config.engine_settings);
        assert_eq!(
            renderer_settings.gi_quality,
            engine_render::gi::GiQuality::Ultra
        );
    }

    #[test]
    fn packaged_mesh_entities_receive_physics_colliders() {
        let ctx = EngineContext::new();
        let entity = ctx
            .world
            .write()
            .spawn(Entity::new("PackagedBuilding").with_mesh("building_mesh", "stone"));
        let vertex = |position| engine_core::mesh::Vertex {
            position,
            normal: [0.0, 1.0, 0.0],
            uv: [0.0, 0.0],
            color: [1.0; 4],
        };
        ctx.insert_mesh(
            "building_mesh",
            MeshData::new(
                "building_mesh",
                vec![
                    vertex([-1.0, 0.0, -1.0]),
                    vertex([1.0, 0.0, -1.0]),
                    vertex([0.0, 2.0, 1.0]),
                ],
                vec![0, 1, 2],
            ),
        );

        let mut physics = PhysicsWorld::default();
        let first = sync_runtime_scene_colliders(&ctx, &mut physics, "test");
        assert_eq!(first.missing_colliders_repaired, 1);
        assert!(physics.has_body(entity));
        let second = sync_runtime_scene_colliders(&ctx, &mut physics, "test repeat");
        assert_eq!(second.missing_colliders_repaired, 0);
        assert_eq!(second.colliders_active, first.colliders_active);

        ctx.world.write().despawn(entity);
        let after_despawn = sync_runtime_scene_colliders(&ctx, &mut physics, "test despawn");
        assert_eq!(after_despawn.colliders_active, 0);
        assert!(!physics.has_body(entity));
    }
}

#[cfg(test)]
mod runtime_vfx_tests {
    use super::*;
    use engine_scripting::BlueprintNodeKind;

    #[test]
    fn attached_vfx_follows_the_sampled_socket_and_falls_back_to_the_entity() {
        use engine_animation::{Bone, BoneTransform};
        use glam::Mat4;

        let mut world = World::new("Attachments");
        let mut owner = Entity::new("Owner");
        owner.transform.position = Vec3::new(4.0, 0.0, 0.0);
        let id = world.spawn(owner);
        let skeleton = Skeleton {
            name: "Test rig".into(),
            bones: vec![Bone {
                name: "rig:Hand".into(),
                parent: None,
                local_bind_pose: BoneTransform::default(),
                inverse_bind_matrix: Mat4::IDENTITY,
            }],
            root_transform: Mat4::IDENTITY,
        };
        let mut niagara = NiagaraSystem::new();
        niagara
            .vfx
            .spawn_system_attached(
                "NS_Fire_Campfire",
                "Owner",
                "Hand",
                Vec3::Z,
                Vec3::ZERO,
                1.0,
                "Test",
            )
            .unwrap();

        for height in [2.0, 3.0] {
            let pose = [BoneTransform {
                translation: Vec3::Y * height,
                ..Default::default()
            }];
            sync_vfx_attachments(&mut niagara, &world, Some((id, &skeleton, &pose)));
            assert_eq!(
                niagara.vfx.instances[0].world_pos,
                Vec3::new(4.0, height, 1.0)
            );
        }
        sync_vfx_attachments(&mut niagara, &world, None);
        assert_eq!(niagara.vfx.instances[0].world_pos, Vec3::new(4.0, 0.0, 1.0));
    }

    #[test]
    fn begin_play_vfx_commands_reach_the_native_runtime_in_order() {
        use engine_render::niagara::interop::{load_project_systems, VfxVersionedEnvelope};

        let ctx = EngineContext::new();
        let commands = register_vfx_commands(&ctx);
        let mut niagara = NiagaraSystem::new();
        let timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let content =
            std::env::temp_dir().join(format!("rde-vfx-{}-{timestamp}", std::process::id()));
        let directory = content.join("Particles");
        std::fs::create_dir_all(&directory).unwrap();
        let mut asset = niagara.vfx.library["NS_Fire_Campfire"].clone();
        const ASSET_ID: &str = "rde.project.vfx.startup_fire";
        asset.name = "RenamedProjectFire".into();
        let envelope = VfxVersionedEnvelope::wrap("NiagaraSystemAsset", ASSET_ID, asset);
        std::fs::write(
            directory.join("ProjectFire.vfx.json"),
            envelope.to_pretty_json().unwrap(),
        )
        .unwrap();
        std::fs::write(directory.join("Broken.vfx.json"), "{").unwrap();
        load_project_systems(&mut niagara.vfx, &content, &ctx.logger);
        std::fs::remove_dir_all(content).unwrap();
        let mut graph = BlueprintGraph::new("VfxStartup");
        let begin = graph.add_node("Begin", [0.0; 2], BlueprintNodeKind::EventBeginPlay);
        let spawn = graph.add_node(
            "Spawn",
            [0.0; 2],
            BlueprintNodeKind::SpawnVfxAtLocation {
                system_name: ASSET_ID.into(),
                location: [1.0, 2.0, 3.0],
                scale: 1.5,
                tag: "StartupFire".into(),
            },
        );
        let pause = graph.add_node(
            "Pause",
            [0.0; 2],
            BlueprintNodeKind::PauseVfx {
                instance_tag: "StartupFire".into(),
            },
        );
        graph.connect(begin, "exec_out", spawn, "exec_in");
        graph.connect(spawn, "exec_out", pause, "exec_in");
        graph.execute_event("BeginPlay", 0.0, &ctx);

        apply_vfx_commands(&commands, &mut niagara, &ctx, Vec3::ZERO, Vec3::ZERO);
        let instance = niagara
            .vfx
            .instances
            .iter()
            .find(|i| i.tag == "StartupFire")
            .unwrap();
        assert_eq!(instance.system_name, "RenamedProjectFire");
        assert_eq!(instance.world_pos, Vec3::new(1.0, 2.0, 3.0));
        assert_eq!(instance.scale, 1.5);
        assert!(instance.paused);
        assert!(commands.lock().unwrap().is_empty());
    }
}

fn main() -> anyhow::Result<()> {
    let mut args = std::env::args_os().skip(1).peekable();
    let mut capture = None;
    if args.peek().is_some_and(|s| s == "--capture") {
        args.next();
        let view_path = args
            .next()
            .ok_or_else(|| anyhow::anyhow!("Usage: --capture VIEW.json OUTPUT.png [SCENE.json]"))?;
        let output = PathBuf::from(
            args.next()
                .ok_or_else(|| anyhow::anyhow!("Missing capture output path"))?,
        );
        let view: CaptureView = serde_json::from_slice(&std::fs::read(view_path)?)?;
        anyhow::ensure!(
            view.player_position
                .is_none_or(|position| position.is_finite())
                && view.position.is_finite()
                && view.target.is_finite()
                && view.position.distance_squared(view.target) > 1e-8
                && (1.0..179.0).contains(&view.fov),
            "Invalid capture camera"
        );
        let pending = output.with_extension(format!("{}.pending.png", std::process::id()));
        capture = Some((
            RuntimeCapture {
                view,
                file: pending,
                frames: 0,
                posed_player_parts: 0,
                soak_started: None,
                last_sample_interval: None,
                screenshot_frame: None,
                interruption: None,
                morph_animated_parts: 0,
            },
            output,
        ));
    }
    let scene_path = args.next().map(PathBuf::from).unwrap_or_else(|| {
        // Look beside the packaged .exe first so double-clicking from any folder works!
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                let candidate = dir.join("game.scene.json");
                if candidate.exists() {
                    return candidate;
                }
            }
        }
        PathBuf::from("game.scene.json")
    });
    if capture.is_some() {
        anyhow::ensure!(
            scene_path.is_file(),
            "Missing capture scene {}",
            scene_path.display()
        );
    }
    let event_loop = EventLoop::new()?;
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = StandaloneGame::new(scene_path);
    let destination = capture.map(|(capture, output)| {
        app.config.lock_cursor = false;
        app.config.fullscreen = false;
        app.config.enable_splash_screen = false;
        if let Some(position) = capture.view.player_position {
            app.player_ctrl.position = position;
        }
        app.capture = Some(capture);
        output
    });
    event_loop.run_app(&mut app)?;
    if let Some(output) = destination {
        if let (Some(renderer), Some(frame)) = (app.renderer.as_ref(), app.ctx.profiler.latest()) {
            println!(
                "Standalone capture on {}: {} draw calls, {} triangles, {:.2} ms GPU",
                renderer.gpu_name, frame.draw_calls, frame.triangles, frame.gpu_frame_ms
            );
            let geometry = renderer.last_dragon_geometry;
            if geometry.visited_nodes != 0 {
                println!(
                    "DragonGeometry LOD0: {} nodes visited, {} draws, {} submitted triangles",
                    geometry.visited_nodes, geometry.draws, geometry.submitted_triangles
                );
            }
            let skin = renderer.compute_skinning_stats();
            println!(
                "Raster compute skinning: {} meshes, {} vertices, {} palette matrices, {} dispatches, {} buffer bytes",
                skin.meshes, skin.vertices, skin.palette_matrices, skin.dispatches, skin.buffer_bytes
            );
            if let Some((errors, warnings, performance)) = renderer.validation_counts() {
                println!("Vulkan validation: {errors} errors, {warnings} warnings, {performance} performance messages");
            }
            if let Some(reason) = renderer.viewport_rtx_fallback() {
                println!("RTX viewport using Raster: {reason}");
            } else if let Some(rtx) = renderer
                .last_rtx_production_metrics()
                .filter(|rtx| rtx.width > 0)
            {
                println!(
                    "RTX: {} dynamic BLAS builds, {} refits, {:.3} ms GPU deformation and AS, {:.3} ms ray query",
                    rtx.dynamic_blas_builds, rtx.dynamic_blas_refits, rtx.gpu_blas_tlas_ms, rtx.gpu_rayquery_ms,
                );
            }
        }
        if !app.zombies.is_empty() {
            let mut tiers = [0; 4];
            let mut evaluated = 0;
            let mut active = 0;
            for zombie in app.zombies.iter().filter(|z| z.crowd_active) {
                active += 1;
                if let Some(lod) = &zombie.animation_lod {
                    if zombie.alive {
                        tiers[lod.tier as usize] += 1;
                        evaluated += usize::from(lod.evaluated_this_frame);
                    }
                }
            }
            println!("Crowd: {active}/{} NPC active", app.zombies.len());
            if app.config.animation_lod_strides.is_some() {
                println!(
                    "Crowd visual LOD (living NPCs): {tiers:?}, {evaluated} evaluated this frame"
                );
            }
        }
        println!(
            "Animated player mesh parts: {}",
            app.capture.as_ref().unwrap().posed_player_parts
        );
        println!(
            "Player mesh parts driven by morph tracks: {}",
            app.capture.as_ref().unwrap().morph_animated_parts
        );
        let capture = app.capture.as_ref().unwrap();
        if capture.view.soak_seconds != 0 {
            anyhow::ensure!(
                capture
                    .screenshot_frame
                    .is_some_and(|frame| capture.frames >= frame + 4),
                "Runtime soak interrupted after {:.2}s and {} measured frames ({})",
                capture
                    .soak_started
                    .map_or(0.0, |start| start.elapsed().as_secs_f64()),
                capture.frames.saturating_sub(8),
                capture
                    .interruption
                    .unwrap_or("event loop exited without a close event"),
            );
        }
        drop(app.renderer.take());
        let pending = &capture.file;
        image::image_dimensions(pending).map_err(|error| {
            anyhow::anyhow!(
                "Missing or invalid standalone capture {}: {error}",
                pending.display()
            )
        })?;
        std::fs::rename(pending, output)?;
    }
    Ok(())
}
