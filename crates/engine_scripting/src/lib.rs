//! Complete Unreal Engine 5-Style Visual Scripting (Blueprint) Runtime.
//! Features:
//! - Typed Pins (`Exec`, `Bool`, `Float`, `Int`, `String`, `Vec3`, `Any`)
//! - 30+ Nodes: Events, Flow Control (`Branch`, `Sequence`, `ForLoop`, `FlipFlop`, `DoOnce`, `Delay`),
//!   Variables & Constants, Math/Trig/Random/Logic, World/Entity/Material/Prefab manipulation,
//!   Audio/Hook/Persistence triggers
//! - Stateful runtime (Delay timers, FlipFlop toggle, DoOnce latch)
//! - Live execution trace (`last_executed`) for UE5-style glowing active nodes in the Editor
//! - 100% JSON-serializable for both Humans and AI MCP Agents.

use engine_core::world::{Entity, Transform};
use engine_core::EngineContext;
use glam::Vec3;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

pub mod blueprint_ext;
pub mod nodes;
pub mod rust_nodes;
pub mod vm;
pub use nodes::{BlueprintNodeKind, NodeId, PinDef, PinType};
mod runtime;


#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlueprintNode {
    pub id: NodeId,
    pub title: String,
    pub position: [f32; 2],
    pub kind: BlueprintNodeKind,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlueprintLink {
    pub from_node: NodeId,
    pub from_pin: String,
    pub to_node: NodeId,
    pub to_pin: String,
}

/// UE5 Typed Variable Definition (shown in "My Blueprint -> Variables").
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlueprintVariable {
    pub name: String,
    pub var_type: PinType,
    pub default_value: Value,
    pub category: String,
    /// UE5 "Eye" icon: exposes this variable in the Level Details panel per instance.
    pub instance_editable: bool,
    pub replicated: bool,
    pub tooltip: String,
}

impl BlueprintVariable {
    pub fn new(name: impl Into<String>, var_type: PinType) -> Self {
        let default_value = match var_type {
            PinType::Bool => json!(false),
            PinType::Int => json!(0),
            PinType::Float => json!(0.0),
            PinType::String => json!(""),
            PinType::Vec3 => json!([0.0, 0.0, 0.0]),
            _ => json!(0.0),
        };
        Self {
            name: name.into(),
            var_type,
            default_value,
            category: "Default".into(),
            instance_editable: true,
            replicated: false,
            tooltip: String::new(),
        }
    }
}

/// Reusable UE5 Blueprint Function with its own sub-graph (`FunctionEntry -> ... -> FunctionReturn`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlueprintFunction {
    pub name: String,
    pub category: String,
    pub is_pure: bool,
    pub inputs: Vec<(String, PinType)>,
    pub outputs: Vec<(String, PinType)>,
    pub graph: Box<BlueprintGraph>,
}

/// Reusable UE5 Blueprint Macro with its own sub-graph (`MacroEntry -> ... -> MacroOutput`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlueprintMacro {
    pub name: String,
    pub description: String,
    pub inputs: Vec<(String, PinType)>,
    pub outputs: Vec<(String, PinType)>,
    pub graph: Box<BlueprintGraph>,
}

/// UE5 Event Dispatcher (broadcasts events to listeners & Engine Hooks).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EventDispatcher {
    pub name: String,
    pub params: Vec<(String, PinType)>,
}

/// UE5 Colored Comment Box on the Blueprint Graph canvas.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommentBox {
    pub id: NodeId,
    pub title: String,
    pub position: [f32; 2],
    pub size: [f32; 2],
    pub color: [u8; 3],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[derive(Default)]
pub enum CompileStatus {
    #[default]
    UpToDate,
    Dirty,
    Error,
}


#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CompileReport {
    pub status: CompileStatus,
    pub messages: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlueprintGraph {
    pub name: String,
    pub nodes: HashMap<NodeId, BlueprintNode>,
    pub links: Vec<BlueprintLink>,
    pub variables: HashMap<String, Value>,
    #[serde(default)]
    pub var_defs: Vec<BlueprintVariable>,
    #[serde(default)]
    pub functions: Vec<BlueprintFunction>,
    #[serde(default)]
    pub macros: Vec<BlueprintMacro>,
    #[serde(default)]
    pub dispatchers: Vec<EventDispatcher>,
    #[serde(default)]
    pub comments: Vec<CommentBox>,
    #[serde(default)]
    pub compile_report: CompileReport,

    #[serde(skip)]
    pub last_executed: HashSet<NodeId>,
    #[serde(skip)]
    flip_flop_state: HashMap<NodeId, bool>,
    #[serde(skip)]
    do_once_fired: HashSet<NodeId>,
    #[serde(skip)]
    active_delays: HashMap<NodeId, f32>,
    #[serde(skip)]
    gate_open: HashMap<NodeId, bool>,
    #[serde(skip)]
    timer_accum: HashMap<NodeId, f32>,
    #[serde(skip)]
    last_dt: f32,
}

impl BlueprintGraph {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            nodes: HashMap::new(),
            links: Vec::new(),
            variables: HashMap::new(),
            var_defs: Vec::new(),
            functions: Vec::new(),
            macros: Vec::new(),
            dispatchers: Vec::new(),
            comments: Vec::new(),
            compile_report: CompileReport {
                status: CompileStatus::UpToDate,
                messages: vec!["Blueprint ready.".into()],
            },
            last_executed: HashSet::new(),
            flip_flop_state: HashMap::new(),
            do_once_fired: HashSet::new(),
            active_delays: HashMap::new(),
            gate_open: HashMap::new(),
            timer_accum: HashMap::new(),
            last_dt: 0.016,
        }
    }

    pub fn add_variable(&mut self, var: BlueprintVariable) {
        self.variables.insert(var.name.clone(), var.default_value.clone());
        if !self.var_defs.iter().any(|v| v.name == var.name) {
            self.var_defs.push(var);
        }
        self.compile_report.status = CompileStatus::Dirty;
    }

    pub fn add_function(&mut self, name: impl Into<String>) -> String {
        let name = name.into();
        if self.functions.iter().any(|f| f.name == name) {
            return name;
        }
        let mut sub = BlueprintGraph::new(&name);
        let entry = sub.add_node(
            format!("Fn Entry: {}", name),
            [40.0, 60.0],
            BlueprintNodeKind::FunctionEntry { function_name: name.clone() },
        );
        let ret = sub.add_node("Return Node", [340.0, 60.0], BlueprintNodeKind::FunctionReturn);
        sub.connect(entry, "exec_out", ret, "exec_in");
        self.functions.push(BlueprintFunction {
            name: name.clone(),
            category: "Default".into(),
            is_pure: false,
            inputs: Vec::new(),
            outputs: Vec::new(),
            graph: Box::new(sub),
        });
        self.compile_report.status = CompileStatus::Dirty;
        name
    }

    pub fn add_macro(&mut self, name: impl Into<String>) -> String {
        let name = name.into();
        if self.macros.iter().any(|m| m.name == name) {
            return name;
        }
        let mut sub = BlueprintGraph::new(&name);
        let entry = sub.add_node(
            format!("Macro Inputs: {}", name),
            [40.0, 60.0],
            BlueprintNodeKind::MacroEntry { macro_name: name.clone() },
        );
        let out = sub.add_node("Macro Outputs", [340.0, 60.0], BlueprintNodeKind::MacroOutput);
        sub.connect(entry, "exec_out", out, "exec_in");
        self.macros.push(BlueprintMacro {
            name: name.clone(),
            description: "Reusable Blueprint Macro".into(),
            inputs: Vec::new(),
            outputs: Vec::new(),
            graph: Box::new(sub),
        });
        self.compile_report.status = CompileStatus::Dirty;
        name
    }

    pub fn add_dispatcher(&mut self, name: impl Into<String>) -> String {
        let name = name.into();
        if !self.dispatchers.iter().any(|d| d.name == name) {
            self.dispatchers.push(EventDispatcher {
                name: name.clone(),
                params: Vec::new(),
            });
            self.compile_report.status = CompileStatus::Dirty;
        }
        name
    }

    pub fn add_comment(&mut self, title: impl Into<String>, pos: [f32; 2], size: [f32; 2], color: [u8; 3]) {
        self.comments.push(CommentBox {
            id: Uuid::new_v4(),
            title: title.into(),
            position: pos,
            size,
            color,
        });
    }

    /// Compiles and validates the Blueprint (UE5 "Compile" button):
    /// - Syncs all typed `var_defs` defaults into runtime `variables`
    /// - Verifies `CallFunction`, `CallMacro`, and `CallDispatcher` targets exist
    /// - Checks for broken links referencing deleted nodes
    pub fn compile(&mut self) -> CompileReport {
        let mut errors = Vec::new();
        let mut warnings = Vec::new();

        // Sync typed variable defaults
        for v in &self.var_defs {
            self.variables.entry(v.name.clone()).or_insert_with(|| v.default_value.clone());
        }

        // Remove stale links
        let before_links = self.links.len();
        let node_ids: HashSet<NodeId> = self.nodes.keys().copied().collect();
        self.links.retain(|l| node_ids.contains(&l.from_node) && node_ids.contains(&l.to_node));
        if self.links.len() < before_links {
            warnings.push(format!("Cleaned {} stale link(s).", before_links - self.links.len()));
        }

        // Validate Function, Macro, Dispatcher & Variable nodes
        for node in self.nodes.values() {
            match &node.kind {
                BlueprintNodeKind::CallFunction { function_name } => {
                    if !self.functions.iter().any(|f| f.name == *function_name) {
                        errors.push(format!("Error: Function '{}' not found (node '{}')", function_name, node.title));
                    }
                }
                BlueprintNodeKind::CallMacro { macro_name } => {
                    if !self.macros.iter().any(|m| m.name == *macro_name) {
                        errors.push(format!("Error: Macro '{}' not found (node '{}')", macro_name, node.title));
                    }
                }
                BlueprintNodeKind::CallDispatcher { dispatcher_name } => {
                    if !self.dispatchers.iter().any(|d| d.name == *dispatcher_name) {
                        warnings.push(format!("Warning: Event Dispatcher '{}' not declared", dispatcher_name));
                    }
                }
                BlueprintNodeKind::GetVariable { name } | BlueprintNodeKind::SetVariable { name }
                    if !self.variables.contains_key(name) && !self.var_defs.iter().any(|v| v.name == *name) => {
                        warnings.push(format!("Warning: Variable '{}' is not declared in My Blueprint", name));
                    }
                _ => {}
            }
        }

        let status = if !errors.is_empty() {
            CompileStatus::Error
        } else {
            CompileStatus::UpToDate
        };
        let mut messages = errors;
        messages.extend(warnings);
        if messages.is_empty() {
            messages.push(format!(
                "Compiled '{}' OK ({} nodes, {} functions, {} macros, {} vars).",
                self.name,
                self.nodes.len(),
                self.functions.len(),
                self.macros.len(),
                self.var_defs.len()
            ));
        }

        let report = CompileReport { status, messages };
        self.compile_report = report.clone();
        report
    }

    pub fn add_node(&mut self, title: impl Into<String>, pos: [f32; 2], kind: BlueprintNodeKind) -> NodeId {
        let id = Uuid::new_v4();
        self.nodes.insert(
            id,
            BlueprintNode {
                id,
                title: title.into(),
                position: pos,
                kind,
            },
        );
        id
    }

    pub fn connect(&mut self, from_node: NodeId, from_pin: &str, to_node: NodeId, to_pin: &str) {
        if !self.links.iter().any(|l| {
            l.from_node == from_node && l.from_pin == from_pin && l.to_node == to_node && l.to_pin == to_pin
        }) {
            self.links.push(BlueprintLink {
                from_node,
                from_pin: from_pin.to_string(),
                to_node,
                to_pin: to_pin.to_string(),
            });
        }
    }

    pub fn disconnect_pin(&mut self, node_id: NodeId, pin_name: &str) {
        self.links.retain(|l| {
            !((l.from_node == node_id && l.from_pin == pin_name)
                || (l.to_node == node_id && l.to_pin == pin_name))
        });
    }
}

#[derive(Default)]
pub struct BlueprintLibrary {
    pub graphs: std::collections::BTreeMap<String, BlueprintGraph>,
    pub enabled: HashMap<String, bool>,
}

impl BlueprintLibrary {
    pub fn new() -> std::sync::Arc<parking_lot::RwLock<Self>> {
        std::sync::Arc::new(parking_lot::RwLock::new(Self::default()))
    }

    pub fn insert(&mut self, graph: BlueprintGraph) {
        let name = graph.name.clone();
        self.graphs.insert(name.clone(), graph);
        self.enabled.insert(name, true);
    }

    pub fn tick_all(&mut self, dt: f32, ctx: &EngineContext) {
        for (name, graph) in &mut self.graphs {
            if *self.enabled.get(name).unwrap_or(&true) {
                graph.execute_event("Tick", dt, ctx);
            }
        }
    }

    pub fn dispatch_hook(&mut self, hook_name: &str, ctx: &EngineContext) {
        for (name, graph) in &mut self.graphs {
            if *self.enabled.get(name).unwrap_or(&true) {
                graph.execute_event(hook_name, 0.016, ctx);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_blueprint_branch_flipflop_delay_and_hook() {
        let ctx = EngineContext::new();
        let fired = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let f_clone = std::sync::Arc::clone(&fired);
        ctx.hooks.add_action("bp.test_triggered", 10, "test", move |_, _| {
            f_clone.store(true, std::sync::atomic::Ordering::Relaxed);
        });

        let mut bp = BlueprintGraph::new("DoorLogic");
        let start = bp.add_node("BeginPlay", [0.0, 0.0], BlueprintNodeKind::EventBeginPlay);
        let c1 = bp.add_node("10", [0.0, 80.0], BlueprintNodeKind::ConstFloat(10.0));
        let c2 = bp.add_node("5", [0.0, 120.0], BlueprintNodeKind::ConstFloat(5.0));
        let cmp = bp.add_node("10 > 5", [120.0, 100.0], BlueprintNodeKind::CompareGreater);
        let branch = bp.add_node("Branch", [260.0, 0.0], BlueprintNodeKind::Branch);
        let delay = bp.add_node("Delay 0.1s", [380.0, 0.0], BlueprintNodeKind::Delay { seconds: 0.1 });
        let hook = bp.add_node(
            "FireHook",
            [520.0, 0.0],
            BlueprintNodeKind::FireHook {
                hook_name: "bp.test_triggered".into(),
                payload: json!({"door": "front"}),
            },
        );

        bp.connect(c1, "out", cmp, "a");
        bp.connect(c2, "out", cmp, "b");
        bp.connect(cmp, "out", branch, "condition");
        bp.connect(start, "exec_out", branch, "exec_in");
        bp.connect(branch, "true", delay, "exec_in");
        bp.connect(delay, "completed", hook, "exec_in");

        bp.execute_event("BeginPlay", 0.016, &ctx);
        assert!(!fired.load(std::sync::atomic::Ordering::Relaxed), "Delay should not fire immediately");
        bp.execute_event("Tick", 0.12, &ctx);
        assert!(fired.load(std::sync::atomic::Ordering::Relaxed), "Delay should fire after 0.12s");
    }

    #[test]
    fn test_ue5_functions_macros_variables_and_compiler() {
        let ctx = EngineContext::new();
        let mut bp = BlueprintGraph::new("BP_HeroLogic");

        // 1. Typed Variable
        bp.add_variable(BlueprintVariable::new("Score", PinType::Float));

        // 2. Function that sets Score = 42.0
        bp.add_function("AddBonus");
        {
            let f = bp.functions.iter_mut().find(|f| f.name == "AddBonus").unwrap();
            let entry = f.graph.nodes.values().find(|n| matches!(n.kind, BlueprintNodeKind::FunctionEntry { .. })).unwrap().id;
            let c42 = f.graph.add_node("42", [100.0, 140.0], BlueprintNodeKind::ConstFloat(42.0));
            let set_v = f.graph.add_node("Set Score", [200.0, 60.0], BlueprintNodeKind::SetVariable { name: "Score".into() });
            f.graph.connect(c42, "out", set_v, "value");
            f.graph.connect(entry, "exec_out", set_v, "exec_in");
        }

        // 3. Macro that logs
        bp.add_macro("LogMacro");
        // 4. Event Dispatcher
        bp.add_dispatcher("OnScoreChanged");

        // Wire BeginPlay -> CallFunction(AddBonus) -> CallMacro(LogMacro) -> CallDispatcher(OnScoreChanged)
        let begin = bp.add_node("BeginPlay", [0.0, 0.0], BlueprintNodeKind::EventBeginPlay);
        let call_fn = bp.add_node("AddBonus", [160.0, 0.0], BlueprintNodeKind::CallFunction { function_name: "AddBonus".into() });
        let call_mac = bp.add_node("LogMacro", [320.0, 0.0], BlueprintNodeKind::CallMacro { macro_name: "LogMacro".into() });
        let call_disp = bp.add_node("Call OnScoreChanged", [480.0, 0.0], BlueprintNodeKind::CallDispatcher { dispatcher_name: "OnScoreChanged".into() });
        bp.connect(begin, "exec_out", call_fn, "exec_in");
        bp.connect(call_fn, "exec_out", call_mac, "exec_in");
        bp.connect(call_mac, "exec_out", call_disp, "exec_in");

        let report = bp.compile();
        assert_eq!(report.status, CompileStatus::UpToDate);

        bp.execute_event("BeginPlay", 0.016, &ctx);
        assert_eq!(bp.variables.get("Score").and_then(|v| v.as_f64()), Some(42.0));
    }

    #[test]
    fn test_advanced_gamedev_nodes_gate_switch_arrays_vec3_strings() {
        let ctx = EngineContext::new();
        let mut bp = BlueprintGraph::new("BP_GameLogic");

        let begin = bp.add_node("BeginPlay", [0.0, 0.0], BlueprintNodeKind::EventBeginPlay);
        let inc = bp.add_node("Score +10", [120.0, 0.0], BlueprintNodeKind::IncrementVar { name: "Score".into(), delta: 10.0 });
        let gate = bp.add_node("Gate", [240.0, 0.0], BlueprintNodeKind::Gate { start_open: true });
        let item = bp.add_node("Sword", [240.0, 100.0], BlueprintNodeKind::ConstString("IronSword".into()));
        let push = bp.add_node("Add to Inventory", [360.0, 0.0], BlueprintNodeKind::ArrayPush { array_var: "Inventory".into() });
        let idx = bp.add_node("Case 1", [360.0, 100.0], BlueprintNodeKind::ConstInt(1));
        let sw = bp.add_node("SwitchOnInt", [480.0, 0.0], BlueprintNodeKind::SwitchOnInt);
        let dmg = bp.add_node("Apply Damage", [600.0, 0.0], BlueprintNodeKind::ApplyDamage { target_name: "Goblin".into(), amount: 25.0 });

        bp.connect(begin, "exec_out", inc, "exec_in");
        bp.connect(inc, "exec_out", gate, "exec_in");
        bp.connect(item, "out", push, "item");
        bp.connect(gate, "exec_out", push, "exec_in");
        bp.connect(idx, "out", sw, "selection");
        bp.connect(push, "exec_out", sw, "exec_in");
        bp.connect(sw, "case_1", dmg, "exec_in");

        bp.execute_event("BeginPlay", 0.016, &ctx);
        assert_eq!(bp.variables.get("Score").and_then(|v| v.as_f64()), Some(10.0));
        assert_eq!(bp.variables.get("Inventory").and_then(|v| v.as_array()).map(|a| a.len()), Some(1));
        assert_eq!(bp.variables.get("Goblin_HP").and_then(|v| v.as_f64()), Some(75.0));
    }
}
