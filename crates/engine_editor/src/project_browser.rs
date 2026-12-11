//! Unreal Engine 5-Style Startup Project Browser (`project_browser.rs`).
//! Features:
//! - Authentic UE5 3-Zone Layout: Category Sidebar, Visual Gameplay Template Grid, Live HD Preview & Project Defaults
//! - Custom procedural 16:9 Gameplay Preview Thumbnails for every Template (Starter Base, First-Person FPS,
//!   Third-Person Character, Survival Horror RE Fixed-Camera, Blank Empty World)
//! - Enhanced Saved Projects Manager with live search, template preview thumbnails, Open in Explorer, and safe Delete.

use crate::theme;
use egui::{Align2, Color32, FontId, Pos2, Rect, Rounding, Sense, Shape, Stroke, Vec2};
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
        ProjectTemplate::FirstPerson,
        ProjectTemplate::ThirdPerson,
        ProjectTemplate::SurvivalHorror,
        ProjectTemplate::Blank,
    ];

    pub fn from_id_str(s: &str) -> Self {
        match s {
            "Blank" => Self::Blank,
            "ThirdPerson" => Self::ThirdPerson,
            "FirstPerson" => Self::FirstPerson,
            "SurvivalHorror" => Self::SurvivalHorror,
            _ => Self::StarterBase,
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Blank => "Blank (100% Vuoto)",
            Self::StarterBase => "Starter Content",
            Self::ThirdPerson => "Third Person",
            Self::FirstPerson => "First Person",
            Self::SurvivalHorror => "Survival Horror",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            Self::Blank => "Mondo Vuoto",
            Self::StarterBase => "Template Base 3D",
            Self::ThirdPerson => "Action / Adventure",
            Self::FirstPerson => "FPS / Explorer",
            Self::SurvivalHorror => "RE Fixed Camera",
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

    pub fn color(self) -> Color32 {
        match self {
            Self::Blank => Color32::from_rgb(130, 140, 158),
            Self::StarterBase => theme::UE5_ACCENT,
            Self::ThirdPerson => theme::UE5_PLAY_GREEN,
            Self::FirstPerson => Color32::from_rgb(56, 186, 224),
            Self::SurvivalHorror => Color32::from_rgb(212, 64, 72),
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Blank => "Progetto completamente pulito: zero attori demo, zero blueprint di esempio e cartella Content pronta per costruire il tuo gioco da zero.",
            Self::StarterBase => "Template base 3D completo con terreno scolpito, fisica Rapier3D, Blueprint di esempio, Niagara VFX, personaggio Remy e materiali PBR pronti.",
            Self::ThirdPerson => "Progetto in terza persona stile UE5 con BP_ThirdPersonCharacter, telecamera orbitale, animazioni locomotion, rampe e ostacoli fisici.",
            Self::FirstPerson => "Progetto in prima persona con mouse-look nativo, poligono con bersagli illuminati, scale blockout, HUD mirino e BP_FirstPersonCharacter.",
            Self::SurvivalHorror => "Atmosfera survival horror in stile Resident Evil con telecamere fisse, fondali pre-renderizzati, illuminazione chiaroscuro, torcia e inventario.",
        }
    }

    pub fn included_features(self) -> &'static [&'static str] {
        match self {
            Self::Blank => &["Vulkan 1.3 PBR", "Global GameInstance", "Content Vuoto"],
            Self::StarterBase => &[
                "Terrain & Physics",
                "Niagara VFX",
                "Materiali PBR",
                "Remy Character",
                "WBP_MainHUD",
            ],
            Self::ThirdPerson => &[
                "BP_ThirdPersonCharacter",
                "SpringArm Camera",
                "AnimBP Locomotion",
                "Arena Ostacoli",
            ],
            Self::FirstPerson => &[
                "BP_FirstPersonCharacter",
                "True FPS Mouse-Look",
                "Target Range",
                "WBP_MainHUD",
            ],
            Self::SurvivalHorror => &[
                "PreRenderedBG Plugin",
                "Fixed Camera Zones",
                "Horror Lighting",
                "Inventory & Pistol",
            ],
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
    pub existing_projects: Vec<ProjectManifest>,
    search_query: String,
    confirm_delete_project: Option<String>,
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
            existing_projects: existing,
            search_query: String::new(),
            confirm_delete_project: None,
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
        .args([
            "-NoProfile",
            "-STA",
            "-WindowStyle",
            "Hidden",
            "-Command",
            &ps,
        ])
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
            let bg_alpha = (t * 226.0).clamp(0.0, 226.0) as u8;
            ui.painter()
                .rect_filled(r, 0.0, Color32::from_rgba_unmultiplied(7, 9, 13, bg_alpha));
        });

    let mut action: Option<ProjectLaunchAction> = None;
    let max_w = (scr.width() - 48.0).clamp(780.0, 1080.0);
    let max_h = (scr.height() - 48.0).clamp(540.0, 680.0);
    let slide_y = (1.0 - t) * 18.0;

    egui::Window::new("RedDragonEngine — Project Browser")
        .id(egui::Id::new("ue5_project_browser_window"))
        .frame(frame)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, slide_y])
        .fixed_size([max_w, max_h])
        .order(egui::Order::Foreground)
        .show(ui_ctx, |ui| {
            ui.multiply_opacity(t);

            // ─── TOP UE5 HEADER BAR ───
            ui.horizontal(|ui| {
                ui.colored_label(
                    theme::UE5_ACCENT,
                    egui::RichText::new("◆ REDDRAGON ENGINE 5").strong().size(15.5),
                );
                ui.label(
                    egui::RichText::new("PROJECT BROWSER")
                        .size(11.5)
                        .color(Color32::from_rgb(160, 168, 182)),
                );
                ui.separator();
                ui.add_sized(
                    [190.0, 22.0],
                    egui::TextEdit::singleline(&mut state.search_query).hint_text("🔍 Cerca template o progetti..."),
                );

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
                        .add(
                            egui::Button::new(egui::RichText::new(" 📂 Sfoglia... ").color(Color32::WHITE))
                                .fill(Color32::from_rgb(46, 52, 64)),
                        )
                        .on_hover_text("Sfoglia sul disco e apri qualsiasi file .eproj.json")
                        .clicked()
                    {
                        if let Some(path) = browse_project_file_dialog() {
                            if let Ok(manifest) = ProjectManifest::load_from_manifest_file(&path) {
                                action = Some(ProjectLaunchAction::OpenProject(manifest));
                            }
                        }
                    }
                });
            });
            ui.separator();

            // ─── MAIN BODY: LEFT SIDEBAR + WORKSPACE ───
            let body_h = (max_h - 68.0).max(380.0);
            let sidebar_w = 162.0;

            ui.horizontal_top(|ui| {
                // LEFT UE5 CATEGORY SIDEBAR (explicit vertical layout inside horizontal_top!)
                egui::Frame::none()
                    .fill(Color32::from_rgb(18, 20, 26))
                    .rounding(Rounding::same(6.0))
                    .inner_margin(egui::Margin::same(8.0))
                    .show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.set_min_size(Vec2::new(sidebar_w, body_h - 16.0));
                            ui.set_max_size(Vec2::new(sidebar_w, body_h - 16.0));

                            ui.label(
                                egui::RichText::new("CATEGORIE")
                                    .size(10.0)
                                    .strong()
                                    .color(Color32::from_rgb(132, 140, 156)),
                            );
                            ui.add_space(6.0);

                            let recent_lbl = format!("📁 Recenti ({})", state.existing_projects.len());
                            if draw_sidebar_tab(ui, &recent_lbl, state.tab == BrowserTab::RecentProjects) {
                                state.tab = BrowserTab::RecentProjects;
                                state.refresh_existing();
                            }
                            ui.add_space(4.0);
                            if draw_sidebar_tab(ui, "🎮 Giochi (Templates)", state.tab == BrowserTab::NewProject) {
                                state.tab = BrowserTab::NewProject;
                            }

                            ui.add_space(14.0);
                            ui.separator();
                            ui.add_space(6.0);
                            ui.label(
                                egui::RichText::new("ENGINE INFO")
                                    .size(10.0)
                                    .strong()
                                    .color(Color32::from_rgb(132, 140, 156)),
                            );
                            ui.add_space(4.0);
                            ui.small("• Vulkan 1.3 Native");
                            ui.small("• Pure Rust PBR/GI");
                            ui.small("• Blueprints & VFX");
                            ui.small("• Global GameInstance");
                            ui.add_space(8.0);
                            ui.colored_label(Color32::from_gray(125), "Path: projects/<Nome>/");
                        });
                    });

                ui.add_space(8.0);

                let content_w = (max_w - sidebar_w - 48.0).max(520.0);
                let q = state.search_query.trim().to_lowercase();

                match state.tab {
                    BrowserTab::NewProject => {
                        let right_w = 312.0;
                        let grid_w = (content_w - right_w - 14.0).max(280.0);

                        // CENTER: GAMEPLAY TEMPLATE CARDS GRID
                        ui.vertical(|ui| {
                            ui.set_min_width(grid_w);
                            ui.set_max_width(grid_w);
                            ui.label(
                                egui::RichText::new("SELEZIONA UN TEMPLATE DI GAMEPLAY")
                                    .size(10.5)
                                    .strong()
                                    .color(Color32::from_rgb(168, 176, 192)),
                            );
                            ui.add_space(6.0);

                            let card_w = ((grid_w - 14.0) * 0.5).max(165.0);
                            egui::ScrollArea::vertical()
                                .id_salt("ue5_templates_scroll")
                                .max_height(body_h - 26.0)
                                .show(ui, |ui| {
                                    let filtered: Vec<ProjectTemplate> = ProjectTemplate::ALL
                                        .iter()
                                        .copied()
                                        .filter(|tpl| {
                                            q.is_empty()
                                                || tpl.title().to_lowercase().contains(&q)
                                                || tpl.subtitle().to_lowercase().contains(&q)
                                                || tpl.description().to_lowercase().contains(&q)
                                        })
                                        .collect();

                                    if filtered.is_empty() {
                                        ui.colored_label(
                                            Color32::from_gray(145),
                                            "Nessun template corrisponde alla ricerca.",
                                        );
                                    } else {
                                        egui::Grid::new("ue5_project_templates_grid")
                                            .num_columns(2)
                                            .spacing([10.0, 10.0])
                                            .show(ui, |ui| {
                                                for (idx, tpl) in filtered.iter().copied().enumerate() {
                                                    let sel = state.selected_template == tpl;
                                                    let (clicked, dbl) = draw_template_card(ui, tpl, sel, card_w);
                                                    if clicked {
                                                        state.selected_template = tpl;
                                                    }
                                                    if dbl {
                                                        let name = clean_project_name(&state.project_name);
                                                        action = Some(ProjectLaunchAction::Create {
                                                            project_name: name,
                                                            template: tpl,
                                                        });
                                                    }
                                                    if idx % 2 == 1 {
                                                        ui.end_row();
                                                    }
                                                }
                                            });
                                    }
                                });
                        });

                        ui.add_space(6.0);

                        // RIGHT: UE5 TEMPLATE HD PREVIEW & PROJECT DEFAULTS PANEL (explicit vertical layout!)
                        egui::Frame::none()
                            .fill(Color32::from_rgb(20, 23, 30))
                            .stroke(Stroke::new(1.0_f32, theme::UE5_BORDER))
                            .rounding(Rounding::same(6.0))
                            .inner_margin(egui::Margin::same(10.0))
                            .show(ui, |ui| {
                                let inner_w = right_w - 22.0;
                                let inner_h = (body_h - 22.0).max(360.0);
                                ui.vertical(|ui| {
                                    ui.set_min_size(Vec2::new(inner_w, inner_h));
                                    ui.set_max_size(Vec2::new(inner_w, inner_h));

                                    // Scrollable upper content (Preview + Info + Defaults) with guaranteed room above pinned button!
                                    let top_h = (inner_h - 44.0).max(260.0);
                                    let preview_name = clean_project_name(&state.project_name);
                                    egui::ScrollArea::vertical()
                                        .id_salt("ue5_pb_right_preview_scroll")
                                        .max_height(top_h)
                                        .show(ui, |ui| {
                                            ui.set_width(inner_w);
                                            let tpl = state.selected_template;

                                            // Large HD Gameplay Preview
                                            let (prev_rect, _) = ui.allocate_exact_size(
                                                Vec2::new(inner_w, 122.0),
                                                Sense::hover(),
                                            );
                                            paint_template_gameplay_thumbnail(&ui.painter_at(prev_rect), prev_rect, tpl, true);

                                            ui.add_space(8.0);
                                            ui.horizontal(|ui| {
                                                ui.label(egui::RichText::new(tpl.title()).strong().size(14.5).color(Color32::WHITE));
                                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                    egui::Frame::none()
                                                        .fill(tpl.color().linear_multiply(0.28))
                                                        .stroke(Stroke::new(1.0_f32, tpl.color()))
                                                        .rounding(Rounding::same(4.0))
                                                        .inner_margin(egui::Margin::symmetric(5.0, 1.0))
                                                        .show(ui, |ui| {
                                                            ui.add(
                                                                egui::Label::new(
                                                                    egui::RichText::new(tpl.subtitle())
                                                                        .size(9.5)
                                                                        .color(Color32::WHITE),
                                                                )
                                                                .extend(),
                                                            );
                                                        });
                                                });
                                            });

                                            ui.add_space(4.0);
                                            ui.label(
                                                egui::RichText::new(tpl.description())
                                                    .size(11.0)
                                                    .color(Color32::from_rgb(186, 194, 208)),
                                            );

                                            ui.add_space(8.0);
                                            ui.label(
                                                egui::RichText::new("CONTENUTO INCLUSO")
                                                    .size(9.5)
                                                    .strong()
                                                    .color(Color32::from_rgb(132, 144, 164)),
                                            );
                                            ui.add_space(4.0);
                                            ui.horizontal_wrapped(|ui| {
                                                ui.spacing_mut().item_spacing = Vec2::new(5.0, 5.0);
                                                for feat in tpl.included_features() {
                                                    egui::Frame::none()
                                                        .fill(Color32::from_rgb(30, 35, 46))
                                                        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(54, 62, 78)))
                                                        .rounding(Rounding::same(4.0))
                                                        .inner_margin(egui::Margin::symmetric(6.0, 2.0))
                                                        .show(ui, |ui| {
                                                            ui.add(
                                                                egui::Label::new(
                                                                    egui::RichText::new(*feat)
                                                                        .size(9.5)
                                                                        .color(Color32::from_rgb(206, 218, 236)),
                                                                )
                                                                .extend(),
                                                            );
                                                        });
                                                }
                                            });

                                            ui.add_space(10.0);
                                            ui.separator();
                                            ui.add_space(6.0);
                                            ui.label(
                                                egui::RichText::new("PROJECT DEFAULTS")
                                                    .size(9.5)
                                                    .strong()
                                                    .color(Color32::from_rgb(132, 144, 164)),
                                            );
                                            ui.add_space(4.0);

                                            ui.small("Nome Progetto:");
                                            ui.add_sized(
                                                [inner_w, 24.0],
                                                egui::TextEdit::singleline(&mut state.project_name)
                                                    .hint_text("MyGameProject"),
                                            );
                                            ui.label(
                                                egui::RichText::new(format!("Percorso: projects/{}/", preview_name))
                                                    .size(9.5)
                                                    .color(Color32::from_rgb(135, 145, 160)),
                                            );

                                            ui.add_space(6.0);
                                        });

                                    ui.add_space(6.0);
                                    let create_btn = egui::Button::new(
                                        egui::RichText::new("  🚀 Crea Progetto  ")
                                            .color(Color32::WHITE)
                                            .strong()
                                            .size(13.0),
                                    )
                                    .fill(theme::UE5_ACCENT);
                                    if ui.add_sized([inner_w, 34.0], create_btn).clicked() {
                                        action = Some(ProjectLaunchAction::Create {
                                            project_name: preview_name,
                                            template: state.selected_template,
                                        });
                                    }
                                });
                            });
                    }
                    BrowserTab::RecentProjects => {
                        ui.vertical(|ui| {
                            ui.set_min_width(content_w);
                            ui.set_max_width(content_w);

                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new("PROGETTI SALVATI SU DISCO (projects/)")
                                        .size(10.5)
                                        .strong()
                                        .color(Color32::from_rgb(168, 176, 192)),
                                );
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui.small_button("🔄 Aggiorna").clicked() {
                                        state.refresh_existing();
                                    }
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                egui::RichText::new("+ Nuovo Progetto").color(Color32::WHITE).size(11.0),
                                            )
                                            .fill(theme::UE5_ACCENT),
                                        )
                                        .clicked()
                                    {
                                        state.tab = BrowserTab::NewProject;
                                    }
                                });
                            });
                            ui.add_space(6.0);

                            let filtered_projs: Vec<ProjectManifest> = state
                                .existing_projects
                                .iter()
                                .filter(|p| {
                                    q.is_empty()
                                        || p.name.to_lowercase().contains(&q)
                                        || p.template.to_lowercase().contains(&q)
                                })
                                .cloned()
                                .collect();

                            let mut delete_confirmed: Option<ProjectManifest> = None;

                            if filtered_projs.is_empty() {
                                egui::Frame::none()
                                    .fill(Color32::from_rgb(22, 25, 32))
                                    .stroke(Stroke::new(1.0_f32, theme::UE5_BORDER))
                                    .rounding(Rounding::same(6.0))
                                    .inner_margin(egui::Margin::same(24.0))
                                    .show(ui, |ui| {
                                        ui.vertical_centered(|ui| {
                                            ui.label(
                                                egui::RichText::new("Nessun progetto trovato in projects/")
                                                    .strong()
                                                    .size(13.0),
                                            );
                                            ui.add_space(6.0);
                                            ui.small("Crea il tuo primo progetto dalla categoria 'Giochi (Templates)' oppure clicca 'Sfoglia...'.");
                                        });
                                    });
                            } else {
                                egui::ScrollArea::vertical()
                                    .id_salt("ue5_recent_projs_scroll")
                                    .max_height(body_h - 32.0)
                                    .show(ui, |ui| {
                                        for proj in &filtered_projs {
                                            let tpl = ProjectTemplate::from_id_str(&proj.template);
                                            egui::Frame::none()
                                                .fill(Color32::from_rgb(26, 29, 37))
                                                .stroke(Stroke::new(1.0_f32, theme::UE5_BORDER))
                                                .rounding(Rounding::same(6.0))
                                                .inner_margin(egui::Margin::same(8.0))
                                                .show(ui, |ui| {
                                                    ui.horizontal(|ui| {
                                                        // Mini gameplay thumbnail for the project's template!
                                                        let (thumb_rect, thumb_resp) = ui.allocate_exact_size(
                                                            Vec2::new(112.0, 64.0),
                                                            Sense::click(),
                                                        );
                                                        paint_template_gameplay_thumbnail(
                                                            &ui.painter_at(thumb_rect),
                                                            thumb_rect,
                                                            tpl,
                                                            false,
                                                        );
                                                        if thumb_resp.double_clicked() {
                                                            action = Some(ProjectLaunchAction::OpenProject(proj.clone()));
                                                        }

                                                        ui.add_space(8.0);
                                                        ui.vertical(|ui| {
                                                            ui.horizontal(|ui| {
                                                                ui.label(
                                                                    egui::RichText::new(&proj.name)
                                                                        .strong()
                                                                        .size(14.0)
                                                                        .color(Color32::WHITE),
                                                                );
                                                                egui::Frame::none()
                                                                    .fill(tpl.color().linear_multiply(0.26))
                                                                    .stroke(Stroke::new(1.0_f32, tpl.color()))
                                                                    .rounding(Rounding::same(3.0))
                                                                    .inner_margin(egui::Margin::symmetric(5.0, 1.0))
                                                                    .show(ui, |ui| {
                                                                        ui.label(
                                                                            egui::RichText::new(&proj.template)
                                                                                .size(9.5)
                                                                                .color(Color32::WHITE),
                                                                        );
                                                                    });
                                                            });
                                                            ui.add_space(2.0);
                                                            ui.label(
                                                                egui::RichText::new(format!(
                                                                    "Mappa attiva: {}  ·  Ultimo salvataggio: {}",
                                                                    proj.level_name,
                                                                    proj.last_saved_at.format("%d/%m/%Y %H:%M")
                                                                ))
                                                                .size(10.5)
                                                                .color(Color32::from_rgb(176, 184, 198)),
                                                            );
                                                            ui.label(
                                                                egui::RichText::new(format!("projects/{}/", proj.name))
                                                                    .size(9.5)
                                                                    .color(Color32::from_rgb(122, 130, 146)),
                                                            );
                                                        });

                                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                            if ui
                                                                .add(
                                                                    egui::Button::new(
                                                                        egui::RichText::new("  ▶ Apri  ")
                                                                            .color(Color32::WHITE)
                                                                            .strong(),
                                                                    )
                                                                    .fill(theme::UE5_PLAY_GREEN),
                                                                )
                                                                .clicked()
                                                            {
                                                                action = Some(ProjectLaunchAction::OpenProject(proj.clone()));
                                                            }
                                                            if ui
                                                                .small_button("📂")
                                                                .on_hover_text("Apri cartella progetto in Esplora Risorse")
                                                                .clicked()
                                                            {
                                                                let dir = proj.project_dir();
                                                                let _ = std::process::Command::new("explorer.exe")
                                                                    .arg(dir)
                                                                    .spawn();
                                                            }
                                                            let is_confirming = state.confirm_delete_project.as_deref()
                                                                == Some(proj.name.as_str());
                                                            if is_confirming {
                                                                if ui
                                                                    .add(
                                                                        egui::Button::new(
                                                                            egui::RichText::new("Conferma 🗑")
                                                                                .color(Color32::WHITE)
                                                                                .size(10.0),
                                                                        )
                                                                        .fill(Color32::from_rgb(190, 48, 48)),
                                                                    )
                                                                    .clicked()
                                                                {
                                                                    delete_confirmed = Some(proj.clone());
                                                                    state.confirm_delete_project = None;
                                                                }
                                                            } else if ui
                                                                .small_button("🗑")
                                                                .on_hover_text("Elimina progetto dal disco")
                                                                .clicked()
                                                            {
                                                                state.confirm_delete_project = Some(proj.name.clone());
                                                            }
                                                        });
                                                    });
                                                });
                                            ui.add_space(6.0);
                                        }
                                    });
                            }

                            if let Some(del_proj) = delete_confirmed {
                                let _ = std::fs::remove_dir_all(del_proj.project_dir());
                                state.refresh_existing();
                            }
                        });
                    }
                }
            });
        });

    if action.is_some() {
        state.open = false;
    }
    action
}

fn clean_project_name(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        "MyGameProject".to_string()
    } else {
        trimmed.to_string()
    }
}

fn draw_sidebar_tab(ui: &mut egui::Ui, label: &str, active: bool) -> bool {
    let desired = Vec2::new(ui.available_width(), 30.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());
    let bg = if active {
        Color32::from_rgb(30, 74, 128)
    } else if resp.hovered() {
        Color32::from_rgb(34, 38, 48)
    } else {
        Color32::TRANSPARENT
    };
    let p = ui.painter_at(rect);
    p.rect_filled(rect, Rounding::same(4.0), bg);
    if active {
        let bar = Rect::from_min_size(rect.min, Vec2::new(3.0, rect.height()));
        p.rect_filled(bar, Rounding::same(2.0), theme::UE5_ACCENT);
    }
    p.text(
        Pos2::new(rect.left() + 10.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(12.0),
        if active {
            Color32::WHITE
        } else {
            Color32::from_rgb(198, 206, 220)
        },
    );
    resp.clicked()
}

fn draw_template_card(
    ui: &mut egui::Ui,
    tpl: ProjectTemplate,
    selected: bool,
    width: f32,
) -> (bool, bool) {
    let thumb_h = (width * 0.50).clamp(84.0, 114.0);
    let total_h = thumb_h + 44.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, total_h), Sense::click());

    let bg = if selected {
        Color32::from_rgb(26, 56, 94)
    } else if resp.hovered() {
        Color32::from_rgb(38, 43, 54)
    } else {
        Color32::from_rgb(26, 29, 36)
    };
    let border = if selected {
        theme::UE5_ACCENT
    } else if resp.hovered() {
        Color32::from_rgb(82, 92, 112)
    } else {
        theme::UE5_BORDER
    };

    let p = ui.painter_at(rect);
    p.rect_filled(rect, Rounding::same(6.0), bg);

    // 16:9 Gameplay Preview Thumbnail at top of card
    let thumb_rect = Rect::from_min_size(
        rect.min + Vec2::new(4.0, 4.0),
        Vec2::new(width - 8.0, thumb_h - 4.0),
    );
    paint_template_gameplay_thumbnail(&p, thumb_rect, tpl, false);

    // Title & subtitle footer
    let foot_y = thumb_rect.bottom() + 6.0;
    p.text(
        Pos2::new(rect.left() + 10.0, foot_y),
        Align2::LEFT_TOP,
        tpl.title(),
        FontId::proportional(12.5),
        Color32::WHITE,
    );
    p.text(
        Pos2::new(rect.left() + 10.0, foot_y + 17.0),
        Align2::LEFT_TOP,
        tpl.subtitle(),
        FontId::proportional(10.0),
        tpl.color().linear_multiply(1.15),
    );

    // Selection checkmark badge in top-right corner
    if selected {
        let dot = Pos2::new(rect.right() - 14.0, rect.top() + 14.0);
        p.circle_filled(dot, 8.0, theme::UE5_ACCENT);
        p.text(
            dot,
            Align2::CENTER_CENTER,
            "✓",
            FontId::proportional(10.5),
            Color32::WHITE,
        );
    }

    p.rect_stroke(
        rect,
        Rounding::same(6.0),
        Stroke::new(if selected { 2.0_f32 } else { 1.0_f32 }, border),
    );

    (resp.clicked(), resp.double_clicked())
}

/// Paints a crisp, UE5-inspired procedural gameplay preview scene for each ProjectTemplate.
fn paint_template_gameplay_thumbnail(
    p: &egui::Painter,
    rect: Rect,
    tpl: ProjectTemplate,
    hd: bool,
) {
    let r = Rounding::same(4.0);
    let w = rect.width();
    let h = rect.height();
    let pt = |nx: f32, ny: f32| Pos2::new(rect.left() + nx * w, rect.top() + ny * h);

    match tpl {
        // ─── 1. STARTER CONTENT (3D SANDBOX BASE TEMPLATE) ───
        ProjectTemplate::StarterBase => {
            // Sky gradient (blue horizon) + floor
            p.rect_filled(rect, r, Color32::from_rgb(22, 34, 52));
            let horizon_y = rect.top() + h * 0.54;
            p.rect_filled(
                Rect::from_min_max(Pos2::new(rect.left(), horizon_y), rect.max),
                Rounding {
                    nw: 0.0,
                    ne: 0.0,
                    sw: 4.0,
                    se: 4.0,
                },
                Color32::from_rgb(30, 36, 46),
            );
            // Golden Sun glow
            p.circle_filled(
                pt(0.80, 0.24),
                h * 0.14,
                Color32::from_rgba_unmultiplied(255, 200, 90, 45),
            );
            p.circle_filled(pt(0.80, 0.24), h * 0.075, Color32::from_rgb(255, 218, 128));

            // Perspective 3D grid lines on floor
            let grid_col = Color32::from_rgba_unmultiplied(92, 138, 198, 70);
            for i in 1..=4 {
                let fy = 0.54 + (i as f32 / 4.0).powf(1.5) * 0.44;
                p.line_segment([pt(0.02, fy), pt(0.98, fy)], Stroke::new(1.0_f32, grid_col));
            }
            for i in -3..=3 {
                let bx = 0.5 + i as f32 * 0.22;
                let tx = 0.5 + i as f32 * 0.07;
                p.line_segment(
                    [pt(tx, 0.54), pt(bx.clamp(0.0, 1.0), 0.98)],
                    Stroke::new(1.0_f32, grid_col),
                );
            }

            // Isometric 3D PBR Cube (center-left)
            let top_poly = vec![
                pt(0.30, 0.44),
                pt(0.42, 0.37),
                pt(0.54, 0.44),
                pt(0.42, 0.51),
            ];
            let left_poly = vec![
                pt(0.30, 0.44),
                pt(0.42, 0.51),
                pt(0.42, 0.74),
                pt(0.30, 0.66),
            ];
            let right_poly = vec![
                pt(0.54, 0.44),
                pt(0.42, 0.51),
                pt(0.42, 0.74),
                pt(0.54, 0.66),
            ];
            p.add(Shape::convex_polygon(
                top_poly,
                Color32::from_rgb(92, 174, 245),
                Stroke::NONE,
            ));
            p.add(Shape::convex_polygon(
                left_poly,
                Color32::from_rgb(46, 114, 186),
                Stroke::NONE,
            ));
            p.add(Shape::convex_polygon(
                right_poly,
                Color32::from_rgb(30, 78, 136),
                Stroke::NONE,
            ));

            // Metallic PBR Sphere (right)
            p.circle_filled(pt(0.68, 0.62), h * 0.14, Color32::from_rgb(176, 188, 206));
            p.circle_filled(
                pt(0.64, 0.57),
                h * 0.045,
                Color32::from_rgba_unmultiplied(255, 255, 255, 190),
            );

            // Mini 3D RGB Gizmo on the Cube
            let g0 = pt(0.42, 0.44);
            p.line_segment(
                [g0, pt(0.42, 0.22)],
                Stroke::new(2.0_f32, Color32::from_rgb(76, 224, 112)),
            );
            p.line_segment(
                [g0, pt(0.56, 0.44)],
                Stroke::new(2.0_f32, Color32::from_rgb(238, 76, 76)),
            );
            p.line_segment(
                [g0, pt(0.33, 0.52)],
                Stroke::new(2.0_f32, Color32::from_rgb(74, 152, 248)),
            );
        }

        // ─── 2. FIRST-PERSON GAMEPLAY SCREEN (FPS VIEW + CROSSHAIR + WEAPON + TARGETS) ───
        ProjectTemplate::FirstPerson => {
            p.rect_filled(rect, r, Color32::from_rgb(16, 26, 36));
            // Ceiling & Floor perspective corridor
            p.rect_filled(
                Rect::from_min_max(pt(0.0, 0.52), rect.max),
                Rounding {
                    nw: 0.0,
                    ne: 0.0,
                    sw: 4.0,
                    se: 4.0,
                },
                Color32::from_rgb(36, 42, 52),
            );
            // Perspective walls
            let wall_col = Color32::from_rgb(24, 34, 46);
            p.add(Shape::convex_polygon(
                vec![pt(0.0, 0.0), pt(0.22, 0.26), pt(0.22, 0.62), pt(0.0, 0.92)],
                wall_col,
                Stroke::new(1.0_f32, Color32::from_rgb(48, 74, 96)),
            ));
            p.add(Shape::convex_polygon(
                vec![pt(1.0, 0.0), pt(0.78, 0.26), pt(0.78, 0.62), pt(1.0, 0.92)],
                wall_col,
                Stroke::new(1.0_f32, Color32::from_rgb(48, 74, 96)),
            ));

            // 3 Illuminated Shooting Range Target Pillars in the distance
            for &tx in &[0.34_f32, 0.50, 0.66] {
                let pillar = Rect::from_center_size(pt(tx, 0.52), Vec2::new(w * 0.075, h * 0.28));
                p.rect_filled(pillar, Rounding::same(2.0), Color32::from_rgb(66, 78, 92));
                p.circle_filled(pt(tx, 0.48), h * 0.045, Color32::from_rgb(235, 76, 68));
                p.circle_filled(pt(tx, 0.48), h * 0.020, Color32::WHITE);
            }

            // Crisp Cyan FPS Crosshair at center
            let c = pt(0.50, 0.48);
            let ch_col = Color32::from_rgb(86, 232, 255);
            let gap = 4.0;
            let arm = if hd { 9.0 } else { 6.0 };
            p.line_segment(
                [c + Vec2::new(-gap - arm, 0.0), c + Vec2::new(-gap, 0.0)],
                Stroke::new(1.5_f32, ch_col),
            );
            p.line_segment(
                [c + Vec2::new(gap, 0.0), c + Vec2::new(gap + arm, 0.0)],
                Stroke::new(1.5_f32, ch_col),
            );
            p.line_segment(
                [c + Vec2::new(0.0, -gap - arm), c + Vec2::new(0.0, -gap)],
                Stroke::new(1.5_f32, ch_col),
            );
            p.line_segment(
                [c + Vec2::new(0.0, gap), c + Vec2::new(0.0, gap + arm)],
                Stroke::new(1.5_f32, ch_col),
            );
            p.circle_filled(c, 1.5, ch_col);

            // First-Person Viewmodel Weapon Silhouette (bottom-right)
            p.add(Shape::convex_polygon(
                vec![
                    pt(0.64, 0.98),
                    pt(0.76, 0.64),
                    pt(0.84, 0.66),
                    pt(0.95, 0.98),
                ],
                Color32::from_rgb(20, 24, 30),
                Stroke::new(1.2_f32, Color32::from_rgb(76, 178, 212)),
            ));
            p.line_segment(
                [pt(0.78, 0.68), pt(0.88, 0.95)],
                Stroke::new(2.0_f32, Color32::from_rgb(64, 198, 236)),
            );

            // Mini FPS HUD bar (bottom-left)
            let hud_bar = Rect::from_min_size(pt(0.05, 0.84), Vec2::new(w * 0.24, h * 0.08));
            p.rect_filled(
                hud_bar,
                Rounding::same(2.0),
                Color32::from_rgba_unmultiplied(10, 14, 20, 200),
            );
            p.rect_filled(
                Rect::from_min_size(
                    hud_bar.min + Vec2::new(2.0, 2.0),
                    Vec2::new(hud_bar.width() * 0.72, hud_bar.height() - 4.0),
                ),
                Rounding::same(1.5),
                Color32::from_rgb(62, 212, 132),
            );
            if hd {
                p.text(
                    pt(0.06, 0.76),
                    Align2::LEFT_CENTER,
                    "FPS · AMMO 12/36",
                    FontId::proportional(9.5),
                    ch_col,
                );
            }
        }

        // ─── 3. THIRD-PERSON GAMEPLAY SCREEN (CHARACTER + OVER-THE-SHOULDER CAMERA + ARENA) ───
        ProjectTemplate::ThirdPerson => {
            p.rect_filled(rect, r, Color32::from_rgb(20, 34, 32));
            p.rect_filled(
                Rect::from_min_max(pt(0.0, 0.50), rect.max),
                Rounding {
                    nw: 0.0,
                    ne: 0.0,
                    sw: 4.0,
                    se: 4.0,
                },
                Color32::from_rgb(30, 44, 40),
            );
            // Playground platforms & ramp
            p.rect_filled(
                Rect::from_min_max(pt(0.10, 0.42), pt(0.32, 0.56)),
                Rounding::same(2.0),
                Color32::from_rgb(48, 76, 68),
            );
            p.add(Shape::convex_polygon(
                vec![pt(0.68, 0.56), pt(0.88, 0.38), pt(0.94, 0.56)],
                Color32::from_rgb(56, 92, 78),
                Stroke::NONE,
            ));

            // Ground shadow & orbit ring under character
            p.circle_filled(
                pt(0.50, 0.78),
                h * 0.10,
                Color32::from_rgba_unmultiplied(0, 0, 0, 90),
            );
            p.circle_stroke(
                pt(0.50, 0.78),
                h * 0.16,
                Stroke::new(1.2_f32, Color32::from_rgba_unmultiplied(82, 232, 134, 120)),
            );

            // Stylized Third-Person Character silhouette (Remy)
            let char_col = Color32::from_rgb(94, 224, 142);
            p.circle_filled(pt(0.50, 0.40), h * 0.075, char_col); // Head
            p.rect_filled(
                Rect::from_center_size(pt(0.50, 0.58), Vec2::new(w * 0.10, h * 0.22)),
                Rounding::same(3.0),
                Color32::from_rgb(56, 178, 108),
            ); // Torso
            p.line_segment(
                [pt(0.47, 0.68), pt(0.45, 0.80)],
                Stroke::new(3.0_f32, char_col),
            );
            p.line_segment(
                [pt(0.53, 0.68), pt(0.56, 0.80)],
                Stroke::new(3.0_f32, char_col),
            );

            // Over-the-shoulder Camera indicator icon
            p.line_segment(
                [pt(0.50, 0.46), pt(0.28, 0.30)],
                Stroke::new(1.2_f32, Color32::from_rgba_unmultiplied(150, 240, 185, 130)),
            );
            p.rect_filled(
                Rect::from_center_size(pt(0.26, 0.28), Vec2::new(w * 0.06, h * 0.08)),
                Rounding::same(2.0),
                Color32::from_rgb(120, 235, 165),
            );
            if hd {
                p.text(
                    pt(0.05, 0.12),
                    Align2::LEFT_CENTER,
                    "3RD PERSON · SPRING ARM",
                    FontId::proportional(9.5),
                    char_col,
                );
            }
        }

        // ─── 4. SURVIVAL HORROR GAMEPLAY SCREEN (RE FIXED CAMERA + VICTORIAN HALL + SPOTLIGHT) ───
        ProjectTemplate::SurvivalHorror => {
            p.rect_filled(rect, r, Color32::from_rgb(16, 10, 12));
            // Dark burgundy gothic corridor walls
            p.add(Shape::convex_polygon(
                vec![pt(0.0, 0.0), pt(0.32, 0.24), pt(0.32, 0.72), pt(0.0, 1.0)],
                Color32::from_rgb(44, 18, 22),
                Stroke::NONE,
            ));
            p.add(Shape::convex_polygon(
                vec![pt(1.0, 0.0), pt(0.68, 0.24), pt(0.68, 0.72), pt(1.0, 1.0)],
                Color32::from_rgb(38, 14, 18),
                Stroke::NONE,
            ));
            // Blood-crimson carpet runner down center
            p.add(Shape::convex_polygon(
                vec![pt(0.42, 0.72), pt(0.58, 0.72), pt(0.72, 1.0), pt(0.28, 1.0)],
                Color32::from_rgb(92, 20, 26),
                Stroke::NONE,
            ));
            // Dramatic volumetric spotlight cone from top
            p.add(Shape::convex_polygon(
                vec![pt(0.50, 0.08), pt(0.26, 0.88), pt(0.74, 0.88)],
                Color32::from_rgba_unmultiplied(255, 168, 82, 42),
                Stroke::NONE,
            ));
            p.circle_filled(pt(0.50, 0.12), h * 0.05, Color32::from_rgb(255, 204, 120));

            // Eerie standing silhouette in the mist
            p.circle_filled(pt(0.52, 0.50), h * 0.055, Color32::from_rgb(18, 14, 18));
            p.rect_filled(
                Rect::from_center_size(pt(0.52, 0.64), Vec2::new(w * 0.075, h * 0.20)),
                Rounding::same(2.0),
                Color32::from_rgb(18, 14, 18),
            );
            // Glowing red eyes
            p.circle_filled(pt(0.51, 0.50), 1.4, Color32::from_rgb(255, 68, 68));
            p.circle_filled(pt(0.535, 0.50), 1.4, Color32::from_rgb(255, 68, 68));

            // Fixed-Camera RE Viewfinder brackets + REC dot
            let vf = Color32::from_rgba_unmultiplied(235, 92, 96, 195);
            let m = 7.0;
            let l = 10.0;
            p.line_segment(
                [
                    Pos2::new(rect.left() + m, rect.top() + m),
                    Pos2::new(rect.left() + m + l, rect.top() + m),
                ],
                Stroke::new(1.5_f32, vf),
            );
            p.line_segment(
                [
                    Pos2::new(rect.left() + m, rect.top() + m),
                    Pos2::new(rect.left() + m, rect.top() + m + l),
                ],
                Stroke::new(1.5_f32, vf),
            );
            p.line_segment(
                [
                    Pos2::new(rect.right() - m, rect.top() + m),
                    Pos2::new(rect.right() - m - l, rect.top() + m),
                ],
                Stroke::new(1.5_f32, vf),
            );
            p.line_segment(
                [
                    Pos2::new(rect.right() - m, rect.top() + m),
                    Pos2::new(rect.right() - m, rect.top() + m + l),
                ],
                Stroke::new(1.5_f32, vf),
            );
            p.circle_filled(pt(0.14, 0.16), 3.2, Color32::from_rgb(235, 52, 58));
            p.text(
                pt(0.19, 0.16),
                Align2::LEFT_CENTER,
                "CAM 01",
                FontId::proportional(if hd { 10.0 } else { 8.5 }),
                vf,
            );
        }

        // ─── 5. BLANK (100% EMPTY WORLD GRID) ───
        ProjectTemplate::Blank => {
            p.rect_filled(rect, r, Color32::from_rgb(20, 22, 28));
            let gc = Color32::from_rgba_unmultiplied(90, 100, 120, 48);
            for i in 1..6 {
                let f = i as f32 / 6.0;
                p.line_segment([pt(f, 0.04), pt(f, 0.96)], Stroke::new(1.0_f32, gc));
            }
            for i in 1..4 {
                let f = i as f32 / 4.0;
                p.line_segment([pt(0.04, f), pt(0.96, f)], Stroke::new(1.0_f32, gc));
            }
            // Crisp world origin gizmo
            let c = pt(0.50, 0.56);
            p.line_segment(
                [c, pt(0.50, 0.30)],
                Stroke::new(2.0_f32, Color32::from_rgb(76, 220, 114)),
            );
            p.line_segment(
                [c, pt(0.66, 0.56)],
                Stroke::new(2.0_f32, Color32::from_rgb(235, 76, 76)),
            );
            p.line_segment(
                [c, pt(0.39, 0.68)],
                Stroke::new(2.0_f32, Color32::from_rgb(72, 148, 245)),
            );
            p.circle_filled(c, 3.0, Color32::WHITE);
            p.text(
                pt(0.50, 0.84),
                Align2::CENTER_CENTER,
                "EMPTY WORLD",
                FontId::proportional(if hd { 10.0 } else { 8.5 }),
                Color32::from_rgb(142, 152, 170),
            );
        }
    }

    p.rect_stroke(
        rect,
        r,
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 28)),
    );
}
