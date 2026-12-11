//! Interactive WYSIWYG 2D Canvas, 8-Handle Resize, Snap Guides & Runtime UMG Overlay Renderer.

use super::{
    anchor_point_in_rect, paint_gradient_rect, snap_val, to_color32, PreviewAnim, ResizeMode,
    UiDesignerState,
};
use crate::theme;
use egui::{Color32, Pos2, Rect, Rounding, Sense, Shape, Stroke, Vec2};
use engine_core::EngineContext;
use engine_ui::{ShapeKind, UiColor, UiDrawCommand, UiTree, WidgetKind};
pub(super) fn draw_wysiwyg_canvas(
    ui: &mut egui::Ui,
    tree: &mut UiTree,
    state: &mut UiDesignerState,
    ctx: &EngineContext,
    size: Vec2,
) {
    let (outer_rect, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let painter = ui.painter_at(outer_rect);

    painter.rect_filled(outer_rect, Rounding::same(4.0), theme::UE5_BG_DARKEST);
    if state.show_grid {
        let step = 20.0;
        let mut x = outer_rect.left();
        while x < outer_rect.right() {
            painter.line_segment(
                [
                    Pos2::new(x, outer_rect.top()),
                    Pos2::new(x, outer_rect.bottom()),
                ],
                Stroke::new(1.0_f32, Color32::from_rgb(20, 22, 27)),
            );
            x += step;
        }
        let mut y = outer_rect.top();
        while y < outer_rect.bottom() {
            painter.line_segment(
                [
                    Pos2::new(outer_rect.left(), y),
                    Pos2::new(outer_rect.right(), y),
                ],
                Stroke::new(1.0_f32, Color32::from_rgb(20, 22, 27)),
            );
            y += step;
        }
    }

    let margin = 20.0;
    let avail_w = (outer_rect.width() - margin * 2.0).max(100.0);
    let avail_h = (outer_rect.height() - margin * 2.0).max(80.0);
    let fit_scale = (avail_w / state.screen_res[0])
        .min(avail_h / state.screen_res[1])
        .clamp(0.15, 1.0);
    let scale = state.zoom_override.unwrap_or(fit_scale);
    let scr_size = Vec2::new(state.screen_res[0] * scale, state.screen_res[1] * scale);
    let scr_rect = Rect::from_center_size(outer_rect.center(), scr_size);

    painter.rect_filled(scr_rect, Rounding::ZERO, Color32::from_rgb(24, 27, 34));
    painter.rect_stroke(
        scr_rect,
        Rounding::ZERO,
        Stroke::new(1.5_f32, Color32::from_rgb(80, 140, 210)),
    );
    painter.text(
        scr_rect.left_top() + Vec2::new(4.0, -10.0),
        egui::Align2::LEFT_CENTER,
        format!(
            "Screen {:.0}x{:.0} ({:.0}%)",
            state.screen_res[0],
            state.screen_res[1],
            scale * 100.0
        ),
        egui::FontId::proportional(10.0),
        Color32::from_rgb(130, 175, 230),
    );

    // Optional UE5 90% Title Safe Zone Overlay
    if state.show_safe_zone {
        let safe = scr_rect.shrink2(Vec2::new(scr_rect.width() * 0.05, scr_rect.height() * 0.05));
        painter.rect_stroke(
            safe,
            Rounding::ZERO,
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(245, 185, 55, 150)),
        );
        painter.text(
            safe.right_top() + Vec2::new(-4.0, 8.0),
            egui::Align2::RIGHT_CENTER,
            "Title Safe 90%",
            egui::FontId::proportional(9.0),
            Color32::from_rgba_unmultiplied(245, 185, 55, 180),
        );
    }

    let cmds = tree.build_draw_list(state.screen_res[0], state.screen_res[1]);

    // Render all widgets (applying live PreviewAnim to selected widget if playing)
    for cmd in &cmds {
        let mut anim_cmd = cmd.clone();
        let mut anim_dx = 0.0;
        let mut anim_scale = 1.0;
        if state.anim_playing && state.selected_widget == Some(cmd.widget_id) {
            let t = (state.anim_time / 0.8).clamp(0.0, 1.0);
            match state.preview_anim {
                PreviewAnim::FadeIn => anim_cmd.opacity *= t,
                PreviewAnim::SlideLeft => anim_dx = -(1.0 - t) * 80.0,
                PreviewAnim::Pulse => anim_scale = 1.0 + (state.anim_time * 6.0).sin() * 0.08,
                PreviewAnim::None => {}
            }
        }
        let w = cmd.resolved_rect.width * cmd.style.scale[0] * anim_scale * scale;
        let h = cmd.resolved_rect.height * cmd.style.scale[1] * anim_scale * scale;
        let r = Rect::from_min_size(
            Pos2::new(
                scr_rect.left() + (cmd.resolved_rect.x + anim_dx) * scale,
                scr_rect.top() + cmd.resolved_rect.y * scale,
            ),
            Vec2::new(w, h),
        );
        paint_ui_draw_cmd(
            ui, &painter, scr_rect, r, &anim_cmd, tree, ctx, false, scale,
        );
        if state.show_outlines {
            painter.rect_stroke(
                r,
                0.0,
                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(64, 212, 224, 150)),
            );
        }
    }

    // Smart Center Snap Guide tracking
    let mut snap_center_x = false;
    let mut snap_center_y = false;

    // Direct Pointer Interaction (Select / Drag-Move / 3-Handle Resize)
    if let Some(pointer) = ui.input(|i| i.pointer.interact_pos()) {
        let primary_down = ui.input(|i| i.pointer.primary_down());
        let primary_pressed = ui.input(|i| i.pointer.primary_pressed());

        if !primary_down {
            state.dragging_widget = None;
            state.resizing_widget = None;
        }

        if primary_pressed && outer_rect.contains(pointer) {
            let mut hit_resize = false;
            if let Some(sel_id) = state.selected_widget {
                let locked = tree
                    .widgets
                    .get(&sel_id)
                    .map(|w| w.style.locked)
                    .unwrap_or(false);
                if !locked {
                    if let Some(cmd) = cmds.iter().find(|c| c.widget_id == sel_id) {
                        let r = Rect::from_min_size(
                            Pos2::new(
                                scr_rect.left() + cmd.resolved_rect.x * scale,
                                scr_rect.top() + cmd.resolved_rect.y * scale,
                            ),
                            Vec2::new(
                                cmd.resolved_rect.width * scale,
                                cmd.resolved_rect.height * scale,
                            ),
                        );
                        let br = Rect::from_center_size(r.right_bottom(), Vec2::splat(14.0));
                        let re = Rect::from_center_size(r.right_center(), Vec2::splat(12.0));
                        let be = Rect::from_center_size(r.center_bottom(), Vec2::splat(12.0));
                        if br.contains(pointer) {
                            state.push_undo(tree);
                            state.resizing_widget = Some((sel_id, ResizeMode::BottomRight));
                            hit_resize = true;
                        } else if re.contains(pointer) {
                            state.push_undo(tree);
                            state.resizing_widget = Some((sel_id, ResizeMode::RightEdge));
                            hit_resize = true;
                        } else if be.contains(pointer) {
                            state.push_undo(tree);
                            state.resizing_widget = Some((sel_id, ResizeMode::BottomEdge));
                            hit_resize = true;
                        }
                    }
                }
            }

            if !hit_resize {
                let mut picked = None;
                for cmd in cmds.iter().rev() {
                    if matches!(cmd.kind, WidgetKind::Canvas | WidgetKind::HudLayer) {
                        continue;
                    }
                    let r = Rect::from_min_size(
                        Pos2::new(
                            scr_rect.left() + cmd.resolved_rect.x * scale,
                            scr_rect.top() + cmd.resolved_rect.y * scale,
                        ),
                        Vec2::new(
                            cmd.resolved_rect.width * scale,
                            cmd.resolved_rect.height * scale,
                        ),
                    );
                    if r.contains(pointer) {
                        picked = Some(cmd.widget_id);
                        break;
                    }
                }
                state.selected_widget = picked;
                if let Some(pid) = picked {
                    let locked = tree
                        .widgets
                        .get(&pid)
                        .map(|w| w.style.locked)
                        .unwrap_or(false);
                    if !locked {
                        state.push_undo(tree);
                        state.dragging_widget = Some(pid);
                    }
                }
            }
        }

        if resp.dragged() {
            let delta = ui.input(|i| i.pointer.delta()) / scale;
            if let Some((rid, mode)) = state.resizing_widget {
                if let Some(w) = tree.widgets.get_mut(&rid) {
                    match mode {
                        ResizeMode::BottomRight => {
                            w.rect.width =
                                snap_val((w.rect.width + delta.x).max(16.0), state.grid_snap);
                            w.rect.height =
                                snap_val((w.rect.height + delta.y).max(8.0), state.grid_snap);
                        }
                        ResizeMode::RightEdge => {
                            w.rect.width =
                                snap_val((w.rect.width + delta.x).max(16.0), state.grid_snap);
                        }
                        ResizeMode::BottomEdge => {
                            w.rect.height =
                                snap_val((w.rect.height + delta.y).max(8.0), state.grid_snap);
                        }
                    }
                }
            } else if let Some(did) = state.dragging_widget {
                if let Some(w) = tree.widgets.get_mut(&did) {
                    w.rect.x = snap_val(w.rect.x + delta.x, state.grid_snap);
                    w.rect.y = snap_val(w.rect.y + delta.y, state.grid_snap);
                    // Smart Center Snap detection
                    let cx = w.rect.x + w.rect.width * 0.5;
                    let cy = w.rect.y + w.rect.height * 0.5;
                    if (cx - state.screen_res[0] * 0.5).abs() < 10.0 {
                        snap_center_x = true;
                    }
                    if (cy - state.screen_res[1] * 0.5).abs() < 10.0 {
                        snap_center_y = true;
                    }
                }
            }
        }
    }

    // Draw Smart Center Snap Guides
    if snap_center_x {
        painter.line_segment(
            [
                Pos2::new(scr_rect.center().x, scr_rect.top()),
                Pos2::new(scr_rect.center().x, scr_rect.bottom()),
            ],
            Stroke::new(1.2_f32, Color32::from_rgb(0, 225, 255)),
        );
    }
    if snap_center_y {
        painter.line_segment(
            [
                Pos2::new(scr_rect.left(), scr_rect.center().y),
                Pos2::new(scr_rect.right(), scr_rect.center().y),
            ],
            Stroke::new(1.2_f32, Color32::from_rgb(0, 225, 255)),
        );
    }

    // Draw UE5 Selection Gizmo (8 Handles) + Golden Anchor Medallion
    if let Some(sel_id) = state.selected_widget {
        if let Some(cmd) = cmds.iter().find(|c| c.widget_id == sel_id) {
            let r = Rect::from_min_size(
                Pos2::new(
                    scr_rect.left() + cmd.resolved_rect.x * scale,
                    scr_rect.top() + cmd.resolved_rect.y * scale,
                ),
                Vec2::new(
                    cmd.resolved_rect.width * scale,
                    cmd.resolved_rect.height * scale,
                ),
            );
            let locked = cmd.style.locked;
            let frame_col = if locked {
                Color32::from_rgb(235, 165, 55)
            } else {
                theme::UE5_PLAY_GREEN
            };
            painter.rect_stroke(r, Rounding::ZERO, Stroke::new(1.5_f32, frame_col));

            if !locked {
                for (idx, pt) in [
                    r.left_top(),
                    r.center_top(),
                    r.right_top(),
                    r.left_center(),
                    r.right_center(),
                    r.left_bottom(),
                    r.center_bottom(),
                    r.right_bottom(),
                ]
                .iter()
                .enumerate()
                {
                    let hcol = if matches!(idx, 4 | 6 | 7) {
                        theme::UE5_ACCENT
                    } else {
                        Color32::WHITE
                    };
                    painter.rect_filled(Rect::from_center_size(*pt, Vec2::splat(6.5)), 1.0, hcol);
                }
            }

            if let Some(w) = tree.widgets.get(&sel_id) {
                let ap = anchor_point_in_rect(w.anchor, scr_rect);
                let gold = Color32::from_rgb(245, 200, 72);
                painter.line_segment(
                    [ap, r.left_top()],
                    Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(245, 200, 72, 130)),
                );
                painter.circle_filled(ap, 4.0, gold);
                painter.circle_stroke(ap, 7.0, Stroke::new(1.0_f32, gold));

                let lock_tag = if locked { " [LOCKED]" } else { "" };
                painter.text(
                    r.left_top() + Vec2::new(0.0, -9.0),
                    egui::Align2::LEFT_CENTER,
                    format!(
                        "{}{} ({:.0},{:.0}  {:.0}x{:.0})",
                        w.name, lock_tag, w.rect.x, w.rect.y, w.rect.width, w.rect.height
                    ),
                    egui::FontId::proportional(9.5),
                    frame_col,
                );
            }
        }
    }
}

/// Shared painter used by both the WYSIWYG UMG Designer Canvas AND the live 3D Viewport Overlay!
#[allow(clippy::too_many_arguments)]
fn paint_ui_draw_cmd(
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    vp_rect: Rect,
    r: Rect,
    cmd: &UiDrawCommand,
    tree: &UiTree,
    ctx: &EngineContext,
    interactive: bool,
    scale: f32,
) -> Option<String> {
    let mut fired_hook: Option<String> = None;
    let bg = to_color32(cmd.style.background, cmd.opacity);
    let grad_bot = cmd.style.gradient_end.map(|c| to_color32(c, cmd.opacity));
    let border = to_color32(cmd.style.border_color, cmd.opacity);
    let rad = cmd.style.corner_radius * scale;
    let bw = (cmd.style.border_width * scale).max(0.5);

    if cmd.style.shadow_enabled {
        let shadow_r = r.translate(Vec2::new(3.0 * scale, 4.0 * scale));
        painter.rect_filled(
            shadow_r,
            rad,
            Color32::from_rgba_unmultiplied(0, 0, 0, (115.0 * cmd.opacity) as u8),
        );
    }

    // WYSIWYG Resident Evil Remake Inventory & RE0 Main Menu Widget Blueprint skins inside the UMG Designer Canvas!
    #[cfg(feature = "plugin_survival_horror")]
    if !interactive
        && (crate::app::remake_inventory_ui::try_draw_remake_designer_widget(
            painter,
            cmd,
            r,
            scale,
            ui.input(|i| i.time) as f32,
        ) || crate::app::horror_main_menu::try_draw_horror_main_menu_designer_widget(
            painter,
            cmd,
            r,
            scale,
            ui.input(|i| i.time) as f32,
        ))
    {
        return None;
    }

    match &cmd.kind {
        WidgetKind::Modal {
            title,
            backdrop_opacity,
        } => {
            painter.rect_filled(
                vp_rect,
                0.0,
                Color32::from_rgba_unmultiplied(0, 0, 0, (backdrop_opacity * 255.0) as u8),
            );
            paint_gradient_rect(painter, r, rad, bg, grad_bot);
            painter.rect_stroke(r, rad, Stroke::new(bw, theme::UE5_ACCENT));
            let hdr = Rect::from_min_size(r.min, Vec2::new(r.width(), 26.0 * scale));
            painter.rect_filled(
                hdr,
                rad,
                to_color32(UiColor::rgba(0.14, 0.16, 0.22, 1.0), cmd.opacity),
            );
            painter.text(
                hdr.left_center() + Vec2::new(10.0 * scale, 0.0),
                egui::Align2::LEFT_CENTER,
                title,
                egui::FontId::proportional((12.5 * scale).max(8.0)),
                Color32::WHITE,
            );
        }
        WidgetKind::Window { title, .. } => {
            paint_gradient_rect(painter, r, rad, bg, grad_bot);
            painter.rect_stroke(r, rad, Stroke::new(bw, border));
            let hdr = Rect::from_min_size(r.min, Vec2::new(r.width(), 24.0 * scale));
            painter.rect_filled(hdr, rad, to_color32(UiColor::ACCENT, cmd.opacity * 0.85));
            painter.text(
                hdr.left_center() + Vec2::new(8.0 * scale, 0.0),
                egui::Align2::LEFT_CENTER,
                title,
                egui::FontId::proportional((12.0 * scale).max(8.0)),
                Color32::WHITE,
            );
        }
        WidgetKind::Panel { title } => {
            paint_gradient_rect(painter, r, rad, bg, grad_bot);
            painter.rect_stroke(r, rad, Stroke::new(bw, border));
            if let Some(t) = title {
                painter.text(
                    r.left_top() + Vec2::new(8.0 * scale, 12.0 * scale),
                    egui::Align2::LEFT_CENTER,
                    t,
                    egui::FontId::proportional((11.5 * scale).max(8.0)),
                    Color32::WHITE,
                );
            }
        }
        WidgetKind::HorizontalBox { .. }
        | WidgetKind::VerticalBox { .. }
        | WidgetKind::GridPanel { .. } => {
            if !interactive {
                painter.rect_stroke(
                    r,
                    rad,
                    Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(64, 196, 178, 120)),
                );
            }
        }
        WidgetKind::Button {
            label,
            on_click_hook,
        } => {
            let mut hovered = false;
            if interactive {
                let resp = ui.interact(r, ui.id().with(("hud_btn", cmd.widget_id)), Sense::click());
                hovered = resp.hovered();
                if resp.clicked() {
                    tree.trigger_click(cmd.widget_id, ctx);
                    fired_hook = Some(on_click_hook.clone());
                }
            }
            let hover_col = cmd
                .style
                .hover_color
                .map(|c| to_color32(c, cmd.opacity))
                .unwrap_or_else(|| to_color32(UiColor::ACCENT, cmd.opacity));
            if hovered {
                painter.rect_filled(r, rad, hover_col);
            } else {
                paint_gradient_rect(painter, r, rad, bg, grad_bot);
            }
            painter.rect_stroke(r, rad, Stroke::new(bw, border));
            painter.text(
                r.center(),
                egui::Align2::CENTER_CENTER,
                label,
                egui::FontId::proportional((12.0 * scale).max(8.0)),
                Color32::WHITE,
            );
        }
        WidgetKind::TextInput {
            text, placeholder, ..
        } => {
            painter.rect_filled(r, rad, theme::UE5_BG_DARKEST);
            painter.rect_stroke(r, rad, Stroke::new(bw, border));
            let (shown, col) = if text.is_empty() {
                (placeholder.as_str(), Color32::from_rgb(130, 136, 150))
            } else {
                (text.as_str(), Color32::WHITE)
            };
            painter.text(
                r.left_center() + Vec2::new(8.0 * scale, 0.0),
                egui::Align2::LEFT_CENTER,
                shown,
                egui::FontId::proportional((11.5 * scale).max(8.0)),
                col,
            );
        }
        WidgetKind::ComboBox {
            options,
            selected_index,
            ..
        } => {
            paint_gradient_rect(painter, r, rad, bg, grad_bot);
            painter.rect_stroke(r, rad, Stroke::new(bw, border));
            let cur = options
                .get(*selected_index)
                .map(|s| s.as_str())
                .unwrap_or("Select...");
            painter.text(
                r.left_center() + Vec2::new(8.0 * scale, 0.0),
                egui::Align2::LEFT_CENTER,
                cur,
                egui::FontId::proportional((11.5 * scale).max(8.0)),
                Color32::WHITE,
            );
            painter.text(
                r.right_center() - Vec2::new(10.0 * scale, 0.0),
                egui::Align2::RIGHT_CENTER,
                "v",
                egui::FontId::proportional((10.5 * scale).max(7.5)),
                Color32::LIGHT_GRAY,
            );
        }
        WidgetKind::ProgressBar {
            value,
            min,
            max,
            fill_color,
            show_label,
        } => {
            let frac = ((value - min) / (max - min).max(0.001)).clamp(0.0, 1.0);
            painter.rect_filled(r, rad, bg);
            let fill_r = Rect::from_min_size(r.min, Vec2::new(r.width() * frac, r.height()));
            painter.rect_filled(fill_r, rad, to_color32(*fill_color, cmd.opacity));
            painter.rect_stroke(r, rad, Stroke::new(bw, border));
            if *show_label {
                painter.text(
                    r.center(),
                    egui::Align2::CENTER_CENTER,
                    format!("{} {:.0}/{:.0}", cmd.name, value, max),
                    egui::FontId::proportional((11.0 * scale).max(7.5)),
                    Color32::WHITE,
                );
            }
        }
        WidgetKind::RadialGauge {
            value,
            min,
            max,
            fill_color,
            thickness,
            label,
        } => {
            let frac = ((value - min) / (max - min).max(0.001)).clamp(0.0, 1.0);
            let radius = (r.width().min(r.height()) * 0.5 - *thickness * scale * 0.6).max(6.0);
            let ring_w = (*thickness * scale).max(2.0);
            let center = r.center();
            painter.circle_stroke(center, radius, Stroke::new(ring_w, bg));
            let segs = 36;
            let active_segs = ((segs as f32) * frac).round() as usize;
            let arc_col = to_color32(*fill_color, cmd.opacity);
            for i in 0..active_segs {
                let a0 =
                    -std::f32::consts::FRAC_PI_2 + (i as f32 / segs as f32) * std::f32::consts::TAU;
                let a1 = -std::f32::consts::FRAC_PI_2
                    + ((i + 1) as f32 / segs as f32) * std::f32::consts::TAU;
                let p0 = center + Vec2::new(a0.cos() * radius, a0.sin() * radius);
                let p1 = center + Vec2::new(a1.cos() * radius, a1.sin() * radius);
                painter.line_segment([p0, p1], Stroke::new(ring_w, arc_col));
            }
            painter.text(
                center + Vec2::new(0.0, -5.0 * scale),
                egui::Align2::CENTER_CENTER,
                format!("{:.0}", value),
                egui::FontId::proportional((15.0 * scale).max(9.0)),
                Color32::WHITE,
            );
            painter.text(
                center + Vec2::new(0.0, 10.0 * scale),
                egui::Align2::CENTER_CENTER,
                label,
                egui::FontId::proportional((9.5 * scale).max(7.0)),
                Color32::LIGHT_GRAY,
            );
        }
        WidgetKind::Slider {
            value, min, max, ..
        } => {
            let frac = ((value - min) / (max - min).max(0.001)).clamp(0.0, 1.0);
            let track =
                Rect::from_center_size(r.center(), Vec2::new(r.width() - 8.0 * scale, 5.0 * scale));
            painter.rect_filled(track, 2.5 * scale, bg);
            let filled =
                Rect::from_min_size(track.min, Vec2::new(track.width() * frac, track.height()));
            painter.rect_filled(filled, 2.5 * scale, theme::UE5_ACCENT);
            let knob_x = track.left() + track.width() * frac;
            painter.circle_filled(
                Pos2::new(knob_x, track.center().y),
                7.0 * scale,
                Color32::WHITE,
            );
        }
        WidgetKind::Checkbox { checked, label, .. } => {
            let box_sz = (16.0 * scale).max(10.0);
            let box_r = Rect::from_min_size(
                Pos2::new(r.left(), r.center().y - box_sz * 0.5),
                Vec2::splat(box_sz),
            );
            painter.rect_filled(
                box_r,
                3.0 * scale,
                if *checked { theme::UE5_ACCENT } else { bg },
            );
            painter.rect_stroke(box_r, 3.0 * scale, Stroke::new(bw, border));
            if *checked {
                painter.text(
                    box_r.center(),
                    egui::Align2::CENTER_CENTER,
                    "v",
                    egui::FontId::proportional((11.0 * scale).max(8.0)),
                    Color32::WHITE,
                );
            }
            painter.text(
                Pos2::new(box_r.right() + 6.0 * scale, r.center().y),
                egui::Align2::LEFT_CENTER,
                label,
                egui::FontId::proportional((11.5 * scale).max(8.0)),
                Color32::WHITE,
            );
        }
        WidgetKind::Image { tint, .. } => {
            painter.rect_filled(r, rad, to_color32(*tint, cmd.opacity));
            painter.rect_stroke(r, rad, Stroke::new(bw, border));
            painter.text(
                r.center(),
                egui::Align2::CENTER_CENTER,
                "IMG",
                egui::FontId::proportional((10.5 * scale).max(7.5)),
                Color32::WHITE,
            );
        }
        WidgetKind::Divider {
            horizontal,
            thickness,
        } => {
            let t = (*thickness * scale).max(1.0);
            if *horizontal {
                painter.line_segment([r.left_center(), r.right_center()], Stroke::new(t, border));
            } else {
                painter.line_segment([r.center_top(), r.center_bottom()], Stroke::new(t, border));
            }
        }
        WidgetKind::Spacer => {
            if !interactive {
                painter.rect_stroke(
                    r,
                    0.0,
                    Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(120, 125, 135, 90)),
                );
            }
        }
        WidgetKind::Slot {
            slot_index,
            item_id,
            count,
            ..
        } => {
            paint_gradient_rect(painter, r, rad, bg, grad_bot);
            painter.rect_stroke(r, rad, Stroke::new(bw, theme::UE5_ACCENT));
            let txt = item_id
                .clone()
                .unwrap_or_else(|| format!("{}", slot_index + 1));
            painter.text(
                r.center(),
                egui::Align2::CENTER_CENTER,
                txt,
                egui::FontId::proportional((10.0 * scale).max(7.5)),
                Color32::WHITE,
            );
            if *count > 1 {
                painter.text(
                    r.right_bottom() - Vec2::new(5.0 * scale, 7.0 * scale),
                    egui::Align2::RIGHT_CENTER,
                    format!("x{}", count),
                    egui::FontId::proportional((9.5 * scale).max(7.0)),
                    Color32::YELLOW,
                );
            }
        }
        WidgetKind::Text {
            content,
            font_size,
            color,
        } => {
            painter.text(
                r.left_center(),
                egui::Align2::LEFT_CENTER,
                content,
                egui::FontId::proportional((*font_size * scale).max(8.0)),
                to_color32(*color, cmd.opacity),
            );
        }
        WidgetKind::RichText {
            content,
            font_size,
            color,
            highlight_color,
        } => {
            let col = if content.contains('[') {
                to_color32(*highlight_color, cmd.opacity)
            } else {
                to_color32(*color, cmd.opacity)
            };
            painter.text(
                r.left_center(),
                egui::Align2::LEFT_CENTER,
                content,
                egui::FontId::proportional((*font_size * scale).max(8.0)),
                col,
            );
        }
        WidgetKind::SpinBox { value, .. } => {
            painter.rect_filled(r, rad, bg);
            painter.rect_stroke(r, rad, Stroke::new(bw, border));
            painter.text(
                r.left_center() + Vec2::new(8.0 * scale, 0.0),
                egui::Align2::LEFT_CENTER,
                "-",
                egui::FontId::proportional((13.0 * scale).max(8.0)),
                Color32::LIGHT_GRAY,
            );
            painter.text(
                r.center(),
                egui::Align2::CENTER_CENTER,
                format!("{:.1}", value),
                egui::FontId::proportional((11.5 * scale).max(8.0)),
                Color32::WHITE,
            );
            painter.text(
                r.right_center() - Vec2::new(8.0 * scale, 0.0),
                egui::Align2::RIGHT_CENTER,
                "+",
                egui::FontId::proportional((13.0 * scale).max(8.0)),
                Color32::LIGHT_GRAY,
            );
        }
        WidgetKind::ToggleSwitch {
            on,
            label,
            on_color,
            on_toggle_hook,
        } => {
            let pill_w = (36.0 * scale).max(20.0);
            let pill_h = (18.0 * scale).max(12.0);
            let pill = Rect::from_min_size(
                Pos2::new(r.left(), r.center().y - pill_h * 0.5),
                Vec2::new(pill_w, pill_h),
            );
            let fill = if *on {
                to_color32(*on_color, cmd.opacity)
            } else {
                bg
            };
            painter.rect_filled(pill, pill_h * 0.5, fill);
            painter.rect_stroke(pill, pill_h * 0.5, Stroke::new(bw, border));
            let kx = if *on {
                pill.right() - pill_h * 0.5
            } else {
                pill.left() + pill_h * 0.5
            };
            painter.circle_filled(
                Pos2::new(kx, pill.center().y),
                pill_h * 0.38,
                Color32::WHITE,
            );
            painter.text(
                Pos2::new(pill.right() + 8.0 * scale, r.center().y),
                egui::Align2::LEFT_CENTER,
                label,
                egui::FontId::proportional((11.5 * scale).max(8.0)),
                Color32::WHITE,
            );
            if interactive
                && ui
                    .interact(r, ui.id().with(("umg_tgl", cmd.widget_id)), Sense::click())
                    .clicked()
            {
                fired_hook = Some(on_toggle_hook.clone());
            }
        }
        WidgetKind::KeybindButton {
            action_name,
            key_label,
            on_rebind_hook,
        } => {
            painter.rect_filled(r, rad, bg);
            painter.rect_stroke(r, rad, Stroke::new(bw, border));
            painter.text(
                r.left_center() + Vec2::new(8.0 * scale, 0.0),
                egui::Align2::LEFT_CENTER,
                action_name,
                egui::FontId::proportional((11.0 * scale).max(8.0)),
                Color32::LIGHT_GRAY,
            );
            let badge_r = Rect::from_min_max(
                Pos2::new(r.right() - 44.0 * scale, r.top() + 4.0 * scale),
                Pos2::new(r.right() - 4.0 * scale, r.bottom() - 4.0 * scale),
            );
            painter.rect_filled(badge_r, 3.0 * scale, Color32::from_rgb(52, 58, 68));
            painter.rect_stroke(
                badge_r,
                3.0 * scale,
                Stroke::new(1.0_f32, theme::UE5_ACCENT),
            );
            painter.text(
                badge_r.center(),
                egui::Align2::CENTER_CENTER,
                key_label,
                egui::FontId::monospace((11.0 * scale).max(8.0)),
                Color32::WHITE,
            );
            if interactive
                && ui
                    .interact(r, ui.id().with(("umg_key", cmd.widget_id)), Sense::click())
                    .clicked()
            {
                fired_hook = Some(on_rebind_hook.clone());
            }
        }
        WidgetKind::CircularThrobber {
            speed,
            radius,
            color,
            label,
        } => {
            let t = ui.input(|i| i.time) as f32 * *speed;
            let rad_s = (*radius * scale).max(6.0);
            let c = Pos2::new(r.center().x, r.top() + rad_s + 4.0 * scale);
            let col = to_color32(*color, cmd.opacity);
            for i in 0..8 {
                let a = t + (i as f32 / 8.0) * std::f32::consts::TAU;
                let alpha = (((i as f32) / 8.0) * 255.0) as u8;
                let dc = Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), alpha);
                painter.circle_filled(
                    c + Vec2::new(a.cos() * rad_s, a.sin() * rad_s),
                    (3.0 * scale).max(1.5),
                    dc,
                );
            }
            if !label.is_empty() {
                painter.text(
                    Pos2::new(r.center().x, r.bottom() - 8.0 * scale),
                    egui::Align2::CENTER_CENTER,
                    label,
                    egui::FontId::proportional((10.0 * scale).max(7.5)),
                    Color32::LIGHT_GRAY,
                );
            }
            ui.ctx().request_repaint();
        }
        WidgetKind::ListView {
            items,
            selected_index,
            on_select_hook,
        } => {
            painter.rect_filled(r, rad, bg);
            painter.rect_stroke(r, rad, Stroke::new(bw, border));
            let row_h = (24.0 * scale).max(12.0);
            for (i, item) in items.iter().enumerate() {
                let ry = r.top() + 4.0 * scale + i as f32 * row_h;
                if ry + row_h > r.bottom() {
                    break;
                }
                let row_r = Rect::from_min_size(
                    Pos2::new(r.left() + 4.0 * scale, ry),
                    Vec2::new(r.width() - 8.0 * scale, row_h - 2.0 * scale),
                );
                if i == *selected_index {
                    painter.rect_filled(
                        row_r,
                        3.0 * scale,
                        Color32::from_rgba_unmultiplied(36, 114, 212, 180),
                    );
                }
                painter.text(
                    row_r.left_center() + Vec2::new(6.0 * scale, 0.0),
                    egui::Align2::LEFT_CENTER,
                    item,
                    egui::FontId::proportional((10.5 * scale).max(7.5)),
                    Color32::WHITE,
                );
                if interactive
                    && ui
                        .interact(
                            row_r,
                            ui.id().with(("umg_lv", cmd.widget_id, i)),
                            Sense::click(),
                        )
                        .clicked()
                {
                    fired_hook = Some(on_select_hook.clone());
                }
            }
        }
        WidgetKind::TabBar {
            tabs,
            active_tab,
            on_tab_hook,
        } => {
            painter.rect_filled(r, rad, bg);
            let n = tabs.len().max(1);
            let tw = r.width() / n as f32;
            for (i, tab) in tabs.iter().enumerate() {
                let tr = Rect::from_min_size(
                    Pos2::new(r.left() + i as f32 * tw, r.top()),
                    Vec2::new(tw, r.height()),
                );
                if i == *active_tab {
                    painter.rect_filled(tr, rad, theme::UE5_ACCENT);
                }
                painter.rect_stroke(tr, 0.0, Stroke::new(1.0_f32, border));
                painter.text(
                    tr.center(),
                    egui::Align2::CENTER_CENTER,
                    tab,
                    egui::FontId::proportional((10.5 * scale).max(7.5)),
                    Color32::WHITE,
                );
                if interactive
                    && ui
                        .interact(
                            tr,
                            ui.id().with(("umg_tb", cmd.widget_id, i)),
                            Sense::click(),
                        )
                        .clicked()
                {
                    fired_hook = Some(on_tab_hook.clone());
                }
            }
        }
        WidgetKind::ActionHotbar {
            slot_count,
            active_slot,
        } => {
            let n = (*slot_count).max(1);
            let gap = 4.0 * scale;
            let sw = ((r.width() - gap * (n.saturating_sub(1) as f32)) / n as f32).max(12.0);
            for i in 0..n {
                let sr = Rect::from_min_size(
                    Pos2::new(r.left() + i as f32 * (sw + gap), r.top()),
                    Vec2::new(sw, r.height()),
                );
                painter.rect_filled(sr, 4.0 * scale, bg);
                let active = i == *active_slot;
                painter.rect_stroke(
                    sr,
                    4.0 * scale,
                    Stroke::new(
                        if active { 2.2_f32 } else { 1.0_f32 },
                        if active {
                            Color32::from_rgb(245, 198, 66)
                        } else {
                            border
                        },
                    ),
                );
                painter.text(
                    sr.left_top() + Vec2::new(5.0 * scale, 7.0 * scale),
                    egui::Align2::LEFT_CENTER,
                    format!("{}", i + 1),
                    egui::FontId::monospace((9.5 * scale).max(7.0)),
                    Color32::LIGHT_GRAY,
                );
            }
        }
        WidgetKind::Minimap {
            show_player_arrow,
            show_grid,
            radar_color,
            ..
        } => {
            let rc = to_color32(*radar_color, cmd.opacity);
            painter.rect_filled(
                r,
                rad,
                Color32::from_rgba_unmultiplied(12, 18, 22, (cmd.opacity * 225.0) as u8),
            );
            if *show_grid {
                let c = r.center();
                painter.line_segment(
                    [Pos2::new(r.left(), c.y), Pos2::new(r.right(), c.y)],
                    Stroke::new(
                        1.0_f32,
                        Color32::from_rgba_unmultiplied(rc.r(), rc.g(), rc.b(), 60),
                    ),
                );
                painter.line_segment(
                    [Pos2::new(c.x, r.top()), Pos2::new(c.x, r.bottom())],
                    Stroke::new(
                        1.0_f32,
                        Color32::from_rgba_unmultiplied(rc.r(), rc.g(), rc.b(), 60),
                    ),
                );
                painter.circle_stroke(
                    c,
                    r.width().min(r.height()) * 0.32,
                    Stroke::new(
                        1.0_f32,
                        Color32::from_rgba_unmultiplied(rc.r(), rc.g(), rc.b(), 85),
                    ),
                );
            }
            if *show_player_arrow {
                let c = r.center();
                let s = (7.0 * scale).max(4.0);
                painter.add(Shape::convex_polygon(
                    vec![
                        c + Vec2::new(0.0, -s),
                        c + Vec2::new(s * 0.75, s),
                        c + Vec2::new(-s * 0.75, s),
                    ],
                    rc,
                    Stroke::new(1.0_f32, Color32::WHITE),
                ));
            }
            painter.rect_stroke(r, rad, Stroke::new(bw.max(1.5), rc));
            painter.text(
                r.center_top() + Vec2::new(0.0, 8.0 * scale),
                egui::Align2::CENTER_CENTER,
                "N",
                egui::FontId::monospace((9.5 * scale).max(7.0)),
                rc,
            );
        }
        WidgetKind::Crosshair {
            style,
            size,
            gap,
            thickness,
            color,
        } => {
            let c = r.center();
            let col = to_color32(*color, cmd.opacity);
            let s = *size * scale;
            let g = *gap * scale;
            let t = (*thickness * scale).max(1.0);
            if style == "Cross" || style == "Cross+Dot" {
                painter.line_segment(
                    [c - Vec2::new(g + s, 0.0), c - Vec2::new(g, 0.0)],
                    Stroke::new(t, col),
                );
                painter.line_segment(
                    [c + Vec2::new(g, 0.0), c + Vec2::new(g + s, 0.0)],
                    Stroke::new(t, col),
                );
                painter.line_segment(
                    [c - Vec2::new(0.0, g + s), c - Vec2::new(0.0, g)],
                    Stroke::new(t, col),
                );
                painter.line_segment(
                    [c + Vec2::new(0.0, g), c + Vec2::new(0.0, g + s)],
                    Stroke::new(t, col),
                );
            }
            if style == "Dot" || style == "Cross+Dot" {
                painter.circle_filled(c, (t * 1.2).max(2.0), col);
            }
            if style == "Circle" {
                painter.circle_stroke(c, (s + g).max(4.0), Stroke::new(t, col));
            }
        }
        WidgetKind::CompassBar {
            heading_deg,
            show_markers,
            accent_color,
        } => {
            let ac = to_color32(*accent_color, cmd.opacity);
            painter.rect_filled(
                r,
                rad,
                Color32::from_rgba_unmultiplied(16, 18, 22, (cmd.opacity * 200.0) as u8),
            );
            painter.rect_stroke(r, rad, Stroke::new(1.0_f32, border));
            let dirs = [
                (0.0, "N"),
                (45.0, "NE"),
                (90.0, "E"),
                (135.0, "SE"),
                (180.0, "S"),
                (225.0, "SW"),
                (270.0, "W"),
                (315.0, "NW"),
            ];
            for (deg, lbl) in dirs {
                let mut diff = deg - *heading_deg;
                while diff > 180.0 {
                    diff -= 360.0;
                }
                while diff < -180.0 {
                    diff += 360.0;
                }
                if diff.abs() <= 90.0 {
                    let x = r.center().x + (diff / 90.0) * (r.width() * 0.45);
                    painter.text(
                        Pos2::new(x, r.center().y),
                        egui::Align2::CENTER_CENTER,
                        lbl,
                        egui::FontId::monospace((10.5 * scale).max(7.5)),
                        if lbl == "N" { ac } else { Color32::WHITE },
                    );
                }
            }
            if *show_markers {
                painter.line_segment(
                    [
                        Pos2::new(r.center().x, r.top()),
                        Pos2::new(r.center().x, r.top() + 6.0 * scale),
                    ],
                    Stroke::new(2.0_f32, ac),
                );
            }
        }
        WidgetKind::NotificationToast {
            title,
            subtitle,
            accent_color,
        } => {
            let ac = to_color32(*accent_color, cmd.opacity);
            painter.rect_filled(r, rad, bg);
            painter.rect_filled(
                Rect::from_min_size(r.min, Vec2::new(4.0 * scale, r.height())),
                0.0,
                ac,
            );
            painter.rect_stroke(r, rad, Stroke::new(bw, border));
            painter.text(
                r.min + Vec2::new(12.0 * scale, r.height() * 0.34),
                egui::Align2::LEFT_CENTER,
                title,
                egui::FontId::proportional((11.5 * scale).max(8.0)),
                ac,
            );
            painter.text(
                r.min + Vec2::new(12.0 * scale, r.height() * 0.70),
                egui::Align2::LEFT_CENTER,
                subtitle,
                egui::FontId::proportional((10.0 * scale).max(7.5)),
                Color32::WHITE,
            );
        }
        WidgetKind::BackgroundBlur { tint, .. } => {
            painter.rect_filled(r, rad, to_color32(*tint, cmd.opacity));
            painter.rect_stroke(
                r,
                rad,
                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(180, 215, 245, 95)),
            );
        }
        WidgetKind::ScrollBox { .. }
        | WidgetKind::Overlay
        | WidgetKind::Border { .. }
        | WidgetKind::ScaleBox { .. }
        | WidgetKind::SizeBox { .. }
        | WidgetKind::WrapBox { .. }
        | WidgetKind::WidgetSwitcher { .. } => {
            painter.rect_filled(
                r,
                rad,
                Color32::from_rgba_unmultiplied(
                    bg.r(),
                    bg.g(),
                    bg.b(),
                    (bg.a() as f32 * 0.5) as u8,
                ),
            );
            painter.rect_stroke(r, rad, Stroke::new(bw, border));
        }
        WidgetKind::Shape {
            kind,
            fill,
            stroke,
            stroke_width,
        } => {
            let fcol = to_color32(*fill, cmd.opacity);
            let scol = to_color32(*stroke, cmd.opacity);
            let sw = (*stroke_width * scale).max(0.5);
            match kind {
                ShapeKind::Circle { radius } => {
                    painter.circle(r.center(), *radius * scale, fcol, Stroke::new(sw, scol));
                }
                ShapeKind::Ellipse => {
                    painter.rect(r, r.height() * 0.5, fcol, Stroke::new(sw, scol));
                }
                ShapeKind::Rectangle => {
                    painter.rect(r, 0.0, fcol, Stroke::new(sw, scol));
                }
                ShapeKind::RoundedRect { radius } => {
                    painter.rect(r, *radius * scale, fcol, Stroke::new(sw, scol));
                }
                ShapeKind::Line {
                    end_offset,
                    thickness,
                } => {
                    painter.line_segment(
                        [
                            r.min,
                            r.min + Vec2::new(end_offset[0] * scale, end_offset[1] * scale),
                        ],
                        Stroke::new((*thickness * scale).max(1.0), scol),
                    );
                }
                ShapeKind::Polygon { points } => {
                    let pts: Vec<Pos2> = points
                        .iter()
                        .map(|[x, y]| r.min + Vec2::new(*x * scale, *y * scale))
                        .collect();
                    if pts.len() >= 3 {
                        painter.add(Shape::convex_polygon(pts, fcol, Stroke::new(sw, scol)));
                    }
                }
                ShapeKind::Arc {
                    radius,
                    start_deg,
                    end_deg,
                    thickness,
                } => {
                    let segs = 24usize;
                    let rad = *radius * scale;
                    let pts: Vec<Pos2> = (0..=segs)
                        .map(|i| {
                            let a = (start_deg + (end_deg - start_deg) * (i as f32 / segs as f32))
                                .to_radians();
                            r.center() + Vec2::new(a.cos() * rad, a.sin() * rad)
                        })
                        .collect();
                    painter.add(Shape::line(
                        pts,
                        Stroke::new((*thickness * scale).max(1.0), scol),
                    ));
                }
                ShapeKind::Ring {
                    inner_radius,
                    outer_radius,
                } => {
                    let mid = (*inner_radius + *outer_radius) * 0.5 * scale;
                    let w = ((*outer_radius - *inner_radius).abs() * scale).max(1.0);
                    painter.circle_stroke(r.center(), mid, Stroke::new(w, fcol));
                }
                ShapeKind::Sector {
                    radius,
                    start_deg,
                    end_deg,
                } => {
                    let segs = 20usize;
                    let rad = *radius * scale;
                    let mut pts = Vec::with_capacity(segs + 2);
                    pts.push(r.center());
                    for i in 0..=segs {
                        let a = (start_deg + (end_deg - start_deg) * (i as f32 / segs as f32))
                            .to_radians();
                        pts.push(r.center() + Vec2::new(a.cos() * rad, a.sin() * rad));
                    }
                    painter.add(Shape::convex_polygon(pts, fcol, Stroke::new(sw, scol)));
                }
                ShapeKind::Polyline {
                    points,
                    thickness,
                    closed,
                } => {
                    let pts: Vec<Pos2> = points
                        .iter()
                        .map(|[x, y]| r.min + Vec2::new(*x * scale, *y * scale))
                        .collect();
                    if pts.len() >= 2 {
                        if *closed {
                            painter.add(Shape::closed_line(
                                pts,
                                Stroke::new((*thickness * scale).max(1.0), scol),
                            ));
                        } else {
                            painter.add(Shape::line(
                                pts,
                                Stroke::new((*thickness * scale).max(1.0), scol),
                            ));
                        }
                    }
                }
                ShapeKind::Bezier {
                    p0,
                    p1,
                    p2,
                    p3,
                    thickness,
                } => {
                    let pts: Vec<Pos2> = (0..=16)
                        .map(|i| {
                            let p =
                                engine_ui::eval_cubic_bezier(*p0, *p1, *p2, *p3, i as f32 / 16.0);
                            r.min + Vec2::new(p[0] * scale, p[1] * scale)
                        })
                        .collect();
                    painter.add(Shape::line(
                        pts,
                        Stroke::new((*thickness * scale).max(1.0), scol),
                    ));
                }
            }
        }
        _ => {}
    }
    fired_hook
}

/// Render every `UiTree` widget live over the 3D Viewport (including clickable Buttons that fire Engine Hooks
/// AND return the clicked hook name so the Widget Blueprint's embedded Graph executes immediately!).
pub fn render_ui_tree_overlay(
    ui: &mut egui::Ui,
    vp_rect: Rect,
    tree: &UiTree,
    ctx: &EngineContext,
) -> Option<String> {
    let painter = ui.painter_at(vp_rect);
    let cmds = tree.build_draw_list(vp_rect.width(), vp_rect.height());
    let mut fired: Option<String> = None;

    for cmd in &cmds {
        let r = Rect::from_min_size(
            Pos2::new(
                vp_rect.left() + cmd.resolved_rect.x,
                vp_rect.top() + cmd.resolved_rect.y,
            ),
            Vec2::new(
                cmd.resolved_rect.width * cmd.style.scale[0],
                cmd.resolved_rect.height * cmd.style.scale[1],
            ),
        );
        if let Some(h) = paint_ui_draw_cmd(ui, &painter, vp_rect, r, cmd, tree, ctx, true, 1.0) {
            fired = Some(h);
        }
    }
    fired
}
