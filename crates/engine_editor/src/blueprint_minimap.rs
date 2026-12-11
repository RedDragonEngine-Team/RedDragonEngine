//! UE5 Blueprint Graph Minimap Overlay (`blueprint_minimap.rs`).

use crate::blueprint_editor::BpSelection;
use crate::blueprint_palette::node_header_color;
use crate::theme;
use egui::{Color32, Painter, Pos2, Rect, Rounding, Stroke, Vec2};
use engine_scripting::BlueprintGraph;

pub fn draw_blueprint_minimap(
    painter: &Painter,
    graph: &BlueprintGraph,
    selection: &BpSelection,
    canvas_rect: Rect,
    vp_graph_min: [f32; 2],
    vp_graph_max: [f32; 2],
) {
    if graph.nodes.is_empty() || canvas_rect.width() <= 260.0 || canvas_rect.height() <= 160.0 {
        return;
    }
    let mm_size = Vec2::new(150.0, 92.0);
    let mm_rect = Rect::from_min_size(
        Pos2::new(
            canvas_rect.right() - mm_size.x - 10.0,
            canvas_rect.bottom() - mm_size.y - 10.0,
        ),
        mm_size,
    );
    painter.rect_filled(
        mm_rect,
        Rounding::same(5.0),
        Color32::from_rgba_unmultiplied(14, 16, 21, 215),
    );
    painter.rect_stroke(
        mm_rect,
        Rounding::same(5.0),
        Stroke::new(1.0_f32, Color32::from_rgb(62, 70, 86)),
    );

    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for n in graph.nodes.values() {
        min_x = min_x.min(n.position[0]);
        min_y = min_y.min(n.position[1]);
        max_x = max_x.max(n.position[0] + 185.0);
        max_y = max_y.max(n.position[1] + 95.0);
    }
    let span_x = (max_x - min_x).max(400.0);
    let span_y = (max_y - min_y).max(250.0);
    let pad = 6.0;
    let s = ((mm_size.x - pad * 2.0) / span_x).min((mm_size.y - pad * 2.0) / span_y);

    for (&nid, n) in &graph.nodes {
        let rx = mm_rect.left() + pad + (n.position[0] - min_x) * s;
        let ry = mm_rect.top() + pad + (n.position[1] - min_y) * s;
        let rw = (185.0 * s).max(5.0);
        let rh = (70.0 * s).max(3.5);
        let col = if *selection == BpSelection::Node(nid) {
            Color32::YELLOW
        } else {
            node_header_color(&n.kind)
        };
        painter.rect_filled(
            Rect::from_min_size(Pos2::new(rx, ry), Vec2::new(rw, rh)),
            Rounding::same(1.5),
            col,
        );
    }

    let vx0 = (mm_rect.left() + pad + (vp_graph_min[0] - min_x) * s)
        .clamp(mm_rect.left(), mm_rect.right());
    let vy0 = (mm_rect.top() + pad + (vp_graph_min[1] - min_y) * s)
        .clamp(mm_rect.top(), mm_rect.bottom());
    let vx1 = (mm_rect.left() + pad + (vp_graph_max[0] - min_x) * s)
        .clamp(mm_rect.left(), mm_rect.right());
    let vy1 = (mm_rect.top() + pad + (vp_graph_max[1] - min_y) * s)
        .clamp(mm_rect.top(), mm_rect.bottom());
    if vx1 > vx0 + 2.0 && vy1 > vy0 + 2.0 {
        painter.rect_stroke(
            Rect::from_min_max(Pos2::new(vx0, vy0), Pos2::new(vx1, vy1)),
            Rounding::same(2.0),
            Stroke::new(1.0_f32, theme::UE5_ACCENT),
        );
    }
}
