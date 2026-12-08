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
pub mod components;
pub mod nodes;
mod nodes_rust;
pub mod rust_nodes;
pub mod vm;
pub use components::{BlueprintComponent, BlueprintComponentKind};
pub use nodes::{BlueprintNodeKind, NodeId, PinDef, PinType};
mod runtime;
mod runtime_rust;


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

/// UE5 Typed Variable Definition (shown in "My Blueprint -> Variables" & Structure Editor).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlueprintVariable {
    pub name: String,
    pub var_type: PinType,
    /// Concrete target type for References, Structs, Enums, and Interfaces (e.g. `"BP_ZombieEnemy"`, `"Actor"`, `"F_ItemData"`, `"E_NavigationArea"`, `"BPI_Interactable"`).
    #[serde(default)]
    pub subtype: String,
    pub default_value: Value,
    pub category: String,
    /// UE5 "Eye" icon: exposes this variable in the Level Details panel per instance.
    pub instance_editable: bool,
    pub replicated: bool,
    pub tooltip: String,
}

impl BlueprintVariable {
    pub fn default_value_for(var_type: PinType) -> Value {
        match var_type {
            PinType::Bool => json!(false),
            PinType::Byte | PinType::Int | PinType::Int64 | PinType::Enum => json!(0),
            PinType::Float => json!(0.0),
            PinType::Name
            | PinType::String
            | PinType::Text
            | PinType::ObjectRef
            | PinType::ClassRef
            | PinType::SoftObjectRef
            | PinType::SoftClassRef
            | PinType::Interface => json!(""),
            PinType::Vec3 | PinType::Rotator => json!([0.0, 0.0, 0.0]),
            PinType::Transform => json!({
                "location": [0.0, 0.0, 0.0],
                "rotation": [0.0, 0.0, 0.0],
                "scale": [1.0, 1.0, 1.0]
            }),
            PinType::Struct => json!({}),
            _ => json!(0.0),
        }
    }

    pub fn new(name: impl Into<String>, var_type: PinType) -> Self {
        let subtype = match var_type {
            PinType::ObjectRef | PinType::ClassRef | PinType::SoftObjectRef | PinType::SoftClassRef => "Actor".into(),
            PinType::Interface => "BPI_Interactable".into(),
            PinType::Struct => "Vector2D".into(),
            PinType::Enum => "E_CustomEnum".into(),
            _ => String::new(),
        };
        Self {
            name: name.into(),
            var_type,
            subtype,
            default_value: Self::default_value_for(var_type),
            category: "Default".into(),
            instance_editable: true,
            replicated: false,
            tooltip: String::new(),
        }
    }

    /// Formats the UE5-style type badge label (e.g. `"BP_ZombieEnemy (Object Ref)"`, `"Rotator"`, `"Transform"`).
    pub fn display_type_label(&self) -> String {
        if self.subtype.is_empty() {
            return self.var_type.ue5_name().to_string();
        }
        match self.var_type {
            PinType::ObjectRef => format!("{} (Object Ref)", self.subtype),
            PinType::ClassRef => format!("{} (Class Ref)", self.subtype),
            PinType::SoftObjectRef => format!("{} (Soft Obj Ref)", self.subtype),
            PinType::SoftClassRef => format!("{} (Soft Cls Ref)", self.subtype),
            PinType::Struct | PinType::Enum | PinType::Interface => self.subtype.clone(),
            _ => self.var_type.ue5_name().to_string(),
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

fn default_parent_class() -> String {
    "Actor".into()
}

/// Pre-indexed per-node adjacency table so `BlueprintGraph::execute_event` performs
/// ZERO heap `String` allocations on pin lookups!
#[derive(Debug, Clone, Default)]
pub(crate) struct CompiledGraphCache {
    pub(crate) built_for: Option<(usize, usize)>,
    pub(crate) tick_nodes: Vec<NodeId>,
    pub(crate) begin_play_nodes: Vec<NodeId>,
    pub(crate) timer_nodes: Vec<(NodeId, f32)>,
    /// `from_node -> Vec<(from_pin, to_node, to_pin)>`
    pub(crate) outgoing_exec: HashMap<NodeId, Vec<(String, NodeId, String)>>,
    /// `to_node -> Vec<(to_pin, from_node, from_pin)>`
    pub(crate) incoming_data: HashMap<NodeId, Vec<(String, NodeId, String)>>,
}

/// Per-event single-output pure-node memoization table (`NodeId -> Value`, zero `String` key cloning!).
#[derive(Default)]
pub(crate) struct PureMemoTable(pub(crate) std::cell::UnsafeCell<HashMap<NodeId, Value>>);

// Safety: `BlueprintGraph::execute_event` requires `&mut self`, guaranteeing exclusive single-thread
// access to `PureMemoTable` throughout event evaluation; `Clone` creates a fresh independent table.
unsafe impl Send for PureMemoTable {}
unsafe impl Sync for PureMemoTable {}

impl PureMemoTable {
    #[inline]
    pub(crate) fn clear(&mut self) {
        self.0.get_mut().clear();
    }
}

impl std::fmt::Debug for PureMemoTable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("PureMemoTable").finish()
    }
}

impl Clone for PureMemoTable {
    fn clone(&self) -> Self {
        Self::default()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlueprintGraph {
    pub name: String,
    /// UE5 Parent Class in `ClassRegistry` (e.g. `"Actor"`, `"Character"`, `"Pawn"`, or another `"BP_*"`).
    #[serde(default = "default_parent_class")]
    pub parent_class: String,
    /// Decoupled UE5 Blueprint Interfaces implemented by this Blueprint (e.g. `"BPI_Interactable"`).
    #[serde(default)]
    pub implemented_interfaces: Vec<String>,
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
    pub components: Vec<BlueprintComponent>,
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
    pub(crate) cooldown_state: HashMap<NodeId, f32>,
    #[serde(skip)]
    pub(crate) last_interface_payload: (String, f64, String, [f32; 3]),
    #[serde(skip)]
    last_dt: f32,
    #[serde(skip)]
    pub(crate) compiled_cache: CompiledGraphCache,
    #[serde(skip)]
    pub(crate) pure_memo: PureMemoTable,
}

impl BlueprintGraph {
    pub fn new(name: impl Into<String>) -> Self {
        let name = name.into();
        let lower = name.to_lowercase();
        let parent_class = if lower.contains("character")
            || lower.contains("survivor")
            || lower.contains("zombie")
            || (lower.contains("player") && !lower.contains("start"))
        {
            "Character"
        } else if lower.contains("gamemode") {
            "GameModeBase"
        } else if lower.contains("widget") || lower.starts_with("wbp_") {
            "UserWidget"
        } else if lower.contains("light") || lower.contains("lantern") {
            "PointLightActor"
        } else if lower.contains("camera") {
            "CameraActor"
        } else if lower.contains("trigger") || lower.contains("zone") {
            "TriggerVolume"
        } else {
            "Actor"
        }
        .to_string();
        Self {
            name,
            parent_class,
            implemented_interfaces: Vec::new(),
            nodes: HashMap::new(),
            links: Vec::new(),
            variables: HashMap::new(),
            var_defs: Vec::new(),
            functions: Vec::new(),
            macros: Vec::new(),
            dispatchers: Vec::new(),
            comments: Vec::new(),
            components: Vec::new(),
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
            cooldown_state: HashMap::new(),
            last_interface_payload: (String::new(), 0.0, String::new(), [0.0; 3]),
            last_dt: 0.016,
            compiled_cache: CompiledGraphCache::default(),
            pure_memo: PureMemoTable::default(),
        }
    }

    /// Creates a UE5 Child Blueprint inheriting this Blueprint's class, Components, Variables, and Interfaces!
    pub fn create_child_blueprint(&self, child_name: impl Into<String>) -> Self {
        let child_name = child_name.into();
        let mut child = Self::new(&child_name);
        child.parent_class = self.name.clone();
        child.implemented_interfaces = self.implemented_interfaces.clone();
        child.components = self.components.clone();
        child.var_defs = self.var_defs.clone();
        child.variables = self.variables.clone();
        let bp_node = child.add_node("Event BeginPlay (Override)", [60.0, 60.0], BlueprintNodeKind::EventBeginPlay);
        let log_node = child.add_node(
            format!("Child {} Ready", child_name),
            [320.0, 60.0],
            BlueprintNodeKind::PrintLog {
                message: format!("[Child Blueprint] {} spawned (Parent: {})", child_name, self.name),
            },
        );
        child.connect(bp_node, "exec_out", log_node, "exec_in");
        child
    }

    /// Dispatches a decoupled Blueprint Interface message directly to matching `EventOnInterfaceMessage` nodes!
    #[allow(clippy::too_many_arguments)]
    pub fn execute_interface_message(
        &mut self,
        interface_name: &str,
        function_name: &str,
        sender: &str,
        float_val: f64,
        string_val: &str,
        vec3_val: [f32; 3],
        ctx: &EngineContext,
    ) -> bool {
        let matching_ids: Vec<NodeId> = self
            .nodes
            .iter()
            .filter_map(|(&id, n)| match &n.kind {
                BlueprintNodeKind::EventOnInterfaceMessage {
                    interface_name: i,
                    function_name: f,
                } if i.eq_ignore_ascii_case(interface_name) && f.eq_ignore_ascii_case(function_name) => Some(id),
                _ => None,
            })
            .collect();
        if matching_ids.is_empty() {
            return false;
        }
        self.last_interface_payload = (sender.to_string(), float_val, string_val.to_string(), vec3_val);
        for id in matching_ids {
            self.last_executed.insert(id);
            let mut steps = 0;
            self.exec_from_pin(id, "exec_out", 0.016, ctx, &mut steps);
        }
        true
    }

    pub fn add_variable(&mut self, var: BlueprintVariable) {
        self.variables.insert(var.name.clone(), var.default_value.clone());
        if !self.var_defs.iter().any(|v| v.name == var.name) {
            self.var_defs.push(var);
        }
        self.compile_report.status = CompileStatus::Dirty;
    }

    /// Generates the next unique component ID in this Blueprint.
    pub fn next_component_id(&self) -> u64 {
        self.components.iter().map(|c| c.id).max().unwrap_or(0) + 1
    }

    /// Adds a new UE5 Component to this Blueprint with a unique name and returns its ID.
    pub fn add_component(
        &mut self,
        kind: BlueprintComponentKind,
        parent_id: Option<u64>,
    ) -> u64 {
        self.ensure_default_components();
        let id = self.next_component_id();
        let base = kind.default_base_name();
        let mut name = base.to_string();
        let mut idx = 1u32;
        while self.components.iter().any(|c| c.name == name) {
            name = format!("{}_{}", base, idx);
            idx += 1;
        }
        let parent = parent_id.or_else(|| self.components.first().map(|c| c.id));
        self.components.push(BlueprintComponent::new(id, name, kind, parent));
        self.compile_report.status = CompileStatus::Dirty;
        id
    }

    /// Removes a non-root component by ID (re-parenting any children to the root).
    pub fn remove_component(&mut self, comp_id: u64) -> bool {
        let root_id = self.components.first().map(|c| c.id);
        if root_id == Some(comp_id) {
            return false;
        }
        let before = self.components.len();
        self.components.retain(|c| c.id != comp_id);
        if self.components.len() != before {
            for c in &mut self.components {
                if c.parent_id == Some(comp_id) {
                    c.parent_id = root_id;
                }
            }
            self.compile_report.status = CompileStatus::Dirty;
            true
        } else {
            false
        }
    }

    /// Ensures this Blueprint has UE5-style default Components matching its class/name.
    pub fn ensure_default_components(&mut self) {
        if self.components.is_empty() {
            self.components = components::default_components_for_blueprint(&self.name);
        }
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

    #[test]
    fn blueprint_evaluates_shared_decision_asset_from_boolean_context_variables() {
        let ctx = EngineContext::new();
        let asset = engine_gameplay::ai_framework::DecisionAsset::example_assets()
            .remove("BT_Guard_Default").unwrap();
        let dir = std::env::temp_dir().join(format!("bp-ai-decision-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let asset_path = dir.join("guard.json");
        std::fs::write(&asset_path, serde_json::to_vec(&asset).unwrap()).unwrap();

        let mut bp = BlueprintGraph::new("BP_AiDecisionProbe");
        bp.variables.insert("low_health".into(), json!(false));
        bp.variables.insert("has_line_of_sight".into(), json!(true));
        let begin = bp.add_node("Begin Play", [0.0, 0.0], BlueprintNodeKind::EventBeginPlay);
        let evaluate = bp.add_node("Evaluate Decision", [180.0, 0.0], BlueprintNodeKind::GameEvaluateDecisionAsset { asset_path: asset_path.to_string_lossy().to_string() });
        let set_action = bp.add_node("Store Selected Action", [380.0, 0.0], BlueprintNodeKind::SetVariable { name: "selected_action".into() });
        bp.connect(begin, "exec_out", set_action, "exec_in");
        bp.connect(evaluate, "action_id", set_action, "value");
        bp.execute_event("BeginPlay", 1.0 / 60.0, &ctx);

        assert_eq!(bp.variables.get("selected_action").and_then(Value::as_str), Some("engage"));
        let outputs = BlueprintNodeKind::GameEvaluateDecisionAsset { asset_path: asset_path.to_string_lossy().to_string() }.pins().1;
        assert!(outputs.iter().any(|pin| pin.name == "valid"));
        assert!(outputs.iter().any(|pin| pin.name == "priority"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn test_all_24_blueprint_vfx_nodes_and_event_callbacks() {
        let ctx = EngineContext::new();
        let cmd_count = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let c1 = cmd_count.clone();
        ctx.hooks.add_action("vfx.command", 10, "test_vfx_cmd", move |_, _| {
            c1.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        });
        let c2 = cmd_count.clone();
        ctx.hooks.add_action("niagara.spawn_at_location", 10, "test_vfx_spawn", move |_, _| {
            c2.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        });
        let c3 = cmd_count.clone();
        ctx.hooks.add_action("niagara.set_user_param", 10, "test_vfx_param", move |_, _| {
            c3.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        });

        let mut bp = BlueprintGraph::new("BP_VfxControllerTest");
        let begin = bp.add_node("BeginPlay", [0.0, 0.0], BlueprintNodeKind::EventBeginPlay);
        let chain = [
            bp.add_node("SpawnVfx", [100.0, 0.0], BlueprintNodeKind::SpawnVfx { system_name: "NS_Fire_Campfire".into(), tag: "HeroFire".into() }),
            bp.add_node("SpawnAttached", [200.0, 0.0], BlueprintNodeKind::SpawnVfxAttached { system_name: "NS_Anime_Aura".into(), entity_name: "Player".into(), socket_name: "spine_02".into(), tag: "HeroAura".into() }),
            bp.add_node("SpawnAtLoc", [300.0, 0.0], BlueprintNodeKind::SpawnVfxAtLocation { system_name: "NS_Hit_Explosion".into(), location: [1.0, 2.0, 3.0], scale: 1.5, tag: "Boom".into() }),
            bp.add_node("SpawnComp", [400.0, 0.0], BlueprintNodeKind::SpawnVfxComposition { composition_id: "COMP_CinematicEnergyBlast".into(), location: [0.0, 1.0, 0.0], scale: 1.0 }),
            bp.add_node("SetParam", [500.0, 0.0], BlueprintNodeKind::SetVfxParameter { instance_tag: "HeroFire".into(), param_name: "User.Radius".into(), value: 2.5 }),
            bp.add_node("SetColor", [600.0, 0.0], BlueprintNodeKind::SetVfxColor { instance_tag: "HeroFire".into(), rgba: [0.2, 0.7, 1.0, 1.0] }),
            bp.add_node("SetIntensity", [700.0, 0.0], BlueprintNodeKind::SetVfxIntensity { instance_tag: "HeroFire".into(), intensity: 3.0 }),
            bp.add_node("SetDir", [800.0, 0.0], BlueprintNodeKind::SetVfxDirection { instance_tag: "HeroFire".into(), direction: [0.0, 1.0, 0.0] }),
            bp.add_node("SetScale", [900.0, 0.0], BlueprintNodeKind::SetVfxScale { instance_tag: "HeroFire".into(), scale: 1.8 }),
            bp.add_node("SetQuality", [1000.0, 0.0], BlueprintNodeKind::SetVfxQuality { instance_tag: "HeroFire".into(), quality: "Ultra".into() }),
            bp.add_node("Burst", [1100.0, 0.0], BlueprintNodeKind::TriggerVfxBurst { instance_tag: "HeroFire".into(), count: 32 }),
            bp.add_node("EnableEm", [1200.0, 0.0], BlueprintNodeKind::EnableVfxEmitter { instance_tag: "HeroFire".into(), emitter_name: "*".into() }),
            bp.add_node("DisableEm", [1300.0, 0.0], BlueprintNodeKind::DisableVfxEmitter { instance_tag: "HeroFire".into(), emitter_name: "Smoke".into() }),
            bp.add_node("AttachSock", [1400.0, 0.0], BlueprintNodeKind::AttachVfxToSocket { instance_tag: "HeroFire".into(), entity_name: "Player".into(), socket_name: "hand_r".into() }),
            bp.add_node("SetVF", [1500.0, 0.0], BlueprintNodeKind::SetVfxVectorField { instance_tag: "HeroFire".into(), strength: 2.5, frequency: 1.4 }),
            bp.add_node("SetCol", [1600.0, 0.0], BlueprintNodeKind::SetVfxCollisionMode { instance_tag: "HeroFire".into(), enabled: true, restitution: 0.5 }),
            bp.add_node("Pause", [1700.0, 0.0], BlueprintNodeKind::PauseVfx { instance_tag: "HeroFire".into() }),
            bp.add_node("Play", [1800.0, 0.0], BlueprintNodeKind::PlayVfx { instance_tag: "HeroFire".into() }),
            bp.add_node("Stop", [1900.0, 0.0], BlueprintNodeKind::StopVfx { instance_tag: "HeroFire".into() }),
            bp.add_node("Destroy", [2000.0, 0.0], BlueprintNodeKind::DestroyVfx { instance_tag: "HeroAura".into() }),
        ];
        let mut prev = begin;
        for &n in &chain {
            bp.connect(prev, "exec_out", n, "exec_in");
            prev = n;
        }

        // Pure GetVfxStatus + 3 VFX Event entry nodes
        let status = bp.add_node("GetStatus", [0.0, 140.0], BlueprintNodeKind::GetVfxStatus { instance_tag: "HeroFire".into() });
        assert_eq!(bp.nodes[&status].kind.pins().1.len(), 2);
        let ev_fin = bp.add_node("OnFinished", [0.0, 220.0], BlueprintNodeKind::EventOnVfxFinished { tag_filter: "Boom".into() });
        let inc_fin = bp.add_node("CountFin", [180.0, 220.0], BlueprintNodeKind::IncrementVar { name: "FinishedCount".into(), delta: 1.0 });
        bp.connect(ev_fin, "exec_out", inc_fin, "exec_in");

        let ev_col = bp.add_node("OnCollision", [0.0, 300.0], BlueprintNodeKind::EventOnVfxCollision { tag_filter: "HeroFire".into() });
        let inc_col = bp.add_node("CountCol", [180.0, 300.0], BlueprintNodeKind::IncrementVar { name: "CollisionCount".into(), delta: 1.0 });
        bp.connect(ev_col, "exec_out", inc_col, "exec_in");

        let ev_cus = bp.add_node("OnVfxEvent", [0.0, 380.0], BlueprintNodeKind::EventOnVfxEvent { event_name: "ImpactPeak".into() });
        let inc_cus = bp.add_node("CountEvt", [180.0, 380.0], BlueprintNodeKind::IncrementVar { name: "CustomEvtCount".into(), delta: 1.0 });
        bp.connect(ev_cus, "exec_out", inc_cus, "exec_in");

        bp.execute_event("BeginPlay", 0.016, &ctx);
        assert_eq!(cmd_count.load(std::sync::atomic::Ordering::Relaxed), 20);

        bp.execute_event("OnVfxFinished:Boom", 0.016, &ctx);
        bp.execute_event("OnVfxCollision:HeroFire", 0.016, &ctx);
        bp.execute_event("OnVfxEvent:ImpactPeak", 0.016, &ctx);
        assert_eq!(bp.variables.get("FinishedCount").and_then(|v| v.as_f64()), Some(1.0));
        assert_eq!(bp.variables.get("CollisionCount").and_then(|v| v.as_f64()), Some(1.0));
        assert_eq!(bp.variables.get("CustomEvtCount").and_then(|v| v.as_f64()), Some(1.0));
    }
}
