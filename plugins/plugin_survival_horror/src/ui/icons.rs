//! Vector-Drawn Resident Evil Remake Item Icons, Animated ECG Monitor & Brushed-Chrome Roller.

use crate::{HealthStatus, RemakeItemKind};
use egui::{Align2, Color32, FontId, Pos2, Rect, Stroke, Vec2};

#[inline]
pub fn sk(w: f32, c: Color32) -> Stroke {
    Stroke::new(w, c)
}
pub fn draw_gothic_corner_ornaments(
    painter: &egui::Painter,
    rect: Rect,
    arm: f32,
    bronze: Color32,
    accent: Color32,
) {
    let corners = [
        (rect.left_top(), Vec2::new(1.0, 0.0), Vec2::new(0.0, 1.0)),
        (rect.right_top(), Vec2::new(-1.0, 0.0), Vec2::new(0.0, 1.0)),
        (
            rect.left_bottom(),
            Vec2::new(1.0, 0.0),
            Vec2::new(0.0, -1.0),
        ),
        (
            rect.right_bottom(),
            Vec2::new(-1.0, 0.0),
            Vec2::new(0.0, -1.0),
        ),
    ];
    for (pt, dx, dy) in corners {
        let p_in = pt + (dx + dy) * 3.0;
        painter.line_segment([p_in, p_in + dx * arm], sk(1.8, bronze));
        painter.line_segment([p_in, p_in + dy * arm], sk(1.8, bronze));
        let p_in2 = pt + (dx + dy) * 6.5;
        painter.line_segment([p_in2, p_in2 + dx * (arm * 0.55)], sk(1.0, accent));
        painter.line_segment([p_in2, p_in2 + dy * (arm * 0.55)], sk(1.0, accent));
        // Embossed gothic diamond rivet
        let dc = pt + (dx + dy) * 5.0;
        let d = 2.6_f32;
        let diamond = vec![
            Pos2::new(dc.x, dc.y - d),
            Pos2::new(dc.x + d, dc.y),
            Pos2::new(dc.x, dc.y + d),
            Pos2::new(dc.x - d, dc.y),
        ];
        painter.add(egui::Shape::convex_polygon(diamond, bronze, Stroke::NONE));
    }
}

pub fn draw_remake_ecg_monitor(
    painter: &egui::Painter,
    rect: Rect,
    status: HealthStatus,
    phase: f32,
) {
    // Aged tarnished-bronze & blackened-iron seismograph chassis
    painter.rect_filled(rect, 3.0, Color32::from_rgb(26, 22, 21));
    painter.rect_stroke(rect, 3.0, sk(1.9, Color32::from_rgb(154, 128, 86)));
    painter.rect_stroke(
        rect.shrink(2.5),
        2.0,
        sk(1.0, Color32::from_rgb(58, 48, 38)),
    );

    // Left mechanical needle housing + vertical status bar
    let needle_w = 34.0;
    let strip_rect = Rect::from_min_max(
        Pos2::new(rect.left() + needle_w, rect.top() + 7.0),
        Pos2::new(rect.right() - 8.0, rect.bottom() - 24.0),
    );
    let wave_col = match status {
        HealthStatus::Fine => Color32::from_rgb(44, 178, 78),
        HealthStatus::Caution => Color32::from_rgb(222, 162, 32),
        HealthStatus::Danger => Color32::from_rgb(214, 42, 46),
        HealthStatus::Poison => Color32::from_rgb(166, 74, 212),
    };
    painter.rect_filled(
        Rect::from_min_size(
            rect.min + Vec2::new(6.0, 12.0),
            Vec2::new(7.0, strip_rect.height() - 10.0),
        ),
        2.0,
        wave_col,
    );

    // Warm olive-parchment seismograph paper strip
    painter.rect_filled(strip_rect, 1.0, Color32::from_rgb(138, 144, 130));
    let grid_col = Color32::from_rgba_unmultiplied(64, 72, 62, 120);
    for gx in 1..12 {
        let x = strip_rect.left() + strip_rect.width() * (gx as f32 / 12.0);
        painter.line_segment(
            [
                Pos2::new(x, strip_rect.top()),
                Pos2::new(x, strip_rect.bottom()),
            ],
            sk(0.7, grid_col),
        );
    }
    for gy in 1..6 {
        let y = strip_rect.top() + strip_rect.height() * (gy as f32 / 6.0);
        painter.line_segment(
            [
                Pos2::new(strip_rect.left(), y),
                Pos2::new(strip_rect.right(), y),
            ],
            sk(0.7, grid_col),
        );
    }

    // Real-time scrolling ECG waveform (P-QRS-T complex!)
    let samples = 64;
    let mut pts = Vec::with_capacity(samples);
    let mid_y = strip_rect.center().y;
    let amp = strip_rect.height() * 0.36;
    for s in 0..samples {
        let u = s as f32 / (samples - 1) as f32;
        let x = strip_rect.left() + u * strip_rect.width();
        let t = (u * 2.2 + phase) % 1.0;
        let v = if (0.12..0.20).contains(&t) {
            ((t - 0.12) / 0.08 * std::f32::consts::PI).sin() * 0.22
        } else if (0.28..0.32).contains(&t) {
            -((t - 0.28) / 0.04) * 0.30
        } else if (0.32..0.38).contains(&t) {
            let p = (t - 0.32) / 0.06;
            if p < 0.5 {
                -0.30 + p * 2.6
            } else {
                1.0 - (p - 0.5) * 3.1
            }
        } else if (0.38..0.42).contains(&t) {
            -0.55 + ((t - 0.38) / 0.04) * 0.55
        } else if (0.52..0.64).contains(&t) {
            ((t - 0.52) / 0.12 * std::f32::consts::PI).sin() * 0.34
        } else {
            0.0
        };
        pts.push(Pos2::new(
            x,
            (mid_y - v * amp).clamp(strip_rect.top() + 2.0, strip_rect.bottom() - 2.0),
        ));
    }
    painter.add(egui::Shape::line(pts.clone(), sk(1.8, wave_col)));

    // Mechanical stylus needle tracking the left edge of the wave
    if let Some(&first_pt) = pts.first() {
        painter.line_segment(
            [
                Pos2::new(rect.left() + 16.0, mid_y),
                Pos2::new(first_pt.x + 12.0, first_pt.y),
            ],
            sk(2.0, Color32::from_rgb(204, 208, 210)),
        );
    }

    // Subtle diagonal glass specular reflection over the ECG strip
    painter.line_segment(
        [
            Pos2::new(strip_rect.left() + 8.0, strip_rect.top() + 3.0),
            Pos2::new(strip_rect.left() + 42.0, strip_rect.bottom() - 3.0),
        ],
        sk(8.0, Color32::from_rgba_unmultiplied(255, 250, 235, 16)),
    );

    // Bottom antique engraved status plate (`Fine` / `Caution` / `Danger` / `Poison`)
    let plate = Rect::from_min_max(
        Pos2::new(strip_rect.left(), strip_rect.bottom() + 3.0),
        Pos2::new(strip_rect.right(), rect.bottom() - 4.0),
    );
    painter.rect_filled(plate, 1.5, Color32::from_rgb(186, 174, 150));
    painter.rect_stroke(plate, 1.5, sk(1.0, Color32::from_rgb(92, 78, 56)));
    painter.text(
        plate.center(),
        Align2::CENTER_CENTER,
        status.label().to_uppercase(),
        FontId::proportional(12.5),
        Color32::from_rgb(24, 18, 16),
    );
}

pub fn draw_metallic_roller(painter: &egui::Painter, rect: Rect) {
    draw_metallic_roller_animated(painter, rect, 0.0);
}

/// Animated Resident Evil Remake brushed-steel & antique-brass typewriter platen roller
/// with scrolling machined ridges and specular chrome band that visibly spins on navigation!
pub fn draw_metallic_roller_animated(painter: &egui::Painter, rect: Rect, spin_phase: f32) {
    // 5-band cylindrical brushed steel & gunmetal shading
    let shift = (spin_phase.sin() * 0.08).clamp(-0.08, 0.08);
    let bands = [
        (
            0.00,
            (0.20 + shift).clamp(0.08, 0.30),
            Color32::from_rgb(56, 52, 48),
        ),
        (
            (0.20 + shift).clamp(0.08, 0.30),
            (0.44 + shift).clamp(0.28, 0.56),
            Color32::from_rgb(186, 182, 174),
        ),
        (
            (0.44 + shift).clamp(0.28, 0.56),
            0.72,
            Color32::from_rgb(92, 86, 80),
        ),
        (0.72, 1.00, Color32::from_rgb(24, 22, 20)),
    ];
    for (a, b, col) in bands {
        let r = Rect::from_min_max(
            Pos2::new(rect.left() + 10.0, rect.top() + rect.height() * a),
            Pos2::new(rect.right() - 10.0, rect.top() + rect.height() * b),
        );
        painter.rect_filled(r, 0.0, col);
    }
    // Scrolling horizontal machined roller grooves (gives convincing physical rotation!)
    for g in 0..4 {
        let u = ((g as f32 * 0.25) + spin_phase * 0.12).rem_euclid(1.0);
        let gy = rect.top() + u * rect.height();
        let alpha = ((u * std::f32::consts::PI).sin() * 75.0) as u8;
        painter.line_segment(
            [
                Pos2::new(rect.left() + 12.0, gy),
                Pos2::new(rect.right() - 12.0, gy),
            ],
            sk(1.0, Color32::from_rgba_unmultiplied(16, 14, 12, alpha)),
        );
    }
    // Antique brass end-cap collars + mechanical hinge pins
    for x in [rect.left(), rect.right() - 11.0] {
        let cap = Rect::from_min_size(
            Pos2::new(x, rect.top() - 2.0),
            Vec2::new(11.0, rect.height() + 4.0),
        );
        painter.rect_filled(cap, 2.0, Color32::from_rgb(164, 134, 92));
        painter.rect_stroke(cap, 2.0, sk(1.1, Color32::from_rgb(48, 36, 24)));
    }
}

/// Vector-drawn Resident Evil Remake item icons (crisp at any DPI, zero external PNG dependencies!).
pub fn draw_remake_item_icon(painter: &egui::Painter, rect: Rect, kind: RemakeItemKind) {
    let c = rect.center();
    let s = rect.width().min(rect.height());
    match kind {
        RemakeItemKind::Handgun => {
            // Samurai Edge silhouette (slide + barrel + grip + trigger guard)
            let slide = Rect::from_center_size(
                c + Vec2::new(-s * 0.04, -s * 0.14),
                Vec2::new(s * 0.88, s * 0.22),
            );
            let grip = Rect::from_center_size(
                c + Vec2::new(s * 0.24, s * 0.16),
                Vec2::new(s * 0.24, s * 0.44),
            );
            let guard = Rect::from_center_size(
                c + Vec2::new(s * 0.02, s * 0.06),
                Vec2::new(s * 0.22, s * 0.16),
            );
            painter.rect_filled(grip, 2.0, Color32::from_rgb(66, 56, 48));
            painter.rect_stroke(guard, 2.0, sk(1.5, Color32::from_rgb(132, 138, 146)));
            painter.rect_filled(slide, 1.5, Color32::from_rgb(122, 128, 136));
            painter.rect_stroke(slide, 1.5, sk(1.0, Color32::from_rgb(200, 206, 214)));
        }
        RemakeItemKind::CombatKnife | RemakeItemKind::DefenseDagger => {
            let blade_col = if kind == RemakeItemKind::CombatKnife {
                Color32::from_rgb(196, 204, 214)
            } else {
                Color32::from_rgb(164, 198, 224)
            };
            let tip = c + Vec2::new(-s * 0.44, -s * 0.34);
            let mid = c + Vec2::new(s * 0.12, s * 0.08);
            let hilt = c + Vec2::new(s * 0.42, s * 0.32);
            painter.line_segment([tip, mid], sk(4.2, blade_col));
            painter.line_segment([mid, hilt], sk(5.5, Color32::from_rgb(76, 62, 52)));
            painter.line_segment(
                [mid + Vec2::new(-5.0, 6.0), mid + Vec2::new(6.0, -5.0)],
                sk(2.4, Color32::from_rgb(184, 174, 132)),
            );
        }
        RemakeItemKind::HandgunAmmo => {
            let bx = Rect::from_center_size(c, Vec2::new(s * 0.72, s * 0.56));
            painter.rect_filled(bx, 2.0, Color32::from_rgb(128, 44, 42));
            painter.rect_stroke(bx, 2.0, sk(1.2, Color32::from_rgb(206, 178, 118)));
            painter.text(
                c,
                Align2::CENTER_CENTER,
                "9mm",
                FontId::monospace((s * 0.22).clamp(9.0, 14.0)),
                Color32::from_rgb(238, 224, 180),
            );
        }
        RemakeItemKind::GreenHerb => {
            draw_herb_leaves(painter, c, s, Color32::from_rgb(66, 186, 86), None, None)
        }
        RemakeItemKind::RedHerb => {
            draw_herb_leaves(painter, c, s, Color32::from_rgb(202, 56, 62), None, None)
        }
        RemakeItemKind::BlueHerb => {
            draw_herb_leaves(painter, c, s, Color32::from_rgb(76, 128, 218), None, None)
        }
        RemakeItemKind::MixedHerbGG | RemakeItemKind::MixedHerbGGG => {
            draw_herb_leaves(
                painter,
                c,
                s,
                Color32::from_rgb(62, 206, 92),
                Some(Color32::from_rgb(124, 232, 138)),
                None,
            );
        }
        RemakeItemKind::MixedHerbGR => {
            draw_herb_leaves(
                painter,
                c,
                s,
                Color32::from_rgb(66, 186, 86),
                Some(Color32::from_rgb(214, 62, 68)),
                None,
            );
        }
        RemakeItemKind::MixedHerbGB => {
            draw_herb_leaves(
                painter,
                c,
                s,
                Color32::from_rgb(66, 186, 86),
                Some(Color32::from_rgb(76, 128, 218)),
                None,
            );
        }
        RemakeItemKind::MixedHerbGRB => {
            draw_herb_leaves(
                painter,
                c,
                s,
                Color32::from_rgb(66, 186, 86),
                Some(Color32::from_rgb(214, 62, 68)),
                Some(Color32::from_rgb(76, 128, 218)),
            );
        }
        RemakeItemKind::FirstAidSpray => {
            let can =
                Rect::from_center_size(c + Vec2::new(0.0, s * 0.06), Vec2::new(s * 0.36, s * 0.66));
            painter.rect_filled(can, 4.0, Color32::from_rgb(206, 212, 218));
            painter.rect_filled(
                Rect::from_center_size(
                    c + Vec2::new(0.0, -s * 0.32),
                    Vec2::new(s * 0.22, s * 0.14),
                ),
                2.0,
                Color32::from_rgb(56, 152, 92),
            );
            painter.text(
                can.center(),
                Align2::CENTER_CENTER,
                "+",
                FontId::proportional((s * 0.34).clamp(12.0, 20.0)),
                Color32::from_rgb(198, 44, 48),
            );
        }
        RemakeItemKind::FlashGrenade => {
            let body = Rect::from_center_size(c, Vec2::new(s * 0.34, s * 0.62));
            painter.rect_filled(body, 5.0, Color32::from_rgb(112, 124, 118));
            painter.rect_stroke(body, 5.0, sk(1.2, Color32::from_rgb(228, 214, 122)));
        }
        RemakeItemKind::InkRibbon => {
            painter.circle_filled(
                c + Vec2::new(-s * 0.20, 0.0),
                s * 0.20,
                Color32::from_rgb(48, 52, 58),
            );
            painter.circle_filled(
                c + Vec2::new(s * 0.20, 0.0),
                s * 0.20,
                Color32::from_rgb(48, 52, 58),
            );
            painter.circle_stroke(
                c + Vec2::new(-s * 0.20, 0.0),
                s * 0.20,
                sk(1.4, Color32::from_rgb(168, 174, 182)),
            );
            painter.circle_stroke(
                c + Vec2::new(s * 0.20, 0.0),
                s * 0.20,
                sk(1.4, Color32::from_rgb(168, 174, 182)),
            );
        }
        RemakeItemKind::MansionKey => {
            let gold = Color32::from_rgb(212, 184, 102);
            painter.circle_stroke(c + Vec2::new(-s * 0.24, 0.0), s * 0.16, sk(2.4, gold));
            painter.line_segment(
                [c + Vec2::new(-s * 0.08, 0.0), c + Vec2::new(s * 0.38, 0.0)],
                sk(2.8, gold),
            );
            painter.line_segment(
                [
                    c + Vec2::new(s * 0.22, 0.0),
                    c + Vec2::new(s * 0.22, s * 0.14),
                ],
                sk(2.4, gold),
            );
            painter.line_segment(
                [
                    c + Vec2::new(s * 0.34, 0.0),
                    c + Vec2::new(s * 0.34, s * 0.14),
                ],
                sk(2.4, gold),
            );
        }
        RemakeItemKind::Photo => {
            // Vintage Polaroid / Sepia Portrait Photograph
            let frame = Rect::from_center_size(c, Vec2::new(s * 0.66, s * 0.78));
            painter.rect_filled(frame, 2.0, Color32::from_rgb(228, 222, 206));
            painter.rect_stroke(frame, 2.0, sk(1.3, Color32::from_rgb(138, 128, 110)));
            let inner = Rect::from_min_max(
                Pos2::new(frame.left() + s * 0.06, frame.top() + s * 0.06),
                Pos2::new(frame.right() - s * 0.06, frame.bottom() - s * 0.18),
            );
            painter.rect_filled(inner, 1.0, Color32::from_rgb(44, 38, 36));
            // Portrait head + shoulders silhouette inside the photograph
            let pc = inner.center();
            painter.circle_filled(
                pc + Vec2::new(0.0, -s * 0.08),
                s * 0.11,
                Color32::from_rgb(184, 168, 148),
            );
            let shoulders = Rect::from_center_size(
                pc + Vec2::new(0.0, s * 0.12),
                Vec2::new(s * 0.34, s * 0.18),
            );
            painter.rect_filled(shoulders, 5.0, Color32::from_rgb(156, 140, 122));
            // Subtle handwritten scribble line on bottom white Polaroid margin
            painter.line_segment(
                [
                    Pos2::new(frame.left() + s * 0.12, frame.bottom() - s * 0.08),
                    Pos2::new(frame.right() - s * 0.14, frame.bottom() - s * 0.08),
                ],
                sk(1.2, Color32::from_rgb(112, 92, 86)),
            );
        }
    }
}

fn draw_herb_leaves(
    painter: &egui::Painter,
    c: Pos2,
    s: f32,
    c1: Color32,
    c2: Option<Color32>,
    c3: Option<Color32>,
) {
    let r = s * 0.18;
    painter.circle_filled(c + Vec2::new(-r * 0.9, r * 0.2), r, c1);
    painter.circle_filled(c + Vec2::new(r * 0.9, r * 0.2), r, c2.unwrap_or(c1));
    painter.circle_filled(c + Vec2::new(0.0, -r * 0.8), r, c3.unwrap_or(c1));
    painter.line_segment(
        [c + Vec2::new(0.0, r * 0.4), c + Vec2::new(0.0, r * 1.9)],
        sk(2.0, Color32::from_rgb(86, 134, 72)),
    );
}
