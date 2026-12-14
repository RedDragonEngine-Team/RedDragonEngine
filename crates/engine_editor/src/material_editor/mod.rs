//! Full Unreal Engine 5-Style Interactive Node-Based Material Editor (`material_editor/mod.rs`).
//!
//! Authentic UE5 Layout:
//! - Top UE5 Toolbar: Save, Apply, Material Switcher, New Master (`M_`), New Instance (`MI_`), Assign to Actor, Presets, Live Preview, Snap, Auto-Layout
//! - Left Column  : `Viewport` (Interactive PBR Sphere/Cube/Cylinder/Plane) stacked above `Details`
//! - Center Column: Interactive Material Graph Canvas (45+ UE5 Expressions + 1-key UE5 hotkeys `1/2/3/4/A/M/L/T/U/S/V/P/O/C`) + bottom `Stats` panel
//! - Right Column : Searchable categorized UE5 `Palette` (click to spawn any expression node with Italian hover tooltips)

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
mod palette;

use canvas::{draw_material_details_panel, draw_material_graph_canvas};
use palette::{build_mat_node_catalog, draw_material_palette_panel, mat_node_header_color};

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
    pub palette_search: String,
    pub material_search: String,
}

impl Default for MaterialEditorState {
    fn default() -> Self {
        Self {
            active_material: "metal".into(),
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
            palette_search: String::new(),
            material_search: String::new(),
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
    a == b
        || a == MatPinType::Any
        || b == MatPinType::Any
        || matches!(
            (a, b),
            (MatPinType::Scalar, MatPinType::Color) | (MatPinType::Color, MatPinType::Scalar)
        )
}

pub(super) fn auto_connect_mat_pin(
    graph: &mut MaterialGraph,
    from: &DraggedMatPin,
    new_node_id: Uuid,
) {
    let Some(kind) = graph
        .nodes
        .iter()
        .find(|n| n.id == new_node_id)
        .map(|n| n.kind.clone())
    else {
        return;
    };
    let (in_pins, out_pins) = kind.pins();
    if from.is_output {
        if let Some(target_in) = in_pins
            .iter()
            .find(|p| mat_pins_compatible(from.pin_type, p.pin_type))
        {
            graph.connect(from.node_id, &from.pin_name, new_node_id, target_in.name);
        }
    } else if let Some(target_out) = out_pins
        .iter()
        .find(|p| mat_pins_compatible(p.pin_type, from.pin_type))
    {
        graph.connect(new_node_id, target_out.name, from.node_id, &from.pin_name);
    }
}

fn draw_ue5_tab_header(ui: &mut egui::Ui, title: &str) {
    egui::Frame::none()
        .fill(Color32::from_rgb(32, 35, 42))
        .inner_margin(egui::Margin::symmetric(8.0, 4.0))
        .rounding(Rounding {
            nw: 4.0,
            ne: 4.0,
            sw: 0.0,
            se: 0.0,
        })
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(title)
                        .small()
                        .strong()
                        .color(Color32::from_rgb(228, 232, 240)),
                );
            });
        });
}

fn spawn_mat_node_centered(
    m: &mut Material,
    state: &mut MaterialEditorState,
    title: String,
    kind: MatNodeKind,
) {
    let n = m.graph.nodes.len() as f32;
    let pos = [
        (120.0 - state.pan_offset.x) / state.zoom + (n * 22.0) % 180.0,
        (80.0 - state.pan_offset.y) / state.zoom + (n * 18.0) % 140.0,
    ];
    let nid = m.graph.add_node(title, pos, kind);
    state.selection = MatSelection::Node(nid);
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

    // Authentic UE5 Material Editor Keyboard Shortcuts (when not typing in a text field)
    if !ui.ctx().wants_keyboard_input() {
        let hotkey_spawn: Option<(&str, MatNodeKind)> = ui.input(|i| {
            if i.modifiers.ctrl || i.modifiers.alt {
                return None;
            }
            if i.key_pressed(egui::Key::Num1) {
                Some(("Constant", MatNodeKind::ConstantScalar(0.5)))
            } else if i.key_pressed(egui::Key::Num2) {
                Some(("Constant2Vector", MatNodeKind::Constant2Vector([0.5, 0.5])))
            } else if i.key_pressed(egui::Key::Num3) {
                Some((
                    "Constant3Vector",
                    MatNodeKind::Constant3Color([0.3, 0.65, 0.95]),
                ))
            } else if i.key_pressed(egui::Key::Num4) {
                Some((
                    "Constant4Vector",
                    MatNodeKind::Constant4Vector([1.0, 1.0, 1.0, 1.0]),
                ))
            } else if i.key_pressed(egui::Key::A) {
                Some(("Add", MatNodeKind::Add))
            } else if i.key_pressed(egui::Key::M) {
                Some(("Multiply", MatNodeKind::Multiply))
            } else if i.key_pressed(egui::Key::L) {
                Some(("Lerp", MatNodeKind::Lerp))
            } else if i.key_pressed(egui::Key::T) {
                Some((
                    "TextureSample",
                    MatNodeKind::TextureSample {
                        path: "textures/albedo.png".into(),
                        uv_tiling: 1.0,
                    },
                ))
            } else if i.key_pressed(egui::Key::U) {
                Some((
                    "TexCoord",
                    MatNodeKind::TexCoord {
                        u_tiling: 1.0,
                        v_tiling: 1.0,
                    },
                ))
            } else if i.key_pressed(egui::Key::S) {
                Some((
                    "ScalarParam",
                    MatNodeKind::ScalarParam {
                        name: "ScalarParam".into(),
                        value: 0.5,
                    },
                ))
            } else if i.key_pressed(egui::Key::V) {
                Some((
                    "VectorParam",
                    MatNodeKind::VectorParam {
                        name: "ColorParam".into(),
                        value: [0.85, 0.35, 0.2],
                    },
                ))
            } else if i.key_pressed(egui::Key::P) {
                Some((
                    "Panner",
                    MatNodeKind::Panner {
                        speed_u: 0.25,
                        speed_v: 0.0,
                    },
                ))
            } else if i.key_pressed(egui::Key::O) {
                Some(("OneMinus", MatNodeKind::OneMinus))
            } else {
                None
            }
        });
        if let Some((title, kind)) = hotkey_spawn {
            if let Some(m) = ctx.materials.write().get_mut(&state.active_material) {
                spawn_mat_node_centered(m, state, title.into(), kind);
            }
        }
        if ui.input(|i| i.key_pressed(egui::Key::Delete)) {
            let mut lib = ctx.materials.write();
            if let Some(m) = lib.get_mut(&state.active_material) {
                match state.selection {
                    MatSelection::Node(nid) => {
                        let is_master =
                            m.graph.nodes.iter().any(|n| {
                                n.id == nid && matches!(n.kind, MatNodeKind::MasterOutput)
                            });
                        if !is_master {
                            m.graph.nodes.retain(|n| n.id != nid);
                            m.graph
                                .links
                                .retain(|l| l.from_node != nid && l.to_node != nid);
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
                    MatSelection::Node(nid) => m
                        .graph
                        .nodes
                        .iter()
                        .find(|n| n.id == nid)
                        .map(|n| n.position),
                    _ => None,
                };
                let (pos, sz) = if let Some(p) = sel_pos {
                    ([p[0] - 20.0, p[1] - 38.0], [240.0, 145.0])
                } else {
                    (
                        [
                            40.0 - state.pan_offset.x / state.zoom,
                            30.0 - state.pan_offset.y / state.zoom,
                        ],
                        [290.0, 165.0],
                    )
                };
                let cid = m
                    .graph
                    .add_comment("Material Comment", pos, sz, [46, 118, 82]);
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
        .fill(Color32::from_rgb(24, 26, 31))
        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(42, 46, 54)))
        .inner_margin(egui::Margin::symmetric(8.0, 5.0))
        .rounding(Rounding::same(3.0))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui
                    .button("💾 Save")
                    .on_hover_text("Salva materials/<nome>.mat.json")
                    .clicked()
                {
                    if let Some(m) = ctx.materials.read().get(&state.active_material).cloned() {
                        if let Ok(json_str) = serde_json::to_string_pretty(&m) {
                            let _ = std::fs::create_dir_all("materials");
                            let path = format!("materials/{}.mat.json", m.name);
                            let _ = std::fs::write(Path::new(&path), json_str);
                            ctx.logger.info("Material", format!("Saved {}", path));
                        }
                    }
                }
                if ui
                    .add(
                        egui::Button::new(
                            egui::RichText::new("✓ Apply")
                                .color(Color32::WHITE)
                                .strong(),
                        )
                        .fill(Color32::from_rgb(40, 142, 76)),
                    )
                    .on_hover_text("Compila e applica il Material Graph al renderer Vulkan live")
                    .clicked()
                {
                    let t = ui.input(|i| i.time) as f32;
                    if let Some(m) = ctx.materials.write().get_mut(&state.active_material) {
                        m.evaluate_graph(t);
                        ctx.logger.info(
                            "Material",
                            format!("Compiled & applied Material Graph '{}'", m.name),
                        );
                    }
                }

                ui.separator();

                // Active Material Selector ComboBox
                let all_mats: Vec<(String, bool)> = ctx
                    .materials
                    .read()
                    .list()
                    .into_iter()
                    .map(|m| (m.name.clone(), m.parent_material.is_some()))
                    .collect();
                egui::ComboBox::from_id_salt("ue5_mat_active_selector")
                    .selected_text(format!("🎨 {}", state.active_material))
                    .width(185.0)
                    .show_ui(ui, |ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut state.material_search)
                                .hint_text("Filter materials (fac, stn, rds, pav, wod, mtl, rof)..."),
                        );
                        ui.separator();
                        let q = state.material_search.trim().to_ascii_lowercase();
                        for (mname, is_inst) in &all_mats {
                            if !q.is_empty() && !mname.to_ascii_lowercase().contains(&q) {
                                continue;
                            }
                            let lbl = if *is_inst {
                                format!("◆ {}", mname)
                            } else {
                                format!("● {}", mname)
                            };
                            if ui
                                .selectable_value(&mut state.active_material, mname.clone(), lbl)
                                .clicked()
                            {
                                state.selection = MatSelection::MaterialProps;
                                state.dragging_pin = None;
                                state.node_menu = None;
                            }
                        }
                    });

                if ui
                    .small_button("+ M_")
                    .on_hover_text("Nuovo Master Material")
                    .clicked()
                {
                    let count = all_mats.len();
                    let name = format!("M_Custom_{}", count + 1);
                    let mut m = Material::preset(&name, PhysicalSurfaceType::Custom);
                    m.ensure_default_graph();
                    ctx.materials.write().insert(m);
                    state.active_material = name.clone();
                    state.selection = MatSelection::MaterialProps;
                }
                if ui
                    .small_button("+ MI_")
                    .on_hover_text("Nuova Material Instance (eredita il grafo)")
                    .clicked()
                {
                    let base = ctx.materials.read().get(&state.active_material).cloned();
                    if let Some(parent) = base {
                        let inst_name = format!(
                            "MI_{}_{}",
                            parent.name.trim_start_matches("M_"),
                            all_mats.len() + 1
                        );
                        let inst = parent.create_instance(&inst_name);
                        ctx.materials.write().insert(inst);
                        state.active_material = inst_name;
                        state.selection = MatSelection::MaterialProps;
                    }
                }
                if ui
                    .add(
                        egui::Button::new(
                            egui::RichText::new("Assign").small().color(Color32::WHITE),
                        )
                        .fill(theme::UE5_ACCENT),
                    )
                    .on_hover_text("Applica questo Materiale all'Actor selezionato nella scena")
                    .clicked()
                {
                    if let Some(eid) = selected_entity {
                        let mut w = ctx.world.write();
                        if let Some(e) = w.get_mut(eid) {
                            e.material = Some(state.active_material.clone());
                            for child in w.entities.values_mut() {
                                if child.parent == Some(eid) {
                                    child.material = Some(state.active_material.clone());
                                }
                            }
                        }
                    }
                }

                ui.menu_button("Preset ▾", |ui| {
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
                ui.checkbox(&mut state.live_animation, "Live");
                ui.checkbox(&mut state.snap_to_grid, "Snap");
                if ui
                    .small_button("Auto")
                    .on_hover_text("Ordina automaticamente i nodi")
                    .clicked()
                {
                    if let Some(m) = ctx.materials.write().get_mut(&state.active_material) {
                        for (idx, n) in m.graph.nodes.iter_mut().enumerate() {
                            if matches!(n.kind, MatNodeKind::MasterOutput) {
                                n.position = [420.0, 60.0];
                            } else {
                                let col = (idx % 2) as f32;
                                let row = (idx / 2) as f32;
                                n.position = [40.0 + col * 195.0, 20.0 + row * 120.0];
                            }
                        }
                        state.pan_offset = Vec2::ZERO;
                    }
                }
                if ui
                    .small_button(format!("{}%", (state.zoom * 100.0) as i32))
                    .on_hover_text("Reset Zoom & Pan")
                    .clicked()
                {
                    state.zoom = 1.0;
                    state.pan_offset = Vec2::ZERO;
                }
            });
        });

    ui.add_space(4.0);
    let avail = ui.available_size();
    let body_h = avail.y.max(280.0);
    let left_w = (avail.x * 0.24).clamp(200.0, 270.0);
    let right_w = (avail.x * 0.21).clamp(185.0, 245.0);
    let center_w = (avail.x - left_w - right_w - 20.0).max(240.0);
    let stats_h = 56.0_f32;
    let canvas_h = (body_h - stats_h - 32.0).max(180.0);

    let mat_snapshot = ctx.materials.read().get(&state.active_material).cloned();
    let mut palette_spawn: Option<(String, MatNodeKind)> = None;

    ui.horizontal_top(|ui| {
        // 2. LEFT COLUMN (Authentic UE5 Material Editor): `Viewport` (top) + `Details` (bottom)
        ui.allocate_ui_with_layout(
            Vec2::new(left_w, body_h),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                ui.set_max_width(left_w);
                // 2a. 3D PBR Preview Viewport
                egui::Frame::none()
                    .fill(Color32::from_rgb(32, 35, 42))
                    .inner_margin(egui::Margin::symmetric(8.0, 3.0))
                    .rounding(Rounding { nw: 4.0, ne: 4.0, sw: 0.0, se: 0.0 })
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new("Viewport").small().strong().color(Color32::from_rgb(228, 232, 240)));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                for (lbl, shp) in [
                                    ("▭", PreviewShape::Plane),
                                    ("⬮", PreviewShape::Cylinder),
                                    ("■", PreviewShape::Cube),
                                    ("●", PreviewShape::Sphere),
                                ] {
                                    if ui.selectable_label(state.preview_shape == shp, lbl).clicked() {
                                        state.preview_shape = shp;
                                    }
                                }
                            });
                        });
                    });
                if let Some(m) = &mat_snapshot {
                    draw_interactive_pbr_preview(ui, m, state, Vec2::new(left_w - 2.0, 148.0));
                }

                ui.add_space(5.0);

                // 2b. UE5 Details Panel
                draw_ue5_tab_header(ui, "Details");
                egui::Frame::none()
                    .fill(Color32::from_rgb(19, 21, 26))
                    .stroke(Stroke::new(1.0_f32, Color32::from_rgb(42, 46, 56)))
                    .inner_margin(egui::Margin::same(6.0))
                    .show(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt("ue5_mat_details_scroll")
                            .max_height((body_h - 212.0).max(90.0))
                            .show(ui, |ui| {
                                let time_secs = ui.input(|i| i.time) as f32;
                                let mut lib = ctx.materials.write();
                                if let Some(m) = lib.get_mut(&state.active_material) {
                                    draw_material_details_panel(ui, m, state, time_secs);
                                }
                            });
                    });
            },
        );

        ui.add_space(4.0);

        // 3. CENTER COLUMN: UE5 Material Graph Canvas + Bottom `Stats` Panel
        ui.allocate_ui_with_layout(
            Vec2::new(center_w, body_h),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                egui::Frame::none()
                    .fill(Color32::from_rgb(26, 29, 35))
                    .inner_margin(egui::Margin::symmetric(8.0, 3.0))
                    .rounding(Rounding { nw: 4.0, ne: 4.0, sw: 0.0, se: 0.0 })
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(format!("🎨 {}", state.active_material))
                                    .small()
                                    .strong()
                                    .color(Color32::from_rgb(228, 232, 240)),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.small(
                                    egui::RichText::new("Hotkeys: 1/2/3/4 Const | A Add | M Mul | L Lerp | T Tex | U UV | S/V Param | C Comment")
                                        .color(Color32::from_rgb(138, 148, 164)),
                                );
                            });
                        });
                    });

                {
                    let mut lib = ctx.materials.write();
                    if let Some(m) = lib.get_mut(&state.active_material) {
                        let time_secs = ui.input(|i| i.time) as f32;
                        let changed = draw_material_graph_canvas(ui, &mut m.graph, state, Vec2::new(center_w, canvas_h));
                        if changed {
                            m.evaluate_graph(time_secs);
                        }
                    }
                }

                ui.add_space(4.0);

                // UE5 Bottom `Stats` Panel
                egui::Frame::none()
                    .fill(Color32::from_rgb(18, 20, 25))
                    .stroke(Stroke::new(1.0_f32, Color32::from_rgb(42, 46, 56)))
                    .rounding(Rounding::same(3.0))
                    .inner_margin(egui::Margin::symmetric(8.0, 4.0))
                    .show(ui, |ui| {
                        ui.set_min_size(Vec2::new(center_w - 16.0, stats_h - 10.0));
                        if let Some(m) = &mat_snapshot {
                            let param_count = m
                                .graph
                                .nodes
                                .iter()
                                .filter(|n| {
                                    matches!(
                                        n.kind,
                                        MatNodeKind::ScalarParam { .. }
                                            | MatNodeKind::VectorParam { .. }
                                            | MatNodeKind::StaticSwitchParam { .. }
                                    )
                                })
                                .count();
                            let sampler_count = m
                                .graph
                                .nodes
                                .iter()
                                .filter(|n| matches!(n.kind, MatNodeKind::TextureSample { .. }))
                                .count();
                            let est_instr = 38 + m.graph.nodes.len() * 4 + sampler_count * 12;
                            ui.colored_label(
                                theme::UE5_ASSET_MAT,
                                egui::RichText::new("📊 Stats (Vulkan SPIR-V Shader)").small().strong(),
                            );
                            ui.small(format!(
                                "Base Pass: ~{} instructions | Samplers: {}/16 | Nodes: {} | Links: {} | Params: {} | {:?} / {:?} | Rough {:.2}",
                                est_instr,
                                sampler_count,
                                m.graph.nodes.len(),
                                m.graph.links.len(),
                                param_count,
                                m.blend_mode,
                                m.shading_model,
                                m.effective_roughness(),
                            ));
                        }
                    });
            },
        );

        ui.add_space(4.0);

        // 4. RIGHT COLUMN: UE5 Searchable `Palette` (45 Material Expressions!)
        ui.allocate_ui_with_layout(
            Vec2::new(right_w, body_h),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                ui.set_max_width(right_w);
                palette_spawn = draw_material_palette_panel(ui, &mut state.palette_search);
            },
        );
    });

    if let Some((title, kind)) = palette_spawn {
        if let Some(m) = ctx.materials.write().get_mut(&state.active_material) {
            spawn_mat_node_centered(m, state, title, kind);
        }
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
    p.rect_filled(rect, 0.0, theme::UE5_BG_DARKEST);

    if m.opacity < 0.98 || m.blend_mode != MaterialBlendMode::Opaque {
        let tile = 10.0;
        let mut y = rect.top();
        let mut ry = 0;
        while y < rect.bottom() {
            let mut x = rect.left();
            let mut rx = 0;
            while x < rect.right() {
                if (rx + ry) % 2 == 0 {
                    let tr =
                        Rect::from_min_size(Pos2::new(x, y), Vec2::splat(tile)).intersect(rect);
                    p.rect_filled(tr, 0.0, Color32::from_rgb(36, 39, 46));
                }
                x += tile;
                rx += 1;
            }
            y += tile;
            ry += 1;
        }
    }
    p.rect_stroke(
        rect,
        0.0,
        Stroke::new(1.0_f32, Color32::from_rgb(42, 46, 56)),
    );

    let center = rect.center();
    let rad = (size.x.min(size.y) * 0.39).max(26.0);
    let l_off = Vec2::new(state.light_dir.x * rad, state.light_dir.y * rad);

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
            let rim_a =
                if m.shading_model == MaterialShadingModel::ClearCoat || m.physical.wetness > 0.3 {
                    95
                } else {
                    40
                };
            p.circle_stroke(
                center,
                rad,
                Stroke::new(
                    1.5_f32,
                    Color32::from_rgba_unmultiplied(255, 255, 255, rim_a),
                ),
            );
        }
        PreviewShape::Cube => {
            let r = Rect::from_center_size(center, Vec2::splat(rad * 1.65));
            p.rect_filled(r, 4.0, dark);
            let lit = Rect::from_center_size(center + l_off * 0.25, Vec2::splat(rad * 1.42));
            p.rect_filled(lit, 3.0, base);
            p.circle_filled(center + l_off * 0.75, spec_rad * 0.85, spec_col);
            p.rect_stroke(
                r,
                4.0,
                Stroke::new(1.2_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 55)),
            );
        }
        PreviewShape::Cylinder => {
            let r = Rect::from_center_size(center, Vec2::new(rad * 1.35, rad * 1.75));
            p.rect_filled(r, 12.0, dark);
            let strip = Rect::from_center_size(
                center + Vec2::new(l_off.x * 0.4, 0.0),
                Vec2::new(rad * 0.82, rad * 1.68),
            );
            p.rect_filled(strip, 8.0, base);
            let hl = Rect::from_center_size(
                center + Vec2::new(l_off.x * 0.7, 0.0),
                Vec2::new(spec_rad * 0.7, rad * 1.55),
            );
            p.rect_filled(hl, 4.0, spec_col);
            p.rect_stroke(
                r,
                12.0,
                Stroke::new(1.2_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 55)),
            );
        }
        PreviewShape::Plane => {
            let r = Rect::from_center_size(center, Vec2::new(rad * 1.85, rad * 1.45));
            p.rect_filled(r, 2.0, base);
            p.circle_filled(center + l_off * 0.7, spec_rad, spec_col);
            p.rect_stroke(
                r,
                2.0,
                Stroke::new(1.2_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 60)),
            );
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
