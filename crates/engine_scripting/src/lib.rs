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

pub mod nodes;
mod nodes_rust;
pub mod rust_nodes;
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

/// UE5 Blueprint Component Type (editable in the Blueprint Components tree, Details, and 3D Viewport!).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BlueprintComponentKind {
    SceneRoot,
    Camera,
    SpringArm,
    PointLight,
    SpotLight,
    BoxTrigger,
    SphereTrigger,
    CapsuleCollision,
    StaticMesh,
    SkeletalMesh,
    Audio,
    Arrow,
    PreRenderedPlate,
}

impl BlueprintComponentKind {
    pub fn display_name(self) -> &'static str {
        match self {
            Self::SceneRoot => "Scene Root",
            Self::Camera => "Camera",
            Self::SpringArm => "Spring Arm",
            Self::PointLight => "Point Light",
            Self::SpotLight => "Spot Light",
            Self::BoxTrigger => "Box Collision / Trigger",
            Self::SphereTrigger => "Sphere Collision / Trigger",
            Self::CapsuleCollision => "Capsule Collision",
            Self::StaticMesh => "Static Mesh",
            Self::SkeletalMesh => "Skeletal Mesh",
            Self::Audio => "Audio Component",
            Self::Arrow => "Arrow Component",
            Self::PreRenderedPlate => "Pre-Rendered Plate",
        }
    }

    pub fn default_base_name(self) -> &'static str {
        match self {
            Self::SceneRoot => "DefaultSceneRoot",
            Self::Camera => "Camera",
            Self::SpringArm => "SpringArm",
            Self::PointLight => "PointLight",
            Self::SpotLight => "SpotLight",
            Self::BoxTrigger => "BoxTrigger",
            Self::SphereTrigger => "SphereTrigger",
            Self::CapsuleCollision => "CapsuleCollision",
            Self::StaticMesh => "StaticMesh",
            Self::SkeletalMesh => "SkeletalMesh",
            Self::Audio => "Audio",
            Self::Arrow => "Arrow",
            Self::PreRenderedPlate => "PreRenderedPlate",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::SceneRoot => "◎",
            Self::Camera => "📷",
            Self::SpringArm => "⤢",
            Self::PointLight => "💡",
            Self::SpotLight => "🔦",
            Self::BoxTrigger => "▢",
            Self::SphereTrigger => "◯",
            Self::CapsuleCollision => "⬭",
            Self::StaticMesh => "🧊",
            Self::SkeletalMesh => "🦴",
            Self::Audio => "🔊",
            Self::Arrow => "➔",
            Self::PreRenderedPlate => "🖼",
        }
    }

    /// All addable UE5 component types shown in the Blueprint "+ Add" menu.
    pub fn addable_kinds() -> &'static [Self] {
        &[
            Self::Camera,
            Self::SpringArm,
            Self::PointLight,
            Self::SpotLight,
            Self::BoxTrigger,
            Self::SphereTrigger,
            Self::CapsuleCollision,
            Self::StaticMesh,
            Self::SkeletalMesh,
            Self::Audio,
            Self::Arrow,
            Self::PreRenderedPlate,
        ]
    }
}

/// First-class UE5 Blueprint Component attached to a Blueprint Class.
/// Selectable in the Components hierarchy AND directly in the 3D Blueprint Viewport with Move/Rotate/Scale gizmos.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlueprintComponent {
    pub id: u64,
    pub name: String,
    pub kind: BlueprintComponentKind,
    #[serde(default)]
    pub parent_id: Option<u64>,
    /// Local position relative to the Blueprint Actor root (X, Y, Z in meters).
    #[serde(default)]
    pub location: [f32; 3],
    /// Local Euler rotation in degrees: [Pitch (X), Yaw (Y), Roll (Z)].
    #[serde(default)]
    pub rotation_deg: [f32; 3],
    /// Local scale (X, Y, Z).
    #[serde(default = "default_unit_scale")]
    pub scale: [f32; 3],
    #[serde(default = "default_true")]
    pub visible: bool,
    /// RGB color (used by PointLight, SpotLight, Arrow, Triggers).
    #[serde(default = "default_comp_color")]
    pub color: [f32; 3],
    /// Light intensity or audio volume.
    #[serde(default = "default_intensity")]
    pub intensity: f32,
    /// Radius (PointLight/SpotLight attenuation, SphereTrigger, Capsule radius).
    #[serde(default = "default_radius")]
    pub radius: f32,
    /// Camera FOV (degrees) or SpotLight outer cone angle (degrees).
    #[serde(default = "default_fov")]
    pub fov_degrees: f32,
    /// SpringArm length or Capsule half-height.
    #[serde(default = "default_arm_length")]
    pub arm_length: f32,
    /// Half-extents (X, Y, Z) for BoxTrigger or PreRenderedPlate.
    #[serde(default = "default_extents")]
    pub extents: [f32; 3],
    /// Mesh / Audio / Plate asset reference.
    #[serde(default)]
    pub asset_path: String,
    /// Material override name for StaticMesh / SkeletalMesh.
    #[serde(default)]
    pub material_name: String,
}

fn default_unit_scale() -> [f32; 3] {
    [1.0, 1.0, 1.0]
}
fn default_true() -> bool {
    true
}
fn default_comp_color() -> [f32; 3] {
    [1.0, 0.85, 0.55]
}
fn default_intensity() -> f32 {
    2.5
}
fn default_radius() -> f32 {
    1.15
}
fn default_fov() -> f32 {
    55.0
}
fn default_arm_length() -> f32 {
    1.85
}
fn default_extents() -> [f32; 3] {
    [1.0, 0.9, 1.0]
}

impl BlueprintComponent {
    pub fn new(id: u64, name: impl Into<String>, kind: BlueprintComponentKind, parent_id: Option<u64>) -> Self {
        let (location, rotation_deg, color, radius, fov, arm, extents, asset) = match kind {
            BlueprintComponentKind::SceneRoot => ([0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.7, 0.75, 0.85], 0.2, 55.0, 0.0, [0.2, 0.2, 0.2], ""),
            BlueprintComponentKind::Camera => ([0.0, 1.55, 1.4], [0.0, 0.0, 0.0], [0.45, 0.82, 1.0], 0.3, 55.0, 0.0, [0.3, 0.2, 0.4], ""),
            BlueprintComponentKind::SpringArm => ([0.0, 1.42, 0.0], [-12.0, 0.0, 0.0], [0.92, 0.28, 0.28], 0.15, 55.0, 1.85, [0.1, 0.1, 1.85], ""),
            BlueprintComponentKind::PointLight => ([0.0, 1.2, 0.0], [0.0, 0.0, 0.0], [1.0, 0.78, 0.32], 1.25, 55.0, 0.0, [0.25, 0.25, 0.25], ""),
            BlueprintComponentKind::SpotLight => ([0.0, 1.6, 0.0], [-35.0, 0.0, 0.0], [1.0, 0.92, 0.70], 2.2, 42.0, 0.0, [0.3, 0.3, 0.3], ""),
            BlueprintComponentKind::BoxTrigger => ([0.0, 0.9, 0.0], [0.0, 0.0, 0.0], [0.96, 0.65, 0.20], 1.0, 55.0, 0.0, [1.0, 0.9, 1.0], ""),
            BlueprintComponentKind::SphereTrigger => ([0.0, 0.9, 0.0], [0.0, 0.0, 0.0], [0.30, 0.88, 0.52], 1.15, 55.0, 0.0, [1.0, 1.0, 1.0], ""),
            BlueprintComponentKind::CapsuleCollision => ([0.0, 0.92, 0.0], [0.0, 0.0, 0.0], [0.28, 0.85, 1.0], 0.38, 55.0, 0.88, [0.38, 0.88, 0.38], ""),
            BlueprintComponentKind::StaticMesh => ([0.0, 0.5, 0.0], [0.0, 0.0, 0.0], [0.78, 0.82, 0.90], 0.5, 55.0, 0.0, [0.5, 0.5, 0.5], "cube"),
            BlueprintComponentKind::SkeletalMesh => ([0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.82, 0.86, 0.94], 0.5, 55.0, 0.0, [0.4, 0.9, 0.4], ""),
            BlueprintComponentKind::Audio => ([0.0, 1.1, 0.0], [0.0, 0.0, 0.0], [0.68, 0.52, 0.98], 1.1, 55.0, 0.0, [0.25, 0.25, 0.25], ""),
            BlueprintComponentKind::Arrow => ([0.0, 1.0, 0.0], [0.0, 0.0, 0.0], [0.32, 0.96, 0.50], 0.8, 55.0, 1.1, [0.2, 0.2, 1.0], ""),
            BlueprintComponentKind::PreRenderedPlate => ([0.0, 1.15, -0.95], [0.0, 0.0, 0.0], [0.32, 0.72, 1.0], 1.0, 55.0, 0.0, [1.25, 0.88, 0.03], ""),
        };
        Self {
            id,
            name: name.into(),
            kind,
            parent_id,
            location,
            rotation_deg,
            scale: [1.0, 1.0, 1.0],
            visible: true,
            color,
            intensity: 2.5,
            radius,
            fov_degrees: fov,
            arm_length: arm,
            extents,
            asset_path: asset.into(),
            material_name: "default".into(),
        }
    }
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
}

impl BlueprintGraph {
    pub fn new(name: impl Into<String>) -> Self {
        let name = name.into();
        let lower = name.to_lowercase();
        let parent_class = if lower.contains("character") || lower.contains("zombie") || lower.contains("player") && !lower.contains("start") {
            "Character"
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
        if !self.components.is_empty() {
            return;
        }
        let lower = self.name.to_lowercase();
        let root = BlueprintComponent::new(1, "DefaultSceneRoot", BlueprintComponentKind::SceneRoot, None);
        self.components.push(root);

        if lower.contains("firstperson") || lower.contains("fps") {
            self.components.push(BlueprintComponent::new(2, "CapsuleComponent", BlueprintComponentKind::CapsuleCollision, Some(1)));
            let mut cam = BlueprintComponent::new(3, "FirstPersonCamera", BlueprintComponentKind::Camera, Some(2));
            cam.location = [0.0, 1.55, 0.0];
            cam.fov_degrees = 75.0;
            self.components.push(cam);
        } else if lower.contains("thirdperson") || lower.contains("character") || lower.contains("player") && !lower.contains("start") {
            self.components.push(BlueprintComponent::new(2, "CapsuleComponent", BlueprintComponentKind::CapsuleCollision, Some(1)));
            self.components.push(BlueprintComponent::new(3, "SkeletalMeshComponent", BlueprintComponentKind::SkeletalMesh, Some(2)));
            let mut boom = BlueprintComponent::new(4, "CameraBoom", BlueprintComponentKind::SpringArm, Some(2));
            boom.location = [0.0, 1.42, 0.0];
            boom.arm_length = 1.95;
            self.components.push(boom);
            let mut cam = BlueprintComponent::new(5, "FollowCamera", BlueprintComponentKind::Camera, Some(4));
            cam.location = [0.35, 1.80, 1.85];
            cam.rotation_deg = [-11.0, 10.0, 0.0];
            self.components.push(cam);
        } else if lower.contains("zombie") {
            self.components.push(BlueprintComponent::new(2, "CapsuleComponent", BlueprintComponentKind::CapsuleCollision, Some(1)));
            self.components.push(BlueprintComponent::new(3, "SkeletalMeshComponent", BlueprintComponentKind::SkeletalMesh, Some(2)));
            let mut sense = BlueprintComponent::new(4, "AggroSphere", BlueprintComponentKind::SphereTrigger, Some(1));
            sense.radius = 1.35;
            self.components.push(sense);
        } else if lower.contains("lantern") || lower.contains("light") {
            let mut light = BlueprintComponent::new(2, "PointLightComponent", BlueprintComponentKind::PointLight, Some(1));
            light.location = [0.0, 1.15, 0.0];
            light.radius = 1.25;
            self.components.push(light);
        } else if lower.contains("camerazone") || lower.contains("trigger") {
            let mut trig = BlueprintComponent::new(2, "BoxTriggerComponent", BlueprintComponentKind::BoxTrigger, Some(1));
            trig.location = [0.0, 0.90, 0.0];
            trig.extents = [1.05, 0.90, 1.05];
            self.components.push(trig);
            let mut cam = BlueprintComponent::new(3, "FixedCameraComponent", BlueprintComponentKind::Camera, Some(1));
            cam.location = [1.45, 1.75, 1.45];
            cam.rotation_deg = [-20.0, 45.0, 0.0];
            self.components.push(cam);
        } else if lower.contains("prerenderedlevelmanager") || lower.contains("levelmanager") {
            let mut cam = BlueprintComponent::new(2, "PreRenderedCineCam", BlueprintComponentKind::Camera, Some(1));
            cam.location = [0.0, 1.15, 1.45];
            self.components.push(cam);
            let mut plate = BlueprintComponent::new(3, "PreRenderedPlate", BlueprintComponentKind::PreRenderedPlate, Some(1));
            plate.location = [0.0, 1.15, -0.95];
            self.components.push(plate);
        } else if lower.contains("pickup") {
            self.components.push(BlueprintComponent::new(2, "StaticMeshComponent", BlueprintComponentKind::StaticMesh, Some(1)));
            self.components.push(BlueprintComponent::new(3, "SphereTriggerComponent", BlueprintComponentKind::SphereTrigger, Some(1)));
        } else if lower.contains("jumppad") {
            self.components.push(BlueprintComponent::new(2, "PadMesh", BlueprintComponentKind::StaticMesh, Some(1)));
            self.components.push(BlueprintComponent::new(3, "LaunchTrigger", BlueprintComponentKind::BoxTrigger, Some(1)));
            let mut arr = BlueprintComponent::new(4, "LaunchDirection", BlueprintComponentKind::Arrow, Some(1));
            arr.location = [0.0, 1.0, 0.0];
            arr.rotation_deg = [90.0, 0.0, 0.0];
            self.components.push(arr);
        } else if lower.contains("door") {
            self.components.push(BlueprintComponent::new(2, "DoorMesh", BlueprintComponentKind::StaticMesh, Some(1)));
            let mut trig = BlueprintComponent::new(3, "InteractionTrigger", BlueprintComponentKind::BoxTrigger, Some(1));
            trig.location = [0.0, 0.95, 0.95];
            trig.extents = [0.95, 0.95, 0.65];
            self.components.push(trig);
        } else if lower.contains("typewriter") || lower.contains("save") {
            self.components.push(BlueprintComponent::new(2, "TypewriterMesh", BlueprintComponentKind::StaticMesh, Some(1)));
            self.components.push(BlueprintComponent::new(3, "SaveAreaSphere", BlueprintComponentKind::SphereTrigger, Some(1)));
        } else if lower.contains("pillar") {
            self.components.push(BlueprintComponent::new(2, "PillarMesh", BlueprintComponentKind::StaticMesh, Some(1)));
            self.components.push(BlueprintComponent::new(3, "HitCollider", BlueprintComponentKind::BoxTrigger, Some(1)));
        } else if lower.contains("playerstart") || lower.contains("player_start") {
            self.components.push(BlueprintComponent::new(2, "CapsuleComponent", BlueprintComponentKind::CapsuleCollision, Some(1)));
            let mut arr = BlueprintComponent::new(3, "SpawnForwardArrow", BlueprintComponentKind::Arrow, Some(1));
            arr.location = [0.0, 1.0, 0.0];
            self.components.push(arr);
        } else {
            self.components.push(BlueprintComponent::new(2, "StaticMeshComponent", BlueprintComponentKind::StaticMesh, Some(1)));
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
}
