//! Full Unreal Engine 5-Style Blueprint Visual Scripting Editor.
//!
//! Features:
//! - Drag a Pin (Output or Input) and release on another Pin to connect, OR release on empty canvas
//!   to immediately open the searchable UE5 "All Actions" Node Menu and auto-connect the chosen node!
//! - Drag Nodes smoothly from anywhere on the node body or header, with optional Grid Snap & Zoom.
//! - Create, Select, Resize, Recolor, and Drag UE5 Comment Boxes (shortcut `C`, drags enclosed nodes!).
//! - Right-Click empty canvas for categorized searchable Node Palette with smooth fade-in animation.
//! - Full 65+ Game-Dev Node Library (Events, Flow, Gate/Loops/Switch, Vars/Arrays, Math/Vec3/String,
//!   World/Actors, Combat/Damage, Physics, Animation, AI, HUD/UI, Audio, Save/Load, Hooks).

use crate::blueprint_palette::{pin_color, pin_short_badge, pins_compatible};
use crate::theme;
use egui::{Color32, Pos2, Rounding, Vec2};
use engine_core::EngineContext;
use engine_scripting::{
    BlueprintComponentKind, BlueprintGraph, BlueprintNodeKind, BlueprintVariable, CompileStatus,
    NodeId, PinType,
};
use std::path::Path;

mod canvas;
mod class_settings;
mod details;
use canvas::draw_bp_canvas;
use details::draw_bp_details_panel;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActiveGraphTab {
    Viewport,
    EventGraph,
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
    pub viewport_state: crate::blueprint_viewport::BlueprintViewportState,
    pub show_minimap: bool,
    pub find_query: String,
    /// When `false` (e.g. UMG Widget Blueprints), the 3D Viewport tab is hidden and disabled.
    pub allow_viewport: bool,
    /// Per-Blueprint Editor Undo/Redo history (`Ctrl+Z` / `Ctrl+Y`).
    pub undo_stack: Vec<BlueprintGraph>,
    pub redo_stack: Vec<BlueprintGraph>,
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
            viewport_state: crate::blueprint_viewport::BlueprintViewportState::default(),
            show_minimap: true,
            find_query: String::new(),
            allow_viewport: true,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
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

    /// Saves a snapshot of the active Blueprint graph before any destructive or layout edit.
    pub fn push_undo(&mut self, graph: &BlueprintGraph) {
        self.undo_stack.push(graph.clone());
        if self.undo_stack.len() > 64 {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

    /// Restores the previous Blueprint snapshot (`Ctrl+Z`).
    pub fn undo(&mut self, graph: &mut BlueprintGraph) -> bool {
        if let Some(prev) = self.undo_stack.pop() {
            self.redo_stack.push(graph.clone());
            *graph = prev;
            self.dragging_pin = None;
            self.node_menu = None;
            true
        } else {
            false
        }
    }

    /// Re-applies an undone Blueprint snapshot (`Ctrl+Y` / `Ctrl+Shift+Z`).
    pub fn redo(&mut self, graph: &mut BlueprintGraph) -> bool {
        if let Some(next) = self.redo_stack.pop() {
            self.undo_stack.push(graph.clone());
            *graph = next;
            self.dragging_pin = None;
            self.node_menu = None;
            true
        } else {
            false
        }
    }

    /// Undo on whichever sub-graph tab (`EventGraph`, `Function`, or `Macro`) is currently active.
    pub fn undo_active(&mut self, root: &mut BlueprintGraph) -> bool {
        let tab = self.active_tab.clone();
        let active = active_graph_mut(root, &tab);
        self.undo(active)
    }

    /// Redo on whichever sub-graph tab (`EventGraph`, `Function`, or `Macro`) is currently active.
    pub fn redo_active(&mut self, root: &mut BlueprintGraph) -> bool {
        let tab = self.active_tab.clone();
        let active = active_graph_mut(root, &tab);
        self.redo(active)
    }

    /// Clears undo/redo history (called when switching Blueprint assets or sub-graph tabs).
    pub fn clear_undo_history(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
    }
}

/// Helper to get mutable reference to whichever graph tab is currently open (`EventGraph`, `Function`, or `Macro`).
pub(super) fn active_graph_mut<'a>(root: &'a mut BlueprintGraph, tab: &ActiveGraphTab) -> &'a mut BlueprintGraph {
    match tab {
        ActiveGraphTab::Viewport | ActiveGraphTab::EventGraph => root,
        ActiveGraphTab::Function(name) => {
            if let Some(idx) = root.functions.iter().position(|f| f.name == *name) {
                &mut root.functions[idx].graph
            } else {
                root
            }
        }
        ActiveGraphTab::Macro(name) => {
            if let Some(idx) = root.macros.iter().position(|m| m.name == *name) {
                &mut root.macros[idx].graph
            } else {
                root
            }
        }
    }
}

/// Auto-connects a newly spawned node to `from_pin` if a compatible pin exists.
pub(super) fn auto_connect_dragged_pin(graph: &mut BlueprintGraph, from: &DraggedPin, new_node_id: NodeId) {
    let Some(kind) = graph.nodes.get(&new_node_id).map(|n| n.kind.clone()) else {
        return;
    };
    let (in_pins, out_pins) = kind.pins();
    if from.is_output {
        if let Some(target_in) = in_pins.iter().find(|p| pins_compatible(from.pin_type, p.pin_type)) {
            graph.connect(from.node_id, &from.pin_name, new_node_id, target_in.name);
        }
    } else if let Some(target_out) = out_pins.iter().find(|p| pins_compatible(p.pin_type, from.pin_type)) {
        graph.connect(new_node_id, target_out.name, from.node_id, &from.pin_name);
    }
}

pub fn draw_blueprint_editor(
    ui: &mut egui::Ui,
    graph: &mut BlueprintGraph,
    state: &mut BlueprintEditorState,
    ctx: &EngineContext,
) {
    // Validate active tab still exists & ensure UE5 default Components exist on Actor Blueprints
    if state.allow_viewport {
        graph.ensure_default_components();
    } else if state.active_tab == ActiveGraphTab::Viewport {
        state.active_tab = ActiveGraphTab::EventGraph;
    }
    match &state.active_tab {
        ActiveGraphTab::Function(n) if !graph.functions.iter().any(|f| f.name == *n) => {
            state.active_tab = ActiveGraphTab::EventGraph;
        }
        ActiveGraphTab::Macro(n) if !graph.macros.iter().any(|m| m.name == *n) => {
            state.active_tab = ActiveGraphTab::EventGraph;
        }
        _ => {}
    }

    // Keyboard shortcuts (when not typing in a text field)
    // Note: `Ctrl+Z` / `Ctrl+Y` / `Ctrl+Shift+Z` are handled globally in `EditorApp::perform_undo/redo`
    // so they never conflict with Level World undo and always show a toast notification.
    if !ui.ctx().wants_keyboard_input() {
        // Delete selected Node or Comment
        if ui.input(|i| i.key_pressed(egui::Key::Delete)) {
            match state.selection {
                BpSelection::Node(nid) => {
                    let active = active_graph_mut(graph, &state.active_tab);
                    state.push_undo(active);
                    active.nodes.remove(&nid);
                    active.links.retain(|l| l.from_node != nid && l.to_node != nid);
                    graph.compile_report.status = CompileStatus::Dirty;
                    state.selection = BpSelection::ClassDefaults;
                }
                BpSelection::Comment(cid) => {
                    let active = active_graph_mut(graph, &state.active_tab);
                    state.push_undo(active);
                    active.comments.retain(|c| c.id != cid);
                    state.selection = BpSelection::ClassDefaults;
                }
                BpSelection::Component(cid) => {
                    state.push_undo(graph);
                    if graph.remove_component(cid) {
                        state.selection = graph
                            .components
                            .first()
                            .map(|c| BpSelection::Component(c.id))
                            .unwrap_or(BpSelection::ClassDefaults);
                    }
                }
                _ => {}
            }
        }
        // `C` shortcut -> Create UE5 Comment Box around selected node (or at center)
        if ui.input(|i| i.key_pressed(egui::Key::C) && !i.modifiers.ctrl && !i.modifiers.alt) {
            let sel_node_pos = match state.selection {
                BpSelection::Node(nid) => active_graph_mut(graph, &state.active_tab)
                    .nodes
                    .get(&nid)
                    .map(|n| n.position),
                _ => None,
            };
            let active = active_graph_mut(graph, &state.active_tab);
            state.push_undo(active);
            let (pos, size) = if let Some(p) = sel_node_pos {
                ([p[0] - 24.0, p[1] - 42.0], [260.0, 150.0])
            } else {
                ([80.0 - state.pan_offset.x / state.zoom, 40.0 - state.pan_offset.y / state.zoom], [320.0, 175.0])
            };
            active.add_comment("New Comment", pos, size, [48, 102, 168]);
            if let Some(last) = active.comments.last() {
                state.selection = BpSelection::Comment(last.id);
            }
        }
        // `Ctrl+D` -> Duplicate selected node
        if ui.input(|i| i.key_pressed(egui::Key::D) && i.modifiers.ctrl) {
            if let BpSelection::Node(nid) = state.selection {
                let active = active_graph_mut(graph, &state.active_tab);
                if let Some(orig) = active.nodes.get(&nid).cloned() {
                    state.push_undo(active);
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
        // `Escape` -> Cancel wire drag / close node menu
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            state.dragging_pin = None;
            state.node_menu = None;
        }
    }

    // 1. TOP UE5 BLUEPRINT TOOLBAR
    egui::Frame::none()
        .fill(theme::UE5_BG_DARK)
        .inner_margin(egui::Margin::symmetric(6.0, 4.0))
        .rounding(Rounding::same(4.0))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                // UE5 Compile Button with Status Badge
                let (comp_txt, comp_col) = match graph.compile_report.status {
                    CompileStatus::UpToDate => ("✓ Compile", theme::UE5_ADD_GREEN),
                    CompileStatus::Dirty => ("! Compile", Color32::from_rgb(195, 138, 32)),
                    CompileStatus::Error => ("✕ Compile", theme::UE5_AXIS_X),
                };
                if ui.add(egui::Button::new(egui::RichText::new(comp_txt).color(Color32::WHITE).strong()).fill(comp_col)).clicked() {
                    let rep = graph.compile();
                    ctx.logger.info("Blueprint", rep.messages.join(" | "));
                }

                if ui.button("Save").on_hover_text("Save Blueprint to blueprints/<name>.bp.json").clicked() {
                    if let Ok(text) = serde_json::to_string_pretty(graph) {
                        let _ = std::fs::create_dir_all("blueprints");
                        let path = format!("blueprints/{}.bp.json", graph.name);
                        let _ = std::fs::write(Path::new(&path), text);
                        ctx.logger.info("Blueprint", format!("Saved {}", path));
                    }
                }
                if ui.button("Load").clicked() {
                    let path = format!("blueprints/{}.bp.json", graph.name);
                    if let Ok(text) = std::fs::read_to_string(Path::new(&path)) {
                        if let Ok(loaded) = serde_json::from_str::<BlueprintGraph>(&text) {
                            *graph = loaded;
                            state.selection = BpSelection::ClassDefaults;
                            state.dragging_pin = None;
                            state.node_menu = None;
                            ctx.logger.info("Blueprint", format!("Loaded {}", path));
                        }
                    }
                }

                ui.separator();
                let can_undo = !state.undo_stack.is_empty();
                let can_redo = !state.redo_stack.is_empty();
                if ui
                    .add_enabled(can_undo, egui::Button::new("↩"))
                    .on_hover_text("Annulla modifica Blueprint (Ctrl+Z)")
                    .clicked()
                {
                    state.undo_active(graph);
                }
                if ui
                    .add_enabled(can_redo, egui::Button::new("↪"))
                    .on_hover_text("Ripeti modifica Blueprint (Ctrl+Y)")
                    .clicked()
                {
                    state.redo_active(graph);
                }
                ui.separator();
                if ui.add(egui::Button::new("▶ BeginPlay").fill(theme::UE5_PLAY_GREEN)).clicked() {
                    graph.compile();
                    graph.execute_event("BeginPlay", 0.016, ctx);
                }
                if ui.button("+ Comment (C)").on_hover_text("Wrap selected node or add Comment Box (Shortcut: C)").clicked() {
                    let sel_pos = match state.selection {
                        BpSelection::Node(nid) => active_graph_mut(graph, &state.active_tab).nodes.get(&nid).map(|n| n.position),
                        _ => None,
                    };
                    let active = active_graph_mut(graph, &state.active_tab);
                    state.push_undo(active);
                    let (pos, sz) = if let Some(p) = sel_pos {
                        ([p[0] - 24.0, p[1] - 42.0], [260.0, 150.0])
                    } else {
                        ([60.0 - state.pan_offset.x / state.zoom, 30.0 - state.pan_offset.y / state.zoom], [320.0, 170.0])
                    };
                    active.add_comment("Comment Block", pos, sz, [45, 95, 160]);
                    if let Some(last) = active.comments.last() {
                        state.selection = BpSelection::Comment(last.id);
                    }
                }
                ui.checkbox(&mut state.snap_to_grid, "Snap");
                ui.checkbox(&mut state.show_minimap, "Minimap");
                if ui.small_button("Auto-Layout").on_hover_text("Arrange nodes cleanly in UE5 columns").clicked() {
                    let active = active_graph_mut(graph, &state.active_tab);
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
                if ui.small_button(format!("{}%", (state.zoom * 100.0) as i32)).on_hover_text("Reset Zoom & Pan").clicked() {
                    state.zoom = 1.0;
                    state.pan_offset = Vec2::ZERO;
                }
                let cd_sel = state.selection == BpSelection::ClassDefaults;
                if ui.selectable_label(cd_sel, "Class Defaults").clicked() {
                    state.selection = BpSelection::ClassDefaults;
                }
                let cs_sel = state.selection == BpSelection::ClassSettings;
                if ui
                    .selectable_label(cs_sel, "⚙ Class Settings")
                    .on_hover_text("Gerarchia Parent Class, Child Blueprint e Interfacce BPI")
                    .clicked()
                {
                    state.selection = BpSelection::ClassSettings;
                }
                if ui
                    .small_button(
                        egui::RichText::new(format!("Parent: {}", graph.parent_class))
                            .color(Color32::from_rgb(130, 205, 255)),
                    )
                    .on_hover_text("Clicca per cambiare Parent Class o creare un Child Blueprint")
                    .clicked()
                {
                    state.selection = BpSelection::ClassSettings;
                }
                ui.add_sized(
                    [130.0, 20.0],
                    egui::TextEdit::singleline(&mut state.find_query).hint_text("Find node..."),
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

                if let Some(ref dp) = state.dragging_pin {
                    ui.separator();
                    ui.colored_label(
                        pin_color(dp.pin_type),
                        format!("Dragging [{}] — drop on Pin or empty canvas to add node!", dp.pin_name),
                    );
                }
            });
        });

    ui.add_space(4.0);

    // Compute responsive 3-column dimensions (leaving room for bottom Compiler Results bar)
    let avail = ui.available_size();
    let body_h = (avail.y - 30.0).max(240.0);
    let left_w = (avail.x * 0.22).clamp(160.0, 210.0);
    let right_w = (avail.x * 0.25).clamp(185.0, 240.0);
    let center_w = (avail.x - left_w - right_w - 28.0).max(220.0);

    // Queue for dropping nodes from My Blueprint panel onto the active graph
    let mut spawn_node_req: Option<(String, BlueprintNodeKind)> = None;

    ui.horizontal_top(|ui| {
        // 2. LEFT COLUMN: UE5 "COMPONENTS" + "MY BLUEPRINT" PANEL
        ui.allocate_ui_with_layout(
            Vec2::new(left_w, body_h),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                ui.set_max_width(left_w);

                // 2.0 UE5 COMPONENTS HIERARCHY PANEL (with "+ Add" Component Menu!)
                if state.allow_viewport {
                    ui.horizontal(|ui| {
                        ui.small(egui::RichText::new("COMPONENTS").strong().color(Color32::from_rgb(205, 214, 228)));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let add_btn = egui::RichText::new("+ Add")
                                .small()
                                .strong()
                                .color(Color32::WHITE);
                            ui.scope(|ui| {
                                ui.visuals_mut().widgets.inactive.weak_bg_fill = theme::UE5_ADD_GREEN;
                                ui.visuals_mut().widgets.hovered.weak_bg_fill = Color32::from_rgb(56, 168, 92);
                                ui.menu_button(add_btn, |ui| {
                                    ui.set_min_width(185.0);
                                    ui.small(
                                        egui::RichText::new("Aggiungi Componente UE5")
                                            .strong()
                                            .color(theme::UE5_ACCENT),
                                    );
                                    ui.separator();
                                    let parent_id = match state.selection {
                                        BpSelection::Component(cid) => Some(cid),
                                        _ => graph.components.first().map(|c| c.id),
                                    };
                                    for &kind in BlueprintComponentKind::addable_kinds() {
                                        let lbl = format!("{}  {}", kind.icon(), kind.display_name());
                                        if ui.button(lbl).clicked() {
                                            state.push_undo(graph);
                                            let new_id = graph.add_component(kind, parent_id);
                                            state.selection = BpSelection::Component(new_id);
                                            ui.close_menu();
                                        }
                                    }
                                });
                            });
                        });
                    });
                    ui.add_space(2.0);
                    let comp_box_h = (body_h * 0.34).clamp(105.0, 210.0);
                    egui::Frame::none()
                        .fill(Color32::from_rgb(22, 25, 31))
                        .stroke(egui::Stroke::new(1.0_f32, Color32::from_rgb(48, 54, 66)))
                        .rounding(Rounding::same(4.0))
                        .inner_margin(egui::Margin::same(4.0))
                        .show(ui, |ui| {
                            egui::ScrollArea::vertical()
                                .id_salt("ue5_bp_components_scroll")
                                .max_height(comp_box_h)
                                .show(ui, |ui| {
                                    let mut del_comp: Option<u64> = None;
                                    let root_id = graph.components.first().map(|c| c.id);
                                    let comps_snap: Vec<(u64, String, BlueprintComponentKind, Option<u64>, bool)> = graph
                                        .components
                                        .iter()
                                        .map(|c| (c.id, c.name.clone(), c.kind, c.parent_id, c.visible))
                                        .collect();
                                    for (cid, cname, ckind, parent_id, is_vis) in comps_snap {
                                        let is_root = root_id == Some(cid);
                                        let depth = if is_root {
                                            0
                                        } else if parent_id == root_id || parent_id.is_none() {
                                            1
                                        } else {
                                            2
                                        };
                                        let is_sel = state.selection == BpSelection::Component(cid);
                                        ui.horizontal(|ui| {
                                            if depth > 0 {
                                                ui.add_space(depth as f32 * 10.0);
                                            }
                                            let lbl = format!("{} {}", ckind.icon(), cname);
                                            if ui
                                                .selectable_label(
                                                    is_sel,
                                                    egui::RichText::new(lbl).small().color(if is_sel {
                                                        Color32::WHITE
                                                    } else if is_vis {
                                                        Color32::from_rgb(200, 208, 220)
                                                    } else {
                                                        Color32::from_rgb(115, 122, 134)
                                                    }),
                                                )
                                                .clicked()
                                            {
                                                state.selection = BpSelection::Component(cid);
                                            }
                                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                if !is_root
                                                    && ui
                                                        .small_button("✕")
                                                        .on_hover_text("Rimuovi componente (Del)")
                                                        .clicked()
                                                {
                                                    del_comp = Some(cid);
                                                }
                                                let eye = if is_vis { "👁" } else { "—" };
                                                if ui
                                                    .small_button(eye)
                                                    .on_hover_text("Mostra/Nascondi nella Viewport")
                                                    .clicked()
                                                {
                                                    if let Some(c) = graph.components.iter_mut().find(|c| c.id == cid) {
                                                        c.visible = !c.visible;
                                                    }
                                                }
                                            });
                                        });
                                    }
                                    if let Some(cid) = del_comp {
                                        state.push_undo(graph);
                                        if graph.remove_component(cid) && state.selection == BpSelection::Component(cid) {
                                            state.selection = root_id
                                                .map(BpSelection::Component)
                                                .unwrap_or(BpSelection::ClassDefaults);
                                        }
                                    }
                                });
                        });
                    ui.add_space(6.0);
                }

                ui.small("MY BLUEPRINT");
                ui.separator();

                egui::ScrollArea::vertical().id_salt("ue5_my_bp_scroll").show(ui, |ui| {
                    // 2a. GRAPHS
                    egui::CollapsingHeader::new("Graphs").default_open(true).show(ui, |ui| {
                        if state.allow_viewport {
                            let is_vp = state.active_tab == ActiveGraphTab::Viewport;
                            if ui.selectable_label(is_vp, "  🧊 Viewport").clicked() {
                                state.active_tab = ActiveGraphTab::Viewport;
                                state.dragging_pin = None;
                                state.node_menu = None;
                            }
                        }
                        let is_ev = state.active_tab == ActiveGraphTab::EventGraph;
                        if ui.selectable_label(is_ev, "  📐 EventGraph").clicked() {
                            state.active_tab = ActiveGraphTab::EventGraph;
                            state.dragging_pin = None;
                            state.node_menu = None;
                        }
                    });

                    // 2b. FUNCTIONS (+)
                    ui.horizontal(|ui| {
                        ui.strong("Functions");
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("+").on_hover_text("Create New Function").clicked() {
                                let name = format!("NewFunction_{}", graph.functions.len() + 1);
                                graph.add_function(name.clone());
                                state.active_tab = ActiveGraphTab::Function(name.clone());
                                state.selection = BpSelection::Function(name);
                            }
                        });
                    });
                    let fn_names: Vec<String> = graph.functions.iter().map(|f| f.name.clone()).collect();
                    let mut del_fn = None;
                    for fname in fn_names {
                        ui.horizontal(|ui| {
                            ui.colored_label(Color32::from_rgb(72, 145, 235), "f");
                            let sel = state.selection == BpSelection::Function(fname.clone())
                                || state.active_tab == ActiveGraphTab::Function(fname.clone());
                            if ui.selectable_label(sel, &fname).clicked() {
                                state.active_tab = ActiveGraphTab::Function(fname.clone());
                                state.selection = BpSelection::Function(fname.clone());
                                state.dragging_pin = None;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.small_button("x").clicked() {
                                    del_fn = Some(fname.clone());
                                }
                                if ui.small_button("Call").on_hover_text("Drop CallFunction node").clicked() {
                                    spawn_node_req = Some((
                                        format!("Call {}", fname),
                                        BlueprintNodeKind::CallFunction { function_name: fname.clone() },
                                    ));
                                }
                            });
                        });
                    }
                    if let Some(df) = del_fn {
                        graph.functions.retain(|f| f.name != df);
                        graph.compile_report.status = CompileStatus::Dirty;
                    }
                    ui.add_space(4.0);

                    // 2b-bis. INTERFACES (UE5 BPI — Decoupled Blueprint Communication!)
                    ui.horizontal(|ui| {
                        ui.strong("Interfaces (BPI)");
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .small_button("⚙")
                                .on_hover_text("Aggiungi/Gestisci Interfacce in Class Settings")
                                .clicked()
                            {
                                state.selection = BpSelection::ClassSettings;
                            }
                        });
                    });
                    if graph.implemented_interfaces.is_empty() {
                        ui.small(
                            egui::RichText::new("  Nessuna (clicca Class Settings)")
                                .color(Color32::from_rgb(130, 138, 152)),
                        );
                    } else {
                        let ifaces = graph.implemented_interfaces.clone();
                        let reg_ifaces = ctx.classes.read().interfaces.clone();
                        for iname in &ifaces {
                            ui.small(
                                egui::RichText::new(format!("  🔌 {}", iname))
                                    .strong()
                                    .color(Color32::from_rgb(86, 214, 224)),
                            );
                            if let Some(bpi) = reg_ifaces.get(iname) {
                                for m in &bpi.methods {
                                    ui.horizontal(|ui| {
                                        ui.add_space(12.0);
                                        ui.small(&m.name);
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if ui
                                                    .small_button("+Ev")
                                                    .on_hover_text("Aggiungi Event OnInterfaceMessage al grafo")
                                                    .clicked()
                                                {
                                                    state.active_tab = ActiveGraphTab::EventGraph;
                                                    spawn_node_req = Some((
                                                        format!("Event {}::{}", iname, m.name),
                                                        BlueprintNodeKind::EventOnInterfaceMessage {
                                                            interface_name: iname.clone(),
                                                            function_name: m.name.clone(),
                                                        },
                                                    ));
                                                }
                                                if ui
                                                    .small_button("Msg")
                                                    .on_hover_text("Aggiungi SendInterfaceMessage (disaccoppiato)")
                                                    .clicked()
                                                {
                                                    state.active_tab = ActiveGraphTab::EventGraph;
                                                    spawn_node_req = Some((
                                                        format!("Send {}::{}", iname, m.name),
                                                        BlueprintNodeKind::SendInterfaceMessage {
                                                            interface_name: iname.clone(),
                                                            function_name: m.name.clone(),
                                                            target_entity: String::new(),
                                                        },
                                                    ));
                                                }
                                            },
                                        );
                                    });
                                }
                            }
                        }
                    }
                    ui.add_space(4.0);

                    // 2c. MACROS (+)
                    ui.horizontal(|ui| {
                        ui.strong("Macros");
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("+").on_hover_text("Create New Macro").clicked() {
                                let name = format!("NewMacro_{}", graph.macros.len() + 1);
                                graph.add_macro(name.clone());
                                state.active_tab = ActiveGraphTab::Macro(name.clone());
                                state.selection = BpSelection::Macro(name);
                            }
                        });
                    });
                    let mac_names: Vec<String> = graph.macros.iter().map(|m| m.name.clone()).collect();
                    let mut del_mac = None;
                    for mname in mac_names {
                        ui.horizontal(|ui| {
                            ui.colored_label(Color32::from_rgb(165, 175, 190), "M");
                            let sel = state.selection == BpSelection::Macro(mname.clone())
                                || state.active_tab == ActiveGraphTab::Macro(mname.clone());
                            if ui.selectable_label(sel, &mname).clicked() {
                                state.active_tab = ActiveGraphTab::Macro(mname.clone());
                                state.selection = BpSelection::Macro(mname.clone());
                                state.dragging_pin = None;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.small_button("x").clicked() {
                                    del_mac = Some(mname.clone());
                                }
                                if ui.small_button("Call").on_hover_text("Drop CallMacro node").clicked() {
                                    spawn_node_req = Some((
                                        format!("Macro {}", mname),
                                        BlueprintNodeKind::CallMacro { macro_name: mname.clone() },
                                    ));
                                }
                            });
                        });
                    }
                    if let Some(dm) = del_mac {
                        graph.macros.retain(|m| m.name != dm);
                        graph.compile_report.status = CompileStatus::Dirty;
                    }
                    ui.add_space(4.0);

                    // 2d. VARIABLES (+)
                    ui.horizontal(|ui| {
                        ui.strong("Variables");
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("+").on_hover_text("Create New Typed Variable").clicked() {
                                let vname = format!("NewVar_{}", graph.var_defs.len() + 1);
                                graph.add_variable(BlueprintVariable::new(vname.clone(), PinType::Float));
                                state.selection = BpSelection::Variable(vname);
                            }
                        });
                    });
                    let vars_snap: Vec<(String, PinType, bool)> = graph
                        .var_defs
                        .iter()
                        .map(|v| (v.name.clone(), v.var_type, v.instance_editable))
                        .collect();
                    for (vname, vtype, editable) in vars_snap {
                        ui.horizontal(|ui| {
                            ui.colored_label(pin_color(vtype), format!("[{}]", pin_short_badge(vtype)));
                            let sel = state.selection == BpSelection::Variable(vname.clone());
                            if ui.selectable_label(sel, &vname).clicked() {
                                state.selection = BpSelection::Variable(vname.clone());
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.small_button("Set").clicked() {
                                    spawn_node_req = Some((
                                        format!("Set {}", vname),
                                        BlueprintNodeKind::SetVariable { name: vname.clone() },
                                    ));
                                }
                                if ui.small_button("Get").clicked() {
                                    spawn_node_req = Some((
                                        format!("Get {}", vname),
                                        BlueprintNodeKind::GetVariable { name: vname.clone() },
                                    ));
                                }
                                let eye = if editable { "O" } else { "-" };
                                if ui.small_button(eye).on_hover_text("Toggle Instance Editable").clicked() {
                                    if let Some(vd) = graph.var_defs.iter_mut().find(|v| v.name == vname) {
                                        vd.instance_editable = !vd.instance_editable;
                                    }
                                }
                            });
                        });
                    }
                    ui.add_space(4.0);

                    // 2e. EVENT DISPATCHERS (+)
                    ui.horizontal(|ui| {
                        ui.strong("Dispatchers");
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("+").on_hover_text("Create New Event Dispatcher").clicked() {
                                let dname = format!("OnEvent_{}", graph.dispatchers.len() + 1);
                                graph.add_dispatcher(dname);
                            }
                        });
                    });
                    let disp_names: Vec<String> = graph.dispatchers.iter().map(|d| d.name.clone()).collect();
                    for dname in disp_names {
                        ui.horizontal(|ui| {
                            ui.colored_label(Color32::from_rgb(205, 95, 165), "⚡");
                            ui.small(&dname);
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.small_button("Call").clicked() {
                                    spawn_node_req = Some((
                                        format!("Call {}", dname),
                                        BlueprintNodeKind::CallDispatcher { dispatcher_name: dname.clone() },
                                    ));
                                }
                            });
                        });
                    }
                });
            },
        );

        ui.separator();

        // 3. CENTER COLUMN: TABBED GRAPH CANVAS + PIN-DRAG ACTION MENU
        ui.allocate_ui_with_layout(
            Vec2::new(center_w, body_h),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                // Graph Tabs Bar (UE5: Viewport | EventGraph | Functions | Macros)
                egui::Frame::none()
                    .fill(theme::UE5_BG_DARKEST)
                    .inner_margin(egui::Margin::symmetric(6.0, 3.0))
                    .rounding(Rounding::same(3.0))
                    .show(ui, |ui| {
                        ui.set_min_width((center_w - 12.0).max(120.0));
                        ui.horizontal(|ui| {
                            if state.allow_viewport {
                                let is_vp = state.active_tab == ActiveGraphTab::Viewport;
                                let vp_btn = egui::Button::new(
                                    egui::RichText::new("🧊 Viewport")
                                        .color(if is_vp { Color32::WHITE } else { Color32::from_rgb(190, 198, 210) })
                                        .strong(),
                                )
                                .fill(if is_vp { theme::UE5_ACCENT } else { theme::UE5_HEADER });
                                if ui.add(vp_btn).clicked() {
                                    state.active_tab = ActiveGraphTab::Viewport;
                                    state.dragging_pin = None;
                                    state.node_menu = None;
                                }
                            }

                            let is_ev = state.active_tab == ActiveGraphTab::EventGraph;
                            let ev_btn = egui::Button::new(
                                egui::RichText::new("📐 EventGraph")
                                    .color(if is_ev { Color32::WHITE } else { Color32::from_rgb(190, 198, 210) })
                                    .strong(),
                            )
                            .fill(if is_ev { theme::UE5_ACCENT } else { theme::UE5_HEADER });
                            if ui.add(ev_btn).clicked() {
                                if state.active_tab != ActiveGraphTab::EventGraph {
                                    state.clear_undo_history();
                                }
                                state.active_tab = ActiveGraphTab::EventGraph;
                                state.dragging_pin = None;
                                state.node_menu = None;
                            }

                            let fns: Vec<String> = graph.functions.iter().map(|f| f.name.clone()).collect();
                            for fn_name in fns {
                                let active = state.active_tab == ActiveGraphTab::Function(fn_name.clone());
                                if ui.selectable_label(active, format!("f {}", fn_name)).clicked() {
                                    if !active {
                                        state.clear_undo_history();
                                    }
                                    state.active_tab = ActiveGraphTab::Function(fn_name);
                                    state.dragging_pin = None;
                                    state.node_menu = None;
                                }
                            }
                            let macs: Vec<String> = graph.macros.iter().map(|m| m.name.clone()).collect();
                            for m_name in macs {
                                let active = state.active_tab == ActiveGraphTab::Macro(m_name.clone());
                                if ui.selectable_label(active, format!("M {}", m_name)).clicked() {
                                    if !active {
                                        state.clear_undo_history();
                                    }
                                    state.active_tab = ActiveGraphTab::Macro(m_name);
                                    state.dragging_pin = None;
                                    state.node_menu = None;
                                }
                            }
                        });
                    });
                ui.add_space(2.0);

                let ctx_fns: Vec<String> = graph.functions.iter().map(|f| f.name.clone()).collect();
                let ctx_macs: Vec<String> = graph.macros.iter().map(|m| m.name.clone()).collect();
                let ctx_vars: Vec<String> = graph.var_defs.iter().map(|v| v.name.clone()).collect();
                let ctx_disps: Vec<String> = graph.dispatchers.iter().map(|d| d.name.clone()).collect();

                let active_g = active_graph_mut(graph, &state.active_tab);

                // Fulfill any node drop from My Blueprint panel
                if let Some((title, kind)) = spawn_node_req.take() {
                    state.push_undo(active_g);
                    let pos = [
                        (140.0 - state.pan_offset.x) / state.zoom + (active_g.nodes.len() as f32 * 24.0) % 220.0,
                        (80.0 - state.pan_offset.y) / state.zoom + (active_g.nodes.len() as f32 * 20.0) % 140.0,
                    ];
                    let nid = active_g.add_node(title, pos, kind);
                    state.selection = BpSelection::Node(nid);
                }

                let canvas_h = (body_h - 34.0).max(180.0);
                if state.active_tab == ActiveGraphTab::Viewport {
                    let mut sel_comp = match state.selection {
                        BpSelection::Component(cid) => Some(cid),
                        _ => None,
                    };
                    crate::blueprint_viewport::draw_blueprint_3d_viewport(
                        ui,
                        graph,
                        &mut sel_comp,
                        Vec2::new(center_w, canvas_h),
                        &mut state.viewport_state,
                        ctx,
                    );
                    if let Some(cid) = sel_comp {
                        if state.selection != BpSelection::Component(cid) {
                            state.selection = BpSelection::Component(cid);
                        }
                    }
                } else {
                    draw_bp_canvas(
                        ui,
                        active_g,
                        state,
                        Vec2::new(center_w, canvas_h),
                        &ctx_fns,
                        &ctx_macs,
                        &ctx_vars,
                        &ctx_disps,
                    );
                }
            },
        );

        ui.separator();

        // 4. RIGHT COLUMN: UE5 CONTEXT-SENSITIVE DETAILS PANEL
        ui.allocate_ui_with_layout(
            Vec2::new(right_w, body_h),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                ui.set_max_width(right_w);
                ui.small("DETAILS");
                ui.separator();
                egui::ScrollArea::vertical().id_salt("ue5_bp_details_scroll").show(ui, |ui| {
                    draw_bp_details_panel(ui, graph, state, ctx);
                });
            },
        );
    });

    // 5. BOTTOM STRIP: UE5 COMPILER RESULTS
    ui.separator();
    ui.horizontal(|ui| {
        let (lbl, col) = match graph.compile_report.status {
            CompileStatus::UpToDate => ("Compiler Results [OK]:", theme::UE5_PLAY_GREEN),
            CompileStatus::Dirty => ("Compiler Results [Dirty]:", Color32::from_rgb(235, 180, 50)),
            CompileStatus::Error => ("Compiler Results [ERROR]:", theme::UE5_AXIS_X),
        };
        ui.colored_label(col, egui::RichText::new(lbl).small().strong());
        let summary = graph
            .compile_report
            .messages
            .first()
            .map(|s| s.as_str())
            .unwrap_or("Ready");
        ui.small(summary);
    });
}

