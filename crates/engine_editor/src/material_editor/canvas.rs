//! Material Editor Interactive Node Graph Canvas & Right Details Inspector.

use super::{
    auto_connect_mat_pin, build_mat_node_catalog, mat_node_header_color, mat_pin_color,
    mat_pins_compatible, rgb_to_color32, DraggedMatPin, MatNodeMenu, MatSelection,
    MaterialEditorState,
};
use crate::theme;
use egui::epaint::CubicBezierShape;
use egui::{Color32, Pos2, Rect, Rounding, Sense, Stroke, Vec2};
use engine_core::material::{
    MatNodeId as Uuid, MatNodeKind, MatPinType, Material, MaterialBlendMode, MaterialGraph,
    MaterialShadingModel, PhysicalSurfaceType,
};

pub(super) fn draw_material_graph_canvas(
    ui: &mut egui::Ui,
    graph: &mut MaterialGraph,
    state: &mut MaterialEditorState,
    size: Vec2,
) -> bool {
    let mut graph_changed = false;
    let (canvas_rect, canvas_resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let painter = ui.painter_at(canvas_rect);

    state.zoom = state.zoom.clamp(0.55, 1.6);

    // Zoom around mouse cursor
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

    // Pan canvas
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

    // Dark UE5 Material Grid
    painter.rect_filled(canvas_rect, 4.0, Color32::from_rgb(17, 19, 24));
    let grid = 24.0 * zoom;
    let ox = pan.x.rem_euclid(grid);
    let oy = pan.y.rem_euclid(grid);
    let mut gx = canvas_rect.left() + ox;
    let mut ci = 0i32;
    while gx < canvas_rect.right() {
        let col = if ci % 4 == 0 {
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
        ci += 1;
    }
    let mut gy = canvas_rect.top() + oy;
    let mut ri = 0i32;
    while gy < canvas_rect.bottom() {
        let col = if ri % 4 == 0 {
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
        ri += 1;
    }

    // Right-click empty canvas -> Open UE5 Material Expression Menu
    if canvas_resp.secondary_clicked() {
        if state.dragging_pin.is_some() {
            state.dragging_pin = None;
        } else if let Some(mpos) = ui.input(|i| i.pointer.interact_pos()) {
            state.menu_search.clear();
            state.node_menu = Some(MatNodeMenu {
                screen_pos: mpos,
                graph_pos: to_graph(mpos),
                from_pin: None,
                context_sensitive: false,
                just_opened: true,
            });
        }
    }
    if canvas_resp.clicked() && state.dragging_pin.is_none() {
        state.node_menu = None;
        state.selection = MatSelection::MaterialProps;
    }

    // 1. COMMENT BOXES (drag header moves enclosed nodes + resize grip!)
    let mut comment_drag: Option<(Rect, Vec2)> = None;
    for c in &mut graph.comments {
        let cr = Rect::from_min_size(
            to_screen(c.position),
            Vec2::new(c.size[0], c.size[1]) * zoom,
        );
        let is_sel = state.selection == MatSelection::Comment(c.id);
        let c_fill = Color32::from_rgba_unmultiplied(c.color[0], c.color[1], c.color[2], 36);
        let c_hdr = Color32::from_rgba_unmultiplied(c.color[0], c.color[1], c.color[2], 170);
        let border = if is_sel {
            Color32::from_rgb(245, 200, 72)
        } else {
            c_hdr
        };

        painter.rect_filled(cr, 6.0 * zoom, c_fill);
        let hdr = Rect::from_min_size(cr.min, Vec2::new(cr.width(), 24.0 * zoom));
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
            egui::FontId::proportional((11.5 * zoom).clamp(9.0, 15.0)),
            Color32::WHITE,
        );

        let grip = Rect::from_min_max(cr.max - Vec2::splat(16.0 * zoom), cr.max);
        painter.line_segment(
            [
                Pos2::new(grip.left() + 4.0, grip.bottom() - 3.0),
                Pos2::new(grip.right() - 3.0, grip.top() + 4.0),
            ],
            Stroke::new(1.5_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 130)),
        );
        let grip_resp = ui.interact(grip, ui.id().with(("mat_c_resize", c.id)), Sense::drag());
        if grip_resp.dragged() {
            state.selection = MatSelection::Comment(c.id);
            c.size[0] = (c.size[0] + grip_resp.drag_delta().x / zoom).max(140.0);
            c.size[1] = (c.size[1] + grip_resp.drag_delta().y / zoom).max(80.0);
        }

        let hdr_resp = ui.interact(
            hdr,
            ui.id().with(("mat_c_hdr", c.id)),
            Sense::click_and_drag(),
        );
        if hdr_resp.clicked() || hdr_resp.drag_started() {
            state.selection = MatSelection::Comment(c.id);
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
            comment_drag = Some((old_rect, g_delta));
        }
    }
    if let Some((old_rect, g_delta)) = comment_drag {
        for n in &mut graph.nodes {
            let np = Pos2::new(n.position[0] + 60.0, n.position[1] + 24.0);
            if old_rect.contains(np) {
                n.position[0] += g_delta.x;
                n.position[1] += g_delta.y;
            }
        }
    }

    // 2. PRECOMPUTE PIN POSITIONS
    let mut out_pin_pos: std::collections::HashMap<(Uuid, String), (Pos2, MatPinType)> =
        std::collections::HashMap::new();
    let mut in_pin_pos: std::collections::HashMap<(Uuid, String), (Pos2, MatPinType)> =
        std::collections::HashMap::new();

    for node in &graph.nodes {
        let (in_pins, out_pins) = node.kind.pins();
        let rows = in_pins.len().max(out_pins.len()).max(1);
        let node_w = (if matches!(node.kind, MatNodeKind::MasterOutput) {
            172.0
        } else {
            158.0
        }) * zoom;
        let node_h = (28.0 + rows as f32 * 20.0 + 10.0) * zoom;
        let nrect = Rect::from_min_size(to_screen(node.position), Vec2::new(node_w, node_h));
        for (i, p) in in_pins.iter().enumerate() {
            in_pin_pos.insert(
                (node.id, p.name.to_string()),
                (
                    Pos2::new(
                        nrect.left() + 10.0 * zoom,
                        nrect.top() + (36.0 + i as f32 * 20.0) * zoom,
                    ),
                    p.pin_type,
                ),
            );
        }
        for (i, p) in out_pins.iter().enumerate() {
            out_pin_pos.insert(
                (node.id, p.name.to_string()),
                (
                    Pos2::new(
                        nrect.right() - 10.0 * zoom,
                        nrect.top() + (36.0 + i as f32 * 20.0) * zoom,
                    ),
                    p.pin_type,
                ),
            );
        }
    }

    // 3. DRAW CUBIC BEZIER WIRES
    for link in &graph.links {
        if let (Some(&(p0, pt)), Some(&(p1, _))) = (
            out_pin_pos.get(&(link.from_node, link.from_pin.clone())),
            in_pin_pos.get(&(link.to_node, link.to_pin.clone())),
        ) {
            let tangent = ((p1.x - p0.x).abs() * 0.5).max(40.0 * zoom);
            let bez = CubicBezierShape::from_points_stroke(
                [
                    p0,
                    p0 + Vec2::new(tangent, 0.0),
                    p1 - Vec2::new(tangent, 0.0),
                    p1,
                ],
                false,
                Color32::TRANSPARENT,
                Stroke::new(2.1 * zoom, mat_pin_color(pt)),
            );
            painter.add(bez);
        }
    }

    // Active drag wire preview
    let pointer_pos = ui.input(|i| i.pointer.hover_pos().or_else(|| i.pointer.interact_pos()));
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
            let tangent = ((b.x - a.x).abs() * 0.5).max(42.0 * zoom);
            let bez = CubicBezierShape::from_points_stroke(
                [
                    a,
                    a + Vec2::new(tangent, 0.0),
                    b - Vec2::new(tangent, 0.0),
                    b,
                ],
                false,
                Color32::TRANSPARENT,
                Stroke::new(2.4 * zoom, mat_pin_color(dp.pin_type)),
            );
            painter.add(bez);
        }
    }

    // 4. DRAW NODES & INTERACTIVE PINS
    let mut new_link: Option<(Uuid, String, Uuid, String)> = None;
    let mut disconnect_req: Option<(Uuid, String)> = None;

    for node in &mut graph.nodes {
        let nid = node.id;
        let (in_pins, out_pins) = node.kind.pins();
        let rows = in_pins.len().max(out_pins.len()).max(1);
        let node_w = (if matches!(node.kind, MatNodeKind::MasterOutput) {
            172.0
        } else {
            158.0
        }) * zoom;
        let node_h = (28.0 + rows as f32 * 20.0 + 10.0) * zoom;
        let nrect = Rect::from_min_size(to_screen(node.position), Vec2::new(node_w, node_h));
        let selected = state.selection == MatSelection::Node(nid);
        let border = if selected {
            Color32::from_rgb(245, 200, 72)
        } else if matches!(node.kind, MatNodeKind::MasterOutput) {
            theme::UE5_ASSET_MAT
        } else {
            theme::UE5_BORDER
        };

        painter.rect_filled(
            nrect.translate(Vec2::new(2.0, 3.0)),
            6.0 * zoom,
            Color32::from_rgba_unmultiplied(0, 0, 0, 95),
        );
        painter.rect_filled(
            nrect,
            6.0 * zoom,
            Color32::from_rgba_unmultiplied(27, 30, 38, 245),
        );
        let hdr = Rect::from_min_size(nrect.min, Vec2::new(node_w, 24.0 * zoom));
        painter.rect_filled(
            hdr,
            Rounding {
                nw: 6.0 * zoom,
                ne: 6.0 * zoom,
                sw: 0.0,
                se: 0.0,
            },
            mat_node_header_color(&node.kind),
        );
        painter.rect_stroke(
            nrect,
            6.0 * zoom,
            Stroke::new(if selected { 2.0_f32 } else { 1.2_f32 }, border),
        );
        painter.text(
            hdr.left_center() + Vec2::new(8.0 * zoom, 0.0),
            egui::Align2::LEFT_CENTER,
            &node.title,
            egui::FontId::proportional((11.0 * zoom).clamp(8.5, 15.0)),
            Color32::WHITE,
        );

        // Inline mini color swatch or scalar value preview on constant/param nodes!
        match &node.kind {
            MatNodeKind::Constant3Color(rgb) | MatNodeKind::VectorParam { value: rgb, .. } => {
                let sw = Rect::from_min_size(
                    Pos2::new(nrect.left() + 10.0 * zoom, nrect.top() + 30.0 * zoom),
                    Vec2::new(node_w * 0.48, (node_h - 38.0 * zoom).max(16.0)),
                );
                painter.rect_filled(sw, 3.0 * zoom, rgb_to_color32(*rgb));
                painter.rect_stroke(
                    sw,
                    3.0 * zoom,
                    Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 70)),
                );
            }
            MatNodeKind::ConstantScalar(v) | MatNodeKind::ScalarParam { value: v, .. } => {
                painter.text(
                    Pos2::new(nrect.left() + 12.0 * zoom, nrect.top() + 38.0 * zoom),
                    egui::Align2::LEFT_CENTER,
                    format!("{:.2}", v),
                    egui::FontId::proportional((12.0 * zoom).clamp(9.0, 16.0)),
                    Color32::from_rgb(132, 232, 162),
                );
            }
            _ => {}
        }

        let mut pin_captured = false;
        // Input Pins
        for (i, p) in in_pins.iter().enumerate() {
            let ppos = Pos2::new(
                nrect.left() + 10.0 * zoom,
                nrect.top() + (36.0 + i as f32 * 20.0) * zoom,
            );
            let prect = Rect::from_center_size(ppos, Vec2::splat(17.0 * zoom));
            let resp = ui.interact(
                prect,
                ui.id().with(("mat_in", nid, p.name)),
                Sense::click_and_drag(),
            );
            let pcol = mat_pin_color(p.pin_type);
            painter.circle_filled(ppos, (if resp.hovered() { 5.5 } else { 4.4 }) * zoom, pcol);
            if resp.hovered() {
                painter.circle_stroke(ppos, 7.2 * zoom, Stroke::new(1.5_f32, Color32::WHITE));
            }
            painter.text(
                ppos + Vec2::new(10.0 * zoom, 0.0),
                egui::Align2::LEFT_CENTER,
                p.label,
                egui::FontId::proportional((9.8 * zoom).clamp(8.0, 14.0)),
                Color32::from_rgb(212, 216, 224),
            );
            if resp.drag_started() {
                pin_captured = true;
                state.node_menu = None;
                state.dragging_pin = Some(DraggedMatPin {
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

        // Output Pins
        for (i, p) in out_pins.iter().enumerate() {
            let ppos = Pos2::new(
                nrect.right() - 10.0 * zoom,
                nrect.top() + (36.0 + i as f32 * 20.0) * zoom,
            );
            let prect = Rect::from_center_size(ppos, Vec2::splat(17.0 * zoom));
            let resp = ui.interact(
                prect,
                ui.id().with(("mat_out", nid, p.name)),
                Sense::click_and_drag(),
            );
            let pcol = mat_pin_color(p.pin_type);
            painter.circle_filled(ppos, (if resp.hovered() { 5.5 } else { 4.4 }) * zoom, pcol);
            if resp.hovered() {
                painter.circle_stroke(ppos, 7.2 * zoom, Stroke::new(1.5_f32, Color32::WHITE));
            }
            painter.text(
                ppos - Vec2::new(10.0 * zoom, 0.0),
                egui::Align2::RIGHT_CENTER,
                p.label,
                egui::FontId::proportional((9.8 * zoom).clamp(8.0, 14.0)),
                Color32::from_rgb(212, 216, 224),
            );
            if resp.drag_started() {
                pin_captured = true;
                state.node_menu = None;
                state.dragging_pin = Some(DraggedMatPin {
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

        // Full Node Body Drag
        let body_rect = Rect::from_min_max(
            Pos2::new(nrect.left() + 18.0 * zoom, nrect.top()),
            Pos2::new(nrect.right() - 18.0 * zoom, nrect.bottom()),
        );
        let body_resp = ui.interact(
            body_rect,
            ui.id().with(("mat_body", nid)),
            Sense::click_and_drag(),
        );
        if !pin_captured && state.dragging_pin.is_none() {
            if body_resp.clicked() || body_resp.drag_started() {
                state.selection = if matches!(node.kind, MatNodeKind::MasterOutput) {
                    MatSelection::MaterialProps
                } else {
                    MatSelection::Node(nid)
                };
                state.node_menu = None;
            }
            if body_resp.dragged_by(egui::PointerButton::Primary) {
                node.position[0] += body_resp.drag_delta().x / zoom;
                node.position[1] += body_resp.drag_delta().y / zoom;
            }
            if body_resp.drag_stopped() && state.snap_to_grid {
                node.position[0] = (node.position[0] / 16.0).round() * 16.0;
                node.position[1] = (node.position[1] / 16.0).round() * 16.0;
            }
        }
    }

    // 5. DRAGGED PIN RELEASE -> CONNECT OR OPEN FLOATING UE5 NODE MENU!
    if ui.input(|i| i.pointer.primary_released()) {
        if let Some(dp) = state.dragging_pin.take() {
            if let Some(drop_pos) = pointer_pos {
                let hit_r = 22.0 * zoom;
                let mut connected = false;
                if dp.is_output {
                    if let Some(((tid, tpin), _)) = in_pin_pos
                        .iter()
                        .filter(|((tid, _), (ppos, pt))| {
                            *tid != dp.node_id
                                && mat_pins_compatible(dp.pin_type, *pt)
                                && ppos.distance(drop_pos) <= hit_r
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
                } else if let Some(((fid, fpin), _)) = out_pin_pos
                    .iter()
                    .filter(|((fid, _), (ppos, pt))| {
                        *fid != dp.node_id
                            && mat_pins_compatible(*pt, dp.pin_type)
                            && ppos.distance(drop_pos) <= hit_r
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

                if !connected && canvas_rect.contains(drop_pos) {
                    state.menu_search.clear();
                    state.node_menu = Some(MatNodeMenu {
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
        graph.connect(fnid, &fpin, tnid, &tpin);
        graph_changed = true;
    }
    if let Some((nid, pin)) = disconnect_req {
        graph.disconnect_pin(nid, &pin);
        graph_changed = true;
    }

    // 6. FLOATING SEARCHABLE UE5 MATERIAL EXPRESSION MENU (animated fade-in!)
    let (menu_t, menu_frame) = crate::ue5_panels::animate_window_open(
        ui.ctx(),
        "mat_node_action_menu",
        state.node_menu.is_some(),
    );
    if let Some(mut menu) = state.node_menu.clone() {
        let scr = ui.ctx().screen_rect();
        let mw = 255.0;
        let mh = 310.0;
        let cx = menu.screen_pos.x.clamp(
            scr.left() + 8.0,
            (scr.right() - mw - 8.0).max(scr.left() + 8.0),
        );
        let cy = menu.screen_pos.y.clamp(
            scr.top() + 8.0,
            (scr.bottom() - mh - 8.0).max(scr.top() + 8.0),
        );
        let mut close_menu = false;

        egui::Area::new(egui::Id::new("ue5_mat_floating_node_menu"))
            .fixed_pos(Pos2::new(cx, cy + (1.0 - menu_t) * 10.0))
            .order(egui::Order::Foreground)
            .show(ui.ctx(), |ui| {
                menu_frame.show(ui, |ui| {
                    ui.multiply_opacity(menu_t);
                    ui.set_width(mw);
                    ui.horizontal(|ui| {
                        ui.colored_label(
                            theme::UE5_ASSET_MAT,
                            egui::RichText::new("Material Expressions")
                                .strong()
                                .size(12.0),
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
                            mat_pin_color(fp.pin_type),
                            egui::RichText::new(format!(
                                "Auto-connect from {} ({:?})",
                                fp.pin_name, fp.pin_type
                            ))
                            .small(),
                        );
                    }
                    let sr = ui.add_sized(
                        [mw - 8.0, 22.0],
                        egui::TextEdit::singleline(&mut state.menu_search)
                            .hint_text("Search (Lerp, Fresnel, Param, Time...)"),
                    );
                    if menu.just_opened {
                        sr.request_focus();
                        menu.just_opened = false;
                    }
                    ui.separator();

                    let q = state.menu_search.trim().to_lowercase();
                    let matches_filter = |kind: &MatNodeKind| -> bool {
                        if !menu.context_sensitive {
                            return true;
                        }
                        let Some(ref fp) = menu.from_pin else {
                            return true;
                        };
                        let (ins, outs) = kind.pins();
                        if fp.is_output {
                            ins.iter()
                                .any(|p| mat_pins_compatible(fp.pin_type, p.pin_type))
                        } else {
                            outs.iter()
                                .any(|p| mat_pins_compatible(p.pin_type, fp.pin_type))
                        }
                    };

                    egui::ScrollArea::vertical()
                        .max_height(225.0)
                        .show(ui, |ui| {
                            if q.is_empty() || "comment".contains(&q) {
                                if ui
                                    .selectable_label(false, "💬 [Comment] Add Comment Box Here")
                                    .clicked()
                                {
                                    let cid = graph.add_comment(
                                        "Material Comment",
                                        menu.graph_pos,
                                        [280.0, 160.0],
                                        [46, 118, 82],
                                    );
                                    state.selection = MatSelection::Comment(cid);
                                    close_menu = true;
                                }
                                ui.separator();
                            }

                            let catalog = build_mat_node_catalog();
                            let mut cats: Vec<&str> = Vec::new();
                            for (c, _, _) in &catalog {
                                if !cats.contains(c) {
                                    cats.push(c);
                                }
                            }
                            for cat in cats {
                                let items: Vec<(&str, MatNodeKind)> = catalog
                                    .iter()
                                    .filter(|(c, name, k)| {
                                        *c == cat
                                            && matches_filter(k)
                                            && (q.is_empty()
                                                || name.to_lowercase().contains(&q)
                                                || cat.to_lowercase().contains(&q))
                                    })
                                    .map(|(_, name, k)| (*name, k.clone()))
                                    .collect();
                                if items.is_empty() {
                                    continue;
                                }
                                egui::CollapsingHeader::new(cat)
                                    .default_open(
                                        !q.is_empty() || cat == "Parameters" || cat == "Math",
                                    )
                                    .show(ui, |ui| {
                                        for (name, kind) in items {
                                            if ui.selectable_label(false, name).clicked() {
                                                let nid =
                                                    graph.add_node(name, menu.graph_pos, kind);
                                                if let Some(ref fp) = menu.from_pin {
                                                    auto_connect_mat_pin(graph, fp, nid);
                                                }
                                                state.selection = MatSelection::Node(nid);
                                                graph_changed = true;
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

    graph_changed
}

pub(super) fn draw_material_details_panel(
    ui: &mut egui::Ui,
    m: &mut Material,
    state: &mut MaterialEditorState,
    time_secs: f32,
) {
    match state.selection.clone() {
        MatSelection::Node(nid) => {
            let mut del_node = false;
            let mut changed = false;
            if let Some(node) = m.graph.nodes.iter_mut().find(|n| n.id == nid) {
                ui.strong("Expression Node Details");
                ui.separator();
                ui.horizontal(|ui| {
                    ui.small("Title:");
                    ui.text_edit_singleline(&mut node.title);
                });
                ui.separator();
                match &mut node.kind {
                    MatNodeKind::ConstantScalar(v) => {
                        changed |= ui
                            .add(egui::Slider::new(v, 0.0..=8.0).text("Value"))
                            .changed();
                    }
                    MatNodeKind::Constant3Color(rgb) => {
                        ui.horizontal(|ui| {
                            ui.small("Color:");
                            changed |= ui.color_edit_button_rgb(rgb).changed();
                        });
                    }
                    MatNodeKind::ScalarParam { name, value } => {
                        ui.horizontal(|ui| {
                            ui.small("Param:");
                            if ui.text_edit_singleline(name).changed() {
                                node.title = name.clone();
                            }
                        });
                        changed |= ui
                            .add(egui::Slider::new(value, 0.0..=8.0).text("Default"))
                            .changed();
                    }
                    MatNodeKind::VectorParam { name, value } => {
                        ui.horizontal(|ui| {
                            ui.small("Param:");
                            if ui.text_edit_singleline(name).changed() {
                                node.title = name.clone();
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.small("Color:");
                            changed |= ui.color_edit_button_rgb(value).changed();
                        });
                    }
                    MatNodeKind::TextureSample { path, uv_tiling } => {
                        ui.small("Texture Path:");
                        changed |= ui.text_edit_singleline(path).changed();
                        changed |= ui
                            .add(
                                egui::DragValue::new(uv_tiling)
                                    .speed(0.1)
                                    .range(0.1..=32.0)
                                    .prefix("Tiling: "),
                            )
                            .changed();
                    }
                    MatNodeKind::Clamp { min, max } => {
                        changed |= ui
                            .add(egui::DragValue::new(min).speed(0.05).prefix("Min: "))
                            .changed();
                        changed |= ui
                            .add(egui::DragValue::new(max).speed(0.05).prefix("Max: "))
                            .changed();
                    }
                    MatNodeKind::Fresnel {
                        exponent,
                        base_reflect,
                    } => {
                        changed |= ui
                            .add(egui::Slider::new(exponent, 0.2..=10.0).text("Exponent"))
                            .changed();
                        changed |= ui
                            .add(egui::Slider::new(base_reflect, 0.0..=1.0).text("Base Reflect"))
                            .changed();
                    }
                    MatNodeKind::Desaturate { fraction } => {
                        changed |= ui
                            .add(egui::Slider::new(fraction, 0.0..=1.0).text("Fraction"))
                            .changed();
                    }
                    MatNodeKind::HueShift { degrees } => {
                        changed |= ui
                            .add(egui::Slider::new(degrees, -180.0..=180.0).text("Degrees"))
                            .changed();
                    }
                    MatNodeKind::Time { speed } => {
                        changed |= ui
                            .add(egui::Slider::new(speed, 0.0..=8.0).text("Speed"))
                            .changed();
                    }
                    MatNodeKind::Noise { scale } | MatNodeKind::CheckerPattern { scale } => {
                        changed |= ui
                            .add(egui::Slider::new(scale, 1.0..=32.0).text("Scale"))
                            .changed();
                    }
                    MatNodeKind::TexCoord { u_tiling, v_tiling } => {
                        changed |= ui
                            .add(egui::DragValue::new(u_tiling).speed(0.1).prefix("U: "))
                            .changed();
                        changed |= ui
                            .add(egui::DragValue::new(v_tiling).speed(0.1).prefix("V: "))
                            .changed();
                    }
                    MatNodeKind::Panner { speed_u, speed_v } => {
                        changed |= ui
                            .add(
                                egui::DragValue::new(speed_u)
                                    .speed(0.05)
                                    .prefix("Speed U: "),
                            )
                            .changed();
                        changed |= ui
                            .add(
                                egui::DragValue::new(speed_v)
                                    .speed(0.05)
                                    .prefix("Speed V: "),
                            )
                            .changed();
                    }
                    MatNodeKind::Constant2Vector(rg) => {
                        changed |= ui
                            .add(egui::DragValue::new(&mut rg[0]).speed(0.05).prefix("R/U: "))
                            .changed();
                        changed |= ui
                            .add(egui::DragValue::new(&mut rg[1]).speed(0.05).prefix("G/V: "))
                            .changed();
                    }
                    MatNodeKind::Constant4Vector(rgba) => {
                        changed |= ui.color_edit_button_rgba_unmultiplied(rgba).changed();
                        changed |= ui
                            .add(egui::Slider::new(&mut rgba[3], 0.0..=1.0).text("Alpha"))
                            .changed();
                    }
                    MatNodeKind::StaticSwitchParam { name, value } => {
                        ui.small("Parameter Name:");
                        ui.text_edit_singleline(name);
                        changed |= ui.checkbox(value, "Default Value (True / False)").changed();
                    }
                    MatNodeKind::SmoothStep { min, max } => {
                        changed |= ui
                            .add(egui::DragValue::new(min).speed(0.02).prefix("Min: "))
                            .changed();
                        changed |= ui
                            .add(egui::DragValue::new(max).speed(0.02).prefix("Max: "))
                            .changed();
                    }
                    MatNodeKind::ComponentMask { r, g, b } => {
                        changed |= ui.checkbox(r, "R (Red)").changed();
                        changed |= ui.checkbox(g, "G (Green)").changed();
                        changed |= ui.checkbox(b, "B (Blue)").changed();
                    }
                    MatNodeKind::Rotator {
                        speed,
                        center_u,
                        center_v,
                    } => {
                        changed |= ui
                            .add(egui::Slider::new(speed, -8.0..=8.0).text("Speed"))
                            .changed();
                        changed |= ui
                            .add(
                                egui::DragValue::new(center_u)
                                    .speed(0.02)
                                    .prefix("Center U: "),
                            )
                            .changed();
                        changed |= ui
                            .add(
                                egui::DragValue::new(center_v)
                                    .speed(0.02)
                                    .prefix("Center V: "),
                            )
                            .changed();
                    }
                    MatNodeKind::FlattenNormal { flatness } => {
                        changed |= ui
                            .add(egui::Slider::new(flatness, 0.0..=1.0).text("Flatness"))
                            .changed();
                    }
                    MatNodeKind::BlackBody { temperature_k } => {
                        changed |= ui
                            .add(
                                egui::Slider::new(temperature_k, 1000.0..=12000.0).text("Temp (K)"),
                            )
                            .changed();
                    }
                    MatNodeKind::VoronoiNoise { scale } => {
                        changed |= ui
                            .add(egui::Slider::new(scale, 1.0..=32.0).text("Cell Scale"))
                            .changed();
                    }
                    _ => {
                        ui.small("Wire inputs from other expression nodes to compute live output.");
                    }
                }
                ui.separator();
                if ui.button("Delete Node (Del)").clicked() {
                    del_node = true;
                }
            }
            if del_node {
                m.graph.nodes.retain(|n| n.id != nid);
                m.graph
                    .links
                    .retain(|l| l.from_node != nid && l.to_node != nid);
                state.selection = MatSelection::MaterialProps;
                changed = true;
            }
            if changed {
                m.evaluate_graph(time_secs);
            }
        }
        MatSelection::Comment(cid) => {
            let mut del_c = false;
            if let Some(c) = m.graph.comments.iter_mut().find(|c| c.id == cid) {
                ui.strong("Comment Box");
                ui.separator();
                ui.small("Title:");
                ui.text_edit_singleline(&mut c.title);
                ui.horizontal_wrapped(|ui| {
                    for (lbl, rgb) in [
                        ("Green", [46, 118, 82]),
                        ("Blue", [48, 102, 168]),
                        ("Gold", [175, 132, 38]),
                        ("Purple", [122, 68, 162]),
                        ("Slate", [86, 94, 108]),
                    ] {
                        if ui
                            .add(
                                egui::Button::new(lbl)
                                    .fill(Color32::from_rgb(rgb[0], rgb[1], rgb[2])),
                            )
                            .clicked()
                        {
                            c.color = rgb;
                        }
                    }
                });
                ui.separator();
                if ui.button("Delete Comment (Del)").clicked() {
                    del_c = true;
                }
            }
            if del_c {
                m.graph.comments.retain(|c| c.id != cid);
                state.selection = MatSelection::MaterialProps;
            }
        }
        MatSelection::MaterialProps => {
            ui.strong(&m.name);
            if let Some(ref p) = m.parent_material {
                ui.colored_label(theme::UE5_ACCENT, format!("Material Instance of: {}", p));
            }
            ui.add_space(3.0);

            // Exposed Graph Parameters (UE5 Material Instance Parameter Overrides!)
            let mut param_changed = false;
            egui::CollapsingHeader::new("Exposed Parameters")
                .default_open(true)
                .show(ui, |ui| {
                    let mut any = false;
                    for node in &mut m.graph.nodes {
                        match &mut node.kind {
                            MatNodeKind::VectorParam { name, value } => {
                                any = true;
                                ui.horizontal(|ui| {
                                    ui.small(name.as_str());
                                    param_changed |= ui.color_edit_button_rgb(value).changed();
                                });
                            }
                            MatNodeKind::ScalarParam { name, value } => {
                                any = true;
                                param_changed |= ui
                                    .add(egui::Slider::new(value, 0.0..=4.0).text(name.as_str()))
                                    .changed();
                            }
                            MatNodeKind::StaticSwitchParam { name, value } => {
                                any = true;
                                param_changed |= ui.checkbox(value, name.as_str()).changed();
                            }
                            _ => {}
                        }
                    }
                    if !any {
                        ui.small(
                            "Add ScalarParam / VectorParam nodes in graph to expose parameters.",
                        );
                    }
                });
            if param_changed {
                m.evaluate_graph(time_secs);
            }

            egui::CollapsingHeader::new("Material Properties (UE5)")
                .default_open(true)
                .show(ui, |ui| {
                    egui::ComboBox::from_label("Blend Mode")
                        .selected_text(format!("{:?}", m.blend_mode))
                        .show_ui(ui, |ui| {
                            for bm in [
                                MaterialBlendMode::Opaque,
                                MaterialBlendMode::Masked,
                                MaterialBlendMode::Translucent,
                                MaterialBlendMode::Additive,
                            ] {
                                ui.selectable_value(&mut m.blend_mode, bm, format!("{:?}", bm));
                            }
                        });
                    egui::ComboBox::from_label("Shading Model")
                        .selected_text(format!("{:?}", m.shading_model))
                        .show_ui(ui, |ui| {
                            for sm in [
                                MaterialShadingModel::DefaultLit,
                                MaterialShadingModel::Unlit,
                                MaterialShadingModel::Subsurface,
                                MaterialShadingModel::ClearCoat,
                                MaterialShadingModel::TwoSidedFoliage,
                                MaterialShadingModel::StylizedAnime,
                                MaterialShadingModel::SkyDome,
                            ] {
                                ui.selectable_value(&mut m.shading_model, sm, format!("{:?}", sm));
                            }
                        });
                    ui.checkbox(&mut m.double_sided, "Two-Sided");
                    ui.checkbox(&mut m.retro_nearest_filter, "Filtro texture Nearest");
                });

            egui::CollapsingHeader::new("PBR Direct Values")
                .default_open(true)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.small("Base Color:");
                        ui.color_edit_button_rgba_unmultiplied(&mut m.base_color);
                    });
                    ui.add(egui::Slider::new(&mut m.metallic, 0.0..=1.0).text("Metallic"));
                    ui.add(egui::Slider::new(&mut m.roughness, 0.04..=1.0).text("Roughness"));
                    ui.add(egui::Slider::new(&mut m.opacity, 0.05..=1.0).text("Opacity"));
                    ui.add(egui::Slider::new(&mut m.ambient_occlusion, 0.0..=1.0).text("AO"));
                    ui.add(
                        egui::Slider::new(&mut m.pbr_ext.normal_scale, 0.0..=2.5)
                            .text("Normal Strength"),
                    );
                    ui.add(
                        egui::Slider::new(&mut m.pbr_ext.occlusion_strength, 0.0..=1.5)
                            .text("AO Strength"),
                    );
                    ui.separator();
                    ui.small("UV Transform (Tiling / Offset / Rotation)");
                    ui.add(
                        egui::Slider::new(&mut m.pbr_ext.uv_scale[0], 0.05..=16.0)
                            .text("UV Tiling X"),
                    );
                    ui.add(
                        egui::Slider::new(&mut m.pbr_ext.uv_scale[1], 0.05..=16.0)
                            .text("UV Tiling Y"),
                    );
                    ui.add(
                        egui::Slider::new(&mut m.pbr_ext.uv_offset[0], -4.0..=4.0)
                            .text("UV Offset X"),
                    );
                    ui.add(
                        egui::Slider::new(&mut m.pbr_ext.uv_offset[1], -4.0..=4.0)
                            .text("UV Offset Y"),
                    );
                    ui.add(
                        egui::Slider::new(&mut m.pbr_ext.uv_rotation, -3.1416..=3.1416)
                            .text("UV Rotation"),
                    );
                    ui.separator();
                    ui.small(format!(
                        "Albedo: {}",
                        m.albedo_texture.as_deref().unwrap_or("(none)")
                    ));
                    ui.small(format!(
                        "Normal: {}",
                        m.normal_texture.as_deref().unwrap_or("(none)")
                    ));
                    ui.small(format!(
                        "ORM: {}",
                        m.metallic_roughness_texture.as_deref().unwrap_or("(none)")
                    ));
                    if ui.button("Reset PBR / UV Defaults").clicked() {
                        m.base_color = [1.0, 1.0, 1.0, 1.0];
                        m.pbr_ext.normal_scale = 1.0;
                        m.pbr_ext.occlusion_strength = 1.0;
                        m.pbr_ext.uv_scale = [1.0, 1.0];
                        m.pbr_ext.uv_offset = [0.0, 0.0];
                        m.pbr_ext.uv_rotation = 0.0;
                    }
                    ui.horizontal(|ui| {
                        ui.small("Emissive:");
                        ui.color_edit_button_rgb(&mut m.emissive);
                    });
                    ui.add(
                        egui::Slider::new(&mut m.emissive_strength, 0.0..=8.0).text("Emissive Str"),
                    );
                });

            egui::CollapsingHeader::new("Physical Surface (Beyond PBR)")
                .default_open(true)
                .show(ui, |ui| {
                    let mut selected_surface = m.physical.surface_type;
                    egui::ComboBox::from_label("Physical Surface Type")
                        .selected_text(format!("{:?}", selected_surface))
                        .show_ui(ui, |ui| {
                            for surface in PhysicalSurfaceType::ALL {
                                ui.selectable_value(
                                    &mut selected_surface,
                                    surface,
                                    format!("{:?}", surface),
                                );
                            }
                        });
                    if selected_surface != m.physical.surface_type {
                        let preset = Material::preset(m.name.clone(), selected_surface);
                        m.physical = preset.physical;
                        m.structural = preset.structural;
                        if selected_surface == PhysicalSurfaceType::Water {
                            m.blend_mode = MaterialBlendMode::Translucent;
                        }
                    }
                    ui.add(egui::Slider::new(&mut m.physical.wetness, 0.0..=1.0).text("Wetness"));
                    ui.add(
                        egui::Slider::new(&mut m.physical.density_kg_m3, 50.0..=12000.0)
                            .text("Density kg/m3"),
                    );
                    ui.add(
                        egui::Slider::new(&mut m.physical.friction, 0.05..=1.5).text("Friction"),
                    );
                    ui.add(
                        egui::Slider::new(&mut m.physical.restitution, 0.0..=0.98)
                            .text("Restitution"),
                    );
                    ui.add(
                        egui::Slider::new(&mut m.physical.flammability, 0.0..=1.0)
                            .text("Flammability"),
                    );
                    ui.add(
                        egui::Slider::new(&mut m.physical.conductivity, 0.0..=1.0)
                            .text("Conductivity"),
                    );
                    ui.horizontal(|ui| {
                        ui.small("Acoustic:");
                        ui.text_edit_singleline(&mut m.physical.acoustic_tag);
                    });
                    ui.separator();
                    ui.label("Structural Response (SI / gameplay approximation)");
                    ui.add(
                        egui::Slider::new(&mut m.structural.yield_strength_mpa, 0.0..=800.0)
                            .text("Yield MPa"),
                    );
                    ui.add(
                        egui::Slider::new(&mut m.structural.fracture_energy_j, 0.0..=10000.0)
                            .text("Fracture Energy J"),
                    );
                    ui.add(
                        egui::Slider::new(&mut m.structural.brittleness, 0.0..=1.0)
                            .text("Brittleness"),
                    );
                    ui.add(
                        egui::Slider::new(&mut m.structural.energy_absorption, 0.0..=1.0)
                            .text("Energy Absorption"),
                    );
                });

            egui::CollapsingHeader::new("Texture Maps")
                .default_open(false)
                .show(ui, |ui| {
                    let mut alb = m.albedo_texture.clone().unwrap_or_default();
                    ui.horizontal(|ui| {
                        ui.small("Albedo:");
                        if ui.text_edit_singleline(&mut alb).changed() {
                            m.albedo_texture = if alb.is_empty() { None } else { Some(alb) };
                        }
                    });
                    let mut nrm = m.normal_texture.clone().unwrap_or_default();
                    ui.horizontal(|ui| {
                        ui.small("Normal:");
                        if ui.text_edit_singleline(&mut nrm).changed() {
                            m.normal_texture = if nrm.is_empty() { None } else { Some(nrm) };
                        }
                    });
                });
        }
    }
}
