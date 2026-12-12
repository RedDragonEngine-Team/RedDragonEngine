//! UE5 Top Menu Bar, Level Tab Strip, Main Toolbar & Bottom Status Bar.

use crate::{theme, EditorApp, EditorMode};
use egui::{Color32, Pos2, Rect, RichText, Rounding, Sense, Stroke, Ui, Vec2};
use engine_core::profiler::FrameMetrics;
use engine_core::world::{EntityId, LightComponent};
use engine_world::geo_lidar::{import_geojson_city, sample_palermo_geojson, GeoOrigin};
use glam::{Quat, Vec3};
use std::path::Path;
use std::time::Instant;

// ─────────────────────────────────────────────────────────────────────────────
// Crisp UE5 / Details-Style Dropdown Menu Components (Icons, Sections, Pills)
// ─────────────────────────────────────────────────────────────────────────────

#[allow(dead_code)]
#[derive(Clone, Copy)]
enum MenuIcon {
    ProjectBrowser,
    FolderOpen,
    Save,
    SaveAs,
    Backup,
    LevelMap,
    Import,
    LabVisual,
    LabPhysics,
    ExportExe,
    Screenshot,
    Exit,
    Undo,
    Redo,
    Duplicate,
    Focus,
    SnapFloor,
    Delete,
    Settings,
    Panel,
    Terminal,
    Gauge,
    AiBrain,
    LayoutReset,
    Gizmo,
    Blueprint,
    Material,
    Niagara,
    Animation,
    Audio,
    UiWidget,
    Sequencer,
    World,
    Combat,
    Vehicle,
    Quest,
    Dialogue,
    Plugins,
    ActorCube,
    ActorSphere,
    ActorLight,
    ActorSpot,
    ActorStart,
    ActorTrigger,
    ClearSelect,
    Info,
}

fn configure_dropdown_ui(ui: &mut Ui, min_w: f32, max_w: f32) {
    ui.set_min_width(min_w);
    ui.set_max_width(max_w);
    ui.spacing_mut().item_spacing = egui::vec2(5.0, 2.5);
    let ue5_blue = Color32::from_rgb(0, 112, 224);
    ui.visuals_mut().widgets.hovered.weak_bg_fill = ue5_blue;
    ui.visuals_mut().widgets.hovered.bg_fill = ue5_blue;
    ui.visuals_mut().widgets.hovered.fg_stroke.color = Color32::WHITE;
    ui.visuals_mut().widgets.open.weak_bg_fill = ue5_blue;
    ui.visuals_mut().widgets.open.bg_fill = ue5_blue;
    ui.visuals_mut().widgets.open.fg_stroke.color = Color32::WHITE;
}

/// Top mini-card inside a dropdown menu (matches the Details panel header card style).
fn draw_dropdown_banner(ui: &mut Ui, title: &str, subtitle: &str, accent: Color32) {
    egui::Frame::none()
        .fill(Color32::from_rgb(24, 30, 40))
        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(50, 62, 82)))
        .rounding(Rounding::same(5.0))
        .inner_margin(egui::Margin::symmetric(8.0, 5.0))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                let (bar, _) = ui.allocate_exact_size(Vec2::new(3.0, 22.0), Sense::hover());
                ui.painter().rect_filled(bar, Rounding::same(1.5), accent);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    ui.label(
                        RichText::new(title)
                            .size(11.5)
                            .strong()
                            .color(Color32::WHITE),
                    );
                    ui.label(
                        RichText::new(subtitle)
                            .size(9.8)
                            .color(Color32::from_rgb(154, 174, 204)),
                    );
                });
            });
        });
    ui.add_space(2.0);
}

/// Clean section divider header with colored accent dot and horizontal rule (just like Details sections).
fn draw_dropdown_section(ui: &mut Ui, title: &str, accent: Color32) {
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        let (dot_r, _) = ui.allocate_exact_size(Vec2::new(6.0, 12.0), Sense::hover());
        ui.painter().circle_filled(dot_r.center(), 2.3, accent);
        ui.label(
            RichText::new(title)
                .size(9.5)
                .strong()
                .color(Color32::from_rgb(156, 166, 184)),
        );
        let rem = ui.available_rect_before_wrap();
        if rem.width() > 10.0 {
            let y = rem.center().y;
            ui.painter().line_segment(
                [
                    Pos2::new(rem.left() + 2.0, y),
                    Pos2::new(rem.right() - 2.0, y),
                ],
                Stroke::new(1.0_f32, Color32::from_rgb(48, 54, 66)),
            );
        }
    });
}

/// Paints a crisp 16x16 rounded vector icon badge for dropdown rows (never shows missing glyphs).
fn paint_menu_icon(p: &egui::Painter, rect: Rect, icon: MenuIcon, accent: Color32) {
    let s = rect.width().min(rect.height());
    let c = rect.center();
    let fg = Color32::WHITE;
    let st = Stroke::new(1.25_f32, fg);
    let ast = Stroke::new(1.25_f32, accent);

    p.rect_filled(
        rect,
        Rounding::same(3.5),
        Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 46),
    );
    p.rect_stroke(
        rect,
        Rounding::same(3.5),
        Stroke::new(
            1.0_f32,
            Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 195),
        ),
    );

    let inner = rect.shrink(1.8);
    match icon {
        MenuIcon::ProjectBrowser => {
            crate::ue5_panels::paint_ui_icon(p, inner, crate::ue5_panels::UiIconKind::Home, fg);
        }
        MenuIcon::FolderOpen => {
            crate::ue5_panels::paint_ui_icon(
                p,
                inner,
                crate::ue5_panels::UiIconKind::Folder,
                accent,
            );
        }
        MenuIcon::Save => {
            crate::ue5_panels::paint_ui_icon(p, inner, crate::ue5_panels::UiIconKind::Save, fg);
        }
        MenuIcon::SaveAs => {
            crate::ue5_panels::paint_ui_icon(
                p,
                inner.shrink(0.6),
                crate::ue5_panels::UiIconKind::Save,
                fg,
            );
            p.circle_filled(c + Vec2::new(s * 0.24, s * 0.24), 2.3, accent);
        }
        MenuIcon::Backup => {
            p.circle_stroke(c, s * 0.25, st);
            p.line_segment([c, c + Vec2::new(0.0, -s * 0.16)], st);
            p.line_segment([c, c + Vec2::new(s * 0.14, s * 0.06)], ast);
        }
        MenuIcon::LevelMap => {
            crate::ue5_panels::paint_ui_icon(
                p,
                inner,
                crate::ue5_panels::UiIconKind::LevelMap,
                accent,
            );
        }
        MenuIcon::Import => {
            crate::ue5_panels::paint_ui_icon(p, inner, crate::ue5_panels::UiIconKind::Import, fg);
        }
        MenuIcon::ExportExe => {
            crate::ue5_panels::paint_ui_icon(p, inner, crate::ue5_panels::UiIconKind::Export, fg);
        }
        MenuIcon::LabVisual | MenuIcon::Niagara => {
            crate::ue5_panels::paint_actor_vector_icon(
                p,
                inner,
                crate::ue5_panels::ActorIconKind::Niagara,
                accent,
            );
        }
        MenuIcon::LabPhysics => {
            let b = Rect::from_center_size(c + Vec2::new(0.0, -s * 0.06), Vec2::splat(s * 0.34));
            p.rect_stroke(b, Rounding::same(1.0), st);
            p.line_segment(
                [
                    c + Vec2::new(-s * 0.26, s * 0.26),
                    c + Vec2::new(s * 0.26, s * 0.26),
                ],
                ast,
            );
        }
        MenuIcon::Screenshot => {
            let body =
                Rect::from_center_size(c + Vec2::new(0.0, s * 0.03), Vec2::new(s * 0.56, s * 0.38));
            p.rect_stroke(body, Rounding::same(1.5), st);
            p.circle_stroke(body.center(), s * 0.11, ast);
        }
        MenuIcon::Exit => {
            p.line_segment(
                [
                    c + Vec2::new(-s * 0.22, -s * 0.22),
                    c + Vec2::new(-s * 0.22, s * 0.22),
                ],
                st,
            );
            p.line_segment(
                [c + Vec2::new(-s * 0.08, 0.0), c + Vec2::new(s * 0.24, 0.0)],
                st,
            );
            p.line_segment(
                [
                    c + Vec2::new(s * 0.10, -s * 0.14),
                    c + Vec2::new(s * 0.24, 0.0),
                ],
                st,
            );
            p.line_segment(
                [
                    c + Vec2::new(s * 0.10, s * 0.14),
                    c + Vec2::new(s * 0.24, 0.0),
                ],
                st,
            );
        }
        MenuIcon::Undo => {
            p.line_segment(
                [
                    c + Vec2::new(s * 0.22, s * 0.10),
                    c + Vec2::new(-s * 0.20, -s * 0.06),
                ],
                st,
            );
            p.line_segment(
                [
                    c + Vec2::new(-s * 0.20, -s * 0.06),
                    c + Vec2::new(-s * 0.04, -s * 0.22),
                ],
                st,
            );
            p.line_segment(
                [
                    c + Vec2::new(-s * 0.20, -s * 0.06),
                    c + Vec2::new(-s * 0.06, s * 0.14),
                ],
                st,
            );
        }
        MenuIcon::Redo => {
            p.line_segment(
                [
                    c + Vec2::new(-s * 0.22, s * 0.10),
                    c + Vec2::new(s * 0.20, -s * 0.06),
                ],
                st,
            );
            p.line_segment(
                [
                    c + Vec2::new(s * 0.20, -s * 0.06),
                    c + Vec2::new(s * 0.04, -s * 0.22),
                ],
                st,
            );
            p.line_segment(
                [
                    c + Vec2::new(s * 0.20, -s * 0.06),
                    c + Vec2::new(s * 0.06, s * 0.14),
                ],
                st,
            );
        }
        MenuIcon::Duplicate => {
            let r1 =
                Rect::from_center_size(c + Vec2::new(-s * 0.08, -s * 0.08), Vec2::splat(s * 0.34));
            let r2 =
                Rect::from_center_size(c + Vec2::new(s * 0.10, s * 0.10), Vec2::splat(s * 0.34));
            p.rect_stroke(r1, Rounding::same(1.0), ast);
            p.rect_filled(r2, Rounding::same(1.0), fg);
        }
        MenuIcon::Focus => {
            p.circle_stroke(c, s * 0.22, st);
            p.circle_filled(c, 1.5, accent);
        }
        MenuIcon::SnapFloor => {
            p.line_segment(
                [c + Vec2::new(0.0, -s * 0.24), c + Vec2::new(0.0, s * 0.12)],
                st,
            );
            p.line_segment(
                [
                    c + Vec2::new(-s * 0.14, -s * 0.02),
                    c + Vec2::new(0.0, s * 0.13),
                ],
                st,
            );
            p.line_segment(
                [
                    c + Vec2::new(s * 0.14, -s * 0.02),
                    c + Vec2::new(0.0, s * 0.13),
                ],
                st,
            );
            p.line_segment(
                [
                    c + Vec2::new(-s * 0.24, s * 0.24),
                    c + Vec2::new(s * 0.24, s * 0.24),
                ],
                ast,
            );
        }
        MenuIcon::Delete => {
            p.line_segment(
                [
                    c + Vec2::new(-s * 0.20, -s * 0.20),
                    c + Vec2::new(s * 0.20, s * 0.20),
                ],
                st,
            );
            p.line_segment(
                [
                    c + Vec2::new(s * 0.20, -s * 0.20),
                    c + Vec2::new(-s * 0.20, s * 0.20),
                ],
                st,
            );
        }
        MenuIcon::Settings => {
            crate::ue5_panels::paint_ui_icon(p, inner, crate::ue5_panels::UiIconKind::Settings, fg);
        }
        MenuIcon::Panel | MenuIcon::LayoutReset => {
            let b = Rect::from_center_size(c, Vec2::new(s * 0.56, s * 0.44));
            p.rect_stroke(b, Rounding::same(1.5), st);
            p.line_segment(
                [
                    Pos2::new(b.left() + b.width() * 0.35, b.top()),
                    Pos2::new(b.left() + b.width() * 0.35, b.bottom()),
                ],
                ast,
            );
        }
        MenuIcon::Terminal => {
            p.line_segment(
                [
                    c + Vec2::new(-s * 0.22, -s * 0.14),
                    c + Vec2::new(-s * 0.04, 0.0),
                ],
                st,
            );
            p.line_segment(
                [
                    c + Vec2::new(-s * 0.04, 0.0),
                    c + Vec2::new(-s * 0.22, s * 0.14),
                ],
                st,
            );
            p.line_segment(
                [
                    c + Vec2::new(s * 0.04, s * 0.16),
                    c + Vec2::new(s * 0.24, s * 0.16),
                ],
                ast,
            );
        }
        MenuIcon::Gauge => {
            p.circle_stroke(c + Vec2::new(0.0, s * 0.06), s * 0.24, st);
            p.line_segment(
                [
                    c + Vec2::new(0.0, s * 0.08),
                    c + Vec2::new(s * 0.16, -s * 0.12),
                ],
                ast,
            );
        }
        MenuIcon::AiBrain => {
            p.circle_filled(c, 2.2, fg);
            for d in [
                Vec2::new(-0.22, -0.18),
                Vec2::new(0.22, -0.18),
                Vec2::new(-0.20, 0.20),
                Vec2::new(0.20, 0.20),
            ] {
                let pt = c + d * s;
                p.line_segment([c, pt], ast);
                p.circle_filled(pt, 1.5, fg);
            }
        }
        MenuIcon::Gizmo => {
            p.line_segment(
                [c, c + Vec2::new(0.0, -s * 0.26)],
                Stroke::new(1.4_f32, theme::UE5_AXIS_Y),
            );
            p.line_segment(
                [c, c + Vec2::new(s * 0.26, 0.0)],
                Stroke::new(1.4_f32, theme::UE5_AXIS_X),
            );
            p.line_segment(
                [c, c + Vec2::new(-s * 0.18, s * 0.18)],
                Stroke::new(1.4_f32, theme::UE5_AXIS_Z),
            );
        }
        MenuIcon::Blueprint => {
            crate::ue5_panels::paint_ui_icon(
                p,
                inner,
                crate::ue5_panels::UiIconKind::Blueprints,
                fg,
            );
        }
        MenuIcon::Material => {
            p.circle_filled(c, s * 0.26, accent);
            p.circle_filled(
                c + Vec2::new(-s * 0.08, -s * 0.08),
                s * 0.08,
                Color32::WHITE,
            );
        }
        MenuIcon::Animation => {
            p.circle_filled(c + Vec2::new(0.0, -s * 0.20), s * 0.10, fg);
            p.line_segment(
                [c + Vec2::new(0.0, -s * 0.09), c + Vec2::new(0.0, s * 0.10)],
                st,
            );
            p.line_segment(
                [
                    c + Vec2::new(-s * 0.20, -s * 0.02),
                    c + Vec2::new(s * 0.20, -s * 0.05),
                ],
                st,
            );
            p.line_segment(
                [
                    c + Vec2::new(0.0, s * 0.10),
                    c + Vec2::new(-s * 0.15, s * 0.27),
                ],
                st,
            );
            p.line_segment(
                [
                    c + Vec2::new(0.0, s * 0.10),
                    c + Vec2::new(s * 0.15, s * 0.27),
                ],
                st,
            );
        }
        MenuIcon::Audio => {
            for (dx, h) in [(-0.20, 0.12), (-0.07, 0.24), (0.07, 0.18), (0.20, 0.10)] {
                p.line_segment(
                    [c + Vec2::new(dx * s, -h * s), c + Vec2::new(dx * s, h * s)],
                    st,
                );
            }
        }
        MenuIcon::UiWidget => {
            let b = Rect::from_center_size(c, Vec2::new(s * 0.56, s * 0.42));
            p.rect_stroke(b, Rounding::same(1.5), st);
            p.line_segment(
                [
                    Pos2::new(b.left(), b.top() + 3.5),
                    Pos2::new(b.right(), b.top() + 3.5),
                ],
                ast,
            );
        }
        MenuIcon::Sequencer => {
            crate::ue5_panels::paint_ui_icon(
                p,
                inner,
                crate::ue5_panels::UiIconKind::Cinematics,
                fg,
            );
        }
        MenuIcon::World => {
            crate::ue5_panels::paint_actor_vector_icon(
                p,
                inner,
                crate::ue5_panels::ActorIconKind::Foliage,
                accent,
            );
        }
        MenuIcon::Combat => {
            p.line_segment(
                [
                    c + Vec2::new(-s * 0.22, s * 0.22),
                    c + Vec2::new(s * 0.22, -s * 0.22),
                ],
                st,
            );
            p.line_segment(
                [
                    c + Vec2::new(-s * 0.10, -s * 0.04),
                    c + Vec2::new(s * 0.04, s * 0.10),
                ],
                ast,
            );
        }
        MenuIcon::Vehicle => {
            let body = Rect::from_center_size(c, Vec2::new(s * 0.54, s * 0.24));
            p.rect_filled(body, Rounding::same(1.5), fg);
            p.circle_filled(c + Vec2::new(-s * 0.16, s * 0.17), 2.0, accent);
            p.circle_filled(c + Vec2::new(s * 0.16, s * 0.17), 2.0, accent);
        }
        MenuIcon::Quest => {
            let flag = vec![
                c + Vec2::new(-s * 0.16, -s * 0.24),
                c + Vec2::new(s * 0.24, -s * 0.10),
                c + Vec2::new(-s * 0.16, s * 0.04),
            ];
            p.line_segment(
                [
                    c + Vec2::new(-s * 0.16, -s * 0.24),
                    c + Vec2::new(-s * 0.16, s * 0.26),
                ],
                st,
            );
            p.add(egui::Shape::convex_polygon(flag, accent, Stroke::NONE));
        }
        MenuIcon::Dialogue => {
            let bub = Rect::from_center_size(
                c + Vec2::new(0.0, -s * 0.04),
                Vec2::new(s * 0.54, s * 0.36),
            );
            p.rect_stroke(bub, Rounding::same(2.5), st);
            p.circle_filled(c + Vec2::new(-s * 0.11, -s * 0.04), 1.2, accent);
            p.circle_filled(c + Vec2::new(0.0, -s * 0.04), 1.2, accent);
            p.circle_filled(c + Vec2::new(s * 0.11, -s * 0.04), 1.2, accent);
        }
        MenuIcon::Plugins => {
            crate::ue5_panels::paint_ui_icon(p, inner, crate::ue5_panels::UiIconKind::Plugins, fg);
        }
        MenuIcon::ActorCube => {
            crate::ue5_panels::paint_actor_vector_icon(
                p,
                inner,
                crate::ue5_panels::ActorIconKind::Cube,
                accent,
            );
        }
        MenuIcon::ActorSphere => {
            crate::ue5_panels::paint_actor_vector_icon(
                p,
                inner,
                crate::ue5_panels::ActorIconKind::Sphere,
                accent,
            );
        }
        MenuIcon::ActorLight => {
            crate::ue5_panels::paint_actor_vector_icon(
                p,
                inner,
                crate::ue5_panels::ActorIconKind::PointLight,
                accent,
            );
        }
        MenuIcon::ActorSpot => {
            crate::ue5_panels::paint_actor_vector_icon(
                p,
                inner,
                crate::ue5_panels::ActorIconKind::SpotLight,
                accent,
            );
        }
        MenuIcon::ActorStart => {
            crate::ue5_panels::paint_actor_vector_icon(
                p,
                inner,
                crate::ue5_panels::ActorIconKind::PlayerStart,
                accent,
            );
        }
        MenuIcon::ActorTrigger => {
            crate::ue5_panels::paint_actor_vector_icon(
                p,
                inner,
                crate::ue5_panels::ActorIconKind::Volume,
                accent,
            );
        }
        MenuIcon::ClearSelect => {
            let b = Rect::from_center_size(c, Vec2::splat(s * 0.44));
            p.rect_stroke(b, Rounding::same(1.5), ast);
            p.line_segment([b.left_top(), b.right_bottom()], st);
        }
        MenuIcon::Info => {
            p.circle_stroke(c, s * 0.27, st);
            p.circle_filled(c + Vec2::new(0.0, -s * 0.12), 1.2, fg);
            p.line_segment(
                [c + Vec2::new(0.0, -s * 0.02), c + Vec2::new(0.0, s * 0.16)],
                st,
            );
        }
    }
}

/// Clickable menu row with 16x16 rounded vector icon badge, clean label, and right-aligned shortcut pill.
fn draw_menu_row(
    ui: &mut Ui,
    icon: MenuIcon,
    accent: Color32,
    label: &str,
    shortcut: Option<&str>,
    tooltip: &str,
) -> bool {
    let w = ui.available_width().max(230.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 24.0), Sense::click());
    let hovered = resp.hovered();
    let p = ui.painter();

    if hovered {
        p.rect_filled(rect, Rounding::same(4.0), Color32::from_rgb(36, 78, 138));
        p.rect_stroke(
            rect,
            Rounding::same(4.0),
            Stroke::new(1.0_f32, Color32::from_rgb(76, 142, 232)),
        );
    }

    let icon_rect = Rect::from_center_size(
        Pos2::new(rect.left() + 13.0, rect.center().y),
        Vec2::splat(16.0),
    );
    paint_menu_icon(p, icon_rect, icon, accent);

    let text_col = if hovered {
        Color32::WHITE
    } else {
        Color32::from_rgb(228, 232, 240)
    };
    p.text(
        Pos2::new(icon_rect.right() + 8.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(11.8),
        text_col,
    );

    if let Some(sc) = shortcut {
        if !sc.is_empty() {
            let font = egui::FontId::monospace(9.5);
            let galley = p.layout_no_wrap(sc.to_string(), font, Color32::from_rgb(186, 198, 218));
            let pill_w = galley.size().x + 10.0;
            let pill_rect = Rect::from_center_size(
                Pos2::new(rect.right() - pill_w * 0.5 - 5.0, rect.center().y),
                Vec2::new(pill_w, 15.5),
            );
            let pill_bg = if hovered {
                Color32::from_rgba_unmultiplied(16, 32, 58, 190)
            } else {
                Color32::from_rgb(30, 34, 42)
            };
            p.rect_filled(pill_rect, Rounding::same(3.0), pill_bg);
            p.rect_stroke(
                pill_rect,
                Rounding::same(3.0),
                Stroke::new(1.0_f32, Color32::from_rgb(56, 64, 78)),
            );
            p.galley(
                Pos2::new(
                    pill_rect.center().x - galley.size().x * 0.5,
                    pill_rect.center().y - galley.size().y * 0.5,
                ),
                galley,
                Color32::WHITE,
            );
        }
    }

    let clicked = if tooltip.is_empty() {
        resp.clicked()
    } else {
        resp.on_hover_text(tooltip).clicked()
    };
    clicked
}

/// Toggleable menu row with custom painted vector checkmark box aligned to the exact 16x16 icon column.
fn draw_menu_toggle(
    ui: &mut Ui,
    value: &mut bool,
    accent: Color32,
    label: &str,
    shortcut: Option<&str>,
) -> bool {
    let w = ui.available_width().max(230.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 23.0), Sense::click());
    let hovered = resp.hovered();
    let changed = resp.clicked();
    if changed {
        *value = !*value;
    }

    let p = ui.painter();
    if hovered {
        p.rect_filled(rect, Rounding::same(4.0), Color32::from_rgb(36, 78, 138));
        p.rect_stroke(
            rect,
            Rounding::same(4.0),
            Stroke::new(1.0_f32, Color32::from_rgb(76, 142, 232)),
        );
    }

    let chk_rect = Rect::from_center_size(
        Pos2::new(rect.left() + 13.0, rect.center().y),
        Vec2::splat(15.5),
    );
    if *value {
        p.rect_filled(chk_rect, Rounding::same(3.5), accent);
        p.rect_stroke(
            chk_rect,
            Rounding::same(3.5),
            Stroke::new(1.0_f32, Color32::WHITE),
        );
        let c = chk_rect.center();
        let ck_st = Stroke::new(1.7_f32, Color32::WHITE);
        p.line_segment([c + Vec2::new(-3.6, 0.2), c + Vec2::new(-1.0, 2.8)], ck_st);
        p.line_segment([c + Vec2::new(-1.0, 2.8), c + Vec2::new(4.0, -2.8)], ck_st);
    } else {
        p.rect_filled(chk_rect, Rounding::same(3.5), Color32::from_rgb(26, 30, 38));
        p.rect_stroke(
            chk_rect,
            Rounding::same(3.5),
            Stroke::new(1.0_f32, Color32::from_rgb(74, 82, 98)),
        );
    }

    let text_col = if hovered || *value {
        Color32::WHITE
    } else {
        Color32::from_rgb(212, 218, 228)
    };
    p.text(
        Pos2::new(chk_rect.right() + 8.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(11.6),
        text_col,
    );

    if let Some(sc) = shortcut {
        if !sc.is_empty() {
            let font = egui::FontId::monospace(9.5);
            let galley = p.layout_no_wrap(sc.to_string(), font, Color32::from_rgb(176, 188, 208));
            let pill_w = galley.size().x + 10.0;
            let pill_rect = Rect::from_center_size(
                Pos2::new(rect.right() - pill_w * 0.5 - 5.0, rect.center().y),
                Vec2::new(pill_w, 15.0),
            );
            p.rect_filled(
                pill_rect,
                Rounding::same(3.0),
                Color32::from_rgb(30, 34, 42),
            );
            p.rect_stroke(
                pill_rect,
                Rounding::same(3.0),
                Stroke::new(1.0_f32, Color32::from_rgb(56, 64, 78)),
            );
            p.galley(
                Pos2::new(
                    pill_rect.center().x - galley.size().x * 0.5,
                    pill_rect.center().y - galley.size().y * 0.5,
                ),
                galley,
                Color32::WHITE,
            );
        }
    }

    changed
}

/// Hierarchical submenu row with left 16x16 rounded vector icon badge + native egui submenu chevron.
fn draw_menu_submenu(
    ui: &mut Ui,
    icon: MenuIcon,
    accent: Color32,
    label: &str,
    add_contents: impl FnOnce(&mut Ui),
) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.add_space(5.0);
        let (ir, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
        paint_menu_icon(ui.painter(), ir, icon, accent);
        ui.menu_button(RichText::new(label).size(11.8), add_contents);
    });
}

impl EditorApp {
    pub(crate) fn draw_top_and_status_bars(
        &mut self,
        ui_ctx: &egui::Context,
        level_name: &str,
        gpu_name: &str,
        latest_metrics: Option<&FrameMetrics>,
    ) {
        // Automatically detect any unsaved changes in world, blueprints, materials, widgets, folders, audio or VFX
        self.refresh_project_dirty();

        // Background Auto-Save timer (every 180s when enabled & dirty)
        let autosave_en_id = egui::Id::new("ue5_autosave_enabled");
        let autosave_ts_id = egui::Id::new("ue5_autosave_last_ts");
        let mut autosave_enabled =
            ui_ctx.data(|d| d.get_temp::<bool>(autosave_en_id).unwrap_or(true));
        let last_as = ui_ctx.data(|d| {
            d.get_temp::<Instant>(autosave_ts_id)
                .unwrap_or_else(Instant::now)
        });
        if autosave_enabled
            && self.project_dirty
            && !self.pie_active
            && !self.project_browser.open
            && last_as.elapsed().as_secs() >= 180
        {
            self.run_background_autosave();
            ui_ctx.data_mut(|d| d.insert_temp(autosave_ts_id, Instant::now()));
        } else if !self.project_dirty {
            ui_ctx.data_mut(|d| d.insert_temp(autosave_ts_id, Instant::now()));
        }

        // Global Ctrl+S shortcut to save the full project immediately (when not in Project Browser)
        if !self.project_browser.open
            && ui_ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::S))
        {
            self.save_current_project();
        }

        // 1. TOP BAR: Authentic Minimalist Unreal Engine 5 Menu Bar + Level Tab Strip + Main Toolbar
        egui::TopBottomPanel::top("ue5_menu_and_toolbar")
                .frame(
                    egui::Frame::none()
                        .fill(egui::Color32::from_rgb(20, 20, 22))
                        .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(36, 36, 40)))
                        .inner_margin(egui::Margin { left: 6.0, right: 6.0, top: 2.0, bottom: 0.0 }),
                )
                .show(ui_ctx, |ui| {
                    // Row 1: Menu Bar
                    egui::menu::bar(ui, |ui| {
                        crate::ue5_panels::draw_engine_emblem(ui);
                        ui.add_space(4.0);
                        ui.menu_button("File", |ui| {
                            configure_dropdown_ui(ui, 290.0, 320.0);
                            draw_dropdown_banner(
                                ui,
                                "File & Progetto",
                                &format!("Progetto attivo: {}  ·  Livello: {}", self.project_name, level_name),
                                Color32::from_rgb(56, 152, 246),
                            );

                            draw_dropdown_section(ui, "PROGETTO", Color32::from_rgb(56, 152, 246));
                            if draw_menu_row(
                                ui,
                                MenuIcon::ProjectBrowser,
                                Color32::from_rgb(56, 168, 250),
                                "Nuovo / Cambia Progetto...",
                                None,
                                "Apri il Project Browser per creare o scegliere un progetto",
                            ) {
                                self.project_browser.refresh_existing();
                                self.project_browser.open = true;
                                ui.close_menu();
                            }
                            if draw_menu_row(
                                ui,
                                MenuIcon::FolderOpen,
                                theme::UE5_FOLDER_GOLD,
                                "Sfoglia Progetto da Disco...",
                                None,
                                "Seleziona un file manifesto progetto (.eproj.json)",
                            ) {
                                if let Some(path) = crate::project_browser::browse_project_file_dialog() {
                                    match engine_core::project::ProjectManifest::load_from_manifest_file(&path) {
                                        Ok(manifest) => {
                                            self.load_project(manifest);
                                            self.project_browser.open = false;
                                        }
                                        Err(e) => {
                                            self.show_toast(format!("Errore apertura progetto: {}", e));
                                        }
                                    }
                                }
                                ui.close_menu();
                            }
                            if draw_menu_row(
                                ui,
                                MenuIcon::Save,
                                Color32::from_rgb(72, 198, 118),
                                "Salva Progetto",
                                Some("Ctrl+S"),
                                "Salva subito livello corrente, Blueprint, materiali e impostazioni",
                            ) {
                                self.save_current_project();
                                ui.close_menu();
                            }
                            if draw_menu_row(
                                ui,
                                MenuIcon::SaveAs,
                                Color32::from_rgb(64, 178, 196),
                                "Salva Progetto con Nome...",
                                None,
                                "Crea una copia completa del progetto in projects/<NuovoNome>/",
                            ) {
                                ui_ctx.data_mut(|d| {
                                    d.insert_temp(egui::Id::new("ue5_save_as_open"), true);
                                    d.insert_temp(
                                        egui::Id::new("ue5_save_as_name"),
                                        format!("{}_Copy", self.project_name),
                                    );
                                });
                                ui.close_menu();
                            }
                            if draw_menu_row(
                                ui,
                                MenuIcon::Backup,
                                Color32::from_rgb(232, 174, 66),
                                "Ripristina Ultimo Backup",
                                None,
                                "Ripristina l'ultimo salvataggio di emergenza da Saved/Autosaves",
                            ) {
                                self.restore_latest_backup();
                                ui.close_menu();
                            }
                            if draw_menu_toggle(
                                ui,
                                &mut autosave_enabled,
                                Color32::from_rgb(56, 168, 108),
                                "Salvataggio Automatico",
                                Some("3 min"),
                            ) {
                                ui_ctx.data_mut(|d| d.insert_temp(autosave_en_id, autosave_enabled));
                            }

                            draw_dropdown_section(ui, "LIVELLI & ASSET", Color32::from_rgb(236, 148, 44));
                            if draw_menu_row(
                                ui,
                                MenuIcon::LevelMap,
                                Color32::from_rgb(236, 148, 44),
                                "Salva Livello Corrente",
                                None,
                                "Aggiorna il file .scene.json della mappa aperta",
                            ) {
                                self.save_current_project();
                                ui.close_menu();
                            }
                            draw_menu_submenu(
                                ui,
                                MenuIcon::LevelMap,
                                Color32::from_rgb(236, 148, 44),
                                "Apri Livello del Progetto",
                                |ui| {
                                    configure_dropdown_ui(ui, 230.0, 280.0);
                                    draw_dropdown_section(ui, "MAPPE IN CONTENT/", Color32::from_rgb(236, 148, 44));
                                    let levels = engine_core::level_streaming::LevelStreamingManager::discover_project_levels(
                                        &self.current_project.content_dir(),
                                    );
                                    if levels.is_empty() {
                                        ui.small("Nessuna mappa .scene.json trovata in Content/");
                                    } else {
                                        for (lname, lpath) in levels {
                                            let is_cur = lname == level_name;
                                            if draw_menu_row(
                                                ui,
                                                MenuIcon::LevelMap,
                                                Color32::from_rgb(236, 148, 44),
                                                &lname,
                                                if is_cur { Some("Attivo") } else { None },
                                                "Carica questa mappa nella Viewport 3D",
                                            ) {
                                                self.open_project_level(&lpath);
                                                ui.close_menu();
                                            }
                                        }
                                    }
                                },
                            );
                            if draw_menu_row(
                                ui,
                                MenuIcon::Import,
                                Color32::from_rgb(68, 184, 232),
                                "Importa Modelli 3D, Texture o Audio...",
                                None,
                                "Importa file FBX, glTF/GLB, OBJ, PNG/JPG o WAV nel progetto",
                            ) {
                                self.import_dialog.open = true;
                                ui.close_menu();
                            }
                            draw_menu_submenu(
                                ui,
                                MenuIcon::LabVisual,
                                Color32::from_rgb(176, 108, 246),
                                "Laboratori Qualità Visiva",
                                |ui| {
                                    configure_dropdown_ui(ui, 240.0, 280.0);
                                    draw_dropdown_section(ui, "SCENE TEST RENDERING", Color32::from_rgb(176, 108, 246));
                                    for kind in engine_world::visual_labs::VisualLabKind::ALL {
                                        if draw_menu_row(
                                            ui,
                                            MenuIcon::LabVisual,
                                            Color32::from_rgb(176, 108, 246),
                                            kind.label(),
                                            None,
                                            "Carica scena di calibrazione visiva PBR / Luci",
                                        ) {
                                            self.ctx.undo.write().push_snapshot(&self.ctx.world.read());
                                            let sum = engine_world::visual_labs::build_visual_lab(&self.ctx, kind);
                                            self.selected_entity = None;
                                            self.ctx.logger.info("VisualLab", format!("Loaded {} ({} entities)", sum.scene, sum.entities_spawned));
                                            self.status_toast = Some((format!("Loaded {} ({} actors)", sum.scene, sum.entities_spawned), Instant::now()));
                                            ui.close_menu();
                                        }
                                    }
                                },
                            );
                            draw_menu_submenu(
                                ui,
                                MenuIcon::LabPhysics,
                                Color32::from_rgb(76, 196, 212),
                                "Laboratori Fisica & Benchmark",
                                |ui| {
                                    configure_dropdown_ui(ui, 245.0, 290.0);
                                    draw_dropdown_section(ui, "SCENE DEMO & STRESS TEST", Color32::from_rgb(76, 196, 212));
                                    for (lbl, kind) in [
                                        ("Laboratorio Fisica Rapier3D", engine_world::lab_scenes::LabSceneKind::PhysicsLaboratory),
                                        ("Fisica Personaggio & Collisioni", engine_world::lab_scenes::LabSceneKind::CharacterPhysicsLaboratory),
                                        ("Galleria Materiali & Texture PBR", engine_world::lab_scenes::LabSceneKind::MaterialTextureLaboratory),
                                        ("Laboratorio Level Design", engine_world::lab_scenes::LabSceneKind::LevelDesignLaboratory),
                                        ("Benchmark Mondo Ampio (1024 oggetti)", engine_world::lab_scenes::LabSceneKind::LargeWorldBenchmark),
                                    ] {
                                        if draw_menu_row(
                                            ui,
                                            MenuIcon::LabPhysics,
                                            Color32::from_rgb(76, 196, 212),
                                            lbl,
                                            None,
                                            "Carica ambiente dimostrativo interattivo",
                                        ) {
                                            self.ctx.undo.write().push_snapshot(&self.ctx.world.read());
                                            let sum = engine_world::lab_scenes::build_lab_scene(&self.ctx, kind, 1024);
                                            self.selected_entity = None;
                                            self.ctx.logger.info("LabScene", format!("Loaded {} ({} entities)", sum.scene, sum.entities_spawned));
                                            self.status_toast = Some((format!("Loaded {} ({} actors)", sum.scene, sum.entities_spawned), Instant::now()));
                                            ui.close_menu();
                                        }
                                    }
                                },
                            );

                            draw_dropdown_section(ui, "DISTRIBUZIONE & CATTURA", Color32::from_rgb(76, 206, 134));
                            if draw_menu_row(
                                ui,
                                MenuIcon::ExportExe,
                                Color32::from_rgb(76, 206, 134),
                                "Esporta Gioco Standalone (.exe)...",
                                None,
                                "Compila ed esporta il gioco Windows eseguibile indipendente",
                            ) {
                                let proj = self.project_name.clone();
                                let pdir = self.current_project.project_dir();
                                self.export_dialog.open_for_project(&proj, &pdir, &self.engine_settings.frame_pacing);
                                ui.close_menu();
                            }
                            if draw_menu_row(
                                ui,
                                MenuIcon::Screenshot,
                                Color32::from_rgb(108, 178, 242),
                                "Cattura Screenshot Viewport",
                                Some("PNG"),
                                "Cattura il prossimo frame in screenshots/viewport.png",
                            ) {
                                if let Some(r) = self.renderer.as_mut() {
                                    match r.request_screenshot_png(&self.ctx, Path::new("screenshots/viewport.png")) {
                                        Ok(()) => self.show_toast("Screenshot in coda per screenshots/viewport.png"),
                                        Err(e) => self.ctx.logger.error("Screenshot", format!("Failed: {}", e)),
                                    }
                                }
                                ui.close_menu();
                            }

                            draw_dropdown_section(ui, "SESSIONE", Color32::from_rgb(228, 86, 86));
                            if draw_menu_row(
                                ui,
                                MenuIcon::Exit,
                                Color32::from_rgb(228, 86, 86),
                                "Esci dall'Editor",
                                None,
                                "Chiudi RedDragonEngine (chiede conferma se ci sono modifiche non salvate)",
                            ) {
                                if self.project_dirty {
                                    self.show_exit_save_dialog = true;
                                } else {
                                    self.confirmed_exit = true;
                                }
                                ui.close_menu();
                            }
                        });
                        ui.menu_button("Edit", |ui| {
                            configure_dropdown_ui(ui, 275.0, 300.0);
                            draw_dropdown_banner(
                                ui,
                                "Modifica & Azioni Scena",
                                "Cronologia universale, trasformazioni e preferenze",
                                Color32::from_rgb(76, 156, 246),
                            );

                            draw_dropdown_section(ui, "CRONOLOGIA", Color32::from_rgb(76, 156, 246));
                            if draw_menu_row(
                                ui,
                                MenuIcon::Undo,
                                Color32::from_rgb(76, 156, 246),
                                "Annulla Ultima Azione",
                                Some("Ctrl+Z"),
                                "Annulla l'ultima modifica nell'editor attivo",
                            ) {
                                self.perform_undo();
                                ui.close_menu();
                            }
                            if draw_menu_row(
                                ui,
                                MenuIcon::Redo,
                                Color32::from_rgb(76, 156, 246),
                                "Ripeti Azione",
                                Some("Ctrl+Y"),
                                "Ripristina l'azione appena annullata",
                            ) {
                                self.perform_redo();
                                ui.close_menu();
                            }

                            draw_dropdown_section(ui, "OGGETTO SELEZIONATO", Color32::from_rgb(236, 162, 62));
                            if draw_menu_row(
                                ui,
                                MenuIcon::Duplicate,
                                Color32::from_rgb(68, 192, 218),
                                "Duplica Oggetto",
                                Some("Ctrl+D"),
                                "Crea una copia dell'oggetto selezionato accanto all'originale",
                            ) {
                                if let Some(id) = self.selected_entity {
                                    self.ctx.undo.write().push_snapshot(&self.ctx.world.read());
                                    let new_id = crate::viewport_helpers::duplicate_entity(&mut self.ctx.world.write(), id);
                                    if let Some(nid) = new_id {
                                        self.selected_entity = Some(nid);
                                    }
                                }
                                ui.close_menu();
                            }
                            if draw_menu_row(
                                ui,
                                MenuIcon::Focus,
                                Color32::from_rgb(236, 174, 62),
                                "Inquadra nella Viewport",
                                Some("F"),
                                "Centra la telecamera 3D sull'oggetto selezionato",
                            ) {
                                if let Some(id) = self.selected_entity {
                                    crate::viewport_helpers::focus_camera_on_entity(&mut self.camera, &self.ctx.world.read(), id);
                                }
                                ui.close_menu();
                            }
                            if draw_menu_row(
                                ui,
                                MenuIcon::SnapFloor,
                                Color32::from_rgb(76, 202, 134),
                                "Appoggia al Suolo",
                                Some("Fine"),
                                "Adagia la base dell'oggetto sulla superficie sottostante",
                            ) {
                                if let Some(id) = self.selected_entity {
                                    self.ctx.undo.write().push_snapshot(&self.ctx.world.read());
                                    let meshes = self.ctx.asset_registry.read();
                                    let _ = crate::viewport_helpers::snap_entity_to_floor(&mut self.ctx.world.write(), &meshes, id);
                                }
                                ui.close_menu();
                            }
                            if draw_menu_row(
                                ui,
                                MenuIcon::Delete,
                                Color32::from_rgb(232, 86, 86),
                                "Elimina Oggetto Selezionato",
                                Some("Canc"),
                                "Rimuovi l'oggetto selezionato dalla scena",
                            ) {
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

                            draw_dropdown_section(ui, "CONFIGURAZIONE", Color32::from_rgb(148, 168, 198));
                            if draw_menu_row(
                                ui,
                                MenuIcon::Settings,
                                Color32::from_rgb(148, 168, 198),
                                "Impostazioni Progetto & Motore...",
                                None,
                                "Apri configurazione qualità grafica, controlli, camera e fisica",
                            ) {
                                self.show_engine_settings_window = true;
                                ui.close_menu();
                            }
                        });
                        ui.menu_button("Window", |ui| {
                            configure_dropdown_ui(ui, 285.0, 315.0);
                            draw_dropdown_banner(
                                ui,
                                "Finestre & Pannelli Interfaccia",
                                "Mostra, nascondi o sgancia i pannelli dell'editor",
                                Color32::from_rgb(92, 168, 248),
                            );

                            draw_dropdown_section(ui, "PANNELLI PRINCIPALI", Color32::from_rgb(56, 152, 246));
                            let _ = draw_menu_toggle(ui, &mut self.show_place_actors, Color32::from_rgb(56, 152, 246), "Place Actors (Catalogo Oggetti)", None);
                            let _ = draw_menu_toggle(ui, &mut self.show_outliner, Color32::from_rgb(56, 152, 246), "Outliner (Gerarchia Scena)", None);
                            let _ = draw_menu_toggle(ui, &mut self.show_details, Color32::from_rgb(56, 152, 246), "Details (Proprietà Oggetto)", None);
                            let _ = draw_menu_toggle(ui, &mut self.show_bottom_drawer, Color32::from_rgb(232, 178, 66), "Content Browser / Drawer", Some("Ctrl+Spazio"));

                            draw_dropdown_section(ui, "CONSOLE & DIAGNOSTICA", Color32::from_rgb(76, 198, 134));
                            let mut show_outlog = ui_ctx.data(|d| d.get_temp::<bool>(egui::Id::new("win_output_log")).unwrap_or(false));
                            let mut show_prof = ui_ctx.data(|d| d.get_temp::<bool>(egui::Id::new("win_profiler")).unwrap_or(false));
                            let mut show_ai_mcp = ui_ctx.data(|d| d.get_temp::<bool>(egui::Id::new("win_ai_mcp")).unwrap_or(false));
                            if draw_menu_toggle(ui, &mut show_outlog, Color32::from_rgb(76, 198, 134), "Output Log (Console Messaggi)", None) {
                                ui_ctx.data_mut(|d| d.insert_temp(egui::Id::new("win_output_log"), show_outlog));
                            }
                            if draw_menu_toggle(ui, &mut show_prof, Color32::from_rgb(238, 156, 58), "Profiler & Prestazioni GPU/CPU", None) {
                                ui_ctx.data_mut(|d| d.insert_temp(egui::Id::new("win_profiler"), show_prof));
                            }
                            if draw_menu_toggle(ui, &mut show_ai_mcp, Color32::from_rgb(166, 104, 246), "Hub Agenti AI (MCP :7777)", None) {
                                ui_ctx.data_mut(|d| d.insert_temp(egui::Id::new("win_ai_mcp"), show_ai_mcp));
                            }

                            draw_dropdown_section(ui, "FINESTRE FLOTTANTI & OVERLAY", Color32::from_rgb(154, 172, 202));
                            let _ = draw_menu_toggle(ui, &mut self.show_gizmo, Color32::from_rgb(84, 178, 246), "Gizmo di Trasformazione 3D", None);
                            let _ = draw_menu_toggle(ui, &mut self.show_hud_overlay, Color32::from_rgb(228, 112, 156), "Anteprima HUD di Gioco (UMG)", None);
                            let _ = draw_menu_toggle(ui, &mut self.re_fixed_camera_mode, Color32::from_rgb(218, 86, 96), "Telecamere Fisse Survival Horror", None);

                            draw_menu_submenu(
                                ui,
                                MenuIcon::Panel,
                                Color32::from_rgb(132, 162, 212),
                                "Sgancia Pannelli in Finestra...",
                                |ui| {
                                    configure_dropdown_ui(ui, 230.0, 260.0);
                                    draw_dropdown_section(ui, "MODALITÀ FLOTTANTE", Color32::from_rgb(132, 162, 212));
                                    let _ = draw_menu_toggle(ui, &mut self.place_actors_floating, Color32::from_rgb(56, 152, 246), "Sgancia Place Actors", None);
                                    let _ = draw_menu_toggle(ui, &mut self.outliner_floating, Color32::from_rgb(56, 152, 246), "Sgancia Outliner", None);
                                    let _ = draw_menu_toggle(ui, &mut self.details_floating, Color32::from_rgb(56, 152, 246), "Sgancia Details", None);
                                    let _ = draw_menu_toggle(ui, &mut self.content_floating, Color32::from_rgb(56, 152, 246), "Sgancia Content Browser", None);
                                },
                            );

                            if draw_menu_row(
                                ui,
                                MenuIcon::LayoutReset,
                                Color32::from_rgb(86, 168, 242),
                                "Ripristina Layout Predefinito",
                                None,
                                "Riaggancia tutti i pannelli nella disposizione standard UE5",
                            ) {
                                self.apply_layout_preset("default");
                                ui.close_menu();
                            }
                        });
                        ui.menu_button("Tools", |ui| {
                            configure_dropdown_ui(ui, 295.0, 325.0);
                            draw_dropdown_banner(
                                ui,
                                "Strumenti & Editor del Motore",
                                "Logica Blueprint, Materiali, VFX, Audio, IA e Mondo",
                                Color32::from_rgb(68, 168, 250),
                            );

                            draw_dropdown_section(ui, "EDITOR VISUALI & ASSET", Color32::from_rgb(56, 152, 246));
                            if draw_menu_row(ui, MenuIcon::Blueprint, Color32::from_rgb(56, 152, 246), "Blueprint Graph Editor", None, "Apri l'editor a nodi delle classi Blueprint") {
                                self.show_blueprint_window = true;
                                ui.close_menu();
                            }
                            if draw_menu_row(ui, MenuIcon::Material, Color32::from_rgb(66, 196, 106), "Material Editor (Nodi PBR)", None, "Crea e modifica materiali fisici PBR") {
                                self.show_material_editor = !self.show_material_editor;
                                ui.close_menu();
                            }
                            if draw_menu_row(ui, MenuIcon::LabVisual, Color32::from_rgb(86, 214, 178), "DragonGraphics Ultra Studio (Mandato 30)", None, "Material Graph 2.0 WGSL, Atmosphere/Clouds, Phillips FFT Water, Decals, PostProcess & 100M Geometry DAG") {
                                self.dragon_graphics_studio.open = !self.dragon_graphics_studio.open;
                                ui.close_menu();
                            }
                            if draw_menu_row(ui, MenuIcon::Niagara, Color32::from_rgb(242, 146, 52), "Niagara VFX (Sistemi Particellari)", None, "Apri l'editor particellare GPU/CPU") {
                                self.open_editor_tab(crate::app::editor_tabs::EditorTab::NiagaraVfx);
                                ui.close_menu();
                            }
                            if draw_menu_row(ui, MenuIcon::Animation, Color32::from_rgb(234, 136, 56), "Animation Blueprint (AnimBP)", None, "State machine, Blend Space e Montage scheletrici") {
                                self.open_editor_tab(crate::app::editor_tabs::EditorTab::AnimBlueprint);
                                ui.close_menu();
                            }
                            if draw_menu_row(ui, MenuIcon::Audio, Color32::from_rgb(174, 114, 242), "MetaSound & Audio Middleware", None, "Grafo DSP audio procedurale, Sound Cue e Submix") {
                                self.show_metasound_window = true;
                                ui.close_menu();
                            }
                            if draw_menu_row(ui, MenuIcon::UiWidget, Color32::from_rgb(228, 102, 152), "UMG UI / HUD Designer", None, "Disegna interfacce utente, menu e inventari") {
                                self.show_ui_designer_window = !self.show_ui_designer_window;
                                self.show_hud_overlay = true;
                                ui.close_menu();
                            }
                            if draw_menu_row(ui, MenuIcon::Sequencer, Color32::from_rgb(236, 108, 92), "Sequencer (Timeline & Cutscene)", None, "Regia camere e animazioni cinematografiche") {
                                self.show_sequencer_window = !self.show_sequencer_window;
                                ui.close_menu();
                            }

                            draw_dropdown_section(ui, "IA, MONDO & LIVELLI", Color32::from_rgb(156, 102, 246));
                            if draw_menu_row(ui, MenuIcon::AiBrain, Color32::from_rgb(156, 102, 246), "Behavior Tree (IA Nemici)", None, "Alberi comportamentali per pattuglia, inseguimento e attacco") {
                                self.show_bt_window = true;
                                ui.close_menu();
                            }
                            if draw_menu_row(ui, MenuIcon::World, Color32::from_rgb(68, 194, 134), "NavMesh AI & Level Streaming", None, "Navigazione IA e caricamento dinamico aree") {
                                self.show_navmesh_window = !self.show_navmesh_window;
                                ui.close_menu();
                            }
                            let tiled_nav_label = if self.show_tiled_navmesh_window {
                                "✓ Tiled NavMesh Inspector"
                            } else {
                                "Tiled NavMesh Inspector"
                            };
                            if draw_menu_row(ui, MenuIcon::World, Color32::from_rgb(86, 178, 224), tiled_nav_label, None, "Ispeziona, ricostruisci e gestisci le tile della NavMesh incrementale") {
                                self.show_tiled_navmesh_window = !self.show_tiled_navmesh_window;
                                ui.close_menu();
                            }
                            let ei_dbg_label = if self.show_enhanced_input_debugger {
                                "✓ Enhanced Input Debugger (Live)"
                            } else {
                                "Enhanced Input Debugger (Live)"
                            };
                            if draw_menu_row(ui, MenuIcon::Blueprint, Color32::from_rgb(72, 166, 232), ei_dbg_label, None, "Monitor live di Input Actions, Mapping Contexts, priorità e Rebinding runtime") {
                                self.show_enhanced_input_debugger = !self.show_enhanced_input_debugger;
                                ui.close_menu();
                            }
                            if draw_menu_row(ui, MenuIcon::LevelMap, Color32::from_rgb(236, 152, 52), "Livelli & Persistenza Salvataggi", None, "Gestione streaming mappe e stato persistente") {
                                self.show_persistence_window = !self.show_persistence_window;
                                ui.close_menu();
                            }
                            if draw_menu_row(ui, MenuIcon::World, Color32::from_rgb(84, 184, 118), "Urban World Editor", None, "Generazione quartieri, strade ed edifici procedurali") {
                                self.urban_world_editor.open = !self.urban_world_editor.open;
                                ui.close_menu();
                            }
                            draw_menu_submenu(
                                ui,
                                MenuIcon::World,
                                Color32::from_rgb(74, 188, 102),
                                "Demo Paesaggi (World Demos)",
                                |ui| {
                                    configure_dropdown_ui(ui, 235.0, 275.0);
                                    draw_dropdown_section(ui, " AMBIENTI TERRENO PRONTI", Color32::from_rgb(74, 188, 102));
                                    for kind in engine_world::landscape_demos::LandscapeDemoKind::all() {
                                        if draw_menu_row(
                                            ui,
                                            MenuIcon::World,
                                            Color32::from_rgb(74, 188, 102),
                                            kind.display_name(),
                                            None,
                                            "Genera questo scenario paesaggistico nella scena",
                                        ) {
                                            let msg = engine_world::landscape_demos::spawn_landscape_demo_into_world(kind, &self.ctx);
                                            self.ctx.logger.info("Landscape", msg.clone());
                                            self.show_toast(msg);
                                            ui.close_menu();
                                        }
                                    }
                                },
                            );

                            draw_dropdown_section(ui, "GAMEPLAY & SIMULAZIONE", Color32::from_rgb(76, 196, 214));
                            draw_menu_submenu(
                                ui,
                                MenuIcon::Combat,
                                Color32::from_rgb(232, 128, 68),
                                "Sistemi Gameplay Specializzati",
                                |ui| {
                                    configure_dropdown_ui(ui, 250.0, 290.0);
                                    draw_dropdown_section(ui, "MODULI GAMEPLAY", Color32::from_rgb(232, 128, 68));
                                    if draw_menu_row(ui, MenuIcon::LabPhysics, Color32::from_rgb(76, 196, 214), "Laboratorio Fisica & Forze", None, "Test corpi rigidi, impulsi e vincoli Rapier3D") {
                                        self.show_physics_window = !self.show_physics_window;
                                        ui.close_menu();
                                    }
                                    if draw_menu_row(ui, MenuIcon::Combat, Color32::from_rgb(232, 98, 76), "Combattimento, Combo & Rig PBR", None, "Configura hitbox, combo melee e materiali personaggio") {
                                        self.combat_editor.open = !self.combat_editor.open;
                                        ui.close_menu();
                                    }
                                    if draw_menu_row(ui, MenuIcon::Animation, Color32::from_rgb(234, 146, 56), "Animazioni & Rigging Scheletrico", None, "Ispeziona ossa, pose e clip FBX") {
                                        self.show_anim_window = !self.show_anim_window;
                                        ui.close_menu();
                                    }
                                    if draw_menu_row(ui, MenuIcon::Animation, Color32::from_rgb(72, 212, 255), "Character, Locomotion & IK Debugger", Some("F8"), "Profili movimento, AnimGraph, Foot/Hand IK, Ragdoll e Gizmo 3D") {
                                        self.character_debug.show_window = !self.character_debug.show_window;
                                        if self.character_debug.show_window {
                                            self.character_debug.overlay_enabled = true;
                                        }
                                        ui.close_menu();
                                    }
                                    if draw_menu_row(ui, MenuIcon::Blueprint, Color32::from_rgb(112, 184, 246), "Unified Multi-Domain Graph Studio", None, "Dialogue, Quest, PCG, Terrain, GAS, VFX, Audio, AnimGraph") {
                                        self.unified_graph.show_window = !self.unified_graph.show_window;
                                        ui.close_menu();
                                    }
                                    if draw_menu_row(ui, MenuIcon::Settings, Color32::from_rgb(138, 212, 152), "Asset Registry, Redirectors & Audit", None, "Dipendenze persistenti, duplicati, file mancanti e batch move") {
                                        self.pro_editor.show_asset_governance = !self.pro_editor.show_asset_governance;
                                        ui.close_menu();
                                    }
                                    if draw_menu_row(ui, MenuIcon::Gauge, Color32::from_rgb(246, 198, 72), "Command Palette & Ricerca Globale", Some("Ctrl+P"), "Cerca entità, asset e comandi dell'editor") {
                                        self.pro_editor.show_command_palette = true;
                                        ui.close_menu();
                                    }
                                    if draw_menu_row(ui, MenuIcon::Settings, Color32::from_rgb(176, 188, 210), "Scorciatoie & Keymap Editor", None, "Personalizza le scorciatoie da tastiera dell'editor") {
                                        self.pro_editor.show_keymap_window = !self.pro_editor.show_keymap_window;
                                        ui.close_menu();
                                    }
                                    if draw_menu_row(ui, MenuIcon::Vehicle, Color32::from_rgb(86, 174, 238), "Veicoli & Banco di Prova", None, "Sospensioni, ruote e telemetria veicoli") {
                                        self.vehicle_editor.open = !self.vehicle_editor.open;
                                        ui.close_menu();
                                    }
                                    if draw_menu_row(ui, MenuIcon::Quest, Color32::from_rgb(238, 184, 58), "Missioni & Obiettivi (Quests)", None, "Editor missioni, step e ricompense") {
                                        self.show_quests_window = !self.show_quests_window;
                                        ui.close_menu();
                                    }
                                    if draw_menu_row(ui, MenuIcon::Dialogue, Color32::from_rgb(112, 196, 162), "Dialoghi & Visual Graph Editor", None, "Editor visuale a nodi, condizioni e step debugger") {
                                        self.show_dialogue_window = !self.show_dialogue_window;
                                        ui.close_menu();
                                    }
                                    if draw_menu_row(ui, MenuIcon::Settings, Color32::from_rgb(86, 214, 246), "DragonNPC & Targeting Studio", None, "Authoring NPC, fazioni, patrol NavMesh e profili lock-on/GAS") {
                                        self.open_editor_tab(crate::app::editor_tabs::EditorTab::NpcAndTargetingEditor);
                                        ui.close_menu();
                                    }
                                    if draw_menu_row(ui, MenuIcon::Blueprint, Color32::from_rgb(198, 128, 255), "✨ Dragon Creation Wizards (Zero-Rust)...", None, "Procedure guidate per NPC, Dialoghi, Missioni, Interazioni, Abilità, UI e HUD") {
                                        self.creation_wizards.open = true;
                                        ui.close_menu();
                                    }
                                },
                            );

                            draw_dropdown_section(ui, "ESTENSIONI MOTORE", Color32::from_rgb(66, 202, 128));
                            if draw_menu_row(
                                ui,
                                MenuIcon::Plugins,
                                Color32::from_rgb(66, 202, 128),
                                "Gestione Plugin (Plugins Manager)...",
                                None,
                                "Attiva, disattiva o genera nuovi plugin modulari Rust",
                            ) {
                                self.show_plugins_window = true;
                                ui.close_menu();
                            }
                            if draw_menu_row(
                                ui,
                                MenuIcon::Niagara,
                                Color32::from_rgb(245, 132, 48),
                                "DragonVault — Content Library...",
                                None,
                                "Esplora, valida e istanzia VFX, Skill, Materiali e Pack (Offline-First)",
                            ) {
                                self.show_dragonvault_window = true;
                                ui.close_menu();
                            }
                        });
                        ui.menu_button("Build", |ui| {
                            configure_dropdown_ui(ui, 270.0, 300.0);
                            draw_dropdown_banner(
                                ui,
                                "Compilazione & Generazione Scena",
                                "Aggiorna logica Blueprint, collisioni e dati GIS",
                                Color32::from_rgb(236, 162, 56),
                            );

                            draw_dropdown_section(ui, "LOGICA & FISICA", Color32::from_rgb(56, 162, 246));
                            if draw_menu_row(
                                ui,
                                MenuIcon::Blueprint,
                                Color32::from_rgb(56, 162, 246),
                                "Compila Tutti i Blueprint",
                                None,
                                "Ricompila e verifica tutti i grafi Blueprint del progetto",
                            ) {
                                let count = {
                                    let mut lib = self.blueprints.write();
                                    for g in lib.graphs.values_mut() {
                                        g.compile();
                                    }
                                    lib.graphs.len()
                                };
                                self.show_toast(format!("✓ Compilati {} Blueprint con successo", count));
                                ui.close_menu();
                            }
                            if draw_menu_row(
                                ui,
                                MenuIcon::LabPhysics,
                                Color32::from_rgb(76, 198, 212),
                                "Rigenera Cache Collisioni Scena",
                                None,
                                "Aggiorna i volumi di collisione fisici di tutti gli oggetti 3D",
                            ) {
                                self.invalidate_collision_cache();
                                self.show_toast("✓ Cache collisioni 3D rigenerata");
                                ui.close_menu();
                            }

                            draw_dropdown_section(ui, "GENERAZIONE MONDO", Color32::from_rgb(76, 198, 118));
                            if draw_menu_row(
                                ui,
                                MenuIcon::World,
                                Color32::from_rgb(76, 198, 118),
                                "Genera Città GeoJSON (Palermo 3D)",
                                None,
                                "Importa edifici ed estrusioni 3D reali da dati cartografici GeoJSON",
                            ) {
                                self.ctx.undo.write().push_snapshot(&self.ctx.world.read());
                                let _ = import_geojson_city(&sample_palermo_geojson(), GeoOrigin::palermo(), 0.35, &self.ctx);
                                self.show_toast("✓ Città GeoJSON generata nella scena");
                                ui.close_menu();
                            }
                        });
                        ui.menu_button("Platforms", |ui| {
                            configure_dropdown_ui(ui, 275.0, 305.0);
                            draw_dropdown_banner(
                                ui,
                                "Piattaforme & Distribuzione",
                                "Target nativo: Windows x64 · Vulkan 1.3",
                                Color32::from_rgb(76, 206, 134),
                            );

                            draw_dropdown_section(ui, "WINDOWS DESKTOP (X64)", Color32::from_rgb(76, 206, 134));
                            if draw_menu_row(
                                ui,
                                MenuIcon::ExportExe,
                                Color32::from_rgb(76, 206, 134),
                                "Esporta Gioco Standalone (.exe)...",
                                None,
                                "Crea pacchetto eseguibile Windows completo con asset e shader Vulkan",
                            ) {
                                let proj = self.project_name.clone();
                                let pdir = self.current_project.project_dir();
                                self.export_dialog.open_for_project(&proj, &pdir, &self.engine_settings.frame_pacing);
                                ui.close_menu();
                            }
                            if draw_menu_row(
                                ui,
                                MenuIcon::FolderOpen,
                                theme::UE5_FOLDER_GOLD,
                                "Apri Cartella Progetto in Esplora File",
                                None,
                                "Apri la directory del progetto corrente in Windows Explorer",
                            ) {
                                let pdir = self.current_project.project_dir();
                                let _ = std::fs::create_dir_all(&pdir);
                                let _ = std::process::Command::new("explorer").arg(pdir).spawn();
                                ui.close_menu();
                            }
                            if draw_menu_row(
                                ui,
                                MenuIcon::Settings,
                                Color32::from_rgb(138, 168, 206),
                                "Profilo Qualità & Rendering...",
                                None,
                                "Configura preset grafico e opzioni di avvio del gioco",
                            ) {
                                self.show_engine_settings_window = true;
                                ui.close_menu();
                            }
                        });
                        ui.menu_button("Select", |ui| {
                            configure_dropdown_ui(ui, 265.0, 295.0);
                            draw_dropdown_banner(
                                ui,
                                "Selezione Rapida Scena",
                                "Trova e inquadra subito gli oggetti principali",
                                Color32::from_rgb(84, 174, 248),
                            );

                            draw_dropdown_section(ui, "AZIONI SELEZIONE", Color32::from_rgb(84, 174, 248));
                            if draw_menu_row(
                                ui,
                                MenuIcon::ClearSelect,
                                Color32::from_rgb(174, 182, 198),
                                "Deseleziona Tutto",
                                Some("Esc"),
                                "Rimuovi la selezione corrente nella Viewport",
                            ) {
                                self.selected_entity = None;
                                ui.close_menu();
                            }
                            if draw_menu_row(
                                ui,
                                MenuIcon::Focus,
                                Color32::from_rgb(238, 176, 62),
                                "Inquadra Oggetto Selezionato",
                                Some("F"),
                                "Porta la visuale 3D sull'oggetto attivo",
                            ) {
                                if let Some(id) = self.selected_entity {
                                    crate::viewport_helpers::focus_camera_on_entity(&mut self.camera, &self.ctx.world.read(), id);
                                }
                                ui.close_menu();
                            }

                            draw_dropdown_section(ui, "SELEZIONA PER RUOLO", Color32::from_rgb(76, 204, 128));
                            if draw_menu_row(
                                ui,
                                MenuIcon::ActorStart,
                                theme::UE5_PLAY_GREEN,
                                "Punto di Partenza (PlayerStart)",
                                None,
                                "Seleziona e inquadra il PlayerStart del livello",
                            ) {
                                let found = self
                                    .ctx
                                    .world
                                    .read()
                                    .entities
                                    .values()
                                    .find(|e| e.class_name == "PlayerStart" || e.tags.contains("PlayerStart"))
                                    .map(|e| e.id);
                                if let Some(id) = found {
                                    self.selected_entity = Some(id);
                                    crate::viewport_helpers::focus_camera_on_entity(&mut self.camera, &self.ctx.world.read(), id);
                                }
                                ui.close_menu();
                            }
                            if draw_menu_row(
                                ui,
                                MenuIcon::ActorLight,
                                Color32::from_rgb(245, 202, 72),
                                "Luce Solare Principale (Directional)",
                                None,
                                "Seleziona l'attore luce direzionale della scena",
                            ) {
                                let found = self
                                    .ctx
                                    .world
                                    .read()
                                    .entities
                                    .values()
                                    .find(|e| {
                                        e.light
                                            .as_ref()
                                            .is_some_and(|l| matches!(l.kind, engine_core::world::LightKind::Directional))
                                    })
                                    .map(|e| e.id);
                                if let Some(id) = found {
                                    self.selected_entity = Some(id);
                                }
                                ui.close_menu();
                            }
                        });
                        ui.menu_button("Actor", |ui| {
                            configure_dropdown_ui(ui, 275.0, 305.0);
                            draw_dropdown_banner(
                                ui,
                                "Attori & Oggetti 3D",
                                "Inserisci rapidamente oggetti e luci nella scena",
                                Color32::from_rgb(94, 168, 246),
                            );

                            draw_dropdown_section(ui, "OGGETTI 3D & GAMEPLAY", Color32::from_rgb(94, 168, 246));
                            if draw_menu_row(ui, MenuIcon::ActorCube, Color32::from_rgb(198, 208, 224), "Crea Cubo 3D (Static Mesh)", None, "Aggiungi un cubo PBR nella scena") {
                                self.spawn_actor("SM_Cube", "cube", "plastic", Vec3::new(0.0, 1.0, 2.0), "StaticMesh");
                                ui.close_menu();
                            }
                            if draw_menu_row(ui, MenuIcon::ActorSphere, theme::UE5_ASSET_MESH, "Crea Sfera Metallizzata", None, "Aggiungi una sfera PBR nella scena") {
                                self.spawn_actor("SM_Sphere", "sphere", "metal", Vec3::new(1.5, 1.0, 2.0), "StaticMesh");
                                ui.close_menu();
                            }
                            if draw_menu_row(ui, MenuIcon::ActorStart, theme::UE5_PLAY_GREEN, "Crea Punto di Partenza (PlayerStart)", None, "Posiziona il punto di ingresso del giocatore in PIE") {
                                let id = self.spawn_player_start(Vec3::new(0.0, 0.0, 1.5), Quat::IDENTITY);
                                self.selected_entity = Some(id);
                                ui.close_menu();
                            }
                            if draw_menu_row(ui, MenuIcon::ActorTrigger, Color32::from_rgb(168, 114, 246), "Crea Zona Trigger", None, "Aggiungi un volume di attivazione eventi") {
                                let n = self.ctx.world.read().entities.len() + 1;
                                self.spawn_actor(&format!("TriggerVolume_{}", n), "cube", "plastic", Vec3::new(0.0, 1.0, 2.0), "TriggerVolume");
                                ui.close_menu();
                            }

                            draw_dropdown_section(ui, "ILLUMINAZIONE DINAMICA", Color32::from_rgb(246, 196, 68));
                            if draw_menu_row(ui, MenuIcon::ActorLight, Color32::from_rgb(248, 194, 68), "Crea Luce Puntiforme (Point Light)", None, "Aggiungi una lampada omnidirezionale") {
                                let n = self.ctx.world.read().entities.len() + 1;
                                let id = self.spawn_light_actor(
                                    &format!("PointLight_{}", n),
                                    Vec3::new(0.0, 2.4, 1.5),
                                    Quat::IDENTITY,
                                    LightComponent::point([1.0, 0.88, 0.68], 4.5, 10.0),
                                );
                                self.selected_entity = Some(id);
                                ui.close_menu();
                            }
                            if draw_menu_row(ui, MenuIcon::ActorSpot, Color32::from_rgb(246, 174, 78), "Crea Faretto (Spot Light)", None, "Aggiungi un cono di luce direzionale con ombre") {
                                let n = self.ctx.world.read().entities.len() + 1;
                                let rot = Quat::from_rotation_x(-std::f32::consts::FRAC_PI_3);
                                let id = self.spawn_light_actor(
                                    &format!("SpotLight_{}", n),
                                    Vec3::new(0.0, 3.0, 1.5),
                                    rot,
                                    LightComponent::spot([1.0, 0.94, 0.82], 8.0, 14.0, 22.0, 38.0),
                                );
                                self.selected_entity = Some(id);
                                ui.close_menu();
                            }
                        });
                        ui.menu_button("Help", |ui| {
                            configure_dropdown_ui(ui, 310.0, 340.0);
                            draw_dropdown_banner(
                                ui,
                                "Guida Rapida & Scorciatoie",
                                "RedDragonEngine · Pure Rust & Vulkan 1.3",
                                Color32::from_rgb(232, 84, 76),
                            );

                            draw_dropdown_section(ui, "NAVIGAZIONE VIEWPORT 3D", Color32::from_rgb(76, 168, 248));
                            egui::Frame::none()
                                .fill(Color32::from_rgb(24, 27, 34))
                                .stroke(Stroke::new(1.0_f32, Color32::from_rgb(46, 52, 64)))
                                .rounding(Rounding::same(5.0))
                                .inner_margin(egui::Margin::same(8.0))
                                .show(ui, |ui| {
                                    egui::Grid::new("help_shortcuts_grid")
                                        .num_columns(2)
                                        .spacing([14.0, 4.0])
                                        .show(ui, |ui| {
                                            for (action, keys) in [
                                                ("Ruota visuale:", "Tasto Destro + Mouse"),
                                                ("Vola nella scena:", "Tasto Destro + WASD / Q / E"),
                                                ("Sposta visuale (Pan):", "Tasto Centrale + Mouse"),
                                                ("Sposta / Ruota / Scala:", "W  /  E  /  R"),
                                                ("Inquadra oggetto:", "F"),
                                                ("Duplica trascinando:", "Shift o Alt + Gizmo"),
                                                ("Appoggia al suolo:", "Fine (End)"),
                                                ("Annulla / Ripeti:", "Ctrl+Z  /  Ctrl+Y"),
                                                ("Salva progetto:", "Ctrl+S"),
                                                ("Cursore in gioco (PIE):", "Shift+F1  ·  Esc: Stop"),
                                            ] {
                                                ui.label(RichText::new(action).size(11.0).color(Color32::from_gray(168)));
                                                ui.label(RichText::new(keys).size(11.0).strong().color(Color32::WHITE));
                                                ui.end_row();
                                            }
                                        });
                                });
                        });

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.add_space(6.0);
                            ui.label(
                                egui::RichText::new(&self.project_name)
                                    .size(11.0)
                                    .color(egui::Color32::from_rgb(176, 180, 188)),
                            );
                        });
                    });

                    // Row 2: Authentic UE5 Document Tab Strip (ALWAYS visible: Home icon + Orange Mountain Map Tab + Asset Tabs)
                    let mut tab_to_activate: Option<crate::app::editor_tabs::EditorTab> = None;
                    let mut tab_to_close: Option<crate::app::editor_tabs::EditorTab> = None;
                    ui.add_space(1.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        ui.add_space(18.0);
                        // Subtle UE5 Home icon (opens Project Browser)
                        if crate::ue5_panels::draw_ue5_toolbar_icon_btn(
                            ui,
                            crate::ue5_panels::UiIconKind::Home,
                            egui::Color32::from_rgb(156, 160, 168),
                            "Project Browser (Home)",
                        ) {
                            self.project_browser.refresh_existing();
                            self.project_browser.open = true;
                        }
                        ui.add_space(4.0);

                        for tab in &self.open_tabs {
                            let is_active = &self.active_tab == tab;
                            let is_level = matches!(tab, crate::app::editor_tabs::EditorTab::Level);
                            let fill = if is_active {
                                egui::Color32::from_rgb(36, 36, 40)
                            } else {
                                egui::Color32::from_rgb(24, 24, 27)
                            };
                            egui::Frame::none()
                                .fill(fill)
                                .rounding(egui::Rounding { nw: 5.0, ne: 5.0, sw: 0.0, se: 0.0 })
                                .inner_margin(egui::Margin { left: 10.0, right: 12.0, top: 4.0, bottom: 5.0 })
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 6.0;
                                        if is_level {
                                            let (mr, _) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover());
                                            crate::ue5_panels::paint_ui_icon(
                                                ui.painter(),
                                                mr,
                                                crate::ue5_panels::UiIconKind::LevelMap,
                                                egui::Color32::from_rgb(232, 148, 36),
                                            );
                                        }
                                        let raw_title = tab.title(level_name);
                                        let label_txt = if is_level && self.project_dirty {
                                            format!("{}*", raw_title)
                                        } else {
                                            raw_title
                                        };
                                        let rt = if is_active {
                                            egui::RichText::new(label_txt)
                                                .size(11.5)
                                                .color(egui::Color32::from_rgb(236, 238, 242))
                                        } else {
                                            egui::RichText::new(label_txt)
                                                .size(11.5)
                                                .color(egui::Color32::from_rgb(148, 152, 160))
                                        };
                                        if ui.add(egui::Label::new(rt).sense(egui::Sense::click())).clicked() {
                                            tab_to_activate = Some(tab.clone());
                                        }
                                        if tab.is_closable() {
                                            ui.add_space(4.0);
                                            let x_btn = egui::Button::new(
                                                egui::RichText::new("×").size(12.0).color(theme::UE5_TEXT_MUTED),
                                            )
                                            .frame(false)
                                            .min_size(egui::vec2(13.0, 13.0));
                                            if ui.add(x_btn).on_hover_text("Chiudi tab").clicked() {
                                                tab_to_close = Some(tab.clone());
                                            }
                                        } else {
                                            // Match UE5 wide clean level tab proportions
                                            ui.add_space(44.0);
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

                    // Row 3: Authentic Minimalist UE5 Main Level Toolbar (#242428 seamless under active tab)
                    if self.active_tab == crate::app::editor_tabs::EditorTab::Level {
                    let toolbar_icon_col = egui::Color32::from_rgb(196, 200, 208);
                    let div_col = egui::Color32::from_rgb(52, 54, 60);
                    let draw_vsep = |ui: &mut egui::Ui| {
                        let (r, _) = ui.allocate_exact_size(egui::vec2(9.0, 20.0), egui::Sense::hover());
                        ui.painter().line_segment(
                            [egui::pos2(r.center().x, r.top() + 2.0), egui::pos2(r.center().x, r.bottom() - 2.0)],
                            egui::Stroke::new(1.0_f32, div_col),
                        );
                    };

                    egui::Frame::none()
                        .fill(egui::Color32::from_rgb(36, 36, 40))
                        .inner_margin(egui::Margin { left: 6.0, right: 6.0, top: 4.0, bottom: 5.0 })
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;

                                // 1. Save Current Level (Floppy Icon)
                                let (save_col, save_tip) = if self.project_dirty {
                                    (
                                        egui::Color32::from_rgb(245, 192, 68),
                                        "Modifiche non salvate — Clicca o premi Ctrl+S per salvare",
                                    )
                                } else {
                                    (toolbar_icon_col, "Save Current Level & Project (Ctrl+S)")
                                };
                                if crate::ue5_panels::draw_ue5_toolbar_icon_btn(
                                    ui,
                                    crate::ue5_panels::UiIconKind::Save,
                                    save_col,
                                    save_tip,
                                ) {
                                    self.save_current_project();
                                }

                                // 2. Content Browser / Quick Search Icon
                                if crate::ue5_panels::draw_ue5_toolbar_icon_btn(
                                    ui,
                                    crate::ue5_panels::UiIconKind::ContentSearch,
                                    toolbar_icon_col,
                                    "Toggle Content Drawer (Ctrl+Space)",
                                ) {
                                    self.show_bottom_drawer = !self.show_bottom_drawer;
                                }

                                draw_vsep(ui);

                                // 3. UE5 Selection Mode Dark Pill Dropdown (includes Sculpt & Foliage modes!)
                                let mode_lbl = match self.landscape_state.mode {
                                    crate::landscape_tools::LandscapeMode::Sculpt => "Sculpt",
                                    crate::landscape_tools::LandscapeMode::Foliage => "Foliage",
                                    crate::landscape_tools::LandscapeMode::Off => match self.editor_mode {
                                        EditorMode::Select => "Selection Mode",
                                        EditorMode::Landscape => "Landscape Mode",
                                        EditorMode::Blockout => "Blockout Mode",
                                    },
                                };
                                egui::Frame::none()
                                    .fill(egui::Color32::from_rgb(22, 22, 25))
                                    .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(56, 58, 64)))
                                    .rounding(egui::Rounding::same(4.0))
                                    .inner_margin(egui::Margin::symmetric(6.0, 1.0))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 4.0;
                                            let (ir, _) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover());
                                            crate::ue5_panels::paint_ui_icon(
                                                ui.painter(),
                                                ir,
                                                crate::ue5_panels::UiIconKind::SelectionMode,
                                                egui::Color32::from_rgb(228, 230, 236),
                                            );
                                            egui::ComboBox::from_id_salt("ue5_mode_combo")
                                                .selected_text(
                                                    egui::RichText::new(mode_lbl)
                                                        .size(11.0)
                                                        .color(egui::Color32::from_rgb(220, 222, 228)),
                                                )
                                                .width(114.0)
                                                .show_ui(ui, |ui| {
                                                    configure_dropdown_ui(ui, 225.0, 250.0);
                                                    draw_dropdown_section(ui, "MODALITÀ EDITOR", Color32::from_rgb(56, 158, 246));
                                                    let is_sel = self.landscape_state.mode == crate::landscape_tools::LandscapeMode::Off
                                                        && self.editor_mode == EditorMode::Select;
                                                    if draw_menu_row(ui, MenuIcon::Gizmo, Color32::from_rgb(56, 158, 246), "Selection Mode", if is_sel { Some("✓") } else { None }, "Seleziona, sposta, ruota e scala oggetti nella scena") {
                                                        self.editor_mode = EditorMode::Select;
                                                        self.landscape_state.mode = crate::landscape_tools::LandscapeMode::Off;
                                                        ui.close_menu();
                                                    }
                                                    draw_dropdown_section(ui, "TERRENO & NATURA", Color32::from_rgb(76, 198, 118));
                                                    let is_sculpt = self.landscape_state.mode == crate::landscape_tools::LandscapeMode::Sculpt;
                                                    if draw_menu_row(ui, MenuIcon::LevelMap, Color32::from_rgb(236, 154, 52), "Sculpt (Scolpisci)", if is_sculpt { Some("✓") } else { None }, "Modella rilievi e vallate sul terreno") {
                                                        self.editor_mode = EditorMode::Select;
                                                        self.landscape_state.mode = crate::landscape_tools::LandscapeMode::Sculpt;
                                                        ui.close_menu();
                                                    }
                                                    let is_foliage = self.landscape_state.mode == crate::landscape_tools::LandscapeMode::Foliage;
                                                    if draw_menu_row(ui, MenuIcon::World, Color32::from_rgb(76, 198, 118), "Foliage (Vegetazione)", if is_foliage { Some("✓") } else { None }, "Dipingi alberi, erba e rocce istanziate") {
                                                        self.editor_mode = EditorMode::Select;
                                                        self.landscape_state.mode = crate::landscape_tools::LandscapeMode::Foliage;
                                                        ui.close_menu();
                                                    }
                                                    let is_land = self.landscape_state.mode == crate::landscape_tools::LandscapeMode::Off
                                                        && self.editor_mode == EditorMode::Landscape;
                                                    if draw_menu_row(ui, MenuIcon::LevelMap, Color32::from_rgb(86, 184, 154), "Landscape Mode", if is_land { Some("✓") } else { None }, "Gestione griglia terreno") {
                                                        self.editor_mode = EditorMode::Landscape;
                                                        self.landscape_state.mode = crate::landscape_tools::LandscapeMode::Off;
                                                        ui.close_menu();
                                                    }
                                                    draw_dropdown_section(ui, "PROTOTIPAZIONE", Color32::from_rgb(174, 182, 198));
                                                    let is_blk = self.landscape_state.mode == crate::landscape_tools::LandscapeMode::Off
                                                        && self.editor_mode == EditorMode::Blockout;
                                                    if draw_menu_row(ui, MenuIcon::ActorCube, Color32::from_rgb(174, 182, 198), "Blockout Mode", if is_blk { Some("✓") } else { None }, "Costruzione rapida volumi architettonici") {
                                                        self.editor_mode = EditorMode::Blockout;
                                                        self.landscape_state.mode = crate::landscape_tools::LandscapeMode::Off;
                                                        ui.close_menu();
                                                    }
                                                });
                                        });
                                    });

                                draw_vsep(ui);

                                // 4. Quickly Add to the Project (Cube+ Dropdown)
                                crate::ue5_panels::draw_ue5_toolbar_dropdown(
                                    ui,
                                    "ue5_tb_quick_add",
                                    crate::ue5_panels::UiIconKind::QuickAdd,
                                    egui::Color32::from_rgb(226, 228, 234),
                                    "Aggiungi rapidamente al progetto",
                                    |ui| {
                                        configure_dropdown_ui(ui, 255.0, 285.0);
                                        draw_dropdown_section(ui, "CREA O IMPORTA", Color32::from_rgb(56, 158, 246));
                                        if draw_menu_row(ui, MenuIcon::Blueprint, Color32::from_rgb(56, 158, 246), "Nuova Classe Blueprint...", None, "Scegli una classe padre e crea un nuovo Blueprint") {
                                            let count = self.ctx.classes.read().classes.len();
                                            self.class_picker.open_with_parent("Actor", count);
                                            ui.close_menu();
                                        }
                                        if draw_menu_row(ui, MenuIcon::Import, Color32::from_rgb(68, 184, 232), "Importa Modelli, Texture o Audio...", None, "Importa file 3D, texture o suoni da disco") {
                                            self.import_dialog.open = true;
                                            ui.close_menu();
                                        }
                                        draw_dropdown_section(ui, "OGGETTI BASE IN SCENA", Color32::from_rgb(76, 202, 128));
                                        if draw_menu_row(ui, MenuIcon::ActorCube, Color32::from_rgb(204, 210, 222), "Cubo 3D (Static Mesh)", None, "Inserisci un cubo nella scena") {
                                            self.spawn_actor("SM_Cube", "cube", "plastic", Vec3::new(0.0, 1.0, 0.0), "StaticMesh");
                                            ui.close_menu();
                                        }
                                        if draw_menu_row(ui, MenuIcon::ActorSphere, theme::UE5_ASSET_MESH, "Sfera PBR", None, "Inserisci una sfera metallica") {
                                            self.spawn_actor("SM_Sphere", "sphere", "metal", Vec3::new(0.0, 1.0, 0.0), "StaticMesh");
                                            ui.close_menu();
                                        }
                                        if draw_menu_row(ui, MenuIcon::ActorStart, theme::UE5_PLAY_GREEN, "PlayerStart", None, "Inserisci punto di avvio giocatore") {
                                            let ps = self.spawn_player_start(Vec3::new(0.0, 0.0, 0.0), glam::Quat::IDENTITY);
                                            self.selected_entity = Some(ps);
                                            ui.close_menu();
                                        }
                                    },
                                );

                                // 5. Blueprints Dropdown (Branching Nodes Icon)
                                crate::ue5_panels::draw_ue5_toolbar_dropdown(
                                    ui,
                                    "ue5_tb_blueprints",
                                    crate::ue5_panels::UiIconKind::Blueprints,
                                    toolbar_icon_col,
                                    "Blueprints (Crea / Apri)",
                                    |ui| {
                                        configure_dropdown_ui(ui, 260.0, 295.0);
                                        draw_dropdown_section(ui, "AZIONI BLUEPRINT", Color32::from_rgb(56, 158, 246));
                                        if draw_menu_row(
                                            ui,
                                            MenuIcon::Blueprint,
                                            Color32::from_rgb(245, 168, 48),
                                            "Open Level Blueprint",
                                            None,
                                            "Apri (o crea) il Level Blueprint dedicato al livello corrente (senza Viewport)",
                                        ) {
                                            let lvl = self.ctx.world.read().level_name.clone();
                                            let clean_lvl: String = lvl
                                                .chars()
                                                .filter(|c| c.is_alphanumeric() || *c == '_')
                                                .collect();
                                            let lb_name = if clean_lvl.is_empty() {
                                                "BP_Level_Main".to_string()
                                            } else {
                                                format!("BP_Level_{}", clean_lvl)
                                            };
                                            if !self.blueprints.read().graphs.contains_key(&lb_name) {
                                                let mut g = engine_scripting::BlueprintGraph::new(&lb_name);
                                                g.parent_class = "LevelScriptActor".into();
                                                g.add_node("Event BeginPlay", [48.0, 80.0], engine_scripting::BlueprintNodeKind::EventBeginPlay);
                                                g.add_node("Event Tick", [48.0, 208.0], engine_scripting::BlueprintNodeKind::EventTick);
                                                g.compile();
                                                self.blueprints.write().insert(g);
                                            }
                                            self.open_editor_tab(crate::app::editor_tabs::EditorTab::Blueprint(lb_name));
                                            ui.close_menu();
                                        }
                                        if draw_menu_row(ui, MenuIcon::Blueprint, Color32::from_rgb(56, 158, 246), "Nuova Classe Blueprint...", None, "Crea un nuovo Blueprint nel progetto") {
                                            let count = self.ctx.classes.read().classes.len();
                                            self.class_picker.open_with_parent("Actor", count);
                                            ui.close_menu();
                                        }
                                        draw_dropdown_section(ui, "BLUEPRINT DEL PROGETTO", Color32::from_rgb(92, 178, 250));
                                        let mut names: Vec<String> = self.blueprints.read().graphs.keys().cloned().collect();
                                        names.sort();
                                        for bn in names.into_iter().take(12) {
                                            let col = crate::ue5_panels::blueprint_class_accent(&bn);
                                            if draw_menu_row(ui, MenuIcon::Blueprint, col, &bn, None, "Apri nel Blueprint Editor") {
                                                self.open_editor_tab(crate::app::editor_tabs::EditorTab::Blueprint(bn));
                                                ui.close_menu();
                                            }
                                        }
                                    },
                                );

                                // 6. Cinematics Dropdown (Clapperboard Icon)
                                crate::ue5_panels::draw_ue5_toolbar_dropdown(
                                    ui,
                                    "ue5_tb_cinematics",
                                    crate::ue5_panels::UiIconKind::Cinematics,
                                    toolbar_icon_col,
                                    "Cinematiche & VFX",
                                    |ui| {
                                        configure_dropdown_ui(ui, 245.0, 275.0);
                                        draw_dropdown_section(ui, "REGIA & EFFETTI", Color32::from_rgb(238, 128, 68));
                                        if draw_menu_row(ui, MenuIcon::Sequencer, Color32::from_rgb(236, 108, 92), "Sequencer / Cutscene", None, "Apri la timeline cinematografica") {
                                            self.show_sequencer_window = !self.show_sequencer_window;
                                            ui.close_menu();
                                        }
                                        if draw_menu_row(ui, MenuIcon::Niagara, Color32::from_rgb(242, 146, 52), "Niagara VFX Editor", None, "Apri l'editor di effetti particellari") {
                                            self.open_editor_tab(crate::app::editor_tabs::EditorTab::NiagaraVfx);
                                            ui.close_menu();
                                        }
                                    },
                                );

                                draw_vsep(ui);

                                // 7. Authentic Unreal Engine 5 Play / Pause / Stop / Options Transport Pill
                                egui::Frame::none()
                                    .fill(egui::Color32::from_rgb(46, 46, 52))
                                    .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(64, 66, 74)))
                                    .rounding(egui::Rounding::same(5.0))
                                    .inner_margin(egui::Margin::symmetric(4.0, 2.0))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 2.0;
                                            // Play (PIE) green triangle
                                            let (play_rect, play_resp) = ui.allocate_exact_size(egui::vec2(24.0, 20.0), egui::Sense::click());
                                            let play_bg = if self.pie_active && self.playing {
                                                egui::Color32::from_rgb(30, 82, 46)
                                            } else if play_resp.hovered() {
                                                egui::Color32::from_rgb(62, 64, 72)
                                            } else {
                                                egui::Color32::TRANSPARENT
                                            };
                                            ui.painter().rect_filled(play_rect, 3.0, play_bg);
                                            let pc = play_rect.center();
                                            let tri = vec![
                                                egui::pos2(pc.x - 4.0, pc.y - 5.5),
                                                egui::pos2(pc.x + 6.0, pc.y),
                                                egui::pos2(pc.x - 4.0, pc.y + 5.5),
                                            ];
                                            ui.painter().add(egui::Shape::convex_polygon(
                                                tri,
                                                if self.pie_active && self.playing {
                                                    egui::Color32::from_rgb(106, 236, 134)
                                                } else {
                                                    egui::Color32::from_rgb(122, 204, 76)
                                                },
                                                egui::Stroke::NONE,
                                            ));
                                            if play_resp
                                                .on_hover_text("Play in Viewport (PIE) — WASD + Mouse Look | Shift+F1: Cursor | Esc: Stop")
                                                .clicked()
                                            {
                                                if !self.pie_active {
                                                    self.pie_active = true;
                                                    self.show_hud_overlay = true;
                                                    self.set_pie_mouse_capture(true);
                                                    self.playing = true;
                                                    self.enter_pie_at_player_start();
                                                    self.status_toast = Some((
                                                        "▶ Play-In-Editor | Shift+F1: Cursore | Esc: Esci".into(),
                                                        Instant::now(),
                                                    ));
                                                    self.ctx.logger.info("PIE", "Entered Play-In-Editor");
                                                } else {
                                                    self.playing = true;
                                                }
                                            }

                                            // Pause two-bar button
                                            let (pause_rect, pause_resp) = ui.allocate_exact_size(egui::vec2(22.0, 20.0), egui::Sense::click());
                                            let pause_active = self.pie_active && !self.playing;
                                            let pause_bg = if pause_active {
                                                egui::Color32::from_rgb(66, 54, 28)
                                            } else if pause_resp.hovered() {
                                                egui::Color32::from_rgb(62, 64, 72)
                                            } else {
                                                egui::Color32::TRANSPARENT
                                            };
                                            ui.painter().rect_filled(pause_rect, 3.0, pause_bg);
                                            let psc = pause_rect.center();
                                            let bar_col = if pause_active {
                                                egui::Color32::from_rgb(248, 202, 76)
                                            } else {
                                                egui::Color32::from_rgb(156, 160, 168)
                                            };
                                            ui.painter().rect_filled(egui::Rect::from_center_size(psc + egui::vec2(-2.8, 0.0), egui::vec2(2.6, 10.0)), 1.0, bar_col);
                                            ui.painter().rect_filled(egui::Rect::from_center_size(psc + egui::vec2(2.8, 0.0), egui::vec2(2.6, 10.0)), 1.0, bar_col);
                                            if pause_resp.on_hover_text("Pause / Resume Simulation").clicked() {
                                                self.playing = !self.playing;
                                            }

                                            // Single-Step button (`WS85`: advances 1 fixed frame when paused)
                                            let (step_rect, step_resp) = ui.allocate_exact_size(egui::vec2(22.0, 20.0), egui::Sense::click());
                                            let step_enabled = self.pie_active && !self.playing;
                                            let step_bg = if step_resp.hovered() && step_enabled {
                                                egui::Color32::from_rgb(56, 68, 86)
                                            } else {
                                                egui::Color32::TRANSPARENT
                                            };
                                            ui.painter().rect_filled(step_rect, 3.0, step_bg);
                                            let stc = step_rect.center();
                                            let st_col = if step_enabled {
                                                egui::Color32::from_rgb(112, 214, 255)
                                            } else {
                                                egui::Color32::from_rgb(108, 112, 120)
                                            };
                                            ui.painter().add(egui::Shape::convex_polygon(
                                                vec![
                                                    egui::pos2(stc.x - 4.5, stc.y - 4.5),
                                                    egui::pos2(stc.x + 2.0, stc.y),
                                                    egui::pos2(stc.x - 4.5, stc.y + 4.5),
                                                ],
                                                st_col,
                                                egui::Stroke::NONE,
                                            ));
                                            ui.painter().rect_filled(
                                                egui::Rect::from_center_size(stc + egui::vec2(4.2, 0.0), egui::vec2(2.2, 9.0)),
                                                0.8,
                                                st_col,
                                            );
                                            if step_resp.on_hover_text("Single Step (1/60s frame while Paused)").clicked() && step_enabled {
                                                self.pie_single_step_pending = true;
                                            }

                                            // Stop square button
                                            let (stop_rect, stop_resp) = ui.allocate_exact_size(egui::vec2(22.0, 20.0), egui::Sense::click());
                                            let stop_bg = if stop_resp.hovered() && (self.pie_active || self.playing) {
                                                egui::Color32::from_rgb(76, 34, 34)
                                            } else {
                                                egui::Color32::TRANSPARENT
                                            };
                                            ui.painter().rect_filled(stop_rect, 3.0, stop_bg);
                                            let sq_col = if self.pie_active {
                                                theme::UE5_BRAND_RED
                                            } else {
                                                egui::Color32::from_rgb(122, 125, 132)
                                            };
                                            ui.painter().rect_filled(egui::Rect::from_center_size(stop_rect.center(), egui::vec2(9.0, 9.0)), 1.5, sq_col);
                                            if stop_resp.on_hover_text("Stop Play / Simulation (Esc)").clicked() {
                                                if self.pie_active {
                                                    self.pie_active = false;
                                                    self.show_hud_overlay = false;
                                                    self.set_pie_mouse_capture(false);
                                                    self.exit_pie_restore_player_start();
                                                }
                                                self.playing = false;
                                            }

                                            // Play Options (▾ clean chevron dropdown)
                                            ui.menu_button(
                                                egui::RichText::new("▾").size(12.0).color(egui::Color32::from_rgb(176, 180, 188)),
                                                |ui| {
                                                    configure_dropdown_ui(ui, 275.0, 315.0);
                                                    draw_dropdown_section(ui, "OPZIONI PLAY-IN-EDITOR", theme::UE5_PLAY_GREEN);
                                                    let _ = draw_menu_toggle(ui, &mut self.show_hud_overlay, theme::UE5_PLAY_GREEN, "Mostra HUD di Gioco in PIE", None);
                                                    ui.horizontal(|ui| {
                                                        ui.small("⏱ Time Scale:");
                                                        if ui.add(egui::Slider::new(&mut self.pie_time_scale, 0.1..=2.0).step_by(0.05)).changed() {
                                                            self.ctx.tick_controller.write().time_scale = self.pie_time_scale;
                                                        }
                                                        if ui.small_button("1x").clicked() {
                                                            self.pie_time_scale = 1.0;
                                                            self.ctx.tick_controller.write().time_scale = 1.0;
                                                        }
                                                    });
                                                    if self.pie_active {
                                                        if ui.button("↻ Restart PIE (Clean Reload)").clicked() {
                                                            self.exit_pie_restore_player_start();
                                                            self.pie_active = true;
                                                            self.playing = true;
                                                            self.show_hud_overlay = true;
                                                            self.enter_pie_at_player_start();
                                                            self.show_toast("↻ PIE riavviato dallo snapshot originale");
                                                            ui.close_menu();
                                                        }
                                                        if ui.button("💾 Keep Simulation Changes in Scene").on_hover_text("Salva esplicitamente le trasformazioni/componenti correnti nello snapshot editor").clicked() {
                                                            if let Some(ref mut snap) = self.pie_snapshot {
                                                                snap.world = self.ctx.world.read().clone();
                                                                self.show_toast("💾 Modifiche runtime applicate esplicitamente alla scena editor");
                                                            }
                                                            ui.close_menu();
                                                        }
                                                        if let Some(ref sess) = self.m50_session {
                                                            ui.separator();
                                                            ui.small(format!(
                                                                "🔍 Runtime: {} NPC | {} Quest | Hot-Reload: {}",
                                                                sess.npcs.active_npcs.len(),
                                                                sess.quests.instances.len(),
                                                                self.m50_hot_reload.reload_count
                                                            ));
                                                        }
                                                    }
                                                    ui.separator();
                                                    if draw_menu_row(ui, MenuIcon::Blueprint, Color32::from_rgb(198, 128, 255), "✨ Dragon Creation Wizards...", None, "Crea NPC, Dialoghi, Quest, Interazioni e UI senza codice Rust") {
                                                        self.creation_wizards.open = true;
                                                        ui.close_menu();
                                                    }
                                                    if draw_menu_row(ui, MenuIcon::Plugins, Color32::from_rgb(66, 202, 128), "Plugins Manager...", None, "Gestisci i plugin attivi") {
                                                        self.show_plugins_window = !self.show_plugins_window;
                                                        ui.close_menu();
                                                    }
                                                    if draw_menu_row(ui, MenuIcon::Settings, Color32::from_rgb(138, 168, 206), "Impostazioni Progetto...", None, "Apri le impostazioni di gioco e motore") {
                                                        self.show_engine_settings_window = true;
                                                        ui.close_menu();
                                                    }
                                                },
                                            );
                                        });
                                    });

                                draw_vsep(ui);

                                // 8. UE5 Platforms / Standalone Export Icon
                                if crate::ue5_panels::draw_ue5_toolbar_icon_btn(
                                    ui,
                                    crate::ue5_panels::UiIconKind::Platforms,
                                    egui::Color32::from_rgb(232, 234, 240),
                                    "Platforms / Export Standalone (.exe)",
                                ) {
                                    let proj = self.project_name.clone();
                                    let pdir = self.current_project.project_dir();
                                    self.export_dialog.open_for_project(&proj, &pdir, &self.engine_settings.frame_pacing);
                                }

                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    ui.menu_button("Settings", |ui| {
                                        configure_dropdown_ui(ui, 265.0, 295.0);
                                        draw_dropdown_banner(
                                            ui,
                                            "Impostazioni & Qualità Grafica",
                                            &format!(
                                                "Controlli: {:?} · Camera: {:?}",
                                                self.engine_settings.movement_mode,
                                                self.engine_settings.camera_mode
                                            ),
                                            Color32::from_rgb(92, 168, 246),
                                        );
                                        draw_dropdown_section(ui, "PROGETTO & MOTORE", Color32::from_rgb(92, 168, 246));
                                        if draw_menu_row(ui, MenuIcon::Settings, Color32::from_rgb(92, 168, 246), "Impostazioni Progetto & Motore...", None, "Apri pannello completo impostazioni") {
                                            self.show_engine_settings_window = true;
                                            ui.close_menu();
                                        }
                                        if draw_menu_row(ui, MenuIcon::LabVisual, Color32::from_rgb(76, 202, 134), "Impostazioni video...", None, "Regola illuminazione, colore ed effetti video") {
                                            self.settings_tab = super::engine_settings_window::SettingsCategory::Rendering;
                                            self.show_engine_settings_window = true;
                                            ui.close_menu();
                                        }
                                        if let Some(r) = self.renderer.as_mut() {
                                            draw_dropdown_section(ui, "CALIBRAZIONE RENDERING", Color32::from_rgb(176, 118, 246));
                                            let cur_tm_lbl = r.settings.tone_mapper.label();
                                            draw_menu_submenu(
                                                ui,
                                                MenuIcon::LabVisual,
                                                Color32::from_rgb(176, 118, 246),
                                                &format!("Tone Mapper ({})", cur_tm_lbl),
                                                |ui| {
                                                    configure_dropdown_ui(ui, 210.0, 245.0);
                                                    for tm in engine_render::color_grading::ToneMapperKind::ALL {
                                                        let active = r.settings.tone_mapper == tm;
                                                        if draw_menu_row(
                                                            ui,
                                                            MenuIcon::LabVisual,
                                                            Color32::from_rgb(176, 118, 246),
                                                            tm.label(),
                                                            if active { Some("✓") } else { None },
                                                            "",
                                                        ) {
                                                            r.settings.tone_mapper = tm;
                                                            ui.close_menu();
                                                        }
                                                    }
                                                },
                                            );
                                            draw_menu_submenu(
                                                ui,
                                                MenuIcon::Gauge,
                                                Color32::from_rgb(76, 188, 232),
                                                "Qualità illuminazione globale",
                                                |ui| {
                                                    configure_dropdown_ui(ui, 210.0, 245.0);
                                                    for quality in engine_render::gi::GiQuality::ALL {
                                                        if draw_menu_row(ui, MenuIcon::Gauge, Color32::from_rgb(76, 188, 232), quality.label(), None, "") {
                                                            self.engine_settings.gi_quality = quality;
                                                            r.settings.gi_quality = quality;
                                                            ui.close_menu();
                                                        }
                                                    }
                                                },
                                            );
                                            draw_menu_submenu(
                                                ui,
                                                MenuIcon::LabVisual,
                                                Color32::from_rgb(245, 188, 62),
                                                "Profilo Grafico (Mandato 21)",
                                                |ui| {
                                                    configure_dropdown_ui(ui, 240.0, 280.0);
                                                    for prof in engine_render::graphics_profiles::GraphicsProfileKind::ALL {
                                                        let active = r.settings.graphics_profile == prof;
                                                        if draw_menu_row(
                                                            ui,
                                                            MenuIcon::Gauge,
                                                            Color32::from_rgb(245, 188, 62),
                                                            prof.label(),
                                                            if active { Some("✓") } else { None },
                                                            "",
                                                        ) {
                                                            r.settings.apply_graphics_profile(prof);
                                                            ui.close_menu();
                                                        }
                                                    }
                                                },
                                            );
                                            draw_menu_submenu(
                                                ui,
                                                MenuIcon::LabVisual,
                                                Color32::from_rgb(255, 158, 61),
                                                "Directional Art Lighting (11 Preset)",
                                                |ui| {
                                                    configure_dropdown_ui(ui, 240.0, 280.0);
                                                    for lp in engine_render::lighting_presets::DirectionalLightingPreset::ALL {
                                                        if draw_menu_row(
                                                            ui,
                                                            MenuIcon::LabVisual,
                                                            Color32::from_rgb(255, 158, 61),
                                                            lp.label(),
                                                            None,
                                                            "",
                                                        ) {
                                                            let mut w = self.ctx.world.write();
                                                            lp.apply_to_world(&mut w, &mut r.settings);
                                                            ui.close_menu();
                                                        }
                                                    }
                                                },
                                            );
                                            draw_menu_submenu(
                                                ui,
                                                MenuIcon::LabVisual,
                                                Color32::from_rgb(255, 158, 61),
                                                "DragonGraphics Reference Looks",
                                                |ui| {
                                                    use engine_render::lighting_library::LightingEnvironmentPreset;
                                                    configure_dropdown_ui(ui, 240.0, 280.0);
                                                    for (label, preset, bloom) in [
                                                        ("Neutral Physical", LightingEnvironmentPreset::NeutralPbrStudio, 0.0),
                                                        ("Cinematic Anime", LightingEnvironmentPreset::CinematicAnimeDay, 0.12),
                                                        ("Cinematic Realistic", LightingEnvironmentPreset::IndustrialCinematic, 0.06),
                                                    ] {
                                                        if draw_menu_row(
                                                            ui,
                                                            MenuIcon::LabVisual,
                                                            Color32::from_rgb(255, 158, 61),
                                                            label,
                                                            None,
                                                            "",
                                                        ) {
                                                            preset.apply_to(&mut r.settings);
                                                            r.settings.bloom_intensity = bloom;
                                                            ui.close_menu();
                                                        }
                                                    }
                                                },
                                            );
                                            let ab_on = r.settings.ab_comparison.enabled;
                                            if draw_menu_row(
                                                ui,
                                                MenuIcon::LabVisual,
                                                Color32::from_rgb(92, 224, 168),
                                                "Confronto A/B Split-Screen GPU",
                                                if ab_on { Some("ON") } else { Some("OFF") },
                                                "",
                                            ) {
                                                r.settings.ab_comparison.enabled = !ab_on;
                                                ui.close_menu();
                                            }
                                            draw_dropdown_section(
                                                ui,
                                                if r.rt_hw_enabled { "PRODUCTION RTX (HW RAY QUERY)" } else { "RTX (FALLBACK RASTER)" },
                                                Color32::from_rgb(76, 214, 184),
                                            );
                                            draw_menu_submenu(
                                                ui,
                                                MenuIcon::Gauge,
                                                Color32::from_rgb(76, 214, 184),
                                                &format!("Renderer: {}", r.settings.rtx_production_mode.label()),
                                                |ui| {
                                                    configure_dropdown_ui(ui, 260.0, 290.0);
                                                    for mode in engine_render::vulkan_renderer::rtx_production::RtxProductionMode::ALL {
                                                        let active = r.settings.rtx_production_mode == mode;
                                                        let avail = mode == engine_render::vulkan_renderer::rtx_production::RtxProductionMode::Raster || r.rt_hw_enabled;
                                                        if draw_menu_row(
                                                            ui,
                                                            MenuIcon::Gauge,
                                                            Color32::from_rgb(76, 214, 184),
                                                            mode.label(),
                                                            if active { Some("✓") } else if !avail { Some("N/A") } else { None },
                                                            "",
                                                        ) && avail {
                                                            r.settings.rtx_production_mode = mode;
                                                            r.settings.rt_enabled = mode != engine_render::vulkan_renderer::rtx_production::RtxProductionMode::Raster;
                                                            ui.close_menu();
                                                        }
                                                    }
                                                },
                                            );
                                            draw_menu_submenu(
                                                ui,
                                                MenuIcon::Gauge,
                                                Color32::from_rgb(122, 184, 245),
                                                &format!("Ray Budget: {}", r.settings.rtx_ray_budget.label()),
                                                |ui| {
                                                    configure_dropdown_ui(ui, 250.0, 280.0);
                                                    for b in engine_render::vulkan_renderer::rtx_production::RayBudgetPreset::ALL {
                                                        let active = r.settings.rtx_ray_budget == b;
                                                        if draw_menu_row(ui, MenuIcon::Gauge, Color32::from_rgb(122, 184, 245), b.label(), if active { Some("✓") } else { None }, "") {
                                                            r.settings.rtx_ray_budget = b;
                                                            ui.close_menu();
                                                        }
                                                    }
                                                },
                                            );
                                            let td_on = r.settings.rtx_temporal_denoise;
                                            if draw_menu_row(
                                                ui,
                                                MenuIcon::LabVisual,
                                                Color32::from_rgb(168, 138, 245),
                                                "Temporal SVGF-Lite Denoising",
                                                if td_on { Some("ON") } else { Some("OFF") },
                                                "",
                                            ) {
                                                r.settings.rtx_temporal_denoise = !td_on;
                                                ui.close_menu();
                                            }
                                            if let Some(m) = r.last_rtx_production_metrics() {
                                                ui.small(format!(
                                                    "RTX Live: {:.2} ms | {:.1}M raggi ({:.2}/px) | BLAS {:.1} MB | {}x{}",
                                                    m.gpu_total_ms,
                                                    m.gpu_actual_rays_traced as f64 / 1_000_000.0,
                                                    m.actual_rays_per_pixel,
                                                    m.blas_tlas_vram_bytes as f64 / (1024.0 * 1024.0),
                                                    m.width,
                                                    m.height
                                                ));
                                            }
                                        }
                                    });
                                    ui.menu_button("Layout", |ui| {
                                        configure_dropdown_ui(ui, 260.0, 290.0);
                                        draw_dropdown_banner(
                                            ui,
                                            "Disposizione Area di Lavoro",
                                            "Scegli un preset o attiva i singoli pannelli",
                                            Color32::from_rgb(86, 166, 246),
                                        );
                                        draw_dropdown_section(ui, "PRESET WORKSPACE", Color32::from_rgb(86, 166, 246));
                                        if draw_menu_row(ui, MenuIcon::Panel, Color32::from_rgb(86, 166, 246), "Workspace Standard UE5", None, "Place Actors + Viewport + Outliner/Details + Content Browser") {
                                            self.apply_layout_preset("default");
                                            ui.close_menu();
                                        }
                                        if draw_menu_row(ui, MenuIcon::Blueprint, Color32::from_rgb(56, 152, 246), "Focus Logica Blueprint", None, "Massimizza spazio per programmazione visuale") {
                                            self.apply_layout_preset("blueprint");
                                            ui.close_menu();
                                        }
                                        if draw_menu_row(ui, MenuIcon::LevelMap, Color32::from_rgb(236, 148, 44), "Level Design (Viewport Ampia)", None, "Spazio esteso per posizionamento oggetti 3D") {
                                            self.apply_layout_preset("level");
                                            ui.close_menu();
                                        }
                                        if draw_menu_row(ui, MenuIcon::Sequencer, Color32::from_rgb(232, 106, 92), "Cinema (Solo Viewport 3D)", None, "Nasconde i pannelli laterali per anteprima pulita") {
                                            self.apply_layout_preset("cinema");
                                            ui.close_menu();
                                        }
                                        draw_dropdown_section(ui, "PANNELLI VISIBILI", Color32::from_rgb(76, 198, 134));
                                        let _ = draw_menu_toggle(ui, &mut self.show_place_actors, Color32::from_rgb(56, 152, 246), "Place Actors", None);
                                        let _ = draw_menu_toggle(ui, &mut self.show_outliner, Color32::from_rgb(56, 152, 246), "Outliner", None);
                                        let _ = draw_menu_toggle(ui, &mut self.show_details, Color32::from_rgb(56, 152, 246), "Details", None);
                                        let _ = draw_menu_toggle(ui, &mut self.show_bottom_drawer, Color32::from_rgb(232, 178, 66), "Content Browser", None);
                                        let _ = draw_menu_toggle(ui, &mut self.show_blueprint_window, Color32::from_rgb(56, 152, 246), "Blueprint Editor", None);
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
                        if ui.button("Content Drawer").on_hover_text("Toggle Content Drawer (Ctrl+Space)").clicked() {
                            self.show_bottom_drawer = !self.show_bottom_drawer;
                        }
                        if ui.button("Output Log").on_hover_text("Toggle Output Log Window (Window -> Output Log)").clicked() {
                            let cur = ui_ctx.data(|d| d.get_temp::<bool>(egui::Id::new("win_output_log")).unwrap_or(false));
                            ui_ctx.data_mut(|d| d.insert_temp(egui::Id::new("win_output_log"), !cur));
                        }
                        ui.separator();
                        ui.small(">_ Cmd");
                        let resp = ui.add_sized(
                            [220.0, 18.0],
                            egui::TextEdit::singleline(&mut self.cmd_input).hint_text("Comando console (lit, wireframe, unlit, palermo)"),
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
                            ui.separator();
                            // UE5 Unsaved / All Saved Status Pill (clickable to save immediately)
                            if self.project_dirty {
                                let unsaved_btn = egui::Button::new(
                                    egui::RichText::new("● Unsaved Changes")
                                        .size(11.0)
                                        .strong()
                                        .color(egui::Color32::from_rgb(255, 204, 72)),
                                )
                                .fill(egui::Color32::from_rgb(66, 48, 18))
                                .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(214, 152, 42)))
                                .rounding(egui::Rounding::same(3.0));
                                if ui
                                    .add(unsaved_btn)
                                    .on_hover_text("Ci sono modifiche non salvate nel progetto — Clicca per salvare ora (Ctrl+S)")
                                    .clicked()
                                {
                                    self.save_current_project();
                                }
                            } else {
                                ui.label(
                                    egui::RichText::new("✓ All Saved")
                                        .size(11.0)
                                        .color(egui::Color32::from_rgb(112, 198, 134)),
                                )
                                .on_hover_text("Tutte le modifiche del progetto sono salvate su disco");
                            }
                        });
                    });
                });

        // 3. UE5 SAVE-ON-EXIT CONFIRMATION MODAL
        if self.show_exit_save_dialog {
            let mut save_and_exit = false;
            let mut discard_and_exit = false;
            let mut cancel = ui_ctx.input(|i| i.key_pressed(egui::Key::Escape));

            egui::Window::new("Save Content")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .fixed_size(egui::vec2(410.0, 148.0))
                .show(ui_ctx, |ui| {
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("⚠")
                                .size(24.0)
                                .color(egui::Color32::from_rgb(252, 196, 66)),
                        );
                        ui.vertical(|ui| {
                            ui.label(
                                egui::RichText::new(format!(
                                    "Ci sono modifiche non salvate nel progetto '{}'.",
                                    self.project_name
                                ))
                                .strong()
                                .size(12.5)
                                .color(egui::Color32::WHITE),
                            );
                            ui.add_space(3.0);
                            ui.label(
                                egui::RichText::new(
                                    "Vuoi salvare il progetto prima di chiudere RedDragonEngine?",
                                )
                                .size(11.5)
                                .color(egui::Color32::from_rgb(196, 202, 214)),
                            );
                        });
                    });

                    ui.add_space(16.0);
                    ui.separator();
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("Cancel").clicked() {
                                cancel = true;
                            }
                            if ui
                                .add(
                                    egui::Button::new(
                                        egui::RichText::new("Don't Save")
                                            .color(egui::Color32::from_rgb(255, 196, 196)),
                                    )
                                    .fill(egui::Color32::from_rgb(126, 38, 38)),
                                )
                                .clicked()
                            {
                                discard_and_exit = true;
                            }
                            if ui
                                .add(
                                    egui::Button::new(
                                        egui::RichText::new("💾 Save & Exit")
                                            .strong()
                                            .color(egui::Color32::WHITE),
                                    )
                                    .fill(egui::Color32::from_rgb(0, 112, 224)),
                                )
                                .clicked()
                            {
                                save_and_exit = true;
                            }
                        });
                    });
                });

            if save_and_exit {
                self.save_current_project();
                self.show_exit_save_dialog = false;
                self.confirmed_exit = true;
            } else if discard_and_exit {
                self.project_dirty = false;
                self.show_exit_save_dialog = false;
                self.confirmed_exit = true;
            } else if cancel {
                self.show_exit_save_dialog = false;
            }
        }

        // 4. UE5 "SAVE PROJECT AS..." MODAL
        let mut save_as_open = ui_ctx.data(|d| {
            d.get_temp::<bool>(egui::Id::new("ue5_save_as_open"))
                .unwrap_or(false)
        });
        if save_as_open {
            let mut draft = ui_ctx.data(|d| {
                d.get_temp::<String>(egui::Id::new("ue5_save_as_name"))
                    .unwrap_or_else(|| format!("{}_Copy", self.project_name))
            });
            let mut do_save_as = false;
            let mut cancel_as = ui_ctx.input(|i| i.key_pressed(egui::Key::Escape));

            egui::Window::new("Save Project As...")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .fixed_size(egui::vec2(360.0, 128.0))
                .show(ui_ctx, |ui| {
                    ui.label("Nuovo nome del progetto (copia completa in projects/<Nome>/):");
                    ui.add_space(4.0);
                    let te = ui.add_sized(
                        [ui.available_width(), 24.0],
                        egui::TextEdit::singleline(&mut draft),
                    );
                    if te.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        do_save_as = true;
                    }
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("Cancel").clicked() {
                                cancel_as = true;
                            }
                            if ui
                                .add(
                                    egui::Button::new(
                                        egui::RichText::new("💾 Save As")
                                            .strong()
                                            .color(egui::Color32::WHITE),
                                    )
                                    .fill(egui::Color32::from_rgb(0, 112, 224)),
                                )
                                .clicked()
                            {
                                do_save_as = true;
                            }
                        });
                    });
                });

            if do_save_as {
                self.save_project_as(&draft);
                save_as_open = false;
            } else if cancel_as {
                save_as_open = false;
            }
            ui_ctx.data_mut(|d| {
                d.insert_temp(egui::Id::new("ue5_save_as_open"), save_as_open);
                d.insert_temp(egui::Id::new("ue5_save_as_name"), draft);
            });
        }

        // Render Dragon Creation Wizards Modal (`WS80`)
        if self.creation_wizards.open {
            let pdir = self.current_project.project_dir();
            let toast = {
                let mut w = self.ctx.world.write();
                let mut bp_lib = self.blueprints.write();
                crate::creation_wizards::draw_creation_wizards_modal(
                    ui_ctx,
                    &mut self.creation_wizards,
                    &pdir,
                    &mut w,
                    &mut bp_lib.graphs,
                )
            };
            if let Some(msg) = toast {
                self.show_toast(msg);
            }
        }
    }
}
