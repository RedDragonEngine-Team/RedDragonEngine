//! Blueprint Editor Right Details Inspector (Node Properties, Variables, Functions, Macros & Defaults).
//! Component Details & Class Settings (Hierarchy + BPI Interfaces) live in `class_settings.rs`.

use super::{active_graph_mut, class_settings, type_picker, BlueprintEditorState, BpSelection};
use crate::blueprint_palette::{pin_color, pin_short_badge};
use egui::Color32;
use engine_core::EngineContext;
use engine_scripting::{BlueprintGraph, BlueprintNodeKind, BlueprintVariable, PinType};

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
                    type_picker::draw_ue5_default_value_editor(ui, vd, ctx);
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
                ui.horizontal(|ui| {
                    ui.small("Variable Type:");
                    if type_picker::draw_ue5_type_picker(
                        ui,
                        format!("var_type_picker_{}", vname),
                        &mut vd.var_type,
                        &mut vd.subtype,
                        ctx,
                    ) {
                        vd.default_value = BlueprintVariable::default_value_for(vd.var_type);
                    }
                });
                ui.horizontal(|ui| {
                    ui.small("Default:");
                    type_picker::draw_ue5_default_value_editor(ui, vd, ctx);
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
                        .width(46.0)
                        .show_ui(ui, |ui| {
                            for &pt in PinType::core_types().iter().chain(PinType::reference_types()) {
                                ui.selectable_value(&mut state.new_param_type, pt, pt.ue5_name());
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
                edit_node_kind_properties(ui, &mut node.kind);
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

fn edit_node_kind_properties(ui: &mut egui::Ui, kind: &mut BlueprintNodeKind) {
    match kind {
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
            ui.small("Level Name (.scene.json):");
            ui.text_edit_singleline(level_name);
        }
        BlueprintNodeKind::OpenLevelTravel { level_name, player_start_tag, fade_s } => {
            ui.small("Level Name (.scene.json):");
            ui.text_edit_singleline(level_name);
            ui.small("PlayerStart Tag:");
            ui.text_edit_singleline(player_start_tag);
            ui.add(egui::DragValue::new(fade_s).speed(0.05).range(0.0..=5.0).prefix("Fade (s): "));
        }
        BlueprintNodeKind::LoadStreamLevel { level_name, make_visible } => {
            ui.small("Sub-Level Name:");
            ui.text_edit_singleline(level_name);
            ui.checkbox(make_visible, "Make Visible After Load");
        }
        BlueprintNodeKind::UnloadStreamLevel { level_name } => {
            ui.small("Sub-Level Name:");
            ui.text_edit_singleline(level_name);
        }
        BlueprintNodeKind::GetGameInstanceVar { key } => {
            ui.small("GameInstance Key:");
            ui.text_edit_singleline(key);
        }
        BlueprintNodeKind::SetGameInstanceVar { key, value } => {
            ui.small("GameInstance Key:");
            ui.text_edit_singleline(key);
            ui.small("Value (JSON or String):");
            ui.text_edit_singleline(value);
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
}

fn edit_vec3_inline(ui: &mut egui::Ui, label: &str, v: &mut [f32; 3]) {
    ui.small(label);
    ui.horizontal(|ui| {
        ui.add(egui::DragValue::new(&mut v[0]).speed(0.1).prefix("X:"));
        ui.add(egui::DragValue::new(&mut v[1]).speed(0.1).prefix("Y:"));
        ui.add(egui::DragValue::new(&mut v[2]).speed(0.1).prefix("Z:"));
    });
}
