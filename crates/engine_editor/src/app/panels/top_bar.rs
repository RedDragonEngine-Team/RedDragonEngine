//! UE5 Top Menu Bar, Level Tab Strip, Main Toolbar & Bottom Status Bar.

use crate::{packager, theme, BottomTab, EditorApp, EditorMode};
use engine_core::profiler::FrameMetrics;
use engine_core::world::{EntityId, World};
use engine_render::view_mode::RenderSettings;
use engine_world::geo_lidar::{import_geojson_city, sample_palermo_geojson, GeoOrigin};
use glam::Vec3;
use std::path::Path;
use std::time::Instant;

impl EditorApp {
    pub(crate) fn draw_top_and_status_bars(&mut self, ui_ctx: &egui::Context, level_name: &str, gpu_name: &str, latest_metrics: Option<&FrameMetrics>) {
            // 1. UE5 TOP BAR: Menu Bar + Level Tab + Main Toolbar
            egui::TopBottomPanel::top("ue5_menu_and_toolbar")
                .frame(egui::Frame::none().fill(theme::UE5_BG_DARK).inner_margin(egui::Margin::symmetric(6.0, 3.0)))
                .show(ui_ctx, |ui| {
                    // Row 1: UE5 Menu Bar
                    egui::menu::bar(ui, |ui| {
                        ui.colored_label(theme::UE5_ACCENT, "◆");
                        ui.menu_button("File", |ui| {
                            if ui.button("New / Open Project (Project Browser)...").clicked() {
                                self.project_browser.refresh_existing();
                                self.project_browser.open = true;
                                ui.close_menu();
                            }
                            if ui.button("Save Project (Ctrl+S)").clicked() {
                                self.save_current_project();
                                ui.close_menu();
                            }
                            if ui.button("Import Assets (3D / FBX / Textures / Audio)...").clicked() {
                                self.import_dialog.open = true;
                                ui.close_menu();
                            }
                            ui.separator();
                            if ui.button("Save Current Level (scenes/main.scene.json)").clicked() {
                                let _ = self.ctx.world.read().save_to_file(Path::new("scenes/main.scene.json"));
                                self.ctx.logger.info("Scene", "Saved scenes/main.scene.json");
                                ui.close_menu();
                            }
                            if ui.button("Open Level (scenes/main.scene.json)").clicked() {
                                if let Ok(loaded) = World::load_from_file(Path::new("scenes/main.scene.json")) {
                                    self.ctx.undo.write().push_snapshot(&self.ctx.world.read());
                                    *self.ctx.world.write() = loaded;
                                    self.ctx.logger.info("Scene", "Loaded scenes/main.scene.json");
                                }
                                ui.close_menu();
                            }
                            ui.separator();
                            if ui.button("Package Standalone Game (dist/Game.exe)").clicked() {
                                let remy_dir = Self::resolve_remy_dir();
                                match packager::package_standalone_game(
                                    &self.ctx,
                                    &self.blueprints.read(),
                                    &self.ui_widgets,
                                    &self.active_widget_name,
                                    Some(remy_dir.as_path()),
                                ) {
                                    Ok(msg) => {
                                        self.ctx.logger.info("Package", &msg);
                                        self.status_toast = Some((msg, Instant::now()));
                                    }
                                    Err(e) => {
                                        self.ctx.logger.error("Package", &e);
                                        self.status_toast = Some((format!("Package error: {}", e), Instant::now()));
                                    }
                                }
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
                            ui.checkbox(&mut self.show_bottom_drawer, "Content Browser / Drawer");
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
                            if ui.button("Blueprint Graph").clicked() {
                                self.show_bottom_drawer = true;
                                self.bottom_tab = BottomTab::Blueprints;
                                ui.close_menu();
                            }
                            if ui.button("Profiler").clicked() {
                                self.show_bottom_drawer = true;
                                self.bottom_tab = BottomTab::Profiler;
                                ui.close_menu();
                            }
                            if ui.button("AI Agents MCP (7777)").clicked() {
                                self.show_bottom_drawer = true;
                                self.bottom_tab = BottomTab::AiAgents;
                                ui.close_menu();
                            }
                            if ui.button("🎵 MetaSound Audio Middleware").clicked() {
                                self.show_metasound_window = true;
                                ui.close_menu();
                            }
                            if ui.button("🧩 Plugins Manager").clicked() {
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
                            egui::Frame::none()
                                .fill(theme::UE5_BG_DARKEST)
                                .rounding(egui::Rounding::same(3.0))
                                .inner_margin(egui::Margin::symmetric(10.0, 2.0))
                                .show(ui, |ui| {
                                    ui.small(&self.project_name);
                                });
                        });
                    });

                    // Row 2: Authentic UE5 Document Tab Strip (Level + Open Blueprints / Widgets / Settings / Tools)
                    let mut tab_to_activate: Option<crate::app::editor_tabs::EditorTab> = None;
                    let mut tab_to_close: Option<crate::app::editor_tabs::EditorTab> = None;
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 3.0;
                        for tab in &self.open_tabs {
                            let is_active = &self.active_tab == tab;
                            let fill = if is_active {
                                theme::UE5_PANEL
                            } else {
                                theme::UE5_BG_DARKEST
                            };
                            let stroke = if is_active {
                                egui::Stroke::new(1.0_f32, theme::UE5_ACCENT)
                            } else {
                                egui::Stroke::new(1.0_f32, theme::UE5_BORDER)
                            };
                            egui::Frame::none()
                                .fill(fill)
                                .stroke(stroke)
                                .rounding(egui::Rounding { nw: 5.0, ne: 5.0, sw: 0.0, se: 0.0 })
                                .inner_margin(egui::Margin::symmetric(9.0, 4.0))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        let label_txt = tab.title(level_name);
                                        let rt = if is_active {
                                            egui::RichText::new(label_txt).strong().color(egui::Color32::WHITE)
                                        } else {
                                            egui::RichText::new(label_txt).color(egui::Color32::from_gray(185))
                                        };
                                        if ui.add(egui::Label::new(rt).sense(egui::Sense::click())).clicked() {
                                            tab_to_activate = Some(tab.clone());
                                        }
                                        if tab.is_closable() {
                                            ui.add_space(4.0);
                                            let x_btn = egui::Button::new(
                                                egui::RichText::new("×").size(13.0).color(egui::Color32::from_gray(190)),
                                            )
                                            .frame(false)
                                            .min_size(egui::vec2(14.0, 14.0));
                                            if ui.add(x_btn).on_hover_text("Chiudi tab").clicked() {
                                                tab_to_close = Some(tab.clone());
                                            }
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

                    // Row 3: UE5 Main Level Toolbar (shown when on the Level tab, just like UE5!)
                    if self.active_tab == crate::app::editor_tabs::EditorTab::Level {
                    egui::Frame::none()
                        .fill(theme::UE5_PANEL)
                        .inner_margin(egui::Margin::symmetric(6.0, 4.0))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                if ui.button("Save").on_hover_text("Save Full Project to projects/<Name>/").clicked() {
                                    self.save_current_project();
                                }
                                ui.separator();
                                egui::ComboBox::from_id_salt("ue5_mode_combo")
                                    .selected_text(format!("{:?} Mode", self.editor_mode))
                                    .show_ui(ui, |ui| {
                                        ui.selectable_value(&mut self.editor_mode, EditorMode::Select, "Select Mode");
                                        ui.selectable_value(&mut self.editor_mode, EditorMode::Landscape, "Landscape Mode");
                                        ui.selectable_value(&mut self.editor_mode, EditorMode::Blockout, "Blockout Mode");
                                    });
                                let qadd_btn = egui::Button::new("+ Add Class").fill(theme::UE5_ADD_GREEN);
                                if ui.add(qadd_btn).on_hover_text("Create Blueprint Class (Pick Parent Class: Actor, Character, Pawn, Component...)").clicked() {
                                    let count = self.ctx.classes.read().classes.len();
                                    self.class_picker.open_with_parent("Actor", count);
                                }
                                if ui.button("Blueprints").on_hover_text("Open Dedicated Blueprint Graph Editor").clicked() {
                                    self.show_blueprint_window = !self.show_blueprint_window;
                                }
                                if ui.button("Behavior Tree").on_hover_text("Open UE5 Behavior Tree & Blackboard AI Editor").clicked() {
                                    self.show_bt_window = !self.show_bt_window;
                                }
                                if ui.button("🎵 MetaSound").on_hover_text("Open UE5-Style MetaSound Modular Audio Middleware").clicked() {
                                    self.show_metasound_window = !self.show_metasound_window;
                                }
                                if ui.button("✨ Niagara").on_hover_text("Open UE5-Style Modular Niagara VFX & Surface Reaction Editor").clicked() {
                                    self.open_editor_tab(crate::app::editor_tabs::EditorTab::NiagaraVfx);
                                }
                                if ui.button("🦴 AnimBP").on_hover_text("Open UE5 Animation Blueprint (ABP) Editor").clicked() {
                                    self.open_editor_tab(crate::app::editor_tabs::EditorTab::AnimBlueprint);
                                }
                                if ui.button("Plugins").on_hover_text("Open UE5 Plugins Manager").clicked() {
                                    self.show_plugins_window = !self.show_plugins_window;
                                }
                                ui.separator();
                                let pie_btn = egui::Button::new(if self.pie_active { "■ Stop PIE" } else { "▶ Play (PIE)" })
                                    .fill(if self.pie_active { theme::UE5_AXIS_X } else { theme::UE5_PLAY_GREEN });
                                if ui.add(pie_btn).on_hover_text("Play-In-Editor (WASD + Mouse Look | Shift+F1: Edit in Game | Esc: Stop)").clicked() {
                                    self.pie_active = !self.pie_active;
                                    self.show_hud_overlay = self.pie_active;
                                    self.set_pie_mouse_capture(self.pie_active);
                                    if self.pie_active {
                                        self.playing = true;
                                        self.enter_pie_at_player_start();
                                        self.status_toast = Some((
                                            "▶ Play-In-Editor | Mouse catturato — Shift+F1: Cursore | Esc: Esci".into(),
                                            Instant::now(),
                                        ));
                                        self.ctx.logger.info("PIE", "Entered Play-In-Editor (Mouse Captured | Shift+F1 release | Esc exit)");
                                    } else {
                                        self.exit_pie_restore_player_start();
                                    }
                                }
                                let play_btn = egui::Button::new(if self.playing { "⏸" } else { "▶" })
                                    .fill(if self.playing { theme::UE5_HEADER } else { theme::UE5_PLAY_GREEN });
                                if ui.add_sized([28.0, 22.0], play_btn).on_hover_text("Play / Pause Simulation").clicked() {
                                    self.playing = !self.playing;
                                }
                                if ui.button("■").on_hover_text("Pause").clicked() {
                                    self.playing = false;
                                }

                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    ui.menu_button("⚙ Settings", |ui| {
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
                                    ui.menu_button("Tools", |ui| {
                                        if ui.button("UMG UI Designer").clicked() {
                                            self.show_ui_designer_window = !self.show_ui_designer_window;
                                            self.show_hud_overlay = true;
                                            ui.close_menu();
                                        }
                                        if ui.button("Sequencer / Cutscenes").clicked() {
                                            self.show_sequencer_window = !self.show_sequencer_window;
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
                                        if ui.button("Material Editor (UE5 Nodes)").clicked() {
                                            self.show_material_editor = !self.show_material_editor;
                                            ui.close_menu();
                                        }
                                        if ui.button("Levels & Persistence").clicked() {
                                            self.show_persistence_window = !self.show_persistence_window;
                                            ui.close_menu();
                                        }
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
                        if ui.button("Content Drawer").clicked() {
                            self.show_bottom_drawer = !self.show_bottom_drawer;
                            self.bottom_tab = BottomTab::ContentBrowser;
                        }
                        if ui.button("Output Log").clicked() {
                            self.show_bottom_drawer = true;
                            self.bottom_tab = BottomTab::OutputLog;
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
                        });
                    });
                });

    }
}
