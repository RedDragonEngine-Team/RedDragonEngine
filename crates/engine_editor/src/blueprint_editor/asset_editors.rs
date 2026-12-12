//! Dedicated UE5-Style Asset Editors for Specialized Blueprint Assets (`asset_editors.rs`):
//! 1. **Enumeration Editor** (`parent_class == "UserDefinedEnum"`): Description + Enumerators table (`+ Add Enumerator`).
//! 2. **Structure Editor** (`parent_class == "UserDefinedStruct"`): `Structure` & `Default Values` tabs (`+ Add Variable`).
//! 3. **Blueprint Interface Editor** (`parent_class == "Interface"`): Read-Only signature canvas with `READ-ONLY` &
//!    `INTERFACE` watermarks + right-side stacked `My Blueprint (Functions)` & `Details (Inputs/Outputs)`.
//! 4. **Blueprint Function Library Editor** (`parent_class == "BlueprintFunctionLibrary"`): Clean 3-column UE5 layout
//!    with Left `My Blueprint (Functions + Local Variables)`, Center Graph Canvas + `BLUEPRINT` watermark, Right `Details`.

use super::{
    active_graph_mut, canvas::draw_bp_canvas, toolbar::draw_bp_toolbar, type_picker,
    ActiveGraphTab, BlueprintEditorState, BpSelection,
};
use crate::blueprint_palette::{pin_color, pin_short_badge};
use crate::theme;
use egui::{Align2, Color32, FontId, Pos2, Rect, Rounding, Stroke, Vec2};
use engine_core::actor_class::{BlueprintInterfaceDef, InterfaceMethodDef};
use engine_core::EngineContext;
use engine_scripting::{BlueprintGraph, BlueprintVariable, CompileStatus, PinType};
use serde_json::json;
use std::path::Path;

fn save_bp_to_disk(graph: &BlueprintGraph, content_dir: &Path, ctx: &EngineContext) {
    if let Ok(text) = serde_json::to_string_pretty(graph) {
        let dir = if !content_dir.as_os_str().is_empty() {
            content_dir.join("Blueprints")
        } else {
            std::path::PathBuf::from("blueprints")
        };
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join(format!("{}.bp.json", graph.name));
        let _ = std::fs::write(&path, text);
        ctx.logger
            .info("Blueprint", format!("Saved {}", path.display()));
    }
}

fn draw_panel_tab_bar(ui: &mut egui::Ui, title: &str) {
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

fn draw_io_param_editor(
    ui: &mut egui::Ui,
    title: &str,
    params: &mut Vec<(String, PinType)>,
    id_salt: &str,
) {
    egui::CollapsingHeader::new(title)
        .default_open(true)
        .show(ui, |ui| {
            let mut remove_idx: Option<usize> = None;
            if params.is_empty() {
                ui.small(
                    egui::RichText::new("Clicca '+' sotto per aggiungere parametri")
                        .color(Color32::from_rgb(130, 138, 152)),
                );
            }
            for (idx, (pname, pt)) in params.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    ui.colored_label(pin_color(*pt), "▬");
                    ui.add_sized([82.0, 18.0], egui::TextEdit::singleline(pname));
                    egui::ComboBox::from_id_salt(format!("{}_{}", id_salt, idx))
                        .selected_text(pt.ue5_name())
                        .width(92.0)
                        .show_ui(ui, |ui| {
                            for &cand in PinType::core_types()
                                .iter()
                                .chain(PinType::reference_types())
                            {
                                ui.selectable_value(pt, cand, cand.ue5_name());
                            }
                        });
                    if ui.small_button("🗑").clicked() {
                        remove_idx = Some(idx);
                    }
                });
            }
            if let Some(i) = remove_idx {
                params.remove(i);
            }
            if ui.small_button("+ Add Parameter").clicked() {
                params.push((format!("Param_{}", params.len()), PinType::Float));
            }
        });
}

/// 1. UE5 **Enumeration Editor** (matches Screenshot 2: `E_NavigationArea` style!).
pub(super) fn draw_enum_editor(
    ui: &mut egui::Ui,
    graph: &mut BlueprintGraph,
    state: &BlueprintEditorState,
    ctx: &EngineContext,
) {
    // Top UE5 Toolbar: Save + "+ Add Enumerator"
    egui::Frame::none()
        .fill(Color32::from_rgb(24, 26, 31))
        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(42, 46, 54)))
        .inner_margin(egui::Margin::symmetric(8.0, 5.0))
        .rounding(Rounding::same(3.0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                if ui.button("💾 Save").clicked() {
                    save_bp_to_disk(graph, &state.project_content_dir, ctx);
                }
                ui.separator();
                if ui
                    .add(
                        egui::Button::new(
                            egui::RichText::new("+ Add Enumerator")
                                .color(Color32::WHITE)
                                .strong(),
                        )
                        .fill(theme::UE5_ADD_GREEN),
                    )
                    .clicked()
                {
                    let idx = graph.var_defs.len();
                    let mut v =
                        BlueprintVariable::new(format!("NewEnumerator_{}", idx), PinType::Int);
                    v.default_value = json!(idx as i64);
                    graph.add_variable(v);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.small(
                        egui::RichText::new("User Defined Enumeration")
                            .color(Color32::from_rgb(125, 210, 155)),
                    );
                });
            });
        });

    ui.add_space(6.0);

    // Description section
    let desc_val = graph
        .variables
        .entry("__enum_description".into())
        .or_insert_with(|| json!(""));
    let mut desc_str = desc_val.as_str().unwrap_or("").to_string();

    egui::ScrollArea::vertical()
        .id_salt("ue5_enum_editor_scroll")
        .show(ui, |ui| {
            egui::CollapsingHeader::new("Description")
                .default_open(true)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.add_sized([130.0, 20.0], egui::Label::new("Enum Description"));
                        if ui
                            .add(
                                egui::TextEdit::singleline(&mut desc_str)
                                    .desired_width((ui.available_width() - 24.0).max(180.0)),
                            )
                            .changed()
                        {
                            *desc_val = json!(desc_str);
                        }
                    });
                });

            ui.add_space(6.0);

            // Enumerators Table (Display Name | Description | Move/Delete)
            egui::CollapsingHeader::new(format!("Enumerators ({})", graph.var_defs.len()))
                .default_open(true)
                .show(ui, |ui| {
                    let mut remove_idx: Option<usize> = None;
                    let mut swap_pair: Option<(usize, usize)> = None;
                    let total = graph.var_defs.len();
                    let col_w = ((ui.available_width() - 250.0) * 0.5).max(140.0);

                    for (idx, vd) in graph.var_defs.iter_mut().enumerate() {
                        egui::Frame::none()
                            .fill(if idx % 2 == 0 {
                                Color32::from_rgb(22, 24, 29)
                            } else {
                                Color32::from_rgb(26, 29, 35)
                            })
                            .inner_margin(egui::Margin::symmetric(6.0, 4.0))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.add_sized(
                                        [86.0, 20.0],
                                        egui::Label::new(
                                            egui::RichText::new("Display Name")
                                                .small()
                                                .color(Color32::from_rgb(170, 178, 192)),
                                        ),
                                    );
                                    ui.add_sized(
                                        [col_w, 20.0],
                                        egui::TextEdit::singleline(&mut vd.name),
                                    );
                                    ui.add_space(10.0);
                                    ui.add_sized(
                                        [74.0, 20.0],
                                        egui::Label::new(
                                            egui::RichText::new("Description")
                                                .small()
                                                .color(Color32::from_rgb(170, 178, 192)),
                                        ),
                                    );
                                    ui.add_sized(
                                        [col_w, 20.0],
                                        egui::TextEdit::singleline(&mut vd.tooltip),
                                    );
                                    if idx > 0 && ui.small_button("▲").clicked() {
                                        swap_pair = Some((idx, idx - 1));
                                    }
                                    if idx + 1 < total && ui.small_button("▼").clicked() {
                                        swap_pair = Some((idx, idx + 1));
                                    }
                                    if ui
                                        .small_button("🗑")
                                        .on_hover_text("Elimina Enumerator")
                                        .clicked()
                                    {
                                        remove_idx = Some(idx);
                                    }
                                });
                            });
                    }
                    if let Some((a, b)) = swap_pair {
                        graph.var_defs.swap(a, b);
                    }
                    if let Some(i) = remove_idx {
                        graph.var_defs.remove(i);
                    }
                    for (i, vd) in graph.var_defs.iter_mut().enumerate() {
                        vd.default_value = json!(i as i64);
                    }
                });
        });
}

/// 2. UE5 **Structure Editor** (matches Screenshot 4: `Structure` & `Default Values` tabs + `+ Add Variable`!).
pub(super) fn draw_struct_editor(
    ui: &mut egui::Ui,
    graph: &mut BlueprintGraph,
    state: &mut BlueprintEditorState,
    ctx: &EngineContext,
) {
    // Top UE5 Toolbar: Save + "+ Add Variable"
    egui::Frame::none()
        .fill(Color32::from_rgb(24, 26, 31))
        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(42, 46, 54)))
        .inner_margin(egui::Margin::symmetric(8.0, 5.0))
        .rounding(Rounding::same(3.0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                if ui.button("💾 Save").clicked() {
                    save_bp_to_disk(graph, &state.project_content_dir, ctx);
                    state.save_requested = true;
                }
                ui.separator();
                if ui
                    .add(
                        egui::Button::new(
                            egui::RichText::new("+ Add Variable")
                                .color(Color32::WHITE)
                                .strong(),
                        )
                        .fill(theme::UE5_ADD_GREEN),
                    )
                    .clicked()
                {
                    let idx = graph.var_defs.len();
                    graph.add_variable(BlueprintVariable::new(
                        format!("MemberVar_{}", idx),
                        PinType::Bool,
                    ));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.small(
                        egui::RichText::new("User Defined Structure")
                            .color(Color32::from_rgb(86, 178, 255)),
                    );
                });
            });
        });

    ui.add_space(4.0);

    // 2 UE5 Tabs: `Structure` | `Default Values`
    egui::Frame::none()
        .fill(Color32::from_rgb(28, 31, 38))
        .inner_margin(egui::Margin::symmetric(6.0, 3.0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut state.struct_default_tab, false, "🧱 Structure");
                ui.selectable_value(&mut state.struct_default_tab, true, "📋 Default Values");
            });
        });

    ui.add_space(4.0);

    let tip_val = graph
        .variables
        .entry("__struct_tooltip".into())
        .or_insert_with(|| json!(""));
    let mut tip_str = tip_val.as_str().unwrap_or("").to_string();

    egui::ScrollArea::vertical()
        .id_salt("ue5_struct_editor_scroll")
        .show(ui, |ui| {
            if !state.struct_default_tab {
                egui::CollapsingHeader::new("Structure")
                    .default_open(true)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.add_sized([120.0, 20.0], egui::Label::new("Tooltip"));
                            if ui
                                .add(
                                    egui::TextEdit::singleline(&mut tip_str)
                                        .desired_width((ui.available_width() - 24.0).max(180.0)),
                                )
                                .changed()
                            {
                                *tip_val = json!(tip_str);
                            }
                        });
                        ui.separator();

                        let mut remove_idx: Option<usize> = None;
                        for (idx, vd) in graph.var_defs.iter_mut().enumerate() {
                            egui::Frame::none()
                                .fill(if idx % 2 == 0 {
                                    Color32::from_rgb(22, 24, 29)
                                } else {
                                    Color32::from_rgb(26, 29, 35)
                                })
                                .inner_margin(egui::Margin::symmetric(6.0, 4.0))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.add_sized(
                                            [180.0, 20.0],
                                            egui::TextEdit::singleline(&mut vd.name),
                                        );
                                        ui.add_space(12.0);
                                        if type_picker::draw_ue5_type_picker(
                                            ui,
                                            format!("struct_var_type_{}", idx),
                                            &mut vd.var_type,
                                            &mut vd.subtype,
                                            ctx,
                                        ) {
                                            vd.default_value =
                                                BlueprintVariable::default_value_for(vd.var_type);
                                        }
                                        ui.add_space(10.0);
                                        if ui
                                            .small_button("🗑")
                                            .on_hover_text("Elimina variabile")
                                            .clicked()
                                        {
                                            remove_idx = Some(idx);
                                        }
                                    });
                                });
                        }
                        if let Some(i) = remove_idx {
                            graph.var_defs.remove(i);
                        }
                    });
            } else {
                // `Default Values` Tab
                egui::CollapsingHeader::new("Default Values")
                    .default_open(true)
                    .show(ui, |ui| {
                        for vd in &mut graph.var_defs {
                            ui.horizontal(|ui| {
                                ui.colored_label(
                                    pin_color(vd.var_type),
                                    format!("[{}]", pin_short_badge(vd.var_type)),
                                );
                                ui.add_sized([140.0, 20.0], egui::Label::new(&vd.name));
                                type_picker::draw_ue5_default_value_editor(ui, vd, ctx);
                            });
                        }
                    });
            }
        });
}

/// 3. UE5 **Blueprint Interface Editor** (matches Screenshot 1: `BPI_Edward` READ-ONLY canvas + right My Blueprint/Details!).
pub(super) fn draw_interface_editor(
    ui: &mut egui::Ui,
    graph: &mut BlueprintGraph,
    state: &mut BlueprintEditorState,
    ctx: &EngineContext,
) {
    if graph.functions.is_empty() {
        graph.add_function("NewInterfaceFunction");
    }
    let active_fn_name = match &state.active_tab {
        ActiveGraphTab::Function(n) if graph.functions.iter().any(|f| f.name == *n) => n.clone(),
        _ => {
            let first = graph.functions[0].name.clone();
            state.active_tab = ActiveGraphTab::Function(first.clone());
            first
        }
    };

    // Keep ClassRegistry synchronized with all Interface functions!
    {
        let methods: Vec<InterfaceMethodDef> = graph
            .functions
            .iter()
            .map(|f| {
                InterfaceMethodDef::new(
                    &f.name,
                    format!(
                        "BPI method ({} in, {} out)",
                        f.inputs.len(),
                        f.outputs.len()
                    ),
                )
            })
            .collect();
        ctx.classes
            .write()
            .register_interface(BlueprintInterfaceDef {
                name: graph.name.clone(),
                description: format!("Blueprint Interface {}", graph.name),
                methods,
            });
    }

    // Top UE5 Interface Toolbar
    egui::Frame::none()
        .fill(Color32::from_rgb(24, 26, 31))
        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(42, 46, 54)))
        .inner_margin(egui::Margin::symmetric(8.0, 5.0))
        .rounding(Rounding::same(3.0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                if ui.button("💾 Save").clicked() {
                    save_bp_to_disk(graph, &state.project_content_dir, ctx);
                    state.save_requested = true;
                }
                if ui
                    .add(
                        egui::Button::new(
                            egui::RichText::new("✓ Compile")
                                .color(Color32::WHITE)
                                .strong(),
                        )
                        .fill(Color32::from_rgb(40, 142, 76)),
                    )
                    .clicked()
                {
                    graph.compile();
                }
                ui.separator();
                if ui
                    .selectable_label(
                        state.selection == BpSelection::ClassSettings,
                        "⚙ Class Settings",
                    )
                    .clicked()
                {
                    state.selection = BpSelection::ClassSettings;
                }
                if ui
                    .selectable_label(
                        state.selection == BpSelection::ClassDefaults,
                        "📋 Class Defaults",
                    )
                    .clicked()
                {
                    state.selection = BpSelection::ClassDefaults;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.small(
                        egui::RichText::new("Interface")
                            .strong()
                            .color(Color32::from_rgb(78, 168, 255)),
                    );
                    ui.small(
                        egui::RichText::new("Parent class:")
                            .color(Color32::from_rgb(155, 164, 178)),
                    );
                });
            });
        });

    ui.add_space(4.0);

    let avail = ui.available_size();
    let body_h = avail.y.max(260.0);
    let right_w = (avail.x * 0.27).clamp(220.0, 310.0);
    let left_canvas_w = (avail.x - right_w - 10.0).max(260.0);

    ui.horizontal_top(|ui| {
        // LEFT/CENTER (73%): READ-ONLY Interface Signature Canvas (matches Screenshot 1!)
        ui.allocate_ui_with_layout(
            Vec2::new(left_canvas_w, body_h),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                // Function Tab + Breadcrumb
                egui::Frame::none()
                    .fill(Color32::from_rgb(26, 29, 35))
                    .inner_margin(egui::Margin::symmetric(8.0, 3.0))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(format!(
                                    "f  {}  >  {}   (READ-ONLY)",
                                    graph.name, active_fn_name
                                ))
                                .small()
                                .strong()
                                .color(Color32::from_rgb(192, 200, 214)),
                            );
                        });
                    });

                let canvas_size = Vec2::new(left_canvas_w, (body_h - 28.0).max(200.0));
                let (rect, _) = ui.allocate_exact_size(canvas_size, egui::Sense::hover());
                let p = ui.painter_at(rect);

                // Dark UE5 Grid + Light Grey READ-ONLY Border Frame
                p.rect_filled(rect, Rounding::ZERO, Color32::from_rgb(28, 30, 34));
                let grid_step = 24.0;
                let mut gx = rect.left();
                while gx < rect.right() {
                    p.line_segment(
                        [Pos2::new(gx, rect.top()), Pos2::new(gx, rect.bottom())],
                        Stroke::new(1.0_f32, Color32::from_rgb(36, 38, 44)),
                    );
                    gx += grid_step;
                }
                let mut gy = rect.top();
                while gy < rect.bottom() {
                    p.line_segment(
                        [Pos2::new(rect.left(), gy), Pos2::new(rect.right(), gy)],
                        Stroke::new(1.0_f32, Color32::from_rgb(36, 38, 44)),
                    );
                    gy += grid_step;
                }
                p.rect_stroke(
                    rect.shrink(2.0),
                    Rounding::ZERO,
                    Stroke::new(3.0_f32, Color32::from_rgb(122, 126, 134)),
                );

                // UE5 Signature Watermarks: `READ-ONLY` (top-right) & `INTERFACE` (bottom-right)
                p.text(
                    Pos2::new(rect.right() - 16.0, rect.top() + 12.0),
                    Align2::RIGHT_TOP,
                    "READ-ONLY",
                    FontId::proportional(28.0),
                    Color32::from_rgba_unmultiplied(165, 170, 180, 72),
                );
                p.text(
                    Pos2::new(rect.right() - 16.0, rect.bottom() - 14.0),
                    Align2::RIGHT_BOTTOM,
                    "INTERFACE",
                    FontId::proportional(28.0),
                    Color32::from_rgba_unmultiplied(165, 170, 180, 72),
                );

                // Draw Purple `Entry Node` (and `Return Node` if Outputs exist) with UE5 white Exec triangles!
                if let Some(f) = graph.functions.iter().find(|f| f.name == active_fn_name) {
                    let center = rect.center();
                    let has_outputs = !f.outputs.is_empty();
                    let entry_h = (58.0 + f.inputs.len() as f32 * 20.0).max(58.0);
                    let ret_h = (58.0 + f.outputs.len() as f32 * 20.0).max(58.0);
                    let entry_rect = if has_outputs {
                        Rect::from_min_size(
                            Pos2::new(center.x - 195.0, center.y - entry_h * 0.5),
                            Vec2::new(155.0, entry_h),
                        )
                    } else {
                        Rect::from_center_size(center, Vec2::new(155.0, entry_h))
                    };
                    let ret_rect = Rect::from_min_size(
                        Pos2::new(center.x + 40.0, center.y - ret_h * 0.5),
                        Vec2::new(155.0, ret_h),
                    );

                    let draw_exec_tri = |p: &egui::Painter, pos: Pos2, filled: bool| {
                        let pts = vec![
                            pos + Vec2::new(-5.0, -5.0),
                            pos + Vec2::new(0.4, -5.0),
                            pos + Vec2::new(5.8, 0.0),
                            pos + Vec2::new(0.4, 5.0),
                            pos + Vec2::new(-5.0, 5.0),
                        ];
                        let fill = if filled {
                            Color32::WHITE
                        } else {
                            Color32::from_rgb(20, 22, 27)
                        };
                        p.add(egui::Shape::convex_polygon(
                            pts,
                            fill,
                            Stroke::new(1.5_f32, Color32::WHITE),
                        ));
                    };

                    let mut nodes_to_draw: Vec<(Rect, &str, &Vec<(String, PinType)>, bool)> =
                        vec![(entry_rect, f.name.as_str(), &f.inputs, true)];
                    if has_outputs {
                        nodes_to_draw.push((ret_rect, "Return Node", &f.outputs, false));
                    }

                    for (r, title, pins, is_entry) in nodes_to_draw {
                        p.rect_filled(
                            r.translate(Vec2::new(2.0, 3.0)),
                            Rounding::same(6.0),
                            Color32::from_rgba_unmultiplied(0, 0, 0, 110),
                        );
                        p.rect_filled(r, Rounding::same(6.0), Color32::from_rgb(20, 22, 27));
                        let hdr = Rect::from_min_size(r.min, Vec2::new(r.width(), 22.0));
                        p.rect_filled(
                            hdr,
                            Rounding {
                                nw: 6.0,
                                ne: 6.0,
                                sw: 0.0,
                                se: 0.0,
                            },
                            Color32::from_rgb(108, 48, 128),
                        );
                        p.text(
                            hdr.min + Vec2::new(8.0, 4.0),
                            Align2::LEFT_TOP,
                            format!("f  {}", title),
                            FontId::proportional(11.5),
                            Color32::WHITE,
                        );
                        p.rect_stroke(
                            r,
                            Rounding::same(6.0),
                            Stroke::new(1.2_f32, Color32::from_rgb(76, 82, 94)),
                        );
                        // UE5 White Exec triangle
                        let exec_pos = Pos2::new(
                            if is_entry {
                                r.right() - 12.0
                            } else {
                                r.left() + 12.0
                            },
                            r.top() + 36.0,
                        );
                        draw_exec_tri(&p, exec_pos, has_outputs);
                        for (pi, (pname, pt)) in pins.iter().enumerate() {
                            let py = r.top() + 54.0 + pi as f32 * 20.0;
                            let px = if is_entry {
                                r.right() - 12.0
                            } else {
                                r.left() + 12.0
                            };
                            let pc = pin_color(*pt);
                            p.circle_filled(Pos2::new(px, py), 4.0, Color32::from_rgb(18, 20, 25));
                            p.circle_stroke(Pos2::new(px, py), 4.0, Stroke::new(1.7_f32, pc));
                            p.text(
                                Pos2::new(if is_entry { px - 9.0 } else { px + 9.0 }, py),
                                if is_entry {
                                    Align2::RIGHT_CENTER
                                } else {
                                    Align2::LEFT_CENTER
                                },
                                pname,
                                FontId::proportional(10.5),
                                Color32::from_rgb(210, 216, 226),
                            );
                        }
                    }
                    if has_outputs {
                        let p0 = Pos2::new(entry_rect.right() - 6.0, entry_rect.top() + 36.0);
                        let p1 = Pos2::new(ret_rect.left() + 6.0, ret_rect.top() + 36.0);
                        p.line_segment([p0, p1], Stroke::new(2.0_f32, Color32::WHITE));
                    }
                }
            },
        );

        ui.add_space(4.0);

        // RIGHT COLUMN (27%): Stacked `My Blueprint` (top) + `Details` (bottom) — matches Screenshot 1!
        ui.allocate_ui_with_layout(
            Vec2::new(right_w, body_h),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                ui.set_max_width(right_w);
                draw_panel_tab_bar(ui, "My Blueprint");
                egui::Frame::none()
                    .fill(Color32::from_rgb(19, 21, 26))
                    .stroke(Stroke::new(1.0_f32, Color32::from_rgb(42, 46, 56)))
                    .inner_margin(egui::Margin::same(5.0))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            if ui
                                .add(
                                    egui::Button::new(
                                        egui::RichText::new("+ Add")
                                            .small()
                                            .strong()
                                            .color(Color32::WHITE),
                                    )
                                    .fill(theme::UE5_ADD_GREEN),
                                )
                                .clicked()
                            {
                                let name = format!("NewFunction_{}", graph.functions.len());
                                graph.add_function(name.clone());
                                state.active_tab = ActiveGraphTab::Function(name);
                            }
                            ui.add(
                                egui::TextEdit::singleline(&mut state.my_bp_search)
                                    .hint_text("🔍 Search")
                                    .desired_width(ui.available_width()),
                            );
                        });
                        ui.add_space(4.0);
                        ui.small(
                            egui::RichText::new("FUNCTIONS")
                                .strong()
                                .color(Color32::from_rgb(172, 182, 198)),
                        );
                        let q = state.my_bp_search.trim().to_lowercase();
                        let fn_names: Vec<String> =
                            graph.functions.iter().map(|f| f.name.clone()).collect();
                        let mut del_fn: Option<String> = None;
                        egui::ScrollArea::vertical()
                            .id_salt("ue5_bpi_fns_scroll")
                            .max_height((body_h * 0.36).clamp(90.0, 210.0))
                            .show(ui, |ui| {
                                for fname in fn_names {
                                    if !q.is_empty() && !fname.to_lowercase().contains(&q) {
                                        continue;
                                    }
                                    ui.horizontal(|ui| {
                                        let sel = active_fn_name == fname;
                                        if ui
                                            .selectable_label(sel, format!("f  {}", fname))
                                            .clicked()
                                        {
                                            state.active_tab =
                                                ActiveGraphTab::Function(fname.clone());
                                        }
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if graph.functions.len() > 1
                                                    && ui.small_button("✕").clicked()
                                                {
                                                    del_fn = Some(fname.clone());
                                                }
                                            },
                                        );
                                    });
                                }
                            });
                        if let Some(df) = del_fn {
                            graph.functions.retain(|f| f.name != df);
                        }
                    });

                ui.add_space(6.0);
                draw_panel_tab_bar(ui, "Details");
                egui::Frame::none()
                    .fill(Color32::from_rgb(19, 21, 26))
                    .stroke(Stroke::new(1.0_f32, Color32::from_rgb(42, 46, 56)))
                    .inner_margin(egui::Margin::same(6.0))
                    .show(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt("ue5_bpi_details_scroll")
                            .show(ui, |ui| {
                                if let Some(f) = graph
                                    .functions
                                    .iter_mut()
                                    .find(|f| f.name == active_fn_name)
                                {
                                    ui.horizontal(|ui| {
                                        ui.small("Name:");
                                        if ui.text_edit_singleline(&mut f.name).changed() {
                                            state.active_tab =
                                                ActiveGraphTab::Function(f.name.clone());
                                        }
                                    });
                                    ui.horizontal(|ui| {
                                        ui.small("Category:");
                                        ui.text_edit_singleline(&mut f.category);
                                    });
                                    ui.checkbox(&mut f.is_pure, "Pure / Const");
                                    ui.separator();
                                    draw_io_param_editor(ui, "Inputs", &mut f.inputs, "bpi_in");
                                    ui.add_space(4.0);
                                    draw_io_param_editor(ui, "Outputs", &mut f.outputs, "bpi_out");
                                }
                            });
                    });
            },
        );
    });
}

/// 4. UE5 **Blueprint Function Library Editor** (matches Screenshot 3: Left `My Blueprint`, Center Graph Canvas, Right `Details`!).
pub(super) fn draw_function_library_editor(
    ui: &mut egui::Ui,
    graph: &mut BlueprintGraph,
    state: &mut BlueprintEditorState,
    ctx: &EngineContext,
) {
    if graph.functions.is_empty() {
        graph.add_function("NewFunction");
    }
    let active_fn_name = match &state.active_tab {
        ActiveGraphTab::Function(n) if graph.functions.iter().any(|f| f.name == *n) => n.clone(),
        _ => {
            let first = graph.functions[0].name.clone();
            state.active_tab = ActiveGraphTab::Function(first.clone());
            first
        }
    };

    draw_bp_toolbar(ui, graph, state, ctx);
    ui.add_space(4.0);

    let avail = ui.available_size();
    let body_h = avail.y.max(260.0);
    let left_w = (avail.x * 0.19).clamp(175.0, 225.0);
    let right_w = (avail.x * 0.24).clamp(195.0, 265.0);
    let center_w = (avail.x - left_w - right_w - 18.0).max(240.0);

    ui.horizontal_top(|ui| {
        // LEFT: Clean `My Blueprint` (only FUNCTIONS + LOCAL VARIABLES!)
        ui.allocate_ui_with_layout(
            Vec2::new(left_w, body_h),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                ui.set_max_width(left_w);
                draw_panel_tab_bar(ui, "My Blueprint");
                egui::Frame::none()
                    .fill(Color32::from_rgb(19, 21, 26))
                    .stroke(Stroke::new(1.0_f32, Color32::from_rgb(42, 46, 56)))
                    .inner_margin(egui::Margin::same(5.0))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            if ui
                                .add(
                                    egui::Button::new(
                                        egui::RichText::new("+ Add")
                                            .small()
                                            .strong()
                                            .color(Color32::WHITE),
                                    )
                                    .fill(theme::UE5_ADD_GREEN),
                                )
                                .clicked()
                            {
                                let name = format!("NewFunction_{}", graph.functions.len());
                                graph.add_function(name.clone());
                                state.active_tab = ActiveGraphTab::Function(name.clone());
                                state.selection = BpSelection::Function(name);
                            }
                            ui.add(
                                egui::TextEdit::singleline(&mut state.my_bp_search)
                                    .hint_text("🔍 Search")
                                    .desired_width(ui.available_width()),
                            );
                        });
                        ui.add_space(4.0);
                        ui.small(
                            egui::RichText::new("FUNCTIONS")
                                .strong()
                                .color(Color32::from_rgb(172, 182, 198)),
                        );
                        let fn_names: Vec<String> =
                            graph.functions.iter().map(|f| f.name.clone()).collect();
                        let mut del_fn: Option<String> = None;
                        for fname in fn_names {
                            ui.horizontal(|ui| {
                                let sel = active_fn_name == fname;
                                if ui.selectable_label(sel, format!("f  {}", fname)).clicked() {
                                    state.active_tab = ActiveGraphTab::Function(fname.clone());
                                    state.selection = BpSelection::Function(fname.clone());
                                }
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if graph.functions.len() > 1
                                            && ui.small_button("✕").clicked()
                                        {
                                            del_fn = Some(fname.clone());
                                        }
                                    },
                                );
                            });
                        }
                        if let Some(df) = del_fn {
                            graph.functions.retain(|f| f.name != df);
                            graph.compile_report.status = CompileStatus::Dirty;
                        }
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            ui.small(
                                egui::RichText::new(format!(
                                    "LOCAL VARIABLES ({})",
                                    active_fn_name.to_uppercase()
                                ))
                                .strong()
                                .color(Color32::from_rgb(172, 182, 198)),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui.small_button("+").clicked() {
                                        let active_g = active_graph_mut(graph, &state.active_tab);
                                        let vn = format!("LocalVar_{}", active_g.var_defs.len());
                                        active_g.add_variable(BlueprintVariable::new(
                                            vn,
                                            PinType::Float,
                                        ));
                                    }
                                },
                            );
                        });
                        let local_vars: Vec<(String, PinType)> =
                            active_graph_mut(graph, &state.active_tab)
                                .var_defs
                                .iter()
                                .map(|v| (v.name.clone(), v.var_type))
                                .collect();
                        for (vn, vt) in local_vars {
                            ui.horizontal(|ui| {
                                ui.colored_label(pin_color(vt), "▬");
                                ui.small(vn);
                            });
                        }
                    });
            },
        );

        ui.add_space(4.0);

        // CENTER: Function Tab + Breadcrumb + Interactive Canvas
        ui.allocate_ui_with_layout(
            Vec2::new(center_w, body_h),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                egui::Frame::none()
                    .fill(Color32::from_rgb(26, 29, 35))
                    .inner_margin(egui::Margin::symmetric(8.0, 3.0))
                    .show(ui, |ui| {
                        ui.label(
                            egui::RichText::new(format!(
                                "f  {}  >  {}",
                                graph.name, active_fn_name
                            ))
                            .small()
                            .strong()
                            .color(Color32::from_rgb(198, 206, 220)),
                        );
                    });

                let ctx_fns: Vec<String> = graph.functions.iter().map(|f| f.name.clone()).collect();
                let ctx_macs: Vec<String> = graph.macros.iter().map(|m| m.name.clone()).collect();
                let ctx_vars: Vec<String> = graph.var_defs.iter().map(|v| v.name.clone()).collect();
                let ctx_disps: Vec<String> =
                    graph.dispatchers.iter().map(|d| d.name.clone()).collect();
                let active_g = active_graph_mut(graph, &state.active_tab);
                draw_bp_canvas(
                    ui,
                    active_g,
                    state,
                    Vec2::new(center_w, (body_h - 28.0).max(200.0)),
                    &ctx_fns,
                    &ctx_macs,
                    &ctx_vars,
                    &ctx_disps,
                );
            },
        );

        ui.add_space(4.0);

        // RIGHT: Function `Details` (Graph settings + Inputs + Outputs — matches Screenshot 3!)
        ui.allocate_ui_with_layout(
            Vec2::new(right_w, body_h),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                ui.set_max_width(right_w);
                draw_panel_tab_bar(ui, "Details");
                egui::Frame::none()
                    .fill(Color32::from_rgb(19, 21, 26))
                    .stroke(Stroke::new(1.0_f32, Color32::from_rgb(42, 46, 56)))
                    .inner_margin(egui::Margin::same(6.0))
                    .show(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt("ue5_bfl_details_scroll")
                            .show(ui, |ui| {
                                if let Some(f) = graph
                                    .functions
                                    .iter_mut()
                                    .find(|f| f.name == active_fn_name)
                                {
                                    egui::CollapsingHeader::new("Graph")
                                        .default_open(true)
                                        .show(ui, |ui| {
                                            ui.horizontal(|ui| {
                                                ui.small("Name:");
                                                if ui.text_edit_singleline(&mut f.name).changed() {
                                                    state.active_tab =
                                                        ActiveGraphTab::Function(f.name.clone());
                                                }
                                            });
                                            ui.horizontal(|ui| {
                                                ui.small("Category:");
                                                ui.text_edit_singleline(&mut f.category);
                                            });
                                            ui.checkbox(&mut f.is_pure, "Pure");
                                        });
                                    ui.add_space(4.0);
                                    draw_io_param_editor(ui, "Inputs", &mut f.inputs, "bfl_in");
                                    ui.add_space(4.0);
                                    draw_io_param_editor(ui, "Outputs", &mut f.outputs, "bfl_out");
                                }
                            });
                    });
            },
        );
    });
}
