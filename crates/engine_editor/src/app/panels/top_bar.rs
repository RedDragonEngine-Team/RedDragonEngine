//! UE5 Top Menu Bar, Level Tab Strip, Main Toolbar & Bottom Status Bar.

use crate::{theme, EditorApp, EditorMode};
use engine_core::profiler::FrameMetrics;
use engine_core::world::EntityId;
use engine_render::view_mode::RenderSettings;
use engine_world::geo_lidar::{import_geojson_city, sample_palermo_geojson, GeoOrigin};
use glam::Vec3;
use std::path::Path;
use std::time::Instant;

impl EditorApp {
    pub(crate) fn draw_top_and_status_bars(&mut self, ui_ctx: &egui::Context, level_name: &str, gpu_name: &str, latest_metrics: Option<&FrameMetrics>) {
            // Automatically detect any unsaved changes in world, blueprints, materials, widgets, folders, audio or VFX
            self.refresh_project_dirty();

            // Background Auto-Save timer (every 180s when enabled & dirty)
            let autosave_en_id = egui::Id::new("ue5_autosave_enabled");
            let autosave_ts_id = egui::Id::new("ue5_autosave_last_ts");
            let mut autosave_enabled = ui_ctx.data(|d| d.get_temp::<bool>(autosave_en_id).unwrap_or(true));
            let last_as = ui_ctx.data(|d| d.get_temp::<Instant>(autosave_ts_id).unwrap_or_else(Instant::now));
            if autosave_enabled
                && self.project_dirty
                && !self.pie_active
                && !self.project_browser.open
                && last_as.elapsed().as_secs() >= 180
            {
                self.run_background_autosave();
                ui_ctx.data_mut(|d| d.insert_temp(autosave_ts_id, Instant::now()));
            } else if !self.project_dirty {
                ui_ctx.data_mut(|d| d.insert_temp(autosave_ts_id, Instant::now()));
            }

            // Global Ctrl+S shortcut to save the full project immediately (when not in Project Browser)
            if !self.project_browser.open && ui_ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::S)) {
                self.save_current_project();
            }

            // 1. TOP BAR: Authentic Minimalist Unreal Engine 5 Menu Bar + Level Tab Strip + Main Toolbar
            egui::TopBottomPanel::top("ue5_menu_and_toolbar")
                .frame(
                    egui::Frame::none()
                        .fill(egui::Color32::from_rgb(20, 20, 22))
                        .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(36, 36, 40)))
                        .inner_margin(egui::Margin { left: 6.0, right: 6.0, top: 2.0, bottom: 0.0 }),
                )
                .show(ui_ctx, |ui| {
                    // Row 1: Menu Bar
                    egui::menu::bar(ui, |ui| {
                        crate::ue5_panels::draw_engine_emblem(ui);
                        ui.add_space(4.0);
                        ui.menu_button("File", |ui| {
                            if ui.button("New / Open Project (Project Browser)...").clicked() {
                                self.project_browser.refresh_existing();
                                self.project_browser.open = true;
                                ui.close_menu();
                            }
                            if ui.button("Sfoglia / Apri Progetto (.eproj.json)...").clicked() {
                                if let Some(path) = crate::project_browser::browse_project_file_dialog() {
                                    match engine_core::project::ProjectManifest::load_from_manifest_file(&path) {
                                        Ok(manifest) => {
                                            self.load_project(manifest);
                                            self.project_browser.open = false;
                                        }
                                        Err(e) => {
                                            self.show_toast(format!("Errore apertura progetto: {}", e));
                                        }
                                    }
                                }
                                ui.close_menu();
                            }
                            if ui.button("Save Project (Ctrl+S)").clicked() {
                                self.save_current_project();
                                ui.close_menu();
                            }
                            if ui.button("Save Project As...").clicked() {
                                ui_ctx.data_mut(|d| {
                                    d.insert_temp(egui::Id::new("ue5_save_as_open"), true);
                                    d.insert_temp(
                                        egui::Id::new("ue5_save_as_name"),
                                        format!("{}_Copy", self.project_name),
                                    );
                                });
                                ui.close_menu();
                            }
                            if ui.button("Restore Latest Backup").clicked() {
                                self.restore_latest_backup();
                                ui.close_menu();
                            }
                            if ui.checkbox(&mut autosave_enabled, "Auto-Save (ogni 3 min)").changed() {
                                ui_ctx.data_mut(|d| d.insert_temp(autosave_en_id, autosave_enabled));
                            }
                            if ui.button("Exit Editor").clicked() {
                                if self.project_dirty {
                                    self.show_exit_save_dialog = true;
                                } else {
                                    self.confirmed_exit = true;
                                }
                                ui.close_menu();
                            }
                            if ui.button("Import Assets (3D / FBX / Textures / Audio)...").clicked() {
                                self.import_dialog.open = true;
                                ui.close_menu();
                            }
                            ui.separator();
                            if ui.button("Save Current Level").clicked() {
                                self.save_current_project();
                                ui.close_menu();
                            }
                            ui.menu_button("Open Level (Project)...", |ui| {
                                let levels = engine_core::level_streaming::LevelStreamingManager::discover_project_levels(
                                    &self.current_project.content_dir(),
                                );
                                if levels.is_empty() {
                                    ui.small("Nessuna mappa .scene.json in Content/");
                                } else {
                                    for (lname, lpath) in levels {
                                        if ui.button(format!("🗺 {}", lname)).clicked() {
                                            self.open_project_level(&lpath);
                                            ui.close_menu();
                                        }
                                    }
                                }
                            });
                            ui.menu_button("Open Visual Quality Lab", |ui| {
                                for kind in engine_world::visual_labs::VisualLabKind::ALL {
                                    if ui.button(kind.label()).clicked() {
                                        self.ctx.undo.write().push_snapshot(&self.ctx.world.read());
                                        let sum = engine_world::visual_labs::build_visual_lab(&self.ctx, kind);
                                        self.selected_entity = None;
                                        self.ctx.logger.info("VisualLab", format!("Loaded {} ({} entities)", sum.scene, sum.entities_spawned));
                                        self.status_toast = Some((format!("Loaded {} ({} actors)", sum.scene, sum.entities_spawned), Instant::now()));
                                        ui.close_menu();
                                    }
                                }
                            });
                            ui.menu_button("Open Demonstration Lab", |ui| {
                                for (lbl, kind) in [
                                    ("Physics Laboratory", engine_world::lab_scenes::LabSceneKind::PhysicsLaboratory),
                                    ("Character Physics Laboratory", engine_world::lab_scenes::LabSceneKind::CharacterPhysicsLaboratory),
                                    ("Material & Texture Laboratory", engine_world::lab_scenes::LabSceneKind::MaterialTextureLaboratory),
                                    ("Level Design Laboratory", engine_world::lab_scenes::LabSceneKind::LevelDesignLaboratory),
                                    ("Large World Benchmark (1024)", engine_world::lab_scenes::LabSceneKind::LargeWorldBenchmark),
                                ] {
                                    if ui.button(lbl).clicked() {
                                        self.ctx.undo.write().push_snapshot(&self.ctx.world.read());
                                        let sum = engine_world::lab_scenes::build_lab_scene(&self.ctx, kind, 1024);
                                        self.selected_entity = None;
                                        self.ctx.logger.info("LabScene", format!("Loaded {} ({} entities)", sum.scene, sum.entities_spawned));
                                        self.status_toast = Some((format!("Loaded {} ({} actors)", sum.scene, sum.entities_spawned), Instant::now()));
                                        ui.close_menu();
                                    }
                                }
                            });
                            ui.separator();
                            if ui.button("📦 Esporta Gioco Standalone (.exe)...").clicked() {
                                let proj = self.project_name.clone();
                                let pdir = self.current_project.project_dir();
                                self.export_dialog.open_for_project(&proj, &pdir);
                                ui.close_menu();
                            }
                            if ui.button("Capture Screenshot (screenshots/viewport.png)").clicked() {
                                if let Some(r) = self.renderer.as_ref() {
                                    match r.capture_screenshot_png(Path::new("screenshots/viewport.png")) {
                                        Ok(()) => self.ctx.logger.info("Screenshot", "Saved screenshots/viewport.png"),
                                        Err(e) => self.ctx.logger.error("Screenshot", format!("Failed: {}", e)),
                                    }
                                }
                                ui.close_menu();
                            }
                        });
                        ui.menu_button("Edit", |ui| {
                            if ui.button("Undo  (Ctrl+Z)").clicked() {
                                self.perform_undo();
                                ui.close_menu();
                            }
                            if ui.button("Redo  (Ctrl+Y)").clicked() {
                                self.perform_redo();
                                ui.close_menu();
                            }
                            if ui.button("Delete Selected Actor").clicked() {
                                if let Some(id) = self.selected_entity.take() {
                                    self.ctx.undo.write().push_snapshot(&self.ctx.world.read());
                                    let mut w = self.ctx.world.write();
                                    let children: Vec<EntityId> = w
                                        .entities
                                        .values()
                                        .filter(|e| e.parent == Some(id))
                                        .map(|e| e.id)
                                        .collect();
                                    for cid in children {
                                        w.despawn(cid);
                                    }
                                    w.despawn(id);
                                }
                                ui.close_menu();
                            }
                        });
                        ui.menu_button("Window", |ui| {
                            ui.checkbox(&mut self.show_bottom_drawer, "Content Drawer / Browser (Ctrl+Space)");
                            let mut show_outlog = ui_ctx.data(|d| d.get_temp::<bool>(egui::Id::new("win_output_log")).unwrap_or(false));
                            let mut show_prof = ui_ctx.data(|d| d.get_temp::<bool>(egui::Id::new("win_profiler")).unwrap_or(false));
                            let mut show_ai_mcp = ui_ctx.data(|d| d.get_temp::<bool>(egui::Id::new("win_ai_mcp")).unwrap_or(false));
                            if ui.checkbox(&mut show_outlog, "Output Log").changed() {
                                ui_ctx.data_mut(|d| d.insert_temp(egui::Id::new("win_output_log"), show_outlog));
                            }
                            if ui.checkbox(&mut show_prof, "Profiler / Performance").changed() {
                                ui_ctx.data_mut(|d| d.insert_temp(egui::Id::new("win_profiler"), show_prof));
                            }
                            if ui.checkbox(&mut show_ai_mcp, "AI Agents MCP (7777)").changed() {
                                ui_ctx.data_mut(|d| d.insert_temp(egui::Id::new("win_ai_mcp"), show_ai_mcp));
                            }
                            ui.separator();
                            ui.checkbox(&mut self.show_sequencer_window, "Sequencer / Cutscene Timeline");
                            ui.checkbox(&mut self.show_quests_window, "Quests & Gameplay Tracker");
                            ui.checkbox(&mut self.show_ui_designer_window, "UMG UI / HUD Designer");
                            ui.checkbox(&mut self.show_dialogue_window, "Dialogue Playtester");
                            ui.checkbox(&mut self.show_anim_window, "Animation & Rigging");
                            ui.checkbox(&mut self.show_persistence_window, "Levels & Persistence");
                            ui.checkbox(&mut self.show_navmesh_window, "NavMesh & Streaming");
                            ui.checkbox(&mut self.show_physics_window, "Physics & Forces Lab");
                            ui.checkbox(&mut self.show_material_editor, "Material Editor (PBR Nodes)");
                            ui.checkbox(&mut self.re_fixed_camera_mode, "RE GameCube Fixed Camera");
                            ui.separator();
                            ui.checkbox(&mut self.place_actors_floating, "Float Place Actors");
                            ui.checkbox(&mut self.details_floating, "Float Details");
                            ui.checkbox(&mut self.outliner_floating, "Float Outliner");
                            ui.checkbox(&mut self.content_floating, "Float Content Browser");
                            ui.separator();
                            if ui.button("Reset Layout (Dock All)").clicked() {
                                self.apply_layout_preset("default");
                                ui.close_menu();
                            }
                            ui.separator();
                            ui.checkbox(&mut self.show_gizmo, "3D Transform Gizmos");
                            ui.checkbox(&mut self.show_hud_overlay, "Live UMG HUD Overlay");
                        });
                        ui.menu_button("Tools", |ui| {
                            if ui.button("Blueprint Graph Editor").clicked() {
                                self.show_blueprint_window = true;
                                ui.close_menu();
                            }
                            if ui.button("Behavior Tree Editor").clicked() {
                                self.show_bt_window = true;
                                ui.close_menu();
                            }
                            if ui.button("Niagara VFX Editor").clicked() {
                                self.open_editor_tab(crate::app::editor_tabs::EditorTab::NiagaraVfx);
                                ui.close_menu();
                            }
                            if ui.button("Animation Blueprint (AnimBP)").clicked() {
                                self.open_editor_tab(crate::app::editor_tabs::EditorTab::AnimBlueprint);
                                ui.close_menu();
                            }
                            if ui.button("MetaSound Audio Middleware").clicked() {
                                self.show_metasound_window = true;
                                ui.close_menu();
                            }
                            if ui.button("Material Editor (UE5 Nodes)").clicked() {
                                self.show_material_editor = !self.show_material_editor;
                                ui.close_menu();
                            }
                            ui.separator();
                            if ui.button("UMG UI Designer").clicked() {
                                self.show_ui_designer_window = !self.show_ui_designer_window;
                                self.show_hud_overlay = true;
                                ui.close_menu();
                            }
                            if ui.button("Sequencer / Cutscenes").clicked() {
                                self.show_sequencer_window = !self.show_sequencer_window;
                                ui.close_menu();
                            }
                            if ui.button("Urban World Editor").clicked() {
                                self.urban_world_editor.open = !self.urban_world_editor.open;
                                ui.close_menu();
                            }
                            if ui.button("Vehicle Editor & Test Bench").clicked() {
                                self.vehicle_editor.open = !self.vehicle_editor.open;
                                ui.close_menu();
                            }
                            if ui.button("Combat, Combo & Character PBR Editor").clicked() {
                                self.combat_editor.open = !self.combat_editor.open;
                                ui.close_menu();
                            }
                            if ui.button("Quests & Gameplay").clicked() {
                                self.show_quests_window = !self.show_quests_window;
                                ui.close_menu();
                            }
                            if ui.button("Dialogue Playtester").clicked() {
                                self.show_dialogue_window = !self.show_dialogue_window;
                                ui.close_menu();
                            }
                            if ui.button("Animation & Rigging").clicked() {
                                self.show_anim_window = !self.show_anim_window;
                                ui.close_menu();
                            }
                            if ui.button("NavMesh AI & Streaming").clicked() {
                                self.show_navmesh_window = !self.show_navmesh_window;
                                ui.close_menu();
                            }
                            if ui.button("Physics & Forces Lab").clicked() {
                                self.show_physics_window = !self.show_physics_window;
                                ui.close_menu();
                            }
                            if ui.button("Levels & Persistence").clicked() {
                                self.show_persistence_window = !self.show_persistence_window;
                                ui.close_menu();
                            }
                            ui.menu_button("World Demos", |ui| {
                                for kind in engine_world::landscape_demos::LandscapeDemoKind::all() {
                                    if ui.button(kind.display_name()).clicked() {
                                        let msg = engine_world::landscape_demos::spawn_landscape_demo_into_world(kind, &self.ctx);
                                        self.ctx.logger.info("Landscape", msg.clone());
                                        self.show_toast(msg);
                                        ui.close_menu();
                                    }
                                }
                            });
                            ui.separator();
                            if ui.button("Plugins Manager").clicked() {
                                self.show_plugins_window = true;
                                ui.close_menu();
                            }
                        });
                        ui.menu_button("Build", |ui| {
                            if ui.button("Import Palermo GeoJSON City").clicked() {
                                let _ = import_geojson_city(&sample_palermo_geojson(), GeoOrigin::palermo(), 0.35, &self.ctx);
                                ui.close_menu();
                            }
                        });
                        ui.menu_button("Platforms", |ui| {
                            if ui.button("📦 Package Windows (.exe)...").clicked() {
                                let proj = self.project_name.clone();
                                let pdir = self.current_project.project_dir();
                                self.export_dialog.open_for_project(&proj, &pdir);
                                ui.close_menu();
                            }
                        });
                        ui.menu_button("Select", |ui| {
                            if ui.button("Clear Selection").clicked() {
                                self.selected_entity = None;
                                ui.close_menu();
                            }
                        });
                        ui.menu_button("Actor", |ui| {
                            if ui.button("Spawn Static Mesh Cube").clicked() {
                                self.spawn_actor("SM_Cube", "cube", "plastic", Vec3::new(0.0, 1.5, 2.0), "StaticMesh");
                                ui.close_menu();
                            }
                        });
                        ui.menu_button("Help", |ui| {
                            ui.label("RMB+Drag: Orbit | RMB+WASD/QE: Fly | MMB: Pan | LMB: Pick 3D");
                        });

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.add_space(6.0);
                            ui.label(
                                egui::RichText::new(&self.project_name)
                                    .size(11.0)
                                    .color(egui::Color32::from_rgb(176, 180, 188)),
                            );
                        });
                    });

                    // Row 2: Authentic UE5 Document Tab Strip (ALWAYS visible: Home icon + Orange Mountain Map Tab + Asset Tabs)
                    let mut tab_to_activate: Option<crate::app::editor_tabs::EditorTab> = None;
                    let mut tab_to_close: Option<crate::app::editor_tabs::EditorTab> = None;
                    ui.add_space(1.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        ui.add_space(18.0);
                        // Subtle UE5 Home icon (opens Project Browser)
                        if crate::ue5_panels::draw_ue5_toolbar_icon_btn(
                            ui,
                            crate::ue5_panels::UiIconKind::Home,
                            egui::Color32::from_rgb(156, 160, 168),
                            "Project Browser (Home)",
                        ) {
                            self.project_browser.refresh_existing();
                            self.project_browser.open = true;
                        }
                        ui.add_space(4.0);

                        for tab in &self.open_tabs {
                            let is_active = &self.active_tab == tab;
                            let is_level = matches!(tab, crate::app::editor_tabs::EditorTab::Level);
                            let fill = if is_active {
                                egui::Color32::from_rgb(36, 36, 40)
                            } else {
                                egui::Color32::from_rgb(24, 24, 27)
                            };
                            egui::Frame::none()
                                .fill(fill)
                                .rounding(egui::Rounding { nw: 5.0, ne: 5.0, sw: 0.0, se: 0.0 })
                                .inner_margin(egui::Margin { left: 10.0, right: 12.0, top: 4.0, bottom: 5.0 })
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 6.0;
                                        if is_level {
                                            let (mr, _) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover());
                                            crate::ue5_panels::paint_ui_icon(
                                                ui.painter(),
                                                mr,
                                                crate::ue5_panels::UiIconKind::LevelMap,
                                                egui::Color32::from_rgb(232, 148, 36),
                                            );
                                        }
                                        let raw_title = tab.title(level_name);
                                        let label_txt = if is_level && self.project_dirty {
                                            format!("{}*", raw_title)
                                        } else {
                                            raw_title
                                        };
                                        let rt = if is_active {
                                            egui::RichText::new(label_txt)
                                                .size(11.5)
                                                .color(egui::Color32::from_rgb(236, 238, 242))
                                        } else {
                                            egui::RichText::new(label_txt)
                                                .size(11.5)
                                                .color(egui::Color32::from_rgb(148, 152, 160))
                                        };
                                        if ui.add(egui::Label::new(rt).sense(egui::Sense::click())).clicked() {
                                            tab_to_activate = Some(tab.clone());
                                        }
                                        if tab.is_closable() {
                                            ui.add_space(4.0);
                                            let x_btn = egui::Button::new(
                                                egui::RichText::new("×").size(12.0).color(theme::UE5_TEXT_MUTED),
                                            )
                                            .frame(false)
                                            .min_size(egui::vec2(13.0, 13.0));
                                            if ui.add(x_btn).on_hover_text("Chiudi tab").clicked() {
                                                tab_to_close = Some(tab.clone());
                                            }
                                        } else {
                                            // Match UE5 wide clean level tab proportions
                                            ui.add_space(44.0);
                                        }
                                    });
                                });
                        }
                    });
                    if let Some(t) = tab_to_activate {
                        self.open_editor_tab(t);
                    }
                    if let Some(t) = tab_to_close {
                        self.close_editor_tab(&t);
                    }

                    // Row 3: Authentic Minimalist UE5 Main Level Toolbar (#242428 seamless under active tab)
                    if self.active_tab == crate::app::editor_tabs::EditorTab::Level {
                    let toolbar_icon_col = egui::Color32::from_rgb(196, 200, 208);
                    let div_col = egui::Color32::from_rgb(52, 54, 60);
                    let draw_vsep = |ui: &mut egui::Ui| {
                        let (r, _) = ui.allocate_exact_size(egui::vec2(9.0, 20.0), egui::Sense::hover());
                        ui.painter().line_segment(
                            [egui::pos2(r.center().x, r.top() + 2.0), egui::pos2(r.center().x, r.bottom() - 2.0)],
                            egui::Stroke::new(1.0_f32, div_col),
                        );
                    };

                    egui::Frame::none()
                        .fill(egui::Color32::from_rgb(36, 36, 40))
                        .inner_margin(egui::Margin { left: 6.0, right: 6.0, top: 4.0, bottom: 5.0 })
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;

                                // 1. Save Current Level (Floppy Icon)
                                let (save_col, save_tip) = if self.project_dirty {
                                    (
                                        egui::Color32::from_rgb(245, 192, 68),
                                        "Modifiche non salvate — Clicca o premi Ctrl+S per salvare",
                                    )
                                } else {
                                    (toolbar_icon_col, "Save Current Level & Project (Ctrl+S)")
                                };
                                if crate::ue5_panels::draw_ue5_toolbar_icon_btn(
                                    ui,
                                    crate::ue5_panels::UiIconKind::Save,
                                    save_col,
                                    save_tip,
                                ) {
                                    self.save_current_project();
                                }

                                // 2. Content Browser / Quick Search Icon
                                if crate::ue5_panels::draw_ue5_toolbar_icon_btn(
                                    ui,
                                    crate::ue5_panels::UiIconKind::ContentSearch,
                                    toolbar_icon_col,
                                    "Toggle Content Drawer (Ctrl+Space)",
                                ) {
                                    self.show_bottom_drawer = !self.show_bottom_drawer;
                                }

                                draw_vsep(ui);

                                // 3. UE5 Selection Mode Dark Pill Dropdown (includes Sculpt & Foliage modes!)
                                let mode_lbl = match self.landscape_state.mode {
                                    crate::landscape_tools::LandscapeMode::Sculpt => "Sculpt",
                                    crate::landscape_tools::LandscapeMode::Foliage => "Foliage",
                                    crate::landscape_tools::LandscapeMode::Off => match self.editor_mode {
                                        EditorMode::Select => "Selection Mode",
                                        EditorMode::Landscape => "Landscape Mode",
                                        EditorMode::Blockout => "Blockout Mode",
                                    },
                                };
                                egui::Frame::none()
                                    .fill(egui::Color32::from_rgb(22, 22, 25))
                                    .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(56, 58, 64)))
                                    .rounding(egui::Rounding::same(4.0))
                                    .inner_margin(egui::Margin::symmetric(6.0, 1.0))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 4.0;
                                            let (ir, _) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover());
                                            crate::ue5_panels::paint_ui_icon(
                                                ui.painter(),
                                                ir,
                                                crate::ue5_panels::UiIconKind::SelectionMode,
                                                egui::Color32::from_rgb(228, 230, 236),
                                            );
                                            egui::ComboBox::from_id_salt("ue5_mode_combo")
                                                .selected_text(
                                                    egui::RichText::new(mode_lbl)
                                                        .size(11.0)
                                                        .color(egui::Color32::from_rgb(220, 222, 228)),
                                                )
                                                .width(106.0)
                                                .show_ui(ui, |ui| {
                                                    let is_sel = self.landscape_state.mode == crate::landscape_tools::LandscapeMode::Off
                                                        && self.editor_mode == EditorMode::Select;
                                                    if ui.selectable_label(is_sel, "Selection Mode").clicked() {
                                                        self.editor_mode = EditorMode::Select;
                                                        self.landscape_state.mode = crate::landscape_tools::LandscapeMode::Off;
                                                    }
                                                    let is_sculpt = self.landscape_state.mode == crate::landscape_tools::LandscapeMode::Sculpt;
                                                    if ui.selectable_label(is_sculpt, "Sculpt").clicked() {
                                                        self.editor_mode = EditorMode::Select;
                                                        self.landscape_state.mode = crate::landscape_tools::LandscapeMode::Sculpt;
                                                    }
                                                    let is_foliage = self.landscape_state.mode == crate::landscape_tools::LandscapeMode::Foliage;
                                                    if ui.selectable_label(is_foliage, "Foliage").clicked() {
                                                        self.editor_mode = EditorMode::Select;
                                                        self.landscape_state.mode = crate::landscape_tools::LandscapeMode::Foliage;
                                                    }
                                                    ui.separator();
                                                    let is_land = self.landscape_state.mode == crate::landscape_tools::LandscapeMode::Off
                                                        && self.editor_mode == EditorMode::Landscape;
                                                    if ui.selectable_label(is_land, "Landscape Mode").clicked() {
                                                        self.editor_mode = EditorMode::Landscape;
                                                        self.landscape_state.mode = crate::landscape_tools::LandscapeMode::Off;
                                                    }
                                                    let is_blk = self.landscape_state.mode == crate::landscape_tools::LandscapeMode::Off
                                                        && self.editor_mode == EditorMode::Blockout;
                                                    if ui.selectable_label(is_blk, "Blockout Mode").clicked() {
                                                        self.editor_mode = EditorMode::Blockout;
                                                        self.landscape_state.mode = crate::landscape_tools::LandscapeMode::Off;
                                                    }
                                                });
                                        });
                                    });

                                draw_vsep(ui);

                                // 4. Quickly Add to the Project (Cube+ Dropdown)
                                crate::ue5_panels::draw_ue5_toolbar_dropdown(
                                    ui,
                                    "ue5_tb_quick_add",
                                    crate::ue5_panels::UiIconKind::QuickAdd,
                                    egui::Color32::from_rgb(226, 228, 234),
                                    "Quickly add to the project",
                                    |ui| {
                                        ui.small("QUICK ADD");
                                        if ui.button("📘 Create Blueprint Class...").clicked() {
                                            let count = self.ctx.classes.read().classes.len();
                                            self.class_picker.open_with_parent("Actor", count);
                                            ui.close_menu();
                                        }
                                        if ui.button("📥 Import Assets (3D / Textures / Audio)...").clicked() {
                                            self.import_dialog.open = true;
                                            ui.close_menu();
                                        }
                                        ui.separator();
                                        ui.small("BASIC ACTORS");
                                        if ui.button("🧊 Cube").clicked() {
                                            self.spawn_actor("SM_Cube", "cube", "plastic", Vec3::new(0.0, 1.0, 0.0), "StaticMesh");
                                            ui.close_menu();
                                        }
                                        if ui.button("⚪ Sphere").clicked() {
                                            self.spawn_actor("SM_Sphere", "sphere", "metal", Vec3::new(0.0, 1.0, 0.0), "StaticMesh");
                                            ui.close_menu();
                                        }
                                        if ui.button("🚩 PlayerStart").clicked() {
                                            let ps = self.spawn_player_start(Vec3::new(0.0, 0.0, 0.0), glam::Quat::IDENTITY);
                                            self.selected_entity = Some(ps);
                                            ui.close_menu();
                                        }
                                    },
                                );

                                // 5. Blueprints Dropdown (Branching Nodes Icon)
                                crate::ue5_panels::draw_ue5_toolbar_dropdown(
                                    ui,
                                    "ue5_tb_blueprints",
                                    crate::ue5_panels::UiIconKind::Blueprints,
                                    toolbar_icon_col,
                                    "Blueprints (Create / Open)",
                                    |ui| {
                                        if ui.button("➕ New Blueprint Class...").clicked() {
                                            let count = self.ctx.classes.read().classes.len();
                                            self.class_picker.open_with_parent("Actor", count);
                                            ui.close_menu();
                                        }
                                        ui.separator();
                                        ui.small("PROJECT BLUEPRINTS");
                                        let mut names: Vec<String> = self.blueprints.read().graphs.keys().cloned().collect();
                                        names.sort();
                                        for bn in names.into_iter().take(12) {
                                            if ui.button(format!("📘 {}", bn)).clicked() {
                                                self.open_editor_tab(crate::app::editor_tabs::EditorTab::Blueprint(bn));
                                                ui.close_menu();
                                            }
                                        }
                                    },
                                );

                                // 6. Cinematics Dropdown (Clapperboard Icon)
                                crate::ue5_panels::draw_ue5_toolbar_dropdown(
                                    ui,
                                    "ue5_tb_cinematics",
                                    crate::ue5_panels::UiIconKind::Cinematics,
                                    toolbar_icon_col,
                                    "Cinematics & Sequencer",
                                    |ui| {
                                        if ui.button("🎬 Open Sequencer / Cutscenes").clicked() {
                                            self.show_sequencer_window = !self.show_sequencer_window;
                                            ui.close_menu();
                                        }
                                        if ui.button("✨ Open Niagara VFX Editor").clicked() {
                                            self.open_editor_tab(crate::app::editor_tabs::EditorTab::NiagaraVfx);
                                            ui.close_menu();
                                        }
                                    },
                                );

                                draw_vsep(ui);

                                // 7. Authentic Unreal Engine 5 Play / Pause / Stop / Options Transport Pill
                                egui::Frame::none()
                                    .fill(egui::Color32::from_rgb(46, 46, 52))
                                    .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(64, 66, 74)))
                                    .rounding(egui::Rounding::same(5.0))
                                    .inner_margin(egui::Margin::symmetric(4.0, 2.0))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 2.0;
                                            // Play (PIE) green triangle
                                            let (play_rect, play_resp) = ui.allocate_exact_size(egui::vec2(24.0, 20.0), egui::Sense::click());
                                            let play_bg = if self.pie_active && self.playing {
                                                egui::Color32::from_rgb(30, 82, 46)
                                            } else if play_resp.hovered() {
                                                egui::Color32::from_rgb(62, 64, 72)
                                            } else {
                                                egui::Color32::TRANSPARENT
                                            };
                                            ui.painter().rect_filled(play_rect, 3.0, play_bg);
                                            let pc = play_rect.center();
                                            let tri = vec![
                                                egui::pos2(pc.x - 4.0, pc.y - 5.5),
                                                egui::pos2(pc.x + 6.0, pc.y),
                                                egui::pos2(pc.x - 4.0, pc.y + 5.5),
                                            ];
                                            ui.painter().add(egui::Shape::convex_polygon(
                                                tri,
                                                if self.pie_active && self.playing {
                                                    egui::Color32::from_rgb(106, 236, 134)
                                                } else {
                                                    egui::Color32::from_rgb(122, 204, 76)
                                                },
                                                egui::Stroke::NONE,
                                            ));
                                            if play_resp
                                                .on_hover_text("Play in Viewport (PIE) — WASD + Mouse Look | Shift+F1: Cursor | Esc: Stop")
                                                .clicked()
                                            {
                                                if !self.pie_active {
                                                    self.pie_active = true;
                                                    self.show_hud_overlay = true;
                                                    self.set_pie_mouse_capture(true);
                                                    self.playing = true;
                                                    self.enter_pie_at_player_start();
                                                    self.status_toast = Some((
                                                        "▶ Play-In-Editor | Shift+F1: Cursore | Esc: Esci".into(),
                                                        Instant::now(),
                                                    ));
                                                    self.ctx.logger.info("PIE", "Entered Play-In-Editor");
                                                } else {
                                                    self.playing = true;
                                                }
                                            }

                                            // Pause two-bar button
                                            let (pause_rect, pause_resp) = ui.allocate_exact_size(egui::vec2(22.0, 20.0), egui::Sense::click());
                                            let pause_active = self.pie_active && !self.playing;
                                            let pause_bg = if pause_active {
                                                egui::Color32::from_rgb(66, 54, 28)
                                            } else if pause_resp.hovered() {
                                                egui::Color32::from_rgb(62, 64, 72)
                                            } else {
                                                egui::Color32::TRANSPARENT
                                            };
                                            ui.painter().rect_filled(pause_rect, 3.0, pause_bg);
                                            let psc = pause_rect.center();
                                            let bar_col = if pause_active {
                                                egui::Color32::from_rgb(248, 202, 76)
                                            } else {
                                                egui::Color32::from_rgb(156, 160, 168)
                                            };
                                            ui.painter().rect_filled(egui::Rect::from_center_size(psc + egui::vec2(-2.8, 0.0), egui::vec2(2.6, 10.0)), 1.0, bar_col);
                                            ui.painter().rect_filled(egui::Rect::from_center_size(psc + egui::vec2(2.8, 0.0), egui::vec2(2.6, 10.0)), 1.0, bar_col);
                                            if pause_resp.on_hover_text("Pause / Resume Simulation").clicked() {
                                                self.playing = !self.playing;
                                            }

                                            // Stop square button
                                            let (stop_rect, stop_resp) = ui.allocate_exact_size(egui::vec2(22.0, 20.0), egui::Sense::click());
                                            let stop_bg = if stop_resp.hovered() && (self.pie_active || self.playing) {
                                                egui::Color32::from_rgb(76, 34, 34)
                                            } else {
                                                egui::Color32::TRANSPARENT
                                            };
                                            ui.painter().rect_filled(stop_rect, 3.0, stop_bg);
                                            let sq_col = if self.pie_active {
                                                theme::UE5_BRAND_RED
                                            } else {
                                                egui::Color32::from_rgb(122, 125, 132)
                                            };
                                            ui.painter().rect_filled(egui::Rect::from_center_size(stop_rect.center(), egui::vec2(9.0, 9.0)), 1.5, sq_col);
                                            if stop_resp.on_hover_text("Stop Play / Simulation (Esc)").clicked() {
                                                if self.pie_active {
                                                    self.pie_active = false;
                                                    self.show_hud_overlay = false;
                                                    self.set_pie_mouse_capture(false);
                                                    self.exit_pie_restore_player_start();
                                                }
                                                self.playing = false;
                                            }

                                            // Play Options (⋮ vertical dots)
                                            ui.menu_button(
                                                egui::RichText::new("⋮").size(13.0).color(egui::Color32::from_rgb(176, 180, 188)),
                                                |ui| {
                                                    ui.checkbox(&mut self.show_hud_overlay, "Show Game HUD in PIE");
                                                    if ui.button("🧩 Plugins Manager...").clicked() {
                                                        self.show_plugins_window = !self.show_plugins_window;
                                                        ui.close_menu();
                                                    }
                                                    if ui.button("⚙ Project & Engine Settings...").clicked() {
                                                        self.show_engine_settings_window = true;
                                                        ui.close_menu();
                                                    }
                                                },
                                            );
                                        });
                                    });

                                draw_vsep(ui);

                                // 8. UE5 Platforms / Standalone Export Icon
                                if crate::ue5_panels::draw_ue5_toolbar_icon_btn(
                                    ui,
                                    crate::ue5_panels::UiIconKind::Platforms,
                                    egui::Color32::from_rgb(232, 234, 240),
                                    "Platforms / Export Standalone (.exe)",
                                ) {
                                    let proj = self.project_name.clone();
                                    let pdir = self.current_project.project_dir();
                                    self.export_dialog.open_for_project(&proj, &pdir);
                                }

                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    ui.menu_button("Settings", |ui| {
                                        if ui.button("⚙ Project & Engine Settings...").clicked() {
                                            self.show_engine_settings_window = true;
                                            ui.close_menu();
                                        }
                                        ui.separator();
                                        ui.small(format!(
                                            "Movement: {:?} · Camera: {:?}",
                                            self.engine_settings.movement_mode,
                                            self.engine_settings.camera_mode
                                        ));
                                        ui.separator();
                                        if let Some(r) = self.renderer.as_mut() {
                                            if ui.button("Modern PS5 / PC Quality").clicked() {
                                                r.settings = RenderSettings::modern_ps5_preset();
                                                self.engine_settings.retro_ps1_mode = false;
                                                ui.close_menu();
                                            }
                                            if ui.button("Retro PS1 Quality").clicked() {
                                                r.settings = RenderSettings::retro_ps1_preset();
                                                self.engine_settings.retro_ps1_mode = true;
                                                ui.close_menu();
                                            }
                                            ui.separator();
                                            ui.menu_button(format!("Tone Mapper: {}", r.settings.tone_mapper.label()), |ui| {
                                                for tm in engine_render::color_grading::ToneMapperKind::ALL {
                                                    if ui.selectable_label(r.settings.tone_mapper == tm, tm.label()).clicked() {
                                                        r.settings.tone_mapper = tm;
                                                        ui.close_menu();
                                                    }
                                                }
                                            });
                                            ui.menu_button("Quality Scalability Tier", |ui| {
                                                for tier in engine_render::adaptive_quality::QualityTier::ALL {
                                                    if ui.button(tier.label()).clicked() {
                                                        engine_render::adaptive_quality::AdaptiveQualityController::apply_tier(tier, &mut r.settings);
                                                        ui.close_menu();
                                                    }
                                                }
                                            });
                                        }
                                    });
                                    ui.menu_button("Layout", |ui| {
                                        ui.small("WORKSPACE PRESETS");
                                        if ui.button("  Default UE5 Workspace").clicked() {
                                            self.apply_layout_preset("default");
                                            ui.close_menu();
                                        }
                                        if ui.button("  Blueprint Focus").clicked() {
                                            self.apply_layout_preset("blueprint");
                                            ui.close_menu();
                                        }
                                        if ui.button("  Level Design (Max Viewport)").clicked() {
                                            self.apply_layout_preset("level");
                                            ui.close_menu();
                                        }
                                        if ui.button("  Viewport Cinema (Clean 3D)").clicked() {
                                            self.apply_layout_preset("cinema");
                                            ui.close_menu();
                                        }
                                        ui.separator();
                                        ui.small("MODULAR PANELS");
                                        ui.checkbox(&mut self.show_place_actors, "Place Actors");
                                        ui.checkbox(&mut self.show_details, "Details");
                                        ui.checkbox(&mut self.show_outliner, "Outliner");
                                        ui.checkbox(&mut self.show_bottom_drawer, "Content Browser");
                                        ui.checkbox(&mut self.show_blueprint_window, "Blueprint Editor");
                                    });
                                });
                            });
                        });
                    }
                });

            // 2. VERY BOTTOM UE5 STATUS BAR (Content Drawer, Output Log, Cmd Console, GPU/MCP status)
            egui::TopBottomPanel::bottom("ue5_status_bar")
                .exact_height(26.0)
                .frame(egui::Frame::none().fill(theme::UE5_BG_DARKEST).inner_margin(egui::Margin::symmetric(6.0, 3.0)))
                .show(ui_ctx, |ui| {
                    ui.horizontal(|ui| {
                        if ui.button("Content Drawer").on_hover_text("Toggle Content Drawer (Ctrl+Space)").clicked() {
                            self.show_bottom_drawer = !self.show_bottom_drawer;
                        }
                        if ui.button("Output Log").on_hover_text("Toggle Output Log Window (Window -> Output Log)").clicked() {
                            let cur = ui_ctx.data(|d| d.get_temp::<bool>(egui::Id::new("win_output_log")).unwrap_or(false));
                            ui_ctx.data_mut(|d| d.insert_temp(egui::Id::new("win_output_log"), !cur));
                        }
                        ui.separator();
                        ui.small(">_ Cmd");
                        let resp = ui.add_sized(
                            [220.0, 18.0],
                            egui::TextEdit::singleline(&mut self.cmd_input).hint_text("Enter Console Command (lit/wireframe/ps1/palermo)"),
                        );
                        if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            let cmd = std::mem::take(&mut self.cmd_input);
                            self.execute_console_cmd(&cmd);
                        }

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let fps = latest_metrics.as_ref().map(|m| m.fps).unwrap_or(0.0);
                            ui.small(format!("Vulkan 1.3 · {} · {:.0} FPS", gpu_name, fps));
                            ui.separator();
                            ui.colored_label(theme::UE5_PLAY_GREEN, "● AI MCP :7777");
                            ui.separator();
                            // UE5 Unsaved / All Saved Status Pill (clickable to save immediately)
                            if self.project_dirty {
                                let unsaved_btn = egui::Button::new(
                                    egui::RichText::new("● Unsaved Changes")
                                        .size(11.0)
                                        .strong()
                                        .color(egui::Color32::from_rgb(255, 204, 72)),
                                )
                                .fill(egui::Color32::from_rgb(66, 48, 18))
                                .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(214, 152, 42)))
                                .rounding(egui::Rounding::same(3.0));
                                if ui
                                    .add(unsaved_btn)
                                    .on_hover_text("Ci sono modifiche non salvate nel progetto — Clicca per salvare ora (Ctrl+S)")
                                    .clicked()
                                {
                                    self.save_current_project();
                                }
                            } else {
                                ui.label(
                                    egui::RichText::new("✓ All Saved")
                                        .size(11.0)
                                        .color(egui::Color32::from_rgb(112, 198, 134)),
                                )
                                .on_hover_text("Tutte le modifiche del progetto sono salvate su disco");
                            }
                        });
                    });
                });

            // 3. UE5 SAVE-ON-EXIT CONFIRMATION MODAL
            if self.show_exit_save_dialog {
                let mut save_and_exit = false;
                let mut discard_and_exit = false;
                let mut cancel = ui_ctx.input(|i| i.key_pressed(egui::Key::Escape));

                egui::Window::new("Save Content")
                    .collapsible(false)
                    .resizable(false)
                    .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                    .fixed_size(egui::vec2(410.0, 148.0))
                    .show(ui_ctx, |ui| {
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new("⚠")
                                    .size(24.0)
                                    .color(egui::Color32::from_rgb(252, 196, 66)),
                            );
                            ui.vertical(|ui| {
                                ui.label(
                                    egui::RichText::new(format!(
                                        "Ci sono modifiche non salvate nel progetto '{}'.",
                                        self.project_name
                                    ))
                                    .strong()
                                    .size(12.5)
                                    .color(egui::Color32::WHITE),
                                );
                                ui.add_space(3.0);
                                ui.label(
                                    egui::RichText::new(
                                        "Vuoi salvare il progetto prima di chiudere RedDragonEngine?",
                                    )
                                    .size(11.5)
                                    .color(egui::Color32::from_rgb(196, 202, 214)),
                                );
                            });
                        });

                        ui.add_space(16.0);
                        ui.separator();
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.button("Cancel").clicked() {
                                    cancel = true;
                                }
                                if ui
                                    .add(
                                        egui::Button::new(
                                            egui::RichText::new("Don't Save")
                                                .color(egui::Color32::from_rgb(255, 196, 196)),
                                        )
                                        .fill(egui::Color32::from_rgb(126, 38, 38)),
                                    )
                                    .clicked()
                                {
                                    discard_and_exit = true;
                                }
                                if ui
                                    .add(
                                        egui::Button::new(
                                            egui::RichText::new("💾 Save & Exit")
                                                .strong()
                                                .color(egui::Color32::WHITE),
                                        )
                                        .fill(egui::Color32::from_rgb(0, 112, 224)),
                                    )
                                    .clicked()
                                {
                                    save_and_exit = true;
                                }
                            });
                        });
                    });

                if save_and_exit {
                    self.save_current_project();
                    self.show_exit_save_dialog = false;
                    self.confirmed_exit = true;
                } else if discard_and_exit {
                    self.project_dirty = false;
                    self.show_exit_save_dialog = false;
                    self.confirmed_exit = true;
                } else if cancel {
                    self.show_exit_save_dialog = false;
                }
            }

            // 4. UE5 "SAVE PROJECT AS..." MODAL
            let mut save_as_open = ui_ctx.data(|d| d.get_temp::<bool>(egui::Id::new("ue5_save_as_open")).unwrap_or(false));
            if save_as_open {
                let mut draft = ui_ctx.data(|d| {
                    d.get_temp::<String>(egui::Id::new("ue5_save_as_name"))
                        .unwrap_or_else(|| format!("{}_Copy", self.project_name))
                });
                let mut do_save_as = false;
                let mut cancel_as = ui_ctx.input(|i| i.key_pressed(egui::Key::Escape));

                egui::Window::new("Save Project As...")
                    .collapsible(false)
                    .resizable(false)
                    .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                    .fixed_size(egui::vec2(360.0, 128.0))
                    .show(ui_ctx, |ui| {
                        ui.label("Nuovo nome del progetto (copia completa in projects/<Nome>/):");
                        ui.add_space(4.0);
                        let te = ui.add_sized([ui.available_width(), 24.0], egui::TextEdit::singleline(&mut draft));
                        if te.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            do_save_as = true;
                        }
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.button("Cancel").clicked() {
                                    cancel_as = true;
                                }
                                if ui
                                    .add(
                                        egui::Button::new(
                                            egui::RichText::new("💾 Save As").strong().color(egui::Color32::WHITE),
                                        )
                                        .fill(egui::Color32::from_rgb(0, 112, 224)),
                                    )
                                    .clicked()
                                {
                                    do_save_as = true;
                                }
                            });
                        });
                    });

                if do_save_as {
                    self.save_project_as(&draft);
                    save_as_open = false;
                } else if cancel_as {
                    save_as_open = false;
                }
                ui_ctx.data_mut(|d| {
                    d.insert_temp(egui::Id::new("ue5_save_as_open"), save_as_open);
                    d.insert_temp(egui::Id::new("ue5_save_as_name"), draft);
                });
            }

    }
}
