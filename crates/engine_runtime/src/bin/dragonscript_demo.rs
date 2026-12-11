//! DragonScript & Blueprint 2.0 Interactive Playground (`dragonscript-demo.exe`).
//!
//! Real standalone Vulkan 1.3 + egui 3D interactive showcase powered directly by
//! `engine_scripting::BlueprintGraph` and `content/official/blueprints/` (100 real Blueprints,
//! 15 Interactive Laboratories & 7 Genre Mini-Games — zero hardcoded fake mechanics!):
//! - Multi-entity 3D Vulkan Laboratory Arena (sliding twin doors, orbiting energy sphere,
//!   status beacon, corner studio pylons & 3-point dynamic lighting driven live by Blueprint state)
//! - Interactive UE5-style Visual Node Graph Canvas (Bezier wires, colored headers, glowing
//!   execution path, per-node profiler heatmap badges & clickable red Breakpoints)
//! - Live Variable Editor, Sandbox Trust Tier switcher, Persistent Snapshot Save/Restore & Variant Export.

use engine_core::camera::Camera;
use engine_core::material::{Material, PhysicalSurfaceType};
use engine_core::mesh::MeshData;
use engine_core::perf_budget::{FramePacingConfig, PresentModePreference};
use engine_core::world::{Entity, EntityId, LightComponent, Transform};
use engine_core::EngineContext;
use engine_render::vulkan_renderer::VulkanRenderer;
use engine_scripting::dragonscript_lang::{DragonScriptProgram, ScriptDiagnostic};
use engine_scripting::sandbox::{ExecutionBudget, PersistentBlueprintSnapshot, ScriptTrustLevel};
use engine_scripting::{BlueprintGraph, BlueprintNodeKind, NodeId};
use glam::{Quat, Vec3};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, KeyEvent, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, NamedKey};
use winit::window::{Window, WindowId};

#[derive(Clone)]
struct LabDef {
    name: &'static str,
    bp_id: &'static str,
    trigger_event: &'static str,
    accent: [f32; 3],
}

const LABS: &[LabDef] = &[
    LabDef {
        name: "1. Entity & Component Lab",
        bp_id: "BP_SpawnPoint",
        trigger_event: "Interact",
        accent: [0.35, 0.78, 1.0],
    },
    LabDef {
        name: "2. Physics Lab",
        bp_id: "BP_KnockbackImpulse",
        trigger_event: "OnTrigger",
        accent: [1.0, 0.55, 0.25],
    },
    LabDef {
        name: "3. Interaction Lab",
        bp_id: "BP_AutoDoor",
        trigger_event: "OnInteract",
        accent: [0.30, 0.95, 0.58],
    },
    LabDef {
        name: "4. Combat Arena",
        bp_id: "BP_FourHitCombo",
        trigger_event: "ActivateAbility",
        accent: [1.0, 0.28, 0.32],
    },
    LabDef {
        name: "5. Ability Lab",
        bp_id: "BP_ChargedEnergyOrb",
        trigger_event: "ActivateAbility",
        accent: [0.65, 0.38, 1.0],
    },
    LabDef {
        name: "6. Animation Lab",
        bp_id: "BP_DashAbility",
        trigger_event: "ActivateAbility",
        accent: [0.25, 0.92, 0.85],
    },
    LabDef {
        name: "7. VFX & Audio Lab",
        bp_id: "BP_ElementalSlash",
        trigger_event: "PlayCue",
        accent: [1.0, 0.72, 0.20],
    },
    LabDef {
        name: "8. UI Lab",
        bp_id: "BP_PlayerHUD",
        trigger_event: "RefreshHUD",
        accent: [0.42, 0.65, 1.0],
    },
    LabDef {
        name: "9. Inventory & Equip Lab",
        bp_id: "BP_InventoryManager",
        trigger_event: "OnPickup",
        accent: [0.95, 0.80, 0.30],
    },
    LabDef {
        name: "10. Dialogue & Quest Lab",
        bp_id: "BP_ThreeObjectiveQuest",
        trigger_event: "AdvanceObjective",
        accent: [0.88, 0.45, 0.95],
    },
    LabDef {
        name: "11. Vehicle Lab",
        bp_id: "BP_DrivableVehicle",
        trigger_event: "Throttle",
        accent: [1.0, 0.42, 0.18],
    },
    LabDef {
        name: "12. AI Lab",
        bp_id: "BP_PatrolEnemy",
        trigger_event: "OnPerception",
        accent: [0.95, 0.32, 0.48],
    },
    LabDef {
        name: "13. World & Streaming Lab",
        bp_id: "BP_DayNightCycle",
        trigger_event: "Tick",
        accent: [0.55, 0.82, 1.0],
    },
    LabDef {
        name: "14. Save & Persistence Lab",
        bp_id: "BP_Checkpoint",
        trigger_event: "SaveCheckpoint",
        accent: [0.35, 0.95, 0.70],
    },
    LabDef {
        name: "15. Performance Lab",
        bp_id: "BP_MovingPlatform",
        trigger_event: "Tick",
        accent: [0.92, 0.92, 0.35],
    },
];

struct MiniGameDef {
    name: &'static str,
    bp_id: &'static str,
    trigger_event: &'static str,
    accent: [f32; 3],
}

const MINIGAMES: &[MiniGameDef] = &[
    MiniGameDef {
        name: "Arena Fighter",
        bp_id: "BP_MiniGame_ArenaFighter_Fighter",
        trigger_event: "ActivateAbility",
        accent: [1.0, 0.25, 0.25],
    },
    MiniGameDef {
        name: "Action RPG",
        bp_id: "BP_MiniGame_ActionRPG_Hero",
        trigger_event: "ActivateAbility",
        accent: [0.65, 0.35, 1.0],
    },
    MiniGameDef {
        name: "Survival Horror",
        bp_id: "BP_MiniGame_SurvivalHorror_LockedDoor",
        trigger_event: "TryUnlock",
        accent: [0.78, 0.18, 0.22],
    },
    MiniGameDef {
        name: "Racing",
        bp_id: "BP_MiniGame_Racing_Car",
        trigger_event: "Throttle",
        accent: [1.0, 0.55, 0.15],
    },
    MiniGameDef {
        name: "FPS",
        bp_id: "BP_MiniGame_FPS_Weapon",
        trigger_event: "ActivateAbility",
        accent: [0.25, 0.85, 0.95],
    },
    MiniGameDef {
        name: "Platformer",
        bp_id: "BP_MiniGame_Platformer_Controller",
        trigger_event: "OnPickup",
        accent: [0.35, 0.95, 0.45],
    },
    MiniGameDef {
        name: "Puzzle Game",
        bp_id: "BP_MiniGame_Puzzle_SwitchMatrix",
        trigger_event: "OnInteract",
        accent: [0.95, 0.82, 0.25],
    },
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum SidebarTab {
    Labs,
    MiniGames,
    Pack100,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum InspectorTab {
    VisualGraph,
    DragonScriptCode,
    ProfilerHotspots,
}

struct PackCatalogEntry {
    id: String,
    category: String,
    description: String,
    file: String,
    trigger_event: String,
}

struct PlaygroundApp {
    ctx: EngineContext,
    camera: Camera,
    window: Option<Arc<Window>>,
    renderer: Option<VulkanRenderer>,
    egui_ctx: egui::Context,
    egui_events: Vec<egui::Event>,
    app_start: Instant,
    last_frame: Instant,
    mouse_pos: egui::Pos2,
    orbiting: bool,
    cam_yaw: f32,
    cam_pitch: f32,
    cam_dist: f32,
    gpu_name: String,

    pack_dir: PathBuf,
    catalog: Vec<PackCatalogEntry>,
    loaded_bps: BTreeMap<String, BlueprintGraph>,
    active_bp_id: String,
    active_trigger_event: String,
    active_title: String,
    active_accent: [f32; 3],
    sidebar_tab: SidebarTab,
    inspector_tab: InspectorTab,
    script_source: String,
    script_diagnostic: Option<ScriptDiagnostic>,
    search_filter: String,
    auto_tick: bool,
    saved_snapshot: Option<PersistentBlueprintSnapshot>,
    event_log: Vec<String>,
    status_banner: String,
    graph_pan: egui::Vec2,
    graph_zoom: f32,
    action_pulse: f32,

    // Multi-entity 3D laboratory rig driven live by Blueprint state
    door_left: Option<EntityId>,
    door_right: Option<EntityId>,
    energy_orb: Option<EntityId>,
    orbit_sat_a: Option<EntityId>,
    orbit_sat_b: Option<EntityId>,
    moving_platform: Option<EntityId>,
    accent_light: Option<EntityId>,
    rim_light: Option<EntityId>,
    door_open_anim: f32,

    capture_dir: Option<PathBuf>,
}

fn node_accent_color(kind: &BlueprintNodeKind) -> egui::Color32 {
    match kind {
        BlueprintNodeKind::EventBeginPlay
        | BlueprintNodeKind::EventTick
        | BlueprintNodeKind::EventCustom { .. }
        | BlueprintNodeKind::EventTimer { .. }
        | BlueprintNodeKind::EventOnOverlap { .. }
        | BlueprintNodeKind::EventInputKey { .. }
        | BlueprintNodeKind::EventEnhancedInput { .. } => egui::Color32::from_rgb(165, 36, 42),
        BlueprintNodeKind::Branch
        | BlueprintNodeKind::Sequence { .. }
        | BlueprintNodeKind::FlipFlop
        | BlueprintNodeKind::DoOnce
        | BlueprintNodeKind::ForLoop { .. }
        | BlueprintNodeKind::Delay { .. } => egui::Color32::from_rgb(104, 112, 128),
        BlueprintNodeKind::GetVariable { .. }
        | BlueprintNodeKind::SetVariable { .. }
        | BlueprintNodeKind::IncrementVar { .. }
        | BlueprintNodeKind::ConstBool(_)
        | BlueprintNodeKind::ConstFloat(_)
        | BlueprintNodeKind::ConstInt(_)
        | BlueprintNodeKind::ConstString(_) => egui::Color32::from_rgb(36, 138, 112),
        BlueprintNodeKind::MathAdd
        | BlueprintNodeKind::MathSub
        | BlueprintNodeKind::MathMul
        | BlueprintNodeKind::MathSin
        | BlueprintNodeKind::MathCos => egui::Color32::from_rgb(46, 146, 62),
        _ => egui::Color32::from_rgb(42, 102, 178),
    }
}

fn resolve_official_pack_dir() -> PathBuf {
    let rel = Path::new("content").join("official").join("blueprints");
    if rel.join("manifest.json").is_file() {
        return rel;
    }
    if let Ok(cwd) = std::env::current_dir() {
        for anc in cwd.ancestors() {
            let cand = anc.join(&rel);
            if cand.join("manifest.json").is_file() {
                return cand;
            }
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for anc in dir.ancestors() {
                let cand = anc.join(&rel);
                if cand.join("manifest.json").is_file() {
                    return cand;
                }
            }
        }
    }
    let fallback = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join(&rel);
    if fallback.join("manifest.json").is_file() {
        return fallback;
    }
    rel
}

impl PlaygroundApp {
    fn new(capture_dir: Option<PathBuf>) -> Self {
        let pack_dir = resolve_official_pack_dir();
        let mut app = Self {
            ctx: EngineContext::new(),
            camera: Camera::default(),
            window: None,
            renderer: None,
            egui_ctx: egui::Context::default(),
            egui_events: Vec::new(),
            app_start: Instant::now(),
            last_frame: Instant::now(),
            mouse_pos: egui::pos2(0.0, 0.0),
            orbiting: false,
            cam_yaw: 0.52,
            cam_pitch: 0.34,
            cam_dist: 8.6,
            gpu_name: "Vulkan 1.3".into(),
            pack_dir,
            catalog: Vec::new(),
            loaded_bps: BTreeMap::new(),
            active_bp_id: "BP_AutoDoor".into(),
            active_trigger_event: "OnInteract".into(),
            active_title: "3. Interaction Lab".into(),
            active_accent: [0.30, 0.95, 0.58],
            sidebar_tab: SidebarTab::Labs,
            inspector_tab: InspectorTab::VisualGraph,
            script_source: String::new(),
            script_diagnostic: None,
            search_filter: String::new(),
            auto_tick: true,
            saved_snapshot: None,
            event_log: Vec::new(),
            status_banner: "DragonScript & Blueprint 2.0 Playground — [Space/E] Attiva Evento · [R] Reset · [F5/F10] Debug · RMB ruota camera · Clicca un nodo per Breakpoint 🔴.".into(),
            graph_pan: egui::vec2(0.0, 0.0),
            graph_zoom: 1.0,
            action_pulse: 0.0,
            door_left: None,
            door_right: None,
            energy_orb: None,
            orbit_sat_a: None,
            orbit_sat_b: None,
            moving_platform: None,
            accent_light: None,
            rim_light: None,
            door_open_anim: 0.0,
            capture_dir,
        };
        app.load_blueprint_pack();
        app.select_lab(2);
        app
    }

    fn load_blueprint_pack(&mut self) {
        let manifest_path = self.pack_dir.join("manifest.json");
        let Ok(raw) = std::fs::read_to_string(&manifest_path) else {
            self.status_banner = format!("Manifest non trovato: {}", manifest_path.display());
            return;
        };
        let Ok(val) = serde_json::from_str::<Value>(&raw) else {
            return;
        };
        let Some(entries) = val.get("entries").and_then(|e| e.as_array()) else {
            return;
        };
        for item in entries {
            let id = item
                .get("id")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string();
            let category = item
                .get("category")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string();
            let description = item
                .get("description")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string();
            let file = item
                .get("file")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string();
            let trigger_event = item
                .get("trigger_event")
                .and_then(|v| v.as_str())
                .unwrap_or("BeginPlay")
                .to_string();
            if let Ok(bp_txt) = std::fs::read_to_string(self.pack_dir.join(&file)) {
                if let Ok(mut bp) = serde_json::from_str::<BlueprintGraph>(&bp_txt) {
                    bp.profiler.enabled = true;
                    bp.compile();
                    self.loaded_bps.insert(id.clone(), bp);
                }
            }
            self.catalog.push(PackCatalogEntry {
                id,
                category,
                description,
                file,
                trigger_event,
            });
        }
        self.push_log(format!(
            "Caricati {} Blueprint ufficiali dal Pack DragonScript.",
            self.loaded_bps.len()
        ));
    }

    fn push_log(&mut self, msg: impl Into<String>) {
        if self.event_log.len() >= 20 {
            self.event_log.remove(0);
        }
        self.event_log.push(msg.into());
    }

    fn sync_script_from_active_bp(&mut self) {
        if let Some(bp) = self.loaded_bps.get(&self.active_bp_id) {
            self.script_source = bp.export_to_dragonscript();
            self.script_diagnostic = None;
        }
    }

    fn select_lab(&mut self, idx: usize) {
        if let Some(lab) = LABS.get(idx) {
            self.active_bp_id = lab.bp_id.to_string();
            self.active_trigger_event = lab.trigger_event.to_string();
            self.active_title = lab.name.to_string();
            self.active_accent = lab.accent;
            self.graph_pan = egui::vec2(0.0, 0.0);
            self.trigger_active_event("BeginPlay");
            self.sync_script_from_active_bp();
        }
    }

    fn select_minigame(&mut self, idx: usize) {
        if let Some(mg) = MINIGAMES.get(idx) {
            self.active_bp_id = mg.bp_id.to_string();
            self.active_trigger_event = mg.trigger_event.to_string();
            self.active_title = format!("Mini-Game: {}", mg.name);
            self.active_accent = mg.accent;
            self.graph_pan = egui::vec2(0.0, 0.0);
            self.trigger_active_event("BeginPlay");
            self.sync_script_from_active_bp();
        }
    }

    fn trigger_active_event(&mut self, ev: &str) {
        let bp_id = self.active_bp_id.clone();
        if let Some(bp) = self.loaded_bps.get_mut(&bp_id) {
            bp.execute_event(ev, 0.016, &self.ctx);
            self.action_pulse = 1.0;
            let steps = bp.profiler.total_exec_steps;
            let viols = bp.profiler.violations.len();
            self.push_log(format!(
                "[{}] '{}' -> steps={} violations={}",
                bp_id, ev, steps, viols
            ));
        }
    }

    fn build_3d_arena(&mut self) {
        self.ctx
            .register_mesh_shared("ds_floor", MeshData::plane(24.0, 24.0, 8), true);
        self.ctx
            .register_mesh_shared("ds_cube", MeshData::cube(1.0), true);
        self.ctx
            .register_mesh_shared("ds_sphere", MeshData::sphere(0.55, 24, 16), true);

        {
            let mut mats = self.ctx.materials.write();
            let mut floor_mat = Material::preset("ds_floor_mat", PhysicalSurfaceType::Rock);
            floor_mat.base_color = [0.09, 0.11, 0.15, 1.0];
            floor_mat.roughness = 0.58;
            mats.insert(floor_mat);

            let mut frame_mat = Material::preset("ds_frame_mat", PhysicalSurfaceType::Metal);
            frame_mat.base_color = [0.18, 0.21, 0.27, 1.0];
            frame_mat.metallic = 0.72;
            frame_mat.roughness = 0.28;
            mats.insert(frame_mat);

            let mut door_mat = Material::preset("ds_door_mat", PhysicalSurfaceType::Metal);
            door_mat.base_color = [0.22, 0.52, 0.74, 1.0];
            door_mat.metallic = 0.55;
            door_mat.roughness = 0.24;
            mats.insert(door_mat);

            let mut orb_mat = Material::preset("ds_orb_mat", PhysicalSurfaceType::Glass);
            orb_mat.base_color = [0.35, 0.88, 1.0, 1.0];
            orb_mat.emissive = [0.35, 0.88, 1.0];
            orb_mat.roughness = 0.12;
            mats.insert(orb_mat);

            let mut accent_mat = Material::preset("ds_accent_mat", PhysicalSurfaceType::Metal);
            accent_mat.base_color = [0.95, 0.62, 0.20, 1.0];
            accent_mat.emissive = [0.75, 0.42, 0.10];
            accent_mat.roughness = 0.22;
            mats.insert(accent_mat);
        }

        let mut w = self.ctx.world.write();
        // Floor & stepped studio plinth
        w.spawn(
            Entity::new("Arena_Floor")
                .with_mesh("ds_floor", "ds_floor_mat")
                .with_transform(Transform::from_xyz(0.0, 0.0, 0.0)),
        );
        w.spawn(
            Entity::new("Arena_Plinth")
                .with_mesh("ds_cube", "ds_frame_mat")
                .with_transform(Transform {
                    position: Vec3::new(0.0, 0.15, 0.0),
                    rotation: Quat::IDENTITY,
                    scale: Vec3::new(6.8, 0.3, 5.2),
                }),
        );

        // Architectural Portal / Doorway Frame (2 jambs + lintel)
        for (name, pos, scale) in [
            (
                "Portal_LeftJamb",
                Vec3::new(-1.85, 1.65, -0.8),
                Vec3::new(0.32, 3.0, 0.42),
            ),
            (
                "Portal_RightJamb",
                Vec3::new(1.85, 1.65, -0.8),
                Vec3::new(0.32, 3.0, 0.42),
            ),
            (
                "Portal_Lintel",
                Vec3::new(0.0, 3.22, -0.8),
                Vec3::new(4.1, 0.32, 0.52),
            ),
            (
                "Pylon_FL",
                Vec3::new(-3.2, 1.1, 2.2),
                Vec3::new(0.28, 2.2, 0.28),
            ),
            (
                "Pylon_FR",
                Vec3::new(3.2, 1.1, 2.2),
                Vec3::new(0.28, 2.2, 0.28),
            ),
            (
                "Pylon_BL",
                Vec3::new(-3.2, 1.1, -2.2),
                Vec3::new(0.28, 2.2, 0.28),
            ),
            (
                "Pylon_BR",
                Vec3::new(3.2, 1.1, -2.2),
                Vec3::new(0.28, 2.2, 0.28),
            ),
        ] {
            w.spawn(
                Entity::new(name)
                    .with_mesh("ds_cube", "ds_frame_mat")
                    .with_transform(Transform {
                        position: pos,
                        rotation: Quat::IDENTITY,
                        scale,
                    }),
            );
        }

        // Twin Sliding Doors driven by Blueprint IsOpen / Unlocked / Activated!
        self.door_left = Some(
            w.spawn(
                Entity::new("BP_DoorLeaf_Left")
                    .with_mesh("ds_cube", "ds_door_mat")
                    .with_transform(Transform {
                        position: Vec3::new(-0.82, 1.62, -0.8),
                        rotation: Quat::IDENTITY,
                        scale: Vec3::new(1.60, 2.84, 0.16),
                    }),
            ),
        );
        self.door_right = Some(
            w.spawn(
                Entity::new("BP_DoorLeaf_Right")
                    .with_mesh("ds_cube", "ds_door_mat")
                    .with_transform(Transform {
                        position: Vec3::new(0.82, 1.62, -0.8),
                        rotation: Quat::IDENTITY,
                        scale: Vec3::new(1.60, 2.84, 0.16),
                    }),
            ),
        );

        // Central Floating Energy Core + 2 Orbiting Satellites + Moving Platform!
        self.energy_orb = Some(
            w.spawn(
                Entity::new("BP_EnergyCore")
                    .with_mesh("ds_sphere", "ds_orb_mat")
                    .with_transform(Transform::from_xyz(0.0, 1.65, 0.9)),
            ),
        );
        self.orbit_sat_a = Some(
            w.spawn(
                Entity::new("BP_Satellite_A")
                    .with_mesh("ds_cube", "ds_accent_mat")
                    .with_transform(Transform {
                        position: Vec3::new(1.2, 1.65, 0.9),
                        rotation: Quat::IDENTITY,
                        scale: Vec3::splat(0.26),
                    }),
            ),
        );
        self.orbit_sat_b = Some(
            w.spawn(
                Entity::new("BP_Satellite_B")
                    .with_mesh("ds_cube", "ds_accent_mat")
                    .with_transform(Transform {
                        position: Vec3::new(-1.2, 1.65, 0.9),
                        rotation: Quat::IDENTITY,
                        scale: Vec3::splat(0.26),
                    }),
            ),
        );
        self.moving_platform = Some(
            w.spawn(
                Entity::new("BP_MovingPlatform")
                    .with_mesh("ds_cube", "ds_door_mat")
                    .with_transform(Transform {
                        position: Vec3::new(0.0, 0.45, 0.9),
                        rotation: Quat::IDENTITY,
                        scale: Vec3::new(2.0, 0.18, 1.5),
                    }),
            ),
        );

        // 3-Point Studio Lighting (Key Directional + Dynamic Accent Point + Cool Rim Point)
        let mut sun = LightComponent::directional();
        sun.intensity = 2.4;
        sun.color = [0.95, 0.96, 1.0];
        let mut sun_ent = Entity::new("Sun_Key");
        sun_ent.light = Some(sun);
        sun_ent.transform.rotation = Quat::from_euler(glam::EulerRot::YXZ, 0.65, -0.82, 0.0);
        w.spawn(sun_ent);

        let mut pt_ent = Entity::new("Lab_AccentLight");
        pt_ent.light = Some(LightComponent::point(self.active_accent, 9.5, 16.0));
        pt_ent.transform.position = Vec3::new(0.0, 3.2, 2.4);
        self.accent_light = Some(w.spawn(pt_ent));

        let mut rim_ent = Entity::new("Lab_RimLight");
        rim_ent.light = Some(LightComponent::point([0.25, 0.55, 1.0], 7.0, 14.0));
        rim_ent.transform.position = Vec3::new(-2.8, 2.8, -2.5);
        self.rim_light = Some(w.spawn(rim_ent));
    }

    fn sync_scene_from_blueprint(&mut self, dt: f32) {
        if self.auto_tick {
            if let Some(bp) = self.loaded_bps.get_mut(&self.active_bp_id) {
                if bp.debugger.paused_at.is_none() {
                    bp.execute_event("Tick", dt, &self.ctx);
                }
            }
        }
        let t = self.app_start.elapsed().as_secs_f32();
        let (want_open, osc_y, energy_scale, spin_speed) =
            if let Some(bp) = self.loaded_bps.get(&self.active_bp_id) {
                let open = bp
                    .variables
                    .get("IsOpen")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false)
                    || bp
                        .variables
                        .get("Unlocked")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false)
                    || bp
                        .variables
                        .get("Activated")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false)
                    || bp
                        .variables
                        .get("PickedUp")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false);
                let osc = bp
                    .variables
                    .get("CurrentOffset")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0) as f32
                    * 0.22;
                let activity = bp.profiler.total_exec_steps.min(60) as f32;
                (
                    open,
                    osc.clamp(-0.3, 1.1),
                    1.0 + (activity * 0.012).min(0.45),
                    1.2 + activity * 0.08,
                )
            } else {
                (false, 0.0, 1.0, 1.0)
            };
        let target_open = if want_open { 1.0_f32 } else { 0.0_f32 };
        self.door_open_anim += (target_open - self.door_open_anim) * (dt * 6.5).clamp(0.0, 1.0);
        self.action_pulse = (self.action_pulse - dt * 2.2).max(0.0);
        let pulse = self.action_pulse;
        let is_vehicle =
            self.active_bp_id.contains("Vehicle") || self.active_bp_id.contains("Racing");
        let is_combat = self.active_bp_id.contains("Combo")
            || self.active_bp_id.contains("ArenaFighter")
            || self.active_bp_id.contains("ActionRPG")
            || self.active_bp_id.contains("FPS")
            || self.active_bp_id.contains("Ability")
            || self.active_bp_id.contains("Slash")
            || self.active_bp_id.contains("Orb");

        {
            let mut mats = self.ctx.materials.write();
            if let Some(m) = mats.get_mut("ds_orb_mat") {
                let boost = 1.0 + pulse * 0.8;
                m.base_color = [
                    (self.active_accent[0] * boost).min(1.0),
                    (self.active_accent[1] * boost).min(1.0),
                    (self.active_accent[2] * boost).min(1.0),
                    1.0,
                ];
                m.emissive = [
                    self.active_accent[0] * (1.0 + pulse * 1.4),
                    self.active_accent[1] * (1.0 + pulse * 1.4),
                    self.active_accent[2] * (1.0 + pulse * 1.4),
                ];
            }
        }

        let mut w = self.ctx.world.write();
        let slide = 0.82
            + self.door_open_anim * 1.18
            + if !is_vehicle && !is_combat {
                pulse * 0.12
            } else {
                0.0
            };
        if let Some(id) = self.door_left {
            if let Some(e) = w.get_mut(id) {
                e.transform.position.x = -slide;
            }
        }
        if let Some(id) = self.door_right {
            if let Some(e) = w.get_mut(id) {
                e.transform.position.x = slide;
            }
        }
        let bob = (t * 2.1).sin() * 0.14;
        if let Some(id) = self.energy_orb {
            if let Some(e) = w.get_mut(id) {
                let combat_surge = if is_combat {
                    pulse * 0.45
                } else {
                    pulse * 0.18
                };
                e.transform.position = Vec3::new(
                    if is_vehicle {
                        (t * 2.4).sin() * 0.45
                    } else {
                        0.0
                    },
                    1.65 + bob + osc_y * 0.5 + pulse * 0.22,
                    0.9 + if is_combat { pulse * 0.55 } else { 0.0 },
                );
                e.transform.scale = Vec3::splat(energy_scale + combat_surge);
                e.transform.rotation = Quat::from_rotation_y(t * (spin_speed + pulse * 4.0));
            }
        }
        let angle = t * (spin_speed + pulse * 2.5);
        let orbit_r = 1.35
            + self.door_open_anim * 0.35
            + if is_combat {
                pulse * 0.85
            } else {
                pulse * 0.25
            };
        if let Some(id) = self.orbit_sat_a {
            if let Some(e) = w.get_mut(id) {
                e.transform.position = Vec3::new(
                    angle.cos() * orbit_r,
                    1.65 + bob * 1.4,
                    0.9 + angle.sin() * orbit_r,
                );
                e.transform.rotation =
                    Quat::from_euler(glam::EulerRot::YXZ, angle * 1.5, angle, 0.0);
            }
        }
        if let Some(id) = self.orbit_sat_b {
            if let Some(e) = w.get_mut(id) {
                e.transform.position = Vec3::new(
                    -angle.cos() * orbit_r,
                    1.65 - bob * 1.4,
                    0.9 - angle.sin() * orbit_r,
                );
                e.transform.rotation =
                    Quat::from_euler(glam::EulerRot::YXZ, -angle * 1.5, -angle, 0.0);
            }
        }
        if let Some(id) = self.moving_platform {
            if let Some(e) = w.get_mut(id) {
                e.transform.position.y = 0.45 + osc_y.max(0.0) + pulse * 0.16;
                e.transform.position.z = 0.9
                    + if is_vehicle {
                        (t * 2.8).sin() * 0.55 + pulse * 0.45
                    } else {
                        0.0
                    };
                e.transform.rotation = if is_vehicle {
                    Quat::from_rotation_z((t * 2.4).cos() * 0.08)
                } else {
                    Quat::IDENTITY
                };
            }
        }
        if let Some(lid) = self.accent_light {
            if let Some(e) = w.get_mut(lid) {
                if let Some(ref mut lc) = e.light {
                    lc.color = self.active_accent;
                    lc.intensity =
                        8.0 + self.door_open_anim * 5.0 + pulse * 9.0 + (t * 3.0).sin().abs() * 2.0;
                }
            }
        }

        let r = self.cam_dist.clamp(4.0, 18.0);
        let cp = self.cam_pitch.clamp(0.14, 1.18);
        self.camera.position = Vec3::new(
            r * cp.cos() * self.cam_yaw.sin(),
            1.4 + r * cp.sin(),
            r * cp.cos() * self.cam_yaw.cos(),
        );
        self.camera.target = Vec3::new(0.0, 1.45, 0.1);
        self.camera.fov_degrees = 46.0;
    }

    fn draw_visual_graph_canvas(
        ui: &mut egui::Ui,
        bp: &mut BlueprintGraph,
        pan: &mut egui::Vec2,
        graph_zoom: &mut f32,
        time_secs: f32,
    ) {
        let avail = egui::vec2(ui.available_width().max(260.0), 270.0);
        let (rect, resp) = ui.allocate_exact_size(avail, egui::Sense::click_and_drag());
        if resp.dragged() {
            *pan += resp.drag_delta();
        }
        let p = ui.painter_at(rect);

        // UE5 Dark Graph Grid background
        p.rect_filled(
            rect,
            egui::Rounding::same(4.0),
            egui::Color32::from_rgb(18, 20, 25),
        );
        let step = 22.0_f32;
        let ox = pan.x.rem_euclid(step);
        let oy = pan.y.rem_euclid(step);
        let grid_col = egui::Color32::from_rgb(28, 31, 38);
        let mut gx = rect.left() + ox;
        while gx < rect.right() {
            p.line_segment(
                [egui::pos2(gx, rect.top()), egui::pos2(gx, rect.bottom())],
                egui::Stroke::new(1.0_f32, grid_col),
            );
            gx += step;
        }
        let mut gy = rect.top() + oy;
        while gy < rect.bottom() {
            p.line_segment(
                [egui::pos2(rect.left(), gy), egui::pos2(rect.right(), gy)],
                egui::Stroke::new(1.0_f32, grid_col),
            );
            gy += step;
        }

        // Compute auto-fit transform so every graph fits cleanly inside the canvas
        let mut min_x = f32::INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        for n in bp.nodes.values() {
            min_x = min_x.min(n.position[0]);
            min_y = min_y.min(n.position[1]);
            max_x = max_x.max(n.position[0] + 185.0);
            max_y = max_y.max(n.position[1] + 72.0);
        }
        if !min_x.is_finite() {
            return;
        }
        let span_x = (max_x - min_x).max(260.0);
        let span_y = (max_y - min_y).max(180.0);
        let base_scale = ((rect.width() - 28.0) / span_x)
            .min((rect.height() - 28.0) / span_y)
            .clamp(0.32, 0.72);
        let scale = (base_scale * *graph_zoom).clamp(0.24, 1.35);
        let to_screen = |wx: f32, wy: f32| -> egui::Pos2 {
            egui::pos2(
                rect.left() + 14.0 + (wx - min_x) * scale + pan.x,
                rect.top() + 14.0 + (wy - min_y) * scale + pan.y,
            )
        };

        let mut node_rects: HashMap<NodeId, egui::Rect> = HashMap::new();
        for (&nid, n) in &bp.nodes {
            let tl = to_screen(n.position[0], n.position[1]);
            let nr = egui::Rect::from_min_size(tl, egui::vec2(172.0 * scale, 54.0 * scale));
            node_rects.insert(nid, nr);
        }

        // Draw UE5 Comment Boxes behind nodes & wires!
        for c in &bp.comments {
            let ctl = to_screen(c.position[0], c.position[1]);
            let crect =
                egui::Rect::from_min_size(ctl, egui::vec2(c.size[0] * scale, c.size[1] * scale));
            let base =
                egui::Color32::from_rgba_unmultiplied(c.color[0], c.color[1], c.color[2], 32);
            let hdr_col =
                egui::Color32::from_rgba_unmultiplied(c.color[0], c.color[1], c.color[2], 125);
            p.rect_filled(crect, egui::Rounding::same(5.0 * scale), base);
            let chdr =
                egui::Rect::from_min_size(crect.min, egui::vec2(crect.width(), 16.0 * scale));
            p.rect_filled(
                chdr,
                egui::Rounding {
                    nw: 5.0 * scale,
                    ne: 5.0 * scale,
                    sw: 0.0,
                    se: 0.0,
                },
                hdr_col,
            );
            p.rect_stroke(
                crect,
                egui::Rounding::same(5.0 * scale),
                egui::Stroke::new(1.0_f32, hdr_col),
            );
            p.text(
                chdr.left_center() + egui::vec2(6.0 * scale, 0.0),
                egui::Align2::LEFT_CENTER,
                &c.title,
                egui::FontId::proportional((9.5 * scale).clamp(7.5, 11.5)),
                egui::Color32::from_rgb(235, 240, 248),
            );
        }

        // Draw Cubic Bezier wires first (with animated UE5 execution pulse dots on active exec wires!)
        for (li, link) in bp.links.iter().enumerate() {
            if let (Some(a), Some(b)) = (
                node_rects.get(&link.from_node),
                node_rects.get(&link.to_node),
            ) {
                let is_exec = link.from_pin.contains("exec")
                    || link.from_pin == "a"
                    || link.from_pin == "b"
                    || link.from_pin == "true"
                    || link.from_pin == "false";
                let active = bp.last_executed.contains(&link.from_node)
                    && bp.last_executed.contains(&link.to_node);
                let p0 = egui::pos2(a.right(), a.center().y);
                let p3 = egui::pos2(b.left(), b.center().y);
                let dx = ((p3.x - p0.x).abs() * 0.5).max(24.0 * scale);
                let p1 = egui::pos2(p0.x + dx, p0.y);
                let p2 = egui::pos2(p3.x - dx, p3.y);
                let col = if active && is_exec {
                    egui::Color32::from_rgb(255, 178, 48)
                } else if is_exec {
                    egui::Color32::from_rgb(225, 228, 235)
                } else {
                    egui::Color32::from_rgb(80, 205, 165)
                };
                let width = if active { 2.6_f32 } else { 1.5_f32 };
                p.add(egui::epaint::CubicBezierShape::from_points_stroke(
                    [p0, p1, p2, p3],
                    false,
                    egui::Color32::TRANSPARENT,
                    egui::Stroke::new(width, col),
                ));
                if active && is_exec {
                    let phase = (time_secs * 1.45 + li as f32 * 0.19).fract();
                    let u = 1.0 - phase;
                    let dot = egui::pos2(
                        u * u * u * p0.x
                            + 3.0 * u * u * phase * p1.x
                            + 3.0 * u * phase * phase * p2.x
                            + phase * phase * phase * p3.x,
                        u * u * u * p0.y
                            + 3.0 * u * u * phase * p1.y
                            + 3.0 * u * phase * phase * p2.y
                            + phase * phase * phase * p3.y,
                    );
                    p.circle_filled(dot, 3.5, egui::Color32::from_rgb(255, 232, 110));
                }
            }
        }

        // Draw visual UE5 nodes + clickable Breakpoints + Heatmap glow
        let click_pos = if resp.clicked() {
            resp.interact_pointer_pos()
        } else {
            None
        };
        let mut toggle_bp_id: Option<NodeId> = None;

        for (&nid, n) in &bp.nodes {
            let nr = node_rects[&nid];
            let active = bp.last_executed.contains(&nid);
            let has_bp = bp.debugger.breakpoints.contains(&nid);
            let paused = bp.debugger.paused_at == Some(nid);
            let heat = bp.profiler.heatmap_intensity(nid);
            let calls = bp.profiler.per_node.get(&nid).map(|s| s.calls).unwrap_or(0);

            // Body + colored header
            p.rect_filled(
                nr,
                egui::Rounding::same(5.0 * scale),
                egui::Color32::from_rgb(26, 29, 36),
            );
            let hdr = egui::Rect::from_min_size(nr.min, egui::vec2(nr.width(), 19.0 * scale));
            p.rect_filled(
                hdr,
                egui::Rounding {
                    nw: 5.0 * scale,
                    ne: 5.0 * scale,
                    sw: 0.0,
                    se: 0.0,
                },
                node_accent_color(&n.kind),
            );
            let border = if paused {
                egui::Color32::from_rgb(255, 228, 64)
            } else if active {
                egui::Color32::from_rgb(88, 238, 138)
            } else if heat > 0.35 {
                egui::Color32::from_rgb(255, 140, 52)
            } else {
                egui::Color32::from_rgb(64, 70, 84)
            };
            p.rect_stroke(
                nr,
                egui::Rounding::same(5.0 * scale),
                egui::Stroke::new(if active || paused { 2.0_f32 } else { 1.0_f32 }, border),
            );

            // Title & call count
            p.text(
                hdr.left_center() + egui::vec2(6.0 * scale, 0.0),
                egui::Align2::LEFT_CENTER,
                &n.title,
                egui::FontId::proportional((11.0 * scale).clamp(8.0, 12.5)),
                egui::Color32::WHITE,
            );
            if calls > 0 {
                p.text(
                    egui::pos2(nr.center().x, nr.bottom() - 10.0 * scale),
                    egui::Align2::CENTER_CENTER,
                    format!("{}x", calls),
                    egui::FontId::proportional((9.5 * scale).clamp(7.5, 11.0)),
                    egui::Color32::from_rgb(255, 185, 78),
                );
            }

            // Pin circles on left/right edges
            p.circle_filled(
                egui::pos2(nr.left() + 4.0 * scale, nr.center().y + 6.0 * scale),
                2.8 * scale,
                egui::Color32::from_rgb(220, 224, 232),
            );
            p.circle_filled(
                egui::pos2(nr.right() - 4.0 * scale, nr.center().y + 6.0 * scale),
                2.8 * scale,
                egui::Color32::from_rgb(220, 224, 232),
            );

            // Clickable Breakpoint dot in top-left corner of node
            let bp_dot = egui::pos2(nr.left() + 2.0, nr.top() + 2.0);
            if has_bp || paused {
                p.circle_filled(bp_dot, 5.5, egui::Color32::from_rgb(225, 44, 44));
                p.circle_stroke(
                    bp_dot,
                    5.5,
                    egui::Stroke::new(1.2_f32, egui::Color32::WHITE),
                );
            }
            if let Some(cp) = click_pos {
                if nr.contains(cp) {
                    toggle_bp_id = Some(nid);
                }
            }
        }
        if let Some(nid) = toggle_bp_id {
            bp.debugger.toggle_breakpoint(nid);
        }
        p.rect_stroke(
            rect,
            egui::Rounding::same(4.0),
            egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(48, 54, 66)),
        );
    }

    fn build_ui(&mut self, w: f32, h: f32, ppp: f32) -> egui::FullOutput {
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                egui::vec2(w / ppp, h / ppp),
            )),
            time: Some(self.app_start.elapsed().as_secs_f64()),
            events: std::mem::take(&mut self.egui_events),
            ..Default::default()
        };
        let mut pending_lab: Option<usize> = None;
        let mut pending_mg: Option<usize> = None;
        let mut pending_pack: Option<(String, String)> = None;
        let mut pending_event: Option<String> = None;
        let mut do_save_snap = false;
        let mut do_restore_snap = false;
        let mut do_save_variant = false;
        let mut do_reset_bp = false;
        let mut do_run_script = false;
        let mut do_sync_script = false;
        let mut do_import_script = false;

        let out = self.egui_ctx.run(raw, |ctx| {
            egui::TopBottomPanel::top("ds_top").show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.strong("🐉 DragonScript & Blueprint 2.0 Playground");
                    ui.separator();
                    ui.colored_label(
                        egui::Color32::from_rgb(110, 225, 255),
                        format!("{} ({})", self.active_title, self.active_bp_id),
                    );
                    ui.separator();
                    ui.label(format!(
                        "Pack: {} Blueprint · GPU: {}",
                        self.loaded_bps.len(),
                        self.gpu_name
                    ));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.checkbox(&mut self.auto_tick, "Auto Tick");
                    });
                });
            });

            egui::SidePanel::left("ds_left")
                .default_width(235.0)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut self.sidebar_tab, SidebarTab::Labs, "15 Labs");
                        ui.selectable_value(
                            &mut self.sidebar_tab,
                            SidebarTab::MiniGames,
                            "7 Mini-Games",
                        );
                        ui.selectable_value(&mut self.sidebar_tab, SidebarTab::Pack100, "100 Pack");
                    });
                    ui.separator();
                    egui::ScrollArea::vertical().show(ui, |ui| match self.sidebar_tab {
                        SidebarTab::Labs => {
                            for (idx, lab) in LABS.iter().enumerate() {
                                if ui
                                    .selectable_label(self.active_bp_id == lab.bp_id, lab.name)
                                    .clicked()
                                {
                                    pending_lab = Some(idx);
                                }
                            }
                        }
                        SidebarTab::MiniGames => {
                            for (idx, mg) in MINIGAMES.iter().enumerate() {
                                if ui
                                    .selectable_label(
                                        self.active_bp_id == mg.bp_id,
                                        format!("🎮 {}", mg.name),
                                    )
                                    .clicked()
                                {
                                    pending_mg = Some(idx);
                                }
                            }
                        }
                        SidebarTab::Pack100 => {
                            ui.add(
                                egui::TextEdit::singleline(&mut self.search_filter)
                                    .hint_text("Cerca nei 100 Blueprint..."),
                            );
                            let q = self.search_filter.to_lowercase();
                            for entry in &self.catalog {
                                if !q.is_empty()
                                    && !entry.id.to_lowercase().contains(&q)
                                    && !entry.category.to_lowercase().contains(&q)
                                {
                                    continue;
                                }
                                if ui
                                    .selectable_label(
                                        self.active_bp_id == entry.id,
                                        format!("{} [{}]", entry.id, entry.category),
                                    )
                                    .on_hover_text(&entry.description)
                                    .clicked()
                                {
                                    pending_pack =
                                        Some((entry.id.clone(), entry.trigger_event.clone()));
                                }
                            }
                        }
                    });
                });

            egui::SidePanel::right("ds_right")
                .default_width(470.0)
                .show(ctx, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.heading(&self.active_bp_id);
                        if ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new(format!("▶ {}", self.active_trigger_event))
                                        .color(egui::Color32::WHITE)
                                        .strong(),
                                )
                                .fill(egui::Color32::from_rgb(38, 138, 76)),
                            )
                            .clicked()
                        {
                            pending_event = Some(self.active_trigger_event.clone());
                        }
                        if ui.button("▶ BeginPlay").clicked() {
                            pending_event = Some("BeginPlay".into());
                        }
                        if ui.button("🔄 Reset").clicked() {
                            do_reset_bp = true;
                        }
                        if ui.button("💾 Variante").clicked() {
                            do_save_variant = true;
                        }
                    });

                    if let Some(bp) = self.loaded_bps.get_mut(&self.active_bp_id) {
                        ui.horizontal(|ui| {
                            ui.label("🛡 Sandbox:");
                            for (tier, lbl) in [
                                (ScriptTrustLevel::ProjectAuthor, "Project"),
                                (ScriptTrustLevel::ModSandbox, "Mod"),
                                (ScriptTrustLevel::Untrusted, "Untrusted"),
                            ] {
                                if ui
                                    .selectable_label(bp.execution_budget.trust_level == tier, lbl)
                                    .clicked()
                                {
                                    bp.execution_budget = ExecutionBudget::for_trust(tier);
                                }
                            }
                            ui.separator();
                            if bp.debugger.paused_at.is_some() {
                                if ui.button("▶ Resume").clicked() {
                                    bp.debugger.resume();
                                }
                                if ui.button("⏭ Step").clicked() {
                                    bp.debugger.step_over();
                                }
                            } else {
                                ui.small(format!(
                                    "{} nodi · {} link · {} steps",
                                    bp.nodes.len(),
                                    bp.links.len(),
                                    bp.profiler.total_exec_steps
                                ));
                            }
                        });
                        ui.separator();

                        // 3-Way Inspector Tabs: Visual Graph | DragonScript Code Editor | Profiler & Hotspots
                        ui.horizontal(|ui| {
                            ui.selectable_value(
                                &mut self.inspector_tab,
                                InspectorTab::VisualGraph,
                                "🧩 Visual Graph",
                            );
                            ui.selectable_value(
                                &mut self.inspector_tab,
                                InspectorTab::DragonScriptCode,
                                "📜 DragonScript",
                            );
                            ui.selectable_value(
                                &mut self.inspector_tab,
                                InspectorTab::ProfilerHotspots,
                                "🔥 Profiler",
                            );
                        });
                        ui.separator();

                        match self.inspector_tab {
                            InspectorTab::VisualGraph => {
                                ui.horizontal(|ui| {
                                    ui.small(
                                        "Graph (clicca nodo = Breakpoint 🔴 · trascina = Pan):",
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui.small_button("100%").clicked() {
                                                self.graph_zoom = 1.0;
                                                self.graph_pan = egui::vec2(0.0, 0.0);
                                            }
                                            if ui.small_button("+").clicked() {
                                                self.graph_zoom = (self.graph_zoom * 1.18).min(2.0);
                                            }
                                            if ui.small_button("−").clicked() {
                                                self.graph_zoom = (self.graph_zoom / 1.18).max(0.5);
                                            }
                                        },
                                    );
                                });
                                let t_now = self.app_start.elapsed().as_secs_f32();
                                Self::draw_visual_graph_canvas(
                                    ui,
                                    bp,
                                    &mut self.graph_pan,
                                    &mut self.graph_zoom,
                                    t_now,
                                );
                            }
                            InspectorTab::DragonScriptCode => {
                                ui.horizontal(|ui| {
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                egui::RichText::new("▶ Compila & Esegui")
                                                    .color(egui::Color32::WHITE)
                                                    .strong(),
                                            )
                                            .fill(egui::Color32::from_rgb(42, 128, 196)),
                                        )
                                        .clicked()
                                    {
                                        do_run_script = true;
                                    }
                                    if ui.button("↻ Rigenera da Blueprint").clicked() {
                                        do_sync_script = true;
                                    }
                                    if ui.button("⬇ Importa in Graph").clicked() {
                                        do_import_script = true;
                                    }
                                });
                                if let Some(diag) = &self.script_diagnostic {
                                    ui.colored_label(
                                        egui::Color32::from_rgb(255, 110, 110),
                                        format!(
                                            "Errore riga {}:{} — {}",
                                            diag.line, diag.column, diag.message
                                        ),
                                    );
                                }
                                egui::ScrollArea::vertical()
                                    .id_salt("ds_code_scroll")
                                    .max_height(235.0)
                                    .show(ui, |ui| {
                                        ui.add(
                                            egui::TextEdit::multiline(&mut self.script_source)
                                                .code_editor()
                                                .desired_rows(12)
                                                .desired_width(f32::INFINITY),
                                        );
                                    });
                            }
                            InspectorTab::ProfilerHotspots => {
                                let max_steps = bp.execution_budget.max_exec_steps.max(1);
                                let usage = (bp.profiler.total_exec_steps as f32
                                    / max_steps as f32)
                                    .clamp(0.0, 1.0);
                                ui.label(format!(
                                    "Step Budget: {} / {} ({:?}) · Tempo totale: {} µs",
                                    bp.profiler.total_exec_steps,
                                    max_steps,
                                    bp.execution_budget.trust_level,
                                    bp.profiler.total_time_us
                                ));
                                ui.add(egui::ProgressBar::new(usage).show_percentage());
                                ui.separator();
                                ui.strong("Top Hotspots per Nodo:");
                                egui::ScrollArea::vertical()
                                    .id_salt("ds_hotspots")
                                    .max_height(195.0)
                                    .show(ui, |ui| {
                                        for (nid, sample) in bp.profiler.hotspots(10) {
                                            let title = bp
                                                .nodes
                                                .get(&nid)
                                                .map(|n| n.title.as_str())
                                                .unwrap_or("Node");
                                            let heat = bp.profiler.heatmap_intensity(nid);
                                            ui.horizontal(|ui| {
                                                ui.label(format!(
                                                    "{title}: {}x ({:.1} µs avg)",
                                                    sample.calls,
                                                    sample.avg_us()
                                                ));
                                                ui.add(
                                                    egui::ProgressBar::new(heat)
                                                        .desired_width(110.0),
                                                );
                                            });
                                        }
                                    });
                            }
                        }

                        ui.separator();
                        ui.horizontal(|ui| {
                            ui.strong("Variabili Live:");
                            if ui.small_button("💾 Snapshot").clicked() {
                                do_save_snap = true;
                            }
                            if ui
                                .add_enabled(
                                    self.saved_snapshot.is_some(),
                                    egui::Button::new("↩ Ripristina").small(),
                                )
                                .clicked()
                            {
                                do_restore_snap = true;
                            }
                        });
                        egui::ScrollArea::vertical()
                            .id_salt("ds_vars")
                            .max_height(105.0)
                            .show(ui, |ui| {
                                let keys: Vec<String> = bp.variables.keys().cloned().collect();
                                for k in keys {
                                    if let Some(val) = bp.variables.get_mut(&k) {
                                        ui.horizontal(|ui| {
                                            ui.label(&k);
                                            if let Some(mut b) = val.as_bool() {
                                                if ui.checkbox(&mut b, "").changed() {
                                                    *val = json!(b);
                                                }
                                            } else if let Some(mut f) = val.as_f64() {
                                                if ui
                                                    .add(egui::DragValue::new(&mut f).speed(0.1))
                                                    .changed()
                                                {
                                                    *val = json!(f);
                                                }
                                            } else {
                                                ui.monospace(val.to_string());
                                            }
                                        });
                                    }
                                }
                            });

                        if !bp.profiler.violations.is_empty() {
                            ui.colored_label(
                                egui::Color32::from_rgb(255, 110, 110),
                                "⚠ Sandbox Violations:",
                            );
                            for v in bp.profiler.violations.iter().rev().take(3) {
                                ui.small(format!(
                                    "• [{:?}] {}: {}",
                                    v.kind, v.node_title, v.detail
                                ));
                            }
                        }
                    }

                    ui.separator();
                    ui.strong("Event Log:");
                    egui::ScrollArea::vertical()
                        .id_salt("ds_log")
                        .max_height(85.0)
                        .show(ui, |ui| {
                            for line in self.event_log.iter().rev() {
                                ui.small(line);
                            }
                        });
                });

            egui::TopBottomPanel::bottom("ds_bot").show(ctx, |ui| {
                ui.small(&self.status_banner);
            });
        });

        if let Some(i) = pending_lab {
            self.select_lab(i);
        }
        if let Some(i) = pending_mg {
            self.select_minigame(i);
        }
        if let Some((id, ev)) = pending_pack {
            self.active_bp_id = id.clone();
            self.active_trigger_event = ev;
            self.active_title = id;
            self.graph_pan = egui::vec2(0.0, 0.0);
            self.trigger_active_event("BeginPlay");
            self.sync_script_from_active_bp();
        }
        if do_sync_script {
            self.sync_script_from_active_bp();
        }
        if do_import_script {
            match DragonScriptProgram::compile(&self.script_source) {
                Ok(prog) => {
                    self.script_diagnostic = None;
                    let bp_id = self.active_bp_id.clone();
                    let mut imported = prog.to_blueprint_graph(&bp_id);
                    imported.profiler.enabled = true;
                    self.loaded_bps.insert(bp_id.clone(), imported);
                    self.inspector_tab = InspectorTab::VisualGraph;
                    self.status_banner = format!(
                        "✓ Codice DragonScript importato come Visual Graph '{}'.",
                        bp_id
                    );
                }
                Err(diag) => {
                    self.status_banner =
                        format!("✕ Errore DragonScript riga {}:{}", diag.line, diag.column);
                    self.script_diagnostic = Some(diag);
                }
            }
        }
        if do_run_script {
            match DragonScriptProgram::compile(&self.script_source) {
                Ok(prog) => {
                    self.script_diagnostic = None;
                    let ev = self.active_trigger_event.clone();
                    if let Some(bp) = self.loaded_bps.get_mut(&self.active_bp_id) {
                        let logs = prog.execute_on_blueprint(&ev, bp, &self.ctx);
                        let viols = bp.profiler.violations.len();
                        self.status_banner = format!(
                            "✓ DragonScript eseguito ({} log, {} violazioni sandbox).",
                            logs.len(),
                            viols
                        );
                        for l in logs {
                            self.push_log(format!("[DragonScript] {l}"));
                        }
                    }
                }
                Err(diag) => {
                    self.status_banner =
                        format!("✕ Errore DragonScript riga {}:{}", diag.line, diag.column);
                    self.script_diagnostic = Some(diag);
                }
            }
        }
        if let Some(ev) = pending_event {
            self.trigger_active_event(&ev);
        }
        if do_save_snap {
            if let Some(bp) = self.loaded_bps.get(&self.active_bp_id) {
                let snap = bp.capture_persistent_state("Playground_Instance_01");
                self.status_banner = format!(
                    "Snapshot salvato: {} variabili persistenti.",
                    snap.saved_variables.len()
                );
                self.saved_snapshot = Some(snap);
            }
        }
        if do_restore_snap {
            if let (Some(bp), Some(snap)) = (
                self.loaded_bps.get_mut(&self.active_bp_id),
                self.saved_snapshot.as_ref(),
            ) {
                let n = bp.restore_persistent_state(snap);
                self.status_banner = format!("Ripristinate {} variabili dallo snapshot.", n);
            }
        }
        if do_save_variant {
            if let Some(bp) = self.loaded_bps.get(&self.active_bp_id) {
                let root = self
                    .pack_dir
                    .parent()
                    .and_then(|p| p.parent())
                    .and_then(|p| p.parent())
                    .map(Path::to_path_buf)
                    .unwrap_or_else(|| PathBuf::from("."));
                let out_dir = root
                    .join("examples")
                    .join("dragonscript_playground")
                    .join("saved_variants");
                let _ = std::fs::create_dir_all(&out_dir);
                let out_path = out_dir.join(format!("{}_Variant.bp.json", bp.name));
                if let Ok(txt) = serde_json::to_string_pretty(bp) {
                    if std::fs::write(&out_path, txt).is_ok() {
                        self.status_banner = format!("Variante salvata in {}", out_path.display());
                    }
                }
            }
        }
        if do_reset_bp {
            if let Some(entry) = self.catalog.iter().find(|e| e.id == self.active_bp_id) {
                if let Ok(txt) = std::fs::read_to_string(self.pack_dir.join(&entry.file)) {
                    if let Ok(mut bp) = serde_json::from_str::<BlueprintGraph>(&txt) {
                        bp.profiler.enabled = true;
                        bp.compile();
                        self.loaded_bps.insert(self.active_bp_id.clone(), bp);
                        self.status_banner =
                            format!("Blueprint '{}' ripristinato.", self.active_bp_id);
                    }
                }
            }
        }
        out
    }

    fn run_capture_demo(&mut self, dir: &Path) {
        let _ = std::fs::create_dir_all(dir);
        let shots = [
            (
                2usize,
                InspectorTab::VisualGraph,
                "mandato20-dragonscript-playground-lab.png",
            ),
            (
                4usize,
                InspectorTab::DragonScriptCode,
                "mandato20-dragonscript-ability-lab.png",
            ),
            (
                13usize,
                InspectorTab::ProfilerHotspots,
                "mandato20-dragonscript-persistence-lab.png",
            ),
        ];
        for (lab_idx, tab, fname) in shots {
            self.inspector_tab = tab;
            self.select_lab(lab_idx);
            let ev = self.active_trigger_event.clone();
            self.trigger_active_event(&ev);
            for _ in 0..20 {
                self.sync_scene_from_blueprint(0.03);
            }
            let (w, h, ppp) = match self.window.as_ref() {
                Some(win) => {
                    let s = win.inner_size();
                    (
                        s.width.max(1) as f32,
                        s.height.max(1) as f32,
                        win.scale_factor() as f32,
                    )
                }
                None => (1440.0, 860.0, 1.0),
            };
            let full = self.build_ui(w, h, ppp);
            let prims = self.egui_ctx.tessellate(full.shapes, ppp);
            if let Some(r) = self.renderer.as_mut() {
                let _ = r.update_egui_textures(&full.textures_delta);
                let _ = r.request_screenshot_png(&self.ctx, &dir.join(fname));
                let _ = r.render_frame(&self.ctx, &self.camera, None, None, &prims, ppp, 0.016);
            }
        }
    }
}

impl ApplicationHandler for PlaygroundApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("RedDragonEngine — DragonScript & Blueprint 2.0 Playground (Vulkan 1.3)")
            .with_inner_size(LogicalSize::new(1440.0, 860.0));
        let win = Arc::new(event_loop.create_window(attrs).expect("create window"));
        let sz = win.inner_size();
        let pacing = FramePacingConfig {
            vsync: true,
            present_mode: PresentModePreference::Auto,
            fps_cap: 0,
            low_latency: false,
            background_throttling: false,
            background_fps_cap: 15,
            frames_in_flight: 2,
        };
        let renderer = VulkanRenderer::new_with_pacing(
            win.as_ref(),
            sz.width.max(1),
            sz.height.max(1),
            pacing,
        )
        .expect("VulkanRenderer init");
        self.gpu_name = renderer.gpu_name.clone();
        self.renderer = Some(renderer);
        self.window = Some(win);
        self.build_3d_arena();

        if let Some(dir) = self.capture_dir.clone() {
            self.run_capture_demo(&dir);
            event_loop.exit();
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let ppp = self
            .window
            .as_ref()
            .map(|w| w.scale_factor() as f32)
            .unwrap_or(1.0);
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(sz) => {
                if sz.width > 0 && sz.height > 0 {
                    if let Some(r) = self.renderer.as_mut() {
                        let _ = r.resize(sz.width, sz.height);
                    }
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let next = egui::pos2(position.x as f32 / ppp, position.y as f32 / ppp);
                if self.orbiting {
                    self.cam_yaw -= (next.x - self.mouse_pos.x) * 0.008;
                    self.cam_pitch =
                        (self.cam_pitch + (next.y - self.mouse_pos.y) * 0.006).clamp(0.14, 1.18);
                }
                self.mouse_pos = next;
                self.egui_events.push(egui::Event::PointerMoved(next));
            }
            WindowEvent::MouseInput { state, button, .. } => {
                if button == MouseButton::Right {
                    self.orbiting = state == ElementState::Pressed;
                }
                let btn = match button {
                    MouseButton::Left => Some(egui::PointerButton::Primary),
                    MouseButton::Right => Some(egui::PointerButton::Secondary),
                    MouseButton::Middle => Some(egui::PointerButton::Middle),
                    _ => None,
                };
                if let Some(b) = btn {
                    self.egui_events.push(egui::Event::PointerButton {
                        pos: self.mouse_pos,
                        button: b,
                        pressed: state == ElementState::Pressed,
                        modifiers: egui::Modifiers::NONE,
                    });
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let y = match delta {
                    MouseScrollDelta::LineDelta(_, dy) => dy,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 * 0.02,
                };
                if !self.egui_ctx.wants_pointer_input() {
                    self.cam_dist = (self.cam_dist - y * 0.6).clamp(4.0, 18.0);
                }
                self.egui_events.push(egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Line,
                    delta: egui::vec2(0.0, y),
                    modifiers: egui::Modifiers::NONE,
                });
            }
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        logical_key,
                        text,
                        state,
                        repeat,
                        ..
                    },
                ..
            } => {
                let pressed = state == ElementState::Pressed;
                let egui_key = match &logical_key {
                    Key::Named(NamedKey::Backspace) => Some(egui::Key::Backspace),
                    Key::Named(NamedKey::Delete) => Some(egui::Key::Delete),
                    Key::Named(NamedKey::Enter) => Some(egui::Key::Enter),
                    Key::Named(NamedKey::Tab) => Some(egui::Key::Tab),
                    Key::Named(NamedKey::Escape) => Some(egui::Key::Escape),
                    Key::Named(NamedKey::ArrowLeft) => Some(egui::Key::ArrowLeft),
                    Key::Named(NamedKey::ArrowRight) => Some(egui::Key::ArrowRight),
                    Key::Named(NamedKey::ArrowUp) => Some(egui::Key::ArrowUp),
                    Key::Named(NamedKey::ArrowDown) => Some(egui::Key::ArrowDown),
                    Key::Named(NamedKey::Home) => Some(egui::Key::Home),
                    Key::Named(NamedKey::End) => Some(egui::Key::End),
                    Key::Named(NamedKey::Space) => Some(egui::Key::Space),
                    Key::Named(NamedKey::F5) => Some(egui::Key::F5),
                    Key::Named(NamedKey::F10) => Some(egui::Key::F10),
                    _ => None,
                };
                if let Some(k) = egui_key {
                    self.egui_events.push(egui::Event::Key {
                        key: k,
                        physical_key: None,
                        pressed,
                        repeat,
                        modifiers: egui::Modifiers::NONE,
                    });
                }
                if pressed {
                    if let Some(txt) = &text {
                        let s = txt.as_str();
                        if !s.is_empty() && !s.chars().all(|c| c.is_control()) {
                            self.egui_events.push(egui::Event::Text(s.to_string()));
                        }
                    }
                    if !self.egui_ctx.wants_keyboard_input() && !repeat {
                        match &logical_key {
                            Key::Named(NamedKey::Space) => {
                                let ev = self.active_trigger_event.clone();
                                self.trigger_active_event(&ev);
                            }
                            Key::Character(c) if c.eq_ignore_ascii_case("e") => {
                                let ev = self.active_trigger_event.clone();
                                self.trigger_active_event(&ev);
                            }
                            Key::Character(c) if c.eq_ignore_ascii_case("r") => {
                                if let Some(entry) =
                                    self.catalog.iter().find(|e| e.id == self.active_bp_id)
                                {
                                    if let Ok(txt) =
                                        std::fs::read_to_string(self.pack_dir.join(&entry.file))
                                    {
                                        if let Ok(mut bp) =
                                            serde_json::from_str::<BlueprintGraph>(&txt)
                                        {
                                            bp.profiler.enabled = true;
                                            bp.compile();
                                            self.loaded_bps.insert(self.active_bp_id.clone(), bp);
                                            self.sync_script_from_active_bp();
                                            self.status_banner = format!(
                                                "Blueprint '{}' ripristinato [R].",
                                                self.active_bp_id
                                            );
                                        }
                                    }
                                }
                            }
                            Key::Named(NamedKey::F5) => {
                                if let Some(bp) = self.loaded_bps.get_mut(&self.active_bp_id) {
                                    bp.debugger.resume();
                                }
                            }
                            Key::Named(NamedKey::F10) => {
                                if let Some(bp) = self.loaded_bps.get_mut(&self.active_bp_id) {
                                    bp.debugger.step_over();
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
            WindowEvent::RedrawRequested => {
                let now = Instant::now();
                let dt = (now - self.last_frame).as_secs_f32().clamp(0.001, 0.05);
                self.last_frame = now;
                self.sync_scene_from_blueprint(dt);

                let (w, h) = match self.window.as_ref() {
                    Some(win) => {
                        let s = win.inner_size();
                        if s.width == 0 || s.height == 0 {
                            return;
                        }
                        (s.width as f32, s.height as f32)
                    }
                    None => return,
                };
                let full = self.build_ui(w, h, ppp);
                let prims = self.egui_ctx.tessellate(full.shapes, ppp);
                if let Some(r) = self.renderer.as_mut() {
                    let _ = r.update_egui_textures(&full.textures_delta);
                    let _ = r.render_frame(&self.ctx, &self.camera, None, None, &prims, ppp, dt);
                }
                if let Some(win) = self.window.as_ref() {
                    win.request_redraw();
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(win) = self.window.as_ref() {
            win.request_redraw();
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let capture_dir = args
        .windows(2)
        .find(|w| w[0] == "--capture-demo")
        .map(|w| PathBuf::from(&w[1]));

    let event_loop = EventLoop::new().expect("EventLoop::new");
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = PlaygroundApp::new(capture_dir);
    event_loop.run_app(&mut app).expect("run_app");
}
