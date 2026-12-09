//! Unreal Engine 5–Style **Input Action (`IA_*`)** & **Input Mapping Context (`IMC_*`)** Asset Editors.
//! Opened as dedicated UE5 Document Tabs when creating or double-clicking `.ia.json` / `.imc.json`
//! assets in the Content Browser.

use crate::theme;
use egui::{Color32, RichText, Rounding, Stroke};
use engine_core::enhanced_input::{
    ComboStep, DeadZoneType, InputKey, InputModifier, InputTrigger, InputValueType, SwizzleOrder,
};
use engine_core::EngineContext;
use std::path::Path;

fn save_json_asset<T: serde::Serialize>(content_dir: &Path, subfolder: &str, filename: &str, val: &T) -> bool {
    let dir = content_dir.join(subfolder);
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join(filename);
    if let Ok(txt) = serde_json::to_string_pretty(val) {
        std::fs::write(path, txt).is_ok()
    } else {
        false
    }
}

fn find_existing_asset_file(content_dir: &Path, filename: &str) -> Option<std::path::PathBuf> {
    let mut stack = vec![content_dir.to_path_buf()];
    while let Some(dir) = stack.pop() {
        if let Ok(rd) = std::fs::read_dir(&dir) {
            for ent in rd.flatten() {
                let p = ent.path();
                if p.is_dir() {
                    stack.push(p);
                } else if p.file_name().and_then(|s| s.to_str()) == Some(filename) {
                    return Some(p);
                }
            }
        }
    }
    None
}

fn draw_modifiers_list(ui: &mut egui::Ui, id_salt: &str, modifiers: &mut Vec<InputModifier>) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("Modifiers").strong().color(Color32::from_rgb(168, 206, 248)));
        ui.menu_button(RichText::new("+ Add Modifier").color(Color32::WHITE).small(), |ui| {
            if ui.button("Dead Zone (Axial / Radial)").clicked() {
                modifiers.push(InputModifier::DeadZone {
                    lower_threshold: 0.2,
                    upper_threshold: 1.0,
                    kind: DeadZoneType::Radial,
                });
                ui.close_menu();
            }
            if ui.button("Negate (Invert X / Y / Z)").clicked() {
                modifiers.push(InputModifier::Negate { x: true, y: true, z: true });
                ui.close_menu();
            }
            if ui.button("Swizzle Input Axis Values (YXZ)").clicked() {
                modifiers.push(InputModifier::SwizzleAxis { order: SwizzleOrder::YXZ });
                ui.close_menu();
            }
            if ui.button("Scalar (Scale Factor)").clicked() {
                modifiers.push(InputModifier::Scalar { scale: [1.0, 1.0, 1.0] });
                ui.close_menu();
            }
            if ui.button("Response Curve (Exponent)").clicked() {
                modifiers.push(InputModifier::ResponseCurve { exponent: 2.0 });
                ui.close_menu();
            }
            if ui.button("FOV Scaling").clicked() {
                modifiers.push(InputModifier::FovScaling { fov_scale: 1.0 });
                ui.close_menu();
            }
            if ui.button("To World Space (Camera Yaw)").clicked() {
                modifiers.push(InputModifier::ToWorldSpace);
                ui.close_menu();
            }
        });
    });

    if modifiers.is_empty() {
        ui.small(RichText::new("  (Nessun Modifier)").color(Color32::from_gray(120)));
        return;
    }

    let mut remove_idx: Option<usize> = None;
    for (idx, m) in modifiers.iter_mut().enumerate() {
        egui::Frame::none()
            .fill(Color32::from_rgb(24, 28, 36))
            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(48, 56, 70)))
            .rounding(Rounding::same(4.0))
            .inner_margin(egui::Margin::symmetric(8.0, 4.0))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    match m {
                        InputModifier::DeadZone { lower_threshold, upper_threshold, kind } => {
                            ui.strong("DeadZone");
                            egui::ComboBox::from_id_salt((id_salt, "dz", idx))
                                .width(78.0)
                                .selected_text(format!("{:?}", kind))
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(kind, DeadZoneType::Radial, "Radial");
                                    ui.selectable_value(kind, DeadZoneType::Axial, "Axial");
                                });
                            ui.add(egui::DragValue::new(lower_threshold).speed(0.01).range(0.0..=0.95).prefix("Low:"));
                            ui.add(egui::DragValue::new(upper_threshold).speed(0.01).range(0.05..=1.0).prefix("High:"));
                        }
                        InputModifier::Negate { x, y, z } => {
                            ui.strong("Negate");
                            ui.checkbox(x, "X");
                            ui.checkbox(y, "Y");
                            ui.checkbox(z, "Z");
                        }
                        InputModifier::SwizzleAxis { order } => {
                            ui.strong("SwizzleAxis");
                            egui::ComboBox::from_id_salt((id_salt, "swz", idx))
                                .width(72.0)
                                .selected_text(format!("{:?}", order))
                                .show_ui(ui, |ui| {
                                    for o in [SwizzleOrder::YXZ, SwizzleOrder::ZXY, SwizzleOrder::ZYX, SwizzleOrder::XZY, SwizzleOrder::YZX] {
                                        ui.selectable_value(order, o, format!("{:?}", o));
                                    }
                                });
                        }
                        InputModifier::Scalar { scale } => {
                            ui.strong("Scalar");
                            ui.add(egui::DragValue::new(&mut scale[0]).speed(0.05).prefix("X:"));
                            ui.add(egui::DragValue::new(&mut scale[1]).speed(0.05).prefix("Y:"));
                            ui.add(egui::DragValue::new(&mut scale[2]).speed(0.05).prefix("Z:"));
                        }
                        InputModifier::ResponseCurve { exponent } => {
                            ui.strong("ResponseCurve");
                            ui.add(egui::DragValue::new(exponent).speed(0.05).range(0.1..=8.0).prefix("Exp:"));
                        }
                        InputModifier::FovScaling { fov_scale } => {
                            ui.strong("FOV Scaling");
                            ui.add(egui::DragValue::new(fov_scale).speed(0.05).range(0.05..=4.0).prefix("Scale:"));
                        }
                        InputModifier::ToWorldSpace => {
                            ui.strong("ToWorldSpace (Camera Yaw)");
                        }
                        InputModifier::Custom { name } => {
                            ui.strong("Custom:");
                            ui.text_edit_singleline(name);
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("✕").clicked() {
                            remove_idx = Some(idx);
                        }
                    });
                });
            });
    }
    if let Some(i) = remove_idx {
        modifiers.remove(i);
    }
}

fn draw_triggers_list(
    ui: &mut egui::Ui,
    id_salt: &str,
    triggers: &mut Vec<InputTrigger>,
    all_actions: &[String],
) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("Triggers").strong().color(Color32::from_rgb(246, 178, 92)));
        ui.menu_button(RichText::new("+ Add Trigger").color(Color32::WHITE).small(), |ui| {
            if ui.button("Down").clicked() {
                triggers.push(InputTrigger::Down { actuation_threshold: 0.5 });
                ui.close_menu();
            }
            if ui.button("Pressed").clicked() {
                triggers.push(InputTrigger::Pressed { actuation_threshold: 0.5 });
                ui.close_menu();
            }
            if ui.button("Released").clicked() {
                triggers.push(InputTrigger::Released { actuation_threshold: 0.5 });
                ui.close_menu();
            }
            if ui.button("Hold").clicked() {
                triggers.push(InputTrigger::Hold {
                    hold_time_threshold: 0.5,
                    is_one_shot: false,
                    actuation_threshold: 0.5,
                });
                ui.close_menu();
            }
            if ui.button("Hold And Release").clicked() {
                triggers.push(InputTrigger::HoldAndRelease {
                    hold_time_threshold: 0.5,
                    actuation_threshold: 0.5,
                });
                ui.close_menu();
            }
            if ui.button("Tap").clicked() {
                triggers.push(InputTrigger::Tap {
                    tap_release_time_threshold: 0.2,
                    actuation_threshold: 0.5,
                });
                ui.close_menu();
            }
            if ui.button("Pulse").clicked() {
                triggers.push(InputTrigger::Pulse {
                    interval: 0.25,
                    trigger_limit: 0,
                    trigger_on_start: true,
                    actuation_threshold: 0.5,
                });
                ui.close_menu();
            }
            if ui.button("Chorded Action").clicked() {
                let first = all_actions.first().cloned().unwrap_or_else(|| "IA_Sprint".into());
                triggers.push(InputTrigger::ChordAction { chord_action: first });
                ui.close_menu();
            }
            if ui.button("Combo").clicked() {
                let a0 = all_actions.first().cloned().unwrap_or_else(|| "IA_Jump".into());
                let a1 = all_actions.get(1).cloned().unwrap_or_else(|| "IA_Fire".into());
                triggers.push(InputTrigger::Combo {
                    steps: vec![
                        ComboStep { action_name: a0, time_to_press_next_key: 0.5 },
                        ComboStep { action_name: a1, time_to_press_next_key: 0.5 },
                    ],
                });
                ui.close_menu();
            }
        });
    });

    if triggers.is_empty() {
        ui.small(RichText::new("  (Default: Down 0.5)").color(Color32::from_gray(120)));
        return;
    }

    let mut remove_idx: Option<usize> = None;
    for (idx, tr) in triggers.iter_mut().enumerate() {
        egui::Frame::none()
            .fill(Color32::from_rgb(28, 25, 22))
            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(68, 56, 44)))
            .rounding(Rounding::same(4.0))
            .inner_margin(egui::Margin::symmetric(8.0, 4.0))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    match tr {
                        InputTrigger::Down { actuation_threshold } => {
                            ui.strong("Down");
                            ui.add(egui::DragValue::new(actuation_threshold).speed(0.02).range(0.01..=1.0).prefix("Thresh:"));
                        }
                        InputTrigger::Pressed { actuation_threshold } => {
                            ui.strong("Pressed");
                            ui.add(egui::DragValue::new(actuation_threshold).speed(0.02).range(0.01..=1.0).prefix("Thresh:"));
                        }
                        InputTrigger::Released { actuation_threshold } => {
                            ui.strong("Released");
                            ui.add(egui::DragValue::new(actuation_threshold).speed(0.02).range(0.01..=1.0).prefix("Thresh:"));
                        }
                        InputTrigger::Hold { hold_time_threshold, is_one_shot, actuation_threshold } => {
                            ui.strong("Hold");
                            ui.add(egui::DragValue::new(hold_time_threshold).speed(0.02).range(0.05..=10.0).prefix("Time:").suffix("s"));
                            ui.checkbox(is_one_shot, "OneShot");
                            ui.add(egui::DragValue::new(actuation_threshold).speed(0.02).range(0.01..=1.0).prefix("Thresh:"));
                        }
                        InputTrigger::HoldAndRelease { hold_time_threshold, actuation_threshold } => {
                            ui.strong("HoldAndRelease");
                            ui.add(egui::DragValue::new(hold_time_threshold).speed(0.02).range(0.05..=10.0).prefix("Time:").suffix("s"));
                            ui.add(egui::DragValue::new(actuation_threshold).speed(0.02).range(0.01..=1.0).prefix("Thresh:"));
                        }
                        InputTrigger::Tap { tap_release_time_threshold, actuation_threshold } => {
                            ui.strong("Tap");
                            ui.add(egui::DragValue::new(tap_release_time_threshold).speed(0.02).range(0.05..=2.0).prefix("Max:").suffix("s"));
                            ui.add(egui::DragValue::new(actuation_threshold).speed(0.02).range(0.01..=1.0).prefix("Thresh:"));
                        }
                        InputTrigger::Pulse { interval, trigger_limit, trigger_on_start, actuation_threshold } => {
                            ui.strong("Pulse");
                            ui.add(egui::DragValue::new(interval).speed(0.02).range(0.02..=10.0).prefix("Int:").suffix("s"));
                            ui.add(egui::DragValue::new(trigger_limit).speed(1).range(0..=99).prefix("Lim:"));
                            ui.checkbox(trigger_on_start, "OnStart");
                            ui.add(egui::DragValue::new(actuation_threshold).speed(0.02).range(0.01..=1.0).prefix("Thresh:"));
                        }
                        InputTrigger::ChordAction { chord_action } => {
                            ui.strong("ChordAction");
                            egui::ComboBox::from_id_salt((id_salt, "chord", idx))
                                .width(140.0)
                                .selected_text(chord_action.as_str())
                                .show_ui(ui, |ui| {
                                    for a in all_actions {
                                        ui.selectable_value(chord_action, a.clone(), a);
                                    }
                                });
                        }
                        InputTrigger::Combo { steps } => {
                            ui.strong(format!("Combo ({} step)", steps.len()));
                            for (si, st) in steps.iter_mut().enumerate() {
                                egui::ComboBox::from_id_salt((id_salt, "cmb", idx, si))
                                    .width(110.0)
                                    .selected_text(st.action_name.as_str())
                                    .show_ui(ui, |ui| {
                                        for a in all_actions {
                                            ui.selectable_value(&mut st.action_name, a.clone(), a);
                                        }
                                    });
                                ui.add(egui::DragValue::new(&mut st.time_to_press_next_key).speed(0.05).range(0.05..=5.0).suffix("s"));
                            }
                            if ui.small_button("+ Step").clicked() {
                                let a = all_actions.first().cloned().unwrap_or_else(|| "IA_Fire".into());
                                steps.push(ComboStep { action_name: a, time_to_press_next_key: 0.5 });
                            }
                        }
                        InputTrigger::Custom { name } => {
                            ui.strong("Custom:");
                            ui.text_edit_singleline(name);
                        }
                    }
                    if ui.small_button("✕").clicked() {
                        remove_idx = Some(idx);
                    }
                });
            });
    }
    if let Some(i) = remove_idx {
        triggers.remove(i);
    }
}

/// Renders the UE5 **Input Action (`IA_*`)** Asset Editor inside a docked Document Tab.
pub fn draw_input_action_editor(
    ui: &mut egui::Ui,
    action_name: &str,
    ctx: &EngineContext,
    content_dir: &Path,
) -> Option<String> {
    let mut toast: Option<String> = None;
    let all_actions = ctx.enhanced_input.read().action_names();
    let mut ei = ctx.enhanced_input.write();
    let Some(action) = ei.actions.get_mut(action_name) else {
        ui.centered_and_justified(|ui| {
            ui.label(format!("Input Action '{}' non trovata nel registro.", action_name));
        });
        return None;
    };

    // UE5 Top Toolbar
    egui::Frame::none()
        .fill(Color32::from_rgb(24, 26, 31))
        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(42, 46, 54)))
        .inner_margin(egui::Margin::symmetric(10.0, 6.0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                if ui
                    .add(egui::Button::new(RichText::new("💾 Save").color(Color32::WHITE).strong()).fill(theme::UE5_ACCENT))
                    .clicked()
                {
                    let fname = format!("{}.ia.json", action.name);
                    let ok = if let Some(existing) = find_existing_asset_file(content_dir, &fname) {
                        serde_json::to_string_pretty(&*action)
                            .ok()
                            .and_then(|t| std::fs::write(existing, t).ok())
                            .is_some()
                    } else {
                        save_json_asset(content_dir, "Input", &fname, &*action)
                    };
                    if ok {
                        toast = Some(format!("💾 Salvata Input Action '{}' (.ia.json)", action.name));
                    }
                }
                ui.separator();
                ui.label(
                    RichText::new(format!("🎮 Input Action: {}", action.name))
                        .strong()
                        .size(14.0)
                        .color(Color32::from_rgb(92, 186, 255)),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(action.value_type.display_name())
                            .color(Color32::from_rgb(165, 198, 232))
                            .small(),
                    );
                });
            });
        });

    ui.add_space(8.0);
    egui::ScrollArea::vertical().show(ui, |ui| {
        egui::Frame::none()
            .fill(Color32::from_rgb(20, 22, 27))
            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(44, 48, 58)))
            .rounding(Rounding::same(6.0))
            .inner_margin(egui::Margin::same(14.0))
            .show(ui, |ui| {
                ui.label(RichText::new("ACTION").strong().size(11.0).color(Color32::from_rgb(140, 150, 168)));
                ui.separator();
                egui::Grid::new("ia_details_grid").num_columns(2).spacing([18.0, 8.0]).show(ui, |ui| {
                    ui.label("Description:");
                    ui.add_sized([340.0, 22.0], egui::TextEdit::singleline(&mut action.description).hint_text("Descrizione azione..."));
                    ui.end_row();

                    ui.label("Value Type:");
                    egui::ComboBox::from_id_salt(("ia_vtype", &action.name))
                        .width(200.0)
                        .selected_text(action.value_type.display_name())
                        .show_ui(ui, |ui| {
                            for vt in [
                                InputValueType::Bool,
                                InputValueType::Axis1D,
                                InputValueType::Axis2D,
                                InputValueType::Axis3D,
                            ] {
                                ui.selectable_value(&mut action.value_type, vt, vt.display_name());
                            }
                        });
                    ui.end_row();

                    ui.label("Consume Input:");
                    ui.checkbox(&mut action.consume_input, "Consuma il tasto sui contesti a priorità inferiore");
                    ui.end_row();

                    ui.label("Trigger When Paused:");
                    ui.checkbox(&mut action.trigger_when_paused, "Attiva anche mentre il gioco è in pausa");
                    ui.end_row();
                });

                ui.add_space(12.0);
                ui.separator();
                draw_triggers_list(ui, "ia_trig", &mut action.triggers, &all_actions);
                ui.add_space(10.0);
                ui.separator();
                draw_modifiers_list(ui, "ia_mod", &mut action.modifiers);
            });
    });

    toast
}

/// Renders the UE5 **Input Mapping Context (`IMC_*`)** Asset Editor inside a docked Document Tab.
pub fn draw_input_mapping_context_editor(
    ui: &mut egui::Ui,
    context_name: &str,
    ctx: &EngineContext,
    content_dir: &Path,
) -> Option<String> {
    let mut toast: Option<String> = None;
    let (all_actions, is_active_now, cur_prio) = {
        let ei = ctx.enhanced_input.read();
        let active_prio = ei
            .active_contexts
            .iter()
            .find(|(n, _)| n == context_name)
            .map(|(_, p)| *p);
        (ei.action_names(), active_prio.is_some(), active_prio.unwrap_or(0))
    };

    let mut toggle_active: Option<(bool, i32)> = None;
    let mut prio_edit = cur_prio;

    let mut ei = ctx.enhanced_input.write();
    let Some(imc) = ei.contexts.get_mut(context_name) else {
        ui.centered_and_justified(|ui| {
            ui.label(format!("Input Mapping Context '{}' non trovato nel registro.", context_name));
        });
        return None;
    };

    // UE5 Top Toolbar
    egui::Frame::none()
        .fill(Color32::from_rgb(24, 26, 31))
        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(42, 46, 54)))
        .inner_margin(egui::Margin::symmetric(10.0, 6.0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                if ui
                    .add(egui::Button::new(RichText::new("💾 Save").color(Color32::WHITE).strong()).fill(theme::UE5_ACCENT))
                    .clicked()
                {
                    let fname = format!("{}.imc.json", imc.name);
                    let ok = if let Some(existing) = find_existing_asset_file(content_dir, &fname) {
                        serde_json::to_string_pretty(&*imc)
                            .ok()
                            .and_then(|t| std::fs::write(existing, t).ok())
                            .is_some()
                    } else {
                        save_json_asset(content_dir, "Input", &fname, &*imc)
                    };
                    if ok {
                        toast = Some(format!("💾 Salvato Input Mapping Context '{}' (.imc.json)", imc.name));
                    }
                }
                if ui
                    .add(
                        egui::Button::new(RichText::new("+ Add Mapping").color(Color32::WHITE).strong())
                            .fill(theme::UE5_ADD_GREEN),
                    )
                    .clicked()
                {
                    let default_act = all_actions.first().cloned().unwrap_or_else(|| "IA_Interact".into());
                    imc.map(default_act, InputKey::KeyE);
                }
                ui.separator();
                ui.label(
                    RichText::new(format!("🗺 Input Mapping Context: {}", imc.name))
                        .strong()
                        .size(14.0)
                        .color(Color32::from_rgb(76, 212, 198)),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let mut active_chk = is_active_now;
                    if ui.checkbox(&mut active_chk, "Active in Runtime").changed() {
                        toggle_active = Some((active_chk, prio_edit));
                    }
                    if ui
                        .add(egui::DragValue::new(&mut prio_edit).speed(1).range(-1000..=1000).prefix("Priority:"))
                        .changed()
                        && is_active_now
                    {
                        toggle_active = Some((true, prio_edit));
                    }
                });
            });
        });

    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.small("Description:");
        ui.add_sized([420.0, 22.0], egui::TextEdit::singleline(&mut imc.description).hint_text("Descrizione del Mapping Context..."));
        ui.small(format!("({} mappings)", imc.mappings.len()));
    });
    ui.add_space(6.0);

    let key_names = InputKey::common_key_names();
    let mut remove_idx: Option<usize> = None;

    egui::ScrollArea::vertical().show(ui, |ui| {
        if imc.mappings.is_empty() {
            ui.label(RichText::new("Nessuna associazione configurata — clicca '+ Add Mapping' in alto.").color(Color32::from_gray(140)));
        }
        for (idx, mapping) in imc.mappings.iter_mut().enumerate() {
            egui::Frame::none()
                .fill(Color32::from_rgb(20, 23, 29))
                .stroke(Stroke::new(1.0_f32, Color32::from_rgb(46, 54, 68)))
                .rounding(Rounding::same(6.0))
                .inner_margin(egui::Margin::same(10.0))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("#{}", idx + 1)).strong().color(Color32::from_rgb(112, 168, 224)));
                        ui.small("Action:");
                        egui::ComboBox::from_id_salt(("imc_act", context_name, idx))
                            .width(170.0)
                            .selected_text(mapping.action_name.as_str())
                            .show_ui(ui, |ui| {
                                for a in &all_actions {
                                    ui.selectable_value(&mut mapping.action_name, a.clone(), a);
                                }
                            });

                        ui.small("Key / Axis:");
                        let cur_key_str = mapping.key.display_name();
                        egui::ComboBox::from_id_salt(("imc_key", context_name, idx))
                            .width(165.0)
                            .selected_text(&cur_key_str)
                            .show_ui(ui, |ui| {
                                for &kn in key_names {
                                    let parsed = InputKey::parse(kn);
                                    ui.selectable_value(&mut mapping.key, parsed, kn);
                                }
                            });

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .button(RichText::new("🗑").color(Color32::from_rgb(235, 96, 96)))
                                .on_hover_text("Rimuovi questo mapping")
                                .clicked()
                            {
                                remove_idx = Some(idx);
                            }
                        });
                    });

                    ui.add_space(4.0);
                    egui::CollapsingHeader::new(format!(
                        "Triggers ({}) & Modifiers ({})",
                        mapping.triggers.len(),
                        mapping.modifiers.len()
                    ))
                    .id_salt(("imc_tm", context_name, idx))
                    .default_open(!mapping.modifiers.is_empty() || !mapping.triggers.is_empty())
                    .show(ui, |ui| {
                        draw_triggers_list(ui, &format!("imc_t_{}", idx), &mut mapping.triggers, &all_actions);
                        ui.add_space(4.0);
                        draw_modifiers_list(ui, &format!("imc_m_{}", idx), &mut mapping.modifiers);
                    });
                });
            ui.add_space(4.0);
        }
    });

    if let Some(i) = remove_idx {
        imc.mappings.remove(i);
    }

    drop(ei);
    if let Some((active, prio)) = toggle_active {
        let mut ei2 = ctx.enhanced_input.write();
        if active {
            ei2.add_mapping_context(context_name, prio);
        } else {
            ei2.remove_mapping_context(context_name);
        }
    }

    toast
}
