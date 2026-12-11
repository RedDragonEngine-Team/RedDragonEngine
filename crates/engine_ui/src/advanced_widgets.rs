//! Reusable Node Graph Editor Model & Keyframe Timeline Model (`engine_ui::advanced_widgets`).
//!
//! Shared across Blueprint, Material, Dialogue, Quest, VFX, Audio, and Animation editors.

use crate::UiRect;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

// ============================================================================
// 1. REUSABLE NODE GRAPH MODEL (WITH CYCLE DETECTION, MINIMAP & UNDO/REDO)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphPin {
    pub id: u64,
    pub name: String,
    pub data_type: String,
    pub is_output: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphNode {
    pub id: u64,
    pub title: String,
    pub category: String,
    pub position: [f32; 2],
    pub size: [f32; 2],
    pub pins: Vec<GraphPin>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct GraphConnection {
    pub from_node: u64,
    pub from_pin: u64,
    pub to_node: u64,
    pub to_pin: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NodeGraphModel {
    pub nodes: Vec<GraphNode>,
    pub connections: Vec<GraphConnection>,
    pub selected_nodes: HashSet<u64>,
    pub pan: [f32; 2],
    pub zoom: f32,
    #[serde(skip)]
    undo_stack: Vec<(Vec<GraphNode>, Vec<GraphConnection>)>,
    #[serde(skip)]
    redo_stack: Vec<(Vec<GraphNode>, Vec<GraphConnection>)>,
}

impl NodeGraphModel {
    pub fn new() -> Self {
        Self {
            zoom: 1.0,
            ..Default::default()
        }
    }

    fn push_undo(&mut self) {
        self.undo_stack
            .push((self.nodes.clone(), self.connections.clone()));
        if self.undo_stack.len() > 64 {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

    pub fn add_node(&mut self, node: GraphNode) {
        self.push_undo();
        self.nodes.push(node);
    }

    pub fn move_node(&mut self, node_id: u64, new_pos: [f32; 2]) {
        if self.nodes.iter().any(|n| n.id == node_id) {
            self.push_undo();
            if let Some(n) = self.nodes.iter_mut().find(|n| n.id == node_id) {
                n.position = new_pos;
            }
        }
    }

    /// Connects two pins after validating pin existence, direction (output -> input), type compatibility,
    /// and ensuring no directed cycle is created.
    pub fn connect(&mut self, conn: GraphConnection) -> Result<(), String> {
        if conn.from_node == conn.to_node {
            return Err("Cannot connect a node to itself".into());
        }
        let from_pin = self
            .nodes
            .iter()
            .find(|n| n.id == conn.from_node)
            .and_then(|n| n.pins.iter().find(|p| p.id == conn.from_pin))
            .ok_or_else(|| "Source pin not found".to_string())?;
        let to_pin = self
            .nodes
            .iter()
            .find(|n| n.id == conn.to_node)
            .and_then(|n| n.pins.iter().find(|p| p.id == conn.to_pin))
            .ok_or_else(|| "Target pin not found".to_string())?;
        if !from_pin.is_output || to_pin.is_output {
            return Err("Connections must go from output pin to input pin".into());
        }
        if from_pin.data_type != to_pin.data_type
            && from_pin.data_type != "any"
            && to_pin.data_type != "any"
        {
            return Err(format!(
                "Type mismatch: {} -> {}",
                from_pin.data_type, to_pin.data_type
            ));
        }
        if self.would_create_cycle(conn.from_node, conn.to_node) {
            return Err("Connection would create a cycle".into());
        }
        if !self.connections.contains(&conn) {
            self.push_undo();
            self.connections.push(conn);
        }
        Ok(())
    }

    fn would_create_cycle(&self, from: u64, to: u64) -> bool {
        let mut stack = vec![to];
        let mut visited = HashSet::new();
        while let Some(cur) = stack.pop() {
            if cur == from {
                return true;
            }
            if visited.insert(cur) {
                for c in &self.connections {
                    if c.from_node == cur {
                        stack.push(c.to_node);
                    }
                }
            }
        }
        false
    }

    pub fn undo(&mut self) -> bool {
        if let Some((nodes, conns)) = self.undo_stack.pop() {
            self.redo_stack.push((
                std::mem::replace(&mut self.nodes, nodes),
                std::mem::replace(&mut self.connections, conns),
            ));
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self) -> bool {
        if let Some((nodes, conns)) = self.redo_stack.pop() {
            self.undo_stack.push((
                std::mem::replace(&mut self.nodes, nodes),
                std::mem::replace(&mut self.connections, conns),
            ));
            true
        } else {
            false
        }
    }

    /// Computes bounding rect of all nodes for the Node Graph Minimap.
    pub fn content_bounds(&self) -> UiRect {
        if self.nodes.is_empty() {
            return UiRect {
                x: 0.0,
                y: 0.0,
                width: 100.0,
                height: 100.0,
            };
        }
        let mut min_x = f32::INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        for n in &self.nodes {
            min_x = min_x.min(n.position[0]);
            min_y = min_y.min(n.position[1]);
            max_x = max_x.max(n.position[0] + n.size[0]);
            max_y = max_y.max(n.position[1] + n.size[1]);
        }
        UiRect {
            x: min_x,
            y: min_y,
            width: (max_x - min_x).max(1.0),
            height: (max_y - min_y).max(1.0),
        }
    }
}

// ============================================================================
// 2. REUSABLE KEYFRAME TIMELINE MODEL (UI ANIMATION, CINEMATICS, SEQUENCER)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TimelineKeyframe {
    pub time_s: f32,
    pub value: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimelineTrack {
    pub name: String,
    pub keyframes: Vec<TimelineKeyframe>,
}

impl TimelineTrack {
    pub fn add_keyframe(&mut self, time_s: f32, value: f32) {
        if let Some(k) = self
            .keyframes
            .iter_mut()
            .find(|k| (k.time_s - time_s).abs() < 1e-4)
        {
            k.value = value;
        } else {
            self.keyframes.push(TimelineKeyframe { time_s, value });
            self.keyframes.sort_by(|a, b| a.time_s.total_cmp(&b.time_s));
        }
    }

    pub fn sample(&self, time_s: f32) -> f32 {
        if self.keyframes.is_empty() {
            return 0.0;
        }
        if time_s <= self.keyframes[0].time_s {
            return self.keyframes[0].value;
        }
        let last = self.keyframes[self.keyframes.len() - 1];
        if time_s >= last.time_s {
            return last.value;
        }
        for w in self.keyframes.windows(2) {
            if time_s >= w[0].time_s && time_s <= w[1].time_s {
                let t = (time_s - w[0].time_s) / (w[1].time_s - w[0].time_s).max(1e-5);
                return w[0].value + (w[1].value - w[0].value) * t;
            }
        }
        last.value
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TimelineModel {
    pub duration_s: f32,
    pub playhead_s: f32,
    pub playing: bool,
    pub looping: bool,
    pub tracks: Vec<TimelineTrack>,
}

impl TimelineModel {
    pub fn new(duration_s: f32) -> Self {
        Self {
            duration_s: duration_s.max(0.1),
            playhead_s: 0.0,
            playing: false,
            looping: true,
            tracks: Vec::new(),
        }
    }

    pub fn step(&mut self, dt_s: f32) {
        if !self.playing {
            return;
        }
        self.playhead_s += dt_s.max(0.0);
        if self.playhead_s > self.duration_s {
            self.playhead_s = if self.looping {
                self.playhead_s % self.duration_s
            } else {
                self.duration_s
            };
            if !self.looping {
                self.playing = false;
            }
        }
    }
}
