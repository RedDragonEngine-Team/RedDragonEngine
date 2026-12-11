//! Blueprint Node Graph Interactive Canvas (Dragging, Bezier Wires, Comment Boxes, Context Palette & Minimap).

use super::{
    auto_connect_dragged_pin, BlueprintEditorState, BpSelection, DraggedPin, NodeActionMenu,
};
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

    // Pan Canvas with Middle Mouse, Right-Drag, or Primary Drag on empty background (when NOT Shift-selecting!)
    let shift_down = ui.input(|i| i.modifiers.shift);
    if state.dragging_pin.is_none()
        && state.marquee_start.is_none()
        && (canvas_resp.dragged_by(egui::PointerButton::Middle)
            || (canvas_resp.dragged_by(egui::PointerButton::Primary) && !shift_down)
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
        let col = if col_idx % 4 == 0 {
            Color32::from_rgb(31, 35, 44)
        } else {
            Color32::from_rgb(23, 26, 33)
        };
        painter.line_segment(
            [
                Pos2::new(gx, canvas_rect.top()),
                Pos2::new(gx, canvas_rect.bottom()),
            ],
            Stroke::new(1.0_f32, col),
        );
        gx += grid;
        col_idx += 1;
    }
    let mut gy = canvas_rect.top() + oy;
    let mut row_idx = 0i32;
    while gy < canvas_rect.bottom() {
        let col = if row_idx % 4 == 0 {
            Color32::from_rgb(31, 35, 44)
        } else {
            Color32::from_rgb(23, 26, 33)
        };
        painter.line_segment(
            [
                Pos2::new(canvas_rect.left(), gy),
                Pos2::new(canvas_rect.right(), gy),
            ],
            Stroke::new(1.0_f32, col),
        );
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
    // Left-Click on empty canvas closes menu & clears multi-selection
    if canvas_resp.clicked() && state.dragging_pin.is_none() {
        state.node_menu = None;
        state.selected_nodes.clear();
    }
    // UE5 Marquee Box Selection: ONLY when holding Shift + dragging Left Mouse Button on empty canvas!
    if canvas_resp.drag_started_by(egui::PointerButton::Primary)
        && ui.input(|i| i.modifiers.shift)
        && state.dragging_pin.is_none()
    {
        state.node_menu = None;
        state.marquee_start = ui.input(|i| i.pointer.interact_pos());
        state.selected_nodes.clear();
    }

    // 1. DRAW & INTERACT WITH COMMENT BOXES (behind nodes; dragging a comment moves enclosed nodes!)
    let mut comment_drag_delta: Option<(Rect, Vec2)> = None;
    for c in &mut graph.comments {
        let cr = Rect::from_min_size(
            to_screen(c.position),
            Vec2::new(c.size[0], c.size[1]) * zoom,
        );
        let is_sel = state.selection == BpSelection::Comment(c.id);
        let c_fill = Color32::from_rgba_unmultiplied(c.color[0], c.color[1], c.color[2], 36);
        let c_hdr = Color32::from_rgba_unmultiplied(c.color[0], c.color[1], c.color[2], 170);
        let border = if is_sel {
            Color32::from_rgb(245, 200, 72)
        } else {
            c_hdr
        };

        painter.rect_filled(cr, 6.0 * zoom, c_fill);
        let hdr_h = 24.0 * zoom;
        let hdr = Rect::from_min_size(cr.min, Vec2::new(cr.width(), hdr_h));
        painter.rect_filled(
            hdr,
            Rounding {
                nw: 6.0 * zoom,
                ne: 6.0 * zoom,
                sw: 0.0,
                se: 0.0,
            },
            c_hdr,
        );
        painter.rect_stroke(
            cr,
            6.0 * zoom,
            Stroke::new(if is_sel { 2.0_f32 } else { 1.0_f32 }, border),
        );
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
            [
                Pos2::new(grip.left() + 4.0, grip.bottom() - 3.0),
                Pos2::new(grip.right() - 3.0, grip.top() + 4.0),
            ],
            Stroke::new(1.5_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 130)),
        );
        let grip_resp = ui.interact(
            grip,
            ui.id().with(("bp_comment_resize", c.id)),
            Sense::drag(),
        );
        if grip_resp.dragged() {
            state.selection = BpSelection::Comment(c.id);
            c.size[0] = (c.size[0] + grip_resp.drag_delta().x / zoom).max(150.0);
            c.size[1] = (c.size[1] + grip_resp.drag_delta().y / zoom).max(80.0);
        }

        // Header drag moves the comment AND all nodes inside its bounds!
        let hdr_resp = ui.interact(
            hdr,
            ui.id().with(("bp_comment_hdr", c.id)),
            Sense::click_and_drag(),
        );
        if hdr_resp.clicked() || hdr_resp.drag_started() {
            state.selection = BpSelection::Comment(c.id);
            state.node_menu = None;
        }
        if hdr_resp.dragged() {
            let g_delta = hdr_resp.drag_delta() / zoom;
            let old_rect = Rect::from_min_size(
                Pos2::new(c.position[0], c.position[1]),
                Vec2::new(c.size[0], c.size[1]),
            );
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

    // 2. PRECOMPUTE CONNECTED PIN SETS & EXACT PIN SCREEN POSITIONS
    let mut connected_out: std::collections::HashSet<(NodeId, String)> =
        std::collections::HashSet::new();
    let mut connected_in: std::collections::HashSet<(NodeId, String)> =
        std::collections::HashSet::new();
    for l in &graph.links {
        connected_out.insert((l.from_node, l.from_pin.clone()));
        connected_in.insert((l.to_node, l.to_pin.clone()));
    }

    let mut out_pin_pos: std::collections::HashMap<(NodeId, String), (Pos2, PinType)> =
        std::collections::HashMap::new();
    let mut in_pin_pos: std::collections::HashMap<(NodeId, String), (Pos2, PinType)> =
        std::collections::HashMap::new();
    let node_ids: Vec<NodeId> = graph.nodes.keys().copied().collect();

    let node_header_height = |kind: &BlueprintNodeKind| -> f32 {
        match kind {
            BlueprintNodeKind::EventCustom { .. }
            | BlueprintNodeKind::EventOnInterfaceMessage { .. }
            | BlueprintNodeKind::LevelActorRef { .. } => 34.0,
            _ => 25.0,
        }
    };

    for &nid in &node_ids {
        let node = &graph.nodes[&nid];
        if let BlueprintNodeKind::Reroute { pin_type } = node.kind {
            let center = to_screen(node.position);
            let (in_name, out_name) = if pin_type == PinType::Exec {
                ("exec_in", "exec_out")
            } else {
                ("in", "out")
            };
            in_pin_pos.insert(
                (nid, in_name.to_string()),
                (center - Vec2::new(6.0 * zoom, 0.0), pin_type),
            );
            out_pin_pos.insert(
                (nid, out_name.to_string()),
                (center + Vec2::new(6.0 * zoom, 0.0), pin_type),
            );
            continue;
        }
        let (in_pins, out_pins) = node.kind.pins();
        let hdr_h = node_header_height(&node.kind);
        let body_out_count = out_pins
            .iter()
            .filter(|p| !(p.pin_type == PinType::Delegate && p.name == "delegate_out"))
            .count();
        let rows = in_pins.len().max(body_out_count).max(1);
        let extra_h = if node_inline_summary(&node.kind).is_some() {
            20.0
        } else {
            0.0
        };
        let node_w = 192.0 * zoom;
        let node_h = (hdr_h + 4.0 + rows as f32 * 22.0 + extra_h + 6.0) * zoom;
        let nrect = Rect::from_min_size(to_screen(node.position), Vec2::new(node_w, node_h));
        for (i, p) in in_pins.iter().enumerate() {
            in_pin_pos.insert(
                (nid, p.name.to_string()),
                (
                    Pos2::new(
                        nrect.left() + 12.0 * zoom,
                        nrect.top() + (hdr_h + 14.0 + i as f32 * 22.0) * zoom,
                    ),
                    p.pin_type,
                ),
            );
        }
        let mut out_row = 0usize;
        for p in &out_pins {
            if p.pin_type == PinType::Delegate && p.name == "delegate_out" {
                // Iconic UE5 Red Rounded Square in top-right of Event header bar!
                out_pin_pos.insert(
                    (nid, p.name.to_string()),
                    (
                        Pos2::new(
                            nrect.right() - 13.0 * zoom,
                            nrect.top() + (hdr_h * 0.5) * zoom,
                        ),
                        p.pin_type,
                    ),
                );
            } else {
                out_pin_pos.insert(
                    (nid, p.name.to_string()),
                    (
                        Pos2::new(
                            nrect.right() - 12.0 * zoom,
                            nrect.top() + (hdr_h + 14.0 + out_row as f32 * 22.0) * zoom,
                        ),
                        p.pin_type,
                    ),
                );
                out_row += 1;
            }
        }
    }

    // 3. DRAW CUBIC BEZIER WIRES + INTERACTIVE WIRE HIT-TESTING (Double-Click -> UE5 Reroute Bridge!)
    let pointer_pos = ui.input(|i| i.pointer.hover_pos().or_else(|| i.pointer.interact_pos()));
    let mut hovered_wire: Option<(usize, PinType, Pos2)> = None;
    if state.dragging_pin.is_none() {
        if let Some(mpos) = pointer_pos {
            let mut best_dist = 8.0 * zoom;
            for (li, link) in graph.links.iter().enumerate() {
                if let (Some(&(p0, pt)), Some(&(p1, _))) = (
                    out_pin_pos.get(&(link.from_node, link.from_pin.clone())),
                    in_pin_pos.get(&(link.to_node, link.to_pin.clone())),
                ) {
                    let tangent = ((p1.x - p0.x).abs() * 0.5).max(40.0 * zoom);
                    let c0 = p0 + Vec2::new(tangent, 0.0);
                    let c1 = p1 - Vec2::new(tangent, 0.0);
                    let eval_bez = |t: f32| -> Pos2 {
                        let u = 1.0 - t;
                        let p = p0.to_vec2() * (u * u * u)
                            + c0.to_vec2() * (3.0 * u * u * t)
                            + c1.to_vec2() * (3.0 * u * t * t)
                            + p1.to_vec2() * (t * t * t);
                        p.to_pos2()
                    };
                    let mut prev = p0;
                    for s in 1..=16 {
                        let cur = eval_bez(s as f32 / 16.0);
                        let seg = cur - prev;
                        let len2 = seg.length_sq().max(1e-4);
                        let proj = ((mpos - prev).dot(seg) / len2).clamp(0.0, 1.0);
                        let closest = prev + seg * proj;
                        let d = mpos.distance(closest);
                        if d < best_dist {
                            best_dist = d;
                            hovered_wire = Some((li, pt, closest));
                        }
                        prev = cur;
                    }
                }
            }
        }
    }

    for (li, link) in graph.links.iter().enumerate() {
        if let (Some(&(p0, pt)), Some(&(p1, _))) = (
            out_pin_pos.get(&(link.from_node, link.from_pin.clone())),
            in_pin_pos.get(&(link.to_node, link.to_pin.clone())),
        ) {
            let active = graph.last_executed.contains(&link.from_node)
                && graph.last_executed.contains(&link.to_node);
            let is_hov = hovered_wire.map(|(idx, _, _)| idx == li).unwrap_or(false);
            let col = if active && pt == PinType::Exec {
                Color32::from_rgb(255, 165, 38)
            } else {
                pin_color(pt)
            };
            let tangent = ((p1.x - p0.x).abs() * 0.5).max(40.0 * zoom);
            let stroke_w = if is_hov {
                3.4
            } else if active {
                3.0
            } else if pt == PinType::Exec {
                2.4
            } else {
                2.0
            };
            let bez = CubicBezierShape::from_points_stroke(
                [
                    p0,
                    p0 + Vec2::new(tangent, 0.0),
                    p1 - Vec2::new(tangent, 0.0),
                    p1,
                ],
                false,
                Color32::TRANSPARENT,
                Stroke::new(stroke_w * zoom, col),
            );
            painter.add(bez);
            if active && pt == PinType::Exec {
                // Animated UE5 execution pulse dot traveling along the active Bezier wire
                let c1 = p0 + Vec2::new(tangent, 0.0);
                let c2 = p1 - Vec2::new(tangent, 0.0);
                let phase = (ui.input(|i| i.time) as f32 * 1.45 + li as f32 * 0.17).fract();
                let u = 1.0 - phase;
                let dot = Pos2::new(
                    u * u * u * p0.x
                        + 3.0 * u * u * phase * c1.x
                        + 3.0 * u * phase * phase * c2.x
                        + phase * phase * phase * p1.x,
                    u * u * u * p0.y
                        + 3.0 * u * u * phase * c1.y
                        + 3.0 * u * phase * phase * c2.y
                        + phase * phase * phase * p1.y,
                );
                painter.circle_filled(dot, 4.2 * zoom, Color32::from_rgb(255, 224, 96));
                painter.circle_stroke(
                    dot,
                    6.0 * zoom,
                    Stroke::new(1.2_f32, Color32::from_rgba_unmultiplied(255, 165, 38, 170)),
                );
                ui.ctx().request_repaint();
            }
        }
    }

    let mut reroute_insert_req: Option<(usize, PinType, Pos2)> = None;
    let mut break_wire_idx: Option<usize> = None;
    if let Some((li, pt, closest)) = hovered_wire {
        // Subtle UE5 wire hover dot preview showing exact bridge insertion point!
        painter.circle_filled(closest, 4.2 * zoom, pin_color(pt));
        painter.circle_stroke(closest, 6.2 * zoom, Stroke::new(1.2_f32, Color32::WHITE));
        if canvas_resp.double_clicked() {
            reroute_insert_req = Some((li, pt, closest));
        } else if canvas_resp.clicked() && ui.input(|i| i.modifiers.alt) {
            break_wire_idx = Some(li);
        }
    }

    // Active drag wire preview (follows mouse smoothly!)
    if let Some(ref dp) = state.dragging_pin {
        let start_pos = if dp.is_output {
            out_pin_pos
                .get(&(dp.node_id, dp.pin_name.clone()))
                .map(|x| x.0)
        } else {
            in_pin_pos
                .get(&(dp.node_id, dp.pin_name.clone()))
                .map(|x| x.0)
        };
        if let (Some(p0), Some(mouse)) = (start_pos, pointer_pos) {
            let (a, b) = if dp.is_output {
                (p0, mouse)
            } else {
                (mouse, p0)
            };
            let tangent = ((b.x - a.x).abs() * 0.5).max(46.0 * zoom);
            let bez = CubicBezierShape::from_points_stroke(
                [
                    a,
                    a + Vec2::new(tangent, 0.0),
                    b - Vec2::new(tangent, 0.0),
                    b,
                ],
                false,
                Color32::TRANSPARENT,
                Stroke::new(2.5 * zoom, pin_color(dp.pin_type)),
            );
            painter.add(bez);
        }
    }

    // Helper: Authentic Unreal Engine 5 Pin Renderer
    // - Exec: White right-pointing pentagon/triangle (filled if connected, hollow outline if disconnected)
    // - Delegate: Red rounded square (filled if connected, dark interior + red border if disconnected)
    // - Data/Vars: Small colored circle + tiny right-pointing triangular nub (filled if connected, hollow if disconnected)
    let draw_ue5_pin = |painter: &egui::Painter,
                        pos: Pos2,
                        pt: PinType,
                        is_conn: bool,
                        hovered: bool,
                        zoom: f32| {
        let col = pin_color(pt);
        match pt {
            PinType::Exec => {
                let s = (if hovered { 1.15 } else { 1.0 }) * zoom;
                let pts = vec![
                    pos + Vec2::new(-5.0 * s, -5.2 * s),
                    pos + Vec2::new(0.4 * s, -5.2 * s),
                    pos + Vec2::new(6.0 * s, 0.0),
                    pos + Vec2::new(0.4 * s, 5.2 * s),
                    pos + Vec2::new(-5.0 * s, 5.2 * s),
                ];
                let fill = if is_conn {
                    col
                } else {
                    Color32::from_rgb(20, 22, 26)
                };
                painter.add(egui::Shape::convex_polygon(
                    pts,
                    fill,
                    Stroke::new(1.65 * zoom, col),
                ));
            }
            PinType::Delegate => {
                let side = (if hovered { 11.8 } else { 10.4 }) * zoom;
                let r = Rect::from_center_size(pos, Vec2::splat(side));
                let fill = if is_conn {
                    col
                } else {
                    Color32::from_rgb(16, 12, 14)
                };
                painter.rect_filled(r, Rounding::same(2.4 * zoom), fill);
                painter.rect_stroke(r, Rounding::same(2.4 * zoom), Stroke::new(1.95 * zoom, col));
                if hovered {
                    painter.rect_stroke(
                        r.expand(2.2 * zoom),
                        Rounding::same(3.2 * zoom),
                        Stroke::new(1.2_f32, Color32::WHITE),
                    );
                }
            }
            _ => {
                let rad = (if hovered { 5.0 } else { 4.2 }) * zoom;
                let fill = if is_conn {
                    col
                } else {
                    Color32::from_rgb(18, 20, 25)
                };
                painter.circle_filled(pos, rad, fill);
                painter.circle_stroke(pos, rad, Stroke::new(1.75 * zoom, col));
                // Iconic UE5 tiny right-pointing arrow nub next to data pin circle!
                let nub = vec![
                    pos + Vec2::new(rad + 1.0 * zoom, -2.5 * zoom),
                    pos + Vec2::new(rad + 4.0 * zoom, 0.0),
                    pos + Vec2::new(rad + 1.0 * zoom, 2.5 * zoom),
                ];
                painter.add(egui::Shape::convex_polygon(nub, col, Stroke::NONE));
                if hovered {
                    painter.circle_stroke(
                        pos,
                        rad + 2.6 * zoom,
                        Stroke::new(1.2_f32, Color32::WHITE),
                    );
                }
            }
        }
    };

    // 4. DRAW NODES & INTERACTIVE DRAGGABLE PINS
    let mut new_link: Option<(NodeId, String, NodeId, String)> = None;
    let mut disconnect_req: Option<(NodeId, String)> = None;

    for nid in &node_ids {
        let nid = *nid;
        let (title, pos, kind, executed) = {
            let n = &graph.nodes[&nid];
            (
                n.title.clone(),
                n.position,
                n.kind.clone(),
                graph.last_executed.contains(&nid),
            )
        };

        // 4a. COMPACT UE5 REROUTE NODE ("Ponte sul filo")
        if let BlueprintNodeKind::Reroute { pin_type } = kind {
            let center = to_screen(pos);
            let pill = Rect::from_center_size(center, Vec2::new(28.0 * zoom, 19.0 * zoom));
            let selected =
                state.selection == BpSelection::Node(nid) || state.selected_nodes.contains(&nid);
            let (in_name, out_name) = if pin_type == PinType::Exec {
                ("exec_in", "exec_out")
            } else {
                ("in", "out")
            };
            let is_conn = connected_in.contains(&(nid, in_name.to_string()))
                || connected_out.contains(&(nid, out_name.to_string()));
            let r_resp = ui.interact(
                pill.expand(4.0 * zoom),
                ui.id().with(("bp_reroute", nid)),
                Sense::click_and_drag(),
            );
            let hovered = r_resp.hovered();

            painter.rect_filled(
                pill.translate(Vec2::new(1.5, 2.0)),
                Rounding::same(9.5 * zoom),
                Color32::from_rgba_unmultiplied(0, 0, 0, 95),
            );
            painter.rect_filled(
                pill,
                Rounding::same(9.5 * zoom),
                Color32::from_rgba_unmultiplied(24, 26, 32, 240),
            );
            let border = if selected {
                Color32::from_rgb(238, 170, 26)
            } else if hovered {
                Color32::WHITE
            } else {
                Color32::from_rgb(64, 70, 84)
            };
            painter.rect_stroke(
                pill,
                Rounding::same(9.5 * zoom),
                Stroke::new(if selected { 2.0_f32 } else { 1.1_f32 }, border),
            );
            draw_ue5_pin(&painter, center, pin_type, is_conn, hovered, zoom);

            // Dragging with Shift or from right edge drags out a new wire; normal drag moves the Reroute bridge!
            if r_resp.drag_started() {
                if ui.input(|i| i.modifiers.shift) {
                    state.dragging_pin = Some(DraggedPin {
                        node_id: nid,
                        pin_name: out_name.to_string(),
                        pin_type,
                        is_output: true,
                    });
                } else {
                    state.push_active_undo(graph);
                    state.selection = BpSelection::Node(nid);
                    state.drag_accum = Vec2::ZERO;
                }
            }
            if r_resp.clicked() {
                state.selection = BpSelection::Node(nid);
                state.node_menu = None;
            }
            if r_resp.dragged_by(egui::PointerButton::Primary) && state.dragging_pin.is_none() {
                if let Some(n) = graph.nodes.get_mut(&nid) {
                    let delta = r_resp.drag_delta() / zoom;
                    if state.snap_to_grid {
                        state.drag_accum += delta;
                        let sx = (state.drag_accum.x / 16.0).trunc() * 16.0;
                        let sy = (state.drag_accum.y / 16.0).trunc() * 16.0;
                        if sx != 0.0 || sy != 0.0 {
                            state.drag_accum.x -= sx;
                            state.drag_accum.y -= sy;
                            n.position[0] = ((n.position[0] + sx) / 16.0).round() * 16.0;
                            n.position[1] = ((n.position[1] + sy) / 16.0).round() * 16.0;
                        }
                    } else {
                        n.position[0] += delta.x;
                        n.position[1] += delta.y;
                    }
                }
            }
            if r_resp.drag_stopped() && state.snap_to_grid && state.dragging_pin.is_none() {
                state.drag_accum = Vec2::ZERO;
                if let Some(n) = graph.nodes.get_mut(&nid) {
                    n.position[0] = (n.position[0] / 16.0).round() * 16.0;
                    n.position[1] = (n.position[1] / 16.0).round() * 16.0;
                }
            }
            if r_resp.secondary_clicked() {
                disconnect_req = Some((nid, out_name.to_string()));
            }
            r_resp.on_hover_text("Ponte UE5 (Reroute) — Trascina per spostare | Shift+Trascina per ramificare | Canc per rimuovere mantenendo il filo");
            continue;
        }

        let (in_pins, out_pins) = kind.pins();
        let hdr_h = node_header_height(&kind);
        let body_out_count = out_pins
            .iter()
            .filter(|p| !(p.pin_type == PinType::Delegate && p.name == "delegate_out"))
            .count();
        let rows = in_pins.len().max(body_out_count).max(1);
        let inline_badge = node_inline_summary(&kind);
        let extra_h = if inline_badge.is_some() { 20.0 } else { 0.0 };
        let node_w = 192.0 * zoom;
        let node_h = (hdr_h + 4.0 + rows as f32 * 22.0 + extra_h + 6.0) * zoom;
        let nrect = Rect::from_min_size(to_screen(pos), Vec2::new(node_w, node_h));

        let selected =
            state.selection == BpSelection::Node(nid) || state.selected_nodes.contains(&nid);
        let border_col = if executed {
            Color32::from_rgb(255, 165, 38)
        } else if selected {
            Color32::from_rgb(238, 170, 26)
        } else {
            theme::UE5_BORDER
        };

        // Subtle UE5 drop shadow & dark glass body
        painter.rect_filled(
            nrect.translate(Vec2::new(2.0, 3.0)),
            7.0 * zoom,
            Color32::from_rgba_unmultiplied(0, 0, 0, 110),
        );
        painter.rect_filled(
            nrect,
            7.0 * zoom,
            Color32::from_rgba_unmultiplied(24, 26, 32, 246),
        );
        let hdr = Rect::from_min_size(nrect.min, Vec2::new(node_w, hdr_h * zoom));
        let hdr_col = node_header_color(&kind);
        painter.rect_filled(
            hdr,
            Rounding {
                nw: 7.0 * zoom,
                ne: 7.0 * zoom,
                sw: 0.0,
                se: 0.0,
            },
            hdr_col,
        );
        // Subtle UE5 glossy top highlight inside header bar
        let gloss = Rect::from_min_size(
            hdr.min + Vec2::new(1.0, 1.0),
            Vec2::new((node_w - 2.0).max(1.0), (hdr_h * 0.42) * zoom),
        );
        painter.rect_filled(
            gloss,
            Rounding {
                nw: 6.0 * zoom,
                ne: 6.0 * zoom,
                sw: 0.0,
                se: 0.0,
            },
            Color32::from_rgba_unmultiplied(255, 255, 255, 24),
        );
        painter.rect_stroke(
            nrect,
            7.0 * zoom,
            Stroke::new(
                if selected || executed {
                    2.2_f32
                } else {
                    1.1_f32
                },
                border_col,
            ),
        );

        // Live Debugger Breakpoint Dot (F9) & Paused Ring + Profiler Heatmap Glow (§44, §45)
        if selected && ui.input(|i| i.key_pressed(egui::Key::F9)) {
            graph.debugger.toggle_breakpoint(nid);
        }
        let is_breakpointed = graph.debugger.breakpoints.contains(&nid);
        let is_paused_here = graph.debugger.paused_at == Some(nid);
        if is_breakpointed || is_paused_here {
            let bp_center = Pos2::new(nrect.left() + 2.0 * zoom, nrect.top() + 2.0 * zoom);
            painter.circle_filled(bp_center, 7.0 * zoom, Color32::from_rgb(220, 42, 42));
            painter.circle_stroke(
                bp_center,
                7.0 * zoom,
                Stroke::new(
                    1.5_f32,
                    if is_paused_here {
                        Color32::from_rgb(255, 230, 75)
                    } else {
                        Color32::WHITE
                    },
                ),
            );
            if is_paused_here {
                painter.rect_stroke(
                    nrect.expand(3.0 * zoom),
                    8.0 * zoom,
                    Stroke::new(2.5_f32, Color32::from_rgb(255, 224, 64)),
                );
            }
        }
        if graph.profiler.enabled {
            if let Some(sample) = graph.profiler.per_node.get(&nid) {
                if sample.calls > 0 {
                    let heat = graph.profiler.heatmap_intensity(nid);
                    let heat_col = Color32::from_rgb(
                        (80.0 + heat * 175.0) as u8,
                        (210.0 - heat * 145.0).max(55.0) as u8,
                        (110.0 - heat * 80.0).max(30.0) as u8,
                    );
                    painter.rect_stroke(
                        nrect.expand(1.5 * zoom),
                        8.0 * zoom,
                        Stroke::new(2.0_f32, heat_col),
                    );
                    let badge_txt = format!("{}x · {:.1}µs", sample.calls, sample.avg_us());
                    let badge_rect = Rect::from_min_size(
                        Pos2::new(nrect.right() - 78.0 * zoom, nrect.top() - 16.0 * zoom),
                        Vec2::new(78.0 * zoom, 14.0 * zoom),
                    );
                    painter.rect_filled(
                        badge_rect,
                        Rounding::same(3.0 * zoom),
                        Color32::from_rgba_unmultiplied(18, 20, 26, 225),
                    );
                    painter.rect_stroke(
                        badge_rect,
                        Rounding::same(3.0 * zoom),
                        Stroke::new(1.0_f32, heat_col),
                    );
                    painter.text(
                        badge_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        badge_txt,
                        egui::FontId::proportional((9.0 * zoom).clamp(7.5, 12.0)),
                        heat_col,
                    );
                }
            }
        }

        // Header title + optional UE5 italic subtitle (e.g. "Custom Event" / "Interface Event" / "from Persistent Level")
        let subtitle: Option<&str> = match &kind {
            BlueprintNodeKind::EventCustom { .. } => Some("Custom Event"),
            BlueprintNodeKind::EventOnInterfaceMessage { .. } => Some("Interface Event"),
            BlueprintNodeKind::LevelActorRef { .. } => Some("from Persistent Level"),
            _ => None,
        };
        if let Some(sub) = subtitle {
            painter.text(
                Pos2::new(hdr.left() + 10.0 * zoom, hdr.top() + 11.5 * zoom),
                egui::Align2::LEFT_CENTER,
                &title,
                egui::FontId::proportional((11.5 * zoom).clamp(8.5, 16.0)),
                Color32::WHITE,
            );
            painter.text(
                Pos2::new(hdr.left() + 10.0 * zoom, hdr.top() + 24.5 * zoom),
                egui::Align2::LEFT_CENTER,
                sub,
                egui::FontId::proportional((9.5 * zoom).clamp(7.5, 13.0)),
                Color32::from_rgba_unmultiplied(228, 198, 178, 210),
            );
        } else {
            painter.text(
                hdr.left_center() + Vec2::new(9.0 * zoom, 0.0),
                egui::Align2::LEFT_CENTER,
                &title,
                egui::FontId::proportional((11.5 * zoom).clamp(8.5, 16.0)),
                Color32::WHITE,
            );
        }

        // UE5-style inline value pill at bottom of node (shows selected Level, Key, Actor, Delay, Var, Color swatch, etc.!)
        if let BlueprintNodeKind::SetTargetProperty {
            property_name,
            default_value,
            ..
        } = &kind
        {
            if property_name.to_lowercase().contains("color") {
                if let Some(arr) = default_value.as_array() {
                    let r = (arr
                        .first()
                        .and_then(|v| v.as_f64())
                        .unwrap_or(1.0)
                        .clamp(0.0, 1.0)
                        * 255.0) as u8;
                    let g = (arr
                        .get(1)
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.85)
                        .clamp(0.0, 1.0)
                        * 255.0) as u8;
                    let b = (arr
                        .get(2)
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.55)
                        .clamp(0.0, 1.0)
                        * 255.0) as u8;
                    let swatch = Rect::from_min_max(
                        Pos2::new(nrect.right() - 44.0 * zoom, nrect.bottom() - 19.0 * zoom),
                        Pos2::new(nrect.right() - 8.0 * zoom, nrect.bottom() - 6.0 * zoom),
                    );
                    painter.rect_filled(
                        swatch,
                        Rounding::same(3.0 * zoom),
                        Color32::from_rgb(r, g, b),
                    );
                    painter.rect_stroke(
                        swatch,
                        Rounding::same(3.0 * zoom),
                        Stroke::new(1.0_f32, Color32::WHITE),
                    );
                }
            }
        }
        if let Some(ref badge) = inline_badge {
            let pill_rect = Rect::from_min_max(
                Pos2::new(nrect.left() + 7.0 * zoom, nrect.bottom() - 21.0 * zoom),
                Pos2::new(nrect.right() - 7.0 * zoom, nrect.bottom() - 5.0 * zoom),
            );
            painter.rect_filled(
                pill_rect,
                3.0 * zoom,
                Color32::from_rgba_unmultiplied(14, 17, 24, 220),
            );
            painter.rect_stroke(
                pill_rect,
                3.0 * zoom,
                Stroke::new(1.0_f32, Color32::from_rgb(56, 66, 86)),
            );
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
            let ppos = Pos2::new(
                nrect.left() + 12.0 * zoom,
                nrect.top() + (hdr_h + 14.0 + i as f32 * 22.0) * zoom,
            );
            let prect = Rect::from_center_size(ppos, Vec2::splat(18.0 * zoom));
            let resp = ui.interact(
                prect,
                ui.id().with(("bp_in", nid, p.name.as_ref())),
                Sense::click_and_drag(),
            );
            let hovered = resp.hovered();
            let is_conn = connected_in.contains(&(nid, p.name.to_string()));
            draw_ue5_pin(&painter, ppos, p.pin_type, is_conn, hovered, zoom);
            if !p.label.is_empty() {
                painter.text(
                    ppos + Vec2::new(11.0 * zoom, 0.0),
                    egui::Align2::LEFT_CENTER,
                    p.label.as_ref(),
                    egui::FontId::proportional((10.0 * zoom).clamp(8.0, 14.0)),
                    Color32::from_rgb(218, 222, 230),
                );
            }

            if resp.drag_started() {
                pin_captured = true;
                state.node_menu = None;
                state.dragging_pin = Some(DraggedPin {
                    node_id: nid,
                    pin_name: p.name.to_string(),
                    pin_type: p.pin_type,
                    is_output: false,
                });
            } else if resp.secondary_clicked() || (resp.clicked() && ui.input(|i| i.modifiers.alt))
            {
                pin_captured = true;
                disconnect_req = Some((nid, p.name.to_string()));
            }
        }

        // Output Pins (including top-right Red Square Delegate pin in Event header!)
        let mut out_row = 0usize;
        for p in &out_pins {
            let is_header_delegate = p.pin_type == PinType::Delegate && p.name == "delegate_out";
            let ppos = if is_header_delegate {
                Pos2::new(nrect.right() - 13.0 * zoom, hdr.center().y)
            } else {
                let pos_r = Pos2::new(
                    nrect.right() - 12.0 * zoom,
                    nrect.top() + (hdr_h + 14.0 + out_row as f32 * 22.0) * zoom,
                );
                out_row += 1;
                pos_r
            };
            let prect = Rect::from_center_size(ppos, Vec2::splat(18.0 * zoom));
            let resp = ui.interact(
                prect,
                ui.id().with(("bp_out", nid, p.name.as_ref())),
                Sense::click_and_drag(),
            );
            let hovered = resp.hovered();
            let is_conn = connected_out.contains(&(nid, p.name.to_string()));
            draw_ue5_pin(&painter, ppos, p.pin_type, is_conn, hovered, zoom);
            if !p.label.is_empty() && !is_header_delegate {
                painter.text(
                    ppos - Vec2::new(11.0 * zoom, 0.0),
                    egui::Align2::RIGHT_CENTER,
                    p.label.as_ref(),
                    egui::FontId::proportional((10.0 * zoom).clamp(8.0, 14.0)),
                    Color32::from_rgb(218, 222, 230),
                );
            }

            if resp.drag_started() {
                pin_captured = true;
                state.node_menu = None;
                state.dragging_pin = Some(DraggedPin {
                    node_id: nid,
                    pin_name: p.name.to_string(),
                    pin_type: p.pin_type,
                    is_output: true,
                });
            } else if resp.secondary_clicked() || (resp.clicked() && ui.input(|i| i.modifiers.alt))
            {
                pin_captured = true;
                disconnect_req = Some((nid, p.name.to_string()));
            }
        }

        // Full Node Body Drag (inner area excluding pin strips so dragging a node works effortlessly anywhere!)
        let body_drag_rect = Rect::from_min_max(
            Pos2::new(nrect.left() + 18.0 * zoom, nrect.top()),
            Pos2::new(nrect.right() - 18.0 * zoom, nrect.bottom()),
        );
        let body_resp = ui.interact(
            body_drag_rect,
            ui.id().with(("bp_node_body", nid)),
            Sense::click_and_drag(),
        );
        if !pin_captured && state.dragging_pin.is_none() {
            if body_resp.drag_started() {
                state.push_active_undo(graph);
                state.drag_accum = Vec2::ZERO;
                if !state.selected_nodes.contains(&nid) {
                    state.selected_nodes.clear();
                    state.selected_nodes.insert(nid);
                }
            }
            if body_resp.clicked() {
                if ui.input(|i| i.modifiers.shift) {
                    if !state.selected_nodes.remove(&nid) {
                        state.selected_nodes.insert(nid);
                    }
                } else {
                    state.selected_nodes.clear();
                    state.selected_nodes.insert(nid);
                }
                state.selection = BpSelection::Node(nid);
                state.node_menu = None;
            } else if body_resp.drag_started() {
                state.selection = BpSelection::Node(nid);
                state.node_menu = None;
            }
            if body_resp.dragged_by(egui::PointerButton::Primary) {
                let delta = body_resp.drag_delta() / zoom;
                let move_ids: Vec<NodeId> =
                    if state.selected_nodes.contains(&nid) && !state.selected_nodes.is_empty() {
                        state.selected_nodes.iter().copied().collect()
                    } else {
                        vec![nid]
                    };
                if state.snap_to_grid {
                    state.drag_accum += delta;
                    let sx = (state.drag_accum.x / 16.0).trunc() * 16.0;
                    let sy = (state.drag_accum.y / 16.0).trunc() * 16.0;
                    if sx != 0.0 || sy != 0.0 {
                        state.drag_accum.x -= sx;
                        state.drag_accum.y -= sy;
                        for mid in move_ids {
                            if let Some(n) = graph.nodes.get_mut(&mid) {
                                n.position[0] = ((n.position[0] + sx) / 16.0).round() * 16.0;
                                n.position[1] = ((n.position[1] + sy) / 16.0).round() * 16.0;
                            }
                        }
                    }
                } else {
                    for mid in move_ids {
                        if let Some(n) = graph.nodes.get_mut(&mid) {
                            n.position[0] += delta.x;
                            n.position[1] += delta.y;
                        }
                    }
                }
            }
            if body_resp.drag_stopped() && state.snap_to_grid {
                state.drag_accum = Vec2::ZERO;
                let snap_ids: Vec<NodeId> =
                    if state.selected_nodes.contains(&nid) && !state.selected_nodes.is_empty() {
                        state.selected_nodes.iter().copied().collect()
                    } else {
                        vec![nid]
                    };
                for mid in snap_ids {
                    if let Some(n) = graph.nodes.get_mut(&mid) {
                        n.position[0] = (n.position[0] / 16.0).round() * 16.0;
                        n.position[1] = (n.position[1] / 16.0).round() * 16.0;
                    }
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
                        ui.label(
                            egui::RichText::new(&tip_title)
                                .strong()
                                .size(12.5)
                                .color(Color32::WHITE),
                        );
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
                            *tid != dp.node_id
                                && pins_compatible(dp.pin_type, *pt)
                                && ppos.distance(drop_pos) <= hit_radius
                        })
                        .min_by(|a, b| {
                            a.1 .0
                                .distance(drop_pos)
                                .partial_cmp(&b.1 .0.distance(drop_pos))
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
                            *fid != dp.node_id
                                && pins_compatible(*pt, dp.pin_type)
                                && ppos.distance(drop_pos) <= hit_radius
                        })
                        .min_by(|a, b| {
                            a.1 .0
                                .distance(drop_pos)
                                .partial_cmp(&b.1 .0.distance(drop_pos))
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
        state.push_active_undo(graph);
        graph.connect(fnid, &fpin, tnid, &tpin);
        graph.compile_report.status = CompileStatus::Dirty;
    }
    if let Some((nid, pin)) = disconnect_req {
        state.push_active_undo(graph);
        graph.disconnect_pin(nid, &pin);
        graph.compile_report.status = CompileStatus::Dirty;
    }
    if let Some((li, pt, screen_pos)) = reroute_insert_req {
        state.push_active_undo(graph);
        let mut gp = to_graph(screen_pos);
        if state.snap_to_grid {
            gp[0] = (gp[0] / 16.0).round() * 16.0;
            gp[1] = (gp[1] / 16.0).round() * 16.0;
        }
        if let Some(rid) = graph.insert_reroute_on_link(li, gp, pt) {
            state.selection = BpSelection::Node(rid);
        }
    } else if let Some(li) = break_wire_idx {
        if li < graph.links.len() {
            state.push_active_undo(graph);
            graph.links.remove(li);
            graph.compile_report.status = CompileStatus::Dirty;
        }
    }

    // 5a. DRAW & FINALIZE UE5 MARQUEE SELECTION RECTANGLE
    if let Some(m_start) = state.marquee_start {
        if let Some(m_cur) = pointer_pos {
            let mrect = Rect::from_two_pos(m_start, m_cur);
            painter.rect_filled(
                mrect,
                Rounding::same(2.0),
                Color32::from_rgba_unmultiplied(46, 134, 240, 42),
            );
            painter.rect_stroke(
                mrect,
                Rounding::same(2.0),
                Stroke::new(1.4_f32, Color32::from_rgb(76, 168, 255)),
            );

            state.selected_nodes.clear();
            for &nid in &node_ids {
                if let Some(node) = graph.nodes.get(&nid) {
                    let nrect = if matches!(node.kind, BlueprintNodeKind::Reroute { .. }) {
                        Rect::from_center_size(
                            to_screen(node.position),
                            Vec2::new(28.0 * zoom, 19.0 * zoom),
                        )
                    } else {
                        let (in_p, out_p) = node.kind.pins();
                        let hdr_h = node_header_height(&node.kind);
                        let rows = in_p.len().max(out_p.len()).max(1);
                        let extra_h = if node_inline_summary(&node.kind).is_some() {
                            20.0
                        } else {
                            0.0
                        };
                        Rect::from_min_size(
                            to_screen(node.position),
                            Vec2::new(
                                192.0 * zoom,
                                (hdr_h + 4.0 + rows as f32 * 22.0 + extra_h + 6.0) * zoom,
                            ),
                        )
                    };
                    if mrect.intersects(nrect) {
                        state.selected_nodes.insert(nid);
                    }
                }
            }
        }
        if ui.input(|i| !i.pointer.primary_down()) {
            state.marquee_start = None;
            if let Some(&first_id) = state.selected_nodes.iter().next() {
                state.selection = BpSelection::Node(first_id);
            }
        }
    }

    // 5a-bis. Iconic UE5 `LEVEL BLUEPRINT` translucent canvas watermark (bottom-right)
    if graph.parent_class == "LevelScriptActor" {
        painter.text(
            Pos2::new(canvas_rect.right() - 24.0, canvas_rect.bottom() - 20.0),
            egui::Align2::RIGHT_BOTTOM,
            "LEVEL BLUEPRINT",
            egui::FontId::proportional(32.0),
            Color32::from_rgba_unmultiplied(210, 216, 228, 34),
        );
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

    // 5c. UE5 DRAG-AND-DROP VARIABLE FROM `My Blueprint -> Variables` ONTO GRAPH (Get / Set Popup!)
    if let Some((vname, vtype, vcontainer, is_comp)) = state.dragging_variable.clone() {
        if let Some(mpos) = ui.input(|i| i.pointer.interact_pos().or_else(|| i.pointer.hover_pos()))
        {
            let over_canvas = canvas_rect.contains(mpos);
            egui::Area::new(egui::Id::new("ue5_bp_var_drag_ghost"))
                .fixed_pos(mpos + Vec2::new(14.0, -10.0))
                .order(egui::Order::Tooltip)
                .interactable(false)
                .show(ui.ctx(), |ui| {
                    egui::Frame::none()
                        .fill(Color32::from_rgba_unmultiplied(22, 26, 34, 235))
                        .stroke(Stroke::new(
                            1.3_f32,
                            if over_canvas {
                                pin_color(vtype)
                            } else {
                                Color32::from_rgb(90, 96, 108)
                            },
                        ))
                        .rounding(Rounding::same(5.0))
                        .inner_margin(egui::Margin::symmetric(8.0, 4.0))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                super::type_picker::paint_ue5_container_icon(
                                    ui,
                                    vcontainer,
                                    pin_color(vtype),
                                );
                                ui.label(
                                    egui::RichText::new(&vname)
                                        .strong()
                                        .size(11.2)
                                        .color(Color32::WHITE),
                                );
                                if over_canvas {
                                    ui.label(
                                        egui::RichText::new(if is_comp {
                                            "→ Get"
                                        } else {
                                            "→ Get / Set"
                                        })
                                        .size(10.0)
                                        .color(Color32::from_rgb(138, 210, 255)),
                                    );
                                }
                            });
                        });
                });

            if ui.input(|i| i.pointer.primary_released() || !i.pointer.primary_down()) {
                if over_canvas {
                    let gpos = to_graph(mpos);
                    let ctrl = ui.input(|i| i.modifiers.ctrl);
                    let alt = ui.input(|i| i.modifiers.alt);
                    if is_comp || ctrl {
                        state.push_active_undo(graph);
                        let kind = if is_comp {
                            BlueprintNodeKind::GetComponentRef {
                                component_name: vname.clone(),
                            }
                        } else {
                            BlueprintNodeKind::GetVariable {
                                name: vname.clone(),
                            }
                        };
                        let nid = graph.add_node(format!("Get {}", vname), gpos, kind);
                        state.selection = BpSelection::Node(nid);
                    } else if alt {
                        state.push_active_undo(graph);
                        let nid = graph.add_node(
                            format!("Set {}", vname),
                            gpos,
                            BlueprintNodeKind::SetVariable {
                                name: vname.clone(),
                            },
                        );
                        state.selection = BpSelection::Node(nid);
                    } else {
                        state.var_drop_menu = Some((vname, mpos, gpos, is_comp));
                        state.node_menu = None;
                    }
                }
                state.dragging_variable = None;
            }
        } else if ui.input(|i| !i.pointer.primary_down()) {
            state.dragging_variable = None;
        }
    }

    if let Some((vname, screen_pos, gpos, is_comp)) = state.var_drop_menu.clone() {
        let mut close_drop = false;
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            close_drop = true;
        }
        let area_resp = egui::Area::new(egui::Id::new("ue5_bp_var_drop_get_set_menu"))
            .fixed_pos(screen_pos)
            .order(egui::Order::Foreground)
            .show(ui.ctx(), |ui| {
                egui::Frame::none()
                    .fill(Color32::from_rgb(24, 27, 34))
                    .stroke(Stroke::new(1.2_f32, theme::UE5_ACCENT))
                    .rounding(Rounding::same(5.0))
                    .inner_margin(egui::Margin::same(5.0))
                    .show(ui, |ui| {
                        ui.set_min_width(160.0);
                        ui.label(
                            egui::RichText::new(&vname)
                                .size(10.0)
                                .strong()
                                .color(Color32::from_rgb(156, 174, 198)),
                        );
                        ui.separator();
                        if ui
                            .add_sized(
                                [156.0, 22.0],
                                egui::Button::new(
                                    egui::RichText::new(format!("Get {}", vname))
                                        .color(Color32::WHITE),
                                )
                                .fill(Color32::from_rgb(34, 42, 54)),
                            )
                            .clicked()
                        {
                            state.push_active_undo(graph);
                            let kind = if is_comp {
                                BlueprintNodeKind::GetComponentRef {
                                    component_name: vname.clone(),
                                }
                            } else {
                                BlueprintNodeKind::GetVariable {
                                    name: vname.clone(),
                                }
                            };
                            let nid = graph.add_node(format!("Get {}", vname), gpos, kind);
                            state.selection = BpSelection::Node(nid);
                            close_drop = true;
                        }
                        if !is_comp {
                            ui.add_space(3.0);
                            if ui
                                .add_sized(
                                    [156.0, 22.0],
                                    egui::Button::new(
                                        egui::RichText::new(format!("Set {}", vname))
                                            .color(Color32::WHITE),
                                    )
                                    .fill(Color32::from_rgb(34, 42, 54)),
                                )
                                .clicked()
                            {
                                state.push_active_undo(graph);
                                let nid = graph.add_node(
                                    format!("Set {}", vname),
                                    gpos,
                                    BlueprintNodeKind::SetVariable {
                                        name: vname.clone(),
                                    },
                                );
                                state.selection = BpSelection::Node(nid);
                                close_drop = true;
                            }
                        }
                    });
            });
        if ui.input(|i| i.pointer.any_pressed())
            && !area_resp
                .response
                .rect
                .contains(ui.input(|i| i.pointer.interact_pos().unwrap_or(Pos2::ZERO)))
        {
            close_drop = true;
        }
        if close_drop {
            state.var_drop_menu = None;
        }
    }

    // 6. FLOATING UE5 NODE ACTION MENU (with smooth fade-in animation & auto-connect!)
    let menu_open = state.node_menu.is_some();
    let (menu_t, menu_frame) =
        crate::ue5_panels::animate_window_open(ui.ctx(), "bp_node_action_menu", menu_open);
    if let Some(mut menu) = state.node_menu.clone() {
        let scr = ui.ctx().screen_rect();
        let menu_w = 270.0;
        let menu_h = 330.0;
        let clamped_x = menu.screen_pos.x.clamp(
            scr.left() + 8.0,
            (scr.right() - menu_w - 8.0).max(scr.left() + 8.0),
        );
        let clamped_y = menu.screen_pos.y.clamp(
            scr.top() + 8.0,
            (scr.bottom() - menu_h - 8.0).max(scr.top() + 8.0),
        );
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
                        let dir_lbl = if fp.is_output { "Output → Input compatibile" } else { "Input ← Output compatibile" };
                        ui.colored_label(
                            pin_color(fp.pin_type),
                            egui::RichText::new(format!(
                                "🔗 {} ({})",
                                fp.pin_type.ue5_name(), dir_lbl
                            ))
                            .small()
                            .strong(),
                        );
                    }

                    let search_resp = ui.add_sized(
                        [menu_w - 8.0, 22.0],
                        egui::TextEdit::singleline(&mut state.context_search)
                            .hint_text("Cerca nodi compatibili (Branch, Vector, Rotator...)"),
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
                        state.push_active_undo(graph);
                        let mut gp = menu.graph_pos;
                        if state.snap_to_grid {
                            gp[0] = (gp[0] / 16.0).round() * 16.0;
                            gp[1] = (gp[1] / 16.0).round() * 16.0;
                        }
                        let nid = graph.add_node(title, gp, kind);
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

                    let matches_exact_pin_type = |kind: &BlueprintNodeKind| -> bool {
                        let Some(ref fp) = menu.from_pin else {
                            return false;
                        };
                        if fp.pin_type == PinType::Exec || fp.pin_type == PinType::Any {
                            return false;
                        }
                        let (ins, outs) = kind.pins();
                        if fp.is_output {
                            ins.iter().any(|p| p.pin_type == fp.pin_type)
                        } else {
                            outs.iter().any(|p| p.pin_type == fp.pin_type)
                        }
                    };

                    egui::ScrollArea::vertical().max_height(265.0).show(ui, |ui| {
                        // UE5 Level Blueprint Selected Scene Actor Actions (Screenshot 2: Add Event / Call Function / Create Reference!)
                        if menu.from_pin.is_none() {
                            if let Some((ref sel_name, ref sel_class)) = state.selected_scene_actor.clone() {
                                if q.is_empty()
                                    || sel_name.to_lowercase().contains(&q)
                                    || "reference".contains(&q)
                                    || "event".contains(&q)
                                    || "function".contains(&q)
                                {
                                    let cls_l = sel_class.to_lowercase();
                                    egui::CollapsingHeader::new(format!("▶ Add Event for {}", sel_name))
                                        .default_open(false)
                                        .show(ui, |ui| {
                                            if ui.selectable_label(false, format!("On Actor Begin Overlap ({})", sel_name)).clicked() {
                                                spawn_and_wire(
                                                    graph,
                                                    state,
                                                    &format!("On Overlap ({})", sel_name),
                                                    BlueprintNodeKind::EventOnOverlap { tag_filter: sel_name.clone() },
                                                    &menu,
                                                );
                                                close_menu = true;
                                            }
                                            if ui.selectable_label(false, format!("Custom Event ({}_Event)", sel_name)).clicked() {
                                                spawn_and_wire(
                                                    graph,
                                                    state,
                                                    &format!("{}_Event", sel_name),
                                                    BlueprintNodeKind::EventCustom { event_name: format!("{}_Event", sel_name) },
                                                    &menu,
                                                );
                                                close_menu = true;
                                            }
                                        });
                                    egui::CollapsingHeader::new(format!("▶ Call Function on {}", sel_name))
                                        .default_open(false)
                                        .show(ui, |ui| {
                                            if cls_l.contains("cutscene") {
                                                if ui.selectable_label(false, format!("Play Cutscene ({})", sel_name)).clicked() {
                                                    spawn_and_wire(
                                                        graph,
                                                        state,
                                                        &format!("Play Cutscene ({})", sel_name),
                                                        BlueprintNodeKind::PlayCutscene { cutscene_actor: sel_name.clone() },
                                                        &menu,
                                                    );
                                                    close_menu = true;
                                                }
                                            }
                                            if cls_l.contains("light") {
                                                if ui.selectable_label(false, format!("Set Light Color ({})", sel_name)).clicked() {
                                                    spawn_and_wire(
                                                        graph,
                                                        state,
                                                        &format!("Set Light Color ({})", sel_name),
                                                        BlueprintNodeKind::SetTargetProperty {
                                                            target_name: sel_name.clone(),
                                                            property_name: "LightColor".into(),
                                                            value_type: PinType::Vec3,
                                                            default_value: serde_json::json!([1.0, 0.85, 0.55]),
                                                        },
                                                        &menu,
                                                    );
                                                    close_menu = true;
                                                }
                                                if ui.selectable_label(false, format!("Set Intensity ({})", sel_name)).clicked() {
                                                    spawn_and_wire(
                                                        graph,
                                                        state,
                                                        &format!("Set Intensity ({})", sel_name),
                                                        BlueprintNodeKind::SetTargetProperty {
                                                            target_name: sel_name.clone(),
                                                            property_name: "Intensity".into(),
                                                            value_type: PinType::Float,
                                                            default_value: serde_json::json!(3.0),
                                                        },
                                                        &menu,
                                                    );
                                                    close_menu = true;
                                                }
                                            }
                                            if ui.selectable_label(false, format!("Get Actor Transform ({})", sel_name)).clicked() {
                                                spawn_and_wire(
                                                    graph,
                                                    state,
                                                    &format!("Get Actor Transform ({})", sel_name),
                                                    BlueprintNodeKind::GetActorTransform { entity_name: sel_name.clone() },
                                                    &menu,
                                                );
                                                close_menu = true;
                                            }
                                            if ui.selectable_label(false, format!("Set Actor Visibility ({})", sel_name)).clicked() {
                                                spawn_and_wire(
                                                    graph,
                                                    state,
                                                    &format!("Set Visibility ({})", sel_name),
                                                    BlueprintNodeKind::SetEntityActive { entity_name: sel_name.clone(), active: true },
                                                    &menu,
                                                );
                                                close_menu = true;
                                            }
                                            if ui.selectable_label(false, format!("Destroy Actor ({})", sel_name)).clicked() {
                                                spawn_and_wire(
                                                    graph,
                                                    state,
                                                    &format!("Destroy ({})", sel_name),
                                                    BlueprintNodeKind::DestroyEntity { entity_name: sel_name.clone() },
                                                    &menu,
                                                );
                                                close_menu = true;
                                            }
                                        });
                                    if ui
                                        .selectable_label(
                                            false,
                                            egui::RichText::new(format!("🔵 Create a Reference to {}", sel_name))
                                                .strong()
                                                .color(Color32::from_rgb(92, 198, 255)),
                                        )
                                        .clicked()
                                    {
                                        spawn_and_wire(
                                            graph,
                                            state,
                                            sel_name,
                                            BlueprintNodeKind::LevelActorRef {
                                                actor_name: sel_name.clone(),
                                                actor_class: sel_class.clone(),
                                            },
                                            &menu,
                                        );
                                        close_menu = true;
                                    }
                                    ui.separator();
                                }
                            }
                        }

                        // Quick "Add Reroute Node" when dragging ANY pin (UE5 workflow!)
                        if let Some(ref fp) = menu.from_pin {
                            if q.is_empty() || "reroute".contains(&q) || "ponte".contains(&q) {
                                if ui.selectable_label(false, format!("● Add Reroute Node ({})", fp.pin_type.ue5_name())).clicked() {
                                    spawn_and_wire(graph, state, "Reroute", BlueprintNodeKind::Reroute { pin_type: fp.pin_type }, &menu);
                                    close_menu = true;
                                }
                                ui.separator();
                            }
                        } else if q.is_empty() || "comment".contains(&q) {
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
                                state.push_active_undo(graph);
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

                        // UE5 Signature: Component & Object Reference Reflection Menu!
                        // When dragging out a `Get <Component / Reference>` or `CreateWidget` pin,
                        // expose ALL Details properties (Get/Set) & member functions of that exact type!
                        if menu.context_sensitive {
                            if let Some(ref fp) = menu.from_pin {
                                if fp.is_output {
                                    let src_kind = graph.nodes.get(&fp.node_id).map(|n| n.kind.clone());
                                    let mut reflected_header: Option<String> = None;
                                    let mut reflected_actions: Vec<(String, BlueprintNodeKind)> = Vec::new();

                                    let push_prop_pair = |target: &str, prop: &str, label: &str, ty: PinType, out: &mut Vec<(String, BlueprintNodeKind)>| {
                                        let def_v = if prop.to_lowercase().contains("color") {
                                            serde_json::json!([1.0, 0.85, 0.55])
                                        } else {
                                            engine_scripting::BlueprintVariable::default_value_for(ty)
                                        };
                                        out.push((
                                            format!("Set {}", label),
                                            BlueprintNodeKind::SetTargetProperty {
                                                target_name: target.to_string(),
                                                property_name: prop.to_string(),
                                                value_type: ty,
                                                default_value: def_v,
                                            },
                                        ));
                                        out.push((
                                            format!("Get {}", label),
                                            BlueprintNodeKind::GetTargetProperty {
                                                target_name: target.to_string(),
                                                property_name: prop.to_string(),
                                                value_type: ty,
                                            },
                                        ));
                                    };

                                    match src_kind {
                                        Some(BlueprintNodeKind::LevelActorRef { actor_name, actor_class }) => {
                                            let sub_l = actor_class.to_lowercase();
                                            reflected_header = Some(format!("{} ({})", actor_name, actor_class));
                                            if sub_l.contains("cutscene") {
                                                reflected_actions.push(("Play Cutscene".into(), BlueprintNodeKind::PlayCutscene { cutscene_actor: actor_name.clone() }));
                                                push_prop_pair(&actor_name, "AutoPlay", "AutoPlay", PinType::Bool, &mut reflected_actions);
                                                push_prop_pair(&actor_name, "Duration", "Duration (s)", PinType::Float, &mut reflected_actions);
                                                push_prop_pair(&actor_name, "DialogueLine", "Dialogue Line", PinType::String, &mut reflected_actions);
                                            } else if sub_l.contains("light") {
                                                push_prop_pair(&actor_name, "Intensity", "Intensity (Intensità Luce)", PinType::Float, &mut reflected_actions);
                                                push_prop_pair(&actor_name, "LightColor", "Light Color (Colore RGB)", PinType::Vec3, &mut reflected_actions);
                                                push_prop_pair(&actor_name, "AttenuationRadius", "Attenuation Radius", PinType::Float, &mut reflected_actions);
                                                push_prop_pair(&actor_name, "OuterConeAngle", "Outer Cone Angle", PinType::Float, &mut reflected_actions);
                                            } else if sub_l.contains("camera") {
                                                push_prop_pair(&actor_name, "FOV", "Field of View (FOV°)", PinType::Float, &mut reflected_actions);
                                                push_prop_pair(&actor_name, "TrackingSpeed", "Tracking Speed", PinType::Float, &mut reflected_actions);
                                            }
                                            push_prop_pair(&actor_name, "Visible", "Actor Visibility", PinType::Bool, &mut reflected_actions);
                                            push_prop_pair(&actor_name, "Location", "Actor Location", PinType::Vec3, &mut reflected_actions);
                                            push_prop_pair(&actor_name, "Rotation", "Actor Rotation", PinType::Rotator, &mut reflected_actions);
                                            push_prop_pair(&actor_name, "Scale", "Actor Scale 3D", PinType::Vec3, &mut reflected_actions);
                                            push_prop_pair(&actor_name, "Material", "Actor Material", PinType::String, &mut reflected_actions);
                                            reflected_actions.push(("Get Actor Transform".into(), BlueprintNodeKind::GetActorTransform { entity_name: actor_name.clone() }));
                                            reflected_actions.push(("Set Actor Transform".into(), BlueprintNodeKind::SetActorTransform { entity_name: actor_name.clone() }));
                                            reflected_actions.push(("Add Actor World Offset".into(), BlueprintNodeKind::AddActorWorldOffset { entity_name: actor_name.clone(), delta: [0.0, 0.0, 0.0] }));
                                            reflected_actions.push(("Add Actor World Rotation".into(), BlueprintNodeKind::AddActorWorldRotation { entity_name: actor_name.clone(), delta: [0.0, 0.0, 0.0] }));
                                            reflected_actions.push(("Destroy Actor".into(), BlueprintNodeKind::DestroyEntity { entity_name: actor_name }));
                                        }
                                        Some(BlueprintNodeKind::CreateWidget { widget_class }) => {
                                            reflected_header = Some(format!("Widget ({})", widget_class));
                                            reflected_actions.push(("Add to Viewport".into(), BlueprintNodeKind::AddToViewport { widget_class: widget_class.clone(), z_order: 0 }));
                                            reflected_actions.push(("Remove from Parent".into(), BlueprintNodeKind::RemoveFromParent { widget_class }));
                                            reflected_actions.push(("Set Show Mouse Cursor".into(), BlueprintNodeKind::SetShowMouseCursor { show: true }));
                                        }
                                        Some(BlueprintNodeKind::GetVariable { name }) => {
                                            if let Some(comp) = graph.components.iter().find(|c| c.name == name) {
                                                use engine_scripting::BlueprintComponentKind;
                                                reflected_header = Some(format!("{} ({})", comp.name, comp.kind.display_name()));
                                                let tgt = comp.name.clone();
                                                match comp.kind {
                                                    BlueprintComponentKind::PointLight | BlueprintComponentKind::SpotLight => {
                                                        push_prop_pair(&tgt, "Intensity", "Intensity (Intensità Luce)", PinType::Float, &mut reflected_actions);
                                                        push_prop_pair(&tgt, "LightColor", "Light Color (Colore RGB)", PinType::Vec3, &mut reflected_actions);
                                                        push_prop_pair(&tgt, "AttenuationRadius", "Attenuation Radius (Raggio)", PinType::Float, &mut reflected_actions);
                                                        push_prop_pair(&tgt, "Visible", "Visibility (Accesa/Spenta)", PinType::Bool, &mut reflected_actions);
                                                    }
                                                    BlueprintComponentKind::Camera => {
                                                        push_prop_pair(&tgt, "FOV", "Field of View (FOV°)", PinType::Float, &mut reflected_actions);
                                                        push_prop_pair(&tgt, "Visible", "Active / Visible", PinType::Bool, &mut reflected_actions);
                                                    }
                                                    BlueprintComponentKind::SpringArm => {
                                                        push_prop_pair(&tgt, "TargetArmLength", "Target Arm Length", PinType::Float, &mut reflected_actions);
                                                    }
                                                    BlueprintComponentKind::StaticMesh | BlueprintComponentKind::SkeletalMesh => {
                                                        push_prop_pair(&tgt, "Visible", "Visibility", PinType::Bool, &mut reflected_actions);
                                                        push_prop_pair(&tgt, "Material", "Material", PinType::String, &mut reflected_actions);
                                                        push_prop_pair(&tgt, "AssetPath", "Mesh Asset Path", PinType::String, &mut reflected_actions);
                                                    }
                                                    BlueprintComponentKind::BoxTrigger | BlueprintComponentKind::SphereTrigger | BlueprintComponentKind::CapsuleCollision => {
                                                        push_prop_pair(&tgt, "BoxExtent", "Collision Extents", PinType::Vec3, &mut reflected_actions);
                                                        push_prop_pair(&tgt, "Visible", "Visibility", PinType::Bool, &mut reflected_actions);
                                                    }
                                                    BlueprintComponentKind::Audio => {
                                                        push_prop_pair(&tgt, "Intensity", "Volume", PinType::Float, &mut reflected_actions);
                                                        push_prop_pair(&tgt, "Radius", "Attenuation Radius", PinType::Float, &mut reflected_actions);
                                                        push_prop_pair(&tgt, "AssetPath", "Audio Clip", PinType::String, &mut reflected_actions);
                                                    }
                                                    BlueprintComponentKind::PreRenderedPlate => {
                                                        push_prop_pair(&tgt, "AssetPath", "Pre-Rendered Plate Image", PinType::String, &mut reflected_actions);
                                                        push_prop_pair(&tgt, "Visible", "Visibility", PinType::Bool, &mut reflected_actions);
                                                    }
                                                    BlueprintComponentKind::CustomBlueprintComponent => {
                                                        let bpc = if comp.asset_path.is_empty() { comp.name.clone() } else { comp.asset_path.clone() };
                                                        reflected_header = Some(format!("{} ({})", comp.name, bpc));
                                                        push_prop_pair(&tgt, "Visible", "Component Active / Visible", PinType::Bool, &mut reflected_actions);
                                                        reflected_actions.push((
                                                            format!("Call Custom Event on {}", bpc),
                                                            BlueprintNodeKind::CallCustomEvent { event_name: format!("{}_Event", bpc) },
                                                        ));
                                                        reflected_actions.push((
                                                            format!("Send BPI Message to {}", bpc),
                                                            BlueprintNodeKind::SendInterfaceMessage {
                                                                interface_name: "BPI_Interactable".into(),
                                                                function_name: "OnInteract".into(),
                                                                target_entity: bpc,
                                                            },
                                                        ));
                                                    }
                                                    BlueprintComponentKind::SceneRoot | BlueprintComponentKind::Arrow => {
                                                        push_prop_pair(&tgt, "Visible", "Visibility", PinType::Bool, &mut reflected_actions);
                                                    }
                                                }
                                                push_prop_pair(&tgt, "RelativeLocation", "Relative Location", PinType::Vec3, &mut reflected_actions);
                                                push_prop_pair(&tgt, "RelativeRotation", "Relative Rotation", PinType::Rotator, &mut reflected_actions);
                                                push_prop_pair(&tgt, "RelativeScale3D", "Relative Scale 3D", PinType::Vec3, &mut reflected_actions);
                                            } else if let Some(vd) = graph.var_defs.iter().find(|v| v.name == name) {
                                                match vd.container {
                                                    engine_scripting::VariableContainer::Array | engine_scripting::VariableContainer::Set => {
                                                        reflected_header = Some(format!("{} ({})", vd.name, vd.container.label()));
                                                        reflected_actions.push((format!("For Each Loop ({})", vd.name), BlueprintNodeKind::ForEachLoop { array_var: vd.name.clone() }));
                                                        reflected_actions.push((format!("Add / Push ({})", vd.name), BlueprintNodeKind::ArrayPush { array_var: vd.name.clone() }));
                                                        reflected_actions.push((format!("Add Unique ({})", vd.name), BlueprintNodeKind::ArrayAddUnique { array_var: vd.name.clone() }));
                                                        reflected_actions.push((format!("Get Index ({})", vd.name), BlueprintNodeKind::ArrayGet { array_var: vd.name.clone() }));
                                                        reflected_actions.push((format!("Set Array Elem ({})", vd.name), BlueprintNodeKind::ArraySetElem { array_var: vd.name.clone() }));
                                                        reflected_actions.push((format!("Length ({})", vd.name), BlueprintNodeKind::ArrayLength { array_var: vd.name.clone() }));
                                                        reflected_actions.push((format!("Last Index ({})", vd.name), BlueprintNodeKind::ArrayLastIndex { array_var: vd.name.clone() }));
                                                        reflected_actions.push((format!("Contains Item ({})", vd.name), BlueprintNodeKind::ArrayContains { array_var: vd.name.clone() }));
                                                        reflected_actions.push((format!("Find Item ({})", vd.name), BlueprintNodeKind::ArrayFind { array_var: vd.name.clone() }));
                                                        reflected_actions.push((format!("Remove Index ({})", vd.name), BlueprintNodeKind::ArrayRemoveIndex { array_var: vd.name.clone() }));
                                                        reflected_actions.push((format!("Clear ({})", vd.name), BlueprintNodeKind::ArrayClear { array_var: vd.name.clone() }));
                                                    }
                                                    engine_scripting::VariableContainer::Map => {
                                                        reflected_header = Some(format!("{} (Map)", vd.name));
                                                        reflected_actions.push((format!("Map Add / Insert ({})", vd.name), BlueprintNodeKind::RustMapInsert { map_var: vd.name.clone() }));
                                                        reflected_actions.push((format!("Map Find / Get ({})", vd.name), BlueprintNodeKind::RustMapGet { map_var: vd.name.clone() }));
                                                        reflected_actions.push((format!("Map Remove ({})", vd.name), BlueprintNodeKind::RustMapRemove { map_var: vd.name.clone() }));
                                                        reflected_actions.push((format!("Map Contains Key ({})", vd.name), BlueprintNodeKind::RustMapContainsKey { map_var: vd.name.clone() }));
                                                        reflected_actions.push((format!("Map Length ({})", vd.name), BlueprintNodeKind::RustMapLen { map_var: vd.name.clone() }));
                                                        reflected_actions.push((format!("Map Keys ({})", vd.name), BlueprintNodeKind::MapKeys { map_var: vd.name.clone() }));
                                                        reflected_actions.push((format!("Map Values ({})", vd.name), BlueprintNodeKind::MapValues { map_var: vd.name.clone() }));
                                                        reflected_actions.push((format!("Map Clear ({})", vd.name), BlueprintNodeKind::MapClear { map_var: vd.name.clone() }));
                                                    }
                                                    engine_scripting::VariableContainer::Single => {}
                                                }
                                                if vd.container == engine_scripting::VariableContainer::Single && (vd.var_type.is_reference() || vd.var_type == PinType::Interface) {
                                                    let sub = if vd.subtype.is_empty() { "Actor" } else { vd.subtype.as_str() };
                                                    let sub_l = sub.to_lowercase();
                                                    let def_target = vd.default_value.as_str().unwrap_or(&name).to_string();
                                                    reflected_header = Some(format!("{} ({})", vd.name, sub));

                                                    if sub_l.starts_with("wbp_") || sub_l.contains("widget") {
                                                        reflected_actions.push(("Add to Viewport".into(), BlueprintNodeKind::AddToViewport { widget_class: sub.to_string(), z_order: 0 }));
                                                        reflected_actions.push(("Remove from Parent".into(), BlueprintNodeKind::RemoveFromParent { widget_class: sub.to_string() }));
                                                        reflected_actions.push(("Set Show Mouse Cursor".into(), BlueprintNodeKind::SetShowMouseCursor { show: true }));
                                                    } else if sub_l.contains("cutscene") {
                                                        reflected_actions.push(("Play Cutscene".into(), BlueprintNodeKind::PlayCutscene { cutscene_actor: def_target.clone() }));
                                                        push_prop_pair(&def_target, "AutoPlay", "AutoPlay", PinType::Bool, &mut reflected_actions);
                                                        push_prop_pair(&def_target, "Duration", "Duration (s)", PinType::Float, &mut reflected_actions);
                                                        push_prop_pair(&def_target, "DialogueLine", "Dialogue Line", PinType::String, &mut reflected_actions);
                                                    } else if sub_l.contains("light") {
                                                        push_prop_pair(&def_target, "Intensity", "Intensity", PinType::Float, &mut reflected_actions);
                                                        push_prop_pair(&def_target, "LightColor", "Light Color", PinType::Vec3, &mut reflected_actions);
                                                        push_prop_pair(&def_target, "AttenuationRadius", "Attenuation Radius", PinType::Float, &mut reflected_actions);
                                                        push_prop_pair(&def_target, "OuterConeAngle", "Outer Cone Angle", PinType::Float, &mut reflected_actions);
                                                        push_prop_pair(&def_target, "Visible", "Visibility", PinType::Bool, &mut reflected_actions);
                                                    } else if sub_l.contains("camera") {
                                                        push_prop_pair(&def_target, "FOV", "Field of View (FOV)", PinType::Float, &mut reflected_actions);
                                                        push_prop_pair(&def_target, "TrackingSpeed", "Tracking Speed", PinType::Float, &mut reflected_actions);
                                                    } else if vd.var_type == PinType::Interface || sub_l.starts_with("bpi_") {
                                                        reflected_actions.push((
                                                            format!("Send {} Message", sub),
                                                            BlueprintNodeKind::SendInterfaceMessage {
                                                                interface_name: sub.to_string(),
                                                                function_name: "OnInteract".into(),
                                                                target_entity: def_target.clone(),
                                                            },
                                                        ));
                                                        reflected_actions.push((
                                                            format!("Does Implement {}?", sub),
                                                            BlueprintNodeKind::DoesImplementInterface {
                                                                interface_name: sub.to_string(),
                                                                target_entity: def_target.clone(),
                                                            },
                                                        ));
                                                    }
                                                    // Universal Actor Properties & Transform Functions
                                                    if !sub_l.starts_with("wbp_") && !sub_l.contains("widget") {
                                                        push_prop_pair(&def_target, "Visible", "Actor Visibility", PinType::Bool, &mut reflected_actions);
                                                        push_prop_pair(&def_target, "Location", "Actor Location", PinType::Vec3, &mut reflected_actions);
                                                        push_prop_pair(&def_target, "Rotation", "Actor Rotation", PinType::Rotator, &mut reflected_actions);
                                                        push_prop_pair(&def_target, "Scale", "Actor Scale 3D", PinType::Vec3, &mut reflected_actions);
                                                        push_prop_pair(&def_target, "Material", "Actor Material", PinType::String, &mut reflected_actions);
                                                        reflected_actions.push(("Get Actor Transform".into(), BlueprintNodeKind::GetActorTransform { entity_name: def_target.clone() }));
                                                        reflected_actions.push(("Set Actor Transform".into(), BlueprintNodeKind::SetActorTransform { entity_name: def_target.clone() }));
                                                        reflected_actions.push(("Add Actor World Offset".into(), BlueprintNodeKind::AddActorWorldOffset { entity_name: def_target.clone(), delta: [0.0, 0.0, 0.0] }));
                                                        reflected_actions.push(("Add Actor World Rotation".into(), BlueprintNodeKind::AddActorWorldRotation { entity_name: def_target.clone(), delta: [0.0, 0.0, 0.0] }));
                                                        reflected_actions.push(("Destroy Actor".into(), BlueprintNodeKind::DestroyEntity { entity_name: def_target }));
                                                    }
                                                }
                                            }
                                        }
                                        _ => {}
                                    }

                                    if let Some(hdr) = reflected_header {
                                        let filtered: Vec<(String, BlueprintNodeKind)> = reflected_actions
                                            .into_iter()
                                            .filter(|(label, _)| q.is_empty() || label.to_lowercase().contains(&q))
                                            .collect();
                                        if !filtered.is_empty() {
                                            egui::CollapsingHeader::new(
                                                egui::RichText::new(format!("🎯 {} — Proprietà & Funzioni", hdr))
                                                    .strong()
                                                    .color(Color32::from_rgb(76, 198, 255)),
                                            )
                                            .default_open(true)
                                            .show(ui, |ui| {
                                                for (label, kind) in filtered {
                                                    if ui.selectable_label(false, &label).clicked() {
                                                        spawn_and_wire(graph, state, &label, kind, &menu);
                                                        close_menu = true;
                                                    }
                                                }
                                            });
                                            ui.separator();
                                        }
                                    }
                                }
                            }
                        }

                        // UE5 Signature Delegate Pin-Drop Quick Actions (e.g. dragging red `Event` pin from `Set Timer by Event`!)
                        if let Some(ref fp) = menu.from_pin {
                            if fp.pin_type == PinType::Delegate && !fp.is_output {
                                egui::CollapsingHeader::new(
                                    egui::RichText::new("🔴 Event Delegate — Azioni Rapide UE5")
                                        .strong()
                                        .color(Color32::from_rgb(255, 78, 92)),
                                )
                                .default_open(true)
                                .show(ui, |ui| {
                                    if ui
                                        .selectable_label(false, "➕ Add Custom Event... (Crea e collega subito)")
                                        .clicked()
                                    {
                                        state.push_active_undo(graph);
                                        let mut idx = 1usize;
                                        let new_ev_name = loop {
                                            let cand = format!("TimerEvent_{}", idx);
                                            let exists = graph.nodes.values().any(|n| {
                                                matches!(&n.kind, BlueprintNodeKind::EventCustom { event_name } if event_name == &cand)
                                            });
                                            if !exists {
                                                break cand;
                                            }
                                            idx += 1;
                                        };
                                        let ev_id = graph.add_node(
                                            format!("Custom Event: {}", new_ev_name),
                                            [menu.graph_pos[0] - 180.0, menu.graph_pos[1] - 20.0],
                                            BlueprintNodeKind::EventCustom { event_name: new_ev_name },
                                        );
                                        graph.connect(ev_id, "delegate_out", fp.node_id, &fp.pin_name);
                                        state.selected_nodes.clear();
                                        state.selected_nodes.insert(ev_id);
                                        state.selection = BpSelection::Node(ev_id);
                                        close_menu = true;
                                    }
                                    // Existing Custom Events in this graph for 1-click wire
                                    let existing_events: Vec<(NodeId, String)> = graph
                                        .nodes
                                        .values()
                                        .filter_map(|n| match &n.kind {
                                            BlueprintNodeKind::EventCustom { event_name } => Some((n.id, event_name.clone())),
                                            _ => None,
                                        })
                                        .collect();
                                    for (ev_nid, ev_name) in existing_events {
                                        if !q.is_empty() && !ev_name.to_lowercase().contains(&q) {
                                            continue;
                                        }
                                        if ui
                                            .selectable_label(false, format!("🔗 Collega a Custom Event: {}", ev_name))
                                            .clicked()
                                        {
                                            state.push_active_undo(graph);
                                            graph.connect(ev_nid, "delegate_out", fp.node_id, &fp.pin_name);
                                            close_menu = true;
                                        }
                                    }
                                });
                                ui.separator();
                            }
                        }

                        // UE5 Signature "Recommended Exact Matches for <PinType>" right at the top!
                        if menu.context_sensitive {
                            if let Some(ref fp) = menu.from_pin {
                                let exact_items: Vec<(&str, BlueprintNodeKind)> = catalog
                                    .iter()
                                    .filter(|(c, name, kind)| {
                                        matches_exact_pin_type(kind)
                                            && (q.is_empty()
                                                || name.to_lowercase().contains(&q)
                                                || c.to_lowercase().contains(&q))
                                    })
                                    .map(|(_, name, kind)| (*name, kind.clone()))
                                    .collect();
                                if !exact_items.is_empty() {
                                    egui::CollapsingHeader::new(
                                        egui::RichText::new(format!("⭐ Compatibili con {}", fp.pin_type.ue5_name()))
                                            .strong()
                                            .color(pin_color(fp.pin_type)),
                                    )
                                    .default_open(true)
                                    .show(ui, |ui| {
                                        for (name, kind) in exact_items {
                                            if ui.selectable_label(false, name).clicked() {
                                                spawn_and_wire(graph, state, name, kind, &menu);
                                                close_menu = true;
                                            }
                                        }
                                    });
                                    ui.separator();
                                }
                            }
                        }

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
                            let auto_open_for_pin = menu.from_pin.is_some() && menu.context_sensitive && items.len() <= 14;
                            let open_cat = !q.is_empty()
                                || auto_open_for_pin
                                || cat == "Flow Control"
                                || cat == "Actor & World"
                                || cat == "Events";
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
                            let show_fns = fn_names.iter().any(|fname| {
                                (q.is_empty() || fname.to_lowercase().contains(&q))
                                    && matches_pin_filter(&BlueprintNodeKind::CallFunction { function_name: fname.clone() })
                            });
                            if show_fns {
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
                        }
                        if !mac_names.is_empty() {
                            let show_macs = mac_names.iter().any(|mname| {
                                (q.is_empty() || mname.to_lowercase().contains(&q))
                                    && matches_pin_filter(&BlueprintNodeKind::CallMacro { macro_name: mname.clone() })
                            });
                            if show_macs {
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
                        }
                        if !var_names.is_empty() {
                            // Type-aware UE5 variable filtering against each variable's real PinType!
                            let var_type_map: std::collections::HashMap<String, PinType> = graph
                                .var_defs
                                .iter()
                                .map(|v| (v.name.clone(), v.var_type))
                                .collect();
                            let var_type_matches = |vname: &str, is_set: bool| -> bool {
                                if !menu.context_sensitive {
                                    return true;
                                }
                                let Some(ref fp) = menu.from_pin else {
                                    return true;
                                };
                                if is_set && fp.pin_type == PinType::Exec {
                                    return true;
                                }
                                let vtype = var_type_map.get(vname).copied().unwrap_or(PinType::Any);
                                if fp.is_output {
                                    is_set && pins_compatible(fp.pin_type, vtype)
                                } else {
                                    !is_set && pins_compatible(vtype, fp.pin_type)
                                }
                            };
                            let has_any_var = var_names.iter().any(|vn| {
                                (q.is_empty() || vn.to_lowercase().contains(&q))
                                    && (var_type_matches(vn, false) || var_type_matches(vn, true))
                            });
                            if has_any_var {
                                let open_vars = !q.is_empty() || (menu.from_pin.is_some() && menu.context_sensitive);
                                egui::CollapsingHeader::new("My Variables").default_open(open_vars).show(ui, |ui| {
                                    for vname in var_names {
                                        if !q.is_empty() && !vname.to_lowercase().contains(&q) { continue; }
                                        if var_type_matches(vname, false) {
                                            let get_k = BlueprintNodeKind::GetVariable { name: vname.clone() };
                                            if ui.selectable_label(false, format!("Get {}", vname)).clicked() {
                                                spawn_and_wire(graph, state, &format!("Get {}", vname), get_k, &menu);
                                                close_menu = true;
                                            }
                                        }
                                        if var_type_matches(vname, true) {
                                            let set_k = BlueprintNodeKind::SetVariable { name: vname.clone() };
                                            if ui.selectable_label(false, format!("Set {}", vname)).clicked() {
                                                spawn_and_wire(graph, state, &format!("Set {}", vname), set_k, &menu);
                                                close_menu = true;
                                            }
                                        }
                                    }
                                });
                            }
                        }
                        // Component Variables (auto-exposed from `graph.components` as ObjectRef getters!)
                        let comp_names: Vec<String> = graph.components.iter().map(|c| c.name.clone()).collect();
                        if !comp_names.is_empty() {
                            let show_comps = comp_names.iter().any(|cn| {
                                (q.is_empty() || cn.to_lowercase().contains(&q) || "component".contains(&q))
                                    && matches_pin_filter(&BlueprintNodeKind::GetComponentRef { component_name: cn.clone() })
                            });
                            if show_comps {
                                let open_c = !q.is_empty() || (menu.from_pin.is_some() && menu.context_sensitive);
                                egui::CollapsingHeader::new("Components (Variables)").default_open(open_c).show(ui, |ui| {
                                    for cname in &comp_names {
                                        if !q.is_empty() && !cname.to_lowercase().contains(&q) && !"component".contains(&q) {
                                            continue;
                                        }
                                        let kind = BlueprintNodeKind::GetComponentRef { component_name: cname.clone() };
                                        if matches_pin_filter(&kind)
                                            && ui.selectable_label(false, format!("Get {}", cname)).clicked()
                                        {
                                            spawn_and_wire(graph, state, &format!("Get {}", cname), kind, &menu);
                                            close_menu = true;
                                        }
                                    }
                                });
                            }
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
            format!(
                "{}…",
                s.chars().take(max.saturating_sub(1)).collect::<String>()
            )
        } else {
            s.to_string()
        }
    };
    match kind {
        BlueprintNodeKind::OpenLevel { level_name } => Some(format!("🗺 {}", trunc(level_name, 20))),
        BlueprintNodeKind::OpenLevelTravel {
            level_name, fade_s, ..
        } => Some(format!("🗺 {} ({:.1}s)", trunc(level_name, 14), fade_s)),
        BlueprintNodeKind::LoadStreamLevel { level_name, .. } => {
            Some(format!("⬇ {}", trunc(level_name, 20)))
        }
        BlueprintNodeKind::UnloadStreamLevel { level_name } => {
            Some(format!("⬆ {}", trunc(level_name, 20)))
        }
        BlueprintNodeKind::GetGameInstanceVar { key } => Some(format!("🌐 {}", trunc(key, 20))),
        BlueprintNodeKind::SetGameInstanceVar { key, value } => {
            Some(format!("🌐 {} = {}", trunc(key, 10), trunc(value, 8)))
        }
        BlueprintNodeKind::EventInputKey { key } => Some(format!("⌨ [{}]", trunc(key, 16))),
        BlueprintNodeKind::EventOnOverlap { tag_filter } => {
            let lbl = if tag_filter.trim().is_empty() {
                "Any Actor"
            } else {
                tag_filter.as_str()
            };
            Some(format!("🎯 {}", trunc(lbl, 18)))
        }
        BlueprintNodeKind::EventTimer {
            timer_name,
            interval,
        } => Some(format!("⏱ {} ({:.1}s)", trunc(timer_name, 10), interval)),
        BlueprintNodeKind::SetTimerByEvent {
            event_name,
            time,
            looping,
            ..
        } => {
            let mode = if *looping { "🔁" } else { "1x" };
            Some(format!(
                "⏱ {:.2}s {} → {}",
                time,
                mode,
                trunc(event_name, 10)
            ))
        }
        BlueprintNodeKind::SetTimerByFunctionName {
            function_name,
            time,
            looping,
            ..
        } => {
            let mode = if *looping { "🔁" } else { "1x" };
            Some(format!(
                "⏱ {:.2}s {} → {}()",
                time,
                mode,
                trunc(function_name, 9)
            ))
        }
        BlueprintNodeKind::ClearTimer { event_name } => {
            Some(format!("⏹ Clear {}", trunc(event_name, 14)))
        }
        BlueprintNodeKind::PauseTimerByHandle { event_name } => {
            Some(format!("⏸ Pause {}", trunc(event_name, 14)))
        }
        BlueprintNodeKind::UnPauseTimerByHandle { event_name } => {
            Some(format!("▶ Resume {}", trunc(event_name, 13)))
        }
        BlueprintNodeKind::EventEnhancedInput { action_name } => {
            Some(format!("🎮 {}", trunc(action_name, 20)))
        }
        BlueprintNodeKind::AddMappingContext {
            context_name,
            priority,
        } => Some(format!("➕ {} (P{})", trunc(context_name, 14), priority)),
        BlueprintNodeKind::RemoveMappingContext { context_name } => {
            Some(format!("➖ {}", trunc(context_name, 18)))
        }
        BlueprintNodeKind::GetInputActionValue { action_name } => {
            Some(format!("🎮 Val {}", trunc(action_name, 16)))
        }
        BlueprintNodeKind::RebindInputAction {
            action_name,
            new_key,
            ..
        } => Some(format!(
            "⌨ {} → {}",
            trunc(action_name, 9),
            trunc(new_key, 8)
        )),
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
        BlueprintNodeKind::ConstBool(b) => Some(if *b {
            "✓ true".into()
        } else {
            "✕ false".into()
        }),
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
        | BlueprintNodeKind::MoveNpcTo { entity_name, .. } => {
            Some(format!("🎭 {}", trunc(entity_name, 20)))
        }
        BlueprintNodeKind::SetEntityMaterial {
            entity_name,
            material,
        } => Some(format!(
            "🎨 {} -> {}",
            trunc(entity_name, 9),
            trunc(material, 9)
        )),
        BlueprintNodeKind::ApplyDamage {
            target_name,
            amount,
        } => Some(format!("💥 {} (-{:.0})", trunc(target_name, 11), amount)),
        BlueprintNodeKind::PlayAnimation {
            entity_name,
            state_name,
        } => Some(format!(
            "🦴 {}: {}",
            trunc(entity_name, 9),
            trunc(state_name, 9)
        )),
        BlueprintNodeKind::PlaySoundSurface { surface } => {
            Some(format!("🔊 {}", trunc(surface, 18)))
        }
        BlueprintNodeKind::CastToClass { target_class, .. } => {
            Some(format!("🔷 As {}", trunc(target_class, 16)))
        }
        BlueprintNodeKind::SaveGameSlot { slot_name }
        | BlueprintNodeKind::LoadGameSlot { slot_name } => {
            Some(format!("💾 {}", trunc(slot_name, 18)))
        }
        BlueprintNodeKind::SetHudText { widget_name, text } => {
            Some(format!("🖼 {}: {}", trunc(widget_name, 8), trunc(text, 10)))
        }
        _ => None,
    }
}
