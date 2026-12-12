//! Live Editor Console Command Executor & AI/MCP Queued Editor Action Dispatcher.

use crate::EditorApp;
use engine_gameplay::quest::{Quest, QuestObjective, QuestStatus};
use engine_render::view_mode::ViewportMode;
use engine_scripting::BlueprintNodeKind;
use engine_ui::{ShapeKind, UiColor, UiRect, Widget, WidgetKind};
use engine_world::geo_lidar::{import_geojson_city, sample_palermo_geojson, GeoOrigin};
use glam::Vec3;
use serde_json::json;
use std::path::Path;
use winit::window::CursorGrabMode;

impl EditorApp {
    pub(crate) fn execute_console_cmd(&mut self, raw: &str) {
        let cmd = raw.trim();
        if cmd.is_empty() {
            return;
        }
        self.ctx.logger.info("Cmd", format!("> {}", cmd));
        let lower = cmd.to_lowercase();
        if lower == "wireframe" {
            if let Some(r) = self.renderer.as_mut() {
                r.settings.view_mode = ViewportMode::Wireframe;
            }
        } else if lower == "lit" {
            if let Some(r) = self.renderer.as_mut() {
                r.settings.view_mode = ViewportMode::Lit;
            }
        } else if lower == "unlit" {
            if let Some(r) = self.renderer.as_mut() {
                r.settings.view_mode = ViewportMode::Unlit;
            }
        } else if lower == "palermo" {
            let _ = import_geojson_city(
                &sample_palermo_geojson(),
                GeoOrigin::palermo(),
                0.35,
                &self.ctx,
            );
        } else {
            self.ctx
                .hooks
                .do_action(cmd, "console_cmd", &json!({ "raw": cmd }));
        }
    }

    pub(crate) fn process_ai_editor_actions(&mut self) {
        let mut pending_pie_transition: Option<bool> = None;
        let mut deferred_vfx_labs: Vec<String> = Vec::new();
        {
            let Some(renderer) = self.renderer.as_mut() else {
                return;
            };
            for act in self.ai_coord.drain_editor_actions() {
                match act.get("action").and_then(|a| a.as_str()) {
                    Some(
                        action @ ("niagara_spawn_at_location"
                        | "niagara_set_user_param"
                        | "niagara_surface_impact"
                        | "vfx_command"),
                    ) => {
                        engine_render::niagara::commands::apply(
                            &mut self.niagara.vfx,
                            &self.ctx,
                            action,
                            &act,
                            &engine_render::niagara::commands::HostDefaults {
                                spawn_position: self.camera.target,
                                attachment_entity: "Remy_Player",
                                attachment_position: self.player_ctrl.position,
                            },
                        );
                    }
                    Some("vfx_register_generated") => {
                        if let Some(sys_val) = act.get("system") {
                            if let Ok(sys) = serde_json::from_value::<
                                engine_render::niagara::NiagaraSystemAsset,
                            >(sys_val.clone())
                            {
                                let sname = sys.name.clone();
                                self.niagara.vfx.library.insert(sname.clone(), sys);
                                self.active_niagara_system = sname.clone();
                                if act.get("spawn").and_then(|v| v.as_bool()).unwrap_or(false) {
                                    let loc = act
                                        .get("position")
                                        .and_then(|v| v.as_array())
                                        .filter(|a| a.len() >= 3)
                                        .map(|a| {
                                            Vec3::new(
                                                a[0].as_f64().unwrap_or(0.0) as f32,
                                                a[1].as_f64().unwrap_or(1.0) as f32,
                                                a[2].as_f64().unwrap_or(0.0) as f32,
                                            )
                                        })
                                        .unwrap_or(Vec3::new(0.0, 1.0, 0.0));
                                    let _ = self.niagara.vfx.spawn_system_at_location(
                                        &sname,
                                        loc,
                                        1.0,
                                        format!("{}_MCP", sname),
                                        None,
                                    );
                                }
                            }
                        }
                    }
                    Some("vfx_open_lab") => {
                        if let Some(lab) = act.get("lab").and_then(|v| v.as_str()) {
                            deferred_vfx_labs.push(lab.to_string());
                        }
                    }
                    Some("set_viewport_mode") => {
                        if let Some(m) = act.get("mode").and_then(|v| v.as_str()) {
                            renderer.settings.view_mode = match m.to_lowercase().as_str() {
                                "unlit" => ViewportMode::Unlit,
                                "wireframe" => ViewportMode::Wireframe,
                                "lightingonly" | "lighting" => ViewportMode::LightingOnly,
                                "normals" => ViewportMode::Normals,
                                "depth" => ViewportMode::Depth,
                                "gi" | "indirect" => ViewportMode::GiOnly,
                                "ao" | "ambientocclusion" => ViewportMode::AoOnly,
                                _ => ViewportMode::Lit,
                            };
                        }
                    }
                    Some("set_video_effects") => {
                        if let Some(update) =
                            act.get("effects").and_then(serde_json::Value::as_object)
                        {
                            let effects = &mut self.engine_settings.video_effects;
                            for (name, setting) in [
                                ("vertex_snap_grid", &mut effects.vertex_snap_grid),
                                ("color_levels", &mut effects.color_levels),
                                ("crt_scanlines", &mut effects.crt_scanlines),
                            ] {
                                if let Some(value) =
                                    update.get(name).and_then(serde_json::Value::as_f64)
                                {
                                    *setting = value as f32;
                                }
                            }
                            renderer.settings.apply_video_effects(effects);
                        }
                    }
                    Some("add_point_light") => {
                        let p = act.get("position").and_then(|v| v.as_array());
                        let c = act.get("color").and_then(|v| v.as_array());
                        let pos = p
                            .filter(|a| a.len() >= 3)
                            .map(|a| {
                                Vec3::new(
                                    a[0].as_f64().unwrap_or(0.0) as f32,
                                    a[1].as_f64().unwrap_or(4.0) as f32,
                                    a[2].as_f64().unwrap_or(2.0) as f32,
                                )
                            })
                            .unwrap_or(Vec3::new(0.0, 4.0, 2.0));
                        let col = c
                            .filter(|a| a.len() >= 3)
                            .map(|a| {
                                [
                                    a[0].as_f64().unwrap_or(1.0) as f32,
                                    a[1].as_f64().unwrap_or(0.85) as f32,
                                    a[2].as_f64().unwrap_or(0.65) as f32,
                                ]
                            })
                            .unwrap_or([1.0, 0.85, 0.65]);
                        let intensity =
                            act.get("intensity").and_then(|v| v.as_f64()).unwrap_or(4.0) as f32;
                        let radius =
                            act.get("radius").and_then(|v| v.as_f64()).unwrap_or(18.0) as f32;
                        renderer
                            .gi
                            .point_lights
                            .push(engine_render::gi::PointLight {
                                position: pos,
                                color: col,
                                intensity,
                                radius,
                            });
                    }
                    Some("capture_screenshot") => {
                        let path = act
                            .get("path")
                            .and_then(|v| v.as_str())
                            .unwrap_or("screenshots/ai_view.png");
                        if let Err(error) =
                            renderer.request_screenshot_png(&self.ctx, Path::new(path))
                        {
                            self.ctx
                                .logger
                                .error("Screenshot", format!("Could not queue {path}: {error}"));
                        }
                    }
                    Some("set_prerendered_mode") => {
                        let en = act.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true);
                        self.re_fixed_camera_mode = en;
                        renderer.prerendered_mode = en;
                    }
                    Some("set_gi_settings") => {
                        if let Some(q) = act.get("quality").and_then(|v| v.as_str()) {
                            renderer.settings.gi_quality = match q.to_lowercase().as_str() {
                                "low" => engine_render::gi::GiQuality::Low,
                                "medium" => engine_render::gi::GiQuality::Medium,
                                "ultra" => engine_render::gi::GiQuality::Ultra,
                                _ => engine_render::gi::GiQuality::High,
                            };
                        }
                        if act.get("sun_yaw").is_some() || act.get("sun_pitch").is_some() {
                            let yaw =
                                act.get("sun_yaw").and_then(|v| v.as_f64()).unwrap_or(0.6) as f32;
                            let pitch = act
                                .get("sun_pitch")
                                .and_then(|v| v.as_f64())
                                .unwrap_or(-0.7) as f32;
                            let rot = glam::Quat::from_euler(glam::EulerRot::YXZ, yaw, pitch, 0.0);
                            let fwd = rot * -Vec3::Z;
                            renderer.settings.sun_direction = (-fwd).normalize_or_zero();
                            for ent in self.ctx.world.write().entities.values_mut() {
                                if ent
                                    .light
                                    .as_ref()
                                    .map(|l| l.kind == engine_core::world::LightKind::Directional)
                                    .unwrap_or(false)
                                {
                                    ent.transform.rotation = rot;
                                }
                            }
                        }
                        if let Some(v) = act.get("bounce_intensity").and_then(|v| v.as_f64()) {
                            renderer.settings.gi_bounce_strength = (v as f32).clamp(0.0, 2.5);
                        }
                        if let Some(v) = act.get("exposure").and_then(|v| v.as_f64()) {
                            renderer.settings.exposure = (v as f32).clamp(0.2, 3.0);
                        }
                        if let Some(v) = act.get("ao_strength").and_then(|v| v.as_f64()) {
                            renderer.settings.gi_ao_strength = (v as f32).clamp(0.0, 2.0);
                        }
                    }
                    Some("set_camera") => {
                        if let Some(arr) = act.get("position").and_then(|v| v.as_array()) {
                            if arr.len() >= 3 {
                                self.camera.position = Vec3::new(
                                    arr[0].as_f64().unwrap_or(self.camera.position.x as f64) as f32,
                                    arr[1].as_f64().unwrap_or(self.camera.position.y as f64) as f32,
                                    arr[2].as_f64().unwrap_or(self.camera.position.z as f64) as f32,
                                );
                            }
                        }
                        if let Some(arr) = act.get("target").and_then(|v| v.as_array()) {
                            if arr.len() >= 3 {
                                self.camera.target = Vec3::new(
                                    arr[0].as_f64().unwrap_or(self.camera.target.x as f64) as f32,
                                    arr[1].as_f64().unwrap_or(self.camera.target.y as f64) as f32,
                                    arr[2].as_f64().unwrap_or(self.camera.target.z as f64) as f32,
                                );
                            }
                        }
                        if let Some(fov) = act.get("fov").and_then(|v| v.as_f64()) {
                            self.camera.fov_degrees = (fov as f32).clamp(20.0, 120.0);
                        }
                    }
                    Some("pie_control") => {
                        if let Some(p) = act.get("playing").and_then(|v| v.as_bool()) {
                            self.playing = p;
                        }
                        if let Some(pie) = act.get("pie_active").and_then(|v| v.as_bool()) {
                            let was_pie = self.pie_active;
                            self.pie_active = pie;
                            self.show_hud_overlay = pie;
                            if pie && !was_pie {
                                pending_pie_transition = Some(true);
                            } else if !pie {
                                // Release mouse cleanly if stopped via MCP
                                if let Some(win) = self.window.as_ref() {
                                    let _ = win.set_cursor_grab(CursorGrabMode::None);
                                    win.set_cursor_visible(true);
                                }
                                self.pie_mouse_captured = false;
                                if was_pie {
                                    pending_pie_transition = Some(false);
                                }
                            }
                        }
                    }
                    Some("camera_shake") => {
                        let intensity =
                            act.get("intensity").and_then(|v| v.as_f64()).unwrap_or(0.2) as f32;
                        self.camera.shake_intensity = self.camera.shake_intensity.max(intensity);
                    }
                    Some("quest_event") => {
                        let key = act.get("event_key").and_then(|v| v.as_str()).unwrap_or("");
                        let amt = act.get("amount").and_then(|v| v.as_u64()).unwrap_or(1) as u32;
                        self.quests.notify_event(key, amt, &self.ctx);
                    }
                    Some("bp_physics_impulse") => {
                        let ename = act.get("entity").and_then(|v| v.as_str()).unwrap_or("");
                        if let Some(arr) = act.get("impulse").and_then(|v| v.as_array()) {
                            let imp = Vec3::new(
                                arr.first().and_then(|v| v.as_f64()).unwrap_or(0.0) as f32,
                                arr.get(1).and_then(|v| v.as_f64()).unwrap_or(0.0) as f32,
                                arr.get(2).and_then(|v| v.as_f64()).unwrap_or(0.0) as f32,
                            );
                            if let Some(eid) =
                                self.ctx.world.read().find_by_name(ename).map(|e| e.id)
                            {
                                self.physics.apply_impulse(eid, imp);
                            }
                        }
                    }
                    Some("bp_play_animation") => {
                        let st = act.get("state").and_then(|v| v.as_str()).unwrap_or("Idle");
                        self.mannequin_sm.current_state = st.to_string();
                    }
                    Some("bp_ai_move_to") => {
                        let ename = act
                            .get("entity")
                            .and_then(|v| v.as_str())
                            .unwrap_or("NPC_Guard_01");
                        if let Some(arr) = act.get("destination").and_then(|v| v.as_array()) {
                            let dest = Vec3::new(
                                arr.first().and_then(|v| v.as_f64()).unwrap_or(0.0) as f32,
                                arr.get(1).and_then(|v| v.as_f64()).unwrap_or(0.0) as f32,
                                arr.get(2).and_then(|v| v.as_f64()).unwrap_or(0.0) as f32,
                            );
                            let start = self
                                .ctx
                                .world
                                .read()
                                .find_by_name(ename)
                                .map(|e| e.transform.position)
                                .unwrap_or(Vec3::ZERO);
                            self.npc_agent.set_destination(start, dest, &self.nav_grid);
                        }
                    }
                    Some("bp_ui_set_text") => {
                        let wname = act.get("widget").and_then(|v| v.as_str()).unwrap_or("");
                        let txt = act.get("text").and_then(|v| v.as_str()).unwrap_or("");
                        for tree in self.ui_widgets.values_mut() {
                            for w in tree.widgets.values_mut() {
                                if w.name == wname {
                                    match &mut w.kind {
                                        WidgetKind::Text { content, .. } => {
                                            *content = txt.to_string()
                                        }
                                        WidgetKind::Button { label, .. } => {
                                            *label = txt.to_string()
                                        }
                                        _ => {}
                                    }
                                }
                            }
                        }
                    }
                    Some("add_blueprint_node") => {
                        let title = act
                            .get("title")
                            .and_then(|v| v.as_str())
                            .unwrap_or("AI Node");
                        let kind_s = act
                            .get("kind")
                            .and_then(|v| v.as_str())
                            .unwrap_or("PrintLog");
                        let target = act.get("target").and_then(|v| v.as_str()).unwrap_or("AI");
                        let val = act.get("value").and_then(|v| v.as_f64()).unwrap_or(30.0) as f32;
                        let kind = match kind_s {
                            "RotateEntityYaw" => BlueprintNodeKind::RotateEntityYaw {
                                entity_name: target.into(),
                                degrees_per_sec: val,
                            },
                            "FireHook" => BlueprintNodeKind::FireHook {
                                hook_name: target.into(),
                                payload: json!({}),
                            },
                            _ => BlueprintNodeKind::PrintLog {
                                message: target.into(),
                            },
                        };
                        let mut lib = self.blueprints.write();
                        if let Some(g) = lib.graphs.get_mut(&self.active_blueprint_name) {
                            let x = 80.0 + (g.nodes.len() as f32 * 40.0) % 400.0;
                            g.add_node(title, [x, 120.0], kind);
                        }
                    }
                    Some("create_quest") => {
                        let id = act.get("id").and_then(|v| v.as_str()).unwrap_or("ai_quest");
                        let title = act
                            .get("title")
                            .and_then(|v| v.as_str())
                            .unwrap_or("AI Mission");
                        let summary = act
                            .get("summary")
                            .and_then(|v| v.as_str())
                            .unwrap_or("Created by AI agent");
                        let obj = act
                            .get("objective")
                            .and_then(|v| v.as_str())
                            .unwrap_or("Complete objective");
                        let trig = act
                            .get("trigger_event")
                            .and_then(|v| v.as_str())
                            .unwrap_or("custom");
                        self.quests.register(Quest {
                            id: id.into(),
                            title: title.into(),
                            summary: summary.into(),
                            status: QuestStatus::Active,
                            objectives: vec![QuestObjective {
                                id: format!("{}_obj", id),
                                description: obj.into(),
                                trigger_event: trig.into(),
                                target_count: 1,
                                current_count: 0,
                                optional: false,
                            }],
                            on_complete_hook: None,
                            rewards: json!({}),
                        });
                    }
                    Some("add_ui_widget") => {
                        let wname = act
                            .get("name")
                            .and_then(|v| v.as_str())
                            .unwrap_or("AI_Widget");
                        let wkind = act.get("kind").and_then(|v| v.as_str()).unwrap_or("Text");
                        let text = act.get("text").and_then(|v| v.as_str()).unwrap_or("AI HUD");
                        let x = act.get("x").and_then(|v| v.as_f64()).unwrap_or(24.0) as f32;
                        let y = act.get("y").and_then(|v| v.as_f64()).unwrap_or(140.0) as f32;
                        if let Some(tree) = self.ui_widgets.get_mut(&self.active_widget_name) {
                            if let Some(&root) = tree.roots.first() {
                                let kind = match wkind {
                                    "Circle" => WidgetKind::Shape {
                                        kind: ShapeKind::Circle { radius: 24.0 },
                                        fill: UiColor::rgba(0.1, 0.7, 0.9, 0.5),
                                        stroke: UiColor::WHITE,
                                        stroke_width: 2.0,
                                    },
                                    "ProgressBar" => WidgetKind::ProgressBar {
                                        value: 65.0,
                                        min: 0.0,
                                        max: 100.0,
                                        fill_color: UiColor::rgba(0.2, 0.7, 1.0, 1.0),
                                        show_label: true,
                                    },
                                    _ => WidgetKind::Text {
                                        content: text.into(),
                                        font_size: 14.0,
                                        color: UiColor::WHITE,
                                    },
                                };
                                tree.add_child(
                                    root,
                                    Widget::new(
                                        wname,
                                        kind,
                                        UiRect {
                                            x,
                                            y,
                                            width: 180.0,
                                            height: 24.0,
                                        },
                                    ),
                                );
                                self.show_hud_overlay = true;
                            }
                        }
                    }
                    Some("audio_play_patch") => {
                        let pname = act
                            .get("patch")
                            .and_then(|v| v.as_str())
                            .unwrap_or("MS_SciFi_Laser");
                        let pitch = act.get("pitch").and_then(|v| v.as_f64()).unwrap_or(1.0) as f32;
                        let gain = act.get("gain").and_then(|v| v.as_f64()).unwrap_or(1.0) as f32;
                        let empty = std::collections::HashMap::new();
                        if let Some(p) = self
                            .metasound_state
                            .graph
                            .patches
                            .iter()
                            .find(|p| p.name == pname)
                        {
                            if let Some(arr) = act.get("position").and_then(|v| v.as_array()) {
                                if arr.len() >= 3 {
                                    let pos = Vec3::new(
                                        arr[0].as_f64().unwrap_or(0.0) as f32,
                                        arr[1].as_f64().unwrap_or(0.0) as f32,
                                        arr[2].as_f64().unwrap_or(0.0) as f32,
                                    );
                                    let sp = engine_audio::SpatialParams {
                                        position: pos,
                                        ..Default::default()
                                    };
                                    let _ = self.audio_mixer.play_patch_spatial(
                                        p,
                                        &empty,
                                        &self.metasound_state.middleware.spatial,
                                        &sp,
                                    );
                                    continue;
                                }
                            }
                            let _ = self
                                .audio_mixer
                                .play_patch_pitched(p, &empty, gain, gain, pitch);
                        }
                    }
                    Some("audio_set_bus") => {
                        let bstr = act.get("bus").and_then(|v| v.as_str()).unwrap_or("SFX");
                        let bus = match bstr.to_lowercase().as_str() {
                            "master" => engine_audio::AudioBus::Master,
                            "music" => engine_audio::AudioBus::Music,
                            "ambient" => engine_audio::AudioBus::Ambient,
                            "ui" => engine_audio::AudioBus::Ui,
                            "voice" => engine_audio::AudioBus::Voice,
                            _ => engine_audio::AudioBus::Sfx,
                        };
                        let cur = self.audio_mixer.get_bus(bus);
                        let gain = act
                            .get("gain")
                            .and_then(|v| v.as_f64())
                            .map(|v| v as f32)
                            .unwrap_or(cur.gain);
                        let muted = act
                            .get("muted")
                            .and_then(|v| v.as_bool())
                            .unwrap_or(cur.muted);
                        self.audio_mixer.set_bus(bus, gain, muted);
                        if let Some(solo) = act.get("solo").and_then(|v| v.as_bool()) {
                            self.audio_mixer.set_bus_solo(bus, solo);
                        }
                        if act.get("low_db").is_some()
                            || act.get("mid_db").is_some()
                            || act.get("high_db").is_some()
                        {
                            let eq = engine_audio::BusEq {
                                low_db: act
                                    .get("low_db")
                                    .and_then(|v| v.as_f64())
                                    .map(|v| v as f32)
                                    .unwrap_or(cur.eq.low_db),
                                mid_db: act
                                    .get("mid_db")
                                    .and_then(|v| v.as_f64())
                                    .map(|v| v as f32)
                                    .unwrap_or(cur.eq.mid_db),
                                high_db: act
                                    .get("high_db")
                                    .and_then(|v| v.as_f64())
                                    .map(|v| v as f32)
                                    .unwrap_or(cur.eq.high_db),
                            };
                            self.audio_mixer.set_bus_eq(bus, eq);
                        }
                    }
                    Some("audio_set_snapshot") => {
                        let pr = act
                            .get("preset")
                            .and_then(|v| v.as_str())
                            .unwrap_or("Default");
                        let preset = match pr.to_lowercase().as_str() {
                            "combat" => engine_audio::SnapshotPreset::Combat,
                            "stealth" => engine_audio::SnapshotPreset::Stealth,
                            "underwater" => engine_audio::SnapshotPreset::Underwater,
                            "cathedral" => engine_audio::SnapshotPreset::Cathedral,
                            "pause" | "pausemenu" => engine_audio::SnapshotPreset::PauseMenu,
                            _ => engine_audio::SnapshotPreset::Default,
                        };
                        self.audio_mixer.set_snapshot(preset);
                    }
                    Some("audio_set_music_state") => {
                        if let Some(bpm) = act.get("bpm").and_then(|v| v.as_f64()) {
                            self.metasound_state.middleware.music.clock.bpm =
                                (bpm as f32).clamp(40.0, 240.0);
                        }
                        if let Some(st) = act.get("state").and_then(|v| v.as_str()) {
                            let ms = match st.to_lowercase().as_str() {
                                "tension" => engine_audio::MusicState::Tension,
                                "combat" => engine_audio::MusicState::Combat,
                                "boss" => engine_audio::MusicState::Boss,
                                _ => engine_audio::MusicState::Explore,
                            };
                            self.metasound_state.middleware.music.request_state(ms);
                        }
                    }
                    Some("set_post_process") => {
                        if let Some(enabled) = act.get("fxaa_enabled").and_then(|v| v.as_bool()) {
                            use engine_core::settings::RasterAa;
                            renderer.post_process.fxaa_enabled = enabled;
                            if enabled {
                                renderer.settings.raster_aa = RasterAa::Fxaa;
                            } else if renderer.settings.raster_aa == RasterAa::Fxaa {
                                renderer.settings.raster_aa = RasterAa::Native;
                            }
                        }
                        if let Some(v) = act.get("bloom_threshold").and_then(|v| v.as_f64()) {
                            renderer.post_process.bloom_threshold = v as f32;
                        }
                        if let Some(v) = act.get("bloom_intensity").and_then(|v| v.as_f64()) {
                            renderer.post_process.bloom_intensity = v as f32;
                            renderer.settings.bloom_intensity = v as f32;
                        }
                        if let Some(v) = act.get("ssao_strength").and_then(|v| v.as_f64()) {
                            renderer.post_process.ssao_strength = v as f32;
                            renderer.settings.gi_ao_strength = v as f32;
                        }
                        if let Some(v) = act.get("exposure").and_then(|v| v.as_f64()) {
                            renderer.post_process.exposure = v as f32;
                            renderer.settings.exposure = v as f32;
                        }
                        if let Some(v) = act.get("saturation").and_then(|v| v.as_f64()) {
                            renderer.post_process.saturation = v as f32;
                            renderer.settings.saturation = v as f32;
                        }
                        if let Some(v) = act.get("vignette").and_then(|v| v.as_f64()) {
                            renderer.post_process.vignette = v as f32;
                            renderer.settings.vignette = v as f32;
                        }
                    }
                    Some("set_material_textures") => {
                        let mname = act
                            .get("material")
                            .and_then(|v| v.as_str())
                            .unwrap_or("default");
                        let alb = act
                            .get("albedo_texture")
                            .and_then(|v| v.as_str())
                            .map(Path::new);
                        let norm = act
                            .get("normal_texture")
                            .and_then(|v| v.as_str())
                            .map(Path::new);
                        let mr = act
                            .get("metallic_roughness_texture")
                            .and_then(|v| v.as_str())
                            .map(Path::new);
                        let em = act
                            .get("emissive_texture")
                            .and_then(|v| v.as_str())
                            .map(Path::new);
                        let _ = renderer.load_material_pbr_maps(mname, alb, norm, mr, em);
                    }
                    Some("physics_explode") => {
                        let pos = act
                            .get("position")
                            .and_then(|v| v.as_array())
                            .filter(|a| a.len() >= 3)
                            .map(|a| {
                                Vec3::new(
                                    a[0].as_f64().unwrap_or(0.0) as f32,
                                    a[1].as_f64().unwrap_or(1.0) as f32,
                                    a[2].as_f64().unwrap_or(0.0) as f32,
                                )
                            })
                            .unwrap_or(Vec3::new(0.0, 1.0, 0.0));
                        let radius =
                            act.get("radius").and_then(|v| v.as_f64()).unwrap_or(8.0) as f32;
                        let force =
                            act.get("force").and_then(|v| v.as_f64()).unwrap_or(35.0) as f32;
                        self.physics
                            .apply_radial_explosion(pos, radius, force, 0.4, &self.ctx);
                        let exp = engine_audio::MetaSoundPatch::preset_explosion();
                        let _ = self.audio_mixer.play_patch(
                            &exp,
                            &std::collections::HashMap::new(),
                            0.9,
                            0.9,
                        );
                    }
                    Some("terrain_sculpt") => {
                        let bstr = act.get("brush").and_then(|v| v.as_str()).unwrap_or("Raise");
                        let x = act.get("x").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
                        let z = act.get("z").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
                        let radius =
                            act.get("radius").and_then(|v| v.as_f64()).unwrap_or(4.5) as f32;
                        let strength =
                            act.get("strength").and_then(|v| v.as_f64()).unwrap_or(1.0) as f32;
                        let brush = match bstr.to_lowercase().as_str() {
                            "lower" => engine_world::terrain::TerrainBrush::Lower,
                            "flatten" => {
                                engine_world::terrain::TerrainBrush::Flatten { target_height: 0 }
                            }
                            "smooth" => engine_world::terrain::TerrainBrush::Smooth,
                            _ => engine_world::terrain::TerrainBrush::Raise,
                        };
                        self.terrain.apply_brush(brush, x, z, radius, strength);
                        self.ctx
                            .insert_mutable_mesh("terrain", self.terrain.to_mesh());
                        renderer.invalidate_mesh("terrain");
                    }
                    Some("sequencer_play") => {
                        let play = act.get("playing").and_then(|v| v.as_bool()).unwrap_or(true);
                        self.sequencer.playing = play;
                    }
                    Some("locomotion_control") => {
                        let op = act.get("op").and_then(|v| v.as_str()).unwrap_or("");
                        match op {
                            "debugger" => {
                                let win =
                                    act.get("window").and_then(|v| v.as_bool()).unwrap_or(true);
                                let ov =
                                    act.get("overlay").and_then(|v| v.as_bool()).unwrap_or(true);
                                self.character_debug.show_window = win;
                                self.character_debug.overlay_enabled = ov;
                            }
                            "jump" => {
                                self.player_ctrl.velocity_y = act
                                    .get("velocity_y")
                                    .and_then(|v| v.as_f64())
                                    .map(|v| v as f32)
                                    .unwrap_or(self.player_ctrl.jump_speed);
                                self.player_ctrl.grounded = false;
                                self.player_ctrl.jump_state =
                                engine_gameplay::player_controller::JumpLifecycleState::Ascending;
                                self.mannequin_sm.transition_to("Jump", 0.08, 0.0);
                            }
                            "teleport" => {
                                if let Some(arr) = act
                                    .get("position")
                                    .and_then(|v| v.as_array())
                                    .filter(|a| a.len() >= 3)
                                {
                                    let p = Vec3::new(
                                        arr[0].as_f64().unwrap_or(0.0) as f32,
                                        arr[1].as_f64().unwrap_or(0.0) as f32,
                                        arr[2].as_f64().unwrap_or(0.0) as f32,
                                    );
                                    self.player_ctrl.position = p;
                                }
                                if let Some(yaw) = act.get("yaw").and_then(|v| v.as_f64()) {
                                    self.player_ctrl.yaw = yaw as f32;
                                }
                            }
                            "equip_nearest_weapon" => {
                                let p_pos = self.player_ctrl.position;
                                let found = {
                                    let w = self.ctx.world.read();
                                    w.entities
                                        .values()
                                        .filter(|e| {
                                            e.active
                                                && (e.tags.contains("WeaponPickup")
                                                    || e.tags.contains("Weapon"))
                                        })
                                        .min_by(|a, b| {
                                            a.transform
                                                .position
                                                .distance(p_pos)
                                                .partial_cmp(&b.transform.position.distance(p_pos))
                                                .unwrap_or(std::cmp::Ordering::Equal)
                                        })
                                        .map(|e| (e.id, e.name.clone(), e.transform))
                                };
                                if let Some((target_eid, ename, tf)) = found {
                                    let _ = self.physics.suspend_body(
                                        target_eid,
                                        tf.position,
                                        tf.rotation,
                                    );
                                    let bound_id = self
                                        .action_rpg
                                        .world_item_bindings
                                        .get(&target_eid)
                                        .cloned()
                                        .or_else(|| {
                                            self.ctx
                                                .world
                                                .read()
                                                .get(target_eid)
                                                .and_then(|e| e.components.get("ItemDefinitionId"))
                                                .and_then(|v| v.as_str())
                                                .map(String::from)
                                        });
                                    let wpn_asset = if let Some(idef) = bound_id
                                        .as_ref()
                                        .and_then(|id| self.action_rpg.item_defs.get(id))
                                        .cloned()
                                    {
                                        self.action_rpg.equipped_item_def_id =
                                            Some(idef.id.clone());
                                        idef.melee_weapon_profile.unwrap_or_else(|| {
                                        engine_gameplay::advanced_combat::MeleeWeaponAsset::preset_two_handed_instrument_weapon(
                                            &idef.id,
                                            &idef.name,
                                        )
                                    })
                                    } else {
                                        engine_gameplay::advanced_combat::MeleeWeaponAsset::preset_two_handed_instrument_weapon(
                                        &ename,
                                        &ename,
                                    )
                                    };
                                    if let Some(ge) = self.ctx.world.write().get_mut(target_eid) {
                                        ge.tags.remove("WeaponPickup");
                                        ge.tags.remove("Interactable");
                                        ge.active = true;
                                    }
                                    self.action_rpg.equipped_item_entity_id = Some(target_eid);
                                    self.action_rpg.combat_ctrl.weapon_in_inventory =
                                        Some(wpn_asset.clone());
                                    self.action_rpg.combat_ctrl.weapon_drawn_in_hand = true;
                                    self.action_rpg
                                        .player_combatant
                                        .equip_melee_weapon(wpn_asset);
                                    self.action_rpg.weapon_equipped = true;
                                }
                            }
                            "attack" => {
                                self.pie_lmb_attack_queued = true;
                            }
                            "enter_nearest_vehicle" => {
                                let p_pos = self.player_ctrl.position;
                                let found = {
                                    let w = self.ctx.world.read();
                                    w.entities
                                        .values()
                                        .filter(|e| {
                                            e.active
                                                && (e.class_name == "VehicleActor"
                                                    || e.tags.contains("Vehicle"))
                                        })
                                        .min_by(|a, b| {
                                            a.transform
                                                .position
                                                .distance(p_pos)
                                                .partial_cmp(&b.transform.position.distance(p_pos))
                                                .unwrap_or(std::cmp::Ordering::Equal)
                                        })
                                        .map(|e| {
                                            let fwd = e.transform.rotation * Vec3::Z;
                                            (
                                                e.id,
                                                e.name.clone(),
                                                e.transform.position,
                                                e.transform.rotation,
                                                fwd.x.atan2(fwd.z),
                                            )
                                        })
                                };
                                if let Some((vid, vname, vpos, vrot, vyaw)) = found {
                                    let _ = self.physics.begin_kinematic_control(vid, vpos, vrot);
                                    let vkind = engine_gameplay::vehicle::VehicleKind::Sedan;
                                    self.action_rpg.active_vehicle_spec =
                                        engine_gameplay::vehicle::VehicleSpec::preset(vkind);
                                    self.action_rpg.active_vehicle_asset =
                                        engine_gameplay::vehicle::VehicleAsset::from_preset(
                                            "pie_car", vkind,
                                        );
                                    self.action_rpg.set_active_vehicle_camera_preset(vkind);
                                    self.action_rpg.active_vehicle_state =
                                        engine_gameplay::vehicle::VehicleState {
                                            position: vpos.to_array(),
                                            yaw: vyaw,
                                            occupied: true,
                                            ..Default::default()
                                        };
                                    self.action_rpg.active_vehicle_id = Some(vid);
                                    self.action_rpg.vehicle_cam_idx =
                                        act.get("cam_idx").and_then(|v| v.as_u64()).unwrap_or(0)
                                            as usize;
                                    self.action_rpg.hud_mode =
                                        engine_ui::contextual_ui::HudContextMode::InVehicle;
                                    self.action_rpg.vehicle_hud.vehicle_name = vname;
                                    let seat_local = self
                                        .action_rpg
                                        .active_vehicle_asset
                                        .driver_seat()
                                        .map(|s| Vec3::from_array(s.local_pos))
                                        .unwrap_or(Vec3::new(-0.36, 0.62, 0.12));
                                    self.character_debug.vehicle_ctrl.begin_enter(
                                        vid,
                                        vkind,
                                        seat_local,
                                        p_pos,
                                        self.player_ctrl.yaw,
                                        vpos,
                                        vrot,
                                    );
                                }
                            }
                            "steer" => {
                                let ang =
                                    act.get("angle").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
                                self.action_rpg.active_vehicle_state.steer_angle =
                                    ang.clamp(-0.65, 0.65);
                                if let Some(ci) = act.get("cam_idx").and_then(|v| v.as_u64()) {
                                    self.action_rpg.vehicle_cam_idx = ci as usize;
                                }
                            }
                            "exit_vehicle" => {
                                if let Some(vid) = self.action_rpg.active_vehicle_id.take() {
                                    let vpos = Vec3::from_array(
                                        self.action_rpg.active_vehicle_state.position,
                                    );
                                    self.physics.end_kinematic_control(vid, Vec3::ZERO);
                                    let _ = engine_gameplay::vehicle_hierarchy::set_world_vehicle_driver_door_open(
                                    &mut self.ctx.world.write(),
                                    vid,
                                    false,
                                );
                                    self.character_debug.vehicle_ctrl.force_reset();
                                    self.character_debug.last_vehicle_pose_targets = None;
                                    self.player_ctrl.position = vpos + Vec3::new(-1.65, 0.05, 0.15);
                                    self.action_rpg.hud_mode =
                                        engine_ui::contextual_ui::HudContextMode::OnFoot;
                                }
                            }
                            "ragdoll" => {
                                match act
                                    .get("mode")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("partial")
                                {
                                    "knockdown" => {
                                        self.character_debug.ragdoll.activate_full_ragdoll(
                                            engine_physics::ragdoll::RagdollNodeId::Spine,
                                            Vec3::new(0.0, 22.0, -90.0),
                                            true,
                                            1.0 / 60.0,
                                        );
                                    }
                                    "reset" => {
                                        self.character_debug.ragdoll.state =
                                            engine_physics::ragdoll::RagdollState::Inactive;
                                        self.character_debug.ragdoll.global_blend = 0.0;
                                    }
                                    _ => {
                                        self.character_debug.ragdoll.activate_partial_limb_impact(
                                            engine_physics::ragdoll::RagdollNodeId::LeftElbow,
                                            Vec3::new(-42.0, 14.0, -35.0),
                                            0.80,
                                            1.0 / 60.0,
                                        );
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                    Some("project_save") => {
                        // Defer save cleanly after releasing `renderer` borrow via toast + log
                        self.ctx
                            .logger
                            .info("AI-MCP", "Project save queued via MCP");
                        let saved = self.current_project.saved_dir();
                        let _ = std::fs::create_dir_all(&saved);
                        let _ = self
                            .ctx
                            .world
                            .read()
                            .save_to_file(&self.current_project.scene_path());
                        let _ = self.current_project.save_manifest();
                    }
                    Some("m50_studio_control") => {
                        if let Some(tab_str) = act.get("tab").and_then(|v| v.as_str()) {
                            let asset = act
                                .get("asset")
                                .and_then(|v| v.as_str())
                                .unwrap_or("WBP_ActionHUD")
                                .to_string();
                            let tab = match tab_str {
                                "level" => crate::app::editor_tabs::EditorTab::Level,
                                "ui_designer" => {
                                    crate::app::editor_tabs::EditorTab::WidgetBlueprint(asset)
                                }
                                "dialogue_editor" => {
                                    crate::app::editor_tabs::EditorTab::DialogueEditor(asset)
                                }
                                "quest_editor" => {
                                    crate::app::editor_tabs::EditorTab::QuestEditor(asset)
                                }
                                "npc_studio" => {
                                    crate::app::editor_tabs::EditorTab::NpcAndTargetingEditor
                                }
                                "behavior_tree" => crate::app::editor_tabs::EditorTab::BehaviorTree,
                                "blueprint" => crate::app::editor_tabs::EditorTab::Blueprint(asset),
                                _ => crate::app::editor_tabs::EditorTab::Level,
                            };
                            match &tab {
                                crate::app::editor_tabs::EditorTab::Blueprint(name) => {
                                    self.active_blueprint_name = name.clone();
                                }
                                crate::app::editor_tabs::EditorTab::WidgetBlueprint(name) => {
                                    self.active_widget_name = name.clone();
                                }
                                _ => {}
                            }
                            if !self.open_tabs.contains(&tab) {
                                self.open_tabs.push(tab.clone());
                            }
                            self.active_tab = tab;
                        }
                        if let Some(m) = act.get("ui_mode").and_then(|v| v.as_str()) {
                            self.ui_designer_state.mode = if m == "graph" {
                                crate::ui_designer::WidgetEditorMode::Graph
                            } else {
                                crate::ui_designer::WidgetEditorMode::Designer
                            };
                        }
                        if let Some(bt) = act.get("ui_bottom_tab").and_then(|v| v.as_str()) {
                            self.ui_designer_state.bottom_tab = match bt {
                                "theme" => crate::ui_designer::UiDesignerBottomTab::ThemesAndStates,
                                "preview" | "binding" => {
                                    crate::ui_designer::UiDesignerBottomTab::PreviewAndDebugger
                                }
                                _ => crate::ui_designer::UiDesignerBottomTab::Timeline,
                            };
                        }
                        if let Some(wiz) = act.get("wizards_open").and_then(|v| v.as_bool()) {
                            self.creation_wizards.open = wiz;
                        }
                        if let Some(entity_name) = act.get("select_entity").and_then(|v| v.as_str())
                        {
                            let found = self
                                .ctx
                                .world
                                .read()
                                .find_by_name(entity_name)
                                .map(|e| e.id);
                            if found.is_some() {
                                self.selected_entity = found;
                                self.show_details = true;
                            }
                        }
                        if let Some(sess) = self.m50_session.as_mut() {
                            if let Some(op) = act.get("session_op").and_then(|v| v.as_str()) {
                                match op {
                                    "show_main_menu" => {
                                        sess.ui.push_layer(
                                            "MainMenu",
                                            engine_ui::input_bridge::UiLayerKind::Modal,
                                        );
                                    }
                                    "dismiss_main_menu" => {
                                        sess.ui.pop_layer("MainMenu");
                                    }
                                    "close_modals" => {
                                        for k in [
                                            "MainMenu",
                                            "Inventory",
                                            "QuestJournal",
                                            "WorldMap",
                                            "Shop",
                                            "Pause",
                                            "NpcDialogue",
                                        ] {
                                            sess.ui.pop_layer(k);
                                        }
                                    }
                                    "open_layer" => {
                                        let layer = act
                                            .get("layer")
                                            .and_then(|v| v.as_str())
                                            .unwrap_or("Inventory");
                                        if layer == "Shop" && sess.active_shop_id.is_none() {
                                            sess.active_shop_id =
                                                sess.shops.keys().next().cloned();
                                        }
                                        sess.ui.push_layer(
                                            layer,
                                            engine_ui::input_bridge::UiLayerKind::Modal,
                                        );
                                    }
                                    "start_dialogue" => {
                                        let req_id = act
                                            .get("dialogue_id")
                                            .and_then(|v| v.as_str())
                                            .unwrap_or("");
                                        let did = if sess.compiled_dialogues.contains_key(req_id) {
                                            req_id.to_string()
                                        } else {
                                            sess.compiled_dialogues
                                                .keys()
                                                .find(|k| k.contains("dario"))
                                                .or_else(|| sess.compiled_dialogues.keys().next())
                                                .cloned()
                                                .unwrap_or_default()
                                        };
                                        let node = act.get("entry_node").and_then(|v| v.as_u64());
                                        let _ = sess.start_dialogue_by_id(&did, node);
                                    }
                                    "lock_on" => {
                                        let target_rid = sess
                                            .npcs
                                            .active_npcs
                                            .iter()
                                            .find(|(_, n)| {
                                                n.alive
                                                    && n.def.role
                                                        == engine_gameplay::dragon_npc::NpcRole::Boss
                                            })
                                            .or_else(|| {
                                                sess.npcs.active_npcs.iter().find(|(_, n)| {
                                                    n.alive
                                                        && n.def.role
                                                            == engine_gameplay::dragon_npc::NpcRole::Hostile
                                                })
                                            })
                                            .map(|(&rid, _)| rid);
                                        sess.targeting.hard_locked_target = target_rid;
                                    }
                                    "use_ability" => {
                                        let idx = act
                                            .get("ability_idx")
                                            .and_then(|v| v.as_u64())
                                            .unwrap_or(1)
                                            as usize;
                                        sess.player_energy = sess.player_max_energy;
                                        sess.ability_cooldowns.clear();
                                        let _ = sess.trigger_combat_attack(
                                            idx,
                                            self.player_ctrl.position,
                                            self.player_ctrl.yaw,
                                        );
                                    }
                                    _ => {}
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        for lab_slug in deferred_vfx_labs {
            let kind = crate::app::panels::niagara::vfx_labs::VfxLabKind::from_slug(&lab_slug);
            self.open_vfx_laboratory_scene(kind);
        }
        match pending_pie_transition {
            Some(true) => self.enter_pie_at_player_start(),
            Some(false) => self.exit_pie_restore_player_start(),
            None => {}
        }
    }
}
