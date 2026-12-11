//! Unreal Engine 5–Style **Input Action (`IA_*`)**, **Input Mapping Context (`IMC_*`)** Asset Editors
//! & **Live Enhanced Input Debugger / Rebinding Studio** (`enhanced_input_editor.rs`).
//!
//! Features:
//! - 1-click Live Key Capture (`🎹`) on every mapping row (press any keyboard key or mouse button to bind!).
//! - 1-click UE5 Preset Generators (`+ WASD 2D`, `+ Mouse 2D`, `+ Gamepad Stick`).
//! - Modifier pipeline reordering (`↑` / `↓`) for exact UE5 evaluation order (`Swizzle` -> `Negate` -> `Scalar`).
//! - Full support for all Modifiers (`DeadZone`, `Negate`, `SwizzleAxis`, `Scalar`, `ResponseCurve`, `FOV Scaling`, `ToWorldSpace`, `Clamp`, `Smooth`, `Custom`).
//! - Full support for all Triggers (`Down`, `Pressed`, `Released`, `Hold`, `HoldAndRelease`, `Tap`, `DoubleTap`, `Pulse`, `ChordAction`, `ChordBlocker`, `Combo`, `Custom`).
//! - Live Real-Time Visualizers (2D Stick/DeadZone Radar, 1D Axis Bar, Digital LED, Event Badges, Runtime Rebinding & JSON Save/Load).

use crate::theme;
use egui::{Color32, Pos2, RichText, Rounding, Stroke, Vec2};
use engine_core::enhanced_input::{
    ComboStep, DeadZoneType, InputActionValue, InputKey, InputModifier, InputTrigger,
    InputValueType, SwizzleOrder, TriggerEvent,
};
use engine_core::EngineContext;
use std::path::Path;

fn save_json_asset<T: serde::Serialize>(
    content_dir: &Path,
    subfolder: &str,
    filename: &str,
    val: &T,
) -> bool {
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

fn trigger_event_badge(ev: TriggerEvent) -> (&'static str, Color32) {
    match ev {
        TriggerEvent::None => ("Idle", Color32::from_gray(110)),
        TriggerEvent::Started => ("STARTED", Color32::from_rgb(76, 188, 255)),
        TriggerEvent::Ongoing => ("ONGOING", Color32::from_rgb(244, 184, 62)),
        TriggerEvent::Triggered => ("TRIGGERED", Color32::from_rgb(72, 224, 128)),
        TriggerEvent::Completed => ("COMPLETED", Color32::from_rgb(168, 132, 246)),
        TriggerEvent::Canceled => ("CANCELED", Color32::from_rgb(236, 86, 86)),
    }
}

fn draw_modifiers_list(ui: &mut egui::Ui, id_salt: &str, modifiers: &mut Vec<InputModifier>) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("Modifiers (Pipeline Order)")
                .strong()
                .color(Color32::from_rgb(168, 206, 248)),
        );
        ui.menu_button(
            RichText::new("+ Add Modifier")
                .color(Color32::WHITE)
                .small(),
            |ui| {
                if ui.button("Dead Zone (Axial / Radial)").clicked() {
                    modifiers.push(InputModifier::DeadZone {
                        lower_threshold: 0.2,
                        upper_threshold: 1.0,
                        kind: DeadZoneType::Radial,
                    });
                    ui.close_menu();
                }
                if ui.button("Negate (Invert X / Y / Z)").clicked() {
                    modifiers.push(InputModifier::Negate {
                        x: true,
                        y: true,
                        z: true,
                    });
                    ui.close_menu();
                }
                if ui.button("Swizzle Input Axis Values (YXZ)").clicked() {
                    modifiers.push(InputModifier::SwizzleAxis {
                        order: SwizzleOrder::YXZ,
                    });
                    ui.close_menu();
                }
                if ui.button("Scalar (Scale Factor)").clicked() {
                    modifiers.push(InputModifier::Scalar {
                        scale: [1.0, 1.0, 1.0],
                    });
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
                if ui.button("Clamp (Min / Max)").clicked() {
                    modifiers.push(InputModifier::Clamp {
                        min: -1.0,
                        max: 1.0,
                    });
                    ui.close_menu();
                }
                if ui.button("Smooth (Exponential Damp)").clicked() {
                    modifiers.push(InputModifier::Smooth { speed: 12.0 });
                    ui.close_menu();
                }
                if ui.button("Custom Rust Modifier...").clicked() {
                    modifiers.push(InputModifier::Custom {
                        name: "MyCustomModifier".into(),
                    });
                    ui.close_menu();
                }
            },
        );
    });

    if modifiers.is_empty() {
        ui.small(RichText::new("  (Nessun Modifier)").color(Color32::from_gray(120)));
        return;
    }

    let len = modifiers.len();
    let mut remove_idx: Option<usize> = None;
    let mut swap_pair: Option<(usize, usize)> = None;
    for (idx, m) in modifiers.iter_mut().enumerate() {
        egui::Frame::none()
            .fill(Color32::from_rgb(24, 28, 36))
            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(48, 56, 70)))
            .rounding(Rounding::same(4.0))
            .inner_margin(egui::Margin::symmetric(8.0, 4.0))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.small(RichText::new(format!("{}.", idx + 1)).color(Color32::from_gray(125)));
                    match m {
                        InputModifier::DeadZone {
                            lower_threshold,
                            upper_threshold,
                            kind,
                        } => {
                            ui.strong("DeadZone");
                            egui::ComboBox::from_id_salt((id_salt, "dz", idx))
                                .width(78.0)
                                .selected_text(format!("{:?}", kind))
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(kind, DeadZoneType::Radial, "Radial");
                                    ui.selectable_value(kind, DeadZoneType::Axial, "Axial");
                                });
                            ui.add(
                                egui::DragValue::new(lower_threshold)
                                    .speed(0.01)
                                    .range(0.0..=0.95)
                                    .prefix("Low:"),
                            );
                            ui.add(
                                egui::DragValue::new(upper_threshold)
                                    .speed(0.01)
                                    .range(0.05..=1.0)
                                    .prefix("High:"),
                            );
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
                                    for o in [
                                        SwizzleOrder::YXZ,
                                        SwizzleOrder::ZXY,
                                        SwizzleOrder::ZYX,
                                        SwizzleOrder::XZY,
                                        SwizzleOrder::YZX,
                                    ] {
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
                            ui.add(
                                egui::DragValue::new(exponent)
                                    .speed(0.05)
                                    .range(0.1..=8.0)
                                    .prefix("Exp:"),
                            );
                        }
                        InputModifier::FovScaling { fov_scale } => {
                            ui.strong("FOV Scaling");
                            ui.add(
                                egui::DragValue::new(fov_scale)
                                    .speed(0.05)
                                    .range(0.05..=4.0)
                                    .prefix("Scale:"),
                            );
                        }
                        InputModifier::ToWorldSpace => {
                            ui.strong("ToWorldSpace (Camera Yaw)");
                        }
                        InputModifier::Clamp { min, max } => {
                            ui.strong("Clamp");
                            ui.add(egui::DragValue::new(min).speed(0.05).prefix("Min:"));
                            ui.add(egui::DragValue::new(max).speed(0.05).prefix("Max:"));
                        }
                        InputModifier::Smooth { speed } => {
                            ui.strong("Smooth");
                            ui.add(
                                egui::DragValue::new(speed)
                                    .speed(0.2)
                                    .range(0.5..=60.0)
                                    .prefix("Speed:"),
                            );
                        }
                        InputModifier::Custom { name } => {
                            ui.strong("Custom:");
                            ui.add_sized([160.0, 20.0], egui::TextEdit::singleline(name));
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("✕").clicked() {
                            remove_idx = Some(idx);
                        }
                        if idx + 1 < len
                            && ui
                                .small_button("↓")
                                .on_hover_text("Sposta giù nella pipeline")
                                .clicked()
                        {
                            swap_pair = Some((idx, idx + 1));
                        }
                        if idx > 0
                            && ui
                                .small_button("↑")
                                .on_hover_text("Sposta su nella pipeline")
                                .clicked()
                        {
                            swap_pair = Some((idx - 1, idx));
                        }
                    });
                });
            });
    }
    if let Some((a, b)) = swap_pair {
        modifiers.swap(a, b);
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
        ui.label(
            RichText::new("Triggers")
                .strong()
                .color(Color32::from_rgb(246, 178, 92)),
        );
        ui.menu_button(
            RichText::new("+ Add Trigger").color(Color32::WHITE).small(),
            |ui| {
                if ui.button("Down").clicked() {
                    triggers.push(InputTrigger::Down {
                        actuation_threshold: 0.5,
                    });
                    ui.close_menu();
                }
                if ui.button("Pressed").clicked() {
                    triggers.push(InputTrigger::Pressed {
                        actuation_threshold: 0.5,
                    });
                    ui.close_menu();
                }
                if ui.button("Released").clicked() {
                    triggers.push(InputTrigger::Released {
                        actuation_threshold: 0.5,
                    });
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
                if ui.button("Double Tap (Dash / Sprint)").clicked() {
                    triggers.push(InputTrigger::DoubleTap {
                        max_interval: 0.30,
                        actuation_threshold: 0.5,
                    });
                    ui.close_menu();
                }
                if ui.button("Pulse (Auto-Repeat)").clicked() {
                    triggers.push(InputTrigger::Pulse {
                        interval: 0.25,
                        trigger_limit: 0,
                        trigger_on_start: true,
                        actuation_threshold: 0.5,
                    });
                    ui.close_menu();
                }
                if ui
                    .button("Chorded Action (Richiede altra Action)")
                    .clicked()
                {
                    let first = all_actions
                        .first()
                        .cloned()
                        .unwrap_or_else(|| "IA_Sprint".into());
                    triggers.push(InputTrigger::ChordAction {
                        chord_action: first,
                    });
                    ui.close_menu();
                }
                if ui
                    .button("Chord Blocker (Blocca se altra Action attiva)")
                    .clicked()
                {
                    let first = all_actions
                        .first()
                        .cloned()
                        .unwrap_or_else(|| "IA_Aim".into());
                    triggers.push(InputTrigger::ChordBlocker {
                        blocked_by_action: first,
                    });
                    ui.close_menu();
                }
                if ui.button("Combo (Sequenza Temporale)").clicked() {
                    let a0 = all_actions
                        .first()
                        .cloned()
                        .unwrap_or_else(|| "IA_Jump".into());
                    let a1 = all_actions
                        .get(1)
                        .cloned()
                        .unwrap_or_else(|| "IA_Fire".into());
                    triggers.push(InputTrigger::Combo {
                        steps: vec![
                            ComboStep {
                                action_name: a0,
                                time_to_press_next_key: 0.5,
                            },
                            ComboStep {
                                action_name: a1,
                                time_to_press_next_key: 0.5,
                            },
                        ],
                    });
                    ui.close_menu();
                }
                if ui.button("Custom Rust Trigger...").clicked() {
                    triggers.push(InputTrigger::Custom {
                        name: "MyCustomTrigger".into(),
                    });
                    ui.close_menu();
                }
            },
        );
    });

    if triggers.is_empty() {
        ui.small(
            RichText::new("  (Default: Down 0.5 — emette Started + Triggered alla pressione)")
                .color(Color32::from_gray(120)),
        );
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
                        InputTrigger::Down {
                            actuation_threshold,
                        } => {
                            ui.strong("Down");
                            ui.add(
                                egui::DragValue::new(actuation_threshold)
                                    .speed(0.02)
                                    .range(0.01..=1.0)
                                    .prefix("Thresh:"),
                            );
                        }
                        InputTrigger::Pressed {
                            actuation_threshold,
                        } => {
                            ui.strong("Pressed");
                            ui.add(
                                egui::DragValue::new(actuation_threshold)
                                    .speed(0.02)
                                    .range(0.01..=1.0)
                                    .prefix("Thresh:"),
                            );
                        }
                        InputTrigger::Released {
                            actuation_threshold,
                        } => {
                            ui.strong("Released");
                            ui.add(
                                egui::DragValue::new(actuation_threshold)
                                    .speed(0.02)
                                    .range(0.01..=1.0)
                                    .prefix("Thresh:"),
                            );
                        }
                        InputTrigger::Hold {
                            hold_time_threshold,
                            is_one_shot,
                            actuation_threshold,
                        } => {
                            ui.strong("Hold");
                            ui.add(
                                egui::DragValue::new(hold_time_threshold)
                                    .speed(0.02)
                                    .range(0.05..=10.0)
                                    .prefix("Time:")
                                    .suffix("s"),
                            );
                            ui.checkbox(is_one_shot, "OneShot");
                            ui.add(
                                egui::DragValue::new(actuation_threshold)
                                    .speed(0.02)
                                    .range(0.01..=1.0)
                                    .prefix("Thresh:"),
                            );
                        }
                        InputTrigger::HoldAndRelease {
                            hold_time_threshold,
                            actuation_threshold,
                        } => {
                            ui.strong("HoldAndRelease");
                            ui.add(
                                egui::DragValue::new(hold_time_threshold)
                                    .speed(0.02)
                                    .range(0.05..=10.0)
                                    .prefix("Time:")
                                    .suffix("s"),
                            );
                            ui.add(
                                egui::DragValue::new(actuation_threshold)
                                    .speed(0.02)
                                    .range(0.01..=1.0)
                                    .prefix("Thresh:"),
                            );
                        }
                        InputTrigger::Tap {
                            tap_release_time_threshold,
                            actuation_threshold,
                        } => {
                            ui.strong("Tap");
                            ui.add(
                                egui::DragValue::new(tap_release_time_threshold)
                                    .speed(0.02)
                                    .range(0.05..=2.0)
                                    .prefix("Max:")
                                    .suffix("s"),
                            );
                            ui.add(
                                egui::DragValue::new(actuation_threshold)
                                    .speed(0.02)
                                    .range(0.01..=1.0)
                                    .prefix("Thresh:"),
                            );
                        }
                        InputTrigger::DoubleTap {
                            max_interval,
                            actuation_threshold,
                        } => {
                            ui.strong("DoubleTap");
                            ui.add(
                                egui::DragValue::new(max_interval)
                                    .speed(0.02)
                                    .range(0.05..=1.5)
                                    .prefix("Window:")
                                    .suffix("s"),
                            );
                            ui.add(
                                egui::DragValue::new(actuation_threshold)
                                    .speed(0.02)
                                    .range(0.01..=1.0)
                                    .prefix("Thresh:"),
                            );
                        }
                        InputTrigger::Pulse {
                            interval,
                            trigger_limit,
                            trigger_on_start,
                            actuation_threshold,
                        } => {
                            ui.strong("Pulse");
                            ui.add(
                                egui::DragValue::new(interval)
                                    .speed(0.02)
                                    .range(0.02..=10.0)
                                    .prefix("Int:")
                                    .suffix("s"),
                            );
                            ui.add(
                                egui::DragValue::new(trigger_limit)
                                    .speed(1)
                                    .range(0..=99)
                                    .prefix("Lim:"),
                            );
                            ui.checkbox(trigger_on_start, "OnStart");
                            ui.add(
                                egui::DragValue::new(actuation_threshold)
                                    .speed(0.02)
                                    .range(0.01..=1.0)
                                    .prefix("Thresh:"),
                            );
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
                        InputTrigger::ChordBlocker { blocked_by_action } => {
                            ui.strong("ChordBlocker");
                            egui::ComboBox::from_id_salt((id_salt, "cblk", idx))
                                .width(140.0)
                                .selected_text(blocked_by_action.as_str())
                                .show_ui(ui, |ui| {
                                    for a in all_actions {
                                        ui.selectable_value(blocked_by_action, a.clone(), a);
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
                                ui.add(
                                    egui::DragValue::new(&mut st.time_to_press_next_key)
                                        .speed(0.05)
                                        .range(0.05..=5.0)
                                        .suffix("s"),
                                );
                            }
                            if ui.small_button("+ Step").clicked() {
                                let a = all_actions
                                    .first()
                                    .cloned()
                                    .unwrap_or_else(|| "IA_Fire".into());
                                steps.push(ComboStep {
                                    action_name: a,
                                    time_to_press_next_key: 0.5,
                                });
                            }
                        }
                        InputTrigger::Custom { name } => {
                            ui.strong("Custom:");
                            ui.add_sized([150.0, 20.0], egui::TextEdit::singleline(name));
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

/// Renders a live 2D Stick / DeadZone radar widget for `Axis2D` / `Axis3D` InputActions.
fn draw_2d_input_radar(ui: &mut egui::Ui, val: glam::Vec3, deadzone: f32) {
    let size = 96.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
    let p = ui.painter();
    let c = rect.center();
    let rad = size * 0.44;
    p.rect_filled(rect, Rounding::same(6.0), Color32::from_rgb(14, 16, 22));
    p.rect_stroke(
        rect,
        Rounding::same(6.0),
        Stroke::new(1.0_f32, Color32::from_rgb(46, 52, 66)),
    );
    p.line_segment(
        [
            Pos2::new(rect.left() + 6.0, c.y),
            Pos2::new(rect.right() - 6.0, c.y),
        ],
        Stroke::new(1.0_f32, Color32::from_rgb(36, 42, 54)),
    );
    p.line_segment(
        [
            Pos2::new(c.x, rect.top() + 6.0),
            Pos2::new(c.x, rect.bottom() - 6.0),
        ],
        Stroke::new(1.0_f32, Color32::from_rgb(36, 42, 54)),
    );
    p.circle_stroke(c, rad, Stroke::new(1.0_f32, Color32::from_rgb(64, 78, 102)));
    if deadzone > 0.01 {
        p.circle_filled(
            c,
            rad * deadzone.clamp(0.0, 1.0),
            Color32::from_rgba_unmultiplied(212, 72, 72, 36),
        );
        p.circle_stroke(
            c,
            rad * deadzone.clamp(0.0, 1.0),
            Stroke::new(1.0_f32, Color32::from_rgb(186, 76, 76)),
        );
    }
    let dot = Pos2::new(
        c.x + val.x.clamp(-1.0, 1.0) * rad,
        c.y - val.y.clamp(-1.0, 1.0) * rad,
    );
    p.line_segment(
        [c, dot],
        Stroke::new(1.5_f32, Color32::from_rgb(76, 198, 255)),
    );
    p.circle_filled(dot, 4.5, Color32::from_rgb(92, 232, 162));
}

/// Renders the UE5 **Input Action (`IA_*`)** Asset Editor inside a docked Document Tab.
pub fn draw_input_action_editor(
    ui: &mut egui::Ui,
    action_name: &str,
    ctx: &EngineContext,
    content_dir: &Path,
) -> Option<String> {
    let mut toast: Option<String> = None;
    let (all_actions, live_state) = {
        let ei = ctx.enhanced_input.read();
        (ei.action_names(), ei.action_state(action_name).cloned())
    };
    let mut test_inject = false;

    let mut ei = ctx.enhanced_input.write();
    let Some(action) = ei.actions.get_mut(action_name) else {
        ui.centered_and_justified(|ui| {
            ui.label(format!(
                "Input Action '{}' non trovata nel registro.",
                action_name
            ));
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
                    .add(
                        egui::Button::new(RichText::new("💾 Save").color(Color32::WHITE).strong())
                            .fill(theme::UE5_ACCENT),
                    )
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
                        toast = Some(format!(
                            "💾 Salvata Input Action '{}' (.ia.json)",
                            action.name
                        ));
                    }
                }
                if ui
                    .add(
                        egui::Button::new(RichText::new("🧪 Test Inject").color(Color32::WHITE))
                            .fill(Color32::from_rgb(64, 118, 178)),
                    )
                    .on_hover_text("Inietta un impulso di test (1.0) in questa Input Action")
                    .clicked()
                {
                    test_inject = true;
                }
                ui.separator();
                ui.label(
                    RichText::new(format!("🎮 Input Action: {}", action.name))
                        .strong()
                        .size(14.0)
                        .color(Color32::from_rgb(92, 186, 255)),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if let Some(ref st) = live_state {
                        let (lbl, col) = trigger_event_badge(st.event);
                        ui.colored_label(col, RichText::new(lbl).strong().small());
                    }
                    ui.label(
                        RichText::new(action.value_type.display_name())
                            .color(Color32::from_rgb(165, 198, 232))
                            .small(),
                    );
                });
            });
        });

    ui.add_space(8.0);
    let dz_preview = action
        .modifiers
        .iter()
        .find_map(|m| match m {
            InputModifier::DeadZone {
                lower_threshold, ..
            } => Some(*lower_threshold),
            _ => None,
        })
        .unwrap_or(0.0);

    egui::ScrollArea::vertical().show(ui, |ui| {
        egui::Frame::none()
            .fill(Color32::from_rgb(20, 22, 27))
            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(44, 48, 58)))
            .rounding(Rounding::same(6.0))
            .inner_margin(egui::Margin::same(14.0))
            .show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new("ACTION DETAILS")
                                .strong()
                                .size(11.0)
                                .color(Color32::from_rgb(140, 150, 168)),
                        );
                        ui.separator();
                        egui::Grid::new("ia_details_grid")
                            .num_columns(2)
                            .spacing([18.0, 8.0])
                            .show(ui, |ui| {
                                ui.label("Description:");
                                ui.add_sized(
                                    [340.0, 22.0],
                                    egui::TextEdit::singleline(&mut action.description)
                                        .hint_text("Descrizione azione..."),
                                );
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
                                            ui.selectable_value(
                                                &mut action.value_type,
                                                vt,
                                                vt.display_name(),
                                            );
                                        }
                                    });
                                ui.end_row();

                                ui.label("Consume Input:");
                                ui.checkbox(
                                    &mut action.consume_input,
                                    "Consuma il tasto sui contesti a priorità inferiore",
                                );
                                ui.end_row();

                                ui.label("Trigger When Paused:");
                                ui.checkbox(
                                    &mut action.trigger_when_paused,
                                    "Attiva anche mentre il gioco è in pausa",
                                );
                                ui.end_row();
                            });
                    });

                    ui.add_space(20.0);
                    // Live Telemetry Box
                    egui::Frame::none()
                        .fill(Color32::from_rgb(16, 19, 25))
                        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(42, 48, 60)))
                        .rounding(Rounding::same(6.0))
                        .inner_margin(egui::Margin::same(10.0))
                        .show(ui, |ui| {
                            ui.vertical_centered(|ui| {
                                ui.small(
                                    RichText::new("LIVE MONITOR")
                                        .strong()
                                        .color(Color32::from_rgb(120, 186, 240)),
                                );
                                let v = live_state
                                    .as_ref()
                                    .map(|s| s.value.as_vec3())
                                    .unwrap_or(glam::Vec3::ZERO);
                                match action.value_type {
                                    InputValueType::Axis2D | InputValueType::Axis3D => {
                                        draw_2d_input_radar(ui, v, dz_preview);
                                    }
                                    InputValueType::Axis1D => {
                                        ui.add(
                                            egui::ProgressBar::new(
                                                (v.x * 0.5 + 0.5).clamp(0.0, 1.0),
                                            )
                                            .desired_width(120.0)
                                            .text(format!("{:+.2}", v.x)),
                                        );
                                    }
                                    InputValueType::Bool => {
                                        let on = v.length_squared() > 1e-4;
                                        let (r, _) = ui.allocate_exact_size(
                                            Vec2::splat(36.0),
                                            egui::Sense::hover(),
                                        );
                                        ui.painter().circle_filled(
                                            r.center(),
                                            14.0,
                                            if on {
                                                Color32::from_rgb(72, 224, 128)
                                            } else {
                                                Color32::from_rgb(48, 52, 62)
                                            },
                                        );
                                    }
                                }
                                if let Some(ref st) = live_state {
                                    ui.small(format!("X:{:.2} Y:{:.2} Z:{:.2}", v.x, v.y, v.z));
                                    ui.small(format!(
                                        "Elapsed: {:.2}s | Trig: {:.2}s",
                                        st.elapsed_seconds, st.triggered_seconds
                                    ));
                                }
                            });
                        });
                });

                ui.add_space(12.0);
                ui.separator();
                draw_triggers_list(ui, "ia_trig", &mut action.triggers, &all_actions);
                ui.add_space(10.0);
                ui.separator();
                draw_modifiers_list(ui, "ia_mod", &mut action.modifiers);
            });
    });

    if test_inject {
        ei.inject_action_value(
            action_name.to_string(),
            InputActionValue::Axis3D(glam::Vec3::new(1.0, 1.0, 0.0)),
        );
        toast = Some(format!("🧪 Iniettato segnale di test in '{}'", action_name));
    }

    toast
}

fn mapping_key_capture_id(content_dir: &Path, context_name: &str) -> egui::Id {
    egui::Id::new(("ue5_imc_key_capture", content_dir, context_name))
}

pub(crate) fn is_capturing_mapping_key(
    ui: &egui::Context,
    content_dir: &Path,
    context_name: &str,
) -> bool {
    let id = mapping_key_capture_id(content_dir, context_name);
    ui.data(|data| data.get_temp::<Option<usize>>(id).flatten().is_some())
}

/// Renders the UE5 **Input Mapping Context (`IMC_*`)** Asset Editor inside a docked Document Tab.
pub fn draw_input_mapping_context_editor(
    ui: &mut egui::Ui,
    context_name: &str,
    ctx: &EngineContext,
    content_dir: &Path,
) -> Option<String> {
    let mut toast: Option<String> = None;
    let capture_id = mapping_key_capture_id(content_dir, context_name);
    let mut capturing_idx: Option<usize> = ui.ctx().data(|d| d.get_temp(capture_id)).flatten();

    let (all_actions, is_active_now, cur_prio) = {
        let ei = ctx.enhanced_input.read();
        let active_prio = ei
            .active_contexts
            .iter()
            .find(|(n, _)| n == context_name)
            .map(|(_, p)| *p);
        (
            ei.action_names(),
            active_prio.is_some(),
            active_prio.unwrap_or(0),
        )
    };

    let mut toggle_active: Option<(bool, i32)> = None;
    let mut prio_edit = cur_prio;

    let mut ei = ctx.enhanced_input.write();
    // If actively waiting for 1-click Live Key Capture (`🎹`), grab the next pressed physical key!
    let captured_key = if capturing_idx.is_some() {
        ei.take_last_pressed_key()
    } else {
        None
    };

    let Some(imc) = ei.contexts.get_mut(context_name) else {
        ui.centered_and_justified(|ui| {
            ui.label(format!(
                "Input Mapping Context '{}' non trovato nel registro.",
                context_name
            ));
        });
        return None;
    };

    if let (Some(c_idx), Some(key)) = (capturing_idx, captured_key) {
        if key == InputKey::Escape {
            capturing_idx = None;
            toast = Some("Cattura tasto annullata (Esc)".into());
        } else if let Some(m) = imc.mappings.get_mut(c_idx) {
            m.key = key.clone();
            capturing_idx = None;
            toast = Some(format!(
                "🎹 Associato '{}' → {}",
                m.action_name,
                key.display_name()
            ));
        }
    }

    // UE5 Top Toolbar
    egui::Frame::none()
        .fill(Color32::from_rgb(24, 26, 31))
        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(42, 46, 54)))
        .inner_margin(egui::Margin::symmetric(10.0, 6.0))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add(
                        egui::Button::new(RichText::new("💾 Save").color(Color32::WHITE).strong())
                            .fill(theme::UE5_ACCENT),
                    )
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
                        toast = Some(format!(
                            "💾 Salvato Input Mapping Context '{}' (.imc.json)",
                            imc.name
                        ));
                    }
                }
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new("+ Add Mapping")
                                .color(Color32::WHITE)
                                .strong(),
                        )
                        .fill(theme::UE5_ADD_GREEN),
                    )
                    .clicked()
                {
                    let default_act = all_actions
                        .first()
                        .cloned()
                        .unwrap_or_else(|| "IA_Interact".into());
                    imc.map(default_act, InputKey::KeyE);
                }
                ui.menu_button(
                    RichText::new("⚡ Preset UE5")
                        .color(Color32::from_rgb(246, 206, 112))
                        .strong(),
                    |ui| {
                        if ui.button("+ WASD 2D Movement (IA_Move)").clicked() {
                            let act = all_actions
                                .iter()
                                .find(|a| a.to_lowercase().contains("move"))
                                .cloned()
                                .unwrap_or_else(|| "IA_Move".into());
                            imc.map(act.clone(), InputKey::KeyD);
                            imc.map(act.clone(), InputKey::KeyA).modifiers.push(
                                InputModifier::Negate {
                                    x: true,
                                    y: false,
                                    z: false,
                                },
                            );
                            imc.map(act.clone(), InputKey::KeyW).modifiers.push(
                                InputModifier::SwizzleAxis {
                                    order: SwizzleOrder::YXZ,
                                },
                            );
                            let s_map = imc.map(act, InputKey::KeyS);
                            s_map.modifiers.push(InputModifier::SwizzleAxis {
                                order: SwizzleOrder::YXZ,
                            });
                            s_map.modifiers.push(InputModifier::Negate {
                                x: false,
                                y: true,
                                z: false,
                            });
                            toast = Some("⚡ Aggiunti 4 mapping WASD 2D (Swizzle + Negate)".into());
                            ui.close_menu();
                        }
                        if ui.button("+ Mouse 2D Look (IA_Look)").clicked() {
                            let act = all_actions
                                .iter()
                                .find(|a| a.to_lowercase().contains("look"))
                                .cloned()
                                .unwrap_or_else(|| "IA_Look".into());
                            imc.map(act, InputKey::MouseAxis2D).modifiers.push(
                                InputModifier::Negate {
                                    x: false,
                                    y: true,
                                    z: false,
                                },
                            );
                            toast = Some("⚡ Aggiunto mapping Mouse 2D Look".into());
                            ui.close_menu();
                        }
                        if ui
                            .button("+ Gamepad Left Stick 2D (DeadZone 0.15)")
                            .clicked()
                        {
                            let act = all_actions
                                .iter()
                                .find(|a| a.to_lowercase().contains("move"))
                                .cloned()
                                .unwrap_or_else(|| "IA_Move".into());
                            imc.map(act, InputKey::GamepadLeftStick2D).modifiers.push(
                                InputModifier::DeadZone {
                                    lower_threshold: 0.15,
                                    upper_threshold: 1.0,
                                    kind: DeadZoneType::Radial,
                                },
                            );
                            toast = Some("⚡ Aggiunto mapping Gamepad Left Stick 2D".into());
                            ui.close_menu();
                        }
                    },
                );
                ui.separator();
                ui.label(
                    RichText::new(format!("🗺 {}", imc.name))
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
                        .add(
                            egui::DragValue::new(&mut prio_edit)
                                .speed(1)
                                .range(-1000..=1000)
                                .prefix("Priority:"),
                        )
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
        ui.add_sized(
            [420.0, 22.0],
            egui::TextEdit::singleline(&mut imc.description)
                .hint_text("Descrizione del Mapping Context..."),
        );
        ui.small(format!("({} mappings)", imc.mappings.len()));
    });
    ui.add_space(6.0);

    let key_names = InputKey::common_key_names();
    let mut remove_idx: Option<usize> = None;
    let mut duplicate_idx: Option<usize> = None;

    egui::ScrollArea::vertical().show(ui, |ui| {
        if imc.mappings.is_empty() {
            ui.label(RichText::new("Nessuna associazione configurata — clicca '+ Add Mapping' o '⚡ Preset UE5' in alto.").color(Color32::from_gray(140)));
        }
        for (idx, mapping) in imc.mappings.iter_mut().enumerate() {
            let is_capturing = capturing_idx == Some(idx);
            egui::Frame::none()
                .fill(if is_capturing { Color32::from_rgb(38, 32, 18) } else { Color32::from_rgb(20, 23, 29) })
                .stroke(Stroke::new(
                    if is_capturing { 1.5_f32 } else { 1.0_f32 },
                    if is_capturing { Color32::from_rgb(246, 186, 62) } else { Color32::from_rgb(46, 54, 68) },
                ))
                .rounding(Rounding::same(6.0))
                .inner_margin(egui::Margin::same(10.0))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("#{}", idx + 1)).strong().color(Color32::from_rgb(112, 168, 224)));
                        ui.small("Action:");
                        egui::ComboBox::from_id_salt(("imc_act", context_name, idx))
                            .width(175.0)
                            .selected_text(mapping.action_name.as_str())
                            .show_ui(ui, |ui| {
                                for a in &all_actions {
                                    ui.selectable_value(&mut mapping.action_name, a.clone(), a);
                                }
                            });

                        ui.small("Key / Axis:");
                        let cap_btn = egui::Button::new(
                            RichText::new(if is_capturing { "🎹 Premi un tasto..." } else { "🎹" })
                                .color(Color32::WHITE)
                                .small(),
                        )
                        .fill(if is_capturing { Color32::from_rgb(204, 134, 24) } else { Color32::from_rgb(44, 52, 68) });
                        if ui
                            .add(cap_btn)
                            .on_hover_text("Cattura tasto live: clicca e premi qualsiasi tasto tastiera o mouse (Esc per annullare)")
                            .clicked()
                        {
                            if is_capturing {
                                capturing_idx = None;
                            } else {
                                capturing_idx = Some(idx);
                            }
                        }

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
                            if ui
                                .small_button("📋")
                                .on_hover_text("Duplica questo mapping")
                                .clicked()
                            {
                                duplicate_idx = Some(idx);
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

    if let Some(i) = duplicate_idx {
        if let Some(clone_m) = imc.mappings.get(i).cloned() {
            imc.mappings.insert(i + 1, clone_m);
        }
    }
    if let Some(i) = remove_idx {
        imc.mappings.remove(i);
        if capturing_idx == Some(i) {
            capturing_idx = None;
        }
    }

    // Clear stale last_pressed_key when starting capture so the click itself isn't immediately captured!
    if capturing_idx.is_some() {
        ei.last_pressed_key = None;
    }
    ui.ctx()
        .data_mut(|d| d.insert_temp(capture_id, capturing_idx));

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

/// Renders the floating **UE5 Enhanced Input Live Debugger & Rebinding Studio** (`Tools → Enhanced Input Debugger`).
pub fn draw_enhanced_input_debugger_window(
    ui_ctx: &egui::Context,
    open: &mut bool,
    ctx: &EngineContext,
    saved_dir: &Path,
) -> Option<String> {
    if !*open {
        return None;
    }
    let mut toast: Option<String> = None;
    let mut win_open = *open;

    egui::Window::new("🎮 Enhanced Input Debugger & Rebinding Studio (UE5)")
        .open(&mut win_open)
        .default_size([640.0, 480.0])
        .resizable(true)
        .show(ui_ctx, |ui| {
            let mut ei = ctx.enhanced_input.write();

            // 1. Active Context Stack
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("ACTIVE MAPPING CONTEXTS (Priority Descending)")
                        .strong()
                        .color(Color32::from_rgb(76, 212, 198)),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("🧹 Clear All").clicked() {
                        ei.clear_all_mappings();
                    }
                    ui.menu_button("+ Activate IMC", |ui| {
                        let names = ei.context_names();
                        for n in names {
                            if ui.button(&n).clicked() {
                                ei.add_mapping_context(&n, 0);
                                ui.close_menu();
                            }
                        }
                    });
                });
            });
            let mut remove_ctx: Option<String> = None;
            let mut update_prio: Option<(String, i32)> = None;
            ui.horizontal_wrapped(|ui| {
                for (cname, prio) in &ei.active_contexts {
                    egui::Frame::none()
                        .fill(Color32::from_rgb(24, 34, 42))
                        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(56, 168, 178)))
                        .rounding(Rounding::same(4.0))
                        .inner_margin(egui::Margin::symmetric(6.0, 3.0))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.strong(cname);
                                let mut p = *prio;
                                if ui
                                    .add(egui::DragValue::new(&mut p).speed(1).prefix("P"))
                                    .changed()
                                {
                                    update_prio = Some((cname.clone(), p));
                                }
                                if ui.small_button("✕").clicked() {
                                    remove_ctx = Some(cname.clone());
                                }
                            });
                        });
                }
            });
            if let Some((cn, p)) = update_prio {
                ei.add_mapping_context(&cn, p);
            }
            if let Some(cn) = remove_ctx {
                ei.remove_mapping_context(&cn);
            }

            ui.separator();

            // 2. Live Actions Telemetry Table
            ui.label(
                RichText::new("LIVE INPUT ACTIONS")
                    .strong()
                    .color(Color32::from_rgb(92, 186, 255)),
            );
            let action_names = ei.action_names();
            let mut inject_action: Option<String> = None;
            egui::ScrollArea::vertical()
                .max_height(240.0)
                .show(ui, |ui| {
                    egui::Grid::new("ei_dbg_grid")
                        .striped(true)
                        .num_columns(6)
                        .spacing([12.0, 4.0])
                        .show(ui, |ui| {
                            ui.strong("Action");
                            ui.strong("Type");
                            ui.strong("State");
                            ui.strong("Value (X, Y, Z)");
                            ui.strong("Elapsed / Trig");
                            ui.strong("Test");
                            ui.end_row();

                            for aname in &action_names {
                                let vt = ei
                                    .actions
                                    .get(aname)
                                    .map(|a| a.value_type)
                                    .unwrap_or(InputValueType::Bool);
                                let st = ei.action_states.get(aname);
                                let ev = st.map(|s| s.event).unwrap_or(TriggerEvent::None);
                                let v = st.map(|s| s.value.as_vec3()).unwrap_or(glam::Vec3::ZERO);
                                let el = st.map(|s| s.elapsed_seconds).unwrap_or(0.0);
                                let tr = st.map(|s| s.triggered_seconds).unwrap_or(0.0);
                                let (lbl, col) = trigger_event_badge(ev);

                                ui.label(aname);
                                ui.small(format!("{:?}", vt));
                                ui.colored_label(col, RichText::new(lbl).strong().small());
                                ui.monospace(format!("{:+.2}, {:+.2}, {:+.2}", v.x, v.y, v.z));
                                ui.small(format!("{:.2}s / {:.2}s", el, tr));
                                if ui.small_button("🧪").on_hover_text("Inietta 1.0").clicked() {
                                    inject_action = Some(aname.clone());
                                }
                                ui.end_row();
                            }
                        });
                });
            if let Some(an) = inject_action {
                ei.inject_action_value(
                    an,
                    InputActionValue::Axis3D(glam::Vec3::new(1.0, 1.0, 0.0)),
                );
            }

            ui.separator();

            // 3. Runtime Rebinding Persistence
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!(
                        "RUNTIME REBINDINGS ({} key overrides, {} sens, {} deadzones)",
                        ei.rebindings.key_overrides.len(),
                        ei.rebindings.sensitivity_overrides.len(),
                        ei.rebindings.deadzone_overrides.len(),
                    ))
                    .strong()
                    .color(Color32::from_rgb(246, 178, 92)),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("💾 Salva Rebindings").clicked() {
                        let p = saved_dir.join("input_rebindings.json");
                        if ei.rebindings.save_to_file(&p).is_ok() {
                            toast =
                                Some("💾 Salvati rebindings in Saved/input_rebindings.json".into());
                        }
                    }
                    if ui.button("↺ Ripristina Default").clicked() {
                        ei.reset_rebindings();
                        toast = Some("↺ Rebindings ripristinati ai default".into());
                    }
                });
            });
        });

    *open = win_open;
    toast
}
