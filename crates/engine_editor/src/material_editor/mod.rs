//! Full Unreal Engine 5-Style Interactive Node-Based Material Editor.
//!
//! Features:
//! - Interactive PBR Preview Viewport (Sphere, Cube, Cylinder, Plane) with drag-to-orbit light
//!   and real-time shader animation (`Time`, `Sine`, `Panner`).
//! - Drag any Pin -> release on empty canvas -> Floating Searchable UE5 Material Node Menu pops up
//!   at the cursor and auto-connects the newly created expression node!
//! - Full Node Dragging, Mouse Wheel Zoom, Grid Snap, UE5 Comment Boxes (`C` shortcut, moves enclosed nodes!),
//!   `Ctrl+D` Duplicate, `Del` Delete, and Material Instances (`MI_*`) with Exposed Parameter Overrides.

use crate::theme;
use egui::{Color32, Pos2, Rect, Rounding, Sense, Stroke, Vec2};
use engine_core::material::{
    MatNodeId as Uuid, MatNodeKind, MatPinType, Material, MaterialBlendMode, MaterialGraph,
    MaterialShadingModel, PhysicalSurfaceType,
};
use engine_core::world::EntityId;
use engine_core::EngineContext;
use std::path::Path;
mod canvas;
use canvas::{draw_material_details_panel, draw_material_graph_canvas};


#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreviewShape {
    Sphere,
    Cube,
    Cylinder,
    Plane,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MatSelection {
    MaterialProps,
    Node(Uuid),
    Comment(Uuid),
}

#[derive(Debug, Clone)]
pub struct DraggedMatPin {
    pub node_id: Uuid,
    pub pin_name: String,
    pub pin_type: MatPinType,
    pub is_output: bool,
}

#[derive(Debug, Clone)]
pub struct MatNodeMenu {
    pub screen_pos: Pos2,
    pub graph_pos: [f32; 2],
    pub from_pin: Option<DraggedMatPin>,
    pub context_sensitive: bool,
    pub just_opened: bool,
}

pub struct MaterialEditorState {
    pub active_material: String,
    pub search: String,
    pub preview_shape: PreviewShape,
    pub light_dir: Vec2,
    pub live_animation: bool,
    pub selection: MatSelection,
    pub dragging_pin: Option<DraggedMatPin>,
    pub node_menu: Option<MatNodeMenu>,
    pub pan_offset: Vec2,
    pub zoom: f32,
    pub snap_to_grid: bool,
    pub menu_search: String,
}

impl Default for MaterialEditorState {
    fn default() -> Self {
        Self {
            active_material: "metal".into(),
            search: String::new(),
            preview_shape: PreviewShape::Sphere,
            light_dir: Vec2::new(-0.32, -0.34),
            live_animation: true,
            selection: MatSelection::MaterialProps,
            dragging_pin: None,
            node_menu: None,
            pan_offset: Vec2::ZERO,
            zoom: 1.0,
            snap_to_grid: true,
            menu_search: String::new(),
        }
    }
}

fn rgba_to_color32(c: [f32; 4]) -> Color32 {
    Color32::from_rgba_unmultiplied(
        (c[0].clamp(0.0, 1.0) * 255.0) as u8,
        (c[1].clamp(0.0, 1.0) * 255.0) as u8,
        (c[2].clamp(0.0, 1.0) * 255.0) as u8,
        (c[3].clamp(0.0, 1.0) * 255.0) as u8,
    )
}

fn rgb_to_color32(c: [f32; 3]) -> Color32 {
    rgba_to_color32([c[0], c[1], c[2], 1.0])
}

pub(super) fn mat_pin_color(pt: MatPinType) -> Color32 {
    match pt {
        MatPinType::Scalar => Color32::from_rgb(76, 208, 108),
        MatPinType::Color => Color32::from_rgb(245, 202, 46),
        MatPinType::Uv => Color32::from_rgb(64, 196, 224),
        MatPinType::Any => Color32::from_rgb(122, 178, 248),
    }
}

pub(super) fn mat_pins_compatible(a: MatPinType, b: MatPinType) -> bool {
    if a == MatPinType::Uv || b == MatPinType::Uv {
        return a == MatPinType::Uv && b == MatPinType::Uv;
    }
    a == b || a == MatPinType::Any || b == MatPinType::Any || matches!((a, b), (MatPinType::Scalar, MatPinType::Color) | (MatPinType::Color, MatPinType::Scalar))
}

pub(super) fn mat_node_header_color(kind: &MatNodeKind) -> Color32 {
    match kind {
        MatNodeKind::MasterOutput => Color32::from_rgb(52, 118, 62),
        MatNodeKind::ConstantScalar(_) | MatNodeKind::Constant3Color(_) => Color32::from_rgb(48, 118, 96),
        MatNodeKind::ScalarParam { .. } | MatNodeKind::VectorParam { .. } => Color32::from_rgb(36, 134, 122),
        MatNodeKind::TextureSample { .. } => Color32::from_rgb(46, 92, 158),
        MatNodeKind::TexCoord { .. } | MatNodeKind::Panner { .. } => Color32::from_rgb(138, 68, 52),
        MatNodeKind::Time { .. } | MatNodeKind::Sine | MatNodeKind::Noise { .. } | MatNodeKind::CheckerPattern { .. } => {
            Color32::from_rgb(132, 74, 148)
        }
        MatNodeKind::Fresnel { .. } | MatNodeKind::Desaturate { .. } | MatNodeKind::HueShift { .. } => {
            Color32::from_rgb(148, 102, 42)
        }
        _ => Color32::from_rgb(72, 112, 74),
    }
}

pub(super) fn build_mat_node_catalog() -> Vec<(&'static str, &'static str, MatNodeKind)> {
    vec![
        // Parameters (Instance Overridable)
        ("Parameters", "Scalar Parameter (Float)", MatNodeKind::ScalarParam { name: "ScalarParam".into(), value: 0.5 }),
        ("Parameters", "Vector Parameter (Color RGB)", MatNodeKind::VectorParam { name: "ColorParam".into(), value: [0.85, 0.35, 0.2] }),
        ("Parameters", "Texture Sample (2D)", MatNodeKind::TextureSample { path: "textures/albedo.png".into(), uv_tiling: 1.0 }),
        // Constants
        ("Constants", "Constant (Scalar)", MatNodeKind::ConstantScalar(0.5)),
        ("Constants", "Constant3Vector (Color)", MatNodeKind::Constant3Color([0.3, 0.65, 0.95])),
        // Math
        ("Math", "Add (A + B)", MatNodeKind::Add),
        ("Math", "Subtract (A - B)", MatNodeKind::Subtract),
        ("Math", "Multiply (A * B)", MatNodeKind::Multiply),
        ("Math", "Divide (A / B)", MatNodeKind::Divide),
        ("Math", "Linear Interpolate (Lerp)", MatNodeKind::Lerp),
        ("Math", "OneMinus (1 - x)", MatNodeKind::OneMinus),
        ("Math", "Clamp (Min / Max)", MatNodeKind::Clamp { min: 0.0, max: 1.0 }),
        ("Math", "Power (Base ^ Exp)", MatNodeKind::Power),
        // Color & Utility
        ("Color & Utility", "Fresnel (Rim Glow)", MatNodeKind::Fresnel { exponent: 3.0, base_reflect: 0.04 }),
        ("Color & Utility", "Desaturate", MatNodeKind::Desaturate { fraction: 0.5 }),
        ("Color & Utility", "Hue Shift (Degrees)", MatNodeKind::HueShift { degrees: 90.0 }),
        // Procedural & Animated
        ("Procedural & Time", "Time (Animated)", MatNodeKind::Time { speed: 1.5 }),
        ("Procedural & Time", "Sine Wave (0..1)", MatNodeKind::Sine),
        ("Procedural & Time", "Procedural Noise", MatNodeKind::Noise { scale: 6.0 }),
        ("Procedural & Time", "Checker Pattern", MatNodeKind::CheckerPattern { scale: 8.0 }),
        ("Coordinates", "Texture Coordinate (UV)", MatNodeKind::TexCoord { u_tiling: 1.0, v_tiling: 1.0 }),
        ("Coordinates", "Panner (Scrolling UV)", MatNodeKind::Panner { speed_u: 0.25, speed_v: 0.0 }),
    ]
}

pub(super) fn auto_connect_mat_pin(graph: &mut MaterialGraph, from: &DraggedMatPin, new_node_id: Uuid) {
    let Some(kind) = graph.nodes.iter().find(|n| n.id == new_node_id).map(|n| n.kind.clone()) else {
        return;
    };
    let (in_pins, out_pins) = kind.pins();
    if from.is_output {
        if let Some(target_in) = in_pins.iter().find(|p| mat_pins_compatible(from.pin_type, p.pin_type)) {
            graph.connect(from.node_id, &from.pin_name, new_node_id, target_in.name);
        }
    } else if let Some(target_out) = out_pins.iter().find(|p| mat_pins_compatible(p.pin_type, from.pin_type)) {
        graph.connect(new_node_id, target_out.name, from.node_id, &from.pin_name);
    }
}

pub fn draw_material_editor(
    ui: &mut egui::Ui,
    state: &mut MaterialEditorState,
    selected_entity: Option<EntityId>,
    ctx: &EngineContext,
) {
    // Ensure active material exists & has its default UE5 node graph initialized
    {
        let mut lib = ctx.materials.write();
        if lib.get(&state.active_material).is_none() {
            if let Some(first) = lib.list().first().map(|m| m.name.clone()) {
                state.active_material = first;
            }
        }
        if let Some(m) = lib.get_mut(&state.active_material) {
            m.ensure_default_graph();
            if state.live_animation {
                let t = ui.input(|i| i.time) as f32;
                m.evaluate_graph(t);
            }
        }
    }

    // Keyboard shortcuts when not editing text
    if !ui.ctx().wants_keyboard_input() {
        if ui.input(|i| i.key_pressed(egui::Key::Delete)) {
            let mut lib = ctx.materials.write();
            if let Some(m) = lib.get_mut(&state.active_material) {
                match state.selection {
                    MatSelection::Node(nid) => {
                        let is_master = m
                            .graph
                            .nodes
                            .iter()
                            .any(|n| n.id == nid && matches!(n.kind, MatNodeKind::MasterOutput));
                        if !is_master {
                            m.graph.nodes.retain(|n| n.id != nid);
                            m.graph.links.retain(|l| l.from_node != nid && l.to_node != nid);
                            state.selection = MatSelection::MaterialProps;
                        }
                    }
                    MatSelection::Comment(cid) => {
                        m.graph.comments.retain(|c| c.id != cid);
                        state.selection = MatSelection::MaterialProps;
                    }
                    MatSelection::MaterialProps => {}
                }
            }
        }
        if ui.input(|i| i.key_pressed(egui::Key::C) && !i.modifiers.ctrl && !i.modifiers.alt) {
            let mut lib = ctx.materials.write();
            if let Some(m) = lib.get_mut(&state.active_material) {
                let sel_pos = match state.selection {
                    MatSelection::Node(nid) => m.graph.nodes.iter().find(|n| n.id == nid).map(|n| n.position),
                    _ => None,
                };
                let (pos, sz) = if let Some(p) = sel_pos {
                    ([p[0] - 20.0, p[1] - 38.0], [240.0, 145.0])
                } else {
                    ([40.0 - state.pan_offset.x / state.zoom, 30.0 - state.pan_offset.y / state.zoom], [290.0, 165.0])
                };
                let cid = m.graph.add_comment("Material Comment", pos, sz, [46, 118, 82]);
                state.selection = MatSelection::Comment(cid);
            }
        }
        if ui.input(|i| i.key_pressed(egui::Key::D) && i.modifiers.ctrl) {
            let mut lib = ctx.materials.write();
            if let Some(m) = lib.get_mut(&state.active_material) {
                if let MatSelection::Node(nid) = state.selection {
                    if let Some(orig) = m.graph.nodes.iter().find(|n| n.id == nid).cloned() {
                        if !matches!(orig.kind, MatNodeKind::MasterOutput) {
                            let new_id = m.graph.add_node(
                                orig.title,
                                [orig.position[0] + 28.0, orig.position[1] + 28.0],
                                orig.kind,
                            );
                            state.selection = MatSelection::Node(new_id);
                        }
                    }
                }
            }
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            state.dragging_pin = None;
            state.node_menu = None;
        }
    }

    // 1. TOP UE5 MATERIAL EDITOR TOOLBAR
    egui::Frame::none()
        .fill(theme::UE5_BG_DARK)
        .inner_margin(egui::Margin::symmetric(6.0, 4.0))
        .rounding(Rounding::same(4.0))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add(
                        egui::Button::new(egui::RichText::new("✓ Apply").color(Color32::WHITE).strong())
                            .fill(theme::UE5_ADD_GREEN),
                    )
                    .on_hover_text("Evaluate Material Graph and push live PBR properties")
                    .clicked()
                {
                    let t = ui.input(|i| i.time) as f32;
                    if let Some(m) = ctx.materials.write().get_mut(&state.active_material) {
                        m.evaluate_graph(t);
                        ctx.logger.info("Material", format!("Compiled & applied Material Graph '{}'", m.name));
                    }
                }

                if ui.button("+ New (M_)").clicked() {
                    let count = ctx.materials.read().list().len();
                    let name = format!("M_Custom_{}", count + 1);
                    let mut m = Material::preset(&name, PhysicalSurfaceType::Custom);
                    m.ensure_default_graph();
                    ctx.materials.write().insert(m);
                    state.active_material = name.clone();
                    state.selection = MatSelection::MaterialProps;
                    ctx.logger.info("Material", format!("Created new Master Material '{}'", name));
                }

                if ui
                    .button("+ Instance (MI_)")
                    .on_hover_text("Create a UE5 Material Instance inheriting this Material's Graph")
                    .clicked()
                {
                    let base = ctx.materials.read().get(&state.active_material).cloned();
                    if let Some(parent) = base {
                        let count = ctx.materials.read().list().len();
                        let inst_name = format!("MI_{}_{}", parent.name.trim_start_matches("M_"), count + 1);
                        let inst = parent.create_instance(&inst_name);
                        ctx.materials.write().insert(inst);
                        state.active_material = inst_name.clone();
                        state.selection = MatSelection::MaterialProps;
                        ctx.logger.info("Material", format!("Created Material Instance '{}' (Parent: '{}')", inst_name, parent.name));
                    }
                }

                if ui
                    .add(egui::Button::new("Assign to Actor").fill(theme::UE5_ACCENT))
                    .clicked()
                {
                    if let Some(eid) = selected_entity {
                        let mut w = ctx.world.write();
                        if let Some(e) = w.get_mut(eid) {
                            e.material = Some(state.active_material.clone());
                            let ename = e.name.clone();
                            // Also apply to composite children if any (e.g. Remy parts)
                            for child in w.entities.values_mut() {
                                if child.parent == Some(eid) {
                                    child.material = Some(state.active_material.clone());
                                }
                            }
                            ctx.logger.info("Material", format!("Assigned '{}' to '{}'", state.active_material, ename));
                        }
                    }
                }

                ui.menu_button("Preset", |ui| {
                    for st in [
                        PhysicalSurfaceType::Metal,
                        PhysicalSurfaceType::Iron,
                        PhysicalSurfaceType::Wood,
                        PhysicalSurfaceType::Plastic,
                        PhysicalSurfaceType::Glass,
                        PhysicalSurfaceType::Rock,
                        PhysicalSurfaceType::Rubber,
                        PhysicalSurfaceType::Fluid,
                        PhysicalSurfaceType::Paper,
                        PhysicalSurfaceType::Dirt,
                        PhysicalSurfaceType::Flesh,
                    ] {
                        if ui.button(format!("{:?}", st)).clicked() {
                            let mut preset = Material::preset(&state.active_material, st);
                            preset.name = state.active_material.clone();
                            preset.ensure_default_graph();
                            ctx.materials.write().insert(preset);
                            state.selection = MatSelection::MaterialProps;
                            ui.close_menu();
                        }
                    }
                });

                ui.separator();
                if ui.small_button("+ Comment (C)").clicked() {
                    if let Some(m) = ctx.materials.write().get_mut(&state.active_material) {
                        let cid = m.graph.add_comment(
                            "Comment",
                            [40.0 - state.pan_offset.x / state.zoom, 30.0 - state.pan_offset.y / state.zoom],
                            [280.0, 160.0],
                            [46, 118, 82],
                        );
                        state.selection = MatSelection::Comment(cid);
                    }
                }
                ui.checkbox(&mut state.snap_to_grid, "Snap");
                ui.checkbox(&mut state.live_animation, "Live");
                if ui.small_button(format!("{}%", (state.zoom * 100.0) as i32)).on_hover_text("Reset Zoom & Pan").clicked() {
                    state.zoom = 1.0;
                    state.pan_offset = Vec2::ZERO;
                }

                if ui.small_button("Save").on_hover_text("Save materials/<name>.mat.json").clicked() {
                    if let Some(m) = ctx.materials.read().get(&state.active_material).cloned() {
                        if let Ok(json_str) = serde_json::to_string_pretty(&m) {
                            let _ = std::fs::create_dir_all("materials");
                            let path = format!("materials/{}.mat.json", m.name);
                            let _ = std::fs::write(Path::new(&path), json_str);
                            ctx.logger.info("Material", format!("Saved {}", path));
                        }
                    }
                }
                if ui.small_button("Load").on_hover_text("Load materials/<name>.mat.json").clicked() {
                    let path = format!("materials/{}.mat.json", state.active_material);
                    if let Ok(text) = std::fs::read_to_string(Path::new(&path)) {
                        if let Ok(mut loaded) = serde_json::from_str::<Material>(&text) {
                            loaded.ensure_default_graph();
                            ctx.materials.write().insert(loaded);
                            ctx.logger.info("Material", format!("Loaded {}", path));
                        }
                    }
                }
            });
        });

    ui.add_space(4.0);
    let avail = ui.available_size();
    let body_h = (avail.y - 26.0).max(260.0);
    let left_w = (avail.x * 0.22).clamp(165.0, 215.0);
    let right_w = (avail.x * 0.27).clamp(200.0, 265.0);
    let center_w = (avail.x - left_w - right_w - 28.0).max(220.0);

    let mat_snapshot = ctx.materials.read().get(&state.active_material).cloned();

    ui.horizontal_top(|ui| {
        // 2. LEFT COLUMN: INTERACTIVE LIVE PBR PREVIEW + MATERIAL LIBRARY
        ui.allocate_ui_with_layout(
            Vec2::new(left_w, body_h),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                ui.set_max_width(left_w);
                ui.horizontal(|ui| {
                    ui.small("PREVIEW");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        for (lbl, shp) in [
                            ("▭", PreviewShape::Plane),
                            ("⬮", PreviewShape::Cylinder),
                            ("■", PreviewShape::Cube),
                            ("●", PreviewShape::Sphere),
                        ] {
                            let sel = state.preview_shape == shp;
                            if ui.selectable_label(sel, lbl).clicked() {
                                state.preview_shape = shp;
                            }
                        }
                    });
                });
                if let Some(m) = &mat_snapshot {
                    draw_interactive_pbr_preview(ui, m, state, Vec2::new(left_w - 6.0, 134.0));
                }
                ui.separator();
                ui.small("MATERIAL LIBRARY");
                ui.add_sized(
                    [left_w - 6.0, 20.0],
                    egui::TextEdit::singleline(&mut state.search).hint_text("Search M_ / MI_..."),
                );
                let q = state.search.trim().to_lowercase();
                let mats: Vec<(String, [f32; 4], bool)> = ctx
                    .materials
                    .read()
                    .list()
                    .into_iter()
                    .map(|m| (m.name.clone(), m.base_color, m.parent_material.is_some()))
                    .collect();

                let mut delete_mat: Option<String> = None;
                egui::ScrollArea::vertical()
                    .id_salt("mat_lib_scroll")
                    .max_height((body_h - 206.0).max(70.0))
                    .show(ui, |ui| {
                        for (mname, col, is_inst) in mats {
                            if !q.is_empty() && !mname.to_lowercase().contains(&q) {
                                continue;
                            }
                            ui.horizontal(|ui| {
                                ui.colored_label(rgba_to_color32(col), if is_inst { "◆" } else { "●" });
                                let sel = state.active_material == mname;
                                if ui.selectable_label(sel, &mname).clicked() {
                                    state.active_material = mname.clone();
                                    state.selection = MatSelection::MaterialProps;
                                    state.dragging_pin = None;
                                    state.node_menu = None;
                                }
                                if mname != "default" && mname != "metal" {
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if ui.small_button("x").clicked() {
                                            delete_mat = Some(mname.clone());
                                        }
                                    });
                                }
                            });
                        }
                    });
                if let Some(dm) = delete_mat {
                    ctx.materials.write().remove(&dm);
                    if state.active_material == dm {
                        state.active_material = "metal".into();
                    }
                }
            },
        );

        ui.separator();

        // 3. CENTER COLUMN: INTERACTIVE UE5 MATERIAL NODE GRAPH CANVAS
        ui.allocate_ui_with_layout(
            Vec2::new(center_w, body_h),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                ui.horizontal(|ui| {
                    ui.small("MATERIAL GRAPH");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.small("Drag Pin -> empty canvas for Node Menu | C = Comment");
                    });
                });
                let canvas_h = (body_h - 22.0).max(180.0);
                let mut lib = ctx.materials.write();
                if let Some(m) = lib.get_mut(&state.active_material) {
                    let time_secs = ui.input(|i| i.time) as f32;
                    let changed = draw_material_graph_canvas(ui, &mut m.graph, state, Vec2::new(center_w, canvas_h));
                    if changed {
                        m.evaluate_graph(time_secs);
                    }
                } else {
                    ui.small("Select a Material on the left.");
                }
            },
        );

        ui.separator();

        // 4. RIGHT COLUMN: CONTEXT-SENSITIVE UE5 MATERIAL DETAILS
        ui.allocate_ui_with_layout(
            Vec2::new(right_w, body_h),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                ui.set_max_width(right_w);
                ui.small("DETAILS");
                ui.separator();
                egui::ScrollArea::vertical().id_salt("mat_details_scroll").show(ui, |ui| {
                    let time_secs = ui.input(|i| i.time) as f32;
                    let mut lib = ctx.materials.write();
                    if let Some(m) = lib.get_mut(&state.active_material) {
                        draw_material_details_panel(ui, m, state, time_secs);
                    }
                });
            },
        );
    });

    // 5. BOTTOM STATS BAR
    ui.separator();
    if let Some(m) = ctx.materials.read().get(&state.active_material) {
        let param_count = m
            .graph
            .nodes
            .iter()
            .filter(|n| matches!(n.kind, MatNodeKind::ScalarParam { .. } | MatNodeKind::VectorParam { .. }))
            .count();
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(theme::UE5_ASSET_MAT, egui::RichText::new("Stats:").small().strong());
            ui.small(format!(
                "{} nodes | {} links | {} params | {:?} | {:?} | Eff.Rough {:.2} | Friction {:.2}",
                m.graph.nodes.len(),
                m.graph.links.len(),
                param_count,
                m.blend_mode,
                m.shading_model,
                m.effective_roughness(),
                m.effective_friction()
            ));
        });
    }
}

/// Interactive PBR preview supporting Sphere, Cube, Cylinder & Plane with drag-to-orbit lighting!
fn draw_interactive_pbr_preview(
    ui: &mut egui::Ui,
    m: &Material,
    state: &mut MaterialEditorState,
    size: Vec2,
) {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::drag());
    if resp.dragged() {
        state.light_dir.x = (state.light_dir.x + resp.drag_delta().x * 0.012).clamp(-0.6, 0.6);
        state.light_dir.y = (state.light_dir.y + resp.drag_delta().y * 0.012).clamp(-0.6, 0.6);
    }

    let p = ui.painter_at(rect);
    p.rect_filled(rect, 6.0, theme::UE5_BG_DARKEST);

    // Checkerboard backdrop for Translucent / Masked materials
    if m.opacity < 0.98 || m.blend_mode != MaterialBlendMode::Opaque {
        let tile = 10.0;
        let mut y = rect.top();
        let mut ry = 0;
        while y < rect.bottom() {
            let mut x = rect.left();
            let mut rx = 0;
            while x < rect.right() {
                if (rx + ry) % 2 == 0 {
                    let tr = Rect::from_min_size(Pos2::new(x, y), Vec2::splat(tile)).intersect(rect);
                    p.rect_filled(tr, 0.0, Color32::from_rgb(36, 39, 46));
                }
                x += tile;
                rx += 1;
            }
            y += tile;
            ry += 1;
        }
    }
    p.rect_stroke(rect, 6.0, Stroke::new(1.0_f32, theme::UE5_BORDER));

    let center = rect.center();
    let rad = (size.x.min(size.y) * 0.39).max(26.0);
    let l_off = Vec2::new(state.light_dir.x * rad, state.light_dir.y * rad);

    // Emissive Bloom Halo
    if m.emissive_strength > 0.05 {
        let glow_alpha = (m.emissive_strength * 38.0).clamp(22.0, 155.0) as u8;
        let glow_col = Color32::from_rgba_unmultiplied(
            (m.emissive[0] * 255.0) as u8,
            (m.emissive[1] * 255.0) as u8,
            (m.emissive[2] * 255.0) as u8,
            glow_alpha,
        );
        p.circle_filled(center, rad + 10.0, glow_col);
    }

    let base = rgba_to_color32([m.base_color[0], m.base_color[1], m.base_color[2], m.opacity]);
    let dark = Color32::from_rgba_unmultiplied(
        (m.base_color[0] * 68.0 * m.ambient_occlusion) as u8,
        (m.base_color[1] * 68.0 * m.ambient_occlusion) as u8,
        (m.base_color[2] * 68.0 * m.ambient_occlusion) as u8,
        (m.opacity * 255.0) as u8,
    );
    let eff_r = m.effective_roughness();
    let spec_rad = (rad * (0.14 + eff_r * 0.34)).max(5.0);
    let spec_alpha = ((1.0 - eff_r * 0.72) * (120.0 + m.metallic * 115.0)).clamp(35.0, 240.0) as u8;
    let spec_col = Color32::from_rgba_unmultiplied(255, 255, 255, spec_alpha);

    match state.preview_shape {
        PreviewShape::Sphere => {
            p.circle_filled(center, rad, dark);
            p.circle_filled(center + l_off * 0.35, rad * 0.86, base);
            p.circle_filled(center + l_off, spec_rad, spec_col);
            // Fresnel / ClearCoat rim
            let rim_a = if m.shading_model == MaterialShadingModel::ClearCoat || m.physical.wetness > 0.3 {
                95
            } else {
                40
            };
            p.circle_stroke(center, rad, Stroke::new(1.5_f32, Color32::from_rgba_unmultiplied(255, 255, 255, rim_a)));
        }
        PreviewShape::Cube => {
            let r = Rect::from_center_size(center, Vec2::splat(rad * 1.65));
            p.rect_filled(r, 4.0, dark);
            let lit = Rect::from_center_size(center + l_off * 0.25, Vec2::splat(rad * 1.42));
            p.rect_filled(lit, 3.0, base);
            p.circle_filled(center + l_off * 0.75, spec_rad * 0.85, spec_col);
            p.rect_stroke(r, 4.0, Stroke::new(1.2_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 55)));
        }
        PreviewShape::Cylinder => {
            let r = Rect::from_center_size(center, Vec2::new(rad * 1.35, rad * 1.75));
            p.rect_filled(r, 12.0, dark);
            let strip = Rect::from_center_size(center + Vec2::new(l_off.x * 0.4, 0.0), Vec2::new(rad * 0.82, rad * 1.68));
            p.rect_filled(strip, 8.0, base);
            let hl = Rect::from_center_size(center + Vec2::new(l_off.x * 0.7, 0.0), Vec2::new(spec_rad * 0.7, rad * 1.55));
            p.rect_filled(hl, 4.0, spec_col);
            p.rect_stroke(r, 12.0, Stroke::new(1.2_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 55)));
        }
        PreviewShape::Plane => {
            let r = Rect::from_center_size(center, Vec2::new(rad * 1.85, rad * 1.45));
            p.rect_filled(r, 2.0, base);
            p.circle_filled(center + l_off * 0.7, spec_rad, spec_col);
            p.rect_stroke(r, 2.0, Stroke::new(1.2_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 60)));
        }
    }
    p.text(
        rect.left_bottom() + Vec2::new(6.0, -5.0),
        egui::Align2::LEFT_BOTTOM,
        "Drag to orbit light",
        egui::FontId::proportional(9.0),
        Color32::from_rgba_unmultiplied(185, 192, 204, 150),
    );
}

