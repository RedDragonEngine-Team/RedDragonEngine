//! UE5 Bottom Drawer: Content Browser, Blueprint Graph, Output Log, Profiler & AI Agents MCP.

use crate::{blueprint_editor, theme, ue5_panels, BottomTab, DraggedAsset, EditorApp};
use egui::Color32;
use engine_core::logging::LogLevel;
use engine_core::material::PhysicalSurfaceType;
use engine_core::profiler::FrameMetrics;
use engine_core::world::World;
use engine_render::particles::ParticleEmitterConfig;
use engine_scripting::BlueprintGraph;
use glam::Vec3;
use std::path::Path;

impl EditorApp {
    pub(crate) fn draw_bottom_drawer(&mut self, ui_ctx: &egui::Context, level_name: &str, latest_metrics: Option<&FrameMetrics>) {
            // 3. BOTTOM PANEL: UE5 Content Browser (Docked OR Detachable Floating Window!)
            if self.show_bottom_drawer {
                let is_floating = self.content_floating;
                let mut draw_bottom_contents = |ui: &mut egui::Ui| {
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut self.bottom_tab, BottomTab::ContentBrowser, "Content Browser");
                        ui.selectable_value(&mut self.bottom_tab, BottomTab::Blueprints, "Blueprint Graph");
                        ui.selectable_value(&mut self.bottom_tab, BottomTab::OutputLog, "Output Log");
                        ui.selectable_value(&mut self.bottom_tab, BottomTab::Profiler, "Profiler");
                        ui.selectable_value(&mut self.bottom_tab, BottomTab::AiAgents, "AI Agents MCP");
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let lbl = if self.content_floating { "Dock" } else { "Pop-out" };
                            if ui.small_button(lbl).clicked() {
                                self.content_floating = !self.content_floating;
                            }
                        });
                    });
                    ui.separator();

                    match self.bottom_tab {
                        BottomTab::ContentBrowser => {
                            ui.horizontal(|ui| {
                                ui.scope(|ui| {
                                    ui.visuals_mut().widgets.inactive.weak_bg_fill = theme::UE5_ADD_GREEN;
                                    ui.visuals_mut().widgets.hovered.weak_bg_fill = Color32::from_rgb(48, 175, 90);
                                    ui.menu_button(egui::RichText::new(" + Add ").color(Color32::WHITE).strong(), |ui| {
                                        ui.small("CREATE FOLDER / ASSET");
                                        if ui.button("  New Folder...").clicked() {
                                            self.show_new_folder_input = true;
                                            ui.close_menu();
                                        }
                                        ui.separator();
                                        if ui.button("  Blueprint Class... (Pick Parent Class)").clicked() {
                                            let count = self.ctx.classes.read().classes.len();
                                            self.class_picker.open_with_parent("Actor", count);
                                            ui.close_menu();
                                        }
                                        if ui.button("  Character Subclass...").clicked() {
                                            let count = self.ctx.classes.read().classes.len();
                                            self.class_picker.open_with_parent("Character", count);
                                            ui.close_menu();
                                        }
                                        if ui.button("  ActorComponent Subclass...").clicked() {
                                            let count = self.ctx.classes.read().classes.len();
                                            self.class_picker.open_with_parent("ActorComponent", count);
                                            ui.close_menu();
                                        }
                                        if ui.button("  Widget Blueprint (UMG)").clicked() {
                                            self.create_and_open_widget();
                                            ui.close_menu();
                                        }
                                        ui.separator();
                                        ui.small("QUICK SPAWN BUILT-IN CLASS");
                                        for cls in ["Actor", "Pawn", "Character", "StaticMeshActor", "CameraActor", "PointLightActor", "TriggerVolume"] {
                                            if ui.button(format!("  Spawn {}", cls)).clicked() {
                                                let n = self.ctx.world.read().entities.len();
                                                let pos = Vec3::new((n as f32 % 4.0) * 1.5 - 2.0, 1.5, 2.0);
                                                if let Ok(ent) = self.ctx.classes.read().instantiate_entity(cls, format!("{}_{}", cls, n), pos) {
                                                    self.ctx.undo.write().push_snapshot(&self.ctx.world.read());
                                                    let id = self.ctx.world.write().spawn(ent);
                                                    self.selected_entity = Some(id);
                                                }
                                                ui.close_menu();
                                            }
                                        }
                                    });
                                });
                                if ui.button("+ Folder").on_hover_text("Create a real folder inside Content/").clicked() {
                                    self.show_new_folder_input = !self.show_new_folder_input;
                                }
                                if ui
                                    .add(egui::Button::new("Import").fill(theme::UE5_ACCENT))
                                    .on_hover_text("Apri UE5 Asset Import Suite (Windows File Picker, FBX, GLB, OBJ, Textures, Audio)")
                                    .clicked()
                                {
                                    self.import_dialog.open = true;
                                }
                                if ui.button("Save All").clicked() {
                                    self.save_current_project();
                                }
                                ui.separator();
                                ui.small(format!("{}  >  Content  >  {}", self.project_name, self.selected_folder));
                            });
                            if self.show_new_folder_input {
                                ui.horizontal(|ui| {
                                    ui.small("New Folder Name:");
                                    ui.add_sized([160.0, 20.0], egui::TextEdit::singleline(&mut self.new_folder_name));
                                    if ui.add(egui::Button::new("Create").fill(theme::UE5_ADD_GREEN)).clicked() {
                                        if let Ok(created) = self.current_project.create_content_folder(&self.new_folder_name) {
                                            self.content_folders = self.current_project.list_content_folders();
                                            self.selected_folder = created.clone();
                                            self.ctx.logger.info("Content", format!("Created folder Content/{}", created));
                                        }
                                        self.show_new_folder_input = false;
                                    }
                                    if ui.small_button("Cancel").clicked() {
                                        self.show_new_folder_input = false;
                                    }
                                });
                            }
                            ui.separator();

                            let avail_h = ui.available_height().max(90.0);
                            ui.horizontal(|ui| {
                                ui.allocate_ui(egui::vec2(200.0, avail_h), |ui| {
                                    egui::ScrollArea::vertical().id_salt("cb_tree").show(ui, |ui| {
                                        egui::CollapsingHeader::new("Favorites").default_open(true).show(ui, |ui| {
                                            let favs = self.current_project.favorite_folders.clone();
                                            if favs.is_empty() {
                                                ui.small("(Right-click a folder -> Add to Favorites)");
                                            } else {
                                                for fav in favs {
                                                    if ui.selectable_label(self.selected_folder == fav, format!("* {}", fav)).clicked() {
                                                        self.selected_folder = fav;
                                                    }
                                                }
                                            }
                                        });
                                        egui::CollapsingHeader::new(&self.project_name).default_open(true).show(ui, |ui| {
                                            egui::CollapsingHeader::new("All").default_open(true).show(ui, |ui| {
                                                egui::CollapsingHeader::new("Content").default_open(true).show(ui, |ui| {
                                                    if ui.selectable_label(self.selected_folder == "All Content", "> (Root)").clicked() {
                                                        self.selected_folder = "All Content".into();
                                                    }
                                                    let folders = self.content_folders.clone();
                                                    for f in folders {
                                                        if ui.selectable_label(self.selected_folder == f, format!("> {}", f)).clicked() {
                                                            self.selected_folder = f;
                                                        }
                                                    }
                                                });
                                            });
                                        });
                                    });
                                });
                                ui.separator();
                                ui.vertical(|ui| {
                                    ui.horizontal_wrapped(|ui| {
                                        if self.selected_folder != "All Content"
                                            && ui.small_button("< All Content").clicked()
                                        {
                                            self.selected_folder = "All Content".into();
                                        }
                                        ui.add_sized(
                                            [190.0, 20.0],
                                            egui::TextEdit::singleline(&mut self.content_search).hint_text("Search Assets..."),
                                        );
                                        // UE5 Color-Coded Asset Type Filter Pills
                                        for (lbl, folder, col) in [
                                            ("All", "All Content", Color32::from_rgb(76, 84, 98)),
                                            ("Blueprints", "Blueprints", Color32::from_rgb(38, 114, 212)),
                                            ("Materials", "Materials", Color32::from_rgb(56, 168, 92)),
                                            ("Meshes", "Meshes", Color32::from_rgb(42, 168, 198)),
                                            ("Textures", "Textures", Color32::from_rgb(206, 72, 82)),
                                            ("UI", "UI", Color32::from_rgb(208, 164, 48)),
                                        ] {
                                            let active = self.selected_folder == folder;
                                            let fill = if active {
                                                col
                                            } else {
                                                Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 45)
                                            };
                                            if ui.add(egui::Button::new(egui::RichText::new(lbl).small()).fill(fill)).clicked() {
                                                self.selected_folder = folder.into();
                                            }
                                        }
                                        if ui.small_button(if self.cb_list_view { "Grid" } else { "List" }).on_hover_text("Toggle Grid / List View").clicked() {
                                            self.cb_list_view = !self.cb_list_view;
                                        }
                                        if ui.small_button("Explorer").on_hover_text("Open Content/ in Windows File Explorer").clicked() {
                                            let dir = self.current_project.content_dir();
                                            let _ = std::fs::create_dir_all(&dir);
                                            let _ = std::process::Command::new("explorer").arg(dir).spawn();
                                        }
                                    });
                                    if let Some((old_name, mut draft)) = self.renaming_folder.clone() {
                                        ui.horizontal(|ui| {
                                            ui.small(format!("Rename '{}':", old_name));
                                            ui.add_sized([150.0, 20.0], egui::TextEdit::singleline(&mut draft));
                                            let mut done = false;
                                            if ui.add(egui::Button::new("Apply").fill(theme::UE5_ADD_GREEN)).clicked() {
                                                if let Ok(renamed) = self.current_project.rename_content_folder(&old_name, &draft) {
                                                    self.content_folders = self.current_project.list_content_folders();
                                                    if self.selected_folder == old_name {
                                                        self.selected_folder = renamed.clone();
                                                    }
                                                    let _ = self.current_project.save_manifest();
                                                    self.show_toast(format!("Rinominata cartella '{}' -> '{}'", old_name, renamed));
                                                }
                                                done = true;
                                            }
                                            if ui.small_button("Cancel").clicked() {
                                                done = true;
                                            }
                                            self.renaming_folder = if done { None } else { Some((old_name, draft)) };
                                        });
                                    }
                                    ui.add_space(4.0);
                                    egui::ScrollArea::vertical().id_salt("cb_grid").show(ui, |ui| {
                                        let q = self.content_search.to_lowercase();
                                        match self.selected_folder.as_str() {
                                            "Blueprints" => {
                                                // Pure UE5 Blueprints folder: ONLY project Blueprint Classes & Blueprint Graphs!
                                                let mut bp_items: Vec<(String, String, bool)> = Vec::new();
                                                {
                                                    let reg = self.ctx.classes.read();
                                                    for cdef in reg.classes.values() {
                                                        if cdef.category == engine_core::actor_class::ClassCategory::Custom {
                                                            let parent = cdef.parent.clone().unwrap_or_else(|| "Actor".into());
                                                            bp_items.push((cdef.name.clone(), format!("BP ({})", parent), cdef.placeable));
                                                        }
                                                    }
                                                }
                                                {
                                                    let lib = self.blueprints.read();
                                                    for gname in lib.graphs.keys() {
                                                        if !bp_items.iter().any(|(n, _, _)| n == gname) {
                                                            bp_items.push((gname.clone(), "Blueprint Graph".into(), false));
                                                        }
                                                    }
                                                }
                                                ui.horizontal_wrapped(|ui| {
                                                    for (name, subtitle, placeable) in &bp_items {
                                                        if !q.is_empty() && !name.to_lowercase().contains(&q) { continue; }
                                                        let selected = self.selected_asset_name.as_deref() == Some(name.as_str());
                                                        let resp = ue5_panels::draw_ue5_asset_tile(
                                                            ui,
                                                            name,
                                                            subtitle,
                                                            "BP",
                                                            theme::UE5_ASSET_BP,
                                                            None,
                                                            selected,
                                                        );
                                                        if resp.clicked() {
                                                            self.selected_asset_name = Some(name.clone());
                                                        }
                                                        if resp.drag_started() {
                                                            self.dragged_asset = Some(DraggedAsset::Blueprint(name.clone()));
                                                        }
                                                        if resp.double_clicked() {
                                                            if !self.blueprints.read().graphs.contains_key(name) {
                                                                self.blueprints.write().insert(BlueprintGraph::new(name));
                                                            }
                                                            self.active_blueprint_name = name.clone();
                                                            self.show_blueprint_window = true;
                                                        }
                                                        resp.context_menu(|ui| {
                                                            if ui.button("Open Blueprint Editor").clicked() {
                                                                if !self.blueprints.read().graphs.contains_key(name) {
                                                                    self.blueprints.write().insert(BlueprintGraph::new(name));
                                                                }
                                                                self.active_blueprint_name = name.clone();
                                                                self.show_blueprint_window = true;
                                                                ui.close_menu();
                                                            }
                                                            if *placeable && ui.button("Spawn Instance in Level").clicked() {
                                                                let n = self.ctx.world.read().entities.len();
                                                                let pos = Vec3::new((n as f32 % 4.0) * 1.6 - 2.0, 1.5, 2.0);
                                                                if let Ok(ent) = self.ctx.classes.read().instantiate_entity(name, format!("{}_{}", name, n), pos) {
                                                                    self.ctx.undo.write().push_snapshot(&self.ctx.world.read());
                                                                    let id = self.ctx.world.write().spawn(ent);
                                                                    self.selected_entity = Some(id);
                                                                }
                                                                ui.close_menu();
                                                            }
                                                            if self.ctx.classes.read().get(name).is_some()
                                                                && ui.button("Create Child Blueprint Class...").clicked()
                                                            {
                                                                let count = self.ctx.classes.read().classes.len();
                                                                self.class_picker.open_with_parent(name, count);
                                                                ui.close_menu();
                                                            }
                                                        });
                                                    }
                                                });
                                                ui.small("Double-click any Blueprint to open Blueprint Editor | Right-click to Spawn or Create Child Class | Use '+ Add' to create new Blueprints.");
                                            }
                                            "Meshes" => {
                                                let meshes: Vec<(String, usize)> = self
                                                    .ctx
                                                    .meshes
                                                    .read()
                                                    .iter()
                                                    .map(|(k, m)| (k.clone(), m.triangle_count()))
                                                    .collect();
                                                ui.horizontal_wrapped(|ui| {
                                                    for (mn, tris) in meshes {
                                                        if !q.is_empty() && !mn.to_lowercase().contains(&q) { continue; }
                                                        let selected = self.selected_asset_name.as_deref() == Some(mn.as_str());
                                                        let kind_lbl = if mn.starts_with("SK_") {
                                                            format!("Skeletal · {}t", tris)
                                                        } else {
                                                            format!("StaticMesh · {}t", tris)
                                                        };
                                                        let resp = ue5_panels::draw_ue5_asset_tile(
                                                            ui,
                                                            &mn,
                                                            &kind_lbl,
                                                            "3D",
                                                            theme::UE5_ASSET_MESH,
                                                            None,
                                                            selected,
                                                        );
                                                        if resp.clicked() {
                                                            self.selected_asset_name = Some(mn.clone());
                                                        }
                                                        if resp.drag_started() {
                                                            self.dragged_asset = Some(DraggedAsset::Mesh(mn.clone()));
                                                        }
                                                        if resp.double_clicked() {
                                                            self.open_editor_tab(crate::app::editor_tabs::EditorTab::StaticMeshEditor(mn.clone()));
                                                        }
                                                        resp.context_menu(|ui| {
                                                            if ui.button("🧊 Open Static Mesh Editor (Collisions & Nanite)").clicked() {
                                                                self.open_editor_tab(crate::app::editor_tabs::EditorTab::StaticMeshEditor(mn.clone()));
                                                                ui.close_menu();
                                                            }
                                                            if ui.button("Spawn in Level").clicked() {
                                                                self.spawn_actor(&mn, &mn, "metal", Vec3::new(0.0, 1.5, 2.0), "StaticMeshActor");
                                                                ui.close_menu();
                                                            }
                                                        });
                                                    }
                                                });
                                                ui.small("Double-click any 3D Mesh to open Static Mesh Editor (Collisions/Sockets/Nanite) | Drag into Viewport to spawn.");
                                            }
                                            "Materials" => {
                                                let mats: Vec<(String, [f32; 4], String)> = self
                                                    .ctx
                                                    .materials
                                                    .read()
                                                    .list()
                                                    .into_iter()
                                                    .map(|m| (m.name.clone(), m.base_color, format!("{:?}", m.physical.surface_type)))
                                                    .collect();
                                                ui.horizontal_wrapped(|ui| {
                                                    for (mname, col, surf) in mats {
                                                        if !q.is_empty() && !mname.to_lowercase().contains(&q) { continue; }
                                                        let swatch = Color32::from_rgb(
                                                            (col[0] * 255.0) as u8,
                                                            (col[1] * 255.0) as u8,
                                                            (col[2] * 255.0) as u8,
                                                        );
                                                        let selected = self.selected_asset_name.as_deref() == Some(mname.as_str());
                                                        let resp = ue5_panels::draw_ue5_asset_tile(
                                                            ui,
                                                            &mname,
                                                            &surf,
                                                            "M",
                                                            theme::UE5_ASSET_MAT,
                                                            Some(swatch),
                                                            selected,
                                                        );
                                                        if resp.clicked() {
                                                            self.selected_asset_name = Some(mname.clone());
                                                            if let Some(sel) = self.selected_entity {
                                                                if let Some(e) = self.ctx.world.write().get_mut(sel) {
                                                                    e.material = Some(mname.clone());
                                                                }
                                                            }
                                                        }
                                                        if resp.drag_started() {
                                                            self.dragged_asset = Some(DraggedAsset::Material(mname.clone()));
                                                        }
                                                        if resp.double_clicked() {
                                                            self.mat_editor_state.active_material = mname.clone();
                                                            self.show_material_editor = true;
                                                        }
                                                    }
                                                });
                                                ui.small("Click any PBR/Physical Material sphere to apply it to the selected Actor.");
                                            }
                                            "Audio" => {
                                                ui.horizontal_wrapped(|ui| {
                                                    for (aname, st) in [
                                                        ("MS_Impact_Wood", PhysicalSurfaceType::Wood),
                                                        ("MS_Impact_Metal", PhysicalSurfaceType::Metal),
                                                        ("MS_Impact_Rock", PhysicalSurfaceType::Rock),
                                                        ("MS_Impact_Glass", PhysicalSurfaceType::Glass),
                                                        ("MS_Impact_Fluid", PhysicalSurfaceType::Fluid),
                                                        ("MS_Impact_Dirt", PhysicalSurfaceType::Dirt),
                                                    ] {
                                                        if !q.is_empty() && !aname.to_lowercase().contains(&q) { continue; }
                                                        let selected = self.selected_asset_name.as_deref() == Some(aname);
                                                        let resp = ue5_panels::draw_ue5_asset_tile(
                                                            ui,
                                                            aname,
                                                            "MetaSound",
                                                            "♪",
                                                            theme::UE5_ASSET_AUDIO,
                                                            None,
                                                            selected,
                                                        );
                                                        if resp.clicked() {
                                                            self.selected_asset_name = Some(aname.into());
                                                            self.audio_mixer.play_surface_impact(st);
                                                        }
                                                    }
                                                });
                                                ui.small("Click any MetaSound Audio asset to synthesize & preview live via Windows WASAPI.");
                                            }
                                            "Particles" => {
                                                ui.horizontal_wrapped(|ui| {
                                                    for (vfx_name, desc) in [
                                                        ("NS_BrazierFire", "Niagara Fire"),
                                                        ("NS_MetalSparks", "Niagara Sparks"),
                                                        ("NS_DustMotes", "Niagara Dust"),
                                                    ] {
                                                        if !q.is_empty() && !vfx_name.to_lowercase().contains(&q) { continue; }
                                                        let selected = self.selected_asset_name.as_deref() == Some(vfx_name);
                                                        let resp = ue5_panels::draw_ue5_asset_tile(
                                                            ui,
                                                            vfx_name,
                                                            desc,
                                                            "FX",
                                                            theme::UE5_ASSET_VFX,
                                                            None,
                                                            selected,
                                                        );
                                                        if resp.clicked() {
                                                            self.selected_asset_name = Some(vfx_name.into());
                                                        }
                                                        if resp.drag_started() {
                                                            self.dragged_asset = Some(DraggedAsset::Particle(vfx_name.into()));
                                                        }
                                                        if resp.double_clicked() {
                                                            self.niagara.add_emitter(ParticleEmitterConfig {
                                                                name: format!("{}_{}", vfx_name, self.niagara.emitters.len()),
                                                                position: Vec3::new(1.5, 1.0, 1.5),
                                                                ..Default::default()
                                                            });
                                                            self.ctx.logger.info("Niagara", format!("Spawned VFX '{}'", vfx_name));
                                                        }
                                                    }
                                                });
                                                ui.small("Double-click any Niagara System asset to spawn it in the Level.");
                                            }
                                            "Maps" => {
                                                ui.horizontal_wrapped(|ui| {
                                                    let resp = ue5_panels::draw_ue5_asset_tile(
                                                        ui,
                                                        level_name,
                                                        "Level Map",
                                                        "MAP",
                                                        theme::UE5_ASSET_MAP,
                                                        None,
                                                        self.selected_asset_name.as_deref() == Some(level_name),
                                                    );
                                                    if resp.double_clicked() {
                                                        if let Ok(loaded) = World::load_from_file(Path::new("scenes/main.scene.json")) {
                                                            *self.ctx.world.write() = loaded;
                                                            self.ctx.logger.info("Scene", "Reloaded scenes/main.scene.json");
                                                        }
                                                    }
                                                });
                                                ui.small("Double-click a Map asset to load it from scenes/main.scene.json.");
                                            }
                                            "UI" => {
                                                let widget_list: Vec<(String, usize)> = self
                                                    .ui_widgets
                                                    .iter()
                                                    .map(|(n, t)| (n.clone(), t.widgets.len()))
                                                    .collect();
                                                let mut del_widget: Option<String> = None;
                                                ui.horizontal_wrapped(|ui| {
                                                    for (wname, count) in widget_list {
                                                        if !q.is_empty() && !wname.to_lowercase().contains(&q) { continue; }
                                                        let desc = format!("Widget ({} el)", count);
                                                        let resp = ue5_panels::draw_ue5_asset_tile(
                                                            ui,
                                                            &wname,
                                                            &desc,
                                                            "UI",
                                                            theme::UE5_ASSET_UI,
                                                            None,
                                                            self.selected_asset_name.as_deref() == Some(wname.as_str()),
                                                        );
                                                        if resp.clicked() {
                                                            self.selected_asset_name = Some(wname.clone());
                                                        }
                                                        if resp.double_clicked() {
                                                            self.active_widget_name = wname.clone();
                                                            self.ui_designer_state.selected_widget = None;
                                                            self.show_ui_designer_window = true;
                                                        }
                                                        resp.context_menu(|ui| {
                                                            if ui.button(format!("Open {}", wname)).clicked() {
                                                                self.active_widget_name = wname.clone();
                                                                self.ui_designer_state.selected_widget = None;
                                                                self.show_ui_designer_window = true;
                                                                ui.close_menu();
                                                            }
                                                            if ui.button("Preview in Viewport").clicked() {
                                                                self.active_widget_name = wname.clone();
                                                                self.show_hud_overlay = true;
                                                                ui.close_menu();
                                                            }
                                                            if self.ui_widgets.len() > 1 && ui.button("Delete Widget").clicked() {
                                                                del_widget = Some(wname.clone());
                                                                ui.close_menu();
                                                            }
                                                        });
                                                    }
                                                });
                                                if let Some(dw) = del_widget {
                                                    self.ui_widgets.remove(&dw);
                                                    if self.active_widget_name == dw {
                                                        if let Some(first) = self.ui_widgets.keys().next().cloned() {
                                                            self.active_widget_name = first;
                                                        }
                                                    }
                                                }
                                                ui.small("Double-click any Widget Blueprint to open that specific widget | Use '+ Add' -> 'Widget Blueprint' to create a new one.");
                                            }
                                            "Props" => {
                                                let prefab_names: Vec<(String, String)> = self
                                                    .ctx
                                                    .prefabs
                                                    .read()
                                                    .list()
                                                    .into_iter()
                                                    .map(|p| (p.name.clone(), p.category.clone()))
                                                    .collect();
                                                ui.horizontal_wrapped(|ui| {
                                                    for (pname, cat) in prefab_names {
                                                        if !q.is_empty() && !pname.to_lowercase().contains(&q) { continue; }
                                                        let selected = self.selected_asset_name.as_deref() == Some(pname.as_str());
                                                        let resp = ue5_panels::draw_ue5_asset_tile(
                                                            ui,
                                                            &pname,
                                                            &cat,
                                                            "PF",
                                                            theme::UE5_ASSET_PROP,
                                                            None,
                                                            selected,
                                                        );
                                                        if resp.clicked() {
                                                            self.selected_asset_name = Some(pname.clone());
                                                        }
                                                        if resp.drag_started() {
                                                            self.dragged_asset = Some(DraggedAsset::Prefab(pname.clone()));
                                                        }
                                                        if resp.double_clicked() {
                                                            if let Some(pf) = self.ctx.prefabs.read().prefabs.get(&pname).cloned() {
                                                                self.ctx.undo.write().push_snapshot(&self.ctx.world.read());
                                                                let ids = pf.spawn_into(&mut self.ctx.world.write(), Vec3::new(0.0, 1.0, 2.5));
                                                                if let Some(&first) = ids.first() {
                                                                    self.selected_entity = Some(first);
                                                                }
                                                            }
                                                        }
                                                    }
                                                });
                                                ui.small("Double-click any Prefab asset to spawn an instance in the 3D Viewport.");
                                            }
                                            _ => {
                                                let folders = self.content_folders.clone();
                                                if folders.is_empty() {
                                                    ui.label("Cartella Content vuota (Progetto Blank).");
                                                    ui.small("Clicca '+ Folder' per creare le tue cartelle, oppure '+ Add' -> 'Blueprint Class...' / 'Widget Blueprint' per iniziare!");
                                                } else {
                                                    let mut del_folder: Option<String> = None;
                                                    let mut set_color: Option<(String, [u8; 3])> = None;
                                                    let mut toggle_fav: Option<String> = None;
                                                    let folder_colors = self.current_project.folder_colors.clone();
                                                    let favs = self.current_project.favorite_folders.clone();

                                                    let draw_folder_item = |ui: &mut egui::Ui, f: &String, is_list: bool, selected_folder: &mut String, renaming: &mut Option<(String, String)>, del_f: &mut Option<String>, set_c: &mut Option<(String, [u8; 3])>, tog_f: &mut Option<String>| {
                                                        let col = folder_colors
                                                            .get(f)
                                                            .map(|&[r, g, b]| Color32::from_rgb(r, g, b))
                                                            .unwrap_or(theme::UE5_FOLDER_GOLD);
                                                        let resp = if is_list {
                                                            ui.horizontal(|ui| {
                                                                ui.colored_label(col, "■");
                                                                ui.selectable_label(*selected_folder == *f, f)
                                                            }).inner
                                                        } else {
                                                            ue5_panels::draw_ue5_folder_tile_colored(ui, f, col, *selected_folder == *f)
                                                        };
                                                        if resp.clicked() {
                                                            *selected_folder = f.clone();
                                                        }
                                                        resp.context_menu(|ui| {
                                                            if ui.button("Open Folder").clicked() {
                                                                *selected_folder = f.clone();
                                                                ui.close_menu();
                                                            }
                                                            if ui.button("Rename Folder (F2)").clicked() {
                                                                *renaming = Some((f.clone(), f.clone()));
                                                                ui.close_menu();
                                                            }
                                                            ui.menu_button("Set Folder Color", |ui| {
                                                                for (cname, rgb) in [
                                                                    ("Gold (Default)", [190, 152, 88]),
                                                                    ("Blue", [48, 132, 235]),
                                                                    ("Green", [56, 186, 92]),
                                                                    ("Red", [220, 68, 68]),
                                                                    ("Purple", [165, 92, 225]),
                                                                    ("Teal", [56, 192, 178]),
                                                                    ("Orange", [235, 140, 48]),
                                                                ] {
                                                                    if ui.button(cname).clicked() {
                                                                        *set_c = Some((f.clone(), rgb));
                                                                        ui.close_menu();
                                                                    }
                                                                }
                                                            });
                                                            let is_fav = favs.contains(f);
                                                            if ui.button(if is_fav { "Remove from Favorites" } else { "Add to Favorites" }).clicked() {
                                                                *tog_f = Some(f.clone());
                                                                ui.close_menu();
                                                            }
                                                            ui.separator();
                                                            if ui.button("Delete Folder").clicked() {
                                                                *del_f = Some(f.clone());
                                                                ui.close_menu();
                                                            }
                                                        });
                                                    };

                                                    if self.cb_list_view {
                                                        for f in &folders {
                                                            if !q.is_empty() && !f.to_lowercase().contains(&q) { continue; }
                                                            draw_folder_item(ui, f, true, &mut self.selected_folder, &mut self.renaming_folder, &mut del_folder, &mut set_color, &mut toggle_fav);
                                                        }
                                                    } else {
                                                        ui.horizontal_wrapped(|ui| {
                                                            for f in &folders {
                                                                if !q.is_empty() && !f.to_lowercase().contains(&q) { continue; }
                                                                draw_folder_item(ui, f, false, &mut self.selected_folder, &mut self.renaming_folder, &mut del_folder, &mut set_color, &mut toggle_fav);
                                                            }
                                                        });
                                                    }

                                                    if let Some((fnm, rgb)) = set_color {
                                                        self.current_project.folder_colors.insert(fnm, rgb);
                                                        let _ = self.current_project.save_manifest();
                                                    }
                                                    if let Some(fnm) = toggle_fav {
                                                        if let Some(pos) = self.current_project.favorite_folders.iter().position(|x| x == &fnm) {
                                                            self.current_project.favorite_folders.remove(pos);
                                                        } else {
                                                            self.current_project.favorite_folders.push(fnm);
                                                        }
                                                        let _ = self.current_project.save_manifest();
                                                    }
                                                    if self.selected_folder != "All Content" {
                                                        ui.horizontal(|ui| {
                                                            ui.small(format!("Folder: Content/{}", self.selected_folder));
                                                            if ui.small_button("Rename").clicked() {
                                                                self.renaming_folder = Some((self.selected_folder.clone(), self.selected_folder.clone()));
                                                            }
                                                            if ui.small_button("Delete").clicked() {
                                                                del_folder = Some(self.selected_folder.clone());
                                                            }
                                                        });
                                                    } else {
                                                        ui.small(format!(
                                                            "{} cartelle in projects/{}/Content/ (Click destro su una cartella per Rinomina, Colore, Preferiti o Elimina)",
                                                            folders.len(),
                                                            self.project_name
                                                        ));
                                                    }
                                                    if let Some(df) = del_folder {
                                                        let _ = self.current_project.delete_content_folder(&df);
                                                        self.content_folders = self.current_project.list_content_folders();
                                                        self.selected_folder = "All Content".into();
                                                    }
                                                }
                                            }
                                        }
                                    });
                                });
                            });
                        }
                        BottomTab::Blueprints => {
                            let bp_names: Vec<String> = self.blueprints.read().graphs.keys().cloned().collect();
                            ui.horizontal(|ui| {
                                egui::ComboBox::from_id_salt("bp_switcher")
                                    .selected_text(&self.active_blueprint_name)
                                    .show_ui(ui, |ui| {
                                        for bn in &bp_names {
                                            ui.selectable_value(&mut self.active_blueprint_name, bn.clone(), bn);
                                        }
                                    });
                                if ui.small_button("+ New BP").clicked() {
                                    let new_name = format!("BP_Custom_{}", bp_names.len() + 1);
                                    self.blueprints.write().insert(BlueprintGraph::new(&new_name));
                                    self.active_blueprint_name = new_name;
                                }
                                let recent_hooks = self.ctx.hooks.recent_hooks();
                                if let Some((last_h, last_s)) = recent_hooks.last() {
                                    ui.small(format!("Last Hook: {} (from {})", last_h, last_s));
                                }
                            });
                            let mut lib = self.blueprints.write();
                            if let Some(graph) = lib.graphs.get_mut(&self.active_blueprint_name) {
                                blueprint_editor::draw_blueprint_editor(ui, graph, &mut self.bp_state, &self.ctx);
                            }
                        }
                        BottomTab::OutputLog => {
                            egui::ScrollArea::vertical().show(ui, |ui| {
                                for entry in self.ctx.logger.filter(LogLevel::Info, "").iter().rev().take(40) {
                                    ui.monospace(format!(
                                        "[{}][{:?}][{}] {}",
                                        entry.timestamp.format("%H:%M:%S"),
                                        entry.level,
                                        entry.category,
                                        entry.message
                                    ));
                                }
                            });
                        }
                        BottomTab::Profiler => {
                            if let Some(m) = &latest_metrics {
                                ui.label(format!(
                                    "Frame: {:.2} ms ({:.1} FPS) | Draw Calls: {} | Triangles: {} | Actors: {} | Physics: {} | Niagara: {}",
                                    m.total_frame_ms, m.fps, m.draw_calls, m.triangles, m.entity_count, m.physics_bodies, m.active_particles
                                ));
                                for s in &m.scopes {
                                    ui.monospace(format!("  {:<28} [{:<10}] {:6.3} ms ({} calls)", s.name, s.category, s.duration_ms, s.calls));
                                }
                            }
                        }
                        BottomTab::AiAgents => {
                            self.draw_ai_agents_hub(ui);
                        }
                    }
                };

                let (cb_t, cb_frame) = ue5_panels::animate_window_open(ui_ctx, "content_browser_float", is_floating);
                if is_floating {
                    egui::Window::new("Content Browser & Tools")
                        .frame(cb_frame)
                        .default_size([760.0, 260.0])
                        .resizable(true)
                        .show(ui_ctx, |ui| {
                            ui.multiply_opacity(cb_t);
                            draw_bottom_contents(ui);
                        });
                } else {
                    egui::TopBottomPanel::bottom("ue5_content_browser")
                        .default_height(215.0)
                        .resizable(true)
                        .show(ui_ctx, draw_bottom_contents);
                }
            }

    }
}
