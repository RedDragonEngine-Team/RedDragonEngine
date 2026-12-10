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
    ScalarParam { name: String, default: f32 },
    ColorParam { name: String, default: [f32; 3] },
    Time,
    Fresnel { power: f32 },
    Add { a: NodeId, b: NodeId },
    Multiply { a: NodeId, b: NodeId },
    Lerp { a: NodeId, b: NodeId, alpha: NodeId },
    Clamp { value: NodeId, min: f32, max: f32 },
    Power { base: NodeId, exp: NodeId },
    /// Mandato 28 §7 Material Graph 2.0 nodes
    Saturate { value: NodeId },
    Smoothstep { edge0: f32, edge1: f32, x: NodeId },
    Step { edge: f32, x: NodeId },
    Remap { value: NodeId, in_min: f32, in_max: f32, out_min: f32, out_max: f32 },
    StaticSwitch { condition: bool, on_true: NodeId, on_false: NodeId },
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

    pub fn add_node(&mut self, label: impl Into<String>, pos: [f32; 2], kind: MaterialNodeKind) -> NodeId {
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
            MaterialNodeKind::StaticSwitch { condition, on_true, on_false } => {
                // Dead branch elimination at graph level!
                vec![if condition { on_true } else { on_false }]
            }
            MaterialNodeKind::Power { base, exp } => vec![base, exp],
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
                MaterialNodeKind::ScalarParam { name, default } => [*so.get(name).unwrap_or(default); 3],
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
                    [v[0].clamp(*min, *max), v[1].clamp(*min, *max), v[2].clamp(*min, *max)]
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
                    [v[0].clamp(0.0, 1.0), v[1].clamp(0.0, 1.0), v[2].clamp(0.0, 1.0)]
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
                MaterialNodeKind::Remap { value, in_min, in_max, out_min, out_max } => {
                    let vx = eval(*value, map, time_s, so, co, cache);
                    let span = (in_max - in_min).max(1e-5);
                    let rm = |v: f32| out_min + ((v - in_min) / span) * (out_max - out_min);
                    [rm(vx[0]), rm(vx[1]), rm(vx[2])]
                }
                MaterialNodeKind::StaticSwitch { condition, on_true, on_false } => {
                    eval(if *condition { *on_true } else { *on_false }, map, time_s, so, co, cache)
                }
            };
            cache.insert(id, val);
            val
        }

        let mut mat = Material::preset(&self.name, engine_core::material::PhysicalSurfaceType::Custom);
        mat.shading_model = self.shading_model;
        if let Some(id) = self.base_color_input {
            let c = eval(id, &map, time_s, scalar_overrides, color_overrides, &mut cache);
            mat.base_color = [c[0].clamp(0.0, 1.0), c[1].clamp(0.0, 1.0), c[2].clamp(0.0, 1.0), 1.0];
        }
        if let Some(id) = self.roughness_input {
            mat.roughness = eval(id, &map, time_s, scalar_overrides, color_overrides, &mut cache)[0].clamp(0.04, 1.0);
        }
        if let Some(id) = self.metallic_input {
            mat.metallic = eval(id, &map, time_s, scalar_overrides, color_overrides, &mut cache)[0].clamp(0.0, 1.0);
        }
        if let Some(id) = self.emissive_input {
            let e = eval(id, &map, time_s, scalar_overrides, color_overrides, &mut cache);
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
                MaterialNodeKind::ColorConstant(c) => format!("vec3<f32>({:.6}, {:.6}, {:.6})", c[0], c[1], c[2]),
                MaterialNodeKind::ScalarParam { default, .. } => format!("vec3<f32>({default:.6})"),
                MaterialNodeKind::ColorParam { default, .. } => format!("vec3<f32>({:.6}, {:.6}, {:.6})", default[0], default[1], default[2]),
                MaterialNodeKind::Time => "vec3<f32>(u.time_ndv.x)".to_string(),
                MaterialNodeKind::Fresnel { power } => format!("vec3<f32>(pow(1.0 - clamp(u.time_ndv.y, 0.0, 1.0), {power:.4}))"),
                MaterialNodeKind::Add { a, b } => format!("(n{a} + n{b})"),
                MaterialNodeKind::Multiply { a, b } => format!("(n{a} * n{b})"),
                MaterialNodeKind::Lerp { a, b, alpha } => format!("mix(n{a}, n{b}, clamp(n{alpha}.x, 0.0, 1.0))"),
                MaterialNodeKind::Clamp { value, min, max } => format!("clamp(n{value}, vec3<f32>({min:.6}), vec3<f32>({max:.6}))"),
                MaterialNodeKind::Power { base, exp } => format!("pow(max(n{base}, vec3<f32>(0.0)), n{exp})"),
                MaterialNodeKind::Saturate { value } => format!("clamp(n{value}, vec3<f32>(0.0), vec3<f32>(1.0))"),
                MaterialNodeKind::Smoothstep { edge0, edge1, x } => format!("smoothstep(vec3<f32>({edge0:.6}), vec3<f32>({edge1:.6}), n{x})"),
                MaterialNodeKind::Step { edge, x } => format!("step(vec3<f32>({edge:.6}), n{x})"),
                MaterialNodeKind::Remap { value, in_min, in_max, out_min, out_max } => {
                    let span = (in_max - in_min).max(1e-5);
                    format!("(vec3<f32>({out_min:.6}) + ((n{value} - vec3<f32>({in_min:.6})) / {span:.6}) * vec3<f32>({:.6}))", out_max - out_min)
                }
                MaterialNodeKind::StaticSwitch { condition, on_true, on_false } => {
                    if *condition { format!("n{on_true}") } else { format!("n{on_false}") }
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shaders::{compile_wgsl_to_spirv, ShaderStage};

    #[test]
    fn material_graph_compiles_wgsl_detects_cycles_and_evaluates_runtime_material() {
        let mut g = MaterialGraph::new("MG_CarPaintRim");
        g.shading_model = MaterialShadingModel::ClearCoat;
        let c1 = g.add_node("Paint", [0.0, 0.0], MaterialNodeKind::ColorParam { name: "Paint".into(), default: [0.8, 0.05, 0.1] });
        let fres = g.add_node("Fresnel", [0.0, 80.0], MaterialNodeKind::Fresnel { power: 4.0 });
        let rim = g.add_node("Rim", [160.0, 40.0], MaterialNodeKind::Multiply { a: c1, b: fres });
        let rough = g.add_node("Rough", [0.0, 160.0], MaterialNodeKind::ScalarParam { name: "Roughness".into(), default: 0.12 });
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
        cyc.nodes.push(MaterialGraphNode { id: 1, label: "A".into(), position: [0.0; 2], kind: MaterialNodeKind::Add { a: 2, b: 2 } });
        cyc.nodes.push(MaterialGraphNode { id: 2, label: "B".into(), position: [0.0; 2], kind: MaterialNodeKind::Add { a: 1, b: 1 } });
        cyc.base_color_input = Some(1);
        assert!(cyc.validate().is_err());
    }
}
