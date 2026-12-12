//! Authentic Unreal Engine 5 Top Document Tab System (`app/editor_tabs.rs`).
//! Every major asset editor (Blueprint, Widget Blueprint, Project & Engine Settings, Material Editor,
//! MetaSound, Behavior Tree) opens as a docked tab right next to the Level Tab in the top strip,
//! occupying 100% of the workspace between the UE5 Tab Bar and the Bottom Status Bar — zero floating
//! window overlap, 1-click tab switching, and individual `×` close buttons just like UE5!

use crate::{
    blueprint_editor, material_editor, metasound, theme, ui_designer, DetachablePanel, EditorApp,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum EditorTab {
    Level,
    Blueprint(String),
    WidgetBlueprint(String),
    EngineSettings,
    MaterialEditor,
    MetaSound,
    NiagaraVfx,
    AnimBlueprint,
    StaticMeshEditor(String),
    BehaviorTree,
    DialogueEditor(String),
    QuestEditor(String),
    NpcAndTargetingEditor,
    InputActionEditor(String),
    InputMappingContextEditor(String),
}

impl EditorTab {
    pub(crate) fn title(&self, level_name: &str) -> String {
        match self {
            Self::Level => level_name.to_string(),
            Self::Blueprint(name) => format!("📘 {}", name),
            Self::WidgetBlueprint(name) => format!("🖼 {}", name),
            Self::EngineSettings => "⚙ Project Settings".into(),
            Self::MaterialEditor => "🎨 Material Editor".into(),
            Self::MetaSound => "🎵 MetaSound".into(),
            Self::NiagaraVfx => "✨ Niagara VFX".into(),
            Self::AnimBlueprint => "🦴 ABP_BaseCharacter".into(),
            Self::StaticMeshEditor(name) => format!("🧊 {}", name),
            Self::BehaviorTree => "🧠 Behavior Tree".into(),
            Self::DialogueEditor(name) => format!("💬 {}", name),
            Self::QuestEditor(name) => format!("📜 {}", name),
            Self::NpcAndTargetingEditor => "🧑 NPC & Targeting".into(),
            Self::InputActionEditor(name) => format!("🎮 {}", name),
            Self::InputMappingContextEditor(name) => format!("🗺 {}", name),
        }
    }

    pub(crate) fn is_closable(&self) -> bool {
        !matches!(self, Self::Level)
    }
}

impl EditorApp {
    /// Opens a UE5 Document Tab in the top strip (or activates it if already open).
    pub(crate) fn open_editor_tab(&mut self, tab: EditorTab) {
        match &tab {
            EditorTab::Blueprint(name) => self.active_blueprint_name = name.clone(),
            EditorTab::WidgetBlueprint(name) => self.active_widget_name = name.clone(),
            _ => {}
        }
        if !self.open_tabs.contains(&tab) {
            self.open_tabs.push(tab.clone());
        }
        self.active_tab = tab;
    }

    /// Closes a UE5 Document Tab (never closes Level) and switches cleanly to the previous tab.
    pub(crate) fn close_editor_tab(&mut self, tab: &EditorTab) {
        if !tab.is_closable() {
            return;
        }
        if let Some(pos) = self.open_tabs.iter().position(|t| t == tab) {
            self.open_tabs.remove(pos);
            if &self.active_tab == tab {
                self.active_tab = self
                    .open_tabs
                    .get(pos.saturating_sub(1))
                    .cloned()
                    .unwrap_or(EditorTab::Level);
            }
        }
        // Keep active_blueprint_name / active_widget_name synced if switching to another asset tab
        match &self.active_tab {
            EditorTab::Blueprint(n) => self.active_blueprint_name = n.clone(),
            EditorTab::WidgetBlueprint(n) => self.active_widget_name = n.clone(),
            _ => {}
        }
    }

    /// Seamless bridge: whenever any existing button/double-click sets a legacy `show_*` flag,
    /// immediately promote it into a docked UE5 Document Tab and clear the one-shot flag.
    pub(crate) fn sync_legacy_flags_to_tabs(&mut self) {
        if self.show_blueprint_window {
            self.show_blueprint_window = false;
            if !self.is_panel_external(DetachablePanel::BlueprintEditor) {
                let name = if self.active_blueprint_name.is_empty() {
                    self.blueprints
                        .read()
                        .graphs
                        .keys()
                        .next()
                        .cloned()
                        .unwrap_or_else(|| "BP_MinimalDefault".into())
                } else {
                    self.active_blueprint_name.clone()
                };
                self.open_editor_tab(EditorTab::Blueprint(name));
            }
        }
        if self.show_ui_designer_window {
            self.show_ui_designer_window = false;
            if !self.is_panel_external(DetachablePanel::UiDesigner) {
                let name = if self.active_widget_name.is_empty() {
                    self.ui_widgets
                        .keys()
                        .next()
                        .cloned()
                        .unwrap_or_else(|| "WBP_MainHUD".into())
                } else {
                    self.active_widget_name.clone()
                };
                self.open_editor_tab(EditorTab::WidgetBlueprint(name));
            }
        }
        if self.show_engine_settings_window {
            self.show_engine_settings_window = false;
            self.open_editor_tab(EditorTab::EngineSettings);
        }
        if self.show_material_editor {
            self.show_material_editor = false;
            if !self.is_panel_external(DetachablePanel::MaterialEditor) {
                self.open_editor_tab(EditorTab::MaterialEditor);
            }
        }
        if self.show_metasound_window {
            self.show_metasound_window = false;
            self.open_editor_tab(EditorTab::MetaSound);
        }
        if self.show_bt_window {
            self.show_bt_window = false;
            self.open_editor_tab(EditorTab::BehaviorTree);
        }
        if self.show_dialogue_window {
            self.show_dialogue_window = false;
            let name = self.dialogue_editor_state.active_id.clone();
            self.open_editor_tab(EditorTab::DialogueEditor(name));
        }
        if self.show_quests_window {
            self.show_quests_window = false;
            let name = self.quest_editor_state.active_quest_id.clone();
            self.open_editor_tab(EditorTab::QuestEditor(name));
        }
    }

    /// Renders the active non-Level Document Tab filling 100% of the workspace between the
    /// UE5 Top Tab Strip and the Bottom Status Bar.
    pub(crate) fn draw_active_document_tab(&mut self, ui_ctx: &egui::Context) {
        self.viewport_rect_logical = egui::Rect::NOTHING;
        let current_tab = self.active_tab.clone();

        let tab_key = format!("{:?}", current_tab);
        let tab_t = crate::ue5_panels::animate_tab_transition(ui_ctx, &tab_key);

        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(theme::UE5_BG_DARK)
                    .inner_margin(egui::Margin::same(8.0)),
            )
            .show(ui_ctx, |ui| {
                ui.multiply_opacity(tab_t);
                // Subtle UE5 top accent sweep bar while tab fades in
                if tab_t < 0.99 {
                    let r = ui.max_rect();
                    let sweep_w = r.width() * tab_t;
                    let alpha = ((1.0 - tab_t) * 220.0).clamp(0.0, 220.0) as u8;
                    ui.painter().rect_filled(
                        egui::Rect::from_min_size(r.min, egui::vec2(sweep_w, 2.0)),
                        0.0,
                        egui::Color32::from_rgba_unmultiplied(
                            theme::UE5_ACCENT.r(),
                            theme::UE5_ACCENT.g(),
                            theme::UE5_ACCENT.b(),
                            alpha,
                        ),
                    );
                }
                match current_tab {
                    EditorTab::Level => {}
                    EditorTab::Blueprint(ref bp_name) => {
                        if self.active_blueprint_name != *bp_name {
                            self.active_blueprint_name = bp_name.clone();
                            self.bp_state.clear_undo_history();
                        }
                        let bp_names: Vec<String> =
                            self.blueprints.read().graphs.keys().cloned().collect();
                        let mut pop_os = false;
                        let mut switched_to: Option<String> = None;
                        ui.horizontal(|ui| {
                            ui.small("Blueprint:");
                            egui::ComboBox::from_id_salt("tab_bp_switcher")
                                .selected_text(&self.active_blueprint_name)
                                .show_ui(ui, |ui| {
                                    for bn in &bp_names {
                                        if ui
                                            .selectable_value(
                                                &mut self.active_blueprint_name,
                                                bn.clone(),
                                                bn,
                                            )
                                            .changed()
                                        {
                                            switched_to = Some(bn.clone());
                                        }
                                    }
                                });
                            if ui
                                .add(
                                    egui::Button::new("+ New Blueprint Class")
                                        .fill(theme::UE5_ADD_GREEN),
                                )
                                .clicked()
                            {
                                let count = self.ctx.classes.read().classes.len();
                                self.class_picker.open_with_parent("Actor", count);
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .small_button("Pop Out (OS)")
                                        .on_hover_text("Move to separate OS window")
                                        .clicked()
                                    {
                                        pop_os = true;
                                    }
                                },
                            );
                        });
                        ui.separator();
                        self.bp_state.project_content_dir = self.current_project.content_dir();
                        self.bp_state.selected_scene_actor = self.selected_entity.and_then(|eid| {
                            let w = self.ctx.world.read();
                            w.get(eid).map(|e| (e.name.clone(), e.class_name.clone()))
                        });
                        let mut lib = self.blueprints.write();
                        if let Some(graph) = lib.graphs.get_mut(&self.active_blueprint_name) {
                            blueprint_editor::draw_blueprint_editor(
                                ui,
                                graph,
                                &mut self.bp_state,
                                &self.ctx,
                            );
                        }
                        drop(lib);
                        if self.bp_state.save_requested {
                            self.bp_state.save_requested = false;
                            self.save_current_project();
                            self.show_toast(format!(
                                "💾 Salvato Blueprint '{}'",
                                self.active_blueprint_name
                            ));
                        }
                        if let Some(next_bp) = switched_to {
                            self.open_editor_tab(EditorTab::Blueprint(next_bp));
                        }
                        if pop_os {
                            self.pending_popouts.push(DetachablePanel::BlueprintEditor);
                        }
                    }
                    EditorTab::WidgetBlueprint(ref w_name) => {
                        if self.active_widget_name != *w_name {
                            self.active_widget_name = w_name.clone();
                            self.widget_bp_state.clear_undo_history();
                        }
                        let widget_names: Vec<String> = self.ui_widgets.keys().cloned().collect();
                        let mut create_new_widget = false;
                        let mut pop_os = false;
                        let mut switched_to: Option<String> = None;
                        ui.horizontal(|ui| {
                            ui.small("Widget:");
                            egui::ComboBox::from_id_salt("tab_widget_switcher")
                                .selected_text(&self.active_widget_name)
                                .show_ui(ui, |ui| {
                                    for wn in &widget_names {
                                        if ui
                                            .selectable_value(
                                                &mut self.active_widget_name,
                                                wn.clone(),
                                                wn,
                                            )
                                            .changed()
                                        {
                                            self.ui_designer_state.selected_widget = None;
                                            switched_to = Some(wn.clone());
                                        }
                                    }
                                });
                            if ui
                                .add(egui::Button::new("+ New Widget").fill(theme::UE5_ADD_GREEN))
                                .clicked()
                            {
                                create_new_widget = true;
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .small_button("Pop Out (OS)")
                                        .on_hover_text("Move to separate OS window")
                                        .clicked()
                                    {
                                        pop_os = true;
                                    }
                                    ui.separator();
                                    let is_graph = self.ui_designer_state.mode
                                        == ui_designer::WidgetEditorMode::Graph;
                                    let graph_btn =
                                        egui::Button::new("  Graph  ").fill(if is_graph {
                                            theme::UE5_ACCENT
                                        } else {
                                            theme::UE5_HEADER
                                        });
                                    if ui.add(graph_btn).clicked() {
                                        self.ui_designer_state.mode =
                                            ui_designer::WidgetEditorMode::Graph;
                                    }
                                    let des_btn =
                                        egui::Button::new("  Designer  ").fill(if !is_graph {
                                            theme::UE5_ACCENT
                                        } else {
                                            theme::UE5_HEADER
                                        });
                                    if ui.add(des_btn).clicked() {
                                        self.ui_designer_state.mode =
                                            ui_designer::WidgetEditorMode::Designer;
                                    }
                                },
                            );
                        });
                        ui.separator();
                        match self.ui_designer_state.mode {
                            ui_designer::WidgetEditorMode::Designer => {
                                if let Some(tree) =
                                    self.ui_widgets.get_mut(&self.active_widget_name)
                                {
                                    self.ui_designer_state.active_widget_name =
                                        self.active_widget_name.clone();
                                    self.ui_designer_state.project_root =
                                        Some(self.current_project.project_dir());
                                    ui_designer::draw_ui_designer_window(
                                        ui,
                                        tree,
                                        &mut self.ui_designer_state,
                                        &mut self.show_hud_overlay,
                                        &self.ctx,
                                    );
                                }
                            }
                            ui_designer::WidgetEditorMode::Graph => {
                                let wname = self.active_widget_name.clone();
                                let wgraph = self
                                    .widget_graphs
                                    .entry(wname.clone())
                                    .or_insert_with(|| Self::make_default_widget_graph(&wname));
                                self.widget_bp_state.allow_viewport = false;
                                self.widget_bp_state.project_content_dir =
                                    self.current_project.content_dir();
                                blueprint_editor::draw_blueprint_editor(
                                    ui,
                                    wgraph,
                                    &mut self.widget_bp_state,
                                    &self.ctx,
                                );
                            }
                        }
                        self.handle_pending_widget_graph_event();
                        if let Some(next_w) = switched_to {
                            self.open_editor_tab(EditorTab::WidgetBlueprint(next_w));
                        }
                        if create_new_widget {
                            let new_name = self.create_and_open_widget();
                            self.open_editor_tab(EditorTab::WidgetBlueprint(new_name));
                        }
                        if pop_os {
                            self.pending_popouts.push(DetachablePanel::UiDesigner);
                        }
                    }
                    EditorTab::EngineSettings => {
                        self.draw_engine_settings_body(ui);
                    }
                    EditorTab::MaterialEditor => {
                        let mut pop_os = false;
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::TOP), |ui| {
                            if ui.small_button("Pop Out (OS)").clicked() {
                                pop_os = true;
                            }
                        });
                        material_editor::draw_material_editor(
                            ui,
                            &mut self.mat_editor_state,
                            self.selected_entity,
                            &self.ctx,
                        );
                        if pop_os {
                            self.pending_popouts.push(DetachablePanel::MaterialEditor);
                        }
                    }
                    EditorTab::MetaSound => {
                        // Auto-sync any imported .wav files in Content/Audio into `self.audio_samples`
                        let audio_dir = self.current_project.content_dir().join("Audio");
                        if let Ok(entries) = std::fs::read_dir(&audio_dir) {
                            for entry in entries.flatten() {
                                let p = entry.path();
                                if p.extension()
                                    .and_then(|e| e.to_str())
                                    .map(|e| e.eq_ignore_ascii_case("wav"))
                                    .unwrap_or(false)
                                {
                                    if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                                        if !self.audio_samples.contains_key(stem) {
                                            let mut ae = engine_audio::AudioEngine::new();
                                            if ae.load_wav(stem, &p).is_ok() {
                                                if let Some(samples) = ae.samples.remove(stem) {
                                                    self.audio_samples
                                                        .insert(stem.to_string(), samples);
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        metasound::draw_metasound_editor(
                            ui,
                            &mut self.metasound_state,
                            &self.audio_mixer,
                            &self.audio_samples,
                        );
                    }
                    EditorTab::NiagaraVfx => {
                        self.draw_niagara_editor_body(ui);
                    }
                    EditorTab::AnimBlueprint => {
                        self.draw_abp_editor_body(ui);
                    }
                    EditorTab::StaticMeshEditor(ref mesh_name) => {
                        self.draw_static_mesh_editor_body(ui, mesh_name);
                    }
                    EditorTab::BehaviorTree => {
                        self.draw_behavior_tree_editor_body(ui);
                    }
                    EditorTab::DialogueEditor(ref dlg_name) => {
                        if !dlg_name.is_empty()
                            && self.dialogue_editor_state.graphs.contains_key(dlg_name)
                        {
                            self.dialogue_editor_state.active_id = dlg_name.clone();
                        }
                        let cdir = self.current_project.content_dir();
                        if let Some(msg) = crate::dialogue_editor::draw_dialogue_editor(
                            ui,
                            &mut self.dialogue_editor_state,
                            &cdir,
                        ) {
                            self.show_toast(msg);
                        }
                    }
                    EditorTab::NpcAndTargetingEditor => {
                        let cdir = self.current_project.content_dir();
                        if let Some(msg) =
                            crate::npc_targeting_editor::draw_npc_and_targeting_editor(
                                ui,
                                &mut self.npc_targeting_state,
                                &cdir,
                            )
                        {
                            self.show_toast(msg);
                        }
                    }
                    EditorTab::QuestEditor(ref q_name) => {
                        if !q_name.is_empty()
                            && self.quest_editor_state.quests.contains_key(q_name)
                        {
                            self.quest_editor_state.active_quest_id = q_name.clone();
                        }
                        let cdir = self.current_project.content_dir();
                        if let Some(msg) = crate::quest_editor::draw_quest_editor(
                            ui,
                            &mut self.quest_editor_state,
                            &cdir,
                        ) {
                            self.show_toast(msg);
                        }
                    }
                    EditorTab::InputActionEditor(ref action_name) => {
                        let cdir = self.current_project.content_dir();
                        if let Some(msg) = crate::enhanced_input_editor::draw_input_action_editor(
                            ui,
                            action_name,
                            &self.ctx,
                            &cdir,
                        ) {
                            self.show_toast(msg);
                        }
                    }
                    EditorTab::InputMappingContextEditor(ref ctx_name) => {
                        let cdir = self.current_project.content_dir();
                        if let Some(msg) =
                            crate::enhanced_input_editor::draw_input_mapping_context_editor(
                                ui, ctx_name, &self.ctx, &cdir,
                            )
                        {
                            self.show_toast(msg);
                        }
                    }
                }
            });
    }
}
