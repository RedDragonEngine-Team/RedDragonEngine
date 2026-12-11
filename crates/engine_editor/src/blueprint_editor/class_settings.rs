//! Dedicated UE5 Blueprint Component Details & Class Settings (Hierarchy + BPI Interfaces) Inspector
//! (`blueprint_editor/class_settings.rs`).

use super::{ActiveGraphTab, BlueprintEditorState, BpSelection};
use egui::Color32;
use engine_core::actor_class::{BlueprintInterfaceDef, InterfaceMethodDef};
use engine_core::EngineContext;
use engine_scripting::{BlueprintComponentKind, BlueprintGraph, BlueprintNodeKind, CompileStatus};

/// Renders the UE5 Transform & Type-Specific Details Inspector for a selected `BlueprintComponent`.
pub(super) fn draw_component_details_panel(
    ui: &mut egui::Ui,
    graph: &mut BlueprintGraph,
    state: &mut BlueprintEditorState,
    cid: u64,
) {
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
                    if ui
                        .small_button("↺")
                        .on_hover_text("Reset Location")
                        .clicked()
                    {
                        loc = glam::Vec3::ZERO;
                    }
                });
                comp.location = loc.to_array();

                let mut rot = glam::Vec3::from_array(comp.rotation_deg);
                ui.horizontal(|ui| {
                    crate::ue5_panels::draw_ue5_vec3_row(ui, "Rotation°", &mut rot, 1.0);
                    if ui
                        .small_button("↺")
                        .on_hover_text("Reset Rotation")
                        .clicked()
                    {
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
                        ui.add(egui::Slider::new(&mut comp.fov_degrees, 20.0..=120.0).text("FOV°"));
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
                            egui::Slider::new(&mut comp.intensity, 0.0..=20.0).text("Intensity"),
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
                        ui.add(egui::Slider::new(&mut comp.radius, 0.1..=8.0).text("Radius"));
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
                        ui.add(egui::Slider::new(&mut comp.radius, 0.1..=3.0).text("Radius"));
                        ui.add(
                            egui::Slider::new(&mut comp.arm_length, 0.2..=3.0).text("Half Height"),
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
                        ui.add(egui::Slider::new(&mut comp.intensity, 0.0..=2.0).text("Volume"));
                        ui.add(
                            egui::Slider::new(&mut comp.radius, 0.5..=20.0).text("Audible Radius"),
                        );
                    });
            }
            BlueprintComponentKind::Arrow => {
                egui::CollapsingHeader::new("➔ Arrow Settings")
                    .default_open(true)
                    .show(ui, |ui| {
                        ui.add(egui::Slider::new(&mut comp.arm_length, 0.2..=4.0).text("Length"));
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
            BlueprintComponentKind::CustomBlueprintComponent => {
                egui::CollapsingHeader::new("🧩 Custom Blueprint Component")
                    .default_open(true)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.small("Classe Blueprint:");
                            ui.colored_label(Color32::from_rgb(234, 152, 68), egui::RichText::new(&comp.asset_path).strong());
                        });
                        ui.small(
                            egui::RichText::new("Componente riutilizzabile: esegue BeginPlay automaticamente in PIE insieme a questo Blueprint.")
                                .color(Color32::from_rgb(156, 166, 180)),
                        );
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
                        egui::RichText::new("🗑 Elimina Componente (Del)").color(Color32::WHITE),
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
        state.push_root_undo(graph);
        if graph.remove_component(cid) {
            state.selection = root_id
                .map(BpSelection::Component)
                .unwrap_or(BpSelection::ClassDefaults);
        }
    }
}

/// Renders the UE5 Class Settings panel (Parent Class Inheritance, Child Blueprints & BPI Interfaces).
pub(super) fn draw_class_settings_panel(
    ui: &mut egui::Ui,
    graph: &mut BlueprintGraph,
    state: &mut BlueprintEditorState,
    ctx: &EngineContext,
) {
    ui.strong(format!("⚙ Class Settings ({})", graph.name));
    ui.small("Gerarchia di ereditarietà e Interfacce BPI disaccoppiate (stile UE5).");
    ui.separator();

    egui::CollapsingHeader::new("🏛 Gerarchia Classe (Inheritance)")
        .default_open(true)
        .show(ui, |ui| {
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
                egui::RichText::new(chain.join("  →  ")).color(Color32::from_rgb(130, 205, 255)),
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
                match ctx
                    .classes
                    .write()
                    .reparent_class(&graph.name, &chosen_parent)
                {
                    Ok(()) => {
                        state.push_root_undo(graph);
                        graph.parent_class = chosen_parent.clone();
                        graph.compile_report.status = CompileStatus::Dirty;
                        ctx.logger.info(
                            "Blueprint",
                            format!("Reparented '{}' -> '{}'", graph.name, chosen_parent),
                        );
                    }
                    Err(e) => {
                        ctx.logger
                            .warn("Blueprint", format!("Reparent blocked: {}", e));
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
                            egui::RichText::new("+ Child BP")
                                .small()
                                .color(Color32::WHITE),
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
                            format!(
                                "✓ Creato Child Blueprint '{}' (Parent: {})",
                                cname, graph.name
                            ),
                        );
                        state.new_child_bp_name = format!("{}_Child2", graph.name);
                    }
                }
            });
        });

    ui.add_space(6.0);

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
                                egui::RichText::new(format!("🔌 {}", iname))
                                    .strong()
                                    .small(),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .small_button("✕")
                                        .on_hover_text("Rimuovi interfaccia")
                                        .clicked()
                                    {
                                        remove_iface = Some(iname.clone());
                                    }
                                },
                            );
                        });
                        if let Some(bpi) = reg_ifaces.get(iname) {
                            for m in &bpi.methods {
                                ui.horizontal(|ui| {
                                    ui.small(format!("  • {}", m.name));
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui
                                                .small_button("+ Event")
                                                .on_hover_text(
                                                    "Aggiungi evento ricevitore nell'EventGraph",
                                                )
                                                .clicked()
                                            {
                                                spawn_iface_ev =
                                                    Some((iname.clone(), m.name.clone()));
                                            }
                                        },
                                    );
                                });
                            }
                        }
                    });
                ui.add_space(2.0);
            }
            if let Some(rem) = remove_iface {
                state.push_root_undo(graph);
                graph.implemented_interfaces.retain(|i| i != &rem);
                ctx.classes.write().set_class_interfaces(
                    &graph.name,
                    &graph.parent_class,
                    &graph.implemented_interfaces,
                );
                graph.compile_report.status = CompileStatus::Dirty;
            }
            if let Some((iname, mname)) = spawn_iface_ev {
                state.push_root_undo(graph);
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
                            state.push_root_undo(graph);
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
                    ctx.classes
                        .write()
                        .register_interface(BlueprintInterfaceDef {
                            name: iname.clone(),
                            description: "Interfaccia Blueprint personalizzata.".into(),
                            methods: vec![InterfaceMethodDef::new(
                                mname,
                                "Messaggio interfaccia custom.",
                            )],
                        });
                    if !graph.implemented_interfaces.contains(&iname) {
                        graph.implemented_interfaces.push(iname.clone());
                        ctx.classes.write().set_class_interfaces(
                            &graph.name,
                            &graph.parent_class,
                            &graph.implemented_interfaces,
                        );
                    }
                    ctx.logger
                        .info("Blueprint", format!("✓ Registrata Interfaccia '{}'", iname));
                }
            }
        });
}
