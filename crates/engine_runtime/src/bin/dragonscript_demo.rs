//! DragonScript & Blueprint 2.0 Interactive Playground (`dragonscript-demo.exe`).
//!
//! Real standalone Vulkan 1.3 + egui 3D interactive application powered directly by
//! `engine_scripting::BlueprintGraph` and `content/official/blueprints/` (100 real Blueprints,
//! 15 Interactive Laboratories & 7 Genre Mini-Games — zero hardcoded fake mechanics!).

use engine_core::camera::Camera;
use engine_core::material::{Material, PhysicalSurfaceType};
use engine_core::mesh::{MeshData, Vertex};
use engine_core::perf_budget::{FramePacingConfig, PresentModePreference};
use engine_core::world::{Entity, EntityId, LightComponent, Transform};
use engine_core::EngineContext;
use engine_render::vulkan_renderer::VulkanRenderer;
use engine_scripting::sandbox::{ExecutionBudget, PersistentBlueprintSnapshot, ScriptTrustLevel};
use engine_scripting::BlueprintGraph;
use glam::{Quat, Vec3};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Window, WindowId};

#[derive(Clone)]
struct LabDef {
    name: &'static str,
    bp_id: &'static str,
    trigger_event: &'static str,
    accent: [f32; 3],
}

const LABS: &[LabDef] = &[
    LabDef { name: "1. Entity & Component Lab", bp_id: "BP_SpawnPoint", trigger_event: "Interact", accent: [0.35, 0.78, 1.0] },
    LabDef { name: "2. Physics Lab", bp_id: "BP_KnockbackImpulse", trigger_event: "OnTrigger", accent: [1.0, 0.55, 0.25] },
    LabDef { name: "3. Interaction Lab", bp_id: "BP_AutoDoor", trigger_event: "OnInteract", accent: [0.35, 0.95, 0.55] },
    LabDef { name: "4. Combat Arena", bp_id: "BP_FourHitCombo", trigger_event: "ActivateAbility", accent: [1.0, 0.28, 0.32] },
    LabDef { name: "5. Ability Lab", bp_id: "BP_ChargedEnergyOrb", trigger_event: "ActivateAbility", accent: [0.65, 0.38, 1.0] },
    LabDef { name: "6. Animation Lab", bp_id: "BP_DashAbility", trigger_event: "ActivateAbility", accent: [0.25, 0.92, 0.85] },
    LabDef { name: "7. VFX & Audio Lab", bp_id: "BP_ElementalSlash", trigger_event: "PlayCue", accent: [1.0, 0.72, 0.20] },
    LabDef { name: "8. UI Lab", bp_id: "BP_PlayerHUD", trigger_event: "RefreshHUD", accent: [0.42, 0.65, 1.0] },
    LabDef { name: "9. Inventory & Equip Lab", bp_id: "BP_InventoryManager", trigger_event: "OnPickup", accent: [0.95, 0.80, 0.30] },
    LabDef { name: "10. Dialogue & Quest Lab", bp_id: "BP_ThreeObjectiveQuest", trigger_event: "AdvanceObjective", accent: [0.88, 0.45, 0.95] },
    LabDef { name: "11. Vehicle Lab", bp_id: "BP_DrivableVehicle", trigger_event: "Throttle", accent: [1.0, 0.42, 0.18] },
    LabDef { name: "12. AI Lab", bp_id: "BP_PatrolEnemy", trigger_event: "OnPerception", accent: [0.95, 0.32, 0.48] },
    LabDef { name: "13. World & Streaming Lab", bp_id: "BP_DayNightCycle", trigger_event: "Tick", accent: [0.55, 0.82, 1.0] },
    LabDef { name: "14. Save & Persistence Lab", bp_id: "BP_Checkpoint", trigger_event: "SaveCheckpoint", accent: [0.35, 0.95, 0.70] },
    LabDef { name: "15. Performance Lab", bp_id: "BP_MovingPlatform", trigger_event: "Tick", accent: [0.92, 0.92, 0.35] },
];

struct MiniGameDef {
    name: &'static str,
    bp_id: &'static str,
    trigger_event: &'static str,
    accent: [f32; 3],
}

const MINIGAMES: &[MiniGameDef] = &[
    MiniGameDef { name: "Arena Fighter", bp_id: "BP_MiniGame_ArenaFighter_Fighter", trigger_event: "ActivateAbility", accent: [1.0, 0.25, 0.25] },
    MiniGameDef { name: "Action RPG", bp_id: "BP_MiniGame_ActionRPG_Hero", trigger_event: "ActivateAbility", accent: [0.65, 0.35, 1.0] },
    MiniGameDef { name: "Survival Horror", bp_id: "BP_MiniGame_SurvivalHorror_LockedDoor", trigger_event: "TryUnlock", accent: [0.75, 0.16, 0.20] },
    MiniGameDef { name: "Racing", bp_id: "BP_MiniGame_Racing_Car", trigger_event: "Throttle", accent: [1.0, 0.55, 0.15] },
    MiniGameDef { name: "FPS", bp_id: "BP_MiniGame_FPS_Weapon", trigger_event: "ActivateAbility", accent: [0.25, 0.85, 0.95] },
    MiniGameDef { name: "Platformer", bp_id: "BP_MiniGame_Platformer_Controller", trigger_event: "OnPickup", accent: [0.35, 0.95, 0.45] },
    MiniGameDef { name: "Puzzle Game", bp_id: "BP_MiniGame_Puzzle_SwitchMatrix", trigger_event: "OnInteract", accent: [0.95, 0.82, 0.25] },
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum SidebarTab {
    Labs,
    MiniGames,
    Pack100,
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
    search_filter: String,
    auto_tick: bool,
    saved_snapshot: Option<PersistentBlueprintSnapshot>,
    event_log: Vec<String>,
    status_banner: String,

    subject_entity: Option<EntityId>,
    accent_light: Option<EntityId>,
    capture_dir: Option<PathBuf>,
}

impl PlaygroundApp {
    fn new(capture_dir: Option<PathBuf>) -> Self {
        let pack_dir = PathBuf::from("content/official/blueprints");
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
            cam_yaw: 0.65,
            cam_pitch: 0.38,
            cam_dist: 7.5,
            gpu_name: "Vulkan 1.3".into(),
            pack_dir,
            catalog: Vec::new(),
            loaded_bps: BTreeMap::new(),
            active_bp_id: "BP_AutoDoor".into(),
            active_trigger_event: "OnInteract".into(),
            active_title: "3. Interaction Lab".into(),
            active_accent: [0.35, 0.95, 0.55],
            sidebar_tab: SidebarTab::Labs,
            search_filter: String::new(),
            auto_tick: true,
            saved_snapshot: None,
            event_log: Vec::new(),
            status_banner: "DragonScript Playground pronto — seleziona un Laboratorio o Mini-Game.".into(),
            subject_entity: None,
            accent_light: None,
            capture_dir,
        };
        app.load_blueprint_pack();
        app.select_lab(2); // Start on Interaction Lab (BP_AutoDoor)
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
            let id = item.get("id").and_then(|v| v.as_str()).unwrap_or_default().to_string();
            let category = item.get("category").and_then(|v| v.as_str()).unwrap_or_default().to_string();
            let description = item.get("description").and_then(|v| v.as_str()).unwrap_or_default().to_string();
            let file = item.get("file").and_then(|v| v.as_str()).unwrap_or_default().to_string();
            let trigger_event = item.get("trigger_event").and_then(|v| v.as_str()).unwrap_or("BeginPlay").to_string();
            if let Ok(bp_txt) = std::fs::read_to_string(self.pack_dir.join(&file)) {
                if let Ok(mut bp) = serde_json::from_str::<BlueprintGraph>(&bp_txt) {
                    bp.profiler.enabled = true;
                    bp.compile();
                    self.loaded_bps.insert(id.clone(), bp);
                }
            }
            self.catalog.push(PackCatalogEntry { id, category, description, file, trigger_event });
        }
        self.push_log(format!("Caricati {} Blueprint ufficiali da DragonScript Pack.", self.loaded_bps.len()));
    }

    fn push_log(&mut self, msg: impl Into<String>) {
        if self.event_log.len() >= 24 {
            self.event_log.remove(0);
        }
        self.event_log.push(msg.into());
    }

    fn select_lab(&mut self, idx: usize) {
        if let Some(lab) = LABS.get(idx) {
            self.active_bp_id = lab.bp_id.to_string();
            self.active_trigger_event = lab.trigger_event.to_string();
            self.active_title = lab.name.to_string();
            self.active_accent = lab.accent;
            self.trigger_active_event("BeginPlay");
        }
    }

    fn select_minigame(&mut self, idx: usize) {
        if let Some(mg) = MINIGAMES.get(idx) {
            self.active_bp_id = mg.bp_id.to_string();
            self.active_trigger_event = mg.trigger_event.to_string();
            self.active_title = format!("Mini-Game: {}", mg.name);
            self.active_accent = mg.accent;
            self.trigger_active_event("BeginPlay");
        }
    }

    fn trigger_active_event(&mut self, ev: &str) {
        let bp_id = self.active_bp_id.clone();
        if let Some(bp) = self.loaded_bps.get_mut(&bp_id) {
            bp.execute_event(ev, 0.016, &self.ctx);
            let steps = bp.profiler.total_exec_steps;
            let viols = bp.profiler.violations.len();
            self.push_log(format!("[{}] Event '{}' -> steps={} violations={}", bp_id, ev, steps, viols));
        }
    }

    fn build_3d_arena(&mut self) {
        let floor_mesh = MeshData::plane(18.0, 18.0, 4);
        let cube_mesh = MeshData::cube(1.0);
        self.ctx.register_mesh_shared("ds_floor", floor_mesh, true);
        self.ctx.register_mesh_shared("ds_cube", cube_mesh, true);

        {
            let mut mats = self.ctx.materials.write();
            let mut floor_mat = Material::preset("ds_floor_mat", PhysicalSurfaceType::Rock);
            floor_mat.base_color = [0.11, 0.13, 0.17, 1.0];
            floor_mat.roughness = 0.65;
            mats.insert(floor_mat);

            let mut ped_mat = Material::preset("ds_pedestal_mat", PhysicalSurfaceType::Metal);
            ped_mat.base_color = [0.22, 0.26, 0.34, 1.0];
            ped_mat.metallic = 0.45;
            ped_mat.roughness = 0.32;
            mats.insert(ped_mat);

            let mut subj_mat = Material::preset("ds_subject_mat", PhysicalSurfaceType::Metal);
            subj_mat.base_color = [0.28, 0.72, 0.95, 1.0];
            subj_mat.metallic = 0.35;
            subj_mat.roughness = 0.25;
            mats.insert(subj_mat);
        }

        let mut w = self.ctx.world.write();
        w.spawn(
            Entity::new("Playground_Floor")
                .with_mesh("ds_floor", "ds_floor_mat")
                .with_transform(Transform::from_xyz(0.0, 0.0, 0.0)),
        );
        w.spawn(
            Entity::new("Playground_Pedestal")
                .with_mesh("ds_cube", "ds_pedestal_mat")
                .with_transform(Transform {
                    position: Vec3::new(0.0, 0.2, 0.0),
                    rotation: Quat::IDENTITY,
                    scale: Vec3::new(3.2, 0.4, 3.2),
                }),
        );
        let subj = w.spawn(
            Entity::new("Blueprint_Subject")
                .with_mesh("ds_cube", "ds_subject_mat")
                .with_transform(Transform {
                    position: Vec3::new(0.0, 1.2, 0.0),
                    rotation: Quat::IDENTITY,
                    scale: Vec3::new(1.15, 1.6, 1.15),
                }),
        );
        self.subject_entity = Some(subj);

        let mut sun = LightComponent::directional();
        sun.intensity = 2.6;
        sun.color = [0.95, 0.96, 1.0];
        let mut sun_ent = Entity::new("Sun_Key");
        sun_ent.light = Some(sun);
        sun_ent.transform.rotation = Quat::from_euler(glam::EulerRot::YXZ, 0.7, -0.85, 0.0);
        w.spawn(sun_ent);

        let pt = LightComponent::point(self.active_accent, 7.5, 14.0);
        let mut pt_ent = Entity::new("Lab_AccentLight");
        pt_ent.light = Some(pt);
        pt_ent.transform.position = Vec3::new(0.0, 3.4, 2.2);
        self.accent_light = Some(w.spawn(pt_ent));
    }

    fn sync_scene_from_blueprint(&mut self, dt: f32) {
        if self.auto_tick {
            if let Some(bp) = self.loaded_bps.get_mut(&self.active_bp_id) {
                if bp.debugger.paused_at.is_none() {
                    bp.execute_event("Tick", dt, &self.ctx);
                }
            }
        }
        let (lift_y, spin, pulse) = if let Some(bp) = self.loaded_bps.get(&self.active_bp_id) {
            let open_y = if bp.variables.get("IsOpen").and_then(|v| v.as_bool()).unwrap_or(false)
                || bp.variables.get("Unlocked").and_then(|v| v.as_bool()).unwrap_or(false)
                || bp.variables.get("Activated").and_then(|v| v.as_bool()).unwrap_or(false)
            {
                1.4
            } else {
                0.0
            };
            let osc = bp.variables.get("CurrentOffset").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32 * 0.25;
            let count = bp
                .variables
                .values()
                .filter_map(|v| v.as_f64())
                .fold(0.0_f64, |acc, x| acc + x.abs().min(50.0)) as f32;
            (1.2 + open_y + osc.clamp(-0.6, 1.2), count * 0.15, (count * 0.1).sin().abs())
        } else {
            (1.2, 0.0, 0.0)
        };

        let mut w = self.ctx.world.write();
        if let Some(sid) = self.subject_entity {
            if let Some(e) = w.get_mut(sid) {
                e.transform.position.y = lift_y;
                e.transform.rotation = Quat::from_rotation_y(spin + self.app_start.elapsed().as_secs_f32() * 0.45);
            }
        }
        if let Some(lid) = self.accent_light {
            if let Some(e) = w.get_mut(lid) {
                if let Some(ref mut lc) = e.light {
                    lc.color = self.active_accent;
                    lc.intensity = 6.5 + pulse * 4.5;
                }
            }
        }

        let r = self.cam_dist.clamp(3.0, 18.0);
        let cp = self.cam_pitch.clamp(0.12, 1.25);
        self.camera.position = Vec3::new(
            r * cp.cos() * self.cam_yaw.sin(),
            1.2 + r * cp.sin(),
            r * cp.cos() * self.cam_yaw.cos(),
        );
        self.camera.target = Vec3::new(0.0, 1.2, 0.0);
        self.camera.fov_degrees = 48.0;
    }

    fn build_ui(&mut self, w: f32, h: f32, ppp: f32) -> egui::FullOutput {
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(w / ppp, h / ppp))),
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

        let out = self.egui_ctx.run(raw, |ctx| {
            // Top bar
            egui::TopBottomPanel::top("ds_top").show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.strong("🐉 DragonScript & Blueprint 2.0 Playground");
                    ui.separator();
                    ui.label(format!("Attivo: {} ({})", self.active_title, self.active_bp_id));
                    ui.separator();
                    ui.label(format!("Pack: {} Blueprint · GPU: {}", self.loaded_bps.len(), self.gpu_name));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.checkbox(&mut self.auto_tick, "Auto Tick");
                    });
                });
            });

            // Left panel: 15 Labs, 7 Mini-Games, 100-BP Official Pack
            egui::SidePanel::left("ds_left").default_width(250.0).show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.sidebar_tab, SidebarTab::Labs, "15 Labs");
                    ui.selectable_value(&mut self.sidebar_tab, SidebarTab::MiniGames, "7 Mini-Games");
                    ui.selectable_value(&mut self.sidebar_tab, SidebarTab::Pack100, "100 Pack");
                });
                ui.separator();
                egui::ScrollArea::vertical().show(ui, |ui| match self.sidebar_tab {
                    SidebarTab::Labs => {
                        for (idx, lab) in LABS.iter().enumerate() {
                            let sel = self.active_bp_id == lab.bp_id;
                            if ui.selectable_label(sel, lab.name).clicked() {
                                pending_lab = Some(idx);
                            }
                        }
                    }
                    SidebarTab::MiniGames => {
                        for (idx, mg) in MINIGAMES.iter().enumerate() {
                            let sel = self.active_bp_id == mg.bp_id;
                            if ui.selectable_label(sel, format!("🎮 {}", mg.name)).clicked() {
                                pending_mg = Some(idx);
                            }
                        }
                    }
                    SidebarTab::Pack100 => {
                        ui.text_edit_singleline(&mut self.search_filter);
                        let q = self.search_filter.to_lowercase();
                        for entry in &self.catalog {
                            if !q.is_empty()
                                && !entry.id.to_lowercase().contains(&q)
                                && !entry.category.to_lowercase().contains(&q)
                            {
                                continue;
                            }
                            let sel = self.active_bp_id == entry.id;
                            if ui
                                .selectable_label(sel, format!("{} [{}]", entry.id, entry.category))
                                .on_hover_text(&entry.description)
                                .clicked()
                            {
                                pending_pack = Some((entry.id.clone(), entry.trigger_event.clone()));
                            }
                        }
                    }
                });
            });

            // Right panel: Live Blueprint Graph, Breakpoints, Variables, Sandbox, Profiler & Persistence
            egui::SidePanel::right("ds_right").default_width(370.0).show(ctx, |ui| {
                ui.heading(&self.active_bp_id);
                ui.horizontal_wrapped(|ui| {
                    if ui.button(format!("▶ Trigger {}", self.active_trigger_event)).clicked() {
                        pending_event = Some(self.active_trigger_event.clone());
                    }
                    if ui.button("▶ BeginPlay").clicked() {
                        pending_event = Some("BeginPlay".into());
                    }
                    if ui.button("🔄 Reset").clicked() {
                        do_reset_bp = true;
                    }
                    if ui.button("💾 Salva Variante").clicked() {
                        do_save_variant = true;
                    }
                });
                ui.separator();

                if let Some(bp) = self.loaded_bps.get_mut(&self.active_bp_id) {
                    // Sandbox Trust Tier
                    ui.horizontal(|ui| {
                        ui.label("Sandbox Trust:");
                        for tier in [
                            ScriptTrustLevel::ProjectAuthor,
                            ScriptTrustLevel::ModSandbox,
                            ScriptTrustLevel::Untrusted,
                        ] {
                            let label = match tier {
                                ScriptTrustLevel::ProjectAuthor => "Project",
                                ScriptTrustLevel::ModSandbox => "Mod",
                                ScriptTrustLevel::Untrusted => "Untrusted",
                                ScriptTrustLevel::EngineInternal => "Engine",
                            };
                            if ui.selectable_label(bp.execution_budget.trust_level == tier, label).clicked() {
                                bp.execution_budget = ExecutionBudget::for_trust(tier);
                            }
                        }
                    });

                    // Debugger controls
                    ui.horizontal(|ui| {
                        if let Some(paused) = bp.debugger.paused_at {
                            ui.colored_label(egui::Color32::YELLOW, format!("⏸ Paused @ {:?}", paused));
                            if ui.button("▶ Resume").clicked() {
                                bp.debugger.resume();
                            }
                            if ui.button("⏭ Step").clicked() {
                                bp.debugger.step_over();
                            }
                        } else {
                            ui.small(format!(
                                "Nodes: {} · Links: {} · Steps: {} · Violations: {}",
                                bp.nodes.len(),
                                bp.links.len(),
                                bp.profiler.total_exec_steps,
                                bp.profiler.violations.len()
                            ));
                        }
                    });
                    ui.separator();

                    // Live Visual Node List (with execution glow, heatmap & click-to-breakpoint)
                    ui.strong("Graph Nodes (clicca 🔴 per Breakpoint):");
                    egui::ScrollArea::vertical().id_salt("ds_nodes").max_height(180.0).show(ui, |ui| {
                        let mut node_list: Vec<_> = bp.nodes.values().map(|n| (n.id, n.title.clone())).collect();
                        node_list.sort_by(|a, b| a.1.cmp(&b.1));
                        for (nid, title) in node_list {
                            let has_bp = bp.debugger.breakpoints.contains(&nid);
                            let active = bp.last_executed.contains(&nid);
                            let heat = bp.profiler.heatmap_intensity(nid);
                            let calls = bp.profiler.per_node.get(&nid).map(|s| s.calls).unwrap_or(0);
                            ui.horizontal(|ui| {
                                if ui.small_button(if has_bp { "🔴" } else { "⚪" }).clicked() {
                                    bp.debugger.toggle_breakpoint(nid);
                                }
                                let col = if active {
                                    egui::Color32::from_rgb(90, 235, 140)
                                } else if heat > 0.5 {
                                    egui::Color32::from_rgb(255, 165, 65)
                                } else {
                                    egui::Color32::LIGHT_GRAY
                                };
                                ui.colored_label(col, format!("{} ({} calls)", title, calls));
                            });
                        }
                    });

                    ui.separator();
                    ui.strong("Variabili Live (modificabili a runtime):");
                    egui::ScrollArea::vertical().id_salt("ds_vars").max_height(130.0).show(ui, |ui| {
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
                                        if ui.add(egui::DragValue::new(&mut f).speed(0.1)).changed() {
                                            *val = json!(f);
                                        }
                                    } else {
                                        ui.monospace(val.to_string());
                                    }
                                });
                            }
                        }
                    });

                    ui.horizontal(|ui| {
                        if ui.button("💾 Snapshot Stato").clicked() {
                            do_save_snap = true;
                        }
                        if ui
                            .add_enabled(self.saved_snapshot.is_some(), egui::Button::new("↩ Ripristina Snapshot"))
                            .clicked()
                        {
                            do_restore_snap = true;
                        }
                    });

                    if !bp.profiler.violations.is_empty() {
                        ui.separator();
                        ui.colored_label(egui::Color32::from_rgb(255, 110, 110), "Sandbox Violations:");
                        for v in bp.profiler.violations.iter().rev().take(4) {
                            ui.small(format!("• [{:?}] {}: {}", v.kind, v.node_title, v.detail));
                        }
                    }
                }

                ui.separator();
                ui.strong("Event Log:");
                egui::ScrollArea::vertical().id_salt("ds_log").max_height(110.0).show(ui, |ui| {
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
            self.trigger_active_event("BeginPlay");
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
            if let (Some(bp), Some(snap)) = (self.loaded_bps.get_mut(&self.active_bp_id), self.saved_snapshot.as_ref()) {
                let n = bp.restore_persistent_state(snap);
                self.status_banner = format!("Ripristinate {} variabili dallo snapshot.", n);
            }
        }
        if do_save_variant {
            if let Some(bp) = self.loaded_bps.get(&self.active_bp_id) {
                let out_dir = PathBuf::from("examples/dragonscript_playground/saved_variants");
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
                        self.status_banner = format!("Blueprint '{}' ripristinato.", self.active_bp_id);
                    }
                }
            }
        }
        out
    }

    fn run_capture_demo(&mut self, dir: &Path) {
        let _ = std::fs::create_dir_all(dir);
        let shots = [
            (2usize, "mandato20-dragonscript-playground-lab.png"),
            (4usize, "mandato20-dragonscript-ability-lab.png"),
            (13usize, "mandato20-dragonscript-persistence-lab.png"),
        ];
        for (lab_idx, fname) in shots {
            self.select_lab(lab_idx);
            let ev = self.active_trigger_event.clone();
            self.trigger_active_event(&ev);
            self.sync_scene_from_blueprint(0.016);
            let (w, h, ppp) = match self.window.as_ref() {
                Some(win) => {
                    let s = win.inner_size();
                    (s.width.max(1) as f32, s.height.max(1) as f32, win.scale_factor() as f32)
                }
                None => (1280.0, 720.0, 1.0),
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
        let renderer = VulkanRenderer::new_with_pacing(win.as_ref(), sz.width.max(1), sz.height.max(1), pacing)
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
        let ppp = self.window.as_ref().map(|w| w.scale_factor() as f32).unwrap_or(1.0);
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
                    self.cam_pitch = (self.cam_pitch + (next.y - self.mouse_pos.y) * 0.006).clamp(0.12, 1.25);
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
                    self.cam_dist = (self.cam_dist - y * 0.6).clamp(3.0, 18.0);
                }
                self.egui_events.push(egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Line,
                    delta: egui::vec2(0.0, y),
                    modifiers: egui::Modifiers::NONE,
                });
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

#[allow(dead_code)]
fn _vertex_sanity(_v: Vertex) {}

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
