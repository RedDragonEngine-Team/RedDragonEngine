//! UE5 Bottom Drawer: Content Browser, Blueprint Graph, Output Log, Profiler & AI Agents MCP.

use super::cb_windows::{
    draw_folder_context_menu_items, draw_recursive_folder_tree_node, FolderTreeAction,
};
use crate::{theme, ue5_panels, DraggedAsset, EditorApp};
use egui::Color32;

use engine_core::material::PhysicalSurfaceType;
use engine_core::profiler::FrameMetrics;
use engine_render::particles::ParticleEmitterConfig;
use engine_scripting::BlueprintGraph;
use glam::Vec3;

impl EditorApp {
    pub(crate) fn draw_bottom_drawer(
        &mut self,
        ui_ctx: &egui::Context,
        level_name: &str,
        latest_metrics: Option<&FrameMetrics>,
    ) {
        // Unreal Engine 5 shortcut: Ctrl+Space toggles Content Drawer!
        if ui_ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::Space)) {
            self.show_bottom_drawer = !self.show_bottom_drawer;
        }

        // 3. CONTENT DRAWER / CONTENT BROWSER (UE5.9 Modes: Drawer | Dock in Layout | Dock to Sidebar | Float + Drag-to-Dock!)
        let dock_mode_id = egui::Id::new("ue5_content_drawer_dock_mode");
        // 0 = Drawer (UE5 overlay), 1 = DockedBottom, 2 = DockedSidebar, 3 = Floating
        let cb_zone = self
            .dock_layout
            .zone(crate::docking::DockPanelId::ContentBrowser);
        let mut dock_mode: u8 = ui_ctx.data(|d| {
            d.get_temp::<u8>(dock_mode_id)
                .unwrap_or(if self.content_floating { 3 } else { 1 })
        });
        match cb_zone {
            crate::docking::DockZone::Floating => dock_mode = 3,
            crate::docking::DockZone::Left | crate::docking::DockZone::LeftSidebar => dock_mode = 2,
            crate::docking::DockZone::Bottom if dock_mode != 0 => dock_mode = 1,
            _ => {}
        }
        if self.content_floating && dock_mode != 3 {
            dock_mode = 3;
        }

        let cb_slide_t = ue5_panels::animate_panel_slide(
            ui_ctx,
            "ue5_content_drawer_slide",
            self.show_bottom_drawer && !self.pie_active,
            0.24,
        );
        if self.show_bottom_drawer || (dock_mode == 1 && cb_slide_t > 0.01) {
            let mut next_dock_mode = dock_mode;
            let mut cb_start_drag = false;
            let mut draw_content_browser = |ui: &mut egui::Ui| {
                egui::Frame::none()
                    .fill(theme::UE5_BG_DARKEST)
                    .inner_margin(egui::Margin::symmetric(6.0, 3.0))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let title = if next_dock_mode == 0 {
                                "Content Drawer"
                            } else {
                                "Content Browser"
                            };
                            let (grip_rect, grip_resp) = ui.allocate_exact_size(
                                egui::vec2(142.0, 18.0),
                                egui::Sense::click_and_drag(),
                            );
                            ui.painter().text(
                                grip_rect.left_center(),
                                egui::Align2::LEFT_CENTER,
                                "⋮⋮",
                                egui::FontId::proportional(11.0),
                                if grip_resp.hovered() {
                                    Color32::WHITE
                                } else {
                                    Color32::from_rgb(115, 122, 136)
                                },
                            );
                            ui.painter().text(
                                grip_rect.left_center() + egui::vec2(14.0, 0.0),
                                egui::Align2::LEFT_CENTER,
                                "■",
                                egui::FontId::proportional(11.0),
                                theme::UE5_FOLDER_GOLD,
                            );
                            ui.painter().text(
                                grip_rect.left_center() + egui::vec2(26.0, 0.0),
                                egui::Align2::LEFT_CENTER,
                                title,
                                egui::FontId::proportional(12.0),
                                Color32::from_rgb(232, 234, 238),
                            );
                            if grip_resp.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                            }
                            if grip_resp.drag_started()
                                || (grip_resp.dragged() && grip_resp.drag_delta().length() > 1.5)
                            {
                                cb_start_drag = true;
                            }
                            grip_resp.on_hover_text(
                                "Trascina per staccare/agganciare il Content Browser",
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                egui::RichText::new("×")
                                                    .size(12.0)
                                                    .color(theme::UE5_TEXT_MUTED),
                                            )
                                            .frame(false),
                                        )
                                        .on_hover_text("Close Content Drawer (Ctrl+Space)")
                                        .clicked()
                                    {
                                        self.show_bottom_drawer = false;
                                    }
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                egui::RichText::new("Float").size(10.5).color(
                                                    if next_dock_mode == 3 {
                                                        theme::UE5_ACCENT
                                                    } else {
                                                        theme::UE5_TEXT_MUTED
                                                    },
                                                ),
                                            )
                                            .frame(false),
                                        )
                                        .on_hover_text("Pop out as movable Floating Window")
                                        .clicked()
                                    {
                                        next_dock_mode = 3;
                                        self.content_floating = true;
                                    }
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                egui::RichText::new("Dock to Sidebar")
                                                    .size(10.5)
                                                    .color(if next_dock_mode == 2 {
                                                        theme::UE5_ACCENT
                                                    } else {
                                                        theme::UE5_TEXT_MUTED
                                                    }),
                                            )
                                            .frame(false),
                                        )
                                        .on_hover_text("Dock Content Browser to Left Sidebar")
                                        .clicked()
                                    {
                                        next_dock_mode = 2;
                                        self.content_floating = false;
                                    }
                                    if next_dock_mode != 1 {
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    egui::RichText::new("Dock in Layout")
                                                        .size(10.5)
                                                        .color(Color32::from_rgb(218, 224, 234)),
                                                )
                                                .fill(theme::UE5_HEADER),
                                            )
                                            .on_hover_text(
                                                "Dock Content Browser permanently under Viewport",
                                            )
                                            .clicked()
                                        {
                                            next_dock_mode = 1;
                                            self.content_floating = false;
                                        }
                                    } else if ui
                                        .add(
                                            egui::Button::new(
                                                egui::RichText::new("Drawer")
                                                    .size(10.5)
                                                    .color(theme::UE5_TEXT_MUTED),
                                            )
                                            .frame(false),
                                        )
                                        .on_hover_text(
                                            "Switch to UE5 Overlay Content Drawer (Ctrl+Space)",
                                        )
                                        .clicked()
                                    {
                                        next_dock_mode = 0;
                                        self.content_floating = false;
                                    }
                                },
                            );
                        });
                    });
                ui.add_space(2.0);

                {
                    ui.horizontal(|ui| {
                        let add_popup_id = egui::Id::new("ue5_cb_add_menu_open");
                        let add_pos_id = egui::Id::new("ue5_cb_add_menu_x");
                        let add_frame_id = egui::Id::new("ue5_cb_add_menu_opened_frame");
                        let cur_pass = ui_ctx.cumulative_pass_nr();
                        let mut add_open =
                            ui_ctx.data(|d| d.get_temp::<bool>(add_popup_id).unwrap_or(false));
                        let add_btn_resp = ui.add(
                            egui::Button::new(
                                egui::RichText::new(" + Add ")
                                    .color(Color32::WHITE)
                                    .strong(),
                            )
                            .fill(if add_open {
                                Color32::from_rgb(48, 175, 90)
                            } else {
                                theme::UE5_ADD_GREEN
                            }),
                        );
                        if add_btn_resp.clicked() {
                            add_open = !add_open;
                            ui_ctx.data_mut(|d| {
                                d.insert_temp(add_popup_id, add_open);
                                d.insert_temp(add_pos_id, add_btn_resp.rect.left());
                                d.insert_temp(add_frame_id, cur_pass);
                            });
                        }
                        if add_open {
                            let screen = ui_ctx.screen_rect();
                            let menu_h = (screen.height() - 104.0).clamp(420.0, 740.0);
                            let req_x = ui_ctx.data(|d| {
                                d.get_temp::<f32>(add_pos_id)
                                    .unwrap_or(add_btn_resp.rect.left())
                            });
                            let anchor_x = req_x.clamp(
                                screen.left() + 8.0,
                                (screen.right() - 290.0).max(screen.left() + 8.0),
                            );
                            let anchor_y = (screen.top() + 58.0)
                                .min((add_btn_resp.rect.top() - 460.0).max(screen.top() + 48.0));
                            let area_resp = egui::Area::new(egui::Id::new("ue5_cb_add_menu_area"))
                                .order(egui::Order::Foreground)
                                .fixed_pos(egui::pos2(anchor_x, anchor_y))
                                .show(ui_ctx, |ui| {
                                    egui::Frame::popup(ui.style())
                                        .fill(Color32::from_rgb(26, 28, 33))
                                        .stroke(egui::Stroke::new(
                                            1.0_f32,
                                            Color32::from_rgb(66, 72, 84),
                                        ))
                                        .rounding(egui::Rounding::same(5.0))
                                        .inner_margin(egui::Margin::same(6.0))
                                        .show(ui, |ui| {
                                            ui.set_max_height(menu_h);
                                            self.draw_ue5_content_context_menu(ui);
                                        });
                                });
                            // Close immediately when clicking anywhere outside the menu/submenus or pressing Escape
                            let opened_pass =
                                ui_ctx.data(|d| d.get_temp::<u64>(add_frame_id).unwrap_or(0));
                            let just_opened = cur_pass <= opened_pass.saturating_add(1);
                            let (any_pressed, press_pos, esc_pressed) = ui_ctx.input(|i| {
                                (
                                    i.pointer.primary_pressed() || i.pointer.secondary_pressed(),
                                    i.pointer.interact_pos(),
                                    i.key_pressed(egui::Key::Escape),
                                )
                            });
                            let clicked_outside = !just_opened
                                && any_pressed
                                && press_pos
                                    .map(|p| {
                                        let in_main = area_resp.response.rect.contains(p);
                                        let in_btn = add_btn_resp.rect.contains(p);
                                        let in_submenu = ui_ctx
                                            .layer_id_at(p)
                                            .is_some_and(|l| l.order == egui::Order::Foreground);
                                        !in_main && !in_btn && !in_submenu
                                    })
                                    .unwrap_or(false);
                            if clicked_outside || esc_pressed {
                                ui_ctx.data_mut(|d| d.insert_temp(add_popup_id, false));
                            }
                        }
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
                        ui.small(
                            egui::RichText::new(&self.project_name).color(theme::UE5_TEXT_MUTED),
                        );
                        ui.small(egui::RichText::new(">").color(theme::UE5_TEXT_MUTED));
                        if ui
                            .add(
                                egui::Button::new(egui::RichText::new("Content").small().color(
                                    if self.selected_folder == "All Content" {
                                        Color32::WHITE
                                    } else {
                                        Color32::from_rgb(168, 198, 236)
                                    },
                                ))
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
                                        egui::Button::new(egui::RichText::new(seg).small().color(
                                            if is_last {
                                                Color32::WHITE
                                            } else {
                                                Color32::from_rgb(168, 198, 236)
                                            },
                                        ))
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
                        // UE5 Content Browser View Mode Switcher: Griglia (Grid) | Lista (List) | Colonne (Columns)
                        ui.separator();
                        let vm_id = egui::Id::new(ue5_panels::CB_VIEW_MODE_ID);
                        let mut cur_vm = ui.ctx().data(|d| {
                            d.get_temp::<ue5_panels::ContentViewMode>(vm_id)
                                .unwrap_or_default()
                        });
                        ui.selectable_value(
                            &mut cur_vm,
                            ue5_panels::ContentViewMode::Grid,
                            "⊞ Griglia",
                        )
                        .on_hover_text("Visualizzazione a Griglia (Tiles)");
                        ui.selectable_value(
                            &mut cur_vm,
                            ue5_panels::ContentViewMode::List,
                            "☰ Lista",
                        )
                        .on_hover_text("Visualizzazione a Lista compatta");
                        ui.selectable_value(
                            &mut cur_vm,
                            ue5_panels::ContentViewMode::Columns,
                            "▥ Colonne",
                        )
                        .on_hover_text("Visualizzazione tabellare a Colonne (Badge | Nome | Tipo)");
                        ui.ctx().data_mut(|d| d.insert_temp(vm_id, cur_vm));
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
                                        if tree_bg_resp.secondary_clicked() {
                                            let click_x = tree_bg_resp.interact_pointer_pos().map(|p| p.x).unwrap_or(200.0);
                                            let pass = ui_ctx.cumulative_pass_nr();
                                            ui_ctx.data_mut(|d| {
                                                d.insert_temp(egui::Id::new("ue5_cb_add_menu_open"), true);
                                                d.insert_temp(egui::Id::new("ue5_cb_add_menu_x"), click_x);
                                                d.insert_temp(egui::Id::new("ue5_cb_add_menu_opened_frame"), pass);
                                            });
                                        }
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
                                        if ui.ctx().data(|d| {
                                            d.get_temp::<ue5_panels::ContentViewMode>(egui::Id::new(ue5_panels::CB_VIEW_MODE_ID))
                                                .unwrap_or_default()
                                        }) == ue5_panels::ContentViewMode::Columns
                                        {
                                            let hw = ui.available_width().max(420.0);
                                            let (hrect, _) = ui.allocate_exact_size(egui::vec2(hw, 20.0), egui::Sense::hover());
                                            let hp = ui.painter();
                                            hp.rect_filled(hrect, egui::Rounding::same(2.0), Color32::from_rgb(34, 38, 46));
                                            hp.text(egui::pos2(hrect.left() + 8.0, hrect.center().y), egui::Align2::LEFT_CENTER, "BADGE", egui::FontId::monospace(9.5), Color32::from_gray(175));
                                            hp.text(egui::pos2(hrect.left() + 60.0, hrect.center().y), egui::Align2::LEFT_CENTER, "NOME ASSET", egui::FontId::monospace(9.5), Color32::from_gray(175));
                                            hp.text(egui::pos2(hrect.left() + (hw * 0.56).max(240.0), hrect.center().y), egui::Align2::LEFT_CENTER, "TIPO ASSET", egui::FontId::monospace(9.5), Color32::from_gray(175));
                                        }
                                        let folder_leaf = self
                                            .selected_folder
                                            .rsplit('/')
                                            .next()
                                            .unwrap_or(self.selected_folder.as_str())
                                            .to_string();
                                        match folder_leaf.as_str() {
                                            "Blueprints" => {
                                                // Pure UE5 Blueprints folder: ONLY project Blueprint Classes & Blueprint Graphs!
                                                let mut bp_items: Vec<(String, String, &str, Color32, bool)> = Vec::new();
                                                {
                                                    let reg = self.ctx.classes.read();
                                                    for cdef in reg.classes.values() {
                                                        if cdef.category == engine_core::actor_class::ClassCategory::Custom {
                                                            let parent = cdef.parent.clone().unwrap_or_else(|| "Actor".into());
                                                            let accent = ue5_panels::blueprint_class_accent(&parent);
                                                            bp_items.push((cdef.name.clone(), format!("BP ({})", parent), "BP", accent, cdef.placeable));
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
                                                        if *placeable && resp.drag_started() {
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
                                                    .asset_registry
                                                    .read()
                                                    .iter_named_meshes()
                                                    .into_iter()
                                                    .map(|(k, m)| (k, m.triangle_count()))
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
                                                    self.ctx.remove_mesh(&dm);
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
                                                let mut open_sound_wave: Option<(String, std::path::PathBuf)> = None;
                                                let mut create_ms_from_wave: Option<String> = None;
                                                let mut open_audio_asset: Option<(String, std::path::PathBuf)> = None;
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

                                                    // 3. Imported Sound Waves (.wav/.ogg/.mp3/.flac) & UE5 Audio Assets inside active Audio folder
                                                    let audio_dir = self.current_project.content_dir().join(&self.selected_folder);
                                                    let existing_patch_names: std::collections::HashSet<String> = self
                                                        .metasound_state
                                                        .graph
                                                        .patches
                                                        .iter()
                                                        .map(|p| p.name.clone())
                                                        .collect();
                                                    if let Ok(entries) = std::fs::read_dir(&audio_dir) {
                                                        let mut audio_entries: Vec<std::path::PathBuf> = entries
                                                            .flatten()
                                                            .map(|e| e.path())
                                                            .filter(|p| p.is_file())
                                                            .collect();
                                                        audio_entries.sort();
                                                        for path in audio_entries {
                                                            let full_name = path.file_name().and_then(|s| s.to_str()).unwrap_or("").to_string();
                                                            let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();

                                                            // A) Imported Sound Wave (.wav, .ogg, .mp3, .flac) -> Normal Sound Wave Editor (NOT MetaSound!)
                                                            if matches!(ext.as_str(), "wav" | "ogg" | "mp3" | "flac") {
                                                                let fname = path.file_stem().and_then(|s| s.to_str()).unwrap_or("Audio").to_string();
                                                                if !q.is_empty() && !fname.to_lowercase().contains(&q) { continue; }
                                                                let selected = self.selected_asset_name.as_deref() == Some(fname.as_str());
                                                                let resp = ue5_panels::draw_ue5_asset_tile(
                                                                    ui,
                                                                    &fname,
                                                                    &format!("Sound Wave (.{})", ext),
                                                                    "WAV",
                                                                    Color32::from_rgb(76, 178, 224),
                                                                    None,
                                                                    selected,
                                                                );
                                                                if resp.clicked() {
                                                                    self.selected_asset_name = Some(fname.clone());
                                                                }
                                                                if resp.double_clicked() {
                                                                    open_sound_wave = Some((fname.clone(), path.clone()));
                                                                }
                                                                resp.context_menu(|ui| {
                                                                    if ui.button("🔊 Open in Sound Wave Editor").clicked() {
                                                                        open_sound_wave = Some((fname.clone(), path.clone()));
                                                                        ui.close_menu();
                                                                    }
                                                                    if ui.button("🎛 Create MetaSound from Wave").clicked() {
                                                                        create_ms_from_wave = Some(fname.clone());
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
                                                                continue;
                                                            }

                                                            // B) UE5 Audio Middleware & MetaSound assets on disk
                                                            let audio_meta = if full_name.ends_with(".metasound.json") {
                                                                let stem = full_name.trim_end_matches(".metasound.json").to_string();
                                                                if existing_patch_names.contains(&stem) { None } else {
                                                                    Some((stem, "MetaSound Source", "MS", Color32::from_rgb(174, 114, 242)))
                                                                }
                                                            } else if full_name.ends_with(".mspatch.json") {
                                                                let stem = full_name.trim_end_matches(".mspatch.json").to_string();
                                                                if existing_patch_names.contains(&stem) { None } else {
                                                                    Some((stem, "MetaSound Patch", "MSP", Color32::from_rgb(98, 206, 152)))
                                                                }
                                                            } else if full_name.ends_with(".soundcue.json") {
                                                                Some((full_name.trim_end_matches(".soundcue.json").to_string(), "Sound Cue", "CUE", Color32::from_rgb(86, 198, 232)))
                                                            } else if full_name.ends_with(".attenuation.json") {
                                                                Some((full_name.trim_end_matches(".attenuation.json").to_string(), "Sound Attenuation", "ATT", Color32::from_rgb(106, 184, 224)))
                                                            } else if full_name.ends_with(".soundmix.json") {
                                                                Some((full_name.trim_end_matches(".soundmix.json").to_string(), "Sound Mix", "MIX", Color32::from_rgb(84, 188, 174)))
                                                            } else if full_name.ends_with(".submix.json") {
                                                                Some((full_name.trim_end_matches(".submix.json").to_string(), "Sound Submix", "SUB", Color32::from_rgb(96, 166, 214)))
                                                            } else {
                                                                None
                                                            };

                                                            if let Some((stem, sub, badge, col)) = audio_meta {
                                                                if !q.is_empty() && !stem.to_lowercase().contains(&q) { continue; }
                                                                let selected = self.selected_asset_name.as_deref() == Some(stem.as_str());
                                                                let resp = ue5_panels::draw_ue5_asset_tile(
                                                                    ui,
                                                                    &stem,
                                                                    sub,
                                                                    badge,
                                                                    col,
                                                                    None,
                                                                    selected,
                                                                );
                                                                if resp.clicked() {
                                                                    self.selected_asset_name = Some(stem.clone());
                                                                }
                                                                if resp.double_clicked() {
                                                                    open_audio_asset = Some((stem.clone(), path.clone()));
                                                                }
                                                                resp.context_menu(|ui| {
                                                                    if ui.button(format!("🎵 Open {} Editor", sub)).clicked() {
                                                                        open_audio_asset = Some((stem.clone(), path.clone()));
                                                                        ui.close_menu();
                                                                    }
                                                                    ui.separator();
                                                                    if ui
                                                                        .button(egui::RichText::new("🗑 Delete Audio Asset").color(Color32::from_rgb(235, 92, 92)))
                                                                        .clicked()
                                                                    {
                                                                        del_audio_file = Some((stem.clone(), path.clone()));
                                                                        ui.close_menu();
                                                                    }
                                                                });
                                                            }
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

                                                if let Some((fname, fpath)) = open_sound_wave {
                                                    if !self.audio_samples.contains_key(&fname) {
                                                        let mut ae = engine_audio::AudioEngine::new();
                                                        if ae.load_wav(&fname, &fpath).is_ok() {
                                                            if let Some(samples) = ae.samples.remove(&fname) {
                                                                self.audio_samples.insert(fname.clone(), samples);
                                                            }
                                                        }
                                                    }
                                                    self.metasound_state.sound_wave.sample_name = fname.clone();
                                                    self.metasound_state.sound_wave.source_path = Some(fpath);
                                                    self.metasound_state.sound_wave.trim_start = 0.0;
                                                    self.metasound_state.sound_wave.trim_end = 1.0;
                                                    self.metasound_state.sound_wave.status_msg = format!("🔊 Sound Wave '{}' caricato", fname);
                                                    self.metasound_state.active_tab = crate::metasound::MetaSoundTab::SoundWave;
                                                    let tab = crate::app::editor_tabs::EditorTab::MetaSound;
                                                    if !self.open_tabs.contains(&tab) {
                                                        self.open_tabs.push(tab.clone());
                                                    }
                                                    self.active_tab = tab;
                                                    self.show_toast(format!("🔊 Aperto '{}' nel Sound Wave Editor", fname));
                                                }

                                                if let Some(wave_name) = create_ms_from_wave {
                                                    let mut patch = engine_audio::MetaSoundPatch::new(
                                                        format!("MS_{}", wave_name),
                                                        engine_audio::AudioBus::Sfx,
                                                        2.5,
                                                    );
                                                    let w_id = patch.add_node(
                                                        format!("Wave: {}", wave_name),
                                                        [40.0, 80.0],
                                                        engine_audio::DspNodeKind::WavePlayer {
                                                            sample_name: wave_name.clone(),
                                                            pitch_ratio: 1.0,
                                                            looping: false,
                                                            gain: 1.0,
                                                        },
                                                    );
                                                    let mix_id = patch.add_node(
                                                        "Audio Mixer",
                                                        [280.0, 80.0],
                                                        engine_audio::DspNodeKind::AudioMixer {
                                                            gain_a: 1.0,
                                                            gain_b: 0.5,
                                                            gain_c: 0.5,
                                                            gain_d: 0.5,
                                                        },
                                                    );
                                                    let out_id = patch.add_node(
                                                        "Stereo Output",
                                                        [520.0, 80.0],
                                                        engine_audio::DspNodeKind::AudioOutput { master_gain: 0.9 },
                                                    );
                                                    patch.connect(w_id, "out", mix_id, "in_a");
                                                    patch.connect(mix_id, "out", out_id, "in");
                                                    let pname = patch.name.clone();
                                                    self.metasound_state.graph.patches.push(patch);
                                                    self.metasound_state.graph.active_idx = self.metasound_state.graph.patches.len() - 1;
                                                    self.metasound_state.active_tab = crate::metasound::MetaSoundTab::DspGraph;
                                                    let tab = crate::app::editor_tabs::EditorTab::MetaSound;
                                                    if !self.open_tabs.contains(&tab) {
                                                        self.open_tabs.push(tab.clone());
                                                    }
                                                    self.active_tab = tab;
                                                    self.show_toast(format!("🎛 Creato MetaSound '{}' da '{}'", pname, wave_name));
                                                }

                                                if let Some((stem, fpath)) = open_audio_asset {
                                                    let fname_str = fpath.file_name().and_then(|s| s.to_str()).unwrap_or("");
                                                    if fname_str.ends_with(".attenuation.json") {
                                                        if let Ok(txt) = std::fs::read_to_string(&fpath) {
                                                            if let Ok(att) = serde_json::from_str::<crate::metasound::sound_wave_editor::SoundAttenuationAsset>(&txt) {
                                                                self.metasound_state.attenuation.asset = att;
                                                            }
                                                        }
                                                        self.metasound_state.attenuation.file_path = Some(fpath);
                                                        self.metasound_state.active_tab = crate::metasound::MetaSoundTab::Attenuation;
                                                        self.show_toast(format!("📡 Aperto Sound Attenuation '{}'", stem));
                                                    } else if fname_str.ends_with(".soundcue.json") || fname_str.ends_with(".soundmix.json") || fname_str.ends_with(".submix.json") {
                                                        self.metasound_state.active_tab = crate::metasound::MetaSoundTab::Middleware;
                                                        self.show_toast(format!("🎚 Aperto '{}' in Audio Middleware", stem));
                                                    } else {
                                                        if let Some(idx) = self.metasound_state.graph.patches.iter().position(|p| p.name == stem) {
                                                            self.metasound_state.graph.active_idx = idx;
                                                        } else if let Ok(txt) = std::fs::read_to_string(&fpath) {
                                                            if let Ok(p) = serde_json::from_str::<engine_audio::MetaSoundPatch>(&txt) {
                                                                self.metasound_state.graph.patches.push(p);
                                                                self.metasound_state.graph.active_idx = self.metasound_state.graph.patches.len() - 1;
                                                            } else {
                                                                let p = engine_audio::MetaSoundPatch::new(stem.clone(), engine_audio::AudioBus::Sfx, 2.0);
                                                                self.metasound_state.graph.patches.push(p);
                                                                self.metasound_state.graph.active_idx = self.metasound_state.graph.patches.len() - 1;
                                                            }
                                                        }
                                                        self.metasound_state.active_tab = crate::metasound::MetaSoundTab::DspGraph;
                                                        self.show_toast(format!("🎛 Aperto MetaSound '{}'", stem));
                                                    }
                                                    let tab = crate::app::editor_tabs::EditorTab::MetaSound;
                                                    if !self.open_tabs.contains(&tab) {
                                                        self.open_tabs.push(tab.clone());
                                                    }
                                                    self.active_tab = tab;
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
                                                ui.small("Doppio click su WAV: Sound Wave Editor  |  Doppio click su MS/MSP/CUE/ATT/MIX/SUB: MetaSound & Audio Middleware.");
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
                                                let mut open_level_path: Option<std::path::PathBuf> = None;
                                                let mut delete_level_path: Option<(String, std::path::PathBuf)> = None;
                                                ui.horizontal_wrapped(|ui| {
                                                    // List ONLY real `.scene.json` levels belonging to THIS project's `Content/`
                                                    // (never hardcoded template resets or maps from other templates!)
                                                    let content_root = self.current_project.content_dir();
                                                    let folder_dir = content_root.join(&self.selected_folder);
                                                    let mut scene_files: Vec<(String, std::path::PathBuf)> =
                                                        if folder_dir.is_dir() && self.selected_folder != "Maps" && self.selected_folder != "Levels" {
                                                            std::fs::read_dir(&folder_dir)
                                                                .into_iter()
                                                                .flatten()
                                                                .flatten()
                                                                .map(|e| e.path())
                                                                .filter(|p| {
                                                                    p.file_name()
                                                                        .and_then(|n| n.to_str())
                                                                        .map(|s| s.ends_with(".scene.json"))
                                                                        .unwrap_or(false)
                                                                })
                                                                .map(|p| {
                                                                    let stem = p
                                                                        .file_name()
                                                                        .and_then(|n| n.to_str())
                                                                        .unwrap_or("Level")
                                                                        .trim_end_matches(".scene.json")
                                                                        .to_string();
                                                                    (stem, p)
                                                                })
                                                                .collect()
                                                        } else {
                                                            engine_core::level_streaming::LevelStreamingManager::discover_project_levels(&content_root)
                                                        };
                                                    scene_files.sort_by(|a, b| a.0.cmp(&b.0));

                                                    if scene_files.is_empty() {
                                                        ui.colored_label(
                                                            Color32::from_gray(150),
                                                            "Nessuna mappa .scene.json in questo progetto. Usa '+ Add -> Level' per crearne una.",
                                                        );
                                                    }

                                                    for (lname, lpath) in scene_files {
                                                        if !q.is_empty() && !lname.to_lowercase().contains(&q) {
                                                            continue;
                                                        }
                                                        let is_active = self.active_level_path.as_deref() == Some(lpath.as_path())
                                                            || level_name == lname;
                                                        let sub = if is_active { "Active Level" } else { "Project Level" };
                                                        let resp = ue5_panels::draw_ue5_asset_tile(
                                                            ui,
                                                            &lname,
                                                            sub,
                                                            "MAP",
                                                            theme::UE5_ASSET_MAP,
                                                            None,
                                                            self.selected_asset_name.as_deref() == Some(lname.as_str()),
                                                        );
                                                        if resp.clicked() {
                                                            self.selected_asset_name = Some(lname.clone());
                                                        }
                                                        if resp.double_clicked() {
                                                            open_level_path = Some(lpath.clone());
                                                        }
                                                        resp.context_menu(|ui| {
                                                            if ui.button("📂 Open Level").clicked() {
                                                                open_level_path = Some(lpath.clone());
                                                                ui.close_menu();
                                                            }
                                                            ui.separator();
                                                            if ui
                                                                .button(egui::RichText::new("🗑 Delete Level").color(Color32::from_rgb(235, 92, 92)))
                                                                .clicked()
                                                            {
                                                                delete_level_path = Some((lname.clone(), lpath.clone()));
                                                                ui.close_menu();
                                                            }
                                                        });
                                                    }
                                                });
                                                ui.small("Fai doppio clic su qualsiasi Livello (MAP) di questo progetto per caricarlo (le modifiche correnti vengono salvate automaticamente).");
                                                if let Some(lpath) = open_level_path {
                                                    self.open_project_level(&lpath);
                                                }
                                                if let Some((lname, lpath)) = delete_level_path {
                                                    let _ = std::fs::remove_file(&lpath);
                                                    if self.active_level_path.as_deref() == Some(lpath.as_path()) {
                                                        self.active_level_path = None;
                                                    }
                                                    if self.selected_asset_name.as_deref() == Some(lname.as_str()) {
                                                        self.selected_asset_name = None;
                                                    }
                                                    self.show_toast(format!("🗑 Eliminato livello '{}'", lname));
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
                                            "Characters" => {
                                                // 1) Expose all Character Blueprints of this project (e.g. `BP_HorrorSurvivor`, `BP_ZombieEnemy`,
                                                //    `BP_ThirdPersonCharacter`, `BP_FirstPersonCharacter`, `BP_StarterCharacter`) directly inside `Characters`!
                                                let mut char_bps: Vec<(String, String)> = Vec::new();
                                                {
                                                    let reg = self.ctx.classes.read();
                                                    let lib = self.blueprints.read();
                                                    for (gname, g) in &lib.graphs {
                                                        let is_char_cls = reg
                                                            .get(gname)
                                                            .and_then(|c| c.parent.as_deref())
                                                            .map(|p| p == "Character" || p == "Pawn")
                                                            .unwrap_or(false);
                                                        let lower_g = gname.to_lowercase();
                                                        if g.parent_class == "Character"
                                                            || g.parent_class == "Pawn"
                                                            || is_char_cls
                                                            || lower_g.contains("character")
                                                            || lower_g.contains("survivor")
                                                            || lower_g.contains("zombie")
                                                        {
                                                            let role = if lower_g.contains("survivor")
                                                                || lower_g.contains("thirdperson")
                                                                || lower_g.contains("firstperson")
                                                                || lower_g.contains("startercharacter")
                                                            {
                                                                "Playable Character BP"
                                                            } else if lower_g.contains("zombie") || lower_g.contains("enemy") {
                                                                "AI Character BP"
                                                            } else {
                                                                "Character Blueprint"
                                                            };
                                                            char_bps.push((gname.clone(), role.to_string()));
                                                        }
                                                    }
                                                }
                                                char_bps.sort_by(|a, b| a.0.cmp(&b.0));

                                                let mut open_char_bp: Option<String> = None;
                                                let sks = crate::app::panels::animation::skeletal_mesh::discover_project_skeletal_meshes(
                                                    &self.current_project.content_dir(),
                                                );
                                                let mut open_sk: Option<crate::app::panels::animation::skeletal_mesh::SkeletalMeshAsset> = None;
                                                ui.horizontal_wrapped(|ui| {
                                                    for (bp_name, role_sub) in &char_bps {
                                                        if !q.is_empty() && !bp_name.to_lowercase().contains(&q) {
                                                            continue;
                                                        }
                                                        let selected = self.selected_asset_name.as_deref() == Some(bp_name.as_str());
                                                        let accent = ue5_panels::blueprint_class_accent("Character");
                                                        let resp = ue5_panels::draw_ue5_asset_tile(
                                                            ui,
                                                            bp_name,
                                                            role_sub,
                                                            "BP",
                                                            accent,
                                                            None,
                                                            selected,
                                                        );
                                                        if resp.clicked() {
                                                            self.selected_asset_name = Some(bp_name.clone());
                                                        }
                                                        if resp.double_clicked() {
                                                            open_char_bp = Some(bp_name.clone());
                                                        }
                                                        resp.context_menu(|ui| {
                                                            if ui.button("📘 Apri Character Blueprint Editor").clicked() {
                                                                open_char_bp = Some(bp_name.clone());
                                                                ui.close_menu();
                                                            }
                                                        });
                                                    }
                                                    for sk in &sks {
                                                        if !q.is_empty() && !sk.name.to_lowercase().contains(&q) { continue; }
                                                        let selected = self.selected_asset_name.as_deref() == Some(sk.name.as_str());
                                                        let resp = ue5_panels::draw_ue5_asset_tile(
                                                            ui,
                                                            &sk.name,
                                                            &format!("Skeletal Mesh ({} bones)", sk.bones.len()),
                                                            "SKM",
                                                            Color32::from_rgb(226, 98, 168),
                                                            None,
                                                            selected,
                                                        );
                                                        if resp.clicked() {
                                                            self.selected_asset_name = Some(sk.name.clone());
                                                        }
                                                        if resp.double_clicked() {
                                                            open_sk = Some(sk.clone());
                                                        }
                                                    }
                                                });
                                                if let Some(bp) = open_char_bp {
                                                    self.active_blueprint_name = bp.clone();
                                                    let tab = crate::app::editor_tabs::EditorTab::Blueprint(bp);
                                                    if !self.open_tabs.contains(&tab) {
                                                        self.open_tabs.push(tab.clone());
                                                    }
                                                    self.active_tab = tab;
                                                }
                                                if let Some(sk) = open_sk {
                                                    let st_id = egui::Id::new(crate::app::panels::animation::ANIM_SUITE_STATE_ID);
                                                    let mut st: crate::app::panels::animation::AnimSuiteState =
                                                        ui_ctx.data(|d| d.get_temp(st_id).unwrap_or_default());
                                                    st.active_sk = sk.clone();
                                                    st.mode = crate::app::panels::animation::AnimEditorMode::SkeletalMesh;
                                                    ui_ctx.data_mut(|d| d.insert_temp(st_id, st));
                                                    self.open_editor_tab(crate::app::editor_tabs::EditorTab::AnimBlueprint);
                                                    self.show_toast(format!("🧍 Aperta Skeletal Mesh '{}'", sk.name));
                                                }
                                                ui.small("Doppio click su un Character Blueprint (BP) per modificarne logica, variabili e componenti 3D | Doppio click su una Skeletal Mesh (SKM) per l'Animation Editor.");
                                            }
                                            "Animations" => {
                                                let mut open_abp_tab = false;
                                                let dir = self.current_project.content_dir().join(&self.selected_folder);
                                                let mut disk_anims: Vec<(String, std::path::PathBuf)> = Vec::new();
                                                if let Ok(entries) = std::fs::read_dir(&dir) {
                                                    for entry in entries.flatten() {
                                                        let p = entry.path();
                                                        if p.is_file() {
                                                            if let Some(n) = p.file_name().and_then(|s| s.to_str()) {
                                                                disk_anims.push((n.to_string(), p));
                                                            }
                                                        }
                                                    }
                                                }
                                                disk_anims.sort_by(|a, b| a.0.cmp(&b.0));
                                                let mut open_anim_file: Option<std::path::PathBuf> = None;
                                                ui.horizontal_wrapped(|ui| {
                                                    // Active ABP
                                                    let abp_name = self.abp.name.clone();
                                                    if q.is_empty() || abp_name.to_lowercase().contains(&q) {
                                                        let resp = ue5_panels::draw_ue5_asset_tile(
                                                            ui,
                                                            &abp_name,
                                                            "Anim Blueprint",
                                                            "ABP",
                                                            Color32::from_rgb(232, 142, 42),
                                                            None,
                                                            self.selected_asset_name.as_deref() == Some(abp_name.as_str()),
                                                        );
                                                        if resp.clicked() { self.selected_asset_name = Some(abp_name.clone()); }
                                                        if resp.double_clicked() { open_abp_tab = true; }
                                                    }
                                                    for (fname, fpath) in &disk_anims {
                                                        if !q.is_empty() && !fname.to_lowercase().contains(&q) { continue; }
                                                        let (disp, sub, badge, col) = if fname.ends_with(".abp.json") {
                                                            (fname.trim_end_matches(".abp.json"), "Anim Blueprint", "ABP", Color32::from_rgb(232, 142, 42))
                                                        } else if fname.ends_with(".montage.json") {
                                                            (fname.trim_end_matches(".montage.json"), "Anim Montage", "AM", Color32::from_rgb(216, 128, 48))
                                                        } else if fname.ends_with(".blendspace.json") {
                                                            (fname.trim_end_matches(".blendspace.json"), "Blend Space", "BS", Color32::from_rgb(198, 148, 52))
                                                        } else {
                                                            (fname.as_str(), "Animation Asset", "ANIM", Color32::from_rgb(198, 148, 52))
                                                        };
                                                        let resp = ue5_panels::draw_ue5_asset_tile(
                                                            ui, disp, sub, badge, col, None,
                                                            self.selected_asset_name.as_deref() == Some(disp),
                                                        );
                                                        if resp.clicked() { self.selected_asset_name = Some(disp.to_string()); }
                                                        if resp.double_clicked() { open_anim_file = Some(fpath.clone()); }
                                                    }
                                                });
                                                if let Some(fp) = open_anim_file {
                                                    self.open_anim_asset_from_file(ui_ctx, &fp);
                                                } else if open_abp_tab {
                                                    self.open_editor_tab(crate::app::editor_tabs::EditorTab::AnimBlueprint);
                                                }
                                                ui.small("Doppio click per aprire nell'Animation Blueprint / Montage / Blend Space Editor.");
                                            }
                                            "PreRendered" => {
                                                #[cfg(feature = "plugin_prerendered_bg")]
                                                {
                                                    let zones_snap = self.prerendered_bg.zones.clone();
                                                    let mut preview_zone: Option<plugin_prerendered_bg::PreRenderedCameraZone> = None;
                                                    ui.horizontal_wrapped(|ui| {
                                                        for z in &zones_snap {
                                                            if !q.is_empty() && !z.id.to_lowercase().contains(&q) { continue; }
                                                            let resp = ue5_panels::draw_ue5_asset_tile(
                                                                ui,
                                                                &z.id,
                                                                &z.display_title,
                                                                "CAM",
                                                                Color32::from_rgb(76, 168, 224),
                                                                None,
                                                                self.prerendered_bg.active_zone_id.as_deref() == Some(z.id.as_str()),
                                                            );
                                                            if resp.clicked() { self.selected_asset_name = Some(z.id.clone()); }
                                                            if resp.double_clicked() { preview_zone = Some(z.clone()); }
                                                        }
                                                    });
                                                    if let Some(z) = preview_zone {
                                                        self.prerendered_bg.enabled = true;
                                                        self.prerendered_bg.active_zone_id = Some(z.id.clone());
                                                        self.camera.position = z.camera_pos;
                                                        self.camera.target = z.camera_target;
                                                        self.camera.fov_degrees = z.fov_degrees;
                                                        let ws = crate::packager::resolve_workspace_root();
                                                        if let Some(r) = self.renderer.as_mut() {
                                                            r.prerendered_mode = true;
                                                            let _ = r.load_prerendered_plate(
                                                                &ws.join(&z.background_plate_path),
                                                                z.depth_mask_path.as_deref().map(|d| ws.join(d)).as_deref(),
                                                            );
                                                        }
                                                        self.show_toast(format!("🎬 Anteprima inquadratura '{}'", z.display_title));
                                                    }
                                                    ui.small("Doppio click su una Camera Zone per attivare subito il fondale pre-renderizzato nella Viewport.");
                                                }
                                                #[cfg(not(feature = "plugin_prerendered_bg"))]
                                                {
                                                    ui.small("Plugin `plugin_prerendered_bg` non abilitato in questa build.");
                                                }
                                            }
                                            "Weapons" => {
                                                let mut open_bp: Option<String> = None;
                                                let w_bps: Vec<String> = self
                                                    .blueprints
                                                    .read()
                                                    .graphs
                                                    .keys()
                                                    .filter(|k| k.contains("Weapon") || k.contains("Ammo") || k.contains("Pistol"))
                                                    .cloned()
                                                    .collect();
                                                ui.horizontal_wrapped(|ui| {
                                                    for wn in &w_bps {
                                                        if !q.is_empty() && !wn.to_lowercase().contains(&q) { continue; }
                                                        let resp = ue5_panels::draw_ue5_asset_tile(
                                                            ui, wn, "Weapon Blueprint", "WP", Color32::from_rgb(212, 92, 54), None,
                                                            self.selected_asset_name.as_deref() == Some(wn.as_str()),
                                                        );
                                                        if resp.clicked() { self.selected_asset_name = Some(wn.clone()); }
                                                        if resp.double_clicked() { open_bp = Some(wn.clone()); }
                                                    }
                                                });
                                                if let Some(bp) = open_bp {
                                                    self.active_blueprint_name = bp.clone();
                                                    self.open_editor_tab(crate::app::editor_tabs::EditorTab::Blueprint(bp));
                                                }
                                            }
                                            _ if self.selected_folder != "All Content" => {
                                                // Inside ANY parent/custom folder (e.g. `SurvivalHorror`, `SurvivalHorror/Mansion`, custom folders):
                                                // show direct subfolders first (double-click to enter!) and then all files on disk!
                                                let dir = self.current_project.content_dir().join(&self.selected_folder);
                                                let mut subdirs: Vec<String> = Vec::new();
                                                let mut files: Vec<(String, std::path::PathBuf)> = Vec::new();
                                                if let Ok(entries) = std::fs::read_dir(&dir) {
                                                    for entry in entries.flatten() {
                                                        let p = entry.path();
                                                        if p.is_dir() {
                                                            if let Some(dname) = p.file_name().and_then(|n| n.to_str()) {
                                                                subdirs.push(dname.to_string());
                                                            }
                                                        } else if p.is_file() {
                                                            if let Some(fname) = p.file_name().and_then(|n| n.to_str()) {
                                                                files.push((fname.to_string(), p));
                                                            }
                                                        }
                                                    }
                                                }
                                                subdirs.sort();
                                                files.sort_by(|a, b| a.0.cmp(&b.0));

                                                let mut enter_subdir: Option<String> = None;
                                                if subdirs.is_empty() && files.is_empty() {
                                                    ui.small(format!(
                                                        "Cartella 'Content/{}' vuota — Fai click destro qui per creare un nuovo Level o Asset.",
                                                        self.selected_folder
                                                    ));
                                                } else {
                                                    ui.horizontal_wrapped(|ui| {
                                                        for dname in &subdirs {
                                                            if !q.is_empty() && !dname.to_lowercase().contains(&q) { continue; }
                                                            let resp = ue5_panels::draw_ue5_asset_tile(
                                                                ui,
                                                                dname,
                                                                "Folder",
                                                                "📁",
                                                                theme::UE5_FOLDER_GOLD,
                                                                None,
                                                                self.selected_asset_name.as_deref() == Some(dname.as_str()),
                                                            );
                                                            if resp.clicked() {
                                                                self.selected_asset_name = Some(dname.clone());
                                                            }
                                                            if resp.double_clicked() {
                                                                enter_subdir = Some(format!("{}/{}", self.selected_folder, dname));
                                                            }
                                                        }
                                                        for (fname, fpath) in &files {
                                                            if !q.is_empty() && !fname.to_lowercase().contains(&q) {
                                                                continue;
                                                            }
                                                            let is_level = fname.ends_with(".scene.json");
                                                            let is_abp = fname.ends_with(".abp.json");
                                                            let is_montage = fname.ends_with(".montage.json");
                                                            let is_bs = fname.ends_with(".blendspace.json");
                                                            let is_skm = fname.ends_with(".skmesh.json");
                                                            let is_anim = is_abp || is_montage || is_bs || is_skm;
                                                            let lower_name = fname.to_lowercase();
                                                            let is_wav = lower_name.ends_with(".wav")
                                                                || lower_name.ends_with(".ogg")
                                                                || lower_name.ends_with(".mp3")
                                                                || lower_name.ends_with(".flac");
                                                            let is_ms = fname.ends_with(".metasound.json");
                                                            let is_msp = fname.ends_with(".mspatch.json");
                                                            let is_cue = fname.ends_with(".soundcue.json");
                                                            let is_att = fname.ends_with(".attenuation.json");
                                                            let is_mix = fname.ends_with(".soundmix.json");
                                                            let is_sub = fname.ends_with(".submix.json");
                                                            let is_ia = fname.ends_with(".ia.json");
                                                            let is_imc = fname.ends_with(".imc.json");
                                                            let is_audio_asset = is_ms || is_msp || is_cue || is_att || is_mix || is_sub;
                                                            let display = if is_level {
                                                                fname.trim_end_matches(".scene.json").to_string()
                                                            } else if is_abp {
                                                                fname.trim_end_matches(".abp.json").to_string()
                                                            } else if is_montage {
                                                                fname.trim_end_matches(".montage.json").to_string()
                                                            } else if is_bs {
                                                                fname.trim_end_matches(".blendspace.json").to_string()
                                                            } else if is_skm {
                                                                fname.trim_end_matches(".skmesh.json").to_string()
                                                            } else if is_ms {
                                                                fname.trim_end_matches(".metasound.json").to_string()
                                                            } else if is_msp {
                                                                fname.trim_end_matches(".mspatch.json").to_string()
                                                            } else if is_cue {
                                                                fname.trim_end_matches(".soundcue.json").to_string()
                                                            } else if is_att {
                                                                fname.trim_end_matches(".attenuation.json").to_string()
                                                            } else if is_mix {
                                                                fname.trim_end_matches(".soundmix.json").to_string()
                                                            } else if is_sub {
                                                                fname.trim_end_matches(".submix.json").to_string()
                                                            } else if is_ia {
                                                                fname.trim_end_matches(".ia.json").to_string()
                                                            } else if is_imc {
                                                                fname.trim_end_matches(".imc.json").to_string()
                                                            } else if is_wav {
                                                                fpath.file_stem().and_then(|s| s.to_str()).unwrap_or(fname).to_string()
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
                                                            } else if is_skm {
                                                                ("Skeletal Mesh", "SKM", Color32::from_rgb(226, 98, 168))
                                                            } else if is_wav {
                                                                ("Sound Wave", "WAV", Color32::from_rgb(76, 178, 224))
                                                            } else if is_ms {
                                                                ("MetaSound Source", "MS", Color32::from_rgb(174, 114, 242))
                                                            } else if is_msp {
                                                                ("MetaSound Patch", "MSP", Color32::from_rgb(98, 206, 152))
                                                            } else if is_cue {
                                                                ("Sound Cue", "CUE", Color32::from_rgb(86, 198, 232))
                                                            } else if is_att {
                                                                ("Sound Attenuation", "ATT", Color32::from_rgb(106, 184, 224))
                                                            } else if is_mix {
                                                                ("Sound Mix", "MIX", Color32::from_rgb(84, 188, 174))
                                                            } else if is_sub {
                                                                ("Sound Submix", "SUB", Color32::from_rgb(96, 166, 214))
                                                            } else if is_ia {
                                                                ("Input Action", "IA", Color32::from_rgb(72, 166, 232))
                                                            } else if is_imc {
                                                                ("Mapping Context", "IMC", Color32::from_rgb(52, 188, 178))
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
                                                            } else if resp.double_clicked() && is_wav {
                                                                if !self.audio_samples.contains_key(&display) {
                                                                    let mut ae = engine_audio::AudioEngine::new();
                                                                    if ae.load_wav(&display, fpath).is_ok() {
                                                                        if let Some(samples) = ae.samples.remove(&display) {
                                                                            self.audio_samples.insert(display.clone(), samples);
                                                                        }
                                                                    }
                                                                }
                                                                self.metasound_state.sound_wave.sample_name = display.clone();
                                                                self.metasound_state.sound_wave.source_path = Some(fpath.clone());
                                                                self.metasound_state.active_tab = crate::metasound::MetaSoundTab::SoundWave;
                                                                let tab = crate::app::editor_tabs::EditorTab::MetaSound;
                                                                if !self.open_tabs.contains(&tab) { self.open_tabs.push(tab.clone()); }
                                                                self.active_tab = tab;
                                                                self.show_toast(format!("🔊 Aperto '{}' nel Sound Wave Editor", display));
                                                            } else if resp.double_clicked() && is_audio_asset {
                                                                if is_att {
                                                                    if let Ok(txt) = std::fs::read_to_string(fpath) {
                                                                        if let Ok(att) = serde_json::from_str::<crate::metasound::sound_wave_editor::SoundAttenuationAsset>(&txt) {
                                                                            self.metasound_state.attenuation.asset = att;
                                                                        }
                                                                    }
                                                                    self.metasound_state.attenuation.file_path = Some(fpath.clone());
                                                                    self.metasound_state.active_tab = crate::metasound::MetaSoundTab::Attenuation;
                                                                } else if is_cue || is_mix || is_sub {
                                                                    self.metasound_state.active_tab = crate::metasound::MetaSoundTab::Middleware;
                                                                } else {
                                                                    if let Some(idx) = self.metasound_state.graph.patches.iter().position(|p| p.name == display) {
                                                                        self.metasound_state.graph.active_idx = idx;
                                                                    } else {
                                                                        let p = std::fs::read_to_string(fpath)
                                                                            .ok()
                                                                            .and_then(|t| serde_json::from_str::<engine_audio::MetaSoundPatch>(&t).ok())
                                                                            .unwrap_or_else(|| engine_audio::MetaSoundPatch::new(display.clone(), engine_audio::AudioBus::Sfx, 2.0));
                                                                        self.metasound_state.graph.patches.push(p);
                                                                        self.metasound_state.graph.active_idx = self.metasound_state.graph.patches.len() - 1;
                                                                    }
                                                                    self.metasound_state.active_tab = crate::metasound::MetaSoundTab::DspGraph;
                                                                }
                                                                let tab = crate::app::editor_tabs::EditorTab::MetaSound;
                                                                if !self.open_tabs.contains(&tab) { self.open_tabs.push(tab.clone()); }
                                                                self.active_tab = tab;
                                                                self.show_toast(format!("🎵 Aperto '{}' ({})", display, sub));
                                                            } else if resp.double_clicked() && is_ia {
                                                                if let Ok(txt) = std::fs::read_to_string(fpath) {
                                                                    if let Ok(ia) = serde_json::from_str::<engine_core::enhanced_input::InputAction>(&txt) {
                                                                        let n = ia.name.clone();
                                                                        self.ctx.enhanced_input.write().register_action(ia);
                                                                        self.open_editor_tab(crate::app::editor_tabs::EditorTab::InputActionEditor(n));
                                                                    }
                                                                }
                                                            } else if resp.double_clicked() && is_imc {
                                                                if let Ok(txt) = std::fs::read_to_string(fpath) {
                                                                    if let Ok(imc) = serde_json::from_str::<engine_core::enhanced_input::InputMappingContext>(&txt) {
                                                                        let n = imc.name.clone();
                                                                        self.ctx.enhanced_input.write().register_context(imc);
                                                                        self.open_editor_tab(crate::app::editor_tabs::EditorTab::InputMappingContextEditor(n));
                                                                    }
                                                                }
                                                            } else if resp.double_clicked() && is_level {
                                                                self.open_project_level(fpath);
                                                            }
                                                            resp.context_menu(|ui| {
                                                                if is_anim && ui.button("🦴 Open in Animation Editor").clicked() {
                                                                    self.open_anim_asset_from_file(ui_ctx, fpath);
                                                                    ui.close_menu();
                                                                }
                                                                if is_ia && ui.button("🎮 Open Input Action").clicked() {
                                                                    if let Ok(txt) = std::fs::read_to_string(fpath) {
                                                                        if let Ok(ia) = serde_json::from_str::<engine_core::enhanced_input::InputAction>(&txt) {
                                                                            let n = ia.name.clone();
                                                                            self.ctx.enhanced_input.write().register_action(ia);
                                                                            self.open_editor_tab(crate::app::editor_tabs::EditorTab::InputActionEditor(n));
                                                                        }
                                                                    }
                                                                    ui.close_menu();
                                                                }
                                                                if is_imc && ui.button("🗺 Open Mapping Context").clicked() {
                                                                    if let Ok(txt) = std::fs::read_to_string(fpath) {
                                                                        if let Ok(imc) = serde_json::from_str::<engine_core::enhanced_input::InputMappingContext>(&txt) {
                                                                            let n = imc.name.clone();
                                                                            self.ctx.enhanced_input.write().register_context(imc);
                                                                            self.open_editor_tab(crate::app::editor_tabs::EditorTab::InputMappingContextEditor(n));
                                                                        }
                                                                    }
                                                                    ui.close_menu();
                                                                }
                                                                if is_level && ui.button("📂 Open Level").clicked() {
                                                                    self.open_project_level(fpath);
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
                                                    if let Some(sub) = enter_subdir {
                                                        self.selected_folder = sub;
                                                    }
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
                                        if cb_bg_resp.secondary_clicked() {
                                            let click_x = cb_bg_resp.interact_pointer_pos().map(|p| p.x).unwrap_or(420.0);
                                            let pass = ui_ctx.cumulative_pass_nr();
                                            ui_ctx.data_mut(|d| {
                                                d.insert_temp(egui::Id::new("ue5_cb_add_menu_open"), true);
                                                d.insert_temp(egui::Id::new("ue5_cb_add_menu_x"), click_x);
                                                d.insert_temp(egui::Id::new("ue5_cb_add_menu_opened_frame"), pass);
                                            });
                                        }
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
                                .rounding(egui::Rounding {
                                    nw: 6.0,
                                    ne: 6.0,
                                    sw: 0.0,
                                    se: 0.0,
                                })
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
                    let (cb_t, cb_frame) =
                        ue5_panels::animate_window_open(ui_ctx, "content_browser_float", true);
                    let win_resp = egui::Window::new("Content Browser")
                        .frame(cb_frame)
                        .default_size([780.0, 290.0])
                        .resizable(true)
                        .show(ui_ctx, |ui| {
                            ui.multiply_opacity(cb_t);
                            draw_content_browser(ui);
                        });
                    if let Some(ir) = win_resp {
                        if ir.response.dragged() {
                            cb_start_drag = true;
                        }
                    }
                }
                _ => {
                    // Default (1): Docked cleanly under Viewport with smooth UE5 slide-up / slide-down animation!
                    let h_id = egui::Id::new("ue5_cb_saved_height");
                    let saved_h = ui_ctx.data(|d| d.get_temp::<f32>(h_id).unwrap_or(215.0));
                    let slide_t = cb_slide_t;
                    if slide_t > 0.01 {
                        let panel = if slide_t < 0.995 {
                            egui::TopBottomPanel::bottom("ue5_content_browser")
                                .exact_height((saved_h * slide_t).max(8.0))
                                .resizable(false)
                        } else {
                            egui::TopBottomPanel::bottom("ue5_content_browser")
                                .default_height(saved_h)
                                .min_height(110.0)
                                .resizable(true)
                        };
                        let resp = panel
                            .frame(
                                egui::Frame::none()
                                    .fill(theme::UE5_PANEL)
                                    .stroke(egui::Stroke::new(1.0_f32, theme::UE5_BORDER))
                                    .inner_margin(egui::Margin::same(4.0)),
                            )
                            .show(ui_ctx, |ui| {
                                ui.multiply_opacity(slide_t);
                                draw_content_browser(ui);
                            });
                        if slide_t >= 0.995 {
                            let cur_h = resp.response.rect.height();
                            if cur_h >= 110.0 {
                                ui_ctx.data_mut(|d| d.insert_temp(h_id, cur_h));
                            }
                        }
                    }
                }
            }
            if cb_start_drag {
                next_dock_mode = 3;
                self.content_floating = true;
                self.dock_layout.set_zone(
                    crate::docking::DockPanelId::ContentBrowser,
                    crate::docking::DockZone::Floating,
                );
                self.dock_layout.dragging_panel = Some(crate::docking::DockPanelId::ContentBrowser);
            } else if next_dock_mode != dock_mode {
                let nz = match next_dock_mode {
                    2 => crate::docking::DockZone::LeftSidebar,
                    3 => crate::docking::DockZone::Floating,
                    _ => crate::docking::DockZone::Bottom,
                };
                self.dock_layout
                    .set_zone(crate::docking::DockPanelId::ContentBrowser, nz);
            }
            ui_ctx.data_mut(|d| d.insert_temp(dock_mode_id, next_dock_mode));
        }

        self.draw_cb_tool_windows(ui_ctx, latest_metrics);
        self.draw_new_level_dialog(ui_ctx);
        self.draw_anim_creation_modals(ui_ctx);
        self.draw_pending_asset_creation_dialog(ui_ctx);
    }
}
