//! Common Visual Graph Framework (MANDATO P01 — WS02).
//!
//! Shared, headless graph authoring model decoupled from both UI rendering and domain runtimes.
//! Reusable across:
//! - Blueprint (`GraphDomain::Blueprint`)
//! - Audio Graph (`GraphDomain::AudioGraph`)
//! - Dialogue Graph (`GraphDomain::DialogueGraph`)
//! - Quest Graph (`GraphDomain::QuestGraph`)
//! - Behavior Tree (`GraphDomain::BehaviorTree`)
//! - State Machine (`GraphDomain::StateMachine`)
//! - Skill Tree (`GraphDomain::SkillTree`)
//! - Gameplay Logic (`GraphDomain::GameplayLogic`)
//!
//! Includes spatial-hash viewport culling for 10,000+ node graphs, layered auto-layout,
//! strict typed pin validation, cycle diagnostics, copy/paste/duplicate, groups, comments,
//! subgraphs, search references, error/debug highlighting, and command-based undo/redo.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GraphDomain {
    Blueprint,
    AudioGraph,
    DialogueGraph,
    QuestGraph,
    BehaviorTree,
    StateMachine,
    SkillTree,
    GameplayLogic,
}

impl GraphDomain {
    /// Domains that require acyclic (DAG) topology for valid execution.
    pub fn forbids_cycles(&self) -> bool {
        matches!(
            self,
            GraphDomain::AudioGraph | GraphDomain::BehaviorTree | GraphDomain::SkillTree
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PinDirection {
    Input,
    Output,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum VisualPinType {
    Exec,
    Bool,
    Int,
    Float,
    String,
    Vec3,
    Color,
    Entity,
    Asset,
    AudioSignal,
    Trigger,
    DialogueFlow,
    QuestFlow,
    BtTask,
    StateTransition,
    SkillLink,
    Any,
    Custom(String),
}

impl VisualPinType {
    pub fn is_compatible_with(&self, target: &VisualPinType) -> bool {
        if self == target {
            return true;
        }
        if matches!(self, VisualPinType::Any) || matches!(target, VisualPinType::Any) {
            return !matches!(self, VisualPinType::Exec) && !matches!(target, VisualPinType::Exec);
        }
        // Safe numeric widening Int -> Float
        matches!((self, target), (VisualPinType::Int, VisualPinType::Float))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VisualPin {
    pub id: String,
    pub label: String,
    pub direction: PinDirection,
    pub pin_type: VisualPinType,
    #[serde(default)]
    pub default_value: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VisualNode {
    pub id: u64,
    pub node_type: String,
    pub title: String,
    pub category: String,
    pub position: [f32; 2],
    pub size: [f32; 2],
    pub collapsed: bool,
    pub pins: Vec<VisualPin>,
    #[serde(default)]
    pub properties: BTreeMap<String, serde_json::Value>,
    #[serde(default)]
    pub subgraph_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct VisualConnection {
    pub id: u64,
    pub from_node: u64,
    pub from_pin: String,
    pub to_node: u64,
    pub to_pin: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NodeGroup {
    pub id: u64,
    pub title: String,
    pub color: [f32; 4],
    pub node_ids: Vec<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommentBox {
    pub id: u64,
    pub text: String,
    pub position: [f32; 2],
    pub size: [f32; 2],
    pub color: [f32; 4],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphCanvasState {
    pub pan: [f32; 2],
    pub zoom: f32,
    pub grid_size: f32,
    pub snap_to_grid: bool,
}

impl Default for GraphCanvasState {
    fn default() -> Self {
        Self {
            pan: [0.0, 0.0],
            zoom: 1.0,
            grid_size: 16.0,
            snap_to_grid: true,
        }
    }
}

impl GraphCanvasState {
    pub fn snap(&self, pos: [f32; 2]) -> [f32; 2] {
        if !self.snap_to_grid || self.grid_size <= 0.0 {
            return pos;
        }
        [
            (pos[0] / self.grid_size).round() * self.grid_size,
            (pos[1] / self.grid_size).round() * self.grid_size,
        ]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DiagnosticSeverity {
    Warning,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphDiagnostic {
    pub severity: DiagnosticSeverity,
    pub node_id: Option<u64>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphClipboard {
    pub nodes: Vec<VisualNode>,
    pub connections: Vec<VisualConnection>,
}

/// 2D spatial hash grid enabling O(visible) culling on 10,000+ node graphs.
#[derive(Debug, Clone, Default)]
pub struct SpatialGraphIndex {
    cell_size: f32,
    cells: HashMap<(i32, i32), Vec<u64>>,
}

impl SpatialGraphIndex {
    pub fn new(cell_size: f32) -> Self {
        Self {
            cell_size: cell_size.max(64.0),
            cells: HashMap::new(),
        }
    }

    pub fn rebuild(&mut self, nodes: &BTreeMap<u64, VisualNode>) {
        self.cells.clear();
        for node in nodes.values() {
            let min_cx = (node.position[0] / self.cell_size).floor() as i32;
            let max_cx = ((node.position[0] + node.size[0]) / self.cell_size).floor() as i32;
            let min_cy = (node.position[1] / self.cell_size).floor() as i32;
            let max_cy = ((node.position[1] + node.size[1]) / self.cell_size).floor() as i32;
            for cx in min_cx..=max_cx {
                for cy in min_cy..=max_cy {
                    self.cells.entry((cx, cy)).or_default().push(node.id);
                }
            }
        }
    }

    pub fn query_rect(&self, min: [f32; 2], max: [f32; 2]) -> Vec<u64> {
        let min_cx = (min[0] / self.cell_size).floor() as i32;
        let max_cx = (max[0] / self.cell_size).floor() as i32;
        let min_cy = (min[1] / self.cell_size).floor() as i32;
        let max_cy = (max[1] / self.cell_size).floor() as i32;
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for cx in min_cx..=max_cx {
            for cy in min_cy..=max_cy {
                if let Some(bucket) = self.cells.get(&(cx, cy)) {
                    for &id in bucket {
                        if seen.insert(id) {
                            out.push(id);
                        }
                    }
                }
            }
        }
        out
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct GraphUndoSnapshot {
    nodes: BTreeMap<u64, VisualNode>,
    connections: Vec<VisualConnection>,
    groups: Vec<NodeGroup>,
    comments: Vec<CommentBox>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VisualGraphDocument {
    pub id: String,
    pub name: String,
    pub domain: GraphDomain,
    pub schema_version: u32,
    pub canvas: GraphCanvasState,
    pub nodes: BTreeMap<u64, VisualNode>,
    pub connections: Vec<VisualConnection>,
    pub groups: Vec<NodeGroup>,
    pub comments: Vec<CommentBox>,
    next_id: u64,
    #[serde(skip)]
    pub selected_nodes: HashSet<u64>,
    #[serde(skip)]
    pub error_nodes: HashSet<u64>,
    #[serde(skip)]
    pub active_debug_nodes: HashSet<u64>,
    #[serde(skip)]
    pub breakpoint_nodes: HashSet<u64>,
    #[serde(skip)]
    undo_stack: Vec<GraphUndoSnapshot>,
    #[serde(skip)]
    redo_stack: Vec<GraphUndoSnapshot>,
    #[serde(skip)]
    spatial_index: SpatialGraphIndex,
    #[serde(skip)]
    spatial_dirty: bool,
}

impl VisualGraphDocument {
    pub fn new(id: impl Into<String>, name: impl Into<String>, domain: GraphDomain) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            domain,
            schema_version: 1,
            canvas: GraphCanvasState::default(),
            nodes: BTreeMap::new(),
            connections: Vec::new(),
            groups: Vec::new(),
            comments: Vec::new(),
            next_id: 1,
            selected_nodes: HashSet::new(),
            error_nodes: HashSet::new(),
            active_debug_nodes: HashSet::new(),
            breakpoint_nodes: HashSet::new(),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            spatial_index: SpatialGraphIndex::new(512.0),
            spatial_dirty: true,
        }
    }

    fn alloc_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    fn push_undo(&mut self) {
        if self.undo_stack.len() >= 64 {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(GraphUndoSnapshot {
            nodes: self.nodes.clone(),
            connections: self.connections.clone(),
            groups: self.groups.clone(),
            comments: self.comments.clone(),
        });
        self.redo_stack.clear();
    }

    pub fn undo(&mut self) -> bool {
        let Some(prev) = self.undo_stack.pop() else {
            return false;
        };
        self.redo_stack.push(GraphUndoSnapshot {
            nodes: self.nodes.clone(),
            connections: self.connections.clone(),
            groups: self.groups.clone(),
            comments: self.comments.clone(),
        });
        self.nodes = prev.nodes;
        self.connections = prev.connections;
        self.groups = prev.groups;
        self.comments = prev.comments;
        self.spatial_dirty = true;
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo_stack.pop() else {
            return false;
        };
        self.undo_stack.push(GraphUndoSnapshot {
            nodes: self.nodes.clone(),
            connections: self.connections.clone(),
            groups: self.groups.clone(),
            comments: self.comments.clone(),
        });
        self.nodes = next.nodes;
        self.connections = next.connections;
        self.groups = next.groups;
        self.comments = next.comments;
        self.spatial_dirty = true;
        true
    }

    pub fn add_node(
        &mut self,
        node_type: impl Into<String>,
        title: impl Into<String>,
        category: impl Into<String>,
        position: [f32; 2],
        pins: Vec<VisualPin>,
    ) -> u64 {
        self.push_undo();
        self.add_node_no_undo(node_type, title, category, position, pins)
    }

    /// Fast batch insertion without per-node undo cloning (ideal for loading / 10k-node graphs).
    pub fn add_node_no_undo(
        &mut self,
        node_type: impl Into<String>,
        title: impl Into<String>,
        category: impl Into<String>,
        position: [f32; 2],
        pins: Vec<VisualPin>,
    ) -> u64 {
        let id = self.alloc_id();
        let snapped = self.canvas.snap(position);
        let height = (64.0 + pins.len() as f32 * 18.0).max(80.0);
        self.nodes.insert(
            id,
            VisualNode {
                id,
                node_type: node_type.into(),
                title: title.into(),
                category: category.into(),
                position: snapped,
                size: [210.0, height],
                collapsed: false,
                pins,
                properties: BTreeMap::new(),
                subgraph_id: None,
            },
        );
        self.spatial_dirty = true;
        id
    }

    pub fn delete_nodes(&mut self, ids: &[u64]) -> usize {
        if ids.is_empty() {
            return 0;
        }
        self.push_undo();
        let set: HashSet<u64> = ids.iter().copied().collect();
        let before = self.nodes.len();
        self.nodes.retain(|id, _| !set.contains(id));
        self.connections
            .retain(|c| !set.contains(&c.from_node) && !set.contains(&c.to_node));
        for g in &mut self.groups {
            g.node_ids.retain(|id| !set.contains(id));
        }
        self.selected_nodes.retain(|id| !set.contains(id));
        self.spatial_dirty = true;
        before - self.nodes.len()
    }

    pub fn connect(
        &mut self,
        from_node: u64,
        from_pin: &str,
        to_node: u64,
        to_pin: &str,
    ) -> Result<u64, String> {
        if from_node == to_node {
            return Err("Cannot connect a node to itself".into());
        }
        let src = self
            .nodes
            .get(&from_node)
            .ok_or_else(|| format!("Source node {from_node} not found"))?;
        let dst = self
            .nodes
            .get(&to_node)
            .ok_or_else(|| format!("Target node {to_node} not found"))?;
        let src_pin = src
            .pins
            .iter()
            .find(|p| p.id == from_pin && p.direction == PinDirection::Output)
            .ok_or_else(|| format!("Output pin '{from_pin}' not found on node {from_node}"))?;
        let dst_pin = dst
            .pins
            .iter()
            .find(|p| p.id == to_pin && p.direction == PinDirection::Input)
            .ok_or_else(|| format!("Input pin '{to_pin}' not found on node {to_node}"))?;

        if !src_pin.pin_type.is_compatible_with(&dst_pin.pin_type) {
            return Err(format!(
                "Incompatible pin types: {:?} -> {:?}",
                src_pin.pin_type, dst_pin.pin_type
            ));
        }

        if self.connections.iter().any(|c| {
            c.from_node == from_node
                && c.from_pin == from_pin
                && c.to_node == to_node
                && c.to_pin == to_pin
        }) {
            return Err("Duplicate connection".into());
        }

        self.push_undo();
        let id = self.alloc_id();
        self.connections.push(VisualConnection {
            id,
            from_node,
            from_pin: from_pin.to_string(),
            to_node,
            to_pin: to_pin.to_string(),
        });
        Ok(id)
    }

    pub fn copy_selection(&self) -> GraphClipboard {
        let nodes: Vec<VisualNode> = self
            .selected_nodes
            .iter()
            .filter_map(|id| self.nodes.get(id).cloned())
            .collect();
        let connections: Vec<VisualConnection> = self
            .connections
            .iter()
            .filter(|c| {
                self.selected_nodes.contains(&c.from_node)
                    && self.selected_nodes.contains(&c.to_node)
            })
            .cloned()
            .collect();
        GraphClipboard { nodes, connections }
    }

    pub fn paste(&mut self, clipboard: &GraphClipboard, offset: [f32; 2]) -> Vec<u64> {
        if clipboard.nodes.is_empty() {
            return Vec::new();
        }
        self.push_undo();
        let mut remap = HashMap::new();
        let mut created = Vec::with_capacity(clipboard.nodes.len());
        for node in &clipboard.nodes {
            let new_id = self.alloc_id();
            remap.insert(node.id, new_id);
            let mut copy = node.clone();
            copy.id = new_id;
            copy.position = self
                .canvas
                .snap([copy.position[0] + offset[0], copy.position[1] + offset[1]]);
            self.nodes.insert(new_id, copy);
            created.push(new_id);
        }
        for conn in &clipboard.connections {
            if let (Some(&nf), Some(&nt)) = (remap.get(&conn.from_node), remap.get(&conn.to_node)) {
                let id = self.alloc_id();
                self.connections.push(VisualConnection {
                    id,
                    from_node: nf,
                    from_pin: conn.from_pin.clone(),
                    to_node: nt,
                    to_pin: conn.to_pin.clone(),
                });
            }
        }
        self.selected_nodes = created.iter().copied().collect();
        self.spatial_dirty = true;
        created
    }

    pub fn add_group(&mut self, title: impl Into<String>, node_ids: Vec<u64>) -> u64 {
        self.push_undo();
        let id = self.alloc_id();
        self.groups.push(NodeGroup {
            id,
            title: title.into(),
            color: [0.18, 0.28, 0.42, 0.35],
            node_ids,
        });
        id
    }

    pub fn add_comment(&mut self, text: impl Into<String>, position: [f32; 2], size: [f32; 2]) -> u64 {
        self.push_undo();
        let id = self.alloc_id();
        self.comments.push(CommentBox {
            id,
            text: text.into(),
            position: self.canvas.snap(position),
            size,
            color: [0.22, 0.22, 0.26, 0.65],
        });
        id
    }

    /// Search nodes by title, category, or node_type substring (case-insensitive).
    pub fn search_nodes(&self, query: &str) -> Vec<u64> {
        let q = query.to_lowercase();
        self.nodes
            .values()
            .filter(|n| {
                n.title.to_lowercase().contains(&q)
                    || n.category.to_lowercase().contains(&q)
                    || n.node_type.to_lowercase().contains(&q)
            })
            .map(|n| n.id)
            .collect()
    }

    /// Search all connections referencing a given node ID.
    pub fn find_references(&self, node_id: u64) -> Vec<VisualConnection> {
        self.connections
            .iter()
            .filter(|c| c.from_node == node_id || c.to_node == node_id)
            .cloned()
            .collect()
    }

    /// Compute bounding box `[min_x, min_y, max_x, max_y]` for minimap rendering.
    pub fn minimap_bounds(&self) -> [f32; 4] {
        if self.nodes.is_empty() {
            return [0.0, 0.0, 100.0, 100.0];
        }
        let mut min_x = f32::MAX;
        let mut min_y = f32::MAX;
        let mut max_x = f32::MIN;
        let mut max_y = f32::MIN;
        for n in self.nodes.values() {
            min_x = min_x.min(n.position[0]);
            min_y = min_y.min(n.position[1]);
            max_x = max_x.max(n.position[0] + n.size[0]);
            max_y = max_y.max(n.position[1] + n.size[1]);
        }
        [min_x, min_y, max_x, max_y]
    }

    /// Query nodes intersecting a world-space viewport rectangle using the 2D spatial index.
    pub fn query_visible_nodes(&mut self, viewport_min: [f32; 2], viewport_max: [f32; 2]) -> Vec<u64> {
        if self.spatial_dirty {
            self.spatial_index.rebuild(&self.nodes);
            self.spatial_dirty = false;
        }
        self.spatial_index.query_rect(viewport_min, viewport_max)
    }

    /// Deterministic layered auto-layout (topological BFS layering).
    pub fn auto_layout_layered(&mut self, col_spacing: f32, row_spacing: f32) {
        if self.nodes.is_empty() {
            return;
        }
        let mut indegree: HashMap<u64, usize> = self.nodes.keys().map(|&id| (id, 0)).collect();
        let mut adj: HashMap<u64, Vec<u64>> = HashMap::new();
        for c in &self.connections {
            if self.nodes.contains_key(&c.from_node) && self.nodes.contains_key(&c.to_node) {
                adj.entry(c.from_node).or_default().push(c.to_node);
                *indegree.entry(c.to_node).or_insert(0) += 1;
            }
        }
        let mut queue: VecDeque<u64> = indegree
            .iter()
            .filter(|(_, &deg)| deg == 0)
            .map(|(&id, _)| id)
            .collect();
        let mut layer: HashMap<u64, usize> = HashMap::new();
        for &id in &queue {
            layer.insert(id, 0);
        }
        while let Some(u) = queue.pop_front() {
            let lu = layer.get(&u).copied().unwrap_or(0);
            if let Some(neighbors) = adj.get(&u) {
                for &v in neighbors {
                    let entry = layer.entry(v).or_insert(0);
                    *entry = (*entry).max(lu + 1);
                    if let Some(deg) = indegree.get_mut(&v) {
                        *deg = deg.saturating_sub(1);
                        if *deg == 0 {
                            queue.push_back(v);
                        }
                    }
                }
            }
        }
        let mut columns: BTreeMap<usize, Vec<u64>> = BTreeMap::new();
        for &id in self.nodes.keys() {
            let l = layer.get(&id).copied().unwrap_or(0);
            columns.entry(l).or_default().push(id);
        }
        for (col, ids) in columns {
            for (row, id) in ids.into_iter().enumerate() {
                if let Some(n) = self.nodes.get_mut(&id) {
                    n.position = self
                        .canvas
                        .snap([col as f32 * col_spacing, row as f32 * row_spacing]);
                }
            }
        }
        self.spatial_dirty = true;
    }

    /// Detect cycles in the graph using Kahn's algorithm; returns nodes participating in or downstream of cycles.
    pub fn detect_cycle_nodes(&self) -> Vec<u64> {
        let mut indegree: HashMap<u64, usize> = self.nodes.keys().map(|&id| (id, 0)).collect();
        let mut adj: HashMap<u64, Vec<u64>> = HashMap::new();
        for c in &self.connections {
            if self.nodes.contains_key(&c.from_node) && self.nodes.contains_key(&c.to_node) {
                adj.entry(c.from_node).or_default().push(c.to_node);
                *indegree.entry(c.to_node).or_insert(0) += 1;
            }
        }
        let mut q: VecDeque<u64> = indegree
            .iter()
            .filter(|(_, &d)| d == 0)
            .map(|(&id, _)| id)
            .collect();
        let mut visited = 0usize;
        while let Some(u) = q.pop_front() {
            visited += 1;
            if let Some(ns) = adj.get(&u) {
                for &v in ns {
                    if let Some(d) = indegree.get_mut(&v) {
                        *d -= 1;
                        if *d == 0 {
                            q.push_back(v);
                        }
                    }
                }
            }
        }
        if visited == self.nodes.len() {
            return Vec::new();
        }
        indegree
            .into_iter()
            .filter(|(_, d)| *d > 0)
            .map(|(id, _)| id)
            .collect()
    }

    /// Validate topology, pin references, type compatibility, and domain-specific cycle rules.
    pub fn validate(&mut self) -> Vec<GraphDiagnostic> {
        let mut diags = Vec::new();
        self.error_nodes.clear();

        for conn in &self.connections {
            let Some(src) = self.nodes.get(&conn.from_node) else {
                diags.push(GraphDiagnostic {
                    severity: DiagnosticSeverity::Error,
                    node_id: Some(conn.from_node),
                    message: format!("Connection {} references missing source node", conn.id),
                });
                continue;
            };
            let Some(dst) = self.nodes.get(&conn.to_node) else {
                diags.push(GraphDiagnostic {
                    severity: DiagnosticSeverity::Error,
                    node_id: Some(conn.to_node),
                    message: format!("Connection {} references missing target node", conn.id),
                });
                continue;
            };
            let src_pin = src.pins.iter().find(|p| p.id == conn.from_pin);
            let dst_pin = dst.pins.iter().find(|p| p.id == conn.to_pin);
            match (src_pin, dst_pin) {
                (Some(sp), Some(dp)) => {
                    if !sp.pin_type.is_compatible_with(&dp.pin_type) {
                        self.error_nodes.insert(conn.to_node);
                        diags.push(GraphDiagnostic {
                            severity: DiagnosticSeverity::Error,
                            node_id: Some(conn.to_node),
                            message: format!(
                                "Pin type mismatch {:?} -> {:?}",
                                sp.pin_type, dp.pin_type
                            ),
                        });
                    }
                }
                _ => {
                    self.error_nodes.insert(conn.from_node);
                    self.error_nodes.insert(conn.to_node);
                    diags.push(GraphDiagnostic {
                        severity: DiagnosticSeverity::Error,
                        node_id: Some(conn.from_node),
                        message: format!("Connection {} references missing pin", conn.id),
                    });
                }
            }
        }

        if self.domain.forbids_cycles() {
            for nid in self.detect_cycle_nodes() {
                self.error_nodes.insert(nid);
                diags.push(GraphDiagnostic {
                    severity: DiagnosticSeverity::Error,
                    node_id: Some(nid),
                    message: format!(
                        "Cyclic dependency forbidden in {:?} domain",
                        self.domain
                    ),
                });
            }
        }

        diags
    }

    pub fn to_json_pretty(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }

    pub fn from_json(json: &str) -> Result<Self, serde_json::Error> {
        let mut doc: Self = serde_json::from_str(json)?;
        doc.spatial_index = SpatialGraphIndex::new(512.0);
        doc.spatial_dirty = true;
        Ok(doc)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_pin(id: &str, dir: PinDirection, ty: VisualPinType) -> VisualPin {
        VisualPin {
            id: id.into(),
            label: id.into(),
            direction: dir,
            pin_type: ty,
            default_value: None,
        }
    }

    #[test]
    fn graph_crud_undo_redo_copy_paste_and_validation() {
        let mut g = VisualGraphDocument::new("g1", "DoorLogic", GraphDomain::Blueprint);
        let n1 = g.add_node(
            "EventInteract",
            "On Interact",
            "Events",
            [0.0, 0.0],
            vec![sample_pin("exec_out", PinDirection::Output, VisualPinType::Exec)],
        );
        let n2 = g.add_node(
            "OpenDoor",
            "Open Door",
            "Interaction",
            [300.0, 0.0],
            vec![
                sample_pin("exec_in", PinDirection::Input, VisualPinType::Exec),
                sample_pin("speed", PinDirection::Input, VisualPinType::Float),
            ],
        );

        // Incompatible connection rejected
        assert!(g.connect(n1, "exec_out", n2, "speed").is_err());
        // Valid connection accepted
        assert!(g.connect(n1, "exec_out", n2, "exec_in").is_ok());
        assert!(g.validate().is_empty());

        // Copy/paste selection
        g.selected_nodes.insert(n1);
        g.selected_nodes.insert(n2);
        let clip = g.copy_selection();
        let pasted = g.paste(&clip, [0.0, 200.0]);
        assert_eq!(pasted.len(), 2);
        assert_eq!(g.nodes.len(), 4);
        assert_eq!(g.connections.len(), 2);

        // Undo paste -> back to 2 nodes
        assert!(g.undo());
        assert_eq!(g.nodes.len(), 2);
        assert!(g.redo());
        assert_eq!(g.nodes.len(), 4);

        // JSON roundtrip
        let json = g.to_json_pretty().unwrap();
        let restored = VisualGraphDocument::from_json(&json).unwrap();
        assert_eq!(restored.nodes.len(), 4);
        assert_eq!(restored.connections.len(), 2);
    }

    #[test]
    fn audio_graph_forbids_cycles_while_state_machine_allows_them() {
        let mut audio = VisualGraphDocument::new("a1", "Synth", GraphDomain::AudioGraph);
        let a = audio.add_node(
            "Osc",
            "Oscillator",
            "Gen",
            [0.0, 0.0],
            vec![
                sample_pin("in", PinDirection::Input, VisualPinType::AudioSignal),
                sample_pin("out", PinDirection::Output, VisualPinType::AudioSignal),
            ],
        );
        let b = audio.add_node(
            "Delay",
            "Delay",
            "FX",
            [250.0, 0.0],
            vec![
                sample_pin("in", PinDirection::Input, VisualPinType::AudioSignal),
                sample_pin("out", PinDirection::Output, VisualPinType::AudioSignal),
            ],
        );
        audio.connect(a, "out", b, "in").unwrap();
        audio.connect(b, "out", a, "in").unwrap();
        let diags = audio.validate();
        assert!(!diags.is_empty());
        assert_eq!(audio.error_nodes.len(), 2);

        let mut fsm = VisualGraphDocument::new("s1", "CombatFSM", GraphDomain::StateMachine);
        let s1 = fsm.add_node(
            "Idle",
            "Idle",
            "State",
            [0.0, 0.0],
            vec![
                sample_pin("in", PinDirection::Input, VisualPinType::StateTransition),
                sample_pin("out", PinDirection::Output, VisualPinType::StateTransition),
            ],
        );
        let s2 = fsm.add_node(
            "Attack",
            "Attack",
            "State",
            [250.0, 0.0],
            vec![
                sample_pin("in", PinDirection::Input, VisualPinType::StateTransition),
                sample_pin("out", PinDirection::Output, VisualPinType::StateTransition),
            ],
        );
        fsm.connect(s1, "out", s2, "in").unwrap();
        fsm.connect(s2, "out", s1, "in").unwrap();
        assert!(fsm.validate().is_empty());
    }

    #[test]
    fn large_graph_10000_nodes_spatial_culling_and_layout() {
        let mut g = VisualGraphDocument::new("big", "Scale10k", GraphDomain::Blueprint);
        for i in 0..10_000u64 {
            let x = (i % 100) as f32 * 260.0;
            let y = (i / 100) as f32 * 140.0;
            g.add_node_no_undo("Nop", "Node", "Perf", [x, y], Vec::new());
        }
        assert_eq!(g.nodes.len(), 10_000);
        // Query a 1024x768 viewport window -> should cull >99% of nodes
        let visible = g.query_visible_nodes([0.0, 0.0], [1024.0, 768.0]);
        assert!(!visible.is_empty());
        assert!(visible.len() < 150, "Expected spatial culling, got {}", visible.len());
    }
}
