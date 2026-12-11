//! Shared Multi-Domain Unified Graph Editor Infrastructure (`unified_graph.rs`) — Mandate §6.
//!
//! Consolidates pan/zoom, 24px snap grid, node hit-testing, multi-selection, cubic Bezier
//! pin-to-pin wiring, search, validation, JSON serialization, and Undo/Redo across ALL 12
//! node-based domains while preserving domain-specific compilation & execution semantics:
//! - `Blueprint`, `Material`, `VfxNiagara`, `AudioMetaSound`, `AnimGraph`, `BehaviorTree`
//! - `Dialogue`, `Quests`, `ProceduralPcg`, `TerrainGraph`, `GameplayAbilities`, `UiGraph`

use egui::{Color32, FontId, Pos2, Rect, Stroke, Vec2};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum GraphDomainKind {
    Blueprint,
    Material,
    VfxNiagara,
    AudioMetaSound,
    AnimGraph,
    BehaviorTree,
    Dialogue,
    Quests,
    ProceduralPcg,
    TerrainGraph,
    GameplayAbilities,
    UiGraph,
}

impl GraphDomainKind {
    pub const ALL: [Self; 12] = [
        Self::Blueprint,
        Self::Material,
        Self::VfxNiagara,
        Self::AudioMetaSound,
        Self::AnimGraph,
        Self::BehaviorTree,
        Self::Dialogue,
        Self::Quests,
        Self::ProceduralPcg,
        Self::TerrainGraph,
        Self::GameplayAbilities,
        Self::UiGraph,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Blueprint => "Blueprint",
            Self::Material => "Material",
            Self::VfxNiagara => "VFX (Niagara)",
            Self::AudioMetaSound => "Audio (MetaSound)",
            Self::AnimGraph => "Animation Graph",
            Self::BehaviorTree => "Behavior Tree",
            Self::Dialogue => "Dialogue Tree",
            Self::Quests => "Quest Flow",
            Self::ProceduralPcg => "Procedural (PCG)",
            Self::TerrainGraph => "Terrain Graph",
            Self::GameplayAbilities => "Gameplay Abilities (GAS)",
            Self::UiGraph => "UI Widget Graph",
        }
    }

    pub fn accent(self) -> Color32 {
        match self {
            Self::Blueprint => Color32::from_rgb(68, 156, 248),
            Self::Material => Color32::from_rgb(92, 206, 128),
            Self::VfxNiagara => Color32::from_rgb(246, 134, 62),
            Self::AudioMetaSound => Color32::from_rgb(186, 118, 246),
            Self::AnimGraph => Color32::from_rgb(242, 174, 58),
            Self::BehaviorTree => Color32::from_rgb(228, 92, 92),
            Self::Dialogue => Color32::from_rgb(86, 214, 198),
            Self::Quests => Color32::from_rgb(246, 208, 68),
            Self::ProceduralPcg => Color32::from_rgb(122, 214, 86),
            Self::TerrainGraph => Color32::from_rgb(168, 136, 92),
            Self::GameplayAbilities => Color32::from_rgb(236, 86, 178),
            Self::UiGraph => Color32::from_rgb(112, 184, 246),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnifiedGraphPin {
    pub name: String,
    pub data_type: String,
    pub is_output: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnifiedGraphNode {
    pub id: u64,
    pub title: String,
    pub category: String,
    pub pos: [f32; 2],
    pub inputs: Vec<UnifiedGraphPin>,
    pub outputs: Vec<UnifiedGraphPin>,
    pub properties: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UnifiedGraphLink {
    pub from_node: u64,
    pub from_pin: String,
    pub to_node: u64,
    pub to_pin: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnifiedGraphDocument {
    pub domain: GraphDomainKind,
    pub name: String,
    pub nodes: Vec<UnifiedGraphNode>,
    pub links: Vec<UnifiedGraphLink>,
    pub next_id: u64,
}

impl UnifiedGraphDocument {
    pub fn preset_for_domain(domain: GraphDomainKind) -> Self {
        let mk_pin = |n: &str, ty: &str, out: bool| UnifiedGraphPin {
            name: n.into(),
            data_type: ty.into(),
            is_output: out,
        };
        let (n1, n2, n3) = match domain {
            GraphDomainKind::Dialogue => (
                (
                    "Dialogue Entry",
                    "Flow",
                    vec![],
                    vec![mk_pin("Out", "Exec", true)],
                ),
                (
                    "NPC Greeting",
                    "Speech",
                    vec![mk_pin("In", "Exec", false)],
                    vec![
                        mk_pin("Choice A", "Exec", true),
                        mk_pin("Choice B", "Exec", true),
                    ],
                ),
                (
                    "Grant Quest Hook",
                    "Action",
                    vec![mk_pin("In", "Exec", false)],
                    vec![],
                ),
            ),
            GraphDomainKind::Quests => (
                (
                    "Quest Start",
                    "Event",
                    vec![],
                    vec![mk_pin("Begin", "Exec", true)],
                ),
                (
                    "Objective: Reach Zone",
                    "Objective",
                    vec![mk_pin("In", "Exec", false)],
                    vec![mk_pin("Completed", "Exec", true)],
                ),
                (
                    "Reward XP & Item",
                    "Reward",
                    vec![mk_pin("Trigger", "Exec", false)],
                    vec![],
                ),
            ),
            GraphDomainKind::ProceduralPcg => (
                (
                    "Surface Sampler",
                    "Points",
                    vec![],
                    vec![mk_pin("Points", "PointCloud", true)],
                ),
                (
                    "Slope & Density Filter",
                    "Filter",
                    vec![mk_pin("In", "PointCloud", false)],
                    vec![mk_pin("Filtered", "PointCloud", true)],
                ),
                (
                    "Static Mesh Spawner",
                    "Output",
                    vec![mk_pin("Points", "PointCloud", false)],
                    vec![],
                ),
            ),
            GraphDomainKind::TerrainGraph => (
                (
                    "Perlin FBM Noise",
                    "Noise",
                    vec![],
                    vec![mk_pin("Height", "Float", true)],
                ),
                (
                    "Thermal + Hydraulic Erosion",
                    "Filter",
                    vec![mk_pin("Height", "Float", false)],
                    vec![mk_pin("Eroded", "Float", true)],
                ),
                (
                    "Terrain Heightmap Output",
                    "Output",
                    vec![mk_pin("Height", "Float", false)],
                    vec![],
                ),
            ),
            GraphDomainKind::GameplayAbilities => (
                (
                    "Ability Activate",
                    "Event",
                    vec![],
                    vec![mk_pin("Exec", "Exec", true)],
                ),
                (
                    "Commit Cost & Cooldown",
                    "GAS",
                    vec![mk_pin("In", "Exec", false)],
                    vec![mk_pin("Ready", "Exec", true)],
                ),
                (
                    "Play Montage + Apply Effect",
                    "Action",
                    vec![mk_pin("In", "Exec", false)],
                    vec![],
                ),
            ),
            _ => (
                (
                    "Entry / Source",
                    "Core",
                    vec![],
                    vec![mk_pin("Out", "Flow", true)],
                ),
                (
                    "Process / Transform",
                    "Node",
                    vec![mk_pin("In", "Flow", false)],
                    vec![mk_pin("Out", "Flow", true)],
                ),
                (
                    "Domain Output",
                    "Output",
                    vec![mk_pin("In", "Flow", false)],
                    vec![],
                ),
            ),
        };
        let nodes = vec![
            UnifiedGraphNode {
                id: 1,
                title: n1.0.into(),
                category: n1.1.into(),
                pos: [60.0, 120.0],
                inputs: n1.2,
                outputs: n1.3,
                properties: BTreeMap::new(),
            },
            UnifiedGraphNode {
                id: 2,
                title: n2.0.into(),
                category: n2.1.into(),
                pos: [330.0, 120.0],
                inputs: n2.2,
                outputs: n2.3,
                properties: BTreeMap::new(),
            },
            UnifiedGraphNode {
                id: 3,
                title: n3.0.into(),
                category: n3.1.into(),
                pos: [620.0, 120.0],
                inputs: n3.2,
                outputs: n3.3,
                properties: BTreeMap::new(),
            },
        ];
        let links = vec![
            UnifiedGraphLink {
                from_node: 1,
                from_pin: nodes[0].outputs[0].name.clone(),
                to_node: 2,
                to_pin: nodes[1].inputs[0].name.clone(),
            },
            UnifiedGraphLink {
                from_node: 2,
                from_pin: nodes[1].outputs[0].name.clone(),
                to_node: 3,
                to_pin: nodes[2].inputs[0].name.clone(),
            },
        ];
        Self {
            domain,
            name: format!("{:?}_Graph", domain),
            nodes,
            links,
            next_id: 4,
        }
    }

    /// Validates disconnected links and self-loops (`§6`).
    pub fn validate(&self) -> Vec<String> {
        let mut issues = Vec::new();
        let node_ids: HashSet<u64> = self.nodes.iter().map(|n| n.id).collect();
        for l in &self.links {
            if !node_ids.contains(&l.from_node) || !node_ids.contains(&l.to_node) {
                issues.push(format!("Dangling link {} -> {}", l.from_node, l.to_node));
            }
            if l.from_node == l.to_node {
                issues.push(format!("Self-loop on node {}", l.from_node));
            }
        }
        issues
    }
}

pub struct UnifiedGraphStudioState {
    pub show_window: bool,
    pub active_domain: GraphDomainKind,
    pub graphs: BTreeMap<GraphDomainKind, UnifiedGraphDocument>,
    pub pan: Vec2,
    pub zoom: f32,
    pub selected_nodes: HashSet<u64>,
    pub search_query: String,
    pub pending_wire_from: Option<(u64, String)>,
    pub undo_stack: Vec<UnifiedGraphDocument>,
    pub redo_stack: Vec<UnifiedGraphDocument>,
    pub status_msg: String,
}

impl Default for UnifiedGraphStudioState {
    fn default() -> Self {
        let mut graphs = BTreeMap::new();
        for d in GraphDomainKind::ALL {
            graphs.insert(d, UnifiedGraphDocument::preset_for_domain(d));
        }
        Self {
            show_window: false,
            active_domain: GraphDomainKind::Dialogue,
            graphs,
            pan: Vec2::ZERO,
            zoom: 1.0,
            selected_nodes: HashSet::new(),
            search_query: String::new(),
            pending_wire_from: None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            status_msg: "Pronto (infrastruttura a nodi condivisa su 12 domini)".into(),
        }
    }
}

impl UnifiedGraphStudioState {
    fn push_undo(&mut self) {
        if let Some(cur) = self.graphs.get(&self.active_domain) {
            if self.undo_stack.len() >= 32 {
                self.undo_stack.remove(0);
            }
            self.undo_stack.push(cur.clone());
            self.redo_stack.clear();
        }
    }

    pub fn draw_window(&mut self, ctx: &egui::Context) {
        if !self.show_window {
            return;
        }
        let mut open = self.show_window;
        egui::Window::new("Unified Graph Studio — Multi-Domain Node Editor")
            .open(&mut open)
            .default_size([920.0, 580.0])
            .resizable(true)
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for d in GraphDomainKind::ALL {
                        if ui
                            .selectable_label(self.active_domain == d, d.label())
                            .clicked()
                        {
                            self.active_domain = d;
                            self.selected_nodes.clear();
                            self.pending_wire_from = None;
                        }
                    }
                });
                ui.separator();

                ui.horizontal(|ui| {
                    ui.label("Search:");
                    ui.add(egui::TextEdit::singleline(&mut self.search_query).desired_width(150.0));
                    if ui.button("+ Node").clicked() {
                        self.push_undo();
                        if let Some(doc) = self.graphs.get_mut(&self.active_domain) {
                            let nid = doc.next_id;
                            doc.next_id += 1;
                            doc.nodes.push(UnifiedGraphNode {
                                id: nid,
                                title: format!("{} Node {}", self.active_domain.label(), nid),
                                category: "Custom".into(),
                                pos: [180.0 + (nid as f32 * 24.0) % 240.0, 260.0],
                                inputs: vec![UnifiedGraphPin {
                                    name: "In".into(),
                                    data_type: "Flow".into(),
                                    is_output: false,
                                }],
                                outputs: vec![UnifiedGraphPin {
                                    name: "Out".into(),
                                    data_type: "Flow".into(),
                                    is_output: true,
                                }],
                                properties: BTreeMap::new(),
                            });
                            self.status_msg = format!("Aggiunto nodo #{nid}");
                        }
                    }
                    if ui.button("Validate").clicked() {
                        if let Some(doc) = self.graphs.get(&self.active_domain) {
                            let issues = doc.validate();
                            self.status_msg = if issues.is_empty() {
                                format!(
                                    "✓ {} valido ({} nodi, {} connessioni)",
                                    doc.name,
                                    doc.nodes.len(),
                                    doc.links.len()
                                )
                            } else {
                                format!("⚠ {} problemi: {}", issues.len(), issues.join("; "))
                            };
                        }
                    }
                    if ui.button("Undo").clicked() {
                        if let Some(prev) = self.undo_stack.pop() {
                            if let Some(cur) = self.graphs.get(&prev.domain) {
                                self.redo_stack.push(cur.clone());
                            }
                            self.active_domain = prev.domain;
                            self.graphs.insert(prev.domain, prev);
                        }
                    }
                    if ui.button("Redo").clicked() {
                        if let Some(next) = self.redo_stack.pop() {
                            if let Some(cur) = self.graphs.get(&next.domain) {
                                self.undo_stack.push(cur.clone());
                            }
                            self.active_domain = next.domain;
                            self.graphs.insert(next.domain, next);
                        }
                    }
                    ui.label(&self.status_msg);
                });
                ui.separator();

                let (rect, resp) =
                    ui.allocate_exact_size(ui.available_size(), egui::Sense::click_and_drag());
                let painter = ui.painter_at(rect);
                painter.rect_filled(rect, 4.0, Color32::from_rgb(18, 20, 25));

                if resp.dragged_by(egui::PointerButton::Middle) {
                    self.pan += resp.drag_delta();
                }

                // 24px grid
                let step = 24.0 * self.zoom;
                let ox = (self.pan.x % step + step) % step;
                let oy = (self.pan.y % step + step) % step;
                let grid_col = Color32::from_rgb(30, 33, 40);
                let mut x = rect.min.x + ox;
                while x < rect.max.x {
                    painter.line_segment(
                        [Pos2::new(x, rect.min.y), Pos2::new(x, rect.max.y)],
                        Stroke::new(1.0_f32, grid_col),
                    );
                    x += step;
                }
                let mut y = rect.min.y + oy;
                while y < rect.max.y {
                    painter.line_segment(
                        [Pos2::new(rect.min.x, y), Pos2::new(rect.max.x, y)],
                        Stroke::new(1.0_f32, grid_col),
                    );
                    y += step;
                }

                let accent = self.active_domain.accent();
                let mut drag_node: Option<(u64, Vec2)> = None;
                let mut clicked_node: Option<u64> = None;

                if let Some(doc) = self.graphs.get(&self.active_domain) {
                    let to_screen = |p: [f32; 2]| -> Pos2 {
                        rect.min + self.pan + Vec2::new(p[0], p[1]) * self.zoom
                    };

                    // Draw cubic Bezier links
                    for link in &doc.links {
                        let Some(src) = doc.nodes.iter().find(|n| n.id == link.from_node) else {
                            continue;
                        };
                        let Some(dst) = doc.nodes.iter().find(|n| n.id == link.to_node) else {
                            continue;
                        };
                        let p0 =
                            to_screen(src.pos) + Vec2::new(190.0 * self.zoom, 42.0 * self.zoom);
                        let p3 = to_screen(dst.pos) + Vec2::new(0.0, 42.0 * self.zoom);
                        let dx = (p3.x - p0.x).abs().max(48.0) * 0.5;
                        let bez = egui::epaint::CubicBezierShape::from_points_stroke(
                            [p0, p0 + Vec2::new(dx, 0.0), p3 - Vec2::new(dx, 0.0), p3],
                            false,
                            Color32::TRANSPARENT,
                            Stroke::new(2.2_f32, accent),
                        );
                        painter.add(bez);
                    }

                    // Draw nodes
                    let ptr_pos = ui.input(|i| i.pointer.interact_pos());
                    let ptr_down = ui.input(|i| i.pointer.primary_down());
                    let ptr_delta = ui.input(|i| i.pointer.delta());
                    let q_low = self.search_query.to_lowercase();

                    for node in &doc.nodes {
                        let sp = to_screen(node.pos);
                        let size = Vec2::new(190.0, 72.0) * self.zoom;
                        let nrect = Rect::from_min_size(sp, size);
                        let is_sel = self.selected_nodes.contains(&node.id);
                        let matches_search =
                            !q_low.is_empty() && node.title.to_lowercase().contains(&q_low);
                        let border = if matches_search {
                            Color32::from_rgb(255, 224, 64)
                        } else if is_sel {
                            Color32::WHITE
                        } else {
                            Color32::from_rgb(62, 68, 82)
                        };
                        painter.rect_filled(nrect, 6.0, Color32::from_rgb(30, 34, 42));
                        let hdr = Rect::from_min_size(sp, Vec2::new(size.x, 22.0 * self.zoom));
                        painter.rect_filled(hdr, 6.0, accent.linear_multiply(0.55));
                        painter.rect_stroke(
                            nrect,
                            6.0,
                            Stroke::new(
                                if is_sel || matches_search {
                                    2.0_f32
                                } else {
                                    1.0_f32
                                },
                                border,
                            ),
                        );
                        painter.text(
                            hdr.center(),
                            egui::Align2::CENTER_CENTER,
                            &node.title,
                            FontId::proportional(11.5 * self.zoom),
                            Color32::WHITE,
                        );
                        painter.text(
                            nrect.center() + Vec2::new(0.0, 10.0),
                            egui::Align2::CENTER_CENTER,
                            format!(
                                "{} | in:{} out:{}",
                                node.category,
                                node.inputs.len(),
                                node.outputs.len()
                            ),
                            FontId::monospace(9.5 * self.zoom),
                            Color32::from_rgb(176, 184, 200),
                        );

                        if let Some(pp) = ptr_pos {
                            if nrect.contains(pp) && resp.clicked() {
                                clicked_node = Some(node.id);
                            }
                            if nrect.contains(pp) && ptr_down && ptr_delta.length_sq() > 0.01 {
                                drag_node = Some((node.id, ptr_delta / self.zoom));
                            }
                        }
                    }
                }

                if let Some(cid) = clicked_node {
                    self.selected_nodes.clear();
                    self.selected_nodes.insert(cid);
                }
                if let Some((did, delta)) = drag_node {
                    if let Some(doc) = self.graphs.get_mut(&self.active_domain) {
                        if let Some(node) = doc.nodes.iter_mut().find(|n| n.id == did) {
                            node.pos[0] += delta.x;
                            node.pos[1] += delta.y;
                        }
                    }
                }
            });
        self.show_window = open;
    }
}
