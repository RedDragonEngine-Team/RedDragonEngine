//! UE5-Style Game Export & Packaging Settings Modal (`Esporta Gioco Standalone Windows`).

use crate::packager::{
    self, BuildProfile, ExportSettings, ExportStatus, SharedExportProgress,
};
use crate::theme;
use egui::{Color32, RichText, Rounding, Vec2};

#[derive(Default)]
pub struct ExportDialogState {
    pub open: bool,
    pub settings: ExportSettings,
    pub job: Option<SharedExportProgress>,
    pub launch_error: Option<String>,
}

impl ExportDialogState {
    /// Opens the Export modal, pre-filling the game name from the active project if untouched.
    pub fn open_for_project(&mut self, project_name: &str) {
        if !project_name.trim().is_empty()
            && (self.settings.game_name.is_empty() || self.settings.game_name == "RedDragonGame")
        {
            self.settings.game_name = project_name.trim().to_string();
        }
        self.launch_error = None;
        self.open = true;
    }

    pub fn is_running(&self) -> bool {
        self.job
            .as_ref()
            .is_some_and(|j| matches!(j.lock().status, ExportStatus::Running { .. }))
    }
}

/// Actions requested by the Export dialog back to `EditorApp`.
pub enum ExportDialogAction {
    StartExport(ExportSettings),
}

/// Draws the centered UE5-style Game Export & Packaging modal window.
pub fn draw_export_dialog(
    ui_ctx: &egui::Context,
    state: &mut ExportDialogState,
) -> Option<ExportDialogAction> {
    let (t, frame) = crate::ue5_panels::animate_window_open(ui_ctx, "game_export_dialog", state.open);
    if !state.open && t <= 0.01 {
        return None;
    }

    let is_running = state.is_running();
    if is_running {
        ui_ctx.request_repaint();
    }

    // Subtle dark modal backdrop
    let screen = ui_ctx.screen_rect();
    egui::Area::new(egui::Id::new("ue5_export_dialog_backdrop"))
        .fixed_pos(screen.min)
        .order(egui::Order::Middle)
        .show(ui_ctx, |ui| {
            ui.painter().rect_filled(
                screen,
                0.0,
                Color32::from_rgba_unmultiplied(4, 6, 10, (175.0 * t) as u8),
            );
        });

    let mut action: Option<ExportDialogAction> = None;
    let mut close_clicked = false;

    egui::Window::new("Esporta Gioco Standalone (Windows .exe)")
        .id(egui::Id::new("ue5_export_dialog_window"))
        .collapsible(false)
        .resizable(false)
        .title_bar(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::new(0.0, (1.0 - t) * 18.0))
        .fixed_size(Vec2::new(660.0, 560.0))
        .frame(frame)
        .order(egui::Order::Foreground)
        .show(ui_ctx, |ui| {
            ui.multiply_opacity(t);

            // Header bar
            ui.horizontal(|ui| {
                ui.colored_label(
                    theme::UE5_ACCENT,
                    RichText::new("📦 ESPORTAZIONE GIOCO — WINDOWS STANDALONE (.EXE)")
                        .strong()
                        .size(14.5),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add_enabled(!is_running, egui::Button::new("✕").small())
                        .on_hover_text("Chiudi finestra")
                        .clicked()
                    {
                        close_clicked = true;
                    }
                });
            });
            ui.separator();

            egui::ScrollArea::vertical()
                .id_salt("ue5_export_settings_scroll")
                .max_height(462.0)
                .show(ui, |ui| {
                    ui.add_enabled_ui(!is_running, |ui| {
                        // 1. Percorso di Esportazione & Nome Gioco
                        section_header(ui, "1. Destinazione e Nome Gioco");
                        egui::Grid::new("export_grid_general")
                            .num_columns(2)
                            .spacing([12.0, 7.0])
                            .show(ui, |ui| {
                                ui.label("Nome del Gioco:");
                                ui.horizontal(|ui| {
                                    ui.add(
                                        egui::TextEdit::singleline(&mut state.settings.game_name)
                                            .desired_width(250.0)
                                            .hint_text("Es. IlMioGioco"),
                                    );
                                    ui.label("Versione:");
                                    ui.add(
                                        egui::TextEdit::singleline(&mut state.settings.version)
                                            .desired_width(80.0)
                                            .hint_text("1.0.0"),
                                    );
                                });
                                ui.end_row();

                                ui.label("Cartella di Destinazione:");
                                ui.horizontal(|ui| {
                                    ui.add(
                                        egui::TextEdit::singleline(&mut state.settings.output_parent_dir)
                                            .desired_width(355.0)
                                            .hint_text("C:\\Percorso\\Dove\\Esportare"),
                                    );
                                    if ui
                                        .button("📁 Sfoglia...")
                                        .on_hover_text("Apri finestra di Windows per scegliere la cartella")
                                        .clicked()
                                    {
                                        if let Some(chosen) =
                                            packager::pick_export_folder_windows(&state.settings.output_parent_dir)
                                        {
                                            state.settings.output_parent_dir = chosen;
                                        }
                                    }
                                });
                                ui.end_row();
                            });

                        // Preview box of resulting folder + .exe
                        egui::Frame::none()
                            .fill(theme::UE5_BG_DARKEST)
                            .inner_margin(egui::Margin::symmetric(8.0, 5.0))
                            .rounding(Rounding::same(4.0))
                            .show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                ui.horizontal_wrapped(|ui| {
                                    ui.colored_label(
                                        Color32::from_rgb(145, 160, 180),
                                        RichText::new("Output:").small().strong(),
                                    );
                                    ui.colored_label(
                                        Color32::from_rgb(125, 225, 155),
                                        RichText::new(state.settings.final_exe_path().display().to_string())
                                            .monospace()
                                            .small(),
                                    );
                                });
                            });

                        ui.add_space(10.0);

                        // 2. Compilazione Rust & Profilo
                        section_header(ui, "2. Compilazione Eseguibile (.exe)");
                        egui::Grid::new("export_grid_build")
                            .num_columns(2)
                            .spacing([12.0, 7.0])
                            .show(ui, |ui| {
                                ui.label("Profilo di Build:");
                                ui.horizontal(|ui| {
                                    ui.selectable_value(
                                        &mut state.settings.build_profile,
                                        BuildProfile::Release,
                                        BuildProfile::Release.label(),
                                    );
                                    ui.selectable_value(
                                        &mut state.settings.build_profile,
                                        BuildProfile::Debug,
                                        BuildProfile::Debug.label(),
                                    );
                                });
                                ui.end_row();

                                ui.label("Compilazione:");
                                ui.checkbox(
                                    &mut state.settings.compile_runtime_exe,
                                    "Compila sempre engine_runtime in .exe prima di impacchettare",
                                );
                                ui.end_row();
                            });

                        ui.add_space(10.0);

                        // 3. Impostazioni Finestra & Grafica Runtime
                        section_header(ui, "3. Impostazioni Finestra & Grafica");
                        egui::Grid::new("export_grid_display")
                            .num_columns(2)
                            .spacing([12.0, 7.0])
                            .show(ui, |ui| {
                                ui.label("Risoluzione Avvio:");
                                ui.horizontal(|ui| {
                                    for (lbl, w, h) in [
                                        ("720p", 1280, 720),
                                        ("1080p", 1920, 1080),
                                        ("1440p", 2560, 1440),
                                        ("4K", 3840, 2160),
                                    ] {
                                        let active =
                                            state.settings.window_width == w && state.settings.window_height == h;
                                        if ui.selectable_label(active, lbl).clicked() {
                                            state.settings.window_width = w;
                                            state.settings.window_height = h;
                                        }
                                    }
                                    ui.add_space(6.0);
                                    ui.add(
                                        egui::DragValue::new(&mut state.settings.window_width)
                                            .range(640..=7680)
                                            .speed(16),
                                    );
                                    ui.label("×");
                                    ui.add(
                                        egui::DragValue::new(&mut state.settings.window_height)
                                            .range(360..=4320)
                                            .speed(16),
                                    );
                                });
                                ui.end_row();

                                ui.label("Opzioni Runtime:");
                                ui.horizontal_wrapped(|ui| {
                                    ui.checkbox(&mut state.settings.fullscreen, "Schermo Intero (F11)");
                                    ui.checkbox(&mut state.settings.vsync, "VSync");
                                    ui.checkbox(&mut state.settings.lock_cursor, "Blocca Cursore");
                                    ui.checkbox(&mut state.settings.show_fps_overlay, "Mostra FPS");
                                });
                                ui.end_row();
                            });

                        ui.add_space(10.0);

                        // 4. Contenuti da Includere nella Cartella
                        section_header(ui, "4. Contenuti del Pacchetto");
                        ui.horizontal_wrapped(|ui| {
                            ui.checkbox(&mut state.settings.include_blueprints, "Compila ed esporta Blueprints");
                            ui.checkbox(
                                &mut state.settings.include_all_assets,
                                "Includi cartella assets/ (Personaggi, Texture, Audio)",
                            );
                            ui.checkbox(
                                &mut state.settings.open_folder_after_export,
                                "Apri cartella in Esplora File al termine",
                            );
                        });
                    });

                    // 5. Stato Esportazione & Log Live
                    if let Some(ref job) = state.job {
                        let snap = job.lock().clone();
                        ui.add_space(10.0);
                        ui.separator();

                        match &snap.status {
                            ExportStatus::Idle => {}
                            ExportStatus::Running { progress, stage } => {
                                ui.horizontal(|ui| {
                                    ui.spinner();
                                    ui.colored_label(
                                        theme::UE5_ACCENT,
                                        RichText::new(stage).strong().size(12.5),
                                    );
                                });
                                ui.add(
                                    egui::ProgressBar::new(*progress)
                                        .show_percentage()
                                        .animate(true),
                                );
                            }
                            ExportStatus::Succeeded {
                                export_dir,
                                exe_path,
                                total_bytes,
                                file_count,
                                blueprint_count,
                                material_count,
                            } => {
                                egui::Frame::none()
                                    .fill(Color32::from_rgba_unmultiplied(24, 72, 42, 180))
                                    .inner_margin(egui::Margin::same(8.0))
                                    .rounding(Rounding::same(5.0))
                                    .show(ui, |ui| {
                                        ui.set_min_width(ui.available_width());
                                        ui.colored_label(
                                            Color32::from_rgb(130, 245, 160),
                                            RichText::new(format!(
                                                "✓ Esportazione completata! ({} file, {:.1} MB — {} materiali, {} Blueprint)",
                                                file_count,
                                                *total_bytes as f64 / (1024.0 * 1024.0),
                                                material_count,
                                                blueprint_count,
                                            ))
                                            .strong(),
                                        );
                                        ui.add_space(4.0);
                                        ui.horizontal(|ui| {
                                            if ui.button("📂 Apri Cartella").clicked() {
                                                packager::open_folder_in_explorer(export_dir);
                                            }
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        RichText::new(format!(
                                                            "▶ Avvia {}",
                                                            exe_path
                                                                .file_name()
                                                                .unwrap_or_default()
                                                                .to_string_lossy()
                                                        ))
                                                        .color(Color32::WHITE)
                                                        .strong(),
                                                    )
                                                    .fill(theme::UE5_PLAY_GREEN),
                                                )
                                                .clicked()
                                            {
                                                if let Err(e) = packager::launch_exported_exe(exe_path) {
                                                    state.launch_error = Some(e);
                                                }
                                            }
                                        });
                                        if let Some(ref err) = state.launch_error {
                                            ui.colored_label(theme::UE5_AXIS_X, err);
                                        }
                                    });
                            }
                            ExportStatus::Failed { error } => {
                                egui::Frame::none()
                                    .fill(Color32::from_rgba_unmultiplied(95, 25, 25, 190))
                                    .inner_margin(egui::Margin::same(8.0))
                                    .rounding(Rounding::same(5.0))
                                    .show(ui, |ui| {
                                        ui.set_min_width(ui.available_width());
                                        ui.colored_label(
                                            Color32::from_rgb(255, 140, 140),
                                            RichText::new(format!("✕ Esportazione fallita: {}", error)).strong(),
                                        );
                                    });
                            }
                        }

                        if !snap.logs.is_empty() {
                            ui.add_space(6.0);
                            egui::Frame::none()
                                .fill(theme::UE5_BG_DARKEST)
                                .inner_margin(egui::Margin::same(6.0))
                                .rounding(Rounding::same(4.0))
                                .show(ui, |ui| {
                                    egui::ScrollArea::vertical()
                                        .id_salt("ue5_export_log_scroll")
                                        .max_height(110.0)
                                        .stick_to_bottom(true)
                                        .show(ui, |ui| {
                                            ui.set_min_width(ui.available_width());
                                            for line in &snap.logs {
                                                let col = if line.contains("[ERRORE]") {
                                                    Color32::from_rgb(255, 120, 120)
                                                } else if line.starts_with('✓') {
                                                    Color32::from_rgb(130, 235, 155)
                                                } else {
                                                    Color32::from_rgb(190, 198, 210)
                                                };
                                                ui.colored_label(col, RichText::new(line).monospace().size(10.5));
                                            }
                                        });
                                });
                        }
                    }
                });

            ui.separator();

            // Footer action buttons
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add_enabled(!is_running, egui::Button::new("  Chiudi  "))
                        .clicked()
                    {
                        close_clicked = true;
                    }
                    ui.add_space(6.0);
                    let btn_lbl = if is_running {
                        "⏳ Compilazione ed esportazione in corso..."
                    } else {
                        "📦 Esporta e Compila Gioco"
                    };
                    if ui
                        .add_enabled(
                            !is_running,
                            egui::Button::new(RichText::new(btn_lbl).color(Color32::WHITE).strong())
                                .fill(theme::UE5_ADD_GREEN)
                                .min_size(Vec2::new(210.0, 28.0)),
                        )
                        .clicked()
                    {
                        action = Some(ExportDialogAction::StartExport(state.settings.clone()));
                    }
                });
            });
        });

    if close_clicked && !is_running {
        state.open = false;
    }

    action
}

fn section_header(ui: &mut egui::Ui, title: &str) {
    ui.colored_label(
        Color32::from_rgb(175, 200, 235),
        RichText::new(title).strong().size(12.5),
    );
    ui.add_space(3.0);
}
