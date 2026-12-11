//! Blueprint Editor Right Details Inspector (Node Properties, Variables, Functions, Macros & Defaults).
//! Component Details & Class Settings (Hierarchy + BPI Interfaces) live in `class_settings.rs`.

use super::{active_graph_mut, class_settings, type_picker, BlueprintEditorState, BpSelection};
use crate::blueprint_palette::{pin_color, pin_short_badge};
use egui::{Color32, Rounding, Stroke};
use engine_core::EngineContext;
use engine_scripting::{BlueprintGraph, BlueprintNodeKind, BlueprintVariable, PinType};

fn draw_details_hero(ui: &mut egui::Ui, glyph: &str, title: &str, badge: &str, accent: Color32) {
    let resp = egui::Frame::none()
        .fill(Color32::from_rgb(24, 28, 36))
        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(42, 48, 60)))
        .rounding(Rounding::same(5.0))
        .inner_margin(egui::Margin::symmetric(8.0, 6.0))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.colored_label(accent, egui::RichText::new(glyph).size(13.0).strong());
                ui.label(
                    egui::RichText::new(title)
                        .size(12.2)
                        .strong()
                        .color(Color32::WHITE),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let pill_fill = Color32::from_rgb(
                        ((accent.r() as u16 * 3 + 235) / 4) as u8,
                        ((accent.g() as u16 * 3 + 235) / 4) as u8,
                        ((accent.b() as u16 * 3 + 235) / 4) as u8,
                    );
                    egui::Frame::none()
                        .fill(pill_fill)
                        .rounding(Rounding::same(3.0))
                        .inner_margin(egui::Margin::symmetric(5.0, 1.0))
                        .show(ui, |ui| {
                            ui.label(
                                egui::RichText::new(badge)
                                    .size(8.6)
                                    .strong()
                                    .color(Color32::from_rgb(12, 14, 18)),
                            );
                        });
                });
            });
        });
    let r = resp.response.rect;
    ui.painter().rect_filled(
        egui::Rect::from_min_size(r.min, egui::vec2(3.0, r.height())),
        Rounding::same(2.0),
        accent,
    );
    ui.add_space(6.0);
}

fn draw_details_card(ui: &mut egui::Ui, add_contents: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::none()
        .fill(Color32::from_rgb(15, 17, 23))
        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(36, 41, 52)))
        .rounding(Rounding::same(5.0))
        .inner_margin(egui::Margin::same(7.0))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            add_contents(ui);
        });
    ui.add_space(5.0);
}

fn draw_details_pin_pill(ui: &mut egui::Ui, pt: PinType) {
    let pc = pin_color(pt);
    let fill = Color32::from_rgb(
        ((pc.r() as u16 * 3 + 235) / 4) as u8,
        ((pc.g() as u16 * 3 + 235) / 4) as u8,
        ((pc.b() as u16 * 3 + 235) / 4) as u8,
    );
    egui::Frame::none()
        .fill(fill)
        .rounding(Rounding::same(3.0))
        .inner_margin(egui::Margin::symmetric(4.5, 0.5))
        .show(ui, |ui| {
            ui.label(
                egui::RichText::new(pin_short_badge(pt))
                    .size(8.8)
                    .strong()
                    .color(Color32::from_rgb(12, 14, 18)),
            );
        });
}

pub(super) fn draw_bp_details_panel(
    ui: &mut egui::Ui,
    graph: &mut BlueprintGraph,
    state: &mut BlueprintEditorState,
    ctx: &EngineContext,
) {
    match state.selection.clone() {
        BpSelection::Component(cid) => {
            class_settings::draw_component_details_panel(ui, graph, state, cid);
        }
        BpSelection::ClassSettings => {
            class_settings::draw_class_settings_panel(ui, graph, state, ctx);
        }
        BpSelection::ClassDefaults => {
            draw_details_hero(
                ui,
                "◆",
                &graph.name,
                "CLASS DEFAULTS",
                Color32::from_rgb(64, 168, 248),
            );
            let dq = state.details_search.trim().to_lowercase();
            if graph.var_defs.is_empty() {
                draw_details_card(ui, |ui| {
                    ui.small(
                        egui::RichText::new(
                            "Nessuna variabile definita. Clicca '+' su VARIABLES in My Blueprint.",
                        )
                        .color(Color32::from_rgb(142, 152, 168)),
                    );
                });
            } else {
                draw_details_card(ui, |ui| {
                    ui.label(
                        egui::RichText::new("BLUEPRINT VARIABLES")
                            .size(9.2)
                            .strong()
                            .color(Color32::from_rgb(138, 148, 166)),
                    );
                    ui.add_space(4.0);
                    for (idx, vd) in graph.var_defs.iter_mut().enumerate() {
                        if !dq.is_empty()
                            && !vd.name.to_lowercase().contains(&dq)
                            && !vd.category.to_lowercase().contains(&dq)
                        {
                            continue;
                        }
                        let row_bg = if idx % 2 == 1 {
                            Color32::from_rgba_unmultiplied(255, 255, 255, 6)
                        } else {
                            Color32::TRANSPARENT
                        };
                        egui::Frame::none()
                            .fill(row_bg)
                            .rounding(Rounding::same(3.0))
                            .inner_margin(egui::Margin::symmetric(4.0, 2.5))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 5.0;
                                    draw_details_pin_pill(ui, vd.var_type);
                                    ui.add_sized(
                                        [86.0, 18.0],
                                        egui::Label::new(
                                            egui::RichText::new(&vd.name)
                                                .size(10.8)
                                                .color(Color32::from_rgb(218, 226, 238)),
                                        )
                                        .truncate(),
                                    );
                                    type_picker::draw_ue5_default_value_editor(ui, vd, ctx);
                                });
                            });
                    }
                });
            }
        }
        BpSelection::Comment(cid) => {
            let mut del_comment = false;
            let active = active_graph_mut(graph, &state.active_tab);
            if let Some(c) = active.comments.iter_mut().find(|c| c.id == cid) {
                draw_details_hero(
                    ui,
                    "▣",
                    "Comment Box",
                    "COMMENT",
                    Color32::from_rgb(92, 162, 238),
                );
                draw_details_card(ui, |ui| {
                    ui.small("Titolo:");
                    ui.text_edit_singleline(&mut c.title);
                    ui.add_space(5.0);
                    ui.small("Color Presets:");
                    ui.horizontal_wrapped(|ui| {
                        for (lbl, rgb) in [
                            ("Blue", [48, 102, 168]),
                            ("Green", [44, 138, 86]),
                            ("Gold", [175, 132, 38]),
                            ("Red", [165, 52, 52]),
                            ("Purple", [122, 68, 162]),
                            ("Slate", [86, 94, 108]),
                        ] {
                            let col = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
                            if ui
                                .add(
                                    egui::Button::new(
                                        egui::RichText::new(lbl).color(Color32::WHITE).size(10.0),
                                    )
                                    .fill(col),
                                )
                                .clicked()
                            {
                                c.color = rgb;
                            }
                        }
                    });
                    ui.add_space(5.0);
                    ui.horizontal(|ui| {
                        ui.small("Size:");
                        ui.add(
                            egui::DragValue::new(&mut c.size[0])
                                .range(150.0..=1400.0)
                                .prefix("W:"),
                        );
                        ui.add(
                            egui::DragValue::new(&mut c.size[1])
                                .range(80.0..=900.0)
                                .prefix("H:"),
                        );
                    });
                });
                if ui
                    .add(
                        egui::Button::new(
                            egui::RichText::new("Delete Comment (Del)")
                                .color(Color32::WHITE)
                                .size(10.5),
                        )
                        .fill(Color32::from_rgb(168, 46, 52)),
                    )
                    .clicked()
                {
                    del_comment = true;
                }
            }
            if del_comment {
                active.comments.retain(|c| c.id != cid);
                state.selection = BpSelection::ClassDefaults;
            }
        }
        BpSelection::Variable(vname) => {
            let mut delete_var = false;
            let mut sync_var: Option<(String, serde_json::Value)> = None;
            if let Some(vd) = graph.var_defs.iter_mut().find(|v| v.name == vname) {
                let vcol = pin_color(vd.var_type);
                draw_details_hero(
                    ui,
                    "◉",
                    &vd.name.clone(),
                    vd.container.label().to_uppercase().as_str(),
                    vcol,
                );
                draw_details_card(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.add_sized(
                            [82.0, 18.0],
                            egui::Label::new(
                                egui::RichText::new("Variable Name")
                                    .size(10.5)
                                    .color(Color32::from_rgb(176, 184, 198)),
                            ),
                        );
                        ui.text_edit_singleline(&mut vd.name);
                    });
                    ui.add_space(3.0);
                    ui.horizontal(|ui| {
                        ui.add_sized(
                            [82.0, 18.0],
                            egui::Label::new(
                                egui::RichText::new("Variable Type")
                                    .size(10.5)
                                    .color(Color32::from_rgb(176, 184, 198)),
                            ),
                        );
                        if type_picker::draw_ue5_type_picker(
                            ui,
                            format!("var_type_picker_{}", vname),
                            &mut vd.var_type,
                            &mut vd.subtype,
                            ctx,
                        ) {
                            vd.default_value = BlueprintVariable::default_value_for_container(
                                vd.var_type,
                                vd.container,
                            );
                        }
                        if type_picker::draw_ue5_container_picker(
                            ui,
                            format!("var_container_picker_{}", vname),
                            vd.var_type,
                            &mut vd.container,
                        ) {
                            vd.default_value = BlueprintVariable::default_value_for_container(
                                vd.var_type,
                                vd.container,
                            );
                        }
                    });
                    if vd.container == engine_scripting::VariableContainer::Map {
                        ui.add_space(3.0);
                        ui.horizontal(|ui| {
                            ui.add_sized(
                                [82.0, 18.0],
                                egui::Label::new(
                                    egui::RichText::new("Map Value Type")
                                        .size(10.5)
                                        .color(Color32::from_rgb(176, 184, 198)),
                                ),
                            );
                            if type_picker::draw_ue5_type_picker(
                                ui,
                                format!("var_map_val_picker_{}", vname),
                                &mut vd.map_value_type,
                                &mut vd.map_value_subtype,
                                ctx,
                            ) {
                                if let Some(obj) = vd.default_value.as_object_mut() {
                                    for v in obj.values_mut() {
                                        *v =
                                            BlueprintVariable::default_value_for(vd.map_value_type);
                                    }
                                }
                            }
                        });
                    }
                    ui.add_space(3.0);
                    ui.horizontal(|ui| {
                        ui.add_sized(
                            [82.0, 18.0],
                            egui::Label::new(
                                egui::RichText::new("Description")
                                    .size(10.5)
                                    .color(Color32::from_rgb(176, 184, 198)),
                            ),
                        );
                        ui.text_edit_singleline(&mut vd.tooltip);
                    });
                    ui.add_space(3.0);
                    if vd.container == engine_scripting::VariableContainer::Single {
                        ui.horizontal(|ui| {
                            ui.add_sized(
                                [82.0, 18.0],
                                egui::Label::new(
                                    egui::RichText::new("Default")
                                        .size(10.5)
                                        .color(Color32::from_rgb(176, 184, 198)),
                                ),
                            );
                            type_picker::draw_ue5_default_value_editor(ui, vd, ctx);
                        });
                        ui.add_space(3.0);
                    }
                    ui.horizontal(|ui| {
                        ui.add_sized(
                            [82.0, 18.0],
                            egui::Label::new(
                                egui::RichText::new("Category")
                                    .size(10.5)
                                    .color(Color32::from_rgb(176, 184, 198)),
                            ),
                        );
                        ui.text_edit_singleline(&mut vd.category);
                    });
                });
                if vd.container != engine_scripting::VariableContainer::Single {
                    draw_details_card(ui, |ui| {
                        ui.label(
                            egui::RichText::new(format!(
                                "DEFAULT VALUE ({})",
                                vd.container.label().to_uppercase()
                            ))
                            .size(9.2)
                            .strong()
                            .color(Color32::from_rgb(138, 148, 166)),
                        );
                        ui.add_space(4.0);
                        type_picker::draw_ue5_default_value_editor(ui, vd, ctx);
                    });
                }
                sync_var = Some((vd.name.clone(), vd.default_value.clone()));
                draw_details_card(ui, |ui| {
                    ui.checkbox(&mut vd.instance_editable, "Instance Editable");
                    ui.checkbox(&mut vd.read_only, "Blueprint Read Only");
                    ui.checkbox(&mut vd.expose_on_spawn, "Expose on Spawn");
                    ui.checkbox(&mut vd.is_private, "Private");
                    ui.checkbox(&mut vd.replicated, "Replicated (Network)");
                });
                egui::CollapsingHeader::new(
                    egui::RichText::new("Advanced")
                        .size(10.5)
                        .strong()
                        .color(Color32::from_rgb(176, 184, 198)),
                )
                .default_open(false)
                .show(ui, |ui| {
                    draw_details_card(ui, |ui| {
                        ui.checkbox(&mut vd.transient, "Transient");
                        ui.checkbox(&mut vd.save_game, "SaveGame");
                    });
                });
                ui.add_space(4.0);
                if ui
                    .add(
                        egui::Button::new(
                            egui::RichText::new("Delete Variable")
                                .color(Color32::WHITE)
                                .size(10.5),
                        )
                        .fill(Color32::from_rgb(168, 46, 52)),
                    )
                    .clicked()
                {
                    delete_var = true;
                }
            }
            if let Some((sn, sv)) = sync_var {
                graph.variables.insert(sn, sv);
            }
            if delete_var {
                graph.var_defs.retain(|v| v.name != vname);
                graph.variables.remove(&vname);
                state.selection = BpSelection::ClassDefaults;
            }
        }
        BpSelection::Function(fname) => {
            if let Some(f) = graph.functions.iter_mut().find(|f| f.name == fname) {
                draw_details_hero(
                    ui,
                    "ƒ",
                    &f.name.clone(),
                    "FUNCTION",
                    Color32::from_rgb(76, 206, 134),
                );
                draw_details_card(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.small("Category:");
                        ui.text_edit_singleline(&mut f.category);
                    });
                    ui.checkbox(&mut f.is_pure, "Pure Function (No Exec)");
                });
                draw_details_card(ui, |ui| {
                    ui.label(
                        egui::RichText::new("PARAMETERS")
                            .size(9.2)
                            .strong()
                            .color(Color32::from_rgb(138, 148, 166)),
                    );
                    ui.add_space(3.0);
                    for (pname, pt) in &f.inputs {
                        ui.horizontal(|ui| {
                            draw_details_pin_pill(ui, *pt);
                            ui.small(pname);
                        });
                    }
                    ui.horizontal(|ui| {
                        ui.add_sized(
                            [82.0, 18.0],
                            egui::TextEdit::singleline(&mut state.new_param_name),
                        );
                        egui::ComboBox::from_id_salt("fn_param_type")
                            .selected_text(pin_short_badge(state.new_param_type))
                            .width(46.0)
                            .show_ui(ui, |ui| {
                                for &pt in PinType::core_types()
                                    .iter()
                                    .chain(PinType::reference_types())
                                {
                                    ui.selectable_value(
                                        &mut state.new_param_type,
                                        pt,
                                        pt.ue5_name(),
                                    );
                                }
                            });
                        if ui.small_button("+In").clicked()
                            && !state.new_param_name.trim().is_empty()
                        {
                            f.inputs.push((
                                state.new_param_name.trim().to_string(),
                                state.new_param_type,
                            ));
                        }
                        if ui.small_button("+Out").clicked()
                            && !state.new_param_name.trim().is_empty()
                        {
                            f.outputs.push((
                                state.new_param_name.trim().to_string(),
                                state.new_param_type,
                            ));
                        }
                    });
                    if !f.outputs.is_empty() {
                        ui.add_space(4.0);
                        ui.small("Outputs:");
                        for (pname, pt) in &f.outputs {
                            ui.horizontal(|ui| {
                                draw_details_pin_pill(ui, *pt);
                                ui.small(pname);
                            });
                        }
                    }
                });
            }
        }
        BpSelection::Macro(mname) => {
            if let Some(m) = graph.macros.iter_mut().find(|m| m.name == mname) {
                draw_details_hero(
                    ui,
                    "❖",
                    &m.name.clone(),
                    "MACRO",
                    Color32::from_rgb(92, 202, 236),
                );
                draw_details_card(ui, |ui| {
                    ui.small("Description:");
                    ui.text_edit_singleline(&mut m.description);
                    ui.add_space(4.0);
                    ui.small(format!(
                        "Inputs: {} | Outputs: {}",
                        m.inputs.len(),
                        m.outputs.len()
                    ));
                    ui.horizontal(|ui| {
                        ui.add_sized(
                            [92.0, 18.0],
                            egui::TextEdit::singleline(&mut state.new_param_name),
                        );
                        if ui.small_button("+In").clicked()
                            && !state.new_param_name.trim().is_empty()
                        {
                            m.inputs.push((
                                state.new_param_name.trim().to_string(),
                                state.new_param_type,
                            ));
                        }
                        if ui.small_button("+Out").clicked()
                            && !state.new_param_name.trim().is_empty()
                        {
                            m.outputs.push((
                                state.new_param_name.trim().to_string(),
                                state.new_param_type,
                            ));
                        }
                    });
                });
            }
        }
        BpSelection::Dispatcher(dname) => {
            let mut commit_rename: Option<String> = None;
            let mut delete_disp = false;
            let mut spawn_req: Option<(String, BlueprintNodeKind)> = None;
            let mut spawn_assign = false;
            let self_bp_name = graph.name.clone();
            if let Some(d) = graph.dispatchers.iter_mut().find(|d| d.name == dname) {
                if state.dispatcher_rename_buf.is_empty()
                    && state.dispatcher_inline_rename.is_none()
                {
                    state.dispatcher_rename_buf = d.name.clone();
                }
                ui.horizontal(|ui| {
                    ui.colored_label(Color32::from_rgb(200, 95, 175), "⚡");
                    ui.strong("Event Dispatcher Details");
                });
                ui.separator();
                ui.small("Nome (rinomina e aggiorna tutti i nodi Call/Bind/Unbind):");
                ui.horizontal(|ui| {
                    let te = ui.add(
                        egui::TextEdit::singleline(&mut state.dispatcher_rename_buf)
                            .desired_width(145.0),
                    );
                    let enter = te.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if ui.small_button("✓ Rinomina").clicked() || enter {
                        let trimmed = state.dispatcher_rename_buf.trim().to_string();
                        if !trimmed.is_empty() && trimmed != d.name {
                            commit_rename = Some(trimmed);
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.small("Category:");
                    ui.text_edit_singleline(&mut d.category);
                });
                ui.small("Tooltip:");
                ui.text_edit_singleline(&mut d.tooltip);
                ui.separator();
                ui.strong(format!("Inputs ({})", d.params.len()));
                let mut remove_idx: Option<usize> = None;
                for (pi, (pname, ptype)) in d.params.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        ui.colored_label(
                            pin_color(*ptype),
                            format!("[{}]", pin_short_badge(*ptype)),
                        );
                        ui.add_sized([88.0, 18.0], egui::TextEdit::singleline(pname));
                        egui::ComboBox::from_id_salt(format!("disp_param_ty_{}_{}", dname, pi))
                            .selected_text(format!("{:?}", ptype))
                            .width(72.0)
                            .show_ui(ui, |ui| {
                                for pt in [
                                    PinType::Bool,
                                    PinType::Int,
                                    PinType::Float,
                                    PinType::String,
                                    PinType::Vec3,
                                    PinType::ObjectRef,
                                    PinType::Interface,
                                ] {
                                    ui.selectable_value(ptype, pt, format!("{:?}", pt));
                                }
                            });
                        if ui.small_button("✕").clicked() {
                            remove_idx = Some(pi);
                        }
                    });
                }
                if let Some(ri) = remove_idx {
                    d.params.remove(ri);
                }
                ui.horizontal(|ui| {
                    ui.add_sized(
                        [88.0, 18.0],
                        egui::TextEdit::singleline(&mut state.new_param_name),
                    );
                    egui::ComboBox::from_id_salt("disp_new_param_ty")
                        .selected_text(format!("{:?}", state.new_param_type))
                        .width(72.0)
                        .show_ui(ui, |ui| {
                            for pt in [
                                PinType::Bool,
                                PinType::Int,
                                PinType::Float,
                                PinType::String,
                                PinType::Vec3,
                                PinType::ObjectRef,
                                PinType::Interface,
                            ] {
                                ui.selectable_value(
                                    &mut state.new_param_type,
                                    pt,
                                    format!("{:?}", pt),
                                );
                            }
                        });
                    if ui.small_button("+ Param").clicked()
                        && !state.new_param_name.trim().is_empty()
                    {
                        d.params.push((
                            state.new_param_name.trim().to_string(),
                            state.new_param_type,
                        ));
                    }
                });
                ui.separator();
                ui.small("Azioni UE5 (aggiungi nodi all'EventGraph):");
                ui.horizontal_wrapped(|ui| {
                    if ui.small_button("⚡ Call").clicked() {
                        spawn_req = Some((
                            format!("Call {}", d.name),
                            BlueprintNodeKind::CallDispatcher {
                                dispatcher_name: d.name.clone(),
                            },
                        ));
                    }
                    if ui.small_button("🔗 Bind").clicked() {
                        spawn_req = Some((
                            format!("Bind Event to {}", d.name),
                            BlueprintNodeKind::BindEventToDispatcher {
                                target_blueprint: self_bp_name.clone(),
                                dispatcher_name: d.name.clone(),
                                bound_event: format!("{}_Event", d.name),
                            },
                        ));
                    }
                    if ui.small_button("✨ Assign").clicked() {
                        spawn_assign = true;
                    }
                    if ui.small_button("✂ Unbind").clicked() {
                        spawn_req = Some((
                            format!("Unbind Event from {}", d.name),
                            BlueprintNodeKind::UnbindEventFromDispatcher {
                                target_blueprint: self_bp_name.clone(),
                                dispatcher_name: d.name.clone(),
                                bound_event: format!("{}_Event", d.name),
                            },
                        ));
                    }
                    if ui.small_button("🧹 Unbind All").clicked() {
                        spawn_req = Some((
                            format!("Unbind All from {}", d.name),
                            BlueprintNodeKind::UnbindAllFromDispatcher {
                                target_blueprint: self_bp_name.clone(),
                                dispatcher_name: d.name.clone(),
                            },
                        ));
                    }
                });
                ui.separator();
                if ui.button("🗑 Delete Event Dispatcher").clicked() {
                    delete_disp = true;
                }
            }
            if let Some(new_name) = commit_rename {
                if graph.rename_dispatcher(&dname, &new_name) {
                    state.selection = BpSelection::Dispatcher(new_name.clone());
                    state.dispatcher_rename_buf = new_name;
                }
            } else if delete_disp {
                graph.delete_dispatcher(&dname);
                state.selection = BpSelection::ClassDefaults;
            } else if spawn_assign {
                state.active_tab = super::ActiveGraphTab::EventGraph;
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
                    BlueprintNodeKind::EventCustom {
                        event_name: ev_name,
                    },
                );
                // Auto-wire UE5 red Delegate pin from Custom Event header to Bind Event!
                graph.connect(ev_id, "delegate_out", bind_id, "event_delegate");
                state.selection = BpSelection::Node(bind_id);
            } else if let Some((title, kind)) = spawn_req {
                state.active_tab = super::ActiveGraphTab::EventGraph;
                let base_pos = [220.0 - state.pan_offset.x, 180.0 - state.pan_offset.y];
                let nid = graph.add_node(title, base_pos, kind);
                state.selection = BpSelection::Node(nid);
            }
        }
        BpSelection::SubGraph(gname) => {
            let mut commit_rename: Option<String> = None;
            let mut delete_sg = false;
            if let Some(eg) = graph.extra_graphs.iter().find(|g| g.name == gname) {
                if state.dispatcher_rename_buf.is_empty() {
                    state.dispatcher_rename_buf = eg.name.clone();
                }
                ui.strong("Event Graph Details");
                ui.separator();
                ui.small("Nome del Grafo:");
                ui.horizontal(|ui| {
                    let mut buf = eg.name.clone();
                    let te = ui.text_edit_singleline(&mut buf);
                    if te.changed() && !buf.trim().is_empty() && buf.trim() != gname {
                        commit_rename = Some(buf.trim().to_string());
                    }
                });
                ui.small(format!(
                    "Nodi: {} | Collegamenti: {}",
                    eg.graph.nodes.len(),
                    eg.graph.links.len()
                ));
                ui.separator();
                if ui.button("🗑 Delete Event Graph").clicked() {
                    delete_sg = true;
                }
            }
            if let Some(new_name) = commit_rename.filter(|name| {
                name != "EventGraph" && !graph.extra_graphs.iter().any(|g| g.name == *name)
            }) {
                state.push_root_undo(graph);
                if graph.rename_event_graph(&gname, &new_name) {
                    if state.active_tab == super::ActiveGraphTab::SubGraph(gname.clone()) {
                        state.active_tab = super::ActiveGraphTab::SubGraph(new_name.clone());
                    }
                    state.selection = BpSelection::SubGraph(new_name);
                }
            } else if delete_sg {
                state.push_root_undo(graph);
                graph.delete_event_graph(&gname);
                if state.active_tab == super::ActiveGraphTab::SubGraph(gname) {
                    state.active_tab = super::ActiveGraphTab::EventGraph;
                }
                state.selection = BpSelection::ClassDefaults;
            }
        }
        BpSelection::Node(nid) => {
            let picker_ctx = BpPickerContext::collect(graph, state, ctx);
            let mut del_node = false;
            let active = active_graph_mut(graph, &state.active_tab);
            let mut removed_sequence_pin = None;
            if let Some(node) = active.nodes.get_mut(&nid) {
                ui.strong("Node Details");
                ui.separator();
                ui.horizontal(|ui| {
                    ui.small("Title:");
                    ui.text_edit_singleline(&mut node.title);
                });
                ui.separator();
                let previous_sequence_count = match node.kind {
                    BlueprintNodeKind::Sequence { count } => Some(count),
                    _ => None,
                };
                edit_node_kind_properties(ui, &mut node.kind, &picker_ctx);
                if let BlueprintNodeKind::Sequence { count } = node.kind {
                    if previous_sequence_count.is_some_and(|previous| count < previous) {
                        removed_sequence_pin = Some(format!("then_{count}"));
                    }
                }
                ui.separator();
                if ui.button("Delete Node (Del)").clicked() {
                    del_node = true;
                }
            }
            if let Some(pin) = removed_sequence_pin {
                active.disconnect_pin(nid, &pin);
            }
            if del_node {
                active.nodes.remove(&nid);
                active
                    .links
                    .retain(|l| l.from_node != nid && l.to_node != nid);
                state.selection = BpSelection::ClassDefaults;
            }
        }
    }
}

/// Live UE5 Project & World Asset Registry snapshot used by Blueprint Node dropdown pickers.
struct BpPickerContext {
    levels: Vec<String>,
    player_start_tags: Vec<String>,
    actors: Vec<String>,
    tags: Vec<String>,
    materials: Vec<String>,
    meshes: Vec<String>,
    bp_vars: Vec<String>,
    gi_keys: Vec<String>,
    classes: Vec<String>,
    interfaces: Vec<String>,
    interface_methods: std::collections::HashMap<String, Vec<String>>,
    dispatchers: Vec<String>,
    custom_events: Vec<String>,
    functions: Vec<String>,
    input_actions: Vec<String>,
    input_contexts: Vec<String>,
}

impl BpPickerContext {
    fn collect(graph: &BlueprintGraph, state: &BlueprintEditorState, ctx: &EngineContext) -> Self {
        let levels: Vec<String> =
            engine_core::level_streaming::LevelStreamingManager::discover_project_levels(
                &state.project_content_dir,
            )
            .into_iter()
            .map(|(n, _)| n)
            .collect();

        let (actors, tags, player_start_tags) = {
            let w = ctx.world.read();
            let mut acts: Vec<String> = vec!["Player".into(), "Self".into()];
            let mut tgs: Vec<String> = vec![
                "Player".into(),
                "Enemy".into(),
                "NPC".into(),
                "Projectile".into(),
            ];
            let mut ptags: Vec<String> = vec!["Default".into()];
            for e in w.entities.values() {
                if !acts.contains(&e.name) {
                    acts.push(e.name.clone());
                }
                for t in &e.tags {
                    if !t.is_empty() && !tgs.contains(t) {
                        tgs.push(t.clone());
                    }
                }
                if e.class_name == "PlayerStart" || e.tags.contains("PlayerStart") {
                    if !ptags.contains(&e.name) {
                        ptags.push(e.name.clone());
                    }
                    for t in &e.tags {
                        if t != "PlayerStart" && !t.is_empty() && !ptags.contains(t) {
                            ptags.push(t.clone());
                        }
                    }
                }
            }
            acts[2..].sort();
            tgs[4..].sort();
            (acts, tgs, ptags)
        };

        let mut materials: Vec<String> = ctx
            .materials
            .read()
            .list()
            .into_iter()
            .map(|m| m.name.clone())
            .collect();
        materials.sort();

        let mut meshes: Vec<String> = vec![
            "cube".into(),
            "sphere".into(),
            "plane".into(),
            "cylinder".into(),
            "cone".into(),
        ];
        for k in ctx.list_mesh_names() {
            if !meshes.contains(&k) {
                meshes.push(k.clone());
            }
        }

        let bp_vars: Vec<String> = graph.var_defs.iter().map(|v| v.name.clone()).collect();

        let mut gi_keys: Vec<String> = ctx.game_instance.read().variables.keys().cloned().collect();
        gi_keys.sort();

        let (classes, interfaces, interface_methods) = {
            let reg = ctx.classes.read();
            let mut cls: Vec<String> = reg.classes.keys().cloned().collect();
            cls.sort();
            let mut ifaces: Vec<String> = reg.interfaces.keys().cloned().collect();
            ifaces.sort();
            let mut imethods = std::collections::HashMap::new();
            for (iname, bpi) in &reg.interfaces {
                imethods.insert(
                    iname.clone(),
                    bpi.methods.iter().map(|m| m.name.clone()).collect(),
                );
            }
            (cls, ifaces, imethods)
        };
        let mut dispatchers: Vec<String> =
            graph.dispatchers.iter().map(|d| d.name.clone()).collect();
        dispatchers.sort();
        let mut custom_events: Vec<String> = graph
            .nodes
            .values()
            .filter_map(|n| match &n.kind {
                BlueprintNodeKind::EventCustom { event_name } => Some(event_name.clone()),
                _ => None,
            })
            .collect();
        custom_events.sort();
        custom_events.dedup();
        let mut functions: Vec<String> = graph.functions.iter().map(|f| f.name.clone()).collect();
        functions.sort();
        functions.dedup();
        let (input_actions, input_contexts) = {
            let ei = ctx.enhanced_input.read();
            (ei.action_names(), ei.context_names())
        };

        Self {
            levels,
            player_start_tags,
            actors,
            tags,
            materials,
            meshes,
            bp_vars,
            gi_keys,
            classes,
            interfaces,
            interface_methods,
            dispatchers,
            custom_events,
            functions,
            input_actions,
            input_contexts,
        }
    }
}

/// UE5-style smart picker: clean ComboBox populated with real project/world assets + direct custom text edit!
fn draw_ue5_picker(
    ui: &mut egui::Ui,
    id_salt: &str,
    label: &str,
    value: &mut String,
    options: &[String],
    empty_hint: &str,
) {
    ui.small(label);
    let preview = if value.trim().is_empty() {
        empty_hint
    } else {
        value.as_str()
    };
    egui::ComboBox::from_id_salt(id_salt)
        .width(ui.available_width().max(140.0))
        .selected_text(preview)
        .show_ui(ui, |ui| {
            if options.is_empty() {
                ui.colored_label(Color32::from_gray(145), empty_hint);
            } else {
                for opt in options {
                    ui.selectable_value(value, opt.clone(), opt);
                }
            }
        });
    ui.horizontal(|ui| {
        ui.colored_label(Color32::from_gray(135), "✎");
        ui.add_sized(
            [ui.available_width().max(110.0), 18.0],
            egui::TextEdit::singleline(value).hint_text(empty_hint),
        );
    });
}

fn edit_node_kind_properties(
    ui: &mut egui::Ui,
    kind: &mut BlueprintNodeKind,
    pctx: &BpPickerContext,
) {
    let key_presets: Vec<String> = [
        "E",
        "F",
        "Space",
        "LeftShift",
        "Tab",
        "Q",
        "R",
        "1",
        "2",
        "3",
        "4",
        "LeftMouse",
        "RightMouse",
        "Escape",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let anim_presets: Vec<String> = ["Idle", "Walk", "Run", "Jump", "Attack", "Reload", "Death"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let surface_presets: Vec<String> = ["wood", "metal", "glass", "rock", "dirt", "water", "flesh"]
        .iter()
        .map(|s| s.to_string())
        .collect();

    match kind {
        BlueprintNodeKind::EventInputKey { key } => {
            draw_ue5_picker(
                ui,
                "bp_pk_key",
                "Input Key:",
                key,
                &key_presets,
                "Seleziona tasto...",
            );
        }
        BlueprintNodeKind::EventOnOverlap { tag_filter } => {
            let mut opts = vec![String::new()];
            opts.extend(pctx.tags.iter().cloned());
            ui.small("Overlap Tag Filter (vuoto = qualsiasi attore):");
            let preview = if tag_filter.trim().is_empty() {
                "(Qualsiasi Attore)"
            } else {
                tag_filter.as_str()
            };
            egui::ComboBox::from_id_salt("bp_pk_overlap_tag")
                .width(ui.available_width().max(140.0))
                .selected_text(preview)
                .show_ui(ui, |ui| {
                    ui.selectable_value(tag_filter, String::new(), "(Qualsiasi Attore)");
                    for t in &pctx.tags {
                        ui.selectable_value(tag_filter, t.clone(), t);
                    }
                });
            ui.text_edit_singleline(tag_filter);
        }
        BlueprintNodeKind::EventTimer {
            timer_name,
            interval,
        } => {
            ui.small("Timer Name:");
            ui.text_edit_singleline(timer_name);
            ui.add(
                egui::DragValue::new(interval)
                    .speed(0.1)
                    .range(0.05..=60.0)
                    .suffix(" s"),
            );
        }
        BlueprintNodeKind::EventCustom { event_name }
        | BlueprintNodeKind::CallCustomEvent { event_name } => {
            ui.small("Event Name:");
            ui.text_edit_singleline(event_name);
        }
        BlueprintNodeKind::Sequence { count } => {
            ui.small(format!(
                "Execution Outputs: Then 0 .. Then {}",
                (*count).clamp(2, 12) - 1
            ));
            ui.horizontal(|ui| {
                if ui
                    .add(
                        egui::Button::new(
                            egui::RichText::new("+ Add Pin")
                                .color(Color32::WHITE)
                                .size(10.5),
                        )
                        .fill(Color32::from_rgb(38, 138, 76)),
                    )
                    .clicked()
                    && *count < 12
                {
                    *count += 1;
                }
                if *count > 2 && ui.small_button("− Remove Pin").clicked() {
                    *count -= 1;
                }
            });
        }
        BlueprintNodeKind::ForLoop { start, end }
        | BlueprintNodeKind::ForLoopWithBreak { start, end } => {
            ui.add(egui::DragValue::new(start).prefix("First Index: "));
            ui.add(egui::DragValue::new(end).prefix("Last Index: "));
        }
        BlueprintNodeKind::WhileLoop { max_iterations } => {
            ui.add(
                egui::DragValue::new(max_iterations)
                    .range(1..=256)
                    .prefix("Max Iter: "),
            );
        }
        BlueprintNodeKind::Gate { start_open } => {
            ui.checkbox(start_open, "Start Open");
        }
        BlueprintNodeKind::SwitchOnIntCases {
            start_index,
            case_count,
            has_default,
        } => {
            ui.add(egui::DragValue::new(start_index).prefix("Start Index: "));
            ui.checkbox(has_default, "Has Default Pin");
            ui.add_space(4.0);
            ui.small(format!(
                "Case Pins: {} .. {}",
                *start_index,
                *start_index + (*case_count).clamp(1, 16) as i64 - 1
            ));
            ui.horizontal(|ui| {
                if ui
                    .add(
                        egui::Button::new(
                            egui::RichText::new("+ Add Pin")
                                .color(Color32::WHITE)
                                .size(10.5),
                        )
                        .fill(Color32::from_rgb(38, 138, 76)),
                    )
                    .clicked()
                    && *case_count < 16
                {
                    *case_count += 1;
                }
                if *case_count > 1 && ui.small_button("− Remove Pin").clicked() {
                    *case_count -= 1;
                }
            });
        }
        BlueprintNodeKind::SwitchOnString { case_a, case_b } => {
            ui.small("Case A:");
            ui.text_edit_singleline(case_a);
            ui.small("Case B:");
            ui.text_edit_singleline(case_b);
        }
        BlueprintNodeKind::SwitchOnStringList {
            cases,
            case_sensitive,
            has_default,
        } => {
            ui.checkbox(case_sensitive, "Case Sensitive");
            ui.checkbox(has_default, "Has Default Pin");
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.small(format!("Pin Names ({}):", cases.len()));
                if ui
                    .add(
                        egui::Button::new(
                            egui::RichText::new("+ Add Pin")
                                .color(Color32::WHITE)
                                .size(10.0),
                        )
                        .fill(Color32::from_rgb(38, 138, 76)),
                    )
                    .clicked()
                    && cases.len() < 16
                {
                    cases.push(format!("Case_{}", cases.len()));
                }
            });
            let mut rem: Option<usize> = None;
            for (i, c) in cases.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    ui.small(format!("[{i}]"));
                    ui.add_sized([120.0, 18.0], egui::TextEdit::singleline(c));
                    if ui.small_button("✕").clicked() {
                        rem = Some(i);
                    }
                });
            }
            if let Some(ri) = rem {
                cases.remove(ri);
            }
        }
        BlueprintNodeKind::SwitchOnName { cases, has_default } => {
            ui.checkbox(has_default, "Has Default Pin");
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.small(format!("Name Pins ({}):", cases.len()));
                if ui
                    .add(
                        egui::Button::new(
                            egui::RichText::new("+ Add Pin")
                                .color(Color32::WHITE)
                                .size(10.0),
                        )
                        .fill(Color32::from_rgb(38, 138, 76)),
                    )
                    .clicked()
                    && cases.len() < 16
                {
                    cases.push(format!("Name_{}", cases.len()));
                }
            });
            let mut rem: Option<usize> = None;
            for (i, c) in cases.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    ui.small(format!("[{i}]"));
                    ui.add_sized([120.0, 18.0], egui::TextEdit::singleline(c));
                    if ui.small_button("✕").clicked() {
                        rem = Some(i);
                    }
                });
            }
            if let Some(ri) = rem {
                cases.remove(ri);
            }
        }
        BlueprintNodeKind::SwitchOnEnum {
            enum_name,
            cases,
            has_default,
        } => {
            ui.horizontal(|ui| {
                ui.small("Enum:");
                ui.text_edit_singleline(enum_name);
            });
            ui.horizontal_wrapped(|ui| {
                if ui.small_button("AIState").clicked() {
                    *enum_name = "EAIState".into();
                    *cases = vec![
                        "Idle".into(),
                        "Patrol".into(),
                        "Chase".into(),
                        "Attack".into(),
                    ];
                }
                if ui.small_button("Weapon").clicked() {
                    *enum_name = "EWeaponType".into();
                    *cases = vec![
                        "Unarmed".into(),
                        "Pistol".into(),
                        "Shotgun".into(),
                        "Knife".into(),
                    ];
                }
                if ui.small_button("Mobility").clicked() {
                    *enum_name = "EMobility".into();
                    *cases = vec!["Static".into(), "Stationary".into(), "Movable".into()];
                }
            });
            ui.checkbox(has_default, "Has Default Pin");
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.small(format!("Enum Values ({}):", cases.len()));
                if ui
                    .add(
                        egui::Button::new(
                            egui::RichText::new("+ Add Pin")
                                .color(Color32::WHITE)
                                .size(10.0),
                        )
                        .fill(Color32::from_rgb(38, 138, 76)),
                    )
                    .clicked()
                    && cases.len() < 16
                {
                    cases.push(format!("Value_{}", cases.len()));
                }
            });
            let mut rem: Option<usize> = None;
            for (i, c) in cases.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    ui.small(format!("[{i}]"));
                    ui.add_sized([120.0, 18.0], egui::TextEdit::singleline(c));
                    if ui.small_button("✕").clicked() {
                        rem = Some(i);
                    }
                });
            }
            if let Some(ri) = rem {
                cases.remove(ri);
            }
        }
        BlueprintNodeKind::Delay { seconds } => {
            ui.add(
                egui::DragValue::new(seconds)
                    .speed(0.1)
                    .range(0.05..=60.0)
                    .suffix(" s"),
            );
        }
        BlueprintNodeKind::ConstFloat(v) => {
            ui.add(egui::DragValue::new(v).speed(0.1));
        }
        BlueprintNodeKind::ConstInt(v) => {
            ui.add(egui::DragValue::new(v));
        }
        BlueprintNodeKind::ConstBool(b) => {
            ui.checkbox(b, "Value");
        }
        BlueprintNodeKind::ConstString(s) => {
            ui.text_edit_singleline(s);
        }
        BlueprintNodeKind::ConstVec3(v) => {
            edit_vec3_inline(ui, "Vec3", v);
        }
        BlueprintNodeKind::GetVariable { name } | BlueprintNodeKind::SetVariable { name } => {
            draw_ue5_picker(
                ui,
                "bp_pk_var",
                "Blueprint Variable:",
                name,
                &pctx.bp_vars,
                "Seleziona variabile...",
            );
        }
        BlueprintNodeKind::IncrementVar { name, delta } => {
            draw_ue5_picker(
                ui,
                "bp_pk_inc_var",
                "Blueprint Variable:",
                name,
                &pctx.bp_vars,
                "Seleziona variabile...",
            );
            ui.add(egui::DragValue::new(delta).speed(0.5).prefix("Delta: "));
        }
        BlueprintNodeKind::ArrayPush { array_var }
        | BlueprintNodeKind::ArrayGet { array_var }
        | BlueprintNodeKind::ArrayLength { array_var }
        | BlueprintNodeKind::ArrayClear { array_var } => {
            draw_ue5_picker(
                ui,
                "bp_pk_arr_var",
                "Array Variable:",
                array_var,
                &pctx.bp_vars,
                "Seleziona array...",
            );
        }
        BlueprintNodeKind::MathClamp { min, max } | BlueprintNodeKind::RandomFloat { min, max } => {
            ui.add(egui::DragValue::new(min).speed(0.1).prefix("Min: "));
            ui.add(egui::DragValue::new(max).speed(0.1).prefix("Max: "));
        }
        BlueprintNodeKind::RandomInt { min, max } => {
            ui.add(egui::DragValue::new(min).prefix("Min: "));
            ui.add(egui::DragValue::new(max).prefix("Max: "));
        }
        BlueprintNodeKind::PrintLog { message } => {
            ui.small("Messaggio (Print String / Output Log):");
            ui.text_edit_singleline(message);
        }
        BlueprintNodeKind::SpawnEntity {
            name,
            mesh,
            material,
            position,
        } => {
            ui.small("Actor Name:");
            ui.text_edit_singleline(name);
            draw_ue5_picker(
                ui,
                "bp_pk_mesh",
                "Mesh Asset:",
                mesh,
                &pctx.meshes,
                "Seleziona mesh...",
            );
            draw_ue5_picker(
                ui,
                "bp_pk_mat",
                "Material Asset:",
                material,
                &pctx.materials,
                "Seleziona materiale...",
            );
            edit_vec3_inline(ui, "Pos", position);
        }
        BlueprintNodeKind::DestroyEntity { entity_name }
        | BlueprintNodeKind::GetActorLocation { entity_name } => {
            draw_ue5_picker(
                ui,
                "bp_pk_actor",
                "Target Actor:",
                entity_name,
                &pctx.actors,
                "Seleziona attore...",
            );
        }
        BlueprintNodeKind::MoveEntity { entity_name, delta } => {
            draw_ue5_picker(
                ui,
                "bp_pk_move_act",
                "Target Actor:",
                entity_name,
                &pctx.actors,
                "Seleziona attore...",
            );
            edit_vec3_inline(ui, "Delta/s", delta);
        }
        BlueprintNodeKind::SetEntityPosition {
            entity_name,
            position,
        } => {
            draw_ue5_picker(
                ui,
                "bp_pk_pos_act",
                "Target Actor:",
                entity_name,
                &pctx.actors,
                "Seleziona attore...",
            );
            edit_vec3_inline(ui, "Pos", position);
        }
        BlueprintNodeKind::RotateEntityYaw {
            entity_name,
            degrees_per_sec,
        } => {
            draw_ue5_picker(
                ui,
                "bp_pk_rot_act",
                "Target Actor:",
                entity_name,
                &pctx.actors,
                "Seleziona attore...",
            );
            ui.add(egui::DragValue::new(degrees_per_sec).suffix(" deg/s"));
        }
        BlueprintNodeKind::SetActorScale { entity_name, scale } => {
            draw_ue5_picker(
                ui,
                "bp_pk_scl_act",
                "Target Actor:",
                entity_name,
                &pctx.actors,
                "Seleziona attore...",
            );
            edit_vec3_inline(ui, "Scale", scale);
        }
        BlueprintNodeKind::LookAtTarget {
            entity_name,
            target_name,
        } => {
            draw_ue5_picker(
                ui,
                "bp_pk_la_act",
                "Actor:",
                entity_name,
                &pctx.actors,
                "Seleziona attore...",
            );
            draw_ue5_picker(
                ui,
                "bp_pk_la_tgt",
                "Look At Target:",
                target_name,
                &pctx.actors,
                "Seleziona target...",
            );
        }
        BlueprintNodeKind::SetEntityMaterial {
            entity_name,
            material,
        } => {
            draw_ue5_picker(
                ui,
                "bp_pk_sm_act",
                "Target Actor:",
                entity_name,
                &pctx.actors,
                "Seleziona attore...",
            );
            draw_ue5_picker(
                ui,
                "bp_pk_sm_mat",
                "Material Asset:",
                material,
                &pctx.materials,
                "Seleziona materiale...",
            );
        }
        BlueprintNodeKind::SetEntityActive {
            entity_name,
            active,
        } => {
            draw_ue5_picker(
                ui,
                "bp_pk_sa_act",
                "Target Actor:",
                entity_name,
                &pctx.actors,
                "Seleziona attore...",
            );
            ui.checkbox(active, "Visible / Active");
        }
        BlueprintNodeKind::ApplyDamage {
            target_name,
            amount,
        } => {
            draw_ue5_picker(
                ui,
                "bp_pk_dmg_act",
                "Target Actor:",
                target_name,
                &pctx.actors,
                "Seleziona attore...",
            );
            ui.add(egui::DragValue::new(amount).speed(1.0).prefix("Damage: "));
        }
        BlueprintNodeKind::AddPhysicsImpulse {
            entity_name,
            impulse,
        } => {
            draw_ue5_picker(
                ui,
                "bp_pk_imp_act",
                "Target Actor:",
                entity_name,
                &pctx.actors,
                "Seleziona attore...",
            );
            edit_vec3_inline(ui, "Impulse", impulse);
        }
        BlueprintNodeKind::PlayAnimation {
            entity_name,
            state_name,
        } => {
            draw_ue5_picker(
                ui,
                "bp_pk_anim_act",
                "Character Actor:",
                entity_name,
                &pctx.actors,
                "Seleziona personaggio...",
            );
            draw_ue5_picker(
                ui,
                "bp_pk_anim_st",
                "Anim State:",
                state_name,
                &anim_presets,
                "Idle/Walk/Run...",
            );
        }
        BlueprintNodeKind::LineTraceByChannel {
            origin_entity,
            distance,
            out_hit_actor_var,
            out_hit_distance_var,
            log_hit,
            trace_channel,
            trace_complex,
            ignore_self,
            ignore_actors,
            draw_debug,
            debug_duration,
        } => {
            let channels: Vec<String> = [
                "Visibility",
                "Camera",
                "Pawn",
                "WorldStatic",
                "WorldDynamic",
                "Interactable",
                "Weapon",
                "PhysicsBody",
            ]
            .iter()
            .map(|s| s.to_string())
            .collect();
            let debug_modes: Vec<String> = ["None", "ForOneFrame", "ForDuration", "Persistent"]
                .iter()
                .map(|s| s.to_string())
                .collect();
            draw_ue5_picker(
                ui,
                "bp_pk_lt_ch",
                "Trace Channel:",
                trace_channel,
                &channels,
                "Visibility",
            );
            draw_ue5_picker(
                ui,
                "bp_pk_lt_act",
                "Origin Actor (if Start unconnected):",
                origin_entity,
                &pctx.actors,
                "Seleziona origine...",
            );
            ui.add(
                egui::DragValue::new(distance)
                    .speed(0.5)
                    .range(0.5..=500.0)
                    .prefix("Range (m): "),
            );
            ui.checkbox(ignore_self, "Ignore Self");
            ui.checkbox(trace_complex, "Trace Complex");
            ui.small("Actors to Ignore (CSV):");
            ui.text_edit_singleline(ignore_actors);
            draw_ue5_picker(
                ui,
                "bp_pk_lt_dbg",
                "Draw Debug Type:",
                draw_debug,
                &debug_modes,
                "None",
            );
            if draw_debug == "ForDuration" {
                ui.add(
                    egui::DragValue::new(debug_duration)
                        .speed(0.1)
                        .range(0.1..=30.0)
                        .prefix("Debug Time (s): "),
                );
            }
            ui.separator();
            draw_ue5_picker(
                ui,
                "bp_pk_lt_v1",
                "Out Hit Actor Var:",
                out_hit_actor_var,
                &pctx.bp_vars,
                "Variabile output...",
            );
            draw_ue5_picker(
                ui,
                "bp_pk_lt_v2",
                "Out Distance Var:",
                out_hit_distance_var,
                &pctx.bp_vars,
                "Variabile distanza...",
            );
            ui.checkbox(log_hit, "Log Hit in Output Log");
        }
        BlueprintNodeKind::MultiLineTraceByChannel {
            origin_entity,
            distance,
            trace_channel,
            ignore_self,
            ignore_actors,
            draw_debug,
            debug_duration,
        } => {
            let channels: Vec<String> = [
                "Visibility",
                "Camera",
                "Pawn",
                "WorldStatic",
                "WorldDynamic",
                "Interactable",
                "Weapon",
                "PhysicsBody",
            ]
            .iter()
            .map(|s| s.to_string())
            .collect();
            let debug_modes: Vec<String> = ["None", "ForOneFrame", "ForDuration", "Persistent"]
                .iter()
                .map(|s| s.to_string())
                .collect();
            draw_ue5_picker(
                ui,
                "bp_pk_mlt_ch",
                "Trace Channel:",
                trace_channel,
                &channels,
                "Visibility",
            );
            draw_ue5_picker(
                ui,
                "bp_pk_mlt_act",
                "Origin Actor:",
                origin_entity,
                &pctx.actors,
                "Seleziona origine...",
            );
            ui.add(
                egui::DragValue::new(distance)
                    .speed(0.5)
                    .range(0.5..=500.0)
                    .prefix("Range (m): "),
            );
            ui.checkbox(ignore_self, "Ignore Self");
            ui.small("Actors to Ignore (CSV):");
            ui.text_edit_singleline(ignore_actors);
            draw_ue5_picker(
                ui,
                "bp_pk_mlt_dbg",
                "Draw Debug Type:",
                draw_debug,
                &debug_modes,
                "None",
            );
            if draw_debug == "ForDuration" {
                ui.add(
                    egui::DragValue::new(debug_duration)
                        .speed(0.1)
                        .range(0.1..=30.0)
                        .prefix("Debug Time (s): "),
                );
            }
        }
        BlueprintNodeKind::LineTraceForObjects {
            origin_entity,
            distance,
            object_type,
            ignore_self,
            ignore_actors,
            draw_debug,
            debug_duration,
        } => {
            let obj_types: Vec<String> = [
                "WorldStatic",
                "WorldDynamic",
                "Pawn",
                "PhysicsBody",
                "Interactable",
                "Destructible",
                "Vehicle",
            ]
            .iter()
            .map(|s| s.to_string())
            .collect();
            let debug_modes: Vec<String> = ["None", "ForOneFrame", "ForDuration", "Persistent"]
                .iter()
                .map(|s| s.to_string())
                .collect();
            draw_ue5_picker(
                ui,
                "bp_pk_lto_obj",
                "Object Type:",
                object_type,
                &obj_types,
                "Interactable",
            );
            draw_ue5_picker(
                ui,
                "bp_pk_lto_act",
                "Origin Actor:",
                origin_entity,
                &pctx.actors,
                "Seleziona origine...",
            );
            ui.add(
                egui::DragValue::new(distance)
                    .speed(0.5)
                    .range(0.5..=500.0)
                    .prefix("Range (m): "),
            );
            ui.checkbox(ignore_self, "Ignore Self");
            ui.small("Actors to Ignore (CSV):");
            ui.text_edit_singleline(ignore_actors);
            draw_ue5_picker(
                ui,
                "bp_pk_lto_dbg",
                "Draw Debug Type:",
                draw_debug,
                &debug_modes,
                "None",
            );
            if draw_debug == "ForDuration" {
                ui.add(
                    egui::DragValue::new(debug_duration)
                        .speed(0.1)
                        .range(0.1..=30.0)
                        .prefix("Debug Time (s): "),
                );
            }
        }
        BlueprintNodeKind::SphereTraceByChannel {
            origin_entity,
            distance,
            radius,
            trace_channel,
            ignore_self,
            ignore_actors,
            draw_debug,
            debug_duration,
        }
        | BlueprintNodeKind::MultiSphereTraceByChannel {
            origin_entity,
            distance,
            radius,
            trace_channel,
            ignore_self,
            ignore_actors,
            draw_debug,
            debug_duration,
        } => {
            let channels: Vec<String> = [
                "Visibility",
                "Camera",
                "Pawn",
                "WorldStatic",
                "WorldDynamic",
                "Interactable",
                "Weapon",
                "PhysicsBody",
            ]
            .iter()
            .map(|s| s.to_string())
            .collect();
            let debug_modes: Vec<String> = ["None", "ForOneFrame", "ForDuration", "Persistent"]
                .iter()
                .map(|s| s.to_string())
                .collect();
            draw_ue5_picker(
                ui,
                "bp_pk_st_ch",
                "Trace Channel:",
                trace_channel,
                &channels,
                "Visibility",
            );
            draw_ue5_picker(
                ui,
                "bp_pk_st_act",
                "Origin Actor:",
                origin_entity,
                &pctx.actors,
                "Seleziona origine...",
            );
            ui.add(
                egui::DragValue::new(distance)
                    .speed(0.5)
                    .range(0.5..=500.0)
                    .prefix("Range (m): "),
            );
            ui.add(
                egui::DragValue::new(radius)
                    .speed(0.05)
                    .range(0.05..=25.0)
                    .prefix("Radius (m): "),
            );
            ui.checkbox(ignore_self, "Ignore Self");
            ui.small("Actors to Ignore (CSV):");
            ui.text_edit_singleline(ignore_actors);
            draw_ue5_picker(
                ui,
                "bp_pk_st_dbg",
                "Draw Debug Type:",
                draw_debug,
                &debug_modes,
                "None",
            );
            if draw_debug == "ForDuration" {
                ui.add(
                    egui::DragValue::new(debug_duration)
                        .speed(0.1)
                        .range(0.1..=30.0)
                        .prefix("Debug Time (s): "),
                );
            }
        }
        BlueprintNodeKind::BoxTraceByChannel {
            origin_entity,
            distance,
            half_size,
            trace_channel,
            ignore_self,
            ignore_actors,
            draw_debug,
            debug_duration,
        } => {
            let channels: Vec<String> = [
                "Visibility",
                "Camera",
                "Pawn",
                "WorldStatic",
                "WorldDynamic",
                "Interactable",
                "Weapon",
                "PhysicsBody",
            ]
            .iter()
            .map(|s| s.to_string())
            .collect();
            let debug_modes: Vec<String> = ["None", "ForOneFrame", "ForDuration", "Persistent"]
                .iter()
                .map(|s| s.to_string())
                .collect();
            draw_ue5_picker(
                ui,
                "bp_pk_bt_ch",
                "Trace Channel:",
                trace_channel,
                &channels,
                "Visibility",
            );
            draw_ue5_picker(
                ui,
                "bp_pk_bt_act",
                "Origin Actor:",
                origin_entity,
                &pctx.actors,
                "Seleziona origine...",
            );
            ui.add(
                egui::DragValue::new(distance)
                    .speed(0.5)
                    .range(0.5..=500.0)
                    .prefix("Range (m): "),
            );
            edit_vec3_inline(ui, "Half Size", half_size);
            ui.checkbox(ignore_self, "Ignore Self");
            ui.small("Actors to Ignore (CSV):");
            ui.text_edit_singleline(ignore_actors);
            draw_ue5_picker(
                ui,
                "bp_pk_bt_dbg",
                "Draw Debug Type:",
                draw_debug,
                &debug_modes,
                "None",
            );
            if draw_debug == "ForDuration" {
                ui.add(
                    egui::DragValue::new(debug_duration)
                        .speed(0.1)
                        .range(0.1..=30.0)
                        .prefix("Debug Time (s): "),
                );
            }
        }
        BlueprintNodeKind::CapsuleTraceByChannel {
            origin_entity,
            distance,
            radius,
            half_height,
            trace_channel,
            ignore_self,
            ignore_actors,
            draw_debug,
            debug_duration,
        } => {
            let channels: Vec<String> = [
                "Visibility",
                "Camera",
                "Pawn",
                "WorldStatic",
                "WorldDynamic",
                "Interactable",
                "Weapon",
                "PhysicsBody",
            ]
            .iter()
            .map(|s| s.to_string())
            .collect();
            let debug_modes: Vec<String> = ["None", "ForOneFrame", "ForDuration", "Persistent"]
                .iter()
                .map(|s| s.to_string())
                .collect();
            draw_ue5_picker(
                ui,
                "bp_pk_ct_ch",
                "Trace Channel:",
                trace_channel,
                &channels,
                "Visibility",
            );
            draw_ue5_picker(
                ui,
                "bp_pk_ct_act",
                "Origin Actor:",
                origin_entity,
                &pctx.actors,
                "Seleziona origine...",
            );
            ui.add(
                egui::DragValue::new(distance)
                    .speed(0.5)
                    .range(0.5..=500.0)
                    .prefix("Range (m): "),
            );
            ui.add(
                egui::DragValue::new(radius)
                    .speed(0.05)
                    .range(0.05..=10.0)
                    .prefix("Radius (m): "),
            );
            ui.add(
                egui::DragValue::new(half_height)
                    .speed(0.05)
                    .range(0.1..=10.0)
                    .prefix("Half Height (m): "),
            );
            ui.checkbox(ignore_self, "Ignore Self");
            ui.small("Actors to Ignore (CSV):");
            ui.text_edit_singleline(ignore_actors);
            draw_ue5_picker(
                ui,
                "bp_pk_ct_dbg",
                "Draw Debug Type:",
                draw_debug,
                &debug_modes,
                "None",
            );
            if draw_debug == "ForDuration" {
                ui.add(
                    egui::DragValue::new(debug_duration)
                        .speed(0.1)
                        .range(0.1..=30.0)
                        .prefix("Debug Time (s): "),
                );
            }
        }
        BlueprintNodeKind::SphereOverlapActors {
            origin_entity,
            radius,
            object_filter,
            ignore_self,
            ignore_actors,
        } => {
            let obj_types: Vec<String> = [
                "All",
                "WorldStatic",
                "WorldDynamic",
                "Pawn",
                "PhysicsBody",
                "Interactable",
                "Destructible",
                "Vehicle",
            ]
            .iter()
            .map(|s| s.to_string())
            .collect();
            draw_ue5_picker(
                ui,
                "bp_pk_so_obj",
                "Object Filter:",
                object_filter,
                &obj_types,
                "Interactable",
            );
            draw_ue5_picker(
                ui,
                "bp_pk_so_act",
                "Origin Actor (if Center unconnected):",
                origin_entity,
                &pctx.actors,
                "Seleziona origine...",
            );
            ui.add(
                egui::DragValue::new(radius)
                    .speed(0.1)
                    .range(0.1..=100.0)
                    .prefix("Radius (m): "),
            );
            ui.checkbox(ignore_self, "Ignore Self");
            ui.small("Actors to Ignore (CSV):");
            ui.text_edit_singleline(ignore_actors);
        }
        BlueprintNodeKind::GetActorForwardVector { entity_name } => {
            draw_ue5_picker(
                ui,
                "bp_pk_fwd_act",
                "Target Actor:",
                entity_name,
                &pctx.actors,
                "Seleziona attore...",
            );
        }
        BlueprintNodeKind::GetCameraRay { distance } => {
            ui.add(
                egui::DragValue::new(distance)
                    .speed(0.5)
                    .range(0.5..=500.0)
                    .prefix("Ray Distance (m): "),
            );
        }
        BlueprintNodeKind::MoveNpcTo {
            entity_name,
            destination,
        } => {
            draw_ue5_picker(
                ui,
                "bp_pk_npc_act",
                "NPC Actor:",
                entity_name,
                &pctx.actors,
                "Seleziona NPC...",
            );
            edit_vec3_inline(ui, "Dest", destination);
        }
        BlueprintNodeKind::SetHudText { widget_name, text } => {
            ui.small("Widget Name:");
            ui.text_edit_singleline(widget_name);
            ui.small("Text:");
            ui.text_edit_singleline(text);
        }
        BlueprintNodeKind::OpenLevel { level_name } => {
            draw_ue5_picker(
                ui,
                "bp_pk_open_lvl",
                "🗺 Livello di Destinazione (Progetto Corrente):",
                level_name,
                &pctx.levels,
                "Nessuna mappa in Content/",
            );
        }
        BlueprintNodeKind::OpenLevelTravel {
            level_name,
            player_start_tag,
            fade_s,
        } => {
            draw_ue5_picker(
                ui,
                "bp_pk_travel_lvl",
                "🗺 Livello di Destinazione (Progetto Corrente):",
                level_name,
                &pctx.levels,
                "Nessuna mappa in Content/",
            );
            draw_ue5_picker(
                ui,
                "bp_pk_travel_ps",
                "🚩 PlayerStart Tag:",
                player_start_tag,
                &pctx.player_start_tags,
                "Default",
            );
            ui.add(egui::Slider::new(fade_s, 0.0..=3.0).text("Fade (s)"));
        }
        BlueprintNodeKind::LoadStreamLevel {
            level_name,
            make_visible,
        } => {
            draw_ue5_picker(
                ui,
                "bp_pk_stream_load",
                "⬇ Sub-Level da Caricare:",
                level_name,
                &pctx.levels,
                "Seleziona mappa...",
            );
            ui.checkbox(make_visible, "Make Visible After Load");
        }
        BlueprintNodeKind::UnloadStreamLevel { level_name } => {
            draw_ue5_picker(
                ui,
                "bp_pk_stream_unload",
                "⬆ Sub-Level da Scaricare:",
                level_name,
                &pctx.levels,
                "Seleziona mappa...",
            );
        }
        BlueprintNodeKind::GetGameInstanceVar { key } => {
            draw_ue5_picker(
                ui,
                "bp_pk_gi_get",
                "🌐 Global GameInstance Key:",
                key,
                &pctx.gi_keys,
                "Seleziona o scrivi chiave...",
            );
        }
        BlueprintNodeKind::SetGameInstanceVar { key, value } => {
            draw_ue5_picker(
                ui,
                "bp_pk_gi_set",
                "🌐 Global GameInstance Key:",
                key,
                &pctx.gi_keys,
                "Seleziona o scrivi chiave...",
            );
            ui.small("Value (JSON or String):");
            ui.text_edit_singleline(value);
        }
        BlueprintNodeKind::SaveGameSlot { slot_name }
        | BlueprintNodeKind::LoadGameSlot { slot_name } => {
            ui.small("Save Slot:");
            ui.text_edit_singleline(slot_name);
        }
        BlueprintNodeKind::PlaySoundSurface { surface } => {
            draw_ue5_picker(
                ui,
                "bp_pk_surf",
                "Surface Material:",
                surface,
                &surface_presets,
                "wood/metal/rock...",
            );
        }
        BlueprintNodeKind::FireHook { hook_name, .. }
        | BlueprintNodeKind::EventOnHook { hook_name } => {
            ui.small("Hook Name:");
            ui.text_edit_singleline(hook_name);
        }
        BlueprintNodeKind::CameraShake { intensity } => {
            ui.add(egui::Slider::new(intensity, 0.0..=1.5).text("Intensity"));
        }
        BlueprintNodeKind::CallFunction { function_name } => {
            ui.small(format!("Target Function: {}", function_name));
        }
        BlueprintNodeKind::CallMacro { macro_name } => {
            ui.small(format!("Target Macro: {}", macro_name));
        }
        BlueprintNodeKind::ConstRotator(r) => {
            ui.small("Rotator (Roll, Pitch, Yaw°):");
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(&mut r[0]).speed(1.0).prefix("R:"));
                ui.add(egui::DragValue::new(&mut r[1]).speed(1.0).prefix("P:"));
                ui.add(egui::DragValue::new(&mut r[2]).speed(1.0).prefix("Y:"));
            });
        }
        BlueprintNodeKind::GetActorRotation { entity_name }
        | BlueprintNodeKind::GetActorScale3D { entity_name }
        | BlueprintNodeKind::GetActorTransform { entity_name }
        | BlueprintNodeKind::SetActorTransform { entity_name }
        | BlueprintNodeKind::GetActorRightVector { entity_name }
        | BlueprintNodeKind::GetActorUpVector { entity_name } => {
            draw_ue5_picker(
                ui,
                "bp_pk_act_tf",
                "Target Actor:",
                entity_name,
                &pctx.actors,
                "Seleziona attore...",
            );
        }
        BlueprintNodeKind::SetActorRotation {
            entity_name,
            rotation,
        } => {
            draw_ue5_picker(
                ui,
                "bp_pk_act_srot",
                "Target Actor:",
                entity_name,
                &pctx.actors,
                "Seleziona attore...",
            );
            ui.small("Default Rotation (Roll, Pitch, Yaw°):");
            ui.horizontal(|ui| {
                ui.add(
                    egui::DragValue::new(&mut rotation[0])
                        .speed(1.0)
                        .prefix("R:"),
                );
                ui.add(
                    egui::DragValue::new(&mut rotation[1])
                        .speed(1.0)
                        .prefix("P:"),
                );
                ui.add(
                    egui::DragValue::new(&mut rotation[2])
                        .speed(1.0)
                        .prefix("Y:"),
                );
            });
        }
        BlueprintNodeKind::AddActorWorldOffset { entity_name, delta } => {
            draw_ue5_picker(
                ui,
                "bp_pk_act_aoff",
                "Target Actor:",
                entity_name,
                &pctx.actors,
                "Seleziona attore...",
            );
            ui.small("Delta Location (X, Y, Z):");
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(&mut delta[0]).speed(0.1).prefix("X:"));
                ui.add(egui::DragValue::new(&mut delta[1]).speed(0.1).prefix("Y:"));
                ui.add(egui::DragValue::new(&mut delta[2]).speed(0.1).prefix("Z:"));
            });
        }
        BlueprintNodeKind::AddActorWorldRotation { entity_name, delta } => {
            draw_ue5_picker(
                ui,
                "bp_pk_act_arot",
                "Target Actor:",
                entity_name,
                &pctx.actors,
                "Seleziona attore...",
            );
            ui.small("Delta Rotation (Roll, Pitch, Yaw°):");
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(&mut delta[0]).speed(1.0).prefix("R:"));
                ui.add(egui::DragValue::new(&mut delta[1]).speed(1.0).prefix("P:"));
                ui.add(egui::DragValue::new(&mut delta[2]).speed(1.0).prefix("Y:"));
            });
        }
        BlueprintNodeKind::PlayCutscene { cutscene_actor } => {
            draw_ue5_picker(
                ui,
                "bp_pk_play_cs",
                "Cutscene Actor:",
                cutscene_actor,
                &pctx.actors,
                "Cutscene_HotelWakeUp",
            );
        }
        BlueprintNodeKind::CreateWidget { widget_class }
        | BlueprintNodeKind::RemoveFromParent { widget_class } => {
            let widgets = vec![
                "WBP_MainMenu".to_string(),
                "WBP_Inventory".to_string(),
                "WBP_MainHUD".to_string(),
            ];
            draw_ue5_picker(
                ui,
                "bp_pk_umg_cls",
                "Widget Class:",
                widget_class,
                &widgets,
                "WBP_MainMenu",
            );
        }
        BlueprintNodeKind::AddToViewport {
            widget_class,
            z_order,
        } => {
            let widgets = vec![
                "WBP_MainMenu".to_string(),
                "WBP_Inventory".to_string(),
                "WBP_MainHUD".to_string(),
            ];
            draw_ue5_picker(
                ui,
                "bp_pk_umg_add",
                "Widget Class:",
                widget_class,
                &widgets,
                "WBP_MainMenu",
            );
            ui.horizontal(|ui| {
                ui.small("Z-Order:");
                ui.add(egui::DragValue::new(z_order).speed(1).range(-100..=100));
            });
        }
        BlueprintNodeKind::SetShowMouseCursor { show } => {
            ui.checkbox(show, "Show Mouse Cursor");
        }
        BlueprintNodeKind::LevelActorRef {
            actor_name,
            actor_class,
        } => {
            draw_ue5_picker(
                ui,
                "bp_pk_lvl_ref",
                "Scene Actor:",
                actor_name,
                &pctx.actors,
                "Seleziona Actor nella scena...",
            );
            ui.horizontal(|ui| {
                ui.small("Class:");
                ui.text_edit_singleline(actor_class);
            });
        }
        BlueprintNodeKind::DoN { n } => {
            ui.horizontal(|ui| {
                ui.small("Max Executions (N):");
                ui.add(egui::DragValue::new(n).speed(1).range(1..=10000));
            });
        }
        BlueprintNodeKind::MultiGate {
            start_index,
            is_loop,
        } => {
            ui.horizontal(|ui| {
                ui.small("Start Index:");
                ui.add(egui::DragValue::new(start_index).speed(1).range(0..=3));
            });
            ui.checkbox(is_loop, "Loop (riparte da Out 0)");
        }
        BlueprintNodeKind::RetriggerableDelay { seconds } => {
            ui.horizontal(|ui| {
                ui.small("Duration (s):");
                ui.add(
                    egui::DragValue::new(seconds)
                        .speed(0.05)
                        .range(0.01..=120.0)
                        .suffix(" s"),
                );
            });
        }
        BlueprintNodeKind::ForEachLoop { array_var }
        | BlueprintNodeKind::ArrayContains { array_var }
        | BlueprintNodeKind::ArrayFind { array_var }
        | BlueprintNodeKind::ArrayRemoveIndex { array_var }
        | BlueprintNodeKind::ArrayLastIndex { array_var } => {
            draw_ue5_picker(
                ui,
                "bp_pk_arr_var",
                "Array Variable:",
                array_var,
                &pctx.bp_vars,
                "Nome variabile array...",
            );
        }
        BlueprintNodeKind::GetAllActorsOfClass {
            actor_class,
            out_array_var,
        } => {
            draw_ue5_picker(
                ui,
                "bp_pk_gaoc_cls",
                "Actor Class:",
                actor_class,
                &pctx.classes,
                "Actor / BP_...",
            );
            ui.horizontal(|ui| {
                ui.small("Out Array Var:");
                ui.text_edit_singleline(out_array_var);
            });
        }
        BlueprintNodeKind::GetAllActorsWithTag { tag, out_array_var } => {
            draw_ue5_picker(
                ui,
                "bp_pk_gawt_tag",
                "Tag:",
                tag,
                &pctx.tags,
                "Enemy / Player...",
            );
            ui.horizontal(|ui| {
                ui.small("Out Array Var:");
                ui.text_edit_singleline(out_array_var);
            });
        }
        BlueprintNodeKind::ActorHasTag { entity_name, tag }
        | BlueprintNodeKind::AddActorTag { entity_name, tag }
        | BlueprintNodeKind::RemoveActorTag { entity_name, tag } => {
            draw_ue5_picker(
                ui,
                "bp_pk_atag_ent",
                "Target Actor:",
                entity_name,
                &pctx.actors,
                "Actor...",
            );
            draw_ue5_picker(ui, "bp_pk_atag_tag", "Tag:", tag, &pctx.tags, "Tag...");
        }
        BlueprintNodeKind::SetGamePaused { paused } => {
            ui.checkbox(paused, "Paused");
        }
        BlueprintNodeKind::SetGlobalTimeDilation { dilation } => {
            ui.add(egui::Slider::new(dilation, 0.05..=4.0).text("Time Dilation"));
        }
        BlueprintNodeKind::SetTimerByEvent {
            event_name,
            time,
            looping,
            max_once_per_frame,
            initial_start_delay,
            initial_start_delay_variance,
        } => {
            ui.small(
                egui::RichText::new(
                    "Collega il pin rosso Event a un Custom Event, oppure scegli il fallback:",
                )
                .color(Color32::from_rgb(160, 172, 192)),
            );
            draw_ue5_picker(
                ui,
                "bp_pk_tmr_ev",
                "Fallback Event:",
                event_name,
                &pctx.custom_events,
                "CustomEvent...",
            );
            ui.horizontal(|ui| {
                ui.small("Time (s):");
                ui.add(
                    egui::DragValue::new(time)
                        .speed(0.05)
                        .range(0.0..=3600.0)
                        .suffix(" s"),
                );
            });
            ui.checkbox(looping, "Looping");
            ui.checkbox(max_once_per_frame, "Max Once Per Frame");
            ui.horizontal(|ui| {
                ui.small("Initial Start Delay:");
                ui.add(
                    egui::DragValue::new(initial_start_delay)
                        .speed(0.05)
                        .range(0.0..=3600.0)
                        .suffix(" s"),
                );
            });
            ui.horizontal(|ui| {
                ui.small("Delay Variance (±):");
                ui.add(
                    egui::DragValue::new(initial_start_delay_variance)
                        .speed(0.05)
                        .range(0.0..=600.0)
                        .suffix(" s"),
                );
            });
        }
        BlueprintNodeKind::SetTimerByFunctionName {
            function_name,
            time,
            looping,
            max_once_per_frame,
            initial_start_delay,
            initial_start_delay_variance,
        } => {
            let mut fn_choices = pctx.custom_events.clone();
            for f in &pctx.functions {
                if !fn_choices.contains(f) {
                    fn_choices.push(f.clone());
                }
            }
            draw_ue5_picker(
                ui,
                "bp_pk_tmr_fn",
                "Function Name:",
                function_name,
                &fn_choices,
                "Function / Event...",
            );
            ui.horizontal(|ui| {
                ui.small("Time (s):");
                ui.add(
                    egui::DragValue::new(time)
                        .speed(0.05)
                        .range(0.0..=3600.0)
                        .suffix(" s"),
                );
            });
            ui.checkbox(looping, "Looping");
            ui.checkbox(max_once_per_frame, "Max Once Per Frame");
            ui.horizontal(|ui| {
                ui.small("Initial Start Delay:");
                ui.add(
                    egui::DragValue::new(initial_start_delay)
                        .speed(0.05)
                        .range(0.0..=3600.0)
                        .suffix(" s"),
                );
            });
            ui.horizontal(|ui| {
                ui.small("Delay Variance (±):");
                ui.add(
                    egui::DragValue::new(initial_start_delay_variance)
                        .speed(0.05)
                        .range(0.0..=600.0)
                        .suffix(" s"),
                );
            });
        }
        BlueprintNodeKind::ClearTimer { event_name }
        | BlueprintNodeKind::PauseTimerByHandle { event_name }
        | BlueprintNodeKind::UnPauseTimerByHandle { event_name }
        | BlueprintNodeKind::IsTimerActiveByHandle { event_name }
        | BlueprintNodeKind::IsTimerPausedByHandle { event_name }
        | BlueprintNodeKind::TimerExistsByHandle { event_name }
        | BlueprintNodeKind::GetTimerElapsedTimeByHandle { event_name }
        | BlueprintNodeKind::GetTimerRemainingTimeByHandle { event_name } => {
            draw_ue5_picker(
                ui,
                "bp_pk_ctmr_ev",
                "Timer Handle / Event:",
                event_name,
                &pctx.custom_events,
                "Handle o CustomEvent...",
            );
        }
        BlueprintNodeKind::InvalidateTimerHandle => {
            ui.small("Invalida il Timer Handle passato in ingresso.");
        }
        BlueprintNodeKind::EventEnhancedInput { action_name } => {
            draw_ue5_picker(
                ui,
                "bp_pk_ei_ev",
                "Input Action:",
                action_name,
                &pctx.input_actions,
                "IA_Move...",
            );
        }
        BlueprintNodeKind::AddMappingContext {
            context_name,
            priority,
        } => {
            draw_ue5_picker(
                ui,
                "bp_pk_ei_add_imc",
                "Mapping Context:",
                context_name,
                &pctx.input_contexts,
                "IMC_BaseGameplay...",
            );
            ui.horizontal(|ui| {
                ui.small("Priority:");
                ui.add(egui::DragValue::new(priority).speed(1).range(-1000..=1000));
            });
        }
        BlueprintNodeKind::RemoveMappingContext { context_name }
        | BlueprintNodeKind::HasMappingContext { context_name } => {
            draw_ue5_picker(
                ui,
                "bp_pk_ei_imc",
                "Mapping Context:",
                context_name,
                &pctx.input_contexts,
                "IMC_BaseGameplay...",
            );
        }
        BlueprintNodeKind::ClearAllMappingContexts => {
            ui.small("Rimuove tutti gli InputMappingContext attivi.");
        }
        BlueprintNodeKind::GetInputActionValue { action_name } => {
            draw_ue5_picker(
                ui,
                "bp_pk_ei_get",
                "Input Action:",
                action_name,
                &pctx.input_actions,
                "IA_Move...",
            );
        }
        BlueprintNodeKind::RebindInputAction {
            context_name,
            action_name,
            mapping_index,
            new_key,
        } => {
            draw_ue5_picker(
                ui,
                "bp_pk_ei_rb_imc",
                "Context:",
                context_name,
                &pctx.input_contexts,
                "IMC_BaseGameplay...",
            );
            draw_ue5_picker(
                ui,
                "bp_pk_ei_rb_ia",
                "Action:",
                action_name,
                &pctx.input_actions,
                "IA_Jump...",
            );
            ui.horizontal(|ui| {
                ui.small("Mapping Index:");
                ui.add(egui::DragValue::new(mapping_index).speed(1).range(0..=16));
            });
            let key_choices: Vec<String> =
                engine_core::enhanced_input::InputKey::common_key_names()
                    .iter()
                    .map(|s| s.to_string())
                    .collect();
            draw_ue5_picker(
                ui,
                "bp_pk_ei_rb_key",
                "New Key:",
                new_key,
                &key_choices,
                "KeyG...",
            );
        }
        BlueprintNodeKind::InjectInputForAction { action_name, value } => {
            draw_ue5_picker(
                ui,
                "bp_pk_ei_inj",
                "Input Action:",
                action_name,
                &pctx.input_actions,
                "IA_Move...",
            );
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(&mut value[0]).speed(0.05).prefix("X:"));
                ui.add(egui::DragValue::new(&mut value[1]).speed(0.05).prefix("Y:"));
                ui.add(egui::DragValue::new(&mut value[2]).speed(0.05).prefix("Z:"));
            });
        }
        BlueprintNodeKind::SetInputSensitivity {
            action_name,
            sensitivity,
        } => {
            draw_ue5_picker(
                ui,
                "bp_pk_ei_sens",
                "Input Action:",
                action_name,
                &pctx.input_actions,
                "IA_Look...",
            );
            ui.add(egui::Slider::new(sensitivity, 0.05..=5.0).text("Sensitivity"));
        }
        BlueprintNodeKind::SetInputDeadzone {
            action_name,
            deadzone,
        } => {
            draw_ue5_picker(
                ui,
                "bp_pk_ei_dz",
                "Input Action:",
                action_name,
                &pctx.input_actions,
                "IA_Move...",
            );
            ui.add(egui::Slider::new(deadzone, 0.0..=0.85).text("DeadZone"));
        }
        BlueprintNodeKind::ResetInputRebindings => {
            ui.small("Ripristina tutte le rimappature tasti/sensibilità/deadzone ai default.");
        }
        BlueprintNodeKind::GetActiveMappingContexts => {
            ui.small("Restituisce la lista dei Mapping Context attivi con priorità.");
        }
        BlueprintNodeKind::RandomBoolWithWeight { weight } => {
            ui.add(egui::Slider::new(weight, 0.0..=1.0).text("Weight (Prob.)"));
        }
        BlueprintNodeKind::NearlyEqualFloat { tolerance } => {
            ui.horizontal(|ui| {
                ui.small("Error Tolerance:");
                ui.add(
                    egui::DragValue::new(tolerance)
                        .speed(0.0001)
                        .range(0.0..=10.0),
                );
            });
        }
        BlueprintNodeKind::InRangeFloat {
            min,
            max,
            inclusive,
        } => {
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(min).speed(0.1).prefix("Min:"));
                ui.add(egui::DragValue::new(max).speed(0.1).prefix("Max:"));
            });
            ui.checkbox(inclusive, "Inclusive (<= / >=)");
        }
        BlueprintNodeKind::ClampInt { min, max } => {
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(min).speed(1).prefix("Min:"));
                ui.add(egui::DragValue::new(max).speed(1).prefix("Max:"));
            });
        }
        BlueprintNodeKind::GetTargetProperty {
            target_name,
            property_name,
            ..
        } => {
            draw_ue5_picker(
                ui,
                "bp_pk_prop_tgt",
                "Target Component / Actor:",
                target_name,
                &pctx.actors,
                "Target...",
            );
            ui.horizontal(|ui| {
                ui.small("Property:");
                ui.text_edit_singleline(property_name);
            });
        }
        BlueprintNodeKind::SetTargetProperty {
            target_name,
            property_name,
            value_type,
            default_value,
        } => {
            draw_ue5_picker(
                ui,
                "bp_pk_sprop_tgt",
                "Target Component / Actor:",
                target_name,
                &pctx.actors,
                "Target...",
            );
            ui.horizontal(|ui| {
                ui.small("Property:");
                ui.text_edit_singleline(property_name);
            });
            ui.separator();
            let prop_l = property_name.to_lowercase();
            if prop_l.contains("color") || prop_l.contains("tint") || prop_l.contains("emissive") {
                let mut rgb = default_value
                    .as_array()
                    .map(|a| {
                        [
                            a.first().and_then(|v| v.as_f64()).unwrap_or(1.0) as f32,
                            a.get(1).and_then(|v| v.as_f64()).unwrap_or(0.85) as f32,
                            a.get(2).and_then(|v| v.as_f64()).unwrap_or(0.55) as f32,
                        ]
                    })
                    .unwrap_or([1.0, 0.85, 0.55]);
                ui.horizontal(|ui| {
                    ui.strong("🎨 Colore:");
                    if ui.color_edit_button_rgb(&mut rgb).changed() {
                        *default_value = serde_json::json!([rgb[0], rgb[1], rgb[2]]);
                    }
                });
                ui.horizontal(|ui| {
                    let mut ch = false;
                    ch |= ui
                        .add(
                            egui::DragValue::new(&mut rgb[0])
                                .speed(0.01)
                                .range(0.0..=1.0)
                                .prefix("R:"),
                        )
                        .changed();
                    ch |= ui
                        .add(
                            egui::DragValue::new(&mut rgb[1])
                                .speed(0.01)
                                .range(0.0..=1.0)
                                .prefix("G:"),
                        )
                        .changed();
                    ch |= ui
                        .add(
                            egui::DragValue::new(&mut rgb[2])
                                .speed(0.01)
                                .range(0.0..=1.0)
                                .prefix("B:"),
                        )
                        .changed();
                    if ch {
                        *default_value = serde_json::json!([rgb[0], rgb[1], rgb[2]]);
                    }
                });
            } else {
                match *value_type {
                    PinType::Bool => {
                        let mut b = default_value.as_bool().unwrap_or(true);
                        if ui.checkbox(&mut b, "New Value").changed() {
                            *default_value = serde_json::json!(b);
                        }
                    }
                    PinType::Float | PinType::Int => {
                        let mut f = default_value.as_f64().unwrap_or(1.0) as f32;
                        ui.horizontal(|ui| {
                            ui.small("New Value:");
                            if ui.add(egui::DragValue::new(&mut f).speed(0.1)).changed() {
                                *default_value = serde_json::json!(f);
                            }
                        });
                    }
                    PinType::Vec3 | PinType::Rotator => {
                        let mut v = default_value
                            .as_array()
                            .map(|a| {
                                [
                                    a.first().and_then(|x| x.as_f64()).unwrap_or(0.0) as f32,
                                    a.get(1).and_then(|x| x.as_f64()).unwrap_or(0.0) as f32,
                                    a.get(2).and_then(|x| x.as_f64()).unwrap_or(0.0) as f32,
                                ]
                            })
                            .unwrap_or([0.0; 3]);
                        ui.horizontal(|ui| {
                            let mut ch = false;
                            ch |= ui
                                .add(egui::DragValue::new(&mut v[0]).speed(0.1).prefix("X:"))
                                .changed();
                            ch |= ui
                                .add(egui::DragValue::new(&mut v[1]).speed(0.1).prefix("Y:"))
                                .changed();
                            ch |= ui
                                .add(egui::DragValue::new(&mut v[2]).speed(0.1).prefix("Z:"))
                                .changed();
                            if ch {
                                *default_value = serde_json::json!([v[0], v[1], v[2]]);
                            }
                        });
                    }
                    PinType::String => {
                        let mut s = default_value.as_str().unwrap_or("").to_string();
                        ui.horizontal(|ui| {
                            ui.small("New Value:");
                            if ui.text_edit_singleline(&mut s).changed() {
                                *default_value = serde_json::json!(s);
                            }
                        });
                    }
                    _ => {}
                }
            }
        }
        BlueprintNodeKind::SetVfxColor { instance_tag, rgba } => {
            ui.horizontal(|ui| {
                ui.small("VFX Tag:");
                ui.text_edit_singleline(instance_tag);
            });
            ui.horizontal(|ui| {
                ui.strong("🎨 Colore VFX:");
                let mut rgb = [rgba[0], rgba[1], rgba[2]];
                if ui.color_edit_button_rgb(&mut rgb).changed() {
                    rgba[0] = rgb[0];
                    rgba[1] = rgb[1];
                    rgba[2] = rgb[2];
                }
                ui.add(
                    egui::DragValue::new(&mut rgba[3])
                        .speed(0.01)
                        .range(0.0..=1.0)
                        .prefix("A:"),
                );
            });
        }
        BlueprintNodeKind::CallDispatcher { dispatcher_name } => {
            draw_ue5_picker(
                ui,
                "bp_pk_call_disp",
                "Event Dispatcher:",
                dispatcher_name,
                &pctx.dispatchers,
                "Seleziona Dispatcher...",
            );
        }
        BlueprintNodeKind::BindEventToDispatcher {
            target_blueprint,
            dispatcher_name,
            bound_event,
        }
        | BlueprintNodeKind::UnbindEventFromDispatcher {
            target_blueprint,
            dispatcher_name,
            bound_event,
        } => {
            draw_ue5_picker(
                ui,
                "bp_pk_bind_tgt",
                "Target Blueprint (* = tutti):",
                target_blueprint,
                &pctx.classes,
                "BP_... o *",
            );
            draw_ue5_picker(
                ui,
                "bp_pk_bind_disp",
                "Event Dispatcher:",
                dispatcher_name,
                &pctx.dispatchers,
                "OnEvent...",
            );
            draw_ue5_picker(
                ui,
                "bp_pk_bind_ev",
                "Bound Custom Event:",
                bound_event,
                &pctx.custom_events,
                "OnEvent_Event",
            );
        }
        BlueprintNodeKind::UnbindAllFromDispatcher {
            target_blueprint,
            dispatcher_name,
        } => {
            draw_ue5_picker(
                ui,
                "bp_pk_uball_tgt",
                "Target Blueprint (* = tutti):",
                target_blueprint,
                &pctx.classes,
                "BP_... o *",
            );
            draw_ue5_picker(
                ui,
                "bp_pk_uball_disp",
                "Event Dispatcher:",
                dispatcher_name,
                &pctx.dispatchers,
                "OnEvent...",
            );
        }
        BlueprintNodeKind::EventOnInterfaceMessage {
            interface_name,
            function_name,
        } => {
            draw_ue5_picker(
                ui,
                "bp_pk_bpi_ev",
                "Interface (BPI):",
                interface_name,
                &pctx.interfaces,
                "Seleziona BPI...",
            );
            let mlist = pctx
                .interface_methods
                .get(interface_name)
                .cloned()
                .unwrap_or_default();
            draw_ue5_picker(
                ui,
                "bp_pk_bpi_ev_fn",
                "Interface Function:",
                function_name,
                &mlist,
                "Seleziona funzione BPI...",
            );
        }
        BlueprintNodeKind::SendInterfaceMessage {
            interface_name,
            function_name,
            target_entity,
        } => {
            draw_ue5_picker(
                ui,
                "bp_pk_bpi_sd",
                "Interface (BPI):",
                interface_name,
                &pctx.interfaces,
                "Seleziona BPI...",
            );
            let mlist = pctx
                .interface_methods
                .get(interface_name)
                .cloned()
                .unwrap_or_default();
            draw_ue5_picker(
                ui,
                "bp_pk_bpi_sd_fn",
                "Interface Function:",
                function_name,
                &mlist,
                "Seleziona funzione BPI...",
            );
            draw_ue5_picker(
                ui,
                "bp_pk_bpi_act",
                "Target Actor / BP (* = tutti):",
                target_entity,
                &pctx.actors,
                "Actor, BP o *",
            );
        }
        BlueprintNodeKind::DoesImplementInterface {
            interface_name,
            target_entity,
        } => {
            draw_ue5_picker(
                ui,
                "bp_pk_bpi_chk",
                "Interface (BPI):",
                interface_name,
                &pctx.interfaces,
                "Seleziona BPI...",
            );
            draw_ue5_picker(
                ui,
                "bp_pk_bpi_cact",
                "Target Actor:",
                target_entity,
                &pctx.actors,
                "Seleziona attore...",
            );
        }
        BlueprintNodeKind::CastToClass {
            target_class,
            target_entity,
        } => {
            draw_ue5_picker(
                ui,
                "bp_pk_cast_cls",
                "Target Class:",
                target_class,
                &pctx.classes,
                "Seleziona classe...",
            );
            draw_ue5_picker(
                ui,
                "bp_pk_cast_act",
                "Target Actor:",
                target_entity,
                &pctx.actors,
                "Seleziona attore...",
            );
        }
        BlueprintNodeKind::GameFindNearestActorByTag { tag } => {
            draw_ue5_picker(
                ui,
                "bp_pk_near_tag",
                "Tag / Class Filter:",
                tag,
                &pctx.tags,
                "Seleziona tag...",
            );
        }
        BlueprintNodeKind::GameCheckLineOfSight {
            from_entity,
            to_entity,
            max_dist,
        } => {
            draw_ue5_picker(
                ui,
                "bp_pk_los_from",
                "From Actor:",
                from_entity,
                &pctx.actors,
                "Seleziona attore...",
            );
            draw_ue5_picker(
                ui,
                "bp_pk_los_to",
                "To Actor:",
                to_entity,
                &pctx.actors,
                "Seleziona target...",
            );
            ui.add(
                egui::DragValue::new(max_dist)
                    .speed(0.2)
                    .range(0.5..=200.0)
                    .suffix(" m"),
            );
        }
        BlueprintNodeKind::GameEvaluateDecisionAsset { asset_path } => {
            ui.small("Decision asset (.json or .ron):");
            ui.text_edit_singleline(asset_path);
            ui.small("Condition IDs are read from Blueprint Bool variables.");
        }
        BlueprintNodeKind::GameSmoothDampVec3 { speed } => {
            ui.add(egui::Slider::new(speed, 0.5..=30.0).text("Interp Speed"));
        }
        BlueprintNodeKind::GameCooldownGate { cooldown_s } => {
            ui.add(egui::Slider::new(cooldown_s, 0.05..=30.0).text("Cooldown (s)"));
        }
        BlueprintNodeKind::GameApplyArmorDamage { armor_pct } => {
            ui.add(egui::Slider::new(armor_pct, 0.0..=0.95).text("Armor Mitigation"));
        }
        BlueprintNodeKind::GamePredictInterceptPos { projectile_speed } => {
            ui.add(
                egui::DragValue::new(projectile_speed)
                    .speed(0.5)
                    .range(1.0..=500.0)
                    .suffix(" m/s"),
            );
        }
        BlueprintNodeKind::GameHasGameplayTag { entity_name, tag } => {
            ui.small("Actor:");
            ui.text_edit_singleline(entity_name);
            ui.small("Gameplay Tag:");
            ui.text_edit_singleline(tag);
        }
        _ => {
            ui.small("Drag any pin to empty canvas to add & connect a node. Right-click pin to disconnect.");
        }
    }
}

fn edit_vec3_inline(ui: &mut egui::Ui, label: &str, v: &mut [f32; 3]) {
    ui.small(label);
    ui.horizontal(|ui| {
        ui.add(egui::DragValue::new(&mut v[0]).speed(0.1).prefix("X:"));
        ui.add(egui::DragValue::new(&mut v[1]).speed(0.1).prefix("Y:"));
        ui.add(egui::DragValue::new(&mut v[2]).speed(0.1).prefix("Z:"));
    });
}
