//! UE5-Style Blueprint Editor Left Sidebar (`blueprint_editor/left_panels.rs`).
//! Renders two distinct stacked panels matching Unreal Engine 5:
//! 1. `Components` panel (top): `+ Add`, `Search`, `BP_Name (Self)` hierarchy, type badges & eye toggles.
//! 2. `My Blueprint` panel (bottom): `+ Add`, `Search`, `GRAPHS` (EventGraph + Construction Script),
//!    `FUNCTIONS` (with `Override v` menu), `INTERFACES`, `MACROS`, `VARIABLES` (with UE5 type pills
//!    & Instance Editable eye toggle), and `EVENT DISPATCHERS`.

use super::{type_picker, ActiveGraphTab, BlueprintEditorState, BpSelection};
use crate::blueprint_palette::pin_color;
use crate::{theme, ue5_panels};
use egui::{Color32, Rounding};
use engine_core::EngineContext;
use engine_scripting::{
    BlueprintComponentKind, BlueprintGraph, BlueprintNodeKind, BlueprintVariable, CompileStatus,
    PinType, VariableContainer,
};

fn draw_ue5_panel_header(
    ui: &mut egui::Ui,
    glyph: &str,
    title: &str,
    accent: Color32,
    count: Option<usize>,
) {
    let resp = egui::Frame::none()
        .fill(Color32::from_rgb(27, 30, 38))
        .stroke(egui::Stroke::new(1.0_f32, Color32::from_rgb(42, 47, 58)))
        .inner_margin(egui::Margin::symmetric(8.0, 4.5))
        .rounding(Rounding {
            nw: 5.0,
            ne: 5.0,
            sw: 0.0,
            se: 0.0,
        })
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.colored_label(accent, egui::RichText::new(glyph).size(11.5).strong());
                ui.label(
                    egui::RichText::new(title)
                        .size(11.5)
                        .strong()
                        .color(Color32::from_rgb(232, 236, 244)),
                );
                if let Some(n) = count {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        egui::Frame::none()
                            .fill(accent.linear_multiply(0.24))
                            .rounding(Rounding::same(8.0))
                            .inner_margin(egui::Margin::symmetric(6.0, 0.5))
                            .show(ui, |ui| {
                                ui.label(
                                    egui::RichText::new(n.to_string())
                                        .size(9.5)
                                        .strong()
                                        .color(Color32::WHITE),
                                );
                            });
                    });
                }
            });
        });
    let r = resp.response.rect;
    ui.painter().line_segment(
        [
            egui::pos2(r.left() + 2.0, r.top() + 0.5),
            egui::pos2(r.right() - 2.0, r.top() + 0.5),
        ],
        egui::Stroke::new(1.5_f32, accent.linear_multiply(0.75)),
    );
}

fn section_accent(title: &str) -> Color32 {
    match title {
        "GRAPHS" => Color32::from_rgb(64, 156, 248),
        "FUNCTIONS" => Color32::from_rgb(76, 206, 134),
        "INTERFACES" => Color32::from_rgb(174, 118, 248),
        "MACROS" => Color32::from_rgb(92, 202, 236),
        "VARIABLES" => Color32::from_rgb(242, 188, 68),
        "EVENT DISPATCHERS" => Color32::from_rgb(222, 102, 188),
        _ => theme::UE5_ACCENT,
    }
}

fn draw_ue5_section_bar(ui: &mut egui::Ui, title: &str, add_tooltip: &str, on_add: &mut bool) {
    let accent = section_accent(title);
    let resp = egui::Frame::none()
        .fill(Color32::from_rgb(25, 28, 35))
        .stroke(egui::Stroke::new(0.8_f32, Color32::from_rgb(38, 43, 54)))
        .inner_margin(egui::Margin::symmetric(7.0, 2.5))
        .rounding(Rounding::same(3.0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.add_space(2.0);
                ui.label(
                    egui::RichText::new(title)
                        .size(9.8)
                        .strong()
                        .color(Color32::from_rgb(186, 196, 212)),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new("+").size(10.5).strong().color(accent),
                            )
                            .fill(Color32::from_rgb(34, 38, 48))
                            .rounding(Rounding::same(3.0))
                            .min_size(egui::vec2(17.0, 15.0)),
                        )
                        .on_hover_text(add_tooltip)
                        .clicked()
                    {
                        *on_add = true;
                    }
                });
            });
        });
    let r = resp.response.rect;
    ui.painter().rect_filled(
        egui::Rect::from_min_size(r.min, egui::vec2(2.6, r.height())),
        Rounding::same(1.5),
        accent,
    );
}

pub(super) fn draw_bp_left_sidebar(
    ui: &mut egui::Ui,
    graph: &mut BlueprintGraph,
    state: &mut BlueprintEditorState,
    ctx: &EngineContext,
    body_h: f32,
    spawn_node_req: &mut Option<(String, BlueprintNodeKind)>,
) {
    // 1. TOP PANEL: UE5 `Components`
    if state.allow_viewport {
        draw_ue5_panel_header(
            ui,
            "◈",
            "Components",
            Color32::from_rgb(64, 168, 248),
            Some(graph.components.len()),
        );
        let comp_h = (body_h * 0.34).clamp(115.0, 235.0);
        egui::Frame::none()
            .fill(Color32::from_rgb(17, 19, 25))
            .stroke(egui::Stroke::new(1.0_f32, Color32::from_rgb(38, 43, 54)))
            .inner_margin(egui::Margin::same(5.0))
            .show(ui, |ui| {
                // `+ Add` + `Search` bar (matches Image 3!)
                ui.horizontal(|ui| {
                    ui.scope(|ui| {
                        ui.visuals_mut().widgets.inactive.weak_bg_fill = theme::UE5_ADD_GREEN;
                        ui.visuals_mut().widgets.hovered.weak_bg_fill = Color32::from_rgb(56, 168, 92);
                        ui.menu_button(
                            egui::RichText::new("+ Add").small().strong().color(Color32::WHITE),
                            |ui| {
                                ui.set_min_width(190.0);
                                ui.small(
                                    egui::RichText::new("COMMON COMPONENTS")
                                        .strong()
                                        .color(theme::UE5_ACCENT),
                                );
                                ui.separator();
                                let parent_id = match state.selection {
                                    BpSelection::Component(cid) => Some(cid),
                                    _ => graph.components.first().map(|c| c.id),
                                };
                                for &kind in BlueprintComponentKind::addable_kinds() {
                                    let lbl = format!("{}  {}", kind.icon(), kind.display_name());
                                    if ui.button(lbl).clicked() {
                                        state.push_root_undo(graph);
                                        let new_id = graph.add_component(kind, parent_id);
                                        state.selection = BpSelection::Component(new_id);
                                        ui.close_menu();
                                    }
                                }
                                ui.separator();
                                ui.small(
                                    egui::RichText::new("CUSTOM BLUEPRINT COMPONENTS")
                                        .strong()
                                        .color(Color32::from_rgb(234, 152, 68)),
                                );
                                let custom_comp_bps: Vec<String> = {
                                    let reg = ctx.classes.read();
                                    let mut list: Vec<String> = reg
                                        .classes
                                        .iter()
                                        .filter(|(cname, _)| {
                                            let s = cname.as_str();
                                            s != graph.name.as_str()
                                                && !matches!(
                                                    s,
                                                    "ActorComponent"
                                                        | "SceneComponent"
                                                        | "StaticMeshComponent"
                                                        | "SkeletalMeshComponent"
                                                        | "CameraComponent"
                                                        | "LightComponent"
                                                        | "PointLightComponent"
                                                        | "SpotLightComponent"
                                                        | "AudioComponent"
                                                        | "BoxComponent"
                                                        | "SphereComponent"
                                                        | "CapsuleComponent"
                                                        | "SpringArmComponent"
                                                )
                                                && (reg.is_a(s, "ActorComponent") || reg.is_a(s, "SceneComponent"))
                                        })
                                        .map(|(cname, _)| cname.clone())
                                        .collect();
                                    list.sort();
                                    list
                                };
                                if custom_comp_bps.is_empty() {
                                    ui.small(
                                        egui::RichText::new("  (Crea un ActorComponent nel Content Browser)")
                                            .color(Color32::from_rgb(130, 138, 150)),
                                    );
                                } else {
                                    for bp_cname in custom_comp_bps {
                                        if ui.button(format!("🧩  {}", bp_cname)).clicked() {
                                            state.push_root_undo(graph);
                                            let new_id = graph.add_custom_blueprint_component(&bp_cname, parent_id);
                                            state.selection = BpSelection::Component(new_id);
                                            ui.close_menu();
                                        }
                                    }
                                }
                            },
                        );
                    });
                    ui.add(
                        egui::TextEdit::singleline(&mut state.comp_search)
                            .hint_text("Search components...")
                            .desired_width(ui.available_width()),
                    );
                });
                ui.add_space(4.0);

                egui::ScrollArea::vertical()
                    .id_salt("ue5_bp_components_scroll")
                    .max_height((comp_h - 32.0).max(65.0))
                    .show(ui, |ui| {
                        // Self root row (`BP_Name (Self)`)
                        let self_sel = state.selection == BpSelection::ClassDefaults;
                        let self_resp = egui::Frame::none()
                            .fill(if self_sel { Color32::from_rgb(28, 66, 114) } else { Color32::from_rgb(23, 27, 35) })
                            .rounding(Rounding::same(3.5))
                            .inner_margin(egui::Margin::symmetric(6.0, 2.5))
                            .show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.colored_label(Color32::from_rgb(72, 178, 255), "◆");
                                    if ui
                                        .selectable_label(
                                            false,
                                            egui::RichText::new(format!("{} (Self)", graph.name))
                                                .size(11.0)
                                                .strong()
                                                .color(if self_sel { Color32::WHITE } else { Color32::from_rgb(220, 226, 238) }),
                                        )
                                        .clicked()
                                    {
                                        state.selection = BpSelection::ClassDefaults;
                                    }
                                });
                            });
                        if self_sel {
                            let r = self_resp.response.rect;
                            ui.painter().rect_filled(egui::Rect::from_min_size(r.min, egui::vec2(2.6, r.height())), Rounding::same(1.5), theme::UE5_ACCENT);
                        }
                        ui.add_space(2.0);

                        let q = state.comp_search.trim().to_lowercase();
                        let mut del_comp: Option<u64> = None;
                        let root_id = graph.components.first().map(|c| c.id);
                        let comps_snap: Vec<(u64, String, BlueprintComponentKind, Option<u64>, bool)> = graph
                            .components
                            .iter()
                            .map(|c| (c.id, c.name.clone(), c.kind, c.parent_id, c.visible))
                            .collect();

                        for (cid, cname, ckind, parent_id, is_vis) in comps_snap {
                            if !q.is_empty() && !cname.to_lowercase().contains(&q) {
                                continue;
                            }
                            let is_root = root_id == Some(cid);
                            let depth = if is_root {
                                1
                            } else if parent_id == root_id || parent_id.is_none() {
                                2
                            } else {
                                3
                            };
                            let is_sel = state.selection == BpSelection::Component(cid);
                            let row_resp = egui::Frame::none()
                                .fill(if is_sel { Color32::from_rgb(28, 66, 114) } else { Color32::TRANSPARENT })
                                .rounding(Rounding::same(3.0))
                                .inner_margin(egui::Margin::symmetric(3.0, 1.5))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.add_space(depth as f32 * 8.0);
                                        if ui
                                            .selectable_label(
                                                false,
                                                egui::RichText::new(&cname).size(10.8).color(if is_sel {
                                                    Color32::WHITE
                                                } else if is_vis {
                                                    Color32::from_rgb(206, 214, 226)
                                                } else {
                                                    Color32::from_rgb(112, 118, 130)
                                                }),
                                            )
                                            .clicked()
                                        {
                                            state.selection = BpSelection::Component(cid);
                                        }
                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                            ui.spacing_mut().item_spacing.x = 3.0;
                                            if !is_root
                                                && ui
                                                    .small_button("✕")
                                                    .on_hover_text("Rimuovi componente (Del)")
                                                    .clicked()
                                            {
                                                del_comp = Some(cid);
                                            }
                                            if ue5_panels::draw_eye_toggle_button(ui, is_vis) {
                                                if let Some(c) = graph.components.iter_mut().find(|c| c.id == cid) {
                                                    c.visible = !c.visible;
                                                }
                                            }
                                            if ui
                                                .small_button("Get")
                                                .on_hover_text("Crea nodo Get per questo Componente nell'EventGraph")
                                                .clicked()
                                            {
                                                state.active_tab = ActiveGraphTab::EventGraph;
                                                *spawn_node_req = Some((
                                                    format!("Get {}", cname),
                                                    BlueprintNodeKind::GetVariable { name: cname.clone() },
                                                ));
                                            }
                                        });
                                    });
                                });
                            if is_sel {
                                let r = row_resp.response.rect;
                                ui.painter().rect_filled(egui::Rect::from_min_size(r.min, egui::vec2(2.5, r.height())), Rounding::same(1.5), theme::UE5_ACCENT);
                            }
                            let _ = ckind;
                        }
                        if let Some(cid) = del_comp {
                            state.push_root_undo(graph);
                            if graph.remove_component(cid) && state.selection == BpSelection::Component(cid) {
                                state.selection = BpSelection::ClassDefaults;
                            }
                        }
                    });
            });
        ui.add_space(5.0);
    }

    // 2. BOTTOM PANEL: UE5 `My Blueprint`
    let my_bp_total =
        graph.functions.len() + graph.macros.len() + graph.var_defs.len() + graph.dispatchers.len();
    draw_ue5_panel_header(
        ui,
        "❖",
        "My Blueprint",
        Color32::from_rgb(168, 112, 246),
        Some(my_bp_total),
    );
    egui::Frame::none()
        .fill(Color32::from_rgb(17, 19, 25))
        .stroke(egui::Stroke::new(1.0_f32, Color32::from_rgb(38, 43, 54)))
        .inner_margin(egui::Margin::same(5.0))
        .show(ui, |ui| {
            // `+ Add` + `Search` bar (matches Image 3!)
            ui.horizontal(|ui| {
                ui.menu_button(
                    egui::RichText::new("+ Add").small().strong().color(Color32::from_rgb(218, 224, 236)),
                    |ui| {
                        if ui.button("  + Variable").clicked() {
                            let name = format!("NewVar_{}", graph.var_defs.len() + 1);
                            graph.add_variable(BlueprintVariable::new(name.clone(), PinType::Float));
                            state.selection = BpSelection::Variable(name);
                            ui.close_menu();
                        }
                        if ui.button("  + Function").clicked() {
                            let name = format!("NewFunction_{}", graph.functions.len() + 1);
                            state.push_root_undo(graph);
                            graph.add_function(name.clone());
                            state.active_tab = ActiveGraphTab::Function(name.clone());
                            state.selection = BpSelection::Function(name);
                            ui.close_menu();
                        }
                        if ui.button("  + Macro").clicked() {
                            let name = format!("NewMacro_{}", graph.macros.len() + 1);
                            state.push_root_undo(graph);
                            graph.add_macro(name.clone());
                            state.active_tab = ActiveGraphTab::Macro(name.clone());
                            state.selection = BpSelection::Macro(name);
                            ui.close_menu();
                        }
                        if ui.button("  + Event Dispatcher").clicked() {
                            let name = format!("OnEvent_{}", graph.dispatchers.len() + 1);
                            graph.add_dispatcher(name);
                            ui.close_menu();
                        }
                        if ui.button("  ⚙ Manage Interfaces (BPI)").clicked() {
                            state.selection = BpSelection::ClassSettings;
                            ui.close_menu();
                        }
                    },
                );
                ui.add(
                    egui::TextEdit::singleline(&mut state.my_bp_search)
                        .hint_text("Search My Blueprint...")
                        .desired_width(ui.available_width()),
                );
            });
            ui.add_space(4.0);

            let q = state.my_bp_search.trim().to_lowercase();
            egui::ScrollArea::vertical()
                .id_salt("ue5_my_bp_scroll")
                .show(ui, |ui| {
                    // 2a. GRAPHS (EventGraph + UE5 Additional Event Graphs via `+`!)
                    let mut add_g = false;
                    draw_ue5_section_bar(ui, "GRAPHS", "Crea nuovo Event Graph", &mut add_g);
                    if add_g {
                        let mut idx = 0usize;
                        let mut name = format!("NewGraph_{}", idx);
                        while graph.extra_graphs.iter().any(|g| g.name == name) {
                            idx += 1;
                            name = format!("NewGraph_{}", idx);
                        }
                        state.push_root_undo(graph);
                        graph.add_event_graph(name.clone());
                        state.active_tab = ActiveGraphTab::SubGraph(name.clone());
                        state.selection = BpSelection::SubGraph(name);
                        state.dragging_pin = None;
                        state.node_menu = None;
                    }
                    if q.is_empty() || "eventgraph".contains(&q) {
                        let is_ev = state.active_tab == ActiveGraphTab::EventGraph;
                        if ui.selectable_label(is_ev, "  📐 EventGraph").clicked() {
                            state.active_tab = ActiveGraphTab::EventGraph;
                            state.dragging_pin = None;
                            state.node_menu = None;
                        }
                    }
                    let extra_graph_names: Vec<String> = graph.extra_graphs.iter().map(|g| g.name.clone()).collect();
                    let mut del_sg: Option<String> = None;
                    for sg_name in extra_graph_names {
                        if !q.is_empty() && !sg_name.to_lowercase().contains(&q) {
                            continue;
                        }
                        ui.horizontal(|ui| {
                            let is_sg = state.active_tab == ActiveGraphTab::SubGraph(sg_name.clone());
                            if ui.selectable_label(is_sg, format!("  📐 {}", sg_name)).clicked() {
                                state.active_tab = ActiveGraphTab::SubGraph(sg_name.clone());
                                state.selection = BpSelection::SubGraph(sg_name.clone());
                                state.dragging_pin = None;
                                state.node_menu = None;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.small_button("✕").on_hover_text("Elimina grafo").clicked() {
                                    del_sg = Some(sg_name.clone());
                                }
                            });
                        });
                    }
                    if let Some(rm) = del_sg {
                        state.push_root_undo(graph);
                        graph.delete_event_graph(&rm);
                        if state.active_tab == ActiveGraphTab::SubGraph(rm.clone()) {
                            state.active_tab = ActiveGraphTab::EventGraph;
                        }
                        if state.selection == BpSelection::SubGraph(rm) {
                            state.selection = BpSelection::ClassDefaults;
                        }
                    }
                    ui.add_space(4.0);

                    // 2b. FUNCTIONS (UE5 style: `Construction Script` at top + user functions + `Override ▾`!)
                    egui::Frame::none()
                        .fill(Color32::from_rgb(28, 31, 37))
                        .inner_margin(egui::Margin::symmetric(6.0, 2.0))
                        .rounding(Rounding::same(2.0))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new("FUNCTIONS")
                                        .size(10.5)
                                        .strong()
                                        .color(Color32::from_rgb(172, 182, 198)),
                                );
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui.small_button("+").on_hover_text("Nuova Funzione").clicked() {
                                        let mut idx = graph.functions.iter().filter(|f| f.name != "ConstructionScript").count() + 1;
                                        let mut name = format!("NewFunction_{}", idx);
                                        while graph.functions.iter().any(|f| f.name == name) {
                                            idx += 1;
                                            name = format!("NewFunction_{}", idx);
                                        }
                                        state.push_root_undo(graph);
                                        graph.add_function(name.clone());
                                        state.active_tab = ActiveGraphTab::Function(name.clone());
                                        state.selection = BpSelection::Function(name);
                                    }
                                    let ov_count: usize = collect_class_overrides(graph, ctx)
                                        .iter()
                                        .map(|(_, items)| items.len())
                                        .sum();
                                    ui.menu_button(
                                        egui::RichText::new(format!("{} Override ▾", ov_count)).size(10.0),
                                        |ui| {
                                            ui.set_min_width(235.0);
                                            ui.small(
                                                egui::RichText::new(format!(
                                                    "Override disponibili ({}):",
                                                    graph.parent_class
                                                ))
                                                .strong()
                                                .color(Color32::from_rgb(172, 198, 232)),
                                            );
                                            ui.separator();
                                            let groups = collect_class_overrides(graph, ctx);
                                            egui::ScrollArea::vertical()
                                                .id_salt("bp_overrides_scroll")
                                                .max_height(340.0)
                                                .show(ui, |ui| {
                                                    for (grp_name, items) in groups {
                                                        ui.label(
                                                            egui::RichText::new(&grp_name)
                                                                .size(10.0)
                                                                .strong()
                                                                .color(Color32::from_rgb(126, 178, 224)),
                                                        );
                                                        for ov in items {
                                                            let already = graph.functions.iter().any(|f| f.name == ov.name);
                                                            let lbl = if already {
                                                                format!("✓  f  {}", ov.name)
                                                            } else {
                                                                format!("   f  {}", ov.name)
                                                            };
                                                            if ui
                                                                .button(lbl)
                                                                .on_hover_text(ov.tooltip)
                                                                .clicked()
                                                            {
                                                                if !already {
                                                                    state.push_root_undo(graph);
                                                                    graph.add_function(&ov.name);
                                                                    if let Some(f) = graph.functions.iter_mut().find(|f| f.name == ov.name) {
                                                                        f.category = format!("Override | {}", grp_name);
                                                                        f.inputs = ov.inputs.clone();
                                                                        f.outputs = ov.outputs.clone();
                                                                    }
                                                                }
                                                                state.active_tab = ActiveGraphTab::Function(ov.name.clone());
                                                                state.selection = BpSelection::Function(ov.name);
                                                                ui.close_menu();
                                                            }
                                                        }
                                                        ui.add_space(3.0);
                                                    }
                                                });
                                        },
                                    );
                                });
                            });
                        });
                    // UE5-style Construction Script lives inside FUNCTIONS (pinned at top, non-deletable)
                    if q.is_empty() || "construction script".contains(&q) || "constructionscript".contains(&q) {
                        let is_cs = state.active_tab == ActiveGraphTab::Function("ConstructionScript".into());
                        ui.horizontal(|ui| {
                            ui.colored_label(Color32::from_rgb(214, 166, 72), "🔧");
                            if ui.selectable_label(is_cs, "Construction Script").clicked() {
                                if !graph.functions.iter().any(|f| f.name == "ConstructionScript") {
                                    state.push_root_undo(graph);
                                    graph.add_function("ConstructionScript");
                                }
                                state.active_tab = ActiveGraphTab::Function("ConstructionScript".into());
                                state.selection = BpSelection::Function("ConstructionScript".into());
                                state.dragging_pin = None;
                                state.node_menu = None;
                            }
                        });
                    }
                    let fn_names: Vec<String> = graph
                        .functions
                        .iter()
                        .map(|f| f.name.clone())
                        .filter(|n| n != "ConstructionScript")
                        .collect();
                    let mut del_fn = None;
                    for fname in fn_names {
                        if !q.is_empty() && !fname.to_lowercase().contains(&q) {
                            continue;
                        }
                        ui.horizontal(|ui| {
                            ui.colored_label(Color32::from_rgb(72, 145, 235), "f");
                            let sel = state.selection == BpSelection::Function(fname.clone())
                                || state.active_tab == ActiveGraphTab::Function(fname.clone());
                            if ui.selectable_label(sel, &fname).clicked() {
                                state.active_tab = ActiveGraphTab::Function(fname.clone());
                                state.selection = BpSelection::Function(fname.clone());
                                state.dragging_pin = None;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.small_button("✕").clicked() {
                                    del_fn = Some(fname.clone());
                                }
                                if ui.small_button("Call").on_hover_text("Inserisci nodo CallFunction").clicked() {
                                    *spawn_node_req = Some((
                                        format!("Call {}", fname),
                                        BlueprintNodeKind::CallFunction { function_name: fname.clone() },
                                    ));
                                }
                            });
                        });
                    }
                    if let Some(df) = del_fn {
                        state.push_root_undo(graph);
                        graph.functions.retain(|f| f.name != df);
                        graph.compile_report.status = CompileStatus::Dirty;
                        if state.active_tab == ActiveGraphTab::Function(df) {
                            state.switch_graph_tab(ActiveGraphTab::EventGraph);
                        }
                    }
                    ui.add_space(4.0);

                    // 2c. INTERFACES (UE5 BPI — Decoupled Inter-Class Communication)
                    let mut open_iface_settings = false;
                    draw_ue5_section_bar(ui, "INTERFACES", "Aggiungi Interfaccia BPI in Class Settings", &mut open_iface_settings);
                    if open_iface_settings {
                        state.selection = BpSelection::ClassSettings;
                    }
                    let reg_ifaces = ctx.classes.read().interfaces.clone();
                    if graph.implemented_interfaces.is_empty() {
                        ui.small(
                            egui::RichText::new("  (Nessuna BPI implementata — clicca +)")
                                .color(Color32::from_rgb(122, 130, 142)),
                        );
                    } else {
                        let ifaces = graph.implemented_interfaces.clone();
                        for iname in &ifaces {
                            if !q.is_empty() && !iname.to_lowercase().contains(&q) {
                                continue;
                            }
                            ui.small(
                                egui::RichText::new(format!("  🔌 {}", iname))
                                    .strong()
                                    .color(Color32::from_rgb(86, 214, 224)),
                            );
                            if let Some(bpi) = reg_ifaces.get(iname) {
                                for m in &bpi.methods {
                                    let is_impl = graph.has_interface_event(iname, &m.name);
                                    ui.horizontal(|ui| {
                                        ui.add_space(10.0);
                                        ui.colored_label(
                                            if is_impl { Color32::from_rgb(84, 212, 136) } else { Color32::from_rgb(138, 142, 152) },
                                            if is_impl { "✓" } else { "○" },
                                        ).on_hover_text(if is_impl { "Evento BPI implementato nell'EventGraph" } else { "Non ancora implementato — clicca +Ev" });
                                        ui.small(&m.name);
                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                            if ui.small_button("+Ev").on_hover_text("Implementa Evento BPI nell'EventGraph").clicked() {
                                                state.active_tab = ActiveGraphTab::EventGraph;
                                                *spawn_node_req = Some((
                                                    format!("Event {}::{}", iname, m.name),
                                                    BlueprintNodeKind::EventOnInterfaceMessage {
                                                        interface_name: iname.clone(),
                                                        function_name: m.name.clone(),
                                                    },
                                                ));
                                            }
                                            if ui.small_button("Msg").on_hover_text("Invia messaggio BPI (Disaccoppiato)").clicked() {
                                                state.active_tab = ActiveGraphTab::EventGraph;
                                                *spawn_node_req = Some((
                                                    format!("Send {}::{}", iname, m.name),
                                                    BlueprintNodeKind::SendInterfaceMessage {
                                                        interface_name: iname.clone(),
                                                        function_name: m.name.clone(),
                                                        target_entity: String::new(),
                                                    },
                                                ));
                                            }
                                            if ui.small_button("?").on_hover_text("Does Implement Interface?").clicked() {
                                                state.active_tab = ActiveGraphTab::EventGraph;
                                                *spawn_node_req = Some((
                                                    format!("Implements {}?", iname),
                                                    BlueprintNodeKind::DoesImplementInterface {
                                                        interface_name: iname.clone(),
                                                        target_entity: String::new(),
                                                    },
                                                ));
                                            }
                                        });
                                    });
                                }
                            }
                        }
                    }
                    // Decoupled UE5 Interface Messages: send ANY registered BPI message without implementing it!
                    let external_bpis: Vec<_> = reg_ifaces
                        .iter()
                        .filter(|(iname, _)| !graph.implemented_interfaces.contains(*iname))
                        .collect();
                    if !external_bpis.is_empty() {
                        egui::CollapsingHeader::new(
                            egui::RichText::new("📡 Messaggi BPI Esterni (Send senza Implementare)")
                                .small()
                                .color(Color32::from_rgb(138, 198, 212)),
                        )
                        .id_salt("bp_ext_bpi_msgs")
                        .default_open(false)
                        .show(ui, |ui| {
                            for (iname, bpi) in &external_bpis {
                                if !q.is_empty() && !iname.to_lowercase().contains(&q) {
                                    continue;
                                }
                                ui.small(egui::RichText::new(format!("  {}", iname)).color(Color32::from_rgb(108, 186, 204)));
                                for m in &bpi.methods {
                                    ui.horizontal(|ui| {
                                        ui.add_space(10.0);
                                        ui.small(&m.name);
                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                            if ui.small_button("Msg").on_hover_text("Invia messaggio BPI a qualsiasi Actor senza Cast").clicked() {
                                                state.active_tab = ActiveGraphTab::EventGraph;
                                                *spawn_node_req = Some((
                                                    format!("Send {}::{}", iname, m.name),
                                                    BlueprintNodeKind::SendInterfaceMessage {
                                                        interface_name: (*iname).clone(),
                                                        function_name: m.name.clone(),
                                                        target_entity: String::new(),
                                                    },
                                                ));
                                            }
                                            if ui.small_button("?").on_hover_text("Does Implement Interface?").clicked() {
                                                state.active_tab = ActiveGraphTab::EventGraph;
                                                *spawn_node_req = Some((
                                                    format!("Implements {}?", iname),
                                                    BlueprintNodeKind::DoesImplementInterface {
                                                        interface_name: (*iname).clone(),
                                                        target_entity: String::new(),
                                                    },
                                                ));
                                            }
                                        });
                                    });
                                }
                            }
                        });
                    }
                    ui.add_space(4.0);

                    // 2d. MACROS
                    let mut add_mac = false;
                    draw_ue5_section_bar(ui, "MACROS", "Nuova Macro", &mut add_mac);
                    if add_mac {
                        let name = format!("NewMacro_{}", graph.macros.len() + 1);
                        state.push_root_undo(graph);
                        graph.add_macro(name.clone());
                        state.active_tab = ActiveGraphTab::Macro(name.clone());
                        state.selection = BpSelection::Macro(name);
                    }
                    let mac_names: Vec<String> = graph.macros.iter().map(|m| m.name.clone()).collect();
                    let mut del_mac = None;
                    for mname in mac_names {
                        if !q.is_empty() && !mname.to_lowercase().contains(&q) {
                            continue;
                        }
                        ui.horizontal(|ui| {
                            ui.colored_label(Color32::from_rgb(165, 175, 190), "M");
                            let sel = state.selection == BpSelection::Macro(mname.clone())
                                || state.active_tab == ActiveGraphTab::Macro(mname.clone());
                            if ui.selectable_label(sel, &mname).clicked() {
                                state.active_tab = ActiveGraphTab::Macro(mname.clone());
                                state.selection = BpSelection::Macro(mname.clone());
                                state.dragging_pin = None;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.small_button("✕").clicked() {
                                    del_mac = Some(mname.clone());
                                }
                                if ui.small_button("Call").on_hover_text("Inserisci nodo CallMacro").clicked() {
                                    *spawn_node_req = Some((
                                        format!("Macro {}", mname),
                                        BlueprintNodeKind::CallMacro { macro_name: mname.clone() },
                                    ));
                                }
                            });
                        });
                    }
                    if let Some(dm) = del_mac {
                        state.push_root_undo(graph);
                        graph.macros.retain(|m| m.name != dm);
                        graph.compile_report.status = CompileStatus::Dirty;
                        if state.active_tab == ActiveGraphTab::Macro(dm) {
                            state.switch_graph_tab(ActiveGraphTab::EventGraph);
                        }
                    }
                    ui.add_space(4.0);

                    // 2e. VARIABLES (Authentic UE5 1.PNG style: Name | Container Pill + Type Name | Eye, Drag-to-Graph for Get/Set!)
                    let mut add_var = false;
                    draw_ue5_section_bar(ui, "VARIABLES", "Nuova Variabile", &mut add_var);
                    if add_var {
                        let name = format!("NewVar_{}", graph.var_defs.len() + 1);
                        graph.add_variable(BlueprintVariable::new(name.clone(), PinType::Float));
                        state.selection = BpSelection::Variable(name);
                    }
                    let mut toggle_eye: Option<String> = None;
                    let vars_snap: Vec<(String, PinType, VariableContainer, String, bool)> = graph
                        .var_defs
                        .iter()
                        .map(|v| (v.name.clone(), v.var_type, v.container, v.display_type_label(), v.instance_editable))
                        .collect();
                    for (vname, vtype, vcontainer, vlabel, editable) in vars_snap {
                        if !q.is_empty() && !vname.to_lowercase().contains(&q) {
                            continue;
                        }
                        let sel = state.selection == BpSelection::Variable(vname.clone());
                        let row_w = ui.available_width();
                        let (row_rect, row_resp) = ui.allocate_exact_size(egui::vec2(row_w, 22.0), egui::Sense::click_and_drag());
                        let hovered = row_resp.hovered();
                        let bg = if sel {
                            Color32::from_rgb(10, 114, 224) // Exact UE5 bright blue row highlight (1.PNG)
                        } else if hovered {
                            Color32::from_rgb(30, 34, 44)
                        } else {
                            Color32::TRANSPARENT
                        };
                        let p = ui.painter_at(row_rect);
                        if bg != Color32::TRANSPARENT {
                            p.rect_filled(row_rect, Rounding::same(2.0), bg);
                        }

                        // Far-right Eye toggle hit rect
                        let eye_rect = egui::Rect::from_center_size(
                            egui::pos2(row_rect.right() - 10.0, row_rect.center().y),
                            egui::vec2(16.0, 16.0),
                        );
                        let eye_resp = ui.interact(eye_rect, ui.id().with(("bp_var_eye", &vname)), egui::Sense::click());
                        let eye_col = if editable {
                            if sel { Color32::WHITE } else { Color32::from_rgb(220, 226, 236) }
                        } else {
                            Color32::from_rgb(92, 98, 112)
                        };
                        ue5_panels::paint_ui_icon(
                            &p,
                            eye_rect.shrink(1.0),
                            if editable { ue5_panels::UiIconKind::EyeOpen } else { ue5_panels::UiIconKind::EyeClosed },
                            eye_col,
                        );
                        let eye_clicked = eye_resp.on_hover_text("Instance Editable (esposta nei Details del livello)").clicked();
                        if eye_clicked {
                            toggle_eye = Some(vname.clone());
                        }

                        // Right-middle: UE5 Container Icon + Type Name (exact 1.PNG!)
                        let short_ty = if vlabel.len() > 11 { format!("{}…", &vlabel[..10]) } else { vlabel.clone() };
                        let type_col_x = (row_rect.right() - 94.0).max(row_rect.left() + 76.0);
                        let pill_rect = egui::Rect::from_center_size(
                            egui::pos2(type_col_x + 7.0, row_rect.center().y),
                            egui::vec2(14.0, 12.0),
                        );
                        type_picker::paint_ue5_container_icon_at(&p, pill_rect, vcontainer, pin_color(vtype));
                        p.text(
                            egui::pos2(type_col_x + 19.0, row_rect.center().y),
                            egui::Align2::LEFT_CENTER,
                            &short_ty,
                            egui::FontId::proportional(10.5),
                            if sel { Color32::WHITE } else { Color32::from_rgb(168, 176, 190) },
                        );

                        // Left: Variable Name
                        let max_name_chars = ((type_col_x - row_rect.left() - 12.0) / 6.2).max(4.0) as usize;
                        let name_disp = if vname.chars().count() > max_name_chars {
                            format!("{}…", vname.chars().take(max_name_chars - 1).collect::<String>())
                        } else {
                            vname.clone()
                        };
                        p.text(
                            egui::pos2(row_rect.left() + 8.0, row_rect.center().y),
                            egui::Align2::LEFT_CENTER,
                            name_disp,
                            egui::FontId::proportional(11.0),
                            if sel { Color32::WHITE } else { Color32::from_rgb(218, 224, 236) },
                        );

                        if row_resp.clicked() && !eye_clicked {
                            state.selection = BpSelection::Variable(vname.clone());
                        }
                        if row_resp.drag_started() {
                            state.selection = BpSelection::Variable(vname.clone());
                            state.dragging_variable = Some((vname.clone(), vtype, vcontainer, false));
                            state.var_drop_menu = None;
                        }
                        row_resp.on_hover_text(format!("{} ({} · {})\nTrascina nell'EventGraph per creare Get o Set", vname, vlabel, vcontainer.label()));
                    }
                    if let Some(vn) = toggle_eye {
                        if let Some(vd) = graph.var_defs.iter_mut().find(|v| v.name == vn) {
                            vd.instance_editable = !vd.instance_editable;
                        }
                    }
                    // UE5 Built-in `Self` & Component Variables (1.PNG style with blue capsule + drag-to-graph!)
                    if !graph.components.is_empty() {
                        let comp_vars: Vec<(u64, String)> = graph
                            .components
                            .iter()
                            .filter(|c| q.is_empty() || c.name.to_lowercase().contains(&q) || "components".contains(&q))
                            .map(|c| (c.id, c.name.clone()))
                            .collect();
                        if !comp_vars.is_empty() {
                            egui::CollapsingHeader::new(
                                egui::RichText::new("Components")
                                    .size(11.0)
                                    .strong()
                                    .color(Color32::from_rgb(206, 212, 224)),
                            )
                            .id_salt("my_bp_component_vars")
                            .default_open(true)
                            .show(ui, |ui| {
                                for (cid, cname) in comp_vars {
                                    let is_sel = state.selection == BpSelection::Component(cid);
                                    let row_w = ui.available_width();
                                    let (rr, rresp) = ui.allocate_exact_size(egui::vec2(row_w, 20.0), egui::Sense::click_and_drag());
                                    let bg = if is_sel {
                                        Color32::from_rgb(10, 114, 224)
                                    } else if rresp.hovered() {
                                        Color32::from_rgb(30, 34, 44)
                                    } else {
                                        Color32::TRANSPARENT
                                    };
                                    let p = ui.painter_at(rr);
                                    if bg != Color32::TRANSPARENT {
                                        p.rect_filled(rr, Rounding::same(2.0), bg);
                                    }
                                    let type_col_x = (rr.right() - 80.0).max(rr.left() + 72.0);
                                    let pill_rect = egui::Rect::from_center_size(
                                        egui::pos2(type_col_x + 7.0, rr.center().y),
                                        egui::vec2(14.0, 12.0),
                                    );
                                    type_picker::paint_ue5_container_icon_at(&p, pill_rect, VariableContainer::Single, pin_color(PinType::ObjectRef));
                                    p.text(
                                        egui::pos2(rr.left() + 6.0, rr.center().y),
                                        egui::Align2::LEFT_CENTER,
                                        &cname,
                                        egui::FontId::proportional(10.8),
                                        if is_sel { Color32::WHITE } else { Color32::from_rgb(208, 216, 228) },
                                    );
                                    if rresp.clicked() {
                                        state.selection = BpSelection::Component(cid);
                                    }
                                    if rresp.drag_started() {
                                        state.selection = BpSelection::Component(cid);
                                        state.dragging_variable = Some((cname.clone(), PinType::ObjectRef, VariableContainer::Single, true));
                                        state.var_drop_menu = None;
                                    }
                                    rresp.on_hover_text(format!("Componente '{}' — Trascina nell'EventGraph per creare Get", cname));
                                }
                            });
                        }
                    }
                    ui.add_space(4.0);

                    // 2f. EVENT DISPATCHERS (UE5: Select, Inline Rename, Call, Bind, Assign, Unbind)
                    let mut add_disp = false;
                    draw_ue5_section_bar(ui, "EVENT DISPATCHERS", "Nuovo Event Dispatcher", &mut add_disp);
                    if add_disp {
                        let mut idx = graph.dispatchers.len() + 1;
                        let mut name = format!("OnEvent_{}", idx);
                        while graph.dispatchers.iter().any(|d| d.name == name) {
                            idx += 1;
                            name = format!("OnEvent_{}", idx);
                        }
                        graph.add_dispatcher(name.clone());
                        state.selection = BpSelection::Dispatcher(name.clone());
                        state.dispatcher_rename_buf = name.clone();
                        state.dispatcher_inline_rename = Some(name);
                    }
                    let disp_names: Vec<String> = graph.dispatchers.iter().map(|d| d.name.clone()).collect();
                    let self_bp_name = graph.name.clone();
                    let mut commit_rename: Option<(String, String)> = None;
                    let mut spawn_assign_for: Option<String> = None;
                    for dname in disp_names {
                        if !q.is_empty() && !dname.to_lowercase().contains(&q) {
                            continue;
                        }
                        let is_sel = state.selection == BpSelection::Dispatcher(dname.clone());
                        let is_renaming = state.dispatcher_inline_rename.as_deref() == Some(dname.as_str());
                        ui.horizontal(|ui| {
                            ui.colored_label(Color32::from_rgb(200, 95, 175), "⚡");
                            if is_renaming {
                                let te = ui.add(
                                    egui::TextEdit::singleline(&mut state.dispatcher_rename_buf)
                                        .desired_width(115.0),
                                );
                                if ui.small_button("✓").on_hover_text("Conferma rinomina").clicked()
                                    || (te.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                                {
                                    commit_rename = Some((dname.clone(), state.dispatcher_rename_buf.clone()));
                                    state.dispatcher_inline_rename = None;
                                }
                                if ui.small_button("✕").on_hover_text("Annulla").clicked()
                                    || ui.input(|i| i.key_pressed(egui::Key::Escape))
                                {
                                    state.dispatcher_inline_rename = None;
                                }
                            } else {
                                let resp = ui.selectable_label(is_sel, egui::RichText::new(&dname).small());
                                if resp.clicked() {
                                    state.selection = BpSelection::Dispatcher(dname.clone());
                                    state.dispatcher_rename_buf = dname.clone();
                                }
                                if resp.double_clicked() {
                                    state.selection = BpSelection::Dispatcher(dname.clone());
                                    state.dispatcher_rename_buf = dname.clone();
                                    state.dispatcher_inline_rename = Some(dname.clone());
                                }
                                resp.context_menu(|ui| {
                                    if ui.button("✎ Rinomina Event Dispatcher").clicked() {
                                        state.selection = BpSelection::Dispatcher(dname.clone());
                                        state.dispatcher_rename_buf = dname.clone();
                                        state.dispatcher_inline_rename = Some(dname.clone());
                                        ui.close_menu();
                                    }
                                    ui.separator();
                                    if ui.button("⚡ Call (Broadcast)").clicked() {
                                        state.active_tab = ActiveGraphTab::EventGraph;
                                        *spawn_node_req = Some((
                                            format!("Call {}", dname),
                                            BlueprintNodeKind::CallDispatcher { dispatcher_name: dname.clone() },
                                        ));
                                        ui.close_menu();
                                    }
                                    if ui.button("🔗 Bind Event to Dispatcher").clicked() {
                                        state.active_tab = ActiveGraphTab::EventGraph;
                                        *spawn_node_req = Some((
                                            format!("Bind Event to {}", dname),
                                            BlueprintNodeKind::BindEventToDispatcher {
                                                target_blueprint: self_bp_name.clone(),
                                                dispatcher_name: dname.clone(),
                                                bound_event: format!("{}_Event", dname),
                                            },
                                        ));
                                        ui.close_menu();
                                    }
                                    if ui.button("✨ Assign (Bind + Custom Event)").clicked() {
                                        spawn_assign_for = Some(dname.clone());
                                        ui.close_menu();
                                    }
                                    if ui.button("✂ Unbind Event").clicked() {
                                        state.active_tab = ActiveGraphTab::EventGraph;
                                        *spawn_node_req = Some((
                                            format!("Unbind Event from {}", dname),
                                            BlueprintNodeKind::UnbindEventFromDispatcher {
                                                target_blueprint: self_bp_name.clone(),
                                                dispatcher_name: dname.clone(),
                                                bound_event: format!("{}_Event", dname),
                                            },
                                        ));
                                        ui.close_menu();
                                    }
                                    if ui.button("🧹 Unbind All Events").clicked() {
                                        state.active_tab = ActiveGraphTab::EventGraph;
                                        *spawn_node_req = Some((
                                            format!("Unbind All from {}", dname),
                                            BlueprintNodeKind::UnbindAllFromDispatcher {
                                                target_blueprint: self_bp_name.clone(),
                                                dispatcher_name: dname.clone(),
                                            },
                                        ));
                                        ui.close_menu();
                                    }
                                });
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui.small_button("✎").on_hover_text("Rinomina Event Dispatcher").clicked() {
                                        state.selection = BpSelection::Dispatcher(dname.clone());
                                        state.dispatcher_rename_buf = dname.clone();
                                        state.dispatcher_inline_rename = Some(dname.clone());
                                    }
                                    if ui.small_button("Bind").on_hover_text("Crea Bind + Custom Event (UE5 Assign)").clicked() {
                                        spawn_assign_for = Some(dname.clone());
                                    }
                                    if ui.small_button("Call").on_hover_text("Invia Broadcast (CallDispatcher)").clicked() {
                                        state.active_tab = ActiveGraphTab::EventGraph;
                                        *spawn_node_req = Some((
                                            format!("Call {}", dname),
                                            BlueprintNodeKind::CallDispatcher { dispatcher_name: dname.clone() },
                                        ));
                                    }
                                });
                            }
                        });
                    }
                    if let Some((old_n, new_n)) = commit_rename {
                        if graph.rename_dispatcher(&old_n, &new_n) {
                            state.selection = BpSelection::Dispatcher(new_n.trim().to_string());
                            state.dispatcher_rename_buf = new_n.trim().to_string();
                        }
                    }
                    if let Some(dname) = spawn_assign_for {
                        state.active_tab = ActiveGraphTab::EventGraph;
                        let ev_name = format!("{}_Event", dname);
                        let base_pos = [220.0 - state.pan_offset.x, 180.0 - state.pan_offset.y];
                        let bind_id = graph.add_node(
                            format!("Bind Event to {}", dname),
                            base_pos,
                            BlueprintNodeKind::BindEventToDispatcher {
                                target_blueprint: self_bp_name,
                                dispatcher_name: dname,
                                bound_event: ev_name.clone(),
                            },
                        );
                        let ev_id = graph.add_node(
                            ev_name.clone(),
                            [base_pos[0] - 230.0, base_pos[1] + 95.0],
                            BlueprintNodeKind::EventCustom { event_name: ev_name },
                        );
                        // Auto-wire UE5 red Delegate pin from Custom Event header to Bind Event!
                        graph.connect(ev_id, "delegate_out", bind_id, "event_delegate");
                        state.selection = BpSelection::Node(bind_id);
                    }
                });
        });
}

struct OverrideSpec {
    name: String,
    tooltip: String,
    inputs: Vec<(String, PinType)>,
    outputs: Vec<(String, PinType)>,
}

impl OverrideSpec {
    fn new(
        name: &str,
        tooltip: &str,
        inputs: Vec<(&str, PinType)>,
        outputs: Vec<(&str, PinType)>,
    ) -> Self {
        Self {
            name: name.to_string(),
            tooltip: tooltip.to_string(),
            inputs: inputs
                .into_iter()
                .map(|(n, t)| (n.to_string(), t))
                .collect(),
            outputs: outputs
                .into_iter()
                .map(|(n, t)| (n.to_string(), t))
                .collect(),
        }
    }
}

/// Collects ALL UE5-style overridable functions & lifecycle callbacks for `graph.parent_class`
/// by walking the full `ClassRegistry` inheritance hierarchy + all implemented Blueprint Interfaces.
fn collect_class_overrides(
    graph: &BlueprintGraph,
    ctx: &EngineContext,
) -> Vec<(String, Vec<OverrideSpec>)> {
    let reg = ctx.classes.read();
    let cls = graph.parent_class.as_str();
    let is_a = |base: &str| cls.eq_ignore_ascii_case(base) || reg.is_a(cls, base);

    let mut groups: Vec<(String, Vec<OverrideSpec>)> = Vec::new();

    // 1. UserWidget (UMG Widget Blueprints)
    if is_a("UserWidget") {
        groups.push((
            "UserWidget (UMG)".into(),
            vec![
                OverrideSpec::new(
                    "OnInitialized",
                    "Chiamato una sola volta alla creazione del Widget.",
                    vec![],
                    vec![],
                ),
                OverrideSpec::new(
                    "PreConstruct",
                    "Chiamato sia nel Designer che a runtime prima di Construct.",
                    vec![("IsDesignTime", PinType::Bool)],
                    vec![],
                ),
                OverrideSpec::new(
                    "Construct",
                    "Chiamato quando il Widget viene aggiunto alla Viewport.",
                    vec![],
                    vec![],
                ),
                OverrideSpec::new(
                    "Destruct",
                    "Chiamato quando il Widget viene rimosso dalla Viewport.",
                    vec![],
                    vec![],
                ),
                OverrideSpec::new(
                    "Tick",
                    "Aggiornamento per-frame del Widget.",
                    vec![("DeltaTime", PinType::Float)],
                    vec![],
                ),
                OverrideSpec::new(
                    "OnPaint",
                    "Disegno custom procedurale sul canvas del Widget.",
                    vec![],
                    vec![],
                ),
                OverrideSpec::new(
                    "OnMouseButtonDown",
                    "Pressione tasto mouse sopra il Widget.",
                    vec![("ScreenPos", PinType::Vec3)],
                    vec![("Handled", PinType::Bool)],
                ),
                OverrideSpec::new(
                    "OnMouseButtonUp",
                    "Rilascio tasto mouse sopra il Widget.",
                    vec![("ScreenPos", PinType::Vec3)],
                    vec![("Handled", PinType::Bool)],
                ),
                OverrideSpec::new(
                    "OnMouseMove",
                    "Movimento cursore sopra il Widget.",
                    vec![("ScreenPos", PinType::Vec3)],
                    vec![("Handled", PinType::Bool)],
                ),
                OverrideSpec::new(
                    "OnMouseEnter",
                    "Il cursore entra nei limiti del Widget.",
                    vec![],
                    vec![],
                ),
                OverrideSpec::new(
                    "OnMouseLeave",
                    "Il cursore esce dai limiti del Widget.",
                    vec![],
                    vec![],
                ),
                OverrideSpec::new(
                    "OnKeyDown",
                    "Pressione tasto tastiera con focus sul Widget.",
                    vec![("KeyName", PinType::String)],
                    vec![("Handled", PinType::Bool)],
                ),
                OverrideSpec::new(
                    "OnKeyUp",
                    "Rilascio tasto tastiera con focus sul Widget.",
                    vec![("KeyName", PinType::String)],
                    vec![("Handled", PinType::Bool)],
                ),
                OverrideSpec::new(
                    "OnFocusReceived",
                    "Il Widget riceve il focus tastiera/gamepad.",
                    vec![],
                    vec![],
                ),
                OverrideSpec::new(
                    "OnFocusLost",
                    "Il Widget perde il focus tastiera/gamepad.",
                    vec![],
                    vec![],
                ),
                OverrideSpec::new(
                    "OnVisibilityChanged",
                    "Cambio di visibilità del Widget.",
                    vec![("Visible", PinType::Bool)],
                    vec![],
                ),
            ],
        ));
    }

    // 2. Character (most specific first, UE5 order)
    if is_a("Character") {
        groups.push((
            "Character".into(),
            vec![
                OverrideSpec::new(
                    "OnJumped",
                    "Chiamato quando il Character esegue un salto.",
                    vec![],
                    vec![],
                ),
                OverrideSpec::new(
                    "OnLanded",
                    "Chiamato quando il Character atterra dopo una caduta.",
                    vec![("HitLocation", PinType::Vec3)],
                    vec![],
                ),
                OverrideSpec::new(
                    "OnMovementModeChanged",
                    "Cambio modalità di movimento (Walking, Falling, Swimming, Flying).",
                    vec![
                        ("PrevMovementMode", PinType::String),
                        ("NewMovementMode", PinType::String),
                    ],
                    vec![],
                ),
                OverrideSpec::new(
                    "CanJumpInternal",
                    "Determina se il Character può saltare in questo istante.",
                    vec![],
                    vec![("ReturnValue", PinType::Bool)],
                ),
                OverrideSpec::new(
                    "CanCrouch",
                    "Determina se il Character può accovacciarsi.",
                    vec![],
                    vec![("ReturnValue", PinType::Bool)],
                ),
                OverrideSpec::new(
                    "OnStartCrouch",
                    "Chiamato all'inizio dell'accovacciamento.",
                    vec![("HalfHeightAdjust", PinType::Float)],
                    vec![],
                ),
                OverrideSpec::new(
                    "OnEndCrouch",
                    "Chiamato al termine dell'accovacciamento.",
                    vec![("HalfHeightAdjust", PinType::Float)],
                    vec![],
                ),
                OverrideSpec::new(
                    "OnLaunched",
                    "Chiamato quando viene applicato un impulso di lancio.",
                    vec![("LaunchVelocity", PinType::Vec3)],
                    vec![],
                ),
            ],
        ));
    }

    // 3. Pawn
    if is_a("Pawn") {
        groups.push((
            "Pawn".into(),
            vec![
                OverrideSpec::new(
                    "ReceivePossessed",
                    "Chiamato quando un Controller prende il possesso del Pawn.",
                    vec![("NewController", PinType::ObjectRef)],
                    vec![],
                ),
                OverrideSpec::new(
                    "ReceiveUnpossessed",
                    "Chiamato quando il Pawn non è più posseduto.",
                    vec![("OldController", PinType::ObjectRef)],
                    vec![],
                ),
                OverrideSpec::new(
                    "ReceiveControllerChanged",
                    "Notifica cambio Controller del Pawn.",
                    vec![
                        ("OldController", PinType::ObjectRef),
                        ("NewController", PinType::ObjectRef),
                    ],
                    vec![],
                ),
                OverrideSpec::new(
                    "OnBecomeViewTarget",
                    "Questo Pawn diventa la telecamera attiva.",
                    vec![("PC", PinType::ObjectRef)],
                    vec![],
                ),
                OverrideSpec::new(
                    "OnEndViewTarget",
                    "Questo Pawn non è più la telecamera attiva.",
                    vec![("PC", PinType::ObjectRef)],
                    vec![],
                ),
            ],
        ));
    }

    // 4. PlayerController / AIController / Controller
    if is_a("PlayerController") {
        groups.push((
            "PlayerController".into(),
            vec![
                OverrideSpec::new(
                    "SetupInputComponent",
                    "Configura i binding di input del giocatore.",
                    vec![],
                    vec![],
                ),
                OverrideSpec::new(
                    "OnPlayerCameraUpdated",
                    "Chiamato dopo l'aggiornamento della camera attiva.",
                    vec![("DeltaTime", PinType::Float)],
                    vec![],
                ),
                OverrideSpec::new(
                    "OnTogglePauseMenu",
                    "Chiamato quando il giocatore apre/chiude la pausa.",
                    vec![("Paused", PinType::Bool)],
                    vec![],
                ),
                OverrideSpec::new(
                    "OnViewportResized",
                    "Cambio risoluzione della viewport.",
                    vec![("Width", PinType::Int), ("Height", PinType::Int)],
                    vec![],
                ),
            ],
        ));
    }
    if is_a("AIController") {
        groups.push((
            "AIController".into(),
            vec![
                OverrideSpec::new(
                    "OnMoveCompleted",
                    "Chiamato al completamento di un movimento NavMesh.",
                    vec![("RequestResult", PinType::String)],
                    vec![],
                ),
                OverrideSpec::new(
                    "OnTargetPerceptionUpdated",
                    "Stimolo AI Perception (vista/udito) aggiornato.",
                    vec![("Actor", PinType::ObjectRef), ("Sensed", PinType::Bool)],
                    vec![],
                ),
                OverrideSpec::new(
                    "OnHearingStimulus",
                    "L'AI ha rilevato un rumore (sparo, passi, porta).",
                    vec![("Location", PinType::Vec3), ("Loudness", PinType::Float)],
                    vec![],
                ),
            ],
        ));
    }
    if is_a("Controller") {
        groups.push((
            "Controller".into(),
            vec![
                OverrideSpec::new(
                    "ReceivePossess",
                    "Il Controller prende possesso di un Pawn.",
                    vec![("PossessedPawn", PinType::ObjectRef)],
                    vec![],
                ),
                OverrideSpec::new(
                    "ReceiveUnPossess",
                    "Il Controller rilascia il Pawn posseduto.",
                    vec![("UnpossessedPawn", PinType::ObjectRef)],
                    vec![],
                ),
            ],
        ));
    }

    // 5. GameModeBase
    if is_a("GameModeBase") {
        groups.push((
            "GameModeBase".into(),
            vec![
                OverrideSpec::new(
                    "OnPostLogin",
                    "Chiamato quando un nuovo PlayerController entra in partita.",
                    vec![("NewPlayer", PinType::ObjectRef)],
                    vec![],
                ),
                OverrideSpec::new(
                    "OnLogout",
                    "Chiamato quando un giocatore lascia la partita.",
                    vec![("ExitingController", PinType::ObjectRef)],
                    vec![],
                ),
                OverrideSpec::new(
                    "ChoosePlayerStart",
                    "Seleziona il PlayerStart di spawn per il giocatore.",
                    vec![("Player", PinType::ObjectRef)],
                    vec![("ReturnValue", PinType::ObjectRef)],
                ),
                OverrideSpec::new(
                    "FindPlayerStart",
                    "Cerca un PlayerStart per Tag/Nome.",
                    vec![("IncomingName", PinType::String)],
                    vec![("ReturnValue", PinType::ObjectRef)],
                ),
                OverrideSpec::new(
                    "CanRestartPlayer",
                    "Determina se il giocatore può respawnare.",
                    vec![("Player", PinType::ObjectRef)],
                    vec![("ReturnValue", PinType::Bool)],
                ),
                OverrideSpec::new(
                    "HandleStartingNewPlayer",
                    "Inizializza inventario, camera e spawn del giocatore.",
                    vec![("NewPlayer", PinType::ObjectRef)],
                    vec![],
                ),
            ],
        ));
    }

    // 6. Specialized Actor subclasses
    if is_a("CameraActor") {
        groups.push((
            "CameraActor".into(),
            vec![
                OverrideSpec::new(
                    "OnCameraActivated",
                    "Chiamato quando il Camera Director attiva questa camera.",
                    vec![("TriggerZone", PinType::ObjectRef)],
                    vec![],
                ),
                OverrideSpec::new(
                    "OnCameraDeactivated",
                    "Chiamato quando questa camera viene disattivata.",
                    vec![],
                    vec![],
                ),
                OverrideSpec::new(
                    "CalcCamera",
                    "Calcola FOV/trasformazione personalizzata della camera.",
                    vec![("DeltaTime", PinType::Float)],
                    vec![("OutFOV", PinType::Float)],
                ),
            ],
        ));
    }
    if is_a("TriggerVolume") {
        groups.push((
            "TriggerVolume".into(),
            vec![
                OverrideSpec::new(
                    "OnTriggerEntered",
                    "Un Actor è entrato nel volume Trigger.",
                    vec![("OverlappingActor", PinType::ObjectRef)],
                    vec![],
                ),
                OverrideSpec::new(
                    "OnTriggerExited",
                    "Un Actor è uscito dal volume Trigger.",
                    vec![("OverlappingActor", PinType::ObjectRef)],
                    vec![],
                ),
            ],
        ));
    }
    if is_a("PointLightActor") {
        groups.push((
            "PointLightActor".into(),
            vec![
                OverrideSpec::new(
                    "OnLightToggled",
                    "Chiamato quando la luce viene accesa o spenta.",
                    vec![("IsEnabled", PinType::Bool)],
                    vec![],
                ),
                OverrideSpec::new(
                    "OnIntensityChanged",
                    "Chiamato quando cambia l'intensità luminosa.",
                    vec![("NewIntensity", PinType::Float)],
                    vec![],
                ),
            ],
        ));
    }

    // 7. ActorComponent & component subclasses
    if is_a("HealthComponent") {
        groups.push((
            "HealthComponent".into(),
            vec![
                OverrideSpec::new(
                    "OnHealthChanged",
                    "Chiamato ad ogni variazione di salute.",
                    vec![("NewHealth", PinType::Float), ("Delta", PinType::Float)],
                    vec![],
                ),
                OverrideSpec::new(
                    "OnDeath",
                    "Chiamato quando la salute raggiunge 0.",
                    vec![("Instigator", PinType::ObjectRef)],
                    vec![],
                ),
            ],
        ));
    }
    if is_a("InventoryComponent") {
        groups.push((
            "InventoryComponent".into(),
            vec![
                OverrideSpec::new(
                    "OnItemAdded",
                    "Un oggetto è stato aggiunto all'inventario.",
                    vec![("ItemId", PinType::String), ("Quantity", PinType::Int)],
                    vec![],
                ),
                OverrideSpec::new(
                    "OnItemRemoved",
                    "Un oggetto è stato rimosso/usato dall'inventario.",
                    vec![("ItemId", PinType::String)],
                    vec![],
                ),
            ],
        ));
    }
    if is_a("ActorComponent") {
        groups.push((
            "ActorComponent".into(),
            vec![
                OverrideSpec::new(
                    "ReceiveBeginPlay",
                    "Avvio del componente quando l'Actor entra in gioco.",
                    vec![],
                    vec![],
                ),
                OverrideSpec::new(
                    "ReceiveEndPlay",
                    "Arresto del componente.",
                    vec![("EndPlayReason", PinType::String)],
                    vec![],
                ),
                OverrideSpec::new(
                    "ReceiveTick",
                    "Tick per-frame del componente.",
                    vec![("DeltaSeconds", PinType::Float)],
                    vec![],
                ),
                OverrideSpec::new(
                    "OnComponentActivated",
                    "Il componente è stato attivato.",
                    vec![("Reset", PinType::Bool)],
                    vec![],
                ),
                OverrideSpec::new(
                    "OnComponentDeactivated",
                    "Il componente è stato disattivato.",
                    vec![],
                    vec![],
                ),
            ],
        ));
    }

    // 8. Base Actor (all Actor subclasses inherit these!)
    if is_a("Actor") || (!is_a("UserWidget") && !is_a("ActorComponent")) {
        groups.push((
            "Actor".into(),
            vec![
                OverrideSpec::new(
                    "ReceiveBeginPlay",
                    "Chiamato all'avvio del gioco o allo spawn dell'Actor.",
                    vec![],
                    vec![],
                ),
                OverrideSpec::new(
                    "ReceiveEndPlay",
                    "Chiamato quando l'Actor esce dal livello.",
                    vec![("EndPlayReason", PinType::String)],
                    vec![],
                ),
                OverrideSpec::new(
                    "ReceiveTick",
                    "Chiamato ad ogni frame durante il gioco.",
                    vec![("DeltaSeconds", PinType::Float)],
                    vec![],
                ),
                OverrideSpec::new(
                    "ReceiveActorBeginOverlap",
                    "Chiamato quando un altro Actor inizia a sovrapporsi.",
                    vec![("OtherActor", PinType::ObjectRef)],
                    vec![],
                ),
                OverrideSpec::new(
                    "ReceiveActorEndOverlap",
                    "Chiamato quando un altro Actor smette di sovrapporsi.",
                    vec![("OtherActor", PinType::ObjectRef)],
                    vec![],
                ),
                OverrideSpec::new(
                    "ReceiveHit",
                    "Chiamato su collisione fisica bloccante.",
                    vec![
                        ("OtherActor", PinType::ObjectRef),
                        ("HitLocation", PinType::Vec3),
                        ("HitNormal", PinType::Vec3),
                    ],
                    vec![],
                ),
                OverrideSpec::new(
                    "ReceiveAnyDamage",
                    "Danno generico ricevuto dall'Actor.",
                    vec![
                        ("Damage", PinType::Float),
                        ("DamageType", PinType::String),
                        ("InstigatedBy", PinType::ObjectRef),
                    ],
                    vec![],
                ),
                OverrideSpec::new(
                    "ReceivePointDamage",
                    "Danno localizzato (es. proiettile / colpo mirato).",
                    vec![
                        ("Damage", PinType::Float),
                        ("HitLocation", PinType::Vec3),
                        ("HitFromDirection", PinType::Vec3),
                    ],
                    vec![],
                ),
                OverrideSpec::new(
                    "ReceiveRadialDamage",
                    "Danno ad area (es. esplosione / granata).",
                    vec![
                        ("DamageReceived", PinType::Float),
                        ("Origin", PinType::Vec3),
                    ],
                    vec![],
                ),
                OverrideSpec::new(
                    "ReceiveDestroyed",
                    "Chiamato subito prima della distruzione dell'Actor.",
                    vec![],
                    vec![],
                ),
                OverrideSpec::new(
                    "OnInteract",
                    "Interazione del giocatore (tasto E) con questo Actor.",
                    vec![("Interactor", PinType::ObjectRef)],
                    vec![],
                ),
            ],
        ));
    }

    // 9. Implemented Blueprint Interfaces (BPI_*)
    for iname in &graph.implemented_interfaces {
        if let Some(bpi) = reg.interfaces.get(iname) {
            let mut m_specs = Vec::new();
            for m in &bpi.methods {
                let mut ins = vec![("Sender", PinType::ObjectRef)];
                if m.has_float_param {
                    ins.push(("FloatVal", PinType::Float));
                }
                if m.has_string_param {
                    ins.push(("StringVal", PinType::String));
                }
                if m.has_vec3_param {
                    ins.push(("Vec3Val", PinType::Vec3));
                }
                m_specs.push(OverrideSpec::new(&m.name, &m.description, ins, vec![]));
            }
            if !m_specs.is_empty() {
                groups.push((format!("Interface: {}", iname), m_specs));
            }
        }
    }

    groups
}
