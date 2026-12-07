//! Blueprint Editor Right Details Inspector (Node Properties, Variables, Functions, Macros & Dispatchers).

use super::{active_graph_mut, ActiveGraphTab, BlueprintEditorState, BpSelection};
use crate::blueprint_palette::{pin_color, pin_short_badge};
use egui::Color32;
use engine_core::actor_class::{BlueprintInterfaceDef, InterfaceMethodDef};
use engine_core::EngineContext;
use engine_scripting::{
    BlueprintComponentKind, BlueprintGraph, BlueprintNodeKind, BlueprintVariable, CompileStatus,
    PinType,
};
use serde_json::json;

pub(super) fn draw_bp_details_panel(
    ui: &mut egui::Ui,
    graph: &mut BlueprintGraph,
    state: &mut BlueprintEditorState,
    ctx: &EngineContext,
) {
    match state.selection.clone() {
        BpSelection::Component(cid) => {
            let root_id = graph.components.first().map(|c| c.id);
            let is_root = root_id == Some(cid);
            let mut del_comp = false;
            if let Some(comp) = graph.components.iter_mut().find(|c| c.id == cid) {
                ui.horizontal(|ui| {
                    ui.strong(format!("{} {}", comp.kind.icon(), comp.name));
                });
                ui.small(
                    egui::RichText::new(format!("Tipo: {}", comp.kind.display_name()))
                        .color(Color32::from_rgb(130, 195, 255)),
                );
                ui.separator();

                ui.horizontal(|ui| {
                    ui.small("Nome:");
                    ui.text_edit_singleline(&mut comp.name);
                });
                ui.checkbox(&mut comp.visible, "Visibile nella Viewport");

                ui.add_space(4.0);
                egui::CollapsingHeader::new("Transform")
                    .default_open(true)
                    .show(ui, |ui| {
                        let mut loc = glam::Vec3::from_array(comp.location);
                        ui.horizontal(|ui| {
                            crate::ue5_panels::draw_ue5_vec3_row(ui, "Location", &mut loc, 0.05);
                            if ui.small_button("↺").on_hover_text("Reset Location").clicked() {
                                loc = glam::Vec3::ZERO;
                            }
                        });
                        comp.location = loc.to_array();

                        let mut rot = glam::Vec3::from_array(comp.rotation_deg);
                        ui.horizontal(|ui| {
                            crate::ue5_panels::draw_ue5_vec3_row(ui, "Rotation°", &mut rot, 1.0);
                            if ui.small_button("↺").on_hover_text("Reset Rotation").clicked() {
                                rot = glam::Vec3::ZERO;
                            }
                        });
                        comp.rotation_deg = rot.to_array();

                        let mut scl = glam::Vec3::from_array(comp.scale);
                        ui.horizontal(|ui| {
                            crate::ue5_panels::draw_ue5_vec3_row(ui, "Scale", &mut scl, 0.05);
                            if ui.small_button("↺").on_hover_text("Reset Scale").clicked() {
                                scl = glam::Vec3::ONE;
                            }
                        });
                        comp.scale = [scl.x.max(0.05), scl.y.max(0.05), scl.z.max(0.05)];
                    });

                ui.add_space(4.0);
                match comp.kind {
                    BlueprintComponentKind::Camera => {
                        egui::CollapsingHeader::new("📷 Camera Settings")
                            .default_open(true)
                            .show(ui, |ui| {
                                ui.add(
                                    egui::Slider::new(&mut comp.fov_degrees, 20.0..=120.0)
                                        .text("FOV°"),
                                );
                                ui.small("Trascina gli assi nella Viewport (W/E/R) per spostare o ruotare la camera.");
                            });
                    }
                    BlueprintComponentKind::SpringArm => {
                        egui::CollapsingHeader::new("⤢ Spring Arm")
                            .default_open(true)
                            .show(ui, |ui| {
                                ui.add(
                                    egui::Slider::new(&mut comp.arm_length, 0.2..=8.0)
                                        .text("Target Arm Length"),
                                );
                            });
                    }
                    BlueprintComponentKind::PointLight | BlueprintComponentKind::SpotLight => {
                        egui::CollapsingHeader::new("💡 Light Settings")
                            .default_open(true)
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.small("Color:");
                                    ui.color_edit_button_rgb(&mut comp.color);
                                });
                                ui.add(
                                    egui::Slider::new(&mut comp.intensity, 0.0..=20.0)
                                        .text("Intensity"),
                                );
                                ui.add(
                                    egui::Slider::new(&mut comp.radius, 0.2..=12.0)
                                        .text("Attenuation Radius"),
                                );
                                if comp.kind == BlueprintComponentKind::SpotLight {
                                    ui.add(
                                        egui::Slider::new(&mut comp.fov_degrees, 10.0..=110.0)
                                            .text("Outer Cone°"),
                                    );
                                }
                            });
                    }
                    BlueprintComponentKind::BoxTrigger => {
                        egui::CollapsingHeader::new("▢ Box Collision")
                            .default_open(true)
                            .show(ui, |ui| {
                                let mut ext = glam::Vec3::from_array(comp.extents);
                                crate::ue5_panels::draw_ue5_vec3_row(ui, "HalfExt", &mut ext, 0.05);
                                comp.extents = [ext.x.max(0.05), ext.y.max(0.05), ext.z.max(0.05)];
                                ui.horizontal(|ui| {
                                    ui.small("Wire Color:");
                                    ui.color_edit_button_rgb(&mut comp.color);
                                });
                            });
                    }
                    BlueprintComponentKind::SphereTrigger => {
                        egui::CollapsingHeader::new("◯ Sphere Collision")
                            .default_open(true)
                            .show(ui, |ui| {
                                ui.add(
                                    egui::Slider::new(&mut comp.radius, 0.1..=8.0).text("Radius"),
                                );
                                ui.horizontal(|ui| {
                                    ui.small("Wire Color:");
                                    ui.color_edit_button_rgb(&mut comp.color);
                                });
                            });
                    }
                    BlueprintComponentKind::CapsuleCollision => {
                        egui::CollapsingHeader::new("⬭ Capsule Collision")
                            .default_open(true)
                            .show(ui, |ui| {
                                ui.add(
                                    egui::Slider::new(&mut comp.radius, 0.1..=3.0).text("Radius"),
                                );
                                ui.add(
                                    egui::Slider::new(&mut comp.arm_length, 0.2..=3.0)
                                        .text("Half Height"),
                                );
                            });
                    }
                    BlueprintComponentKind::StaticMesh | BlueprintComponentKind::SkeletalMesh => {
                        egui::CollapsingHeader::new("🧊 Mesh & Material")
                            .default_open(true)
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.small("Mesh:");
                                    ui.text_edit_singleline(&mut comp.asset_path);
                                });
                                ui.horizontal(|ui| {
                                    ui.small("Material:");
                                    ui.text_edit_singleline(&mut comp.material_name);
                                });
                            });
                    }
                    BlueprintComponentKind::Audio => {
                        egui::CollapsingHeader::new("🔊 Audio Settings")
                            .default_open(true)
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.small("Clip:");
                                    ui.text_edit_singleline(&mut comp.asset_path);
                                });
                                ui.add(
                                    egui::Slider::new(&mut comp.intensity, 0.0..=2.0)
                                        .text("Volume"),
                                );
                                ui.add(
                                    egui::Slider::new(&mut comp.radius, 0.5..=20.0)
                                        .text("Audible Radius"),
                                );
                            });
                    }
                    BlueprintComponentKind::Arrow => {
                        egui::CollapsingHeader::new("➔ Arrow Settings")
                            .default_open(true)
                            .show(ui, |ui| {
                                ui.add(
                                    egui::Slider::new(&mut comp.arm_length, 0.2..=4.0)
                                        .text("Length"),
                                );
                                ui.horizontal(|ui| {
                                    ui.small("Color:");
                                    ui.color_edit_button_rgb(&mut comp.color);
                                });
                            });
                    }
                    BlueprintComponentKind::PreRenderedPlate => {
                        egui::CollapsingHeader::new("🖼 Pre-Rendered Plate")
                            .default_open(true)
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.small("Plate 2D:");
                                    ui.text_edit_singleline(&mut comp.asset_path);
                                });
                                let mut ext = glam::Vec3::from_array(comp.extents);
                                crate::ue5_panels::draw_ue5_vec3_row(ui, "Size", &mut ext, 0.05);
                                comp.extents = [ext.x.max(0.1), ext.y.max(0.1), ext.z.max(0.01)];
                            });
                    }
                    BlueprintComponentKind::SceneRoot => {
                        ui.small("Root trasformazione principale del Blueprint Actor.");
                    }
                }

                if !is_root {
                    ui.separator();
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new("🗑 Elimina Componente (Del)")
                                    .color(Color32::WHITE),
                            )
                            .fill(Color32::from_rgb(165, 50, 50)),
                        )
                        .clicked()
                    {
                        del_comp = true;
                    }
                }
            }
            if del_comp {
                state.push_undo(graph);
                if graph.remove_component(cid) {
                    state.selection = root_id
                        .map(BpSelection::Component)
                        .unwrap_or(BpSelection::ClassDefaults);
                }
            }
        }
        BpSelection::ClassSettings => {
            ui.strong(format!("⚙ Class Settings ({})", graph.name));
            ui.small("Gerarchia di ereditarietà e Interfacce BPI disaccoppiate (stile UE5).");
            ui.separator();

            // 1. Class Hierarchy & Parent Class Reparenting
            egui::CollapsingHeader::new("🏛 Gerarchia Classe (Inheritance)")
                .default_open(true)
                .show(ui, |ui| {
                    // Sync current Blueprint into ClassRegistry so inheritance queries always work
                    {
                        let mut reg = ctx.classes.write();
                        reg.set_class_interfaces(
                            &graph.name,
                            &graph.parent_class,
                            &graph.implemented_interfaces,
                        );
                    }
                    let chain = ctx.classes.read().inheritance_chain(&graph.name);
                    ui.small(
                        egui::RichText::new(chain.join("  →  "))
                            .color(Color32::from_rgb(130, 205, 255)),
                    );
                    ui.add_space(4.0);

                    let all_classes: Vec<String> = ctx
                        .classes
                        .read()
                        .classes
                        .keys()
                        .filter(|c| *c != &graph.name)
                        .cloned()
                        .collect();
                    let mut chosen_parent = graph.parent_class.clone();
                    egui::ComboBox::from_label("Parent Class")
                        .selected_text(&chosen_parent)
                        .show_ui(ui, |ui| {
                            for cname in &all_classes {
                                ui.selectable_value(&mut chosen_parent, cname.clone(), cname);
                            }
                        });
                    if chosen_parent != graph.parent_class {
                        let res = ctx.classes.write().reparent_class(&graph.name, &chosen_parent);
                        match res {
                            Ok(()) => {
                                state.push_undo(graph);
                                graph.parent_class = chosen_parent.clone();
                                graph.compile_report.status = CompileStatus::Dirty;
                                ctx.logger.info(
                                    "Blueprint",
                                    format!("Reparented '{}' -> '{}'", graph.name, chosen_parent),
                                );
                            }
                            Err(e) => {
                                ctx.logger.warn("Blueprint", format!("Reparent blocked: {}", e));
                            }
                        }
                    }

                    ui.separator();
                    ui.small("Crea Child Blueprint (eredita Componenti, Variabili e Interfacce):");
                    if state.new_child_bp_name.is_empty() {
                        state.new_child_bp_name = format!("{}_Child", graph.name);
                    }
                    ui.horizontal(|ui| {
                        ui.add_sized(
                            [115.0, 20.0],
                            egui::TextEdit::singleline(&mut state.new_child_bp_name),
                        );
                        if ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new("+ Child BP").small().color(Color32::WHITE),
                                )
                                .fill(crate::theme::UE5_ADD_GREEN),
                            )
                            .clicked()
                        {
                            let cname = state.new_child_bp_name.trim().to_string();
                            if !cname.is_empty() && cname != graph.name {
                                let child = graph.create_child_blueprint(&cname);
                                let _ = ctx.classes.write().create_subclass(
                                    &cname,
                                    &graph.name,
                                    format!("Child Blueprint of {}", graph.name),
                                    "Blueprints",
                                    true,
                                );
                                ctx.classes.write().set_class_interfaces(
                                    &cname,
                                    &graph.name,
                                    &child.implemented_interfaces,
                                );
                                if let Ok(txt) = serde_json::to_string_pretty(&child) {
                                    let _ = std::fs::create_dir_all("blueprints");
                                    let _ = std::fs::write(format!("blueprints/{}.bp.json", cname), txt);
                                }
                                ctx.logger.info(
                                    "Blueprint",
                                    format!("✓ Creato Child Blueprint '{}' (Parent: {})", cname, graph.name),
                                );
                                state.new_child_bp_name = format!("{}_Child2", graph.name);
                            }
                        }
                    });
                });

            ui.add_space(6.0);

            // 2. Implemented Blueprint Interfaces (BPI) — Decoupled Communication!
            egui::CollapsingHeader::new("🔌 Blueprint Interfaces (BPI)")
                .default_open(true)
                .show(ui, |ui| {
                    ui.small("Permette ai Blueprint di scambiarsi messaggi senza dipendenze né Cast.");
                    let reg_ifaces = ctx.classes.read().interfaces.clone();

                    let mut remove_iface: Option<String> = None;
                    let mut spawn_iface_ev: Option<(String, String)> = None;
                    for iname in &graph.implemented_interfaces {
                        egui::Frame::none()
                            .fill(Color32::from_rgb(24, 30, 38))
                            .rounding(egui::Rounding::same(4.0))
                            .inner_margin(egui::Margin::same(5.0))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.colored_label(
                                        Color32::from_rgb(86, 214, 224),
                                        egui::RichText::new(format!("🔌 {}", iname)).strong().small(),
                                    );
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if ui.small_button("✕").on_hover_text("Rimuovi interfaccia").clicked() {
                                            remove_iface = Some(iname.clone());
                                        }
                                    });
                                });
                                if let Some(bpi) = reg_ifaces.get(iname) {
                                    for m in &bpi.methods {
                                        ui.horizontal(|ui| {
                                            ui.small(format!("  • {}", m.name));
                                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                if ui
                                                    .small_button("+ Event")
                                                    .on_hover_text("Aggiungi evento ricevitore nell'EventGraph")
                                                    .clicked()
                                                {
                                                    spawn_iface_ev = Some((iname.clone(), m.name.clone()));
                                                }
                                            });
                                        });
                                    }
                                }
                            });
                        ui.add_space(2.0);
                    }
                    if let Some(rem) = remove_iface {
                        state.push_undo(graph);
                        graph.implemented_interfaces.retain(|i| i != &rem);
                        ctx.classes.write().set_class_interfaces(
                            &graph.name,
                            &graph.parent_class,
                            &graph.implemented_interfaces,
                        );
                        graph.compile_report.status = CompileStatus::Dirty;
                    }
                    if let Some((iname, mname)) = spawn_iface_ev {
                        state.push_undo(graph);
                        let nid = graph.add_node(
                            format!("Event {}::{}", iname, mname),
                            [80.0, 220.0 + graph.nodes.len() as f32 * 24.0],
                            BlueprintNodeKind::EventOnInterfaceMessage {
                                interface_name: iname,
                                function_name: mname,
                            },
                        );
                        state.active_tab = ActiveGraphTab::EventGraph;
                        state.selection = BpSelection::Node(nid);
                    }

                    ui.add_space(4.0);
                    ui.menu_button(
                        egui::RichText::new("+ Aggiungi Interfaccia BPI")
                            .small()
                            .strong()
                            .color(Color32::from_rgb(120, 235, 160)),
                        |ui| {
                            for (iname, bpi) in &reg_ifaces {
                                let already = graph.implemented_interfaces.contains(iname);
                                if ui
                                    .add_enabled(!already, egui::Button::new(format!("🔌 {}", iname)))
                                    .on_hover_text(&bpi.description)
                                    .clicked()
                                {
                                    state.push_undo(graph);
                                    graph.implemented_interfaces.push(iname.clone());
                                    ctx.classes.write().set_class_interfaces(
                                        &graph.name,
                                        &graph.parent_class,
                                        &graph.implemented_interfaces,
                                    );
                                    graph.compile_report.status = CompileStatus::Dirty;
                                    ui.close_menu();
                                }
                            }
                        },
                    );

                    ui.separator();
                    ui.small("Crea nuova Interfaccia BPI personalizzata:");
                    ui.horizontal(|ui| {
                        ui.add_sized(
                            [95.0, 18.0],
                            egui::TextEdit::singleline(&mut state.new_interface_name)
                                .hint_text("BPI_MiaInterfaccia"),
                        );
                        ui.add_sized(
                            [90.0, 18.0],
                            egui::TextEdit::singleline(&mut state.new_interface_method)
                                .hint_text("OnTrigger"),
                        );
                    });
                    if ui.small_button("+ Registra Nuova BPI").clicked() {
                        let iname = state.new_interface_name.trim().to_string();
                        let mname = state.new_interface_method.trim().to_string();
                        if !iname.is_empty() && !mname.is_empty() {
                            ctx.classes.write().register_interface(BlueprintInterfaceDef {
                                name: iname.clone(),
                                description: "Interfaccia Blueprint personalizzata.".into(),
                                methods: vec![InterfaceMethodDef::new(mname, "Messaggio interfaccia custom.")],
                            });
                            if !graph.implemented_interfaces.contains(&iname) {
                                graph.implemented_interfaces.push(iname.clone());
                                ctx.classes.write().set_class_interfaces(
                                    &graph.name,
                                    &graph.parent_class,
                                    &graph.implemented_interfaces,
                                );
                            }
                            ctx.logger.info("Blueprint", format!("✓ Registrata Interfaccia '{}'", iname));
                        }
                    }
                });
        }
        BpSelection::ClassDefaults => {
            ui.strong(format!("Class Defaults ({})", graph.name));
            ui.small("Default values for all Blueprint Variables:");
            ui.separator();
            if graph.var_defs.is_empty() {
                ui.small("No variables yet. Click '+' next to Variables in My Blueprint.");
            }
            for vd in &mut graph.var_defs {
                ui.horizontal(|ui| {
                    ui.colored_label(pin_color(vd.var_type), format!("[{}]", pin_short_badge(vd.var_type)));
                    ui.add_sized([76.0, 18.0], egui::Label::new(egui::RichText::new(&vd.name).small()));
                    edit_var_default_value(ui, vd.var_type, &mut vd.default_value);
                });
            }
        }
        BpSelection::Comment(cid) => {
            let mut del_comment = false;
            let active = active_graph_mut(graph, &state.active_tab);
            if let Some(c) = active.comments.iter_mut().find(|c| c.id == cid) {
                ui.strong("Comment Box Details");
                ui.separator();
                ui.small("Comment Title:");
                ui.text_edit_singleline(&mut c.title);
                ui.add_space(4.0);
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
                        if ui.add(egui::Button::new(lbl).fill(col)).clicked() {
                            c.color = rgb;
                        }
                    }
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.small("Size:");
                    ui.add(egui::DragValue::new(&mut c.size[0]).range(150.0..=1400.0).prefix("W:"));
                    ui.add(egui::DragValue::new(&mut c.size[1]).range(80.0..=900.0).prefix("H:"));
                });
                ui.separator();
                if ui.button("Delete Comment (Del)").clicked() {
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
            if let Some(vd) = graph.var_defs.iter_mut().find(|v| v.name == vname) {
                ui.strong("Variable Details");
                ui.separator();
                ui.horizontal(|ui| {
                    ui.small("Name:");
                    ui.text_edit_singleline(&mut vd.name);
                });
                egui::ComboBox::from_label("Variable Type")
                    .selected_text(format!("{:?}", vd.var_type))
                    .show_ui(ui, |ui| {
                        for pt in [PinType::Bool, PinType::Int, PinType::Float, PinType::String, PinType::Vec3] {
                            if ui.selectable_value(&mut vd.var_type, pt, format!("{:?}", pt)).changed() {
                                vd.default_value = BlueprintVariable::new("", pt).default_value;
                            }
                        }
                    });
                ui.horizontal(|ui| {
                    ui.small("Default:");
                    edit_var_default_value(ui, vd.var_type, &mut vd.default_value);
                });
                ui.horizontal(|ui| {
                    ui.small("Category:");
                    ui.text_edit_singleline(&mut vd.category);
                });
                ui.checkbox(&mut vd.instance_editable, "Instance Editable (Eye)");
                ui.checkbox(&mut vd.replicated, "Replicated (Network)");
                ui.small("Tooltip:");
                ui.text_edit_singleline(&mut vd.tooltip);
                ui.separator();
                if ui.button("Delete Variable").clicked() {
                    delete_var = true;
                }
            }
            if delete_var {
                graph.var_defs.retain(|v| v.name != vname);
                graph.variables.remove(&vname);
                state.selection = BpSelection::ClassDefaults;
            }
        }
        BpSelection::Function(fname) => {
            if let Some(f) = graph.functions.iter_mut().find(|f| f.name == fname) {
                ui.strong(format!("Function: {}", f.name));
                ui.separator();
                ui.horizontal(|ui| {
                    ui.small("Category:");
                    ui.text_edit_singleline(&mut f.category);
                });
                ui.checkbox(&mut f.is_pure, "Pure Function (No Exec)");
                ui.separator();
                ui.small("Inputs:");
                for (pname, pt) in &f.inputs {
                    ui.horizontal(|ui| {
                        ui.colored_label(pin_color(*pt), format!("[{}]", pin_short_badge(*pt)));
                        ui.small(pname);
                    });
                }
                ui.horizontal(|ui| {
                    ui.add_sized([82.0, 18.0], egui::TextEdit::singleline(&mut state.new_param_name));
                    egui::ComboBox::from_id_salt("fn_param_type")
                        .selected_text(pin_short_badge(state.new_param_type))
                        .width(34.0)
                        .show_ui(ui, |ui| {
                            for pt in [PinType::Bool, PinType::Int, PinType::Float, PinType::String, PinType::Vec3] {
                                ui.selectable_value(&mut state.new_param_type, pt, format!("{:?}", pt));
                            }
                        });
                    if ui.small_button("+In").clicked() && !state.new_param_name.trim().is_empty() {
                        f.inputs.push((state.new_param_name.trim().to_string(), state.new_param_type));
                    }
                    if ui.small_button("+Out").clicked() && !state.new_param_name.trim().is_empty() {
                        f.outputs.push((state.new_param_name.trim().to_string(), state.new_param_type));
                    }
                });
                if !f.outputs.is_empty() {
                    ui.small("Outputs:");
                    for (pname, pt) in &f.outputs {
                        ui.horizontal(|ui| {
                            ui.colored_label(pin_color(*pt), format!("[{}]", pin_short_badge(*pt)));
                            ui.small(pname);
                        });
                    }
                }
            }
        }
        BpSelection::Macro(mname) => {
            if let Some(m) = graph.macros.iter_mut().find(|m| m.name == mname) {
                ui.strong(format!("Macro: {}", m.name));
                ui.separator();
                ui.small("Description:");
                ui.text_edit_singleline(&mut m.description);
                ui.separator();
                ui.small(format!("Inputs: {} | Outputs: {}", m.inputs.len(), m.outputs.len()));
                ui.horizontal(|ui| {
                    ui.add_sized([92.0, 18.0], egui::TextEdit::singleline(&mut state.new_param_name));
                    if ui.small_button("+In").clicked() && !state.new_param_name.trim().is_empty() {
                        m.inputs.push((state.new_param_name.trim().to_string(), state.new_param_type));
                    }
                    if ui.small_button("+Out").clicked() && !state.new_param_name.trim().is_empty() {
                        m.outputs.push((state.new_param_name.trim().to_string(), state.new_param_type));
                    }
                });
            }
        }
        BpSelection::Node(nid) => {
            let mut del_node = false;
            let active = active_graph_mut(graph, &state.active_tab);
            if let Some(node) = active.nodes.get_mut(&nid) {
                ui.strong("Node Details");
                ui.separator();
                ui.horizontal(|ui| {
                    ui.small("Title:");
                    ui.text_edit_singleline(&mut node.title);
                });
                ui.separator();
                match &mut node.kind {
                    BlueprintNodeKind::EventInputKey { key } => {
                        ui.small("Key (e.g. E, Space, F, Q):");
                        ui.text_edit_singleline(key);
                    }
                    BlueprintNodeKind::EventOnOverlap { tag_filter } => {
                        ui.small("Tag Filter:");
                        ui.text_edit_singleline(tag_filter);
                    }
                    BlueprintNodeKind::EventTimer { timer_name, interval } => {
                        ui.small("Timer Name:");
                        ui.text_edit_singleline(timer_name);
                        ui.add(egui::DragValue::new(interval).speed(0.1).range(0.05..=60.0).suffix(" s"));
                    }
                    BlueprintNodeKind::EventCustom { event_name } | BlueprintNodeKind::CallCustomEvent { event_name } => {
                        ui.small("Event Name:");
                        ui.text_edit_singleline(event_name);
                    }
                    BlueprintNodeKind::ForLoop { start, end } => {
                        ui.add(egui::DragValue::new(start).prefix("Start: "));
                        ui.add(egui::DragValue::new(end).prefix("End: "));
                    }
                    BlueprintNodeKind::WhileLoop { max_iterations } => {
                        ui.add(egui::DragValue::new(max_iterations).range(1..=256).prefix("Max Iter: "));
                    }
                    BlueprintNodeKind::Gate { start_open } => {
                        ui.checkbox(start_open, "Start Open");
                    }
                    BlueprintNodeKind::SwitchOnString { case_a, case_b } => {
                        ui.small("Case A:");
                        ui.text_edit_singleline(case_a);
                        ui.small("Case B:");
                        ui.text_edit_singleline(case_b);
                    }
                    BlueprintNodeKind::Delay { seconds } => {
                        ui.add(egui::DragValue::new(seconds).speed(0.1).range(0.05..=60.0).suffix(" s"));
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
                        ui.small("Variable:");
                        ui.text_edit_singleline(name);
                    }
                    BlueprintNodeKind::IncrementVar { name, delta } => {
                        ui.small("Variable:");
                        ui.text_edit_singleline(name);
                        ui.add(egui::DragValue::new(delta).speed(0.5).prefix("Delta: "));
                    }
                    BlueprintNodeKind::ArrayPush { array_var }
                    | BlueprintNodeKind::ArrayGet { array_var }
                    | BlueprintNodeKind::ArrayLength { array_var }
                    | BlueprintNodeKind::ArrayClear { array_var } => {
                        ui.small("Array Variable:");
                        ui.text_edit_singleline(array_var);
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
                        ui.small("Fallback Message:");
                        ui.text_edit_singleline(message);
                    }
                    BlueprintNodeKind::SpawnEntity { name, mesh, material, position } => {
                        ui.small("Name:");
                        ui.text_edit_singleline(name);
                        ui.small("Mesh:");
                        ui.text_edit_singleline(mesh);
                        ui.small("Material:");
                        ui.text_edit_singleline(material);
                        edit_vec3_inline(ui, "Pos", position);
                    }
                    BlueprintNodeKind::DestroyEntity { entity_name } | BlueprintNodeKind::GetActorLocation { entity_name } => {
                        ui.small("Actor:");
                        ui.text_edit_singleline(entity_name);
                    }
                    BlueprintNodeKind::MoveEntity { entity_name, delta } => {
                        ui.small("Actor:");
                        ui.text_edit_singleline(entity_name);
                        edit_vec3_inline(ui, "Delta/s", delta);
                    }
                    BlueprintNodeKind::SetEntityPosition { entity_name, position } => {
                        ui.small("Actor:");
                        ui.text_edit_singleline(entity_name);
                        edit_vec3_inline(ui, "Pos", position);
                    }
                    BlueprintNodeKind::RotateEntityYaw { entity_name, degrees_per_sec } => {
                        ui.small("Actor:");
                        ui.text_edit_singleline(entity_name);
                        ui.add(egui::DragValue::new(degrees_per_sec).suffix(" deg/s"));
                    }
                    BlueprintNodeKind::SetActorScale { entity_name, scale } => {
                        ui.small("Actor:");
                        ui.text_edit_singleline(entity_name);
                        edit_vec3_inline(ui, "Scale", scale);
                    }
                    BlueprintNodeKind::LookAtTarget { entity_name, target_name } => {
                        ui.small("Actor:");
                        ui.text_edit_singleline(entity_name);
                        ui.small("Target:");
                        ui.text_edit_singleline(target_name);
                    }
                    BlueprintNodeKind::SetEntityMaterial { entity_name, material } => {
                        ui.small("Actor:");
                        ui.text_edit_singleline(entity_name);
                        ui.small("Material:");
                        ui.text_edit_singleline(material);
                    }
                    BlueprintNodeKind::SetEntityActive { entity_name, active } => {
                        ui.small("Actor:");
                        ui.text_edit_singleline(entity_name);
                        ui.checkbox(active, "Visible / Active");
                    }
                    BlueprintNodeKind::ApplyDamage { target_name, amount } => {
                        ui.small("Target Actor:");
                        ui.text_edit_singleline(target_name);
                        ui.add(egui::DragValue::new(amount).speed(1.0).prefix("Damage: "));
                    }
                    BlueprintNodeKind::AddPhysicsImpulse { entity_name, impulse } => {
                        ui.small("Actor:");
                        ui.text_edit_singleline(entity_name);
                        edit_vec3_inline(ui, "Impulse", impulse);
                    }
                    BlueprintNodeKind::PlayAnimation { entity_name, state_name } => {
                        ui.small("Character:");
                        ui.text_edit_singleline(entity_name);
                        ui.small("Anim State (Idle/Walk/Run/Jump/Attack):");
                        ui.text_edit_singleline(state_name);
                    }
                    BlueprintNodeKind::LineTraceByChannel {
                        origin_entity,
                        distance,
                        out_hit_actor_var,
                        out_hit_distance_var,
                        log_hit,
                    } => {
                        ui.small("Origin Actor:");
                        ui.text_edit_singleline(origin_entity);
                        ui.add(egui::DragValue::new(distance).speed(0.5).range(1.0..=200.0).prefix("Range (m): "));
                        ui.small("Out Hit Actor Var:");
                        ui.text_edit_singleline(out_hit_actor_var);
                        ui.small("Out Distance Var:");
                        ui.text_edit_singleline(out_hit_distance_var);
                        ui.checkbox(log_hit, "Log Hit in Output Log");
                    }
                    BlueprintNodeKind::MoveNpcTo { entity_name, destination } => {
                        ui.small("NPC Actor:");
                        ui.text_edit_singleline(entity_name);
                        edit_vec3_inline(ui, "Dest", destination);
                    }
                    BlueprintNodeKind::SetHudText { widget_name, text } => {
                        ui.small("Widget Name:");
                        ui.text_edit_singleline(widget_name);
                        ui.small("Text:");
                        ui.text_edit_singleline(text);
                    }
                    BlueprintNodeKind::OpenLevel { level_name } => {
                        ui.small("Level Name:");
                        ui.text_edit_singleline(level_name);
                    }
                    BlueprintNodeKind::SaveGameSlot { slot_name } | BlueprintNodeKind::LoadGameSlot { slot_name } => {
                        ui.small("Save Slot:");
                        ui.text_edit_singleline(slot_name);
                    }
                    BlueprintNodeKind::PlaySoundSurface { surface } => {
                        ui.small("Surface (wood/metal/glass/rock):");
                        ui.text_edit_singleline(surface);
                    }
                    BlueprintNodeKind::FireHook { hook_name, .. } | BlueprintNodeKind::EventOnHook { hook_name } => {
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
                    BlueprintNodeKind::EventOnInterfaceMessage { interface_name, function_name } => {
                        ui.small("Interface (BPI):");
                        ui.text_edit_singleline(interface_name);
                        ui.small("Function Name:");
                        ui.text_edit_singleline(function_name);
                    }
                    BlueprintNodeKind::SendInterfaceMessage { interface_name, function_name, target_entity } => {
                        ui.small("Interface (BPI):");
                        ui.text_edit_singleline(interface_name);
                        ui.small("Function Name:");
                        ui.text_edit_singleline(function_name);
                        ui.small("Target Actor:");
                        ui.text_edit_singleline(target_entity);
                    }
                    BlueprintNodeKind::DoesImplementInterface { interface_name, target_entity } => {
                        ui.small("Interface (BPI):");
                        ui.text_edit_singleline(interface_name);
                        ui.small("Target Actor:");
                        ui.text_edit_singleline(target_entity);
                    }
                    BlueprintNodeKind::CastToClass { target_class, target_entity } => {
                        ui.small("Target Class:");
                        ui.text_edit_singleline(target_class);
                        ui.small("Target Actor:");
                        ui.text_edit_singleline(target_entity);
                    }
                    BlueprintNodeKind::GameFindNearestActorByTag { tag } => {
                        ui.small("Tag / Class Filter:");
                        ui.text_edit_singleline(tag);
                    }
                    BlueprintNodeKind::GameCheckLineOfSight { from_entity, to_entity, max_dist } => {
                        ui.small("From Actor:");
                        ui.text_edit_singleline(from_entity);
                        ui.small("To Actor:");
                        ui.text_edit_singleline(to_entity);
                        ui.add(egui::DragValue::new(max_dist).speed(0.2).range(0.5..=200.0).suffix(" m"));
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
                        ui.add(egui::DragValue::new(projectile_speed).speed(0.5).range(1.0..=500.0).suffix(" m/s"));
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
                ui.separator();
                if ui.button("Delete Node (Del)").clicked() {
                    del_node = true;
                }
            }
            if del_node {
                active.nodes.remove(&nid);
                active.links.retain(|l| l.from_node != nid && l.to_node != nid);
                state.selection = BpSelection::ClassDefaults;
            }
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

fn edit_var_default_value(ui: &mut egui::Ui, pt: PinType, val: &mut serde_json::Value) {
    match pt {
        PinType::Bool => {
            let mut b = val.as_bool().unwrap_or(false);
            if ui.checkbox(&mut b, "").changed() {
                *val = json!(b);
            }
        }
        PinType::Int => {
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
        PinType::String => {
            let mut s = val.as_str().unwrap_or("").to_string();
            if ui.add_sized([90.0, 18.0], egui::TextEdit::singleline(&mut s)).changed() {
                *val = json!(s);
            }
        }
        _ => {
            ui.small(val.to_string());
        }
    }
}