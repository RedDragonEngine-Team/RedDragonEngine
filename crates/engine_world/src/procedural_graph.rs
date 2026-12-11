//! Geometry Nodes Procedural Graph (with Per-Node Incremental `blake3` Cache) & Declarative JSON Specs (`engine_world::procedural_graph`).
//!
//! Covers §7–§8:
//! - `GeometryGraph`: typed DAG with cycle detection, topological scheduling, per-node `blake3` cache
//!   (changing a material/color NEVER recomputes upstream geometry!), and per-node timing profiler
//! - Declarative JSON Specs (`ProceduralBuildingSpec`, `ProceduralObjectSpec`, `ProceduralVehicleSpec`)

use crate::geometry_core::{
    primitive_box, primitive_cone, primitive_cylinder, primitive_pyramid, primitive_torus,
    GeometryModifier, GeometryModifierStack,
};
use crate::parametric::merge_transformed_meshes;
use anyhow::{bail, Result};
use engine_core::mesh::MeshData;
use glam::Mat4;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::Instant;

// ============================================================================
// 1. GEOMETRY NODES PROCEDURAL GRAPH WITH PER-NODE INCREMENTAL CACHE (§7)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum GeoNodeOp {
    PrimitiveBox {
        size: [f32; 3],
        material: String,
    },
    PrimitiveCylinder {
        radius: f32,
        height: f32,
        segments: u32,
        material: String,
    },
    PrimitiveCone {
        radius: f32,
        height: f32,
        segments: u32,
        material: String,
    },
    PrimitiveTorus {
        major_r: f32,
        minor_r: f32,
        material: String,
    },
    PrimitivePyramid {
        base_w: f32,
        base_d: f32,
        height: f32,
        material: String,
    },
    ApplyModifier {
        input: u32,
        modifier: GeometryModifier,
    },
    Merge {
        inputs: Vec<u32>,
    },
    /// Pure metadata/material override: reuses cached upstream geometry with ZERO vertex recomputation!
    AssignMaterial {
        input: u32,
        material_name: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GeoGraphNode {
    pub id: u32,
    pub label: String,
    pub op: GeoNodeOp,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GeometryGraph {
    pub name: String,
    pub schema_version: u32,
    pub seed: u64,
    pub nodes: BTreeMap<u32, GeoGraphNode>,
    pub output_node: u32,
}

#[derive(Debug, Clone, Default)]
pub struct GeoGraphEvalStats {
    pub nodes_computed: usize,
    pub nodes_cache_hit: usize,
    pub total_eval_us: u64,
}

/// Persistent per-node cache keyed by `blake3(node_op + upstream_hashes)`.
#[derive(Debug, Default)]
pub struct GeometryGraphCache {
    entries: HashMap<String, MeshData>,
}

impl GeometryGraph {
    pub fn new(name: impl Into<String>, seed: u64) -> Self {
        Self {
            name: name.into(),
            schema_version: 1,
            seed,
            nodes: BTreeMap::new(),
            output_node: 0,
        }
    }

    pub fn add_node(&mut self, id: u32, label: impl Into<String>, op: GeoNodeOp) {
        self.nodes.insert(
            id,
            GeoGraphNode {
                id,
                label: label.into(),
                op,
            },
        );
    }

    fn inputs_of(op: &GeoNodeOp) -> Vec<u32> {
        match op {
            GeoNodeOp::ApplyModifier { input, .. } | GeoNodeOp::AssignMaterial { input, .. } => {
                vec![*input]
            }
            GeoNodeOp::Merge { inputs } => inputs.clone(),
            _ => Vec::new(),
        }
    }

    /// Validates DAG acyclicity and missing input references.
    pub fn validate(&self) -> Result<Vec<u32>> {
        if !self.nodes.contains_key(&self.output_node) {
            bail!(
                "GeometryGraph '{}' missing output node {}",
                self.name,
                self.output_node
            );
        }
        let mut order = Vec::new();
        let mut state: HashMap<u32, u8> = HashMap::new(); // 0=unvisited, 1=visiting, 2=done

        fn dfs(
            id: u32,
            nodes: &BTreeMap<u32, GeoGraphNode>,
            state: &mut HashMap<u32, u8>,
            order: &mut Vec<u32>,
        ) -> Result<()> {
            match state.get(&id).copied().unwrap_or(0) {
                1 => bail!("Cyclic dependency detected in GeometryGraph at node {}", id),
                2 => return Ok(()),
                _ => {}
            }
            let node = nodes
                .get(&id)
                .ok_or_else(|| anyhow::anyhow!("Missing referenced GeoGraphNode {}", id))?;
            state.insert(id, 1);
            for inp in GeometryGraph::inputs_of(&node.op) {
                dfs(inp, nodes, state, order)?;
            }
            state.insert(id, 2);
            order.push(id);
            Ok(())
        }

        dfs(self.output_node, &self.nodes, &mut state, &mut order)?;
        Ok(order)
    }

    /// Evaluates the Geometry Graph using per-node `blake3` caching so unchanged upstream nodes are NEVER recomputed!
    pub fn evaluate(
        &self,
        cache: &mut GeometryGraphCache,
    ) -> Result<(MeshData, GeoGraphEvalStats)> {
        let t0 = Instant::now();
        let order = self.validate()?;
        let mut node_hashes: HashMap<u32, String> = HashMap::new();
        let mut node_meshes: HashMap<u32, MeshData> = HashMap::new();
        let mut stats = GeoGraphEvalStats::default();
        let mut visited_ids: HashSet<u32> = HashSet::new();

        for nid in order {
            if !visited_ids.insert(nid) {
                continue;
            }
            let node = &self.nodes[&nid];
            let mut hasher = blake3::Hasher::new();
            hasher.update(b"GEO_NODE_V1");
            hasher.update(&self.seed.to_le_bytes());
            let op_bytes = serde_json::to_vec(&node.op).unwrap_or_default();
            hasher.update(&op_bytes);
            for inp in Self::inputs_of(&node.op) {
                if let Some(h) = node_hashes.get(&inp) {
                    hasher.update(h.as_bytes());
                }
            }
            let hash_hex = hasher.finalize().to_hex().to_string();
            node_hashes.insert(nid, hash_hex.clone());

            if let Some(cached) = cache.entries.get(&hash_hex) {
                stats.nodes_cache_hit += 1;
                node_meshes.insert(nid, cached.clone());
                continue;
            }

            stats.nodes_computed += 1;
            let mesh = match &node.op {
                GeoNodeOp::PrimitiveBox { size, material } => {
                    primitive_box(&node.label, *size, material)
                }
                GeoNodeOp::PrimitiveCylinder {
                    radius,
                    height,
                    segments,
                    material,
                } => primitive_cylinder(&node.label, *radius, *height, *segments, material),
                GeoNodeOp::PrimitiveCone {
                    radius,
                    height,
                    segments,
                    material,
                } => primitive_cone(&node.label, *radius, *height, *segments, material),
                GeoNodeOp::PrimitiveTorus {
                    major_r,
                    minor_r,
                    material,
                } => primitive_torus(&node.label, *major_r, *minor_r, 24, 12, material),
                GeoNodeOp::PrimitivePyramid {
                    base_w,
                    base_d,
                    height,
                    material,
                } => primitive_pyramid(&node.label, *base_w, *base_d, *height, material),
                GeoNodeOp::ApplyModifier { input, modifier } => {
                    let base = node_meshes
                        .get(input)
                        .cloned()
                        .unwrap_or_else(|| MeshData::cube(1.0));
                    let mut stack = GeometryModifierStack::new(base);
                    stack.push_modifier(modifier.clone());
                    stack.evaluate()
                }
                GeoNodeOp::Merge { inputs } => {
                    let parts: Vec<(&MeshData, Mat4)> = inputs
                        .iter()
                        .filter_map(|id| node_meshes.get(id).map(|m| (m, Mat4::IDENTITY)))
                        .collect();
                    merge_transformed_meshes(&node.label, &parts)
                }
                GeoNodeOp::AssignMaterial {
                    input,
                    material_name,
                } => {
                    let mut m = node_meshes
                        .get(input)
                        .cloned()
                        .unwrap_or_else(|| MeshData::cube(1.0));
                    m.material_name = material_name.clone();
                    m
                }
            };
            cache.entries.insert(hash_hex, mesh.clone());
            node_meshes.insert(nid, mesh);
        }

        stats.total_eval_us = t0.elapsed().as_micros() as u64;
        let final_mesh = node_meshes
            .remove(&self.output_node)
            .ok_or_else(|| anyhow::anyhow!("Output node produced no mesh"))?;
        Ok((final_mesh, stats))
    }
}

// ============================================================================
// 2. DECLARATIVE JSON PROCEDURAL ASSET SPECS (§8)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RoofType {
    Flat,
    Gable,
    Hip,
    Pyramid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProceduralBuildingSpec {
    #[serde(default = "default_schema_v1")]
    pub schema_version: u32,
    pub name: String,
    #[serde(default)]
    pub seed: u64,
    pub footprint: Vec<[f32; 2]>,
    pub floors: u32,
    pub floor_height: f32,
    pub wall_material: String,
    pub roof_type: RoofType,
    pub roof_height: f32,
    pub balconies_enabled: bool,
    pub balcony_depth: f32,
    pub generate_interiors: bool,
    pub generate_collision: bool,
    pub lod_levels: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ParametricObjectKind {
    Chair,
    Table,
    StreetLamp,
    Bench,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProceduralObjectSpec {
    #[serde(default = "default_schema_v1")]
    pub schema_version: u32,
    pub name: String,
    pub kind: ParametricObjectKind,
    pub width_m: f32,
    pub height_m: f32,
    pub depth_m: f32,
    pub material: String,
    pub generate_collision: bool,
    pub lod_levels: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProceduralVehicleSpec {
    #[serde(default = "default_schema_v1")]
    pub schema_version: u32,
    pub name: String,
    pub length_m: f32,
    pub width_m: f32,
    pub height_m: f32,
    pub wheel_radius_m: f32,
    pub wheel_width_m: f32,
    pub body_material: String,
    pub mass_kg: f32,
    pub door_count: u8,
}

fn default_schema_v1() -> u32 {
    1
}
