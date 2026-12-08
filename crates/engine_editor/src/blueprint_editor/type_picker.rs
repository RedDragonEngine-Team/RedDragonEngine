//! UE5-Style Variable Type & Reference Picker Widget (`blueprint_editor/type_picker.rs`).
//! Faithfully reproduces Unreal Engine 5's searchable Type Picker popup:
//! - 11 Core Types (Boolean, Byte, Integer, Integer64, Float, Name, String, Text, Vector, Rotator, Transform)
//! - Expandable `Structure`, `Interface`, `Object Types`, and `Enum` trees
//! - Bottom `Change to:` Reference Mode switcher (Object Reference, Class Reference, Soft Object Reference, Soft Class Reference)
//! - Unified Default Value editor (including live Scene Actor picker for ObjectRef and Subclass picker for ClassRef!).

use crate::blueprint_palette::pin_color;
use egui::{Color32, Rounding, Stroke, Vec2};
use engine_core::EngineContext;
use engine_scripting::{BlueprintVariable, PinType};
use serde_json::{json, Value};

const BUILTIN_STRUCTS: &[&str] = &[
    "Vector2D",
    "LinearColor",
    "HitResult",
    "BoxBounds",
    "DateTime",
    "DamageEvent",
    "InventorySlot",
];

const BUILTIN_ENUMS: &[&str] = &[
    "ECollisionChannel",
    "EMobility",
    "EDamageType",
    "EWeaponType",
    "ECameraMode",
    "EAIState",
];

fn paint_ue5_pill(ui: &mut egui::Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(14.0, 7.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, Rounding::same(3.5), color);
}

fn format_type_label(pt: PinType, subtype: &str) -> String {
    if subtype.is_empty() {
        return pt.ue5_name().to_string();
    }
    match pt {
        PinType::ObjectRef => format!("{} (Object Ref)", subtype),
        PinType::ClassRef => format!("{} (Class Ref)", subtype),
        PinType::SoftObjectRef => format!("{} (Soft Obj Ref)", subtype),
        PinType::SoftClassRef => format!("{} (Soft Cls Ref)", subtype),
        PinType::Struct | PinType::Enum | PinType::Interface => subtype.to_string(),
        _ => pt.ue5_name().to_string(),
    }
}

/// Renders the UE5 Variable Type & Reference Picker dropdown button.
/// Returns `true` if `var_type` or `subtype` changed.
pub(super) fn draw_ue5_type_picker(
    ui: &mut egui::Ui,
    id_salt: impl std::hash::Hash,
    var_type: &mut PinType,
    subtype: &mut String,
    ctx: &EngineContext,
) -> bool {
    let mut changed = false;
    let search_id = ui.make_persistent_id(id_salt).with("type_search");
    let mut search_str = ui
        .ctx()
        .data_mut(|d| d.get_temp::<String>(search_id).unwrap_or_default());

    let btn_label = format_type_label(*var_type, subtype);
    let pill_col = pin_color(*var_type);

    ui.horizontal(|ui| {
        paint_ue5_pill(ui, pill_col);
        ui.menu_button(
            egui::RichText::new(format!("{}  ▾", btn_label))
                .small()
                .color(Color32::from_rgb(228, 232, 240)),
            |ui| {
                ui.set_min_width(255.0);
                // Top Search Bar (blue UE5 border)
                ui.add(
                    egui::TextEdit::singleline(&mut search_str)
                        .hint_text("🔍 Search")
                        .desired_width(ui.available_width()),
                );
                ui.separator();

                let q = search_str.trim().to_lowercase();
                let classes_list: Vec<String> = ctx.classes.read().classes.keys().cloned().collect();
                let ifaces_list: Vec<String> = ctx.classes.read().interfaces.keys().cloned().collect();
                let total_items =
                    PinType::core_types().len() + BUILTIN_STRUCTS.len() + ifaces_list.len() + classes_list.len() + BUILTIN_ENUMS.len();

                egui::ScrollArea::vertical()
                    .id_salt(search_id.with("scroll"))
                    .max_height(255.0)
                    .show(ui, |ui| {
                        // 1. 11 Core UE5 Types (Boolean -> Transform)
                        for &pt in PinType::core_types() {
                            let lbl = pt.ue5_name();
                            if !q.is_empty() && !lbl.to_lowercase().contains(&q) {
                                continue;
                            }
                            ui.horizontal(|ui| {
                                paint_ue5_pill(ui, pin_color(pt));
                                if ui.selectable_label(*var_type == pt, lbl).clicked() {
                                    *var_type = pt;
                                    subtype.clear();
                                    changed = true;
                                    ui.close_menu();
                                }
                            });
                        }

                        // 2. Expandable `Structure`
                        egui::CollapsingHeader::new(egui::RichText::new("Structure").italics().strong())
                            .default_open(!q.is_empty())
                            .show(ui, |ui| {
                                for &st in BUILTIN_STRUCTS {
                                    if !q.is_empty() && !st.to_lowercase().contains(&q) {
                                        continue;
                                    }
                                    ui.horizontal(|ui| {
                                        paint_ue5_pill(ui, pin_color(PinType::Struct));
                                        if ui.selectable_label(*var_type == PinType::Struct && subtype == st, st).clicked() {
                                            *var_type = PinType::Struct;
                                            *subtype = st.to_string();
                                            changed = true;
                                            ui.close_menu();
                                        }
                                    });
                                }
                            });

                        // 3. Expandable `Interface`
                        egui::CollapsingHeader::new(egui::RichText::new("Interface").italics().strong())
                            .default_open(!q.is_empty())
                            .show(ui, |ui| {
                                for iname in &ifaces_list {
                                    if !q.is_empty() && !iname.to_lowercase().contains(&q) {
                                        continue;
                                    }
                                    ui.horizontal(|ui| {
                                        paint_ue5_pill(ui, pin_color(PinType::Interface));
                                        if ui
                                            .selectable_label(*var_type == PinType::Interface && subtype == iname, iname)
                                            .clicked()
                                        {
                                            *var_type = PinType::Interface;
                                            *subtype = iname.clone();
                                            changed = true;
                                            ui.close_menu();
                                        }
                                    });
                                }
                            });

                        // 4. Expandable `Object Types` (All Actor/Blueprint Classes -> Object/Class/Soft References!)
                        egui::CollapsingHeader::new(egui::RichText::new("Object Types").italics().strong())
                            .default_open(!q.is_empty())
                            .show(ui, |ui| {
                                for cname in &classes_list {
                                    if !q.is_empty() && !cname.to_lowercase().contains(&q) {
                                        continue;
                                    }
                                    let ref_pt = if var_type.is_reference() {
                                        *var_type
                                    } else {
                                        PinType::ObjectRef
                                    };
                                    ui.horizontal(|ui| {
                                        paint_ue5_pill(ui, pin_color(ref_pt));
                                        if ui
                                            .selectable_label(var_type.is_reference() && subtype == cname, cname)
                                            .clicked()
                                        {
                                            *var_type = ref_pt;
                                            *subtype = cname.clone();
                                            changed = true;
                                            ui.close_menu();
                                        }
                                    });
                                }
                            });

                        // 5. Expandable `Enum`
                        egui::CollapsingHeader::new(egui::RichText::new("Enum").italics().strong())
                            .default_open(!q.is_empty())
                            .show(ui, |ui| {
                                for &en in BUILTIN_ENUMS {
                                    if !q.is_empty() && !en.to_lowercase().contains(&q) {
                                        continue;
                                    }
                                    ui.horizontal(|ui| {
                                        paint_ue5_pill(ui, pin_color(PinType::Enum));
                                        if ui.selectable_label(*var_type == PinType::Enum && subtype == en, en).clicked() {
                                            *var_type = PinType::Enum;
                                            *subtype = en.to_string();
                                            changed = true;
                                            ui.close_menu();
                                        }
                                    });
                                }
                            });
                    });

                ui.separator();
                ui.small(
                    egui::RichText::new(format!("{} items", total_items))
                        .color(Color32::from_rgb(142, 150, 164)),
                );

                // Bottom UE5 `Change to:` Reference Mode Bar (exact match to Screenshot!)
                ui.add_space(2.0);
                ui.small(
                    egui::RichText::new("Change to:")
                        .italics()
                        .strong()
                        .color(Color32::from_rgb(175, 184, 198)),
                );
                egui::Frame::none()
                    .fill(Color32::from_rgb(16, 18, 22))
                    .stroke(Stroke::new(1.0_f32, Color32::from_rgb(38, 42, 50)))
                    .rounding(Rounding::same(3.0))
                    .inner_margin(egui::Margin::same(4.0))
                    .show(ui, |ui| {
                        for &rpt in PinType::reference_types() {
                            ui.horizontal(|ui| {
                                paint_ue5_pill(ui, pin_color(rpt));
                                if ui.selectable_label(*var_type == rpt, rpt.ue5_name()).clicked() {
                                    *var_type = rpt;
                                    if subtype.is_empty() {
                                        *subtype = "Actor".into();
                                    }
                                    changed = true;
                                    ui.close_menu();
                                }
                            });
                        }
                    });
            },
        );
    });

    ui.ctx().data_mut(|d| d.insert_temp(search_id, search_str));
    changed
}

/// Unified UE5 Default Value editor supporting all 19 types including Rotator, Transform,
/// live Scene Actor References (`ObjectRef`/`SoftObjectRef`), and Class References (`ClassRef`/`SoftClassRef`)!
pub(super) fn draw_ue5_default_value_editor(
    ui: &mut egui::Ui,
    var: &mut BlueprintVariable,
    ctx: &EngineContext,
) {
    let val = &mut var.default_value;
    match var.var_type {
        PinType::Bool => {
            let mut b = val.as_bool().unwrap_or(false);
            if ui.checkbox(&mut b, "").changed() {
                *val = json!(b);
            }
        }
        PinType::Byte => {
            let mut b = val.as_u64().unwrap_or(0).min(255) as u8;
            if ui.add(egui::DragValue::new(&mut b).range(0..=255)).changed() {
                *val = json!(b);
            }
        }
        PinType::Int | PinType::Int64 | PinType::Enum => {
            let mut i = val.as_i64().unwrap_or(0);
            if ui.add(egui::DragValue::new(&mut i)).changed() {
                *val = json!(i);
            }
        }
        PinType::Float => {
            let mut f = val.as_f64().unwrap_or(0.0) as f32;
            if ui.add(egui::DragValue::new(&mut f).speed(0.1)).changed() {
                *val = json!(f);
            }
        }
        PinType::Name | PinType::String | PinType::Text => {
            let mut s = val.as_str().unwrap_or("").to_string();
            if ui.add_sized([110.0, 18.0], egui::TextEdit::singleline(&mut s)).changed() {
                *val = json!(s);
            }
        }
        PinType::Vec3 | PinType::Rotator => {
            let mut arr = value_to_vec3(val);
            let prefixes = if var.var_type == PinType::Rotator {
                ["P:", "Y:", "R:"]
            } else {
                ["X:", "Y:", "Z:"]
            };
            let mut ch = false;
            ui.horizontal(|ui| {
                ch |= ui.add(egui::DragValue::new(&mut arr[0]).speed(0.1).prefix(prefixes[0])).changed();
                ch |= ui.add(egui::DragValue::new(&mut arr[1]).speed(0.1).prefix(prefixes[1])).changed();
                ch |= ui.add(egui::DragValue::new(&mut arr[2]).speed(0.1).prefix(prefixes[2])).changed();
            });
            if ch {
                *val = json!(arr);
            }
        }
        PinType::Transform => {
            let mut loc = val.get("location").map(value_to_vec3).unwrap_or([0.0; 3]);
            let mut rot = val.get("rotation").map(value_to_vec3).unwrap_or([0.0; 3]);
            let mut scl = val.get("scale").map(value_to_vec3).unwrap_or([1.0; 3]);
            let mut ch = false;
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.small("Loc");
                    ch |= ui.add(egui::DragValue::new(&mut loc[0]).speed(0.1).prefix("X:")).changed();
                    ch |= ui.add(egui::DragValue::new(&mut loc[1]).speed(0.1).prefix("Y:")).changed();
                    ch |= ui.add(egui::DragValue::new(&mut loc[2]).speed(0.1).prefix("Z:")).changed();
                });
                ui.horizontal(|ui| {
                    ui.small("Rot");
                    ch |= ui.add(egui::DragValue::new(&mut rot[0]).speed(1.0).prefix("P:")).changed();
                    ch |= ui.add(egui::DragValue::new(&mut rot[1]).speed(1.0).prefix("Y:")).changed();
                    ch |= ui.add(egui::DragValue::new(&mut rot[2]).speed(1.0).prefix("R:")).changed();
                });
                ui.horizontal(|ui| {
                    ui.small("Scl");
                    ch |= ui.add(egui::DragValue::new(&mut scl[0]).speed(0.05).prefix("X:")).changed();
                    ch |= ui.add(egui::DragValue::new(&mut scl[1]).speed(0.05).prefix("Y:")).changed();
                    ch |= ui.add(egui::DragValue::new(&mut scl[2]).speed(0.05).prefix("Z:")).changed();
                });
            });
            if ch {
                *val = json!({ "location": loc, "rotation": rot, "scale": scl });
            }
        }
        PinType::ObjectRef | PinType::SoftObjectRef => {
            let mut cur = val.as_str().unwrap_or("").to_string();
            let target_cls = if var.subtype.is_empty() { "Actor" } else { &var.subtype };
            let reg = ctx.classes.read();
            let matching_actors: Vec<String> = ctx
                .world
                .read()
                .entities
                .values()
                .filter(|e| target_cls == "Actor" || target_cls == "Object" || e.class_name == target_cls || reg.is_a(&e.class_name, target_cls))
                .map(|e| e.name.clone())
                .collect();
            drop(reg);
            let display = if cur.is_empty() { "None" } else { &cur };
            egui::ComboBox::from_id_salt(format!("obj_ref_{}", var.name))
                .selected_text(display)
                .width(120.0)
                .show_ui(ui, |ui| {
                    if ui.selectable_value(&mut cur, String::new(), "None").changed() {
                        *val = json!("");
                    }
                    for aname in &matching_actors {
                        if ui.selectable_value(&mut cur, aname.clone(), aname).changed() {
                            *val = json!(cur.clone());
                        }
                    }
                });
        }
        PinType::ClassRef | PinType::SoftClassRef => {
            let mut cur = val.as_str().unwrap_or("").to_string();
            let target_cls = if var.subtype.is_empty() { "Actor" } else { &var.subtype };
            let reg = ctx.classes.read();
            let matching_classes: Vec<String> = reg
                .classes
                .keys()
                .filter(|c| target_cls == "Object" || *c == target_cls || reg.is_a(c, target_cls))
                .cloned()
                .collect();
            drop(reg);
            let display = if cur.is_empty() { "None" } else { &cur };
            egui::ComboBox::from_id_salt(format!("cls_ref_{}", var.name))
                .selected_text(display)
                .width(120.0)
                .show_ui(ui, |ui| {
                    if ui.selectable_value(&mut cur, String::new(), "None").changed() {
                        *val = json!("");
                    }
                    for cname in &matching_classes {
                        if ui.selectable_value(&mut cur, cname.clone(), cname).changed() {
                            *val = json!(cur.clone());
                        }
                    }
                });
        }
        PinType::Interface => {
            let mut cur = val.as_str().unwrap_or("").to_string();
            let target_iface = &var.subtype;
            let reg = ctx.classes.read();
            let matching: Vec<String> = ctx
                .world
                .read()
                .entities
                .values()
                .filter(|e| target_iface.is_empty() || reg.implements_interface(&e.class_name, target_iface))
                .map(|e| e.name.clone())
                .collect();
            drop(reg);
            let display = if cur.is_empty() { "None" } else { &cur };
            egui::ComboBox::from_id_salt(format!("iface_ref_{}", var.name))
                .selected_text(display)
                .width(120.0)
                .show_ui(ui, |ui| {
                    if ui.selectable_value(&mut cur, String::new(), "None").changed() {
                        *val = json!("");
                    }
                    for aname in &matching {
                        if ui.selectable_value(&mut cur, aname.clone(), aname).changed() {
                            *val = json!(cur.clone());
                        }
                    }
                });
        }
        _ => {
            ui.small(val.to_string());
        }
    }
}

fn value_to_vec3(v: &Value) -> [f32; 3] {
    v.as_array()
        .map(|a| [
            a.first().and_then(|x| x.as_f64()).unwrap_or(0.0) as f32,
            a.get(1).and_then(|x| x.as_f64()).unwrap_or(0.0) as f32,
            a.get(2).and_then(|x| x.as_f64()).unwrap_or(0.0) as f32,
        ])
        .unwrap_or([0.0; 3])
}
