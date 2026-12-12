//! Universal Context-Aware Undo / Redo Manager (`Ctrl+Z` / `Ctrl+Y` / `Ctrl+Shift+Z`).
//! Automatically captures clean, debounced snapshots across EVERY section of RedDragonEngine:
//! - 3D Scene / Level Viewport (`World`)
//! - Blueprint Editor (`EventGraph`, `Functions`, `Macros`, `Components`, `Variables`, `Details`)
//! - UMG Widget Blueprint (`Designer` + `Widget Graph`)
//! - Niagara VFX Editor (Emitters, Presets, VFX Library & Graph)
//! - Material Editor (PBR properties & Shader Graph)
//! - MetaSound Audio Editor (Patches, Nodes & Wires)
//! - Animation Blueprint (`ABP`)
//! - AI Behavior Tree Editor
//! - Project & Engine Settings

use crate::app::editor_tabs::EditorTab;
use crate::EditorApp;
use engine_animation::abp::AnimationBlueprint;
use engine_audio::metasound::MetaSoundPatch;
use engine_core::material::Material;
use engine_core::settings::EngineSettings;
use engine_render::niagara::NiagaraSystemAsset;
use engine_render::particles::ParticleEmitterConfig;
use engine_scripting::BlueprintGraph;
use engine_ui::UiTree;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::time::{Duration, Instant};

const MAX_UNDO_STEPS: usize = 64;

#[derive(Default)]
pub(crate) struct JsonUndoStack {
    undo_stack: Vec<String>,
    redo_stack: Vec<String>,
    last_state: Option<String>,
}

impl JsonUndoStack {
    pub fn sync(&mut self, current_json: String) {
        match &self.last_state {
            None => {
                self.last_state = Some(current_json);
            }
            Some(prev) if prev != &current_json => {
                self.undo_stack.push(prev.clone());
                if self.undo_stack.len() > MAX_UNDO_STEPS {
                    self.undo_stack.remove(0);
                }
                self.redo_stack.clear();
                self.last_state = Some(current_json);
            }
            _ => {}
        }
    }

    pub fn undo(&mut self, current_json: String) -> Option<String> {
        // If there are unsaved changes since last_state, capture last_state first
        if let Some(ref prev) = self.last_state {
            if prev != &current_json {
                self.undo_stack.push(prev.clone());
                if self.undo_stack.len() > MAX_UNDO_STEPS {
                    self.undo_stack.remove(0);
                }
            }
        }
        let target = self.undo_stack.pop()?;
        self.redo_stack.push(current_json);
        if self.redo_stack.len() > MAX_UNDO_STEPS {
            self.redo_stack.remove(0);
        }
        self.last_state = Some(target.clone());
        Some(target)
    }

    pub fn redo(&mut self, current_json: String) -> Option<String> {
        let target = self.redo_stack.pop()?;
        self.undo_stack.push(current_json);
        if self.undo_stack.len() > MAX_UNDO_STEPS {
            self.undo_stack.remove(0);
        }
        self.last_state = Some(target.clone());
        Some(target)
    }

    pub fn clear(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.last_state = None;
    }
}

pub(crate) struct CloneUndoStack<T: Clone> {
    undo_stack: Vec<T>,
    redo_stack: Vec<T>,
    last_state: Option<(String, T)>,
}

impl<T: Clone> Default for CloneUndoStack<T> {
    fn default() -> Self {
        Self {
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            last_state: None,
        }
    }
}

impl<T: Clone> CloneUndoStack<T> {
    pub fn sync(&mut self, fingerprint: String, current: T) {
        match &self.last_state {
            None => {
                self.last_state = Some((fingerprint, current));
            }
            Some((prev_fp, prev_val)) if prev_fp != &fingerprint => {
                self.undo_stack.push(prev_val.clone());
                if self.undo_stack.len() > MAX_UNDO_STEPS {
                    self.undo_stack.remove(0);
                }
                self.redo_stack.clear();
                self.last_state = Some((fingerprint, current));
            }
            _ => {}
        }
    }

    pub fn undo(&mut self, fingerprint: String, current: T) -> Option<T> {
        if let Some((ref prev_fp, ref prev_val)) = self.last_state {
            if prev_fp != &fingerprint {
                self.undo_stack.push(prev_val.clone());
                if self.undo_stack.len() > MAX_UNDO_STEPS {
                    self.undo_stack.remove(0);
                }
            }
        }
        let target = self.undo_stack.pop()?;
        self.redo_stack.push(current);
        if self.redo_stack.len() > MAX_UNDO_STEPS {
            self.redo_stack.remove(0);
        }
        self.last_state = None;
        Some(target)
    }

    pub fn redo(&mut self, current: T) -> Option<T> {
        let target = self.redo_stack.pop()?;
        self.undo_stack.push(current);
        if self.undo_stack.len() > MAX_UNDO_STEPS {
            self.undo_stack.remove(0);
        }
        self.last_state = None;
        Some(target)
    }

    pub fn clear(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.last_state = None;
    }
}

#[derive(Serialize, Deserialize)]
struct NiagaraUndoSnapshot {
    emitters: Vec<ParticleEmitterConfig>,
    library: HashMap<String, NiagaraSystemAsset>,
}

pub(crate) struct UniversalUndoManager {
    pub niagara: JsonUndoStack,
    pub materials: JsonUndoStack,
    pub metasound: JsonUndoStack,
    pub behavior_trees: JsonUndoStack,
    pub engine_settings: JsonUndoStack,
    pub anim_bp: CloneUndoStack<AnimationBlueprint>,
    pub blueprints: HashMap<String, JsonUndoStack>,
    pub widgets_ui: HashMap<String, JsonUndoStack>,
    pub widgets_graph: HashMap<String, JsonUndoStack>,
    last_capture: Instant,
}

impl Default for UniversalUndoManager {
    fn default() -> Self {
        Self {
            niagara: JsonUndoStack::default(),
            materials: JsonUndoStack::default(),
            metasound: JsonUndoStack::default(),
            behavior_trees: JsonUndoStack::default(),
            engine_settings: JsonUndoStack::default(),
            anim_bp: CloneUndoStack::default(),
            blueprints: HashMap::new(),
            widgets_ui: HashMap::new(),
            widgets_graph: HashMap::new(),
            last_capture: Instant::now(),
        }
    }
}

impl UniversalUndoManager {
    pub fn clear_all(&mut self) {
        self.niagara.clear();
        self.materials.clear();
        self.metasound.clear();
        self.behavior_trees.clear();
        self.engine_settings.clear();
        self.anim_bp.clear();
        self.blueprints.clear();
        self.widgets_ui.clear();
        self.widgets_graph.clear();
    }
}

impl EditorApp {
    /// Captures clean debounced Undo snapshots for the active editor section whenever the user
    /// finishes an interaction (pointer released) so `Ctrl+Z` / `Ctrl+Y` works EVERYWHERE!
    pub(crate) fn tick_universal_undo(&mut self, ui_ctx: &egui::Context) {
        if self.pie_active {
            return;
        }
        // Wait until pointer drag finishes so a slider/node drag becomes ONE clean Undo step
        if ui_ctx.input(|i| i.pointer.any_down()) {
            return;
        }
        // Skip unconditional 6.25 Hz full-graph JSON serialization when the editor is idle (Mandato 11 P12)
        let had_recent_interaction = ui_ctx.input(|i| {
            !i.events.is_empty()
                || i.pointer.any_released()
                || i.pointer.delta().length_sq() > 0.0
                || !i.keys_down.is_empty()
        });
        if !had_recent_interaction
            && self.universal_undo.last_capture.elapsed() < Duration::from_secs(2)
        {
            return;
        }
        if self.universal_undo.last_capture.elapsed() < Duration::from_millis(160) {
            return;
        }
        self.universal_undo.last_capture = Instant::now();

        match self.active_tab.clone() {
            EditorTab::NiagaraVfx => {
                if let Some(snap) = self.serialize_niagara_undo() {
                    self.universal_undo.niagara.sync(snap);
                }
            }
            EditorTab::MaterialEditor => {
                if let Some(snap) = self.serialize_materials_undo() {
                    self.universal_undo.materials.sync(snap);
                }
            }
            EditorTab::MetaSound => {
                if let Ok(snap) = serde_json::to_string(&self.metasound_state.graph.patches) {
                    self.universal_undo.metasound.sync(snap);
                }
            }
            EditorTab::BehaviorTree => {
                if let Ok(snap) = serde_json::to_string(&self.bt_editor.trees) {
                    self.universal_undo.behavior_trees.sync(snap);
                }
            }
            EditorTab::EngineSettings => {
                if let Ok(snap) = serde_json::to_string(&self.engine_settings) {
                    self.universal_undo.engine_settings.sync(snap);
                }
            }
            EditorTab::AnimBlueprint => {
                let fp = format!("{:?}", self.abp);
                self.universal_undo.anim_bp.sync(fp, self.abp.clone());
            }
            EditorTab::Blueprint(bp_name) => {
                let json_opt = self
                    .blueprints
                    .read()
                    .graphs
                    .get(&bp_name)
                    .and_then(|g| serde_json::to_string(g).ok());
                if let Some(snap) = json_opt {
                    self.universal_undo
                        .blueprints
                        .entry(bp_name)
                        .or_default()
                        .sync(snap);
                }
            }
            EditorTab::WidgetBlueprint(wname) => {
                if self.ui_designer_state.mode == crate::ui_designer::WidgetEditorMode::Graph {
                    if let Some(snap) = self
                        .widget_graphs
                        .get(&wname)
                        .and_then(|g| serde_json::to_string(g).ok())
                    {
                        self.universal_undo
                            .widgets_graph
                            .entry(wname)
                            .or_default()
                            .sync(snap);
                    }
                } else if let Some(snap) = self
                    .ui_widgets
                    .get(&wname)
                    .and_then(|t| serde_json::to_string(t).ok())
                {
                    self.universal_undo
                        .widgets_ui
                        .entry(wname)
                        .or_default()
                        .sync(snap);
                }
            }
            EditorTab::Level
            | EditorTab::DialogueEditor(_)
            | EditorTab::QuestEditor(_)
            | EditorTab::NpcAndTargetingEditor
            | EditorTab::StaticMeshEditor(_)
            | EditorTab::InputActionEditor(_)
            | EditorTab::InputMappingContextEditor(_) => {}
        }
    }

    fn serialize_niagara_undo(&self) -> Option<String> {
        let snap = NiagaraUndoSnapshot {
            emitters: self
                .niagara
                .emitters
                .iter()
                .map(|(cfg, _, _)| cfg.clone())
                .collect(),
            library: self.niagara.vfx.library.clone(),
        };
        serde_json::to_string(&snap).ok()
    }

    fn apply_niagara_undo(&mut self, json: &str) -> bool {
        let Ok(snap) = serde_json::from_str::<NiagaraUndoSnapshot>(json) else {
            return false;
        };
        self.niagara.emitters = snap
            .emitters
            .into_iter()
            .map(|c| (c, Vec::new(), 0.0))
            .collect();
        self.niagara.vfx.library = snap.library;
        true
    }

    fn serialize_materials_undo(&self) -> Option<String> {
        let list: Vec<Material> = self
            .ctx
            .materials
            .read()
            .list()
            .into_iter()
            .cloned()
            .collect();
        serde_json::to_string(&list).ok()
    }

    fn apply_materials_undo(&mut self, json: &str) -> bool {
        let Ok(list) = serde_json::from_str::<Vec<Material>>(json) else {
            return false;
        };
        let mut lib = self.ctx.materials.write();
        for m in list {
            lib.insert(m);
        }
        true
    }

    /// Context-aware Universal `Ctrl+Z` Undo across EVERY section of the engine.
    pub(crate) fn perform_universal_undo(&mut self) {
        match self.active_tab.clone() {
            EditorTab::NiagaraVfx => {
                if let Some(cur) = self.serialize_niagara_undo() {
                    if let Some(prev) = self.universal_undo.niagara.undo(cur) {
                        if self.apply_niagara_undo(&prev) {
                            self.show_toast("↩ Undo Niagara VFX (Ctrl+Z)");
                            return;
                        }
                    }
                }
                self.show_toast("Nulla da annullare in Niagara VFX");
            }
            EditorTab::MaterialEditor => {
                if let Some(cur) = self.serialize_materials_undo() {
                    if let Some(prev) = self.universal_undo.materials.undo(cur) {
                        if self.apply_materials_undo(&prev) {
                            self.show_toast("↩ Undo Material Editor (Ctrl+Z)");
                            return;
                        }
                    }
                }
                self.show_toast("Nulla da annullare nel Material Editor");
            }
            EditorTab::MetaSound => {
                if let Ok(cur) = serde_json::to_string(&self.metasound_state.graph.patches) {
                    if let Some(prev) = self.universal_undo.metasound.undo(cur) {
                        if let Ok(patches) = serde_json::from_str::<Vec<MetaSoundPatch>>(&prev) {
                            self.metasound_state.graph.patches = patches;
                            self.show_toast("↩ Undo MetaSound (Ctrl+Z)");
                            return;
                        }
                    }
                }
                self.show_toast("Nulla da annullare in MetaSound");
            }
            EditorTab::BehaviorTree => {
                if let Ok(cur) = serde_json::to_string(&self.bt_editor.trees) {
                    if let Some(prev) = self.universal_undo.behavior_trees.undo(cur) {
                        if let Ok(trees) = serde_json::from_str(&prev) {
                            self.bt_editor.trees = trees;
                            self.show_toast("↩ Undo Behavior Tree (Ctrl+Z)");
                            return;
                        }
                    }
                }
                self.show_toast("Nulla da annullare nel Behavior Tree");
            }
            EditorTab::EngineSettings => {
                if let Ok(cur) = serde_json::to_string(&self.engine_settings) {
                    if let Some(prev) = self.universal_undo.engine_settings.undo(cur) {
                        if let Ok(settings) = serde_json::from_str::<EngineSettings>(&prev) {
                            self.engine_settings = settings;
                            self.apply_engine_settings_live();
                            self.show_toast("↩ Undo Project Settings (Ctrl+Z)");
                            return;
                        }
                    }
                }
                self.show_toast("Nulla da annullare in Project Settings");
            }
            EditorTab::AnimBlueprint => {
                let fp = format!("{:?}", self.abp);
                if let Some(prev) = self.universal_undo.anim_bp.undo(fp, self.abp.clone()) {
                    self.abp = prev;
                    self.show_toast("↩ Undo Animation Blueprint (Ctrl+Z)");
                    return;
                }
                self.show_toast("Nulla da annullare in Animation Blueprint");
            }
            EditorTab::Blueprint(bp_name) => {
                // First try explicit fine-grained Blueprint stack, then fall back to automatic JSON snapshot stack
                let explicit_ok = {
                    let mut lib = self.blueprints.write();
                    lib.graphs
                        .get_mut(&bp_name)
                        .is_some_and(|graph| self.bp_state.undo_active(graph))
                };
                if explicit_ok {
                    if let Some(snap) = self
                        .blueprints
                        .read()
                        .graphs
                        .get(&bp_name)
                        .and_then(|g| serde_json::to_string(g).ok())
                    {
                        self.universal_undo
                            .blueprints
                            .entry(bp_name)
                            .or_default()
                            .last_state = Some(snap);
                    }
                    self.show_toast("↩ Undo Blueprint (Ctrl+Z)");
                    return;
                }
                let cur = self
                    .blueprints
                    .read()
                    .graphs
                    .get(&bp_name)
                    .and_then(|g| serde_json::to_string(g).ok());
                if let Some(cur_json) = cur {
                    if let Some(prev_json) = self
                        .universal_undo
                        .blueprints
                        .entry(bp_name.clone())
                        .or_default()
                        .undo(cur_json)
                    {
                        if let Ok(restored) = serde_json::from_str::<BlueprintGraph>(&prev_json) {
                            self.blueprints.write().graphs.insert(bp_name, restored);
                            self.show_toast("↩ Undo Blueprint (Ctrl+Z)");
                            return;
                        }
                    }
                }
                self.show_toast("Nulla da annullare nel Blueprint");
            }
            EditorTab::WidgetBlueprint(wname) => {
                if self.ui_designer_state.mode == crate::ui_designer::WidgetEditorMode::Graph {
                    let explicit_ok = self
                        .widget_graphs
                        .get_mut(&wname)
                        .is_some_and(|wgraph| self.widget_bp_state.undo_active(wgraph));
                    if explicit_ok {
                        self.show_toast("↩ Undo Widget Graph (Ctrl+Z)");
                        return;
                    }
                    if let Some(cur) = self
                        .widget_graphs
                        .get(&wname)
                        .and_then(|g| serde_json::to_string(g).ok())
                    {
                        if let Some(prev) = self
                            .universal_undo
                            .widgets_graph
                            .entry(wname.clone())
                            .or_default()
                            .undo(cur)
                        {
                            if let Ok(restored) = serde_json::from_str::<BlueprintGraph>(&prev) {
                                self.widget_graphs.insert(wname, restored);
                                self.show_toast("↩ Undo Widget Graph (Ctrl+Z)");
                                return;
                            }
                        }
                    }
                    self.show_toast("Nulla da annullare nel Widget Graph");
                    return;
                }
                if let Some(tree) = self.ui_widgets.get_mut(&wname) {
                    if let Some(prev) = self.ui_designer_state.undo_stack.pop() {
                        self.ui_designer_state.redo_stack.push(tree.clone());
                        *tree = prev;
                        self.show_toast("↩ Undo UMG Widget (Ctrl+Z)");
                        return;
                    }
                }
                if let Some(cur) = self
                    .ui_widgets
                    .get(&wname)
                    .and_then(|t| serde_json::to_string(t).ok())
                {
                    if let Some(prev) = self
                        .universal_undo
                        .widgets_ui
                        .entry(wname.clone())
                        .or_default()
                        .undo(cur)
                    {
                        if let Ok(restored) = serde_json::from_str::<UiTree>(&prev) {
                            self.ui_widgets.insert(wname, restored);
                            self.show_toast("↩ Undo UMG Widget (Ctrl+Z)");
                            return;
                        }
                    }
                }
                self.show_toast("Nulla da annullare nel Widget");
            }
            EditorTab::Level | EditorTab::StaticMeshEditor(_) => {
                let ok = self.ctx.undo.write().undo(&mut self.ctx.world.write());
                if ok {
                    let world_ro = self.ctx.world.read();
                    if let Some(sel) = self.selected_entity {
                        if world_ro.get(sel).is_none() {
                            self.selected_entity = None;
                        }
                    }
                    for e in world_ro.entities.values() {
                        self.physics.set_body_transform(
                            e.id,
                            e.transform.position,
                            e.transform.rotation,
                        );
                    }
                    drop(world_ro);
                    self.invalidate_collision_cache();
                    self.show_toast("↩ Undo Scena (Ctrl+Z)");
                    self.ctx
                        .logger
                        .info("Undo", "Undid last scene operation (Ctrl+Z)");
                } else {
                    self.show_toast("Nulla da annullare nella Scena");
                }
            }
            EditorTab::DialogueEditor(_) => {
                if let Some(prev) = self.dialogue_editor_state.undo_stack.pop() {
                    let act = self.dialogue_editor_state.active_id.clone();
                    if let Some(cur) = self.dialogue_editor_state.graphs.get(&act) {
                        self.dialogue_editor_state.redo_stack.push(cur.clone());
                    }
                    self.dialogue_editor_state.graphs.insert(act, prev);
                    self.show_toast("↩ Undo Dialogue Graph (Ctrl+Z)");
                }
            }
            EditorTab::NpcAndTargetingEditor
            | EditorTab::QuestEditor(_)
            | EditorTab::InputActionEditor(_)
            | EditorTab::InputMappingContextEditor(_) => {}
        }
    }

    /// Context-aware Universal `Ctrl+Y` / `Ctrl+Shift+Z` Redo across EVERY section of the engine.
    pub(crate) fn perform_universal_redo(&mut self) {
        match self.active_tab.clone() {
            EditorTab::NiagaraVfx => {
                if let Some(cur) = self.serialize_niagara_undo() {
                    if let Some(next) = self.universal_undo.niagara.redo(cur) {
                        if self.apply_niagara_undo(&next) {
                            self.show_toast("↪ Redo Niagara VFX (Ctrl+Y)");
                            return;
                        }
                    }
                }
                self.show_toast("Nulla da ripristinare in Niagara VFX");
            }
            EditorTab::MaterialEditor => {
                if let Some(cur) = self.serialize_materials_undo() {
                    if let Some(next) = self.universal_undo.materials.redo(cur) {
                        if self.apply_materials_undo(&next) {
                            self.show_toast("↪ Redo Material Editor (Ctrl+Y)");
                            return;
                        }
                    }
                }
                self.show_toast("Nulla da ripristinare nel Material Editor");
            }
            EditorTab::MetaSound => {
                if let Ok(cur) = serde_json::to_string(&self.metasound_state.graph.patches) {
                    if let Some(next) = self.universal_undo.metasound.redo(cur) {
                        if let Ok(patches) = serde_json::from_str::<Vec<MetaSoundPatch>>(&next) {
                            self.metasound_state.graph.patches = patches;
                            self.show_toast("↪ Redo MetaSound (Ctrl+Y)");
                            return;
                        }
                    }
                }
                self.show_toast("Nulla da ripristinare in MetaSound");
            }
            EditorTab::BehaviorTree => {
                if let Ok(cur) = serde_json::to_string(&self.bt_editor.trees) {
                    if let Some(next) = self.universal_undo.behavior_trees.redo(cur) {
                        if let Ok(trees) = serde_json::from_str(&next) {
                            self.bt_editor.trees = trees;
                            self.show_toast("↪ Redo Behavior Tree (Ctrl+Y)");
                            return;
                        }
                    }
                }
                self.show_toast("Nulla da ripristinare nel Behavior Tree");
            }
            EditorTab::EngineSettings => {
                if let Ok(cur) = serde_json::to_string(&self.engine_settings) {
                    if let Some(next) = self.universal_undo.engine_settings.redo(cur) {
                        if let Ok(settings) = serde_json::from_str::<EngineSettings>(&next) {
                            self.engine_settings = settings;
                            self.apply_engine_settings_live();
                            self.show_toast("↪ Redo Project Settings (Ctrl+Y)");
                            return;
                        }
                    }
                }
                self.show_toast("Nulla da ripristinare in Project Settings");
            }
            EditorTab::AnimBlueprint => {
                if let Some(next) = self.universal_undo.anim_bp.redo(self.abp.clone()) {
                    self.abp = next;
                    self.show_toast("↪ Redo Animation Blueprint (Ctrl+Y)");
                    return;
                }
                self.show_toast("Nulla da ripristinare in Animation Blueprint");
            }
            EditorTab::Blueprint(bp_name) => {
                let explicit_ok = {
                    let mut lib = self.blueprints.write();
                    lib.graphs
                        .get_mut(&bp_name)
                        .is_some_and(|graph| self.bp_state.redo_active(graph))
                };
                if explicit_ok {
                    self.show_toast("↪ Redo Blueprint (Ctrl+Y)");
                    return;
                }
                let cur = self
                    .blueprints
                    .read()
                    .graphs
                    .get(&bp_name)
                    .and_then(|g| serde_json::to_string(g).ok());
                if let Some(cur_json) = cur {
                    if let Some(next_json) = self
                        .universal_undo
                        .blueprints
                        .entry(bp_name.clone())
                        .or_default()
                        .redo(cur_json)
                    {
                        if let Ok(restored) = serde_json::from_str::<BlueprintGraph>(&next_json) {
                            self.blueprints.write().graphs.insert(bp_name, restored);
                            self.show_toast("↪ Redo Blueprint (Ctrl+Y)");
                            return;
                        }
                    }
                }
                self.show_toast("Nulla da ripristinare nel Blueprint");
            }
            EditorTab::WidgetBlueprint(wname) => {
                if self.ui_designer_state.mode == crate::ui_designer::WidgetEditorMode::Graph {
                    let explicit_ok = self
                        .widget_graphs
                        .get_mut(&wname)
                        .is_some_and(|wgraph| self.widget_bp_state.redo_active(wgraph));
                    if explicit_ok {
                        self.show_toast("↪ Redo Widget Graph (Ctrl+Y)");
                        return;
                    }
                    if let Some(cur) = self
                        .widget_graphs
                        .get(&wname)
                        .and_then(|g| serde_json::to_string(g).ok())
                    {
                        if let Some(next) = self
                            .universal_undo
                            .widgets_graph
                            .entry(wname.clone())
                            .or_default()
                            .redo(cur)
                        {
                            if let Ok(restored) = serde_json::from_str::<BlueprintGraph>(&next) {
                                self.widget_graphs.insert(wname, restored);
                                self.show_toast("↪ Redo Widget Graph (Ctrl+Y)");
                                return;
                            }
                        }
                    }
                    self.show_toast("Nulla da ripristinare nel Widget Graph");
                    return;
                }
                if let Some(tree) = self.ui_widgets.get_mut(&wname) {
                    if let Some(next) = self.ui_designer_state.redo_stack.pop() {
                        self.ui_designer_state.undo_stack.push(tree.clone());
                        *tree = next;
                        self.show_toast("↪ Redo UMG Widget (Ctrl+Y)");
                        return;
                    }
                }
                if let Some(cur) = self
                    .ui_widgets
                    .get(&wname)
                    .and_then(|t| serde_json::to_string(t).ok())
                {
                    if let Some(next) = self
                        .universal_undo
                        .widgets_ui
                        .entry(wname.clone())
                        .or_default()
                        .redo(cur)
                    {
                        if let Ok(restored) = serde_json::from_str::<UiTree>(&next) {
                            self.ui_widgets.insert(wname, restored);
                            self.show_toast("↪ Redo UMG Widget (Ctrl+Y)");
                            return;
                        }
                    }
                }
                self.show_toast("Nulla da ripristinare nel Widget");
            }
            EditorTab::Level | EditorTab::StaticMeshEditor(_) => {
                let ok = self.ctx.undo.write().redo(&mut self.ctx.world.write());
                if ok {
                    let world_ro = self.ctx.world.read();
                    for e in world_ro.entities.values() {
                        self.physics.set_body_transform(
                            e.id,
                            e.transform.position,
                            e.transform.rotation,
                        );
                    }
                    drop(world_ro);
                    self.invalidate_collision_cache();
                    self.show_toast("↪ Redo Scena (Ctrl+Y)");
                    self.ctx
                        .logger
                        .info("Undo", "Redid last scene operation (Ctrl+Y)");
                } else {
                    self.show_toast("Nulla da ripristinare nella Scena");
                }
            }
            EditorTab::DialogueEditor(_) => {
                if let Some(next) = self.dialogue_editor_state.redo_stack.pop() {
                    let act = self.dialogue_editor_state.active_id.clone();
                    if let Some(cur) = self.dialogue_editor_state.graphs.get(&act) {
                        self.dialogue_editor_state.undo_stack.push(cur.clone());
                    }
                    self.dialogue_editor_state.graphs.insert(act, next);
                    self.show_toast("↪ Redo Dialogue Graph (Ctrl+Y)");
                }
            }
            EditorTab::NpcAndTargetingEditor
            | EditorTab::QuestEditor(_)
            | EditorTab::InputActionEditor(_)
            | EditorTab::InputMappingContextEditor(_) => {}
        }
    }
}
