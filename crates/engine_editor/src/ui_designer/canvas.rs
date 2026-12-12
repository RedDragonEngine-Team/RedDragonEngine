//! Mandato 50 (WS19, WS22) — Interactive WYSIWYG 2D Canvas powered by the REAL `DragonUiEguiBackend` renderer!
//! Features:
//! - Pixel Rulers (top & left), Middle-Mouse / Alt+Drag Pan & Ctrl+Wheel Zoom
//! - All 8 Resize Handles interactive (`TopLeft..BottomRight`)
//! - Multi-Selection (`Shift+Click`), Smart Center & Sibling Edge Snap Guides
//! - Live Simulated-Data Interactive Preview (`[SIMULATED PREVIEW]` watermark)
//! - Hit-Test Bounds & Focus Ring Debug Overlays
//! - Zero duplicated widget painter: shares `DragonUiEguiBackend` 1:1 with PIE & Standalone!

use super::{anchor_point_in_rect, snap_val, PreviewAnim, ResizeMode, UiDesignerState};
use crate::theme;
use egui::{Align2, Color32, FontId, Pos2, Rect, Rounding, Sense, Stroke, Vec2};
use engine_core::EngineContext;
use engine_ui::advanced_system::HitTestVisibility;
use engine_ui::egui_backend::DragonUiEguiBackend;
use engine_ui::interaction::PointerButton;
use engine_ui::{UiTree, WidgetId, WidgetKind};
use std::cell::RefCell;

thread_local! {
    static VIEWPORT_OVERLAY_BACKEND: RefCell<DragonUiEguiBackend> = RefCell::new(DragonUiEguiBackend::default());
}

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

    // Canvas Pan (Middle mouse or Alt + Drag) & Ctrl + Wheel Zoom
    if outer_rect.contains(ui.input(|i| i.pointer.hover_pos().unwrap_or(Pos2::ZERO))) {
        let (wheel_y, ctrl, mid_down, alt_down, delta) = ui.input(|i| {
            (
                i.smooth_scroll_delta.y,
                i.modifiers.ctrl,
                i.pointer.middle_down(),
                i.modifiers.alt && i.pointer.primary_down(),
                i.pointer.delta(),
            )
        });
        if ctrl && wheel_y.abs() > 0.5 {
            let cur = state.zoom_override.unwrap_or(0.65);
            state.zoom_override = Some((cur + wheel_y * 0.0015).clamp(0.2, 2.5));
        }
        if mid_down || alt_down {
            state.pan_offset[0] += delta.x;
            state.pan_offset[1] += delta.y;
        }
    }

    if state.show_grid {
        let step = 20.0;
        let mut x = outer_rect.left();
        while x < outer_rect.right() {
            painter.line_segment(
                [Pos2::new(x, outer_rect.top()), Pos2::new(x, outer_rect.bottom())],
                Stroke::new(1.0_f32, Color32::from_rgb(20, 22, 27)),
            );
            x += step;
        }
        let mut y = outer_rect.top();
        while y < outer_rect.bottom() {
            painter.line_segment(
                [Pos2::new(outer_rect.left(), y), Pos2::new(outer_rect.right(), y)],
                Stroke::new(1.0_f32, Color32::from_rgb(20, 22, 27)),
            );
            y += step;
        }
    }

    let ruler_thick = 18.0;
    let margin = 26.0;
    let avail_w = (outer_rect.width() - margin * 2.0 - ruler_thick).max(100.0);
    let avail_h = (outer_rect.height() - margin * 2.0 - ruler_thick).max(80.0);
    let fit_scale = (avail_w / state.screen_res[0])
        .min(avail_h / state.screen_res[1])
        .clamp(0.15, 1.25);
    let scale = state.zoom_override.unwrap_or(fit_scale);
    let scr_size = Vec2::new(state.screen_res[0] * scale, state.screen_res[1] * scale);
    let scr_center = outer_rect.center()
        + Vec2::new(
            ruler_thick * 0.5 + state.pan_offset[0],
            ruler_thick * 0.5 + state.pan_offset[1],
        );
    let scr_rect = Rect::from_center_size(scr_center, scr_size);

    // Pixel Rulers (Top & Left) (`WS19`)
    let top_ruler = Rect::from_min_max(
        Pos2::new(outer_rect.left() + ruler_thick, outer_rect.top()),
        Pos2::new(outer_rect.right(), outer_rect.top() + ruler_thick),
    );
    let left_ruler = Rect::from_min_max(
        Pos2::new(outer_rect.left(), outer_rect.top() + ruler_thick),
        Pos2::new(outer_rect.left() + ruler_thick, outer_rect.bottom()),
    );
    painter.rect_filled(top_ruler, 0.0, Color32::from_rgb(16, 18, 24));
    painter.rect_filled(left_ruler, 0.0, Color32::from_rgb(16, 18, 24));
    let mut rx = 0.0_f32;
    while rx <= state.screen_res[0] {
        let sx = scr_rect.left() + rx * scale;
        if sx >= top_ruler.left() && sx <= top_ruler.right() {
            painter.line_segment(
                [Pos2::new(sx, top_ruler.bottom() - 6.0), Pos2::new(sx, top_ruler.bottom())],
                Stroke::new(1.0_f32, Color32::from_rgb(110, 120, 140)),
            );
            if (rx as i32) % 200 == 0 {
                painter.text(
                    Pos2::new(sx + 2.0, top_ruler.center().y),
                    Align2::LEFT_CENTER,
                    format!("{:.0}", rx),
                    FontId::proportional(8.5),
                    Color32::from_rgb(145, 155, 175),
                );
            }
        }
        rx += 100.0;
    }
    let mut ry = 0.0_f32;
    while ry <= state.screen_res[1] {
        let sy = scr_rect.top() + ry * scale;
        if sy >= left_ruler.top() && sy <= left_ruler.bottom() {
            painter.line_segment(
                [Pos2::new(left_ruler.right() - 6.0, sy), Pos2::new(left_ruler.right(), sy)],
                Stroke::new(1.0_f32, Color32::from_rgb(110, 120, 140)),
            );
        }
        ry += 100.0;
    }

    painter.rect_filled(scr_rect, Rounding::ZERO, Color32::from_rgb(20, 23, 30));
    painter.rect_stroke(
        scr_rect,
        Rounding::ZERO,
        Stroke::new(1.5_f32, Color32::from_rgb(80, 140, 210)),
    );
    painter.text(
        scr_rect.left_top() + Vec2::new(4.0, -10.0),
        Align2::LEFT_CENTER,
        format!(
            "Canvas {:.0}x{:.0} ({:.0}%)",
            state.screen_res[0],
            state.screen_res[1],
            scale * 100.0
        ),
        FontId::proportional(10.0),
        Color32::from_rgb(130, 175, 230),
    );

    if state.show_safe_zone {
        let safe = scr_rect.shrink2(Vec2::new(scr_rect.width() * 0.05, scr_rect.height() * 0.05));
        painter.rect_stroke(
            safe,
            Rounding::ZERO,
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(245, 185, 55, 150)),
        );
    }

    state.egui_backend.set_project_root(state.project_root.clone());

    let mut cmds = if state.live_interactive_preview {
        let dt = ui.input(|i| i.stable_dt).min(0.05);
        state.preview_runtime.tick(dt);
        let (list, mut tel) = state.preview_runtime.build_composite_draw_list(
            engine_ui::responsive::ViewportProfile::new(
                state.screen_res[0] as u32,
                state.screen_res[1] as u32,
                1.0,
            ),
        );
        tel.paint_stats = state.preview_runtime.paint_compiler.compile(
            &list,
            engine_ui::UiRect {
                x: 0.0,
                y: 0.0,
                width: state.screen_res[0],
                height: state.screen_res[1],
            },
            state.preview_runtime.clock_seconds().to_bits() as u64,
        );
        state.preview_runtime.telemetry = tel;
        ui.ctx().request_repaint();
        list
    } else {
        tree.build_draw_list(state.screen_res[0], state.screen_res[1])
    };

    // Apply legacy toolbar quick-preview anim when enabled
    if state.anim_playing && !state.live_interactive_preview {
        for cmd in &mut cmds {
            if state.selected_widget == Some(cmd.widget_id) {
                let t = (state.anim_time / 0.8).clamp(0.0, 1.0);
                match state.preview_anim {
                    PreviewAnim::FadeIn => cmd.opacity *= t,
                    PreviewAnim::SlideLeft => cmd.resolved_rect.x -= (1.0 - t) * 80.0,
                    PreviewAnim::Pulse => {
                        let s = 1.0 + (state.anim_time * 6.0).sin() * 0.08;
                        cmd.style.scale = [cmd.style.scale[0] * s, cmd.style.scale[1] * s];
                    }
                    PreviewAnim::None => {}
                }
            }
        }
    }

    // REAL DragonUI Renderer pass (`WS19`)
    state.egui_backend.paint_command_slice(
        ui.ctx(),
        &painter,
        scr_rect,
        [scale, scale],
        scale,
        &cmds,
        state.live_interactive_preview.then_some(&state.preview_runtime),
        Some(ctx),
        if state.live_interactive_preview {
            state.preview_runtime.clock_seconds()
        } else {
            ui.input(|i| i.time as f32)
        },
    );

    if state.live_interactive_preview {
        // Watermark explicitly distinguishing simulated preview from real runtime validation (`WS22`)
        let wm = Rect::from_min_size(
            scr_rect.left_top() + Vec2::new(8.0, 8.0),
            Vec2::new(196.0, 20.0),
        );
        painter.rect_filled(wm, 3.0, Color32::from_rgba_unmultiplied(38, 22, 8, 220));
        painter.rect_stroke(wm, 3.0, Stroke::new(1.0_f32, Color32::from_rgb(255, 195, 55)));
        painter.text(
            wm.center(),
            Align2::CENTER_CENTER,
            "SIMULATED DESIGNER PREVIEW",
            FontId::proportional(9.5),
            Color32::from_rgb(255, 215, 64),
        );

        // Route live interactive pointer events inside simulated preview!
        if let Some(ptr) = ui.input(|i| i.pointer.hover_pos().or_else(|| i.pointer.interact_pos())) {
            if scr_rect.contains(ptr) {
                let lx = (ptr.x - scr_rect.left()) / scale.max(1e-4);
                let ly = (ptr.y - scr_rect.top()) / scale.max(1e-4);
                state.preview_runtime.route_pointer_move(&cmds, lx, ly, Some(ctx));
                if ui.input(|i| i.pointer.primary_pressed()) {
                    state.preview_runtime.route_pointer_button(
                        &cmds,
                        lx,
                        ly,
                        PointerButton::Primary,
                        true,
                        Some(ctx),
                    );
                }
                if ui.input(|i| i.pointer.primary_released()) {
                    state.preview_runtime.route_pointer_button(
                        &cmds,
                        lx,
                        ly,
                        PointerButton::Primary,
                        false,
                        Some(ctx),
                    );
                }
            }
        }
        return;
    }

    // Debug overlays: outlines, hit-test visibility, focusable rings (`WS22`)
    for cmd in &cmds {
        let r = Rect::from_min_size(
            Pos2::new(
                scr_rect.left() + cmd.resolved_rect.x * scale,
                scr_rect.top() + cmd.resolved_rect.y * scale,
            ),
            Vec2::new(
                cmd.resolved_rect.width * cmd.style.scale[0] * scale,
                cmd.resolved_rect.height * cmd.style.scale[1] * scale,
            ),
        );
        if state.show_outlines {
            painter.rect_stroke(
                r,
                0.0,
                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(64, 212, 224, 145)),
            );
        }
        if state.debug_hit_test {
            let hc = match cmd.hit_test_mode {
                HitTestVisibility::Visible => Color32::from_rgba_unmultiplied(60, 235, 130, 170),
                HitTestVisibility::SelfHitTestInvisible => {
                    Color32::from_rgba_unmultiplied(245, 195, 60, 150)
                }
                HitTestVisibility::HitTestInvisible => {
                    Color32::from_rgba_unmultiplied(235, 70, 80, 140)
                }
            };
            painter.rect_stroke(r, 0.0, Stroke::new(1.2_f32, hc));
        }
        if state.debug_focus_ring {
            if tree.widgets.get(&cmd.widget_id).map(|w| w.focusable).unwrap_or(false) {
                painter.rect_stroke(
                    r.expand(2.0),
                    2.0,
                    Stroke::new(1.5_f32, Color32::from_rgb(54, 223, 255)),
                );
            }
        }
    }

    let mut snap_center_x = false;
    let mut snap_center_y = false;

    // Direct Authoring Interaction: Multi-Select, Drag-Move & Full 8-Handle Resize (`WS19`)
    if let Some(pointer) = ui.input(|i| i.pointer.interact_pos()) {
        let primary_down = ui.input(|i| i.pointer.primary_down());
        let primary_pressed = ui.input(|i| i.pointer.primary_pressed());
        let shift_held = ui.input(|i| i.modifiers.shift);
        let alt_held = ui.input(|i| i.modifiers.alt);

        if !primary_down {
            state.dragging_widget = None;
            state.resizing_widget = None;
        }

        if primary_pressed && !alt_held && outer_rect.contains(pointer) {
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
                        for (pt, mode) in [
                            (r.left_top(), ResizeMode::TopLeft),
                            (r.center_top(), ResizeMode::TopEdge),
                            (r.right_top(), ResizeMode::TopRight),
                            (r.left_center(), ResizeMode::LeftEdge),
                            (r.right_center(), ResizeMode::RightEdge),
                            (r.left_bottom(), ResizeMode::BottomLeft),
                            (r.center_bottom(), ResizeMode::BottomEdge),
                            (r.right_bottom(), ResizeMode::BottomRight),
                        ] {
                            if Rect::from_center_size(pt, Vec2::splat(13.0)).contains(pointer) {
                                state.push_undo(tree);
                                state.resizing_widget = Some((sel_id, mode));
                                hit_resize = true;
                                break;
                            }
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
                if shift_held {
                    if let Some(pid) = picked {
                        if let Some(pos) = state.multi_selection.iter().position(|&x| x == pid) {
                            state.multi_selection.remove(pos);
                        } else {
                            state.multi_selection.push(pid);
                        }
                        state.selected_widget = Some(pid);
                    }
                } else {
                    state.selected_widget = picked;
                    state.multi_selection.clear();
                    if let Some(pid) = picked {
                        state.multi_selection.push(pid);
                    }
                }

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

        if resp.dragged() && !alt_held {
            let delta = ui.input(|i| i.pointer.delta()) / scale;
            if let Some((rid, mode)) = state.resizing_widget {
                if let Some(w) = tree.widgets.get_mut(&rid) {
                    match mode {
                        ResizeMode::BottomRight => {
                            w.rect.width = snap_val((w.rect.width + delta.x).max(12.0), state.grid_snap);
                            w.rect.height = snap_val((w.rect.height + delta.y).max(8.0), state.grid_snap);
                        }
                        ResizeMode::RightEdge => {
                            w.rect.width = snap_val((w.rect.width + delta.x).max(12.0), state.grid_snap);
                        }
                        ResizeMode::BottomEdge => {
                            w.rect.height = snap_val((w.rect.height + delta.y).max(8.0), state.grid_snap);
                        }
                        ResizeMode::LeftEdge => {
                            let nw = snap_val((w.rect.width - delta.x).max(12.0), state.grid_snap);
                            w.rect.x += w.rect.width - nw;
                            w.rect.width = nw;
                        }
                        ResizeMode::TopEdge => {
                            let nh = snap_val((w.rect.height - delta.y).max(8.0), state.grid_snap);
                            w.rect.y += w.rect.height - nh;
                            w.rect.height = nh;
                        }
                        ResizeMode::TopLeft => {
                            let nw = snap_val((w.rect.width - delta.x).max(12.0), state.grid_snap);
                            let nh = snap_val((w.rect.height - delta.y).max(8.0), state.grid_snap);
                            w.rect.x += w.rect.width - nw;
                            w.rect.y += w.rect.height - nh;
                            w.rect.width = nw;
                            w.rect.height = nh;
                        }
                        ResizeMode::TopRight => {
                            let nh = snap_val((w.rect.height - delta.y).max(8.0), state.grid_snap);
                            w.rect.y += w.rect.height - nh;
                            w.rect.height = nh;
                            w.rect.width = snap_val((w.rect.width + delta.x).max(12.0), state.grid_snap);
                        }
                        ResizeMode::BottomLeft => {
                            let nw = snap_val((w.rect.width - delta.x).max(12.0), state.grid_snap);
                            w.rect.x += w.rect.width - nw;
                            w.rect.width = nw;
                            w.rect.height = snap_val((w.rect.height + delta.y).max(8.0), state.grid_snap);
                        }
                    }
                }
            } else if let Some(did) = state.dragging_widget {
                let targets: Vec<WidgetId> = if state.multi_selection.contains(&did)
                    && state.multi_selection.len() > 1
                {
                    state.multi_selection.clone()
                } else {
                    vec![did]
                };
                for tid in targets {
                    if let Some(w) = tree.widgets.get_mut(&tid) {
                        if !w.style.locked {
                            w.rect.x = snap_val(w.rect.x + delta.x, state.grid_snap);
                            w.rect.y = snap_val(w.rect.y + delta.y, state.grid_snap);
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
        }
    }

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

    // Draw multi-selection boxes
    for &mid in &state.multi_selection {
        if Some(mid) != state.selected_widget {
            if let Some(cmd) = cmds.iter().find(|c| c.widget_id == mid) {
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
                painter.rect_stroke(r, 0.0, Stroke::new(1.2_f32, Color32::from_rgb(54, 223, 255)));
            }
        }
    }

    // Draw Primary Selection Gizmo (All 8 Active Handles + Golden Anchor Medallion)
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
                for pt in [
                    r.left_top(),
                    r.center_top(),
                    r.right_top(),
                    r.left_center(),
                    r.right_center(),
                    r.left_bottom(),
                    r.center_bottom(),
                    r.right_bottom(),
                ] {
                    painter.rect_filled(
                        Rect::from_center_size(pt, Vec2::splat(7.0)),
                        1.0,
                        theme::UE5_ACCENT,
                    );
                    painter.rect_stroke(
                        Rect::from_center_size(pt, Vec2::splat(7.0)),
                        1.0,
                        Stroke::new(1.0_f32, Color32::WHITE),
                    );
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
                    Align2::LEFT_CENTER,
                    format!(
                        "{}{} ({:.0},{:.0}  {:.0}x{:.0})",
                        w.name, lock_tag, w.rect.x, w.rect.y, w.rect.width, w.rect.height
                    ),
                    FontId::proportional(9.5),
                    frame_col,
                );
            }
        }
    }
}

/// Renders a `UiTree` overlay over the 3D Viewport using the canonical `DragonUiEguiBackend`
/// and fires clickable button hooks so Widget Blueprint Graphs execute immediately!
pub fn render_ui_tree_overlay(
    ui: &mut egui::Ui,
    vp_rect: Rect,
    tree: &UiTree,
    ctx: &EngineContext,
) -> Option<String> {
    let painter = ui.painter_at(vp_rect);
    let design_w = tree.design_resolution[0].max(320.0);
    let design_h = tree.design_resolution[1].max(200.0);
    let sx = vp_rect.width() / design_w;
    let sy = vp_rect.height() / design_h;
    let font_scale = sx.min(sy).clamp(0.35, 3.0);

    let cmds = tree.build_draw_list(design_w, design_h);
    let mut fired: Option<String> = None;

    for cmd in &cmds {
        if let WidgetKind::Button { on_click_hook, .. } = &cmd.kind {
            let r = Rect::from_min_size(
                Pos2::new(
                    vp_rect.left() + cmd.resolved_rect.x * sx,
                    vp_rect.top() + cmd.resolved_rect.y * sy,
                ),
                Vec2::new(
                    cmd.resolved_rect.width * cmd.style.scale[0] * sx,
                    cmd.resolved_rect.height * cmd.style.scale[1] * sy,
                ),
            );
            let resp = ui.interact(r, ui.id().with(("hud_btn", cmd.widget_id)), Sense::click());
            if resp.clicked() {
                tree.trigger_click(cmd.widget_id, ctx);
                fired = Some(on_click_hook.clone());
            }
        }
    }

    VIEWPORT_OVERLAY_BACKEND.with(|b| {
        b.borrow_mut().paint_command_slice(
            ui.ctx(),
            &painter,
            vp_rect,
            [sx, sy],
            font_scale,
            &cmds,
            None,
            Some(ctx),
            ui.input(|i| i.time as f32),
        );
    });

    fired
}
