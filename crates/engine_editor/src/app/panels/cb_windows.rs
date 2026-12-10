//! Floating Editor Tool Windows (Output Log, Profiler, AI Agents MCP Hub) & Recursive Folder Tree Helpers.

use crate::{theme, ue5_panels, EditorApp};
use egui::Color32;
use engine_core::logging::LogLevel;
use engine_core::profiler::FrameMetrics;

impl EditorApp {
    pub(super) fn draw_cb_tool_windows(&mut self, ui_ctx: &egui::Context, _latest_metrics: Option<&FrameMetrics>) {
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

            self.profiler_panel.record_frame(&self.ctx);
            let mut show_prof = ui_ctx.data(|d| d.get_temp::<bool>(egui::Id::new("win_profiler")).unwrap_or(false));
            if show_prof {
                let (t, frame) = ue5_panels::animate_window_open(ui_ctx, "win_profiler_anim", true);
                let pb_count = self.physics.metrics().total_colliders;
                let part_count = self.niagara.total_particles();
                let npc_count = self.zombie_enemies.len();
                let bp_count = self.blueprints.read().graphs.len();
                egui::Window::new("Unified Profiler & Multi-Subsystem Diagnostics")
                    .open(&mut show_prof)
                    .frame(frame)
                    .default_size([720.0, 390.0])
                    .resizable(true)
                    .show(ui_ctx, |ui| {
                        ui.multiply_opacity(t);
                        if let Some(renderer) = self.renderer.as_mut() {
                            ui.checkbox(&mut renderer.profile_gpu_passes, "Misura pass GPU Raster");
                            if renderer.profile_gpu_passes {
                                if let Some(times) = renderer.last_raster_pass_ms {
                                    let mut passes = [
                                        ("Setup e culling", times[0]),
                                        ("Ombre", times[1]),
                                        ("Cielo", times[2]),
                                        ("Geometria", times[3]),
                                        ("DragonFX", times[4]),
                                        ("Resolve e motion", renderer.last_raster_resolve_ms),
                                        ("UI", renderer.last_ui_gpu_ms),
                                    ];
                                    passes.sort_by(|a, b| b.1.total_cmp(&a.1));
                                    for (name, ms) in passes {
                                        ui.label(format!("{name}  {ms:.3} ms"));
                                    }
                                }
                            }
                        }
                        self.profiler_panel.draw_contents(
                            ui,
                            &self.ctx,
                            pb_count,
                            part_count,
                            npc_count,
                            bp_count,
                        );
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
    }
}

pub(super) enum FolderTreeAction {
    NewSubfolder(String),
    Rename(String),
    SetColor(String, [u8; 3]),
    ToggleFav(String),
    Delete(String),
}

pub(super) fn draw_folder_context_menu_items(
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

pub(super) fn draw_recursive_folder_tree_node(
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
                // Reserve exact triangle slot width so leaf folders align cleanly with expandable folders!
                ui.add_space(16.0);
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
        let default_open = selected_folder.starts_with(&format!("{}/", folder_rel));
        let header_state = egui::collapsing_header::CollapsingState::load_with_default_open(
            ui.ctx(),
            ui.make_persistent_id(format!("cb_tree_node_{}", folder_rel)),
            default_open,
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
