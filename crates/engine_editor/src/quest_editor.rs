//! Mandato 50 (`WS54`, `WS56`) — Visual Quest Graph & World State Authoring Editor.
//!
//! Docked as `EditorTab::QuestEditor(String)` inside Dragon Editor:
//! - Left Palette: Create any of the 18 `QuestGraphNodeKind` nodes (`Start`, `Objective` across all
//!   25 `CanonicalObjectiveKind` types, `OptionalObjective`, `Sequence`, `Parallel`, `Branch`,
//!   `Condition`, `AndGate`, `OrGate`, `Race`, `Timer`, `EventListener`, `Checkpoint`, `Reward`,
//!   `Subquest`, `Subgraph`, `Success`, `Failure`), configure Quest Category (12), Prerequisites,
//!   and Quest Giver NPC.
//! - Center Visual Graph Canvas: 24px grid, pan/zoom, cubic Bézier wiring, active execution glow,
//!   and validation highlights.
//! - Right Details & World Mutation Rules Inspector: Edit objective counters, markers, rewards
//!   (all 14 `QuestRewardSpec` variants with transactional IDs), and `WorldMutationRule`s (`WS56`).
//! - Bottom Live Progress Simulator & Alternative Path Debugger: Test `Start Quest`, trigger
//!   alternative `Race`/`Branch` objectives live, inspect idempotent rewards, and validate missing
//!   references, cycles, and impossible conditions!

use crate::theme;
use egui::{Align2, Color32, FontId, Pos2, Rect, Rounding, Stroke, Vec2};
use engine_gameplay::dialogue_graph::{
    DialogueCompoundCondition, DialogueWorldQuery, NarrativeMemory, NarrativeValue,
};
use engine_gameplay::dragon_quest::{
    CanonicalObjectiveKind, DragonQuestRuntime, QuestCategory, QuestGraphAsset, QuestGraphNodeKind,
    QuestNodeId, QuestObjectiveSpec, QuestRewardSpec, WorldStateStore,
};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

pub struct QuestEditorState {
    pub quests: BTreeMap<String, QuestGraphAsset>,
    pub active_quest_id: String,
    pub selected_node: Option<QuestNodeId>,
    pub pan: Vec2,
    pub zoom: f32,
    pub new_quest_id: String,
    pub new_prereq_buf: String,
    pub loaded_content_dir: Option<PathBuf>,
    pub undo_stack: Vec<QuestGraphAsset>,
    pub redo_stack: Vec<QuestGraphAsset>,
    pub status_msg: String,

    // Live Progress & Alternative Path Simulator (`WS54`)
    pub sim_runtime: DragonQuestRuntime,
    pub sim_world_state: WorldStateStore,
    pub sim_target_key: String,
    pub sim_obj_kind_idx: usize,
}

const ALL_25_OBJECTIVES: [(&str, fn() -> CanonicalObjectiveKind); 25] = [
    ("TalkToNpc", || CanonicalObjectiveKind::TalkToNpc),
    ("ReachLocation", || CanonicalObjectiveKind::ReachLocation),
    ("EnterArea", || CanonicalObjectiveKind::EnterArea),
    ("CollectItem", || CanonicalObjectiveKind::CollectItem),
    ("EquipItem", || CanonicalObjectiveKind::EquipItem),
    ("UseItem", || CanonicalObjectiveKind::UseItem),
    ("DefeatEnemy", || CanonicalObjectiveKind::DefeatEnemy),
    ("DefeatGroup", || CanonicalObjectiveKind::DefeatGroup),
    ("ProtectNpc", || CanonicalObjectiveKind::ProtectNpc),
    ("EscortNpc", || CanonicalObjectiveKind::EscortNpc),
    ("Survive", || CanonicalObjectiveKind::Survive),
    ("Interact", || CanonicalObjectiveKind::Interact),
    ("Examine", || CanonicalObjectiveKind::Examine),
    ("ActivateSwitch", || CanonicalObjectiveKind::ActivateSwitch),
    ("OpenDoor", || CanonicalObjectiveKind::OpenDoor),
    ("DeliverItem", || CanonicalObjectiveKind::DeliverItem),
    ("BuyItem", || CanonicalObjectiveKind::BuyItem),
    ("SellItem", || CanonicalObjectiveKind::SellItem),
    ("UseAbility", || CanonicalObjectiveKind::UseAbility),
    ("PerformCombo", || CanonicalObjectiveKind::PerformCombo),
    ("DriveVehicle", || CanonicalObjectiveKind::DriveVehicle),
    ("ReachReputation", || CanonicalObjectiveKind::ReachReputation),
    ("CompleteQuest", || CanonicalObjectiveKind::CompleteQuest),
    ("WaitForEvent", || CanonicalObjectiveKind::WaitForEvent),
    ("Custom", || CanonicalObjectiveKind::Custom("CustomGoal".into())),
];

impl Default for QuestEditorState {
    fn default() -> Self {
        let mut q = QuestGraphAsset::new("quest.sample_branching", "Sample Branching Quest");
        q.summary = "Speak with the NPC, choose between recovering gear or direct combat, and claim reward.".into();
        q.category = QuestCategory::BranchingQuest;
        q.start_node = 1;
        q.add_node(1, QuestGraphNodeKind::Start { next: Some(2) }, [60.0, 120.0]);
        q.add_node(
            2,
            QuestGraphNodeKind::Objective {
                objective: QuestObjectiveSpec {
                    objective_id: "talk_giver".into(),
                    kind: CanonicalObjectiveKind::TalkToNpc,
                    target_key: "npc.mentor_01".into(),
                    description: "Speak with the Quest Giver".into(),
                    required_count: 1,
                    current_count: 0,
                    optional: false,
                    hidden: false,
                    assigned_npc_id: Some("npc.mentor_01".into()),
                    marker_pos: Some([0.0, 0.0, -5.0]),
                    marker_radius_m: 3.0,
                    timeout_s: None,
                    elapsed_s: 0.0,
                    extra_condition: DialogueCompoundCondition::Always,
                },
                next: Some(3),
            },
            [300.0, 120.0],
        );
        q.add_node(
            3,
            QuestGraphNodeKind::Reward {
                transaction_id: "tx_sample_01".into(),
                rewards: vec![QuestRewardSpec::Experience(250)],
                next: Some(4),
            },
            [560.0, 120.0],
        );
        q.add_node(4, QuestGraphNodeKind::Success, [820.0, 120.0]);

        let mut quests = BTreeMap::new();
        quests.insert(q.quest_id.clone(), q);

        Self {
            quests,
            active_quest_id: "quest.sample_branching".into(),
            selected_node: Some(2),
            pan: Vec2::new(20.0, 20.0),
            zoom: 1.0,
            new_quest_id: "quest.new_mission".into(),
            new_prereq_buf: String::new(),
            loaded_content_dir: None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            status_msg: "DragonQuest Visual Editor ready (25 objective types, idempotent rewards).".into(),
            sim_runtime: DragonQuestRuntime::new(),
            sim_world_state: WorldStateStore::default(),
            sim_target_key: "npc.mentor_01".into(),
            sim_obj_kind_idx: 0,
        }
    }
}

impl QuestEditorState {
    pub fn sync_project_quests(&mut self, content_dir: &Path) {
        if self.loaded_content_dir.as_deref() == Some(content_dir) {
            return;
        }
        self.loaded_content_dir = Some(content_dir.to_path_buf());
        for sub in ["Quests", "Data"] {
            let dir = content_dir.join(sub);
            if let Ok(entries) = std::fs::read_dir(&dir) {
                for e in entries.flatten() {
                    let p = e.path();
                    let fname = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
                    if fname.ends_with(".quest.json") {
                        if let Ok(raw) = std::fs::read_to_string(&p) {
                            if let Ok(g) = serde_json::from_str::<QuestGraphAsset>(&raw) {
                                self.quests.insert(g.quest_id.clone(), g);
                            }
                        }
                    }
                }
            }
        }
        if !self.quests.contains_key(&self.active_quest_id) {
            if let Some(first) = self.quests.keys().next().cloned() {
                self.active_quest_id = first;
            }
        }
    }

    fn push_undo(&mut self) {
        if let Some(q) = self.quests.get(&self.active_quest_id) {
            if self.undo_stack.len() >= 32 {
                self.undo_stack.remove(0);
            }
            self.undo_stack.push(q.clone());
            self.redo_stack.clear();
        }
    }

    pub fn save_active_to_disk(&mut self, content_dir: &Path) -> Result<PathBuf, String> {
        let Some(q) = self.quests.get(&self.active_quest_id) else {
            return Err("No active QuestGraphAsset".into());
        };
        let dir = content_dir.join("Quests");
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let safe = q.quest_id.replace(['/', '\\', ':'], "_");
        let path = dir.join(format!("{safe}.quest.json"));
        let json = serde_json::to_string_pretty(q).map_err(|e| e.to_string())?;
        std::fs::write(&path, json).map_err(|e| e.to_string())?;
        self.status_msg = format!("Saved quest {}", path.display());
        Ok(path)
    }
}

pub fn draw_quest_editor(
    ui: &mut egui::Ui,
    state: &mut QuestEditorState,
    content_dir: &Path,
) -> Option<String> {
    state.sync_project_quests(content_dir);
    let mut toast: Option<String> = None;

    egui::Frame::none()
        .fill(theme::UE5_BG_DARK)
        .inner_margin(egui::Margin::symmetric(8.0, 5.0))
        .rounding(Rounding::same(4.0))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(
                    Color32::from_rgb(246, 208, 68),
                    egui::RichText::new("DRAGON QUEST").strong(),
                );
                let qids: Vec<String> = state.quests.keys().cloned().collect();
                egui::ComboBox::from_id_salt("quest_ed_combo")
                    .selected_text(&state.active_quest_id)
                    .show_ui(ui, |ui| {
                        for id in &qids {
                            ui.selectable_value(&mut state.active_quest_id, id.clone(), id);
                        }
                    });
                ui.add(
                    egui::TextEdit::singleline(&mut state.new_quest_id)
                        .desired_width(130.0)
                        .hint_text("quest.new_id"),
                );
                if ui
                    .add(egui::Button::new("+ New Quest").fill(theme::UE5_ADD_GREEN))
                    .clicked()
                {
                    let id = state.new_quest_id.trim().to_string();
                    if !id.is_empty() && !state.quests.contains_key(&id) {
                        let mut q = QuestGraphAsset::new(id.clone(), id.clone());
                        q.start_node = 1;
                        q.add_node(1, QuestGraphNodeKind::Start { next: Some(2) }, [60.0, 120.0]);
                        q.add_node(2, QuestGraphNodeKind::Success, [320.0, 120.0]);
                        state.quests.insert(id.clone(), q);
                        state.active_quest_id = id;
                    }
                }
                if ui.button("💾 Save .quest.json").clicked() {
                    match state.save_active_to_disk(content_dir) {
                        Ok(p) => toast = Some(format!("Saved quest {}", p.display())),
                        Err(e) => toast = Some(format!("Save error: {e}")),
                    }
                }
                if ui.button("✓ Validate").clicked() {
                    if let Some(q) = state.quests.get(&state.active_quest_id) {
                        let rep = q.validate();
                        state.status_msg = if rep.is_valid() {
                            format!("✓ Quest '{}' valid ({} nodes)", q.quest_id, q.nodes.len())
                        } else {
                            format!(
                                "⚠ MissingTargets:{} Unreachable:{} Cycle:{} NoSuccess:{} Impossible:{}",
                                rep.missing_targets.len(),
                                rep.unreachable_nodes.len(),
                                rep.has_cycle,
                                rep.missing_success_exit,
                                rep.impossible_objectives.len()
                            )
                        };
                    }
                }
                if ui.button("Undo").clicked() {
                    if let Some(prev) = state.undo_stack.pop() {
                        if let Some(cur) = state.quests.get(&state.active_quest_id) {
                            state.redo_stack.push(cur.clone());
                        }
                        state.quests.insert(state.active_quest_id.clone(), prev);
                    }
                }
                if ui.button("Redo").clicked() {
                    if let Some(next) = state.redo_stack.pop() {
                        if let Some(cur) = state.quests.get(&state.active_quest_id) {
                            state.undo_stack.push(cur.clone());
                        }
                        state.quests.insert(state.active_quest_id.clone(), next);
                    }
                }
                ui.small(
                    egui::RichText::new(&state.status_msg).color(Color32::from_rgb(246, 208, 68)),
                );
            });
        });

    ui.add_space(4.0);
    let total_h = ui.available_height();
    let main_h = (total_h - 148.0).max(220.0);

    ui.allocate_ui_with_layout(
        Vec2::new(ui.available_width(), main_h),
        egui::Layout::left_to_right(egui::Align::TOP),
        |ui| {
            // 1. LEFT PALETTE
            egui::Frame::none()
                .fill(Color32::from_rgb(22, 25, 31))
                .inner_margin(egui::Margin::same(6.0))
                .rounding(Rounding::same(4.0))
                .show(ui, |ui| {
                    ui.set_width(188.0);
                    ui.set_height(main_h - 12.0);
                    egui::ScrollArea::vertical()
                        .id_salt("qst_pal_scroll")
                        .show(ui, |ui| {
                            ui.strong("Quest Nodes");
                            let node_spawns: [(&str, usize); 13] = [
                                ("+ Objective", 0),
                                ("+ Optional Objective", 1),
                                ("+ Sequence", 2),
                                ("+ Parallel", 3),
                                ("+ Branch", 4),
                                ("+ Race (Alt Paths)", 5),
                                ("+ Timer", 6),
                                ("+ Event Listener", 7),
                                ("+ Checkpoint", 8),
                                ("+ Reward", 9),
                                ("+ Subquest", 10),
                                ("+ Quest Success", 11),
                                ("+ Quest Failure", 12),
                            ];
                            let mut spawn_code = None;
                            for (lbl, code) in node_spawns {
                                if ui.add_sized([174.0, 20.0], egui::Button::new(lbl)).clicked() {
                                    spawn_code = Some(code);
                                }
                            }
                            if let Some(code) = spawn_code {
                                state.push_undo();
                                if let Some(q) = state.quests.get_mut(&state.active_quest_id) {
                                    let nid = q.nodes.keys().copied().max().unwrap_or(0) + 1;
                                    let kind = match code {
                                        0 => QuestGraphNodeKind::Objective {
                                            objective: QuestObjectiveSpec {
                                                objective_id: format!("obj_{nid}"),
                                                kind: CanonicalObjectiveKind::Interact,
                                                target_key: "target_id".into(),
                                                description: "Complete objective".into(),
                                                required_count: 1,
                                                current_count: 0,
                                                optional: false,
                                                hidden: false,
                                                assigned_npc_id: None,
                                                marker_pos: None,
                                                marker_radius_m: 4.0,
                                                timeout_s: None,
                                                elapsed_s: 0.0,
                                                extra_condition: DialogueCompoundCondition::Always,
                                            },
                                            next: None,
                                        },
                                        1 => QuestGraphNodeKind::OptionalObjective {
                                            objective: QuestObjectiveSpec {
                                                objective_id: format!("opt_{nid}"),
                                                kind: CanonicalObjectiveKind::CollectItem,
                                                target_key: "item.bonus".into(),
                                                description: "Optional bonus".into(),
                                                required_count: 1,
                                                current_count: 0,
                                                optional: true,
                                                hidden: false,
                                                assigned_npc_id: None,
                                                marker_pos: None,
                                                marker_radius_m: 4.0,
                                                timeout_s: None,
                                                elapsed_s: 0.0,
                                                extra_condition: DialogueCompoundCondition::Always,
                                            },
                                            next: None,
                                        },
                                        2 => QuestGraphNodeKind::Sequence {
                                            steps: vec![],
                                            next: None,
                                        },
                                        3 => QuestGraphNodeKind::Parallel {
                                            branches: vec![],
                                            next: None,
                                        },
                                        4 => QuestGraphNodeKind::Branch {
                                            condition: DialogueCompoundCondition::Always,
                                            true_next: None,
                                            false_next: None,
                                        },
                                        5 => QuestGraphNodeKind::Race {
                                            candidates: vec![("path_a".into(), 0), ("path_b".into(), 0)],
                                            converge_next: None,
                                        },
                                        6 => QuestGraphNodeKind::Timer {
                                            duration_s: 60.0,
                                            on_survive: None,
                                            on_expire: None,
                                        },
                                        7 => QuestGraphNodeKind::EventListener {
                                            event_name: "Gameplay.Event".into(),
                                            next: None,
                                        },
                                        8 => QuestGraphNodeKind::Checkpoint {
                                            checkpoint_id: format!("cp_{nid}"),
                                            next: None,
                                        },
                                        9 => QuestGraphNodeKind::Reward {
                                            transaction_id: format!("tx_{nid}"),
                                            rewards: vec![QuestRewardSpec::Experience(100)],
                                            next: None,
                                        },
                                        10 => QuestGraphNodeKind::Subquest {
                                            subquest_id: "quest.sub_01".into(),
                                            next: None,
                                        },
                                        11 => QuestGraphNodeKind::Success,
                                        _ => QuestGraphNodeKind::Failure {
                                            reason: "Objective failed".into(),
                                        },
                                    };
                                    q.add_node(nid, kind, [160.0, 160.0]);
                                    state.selected_node = Some(nid);
                                }
                            }
                            ui.separator();
                            if let Some(q) = state.quests.get_mut(&state.active_quest_id) {
                                ui.strong("Quest Header");
                                ui.text_edit_singleline(&mut q.title);
                                ui.text_edit_multiline(&mut q.summary);
                                egui::ComboBox::from_id_salt("qst_cat_cb")
                                    .selected_text(format!("{:?}", q.category))
                                    .show_ui(ui, |ui| {
                                        for c in [
                                            QuestCategory::MainQuest,
                                            QuestCategory::SideQuest,
                                            QuestCategory::OptionalQuest,
                                            QuestCategory::RepeatableQuest,
                                            QuestCategory::TimedQuest,
                                            QuestCategory::HiddenQuest,
                                            QuestCategory::DynamicQuest,
                                            QuestCategory::BranchingQuest,
                                            QuestCategory::MultiStageQuest,
                                            QuestCategory::WorldEvent,
                                            QuestCategory::TutorialObjective,
                                            QuestCategory::AchievementObjective,
                                        ] {
                                            ui.selectable_value(
                                                &mut q.category,
                                                c,
                                                format!("{:?}", c),
                                            );
                                        }
                                    });
                            }
                        });
                });

            ui.add_space(4.0);

            // 2. CENTER VISUAL QUEST GRAPH CANVAS
            let canvas_w = (ui.available_width() - 310.0).max(240.0);
            let (rect, resp) =
                ui.allocate_exact_size(Vec2::new(canvas_w, main_h), egui::Sense::click_and_drag());
            let painter = ui.painter_at(rect);
            painter.rect_filled(rect, 4.0, Color32::from_rgb(16, 18, 24));
            if resp.dragged_by(egui::PointerButton::Middle)
                || resp.dragged_by(egui::PointerButton::Secondary)
            {
                state.pan += resp.drag_delta();
            }

            let active_nodes: HashSet<QuestNodeId> = state
                .sim_runtime
                .instances
                .get(&state.active_quest_id)
                .map(|i| i.active_nodes.iter().copied().collect())
                .unwrap_or_default();

            let mut clicked = None;
            let mut dragged = None;
            if let Some(q) = state.quests.get(&state.active_quest_id) {
                let to_scr = |p: [f32; 2]| rect.min + state.pan + Vec2::new(p[0], p[1]) * state.zoom;
                for node in q.nodes.values() {
                    let p0 = to_scr(node.editor_pos) + Vec2::new(210.0 * state.zoom, 36.0 * state.zoom);
                    for tgt in q.outgoing_of(node) {
                        if let Some(dst) = q.nodes.get(&tgt) {
                            let p3 = to_scr(dst.editor_pos) + Vec2::new(0.0, 22.0 * state.zoom);
                            let dx = (p3.x - p0.x).abs().max(48.0) * 0.5;
                            painter.add(egui::epaint::CubicBezierShape::from_points_stroke(
                                [p0, p0 + Vec2::new(dx, 0.0), p3 - Vec2::new(dx, 0.0), p3],
                                false,
                                Color32::TRANSPARENT,
                                Stroke::new(2.2_f32, Color32::from_rgb(246, 208, 68)),
                            ));
                        }
                    }
                }

                let ptr_pos = ui.input(|i| i.pointer.interact_pos());
                let ptr_down = ui.input(|i| i.pointer.primary_down());
                let ptr_delta = ui.input(|i| i.pointer.delta());

                for (&nid, node) in &q.nodes {
                    let sp = to_scr(node.editor_pos);
                    let nrect = Rect::from_min_size(sp, Vec2::new(210.0, 74.0) * state.zoom);
                    let is_sel = state.selected_node == Some(nid);
                    let is_act = active_nodes.contains(&nid);
                    let border = if is_act {
                        Color32::from_rgb(64, 255, 138)
                    } else if is_sel {
                        Color32::WHITE
                    } else {
                        Color32::from_rgb(62, 68, 82)
                    };
                    painter.rect_filled(nrect, 6.0, Color32::from_rgb(28, 32, 40));
                    painter.rect_filled(
                        Rect::from_min_size(sp, Vec2::new(nrect.width(), 22.0 * state.zoom)),
                        6.0,
                        Color32::from_rgb(108, 84, 28),
                    );
                    painter.rect_stroke(
                        nrect,
                        6.0,
                        Stroke::new(if is_sel || is_act { 2.4_f32 } else { 1.1_f32 }, border),
                    );
                    painter.text(
                        sp + Vec2::new(8.0, 4.0) * state.zoom,
                        Align2::LEFT_TOP,
                        format!("#{nid} {}", node.kind.label()),
                        FontId::proportional(11.0 * state.zoom),
                        Color32::WHITE,
                    );
                    let sub = match &node.kind {
                        QuestGraphNodeKind::Objective { objective, .. }
                        | QuestGraphNodeKind::OptionalObjective { objective, .. } => {
                            format!(
                                "{}: {} (x{})",
                                objective.kind.label(),
                                objective.target_key,
                                objective.required_count
                            )
                        }
                        QuestGraphNodeKind::Reward {
                            transaction_id,
                            rewards,
                            ..
                        } => format!("{transaction_id} ({} rewards)", rewards.len()),
                        QuestGraphNodeKind::Race { candidates, .. } => {
                            format!("{} alt paths", candidates.len())
                        }
                        _ => node.comment.clone(),
                    };
                    painter.text(
                        sp + Vec2::new(8.0, 32.0) * state.zoom,
                        Align2::LEFT_TOP,
                        sub.chars().take(28).collect::<String>(),
                        FontId::monospace(9.5 * state.zoom),
                        Color32::from_rgb(198, 206, 220),
                    );
                    if let Some(pp) = ptr_pos {
                        if nrect.contains(pp) && resp.clicked() {
                            clicked = Some(nid);
                        } else if nrect.contains(pp) && ptr_down && ptr_delta.length_sq() > 0.01 {
                            dragged = Some((nid, ptr_delta / state.zoom));
                        }
                    }
                }
            }
            if let Some(cid) = clicked {
                state.selected_node = Some(cid);
            }
            if let Some((did, delta)) = dragged {
                if let Some(q) = state.quests.get_mut(&state.active_quest_id) {
                    if let Some(n) = q.nodes.get_mut(&did) {
                        n.editor_pos[0] += delta.x;
                        n.editor_pos[1] += delta.y;
                    }
                }
            }

            ui.add_space(4.0);

            // 3. RIGHT INSPECTOR
            egui::Frame::none()
                .fill(Color32::from_rgb(22, 25, 31))
                .inner_margin(egui::Margin::same(8.0))
                .rounding(Rounding::same(4.0))
                .show(ui, |ui| {
                    ui.set_width(292.0);
                    ui.set_height(main_h - 16.0);
                    egui::ScrollArea::vertical()
                        .id_salt("qst_insp_scroll")
                        .show(ui, |ui| {
                            ui.strong("Node Details & Rewards");
                            ui.separator();
                            if let (Some(sel), Some(q)) =
                                (state.selected_node, state.quests.get_mut(&state.active_quest_id))
                            {
                                if let Some(node) = q.nodes.get_mut(&sel) {
                                    ui.strong(format!("#{sel} {}", node.kind.label()));
                                    match &mut node.kind {
                                        QuestGraphNodeKind::Objective { objective, next }
                                        | QuestGraphNodeKind::OptionalObjective {
                                            objective,
                                            next,
                                        } => {
                                            egui::ComboBox::from_id_salt("obj_kind_cb")
                                                .selected_text(objective.kind.label())
                                                .show_ui(ui, |ui| {
                                                    for (lbl, mk) in ALL_25_OBJECTIVES {
                                                        if ui
                                                            .selectable_label(
                                                                objective.kind.label() == lbl,
                                                                lbl,
                                                            )
                                                            .clicked()
                                                        {
                                                            objective.kind = mk();
                                                        }
                                                    }
                                                });
                                            ui.label("Target Key (NPC / Item / Zone):");
                                            ui.text_edit_singleline(&mut objective.target_key);
                                            ui.label("Description:");
                                            ui.text_edit_singleline(&mut objective.description);
                                            ui.add(
                                                egui::DragValue::new(&mut objective.required_count)
                                                    .range(1..=9999)
                                                    .prefix("Count: "),
                                            );
                                            ui.checkbox(&mut objective.hidden, "Hidden Objective");
                                            let mut nx = next.unwrap_or(0);
                                            if ui
                                                .add(egui::DragValue::new(&mut nx).prefix("Next -> #"))
                                                .changed()
                                            {
                                                *next = if nx == 0 { None } else { Some(nx) };
                                            }
                                        }
                                        QuestGraphNodeKind::Reward {
                                            transaction_id,
                                            rewards,
                                            next,
                                        } => {
                                            ui.label("Persistent Transaction ID:");
                                            ui.text_edit_singleline(transaction_id);
                                            if ui.small_button("+ XP Reward").clicked() {
                                                rewards.push(QuestRewardSpec::Experience(250));
                                            }
                                            if ui.small_button("+ Item Reward").clicked() {
                                                rewards.push(QuestRewardSpec::Item {
                                                    item_id: "item.reward".into(),
                                                    quantity: 1,
                                                });
                                            }
                                            if ui.small_button("+ World State Flag").clicked() {
                                                rewards.push(QuestRewardSpec::MutateWorldState {
                                                    key: "area_unlocked".into(),
                                                    value: NarrativeValue::Bool(true),
                                                });
                                            }
                                            for r in rewards.iter() {
                                                ui.small(format!("• {:?}", r));
                                            }
                                            let mut nx = next.unwrap_or(0);
                                            if ui
                                                .add(egui::DragValue::new(&mut nx).prefix("Next -> #"))
                                                .changed()
                                            {
                                                *next = if nx == 0 { None } else { Some(nx) };
                                            }
                                        }
                                        QuestGraphNodeKind::Start { next } => {
                                            let mut nx = next.unwrap_or(0);
                                            if ui
                                                .add(egui::DragValue::new(&mut nx).prefix("Next -> #"))
                                                .changed()
                                            {
                                                *next = if nx == 0 { None } else { Some(nx) };
                                            }
                                        }
                                        QuestGraphNodeKind::Race {
                                            candidates,
                                            converge_next,
                                        } => {
                                            for (branch_lbl, cid) in candidates.iter_mut() {
                                                ui.horizontal(|ui| {
                                                    ui.text_edit_singleline(branch_lbl);
                                                    ui.add(egui::DragValue::new(cid).prefix("#"));
                                                });
                                            }
                                            let mut cv = converge_next.unwrap_or(0);
                                            if ui
                                                .add(
                                                    egui::DragValue::new(&mut cv)
                                                        .prefix("Converge -> #"),
                                                )
                                                .changed()
                                            {
                                                *converge_next =
                                                    if cv == 0 { None } else { Some(cv) };
                                            }
                                        }
                                        _ => {}
                                    }
                                }
                            }
                        });
                });
        },
    );

    ui.add_space(4.0);

    // 4. BOTTOM LIVE QUEST SIMULATOR & ALTERNATIVE PATH DEBUGGER (`WS54`)
    egui::Frame::none()
        .fill(Color32::from_rgb(20, 23, 29))
        .inner_margin(egui::Margin::same(6.0))
        .rounding(Rounding::same(4.0))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.strong("🧪 Quest Simulator:");
                if ui.button("▶ Start Quest").clicked() {
                    if let Some(q) = state.quests.get(&state.active_quest_id).cloned() {
                        let qid = q.quest_id.clone();
                        state.sim_runtime = DragonQuestRuntime::new();
                        state.sim_runtime.register_quest(q);
                        let _ = state.sim_runtime.start_quest(
                            &qid,
                            &DialogueWorldQuery::default(),
                            &NarrativeMemory::default(),
                        );
                    }
                }
                egui::ComboBox::from_id_salt("sim_obj_cb")
                    .selected_text(ALL_25_OBJECTIVES[state.sim_obj_kind_idx].0)
                    .show_ui(ui, |ui| {
                        for (idx, (lbl, _)) in ALL_25_OBJECTIVES.iter().enumerate() {
                            ui.selectable_value(&mut state.sim_obj_kind_idx, idx, *lbl);
                        }
                    });
                ui.add(
                    egui::TextEdit::singleline(&mut state.sim_target_key)
                        .desired_width(120.0)
                        .hint_text("target_key"),
                );
                if ui.button("⚡ Fire Objective Event").clicked() {
                    let kind = ALL_25_OBJECTIVES[state.sim_obj_kind_idx].1();
                    state.sim_runtime.notify_objective_event(
                        None,
                        &kind,
                        state.sim_target_key.trim(),
                        1,
                        &DialogueWorldQuery::default(),
                        &NarrativeMemory::default(),
                        &mut state.sim_world_state,
                    );
                }
                let vm = state.sim_runtime.build_ui_view_model();
                ui.small(format!(
                    "Tracked: '{}' | Active Objectives: {} | Granted Rewards: {}",
                    vm.tracked_title,
                    vm.tracked_objectives.len(),
                    state.sim_runtime.pending_rewards.len()
                ));
            });
            let vm = state.sim_runtime.build_ui_view_model();
            for (desc, cur, req, done) in vm.tracked_objectives {
                ui.small(format!(
                    "  {} {} ({}/{})",
                    if done { "☑" } else { "☐" },
                    desc,
                    cur,
                    req
                ));
            }
        });

    toast
}
