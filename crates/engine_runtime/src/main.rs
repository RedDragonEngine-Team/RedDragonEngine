//! Standalone Windows Vulkan 1.3 Game Runtime (`engine-runtime.exe`).
//! Zero Editor UI overhead — loads a complete packaged game directory:
//! - `game.scene.json` (World + Entities)
//! - `game.materials.json` (Custom PBR Materials & Material Instances)
//! - `game.blueprints.json` (Live Blueprint VM: BeginPlay, Tick, Input:<Key>, Physics)
//! - `game.ui.json` (Live UMG HUD Overlay)
//! - `assets/characters/remy/Remy.glb` (Playable Animated Character `Remy_Player`)

use engine_animation::{apply_cpu_skinning, sample_clip_normalized, AnimStateMachine, AnimationClip, Skeleton};
use engine_assets::import_gltf;
use engine_audio::LiveAudioMixer;
use engine_core::hooks::core_hooks;
use engine_core::material::{Material, PhysicalSurfaceType};
use engine_core::mesh::MeshData;
use engine_core::plugin::PluginManager;
use engine_core::world::{Entity, Transform, World};
use engine_core::EngineContext;
use engine_gameplay::camera::Camera;
use engine_gameplay::player_controller::{PlayerController, PlayerInput};
use engine_physics::{BodyKind, ColliderShapeDesc, PhysicsWorld, RigidBodyDesc};
use engine_render::vulkan_renderer::VulkanRenderer;
use engine_scripting::{BlueprintGraph, BlueprintLibrary};
use engine_ui::{UiTree, WidgetKind};
use engine_world::blockout::blockout_stairs;
use engine_world::terrain::Terrain;
use glam::{Quat, Vec3};
use plugin_prerendered_bg::PreRenderedBgPlugin;
use plugin_survival_horror::SurvivalHorrorPlugin;
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{DeviceEvent, DeviceId, ElementState, KeyEvent, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{CursorGrabMode, Fullscreen, Window, WindowId};

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(default)]
struct GameRuntimeConfig {
    game_title: String,
    version: String,
    window_width: u32,
    window_height: u32,
    fullscreen: bool,
    #[allow(dead_code)]
    vsync: bool,
    lock_cursor: bool,
    show_fps_overlay: bool,
}

impl Default for GameRuntimeConfig {
    fn default() -> Self {
        Self {
            game_title: String::new(),
            version: "1.0.0".to_string(),
            window_width: 1280,
            window_height: 720,
            fullscreen: false,
            vsync: true,
            lock_cursor: true,
            show_fps_overlay: false,
        }
    }
}

struct StandaloneGame {
    window: Option<Arc<Window>>,
    renderer: Option<VulkanRenderer>,
    egui_ctx: egui::Context,
    ctx: EngineContext,
    config: GameRuntimeConfig,
    plugins: PluginManager,
    physics: PhysicsWorld,
    blueprints: BlueprintLibrary,
    hud: Option<UiTree>,
    player_ctrl: PlayerController,
    remy_skel: Option<Skeleton>,
    remy_sm: Option<AnimStateMachine>,
    remy_clips: BTreeMap<String, AnimationClip>,
    remy_parts: Vec<(String, MeshData)>,
    remy_dir: Option<PathBuf>,
    _audio: Arc<LiveAudioMixer>,
    camera: Camera,
    keys: HashSet<KeyCode>,
    mouse_down: bool,
    last_mouse: Option<(f64, f64)>,
    last_frame: Instant,
    elapsed: f32,
}

impl StandaloneGame {
    fn resolve_remy_dir(base_dir: &Path) -> Option<PathBuf> {
        let candidates = [
            base_dir.join("assets/characters/remy"),
            PathBuf::from("assets/characters/remy"),
        ];
        candidates.into_iter().find(|p| p.join("Remy.glb").exists())
    }

    fn new(scene_path: PathBuf) -> Self {
        let base_dir = scene_path.parent().unwrap_or_else(|| Path::new(".")).to_path_buf();
        let config: GameRuntimeConfig = std::fs::read_to_string(base_dir.join("game.config.json"))
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();
        let ctx = EngineContext::new();
        let audio = LiveAudioMixer::start();
        let mixer = Arc::clone(&audio);
        ctx.hooks.add_action(core_hooks::PHYSICS_IMPACT, 10, "runtime_audio", move |_, _| {
            mixer.play_surface_impact(PhysicalSurfaceType::Wood);
        });

        let mut plugins = PluginManager::new();
        let _ = plugins.register(Box::new(PreRenderedBgPlugin::new()), &ctx);
        let _ = plugins.register(Box::new(SurvivalHorrorPlugin::default()), &ctx);

        let terrain = Terrain::new("RuntimeTerrain", 36, 36, 0.8);
        ctx.meshes.write().insert("terrain".into(), terrain.to_mesh());
        ctx.meshes.write().insert("stairs".into(), blockout_stairs(2.4, 1.8, 3.6, 7));

        // 1. Load Packaged Materials (game.materials.json)
        let mats_path = base_dir.join("game.materials.json");
        if let Ok(text) = std::fs::read_to_string(&mats_path) {
            if let Ok(mats) = serde_json::from_str::<Vec<Material>>(&text) {
                let mut lib = ctx.materials.write();
                for m in mats {
                    lib.insert(m);
                }
                ctx.logger.info("Runtime", format!("Loaded packaged materials from {}", mats_path.display()));
            }
        }

        // 1b. Load Packaged MetaSound Audio Patches if present (metasound_patches.json)
        let ms_path = base_dir.join("metasound_patches.json");
        if let Ok(raw) = std::fs::read_to_string(&ms_path) {
            if let Ok(patches) = serde_json::from_str::<Vec<engine_audio::MetaSoundPatch>>(&raw) {
                ctx.logger.info("Runtime", format!("Loaded {} packaged MetaSound audio patches", patches.len()));
            }
        }

        // 2. Load Packaged Scene (game.scene.json)
        let mut physics = PhysicsWorld::default();
        if let Ok(loaded) = World::load_from_file(&scene_path) {
            ctx.logger.info("Runtime", format!("Loaded packaged level '{}'", scene_path.display()));
            *ctx.world.write() = loaded;
        } else {
            ctx.logger.info("Runtime", "No game.scene.json found; launching default playable demo level");
            let mut w = ctx.world.write();
            let floor = w.spawn(Entity::new("Floor").with_mesh("terrain", "dirt"));
            physics.add_body(
                floor,
                Vec3::new(0.0, -0.5, 0.0),
                Quat::IDENTITY,
                &RigidBodyDesc {
                    kind: BodyKind::Static,
                    shape: ColliderShapeDesc::Box { half_extents: [30.0, 0.5, 30.0] },
                    ..Default::default()
                },
            );
            let crate_id = w.spawn(
                Entity::new("Crate")
                    .with_transform(Transform::from_xyz(0.0, 3.5, 0.0))
                    .with_mesh("cube", "wood"),
            );
            physics.add_body(crate_id, Vec3::new(0.0, 3.5, 0.0), Quat::IDENTITY, &RigidBodyDesc::default());
        }

        // Ensure static floor collider exists
        if let Some(floor) = ctx.world.read().find_by_name("Floor_Terrain").map(|e| e.id) {
            physics.add_body(
                floor,
                Vec3::new(0.0, -0.5, 0.0),
                Quat::IDENTITY,
                &RigidBodyDesc {
                    kind: BodyKind::Static,
                    shape: ColliderShapeDesc::Box { half_extents: [40.0, 0.5, 40.0] },
                    ..Default::default()
                },
            );
        }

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
                ctx.logger.info("Runtime", format!("Loaded & started {} Blueprint(s)", blueprints.graphs.len()));
            }
        }

        // 4. Load Packaged UMG HUD (game.ui.json)
        let mut hud = None;
        let ui_path = base_dir.join("game.ui.json");
        if let Ok(text) = std::fs::read_to_string(&ui_path) {
            if let Ok(tree) = serde_json::from_str::<UiTree>(&text) {
                ctx.logger.info("Runtime", format!("Loaded UMG HUD ({} widgets)", tree.widgets.len()));
                hud = Some(tree);
            }
        }

        // 5. Load Animated Remy Rig if Remy_Player is in the packaged scene
        let remy_dir = Self::resolve_remy_dir(&base_dir);
        let mut remy_skel = None;
        let mut remy_sm = None;
        let mut remy_clips = BTreeMap::new();
        let mut remy_parts = Vec::new();
        if let Some(ref rdir) = remy_dir {
            if ctx.world.read().find_by_name("Remy_Player").is_some() {
                if let Ok(bundle) = import_gltf(&rdir.join("Remy.glb")) {
                    if let Some(skel) = bundle.skeletons.into_iter().next() {
                        let mut sm = AnimStateMachine::new("Idle");
                        for mut clip in bundle.animations {
                            let cname = if clip.name.to_lowercase().contains("walk") {
                                "Walk".to_string()
                            } else if clip.name.to_lowercase().contains("idle") {
                                "Idle".to_string()
                            } else {
                                clip.name.clone()
                            };
                            clip.name = cname.clone();
                            sm.state_clips.insert(cname.clone(), cname.clone());
                            remy_clips.insert(cname, clip);
                        }
                        let mut meshes = ctx.meshes.write();
                        for md in bundle.meshes {
                            meshes.insert(md.name.clone(), md.clone());
                            remy_parts.push((md.name.clone(), md));
                        }
                        remy_skel = Some(skel);
                        remy_sm = Some(sm);
                    }
                }
            }
        }

        Self {
            window: None,
            renderer: None,
            egui_ctx: egui::Context::default(),
            ctx,
            config,
            plugins,
            physics,
            blueprints,
            hud,
            player_ctrl: PlayerController::default(),
            remy_skel,
            remy_sm,
            remy_clips,
            remy_parts,
            remy_dir,
            _audio: audio,
            camera: Camera::default(),
            keys: HashSet::new(),
            mouse_down: false,
            last_mouse: None,
            last_frame: Instant::now(),
            elapsed: 0.0,
        }
    }
}

impl ApplicationHandler for StandaloneGame {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_none() {
            let title = if self.config.game_title.trim().is_empty() {
                format!("{} — Standalone Vulkan 1.3 Game", self.ctx.world.read().level_name)
            } else {
                format!("{} v{}", self.config.game_title, self.config.version)
            };
            let mut attrs = Window::default_attributes()
                .with_title(title)
                .with_inner_size(LogicalSize::new(
                    self.config.window_width.max(640) as f64,
                    self.config.window_height.max(360) as f64,
                ));
            if self.config.fullscreen {
                attrs = attrs.with_fullscreen(Some(Fullscreen::Borderless(None)));
            }
            let win = Arc::new(event_loop.create_window(attrs).expect("create_window"));
            let s = win.inner_size();
            let mut renderer = VulkanRenderer::new(win.as_ref(), s.width, s.height)
                .expect("Failed to init Vulkan 1.3 Runtime");

            // Load Remy diffuse textures if present
            if let Some(ref rdir) = self.remy_dir {
                for (mat_name, fname) in [
                    ("remy_body", "Remy_Body_Diffuse.png"),
                    ("remy_bottoms", "Remy_Bottoms_Diffuse.png"),
                    ("remy_hair", "Remy_Hair_Diffuse.png"),
                    ("remy_shoes", "Remy_Shoes_Diffuse.png"),
                    ("remy_tops", "Remy_Tops_Diffuse.png"),
                ] {
                    let tp = rdir.join(fname);
                    if tp.exists() {
                        let _ = renderer.load_material_texture(mat_name, &tp);
                    }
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
        if let DeviceEvent::MouseMotion { delta: (dx, dy) } = event {
            self.player_ctrl.look(dx as f32, dy as f32);
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => {
                self.plugins.unload_all(&self.ctx);
                event_loop.exit();
            }
            WindowEvent::Resized(size) => {
                if let Some(r) = self.renderer.as_mut() {
                    let _ = r.resize(size.width, size.height);
                }
            }
            WindowEvent::KeyboardInput {
                event: KeyEvent { physical_key: PhysicalKey::Code(code), state, .. },
                ..
            } => {
                if state == ElementState::Pressed {
                    self.keys.insert(code);
                    let key_str = format!("{:?}", code);
                    let short = key_str.strip_prefix("Key").unwrap_or(&key_str);
                    self.blueprints.dispatch_hook(&format!("Input:{}", short), &self.ctx);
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
                    if code == KeyCode::Escape {
                        self.plugins.unload_all(&self.ctx);
                        event_loop.exit();
                    }
                } else {
                    self.keys.remove(&code);
                }
            }
            WindowEvent::MouseInput { state, button: MouseButton::Right, .. } => {
                self.mouse_down = state == ElementState::Pressed;
                if !self.mouse_down {
                    self.last_mouse = None;
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                if let Some((lx, ly)) = self.last_mouse {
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
                let dt = (now - self.last_frame).as_secs_f32().clamp(0.001, 0.05);
                self.last_frame = now;
                self.elapsed += dt;

                // 1. Update Playable Remy Character (or Free Camera if no Remy_Player)
                let fwd = (self.keys.contains(&KeyCode::KeyW) as i32 - self.keys.contains(&KeyCode::KeyS) as i32) as f32;
                let right = (self.keys.contains(&KeyCode::KeyD) as i32 - self.keys.contains(&KeyCode::KeyA) as i32) as f32;
                let remy_id = self.ctx.world.read().find_by_name("Remy_Player").map(|e| e.id);
                if let Some(rid) = remy_id {
                    // Live-sync BP_ThirdPersonCharacter exposed variables into PlayerController
                    if let Some(bp) = self.blueprints.graphs.get("BP_ThirdPersonCharacter") {
                        let get_f32 = |n: &str| {
                            bp.var_defs
                                .iter()
                                .find(|v| v.name == n)
                                .and_then(|v| v.default_value.as_f64())
                                .map(|v| v as f32)
                        };
                        if let Some(v) = get_f32("WalkSpeed") { self.player_ctrl.walk_speed = v.clamp(0.5, 30.0); }
                        if let Some(v) = get_f32("SprintMultiplier") { self.player_ctrl.sprint_multiplier = v.clamp(1.0, 5.0); }
                        if let Some(v) = get_f32("JumpVelocity") { self.player_ctrl.jump_speed = v.clamp(1.0, 25.0); }
                        if let Some(v) = get_f32("Gravity") { self.player_ctrl.gravity = v.clamp(-60.0, -1.0); }
                        if let Some(v) = get_f32("CameraDistance") { self.player_ctrl.cam_distance = v.clamp(2.0, 12.0); }
                    }
                    let inp = PlayerInput {
                        forward: fwd,
                        right,
                        sprint: self.keys.contains(&KeyCode::ShiftLeft),
                        jump: self.keys.contains(&KeyCode::Space),
                    };
                    let speed = self.player_ctrl.update(inp, dt, &mut self.camera);
                    // Resolve 3D capsule wall sliding & stair step-up against world obstacles
                    {
                        let obstacles = engine_gameplay::collision::CharacterCollider::gather_world_obstacles(
                            &self.ctx.world.read(),
                            &self.ctx.meshes.read(),
                        );
                        let col = engine_gameplay::collision::CharacterCollider::default()
                            .resolve(self.player_ctrl.position, &obstacles);
                        self.player_ctrl.position = col.position;
                        if col.grounded {
                            self.player_ctrl.grounded = true;
                            if self.player_ctrl.velocity_y < 0.0 {
                                self.player_ctrl.velocity_y = 0.0;
                            }
                        }
                    }
                    if let Some(e) = self.ctx.world.write().get_mut(rid) {
                        e.transform.position = self.player_ctrl.position;
                        e.transform.rotation = Quat::from_rotation_y(self.player_ctrl.yaw);
                    }
                    if let (Some(skel), Some(sm)) = (self.remy_skel.as_ref(), self.remy_sm.as_mut()) {
                        let target_state = if speed > 0.15 { "Walk" } else { "Idle" };
                        if self.remy_clips.contains_key(target_state) {
                            sm.current_state = target_state.into();
                        }
                        if let Some(clip) = self.remy_clips.get(&sm.current_state).or_else(|| self.remy_clips.values().next()) {
                            let norm_t = (self.elapsed / clip.duration.max(0.1)).fract();
                            let pose = sample_clip_normalized(Some(clip), norm_t, skel);
                            let skin_mats = skel.compute_skin_matrices(&pose);
                            let mut meshes = self.ctx.meshes.write();
                            for (mname, base_md) in &self.remy_parts {
                                meshes.insert(mname.clone(), apply_cpu_skinning(base_md, &skin_mats));
                            }
                            if let Some(r) = self.renderer.as_mut() {
                                for (mname, _) in &self.remy_parts {
                                    r.invalidate_mesh(mname);
                                }
                            }
                        }
                    }
                } else {
                    self.camera.fly_move(fwd, right, 0.0, dt * 8.0);
                }

                // 2. Step Physics, Blueprints & Plugins
                self.physics.step(&self.ctx, dt);
                self.blueprints.tick_all(dt, &self.ctx);
                self.plugins.update_all(&self.ctx, dt);

                // 3. Render Optional Live UMG HUD & FPS Overlay
                let (prims, ppp, tex_delta) = if let Some(win) = &self.window {
                    if self.hud.is_some() || self.config.show_fps_overlay {
                        let ppp = win.scale_factor() as f32;
                        let sz = win.inner_size();
                        let raw = egui::RawInput {
                            screen_rect: Some(egui::Rect::from_min_size(
                                egui::Pos2::ZERO,
                                egui::vec2(sz.width as f32 / ppp, sz.height as f32 / ppp),
                            )),
                            ..Default::default()
                        };
                        let fps = if dt > 0.0001 { (1.0 / dt).round() as u32 } else { 0 };
                        let show_fps = self.config.show_fps_overlay;
                        let hud_opt = &self.hud;
                        let out = self.egui_ctx.run(raw, |ui_ctx| {
                            let scr = ui_ctx.screen_rect();
                            if let Some(hud) = hud_opt {
                                egui::Area::new(egui::Id::new("runtime_umg_hud"))
                                    .fixed_pos(scr.min)
                                    .show(ui_ctx, |ui| {
                                        let p = ui.painter();
                                        for w in hud.widgets.values() {
                                            if !w.visible {
                                                continue;
                                            }
                                            let r = egui::Rect::from_min_size(
                                                egui::pos2(scr.left() + w.rect.x, scr.top() + w.rect.y),
                                                egui::vec2(w.rect.width, w.rect.height),
                                            );
                                            match &w.kind {
                                                WidgetKind::Panel { .. } => {
                                                    p.rect_filled(r, 4.0, egui::Color32::from_rgba_unmultiplied(18, 22, 30, 185));
                                                }
                                                WidgetKind::Text { content, font_size, color } => {
                                                    p.text(
                                                        r.left_center(),
                                                        egui::Align2::LEFT_CENTER,
                                                        content,
                                                        egui::FontId::proportional(*font_size),
                                                        egui::Color32::from_rgba_unmultiplied(
                                                            (color.r * 255.0) as u8,
                                                            (color.g * 255.0) as u8,
                                                            (color.b * 255.0) as u8,
                                                            (color.a * 255.0) as u8,
                                                        ),
                                                    );
                                                }
                                                _ => {}
                                            }
                                        }
                                    });
                            }
                            if show_fps {
                                egui::Area::new(egui::Id::new("runtime_fps_badge"))
                                    .fixed_pos(egui::pos2(scr.right() - 88.0, scr.top() + 10.0))
                                    .show(ui_ctx, |ui| {
                                        egui::Frame::none()
                                            .fill(egui::Color32::from_rgba_unmultiplied(10, 14, 20, 195))
                                            .inner_margin(egui::Margin::symmetric(8.0, 4.0))
                                            .rounding(egui::Rounding::same(4.0))
                                            .show(ui, |ui| {
                                                ui.colored_label(
                                                    egui::Color32::from_rgb(110, 235, 130),
                                                    egui::RichText::new(format!("{} FPS", fps)).monospace().strong().size(12.0),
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

                if let Some(r) = self.renderer.as_mut() {
                    if let Some(td) = tex_delta {
                        let _ = r.update_egui_textures(&td);
                    }
                    let _ = r.render_frame(&self.ctx, &self.camera, None, None, &prims, ppp, dt);
                }
                if let Some(w) = self.window.as_ref() {
                    w.request_redraw();
                }
            }
            _ => {}
        }
    }
}

fn main() {
    let scene_path = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| {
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
    let event_loop = EventLoop::new().expect("EventLoop::new");
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = StandaloneGame::new(scene_path);
    event_loop.run_app(&mut app).expect("run_app");
}
