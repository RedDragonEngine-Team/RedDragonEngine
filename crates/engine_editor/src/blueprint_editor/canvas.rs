//! Blueprint Node Graph Interactive Canvas (Dragging, Bezier Wires, Comment Boxes, Context Palette & Minimap).

use super::{auto_connect_dragged_pin, BlueprintEditorState, BpSelection, DraggedPin, NodeActionMenu};
use crate::blueprint_palette::{build_node_catalog, node_header_color, pin_color, pins_compatible};
use crate::theme;
use egui::epaint::CubicBezierShape;
use egui::{Color32, Pos2, Rect, Rounding, Sense, Stroke, Vec2};
use engine_scripting::{BlueprintGraph, BlueprintNodeKind, CompileStatus, NodeId, PinType};

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_bp_canvas(
    ui: &mut egui::Ui,
    graph: &mut BlueprintGraph,
    state: &mut BlueprintEditorState,
    size: Vec2,
    fn_names: &[String],
    mac_names: &[String],
    var_names: &[String],
    disp_names: &[String],
) {
    let (canvas_rect, canvas_resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let painter = ui.painter_at(canvas_rect);
    let zoom = state.zoom.clamp(0.55, 1.6);
    state.zoom = zoom;

    // Mouse Wheel Zoom (around cursor!) when hovering canvas and menu is closed
    if canvas_resp.hovered() && state.node_menu.is_none() {
        let scroll_y = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll_y.abs() > 0.5 {
            let old_zoom = state.zoom;
            let new_zoom = (old_zoom * (1.0 + scroll_y * 0.0018)).clamp(0.55, 1.6);
            if let Some(mouse) = ui.input(|i| i.pointer.hover_pos()) {
                let rel = mouse - canvas_rect.min;
                state.pan_offset = rel - (rel - state.pan_offset) * (new_zoom / old_zoom);
            }
            state.zoom = new_zoom;
        }
    }

    // Pan Canvas with Middle Mouse, Right-Drag, or Primary Drag on empty background
    if state.dragging_pin.is_none()
        && (canvas_resp.dragged_by(egui::PointerButton::Middle)
            || canvas_resp.dragged_by(egui::PointerButton::Primary)
            || canvas_resp.dragged_by(egui::PointerButton::Secondary))
    {
        state.pan_offset += canvas_resp.drag_delta();
    }

    let zoom = state.zoom;
    let pan = state.pan_offset;
    let to_screen = move |gpos: [f32; 2]| -> Pos2 {
        canvas_rect.min + Vec2::new(gpos[0], gpos[1]) * zoom + pan
    };
    let to_graph = move |spos: Pos2| -> [f32; 2] {
        let d = (spos - canvas_rect.min - pan) / zoom;
        [d.x, d.y]
    };

    // UE5 Blueprint Dark Grid (minor + major lines)
    painter.rect_filled(canvas_rect, 4.0, Color32::from_rgb(17, 19, 24));
    let grid = 24.0 * zoom;
    let ox = pan.x.rem_euclid(grid);
    let oy = pan.y.rem_euclid(grid);
    let mut gx = canvas_rect.left() + ox;
    let mut col_idx = 0i32;
    while gx < canvas_rect.right() {
        let col = if col_idx % 4 == 0 { Color32::from_rgb(31, 35, 44) } else { Color32::from_rgb(23, 26, 33) };
        painter.line_segment([Pos2::new(gx, canvas_rect.top()), Pos2::new(gx, canvas_rect.bottom())], Stroke::new(1.0_f32, col));
        gx += grid;
        col_idx += 1;
    }
    let mut gy = canvas_rect.top() + oy;
    let mut row_idx = 0i32;
    while gy < canvas_rect.bottom() {
        let col = if row_idx % 4 == 0 { Color32::from_rgb(31, 35, 44) } else { Color32::from_rgb(23, 26, 33) };
        painter.line_segment([Pos2::new(canvas_rect.left(), gy), Pos2::new(canvas_rect.right(), gy)], Stroke::new(1.0_f32, col));
        gy += grid;
        row_idx += 1;
    }

    // Right-Click on empty canvas -> Open UE5 Floating Node Menu!
    if canvas_resp.secondary_clicked() {
        if state.dragging_pin.is_some() {
            state.dragging_pin = None;
        } else if let Some(mpos) = ui.input(|i| i.pointer.interact_pos()) {
            state.context_search.clear();
            state.node_menu = Some(NodeActionMenu {
                screen_pos: mpos,
                graph_pos: to_graph(mpos),
                from_pin: None,
                context_sensitive: false,
                just_opened: true,
            });
        }
    }
    // Left-Click on empty canvas closes menu & clears selection
    if canvas_resp.clicked() && state.dragging_pin.is_none() {
        state.node_menu = None;
    }

    // 1. DRAW & INTERACT WITH COMMENT BOXES (behind nodes; dragging a comment moves enclosed nodes!)
    let mut comment_drag_delta: Option<(Rect, Vec2)> = None;
    for c in &mut graph.comments {
        let cr = Rect::from_min_size(to_screen(c.position), Vec2::new(c.size[0], c.size[1]) * zoom);
        let is_sel = state.selection == BpSelection::Comment(c.id);
        let c_fill = Color32::from_rgba_unmultiplied(c.color[0], c.color[1], c.color[2], 36);
        let c_hdr = Color32::from_rgba_unmultiplied(c.color[0], c.color[1], c.color[2], 170);
        let border = if is_sel { Color32::from_rgb(245, 200, 72) } else { c_hdr };

        painter.rect_filled(cr, 6.0 * zoom, c_fill);
        let hdr_h = 24.0 * zoom;
        let hdr = Rect::from_min_size(cr.min, Vec2::new(cr.width(), hdr_h));
        painter.rect_filled(hdr, Rounding { nw: 6.0 * zoom, ne: 6.0 * zoom, sw: 0.0, se: 0.0 }, c_hdr);
        painter.rect_stroke(cr, 6.0 * zoom, Stroke::new(if is_sel { 2.0_f32 } else { 1.0_f32 }, border));
        painter.text(
            hdr.left_center() + Vec2::new(8.0 * zoom, 0.0),
            egui::Align2::LEFT_CENTER,
            &c.title,
            egui::FontId::proportional((12.0 * zoom).clamp(9.0, 16.0)),
            Color32::WHITE,
        );

        // Resize grip (bottom-right corner)
        let grip = Rect::from_min_max(cr.max - Vec2::splat(16.0 * zoom), cr.max);
        painter.line_segment(
            [Pos2::new(grip.left() + 4.0, grip.bottom() - 3.0), Pos2::new(grip.right() - 3.0, grip.top() + 4.0)],
            Stroke::new(1.5_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 130)),
        );
        let grip_resp = ui.interact(grip, ui.id().with(("bp_comment_resize", c.id)), Sense::drag());
        if grip_resp.dragged() {
            state.selection = BpSelection::Comment(c.id);
            c.size[0] = (c.size[0] + grip_resp.drag_delta().x / zoom).max(150.0);
            c.size[1] = (c.size[1] + grip_resp.drag_delta().y / zoom).max(80.0);
        }

        // Header drag moves the comment AND all nodes inside its bounds!
        let hdr_resp = ui.interact(hdr, ui.id().with(("bp_comment_hdr", c.id)), Sense::click_and_drag());
        if hdr_resp.clicked() || hdr_resp.drag_started() {
            state.selection = BpSelection::Comment(c.id);
            state.node_menu = None;
        }
        if hdr_resp.dragged() {
            let g_delta = hdr_resp.drag_delta() / zoom;
            let old_rect = Rect::from_min_size(Pos2::new(c.position[0], c.position[1]), Vec2::new(c.size[0], c.size[1]));
            c.position[0] += g_delta.x;
            c.position[1] += g_delta.y;
            comment_drag_delta = Some((old_rect, g_delta));
        }
    }
    if let Some((old_rect, g_delta)) = comment_drag_delta {
        for n in graph.nodes.values_mut() {
            let np = Pos2::new(n.position[0] + 60.0, n.position[1] + 24.0);
            if old_rect.contains(np) {
                n.position[0] += g_delta.x;
                n.position[1] += g_delta.y;
            }
        }
    }

    // 2. PRECOMPUTE ALL PIN SCREEN POSITIONS & HIT RECTS
    let mut out_pin_pos: std::collections::HashMap<(NodeId, String), (Pos2, PinType)> = std::collections::HashMap::new();
    let mut in_pin_pos: std::collections::HashMap<(NodeId, String), (Pos2, PinType)> = std::collections::HashMap::new();
    let node_ids: Vec<NodeId> = graph.nodes.keys().copied().collect();

    for &nid in &node_ids {
        let node = &graph.nodes[&nid];
        let (in_pins, out_pins) = node.kind.pins();
        let rows = in_pins.len().max(out_pins.len()).max(1);
        let node_w = 186.0 * zoom;
        let node_h = (28.0 + rows as f32 * 21.0 + 6.0) * zoom;
        let nrect = Rect::from_min_size(to_screen(node.position), Vec2::new(node_w, node_h));
        for (i, p) in in_pins.iter().enumerate() {
            in_pin_pos.insert(
                (nid, p.name.to_string()),
                (Pos2::new(nrect.left() + 10.0 * zoom, nrect.top() + (36.0 + i as f32 * 21.0) * zoom), p.pin_type),
            );
        }
        for (i, p) in out_pins.iter().enumerate() {
            out_pin_pos.insert(
                (nid, p.name.to_string()),
                (Pos2::new(nrect.right() - 10.0 * zoom, nrect.top() + (36.0 + i as f32 * 21.0) * zoom), p.pin_type),
            );
        }
    }

    // 3. DRAW CUBIC BEZIER WIRES
    for link in &graph.links {
        if let (Some(&(p0, pt)), Some(&(p1, _))) = (
            out_pin_pos.get(&(link.from_node, link.from_pin.clone())),
            in_pin_pos.get(&(link.to_node, link.to_pin.clone())),
        ) {
            let active = graph.last_executed.contains(&link.from_node) && graph.last_executed.contains(&link.to_node);
            let col = if active && pt == PinType::Exec {
                Color32::from_rgb(255, 165, 38)
            } else {
                pin_color(pt)
            };
            let tangent = ((p1.x - p0.x).abs() * 0.5).max(44.0 * zoom);
            let bez = CubicBezierShape::from_points_stroke(
                [p0, p0 + Vec2::new(tangent, 0.0), p1 - Vec2::new(tangent, 0.0), p1],
                false,
                Color32::TRANSPARENT,
                Stroke::new((if active { 3.0 } else { 2.1 }) * zoom, col),
            );
            painter.add(bez);
        }
    }

    // Active drag wire preview (follows mouse smoothly!)
    let pointer_pos = ui.input(|i| i.pointer.hover_pos().or_else(|| i.pointer.interact_pos()));
    if let Some(ref dp) = state.dragging_pin {
        let start_pos = if dp.is_output {
            out_pin_pos.get(&(dp.node_id, dp.pin_name.clone())).map(|x| x.0)
        } else {
            in_pin_pos.get(&(dp.node_id, dp.pin_name.clone())).map(|x| x.0)
        };
        if let (Some(p0), Some(mouse)) = (start_pos, pointer_pos) {
            let (a, b) = if dp.is_output { (p0, mouse) } else { (mouse, p0) };
            let tangent = ((b.x - a.x).abs() * 0.5).max(46.0 * zoom);
            let bez = CubicBezierShape::from_points_stroke(
                [a, a + Vec2::new(tangent, 0.0), b - Vec2::new(tangent, 0.0), b],
                false,
                Color32::TRANSPARENT,
                Stroke::new(2.5 * zoom, pin_color(dp.pin_type)),
            );
            painter.add(bez);
        }
    }

    // 4. DRAW NODES & INTERACTIVE DRAGGABLE PINS
    let mut new_link: Option<(NodeId, String, NodeId, String)> = None;
    let mut disconnect_req: Option<(NodeId, String)> = None;

    for nid in &node_ids {
        let nid = *nid;
        let (title, pos, kind, executed) = {
            let n = &graph.nodes[&nid];
            (n.title.clone(), n.position, n.kind.clone(), graph.last_executed.contains(&nid))
        };
        let (in_pins, out_pins) = kind.pins();
        let rows = in_pins.len().max(out_pins.len()).max(1);
        let inline_badge = node_inline_summary(&kind);
        let extra_h = if inline_badge.is_some() { 20.0 } else { 0.0 };
        let node_w = 192.0 * zoom;
        let node_h = (28.0 + rows as f32 * 21.0 + extra_h + 6.0) * zoom;
        let nrect = Rect::from_min_size(to_screen(pos), Vec2::new(node_w, node_h));

        let selected = state.selection == BpSelection::Node(nid);
        let border_col = if executed {
            Color32::from_rgb(255, 165, 38)
        } else if selected {
            Color32::from_rgb(245, 200, 72)
        } else {
            theme::UE5_BORDER
        };

        // Subtle drop shadow
        painter.rect_filled(
            nrect.translate(Vec2::new(2.0, 3.0)),
            6.0 * zoom,
            Color32::from_rgba_unmultiplied(0, 0, 0, 95),
        );
        painter.rect_filled(nrect, 6.0 * zoom, Color32::from_rgba_unmultiplied(27, 30, 38, 245));
        let hdr = Rect::from_min_size(nrect.min, Vec2::new(node_w, 25.0 * zoom));
        painter.rect_filled(hdr, Rounding { nw: 6.0 * zoom, ne: 6.0 * zoom, sw: 0.0, se: 0.0 }, node_header_color(&kind));
        painter.rect_stroke(nrect, 6.0 * zoom, Stroke::new(if selected || executed { 2.0_f32 } else { 1.0_f32 }, border_col));
        painter.text(
            hdr.left_center() + Vec2::new(8.0 * zoom, 0.0),
            egui::Align2::LEFT_CENTER,
            &title,
            egui::FontId::proportional((11.5 * zoom).clamp(8.5, 16.0)),
            Color32::WHITE,
        );

        // UE5-style inline value pill at bottom of node (shows selected Level, Key, Actor, Delay, Var, etc.!)
        if let Some(ref badge) = inline_badge {
            let pill_rect = Rect::from_min_max(
                Pos2::new(nrect.left() + 7.0 * zoom, nrect.bottom() - 21.0 * zoom),
                Pos2::new(nrect.right() - 7.0 * zoom, nrect.bottom() - 5.0 * zoom),
            );
            painter.rect_filled(pill_rect, 3.0 * zoom, Color32::from_rgba_unmultiplied(14, 17, 24, 220));
            painter.rect_stroke(pill_rect, 3.0 * zoom, Stroke::new(1.0_f32, Color32::from_rgb(56, 66, 86)));
            painter.text(
                pill_rect.left_center() + Vec2::new(5.0 * zoom, 0.0),
                egui::Align2::LEFT_CENTER,
                badge,
                egui::FontId::proportional((9.5 * zoom).clamp(7.5, 13.0)),
                Color32::from_rgb(185, 220, 255),
            );
        }

        // Pin interactions FIRST (so dragging a pin takes priority over dragging the node body!)
        let mut pin_captured = false;

        // Input Pins
        for (i, p) in in_pins.iter().enumerate() {
            let ppos = Pos2::new(nrect.left() + 10.0 * zoom, nrect.top() + (36.0 + i as f32 * 21.0) * zoom);
            let prect = Rect::from_center_size(ppos, Vec2::splat(18.0 * zoom));
            let resp = ui.interact(prect, ui.id().with(("bp_in", nid, p.name)), Sense::click_and_drag());
            let pcol = pin_color(p.pin_type);
            let hovered = resp.hovered();

            if p.pin_type == PinType::Exec {
                // UE5 arrow-style Exec pin
                let r = 4.8 * zoom;
                painter.rect_filled(Rect::from_center_size(ppos, Vec2::splat(r * 2.0)), 1.5, pcol);
            } else {
                painter.circle_filled(ppos, (if hovered { 5.8 } else { 4.6 }) * zoom, pcol);
            }
            if hovered {
                painter.circle_stroke(ppos, 7.5 * zoom, Stroke::new(1.5_f32, Color32::WHITE));
            }
            painter.text(
                ppos + Vec2::new(10.0 * zoom, 0.0),
                egui::Align2::LEFT_CENTER,
                p.label,
                egui::FontId::proportional((10.0 * zoom).clamp(8.0, 14.0)),
                Color32::from_rgb(212, 216, 224),
            );

            if resp.drag_started() {
                pin_captured = true;
                state.node_menu = None;
                state.dragging_pin = Some(DraggedPin {
                    node_id: nid,
                    pin_name: p.name.to_string(),
                    pin_type: p.pin_type,
                    is_output: false,
                });
            } else if resp.secondary_clicked() || (resp.clicked() && ui.input(|i| i.modifiers.alt)) {
                pin_captured = true;
                disconnect_req = Some((nid, p.name.to_string()));
            }
        }

        // Output Pins
        for (i, p) in out_pins.iter().enumerate() {
            let ppos = Pos2::new(nrect.right() - 10.0 * zoom, nrect.top() + (36.0 + i as f32 * 21.0) * zoom);
            let prect = Rect::from_center_size(ppos, Vec2::splat(18.0 * zoom));
            let resp = ui.interact(prect, ui.id().with(("bp_out", nid, p.name)), Sense::click_and_drag());
            let pcol = pin_color(p.pin_type);
            let hovered = resp.hovered();

            if p.pin_type == PinType::Exec {
                let r = 4.8 * zoom;
                painter.rect_filled(Rect::from_center_size(ppos, Vec2::splat(r * 2.0)), 1.5, pcol);
            } else {
                painter.circle_filled(ppos, (if hovered { 5.8 } else { 4.6 }) * zoom, pcol);
            }
            if hovered {
                painter.circle_stroke(ppos, 7.5 * zoom, Stroke::new(1.5_f32, Color32::WHITE));
            }
            painter.text(
                ppos - Vec2::new(10.0 * zoom, 0.0),
                egui::Align2::RIGHT_CENTER,
                p.label,
                egui::FontId::proportional((10.0 * zoom).clamp(8.0, 14.0)),
                Color32::from_rgb(212, 216, 224),
            );

            if resp.drag_started() {
                pin_captured = true;
                state.node_menu = None;
                state.dragging_pin = Some(DraggedPin {
                    node_id: nid,
                    pin_name: p.name.to_string(),
                    pin_type: p.pin_type,
                    is_output: true,
                });
            } else if resp.secondary_clicked() || (resp.clicked() && ui.input(|i| i.modifiers.alt)) {
                pin_captured = true;
                disconnect_req = Some((nid, p.name.to_string()));
            }
        }

        // Full Node Body Drag (inner area excluding pin strips so dragging a node works effortlessly anywhere!)
        let body_drag_rect = Rect::from_min_max(
            Pos2::new(nrect.left() + 18.0 * zoom, nrect.top()),
            Pos2::new(nrect.right() - 18.0 * zoom, nrect.bottom()),
        );
        let body_resp = ui.interact(body_drag_rect, ui.id().with(("bp_node_body", nid)), Sense::click_and_drag());
        if !pin_captured && state.dragging_pin.is_none() {
            if body_resp.drag_started() {
                state.push_undo(graph);
            }
            if body_resp.clicked() || body_resp.drag_started() {
                state.selection = BpSelection::Node(nid);
                state.node_menu = None;
            }
            if body_resp.dragged_by(egui::PointerButton::Primary) {
                if let Some(n) = graph.nodes.get_mut(&nid) {
                    n.position[0] += body_resp.drag_delta().x / zoom;
                    n.position[1] += body_resp.drag_delta().y / zoom;
                }
            }
            if body_resp.drag_stopped() && state.snap_to_grid {
                if let Some(n) = graph.nodes.get_mut(&nid) {
                    n.position[0] = (n.position[0] / 16.0).round() * 16.0;
                    n.position[1] = (n.position[1] / 16.0).round() * 16.0;
                }
            }
            // UE5-style Node Explanation Balloon on Hover
            if state.node_menu.is_none() && !body_resp.dragged() {
                let tip_title = title.clone();
                let tip_desc = crate::blueprint_palette::node_tooltip(&kind);
                let tip_col = node_header_color(&kind);
                body_resp.on_hover_ui(|ui| {
                    ui.set_max_width(275.0);
                    ui.horizontal(|ui| {
                        ui.colored_label(tip_col, "●");
                        ui.label(egui::RichText::new(&tip_title).strong().size(12.5).color(Color32::WHITE));
                    });
                    ui.add_space(2.0);
                    ui.label(
                        egui::RichText::new(tip_desc)
                            .size(11.5)
                            .color(Color32::from_rgb(208, 214, 224)),
                    );
                });
            }
        }
    }

    // 5. HANDLE DRAGGED PIN RELEASE (SIGNATURE UE5 WORKFLOW!):
    //    - Released near a compatible pin -> Connect wire!
    //    - Released on empty canvas -> Open searchable Node Action Menu at drop point & auto-connect!
    if ui.input(|i| i.pointer.primary_released()) {
        if let Some(dp) = state.dragging_pin.take() {
            if let Some(drop_pos) = pointer_pos {
                let hit_radius = 22.0 * zoom;
                let mut connected = false;
                if dp.is_output {
                    // Look for closest compatible Input pin
                    if let Some(((tid, tpin), _)) = in_pin_pos
                        .iter()
                        .filter(|((tid, _), (ppos, pt))| {
                            *tid != dp.node_id && pins_compatible(dp.pin_type, *pt) && ppos.distance(drop_pos) <= hit_radius
                        })
                        .min_by(|a, b| {
                            a.1.0.distance(drop_pos)
                                .partial_cmp(&b.1.0.distance(drop_pos))
                                .unwrap_or(std::cmp::Ordering::Equal)
                        })
                    {
                        new_link = Some((dp.node_id, dp.pin_name.clone(), *tid, tpin.clone()));
                        connected = true;
                    }
                } else {
                    // Look for closest compatible Output pin
                    if let Some(((fid, fpin), _)) = out_pin_pos
                        .iter()
                        .filter(|((fid, _), (ppos, pt))| {
                            *fid != dp.node_id && pins_compatible(*pt, dp.pin_type) && ppos.distance(drop_pos) <= hit_radius
                        })
                        .min_by(|a, b| {
                            a.1.0.distance(drop_pos)
                                .partial_cmp(&b.1.0.distance(drop_pos))
                                .unwrap_or(std::cmp::Ordering::Equal)
                        })
                    {
                        new_link = Some((*fid, fpin.clone(), dp.node_id, dp.pin_name.clone()));
                        connected = true;
                    }
                }

                // Dropped on empty canvas -> Pop up the UE5 Node Action Menu right here!
                if !connected && canvas_rect.contains(drop_pos) {
                    state.context_search.clear();
                    state.node_menu = Some(NodeActionMenu {
                        screen_pos: drop_pos,
                        graph_pos: to_graph(drop_pos),
                        from_pin: Some(dp),
                        context_sensitive: true,
                        just_opened: true,
                    });
                }
            }
        }
    }

    if let Some((fnid, fpin, tnid, tpin)) = new_link {
        state.push_undo(graph);
        graph.connect(fnid, &fpin, tnid, &tpin);
        graph.compile_report.status = CompileStatus::Dirty;
    }
    if let Some((nid, pin)) = disconnect_req {
        state.push_undo(graph);
        graph.disconnect_pin(nid, &pin);
        graph.compile_report.status = CompileStatus::Dirty;
    }

    // 5b. UE5 Graph Minimap (Bottom-Right Corner Overview)
    if state.show_minimap {
        crate::blueprint_minimap::draw_blueprint_minimap(
            &painter,
            graph,
            &state.selection,
            canvas_rect,
            to_graph(canvas_rect.min),
            to_graph(canvas_rect.max),
        );
    }

    // 6. FLOATING UE5 NODE ACTION MENU (with smooth fade-in animation & auto-connect!)
    let menu_open = state.node_menu.is_some();
    let (menu_t, menu_frame) = crate::ue5_panels::animate_window_open(ui.ctx(), "bp_node_action_menu", menu_open);
    if let Some(mut menu) = state.node_menu.clone() {
        let scr = ui.ctx().screen_rect();
        let menu_w = 270.0;
        let menu_h = 330.0;
        let clamped_x = menu.screen_pos.x.clamp(scr.left() + 8.0, (scr.right() - menu_w - 8.0).max(scr.left() + 8.0));
        let clamped_y = menu.screen_pos.y.clamp(scr.top() + 8.0, (scr.bottom() - menu_h - 8.0).max(scr.top() + 8.0));
        let mut close_menu = false;

        egui::Area::new(egui::Id::new("ue5_bp_floating_node_menu"))
            .fixed_pos(Pos2::new(clamped_x, clamped_y + (1.0 - menu_t) * 10.0))
            .order(egui::Order::Foreground)
            .show(ui.ctx(), |ui| {
                menu_frame.show(ui, |ui| {
                    ui.multiply_opacity(menu_t);
                    ui.set_width(menu_w);

                    ui.horizontal(|ui| {
                        ui.colored_label(
                            theme::UE5_ACCENT,
                            egui::RichText::new("All Actions for this Blueprint").strong().size(12.0),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("✕").clicked() {
                                close_menu = true;
                            }
                            if menu.from_pin.is_some() {
                                ui.checkbox(&mut menu.context_sensitive, "Context");
                            }
                        });
                    });

                    if let Some(ref fp) = menu.from_pin {
                        ui.colored_label(
                            pin_color(fp.pin_type),
                            egui::RichText::new(format!(
                                "Auto-connect from {} ({:?})",
                                fp.pin_name, fp.pin_type
                            ))
                            .small(),
                        );
                    }

                    let search_resp = ui.add_sized(
                        [menu_w - 8.0, 22.0],
                        egui::TextEdit::singleline(&mut state.context_search)
                            .hint_text("Search nodes (Branch, Damage, Vec3, Comment...)"),
                    );
                    if menu.just_opened {
                        search_resp.request_focus();
                        menu.just_opened = false;
                    }
                    ui.separator();

                    let q = state.context_search.trim().to_lowercase();
                    let spawn_and_wire = |graph: &mut BlueprintGraph,
                                          state: &mut BlueprintEditorState,
                                          title: &str,
                                          kind: BlueprintNodeKind,
                                          menu: &NodeActionMenu| {
                        state.push_undo(graph);
                        let nid = graph.add_node(title, menu.graph_pos, kind);
                        if let Some(ref fp) = menu.from_pin {
                            auto_connect_dragged_pin(graph, fp, nid);
                        }
                        graph.compile_report.status = CompileStatus::Dirty;
                        state.selection = BpSelection::Node(nid);
                    };

                    let matches_pin_filter = |kind: &BlueprintNodeKind| -> bool {
                        if !menu.context_sensitive {
                            return true;
                        }
                        let Some(ref fp) = menu.from_pin else {
                            return true;
                        };
                        let (ins, outs) = kind.pins();
                        if fp.is_output {
                            ins.iter().any(|p| pins_compatible(fp.pin_type, p.pin_type))
                        } else {
                            outs.iter().any(|p| pins_compatible(p.pin_type, fp.pin_type))
                        }
                    };

                    egui::ScrollArea::vertical().max_height(245.0).show(ui, |ui| {
                        // Quick "Add Comment..." option
                        if q.is_empty() || "comment".contains(&q) {
                            let c_resp = ui.selectable_label(false, "💬 [Comment] Add Comment Box Here");
                            c_resp.clone().on_hover_ui(|ui| {
                                ui.set_max_width(260.0);
                                ui.label(egui::RichText::new("Comment Box").strong().color(Color32::WHITE));
                                ui.label(
                                    egui::RichText::new("Crea un riquadro colorato per organizzare e documentare gruppi di nodi (scorciatoia: C).")
                                        .size(11.5)
                                        .color(Color32::from_rgb(208, 214, 224)),
                                );
                            });
                            if c_resp.clicked() {
                                state.push_undo(graph);
                                graph.add_comment("Comment Block", menu.graph_pos, [300.0, 160.0], [48, 102, 168]);
                                if let Some(last) = graph.comments.last() {
                                    state.selection = BpSelection::Comment(last.id);
                                }
                                close_menu = true;
                            }
                            ui.separator();
                        }

                        // Categorized Game-Dev Node Catalog
                        let catalog = build_node_catalog();
                        let mut categories: Vec<&str> = Vec::new();
                        for (cat, _, _) in &catalog {
                            if !categories.contains(cat) {
                                categories.push(cat);
                            }
                        }

                        for cat in categories {
                            let items: Vec<(&str, BlueprintNodeKind)> = catalog
                                .iter()
                                .filter(|(c, name, kind)| {
                                    *c == cat
                                        && matches_pin_filter(kind)
                                        && (q.is_empty()
                                            || name.to_lowercase().contains(&q)
                                            || cat.to_lowercase().contains(&q))
                                })
                                .map(|(_, name, kind)| (*name, kind.clone()))
                                .collect();
                            if items.is_empty() {
                                continue;
                            }
                            let open_cat = !q.is_empty() || cat == "Flow Control" || cat == "Actor & World" || cat == "Events";
                            egui::CollapsingHeader::new(cat)
                                .default_open(open_cat)
                                .show(ui, |ui| {
                                    for (name, kind) in items {
                                        let item_resp = ui.selectable_label(false, name);
                                        let tip_desc = crate::blueprint_palette::node_tooltip(&kind);
                                        let tip_col = node_header_color(&kind);
                                        item_resp.clone().on_hover_ui(|ui| {
                                            ui.set_max_width(275.0);
                                            ui.horizontal(|ui| {
                                                ui.colored_label(tip_col, "●");
                                                ui.label(egui::RichText::new(name).strong().size(12.5).color(Color32::WHITE));
                                            });
                                            ui.add_space(2.0);
                                            ui.label(
                                                egui::RichText::new(tip_desc)
                                                    .size(11.5)
                                                    .color(Color32::from_rgb(208, 214, 224)),
                                            );
                                        });
                                        if item_resp.clicked() {
                                            spawn_and_wire(graph, state, name, kind, &menu);
                                            close_menu = true;
                                        }
                                    }
                                });
                        }

                        // User Functions, Macros, Variables, Dispatchers
                        if !fn_names.is_empty() {
                            egui::CollapsingHeader::new("My Functions").default_open(!q.is_empty()).show(ui, |ui| {
                                for fname in fn_names {
                                    if !q.is_empty() && !fname.to_lowercase().contains(&q) { continue; }
                                    let kind = BlueprintNodeKind::CallFunction { function_name: fname.clone() };
                                    if !matches_pin_filter(&kind) { continue; }
                                    if ui.selectable_label(false, format!("f Call {}", fname)).clicked() {
                                        spawn_and_wire(graph, state, &format!("Call {}", fname), kind, &menu);
                                        close_menu = true;
                                    }
                                }
                            });
                        }
                        if !mac_names.is_empty() {
                            egui::CollapsingHeader::new("My Macros").default_open(!q.is_empty()).show(ui, |ui| {
                                for mname in mac_names {
                                    if !q.is_empty() && !mname.to_lowercase().contains(&q) { continue; }
                                    let kind = BlueprintNodeKind::CallMacro { macro_name: mname.clone() };
                                    if !matches_pin_filter(&kind) { continue; }
                                    if ui.selectable_label(false, format!("M {}", mname)).clicked() {
                                        spawn_and_wire(graph, state, &format!("Macro {}", mname), kind, &menu);
                                        close_menu = true;
                                    }
                                }
                            });
                        }
                        if !var_names.is_empty() {
                            egui::CollapsingHeader::new("My Variables").default_open(!q.is_empty()).show(ui, |ui| {
                                for vname in var_names {
                                    if !q.is_empty() && !vname.to_lowercase().contains(&q) { continue; }
                                    let get_k = BlueprintNodeKind::GetVariable { name: vname.clone() };
                                    if matches_pin_filter(&get_k) && ui.selectable_label(false, format!("Get {}", vname)).clicked() {
                                        spawn_and_wire(graph, state, &format!("Get {}", vname), get_k, &menu);
                                        close_menu = true;
                                    }
                                    let set_k = BlueprintNodeKind::SetVariable { name: vname.clone() };
                                    if matches_pin_filter(&set_k) && ui.selectable_label(false, format!("Set {}", vname)).clicked() {
                                        spawn_and_wire(graph, state, &format!("Set {}", vname), set_k, &menu);
                                        close_menu = true;
                                    }
                                }
                            });
                        }
                        if !disp_names.is_empty() {
                            egui::CollapsingHeader::new("Event Dispatchers").default_open(!q.is_empty()).show(ui, |ui| {
                                let bp_self = graph.name.clone();
                                for dname in disp_names {
                                    if !q.is_empty() && !dname.to_lowercase().contains(&q) { continue; }
                                    let call_kind = BlueprintNodeKind::CallDispatcher { dispatcher_name: dname.clone() };
                                    if matches_pin_filter(&call_kind)
                                        && ui.selectable_label(false, format!("⚡ Call {}", dname)).clicked()
                                    {
                                        spawn_and_wire(graph, state, &format!("Call {}", dname), call_kind, &menu);
                                        close_menu = true;
                                    }
                                    let bind_kind = BlueprintNodeKind::BindEventToDispatcher {
                                        target_blueprint: bp_self.clone(),
                                        dispatcher_name: dname.clone(),
                                        bound_event: format!("{}_Event", dname),
                                    };
                                    if matches_pin_filter(&bind_kind)
                                        && ui.selectable_label(false, format!("🔗 Bind Event to {}", dname)).clicked()
                                    {
                                        spawn_and_wire(graph, state, &format!("Bind Event to {}", dname), bind_kind, &menu);
                                        close_menu = true;
                                    }
                                    let unbind_kind = BlueprintNodeKind::UnbindEventFromDispatcher {
                                        target_blueprint: bp_self.clone(),
                                        dispatcher_name: dname.clone(),
                                        bound_event: format!("{}_Event", dname),
                                    };
                                    if matches_pin_filter(&unbind_kind)
                                        && ui.selectable_label(false, format!("✂ Unbind Event from {}", dname)).clicked()
                                    {
                                        spawn_and_wire(graph, state, &format!("Unbind Event from {}", dname), unbind_kind, &menu);
                                        close_menu = true;
                                    }
                                    let unbind_all_kind = BlueprintNodeKind::UnbindAllFromDispatcher {
                                        target_blueprint: bp_self.clone(),
                                        dispatcher_name: dname.clone(),
                                    };
                                    if matches_pin_filter(&unbind_all_kind)
                                        && ui.selectable_label(false, format!("🧹 Unbind All from {}", dname)).clicked()
                                    {
                                        spawn_and_wire(graph, state, &format!("Unbind All from {}", dname), unbind_all_kind, &menu);
                                        close_menu = true;
                                    }
                                }
                            });
                        }
                    });
                });
            });

        if close_menu {
            state.node_menu = None;
        } else {
            state.node_menu = Some(menu);
        }
    }
}

/// Compact UE5-style inline value preview shown directly at the bottom of a Blueprint node card.
fn node_inline_summary(kind: &BlueprintNodeKind) -> Option<String> {
    let trunc = |s: &str, max: usize| -> String {
        if s.chars().count() > max {
            format!("{}…", s.chars().take(max.saturating_sub(1)).collect::<String>())
        } else {
            s.to_string()
        }
    };
    match kind {
        BlueprintNodeKind::OpenLevel { level_name } => Some(format!("🗺 {}", trunc(level_name, 20))),
        BlueprintNodeKind::OpenLevelTravel { level_name, fade_s, .. } => {
            Some(format!("🗺 {} ({:.1}s)", trunc(level_name, 14), fade_s))
        }
        BlueprintNodeKind::LoadStreamLevel { level_name, .. } => Some(format!("⬇ {}", trunc(level_name, 20))),
        BlueprintNodeKind::UnloadStreamLevel { level_name } => Some(format!("⬆ {}", trunc(level_name, 20))),
        BlueprintNodeKind::GetGameInstanceVar { key } => Some(format!("🌐 {}", trunc(key, 20))),
        BlueprintNodeKind::SetGameInstanceVar { key, value } => {
            Some(format!("🌐 {} = {}", trunc(key, 10), trunc(value, 8)))
        }
        BlueprintNodeKind::EventInputKey { key } => Some(format!("⌨ [{}]", trunc(key, 16))),
        BlueprintNodeKind::EventOnOverlap { tag_filter } => {
            let lbl = if tag_filter.trim().is_empty() { "Any Actor" } else { tag_filter.as_str() };
            Some(format!("🎯 {}", trunc(lbl, 18)))
        }
        BlueprintNodeKind::EventTimer { timer_name, interval } => {
            Some(format!("⏱ {} ({:.1}s)", trunc(timer_name, 10), interval))
        }
        BlueprintNodeKind::Delay { seconds } => Some(format!("⏱ {:.2}s", seconds)),
        BlueprintNodeKind::PrintLog { message } => Some(format!("💬 \"{}\"", trunc(message, 18))),
        BlueprintNodeKind::GetVariable { name } | BlueprintNodeKind::SetVariable { name } => {
            Some(format!("📌 {}", trunc(name, 20)))
        }
        BlueprintNodeKind::IncrementVar { name, delta } => {
            Some(format!("📌 {} {:+.1}", trunc(name, 12), delta))
        }
        BlueprintNodeKind::ConstFloat(v) => Some(format!("{:.2}", v)),
        BlueprintNodeKind::ConstInt(v) => Some(format!("{}", v)),
        BlueprintNodeKind::ConstBool(b) => Some(if *b { "✓ true".into() } else { "✕ false".into() }),
        BlueprintNodeKind::ConstString(s) => Some(format!("\"{}\"", trunc(s, 20))),
        BlueprintNodeKind::SpawnEntity { name, mesh, .. } => {
            Some(format!("✨ {} ({})", trunc(name, 10), trunc(mesh, 8)))
        }
        BlueprintNodeKind::DestroyEntity { entity_name }
        | BlueprintNodeKind::GetActorLocation { entity_name }
        | BlueprintNodeKind::MoveEntity { entity_name, .. }
        | BlueprintNodeKind::SetEntityPosition { entity_name, .. }
        | BlueprintNodeKind::RotateEntityYaw { entity_name, .. }
        | BlueprintNodeKind::SetActorScale { entity_name, .. }
        | BlueprintNodeKind::SetEntityActive { entity_name, .. }
        | BlueprintNodeKind::AddPhysicsImpulse { entity_name, .. }
        | BlueprintNodeKind::MoveNpcTo { entity_name, .. } => Some(format!("🎭 {}", trunc(entity_name, 20))),
        BlueprintNodeKind::SetEntityMaterial { entity_name, material } => {
            Some(format!("🎨 {} -> {}", trunc(entity_name, 9), trunc(material, 9)))
        }
        BlueprintNodeKind::ApplyDamage { target_name, amount } => {
            Some(format!("💥 {} (-{:.0})", trunc(target_name, 11), amount))
        }
        BlueprintNodeKind::PlayAnimation { entity_name, state_name } => {
            Some(format!("🦴 {}: {}", trunc(entity_name, 9), trunc(state_name, 9)))
        }
        BlueprintNodeKind::PlaySoundSurface { surface } => Some(format!("🔊 {}", trunc(surface, 18))),
        BlueprintNodeKind::CastToClass { target_class, .. } => Some(format!("🔷 As {}", trunc(target_class, 16))),
        BlueprintNodeKind::SaveGameSlot { slot_name } | BlueprintNodeKind::LoadGameSlot { slot_name } => {
            Some(format!("💾 {}", trunc(slot_name, 18)))
        }
        BlueprintNodeKind::SetHudText { widget_name, text } => {
            Some(format!("🖼 {}: {}", trunc(widget_name, 8), trunc(text, 10)))
        }
        _ => None,
    }
}
