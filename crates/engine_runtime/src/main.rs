//! Standalone Windows Vulkan 1.3 Game Runtime (`engine-runtime.exe`).
//! Zero Editor UI overhead — loads a complete packaged game directory:
//! - `game.scene.json` (World + Entities)
//! - `game.materials.json` (Custom PBR Materials & Material Instances)
//! - `game.blueprints.json` (Live Blueprint VM: BeginPlay, Tick, Input:<Key>, Physics)
//! - `game.ui.json` (Live UMG HUD Overlay)
//! - `assets/characters/remy/Remy.glb` (Playable Animated Character `Remy_Player`)

mod motion_trace;
const PLAYER_RADIUS: f32 = 0.36;
const PLAYER_HEIGHT: f32 = 1.78;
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
use engine_ui::UiTree;
use engine_world::blockout::blockout_stairs;
use engine_world::terrain::Terrain;
use glam::{Quat, Vec3};
#[cfg(feature = "plugin_prerendered_bg")]
use plugin_prerendered_bg::PreRenderedBgPlugin;
#[cfg(feature = "plugin_survival_horror")]
use plugin_survival_horror::{RemakeInventory, RemakeInventoryAction, SurvivalHorrorPlugin};

mod action_sounds;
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

#[derive(Clone, Debug, Default, serde::Deserialize)]
struct ProtagonistRigConfig {
    sprint_clip: Option<String>,
    #[serde(default)]
    attack_segments_s: BTreeMap<String, [f32; 2]>,
    instrument_grip: Option<engine_animation::instrument_grip::InstrumentGrip>,
    character_model: Option<String>,
    character_scale: Option<f32>,
    character_material: Option<String>,
    character_shading_model: Option<String>,
    #[serde(default)]
    skin_smoothing_passes: u8,
    #[serde(default)]
    limit_skin_strain: bool,
    #[serde(default)]
    separate_hands_from_legs: bool,
}

#[derive(Clone, Debug, serde::Deserialize)]
struct WeaponSocketConfig {
    entity_name: String,
    holster_bone: String,
    hand_bone: String,
    #[serde(default)]
    holster_offset: [f32; 3],
    #[serde(default)]
    holster_euler_deg: [f32; 3],
    #[serde(default)]
    hand_offset: [f32; 3],
    #[serde(default)]
    hand_euler_deg: [f32; 3],
    #[serde(default = "default_weapon_scale")]
    scale: f32,
}

fn default_weapon_scale() -> f32 {
    1.0
}

fn find_bone_index_by_suffix(skel: &Skeleton, suffix: &str) -> Option<usize> {
    let target = suffix.to_ascii_lowercase();
    skel.bones
        .iter()
        .position(|b| {
            let lower = b.name.to_ascii_lowercase();
            lower == target || lower.ends_with(&format!(":{target}")) || lower.ends_with(&target)
        })
}

fn snap_position_to_ground(physics: &mut PhysicsWorld, mut pos: Vec3) -> Vec3 {
    if physics.metrics().total_colliders > 0 {
        let origin = pos + Vec3::new(0.0, 2.5, 0.0);
        if let Some(hit) = physics.raycast(origin, Vec3::NEG_Y, 5.0) {
            if (hit.point.y - pos.y).abs() <= 2.5 {
                pos.y = hit.point.y;
            }
        }
    }
    pos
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

/// Mandato 67-I: Non-invasive reproducible runtime benchmark harness (zero PNG/readback overhead).
struct RuntimeBenchmark {
    scenario: String,
    duration_secs: u64,
    warmup_frames: u64,
    frames_seen: u64,
    started_at: Option<Instant>,
    last_tick_interval: Option<u64>,
    total_ms: Vec<f32>,
    cpu_active_ms: Vec<f32>,
    gpu_ms: Vec<f32>,
    present_wait_ms: Vec<f32>,
    fence_wait_ms: Vec<f32>,
    acquire_wait_ms: Vec<f32>,
    upload_wait_ms: Vec<f32>,
    draw_calls_sum: u64,
    shadow_draw_calls_sum: u64,
    triangles_sum: u128,
    shadow_triangles_sum: u128,
    culled_sum: u64,
    stutters_gt_33ms: u64,
    stutters_gt_50ms: u64,
    peak_vram_mib: f64,
    streaming_refreshes: u64,
    streaming_install_ms_sum: f64,
    streaming_install_ms_max: f64,
}

impl RuntimeBenchmark {
    fn from_env() -> Option<Self> {
        let duration_secs = std::env::var("RDE_BENCH_SECONDS")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .filter(|&s| s > 0)?;
        let warmup_frames = std::env::var("RDE_BENCH_WARMUP_FRAMES")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(60);
        let scenario = std::env::var("RDE_BENCH_SCENARIO")
            .unwrap_or_else(|_| "urban_walk_run".to_string());
        Some(Self {
            scenario,
            duration_secs,
            warmup_frames,
            frames_seen: 0,
            started_at: None,
            last_tick_interval: None,
            total_ms: Vec::with_capacity((duration_secs as usize).saturating_mul(120).min(200_000)),
            cpu_active_ms: Vec::with_capacity((duration_secs as usize).saturating_mul(120).min(200_000)),
            gpu_ms: Vec::with_capacity((duration_secs as usize).saturating_mul(120).min(200_000)),
            present_wait_ms: Vec::with_capacity(8192),
            fence_wait_ms: Vec::with_capacity(8192),
            acquire_wait_ms: Vec::with_capacity(8192),
            upload_wait_ms: Vec::with_capacity(8192),
            draw_calls_sum: 0,
            shadow_draw_calls_sum: 0,
            triangles_sum: 0,
            shadow_triangles_sum: 0,
            culled_sum: 0,
            stutters_gt_33ms: 0,
            stutters_gt_50ms: 0,
            peak_vram_mib: 0.0,
            streaming_refreshes: 0,
            streaming_install_ms_sum: 0.0,
            streaming_install_ms_max: 0.0,
        })
    }

    fn avg(samples: &[f32]) -> f64 {
        if samples.is_empty() {
            0.0
        } else {
            samples.iter().map(|&v| v as f64).sum::<f64>() / samples.len() as f64
        }
    }
}

enum PendingDistrictMesh {
    Direct {
        mesh: MeshData,
        needs_collider: bool,
    },
    Surface(MeshData),
    Detail {
        mesh: MeshData,
        entity_name: &'static str,
    },
}

struct RuntimeCity {
    manager: engine_world::urban_tile_importer::CityStreamingManager,
    worker: engine_world::urban_stream_worker::UrbanStreamWorker,
    pending_install: std::collections::VecDeque<PendingDistrictMesh>,
    install_budget_ms: f64,
}

impl RuntimeCity {
    fn open(base: &Path, install_budget_ms: f64) -> anyhow::Result<Option<Self>> {
        let path = if base.join("game.urban.json").is_file() {
            base.join("game.urban.json")
        } else if base.join("Content/Data/urban_lidar_config.json").is_file() {
            base.join("Content/Data/urban_lidar_config.json")
        } else {
            return Ok(None);
        };
        let config: serde_json::Value = serde_json::from_slice(&std::fs::read(path)?)?;
        let mut manager =
            engine_world::urban_tile_importer::CityStreamingManager::from_config(&config, base)
                .filter(|manager| manager.enabled)
                .ok_or_else(|| anyhow::anyhow!("No tiles in packaged urban index"))?;
        // The serialized/hydrated meshes and their colliders cover the initial [0,0] district.
        manager.last_stream_local_xz = [0.0, 0.0];
        let worker = manager.start_worker()?;
        Ok(Some(Self {
            manager,
            worker,
            pending_install: std::collections::VecDeque::new(),
            install_budget_ms: install_budget_ms.max(1.0),
        }))
    }
}

pub(crate) struct StandaloneGame {
    city: Option<RuntimeCity>,
    urban_policy: engine_world::building_m65::UrbanLodPolicy,
    #[allow(dead_code)]
    building_picking_index: Vec<engine_world::world_doc_m66::RuntimeBuildingPickEntry>,
    hydrated_city_metrics: engine_world::urban_scene::HydratedDistrictMetrics,
    protagonist_contracts: Vec<engine_animation::contract_validator::ClipContract>,
    capture: Option<RuntimeCapture>,
    benchmark: Option<RuntimeBenchmark>,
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
    pub(crate) m50_session: Option<engine_gameplay::m50_unified_session::UnifiedGameplaySession>,
    pub(crate) m50_ui_backend: engine_ui::egui_backend::DragonUiEguiBackend,
    pending_key_presses: HashSet<KeyCode>,
    scripted_held: HashSet<KeyCode>,
    pub(crate) lmb_just_pressed: bool,
    rmb_just_pressed: bool,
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
    pub(crate) combat_hitstop_s: f32,
    pub(crate) last_player_reaction_seq: u64,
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
    instrument_grip: Option<engine_animation::instrument_grip::InstrumentGrip>,
    player_limiters: std::collections::HashMap<String, engine_animation::player_skin::StrainLimiter>,
    pub(crate) remy_parts: Vec<(String, MeshData)>,
    pub(crate) player_rig_scale: f32,
    movement_profile: Option<engine_gameplay::character_locomotion::CharacterMovementProfile>,
    stride_speeds: BTreeMap<String, f32>,
    pub(crate) player_crouched: bool,
    attack_segments_s: BTreeMap<String, [f32; 2]>,
    pub(crate) player_foot_ik: Option<engine_animation::procedural_ik::FootPlacementIkSolver>,
    pub(crate) smoothed_foot_ik_weight: f32,
    pub(crate) last_support_platform: Option<(EntityId, Vec3)>,
    pub(crate) player_landing_elapsed_s: f32,
    pub(crate) prev_player_grounded: bool,
    pub(crate) prev_player_pose: Option<Vec<engine_animation::BoneTransform>>,
    pub(crate) prev_player_yaw: f32,
    pub(crate) player_secondary_motion: engine_animation::secondary_motion::SecondaryMotionSolver,
    weapon_socket: Option<WeaponSocketConfig>,
    weapon_socket_logged: bool,
    pub(crate) remy_dir: Option<PathBuf>,
    pub(crate) zombie_dir: Option<PathBuf>,
    pub(crate) zombies: Vec<RuntimeZombie>,
    #[allow(dead_code)]
    pub(crate) metasound_patches: Vec<engine_audio::MetaSoundPatch>,
    pub(crate) audio: Arc<LiveAudioMixer>,
    action_sounds: action_sounds::ActionSounds,
    pub(crate) camera: Camera,
    pub(crate) keys: HashSet<KeyCode>,
    pub(crate) window_focused: bool,
    pub(crate) mouse_down: bool,
    pub(crate) last_mouse: Option<(f64, f64)>,
    pub(crate) last_frame: Instant,
    pub(crate) elapsed: f32,
}

fn scripted_key(k: &str) -> Option<KeyCode> {
    match k {
        "W" => Some(KeyCode::KeyW),
        "S" => Some(KeyCode::KeyS),
        "A" => Some(KeyCode::KeyA),
        "D" => Some(KeyCode::KeyD),
        "Shift" => Some(KeyCode::ShiftLeft),
        "Alt" => Some(KeyCode::AltLeft),
        "Space" => Some(KeyCode::Space),
        "Ctrl" => Some(KeyCode::ControlLeft),
        "E" => Some(KeyCode::KeyE),
        "R" => Some(KeyCode::KeyR),
        "G" => Some(KeyCode::KeyG),
        "X" => Some(KeyCode::KeyX),
        "C" => Some(KeyCode::KeyC),
        "V" => Some(KeyCode::KeyV),
        "Z" => Some(KeyCode::KeyZ),
        "Tab" => Some(KeyCode::Tab),
        "1" => Some(KeyCode::Digit1),
        "2" => Some(KeyCode::Digit2),
        "3" => Some(KeyCode::Digit3),
        "4" => Some(KeyCode::Digit4),
        "F5" => Some(KeyCode::F5),
        "F7" => Some(KeyCode::F7),
        "F9" => Some(KeyCode::F9),
        "I" => Some(KeyCode::KeyI),
        "L" => Some(KeyCode::KeyL),
        "M" => Some(KeyCode::KeyM),
        "Q" => Some(KeyCode::KeyQ),
        "F" => Some(KeyCode::KeyF),
        "B" => Some(KeyCode::KeyB),
        "Esc" => Some(KeyCode::Escape),
        "Up" => Some(KeyCode::ArrowUp),
        "Down" => Some(KeyCode::ArrowDown),
        "Enter" => Some(KeyCode::Enter),
        _ => None,
    }
}

fn scripted_holds(script: &str, frame: u64) -> HashSet<KeyCode> {
    let mut keys = HashSet::new();
    for token in script.split(';').map(str::trim) {
        let Some((when, actions)) = token.split_once(':') else { continue };
        let Some((start, end)) = when.split_once("..") else { continue };
        let (Ok(start), Ok(end)) = (start.parse::<u64>(), end.parse::<u64>()) else { continue };
        if (start..=end).contains(&frame) {
            keys.extend(actions.split('+').filter_map(scripted_key));
        }
    }
    keys
}

#[test]
fn scripted_hold_releases_every_key_after_the_inclusive_end() {
    let script = "1..2:W+E+Space;2..3:Shift;3:I;4:L;5:M";
    assert!(scripted_holds(script, 0).is_empty());
    assert_eq!(scripted_holds(script, 2).len(), 4);
    assert_eq!(scripted_holds(script, 3), HashSet::from([KeyCode::ShiftLeft]));
    assert!(scripted_holds(script, 4).is_empty());
    assert_eq!(scripted_key("L"), Some(KeyCode::KeyL));
    assert_eq!(scripted_key("I"), Some(KeyCode::KeyI));
    assert_eq!(scripted_key("M"), Some(KeyCode::KeyM));
}

impl StandaloneGame {
    fn tick_city(&mut self, viewer: [f32; 2], dt: f32) -> bool {
        let Some(city) = self.city.as_mut() else {
            return true;
        };
        let distance = 220.0_f32.min((city.manager.stream_radius_m * 0.5).max(1.0));
        match city.worker.tick(&mut city.manager, viewer, dt, distance) {
            Ok(Some(district)) => {
                // Mandato 67-I: Time-sliced incremental district installation!
                // Cancel any unfinished install from a previous district, install terrain + roads
                // immediately (Frame 0, <15ms) so player never loses ground collision, and budget
                // all remaining building/prop/surface meshes across subsequent frames.
                let t_install = Instant::now();
                let buildings = district.building_count;
                city.pending_install.clear();
                let mut immediate_names = Vec::with_capacity(2);
                {
                    let mut assets = self.ctx.asset_registry.write();
                    for mesh in [district.terrain_mesh, district.roads_mesh] {
                        immediate_names.push(mesh.name.clone());
                        assets.register_mesh(mesh.name.clone(), mesh, false);
                    }
                }
                if let Some(renderer) = self.renderer.as_mut() {
                    for name in &immediate_names {
                        renderer.invalidate_mesh(name);
                    }
                }
                for entity in self.ctx.world.read().entities.values() {
                    if entity
                        .mesh
                        .as_ref()
                        .is_some_and(|mesh| immediate_names.contains(mesh))
                    {
                        self.physics.remove_body(entity.id);
                    }
                }
                let report = sync_runtime_scene_colliders(
                    &self.ctx,
                    &mut self.physics,
                    "district terrain+roads",
                );
                // Queue remaining meshes in priority order (buildings first, then visual details)
                for (_, mesh) in district.buildings_by_mat {
                    city.pending_install.push_back(PendingDistrictMesh::Direct {
                        mesh,
                        needs_collider: true,
                    });
                }
                for mesh in district.surface_meshes {
                    city.pending_install.push_back(PendingDistrictMesh::Surface(mesh));
                }
                city.pending_install.push_back(PendingDistrictMesh::Direct {
                    mesh: district.roofs_mesh,
                    needs_collider: false,
                });
                city.pending_install.push_back(PendingDistrictMesh::Direct {
                    mesh: district.arch_components_mesh,
                    needs_collider: false,
                });
                city.pending_install.push_back(PendingDistrictMesh::Detail {
                    mesh: district.props_mesh,
                    entity_name: "Urban_Tile_Props",
                });
                city.pending_install.push_back(PendingDistrictMesh::Detail {
                    mesh: district.fences_mesh,
                    entity_name: "Urban_Tile_Fences",
                });
                let install_ms = t_install.elapsed().as_secs_f64() * 1000.0;
                if let Some(bench) = self.benchmark.as_mut() {
                    bench.streaming_refreshes += 1;
                    bench.streaming_install_ms_sum += install_ms;
                    if install_ms > bench.streaming_install_ms_max {
                        bench.streaming_install_ms_max = install_ms;
                    }
                }
                self.ctx.logger.info(
                    "CityStreaming",
                    format!(
                        "Installed {} tiles (terrain+roads) at {:?} in {:.2}ms: {} buildings, {} queued meshes, {} active colliders",
                        city.manager.active_tiles_loaded,
                        city.manager.last_stream_local_xz,
                        install_ms,
                        buildings,
                        city.pending_install.len(),
                        report.colliders_active,
                    ),
                );
            }
            Err(error) => self
                .ctx
                .logger
                .warn("CityStreaming", format!("District refresh: {error}")),
            Ok(None) => {}
        }
        // Drain time-sliced district mesh queue within `install_budget_ms` per frame
        if !city.pending_install.is_empty() {
            let budget_ms = city.install_budget_ms;
            let t_slice = Instant::now();
            let mut installed_colliders = Vec::new();
            while let Some(item) = city.pending_install.pop_front() {
                match item {
                    PendingDistrictMesh::Direct {
                        mesh,
                        needs_collider,
                    } => {
                        let name = mesh.name.clone();
                        self.ctx
                            .asset_registry
                            .write()
                            .register_mesh(name.clone(), mesh, false);
                        if let Some(renderer) = self.renderer.as_mut() {
                            renderer.invalidate_mesh(&name);
                        }
                        if needs_collider {
                            installed_colliders.push(name);
                        }
                    }
                    PendingDistrictMesh::Surface(mesh) => {
                        let name = mesh.name.clone();
                        let needs_col = !matches!(
                            name.as_str(),
                            "urban_shop_signs"
                                | "urban_shop_windows"
                                | "urban_shop_shutters"
                                | "urban_entrances"
                        );
                        engine_world::urban_scene::register_streamed_surfaces(&self.ctx, vec![mesh]);
                        if let Some(renderer) = self.renderer.as_mut() {
                            renderer.invalidate_mesh(&name);
                        }
                        if needs_col {
                            installed_colliders.push(name);
                        }
                    }
                    PendingDistrictMesh::Detail { mesh, entity_name } => {
                        let name = mesh.name.clone();
                        engine_world::urban_scene::register_urban_detail_mesh(
                            &self.ctx,
                            mesh,
                            entity_name,
                        );
                        if let Some(renderer) = self.renderer.as_mut() {
                            renderer.invalidate_mesh(&name);
                        }
                    }
                }
                if installed_colliders.len() >= 2
                    || t_slice.elapsed().as_secs_f64() * 1000.0 >= budget_ms
                {
                    break;
                }
            }
            if !installed_colliders.is_empty() {
                for entity in self.ctx.world.read().entities.values() {
                    if entity
                        .mesh
                        .as_ref()
                        .is_some_and(|mesh| installed_colliders.contains(mesh))
                    {
                        self.physics.remove_body(entity.id);
                    }
                }
                let _ = sync_runtime_scene_colliders(
                    &self.ctx,
                    &mut self.physics,
                    "incremental district slice",
                );
            }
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
        let raw_parent = scene_path.parent().unwrap_or_else(|| Path::new("."));
        let base_dir = if raw_parent
            .file_name()
            .is_some_and(|n| n.eq_ignore_ascii_case("Saved"))
            && !raw_parent.join("game.scene.json").is_file()
        {
            raw_parent.parent().unwrap_or(raw_parent).to_path_buf()
        } else {
            raw_parent.to_path_buf()
        };
        let mut config: GameRuntimeConfig =
            std::fs::read_to_string(base_dir.join("game.config.json"))
                .ok()
                .and_then(|raw| serde_json::from_str(&raw).ok())
                .unwrap_or_default();
        let urban_tier = std::env::var("RDE_BENCH_QUALITY")
            .ok()
            .and_then(|v| engine_world::building_m65::UrbanQualityTier::from_str_opt(&v))
            .unwrap_or(engine_world::building_m65::UrbanQualityTier::High);
        let urban_policy = urban_tier.policy();
        if let Some(value) = std::env::var_os("RDE_RUNTIME_ANIMATION_LOD") {
            config.animation_lod_strides = (value == "1").then_some(urban_policy.animation_lod_strides);
        } else if config.animation_lod_strides.is_none() {
            config.animation_lod_strides = Some(urban_policy.animation_lod_strides);
        }
        if let Some(w) = std::env::var("RDE_BENCH_WIDTH").ok().and_then(|v| v.parse::<u32>().ok()) {
            config.window_width = w.clamp(640, 7680);
        }
        if let Some(h) = std::env::var("RDE_BENCH_HEIGHT").ok().and_then(|v| v.parse::<u32>().ok()) {
            config.window_height = h.clamp(360, 4320);
        }
        let benchmark = RuntimeBenchmark::from_env();
        if benchmark.is_some() {
            config.fullscreen = false;
            config.lock_cursor = false;
            config.enable_splash_screen = false;
            config.frame_pacing.fps_cap = 0;
            config.frame_pacing.background_throttling = false;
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
        let mut packaged_materials = HashSet::new();
        let mats_path = base_dir.join("game.materials.json");
        if let Ok(text) = std::fs::read_to_string(&mats_path) {
            if let Ok(mats) = serde_json::from_str::<Vec<Material>>(&text) {
                let mut lib = ctx.materials.write();
                for m in mats {
                    packaged_materials.insert(m.name.clone());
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
        let mut hydrated_city_metrics = engine_world::urban_scene::HydratedDistrictMetrics::default();
        if let Ok(loaded) = World::load_from_file(&scene_path) {
            ctx.logger.info(
                "Runtime",
                format!("Loaded packaged level '{}'", scene_path.display()),
            );
            *ctx.world.write() = loaded;
            // Mandato 60 Addendum P0-01 / P0-06: Hydrate procedural urban buildings, roads, roofs,
            // OSM sidewalks, architectural details, Saved/materials, and Content/Models/*.glb BEFORE
            // collider sync so Standalone & Project runs have 100% parity with Editor/PIE!
            hydrated_city_metrics =
                engine_world::urban_scene::hydrate_procedural_urban_district(&ctx, &base_dir);
            if hydrated_city_metrics.buildings_loaded > 0 || hydrated_city_metrics.meshes_hydrated > 0 {
                ctx.logger.info(
                    "CityHydration",
                    format!(
                        "Hydrated urban district: {} buildings, {} roads, {}/{} tiles, {} meshes, {} Saved materials",
                        hydrated_city_metrics.buildings_loaded,
                        hydrated_city_metrics.roads_loaded,
                        hydrated_city_metrics.active_tiles,
                        hydrated_city_metrics.indexed_tiles,
                        hydrated_city_metrics.meshes_hydrated,
                        hydrated_city_metrics.materials_loaded
                    ),
                );
            }
            // Import any 3D static models under Content/Models (and Content/*) not yet in cooked_meshes
            let content_root = base_dir.join("Content");
            if let Ok(folders) = std::fs::read_dir(&content_root) {
                for f_entry in folders.flatten() {
                    let fpath = f_entry.path();
                    let fname = f_entry.file_name().to_string_lossy().to_ascii_lowercase();
                    if fpath.is_dir() && fname != "characters" && fname != "animations" {
                        if let Ok(files) = std::fs::read_dir(&fpath) {
                            for file in files.flatten() {
                                let fp = file.path();
                                if engine_assets::classify_asset_path(&fp)
                                    == engine_assets::ImportedAssetKind::Model3D
                                {
                                    if let Ok(bundle) = engine_assets::import_model(&fp) {
                                        let mut mats = ctx.materials.write();
                                        for m in bundle.materials {
                                            if mats.get(&m.name).is_none() {
                                                mats.insert(m);
                                            }
                                        }
                                        drop(mats);
                                        let mut reg = ctx.asset_registry.write();
                                        for md in bundle.meshes {
                                            if !reg.contains_mesh(&md.name) {
                                                reg.register_mesh(md.name.clone(), md, false);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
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
        let has_survival_inventory = config.project_template == "SurvivalHorror";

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
        spawn_pos = snap_position_to_ground(&mut physics, spawn_pos);
        player_ctrl.position = spawn_pos;
        player_ctrl.ground_y = spawn_pos.y;
        player_ctrl.grounded = true;
        {
            let mut w = ctx.world.write();
            if let Some(pid) = w.find_by_name("Remy_Player").map(|e| e.id) {
                if let Some(pe) = w.get_mut(pid) {
                    pe.transform.position = spawn_pos;
                    pe.transform.rotation = Quat::from_rotation_y(spawn_yaw);
                }
            }
        }
        let weapon_socket: Option<WeaponSocketConfig> =
            match std::fs::read_to_string(base_dir.join("Content/Data/weapon_socket.json")) {
                Ok(raw) => match serde_json::from_str::<WeaponSocketConfig>(&raw) {
                    Ok(cfg) => {
                        ctx.logger.info(
                            "WeaponSocket",
                            format!("Loaded socket config for '{}' (holster={}, hand={})", cfg.entity_name, cfg.holster_bone, cfg.hand_bone),
                        );
                        Some(cfg)
                    }
                    Err(err) => {
                        ctx.logger.warn("WeaponSocket", format!("Failed to parse weapon_socket.json: {err}"));
                        None
                    }
                },
                Err(_) => None,
            };

        // 6. Load Animated Player Rig (data-driven `protagonist.json` character_model, or fallback `Remy.glb`)
        let protagonist_rig_cfg: ProtagonistRigConfig =
            std::fs::read_to_string(base_dir.join("Content/Data/protagonist.json"))
                .ok()
                .and_then(|raw| serde_json::from_str(&raw).ok())
                .unwrap_or_default();
        let movement_profile = std::fs::read(base_dir.join("Content/Data/character_movement_profile.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<engine_gameplay::character_locomotion::CharacterMovementProfile>(&bytes).ok())
            .filter(|p| p.walk_speed_m_s > 0.0 && p.walk_speed_m_s < p.run_speed_m_s
                && p.run_speed_m_s <= p.sprint_speed_m_s && p.sprint_speed_m_s <= 30.0);
        let custom_model_path = std::env::var("RDE_PROTAGONIST_MODEL_OVERRIDE")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .map(|p| {
                let pb = std::path::PathBuf::from(&p);
                if pb.is_absolute() { pb } else { base_dir.join(pb) }
            })
            .filter(|p| p.exists())
            .or_else(|| {
                protagonist_rig_cfg
                    .character_model
                    .as_deref()
                    .map(|rel| base_dir.join(rel))
                    .filter(|p| p.exists())
            });
        let force_original_gltf_mat = std::env::var_os("RDE_ORIGINAL_GLTF_MATERIAL")
            .is_some_and(|v| v == "1");
        let shading_override = std::env::var("RDE_MATERIAL_SHADING_OVERRIDE").ok();
        let remy_dir = Self::resolve_remy_dir(&base_dir);
        let player_glb_path = custom_model_path
            .clone()
            .or_else(|| remy_dir.as_ref().map(|d| d.join("Remy.glb")));
        let using_custom_rig = custom_model_path.is_some();
        let mut remy_skel = None;
        let mut remy_sm = None;
        let mut remy_clips = BTreeMap::new();
        let mut remy_morph_tracks = BTreeMap::new();
        let mut remy_parts = Vec::new();
        let mut player_rig_scale = 1.0_f32;
        let mut player_foot_ik = None;
        if let Some(ref glb_path) = player_glb_path {
            if ctx.world.read().find_by_name("Remy_Player").is_some() {
                if let Ok(bundle) = import_gltf(glb_path).inspect_err(|error| {
                    ctx.logger.warn(
                        "Animation",
                        format!("Could not load player rig '{}': {error:#}", glb_path.display()),
                    );
                }) {
                    {
                        let mut mats = ctx.materials.write();
                        let desired_sm = shading_override
                            .as_deref()
                            .or(protagonist_rig_cfg.character_shading_model.as_deref());
                        for m in &bundle.materials {
                            // Always register an untouched `gltf_orig_<name>` copy for Original Material Mode (`WS26`).
                            let mut orig_copy = m.clone();
                            orig_copy.name = format!("gltf_orig_{}", m.name);
                            orig_copy.shading_model =
                                engine_core::material::MaterialShadingModel::DefaultLit;
                            mats.insert(orig_copy);

                            let mut mat = m.clone();
                            if force_original_gltf_mat {
                                mat.name = format!("gltf_orig_{}", m.name);
                                if std::env::var_os("RDE_DISABLE_NORMAL_MAPS")
                                    .is_some_and(|v| v == "1")
                                {
                                    mat.normal_texture = None;
                                }
                                mat.shading_model = match shading_override.as_deref() {
                                    Some("anime") | Some("StylizedAnime") => {
                                        engine_core::material::MaterialShadingModel::StylizedAnime
                                    }
                                    _ => engine_core::material::MaterialShadingModel::DefaultLit,
                                };
                                mats.insert(mat);
                            } else {
                                if let Some(sm_str) = desired_sm {
                                    mat.shading_model = match sm_str {
                                        "pbr" | "DefaultLit" | "StandardPbr" => {
                                            engine_core::material::MaterialShadingModel::DefaultLit
                                        }
                                        "anime" | "StylizedAnime" => {
                                            engine_core::material::MaterialShadingModel::StylizedAnime
                                        }
                                        "Subsurface" => {
                                            engine_core::material::MaterialShadingModel::Subsurface
                                        }
                                        _ => mat.shading_model,
                                    };
                                }
                                if !packaged_materials.contains(&mat.name)
                                    || protagonist_rig_cfg.character_material.is_none()
                                {
                                    mats.insert(mat);
                                }
                            }
                        }
                        if !force_original_gltf_mat {
                            if let (Some(ref target_mat), Some(sm_str)) =
                                (&protagonist_rig_cfg.character_material, desired_sm)
                            {
                                if let Some(existing) = mats.get_mut(target_mat) {
                                    existing.shading_model = match sm_str {
                                        "pbr" | "DefaultLit" | "StandardPbr" => {
                                            engine_core::material::MaterialShadingModel::DefaultLit
                                        }
                                        "anime" | "StylizedAnime" => {
                                            engine_core::material::MaterialShadingModel::StylizedAnime
                                        }
                                        _ => existing.shading_model,
                                    };
                                }
                            }
                        }
                    }
                    if let Some(skel) = bundle.skeletons.into_iter().next() {
                        let mut sm = AnimStateMachine::new("Idle");
                        let mut morph_animations = bundle.morph_animations;
                        for mut clip in bundle.animations {
                            let lower = clip.name.to_lowercase();
                            let cname = if lower.contains("walk") {
                                "Walk".to_string()
                            } else if lower.contains("run") {
                                "Run".to_string()
                            } else if lower.contains("idle") {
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
                            clip.looping = matches!(cname.as_str(), "Idle" | "Walk" | "Run");
                            sm.state_clips.insert(cname.clone(), cname.clone());
                            remy_clips.insert(cname, clip);
                        }
                        // CLI packages carry the companion clip without the Remy character mesh.
                        let fast_run = base_dir.join("Content/Animations/FastRun.glb");
                        if !remy_clips.contains_key("Run") && fast_run.is_file() {
                            if let Some(mut clip) = import_gltf_animations_for_skeleton(&fast_run, &skel)
                                .ok().and_then(|v| v.into_iter().next())
                            {
                                clip.name = "Run".into();
                                clip.looping = true;
                                sm.state_clips.insert("Run".into(), "Run".into());
                                remy_clips.insert("Run".into(), clip);
                            }
                        }
                        // Retarget companion Mixamo GLB clips for any missing locomotion states (e.g. Idle on Meshy GLB)
                        if let Some(ref rdir) = remy_dir {
                            if !remy_clips.contains_key("Idle") {
                                for idle_src in ["Idle.glb", "Remy.glb"] {
                                    let ipath = rdir.join(idle_src);
                                    if ipath.exists() {
                                        if let Ok(extra) =
                                            import_gltf_animations_for_skeleton(&ipath, &skel)
                                        {
                                            if let Some(mut clip) = extra
                                                .into_iter()
                                                .find(|c| c.name.to_lowercase().contains("idle"))
                                            {
                                                clip.name = "Idle".into();
                                                clip.looping = true;
                                                sm.state_clips.insert("Idle".into(), "Idle".into());
                                                remy_clips.insert("Idle".into(), clip);
                                                ctx.logger.info(
                                                    "Animation",
                                                    format!("Retargeted Idle clip from {idle_src} onto player skeleton"),
                                                );
                                                break;
                                            }
                                        }
                                    }
                                }
                            }
                            for (fname, canonical, looping) in [
                                ("FastRun.glb", "Run", true),
                                ("PistolIdle.glb", "PistolIdle", true),
                                ("Shooting.glb", "Shooting", false),
                            ] {
                                if remy_clips.contains_key(canonical) {
                                    continue;
                                }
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
                        }
                        let content = base_dir.join("Content");
                        match engine_assets::player_clips::declared(&content) {
                            Ok(entries) => for (tag, rel) in entries {
                                let path = match engine_assets::player_clips::resolve_clip_source(&content, &rel) {
                                    Ok(path) => path,
                                    Err(e) => {
                                        ctx.logger.warn("Animation", format!("Player clip {tag} unavailable ({}): {e}", rel.display()));
                                        continue;
                                    }
                                };
                                let result = engine_assets::fbx_binary_anim::import_binary_fbx_animation(
                                    &path, Some(&tag), Some(&skel),
                                );
                                match result {
                                    Ok((_, mut clip, report)) if report.retargeted_tracks > 0
                                        && clip.duration > 0.0 && !clip.tracks.is_empty() => {
                                        let tl = tag.to_ascii_lowercase();
                                        clip.looping = tl.starts_with("idle")
                                            || tl.starts_with("walk")
                                            || tl.starts_with("run")
                                            || tl == "sprint"
                                            || tl == "combatidle"
                                            || tl.starts_with("crouchidle")
                                            || tl.starts_with("crouchwalk")
                                            || tl.starts_with("block")
                                            || tl.starts_with("guitarplaying")
                                            || tl == "playingdrums"
                                            || tl == "dialoguegesture"
                                            || tl == "sitting"
                                            || tl == "climbing"
                                            || tl == "rightshimmy"
                                            || tl == "hitstunned";
                                        clip.name = tag.clone();
                                        ctx.logger.info("Animation", format!(
                                            "Player clip {tag}: {} tracks, {:.2}s",
                                            report.retargeted_tracks, clip.duration
                                        ));
                                        // MARCO-A02-RECOVERY: Preserve fast, seamless Run/Sprint clip (e.g. FastRun.glb ~4.87 m/s)
                                        // if a declared Run/Sprint FBX is actually a slow jog (< 3.0 m/s); keep the jog as "Jog".
                                        let preserve_fast_run = matches!(tag.as_str(), "Run" | "Sprint")
                                            && remy_clips.contains_key("Run")
                                            && engine_animation::root_motion::compute_clip_natural_stride_speed(&skel, &clip, 1.0)
                                                .is_some_and(|nat| nat < 3.0);
                                        if preserve_fast_run {
                                            let mut jog = clip;
                                            jog.name = "Jog".into();
                                            sm.state_clips.entry("Jog".into()).or_insert_with(|| "Jog".into());
                                            remy_clips.entry("Jog".into()).or_insert(jog);
                                            if tag == "Sprint" && !remy_clips.contains_key("Sprint") {
                                                if let Some(mut fast) = remy_clips.get("Run").cloned() {
                                                    fast.name = "Sprint".into();
                                                    fast.looping = true;
                                                    sm.state_clips.insert("Sprint".into(), "Sprint".into());
                                                    remy_clips.insert("Sprint".into(), fast);
                                                }
                                            }
                                        } else {
                                            sm.state_clips.insert(tag.clone(), tag.clone());
                                            remy_clips.insert(tag, clip);
                                        }
                                    }
                                    Ok(_) => ctx.logger.warn("Animation", format!("Unmapped clip {tag}")),
                                    Err(e) => ctx.logger.warn("Animation", format!("Clip {tag}: {e}")),
                                }
                            },
                            Err(e) => ctx.logger.warn("Animation", e),
                        }
                        let mut min_y = f32::INFINITY;
                        let mut max_y = f32::NEG_INFINITY;
                        let mut mesh_part_specs = Vec::new();
                        {
                            let mut reg = ctx.asset_registry.write();
                            for mut md in bundle.meshes {
                                if using_custom_rig && protagonist_rig_cfg.separate_hands_from_legs {
                                    let count = engine_animation::player_skin::separate_hands_from_legs(&mut md, &skel);
                                    ctx.logger.info("Skinning", format!("Separated hand and leg weights on {count} vertices"));
                                }
                                if using_custom_rig {
                                    let w_rep = engine_animation::skinning::repair_humanoid_torso_shoulder_weights(&mut md, &skel);
                                    if w_rep.contralateral_leaks_fixed > 0 || w_rep.midline_torso_rebalanced > 0 {
                                        ctx.logger.info(
                                            "Skinning",
                                            format!(
                                                "Repaired humanoid torso/shoulder skin weights: contra_fixed={}, midline_rebalanced={}, Spine2 {}->{}, RShoulder {}->{}",
                                                w_rep.contralateral_leaks_fixed,
                                                w_rep.midline_torso_rebalanced,
                                                w_rep.spine2_influenced_before,
                                                w_rep.spine2_influenced_after,
                                                w_rep.right_shoulder_influenced_before,
                                                w_rep.right_shoulder_influenced_after
                                            ),
                                        );
                                    }
                                    let coat_relaxed = engine_animation::player_skin::relax_long_garment_cross_leg_weights(&mut md, &skel);
                                    if coat_relaxed > 0 {
                                        ctx.logger.info("Skinning", format!("Relaxed cross-leg coat weights on {coat_relaxed} vertices"));
                                    }
                                    if protagonist_rig_cfg.skin_smoothing_passes > 0 {
                                        engine_animation::player_skin::smooth_weights_preserving_fingers(
                                            &mut md,
                                            &skel,
                                            protagonist_rig_cfg.skin_smoothing_passes.min(2),
                                        );
                                    }
                                }
                                let aabb = md.aabb();
                                min_y = min_y.min(aabb.min.y);
                                max_y = max_y.max(aabb.max.y);
                                let key = format!("Remy_{}", md.name);
                                let mat_name = if force_original_gltf_mat {
                                    format!("gltf_orig_{}", md.material_name)
                                } else {
                                    protagonist_rig_cfg
                                        .character_material
                                        .clone()
                                        .unwrap_or_else(|| md.material_name.clone())
                                };
                                reg.register_mutable_mesh(key.clone(), md.clone());
                                reg.register_mutable_mesh(md.name.clone(), md.clone());
                                mesh_part_specs.push((key.clone(), mat_name));
                                remy_parts.push((key, md));
                            }
                        }
                        if using_custom_rig {
                            let raw_h = (max_y - min_y).max(0.01);
                            let target_scale = protagonist_rig_cfg
                                .character_scale
                                .unwrap_or_else(|| 1.80 / raw_h);
                            player_rig_scale = target_scale;
                            let mut w = ctx.world.write();
                            if let Some(root_id) = w.find_by_name("Remy_Player").map(|e| e.id) {
                                if let Some(root) = w.get_mut(root_id) {
                                    root.transform.scale = Vec3::splat(target_scale);
                                }
                                let old_children: Vec<EntityId> = w
                                    .entities
                                    .values()
                                    .filter(|e| {
                                        e.parent == Some(root_id)
                                            || e.tags.iter().any(|t| t == "RemyPart")
                                    })
                                    .map(|e| e.id)
                                    .collect();
                                for cid in old_children {
                                    w.despawn(cid);
                                }
                                for (idx, (mesh_key, mat_name)) in mesh_part_specs.iter().enumerate() {
                                    let mut child = Entity::new(format!("Remy_Part_{idx}"))
                                        .with_mesh(mesh_key.clone(), mat_name.clone());
                                    child.parent = Some(root_id);
                                    child.active = show_third_person_body;
                                    child.tags.insert("RemyPart".into());
                                    child.tags.insert("CharacterVisual".into());
                                    child.tags.insert("NoCollision".into());
                                    w.spawn(child);
                                }
                                ctx.logger.info(
                                    "Animation",
                                    format!(
                                        "Mounted custom protagonist '{}' (height={raw_h:.2}m, scale={target_scale:.3}, parts={})",
                                        glb_path.display(),
                                        mesh_part_specs.len()
                                    ),
                                );
                            }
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
                        if let Some(source) = protagonist_rig_cfg.sprint_clip.as_deref() {
                            if let Some(mut sprint) = remy_clips.get(source).cloned() {
                                sprint.looping = true;
                                remy_clips.insert("Sprint".into(), sprint);
                                if let Some(track) = remy_morph_tracks.get(source).cloned() {
                                    remy_morph_tracks.insert("Sprint".into(), track);
                                }
                            }
                        }
                        let diag_summary = engine_animation::rig_standard::prepare_rig_clips_with_optional_channels(
                            &skel,
                            &mut remy_clips,
                        );
                        ctx.logger.info("Animation", diag_summary);
                        let mut solver = engine_animation::procedural_ik::FootPlacementIkSolver::from_humanoid_skeleton(&skel);
                        solver.calibrate_sole_heights_from_mesh_min_y(&skel, min_y);
                        player_foot_ik = Some(solver);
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
                            if packaged_materials.contains(&m.name) {
                                continue;
                            }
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

        // WS80: Generic Animated Skeletal Character Crowd Stress Spawner (`RDE_NPC_STRESS_COUNT=1|10|25|50|100`)
        if let Ok(stress_str) = std::env::var("RDE_NPC_STRESS_COUNT") {
            if let Ok(target_total) = stress_str.trim().parse::<usize>() {
                // `target_total` includes protagonist (1) + `target_total - 1` animated skeletal NPCs
                let extra_npcs = target_total.saturating_sub(1 + zombies.len());
                if extra_npcs > 0 {
                    if let Some(ref p_skel) = remy_skel {
                        let mat_name = protagonist_rig_cfg
                            .character_material
                            .clone()
                            .unwrap_or_else(|| "palermo_anime_salvo_ironclad".into());
                        let cols = (extra_npcs as f32).sqrt().ceil().max(1.0) as usize;
                        for idx in 0..extra_npcs {
                            let row = idx / cols;
                            let col = idx % cols;
                            let ox = ((col as f32) - (cols as f32 - 1.0) * 0.5) * 1.65;
                            let oz = -3.2 - (row as f32) * 1.75;
                            let mut npc_pos = spawn_pos + Vec3::new(ox, 0.0, oz);
                            npc_pos = snap_position_to_ground(&mut physics, npc_pos);

                            let mut root_e = Entity::new(format!("StressNPC_{:03}", idx + 1));
                            root_e.transform.position = npc_pos;
                            root_e.transform.scale = Vec3::splat(player_rig_scale);
                            let root_id = ctx.world.write().spawn(root_e);

                            let mut parts = Vec::new();
                            let mut visual_entities = Vec::new();
                            {
                                let mut reg = ctx.asset_registry.write();
                                let mut w = ctx.world.write();
                                for (p_i, (_, base_md)) in remy_parts.iter().enumerate() {
                                    let mkey = format!("StressNPC_{:03}_Part_{p_i}", idx + 1);
                                    reg.register_mutable_mesh(mkey.clone(), base_md.clone());
                                    let mut child = Entity::new(mkey.clone())
                                        .with_mesh(mkey.clone(), mat_name.clone());
                                    child.parent = Some(root_id);
                                    child.tags.insert("CharacterVisual".into());
                                    child.tags.insert("NoCollision".into());
                                    child.tags.insert("SkeletalCharacterPart".into());
                                    visual_entities.push(w.spawn(child));
                                    parts.push((mkey, base_md.clone()));
                                }
                            }
                            zombies.push(RuntimeZombie {
                                entity_id: root_id,
                                display_name: format!("Crowd NPC {:02}", idx + 1),
                                parts,
                                skel: p_skel.clone(),
                                clips: remy_clips.clone(),
                                anim_time: (idx as f32) * 0.37,
                                death_time: 0.0,
                                walk_speed: 0.0, // Keep stress grid in camera frustum while evaluating full skeletal animation + GPU skinning!
                                aggro_range: 0.5,
                                hp: 100.0,
                                max_hp: 100.0,
                                alive: true,
                                spawn_pos: npc_pos,
                                attack_cooldown: 99.0,
                                crowd_active: true,
                                visual_entities,
                                animation_lod: config.animation_lod_strides.map(|_| {
                                    engine_animation::lod_scheduler::CharacterAnimLodCache::new(
                                        p_skel,
                                        (100 + idx) as u32,
                                    )
                                }),
                                previous_visual_state: None,
                            });
                        }
                        ctx.logger.info(
                            "StressTest",
                            format!(
                                "Spawned {} animated skeletal stress NPCs (total active characters = {})",
                                extra_npcs,
                                1 + zombies.len()
                            ),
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
        let city = RuntimeCity::open(&base_dir, urban_policy.main_thread_install_budget_ms)
            .unwrap_or_else(|error| {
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
        let mut building_picking_index = Vec::new();
        // Mandato 68-BIS (WS02): Authoritative EditableWorldDocument loader with explicit diagnostics
        // (never silently falls back on parse/schema failure, and deduplicates legacy CityHydration buildings).
        match engine_world::world_doc_m66::EditableWorldDocument::try_load_from_project_result(&base_dir) {
            Err(err) => {
                ctx.logger.error(
                    "M67AProductionWorld",
                    format!(
                        "AUTHORITATIVE PRODUCTION WORLD FAILED TO LOAD (base_dir={}): {err}",
                        base_dir.display()
                    ),
                );
            }
            Ok(None) => {
                ctx.logger.warn(
                    "M67AProductionWorld",
                    format!(
                        "No canonical *.rde_world.json found under {}/Content/Data — running legacy scene/CityHydration only",
                        base_dir.display()
                    ),
                );
            }
            Ok(Some(m66_doc)) => {
            {
                let mut mats = ctx.materials.write();
                for p in engine_world::geometry_m65::GlbPbrMaterial::default_palette() {
                    if mats.get(&p.name).is_none() {
                        let surf = if p.name.contains("glass") {
                            engine_core::material::PhysicalSurfaceType::Glass
                        } else if p.name.contains("iron") || p.name.contains("metal") {
                            engine_core::material::PhysicalSurfaceType::Metal
                        } else if p.name.contains("wood") {
                            engine_core::material::PhysicalSurfaceType::Wood
                        } else {
                            engine_core::material::PhysicalSurfaceType::Concrete
                        };
                        let mut m = engine_core::material::Material::preset(&p.name, surf);
                        m.base_color = p.base_color;
                        m.metallic = p.metallic;
                        m.roughness = p.roughness;
                        mats.insert(m);
                    }
                }
            }
            let align = m66_doc.audit_terrain_alignment();
            let active_b = m66_doc.active_building_count();
            let mut prev_lods = std::collections::HashMap::new();
            let batched = m66_doc.materialize_batched_around(
                [0.0, 0.0],
                &urban_policy,
                &mut prev_lods,
                20.0,
            );
            let mut spawned_cols = 0usize;
            for chunk in &batched.chunks {
                ctx.insert_mesh(&chunk.chunk_id, chunk.mesh.clone());
                let mut ent = Entity::new(&chunk.chunk_id)
                    .with_mesh(&chunk.chunk_id, &chunk.material_name)
                    .with_tag("CityLayer")
                    .with_tag("NoCollision");
                if !chunk.cast_shadows {
                    ent = ent.with_tag("NoShadow");
                }
                ctx.world.write().spawn(ent);
            }
            for (bid, col) in &batched.colliders {
                let eid = ctx
                    .world
                    .write()
                    .spawn(Entity::new(&format!("col_{}_{}", bid, col.label)));
                let he = Vec3::from_array(col.half_extents).max(Vec3::splat(0.05));
                physics.add_mesh_aabb_collider(
                    eid,
                    Vec3::from_array(col.center),
                    Quat::IDENTITY,
                    Vec3::ONE,
                    engine_core::mesh::Aabb { min: -he, max: he },
                    BodyKind::Static,
                );
                spawned_cols += 1;
            }
            building_picking_index = batched.picking_index;
            // Mandato 68-BIS (WS02): Deduplicate legacy CityHydration building meshes & colliders
            // when authoritative EditableWorldDocument buildings are materialized (zero double-buildings / double-overdraw!).
            if batched.building_count > 0 {
                let mut dedup_ids = Vec::new();
                {
                    let mut w = ctx.world.write();
                    for ent in w.entities.values_mut() {
                        let is_legacy_bldg = ent.name.starts_with("Edifici_Noce_")
                            || ent.mesh.as_deref().is_some_and(|m| {
                                m.starts_with("urban_buildings_") || m == "urban_building_roofs"
                            });
                        if is_legacy_bldg {
                            ent.active = false;
                            dedup_ids.push(ent.id);
                        }
                    }
                }
                for eid in &dedup_ids {
                    physics.remove_body(*eid);
                }
                if !dedup_ids.is_empty() {
                    ctx.logger.info(
                        "M67AProductionWorld",
                        format!(
                            "Deduplicated {} legacy CityHydration building entity/collider group(s) in favor of authoritative EditableWorldDocument",
                            dedup_ids.len()
                        ),
                    );
                }
            }
            // Note: Streets/sidewalks at Piazza Noce are already rendered cleanly at y=0.0 by CityHydration;
            // M67-A roads provide editable spline metadata & traffic graph without floating overlaps.
            ctx.logger.info(
                "M67AProductionWorld",
                format!(
                    "Materialized {} [{} / {}] around Piazza Noce [0,0] (r={:.0}m): {}/{} buildings ({} GPU batches, LOD={:?}), {} components, {} tris, {} colliders, floating={}",
                    m66_doc.world_name,
                    urban_policy.tier.label(),
                    urban_policy.tier.target_hardware_hint(),
                    urban_policy.stream_radius_m,
                    batched.building_count,
                    active_b,
                    batched.chunks.len(),
                    batched.lod_counts,
                    batched.total_components,
                    batched.total_triangles,
                    spawned_cols,
                    align.floating_buildings
                ),
            );
            }
        }
        let action_rpg = None;
        let show_menu_initially = std::env::var_os("RDE_SKIP_MAIN_MENU").is_none()
            && benchmark.is_none()
            && (std::env::var_os("RDE_RUNTIME_CAPTURE").is_none()
                || std::env::var_os("RDE_FORCE_MAIN_MENU").is_some());
        let mut m50_ui_backend =
            engine_ui::egui_backend::DragonUiEguiBackend::new(Some(base_dir.clone()));
        let m50_session = if !has_survival_inventory
            && engine_gameplay::m50_unified_session::UnifiedGameplaySession::project_uses_unified_session(&base_dir)
        {
            // When UnifiedGameplaySession owns NPC spawning via `SkeletalNpcFleet`, deactivate legacy `Zombie_*` placeholder child entities
            {
                let mut w = ctx.world.write();
                for ent in w.entities.values_mut() {
                    if ent.mesh.as_deref().is_some_and(|m| m.starts_with("Zombie_")) {
                        ent.active = false;
                    }
                }
            }
            let mut sess = engine_gameplay::m50_unified_session::UnifiedGameplaySession::load_from_project_dir(
                &base_dir,
                &ctx,
                show_menu_initially,
            );
            sess.loaded_player_clips = Some(remy_clips.iter()
                .filter(|(_, c)| c.duration.is_finite() && c.duration >= 0.08 && !c.tracks.is_empty())
                .map(|(key, _)| key.clone()).collect());
            sess.ensure_world_entities_spawned(&ctx, Some(&mut physics), zombies.is_empty());
            ctx.logger.info(
                "UnifiedSession",
                format!(
                    "Loaded M50 UnifiedGameplaySession '{}' ({} NPCs, {} quests, {} dialogues, {} GIS streets)",
                    sess.project_title,
                    sess.npcs.active_npcs.len(),
                    sess.quests.assets.len(),
                    sess.compiled_dialogues.len(),
                    sess.ui.cartography.roads.len(),
                ),
            );
            Some(sess)
        } else {
            m50_ui_backend.set_project_root(Some(base_dir.clone()));
            None
        };
        let last_synced_entity_count = ctx.world.read().entities.len();
        let action_sounds = action_sounds::ActionSounds::load(&base_dir.join("Content"))
            .unwrap_or_else(|error| {
                ctx.logger.warn("Audio", format!("Action sounds: {error}"));
                Default::default()
            });
        let protagonist_contracts =
            engine_animation::contract_validator::AnimationContractValidator::standard_protagonist_contracts();
        if !remy_clips.is_empty() {
            let contract_rep =
                engine_animation::contract_validator::AnimationContractValidator::validate_library(
                    &remy_clips,
                    &protagonist_contracts,
                );
            if contract_rep.is_certified() {
                ctx.logger.info(
                    "AnimationContract",
                    format!(
                        "Player mandatory clip checks passed: {}/{} total satisfied ({} direct, {} via alias)",
                        contract_rep.satisfied_direct + contract_rep.satisfied_via_alias,
                        contract_rep.checked_contracts,
                        contract_rep.satisfied_direct,
                        contract_rep.satisfied_via_alias
                    ),
                );
            }
            for v in &contract_rep.violations {
                    if v.mandatory {
                        ctx.logger.error(
                            "AnimationContract",
                            format!("Mandatory contract violation [{}]: {}", v.canonical_key, v.reason),
                        );
                    } else {
                        ctx.logger.warn("AnimationContract", format!("Player [{}]: {}", v.canonical_key, v.reason));
                    }
            }
        }
        let game = Self {
            action_sounds,
            city,
            urban_policy,
            building_picking_index,
            hydrated_city_metrics,
            protagonist_contracts,
            benchmark,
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
            m50_session,
            m50_ui_backend,
            pending_key_presses: HashSet::new(),
            scripted_held: HashSet::new(),
            lmb_just_pressed: false,
            rmb_just_pressed: false,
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
            combat_hitstop_s: 0.0,
            last_player_reaction_seq: 0,
            footstep_timer: 0.0,
            pistol_muzzle_pos: None,
            pistol_muzzle_dir: None,
            spawn_pos,
            spawn_yaw,
            toast: None,
            player_ctrl,
            movement_profile,
            stride_speeds: BTreeMap::new(),
            remy_skel,
            remy_sm,
            remy_clips,
            remy_morph_tracks,
            instrument_grip: protagonist_rig_cfg.instrument_grip,
            attack_segments_s: protagonist_rig_cfg.attack_segments_s,
            player_limiters: remy_parts.iter()
                .filter(|_| using_custom_rig && protagonist_rig_cfg.limit_skin_strain)
                .map(|(key, mesh)| (key.clone(), engine_animation::player_skin::StrainLimiter::new(mesh)))
                .collect(),
            remy_parts,
            player_rig_scale,
            player_crouched: false,
            player_foot_ik,
            smoothed_foot_ik_weight: 0.92,
            last_support_platform: None,
            player_landing_elapsed_s: 10.0,
            prev_player_grounded: true,
            prev_player_pose: None,
            prev_player_yaw: 0.0,
            player_secondary_motion: engine_animation::secondary_motion::SecondaryMotionSolver::default(),
            weapon_socket,
            weapon_socket_logged: false,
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
        let mut game = game;
        game.reset_player_spawn_state(spawn_pos, spawn_yaw);
        game
    }

    fn reset_player_spawn_state(&mut self, pos: Vec3, yaw: f32) {
        let snapped = snap_position_to_ground(&mut self.physics, pos);
        self.player_ctrl.position = snapped;
        self.player_ctrl.ground_y = snapped.y;
        self.player_ctrl.yaw = yaw;
        self.player_ctrl.cam_yaw = yaw;
        self.player_ctrl.velocity_y = 0.0;
        self.player_ctrl.velocity_xz = Vec3::ZERO;
        self.player_ctrl.external_velocity = Vec3::ZERO;
        self.player_ctrl.grounded = true;
        self.player_ctrl.last_landing_impact_speed = 0.0;
        self.prev_player_grounded = true;
        self.player_landing_elapsed_s = 10.0;
        self.prev_player_pose = None;
        self.prev_player_yaw = yaw;
        self.smoothed_foot_ik_weight = 0.92;
        if let Some(ref mut fik) = self.player_foot_ik {
            fik.reset_runtime_state();
        }
        self.player_secondary_motion =
            engine_animation::secondary_motion::SecondaryMotionSolver::default();
        if let Some(ref mut sm) = self.remy_sm {
            sm.current_state = "Idle".into();
            sm.current_time = 0.0;
            sm.blend_from_state = None;
            sm.blend_elapsed = 0.0;
            sm.blend_from_pose = None;
            sm.set_param("Speed", 0.0);
        }
        let pid = self
            .ctx
            .world
            .read()
            .find_by_name("Remy_Player")
            .map(|e| e.id);
        if let Some(pid) = pid {
            if let Some(pe) = self.ctx.world.write().get_mut(pid) {
                pe.transform.position = snapped;
                pe.transform.rotation = Quat::from_rotation_y(yaw);
            }
        }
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
            // Use the same lighting path as the editor. An explicit capture override
            // leaves both the project file and GPU quality settings untouched.
            let preset_path = self.base_dir.join("Content/Data/lighting_preset.json");
            let requested = std::env::var("RDE_LIGHTING_PRESET").ok()
                .or_else(|| std::fs::read_to_string(&preset_path).ok()
                    .and_then(|raw| serde_json::from_str::<String>(&raw).ok()));
            if let Some(requested) = requested {
                use engine_render::lighting_presets::DirectionalLightingPreset;
                if let Some(preset) = DirectionalLightingPreset::ALL.iter()
                    .find(|p| p.label().eq_ignore_ascii_case(requested.trim())) {
                    preset.apply_to_world(&mut self.ctx.world.write(), &mut renderer.settings);
                    self.ctx.logger.info("Lighting", format!("Applied {}", preset.label()));
                } else {
                    self.ctx.logger.warn("Lighting", format!("Unknown preset {requested}"));
                }
            }
            if self.urban_policy.render_scale < 0.999 {
                renderer.settings.render_scale = self.urban_policy.render_scale;
            }
            if let Ok(vm) = std::env::var("RDE_CAPTURE_VIEW_MODE") {
                use engine_render::view_mode::ViewportMode;
                renderer.settings.view_mode = match vm.to_ascii_lowercase().as_str() {
                    "normals" => ViewportMode::Normals,
                    "basecolor" | "albedo" => ViewportMode::BaseColor,
                    "metallic" => ViewportMode::Metallic,
                    "roughness" => ViewportMode::Roughness,
                    "ao" => ViewportMode::AoOnly,
                    "gi" => ViewportMode::GiOnly,
                    "direct" => ViewportMode::DirectLighting,
                    "unlit" => ViewportMode::Unlit,
                    _ => ViewportMode::Lit,
                };
            }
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

            // Mandato 59-bis WS085 / WS098: Activate project DarkAnimeCinematic rendering preset & bind
            // seamless procedural urban PBR textures onto city materials BEFORE GPU batch upload!
            let render_preset_path = self.base_dir.join("Content/Data/rendering_and_audio_preset.json");
            if let Ok(raw_rp) = std::fs::read_to_string(&render_preset_path) {
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw_rp) {
                    if let Some(rp) = v.get("rendering_preset") {
                        if rp.get("tone_mapper").and_then(|t| t.as_str()).is_some_and(|t| t.eq_ignore_ascii_case("Artistic")) {
                            renderer.settings.tone_mapper = engine_render::color_grading::ToneMapperKind::Artistic;
                            renderer.settings.color_grading =
                                engine_render::color_grading::DarkAnimeGradingProfile::DarkAnimeNeutral.to_settings();
                        }
                        if let Some(exp) = rp.get("exposure").and_then(|e| e.as_f64()) {
                            renderer.settings.exposure = (exp as f32).clamp(0.4, 2.5);
                        }
                        if let Some(bl) = rp.get("bloom_clamp_max").and_then(|b| b.as_f64()) {
                            renderer.settings.bloom_intensity = renderer.settings.bloom_intensity.min(bl as f32);
                        }
                        self.ctx.logger.info(
                            "Rendering",
                            format!(
                                "Activated DarkAnimeCinematic preset (ToneMapper={:?}, Exposure={:.2}, Bloom={:.2})",
                                renderer.settings.tone_mapper,
                                renderer.settings.exposure,
                                renderer.settings.bloom_intensity
                            ),
                        );
                    }
                }
            }
            // Mandato 68: Generic DragonMaterial library loader & semantic binding (`Content/materials/**`)
            let dm_report = engine_assets::dragon_material_pipeline::apply_project_material_libraries(
                &self.ctx,
                &self.base_dir,
            );
            if dm_report.library_materials_registered > 0 {
                self.ctx.logger.info(
                    "DragonMaterial",
                    format!(
                        "Loaded {} material librar(ies): {} materials registered, {} scene slots bound ({} unique library materials applied, missing_refs={})",
                        dm_report.libraries_loaded,
                        dm_report.library_materials_registered,
                        dm_report.scene_materials_bound,
                        dm_report.unique_library_materials_applied,
                        dm_report.missing_texture_refs
                    ),
                );
            }
            // Live Urban Texture Binding (WS089 / WS098): generic scan of `Content/Textures/*` for seamless urban PBR sets
            let tex_root = self.base_dir.join("Content/Textures");
            let urban_tex_dir = std::fs::read_dir(&tex_root)
                .ok()
                .and_then(|rd| {
                    rd.filter_map(|e| e.ok().map(|e| e.path()))
                        .find(|p| p.is_dir() && p.join("asphalt_worn_basecolor.png").is_file())
                });
            if let Some(urban_tex_dir) = urban_tex_dir {
                let mut mats = self.ctx.materials.write();
                let mut bound_urban = 0usize;
                let mat_keys: Vec<String> = mats.list().into_iter().map(|m| m.name.clone()).collect();
                for mk in mat_keys {
                    let ml = mk.to_ascii_lowercase();
                    let tex_stem = if ml.contains("crossing") || ml.contains("lane") {
                        Some("road_crossing_lane")
                    } else if ml.contains("patched") || ml.contains("repair") {
                        Some("asphalt_patched")
                    } else if ml.contains("asphalt_new") {
                        Some("asphalt_new")
                    } else if ml.contains("asphalt") || ml.contains("road") || ml.contains("strada") {
                        Some("asphalt_worn")
                    } else if ml.contains("basolato") || ml.contains("basalt") || ml.contains("piazza") || ml.contains("cobble") {
                        Some("basolato_palermo")
                    } else if ml.contains("curb") || ml.contains("cordol") || ml.contains("billiemi") {
                        Some("sidewalk_curb_stone")
                    } else if ml.contains("sidewalk_concrete") {
                        Some("sidewalk_concrete")
                    } else if ml.contains("sidewalk") || ml.contains("marciapied") || ml.contains("concrete") || ml.contains("cement") {
                        Some("sidewalk_tiles")
                    } else if ml.contains("ochre") || ml.contains("ocra") {
                        Some("plaster_palermo_ochre")
                    } else if ml.contains("rose") || ml.contains("rosa") {
                        Some("plaster_rose_sicily")
                    } else if ml.contains("olive") || ml.contains("sage") {
                        Some("plaster_noce_olive")
                    } else if ml.contains("cream") || ml.contains("ivory") || ml.contains("wall") || ml.contains("muro") {
                        Some("plaster_ivory_aged")
                    } else if ml.contains("plaster") || ml.contains("intonaco") || ml.contains("facade") || ml.contains("edifici") {
                        Some("plaster_warm_stone")
                    } else if ml.contains("travertine") || ml.contains("graniglia") {
                        Some("travertine_marble")
                    } else if ml.contains("maiolica") || ml.contains("ceramic") {
                        Some("ceramic_maiolica")
                    } else if ml.contains("brick") || ml.contains("matton") {
                        Some("brick_weathered")
                    } else if ml.contains("limestone") || ml.contains("monument") || ml.contains("stone") {
                        Some("historic_limestone")
                    } else if ml.contains("zinc") {
                        Some("roof_metal_zinc")
                    } else if ml.contains("roof") || ml.contains("tett") || ml.contains("terracotta") || ml.contains("coppi") {
                        Some("terracotta_roof")
                    } else if ml.contains("balcon") || ml.contains("railing") || ml.contains("fence") {
                        Some("balcony_wrought_iron")
                    } else if ml.contains("door") || ml.contains("porton") || ml.contains("persiana") || ml.contains("walnut") {
                        Some("door_walnut_carved")
                    } else if ml.contains("window") || ml.contains("finestr") {
                        Some("window_frame_alumin")
                    } else if ml.contains("shutter_noce_brown") || ml.contains("roller") {
                        Some("shutter_noce_brown")
                    } else if ml.contains("shutter") || ml.contains("serranda") || ml.contains("lampione") {
                        Some("urban_metal_shutter")
                    } else {
                        None
                    };
                    if let Some(stem) = tex_stem {
                        if let Some(m) = mats.get_mut(&mk) {
                            if m.albedo_texture.is_none() {
                                let bc = urban_tex_dir.join(format!("{stem}_basecolor.png"));
                                let nm = urban_tex_dir.join(format!("{stem}_normal.png"));
                                let orm = urban_tex_dir.join(format!("{stem}_orm.png"));
                                if bc.is_file() {
                                    m.albedo_texture = Some(bc.to_string_lossy().into_owned());
                                    if nm.is_file() {
                                        m.normal_texture = Some(nm.to_string_lossy().into_owned());
                                    }
                                    if orm.is_file() {
                                        m.metallic_roughness_texture = Some(orm.to_string_lossy().into_owned());
                                    }
                                    bound_urban += 1;
                                }
                            }
                        }
                    }
                }
                if bound_urban > 0 {
                    self.ctx.logger.info(
                        "MaterialBind",
                        format!("Bound seamless urban PBR texture sets to {bound_urban} live urban material(s)"),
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
                        let authored_albedo = mats.get(&mname)
                            .and_then(|m| m.albedo_texture.as_deref())
                            .is_some_and(|path| self.base_dir.join(path).is_file());
                        if let Some(pref) = prefix.filter(|_| !authored_albedo) {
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
                            engine_core::material_packs::resolve_engine_texture(&p)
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
            let uploaded_texture_sets = pbr_batch.len();
            renderer.queue_scene_material_maps(pbr_batch, Some(&self.base_dir));

            // Mandato 60 Addendum P0-05: Runtime City Integrity Report on every Standalone startup
            {
                let total_entities = self.ctx.world.read().entities.len();
                let mut missing_meshes = Vec::new();
                {
                    let world_ro = self.ctx.world.read();
                    let reg_ro = self.ctx.asset_registry.read();
                    for ent in world_ro.entities.values() {
                        if !ent.active {
                            continue;
                        }
                        if let Some(ref mname) = ent.mesh {
                            if !reg_ro.contains_mesh(mname) {
                                missing_meshes.push(format!("{}:{}", ent.name, mname));
                            }
                        }
                    }
                }
                let meshes_registered = self.ctx.asset_registry.read().mesh_count();
                let materials_loaded = self.ctx.materials.read().len();
                let phys_m = self.physics.metrics();
                let npcs_spawned = self
                    .m50_session
                    .as_ref()
                    .map(|s| s.npcs.active_npcs.len())
                    .unwrap_or(self.zombies.len());
                let tiles_indexed = self
                    .city
                    .as_ref()
                    .map(|c| c.manager.indexed_tiles.len())
                    .unwrap_or(self.hydrated_city_metrics.indexed_tiles);
                let manifest_path = self.base_dir.join("game.world_manifest.json");
                let mut manifest_discrepancies = Vec::new();
                if let Ok(raw_m) = std::fs::read_to_string(&manifest_path) {
                    if let Ok(mv) = serde_json::from_str::<serde_json::Value>(&raw_m) {
                        if let Some(exp_b) = mv["expected_buildings"].as_u64() {
                            if (self.hydrated_city_metrics.buildings_loaded as u64) < exp_b {
                                manifest_discrepancies.push(format!(
                                    "buildings_loaded {} < manifest expected {}",
                                    self.hydrated_city_metrics.buildings_loaded, exp_b
                                ));
                            }
                        }
                        if let Some(exp_t) = mv["expected_tiles"].as_u64() {
                            if (tiles_indexed as u64) < exp_t {
                                manifest_discrepancies.push(format!(
                                    "tiles_indexed {} < manifest expected {}",
                                    tiles_indexed, exp_t
                                ));
                            }
                        }
                    }
                }
                let vram_device_local_mib = renderer.device_local_usage_mib();
                let integrity_json = serde_json::json!({
                    "buildings_loaded": self.hydrated_city_metrics.buildings_loaded,
                    "roads_loaded": self.hydrated_city_metrics.roads_loaded,
                    "tiles_indexed": tiles_indexed,
                    "tiles_active": self.hydrated_city_metrics.active_tiles,
                    "scene_entities": total_entities,
                    "meshes_registered": meshes_registered,
                    "materials_loaded": materials_loaded,
                    "texture_material_sets_uploaded": uploaded_texture_sets,
                    "colliders_active": phys_m.total_colliders,
                    "npcs_spawned": npcs_spawned,
                    "fallbacks_activated": 0,
                    "vram_device_local_mib": vram_device_local_mib,
                    "missing_mesh_references": missing_meshes,
                    "manifest_discrepancies": manifest_discrepancies,
                    "manifest_match": manifest_discrepancies.is_empty() && missing_meshes.is_empty(),
                });
                self.ctx.logger.info(
                    "CityIntegrity",
                    format!(
                        "Buildings={} Roads={} Tiles={}/{} Meshes={} Materials={} TexSets={} Colliders={} NPCs={} MissingMeshes={} Discrepancies={}",
                        self.hydrated_city_metrics.buildings_loaded,
                        self.hydrated_city_metrics.roads_loaded,
                        self.hydrated_city_metrics.active_tiles,
                        tiles_indexed,
                        meshes_registered,
                        materials_loaded,
                        uploaded_texture_sets,
                        phys_m.total_colliders,
                        npcs_spawned,
                        missing_meshes.len(),
                        manifest_discrepancies.len()
                    ),
                );
                for disc in &manifest_discrepancies {
                    self.ctx.logger.warn("CityIntegrity", format!("Manifest mismatch: {disc}"));
                }
                let out_int = self.base_dir.join("runtime_city_integrity.json");
                if let Ok(pretty) = serde_json::to_string_pretty(&integrity_json) {
                    let _ = std::fs::write(&out_int, pretty);
                }
            }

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

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        event_loop.set_control_flow(ControlFlow::Poll);
        if let Some(w) = self.window.as_ref() {
            w.request_redraw();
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
                if !focused {
                    self.keys.clear();
                    self.pending_key_presses.clear();
                    self.lmb_just_pressed = false;
                    self.rmb_just_pressed = false;
                    self.mouse_down = false;
                    self.last_mouse = None;
                }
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
                    if !repeat && self.m50_session.is_some() {
                        self.pending_key_presses.insert(code);
                    }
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
                    if self.player_hp <= 0.0 && self.m50_session.is_some() {
                        if code == KeyCode::KeyR {
                            let sp = self.spawn_pos;
                            let sy = self.spawn_yaw;
                            let mut next_reaction_seq = self.last_player_reaction_seq;
                            if let Some(ref mut sess) = self.m50_session {
                                sess.player_hp = sess.player_max_hp;
                                sess.player_hp_trail = sess.player_max_hp;
                                sess.player_energy = sess.player_max_energy;
                                sess.boss_stagger_rem_s = 0.0;
                                sess.player_hit_reaction = Default::default();
                                sess.player_flinch_remaining_s = 0.0;
                                sess.active_attack_remaining_s = 0.0;
                                sess.attack_animation = None;
                                sess.dodge_remaining_s = 0.0;
                                sess.blocking_active = false;
                                next_reaction_seq = sess.player_reaction_seq;
                            }
                            self.last_player_reaction_seq = next_reaction_seq;
                            self.player_hp = 100.0;
                            self.reset_player_spawn_state(sp, sy);
                            self.show_toast("Riprova! Lorenzo è tornato in Piazza Noce.");
                        }
                    }
                    if !self.inventory_open && self.m50_session.is_none() {
                        if code == KeyCode::KeyF {
                            self.fire_pistol();
                        } else if code == KeyCode::KeyR {
                            self.reload_or_restart();
                        }
                    }
                    if self.inventory_open || self.m50_session.is_some() {
                        let egui_k = match code {
                            KeyCode::ArrowUp => Some(egui::Key::ArrowUp),
                            KeyCode::ArrowDown => Some(egui::Key::ArrowDown),
                            KeyCode::ArrowLeft => Some(egui::Key::ArrowLeft),
                            KeyCode::ArrowRight => Some(egui::Key::ArrowRight),
                            KeyCode::Enter => Some(egui::Key::Enter),
                            KeyCode::Space => Some(egui::Key::Space),
                            KeyCode::Backspace => Some(egui::Key::Backspace),
                            KeyCode::Escape => Some(egui::Key::Escape),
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
                        if self.m50_session.is_some() {
                            // Handled by `UnifiedGameplaySession` (`DragonUI` Pause Menu / Modal pop)
                        } else if self.inventory_open {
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
                let m50_blocks = self
                    .m50_session
                    .as_ref()
                    .is_some_and(|s| s.ui.blocks_gameplay_input());
                if button == MouseButton::Right && self.m50_session.is_some() {
                    if state == ElementState::Pressed && !m50_blocks {
                        self.rmb_just_pressed = true;
                    }
                } else if button == MouseButton::Right {
                    self.mouse_down = state == ElementState::Pressed;
                    if !self.mouse_down {
                        self.last_mouse = None;
                    }
                }
                if button == MouseButton::Left && state == ElementState::Pressed {
                    if !m50_blocks {
                        self.lmb_just_pressed = true;
                    }
                    if !self.inventory_open && self.m50_session.is_none() {
                        self.fire_pistol();
                    }
                }
                if self.inventory_open || self.m50_session.is_some() {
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
                let m50_blocks = self
                    .m50_session
                    .as_ref()
                    .is_some_and(|s| s.ui.blocks_gameplay_input());
                if self.inventory_open || self.m50_session.is_some() {
                    let ppp = self
                        .window
                        .as_ref()
                        .map(|w| w.scale_factor() as f32)
                        .unwrap_or(1.0);
                    self.egui_events.push(egui::Event::PointerMoved(egui::pos2(
                        position.x as f32 / ppp,
                        position.y as f32 / ppp,
                    )));
                }
                if !self.inventory_open && !m50_blocks {
                    if let Some((lx, ly)) = self.last_mouse {
                        let dx = (position.x - lx) as f32;
                        let dy = (position.y - ly) as f32;
                        self.player_ctrl.look(dx, dy);
                        if self.mouse_down {
                            self.camera.orbit(dx * 0.008, dy * 0.008);
                        }
                    }
                }
                self.last_mouse = Some((position.x, position.y));
            }
            WindowEvent::RedrawRequested => {
                let now = Instant::now();
                let fixed_video_dt = std::env::var_os("RDE_CAPTURE_VIDEO_DIR").is_some();
                let raw_dt = if fixed_video_dt {
                    1.0 / 30.0
                } else {
                    (now - self.last_frame).as_secs_f32().clamp(0.0001, 0.05)
                };
                if self.combat_hitstop_s > 0.0 {
                    self.combat_hitstop_s = (self.combat_hitstop_s - raw_dt).max(0.0);
                }
                let dt = if self.combat_hitstop_s > 0.0 {
                    raw_dt * 0.06
                } else {
                    raw_dt
                };
                self.last_frame = now;
                self.elapsed += raw_dt;
                self.ctx.profiler.begin_frame();
                self.ctx.profiler.set_sim_dt_ms(raw_dt as f64 * 1000.0);

                // Optional deterministic scripted input timeline (`WS82` 35-step gameplay scenario & `WS88` real videos):
                // Format: `start..end:HoldW;frame:TapE;frame:Attack;frame:Heavy;...`
                if let (Some(cap), Ok(script)) = (
                    self.capture.as_ref().map(|c| c.frames),
                    std::env::var("RDE_SCRIPTED_ACTIONS"),
                ) {
                    if cap >= 8 {
                        let f_idx = cap - 8;
                        for key in self.scripted_held.drain() {
                            self.keys.remove(&key);
                        }
                        self.scripted_held = scripted_holds(&script, f_idx);
                        self.keys.extend(self.scripted_held.iter().copied());
                        for tok in script.split(';').map(str::trim).filter(|s| !s.is_empty()) {
                            if let Some((when, act)) = tok.split_once(':') {
                                if let Ok(tf) = when.parse::<u64>() {
                                    if f_idx == tf {
                                        if act == "LMB" || act == "Attack" {
                                            self.lmb_just_pressed = true;
                                        } else if act == "RMB" || act == "Heavy" {
                                            self.rmb_just_pressed = true;
                                        } else if act == "DamageTest" {
                                            self.damage_flash_timer = 0.45;
                                            if let Some(ref mut sess) = self.m50_session {
                                                sess.player_hp = (sess.player_hp - 18.0).max(25.0);
                                            }
                                        } else if let Some(yaw_str) = act.strip_prefix("Yaw=") {
                                            if let Ok(yd) = yaw_str.parse::<f32>() {
                                                self.player_ctrl.yaw = yd.to_radians();
                                                self.player_ctrl.cam_yaw = yd.to_radians();
                                            }
                                        } else if let Some(kc) = scripted_key(act) {
                                            self.pending_key_presses.insert(kc);
                                        }
                                    }
                                }
                            }
                        }
                    }
                }

                // Mandato 67-I: Deterministic benchmark scenario driver (moves real Lorenzo + follow camera)
                if let Some(ref bench) = self.benchmark {
                    let t = bench
                        .started_at
                        .map_or(0.0_f32, |s| s.elapsed().as_secs_f32());
                    match bench.scenario.as_str() {
                        "urban_walk_run" => {
                            // Deterministic walk/sprint loop along Piazza Noce & Via Lancia di Brolo
                            let phase = (t % 20.0) / 20.0;
                            let target_yaw = if phase < 0.5 { 0.35 } else { 0.35 + std::f32::consts::PI };
                            self.player_ctrl.cam_yaw = target_yaw;
                            self.player_ctrl.yaw = target_yaw;
                            self.keys.insert(KeyCode::KeyW);
                            if (t as u64 / 5) % 2 == 1 {
                                self.keys.insert(KeyCode::ShiftLeft);
                            } else {
                                self.keys.remove(&KeyCode::ShiftLeft);
                            }
                        }
                        "tile_crossing" => {
                            // Continuous brisk traversal across Palermo tiles triggering async streaming
                            let waypoints = [
                                Vec3::new(0.0, 0.0, 0.0),
                                Vec3::new(260.0, 0.0, 40.0),
                                Vec3::new(280.0, 0.0, 280.0),
                                Vec3::new(-40.0, 0.0, 260.0),
                            ];
                            let seg_dur = 15.0_f32;
                            let idx = ((t / seg_dur) as usize) % waypoints.len();
                            let next = (idx + 1) % waypoints.len();
                            let frac = (t % seg_dur) / seg_dur;
                            let desired = waypoints[idx].lerp(waypoints[next], frac);
                            let dir = desired - self.player_ctrl.position;
                            let yaw = dir.x.atan2(dir.z);
                            self.player_ctrl.position.x = desired.x;
                            self.player_ctrl.position.z = desired.z;
                            self.player_ctrl.yaw = yaw;
                            self.player_ctrl.cam_yaw = yaw;
                            self.keys.insert(KeyCode::KeyW);
                            self.keys.insert(KeyCode::ShiftLeft);
                        }
                        "dense_npc" => {
                            // Dense Piazza Noce hub with all 20 active skeletal NPCs & smooth orbit
                            self.keys.remove(&KeyCode::KeyW);
                            self.keys.remove(&KeyCode::ShiftLeft);
                            self.player_ctrl.cam_yaw = t * 0.35;
                        }
                        "interior" => {
                            // Accessible building threshold sweep
                            self.keys.remove(&KeyCode::KeyW);
                            self.keys.remove(&KeyCode::ShiftLeft);
                            self.player_ctrl.position.x = 24.0 + (t * 0.25).sin() * 2.5;
                            self.player_ctrl.position.z = 18.0;
                            self.player_ctrl.cam_yaw = 1.2 + (t * 0.4).sin() * 0.8;
                        }
                        _ => {}
                    }
                }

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
                    self.damage_flash_timer = (self.damage_flash_timer - raw_dt).max(0.0);
                }

                // 1. Update Playable Character (paused while Inventory / DragonUI Modal / Dialogue / Knockdown / Dead)
                let m50_blocks_move = self
                    .m50_session
                    .as_ref()
                    .is_some_and(|s| {
                        s.ui.blocks_gameplay_input()
                            || s.dialogues.blocks_player_locomotion()
                            || s.player_hit_reaction.blocks_movement()
                    });
                let raw_fwd = (self.keys.contains(&KeyCode::KeyW) as i32
                    - self.keys.contains(&KeyCode::KeyS) as i32) as f32;
                let raw_right = (self.keys.contains(&KeyCode::KeyD) as i32
                    - self.keys.contains(&KeyCode::KeyA) as i32) as f32;
                let (fwd, right) = if self.inventory_open || m50_blocks_move || self.player_hp <= 0.0 {
                    (0.0, 0.0)
                } else {
                    (raw_fwd, raw_right)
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
                    if let Some(profile) = &self.movement_profile {
                        let walking = self.keys.contains(&KeyCode::AltLeft);
                        let mut base_spd = if self.player_crouched {
                            profile.crouch_speed_m_s
                        } else if walking {
                            profile.walk_speed_m_s
                        } else {
                            profile.run_speed_m_s
                        };
                        if let Some(ref sess) = self.m50_session {
                            if sess.active_attack_remaining_s > 0.0 {
                                base_spd *= 0.25;
                            } else if sess.blocking_active {
                                base_spd *= 0.45;
                            } else if sess.player_flinch_remaining_s > 0.0 {
                                base_spd *= 0.35;
                            }
                        }
                        self.player_ctrl.walk_speed = base_spd;
                        self.player_ctrl.sprint_multiplier =
                            profile.sprint_speed_m_s / self.player_ctrl.walk_speed.max(0.1);
                    }
                    let inp = PlayerInput {
                        forward: fwd,
                        right,
                        sprint: self.keys.contains(&KeyCode::ShiftLeft),
                        jump: !m50_blocks_move
                            && !self.inventory_open
                            && self.player_hp > 0.0
                            && (self.keys.contains(&KeyCode::Space)
                                || self.pending_key_presses.contains(&KeyCode::Space)),
                    };
                    let prev_pos = self.player_ctrl.position;
                    let was_grounded = self.player_ctrl.grounded;
                    let has_rapier = self.physics.metrics().total_colliders > 0;
                    self.player_ctrl.use_flat_ground_clamp = !has_rapier;
                    self.player_ctrl.update(inp, dt, &mut self.camera);
                    // Resolve 3D capsule wall sliding & stair step-up via stateful Rapier sweep (or AABB fallback)
                    let mut platform_delta_xz = glam::Vec2::ZERO;
                    if has_rapier {
                        let res = self.physics.move_character_capsule_stateful(
                            prev_pos,
                            self.player_ctrl.position - prev_pos,
                            PLAYER_RADIUS,
                            PLAYER_HEIGHT,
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
                        if let Some(sup_id) = res.support_entity.filter(|_| res.grounded) {
                            let cur_sup_pos = self
                                .ctx
                                .world
                                .read()
                                .entities
                                .get(&sup_id)
                                .map(|e| e.transform.position);
                            if let Some(cur_p) = cur_sup_pos {
                                if let Some((prev_id, prev_sup_p)) = self.last_support_platform {
                                    if prev_id == sup_id {
                                        let dp = cur_p - prev_sup_p;
                                        if dp.is_finite() {
                                            platform_delta_xz = glam::Vec2::new(dp.x, dp.z);
                                        }
                                    }
                                }
                                self.last_support_platform = Some((sup_id, cur_p));
                            } else {
                                self.last_support_platform = None;
                            }
                        } else {
                            self.last_support_platform = None;
                        }
                    } else {
                        self.last_support_platform = None;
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
                    // Track grounded/landing transition & platform anchor carry
                    if !self.prev_player_grounded && self.player_ctrl.grounded {
                        self.player_landing_elapsed_s = 0.0;
                        if let Some(ref mut fik) = self.player_foot_ik {
                            fik.trigger_landing_compression(
                                self.player_ctrl.last_landing_impact_speed,
                                0.11,
                            );
                        }
                    } else if self.player_ctrl.grounded {
                        self.player_landing_elapsed_s = (self.player_landing_elapsed_s + dt).min(10.0);
                    } else {
                        self.player_landing_elapsed_s = 0.0;
                    }
                    self.prev_player_grounded = self.player_ctrl.grounded;
                    if platform_delta_xz.length_squared() > 1e-10 {
                        if let Some(ref mut fik) = self.player_foot_ik {
                            fik.advance_platform_anchors(platform_delta_xz);
                        }
                    }
                    // The clip follows the resolved displacement (excluding moving platform carry).
                    let delta = self.player_ctrl.position - prev_pos;
                    let rel_move_xz = Vec3::new(
                        delta.x - platform_delta_xz.x,
                        0.0,
                        delta.z - platform_delta_xz.y,
                    );
                    let speed = rel_move_xz.length() / dt.max(1e-5);
                    let run_threshold = self.movement_profile.as_ref()
                        .map_or(5.2, |p| (p.walk_speed_m_s + p.run_speed_m_s) * 0.5);
                    let sprint_threshold = self.movement_profile.as_ref()
                        .map_or(6.5, |p| (p.run_speed_m_s + p.sprint_speed_m_s) * 0.5);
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
                    self.camera.update_shake(raw_dt);

                    let displacement = self.player_ctrl.position - prev_pos;
                    let travel = Vec3::new(displacement.x, 0.0, displacement.z).length();
                    let moving = travel > 0.35 * dt && travel < 15.0 * dt;
                    if !m50_blocks_move && self.player_hp > 0.0 {
                        let cue = if was_grounded && !self.player_ctrl.grounded
                            && self.player_ctrl.velocity_y > 0.5 {
                            Some("jump")
                        } else if !was_grounded && self.player_ctrl.grounded {
                            Some("land")
                        } else {
                            None
                        };
                        if let Some(tag) = cue {
                            self.action_sounds.play(&self.audio, tag, self.config.master_volume, 1.0);
                        }
                    }
                    if moving && speed > 0.45 && !m50_blocks_move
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
                        if self.pending_key_presses.contains(&KeyCode::F7) {
                            if let Some(ref mut sess) = self.m50_session {
                                let pos_now = self.player_ctrl.position;
                                if let Some((np_pos, np_yaw, dname)) = sess.cycle_possession(pos_now) {
                                    self.player_ctrl.position = np_pos;
                                    self.player_ctrl.yaw = np_yaw;
                                    self.show_toast(&format!("Controllo attivo: {dname} ([F7] rilascia)"));
                                }
                            }
                        }
                        if let (Some(skel), Some(sm)) =
                            (self.remy_skel.as_ref(), self.remy_sm.as_mut())
                        {
                            if self.pending_key_presses.contains(&KeyCode::KeyC) {
                                self.player_crouched = !self.player_crouched;
                            }
                            if self.keys.contains(&KeyCode::ShiftLeft) || !self.player_ctrl.grounded {
                                self.player_crouched = false;
                            }
                            // Optional deterministic capture override for WeaponLifecycleState (`WS87`)
                            if let Ok(req_ws) = std::env::var("RDE_CAPTURE_WEAPON_STATE") {
                                if let Some(ref mut sess) = self.m50_session {
                                    if let Some(wsm) = sess.weapons.get_mut(sess.active_weapon_idx) {
                                        use engine_gameplay::weapon_state::{
                                            InstrumentPerformanceMode, WeaponLifecycleState,
                                        };
                                        match req_ws.trim().to_ascii_lowercase().as_str() {
                                            "world" | "dropped" => {
                                                let fwd_v = Vec3::new(
                                                    self.player_ctrl.yaw.sin(),
                                                    0.0,
                                                    self.player_ctrl.yaw.cos(),
                                                );
                                                wsm.state = WeaponLifecycleState::AvailableForPickup;
                                                wsm.world_position = self.player_ctrl.position
                                                    + fwd_v * 0.90
                                                    + Vec3::Y * 0.08;
                                                wsm.world_rotation = Quat::from_euler(
                                                    glam::EulerRot::YXZ,
                                                    0.55,
                                                    -1.48,
                                                    0.12,
                                                );
                                                wsm.hand_socket_blend = 0.0;
                                                wsm.left_hand_ik_weight = 0.0;
                                                wsm.world_body_active = true;
                                            }
                                            "pickingup" | "pickup" => {
                                                let fwd_v = Vec3::new(
                                                    self.player_ctrl.yaw.sin(),
                                                    0.0,
                                                    self.player_ctrl.yaw.cos(),
                                                );
                                                wsm.state = WeaponLifecycleState::PickingUp;
                                                wsm.world_position = self.player_ctrl.position
                                                    + fwd_v * 0.55
                                                    + Vec3::Y * 0.14;
                                                wsm.transition_duration_s = 0.78;
                                                wsm.transition_elapsed_s = 0.34;
                                                wsm.socket_event_fired = false;
                                                wsm.hand_socket_blend = 0.0;
                                                wsm.left_hand_ik_weight = 0.0;
                                            }
                                            "holstered" | "back" => {
                                                wsm.state = WeaponLifecycleState::Holstered;
                                                wsm.performance = InstrumentPerformanceMode::Inactive;
                                                wsm.hand_socket_blend = 0.0;
                                                wsm.left_hand_ik_weight = 0.0;
                                                wsm.world_body_active = false;
                                            }
                                            "drawing" | "draw" => {
                                                wsm.state = WeaponLifecycleState::Drawing;
                                                wsm.transition_duration_s = 0.54;
                                                wsm.transition_elapsed_s = 0.24;
                                                wsm.socket_event_fired = true;
                                                wsm.hand_socket_blend = 0.48;
                                                wsm.left_hand_ik_weight = 0.0;
                                                wsm.world_body_active = false;
                                            }
                                            "equipped" | "hand" => {
                                                wsm.state = WeaponLifecycleState::Equipped;
                                                wsm.performance = InstrumentPerformanceMode::Inactive;
                                                wsm.hand_socket_blend = 1.0;
                                                wsm.left_hand_ik_weight = 1.0;
                                                wsm.world_body_active = false;
                                            }
                                            "playing" | "play" => {
                                                wsm.state = WeaponLifecycleState::Equipped;
                                                wsm.performance = InstrumentPerformanceMode::Strumming;
                                                wsm.hand_socket_blend = 1.0;
                                                wsm.left_hand_ik_weight = 0.85;
                                                wsm.world_body_active = false;
                                            }
                                            "playingsolo" | "solo" => {
                                                wsm.state = WeaponLifecycleState::Equipped;
                                                wsm.performance = InstrumentPerformanceMode::Solo;
                                                wsm.hand_socket_blend = 1.0;
                                                wsm.left_hand_ik_weight = 0.85;
                                                wsm.world_body_active = false;
                                            }
                                            _ => {}
                                        }
                                    }
                                }
                            }

                            let attack = self.m50_session.as_ref().and_then(|session| {
                                let (tag, duration) = session.attack_animation.as_ref()?;
                                let remaining = session.active_attack_remaining_s;
                                (remaining > 0.0 && self.remy_clips.contains_key(tag))
                                    .then(|| (tag.as_str(), (1.0 - remaining / duration).clamp(0.0, 1.0)))
                            });
                            let weapon_anim_override = self.m50_session.as_ref().and_then(|session| {
                                let wsm = session.weapons.get(session.active_weapon_idx)?;
                                let (tag, prog) = wsm.active_override_animation()?;
                                self.remy_clips.contains_key(tag).then_some((tag, prog))
                            });
                            let dialogue_active = self
                                .m50_session
                                .as_ref()
                                .is_some_and(|s| s.dialogues.blocks_player_locomotion());
                            let blocking_now = self
                                .m50_session
                                .as_ref()
                                .is_some_and(|s| s.blocking_active);
                            let dodge_now = self.m50_session.as_ref().and_then(|s| {
                                (s.dodge_remaining_s > 0.0 && self.remy_clips.contains_key(&s.dodge_clip_tag))
                                    .then_some(s.dodge_clip_tag.as_str())
                            });

                            let capture_state = std::env::var("RDE_CAPTURE_STATE").ok();
                            let strafe_locked = self.player_ctrl.strafe_lock_yaw.is_some()
                                || self.m50_session.as_ref().is_some_and(|s| s.targeting.hard_locked_target.is_some())
                                || (self.horror_pistol_equipped && self.mouse_down);
                            let react_clip: Option<&str> = if self.player_hp <= 0.0 {
                                Some("Death")
                            } else {
                                self.m50_session.as_ref().and_then(|s| {
                                    use engine_animation::combat_reactions::ReactionPhase;
                                    use engine_gameplay::unified_combat::LocalizedHitZone;
                                    match s.player_hit_reaction.phase {
                                        ReactionPhase::Defeated => Some("Death"),
                                        ReactionPhase::KnockdownFall | ReactionPhase::GroundedDown => Some("KnockdownFall"),
                                        ReactionPhase::GetUpSupine | ReactionPhase::GetUpProne => Some("GetUpFloor"),
                                        ReactionPhase::Stagger => Some(
                                            if s.player_last_hit_zone == LocalizedHitZone::Head
                                                && self.remy_clips.contains_key("HitHeadHeavy")
                                            {
                                                "HitHeadHeavy"
                                            } else if self.remy_clips.contains_key("HitStaggerBack") {
                                                "HitStaggerBack"
                                            } else {
                                                "HitHeadLight"
                                            },
                                        ),
                                        ReactionPhase::Flinch => Some(
                                            if s.player_last_hit_zone == LocalizedHitZone::Head
                                                && self.remy_clips.contains_key("HitHeadLight")
                                            {
                                                "HitHeadLight"
                                            } else if self.remy_clips.contains_key("HitBody") {
                                                "HitBody"
                                            } else {
                                                "HitHeadLight"
                                            },
                                        ),
                                        ReactionPhase::None => {
                                            if s.player_flinch_remaining_s > 0.0 {
                                                Some("HitBody")
                                            } else {
                                                None
                                            }
                                        }
                                    }
                                })
                            };
                            let flinch = react_clip.is_some() && !dialogue_active;
                            let jump_decision = engine_animation::runtime_graph::resolve_jump_landing_state(
                                self.player_ctrl.grounded,
                                self.player_ctrl.velocity_y,
                                self.player_ctrl.last_landing_impact_speed,
                                self.player_landing_elapsed_s,
                                speed,
                                &self.remy_clips,
                                engine_animation::runtime_graph::JumpLandingProfile::default(),
                            );
                            let target_state = if let Some(ref st) = capture_state {
                                if self.remy_clips.contains_key(st) {
                                    st.as_str()
                                } else {
                                    "Idle"
                                }
                            } else if self.player_hp <= 0.0 && self.remy_clips.contains_key("Death") {
                                "Death"
                            } else if let Some(rc) = react_clip.filter(|rc| {
                                self.player_ctrl.grounded && self.remy_clips.contains_key(*rc)
                                    && matches!(
                                        self.m50_session.as_ref().map(|s| s.player_hit_reaction.phase),
                                        Some(
                                            engine_animation::combat_reactions::ReactionPhase::Defeated
                                                | engine_animation::combat_reactions::ReactionPhase::KnockdownFall
                                                | engine_animation::combat_reactions::ReactionPhase::GroundedDown
                                                | engine_animation::combat_reactions::ReactionPhase::GetUpSupine
                                                | engine_animation::combat_reactions::ReactionPhase::GetUpProne
                                                | engine_animation::combat_reactions::ReactionPhase::Stagger
                                        )
                                    )
                            }) {
                                rc
                            } else if let Some((tag, _)) = attack {
                                tag
                            } else if let Some(dtag) = dodge_now {
                                dtag
                            } else if let Some((wtag, _)) = weapon_anim_override {
                                wtag
                            } else if blocking_now && self.remy_clips.contains_key("BlockCenter") {
                                "BlockCenter"
                            } else if let Some(rc) = react_clip.filter(|_| self.player_ctrl.grounded && !dialogue_active) {
                                rc
                            } else if self.shoot_anim_timer > 0.0
                                && self.remy_clips.contains_key("Shooting")
                            {
                                "Shooting"
                            } else if let Some(jd) = jump_decision.filter(|_| self.remy_clips.contains_key(jump_decision.map_or("", |d| d.clip_tag))) {
                                jd.clip_tag
                            } else if !self.player_ctrl.grounded
                                && self.player_ctrl.velocity_y < -2.2
                                && self.remy_clips.contains_key("JumpDown")
                            {
                                "JumpDown"
                            } else if !self.player_ctrl.grounded
                                && self.remy_clips.contains_key("Jump")
                            {
                                "Jump"
                            } else if dialogue_active && self.remy_clips.contains_key("DialogueGesture") {
                                "DialogueGesture"
                            } else if self.horror_pistol_equipped
                                && self.mouse_down
                                && self.remy_clips.contains_key("PistolIdle")
                            {
                                "PistolIdle"
                            } else if self.player_crouched {
                                if speed > 0.20 && self.remy_clips.contains_key("CrouchWalk") {
                                    "CrouchWalk"
                                } else if self.remy_clips.contains_key("CrouchIdle") {
                                    "CrouchIdle"
                                } else {
                                    "Idle"
                                }
                            } else {
                                // MARCO-A02-RECOVERY (WS05): Speed hysteresis prevents Walk/Run/Sprint/Idle chatter
                                let cur_l = sm.current_state.to_ascii_lowercase();
                                let was_sprinting = cur_l == "sprint";
                                let was_running = was_sprinting || cur_l.starts_with("run");
                                let was_moving = was_running || cur_l.starts_with("walk");
                                let walk_enter = if was_moving { 0.12 } else { 0.22 };
                                let run_enter = if was_running {
                                    (run_threshold - 0.25).max(0.6)
                                } else {
                                    run_threshold + 0.15
                                };
                                let sprint_enter = if was_sprinting {
                                    (sprint_threshold - 0.30).max(run_threshold + 0.4)
                                } else {
                                    sprint_threshold + 0.15
                                };
                                if speed > run_enter {
                                    if strafe_locked && right < -0.5 && self.remy_clips.contains_key("RunStrafeL") {
                                        "RunStrafeL"
                                    } else if strafe_locked && right > 0.5 && self.remy_clips.contains_key("RunStrafeR") {
                                        "RunStrafeR"
                                    } else if strafe_locked && fwd < -0.5 && self.remy_clips.contains_key("RunBack") {
                                        "RunBack"
                                    } else if inp.sprint && speed > sprint_enter && self.remy_clips.contains_key("Sprint") {
                                        "Sprint"
                                    } else if self.remy_clips.contains_key("Run") {
                                        "Run"
                                    } else {
                                        "Walk"
                                    }
                                } else if speed > walk_enter {
                                    if strafe_locked && right < -0.5 && self.remy_clips.contains_key("WalkStrafeL") {
                                        "WalkStrafeL"
                                    } else if strafe_locked && right > 0.5 && self.remy_clips.contains_key("WalkStrafeR") {
                                        "WalkStrafeR"
                                    } else if strafe_locked && fwd < -0.5 && self.remy_clips.contains_key("WalkBack") {
                                        "WalkBack"
                                    } else {
                                        "Walk"
                                    }
                                } else if self.m50_session.as_ref().is_some_and(|s| {
                                    s.npcs.active_npcs.values().any(|n| {
                                        n.alive
                                            && matches!(
                                                n.def.role,
                                                engine_gameplay::dragon_npc::NpcRole::Hostile
                                                    | engine_gameplay::dragon_npc::NpcRole::Boss
                                            )
                                            && n.position.distance(self.player_ctrl.position) <= 8.5
                                    })
                                }) && self.remy_clips.contains_key("CombatIdle")
                                {
                                    "CombatIdle"
                                } else {
                                    "Idle"
                                }
                            };
                            // Mandato 60 Addendum P0-03: Explicit AnimationContractValidator resolution —
                            // ZERO silently ignored transitions!
                            if let Some((resolved_key, used_fallback)) =
                                engine_animation::contract_validator::AnimationContractValidator::resolve_runtime_state(
                                    target_state,
                                    &self.remy_clips,
                                    &self.protagonist_contracts,
                                )
                            {
                                let resolved_owned = resolved_key.to_string();
                                if used_fallback && sm.current_state != resolved_owned {
                                    self.ctx.logger.info(
                                        "AnimationContract",
                                        format!("Resolved requested state '{target_state}' -> '{resolved_owned}' via contract"),
                                    );
                                }
                                sm.state_clips
                                    .entry(resolved_owned.clone())
                                    .or_insert_with(|| resolved_owned.clone());
                                let xfade = if attack.is_some() {
                                    0.12
                                } else if react_clip.is_some() {
                                    0.06
                                } else if let Some(jd) = jump_decision {
                                    jd.blend_duration_s
                                } else {
                                    0.16
                                };
                                let seq_changed = self
                                    .m50_session
                                    .as_ref()
                                    .is_some_and(|s| s.player_reaction_seq != self.last_player_reaction_seq);
                                if seq_changed {
                                    if let Some(ref sess) = self.m50_session {
                                        self.last_player_reaction_seq = sess.player_reaction_seq;
                                    }
                                }
                                let is_reaction_target = target_state == "Death" || react_clip == Some(target_state);
                                if seq_changed && is_reaction_target {
                                    sm.restart_state(&resolved_owned, 0.06);
                                } else {
                                    sm.transition_to_phase_matched(
                                        &resolved_owned,
                                        xfade,
                                        &self.remy_clips,
                                        self.prev_player_pose.as_deref(),
                                    );
                                }
                            } else if sm.current_state != target_state {
                                self.ctx.logger.warn("AnimationContract", format!(
                                    "Player transition '{target_state}' unavailable, retaining '{}'", sm.current_state
                                ));
                            }
                            if let Some(clip) = self
                                .remy_clips
                                .get(&sm.current_state)
                                .or_else(|| self.remy_clips.values().next())
                            {
                                let prev_clip_t = if clip.looping && clip.duration > 0.0 {
                                    sm.current_time % clip.duration
                                } else {
                                    sm.current_time.min(clip.duration.max(0.0))
                                };
                                let rig_scl_now = self.player_rig_scale.max(0.01);
                                let sl = sm.current_state.to_ascii_lowercase();
                                let (loco_rate, computed_stride_scale) =
                                    if sl.contains("walk") || sl.contains("run") || sl.contains("sprint") || sl.contains("strafe") {
                                        let nat = *self.stride_speeds.entry(sm.current_state.clone()).or_insert_with(|| engine_animation::root_motion::compute_clip_natural_stride_speed(
                                            skel, clip, rig_scl_now,
                                        )
                                        .unwrap_or(if sl.contains("sprint") {
                                            6.40
                                        } else if sl.contains("run") {
                                            4.35
                                        } else {
                                            1.52
                                        }));
                                        engine_animation::procedural_ik::compute_stride_and_play_rate(
                                            speed,
                                            nat,
                                            engine_animation::procedural_ik::StrideWarpConfig::default(),
                                        )
                                    } else {
                                        (1.0, 1.0)
                                    };
                                sm.current_time += dt * loco_rate;
                                if let Some((tag, progress)) = attack {
                                    // Trim the lead-in and hold independently for each source take.
                                    let [start, end] = self.attack_segments_s.get(tag).copied()
                                        .filter(|[a, b]| *a >= 0.0 && *a < *b && *b <= clip.duration)
                                        .unwrap_or([0.06 * clip.duration, 0.88 * clip.duration]);
                                    sm.current_time = start + (end - start) * progress;
                                } else if let Some((_, prog)) = weapon_anim_override {
                                    if prog >= 0.0 {
                                        sm.current_time = prog * clip.duration;
                                    }
                                } else if let Some(ref sess) = self.m50_session {
                                    if matches!(
                                        sess.player_hit_reaction.phase,
                                        engine_animation::combat_reactions::ReactionPhase::GetUpSupine
                                            | engine_animation::combat_reactions::ReactionPhase::GetUpProne
                                    ) && react_clip == Some(target_state)
                                    {
                                        let get_up_t = (sess.player_hit_reaction.elapsed_s
                                            / sess.player_hit_reaction.duration_s.max(0.1))
                                        .clamp(0.0, 1.0);
                                        sm.current_time = get_up_t * clip.duration.max(0.0);
                                    }
                                }
                                if capture_state.is_some() {
                                    if let Ok(norm_str) = std::env::var("RDE_CAPTURE_CLIP_TIME") {
                                        if let Ok(norm_v) = norm_str.parse::<f32>() {
                                            sm.current_time = norm_v.clamp(0.0, 1.0) * clip.duration;
                                        }
                                    }
                                }
                                let sample_t = if clip.looping && clip.duration > 0.0 {
                                    sm.current_time % clip.duration
                                } else {
                                    sm.current_time.min(clip.duration.max(0.0))
                                };
                                // Timeline-driven AnimationNotify dispatch (`WS23`, `WS70`)
                                if dt > 1e-4 && !clip.notifies.is_empty() {
                                    let wrapped = clip.looping && sample_t < prev_clip_t;
                                    for n in &clip.notifies {
                                        let hit_n = if wrapped {
                                            n.time >= prev_clip_t || n.time <= sample_t
                                        } else {
                                            n.time >= prev_clip_t && n.time <= sample_t
                                        };
                                        if hit_n && n.hook_name == "anim.footstep" {
                                            self.action_sounds.play(
                                                &self.audio,
                                                "locomotion.footstep_1",
                                                self.config.master_volume * 0.55,
                                                0.96,
                                            );
                                        }
                                    }
                                }
                                let mut pose = Vec::with_capacity(skel.bones.len());
                                clip.sample_pose_cyclic_into(sample_t, skel, &mut pose, 0.08);
                                let morph_tracks = self.remy_morph_tracks.get(&clip.name);
                                let outgoing = sm.blend_from_state.as_ref().and_then(|s| self.remy_clips.get(s));
                                let morph_blend = engine_animation::root_motion::blend_locomotion_pose(
                                    skel, &mut pose, sm, outgoing, self.prev_player_pose.as_deref(),
                                    !self.player_ctrl.grounded || jump_decision.is_some(), dt,
                                ).and_then(|(pt, alpha)| Some((
                                    self.remy_morph_tracks.get(&outgoing?.name), pt, alpha,
                                )));
                                self.prev_player_pose = Some(pose.clone());
                                engine_animation::player_skin::preserve_limb_lengths(skel, &mut pose);
                                // Directional/zonal upper-body spring hit recoil on Lorenzo in character space (`M35/M61`)
                                if let Some(ref sess) = self.m50_session {
                                    if sess.player_hit_reaction.spring_pitch_rad.abs()
                                        + sess.player_hit_reaction.spring_roll_rad.abs()
                                        > 0.004
                                    {
                                        let mut recoil_bones = [(0usize, 0.0f32); 3];
                                        let mut rc = 0usize;
                                        for (bname, w) in [("Spine", 0.55_f32), ("Spine1", 0.45), ("Head", 0.35)] {
                                            if let Some(bi) = skel.find_socket_bone(bname).filter(|&i| i < pose.len()) {
                                                recoil_bones[rc] = (bi, w);
                                                rc += 1;
                                            }
                                        }
                                        sess.player_hit_reaction.apply_actor_space_recoil(
                                            skel,
                                            &mut pose,
                                            &recoil_bones[..rc],
                                        );
                                    }
                                }
                                let player_pos_now = self.player_ctrl.position;
                                let player_rot_now = Quat::from_rotation_y(self.player_ctrl.yaw);
                                let rig_scl = self.player_rig_scale.max(0.01);

                                // M56 WS34–WS35 + MARCO-A02: Live Stride Warping & Directional Turn Warping
                                let mut yaw_delta_frame = self.player_ctrl.yaw - self.prev_player_yaw;
                                while yaw_delta_frame > std::f32::consts::PI {
                                    yaw_delta_frame -= std::f32::consts::TAU;
                                }
                                while yaw_delta_frame < -std::f32::consts::PI {
                                    yaw_delta_frame += std::f32::consts::TAU;
                                }
                                self.prev_player_yaw = self.player_ctrl.yaw;
                                if self.player_ctrl.grounded && attack.is_none() {
                                    let st_l = sm.current_state.to_ascii_lowercase();
                                    let move_l = self.keys.contains(&KeyCode::KeyA);
                                    let move_r = self.keys.contains(&KeyCode::KeyD);
                                    let move_f = self.keys.contains(&KeyCode::KeyW);
                                    let move_b = self.keys.contains(&KeyCode::KeyS);
                                    if st_l.contains("walk") || st_l.contains("run") || st_l.contains("sprint") || st_l.contains("strafe") {
                                        let local_travel = (player_rot_now.inverse()
                                            * rel_move_xz)
                                            .try_normalize()
                                            .unwrap_or(Vec3::Z);
                                        engine_animation::procedural_ik::apply_stride_warping_directional(
                                            skel,
                                            &mut pose,
                                            computed_stride_scale,
                                            local_travel,
                                        );
                                        if strafe_locked {
                                            let diag_yaw = match (move_f, move_b, move_l, move_r) {
                                                (true, false, true, false) => 0.35_f32,
                                                (true, false, false, true) => -0.35_f32,
                                                (false, true, true, false) => -0.30_f32,
                                                (false, true, false, true) => 0.30_f32,
                                                _ => 0.0_f32,
                                            };
                                            if diag_yaw.abs() > 0.01 {
                                                engine_animation::procedural_ik::apply_orientation_warping(
                                                    skel,
                                                    &mut pose,
                                                    diag_yaw,
                                                );
                                            }
                                        } else if yaw_delta_frame.abs() > 0.015 {
                                            let lead_yaw = (yaw_delta_frame * 2.5).clamp(-0.55, 0.55);
                                            engine_animation::procedural_ik::apply_directional_turn_warping(
                                                skel,
                                                &mut pose,
                                                lead_yaw,
                                                engine_animation::procedural_ik::DirectionalTurnWarpConfig::default(),
                                            );
                                        }
                                    }
                                }

                                // WS32: Ground-adaptive Foot IK against real urban collision geometry (curbs, sidewalks, slopes)
                                if let Some(ref mut fik) = self.player_foot_ik {
                                    let st_lower = sm.current_state.to_ascii_lowercase();
                                    let suppress_ik = !self.player_ctrl.grounded
                                        || attack.is_some()
                                        || dodge_now.is_some()
                                        || flinch
                                        || st_lower.contains("kick")
                                        || st_lower.contains("jump")
                                        || st_lower.contains("dodge")
                                        || st_lower.contains("hit")
                                        || st_lower.contains("knockdown")
                                        || st_lower.contains("death")
                                        || st_lower.contains("getup");
                                    let target_ik_w = if !suppress_ik && self.physics.metrics().total_colliders > 0 {
                                        0.92
                                    } else {
                                        0.0
                                    };
                                    // Airborne reset cleared the anchors. Restore support immediately
                                    // on confirmed landing and keep the weight through recovery.
                                    if self.player_ctrl.grounded && jump_decision.is_some() {
                                        self.smoothed_foot_ik_weight = target_ik_w;
                                    } else {
                                        self.smoothed_foot_ik_weight +=
                                            (target_ik_w - self.smoothed_foot_ik_weight) * (dt * 10.0).clamp(0.0, 1.0);
                                    }
                                    if !suppress_ik && self.physics.metrics().total_colliders > 0 && self.smoothed_foot_ik_weight > 0.01 {
                                        let actor_world = glam::Mat4::from_scale_rotation_translation(
                                            Vec3::splat(rig_scl),
                                            player_rot_now,
                                            player_pos_now,
                                        );
                                        let wm = engine_animation::procedural_ik::compute_world_bone_matrices(
                                            skel,
                                            &pose,
                                            actor_world,
                                        );
                                        let mut ground_samples: Vec<(f32, Vec3)> = Vec::with_capacity(fik.legs.len());
                                        for (li, leg) in fik.legs.iter().enumerate() {
                                            let f_world = wm[leg.chain.end_idx].transform_point3(Vec3::ZERO);
                                            let [qx, qz] = fik.ground_query_xz(li, f_world);
                                            let ray_orig = Vec3::new(qx, player_pos_now.y + 0.85, qz);
                                            let (gy, gn) = if let Some(hit) =
                                                self.physics.raycast_multi(ray_orig, Vec3::NEG_Y, 1.45, None)
                                                    .into_iter().find(|h| h.normal.y >= 0.6 && (h.point.y - player_pos_now.y).abs() <= 0.32)
                                            {
                                                (hit.point.y, hit.normal)
                                            } else {
                                                (player_pos_now.y, Vec3::Y)
                                            };
                                            ground_samples.push((gy, gn));
                                        }
                                        let contacts = fik.detect_stance_contacts(
                                            skel,
                                            &pose,
                                            player_pos_now,
                                            player_rot_now,
                                            rig_scl,
                                            speed,
                                            Vec3::new(delta.x, 0.0, delta.z),
                                            &ground_samples,
                                        );
                                        let fik_w = self.smoothed_foot_ik_weight;
                                        fik.solve_onto_poses(
                                            skel,
                                            &mut pose,
                                            player_pos_now,
                                            player_rot_now,
                                            rig_scl,
                                            true,
                                            &contacts,
                                            fik_w,
                                            dt,
                                        );
                                    } else {
                                        // Discard pre-jump and pre-kick contacts even when IK is bypassed.
                                        fik.solve_onto_poses(
                                            skel, &mut pose, player_pos_now, player_rot_now,
                                            rig_scl, false, &[], 0.0, dt,
                                        );
                                    }
                                }

                                // WS35 & WS61: Look-At IK toward locked-on enemy, active dialogue NPC, or nearby pickup weapon
                                let look_at_target = self.m50_session.as_ref().and_then(|sess| {
                                    if let Some(tid) = sess.targeting.hard_locked_target {
                                        if let Some(npc) = sess.npcs.active_npcs.get(&tid) {
                                            return Some(npc.position + Vec3::Y * 1.55);
                                        }
                                        if let Some(ext) = sess.external_enemies.iter().find(|e| e.id == tid) {
                                            return Some(ext.position + Vec3::Y * 1.55);
                                        }
                                    }
                                    if sess.dialogues.blocks_player_locomotion() {
                                        if let Some(npc) = sess
                                            .npcs
                                            .active_npcs
                                            .values()
                                            .filter(|n| n.alive)
                                            .min_by(|a, b| {
                                                a.position
                                                    .distance_squared(player_pos_now)
                                                    .partial_cmp(&b.position.distance_squared(player_pos_now))
                                                    .unwrap_or(std::cmp::Ordering::Equal)
                                            })
                                        {
                                            if npc.position.distance(player_pos_now) < 5.0 {
                                                return Some(npc.position + Vec3::Y * 1.60);
                                            }
                                        }
                                    }
                                    sess.weapons
                                        .iter()
                                        .find(|w| {
                                            w.state
                                                == engine_gameplay::weapon_state::WeaponLifecycleState::AvailableForPickup
                                        })
                                        .map(|w| w.world_position + Vec3::Y * 0.20)
                                });
                                if look_at_target.is_some() && attack.is_none() {
                                    engine_animation::procedural_ik::apply_aim_offset_and_look_at(
                                        skel,
                                        &mut pose,
                                        player_pos_now,
                                        player_rot_now,
                                        rig_scl,
                                        0.0,
                                        0.0,
                                        look_at_target,
                                        0.55,
                                    );
                                }

                                // WS27, WS60 & WS61: Secondary motion springs + procedural facial expression driver
                                let vel_world = if dt > 1e-4 {
                                    (player_pos_now - prev_pos) / dt
                                } else {
                                    Vec3::ZERO
                                };
                                let combat_imp = if attack.is_some() { 0.85 } else { 0.0 };
                                let cam_dist_now = self.camera.position.distance(player_pos_now);
                                self.player_secondary_motion.step(
                                    vel_world,
                                    self.player_ctrl.yaw,
                                    combat_imp,
                                    cam_dist_now,
                                    dt,
                                );
                                let expr = std::env::var("RDE_CAPTURE_EXPRESSION")
                                    .ok()
                                    .and_then(|s| {
                                        engine_animation::secondary_motion::CharacterExpressionPreset::from_name(&s)
                                    })
                                    .unwrap_or_else(|| {
                                        use engine_animation::secondary_motion::CharacterExpressionPreset;
                                        let st_l = sm.current_state.to_ascii_lowercase();
                                        if st_l.contains("scream") || st_l.contains("growl") || st_l.contains("sing") {
                                            CharacterExpressionPreset::Shouting
                                        } else if self.damage_flash_timer > 0.05 || st_l.contains("hit") {
                                            CharacterExpressionPreset::Hurt
                                        } else if attack.is_some() {
                                            CharacterExpressionPreset::Angry
                                        } else if self
                                            .m50_session
                                            .as_ref()
                                            .is_some_and(|s| s.targeting.hard_locked_target.is_some())
                                        {
                                            CharacterExpressionPreset::CombatFocus
                                        } else if dialogue_active {
                                            CharacterExpressionPreset::Determined
                                        } else {
                                            CharacterExpressionPreset::Neutral
                                        }
                                    });
                                let speak_01 = if dialogue_active { 0.75 } else { 0.0 };
                                self.player_secondary_motion.apply_to_pose(
                                    skel,
                                    &mut pose,
                                    expr,
                                    speak_01,
                                    self.elapsed,
                                );

                                // WS46–WS57: Canonical Multi-Weapon State Machine + Two-Hand LeftHand Neck IK + World RigidBody Lifecycle!
                                let used_m50_weapons = if let Some(ref sess) = self.m50_session {
                                    !sess.weapons.is_empty()
                                } else {
                                    false
                                };
                                engine_animation::procedural_ik::apply_twist_and_anatomical_constraints(
                                    skel,
                                    &mut pose,
                                );
                                if used_m50_weapons {
                                    let globals = skel.compute_global_bone_matrices(&pose);
                                    let player_mat = glam::Mat4::from_scale_rotation_translation(
                                        Vec3::splat(rig_scl),
                                        player_rot_now,
                                        player_pos_now,
                                    );
                                    let holster_sway = self.player_secondary_motion.holster_socket_delta_quat();
                                    let mut active_weapon_base_tip: Option<(Vec3, Vec3)> = None;
                                    if let Some(ref sess) = self.m50_session {
                                        let force_hand_env = std::env::var_os("RDE_CAPTURE_WEAPON_IN_HAND")
                                            .is_some_and(|v| v == "1");
                                        let mut world = self.ctx.world.write();
                                        for (w_idx, wsm) in sess.weapons.iter().enumerate() {
                                            let b_idx = find_bone_index_by_suffix(skel, &wsm.spec.back_socket.bone_name)
                                                .unwrap_or(0);
                                            let h_idx = find_bone_index_by_suffix(skel, &wsm.spec.right_hand_socket.bone_name)
                                                .unwrap_or(b_idx);
                                            let (_, b_rot, b_pos) = (player_mat * globals[b_idx]).to_scale_rotation_translation();
                                            let (_, h_rot, h_pos) = (player_mat * globals[h_idx]).to_scale_rotation_translation();

                                            let mut eval_wsm = wsm.clone();
                                            let st_lower = sm.current_state.to_ascii_lowercase();
                                            let is_running = st_lower.contains("run") || st_lower.contains("sprint");
                                            let is_moving = is_running || st_lower.contains("walk") || st_lower.contains("strafe");
                                            let is_blocking = self.keys.contains(&KeyCode::KeyV)
                                                || self.keys.contains(&KeyCode::ControlLeft)
                                                || self.keys.contains(&KeyCode::ControlRight);
                                            let active_atk_tag = attack.map(|(tag, _)| tag);
                                            eval_wsm.resolve_grip_profile(
                                                is_blocking,
                                                is_moving,
                                                is_running,
                                                active_atk_tag,
                                            );
                                            if force_hand_env && w_idx == sess.active_weapon_idx {
                                                eval_wsm.state = engine_gameplay::weapon_state::WeaponLifecycleState::Equipped;
                                                eval_wsm.hand_socket_blend = 1.0;
                                                eval_wsm.left_hand_ik_weight = if eval_wsm.spec.two_handed_grip { 1.0 } else { 0.0 };
                                                eval_wsm.world_body_active = false;
                                            }
                                            let (mut wpos, mut wrot, wscl, left_grip, left_grip_rot, left_pole, weapon_tip) =
                                                eval_wsm.evaluate_world_attachment_with_profile(
                                                    (b_pos, b_rot),
                                                    (h_pos, h_rot),
                                                    holster_sway,
                                                );
                                            if w_idx == sess.active_weapon_idx {
                                                active_weapon_base_tip = Some((wpos, weapon_tip));
                                                if let Some(lg) = left_grip {
                                                    let _ = engine_animation::procedural_ik::apply_hand_ik(
                                                        skel, &mut pose, player_pos_now, player_rot_now,
                                                        rig_scl, true, lg, left_grip_rot,
                                                        left_pole,
                                                        eval_wsm.left_hand_ik_weight,
                                                    );
                                                }
                                                if let Some(profile) = self.instrument_grip.as_ref().filter(|profile| {
                                                    eval_wsm.spec.mesh_name.as_deref() == Some(profile.mesh.as_str())
                                                        && !eval_wsm.world_body_active
                                                        && eval_wsm.hand_socket_blend > 0.0
                                                }) {
                                                    if let Some(palms) = profile.palms(skel, &pose, player_mat) {
                                                        let playing = eval_wsm.performance != engine_gameplay::weapon_state::InstrumentPerformanceMode::Inactive;
                                                        (wpos, wrot) = profile.fit(
                                                            palms, (wpos, wrot), wscl.y,
                                                            eval_wsm.hand_socket_blend,
                                                            (eval_wsm.left_hand_ik_weight / 0.8).min(1.0), playing,
                                                        );
                                                    }
                                                }
                                            }
                                            if let Some(wid) = world.find_by_name(&eval_wsm.spec.entity_name).map(|e| e.id) {
                                                if eval_wsm.world_body_active {
                                                    let need_sync = world
                                                        .get(wid)
                                                        .is_some_and(|we| we.transform.position.distance(wpos) > 0.03);
                                                    if need_sync && self.physics.has_body(wid) {
                                                        self.physics.remove_body(wid);
                                                    }
                                                    if !self.physics.has_body(wid) {
                                                        self.physics.add_body(
                                                            wid,
                                                            wpos,
                                                            wrot,
                                                            &RigidBodyDesc {
                                                                kind: BodyKind::Static,
                                                                shape: ColliderShapeDesc::Box {
                                                                    half_extents: eval_wsm.spec.world_collider_half_extents,
                                                                },
                                                                ..Default::default()
                                                            },
                                                        );
                                                    }
                                                } else if self.physics.has_body(wid) {
                                                    self.physics.remove_body(wid);
                                                }
                                                if let Some(we) = world.get_mut(wid) {
                                                    we.transform.position = wpos;
                                                    we.transform.rotation = wrot;
                                                    if we.mesh.as_deref() != Some("cube") {
                                                        we.transform.scale = wscl;
                                                    }
                                                    if !self.weapon_socket_logged && w_idx == sess.active_weapon_idx {
                                                        self.weapon_socket_logged = true;
                                                        self.ctx.logger.info(
                                                            "WeaponSocket",
                                                            format!(
                                                                "Attached '{}' (state={:?}) at ({:.2}, {:.2}, {:.2})",
                                                                eval_wsm.spec.entity_name,
                                                                eval_wsm.state,
                                                                wpos.x,
                                                                wpos.y,
                                                                wpos.z
                                                            ),
                                                        );
                                                    }
                                                }
                                            }
                                        }
                                    }
                                    if let Some(ref mut sess) = self.m50_session {
                                        sess.last_weapon_base_tip = active_weapon_base_tip;
                                    }
                                } else if let Some(ref ws) = self.weapon_socket {
                                    let in_hand = attack.is_some()
                                        || std::env::var_os("RDE_CAPTURE_WEAPON_IN_HAND")
                                            .is_some_and(|v| v == "1");
                                    let bone_name = if in_hand { &ws.hand_bone } else { &ws.holster_bone };
                                    if let Some(bone_idx) = find_bone_index_by_suffix(skel, bone_name) {
                                        let globals = skel.compute_global_bone_matrices(&pose);
                                        if let Some(&bone_mat) = globals.get(bone_idx) {
                                            let mut world = self.ctx.world.write();
                                            let player_mat = world
                                                .get(rid)
                                                .map(|pe| pe.transform.matrix())
                                                .unwrap_or(glam::Mat4::IDENTITY);
                                            let offset = if in_hand { ws.hand_offset } else { ws.holster_offset };
                                            let euler = if in_hand { ws.hand_euler_deg } else { ws.holster_euler_deg };
                                            let local_rot = Quat::from_euler(
                                                glam::EulerRot::YXZ,
                                                euler[1].to_radians(),
                                                euler[0].to_radians(),
                                                euler[2].to_radians(),
                                            );
                                            let (_, bone_world_rot, bone_world_pos) =
                                                (player_mat * bone_mat).to_scale_rotation_translation();
                                            let wpos = bone_world_pos
                                                + bone_world_rot * Vec3::from_array(offset);
                                            let wrot = bone_world_rot * local_rot;
                                            if let Some(wid) = world.find_by_name(&ws.entity_name).map(|e| e.id) {
                                                if self.physics.has_body(wid) {
                                                    self.physics.remove_body(wid);
                                                }
                                                if let Some(we) = world.get_mut(wid) {
                                                    we.transform.position = wpos;
                                                    we.transform.rotation = wrot;
                                                    we.transform.scale = Vec3::splat(ws.scale);
                                                    if !self.weapon_socket_logged {
                                                        self.weapon_socket_logged = true;
                                                        self.ctx.logger.info(
                                                            "WeaponSocket",
                                                            format!("Attached '{}' to bone '{}' at ({:.2}, {:.2}, {:.2})", ws.entity_name, skel.bones[bone_idx].name, wpos.x, wpos.y, wpos.z),
                                                        );
                                                    }
                                                }
                                            } else if !self.weapon_socket_logged {
                                                self.weapon_socket_logged = true;
                                                self.ctx.logger.warn("WeaponSocket", format!("Entity '{}' not found in world", ws.entity_name));
                                            }
                                        }
                                    } else if !self.weapon_socket_logged {
                                        self.weapon_socket_logged = true;
                                        self.ctx.logger.warn("WeaponSocket", format!("Bone '{}' not found in skeleton ({} bones)", bone_name, skel.bones.len()));
                                    }
                                }
                                if std::env::var_os("RDE_CAPTURE_BIND_POSE")
                                    .is_some_and(|v| v == "1")
                                {
                                    pose = skel.bones.iter().map(|b| b.local_bind_pose).collect();
                                }
                                let skin_mats = if std::env::var_os("RDE_CAPTURE_UNSKINNED")
                                    .is_some_and(|v| v == "1")
                                {
                                    vec![glam::Mat4::IDENTITY; skel.bones.len()]
                                } else {
                                    skel.compute_skin_matrices(&pose)
                                };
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
                                        if r.queue_character_pose(
                                            name, mesh, &skin_mats, &morphs,
                                            self.player_limiters.get_mut(name),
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
                                if let Some(session) = self.m50_session.as_mut() {
                                    session.update_rendered_strike_from_pose(
                                        skel,
                                        &pose,
                                        player_pos_now,
                                        player_rot_now,
                                        rig_scl,
                                        &sm.current_state,
                                    );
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
                            let step = dir * (z.walk_speed * dt);
                            if self.physics.metrics().total_colliders > 0 {
                                z_pos = self
                                    .physics
                                    .move_character_capsule_stateful(
                                        z_pos,
                                        step,
                                        0.34,
                                        1.75,
                                        0.40,
                                        46.0,
                                        true,
                                        dt,
                                        Some(z.entity_id),
                                    )
                                    .position;
                            } else {
                                z_pos += step;
                            }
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
                if entity_count != self.last_synced_entity_count || collision_dirty {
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
                let player_rig_vfx = remy_id
                    .zip(self.remy_skel.as_ref())
                    .zip(player_pose.as_deref())
                    .map(|((id, skeleton), pose)| (id, skeleton, pose));
                sync_vfx_attachments(&mut self.niagara, &self.ctx.world.read(), player_rig_vfx);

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
                let mut m50_post_teleport: Option<(Vec3, f32)> = None;
                let mut m50_post_quit = false;
                let mut m50_post_ui_blocks: Option<bool> = None;
                let mut m50_post_bursts: Vec<engine_gameplay::m50_unified_session::CombatVfxBurst> = Vec::new();
                let mut m50_post_vfx_cues: Vec<(String, Vec3)> = Vec::new();
                let mut m50_post_audio_cues: Vec<String> = Vec::new();
                let mut m50_post_player_dmg = 0.0_f32;
                let mut m50_post_hitstop_s = 0.0_f32;
                let mut m50_post_cam_shake = 0.0_f32;
                let mut m50_post_player_imp = Vec3::ZERO;
                let mut m50_post_player_sep = Vec3::ZERO;
                // Project the HUD through the very same camera used for the scene.
                if let Some(capture) = self.capture.as_ref() {
                    let follow_cam = std::env::var_os("RDE_CAPTURE_FOLLOW_CAM")
                        .is_some_and(|v| v == "1");
                    let in_dialogue = self
                        .m50_session
                        .as_ref()
                        .is_some_and(|s| s.dialogues.blocks_player_locomotion());
                    if follow_cam {
                        if !in_dialogue {
                            let cy = self.player_ctrl.cam_yaw;
                            let back = Vec3::new(-cy.sin(), 0.0, -cy.cos());
                            let right_v = Vec3::new(cy.cos(), 0.0, -cy.sin());
                            let shoulder = right_v * 0.28;
                            self.camera.target =
                                self.player_ctrl.position + shoulder + Vec3::new(0.0, 1.22, 0.0);
                            let mut cam_pos =
                                self.player_ctrl.position + shoulder + back * 3.25 + Vec3::new(0.0, 1.68, 0.0);
                            let arm_vec = cam_pos - self.camera.target;
                            let arm_len = arm_vec.length();
                            if arm_len > 0.25 {
                                let arm_dir = arm_vec / arm_len;
                                if let Some(hit) = self.physics.raycast(self.camera.target, arm_dir, arm_len) {
                                    if hit.distance > 0.35 && hit.distance < arm_len {
                                        cam_pos = self.camera.target + arm_dir * (hit.distance - 0.22).max(0.45);
                                    }
                                }
                            }
                            self.camera.position = cam_pos;
                        }
                        self.camera.fov_degrees = capture.view.fov;
                    } else {
                        self.camera.position = capture.view.position;
                        self.camera.target = capture.view.target;
                        self.camera.fov_degrees = capture.view.fov;
                    }
                }
                let (prims, ppp, tex_delta) = if let Some(win) = &self.window {
                    let show_splash = self.config.enable_splash_screen
                        && self.elapsed < self.config.splash_duration_secs;
                    if show_splash
                        || dmg_flash > 0.0
                        || toast_text.is_some()
                        || self.player_hp <= 0.0
                        || self.hud.is_some()
                        || self.m50_session.is_some()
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
                        let mut m50_teleport: Option<(Vec3, f32)> = None;
                        let mut m50_align_yaw: Option<f32> = None;
                        let mut m50_dlg_cam: Option<(Vec3, Vec3)> = None;
                        let mut m50_boss_bar: Option<(String, f32, f32, u8)> = None;
                        let mut m50_wpn_label = String::new();
                        let mut m50_demo_done = false;
                        let mut m50_quit = false;
                        let mut m50_ui_blocks = false;
                        let mut m50_frame_bursts: Vec<engine_gameplay::m50_unified_session::CombatVfxBurst> = Vec::new();
                        let mut m50_vfx_cues: Vec<(String, Vec3)> = Vec::new();
                        let mut m50_audio_cues: Vec<String> = Vec::new();
                        let mut m50_player_dmg = 0.0_f32;
                        let mut m50_hitstop_s = 0.0_f32;
                        let mut m50_cam_shake = 0.0_f32;
                        let mut m50_player_imp = Vec3::ZERO;
                        let mut m50_player_sep = Vec3::ZERO;
                        let camera_snap = self.camera.clone();
                        let ctx_clone = self.ctx.clone();
                        // Keep taps released between redraws for one input tick.
                        let mut keys_now = self.keys.clone();
                        keys_now.extend(self.pending_key_presses.drain());
                        let lmb_edge = std::mem::take(&mut self.lmb_just_pressed);
                        let rmb_edge = std::mem::take(&mut self.rmb_just_pressed);

                        // Mirror 3D animated enemy rigs (`self.zombies`) using live world positions
                        if let Some(ref mut sess) = self.m50_session {
                            if !self.zombies.is_empty() {
                                let w = self.ctx.world.read();
                                sess.external_enemies = self
                                    .zombies
                                    .iter()
                                    .enumerate()
                                    .filter(|(_, z)| z.crowd_active)
                                    .map(|(i, z)| {
                                        let is_boss = z.display_name.to_lowercase().contains("boss")
                                            || z.display_name.to_lowercase().contains("capo")
                                            || z.display_name.to_lowercase().contains("re ");
                                        let live_pos = w
                                            .get(z.entity_id)
                                            .map(|e| e.transform.position)
                                            .unwrap_or(z.spawn_pos);
                                        engine_gameplay::m50_unified_session::ExternalCombatantMirror {
                                            id: 1000 + i as u64,
                                            entity_id: Some(z.entity_id),
                                            name: z.display_name.clone(),
                                            level: if is_boss { 30 } else { 28 },
                                            position: live_pos,
                                            hp: z.hp,
                                            max_hp: z.max_hp,
                                            alive: z.alive,
                                            is_boss,
                                        }
                                    })
                                    .collect();
                            }
                        }

                        let m50_sess_opt = &mut self.m50_session;
                        let m50_phys_opt = &mut self.physics;
                        let m50_backend = &mut self.m50_ui_backend;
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
                            } else if let Some(ref mut sess) = m50_sess_opt {
                                // Canonical M50 UnifiedGameplaySession + DragonUiEguiBackend (100% shared with PIE!)
                                {
                                    let mut di = ctx_clone.dragon_input.write();
                                    di.begin_frame();
                                    di.set_axis_2d("Move", [raw_right, raw_fwd]);
                                    di.feed_digital_action(
                                        "Attack",
                                        lmb_edge || keys_now.contains(&KeyCode::KeyJ),
                                        0.12,
                                    );
                                    di.feed_digital_action(
                                        "HeavyAttack",
                                        rmb_edge || keys_now.contains(&KeyCode::KeyK),
                                        0.12,
                                    );
                                    di.feed_digital_action(
                                        "Block",
                                        keys_now.contains(&KeyCode::KeyV)
                                            || keys_now.contains(&KeyCode::ControlLeft)
                                            || keys_now.contains(&KeyCode::ControlRight),
                                        0.12,
                                    );
                                    for (kc, act) in [
                                        (KeyCode::KeyE, "Interact"),
                                        (KeyCode::KeyF, "Examine"),
                                        (KeyCode::KeyB, "BandFollow"),
                                        (KeyCode::KeyR, "DrawSheatheWeapon"),
                                        (KeyCode::KeyG, "PlayInstrument"),
                                        (KeyCode::KeyX, "DropWeapon"),
                                        (KeyCode::KeyC, "KickAttack"),
                                        (KeyCode::KeyZ, "Dodge"),
                                        (KeyCode::Digit1, "Ability1"),
                                        (KeyCode::Digit2, "Ability2"),
                                        (KeyCode::Digit3, "Ability3"),
                                        (KeyCode::Digit4, "Ability4"),
                                        (KeyCode::Tab, "LockOn"),
                                        (KeyCode::KeyQ, "SwitchTarget"),
                                        (KeyCode::KeyI, "Inventory"),
                                        (KeyCode::KeyL, "QuestJournal"),
                                        (KeyCode::KeyM, "Map"),
                                        (KeyCode::Escape, "Pause"),
                                        (KeyCode::F5, "QuickSave"),
                                        (KeyCode::F9, "QuickLoad"),
                                        (KeyCode::ArrowUp, "ChoiceUp"),
                                        (KeyCode::ArrowDown, "ChoiceDown"),
                                        (KeyCode::Enter, "ChoiceConfirm"),
                                        (KeyCode::Digit1, "Choice1"),
                                        (KeyCode::Digit2, "Choice2"),
                                        (KeyCode::Digit3, "Choice3"),
                                        (KeyCode::Digit4, "Choice4"),
                                    ] {
                                        di.feed_digital_action(act, keys_now.contains(&kc), 0.12);
                                    }
                                }
                                let frame_out = sess.tick(
                                    dt,
                                    player_pos,
                                    player_yaw,
                                    &camera_snap,
                                    [scr.width(), scr.height()],
                                    &ctx_clone,
                                    Some(m50_phys_opt),
                                    true,
                                );
                                m50_teleport = frame_out.requested_teleport;
                                m50_align_yaw = frame_out.requested_player_yaw;
                                m50_dlg_cam = frame_out.dialogue_camera_focus;
                                m50_boss_bar = frame_out.boss_status.clone();
                                m50_wpn_label = frame_out.weapon_hud_label.clone();
                                m50_demo_done = frame_out.demo_completed && !sess.ui.is_layer_open("MainMenu");
                                m50_quit = frame_out.requested_quit;
                                m50_ui_blocks = sess.ui.blocks_gameplay_input();
                                m50_frame_bursts = frame_out.combat_vfx_bursts.clone();
                                m50_vfx_cues = frame_out.vfx_cues.clone();
                                m50_audio_cues = frame_out.audio_cues.clone();
                                m50_player_dmg = frame_out.player_damage_taken;
                                m50_hitstop_s = frame_out.hitstop_s;
                                m50_cam_shake = frame_out.camera_shake;
                                m50_player_imp = frame_out.player_impulse_vel;
                                m50_player_sep = frame_out.player_separation_delta;

                                egui::Area::new(egui::Id::new("runtime_m50_dragon_ui"))
                                    .fixed_pos(scr.min)
                                    .order(egui::Order::Foreground)
                                    .interactable(false)
                                    .show(ui_ctx, |ui| {
                                        let painter = ui.painter_at(scr);
                                        m50_backend.paint_world_space_projections(
                                            &painter,
                                            scr,
                                            &frame_out.projected_world_ui,
                                            sess.ui.clock_seconds(),
                                        );
                                        m50_backend.render_runtime_overlay(
                                            ui_ctx,
                                            &painter,
                                            scr,
                                            &mut sess.ui,
                                            &ctx_clone,
                                            dt,
                                        );
                                        if let Some((ref bname, bhp, bmax, bphase)) = m50_boss_bar {
                                            if bhp > 0.0 && player_pos.distance(Vec3::new(0.4, 0.0, -16.5)) < 26.0 {
                                                let bw = 420.0_f32.min(scr.width() * 0.45);
                                                let bx = scr.center().x - bw * 0.5;
                                                let by = scr.top() + 88.0;
                                                let rect = egui::Rect::from_min_size(egui::pos2(bx, by), egui::vec2(bw, 22.0));
                                                painter.rect_filled(rect, 4.0, egui::Color32::from_rgba_unmultiplied(18, 8, 22, 215));
                                                let fill_w = (bhp / bmax.max(1.0)).clamp(0.0, 1.0) * (bw - 4.0);
                                                painter.rect_filled(
                                                    egui::Rect::from_min_size(egui::pos2(bx + 2.0, by + 2.0), egui::vec2(fill_w, 18.0)),
                                                    3.0,
                                                    egui::Color32::from_rgb(205, 36, 138),
                                                );
                                                painter.rect_stroke(rect, 4.0, egui::Stroke::new(1.5_f32, egui::Color32::from_rgb(245, 200, 66)));
                                                painter.text(
                                                    egui::pos2(scr.center().x, by - 11.0),
                                                    egui::Align2::CENTER_CENTER,
                                                    format!("👑 {} — FASE {} ({:.0}/{:.0})", bname.to_uppercase(), bphase, bhp, bmax),
                                                    egui::FontId::proportional(13.5),
                                                    egui::Color32::from_rgb(255, 220, 96),
                                                );
                                            }
                                        }
                                        if !m50_wpn_label.is_empty() && !m50_ui_blocks {
                                            let wrect = egui::Rect::from_min_size(
                                                egui::pos2(scr.left() + 18.0, scr.top() + 146.0),
                                                egui::vec2(260.0, 24.0),
                                            );
                                            painter.rect_filled(wrect, 4.0, egui::Color32::from_rgba_unmultiplied(14, 16, 24, 210));
                                            painter.rect_stroke(wrect, 4.0, egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(0, 210, 255)));
                                            painter.text(
                                                egui::pos2(wrect.left() + 10.0, wrect.center().y),
                                                egui::Align2::LEFT_CENTER,
                                                &m50_wpn_label,
                                                egui::FontId::proportional(12.5),
                                                egui::Color32::WHITE,
                                            );
                                        }
                                        // Mandato 53 Fase 1.5 & 2.3: Crisp Metal Anime Skill Bar [1]-[4] with key badges,
                                        // skill names, energy costs, cooldown progress overlay & ready glow!
                                        if !m50_ui_blocks && sess.abilities.len() > sess.first_skill {
                                            let slot_count = (sess.abilities.len() - sess.first_skill).min(4);
                                            let slot_w = 136.0_f32;
                                            let slot_h = 54.0_f32;
                                            let gap = 8.0_f32;
                                            let total_w = slot_count as f32 * slot_w + (slot_count.saturating_sub(1)) as f32 * gap;
                                            let start_x = scr.center().x - total_w * 0.5;
                                            let base_y = scr.bottom() - slot_h - 18.0;
                                            for s_idx in 0..slot_count {
                                                let ab = &sess.abilities[sess.first_skill + s_idx];
                                                let cd_rem = sess.ability_cooldowns.get(&ab.attack_id).copied().unwrap_or(0.0);
                                                let can_afford = sess.player_energy >= ab.energy_cost;
                                                let ready = cd_rem <= 0.01 && can_afford;
                                                let rx = start_x + s_idx as f32 * (slot_w + gap);
                                                let srect = egui::Rect::from_min_size(egui::pos2(rx, base_y), egui::vec2(slot_w, slot_h));
                                                let bg = if ready {
                                                    egui::Color32::from_rgba_unmultiplied(22, 14, 34, 224)
                                                } else {
                                                    egui::Color32::from_rgba_unmultiplied(14, 14, 20, 196)
                                                };
                                                let border_col = if ready {
                                                    egui::Color32::from_rgb(192, 74, 255)
                                                } else if cd_rem > 0.01 {
                                                    egui::Color32::from_rgb(245, 165, 52)
                                                } else {
                                                    egui::Color32::from_rgb(76, 82, 98)
                                                };
                                                painter.rect_filled(srect, 5.0, bg);
                                                if cd_rem > 0.01 && ab.cooldown_s > 0.01 {
                                                    let frac = (cd_rem / ab.cooldown_s).clamp(0.0, 1.0);
                                                    let cd_rect = egui::Rect::from_min_size(
                                                        egui::pos2(srect.left(), srect.bottom() - slot_h * frac),
                                                        egui::vec2(slot_w, slot_h * frac),
                                                    );
                                                    painter.rect_filled(cd_rect, 4.0, egui::Color32::from_rgba_unmultiplied(0, 0, 0, 130));
                                                }
                                                painter.rect_stroke(srect, 5.0, egui::Stroke::new(1.5_f32, border_col));
                                                // Key badge [1]..[4]
                                                let badge = egui::Rect::from_min_size(egui::pos2(srect.left() + 5.0, srect.top() + 5.0), egui::vec2(18.0, 18.0));
                                                painter.rect_filled(badge, 3.0, border_col);
                                                painter.text(
                                                    badge.center(),
                                                    egui::Align2::CENTER_CENTER,
                                                    format!("{}", s_idx + 1),
                                                    egui::FontId::proportional(11.5),
                                                    egui::Color32::BLACK,
                                                );
                                                let short_name = ab.display_name.split('—').next().unwrap_or(&ab.display_name).trim();
                                                painter.text(
                                                    egui::pos2(srect.left() + 28.0, srect.top() + 14.0),
                                                    egui::Align2::LEFT_CENTER,
                                                    short_name,
                                                    egui::FontId::proportional(11.2),
                                                    if ready { egui::Color32::WHITE } else { egui::Color32::from_rgb(160, 168, 182) },
                                                );
                                                let status_txt = if cd_rem > 0.01 {
                                                    format!("CD {:.1}s", cd_rem)
                                                } else {
                                                    format!("EN {:.0} · {}", ab.energy_cost, if ready { "PRONTO" } else { "CARICA" })
                                                };
                                                painter.text(
                                                    egui::pos2(srect.left() + 8.0, srect.bottom() - 12.0),
                                                    egui::Align2::LEFT_CENTER,
                                                    status_txt,
                                                    egui::FontId::proportional(10.0),
                                                    if ready { egui::Color32::from_rgb(120, 232, 255) } else { egui::Color32::from_rgb(240, 184, 92) },
                                                );
                                            }
                                        }
                                    });
                                if m50_demo_done {
                                    egui::Area::new(egui::Id::new("runtime_m52_demo_complete"))
                                        .anchor(egui::Align2::CENTER_BOTTOM, [0.0, -34.0])
                                        .order(egui::Order::Foreground)
                                        .show(ui_ctx, |ui| {
                                            egui::Frame::none()
                                                .fill(egui::Color32::from_rgba_unmultiplied(14, 10, 24, 230))
                                                .stroke(egui::Stroke::new(2.0_f32, egui::Color32::from_rgb(165, 72, 240)))
                                                .rounding(egui::Rounding::same(8.0))
                                                .inner_margin(egui::Margin::symmetric(20.0, 12.0))
                                                .show(ui, |ui| {
                                                    ui.vertical_centered(|ui| {
                                                        ui.colored_label(
                                                            egui::Color32::from_rgb(255, 214, 80),
                                                            egui::RichText::new("🏆 MISSIONE COMPLETATA — PROBLEMI ALLA NOCE!").strong().size(17.0),
                                                        );
                                                        ui.colored_label(
                                                            egui::Color32::from_rgb(220, 228, 240),
                                                            "Piazza Noce è libera! Esplora liberamente, [ESC] Pausa / Rigioca o [F5] Salva.",
                                                        );
                                                    });
                                                });
                                        });
                                }
                            } else {
                                if let Some(hud) = hud_opt {
                                    let mut temp_rt = engine_ui::dragon_ui::DragonUiRuntime::new();
                                    temp_rt.set_hud_tree(hud.clone());
                                    egui::Area::new(egui::Id::new("runtime_umg_hud"))
                                        .fixed_pos(scr.min)
                                        .show(ui_ctx, |ui| {
                                            let painter = ui.painter_at(scr);
                                            m50_backend.render_runtime_overlay(
                                                ui_ctx,
                                                &painter,
                                                scr,
                                                &mut temp_rt,
                                                &ctx_clone,
                                                dt,
                                            );
                                        });
                                }
                                let _ = &self.action_rpg;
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
                                            "Premi [R] Riprova  •  [F9] Carica Salvataggio  •  [ESC] Menu",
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
                        if let Some(ay) = m50_align_yaw {
                            self.player_ctrl.yaw = ay;
                        }
                        if let Some((dpos, dtgt)) = m50_dlg_cam {
                            self.camera.position = self.camera.position.lerp(dpos, (dt * 6.0).clamp(0.0, 1.0));
                            self.camera.target = self.camera.target.lerp(dtgt, (dt * 6.0).clamp(0.0, 1.0));
                        }
                        m50_post_teleport = m50_teleport;
                        m50_post_quit = m50_quit;
                        m50_post_bursts = m50_frame_bursts;
                        m50_post_vfx_cues = m50_vfx_cues;
                        m50_post_audio_cues = m50_audio_cues;
                        m50_post_player_dmg = m50_player_dmg;
                        m50_post_hitstop_s = m50_hitstop_s;
                        m50_post_cam_shake = m50_cam_shake;
                        m50_post_player_imp = m50_player_imp;
                        m50_post_player_sep = m50_player_sep;
                        if self.m50_session.is_some() {
                            m50_post_ui_blocks = Some(m50_ui_blocks);
                        }
                        let prims = self.egui_ctx.tessellate(out.shapes, ppp);
                        (prims, ppp, Some(out.textures_delta))
                    } else {
                        (Vec::new(), 1.0, None)
                    }
                } else {
                    (Vec::new(), 1.0, None)
                };

                if let Some(ref sess) = self.m50_session {
                    self.player_hp = (sess.player_hp / sess.player_max_hp.max(1.0) * 100.0).max(0.0);
                }
                if let Some((tp_pos, tp_yaw)) = m50_post_teleport {
                    self.reset_player_spawn_state(tp_pos, tp_yaw);
                }
                if let Some(tag) = self.m50_session.as_mut().and_then(|s| s.pending_attack_audio.take()) {
                    self.action_sounds.play(&self.audio, &tag, self.config.master_volume, 1.0);
                }
                if m50_post_player_dmg > 0.0 {
                    self.damage_flash_timer = (self.damage_flash_timer + 0.36).min(0.55);
                }
                if m50_post_hitstop_s > 0.0 {
                    self.combat_hitstop_s = self.combat_hitstop_s.max(m50_post_hitstop_s);
                }
                if m50_post_cam_shake > 0.0 {
                    self.camera.shake_intensity = self.camera.shake_intensity.max(m50_post_cam_shake);
                }
                if m50_post_player_imp.length_squared() > 1e-4 {
                    self.player_ctrl.external_velocity += m50_post_player_imp;
                }
                if m50_post_player_sep.length_squared() > 1e-6 {
                    let prev_p = self.player_ctrl.position;
                    let moved = if self.physics.metrics().total_colliders > 0 {
                        self.physics
                            .move_character_capsule_stateful(
                                prev_p,
                                m50_post_player_sep,
                                PLAYER_RADIUS,
                                PLAYER_HEIGHT,
                                0.40,
                                46.0,
                                self.player_ctrl.grounded,
                                raw_dt.max(1.0 / 120.0),
                                remy_id,
                            )
                            .position
                    } else {
                        prev_p + m50_post_player_sep
                    };
                    self.player_ctrl.position = moved;
                }
                for burst in m50_post_bursts {
                    let cam_n = (self.camera.position - burst.position).normalize_or_zero();
                    let imp_n = if cam_n.length_squared() > 0.1 {
                        cam_n
                    } else {
                        burst.impact_normal
                    };
                    let _ = self.niagara.vfx.spawn_system_at_location(
                        &burst.preset,
                        burst.position,
                        burst.scale.clamp(0.4, 3.0),
                        "CombatTekkenVfx",
                        Some(engine_render::niagara::NiagaraUserParams {
                            intensity: burst.intensity.clamp(0.4, 3.0),
                            impact_normal: imp_n,
                            ..Default::default()
                        }),
                    );
                }
                for (preset, pos) in m50_post_vfx_cues {
                    let cam_n = (self.camera.position - pos).normalize_or_zero();
                    let _ = self.niagara.vfx.spawn_system_at_location(
                        &preset,
                        pos,
                        1.0,
                        "CombatVfxCue",
                        (cam_n.length_squared() > 0.1).then(|| engine_render::niagara::NiagaraUserParams {
                            impact_normal: cam_n,
                            ..Default::default()
                        }),
                    );
                }
                for cue in m50_post_audio_cues {
                    if !self.action_sounds.play(&self.audio, &cue, self.config.master_volume, 1.0) {
                        let vol = (self.config.master_volume * 0.48).clamp(0.05, 0.85);
                        if cue.contains("parry") {
                            let p = engine_audio::MetaSoundPatch::preset_surface_impact(PhysicalSurfaceType::Metal);
                            self.audio.play_patch_pitched(&p, &std::collections::HashMap::new(), vol, vol, 1.65);
                        } else if cue.contains("block") {
                            let p = engine_audio::MetaSoundPatch::preset_surface_impact(PhysicalSurfaceType::Metal);
                            self.audio.play_patch_pitched(&p, &std::collections::HashMap::new(), vol * 0.85, vol * 0.85, 0.92);
                        } else if cue.contains("heavy") || cue.contains("wall_slam") || cue.contains("knockdown") {
                            let p = engine_audio::MetaSoundPatch::preset_explosion();
                            self.audio.play_patch_pitched(&p, &std::collections::HashMap::new(), vol, vol, 1.65);
                        } else if cue.contains("weapon") {
                            let p = engine_audio::MetaSoundPatch::preset_surface_impact(PhysicalSurfaceType::Metal);
                            self.audio.play_patch_pitched(&p, &std::collections::HashMap::new(), vol, vol, 1.25);
                        } else if cue.contains("dodge") {
                            let p = engine_audio::MetaSoundPatch::preset_footstep(PhysicalSurfaceType::Concrete);
                            self.audio.play_patch_pitched(&p, &std::collections::HashMap::new(), vol * 0.75, vol * 0.75, 1.35);
                        } else if cue.contains("hit") || cue.contains("hurt") {
                            let p = engine_audio::MetaSoundPatch::preset_surface_impact(PhysicalSurfaceType::Wood);
                            self.audio.play_patch_pitched(&p, &std::collections::HashMap::new(), vol, vol, 1.05);
                        }
                    }
                }
                // Step Niagara AFTER sess.tick() so newly triggered Tekken hit sparks emit immediately on frame 0!
                self.niagara.update_with_camera(raw_dt, self.camera.position);
                for (_, tag) in self.niagara.vfx.finished_instance_ids.drain(..) {
                    self.blueprints.dispatch_vfx_finished(&tag, raw_dt, &self.ctx);
                }
                for event in self.niagara.vfx.exported_events.drain(..) {
                    self.blueprints.dispatch_vfx_collision(
                        &event.system_name,
                        &event.hook_name,
                        event.position,
                        event.velocity,
                        raw_dt,
                        &self.ctx,
                    );
                }
                if let Some(ui_blocks) = m50_post_ui_blocks {
                    if let Some(w) = self.window.as_ref() {
                        if ui_blocks {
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
                if m50_post_quit {
                    self.plugins.unload_all(&self.ctx);
                    event_loop.exit();
                    return;
                }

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

                let forward = (self.camera.target - self.camera.position).normalize_or_zero();
                let cam_right = forward.cross(Vec3::Y).normalize_or_zero();
                let cam_up = cam_right.cross(forward).normalize_or_zero();
                let (vfx_alpha_mesh, vfx_add_mesh) =
                    self.niagara.build_dual_vfx_meshes(self.camera.position, cam_right, cam_up);
                let vfx_dyn_lights = self.niagara.vfx.collect_dynamic_lights(self.elapsed);
                if let (Some(cap), Some(id), Some(pose)) =
                    (&self.capture, remy_id, player_pose.as_deref())
                {
                    if city_has_collision && cap.frames >= 8 && std::env::var_os("RDE_MOTION_TRACE").is_some() {
                        let actor = self.ctx.world.read().world_matrix(id);
                        self.trace_motion(cap.frames - 8, actor, pose);
                        if let Some(session) = &self.m50_session {
                            for rig in session.skeletal_npcs.rigs.values() {
                                let npc = session.npcs.active_npcs.get(&rig.npc_id);
                                // Fingerprint the actual palette sent to the renderer, not the controller clock.
                                let mut hash = 0xcbf29ce484222325u64;
                                let mut finite = true;
                                for m in &rig.skin_mats {
                                    for v in m.to_cols_array() {
                                        finite &= v.is_finite();
                                        hash = (hash ^ u64::from(v.to_bits())).wrapping_mul(0x100000001b3);
                                    }
                                }
                                println!("NPC_POSE {}", serde_json::json!({
                                    "frame": cap.frames - 8, "id": rig.npc_id, "model": rig.template_key,
                                    "state": rig.current_state, "time": rig.anim_time, "finite": finite,
                                    "bones": rig.skin_mats.len(), "palette": hash,
                                    "position": npc.map(|n| n.position.to_array()),
                                    "hp": npc.map(|n| n.current_hp),
                                    "player_hp": session.player_hp,
                                    "strike_active": npc.map(|n| n.strike_active()),
                                    "strike_spent": npc.map(|n| n.attack_contact_spent),
                                    "behavior": npc.map(|n| format!("{:?}", n.behavior)),
                                    "follow": session.npcs.companion_follow_enabled,
                                    "meshes": rig.parts.iter().map(|p| &p.0).collect::<Vec<_>>(),
                                }));
                            }
                        }
                    }
                }
                if let Some(r) = self.renderer.as_mut() {
                    r.vfx_additive_mesh = Some(vfx_add_mesh);
                    r.vfx_dynamic_lights = vfx_dyn_lights;
                    if let Some(ref sess) = self.m50_session {
                        for (mkey, base_md, skin_mats) in sess.skeletal_npcs.skin_queue_items() {
                            r.queue_skin_pose(mkey, base_md, skin_mats);
                        }
                    }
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
                        let video_dir_opt = std::env::var("RDE_CAPTURE_VIDEO_DIR").ok();
                        let video_total_frames = std::env::var("RDE_CAPTURE_VIDEO_FRAMES")
                            .ok()
                            .and_then(|s| s.parse::<u64>().ok())
                            .unwrap_or(0);
                        let video_stride = std::env::var("RDE_CAPTURE_VIDEO_STRIDE")
                            .ok()
                            .and_then(|s| s.parse::<u64>().ok())
                            .unwrap_or(1)
                            .max(1);
                        if warmed {
                            if let Some(ref vdir) = video_dir_opt {
                                let vf_idx = capture.frames - 8;
                                if vf_idx < video_total_frames && (vf_idx % video_stride == 0) {
                                    let out_idx = vf_idx / video_stride;
                                    let frame_p = Path::new(vdir).join(format!("frame_{out_idx:05}.png"));
                                    let _ = r.request_screenshot_png(&self.ctx, &frame_p);
                                }
                                if vf_idx == video_total_frames && capture.screenshot_frame.is_none() {
                                    r.request_screenshot_png(&self.ctx, &capture.file)
                                        .expect("Queue standalone final video screenshot");
                                    capture.screenshot_frame = Some(capture.frames);
                                }
                            } else if capture.screenshot_frame.is_none()
                                && elapsed.as_secs() >= u64::from(capture.view.soak_seconds)
                            {
                                r.request_screenshot_png(&self.ctx, &capture.file)
                                    .expect("Queue standalone screenshot");
                                capture.screenshot_frame = Some(capture.frames);
                            }
                        }
                        let hide_capture_ui = std::env::var_os("RDE_CAPTURE_HIDE_UI")
                            .is_some_and(|v| v == "1");
                        let render_prims: &[egui::ClippedPrimitive] =
                            if hide_capture_ui { &[] } else { &prims };
                        r.render_frame(
                            &self.ctx,
                            &self.camera,
                            None,
                            Some(&vfx_alpha_mesh),
                            render_prims,
                            ppp,
                            raw_dt,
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
                                let _ = std::io::Write::flush(&mut std::io::stdout());
                                capture.last_sample_interval = Some(interval);
                            }
                        }
                        if finished {
                            event_loop.exit();
                        }
                    } else if let Err(error) = r.render_frame(
                        &self.ctx,
                        &self.camera,
                        None,
                        Some(&vfx_alpha_mesh),
                        &prims,
                        ppp,
                        raw_dt,
                    ) {
                        self.ctx
                            .logger
                            .warn("VulkanRuntime", format!("render_frame failed: {error:#}"));
                    }
                }
                let effective_cap = self
                    .config
                    .frame_pacing
                    .effective_fps_cap(self.window_focused);
                let sleep_ms = engine_core::perf_budget::pace_frame_limiter(now, effective_cap);
                self.ctx.profiler.set_frame_limiter_sleep_ms(sleep_ms);
                self.ctx.profiler.end_frame();
                if let Some(bench) = self.benchmark.as_mut() {
                    if city_has_collision {
                        bench.frames_seen += 1;
                    }
                    if city_has_collision && bench.frames_seen > bench.warmup_frames {
                        let started = *bench.started_at.get_or_insert_with(Instant::now);
                        if let Some(m) = self.ctx.profiler.latest() {
                            let tot = m.total_frame_ms as f32;
                            bench.total_ms.push(tot);
                            bench.cpu_active_ms.push(m.cpu_active_ms as f32);
                            bench.gpu_ms.push(m.gpu_frame_ms as f32);
                            bench.present_wait_ms.push(m.present_wait_ms as f32);
                            bench.fence_wait_ms.push(m.fence_wait_ms as f32);
                            bench.acquire_wait_ms.push(m.acquire_wait_ms as f32);
                            bench.upload_wait_ms.push(m.upload_wait_ms as f32);
                            bench.draw_calls_sum += u64::from(m.draw_calls);
                            bench.shadow_draw_calls_sum += u64::from(m.shadow_draw_calls);
                            bench.triangles_sum += u128::from(m.triangles);
                            bench.shadow_triangles_sum += u128::from(m.shadow_triangles);
                            bench.culled_sum += u64::from(m.culled_entities);
                            if tot > 33.33 {
                                bench.stutters_gt_33ms += 1;
                            }
                            if tot > 50.0 {
                                bench.stutters_gt_50ms += 1;
                            }
                            if let Some(vram) = self
                                .renderer
                                .as_ref()
                                .and_then(|r| r.device_local_usage_mib())
                            {
                                if vram > bench.peak_vram_mib {
                                    bench.peak_vram_mib = vram;
                                }
                            }
                        }
                        let elapsed_s = started.elapsed().as_secs_f64();
                        let tick_idx = (elapsed_s as u64) / 30;
                        let finished = elapsed_s >= bench.duration_secs as f64;
                        if finished || bench.last_tick_interval != Some(tick_idx) {
                            let pacing =
                                engine_core::perf_budget::analyze_frame_pacing(&bench.total_ms);
                            let n = bench.total_ms.len().max(1) as f64;
                            let vram_mib = self
                                .renderer
                                .as_ref()
                                .and_then(|r| r.device_local_usage_mib())
                                .unwrap_or(0.0);
                            let tiles_active = self
                                .city
                                .as_ref()
                                .map_or(0, |c| c.manager.active_tiles_loaded);
                            let active_npcs = self
                                .m50_session
                                .as_ref()
                                .map_or(self.zombies.len(), |s| s.skeletal_npcs.rigs.len());
                            let gpu_name = self
                                .renderer
                                .as_ref()
                                .map_or("unknown", |r| r.gpu_name.as_str());
                            let tag = if finished { "BENCH_SUMMARY" } else { "BENCH_TICK" };
                            println!(
                                "{tag} {}",
                                serde_json::json!({
                                    "scenario": bench.scenario,
                                    "quality": self.urban_policy.tier.label(),
                                    "gpu": gpu_name,
                                    "resolution": format!("{}x{}", self.config.window_width, self.config.window_height),
                                    "elapsed_s": (elapsed_s * 100.0).round() / 100.0,
                                    "frames": bench.total_ms.len(),
                                    "avg_fps": if pacing.avg_ms > 0.0 { (1000.0 / pacing.avg_ms as f64 * 100.0).round() / 100.0 } else { 0.0 },
                                    "avg_ms": (pacing.avg_ms as f64 * 100.0).round() / 100.0,
                                    "p50_ms": (pacing.p50_ms as f64 * 100.0).round() / 100.0,
                                    "p95_ms": (pacing.p95_ms as f64 * 100.0).round() / 100.0,
                                    "p99_ms": (pacing.p99_ms as f64 * 100.0).round() / 100.0,
                                    "one_percent_low_fps": (pacing.one_percent_low_fps as f64 * 100.0).round() / 100.0,
                                    "point_one_percent_low_fps": (pacing.point_one_percent_low_fps as f64 * 100.0).round() / 100.0,
                                    "avg_cpu_active_ms": (RuntimeBenchmark::avg(&bench.cpu_active_ms) * 100.0).round() / 100.0,
                                    "avg_gpu_ms": (RuntimeBenchmark::avg(&bench.gpu_ms) * 100.0).round() / 100.0,
                                    "avg_present_wait_ms": (RuntimeBenchmark::avg(&bench.present_wait_ms) * 100.0).round() / 100.0,
                                    "avg_fence_wait_ms": (RuntimeBenchmark::avg(&bench.fence_wait_ms) * 100.0).round() / 100.0,
                                    "avg_acquire_wait_ms": (RuntimeBenchmark::avg(&bench.acquire_wait_ms) * 100.0).round() / 100.0,
                                    "avg_upload_wait_ms": (RuntimeBenchmark::avg(&bench.upload_wait_ms) * 100.0).round() / 100.0,
                                    "readback_encode_ms": 0.0,
                                    "avg_draw_calls": (bench.draw_calls_sum as f64 / n).round() as u64,
                                    "avg_shadow_draw_calls": (bench.shadow_draw_calls_sum as f64 / n).round() as u64,
                                    "avg_triangles": (bench.triangles_sum as f64 / n).round() as u64,
                                    "avg_shadow_triangles": (bench.shadow_triangles_sum as f64 / n).round() as u64,
                                    "avg_culled_entities": (bench.culled_sum as f64 / n).round() as u64,
                                    "stutters_gt_33ms": bench.stutters_gt_33ms,
                                    "stutters_gt_50ms": bench.stutters_gt_50ms,
                                    "vram_device_local_mib": (vram_mib * 10.0).round() / 10.0,
                                    "peak_vram_mib": (bench.peak_vram_mib * 10.0).round() / 10.0,
                                    "visible_tiles": tiles_active,
                                    "active_npcs": active_npcs,
                                    "streaming_refreshes": bench.streaming_refreshes,
                                    "avg_streaming_install_ms": if bench.streaming_refreshes > 0 {
                                        (bench.streaming_install_ms_sum / bench.streaming_refreshes as f64 * 100.0).round() / 100.0
                                    } else { 0.0 },
                                    "max_streaming_install_ms": (bench.streaming_install_ms_max * 100.0).round() / 100.0,
                                })
                            );
                            let _ = std::io::Write::flush(&mut std::io::stdout());
                            bench.last_tick_interval = Some(tick_idx);
                        }
                        if finished {
                            event_loop.exit();
                        }
                    }
                }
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

// A GUI launcher can supply a read-only working directory. GLB import writes
// embedded textures, so check the cache before starting renderer threads.
fn prepare_runtime_cache() -> anyhow::Result<()> {
    let configured = std::env::var_os("RDE_DDC_DIR").filter(|p| !p.is_empty());
    let mut candidates = Vec::new();
    if let Some(dir) = configured {
        candidates.push(PathBuf::from(dir));
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA").filter(|p| !p.is_empty()) {
        candidates.push(PathBuf::from(local).join("RedDragonEngine/Runtime/DDC"));
    }
    candidates.push(std::env::temp_dir().join("RedDragonEngine/Runtime/DDC"));
    let dir = writable_cache(candidates)?;
    // SAFETY: called at process startup before any worker or event loop.
    unsafe { std::env::set_var("RDE_DDC_DIR", &dir) };
    Ok(())
}

fn writable_cache(candidates: Vec<PathBuf>) -> anyhow::Result<PathBuf> {
    for dir in candidates {
        let images = dir.join("gltf_images");
        let probe = images.join(format!(".probe-{}", std::process::id()));
        let check = std::fs::create_dir_all(&images)
            .and_then(|_| std::fs::File::create_new(&probe))
            .and_then(|file| {
                drop(file);
                std::fs::remove_file(&probe)
            });
        if let Err(err) = check {
            eprintln!("Cannot write animation texture cache {}: {err}", images.display());
            continue;
        }
        return Ok(dir);
    }
    anyhow::bail!("Cannot initialize a writable texture cache for animated characters")
}

#[test]
fn cache_skips_invalid_root_without_overwriting_it() {
    let root = std::env::temp_dir().join(format!("rde-ddc-test-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let invalid = root.join("file");
    let good = root.join("cache");
    std::fs::write(&invalid, b"preserve").unwrap();
    assert!(writable_cache(vec![invalid.clone()]).is_err());
    assert_eq!(writable_cache(vec![invalid.clone(), good.clone()]).unwrap(), good);
    assert_eq!(std::fs::read(&invalid).unwrap(), b"preserve");
    std::fs::remove_file(invalid).unwrap();
    std::fs::remove_dir(good.join("gltf_images")).unwrap();
    std::fs::remove_dir(good).unwrap();
    std::fs::remove_dir(root).unwrap();
}

fn main() -> anyhow::Result<()> {
    prepare_runtime_cache()?;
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
        // Mandato 59-bis WS002/WS003: Resolve packaged game.scene.json OR project Saved/main.scene.json
        // so Palermo never falls back accidentally to the empty physics demo box!
        let rel_candidates = [
            "game.scene.json",
            "Saved/main.scene.json",
            "Content/Maps/main.scene.json",
        ];
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                for rel in rel_candidates {
                    let candidate = dir.join(rel);
                    if candidate.is_file() {
                        return candidate;
                    }
                }
            }
        }
        for rel in rel_candidates {
            let candidate = PathBuf::from(rel);
            if candidate.is_file() {
                return candidate;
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
            app.reset_player_spawn_state(position, app.player_ctrl.yaw);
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
