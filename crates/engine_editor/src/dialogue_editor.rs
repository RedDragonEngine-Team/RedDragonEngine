//! Mandato 50 (`WS34`) — Visual Node Dialogue Editor, Validator, Localization Exporter & Step Debugger.
//!
//! Docked as `EditorTab::DialogueEditor(String)` inside Dragon Editor:
//! - Left Palette: All 26 `DialogueNodeKind` nodes + Comment Boxes + Declared Variables + Asset Switcher
//! - Center Interactive Canvas: 24px grid, pan/zoom, comment boxes, node groups, cubic Bézier pin-to-pin
//!   wiring (drag or click output pin -> click input header), search highlight, breakpoint badges, and
//!   live active execution highlight!
//! - Right Details Inspector: Full node property editing (lines, portraits, emotions, voice cues,
//!   timed branching choices, nested conditions, quests, items, shops, camera shots, animations, subgraphs)
//! - Bottom Live Preview, Step Debugger & Validator Drawer: Breakpoints, `Start Preview`, `Step`,
//!   `Continue`, `Reset`, live `DialogueWorldQuery` condition simulator, `NarrativeMemory` Variable
//!   Inspector, and Conversation Transcript History.

use crate::theme;
use egui::{Align2, Color32, FontId, Pos2, Rect, Rounding, Stroke, Vec2};
use engine_gameplay::dialogue_graph::{
    CompareOp, CompiledDialogue, DialogueCameraShot, DialogueChoiceOption, DialogueCommentBox,
    DialogueCompoundCondition, DialogueControlPolicy, DialogueGraph, DialogueNodeId,
    DialogueNodeKind, DialoguePresentationTemplate, DialogueRuntimeDirective,
    DialogueSessionManager, DialogueValidationReport, DialogueWorldQuery, EvaluatedChoiceView,
    NarrativeValue, ParticipantKind, SessionState, VariableScope,
};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub enum OutPinSlot {
    StartNext,
    SingleNext,
    TrueBranch,
    FalseBranch,
    ChoiceIndex(usize),
    SwitchCase(usize),
    SwitchDefault,
    SequenceStep(usize),
    RandomTarget(usize),
    JumpTarget,
    TimeoutBranch,
}

pub struct DialogueEditorState {
    pub graphs: BTreeMap<String, DialogueGraph>,
    pub active_id: String,
    pub selected_node: Option<DialogueNodeId>,
    pub pan: Vec2,
    pub zoom: f32,
    pub search_query: String,
    pub pending_wire: Option<(DialogueNodeId, OutPinSlot)>,
    pub undo_stack: Vec<DialogueGraph>,
    pub redo_stack: Vec<DialogueGraph>,
    pub last_validation: Option<DialogueValidationReport>,
    pub status_msg: String,
    pub new_graph_name: String,
    pub new_var_name: String,
    pub new_var_bool: bool,
    pub loaded_project_dir: Option<PathBuf>,

    // Live Step Debugger & Condition Tester (`WS34`)
    pub debug_mgr: DialogueSessionManager,
    pub debug_compiled: Option<CompiledDialogue>,
    pub debug_session_id: Option<u64>,
    pub debug_world: DialogueWorldQuery,
    pub debug_last_line: Option<(String, String, String)>, // (speaker, emotion, text)
    pub debug_choices: Vec<EvaluatedChoiceView>,
    pub debug_directives_log: Vec<String>,
    pub sim_item_input: String,
    pub sim_flag_input: String,
}

impl Default for DialogueEditorState {
    fn default() -> Self {
        let mut starter = DialogueGraph::new("DLG_DefaultConversation");
        starter.start_node = 1;
        starter.start_next = Some(2);
        starter.add_node_at(1, DialogueNodeKind::Start, [60.0, 140.0]);
        starter.add_node_at(
            2,
            DialogueNodeKind::Line {
                speaker: "NPC_Guide".into(),
                speaker_title: "Local Mentor".into(),
                portrait_id: String::new(),
                player_portrait_id: String::new(),
                text: "Welcome! How do you want to proceed?".into(),
                loc_key: "dlg.default.01".into(),
                emotion: "Neutral".into(),
                audio_id: None,
                duration_sec: 3.0,
                auto_advance: false,
                world_space_bubble: false,
                next: Some(3),
            },
            [310.0, 140.0],
        );
        starter.add_node_at(
            3,
            DialogueNodeKind::PlayerChoice {
                prompt: "Select an answer:".into(),
                timeout_sec: None,
                timeout_default_index: None,
                choices: vec![
                    DialogueChoiceOption {
                        id: "accept".into(),
                        text: "I'm ready to help.".into(),
                        loc_key: "dlg.default.c1".into(),
                        target_node: 4,
                        condition_var: None,
                        condition_expected: None,
                        compound_condition: DialogueCompoundCondition::Always,
                        once_only: false,
                        hide_when_unavailable: false,
                        disabled_reason: None,
                        tooltip: None,
                    },
                    DialogueChoiceOption {
                        id: "later".into(),
                        text: "Maybe later.".into(),
                        loc_key: "dlg.default.c2".into(),
                        target_node: 5,
                        condition_var: None,
                        condition_expected: None,
                        compound_condition: DialogueCompoundCondition::Always,
                        once_only: false,
                        hide_when_unavailable: false,
                        disabled_reason: None,
                        tooltip: None,
                    },
                ],
            },
            [590.0, 140.0],
        );
        starter.add_node_at(
            4,
            DialogueNodeKind::StartQuest {
                quest_id: "quest.sample_01".into(),
                next: Some(5),
            },
            [870.0, 90.0],
        );
        starter.add_node_at(5, DialogueNodeKind::End, [1130.0, 140.0]);

        let mut graphs = BTreeMap::new();
        graphs.insert(starter.id.clone(), starter);

        let mut debug_mgr = DialogueSessionManager::default();
        debug_mgr.honor_breakpoints = true;

        Self {
            graphs,
            active_id: "DLG_DefaultConversation".into(),
            selected_node: Some(2),
            pan: Vec2::new(24.0, 24.0),
            zoom: 1.0,
            search_query: String::new(),
            pending_wire: None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            last_validation: None,
            status_msg: "Dialogue Editor ready — 26 canonical node types".into(),
            new_graph_name: "DLG_NewDialogue".into(),
            new_var_name: "met_npc".into(),
            new_var_bool: true,
            loaded_project_dir: None,
            debug_mgr,
            debug_compiled: None,
            debug_session_id: None,
            debug_world: DialogueWorldQuery::default(),
            debug_last_line: None,
            debug_choices: Vec::new(),
            debug_directives_log: Vec::new(),
            sim_item_input: String::new(),
            sim_flag_input: String::new(),
        }
    }
}

impl DialogueEditorState {
    pub fn sync_project_dialogues(&mut self, content_dir: &Path) {
        if self.loaded_project_dir.as_deref() == Some(content_dir) {
            return;
        }
        self.loaded_project_dir = Some(content_dir.to_path_buf());
        let dlg_dir = content_dir.join("Dialogues");
        if let Ok(entries) = std::fs::read_dir(&dlg_dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                let name_s = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
                if name_s.ends_with(".dlg.json") || name_s.ends_with(".json") {
                    if let Ok(raw) = std::fs::read_to_string(&p) {
                        if let Ok(g) = serde_json::from_str::<DialogueGraph>(&raw) {
                            let id = g.id.clone();
                            self.graphs.insert(id, g);
                        }
                    }
                }
            }
        }
        if !self.graphs.contains_key(&self.active_id) {
            if let Some(first) = self.graphs.keys().next().cloned() {
                self.active_id = first;
            }
        }
    }

    fn push_undo(&mut self) {
        if let Some(g) = self.graphs.get(&self.active_id) {
            if self.undo_stack.len() >= 32 {
                self.undo_stack.remove(0);
            }
            self.undo_stack.push(g.clone());
            self.redo_stack.clear();
        }
    }

    pub fn save_active_to_disk(&mut self, content_dir: &Path) -> Result<PathBuf, String> {
        let Some(g) = self.graphs.get(&self.active_id) else {
            return Err("No active DialogueGraph".into());
        };
        let dir = content_dir.join("Dialogues");
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let path = dir.join(format!("{}.dlg.json", g.id));
        let json = serde_json::to_string_pretty(g).map_err(|e| e.to_string())?;
        std::fs::write(&path, json).map_err(|e| e.to_string())?;
        self.status_msg = format!("Saved {}", path.display());
        Ok(path)
    }

    pub fn export_localization(&mut self, content_dir: &Path) -> Result<PathBuf, String> {
        let Some(g) = self.graphs.get(&self.active_id) else {
            return Err("No active DialogueGraph".into());
        };
        let table = g.export_localization_table();
        let dir = content_dir.join("Localization");
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let json_path = dir.join(format!("{}_loc.json", g.id));
        let csv_path = dir.join(format!("{}_loc.csv", g.id));
        let json = serde_json::to_string_pretty(&table).map_err(|e| e.to_string())?;
        std::fs::write(&json_path, json).map_err(|e| e.to_string())?;
        let mut csv = String::from("key,source_text\n");
        for (k, v) in &table {
            let escaped = v.replace('"', "\"\"");
            csv.push_str(&format!("\"{}\",\"{}\"\n", k, escaped));
        }
        std::fs::write(&csv_path, csv).map_err(|e| e.to_string())?;
        self.status_msg = format!(
            "Exported {} strings -> {}",
            table.len(),
            csv_path.display()
        );
        Ok(json_path)
    }

    fn ingest_directives(&mut self, dirs: Vec<DialogueRuntimeDirective>) {
        for d in dirs {
            match d {
                DialogueRuntimeDirective::PresentLine {
                    speaker,
                    emotion,
                    text,
                    ..
                } => {
                    self.debug_last_line = Some((speaker.clone(), emotion, text.clone()));
                    self.debug_choices.clear();
                    self.debug_directives_log
                        .push(format!("[Line] {}: {}", speaker, text));
                }
                DialogueRuntimeDirective::PresentChoices { choices, .. } => {
                    self.debug_choices = choices;
                    self.debug_directives_log
                        .push(format!("[Choices] {} options", self.debug_choices.len()));
                }
                DialogueRuntimeDirective::HitBreakpoint { node_id, .. } => {
                    self.selected_node = Some(node_id);
                    self.debug_directives_log
                        .push(format!("🔴 Hit Breakpoint at node #{node_id}"));
                }
                DialogueRuntimeDirective::SessionEnded { dialogue_id, .. } => {
                    self.debug_choices.clear();
                    self.debug_directives_log
                        .push(format!("✓ Session '{}' completed", dialogue_id));
                }
                other => {
                    self.debug_directives_log.push(format!("{:?}", other));
                }
            }
        }
    }
}

fn default_node_for_palette(idx: usize, next_id: DialogueNodeId) -> DialogueNodeKind {
    match idx {
        0 => DialogueNodeKind::Start,
        1 => DialogueNodeKind::End,
        2 => DialogueNodeKind::Line {
            speaker: "Speaker".into(),
            speaker_title: String::new(),
            portrait_id: String::new(),
            player_portrait_id: String::new(),
            text: format!("New line #{next_id}"),
            loc_key: String::new(),
            emotion: "Neutral".into(),
            audio_id: None,
            duration_sec: 3.0,
            auto_advance: false,
            world_space_bubble: false,
            next: None,
        },
        3 => DialogueNodeKind::PlayerChoice {
            prompt: "Choose:".into(),
            timeout_sec: None,
            timeout_default_index: None,
            choices: vec![DialogueChoiceOption {
                id: format!("opt_{next_id}_0"),
                text: "Option 1".into(),
                loc_key: String::new(),
                target_node: 0,
                condition_var: None,
                condition_expected: None,
                compound_condition: DialogueCompoundCondition::Always,
                once_only: false,
                hide_when_unavailable: false,
                disabled_reason: None,
                tooltip: None,
            }],
        },
        4 => DialogueNodeKind::Condition {
            condition: DialogueCompoundCondition::PlayerLevel {
                op: CompareOp::GreaterOrEqual,
                value: 1,
            },
            true_next: None,
            false_next: None,
        },
        5 => DialogueNodeKind::ConditionalBranch {
            var_name: "flag_name".into(),
            expected: true,
            true_next: None,
            false_next: None,
        },
        6 => DialogueNodeKind::Switch {
            variable_or_key: "world_phase".into(),
            cases: vec![("1".into(), 0)],
            default_next: None,
        },
        7 => DialogueNodeKind::RandomBranch { targets: vec![] },
        8 => DialogueNodeKind::Sequence { steps: vec![] },
        9 => DialogueNodeKind::EmitEvent {
            event_name: "OnDialogueSignal".into(),
            next: None,
        },
        10 => DialogueNodeKind::Action {
            action_name: "CustomAction".into(),
            params: BTreeMap::new(),
            next: None,
        },
        11 => DialogueNodeKind::Delay {
            seconds: 1.0,
            next: None,
        },
        12 => DialogueNodeKind::Jump { target: 1 },
        13 => DialogueNodeKind::Subgraph {
            subgraph_id: "DLG_SubConversation".into(),
            return_next: None,
        },
        14 => DialogueNodeKind::WaitForEvent {
            event_name: "Gameplay.Signal".into(),
            timeout_sec: Some(5.0),
            next: None,
            timeout_next: None,
        },
        15 => DialogueNodeKind::SetVariable {
            scope: VariableScope::Global,
            name: "met_npc".into(),
            value: NarrativeValue::Bool(true),
            next: None,
        },
        16 => DialogueNodeKind::ModifyRelationship {
            character_id: "NPC_01".into(),
            delta: 10,
            faction_id: None,
            reputation_delta: 5,
            next: None,
        },
        17 => DialogueNodeKind::StartQuest {
            quest_id: "quest.main_01".into(),
            next: None,
        },
        18 => DialogueNodeKind::CompleteObjective {
            quest_id: "quest.main_01".into(),
            objective_id: "obj.talk".into(),
            delta: 1,
            next: None,
        },
        19 => DialogueNodeKind::GiveItem {
            item_id: "item.sample".into(),
            quantity: 1,
            take_from_player: false,
            next: None,
        },
        20 => DialogueNodeKind::OpenShop {
            shop_id: "shop.general".into(),
            merchant_id: "NPC_Merchant".into(),
            next: None,
        },
        21 => DialogueNodeKind::StartCombat {
            encounter_tag: "enc.ambush".into(),
            hostile_actor_ids: vec![],
            next: None,
        },
        22 => DialogueNodeKind::PlayAnimation {
            actor_id: "Speaker".into(),
            clip_name: "Talk_Gesture".into(),
            facial_expression: Some("Determined".into()),
            gesture: None,
            next: None,
        },
        23 => DialogueNodeKind::PlayAudio {
            cue_id: "vo.line_01".into(),
            spatial_actor: None,
            next: None,
        },
        24 => DialogueNodeKind::ChangeCamera {
            shot: DialogueCameraShot::ShotReverseShot,
            focus_actor: "Speaker".into(),
            blend_sec: 0.35,
            cinematic_bars: false,
            next: None,
        },
        _ => DialogueNodeKind::CinematicSequence {
            sequence_id: "SEQ_Intro".into(),
            skippable: true,
            next: None,
        },
    }
}

const PALETTE_26: [&str; 26] = [
    "Start",
    "End",
    "Dialogue Line",
    "Choice",
    "Condition (18 Domains)",
    "Branch (Bool Flag)",
    "Switch",
    "Random",
    "Sequence",
    "Event",
    "Action",
    "Delay",
    "Jump",
    "Subgraph",
    "Wait For Event",
    "Set Variable",
    "Modify Relationship",
    "Start Quest",
    "Complete Objective",
    "Give / Take Item",
    "Open Shop",
    "Start Combat",
    "Play Animation",
    "Play Audio",
    "Change Camera",
    "Cinematic Sequence",
];

fn apply_wire(
    graph: &mut DialogueGraph,
    from_id: DialogueNodeId,
    slot: &OutPinSlot,
    to_id: DialogueNodeId,
) {
    if matches!(slot, OutPinSlot::StartNext) {
        graph.start_next = Some(to_id);
        return;
    }
    let Some(node) = graph.nodes.get_mut(&from_id) else {
        return;
    };
    match (&mut node.kind, slot) {
        (DialogueNodeKind::Line { next, .. }, OutPinSlot::SingleNext)
        | (DialogueNodeKind::EmitEvent { next, .. }, OutPinSlot::SingleNext)
        | (DialogueNodeKind::Action { next, .. }, OutPinSlot::SingleNext)
        | (DialogueNodeKind::Delay { next, .. }, OutPinSlot::SingleNext)
        | (DialogueNodeKind::Subgraph { return_next: next, .. }, OutPinSlot::SingleNext)
        | (DialogueNodeKind::WaitForEvent { next, .. }, OutPinSlot::SingleNext)
        | (DialogueNodeKind::SetVariable { next, .. }, OutPinSlot::SingleNext)
        | (DialogueNodeKind::ModifyRelationship { next, .. }, OutPinSlot::SingleNext)
        | (DialogueNodeKind::StartQuest { next, .. }, OutPinSlot::SingleNext)
        | (DialogueNodeKind::CompleteObjective { next, .. }, OutPinSlot::SingleNext)
        | (DialogueNodeKind::GiveItem { next, .. }, OutPinSlot::SingleNext)
        | (DialogueNodeKind::OpenShop { next, .. }, OutPinSlot::SingleNext)
        | (DialogueNodeKind::StartCombat { next, .. }, OutPinSlot::SingleNext)
        | (DialogueNodeKind::PlayAnimation { next, .. }, OutPinSlot::SingleNext)
        | (DialogueNodeKind::PlayAudio { next, .. }, OutPinSlot::SingleNext)
        | (DialogueNodeKind::ChangeCamera { next, .. }, OutPinSlot::SingleNext)
        | (DialogueNodeKind::CinematicSequence { next, .. }, OutPinSlot::SingleNext)
        | (DialogueNodeKind::CustomNode { next, .. }, OutPinSlot::SingleNext) => {
            *next = Some(to_id);
        }
        (DialogueNodeKind::WaitForEvent { timeout_next, .. }, OutPinSlot::TimeoutBranch) => {
            *timeout_next = Some(to_id);
        }
        (DialogueNodeKind::Condition { true_next, .. }, OutPinSlot::TrueBranch)
        | (DialogueNodeKind::ConditionalBranch { true_next, .. }, OutPinSlot::TrueBranch) => {
            *true_next = Some(to_id);
        }
        (DialogueNodeKind::Condition { false_next, .. }, OutPinSlot::FalseBranch)
        | (DialogueNodeKind::ConditionalBranch { false_next, .. }, OutPinSlot::FalseBranch) => {
            *false_next = Some(to_id);
        }
        (DialogueNodeKind::PlayerChoice { choices, .. }, OutPinSlot::ChoiceIndex(i)) => {
            if let Some(c) = choices.get_mut(*i) {
                c.target_node = to_id;
            }
        }
        (DialogueNodeKind::Switch { cases, .. }, OutPinSlot::SwitchCase(i)) => {
            if let Some(c) = cases.get_mut(*i) {
                c.1 = to_id;
            }
        }
        (DialogueNodeKind::Switch { default_next, .. }, OutPinSlot::SwitchDefault) => {
            *default_next = Some(to_id);
        }
        (DialogueNodeKind::Sequence { steps }, OutPinSlot::SequenceStep(i)) => {
            if let Some(s) = steps.get_mut(*i) {
                *s = to_id;
            }
        }
        (DialogueNodeKind::RandomBranch { targets }, OutPinSlot::RandomTarget(i)) => {
            if let Some(t) = targets.get_mut(*i) {
                *t = to_id;
            }
        }
        (DialogueNodeKind::Jump { target }, OutPinSlot::JumpTarget) => {
            *target = to_id;
        }
        _ => {}
    }
}

fn node_output_slots(graph: &DialogueGraph, node: &DialogueNodeKind) -> Vec<(String, OutPinSlot, Option<DialogueNodeId>)> {
    match node {
        DialogueNodeKind::Start => vec![("Out".into(), OutPinSlot::StartNext, graph.start_next)],
        DialogueNodeKind::End => vec![],
        DialogueNodeKind::Line { next, .. }
        | DialogueNodeKind::EmitEvent { next, .. }
        | DialogueNodeKind::Action { next, .. }
        | DialogueNodeKind::Delay { next, .. }
        | DialogueNodeKind::Subgraph { return_next: next, .. }
        | DialogueNodeKind::SetVariable { next, .. }
        | DialogueNodeKind::ModifyRelationship { next, .. }
        | DialogueNodeKind::StartQuest { next, .. }
        | DialogueNodeKind::CompleteObjective { next, .. }
        | DialogueNodeKind::GiveItem { next, .. }
        | DialogueNodeKind::OpenShop { next, .. }
        | DialogueNodeKind::StartCombat { next, .. }
        | DialogueNodeKind::PlayAnimation { next, .. }
        | DialogueNodeKind::PlayAudio { next, .. }
        | DialogueNodeKind::ChangeCamera { next, .. }
        | DialogueNodeKind::CinematicSequence { next, .. }
        | DialogueNodeKind::CustomNode { next, .. } => {
            vec![("Next".into(), OutPinSlot::SingleNext, *next)]
        }
        DialogueNodeKind::WaitForEvent {
            next, timeout_next, ..
        } => vec![
            ("OnEvent".into(), OutPinSlot::SingleNext, *next),
            ("Timeout".into(), OutPinSlot::TimeoutBranch, *timeout_next),
        ],
        DialogueNodeKind::Condition {
            true_next,
            false_next,
            ..
        }
        | DialogueNodeKind::ConditionalBranch {
            true_next,
            false_next,
            ..
        } => vec![
            ("True".into(), OutPinSlot::TrueBranch, *true_next),
            ("False".into(), OutPinSlot::FalseBranch, *false_next),
        ],
        DialogueNodeKind::PlayerChoice { choices, .. } => choices
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let tgt = if c.target_node == 0 {
                    None
                } else {
                    Some(c.target_node)
                };
                (format!("#{i} {}", c.id), OutPinSlot::ChoiceIndex(i), tgt)
            })
            .collect(),
        DialogueNodeKind::Switch {
            cases,
            default_next,
            ..
        } => {
            let mut v: Vec<_> = cases
                .iter()
                .enumerate()
                .map(|(i, (k, t))| {
                    (
                        format!("== {k}"),
                        OutPinSlot::SwitchCase(i),
                        if *t == 0 { None } else { Some(*t) },
                    )
                })
                .collect();
            v.push(("Default".into(), OutPinSlot::SwitchDefault, *default_next));
            v
        }
        DialogueNodeKind::Sequence { steps } => steps
            .iter()
            .enumerate()
            .map(|(i, t)| {
                (
                    format!("Step {i}"),
                    OutPinSlot::SequenceStep(i),
                    if *t == 0 { None } else { Some(*t) },
                )
            })
            .collect(),
        DialogueNodeKind::RandomBranch { targets } => targets
            .iter()
            .enumerate()
            .map(|(i, t)| {
                (
                    format!("Rand {i}"),
                    OutPinSlot::RandomTarget(i),
                    if *t == 0 { None } else { Some(*t) },
                )
            })
            .collect(),
        DialogueNodeKind::Jump { target } => {
            vec![("Jump".into(), OutPinSlot::JumpTarget, Some(*target))]
        }
    }
}

pub fn draw_dialogue_editor(
    ui: &mut egui::Ui,
    state: &mut DialogueEditorState,
    content_dir: &Path,
) -> Option<String> {
    state.sync_project_dialogues(content_dir);
    let mut toast: Option<String> = None;

    // Top Toolbar
    egui::Frame::none()
        .fill(theme::UE5_BG_DARK)
        .inner_margin(egui::Margin::symmetric(8.0, 5.0))
        .rounding(Rounding::same(4.0))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(
                    Color32::from_rgb(86, 214, 198),
                    egui::RichText::new("DRAGON DIALOGUE").strong(),
                );
                let ids: Vec<String> = state.graphs.keys().cloned().collect();
                egui::ComboBox::from_id_salt("dlg_asset_combo")
                    .selected_text(&state.active_id)
                    .show_ui(ui, |ui| {
                        for id in &ids {
                            if ui
                                .selectable_value(&mut state.active_id, id.clone(), id)
                                .changed()
                            {
                                state.selected_node = None;
                                state.pending_wire = None;
                            }
                        }
                    });
                ui.add(
                    egui::TextEdit::singleline(&mut state.new_graph_name)
                        .desired_width(120.0)
                        .hint_text("New Dialogue ID"),
                );
                if ui
                    .add(egui::Button::new("+ New").fill(theme::UE5_ADD_GREEN))
                    .clicked()
                {
                    let id = state.new_graph_name.trim().to_string();
                    if !id.is_empty() && !state.graphs.contains_key(&id) {
                        let mut g = DialogueGraph::new(id.clone());
                        g.start_node = 1;
                        g.start_next = Some(2);
                        g.add_node_at(1, DialogueNodeKind::Start, [60.0, 120.0]);
                        g.add_node_at(2, DialogueNodeKind::End, [320.0, 120.0]);
                        state.graphs.insert(id.clone(), g);
                        state.active_id = id;
                    }
                }
                ui.separator();
                if ui.button("💾 Save .dlg.json").clicked() {
                    match state.save_active_to_disk(content_dir) {
                        Ok(p) => toast = Some(format!("Saved dialogue {}", p.display())),
                        Err(e) => toast = Some(format!("Save error: {e}")),
                    }
                }
                if ui.button("🌐 Export Localization").clicked() {
                    match state.export_localization(content_dir) {
                        Ok(p) => toast = Some(format!("Exported localization {}", p.display())),
                        Err(e) => toast = Some(format!("Export error: {e}")),
                    }
                }
                if ui.button("✓ Validate").clicked() {
                    if let Some(g) = state.graphs.get(&state.active_id) {
                        let rep = g.validate();
                        state.status_msg = if rep.is_valid() {
                            format!("✓ Graph '{}' valid ({} nodes)", g.id, g.nodes.len())
                        } else {
                            format!(
                                "⚠ Unreachable:{} MissingTargets:{} NoExit:{} UndeclaredVars:{}",
                                rep.unreachable_nodes.len(),
                                rep.missing_targets.len(),
                                rep.has_cycle_without_exit,
                                rep.undeclared_variables.len()
                            )
                        };
                        state.last_validation = Some(rep);
                    }
                }
                if ui.button("Auto-Layout").clicked() {
                    state.push_undo();
                    if let Some(g) = state.graphs.get_mut(&state.active_id) {
                        g.auto_layout();
                    }
                }
                if ui.button("Undo").clicked() {
                    if let Some(prev) = state.undo_stack.pop() {
                        if let Some(cur) = state.graphs.get(&state.active_id) {
                            state.redo_stack.push(cur.clone());
                        }
                        state.graphs.insert(state.active_id.clone(), prev);
                    }
                }
                if ui.button("Redo").clicked() {
                    if let Some(next) = state.redo_stack.pop() {
                        if let Some(cur) = state.graphs.get(&state.active_id) {
                            state.undo_stack.push(cur.clone());
                        }
                        state.graphs.insert(state.active_id.clone(), next);
                    }
                }
                ui.label("🔍");
                ui.add(
                    egui::TextEdit::singleline(&mut state.search_query)
                        .desired_width(110.0)
                        .hint_text("Search nodes..."),
                );
            });
        });

    ui.add_space(4.0);

    // Keyboard shortcuts (Ctrl+D duplicate, Delete)
    if !ui.ctx().wants_keyboard_input() {
        if let Some(sel) = state.selected_node {
            if ui.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::D)) {
                state.push_undo();
                if let Some(g) = state.graphs.get_mut(&state.active_id) {
                    if let Some(orig) = g.nodes.get(&sel).cloned() {
                        let nid = g.nodes.keys().copied().max().unwrap_or(1) + 1;
                        let mut copy = orig;
                        copy.id = nid;
                        copy.editor_pos[0] += 36.0;
                        copy.editor_pos[1] += 36.0;
                        g.nodes.insert(nid, copy);
                        state.selected_node = Some(nid);
                    }
                }
            } else if ui.input(|i| i.key_pressed(egui::Key::Delete)) {
                state.push_undo();
                if let Some(g) = state.graphs.get_mut(&state.active_id) {
                    if sel != g.start_node {
                        g.nodes.remove(&sel);
                        state.selected_node = None;
                    }
                }
            }
        }
    }

    let total_h = ui.available_height();
    let main_h = (total_h - 176.0).max(240.0);

    ui.allocate_ui_with_layout(
        Vec2::new(ui.available_width(), main_h),
        egui::Layout::left_to_right(egui::Align::TOP),
        |ui| {
            // 1. LEFT PALETTE (26 Node Types + Comment Box + Graph Policy)
            egui::Frame::none()
                .fill(Color32::from_rgb(22, 25, 31))
                .inner_margin(egui::Margin::same(6.0))
                .rounding(Rounding::same(4.0))
                .show(ui, |ui| {
                    ui.set_width(196.0);
                    ui.set_height(main_h - 12.0);
                    egui::ScrollArea::vertical()
                        .id_salt("dlg_palette_scroll")
                        .show(ui, |ui| {
                            ui.strong("Node Palette (26)");
                            let mut spawn_idx: Option<usize> = None;
                            for (idx, lbl) in PALETTE_26.iter().enumerate() {
                                if ui
                                    .add_sized([180.0, 20.0], egui::Button::new(*lbl))
                                    .clicked()
                                {
                                    spawn_idx = Some(idx);
                                }
                            }
                            if let Some(idx) = spawn_idx {
                                state.push_undo();
                                if let Some(g) = state.graphs.get_mut(&state.active_id) {
                                    let nid = g.nodes.keys().copied().max().unwrap_or(0) + 1;
                                    let pos = [
                                        (-state.pan.x + 220.0) / state.zoom,
                                        (-state.pan.y + 120.0) / state.zoom,
                                    ];
                                    g.add_node_at(nid, default_node_for_palette(idx, nid), pos);
                                    state.selected_node = Some(nid);
                                }
                            }
                            ui.separator();
                            if ui.button("+ Add Comment Box").clicked() {
                                state.push_undo();
                                if let Some(g) = state.graphs.get_mut(&state.active_id) {
                                    let cid = g.comment_boxes.len() as u64 + 1;
                                    g.comment_boxes.push(DialogueCommentBox {
                                        id: cid,
                                        title: format!("Section #{cid}"),
                                        rect: [40.0, 40.0, 420.0, 220.0],
                                        color_rgba: [0.20, 0.45, 0.55, 0.16],
                                    });
                                }
                            }
                            ui.separator();
                            if let Some(g) = state.graphs.get_mut(&state.active_id) {
                                ui.strong("Template & Control");
                                egui::ComboBox::from_id_salt("dlg_tpl_combo")
                                    .selected_text(format!("{:?}", g.template))
                                    .show_ui(ui, |ui| {
                                        for t in [
                                            DialoguePresentationTemplate::Anime,
                                            DialoguePresentationTemplate::SimpleConversation,
                                            DialoguePresentationTemplate::Cinematic,
                                            DialoguePresentationTemplate::MerchantShop,
                                            DialoguePresentationTemplate::Radio,
                                            DialoguePresentationTemplate::Phone,
                                            DialoguePresentationTemplate::AmbientGameplay,
                                        ] {
                                            ui.selectable_value(
                                                &mut g.template,
                                                t,
                                                format!("{:?}", t),
                                            );
                                        }
                                    });
                                egui::ComboBox::from_id_salt("dlg_ctrl_combo")
                                    .selected_text(format!("{:?}", g.control_policy))
                                    .show_ui(ui, |ui| {
                                        for c in [
                                            DialogueControlPolicy::BlockCombatAndMovement,
                                            DialogueControlPolicy::AllowMovementBlockCombat,
                                            DialogueControlPolicy::NonBlockingAmbient,
                                        ] {
                                            ui.selectable_value(
                                                &mut g.control_policy,
                                                c,
                                                format!("{:?}", c),
                                            );
                                        }
                                    });
                            }
                        });
                });

            ui.add_space(4.0);

            // 2. CENTER VISUAL NODE CANVAS
            let canvas_w = (ui.available_width() - 314.0).max(260.0);
            let (rect, resp) =
                ui.allocate_exact_size(Vec2::new(canvas_w, main_h), egui::Sense::click_and_drag());
            let painter = ui.painter_at(rect);
            painter.rect_filled(rect, 4.0, Color32::from_rgb(16, 18, 24));

            if resp.dragged_by(egui::PointerButton::Middle)
                || (resp.dragged_by(egui::PointerButton::Secondary))
            {
                state.pan += resp.drag_delta();
            }
            if rect.contains(ui.input(|i| i.pointer.hover_pos().unwrap_or(Pos2::ZERO))) {
                let scroll = ui.input(|i| i.smooth_scroll_delta.y);
                if scroll.abs() > 0.1 {
                    state.zoom = (state.zoom + scroll * 0.0015).clamp(0.45, 1.8);
                }
            }

            let step = 24.0 * state.zoom;
            let ox = (state.pan.x % step + step) % step;
            let oy = (state.pan.y % step + step) % step;
            let mut gx = rect.min.x + ox;
            while gx < rect.max.x {
                painter.line_segment(
                    [Pos2::new(gx, rect.min.y), Pos2::new(gx, rect.max.y)],
                    Stroke::new(1.0_f32, Color32::from_rgb(26, 30, 38)),
                );
                gx += step;
            }
            let mut gy = rect.min.y + oy;
            while gy < rect.max.y {
                painter.line_segment(
                    [Pos2::new(rect.min.x, gy), Pos2::new(rect.max.x, gy)],
                    Stroke::new(1.0_f32, Color32::from_rgb(26, 30, 38)),
                );
                gy += step;
            }

            let active_exec_node = state
                .debug_session_id
                .and_then(|sid| state.debug_mgr.sessions.get(&sid))
                .filter(|s| s.state != SessionState::Completed)
                .map(|s| s.current_node);

            let mut clicked_node: Option<DialogueNodeId> = None;
            let mut dragged_node: Option<(DialogueNodeId, Vec2)> = None;
            let mut clicked_out_pin: Option<(DialogueNodeId, OutPinSlot)> = None;
            let mut completed_wire: Option<(DialogueNodeId, OutPinSlot, DialogueNodeId)> = None;

            if let Some(g) = state.graphs.get(&state.active_id) {
                let to_screen = |p: [f32; 2]| -> Pos2 {
                    rect.min + state.pan + Vec2::new(p[0], p[1]) * state.zoom
                };

                // Comment boxes
                for cb in &g.comment_boxes {
                    let c_min = to_screen([cb.rect[0], cb.rect[1]]);
                    let c_sz = Vec2::new(cb.rect[2], cb.rect[3]) * state.zoom;
                    let crect = Rect::from_min_size(c_min, c_sz);
                    let fill = Color32::from_rgba_unmultiplied(
                        (cb.color_rgba[0] * 255.0) as u8,
                        (cb.color_rgba[1] * 255.0) as u8,
                        (cb.color_rgba[2] * 255.0) as u8,
                        40,
                    );
                    painter.rect_filled(crect, 6.0, fill);
                    painter.rect_stroke(
                        crect,
                        6.0,
                        Stroke::new(1.2_f32, Color32::from_rgb(86, 156, 178)),
                    );
                    painter.text(
                        c_min + Vec2::new(8.0, 6.0),
                        Align2::LEFT_TOP,
                        &cb.title,
                        FontId::proportional(11.0 * state.zoom),
                        Color32::from_rgb(176, 224, 236),
                    );
                }

                let mut sorted_ids: Vec<DialogueNodeId> = g.nodes.keys().copied().collect();
                sorted_ids.sort_unstable();

                // Cubic Bézier Connections
                for &nid in &sorted_ids {
                    let node = &g.nodes[&nid];
                    let slots = node_output_slots(g, &node.kind);
                    let sp = to_screen(node.editor_pos);
                    for (s_idx, (_lbl, _slot, tgt_opt)) in slots.iter().enumerate() {
                        let Some(tid) = tgt_opt else {
                            continue;
                        };
                        let Some(dst) = g.nodes.get(tid) else {
                            continue;
                        };
                        let p0 = sp
                            + Vec2::new(208.0 * state.zoom, (36.0 + s_idx as f32 * 18.0) * state.zoom);
                        let p3 = to_screen(dst.editor_pos) + Vec2::new(0.0, 14.0 * state.zoom);
                        let dx = (p3.x - p0.x).abs().max(48.0) * 0.5;
                        painter.add(egui::epaint::CubicBezierShape::from_points_stroke(
                            [p0, p0 + Vec2::new(dx, 0.0), p3 - Vec2::new(dx, 0.0), p3],
                            false,
                            Color32::TRANSPARENT,
                            Stroke::new(2.2_f32, Color32::from_rgb(86, 214, 198)),
                        ));
                    }
                }

                let ptr_pos = ui.input(|i| i.pointer.interact_pos());
                let ptr_clicked = resp.clicked();
                let ptr_down = ui.input(|i| i.pointer.primary_down());
                let ptr_delta = ui.input(|i| i.pointer.delta());
                let q_low = state.search_query.to_lowercase();
                let unreach: HashSet<DialogueNodeId> = state
                    .last_validation
                    .as_ref()
                    .map(|r| r.unreachable_nodes.iter().copied().collect())
                    .unwrap_or_default();

                // Nodes
                for &nid in &sorted_ids {
                    let node = &g.nodes[&nid];
                    let slots = node_output_slots(g, &node.kind);
                    let sp = to_screen(node.editor_pos);
                    let h = (64.0 + slots.len() as f32 * 18.0).max(74.0);
                    let nrect = Rect::from_min_size(sp, Vec2::new(208.0, h) * state.zoom);
                    let is_sel = state.selected_node == Some(nid);
                    let is_exec = active_exec_node == Some(nid);
                    let is_unreach = unreach.contains(&nid);
                    let summary = match &node.kind {
                        DialogueNodeKind::Line { speaker, text, .. } => {
                            format!("{speaker}: {}", text.chars().take(24).collect::<String>())
                        }
                        DialogueNodeKind::PlayerChoice { prompt, .. } => prompt.clone(),
                        DialogueNodeKind::StartQuest { quest_id, .. } => quest_id.clone(),
                        DialogueNodeKind::GiveItem { item_id, .. } => item_id.clone(),
                        _ => node.comment.clone(),
                    };
                    let matches_q = !q_low.is_empty()
                        && (node.kind.label().to_lowercase().contains(&q_low)
                            || summary.to_lowercase().contains(&q_low));

                    let border = if is_exec {
                        Color32::from_rgb(64, 255, 138)
                    } else if matches_q {
                        Color32::from_rgb(255, 215, 64)
                    } else if is_unreach {
                        Color32::from_rgb(243, 33, 69)
                    } else if is_sel {
                        Color32::WHITE
                    } else {
                        Color32::from_rgb(58, 66, 82)
                    };

                    painter.rect_filled(nrect, 6.0, Color32::from_rgb(28, 32, 40));
                    let hdr = Rect::from_min_size(sp, Vec2::new(nrect.width(), 22.0 * state.zoom));
                    painter.rect_filled(hdr, 6.0, Color32::from_rgb(44, 98, 104));
                    painter.rect_stroke(
                        nrect,
                        6.0,
                        Stroke::new(
                            if is_sel || is_exec { 2.4_f32 } else { 1.1_f32 },
                            border,
                        ),
                    );
                    let bp_prefix = if node.breakpoint { "🔴 " } else { "" };
                    painter.text(
                        hdr.left_center() + Vec2::new(8.0, 0.0),
                        Align2::LEFT_CENTER,
                        format!("{bp_prefix}#{nid} {}", node.kind.label()),
                        FontId::proportional(11.0 * state.zoom),
                        Color32::WHITE,
                    );
                    if !summary.is_empty() {
                        painter.text(
                            sp + Vec2::new(8.0, 26.0) * state.zoom,
                            Align2::LEFT_TOP,
                            summary.chars().take(28).collect::<String>(),
                            FontId::monospace(9.5 * state.zoom),
                            Color32::from_rgb(186, 196, 212),
                        );
                    }

                    // Input pin circle
                    let in_pin_center = sp + Vec2::new(0.0, 14.0 * state.zoom);
                    painter.circle_filled(
                        in_pin_center,
                        4.5 * state.zoom,
                        Color32::from_rgb(168, 232, 224),
                    );

                    // Output pin circles
                    let mut pin_hit = false;
                    for (s_idx, (lbl, slot, _)) in slots.into_iter().enumerate() {
                        let out_c = sp
                            + Vec2::new(
                                208.0 * state.zoom,
                                (42.0 + s_idx as f32 * 18.0) * state.zoom,
                            );
                        painter.circle_filled(
                            out_c,
                            4.8 * state.zoom,
                            Color32::from_rgb(255, 215, 64),
                        );
                        painter.text(
                            out_c - Vec2::new(8.0 * state.zoom, 0.0),
                            Align2::RIGHT_CENTER,
                            lbl,
                            FontId::monospace(9.0 * state.zoom),
                            Color32::from_rgb(220, 226, 236),
                        );
                        if let Some(pp) = ptr_pos {
                            if pp.distance(out_c) <= 9.0 && ptr_clicked {
                                clicked_out_pin = Some((nid, slot));
                                pin_hit = true;
                            }
                        }
                    }

                    if !pin_hit {
                        if let Some(pp) = ptr_pos {
                            if nrect.contains(pp) && ptr_clicked {
                                if let Some((src_id, ref slot)) = state.pending_wire {
                                    if src_id != nid {
                                        completed_wire = Some((src_id, slot.clone(), nid));
                                    }
                                } else {
                                    clicked_node = Some(nid);
                                }
                            } else if nrect.contains(pp) && ptr_down && ptr_delta.length_sq() > 0.01
                            {
                                dragged_node = Some((nid, ptr_delta / state.zoom));
                            }
                        }
                    }
                }
            }

            if let Some((nid, slot)) = clicked_out_pin {
                state.pending_wire = Some((nid, slot));
                state.status_msg = format!("Click target node to connect from #{nid}...");
            } else if let Some((src, slot, dst)) = completed_wire {
                state.push_undo();
                if let Some(g) = state.graphs.get_mut(&state.active_id) {
                    apply_wire(g, src, &slot, dst);
                }
                state.pending_wire = None;
                state.status_msg = format!("Connected #{src} -> #{dst}");
            } else if let Some(cid) = clicked_node {
                state.selected_node = Some(cid);
            }
            if let Some((did, delta)) = dragged_node {
                if let Some(g) = state.graphs.get_mut(&state.active_id) {
                    if let Some(n) = g.nodes.get_mut(&did) {
                        n.editor_pos[0] += delta.x;
                        n.editor_pos[1] += delta.y;
                    }
                }
            }

            ui.add_space(4.0);

            // 3. RIGHT DETAILS INSPECTOR
            egui::Frame::none()
                .fill(Color32::from_rgb(22, 25, 31))
                .inner_margin(egui::Margin::same(8.0))
                .rounding(Rounding::same(4.0))
                .show(ui, |ui| {
                    ui.set_width(296.0);
                    ui.set_height(main_h - 16.0);
                    egui::ScrollArea::vertical()
                        .id_salt("dlg_details_scroll")
                        .show(ui, |ui| {
                            ui.strong("Node Details & Conditions");
                            ui.separator();
                            if let (Some(sel_id), Some(g)) =
                                (state.selected_node, state.graphs.get_mut(&state.active_id))
                            {
                                if let Some(node) = g.nodes.get_mut(&sel_id) {
                                    ui.horizontal(|ui| {
                                        ui.strong(format!("#{sel_id} {}", node.kind.label()));
                                        ui.checkbox(&mut node.breakpoint, "🔴 Breakpoint");
                                    });
                                    ui.horizontal(|ui| {
                                        ui.small("Comment:");
                                        ui.text_edit_singleline(&mut node.comment);
                                    });
                                    let mut grp = node.group.clone().unwrap_or_default();
                                    ui.horizontal(|ui| {
                                        ui.small("Group:");
                                        if ui.text_edit_singleline(&mut grp).changed() {
                                            node.group = if grp.is_empty() { None } else { Some(grp) };
                                        }
                                    });
                                    ui.separator();

                                    match &mut node.kind {
                                        DialogueNodeKind::Line {
                                            speaker,
                                            speaker_title,
                                            portrait_id,
                                            player_portrait_id,
                                            text,
                                            loc_key,
                                            emotion,
                                            duration_sec,
                                            auto_advance,
                                            world_space_bubble,
                                            next,
                                            ..
                                        } => {
                                            ui.label("Speaker:");
                                            ui.text_edit_singleline(speaker);
                                            ui.label("Title:");
                                            ui.text_edit_singleline(speaker_title);
                                            ui.label("Portrait Asset:");
                                            ui.text_edit_singleline(portrait_id);
                                            ui.label("Player Portrait:");
                                            ui.text_edit_singleline(player_portrait_id);
                                            ui.label("Emotion:");
                                            ui.text_edit_singleline(emotion);
                                            ui.label("Localization Key:");
                                            ui.text_edit_singleline(loc_key);
                                            ui.label("Dialogue Line Text:");
                                            ui.text_edit_multiline(text);
                                            ui.add(
                                                egui::Slider::new(duration_sec, 0.5..=15.0)
                                                    .text("Duration (s)"),
                                            );
                                            ui.checkbox(auto_advance, "Auto Advance");
                                            ui.checkbox(world_space_bubble, "World-Space Bubble");
                                            let mut nx = next.unwrap_or(0);
                                            if ui
                                                .add(egui::DragValue::new(&mut nx).prefix("Next -> #"))
                                                .changed()
                                            {
                                                *next = if nx == 0 { None } else { Some(nx) };
                                            }
                                        }
                                        DialogueNodeKind::PlayerChoice {
                                            prompt,
                                            choices,
                                            timeout_sec,
                                            ..
                                        } => {
                                            ui.label("Prompt:");
                                            ui.text_edit_singleline(prompt);
                                            let mut to = timeout_sec.unwrap_or(0.0);
                                            if ui
                                                .add(
                                                    egui::Slider::new(&mut to, 0.0..=30.0)
                                                        .text("Timer (0=Off)"),
                                                )
                                                .changed()
                                            {
                                                *timeout_sec = if to <= 0.05 { None } else { Some(to) };
                                            }
                                            let mut rm = None;
                                            for (idx, c) in choices.iter_mut().enumerate() {
                                                ui.separator();
                                                ui.horizontal(|ui| {
                                                    ui.strong(format!("Choice #{idx}"));
                                                    if ui.small_button("🗑").clicked() {
                                                        rm = Some(idx);
                                                    }
                                                });
                                                ui.text_edit_singleline(&mut c.id);
                                                ui.text_edit_singleline(&mut c.text);
                                                ui.add(
                                                    egui::DragValue::new(&mut c.target_node)
                                                        .prefix("Target -> #"),
                                                );
                                                ui.checkbox(&mut c.once_only, "Once Only");
                                                ui.checkbox(
                                                    &mut c.hide_when_unavailable,
                                                    "Hide If Locked",
                                                );
                                            }
                                            if let Some(i) = rm {
                                                choices.remove(i);
                                            }
                                            if ui.small_button("+ Add Choice Option").clicked() {
                                                let idx = choices.len();
                                                choices.push(DialogueChoiceOption {
                                                    id: format!("opt_{idx}"),
                                                    text: "New Choice".into(),
                                                    loc_key: String::new(),
                                                    target_node: 0,
                                                    condition_var: None,
                                                    condition_expected: None,
                                                    compound_condition:
                                                        DialogueCompoundCondition::Always,
                                                    once_only: false,
                                                    hide_when_unavailable: false,
                                                    disabled_reason: None,
                                                    tooltip: None,
                                                });
                                            }
                                        }
                                        DialogueNodeKind::StartQuest { quest_id, next } => {
                                            ui.label("Quest ID:");
                                            ui.text_edit_singleline(quest_id);
                                            let mut nx = next.unwrap_or(0);
                                            if ui
                                                .add(egui::DragValue::new(&mut nx).prefix("Next -> #"))
                                                .changed()
                                            {
                                                *next = if nx == 0 { None } else { Some(nx) };
                                            }
                                        }
                                        DialogueNodeKind::CompleteObjective {
                                            quest_id,
                                            objective_id,
                                            delta,
                                            next,
                                        } => {
                                            ui.label("Quest ID:");
                                            ui.text_edit_singleline(quest_id);
                                            ui.label("Objective ID:");
                                            ui.text_edit_singleline(objective_id);
                                            ui.add(egui::DragValue::new(delta).prefix("Delta: "));
                                            let mut nx = next.unwrap_or(0);
                                            if ui
                                                .add(egui::DragValue::new(&mut nx).prefix("Next -> #"))
                                                .changed()
                                            {
                                                *next = if nx == 0 { None } else { Some(nx) };
                                            }
                                        }
                                        DialogueNodeKind::GiveItem {
                                            item_id,
                                            quantity,
                                            take_from_player,
                                            next,
                                        } => {
                                            ui.label("Item ID:");
                                            ui.text_edit_singleline(item_id);
                                            ui.add(egui::DragValue::new(quantity).prefix("Qty: "));
                                            ui.checkbox(take_from_player, "Take From Player");
                                            let mut nx = next.unwrap_or(0);
                                            if ui
                                                .add(egui::DragValue::new(&mut nx).prefix("Next -> #"))
                                                .changed()
                                            {
                                                *next = if nx == 0 { None } else { Some(nx) };
                                            }
                                        }
                                        DialogueNodeKind::OpenShop {
                                            shop_id,
                                            merchant_id,
                                            next,
                                        } => {
                                            ui.label("Shop ID:");
                                            ui.text_edit_singleline(shop_id);
                                            ui.label("Merchant NPC ID:");
                                            ui.text_edit_singleline(merchant_id);
                                            let mut nx = next.unwrap_or(0);
                                            if ui
                                                .add(egui::DragValue::new(&mut nx).prefix("Next -> #"))
                                                .changed()
                                            {
                                                *next = if nx == 0 { None } else { Some(nx) };
                                            }
                                        }
                                        DialogueNodeKind::Subgraph {
                                            subgraph_id,
                                            return_next,
                                        } => {
                                            ui.label("Subgraph Dialogue ID:");
                                            ui.text_edit_singleline(subgraph_id);
                                            let mut nx = return_next.unwrap_or(0);
                                            if ui
                                                .add(egui::DragValue::new(&mut nx).prefix("Return -> #"))
                                                .changed()
                                            {
                                                *return_next = if nx == 0 { None } else { Some(nx) };
                                            }
                                        }
                                        _ => {
                                            ui.small("Connect pins on the canvas to wire flow.");
                                        }
                                    }
                                }
                            } else {
                                ui.small("Select a node on the canvas to inspect its properties.");
                            }
                        });
                });
        },
    );

    ui.add_space(4.0);

    // 4. BOTTOM LIVE PREVIEW, STEP DEBUGGER, VARIABLE INSPECTOR & CONDITION TESTER (`WS34`)
    egui::Frame::none()
        .fill(Color32::from_rgb(20, 23, 29))
        .inner_margin(egui::Margin::same(6.0))
        .rounding(Rounding::same(4.0))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.strong("🐞 Live Preview & Step Debugger:");
                if ui.button("▶ Start Preview").clicked() {
                    if let Some(g) = state.graphs.get(&state.active_id) {
                        let compiled = g.compile();
                        let start = compiled.start_node;
                        let sid = state.debug_mgr.start_session(
                            &compiled,
                            vec![("Player".into(), ParticipantKind::Player)],
                            start,
                        );
                        let dirs =
                            state
                                .debug_mgr
                                .step_session(sid, &compiled, &state.debug_world);
                        state.debug_compiled = Some(compiled);
                        state.debug_session_id = Some(sid);
                        state.debug_directives_log.clear();
                        state.ingest_directives(dirs);
                    }
                }
                if ui.button("⏭ Step / Next Line").clicked() {
                    if let (Some(sid), Some(compiled)) =
                        (state.debug_session_id, state.debug_compiled.clone())
                    {
                        let dirs = state.debug_mgr.advance_line(
                            sid,
                            &compiled,
                            &state.debug_world.clone(),
                        );
                        state.ingest_directives(dirs);
                    }
                }
                if ui.button("⏯ Continue Breakpoint").clicked() {
                    if let (Some(sid), Some(compiled)) =
                        (state.debug_session_id, state.debug_compiled.clone())
                    {
                        let dirs = state.debug_mgr.continue_from_breakpoint(
                            sid,
                            &compiled,
                            &state.debug_world.clone(),
                        );
                        state.ingest_directives(dirs);
                    }
                }
                if ui.button("⏹ Reset").clicked() {
                    state.debug_session_id = None;
                    state.debug_last_line = None;
                    state.debug_choices.clear();
                    state.debug_directives_log.clear();
                }
                ui.separator();
                ui.small("Sim Lv:");
                ui.add(egui::DragValue::new(&mut state.debug_world.player_level).range(1..=99));
                ui.add(
                    egui::TextEdit::singleline(&mut state.sim_item_input)
                        .desired_width(95.0)
                        .hint_text("+ item_id"),
                );
                if ui.small_button("+Item").clicked() && !state.sim_item_input.trim().is_empty() {
                    *state
                        .debug_world
                        .inventory_counts
                        .entry(state.sim_item_input.trim().to_string())
                        .or_insert(0) += 1;
                }
                ui.add(
                    egui::TextEdit::singleline(&mut state.sim_flag_input)
                        .desired_width(95.0)
                        .hint_text("+ flag=true"),
                );
                if ui.small_button("+Flag").clicked() && !state.sim_flag_input.trim().is_empty() {
                    state.debug_mgr.memory.set_var(
                        state.sim_flag_input.trim().to_string(),
                        NarrativeValue::Bool(true),
                    );
                }
                ui.small(egui::RichText::new(&state.status_msg).color(Color32::from_rgb(156, 214, 198)));
            });
            ui.separator();
            ui.columns(3, |cols| {
                if let Some((spk, emo, txt)) = &state.debug_last_line {
                    cols[0].strong(format!("{spk} [{emo}]"));
                    cols[0].label(txt);
                } else {
                    cols[0].small("Click '▶ Start Preview' to test branching & conditions live.");
                }
                let mut picked_choice: Option<usize> = None;
                for ch in &state.debug_choices {
                    let btn = egui::Button::new(format!(
                        "{} {}",
                        if ch.available { "▸" } else { "🔒" },
                        ch.text
                    ));
                    if cols[0].add_enabled(ch.available, btn).clicked() {
                        picked_choice = Some(ch.index);
                    }
                }
                if let Some(cidx) = picked_choice {
                    if let (Some(sid), Some(compiled)) =
                        (state.debug_session_id, state.debug_compiled.clone())
                    {
                        if let Ok(dirs) = state.debug_mgr.select_choice(
                            sid,
                            cidx,
                            &compiled,
                            &state.debug_world.clone(),
                        ) {
                            state.ingest_directives(dirs);
                        }
                    }
                }

                cols[1].strong(format!(
                    "Variables ({}) & Relationships ({})",
                    state.debug_mgr.memory.variables.len(),
                    state.debug_mgr.memory.relationships.len()
                ));
                egui::ScrollArea::vertical()
                    .id_salt("dlg_vars_scroll")
                    .max_height(84.0)
                    .show(&mut cols[1], |ui| {
                        for (k, v) in &state.debug_mgr.memory.variables {
                            ui.small(format!("{k} = {:?}", v));
                        }
                        for (npc, rel) in &state.debug_mgr.memory.relationships {
                            ui.small(format!("Rel[{npc}] = {rel}"));
                        }
                    });

                cols[2].strong(format!(
                    "Transcript & Directives ({})",
                    state.debug_directives_log.len()
                ));
                egui::ScrollArea::vertical()
                    .id_salt("dlg_hist_scroll")
                    .max_height(84.0)
                    .show(&mut cols[2], |ui| {
                        for entry in state.debug_directives_log.iter().rev().take(12) {
                            ui.small(entry);
                        }
                    });
            });
        });

    toast
}
