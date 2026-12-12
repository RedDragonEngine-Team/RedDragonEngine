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
pub mod blueprint_suite;
pub mod components;
pub mod dragonscript_lang;
pub mod m50_subsystem_nodes;
pub mod math_transform;
pub mod nodes;
mod nodes_rust;
pub mod rust_nodes;
pub mod sandbox;
pub mod schema;
pub mod trace;
pub mod ue5_core_nodes;
pub mod visual_graph;
pub mod vm;
pub use components::{BlueprintComponent, BlueprintComponentKind};
pub use nodes::{BlueprintNodeKind, NodeId, PinDef, PinType};
pub use trace::BpHitResult;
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

/// UE5 Variable Container Type (Single, Array, Set, Map).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum VariableContainer {
    #[default]
    Single,
    Array,
    Set,
    Map,
}

impl VariableContainer {
    pub const ALL: [VariableContainer; 4] = [
        VariableContainer::Single,
        VariableContainer::Array,
        VariableContainer::Set,
        VariableContainer::Map,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Single => "Single",
            Self::Array => "Array",
            Self::Set => "Set",
            Self::Map => "Map",
        }
    }
}

fn default_map_value_type() -> PinType {
    PinType::Float
}

/// UE5 Typed Variable Definition (shown in "My Blueprint -> Variables" & Structure Editor).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlueprintVariable {
    pub name: String,
    pub var_type: PinType,
    /// UE5 Variable Container (`Single`, `Array`, `Set`, `Map`).
    #[serde(default)]
    pub container: VariableContainer,
    /// Concrete target type for References, Structs, Enums, and Interfaces (e.g. `"BP_ZombieEnemy"`, `"Actor"`, `"F_ItemData"`, `"E_NavigationArea"`, `"BPI_Interactable"`).
    #[serde(default)]
    pub subtype: String,
    /// Value PinType when `container == VariableContainer::Map` (Key type is `var_type`).
    #[serde(default = "default_map_value_type")]
    pub map_value_type: PinType,
    /// Value subtype when `container == VariableContainer::Map`.
    #[serde(default)]
    pub map_value_subtype: String,
    pub default_value: Value,
    pub category: String,
    /// UE5 "Eye" icon: exposes this variable in the Level Details panel per instance.
    pub instance_editable: bool,
    pub replicated: bool,
    #[serde(default)]
    pub expose_on_spawn: bool,
    #[serde(default)]
    pub is_private: bool,
    /// Marks this variable for per-instance persistent Save/Load snapshots (§58).
    #[serde(default)]
    pub save_game: bool,
    /// Transient runtime-only variable excluded from serialization & save snapshots (§7, §58).
    #[serde(default)]
    pub transient: bool,
    /// Read-only in Blueprint graphs & Inspector (§7).
    #[serde(default)]
    pub read_only: bool,
    /// Networking-readiness replication condition metadata (§59).
    #[serde(default)]
    pub replication_condition: sandbox::ReplicationCondition,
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
            | PinType::Interface
            | PinType::Delegate => json!(""),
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

    pub fn default_value_for_container(var_type: PinType, container: VariableContainer) -> Value {
        match container {
            VariableContainer::Single => Self::default_value_for(var_type),
            VariableContainer::Array | VariableContainer::Set => json!([]),
            VariableContainer::Map => json!({}),
        }
    }

    pub fn new(name: impl Into<String>, var_type: PinType) -> Self {
        let subtype = match var_type {
            PinType::ObjectRef
            | PinType::ClassRef
            | PinType::SoftObjectRef
            | PinType::SoftClassRef => "Actor".into(),
            PinType::Interface => "BPI_Interactable".into(),
            PinType::Delegate => "EventDelegate".into(),
            PinType::Struct => "Vector2D".into(),
            PinType::Enum => "E_CustomEnum".into(),
            _ => String::new(),
        };
        Self {
            name: name.into(),
            var_type,
            container: VariableContainer::Single,
            subtype,
            map_value_type: PinType::Float,
            map_value_subtype: String::new(),
            default_value: Self::default_value_for(var_type),
            category: "Default".into(),
            instance_editable: true,
            replicated: false,
            expose_on_spawn: false,
            is_private: false,
            save_game: false,
            transient: false,
            read_only: false,
            replication_condition: sandbox::ReplicationCondition::None,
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

fn default_dispatcher_category() -> String {
    "Event Dispatchers".into()
}

/// UE5 additional Event Graph (`GRAPHS` section: e.g. `NewGraph_0`, `CombatGraph`, etc.).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlueprintEventGraph {
    pub name: String,
    pub graph: Box<BlueprintGraph>,
}

/// UE5 Event Dispatcher (broadcasts decoupled events to bound listeners & Engine Hooks).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EventDispatcher {
    pub name: String,
    pub params: Vec<(String, PinType)>,
    #[serde(default = "default_dispatcher_category")]
    pub category: String,
    #[serde(default)]
    pub tooltip: String,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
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

#[derive(Debug, Serialize)]
pub struct GraphCompileReport {
    pub path: Vec<(&'static str, String)>,
    pub report: CompileReport,
}

fn default_parent_class() -> String {
    "Actor".into()
}

/// Pre-indexed entry nodes and adjacency for the graph interpreter.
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
    pub(crate) shared_outputs: HashMap<NodeId, HashSet<String>>,
}

/// Runtime state of an active UE5 Blueprint Timer created by `Set Timer by Event`
/// or `Set Timer by Function Name` (`FTimerHandle` / `FTimerManager`).
#[derive(Debug, Clone)]
pub struct ActiveBpTimer {
    pub handle: String,
    pub event_name: String,
    pub is_function: bool,
    pub rate: f32,
    pub looping: bool,
    pub max_once_per_frame: bool,
    pub remaining: f32,
    pub elapsed: f32,
    pub paused: bool,
    pub source_node: NodeId,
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
    pub extra_graphs: Vec<BlueprintEventGraph>,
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
    /// Sandbox trust tier & configurable runtime execution budget (§57, §70).
    #[serde(default)]
    pub execution_budget: sandbox::ExecutionBudget,

    #[serde(skip)]
    pub last_executed: HashSet<NodeId>,
    /// Live per-node profiler & sandbox violation log (§45, §57).
    #[serde(skip)]
    pub profiler: sandbox::GraphRuntimeProfiler,
    /// Live visual debugger state (breakpoints, pause/step, watch list, trace history) (§44).
    #[serde(skip)]
    pub debugger: sandbox::GraphDebuggerState,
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
    pub(crate) active_timers: HashMap<String, ActiveBpTimer>,
    #[serde(skip)]
    pub(crate) last_timer_handles: HashMap<NodeId, String>,
    #[serde(skip)]
    pub(crate) cooldown_state: HashMap<NodeId, f32>,
    #[serde(skip)]
    pub(crate) last_interface_payload: (String, f64, String, [f32; 3]),
    #[serde(skip)]
    pub(crate) last_hit_result: BpHitResult,
    #[serde(skip)]
    pub(crate) last_trace_hits: Vec<BpHitResult>,
    #[serde(skip)]
    pub(crate) last_overlap_actors: Vec<String>,
    #[serde(skip)]
    last_dt: f32,
    #[serde(skip)]
    pub(crate) enhanced_input_event: Option<engine_core::enhanced_input::ActionInstanceState>,
    #[serde(skip)]
    pub(crate) compiled_cache: CompiledGraphCache,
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
            extra_graphs: Vec::new(),
            macros: Vec::new(),
            dispatchers: Vec::new(),
            comments: Vec::new(),
            components: Vec::new(),
            compile_report: CompileReport {
                status: CompileStatus::UpToDate,
                messages: vec!["Blueprint ready.".into()],
            },
            execution_budget: sandbox::ExecutionBudget::default(),
            last_executed: HashSet::new(),
            profiler: sandbox::GraphRuntimeProfiler::default(),
            debugger: sandbox::GraphDebuggerState::default(),
            flip_flop_state: HashMap::new(),
            do_once_fired: HashSet::new(),
            active_delays: HashMap::new(),
            gate_open: HashMap::new(),
            timer_accum: HashMap::new(),
            active_timers: HashMap::new(),
            last_timer_handles: HashMap::new(),
            cooldown_state: HashMap::new(),
            last_interface_payload: (String::new(), 0.0, String::new(), [0.0; 3]),
            last_hit_result: BpHitResult::default(),
            last_trace_hits: Vec::new(),
            last_overlap_actors: Vec::new(),
            last_dt: 0.016,
            enhanced_input_event: None,
            compiled_cache: CompiledGraphCache::default(),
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
        child.execution_budget = self.execution_budget;
        let bp_node = child.add_node(
            "Event BeginPlay (Override)",
            [60.0, 60.0],
            BlueprintNodeKind::EventBeginPlay,
        );
        let log_node = child.add_node(
            format!("Child {} Ready", child_name),
            [320.0, 60.0],
            BlueprintNodeKind::PrintLog {
                message: format!(
                    "[Child Blueprint] {} spawned (Parent: {})",
                    child_name, self.name
                ),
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
                } if i.eq_ignore_ascii_case(interface_name)
                    && f.eq_ignore_ascii_case(function_name) =>
                {
                    Some(id)
                }
                _ => None,
            })
            .collect();
        if matching_ids.is_empty() {
            return false;
        }
        self.last_interface_payload = (
            sender.to_string(),
            float_val,
            string_val.to_string(),
            vec3_val,
        );
        for id in matching_ids {
            self.last_executed.insert(id);
            let mut steps = 0;
            self.exec_from_pin(id, "exec_out", 0.016, ctx, &mut steps);
        }
        true
    }

    pub fn add_variable(&mut self, var: BlueprintVariable) {
        self.variables
            .insert(var.name.clone(), var.default_value.clone());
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
    pub fn add_component(&mut self, kind: BlueprintComponentKind, parent_id: Option<u64>) -> u64 {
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
        self.components
            .push(BlueprintComponent::new(id, name, kind, parent));
        self.compile_report.status = CompileStatus::Dirty;
        id
    }

    /// Attaches a reusable ActorComponent / SceneComponent Blueprint (`bp_class_name`) to this Blueprint's Components tree!
    pub fn add_custom_blueprint_component(
        &mut self,
        bp_class_name: &str,
        parent_id: Option<u64>,
    ) -> u64 {
        self.ensure_default_components();
        let id = self.next_component_id();
        let mut name = bp_class_name.to_string();
        let mut idx = 1u32;
        while self.components.iter().any(|c| c.name == name) {
            name = format!("{}_{}", bp_class_name, idx);
            idx += 1;
        }
        let parent = parent_id.or_else(|| self.components.first().map(|c| c.id));
        let mut comp = BlueprintComponent::new(
            id,
            name,
            BlueprintComponentKind::CustomBlueprintComponent,
            parent,
        );
        comp.asset_path = bp_class_name.to_string();
        self.components.push(comp);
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
            BlueprintNodeKind::FunctionEntry {
                function_name: name.clone(),
            },
        );
        let ret = sub.add_node(
            "Return Node",
            [340.0, 60.0],
            BlueprintNodeKind::FunctionReturn,
        );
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
            BlueprintNodeKind::MacroEntry {
                macro_name: name.clone(),
            },
        );
        let out = sub.add_node(
            "Macro Outputs",
            [340.0, 60.0],
            BlueprintNodeKind::MacroOutput,
        );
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
                category: default_dispatcher_category(),
                tooltip: String::new(),
            });
            self.compile_report.status = CompileStatus::Dirty;
        }
        name
    }

    /// Renames an Event Dispatcher and cleanly propagates the new name across ALL
    /// `CallDispatcher`, `BindEventToDispatcher`, `UnbindEventFromDispatcher`, and
    /// `UnbindAllFromDispatcher` nodes in the EventGraph, Functions, and Macros!
    pub fn rename_dispatcher(&mut self, old_name: &str, new_name: &str) -> bool {
        let new_name = new_name.trim();
        if new_name.is_empty() || new_name == old_name {
            return false;
        }
        if self.dispatchers.iter().any(|d| d.name == new_name) {
            return false;
        }
        if let Some(d) = self.dispatchers.iter_mut().find(|d| d.name == old_name) {
            d.name = new_name.to_string();
        } else {
            return false;
        }
        let self_bp = self.name.clone();
        fn patch_graph_nodes(
            g: &mut BlueprintGraph,
            self_bp: &str,
            old_name: &str,
            new_name: &str,
        ) {
            for node in g.nodes.values_mut() {
                match &mut node.kind {
                    BlueprintNodeKind::CallDispatcher { dispatcher_name }
                        if dispatcher_name == old_name =>
                    {
                        *dispatcher_name = new_name.to_string();
                        if node.title == format!("Call {}", old_name) {
                            node.title = format!("Call {}", new_name);
                        }
                    }
                    BlueprintNodeKind::BindEventToDispatcher {
                        target_blueprint,
                        dispatcher_name,
                        ..
                    } if dispatcher_name == old_name
                        && (target_blueprint.is_empty() || target_blueprint == self_bp) =>
                    {
                        *dispatcher_name = new_name.to_string();
                        if node.title == format!("Bind Event to {}", old_name) {
                            node.title = format!("Bind Event to {}", new_name);
                        }
                    }
                    BlueprintNodeKind::UnbindEventFromDispatcher {
                        target_blueprint,
                        dispatcher_name,
                        ..
                    } if dispatcher_name == old_name
                        && (target_blueprint.is_empty() || target_blueprint == self_bp) =>
                    {
                        *dispatcher_name = new_name.to_string();
                        if node.title == format!("Unbind Event from {}", old_name) {
                            node.title = format!("Unbind Event from {}", new_name);
                        }
                    }
                    BlueprintNodeKind::UnbindAllFromDispatcher {
                        target_blueprint,
                        dispatcher_name,
                    } if dispatcher_name == old_name
                        && (target_blueprint.is_empty() || target_blueprint == self_bp) =>
                    {
                        *dispatcher_name = new_name.to_string();
                        if node.title == format!("Unbind All from {}", old_name) {
                            node.title = format!("Unbind All from {}", new_name);
                        }
                    }
                    _ => {}
                }
            }
            for f in &mut g.functions {
                patch_graph_nodes(&mut f.graph, self_bp, old_name, new_name);
            }
            for eg in &mut g.extra_graphs {
                patch_graph_nodes(&mut eg.graph, self_bp, old_name, new_name);
            }
            for m in &mut g.macros {
                patch_graph_nodes(&mut m.graph, self_bp, old_name, new_name);
            }
        }
        patch_graph_nodes(self, &self_bp, old_name, new_name);
        self.compile_report.status = CompileStatus::Dirty;
        true
    }

    /// Removes an Event Dispatcher definition from this Blueprint.
    pub fn delete_dispatcher(&mut self, name: &str) {
        self.dispatchers.retain(|d| d.name != name);
        self.compile_report.status = CompileStatus::Dirty;
    }

    /// Adds a new UE5-style Event Graph under `GRAPHS` (`NewGraph_0`, etc.).
    pub fn add_event_graph(&mut self, name: impl Into<String>) -> String {
        let name = name.into();
        if !self.extra_graphs.iter().any(|g| g.name == name) {
            let sub = BlueprintGraph::new(&name);
            self.extra_graphs.push(BlueprintEventGraph {
                name: name.clone(),
                graph: Box::new(sub),
            });
            self.compile_report.status = CompileStatus::Dirty;
        }
        name
    }

    /// Renames an additional Event Graph under `GRAPHS`.
    pub fn rename_event_graph(&mut self, old_name: &str, new_name: &str) -> bool {
        let new_name = new_name.trim();
        if new_name.is_empty() || new_name == old_name || new_name == "EventGraph" {
            return false;
        }
        if self.extra_graphs.iter().any(|g| g.name == new_name) {
            return false;
        }
        if let Some(eg) = self.extra_graphs.iter_mut().find(|g| g.name == old_name) {
            eg.name = new_name.to_string();
            eg.graph.name = new_name.to_string();
            self.compile_report.status = CompileStatus::Dirty;
            return true;
        }
        false
    }

    /// Removes an additional Event Graph under `GRAPHS`.
    pub fn delete_event_graph(&mut self, name: &str) {
        self.extra_graphs.retain(|g| g.name != name);
        self.compile_report.status = CompileStatus::Dirty;
    }

    /// Checks whether this Blueprint already has an `EventOnInterfaceMessage` node for `(interface_name, function_name)`.
    pub fn has_interface_event(&self, interface_name: &str, function_name: &str) -> bool {
        let in_main = self.nodes.values().any(|n| {
            matches!(
                &n.kind,
                BlueprintNodeKind::EventOnInterfaceMessage { interface_name: i, function_name: f }
                    if i.eq_ignore_ascii_case(interface_name) && f.eq_ignore_ascii_case(function_name)
            )
        });
        in_main
            || self
                .extra_graphs
                .iter()
                .any(|eg| eg.graph.has_interface_event(interface_name, function_name))
    }

    pub fn add_comment(
        &mut self,
        title: impl Into<String>,
        pos: [f32; 2],
        size: [f32; 2],
        color: [u8; 3],
    ) {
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
        self.invalidate_compiled_cache();
        let mut errors = Vec::new();
        let mut warnings = Vec::new();

        // Sync typed variable defaults
        for v in &self.var_defs {
            self.variables
                .entry(v.name.clone())
                .or_insert_with(|| v.default_value.clone());
        }

        // Remove stale links
        let before_links = self.links.len();
        let node_ids: HashSet<NodeId> = self.nodes.keys().copied().collect();
        self.links
            .retain(|l| node_ids.contains(&l.from_node) && node_ids.contains(&l.to_node));
        if self.links.len() < before_links {
            warnings.push(format!(
                "Cleaned {} stale link(s).",
                before_links - self.links.len()
            ));
        }

        // Validate Function, Macro, Dispatcher & Variable nodes
        for node in self.nodes.values() {
            match &node.kind {
                BlueprintNodeKind::CallFunction { function_name } => {
                    if !self.functions.iter().any(|f| f.name == *function_name) {
                        errors.push(format!(
                            "Error: Function '{}' not found (node '{}')",
                            function_name, node.title
                        ));
                    }
                }
                BlueprintNodeKind::CallMacro { macro_name } => {
                    if !self.macros.iter().any(|m| m.name == *macro_name) {
                        errors.push(format!(
                            "Error: Macro '{}' not found (node '{}')",
                            macro_name, node.title
                        ));
                    }
                }
                BlueprintNodeKind::CallDispatcher { dispatcher_name } => {
                    if !self.dispatchers.iter().any(|d| d.name == *dispatcher_name) {
                        warnings.push(format!(
                            "Warning: Event Dispatcher '{}' not declared",
                            dispatcher_name
                        ));
                    }
                }
                BlueprintNodeKind::GetVariable { name }
                | BlueprintNodeKind::SetVariable { name }
                    if !self.variables.contains_key(name)
                        && !self.var_defs.iter().any(|v| v.name == *name) =>
                {
                    warnings.push(format!(
                        "Warning: Variable '{}' is not declared in My Blueprint",
                        name
                    ));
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

    /// Compiles the graph and each independently executed nested graph.
    pub fn compile_hierarchy(&mut self) -> Vec<GraphCompileReport> {
        let mut reports = Vec::new();
        self.collect_compile_reports(&mut Vec::new(), &mut reports);
        reports
    }

    fn collect_compile_reports(
        &mut self,
        path: &mut Vec<(&'static str, String)>,
        reports: &mut Vec<GraphCompileReport>,
    ) {
        reports.push(GraphCompileReport {
            path: path.clone(),
            report: self.compile(),
        });
        for (kind, name, child) in self
            .functions
            .iter_mut()
            .map(|f| ("function", &f.name, f.graph.as_mut()))
            .chain(
                self.macros
                    .iter_mut()
                    .map(|m| ("macro", &m.name, m.graph.as_mut())),
            )
            .chain(
                self.extra_graphs
                    .iter_mut()
                    .map(|g| ("event_graph", &g.name, g.graph.as_mut())),
            )
        {
            path.push((kind, name.clone()));
            child.collect_compile_reports(path, reports);
            path.pop();
        }
    }

    pub fn add_node(
        &mut self,
        title: impl Into<String>,
        pos: [f32; 2],
        kind: BlueprintNodeKind,
    ) -> NodeId {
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

    /// Older Sequence nodes exposed Then 2 even when their stored count was two.
    pub fn restore_legacy_sequence_pins(&mut self) {
        for link in &self.links {
            if link.from_pin == "then_2" {
                if let Some(BlueprintNode {
                    kind: BlueprintNodeKind::Sequence { count },
                    ..
                }) = self.nodes.get_mut(&link.from_node)
                {
                    *count = (*count).max(3);
                }
            }
        }
    }

    pub fn connect(&mut self, from_node: NodeId, from_pin: &str, to_node: NodeId, to_pin: &str) {
        if !self.links.iter().any(|l| {
            l.from_node == from_node
                && l.from_pin == from_pin
                && l.to_node == to_node
                && l.to_pin == to_pin
        }) {
            self.links.push(BlueprintLink {
                from_node,
                from_pin: from_pin.to_string(),
                to_node,
                to_pin: to_pin.to_string(),
            });
            self.invalidate_compiled_cache();
        }
    }

    pub fn disconnect_pin(&mut self, node_id: NodeId, pin_name: &str) {
        self.links.retain(|l| {
            !((l.from_node == node_id && l.from_pin == pin_name)
                || (l.to_node == node_id && l.to_pin == pin_name))
        });
    }

    /// Splits an existing wire at `link_idx` by inserting a UE5 Reroute Node ("ponte") at `pos`.
    pub fn insert_reroute_on_link(
        &mut self,
        link_idx: usize,
        pos: [f32; 2],
        pin_type: PinType,
    ) -> Option<NodeId> {
        if link_idx >= self.links.len() {
            return None;
        }
        let orig = self.links.remove(link_idx);
        let rid = self.add_node("Reroute", pos, BlueprintNodeKind::Reroute { pin_type });
        let (in_pin, out_pin) = if pin_type == PinType::Exec {
            ("exec_in", "exec_out")
        } else {
            ("in", "out")
        };
        self.connect(orig.from_node, &orig.from_pin, rid, in_pin);
        self.connect(rid, out_pin, orig.to_node, &orig.to_pin);
        self.compile_report.status = CompileStatus::Dirty;
        Some(rid)
    }

    /// Removes a Reroute node and smartly reconnects its upstream source pin to all its downstream target pins!
    pub fn remove_reroute_and_reconnect(&mut self, reroute_id: NodeId) -> bool {
        if !matches!(
            self.nodes.get(&reroute_id).map(|n| &n.kind),
            Some(BlueprintNodeKind::Reroute { .. })
        ) {
            return false;
        }
        let upstream = self.links.iter().find(|l| l.to_node == reroute_id).cloned();
        let downstreams: Vec<BlueprintLink> = self
            .links
            .iter()
            .filter(|l| l.from_node == reroute_id)
            .cloned()
            .collect();
        self.nodes.remove(&reroute_id);
        self.links
            .retain(|l| l.from_node != reroute_id && l.to_node != reroute_id);
        if let Some(up) = upstream {
            for dn in downstreams {
                self.connect(up.from_node, &up.from_pin, dn.to_node, &dn.to_pin);
            }
        }
        self.compile_report.status = CompileStatus::Dirty;
        true
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DispatcherBinding {
    pub source_bp: String,
    pub dispatcher_name: String,
    pub listener_bp: String,
    pub bound_event: String,
}

#[derive(Debug, Clone)]
pub enum QueuedBpMessage {
    BindDispatcher {
        source_bp: String,
        dispatcher: String,
        listener_bp: String,
        bound_event: String,
    },
    UnbindDispatcher {
        source_bp: String,
        dispatcher: String,
        listener_bp: String,
        bound_event: String,
    },
    UnbindAllDispatcher {
        source_bp: String,
        dispatcher: String,
    },
    CallDispatcher {
        source_bp: String,
        dispatcher: String,
        float_val: f64,
        string_val: String,
        vec3_val: [f32; 3],
    },
    InterfaceMessage {
        interface_name: String,
        function_name: String,
        target: String,
        sender: String,
        float_val: f64,
        string_val: String,
        vec3_val: [f32; 3],
    },
}

#[derive(Default)]
pub struct BlueprintLibrary {
    pub graphs: std::collections::BTreeMap<String, BlueprintGraph>,
    pub enabled: HashMap<String, bool>,
    /// Live runtime UE5 Event Dispatcher bindings across decoupled Blueprints.
    pub dispatcher_bindings: Vec<DispatcherBinding>,
    /// Lock-free-safe queue for cross-Blueprint messages emitted during graph execution.
    pub pending_messages: std::sync::Arc<parking_lot::Mutex<Vec<QueuedBpMessage>>>,
}

impl BlueprintLibrary {
    pub fn new() -> std::sync::Arc<parking_lot::RwLock<Self>> {
        std::sync::Arc::new(parking_lot::RwLock::new(Self::default()))
    }

    /// Registers Engine Hooks so `CallDispatcher`, `BindEventToDispatcher`, `Unbind*`,
    /// and `SendInterfaceMessage` automatically communicate across ALL Blueprints in `lib`
    /// with zero casting and zero `RwLock` re-entrancy deadlocks!
    pub fn install_communication_hooks(
        lib: std::sync::Arc<parking_lot::RwLock<Self>>,
        ctx: &EngineContext,
    ) {
        let queue = lib.read().pending_messages.clone();
        let q_bind = queue.clone();
        ctx.hooks.add_action(
            "bp.dispatcher.bind",
            10,
            "bp_comm_bus",
            move |_, payload| {
                q_bind.lock().push(QueuedBpMessage::BindDispatcher {
                    source_bp: payload
                        .get("source_bp")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    dispatcher: payload
                        .get("dispatcher")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    listener_bp: payload
                        .get("listener_bp")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    bound_event: payload
                        .get("bound_event")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                });
            },
        );
        let q_unbind = queue.clone();
        ctx.hooks.add_action(
            "bp.dispatcher.unbind",
            10,
            "bp_comm_bus",
            move |_, payload| {
                q_unbind.lock().push(QueuedBpMessage::UnbindDispatcher {
                    source_bp: payload
                        .get("source_bp")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    dispatcher: payload
                        .get("dispatcher")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    listener_bp: payload
                        .get("listener_bp")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    bound_event: payload
                        .get("bound_event")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                });
            },
        );
        let q_unbind_all = queue.clone();
        ctx.hooks.add_action(
            "bp.dispatcher.unbind_all",
            10,
            "bp_comm_bus",
            move |_, payload| {
                q_unbind_all
                    .lock()
                    .push(QueuedBpMessage::UnbindAllDispatcher {
                        source_bp: payload
                            .get("source_bp")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string(),
                        dispatcher: payload
                            .get("dispatcher")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string(),
                    });
            },
        );
        let q_call = queue.clone();
        ctx.hooks.add_action(
            "bp.dispatcher.call",
            10,
            "bp_comm_bus",
            move |_, payload| {
                let v3 = payload
                    .get("vec3_val")
                    .and_then(|v| v.as_array())
                    .map(|a| {
                        [
                            a.first().and_then(|x| x.as_f64()).unwrap_or(0.0) as f32,
                            a.get(1).and_then(|x| x.as_f64()).unwrap_or(0.0) as f32,
                            a.get(2).and_then(|x| x.as_f64()).unwrap_or(0.0) as f32,
                        ]
                    })
                    .unwrap_or([0.0; 3]);
                q_call.lock().push(QueuedBpMessage::CallDispatcher {
                    source_bp: payload
                        .get("source_bp")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    dispatcher: payload
                        .get("dispatcher")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    float_val: payload
                        .get("float_val")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.0),
                    string_val: payload
                        .get("string_val")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    vec3_val: v3,
                });
            },
        );
        let q_bpi = queue;
        ctx.hooks
            .add_action("bpi.message", 10, "bp_comm_bus", move |_, payload| {
                let v3 = payload
                    .get("vec3_val")
                    .and_then(|v| v.as_array())
                    .map(|a| {
                        [
                            a.first().and_then(|x| x.as_f64()).unwrap_or(0.0) as f32,
                            a.get(1).and_then(|x| x.as_f64()).unwrap_or(0.0) as f32,
                            a.get(2).and_then(|x| x.as_f64()).unwrap_or(0.0) as f32,
                        ]
                    })
                    .unwrap_or([0.0; 3]);
                q_bpi.lock().push(QueuedBpMessage::InterfaceMessage {
                    interface_name: payload
                        .get("interface")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    function_name: payload
                        .get("function")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    target: payload
                        .get("target")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    sender: payload
                        .get("sender")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    float_val: payload
                        .get("float_val")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.0),
                    string_val: payload
                        .get("string_val")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    vec3_val: v3,
                });
            });
    }

    pub fn bind_dispatcher(
        &mut self,
        source_bp: impl Into<String>,
        dispatcher_name: impl Into<String>,
        listener_bp: impl Into<String>,
        bound_event: impl Into<String>,
    ) {
        let b = DispatcherBinding {
            source_bp: source_bp.into(),
            dispatcher_name: dispatcher_name.into(),
            listener_bp: listener_bp.into(),
            bound_event: bound_event.into(),
        };
        if !b.dispatcher_name.is_empty()
            && !b.bound_event.is_empty()
            && !self.dispatcher_bindings.contains(&b)
        {
            self.dispatcher_bindings.push(b);
        }
    }

    pub fn unbind_dispatcher(
        &mut self,
        source_bp: &str,
        dispatcher_name: &str,
        listener_bp: &str,
        bound_event: &str,
    ) {
        self.dispatcher_bindings.retain(|b| {
            !(b.dispatcher_name == dispatcher_name
                && b.listener_bp == listener_bp
                && (bound_event.is_empty() || b.bound_event == bound_event)
                && (source_bp.is_empty() || source_bp == "*" || b.source_bp == source_bp))
        });
    }

    pub fn unbind_all_dispatcher(&mut self, source_bp: &str, dispatcher_name: &str) {
        self.dispatcher_bindings.retain(|b| {
            !(b.dispatcher_name == dispatcher_name
                && (source_bp.is_empty() || source_bp == "*" || b.source_bp == source_bp))
        });
    }

    pub fn broadcast_dispatcher(
        &mut self,
        source_bp: &str,
        dispatcher_name: &str,
        float_val: f64,
        string_val: &str,
        vec3_val: [f32; 3],
        ctx: &EngineContext,
    ) -> usize {
        let matched: Vec<(String, String)> = self
            .dispatcher_bindings
            .iter()
            .filter(|b| {
                b.dispatcher_name == dispatcher_name
                    && (b.source_bp.is_empty() || b.source_bp == "*" || b.source_bp == source_bp)
            })
            .map(|b| (b.listener_bp.clone(), b.bound_event.clone()))
            .collect();
        let mut delivered = 0;
        for (listener_bp, bound_event) in matched {
            if !*self.enabled.get(&listener_bp).unwrap_or(&true) {
                continue;
            }
            if let Some(g) = self.graphs.get_mut(&listener_bp) {
                g.last_interface_payload = (
                    source_bp.to_string(),
                    float_val,
                    string_val.to_string(),
                    vec3_val,
                );
                g.variables
                    .insert("dispatcher_sender".into(), json!(source_bp));
                g.variables
                    .insert("dispatcher_float".into(), json!(float_val));
                g.variables
                    .insert("dispatcher_string".into(), json!(string_val));
                g.execute_event(&bound_event, 0.016, ctx);
                delivered += 1;
            }
        }
        delivered
    }

    /// Delivers a decoupled UE5 Blueprint Interface message across Blueprints without casting!
    /// If `target` is empty or `"*"`, broadcasts to ALL enabled Blueprints implementing `interface_name`.
    #[allow(clippy::too_many_arguments)]
    pub fn send_interface_message(
        &mut self,
        interface_name: &str,
        function_name: &str,
        target: &str,
        sender: &str,
        float_val: f64,
        string_val: &str,
        vec3_val: [f32; 3],
        ctx: &EngineContext,
    ) -> usize {
        let is_broadcast = target.is_empty() || target == "*";
        let resolved_class = if is_broadcast {
            String::new()
        } else {
            ctx.world
                .read()
                .find_by_name(target)
                .map(|e| e.class_name.clone())
                .unwrap_or_else(|| target.to_string())
        };
        let target_names: Vec<String> = self
            .graphs
            .iter()
            .filter(|(name, g)| {
                if !*self.enabled.get(*name).unwrap_or(&true) {
                    return false;
                }
                let implements = g
                    .implemented_interfaces
                    .iter()
                    .any(|i| i.eq_ignore_ascii_case(interface_name))
                    || ctx
                        .classes
                        .read()
                        .implements_interface(name, interface_name);
                if !implements {
                    return false;
                }
                is_broadcast
                    || name.eq_ignore_ascii_case(target)
                    || name.eq_ignore_ascii_case(&resolved_class)
            })
            .map(|(name, _)| name.clone())
            .collect();
        let mut delivered = 0;
        for tname in target_names {
            if let Some(g) = self.graphs.get_mut(&tname) {
                if g.execute_interface_message(
                    interface_name,
                    function_name,
                    sender,
                    float_val,
                    string_val,
                    vec3_val,
                    ctx,
                ) {
                    delivered += 1;
                }
            }
        }
        delivered
    }

    /// Drains and executes all queued cross-Blueprint Dispatcher & BPI messages (up to 4 cascade passes).
    pub fn flush_pending_messages(&mut self, ctx: &EngineContext) {
        for _ in 0..4 {
            let batch: Vec<QueuedBpMessage> = {
                let mut q = self.pending_messages.lock();
                if q.is_empty() {
                    break;
                }
                std::mem::take(&mut *q)
            };
            for msg in batch {
                match msg {
                    QueuedBpMessage::BindDispatcher {
                        source_bp,
                        dispatcher,
                        listener_bp,
                        bound_event,
                    } => {
                        self.bind_dispatcher(source_bp, dispatcher, listener_bp, bound_event);
                    }
                    QueuedBpMessage::UnbindDispatcher {
                        source_bp,
                        dispatcher,
                        listener_bp,
                        bound_event,
                    } => {
                        self.unbind_dispatcher(&source_bp, &dispatcher, &listener_bp, &bound_event);
                    }
                    QueuedBpMessage::UnbindAllDispatcher {
                        source_bp,
                        dispatcher,
                    } => {
                        self.unbind_all_dispatcher(&source_bp, &dispatcher);
                    }
                    QueuedBpMessage::CallDispatcher {
                        source_bp,
                        dispatcher,
                        float_val,
                        string_val,
                        vec3_val,
                    } => {
                        self.broadcast_dispatcher(
                            &source_bp,
                            &dispatcher,
                            float_val,
                            &string_val,
                            vec3_val,
                            ctx,
                        );
                    }
                    QueuedBpMessage::InterfaceMessage {
                        interface_name,
                        function_name,
                        target,
                        sender,
                        float_val,
                        string_val,
                        vec3_val,
                    } => {
                        self.send_interface_message(
                            &interface_name,
                            &function_name,
                            &target,
                            &sender,
                            float_val,
                            &string_val,
                            vec3_val,
                            ctx,
                        );
                    }
                }
            }
        }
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
        self.flush_pending_messages(ctx);
    }

    pub fn dispatch_hook(&mut self, hook_name: &str, ctx: &EngineContext) {
        for (name, graph) in &mut self.graphs {
            if *self.enabled.get(name).unwrap_or(&true) {
                graph.execute_event(hook_name, 0.016, ctx);
            }
        }
        self.flush_pending_messages(ctx);
    }

    pub fn dispatch_vfx_finished(&mut self, tag: &str, dt: f32, ctx: &EngineContext) {
        let active_key = format!("__vfx_active_{tag}");
        let tagged_event = format!("OnVfxFinished:{tag}");
        for (name, graph) in &mut self.graphs {
            if self.enabled.get(name).copied().unwrap_or(true) {
                graph.variables.insert(active_key.clone(), json!(false));
                graph.execute_event(&tagged_event, dt, ctx);
                graph.execute_event("OnVfxFinished", dt, ctx);
            }
        }
        self.flush_pending_messages(ctx);
    }

    pub fn dispatch_vfx_collision(
        &mut self,
        system_name: &str,
        hook_name: &str,
        position: Vec3,
        velocity: Vec3,
        dt: f32,
        ctx: &EngineContext,
    ) {
        let tagged_event = format!("OnVfxCollision:{system_name}");
        let position = json!(position.to_array());
        for (name, graph) in &mut self.graphs {
            if self.enabled.get(name).copied().unwrap_or(true) {
                graph
                    .variables
                    .insert("__last_vfx_hit_pos".into(), position.clone());
                graph.execute_event(&tagged_event, dt, ctx);
                graph.execute_event("OnVfxCollision", dt, ctx);
            }
        }
        ctx.hooks.do_action(
            hook_name,
            "niagara",
            &json!({ "system": system_name, "pos": position, "vel": velocity.to_array() }),
        );
        self.flush_pending_messages(ctx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vfx_dispatch_routes_filtered_and_wildcard_events_once() {
        let ctx = EngineContext::new();
        let mut graph = BlueprintGraph::new("VfxListener");
        for (label, filter) in [("all", ""), ("matching", "Sparks"), ("other", "Smoke")] {
            for (event, kind) in [
                (
                    "finish",
                    BlueprintNodeKind::EventOnVfxFinished {
                        tag_filter: filter.into(),
                    },
                ),
                (
                    "hit",
                    BlueprintNodeKind::EventOnVfxCollision {
                        tag_filter: filter.into(),
                    },
                ),
            ] {
                let entry = graph.add_node(label, [0.0; 2], kind);
                let count = graph.add_node(
                    "Count",
                    [0.0; 2],
                    BlueprintNodeKind::IncrementVar {
                        name: format!("{event}_{label}"),
                        delta: 1.0,
                    },
                );
                graph.connect(entry, "exec_out", count, "exec_in");
            }
        }
        let mut library = BlueprintLibrary::default();
        library.insert(graph);
        let mut disabled = library.graphs["VfxListener"].clone();
        disabled.name = "Disabled".into();
        library.insert(disabled);
        library.enabled.insert("Disabled".into(), false);

        library.dispatch_vfx_finished("Sparks", 0.016, &ctx);
        library.dispatch_vfx_collision("Sparks", "vfx.test", Vec3::ONE, Vec3::Y, 0.016, &ctx);
        let vars = &library.graphs["VfxListener"].variables;
        for key in ["finish_all", "finish_matching", "hit_all", "hit_matching"] {
            assert_eq!(vars[key], json!(1.0), "{key}");
        }
        assert!(!vars.contains_key("finish_other"));
        assert!(!vars.contains_key("hit_other"));
        assert_eq!(vars["__vfx_active_Sparks"], json!(false));
        assert_eq!(vars["__last_vfx_hit_pos"], json!([1.0, 1.0, 1.0]));
        assert!(library.graphs["Disabled"].variables.is_empty());
    }

    #[test]
    fn test_blueprint_branch_flipflop_delay_and_hook() {
        let ctx = EngineContext::new();
        let fired = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let f_clone = std::sync::Arc::clone(&fired);
        ctx.hooks
            .add_action("bp.test_triggered", 10, "test", move |_, _| {
                f_clone.store(true, std::sync::atomic::Ordering::Relaxed);
            });

        let mut bp = BlueprintGraph::new("DoorLogic");
        let start = bp.add_node("BeginPlay", [0.0, 0.0], BlueprintNodeKind::EventBeginPlay);
        let c1 = bp.add_node("10", [0.0, 80.0], BlueprintNodeKind::ConstFloat(10.0));
        let c2 = bp.add_node("5", [0.0, 120.0], BlueprintNodeKind::ConstFloat(5.0));
        let cmp = bp.add_node("10 > 5", [120.0, 100.0], BlueprintNodeKind::CompareGreater);
        let branch = bp.add_node("Branch", [260.0, 0.0], BlueprintNodeKind::Branch);
        let delay = bp.add_node(
            "Delay 0.1s",
            [380.0, 0.0],
            BlueprintNodeKind::Delay { seconds: 0.1 },
        );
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
        assert!(
            !fired.load(std::sync::atomic::Ordering::Relaxed),
            "Delay should not fire immediately"
        );
        bp.execute_event("Tick", 0.12, &ctx);
        assert!(
            fired.load(std::sync::atomic::Ordering::Relaxed),
            "Delay should fire after 0.12s"
        );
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
            let f = bp
                .functions
                .iter_mut()
                .find(|f| f.name == "AddBonus")
                .unwrap();
            let entry = f
                .graph
                .nodes
                .values()
                .find(|n| matches!(n.kind, BlueprintNodeKind::FunctionEntry { .. }))
                .unwrap()
                .id;
            let c42 = f
                .graph
                .add_node("42", [100.0, 140.0], BlueprintNodeKind::ConstFloat(42.0));
            let set_v = f.graph.add_node(
                "Set Score",
                [200.0, 60.0],
                BlueprintNodeKind::SetVariable {
                    name: "Score".into(),
                },
            );
            f.graph.connect(c42, "out", set_v, "value");
            f.graph.connect(entry, "exec_out", set_v, "exec_in");
        }

        // 3. Macro that logs
        bp.add_macro("LogMacro");
        // 4. Event Dispatcher
        bp.add_dispatcher("OnScoreChanged");

        // Wire BeginPlay -> CallFunction(AddBonus) -> CallMacro(LogMacro) -> CallDispatcher(OnScoreChanged)
        let begin = bp.add_node("BeginPlay", [0.0, 0.0], BlueprintNodeKind::EventBeginPlay);
        let call_fn = bp.add_node(
            "AddBonus",
            [160.0, 0.0],
            BlueprintNodeKind::CallFunction {
                function_name: "AddBonus".into(),
            },
        );
        let call_mac = bp.add_node(
            "LogMacro",
            [320.0, 0.0],
            BlueprintNodeKind::CallMacro {
                macro_name: "LogMacro".into(),
            },
        );
        let call_disp = bp.add_node(
            "Call OnScoreChanged",
            [480.0, 0.0],
            BlueprintNodeKind::CallDispatcher {
                dispatcher_name: "OnScoreChanged".into(),
            },
        );
        bp.connect(begin, "exec_out", call_fn, "exec_in");
        bp.connect(call_fn, "exec_out", call_mac, "exec_in");
        bp.connect(call_mac, "exec_out", call_disp, "exec_in");

        let report = bp.compile();
        assert_eq!(report.status, CompileStatus::UpToDate);

        bp.execute_event("BeginPlay", 0.016, &ctx);
        assert_eq!(
            bp.variables.get("Score").and_then(|v| v.as_f64()),
            Some(42.0)
        );
    }

    #[test]
    fn test_advanced_gamedev_nodes_gate_switch_arrays_vec3_strings() {
        let ctx = EngineContext::new();
        let mut bp = BlueprintGraph::new("BP_GameLogic");

        let begin = bp.add_node("BeginPlay", [0.0, 0.0], BlueprintNodeKind::EventBeginPlay);
        let inc = bp.add_node(
            "Score +10",
            [120.0, 0.0],
            BlueprintNodeKind::IncrementVar {
                name: "Score".into(),
                delta: 10.0,
            },
        );
        let gate = bp.add_node(
            "Gate",
            [240.0, 0.0],
            BlueprintNodeKind::Gate { start_open: true },
        );
        let item = bp.add_node(
            "Sword",
            [240.0, 100.0],
            BlueprintNodeKind::ConstString("IronSword".into()),
        );
        let push = bp.add_node(
            "Add to Inventory",
            [360.0, 0.0],
            BlueprintNodeKind::ArrayPush {
                array_var: "Inventory".into(),
            },
        );
        let idx = bp.add_node("Case 1", [360.0, 100.0], BlueprintNodeKind::ConstInt(1));
        let sw = bp.add_node("SwitchOnInt", [480.0, 0.0], BlueprintNodeKind::SwitchOnInt);
        let dmg = bp.add_node(
            "Apply Damage",
            [600.0, 0.0],
            BlueprintNodeKind::ApplyDamage {
                target_name: "Goblin".into(),
                amount: 25.0,
            },
        );

        bp.connect(begin, "exec_out", inc, "exec_in");
        bp.connect(inc, "exec_out", gate, "exec_in");
        bp.connect(item, "out", push, "item");
        bp.connect(gate, "exec_out", push, "exec_in");
        bp.connect(idx, "out", sw, "selection");
        bp.connect(push, "exec_out", sw, "exec_in");
        bp.connect(sw, "case_1", dmg, "exec_in");

        bp.execute_event("BeginPlay", 0.016, &ctx);
        assert_eq!(
            bp.variables.get("Score").and_then(|v| v.as_f64()),
            Some(10.0)
        );
        assert_eq!(
            bp.variables
                .get("Inventory")
                .and_then(|v| v.as_array())
                .map(|a| a.len()),
            Some(1)
        );
        assert_eq!(
            bp.variables.get("Goblin_HP").and_then(|v| v.as_f64()),
            Some(75.0)
        );
    }

    #[test]
    fn blueprint_evaluates_shared_decision_asset_from_boolean_context_variables() {
        let ctx = EngineContext::new();
        let asset = engine_gameplay::ai_framework::DecisionAsset::example_assets()
            .remove("BT_Guard_Default")
            .unwrap();
        let dir = std::env::temp_dir().join(format!("bp-ai-decision-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let asset_path = dir.join("guard.json");
        std::fs::write(&asset_path, serde_json::to_vec(&asset).unwrap()).unwrap();

        let mut bp = BlueprintGraph::new("BP_AiDecisionProbe");
        bp.variables.insert("low_health".into(), json!(false));
        bp.variables.insert("has_line_of_sight".into(), json!(true));
        let begin = bp.add_node("Begin Play", [0.0, 0.0], BlueprintNodeKind::EventBeginPlay);
        let evaluate = bp.add_node(
            "Evaluate Decision",
            [180.0, 0.0],
            BlueprintNodeKind::GameEvaluateDecisionAsset {
                asset_path: asset_path.to_string_lossy().to_string(),
            },
        );
        let set_action = bp.add_node(
            "Store Selected Action",
            [380.0, 0.0],
            BlueprintNodeKind::SetVariable {
                name: "selected_action".into(),
            },
        );
        bp.connect(begin, "exec_out", set_action, "exec_in");
        bp.connect(evaluate, "action_id", set_action, "value");
        bp.execute_event("BeginPlay", 1.0 / 60.0, &ctx);

        assert_eq!(
            bp.variables.get("selected_action").and_then(Value::as_str),
            Some("engage")
        );
        let outputs = BlueprintNodeKind::GameEvaluateDecisionAsset {
            asset_path: asset_path.to_string_lossy().to_string(),
        }
        .pins()
        .1;
        assert!(outputs.iter().any(|pin| pin.name == "valid"));
        assert!(outputs.iter().any(|pin| pin.name == "priority"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn test_all_24_blueprint_vfx_nodes_and_event_callbacks() {
        let ctx = EngineContext::new();
        let cmd_count = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let c1 = cmd_count.clone();
        ctx.hooks
            .add_action("vfx.command", 10, "test_vfx_cmd", move |_, _| {
                c1.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            });
        let c2 = cmd_count.clone();
        ctx.hooks.add_action(
            "niagara.spawn_at_location",
            10,
            "test_vfx_spawn",
            move |_, _| {
                c2.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            },
        );
        let c3 = cmd_count.clone();
        ctx.hooks.add_action(
            "niagara.set_user_param",
            10,
            "test_vfx_param",
            move |_, _| {
                c3.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            },
        );

        let mut bp = BlueprintGraph::new("BP_VfxControllerTest");
        let begin = bp.add_node("BeginPlay", [0.0, 0.0], BlueprintNodeKind::EventBeginPlay);
        let chain = [
            bp.add_node(
                "SpawnVfx",
                [100.0, 0.0],
                BlueprintNodeKind::SpawnVfx {
                    system_name: "NS_Fire_Campfire".into(),
                    tag: "HeroFire".into(),
                },
            ),
            bp.add_node(
                "SpawnAttached",
                [200.0, 0.0],
                BlueprintNodeKind::SpawnVfxAttached {
                    system_name: "NS_Anime_Aura".into(),
                    entity_name: "Player".into(),
                    socket_name: "spine_02".into(),
                    tag: "HeroAura".into(),
                },
            ),
            bp.add_node(
                "SpawnAtLoc",
                [300.0, 0.0],
                BlueprintNodeKind::SpawnVfxAtLocation {
                    system_name: "NS_Hit_Explosion".into(),
                    location: [1.0, 2.0, 3.0],
                    scale: 1.5,
                    tag: "Boom".into(),
                },
            ),
            bp.add_node(
                "SpawnComp",
                [400.0, 0.0],
                BlueprintNodeKind::SpawnVfxComposition {
                    composition_id: "COMP_CinematicEnergyBlast".into(),
                    location: [0.0, 1.0, 0.0],
                    scale: 1.0,
                },
            ),
            bp.add_node(
                "SetParam",
                [500.0, 0.0],
                BlueprintNodeKind::SetVfxParameter {
                    instance_tag: "HeroFire".into(),
                    param_name: "User.Radius".into(),
                    value: 2.5,
                },
            ),
            bp.add_node(
                "SetColor",
                [600.0, 0.0],
                BlueprintNodeKind::SetVfxColor {
                    instance_tag: "HeroFire".into(),
                    rgba: [0.2, 0.7, 1.0, 1.0],
                },
            ),
            bp.add_node(
                "SetIntensity",
                [700.0, 0.0],
                BlueprintNodeKind::SetVfxIntensity {
                    instance_tag: "HeroFire".into(),
                    intensity: 3.0,
                },
            ),
            bp.add_node(
                "SetDir",
                [800.0, 0.0],
                BlueprintNodeKind::SetVfxDirection {
                    instance_tag: "HeroFire".into(),
                    direction: [0.0, 1.0, 0.0],
                },
            ),
            bp.add_node(
                "SetScale",
                [900.0, 0.0],
                BlueprintNodeKind::SetVfxScale {
                    instance_tag: "HeroFire".into(),
                    scale: 1.8,
                },
            ),
            bp.add_node(
                "SetQuality",
                [1000.0, 0.0],
                BlueprintNodeKind::SetVfxQuality {
                    instance_tag: "HeroFire".into(),
                    quality: "Ultra".into(),
                },
            ),
            bp.add_node(
                "Burst",
                [1100.0, 0.0],
                BlueprintNodeKind::TriggerVfxBurst {
                    instance_tag: "HeroFire".into(),
                    count: 32,
                },
            ),
            bp.add_node(
                "EnableEm",
                [1200.0, 0.0],
                BlueprintNodeKind::EnableVfxEmitter {
                    instance_tag: "HeroFire".into(),
                    emitter_name: "*".into(),
                },
            ),
            bp.add_node(
                "DisableEm",
                [1300.0, 0.0],
                BlueprintNodeKind::DisableVfxEmitter {
                    instance_tag: "HeroFire".into(),
                    emitter_name: "Smoke".into(),
                },
            ),
            bp.add_node(
                "AttachSock",
                [1400.0, 0.0],
                BlueprintNodeKind::AttachVfxToSocket {
                    instance_tag: "HeroFire".into(),
                    entity_name: "Player".into(),
                    socket_name: "hand_r".into(),
                },
            ),
            bp.add_node(
                "SetVF",
                [1500.0, 0.0],
                BlueprintNodeKind::SetVfxVectorField {
                    instance_tag: "HeroFire".into(),
                    strength: 2.5,
                    frequency: 1.4,
                },
            ),
            bp.add_node(
                "SetCol",
                [1600.0, 0.0],
                BlueprintNodeKind::SetVfxCollisionMode {
                    instance_tag: "HeroFire".into(),
                    enabled: true,
                    restitution: 0.5,
                },
            ),
            bp.add_node(
                "Pause",
                [1700.0, 0.0],
                BlueprintNodeKind::PauseVfx {
                    instance_tag: "HeroFire".into(),
                },
            ),
            bp.add_node(
                "Play",
                [1800.0, 0.0],
                BlueprintNodeKind::PlayVfx {
                    instance_tag: "HeroFire".into(),
                },
            ),
            bp.add_node(
                "Stop",
                [1900.0, 0.0],
                BlueprintNodeKind::StopVfx {
                    instance_tag: "HeroFire".into(),
                },
            ),
            bp.add_node(
                "Destroy",
                [2000.0, 0.0],
                BlueprintNodeKind::DestroyVfx {
                    instance_tag: "HeroAura".into(),
                },
            ),
        ];
        let mut prev = begin;
        for &n in &chain {
            bp.connect(prev, "exec_out", n, "exec_in");
            prev = n;
        }

        // Pure GetVfxStatus + 3 VFX Event entry nodes
        let status = bp.add_node(
            "GetStatus",
            [0.0, 140.0],
            BlueprintNodeKind::GetVfxStatus {
                instance_tag: "HeroFire".into(),
            },
        );
        assert_eq!(bp.nodes[&status].kind.pins().1.len(), 2);
        let ev_fin = bp.add_node(
            "OnFinished",
            [0.0, 220.0],
            BlueprintNodeKind::EventOnVfxFinished {
                tag_filter: "Boom".into(),
            },
        );
        let inc_fin = bp.add_node(
            "CountFin",
            [180.0, 220.0],
            BlueprintNodeKind::IncrementVar {
                name: "FinishedCount".into(),
                delta: 1.0,
            },
        );
        bp.connect(ev_fin, "exec_out", inc_fin, "exec_in");

        let ev_col = bp.add_node(
            "OnCollision",
            [0.0, 300.0],
            BlueprintNodeKind::EventOnVfxCollision {
                tag_filter: "HeroFire".into(),
            },
        );
        let inc_col = bp.add_node(
            "CountCol",
            [180.0, 300.0],
            BlueprintNodeKind::IncrementVar {
                name: "CollisionCount".into(),
                delta: 1.0,
            },
        );
        bp.connect(ev_col, "exec_out", inc_col, "exec_in");

        let ev_cus = bp.add_node(
            "OnVfxEvent",
            [0.0, 380.0],
            BlueprintNodeKind::EventOnVfxEvent {
                event_name: "ImpactPeak".into(),
            },
        );
        let inc_cus = bp.add_node(
            "CountEvt",
            [180.0, 380.0],
            BlueprintNodeKind::IncrementVar {
                name: "CustomEvtCount".into(),
                delta: 1.0,
            },
        );
        bp.connect(ev_cus, "exec_out", inc_cus, "exec_in");

        bp.execute_event("BeginPlay", 0.016, &ctx);
        assert_eq!(cmd_count.load(std::sync::atomic::Ordering::Relaxed), 20);

        bp.execute_event("OnVfxFinished:Boom", 0.016, &ctx);
        bp.execute_event("OnVfxCollision:HeroFire", 0.016, &ctx);
        bp.execute_event("OnVfxEvent:ImpactPeak", 0.016, &ctx);
        assert_eq!(
            bp.variables.get("FinishedCount").and_then(|v| v.as_f64()),
            Some(1.0)
        );
        assert_eq!(
            bp.variables.get("CollisionCount").and_then(|v| v.as_f64()),
            Some(1.0)
        );
        assert_eq!(
            bp.variables.get("CustomEvtCount").and_then(|v| v.as_f64()),
            Some(1.0)
        );
    }

    #[test]
    fn test_ue5_dispatcher_rename_and_decoupled_cross_blueprint_bus() {
        let ctx = EngineContext::new();
        let lib = BlueprintLibrary::new();
        BlueprintLibrary::install_communication_hooks(lib.clone(), &ctx);

        // 1. Broadcaster Blueprint (`BP_Door`) declares `OnEvent_1`, renames it to `OnDoorUnlocked`
        let mut door = BlueprintGraph::new("BP_Door");
        door.add_dispatcher("OnEvent_1");
        let n_trig = door.add_node(
            "Event: OpenDoor",
            [0.0, 0.0],
            BlueprintNodeKind::EventCustom {
                event_name: "OpenDoor".into(),
            },
        );
        let n_call = door.add_node(
            "Call OnEvent_1",
            [220.0, 0.0],
            BlueprintNodeKind::CallDispatcher {
                dispatcher_name: "OnEvent_1".into(),
            },
        );
        door.connect(n_trig, "exec_out", n_call, "exec_in");
        assert!(door.rename_dispatcher("OnEvent_1", "OnDoorUnlocked"));
        assert_eq!(door.dispatchers[0].name, "OnDoorUnlocked");
        assert!(matches!(
            &door.nodes[&n_call].kind,
            BlueprintNodeKind::CallDispatcher { dispatcher_name } if dispatcher_name == "OnDoorUnlocked"
        ));
        assert_eq!(door.nodes[&n_call].title, "Call OnDoorUnlocked");

        // 2. Decoupled Listener Blueprint (`BP_GameMode`) binds to `BP_Door::OnDoorUnlocked`
        let mut gm = BlueprintGraph::new("BP_GameMode");
        gm.variables.insert("UnlockedCount".into(), json!(0.0));
        let n_beg = gm.add_node("BeginPlay", [0.0, 0.0], BlueprintNodeKind::EventBeginPlay);
        let n_bind = gm.add_node(
            "Bind Event to OnDoorUnlocked",
            [220.0, 0.0],
            BlueprintNodeKind::BindEventToDispatcher {
                target_blueprint: "BP_Door".into(),
                dispatcher_name: "OnDoorUnlocked".into(),
                bound_event: "OnDoorUnlocked_Event".into(),
            },
        );
        gm.connect(n_beg, "exec_out", n_bind, "exec_in");
        let n_ev = gm.add_node(
            "Custom Event",
            [0.0, 140.0],
            BlueprintNodeKind::EventCustom {
                event_name: "OnDoorUnlocked_Event".into(),
            },
        );
        let n_inc = gm.add_node(
            "Inc",
            [220.0, 140.0],
            BlueprintNodeKind::IncrementVar {
                name: "UnlockedCount".into(),
                delta: 1.0,
            },
        );
        gm.connect(n_ev, "exec_out", n_inc, "exec_in");
        let n_ub_ev = gm.add_node(
            "StopListening",
            [0.0, 260.0],
            BlueprintNodeKind::EventCustom {
                event_name: "StopListening".into(),
            },
        );
        let n_ub = gm.add_node(
            "Unbind",
            [220.0, 260.0],
            BlueprintNodeKind::UnbindEventFromDispatcher {
                target_blueprint: "BP_Door".into(),
                dispatcher_name: "OnDoorUnlocked".into(),
                bound_event: "OnDoorUnlocked_Event".into(),
            },
        );
        gm.connect(n_ub_ev, "exec_out", n_ub, "exec_in");

        {
            let mut l = lib.write();
            l.insert(door);
            l.insert(gm);
            // BeginPlay registers decoupled binding
            l.dispatch_hook("BeginPlay", &ctx);
            assert_eq!(l.dispatcher_bindings.len(), 1);
            // Door fires CallDispatcher -> BP_GameMode receives it!
            l.dispatch_hook("OpenDoor", &ctx);
            assert_eq!(
                l.graphs["BP_GameMode"]
                    .variables
                    .get("UnlockedCount")
                    .and_then(|v| v.as_f64()),
                Some(1.0)
            );
            // Unbind -> subsequent CallDispatcher no longer increments!
            l.dispatch_hook("StopListening", &ctx);
            assert!(l.dispatcher_bindings.is_empty());
            l.dispatch_hook("OpenDoor", &ctx);
            assert_eq!(
                l.graphs["BP_GameMode"]
                    .variables
                    .get("UnlockedCount")
                    .and_then(|v| v.as_f64()),
                Some(1.0)
            );
        }
    }

    #[test]
    fn test_ue5_bpi_decoupled_cross_blueprint_message() {
        let ctx = EngineContext::new();
        let lib = BlueprintLibrary::new();
        BlueprintLibrary::install_communication_hooks(lib.clone(), &ctx);

        // Sender (`BP_Player`) does NOT implement `BPI_Interactable`!
        let mut player = BlueprintGraph::new("BP_Player");
        let n_ev = player.add_node(
            "PressE",
            [0.0, 0.0],
            BlueprintNodeKind::EventCustom {
                event_name: "PressE".into(),
            },
        );
        let n_msg = player.add_node(
            "Send BPI",
            [220.0, 0.0],
            BlueprintNodeKind::SendInterfaceMessage {
                interface_name: "BPI_Interactable".into(),
                function_name: "OnInteract".into(),
                target_entity: "BP_SecretDoor".into(),
            },
        );
        player.connect(n_ev, "exec_out", n_msg, "exec_in");

        // Receiver (`BP_SecretDoor`) implements `BPI_Interactable`
        let mut door = BlueprintGraph::new("BP_SecretDoor");
        door.implemented_interfaces.push("BPI_Interactable".into());
        door.variables.insert("Opened".into(), json!(0.0));
        let n_bpi = door.add_node(
            "Event BPI_Interactable::OnInteract",
            [0.0, 0.0],
            BlueprintNodeKind::EventOnInterfaceMessage {
                interface_name: "BPI_Interactable".into(),
                function_name: "OnInteract".into(),
            },
        );
        let n_inc = door.add_node(
            "Inc",
            [220.0, 0.0],
            BlueprintNodeKind::IncrementVar {
                name: "Opened".into(),
                delta: 1.0,
            },
        );
        door.connect(n_bpi, "exec_out", n_inc, "exec_in");

        let mut l = lib.write();
        l.insert(player);
        l.insert(door);
        l.dispatch_hook("PressE", &ctx);
        assert_eq!(
            l.graphs["BP_SecretDoor"]
                .variables
                .get("Opened")
                .and_then(|v| v.as_f64()),
            Some(1.0)
        );
    }

    #[test]
    fn test_ue5_reroute_bridge_exec_data_delegate_and_smart_delete() {
        let ctx = EngineContext::new();
        let lib = BlueprintLibrary::new();
        BlueprintLibrary::install_communication_hooks(lib.clone(), &ctx);

        let mut bp = BlueprintGraph::new("BP_RerouteTest");
        bp.variables.insert("Result".into(), json!(0.0));
        let beg = bp.add_node("BeginPlay", [0.0, 0.0], BlueprintNodeKind::EventBeginPlay);
        let c42 = bp.add_node("42", [0.0, 120.0], BlueprintNodeKind::ConstFloat(42.0));
        let set_v = bp.add_node(
            "Set Result",
            [360.0, 0.0],
            BlueprintNodeKind::SetVariable {
                name: "Result".into(),
            },
        );
        bp.connect(beg, "exec_out", set_v, "exec_in");
        bp.connect(c42, "value", set_v, "value");

        // Insert Exec Reroute on link 0 and Data Reroute on link 0 (the remaining data link)
        let r_exec = bp
            .insert_reroute_on_link(0, [180.0, 0.0], PinType::Exec)
            .expect("exec reroute");
        let data_idx = bp
            .links
            .iter()
            .position(|l| l.from_node == c42)
            .expect("data link");
        let r_data = bp
            .insert_reroute_on_link(data_idx, [180.0, 120.0], PinType::Float)
            .expect("data reroute");

        // Execute through both Reroute bridges!
        bp.execute_event("BeginPlay", 0.016, &ctx);
        assert_eq!(
            bp.variables.get("Result").and_then(|v| v.as_f64()),
            Some(42.0)
        );

        // Smart-delete both Reroute bridges and verify links reconnect transparently!
        assert!(bp.remove_reroute_and_reconnect(r_exec));
        assert!(bp.remove_reroute_and_reconnect(r_data));
        bp.variables.insert("Result".into(), json!(0.0));
        bp.execute_event("BeginPlay", 0.016, &ctx);
        assert_eq!(
            bp.variables.get("Result").and_then(|v| v.as_f64()),
            Some(42.0)
        );
    }

    #[test]
    fn test_ue5_vector_rotator_transform_and_actor_nodes() {
        let ctx = EngineContext::new();
        {
            let mut w = ctx.world.write();
            w.spawn(Entity::new("Hero").with_transform(Transform::from_xyz(1.0, 2.0, 3.0)));
        }

        let mut bp = BlueprintGraph::new("BP_MathTransformTest");
        let beg = bp.add_node("BeginPlay", [0.0, 0.0], BlueprintNodeKind::EventBeginPlay);

        // MakeTransform(loc=[10,0,0], rot=[0,0,90], scale=[2,2,2]) -> TransformLocation([0,0,1]) -> SetVariable
        let loc = bp.add_node(
            "Loc",
            [0.0, 100.0],
            BlueprintNodeKind::ConstVec3([10.0, 0.0, 0.0]),
        );
        let rot = bp.add_node(
            "Rot",
            [0.0, 160.0],
            BlueprintNodeKind::ConstRotator([0.0, 0.0, 90.0]),
        );
        let scl = bp.add_node(
            "Scl",
            [0.0, 220.0],
            BlueprintNodeKind::ConstVec3([2.0, 2.0, 2.0]),
        );
        let mk_tf = bp.add_node(
            "MakeTransform",
            [180.0, 140.0],
            BlueprintNodeKind::MakeTransform,
        );
        bp.connect(loc, "value", mk_tf, "location");
        bp.connect(rot, "value", mk_tf, "rotation");
        bp.connect(scl, "value", mk_tf, "scale");

        let pt = bp.add_node(
            "Pt",
            [180.0, 240.0],
            BlueprintNodeKind::ConstVec3([0.0, 0.0, 1.0]),
        );
        let tf_loc = bp.add_node(
            "TransformLocation",
            [360.0, 160.0],
            BlueprintNodeKind::TransformLocation,
        );
        bp.connect(mk_tf, "out", tf_loc, "t");
        bp.connect(pt, "value", tf_loc, "location");

        // InverseTransformLocation(T, TransformLocation(T, pt)) should round-trip back to [0,0,1]!
        let inv_loc = bp.add_node(
            "InvTransformLoc",
            [540.0, 160.0],
            BlueprintNodeKind::InverseTransformLocation,
        );
        bp.connect(mk_tf, "out", inv_loc, "t");
        bp.connect(tf_loc, "out", inv_loc, "location");

        let set_rt = bp.add_node(
            "Set RoundTrip",
            [720.0, 0.0],
            BlueprintNodeKind::SetVariable {
                name: "RoundTrip".into(),
            },
        );
        let set_tf = bp.add_node(
            "SetActorTransform",
            [920.0, 0.0],
            BlueprintNodeKind::SetActorTransform {
                entity_name: "Hero".into(),
            },
        );
        let add_off = bp.add_node(
            "AddOffset",
            [1120.0, 0.0],
            BlueprintNodeKind::AddActorWorldOffset {
                entity_name: "Hero".into(),
                delta: [0.0, 5.0, 0.0],
            },
        );
        bp.connect(beg, "exec_out", set_rt, "exec_in");
        bp.connect(inv_loc, "out", set_rt, "value");
        bp.connect(set_rt, "exec_out", set_tf, "exec_in");
        bp.connect(mk_tf, "out", set_tf, "transform");
        bp.connect(set_tf, "exec_out", add_off, "exec_in");

        bp.execute_event("BeginPlay", 0.016, &ctx);

        let rt =
            crate::math_transform::parse_vec3(bp.variables.get("RoundTrip").cloned(), Vec3::ZERO);
        assert!(
            (rt - Vec3::new(0.0, 0.0, 1.0)).length() < 1e-3,
            "Round-trip TransformLocation failed: {:?}",
            rt
        );

        let hero_pos = ctx
            .world
            .read()
            .find_by_name("Hero")
            .unwrap()
            .transform
            .position;
        assert!(
            (hero_pos - Vec3::new(10.0, 5.0, 0.0)).length() < 1e-3,
            "Hero position mismatch: {:?}",
            hero_pos
        );
    }

    #[test]
    fn test_ue5_umg_create_widget_add_to_viewport_and_cursor() {
        let ctx = EngineContext::new();
        let added = std::sync::Arc::new(parking_lot::Mutex::new(Vec::<String>::new()));
        let cursor = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let added_c = added.clone();
        ctx.hooks
            .add_action("ui.add_to_viewport", 10, "test", move |_, p| {
                if let Some(wc) = p.get("widget_class").and_then(|v| v.as_str()) {
                    added_c.lock().push(wc.to_string());
                }
            });
        let cursor_c = cursor.clone();
        ctx.hooks
            .add_action("ui.set_show_mouse_cursor", 10, "test", move |_, p| {
                if let Some(b) = p.get("show").and_then(|v| v.as_bool()) {
                    cursor_c.store(b, std::sync::atomic::Ordering::SeqCst);
                }
            });

        let mut bp = BlueprintGraph::new("BP_MainMenu");
        let beg = bp.add_node("BeginPlay", [0.0, 0.0], BlueprintNodeKind::EventBeginPlay);
        let cw = bp.add_node(
            "CreateWidget",
            [200.0, 0.0],
            BlueprintNodeKind::CreateWidget {
                widget_class: "WBP_MainMenu".into(),
            },
        );
        let add = bp.add_node(
            "AddToViewport",
            [400.0, 0.0],
            BlueprintNodeKind::AddToViewport {
                widget_class: String::new(),
                z_order: 0,
            },
        );
        let cur = bp.add_node(
            "ShowCursor",
            [600.0, 0.0],
            BlueprintNodeKind::SetShowMouseCursor { show: true },
        );
        bp.connect(beg, "exec_out", cw, "exec_in");
        bp.connect(cw, "exec_out", add, "exec_in");
        bp.connect(cw, "widget", add, "target");
        bp.connect(add, "exec_out", cur, "exec_in");

        bp.execute_event("BeginPlay", 0.016, &ctx);
        assert_eq!(*added.lock(), vec!["WBP_MainMenu".to_string()]);
        assert!(cursor.load(std::sync::atomic::Ordering::SeqCst));
    }

    #[test]
    fn test_ue5_reflected_component_and_entity_get_set_properties() {
        let ctx = EngineContext::new();
        let mut bp = BlueprintGraph::new("BP_FlashlightTest");
        let cid = bp.add_component(BlueprintComponentKind::SpotLight, None);
        if let Some(c) = bp.components.iter_mut().find(|c| c.id == cid) {
            c.name = "FlashlightSpot".into();
        }
        assert!(cid > 0);
        bp.variables.insert("ReadIntensity".into(), json!(0.0));

        let beg = bp.add_node("BeginPlay", [0.0, 0.0], BlueprintNodeKind::EventBeginPlay);
        let get_comp = bp.add_node(
            "Get FlashlightSpot",
            [0.0, 120.0],
            BlueprintNodeKind::GetVariable {
                name: "FlashlightSpot".into(),
            },
        );
        let c9 = bp.add_node("9.5", [0.0, 200.0], BlueprintNodeKind::ConstFloat(9.5));
        let set_int = bp.add_node(
            "Set Intensity",
            [240.0, 0.0],
            BlueprintNodeKind::SetTargetProperty {
                target_name: String::new(),
                property_name: "Intensity".into(),
                value_type: PinType::Float,
                default_value: json!(9.5),
            },
        );
        let get_int = bp.add_node(
            "Get Intensity",
            [240.0, 160.0],
            BlueprintNodeKind::GetTargetProperty {
                target_name: String::new(),
                property_name: "Intensity".into(),
                value_type: PinType::Float,
            },
        );
        let save_v = bp.add_node(
            "Set ReadIntensity",
            [480.0, 0.0],
            BlueprintNodeKind::SetVariable {
                name: "ReadIntensity".into(),
            },
        );

        bp.connect(beg, "exec_out", set_int, "exec_in");
        bp.connect(get_comp, "value", set_int, "target");
        bp.connect(c9, "value", set_int, "value");
        bp.connect(set_int, "exec_out", save_v, "exec_in");
        bp.connect(get_comp, "value", get_int, "target");
        bp.connect(get_int, "value", save_v, "value");

        bp.execute_event("BeginPlay", 0.016, &ctx);
        assert_eq!(
            bp.components
                .iter()
                .find(|c| c.name == "FlashlightSpot")
                .unwrap()
                .intensity,
            9.5
        );
        assert_eq!(
            bp.variables.get("ReadIntensity").and_then(|v| v.as_f64()),
            Some(9.5)
        );
    }

    #[test]
    fn test_ue5_core_is_valid_flow_world_array_string_nodes() {
        let ctx = EngineContext::new();
        {
            let mut w = ctx.world.write();
            let mut e1 = Entity::new("Enemy_1");
            e1.tags.insert("Hostile".into());
            w.spawn(e1);
            w.spawn(Entity::new("Door_1"));
        }

        let mut bp = BlueprintGraph::new("BP_UE5CoreTest");
        bp.variables.insert("ValidHits".into(), json!(0.0));
        bp.variables.insert("InvalidHits".into(), json!(0.0));
        bp.variables.insert("DoNHits".into(), json!(0.0));
        bp.variables.insert("Gate0".into(), json!(0.0));
        bp.variables.insert("Gate1".into(), json!(0.0));
        bp.variables
            .insert("Items".into(), json!(["Key", "Medkit", "Ammo"]));
        bp.variables.insert("LoopCount".into(), json!(0.0));

        // 1. IsValid (exec): valid entity -> is_valid, missing -> is_not_valid
        let beg = bp.add_node("BeginPlay", [0.0, 0.0], BlueprintNodeKind::EventBeginPlay);
        let obj_ok = bp.add_node(
            "Enemy_1",
            [100.0, 80.0],
            BlueprintNodeKind::ConstString("Enemy_1".into()),
        );
        let iv_ok = bp.add_node("IsValid Ok", [160.0, 0.0], BlueprintNodeKind::IsValid);
        let inc_ok = bp.add_node(
            "Inc Valid",
            [320.0, 0.0],
            BlueprintNodeKind::IncrementVar {
                name: "ValidHits".into(),
                delta: 1.0,
            },
        );
        let obj_bad = bp.add_node(
            "Missing",
            [420.0, 80.0],
            BlueprintNodeKind::ConstString("MissingActor".into()),
        );
        let iv_bad = bp.add_node("IsValid Bad", [480.0, 0.0], BlueprintNodeKind::IsValid);
        let inc_bad = bp.add_node(
            "Inc Invalid",
            [640.0, 0.0],
            BlueprintNodeKind::IncrementVar {
                name: "InvalidHits".into(),
                delta: 1.0,
            },
        );

        // 2. ForEachLoop over "Items" (3 elements)
        let fe = bp.add_node(
            "ForEach",
            [800.0, 0.0],
            BlueprintNodeKind::ForEachLoop {
                array_var: "Items".into(),
            },
        );
        let inc_loop = bp.add_node(
            "Inc Loop",
            [960.0, 0.0],
            BlueprintNodeKind::IncrementVar {
                name: "LoopCount".into(),
                delta: 1.0,
            },
        );

        // 3. AddActorTag + ArrayRemoveIndex
        let add_tag = bp.add_node(
            "AddTag",
            [960.0, 120.0],
            BlueprintNodeKind::AddActorTag {
                entity_name: "Door_1".into(),
                tag: "Locked".into(),
            },
        );
        let rem_i = bp.add_node("Idx1", [1080.0, 200.0], BlueprintNodeKind::ConstInt(1));
        let rem_idx = bp.add_node(
            "RemoveIdx",
            [1120.0, 120.0],
            BlueprintNodeKind::ArrayRemoveIndex {
                array_var: "Items".into(),
            },
        );

        // 4. Pure checks saved into variables
        let has_tag = bp.add_node(
            "HasTag",
            [1120.0, 260.0],
            BlueprintNodeKind::ActorHasTag {
                entity_name: "Door_1".into(),
                tag: "Locked".into(),
            },
        );
        let set_has_tag = bp.add_node(
            "Set HasTag",
            [1280.0, 120.0],
            BlueprintNodeKind::SetVariable {
                name: "DoorLocked".into(),
            },
        );

        let clamp_val = bp.add_node("V", [1260.0, 420.0], BlueprintNodeKind::ConstInt(250));
        let clamp = bp.add_node(
            "ClampInt",
            [1400.0, 420.0],
            BlueprintNodeKind::ClampInt { min: 0, max: 100 },
        );
        let set_clamp = bp.add_node(
            "Set Clamp",
            [1440.0, 120.0],
            BlueprintNodeKind::SetVariable {
                name: "Clamped".into(),
            },
        );

        let ammo_str = bp.add_node(
            "Ammo",
            [1260.0, 500.0],
            BlueprintNodeKind::ConstString("Ammo".into()),
        );
        let arr_contains = bp.add_node(
            "Contains",
            [1400.0, 500.0],
            BlueprintNodeKind::ArrayContains {
                array_var: "Items".into(),
            },
        );
        let set_contains = bp.add_node(
            "Set Contains",
            [1600.0, 120.0],
            BlueprintNodeKind::SetVariable {
                name: "HasAmmo".into(),
            },
        );

        bp.connect(beg, "exec_out", iv_ok, "exec_in");
        bp.connect(obj_ok, "value", iv_ok, "object");
        bp.connect(iv_ok, "is_valid", inc_ok, "exec_in");
        bp.connect(inc_ok, "exec_out", iv_bad, "exec_in");
        bp.connect(obj_bad, "value", iv_bad, "object");
        bp.connect(iv_bad, "is_not_valid", inc_bad, "exec_in");
        bp.connect(inc_bad, "exec_out", fe, "exec_in");
        bp.connect(fe, "loop_body", inc_loop, "exec_in");
        bp.connect(fe, "completed", add_tag, "exec_in");
        bp.connect(add_tag, "exec_out", rem_idx, "exec_in");
        bp.connect(rem_i, "value", rem_idx, "index");
        bp.connect(rem_idx, "exec_out", set_has_tag, "exec_in");
        bp.connect(has_tag, "out", set_has_tag, "value");
        bp.connect(set_has_tag, "exec_out", set_clamp, "exec_in");
        bp.connect(clamp_val, "value", clamp, "value");
        bp.connect(clamp, "out", set_clamp, "value");
        bp.connect(set_clamp, "exec_out", set_contains, "exec_in");
        bp.connect(ammo_str, "value", arr_contains, "item");
        bp.connect(arr_contains, "out", set_contains, "value");

        // 5. DoN (max 2) + MultiGate (cycles out_0 -> out_1)
        let ev_step = bp.add_node(
            "Step",
            [0.0, 300.0],
            BlueprintNodeKind::EventCustom {
                event_name: "Step".into(),
            },
        );
        let don = bp.add_node("DoN", [160.0, 300.0], BlueprintNodeKind::DoN { n: 2 });
        let inc_don = bp.add_node(
            "Inc DoN",
            [320.0, 300.0],
            BlueprintNodeKind::IncrementVar {
                name: "DoNHits".into(),
                delta: 1.0,
            },
        );
        let mg = bp.add_node(
            "MultiGate",
            [480.0, 300.0],
            BlueprintNodeKind::MultiGate {
                start_index: 0,
                is_loop: true,
            },
        );
        let inc_g0 = bp.add_node(
            "Inc G0",
            [640.0, 260.0],
            BlueprintNodeKind::IncrementVar {
                name: "Gate0".into(),
                delta: 1.0,
            },
        );
        let inc_g1 = bp.add_node(
            "Inc G1",
            [640.0, 340.0],
            BlueprintNodeKind::IncrementVar {
                name: "Gate1".into(),
                delta: 1.0,
            },
        );
        bp.connect(ev_step, "exec_out", don, "exec_in");
        bp.connect(don, "exec_out", inc_don, "exec_in");
        bp.connect(inc_don, "exec_out", mg, "exec_in");
        bp.connect(mg, "out_0", inc_g0, "exec_in");
        bp.connect(mg, "out_1", inc_g1, "exec_in");

        bp.execute_event("BeginPlay", 0.016, &ctx);
        for _ in 0..4 {
            bp.execute_event("Step", 0.016, &ctx);
        }

        assert_eq!(
            bp.variables.get("ValidHits").and_then(|v| v.as_f64()),
            Some(1.0)
        );
        assert_eq!(
            bp.variables.get("InvalidHits").and_then(|v| v.as_f64()),
            Some(1.0)
        );
        assert_eq!(
            bp.variables.get("LoopCount").and_then(|v| v.as_f64()),
            Some(3.0)
        );
        assert_eq!(
            bp.variables.get("DoorLocked").and_then(|v| v.as_bool()),
            Some(true)
        );
        assert_eq!(
            bp.variables.get("Clamped").and_then(|v| v.as_f64()),
            Some(100.0)
        );
        assert_eq!(
            bp.variables.get("HasAmmo").and_then(|v| v.as_bool()),
            Some(true)
        );
        assert_eq!(
            bp.variables
                .get("Items")
                .and_then(|v| v.as_array())
                .map(|a| a.len()),
            Some(2)
        );
        assert_eq!(
            bp.variables.get("DoNHits").and_then(|v| v.as_f64()),
            Some(2.0)
        );
        assert_eq!(
            bp.variables.get("Gate0").and_then(|v| v.as_f64()),
            Some(1.0)
        );
        assert_eq!(
            bp.variables.get("Gate1").and_then(|v| v.as_f64()),
            Some(1.0)
        );
    }

    #[test]
    fn test_ue5_set_timer_by_event_delegate_pause_clear_and_queries() {
        let ctx = EngineContext::new();
        let mut bp = BlueprintGraph::new("BP_TimerTest");
        bp.variables.insert("Hits".into(), json!(0.0));
        bp.variables.insert("MyHandle".into(), json!(""));

        let beg = bp.add_node(
            "Event BeginPlay",
            [0.0, 0.0],
            BlueprintNodeKind::EventBeginPlay,
        );
        let ev_pulse = bp.add_node(
            "Custom Event: OnPulse",
            [0.0, 220.0],
            BlueprintNodeKind::EventCustom {
                event_name: "OnPulse".into(),
            },
        );
        let inc_hits = bp.add_node(
            "Inc Hits",
            [240.0, 220.0],
            BlueprintNodeKind::IncrementVar {
                name: "Hits".into(),
                delta: 1.0,
            },
        );
        let set_tmr = bp.add_node(
            "Set Timer by Event",
            [220.0, 0.0],
            BlueprintNodeKind::SetTimerByEvent {
                event_name: String::new(), // must resolve from wired red Delegate pin!
                time: 0.5,
                looping: true,
                max_once_per_frame: true,
                initial_start_delay: 1.0,
                initial_start_delay_variance: 0.0,
            },
        );
        let store_handle = bp.add_node(
            "Set MyHandle",
            [480.0, 0.0],
            BlueprintNodeKind::SetVariable {
                name: "MyHandle".into(),
            },
        );

        bp.connect(beg, "exec_out", set_tmr, "exec_in");
        bp.connect(ev_pulse, "delegate_out", set_tmr, "event_delegate");
        bp.connect(set_tmr, "exec_out", store_handle, "exec_in");
        bp.connect(set_tmr, "handle", store_handle, "value");
        bp.connect(ev_pulse, "exec_out", inc_hits, "exec_in");

        // Pause / Unpause / Clear events wired to MyHandle
        let ev_pause = bp.add_node(
            "PauseCmd",
            [0.0, 400.0],
            BlueprintNodeKind::EventCustom {
                event_name: "PauseCmd".into(),
            },
        );
        let get_h1 = bp.add_node(
            "Get MyHandle",
            [0.0, 480.0],
            BlueprintNodeKind::GetVariable {
                name: "MyHandle".into(),
            },
        );
        let pause_n = bp.add_node(
            "Pause Timer",
            [220.0, 400.0],
            BlueprintNodeKind::PauseTimerByHandle {
                event_name: String::new(),
            },
        );
        bp.connect(ev_pause, "exec_out", pause_n, "exec_in");
        bp.connect(get_h1, "value", pause_n, "handle");

        let ev_unpause = bp.add_node(
            "UnpauseCmd",
            [0.0, 560.0],
            BlueprintNodeKind::EventCustom {
                event_name: "UnpauseCmd".into(),
            },
        );
        let unpause_n = bp.add_node(
            "Unpause Timer",
            [220.0, 560.0],
            BlueprintNodeKind::UnPauseTimerByHandle {
                event_name: String::new(),
            },
        );
        bp.connect(ev_unpause, "exec_out", unpause_n, "exec_in");
        bp.connect(get_h1, "value", unpause_n, "handle");

        let ev_clear = bp.add_node(
            "ClearCmd",
            [0.0, 680.0],
            BlueprintNodeKind::EventCustom {
                event_name: "ClearCmd".into(),
            },
        );
        let clear_n = bp.add_node(
            "Clear Timer",
            [220.0, 680.0],
            BlueprintNodeKind::ClearTimer {
                event_name: String::new(),
            },
        );
        bp.connect(ev_clear, "exec_out", clear_n, "exec_in");
        bp.connect(get_h1, "value", clear_n, "handle");

        // Pure query snapshot event
        let ev_query = bp.add_node(
            "QueryCmd",
            [0.0, 800.0],
            BlueprintNodeKind::EventCustom {
                event_name: "QueryCmd".into(),
            },
        );
        let q_act = bp.add_node(
            "IsActive",
            [200.0, 800.0],
            BlueprintNodeKind::IsTimerActiveByHandle {
                event_name: String::new(),
            },
        );
        let q_pau = bp.add_node(
            "IsPaused",
            [200.0, 860.0],
            BlueprintNodeKind::IsTimerPausedByHandle {
                event_name: String::new(),
            },
        );
        let q_rem = bp.add_node(
            "Remaining",
            [200.0, 920.0],
            BlueprintNodeKind::GetTimerRemainingTimeByHandle {
                event_name: String::new(),
            },
        );
        let set_act = bp.add_node(
            "Set Active",
            [420.0, 800.0],
            BlueprintNodeKind::SetVariable {
                name: "QActive".into(),
            },
        );
        let set_pau = bp.add_node(
            "Set Paused",
            [620.0, 800.0],
            BlueprintNodeKind::SetVariable {
                name: "QPaused".into(),
            },
        );
        let set_rem = bp.add_node(
            "Set Rem",
            [820.0, 800.0],
            BlueprintNodeKind::SetVariable {
                name: "QRem".into(),
            },
        );
        bp.connect(get_h1, "value", q_act, "handle");
        bp.connect(get_h1, "value", q_pau, "handle");
        bp.connect(get_h1, "value", q_rem, "handle");
        bp.connect(ev_query, "exec_out", set_act, "exec_in");
        bp.connect(q_act, "out", set_act, "value");
        bp.connect(set_act, "exec_out", set_pau, "exec_in");
        bp.connect(q_pau, "out", set_pau, "value");
        bp.connect(set_pau, "exec_out", set_rem, "exec_in");
        bp.connect(q_rem, "out", set_rem, "value");

        // 1. BeginPlay starts timer with initial_start_delay = 1.0s
        bp.execute_event("BeginPlay", 0.016, &ctx);
        let h_str = bp
            .variables
            .get("MyHandle")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        assert!(
            h_str.starts_with("TimerHandle::"),
            "expected valid timer handle, got {:?}",
            h_str
        );

        // 2. Tick 0.6s -> hasn't fired yet, remaining ~0.4s
        bp.execute_event("Tick", 0.6, &ctx);
        assert_eq!(bp.variables.get("Hits").and_then(|v| v.as_f64()), Some(0.0));
        bp.execute_event("QueryCmd", 0.016, &ctx);
        assert_eq!(
            bp.variables.get("QActive").and_then(|v| v.as_bool()),
            Some(true)
        );
        assert_eq!(
            bp.variables.get("QPaused").and_then(|v| v.as_bool()),
            Some(false)
        );
        let rem = bp
            .variables
            .get("QRem")
            .and_then(|v| v.as_f64())
            .unwrap_or(-1.0);
        assert!(
            (rem - 0.4).abs() < 0.02,
            "expected remaining ~0.4s, got {}",
            rem
        );

        // 3. Tick 0.5s -> fires first time (1.1s >= 1.0s), next loop resets to rate = 0.5s
        bp.execute_event("Tick", 0.5, &ctx);
        assert_eq!(bp.variables.get("Hits").and_then(|v| v.as_f64()), Some(1.0));

        // 4. Tick 0.5s -> fires second time (looping at rate = 0.5s)
        bp.execute_event("Tick", 0.5, &ctx);
        assert_eq!(bp.variables.get("Hits").and_then(|v| v.as_f64()), Some(2.0));

        // 5. Pause -> ticks do NOT advance or fire
        bp.execute_event("PauseCmd", 0.016, &ctx);
        bp.execute_event("Tick", 2.0, &ctx);
        assert_eq!(bp.variables.get("Hits").and_then(|v| v.as_f64()), Some(2.0));
        bp.execute_event("QueryCmd", 0.016, &ctx);
        assert_eq!(
            bp.variables.get("QActive").and_then(|v| v.as_bool()),
            Some(false)
        );
        assert_eq!(
            bp.variables.get("QPaused").and_then(|v| v.as_bool()),
            Some(true)
        );

        // 6. Unpause -> resumes and fires again
        bp.execute_event("UnpauseCmd", 0.016, &ctx);
        bp.execute_event("Tick", 0.6, &ctx);
        assert_eq!(bp.variables.get("Hits").and_then(|v| v.as_f64()), Some(3.0));

        // 7. Clear -> removes timer, queries report inactive & remaining == -1.0
        bp.execute_event("ClearCmd", 0.016, &ctx);
        bp.execute_event("Tick", 2.0, &ctx);
        assert_eq!(bp.variables.get("Hits").and_then(|v| v.as_f64()), Some(3.0));
        bp.execute_event("QueryCmd", 0.016, &ctx);
        assert_eq!(
            bp.variables.get("QActive").and_then(|v| v.as_bool()),
            Some(false)
        );
        assert_eq!(
            bp.variables.get("QRem").and_then(|v| v.as_f64()),
            Some(-1.0)
        );
    }

    /// Exercise a diamond graph and independent read-only inputs from four threads.
    #[test]
    fn test_mandato_14b_pure_memo_recursive_and_concurrent_safety() {
        let ctx = std::sync::Arc::new(EngineContext::new());
        let mut bp = BlueprintGraph::new("RecursiveMemoTest");
        let c1 = bp.add_node("C1", [0.0, 0.0], BlueprintNodeKind::ConstFloat(3.0));
        let c2 = bp.add_node("C2", [0.0, 40.0], BlueprintNodeKind::ConstFloat(4.0));
        let add1 = bp.add_node("Add1", [120.0, 0.0], BlueprintNodeKind::MathAdd);
        let add2 = bp.add_node("Add2", [240.0, 0.0], BlueprintNodeKind::MathAdd);
        let add3 = bp.add_node("Add3", [360.0, 0.0], BlueprintNodeKind::MathAdd);
        let ev = bp.add_node("Tick", [0.0, 120.0], BlueprintNodeKind::EventTick);
        let set_v = bp.add_node(
            "SetOut",
            [480.0, 120.0],
            BlueprintNodeKind::SetVariable { name: "Out".into() },
        );

        bp.connect(c1, "value", add1, "a");
        bp.connect(c2, "value", add1, "b");
        bp.connect(add1, "out", add2, "a");
        bp.connect(add1, "out", add2, "b"); // diamond memo reuse!
        bp.connect(add2, "out", add3, "a");
        bp.connect(c1, "value", add3, "b");
        bp.connect(ev, "exec_out", set_v, "exec_in");
        bp.connect(add3, "out", set_v, "value");

        // Recursive diamond evaluation on main thread: (3+4)*2 + 3 = 17.0
        bp.execute_event("Tick", 0.016, &ctx);
        assert_eq!(bp.variables.get("Out").and_then(|v| v.as_f64()), Some(17.0));

        // Each read evaluates its own dependency tree.
        let shared = std::sync::Arc::new(bp);
        let mut handles = Vec::new();
        for _ in 0..4 {
            let g = std::sync::Arc::clone(&shared);
            let c = std::sync::Arc::clone(&ctx);
            handles.push(std::thread::spawn(move || {
                for _ in 0..200 {
                    let v = g
                        .eval_data_input(set_v, "value", &c)
                        .and_then(|x| x.as_f64());
                    assert_eq!(v, Some(17.0));
                }
            }));
        }
        for h in handles {
            h.join()
                .expect("Concurrent PureMemo evaluation must not panic or deadlock");
        }
    }

    #[test]
    fn data_evaluation_distinguishes_outputs_of_one_node() {
        let ctx = EngineContext::new();
        let mut bp = BlueprintGraph::new("TupleOutputs");
        let a = bp.add_node("A", [0.0; 2], BlueprintNodeKind::ConstInt(3));
        let b = bp.add_node("B", [0.0; 2], BlueprintNodeKind::ConstInt(8));
        let make = bp.add_node("Tuple", [0.0; 2], BlueprintNodeKind::RustMakeTuple);
        let split = bp.add_node("Split", [0.0; 2], BlueprintNodeKind::RustBreakTuple);
        let sum = bp.add_node("Sum", [0.0; 2], BlueprintNodeKind::MathAdd);
        let set = bp.add_node(
            "Out",
            [0.0; 2],
            BlueprintNodeKind::SetVariable { name: "Out".into() },
        );
        bp.connect(a, "value", make, "first");
        bp.connect(b, "value", make, "second");
        bp.connect(make, "out", split, "tuple");
        bp.connect(split, "first", sum, "a");
        bp.connect(split, "second", sum, "b");
        let other = bp.add_node("Other sum", [0.0; 2], BlueprintNodeKind::MathAdd);
        bp.connect(split, "first", other, "a");
        bp.connect(split, "second", other, "b");
        bp.connect(sum, "out", set, "value");
        bp.execute_event("BeginPlay", 0.016, &ctx);
        assert_eq!(bp.eval_data_input(set, "value", &ctx), Some(json!(11.0)));
    }

    #[test]
    fn cyclic_data_dependency_is_rejected_without_committing_a_partial_value() {
        let ctx = EngineContext::new();
        let mut bp = BlueprintGraph::new("CyclicData");
        let begin = bp.add_node("Begin", [0.0; 2], BlueprintNodeKind::EventBeginPlay);
        let add = bp.add_node("Cyclic add", [0.0; 2], BlueprintNodeKind::MathAdd);
        let set = bp.add_node(
            "Out",
            [0.0; 2],
            BlueprintNodeKind::SetVariable { name: "Out".into() },
        );
        bp.connect(begin, "exec_out", set, "exec_in");
        bp.connect(add, "out", add, "a");
        bp.connect(add, "out", set, "value");
        bp.execute_event("BeginPlay", 0.016, &ctx);
        assert!(!bp.variables.contains_key("Out"));
        assert!(ctx
            .logger
            .entries()
            .iter()
            .any(|entry| entry.message.contains("cyclic data dependency")));
    }

    #[test]
    fn successive_reads_in_the_same_event_observe_each_loop_iteration() {
        let ctx = EngineContext::new();
        let mut bp = BlueprintGraph::new("LoopIndex");
        let begin = bp.add_node("Begin", [0.0; 2], BlueprintNodeKind::EventBeginPlay);
        let loop_node = bp.add_node(
            "Loop",
            [0.0; 2],
            BlueprintNodeKind::ForLoop { start: 0, end: 4 },
        );
        let get = bp.add_node(
            "Index",
            [0.0; 2],
            BlueprintNodeKind::GetVariable {
                name: "_loop_index".into(),
            },
        );
        // Printing the data pin does not mutate Blueprint variables or clear the previous memo.
        let log = bp.add_node(
            "Log",
            [0.0; 2],
            BlueprintNodeKind::PrintLog {
                message: String::new(),
            },
        );
        bp.connect(begin, "exec_out", loop_node, "exec_in");
        bp.connect(loop_node, "loop_body", log, "exec_in");
        bp.connect(get, "value", log, "msg");
        bp.execute_event("BeginPlay", 0.016, &ctx);
        let messages: Vec<_> = ctx
            .logger
            .entries()
            .into_iter()
            .filter(|entry| entry.category == "Blueprint")
            .map(|entry| entry.message)
            .collect();
        assert_eq!(
            messages,
            [
                "[LoopIndex] 0",
                "[LoopIndex] 1",
                "[LoopIndex] 2",
                "[LoopIndex] 3"
            ]
        );
    }

    #[test]
    fn test_ue5_enhanced_input_blueprint_nodes_and_events() {
        let ctx = EngineContext::new();
        let mut bp = BlueprintGraph::new("BP_EnhancedInputTest");
        bp.variables.insert("MoveY".into(), json!(0.0));
        bp.variables.insert("JumpHits".into(), json!(0.0));

        // BeginPlay -> AddMappingContext("IMC_BaseGameplay", 5) -> HasMappingContext
        let beg = bp.add_node(
            "Event BeginPlay",
            [0.0, 0.0],
            BlueprintNodeKind::EventBeginPlay,
        );
        let add_imc = bp.add_node(
            "Add Mapping Context",
            [200.0, 0.0],
            BlueprintNodeKind::AddMappingContext {
                context_name: "IMC_BaseGameplay".into(),
                priority: 5,
            },
        );
        let has_imc = bp.add_node(
            "Has Mapping Context",
            [200.0, 120.0],
            BlueprintNodeKind::HasMappingContext {
                context_name: "IMC_BaseGameplay".into(),
            },
        );
        let set_has = bp.add_node(
            "Set HasIMC",
            [440.0, 0.0],
            BlueprintNodeKind::SetVariable {
                name: "HasIMC".into(),
            },
        );
        bp.connect(beg, "exec_out", add_imc, "exec_in");
        bp.connect(add_imc, "exec_out", set_has, "exec_in");
        bp.connect(has_imc, "out", set_has, "value");

        // EnhancedInputAction IA_Move -> Set MoveY from Value Y pin
        let ev_move = bp.add_node(
            "EnhancedInputAction IA_Move",
            [0.0, 260.0],
            BlueprintNodeKind::EventEnhancedInput {
                action_name: "IA_Move".into(),
            },
        );
        let set_my = bp.add_node(
            "Set MoveY",
            [280.0, 260.0],
            BlueprintNodeKind::SetVariable {
                name: "MoveY".into(),
            },
        );
        bp.connect(ev_move, "triggered", set_my, "exec_in");
        bp.connect(ev_move, "value_y", set_my, "value");

        // EnhancedInputAction IA_Jump -> Increment JumpHits on Triggered
        let ev_jump = bp.add_node(
            "EnhancedInputAction IA_Jump",
            [0.0, 440.0],
            BlueprintNodeKind::EventEnhancedInput {
                action_name: "IA_Jump".into(),
            },
        );
        let inc_jump = bp.add_node(
            "Inc JumpHits",
            [280.0, 440.0],
            BlueprintNodeKind::IncrementVar {
                name: "JumpHits".into(),
                delta: 1.0,
            },
        );
        bp.connect(ev_jump, "triggered", inc_jump, "exec_in");

        bp.execute_event("BeginPlay", 0.016, &ctx);
        assert_eq!(
            bp.variables.get("HasIMC").and_then(|v| v.as_bool()),
            Some(true)
        );

        // Simulate W + Space pressed -> evaluate EnhancedInputSubsystem -> dispatch to Blueprint!
        let fired = {
            let mut ei = ctx.enhanced_input.write();
            ei.set_digital(engine_core::enhanced_input::InputKey::KeyW, true);
            ei.set_digital(engine_core::enhanced_input::InputKey::Space, true);
            ei.evaluate(
                0.016,
                false,
                engine_core::enhanced_input::InputModifierContext::default(),
            )
        };
        for st in &fired {
            bp.execute_enhanced_input(st, 0.016, &ctx);
        }

        let move_y = bp
            .variables
            .get("MoveY")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0);
        assert!(
            move_y > 0.8,
            "expected IA_Move Value Y ~1.0, got {}",
            move_y
        );
        assert_eq!(
            bp.variables.get("JumpHits").and_then(|v| v.as_f64()),
            Some(1.0)
        );
    }

    #[test]
    fn enhanced_input_pure_outputs_use_the_dispatched_event_and_its_own_pin() {
        use engine_core::enhanced_input::{
            ActionInstanceState, InputActionValue, InputValueType, TriggerEvent,
        };

        let ctx = EngineContext::new();
        let mut bp = BlueprintGraph::new("InputSnapshot");
        let event = bp.add_node(
            "Move",
            [0.0; 2],
            BlueprintNodeKind::EventEnhancedInput {
                action_name: "IA_Move".into(),
            },
        );
        let sum = bp.add_node("Sum", [0.0; 2], BlueprintNodeKind::MathAdd);
        let other_sum = bp.add_node("Other sum", [0.0; 2], BlueprintNodeKind::MathAdd);
        let set = bp.add_node(
            "Store",
            [0.0; 2],
            BlueprintNodeKind::SetVariable {
                name: "Total".into(),
            },
        );
        for math in [sum, other_sum] {
            bp.connect(event, "value_x", math, "a");
            bp.connect(event, "value_y", math, "b");
        }
        bp.connect(event, "started", set, "exec_in");
        bp.connect(event, "triggered", set, "exec_in");
        bp.connect(sum, "result", set, "value");

        let mut snapshot = ActionInstanceState::idle("IA_Move", InputValueType::Axis2D);
        snapshot.event = TriggerEvent::Started;
        snapshot.value = InputActionValue::Axis2D(glam::Vec2::new(2.0, 5.0));
        bp.execute_enhanced_input(&snapshot, 0.016, &ctx);
        assert_eq!(bp.variables.get("Total"), Some(&json!(7.0)));

        snapshot.event = TriggerEvent::Triggered;
        snapshot.value = InputActionValue::Axis2D(glam::Vec2::new(-3.0, 7.0));
        bp.execute_enhanced_input(&snapshot, 0.016, &ctx);
        assert_eq!(bp.variables.get("Total"), Some(&json!(4.0)));
        assert_eq!(bp.eval_data_input(set, "value", &ctx), Some(json!(0.0)));
    }
}
