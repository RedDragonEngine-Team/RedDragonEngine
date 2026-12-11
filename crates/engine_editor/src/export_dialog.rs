//! UE5-Style Game Export, Packaging & Distribution Settings Modal (`Esporta Gioco Standalone Windows`).

use crate::packager::{
    self, BuildProfile, ExportSettings, ExportStatus, SharedExportProgress, WindowMode,
};
use crate::theme;
use egui::{Color32, RichText, Rounding, Vec2};
use engine_core::perf_budget::FramePacingConfig;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ExportTab {
    #[default]
    General,
    DisplayAudio,
    Distribution,
}

#[derive(Default)]
pub struct ExportDialogState {
    pub open: bool,
    pub tab: ExportTab,
    pub settings: ExportSettings,
    pub job: Option<SharedExportProgress>,
    pub launch_error: Option<String>,
    pub preset_status: Option<String>,
    project_dir: Option<PathBuf>,
}

impl ExportDialogState {
    /// Opens the Export modal, auto-loading any saved `export_preset.json` for this project.
    pub fn open_for_project(
        &mut self,
        project_name: &str,
        project_dir: &Path,
        project_frame_pacing: &FramePacingConfig,
    ) {
        if let Some(loaded) = ExportSettings::load_preset_from(project_dir) {
            self.settings = loaded;
            self.preset_status = Some("Preset progetto caricato".to_string());
        } else {
            if self.project_dir.as_deref() != Some(project_dir) {
                self.settings.frame_pacing = project_frame_pacing.clone();
            }
            if !project_name.trim().is_empty()
                && (self.settings.game_name.is_empty()
                    || self.settings.game_name == "RedDragonGame")
            {
                self.settings.game_name = project_name.trim().to_string();
            }
            self.preset_status = None;
        }
        self.project_dir = Some(project_dir.to_path_buf());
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

/// Draws the centered UE5-style 3-tab Game Export, Packaging & Distribution modal window.
pub fn draw_export_dialog(
    ui_ctx: &egui::Context,
    state: &mut ExportDialogState,
    project_dir: &Path,
) -> Option<ExportDialogAction> {
    let (t, frame) =
        crate::ue5_panels::animate_window_open(ui_ctx, "game_export_dialog", state.open);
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
        .fixed_size(Vec2::new(710.0, 600.0))
        .frame(frame)
        .order(egui::Order::Foreground)
        .show(ui_ctx, |ui| {
            ui.multiply_opacity(t);

            // Header bar + Preset Save/Load
            ui.horizontal(|ui| {
                ui.colored_label(
                    theme::UE5_ACCENT,
                    RichText::new("📦 ESPORTAZIONE & DISTRIBUZIONE GIOCO — WINDOWS (.EXE)")
                        .strong()
                        .size(14.0),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add_enabled(!is_running, egui::Button::new("✕").small())
                        .on_hover_text("Chiudi finestra")
                        .clicked()
                    {
                        close_clicked = true;
                    }
                    if ui
                        .add_enabled(!is_running, egui::Button::new("💾 Salva Preset").small())
                        .on_hover_text("Salva queste impostazioni di esportazione nel progetto")
                        .clicked()
                    {
                        match state.settings.save_preset_to(project_dir) {
                            Ok(_) => state.preset_status = Some("✓ Preset salvato nel progetto".into()),
                            Err(e) => state.preset_status = Some(format!("Errore preset: {}", e)),
                        }
                    }
                });
            });

            // 3-Tab Navigation Bar
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                for (tab, label) in [
                    (ExportTab::General, "⚙ Generale & Build"),
                    (ExportTab::DisplayAudio, "🖥 Finestra, Grafica & Audio"),
                    (ExportTab::Distribution, "📦 Contenuti & Distribuzione (.ZIP)"),
                ] {
                    let active = state.tab == tab;
                    let btn = egui::Button::new(
                        RichText::new(label)
                            .color(if active { Color32::WHITE } else { Color32::from_rgb(185, 195, 210) })
                            .strong(),
                    )
                    .fill(if active { theme::UE5_ACCENT } else { theme::UE5_HEADER });
                    if ui.add(btn).clicked() {
                        state.tab = tab;
                    }
                }
                if let Some(ref ps) = state.preset_status {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.colored_label(Color32::from_rgb(130, 225, 160), RichText::new(ps).small());
                    });
                }
            });
            ui.separator();

            egui::ScrollArea::vertical()
                .id_salt("ue5_export_settings_scroll")
                .max_height(482.0)
                .show(ui, |ui| {
                    ui.add_enabled_ui(!is_running, |ui| match state.tab {
                        ExportTab::General => draw_tab_general(ui, &mut state.settings),
                        ExportTab::DisplayAudio => draw_tab_display_audio(ui, &mut state.settings),
                        ExportTab::Distribution => draw_tab_distribution(ui, &mut state.settings),
                    });

                    // Live Export Progress & Build Console Log (always visible below active tab)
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
                                zip_path,
                                total_bytes,
                                file_count,
                                blueprint_count,
                                material_count,
                            } => {
                                egui::Frame::none()
                                    .fill(Color32::from_rgba_unmultiplied(24, 72, 42, 185))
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
                                        if let Some(zp) = zip_path {
                                            ui.colored_label(
                                                Color32::from_rgb(175, 225, 255),
                                                RichText::new(format!("📦 ZIP: {}", zp.display())).small().monospace(),
                                            );
                                        }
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
                                        .max_height(105.0)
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
                ui.colored_label(
                    Color32::from_rgb(145, 158, 178),
                    RichText::new(format!(
                        "Profilo: {}  |  {}×{}",
                        state.settings.build_profile.target_subdir().to_uppercase(),
                        state.settings.window_width,
                        state.settings.window_height
                    ))
                    .small(),
                );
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
                                .min_size(Vec2::new(220.0, 28.0)),
                        )
                        .clicked()
                    {
                        let _ = state.settings.save_preset_to(project_dir);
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

fn draw_tab_general(ui: &mut egui::Ui, s: &mut ExportSettings) {
    section_header(ui, "Identità del Gioco & Metadati");
    egui::Grid::new("export_grid_identity")
        .num_columns(2)
        .spacing([12.0, 7.0])
        .show(ui, |ui| {
            ui.label("Nome del Gioco:");
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut s.game_name)
                        .desired_width(280.0)
                        .hint_text("Es. IlMioGioco"),
                );
                ui.label("Versione:");
                ui.add(
                    egui::TextEdit::singleline(&mut s.version)
                        .desired_width(90.0)
                        .hint_text("1.0.0"),
                );
            });
            ui.end_row();

            ui.label("Studio / Autore:");
            ui.add(
                egui::TextEdit::singleline(&mut s.company_name)
                    .desired_width(440.0)
                    .hint_text("Es. RedDragon Studio"),
            );
            ui.end_row();

            ui.label("Descrizione:");
            ui.add(
                egui::TextEdit::singleline(&mut s.description)
                    .desired_width(440.0)
                    .hint_text("Breve descrizione inclusa in LEGGIMI.txt e manifest.json"),
            );
            ui.end_row();

            ui.label("Icona Finestra (.png/.ico):");
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut s.custom_icon_path)
                        .desired_width(335.0)
                        .hint_text("(Opzionale) Seleziona un'immagine PNG/ICO per l'icona"),
                );
                if ui.button("🖼 Sfoglia...").clicked() {
                    if let Some(p) = packager::pick_icon_file_windows() {
                        s.custom_icon_path = p;
                    }
                }
                if !s.custom_icon_path.is_empty() && ui.small_button("✕").clicked() {
                    s.custom_icon_path.clear();
                }
            });
            ui.end_row();
        });

    ui.add_space(10.0);
    section_header(ui, "Cartella di Destinazione");
    egui::Grid::new("export_grid_dest")
        .num_columns(2)
        .spacing([12.0, 7.0])
        .show(ui, |ui| {
            ui.label("Percorso Cartella:");
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut s.output_parent_dir)
                        .desired_width(370.0)
                        .hint_text("C:\\Percorso\\Dove\\Esportare"),
                );
                if ui
                    .button("📁 Sfoglia...")
                    .on_hover_text("Scegli la cartella di destinazione in Windows")
                    .clicked()
                {
                    if let Some(chosen) = packager::pick_export_folder_windows(&s.output_parent_dir)
                    {
                        s.output_parent_dir = chosen;
                    }
                }
            });
            ui.end_row();

            ui.label("Scelte Rapide:");
            ui.horizontal(|ui| {
                if let Some(desk) = packager::user_desktop_dir() {
                    if ui.small_button("🖥 Desktop").clicked() {
                        s.output_parent_dir = desk;
                    }
                }
                if ui.small_button("📂 Cartella Exports/").clicked() {
                    s.output_parent_dir = packager::default_exports_dir();
                }
            });
            ui.end_row();
        });

    // Live Output Path Preview
    egui::Frame::none()
        .fill(theme::UE5_BG_DARKEST)
        .inner_margin(egui::Margin::symmetric(8.0, 5.0))
        .rounding(Rounding::same(4.0))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(
                    Color32::from_rgb(145, 160, 180),
                    RichText::new("EXE:").small().strong(),
                );
                ui.colored_label(
                    Color32::from_rgb(125, 225, 155),
                    RichText::new(s.final_exe_path().display().to_string())
                        .monospace()
                        .small(),
                );
            });
            if s.create_zip_archive {
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(
                        Color32::from_rgb(145, 160, 180),
                        RichText::new("ZIP:").small().strong(),
                    );
                    ui.colored_label(
                        Color32::from_rgb(135, 200, 255),
                        RichText::new(s.final_zip_path().display().to_string())
                            .monospace()
                            .small(),
                    );
                });
            }
        });

    ui.add_space(10.0);
    section_header(ui, "Profilo di Compilazione Rust");
    ui.horizontal_wrapped(|ui| {
        for prof in [
            BuildProfile::Shipping,
            BuildProfile::Development,
            BuildProfile::Debug,
        ] {
            ui.selectable_value(&mut s.build_profile, prof, prof.label());
        }
    });
    ui.add_space(4.0);
    ui.checkbox(
        &mut s.compile_runtime_exe,
        "Compila sempre engine_runtime (.exe) prima di impacchettare",
    );
}

fn draw_tab_display_audio(ui: &mut egui::Ui, s: &mut ExportSettings) {
    use engine_core::perf_budget::PresentModePreference;

    section_header(ui, "Finestra & Risoluzione di Avvio");
    egui::Grid::new("export_grid_display")
        .num_columns(2)
        .spacing([12.0, 8.0])
        .show(ui, |ui| {
            ui.label("Modalità Finestra:");
            ui.horizontal_wrapped(|ui| {
                for mode in [
                    WindowMode::ResizableWindow,
                    WindowMode::Windowed,
                    WindowMode::BorderlessFullscreen,
                ] {
                    ui.selectable_value(&mut s.window_mode, mode, mode.label());
                }
            });
            ui.end_row();

            ui.label("Risoluzione di avvio in pixel");
            ui.horizontal(|ui| {
                ui.add(
                    egui::DragValue::new(&mut s.window_width)
                        .range(1..=u32::MAX)
                        .speed(16),
                );
                ui.label("×");
                ui.add(
                    egui::DragValue::new(&mut s.window_height)
                        .range(1..=u32::MAX)
                        .speed(16),
                );
            });
            ui.end_row();

            ui.label("Limite FPS");
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(&mut s.frame_pacing.fps_cap).range(0..=u32::MAX));
                ui.small("0 = illimitato");
            });
            ui.end_row();

            ui.label("Modalità di presentazione");
            egui::ComboBox::from_id_salt("export_present_mode")
                .selected_text(s.frame_pacing.present_mode.label())
                .show_ui(ui, |ui| {
                    for mode in [
                        PresentModePreference::Auto,
                        PresentModePreference::Fifo,
                        PresentModePreference::FifoRelaxed,
                        PresentModePreference::Mailbox,
                        PresentModePreference::Immediate,
                    ] {
                        ui.selectable_value(&mut s.frame_pacing.present_mode, mode, mode.label());
                    }
                });
            ui.end_row();

            ui.label("Sincronizzazione");
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut s.frame_pacing.vsync, "VSync in modalità automatica");
                ui.checkbox(&mut s.frame_pacing.low_latency, "Bassa latenza");
            });
            ui.end_row();

            ui.label("Frame in volo");
            ui.add(egui::DragValue::new(&mut s.frame_pacing.frames_in_flight).range(1..=3));
            ui.end_row();

            ui.label("Finestra inattiva");
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut s.frame_pacing.background_throttling, "Limita FPS");
                ui.add_enabled(
                    s.frame_pacing.background_throttling,
                    egui::DragValue::new(&mut s.frame_pacing.background_fps_cap)
                        .range(0..=u32::MAX)
                        .suffix(" FPS"),
                );
            });
            ui.end_row();

            ui.label("Opzioni Runtime:");
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut s.lock_cursor, "Blocca Cursore");
                ui.checkbox(&mut s.show_fps_overlay, "Mostra FPS & Frame-Time");
            });
            ui.end_row();
        });

    ui.add_space(12.0);
    section_header(ui, "Splash Screen & Audio");
    egui::Grid::new("export_grid_splash_audio")
        .num_columns(2)
        .spacing([12.0, 8.0])
        .show(ui, |ui| {
            ui.label("Schermata di Avvio:");
            ui.horizontal(|ui| {
                ui.checkbox(
                    &mut s.enable_splash_screen,
                    "Mostra Splash Screen con titolo e studio",
                );
                if s.enable_splash_screen {
                    ui.add(
                        egui::Slider::new(&mut s.splash_duration_secs, 0.8..=4.0)
                            .suffix(" s")
                            .fixed_decimals(1),
                    );
                }
            });
            ui.end_row();

            ui.label("Volume Master Audio:");
            let mut pct = (s.master_volume * 100.0).round();
            if ui
                .add(
                    egui::Slider::new(&mut pct, 0.0..=100.0)
                        .suffix("%")
                        .fixed_decimals(0),
                )
                .changed()
            {
                s.master_volume = (pct / 100.0).clamp(0.0, 1.0);
            }
            ui.end_row();
        });
}

fn draw_tab_distribution(ui: &mut egui::Ui, s: &mut ExportSettings) {
    section_header(
        ui,
        "Contenuti del Pacchetto (Solo asset usati dal progetto/template)",
    );
    ui.checkbox(
        &mut s.include_blueprints,
        "Compila ed esporta tutti i Blueprint del progetto",
    );
    ui.checkbox(
        &mut s.include_custom_meshes,
        "Esporta mesh personalizzate e modelli 3D importati (Content/Cooked/Meshes)",
    );
    ui.checkbox(
        &mut s.include_all_assets,
        "Includi cartella Content/ del progetto e soli asset/texture usati nella scena",
    );
    ui.checkbox(
        &mut s.include_metasounds,
        "Includi MetaSound audio patches (se presenti)",
    );
    ui.checkbox(
        &mut s.generate_manifest,
        "Genera manifest.json (elenco file, dimensioni e metadati di build)",
    );

    ui.add_space(12.0);
    section_header(ui, "Distribuzione & Azioni Post-Build");
    ui.checkbox(
        &mut s.create_zip_archive,
        "📦 Crea automaticamente archivio .ZIP pronto per la distribuzione (Win64)",
    );
    ui.checkbox(
        &mut s.clean_output_dir,
        "🧹 Pulisci vecchi file nella cartella di destinazione prima di esportare",
    );
    ui.checkbox(
        &mut s.open_folder_after_export,
        "📂 Apri automaticamente la cartella in Esplora File al termine",
    );
    ui.checkbox(
        &mut s.launch_after_export,
        "▶ Avvia automaticamente il gioco (.exe) appena finisce la compilazione",
    );
}

fn section_header(ui: &mut egui::Ui, title: &str) {
    ui.colored_label(
        Color32::from_rgb(175, 200, 235),
        RichText::new(title).strong().size(12.5),
    );
    ui.add_space(3.0);
}
