//! Typed Visual Effects Graph, Validator, Dead-Node Optimizer & WGSL -> Vulkan 1.3 SPIR-V Compute Compiler (`engine_render::niagara::graph`).

use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VfxPortType {
    Float,
    Vec3,
    Color,
    Bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum VfxNodeKind {
    ConstFloat(f32),
    ConstVec3([f32; 3]),
    Gravity { accel: [f32; 3] },
    Drag { coefficient: f32 },
    Vortex { strength: f32, pull: f32 },
    PlaneBounce { plane_y: f32, restitution: f32 },
    MathAdd,
    MathMul,
    OutputUpdate,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VfxNode {
    pub id: u32,
    pub label: String,
    pub kind: VfxNodeKind,
    pub output_type: VfxPortType,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct VfxEdge {
    pub from_node: u32,
    pub to_node: u32,
    pub port_type: VfxPortType,
}

/// Typed, validated, compilable Visual Effects Graph.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct VfxGraph {
    pub name: String,
    pub nodes: Vec<VfxNode>,
    pub edges: Vec<VfxEdge>,
}

/// Result of compiling a `VfxGraph` into optimized WGSL & real Vulkan 1.3 SPIR-V compute bytecode!
#[derive(Debug, Clone)]
pub struct CompiledVfxShader {
    pub wgsl_source: String,
    pub spirv_words: Vec<u32>,
    pub live_node_count: usize,
    pub dead_nodes_eliminated: usize,
}

impl VfxGraph {
    /// Validates port types and detects illegal cycles via Kahn's topological sort.
    pub fn validate_and_topo_sort(&self) -> Result<Vec<u32>> {
        let node_map: HashMap<u32, &VfxNode> = self.nodes.iter().map(|n| (n.id, n)).collect();
        let mut in_deg: HashMap<u32, usize> = self.nodes.iter().map(|n| (n.id, 0)).collect();
        let mut adj: HashMap<u32, Vec<u32>> = HashMap::new();

        for e in &self.edges {
            let Some(src) = node_map.get(&e.from_node) else {
                bail!("Edge references missing source node {}", e.from_node);
            };
            if !node_map.contains_key(&e.to_node) {
                bail!("Edge references missing target node {}", e.to_node);
            }
            if src.output_type != e.port_type {
                bail!(
                    "Type mismatch on edge {} -> {}: expected {:?}, got {:?}",
                    e.from_node, e.to_node, src.output_type, e.port_type
                );
            }
            adj.entry(e.from_node).or_default().push(e.to_node);
            *in_deg.entry(e.to_node).or_insert(0) += 1;
        }

        let mut q: VecDeque<u32> = in_deg.iter().filter(|&(_, &d)| d == 0).map(|(&id, _)| id).collect();
        let mut order = Vec::with_capacity(self.nodes.len());
        while let Some(u) = q.pop_front() {
            order.push(u);
            if let Some(nexts) = adj.get(&u) {
                for &v in nexts {
                    let d = in_deg.get_mut(&v).unwrap();
                    *d -= 1;
                    if *d == 0 {
                        q.push_back(v);
                    }
                }
            }
        }
        if order.len() != self.nodes.len() {
            bail!("Cycle detected in VfxGraph '{}'", self.name);
        }
        Ok(order)
    }

    /// Compiles the validated graph with Dead-Node Elimination into a real Vulkan 1.3 WGSL Compute Shader
    /// and translates it directly to verified SPIR-V words via `naga`!
    pub fn compile_to_compute_spirv(&self) -> Result<CompiledVfxShader> {
        let order = self.validate_and_topo_sort()?;
        let node_map: HashMap<u32, &VfxNode> = self.nodes.iter().map(|n| (n.id, n)).collect();

        // Dead-Node Elimination: walk backward from `OutputUpdate` nodes
        let mut rev_adj: HashMap<u32, Vec<u32>> = HashMap::new();
        for e in &self.edges {
            rev_adj.entry(e.to_node).or_default().push(e.from_node);
        }
        let mut live: HashSet<u32> = HashSet::new();
        let mut stack: Vec<u32> = self
            .nodes
            .iter()
            .filter(|n| matches!(n.kind, VfxNodeKind::OutputUpdate))
            .map(|n| n.id)
            .collect();
        while let Some(id) = stack.pop() {
            if live.insert(id) {
                if let Some(parents) = rev_adj.get(&id) {
                    stack.extend(parents.iter().copied());
                }
            }
        }
        let dead_nodes_eliminated = self.nodes.len().saturating_sub(live.len());

        // Emit WGSL compute body for live simulation modules in topological order
        let mut body = String::new();
        for id in &order {
            if !live.contains(id) {
                continue;
            }
            match &node_map[id].kind {
                VfxNodeKind::Gravity { accel: [x, y, z] } => {
                    body.push_str(&format!("    vel = vel + vec3<f32>({:.4}, {:.4}, {:.4}) * dt;\n", x, y, z));
                }
                VfxNodeKind::Drag { coefficient } => {
                    body.push_str(&format!("    vel = vel * clamp(1.0 - {:.4} * dt, 0.0, 1.0);\n", coefficient));
                }
                VfxNodeKind::Vortex { strength, pull } => {
                    body.push_str(&format!(
                        "    let r = vec3<f32>(pos.x, 0.0, pos.z);\n    let len = max(length(r), 0.01);\n    vel = vel + (vec3<f32>(-r.z / len, 0.0, r.x / len) * {:.4} - (r / len) * {:.4}) * dt;\n",
                        strength, pull
                    ));
                }
                VfxNodeKind::PlaneBounce { plane_y, restitution } => {
                    body.push_str(&format!(
                        "    if (pos.y < {:.4} && vel.y < 0.0) {{ pos.y = {:.4}; vel.y = -vel.y * {:.4}; }}\n",
                        plane_y, plane_y, restitution
                    ));
                }
                _ => {}
            }
        }

        let wgsl = format!(
r#"struct Particle {{
    pos_age: vec4<f32>,
    vel_size: vec4<f32>,
}};
struct SimUniforms {{
    dt: f32,
    count: u32,
    _pad0: u32,
    _pad1: u32,
}};
@group(0) @binding(0) var<storage, read_write> particles: array<Particle>;
@group(0) @binding(1) var<uniform> sim: SimUniforms;

@compute @workgroup_size(64, 1, 1)
fn cs_main(@builtin(global_invocation_id) gid: vec3<u32>) {{
    let idx = gid.x;
    if (idx >= sim.count) {{
        return;
    }}
    let dt = sim.dt;
    var p = particles[idx];
    var pos = p.pos_age.xyz;
    var vel = p.vel_size.xyz;
{body}    pos = pos + vel * dt;
    p.pos_age = vec4<f32>(pos, p.pos_age.w + dt);
    p.vel_size = vec4<f32>(vel, p.vel_size.w);
    particles[idx] = p;
}}
"#
        );

        // Compile WGSL -> validated Vulkan 1.3 SPIR-V compute bytecode via `naga`!
        let module = naga::front::wgsl::parse_str(&wgsl)
            .map_err(|e| anyhow::anyhow!("WGSL parse error: {}", e.emit_to_string(&wgsl)))?;
        let info = naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::all(),
        )
        .validate(&module)?;
        let spv_opts = naga::back::spv::Options {
            lang_version: (1, 3),
            ..Default::default()
        };
        let spirv_words = naga::back::spv::write_vec(&module, &info, &spv_opts, None)?;

        Ok(CompiledVfxShader {
            wgsl_source: wgsl,
            spirv_words,
            live_node_count: live.len(),
            dead_nodes_eliminated,
        })
    }
}
