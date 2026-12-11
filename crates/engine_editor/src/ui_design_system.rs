//! Reusable Heavy-Metal Anime UI Design System (`engine_editor::ui_design_system`).
//!
//! Provides asymmetric chamfered/angled metallic panels, brushstroke accents,
//! gradient & delayed-damage health bars, segmented energy bars, compact boss HUDs,
//! animated mission trackers, and location banners.

use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, Vec2};

/// Core Palermo Night Heavy-Metal Anime Palette.
pub struct MetalAnimePalette;

impl MetalAnimePalette {
    pub const CHARCOAL: Color32 = Color32::from_rgba_premultiplied(11, 13, 20, 232);
    pub const ANTHRACITE: Color32 = Color32::from_rgb(20, 23, 34);
    pub const ANTHRACITE_LIGHT: Color32 = Color32::from_rgb(36, 41, 58);
    pub const STEEL_BORDER: Color32 = Color32::from_rgba_premultiplied(74, 82, 108, 195);
    pub const AMBER: Color32 = Color32::from_rgb(255, 158, 61);
    pub const ELECTRIC_PURPLE: Color32 = Color32::from_rgb(122, 86, 214);
    pub const MAGENTA: Color32 = Color32::from_rgb(235, 92, 66);
    pub const CRIMSON: Color32 = Color32::from_rgb(214, 34, 58);
    pub const CRIMSON_DARK: Color32 = Color32::from_rgb(52, 14, 22);
    pub const CYAN: Color32 = Color32::from_rgb(36, 196, 235);
    pub const SILVER: Color32 = Color32::from_rgb(196, 204, 224);
    pub const WHITE: Color32 = Color32::from_rgb(246, 248, 255);
    pub const GOLD: Color32 = Color32::from_rgb(245, 188, 62);
    pub const DAMAGE_TRAIL: Color32 = Color32::from_rgb(255, 178, 72);
    pub const HEAL_FLASH: Color32 = Color32::from_rgb(76, 235, 148);
}

/// Draws an asymmetric chamfered/angled metallic panel (top-left & bottom-right diagonal cuts + inner bevel).
pub fn draw_angled_panel(
    painter: &Painter,
    rect: Rect,
    cut_tl: f32,
    cut_br: f32,
    fill: Color32,
    border: Color32,
    border_w: f32,
) {
    let pts = vec![
        Pos2::new(rect.left() + cut_tl, rect.top()),
        Pos2::new(rect.right(), rect.top()),
        Pos2::new(rect.right(), rect.bottom() - cut_br),
        Pos2::new(rect.right() - cut_br, rect.bottom()),
        Pos2::new(rect.left(), rect.bottom()),
        Pos2::new(rect.left(), rect.top() + cut_tl),
    ];
    painter.add(Shape::convex_polygon(pts.clone(), fill, Stroke::NONE));
    // Subtle metallic top highlight strip
    painter.line_segment(
        [
            Pos2::new(rect.left() + cut_tl + 2.0, rect.top() + 1.5),
            Pos2::new(rect.right() - 4.0, rect.top() + 1.5),
        ],
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(220, 225, 255, 48)),
    );
    let mut closed = pts;
    closed.push(closed[0]);
    painter.add(Shape::line(closed, Stroke::new(border_w, border)));
}

/// Draws a skewed/parallelogram bar background + delayed-damage trail + gradient fill.
#[allow(clippy::too_many_arguments)]
pub fn draw_slanted_health_bar(
    painter: &Painter,
    rect: Rect,
    skew_x: f32,
    hp_frac: f32,
    trail_frac: f32,
    fill_left: Color32,
    fill_right: Color32,
    bg_col: Color32,
    border_col: Color32,
    critical_pulse: f32,
) {
    let slant_poly = |x0: f32, x1: f32| -> Vec<Pos2> {
        vec![
            Pos2::new(x0 + skew_x, rect.top()),
            Pos2::new(x1 + skew_x, rect.top()),
            Pos2::new(x1, rect.bottom()),
            Pos2::new(x0, rect.bottom()),
        ]
    };
    let bg_pts = slant_poly(rect.left(), rect.right());
    painter.add(Shape::convex_polygon(bg_pts.clone(), bg_col, Stroke::NONE));

    let w = rect.width();
    // Delayed damage trail
    if trail_frac > hp_frac + 0.005 {
        let tx = rect.left() + w * trail_frac.clamp(0.0, 1.0);
        painter.add(Shape::convex_polygon(
            slant_poly(rect.left(), tx),
            MetalAnimePalette::DAMAGE_TRAIL,
            Stroke::NONE,
        ));
    }

    // Active HP fill (2-stop gradient approximation via two halves)
    let f = hp_frac.clamp(0.0, 1.0);
    if f > 0.004 {
        let fx = rect.left() + w * f;
        let mid_x = rect.left() + w * f * 0.5;
        painter.add(Shape::convex_polygon(
            slant_poly(rect.left(), mid_x),
            fill_left,
            Stroke::NONE,
        ));
        painter.add(Shape::convex_polygon(
            slant_poly(mid_x - 0.5, fx),
            fill_right,
            Stroke::NONE,
        ));
        // Gloss highlight along upper edge
        painter.line_segment(
            [
                Pos2::new(rect.left() + skew_x + 2.0, rect.top() + 2.0),
                Pos2::new(fx + skew_x - 2.0, rect.top() + 2.0),
            ],
            Stroke::new(1.2_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 95)),
        );
    }

    let mut closed = bg_pts;
    closed.push(closed[0]);
    let b_col = if critical_pulse > 0.01 {
        Color32::from_rgb(
            255,
            (60.0 + 160.0 * critical_pulse) as u8,
            (60.0 + 80.0 * critical_pulse) as u8,
        )
    } else {
        border_col
    };
    painter.add(Shape::line(
        closed,
        Stroke::new(1.3 + critical_pulse * 1.1, b_col),
    ));
}

/// Draws a segmented cyan/purple energy bar ("Furia Metal") with emissive highlight.
pub fn draw_segmented_energy_bar(
    painter: &Painter,
    rect: Rect,
    skew_x: f32,
    energy_frac: f32,
    segments: usize,
    ult_ready: bool,
    t_now: f32,
) {
    let segs = segments.max(4);
    let gap = 3.0;
    let seg_w = (rect.width() - gap * (segs - 1) as f32) / segs as f32;
    let filled_exact = energy_frac.clamp(0.0, 1.0) * segs as f32;

    for i in 0..segs {
        let x0 = rect.left() + i as f32 * (seg_w + gap);
        let x1 = x0 + seg_w;
        let pts = vec![
            Pos2::new(x0 + skew_x, rect.top()),
            Pos2::new(x1 + skew_x, rect.top()),
            Pos2::new(x1, rect.bottom()),
            Pos2::new(x0, rect.bottom()),
        ];
        painter.add(Shape::convex_polygon(
            pts.clone(),
            Color32::from_rgb(20, 14, 38),
            Stroke::NONE,
        ));

        let seg_fill = (filled_exact - i as f32).clamp(0.0, 1.0);
        if seg_fill > 0.02 {
            let fx = x0 + seg_w * seg_fill;
            let fpts = vec![
                Pos2::new(x0 + skew_x, rect.top()),
                Pos2::new(fx + skew_x, rect.top()),
                Pos2::new(fx, rect.bottom()),
                Pos2::new(x0, rect.bottom()),
            ];
            let col = if ult_ready {
                let p = 0.78 + 0.22 * (t_now * 6.0 + i as f32 * 0.4).sin();
                Color32::from_rgb((215.0 * p) as u8, (64.0 * p) as u8, 255)
            } else if i % 2 == 0 {
                MetalAnimePalette::CYAN
            } else {
                MetalAnimePalette::ELECTRIC_PURPLE
            };
            painter.add(Shape::convex_polygon(fpts, col, Stroke::NONE));
        }

        let mut closed = pts;
        closed.push(closed[0]);
        painter.add(Shape::line(
            closed,
            Stroke::new(0.9_f32, Color32::from_rgba_unmultiplied(185, 130, 255, 130)),
        ));
    }
}

/// Compact, aggressive Top-Center Boss Bar (460..520 px wide at 1080p, scaled cleanly).
#[allow(clippy::too_many_arguments)]
pub fn draw_compact_boss_bar(
    painter: &Painter,
    vp: Rect,
    ui_scale: f32,
    boss_name: &str,
    boss_level: u32,
    is_boss: bool,
    hp: f32,
    max_hp: f32,
    trail_frac: f32,
    appear_alpha: f32,
) {
    let bw = (460.0 * ui_scale).clamp(270.0, (vp.width() * 0.30).max(270.0));
    let bh = (62.0 * ui_scale).clamp(52.0, 76.0);
    let bx = vp.center().x - bw * 0.5;
    let by = vp.top() + 54.0;
    let card = Rect::from_min_size(Pos2::new(bx, by), Vec2::new(bw, bh));

    let accent = if is_boss {
        MetalAnimePalette::GOLD
    } else {
        MetalAnimePalette::MAGENTA
    };
    let bg = Color32::from_rgba_unmultiplied(12, 9, 22, (238.0 * appear_alpha) as u8);
    draw_angled_panel(painter, card, 14.0, 14.0, bg, accent, 1.8);

    // Category emblem diamond on left
    let icon_c = Pos2::new(card.left() + 24.0, card.top() + 22.0);
    let r = 10.0;
    painter.add(Shape::convex_polygon(
        vec![
            icon_c + Vec2::new(0.0, -r),
            icon_c + Vec2::new(r, 0.0),
            icon_c + Vec2::new(0.0, r),
            icon_c + Vec2::new(-r, 0.0),
        ],
        if is_boss {
            MetalAnimePalette::CRIMSON
        } else {
            MetalAnimePalette::ELECTRIC_PURPLE
        },
        Stroke::new(1.5_f32, accent),
    ));
    painter.text(
        icon_c,
        Align2::CENTER_CENTER,
        if is_boss { "★" } else { "⚔" },
        FontId::proportional(11.0),
        MetalAnimePalette::WHITE,
    );

    let title = if is_boss {
        format!("LIV.{}  •  {}", boss_level, boss_name.to_uppercase())
    } else {
        format!("BERSAGLIO  •  {}", boss_name)
    };
    painter.text(
        Pos2::new(card.left() + 42.0, card.top() + 13.0),
        Align2::LEFT_CENTER,
        title,
        FontId::proportional(12.0 * ui_scale),
        if is_boss {
            Color32::from_rgb(255, 228, 128)
        } else {
            MetalAnimePalette::WHITE
        },
    );

    let hp_frac = (hp / max_hp.max(1.0)).clamp(0.0, 1.0);
    painter.text(
        Pos2::new(card.right() - 16.0, card.top() + 13.0),
        Align2::RIGHT_CENTER,
        format!(
            "{:.0} / {:.0}  ({:.0}%)",
            hp.max(0.0),
            max_hp,
            hp_frac * 100.0
        ),
        FontId::proportional(10.5 * ui_scale),
        MetalAnimePalette::SILVER,
    );

    let bar_r = Rect::from_min_size(
        Pos2::new(card.left() + 18.0, card.top() + 31.0),
        Vec2::new(bw - 36.0, 17.0 * ui_scale),
    );
    draw_slanted_health_bar(
        painter,
        bar_r,
        7.0,
        hp_frac,
        trail_frac,
        if is_boss {
            Color32::from_rgb(220, 28, 72)
        } else {
            Color32::from_rgb(210, 38, 125)
        },
        if is_boss {
            Color32::from_rgb(255, 165, 38)
        } else {
            Color32::from_rgb(255, 72, 165)
        },
        MetalAnimePalette::CRIMSON_DARK,
        accent,
        0.0,
    );

    // Phase divider ticks at 33% and 66% for bosses
    if is_boss {
        for p in [0.33_f32, 0.66_f32] {
            let tx = bar_r.left() + bar_r.width() * p;
            painter.line_segment(
                [
                    Pos2::new(tx + 7.0, bar_r.top()),
                    Pos2::new(tx, bar_r.bottom()),
                ],
                Stroke::new(1.5_f32, Color32::from_rgba_unmultiplied(15, 10, 24, 210)),
            );
        }
    }
}
