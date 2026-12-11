//! Machine-Readable Engine Blueprint Schema Exporter (§54, §60).
//!
//! Exports a deterministic, versioned JSON schema of all registered `PinType`s,
//! `BlueprintNodeKind`s (with their real input/output pin definitions, categories,
//! pure/exec flags, and sandbox capabilities), and `ScriptTrustLevel` policies so
//! AI authoring assistants (Codex, Gemini, Claude), CLI tools, and the Editor share
//! a single authoritative catalog without parsing Rust source files.

use crate::nodes::{BlueprintNodeKind, PinDef, PinType};
use crate::sandbox::{ExecutionBudget, ScriptTrustLevel};
use serde::{Deserialize, Serialize};
use serde_json::json;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SchemaPin {
    pub name: String,
    pub label: String,
    pub pin_type: String,
}

impl From<PinDef> for SchemaPin {
    fn from(p: PinDef) -> Self {
        Self {
            name: p.name.to_string(),
            label: p.label.to_string(),
            pin_type: p.pin_type.ue5_name().to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SchemaNodeEntry {
    pub kind_id: String,
    pub category: String,
    pub is_pure: bool,
    pub mutates_world: bool,
    pub uses_hooks: bool,
    pub inputs: Vec<SchemaPin>,
    pub outputs: Vec<SchemaPin>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineBlueprintSchema {
    pub schema_version: u32,
    pub engine_name: String,
    pub pin_types: Vec<String>,
    pub trust_policies: Vec<ExecutionBudget>,
    pub nodes: Vec<SchemaNodeEntry>,
}

/// Returns `true` if executing this node can mutate world entities, physics, lights, or transforms.
pub fn node_mutates_world(kind: &BlueprintNodeKind) -> bool {
    matches!(
        kind,
        BlueprintNodeKind::SpawnEntity { .. }
            | BlueprintNodeKind::SpawnPrefab { .. }
            | BlueprintNodeKind::DestroyEntity { .. }
            | BlueprintNodeKind::SetEntityPosition { .. }
            | BlueprintNodeKind::MoveEntity { .. }
            | BlueprintNodeKind::RotateEntityYaw { .. }
            | BlueprintNodeKind::SetActorScale { .. }
            | BlueprintNodeKind::SetActorRotation { .. }
            | BlueprintNodeKind::SetActorTransform { .. }
            | BlueprintNodeKind::AddActorWorldOffset { .. }
            | BlueprintNodeKind::AddActorWorldRotation { .. }
            | BlueprintNodeKind::SetEntityMaterial { .. }
            | BlueprintNodeKind::SetEntityActive { .. }
            | BlueprintNodeKind::ApplyDamage { .. }
            | BlueprintNodeKind::AddPhysicsImpulse { .. }
            | BlueprintNodeKind::SpawnVfx { .. }
            | BlueprintNodeKind::SpawnVfxAttached { .. }
            | BlueprintNodeKind::NiagaraSpawnAtLocation { .. }
            | BlueprintNodeKind::OpenLevel { .. }
            | BlueprintNodeKind::OpenLevelTravel { .. }
            | BlueprintNodeKind::LoadStreamLevel { .. }
            | BlueprintNodeKind::UnloadStreamLevel { .. }
    )
}

/// Returns `true` if executing this node dispatches engine hooks or cross-system messages.
pub fn node_uses_hooks(kind: &BlueprintNodeKind) -> bool {
    matches!(
        kind,
        BlueprintNodeKind::FireHook { .. }
            | BlueprintNodeKind::CallDispatcher { .. }
            | BlueprintNodeKind::SendInterfaceMessage { .. }
            | BlueprintNodeKind::PlaySoundSurface { .. }
    )
}

fn push_node(
    out: &mut Vec<SchemaNodeEntry>,
    kind_id: &str,
    category: &str,
    sample: BlueprintNodeKind,
) {
    let (raw_in, raw_out) = sample.pins();
    let inputs: Vec<SchemaPin> = raw_in.into_iter().map(SchemaPin::from).collect();
    let outputs: Vec<SchemaPin> = raw_out.into_iter().map(SchemaPin::from).collect();
    let is_pure = !inputs.iter().any(|p| p.pin_type == "Exec")
        && !outputs.iter().any(|p| p.pin_type == "Exec");
    let mutates_world = node_mutates_world(&sample);
    let uses_hooks = node_uses_hooks(&sample);
    out.push(SchemaNodeEntry {
        kind_id: kind_id.to_string(),
        category: category.to_string(),
        is_pure,
        mutates_world,
        uses_hooks,
        inputs,
        outputs,
    });
}

/// Generates the complete, deterministic machine-readable Blueprint schema (§54).
pub fn build_engine_blueprint_schema() -> EngineBlueprintSchema {
    let pin_types = vec![
        PinType::Exec,
        PinType::Bool,
        PinType::Byte,
        PinType::Int,
        PinType::Int64,
        PinType::Float,
        PinType::Name,
        PinType::String,
        PinType::Text,
        PinType::Vec3,
        PinType::Rotator,
        PinType::Transform,
        PinType::ObjectRef,
        PinType::ClassRef,
        PinType::SoftObjectRef,
        PinType::SoftClassRef,
        PinType::Interface,
        PinType::Struct,
        PinType::Enum,
        PinType::Delegate,
        PinType::Any,
    ]
    .into_iter()
    .map(|p| p.ue5_name().to_string())
    .collect();

    let trust_policies = vec![
        ExecutionBudget::for_trust(ScriptTrustLevel::EngineInternal),
        ExecutionBudget::for_trust(ScriptTrustLevel::ProjectAuthor),
        ExecutionBudget::for_trust(ScriptTrustLevel::ModSandbox),
        ExecutionBudget::for_trust(ScriptTrustLevel::Untrusted),
    ];

    let mut nodes = Vec::new();
    // Events
    push_node(
        &mut nodes,
        "EventBeginPlay",
        "Events",
        BlueprintNodeKind::EventBeginPlay,
    );
    push_node(
        &mut nodes,
        "EventTick",
        "Events",
        BlueprintNodeKind::EventTick,
    );
    push_node(
        &mut nodes,
        "EventTimer",
        "Events",
        BlueprintNodeKind::EventTimer {
            timer_name: "Timer".into(),
            interval: 1.0,
        },
    );
    push_node(
        &mut nodes,
        "EventCustom",
        "Events",
        BlueprintNodeKind::EventCustom {
            event_name: "OnCustom".into(),
        },
    );
    push_node(
        &mut nodes,
        "EventInputKey",
        "Input",
        BlueprintNodeKind::EventInputKey { key: "KeyE".into() },
    );
    push_node(
        &mut nodes,
        "EventEnhancedInput",
        "Input",
        BlueprintNodeKind::EventEnhancedInput {
            action_name: "IA_Move".into(),
        },
    );
    push_node(
        &mut nodes,
        "EventOnOverlap",
        "Collision",
        BlueprintNodeKind::EventOnOverlap {
            tag_filter: String::new(),
        },
    );
    push_node(
        &mut nodes,
        "EventOnHook",
        "Events",
        BlueprintNodeKind::EventOnHook {
            hook_name: "game.event".into(),
        },
    );
    push_node(
        &mut nodes,
        "EventOnInterfaceMessage",
        "Interfaces",
        BlueprintNodeKind::EventOnInterfaceMessage {
            interface_name: "BPI_Interactable".into(),
            function_name: "Interact".into(),
        },
    );
    push_node(
        &mut nodes,
        "EventOnVfxFinished",
        "VFX",
        BlueprintNodeKind::EventOnVfxFinished {
            tag_filter: String::new(),
        },
    );
    push_node(
        &mut nodes,
        "EventOnVfxCollision",
        "VFX",
        BlueprintNodeKind::EventOnVfxCollision {
            tag_filter: String::new(),
        },
    );
    push_node(
        &mut nodes,
        "EventOnVfxEvent",
        "VFX",
        BlueprintNodeKind::EventOnVfxEvent {
            event_name: String::new(),
        },
    );

    // Flow Control
    push_node(
        &mut nodes,
        "Branch",
        "Flow Control",
        BlueprintNodeKind::Branch,
    );
    push_node(
        &mut nodes,
        "Sequence",
        "Flow Control",
        BlueprintNodeKind::Sequence { count: 2 },
    );
    push_node(
        &mut nodes,
        "ForLoop",
        "Flow Control",
        BlueprintNodeKind::ForLoop { start: 0, end: 5 },
    );
    push_node(
        &mut nodes,
        "WhileLoop",
        "Flow Control",
        BlueprintNodeKind::WhileLoop { max_iterations: 64 },
    );
    push_node(
        &mut nodes,
        "ForEachLoop",
        "Flow Control",
        BlueprintNodeKind::ForEachLoop {
            array_var: "Items".into(),
        },
    );
    push_node(
        &mut nodes,
        "FlipFlop",
        "Flow Control",
        BlueprintNodeKind::FlipFlop,
    );
    push_node(
        &mut nodes,
        "DoOnce",
        "Flow Control",
        BlueprintNodeKind::DoOnce,
    );
    push_node(
        &mut nodes,
        "DoN",
        "Flow Control",
        BlueprintNodeKind::DoN { n: 3 },
    );
    push_node(
        &mut nodes,
        "Gate",
        "Flow Control",
        BlueprintNodeKind::Gate { start_open: true },
    );
    push_node(
        &mut nodes,
        "MultiGate",
        "Flow Control",
        BlueprintNodeKind::MultiGate {
            start_index: 0,
            is_loop: true,
        },
    );
    push_node(
        &mut nodes,
        "Delay",
        "Flow Control",
        BlueprintNodeKind::Delay { seconds: 1.0 },
    );
    push_node(
        &mut nodes,
        "RetriggerableDelay",
        "Flow Control",
        BlueprintNodeKind::RetriggerableDelay { seconds: 1.0 },
    );
    push_node(
        &mut nodes,
        "SwitchOnInt",
        "Flow Control",
        BlueprintNodeKind::SwitchOnInt,
    );
    push_node(
        &mut nodes,
        "SwitchOnString",
        "Flow Control",
        BlueprintNodeKind::SwitchOnString {
            case_a: "A".into(),
            case_b: "B".into(),
        },
    );
    push_node(
        &mut nodes,
        "Select",
        "Flow Control",
        BlueprintNodeKind::Select,
    );
    push_node(
        &mut nodes,
        "SetTimerByEvent",
        "Time",
        BlueprintNodeKind::SetTimerByEvent {
            event_name: "OnTimer".into(),
            time: 1.0,
            looping: false,
            max_once_per_frame: false,
            initial_start_delay: 0.0,
            initial_start_delay_variance: 0.0,
        },
    );
    push_node(
        &mut nodes,
        "ClearTimer",
        "Time",
        BlueprintNodeKind::ClearTimer {
            event_name: "OnTimer".into(),
        },
    );

    // Variables, Constants & Collections
    push_node(
        &mut nodes,
        "ConstFloat",
        "Constants",
        BlueprintNodeKind::ConstFloat(0.0),
    );
    push_node(
        &mut nodes,
        "ConstInt",
        "Constants",
        BlueprintNodeKind::ConstInt(0),
    );
    push_node(
        &mut nodes,
        "ConstBool",
        "Constants",
        BlueprintNodeKind::ConstBool(false),
    );
    push_node(
        &mut nodes,
        "ConstString",
        "Constants",
        BlueprintNodeKind::ConstString(String::new()),
    );
    push_node(
        &mut nodes,
        "ConstVec3",
        "Constants",
        BlueprintNodeKind::ConstVec3([0.0, 0.0, 0.0]),
    );
    push_node(
        &mut nodes,
        "ConstRotator",
        "Constants",
        BlueprintNodeKind::ConstRotator([0.0, 0.0, 0.0]),
    );
    push_node(
        &mut nodes,
        "GetVariable",
        "Variables",
        BlueprintNodeKind::GetVariable { name: "Var".into() },
    );
    push_node(
        &mut nodes,
        "SetVariable",
        "Variables",
        BlueprintNodeKind::SetVariable { name: "Var".into() },
    );
    push_node(
        &mut nodes,
        "IncrementVar",
        "Variables",
        BlueprintNodeKind::IncrementVar {
            name: "Var".into(),
            delta: 1.0,
        },
    );
    push_node(
        &mut nodes,
        "ArrayPush",
        "Collections",
        BlueprintNodeKind::ArrayPush {
            array_var: "Items".into(),
        },
    );
    push_node(
        &mut nodes,
        "ArrayGet",
        "Collections",
        BlueprintNodeKind::ArrayGet {
            array_var: "Items".into(),
        },
    );
    push_node(
        &mut nodes,
        "ArrayLength",
        "Collections",
        BlueprintNodeKind::ArrayLength {
            array_var: "Items".into(),
        },
    );
    push_node(
        &mut nodes,
        "ArrayClear",
        "Collections",
        BlueprintNodeKind::ArrayClear {
            array_var: "Items".into(),
        },
    );
    push_node(
        &mut nodes,
        "SetPersistenceFlag",
        "Save",
        BlueprintNodeKind::SetPersistenceFlag {
            key: "Key".into(),
            value: json!(true),
        },
    );

    // Math, Logic & Strings
    push_node(&mut nodes, "MathAdd", "Math", BlueprintNodeKind::MathAdd);
    push_node(&mut nodes, "MathSub", "Math", BlueprintNodeKind::MathSub);
    push_node(&mut nodes, "MathMul", "Math", BlueprintNodeKind::MathMul);
    push_node(&mut nodes, "MathDiv", "Math", BlueprintNodeKind::MathDiv);
    push_node(
        &mut nodes,
        "MathClamp",
        "Math",
        BlueprintNodeKind::MathClamp { min: 0.0, max: 1.0 },
    );
    push_node(&mut nodes, "MathLerp", "Math", BlueprintNodeKind::MathLerp);
    push_node(&mut nodes, "MathSin", "Math", BlueprintNodeKind::MathSin);
    push_node(&mut nodes, "MathCos", "Math", BlueprintNodeKind::MathCos);
    push_node(
        &mut nodes,
        "RandomFloat",
        "Math",
        BlueprintNodeKind::RandomFloat { min: 0.0, max: 1.0 },
    );
    push_node(
        &mut nodes,
        "RandomInt",
        "Math",
        BlueprintNodeKind::RandomInt { min: 0, max: 10 },
    );
    push_node(
        &mut nodes,
        "CompareGreater",
        "Logic",
        BlueprintNodeKind::CompareGreater,
    );
    push_node(
        &mut nodes,
        "CompareLess",
        "Logic",
        BlueprintNodeKind::CompareLess,
    );
    push_node(
        &mut nodes,
        "CompareEqual",
        "Logic",
        BlueprintNodeKind::CompareEqual,
    );
    push_node(&mut nodes, "LogicAnd", "Logic", BlueprintNodeKind::LogicAnd);
    push_node(&mut nodes, "LogicOr", "Logic", BlueprintNodeKind::LogicOr);
    push_node(&mut nodes, "LogicNot", "Logic", BlueprintNodeKind::LogicNot);
    push_node(&mut nodes, "MakeVec3", "Math", BlueprintNodeKind::MakeVec3);
    push_node(
        &mut nodes,
        "BreakVec3",
        "Math",
        BlueprintNodeKind::BreakVec3,
    );
    push_node(
        &mut nodes,
        "Vec3Distance",
        "Math",
        BlueprintNodeKind::Vec3Distance,
    );
    push_node(
        &mut nodes,
        "StringAppend",
        "Strings",
        BlueprintNodeKind::StringAppend,
    );
    push_node(
        &mut nodes,
        "ToString",
        "Strings",
        BlueprintNodeKind::ToString,
    );

    // Entity, Transform, Physics & World
    push_node(
        &mut nodes,
        "SpawnEntity",
        "Entity",
        BlueprintNodeKind::SpawnEntity {
            name: "Actor".into(),
            mesh: "cube".into(),
            material: "default".into(),
            position: [0.0, 0.0, 0.0],
        },
    );
    push_node(
        &mut nodes,
        "DestroyEntity",
        "Entity",
        BlueprintNodeKind::DestroyEntity {
            entity_name: "Actor".into(),
        },
    );
    push_node(
        &mut nodes,
        "GetActorLocation",
        "Transform",
        BlueprintNodeKind::GetActorLocation {
            entity_name: "Actor".into(),
        },
    );
    push_node(
        &mut nodes,
        "SetEntityPosition",
        "Transform",
        BlueprintNodeKind::SetEntityPosition {
            entity_name: "Actor".into(),
            position: [0.0, 0.0, 0.0],
        },
    );
    push_node(
        &mut nodes,
        "MoveEntity",
        "Transform",
        BlueprintNodeKind::MoveEntity {
            entity_name: "Actor".into(),
            delta: [0.0, 0.0, 0.0],
        },
    );
    push_node(
        &mut nodes,
        "RotateEntityYaw",
        "Transform",
        BlueprintNodeKind::RotateEntityYaw {
            entity_name: "Actor".into(),
            degrees_per_sec: 45.0,
        },
    );
    push_node(
        &mut nodes,
        "SetActorScale",
        "Transform",
        BlueprintNodeKind::SetActorScale {
            entity_name: "Actor".into(),
            scale: [1.0, 1.0, 1.0],
        },
    );
    push_node(
        &mut nodes,
        "SetEntityActive",
        "Entity",
        BlueprintNodeKind::SetEntityActive {
            entity_name: "Actor".into(),
            active: true,
        },
    );
    push_node(
        &mut nodes,
        "SetEntityMaterial",
        "Materials",
        BlueprintNodeKind::SetEntityMaterial {
            entity_name: "Actor".into(),
            material: "default".into(),
        },
    );
    push_node(
        &mut nodes,
        "AddPhysicsImpulse",
        "Physics",
        BlueprintNodeKind::AddPhysicsImpulse {
            entity_name: "Actor".into(),
            impulse: [0.0, 5.0, 0.0],
        },
    );
    push_node(
        &mut nodes,
        "ApplyDamage",
        "Gameplay",
        BlueprintNodeKind::ApplyDamage {
            target_name: "Actor".into(),
            amount: 10.0,
        },
    );
    push_node(
        &mut nodes,
        "LineTraceByChannel",
        "Physics",
        BlueprintNodeKind::LineTraceByChannel {
            origin_entity: "Player".into(),
            distance: 10.0,
            out_hit_actor_var: "HitActor".into(),
            out_hit_distance_var: "HitDist".into(),
            log_hit: false,
            trace_channel: "Visibility".into(),
            trace_complex: false,
            ignore_self: true,
            ignore_actors: String::new(),
            draw_debug: "None".into(),
            debug_duration: 0.0,
        },
    );

    // Input, Audio, VFX, UI, Level & Debug
    push_node(
        &mut nodes,
        "AddMappingContext",
        "Input",
        BlueprintNodeKind::AddMappingContext {
            context_name: "IMC_Default".into(),
            priority: 0,
        },
    );
    push_node(
        &mut nodes,
        "RemoveMappingContext",
        "Input",
        BlueprintNodeKind::RemoveMappingContext {
            context_name: "IMC_Default".into(),
        },
    );
    push_node(
        &mut nodes,
        "GetInputActionValue",
        "Input",
        BlueprintNodeKind::GetInputActionValue {
            action_name: "IA_Move".into(),
        },
    );
    push_node(
        &mut nodes,
        "PlaySoundSurface",
        "Audio",
        BlueprintNodeKind::PlaySoundSurface {
            surface: "Metal".into(),
        },
    );
    push_node(
        &mut nodes,
        "SpawnVfx",
        "VFX",
        BlueprintNodeKind::SpawnVfx {
            system_name: "NS_Sparks".into(),
            tag: String::new(),
        },
    );
    push_node(
        &mut nodes,
        "SpawnVfxAttached",
        "VFX",
        BlueprintNodeKind::SpawnVfxAttached {
            system_name: "NS_Aura".into(),
            entity_name: "Player".into(),
            socket_name: String::new(),
            tag: String::new(),
        },
    );
    push_node(
        &mut nodes,
        "CameraShake",
        "Camera",
        BlueprintNodeKind::CameraShake { intensity: 0.25 },
    );
    push_node(
        &mut nodes,
        "CreateWidget",
        "UI",
        BlueprintNodeKind::CreateWidget {
            widget_class: "WBP_HUD".into(),
        },
    );
    push_node(
        &mut nodes,
        "AddToViewport",
        "UI",
        BlueprintNodeKind::AddToViewport {
            widget_class: "WBP_HUD".into(),
            z_order: 0,
        },
    );
    push_node(
        &mut nodes,
        "OpenLevelTravel",
        "World",
        BlueprintNodeKind::OpenLevelTravel {
            level_name: "Main".into(),
            player_start_tag: String::new(),
            fade_s: 0.5,
        },
    );
    push_node(
        &mut nodes,
        "CallFunction",
        "Functions",
        BlueprintNodeKind::CallFunction {
            function_name: "MyFunc".into(),
        },
    );
    push_node(
        &mut nodes,
        "CallDispatcher",
        "Events",
        BlueprintNodeKind::CallDispatcher {
            dispatcher_name: "OnEvent".into(),
        },
    );
    push_node(
        &mut nodes,
        "SendInterfaceMessage",
        "Interfaces",
        BlueprintNodeKind::SendInterfaceMessage {
            interface_name: "BPI_Interactable".into(),
            function_name: "Interact".into(),
            target_entity: "Actor".into(),
        },
    );
    push_node(
        &mut nodes,
        "FireHook",
        "Events",
        BlueprintNodeKind::FireHook {
            hook_name: "game.hook".into(),
            payload: json!({}),
        },
    );
    push_node(
        &mut nodes,
        "PrintLog",
        "Debug",
        BlueprintNodeKind::PrintLog {
            message: "Log".into(),
        },
    );

    EngineBlueprintSchema {
        schema_version: 1,
        engine_name: "RedDragonEngine".into(),
        pin_types,
        trust_policies,
        nodes,
    }
}
