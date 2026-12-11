//! UE5-Style Map Travel (`OpenLevel`), Dynamic Level Streaming & Global `GameInstance` Live Inspector
//! (`levels_streaming_panel.rs`).
//! Executes queued `OpenLevel` map changes (preserving 100% of `GlobalGameInstance` variables & subsystems),
//! ticks Distance/Volume/Manual Sub-Level Streaming in PIE, and renders the live management UI inside
//! Project Settings -> `Maps & Modes`.

use crate::{theme, EditorApp};
use egui::Color32;
use engine_core::hooks::core_hooks;
use engine_core::level_streaming::{
    LevelStreamingManager, StreamingMethod, StreamingSubLevel, SubLevelState,
};
use engine_core::world::World;
use glam::Vec3;
use serde_json::json;

impl EditorApp {
    /// Seeds any declared variables from the active `GameInstance` Blueprint AND all registered
    /// `GameInstanceSubsystem` Blueprints into `ctx.game_instance` without overwriting live runtime values.
    pub(crate) fn sync_game_instance_defaults(&self) {
        let gi_class = self.engine_settings.game_instance_class.clone();
        let (defaults, sub_defaults): (
            Vec<(String, serde_json::Value)>,
            Vec<(String, Vec<(String, serde_json::Value)>)>,
        ) = {
            let bps = self.blueprints.read();
            let reg = self.ctx.classes.read();
            let gi_defs = bps
                .graphs
                .get(&gi_class)
                .map(|bp| {
                    bp.var_defs
                        .iter()
                        .map(|v| (v.name.clone(), v.default_value.clone()))
                        .collect()
                })
                .unwrap_or_default();

            let mut subs = Vec::new();
            for (cname, _) in &reg.classes {
                if cname != "GameInstanceSubsystem"
                    && reg
                        .inheritance_chain(cname)
                        .iter()
                        .any(|p| p == "GameInstanceSubsystem")
                {
                    if let Some(sbp) = bps.graphs.get(cname) {
                        let vars = sbp
                            .var_defs
                            .iter()
                            .map(|v| (v.name.clone(), v.default_value.clone()))
                            .collect();
                        subs.push((cname.clone(), vars));
                    }
                }
            }
            (gi_defs, subs)
        };
        let cur_level = self.ctx.world.read().level_name.clone();
        let mut gi = self.ctx.game_instance.write();
        gi.seed_defaults_if_missing(&gi_class, defaults);
        for (sname, vars) in sub_defaults {
            let entry = gi.subsystems.entry(sname).or_default();
            for (k, v) in vars {
                entry.entry(k).or_insert(v);
            }
        }
        if gi.current_level.is_empty() {
            gi.current_level = cur_level;
        }
    }

    /// Executes any pending `OpenLevel` map travel AND ticks Dynamic Sub-Level Streaming.
    /// Called every frame in `pie_loop.rs` so Blueprints, UI buttons, and AI MCP tools all work live!
    pub(crate) fn tick_level_travel_and_streaming(&mut self, dt: f32) {
        self.sync_game_instance_defaults();

        // 1. Advance active transition fade timer
        {
            let mut ls = self.ctx.level_streaming.write();
            let _ = ls.fade.tick(dt);
        }

        // 2. Handle queued `OpenLevel` Map Travel (preserves Global GameInstance 100%!)
        let open_req = self.ctx.level_streaming.write().pending_open_level.take();
        if let Some(req) = open_req {
            let content_dir = self.current_project.content_dir();
            if let Some(level_path) =
                LevelStreamingManager::resolve_level_file(&content_dir, &req.level_name_or_path)
            {
                match World::load_from_file(&level_path) {
                    Ok(loaded_world) => {
                        let prev_level = self.ctx.world.read().level_name.clone();
                        let new_level = loaded_world.level_name.clone();

                        // Locate matching PlayerStart in the new level
                        let spawn_pos = loaded_world
                            .entities
                            .values()
                            .find(|e| {
                                (e.class_name == "PlayerStart" || e.tags.contains("PlayerStart"))
                                    && (req.player_start_tag.is_empty()
                                        || req.player_start_tag == "Default"
                                        || e.tags.contains(&req.player_start_tag)
                                        || e.name.contains(&req.player_start_tag))
                            })
                            .map(|e| e.transform.position)
                            .unwrap_or(Vec3::new(0.0, 0.0, 2.0));

                        // Unload tracked sub-level state before swapping persistent world
                        {
                            let mut ls = self.ctx.level_streaming.write();
                            for s in &mut ls.sub_levels {
                                s.spawned_entities.clear();
                                s.state = SubLevelState::Unloaded;
                            }
                            ls.fade.start(req.fade_duration_s, new_level.clone());
                        }

                        // Swap World without touching `self.ctx.game_instance`!
                        self.ctx.undo.write().push_snapshot(&self.ctx.world.read());
                        *self.ctx.world.write() = loaded_world;
                        self.selected_entity = None;
                        self.player_ctrl.position = spawn_pos;
                        self.player_ctrl.velocity_y = 0.0;
                        self.player_ctrl.grounded = false;

                        // Ensure floor static collider exists in the newly loaded map during PIE
                        let floor_info = self
                            .ctx
                            .world
                            .read()
                            .entities
                            .values()
                            .find(|e| e.name.to_ascii_lowercase().contains("floor"))
                            .map(|e| (e.id, e.transform.position, e.transform.scale));
                        if let Some((fid, fpos, fscale)) = floor_info {
                            self.physics.add_body(
                                fid,
                                fpos,
                                glam::Quat::IDENTITY,
                                &engine_physics::RigidBodyDesc {
                                    kind: engine_physics::BodyKind::Static,
                                    shape: engine_physics::ColliderShapeDesc::Box {
                                        half_extents: [
                                            (fscale.x * 0.5).max(20.0),
                                            (fscale.y * 0.5).max(0.25),
                                            (fscale.z * 0.5).max(20.0),
                                        ],
                                    },
                                    ..Default::default()
                                },
                            );
                        }

                        // Record travel & persist Global GameInstance atomically to disk
                        let (travel_count, var_count) = {
                            let mut gi = self.ctx.game_instance.write();
                            gi.record_level_travel(&prev_level, &new_level);
                            let gi_path = self
                                .current_project
                                .saved_dir()
                                .join("global_game_instance.json");
                            let _ = gi.save_to_file(&gi_path);
                            (gi.travel_count, gi.variables.len())
                        };

                        let payload = json!({
                            "from_level": prev_level,
                            "to_level": new_level,
                            "spawn_pos": spawn_pos.to_array(),
                            "travel_count": travel_count,
                            "game_instance_vars_preserved": var_count,
                        });
                        self.ctx.hooks.do_action(
                            "level.travel_completed",
                            "level_streaming",
                            &payload,
                        );
                        self.ctx.hooks.do_action(
                            core_hooks::LEVEL_LOADED,
                            "level_streaming",
                            &payload,
                        );
                        self.show_toast(format!(
                            "🚀 OpenLevel -> '{}' (GameInstance intatto: {} vars · Travel #{})",
                            new_level, var_count, travel_count
                        ));
                    }
                    Err(e) => {
                        self.show_toast(format!("✗ OpenLevel fallito: {}", e));
                    }
                }
            } else {
                let avail: Vec<String> =
                    LevelStreamingManager::discover_project_levels(&content_dir)
                        .into_iter()
                        .map(|(n, _)| n)
                        .collect();
                let avail_str = if avail.is_empty() {
                    "(nessuna mappa in Content/)".to_string()
                } else {
                    avail.join(", ")
                };
                self.show_toast(format!(
                    "✗ OpenLevel: mappa '{}' non trovata! Disponibili: {}",
                    req.level_name_or_path, avail_str
                ));
            }
        }

        // 3. Tick Dynamic Level Streaming (DistanceBased / VolumeTrigger / BlueprintManual / AlwaysLoaded)
        let player_pos = if self.pie_active {
            self.player_ctrl.position
        } else {
            self.camera.position
        };
        let content_dir = self.current_project.content_dir();
        let (loaded, unloaded) = {
            let mut ls = self.ctx.level_streaming.write();
            let mut w = self.ctx.world.write();
            ls.tick_streaming(player_pos, &content_dir, &mut w)
        };
        for name in loaded {
            self.ctx.hooks.do_action(
                "level.stream_loaded",
                "level_streaming",
                &json!({ "sub_level": name }),
            );
            self.show_toast(format!("⬇ Streamed IN Sub-Level '{}'", name));
        }
        for name in unloaded {
            self.ctx.hooks.do_action(
                "level.stream_unloaded",
                "level_streaming",
                &json!({ "sub_level": name }),
            );
            self.show_toast(format!("⬆ Streamed OUT Sub-Level '{}'", name));
        }
    }

    /// Renders the live UE5 Global GameInstance Inspector, Map Travel (`OpenLevel`) tester,
    /// and Dynamic Level Streaming (`Sub-Levels`) manager inside Project Settings -> Maps & Modes.
    pub(crate) fn draw_levels_and_game_instance_ui(&mut self, ui: &mut egui::Ui) {
        self.sync_game_instance_defaults();

        // ═══════════════════════════════════════════════════════════════
        // A) LIVE GLOBAL GAME INSTANCE PERSISTENCE INSPECTOR
        // ═══════════════════════════════════════════════════════════════
        ui.add_space(12.0);
        ui.separator();
        ui.strong("🌐 Global GameInstance — Live Persistent Memory (Cross-Scene Singleton)");
        {
            let gi_r = self.ctx.game_instance.read();
            ui.small(format!(
                "Classe attiva: {}  ·  Travel eseguiti: {}  ·  Ultima rotta: {} -> {}",
                gi_r.class_name,
                gi_r.travel_count,
                if gi_r.previous_level.is_empty() {
                    "-"
                } else {
                    &gi_r.previous_level
                },
                if gi_r.current_level.is_empty() {
                    "-"
                } else {
                    &gi_r.current_level
                },
            ));
        }

        let new_k_id = egui::Id::new("gi_new_var_key");
        let new_v_id = egui::Id::new("gi_new_var_val");
        let mut new_k: String = ui.ctx().data(|d| d.get_temp(new_k_id).unwrap_or_default());
        let mut new_v: String = ui.ctx().data(|d| d.get_temp(new_v_id).unwrap_or_default());

        ui.horizontal_wrapped(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut new_k)
                    .hint_text("Key (es. PlayerScore)")
                    .desired_width(145.0),
            );
            ui.add(
                egui::TextEdit::singleline(&mut new_v)
                    .hint_text("Value (es. 500, true, \"Key\")")
                    .desired_width(160.0),
            );
            if ui
                .add(egui::Button::new("+ Set Global Var").fill(theme::UE5_ACCENT))
                .clicked()
                && !new_k.trim().is_empty()
            {
                let parsed: serde_json::Value =
                    serde_json::from_str(new_v.trim()).unwrap_or_else(|_| json!(new_v.trim()));
                self.ctx.game_instance.write().set_var(new_k.trim(), parsed);
                new_k.clear();
                new_v.clear();
            }
            if ui.small_button("💾 Salva GI su Disco").clicked() {
                let p = self
                    .current_project
                    .saved_dir()
                    .join("global_game_instance.json");
                if self.ctx.game_instance.read().save_to_file(&p).is_ok() {
                    self.show_toast("💾 Salvato Saved/global_game_instance.json");
                }
            }
            if ui.small_button("📂 Ricarica GI").clicked() {
                let p = self
                    .current_project
                    .saved_dir()
                    .join("global_game_instance.json");
                if let Some(loaded) =
                    engine_core::game_instance::GlobalGameInstance::load_from_file(&p)
                {
                    *self.ctx.game_instance.write() = loaded;
                    self.show_toast("📂 Ricaricato Global GameInstance dal disco");
                }
            }
            if ui
                .small_button("🔄 Reset ai Default BP")
                .on_hover_text(
                    "Riallinea le variabili ai valori di default del Blueprint GameInstance attivo",
                )
                .clicked()
            {
                self.ctx.game_instance.write().variables.clear();
                self.ctx.game_instance.write().subsystems.clear();
                self.sync_game_instance_defaults();
                self.show_toast(
                    "🔄 Variabili Global GameInstance riallineate ai default del Blueprint",
                );
            }
        });
        ui.ctx().data_mut(|d| {
            d.insert_temp(new_k_id, new_k);
            d.insert_temp(new_v_id, new_v);
        });

        let mut remove_gi_key: Option<String> = None;
        {
            let gi_r = self.ctx.game_instance.read();
            if gi_r.variables.is_empty() {
                ui.colored_label(Color32::from_gray(150), "  Nessuna variabile globale memorizzata. Aggiungine una qui sopra o crea il Blueprint GameInstance.");
            } else {
                for (k, v) in &gi_r.variables {
                    ui.horizontal(|ui| {
                        ui.colored_label(Color32::from_rgb(46, 184, 168), "●");
                        ui.strong(k);
                        ui.label("=");
                        ui.monospace(v.to_string());
                        if ui.small_button("✕").clicked() {
                            remove_gi_key = Some(k.clone());
                        }
                    });
                }
            }
            if !gi_r.subsystems.is_empty() {
                ui.add_space(4.0);
                ui.small("Subsystems persistenti attivi:");
                for (sname, svars) in &gi_r.subsystems {
                    ui.small(format!("  🧩 {} ({} variabili)", sname, svars.len()));
                }
            }
        }
        if let Some(rk) = remove_gi_key {
            self.ctx.game_instance.write().remove_var(&rk);
        }

        // ═══════════════════════════════════════════════════════════════
        // B) MAP TRAVEL (`OpenLevel`) — LIVE TESTER
        // ═══════════════════════════════════════════════════════════════
        ui.add_space(12.0);
        ui.separator();
        let content_dir = self.current_project.content_dir();
        let discovered = LevelStreamingManager::discover_project_levels(&content_dir);
        ui.strong(format!(
            "🚀 Map Travel (OpenLevel) — Mappe nel progetto ({})",
            discovered.len()
        ));
        ui.small("Cambia mappa in sicurezza mantenendo intatte tutte le variabili del Global GameInstance.");

        let tag_id = egui::Id::new("open_level_ps_tag");
        let fade_id = egui::Id::new("open_level_fade_s");
        let mut ps_tag: String = ui
            .ctx()
            .data(|d| d.get_temp(tag_id).unwrap_or_else(|| "Default".into()));
        let mut fade_s: f32 = ui.ctx().data(|d| d.get_temp(fade_id).unwrap_or(0.45));
        ui.horizontal(|ui| {
            ui.small("PlayerStart Tag:");
            ui.add(egui::TextEdit::singleline(&mut ps_tag).desired_width(110.0));
            ui.add(egui::Slider::new(&mut fade_s, 0.0..=2.0).text("Fade (s)"));
        });
        ui.ctx().data_mut(|d| {
            d.insert_temp(tag_id, ps_tag.clone());
            d.insert_temp(fade_id, fade_s);
        });

        if discovered.is_empty() {
            ui.colored_label(Color32::from_gray(150), "  Nessun file .scene.json trovato in Content/. Usa '+ Add -> Level' per creare una nuova mappa.");
        } else {
            for (lname, lpath) in &discovered {
                ui.horizontal(|ui| {
                    ui.colored_label(theme::UE5_ASSET_MAP, "🗺");
                    ui.label(lname);
                    if ui
                        .add(egui::Button::new("🚀 Open Level").fill(theme::UE5_ACCENT))
                        .clicked()
                    {
                        self.ctx.level_streaming.write().request_open_level(
                            lpath.to_string_lossy().to_string(),
                            ps_tag.clone(),
                            fade_s,
                        );
                    }
                    if ui.small_button("+ Come Sub-Level Streaming").clicked() {
                        let rel = lpath
                            .strip_prefix(&content_dir)
                            .unwrap_or(lpath)
                            .to_string_lossy()
                            .replace('\\', "/");
                        {
                            let mut ls = self.ctx.level_streaming.write();
                            ls.enabled = true;
                            let n = ls.sub_levels.len() + 1;
                            ls.sub_levels.push(StreamingSubLevel {
                                name: format!("SL_{}_{}", lname, n),
                                level_path: rel,
                                ..Default::default()
                            });
                        }
                        self.show_toast(format!("✓ Aggiunto '{}' come Sub-Level Streaming", lname));
                    }
                });
            }
        }

        // ═══════════════════════════════════════════════════════════════
        // C) LEVEL STREAMING / WORLD PARTITION MANAGER
        // ═══════════════════════════════════════════════════════════════
        ui.add_space(12.0);
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            ui.strong("🌍 Dynamic Level Streaming (World Partition & Sub-Levels)");
            let mut ls = self.ctx.level_streaming.write();
            ui.checkbox(&mut ls.enabled, "Enable Auto-Streaming");
            if ui.small_button("💾 Salva Config").clicked() {
                let p = self
                    .current_project
                    .saved_dir()
                    .join("level_streaming.json");
                let _ = ls.save_to_file(&p);
            }
        });

        let mut action_load: Option<(usize, bool)> = None;
        let mut action_unload: Option<usize> = None;
        let mut action_remove: Option<usize> = None;
        {
            let mut ls = self.ctx.level_streaming.write();
            if ls.sub_levels.is_empty() {
                ui.colored_label(Color32::from_gray(150), "  Nessun Sub-Level registrato. Clicca '+ Come Sub-Level Streaming' su una mappa sopra.");
            } else {
                for (idx, sub) in ls.sub_levels.iter_mut().enumerate() {
                    let (dot_col, state_lbl) = match sub.state {
                        SubLevelState::LoadedVisible => {
                            (Color32::from_rgb(92, 224, 132), "LoadedVisible")
                        }
                        SubLevelState::LoadedHidden => {
                            (Color32::from_rgb(235, 192, 72), "LoadedHidden")
                        }
                        SubLevelState::Unloaded => (Color32::from_gray(130), "Unloaded"),
                    };
                    egui::Frame::none()
                        .fill(Color32::from_rgb(28, 31, 37))
                        .rounding(egui::Rounding::same(4.0))
                        .inner_margin(egui::Margin::same(6.0))
                        .show(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.colored_label(dot_col, "●");
                                ui.strong(&sub.name);
                                ui.small(format!(
                                    "[{} · {} ents]",
                                    state_lbl,
                                    sub.spawned_entities.len()
                                ));
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui.small_button("✕").clicked() {
                                            action_remove = Some(idx);
                                        }
                                        if ui.small_button("⬆ Unload").clicked() {
                                            action_unload = Some(idx);
                                        }
                                        if ui.small_button("⬇ Load").clicked() {
                                            action_load = Some((idx, true));
                                        }
                                    },
                                );
                            });
                            ui.horizontal_wrapped(|ui| {
                                ui.small("Metodo:");
                                egui::ComboBox::from_id_salt(("ls_method", idx))
                                    .width(185.0)
                                    .selected_text(sub.method.label())
                                    .show_ui(ui, |ui| {
                                        for m in [
                                            StreamingMethod::DistanceBased,
                                            StreamingMethod::VolumeTrigger,
                                            StreamingMethod::BlueprintManual,
                                            StreamingMethod::AlwaysLoaded,
                                        ] {
                                            ui.selectable_value(&mut sub.method, m, m.label());
                                        }
                                    });
                                ui.add(
                                    egui::DragValue::new(&mut sub.load_radius_m)
                                        .speed(0.5)
                                        .range(2.0..=500.0)
                                        .prefix("LoadR:"),
                                );
                                ui.add(
                                    egui::DragValue::new(&mut sub.unload_radius_m)
                                        .speed(0.5)
                                        .range(4.0..=600.0)
                                        .prefix("UnloadR:"),
                                );
                                ui.add(
                                    egui::DragValue::new(&mut sub.world_offset[0])
                                        .speed(0.5)
                                        .prefix("OffX:"),
                                );
                                ui.add(
                                    egui::DragValue::new(&mut sub.world_offset[2])
                                        .speed(0.5)
                                        .prefix("OffZ:"),
                                );
                            });
                        });
                    ui.add_space(4.0);
                }
            }
        }

        if let Some((idx, vis)) = action_load {
            let res = {
                let mut ls = self.ctx.level_streaming.write();
                let mut w = self.ctx.world.write();
                ls.load_sublevel(idx, &content_dir, &mut w, vis)
            };
            match res {
                Ok(n) => self.show_toast(format!("⬇ Caricato Sub-Level ({} entità)", n)),
                Err(e) => self.show_toast(format!("✗ {}", e)),
            }
        }
        if let Some(idx) = action_unload {
            let n = {
                let mut ls = self.ctx.level_streaming.write();
                let mut w = self.ctx.world.write();
                ls.unload_sublevel(idx, &mut w)
            };
            self.show_toast(format!("⬆ Scaricato Sub-Level (-{} entità)", n));
        }
        if let Some(idx) = action_remove {
            let mut ls = self.ctx.level_streaming.write();
            let mut w = self.ctx.world.write();
            ls.unload_sublevel(idx, &mut w);
            if idx < ls.sub_levels.len() {
                ls.sub_levels.remove(idx);
            }
        }

        ui.separator();
        ui.strong("🕒 World Time, Persistent Deltas & Atomic Save Inspector");
        {
            let mut wt = self.ctx.world_time.write();
            let ls = self.ctx.level_streaming.read();
            let pid_count = self
                .ctx
                .world
                .read()
                .entities
                .values()
                .filter(|e| e.persistent_id.is_some())
                .count();
            ui.horizontal(|ui| {
                ui.label(format!(
                    "Calendar: {:04}-{:02}-{:02} {:02}:{:02} | Scale: {:.2}x | Deltas: {} | Tombstones: {} | PersistentIDs: {}",
                    wt.calendar.year,
                    wt.calendar.month,
                    wt.calendar.day,
                    wt.calendar.hour,
                    wt.calendar.minute,
                    wt.time_scale,
                    ls.region_deltas.len(),
                    ls.tombstones.len(),
                    pid_count
                ));
                if ui.small_button("+1h Catch-Up").clicked() {
                    wt.calendar.advance_catchup(3600.0, 86_400.0);
                }
            });
        }
    }
}
