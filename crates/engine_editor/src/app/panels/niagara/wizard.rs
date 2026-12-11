//! UE5-Style Niagara `Parameters` Panel, `Details` Stack Inspector & `Create Niagara System` Template Wizard.

use super::NiagaraSelection;
use crate::{theme, EditorApp};
use egui::{Align2, Color32, FontId, Pos2, Rect, Rounding, Sense, Stroke, Vec2 as EguiVec2};
use engine_render::niagara::{NiagaraModuleScript, NiagaraSystemAsset};

/// Draws the bottom-left UE5 `Parameters` panel (`User Exposed`, `System Attributes`, `Particle Attributes`).
pub(super) fn draw_parameters_panel(
    ui: &mut egui::Ui,
    app: &mut EditorApp,
    width: f32,
    height: f32,
) {
    ui.horizontal(|ui| {
        ui.small("📋 Parameters");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.small("Active Overview");
        });
    });
    egui::Frame::none()
        .fill(Color32::from_rgb(20, 21, 25))
        .stroke(Stroke::new(1.0_f32, theme::UE5_BORDER))
        .rounding(Rounding::same(3.0))
        .inner_margin(egui::Margin::same(6.0))
        .show(ui, |ui| {
            ui.set_min_width(width - 14.0);
            ui.set_max_width(width - 14.0);
            ui.set_min_height((height - 26.0).max(120.0));
            egui::ScrollArea::vertical()
                .id_salt("niagara_params_scroll")
                .max_height((height - 28.0).max(120.0))
                .show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.strong("User Exposed");
                        for (name, col) in [
                            ("User.Color", Color32::from_rgb(230, 175, 55)),
                            ("User.Intensity", Color32::from_rgb(95, 205, 115)),
                            ("User.Radius", Color32::from_rgb(95, 205, 115)),
                            ("User.SpawnRate", Color32::from_rgb(95, 205, 115)),
                            ("User.TargetLocation", Color32::from_rgb(235, 185, 65)),
                        ] {
                            if draw_param_row(
                                ui,
                                "USER",
                                Color32::from_rgb(42, 130, 175),
                                name,
                                col,
                            ) {
                                app.niagara_ui.selection = NiagaraSelection::UserParameters;
                            }
                        }
                        ui.add_space(6.0);
                        ui.strong("System Attributes");
                        for name in [
                            "Age",
                            "CurrentLoopDuration",
                            "ExecutionState",
                            "LoopCount",
                            "NormalizedLoopAge",
                        ] {
                            if draw_param_row(
                                ui,
                                "SYSTEM",
                                Color32::from_rgb(46, 112, 148),
                                name,
                                Color32::from_rgb(95, 205, 115),
                            ) {
                                app.niagara_ui.selection = NiagaraSelection::SystemProperties;
                            }
                        }
                        ui.add_space(6.0);
                        ui.strong("Particle Attributes");
                        for name in ["Position", "Velocity", "SpriteSize", "Color", "Lifetime"] {
                            let _ = draw_param_row(
                                ui,
                                "PARTICLES",
                                Color32::from_rgb(55, 138, 86),
                                name,
                                Color32::from_rgb(130, 205, 245),
                            );
                        }
                    });
                });
        });
}

fn draw_param_row(
    ui: &mut egui::Ui,
    badge: &str,
    badge_col: Color32,
    name: &str,
    dot_col: Color32,
) -> bool {
    let mut clicked = false;
    ui.horizontal(|ui| {
        let (dot_r, _) = ui.allocate_exact_size(EguiVec2::new(8.0, 14.0), Sense::hover());
        ui.painter().circle_filled(dot_r.center(), 3.0, dot_col);
        egui::Frame::none()
            .fill(badge_col)
            .rounding(Rounding::same(3.0))
            .inner_margin(egui::Margin::symmetric(4.0, 1.0))
            .show(ui, |ui| {
                ui.label(
                    egui::RichText::new(badge)
                        .size(9.5)
                        .color(Color32::WHITE)
                        .strong(),
                );
            });
        if ui
            .add(egui::Label::new(egui::RichText::new(name).size(11.0)).sense(Sense::click()))
            .clicked()
        {
            clicked = true;
        }
    });
    clicked
}

/// Draws the right-hand UE5 `Details` Inspector for the selected System Card, User Parameters, or Emitter.
pub(super) fn draw_details_inspector(
    ui: &mut egui::Ui,
    app: &mut EditorApp,
    width: f32,
    height: f32,
) {
    ui.strong("🔍 Details");
    ui.add_sized(
        [width - 12.0, 20.0],
        egui::TextEdit::singleline(&mut app.niagara_ui.details_search)
            .hint_text("Search the stack..."),
    );
    ui.separator();

    egui::ScrollArea::vertical()
        .id_salt("niagara_details_scroll")
        .max_height((height - 56.0).max(200.0))
        .show(ui, |ui| {
            ui.vertical(|ui| {
                let Some(sys) = app.niagara.vfx.library.get_mut(&app.active_niagara_system) else {
                    ui.small("Select a System or Emitter in System Overview.");
                    return;
                };
                match app.niagara_ui.selection.clone() {
                    NiagaraSelection::SystemProperties => {
                        ui.strong(format!("System: {}", sys.name));
                        ui.checkbox(&mut sys.looping, "Looping System");
                        ui.add(
                            egui::Slider::new(&mut sys.duration, 0.2..=10.0).text("Duration (s)"),
                        );
                        ui.separator();
                        ui.strong("Niagara Effect Type & GPU Sim");
                        ui.small(format!("Effect Type: {}", sys.effect_type.name));
                        ui.checkbox(
                            &mut sys.effect_type.gpu_compute_sim,
                            "GPU Compute Sim (Fixed Bounds)",
                        );
                        ui.checkbox(
                            &mut sys.effect_type.cull_when_not_rendered,
                            "Cull When Not Rendered",
                        );
                        ui.add(
                            egui::Slider::new(&mut sys.effect_type.max_active_instances, 1..=64)
                                .text("Max Instances"),
                        );
                        ui.add(
                            egui::Slider::new(&mut sys.effect_type.max_cull_distance, 5.0..=150.0)
                                .text("Cull Dist (m)"),
                        );
                    }
                    NiagaraSelection::UserParameters => {
                        ui.strong("User Parameters (Blueprint Exposed)");
                        ui.add(
                            egui::Slider::new(&mut sys.default_params.intensity, 0.1..=4.0)
                                .text("User.Intensity"),
                        );
                        ui.add(
                            egui::Slider::new(&mut sys.default_params.radius, 0.05..=3.0)
                                .text("User.Radius"),
                        );
                        ui.add(
                            egui::Slider::new(&mut sys.default_params.spawn_rate_scale, 0.0..=3.0)
                                .text("User.SpawnRate"),
                        );
                        ui.horizontal(|ui| {
                            ui.label("User.Color:");
                            ui.color_edit_button_rgba_unmultiplied(&mut sys.default_params.color);
                        });
                    }
                    NiagaraSelection::Emitter(idx) => {
                        if let Some(em) = sys.emitters.get_mut(idx) {
                            ui.strong(format!("Emitter: {}", em.name));
                            ui.small(format!("Role: {}", em.role.label()));
                            ui.checkbox(&mut em.enabled, "Emitter Enabled");
                            ui.separator();
                            ui.add(
                                egui::Slider::new(&mut em.spawn_rate, 0.0..=120.0)
                                    .text("Spawn Rate"),
                            );
                            ui.add(
                                egui::Slider::new(&mut em.burst_count, 0..=100).text("Burst Count"),
                            );
                            ui.add(
                                egui::Slider::new(&mut em.lifetime, 0.1..=5.0).text("Lifetime (s)"),
                            );
                            ui.add(
                                egui::Slider::new(&mut em.start_size, 0.01..=1.0)
                                    .text("Start Size"),
                            );
                            ui.add(egui::Slider::new(&mut em.end_size, 0.0..=1.0).text("End Size"));
                            ui.add(
                                egui::Slider::new(&mut em.gravity.y, -20.0..=10.0)
                                    .text("Gravity Y"),
                            );
                            ui.add(egui::Slider::new(&mut em.drag, 0.0..=4.0).text("Drag"));
                            ui.horizontal(|ui| {
                                ui.label("Start Color:");
                                ui.color_edit_button_rgba_unmultiplied(&mut em.start_color);
                            });
                            ui.horizontal(|ui| {
                                ui.label("End Color:");
                                ui.color_edit_button_rgba_unmultiplied(&mut em.end_color);
                            });
                            ui.separator();
                            ui.strong("Particle Update Modules");
                            for m in &em.modules {
                                ui.colored_label(theme::UE5_ACCENT, format!("• {}", m.name()));
                            }
                            if ui.button("+ Add Curl Noise").clicked() {
                                em.modules.push(NiagaraModuleScript::CurlNoiseTurbulence {
                                    strength: 1.2,
                                    frequency: 2.0,
                                });
                            }
                            if ui.button("+ Add Ground Collision Export").clicked() {
                                em.modules.push(NiagaraModuleScript::GroundCollisionBounce {
                                    floor_y: 0.0,
                                    restitution: 0.45,
                                    export_to_bp: true,
                                });
                            }
                        }
                    }
                }
            });
        });
}

struct WizardTemplate {
    id: &'static str,
    title: &'static str,
    kind: &'static str,
    desc: &'static str,
    accent: Color32,
}

const WIZARD_TEMPLATES: &[WizardTemplate] = &[
    WizardTemplate {
        id: "sparks",
        title: "DirectionalBurst",
        kind: "Niagara System",
        desc: "High-velocity sparks & core flash with ground collision BP export.",
        accent: Color32::from_rgb(255, 185, 65),
    },
    WizardTemplate {
        id: "fire",
        title: "ElementalFire",
        kind: "Niagara System",
        desc: "Looping volumetric flame core + curl-noise rising embers.",
        accent: Color32::from_rgb(245, 105, 35),
    },
    WizardTemplate {
        id: "blood",
        title: "BloodImpactBurst",
        kind: "Niagara System",
        desc: "Survival Horror directional blood droplets with floor decal export.",
        accent: Color32::from_rgb(195, 35, 42),
    },
    WizardTemplate {
        id: "ribbon",
        title: "WeaponRibbonTrail",
        kind: "Niagara System",
        desc: "Velocity-aligned weapon slash ribbon attached to Skeletal Mesh Socket.",
        accent: Color32::from_rgb(65, 185, 255),
    },
    WizardTemplate {
        id: "fountain",
        title: "Fountain",
        kind: "Niagara Emitter",
        desc: "Classic upward fountain jet with gravity, drag and floor bounce.",
        accent: Color32::from_rgb(145, 210, 255),
    },
    WizardTemplate {
        id: "empty",
        title: "CompletelyEmpty",
        kind: "Niagara System",
        desc: "Blank Niagara System ready for custom emitters & modules.",
        accent: Color32::from_rgb(130, 135, 145),
    },
];

/// Draws the UE5 `Create Niagara System — Select an emitter or system as a base` modal (Image 2!).
pub(super) fn draw_create_system_wizard(ui_ctx: &egui::Context, app: &mut EditorApp) {
    if !app.niagara_ui.show_wizard {
        return;
    }
    let mut open = app.niagara_ui.show_wizard;
    let mut create_id: Option<&'static str> = None;
    let mut cancel_clicked = false;

    egui::Window::new("Create Niagara System — Select an emitter or system as a base")
        .open(&mut open)
        .default_size([760.0, 440.0])
        .collapsible(false)
        .resizable(true)
        .anchor(Align2::CENTER_CENTER, EguiVec2::ZERO)
        .show(ui_ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("System Name:");
                ui.add_sized(
                    [220.0, 20.0],
                    egui::TextEdit::singleline(&mut app.niagara_ui.new_system_name),
                );
            });
            ui.separator();

            ui.horizontal_top(|ui| {
                // Template Card Grid
                ui.vertical(|ui| {
                    ui.set_min_width(510.0);
                    egui::Grid::new("niagara_wizard_grid")
                        .num_columns(3)
                        .spacing([10.0, 10.0])
                        .show(ui, |ui| {
                            for (i, tpl) in WIZARD_TEMPLATES.iter().enumerate() {
                                let sel = app.niagara_ui.wizard_selected == i;
                                let (card_r, resp) = ui.allocate_exact_size(
                                    EguiVec2::new(158.0, 132.0),
                                    Sense::click(),
                                );
                                let p = ui.painter_at(card_r);
                                p.rect_filled(
                                    card_r,
                                    Rounding::same(5.0),
                                    Color32::from_rgb(28, 30, 36),
                                );
                                let thumb = Rect::from_min_size(
                                    card_r.min + EguiVec2::new(6.0, 6.0),
                                    EguiVec2::new(146.0, 82.0),
                                );
                                p.rect_filled(
                                    thumb,
                                    Rounding::same(3.0),
                                    Color32::from_rgb(12, 13, 16),
                                );
                                draw_template_thumbnail(&p, thumb, tpl.id, tpl.accent);
                                p.text(
                                    Pos2::new(card_r.left() + 8.0, thumb.bottom() + 14.0),
                                    Align2::LEFT_CENTER,
                                    tpl.title,
                                    FontId::proportional(11.5),
                                    Color32::WHITE,
                                );
                                p.text(
                                    Pos2::new(card_r.left() + 8.0, thumb.bottom() + 30.0),
                                    Align2::LEFT_CENTER,
                                    tpl.kind,
                                    FontId::proportional(10.0),
                                    Color32::from_gray(145),
                                );
                                p.rect_stroke(
                                    card_r,
                                    Rounding::same(5.0),
                                    Stroke::new(
                                        if sel { 2.0_f32 } else { 1.0_f32 },
                                        if sel {
                                            theme::UE5_ACCENT
                                        } else {
                                            Color32::from_gray(55)
                                        },
                                    ),
                                );
                                if resp.clicked() {
                                    app.niagara_ui.wizard_selected = i;
                                }
                                if resp.double_clicked() {
                                    create_id = Some(tpl.id);
                                }
                                if (i + 1) % 3 == 0 {
                                    ui.end_row();
                                }
                            }
                        });
                });

                ui.separator();

                // Right Info Panel
                ui.vertical(|ui| {
                    ui.set_min_width(195.0);
                    let tpl = &WIZARD_TEMPLATES[app
                        .niagara_ui
                        .wizard_selected
                        .min(WIZARD_TEMPLATES.len() - 1)];
                    ui.strong(tpl.title);
                    ui.small(tpl.kind);
                    ui.add_space(6.0);
                    ui.label(tpl.desc);
                });
            });

            ui.separator();
            ui.horizontal(|ui| {
                if ui.button("✨ Create Empty Niagara System").clicked() {
                    create_id = Some("empty");
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Cancel").clicked() {
                        cancel_clicked = true;
                    }
                    if ui
                        .add(egui::Button::new("  Create  ").fill(theme::UE5_ACCENT))
                        .clicked()
                    {
                        let tpl = &WIZARD_TEMPLATES[app
                            .niagara_ui
                            .wizard_selected
                            .min(WIZARD_TEMPLATES.len() - 1)];
                        create_id = Some(tpl.id);
                    }
                });
            });
        });

    if let Some(tid) = create_id {
        let mut sys = match tid {
            "fire" => NiagaraSystemAsset::preset_elemental_fire(),
            "blood" => NiagaraSystemAsset::preset_blood_impact(),
            "ribbon" => NiagaraSystemAsset::preset_weapon_ribbon_trail(),
            "empty" => {
                let mut s = NiagaraSystemAsset::preset_metal_sparks();
                s.emitters.clear();
                s
            }
            _ => NiagaraSystemAsset::preset_metal_sparks(),
        };
        let mut name = app.niagara_ui.new_system_name.trim().to_string();
        if name.is_empty() {
            name = format!("NS_Custom_{}", app.niagara.vfx.library.len() + 1);
        }
        sys.name = name.clone();
        app.niagara.vfx.library.insert(name.clone(), sys);
        app.active_niagara_system = name.clone();
        app.niagara_ui.new_system_name = format!("NS_Custom_{}", app.niagara.vfx.library.len() + 1);
        app.show_toast(format!("✨ Created Niagara System '{}'!", name));
        open = false;
    }
    if cancel_clicked {
        open = false;
    }
    app.niagara_ui.show_wizard = open;
}

fn draw_template_thumbnail(p: &egui::Painter, r: Rect, id: &str, col: Color32) {
    let c = r.center();
    match id {
        "ribbon" => {
            p.line_segment(
                [
                    Pos2::new(r.left() + 14.0, c.y + 10.0),
                    Pos2::new(r.right() - 14.0, c.y - 10.0),
                ],
                Stroke::new(4.0_f32, col),
            );
            p.line_segment(
                [
                    Pos2::new(r.left() + 18.0, c.y + 14.0),
                    Pos2::new(r.right() - 18.0, c.y - 6.0),
                ],
                Stroke::new(1.5_f32, Color32::WHITE),
            );
        }
        "empty" => {
            p.text(
                c,
                Align2::CENTER_CENTER,
                "EMPTY",
                FontId::proportional(11.0),
                Color32::from_gray(85),
            );
        }
        _ => {
            for k in 0..14 {
                let a = k as f32 * 0.45;
                let rad = 8.0 + (k as f32 * 2.1);
                let pt = Pos2::new(c.x + a.cos() * rad * 1.4, c.y + a.sin() * rad * 0.7);
                if r.contains(pt) {
                    p.circle_filled(pt, 2.5 - (k as f32 * 0.08).min(1.6), col);
                }
            }
        }
    }
}
