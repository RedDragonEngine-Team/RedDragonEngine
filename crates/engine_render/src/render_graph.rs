//! Render Graph DAG, Transient Resource Aliasing & Per-Pass GPU Budget Tracker
//! (`engine_render::render_graph`).

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PipelineViewKind {
    EditorViewport,
    Gameplay,
    Preview,
    ShadowOnly,
    ReflectionPass,
    SceneCapture,
    Cinematic,
    Offscreen,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PassQueue {
    Graphics,
    AsyncCompute,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransientResourceDesc {
    pub name: String,
    pub size_bytes: usize,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenderPassNode {
    pub name: String,
    pub queue: PassQueue,
    pub reads: Vec<String>,
    pub writes: Vec<String>,
    pub gpu_budget_ms: f32,
    pub last_measured_ms: f32,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenderGraphSummary {
    pub execution_order: Vec<String>,
    pub total_unaliased_bytes: usize,
    pub aliased_peak_bytes: usize,
    pub memory_saved_pct: f32,
    pub total_budget_ms: f32,
    /// Mandato 27 §5: Diagnostic list of resources written by active passes but never consumed by any downstream pass.
    pub unused_produced_resources: Vec<String>,
}

/// Directed Acyclic Render Graph with topological scheduling, conflict detection, and transient aliasing.
#[derive(Debug, Clone, Default)]
pub struct RenderGraph {
    pub resources: HashMap<String, TransientResourceDesc>,
    pub passes: Vec<RenderPassNode>,
}

impl RenderGraph {
    pub fn default_pbr_pipeline(width: u32, height: u32) -> Self {
        let w = width.max(1);
        let h = height.max(1);
        let px = (w * h) as usize;
        let mut g = Self::default();
        g.add_resource("ShadowAtlas_2048", 2048 * 2048 * 4, 2048, 2048);
        g.add_resource("SceneHDR_Color", px * 8, w, h); // RGBA16F
        g.add_resource("SceneDepth_D32", px * 4, w, h);
        g.add_resource("BloomScratch_Half", (px / 4) * 8, w / 2, h / 2);
        g.add_resource("Swapchain_Final", px * 4, w, h);

        g.add_pass(RenderPassNode {
            name: "ShadowAtlas".into(),
            queue: PassQueue::Graphics,
            reads: vec![],
            writes: vec!["ShadowAtlas_2048".into()],
            gpu_budget_ms: 1.8,
            last_measured_ms: 0.0,
            enabled: true,
        });
        g.add_pass(RenderPassNode {
            name: "SkyDome".into(),
            queue: PassQueue::Graphics,
            reads: vec![],
            writes: vec!["SceneHDR_Color".into(), "SceneDepth_D32".into()],
            gpu_budget_ms: 0.3,
            last_measured_ms: 0.0,
            enabled: true,
        });
        g.add_pass(RenderPassNode {
            name: "OpaquePBR_GI".into(),
            queue: PassQueue::Graphics,
            reads: vec!["ShadowAtlas_2048".into()],
            writes: vec!["SceneHDR_Color".into(), "SceneDepth_D32".into()],
            gpu_budget_ms: 4.5,
            last_measured_ms: 0.0,
            enabled: true,
        });
        g.add_pass(RenderPassNode {
            name: "PostFX_ToneMap".into(),
            queue: PassQueue::Graphics,
            reads: vec!["SceneHDR_Color".into(), "SceneDepth_D32".into()],
            writes: vec!["BloomScratch_Half".into(), "Swapchain_Final".into()],
            gpu_budget_ms: 1.2,
            last_measured_ms: 0.0,
            enabled: true,
        });
        g.add_pass(RenderPassNode {
            name: "EditorUI_Overlay".into(),
            queue: PassQueue::Graphics,
            reads: vec!["Swapchain_Final".into()],
            writes: vec!["Swapchain_Final".into()],
            gpu_budget_ms: 0.8,
            last_measured_ms: 0.0,
            enabled: true,
        });
        g
    }

    pub fn add_resource(
        &mut self,
        name: impl Into<String>,
        size_bytes: usize,
        width: u32,
        height: u32,
    ) {
        let n = name.into();
        self.resources.insert(
            n.clone(),
            TransientResourceDesc {
                name: n,
                size_bytes,
                width,
                height,
            },
        );
    }

    pub fn add_pass(&mut self, pass: RenderPassNode) {
        self.passes.push(pass);
    }

    pub fn for_view_kind(kind: PipelineViewKind, width: u32, height: u32) -> Self {
        let mut g = Self::default_pbr_pipeline(width, height);
        match kind {
            PipelineViewKind::ShadowOnly => {
                for p in &mut g.passes {
                    p.enabled = p.name == "ShadowAtlas";
                }
            }
            PipelineViewKind::Gameplay
            | PipelineViewKind::Cinematic
            | PipelineViewKind::Offscreen => {
                if let Some(ui) = g.passes.iter_mut().find(|p| p.name == "EditorUI_Overlay") {
                    ui.enabled = false;
                }
            }
            PipelineViewKind::Preview
            | PipelineViewKind::ReflectionPass
            | PipelineViewKind::SceneCapture => {
                if let Some(ui) = g.passes.iter_mut().find(|p| p.name == "EditorUI_Overlay") {
                    ui.enabled = false;
                }
                if let Some(post) = g.passes.iter_mut().find(|p| p.name == "PostFX_ToneMap") {
                    post.enabled = kind != PipelineViewKind::ReflectionPass;
                }
            }
            PipelineViewKind::EditorViewport => {}
        }
        g
    }

    /// Dead-pass culling: keeps only enabled passes reachable backward from `final_target` (§4).
    pub fn compile_and_cull(&self, final_target: &str) -> Result<RenderGraphSummary, String> {
        let mut needed: HashSet<String> = HashSet::new();
        needed.insert(final_target.to_string());
        let mut changed = true;
        while changed {
            changed = false;
            for p in self.passes.iter().rev().filter(|p| p.enabled) {
                if p.writes.iter().any(|w| needed.contains(w)) {
                    for r in &p.reads {
                        if needed.insert(r.clone()) {
                            changed = true;
                        }
                    }
                }
            }
        }
        let mut pruned = self.clone();
        for p in &mut pruned.passes {
            if !p.writes.iter().any(|w| needed.contains(w)) {
                p.enabled = false;
            }
        }
        pruned.compile()
    }

    /// Compiles the graph: validates dependencies, computes execution order, and estimates transient aliasing savings.
    pub fn compile(&self) -> Result<RenderGraphSummary, String> {
        let active: Vec<&RenderPassNode> = self.passes.iter().filter(|p| p.enabled).collect();
        let mut produced_by: HashMap<&str, usize> = HashMap::new();
        let mut adj: Vec<Vec<usize>> = vec![Vec::new(); active.len()];
        let mut indegree = vec![0usize; active.len()];

        for (idx, p) in active.iter().enumerate() {
            for r in &p.reads {
                if let Some(&producer) = produced_by.get(r.as_str()) {
                    if producer != idx && !adj[producer].contains(&idx) {
                        adj[producer].push(idx);
                        indegree[idx] += 1;
                    }
                }
            }
            for w in &p.writes {
                produced_by.insert(w.as_str(), idx);
            }
        }

        // Kahn topological sort
        let mut q: Vec<usize> = (0..active.len()).filter(|&i| indegree[i] == 0).collect();
        let mut order = Vec::with_capacity(active.len());
        while let Some(u) = q.first().copied() {
            q.remove(0);
            order.push(u);
            for &v in &adj[u] {
                indegree[v] -= 1;
                if indegree[v] == 0 {
                    q.push(v);
                }
            }
        }
        if order.len() != active.len() {
            return Err("Cycle detected in RenderGraph dependencies".into());
        }

        // Compute lifetimes & transient aliasing peak memory
        let mut first_use: HashMap<&str, usize> = HashMap::new();
        let mut last_use: HashMap<&str, usize> = HashMap::new();
        for (step, &p_idx) in order.iter().enumerate() {
            for res in active[p_idx]
                .reads
                .iter()
                .chain(active[p_idx].writes.iter())
            {
                first_use.entry(res.as_str()).or_insert(step);
                last_use.insert(res.as_str(), step);
            }
        }
        let total_unaliased: usize = self.resources.values().map(|r| r.size_bytes).sum();
        let mut peak = 0usize;
        for step in 0..order.len() {
            let mut live_bytes = 0usize;
            let mut seen = HashSet::new();
            for (rname, desc) in &self.resources {
                if let (Some(&f), Some(&l)) =
                    (first_use.get(rname.as_str()), last_use.get(rname.as_str()))
                {
                    if step >= f && step <= l && seen.insert(rname.as_str()) {
                        live_bytes += desc.size_bytes;
                    }
                }
            }
            peak = peak.max(live_bytes);
        }
        let saved_pct = if total_unaliased > 0 {
            ((total_unaliased.saturating_sub(peak)) as f32 / total_unaliased as f32) * 100.0
        } else {
            0.0
        };

        let mut all_reads: HashSet<&str> = HashSet::new();
        for p in &active {
            for r in &p.reads {
                all_reads.insert(r.as_str());
            }
        }
        let last_step_writes: HashSet<&str> = order
            .last()
            .map(|&idx| active[idx].writes.iter().map(|s| s.as_str()).collect())
            .unwrap_or_default();
        let mut unused_produced_resources: Vec<String> = Vec::new();
        for p in &active {
            for w in &p.writes {
                if !all_reads.contains(w.as_str()) && !last_step_writes.contains(w.as_str()) {
                    unused_produced_resources.push(w.clone());
                }
            }
        }
        unused_produced_resources.sort();
        unused_produced_resources.dedup();

        Ok(RenderGraphSummary {
            execution_order: order.iter().map(|&i| active[i].name.clone()).collect(),
            total_unaliased_bytes: total_unaliased,
            aliased_peak_bytes: peak,
            memory_saved_pct: saved_pct,
            total_budget_ms: active.iter().map(|p| p.gpu_budget_ms).sum(),
            unused_produced_resources,
        })
    }
}

/// Mandato 26-B §4: Truthful per-frame execution signature emitted by the renderer.
/// Records the ACTUAL render target extents, executed passes, and feature flags consumed
/// by the GPU (never claiming a feature/resolution that did not physically execute).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ExecutedFeatureFlags {
    pub shadow_pass: bool,
    pub main_lit_pass: bool,
    pub hiz_cull_pass: bool,
    pub ssr_pass: bool,
    pub taa_resolve_pass: bool,
    pub rt_rayquery_pass: bool,
    pub hybrid_compose_pass: bool,
    pub half_res_vfx_pass: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FrameGraphExecutionSignature {
    pub profile_label: String,
    pub requested_extent: [u32; 2],
    pub actual_swapchain_extent: [u32; 2],
    pub internal_render_extent: [u32; 2],
    pub render_scale: f32,
    pub pixels_shaded: u64,
    pub swapchain_clamped: bool,
    pub executed_passes: Vec<String>,
    pub draw_calls: u32,
    pub triangles: u64,
    pub visible_objects: u32,
    pub active_lights: u32,
    pub rays_traced: u64,
    pub particles_rendered: u32,
    pub gpu_frame_ms: f64,
    pub features: ExecutedFeatureFlags,
    /// Mandato 27 §5: Explicit producer/consumer tracking so disconnected GPU outputs are immediately visible.
    pub resources_written: Vec<String>,
    pub resources_consumed: Vec<String>,
    pub unused_produced_resources: Vec<String>,
    pub ssr_output_consumed: bool,
}

impl FrameGraphExecutionSignature {
    pub fn record_pass(&mut self, pass_name: impl Into<String>) {
        self.executed_passes.push(pass_name.into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_render_graph_compile_and_transient_aliasing() {
        let g = RenderGraph::default_pbr_pipeline(1920, 1080);
        let summary = g.compile().expect("RenderGraph must compile cleanly");
        assert_eq!(summary.execution_order.len(), 5);
        assert!(summary.aliased_peak_bytes <= summary.total_unaliased_bytes);
        assert!(summary.total_budget_ms > 5.0);
    }
}
