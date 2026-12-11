//! Unreal Engine 5-style "Pick Parent Class" Modal Dialog.
//!
//! Triggered by clicking `+ Add` -> `Blueprint Class...` in the Content Browser or Toolbar.
//! Displays:
//! 1. COMMON CLASSES (Actor, Pawn, Character, PlayerController, GameModeBase, ActorComponent, SceneComponent)
//! 2. ALL CLASSES (expandable hierarchical inheritance tree starting from Object, including custom user classes)
//! 3. Live search, inheritance chain preview, custom class naming, auto Blueprint Graph creation, and optional Level spawn.

use crate::theme;
use egui::{Color32, Pos2, Rect, Rounding, Sense, Stroke, Ui, Vec2};
use engine_core::actor_class::ClassDef;
use engine_core::EngineContext;
use engine_scripting::{BlueprintGraph, BlueprintLibrary};
use glam::Vec3;
use serde_json::json;

/// Persistent UI state for the UE5 Pick Parent Class dialog.
pub struct ClassPickerState {
    pub open: bool,
    pub selected_parent: String,
    pub new_class_name: String,
    pub new_class_desc: String,
    pub search_query: String,
    pub show_all_classes: bool,
    pub attach_blueprint: bool,
    pub spawn_in_level: bool,
    pub error_message: Option<String>,
    pub confirm_cancel: bool,
}

impl Default for ClassPickerState {
    fn default() -> Self {
        Self {
            open: false,
            selected_parent: "Actor".into(),
            new_class_name: "BP_MyActor".into(),
            new_class_desc: "Custom Actor subclass".into(),
            search_query: String::new(),
            show_all_classes: false,
            attach_blueprint: true,
            spawn_in_level: true,
            error_message: None,
            confirm_cancel: false,
        }
    }
}

impl ClassPickerState {
    /// Opens the modal pre-selected on `default_parent` (e.g. `"Actor"` or `"Character"`).
    pub fn open_with_parent(&mut self, parent: &str, existing_count: usize) {
        self.open = true;
        self.confirm_cancel = false;
        self.selected_parent = parent.to_string();
        self.new_class_name = format!("BP_{}_{}", parent, existing_count + 1);
        self.new_class_desc = format!("Custom subclass inheriting from {}", parent);
        self.error_message = None;
    }
}

/// Outcome returned when the user confirms class creation.
pub struct CreatedClassResult {
    pub blueprint_created: Option<String>,
    pub spawned_entity_id: Option<engine_core::world::EntityId>,
}

/// Draws the UE5 "Pick Parent Class" modal window if `state.open` is true.
/// Returns `Some(CreatedClassResult)` when a new class is created.
pub fn draw_pick_parent_class_modal(
    ui_ctx: &egui::Context,
    state: &mut ClassPickerState,
    ctx: &EngineContext,
    blueprints: &parking_lot::RwLock<BlueprintLibrary>,
) -> Option<CreatedClassResult> {
    let (t, frame) =
        crate::ue5_panels::animate_window_open(ui_ctx, "pick_parent_class", state.open);
    if !state.open {
        return None;
    }

    let mut result: Option<CreatedClassResult> = None;
    let mut should_close = false;
    let mut create_now = false;

    let mut open_flag = state.open;
    let slide_y = (1.0 - t) * 16.0;
    egui::Window::new("Pick Parent Class")
        .frame(frame)
        .open(&mut open_flag)
        .default_size([640.0, 520.0])
        .min_size([520.0, 400.0])
        .collapsible(false)
        .resizable(true)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, slide_y])
        .show(ui_ctx, |ui| {
            ui.multiply_opacity(t);
            ui.horizontal(|ui| {
                ui.colored_label(
                    theme::UE5_ACCENT,
                    egui::RichText::new("Pick Parent Class").strong().size(15.0),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.small("Inherits Properties, Components & Lifecycle");
                });
            });
            ui.separator();

            // Search bar (filters All Classes automatically and expands tree when typing)
            ui.horizontal(|ui| {
                ui.small("Search:");
                let resp = ui.add_sized(
                    [ui.available_width() - 70.0, 22.0],
                    egui::TextEdit::singleline(&mut state.search_query).hint_text(
                        "Search all classes (Actor, Character, Pawn, Controller, Custom...)",
                    ),
                );
                if resp.changed() && !state.search_query.is_empty() {
                    state.show_all_classes = true;
                }
                if ui.small_button("Clear").clicked() {
                    state.search_query.clear();
                }
            });
            ui.add_space(6.0);

            // Scrollable body: COMMON CLASSES + ALL CLASSES
            let body_h = (ui.available_height() - 132.0).max(180.0);
            egui::ScrollArea::vertical()
                .max_height(body_h)
                .id_salt("pick_parent_class_scroll")
                .show(ui, |ui| {
                    let q = state.search_query.trim().to_lowercase();

                    // Section 1: COMMON CLASSES (Unreal Engine 5 style big cards)
                    if q.is_empty() {
                        ui.small("COMMON CLASSES");
                        ui.add_space(3.0);

                        let commons: Vec<ClassDef> = {
                            let reg = ctx.classes.read();
                            reg.common_classes().into_iter().cloned().collect()
                        };

                        let avail_w = ui.available_width();
                        let card_w = ((avail_w - 10.0) * 0.5).max(220.0);

                        egui::Grid::new("ue5_common_classes_grid")
                            .num_columns(2)
                            .spacing([8.0, 6.0])
                            .show(ui, |ui| {
                                for (idx, cdef) in commons.iter().enumerate() {
                                    let selected = state.selected_parent == cdef.name;
                                    let (clicked, double_clicked) =
                                        draw_common_class_card(ui, cdef, selected, card_w);
                                    if clicked {
                                        let count = ctx.classes.read().classes.len();
                                        state.selected_parent = cdef.name.clone();
                                        state.new_class_name =
                                            format!("BP_{}_{}", cdef.name, count + 1);
                                        state.new_class_desc =
                                            format!("Custom subclass of {}", cdef.name);
                                        state.spawn_in_level = cdef.placeable;
                                    }
                                    if double_clicked {
                                        create_now = true;
                                    }
                                    if idx % 2 == 1 {
                                        ui.end_row();
                                    }
                                }
                            });

                        ui.add_space(10.0);
                    }

                    // Section 2: ALL CLASSES (Hierarchical Tree starting from Object)
                    let header_text = if q.is_empty() {
                        "ALL CLASSES (Inheritance Tree — Object > Actor > Pawn > Character...)"
                    } else {
                        "MATCHING CLASSES"
                    };
                    egui::CollapsingHeader::new(header_text)
                        .default_open(state.show_all_classes || !q.is_empty())
                        .open(if !q.is_empty() { Some(true) } else { None })
                        .show(ui, |ui| {
                            let reg = ctx.classes.read();
                            if q.is_empty() {
                                draw_class_tree_recursive(
                                    ui,
                                    &reg,
                                    None,
                                    &mut state.selected_parent,
                                    &mut state.new_class_name,
                                    &mut state.spawn_in_level,
                                    &mut create_now,
                                );
                            } else {
                                for cdef in reg.classes.values() {
                                    if cdef.name.to_lowercase().contains(&q)
                                        || cdef.description.to_lowercase().contains(&q)
                                    {
                                        let selected = state.selected_parent == cdef.name;
                                        let label = format!(
                                            "[{}] {}  ({})",
                                            cdef.icon,
                                            cdef.name,
                                            cdef.parent.as_deref().unwrap_or("Root")
                                        );
                                        let resp = ui.selectable_label(selected, label);
                                        if resp.clicked() {
                                            state.selected_parent = cdef.name.clone();
                                            state.new_class_name = format!(
                                                "BP_{}_{}",
                                                cdef.name,
                                                reg.classes.len() + 1
                                            );
                                            state.spawn_in_level = cdef.placeable;
                                        }
                                        if resp.double_clicked() {
                                            create_now = true;
                                        }
                                    }
                                }
                            }
                        });
                });

            ui.separator();

            // Inheritance preview bar
            let chain = ctx.classes.read().inheritance_chain(&state.selected_parent);
            let chain_str = chain.join(" -> ");
            let comps = ctx
                .classes
                .read()
                .resolved_components(&state.selected_parent);
            ui.horizontal(|ui| {
                ui.small("Parent:");
                ui.colored_label(
                    theme::UE5_ACCENT,
                    egui::RichText::new(&state.selected_parent).strong(),
                );
                ui.small(format!("({})", chain_str));
            });
            if !comps.is_empty() {
                ui.small(format!("Inherited Components: {}", comps.join(", ")));
            }

            let parent_placeable = ctx
                .classes
                .read()
                .get(&state.selected_parent)
                .map(|c| c.placeable)
                .unwrap_or(false);
            if !parent_placeable {
                state.spawn_in_level = false;
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label("Class Name:");
                ui.add_sized(
                    [200.0, 22.0],
                    egui::TextEdit::singleline(&mut state.new_class_name),
                );
                ui.checkbox(&mut state.attach_blueprint, "Blueprint Graph");
                if parent_placeable {
                    ui.checkbox(&mut state.spawn_in_level, "Spawn in Level");
                } else {
                    ui.colored_label(Color32::from_gray(150), "📁 Solo Content Browser");
                }
            });

            if let Some(err) = &state.error_message {
                ui.colored_label(Color32::from_rgb(240, 95, 95), err);
            }

            ui.add_space(6.0);
            if state.confirm_cancel {
                ui.colored_label(
                    Color32::from_rgb(245, 196, 112),
                    format!(
                        "⚠ Vuoi annullare la creazione della Blueprint Class '{}'?",
                        state.new_class_name
                    ),
                );
                ui.small("Nessuna classe o Blueprint verrà creato.");
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(
                            egui::Button::new("✓ Sì, annulla creazione")
                                .fill(Color32::from_rgb(178, 52, 52)),
                        )
                        .clicked()
                    {
                        state.confirm_cancel = false;
                        should_close = true;
                    }
                    if ui.button("← No, continua").clicked() {
                        state.confirm_cancel = false;
                    }
                });
            } else {
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let create_btn =
                            egui::Button::new("  Create Class  ").fill(theme::UE5_ADD_GREEN);
                        if ui.add(create_btn).clicked() {
                            create_now = true;
                        }
                        if ui.button("✕ Annulla").clicked() {
                            state.confirm_cancel = true;
                        }
                    });
                });
            }
        });

    if !open_flag {
        should_close = true;
    }

    if create_now {
        let cname = state.new_class_name.trim().to_string();
        let parent = state.selected_parent.clone();
        let desc = state.new_class_desc.clone();
        let res = ctx.classes.write().create_subclass(
            &cname,
            &parent,
            &desc,
            "Blueprints",
            state.attach_blueprint,
        );

        match res {
            Ok(cdef) => {
                // 1. Auto-create Blueprint graph if requested
                let bp_created = if state.attach_blueprint {
                    let graph = BlueprintGraph::new(&cname);
                    blueprints.write().insert(graph);
                    Some(cname.clone())
                } else {
                    None
                };

                // 2. Spawn instance into World if requested and placeable
                let spawned_id = if state.spawn_in_level && cdef.placeable {
                    let count = ctx.world.read().entities.len();
                    let pos = Vec3::new((count as f32 % 4.0) * 1.6 - 2.0, 1.5, 2.0);
                    let inst_name = format!("{}_Inst", cname);
                    if let Ok(ent) = ctx
                        .classes
                        .read()
                        .instantiate_entity(&cname, inst_name, pos)
                    {
                        ctx.undo.write().push_snapshot(&ctx.world.read());
                        let id = ctx.world.write().spawn(ent);
                        Some(id)
                    } else {
                        None
                    }
                } else {
                    None
                };

                // 3. Fire decoupled Hook & log
                ctx.hooks.do_action(
                    "class.created",
                    "class_picker",
                    &json!({
                        "class": cname,
                        "parent": parent,
                        "placeable": cdef.placeable,
                        "blueprint": state.attach_blueprint,
                    }),
                );
                ctx.logger.info(
                    "ClassSystem",
                    format!(
                        "Created class '{}' (parent: '{}', placeable: {})",
                        cname, parent, cdef.placeable
                    ),
                );

                result = Some(CreatedClassResult {
                    blueprint_created: bp_created,
                    spawned_entity_id: spawned_id,
                });
                should_close = true;
            }
            Err(e) => {
                state.error_message = Some(format!("{}", e));
            }
        }
    }

    if should_close {
        state.open = false;
    }

    result
}

fn draw_common_class_card(
    ui: &mut Ui,
    cdef: &ClassDef,
    selected: bool,
    width: f32,
) -> (bool, bool) {
    let desired = Vec2::new(width, 54.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());
    let bg = if selected {
        Color32::from_rgb(30, 68, 112)
    } else if resp.hovered() {
        Color32::from_rgb(48, 52, 60)
    } else {
        theme::UE5_HEADER
    };
    let border = if selected {
        theme::UE5_ACCENT
    } else {
        theme::UE5_BORDER
    };

    let p = ui.painter();
    p.rect_filled(rect, Rounding::same(4.0), bg);
    p.rect_stroke(rect, Rounding::same(4.0), Stroke::new(1.0_f32, border));

    // Left distinctive UE5 Blueprint Class Vector Icon
    let badge_col = crate::ue5_panels::blueprint_class_accent(&cdef.name);
    let icon_rect = Rect::from_min_size(rect.min + Vec2::new(8.0, 9.0), Vec2::new(36.0, 36.0));
    crate::ue5_panels::paint_blueprint_class_icon(p, icon_rect, &cdef.name, badge_col);

    // Title + parent pill
    let text_x = icon_rect.right() + 10.0;
    p.text(
        Pos2::new(text_x, rect.top() + 15.0),
        egui::Align2::LEFT_CENTER,
        &cdef.name,
        egui::FontId::proportional(13.0),
        Color32::WHITE,
    );
    if let Some(par) = &cdef.parent {
        p.text(
            Pos2::new(rect.right() - 8.0, rect.top() + 15.0),
            egui::Align2::RIGHT_CENTER,
            format!(": {}", par),
            egui::FontId::proportional(10.0),
            Color32::from_rgb(150, 175, 210),
        );
    }

    // Truncated 1-line description
    let max_chars = ((width - 66.0) / 5.8).max(20.0) as usize;
    let desc = if cdef.description.len() > max_chars {
        format!("{}...", &cdef.description[..max_chars.saturating_sub(3)])
    } else {
        cdef.description.clone()
    };
    p.text(
        Pos2::new(text_x, rect.top() + 36.0),
        egui::Align2::LEFT_CENTER,
        desc,
        egui::FontId::proportional(10.5),
        Color32::from_rgb(175, 180, 190),
    );

    (resp.clicked(), resp.double_clicked())
}

fn draw_class_tree_recursive(
    ui: &mut Ui,
    reg: &engine_core::actor_class::ClassRegistry,
    parent: Option<&str>,
    selected_parent: &mut String,
    new_class_name: &mut String,
    spawn_in_level: &mut bool,
    create_now: &mut bool,
) {
    let children = reg.children_of(parent);
    for child in children {
        let sub_children = reg.children_of(Some(&child.name));
        let is_selected = *selected_parent == child.name;

        if sub_children.is_empty() {
            ui.horizontal(|ui| {
                ui.add_space(16.0);
                let (ir, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                let accent = crate::ue5_panels::blueprint_class_accent(&child.name);
                crate::ue5_panels::paint_blueprint_class_icon(
                    ui.painter(),
                    ir,
                    &child.name,
                    accent,
                );
                let resp = ui.selectable_label(is_selected, &child.name);
                if resp.clicked() {
                    *selected_parent = child.name.clone();
                    *new_class_name = format!("BP_{}_{}", child.name, reg.classes.len() + 1);
                    *spawn_in_level = child.placeable;
                }
                if resp.double_clicked() {
                    *create_now = true;
                }
            });
        } else {
            let id = ui.make_persistent_id(format!("cls_tree_{}", child.name));
            egui::collapsing_header::CollapsingState::load_with_default_open(
                ui.ctx(),
                id,
                matches!(child.name.as_str(), "Object" | "Actor" | "Pawn"),
            )
            .show_header(ui, |ui| {
                let (ir, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                let accent = crate::ue5_panels::blueprint_class_accent(&child.name);
                crate::ue5_panels::paint_blueprint_class_icon(
                    ui.painter(),
                    ir,
                    &child.name,
                    accent,
                );
                let resp = ui.selectable_label(is_selected, &child.name);
                if resp.clicked() {
                    *selected_parent = child.name.clone();
                    *new_class_name = format!("BP_{}_{}", child.name, reg.classes.len() + 1);
                    *spawn_in_level = child.placeable;
                }
                if resp.double_clicked() {
                    *create_now = true;
                }
            })
            .body(|ui| {
                draw_class_tree_recursive(
                    ui,
                    reg,
                    Some(&child.name),
                    selected_parent,
                    new_class_name,
                    spawn_in_level,
                    create_now,
                );
            });
        }
    }
}
