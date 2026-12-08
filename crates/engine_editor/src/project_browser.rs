//! Unreal Engine 5-Style Startup Project Browser.
//! Supports:
//! - Tab 1: **Nuovo Progetto** (`Blank (Vuoto)`, `Starter Content`, `Third-Person`, `Survival Horror`)
//!   creating a real project on disk under `projects/<Name>/`
//! - Tab 2: **Progetti Salvati** scanning `projects/` on disk to reload any saved project!

use crate::theme;
use egui::{Color32, Pos2, Rect, Rounding, Sense, Stroke, Vec2};
use engine_core::project::ProjectManifest;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectTemplate {
    Blank,
    StarterBase,
    ThirdPerson,
    FirstPerson,
    SurvivalHorror,
}

impl ProjectTemplate {
    pub const ALL: [ProjectTemplate; 5] = [
        ProjectTemplate::StarterBase,
        ProjectTemplate::ThirdPerson,
        ProjectTemplate::FirstPerson,
        ProjectTemplate::SurvivalHorror,
        ProjectTemplate::Blank,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::Blank => "Blank (100% Vuoto)",
            Self::StarterBase => "Starter Content (Template Base)",
            Self::ThirdPerson => "Third-Person Character",
            Self::FirstPerson => "First-Person Explorer / FPS",
            Self::SurvivalHorror => "Survival Horror (RE Camera)",
        }
    }

    pub fn id_str(self) -> &'static str {
        match self {
            Self::Blank => "Blank",
            Self::StarterBase => "StarterBase",
            Self::ThirdPerson => "ThirdPerson",
            Self::FirstPerson => "FirstPerson",
            Self::SurvivalHorror => "SurvivalHorror",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::Blank => "[]",
            Self::StarterBase => "3D",
            Self::ThirdPerson => "TP",
            Self::FirstPerson => "FP",
            Self::SurvivalHorror => "SH",
        }
    }

    pub fn color(self) -> Color32 {
        match self {
            Self::Blank => Color32::from_rgb(120, 130, 148),
            Self::StarterBase => theme::UE5_ACCENT,
            Self::ThirdPerson => theme::UE5_PLAY_GREEN,
            Self::FirstPerson => Color32::from_rgb(56, 178, 215),
            Self::SurvivalHorror => Color32::from_rgb(205, 62, 68),
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Blank => "Completamente vuoto: zero attori, zero blueprint demo, cartella Content vuota pronta per le tue cartelle.",
            Self::StarterBase => "Template base completo: terreno scolpito, fisica, Blueprint, Niagara VFX, Remy BP_ThirdPersonCharacter e materiali PBR.",
            Self::ThirdPerson => "Progetto pronto in terza persona con BP_ThirdPersonCharacter, collisioni 3D, pavimento fisico e ostacoli.",
            Self::FirstPerson => "Progetto in prima persona con mouse-look nativo, poligono con bersagli, scale blockout e BP_FirstPersonCharacter.",
            Self::SurvivalHorror => "Atmosfera survival horror con plugin PreRenderedBG + SurvivalHorror, telecamera fissa RE, spotlight e inventario modale.",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BrowserTab {
    NewProject,
    RecentProjects,
}

pub struct ProjectBrowserState {
    pub open: bool,
    tab: BrowserTab,
    pub project_name: String,
    pub selected_template: ProjectTemplate,
    pub retro_ps1_quality: bool,
    pub existing_projects: Vec<ProjectManifest>,
}

impl Default for ProjectBrowserState {
    fn default() -> Self {
        let existing = ProjectManifest::list_existing_projects();
        let tab = if existing.is_empty() {
            BrowserTab::NewProject
        } else {
            BrowserTab::RecentProjects
        };
        Self {
            open: true,
            tab,
            project_name: "MyGameProject".into(),
            selected_template: ProjectTemplate::StarterBase,
            retro_ps1_quality: false,
            existing_projects: existing,
        }
    }
}

/// Opens a native Windows File Dialog to browse and select any `.eproj.json` project on disk.
pub fn browse_project_file_dialog() -> Option<std::path::PathBuf> {
    let initial = std::env::current_dir()
        .ok()
        .map(|d| d.join(engine_core::project::PROJECTS_ROOT))
        .filter(|p| p.exists())
        .map(|p| p.to_string_lossy().replace('\'', "''"))
        .unwrap_or_default();
    let ps = format!(
        "Add-Type -AssemblyName System.Windows.Forms; \
         $d = New-Object System.Windows.Forms.OpenFileDialog; \
         $d.Title = 'Apri Progetto Engine (.eproj / .eproj.json)'; \
         $d.Filter = 'Engine Project (*.eproj;*.eproj.json)|*.eproj;*.eproj.json|All Files (*.*)|*.*'; \
         if ('{}' -ne '') {{ $d.InitialDirectory = '{}' }}; \
         if ($d.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {{ [Console]::WriteLine($d.FileName) }}",
        initial, initial
    );
    let out = std::process::Command::new("powershell")
        .args(["-NoProfile", "-STA", "-WindowStyle", "Hidden", "-Command", &ps])
        .output()
        .ok()?;
    let line = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if line.is_empty() {
        None
    } else {
        Some(std::path::PathBuf::from(line))
    }
}

impl ProjectBrowserState {
    pub fn refresh_existing(&mut self) {
        self.existing_projects = ProjectManifest::list_existing_projects();
    }
}

pub enum ProjectLaunchAction {
    Create {
        project_name: String,
        template: ProjectTemplate,
        retro_ps1: bool,
    },
    OpenProject(ProjectManifest),
    ExitEngine,
}

pub fn draw_project_browser(
    ui_ctx: &egui::Context,
    state: &mut ProjectBrowserState,
) -> Option<ProjectLaunchAction> {
    let (t, frame) = crate::ue5_panels::animate_window_open(ui_ctx, "project_browser", state.open);
    if !state.open {
        return None;
    }

    let scr = ui_ctx.screen_rect();
    egui::Area::new(egui::Id::new("ue5_project_browser_backdrop"))
        .fixed_pos(scr.min)
        .order(egui::Order::Middle)
        .show(ui_ctx, |ui| {
            let (r, _) = ui.allocate_exact_size(scr.size(), Sense::click());
            let bg_alpha = (t * 220.0).clamp(0.0, 220.0) as u8;
            ui.painter().rect_filled(r, 0.0, Color32::from_rgba_unmultiplied(8, 10, 14, bg_alpha));
        });

    let mut action: Option<ProjectLaunchAction> = None;
    let max_w = (scr.width() - 64.0).clamp(640.0, 860.0);
    let max_h = (scr.height() - 64.0).clamp(480.0, 590.0);
    let slide_y = (1.0 - t) * 18.0;

    egui::Window::new("Project Browser — Crea o Apri Progetto")
        .id(egui::Id::new("ue5_project_browser_window"))
        .frame(frame)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, slide_y])
        .fixed_size([max_w, max_h])
        .order(egui::Order::Foreground)
        .show(ui_ctx, |ui| {
            ui.multiply_opacity(t);
            ui.horizontal(|ui| {
                ui.colored_label(
                    theme::UE5_ACCENT,
                    egui::RichText::new("◆ ENGINE PROJECT BROWSER").strong().size(15.5),
                );
                ui.separator();
                ui.selectable_value(&mut state.tab, BrowserTab::NewProject, "Nuovo Progetto");
                let recent_lbl = format!("Progetti Salvati ({})", state.existing_projects.len());
                if ui.selectable_value(&mut state.tab, BrowserTab::RecentProjects, recent_lbl).clicked() {
                    state.refresh_existing();
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new(" ✕ Chiudi Engine ").color(Color32::WHITE).strong(),
                            )
                            .fill(Color32::from_rgb(162, 46, 46)),
                        )
                        .on_hover_text("Chiudi RedDragonEngine")
                        .clicked()
                    {
                        action = Some(ProjectLaunchAction::ExitEngine);
                    }
                    if ui
                        .add(egui::Button::new(egui::RichText::new(" Sfoglia... ").color(Color32::WHITE)).fill(theme::UE5_ACCENT))
                        .on_hover_text("Sfoglia sul disco e apri qualsiasi file .eproj.json")
                        .clicked()
                    {
                        if let Some(path) = browse_project_file_dialog() {
                            if let Ok(manifest) = ProjectManifest::load_from_manifest_file(&path) {
                                action = Some(ProjectLaunchAction::OpenProject(manifest));
                            }
                        }
                    }
                    ui.small("projects/<Nome>");
                });
            });
            ui.separator();

            match state.tab {
                BrowserTab::NewProject => {
                    ui.small("SELEZIONA UN TEMPLATE DI PARTENZA");
                    ui.add_space(8.0);

                    let card_w = ((max_w - 48.0) * 0.5).max(280.0);
                    egui::ScrollArea::vertical()
                        .id_salt("ue5_templates_scroll")
                        .max_height((max_h - 170.0).max(240.0))
                        .show(ui, |ui| {
                            egui::Grid::new("ue5_project_templates_grid")
                                .num_columns(2)
                                .spacing([12.0, 12.0])
                                .show(ui, |ui| {
                                    for (idx, tpl) in ProjectTemplate::ALL.iter().copied().enumerate() {
                                        let sel = state.selected_template == tpl;
                                        let (clicked, dbl) = draw_template_card(ui, tpl, sel, card_w);
                                        if clicked {
                                            state.selected_template = tpl;
                                        }
                                        if dbl {
                                            action = Some(ProjectLaunchAction::Create {
                                                project_name: state.project_name.trim().to_string(),
                                                template: tpl,
                                                retro_ps1: state.retro_ps1_quality,
                                            });
                                        }
                                        if idx % 2 == 1 {
                                            ui.end_row();
                                        }
                                    }
                                });
                        });

                    ui.add_space(12.0);
                    ui.separator();
                    ui.small("IMPOSTAZIONI PROGETTO (salvato in projects/<Nome>/)");
                    ui.add_space(4.0);

                    ui.horizontal(|ui| {
                        ui.label("Nome Progetto:");
                        ui.add_sized([220.0, 24.0], egui::TextEdit::singleline(&mut state.project_name));
                        ui.separator();
                        ui.label("Qualità:");
                        ui.selectable_value(&mut state.retro_ps1_quality, false, "Modern PS5");
                        ui.selectable_value(&mut state.retro_ps1_quality, true, "Retro PS1");
                    });

                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let create_btn = egui::Button::new(
                                egui::RichText::new("  Crea Progetto  ").color(Color32::WHITE).strong(),
                            )
                            .fill(theme::UE5_ACCENT);
                            if ui.add_sized([150.0, 30.0], create_btn).clicked() {
                                let name = if state.project_name.trim().is_empty() {
                                    "MyGameProject".to_string()
                                } else {
                                    state.project_name.trim().to_string()
                                };
                                action = Some(ProjectLaunchAction::Create {
                                    project_name: name,
                                    template: state.selected_template,
                                    retro_ps1: state.retro_ps1_quality,
                                });
                            }
                        });
                    });
                }
                BrowserTab::RecentProjects => {
                    ui.horizontal(|ui| {
                        ui.small("PROGETTI SALVATI SU DISCO (projects/)");
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("Aggiorna").clicked() {
                                state.refresh_existing();
                            }
                        });
                    });
                    ui.add_space(6.0);

                    if state.existing_projects.is_empty() {
                        ui.label("Nessun progetto salvato ancora in projects/. Crea il primo dalla scheda 'Nuovo Progetto'!");
                    } else {
                        egui::ScrollArea::vertical().max_height(max_h - 120.0).show(ui, |ui| {
                            for proj in &state.existing_projects {
                                egui::Frame::none()
                                    .fill(theme::UE5_HEADER)
                                    .stroke(Stroke::new(1.0_f32, theme::UE5_BORDER))
                                    .rounding(Rounding::same(6.0))
                                    .inner_margin(egui::Margin::symmetric(10.0, 8.0))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.vertical(|ui| {
                                                ui.strong(&proj.name);
                                                ui.small(format!(
                                                    "Template: {}  |  Salvato: {}  |  projects/{}",
                                                    proj.template,
                                                    proj.last_saved_at.format("%Y-%m-%d %H:%M"),
                                                    proj.name
                                                ));
                                            });
                                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                if ui.add(egui::Button::new("  Apri  ").fill(theme::UE5_PLAY_GREEN)).clicked() {
                                                    action = Some(ProjectLaunchAction::OpenProject(proj.clone()));
                                                }
                                            });
                                        });
                                    });
                                ui.add_space(5.0);
                            }
                        });
                    }
                }
            }
        });

    if action.is_some() {
        state.open = false;
    }
    action
}

fn draw_template_card(
    ui: &mut egui::Ui,
    tpl: ProjectTemplate,
    selected: bool,
    width: f32,
) -> (bool, bool) {
    let desired = Vec2::new(width, 108.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());
    let bg = if selected {
        Color32::from_rgb(28, 62, 102)
    } else if resp.hovered() {
        Color32::from_rgb(44, 48, 56)
    } else {
        theme::UE5_HEADER
    };
    let border = if selected { theme::UE5_ACCENT } else { theme::UE5_BORDER };

    let p = ui.painter_at(rect);
    p.rect_filled(rect, Rounding::same(6.0), bg);
    p.rect_stroke(rect, Rounding::same(6.0), Stroke::new(if selected { 1.8_f32 } else { 1.0_f32 }, border));

    let badge = Rect::from_min_size(rect.min + Vec2::new(12.0, 14.0), Vec2::new(44.0, 44.0));
    p.rect_filled(badge, Rounding::same(6.0), tpl.color().linear_multiply(0.32));
    p.rect_stroke(badge, Rounding::same(6.0), Stroke::new(1.5_f32, tpl.color()));
    p.text(
        badge.center(),
        egui::Align2::CENTER_CENTER,
        tpl.icon(),
        egui::FontId::proportional(16.0),
        Color32::WHITE,
    );

    let tx = badge.right() + 12.0;
    let text_max_w = (rect.right() - tx - 14.0).max(120.0);

    // Pixel-accurate wrapped title & description inside card bounds (zero overflow or clipping!)
    let title_galley = p.layout(
        tpl.title().to_string(),
        egui::FontId::proportional(13.5),
        Color32::WHITE,
        text_max_w,
    );
    let title_pos = Pos2::new(tx, rect.top() + 12.0);
    let title_h = title_galley.size().y;
    p.galley(title_pos, title_galley, Color32::WHITE);

    let desc_galley = p.layout(
        tpl.description().to_string(),
        egui::FontId::proportional(11.0),
        Color32::from_rgb(188, 196, 208),
        text_max_w,
    );
    let desc_pos = Pos2::new(tx, title_pos.y + title_h + 6.0);
    p.galley(desc_pos, desc_galley, Color32::from_rgb(188, 196, 208));

    (resp.clicked(), resp.double_clicked())
}
