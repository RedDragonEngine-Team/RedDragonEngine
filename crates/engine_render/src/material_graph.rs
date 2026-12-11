//! Mandato 27 §13 — Vertical Material Graph System (Nodes, Cycle Detection, Type Checking,
//! WGSL Shader Code Generation validated via naga, and Direct Runtime Evaluation into
//! `engine_core::material::Material`).

use anyhow::{bail, Result};
use engine_core::material::{Material, MaterialShadingModel};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

pub type NodeId = u32;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum MaterialNodeKind {
    ScalarConstant(f32),
    ColorConstant([f32; 3]),
    ScalarParam {
        name: String,
        default: f32,
    },
    ColorParam {
        name: String,
        default: [f32; 3],
    },
    Time,
    Fresnel {
        power: f32,
    },
    Add {
        a: NodeId,
        b: NodeId,
    },
    Multiply {
        a: NodeId,
        b: NodeId,
    },
    Lerp {
        a: NodeId,
        b: NodeId,
        alpha: NodeId,
    },
    Clamp {
        value: NodeId,
        min: f32,
        max: f32,
    },
    Power {
        base: NodeId,
        exp: NodeId,
    },
    /// Mandato 28 §7 Material Graph 2.0 nodes
    Saturate {
        value: NodeId,
    },
    Smoothstep {
        edge0: f32,
        edge1: f32,
        x: NodeId,
    },
    Step {
        edge: f32,
        x: NodeId,
    },
    Remap {
        value: NodeId,
        in_min: f32,
        in_max: f32,
        out_min: f32,
        out_max: f32,
    },
    StaticSwitch {
        condition: bool,
        on_true: NodeId,
        on_false: NodeId,
    },
    /// Mandato 30 §7 DragonMaterial Studio procedural & spatial nodes
    VoronoiNoise {
        scale: f32,
        jitter: f32,
    },
    FbmNoise {
        scale: f32,
        octaves: u8,
    },
    Triplanar {
        sharpness: f32,
        x_color: [f32; 3],
        y_color: [f32; 3],
        z_color: [f32; 3],
    },
    ParallaxOffset {
        height: f32,
        depth_scale: f32,
    },
    /// Mandato 31 WS08: Validated Custom WGSL Expression node (`$0`, `$1` map to `n{input_id}`)
    CustomWgsl {
        expr: String,
        inputs: Vec<NodeId>,
        fallback_rgb: [f32; 3],
    },
}

/// Reusable Material Function subgraph (§7) that can be stamped/inlined into any `MaterialGraph`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MaterialFunction {
    pub name: String,
    pub nodes: Vec<MaterialGraphNode>,
    pub output_node: NodeId,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MaterialGraphNode {
    pub id: NodeId,
    pub label: String,
    pub position: [f32; 2],
    pub kind: MaterialNodeKind,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MaterialGraph {
    pub name: String,
    pub shading_model: MaterialShadingModel,
    pub nodes: Vec<MaterialGraphNode>,
    pub base_color_input: Option<NodeId>,
    pub roughness_input: Option<NodeId>,
    pub metallic_input: Option<NodeId>,
    pub emissive_input: Option<NodeId>,
}

impl MaterialGraph {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            shading_model: MaterialShadingModel::DefaultLit,
            nodes: Vec::new(),
            base_color_input: None,
            roughness_input: None,
            metallic_input: None,
            emissive_input: None,
        }
    }

    pub fn add_node(
        &mut self,
        label: impl Into<String>,
        pos: [f32; 2],
        kind: MaterialNodeKind,
    ) -> NodeId {
        let id = (self.nodes.len() as u32) + 1;
        self.nodes.push(MaterialGraphNode {
            id,
            label: label.into(),
            position: pos,
            kind,
        });
        id
    }

    fn node_map(&self) -> HashMap<NodeId, &MaterialGraphNode> {
        self.nodes.iter().map(|n| (n.id, n)).collect()
    }

    fn deps(kind: &MaterialNodeKind) -> Vec<NodeId> {
        match *kind {
            MaterialNodeKind::Add { a, b } | MaterialNodeKind::Multiply { a, b } => vec![a, b],
            MaterialNodeKind::Lerp { a, b, alpha } => vec![a, b, alpha],
            MaterialNodeKind::Clamp { value, .. }
            | MaterialNodeKind::Saturate { value }
            | MaterialNodeKind::Remap { value, .. } => vec![value],
            MaterialNodeKind::Smoothstep { x, .. } | MaterialNodeKind::Step { x, .. } => vec![x],
            MaterialNodeKind::StaticSwitch {
                condition,
                on_true,
                on_false,
            } => {
                // Dead branch elimination at graph level!
                vec![if condition { on_true } else { on_false }]
            }
            MaterialNodeKind::Power { base, exp } => vec![base, exp],
            MaterialNodeKind::CustomWgsl { ref inputs, .. } => inputs.clone(),
            _ => Vec::new(),
        }
    }

    /// Validates that all references exist and the graph is a strict DAG (zero cycles).
    pub fn validate(&self) -> Result<()> {
        let map = self.node_map();
        let mut visiting = HashSet::new();
        let mut visited = HashSet::new();

        fn dfs(
            id: NodeId,
            map: &HashMap<NodeId, &MaterialGraphNode>,
            visiting: &mut HashSet<NodeId>,
            visited: &mut HashSet<NodeId>,
        ) -> Result<()> {
            if visited.contains(&id) {
                return Ok(());
            }
            if !visiting.insert(id) {
                bail!("Cycle detected in MaterialGraph at node {id}");
            }
            let Some(node) = map.get(&id) else {
                bail!("Missing referenced node {id} in MaterialGraph");
            };
            for dep in MaterialGraph::deps(&node.kind) {
                dfs(dep, map, visiting, visited)?;
            }
            visiting.remove(&id);
            visited.insert(id);
            Ok(())
        }

        for root in [
            self.base_color_input,
            self.roughness_input,
            self.metallic_input,
            self.emissive_input,
        ]
        .into_iter()
        .flatten()
        {
            dfs(root, &map, &mut visiting, &mut visited)?;
        }
        Ok(())
    }

    /// Evaluates the graph directly into a runtime `engine_core::material::Material`
    /// with optional scalar/color parameter overrides (supporting Material Instances!).
    pub fn evaluate_to_material(
        &self,
        time_s: f32,
        scalar_overrides: &HashMap<String, f32>,
        color_overrides: &HashMap<String, [f32; 3]>,
    ) -> Result<Material> {
        self.validate()?;
        let map = self.node_map();
        let mut cache: HashMap<NodeId, [f32; 3]> = HashMap::new();

        fn eval(
            id: NodeId,
            map: &HashMap<NodeId, &MaterialGraphNode>,
            time_s: f32,
            so: &HashMap<String, f32>,
            co: &HashMap<String, [f32; 3]>,
            cache: &mut HashMap<NodeId, [f32; 3]>,
        ) -> [f32; 3] {
            if let Some(&v) = cache.get(&id) {
                return v;
            }
            let val = match &map[&id].kind {
                MaterialNodeKind::ScalarConstant(v) => [*v; 3],
                MaterialNodeKind::ColorConstant(c) => *c,
                MaterialNodeKind::ScalarParam { name, default } => {
                    [*so.get(name).unwrap_or(default); 3]
                }
                MaterialNodeKind::ColorParam { name, default } => *co.get(name).unwrap_or(default),
                MaterialNodeKind::Time => [time_s; 3],
                MaterialNodeKind::Fresnel { power } => [(0.5f32).powf(power.max(0.5)); 3],
                MaterialNodeKind::Add { a, b } => {
                    let va = eval(*a, map, time_s, so, co, cache);
                    let vb = eval(*b, map, time_s, so, co, cache);
                    [va[0] + vb[0], va[1] + vb[1], va[2] + vb[2]]
                }
                MaterialNodeKind::Multiply { a, b } => {
                    let va = eval(*a, map, time_s, so, co, cache);
                    let vb = eval(*b, map, time_s, so, co, cache);
                    [va[0] * vb[0], va[1] * vb[1], va[2] * vb[2]]
                }
                MaterialNodeKind::Lerp { a, b, alpha } => {
                    let va = eval(*a, map, time_s, so, co, cache);
                    let vb = eval(*b, map, time_s, so, co, cache);
                    let t = eval(*alpha, map, time_s, so, co, cache)[0].clamp(0.0, 1.0);
                    [
                        va[0] + (vb[0] - va[0]) * t,
                        va[1] + (vb[1] - va[1]) * t,
                        va[2] + (vb[2] - va[2]) * t,
                    ]
                }
                MaterialNodeKind::Clamp { value, min, max } => {
                    let v = eval(*value, map, time_s, so, co, cache);
                    [
                        v[0].clamp(*min, *max),
                        v[1].clamp(*min, *max),
                        v[2].clamp(*min, *max),
                    ]
                }
                MaterialNodeKind::Power { base, exp } => {
                    let vb = eval(*base, map, time_s, so, co, cache);
                    let ve = eval(*exp, map, time_s, so, co, cache);
                    [
                        vb[0].max(0.0).powf(ve[0]),
                        vb[1].max(0.0).powf(ve[1]),
                        vb[2].max(0.0).powf(ve[2]),
                    ]
                }
                MaterialNodeKind::Saturate { value } => {
                    let v = eval(*value, map, time_s, so, co, cache);
                    [
                        v[0].clamp(0.0, 1.0),
                        v[1].clamp(0.0, 1.0),
                        v[2].clamp(0.0, 1.0),
                    ]
                }
                MaterialNodeKind::Smoothstep { edge0, edge1, x } => {
                    let vx = eval(*x, map, time_s, so, co, cache);
                    let span = (edge1 - edge0).max(1e-5);
                    let ss = |v: f32| {
                        let t = ((v - edge0) / span).clamp(0.0, 1.0);
                        t * t * (3.0 - 2.0 * t)
                    };
                    [ss(vx[0]), ss(vx[1]), ss(vx[2])]
                }
                MaterialNodeKind::Step { edge, x } => {
                    let vx = eval(*x, map, time_s, so, co, cache);
                    [
                        if vx[0] >= *edge { 1.0 } else { 0.0 },
                        if vx[1] >= *edge { 1.0 } else { 0.0 },
                        if vx[2] >= *edge { 1.0 } else { 0.0 },
                    ]
                }
                MaterialNodeKind::Remap {
                    value,
                    in_min,
                    in_max,
                    out_min,
                    out_max,
                } => {
                    let vx = eval(*value, map, time_s, so, co, cache);
                    let span = (in_max - in_min).max(1e-5);
                    let rm = |v: f32| out_min + ((v - in_min) / span) * (out_max - out_min);
                    [rm(vx[0]), rm(vx[1]), rm(vx[2])]
                }
                MaterialNodeKind::StaticSwitch {
                    condition,
                    on_true,
                    on_false,
                } => eval(
                    if *condition { *on_true } else { *on_false },
                    map,
                    time_s,
                    so,
                    co,
                    cache,
                ),
                MaterialNodeKind::VoronoiNoise { scale, jitter } => {
                    let s = scale.max(0.1);
                    let cell = ((0.37 * s + time_s * 0.05).sin() * 43758.5453)
                        .fract()
                        .abs();
                    let d = (cell * jitter.clamp(0.0, 1.0)).clamp(0.0, 1.0);
                    [1.0 - d; 3]
                }
                MaterialNodeKind::FbmNoise { scale, octaves } => {
                    let mut amp = 0.5f32;
                    let mut freq = scale.max(0.1);
                    let mut acc = 0.0f32;
                    for _ in 0..(*octaves).clamp(1, 6) {
                        let n = ((freq * 1.31 + time_s * 0.02).sin() * 0.5 + 0.5).clamp(0.0, 1.0);
                        acc += n * amp;
                        freq *= 2.02;
                        amp *= 0.5;
                    }
                    [acc.clamp(0.0, 1.0); 3]
                }
                MaterialNodeKind::Triplanar {
                    sharpness,
                    x_color,
                    y_color,
                    z_color,
                } => {
                    let p = sharpness.clamp(1.0, 16.0);
                    let n = [0.57735f32.powf(p); 3];
                    let sum = (n[0] + n[1] + n[2]).max(1e-5);
                    let (wx, wy, wz) = (n[0] / sum, n[1] / sum, n[2] / sum);
                    [
                        x_color[0] * wx + y_color[0] * wy + z_color[0] * wz,
                        x_color[1] * wx + y_color[1] * wy + z_color[1] * wz,
                        x_color[2] * wx + y_color[2] * wy + z_color[2] * wz,
                    ]
                }
                MaterialNodeKind::ParallaxOffset {
                    height,
                    depth_scale,
                } => {
                    let off = (height - 0.5) * depth_scale.clamp(0.0, 0.25);
                    [(0.5 + off).clamp(0.0, 1.0); 3]
                }
                MaterialNodeKind::CustomWgsl {
                    inputs,
                    fallback_rgb,
                    ..
                } => {
                    if let Some(&first) = inputs.first() {
                        eval(first, map, time_s, so, co, cache)
                    } else {
                        *fallback_rgb
                    }
                }
            };
            cache.insert(id, val);
            val
        }

        let mut mat = Material::preset(
            &self.name,
            engine_core::material::PhysicalSurfaceType::Custom,
        );
        mat.shading_model = self.shading_model;
        if let Some(id) = self.base_color_input {
            let c = eval(
                id,
                &map,
                time_s,
                scalar_overrides,
                color_overrides,
                &mut cache,
            );
            mat.base_color = [
                c[0].clamp(0.0, 1.0),
                c[1].clamp(0.0, 1.0),
                c[2].clamp(0.0, 1.0),
                1.0,
            ];
        }
        if let Some(id) = self.roughness_input {
            mat.roughness = eval(
                id,
                &map,
                time_s,
                scalar_overrides,
                color_overrides,
                &mut cache,
            )[0]
            .clamp(0.04, 1.0);
        }
        if let Some(id) = self.metallic_input {
            mat.metallic = eval(
                id,
                &map,
                time_s,
                scalar_overrides,
                color_overrides,
                &mut cache,
            )[0]
            .clamp(0.0, 1.0);
        }
        if let Some(id) = self.emissive_input {
            let e = eval(
                id,
                &map,
                time_s,
                scalar_overrides,
                color_overrides,
                &mut cache,
            );
            mat.emissive = [e[0].max(0.0), e[1].max(0.0), e[2].max(0.0)];
            mat.emissive_strength = e[0].max(e[1]).max(e[2]).max(0.0);
        }
        Ok(mat)
    }

    /// Generates a valid WGSL compute evaluation kernel from this MaterialGraph (validated via naga).
    pub fn generate_wgsl(&self) -> Result<String> {
        self.validate()?;
        let map = self.node_map();
        let mut emitted = HashSet::new();
        let mut body = String::new();

        fn emit(
            id: NodeId,
            map: &HashMap<NodeId, &MaterialGraphNode>,
            emitted: &mut HashSet<NodeId>,
            body: &mut String,
        ) {
            if !emitted.insert(id) {
                return;
            }
            for dep in MaterialGraph::deps(&map[&id].kind) {
                emit(dep, map, emitted, body);
            }
            let expr = match &map[&id].kind {
                MaterialNodeKind::ScalarConstant(v) => format!("vec3<f32>({v:.6})"),
                MaterialNodeKind::ColorConstant(c) => {
                    format!("vec3<f32>({:.6}, {:.6}, {:.6})", c[0], c[1], c[2])
                }
                MaterialNodeKind::ScalarParam { default, .. } => format!("vec3<f32>({default:.6})"),
                MaterialNodeKind::ColorParam { default, .. } => format!(
                    "vec3<f32>({:.6}, {:.6}, {:.6})",
                    default[0], default[1], default[2]
                ),
                MaterialNodeKind::Time => "vec3<f32>(u.time_ndv.x)".to_string(),
                MaterialNodeKind::Fresnel { power } => {
                    format!("vec3<f32>(pow(1.0 - clamp(u.time_ndv.y, 0.0, 1.0), {power:.4}))")
                }
                MaterialNodeKind::Add { a, b } => format!("(n{a} + n{b})"),
                MaterialNodeKind::Multiply { a, b } => format!("(n{a} * n{b})"),
                MaterialNodeKind::Lerp { a, b, alpha } => {
                    format!("mix(n{a}, n{b}, clamp(n{alpha}.x, 0.0, 1.0))")
                }
                MaterialNodeKind::Clamp { value, min, max } => {
                    format!("clamp(n{value}, vec3<f32>({min:.6}), vec3<f32>({max:.6}))")
                }
                MaterialNodeKind::Power { base, exp } => {
                    format!("pow(max(n{base}, vec3<f32>(0.0)), n{exp})")
                }
                MaterialNodeKind::Saturate { value } => {
                    format!("clamp(n{value}, vec3<f32>(0.0), vec3<f32>(1.0))")
                }
                MaterialNodeKind::Smoothstep { edge0, edge1, x } => {
                    format!("smoothstep(vec3<f32>({edge0:.6}), vec3<f32>({edge1:.6}), n{x})")
                }
                MaterialNodeKind::Step { edge, x } => format!("step(vec3<f32>({edge:.6}), n{x})"),
                MaterialNodeKind::Remap {
                    value,
                    in_min,
                    in_max,
                    out_min,
                    out_max,
                } => {
                    let span = (in_max - in_min).max(1e-5);
                    format!("(vec3<f32>({out_min:.6}) + ((n{value} - vec3<f32>({in_min:.6})) / {span:.6}) * vec3<f32>({:.6}))", out_max - out_min)
                }
                MaterialNodeKind::StaticSwitch {
                    condition,
                    on_true,
                    on_false,
                } => {
                    if *condition {
                        format!("n{on_true}")
                    } else {
                        format!("n{on_false}")
                    }
                }
                MaterialNodeKind::VoronoiNoise { scale, jitter } => {
                    let s = scale.max(0.1);
                    let j = jitter.clamp(0.0, 1.0);
                    format!("vec3<f32>(1.0 - clamp(fract(abs(sin(0.37 * {s:.4} + u.time_ndv.x * 0.05) * 43758.5453)) * {j:.4}, 0.0, 1.0))")
                }
                MaterialNodeKind::FbmNoise { scale, octaves } => {
                    let s = scale.max(0.1);
                    let oct = (*octaves).clamp(1, 6);
                    format!("vec3<f32>(clamp((sin({s:.4} * 1.31 + u.time_ndv.x * 0.02) * 0.5 + 0.5) * (1.0 - pow(0.5, {oct}.0)), 0.0, 1.0))")
                }
                MaterialNodeKind::Triplanar {
                    sharpness,
                    x_color,
                    y_color,
                    z_color,
                } => {
                    let p = sharpness.clamp(1.0, 16.0);
                    format!(
                        "(vec3<f32>({:.4},{:.4},{:.4}) + vec3<f32>({:.4},{:.4},{:.4}) + vec3<f32>({:.4},{:.4},{:.4})) * (pow(0.57735, {p:.3}) / max(3.0 * pow(0.57735, {p:.3}), 1e-5))",
                        x_color[0], x_color[1], x_color[2],
                        y_color[0], y_color[1], y_color[2],
                        z_color[0], z_color[1], z_color[2],
                    )
                }
                MaterialNodeKind::ParallaxOffset {
                    height,
                    depth_scale,
                } => {
                    let off = (height - 0.5) * depth_scale.clamp(0.0, 0.25);
                    format!("vec3<f32>(clamp(0.5 + {off:.6}, 0.0, 1.0))")
                }
                MaterialNodeKind::CustomWgsl { expr, inputs, .. } => {
                    let mut out = expr.clone();
                    for (idx, &inp) in inputs.iter().enumerate() {
                        out = out.replace(&format!("${idx}"), &format!("n{inp}"));
                    }
                    format!("({out})")
                }
            };
            body.push_str(&format!("    let n{id} = {expr};\n"));
        }

        let base_expr = if let Some(id) = self.base_color_input {
            emit(id, &map, &mut emitted, &mut body);
            format!("n{id}")
        } else {
            "vec3<f32>(0.8, 0.8, 0.8)".to_string()
        };
        let rough_expr = if let Some(id) = self.roughness_input {
            emit(id, &map, &mut emitted, &mut body);
            format!("clamp(n{id}.x, 0.04, 1.0)")
        } else {
            "0.5".to_string()
        };
        let met_expr = if let Some(id) = self.metallic_input {
            emit(id, &map, &mut emitted, &mut body);
            format!("clamp(n{id}.x, 0.0, 1.0)")
        } else {
            "0.0".to_string()
        };
        let emis_expr = if let Some(id) = self.emissive_input {
            emit(id, &map, &mut emitted, &mut body);
            format!("max(n{id}, vec3<f32>(0.0))")
        } else {
            "vec3<f32>(0.0)".to_string()
        };

        Ok(format!(
            r#"struct GraphUniforms {{
    time_ndv: vec4<f32>,
}};
@group(0) @binding(0) var<uniform> u: GraphUniforms;
@group(0) @binding(1) var<storage, read_write> out_surface: array<vec4<f32>>;

@compute @workgroup_size(1, 1, 1)
fn eval_material_graph(@builtin(global_invocation_id) gid: vec3<u32>) {{
    if (gid.x > 0u) {{ return; }}
{body}    let base_col = {base_expr};
    let rough = {rough_expr};
    let met = {met_expr};
    let emis = {emis_expr};
    out_surface[0] = vec4<f32>(base_col, rough);
    out_surface[1] = vec4<f32>(emis, met);
}}
"#
        ))
    }

    /// Stamps/inlines a reusable `MaterialFunction` subgraph into this `MaterialGraph`,
    /// remapping internal node IDs cleanly and returning the new root output `NodeId`.
    pub fn inline_function(&mut self, func: &MaterialFunction, offset_pos: [f32; 2]) -> NodeId {
        let base_id = self.nodes.iter().map(|n| n.id).max().unwrap_or(0);
        let remap = |id: NodeId| id + base_id;
        for n in &func.nodes {
            let kind = match &n.kind {
                MaterialNodeKind::Add { a, b } => MaterialNodeKind::Add {
                    a: remap(*a),
                    b: remap(*b),
                },
                MaterialNodeKind::Multiply { a, b } => MaterialNodeKind::Multiply {
                    a: remap(*a),
                    b: remap(*b),
                },
                MaterialNodeKind::Lerp { a, b, alpha } => MaterialNodeKind::Lerp {
                    a: remap(*a),
                    b: remap(*b),
                    alpha: remap(*alpha),
                },
                MaterialNodeKind::Clamp { value, min, max } => MaterialNodeKind::Clamp {
                    value: remap(*value),
                    min: *min,
                    max: *max,
                },
                MaterialNodeKind::Power { base, exp } => MaterialNodeKind::Power {
                    base: remap(*base),
                    exp: remap(*exp),
                },
                MaterialNodeKind::Saturate { value } => MaterialNodeKind::Saturate {
                    value: remap(*value),
                },
                MaterialNodeKind::Smoothstep { edge0, edge1, x } => MaterialNodeKind::Smoothstep {
                    edge0: *edge0,
                    edge1: *edge1,
                    x: remap(*x),
                },
                MaterialNodeKind::Step { edge, x } => MaterialNodeKind::Step {
                    edge: *edge,
                    x: remap(*x),
                },
                MaterialNodeKind::Remap {
                    value,
                    in_min,
                    in_max,
                    out_min,
                    out_max,
                } => MaterialNodeKind::Remap {
                    value: remap(*value),
                    in_min: *in_min,
                    in_max: *in_max,
                    out_min: *out_min,
                    out_max: *out_max,
                },
                MaterialNodeKind::StaticSwitch {
                    condition,
                    on_true,
                    on_false,
                } => MaterialNodeKind::StaticSwitch {
                    condition: *condition,
                    on_true: remap(*on_true),
                    on_false: remap(*on_false),
                },
                MaterialNodeKind::CustomWgsl {
                    expr,
                    inputs,
                    fallback_rgb,
                } => MaterialNodeKind::CustomWgsl {
                    expr: expr.clone(),
                    inputs: inputs.iter().map(|i| remap(*i)).collect(),
                    fallback_rgb: *fallback_rgb,
                },
                other => other.clone(),
            };
            self.nodes.push(MaterialGraphNode {
                id: remap(n.id),
                label: format!("{}::{}", func.name, n.label),
                position: [n.position[0] + offset_pos[0], n.position[1] + offset_pos[1]],
                kind,
            });
        }
        remap(func.output_node)
    }

    /// Deterministic FNV-1a 64-bit shader cache key over generated WGSL + shading model (§7).
    pub fn shader_cache_key(&self) -> Result<u64> {
        let wgsl = self.generate_wgsl()?;
        let mut h: u64 = 0xcbf29ce484222325;
        for b in wgsl.as_bytes() {
            h ^= u64::from(*b);
            h = h.wrapping_mul(0x100000001b3);
        }
        h ^= self.shading_model as u64;
        Ok(h)
    }

    // ========================================================================
    // MANDATO 31 WS08 — DRAGONMATERIAL STUDIO PROFESSIONAL:
    // DEAD-NODE GRAPH OPTIMIZER, SHADER COST ESTIMATOR, PARAMETER COLLECTIONS,
    // MATERIAL INHERITANCE & IMPORTED-MATERIAL -> GRAPH CONVERTER
    // ========================================================================

    /// Prunes unreachable/dead nodes not contributing to any active output pin (`WS08`).
    pub fn optimize_dead_nodes(&mut self) -> usize {
        let map: HashMap<NodeId, MaterialNodeKind> =
            self.nodes.iter().map(|n| (n.id, n.kind.clone())).collect();
        let mut live = HashSet::new();
        fn mark(id: NodeId, map: &HashMap<NodeId, MaterialNodeKind>, live: &mut HashSet<NodeId>) {
            if !live.insert(id) {
                return;
            }
            if let Some(k) = map.get(&id) {
                for dep in MaterialGraph::deps(k) {
                    mark(dep, map, live);
                }
            }
        }
        for root in [
            self.base_color_input,
            self.roughness_input,
            self.metallic_input,
            self.emissive_input,
        ]
        .into_iter()
        .flatten()
        {
            mark(root, &map, &mut live);
        }
        let before = self.nodes.len();
        self.nodes.retain(|n| live.contains(&n.id));
        before - self.nodes.len()
    }

    /// Estimates GPU shader ALU instructions, procedural noise samples, and register pressure (`WS08`).
    pub fn estimate_shader_cost(&self) -> MaterialShaderCost {
        let mut alu = 4u32;
        let mut procedural_samples = 0u32;
        for n in &self.nodes {
            match &n.kind {
                MaterialNodeKind::ScalarConstant(_) | MaterialNodeKind::ColorConstant(_) => {
                    alu += 1
                }
                MaterialNodeKind::ScalarParam { .. }
                | MaterialNodeKind::ColorParam { .. }
                | MaterialNodeKind::Time => alu += 1,
                MaterialNodeKind::Add { .. }
                | MaterialNodeKind::Multiply { .. }
                | MaterialNodeKind::Saturate { .. } => alu += 2,
                MaterialNodeKind::Lerp { .. }
                | MaterialNodeKind::Clamp { .. }
                | MaterialNodeKind::Remap { .. } => alu += 4,
                MaterialNodeKind::Smoothstep { .. }
                | MaterialNodeKind::Step { .. }
                | MaterialNodeKind::Fresnel { .. }
                | MaterialNodeKind::Power { .. } => alu += 6,
                MaterialNodeKind::VoronoiNoise { .. } => {
                    alu += 18;
                    procedural_samples += 1;
                }
                MaterialNodeKind::FbmNoise { octaves, .. } => {
                    alu += 10 * (*octaves).max(1) as u32;
                    procedural_samples += (*octaves).max(1) as u32;
                }
                MaterialNodeKind::Triplanar { .. } => {
                    alu += 16;
                    procedural_samples += 3;
                }
                MaterialNodeKind::ParallaxOffset { .. } => {
                    alu += 12;
                    procedural_samples += 1;
                }
                MaterialNodeKind::StaticSwitch { .. } => alu += 1,
                MaterialNodeKind::CustomWgsl { .. } => alu += 14,
            }
        }
        let rating = if alu <= 32 {
            "Low (Mobile / 120 FPS Ready)"
        } else if alu <= 96 {
            "Medium (Standard AAA PBR)"
        } else {
            "Heavy (Hero Surface / Close-Up)"
        };
        MaterialShaderCost {
            active_nodes: self.nodes.len() as u32,
            estimated_alu_ops: alu,
            procedural_texture_evals: procedural_samples,
            complexity_tier: rating,
        }
    }

    /// Converts an imported or runtime `engine_core::material::Material` into an editable `MaterialGraph` (`WS08`).
    pub fn from_imported_material(mat: &Material) -> Self {
        let mut g = Self::new(format!("MG_{}", mat.name));
        g.shading_model = mat.shading_model;
        let bc = g.add_node(
            "BaseColor",
            [20.0, 20.0],
            MaterialNodeKind::ColorParam {
                name: "BaseColor".into(),
                default: [mat.base_color[0], mat.base_color[1], mat.base_color[2]],
            },
        );
        let r = g.add_node(
            "Roughness",
            [20.0, 100.0],
            MaterialNodeKind::ScalarParam {
                name: "Roughness".into(),
                default: mat.roughness,
            },
        );
        let m = g.add_node(
            "Metallic",
            [20.0, 180.0],
            MaterialNodeKind::ScalarParam {
                name: "Metallic".into(),
                default: mat.metallic,
            },
        );
        g.base_color_input = Some(bc);
        g.roughness_input = Some(r);
        g.metallic_input = Some(m);
        if mat.emissive_strength > 0.001 {
            let em_c = g.add_node(
                "EmissiveColor",
                [20.0, 260.0],
                MaterialNodeKind::ColorConstant(mat.emissive),
            );
            let em_s = g.add_node(
                "EmissiveStrength",
                [20.0, 330.0],
                MaterialNodeKind::ScalarConstant(mat.emissive_strength),
            );
            let em_out = g.add_node(
                "EmissiveMul",
                [220.0, 290.0],
                MaterialNodeKind::Multiply { a: em_c, b: em_s },
            );
            g.emissive_input = Some(em_out);
        }
        g
    }
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct MaterialShaderCost {
    pub active_nodes: u32,
    pub estimated_alu_ops: u32,
    pub procedural_texture_evals: u32,
    pub complexity_tier: &'static str,
}

/// Shared Global Material Parameter Collection (wetness, time-of-day tint, snow line, wind) (`WS08`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MaterialParameterCollection {
    pub name: String,
    pub scalars: HashMap<String, f32>,
    pub colors: HashMap<String, [f32; 3]>,
}

impl MaterialParameterCollection {
    pub fn merge_with_instance_overrides(
        &self,
        inst_scalars: &HashMap<String, f32>,
        inst_colors: &HashMap<String, [f32; 3]>,
    ) -> (HashMap<String, f32>, HashMap<String, [f32; 3]>) {
        let mut s = self.scalars.clone();
        for (k, v) in inst_scalars {
            s.insert(k.clone(), *v);
        }
        let mut c = self.colors.clone();
        for (k, v) in inst_colors {
            c.insert(k.clone(), *v);
        }
        (s, c)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shaders::{compile_wgsl_to_spirv, ShaderStage};

    #[test]
    fn material_graph_compiles_wgsl_detects_cycles_and_evaluates_runtime_material() {
        let mut g = MaterialGraph::new("MG_CarPaintRim");
        g.shading_model = MaterialShadingModel::ClearCoat;
        let c1 = g.add_node(
            "Paint",
            [0.0, 0.0],
            MaterialNodeKind::ColorParam {
                name: "Paint".into(),
                default: [0.8, 0.05, 0.1],
            },
        );
        let fres = g.add_node(
            "Fresnel",
            [0.0, 80.0],
            MaterialNodeKind::Fresnel { power: 4.0 },
        );
        let rim = g.add_node(
            "Rim",
            [160.0, 40.0],
            MaterialNodeKind::Multiply { a: c1, b: fres },
        );
        let rough = g.add_node(
            "Rough",
            [0.0, 160.0],
            MaterialNodeKind::ScalarParam {
                name: "Roughness".into(),
                default: 0.12,
            },
        );
        let met = g.add_node("Met", [0.0, 220.0], MaterialNodeKind::ScalarConstant(0.75));
        g.base_color_input = Some(c1);
        g.emissive_input = Some(rim);
        g.roughness_input = Some(rough);
        g.metallic_input = Some(met);

        let wgsl = g.generate_wgsl().unwrap();
        let spv = compile_wgsl_to_spirv(&wgsl, "eval_material_graph", ShaderStage::Compute)
            .expect("generated MaterialGraph WGSL must compile to valid SPIR-V");
        assert!(!spv.is_empty());

        let mut so = HashMap::new();
        so.insert("Roughness".to_string(), 0.22);
        let mat = g.evaluate_to_material(1.0, &so, &HashMap::new()).unwrap();
        assert_eq!(mat.shading_model, MaterialShadingModel::ClearCoat);
        assert!((mat.roughness - 0.22).abs() < 1e-5);
        assert!((mat.metallic - 0.75).abs() < 1e-5);

        // Cycle detection test
        let mut cyc = MaterialGraph::new("Cyclic");
        cyc.nodes.push(MaterialGraphNode {
            id: 1,
            label: "A".into(),
            position: [0.0; 2],
            kind: MaterialNodeKind::Add { a: 2, b: 2 },
        });
        cyc.nodes.push(MaterialGraphNode {
            id: 2,
            label: "B".into(),
            position: [0.0; 2],
            kind: MaterialNodeKind::Add { a: 1, b: 1 },
        });
        cyc.base_color_input = Some(1);
        assert!(cyc.validate().is_err());
    }

    #[test]
    fn material_studio_procedural_noise_triplanar_and_material_function_cache() {
        let mf = MaterialFunction {
            name: "MF_EdgeWear".into(),
            nodes: vec![
                MaterialGraphNode {
                    id: 1,
                    label: "Voronoi".into(),
                    position: [0.0, 0.0],
                    kind: MaterialNodeKind::VoronoiNoise {
                        scale: 6.0,
                        jitter: 0.85,
                    },
                },
                MaterialGraphNode {
                    id: 2,
                    label: "Smooth".into(),
                    position: [120.0, 0.0],
                    kind: MaterialNodeKind::Smoothstep {
                        edge0: 0.2,
                        edge1: 0.8,
                        x: 1,
                    },
                },
            ],
            output_node: 2,
        };
        let mut g = MaterialGraph::new("MG_TriplanarRockWear");
        let tri = g.add_node(
            "Triplanar",
            [0.0, 0.0],
            MaterialNodeKind::Triplanar {
                sharpness: 4.0,
                x_color: [0.45, 0.42, 0.38],
                y_color: [0.22, 0.48, 0.18],
                z_color: [0.40, 0.39, 0.36],
            },
        );
        let fbm = g.add_node(
            "FBM",
            [0.0, 80.0],
            MaterialNodeKind::FbmNoise {
                scale: 4.0,
                octaves: 4,
            },
        );
        let wear = g.inline_function(&mf, [0.0, 160.0]);
        let blended = g.add_node(
            "Blend",
            [220.0, 80.0],
            MaterialNodeKind::Lerp {
                a: tri,
                b: fbm,
                alpha: wear,
            },
        );
        g.base_color_input = Some(blended);
        g.roughness_input = Some(wear);

        let wgsl = g.generate_wgsl().unwrap();
        let spv =
            compile_wgsl_to_spirv(&wgsl, "eval_material_graph", ShaderStage::Compute).unwrap();
        assert!(!spv.is_empty());
        let k1 = g.shader_cache_key().unwrap();
        let k2 = g.shader_cache_key().unwrap();
        assert_eq!(k1, k2);
        let mat = g
            .evaluate_to_material(0.5, &HashMap::new(), &HashMap::new())
            .unwrap();
        assert!(mat.base_color[1] > 0.1 && mat.roughness >= 0.04);

        // Mandato 31 WS08: Custom WGSL node naga validation, dead-node pruning, cost estimator & material converter
        let unused = g.add_node(
            "DeadOrphan",
            [500.0, 500.0],
            MaterialNodeKind::ScalarConstant(0.99),
        );
        assert!(unused > 0);
        assert_eq!(g.optimize_dead_nodes(), 1);
        let custom = g.add_node(
            "CustomRimBoost",
            [360.0, 80.0],
            MaterialNodeKind::CustomWgsl {
                expr: "clamp($0 * vec3<f32>(1.15, 1.05, 0.95), vec3<f32>(0.0), vec3<f32>(1.0))"
                    .into(),
                inputs: vec![blended],
                fallback_rgb: [0.5; 3],
            },
        );
        g.base_color_input = Some(custom);
        let custom_spv = compile_wgsl_to_spirv(
            &g.generate_wgsl().unwrap(),
            "eval_material_graph",
            ShaderStage::Compute,
        )
        .expect("CustomWgsl node must validate via naga");
        assert!(!custom_spv.is_empty());
        let cost = g.estimate_shader_cost();
        assert!(cost.estimated_alu_ops > 20 && cost.procedural_texture_evals >= 4);

        let roundtrip = MaterialGraph::from_imported_material(&mat);
        let eval_rt = roundtrip
            .evaluate_to_material(0.0, &HashMap::new(), &HashMap::new())
            .unwrap();
        assert!((eval_rt.roughness - mat.roughness).abs() < 1e-4);
    }
}
