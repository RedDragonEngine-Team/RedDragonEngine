//! Professional Editor Tools: Command Palette (`Ctrl+P`), Global Search, Multi-Selection & Batch Ops,
//! Simulate In Editor (SIE), Customizable Shortcuts, Crash Recovery & Asset Governance Inspector (`pro_editor_tools.rs`) — Mandate §1, §5.

use egui::Color32;
use engine_core::asset_governance::{AssetCatalog, AssetHotReloadWatcher};
use engine_core::world::{EntityId, World};
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EditorKeymap {
    pub bindings: BTreeMap<String, String>,
}

impl Default for EditorKeymap {
    fn default() -> Self {
        let mut bindings = BTreeMap::new();
        bindings.insert("command_palette".into(), "Ctrl+P".into());
        bindings.insert("save_project".into(), "Ctrl+S".into());
        bindings.insert("undo".into(), "Ctrl+Z".into());
        bindings.insert("redo".into(), "Ctrl+Y".into());
        bindings.insert("duplicate".into(), "Ctrl+D".into());
        bindings.insert("character_debugger".into(), "F8".into());
        bindings.insert("toggle_sie".into(), "Alt+S".into());
        Self { bindings }
    }
}

#[derive(Debug, Clone)]
pub enum PaletteAction {
    SelectEntity(EntityId),
    ToggleUnifiedGraph,
    ToggleProfiler,
    ToggleCharacterDebugger,
    ToggleSimulateInEditor,
    SaveProject,
    RunAssetAudit,
}

pub struct ProEditorToolsState {
    // --- Multi-Selection & Batch Operations (§5) ---
    pub selected_entities: HashSet<EntityId>,
    pub batch_offset: [f32; 3],
    pub batch_material: String,
    pub batch_tag: String,

    // --- Global Search & Command Palette (§5) ---
    pub show_command_palette: bool,
    pub palette_query: String,

    // --- Simulate In Editor (SIE) (§5) ---
    pub simulate_in_editor: bool,

    // --- Crash Recovery (§5) ---
    pub pending_autosave_recovery: Option<PathBuf>,

    // --- Asset Governance & Hot Reload (§1) ---
    pub show_asset_governance: bool,
    pub hot_reload_watcher: AssetHotReloadWatcher,
    pub last_audit_summary: String,
    pub rename_from: String,
    pub rename_to: String,

    // --- Customizable Keymap (§5) ---
    pub show_keymap_window: bool,
    pub keymap: EditorKeymap,
}

impl Default for ProEditorToolsState {
    fn default() -> Self {
        Self {
            selected_entities: HashSet::new(),
            batch_offset: [0.0, 0.0, 0.0],
            batch_material: String::new(),
            batch_tag: String::new(),
            show_command_palette: false,
            palette_query: String::new(),
            simulate_in_editor: false,
            pending_autosave_recovery: None,
            show_asset_governance: false,
            hot_reload_watcher: AssetHotReloadWatcher::default(),
            last_audit_summary: String::new(),
            rename_from: String::new(),
            rename_to: String::new(),
            show_keymap_window: false,
            keymap: EditorKeymap::default(),
        }
    }
}

impl ProEditorToolsState {
    pub fn sync_single_selection(&mut self, primary: Option<EntityId>) {
        self.selected_entities.clear();
        if let Some(id) = primary {
            self.selected_entities.insert(id);
        }
    }

    pub fn toggle_multi_selection(&mut self, id: EntityId, primary: &mut Option<EntityId>) {
        if self.selected_entities.contains(&id) {
            self.selected_entities.remove(&id);
            if *primary == Some(id) {
                *primary = self.selected_entities.iter().next().copied();
            }
        } else {
            self.selected_entities.insert(id);
            *primary = Some(id);
        }
    }

    /// Draws the `Ctrl+P` Command Palette & Global Search modal across Entities, Assets & Commands (§5).
    pub fn draw_command_palette(
        &mut self,
        ctx: &egui::Context,
        world: &World,
        catalog: &AssetCatalog,
    ) -> Option<PaletteAction> {
        if !self.show_command_palette {
            return None;
        }
        let mut chosen = None;
        let mut open = self.show_command_palette;
        egui::Window::new("Command Palette & Global Search [Ctrl+P]")
            .open(&mut open)
            .anchor(egui::Align2::CENTER_TOP, [0.0, 72.0])
            .default_size([520.0, 360.0])
            .resizable(false)
            .show(ctx, |ui| {
                let edit = ui.add(
                    egui::TextEdit::singleline(&mut self.palette_query)
                        .hint_text("Cerca entità, asset (/Game/...), comandi (Profiler, Graph, SIE, Save)...")
                        .desired_width(f32::INFINITY),
                );
                edit.request_focus();
                ui.separator();

                let q = self.palette_query.trim().to_lowercase();
                egui::ScrollArea::vertical().max_height(280.0).show(ui, |ui| {
                    let cmds = [
                        ("Cmd: Save Project [Ctrl+S]", PaletteAction::SaveProject),
                        ("Cmd: Toggle Simulate In Editor (SIE)", PaletteAction::ToggleSimulateInEditor),
                        ("Cmd: Open Unified Multi-Domain Graph Studio", PaletteAction::ToggleUnifiedGraph),
                        ("Cmd: Open Multi-Subsystem Profiler & Diagnostics", PaletteAction::ToggleProfiler),
                        ("Cmd: Open Character & Locomotion 3D Debugger [F8]", PaletteAction::ToggleCharacterDebugger),
                        ("Cmd: Run Asset Registry & Duplicate/Broken Ref Audit", PaletteAction::RunAssetAudit),
                    ];
                    for (label, act) in cmds {
                        if q.is_empty() || label.to_lowercase().contains(&q) {
                            if ui.selectable_label(false, label).clicked() {
                                chosen = Some(act);
                                self.show_command_palette = false;
                            }
                        }
                    }
                    ui.separator();
                    let mut shown_ent = 0usize;
                    for ent in world.entities.values() {
                        if !q.is_empty() && !ent.name.to_lowercase().contains(&q) && !ent.class_name.to_lowercase().contains(&q) {
                            continue;
                        }
                        if ui
                            .selectable_label(false, format!("Entity: {} [{}]", ent.name, ent.class_name))
                            .clicked()
                        {
                            chosen = Some(PaletteAction::SelectEntity(ent.id));
                            self.show_command_palette = false;
                        }
                        shown_ent += 1;
                        if shown_ent >= 20 {
                            break;
                        }
                    }
                    let mut shown_assets = 0usize;
                    for rec in catalog.records_iter() {
                        if !q.is_empty() && !rec.logical_path.to_lowercase().contains(&q) {
                            continue;
                        }
                        ui.colored_label(
                            Color32::from_rgb(138, 198, 246),
                            format!("Asset ({}): {}", rec.asset_type.as_str(), rec.logical_path),
                        );
                        shown_assets += 1;
                        if shown_assets >= 15 {
                            break;
                        }
                    }
                });
            });
        self.show_command_palette = open;
        chosen
    }

    /// Draws the Asset Registry, Redirector, Duplicate & Missing Reference Inspector (`§1`).
    pub fn draw_asset_governance_window(
        &mut self,
        ctx: &egui::Context,
        catalog: &mut AssetCatalog,
        world: &mut World,
        materials: &mut engine_core::material::MaterialLibrary,
        project_root: &std::path::Path,
    ) {
        if !self.show_asset_governance {
            return;
        }
        let mut open = self.show_asset_governance;
        egui::Window::new("Asset Registry, Redirectors & Integrity Audit")
            .open(&mut open)
            .default_size([560.0, 420.0])
            .resizable(true)
            .show(ctx, |ui| {
                ui.label(format!(
                    "Registered Assets: {} | Active Redirectors: {}",
                    catalog.len(),
                    catalog.redirectors.len()
                ));
                if ui.button("Run Integrity, Duplicate & Missing-Source Audit").clicked() {
                    let broken = catalog.find_broken_references().len();
                    let orphans = catalog.find_orphan_assets().len();
                    let dups = catalog.find_duplicate_content_hashes().len();
                    let missing = catalog.find_missing_source_files(project_root).len();
                    self.last_audit_summary = format!(
                        "Audit: {} broken deps | {} orphans | {} duplicate-hash groups | {} missing source files",
                        broken, orphans, dups, missing
                    );
                }
                if !self.last_audit_summary.is_empty() {
                    ui.colored_label(Color32::from_rgb(112, 228, 148), &self.last_audit_summary);
                }
                ui.separator();
                ui.heading("Non-Destructive Rename / Move (Creates Redirector & Repairs Refs)");
                ui.horizontal(|ui| {
                    ui.label("From:");
                    ui.text_edit_singleline(&mut self.rename_from);
                });
                ui.horizontal(|ui| {
                    ui.label("To:");
                    ui.text_edit_singleline(&mut self.rename_to);
                });
                if ui.button("Rename & Repair Scene/Material References").clicked() {
                    match catalog.rename_asset(self.rename_from.trim(), self.rename_to.trim()) {
                        Ok(_) => {
                            let fixed = catalog.repair_world_references(world, materials);
                            self.last_audit_summary = format!(
                                "✓ Asset spostato con Redirector ({} riferimenti aggiornati)",
                                fixed
                            );
                        }
                        Err(e) => self.last_audit_summary = format!("✕ Errore: {e}"),
                    }
                }
                ui.separator();
                ui.heading("Batch Operations on Multi-Selected Entities");
                ui.label(format!("Selected Entities: {}", self.selected_entities.len()));
                ui.horizontal(|ui| {
                    ui.label("Offset:");
                    ui.add(egui::DragValue::new(&mut self.batch_offset[0]).speed(0.1));
                    ui.add(egui::DragValue::new(&mut self.batch_offset[1]).speed(0.1));
                    ui.add(egui::DragValue::new(&mut self.batch_offset[2]).speed(0.1));
                    if ui.button("Apply Offset").clicked() {
                        let delta = Vec3::from_array(self.batch_offset);
                        for &eid in &self.selected_entities {
                            if let Some(e) = world.get_mut(eid) {
                                e.transform.position += delta;
                            }
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("Material:");
                    ui.text_edit_singleline(&mut self.batch_material);
                    if ui.button("Assign").clicked() && !self.batch_material.trim().is_empty() {
                        for &eid in &self.selected_entities {
                            if let Some(e) = world.get_mut(eid) {
                                e.material = Some(self.batch_material.trim().to_string());
                            }
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("Tag:");
                    ui.text_edit_singleline(&mut self.batch_tag);
                    if ui.button("Add Tag").clicked() && !self.batch_tag.trim().is_empty() {
                        for &eid in &self.selected_entities {
                            if let Some(e) = world.get_mut(eid) {
                                e.tags.insert(self.batch_tag.trim().to_string());
                            }
                        }
                    }
                });
                self.hot_reload_watcher.sync_from_catalog(catalog, project_root);
                let changed_guids = self.hot_reload_watcher.poll_changed_sources();
                if !changed_guids.is_empty() {
                    self.last_audit_summary = format!("⟳ Hot Reload rilevato per {} asset su disco", changed_guids.len());
                }
            });
        self.show_asset_governance = open;
    }

    pub fn draw_keymap_window(&mut self, ctx: &egui::Context) {
        if !self.show_keymap_window {
            return;
        }
        let mut open = self.show_keymap_window;
        egui::Window::new("Editor Shortcuts & Keymap")
            .open(&mut open)
            .default_size([380.0, 280.0])
            .show(ctx, |ui| {
                for (action, shortcut) in &mut self.keymap.bindings {
                    ui.horizontal(|ui| {
                        ui.label(action);
                        ui.text_edit_singleline(shortcut);
                    });
                }
            });
        self.show_keymap_window = open;
    }
}
