//! UE5-Style Visual Behavior Tree & Blackboard Editor (`behavior_tree_editor.rs`).
//! Features:
//! - Top-down hierarchical UE5 Behavior Tree canvas (`Root`, `Selector`, `Sequence`, `Task`)
//! - Attached `Decorator` (with `Observer Aborts`) & `Service` bars on every node
//! - Live PIE Debugger: highlights the active AI branch in gold & streams live Blackboard keys
//! - Live `PDA_EnemyAIConfig` & `CombatCoordinator` tuning applied immediately to scene enemies
//! - JSON persistence (`Saved/behavior_trees/*.bt.json`) + instant presets (Melee / Ranged / Support)

use crate::{theme, EditorApp};
use egui::epaint::CubicBezierShape;
use egui::{Align2, Color32, FontId, Pos2, Rect, RichText, Rounding, Sense, Stroke, Vec2};
use engine_gameplay::enemy_ai::{bb_keys, EnemyAIConfig, EnemyAIState};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BtNodeKind {
    Root,
    Selector,
    Sequence,
    SimpleParallel,
    TaskMoveTo,
    TaskRunEqsFlank,
    TaskExecuteAttack,
    TaskInvestigate,
    TaskRetreat,
    TaskWaitIdle,
}

impl BtNodeKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Root => "ROOT",
            Self::Selector => "Selector",
            Self::Sequence => "Sequence",
            Self::SimpleParallel => "Simple Parallel",
            Self::TaskMoveTo => "Task: Move To",
            Self::TaskRunEqsFlank => "Task: Run EQS Flank",
            Self::TaskExecuteAttack => "Task: Execute Attack",
            Self::TaskInvestigate => "Task: Investigate",
            Self::TaskRetreat => "Task: Retreat",
            Self::TaskWaitIdle => "Task: Idle / Patrol",
        }
    }

    pub fn header_color(self) -> Color32 {
        match self {
            Self::Root => Color32::from_rgb(56, 62, 74),
            Self::Selector | Self::Sequence | Self::SimpleParallel => Color32::from_rgb(66, 76, 94),
            _ => Color32::from_rgb(98, 56, 138), // UE5 Purple for Tasks
        }
    }

    pub fn is_composite(self) -> bool {
        matches!(self, Self::Root | Self::Selector | Self::Sequence | Self::SimpleParallel)
    }

    pub fn associated_state(self) -> Option<EnemyAIState> {
        match self {
            Self::TaskRetreat => Some(EnemyAIState::Retreat),
            Self::TaskExecuteAttack => Some(EnemyAIState::Attack),
            Self::TaskRunEqsFlank | Self::TaskMoveTo => Some(EnemyAIState::Combat),
            Self::TaskInvestigate => Some(EnemyAIState::Investigate),
            Self::TaskWaitIdle => Some(EnemyAIState::Idle),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BtDecoratorBadge {
    pub condition: String,
    pub observer_aborts: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BtServiceBadge {
    pub name: String,
    pub interval_sec: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BtVisualNode {
    pub id: u32,
    pub title: String,
    pub kind: BtNodeKind,
    pub pos: [f32; 2],
    pub children: Vec<u32>,
    pub decorators: Vec<BtDecoratorBadge>,
    pub services: Vec<BtServiceBadge>,
    pub highlight_state: Option<EnemyAIState>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BehaviorTreeAsset {
    pub name: String,
    pub next_id: u32,
    pub root_id: u32,
    pub nodes: HashMap<u32, BtVisualNode>,
    pub config: EnemyAIConfig,
}

impl BehaviorTreeAsset {
    /// Builds the complete UE5 `BT_BaseEnemy` tree matching `engine_gameplay::enemy_ai`.
    pub fn preset_enemy(name: impl Into<String>, config: EnemyAIConfig) -> Self {
        let mut nodes = HashMap::new();
        let mut add = |id: u32,
                       title: &str,
                       kind: BtNodeKind,
                       pos: [f32; 2],
                       children: Vec<u32>,
                       decorators: Vec<BtDecoratorBadge>,
                       services: Vec<BtServiceBadge>,
                       highlight_state: Option<EnemyAIState>| {
            nodes.insert(
                id,
                BtVisualNode {
                    id,
                    title: title.into(),
                    kind,
                    pos,
                    children,
                    decorators,
                    services,
                    highlight_state,
                },
            );
        };

        add(1, "ROOT", BtNodeKind::Root, [360.0, 24.0], vec![2], vec![], vec![], None);
        add(
            2,
            "AI State Selector",
            BtNodeKind::Selector,
            [340.0, 118.0],
            vec![3, 4, 5, 6],
            vec![],
            vec![BtServiceBadge {
                name: "BTS_UpdatePerception & Threat".into(),
                interval_sec: 0.1,
            }],
            None,
        );
        // Branch 1: Retreat
        add(
            3,
            "Retreat Branch",
            BtNodeKind::Sequence,
            [40.0, 260.0],
            vec![7],
            vec![BtDecoratorBadge {
                condition: "HP <= RetreatRatio".into(),
                observer_aborts: "Both".into(),
            }],
            vec![],
            Some(EnemyAIState::Retreat),
        );
        add(7, "Move Away (Retreat)", BtNodeKind::TaskRetreat, [40.0, 415.0], vec![], vec![], vec![], Some(EnemyAIState::Retreat));

        // Branch 2: Combat / Attack
        add(
            4,
            "Combat Selector",
            BtNodeKind::Selector,
            [260.0, 260.0],
            vec![8, 9],
            vec![BtDecoratorBadge {
                condition: "HasLOS || Threat >= 45".into(),
                observer_aborts: "Both".into(),
            }],
            vec![BtServiceBadge {
                name: "BTS_RequestAttackToken".into(),
                interval_sec: 0.2,
            }],
            Some(EnemyAIState::Combat),
        );
        add(
            8,
            "Execute Attack",
            BtNodeKind::TaskExecuteAttack,
            [200.0, 425.0],
            vec![],
            vec![BtDecoratorBadge {
                condition: "HasAttackToken & InRange".into(),
                observer_aborts: "Self".into(),
            }],
            vec![],
            Some(EnemyAIState::Attack),
        );
        add(
            9,
            "Run EQS Flank & Chase",
            BtNodeKind::TaskRunEqsFlank,
            [390.0, 425.0],
            vec![],
            vec![],
            vec![],
            Some(EnemyAIState::Combat),
        );

        // Branch 3: Investigate
        add(
            5,
            "Investigate Branch",
            BtNodeKind::Sequence,
            [520.0, 260.0],
            vec![10],
            vec![BtDecoratorBadge {
                condition: "LastKnownLoc Set".into(),
                observer_aborts: "Lower Priority".into(),
            }],
            vec![],
            Some(EnemyAIState::Investigate),
        );
        add(10, "Investigate Noise/Trail", BtNodeKind::TaskInvestigate, [520.0, 415.0], vec![], vec![], vec![], Some(EnemyAIState::Investigate));

        // Branch 4: Idle / Patrol
        add(
            6,
            "Idle / Patrol Fallback",
            BtNodeKind::TaskWaitIdle,
            [725.0, 260.0],
            vec![],
            vec![],
            vec![],
            Some(EnemyAIState::Idle),
        );

        Self {
            name: name.into(),
            next_id: 11,
            root_id: 1,
            nodes,
            config,
        }
    }

    pub fn add_child(&mut self, parent_id: u32, title: &str, kind: BtNodeKind) -> Option<u32> {
        let ppos = self.nodes.get(&parent_id)?.pos;
        let child_idx = self.nodes.get(&parent_id)?.children.len() as f32;
        let id = self.next_id;
        self.next_id += 1;
        let node = BtVisualNode {
            id,
            title: title.into(),
            kind,
            pos: [ppos[0] + (child_idx - 0.5) * 190.0, ppos[1] + 150.0],
            children: Vec::new(),
            decorators: Vec::new(),
            services: Vec::new(),
            highlight_state: kind.associated_state(),
        };
        self.nodes.insert(id, node);
        if let Some(p) = self.nodes.get_mut(&parent_id) {
            p.children.push(id);
        }
        Some(id)
    }

    pub fn delete_node(&mut self, node_id: u32) {
        if node_id == self.root_id {
            return;
        }
        self.nodes.remove(&node_id);
        for n in self.nodes.values_mut() {
            n.children.retain(|&c| c != node_id);
        }
    }

    /// Cleanly lays out the tree top-down by depth level (UE5 Auto-Layout).
    pub fn auto_layout(&mut self) {
        let mut levels: Vec<Vec<u32>> = Vec::new();
        let mut queue = std::collections::VecDeque::new();
        let mut visited = std::collections::HashSet::new();
        queue.push_back((self.root_id, 0usize));
        visited.insert(self.root_id);
        while let Some((nid, depth)) = queue.pop_front() {
            if levels.len() <= depth {
                levels.push(Vec::new());
            }
            levels[depth].push(nid);
            if let Some(n) = self.nodes.get(&nid) {
                for &c in &n.children {
                    if visited.insert(c) {
                        queue.push_back((c, depth + 1));
                    }
                }
            }
        }
        for (depth, row) in levels.iter().enumerate() {
            let total_w = (row.len().saturating_sub(1)) as f32 * 210.0;
            let start_x = 420.0 - total_w * 0.5;
            for (i, &nid) in row.iter().enumerate() {
                if let Some(n) = self.nodes.get_mut(&nid) {
                    n.pos = [(start_x + i as f32 * 210.0).max(24.0), 28.0 + depth as f32 * 145.0];
                }
            }
        }
    }
}

pub struct BehaviorTreeEditorState {
    pub trees: HashMap<String, BehaviorTreeAsset>,
    pub active_tree: String,
    pub selected_node: Option<u32>,
    pub pan: Vec2,
    pub right_tab_blackboard: bool,
    pub new_bt_name: String,
    pub new_dec_cond: String,
    pub new_dec_abort: String,
}

impl Default for BehaviorTreeEditorState {
    fn default() -> Self {
        let mut trees = HashMap::new();
        trees.insert(
            "BT_NPC_Default".into(),
            BehaviorTreeAsset::preset_enemy("BT_NPC_Default", EnemyAIConfig::ranged_shooter()),
        );
        Self {
            trees,
            active_tree: "BT_NPC_Default".into(),
            selected_node: Some(2),
            pan: Vec2::ZERO,
            right_tab_blackboard: true,
            new_bt_name: "BT_CustomEnemy".into(),
            new_dec_cond: "HasLineOfSight == true".into(),
            new_dec_abort: "Both".into(),
        }
    }
}

impl BehaviorTreeEditorState {
    /// Installs the `BT_ZombieEnemy` Behavior Tree (used exclusively by the Survival Horror template).
    pub fn install_zombie_behavior_tree(&mut self) {
        self.trees.insert(
            "BT_ZombieEnemy".into(),
            BehaviorTreeAsset::preset_enemy("BT_ZombieEnemy", EnemyAIConfig::melee_zombie()),
        );
        self.active_tree = "BT_ZombieEnemy".into();
    }
}

impl EditorApp {
    pub(crate) fn draw_behavior_tree_editor_body(&mut self, ui: &mut egui::Ui) {
        let live_state = self
            .zombie_enemies
            .first()
            .map(|z| z.ai.blackboard.get_state(bb_keys::AI_STATE));

                // 1. TOP TOOLBAR
                let mut apply_cfg_to_zombies: Option<EnemyAIConfig> = None;
                let mut save_req = false;
                ui.horizontal_wrapped(|ui| {
                    let names: Vec<String> = self.bt_editor.trees.keys().cloned().collect();
                    egui::ComboBox::from_id_salt("bt_active_combo")
                        .selected_text(&self.bt_editor.active_tree)
                        .show_ui(ui, |ui| {
                            for n in names {
                                ui.selectable_value(&mut self.bt_editor.active_tree, n.clone(), n);
                            }
                        });

                    ui.add_sized(
                        [125.0, 20.0],
                        egui::TextEdit::singleline(&mut self.bt_editor.new_bt_name).hint_text("BT_NewName"),
                    );
                    if ui.add(egui::Button::new("+ New BT").fill(theme::UE5_ADD_GREEN)).clicked() {
                        let name = self.bt_editor.new_bt_name.trim().to_string();
                        if !name.is_empty() {
                            self.bt_editor.trees.insert(
                                name.clone(),
                                BehaviorTreeAsset::preset_enemy(name.clone(), EnemyAIConfig::melee_zombie()),
                            );
                            self.bt_editor.active_tree = name;
                            self.bt_editor.selected_node = Some(2);
                        }
                    }

                    ui.separator();
                    if ui.button("Auto-Layout").clicked() {
                        if let Some(tree) = self.bt_editor.trees.get_mut(&self.bt_editor.active_tree) {
                            tree.auto_layout();
                            self.bt_editor.pan = Vec2::ZERO;
                        }
                    }
                    ui.menu_button("Presets", |ui| {
                        if ui.button("Melee Zombie").clicked() {
                            if let Some(tree) = self.bt_editor.trees.get_mut(&self.bt_editor.active_tree) {
                                tree.config = EnemyAIConfig::melee_zombie();
                            }
                            ui.close_menu();
                        }
                        if ui.button("Ranged Shooter").clicked() {
                            if let Some(tree) = self.bt_editor.trees.get_mut(&self.bt_editor.active_tree) {
                                tree.config = EnemyAIConfig::ranged_shooter();
                            }
                            ui.close_menu();
                        }
                        if ui.button("Support Medic").clicked() {
                            if let Some(tree) = self.bt_editor.trees.get_mut(&self.bt_editor.active_tree) {
                                tree.config = EnemyAIConfig::support_medic();
                            }
                            ui.close_menu();
                        }
                    });
                    if ui.add(egui::Button::new("Apply to Enemies").fill(theme::UE5_ACCENT)).clicked() {
                        if let Some(tree) = self.bt_editor.trees.get(&self.bt_editor.active_tree) {
                            apply_cfg_to_zombies = Some(tree.config.clone());
                        }
                    }
                    if ui.button("Save .bt.json").clicked() {
                        save_req = true;
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if let Some(st) = live_state {
                            let badge = if self.pie_active {
                                format!("LIVE PIE: {:?}", st)
                            } else {
                                format!("State: {:?}", st)
                            };
                            let col = if self.pie_active {
                                Color32::from_rgb(245, 200, 56)
                            } else {
                                Color32::from_rgb(140, 150, 168)
                            };
                            ui.colored_label(col, RichText::new(badge).strong());
                        }
                    });
                });
                ui.separator();

                // 2. MAIN SPLIT: LEFT CANVAS + RIGHT DETAILS/BLACKBOARD PANEL
                let avail = ui.available_size();
                let right_w = 290.0;
                let canvas_w = (avail.x - right_w - 12.0).max(360.0);
                let body_h = (avail.y - 6.0).max(320.0);

                ui.horizontal_top(|ui| {
                    // 2a. BEHAVIOR TREE TOP-DOWN CANVAS
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(canvas_w, body_h), Sense::click_and_drag());
                    if resp.dragged_by(egui::PointerButton::Middle) || resp.dragged_by(egui::PointerButton::Secondary) {
                        self.bt_editor.pan += resp.drag_delta();
                    }
                    let p = ui.painter_at(rect);
                    p.rect_filled(rect, Rounding::same(4.0), Color32::from_rgb(20, 22, 27));

                    // Background UE5 dot/grid lines
                    let step = 32.0;
                    let ox = self.bt_editor.pan.x.rem_euclid(step);
                    let oy = self.bt_editor.pan.y.rem_euclid(step);
                    let gcol = Color32::from_rgba_unmultiplied(70, 78, 92, 55);
                    let mut gx = rect.left() + ox;
                    while gx < rect.right() {
                        p.line_segment([Pos2::new(gx, rect.top()), Pos2::new(gx, rect.bottom())], Stroke::new(1.0_f32, gcol));
                        gx += step;
                    }
                    let mut gy = rect.top() + oy;
                    while gy < rect.bottom() {
                        p.line_segment([Pos2::new(rect.left(), gy), Pos2::new(rect.right(), gy)], Stroke::new(1.0_f32, gcol));
                        gy += step;
                    }

                    if let Some(tree) = self.bt_editor.trees.get_mut(&self.bt_editor.active_tree) {
                        let node_w = 176.0_f32;
                        // Precompute node rects
                        let mut rects: HashMap<u32, Rect> = HashMap::new();
                        for (&nid, n) in &tree.nodes {
                            let extra_h = (n.decorators.len() as f32 * 20.0) + (n.services.len() as f32 * 18.0);
                            let h = 54.0 + extra_h;
                            let tl = rect.min + Vec2::new(n.pos[0], n.pos[1]) + self.bt_editor.pan;
                            rects.insert(nid, Rect::from_min_size(tl, Vec2::new(node_w, h)));
                        }

                        // Draw Parent -> Child Bezier Wires
                        for (&pid, parent) in &tree.nodes {
                            if let Some(&pr) = rects.get(&pid) {
                                let p_out = Pos2::new(pr.center().x, pr.bottom());
                                for &cid in &parent.children {
                                    if let Some(&cr) = rects.get(&cid) {
                                        let c_in = Pos2::new(cr.center().x, cr.top());
                                        let is_live_edge = self.pie_active
                                            && tree.nodes.get(&cid).and_then(|c| c.highlight_state) == live_state
                                            && live_state.is_some();
                                        let wcol = if is_live_edge {
                                            Color32::from_rgb(250, 206, 52)
                                        } else {
                                            Color32::from_rgb(138, 148, 166)
                                        };
                                        let mid_y = (p_out.y + c_in.y) * 0.5;
                                        p.add(CubicBezierShape::from_points_stroke(
                                            [p_out, Pos2::new(p_out.x, mid_y), Pos2::new(c_in.x, mid_y), c_in],
                                            false,
                                            Color32::TRANSPARENT,
                                            Stroke::new(if is_live_edge { 3.0_f32 } else { 1.8_f32 }, wcol),
                                        ));
                                    }
                                }
                            }
                        }

                        // Draw & Interact with Nodes
                        let ids: Vec<u32> = tree.nodes.keys().copied().collect();
                        for nid in ids {
                            let Some(&nr) = rects.get(&nid) else { continue };
                            let n_resp = ui.interact(nr, egui::Id::new(("bt_node", nid)), Sense::click_and_drag());
                            if n_resp.clicked() {
                                self.bt_editor.selected_node = Some(nid);
                            }
                            if n_resp.dragged_by(egui::PointerButton::Primary) {
                                self.bt_editor.selected_node = Some(nid);
                                let d = n_resp.drag_delta();
                                if let Some(n) = tree.nodes.get_mut(&nid) {
                                    n.pos[0] += d.x;
                                    n.pos[1] += d.y;
                                }
                            }

                            let Some(n) = tree.nodes.get(&nid) else { continue };
                            let is_sel = self.bt_editor.selected_node == Some(nid);
                            let is_active_live = self.pie_active && n.highlight_state.is_some() && n.highlight_state == live_state;

                            let border_col = if is_active_live {
                                Color32::from_rgb(255, 212, 48)
                            } else if is_sel {
                                theme::UE5_ACCENT
                            } else {
                                Color32::from_rgb(64, 70, 84)
                            };
                            p.rect_filled(nr, Rounding::same(6.0), Color32::from_rgb(30, 34, 42));
                            p.rect_stroke(nr, Rounding::same(6.0), Stroke::new(if is_active_live || is_sel { 2.4_f32 } else { 1.2_f32 }, border_col));

                            let mut y = nr.top();
                            // Attached Decorators (UE5 Blue bars)
                            for dec in &n.decorators {
                                let dr = Rect::from_min_size(Pos2::new(nr.left() + 3.0, y + 2.0), Vec2::new(node_w - 6.0, 17.0));
                                p.rect_filled(dr, Rounding::same(3.0), Color32::from_rgb(32, 92, 168));
                                p.text(
                                    dr.center(),
                                    Align2::CENTER_CENTER,
                                    format!("{} [{}]", dec.condition, dec.observer_aborts),
                                    FontId::proportional(9.5),
                                    Color32::WHITE,
                                );
                                y += 20.0;
                            }

                            // Node Header
                            let hr = Rect::from_min_size(Pos2::new(nr.left() + 1.0, y + 1.0), Vec2::new(node_w - 2.0, 24.0));
                            p.rect_filled(hr, Rounding::same(4.0), n.kind.header_color());
                            p.text(
                                hr.center(),
                                Align2::CENTER_CENTER,
                                &n.title,
                                FontId::proportional(11.5),
                                Color32::WHITE,
                            );
                            y += 26.0;

                            // Node Type Subtitle
                            p.text(
                                Pos2::new(nr.center().x, y + 9.0),
                                Align2::CENTER_CENTER,
                                n.kind.label(),
                                FontId::proportional(10.0),
                                Color32::from_rgb(175, 184, 198),
                            );
                            y += 22.0;

                            // Attached Services (UE5 Green bars)
                            for svc in &n.services {
                                let sr = Rect::from_min_size(Pos2::new(nr.left() + 3.0, y), Vec2::new(node_w - 6.0, 16.0));
                                p.rect_filled(sr, Rounding::same(3.0), Color32::from_rgb(36, 124, 72));
                                p.text(
                                    sr.center(),
                                    Align2::CENTER_CENTER,
                                    format!("{} ({:.1}s)", svc.name, svc.interval_sec),
                                    FontId::proportional(9.5),
                                    Color32::WHITE,
                                );
                                y += 18.0;
                            }
                        }
                    }

                    ui.separator();

                    // 2b. RIGHT PANEL: NODE DETAILS | BLACKBOARD & AI CONFIG
                    ui.allocate_ui_with_layout(
                        Vec2::new(right_w, body_h),
                        egui::Layout::top_down(egui::Align::LEFT),
                        |ui| {
                            ui.horizontal(|ui| {
                                ui.selectable_value(&mut self.bt_editor.right_tab_blackboard, true, "Blackboard & Config");
                                ui.selectable_value(&mut self.bt_editor.right_tab_blackboard, false, "Node Details");
                            });
                            ui.separator();

                            egui::ScrollArea::vertical().show(ui, |ui| {
                                if self.bt_editor.right_tab_blackboard {
                                    // Live Blackboard Inspector
                                    ui.strong(RichText::new("Live Blackboard (Zombie_01)").color(theme::UE5_ACCENT));
                                    if let Some(z) = self.zombie_enemies.first() {
                                        let bb = &z.ai.blackboard;
                                        ui.small(format!("AIState: {:?}", bb.get_state(bb_keys::AI_STATE)));
                                        ui.small(format!("HasLineOfSight: {}", bb.get_bool(bb_keys::HAS_LINE_OF_SIGHT)));
                                        ui.small(format!("HasAttackToken: {}", bb.get_bool(bb_keys::HAS_ATTACK_TOKEN)));
                                        let threat = bb.get_float(bb_keys::THREAT_SCORE);
                                        ui.add(egui::ProgressBar::new((threat / 100.0).clamp(0.0, 1.0)).text(format!("Threat: {:.0}/100", threat)));
                                        let dist = bb.get_float(bb_keys::DISTANCE_TO_TARGET);
                                        if dist < 1e6 {
                                            ui.small(format!("DistanceToTarget: {:.2} m", dist));
                                        }
                                        if let Some(lk) = bb.get_vec3(bb_keys::LAST_KNOWN_LOCATION) {
                                            ui.small(format!("LastKnownLoc: ({:.1}, {:.1}, {:.1})", lk.x, lk.y, lk.z));
                                        }
                                        ui.small(format!("InvestigateTimer: {:.1} s", bb.get_float(bb_keys::INVESTIGATE_TIMER)));
                                        ui.small(format!("Observer Aborts Fired: {}", z.ai.behavior_tree.abort_count));
                                    } else {
                                        ui.small("Spawn a BP_ZombieEnemy to inspect live Blackboard values.");
                                    }
                                    ui.separator();
                                    ui.strong("Combat Coordinator (Tokens)");
                                    ui.horizontal(|ui| {
                                        ui.small("Max Attackers:");
                                        ui.add(egui::DragValue::new(&mut self.combat_coordinator.max_attack_tokens).range(1..=8));
                                        ui.small(format!("(Active: {})", self.combat_coordinator.active_token_count()));
                                    });
                                    ui.separator();

                                    // PDA_EnemyAIConfig Live Data Asset Editor
                                    if let Some(tree) = self.bt_editor.trees.get_mut(&self.bt_editor.active_tree) {
                                        ui.strong("PDA_EnemyAIConfig (Data Asset)");
                                        ui.add(egui::Slider::new(&mut tree.config.sight_radius, 3.0..=35.0).text("Sight Radius"));
                                        ui.add(egui::Slider::new(&mut tree.config.sight_fov_deg, 40.0..=180.0).text("Sight FOV°"));
                                        ui.add(egui::Slider::new(&mut tree.config.hearing_radius, 3.0..=40.0).text("Hearing Radius"));
                                        ui.add(egui::Slider::new(&mut tree.config.chase_speed, 0.5..=6.0).text("Chase Speed"));
                                        ui.add(egui::Slider::new(&mut tree.config.preferred_attack_range, 1.0..=16.0).text("Attack Range"));
                                        ui.add(egui::Slider::new(&mut tree.config.investigate_duration, 1.0..=15.0).text("Investigate (s)"));
                                        ui.add(egui::Slider::new(&mut tree.config.retreat_hp_ratio, 0.0..=0.6).text("Retreat HP %"));
                                    }
                                } else if let (Some(tree), Some(sel_id)) = (
                                    self.bt_editor.trees.get_mut(&self.bt_editor.active_tree),
                                    self.bt_editor.selected_node,
                                ) {
                                    let is_comp = tree.nodes.get(&sel_id).map(|n| n.kind.is_composite()).unwrap_or(false);
                                    if let Some(n) = tree.nodes.get_mut(&sel_id) {
                                        ui.strong("Selected Node");
                                        ui.text_edit_singleline(&mut n.title);
                                        ui.small(format!("Type: {}", n.kind.label()));
                                        ui.separator();
                                        ui.strong("Add Decorator");
                                        ui.text_edit_singleline(&mut self.bt_editor.new_dec_cond);
                                        ui.horizontal(|ui| {
                                            ui.small("Abort:");
                                            egui::ComboBox::from_id_salt("bt_abort_sel")
                                                .selected_text(&self.bt_editor.new_dec_abort)
                                                .show_ui(ui, |ui| {
                                                    for opt in ["None", "Self", "Lower Priority", "Both"] {
                                                        ui.selectable_value(&mut self.bt_editor.new_dec_abort, opt.into(), opt);
                                                    }
                                                });
                                            if ui.small_button("+ Add").clicked() {
                                                n.decorators.push(BtDecoratorBadge {
                                                    condition: self.bt_editor.new_dec_cond.clone(),
                                                    observer_aborts: self.bt_editor.new_dec_abort.clone(),
                                                });
                                            }
                                        });
                                    }
                                    if is_comp {
                                        ui.separator();
                                        ui.strong("Add Child Node");
                                        ui.horizontal_wrapped(|ui| {
                                            for (lbl, kind) in [
                                                ("+ Selector", BtNodeKind::Selector),
                                                ("+ Sequence", BtNodeKind::Sequence),
                                                ("+ Move To", BtNodeKind::TaskMoveTo),
                                                ("+ EQS Flank", BtNodeKind::TaskRunEqsFlank),
                                                ("+ Attack", BtNodeKind::TaskExecuteAttack),
                                                ("+ Investigate", BtNodeKind::TaskInvestigate),
                                                ("+ Retreat", BtNodeKind::TaskRetreat),
                                                ("+ Idle", BtNodeKind::TaskWaitIdle),
                                            ] {
                                                if ui.small_button(lbl).clicked() {
                                                    if let Some(cid) = tree.add_child(sel_id, kind.label(), kind) {
                                                        self.bt_editor.selected_node = Some(cid);
                                                    }
                                                }
                                            }
                                        });
                                    }
                                    if sel_id != tree.root_id {
                                        ui.add_space(8.0);
                                        if ui.add(egui::Button::new("Delete Node").fill(theme::UE5_AXIS_X)).clicked() {
                                            tree.delete_node(sel_id);
                                            self.bt_editor.selected_node = Some(tree.root_id);
                                        }
                                    }
                                } else {
                                    ui.small("Click any node in the Behavior Tree to edit it.");
                                }
                            });
                        },
                    );
                });

                if let Some(cfg) = apply_cfg_to_zombies {
                    for z in &mut self.zombie_enemies {
                        z.ai.config = cfg.clone();
                    }
                    self.show_toast(format!(
                        "Applied '{}' AI Config to {} enemies!",
                        self.bt_editor.active_tree,
                        self.zombie_enemies.len()
                    ));
                }
                if save_req {
                    if let Some(tree) = self.bt_editor.trees.get(&self.bt_editor.active_tree) {
                        let bt_dir = self.current_project.saved_dir().join("behavior_trees");
                        let _ = std::fs::create_dir_all(&bt_dir);
                        let path = bt_dir.join(format!("{}.bt.json", tree.name));
                        if let Ok(txt) = serde_json::to_string_pretty(tree) {
                            let _ = std::fs::write(&path, txt);
                            self.show_toast(format!("Saved Behavior Tree to {}", path.display()));
                        }
                    }
                }
    }
}
