//! UE5-Style Blueprint Editor Top Toolbar (`blueprint_editor/toolbar.rs`).
//! Matches Unreal Engine 5's Blueprint Toolbar: Save, Compile, Undo/Redo, Find, Class Settings,
//! Class Defaults, Simulate/Play, Debug Object selector, and right-aligned `Parent class:` link.

use super::{active_graph_mut, BlueprintEditorState, BpSelection};
use crate::blueprint_palette::pin_color;
use crate::theme;
use egui::{Color32, Rounding, Vec2};
use engine_core::EngineContext;
use engine_scripting::{BlueprintGraph, CompileStatus, NodeId};

pub(super) fn draw_bp_toolbar(
    ui: &mut egui::Ui,
    graph: &mut BlueprintGraph,
    state: &mut BlueprintEditorState,
    ctx: &EngineContext,
) {
    egui::Frame::none()
        .fill(Color32::from_rgb(24, 26, 31))
        .stroke(egui::Stroke::new(1.0_f32, Color32::from_rgb(42, 46, 54)))
        .inner_margin(egui::Margin::symmetric(8.0, 5.0))
        .rounding(Rounding::same(3.0))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                // Save & Load (saves directly into the active project's Content/Blueprints/ + Saved/blueprints.json!)
                if ui
                    .button("💾 Save")
                    .on_hover_text("Salva questo Blueprint e aggiorna i dati salvati del progetto")
                    .clicked()
                {
                    if let Ok(text) = serde_json::to_string_pretty(graph) {
                        let bp_dir = if !state.project_content_dir.as_os_str().is_empty() {
                            state.project_content_dir.join("Blueprints")
                        } else {
                            std::path::PathBuf::from("blueprints")
                        };
                        let _ = std::fs::create_dir_all(&bp_dir);
                        let path = bp_dir.join(format!("{}.bp.json", graph.name));
                        let _ = std::fs::write(&path, text);
                        ctx.logger.info("Blueprint", format!("Saved {}", path.display()));
                    }
                    state.save_requested = true;
                }
                if ui
                    .button("📂 Load")
                    .on_hover_text("Ricarica il Blueprint salvato da disco")
                    .clicked()
                {
                    let proj_path = state.project_content_dir.join("Blueprints").join(format!("{}.bp.json", graph.name));
                    let fallback = std::path::PathBuf::from(format!("blueprints/{}.bp.json", graph.name));
                    let path = if proj_path.exists() { proj_path } else { fallback };
                    if let Ok(text) = std::fs::read_to_string(&path) {
                        if let Ok(loaded) = serde_json::from_str::<BlueprintGraph>(&text) {
                            *graph = loaded;
                            state.clear_undo_history();
                            state.switch_graph_tab(super::ActiveGraphTab::EventGraph);
                            ctx.logger.info("Blueprint", format!("Loaded {}", path.display()));
                        }
                    }
                }

                ui.separator();

                // UE5 Compile Button (Green Check / Orange Dirty / Red Error)
                let (comp_txt, comp_col) = match graph.compile_report.status {
                    CompileStatus::UpToDate => ("✓ Compile", Color32::from_rgb(40, 142, 76)),
                    CompileStatus::Dirty => ("⚠ Compile", Color32::from_rgb(196, 134, 28)),
                    CompileStatus::Error => ("✕ Compile", Color32::from_rgb(184, 48, 48)),
                };
                if ui
                    .add(
                        egui::Button::new(egui::RichText::new(comp_txt).color(Color32::WHITE).strong())
                            .fill(comp_col),
                    )
                    .on_hover_text("Compila e valida nodi, pin, funzioni e interfacce del Blueprint")
                    .clicked()
                {
                    let rep = graph.compile();
                    ctx.logger.info("Blueprint", rep.messages.join(" | "));
                }

                // Undo / Redo
                let can_undo = state.can_undo();
                let can_redo = state.can_redo();
                if ui
                    .add_enabled(can_undo, egui::Button::new("↩"))
                    .on_hover_text("Annulla (Ctrl+Z)")
                    .clicked()
                {
                    state.undo_active(graph);
                }
                if ui
                    .add_enabled(can_redo, egui::Button::new("↪"))
                    .on_hover_text("Ripeti (Ctrl+Y)")
                    .clicked()
                {
                    state.redo_active(graph);
                }

                ui.separator();

                // UE5 Class Settings & Class Defaults buttons
                let cs_sel = state.selection == BpSelection::ClassSettings;
                if ui
                    .selectable_label(cs_sel, "⚙ Class Settings")
                    .on_hover_text("Gerarchia Parent Class, Child Blueprint e Interfacce BPI")
                    .clicked()
                {
                    state.selection = BpSelection::ClassSettings;
                }
                let cd_sel = state.selection == BpSelection::ClassDefaults;
                if ui
                    .selectable_label(cd_sel, "📋 Class Defaults")
                    .on_hover_text("Valori di default delle variabili del Blueprint")
                    .clicked()
                {
                    state.selection = BpSelection::ClassDefaults;
                }

                ui.separator();

                // UE5 Play / Simulate BeginPlay + Live Debugger + Profiler Heatmap + Sandbox Trust
                if ui
                    .add(
                        egui::Button::new(egui::RichText::new("▶ Play").color(Color32::WHITE).strong())
                            .fill(theme::UE5_PLAY_GREEN),
                    )
                    .on_hover_text("Compila ed esegue Event BeginPlay sul Blueprint")
                    .clicked()
                {
                    graph.compile();
                    graph.execute_event("BeginPlay", 0.016, ctx);
                }

                // Live Visual Debugger controls (Resume / Step Over / Toggle Breakpoint F9)
                if graph.debugger.paused_at.is_some() {
                    if ui
                        .add(
                            egui::Button::new(egui::RichText::new("▶ Resume").color(Color32::BLACK).strong())
                                .fill(Color32::from_rgb(245, 205, 65)),
                        )
                        .on_hover_text("Riprende l'esecuzione dal breakpoint")
                        .clicked()
                    {
                        graph.debugger.resume();
                    }
                    if ui
                        .small_button("⏭ Step")
                        .on_hover_text("Esegue il prossimo nodo singolo")
                        .clicked()
                    {
                        graph.debugger.step_over();
                    }
                }
                if let BpSelection::Node(sel_nid) = state.selection {
                    let has_bp = graph.debugger.breakpoints.contains(&sel_nid);
                    if ui
                        .selectable_label(has_bp, "🔴 BP (F9)")
                        .on_hover_text("Attiva/Disattiva Breakpoint sul nodo selezionato (F9)")
                        .clicked()
                    {
                        graph.debugger.toggle_breakpoint(sel_nid);
                    }
                }
                if ui
                    .selectable_label(graph.profiler.enabled, "🔥 Heatmap")
                    .on_hover_text("Mostra heatmap live per-nodo (chiamate e microsecondi)")
                    .clicked()
                {
                    graph.profiler.enabled = !graph.profiler.enabled;
                }
                if graph.profiler.enabled && graph.profiler.total_exec_steps > 0 && ui.small_button("↺").on_hover_text("Azzera statistiche profiler").clicked() {
                    graph.profiler.reset();
                }

                // Sandbox Trust Tier selector
                let trust_lbl = match graph.execution_budget.trust_level {
                    engine_scripting::sandbox::ScriptTrustLevel::EngineInternal => "🛡 Engine",
                    engine_scripting::sandbox::ScriptTrustLevel::ProjectAuthor => "🛡 Project",
                    engine_scripting::sandbox::ScriptTrustLevel::ModSandbox => "🛡 Mod",
                    engine_scripting::sandbox::ScriptTrustLevel::Untrusted => "🛡 Untrusted",
                };
                egui::ComboBox::from_id_salt("ue5_bp_sandbox_trust")
                    .selected_text(egui::RichText::new(trust_lbl).small())
                    .width(92.0)
                    .show_ui(ui, |ui| {
                        for (tier, lbl) in [
                            (engine_scripting::sandbox::ScriptTrustLevel::ProjectAuthor, "Project Author"),
                            (engine_scripting::sandbox::ScriptTrustLevel::ModSandbox, "Mod Sandbox"),
                            (engine_scripting::sandbox::ScriptTrustLevel::Untrusted, "Untrusted (Read-Only)"),
                            (engine_scripting::sandbox::ScriptTrustLevel::EngineInternal, "Engine Internal"),
                        ] {
                            if ui.selectable_label(graph.execution_budget.trust_level == tier, lbl).clicked() {
                                graph.execution_budget = engine_scripting::sandbox::ExecutionBudget::for_trust(tier);
                            }
                        }
                    });
                if !graph.profiler.violations.is_empty() {
                    ui.colored_label(
                        Color32::from_rgb(255, 105, 105),
                        format!("⚠ {} Sandbox", graph.profiler.violations.len()),
                    );
                }
                let is_ds_tab = state.active_tab == super::ActiveGraphTab::DragonScript;
                if ui
                    .selectable_label(is_ds_tab, "❖ DragonScript")
                    .on_hover_text("Passa alla tab DragonScript IDE con syntax highlighting e IntelliSense")
                    .clicked()
                {
                    if is_ds_tab {
                        state.switch_graph_tab(super::ActiveGraphTab::EventGraph);
                    } else {
                        if state.dragonscript_code.trim().is_empty() {
                            state.dragonscript_code = graph.export_to_dragonscript();
                        }
                        state.switch_graph_tab(super::ActiveGraphTab::DragonScript);
                    }
                }
                ui.menu_button("📦 100-BP Pack", |ui| {
                    ui.set_min_width(240.0);
                    ui.add(egui::TextEdit::singleline(&mut state.pack_search).hint_text("Cerca nei 100 Blueprint..."));
                    ui.separator();
                    let pack_dir = {
                        let rel = std::path::Path::new("content").join("official").join("blueprints");
                        let mut found = rel.clone();
                        if !found.join("manifest.json").is_file() {
                            if let Ok(cwd) = std::env::current_dir() {
                                for anc in cwd.ancestors() {
                                    let cand = anc.join(&rel);
                                    if cand.join("manifest.json").is_file() {
                                        found = cand;
                                        break;
                                    }
                                }
                            }
                        }
                        if !found.join("manifest.json").is_file() {
                            if let Ok(exe) = std::env::current_exe() {
                                if let Some(dir) = exe.parent() {
                                    for anc in dir.ancestors() {
                                        let cand = anc.join(&rel);
                                        if cand.join("manifest.json").is_file() {
                                            found = cand;
                                            break;
                                        }
                                    }
                                }
                            }
                        }
                        if !found.join("manifest.json").is_file() {
                            let fb = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                                .join("..")
                                .join("..")
                                .join(&rel);
                            if fb.join("manifest.json").is_file() {
                                found = fb;
                            }
                        }
                        found
                    };
                    let manifest_path = pack_dir.join("manifest.json");
                    if let Ok(raw) = std::fs::read_to_string(&manifest_path) {
                        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
                            if let Some(entries) = val.get("entries").and_then(|e| e.as_array()) {
                                let q = state.pack_search.to_lowercase();
                                egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                                    for item in entries {
                                        let id = item.get("id").and_then(|v| v.as_str()).unwrap_or_default();
                                        let cat = item.get("category").and_then(|v| v.as_str()).unwrap_or_default();
                                        let file = item.get("file").and_then(|v| v.as_str()).unwrap_or_default();
                                        if !q.is_empty()
                                            && !id.to_lowercase().contains(&q)
                                            && !cat.to_lowercase().contains(&q)
                                        {
                                            continue;
                                        }
                                        if ui.button(format!("{id} [{cat}]")).clicked() {
                                            if let Ok(txt) = std::fs::read_to_string(pack_dir.join(file)) {
                                                if let Ok(loaded) = serde_json::from_str::<BlueprintGraph>(&txt) {
                                                    state.push_root_undo(graph);
                                                    *graph = loaded;
                                                    state.dragonscript_code = graph.export_to_dragonscript();
                                                    state.switch_graph_tab(super::ActiveGraphTab::EventGraph);
                                                    ctx.logger.info("Blueprint", format!("Loaded Official Pack Blueprint '{id}'"));
                                                }
                                            }
                                            ui.close_menu();
                                        }
                                    }
                                });
                            }
                        }
                    } else {
                        ui.small("Pack non trovato (esegui engine-cli bp-pack-generate).");
                    }
                });

                let debug_lbl = state
                    .debug_object
                    .as_deref()
                    .unwrap_or("No debug object selected");
                egui::ComboBox::from_id_salt("ue5_bp_debug_object")
                    .selected_text(egui::RichText::new(debug_lbl).small())
                    .width(145.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut state.debug_object, None, "No debug object selected");
                        let world_names: Vec<String> = ctx
                            .world
                            .read()
                            .entities
                            .values()
                            .filter(|e| e.class_name == graph.name || e.name.contains(&graph.name))
                            .map(|e| e.name.clone())
                            .collect();
                        for ename in world_names {
                            ui.selectable_value(&mut state.debug_object, Some(ename.clone()), ename);
                        }
                    });

                ui.separator();

                // Compact Find Node box
                ui.add_sized(
                    [110.0, 20.0],
                    egui::TextEdit::singleline(&mut state.find_query).hint_text("🔎 Find node..."),
                );
                if !state.find_query.trim().is_empty() && ui.small_button("Go").clicked() {
                    let q = state.find_query.trim().to_lowercase();
                    let active = active_graph_mut(graph, &state.active_tab);
                    if let Some((nid, pos)) = active
                        .nodes
                        .iter()
                        .find(|(_, n)| n.title.to_lowercase().contains(&q))
                        .map(|(&id, n)| (id, n.position))
                    {
                        state.selection = BpSelection::Node(nid);
                        state.pan_offset = Vec2::new(-pos[0] * state.zoom + 160.0, -pos[1] * state.zoom + 120.0);
                    }
                }

                // Graph quick tools (only when on a Graph tab)
                if state.active_tab != super::ActiveGraphTab::Viewport
                    && state.active_tab != super::ActiveGraphTab::DragonScript
                {
                    if ui
                        .small_button("+ Comment")
                        .on_hover_text("Aggiungi Comment Box (Tasto: C)")
                        .clicked()
                    {
                        let sel_pos = match state.selection {
                            BpSelection::Node(nid) => active_graph_mut(graph, &state.active_tab)
                                .nodes
                                .get(&nid)
                                .map(|n| n.position),
                            _ => None,
                        };
                        let active = active_graph_mut(graph, &state.active_tab);
                        state.push_active_undo(active);
                        let (pos, sz) = if let Some(p) = sel_pos {
                            ([p[0] - 24.0, p[1] - 42.0], [260.0, 150.0])
                        } else {
                            (
                                [
                                    60.0 - state.pan_offset.x / state.zoom,
                                    30.0 - state.pan_offset.y / state.zoom,
                                ],
                                [320.0, 170.0],
                            )
                        };
                        active.add_comment("Comment Block", pos, sz, [45, 95, 160]);
                        if let Some(last) = active.comments.last() {
                            state.selection = BpSelection::Comment(last.id);
                        }
                    }
                    ui.checkbox(&mut state.snap_to_grid, "Snap");
                    ui.checkbox(&mut state.show_minimap, "Map");
                    if ui.small_button("Auto").on_hover_text("Ordina automaticamente i nodi").clicked() {
                        let active = active_graph_mut(graph, &state.active_tab);
                        if !active.nodes.is_empty() {
                            state.push_active_undo(active);
                        }
                        let mut ids: Vec<NodeId> = active.nodes.keys().copied().collect();
                        ids.sort_unstable();
                        for (idx, nid) in ids.into_iter().enumerate() {
                            if let Some(n) = active.nodes.get_mut(&nid) {
                                let col = (idx % 4) as f32;
                                let row = (idx / 4) as f32;
                                n.position = [48.0 + col * 270.0, 56.0 + row * 155.0];
                            }
                        }
                        state.pan_offset = Vec2::ZERO;
                    }
                    if ui
                        .small_button(format!("{}%", (state.zoom * 100.0) as i32))
                        .on_hover_text("Reset Zoom & Pan")
                        .clicked()
                    {
                        state.zoom = 1.0;
                        state.pan_offset = Vec2::ZERO;
                    }
                }

                // Right-aligned UE5 `Parent class: <Parent>` link (matches Image 3!)
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new(&graph.parent_class)
                                    .small()
                                    .strong()
                                    .color(Color32::from_rgb(78, 168, 255)),
                            )
                            .frame(false),
                        )
                        .on_hover_text("Clicca per aprire Class Settings e gestire la gerarchia")
                        .clicked()
                    {
                        state.selection = BpSelection::ClassSettings;
                    }
                    ui.small(
                        egui::RichText::new("Parent class:")
                            .color(Color32::from_rgb(155, 164, 178)),
                    );

                    if let Some(ref dp) = state.dragging_pin {
                        ui.separator();
                        ui.colored_label(
                            pin_color(dp.pin_type),
                            format!("Dragging [{}]", dp.pin_name),
                        );
                    }
                });
            });
        });
}
