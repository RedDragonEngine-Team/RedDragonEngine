//! DragonScript Sandbox, Trust Levels, Performance Budgets, Live Visual Debugger,
//! Per-Node Profiler, Networking-Readiness Metadata & Persistent Instance State (§44, §45, §57–§59, §70).

use crate::NodeId;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

/// Trust tier governing which runtime capabilities & budgets a Blueprint or script receives (§57).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum ScriptTrustLevel {
    /// Engine-authored internal graphs with full world & hook access.
    EngineInternal,
    /// Project-authored gameplay Blueprints (default for local game projects).
    #[default]
    ProjectAuthor,
    /// Third-party mod / content-pack graphs: bounded steps/time, no filesystem/network/process.
    ModSandbox,
    /// Untrusted / preview graphs: read-only world queries, strict step/time caps, no side effects.
    Untrusted,
}

/// Configurable per-graph execution budget & permission policy (§57, §70).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecutionBudget {
    pub trust_level: ScriptTrustLevel,
    pub max_exec_steps: usize,
    pub max_data_depth: usize,
    pub max_data_nodes: usize,
    /// Wall-clock budget per single event dispatch in microseconds (0 = unlimited).
    pub max_wall_time_us: u64,
    pub allow_world_mutation: bool,
    pub allow_hooks: bool,
    pub allow_filesystem: bool,
    pub allow_network: bool,
    pub allow_process_exec: bool,
}

impl Default for ExecutionBudget {
    fn default() -> Self {
        Self::for_trust(ScriptTrustLevel::ProjectAuthor)
    }
}

impl ExecutionBudget {
    pub fn for_trust(trust: ScriptTrustLevel) -> Self {
        match trust {
            ScriptTrustLevel::EngineInternal => Self {
                trust_level: trust,
                max_exec_steps: 2048,
                max_data_depth: 64,
                max_data_nodes: 8192,
                max_wall_time_us: 0,
                allow_world_mutation: true,
                allow_hooks: true,
                allow_filesystem: false,
                allow_network: false,
                allow_process_exec: false,
            },
            ScriptTrustLevel::ProjectAuthor => Self {
                trust_level: trust,
                max_exec_steps: 512,
                max_data_depth: 64,
                max_data_nodes: 4096,
                max_wall_time_us: 0,
                allow_world_mutation: true,
                allow_hooks: true,
                allow_filesystem: false,
                allow_network: false,
                allow_process_exec: false,
            },
            ScriptTrustLevel::ModSandbox => Self {
                trust_level: trust,
                max_exec_steps: 128,
                max_data_depth: 32,
                max_data_nodes: 1024,
                max_wall_time_us: 2_000,
                allow_world_mutation: true,
                allow_hooks: false,
                allow_filesystem: false,
                allow_network: false,
                allow_process_exec: false,
            },
            ScriptTrustLevel::Untrusted => Self {
                trust_level: trust,
                max_exec_steps: 32,
                max_data_depth: 16,
                max_data_nodes: 256,
                max_wall_time_us: 500,
                allow_world_mutation: false,
                allow_hooks: false,
                allow_filesystem: false,
                allow_network: false,
                allow_process_exec: false,
            },
        }
    }
}

/// Structured runtime diagnostic emitted when a sandbox policy or budget halts execution (§46, §57).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SandboxViolation {
    pub node_id: NodeId,
    pub node_title: String,
    pub kind: SandboxViolationKind,
    pub detail: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SandboxViolationKind {
    StepBudgetExceeded,
    WallTimeBudgetExceeded,
    WorldMutationDenied,
    HookAccessDenied,
}

/// Per-node runtime profiling metrics for the live Blueprint Profiler & Graph Heatmap (§45).
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct NodeProfileSample {
    pub calls: u64,
    pub total_us: u64,
    pub max_us: u64,
}

impl NodeProfileSample {
    pub fn avg_us(&self) -> f64 {
        if self.calls == 0 {
            0.0
        } else {
            self.total_us as f64 / self.calls as f64
        }
    }
}

/// Live per-graph profiler attached directly to `BlueprintGraph` (§45).
/// Zero overhead when `enabled == false` (default in hot paths unless profiling is toggled on).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GraphRuntimeProfiler {
    pub enabled: bool,
    pub total_events: u64,
    pub total_exec_steps: u64,
    pub total_time_us: u64,
    pub per_node: HashMap<NodeId, NodeProfileSample>,
    pub violations: Vec<SandboxViolation>,
}

impl GraphRuntimeProfiler {
    pub fn reset(&mut self) {
        self.total_events = 0;
        self.total_exec_steps = 0;
        self.total_time_us = 0;
        self.per_node.clear();
        self.violations.clear();
    }

    pub fn record_node(&mut self, node_id: NodeId, elapsed_us: u64) {
        self.total_exec_steps += 1;
        self.total_time_us += elapsed_us;
        let entry = self.per_node.entry(node_id).or_default();
        entry.calls += 1;
        entry.total_us += elapsed_us;
        if elapsed_us > entry.max_us {
            entry.max_us = elapsed_us;
        }
    }

    pub fn record_violation(&mut self, violation: SandboxViolation) {
        if self.violations.len() < 128 {
            self.violations.push(violation);
        }
    }

    /// Returns normalized `[0.0 ..= 1.0]` heatmap intensity for a node relative to the hottest node in this graph.
    pub fn heatmap_intensity(&self, node_id: NodeId) -> f32 {
        let Some(sample) = self.per_node.get(&node_id) else {
            return 0.0;
        };
        let peak = self
            .per_node
            .values()
            .map(|s| s.total_us.max(s.calls))
            .max()
            .unwrap_or(0);
        if peak == 0 {
            return 0.0;
        }
        (sample.total_us.max(sample.calls) as f32 / peak as f32).clamp(0.0, 1.0)
    }

    /// Returns the top `limit` hottest nodes ordered by total execution time (then call count).
    pub fn hotspots(&self, limit: usize) -> Vec<(NodeId, NodeProfileSample)> {
        let mut items: Vec<(NodeId, NodeProfileSample)> =
            self.per_node.iter().map(|(&id, &s)| (id, s)).collect();
        items.sort_by(|a, b| {
            b.1.total_us
                .cmp(&a.1.total_us)
                .then_with(|| b.1.calls.cmp(&a.1.calls))
        });
        items.truncate(limit);
        items
    }
}

/// Live Visual Debugger state attached to `BlueprintGraph` (§44).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GraphDebuggerState {
    pub breakpoints: HashSet<NodeId>,
    pub paused_at: Option<NodeId>,
    /// When `Some(n)`, allows `n` execution steps before pausing again (Step Over / Step Into).
    pub step_allowance: Option<usize>,
    pub watch_variables: Vec<String>,
    /// Bounded recent execution trace `(node_id, node_title)` for visual call/event inspection.
    pub execution_history: Vec<(NodeId, String)>,
    #[serde(default)]
    pub call_stack: Vec<String>,
    #[serde(default)]
    pub error_trace: Vec<String>,
    #[serde(default)]
    pub pause_requested: bool,
}

impl GraphDebuggerState {
    pub fn toggle_breakpoint(&mut self, node_id: NodeId) -> bool {
        if !self.breakpoints.remove(&node_id) {
            self.breakpoints.insert(node_id);
            true
        } else {
            false
        }
    }

    pub fn resume(&mut self) {
        self.paused_at = None;
        self.step_allowance = None;
    }

    pub fn step_over(&mut self) {
        self.paused_at = None;
        self.step_allowance = Some(1);
    }

    pub fn record_step(&mut self, node_id: NodeId, title: &str) {
        if self.execution_history.len() >= 64 {
            self.execution_history.remove(0);
        }
        self.execution_history.push((node_id, title.to_string()));
    }

    pub fn push_call_frame(&mut self, frame: &str) {
        if self.call_stack.len() < 64 {
            self.call_stack.push(frame.to_string());
        }
    }

    pub fn pop_call_frame(&mut self) {
        self.call_stack.pop();
    }

    pub fn push_error(&mut self, msg: impl Into<String>) {
        if self.error_trace.len() >= 64 {
            self.error_trace.remove(0);
        }
        self.error_trace.push(msg.into());
    }
}

/// Networking-readiness replication condition metadata for Blueprint variables (§59).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ReplicationCondition {
    #[default]
    None,
    Always,
    OwnerOnly,
    SkipOwner,
    InitialOnly,
}

/// Networking-readiness RPC authority metadata for Blueprint functions & events (§59).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum RpcMode {
    #[default]
    LocalOnly,
    ServerReliable,
    ClientReliable,
    NetMulticastReliable,
    Unreliable,
}

/// Versioned per-instance persistent state snapshot for Blueprints (§58).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PersistentBlueprintSnapshot {
    pub schema_version: u32,
    pub graph_name: String,
    pub instance_id: String,
    pub saved_variables: HashMap<String, Value>,
}

impl PersistentBlueprintSnapshot {
    pub const CURRENT_SCHEMA_VERSION: u32 = 1;
}

impl crate::BlueprintGraph {
    /// Captures all variables marked `save_game == true && !transient` into a versioned snapshot (§58).
    pub fn capture_persistent_state(
        &self,
        instance_id: impl Into<String>,
    ) -> PersistentBlueprintSnapshot {
        let mut saved_variables = HashMap::new();
        for vd in &self.var_defs {
            if vd.save_game && !vd.transient {
                let val = self
                    .variables
                    .get(&vd.name)
                    .cloned()
                    .unwrap_or_else(|| vd.default_value.clone());
                saved_variables.insert(vd.name.clone(), val);
            }
        }
        PersistentBlueprintSnapshot {
            schema_version: PersistentBlueprintSnapshot::CURRENT_SCHEMA_VERSION,
            graph_name: self.name.clone(),
            instance_id: instance_id.into(),
            saved_variables,
        }
    }

    /// Restores persistent variables from a versioned snapshot, skipping unknown/transient keys (§58).
    /// Returns the number of variables restored.
    pub fn restore_persistent_state(&mut self, snapshot: &PersistentBlueprintSnapshot) -> usize {
        let mut restored = 0usize;
        for vd in &self.var_defs {
            if vd.save_game && !vd.transient {
                if let Some(val) = snapshot.saved_variables.get(&vd.name) {
                    self.variables.insert(vd.name.clone(), val.clone());
                    restored += 1;
                }
            }
        }
        restored
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BlueprintGraph, BlueprintNodeKind, BlueprintVariable, PinType};
    use engine_core::EngineContext;
    use serde_json::json;

    #[test]
    fn untrusted_sandbox_blocks_world_mutation_and_hooks_with_diagnostics() {
        let ctx = EngineContext::new();
        let mut bp = BlueprintGraph::new("BP_UntrustedMod");
        bp.execution_budget = ExecutionBudget::for_trust(ScriptTrustLevel::Untrusted);

        let ev = bp.add_node("BeginPlay", [0.0, 0.0], BlueprintNodeKind::EventBeginPlay);
        let spawn = bp.add_node(
            "SpawnForbidden",
            [220.0, 0.0],
            BlueprintNodeKind::SpawnEntity {
                name: "ForbiddenActor".into(),
                mesh: "cube".into(),
                material: "default".into(),
                position: [0.0, 0.0, 0.0],
            },
        );
        let hook = bp.add_node(
            "HookForbidden",
            [220.0, 120.0],
            BlueprintNodeKind::FireHook {
                hook_name: "sys.admin".into(),
                payload: json!({}),
            },
        );
        let seq = bp.add_node(
            "Seq",
            [110.0, 0.0],
            BlueprintNodeKind::Sequence { count: 2 },
        );
        bp.connect(ev, "exec_out", seq, "exec_in");
        bp.connect(seq, "then_0", spawn, "exec_in");
        bp.connect(seq, "then_1", hook, "exec_in");

        bp.execute_event("BeginPlay", 0.016, &ctx);
        assert!(ctx.world.read().find_by_name("ForbiddenActor").is_none());
        assert_eq!(bp.profiler.violations.len(), 2);
        assert_eq!(
            bp.profiler.violations[0].kind,
            SandboxViolationKind::WorldMutationDenied
        );
        assert_eq!(
            bp.profiler.violations[1].kind,
            SandboxViolationKind::HookAccessDenied
        );
    }

    #[test]
    fn sandbox_step_budget_halts_runaway_for_loop() {
        let ctx = EngineContext::new();
        let mut bp = BlueprintGraph::new("BP_Runaway");
        bp.execution_budget = ExecutionBudget::for_trust(ScriptTrustLevel::ModSandbox);
        bp.execution_budget.max_exec_steps = 10;

        let ev = bp.add_node("BeginPlay", [0.0, 0.0], BlueprintNodeKind::EventBeginPlay);
        let fl = bp.add_node(
            "BigLoop",
            [200.0, 0.0],
            BlueprintNodeKind::ForLoop { start: 0, end: 100 },
        );
        let set = bp.add_node(
            "Count",
            [420.0, 0.0],
            BlueprintNodeKind::SetVariable {
                name: "Counter".into(),
            },
        );
        let one = bp.add_node("One", [200.0, 120.0], BlueprintNodeKind::ConstFloat(1.0));
        bp.connect(ev, "exec_out", fl, "exec_in");
        bp.connect(fl, "loop_body", set, "exec_in");
        bp.connect(one, "value", set, "value");

        bp.execute_event("BeginPlay", 0.016, &ctx);
        assert!(
            bp.profiler
                .violations
                .iter()
                .any(|v| v.kind == SandboxViolationKind::StepBudgetExceeded),
            "expected StepBudgetExceeded violation"
        );
    }

    #[test]
    fn live_debugger_breakpoint_pauses_and_profiler_records_hotspots() {
        let ctx = EngineContext::new();
        let mut bp = BlueprintGraph::new("BP_Debuggable");
        bp.profiler.enabled = true;

        let ev = bp.add_node("BeginPlay", [0.0, 0.0], BlueprintNodeKind::EventBeginPlay);
        let n1 = bp.add_node(
            "SetA",
            [200.0, 0.0],
            BlueprintNodeKind::SetVariable { name: "A".into() },
        );
        let n2 = bp.add_node(
            "SetB",
            [400.0, 0.0],
            BlueprintNodeKind::SetVariable { name: "B".into() },
        );
        let c1 = bp.add_node("C1", [200.0, 120.0], BlueprintNodeKind::ConstFloat(10.0));
        let c2 = bp.add_node("C2", [400.0, 120.0], BlueprintNodeKind::ConstFloat(20.0));
        bp.connect(ev, "exec_out", n1, "exec_in");
        bp.connect(c1, "value", n1, "value");
        bp.connect(n1, "exec_out", n2, "exec_in");
        bp.connect(c2, "value", n2, "value");

        // Set breakpoint on SetB: SetA runs, execution pauses before SetB!
        assert!(bp.debugger.toggle_breakpoint(n2));
        bp.execute_event("BeginPlay", 0.016, &ctx);
        assert_eq!(bp.variables.get("A"), Some(&json!(10.0)));
        assert_eq!(bp.variables.get("B"), None);
        assert_eq!(bp.debugger.paused_at, Some(n2));
        assert_eq!(bp.profiler.per_node.get(&n1).map(|s| s.calls), Some(1));
        assert!(!bp.profiler.hotspots(4).is_empty());

        // Clear breakpoint, resume, and run again -> both execute
        bp.debugger.toggle_breakpoint(n2);
        bp.debugger.resume();
        bp.execute_event("BeginPlay", 0.016, &ctx);
        assert_eq!(bp.variables.get("B"), Some(&json!(20.0)));
        assert!(bp.profiler.heatmap_intensity(n1) > 0.0);
    }

    #[test]
    fn persistent_snapshot_saves_and_restores_only_save_game_non_transient_vars() {
        let mut bp = BlueprintGraph::new("BP_Door");
        let mut v_open = BlueprintVariable::new("IsOpen", PinType::Bool);
        v_open.save_game = true;
        let mut v_temp = BlueprintVariable::new("AnimPhase", PinType::Float);
        v_temp.save_game = true;
        v_temp.transient = true;
        let v_ephemeral = BlueprintVariable::new("FrameCounter", PinType::Int);
        bp.var_defs = vec![v_open, v_temp, v_ephemeral];
        bp.variables.insert("IsOpen".into(), json!(true));
        bp.variables.insert("AnimPhase".into(), json!(0.75));
        bp.variables.insert("FrameCounter".into(), json!(99));

        let snap = bp.capture_persistent_state("Door_01");
        assert_eq!(
            snap.schema_version,
            PersistentBlueprintSnapshot::CURRENT_SCHEMA_VERSION
        );
        assert_eq!(snap.saved_variables.len(), 1);
        assert_eq!(snap.saved_variables.get("IsOpen"), Some(&json!(true)));

        // Reset runtime variables & restore
        bp.variables.insert("IsOpen".into(), json!(false));
        bp.variables.insert("FrameCounter".into(), json!(0));
        let restored = bp.restore_persistent_state(&snap);
        assert_eq!(restored, 1);
        assert_eq!(bp.variables.get("IsOpen"), Some(&json!(true)));
        assert_eq!(bp.variables.get("FrameCounter"), Some(&json!(0)));
    }

    #[test]
    fn machine_readable_blueprint_schema_exports_nodes_pins_and_policies() {
        let schema = crate::schema::build_engine_blueprint_schema();
        assert_eq!(schema.schema_version, 1);
        assert!(schema.pin_types.len() >= 20);
        assert_eq!(schema.trust_policies.len(), 4);
        assert!(schema.nodes.len() >= 60);
        assert!(schema
            .nodes
            .iter()
            .any(|n| n.kind_id == "EventEnhancedInput"));
        assert!(schema
            .nodes
            .iter()
            .any(|n| n.kind_id == "SpawnEntity" && n.mutates_world));
        assert!(schema
            .nodes
            .iter()
            .any(|n| n.kind_id == "MathAdd" && n.is_pure));
    }
}
