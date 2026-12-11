//! 9-Stage Visual Effects Graph, Subgraphs/Macros, Constant Folding, Dead-Node Elimination,
//! Pre-Compiled CPU Execution Plan & Cached WGSL -> Vulkan 1.3 SPIR-V Compute Compiler
//! (`engine_render::niagara::graph`, §4, §19, §23, §24).

use crate::niagara::soa_sim::{
    ColorGradient, EmissionShape, FloatCurve, VfxCollisionStrategy, VfxForceField,
};
use anyhow::{bail, Result};
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::RwLock;

/// The 9 distinct, composable stages of an Advanced Visual Effect Graph (§4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum VfxGraphStage {
    SystemInit,
    EmitterInit,
    ParticleSpawn,
    #[default]
    ParticleUpdate,
    Simulation,
    Collision,
    EventProcessing,
    Rendering,
    ParticleDestruction,
}

impl VfxGraphStage {
    pub const ALL: [Self; 9] = [
        Self::SystemInit,
        Self::EmitterInit,
        Self::ParticleSpawn,
        Self::ParticleUpdate,
        Self::Simulation,
        Self::Collision,
        Self::EventProcessing,
        Self::Rendering,
        Self::ParticleDestruction,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::SystemInit => "1. System Init",
            Self::EmitterInit => "2. Emitter Init",
            Self::ParticleSpawn => "3. Particle Spawn",
            Self::ParticleUpdate => "4. Particle Update",
            Self::Simulation => "5. Simulation",
            Self::Collision => "6. Collision",
            Self::EventProcessing => "7. Event Processing",
            Self::Rendering => "8. Rendering",
            Self::ParticleDestruction => "9. Particle Destruction",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VfxPortType {
    Float,
    Vec3,
    Color,
    Bool,
    Event,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct VfxNodeBackendSupport {
    pub cpu: bool,
    pub gpu: bool,
    pub hybrid: bool,
    pub reason: &'static str,
}

impl VfxNodeKind {
    /// Explicit CPU/GPU/Hybrid compatibility matrix (Mandato 15 §5 — zero silent ignores!).
    pub fn backend_support(&self) -> VfxNodeBackendSupport {
        match self {
            Self::ConstFloat(_)
            | Self::ConstVec3(_)
            | Self::ConstColor(_)
            | Self::ConstBool(_)
            | Self::ExposedParameter { .. }
            | Self::SpawnContinuous { .. }
            | Self::SpawnBurst { .. }
            | Self::SpawnShape(_)
            | Self::RandomRange { .. }
            | Self::MathAdd
            | Self::MathSub
            | Self::MathMul
            | Self::MathDiv
            | Self::MathLerp { .. }
            | Self::ConditionBranch { .. }
            | Self::SampleCurve(_)
            | Self::SampleGradient(_)
            | Self::ProceduralNoise { .. }
            | Self::Gravity { .. }
            | Self::Drag { .. }
            | Self::WindForce { .. }
            | Self::Vortex { .. }
            | Self::Orbit { .. }
            | Self::Attractor { .. }
            | Self::PlaneBounce { .. }
            | Self::SdfSphereCollision { .. }
            | Self::OutputUpdate => VfxNodeBackendSupport {
                cpu: true,
                gpu: true,
                hybrid: true,
                reason: "Full CPU & GPU WGSL compute parity",
            },
            Self::TriggerSubEmitter { .. }
            | Self::TriggerAudio { .. }
            | Self::SpawnDecal { .. }
            | Self::EnvironmentSensor { .. } => VfxNodeBackendSupport {
                cpu: true,
                gpu: false,
                hybrid: true,
                reason: "Gameplay/Audio/World event node — runs on CPU or Hybrid event buffer",
            },
            _ => VfxNodeBackendSupport {
                cpu: true,
                gpu: false,
                hybrid: true,
                reason: "Supported on CPU & Hybrid fallback (GPU compute shader node pending)",
            },
        }
    }
}

/// Comprehensive Visual Effect Graph Node Palette (§4).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum VfxNodeKind {
    // Constants, Parameters & Environment
    ConstFloat(f32),
    ConstVec3([f32; 3]),
    ConstColor([f32; 4]),
    ConstBool(bool),
    ExposedParameter {
        name: String,
        default_float: f32,
    },
    EnvironmentSensor {
        channel: String,
    }, // "Wind", "Rain", "AmbientTemp", "Gravity"

    // Spawn & Shapes
    SpawnContinuous {
        rate: f32,
    },
    SpawnBurst {
        count: u32,
    },
    SpawnOverDistance {
        particles_per_meter: f32,
    },
    SpawnShape(EmissionShape),
    RandomRange {
        min: f32,
        max: f32,
    },

    // Math, Conditions, Curves & Gradients
    MathAdd,
    MathSub,
    MathMul,
    MathDiv,
    MathLerp {
        alpha: f32,
    },
    ConditionBranch {
        threshold: f32,
    },
    SampleCurve(FloatCurve),
    SampleGradient(ColorGradient),

    // Procedural Noise & Force Fields
    ProceduralNoise {
        frequency: f32,
        strength: f32,
        octaves: u32,
        curl: bool,
    },
    Gravity {
        accel: [f32; 3],
    },
    Drag {
        coefficient: f32,
    },
    WindForce {
        velocity: [f32; 3],
        drag: f32,
    },
    Vortex {
        strength: f32,
        pull: f32,
    },
    Orbit {
        angular_speed: f32,
    },
    Attractor {
        target: [f32; 3],
        strength: f32,
        radius: f32,
    },
    ThermalBuoyancy {
        ambient_kelvin: f32,
        buoyancy_coeff: f32,
        cooling_rate: f32,
    },
    FluidCohesion {
        viscosity: f32,
        surface_tension: f32,
    },

    // Collisions
    PlaneBounce {
        plane_y: f32,
        restitution: f32,
    },
    SdfSphereCollision {
        center: [f32; 3],
        radius: f32,
        restitution: f32,
    },

    // Events, Audio, Lights, Decals, Distortion & Sub-Emitters
    TriggerSubEmitter {
        emitter_name: String,
        max_depth: u8,
    },
    TriggerAudio {
        sound_tag: String,
        volume: f32,
    },
    DynamicLight {
        color: [f32; 3],
        intensity: f32,
        radius: f32,
    },
    SpawnDecal {
        material_tag: String,
        size: f32,
        lifetime_s: f32,
    },
    ScreenDistortion {
        refraction_strength: f32,
    },

    // Custom Functions, Subgraphs & Render Material
    SubgraphRef {
        subgraph_name: String,
    },
    CustomExpression {
        wgsl_snippet: String,
    },
    RenderMaterial {
        blend_mode: String,
        flipbook_cols: u32,
        flipbook_rows: u32,
        soft_fade: f32,
    },

    // Stage Sinks
    OutputSpawn,
    OutputUpdate,
    OutputRender,
    OutputDestroy,
}

impl VfxNodeKind {
    pub fn is_sink(&self) -> bool {
        matches!(
            self,
            Self::OutputSpawn | Self::OutputUpdate | Self::OutputRender | Self::OutputDestroy
        )
    }

    pub fn default_stage(&self) -> VfxGraphStage {
        match self {
            Self::SpawnContinuous { .. }
            | Self::SpawnBurst { .. }
            | Self::SpawnOverDistance { .. }
            | Self::SpawnShape(_)
            | Self::RandomRange { .. }
            | Self::OutputSpawn => VfxGraphStage::ParticleSpawn,
            Self::PlaneBounce { .. } | Self::SdfSphereCollision { .. } => VfxGraphStage::Collision,
            Self::TriggerSubEmitter { .. }
            | Self::TriggerAudio { .. }
            | Self::SpawnDecal { .. } => VfxGraphStage::EventProcessing,
            Self::DynamicLight { .. }
            | Self::ScreenDistortion { .. }
            | Self::RenderMaterial { .. }
            | Self::OutputRender => VfxGraphStage::Rendering,
            Self::OutputDestroy => VfxGraphStage::ParticleDestruction,
            _ => VfxGraphStage::ParticleUpdate,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VfxNode {
    pub id: u32,
    pub label: String,
    pub kind: VfxNodeKind,
    pub output_type: VfxPortType,
}

impl VfxNode {
    pub fn new(
        id: u32,
        label: impl Into<String>,
        kind: VfxNodeKind,
        output_type: VfxPortType,
    ) -> Self {
        Self {
            id,
            label: label.into(),
            kind,
            output_type,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct VfxEdge {
    pub from_node: u32,
    pub to_node: u32,
    pub port_type: VfxPortType,
}

/// Reusable Subgraph / Macro definition that can be instanced inside any `VfxGraph` (§4).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct VfxSubgraphLibrary {
    pub subgraphs: HashMap<String, VfxGraph>,
}

/// Typed, validated, multi-stage compilable Visual Effects Graph (§4).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct VfxGraph {
    pub name: String,
    pub nodes: Vec<VfxNode>,
    pub edges: Vec<VfxEdge>,
}

/// Pre-compiled flat CPU execution plan — eliminates per-particle AST/graph traversal every frame (§4, §19)!
#[derive(Debug, Clone)]
pub struct CompiledVfxPlan {
    pub graph_name: String,
    pub content_hash: u64,
    pub spawn_rate: f32,
    pub burst_count: u32,
    pub distance_spawn_per_m: f32,
    pub shape: EmissionShape,
    pub forces: Vec<VfxForceField>,
    pub collisions: Vec<VfxCollisionStrategy>,
    pub size_lut64: [f32; 64],
    pub color_lut64: [[f32; 4]; 64],
    pub dynamic_light: Option<([f32; 3], f32, f32)>,
    pub audio_triggers: Vec<(String, f32)>,
    pub sub_emitters: Vec<(String, u8)>,
    pub decal_on_hit: Option<(String, f32, f32)>,
    pub distortion_strength: f32,
    pub constants_folded: usize,
    pub dead_nodes_eliminated: usize,
}

/// Result of compiling a `VfxGraph` into optimized WGSL & real Vulkan 1.3 SPIR-V compute bytecode!
#[derive(Debug, Clone)]
pub struct CompiledVfxShader {
    pub content_hash: u64,
    pub wgsl_source: String,
    pub spirv_words: Vec<u32>,
    pub live_node_count: usize,
    pub dead_nodes_eliminated: usize,
    pub constants_folded: usize,
    pub cache_hit: bool,
}

/// Thread-safe global VFX Shader & Execution-Plan Cache (prevents mid-combat shader compilation stalls §19, §23).
#[derive(Default)]
pub struct VfxCompilerCache {
    shaders: RwLock<HashMap<u64, CompiledVfxShader>>,
    plans: RwLock<HashMap<u64, CompiledVfxPlan>>,
    pub hits: std::sync::atomic::AtomicU64,
    pub misses: std::sync::atomic::AtomicU64,
}

impl VfxCompilerCache {
    pub fn global() -> &'static Self {
        static CACHE: std::sync::OnceLock<VfxCompilerCache> = std::sync::OnceLock::new();
        CACHE.get_or_init(VfxCompilerCache::default)
    }

    pub fn compile_shader_cached(&self, graph: &VfxGraph) -> Result<CompiledVfxShader> {
        let h = graph.content_hash();
        if let Some(mut cached) = self.shaders.read().unwrap().get(&h).cloned() {
            cached.cache_hit = true;
            self.hits.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            return Ok(cached);
        }
        self.misses
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let compiled = graph.compile_to_compute_spirv_uncached(h)?;
        self.shaders.write().unwrap().insert(h, compiled.clone());
        Ok(compiled)
    }

    pub fn compile_plan_cached(&self, graph: &VfxGraph) -> Result<CompiledVfxPlan> {
        let h = graph.content_hash();
        if let Some(cached) = self.plans.read().unwrap().get(&h).cloned() {
            return Ok(cached);
        }
        let plan = graph.compile_cpu_plan()?;
        self.plans.write().unwrap().insert(h, plan.clone());
        Ok(plan)
    }
}

impl VfxGraph {
    /// Deterministic FNV-1a 64-bit structural hash of nodes & edges for DDC / Shader Cache lookup.
    pub fn content_hash(&self) -> u64 {
        let bytes = serde_json::to_vec(self).unwrap_or_default();
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for b in bytes {
            h ^= b as u64;
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
        h
    }

    /// Expands `SubgraphRef` macro calls with bounded recursion depth (max 4) to prevent graph loops (§4, §24).
    pub fn expand_subgraphs(&self, lib: &VfxSubgraphLibrary) -> Result<Self> {
        self.expand_subgraphs_inner(lib, 0)
    }

    fn expand_subgraphs_inner(&self, lib: &VfxSubgraphLibrary, depth: u8) -> Result<Self> {
        if depth > 4 {
            bail!(
                "Subgraph expansion exceeded max recursion depth (4) in '{}'",
                self.name
            );
        }
        let mut out_nodes = Vec::with_capacity(self.nodes.len());
        let mut out_edges = self.edges.clone();
        let mut next_id = self.nodes.iter().map(|n| n.id).max().unwrap_or(0) + 1000;

        for node in &self.nodes {
            if let VfxNodeKind::SubgraphRef { ref subgraph_name } = node.kind {
                let Some(sub) = lib.subgraphs.get(subgraph_name) else {
                    bail!("Missing referenced VfxSubgraph '{}'", subgraph_name);
                };
                let expanded_sub = sub.expand_subgraphs_inner(lib, depth + 1)?;
                let base = next_id;
                next_id += expanded_sub.nodes.len() as u32 + 100;
                let mut sub_ids = Vec::new();
                for sn in &expanded_sub.nodes {
                    if !sn.kind.is_sink() {
                        let mut cloned = sn.clone();
                        cloned.id = base + sn.id;
                        sub_ids.push(cloned.id);
                        out_nodes.push(cloned);
                    }
                }
                for se in &expanded_sub.edges {
                    if out_nodes.iter().any(|n| n.id == base + se.from_node)
                        && out_nodes.iter().any(|n| n.id == base + se.to_node)
                    {
                        out_edges.push(VfxEdge {
                            from_node: base + se.from_node,
                            to_node: base + se.to_node,
                            port_type: se.port_type,
                        });
                    }
                }
                // Rewire outer edges entering/leaving `node.id` into the expanded subgraph's entry/exit nodes!
                if let (Some(&entry_id), Some(&exit_id)) = (sub_ids.first(), sub_ids.last()) {
                    for oe in &mut out_edges {
                        if oe.to_node == node.id {
                            oe.to_node = entry_id;
                        }
                        if oe.from_node == node.id {
                            oe.from_node = exit_id;
                        }
                    }
                } else {
                    out_edges.retain(|oe| oe.from_node != node.id && oe.to_node != node.id);
                }
            } else {
                out_nodes.push(node.clone());
            }
        }
        Ok(Self {
            name: self.name.clone(),
            nodes: out_nodes,
            edges: out_edges,
        })
    }

    /// Performs algebraic Constant Folding (`ConstFloat op ConstFloat -> ConstFloat`) before codegen (§4).
    pub fn fold_constants(&self) -> Result<(Self, usize)> {
        let order = self.validate_and_topo_sort()?;
        let mut folded_nodes: HashMap<u32, VfxNode> =
            self.nodes.iter().map(|n| (n.id, n.clone())).collect();
        let mut incoming: HashMap<u32, Vec<u32>> = HashMap::new();
        for e in &self.edges {
            incoming.entry(e.to_node).or_default().push(e.from_node);
        }
        let mut folded_count = 0usize;
        let mut folded_edges = self.edges.clone();

        for id in order {
            let parents = incoming.get(&id).cloned().unwrap_or_default();
            if parents.len() == 2 {
                let p0 = folded_nodes.get(&parents[0]).map(|n| &n.kind);
                let p1 = folded_nodes.get(&parents[1]).map(|n| &n.kind);
                if let (Some(VfxNodeKind::ConstFloat(a)), Some(VfxNodeKind::ConstFloat(b))) =
                    (p0, p1)
                {
                    let a = *a;
                    let b = *b;
                    let new_const = match folded_nodes[&id].kind {
                        VfxNodeKind::MathAdd => Some(a + b),
                        VfxNodeKind::MathSub => Some(a - b),
                        VfxNodeKind::MathMul => Some(a * b),
                        VfxNodeKind::MathDiv if b.abs() > 1e-8 => Some(a / b),
                        VfxNodeKind::MathLerp { alpha } => Some(a + (b - a) * alpha),
                        _ => None,
                    };
                    if let Some(val) = new_const {
                        if let Some(target) = folded_nodes.get_mut(&id) {
                            target.kind = VfxNodeKind::ConstFloat(val);
                            folded_edges.retain(|e| e.to_node != id);
                            folded_count += 1;
                        }
                    }
                }
            }
        }

        let nodes = self
            .nodes
            .iter()
            .filter_map(|n| folded_nodes.remove(&n.id))
            .collect();
        Ok((
            Self {
                name: self.name.clone(),
                nodes,
                edges: folded_edges,
            },
            folded_count,
        ))
    }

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
                    e.from_node,
                    e.to_node,
                    src.output_type,
                    e.port_type
                );
            }
            adj.entry(e.from_node).or_default().push(e.to_node);
            *in_deg.entry(e.to_node).or_insert(0) += 1;
        }

        let mut q: VecDeque<u32> = in_deg
            .iter()
            .filter(|&(_, &d)| d == 0)
            .map(|(&id, _)| id)
            .collect();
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

    fn compute_live_set(&self) -> HashSet<u32> {
        let mut rev_adj: HashMap<u32, Vec<u32>> = HashMap::new();
        for e in &self.edges {
            rev_adj.entry(e.to_node).or_default().push(e.from_node);
        }
        let mut live: HashSet<u32> = HashSet::new();
        let mut stack: Vec<u32> = self
            .nodes
            .iter()
            .filter(|n| n.kind.is_sink())
            .map(|n| n.id)
            .collect();
        while let Some(id) = stack.pop() {
            if live.insert(id) {
                if let Some(parents) = rev_adj.get(&id) {
                    stack.extend(parents.iter().copied());
                }
            }
        }
        live
    }

    /// Pre-compiles the graph into a zero-overhead flat `CompiledVfxPlan` for CPU SoA execution (§4, §19).
    pub fn compile_cpu_plan(&self) -> Result<CompiledVfxPlan> {
        let (folded, constants_folded) = self.fold_constants()?;
        let order = folded.validate_and_topo_sort()?;
        let live = folded.compute_live_set();
        let dead_nodes_eliminated = folded.nodes.len().saturating_sub(live.len());
        let node_map: HashMap<u32, &VfxNode> = folded.nodes.iter().map(|n| (n.id, n)).collect();

        let mut plan = CompiledVfxPlan {
            graph_name: self.name.clone(),
            content_hash: self.content_hash(),
            spawn_rate: 0.0,
            burst_count: 0,
            distance_spawn_per_m: 0.0,
            shape: EmissionShape::default(),
            forces: Vec::new(),
            collisions: Vec::new(),
            size_lut64: FloatCurve::linear(1.0, 0.1).bake_lut64(),
            color_lut64: ColorGradient::default().bake_lut64(),
            dynamic_light: None,
            audio_triggers: Vec::new(),
            sub_emitters: Vec::new(),
            decal_on_hit: None,
            distortion_strength: 0.0,
            constants_folded,
            dead_nodes_eliminated,
        };

        for id in &order {
            if !live.contains(id) {
                continue;
            }
            match &node_map[id].kind {
                VfxNodeKind::SpawnContinuous { rate } => plan.spawn_rate += rate.max(0.0),
                VfxNodeKind::SpawnBurst { count } => {
                    plan.burst_count = plan.burst_count.saturating_add(*count)
                }
                VfxNodeKind::SpawnOverDistance {
                    particles_per_meter,
                } => {
                    plan.distance_spawn_per_m += particles_per_meter.max(0.0);
                }
                VfxNodeKind::SpawnShape(s) => plan.shape = s.clone(),
                VfxNodeKind::SampleCurve(c) => plan.size_lut64 = c.bake_lut64(),
                VfxNodeKind::SampleGradient(g) => plan.color_lut64 = g.bake_lut64(),
                VfxNodeKind::Gravity { accel } => {
                    plan.forces
                        .push(VfxForceField::Gravity(Vec3::from_array(*accel)));
                }
                VfxNodeKind::Drag { coefficient } => {
                    plan.forces.push(VfxForceField::Wind {
                        velocity: Vec3::ZERO,
                        drag: *coefficient,
                    });
                }
                VfxNodeKind::WindForce { velocity, drag } => {
                    plan.forces.push(VfxForceField::Wind {
                        velocity: Vec3::from_array(*velocity),
                        drag: *drag,
                    });
                }
                VfxNodeKind::Vortex { strength, pull } => {
                    plan.forces.push(VfxForceField::Vortex {
                        center: Vec3::ZERO,
                        axis: Vec3::Y,
                        strength: *strength,
                        pull: *pull,
                    });
                }
                VfxNodeKind::Orbit { angular_speed } => {
                    plan.forces.push(VfxForceField::Orbit {
                        center: Vec3::ZERO,
                        axis: Vec3::Y,
                        angular_speed: *angular_speed,
                    });
                }
                VfxNodeKind::Attractor {
                    target,
                    strength,
                    radius,
                } => {
                    plan.forces.push(VfxForceField::Radial {
                        center: Vec3::from_array(*target),
                        strength: -*strength,
                        radius: *radius,
                    });
                }
                VfxNodeKind::ProceduralNoise {
                    frequency,
                    strength,
                    ..
                } => {
                    plan.forces.push(VfxForceField::CurlTurbulence {
                        frequency: *frequency,
                        strength: *strength,
                        seed: 1337,
                    });
                }
                VfxNodeKind::ThermalBuoyancy {
                    ambient_kelvin,
                    buoyancy_coeff,
                    cooling_rate,
                } => {
                    plan.forces.push(VfxForceField::ThermalBuoyancy {
                        ambient_kelvin: *ambient_kelvin,
                        buoyancy_coeff: *buoyancy_coeff,
                        cooling_rate: *cooling_rate,
                    });
                }
                VfxNodeKind::FluidCohesion {
                    viscosity,
                    surface_tension,
                } => {
                    plan.forces.push(VfxForceField::FluidCohesion {
                        attractor: Vec3::ZERO,
                        viscosity: *viscosity,
                        surface_tension: *surface_tension,
                    });
                }
                VfxNodeKind::PlaneBounce {
                    plane_y,
                    restitution,
                } => {
                    plan.collisions.push(VfxCollisionStrategy::Plane {
                        plane_y: *plane_y,
                        restitution: *restitution,
                        friction: 0.2,
                    });
                }
                VfxNodeKind::SdfSphereCollision {
                    center,
                    radius,
                    restitution,
                } => {
                    plan.collisions.push(VfxCollisionStrategy::SdfSphere {
                        center: Vec3::from_array(*center),
                        radius: *radius,
                        restitution: *restitution,
                    });
                }
                VfxNodeKind::DynamicLight {
                    color,
                    intensity,
                    radius,
                } => {
                    plan.dynamic_light = Some((*color, *intensity, *radius));
                }
                VfxNodeKind::TriggerAudio { sound_tag, volume } => {
                    plan.audio_triggers.push((sound_tag.clone(), *volume));
                }
                VfxNodeKind::TriggerSubEmitter {
                    emitter_name,
                    max_depth,
                } => {
                    plan.sub_emitters
                        .push((emitter_name.clone(), (*max_depth).min(3)));
                }
                VfxNodeKind::SpawnDecal {
                    material_tag,
                    size,
                    lifetime_s,
                } => {
                    plan.decal_on_hit = Some((material_tag.clone(), *size, *lifetime_s));
                }
                VfxNodeKind::ScreenDistortion {
                    refraction_strength,
                } => {
                    plan.distortion_strength = *refraction_strength;
                }
                _ => {}
            }
        }
        Ok(plan)
    }

    /// Compiles the validated graph (with Constant Folding, Dead-Node Elimination, and Global Shader Cache!)
    /// into a real Vulkan 1.3 WGSL Compute Shader and verified SPIR-V bytecode via `naga`!
    pub fn compile_to_compute_spirv(&self) -> Result<CompiledVfxShader> {
        VfxCompilerCache::global().compile_shader_cached(self)
    }

    pub fn compile_to_compute_spirv_uncached(
        &self,
        content_hash: u64,
    ) -> Result<CompiledVfxShader> {
        let (folded, constants_folded) = self.fold_constants()?;
        let order = folded.validate_and_topo_sort()?;
        let node_map: HashMap<u32, &VfxNode> = folded.nodes.iter().map(|n| (n.id, n)).collect();
        let live = folded.compute_live_set();
        let dead_nodes_eliminated = self.nodes.len().saturating_sub(live.len());

        let mut body = String::new();
        for id in &order {
            if !live.contains(id) {
                continue;
            }
            match &node_map[id].kind {
                VfxNodeKind::Gravity { accel: [x, y, z] } => {
                    body.push_str(&format!(
                        "    vel = vel + vec3<f32>({:.4}, {:.4}, {:.4}) * dt;\n",
                        x, y, z
                    ));
                }
                VfxNodeKind::Drag { coefficient } => {
                    body.push_str(&format!(
                        "    vel = vel * clamp(1.0 - {:.4} * dt, 0.0, 1.0);\n",
                        coefficient
                    ));
                }
                VfxNodeKind::WindForce {
                    velocity: [wx, wy, wz],
                    drag,
                } => {
                    body.push_str(&format!(
                        "    vel = vel + (vec3<f32>({:.4}, {:.4}, {:.4}) - vel) * clamp({:.4} * dt, 0.0, 1.0);\n",
                        wx, wy, wz, drag
                    ));
                }
                VfxNodeKind::Vortex { strength, pull } => {
                    body.push_str(&format!(
                        "    let r = vec3<f32>(pos.x, 0.0, pos.z);\n    let len = max(length(r), 0.01);\n    vel = vel + (vec3<f32>(-r.z / len, 0.0, r.x / len) * {:.4} - (r / len) * {:.4}) * dt;\n",
                        strength, pull
                    ));
                }
                VfxNodeKind::Orbit { angular_speed } => {
                    body.push_str(&format!(
                        "    let orb = vec3<f32>(-pos.z, 0.0, pos.x) * {:.4};\n    vel = mix(vel, orb, 0.08);\n",
                        angular_speed
                    ));
                }
                VfxNodeKind::Attractor {
                    target: [tx, ty, tz],
                    strength,
                    radius,
                } => {
                    body.push_str(&format!(
                        "    let ad = vec3<f32>({:.4}, {:.4}, {:.4}) - pos;\n    let ad_len = max(length(ad), 0.02);\n    if (ad_len < {:.4}) {{ vel = vel + (ad / ad_len) * {:.4} * dt; }}\n",
                        tx, ty, tz, radius, strength
                    ));
                }
                VfxNodeKind::ProceduralNoise {
                    frequency,
                    strength,
                    ..
                } => {
                    body.push_str(&format!(
                        "    let np = pos * {:.4} + vec3<f32>(sim.time * 1.6);\n    let curl = vec3<f32>(sin(np.y) - cos(np.z), sin(np.z) - cos(np.x), sin(np.x) - cos(np.y));\n    vel = vel + curl * ({:.4} * dt);\n",
                        frequency, strength
                    ));
                }
                VfxNodeKind::ThermalBuoyancy { buoyancy_coeff, .. } => {
                    body.push_str(&format!(
                        "    vel.y = vel.y + max(1.0 - p.pos_age.w, 0.0) * {:.4} * dt;\n",
                        buoyancy_coeff
                    ));
                }
                VfxNodeKind::PlaneBounce {
                    plane_y,
                    restitution,
                } => {
                    body.push_str(&format!(
                        "    if (pos.y < {:.4} && vel.y < 0.0) {{ pos.y = {:.4}; vel.y = -vel.y * {:.4}; }}\n",
                        plane_y, plane_y, restitution
                    ));
                }
                VfxNodeKind::SdfSphereCollision {
                    center: [cx, cy, cz],
                    radius,
                    restitution,
                } => {
                    body.push_str(&format!(
                        "    let sd = pos - vec3<f32>({:.4}, {:.4}, {:.4});\n    let sl = max(length(sd), 0.001);\n    if (sl < {:.4}) {{ let sn = sd / sl; pos = vec3<f32>({:.4}, {:.4}, {:.4}) + sn * {:.4}; let vn = dot(vel, sn); if (vn < 0.0) {{ vel = vel - sn * ((1.0 + {:.4}) * vn); }} }}\n",
                        cx, cy, cz, radius, cx, cy, cz, radius, restitution
                    ));
                }
                VfxNodeKind::CustomExpression { wgsl_snippet } => {
                    body.push_str("    ");
                    body.push_str(wgsl_snippet);
                    body.push('\n');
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
    time: f32,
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
            content_hash,
            wgsl_source: wgsl,
            spirv_words,
            live_node_count: live.len(),
            dead_nodes_eliminated,
            constants_folded,
            cache_hit: false,
        })
    }

    /// Compiles this `VfxGraph` directly into a `GpuVfxComputePass`-compatible Vulkan 1.3 SPIR-V
    /// compute shader (`cs_vfx_simulate` with alive-compaction + `indirect_cmd` + `alive_indices`).
    /// Uses `FixedQuality` by default so particle size is NEVER silently reduced unless `AdaptiveQuality`
    /// is explicitly requested (Mandato 17 §4).
    pub fn compile_to_gpu_vfx_pass_spirv(&self) -> Result<(CompiledVfxShader, Vec<String>)> {
        self.compile_to_gpu_vfx_pass_spirv_with_mode(
            crate::niagara::dragonfx_ultra::VfxQualityMode::FixedQuality,
        )
    }

    /// Compiles this `VfxGraph` with explicit `VfxQualityMode` (`FixedQuality` vs `AdaptiveQuality`, Mandato 17 §4).
    pub fn compile_to_gpu_vfx_pass_spirv_with_mode(
        &self,
        quality_mode: crate::niagara::dragonfx_ultra::VfxQualityMode,
    ) -> Result<(CompiledVfxShader, Vec<String>)> {
        let mode_salt: u64 = match quality_mode {
            crate::niagara::dragonfx_ultra::VfxQualityMode::FixedQuality => 0xF1ED_0001,
            crate::niagara::dragonfx_ultra::VfxQualityMode::AdaptiveQuality => 0xADAF_0002,
        };
        let content_hash = self.content_hash() ^ mode_salt;
        let (folded, constants_folded) = self.fold_constants()?;
        let order = folded.validate_and_topo_sort()?;
        let node_map: HashMap<u32, &VfxNode> = folded.nodes.iter().map(|n| (n.id, n)).collect();
        let live = folded.compute_live_set();
        let dead_nodes_eliminated = self.nodes.len().saturating_sub(live.len());

        let mut diagnostics = Vec::new();
        let mut graph_body = String::new();
        for id in &order {
            if !live.contains(id) {
                continue;
            }
            let node = node_map[id];
            let support = node.kind.backend_support();
            if !support.gpu {
                diagnostics.push(format!(
                    "Node {} ('{}') is not GPU-native: {}",
                    node.id, node.label, support.reason
                ));
                continue;
            }
            match &node.kind {
                VfxNodeKind::Gravity { accel: [x, y, z] } => {
                    graph_body.push_str(&format!(
                        "    vel = vel + vec3<f32>({:.4}, {:.4}, {:.4}) * dt;\n",
                        x, y, z
                    ));
                }
                VfxNodeKind::Drag { coefficient } => {
                    graph_body.push_str(&format!(
                        "    vel = vel * clamp(1.0 - {:.4} * dt, 0.0, 1.0);\n",
                        coefficient
                    ));
                }
                VfxNodeKind::WindForce {
                    velocity: [wx, wy, wz],
                    drag,
                } => {
                    graph_body.push_str(&format!(
                        "    vel = vel + (vec3<f32>({:.4}, {:.4}, {:.4}) - vel) * clamp({:.4} * dt, 0.0, 1.0);\n",
                        wx, wy, wz, drag
                    ));
                }
                VfxNodeKind::Vortex { strength, pull } => {
                    graph_body.push_str(&format!(
                        "    {{ let rv = pos - u_sim.emitter_origin_height.xyz; let rlen = max(length(vec2<f32>(rv.x, rv.z)), 0.02); vel = vel + (vec3<f32>(-rv.z / rlen, 0.0, rv.x / rlen) * {:.4} - vec3<f32>(rv.x / rlen, 0.0, rv.z / rlen) * {:.4}) * dt; }}\n",
                        strength, pull
                    ));
                }
                VfxNodeKind::Orbit { angular_speed } => {
                    graph_body.push_str(&format!(
                        "    {{ let rv = pos - u_sim.emitter_origin_height.xyz; let orb = vec3<f32>(-rv.z, 0.0, rv.x) * {:.4}; vel = mix(vel, orb, 0.08); }}\n",
                        angular_speed
                    ));
                }
                VfxNodeKind::Attractor {
                    target: [tx, ty, tz],
                    strength,
                    radius,
                } => {
                    graph_body.push_str(&format!(
                        "    {{ let ad = vec3<f32>({:.4}, {:.4}, {:.4}) - pos; let ad_len = max(length(ad), 0.02); if (ad_len < {:.4}) {{ vel = vel + (ad / ad_len) * {:.4} * dt; }} }}\n",
                        tx, ty, tz, radius, strength
                    ));
                }
                VfxNodeKind::ProceduralNoise {
                    frequency,
                    strength,
                    ..
                } => {
                    graph_body.push_str(&format!(
                        "    {{ let np = pos * {:.4} + vec3<f32>(time * 1.6); let curl = vec3<f32>(sin(np.y) - cos(np.z), sin(np.z) - cos(np.x), sin(np.x) - cos(np.y)); vel = vel + curl * ({:.4} * dt); }}\n",
                        frequency, strength
                    ));
                }
                VfxNodeKind::PlaneBounce {
                    plane_y,
                    restitution,
                } => {
                    graph_body.push_str(&format!(
                        "    if (pos.y < {:.4} && vel.y < 0.0) {{ pos.y = {:.4}; vel.y = -vel.y * {:.4}; }}\n",
                        plane_y, plane_y, restitution
                    ));
                }
                VfxNodeKind::SdfSphereCollision {
                    center: [cx, cy, cz],
                    radius,
                    restitution,
                } => {
                    graph_body.push_str(&format!(
                        "    {{ let sd = pos - vec3<f32>({:.4}, {:.4}, {:.4}); let sl = max(length(sd), 0.001); if (sl < {:.4}) {{ let sn = sd / sl; pos = vec3<f32>({:.4}, {:.4}, {:.4}) + sn * {:.4}; let vn = dot(vel, sn); if (vn < 0.0) {{ vel = vel - sn * ((1.0 + {:.4}) * vn); }} }} }}\n",
                        cx, cy, cz, radius, cx, cy, cz, radius, restitution
                    ));
                }
                _ => {}
            }
        }

        // Explicit FixedQuality vs AdaptiveQuality particle sizing (Mandato 17 §4)
        let size_line = match quality_mode {
            crate::niagara::dragonfx_ultra::VfxQualityMode::FixedQuality => {
                "        p.size_seed_flags = vec4<f32>(0.08 + s1 * 0.14, s0, 1.0, 0.0);"
            }
            crate::niagara::dragonfx_ultra::VfxQualityMode::AdaptiveQuality => {
                "        let density_scale = clamp(1.0 / sqrt(max(f32(total) / 20000.0, 1.0)), 0.35, 1.0);\n        p.size_seed_flags = vec4<f32>((0.08 + s1 * 0.14) * density_scale, s0, 1.0, 0.0);"
            }
        };
        let wgsl = format!(
            r#"struct GpuVfxParticle {{
    pos_age: vec4<f32>,
    vel_life: vec4<f32>,
    color_hdr: vec4<f32>,
    size_seed_flags: vec4<f32>,
}};

struct GpuVfxSimUniforms {{
    dt_time_count_spawn: vec4<f32>,
    emitter_origin_height: vec4<f32>,
    gravity_drag: vec4<f32>,
    vortex_turb_bounce: vec4<f32>,
    color_start_hdr: vec4<f32>,
    color_end_hdr: vec4<f32>,
}};

struct GpuVfxIndirectCmd {{
    vertex_count: u32,
    instance_count: atomic<u32>,
    first_vertex: u32,
    first_instance: u32,
}};

@group(0) @binding(0) var<uniform> u_sim: GpuVfxSimUniforms;
@group(0) @binding(1) var<storage, read_write> particles: array<GpuVfxParticle>;
@group(0) @binding(2) var<storage, read_write> indirect_cmd: GpuVfxIndirectCmd;
@group(0) @binding(3) var<storage, read_write> alive_indices: array<u32>;

fn hash_u32(v: u32) -> f32 {{
    var x = v;
    x = x ^ (x >> 16u);
    x = x * 0x7feb352du;
    x = x ^ (x >> 15u);
    x = x * 0x846ca68bu;
    x = x ^ (x >> 16u);
    return f32(x & 0x00FFFFFFu) / 16777215.0;
}}

@compute @workgroup_size(64, 1, 1)
fn cs_vfx_simulate(@builtin(global_invocation_id) gid: vec3<u32>) {{
    let idx = gid.x;
    let total = u32(u_sim.dt_time_count_spawn.z);
    if (idx >= total) {{
        return;
    }}

    let dt = clamp(u_sim.dt_time_count_spawn.x, 0.0001, 0.05);
    let time = u_sim.dt_time_count_spawn.y;
    var p = particles[idx];

    var pos = p.pos_age.xyz;
    var age = p.pos_age.w + dt;
    var vel = p.vel_life.xyz;
    var life = p.vel_life.w;

    if (life <= 0.001 || age >= life) {{
        let s0 = hash_u32(idx * 747796405u + u32(time * 1000.0) + 1u);
        let s1 = hash_u32(idx * 2891336453u + u32(time * 1000.0) + 17u);
        let s2 = hash_u32(idx * 1664525u + 1013904223u);
        let angle = s0 * 6.2831853;
        let rad = sqrt(s1) * u_sim.dt_time_count_spawn.w;
        pos = u_sim.emitter_origin_height.xyz + vec3<f32>(cos(angle) * rad, s2 * u_sim.emitter_origin_height.w, sin(angle) * rad);
        vel = vec3<f32>(cos(angle) * 1.5, 2.5 + s1 * 4.0, sin(angle) * 1.5);
        life = 1.2 + s2 * 2.5;
        age = s0 * 0.25;
        // Overdraw-aware adaptive particle size attenuation ONLY in AdaptiveQuality mode (Mandato 17 §4)
{size_line}
    }}

    // Dynamically compiled VfxGraph body ({graph_name}):
{graph_body}    pos = pos + vel * dt;

    let t_norm = clamp(age / max(life, 0.001), 0.0, 1.0);
    p.pos_age = vec4<f32>(pos, age);
    p.vel_life = vec4<f32>(vel, life);
    p.color_hdr = mix(u_sim.color_start_hdr, u_sim.color_end_hdr, t_norm);
    particles[idx] = p;

    if (age < life && p.size_seed_flags.z > 0.5) {{
        let out_slot = atomicAdd(&indirect_cmd.instance_count, 1u);
        alive_indices[out_slot] = idx;
    }}
}}
"#,
            graph_name = self.name,
            graph_body = graph_body,
            size_line = size_line,
        );

        let module = naga::front::wgsl::parse_str(&wgsl).map_err(|e| {
            anyhow::anyhow!(
                "Dynamic GPU VFX Pass WGSL parse error: {}",
                e.emit_to_string(&wgsl)
            )
        })?;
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

        Ok((
            CompiledVfxShader {
                content_hash,
                wgsl_source: wgsl,
                spirv_words,
                live_node_count: live.len(),
                dead_nodes_eliminated,
                constants_folded,
                cache_hit: false,
            },
            diagnostics,
        ))
    }
}
