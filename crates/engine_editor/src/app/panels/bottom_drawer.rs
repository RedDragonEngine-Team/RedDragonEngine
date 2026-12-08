//! UE5 Bottom Drawer: Content Browser, Blueprint Graph, Output Log, Profiler & AI Agents MCP.

use crate::{theme, ue5_panels, DraggedAsset, EditorApp};
use egui::Color32;
use engine_core::logging::LogLevel;
use engine_core::material::PhysicalSurfaceType;
use engine_core::profiler::FrameMetrics;
use engine_core::world::World;
use engine_render::particles::ParticleEmitterConfig;
use engine_scripting::BlueprintGraph;
use glam::Vec3;

impl EditorApp {
    pub(crate) fn draw_bottom_drawer(&mut self, ui_ctx: &egui::Context, level_name: &str, latest_metrics: Option<&FrameMetrics>) {
            // Unreal Engine 5 shortcut: Ctrl+Space toggles Content Drawer!
            if ui_ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::Space)) {
                self.show_bottom_drawer = !self.show_bottom_drawer;
            }

            // 3. CONTENT DRAWER / CONTENT BROWSER (UE5.9 Modes: Drawer | Dock in Layout | Dock to Sidebar | Float)
            let dock_mode_id = egui::Id::new("ue5_content_drawer_dock_mode");
            // 0 = Drawer (UE5 overlay), 1 = DockedBottom, 2 = DockedSidebar, 3 = Floating
            let mut dock_mode: u8 = ui_ctx.data(|d| {
                d.get_temp::<u8>(dock_mode_id)
                    .unwrap_or(if self.content_floating { 3 } else { 1 })
            });
            if self.content_floating && dock_mode != 3 {
                dock_mode = 3;
            }

            if self.show_bottom_drawer {
                let mut next_dock_mode = dock_mode;
                let mut draw_content_browser = |ui: &mut egui::Ui| {
                    egui::Frame::none()
                        .fill(theme::UE5_BG_DARKEST)
                        .inner_margin(egui::Margin::symmetric(6.0, 3.0))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.colored_label(theme::UE5_FOLDER_GOLD, "■");
                                let title = if next_dock_mode == 0 { "Content Drawer" } else { "Content Browser" };
                                ui.label(egui::RichText::new(title).size(12.0).strong().color(Color32::from_rgb(232, 234, 238)));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    if ui
                                        .add(egui::Button::new(egui::RichText::new("×").size(12.0).color(theme::UE5_TEXT_MUTED)).frame(false))
                                        .on_hover_text("Close Content Drawer (Ctrl+Space)")
                                        .clicked()
                                    {
                                        self.show_bottom_drawer = false;
                                    }
                                    if ui
                                        .add(egui::Button::new(egui::RichText::new("Float").size(10.5).color(if next_dock_mode == 3 { theme::UE5_ACCENT } else { theme::UE5_TEXT_MUTED })).frame(false))
                                        .on_hover_text("Pop out as movable Floating Window")
                                        .clicked()
                                    {
                                        next_dock_mode = 3;
                                        self.content_floating = true;
                                    }
                                    if ui
                                        .add(egui::Button::new(egui::RichText::new("Dock to Sidebar").size(10.5).color(if next_dock_mode == 2 { theme::UE5_ACCENT } else { theme::UE5_TEXT_MUTED })).frame(false))
                                        .on_hover_text("Dock Content Browser to Left Sidebar")
                                        .clicked()
                                    {
                                        next_dock_mode = 2;
                                        self.content_floating = false;
                                    }
                                    if next_dock_mode != 1 {
                                        if ui
                                            .add(egui::Button::new(egui::RichText::new("Dock in Layout").size(10.5).color(Color32::from_rgb(218, 224, 234))).fill(theme::UE5_HEADER))
                                            .on_hover_text("Dock Content Browser permanently under Viewport")
                                            .clicked()
                                        {
                                            next_dock_mode = 1;
                                            self.content_floating = false;
                                        }
                                    } else if ui
                                        .add(egui::Button::new(egui::RichText::new("Drawer").size(10.5).color(theme::UE5_TEXT_MUTED)).frame(false))
                                        .on_hover_text("Switch to UE5 Overlay Content Drawer (Ctrl+Space)")
                                        .clicked()
                                    {
                                        next_dock_mode = 0;
                                        self.content_floating = false;
                                    }
                                });
                            });
                        });
                    ui.add_space(2.0);

                    {
                            ui.horizontal(|ui| {
                                ui.scope(|ui| {
                                    ui.visuals_mut().widgets.inactive.weak_bg_fill = theme::UE5_ADD_GREEN;
                                    ui.visuals_mut().widgets.hovered.weak_bg_fill = Color32::from_rgb(48, 175, 90);
                                    ui.menu_button(egui::RichText::new(" + Add ").color(Color32::WHITE).strong(), |ui| {
                                        self.draw_ue5_content_context_menu(ui);
                                    });
                                });
                                if ue5_panels::draw_icon_button(
                                    ui,
                                    ue5_panels::UiIconKind::Folder,
                                    theme::UE5_FOLDER_GOLD,
                                    "New Folder",
                                    None,
                                    "Create a real folder inside Content/",
                                ) {
                                    self.show_new_folder_input = !self.show_new_folder_input;
                                }
                                if ue5_panels::draw_icon_button(
                                    ui,
                                    ue5_panels::UiIconKind::Import,
                                    Color32::WHITE,
                                    "Import",
                                    Some(theme::UE5_ACCENT),
                                    "Open UE5 Asset Import Suite (FBX, GLB, OBJ, Textures, Audio)",
                                ) {
                                    self.import_dialog.open = true;
                                }
                                if ue5_panels::draw_icon_button(
                                    ui,
                                    ue5_panels::UiIconKind::Save,
                                    Color32::from_rgb(122, 188, 252),
                                    "Save All",
                                    None,
                                    "Save Full Project",
                                ) {
                                    self.save_current_project();
                                }
                                ui.separator();
                                // Clickable UE5 Breadcrumb Path (`MyProject > Content > Folder > Subfolder`) + Up button
                                ui.small(egui::RichText::new(&self.project_name).color(theme::UE5_TEXT_MUTED));
                                ui.small(egui::RichText::new(">").color(theme::UE5_TEXT_MUTED));
                                if ui
                                    .add(
                                        egui::Button::new(
                                            egui::RichText::new("Content")
                                                .small()
                                                .color(if self.selected_folder == "All Content" {
                                                    Color32::WHITE
                                                } else {
                                                    Color32::from_rgb(168, 198, 236)
                                                }),
                                        )
                                        .frame(false),
                                    )
                                    .clicked()
                                {
                                    self.selected_folder = "All Content".into();
                                }
                                if self.selected_folder != "All Content" {
                                    let segs: Vec<String> = self
                                        .selected_folder
                                        .split('/')
                                        .filter(|s| !s.is_empty())
                                        .map(|s| s.to_string())
                                        .collect();
                                    let mut accum = String::new();
                                    for (i, seg) in segs.iter().enumerate() {
                                        if !accum.is_empty() {
                                            accum.push('/');
                                        }
                                        accum.push_str(seg);
                                        ui.small(egui::RichText::new(">").color(theme::UE5_TEXT_MUTED));
                                        let is_last = i + 1 == segs.len();
                                        let target = accum.clone();
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    egui::RichText::new(seg)
                                                        .small()
                                                        .color(if is_last {
                                                            Color32::WHITE
                                                        } else {
                                                            Color32::from_rgb(168, 198, 236)
                                                        }),
                                                )
                                                .frame(false),
                                            )
                                            .clicked()
                                        {
                                            self.selected_folder = target;
                                        }
                                    }
                                    if ui
                                        .small_button("↑ Up")
                                        .on_hover_text("Torna alla cartella superiore")
                                        .clicked()
                                    {
                                        if let Some((parent, _)) = self.selected_folder.rsplit_once('/') {
                                            self.selected_folder = parent.to_string();
                                        } else {
                                            self.selected_folder = "All Content".into();
                                        }
                                    }
                                }
                            });
                            if self.show_new_folder_input {
                                let parent_label = if self.selected_folder == "All Content" {
                                    "Content/".to_string()
                                } else {
                                    format!("Content/{}/", self.selected_folder)
                                };
                                ui.horizontal_wrapped(|ui| {
                                    ui.small(
                                        egui::RichText::new(format!("Nuova cartella in {}", parent_label))
                                            .color(theme::UE5_FOLDER_GOLD),
                                    );
                                    let te = ui.add_sized(
                                        [230.0, 20.0],
                                        egui::TextEdit::singleline(&mut self.new_folder_name)
                                            .hint_text("Es: Sub/Deep oppure Mesh, Tex, Mat"),
                                    );
                                    let enter_pressed =
                                        te.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                                    if ui
                                        .add(egui::Button::new("Create").fill(theme::UE5_ADD_GREEN))
                                        .clicked()
                                        || enter_pressed
                                    {
                                        let parent_rel = self.selected_folder.clone();
                                        if let Ok(created) = self
                                            .current_project
                                            .create_subfolders_batch(&parent_rel, &self.new_folder_name)
                                        {
                                            self.content_folders = self.current_project.list_content_folders();
                                            if let Some(first) = created.first() {
                                                self.selected_folder = first.clone();
                                            }
                                            self.show_toast(format!(
                                                "✓ Creat{} {} in {}",
                                                if created.len() == 1 { "a cartella" } else { "e cartelle:" },
                                                created.join(", "),
                                                parent_label
                                            ));
                                            self.ctx.logger.info(
                                                "Content",
                                                format!("Created folders: {}", created.join(", ")),
                                            );
                                            self.new_folder_name.clear();
                                        }
                                        self.show_new_folder_input = false;
                                    }
                                    if ui
                                        .small_button("+ Art Pack")
                                        .on_hover_text("Crea subito Meshes, Textures e Materials dentro la cartella attiva")
                                        .clicked()
                                    {
                                        let parent_rel = self.selected_folder.clone();
                                        if let Ok(created) = self
                                            .current_project
                                            .create_subfolders_batch(&parent_rel, "Meshes, Textures, Materials")
                                        {
                                            self.content_folders = self.current_project.list_content_folders();
                                            self.show_toast(format!("✓ Creato Art Pack ({} cartelle)", created.len()));
                                        }
                                        self.show_new_folder_input = false;
                                    }
                                    if ui
                                        .small_button("+ Character Pack")
                                        .on_hover_text("Crea subito Meshes, Animations, Materials, Blueprints dentro la cartella attiva")
                                        .clicked()
                                    {
                                        let parent_rel = self.selected_folder.clone();
                                        if let Ok(created) = self.current_project.create_subfolders_batch(
                                            &parent_rel,
                                            "Meshes, Animations, Materials, Blueprints",
                                        ) {
                                            self.content_folders = self.current_project.list_content_folders();
                                            self.show_toast(format!("✓ Creato Character Pack ({} cartelle)", created.len()));
                                        }
                                        self.show_new_folder_input = false;
                                    }
                                    if ui.small_button("Cancel").clicked()
                                        || ui.input(|i| i.key_pressed(egui::Key::Escape))
                                    {
                                        self.show_new_folder_input = false;
                                    }
                                });
                            }
                            ui.separator();

                            let avail_h = ui.available_height().max(90.0);
                            ui.horizontal(|ui| {
                                ui.allocate_ui(egui::vec2(200.0, avail_h), |ui| {
                                    egui::ScrollArea::vertical().id_salt("cb_tree").auto_shrink([false, false]).show(ui, |ui| {
                                        let tree_bg_rect = egui::Rect::from_min_size(
                                            ui.cursor().min,
                                            egui::vec2(ui.available_width().max(180.0), avail_h.max(120.0)),
                                        );
                                        let tree_bg_resp = ui.interact(
                                            tree_bg_rect,
                                            ui.id().with("cb_tree_inner_bg_ctx"),
                                            egui::Sense::click(),
                                        );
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
                                        let mut tree_action: Option<FolderTreeAction> = None;
                                        egui::CollapsingHeader::new(&self.project_name).default_open(true).show(ui, |ui| {
                                            egui::CollapsingHeader::new("All").default_open(true).show(ui, |ui| {
                                                egui::CollapsingHeader::new("Content").default_open(true).show(ui, |ui| {
                                                    if ui.selectable_label(self.selected_folder == "All Content", "📁 (Root)").clicked() {
                                                        self.selected_folder = "All Content".into();
                                                    }
                                                    let top_folders = self.current_project.list_child_folders("All Content");
                                                    let f_colors = self.current_project.folder_colors.clone();
                                                    let f_favs = self.current_project.favorite_folders.clone();
                                                    for f in top_folders {
                                                        draw_recursive_folder_tree_node(
                                                            ui,
                                                            &self.current_project,
                                                            &f,
                                                            &mut self.selected_folder,
                                                            &f_colors,
                                                            &f_favs,
                                                            &mut tree_action,
                                                        );
                                                    }
                                                });
                                            });
                                        });
                                        if let Some(act) = tree_action {
                                            match act {
                                                FolderTreeAction::NewSubfolder(parent) => {
                                                    self.selected_folder = parent;
                                                    self.new_folder_name.clear();
                                                    self.show_new_folder_input = true;
                                                }
                                                FolderTreeAction::Rename(path) => {
                                                    let leaf = path.rsplit('/').next().unwrap_or(&path).to_string();
                                                    self.renaming_folder = Some((path, leaf));
                                                }
                                                FolderTreeAction::SetColor(path, rgb) => {
                                                    self.current_project.folder_colors.insert(path, rgb);
                                                    let _ = self.current_project.save_manifest();
                                                }
                                                FolderTreeAction::ToggleFav(path) => {
                                                    if let Some(pos) = self.current_project.favorite_folders.iter().position(|x| x == &path) {
                                                        self.current_project.favorite_folders.remove(pos);
                                                    } else {
                                                        self.current_project.favorite_folders.push(path);
                                                    }
                                                    let _ = self.current_project.save_manifest();
                                                }
                                                FolderTreeAction::Delete(path) => {
                                                    let _ = self.current_project.delete_content_folder(&path);
                                                    self.content_folders = self.current_project.list_content_folders();
                                                    if self.selected_folder == path || self.selected_folder.starts_with(&format!("{}/", path)) {
                                                        self.selected_folder = path
                                                            .rsplit_once('/')
                                                            .map(|(p, _)| p.to_string())
                                                            .unwrap_or_else(|| "All Content".into());
                                                    }
                                                    self.show_toast(format!("🗑 Eliminata cartella Content/{}", path));
                                                }
                                            }
                                        }
                                        tree_bg_resp.context_menu(|ui| {
                                            self.draw_ue5_content_context_menu(ui);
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
                                            ("Maps", "Maps", theme::UE5_ASSET_MAP),
                                            ("Blueprints", "Blueprints", Color32::from_rgb(38, 114, 212)),
                                            ("Materials", "Materials", Color32::from_rgb(56, 168, 92)),
                                            ("Meshes", "Meshes", Color32::from_rgb(42, 168, 198)),
                                            ("Textures", "Textures", Color32::from_rgb(206, 72, 82)),
                                            ("Audio", "Audio", theme::UE5_ASSET_AUDIO),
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
                                    let cb_min_h = (avail_h - 44.0).max(140.0);
                                    egui::ScrollArea::vertical()
                                        .id_salt("cb_grid")
                                        .auto_shrink([false, false])
                                        .show(ui, |ui| {
                                        // Place background click/right-click hit zone INSIDE the ScrollArea (above ScrollArea's own drag layer,
                                        // below all asset tiles) so right-clicking empty space in ANY folder reliably opens the UE5 Context Menu!
                                        let cb_inner_bg_rect = egui::Rect::from_min_size(
                                            ui.cursor().min,
                                            egui::vec2(ui.available_width().max(260.0), cb_min_h),
                                        );
                                        let cb_bg_resp = ui.interact(
                                            cb_inner_bg_rect,
                                            ui.id().with("cb_inner_bg_context"),
                                            egui::Sense::click(),
                                        );
                                        let q = self.content_search.to_lowercase();
                                        // Show direct child subfolders inside ANY active folder (Blueprints, Maps, Materials, AI, custom/nested...)
                                        if self.selected_folder != "All Content" {
                                            let child_folders = self.current_project.list_child_folders(&self.selected_folder);
                                            if !child_folders.is_empty() {
                                                let f_colors = self.current_project.folder_colors.clone();
                                                let f_favs = self.current_project.favorite_folders.clone();
                                                let mut sub_action: Option<FolderTreeAction> = None;
                                                ui.horizontal_wrapped(|ui| {
                                                    for cf in &child_folders {
                                                        let leaf = cf.rsplit('/').next().unwrap_or(cf);
                                                        if !q.is_empty() && !leaf.to_lowercase().contains(&q) {
                                                            continue;
                                                        }
                                                        let col = f_colors
                                                            .get(cf)
                                                            .map(|&[r, g, b]| Color32::from_rgb(r, g, b))
                                                            .unwrap_or(theme::UE5_FOLDER_GOLD);
                                                        let resp = ue5_panels::draw_ue5_folder_tile_colored(ui, leaf, col, false);
                                                        if resp.clicked() || resp.double_clicked() {
                                                            self.selected_folder = cf.clone();
                                                        }
                                                        resp.context_menu(|ui| {
                                                            draw_folder_context_menu_items(ui, cf, &f_favs, &mut sub_action);
                                                        });
                                                    }
                                                });
                                                if let Some(act) = sub_action {
                                                    match act {
                                                        FolderTreeAction::NewSubfolder(p) => {
                                                            self.selected_folder = p;
                                                            self.new_folder_name.clear();
                                                            self.show_new_folder_input = true;
                                                        }
                                                        FolderTreeAction::Rename(p) => {
                                                            let leaf = p.rsplit('/').next().unwrap_or(&p).to_string();
                                                            self.renaming_folder = Some((p, leaf));
                                                        }
                                                        FolderTreeAction::SetColor(p, rgb) => {
                                                            self.current_project.folder_colors.insert(p, rgb);
                                                            let _ = self.current_project.save_manifest();
                                                        }
                                                        FolderTreeAction::ToggleFav(p) => {
                                                            if let Some(pos) = self.current_project.favorite_folders.iter().position(|x| x == &p) {
                                                                self.current_project.favorite_folders.remove(pos);
                                                            } else {
                                                                self.current_project.favorite_folders.push(p);
                                                            }
                                                            let _ = self.current_project.save_manifest();
                                                        }
                                                        FolderTreeAction::Delete(p) => {
                                                            let _ = self.current_project.delete_content_folder(&p);
                                                            self.content_folders = self.current_project.list_content_folders();
                                                            self.show_toast(format!("🗑 Eliminata sottocartella Content/{}", p));
                                                        }
                                                    }
                                                }
                                                ui.separator();
                                            }
                                        }
                                        match self.selected_folder.as_str() {
                                            "Blueprints" => {
                                                // Pure UE5 Blueprints folder: ONLY project Blueprint Classes & Blueprint Graphs!
                                                let mut bp_items: Vec<(String, String, &str, Color32, bool)> = Vec::new();
                                                {
                                                    let reg = self.ctx.classes.read();
                                                    for cdef in reg.classes.values() {
                                                        if cdef.category == engine_core::actor_class::ClassCategory::Custom {
                                                            let parent = cdef.parent.clone().unwrap_or_else(|| "Actor".into());
                                                            bp_items.push((cdef.name.clone(), format!("BP ({})", parent), "BP", theme::UE5_ASSET_BP, cdef.placeable));
                                                        }
                                                    }
                                                }
                                                {
                                                    let lib = self.blueprints.read();
                                                    for (gname, g) in &lib.graphs {
                                                        if !bp_items.iter().any(|(n, _, _, _, _)| n == gname) {
                                                            let (sub, badge, col) = match g.parent_class.as_str() {
                                                                "UserDefinedEnum" => ("Enumeration".into(), "ENUM", Color32::from_rgb(76, 178, 92)),
                                                                "UserDefinedStruct" => ("Structure".into(), "STRUCT", Color32::from_rgb(52, 138, 224)),
                                                                "Interface" => ("Blueprint Interface".into(), "BPI", Color32::from_rgb(56, 198, 214)),
                                                                "BlueprintFunctionLibrary" => ("Function Library".into(), "BFL", Color32::from_rgb(72, 152, 185)),
                                                                _ => ("Blueprint Graph".into(), "BP", theme::UE5_ASSET_BP),
                                                            };
                                                            bp_items.push((gname.clone(), sub, badge, col, false));
                                                        }
                                                    }
                                                }
                                                let mut del_bp: Option<String> = None;
                                                ui.horizontal_wrapped(|ui| {
                                                    for (name, subtitle, badge, accent_col, placeable) in &bp_items {
                                                        if !q.is_empty() && !name.to_lowercase().contains(&q) { continue; }
                                                        let selected = self.selected_asset_name.as_deref() == Some(name.as_str());
                                                        let resp = ue5_panels::draw_ue5_asset_tile(
                                                            ui,
                                                            name,
                                                            subtitle,
                                                            badge,
                                                            *accent_col,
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
                                                            let tab = crate::app::editor_tabs::EditorTab::Blueprint(name.clone());
                                                            if !self.open_tabs.contains(&tab) {
                                                                self.open_tabs.push(tab.clone());
                                                            }
                                                            self.active_tab = tab;
                                                        }
                                                        resp.context_menu(|ui| {
                                                            if ui.button("Open Blueprint Editor").clicked() {
                                                                if !self.blueprints.read().graphs.contains_key(name) {
                                                                    self.blueprints.write().insert(BlueprintGraph::new(name));
                                                                }
                                                                self.active_blueprint_name = name.clone();
                                                                let tab = crate::app::editor_tabs::EditorTab::Blueprint(name.clone());
                                                                if !self.open_tabs.contains(&tab) {
                                                                    self.open_tabs.push(tab.clone());
                                                                }
                                                                self.active_tab = tab;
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
                                                            ui.separator();
                                                            if ui
                                                                .button(egui::RichText::new("🗑 Delete Blueprint").color(Color32::from_rgb(235, 92, 92)))
                                                                .clicked()
                                                            {
                                                                del_bp = Some(name.clone());
                                                                ui.close_menu();
                                                            }
                                                        });
                                                    }
                                                });
                                                if let Some(dname) = del_bp {
                                                    self.blueprints.write().graphs.remove(&dname);
                                                    {
                                                        let mut reg = self.ctx.classes.write();
                                                        reg.classes.remove(&dname);
                                                        reg.interfaces.remove(&dname);
                                                    }
                                                    self.close_editor_tab(&crate::app::editor_tabs::EditorTab::Blueprint(dname.clone()));
                                                    let _ = std::fs::remove_file(self.current_project.content_dir().join("Blueprints").join(format!("{}.json", dname)));
                                                    if self.selected_asset_name.as_deref() == Some(dname.as_str()) {
                                                        self.selected_asset_name = None;
                                                    }
                                                    self.show_toast(format!("🗑 Eliminato Blueprint '{}'", dname));
                                                }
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
                                                let mut del_mesh: Option<String> = None;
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
                                                            ui.separator();
                                                            if ui
                                                                .button(egui::RichText::new("🗑 Delete Mesh").color(Color32::from_rgb(235, 92, 92)))
                                                                .clicked()
                                                            {
                                                                del_mesh = Some(mn.clone());
                                                                ui.close_menu();
                                                            }
                                                        });
                                                    }
                                                });
                                                if let Some(dm) = del_mesh {
                                                    self.ctx.meshes.write().remove(&dm);
                                                    self.close_editor_tab(&crate::app::editor_tabs::EditorTab::StaticMeshEditor(dm.clone()));
                                                    let mesh_dir = self.current_project.content_dir().join("Meshes");
                                                    for ext in ["glb", "gltf", "fbx", "obj"] {
                                                        let _ = std::fs::remove_file(mesh_dir.join(format!("{}.{}", dm, ext)));
                                                    }
                                                    if self.selected_asset_name.as_deref() == Some(dm.as_str()) {
                                                        self.selected_asset_name = None;
                                                    }
                                                    self.show_toast(format!("🗑 Eliminata Mesh '{}'", dm));
                                                }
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
                                                let mut del_mat: Option<String> = None;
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
                                                        resp.context_menu(|ui| {
                                                            if ui.button("🎨 Open Material Editor").clicked() {
                                                                self.mat_editor_state.active_material = mname.clone();
                                                                self.show_material_editor = true;
                                                                ui.close_menu();
                                                            }
                                                            ui.separator();
                                                            if ui
                                                                .button(egui::RichText::new("🗑 Delete Material").color(Color32::from_rgb(235, 92, 92)))
                                                                .clicked()
                                                            {
                                                                del_mat = Some(mname.clone());
                                                                ui.close_menu();
                                                            }
                                                        });
                                                    }
                                                });
                                                if let Some(dmat) = del_mat {
                                                    self.ctx.materials.write().remove(&dmat);
                                                    let _ = std::fs::remove_file(self.current_project.content_dir().join("Materials").join(format!("{}.json", dmat)));
                                                    if self.selected_asset_name.as_deref() == Some(dmat.as_str()) {
                                                        self.selected_asset_name = None;
                                                    }
                                                    self.show_toast(format!("🗑 Eliminato Material '{}'", dmat));
                                                }
                                                ui.small("Click any PBR/Physical Material sphere to apply it to the selected Actor.");
                                            }
                                            "Audio" => {
                                                let mut open_ms_patch: Option<(String, Option<PhysicalSurfaceType>)> = None;
                                                let mut del_audio_patch: Option<String> = None;
                                                let mut del_audio_file: Option<(String, std::path::PathBuf)> = None;
                                                ui.horizontal_wrapped(|ui| {
                                                    // 1. Built-in MetaSound Surface Impact assets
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
                                                        if resp.double_clicked() {
                                                            open_ms_patch = Some((aname.into(), Some(st)));
                                                        }
                                                        resp.context_menu(|ui| {
                                                            if ui.button("🎵 Open in MetaSound Editor").clicked() {
                                                                open_ms_patch = Some((aname.into(), Some(st)));
                                                                ui.close_menu();
                                                            }
                                                            if ui.button("▶ Play Preview").clicked() {
                                                                self.audio_mixer.play_surface_impact(st);
                                                                ui.close_menu();
                                                            }
                                                            ui.separator();
                                                            if ui
                                                                .button(egui::RichText::new("🗑 Delete Audio Asset").color(Color32::from_rgb(235, 92, 92)))
                                                                .clicked()
                                                            {
                                                                del_audio_patch = Some(aname.to_string());
                                                                ui.close_menu();
                                                            }
                                                        });
                                                    }

                                                    // 2. Custom MetaSound patches in `metasound_state.graph.patches`
                                                    let patch_names: Vec<String> = self
                                                        .metasound_state
                                                        .graph
                                                        .patches
                                                        .iter()
                                                        .map(|p| p.name.clone())
                                                        .filter(|n| !n.starts_with("MS_Impact_"))
                                                        .collect();
                                                    for pname in patch_names {
                                                        if !q.is_empty() && !pname.to_lowercase().contains(&q) { continue; }
                                                        let selected = self.selected_asset_name.as_deref() == Some(pname.as_str());
                                                        let resp = ue5_panels::draw_ue5_asset_tile(
                                                            ui,
                                                            &pname,
                                                            "MetaSound Patch",
                                                            "♪",
                                                            theme::UE5_ASSET_AUDIO,
                                                            None,
                                                            selected,
                                                        );
                                                        if resp.clicked() {
                                                            self.selected_asset_name = Some(pname.clone());
                                                        }
                                                        if resp.double_clicked() {
                                                            open_ms_patch = Some((pname.clone(), None));
                                                        }
                                                        resp.context_menu(|ui| {
                                                            if ui.button("🎵 Open in MetaSound Editor").clicked() {
                                                                open_ms_patch = Some((pname.clone(), None));
                                                                ui.close_menu();
                                                            }
                                                            ui.separator();
                                                            if ui
                                                                .button(egui::RichText::new("🗑 Delete MetaSound Patch").color(Color32::from_rgb(235, 92, 92)))
                                                                .clicked()
                                                            {
                                                                del_audio_patch = Some(pname.clone());
                                                                ui.close_menu();
                                                            }
                                                        });
                                                    }

                                                    // 3. Imported audio files inside `Content/Audio/` (.wav, .ogg, .mp3, .flac)
                                                    let audio_dir = self.current_project.content_dir().join("Audio");
                                                    if let Ok(entries) = std::fs::read_dir(&audio_dir) {
                                                        for entry in entries.flatten() {
                                                            let path = entry.path();
                                                            let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
                                                            if !matches!(ext.as_str(), "wav" | "ogg" | "mp3" | "flac") {
                                                                continue;
                                                            }
                                                            let fname = path.file_stem().and_then(|s| s.to_str()).unwrap_or("Audio").to_string();
                                                            if !q.is_empty() && !fname.to_lowercase().contains(&q) { continue; }
                                                            let selected = self.selected_asset_name.as_deref() == Some(fname.as_str());
                                                            let resp = ue5_panels::draw_ue5_asset_tile(
                                                                ui,
                                                                &fname,
                                                                &format!("SoundWave (.{})", ext),
                                                                "♪",
                                                                theme::UE5_ASSET_AUDIO,
                                                                None,
                                                                selected,
                                                            );
                                                            if resp.clicked() {
                                                                self.selected_asset_name = Some(fname.clone());
                                                            }
                                                            if resp.double_clicked() {
                                                                open_ms_patch = Some((fname.clone(), None));
                                                            }
                                                            resp.context_menu(|ui| {
                                                                if ui.button("🎵 Open in MetaSound Editor").clicked() {
                                                                    open_ms_patch = Some((fname.clone(), None));
                                                                    ui.close_menu();
                                                                }
                                                                ui.separator();
                                                                if ui
                                                                    .button(egui::RichText::new("🗑 Delete Audio File").color(Color32::from_rgb(235, 92, 92)))
                                                                    .clicked()
                                                                {
                                                                    del_audio_file = Some((fname.clone(), path.clone()));
                                                                    ui.close_menu();
                                                                }
                                                            });
                                                        }
                                                    }
                                                });
                                                if let Some(dp) = del_audio_patch {
                                                    self.metasound_state.graph.patches.retain(|p| p.name != dp);
                                                    if !self.metasound_state.graph.patches.is_empty() {
                                                        self.metasound_state.graph.active_idx = self
                                                            .metasound_state
                                                            .graph
                                                            .active_idx
                                                            .min(self.metasound_state.graph.patches.len() - 1);
                                                    }
                                                    let _ = std::fs::remove_file(std::path::PathBuf::from("assets/audio").join(format!("{}.metasound.json", dp)));
                                                    if self.selected_asset_name.as_deref() == Some(dp.as_str()) {
                                                        self.selected_asset_name = None;
                                                    }
                                                    self.show_toast(format!("🗑 Eliminato Audio '{}'", dp));
                                                }
                                                if let Some((fname, fpath)) = del_audio_file {
                                                    let _ = std::fs::remove_file(&fpath);
                                                    if self.selected_asset_name.as_deref() == Some(fname.as_str()) {
                                                        self.selected_asset_name = None;
                                                    }
                                                    self.show_toast(format!("🗑 Eliminato file audio '{}'", fname));
                                                }

                                                if let Some((pname, surf_opt)) = open_ms_patch {
                                                    if let Some(idx) = self
                                                        .metasound_state
                                                        .graph
                                                        .patches
                                                        .iter()
                                                        .position(|p| p.name == pname)
                                                    {
                                                        self.metasound_state.graph.active_idx = idx;
                                                    } else {
                                                        let mut new_patch = engine_audio::MetaSoundPatch::preset_surface_impact(
                                                            surf_opt.unwrap_or(PhysicalSurfaceType::Wood),
                                                        );
                                                        new_patch.name = pname.clone();
                                                        self.metasound_state.graph.patches.push(new_patch);
                                                        self.metasound_state.graph.active_idx =
                                                            self.metasound_state.graph.patches.len() - 1;
                                                    }
                                                    self.metasound_state.active_tab = crate::metasound::MetaSoundTab::DspGraph;
                                                    let tab = crate::app::editor_tabs::EditorTab::MetaSound;
                                                    if !self.open_tabs.contains(&tab) {
                                                        self.open_tabs.push(tab.clone());
                                                    }
                                                    self.active_tab = tab;
                                                    self.status_toast = Some((
                                                        format!("🎵 Aperto '{}' in MetaSound Editor", pname),
                                                        std::time::Instant::now(),
                                                    ));
                                                }
                                                ui.small("Click: anteprima live WASAPI  |  Doppio click: apri nel MetaSound Editor.");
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
                                                        resp.context_menu(|ui| {
                                                            if ui.button("✨ Spawn in Level").clicked() {
                                                                self.niagara.add_emitter(ParticleEmitterConfig {
                                                                    name: format!("{}_{}", vfx_name, self.niagara.emitters.len()),
                                                                    position: Vec3::new(1.5, 1.0, 1.5),
                                                                    ..Default::default()
                                                                });
                                                                ui.close_menu();
                                                            }
                                                            ui.separator();
                                                            if ui
                                                                .button(egui::RichText::new("🗑 Remove Active Emitters").color(Color32::from_rgb(235, 92, 92)))
                                                                .clicked()
                                                            {
                                                                self.niagara.emitters.retain(|e| !e.0.name.starts_with(vfx_name));
                                                                self.show_toast(format!("🗑 Rimossi emitter '{}'", vfx_name));
                                                                ui.close_menu();
                                                            }
                                                        });
                                                    }
                                                });
                                                ui.small("Double-click any Niagara System asset to spawn it in the Level.");
                                            }
                                            "Maps" | "Levels" => {
                                                let mut load_level_id: Option<&'static str> = None;
                                                ui.horizontal_wrapped(|ui| {
                                                    // Template-specific Levels ONLY for the active project's template (no duplicate "Active Level" tile!)
                                                    let template_maps: &[(&'static str, &'static str, &'static str)] =
                                                        match self.current_project.template.as_str() {
                                                            "SurvivalHorror" => &[
                                                                ("MansionHallway_Horror", "Survival Horror - 3D Hall", "horror"),
                                                                ("VictorianLibrary_PreRendered", "Survival Horror - 3 Cam GC", "victorian"),
                                                            ],
                                                            "ThirdPerson" => &[
                                                                ("ThirdPerson_Playground", "Third Person - Remy", "third_person"),
                                                            ],
                                                            "FirstPerson" => &[
                                                                ("FirstPerson_Arena", "First Person - True FPS", "first_person"),
                                                            ],
                                                            "StarterBase" => &[
                                                                ("StarterBase_Demo", "Starter Base - Demo", "starter"),
                                                            ],
                                                            _ => &[],
                                                        };
                                                    if template_maps.is_empty() && (q.is_empty() || level_name.to_lowercase().contains(&q)) {
                                                        let resp = ue5_panels::draw_ue5_asset_tile(
                                                            ui,
                                                            level_name,
                                                            "Level Map",
                                                            "MAP",
                                                            theme::UE5_ASSET_MAP,
                                                            None,
                                                            self.selected_asset_name.as_deref() == Some(level_name),
                                                        );
                                                        if resp.clicked() {
                                                            self.selected_asset_name = Some(level_name.to_string());
                                                        }
                                                        if resp.double_clicked() {
                                                            let p = self.current_project.scene_path();
                                                            if let Ok(loaded) = World::load_from_file(&p) {
                                                                *self.ctx.world.write() = loaded;
                                                                self.show_toast(format!("Ricaricato livello {}", level_name));
                                                            }
                                                        }
                                                    }
                                                    for (mname, msub, mid) in template_maps {
                                                        if !q.is_empty()
                                                            && !mname.to_lowercase().contains(&q)
                                                            && !msub.to_lowercase().contains(&q)
                                                        {
                                                            continue;
                                                        }
                                                        let resp = ue5_panels::draw_ue5_asset_tile(
                                                            ui,
                                                            mname,
                                                            msub,
                                                            "MAP",
                                                            theme::UE5_ASSET_MAP,
                                                            None,
                                                            self.selected_asset_name.as_deref() == Some(*mname),
                                                        );
                                                        if resp.clicked() {
                                                            self.selected_asset_name = Some((*mname).to_string());
                                                        }
                                                        if resp.double_clicked() {
                                                            load_level_id = Some(mid);
                                                        }
                                                    }
                                                    // Also list custom user-created `.scene.json` levels in Content/Maps/ (or Levels/)
                                                    let custom_dir = self.current_project.content_dir().join(&self.selected_folder);
                                                    if let Ok(entries) = std::fs::read_dir(&custom_dir) {
                                                        let mut scene_files: Vec<(String, std::path::PathBuf)> = entries
                                                            .flatten()
                                                            .map(|e| e.path())
                                                            .filter(|p| p.file_name().and_then(|n| n.to_str()).map(|s| s.ends_with(".scene.json")).unwrap_or(false))
                                                            .map(|p| {
                                                                let stem = p.file_name().and_then(|n| n.to_str()).unwrap_or("Level").trim_end_matches(".scene.json").to_string();
                                                                (stem, p)
                                                            })
                                                            .collect();
                                                        scene_files.sort_by(|a, b| a.0.cmp(&b.0));
                                                        for (lname, lpath) in scene_files {
                                                            if !q.is_empty() && !lname.to_lowercase().contains(&q) {
                                                                continue;
                                                            }
                                                            let resp = ue5_panels::draw_ue5_asset_tile(
                                                                ui,
                                                                &lname,
                                                                "Custom Level",
                                                                "MAP",
                                                                theme::UE5_ASSET_MAP,
                                                                None,
                                                                self.selected_asset_name.as_deref() == Some(lname.as_str()),
                                                            );
                                                            if resp.clicked() {
                                                                self.selected_asset_name = Some(lname.clone());
                                                            }
                                                            if resp.double_clicked() {
                                                                if let Ok(loaded) = World::load_from_file(&lpath) {
                                                                    self.ctx.undo.write().push_snapshot(&self.ctx.world.read());
                                                                    *self.ctx.world.write() = loaded;
                                                                    self.selected_entity = None;
                                                                    self.active_tab = crate::app::editor_tabs::EditorTab::Level;
                                                                    self.show_toast(format!("✓ Caricato livello '{}'", lname));
                                                                }
                                                            }
                                                            resp.context_menu(|ui| {
                                                                if ui.button("📂 Open Level").clicked() {
                                                                    if let Ok(loaded) = World::load_from_file(&lpath) {
                                                                        self.ctx.undo.write().push_snapshot(&self.ctx.world.read());
                                                                        *self.ctx.world.write() = loaded;
                                                                        self.selected_entity = None;
                                                                        self.active_tab = crate::app::editor_tabs::EditorTab::Level;
                                                                        self.show_toast(format!("✓ Caricato livello '{}'", lname));
                                                                    }
                                                                    ui.close_menu();
                                                                }
                                                                ui.separator();
                                                                if ui
                                                                    .button(egui::RichText::new("🗑 Delete Level").color(Color32::from_rgb(235, 92, 92)))
                                                                    .clicked()
                                                                {
                                                                    let _ = std::fs::remove_file(&lpath);
                                                                    if self.selected_asset_name.as_deref() == Some(lname.as_str()) {
                                                                        self.selected_asset_name = None;
                                                                    }
                                                                    self.show_toast(format!("🗑 Eliminato livello '{}'", lname));
                                                                    ui.close_menu();
                                                                }
                                                            });
                                                        }
                                                    }
                                                });
                                                ui.small("Fai doppio clic su qualsiasi Livello (MAP) per caricarlo nella Viewport e giocarci.");
                                                if let Some(mid) = load_level_id {
                                                    let pname = self.project_name.clone();
                                                    match mid {
                                                        "victorian" => {
                                                            crate::templates::survival_horror::load_victorian_library_prerendered_level(self);
                                                        }
                                                        "horror" => {
                                                            self.apply_project_template(pname, crate::project_browser::ProjectTemplate::SurvivalHorror, false);
                                                        }
                                                        "third_person" => {
                                                            self.apply_project_template(pname, crate::project_browser::ProjectTemplate::ThirdPerson, false);
                                                        }
                                                        "first_person" => {
                                                            self.apply_project_template(pname, crate::project_browser::ProjectTemplate::FirstPerson, false);
                                                        }
                                                        "starter" => {
                                                            self.apply_project_template(pname, crate::project_browser::ProjectTemplate::StarterBase, false);
                                                        }
                                                        _ => {}
                                                    }
                                                }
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
                                                            ui.separator();
                                                            if ui
                                                                .button(egui::RichText::new("🗑 Delete Widget").color(Color32::from_rgb(235, 92, 92)))
                                                                .clicked()
                                                            {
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
                                                let mut del_prefab: Option<String> = None;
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
                                                        resp.context_menu(|ui| {
                                                            if ui.button("Spawn in Level").clicked() {
                                                                if let Some(pf) = self.ctx.prefabs.read().prefabs.get(&pname).cloned() {
                                                                    self.ctx.undo.write().push_snapshot(&self.ctx.world.read());
                                                                    let ids = pf.spawn_into(&mut self.ctx.world.write(), Vec3::new(0.0, 1.0, 2.5));
                                                                    if let Some(&first) = ids.first() {
                                                                        self.selected_entity = Some(first);
                                                                    }
                                                                }
                                                                ui.close_menu();
                                                            }
                                                            ui.separator();
                                                            if ui
                                                                .button(egui::RichText::new("🗑 Delete Prefab").color(Color32::from_rgb(235, 92, 92)))
                                                                .clicked()
                                                            {
                                                                del_prefab = Some(pname.clone());
                                                                ui.close_menu();
                                                            }
                                                        });
                                                    }
                                                });
                                                if let Some(dpf) = del_prefab {
                                                    self.ctx.prefabs.write().prefabs.remove(&dpf);
                                                    if self.selected_asset_name.as_deref() == Some(dpf.as_str()) {
                                                        self.selected_asset_name = None;
                                                    }
                                                    self.show_toast(format!("🗑 Eliminato Prefab '{}'", dpf));
                                                }
                                                ui.small("Double-click any Prefab asset to spawn an instance in the 3D Viewport.");
                                            }
                                            _ if self.selected_folder != "All Content" => {
                                                // Inside ANY custom folder (AI, Animations, Data, Textures, custom user folders...):
                                                // show real files inside `Content/<selected_folder>/`!
                                                let dir = self.current_project.content_dir().join(&self.selected_folder);
                                                let mut files: Vec<(String, std::path::PathBuf)> = Vec::new();
                                                if let Ok(entries) = std::fs::read_dir(&dir) {
                                                    for entry in entries.flatten() {
                                                        let p = entry.path();
                                                        if p.is_file() {
                                                            if let Some(fname) = p.file_name().and_then(|n| n.to_str()) {
                                                                files.push((fname.to_string(), p));
                                                            }
                                                        }
                                                    }
                                                }
                                                files.sort_by(|a, b| a.0.cmp(&b.0));

                                                if files.is_empty() {
                                                    ui.small(format!(
                                                        "Cartella 'Content/{}' vuota — Fai click destro qui per creare un nuovo Level o Asset.",
                                                        self.selected_folder
                                                    ));
                                                } else {
                                                    ui.horizontal_wrapped(|ui| {
                                                        for (fname, fpath) in &files {
                                                            if !q.is_empty() && !fname.to_lowercase().contains(&q) {
                                                                continue;
                                                            }
                                                            let is_level = fname.ends_with(".scene.json");
                                                            let is_abp = fname.ends_with(".abp.json");
                                                            let is_montage = fname.ends_with(".montage.json");
                                                            let is_bs = fname.ends_with(".blendspace.json");
                                                            let is_anim = is_abp || is_montage || is_bs;
                                                            let display = if is_level {
                                                                fname.trim_end_matches(".scene.json").to_string()
                                                            } else if is_abp {
                                                                fname.trim_end_matches(".abp.json").to_string()
                                                            } else if is_montage {
                                                                fname.trim_end_matches(".montage.json").to_string()
                                                            } else if is_bs {
                                                                fname.trim_end_matches(".blendspace.json").to_string()
                                                            } else {
                                                                fname.trim_end_matches(".json").to_string()
                                                            };
                                                            let (sub, badge, col) = if is_level {
                                                                ("Level Map", "MAP", theme::UE5_ASSET_MAP)
                                                            } else if is_abp {
                                                                ("Anim Blueprint", "ABP", Color32::from_rgb(232, 142, 42))
                                                            } else if is_montage {
                                                                ("Anim Montage", "AM", Color32::from_rgb(216, 128, 48))
                                                            } else if is_bs {
                                                                ("Blend Space", "BS", Color32::from_rgb(198, 148, 52))
                                                            } else {
                                                                ("Asset", "FILE", Color32::from_rgb(86, 168, 214))
                                                            };
                                                            let resp = ue5_panels::draw_ue5_asset_tile(
                                                                ui,
                                                                &display,
                                                                sub,
                                                                badge,
                                                                col,
                                                                None,
                                                                self.selected_asset_name.as_deref() == Some(display.as_str()),
                                                            );
                                                            if resp.clicked() {
                                                                self.selected_asset_name = Some(display.clone());
                                                            }
                                                            if resp.double_clicked() && is_anim {
                                                                self.open_anim_asset_from_file(ui_ctx, fpath);
                                                            } else if resp.double_clicked() && is_level {
                                                                if let Ok(loaded) = World::load_from_file(fpath) {
                                                                    self.ctx.undo.write().push_snapshot(&self.ctx.world.read());
                                                                    *self.ctx.world.write() = loaded;
                                                                    self.selected_entity = None;
                                                                    self.active_tab = crate::app::editor_tabs::EditorTab::Level;
                                                                    self.show_toast(format!("✓ Caricato livello '{}'", display));
                                                                }
                                                            }
                                                            resp.context_menu(|ui| {
                                                                if is_anim && ui.button("🦴 Open in Animation Editor").clicked() {
                                                                    self.open_anim_asset_from_file(ui_ctx, fpath);
                                                                    ui.close_menu();
                                                                }
                                                                if is_level && ui.button("📂 Open Level").clicked() {
                                                                    if let Ok(loaded) = World::load_from_file(fpath) {
                                                                        self.ctx.undo.write().push_snapshot(&self.ctx.world.read());
                                                                        *self.ctx.world.write() = loaded;
                                                                        self.selected_entity = None;
                                                                        self.active_tab = crate::app::editor_tabs::EditorTab::Level;
                                                                        self.show_toast(format!("✓ Caricato livello '{}'", display));
                                                                    }
                                                                    ui.close_menu();
                                                                }
                                                                if ui
                                                                    .button(egui::RichText::new("🗑 Delete Asset").color(Color32::from_rgb(235, 92, 92)))
                                                                    .clicked()
                                                                {
                                                                    let _ = std::fs::remove_file(fpath);
                                                                    if self.selected_asset_name.as_deref() == Some(display.as_str()) {
                                                                        self.selected_asset_name = None;
                                                                    }
                                                                    self.show_toast(format!("🗑 Eliminato asset '{}'", display));
                                                                    ui.close_menu();
                                                                }
                                                            });
                                                        }
                                                    });
                                                }
                                                ui.add_space(4.0);
                                                let mut del_folder: Option<String> = None;
                                                ui.horizontal(|ui| {
                                                    ui.small(format!("Folder: Content/{}", self.selected_folder));
                                                    if ui.small_button("Rename").clicked() {
                                                        self.renaming_folder = Some((self.selected_folder.clone(), self.selected_folder.clone()));
                                                    }
                                                    if ui.small_button("Delete").clicked() {
                                                        del_folder = Some(self.selected_folder.clone());
                                                    }
                                                });
                                                if let Some(df) = del_folder {
                                                    let _ = self.current_project.delete_content_folder(&df);
                                                    self.content_folders = self.current_project.list_content_folders();
                                                    self.selected_folder = "All Content".into();
                                                }
                                            }
                                            _ => {
                                                let folders = self.current_project.list_child_folders("All Content");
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
                                        let rem = ui.available_size();
                                        if rem.y > 2.0 {
                                            ui.allocate_space(egui::vec2(rem.x.max(1.0), rem.y));
                                        }
                                        cb_bg_resp.context_menu(|ui| {
                                            self.draw_ue5_content_context_menu(ui);
                                        });
                                    });
                                });
                            });
                    }
                };

                match dock_mode {
                    0 => {
                        // UE5 Overlay Content Drawer anchored right above the bottom status bar
                        let screen = ui_ctx.screen_rect();
                        let w = (screen.width() - 40.0).max(520.0);
                        let h = (screen.height() * 0.34).clamp(210.0, 380.0);
                        egui::Area::new(egui::Id::new("ue5_content_drawer_overlay"))
                            .order(egui::Order::Foreground)
                            .fixed_pos(egui::pos2(20.0, screen.bottom() - h - 28.0))
                            .show(ui_ctx, |ui| {
                                egui::Frame::none()
                                    .fill(theme::UE5_PANEL)
                                    .stroke(egui::Stroke::new(1.0_f32, theme::UE5_ACCENT))
                                    .rounding(egui::Rounding { nw: 6.0, ne: 6.0, sw: 0.0, se: 0.0 })
                                    .inner_margin(egui::Margin::same(4.0))
                                    .show(ui, |ui| {
                                        ui.set_min_size(egui::vec2(w, h));
                                        ui.set_max_size(egui::vec2(w, h));
                                        draw_content_browser(ui);
                                    });
                            });
                    }
                    2 => {
                        // Docked to Left Sidebar
                        egui::SidePanel::left("ue5_content_sidebar")
                            .default_width(320.0)
                            .min_width(240.0)
                            .max_width(520.0)
                            .frame(
                                egui::Frame::none()
                                    .fill(theme::UE5_PANEL)
                                    .stroke(egui::Stroke::new(1.0_f32, theme::UE5_BORDER))
                                    .inner_margin(egui::Margin::same(4.0)),
                            )
                            .show(ui_ctx, draw_content_browser);
                    }
                    3 => {
                        let (cb_t, cb_frame) = ue5_panels::animate_window_open(ui_ctx, "content_browser_float", true);
                        egui::Window::new("Content Browser")
                            .frame(cb_frame)
                            .default_size([780.0, 290.0])
                            .resizable(true)
                            .show(ui_ctx, |ui| {
                                ui.multiply_opacity(cb_t);
                                draw_content_browser(ui);
                            });
                    }
                    _ => {
                        // Default (1): Docked cleanly in layout under Viewport
                        egui::TopBottomPanel::bottom("ue5_content_browser")
                            .default_height(205.0)
                            .min_height(110.0)
                            .resizable(true)
                            .frame(
                                egui::Frame::none()
                                    .fill(theme::UE5_PANEL)
                                    .stroke(egui::Stroke::new(1.0_f32, theme::UE5_BORDER))
                                    .inner_margin(egui::Margin::same(4.0)),
                            )
                            .show(ui_ctx, draw_content_browser);
                    }
                }
                ui_ctx.data_mut(|d| d.insert_temp(dock_mode_id, next_dock_mode));
            }

            // Dedicated Window-Menu Panels: Output Log, Profiler & AI Agents MCP
            let mut show_outlog = ui_ctx.data(|d| d.get_temp::<bool>(egui::Id::new("win_output_log")).unwrap_or(false));
            if show_outlog {
                let (t, frame) = ue5_panels::animate_window_open(ui_ctx, "win_output_log_anim", true);
                egui::Window::new("Output Log")
                    .open(&mut show_outlog)
                    .frame(frame)
                    .default_size([720.0, 260.0])
                    .resizable(true)
                    .show(ui_ctx, |ui| {
                        ui.multiply_opacity(t);
                        let info_id = egui::Id::new("outlog_show_info");
                        let warn_id = egui::Id::new("outlog_show_warn");
                        let err_id = egui::Id::new("outlog_show_err");
                        let filter_id = egui::Id::new("outlog_filter_str");
                        let mut show_info = ui.ctx().data(|d| d.get_temp::<bool>(info_id).unwrap_or(true));
                        let mut show_warn = ui.ctx().data(|d| d.get_temp::<bool>(warn_id).unwrap_or(true));
                        let mut show_err = ui.ctx().data(|d| d.get_temp::<bool>(err_id).unwrap_or(true));
                        let mut filter_str = ui.ctx().data(|d| d.get_temp::<String>(filter_id).unwrap_or_default());

                        ui.horizontal(|ui| {
                            ui.checkbox(&mut show_info, "Info");
                            ui.checkbox(&mut show_warn, "Warnings");
                            ui.checkbox(&mut show_err, "Errors");
                            if ui.small_button("Clear").clicked() {
                                self.ctx.logger.clear();
                            }
                            ui.add_sized(
                                [200.0, 20.0],
                                egui::TextEdit::singleline(&mut filter_str).hint_text("Filter the log..."),
                            );
                        });
                        ui.ctx().data_mut(|d| {
                            d.insert_temp(info_id, show_info);
                            d.insert_temp(warn_id, show_warn);
                            d.insert_temp(err_id, show_err);
                            d.insert_temp(filter_id, filter_str.clone());
                        });
                        ui.separator();

                        let fq = filter_str.trim().to_lowercase();
                        egui::ScrollArea::vertical()
                            .id_salt("output_log_scroll")
                            .stick_to_bottom(true)
                            .show(ui, |ui| {
                                for entry in self.ctx.logger.entries().iter().rev().take(120).rev() {
                                    let level_ok = match entry.level {
                                        LogLevel::Error => show_err,
                                        LogLevel::Warn => show_warn,
                                        _ => show_info,
                                    };
                                    if !level_ok {
                                        continue;
                                    }
                                    if !fq.is_empty()
                                        && !entry.category.to_lowercase().contains(&fq)
                                        && !entry.message.to_lowercase().contains(&fq)
                                    {
                                        continue;
                                    }
                                    let col = match entry.level {
                                        LogLevel::Error => theme::UE5_BRAND_RED,
                                        LogLevel::Warn => Color32::from_rgb(242, 196, 76),
                                        _ => Color32::from_rgb(206, 210, 218),
                                    };
                                    ui.label(
                                        egui::RichText::new(format!(
                                            "[{}][{}] {}",
                                            entry.timestamp.format("%H:%M:%S"),
                                            entry.category,
                                            entry.message
                                        ))
                                        .monospace()
                                        .size(11.0)
                                        .color(col),
                                    );
                                }
                            });
                    });
                ui_ctx.data_mut(|d| d.insert_temp(egui::Id::new("win_output_log"), show_outlog));
            }

            let mut show_prof = ui_ctx.data(|d| d.get_temp::<bool>(egui::Id::new("win_profiler")).unwrap_or(false));
            if show_prof {
                let (t, frame) = ue5_panels::animate_window_open(ui_ctx, "win_profiler_anim", true);
                egui::Window::new("Profiler / Performance")
                    .open(&mut show_prof)
                    .frame(frame)
                    .default_size([640.0, 300.0])
                    .resizable(true)
                    .show(ui_ctx, |ui| {
                        ui.multiply_opacity(t);
                        if let Some(m) = &latest_metrics {
                            ui.label(format!(
                                "Frame: {:.2} ms ({:.1} FPS) | Draw Calls: {} | Triangles: {} | Actors: {} | Physics: {} | Niagara: {}",
                                m.total_frame_ms, m.fps, m.draw_calls, m.triangles, m.entity_count, m.physics_bodies, m.active_particles
                            ));
                            ui.separator();
                            egui::ScrollArea::vertical().show(ui, |ui| {
                                for s in &m.scopes {
                                    ui.monospace(format!("  {:<28} [{:<10}] {:6.3} ms ({} calls)", s.name, s.category, s.duration_ms, s.calls));
                                }
                            });
                        } else {
                            ui.small("Waiting for frame telemetry...");
                        }
                    });
                ui_ctx.data_mut(|d| d.insert_temp(egui::Id::new("win_profiler"), show_prof));
            }

            let mut show_ai_mcp = ui_ctx.data(|d| d.get_temp::<bool>(egui::Id::new("win_ai_mcp")).unwrap_or(false));
            if show_ai_mcp {
                let (t, frame) = ue5_panels::animate_window_open(ui_ctx, "win_ai_mcp_anim", true);
                egui::Window::new("AI Agents MCP (Port 7777)")
                    .open(&mut show_ai_mcp)
                    .frame(frame)
                    .default_size([740.0, 380.0])
                    .resizable(true)
                    .show(ui_ctx, |ui| {
                        ui.multiply_opacity(t);
                        self.draw_ai_agents_hub(ui);
                    });
                ui_ctx.data_mut(|d| d.insert_temp(egui::Id::new("win_ai_mcp"), show_ai_mcp));
            }

            // UE5 "Create New Level" Modal Dialog
            self.draw_new_level_dialog(ui_ctx);
    }
}

enum FolderTreeAction {
    NewSubfolder(String),
    Rename(String),
    SetColor(String, [u8; 3]),
    ToggleFav(String),
    Delete(String),
}

fn draw_folder_context_menu_items(
    ui: &mut egui::Ui,
    folder_path: &str,
    favs: &[String],
    out_action: &mut Option<FolderTreeAction>,
) {
    if ui.button("📁 + New Subfolder...").clicked() {
        *out_action = Some(FolderTreeAction::NewSubfolder(folder_path.to_string()));
        ui.close_menu();
    }
    if ui.button("✏ Rename Folder").clicked() {
        *out_action = Some(FolderTreeAction::Rename(folder_path.to_string()));
        ui.close_menu();
    }
    ui.menu_button("🎨 Set Folder Color", |ui| {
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
                *out_action = Some(FolderTreeAction::SetColor(folder_path.to_string(), rgb));
                ui.close_menu();
            }
        }
    });
    let is_fav = favs.iter().any(|x| x == folder_path);
    if ui
        .button(if is_fav { "★ Remove from Favorites" } else { "☆ Add to Favorites" })
        .clicked()
    {
        *out_action = Some(FolderTreeAction::ToggleFav(folder_path.to_string()));
        ui.close_menu();
    }
    ui.separator();
    if ui
        .button(egui::RichText::new("🗑 Delete Folder").color(Color32::from_rgb(235, 92, 92)))
        .clicked()
    {
        *out_action = Some(FolderTreeAction::Delete(folder_path.to_string()));
        ui.close_menu();
    }
}

fn draw_recursive_folder_tree_node(
    ui: &mut egui::Ui,
    project: &engine_core::project::ProjectManifest,
    folder_rel: &str,
    selected_folder: &mut String,
    folder_colors: &std::collections::HashMap<String, [u8; 3]>,
    favs: &[String],
    out_action: &mut Option<FolderTreeAction>,
) {
    let leaf = folder_rel.rsplit('/').next().unwrap_or(folder_rel);
    let children = project.list_child_folders(folder_rel);
    let col = folder_colors
        .get(folder_rel)
        .map(|&[r, g, b]| Color32::from_rgb(r, g, b))
        .unwrap_or(theme::UE5_FOLDER_GOLD);
    let is_sel = *selected_folder == folder_rel;

    if children.is_empty() {
        let resp = ui
            .horizontal(|ui| {
                ui.colored_label(col, "■");
                ui.selectable_label(is_sel, leaf)
            })
            .inner;
        if resp.clicked() {
            *selected_folder = folder_rel.to_string();
        }
        resp.context_menu(|ui| {
            draw_folder_context_menu_items(ui, folder_rel, favs, out_action);
        });
    } else {
        let header_state = egui::collapsing_header::CollapsingState::load_with_default_open(
            ui.ctx(),
            ui.make_persistent_id(format!("cb_tree_node_{}", folder_rel)),
            selected_folder.starts_with(folder_rel),
        );
        header_state
            .show_header(ui, |ui| {
                let resp = ui
                    .horizontal(|ui| {
                        ui.colored_label(col, "■");
                        ui.selectable_label(is_sel, leaf)
                    })
                    .inner;
                if resp.clicked() {
                    *selected_folder = folder_rel.to_string();
                }
                resp.context_menu(|ui| {
                    draw_folder_context_menu_items(ui, folder_rel, favs, out_action);
                });
            })
            .body(|ui| {
                for child in children {
                    draw_recursive_folder_tree_node(
                        ui,
                        project,
                        &child,
                        selected_folder,
                        folder_colors,
                        favs,
                        out_action,
                    );
                }
            });
    }
}
