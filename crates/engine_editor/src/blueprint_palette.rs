//! UE5 Blueprint Pin Colors, Compatibility Rules, Header Colors & Categorized Node Catalog (`blueprint_palette.rs`).

use egui::Color32;
use engine_scripting::{BlueprintNodeKind, PinType};
use serde_json::json;

pub fn pin_color(pt: PinType) -> Color32 {
    match pt {
        PinType::Exec => Color32::WHITE,
        PinType::Bool => Color32::from_rgb(220, 48, 48),
        PinType::Float => Color32::from_rgb(48, 205, 96),
        PinType::Int => Color32::from_rgb(38, 198, 218),
        PinType::String => Color32::from_rgb(232, 118, 240),
        PinType::Vec3 => Color32::from_rgb(250, 204, 24),
        PinType::Any => Color32::from_rgb(96, 165, 250),
    }
}

pub fn pin_short_badge(pt: PinType) -> &'static str {
    match pt {
        PinType::Bool => "B",
        PinType::Int => "I",
        PinType::Float => "F",
        PinType::String => "S",
        PinType::Vec3 => "V",
        PinType::Exec => "E",
        PinType::Any => "?",
    }
}

pub fn pins_compatible(a: PinType, b: PinType) -> bool {
    if a == PinType::Exec || b == PinType::Exec {
        return a == PinType::Exec && b == PinType::Exec;
    }
    if a == b || a == PinType::Any || b == PinType::Any {
        return true;
    }
    matches!((a, b), (PinType::Int, PinType::Float) | (PinType::Float, PinType::Int))
}

pub fn node_header_color(kind: &BlueprintNodeKind) -> Color32 {
    match kind {
        BlueprintNodeKind::EventBeginPlay
        | BlueprintNodeKind::EventTick
        | BlueprintNodeKind::EventOnHook { .. }
        | BlueprintNodeKind::EventCustom { .. }
        | BlueprintNodeKind::EventInputKey { .. }
        | BlueprintNodeKind::EventOnOverlap { .. }
        | BlueprintNodeKind::EventTimer { .. } => Color32::from_rgb(168, 36, 36),
        BlueprintNodeKind::FunctionEntry { .. }
        | BlueprintNodeKind::FunctionReturn
        | BlueprintNodeKind::CallFunction { .. } => Color32::from_rgb(42, 92, 165),
        BlueprintNodeKind::MacroEntry { .. }
        | BlueprintNodeKind::MacroOutput
        | BlueprintNodeKind::CallMacro { .. } => Color32::from_rgb(92, 102, 118),
        BlueprintNodeKind::CallDispatcher { .. } => Color32::from_rgb(155, 65, 130),
        BlueprintNodeKind::GetVariable { .. }
        | BlueprintNodeKind::SetVariable { .. }
        | BlueprintNodeKind::IncrementVar { .. }
        | BlueprintNodeKind::ConstFloat(_)
        | BlueprintNodeKind::ConstInt(_)
        | BlueprintNodeKind::ConstBool(_)
        | BlueprintNodeKind::ConstString(_)
        | BlueprintNodeKind::ConstVec3(_)
        | BlueprintNodeKind::ArrayPush { .. }
        | BlueprintNodeKind::ArrayGet { .. }
        | BlueprintNodeKind::ArrayLength { .. }
        | BlueprintNodeKind::ArrayClear { .. } => Color32::from_rgb(34, 118, 104),
        BlueprintNodeKind::MathAdd
        | BlueprintNodeKind::MathSub
        | BlueprintNodeKind::MathMul
        | BlueprintNodeKind::MathDiv
        | BlueprintNodeKind::MathMod
        | BlueprintNodeKind::MathAbs
        | BlueprintNodeKind::MathSin
        | BlueprintNodeKind::MathCos
        | BlueprintNodeKind::MathPow
        | BlueprintNodeKind::MathMin
        | BlueprintNodeKind::MathMax
        | BlueprintNodeKind::MathLerp
        | BlueprintNodeKind::MathClamp { .. }
        | BlueprintNodeKind::RandomFloat { .. }
        | BlueprintNodeKind::RandomInt { .. }
        | BlueprintNodeKind::GetDistance { .. }
        | BlueprintNodeKind::GetActorLocation { .. }
        | BlueprintNodeKind::CompareGreater
        | BlueprintNodeKind::CompareLess
        | BlueprintNodeKind::CompareGreaterEq
        | BlueprintNodeKind::CompareLessEq
        | BlueprintNodeKind::CompareEqual
        | BlueprintNodeKind::CompareNotEqual
        | BlueprintNodeKind::LogicAnd
        | BlueprintNodeKind::LogicOr
        | BlueprintNodeKind::LogicXor
        | BlueprintNodeKind::LogicNot
        | BlueprintNodeKind::MakeVec3
        | BlueprintNodeKind::BreakVec3
        | BlueprintNodeKind::Vec3Add
        | BlueprintNodeKind::Vec3Sub
        | BlueprintNodeKind::Vec3Scale
        | BlueprintNodeKind::Vec3Normalize
        | BlueprintNodeKind::Vec3Distance
        | BlueprintNodeKind::Vec3Lerp
        | BlueprintNodeKind::StringAppend
        | BlueprintNodeKind::StringContains
        | BlueprintNodeKind::ToString
        | BlueprintNodeKind::Select => Color32::from_rgb(46, 132, 74),
        BlueprintNodeKind::Branch
        | BlueprintNodeKind::Sequence { .. }
        | BlueprintNodeKind::ForLoop { .. }
        | BlueprintNodeKind::WhileLoop { .. }
        | BlueprintNodeKind::FlipFlop
        | BlueprintNodeKind::DoOnce
        | BlueprintNodeKind::Gate { .. }
        | BlueprintNodeKind::SwitchOnInt
        | BlueprintNodeKind::SwitchOnString { .. }
        | BlueprintNodeKind::Delay { .. } => Color32::from_rgb(82, 86, 98),
        BlueprintNodeKind::ApplyDamage { .. }
        | BlueprintNodeKind::AddPhysicsImpulse { .. }
        | BlueprintNodeKind::PlayAnimation { .. }
        | BlueprintNodeKind::LineTraceByChannel { .. }
        | BlueprintNodeKind::MoveNpcTo { .. } => Color32::from_rgb(142, 78, 32),
        _ => Color32::from_rgb(38, 86, 148),
    }
}

/// Complete categorized catalog of game-development Blueprint nodes for the UE5 Action Menu.
pub fn build_node_catalog() -> Vec<(&'static str, &'static str, BlueprintNodeKind)> {
    vec![
        ("Events", "Event BeginPlay", BlueprintNodeKind::EventBeginPlay),
        ("Events", "Event Tick", BlueprintNodeKind::EventTick),
        ("Events", "Event Input Key (Press)", BlueprintNodeKind::EventInputKey { key: "E".into() }),
        ("Events", "Event On Overlap (Trigger)", BlueprintNodeKind::EventOnOverlap { tag_filter: "Player".into() }),
        ("Events", "Event Timer (Looping)", BlueprintNodeKind::EventTimer { timer_name: "SpawnTimer".into(), interval: 2.0 }),
        ("Events", "Event On Engine Hook", BlueprintNodeKind::EventOnHook { hook_name: "physics.impact".into() }),
        ("Events", "Add Custom Event", BlueprintNodeKind::EventCustom { event_name: "MyCustomEvent".into() }),
        ("Events", "Call Custom Event", BlueprintNodeKind::CallCustomEvent { event_name: "MyCustomEvent".into() }),
        ("Flow Control", "Branch (If / Else)", BlueprintNodeKind::Branch),
        ("Flow Control", "Sequence (Then 0/1/2)", BlueprintNodeKind::Sequence { count: 3 }),
        ("Flow Control", "For Loop", BlueprintNodeKind::ForLoop { start: 0, end: 5 }),
        ("Flow Control", "While Loop", BlueprintNodeKind::WhileLoop { max_iterations: 32 }),
        ("Flow Control", "FlipFlop (A / B)", BlueprintNodeKind::FlipFlop),
        ("Flow Control", "Do Once", BlueprintNodeKind::DoOnce),
        ("Flow Control", "Gate (Open / Close / Toggle)", BlueprintNodeKind::Gate { start_open: true }),
        ("Flow Control", "Switch on Int", BlueprintNodeKind::SwitchOnInt),
        ("Flow Control", "Switch on String", BlueprintNodeKind::SwitchOnString { case_a: "Idle".into(), case_b: "Attack".into() }),
        ("Flow Control", "Select (Ternary A / B)", BlueprintNodeKind::Select),
        ("Flow Control", "Delay (Seconds)", BlueprintNodeKind::Delay { seconds: 1.0 }),
        ("Variables & Data", "Const Float", BlueprintNodeKind::ConstFloat(1.0)),
        ("Variables & Data", "Const Integer", BlueprintNodeKind::ConstInt(1)),
        ("Variables & Data", "Const Boolean", BlueprintNodeKind::ConstBool(true)),
        ("Variables & Data", "Const String", BlueprintNodeKind::ConstString("Text".into())),
        ("Variables & Data", "Const Vector3", BlueprintNodeKind::ConstVec3([0.0, 1.0, 0.0])),
        ("Variables & Data", "Increment Variable (+=)", BlueprintNodeKind::IncrementVar { name: "Score".into(), delta: 1.0 }),
        ("Arrays", "Array Add / Push", BlueprintNodeKind::ArrayPush { array_var: "Inventory".into() }),
        ("Arrays", "Array Get (Index)", BlueprintNodeKind::ArrayGet { array_var: "Inventory".into() }),
        ("Arrays", "Array Length", BlueprintNodeKind::ArrayLength { array_var: "Inventory".into() }),
        ("Arrays", "Array Clear", BlueprintNodeKind::ArrayClear { array_var: "Inventory".into() }),
        ("Math", "Add (A + B)", BlueprintNodeKind::MathAdd),
        ("Math", "Subtract (A - B)", BlueprintNodeKind::MathSub),
        ("Math", "Multiply (A * B)", BlueprintNodeKind::MathMul),
        ("Math", "Divide (A / B)", BlueprintNodeKind::MathDiv),
        ("Math", "Modulo (A % B)", BlueprintNodeKind::MathMod),
        ("Math", "Abs |A|", BlueprintNodeKind::MathAbs),
        ("Math", "Sin (Radians)", BlueprintNodeKind::MathSin),
        ("Math", "Cos (Radians)", BlueprintNodeKind::MathCos),
        ("Math", "Power (A ^ B)", BlueprintNodeKind::MathPow),
        ("Math", "Min (A, B)", BlueprintNodeKind::MathMin),
        ("Math", "Max (A, B)", BlueprintNodeKind::MathMax),
        ("Math", "Lerp (Float)", BlueprintNodeKind::MathLerp),
        ("Math", "Clamp (Float)", BlueprintNodeKind::MathClamp { min: 0.0, max: 100.0 }),
        ("Math", "Random Float in Range", BlueprintNodeKind::RandomFloat { min: 0.0, max: 1.0 }),
        ("Math", "Random Int in Range", BlueprintNodeKind::RandomInt { min: 1, max: 10 }),
        ("Logic & Compare", "Greater (A > B)", BlueprintNodeKind::CompareGreater),
        ("Logic & Compare", "Less (A < B)", BlueprintNodeKind::CompareLess),
        ("Logic & Compare", "Greater or Equal (A >= B)", BlueprintNodeKind::CompareGreaterEq),
        ("Logic & Compare", "Less or Equal (A <= B)", BlueprintNodeKind::CompareLessEq),
        ("Logic & Compare", "Equal (A == B)", BlueprintNodeKind::CompareEqual),
        ("Logic & Compare", "Not Equal (A != B)", BlueprintNodeKind::CompareNotEqual),
        ("Logic & Compare", "AND Boolean", BlueprintNodeKind::LogicAnd),
        ("Logic & Compare", "OR Boolean", BlueprintNodeKind::LogicOr),
        ("Logic & Compare", "XOR Boolean", BlueprintNodeKind::LogicXor),
        ("Logic & Compare", "NOT Boolean", BlueprintNodeKind::LogicNot),
        ("Vector3", "Make Vector (X, Y, Z)", BlueprintNodeKind::MakeVec3),
        ("Vector3", "Break Vector (X, Y, Z)", BlueprintNodeKind::BreakVec3),
        ("Vector3", "Vector + Vector", BlueprintNodeKind::Vec3Add),
        ("Vector3", "Vector - Vector", BlueprintNodeKind::Vec3Sub),
        ("Vector3", "Vector * Float", BlueprintNodeKind::Vec3Scale),
        ("Vector3", "Normalize Vector", BlueprintNodeKind::Vec3Normalize),
        ("Vector3", "Vector Distance", BlueprintNodeKind::Vec3Distance),
        ("Vector3", "Vector Lerp", BlueprintNodeKind::Vec3Lerp),
        ("String", "Append String (A + B)", BlueprintNodeKind::StringAppend),
        ("String", "String Contains", BlueprintNodeKind::StringContains),
        ("String", "To String (Convert)", BlueprintNodeKind::ToString),
        ("Actor & World", "Print String / Log", BlueprintNodeKind::PrintLog { message: "Hello UE5 Blueprint!".into() }),
        ("Actor & World", "Spawn Actor", BlueprintNodeKind::SpawnEntity { name: "BP_Spawned".into(), mesh: "cube".into(), material: "metal".into(), position: [0.0, 2.0, 2.0] }),
        ("Actor & World", "Spawn Prefab", BlueprintNodeKind::SpawnPrefab { prefab_name: "Crate".into(), position: [0.0, 1.0, 0.0] }),
        ("Actor & World", "Destroy Actor", BlueprintNodeKind::DestroyEntity { entity_name: "BP_Spawned".into() }),
        ("Actor & World", "Get Actor Location", BlueprintNodeKind::GetActorLocation { entity_name: "Remy_Player".into() }),
        ("Actor & World", "Get Distance Between Actors", BlueprintNodeKind::GetDistance { entity_a: "Remy_Player".into(), entity_b: "NPC_Guard_01".into() }),
        ("Actor & World", "Add Actor World Offset", BlueprintNodeKind::MoveEntity { entity_name: "BP_Spinning_Obelisk".into(), delta: [0.0, 1.0, 0.0] }),
        ("Actor & World", "Set Actor Location", BlueprintNodeKind::SetEntityPosition { entity_name: "BP_Spinning_Obelisk".into(), position: [0.0, 1.5, 0.0] }),
        ("Actor & World", "Rotate Actor Yaw", BlueprintNodeKind::RotateEntityYaw { entity_name: "BP_Spinning_Obelisk".into(), degrees_per_sec: 45.0 }),
        ("Actor & World", "Set Actor Scale 3D", BlueprintNodeKind::SetActorScale { entity_name: "BP_Spinning_Obelisk".into(), scale: [1.5, 1.5, 1.5] }),
        ("Actor & World", "Look At Target Actor", BlueprintNodeKind::LookAtTarget { entity_name: "NPC_Guard_01".into(), target_name: "Remy_Player".into() }),
        ("Actor & World", "Set Actor Material", BlueprintNodeKind::SetEntityMaterial { entity_name: "BP_Spinning_Obelisk".into(), material: "gold".into() }),
        ("Actor & World", "Set Actor Visibility", BlueprintNodeKind::SetEntityActive { entity_name: "BP_Spinning_Obelisk".into(), active: true }),
        ("Gameplay & Combat", "Apply Damage", BlueprintNodeKind::ApplyDamage { target_name: "NPC_Guard_01".into(), amount: 25.0 }),
        ("Gameplay & Combat", "Camera Shake", BlueprintNodeKind::CameraShake { intensity: 0.3 }),
        ("Gameplay & Combat", "Notify Quest Objective", BlueprintNodeKind::NotifyQuestEvent { event_key: "enemy_defeated".into(), amount: 1 }),
        ("Physics & AI", "Add Physics Impulse", BlueprintNodeKind::AddPhysicsImpulse { entity_name: "BP_Spawned".into(), impulse: [0.0, 8.0, 0.0] }),
        ("Physics & AI", "Play Character Animation", BlueprintNodeKind::PlayAnimation { entity_name: "Remy_Player".into(), state_name: "Walk".into() }),
        ("Physics & AI", "Line Trace By Channel (Raycast)", BlueprintNodeKind::LineTraceByChannel {
            origin_entity: "Remy_Player".into(),
            distance: 35.0,
            out_hit_actor_var: "LastHitActor".into(),
            out_hit_distance_var: "LastHitDistance".into(),
            log_hit: true,
        }),
        ("Physics & AI", "AI Move To Location", BlueprintNodeKind::MoveNpcTo { entity_name: "NPC_Guard_01".into(), destination: [0.0, 0.0, 0.0] }),
        ("UI & Audio", "Set HUD Widget Text", BlueprintNodeKind::SetHudText { widget_name: "TitleText".into(), text: "Objective Updated!".into() }),
        ("UI & Audio", "Play Sound (Surface)", BlueprintNodeKind::PlaySoundSurface { surface: "glass".into() }),
        ("Level & Save", "Open Level", BlueprintNodeKind::OpenLevel { level_name: "Level_02".into() }),
        ("Level & Save", "Save Game Slot", BlueprintNodeKind::SaveGameSlot { slot_name: "slot1".into() }),
        ("Level & Save", "Load Game Slot", BlueprintNodeKind::LoadGameSlot { slot_name: "slot1".into() }),
        ("Level & Save", "Set Persistence Flag", BlueprintNodeKind::SetPersistenceFlag { key: "door_unlocked".into(), value: json!(true) }),
        ("Hooks", "Fire Engine Hook", BlueprintNodeKind::FireHook { hook_name: "custom.event".into(), payload: json!({}) }),
    ]
}
