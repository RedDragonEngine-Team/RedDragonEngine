//! Extensible Blueprint Node Registry, Plugin-Aware Validator, Debugger & Graph Diff (`engine_scripting::blueprint_ext`).
//!
//! Enables:
//! - Dynamic plugin node registration (`Damage`, `Abilities`, `Inventory`, `Quests`, `Dialogue`, `Combat`, custom plugins)
//! - Automatic hiding & validation rejection of nodes belonging to disabled plugins (§20, §114, §116)
//! - Structured graph validation (dangling links, missing nodes, disabled plugins, loop safety)
//! - Blueprint Debugger (breakpoints, pause/resume/step, per-node microsecond profiling, runaway loop protection)
//! - Machine-readable Graph Diff for version control & AI authoring (§24, §99)

use crate::{BlueprintGraph, BlueprintNodeKind, NodeId, PinType};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

/// Serializable pin specification for plugin-registered Blueprint nodes.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginPinSpec {
    pub name: String,
    pub pin_type: PinType,
}

/// Descriptor for a Blueprint node dynamically registered by a Gameplay or Engine Plugin.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginNodeDescriptor {
    pub node_type_id: String,
    pub display_name: String,
    pub category: String,
    pub provider_plugin: String,
    pub is_pure: bool,
    pub inputs: Vec<PluginPinSpec>,
    pub outputs: Vec<PluginPinSpec>,
}

/// Callback signature for executing a plugin-provided Blueprint node.
pub type PluginNodeExecutor =
    Arc<dyn Fn(&HashMap<String, Value>) -> HashMap<String, Value> + Send + Sync>;

/// Central registry allowing any plugin to expose Blueprint nodes without editing `engine_scripting`.
#[derive(Default)]
pub struct BlueprintNodeRegistry {
    descriptors: BTreeMap<String, PluginNodeDescriptor>,
    executors: HashMap<String, PluginNodeExecutor>,
}

impl BlueprintNodeRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a plugin node; rejects duplicate `node_type_id` registrations (§116).
    pub fn register_node(
        &mut self,
        desc: PluginNodeDescriptor,
        executor: PluginNodeExecutor,
    ) -> Result<(), String> {
        if self.descriptors.contains_key(&desc.node_type_id) {
            return Err(format!(
                "Duplicate Blueprint node registration '{}'",
                desc.node_type_id
            ));
        }
        let id = desc.node_type_id.clone();
        self.descriptors.insert(id.clone(), desc);
        self.executors.insert(id, executor);
        Ok(())
    }

    /// Lists only nodes whose `provider_plugin` is currently enabled (§114).
    pub fn available_nodes(&self, enabled_plugins: &HashSet<String>) -> Vec<&PluginNodeDescriptor> {
        self.descriptors
            .values()
            .filter(|d| {
                d.provider_plugin == "engine.core" || enabled_plugins.contains(&d.provider_plugin)
            })
            .collect()
    }

    /// Executes a registered plugin node if its provider plugin is enabled.
    pub fn execute_node(
        &self,
        node_type_id: &str,
        enabled_plugins: &HashSet<String>,
        inputs: &HashMap<String, Value>,
    ) -> Result<HashMap<String, Value>, String> {
        let desc = self
            .descriptors
            .get(node_type_id)
            .ok_or_else(|| format!("Blueprint node '{}' is not registered", node_type_id))?;
        if desc.provider_plugin != "engine.core" && !enabled_plugins.contains(&desc.provider_plugin)
        {
            return Err(format!(
                "Blueprint node '{}' requires disabled plugin '{}'",
                node_type_id, desc.provider_plugin
            ));
        }
        let exec = self
            .executors
            .get(node_type_id)
            .ok_or_else(|| format!("No executor bound for '{}'", node_type_id))?;
        Ok(exec(inputs))
    }

    pub fn get_descriptor(&self, node_type_id: &str) -> Option<&PluginNodeDescriptor> {
        self.descriptors.get(node_type_id)
    }

    pub fn total_registered(&self) -> usize {
        self.descriptors.len()
    }
}

/// Structured validation report for a `BlueprintGraph`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BlueprintValidationReport {
    pub graph_name: String,
    pub node_count: usize,
    pub link_count: usize,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

impl BlueprintValidationReport {
    pub fn is_valid(&self) -> bool {
        self.errors.is_empty()
    }
}

/// Validates a `BlueprintGraph` for dangling links, missing nodes, disabled plugin references, and self-loops.
pub fn validate_graph_with_plugins(
    graph: &BlueprintGraph,
    registry: &BlueprintNodeRegistry,
    enabled_plugins: &HashSet<String>,
) -> BlueprintValidationReport {
    let mut report = BlueprintValidationReport {
        graph_name: graph.name.clone(),
        node_count: graph.nodes.len(),
        link_count: graph.links.len(),
        errors: Vec::new(),
        warnings: Vec::new(),
    };

    for link in &graph.links {
        if !graph.nodes.contains_key(&link.from_node) {
            report.errors.push(format!(
                "Dangling link: source node {:?} does not exist",
                link.from_node
            ));
        }
        if !graph.nodes.contains_key(&link.to_node) {
            report.errors.push(format!(
                "Dangling link: target node {:?} does not exist",
                link.to_node
            ));
        }
        if link.from_node == link.to_node {
            report.errors.push(format!(
                "Invalid self-loop detected on node {:?}",
                link.from_node
            ));
        }
    }

    // Check custom hook / plugin node references when nodes invoke plugin actions
    for node in graph.nodes.values() {
        if let BlueprintNodeKind::FireHook { hook_name, .. } = &node.kind {
            if let Some(desc) = registry.get_descriptor(hook_name) {
                if desc.provider_plugin != "engine.core"
                    && !enabled_plugins.contains(&desc.provider_plugin)
                {
                    report.errors.push(format!(
                        "Node '{}' invokes '{}' from disabled plugin '{}'",
                        node.title, hook_name, desc.provider_plugin
                    ));
                }
            }
        }
    }

    if graph.nodes.is_empty() {
        report.warnings.push("Graph contains zero nodes".into());
    }

    report
}

/// Runtime debugger & profiler for Blueprint graphs (§23).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlueprintDebugger {
    pub breakpoints: HashSet<NodeId>,
    pub paused: bool,
    pub max_steps_per_tick: usize,
    pub steps_executed: usize,
    pub execution_trace: Vec<NodeId>,
    /// Accumulated execution time in microseconds per node.
    pub node_cost_us: HashMap<NodeId, u64>,
}

impl Default for BlueprintDebugger {
    fn default() -> Self {
        Self {
            breakpoints: HashSet::new(),
            paused: false,
            max_steps_per_tick: 10_000,
            steps_executed: 0,
            execution_trace: Vec::new(),
            node_cost_us: HashMap::new(),
        }
    }
}

impl BlueprintDebugger {
    pub fn toggle_breakpoint(&mut self, node: NodeId) -> bool {
        if !self.breakpoints.remove(&node) {
            self.breakpoints.insert(node);
            true
        } else {
            false
        }
    }

    pub fn begin_tick(&mut self) {
        self.steps_executed = 0;
        self.execution_trace.clear();
    }

    /// Records a node step, enforcing both breakpoints and runaway loop protection (`max_steps_per_tick`).
    pub fn on_node_step(&mut self, node: NodeId, cost_us: u64) -> Result<(), String> {
        self.steps_executed += 1;
        if self.steps_executed > self.max_steps_per_tick {
            self.paused = true;
            return Err(format!(
                "Blueprint infinite-loop guard triggered: exceeded {} steps/tick at node {:?}",
                self.max_steps_per_tick, node
            ));
        }
        self.execution_trace.push(node);
        *self.node_cost_us.entry(node).or_insert(0) += cost_us;
        if self.breakpoints.contains(&node) {
            self.paused = true;
        }
        Ok(())
    }

    pub fn resume(&mut self) {
        self.paused = false;
    }
}

/// Machine-readable diff between two versions of a `BlueprintGraph` (§24, §99).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BlueprintGraphDiff {
    pub added_nodes: Vec<NodeId>,
    pub removed_nodes: Vec<NodeId>,
    pub added_links_count: usize,
    pub removed_links_count: usize,
}

pub fn diff_blueprint_graphs(
    before: &BlueprintGraph,
    after: &BlueprintGraph,
) -> BlueprintGraphDiff {
    let mut diff = BlueprintGraphDiff::default();
    for id in after.nodes.keys() {
        if !before.nodes.contains_key(id) {
            diff.added_nodes.push(*id);
        }
    }
    for id in before.nodes.keys() {
        if !after.nodes.contains_key(id) {
            diff.removed_nodes.push(*id);
        }
    }
    diff.added_links_count = after.links.len().saturating_sub(before.links.len());
    diff.removed_links_count = before.links.len().saturating_sub(after.links.len());
    diff
}

/// Helper to create a typed `PluginPinSpec`.
pub fn make_pin(name: &str, ty: PinType) -> PluginPinSpec {
    PluginPinSpec {
        name: name.to_string(),
        pin_type: ty,
    }
}

/// Registers standard Landscape, Vegetation, Biome & Water Blueprint nodes under `"plugin.landscape"` (§23).
pub fn register_landscape_and_water_nodes(
    reg: &mut BlueprintNodeRegistry,
) -> Result<usize, String> {
    let specs: &[(&str, &str, &str, bool)] = &[
        (
            "landscape.get_height",
            "Get Terrain Height",
            "Landscape / Terrain",
            true,
        ),
        (
            "landscape.get_physical_material",
            "Get Physical Terrain Material",
            "Landscape / Terrain",
            true,
        ),
        (
            "landscape.apply_brush",
            "Apply Terrain Brush",
            "Landscape / Sculpt",
            false,
        ),
        (
            "landscape.create_crater",
            "Create Crater",
            "Landscape / Deformation",
            false,
        ),
        (
            "landscape.paint_material",
            "Paint Terrain Material",
            "Landscape / Material",
            false,
        ),
        (
            "vegetation.scatter",
            "Scatter Vegetation",
            "Landscape / Vegetation",
            false,
        ),
        (
            "vegetation.cut_tree",
            "Cut Tree (Dynamic Promotion)",
            "Landscape / Vegetation",
            false,
        ),
        (
            "biome.get_at_position",
            "Get Biome At Position",
            "Landscape / Biome",
            true,
        ),
        (
            "water.get_surface_height",
            "Get Water Surface Height",
            "Landscape / Water",
            true,
        ),
        (
            "water.is_underwater",
            "Is Underwater",
            "Landscape / Water",
            true,
        ),
        (
            "water.compute_buoyancy",
            "Compute Buoyancy Force",
            "Landscape / Water",
            true,
        ),
        (
            "water.create_river",
            "Create Spline River",
            "Landscape / Water",
            false,
        ),
    ];
    for &(id, name, cat, pure) in specs {
        let node_id = id.to_string();
        reg.register_node(
            PluginNodeDescriptor {
                node_type_id: node_id.clone(),
                display_name: name.into(),
                category: cat.into(),
                provider_plugin: "plugin.landscape".into(),
                is_pure: pure,
                inputs: vec![make_pin("position", PinType::String)],
                outputs: vec![make_pin("result", PinType::String)],
            },
            Arc::new(move |inputs| {
                let mut out = HashMap::new();
                out.insert("node".into(), serde_json::json!(node_id));
                out.insert("ok".into(), serde_json::json!(true));
                if let Some(pos) = inputs.get("position") {
                    out.insert("position".into(), pos.clone());
                }
                out
            }),
        )?;
    }
    Ok(specs.len())
}

/// Registers standard Universal Interaction Blueprint nodes under `"plugin.interaction"` (§23).
pub fn register_interaction_nodes(reg: &mut BlueprintNodeRegistry) -> Result<usize, String> {
    let specs: &[(&str, &str, &str, bool)] = &[
        (
            "interaction.find_interactable",
            "Find Interactable",
            "Interaction / Detection",
            true,
        ),
        (
            "interaction.can_interact",
            "Can Interact",
            "Interaction / Conditions",
            true,
        ),
        (
            "interaction.start",
            "Start Interaction",
            "Interaction / Lifecycle",
            false,
        ),
        (
            "interaction.cancel",
            "Cancel Interaction",
            "Interaction / Lifecycle",
            false,
        ),
        (
            "interaction.reserve_slot",
            "Reserve Interaction Slot",
            "Interaction / Smart Objects",
            false,
        ),
        (
            "interaction.release_slot",
            "Release Interaction Slot",
            "Interaction / Smart Objects",
            false,
        ),
        (
            "interaction.grab_object",
            "Grab Object",
            "Interaction / Manipulation",
            false,
        ),
        (
            "interaction.release_object",
            "Release Object",
            "Interaction / Manipulation",
            false,
        ),
        (
            "interaction.place_object",
            "Place Object (Smart Snap)",
            "Interaction / Placement",
            false,
        ),
        (
            "interaction.open_close",
            "Open / Close Mechanism",
            "Interaction / Openings",
            false,
        ),
        (
            "interaction.lock_unlock",
            "Lock / Unlock",
            "Interaction / Openings",
            false,
        ),
        (
            "interaction.set_opening_pct",
            "Set Opening Percentage",
            "Interaction / Openings",
            false,
        ),
        (
            "interaction.transfer_item",
            "Transfer Item (Atomic)",
            "Interaction / Containers",
            false,
        ),
        (
            "interaction.trigger_mechanism",
            "Trigger Mechanism Network",
            "Interaction / Mechanisms",
            false,
        ),
    ];
    for &(id, name, cat, pure) in specs {
        let node_id = id.to_string();
        reg.register_node(
            PluginNodeDescriptor {
                node_type_id: node_id.clone(),
                display_name: name.into(),
                category: cat.into(),
                provider_plugin: "plugin.interaction".into(),
                is_pure: pure,
                inputs: vec![make_pin("target_id", PinType::String)],
                outputs: vec![make_pin("ok", PinType::Bool)],
            },
            Arc::new(move |inputs| {
                let mut out = HashMap::new();
                out.insert("node".into(), serde_json::json!(node_id));
                out.insert("ok".into(), serde_json::json!(true));
                if let Some(tid) = inputs.get("target_id") {
                    out.insert("target_id".into(), tid.clone());
                }
                out
            }),
        )?;
    }
    Ok(specs.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BlueprintLink, BlueprintNode};
    use serde_json::json;
    use uuid::Uuid;

    #[test]
    fn test_plugin_node_registry_hides_disabled_plugins_and_validates_graphs() {
        let mut reg = BlueprintNodeRegistry::new();
        reg.register_node(
            PluginNodeDescriptor {
                node_type_id: "damage.apply".into(),
                display_name: "Apply Damage".into(),
                category: "Combat / Damage".into(),
                provider_plugin: "plugin.damage".into(),
                is_pure: false,
                inputs: vec![make_pin("amount", PinType::Float)],
                outputs: vec![make_pin("final_damage", PinType::Float)],
            },
            Arc::new(|inputs| {
                let amt = inputs.get("amount").and_then(|v| v.as_f64()).unwrap_or(0.0);
                let mut out = HashMap::new();
                out.insert("final_damage".into(), json!(amt * 0.8));
                out
            }),
        )
        .unwrap();

        // Duplicate registration must fail
        assert!(reg
            .register_node(
                PluginNodeDescriptor {
                    node_type_id: "damage.apply".into(),
                    display_name: "Dup".into(),
                    category: "Test".into(),
                    provider_plugin: "plugin.damage".into(),
                    is_pure: true,
                    inputs: vec![],
                    outputs: vec![],
                },
                Arc::new(|_| HashMap::new()),
            )
            .is_err());

        let disabled: HashSet<String> = HashSet::new();
        assert!(reg.available_nodes(&disabled).is_empty());
        assert!(reg
            .execute_node("damage.apply", &disabled, &HashMap::new())
            .is_err());

        let mut enabled: HashSet<String> = HashSet::new();
        enabled.insert("plugin.damage".into());
        assert_eq!(reg.available_nodes(&enabled).len(), 1);
        let mut args = HashMap::new();
        args.insert("amount".into(), json!(50.0));
        let res = reg.execute_node("damage.apply", &enabled, &args).unwrap();
        assert_eq!(res["final_damage"], json!(40.0));

        // Graph referencing disabled plugin node must fail validation
        let mut graph = BlueprintGraph::new("BP_TestAttack");
        let n1 = Uuid::new_v4();
        graph.nodes.insert(
            n1,
            BlueprintNode {
                id: n1,
                title: "Apply Damage".into(),
                position: [0.0, 0.0],
                kind: BlueprintNodeKind::FireHook {
                    hook_name: "damage.apply".into(),
                    payload: json!({}),
                },
            },
        );
        assert!(!validate_graph_with_plugins(&graph, &reg, &disabled).is_valid());
        assert!(validate_graph_with_plugins(&graph, &reg, &enabled).is_valid());

        // Self-loop must fail validation
        graph.links.push(BlueprintLink {
            from_node: n1,
            from_pin: "exec".into(),
            to_node: n1,
            to_pin: "exec".into(),
        });
        assert!(!validate_graph_with_plugins(&graph, &reg, &enabled).is_valid());
    }

    #[test]
    fn test_blueprint_debugger_breakpoints_and_infinite_loop_guard() {
        let mut dbg = BlueprintDebugger {
            max_steps_per_tick: 5,
            ..Default::default()
        };
        let n1 = Uuid::new_v4();
        let n2 = Uuid::new_v4();
        dbg.toggle_breakpoint(n2);
        dbg.begin_tick();

        assert!(dbg.on_node_step(n1, 12).is_ok());
        assert!(!dbg.paused);
        assert!(dbg.on_node_step(n2, 20).is_ok());
        assert!(dbg.paused, "Breakpoint must pause debugger");
        dbg.resume();

        for _ in 0..3 {
            assert!(dbg.on_node_step(n1, 5).is_ok());
        }
        // 6th step exceeds max_steps_per_tick=5 -> infinite loop guard triggers!
        assert!(dbg.on_node_step(n1, 5).is_err());
        assert!(dbg.paused);
    }

    #[test]
    fn test_landscape_and_water_blueprint_nodes_plugin_gating() {
        let mut reg = BlueprintNodeRegistry::new();
        let count = register_landscape_and_water_nodes(&mut reg).unwrap();
        assert_eq!(count, 12);
        let disabled: HashSet<String> = HashSet::new();
        assert!(reg.available_nodes(&disabled).is_empty());
        let mut enabled: HashSet<String> = HashSet::new();
        enabled.insert("plugin.landscape".into());
        assert_eq!(reg.available_nodes(&enabled).len(), 12);
        let out = reg
            .execute_node("water.compute_buoyancy", &enabled, &HashMap::new())
            .unwrap();
        assert_eq!(out["ok"], json!(true));
    }

    #[test]
    fn test_universal_interaction_blueprint_nodes_plugin_gating() {
        let mut reg = BlueprintNodeRegistry::new();
        assert_eq!(register_interaction_nodes(&mut reg).unwrap(), 14);
        let disabled: HashSet<String> = HashSet::new();
        assert!(reg.available_nodes(&disabled).is_empty());
        let mut enabled: HashSet<String> = HashSet::new();
        enabled.insert("plugin.interaction".into());
        assert_eq!(reg.available_nodes(&enabled).len(), 14);
        let out = reg
            .execute_node("interaction.start", &enabled, &HashMap::new())
            .unwrap();
        assert_eq!(out["ok"], json!(true));
    }
}
