//! Full Unreal Engine 5-Style Blueprint Visual Scripting Editor (`blueprint_editor/mod.rs`).
//!
//! Modular UE5 Layout:
//! - `toolbar.rs`       : Top UE5 Toolbar (Save, Compile, Undo/Redo, Class Settings/Defaults, Play, Debug Object, Parent Class)
//! - `left_panels.rs`   : Stacked `Components` (+Add/Search/Hierarchy) & `My Blueprint` (Graphs/Construction Script/Functions/Override/Interfaces/Macros/Variables/Dispatchers)
//! - `canvas.rs`        : Interactive Node Graph Canvas (Pin drag-to-spawn, Comments, Minimap, Grid Snap, Zoom)
//! - `class_settings.rs`: Component Transform/Properties & Class Settings (Inheritance, Child Blueprint, BPI Interfaces)
//! - `details.rs`       : Right `Details` Inspector (Class Defaults, Nodes, Variables, Functions, Macros, Comments)

use crate::blueprint_palette::pins_compatible;
use crate::theme;
use egui::{Color32, Pos2, Rounding, Vec2};
use engine_core::EngineContext;
use engine_scripting::{
    BlueprintGraph, BlueprintNodeKind, CompileStatus, NodeId, PinType, VariableContainer,
};

mod asset_editors;
mod canvas;
mod class_settings;
mod details;
mod dragonscript_ide;
mod left_panels;
mod toolbar;
mod type_picker;

use canvas::draw_bp_canvas;
use details::draw_bp_details_panel;
use left_panels::draw_bp_left_sidebar;
use toolbar::draw_bp_toolbar;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActiveGraphTab {
    Viewport,
    EventGraph,
    DragonScript,
    SubGraph(String),
    Function(String),
    Macro(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BpSelection {
    ClassDefaults,
    ClassSettings,
    Component(u64),
    Node(NodeId),
    Comment(NodeId),
    Variable(String),
    Function(String),
    Macro(String),
    Dispatcher(String),
    SubGraph(String),
}

/// Active wire being dragged from a pin (`is_output == true` means dragging from an Output pin).
#[derive(Debug, Clone)]
pub struct DraggedPin {
    pub node_id: NodeId,
    pub pin_name: String,
    pub pin_type: PinType,
    pub is_output: bool,
}

/// Floating UE5 Node Action Menu (opened via Right-Click on canvas OR releasing a dragged pin!).
#[derive(Debug, Clone)]
pub struct NodeActionMenu {
    pub screen_pos: Pos2,
    pub graph_pos: [f32; 2],
    pub from_pin: Option<DraggedPin>,
    pub context_sensitive: bool,
    pub just_opened: bool,
}

struct GraphSnapshot {
    tab: ActiveGraphTab,
    graph: BlueprintGraph,
}

pub struct BlueprintEditorState {
    pub active_tab: ActiveGraphTab,
    pub selection: BpSelection,
    pub dragging_pin: Option<DraggedPin>,
    pub node_menu: Option<NodeActionMenu>,
    pub pan_offset: Vec2,
    pub zoom: f32,
    pub snap_to_grid: bool,
    pub context_search: String,
    pub new_param_name: String,
    pub new_param_type: PinType,
    pub new_interface_name: String,
    pub new_interface_method: String,
    pub new_child_bp_name: String,
    pub comp_search: String,
    pub my_bp_search: String,
    pub details_search: String,
    pub debug_object: Option<String>,
    /// Active tab in the UE5 Structure Editor (`false` = Structure, `true` = Default Values).
    pub struct_default_tab: bool,
    pub viewport_state: crate::blueprint_viewport::BlueprintViewportState,
    pub show_minimap: bool,
    pub find_query: String,
    /// When `false` (e.g. UMG Widget Blueprints), the 3D Viewport tab is hidden and disabled.
    pub allow_viewport: bool,
    /// Active project's `Content/` directory so Blueprint Details pickers list only this project's maps & assets.
    pub project_content_dir: std::path::PathBuf,
    /// Per-Blueprint Editor Undo/Redo history (`Ctrl+Z` / `Ctrl+Y`).
    undo_stack: Vec<GraphSnapshot>,
    redo_stack: Vec<GraphSnapshot>,
    history_asset: Option<(std::path::PathBuf, String)>,
    /// Set by the Blueprint toolbar `Save` button so `EditorApp` persists `Saved/blueprints.json`.
    pub save_requested: bool,
    /// Inline / Details rename buffer for the selected Event Dispatcher.
    pub dispatcher_rename_buf: String,
    pub dispatcher_inline_rename: Option<String>,
    /// Sub-grid drag accumulator for live 16px UE5 grid snapping while dragging nodes.
    pub drag_accum: Vec2,
    /// Multi-selection set populated by UE5 Marquee box drag or Shift+Click.
    pub selected_nodes: std::collections::HashSet<NodeId>,
    /// Start position (screen-space) of active LMB Marquee selection rectangle on empty canvas.
    pub marquee_start: Option<Pos2>,
    /// Currently selected Actor `(name, class_name)` in the 3D Scene / Outliner for Level Blueprint right-click actions!
    pub selected_scene_actor: Option<(String, String)>,
    /// Built-in DragonScript IDE tab state & Official 100-BP Pack search (§17, §18, §61).
    pub dragonscript_code: String,
    pub dragonscript_diag: Option<String>,
    pub pack_search: String,
    /// Active variable drag from `My Blueprint -> Variables` onto the EventGraph: `(name, pin_type, container, is_component)`.
    pub dragging_variable: Option<(String, PinType, VariableContainer, bool)>,
    /// UE5 floating `Get <Var> / Set <Var>` drop menu after releasing a dragged variable on the canvas.
    pub var_drop_menu: Option<(String, Pos2, [f32; 2], bool)>,
}

impl Default for BlueprintEditorState {
    fn default() -> Self {
        Self {
            active_tab: ActiveGraphTab::Viewport,
            selection: BpSelection::ClassDefaults,
            dragging_pin: None,
            node_menu: None,
            pan_offset: Vec2::ZERO,
            zoom: 1.0,
            snap_to_grid: true,
            context_search: String::new(),
            new_param_name: "Param".into(),
            new_param_type: PinType::Float,
            new_interface_name: "BPI_Custom".into(),
            new_interface_method: "OnCustomMessage".into(),
            new_child_bp_name: String::new(),
            comp_search: String::new(),
            my_bp_search: String::new(),
            details_search: String::new(),
            debug_object: None,
            struct_default_tab: false,
            viewport_state: crate::blueprint_viewport::BlueprintViewportState::default(),
            show_minimap: true,
            find_query: String::new(),
            allow_viewport: true,
            project_content_dir: std::path::PathBuf::new(),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            history_asset: None,
            save_requested: false,
            dispatcher_rename_buf: String::new(),
            dispatcher_inline_rename: None,
            drag_accum: Vec2::ZERO,
            selected_nodes: std::collections::HashSet::new(),
            marquee_start: None,
            selected_scene_actor: None,
            dragonscript_code: String::new(),
            dragonscript_diag: None,
            pack_search: String::new(),
            dragging_variable: None,
            var_drop_menu: None,
        }
    }
}

impl BlueprintEditorState {
    /// Preset for UMG Widget Blueprints: starts on `EventGraph` with no 3D `Viewport` tab.
    pub fn for_widget() -> Self {
        Self {
            active_tab: ActiveGraphTab::EventGraph,
            allow_viewport: false,
            ..Self::default()
        }
    }

    pub fn push_root_undo(&mut self, graph: &BlueprintGraph) {
        self.push_undo(ActiveGraphTab::EventGraph, graph);
    }

    pub fn push_active_undo(&mut self, graph: &BlueprintGraph) {
        self.push_undo(self.active_tab.clone(), graph);
    }

    fn push_undo(&mut self, tab: ActiveGraphTab, graph: &BlueprintGraph) {
        self.undo_stack.push(GraphSnapshot {
            tab,
            graph: graph.clone(),
        });
        if self.undo_stack.len() > 64 {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn undo_active(&mut self, root: &mut BlueprintGraph) -> bool {
        self.bind_history(root);
        let tab = restore_snapshot(root, &mut self.undo_stack, &mut self.redo_stack);
        self.finish_history_operation(tab)
    }

    pub fn redo_active(&mut self, root: &mut BlueprintGraph) -> bool {
        self.bind_history(root);
        let tab = restore_snapshot(root, &mut self.redo_stack, &mut self.undo_stack);
        self.finish_history_operation(tab)
    }

    fn finish_history_operation(&mut self, tab: Option<ActiveGraphTab>) -> bool {
        let Some(tab) = tab else {
            return false;
        };
        self.switch_graph_tab(tab);
        true
    }

    fn switch_graph_tab(&mut self, tab: ActiveGraphTab) {
        self.active_tab = tab;
        self.selection = BpSelection::ClassDefaults;
        self.selected_nodes.clear();
        self.dragging_pin = None;
        self.node_menu = None;
        self.marquee_start = None;
    }

    pub fn clear_undo_history(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
    }

    fn bind_history(&mut self, root: &BlueprintGraph) {
        if self
            .history_asset
            .as_ref()
            .is_some_and(|(directory, name)| {
                directory == &self.project_content_dir && name == &root.name
            })
        {
            return;
        }
        self.clear_undo_history();
        self.history_asset = Some((self.project_content_dir.clone(), root.name.clone()));
    }
}

fn restore_snapshot(
    root: &mut BlueprintGraph,
    history: &mut Vec<GraphSnapshot>,
    reverse_history: &mut Vec<GraphSnapshot>,
) -> Option<ActiveGraphTab> {
    while let Some(mut snapshot) = history.pop() {
        // A graph removed outside the history cannot receive a snapshot.
        let Some(target) = graph_for_tab_mut(root, &snapshot.tab) else {
            continue;
        };
        std::mem::swap(target, &mut snapshot.graph);
        let tab = snapshot.tab.clone();
        reverse_history.push(snapshot);
        return Some(tab);
    }
    None
}

fn graph_for_tab_mut<'a>(
    root: &'a mut BlueprintGraph,
    tab: &ActiveGraphTab,
) -> Option<&'a mut BlueprintGraph> {
    match tab {
        ActiveGraphTab::Viewport | ActiveGraphTab::EventGraph | ActiveGraphTab::DragonScript => {
            Some(root)
        }
        ActiveGraphTab::SubGraph(name) => root
            .extra_graphs
            .iter_mut()
            .find(|g| g.name == *name)
            .map(|g| g.graph.as_mut()),
        ActiveGraphTab::Function(name) => root
            .functions
            .iter_mut()
            .find(|f| f.name == *name)
            .map(|f| f.graph.as_mut()),
        ActiveGraphTab::Macro(name) => root
            .macros
            .iter_mut()
            .find(|m| m.name == *name)
            .map(|m| m.graph.as_mut()),
    }
}

pub(super) fn active_graph_mut<'a>(
    root: &'a mut BlueprintGraph,
    tab: &ActiveGraphTab,
) -> &'a mut BlueprintGraph {
    // Normalize invalid tabs before recording edits or drawing their canvas.
    match tab {
        ActiveGraphTab::SubGraph(name) if root.extra_graphs.iter().any(|g| g.name == *name) => {
            graph_for_tab_mut(root, tab).expect("existing graph tab")
        }
        ActiveGraphTab::Function(name) if root.functions.iter().any(|f| f.name == *name) => {
            graph_for_tab_mut(root, tab).expect("existing function tab")
        }
        ActiveGraphTab::Macro(name) if root.macros.iter().any(|m| m.name == *name) => {
            graph_for_tab_mut(root, tab).expect("existing macro tab")
        }
        _ => root,
    }
}

/// Auto-connects a newly spawned node to `from_pin` if a compatible pin exists.
pub(super) fn auto_connect_dragged_pin(
    graph: &mut BlueprintGraph,
    from: &DraggedPin,
    new_node_id: NodeId,
) {
    let Some(kind) = graph.nodes.get(&new_node_id).map(|n| n.kind.clone()) else {
        return;
    };
    let (in_pins, out_pins) = kind.pins();
    if from.is_output {
        if let Some(target_in) = in_pins
            .iter()
            .find(|p| pins_compatible(from.pin_type, p.pin_type))
        {
            graph.connect(from.node_id, &from.pin_name, new_node_id, &target_in.name);
        }
    } else if let Some(target_out) = out_pins
        .iter()
        .find(|p| pins_compatible(p.pin_type, from.pin_type))
    {
        graph.connect(new_node_id, &target_out.name, from.node_id, &from.pin_name);
    }
}

pub fn draw_blueprint_editor(
    ui: &mut egui::Ui,
    graph: &mut BlueprintGraph,
    state: &mut BlueprintEditorState,
    ctx: &EngineContext,
) {
    state.bind_history(graph);

    // Dispatch to dedicated UE5 Asset Editors based on Blueprint asset type!
    match graph.parent_class.as_str() {
        "UserDefinedEnum" => {
            asset_editors::draw_enum_editor(ui, graph, state, ctx);
            return;
        }
        "UserDefinedStruct" => {
            asset_editors::draw_struct_editor(ui, graph, state, ctx);
            return;
        }
        "Interface" | "BlueprintInterface" => {
            asset_editors::draw_interface_editor(ui, graph, state, ctx);
            return;
        }
        "BlueprintFunctionLibrary" => {
            asset_editors::draw_function_library_editor(ui, graph, state, ctx);
            return;
        }
        _ => {}
    }

    // UE5 Level Blueprint (`LevelScriptActor`) has NO 3D Viewport and NO Components panel!
    let prev_allow_viewport = state.allow_viewport;
    if graph.parent_class == "LevelScriptActor" {
        state.allow_viewport = false;
    }

    // Validate active tab & ensure UE5 default Components exist on Actor Blueprints
    if state.allow_viewport {
        graph.ensure_default_components();
    } else if state.active_tab == ActiveGraphTab::Viewport {
        state.active_tab = ActiveGraphTab::EventGraph;
    }
    match &state.active_tab {
        ActiveGraphTab::SubGraph(n) if !graph.extra_graphs.iter().any(|g| g.name == *n) => {
            state.active_tab = ActiveGraphTab::EventGraph;
        }
        ActiveGraphTab::Function(n) if !graph.functions.iter().any(|f| f.name == *n) => {
            state.active_tab = ActiveGraphTab::EventGraph;
        }
        ActiveGraphTab::Macro(n) if !graph.macros.iter().any(|m| m.name == *n) => {
            state.active_tab = ActiveGraphTab::EventGraph;
        }
        _ => {}
    }

    // Keyboard shortcuts (when not typing in a text field)
    if !ui.ctx().wants_keyboard_input() {
        if ui.input(|i| i.key_pressed(egui::Key::Delete)) {
            if !state.selected_nodes.is_empty() {
                let active = active_graph_mut(graph, &state.active_tab);
                state.push_active_undo(active);
                let to_del: Vec<NodeId> = state.selected_nodes.drain().collect();
                for nid in to_del {
                    if !active.remove_reroute_and_reconnect(nid) {
                        active.nodes.remove(&nid);
                        active
                            .links
                            .retain(|l| l.from_node != nid && l.to_node != nid);
                    }
                }
                graph.compile_report.status = CompileStatus::Dirty;
                state.selection = BpSelection::ClassDefaults;
            } else {
                match state.selection {
                    BpSelection::Node(nid) => {
                        let active = active_graph_mut(graph, &state.active_tab);
                        state.push_active_undo(active);
                        if !active.remove_reroute_and_reconnect(nid) {
                            active.nodes.remove(&nid);
                            active
                                .links
                                .retain(|l| l.from_node != nid && l.to_node != nid);
                        }
                        graph.compile_report.status = CompileStatus::Dirty;
                        state.selection = BpSelection::ClassDefaults;
                    }
                    BpSelection::Comment(cid) => {
                        let active = active_graph_mut(graph, &state.active_tab);
                        state.push_active_undo(active);
                        active.comments.retain(|c| c.id != cid);
                        state.selection = BpSelection::ClassDefaults;
                    }
                    BpSelection::Component(cid) => {
                        state.push_root_undo(graph);
                        if graph.remove_component(cid) {
                            state.selection = BpSelection::ClassDefaults;
                        }
                    }
                    _ => {}
                }
            }
        }
        // UE5 Signature Shortcut: `Q` — Straighten Connections (aligns selected nodes horizontally into straight wires!)
        if state.node_menu.is_none()
            && ui.input(|i| i.key_pressed(egui::Key::Q) && !i.modifiers.ctrl && !i.modifiers.alt)
        {
            let mut targets: Vec<NodeId> = state.selected_nodes.iter().copied().collect();
            if targets.is_empty() {
                if let BpSelection::Node(nid) = state.selection {
                    targets.push(nid);
                }
            }
            if targets.len() >= 2 {
                let active = active_graph_mut(graph, &state.active_tab);
                state.push_active_undo(active);
                let target_set: std::collections::HashSet<NodeId> =
                    targets.iter().copied().collect();
                // Sort left-to-right so anchor is the leftmost node
                targets.sort_by(|a, b| {
                    let xa = active.nodes.get(a).map(|n| n.position[0]).unwrap_or(0.0);
                    let xb = active.nodes.get(b).map(|n| n.position[0]).unwrap_or(0.0);
                    xa.partial_cmp(&xb).unwrap_or(std::cmp::Ordering::Equal)
                });
                let anchor_y = active
                    .nodes
                    .get(&targets[0])
                    .map(|n| n.position[1])
                    .unwrap_or(0.0);
                let snapped_anchor = (anchor_y / 16.0).round() * 16.0;

                // First align connected pairs along exec/data wires, then align any remaining selected nodes to anchor_y
                let mut aligned: std::collections::HashSet<NodeId> =
                    std::collections::HashSet::new();
                if let Some(first) = active.nodes.get_mut(&targets[0]) {
                    first.position[1] = snapped_anchor;
                    aligned.insert(targets[0]);
                }
                let links_snap = active.links.clone();
                for _ in 0..targets.len() {
                    let mut changed = false;
                    for l in &links_snap {
                        if target_set.contains(&l.from_node) && target_set.contains(&l.to_node) {
                            if aligned.contains(&l.from_node) && !aligned.contains(&l.to_node) {
                                let src_y = active
                                    .nodes
                                    .get(&l.from_node)
                                    .map(|n| n.position[1])
                                    .unwrap_or(snapped_anchor);
                                if let Some(dst) = active.nodes.get_mut(&l.to_node) {
                                    dst.position[1] = (src_y / 16.0).round() * 16.0;
                                    aligned.insert(l.to_node);
                                    changed = true;
                                }
                            } else if aligned.contains(&l.to_node)
                                && !aligned.contains(&l.from_node)
                            {
                                let dst_y = active
                                    .nodes
                                    .get(&l.to_node)
                                    .map(|n| n.position[1])
                                    .unwrap_or(snapped_anchor);
                                if let Some(src) = active.nodes.get_mut(&l.from_node) {
                                    src.position[1] = (dst_y / 16.0).round() * 16.0;
                                    aligned.insert(l.from_node);
                                    changed = true;
                                }
                            }
                        }
                    }
                    if !changed {
                        break;
                    }
                }
                for tid in &targets {
                    if !aligned.contains(tid) {
                        if let Some(n) = active.nodes.get_mut(tid) {
                            n.position[1] = snapped_anchor;
                        }
                    }
                }
            }
        }
        // UE5 Arrow-Key Grid Nudge (`↑ ↓ ← →` moves selected Node(s) / Reroute / Comment by 16px, or 64px with Shift!)
        if state.node_menu.is_none() {
            let (dx, dy) = ui.input(|i| {
                let step = if i.modifiers.shift {
                    64.0_f32
                } else {
                    16.0_f32
                };
                let mut x = 0.0_f32;
                let mut y = 0.0_f32;
                if i.key_pressed(egui::Key::ArrowLeft) {
                    x -= step;
                }
                if i.key_pressed(egui::Key::ArrowRight) {
                    x += step;
                }
                if i.key_pressed(egui::Key::ArrowUp) {
                    y -= step;
                }
                if i.key_pressed(egui::Key::ArrowDown) {
                    y += step;
                }
                (x, y)
            });
            if dx != 0.0 || dy != 0.0 {
                if !state.selected_nodes.is_empty() {
                    let active = active_graph_mut(graph, &state.active_tab);
                    state.push_active_undo(active);
                    for &nid in &state.selected_nodes {
                        if let Some(n) = active.nodes.get_mut(&nid) {
                            n.position[0] = ((n.position[0] + dx) / 16.0).round() * 16.0;
                            n.position[1] = ((n.position[1] + dy) / 16.0).round() * 16.0;
                        }
                    }
                } else {
                    match state.selection {
                        BpSelection::Node(nid) => {
                            let active = active_graph_mut(graph, &state.active_tab);
                            state.push_active_undo(active);
                            if let Some(n) = active.nodes.get_mut(&nid) {
                                n.position[0] = ((n.position[0] + dx) / 16.0).round() * 16.0;
                                n.position[1] = ((n.position[1] + dy) / 16.0).round() * 16.0;
                            }
                        }
                        BpSelection::Comment(cid) => {
                            let active = active_graph_mut(graph, &state.active_tab);
                            state.push_active_undo(active);
                            if let Some(c) = active.comments.iter_mut().find(|c| c.id == cid) {
                                c.position[0] = ((c.position[0] + dx) / 16.0).round() * 16.0;
                                c.position[1] = ((c.position[1] + dy) / 16.0).round() * 16.0;
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
        if ui.input(|i| i.key_pressed(egui::Key::C) && !i.modifiers.ctrl && !i.modifiers.alt) {
            let sel_node_pos = match state.selection {
                BpSelection::Node(nid) => active_graph_mut(graph, &state.active_tab)
                    .nodes
                    .get(&nid)
                    .map(|n| n.position),
                _ => None,
            };
            let active = active_graph_mut(graph, &state.active_tab);
            state.push_active_undo(active);
            let (pos, size) = if let Some(p) = sel_node_pos {
                ([p[0] - 24.0, p[1] - 42.0], [260.0, 150.0])
            } else {
                (
                    [
                        80.0 - state.pan_offset.x / state.zoom,
                        40.0 - state.pan_offset.y / state.zoom,
                    ],
                    [320.0, 175.0],
                )
            };
            active.add_comment("New Comment", pos, size, [48, 102, 168]);
            if let Some(last) = active.comments.last() {
                state.selection = BpSelection::Comment(last.id);
            }
        }
        if ui.input(|i| i.key_pressed(egui::Key::D) && i.modifiers.ctrl) {
            if let BpSelection::Node(nid) = state.selection {
                let active = active_graph_mut(graph, &state.active_tab);
                if let Some(orig) = active.nodes.get(&nid).cloned() {
                    state.push_active_undo(active);
                    let new_id = active.add_node(
                        orig.title,
                        [orig.position[0] + 32.0, orig.position[1] + 32.0],
                        orig.kind,
                    );
                    state.selection = BpSelection::Node(new_id);
                    graph.compile_report.status = CompileStatus::Dirty;
                }
            }
        }
        if ui.input(|i| i.key_pressed(egui::Key::F5)) && graph.debugger.paused_at.is_some() {
            graph.debugger.resume();
        }
        if ui.input(|i| i.key_pressed(egui::Key::F10)) && graph.debugger.paused_at.is_some() {
            graph.debugger.step_over();
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            state.dragging_pin = None;
            state.node_menu = None;
        }
    }

    // 1. TOP UE5 BLUEPRINT TOOLBAR
    draw_bp_toolbar(ui, graph, state, ctx);
    ui.add_space(4.0);

    // Responsive 3-column UE5 dimensions
    let avail = ui.available_size();
    let body_h = avail.y.max(280.0);
    let left_w = (avail.x * 0.22).clamp(185.0, 245.0);
    let right_w = (avail.x * 0.24).clamp(195.0, 265.0);
    let center_w = (avail.x - left_w - right_w - 24.0).max(240.0);
    let compiler_h = 72.0_f32;
    let main_view_h = (body_h - compiler_h - 36.0).max(180.0);

    let mut spawn_node_req: Option<(String, BlueprintNodeKind)> = None;

    ui.horizontal_top(|ui| {
        // 2. LEFT COLUMN: UE5 `Components` (top) + `My Blueprint` (bottom)
        ui.allocate_ui_with_layout(
            Vec2::new(left_w, body_h),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                ui.set_max_width(left_w);
                draw_bp_left_sidebar(ui, graph, state, ctx, body_h, &mut spawn_node_req);
            },
        );

        ui.add_space(4.0);

        // 3. CENTER COLUMN: UE5 Tab Bar + Viewport / Graph Canvas + Bottom `Compiler Results`
        ui.allocate_ui_with_layout(
            Vec2::new(center_w, body_h),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                // 3a. UE5 Graph Tabs Bar (Viewport | EventGraph | Construction Script | Functions | Macros)
                egui::Frame::none()
                    .fill(Color32::from_rgb(26, 29, 35))
                    .inner_margin(egui::Margin::symmetric(6.0, 3.0))
                    .rounding(Rounding {
                        nw: 4.0,
                        ne: 4.0,
                        sw: 0.0,
                        se: 0.0,
                    })
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            if state.allow_viewport {
                                let is_vp = state.active_tab == ActiveGraphTab::Viewport;
                                if ui.selectable_label(is_vp, "🧊 Viewport").clicked() {
                                    state.active_tab = ActiveGraphTab::Viewport;
                                    state.dragging_pin = None;
                                    state.node_menu = None;
                                }
                            }
                            let is_ev = state.active_tab == ActiveGraphTab::EventGraph;
                            if ui.selectable_label(is_ev, "📐 EventGraph").clicked() {
                                state.active_tab = ActiveGraphTab::EventGraph;
                                state.dragging_pin = None;
                                state.node_menu = None;
                            }
                            let is_ds = state.active_tab == ActiveGraphTab::DragonScript;
                            if ui.selectable_label(is_ds, "❖ DragonScript").clicked() {
                                state.active_tab = ActiveGraphTab::DragonScript;
                                state.dragging_pin = None;
                                state.node_menu = None;
                                if state.dragonscript_code.trim().is_empty() {
                                    state.dragonscript_code = graph.export_to_dragonscript();
                                }
                            }
                            let sub_graphs: Vec<String> =
                                graph.extra_graphs.iter().map(|g| g.name.clone()).collect();
                            for sg_name in sub_graphs {
                                let active =
                                    state.active_tab == ActiveGraphTab::SubGraph(sg_name.clone());
                                if ui
                                    .selectable_label(active, format!("📐 {}", sg_name))
                                    .clicked()
                                {
                                    state.active_tab = ActiveGraphTab::SubGraph(sg_name.clone());
                                    state.selection = BpSelection::SubGraph(sg_name);
                                    state.dragging_pin = None;
                                    state.node_menu = None;
                                }
                            }
                            let fns: Vec<String> =
                                graph.functions.iter().map(|f| f.name.clone()).collect();
                            for fn_name in fns {
                                let active =
                                    state.active_tab == ActiveGraphTab::Function(fn_name.clone());
                                let lbl = if fn_name == "ConstructionScript" {
                                    "🔧 Construction Script".to_string()
                                } else {
                                    format!("f {}", fn_name)
                                };
                                if ui.selectable_label(active, lbl).clicked() {
                                    state.active_tab = ActiveGraphTab::Function(fn_name);
                                    state.dragging_pin = None;
                                    state.node_menu = None;
                                }
                            }
                            let macs: Vec<String> =
                                graph.macros.iter().map(|m| m.name.clone()).collect();
                            for m_name in macs {
                                let active =
                                    state.active_tab == ActiveGraphTab::Macro(m_name.clone());
                                if ui
                                    .selectable_label(active, format!("M {}", m_name))
                                    .clicked()
                                {
                                    state.active_tab = ActiveGraphTab::Macro(m_name);
                                    state.dragging_pin = None;
                                    state.node_menu = None;
                                }
                            }
                        });
                    });

                let ctx_fns: Vec<String> = graph.functions.iter().map(|f| f.name.clone()).collect();
                let ctx_macs: Vec<String> = graph.macros.iter().map(|m| m.name.clone()).collect();
                let ctx_vars: Vec<String> = graph.var_defs.iter().map(|v| v.name.clone()).collect();
                let ctx_disps: Vec<String> =
                    graph.dispatchers.iter().map(|d| d.name.clone()).collect();

                // Fulfill any node spawn requested from My Blueprint
                if let Some((title, kind)) = spawn_node_req.take() {
                    if state.active_tab == ActiveGraphTab::Viewport {
                        state.active_tab = ActiveGraphTab::EventGraph;
                    }
                    let active_g = active_graph_mut(graph, &state.active_tab);
                    state.push_active_undo(active_g);
                    let pos = [
                        (140.0 - state.pan_offset.x) / state.zoom
                            + (active_g.nodes.len() as f32 * 24.0) % 220.0,
                        (80.0 - state.pan_offset.y) / state.zoom
                            + (active_g.nodes.len() as f32 * 20.0) % 140.0,
                    ];
                    let nid = active_g.add_node(title, pos, kind);
                    state.selection = BpSelection::Node(nid);
                }

                // 3b. Active Viewport, DragonScript IDE, or Node Graph Canvas
                if state.active_tab == ActiveGraphTab::Viewport {
                    let mut sel_comp = match state.selection {
                        BpSelection::Component(cid) => Some(cid),
                        _ => None,
                    };
                    crate::blueprint_viewport::draw_blueprint_3d_viewport(
                        ui,
                        graph,
                        &mut sel_comp,
                        Vec2::new(center_w, main_view_h),
                        &mut state.viewport_state,
                        ctx,
                    );
                    if let Some(cid) = sel_comp {
                        if state.selection != BpSelection::Component(cid) {
                            state.selection = BpSelection::Component(cid);
                        }
                    }
                } else if state.active_tab == ActiveGraphTab::DragonScript {
                    dragonscript_ide::draw_dragonscript_tab(
                        ui,
                        graph,
                        state,
                        ctx,
                        Vec2::new(center_w, main_view_h),
                    );
                } else {
                    let active_g = active_graph_mut(graph, &state.active_tab);
                    active_g.restore_legacy_sequence_pins();
                    draw_bp_canvas(
                        ui,
                        active_g,
                        state,
                        Vec2::new(center_w, main_view_h),
                        &ctx_fns,
                        &ctx_macs,
                        &ctx_vars,
                        &ctx_disps,
                    );
                }

                ui.add_space(4.0);

                // 3c. UE5 Bottom `Compiler Results` Panel (matches Image 3!)
                egui::Frame::none()
                    .fill(Color32::from_rgb(18, 20, 25))
                    .stroke(egui::Stroke::new(1.0_f32, Color32::from_rgb(42, 46, 56)))
                    .rounding(Rounding::same(3.0))
                    .inner_margin(egui::Margin::symmetric(8.0, 4.0))
                    .show(ui, |ui| {
                        ui.set_min_size(Vec2::new(center_w - 16.0, compiler_h - 10.0));
                        ui.horizontal(|ui| {
                            let (badge, col) = match graph.compile_report.status {
                                CompileStatus::UpToDate => {
                                    ("✓ Compiler & Live Debugger", theme::UE5_PLAY_GREEN)
                                }
                                CompileStatus::Dirty => (
                                    "⚠ Compiler & Live Debugger (Modified)",
                                    Color32::from_rgb(235, 180, 50),
                                ),
                                CompileStatus::Error => {
                                    ("✕ Compiler & Live Debugger (Error)", theme::UE5_AXIS_X)
                                }
                            };
                            ui.colored_label(col, egui::RichText::new(badge).small().strong());
                            if ui.small_button("⏸ Pause").clicked() {
                                graph.debugger.pause_requested = true;
                            }
                            if ui.small_button("⏭ Step").clicked() {
                                graph.debugger.step_over();
                            }
                            if ui.small_button("▶ Continue").clicked() {
                                graph.debugger.resume();
                            }
                            ui.small(format!(
                                "BP:{} | Steps:{} / Budget:{} | Vars:{} | Err:{}",
                                graph.debugger.breakpoints.len(),
                                graph.profiler.total_exec_steps,
                                graph.execution_budget.max_exec_steps,
                                graph.variables.len(),
                                graph.debugger.error_trace.len() + graph.profiler.violations.len()
                            ));
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui.small_button("CLEAR").clicked() {
                                        graph.compile_report.messages.clear();
                                        graph.debugger.execution_history.clear();
                                        graph.debugger.error_trace.clear();
                                    }
                                },
                            );
                        });
                        egui::ScrollArea::vertical()
                            .id_salt("ue5_bp_compiler_log")
                            .max_height(36.0)
                            .show(ui, |ui| {
                                for err in &graph.debugger.error_trace {
                                    ui.colored_label(Color32::from_rgb(255, 95, 95), format!("✕ {err}"));
                                }
                                for v in &graph.profiler.violations {
                                    ui.colored_label(
                                        Color32::from_rgb(255, 120, 80),
                                        format!("⚠ {:?}: {}", v.kind, v.detail),
                                    );
                                }
                                if !graph.debugger.call_stack.is_empty() {
                                    ui.small(format!(
                                        "CallStack: {}",
                                        graph.debugger.call_stack.join(" -> ")
                                    ));
                                }
                                if !graph.debugger.execution_history.is_empty() {
                                    let recent: Vec<String> = graph
                                        .debugger
                                        .execution_history
                                        .iter()
                                        .rev()
                                        .take(5)
                                        .map(|(_, t)| t.clone())
                                        .collect();
                                    ui.small(format!("Trace: {}", recent.join(" <- ")));
                                }
                                if !graph.debugger.watch_variables.is_empty() {
                                    for w in &graph.debugger.watch_variables {
                                        let val = graph.variables.get(w);
                                        ui.small(format!("Watch {w} = {:?}", val));
                                    }
                                }
                                if graph.compile_report.messages.is_empty()
                                    && graph.debugger.execution_history.is_empty()
                                    && graph.debugger.error_trace.is_empty()
                                {
                                    ui.small(
                                        egui::RichText::new(
                                            "Ready — click Compile or set Breakpoints (F9) to step-debug nodes across all 18 subsystems.",
                                        )
                                        .color(Color32::from_rgb(130, 138, 152)),
                                    );
                                } else {
                                    for msg in &graph.compile_report.messages {
                                        ui.small(msg);
                                    }
                                }
                            });
                    });
            },
        );

        ui.add_space(4.0);

        // 4. RIGHT COLUMN: UE5 `Details` Panel
        ui.allocate_ui_with_layout(
            Vec2::new(right_w, body_h),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                ui.set_max_width(right_w);
                let dhdr = egui::Frame::none()
                    .fill(Color32::from_rgb(27, 30, 38))
                    .stroke(egui::Stroke::new(1.0_f32, Color32::from_rgb(42, 47, 58)))
                    .inner_margin(egui::Margin::symmetric(8.0, 4.5))
                    .rounding(Rounding {
                        nw: 5.0,
                        ne: 5.0,
                        sw: 0.0,
                        se: 0.0,
                    })
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.colored_label(
                                Color32::from_rgb(242, 188, 68),
                                egui::RichText::new("◈").size(11.5).strong(),
                            );
                            ui.label(
                                egui::RichText::new("Details")
                                    .size(11.5)
                                    .strong()
                                    .color(Color32::from_rgb(232, 236, 244)),
                            );
                        });
                    });
                let dr = dhdr.response.rect;
                ui.painter().line_segment(
                    [
                        egui::pos2(dr.left() + 2.0, dr.top() + 0.5),
                        egui::pos2(dr.right() - 2.0, dr.top() + 0.5),
                    ],
                    egui::Stroke::new(
                        1.5_f32,
                        Color32::from_rgb(242, 188, 68).linear_multiply(0.75),
                    ),
                );
                egui::Frame::none()
                    .fill(Color32::from_rgb(17, 19, 25))
                    .stroke(egui::Stroke::new(1.0_f32, Color32::from_rgb(38, 43, 54)))
                    .inner_margin(egui::Margin::same(6.0))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let cw = if state.details_search.is_empty() {
                                0.0
                            } else {
                                20.0
                            };
                            ui.add(
                                egui::TextEdit::singleline(&mut state.details_search)
                                    .hint_text("Search Details...")
                                    .desired_width((ui.available_width() - cw).max(60.0)),
                            );
                            if !state.details_search.is_empty() && ui.small_button("✕").clicked()
                            {
                                state.details_search.clear();
                            }
                        });
                        ui.add_space(4.0);
                        egui::ScrollArea::vertical()
                            .id_salt("ue5_bp_details_scroll")
                            .show(ui, |ui| {
                                draw_bp_details_panel(ui, graph, state, ctx);
                            });
                    });
            },
        );
    });

    state.allow_viewport = prev_allow_viewport;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_restores_the_original_graph_across_tab_switches() {
        let mut graph = BlueprintGraph::new("Actor");
        graph.add_function("Move");
        graph.add_macro("Repeat");

        let tab = ActiveGraphTab::Function("Move".into());
        let mut state = BlueprintEditorState {
            active_tab: tab.clone(),
            ..BlueprintEditorState::default()
        };
        state.bind_history(&graph);
        let function = active_graph_mut(&mut graph, &tab);
        state.push_active_undo(function);
        function.add_comment("Function edit", [0.0, 0.0], [100.0, 50.0], [0, 0, 0]);

        state.push_root_undo(&graph);
        graph.add_comment("Root edit", [0.0, 0.0], [100.0, 50.0], [0, 0, 0]);
        state.active_tab = ActiveGraphTab::Macro("Repeat".into());

        assert!(state.undo_active(&mut graph));
        assert_eq!(state.active_tab, ActiveGraphTab::EventGraph);
        assert!(graph.comments.is_empty());
        assert_eq!(graph.functions[0].graph.comments.len(), 1);
        assert!(state.undo_active(&mut graph));
        assert_eq!(state.active_tab, tab);
        assert!(graph.functions[0].graph.comments.is_empty());
        assert_eq!(graph.name, "Actor");
        assert_eq!(graph.macros[0].name, "Repeat");

        assert!(state.redo_active(&mut graph));
        assert_eq!(graph.functions[0].graph.comments.len(), 1);
        assert!(state.redo_active(&mut graph));
        assert_eq!(graph.comments.len(), 1);
        assert_eq!(graph.functions[0].graph.comments.len(), 1);
    }

    #[test]
    fn deleted_graph_snapshot_cannot_replace_the_root() {
        let mut graph = BlueprintGraph::new("Actor");
        graph.add_event_graph("Events");
        let mut state = BlueprintEditorState {
            active_tab: ActiveGraphTab::SubGraph("Events".into()),
            ..BlueprintEditorState::default()
        };
        state.bind_history(&graph);
        state.push_active_undo(graph.extra_graphs[0].graph.as_ref());
        graph.delete_event_graph("Events");

        assert!(!state.undo_active(&mut graph));
        assert_eq!(graph.name, "Actor");
        assert!(graph.extra_graphs.is_empty());
    }

    #[test]
    fn switching_assets_discards_history_before_undo() {
        let mut state = BlueprintEditorState::default();
        let graph = BlueprintGraph::new("FirstActor");
        state.bind_history(&graph);
        state.push_root_undo(&graph);

        let mut other_graph = BlueprintGraph::new("SecondActor");
        assert!(!state.undo_active(&mut other_graph));
        assert_eq!(other_graph.name, "SecondActor");
    }
}
