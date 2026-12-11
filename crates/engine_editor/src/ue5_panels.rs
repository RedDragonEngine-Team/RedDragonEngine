//! Unreal Engine 5 UI Components: RGB Transform Rows, Place Actors Cards,
//! Golden-Folder Content Browser, and Floating Viewport Pills.

use crate::theme;
use egui::{Color32, Pos2, Rect, Rounding, Sense, Stroke, Ui, Vec2};
use glam::Vec3;

/// UE5-style Transform row with colored Red (X), Green (Y), Blue (Z) left accent bars.
pub fn draw_ue5_vec3_row(ui: &mut Ui, label: &str, v: &mut Vec3, speed: f32) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.add_sized([68.0, 20.0], egui::Label::new(label));
        let axes = [
            (&mut v.x, theme::UE5_AXIS_X),
            (&mut v.y, theme::UE5_AXIS_Y),
            (&mut v.z, theme::UE5_AXIS_Z),
        ];
        for (val, color) in axes {
            egui::Frame::none()
                .fill(theme::UE5_BG_DARKEST)
                .stroke(Stroke::new(1.0_f32, theme::UE5_BORDER))
                .rounding(Rounding::same(2.0))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        let (bar_rect, _) =
                            ui.allocate_exact_size(Vec2::new(3.0, 18.0), Sense::hover());
                        ui.painter().rect_filled(bar_rect, 1.0, color);
                        if ui
                            .add_sized(
                                [46.0, 18.0],
                                egui::DragValue::new(val).speed(speed).fixed_decimals(1),
                            )
                            .changed()
                        {
                            changed = true;
                        }
                    });
                });
        }
    });
    changed
}

/// Actor card vector icon style for crisp UE5.9 Place Actors & Outliner tiles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActorIconKind {
    PlayerStart,
    Enemy,
    Cube,
    Sphere,
    Stairs,
    DirectionalLight,
    PointLight,
    SpotLight,
    RectLight,
    SkyLight,
    Niagara,
    GeoCity,
    Camera,
    Character,
    Volume,
    Foliage,
    Audio,
    EmptyActor,
}

/// Paints a crisp 20x20 vector icon inside `rect` so Place Actors never shows missing-glyph boxes.
pub fn paint_actor_vector_icon(
    p: &egui::Painter,
    rect: Rect,
    kind: ActorIconKind,
    accent: Color32,
) {
    let c = rect.center();
    let r = (rect.width().min(rect.height()) * 0.42).max(5.0);
    match kind {
        ActorIconKind::PlayerStart => {
            // Green flag (like UE5 / OrangeEngine Player Start)
            let pole_x = c.x - r * 0.45;
            p.line_segment(
                [Pos2::new(pole_x, c.y - r), Pos2::new(pole_x, c.y + r)],
                Stroke::new(1.8_f32, accent),
            );
            let flag = vec![
                Pos2::new(pole_x, c.y - r),
                Pos2::new(c.x + r * 0.85, c.y - r * 0.45),
                Pos2::new(pole_x, c.y + r * 0.1),
            ];
            p.add(egui::Shape::convex_polygon(flag, accent, Stroke::NONE));
        }
        ActorIconKind::Enemy => {
            // Red skull / hostile badge
            p.circle_filled(Pos2::new(c.x, c.y - r * 0.15), r * 0.68, accent);
            p.rect_filled(
                Rect::from_center_size(
                    Pos2::new(c.x, c.y + r * 0.55),
                    Vec2::new(r * 0.72, r * 0.45),
                ),
                Rounding::same(1.5),
                accent,
            );
            p.circle_filled(
                Pos2::new(c.x - r * 0.25, c.y - r * 0.15),
                r * 0.17,
                theme::UE5_BG_DARKEST,
            );
            p.circle_filled(
                Pos2::new(c.x + r * 0.25, c.y - r * 0.15),
                r * 0.17,
                theme::UE5_BG_DARKEST,
            );
        }
        ActorIconKind::Cube => {
            // Isometric cube
            let top = vec![
                Pos2::new(c.x, c.y - r),
                Pos2::new(c.x + r * 0.88, c.y - r * 0.45),
                Pos2::new(c.x, c.y + r * 0.05),
                Pos2::new(c.x - r * 0.88, c.y - r * 0.45),
            ];
            let left = vec![
                Pos2::new(c.x - r * 0.88, c.y - r * 0.45),
                Pos2::new(c.x, c.y + r * 0.05),
                Pos2::new(c.x, c.y + r),
                Pos2::new(c.x - r * 0.88, c.y + r * 0.48),
            ];
            let right = vec![
                Pos2::new(c.x + r * 0.88, c.y - r * 0.45),
                Pos2::new(c.x, c.y + r * 0.05),
                Pos2::new(c.x, c.y + r),
                Pos2::new(c.x + r * 0.88, c.y + r * 0.48),
            ];
            p.add(egui::Shape::convex_polygon(top, accent, Stroke::NONE));
            p.add(egui::Shape::convex_polygon(
                left,
                accent.linear_multiply(0.72),
                Stroke::NONE,
            ));
            p.add(egui::Shape::convex_polygon(
                right,
                accent.linear_multiply(0.52),
                Stroke::NONE,
            ));
        }
        ActorIconKind::Sphere => {
            p.circle_filled(c, r * 0.82, accent);
            p.circle_filled(
                c + Vec2::new(-r * 0.28, -r * 0.28),
                r * 0.24,
                Color32::from_rgba_unmultiplied(255, 255, 255, 130),
            );
        }
        ActorIconKind::Stairs => {
            // 3 ascending steps
            for i in 0..3 {
                let frac = i as f32 / 3.0;
                let step_w = r * 0.62;
                let step_h = r * (0.55 + frac * 0.65);
                let min_x = c.x - r * 0.9 + i as f32 * step_w;
                let max_y = c.y + r * 0.85;
                let sr = Rect::from_min_max(
                    Pos2::new(min_x, max_y - step_h),
                    Pos2::new(min_x + step_w - 0.5, max_y),
                );
                p.rect_filled(
                    sr,
                    Rounding::same(1.0),
                    accent.linear_multiply(0.75 + frac * 0.25),
                );
            }
        }
        ActorIconKind::DirectionalLight => {
            p.circle_filled(c, r * 0.46, accent);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::FRAC_PI_4;
                let d = Vec2::new(a.cos(), a.sin());
                p.line_segment(
                    [c + d * (r * 0.62), c + d * (r * 0.98)],
                    Stroke::new(1.5_f32, accent),
                );
            }
        }
        ActorIconKind::PointLight => {
            // Warm lightbulb
            p.circle_filled(Pos2::new(c.x, c.y - r * 0.18), r * 0.58, accent);
            p.rect_filled(
                Rect::from_center_size(
                    Pos2::new(c.x, c.y + r * 0.58),
                    Vec2::new(r * 0.56, r * 0.36),
                ),
                Rounding::same(1.5),
                Color32::from_rgb(185, 188, 195),
            );
        }
        ActorIconKind::SpotLight => {
            // Cone beam
            let cone = vec![
                Pos2::new(c.x, c.y - r * 0.85),
                Pos2::new(c.x + r * 0.85, c.y + r * 0.75),
                Pos2::new(c.x - r * 0.85, c.y + r * 0.75),
            ];
            p.add(egui::Shape::convex_polygon(
                cone,
                accent.linear_multiply(0.85),
                Stroke::NONE,
            ));
            p.circle_filled(Pos2::new(c.x, c.y - r * 0.65), r * 0.3, Color32::WHITE);
        }
        ActorIconKind::RectLight => {
            let panel = Rect::from_center_size(c, Vec2::new(r * 1.65, r * 1.05));
            p.rect_filled(panel, Rounding::same(2.0), accent.linear_multiply(0.32));
            p.rect_stroke(panel, Rounding::same(2.0), Stroke::new(1.8_f32, accent));
        }
        ActorIconKind::SkyLight => {
            // Cloud / hemisphere dome
            p.circle_filled(Pos2::new(c.x - r * 0.32, c.y + r * 0.1), r * 0.45, accent);
            p.circle_filled(Pos2::new(c.x + r * 0.15, c.y - r * 0.1), r * 0.55, accent);
            p.circle_filled(Pos2::new(c.x + r * 0.52, c.y + r * 0.16), r * 0.38, accent);
        }
        ActorIconKind::Niagara => {
            // Spark star (stack array — zero heap allocation!)
            let pts = [
                Pos2::new(c.x, c.y - r),
                Pos2::new(c.x + r * 0.28, c.y - r * 0.28),
                Pos2::new(c.x + r, c.y),
                Pos2::new(c.x + r * 0.28, c.y + r * 0.28),
                Pos2::new(c.x, c.y + r),
                Pos2::new(c.x - r * 0.28, c.y + r * 0.28),
                Pos2::new(c.x - r, c.y),
                Pos2::new(c.x - r * 0.28, c.y - r * 0.28),
            ];
            for i in 0..pts.len() {
                p.line_segment(
                    [pts[i], pts[(i + 1) % pts.len()]],
                    Stroke::new(1.5_f32, accent),
                );
            }
            p.circle_filled(c, r * 0.28, accent);
        }
        ActorIconKind::GeoCity => {
            // City skyline bars
            let b1 = Rect::from_min_max(
                Pos2::new(c.x - r * 0.85, c.y - r * 0.15),
                Pos2::new(c.x - r * 0.32, c.y + r * 0.85),
            );
            let b2 = Rect::from_min_max(
                Pos2::new(c.x - r * 0.25, c.y - r * 0.85),
                Pos2::new(c.x + r * 0.28, c.y + r * 0.85),
            );
            let b3 = Rect::from_min_max(
                Pos2::new(c.x + r * 0.35, c.y - r * 0.42),
                Pos2::new(c.x + r * 0.88, c.y + r * 0.85),
            );
            p.rect_filled(b1, 1.0, accent.linear_multiply(0.75));
            p.rect_filled(b2, 1.0, accent);
            p.rect_filled(b3, 1.0, accent.linear_multiply(0.85));
        }
        ActorIconKind::Camera => {
            // Cinema camera body + lens cone
            let body = Rect::from_center_size(
                Pos2::new(c.x - r * 0.2, c.y + r * 0.08),
                Vec2::new(r * 1.15, r * 0.85),
            );
            p.rect_filled(body, Rounding::same(2.0), accent);
            let lens = vec![
                Pos2::new(body.right(), c.y + r * 0.08),
                Pos2::new(c.x + r * 0.92, c.y - r * 0.36),
                Pos2::new(c.x + r * 0.92, c.y + r * 0.52),
            ];
            p.add(egui::Shape::convex_polygon(
                lens,
                accent.linear_multiply(0.85),
                Stroke::NONE,
            ));
            p.circle_filled(
                Pos2::new(body.left() + r * 0.3, body.top() - r * 0.22),
                r * 0.24,
                accent.linear_multiply(0.9),
            );
        }
        ActorIconKind::Character => {
            // Humanoid silhouette
            p.circle_filled(Pos2::new(c.x, c.y - r * 0.52), r * 0.34, accent);
            let torso = Rect::from_center_size(
                Pos2::new(c.x, c.y + r * 0.28),
                Vec2::new(r * 0.85, r * 0.92),
            );
            p.rect_filled(torso, Rounding::same(3.0), accent);
        }
        ActorIconKind::Volume => {
            // Dashed / wireframe trigger volume cube
            let box_r = Rect::from_center_size(c, Vec2::new(r * 1.55, r * 1.45));
            p.rect_filled(
                box_r,
                Rounding::same(2.0),
                Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 36),
            );
            p.rect_stroke(box_r, Rounding::same(2.0), Stroke::new(1.5_f32, accent));
        }
        ActorIconKind::Foliage => {
            // Stylized tree crown + trunk
            let crown = vec![
                Pos2::new(c.x, c.y - r * 0.92),
                Pos2::new(c.x + r * 0.78, c.y + r * 0.32),
                Pos2::new(c.x - r * 0.78, c.y + r * 0.32),
            ];
            p.add(egui::Shape::convex_polygon(crown, accent, Stroke::NONE));
            let trunk = Rect::from_center_size(
                Pos2::new(c.x, c.y + r * 0.65),
                Vec2::new(r * 0.28, r * 0.52),
            );
            p.rect_filled(trunk, 1.0, Color32::from_rgb(138, 96, 62));
        }
        ActorIconKind::Audio => {
            // UE5 Speaker cone + soundwave arcs
            let box_r = Rect::from_center_size(
                Pos2::new(c.x - r * 0.45, c.y),
                Vec2::new(r * 0.48, r * 0.66),
            );
            p.rect_filled(box_r, Rounding::same(1.5), accent);
            let cone = vec![
                Pos2::new(box_r.right() - 1.0, box_r.top()),
                Pos2::new(c.x + r * 0.25, c.y - r * 0.72),
                Pos2::new(c.x + r * 0.25, c.y + r * 0.72),
                Pos2::new(box_r.right() - 1.0, box_r.bottom()),
            ];
            p.add(egui::Shape::convex_polygon(cone, accent, Stroke::NONE));
            p.line_segment(
                [
                    Pos2::new(c.x + r * 0.52, c.y - r * 0.36),
                    Pos2::new(c.x + r * 0.52, c.y + r * 0.36),
                ],
                Stroke::new(1.5_f32, accent),
            );
            p.line_segment(
                [
                    Pos2::new(c.x + r * 0.80, c.y - r * 0.60),
                    Pos2::new(c.x + r * 0.80, c.y + r * 0.60),
                ],
                Stroke::new(1.3_f32, accent.linear_multiply(0.8)),
            );
        }
        ActorIconKind::EmptyActor => {
            // Classic UE5 Empty Actor sphere + orbital ring
            p.circle_filled(c, r * 0.46, accent);
            p.circle_stroke(
                c,
                r * 0.82,
                Stroke::new(1.4_f32, accent.linear_multiply(0.85)),
            );
            p.circle_filled(
                c + Vec2::new(-r * 0.16, -r * 0.16),
                r * 0.15,
                Color32::from_rgba_unmultiplied(255, 255, 255, 190),
            );
        }
    }
}

/// Draws a crisp 15x15 vector actor icon inline (used in Outliner rows and Details headers).
pub fn draw_inline_actor_icon(ui: &mut Ui, kind: ActorIconKind, accent: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(15.0, 15.0), Sense::hover());
    paint_actor_vector_icon(ui.painter(), rect, kind, accent);
}

/// Crisp vector icon types for Editor Toolbars, Outliner, and Content Browser.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum UiIconKind {
    Save,
    Export,
    Plugins,
    Settings,
    Import,
    Folder,
    EyeOpen,
    EyeClosed,
    // Authentic UE5 Top Bar & Tab Icons
    LevelMap,
    Home,
    ContentSearch,
    SelectionMode,
    QuickAdd,
    Blueprints,
    Cinematics,
    Platforms,
}

/// Paints a crisp vector UI icon inside `rect`.
pub fn paint_ui_icon(p: &egui::Painter, rect: Rect, kind: UiIconKind, color: Color32) {
    let c = rect.center();
    let r = (rect.width().min(rect.height()) * 0.42).max(4.5);
    let st = Stroke::new(1.3_f32, color);
    match kind {
        UiIconKind::Save => {
            // Floppy disk
            let body = Rect::from_center_size(c, Vec2::new(r * 1.65, r * 1.65));
            p.rect_stroke(body, Rounding::same(1.5), st);
            let top_slot = Rect::from_min_max(
                Pos2::new(body.left() + r * 0.35, body.top()),
                Pos2::new(body.right() - r * 0.35, body.top() + r * 0.65),
            );
            p.rect_filled(top_slot, 0.5, color);
            let label = Rect::from_min_max(
                Pos2::new(body.left() + r * 0.25, body.bottom() - r * 0.72),
                Pos2::new(body.right() - r * 0.25, body.bottom() - 1.0),
            );
            p.rect_stroke(label, 0.5, Stroke::new(1.0_f32, color));
        }
        UiIconKind::Export => {
            // Box with upward/outward arrow
            let tray = Rect::from_min_max(
                Pos2::new(c.x - r * 0.78, c.y + r * 0.1),
                Pos2::new(c.x + r * 0.78, c.y + r * 0.78),
            );
            p.line_segment([tray.left_top(), tray.left_bottom()], st);
            p.line_segment([tray.left_bottom(), tray.right_bottom()], st);
            p.line_segment([tray.right_bottom(), tray.right_top()], st);
            p.line_segment(
                [
                    Pos2::new(c.x, c.y + r * 0.32),
                    Pos2::new(c.x, c.y - r * 0.72),
                ],
                st,
            );
            p.line_segment(
                [
                    Pos2::new(c.x, c.y - r * 0.72),
                    Pos2::new(c.x - r * 0.42, c.y - r * 0.28),
                ],
                st,
            );
            p.line_segment(
                [
                    Pos2::new(c.x, c.y - r * 0.72),
                    Pos2::new(c.x + r * 0.42, c.y - r * 0.28),
                ],
                st,
            );
        }
        UiIconKind::Import => {
            // Box with downward arrow
            let tray = Rect::from_min_max(
                Pos2::new(c.x - r * 0.78, c.y + r * 0.1),
                Pos2::new(c.x + r * 0.78, c.y + r * 0.78),
            );
            p.line_segment([tray.left_top(), tray.left_bottom()], st);
            p.line_segment([tray.left_bottom(), tray.right_bottom()], st);
            p.line_segment([tray.right_bottom(), tray.right_top()], st);
            p.line_segment(
                [
                    Pos2::new(c.x, c.y - r * 0.75),
                    Pos2::new(c.x, c.y + r * 0.32),
                ],
                st,
            );
            p.line_segment(
                [
                    Pos2::new(c.x, c.y + r * 0.32),
                    Pos2::new(c.x - r * 0.42, c.y - r * 0.12),
                ],
                st,
            );
            p.line_segment(
                [
                    Pos2::new(c.x, c.y + r * 0.32),
                    Pos2::new(c.x + r * 0.42, c.y - r * 0.12),
                ],
                st,
            );
        }
        UiIconKind::Plugins => {
            // Interlocking puzzle/module squares
            let a = Rect::from_center_size(
                c + Vec2::new(-r * 0.28, -r * 0.22),
                Vec2::new(r * 0.88, r * 0.88),
            );
            let b = Rect::from_center_size(
                c + Vec2::new(r * 0.28, r * 0.28),
                Vec2::new(r * 0.88, r * 0.88),
            );
            p.rect_stroke(a, Rounding::same(1.5), st);
            p.rect_filled(b, Rounding::same(1.5), color.linear_multiply(0.85));
        }
        UiIconKind::Settings => {
            // Crisp gear
            p.circle_stroke(c, r * 0.48, Stroke::new(1.6_f32, color));
            for i in 0..6 {
                let a = i as f32 * std::f32::consts::FRAC_PI_3;
                let d = Vec2::new(a.cos(), a.sin());
                p.line_segment(
                    [c + d * (r * 0.56), c + d * (r * 0.92)],
                    Stroke::new(1.8_f32, color),
                );
            }
        }
        UiIconKind::Folder => {
            let tab = Rect::from_min_size(
                Pos2::new(c.x - r * 0.82, c.y - r * 0.65),
                Vec2::new(r * 0.72, r * 0.36),
            );
            let body = Rect::from_min_size(
                Pos2::new(c.x - r * 0.82, c.y - r * 0.35),
                Vec2::new(r * 1.64, r * 1.05),
            );
            p.rect_filled(tab, 1.0, color.linear_multiply(0.85));
            p.rect_filled(body, 1.5, color);
        }
        UiIconKind::EyeOpen => {
            // Eye almond + pupil
            let pts_top = [
                Pos2::new(c.x - r * 0.9, c.y),
                Pos2::new(c.x, c.y - r * 0.55),
                Pos2::new(c.x + r * 0.9, c.y),
                Pos2::new(c.x, c.y + r * 0.55),
            ];
            for i in 0..4 {
                p.line_segment(
                    [pts_top[i], pts_top[(i + 1) % 4]],
                    Stroke::new(1.2_f32, color),
                );
            }
            p.circle_filled(c, r * 0.32, color);
        }
        UiIconKind::EyeClosed => {
            p.line_segment(
                [
                    Pos2::new(c.x - r * 0.82, c.y),
                    Pos2::new(c.x + r * 0.82, c.y),
                ],
                Stroke::new(1.3_f32, color),
            );
            p.line_segment(
                [
                    Pos2::new(c.x - r * 0.55, c.y - r * 0.45),
                    Pos2::new(c.x + r * 0.55, c.y + r * 0.45),
                ],
                Stroke::new(1.1_f32, color),
            );
        }
        UiIconKind::LevelMap => {
            // Iconic UE5 Orange Mountain / Level Map icon (two jagged peaks + flat horizon base)
            let base_y = c.y + r * 0.58;
            let peak1 = vec![
                Pos2::new(c.x - r * 0.88, base_y),
                Pos2::new(c.x - r * 0.25, c.y - r * 0.62),
                Pos2::new(c.x + r * 0.28, base_y),
            ];
            let peak2 = vec![
                Pos2::new(c.x + r * 0.02, base_y),
                Pos2::new(c.x + r * 0.44, c.y - r * 0.28),
                Pos2::new(c.x + r * 0.88, base_y),
            ];
            p.add(egui::Shape::convex_polygon(peak1, color, Stroke::NONE));
            p.add(egui::Shape::convex_polygon(
                peak2,
                color.linear_multiply(0.82),
                Stroke::NONE,
            ));
            p.line_segment(
                [
                    Pos2::new(c.x - r * 0.92, base_y + 1.5),
                    Pos2::new(c.x + r * 0.92, base_y + 1.5),
                ],
                Stroke::new(1.3_f32, color),
            );
        }
        UiIconKind::Home => {
            // Minimal UE5 Home outline
            let roof_l = Pos2::new(c.x - r * 0.82, c.y - r * 0.05);
            let roof_top = Pos2::new(c.x, c.y - r * 0.78);
            let roof_r = Pos2::new(c.x + r * 0.82, c.y - r * 0.05);
            p.line_segment([roof_l, roof_top], st);
            p.line_segment([roof_top, roof_r], st);
            let bl = Pos2::new(c.x - r * 0.58, c.y + r * 0.72);
            let br = Pos2::new(c.x + r * 0.58, c.y + r * 0.72);
            p.line_segment([Pos2::new(bl.x, c.y - r * 0.12), bl], st);
            p.line_segment([Pos2::new(br.x, c.y - r * 0.12), br], st);
            p.line_segment([bl, br], st);
        }
        UiIconKind::ContentSearch => {
            // Folder + small magnifying glass lens
            let tab = Rect::from_min_size(
                Pos2::new(c.x - r * 0.82, c.y - r * 0.62),
                Vec2::new(r * 0.65, r * 0.30),
            );
            let body = Rect::from_min_size(
                Pos2::new(c.x - r * 0.82, c.y - r * 0.34),
                Vec2::new(r * 1.45, r * 0.95),
            );
            p.rect_filled(tab, 1.0, color.linear_multiply(0.8));
            p.rect_stroke(body, Rounding::same(1.5), st);
            let lens = Pos2::new(c.x + r * 0.36, c.y + r * 0.25);
            p.circle_stroke(lens, r * 0.34, Stroke::new(1.3_f32, color));
            p.line_segment(
                [
                    lens + Vec2::new(r * 0.24, r * 0.24),
                    lens + Vec2::new(r * 0.56, r * 0.56),
                ],
                st,
            );
        }
        UiIconKind::SelectionMode => {
            // UE5 Selection Mode: 3D cube + pointer arrow
            let cube = Rect::from_min_size(
                Pos2::new(c.x - r * 0.78, c.y - r * 0.68),
                Vec2::new(r * 1.05, r * 1.05),
            );
            p.rect_filled(cube, 1.2, color);
            let ptr = vec![
                Pos2::new(c.x + r * 0.05, c.y - r * 0.05),
                Pos2::new(c.x + r * 0.82, c.y + r * 0.35),
                Pos2::new(c.x + r * 0.32, c.y + r * 0.82),
            ];
            p.add(egui::Shape::convex_polygon(
                ptr,
                Color32::WHITE,
                Stroke::new(1.0_f32, Color32::from_rgb(24, 24, 28)),
            ));
        }
        UiIconKind::QuickAdd => {
            // UE5 Quickly Add to Project: 3D cube + green '+' badge
            let cube = Rect::from_min_size(
                Pos2::new(c.x - r * 0.78, c.y - r * 0.72),
                Vec2::new(r * 1.12, r * 1.12),
            );
            p.rect_filled(cube, 1.5, color);
            let pc = Pos2::new(c.x + r * 0.42, c.y + r * 0.42);
            let green = Color32::from_rgb(106, 224, 82);
            p.line_segment(
                [
                    pc + Vec2::new(-r * 0.36, 0.0),
                    pc + Vec2::new(r * 0.36, 0.0),
                ],
                Stroke::new(2.0_f32, green),
            );
            p.line_segment(
                [
                    pc + Vec2::new(0.0, -r * 0.36),
                    pc + Vec2::new(0.0, r * 0.36),
                ],
                Stroke::new(2.0_f32, green),
            );
        }
        UiIconKind::Blueprints => {
            // UE5 Blueprints toolbar icon: 1 node branching into 2 nodes
            let n0 = Rect::from_center_size(Pos2::new(c.x - r * 0.58, c.y), Vec2::splat(r * 0.50));
            let n1 = Rect::from_center_size(
                Pos2::new(c.x + r * 0.56, c.y - r * 0.46),
                Vec2::splat(r * 0.46),
            );
            let n2 = Rect::from_center_size(
                Pos2::new(c.x + r * 0.56, c.y + r * 0.46),
                Vec2::splat(r * 0.46),
            );
            let mid = Pos2::new(c.x, c.y);
            p.line_segment([n0.right_center(), mid], st);
            p.line_segment([mid, Pos2::new(c.x, n1.center().y)], st);
            p.line_segment([Pos2::new(c.x, n1.center().y), n1.left_center()], st);
            p.line_segment([mid, Pos2::new(c.x, n2.center().y)], st);
            p.line_segment([Pos2::new(c.x, n2.center().y), n2.left_center()], st);
            p.rect_filled(n0, 1.0, color);
            p.rect_filled(n1, 1.0, color);
            p.rect_filled(n2, 1.0, color);
        }
        UiIconKind::Cinematics => {
            // UE5 Film Clapperboard icon
            let body = Rect::from_min_size(
                Pos2::new(c.x - r * 0.78, c.y - r * 0.15),
                Vec2::new(r * 1.56, r * 0.92),
            );
            p.rect_stroke(body, Rounding::same(1.5), st);
            let top_l = Pos2::new(c.x - r * 0.78, c.y - r * 0.45);
            let top_r = Pos2::new(c.x + r * 0.78, c.y - r * 0.72);
            p.line_segment([top_l, top_r], Stroke::new(2.0_f32, color));
            p.line_segment(
                [
                    Pos2::new(c.x - r * 0.32, c.y - r * 0.52),
                    Pos2::new(c.x - r * 0.12, c.y - r * 0.18),
                ],
                st,
            );
            p.line_segment(
                [
                    Pos2::new(c.x + r * 0.22, c.y - r * 0.62),
                    Pos2::new(c.x + r * 0.42, c.y - r * 0.18),
                ],
                st,
            );
        }
        UiIconKind::Platforms => {
            // Minimal UE5 chevron/platform launch icon
            let pts = [
                Pos2::new(c.x - r * 0.72, c.y + r * 0.68),
                Pos2::new(c.x, c.y - r * 0.78),
                Pos2::new(c.x + r * 0.72, c.y + r * 0.68),
            ];
            p.line_segment([pts[0], pts[1]], Stroke::new(2.2_f32, color));
            p.line_segment([pts[1], pts[2]], Stroke::new(2.2_f32, color));
            p.line_segment(
                [
                    Pos2::new(c.x - r * 0.36, c.y + r * 0.26),
                    Pos2::new(c.x, c.y - r * 0.08),
                ],
                Stroke::new(1.8_f32, color),
            );
            p.line_segment(
                [
                    Pos2::new(c.x, c.y - r * 0.08),
                    Pos2::new(c.x + r * 0.36, c.y + r * 0.26),
                ],
                Stroke::new(1.8_f32, color),
            );
        }
    }
}

/// Draws a flat, ultra-minimal UE5 toolbar icon button (transparent idle, subtle hover fill).
pub fn draw_ue5_toolbar_icon_btn(
    ui: &mut Ui,
    icon: UiIconKind,
    icon_col: Color32,
    tooltip: &str,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(26.0, 24.0), Sense::click());
    if resp.hovered() {
        ui.painter()
            .rect_filled(rect, Rounding::same(4.0), Color32::from_rgb(54, 56, 62));
    }
    let icon_rect = Rect::from_center_size(rect.center(), Vec2::new(15.0, 15.0));
    paint_ui_icon(ui.painter(), icon_rect, icon, icon_col);
    resp.on_hover_text(tooltip).clicked()
}

/// Draws a sleek UE5 toolbar icon button with a small downward chevron `▾` that opens a popup menu.
pub fn draw_ue5_toolbar_dropdown(
    ui: &mut Ui,
    id_salt: &str,
    icon: UiIconKind,
    icon_col: Color32,
    tooltip: &str,
    add_contents: impl FnOnce(&mut Ui),
) {
    let popup_id = ui.make_persistent_id(id_salt);
    let is_open = ui.memory(|m| m.is_popup_open(popup_id));
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(34.0, 24.0), Sense::click());
    if is_open || resp.hovered() {
        ui.painter()
            .rect_filled(rect, Rounding::same(4.0), Color32::from_rgb(54, 56, 62));
    }
    let icon_rect = Rect::from_center_size(
        Pos2::new(rect.left() + 12.0, rect.center().y),
        Vec2::new(15.0, 15.0),
    );
    paint_ui_icon(ui.painter(), icon_rect, icon, icon_col);
    // Tiny UE5 downward chevron
    let cx = rect.right() - 7.0;
    let cy = rect.center().y + 1.0;
    let chev_col = Color32::from_rgb(176, 180, 188);
    ui.painter().line_segment(
        [Pos2::new(cx - 2.6, cy - 1.5), Pos2::new(cx, cy + 1.5)],
        Stroke::new(1.2_f32, chev_col),
    );
    ui.painter().line_segment(
        [Pos2::new(cx, cy + 1.5), Pos2::new(cx + 2.6, cy - 1.5)],
        Stroke::new(1.2_f32, chev_col),
    );

    if resp.clone().on_hover_text(tooltip).clicked() {
        ui.memory_mut(|m| m.toggle_popup(popup_id));
    }
    egui::popup_below_widget(
        ui,
        popup_id,
        &resp,
        egui::PopupCloseBehavior::CloseOnClick,
        |ui| {
            ui.set_min_width(190.0);
            add_contents(ui);
        },
    );
}

/// Draws a sleek UE5-style icon+label button.
pub fn draw_icon_button(
    ui: &mut Ui,
    icon: UiIconKind,
    icon_col: Color32,
    label: &str,
    fill: Option<Color32>,
    tooltip: &str,
) -> bool {
    let font = egui::FontId::proportional(11.5);
    let galley =
        ui.painter()
            .layout_no_wrap(label.to_string(), font, Color32::from_rgb(232, 234, 238));
    let w = 16.0 + 4.0 + galley.size().x + 14.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 22.0), Sense::click());
    let bg = if let Some(f) = fill {
        if resp.hovered() {
            f.linear_multiply(1.18)
        } else {
            f
        }
    } else if resp.hovered() {
        Color32::from_rgb(52, 54, 62)
    } else {
        theme::UE5_HEADER
    };
    let border = if resp.hovered() {
        theme::UE5_ACCENT
    } else {
        theme::UE5_BORDER
    };
    let p = ui.painter();
    p.rect_filled(rect, Rounding::same(3.0), bg);
    p.rect_stroke(rect, Rounding::same(3.0), Stroke::new(1.0_f32, border));
    let icon_rect = Rect::from_min_size(
        Pos2::new(rect.left() + 6.0, rect.center().y - 7.0),
        Vec2::new(14.0, 14.0),
    );
    paint_ui_icon(p, icon_rect, icon, icon_col);
    p.galley(
        Pos2::new(
            icon_rect.right() + 5.0,
            rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        Color32::WHITE,
    );
    resp.on_hover_text(tooltip).clicked()
}

/// Draws a compact 16x16 clickable eye visibility button for Outliner rows.
pub fn draw_eye_toggle_button(ui: &mut Ui, active: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(16.0, 16.0), Sense::click());
    if resp.hovered() {
        ui.painter()
            .rect_filled(rect, Rounding::same(2.0), Color32::from_rgb(54, 58, 66));
    }
    let col = if active {
        Color32::from_rgb(206, 212, 224)
    } else {
        Color32::from_rgb(82, 86, 94)
    };
    paint_ui_icon(
        ui.painter(),
        rect.shrink(1.0),
        if active {
            UiIconKind::EyeOpen
        } else {
            UiIconKind::EyeClosed
        },
        col,
    );
    resp.on_hover_text("Toggle Visibility").clicked()
}

/// UE5-style "Place Actors" draggable card tile with crisp vector icon and subtle drag-grip indicator.
/// Returns the `egui::Response` so callers start a 3D Viewport drag-and-drop on `drag_started()`!
pub fn draw_place_actor_card_v2(
    ui: &mut Ui,
    kind: ActorIconKind,
    accent: Color32,
    title: &str,
    tooltip: &str,
) -> egui::Response {
    let desired = Vec2::new(ui.available_width(), 34.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click_and_drag());
    let bg = if resp.dragged() || resp.is_pointer_button_down_on() {
        Color32::from_rgba_unmultiplied(
            theme::UE5_ACCENT.r(),
            theme::UE5_ACCENT.g(),
            theme::UE5_ACCENT.b(),
            195,
        )
    } else if resp.hovered() {
        Color32::from_rgb(50, 54, 62)
    } else {
        theme::UE5_CARD
    };
    let border = if resp.hovered() || resp.dragged() {
        accent
    } else {
        Color32::from_rgb(54, 54, 60)
    };
    let p = ui.painter();
    p.rect_filled(rect, Rounding::same(3.0), bg);
    p.rect_stroke(rect, Rounding::same(3.0), Stroke::new(1.0_f32, border));

    let icon_rect = Rect::from_min_size(rect.min + Vec2::new(6.0, 5.0), Vec2::new(24.0, 24.0));
    paint_actor_vector_icon(p, icon_rect, kind, accent);

    p.text(
        Pos2::new(icon_rect.right() + 8.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        title,
        egui::FontId::proportional(12.0),
        Color32::from_rgb(236, 238, 242),
    );

    // Crisp 2x3 drag-grip dots on the right (UE5 Drag-to-Viewport affordance)
    let gx = rect.right() - 15.0;
    let gy = rect.center().y;
    let grip_col = if resp.hovered() {
        Color32::from_gray(210)
    } else {
        Color32::from_gray(115)
    };
    for row in [-4.0_f32, 0.0, 4.0] {
        for col in [0.0_f32, 4.0] {
            p.circle_filled(Pos2::new(gx + col, gy + row), 1.15, grip_col);
        }
    }

    resp.on_hover_text(format!(
        "{}\nTrascina nella Viewport 3D per posizionarlo in scena",
        tooltip
    ))
}

/// Crisp RedDragonEngine circular emblem for the top-left menu bar.
pub fn draw_engine_emblem(ui: &mut Ui) {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(18.0, 18.0), Sense::hover());
    let p = ui.painter();
    let c = rect.center();
    p.circle_filled(c, 8.5, theme::UE5_BRAND_RED);
    p.circle_stroke(
        c,
        8.5,
        Stroke::new(1.0_f32, Color32::from_rgb(255, 130, 96)),
    );
    // Inner crisp dragon-diamond mark
    let pts = vec![
        Pos2::new(c.x, c.y - 4.8),
        Pos2::new(c.x + 4.2, c.y),
        Pos2::new(c.x, c.y + 4.8),
        Pos2::new(c.x - 4.2, c.y),
    ];
    p.add(egui::Shape::convex_polygon(
        pts,
        Color32::WHITE,
        Stroke::NONE,
    ));
    resp.on_hover_text("RedDragonEngine Editor");
}

/// Legacy signature kept for compatibility.
#[allow(dead_code)]
pub fn draw_place_actor_card(ui: &mut Ui, icon: &str, title: &str, subtitle: &str) -> bool {
    let desired = Vec2::new(ui.available_width(), 34.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());
    let bg = if resp.is_pointer_button_down_on() {
        theme::UE5_ACCENT
    } else if resp.hovered() {
        Color32::from_rgb(50, 52, 58)
    } else {
        theme::UE5_CARD
    };
    let p = ui.painter();
    p.rect_filled(rect, 3.0, bg);
    p.rect_stroke(rect, 3.0, Stroke::new(1.0_f32, theme::UE5_BORDER));

    let icon_rect = Rect::from_min_size(rect.min + Vec2::new(6.0, 5.0), Vec2::new(24.0, 24.0));
    p.rect_filled(icon_rect, 3.0, theme::UE5_BG_DARK);
    p.text(
        icon_rect.center(),
        egui::Align2::CENTER_CENTER,
        icon,
        egui::FontId::proportional(12.0),
        Color32::from_rgb(230, 232, 238),
    );
    p.text(
        Pos2::new(icon_rect.right() + 8.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        title,
        egui::FontId::proportional(12.0),
        Color32::WHITE,
    );
    resp.on_hover_text(subtitle).clicked()
}

/// Draw a UE5 Content Browser folder tile with customizable tint color, returning `egui::Response`
/// so callers can attach right-click context menus (Rename, Set Color, Favorite, Show in Explorer, Delete).
pub fn draw_ue5_folder_tile_colored(
    ui: &mut Ui,
    name: &str,
    color: Color32,
    selected: bool,
) -> egui::Response {
    let view_mode = ui.ctx().data(|d| {
        d.get_temp::<ContentViewMode>(egui::Id::new(CB_VIEW_MODE_ID))
            .unwrap_or_default()
    });

    match view_mode {
        ContentViewMode::List => {
            let size = Vec2::new(235.0, 26.0);
            let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
            let p = ui.painter();
            let bg = if selected {
                Color32::from_rgb(32, 62, 100)
            } else if resp.hovered() {
                Color32::from_rgb(42, 46, 55)
            } else {
                Color32::from_rgb(28, 31, 37)
            };
            p.rect_filled(rect, Rounding::same(4.0), bg);
            p.rect_stroke(
                rect,
                Rounding::same(4.0),
                Stroke::new(
                    1.0_f32,
                    if selected {
                        theme::UE5_ACCENT
                    } else {
                        theme::UE5_BORDER
                    },
                ),
            );
            let stripe = Rect::from_min_size(rect.min, Vec2::new(4.0, rect.height()));
            p.rect_filled(
                stripe,
                Rounding {
                    nw: 4.0,
                    sw: 4.0,
                    ne: 0.0,
                    se: 0.0,
                },
                color,
            );
            // Mini folder icon
            let f_body =
                Rect::from_min_size(rect.min + Vec2::new(10.0, 8.0), Vec2::new(16.0, 11.0));
            let f_tab = Rect::from_min_size(rect.min + Vec2::new(10.0, 5.0), Vec2::new(7.0, 4.0));
            p.rect_filled(f_tab, 1.0, color.linear_multiply(0.8));
            p.rect_filled(f_body, 2.0, color);
            p.text(
                Pos2::new(f_body.right() + 8.0, rect.center().y),
                egui::Align2::LEFT_CENTER,
                name,
                egui::FontId::proportional(11.0),
                Color32::WHITE,
            );
            p.text(
                Pos2::new(rect.right() - 6.0, rect.center().y),
                egui::Align2::RIGHT_CENTER,
                "Folder",
                egui::FontId::proportional(9.5),
                Color32::from_gray(155),
            );
            return resp;
        }
        ContentViewMode::Columns => {
            let row_w = ui.available_width().max(420.0);
            let size = Vec2::new(row_w, 24.0);
            let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
            let p = ui.painter();
            let bg = if selected {
                Color32::from_rgb(32, 62, 100)
            } else if resp.hovered() {
                Color32::from_rgb(42, 46, 56)
            } else {
                Color32::from_rgb(25, 28, 33)
            };
            p.rect_filled(rect, Rounding::same(2.0), bg);
            p.line_segment(
                [
                    Pos2::new(rect.left(), rect.bottom()),
                    Pos2::new(rect.right(), rect.bottom()),
                ],
                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(64, 68, 76, 80)),
            );
            // Column 1: Folder Badge
            let badge_r =
                Rect::from_min_size(rect.min + Vec2::new(6.0, 3.0), Vec2::new(40.0, 18.0));
            p.rect_filled(badge_r, Rounding::same(3.0), color);
            p.text(
                badge_r.center(),
                egui::Align2::CENTER_CENTER,
                "DIR",
                egui::FontId::monospace(9.5),
                Color32::from_rgb(20, 22, 26),
            );
            // Column 2: Folder Name
            p.text(
                Pos2::new(rect.left() + 60.0, rect.center().y),
                egui::Align2::LEFT_CENTER,
                name,
                egui::FontId::proportional(11.5),
                Color32::WHITE,
            );
            // Column 3: Type
            let col3_x = rect.left() + (row_w * 0.56).max(240.0);
            p.text(
                Pos2::new(col3_x, rect.center().y),
                egui::Align2::LEFT_CENTER,
                "Folder",
                egui::FontId::proportional(10.5),
                Color32::from_rgb(218, 192, 118),
            );
            // Column 4: Color Dot
            p.circle_filled(Pos2::new(rect.right() - 16.0, rect.center().y), 4.0, color);
            return resp;
        }
        ContentViewMode::Grid => {}
    }

    let (rect, resp) = ui.allocate_exact_size(Vec2::new(78.0, 72.0), Sense::click());
    let p = ui.painter();
    if selected || resp.hovered() {
        p.rect_filled(
            rect,
            4.0,
            if selected {
                Color32::from_rgba_unmultiplied(0, 112, 224, 90)
            } else {
                Color32::from_rgba_unmultiplied(255, 255, 255, 18)
            },
        );
    }

    let body = Rect::from_min_size(rect.min + Vec2::new(12.0, 15.0), Vec2::new(54.0, 35.0));
    let tab = Rect::from_min_size(rect.min + Vec2::new(12.0, 9.0), Vec2::new(22.0, 8.0));
    p.rect_filled(tab, 2.0, color.linear_multiply(0.8));
    p.rect_filled(body, 3.0, color);
    p.rect_stroke(body, 3.0, Stroke::new(1.0_f32, color.linear_multiply(0.6)));

    let short = if name.len() > 11 {
        format!("{}..", &name[..9])
    } else {
        name.to_string()
    };
    p.text(
        Pos2::new(rect.center().x, rect.bottom() - 10.0),
        egui::Align2::CENTER_CENTER,
        short,
        egui::FontId::proportional(10.5),
        Color32::from_rgb(224, 226, 232),
    );
    resp
}

/// Modern UE5 Content Browser Asset Thumbnail Card:
/// - Top dark thumbnail preview box with icon (or optional material sphere preview)
/// - 3px UE5 asset-type color stripe
/// - Asset name & subtle type subtitle
///
/// Returns `egui::Response` so callers can handle click, double-click, hover tooltips, and context menus.
/// Content Browser asset view layout mode (UE5: Tiles/Grid, List, Columns).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ContentViewMode {
    #[default]
    Grid,
    List,
    Columns,
}

pub const CB_VIEW_MODE_ID: &str = "ue5_cb_view_mode";

pub fn draw_ue5_asset_tile(
    ui: &mut Ui,
    name: &str,
    asset_type: &str,
    icon: &str,
    stripe_color: Color32,
    swatch_preview: Option<Color32>,
    selected: bool,
) -> egui::Response {
    let view_mode = ui.ctx().data(|d| {
        d.get_temp::<ContentViewMode>(egui::Id::new(CB_VIEW_MODE_ID))
            .unwrap_or_default()
    });

    match view_mode {
        ContentViewMode::List => {
            use egui::{Align2, FontId};
            let size = Vec2::new(235.0, 26.0);
            let (rect, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
            let p = ui.painter();
            let bg = if selected {
                Color32::from_rgb(32, 62, 100)
            } else if resp.hovered() {
                Color32::from_rgb(42, 46, 55)
            } else {
                Color32::from_rgb(28, 31, 37)
            };
            p.rect_filled(rect, Rounding::same(4.0), bg);
            p.rect_stroke(
                rect,
                Rounding::same(4.0),
                Stroke::new(
                    1.0_f32,
                    if selected {
                        theme::UE5_ACCENT
                    } else {
                        theme::UE5_BORDER
                    },
                ),
            );
            let stripe = Rect::from_min_size(rect.min, Vec2::new(4.0, rect.height()));
            p.rect_filled(
                stripe,
                Rounding {
                    nw: 4.0,
                    sw: 4.0,
                    ne: 0.0,
                    se: 0.0,
                },
                swatch_preview.unwrap_or(stripe_color),
            );
            let is_bp = matches!(icon, "BP" | "BPI" | "BFL" | "STR" | "ENM" | "WBP");
            let badge_r = Rect::from_min_size(
                rect.min + Vec2::new(8.0, 4.0),
                Vec2::new(if is_bp { 20.0 } else { 34.0 }, 18.0),
            );
            if is_bp {
                paint_blueprint_class_icon(p, badge_r, asset_type, stripe_color);
            } else {
                p.rect_filled(
                    badge_r,
                    Rounding::same(3.0),
                    Color32::from_rgba_unmultiplied(
                        stripe_color.r(),
                        stripe_color.g(),
                        stripe_color.b(),
                        65,
                    ),
                );
                p.text(
                    badge_r.center(),
                    Align2::CENTER_CENTER,
                    icon,
                    FontId::monospace(9.5),
                    Color32::WHITE,
                );
            }
            p.text(
                Pos2::new(badge_r.right() + 7.0, rect.center().y),
                Align2::LEFT_CENTER,
                name,
                FontId::proportional(11.0),
                Color32::WHITE,
            );
            p.text(
                Pos2::new(rect.right() - 6.0, rect.center().y),
                Align2::RIGHT_CENTER,
                asset_type,
                FontId::proportional(9.5),
                Color32::from_gray(155),
            );
            return resp;
        }
        ContentViewMode::Columns => {
            use egui::{Align2, FontId};
            let row_w = ui.available_width().max(420.0);
            let size = Vec2::new(row_w, 24.0);
            let (rect, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
            let p = ui.painter();
            let bg = if selected {
                Color32::from_rgb(32, 62, 100)
            } else if resp.hovered() {
                Color32::from_rgb(42, 46, 56)
            } else {
                Color32::from_rgb(25, 28, 33)
            };
            p.rect_filled(rect, Rounding::same(2.0), bg);
            p.line_segment(
                [
                    Pos2::new(rect.left(), rect.bottom()),
                    Pos2::new(rect.right(), rect.bottom()),
                ],
                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(64, 68, 76, 80)),
            );
            // Column 1: Colored Badge or Blueprint Vector Icon
            let is_bp = matches!(icon, "BP" | "BPI" | "BFL" | "STR" | "ENM" | "WBP");
            let badge_r =
                Rect::from_min_size(rect.min + Vec2::new(6.0, 3.0), Vec2::new(40.0, 18.0));
            if is_bp {
                let ico_r =
                    Rect::from_min_size(rect.min + Vec2::new(6.0, 2.0), Vec2::new(20.0, 20.0));
                paint_blueprint_class_icon(p, ico_r, asset_type, stripe_color);
                p.text(
                    Pos2::new(ico_r.right() + 4.0, rect.center().y),
                    Align2::LEFT_CENTER,
                    icon,
                    FontId::monospace(8.5),
                    Color32::from_rgb(185, 205, 230),
                );
            } else {
                p.rect_filled(
                    badge_r,
                    Rounding::same(3.0),
                    swatch_preview.unwrap_or(stripe_color),
                );
                p.text(
                    badge_r.center(),
                    Align2::CENTER_CENTER,
                    icon,
                    FontId::monospace(9.5),
                    Color32::WHITE,
                );
            }
            // Column 2: Asset Name
            let col2_x = rect.left() + 60.0;
            p.text(
                Pos2::new(col2_x, rect.center().y),
                Align2::LEFT_CENTER,
                name,
                FontId::proportional(11.5),
                Color32::WHITE,
            );
            // Column 3: Asset Type
            let col3_x = rect.left() + (row_w * 0.56).max(240.0);
            p.text(
                Pos2::new(col3_x, rect.center().y),
                Align2::LEFT_CENTER,
                asset_type,
                FontId::proportional(10.5),
                Color32::from_rgb(168, 182, 202),
            );
            // Column 4: Color Dot / Status
            p.circle_filled(
                Pos2::new(rect.right() - 16.0, rect.center().y),
                4.0,
                stripe_color,
            );
            return resp;
        }
        ContentViewMode::Grid => {}
    }

    let size = Vec2::new(104.0, 114.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let p = ui.painter();

    let card_bg = if selected {
        Color32::from_rgb(32, 62, 100)
    } else if resp.hovered() {
        Color32::from_rgb(42, 46, 55)
    } else {
        theme::UE5_HEADER
    };
    let border_col = if selected {
        theme::UE5_ACCENT
    } else if resp.hovered() {
        stripe_color
    } else {
        theme::UE5_BORDER
    };

    p.rect_filled(rect, Rounding::same(6.0), card_bg);
    p.rect_stroke(rect, Rounding::same(6.0), Stroke::new(1.0_f32, border_col));

    // Top thumbnail preview area
    let thumb_rect = Rect::from_min_size(
        rect.min + Vec2::new(2.0, 2.0),
        Vec2::new(size.x - 4.0, 62.0),
    );
    p.rect_filled(
        thumb_rect,
        Rounding {
            nw: 5.0,
            ne: 5.0,
            sw: 0.0,
            se: 0.0,
        },
        theme::UE5_BG_DARKEST,
    );

    if let Some(swatch) = swatch_preview {
        // Material preview sphere
        p.circle_filled(thumb_rect.center(), 20.0, swatch);
        p.circle_filled(
            thumb_rect.center() + Vec2::new(-6.0, -6.0),
            6.0,
            Color32::from_rgba_unmultiplied(255, 255, 255, 75),
        );
        p.circle_stroke(
            thumb_rect.center(),
            20.0,
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 50)),
        );
    } else if matches!(icon, "BP" | "BPI" | "BFL" | "STR" | "ENM" | "WBP") {
        // Subtle UE5 blueprint grid inside thumbnail
        let grid_col = Color32::from_rgba_unmultiplied(
            stripe_color.r(),
            stripe_color.g(),
            stripe_color.b(),
            22,
        );
        let step = 12.0;
        let mut gx = thumb_rect.left() + step;
        while gx < thumb_rect.right() {
            p.line_segment(
                [
                    Pos2::new(gx, thumb_rect.top()),
                    Pos2::new(gx, thumb_rect.bottom()),
                ],
                Stroke::new(1.0_f32, grid_col),
            );
            gx += step;
        }
        let mut gy = thumb_rect.top() + step;
        while gy < thumb_rect.bottom() {
            p.line_segment(
                [
                    Pos2::new(thumb_rect.left(), gy),
                    Pos2::new(thumb_rect.right(), gy),
                ],
                Stroke::new(1.0_f32, grid_col),
            );
            gy += step;
        }
        let ico_rect = Rect::from_center_size(thumb_rect.center(), Vec2::new(42.0, 42.0));
        paint_blueprint_class_icon(p, ico_rect, asset_type, stripe_color);
        // Tiny corner tag (BP / BPI / BFL / STR / ENM / WBP)
        p.text(
            Pos2::new(thumb_rect.right() - 4.0, thumb_rect.top() + 3.0),
            egui::Align2::RIGHT_TOP,
            icon,
            egui::FontId::monospace(8.5),
            Color32::from_rgba_unmultiplied(215, 228, 245, 175),
        );
    } else {
        // Crisp geometric icon badge
        let badge_rect = Rect::from_center_size(thumb_rect.center(), Vec2::new(36.0, 36.0));
        p.rect_filled(
            badge_rect,
            Rounding::same(8.0),
            stripe_color.linear_multiply(0.28),
        );
        p.rect_stroke(
            badge_rect,
            Rounding::same(8.0),
            Stroke::new(1.2_f32, stripe_color),
        );
        p.text(
            badge_rect.center(),
            egui::Align2::CENTER_CENTER,
            icon,
            egui::FontId::proportional(15.0),
            Color32::WHITE,
        );
    }

    // 3px UE5 asset-type color stripe
    let stripe_rect = Rect::from_min_size(
        Pos2::new(rect.left() + 2.0, thumb_rect.bottom()),
        Vec2::new(size.x - 4.0, 3.0),
    );
    p.rect_filled(stripe_rect, Rounding::ZERO, stripe_color);

    // UTF-8 safe truncated asset name
    let short_name = if name.chars().count() > 14 {
        let prefix: String = name.chars().take(12).collect();
        format!("{}..", prefix)
    } else {
        name.to_string()
    };
    p.text(
        Pos2::new(rect.left() + 7.0, stripe_rect.bottom() + 13.0),
        egui::Align2::LEFT_CENTER,
        short_name,
        egui::FontId::proportional(11.5),
        Color32::WHITE,
    );

    // UTF-8 safe subtle asset type subtitle
    let short_type = if asset_type.chars().count() > 16 {
        let prefix: String = asset_type.chars().take(14).collect();
        format!("{}..", prefix)
    } else {
        asset_type.to_string()
    };
    p.text(
        Pos2::new(rect.left() + 7.0, rect.bottom() - 10.0),
        egui::Align2::LEFT_CENTER,
        short_type,
        egui::FontId::proportional(9.5),
        Color32::from_rgb(155, 162, 175),
    );

    resp
}

/// Modular dockable/floating/OS-popout panel header styled like OrangeEngine / UE5 panel tabs.
/// Returns `true` if the user clicked **`OS`** to pop this panel out into a real native Windows OS window!
#[allow(dead_code)]
pub fn draw_modular_panel_header(
    ui: &mut Ui,
    title: &str,
    is_floating: &mut bool,
    is_visible: &mut bool,
) -> bool {
    let mut pop_out_os = false;
    egui::Frame::none()
        .fill(theme::UE5_BG_DARKEST)
        .inner_margin(egui::Margin::symmetric(6.0, 4.0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.colored_label(theme::UE5_ACCENT, "▪");
                ui.label(
                    egui::RichText::new(title)
                        .size(12.0)
                        .strong()
                        .color(Color32::from_rgb(232, 234, 238)),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new("×")
                                    .size(12.0)
                                    .color(theme::UE5_TEXT_MUTED),
                            )
                            .frame(false),
                        )
                        .on_hover_text("Hide Panel")
                        .clicked()
                    {
                        *is_visible = false;
                    }
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new("OS")
                                    .size(10.0)
                                    .color(theme::UE5_TEXT_MUTED),
                            )
                            .frame(false),
                        )
                        .on_hover_text("Pop Out into Native OS Window")
                        .clicked()
                    {
                        pop_out_os = true;
                    }
                    let dock_lbl = if *is_floating { "Dock" } else { "Float" };
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new(dock_lbl)
                                    .size(10.0)
                                    .color(theme::UE5_TEXT_MUTED),
                            )
                            .frame(false),
                        )
                        .on_hover_text("Toggle Docked / Floating")
                        .clicked()
                    {
                        *is_floating = !*is_floating;
                    }
                });
            });
        });
    ui.add_space(2.0);
    pop_out_os
}

/// Smooth quartic-eased window open animation (`0.0 -> 1.0` over 240ms) for modern UE5 fade-in & subtle border glow.
/// Automatically detects re-opening even when called conditionally (`if show_win { ... }`), so EVERY floating
/// tool window animates smoothly on every open!
pub fn animate_window_open(ui_ctx: &egui::Context, key: &str, is_open: bool) -> (f32, egui::Frame) {
    let now = ui_ctx.input(|i| i.time);
    let cur_frame = ui_ctx.cumulative_pass_nr();
    let state_id = egui::Id::new(("win_anim_v2", key));

    let raw = if !is_open {
        ui_ctx.data_mut(|d| d.remove::<(u64, f64)>(state_id));
        0.0_f32
    } else {
        let start_t = ui_ctx.data_mut(|d| {
            let prev = d.get_temp::<(u64, f64)>(state_id);
            let st = match prev {
                Some((last_f, s)) if cur_frame <= last_f.saturating_add(2) => s,
                _ => now,
            };
            d.insert_temp(state_id, (cur_frame, st));
            st
        });
        let u = ((now - start_t) / 0.24).clamp(0.0, 1.0) as f32;
        if u < 1.0 {
            ui_ctx.request_repaint();
        }
        u
    };

    // Smooth ease-out quartic: 1 - (1 - u)^4 (snappy start, silky settle)
    let t = 1.0 - (1.0 - raw).powi(4);
    let glow_mix = (1.0 - t).clamp(0.0, 1.0);
    let border_col = Color32::from_rgb(
        (theme::UE5_BORDER.r() as f32 * (1.0 - glow_mix) + theme::UE5_ACCENT.r() as f32 * glow_mix)
            as u8,
        (theme::UE5_BORDER.g() as f32 * (1.0 - glow_mix) + theme::UE5_ACCENT.g() as f32 * glow_mix)
            as u8,
        (theme::UE5_BORDER.b() as f32 * (1.0 - glow_mix) + theme::UE5_ACCENT.b() as f32 * glow_mix)
            as u8,
    );
    let bg = Color32::from_rgba_unmultiplied(
        theme::UE5_PANEL.r(),
        theme::UE5_PANEL.g(),
        theme::UE5_PANEL.b(),
        (t * 252.0).clamp(18.0, 255.0) as u8,
    );
    let frame = egui::Frame::window(&ui_ctx.style())
        .fill(bg)
        .stroke(Stroke::new(1.0 + glow_mix * 0.9, border_col));
    (t, frame)
}

/// Smooth ease-out-cubic slide progress (`0.0 -> 1.0` open, `1.0 -> 0.0` close) for docked UE5 panels
/// (Content Drawer, Left Place Actors Dock, Right Outliner/Details Dock).
pub fn animate_panel_slide(
    ui_ctx: &egui::Context,
    key: &str,
    is_open: bool,
    duration_s: f32,
) -> f32 {
    let raw = ui_ctx.animate_bool_with_time(
        egui::Id::new(("panel_slide_anim", key)),
        is_open,
        duration_s,
    );
    if raw > 0.0 && raw < 1.0 {
        ui_ctx.request_repaint();
    }
    // Smooth ease-out-cubic on open, ease-in-out on close
    if is_open {
        1.0 - (1.0 - raw).powi(3)
    } else {
        raw * raw * (3.0 - 2.0 * raw)
    }
}

/// Smooth 190ms UE5 fade-in transition whenever switching between Document Tabs
/// (Blueprint, Niagara VFX, Material Editor, MetaSound, AnimBP, Behavior Tree, Project Settings).
pub fn animate_tab_transition(ui_ctx: &egui::Context, tab_key: &str) -> f32 {
    let now = ui_ctx.input(|i| i.time);
    let state_id = egui::Id::new("ue5_active_tab_anim_state");
    let start_t = ui_ctx.data_mut(|d| {
        let prev = d.get_temp::<(String, f64)>(state_id);
        match prev {
            Some((k, st)) if k == tab_key => st,
            _ => {
                d.insert_temp(state_id, (tab_key.to_string(), now));
                now
            }
        }
    });
    let u = ((now - start_t) / 0.19).clamp(0.0, 1.0) as f32;
    if u < 1.0 {
        ui_ctx.request_repaint();
    }
    1.0 - (1.0 - u).powi(3)
}

/// Signature UE5 accent color for every Blueprint parent class & asset type.
pub fn blueprint_class_accent(class_hint: &str) -> Color32 {
    let h = class_hint.to_ascii_lowercase();
    if h.contains("character") || h.contains("survivor") || h.contains("zombie") {
        Color32::from_rgb(56, 168, 250) // Sky Blue (Character)
    } else if h.contains("pawn") {
        Color32::from_rgb(46, 186, 184) // Teal-Cyan (Pawn)
    } else if h.contains("playercontroller") {
        Color32::from_rgb(94, 126, 248) // Indigo (PlayerController)
    } else if h.contains("aicontroller") || h.contains("behavior") {
        Color32::from_rgb(156, 94, 246) // Purple (AIController)
    } else if h.contains("gamemode") {
        Color32::from_rgb(54, 198, 122) // Emerald (GameModeBase)
    } else if h.contains("gameinstance") {
        Color32::from_rgb(236, 170, 52) // Gold (Global GameInstance)
    } else if h.contains("playerstart") {
        Color32::from_rgb(68, 220, 124) // Bright Green (PlayerStart)
    } else if h.contains("component") {
        Color32::from_rgb(234, 140, 58) // Orange-Amber (ActorComponent / SceneComponent)
    } else if h.contains("camera") {
        Color32::from_rgb(56, 192, 242) // Cyan (Camera)
    } else if h.contains("light") {
        Color32::from_rgb(246, 200, 70) // Warm Gold (Light)
    } else if h.contains("trigger") || h.contains("volume") {
        Color32::from_rgb(168, 102, 246) // Violet (Trigger / Volume)
    } else if h.contains("interface") || h.contains("bpi") {
        Color32::from_rgb(56, 198, 214) // Aqua (Blueprint Interface)
    } else if h.contains("function") || h.contains("bfl") {
        Color32::from_rgb(74, 156, 192) // Slate Teal (Function Library)
    } else if h.contains("struct") || h.contains("str") {
        Color32::from_rgb(96, 134, 202) // Blue-Grey (Struct)
    } else if h.contains("enum") || h.contains("enm") {
        Color32::from_rgb(72, 186, 134) // Mint (Enum)
    } else if h.contains("widget") || h.contains("wbp") {
        Color32::from_rgb(228, 100, 150) // Coral-Pink (Widget Blueprint)
    } else if h.contains("staticmesh") {
        Color32::from_rgb(94, 154, 214) // Steel Blue (StaticMeshActor)
    } else if h.contains("object") {
        Color32::from_rgb(122, 138, 162) // Soft Slate (UObject)
    } else {
        Color32::from_rgb(44, 132, 224) // Classic UE5 Actor Blue
    }
}

/// Paints a crisp, distinctive UE5-style vector icon for any Blueprint class type
/// (used in Pick Parent Class cards, Class Inheritance Tree, and Content Browser Grid/List/Columns!).
pub fn paint_blueprint_class_icon(
    p: &egui::Painter,
    rect: Rect,
    class_hint: &str,
    accent: Color32,
) {
    let s = rect.width().min(rect.height());
    let c = rect.center();
    let rnd = (s * 0.20).clamp(3.0, 8.0);

    // Rich rounded badge background with subtle inner highlight
    let bg = Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 54);
    p.rect_filled(rect, Rounding::same(rnd), bg);
    p.rect_stroke(
        rect,
        Rounding::same(rnd),
        Stroke::new((s * 0.045).clamp(1.0, 1.6), accent),
    );

    let fg = Color32::WHITE;
    let soft = Color32::from_rgba_unmultiplied(255, 255, 255, 165);
    let sw = (s * 0.065).clamp(1.1, 2.2);
    let st = Stroke::new(sw, fg);
    let h = class_hint.to_ascii_lowercase();

    if h.contains("character") || h.contains("survivor") || h.contains("zombie") {
        // Stylized Humanoid Character silhouette (head + torso + arms + legs)
        let hr = s * 0.12;
        p.circle_filled(c + Vec2::new(0.0, -s * 0.24), hr, fg);
        p.line_segment(
            [c + Vec2::new(0.0, -s * 0.11), c + Vec2::new(0.0, s * 0.10)],
            Stroke::new(sw * 1.4, fg),
        );
        p.line_segment(
            [
                c + Vec2::new(-s * 0.21, -s * 0.03),
                c + Vec2::new(s * 0.21, -s * 0.07),
            ],
            st,
        );
        p.line_segment(
            [
                c + Vec2::new(0.0, s * 0.09),
                c + Vec2::new(-s * 0.16, s * 0.30),
            ],
            st,
        );
        p.line_segment(
            [
                c + Vec2::new(0.0, s * 0.09),
                c + Vec2::new(s * 0.17, s * 0.28),
            ],
            st,
        );
    } else if h.contains("pawn") {
        // Classic Chess Pawn silhouette (head + collar + flared body + pedestal)
        p.circle_filled(c + Vec2::new(0.0, -s * 0.22), s * 0.125, fg);
        p.line_segment(
            [
                c + Vec2::new(-s * 0.13, -s * 0.07),
                c + Vec2::new(s * 0.13, -s * 0.07),
            ],
            st,
        );
        let body = vec![
            c + Vec2::new(-s * 0.08, -s * 0.05),
            c + Vec2::new(s * 0.08, -s * 0.05),
            c + Vec2::new(s * 0.18, s * 0.20),
            c + Vec2::new(-s * 0.18, s * 0.20),
        ];
        p.add(egui::Shape::convex_polygon(body, fg, Stroke::NONE));
        let base = Rect::from_min_max(
            c + Vec2::new(-s * 0.23, s * 0.20),
            c + Vec2::new(s * 0.23, s * 0.30),
        );
        p.rect_filled(base, Rounding::same(2.0), fg);
    } else if h.contains("playercontroller") {
        // Gamepad Controller (shell + D-pad + 2 action buttons)
        let body = Rect::from_center_size(c, Vec2::new(s * 0.62, s * 0.36));
        p.rect_stroke(body, Rounding::same(s * 0.14), st);
        // D-pad left
        let dp = c + Vec2::new(-s * 0.14, 0.0);
        p.line_segment(
            [
                dp + Vec2::new(-s * 0.07, 0.0),
                dp + Vec2::new(s * 0.07, 0.0),
            ],
            st,
        );
        p.line_segment(
            [
                dp + Vec2::new(0.0, -s * 0.07),
                dp + Vec2::new(0.0, s * 0.07),
            ],
            st,
        );
        // Action buttons right
        p.circle_filled(c + Vec2::new(s * 0.11, -s * 0.05), (s * 0.048).max(1.4), fg);
        p.circle_filled(
            c + Vec2::new(s * 0.19, s * 0.04),
            (s * 0.048).max(1.4),
            accent,
        );
    } else if h.contains("aicontroller") || h.contains("behavior") {
        // AI Neural Hub (central core + 4 connected satellite nodes)
        let pts = [
            c + Vec2::new(-s * 0.22, -s * 0.18),
            c + Vec2::new(s * 0.22, -s * 0.18),
            c + Vec2::new(-s * 0.22, s * 0.20),
            c + Vec2::new(s * 0.22, s * 0.20),
        ];
        for pt in &pts {
            p.line_segment([c, *pt], Stroke::new(sw * 0.8, soft));
            p.circle_filled(*pt, (s * 0.065).max(1.6), fg);
        }
        p.circle_filled(c, (s * 0.11).max(2.2), accent);
        p.circle_stroke(c, (s * 0.11).max(2.2), Stroke::new(sw * 0.9, fg));
    } else if h.contains("gamemode") {
        // GameMode Trophy / Crown
        let cup = vec![
            c + Vec2::new(-s * 0.22, -s * 0.22),
            c + Vec2::new(s * 0.22, -s * 0.22),
            c + Vec2::new(s * 0.14, s * 0.08),
            c + Vec2::new(-s * 0.14, s * 0.08),
        ];
        p.add(egui::Shape::convex_polygon(cup, fg, Stroke::NONE));
        p.line_segment(
            [c + Vec2::new(0.0, s * 0.08), c + Vec2::new(0.0, s * 0.22)],
            Stroke::new(sw * 1.3, fg),
        );
        p.line_segment(
            [
                c + Vec2::new(-s * 0.16, s * 0.24),
                c + Vec2::new(s * 0.16, s * 0.24),
            ],
            Stroke::new(sw * 1.4, fg),
        );
    } else if h.contains("gameinstance") {
        // Global Persistent Singleton Globe (circle + equator + meridian)
        let r = s * 0.28;
        p.circle_stroke(c, r, st);
        p.line_segment(
            [c + Vec2::new(-r, 0.0), c + Vec2::new(r, 0.0)],
            Stroke::new(sw * 0.85, soft),
        );
        p.line_segment(
            [c + Vec2::new(0.0, -r), c + Vec2::new(0.0, r)],
            Stroke::new(sw * 0.85, soft),
        );
        p.circle_stroke(c, r * 0.52, Stroke::new(sw * 0.75, accent));
    } else if h.contains("playerstart") {
        // Start Flag / Beacon
        p.line_segment(
            [
                c + Vec2::new(-s * 0.14, -s * 0.26),
                c + Vec2::new(-s * 0.14, s * 0.26),
            ],
            Stroke::new(sw * 1.2, fg),
        );
        let flag = vec![
            c + Vec2::new(-s * 0.12, -s * 0.26),
            c + Vec2::new(s * 0.24, -s * 0.14),
            c + Vec2::new(-s * 0.12, -s * 0.02),
        ];
        p.add(egui::Shape::convex_polygon(flag, fg, Stroke::NONE));
        p.line_segment(
            [
                c + Vec2::new(-s * 0.24, s * 0.26),
                c + Vec2::new(s * 0.12, s * 0.26),
            ],
            st,
        );
    } else if h.contains("component") {
        // Modular Gear / Cog Component
        let r = s * 0.18;
        p.circle_stroke(c, r, Stroke::new(sw * 1.3, fg));
        for i in 0..6 {
            let a = (i as f32 / 6.0) * std::f32::consts::TAU;
            let dir = Vec2::new(a.cos(), a.sin());
            p.line_segment(
                [c + dir * (r * 0.9), c + dir * (r * 1.55)],
                Stroke::new(sw * 1.3, fg),
            );
        }
        p.circle_filled(c, s * 0.06, accent);
    } else if h.contains("camera") {
        // Cinema Camera (body + lens triangle)
        let body =
            Rect::from_center_size(c + Vec2::new(-s * 0.08, 0.0), Vec2::new(s * 0.36, s * 0.26));
        p.rect_filled(body, Rounding::same(2.0), fg);
        let lens = vec![
            c + Vec2::new(s * 0.10, 0.0),
            c + Vec2::new(s * 0.28, -s * 0.14),
            c + Vec2::new(s * 0.28, s * 0.14),
        ];
        p.add(egui::Shape::convex_polygon(lens, soft, Stroke::NONE));
    } else if h.contains("light") {
        // Sunburst / Light Bulb
        p.circle_filled(c, s * 0.14, fg);
        for i in 0..8 {
            let a = (i as f32 / 8.0) * std::f32::consts::TAU;
            let dir = Vec2::new(a.cos(), a.sin());
            p.line_segment([c + dir * (s * 0.20), c + dir * (s * 0.30)], st);
        }
    } else if h.contains("trigger") || h.contains("volume") {
        // Trigger Volume Wireframe Box + Center Diamond
        let b = Rect::from_center_size(c, Vec2::splat(s * 0.52));
        p.rect_stroke(b, Rounding::same(2.0), st);
        let d = s * 0.12;
        let dia = vec![
            c + Vec2::new(0.0, -d),
            c + Vec2::new(d, 0.0),
            c + Vec2::new(0.0, d),
            c + Vec2::new(-d, 0.0),
        ];
        p.add(egui::Shape::convex_polygon(dia, fg, Stroke::NONE));
    } else if h.contains("interface") || h.contains("bpi") {
        // Blueprint Interface (two interlocking rings)
        p.circle_stroke(c + Vec2::new(-s * 0.10, 0.0), s * 0.16, st);
        p.circle_stroke(
            c + Vec2::new(s * 0.10, 0.0),
            s * 0.16,
            Stroke::new(sw, accent),
        );
    } else if h.contains("function") || h.contains("bfl") {
        // Function Library `f(x)` glyph
        p.text(
            c,
            egui::Align2::CENTER_CENTER,
            "f(x)",
            egui::FontId::monospace((s * 0.36).clamp(8.5, 16.0)),
            fg,
        );
    } else if h.contains("struct") || h.contains("str") {
        // Struct: 3 stacked data bars
        for (i, col) in [(-0.16, fg), (0.0, soft), (0.16, accent)] {
            let r =
                Rect::from_center_size(c + Vec2::new(0.0, s * i), Vec2::new(s * 0.48, s * 0.09));
            p.rect_filled(r, Rounding::same(1.5), col);
        }
    } else if h.contains("enum") || h.contains("enm") {
        // Enum: 3 bulleted rows
        for i in [-0.16_f32, 0.0, 0.16] {
            p.circle_filled(c + Vec2::new(-s * 0.18, s * i), (s * 0.045).max(1.3), fg);
            p.line_segment(
                [
                    c + Vec2::new(-s * 0.08, s * i),
                    c + Vec2::new(s * 0.22, s * i),
                ],
                st,
            );
        }
    } else if h.contains("widget") || h.contains("wbp") {
        // Widget UI Frame with header bar & button
        let f = Rect::from_center_size(c, Vec2::new(s * 0.56, s * 0.44));
        p.rect_stroke(f, Rounding::same(2.5), st);
        p.line_segment(
            [
                Pos2::new(f.left(), f.top() + s * 0.12),
                Pos2::new(f.right(), f.top() + s * 0.12),
            ],
            Stroke::new(sw * 0.9, soft),
        );
        let btn =
            Rect::from_center_size(c + Vec2::new(0.0, s * 0.08), Vec2::new(s * 0.26, s * 0.11));
        p.rect_filled(btn, Rounding::same(2.0), fg);
    } else if h.contains("object") {
        // Base UObject Sphere with highlight glint
        p.circle_stroke(c, s * 0.25, st);
        p.circle_filled(
            c + Vec2::new(-s * 0.08, -s * 0.08),
            (s * 0.06).max(1.5),
            soft,
        );
    } else {
        // Classic UE5 3D Isometric Cube (Actor / StaticMeshActor / Default Blueprint)
        let r = s * 0.28;
        let top = c + Vec2::new(0.0, -r);
        let mid = c;
        let bot = c + Vec2::new(0.0, r);
        let ul = c + Vec2::new(-r * 0.88, -r * 0.46);
        let ur = c + Vec2::new(r * 0.88, -r * 0.46);
        let ll = c + Vec2::new(-r * 0.88, r * 0.46);
        let lr = c + Vec2::new(r * 0.88, r * 0.46);
        // Subtle lit top face
        p.add(egui::Shape::convex_polygon(
            vec![top, ur, mid, ul],
            Color32::from_rgba_unmultiplied(255, 255, 255, 75),
            Stroke::NONE,
        ));
        // Outer hexagon + inner Y-edges
        for (a, b) in [
            (top, ur),
            (ur, lr),
            (lr, bot),
            (bot, ll),
            (ll, ul),
            (ul, top),
            (ul, mid),
            (ur, mid),
            (mid, bot),
        ] {
            p.line_segment([a, b], st);
        }
    }
}
