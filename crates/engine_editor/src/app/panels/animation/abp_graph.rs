//! UE5-Style Interactive Free-Form Animation Blueprint Editor (`animation/abp_graph.rs`).
//! Full UE5 ergonomics for both `AnimGraph` and `EventGraph`:
//! - Smooth left-drag node movement (unified hit-test, zero egui drag conflicts)
//! - Drag-to-wire from Output pin -> Input pin (or drop on empty space to open Action Menu & auto-connect!)
//! - Alt+Click on any pin to disconnect wires instantly
//! - Right-click on empty canvas -> searchable UE5 "All Actions for this Blueprint" Context Menu
//! - Right-click on a node -> Node Context Menu (Duplicate, Disconnect Wires, Delete)
//! - Right-drag / Middle-drag to pan, scroll wheel to zoom, `Delete` to remove, `Ctrl+D` to duplicate, `Frame All`.

use super::abp_nodes::{
    build_action_catalog, AbpLink, AbpNode, AbpPinKind, AbpSubGraph, AbpVariable,
    AnimBlueprintAsset,
};
use super::skeletal_mesh::{draw_skeletal_preview_viewport, PreviewPoseParams, SkeletalMeshAsset};
use crate::theme;
use egui::{Align2, Color32, FontId, Pos2, Rect, RichText, Rounding, Sense, Stroke, Vec2};

#[derive(Clone)]
pub struct AbpGraphUiState {
    pub sub_graph: AbpSubGraph,
    pub pan: Vec2,
    pub zoom: f32,
    pub selected_node: Option<u32>,
    pub dragging_node: Option<u32>,
    pub dragging_wire: Option<(u32, usize, AbpPinKind)>,
    pub rmb_press_pos: Option<Pos2>,
    /// Open UE5 "All Actions" popup at screen_pos, spawning at graph_pos, optionally auto-linking from `(node_id, pin_idx, kind)`.
    pub action_menu: Option<(Pos2, [f32; 2], Option<(u32, usize, AbpPinKind)>)>,
    pub action_search: String,
    /// Open Node Context Menu `(screen_pos, node_id)`.
    pub node_menu: Option<(Pos2, u32)>,
    pub right_bottom_tab: usize, // 0 = Anim Preview Editor, 1 = Asset Browser
    pub new_var_name: String,
    pub new_var_kind: String,
    pub new_func_name: String,
    pub compile_status: String,
}

impl Default for AbpGraphUiState {
    fn default() -> Self {
        Self {
            sub_graph: AbpSubGraph::AnimGraph,
            pan: Vec2::ZERO,
            zoom: 1.0,
            selected_node: None,
            dragging_node: None,
            dragging_wire: None,
            rmb_press_pos: None,
            action_menu: None,
            action_search: String::new(),
            node_menu: None,
            right_bottom_tab: 0,
            new_var_name: String::new(),
            new_var_kind: "Float".into(),
            new_func_name: String::new(),
            compile_status: "Compiled (Fast Path ✓ · 0 Warnings)".into(),
        }
    }
}

pub fn draw_abp_workspace(
    ui: &mut egui::Ui,
    asset: &mut AnimBlueprintAsset,
    graph_ui: &mut AbpGraphUiState,
    sk: &SkeletalMeshAsset,
    all_sks: &[SkeletalMeshAsset],
    preview: &mut PreviewPoseParams,
    playing: &mut bool,
    play_rate: &mut f32,
) -> Option<String> {
    let mut toast: Option<String> = None;

    for v in &asset.variables {
        match v.name.as_str() {
            "Forward Speed" => preview.speed = v.float_val,
            "Direction" => preview.direction_deg = v.float_val,
            "IsInAir" => preview.is_in_air = v.bool_val,
            "Injured" => preview.injured = v.bool_val,
            "Head Rotation Yaw" => preview.head_yaw_deg = v.float_val,
            "Head Rotation Roll" => preview.head_roll_deg = v.float_val,
            _ => {}
        }
    }

    let avail = ui.available_size();
    let left_w = (avail.x * 0.24).clamp(235.0, 320.0);
    let right_w = (avail.x * 0.24).clamp(235.0, 320.0);
    let center_w = (avail.x - left_w - right_w - 16.0).max(360.0);
    let total_h = (avail.y - 4.0).max(340.0);

    let spawn_center = |g: &AbpGraphUiState| -> [f32; 2] {
        [
            ((-g.pan.x + center_w * 0.35) / g.zoom).max(20.0),
            ((-g.pan.y + total_h * 0.35) / g.zoom).max(20.0),
        ]
    };

    ui.horizontal_top(|ui| {
        // ═══════════════════════════════════════════════════════════════
        // LEFT COLUMN: 3D Preview Viewport + My Blueprint
        // ═══════════════════════════════════════════════════════════════
        ui.vertical(|ui| {
            ui.set_min_width(left_w);
            ui.set_max_width(left_w);

            let vp_h = (total_h * 0.40).clamp(160.0, 260.0);
            let (vp_rect, _) = ui.allocate_exact_size(Vec2::new(left_w, vp_h), Sense::hover());
            draw_skeletal_preview_viewport(ui, vp_rect, sk, preview, &asset.name);

            ui.horizontal(|ui| {
                if ui.small_button(if *playing { "❚❚" } else { "▶" }).clicked() {
                    *playing = !*playing;
                }
                if ui.small_button("⟲").on_hover_text("Reset Orbit").clicked() {
                    preview.yaw_orbit = 0.35;
                }
                ui.add(egui::DragValue::new(play_rate).range(0.1..=3.0).speed(0.05).prefix("x"));
                ui.checkbox(&mut preview.show_bones, "Bones");
            });

            let mb_h = (total_h - vp_h - 32.0).max(150.0);
            egui::Frame::none()
                .fill(theme::UE5_BG_DARKEST)
                .rounding(Rounding::same(4.0))
                .inner_margin(egui::Margin::same(6.0))
                .show(ui, |ui| {
                    ui.set_min_width(left_w - 12.0);
                    ui.set_max_width(left_w - 12.0);
                    ui.set_min_height(mb_h - 12.0);
                    ui.strong("📋 My Blueprint");
                    ui.separator();
                    egui::ScrollArea::vertical().id_salt("abp_my_blueprint_scroll").max_height(mb_h - 36.0).show(ui, |ui| {
                        ui.small(RichText::new("GRAPHS").color(Color32::from_gray(145)));
                        if ui.selectable_label(graph_ui.sub_graph == AbpSubGraph::EventGraph, "  ⚡ EventGraph").clicked() {
                            graph_ui.sub_graph = AbpSubGraph::EventGraph;
                            graph_ui.selected_node = None;
                            graph_ui.dragging_wire = None;
                            graph_ui.action_menu = None;
                            graph_ui.node_menu = None;
                        }
                        ui.add_space(4.0);
                        ui.small(RichText::new("ANIMATION GRAPHS").color(Color32::from_gray(145)));
                        if ui.selectable_label(graph_ui.sub_graph == AbpSubGraph::AnimGraph, "  🏃 AnimGraph").clicked() {
                            graph_ui.sub_graph = AbpSubGraph::AnimGraph;
                            graph_ui.selected_node = None;
                            graph_ui.dragging_wire = None;
                            graph_ui.action_menu = None;
                            graph_ui.node_menu = None;
                        }
                        ui.add_space(4.0);
                        ui.small(RichText::new("ANIMATION LAYERS").color(Color32::from_gray(145)));
                        for layer in &asset.anim_layers {
                            ui.small(format!("  🎭 {}", layer));
                        }
                        ui.add_space(4.0);
                        ui.small(RichText::new("FUNCTIONS").color(Color32::from_gray(145)));
                        let funcs_clone = asset.functions.clone();
                        for f in &funcs_clone {
                            ui.horizontal(|ui| {
                                ui.small(format!("  ƒ {}", f));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui.small_button("+").on_hover_text("Inserisci in EventGraph").clicked() {
                                        let pos = spawn_center(graph_ui);
                                        let nid = asset.spawn_node(AbpSubGraph::EventGraph, &format!("Func:{}", f), pos);
                                        graph_ui.sub_graph = AbpSubGraph::EventGraph;
                                        graph_ui.selected_node = Some(nid);
                                    }
                                });
                            });
                        }
                        ui.horizontal(|ui| {
                            ui.add(egui::TextEdit::singleline(&mut graph_ui.new_func_name).hint_text("NewFunc").desired_width(115.0));
                            if ui.small_button("+").clicked() && !graph_ui.new_func_name.trim().is_empty() {
                                asset.functions.push(graph_ui.new_func_name.trim().to_string());
                                graph_ui.new_func_name.clear();
                            }
                        });
                        ui.add_space(4.0);
                        ui.small(RichText::new("VARIABLES (click G/S per nodo)").color(Color32::from_gray(145)));
                        let mut del_var: Option<usize> = None;
                        let mut spawn_var_node: Option<String> = None;
                        for (idx, v) in asset.variables.iter().enumerate() {
                            ui.horizontal(|ui| {
                                let col = match v.kind.as_str() {
                                    "Bool" => AbpPinKind::Bool.color(),
                                    "Vector3" => AbpPinKind::Vector.color(),
                                    _ => AbpPinKind::Float.color(),
                                };
                                ui.colored_label(col, "●");
                                ui.small(&v.name);
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui.small_button("×").clicked() {
                                        del_var = Some(idx);
                                    }
                                    if graph_ui.sub_graph == AbpSubGraph::EventGraph
                                        && ui.small_button("S").on_hover_text("Aggiungi nodo SET").clicked()
                                    {
                                        spawn_var_node = Some(format!("SetVar:{}", v.name));
                                    }
                                    if ui.small_button("G").on_hover_text("Aggiungi nodo GET").clicked() {
                                        spawn_var_node = Some(format!("GetVar:{}", v.name));
                                    }
                                });
                            });
                        }
                        if let Some(di) = del_var {
                            asset.variables.remove(di);
                        }
                        if let Some(key) = spawn_var_node {
                            let pos = spawn_center(graph_ui);
                            let nid = asset.spawn_node(graph_ui.sub_graph, &key, pos);
                            graph_ui.selected_node = Some(nid);
                        }
                        ui.horizontal(|ui| {
                            ui.add(egui::TextEdit::singleline(&mut graph_ui.new_var_name).hint_text("NewVar").desired_width(92.0));
                            egui::ComboBox::from_id_salt("abp_new_var_type")
                                .width(55.0)
                                .selected_text(&graph_ui.new_var_kind)
                                .show_ui(ui, |ui| {
                                    for k in ["Float", "Bool", "Vector3"] {
                                        ui.selectable_value(&mut graph_ui.new_var_kind, k.into(), k);
                                    }
                                });
                            if ui.small_button("+").clicked() && !graph_ui.new_var_name.trim().is_empty() {
                                asset.variables.push(AbpVariable {
                                    name: graph_ui.new_var_name.trim().to_string(),
                                    category: "Default".into(),
                                    kind: graph_ui.new_var_kind.clone(),
                                    float_val: 0.0,
                                    bool_val: false,
                                });
                                graph_ui.new_var_name.clear();
                            }
                        });
                    });
                });
        });

        ui.add_space(6.0);

        // ═══════════════════════════════════════════════════════════════
        // CENTER COLUMN: Interactive Free-Form AnimGraph / EventGraph
        // ═══════════════════════════════════════════════════════════════
        ui.vertical(|ui| {
            ui.set_min_width(center_w);
            ui.set_max_width(center_w);

            // Top Graph Action Bar
            ui.horizontal_wrapped(|ui| {
                let gname = match graph_ui.sub_graph {
                    AbpSubGraph::AnimGraph => "AnimGraph",
                    AbpSubGraph::EventGraph => "EventGraph",
                };
                ui.strong(format!("🏃 {} › {}", asset.name, gname));
                ui.separator();
                if ui.add(egui::Button::new("➕ Add Node...").fill(theme::UE5_ACCENT)).clicked() {
                    let center_screen = ui.ctx().screen_rect().center();
                    graph_ui.action_menu = Some((center_screen, spawn_center(graph_ui), None));
                    graph_ui.action_search.clear();
                    graph_ui.node_menu = None;
                }
                if ui.small_button("⌖ Frame All").clicked() {
                    graph_ui.pan = Vec2::ZERO;
                    graph_ui.zoom = 1.0;
                }
                if let Some(sel) = graph_ui.selected_node {
                    if ui.small_button("⧉ Duplicate").clicked() {
                        if let Some(new_id) = duplicate_selected_node(asset, graph_ui.sub_graph, sel) {
                            graph_ui.selected_node = Some(new_id);
                        }
                    }
                    if ui.small_button(RichText::new("🗑 Delete").color(Color32::from_rgb(235, 92, 92))).clicked() {
                        delete_node(asset, graph_ui.sub_graph, sel);
                        graph_ui.selected_node = None;
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.small(format!("Zoom {:.0}%  ·  Click destro: Azioni  ·  Alt+Click pin: Scollega", graph_ui.zoom * 100.0));
                });
            });

            let canvas_h = (total_h - 32.0).max(280.0);
            draw_abp_node_canvas(ui, Vec2::new(center_w, canvas_h), asset, graph_ui, sk);
        });

        ui.add_space(6.0);

        // ═══════════════════════════════════════════════════════════════
        // RIGHT COLUMN: Details + Anim Preview Editor / Asset Browser
        // ═══════════════════════════════════════════════════════════════
        ui.vertical(|ui| {
            ui.set_min_width(right_w);
            ui.set_max_width(right_w);

            let det_h = (total_h * 0.44).clamp(150.0, 260.0);
            egui::Frame::none()
                .fill(theme::UE5_BG_DARKEST)
                .rounding(Rounding::same(4.0))
                .inner_margin(egui::Margin::same(6.0))
                .show(ui, |ui| {
                    ui.set_min_width(right_w - 12.0);
                    ui.set_max_width(right_w - 12.0);
                    ui.set_min_height(det_h - 12.0);
                    ui.strong("⚙ Details & Target Skeletal Mesh");
                    ui.separator();
                    egui::ScrollArea::vertical().id_salt("abp_right_details").max_height(det_h - 36.0).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.small("Skeletal Mesh:");
                            egui::ComboBox::from_id_salt("abp_target_sk_combo")
                                .width(135.0)
                                .selected_text(&asset.target_skeletal_mesh)
                                .show_ui(ui, |ui| {
                                    for s in all_sks {
                                        if ui.selectable_label(asset.target_skeletal_mesh == s.name, &s.name).clicked() {
                                            asset.target_skeletal_mesh = s.name.clone();
                                            toast = Some(format!("🧍 Target Skeletal Mesh -> {}", s.name));
                                        }
                                    }
                                });
                        });
                        ui.small(format!("Parent Class: {}  ·  {}", asset.parent_class, graph_ui.compile_status));
                        ui.separator();
                        if let Some(sel_id) = graph_ui.selected_node {
                            let nodes = match graph_ui.sub_graph {
                                AbpSubGraph::AnimGraph => &mut asset.anim_nodes,
                                AbpSubGraph::EventGraph => &mut asset.event_nodes,
                            };
                            if let Some(n) = nodes.iter_mut().find(|n| n.id == sel_id) {
                                ui.strong(format!("Node: {}", n.title));
                                ui.horizontal(|ui| {
                                    ui.small("Title:");
                                    ui.text_edit_singleline(&mut n.title);
                                });
                                ui.horizontal(|ui| {
                                    ui.small("Param:");
                                    ui.text_edit_singleline(&mut n.param_text);
                                });
                                ui.add(egui::Slider::new(&mut n.param_float, -5.0..=5.0).text("Value / Weight"));
                            }
                        } else {
                            ui.small("Trascina i nodi col tasto sinistro, trascina i pin per collegare, click destro per aprire il menu Azioni UE5.");
                        }
                    });
                });

            ui.add_space(6.0);

            let bot_h = (total_h - det_h - 12.0).max(160.0);
            egui::Frame::none()
                .fill(theme::UE5_BG_DARKEST)
                .rounding(Rounding::same(4.0))
                .inner_margin(egui::Margin::same(6.0))
                .show(ui, |ui| {
                    ui.set_min_width(right_w - 12.0);
                    ui.set_max_width(right_w - 12.0);
                    ui.set_min_height(bot_h - 12.0);
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut graph_ui.right_bottom_tab, 0, "🎛 Anim Preview");
                        ui.selectable_value(&mut graph_ui.right_bottom_tab, 1, "🎞 Asset Browser");
                    });
                    ui.separator();
                    egui::ScrollArea::vertical().id_salt("abp_right_bottom").max_height(bot_h - 38.0).show(ui, |ui| {
                        if graph_ui.right_bottom_tab == 0 {
                            for v in &mut asset.variables {
                                match v.kind.as_str() {
                                    "Bool" => { ui.checkbox(&mut v.bool_val, &v.name); }
                                    _ => {
                                        let range = if v.name.contains("Direction") || v.name.contains("Yaw") || v.name.contains("Turn") {
                                            -180.0..=180.0
                                        } else if v.name.contains("Roll") {
                                            -45.0..=45.0
                                        } else {
                                            0.0..=6.0
                                        };
                                        ui.add(egui::Slider::new(&mut v.float_val, range).text(&v.name));
                                    }
                                }
                            }
                        } else {
                            ui.small(format!("Animazioni di '{}':", sk.name));
                            for anim in &sk.animations {
                                ui.horizontal(|ui| {
                                    if ui.small_button("+ Node").clicked() {
                                        let pos = spawn_center(graph_ui);
                                        let nid = asset.spawn_node(AbpSubGraph::AnimGraph, &format!("Anim:{}", anim.name), pos);
                                        graph_ui.sub_graph = AbpSubGraph::AnimGraph;
                                        graph_ui.selected_node = Some(nid);
                                        preview.active_clip_label = anim.name.clone();
                                    }
                                    ui.small(format!("{} ({:.2}s)", anim.name, anim.duration_s));
                                });
                            }
                        }
                    });
                });
        });
    });

    toast
}

fn delete_node(asset: &mut AnimBlueprintAsset, sub: AbpSubGraph, id: u32) {
    match sub {
        AbpSubGraph::AnimGraph => {
            asset.anim_nodes.retain(|n| n.id != id);
            asset
                .anim_links
                .retain(|l| l.from_node != id && l.to_node != id);
        }
        AbpSubGraph::EventGraph => {
            asset.event_nodes.retain(|n| n.id != id);
            asset
                .event_links
                .retain(|l| l.from_node != id && l.to_node != id);
        }
    }
}

fn duplicate_selected_node(
    asset: &mut AnimBlueprintAsset,
    sub: AbpSubGraph,
    id: u32,
) -> Option<u32> {
    let nodes = match sub {
        AbpSubGraph::AnimGraph => &mut asset.anim_nodes,
        AbpSubGraph::EventGraph => &mut asset.event_nodes,
    };
    let mut cloned = nodes.iter().find(|n| n.id == id)?.clone();
    let new_id = asset.next_node_id;
    asset.next_node_id += 1;
    cloned.id = new_id;
    cloned.pos[0] += 36.0;
    cloned.pos[1] += 36.0;
    nodes.push(cloned);
    Some(new_id)
}

fn draw_abp_node_canvas(
    ui: &mut egui::Ui,
    size: Vec2,
    asset: &mut AnimBlueprintAsset,
    graph_ui: &mut AbpGraphUiState,
    sk: &SkeletalMeshAsset,
) {
    let (rect, canvas_resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let p = ui.painter_at(rect);

    // Background & UE5 Blueprint Grid
    p.rect_filled(rect, Rounding::same(3.0), Color32::from_rgb(20, 22, 26));
    let step = (24.0 * graph_ui.zoom).clamp(12.0, 64.0);
    let mut gx = rect.left() + (graph_ui.pan.x % step);
    while gx < rect.right() {
        p.line_segment(
            [Pos2::new(gx, rect.top()), Pos2::new(gx, rect.bottom())],
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(54, 58, 66, 60)),
        );
        gx += step;
    }
    let mut gy = rect.top() + (graph_ui.pan.y % step);
    while gy < rect.bottom() {
        p.line_segment(
            [Pos2::new(rect.left(), gy), Pos2::new(rect.right(), gy)],
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(54, 58, 66, 60)),
        );
        gy += step;
    }

    let wm = match graph_ui.sub_graph {
        AbpSubGraph::AnimGraph => "ANIMATION",
        AbpSubGraph::EventGraph => "EVENTGRAPH",
    };
    p.text(
        Pos2::new(rect.right() - 16.0, rect.bottom() - 14.0),
        Align2::RIGHT_BOTTOM,
        wm,
        FontId::proportional(26.0),
        Color32::from_rgba_unmultiplied(150, 155, 165, 42),
    );

    // Zoom with mouse wheel while hovering canvas
    if canvas_resp.hovered() {
        let scroll = ui.input(|i| i.raw_scroll_delta.y);
        if scroll.abs() > 0.1 {
            let old_z = graph_ui.zoom;
            let new_z = (old_z * (1.0 + scroll * 0.0012)).clamp(0.45, 1.85);
            if let Some(mp) = ui.ctx().pointer_latest_pos() {
                let rel = mp - rect.min - graph_ui.pan;
                graph_ui.pan -= rel * (new_z / old_z - 1.0);
            }
            graph_ui.zoom = new_z;
        }
    }

    // Keyboard shortcuts (Delete, Ctrl+D) when no popup text field is focused
    if graph_ui.action_menu.is_none() && !ui.ctx().wants_keyboard_input() {
        if let Some(sel) = graph_ui.selected_node {
            if ui.input(|i| i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace))
            {
                delete_node(asset, graph_ui.sub_graph, sel);
                graph_ui.selected_node = None;
            } else if ui.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::D)) {
                if let Some(nid) = duplicate_selected_node(asset, graph_ui.sub_graph, sel) {
                    graph_ui.selected_node = Some(nid);
                }
            }
        }
    }

    let origin = rect.min + graph_ui.pan;
    let z = graph_ui.zoom;
    let out_pin_pos = |n: &AbpNode, idx: usize| -> Pos2 {
        Pos2::new(
            origin.x + (n.pos[0] + n.size[0] - 9.0) * z,
            origin.y + (n.pos[1] + 34.0 + idx as f32 * 18.0) * z,
        )
    };
    let in_pin_pos = |n: &AbpNode, idx: usize| -> Pos2 {
        Pos2::new(
            origin.x + (n.pos[0] + 9.0) * z,
            origin.y + (n.pos[1] + 34.0 + idx as f32 * 18.0) * z,
        )
    };
    let node_rect = |n: &AbpNode| -> Rect {
        Rect::from_min_size(
            Pos2::new(origin.x + n.pos[0] * z, origin.y + n.pos[1] * z),
            Vec2::new(n.size[0] * z, n.size[1] * z),
        )
    };

    // Unified pointer interaction (zero egui widget fighting!)
    let pointer = ui.ctx().pointer_latest_pos();
    let pointer_in_canvas = pointer.map(|pos| rect.contains(pos)).unwrap_or(false);
    let primary_pressed = ui.input(|i| i.pointer.primary_pressed());
    let primary_down = ui.input(|i| i.pointer.primary_down());
    let primary_released = ui.input(|i| i.pointer.primary_released());
    let secondary_pressed = ui.input(|i| i.pointer.secondary_pressed());
    let secondary_released = ui.input(|i| i.pointer.secondary_released());
    let alt_down = ui.input(|i| i.modifiers.alt);
    let delta = ui.input(|i| i.pointer.delta());

    let (nodes, links) = match graph_ui.sub_graph {
        AbpSubGraph::AnimGraph => (&mut asset.anim_nodes, &mut asset.anim_links),
        AbpSubGraph::EventGraph => (&mut asset.event_nodes, &mut asset.event_links),
    };

    // Hit-test helpers
    let pin_hit_radius = (11.0 * z).max(9.0);
    let mut hit_out_pin: Option<(u32, usize, AbpPinKind)> = None;
    let mut hit_in_pin: Option<(u32, usize, AbpPinKind)> = None;
    let mut hit_node: Option<u32> = None;

    if let Some(mp) = pointer {
        if pointer_in_canvas {
            'outer: for n in nodes.iter().rev() {
                for (pi, pin) in n.outputs.iter().enumerate() {
                    if out_pin_pos(n, pi).distance(mp) <= pin_hit_radius {
                        hit_out_pin = Some((n.id, pi, pin.kind));
                        break 'outer;
                    }
                }
                for (pi, pin) in n.inputs.iter().enumerate() {
                    if in_pin_pos(n, pi).distance(mp) <= pin_hit_radius {
                        hit_in_pin = Some((n.id, pi, pin.kind));
                        break 'outer;
                    }
                }
                if node_rect(n).contains(mp) {
                    hit_node = Some(n.id);
                    break 'outer;
                }
            }
        }
    }

    // Left mouse press: Alt+Click pin disconnect | Pin wire start | Node drag start | Empty click
    if primary_pressed
        && pointer_in_canvas
        && graph_ui.action_menu.is_none()
        && graph_ui.node_menu.is_none()
    {
        if alt_down {
            if let Some((nid, pi, _)) = hit_out_pin {
                links.retain(|l| !(l.from_node == nid && l.from_pin == pi));
            } else if let Some((nid, pi, _)) = hit_in_pin {
                links.retain(|l| !(l.to_node == nid && l.to_pin == pi));
            }
        } else if let Some((nid, pi, kind)) = hit_out_pin {
            graph_ui.dragging_wire = Some((nid, pi, kind));
            graph_ui.dragging_node = None;
        } else if let Some((nid, pi, _)) = hit_in_pin {
            // Clicking an input pin while already holding a wire connects it
            if let Some((fn_id, fp_idx, kind)) = graph_ui.dragging_wire.take() {
                if fn_id != nid {
                    links.retain(|l| !(l.to_node == nid && l.to_pin == pi));
                    links.push(AbpLink {
                        from_node: fn_id,
                        from_pin: fp_idx,
                        to_node: nid,
                        to_pin: pi,
                        kind,
                    });
                }
            }
        } else if let Some(nid) = hit_node {
            graph_ui.selected_node = Some(nid);
            graph_ui.dragging_node = Some(nid);
            graph_ui.dragging_wire = None;
        } else {
            graph_ui.selected_node = None;
            graph_ui.dragging_node = None;
            graph_ui.dragging_wire = None;
        }
    }

    // Active node drag
    if primary_down {
        if let Some(dn) = graph_ui.dragging_node {
            if delta != Vec2::ZERO {
                if let Some(n) = nodes.iter_mut().find(|n| n.id == dn) {
                    n.pos[0] += delta.x / z;
                    n.pos[1] += delta.y / z;
                }
            }
        }
    }

    // Primary release: finish node drag OR finish wire drag (connect or open Action Menu!)
    if primary_released {
        graph_ui.dragging_node = None;
        if let Some((fn_id, fp_idx, kind)) = graph_ui.dragging_wire.take() {
            if let Some((tn_id, tp_idx, _)) = hit_in_pin {
                if fn_id != tn_id {
                    links.retain(|l| !(l.to_node == tn_id && l.to_pin == tp_idx));
                    links.push(AbpLink {
                        from_node: fn_id,
                        from_pin: fp_idx,
                        to_node: tn_id,
                        to_pin: tp_idx,
                        kind,
                    });
                }
            } else if let Some(mp) = pointer {
                if pointer_in_canvas && hit_out_pin.is_none() {
                    let gpos = [(mp.x - origin.x) / z, (mp.y - origin.y) / z];
                    graph_ui.action_menu = Some((mp, gpos, Some((fn_id, fp_idx, kind))));
                    graph_ui.action_search.clear();
                    graph_ui.node_menu = None;
                }
            }
        }
    }

    // Right mouse button: drag -> pan, short click -> UE5 Context Menu!
    if secondary_pressed && pointer_in_canvas {
        graph_ui.rmb_press_pos = pointer;
        graph_ui.action_menu = None;
        graph_ui.node_menu = None;
    }
    if canvas_resp.dragged_by(egui::PointerButton::Secondary)
        || canvas_resp.dragged_by(egui::PointerButton::Middle)
    {
        graph_ui.pan += canvas_resp.drag_delta();
    }
    if secondary_released {
        if let (Some(start), Some(end)) = (graph_ui.rmb_press_pos.take(), pointer) {
            if start.distance(end) < 6.0 && pointer_in_canvas {
                if let Some(nid) = hit_node {
                    graph_ui.selected_node = Some(nid);
                    graph_ui.node_menu = Some((end, nid));
                } else {
                    let gpos = [(end.x - origin.x) / z, (end.y - origin.y) / z];
                    graph_ui.action_menu = Some((end, gpos, None));
                    graph_ui.action_search.clear();
                }
            }
        }
    }

    // 1. Draw Bezier Links
    for l in links.iter() {
        let Some(from_n) = nodes.iter().find(|n| n.id == l.from_node) else {
            continue;
        };
        let Some(to_n) = nodes.iter().find(|n| n.id == l.to_node) else {
            continue;
        };
        let a = out_pin_pos(from_n, l.from_pin);
        let b = in_pin_pos(to_n, l.to_pin);
        let dx = ((b.x - a.x).abs() * 0.48).max(36.0 * z);
        let thick = if l.kind == AbpPinKind::Pose || l.kind == AbpPinKind::Exec {
            3.0_f32
        } else {
            2.0_f32
        };
        p.add(egui::epaint::CubicBezierShape::from_points_stroke(
            [a, Pos2::new(a.x + dx, a.y), Pos2::new(b.x - dx, b.y), b],
            false,
            Color32::TRANSPARENT,
            Stroke::new(thick, l.kind.color()),
        ));
    }

    // Active drag wire preview
    if let Some((fn_id, fp_idx, kind)) = graph_ui.dragging_wire {
        if let Some(from_n) = nodes.iter().find(|n| n.id == fn_id) {
            if let Some(mp) = pointer {
                let a = out_pin_pos(from_n, fp_idx);
                let dx = ((mp.x - a.x).abs() * 0.45).max(30.0 * z);
                p.add(egui::epaint::CubicBezierShape::from_points_stroke(
                    [a, Pos2::new(a.x + dx, a.y), Pos2::new(mp.x - dx, mp.y), mp],
                    false,
                    Color32::TRANSPARENT,
                    Stroke::new(2.5_f32, kind.color()),
                ));
            }
        }
    }

    // 2. Render Nodes
    for n in nodes.iter() {
        let nr = node_rect(n);
        let is_sel = graph_ui.selected_node == Some(n.id);
        let h_col = Color32::from_rgb(n.header_rgb[0], n.header_rgb[1], n.header_rgb[2]);
        p.rect_filled(
            nr,
            Rounding::same(6.0 * z),
            Color32::from_rgba_unmultiplied(28, 31, 37, 240),
        );
        let hdr = Rect::from_min_size(nr.min, Vec2::new(nr.width(), 22.0 * z));
        p.rect_filled(
            hdr,
            Rounding {
                nw: 6.0 * z,
                ne: 6.0 * z,
                sw: 0.0,
                se: 0.0,
            },
            h_col,
        );
        p.rect_stroke(
            nr,
            Rounding::same(6.0 * z),
            Stroke::new(
                if is_sel { 2.2_f32 } else { 1.0_f32 },
                if is_sel {
                    Color32::from_rgb(245, 192, 64)
                } else {
                    Color32::from_rgb(66, 72, 82)
                },
            ),
        );
        p.text(
            hdr.min + Vec2::new(7.0 * z, 11.0 * z),
            Align2::LEFT_CENTER,
            &n.title,
            FontId::proportional((10.5 * z).clamp(8.0, 16.0)),
            Color32::WHITE,
        );

        for (pi, pin) in n.inputs.iter().enumerate() {
            let pp = in_pin_pos(n, pi);
            let hovered = hit_in_pin
                .map(|(nid, idx, _)| nid == n.id && idx == pi)
                .unwrap_or(false);
            p.circle_filled(pp, (if hovered { 6.2 } else { 4.6 }) * z, pin.kind.color());
            p.text(
                pp + Vec2::new(8.0 * z, 0.0),
                Align2::LEFT_CENTER,
                &pin.name,
                FontId::proportional((9.5 * z).clamp(7.5, 14.0)),
                Color32::from_gray(225),
            );
        }
        for (pi, pin) in n.outputs.iter().enumerate() {
            let pp = out_pin_pos(n, pi);
            let hovered = hit_out_pin
                .map(|(nid, idx, _)| nid == n.id && idx == pi)
                .unwrap_or(false);
            p.circle_filled(pp, (if hovered { 6.2 } else { 4.6 }) * z, pin.kind.color());
            p.text(
                pp - Vec2::new(8.0 * z, 0.0),
                Align2::RIGHT_CENTER,
                &pin.name,
                FontId::proportional((9.5 * z).clamp(7.5, 14.0)),
                Color32::from_gray(225),
            );
        }
    }

    // 3. UE5 Right-Click "All Actions for this Blueprint" Searchable Context Menu
    if let Some((screen_pos, gpos, auto_link)) = graph_ui.action_menu {
        let mut chosen_key: Option<String> = None;
        let mut close_menu = false;
        let screen = ui.ctx().screen_rect();
        let clamped_pos = Pos2::new(
            screen_pos
                .x
                .min(screen.right() - 280.0)
                .max(screen.left() + 8.0),
            screen_pos
                .y
                .min(screen.bottom() - 340.0)
                .max(screen.top() + 8.0),
        );
        egui::Area::new(egui::Id::new("ue5_abp_action_context_menu"))
            .order(egui::Order::Foreground)
            .fixed_pos(clamped_pos)
            .show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style())
                    .fill(Color32::from_rgb(28, 30, 36))
                    .stroke(Stroke::new(1.2_f32, theme::UE5_ACCENT))
                    .rounding(Rounding::same(5.0))
                    .inner_margin(egui::Margin::same(8.0))
                    .show(ui, |ui| {
                        ui.set_width(265.0);
                        ui.horizontal(|ui| {
                            ui.strong(match graph_ui.sub_graph {
                                AbpSubGraph::AnimGraph => "🏃 All Actions (AnimGraph)",
                                AbpSubGraph::EventGraph => "⚡ All Actions (EventGraph)",
                            });
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui.small_button("✕").clicked() {
                                        close_menu = true;
                                    }
                                },
                            );
                        });
                        let te = ui.add(
                            egui::TextEdit::singleline(&mut graph_ui.action_search)
                                .hint_text("🔍 Search nodes (blend, slot, ik, set, get...)")
                                .desired_width(250.0),
                        );
                        te.request_focus();
                        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                            close_menu = true;
                        }
                        ui.separator();

                        let q = graph_ui.action_search.trim().to_lowercase();
                        let catalog = build_action_catalog(graph_ui.sub_graph, asset, sk);
                        egui::ScrollArea::vertical()
                            .max_height(265.0)
                            .show(ui, |ui| {
                                let mut last_cat = String::new();
                                for item in &catalog {
                                    if !q.is_empty()
                                        && !item.label.to_lowercase().contains(&q)
                                        && !item.category.to_lowercase().contains(&q)
                                    {
                                        continue;
                                    }
                                    if item.category != last_cat {
                                        if !last_cat.is_empty() {
                                            ui.add_space(3.0);
                                        }
                                        ui.small(
                                            RichText::new(&item.category)
                                                .strong()
                                                .color(Color32::from_gray(155)),
                                        );
                                        last_cat = item.category.clone();
                                    }
                                    ui.horizontal(|ui| {
                                        ui.colored_label(item.accent, "▪");
                                        if ui.selectable_label(false, &item.label).clicked() {
                                            chosen_key = Some(item.preset_key.clone());
                                        }
                                    });
                                }
                            });
                    });
            });

        if let Some(key) = chosen_key {
            let new_id = asset.spawn_node(graph_ui.sub_graph, &key, gpos);
            graph_ui.selected_node = Some(new_id);
            if let Some((fn_id, fp_idx, kind)) = auto_link {
                // Auto-connect to first compatible input pin of the newly spawned node!
                let (nodes_ref, links_ref) = match graph_ui.sub_graph {
                    AbpSubGraph::AnimGraph => (&asset.anim_nodes, &mut asset.anim_links),
                    AbpSubGraph::EventGraph => (&asset.event_nodes, &mut asset.event_links),
                };
                if let Some(new_n) = nodes_ref.iter().find(|n| n.id == new_id) {
                    if let Some((tp_idx, _)) = new_n
                        .inputs
                        .iter()
                        .enumerate()
                        .find(|(_, p)| p.kind == kind)
                    {
                        links_ref.push(AbpLink {
                            from_node: fn_id,
                            from_pin: fp_idx,
                            to_node: new_id,
                            to_pin: tp_idx,
                            kind,
                        });
                    }
                }
            }
            graph_ui.action_menu = None;
        } else if close_menu {
            graph_ui.action_menu = None;
        }
    }

    // 4. Right-Click Node Context Menu (Duplicate / Disconnect / Delete)
    if let Some((screen_pos, nid)) = graph_ui.node_menu {
        let mut close_nm = false;
        egui::Area::new(egui::Id::new("ue5_abp_node_context_menu"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen_pos)
            .show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style())
                    .fill(Color32::from_rgb(30, 32, 38))
                    .stroke(Stroke::new(1.0_f32, Color32::from_gray(85)))
                    .rounding(Rounding::same(4.0))
                    .inner_margin(egui::Margin::same(6.0))
                    .show(ui, |ui| {
                        ui.set_width(170.0);
                        if ui.button("⧉ Duplicate Node (Ctrl+D)").clicked() {
                            if let Some(new_id) =
                                duplicate_selected_node(asset, graph_ui.sub_graph, nid)
                            {
                                graph_ui.selected_node = Some(new_id);
                            }
                            close_nm = true;
                        }
                        if ui.button("✂ Disconnect All Wires").clicked() {
                            match graph_ui.sub_graph {
                                AbpSubGraph::AnimGraph => asset
                                    .anim_links
                                    .retain(|l| l.from_node != nid && l.to_node != nid),
                                AbpSubGraph::EventGraph => asset
                                    .event_links
                                    .retain(|l| l.from_node != nid && l.to_node != nid),
                            }
                            close_nm = true;
                        }
                        ui.separator();
                        if ui
                            .button(
                                RichText::new("🗑 Delete Node")
                                    .color(Color32::from_rgb(235, 92, 92)),
                            )
                            .clicked()
                        {
                            delete_node(asset, graph_ui.sub_graph, nid);
                            if graph_ui.selected_node == Some(nid) {
                                graph_ui.selected_node = None;
                            }
                            close_nm = true;
                        }
                        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                            close_nm = true;
                        }
                    });
            });
        if close_nm {
            graph_ui.node_menu = None;
        }
    }
}
