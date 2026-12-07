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
        | BlueprintNodeKind::MoveNpcTo { .. }
        | BlueprintNodeKind::TriggerFracture { .. } => Color32::from_rgb(142, 78, 32),
        BlueprintNodeKind::RustOptionSome
        | BlueprintNodeKind::RustOptionNone
        | BlueprintNodeKind::RustOptionIsSome
        | BlueprintNodeKind::RustOptionUnwrapOr
        | BlueprintNodeKind::RustResultOk
        | BlueprintNodeKind::RustResultErr
        | BlueprintNodeKind::RustResultIsOk
        | BlueprintNodeKind::RustTryPropagate => Color32::from_rgb(186, 82, 42),
        BlueprintNodeKind::RustMakeStruct { .. }
        | BlueprintNodeKind::RustBreakStruct { .. }
        | BlueprintNodeKind::RustMakeEnum { .. }
        | BlueprintNodeKind::RustMatchEnum { .. }
        | BlueprintNodeKind::RustMakeTuple
        | BlueprintNodeKind::RustBreakTuple => Color32::from_rgb(28, 138, 102),
        BlueprintNodeKind::RustBorrowRef { .. }
        | BlueprintNodeKind::RustBorrowMut { .. }
        | BlueprintNodeKind::RustCloneValue
        | BlueprintNodeKind::RustMoveValue { .. }
        | BlueprintNodeKind::RustCallTraitMethod { .. }
        | BlueprintNodeKind::RustImplementsTrait { .. }
        | BlueprintNodeKind::RustGenericCast { .. } => Color32::from_rgb(168, 128, 34),
        BlueprintNodeKind::RustForEach { .. }
        | BlueprintNodeKind::RustVecPop { .. }
        | BlueprintNodeKind::RustVecRemove { .. }
        | BlueprintNodeKind::RustVecContains { .. }
        | BlueprintNodeKind::RustVecFilterGt { .. }
        | BlueprintNodeKind::RustVecMapScale { .. }
        | BlueprintNodeKind::RustMapInsert { .. }
        | BlueprintNodeKind::RustMapGet { .. }
        | BlueprintNodeKind::RustMapRemove { .. }
        | BlueprintNodeKind::RustMapContainsKey { .. }
        | BlueprintNodeKind::RustMapLen { .. } => Color32::from_rgb(112, 68, 186),
        BlueprintNodeKind::BitAnd
        | BlueprintNodeKind::BitOr
        | BlueprintNodeKind::BitXor
        | BlueprintNodeKind::BitNot
        | BlueprintNodeKind::BitShl
        | BlueprintNodeKind::BitShr
        | BlueprintNodeKind::MathSqrt
        | BlueprintNodeKind::MathFloor
        | BlueprintNodeKind::MathCeil
        | BlueprintNodeKind::MathRound
        | BlueprintNodeKind::MathTan
        | BlueprintNodeKind::MathAtan2
        | BlueprintNodeKind::MathSignum
        | BlueprintNodeKind::MathDegToRad
        | BlueprintNodeKind::MathRadToDeg
        | BlueprintNodeKind::MathSmoothStep
        | BlueprintNodeKind::Vec3Dot
        | BlueprintNodeKind::Vec3Cross
        | BlueprintNodeKind::Vec3Length
        | BlueprintNodeKind::Vec3Reflect
        | BlueprintNodeKind::Vec3Project
        | BlueprintNodeKind::QuatFromEuler
        | BlueprintNodeKind::QuatMultiply
        | BlueprintNodeKind::QuatSlerp
        | BlueprintNodeKind::QuatRotateVec3 => Color32::from_rgb(56, 128, 52),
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
        // === FULL RUST LANGUAGE PALETTE ===
        ("Rust | Option & Result", "Some(T) — Wrap Option", BlueprintNodeKind::RustOptionSome),
        ("Rust | Option & Result", "None — Empty Option", BlueprintNodeKind::RustOptionNone),
        ("Rust | Option & Result", "Option::is_some", BlueprintNodeKind::RustOptionIsSome),
        ("Rust | Option & Result", "Option::unwrap_or", BlueprintNodeKind::RustOptionUnwrapOr),
        ("Rust | Option & Result", "Ok(T) — Wrap Result", BlueprintNodeKind::RustResultOk),
        ("Rust | Option & Result", "Err(E) — Error Result", BlueprintNodeKind::RustResultErr),
        ("Rust | Option & Result", "Result::is_ok", BlueprintNodeKind::RustResultIsOk),
        ("Rust | Option & Result", "Try (?) Propagate Option / Result", BlueprintNodeKind::RustTryPropagate),
        ("Rust | Struct, Enum & Match", "Make Struct", BlueprintNodeKind::RustMakeStruct { struct_name: "ItemData".into(), field_a: "id".into(), field_b: "value".into() }),
        ("Rust | Struct, Enum & Match", "Break Struct (Get Field)", BlueprintNodeKind::RustBreakStruct { struct_name: "ItemData".into(), field: "value".into() }),
        ("Rust | Struct, Enum & Match", "Make Enum Variant", BlueprintNodeKind::RustMakeEnum { enum_name: "DamageType".into(), variant: "Physical".into() }),
        ("Rust | Struct, Enum & Match", "Match Enum (Exhaustive)", BlueprintNodeKind::RustMatchEnum { enum_name: "DamageType".into(), arm_a: "Physical".into(), arm_b: "Fire".into(), arm_c: "Poison".into() }),
        ("Rust | Struct, Enum & Match", "Make Tuple (A, B)", BlueprintNodeKind::RustMakeTuple),
        ("Rust | Struct, Enum & Match", "Break Tuple (0, 1)", BlueprintNodeKind::RustBreakTuple),
        ("Rust | Ownership & Borrowing", "Borrow Immutable (&T)", BlueprintNodeKind::RustBorrowRef { var_name: "Score".into() }),
        ("Rust | Ownership & Borrowing", "Borrow Mutable (&mut T)", BlueprintNodeKind::RustBorrowMut { var_name: "Score".into() }),
        ("Rust | Ownership & Borrowing", "Clone Value (.clone())", BlueprintNodeKind::RustCloneValue),
        ("Rust | Ownership & Borrowing", "Move Ownership (from -> to)", BlueprintNodeKind::RustMoveValue { from_var: "TempItem".into(), to_var: "EquippedItem".into() }),
        ("Rust | Traits & Generics", "Call Trait / Interface Method", BlueprintNodeKind::RustCallTraitMethod { trait_name: "IDamageable".into(), method_name: "apply_damage".into() }),
        ("Rust | Traits & Generics", "Implements Trait (where T: Trait)", BlueprintNodeKind::RustImplementsTrait { trait_name: "IDamageable".into() }),
        ("Rust | Traits & Generics", "Generic Cast (as / TryInto<T>)", BlueprintNodeKind::RustGenericCast { target_type: "f32".into() }),
        ("Rust | Iterators & Vec", "For Each (iter())", BlueprintNodeKind::RustForEach { array_var: "Inventory".into() }),
        ("Rust | Iterators & Vec", "Vec::pop", BlueprintNodeKind::RustVecPop { array_var: "Inventory".into() }),
        ("Rust | Iterators & Vec", "Vec::remove (Index)", BlueprintNodeKind::RustVecRemove { array_var: "Inventory".into() }),
        ("Rust | Iterators & Vec", "Vec::contains", BlueprintNodeKind::RustVecContains { array_var: "Inventory".into() }),
        ("Rust | Iterators & Vec", "Iter::filter (> threshold)", BlueprintNodeKind::RustVecFilterGt { array_var: "Values".into(), threshold: 0.0 }),
        ("Rust | Iterators & Vec", "Iter::map (* factor)", BlueprintNodeKind::RustVecMapScale { array_var: "Values".into(), factor: 2.0 }),
        ("Rust | Iterators & Vec", "Loop Break", BlueprintNodeKind::RustLoopBreak),
        ("Rust | Iterators & Vec", "Loop Continue", BlueprintNodeKind::RustLoopContinue),
        ("Rust | HashMap", "HashMap::insert", BlueprintNodeKind::RustMapInsert { map_var: "StatsMap".into() }),
        ("Rust | HashMap", "HashMap::get -> Option<V>", BlueprintNodeKind::RustMapGet { map_var: "StatsMap".into() }),
        ("Rust | HashMap", "HashMap::remove", BlueprintNodeKind::RustMapRemove { map_var: "StatsMap".into() }),
        ("Rust | HashMap", "HashMap::contains_key", BlueprintNodeKind::RustMapContainsKey { map_var: "StatsMap".into() }),
        ("Rust | HashMap", "HashMap::len", BlueprintNodeKind::RustMapLen { map_var: "StatsMap".into() }),
        ("Rust | Bitwise & Math+", "Bitwise AND (A & B)", BlueprintNodeKind::BitAnd),
        ("Rust | Bitwise & Math+", "Bitwise OR (A | B)", BlueprintNodeKind::BitOr),
        ("Rust | Bitwise & Math+", "Bitwise XOR (A ^ B)", BlueprintNodeKind::BitXor),
        ("Rust | Bitwise & Math+", "Bitwise NOT (!A)", BlueprintNodeKind::BitNot),
        ("Rust | Bitwise & Math+", "Shift Left (A << B)", BlueprintNodeKind::BitShl),
        ("Rust | Bitwise & Math+", "Shift Right (A >> B)", BlueprintNodeKind::BitShr),
        ("Rust | Bitwise & Math+", "Sqrt (√A)", BlueprintNodeKind::MathSqrt),
        ("Rust | Bitwise & Math+", "Floor", BlueprintNodeKind::MathFloor),
        ("Rust | Bitwise & Math+", "Ceil", BlueprintNodeKind::MathCeil),
        ("Rust | Bitwise & Math+", "Round", BlueprintNodeKind::MathRound),
        ("Rust | Bitwise & Math+", "Tan (Radians)", BlueprintNodeKind::MathTan),
        ("Rust | Bitwise & Math+", "Atan2 (Y, X)", BlueprintNodeKind::MathAtan2),
        ("Rust | Bitwise & Math+", "Signum", BlueprintNodeKind::MathSignum),
        ("Rust | Bitwise & Math+", "Degrees -> Radians", BlueprintNodeKind::MathDegToRad),
        ("Rust | Bitwise & Math+", "Radians -> Degrees", BlueprintNodeKind::MathRadToDeg),
        ("Rust | Bitwise & Math+", "SmoothStep", BlueprintNodeKind::MathSmoothStep),
        ("Rust | Vector3 & Quat", "Vec3 Dot Product", BlueprintNodeKind::Vec3Dot),
        ("Rust | Vector3 & Quat", "Vec3 Cross Product", BlueprintNodeKind::Vec3Cross),
        ("Rust | Vector3 & Quat", "Vec3 Length", BlueprintNodeKind::Vec3Length),
        ("Rust | Vector3 & Quat", "Vec3 Reflect", BlueprintNodeKind::Vec3Reflect),
        ("Rust | Vector3 & Quat", "Vec3 Project", BlueprintNodeKind::Vec3Project),
        ("Rust | Vector3 & Quat", "Quat::from_euler", BlueprintNodeKind::QuatFromEuler),
        ("Rust | Vector3 & Quat", "Quat Multiply (Q1 * Q2)", BlueprintNodeKind::QuatMultiply),
        ("Rust | Vector3 & Quat", "Quat Slerp", BlueprintNodeKind::QuatSlerp),
        ("Rust | Vector3 & Quat", "Quat Rotate Vec3", BlueprintNodeKind::QuatRotateVec3),
        ("Rust | String+", "String::len", BlueprintNodeKind::StringLen),
        ("Rust | String+", "String::split", BlueprintNodeKind::StringSplit { delimiter: ",".into() }),
        ("Rust | String+", "String::replace", BlueprintNodeKind::StringReplace { from: "old".into(), to: "new".into() }),
        ("Rust | String+", "String::to_lowercase", BlueprintNodeKind::StringToLower),
        ("Rust | String+", "String::to_uppercase", BlueprintNodeKind::StringToUpper),
        ("Rust | String+", "String::trim", BlueprintNodeKind::StringTrim),
        ("Rust | String+", "format!(\"{}\", arg)", BlueprintNodeKind::StringFormat),
        ("Engine | Camera & Cinematic", "Set Camera FOV", BlueprintNodeKind::SetCameraFov { fov_deg: 65.0 }),
        ("Engine | Camera & Cinematic", "Blend To Virtual Camera", BlueprintNodeKind::BlendToVirtualCamera { camera_name: "Cam_Boss".into(), blend_s: 0.75 }),
        ("Engine | Camera & Cinematic", "Play Cinematic Sequence", BlueprintNodeKind::PlayCinematicSequence { sequence_name: "IntroCutscene".into() }),
        ("Engine | Weather & Materials", "Set Weather Preset", BlueprintNodeKind::SetWeatherPreset { preset: "Thunderstorm".into() }),
        ("Engine | Weather & Materials", "Set Time of Day (Hour)", BlueprintNodeKind::SetTimeOfDay { hour: 18.5 }),
        ("Engine | Weather & Materials", "Sample 3D Wind Field", BlueprintNodeKind::SampleWindAt),
        ("Engine | Weather & Materials", "Set Surface Wetness", BlueprintNodeKind::SetSurfaceWetness { entity_name: "Road_01".into(), wetness: 0.9 }),
        ("Engine | Audio & Destruction", "Play Spatial 3D Sound", BlueprintNodeKind::PlaySpatialSound { cue_id: "SFX_Impact_Metal".into() }),
        ("Engine | Audio & Destruction", "Set Acoustic Portal Openness", BlueprintNodeKind::SetAcousticPortal { portal_name: "WindowA".into(), openness: 1.0 }),
        ("Engine | Audio & Destruction", "Trigger Voronoi Fracture", BlueprintNodeKind::TriggerFracture { entity_name: "GlassWindow".into(), energy_j: 250.0 }),
        ("Engine | Niagara VFX", "Niagara Spawn At Location", BlueprintNodeKind::NiagaraSpawnAtLocation { system_name: "NS_Brazier_CinematicFire".into(), location: [0.0, 1.0, 0.0], scale: 1.0, tag: "VFX_01".into() }),
        ("Engine | Niagara VFX", "Niagara Set User Param", BlueprintNodeKind::NiagaraSetUserParam { instance_tag: "VFX_01".into(), param_name: "SpawnRate".into(), value: 120.0 }),
        ("Engine | Niagara VFX", "Niagara Trigger Surface Impact", BlueprintNodeKind::NiagaraTriggerSurfaceImpact { surface: "Metal".into(), location: [0.0, 1.0, 0.0], intensity: 1.0 }),
        ("Engine | Animation Blueprint", "ABP Link Anim Layer", BlueprintNodeKind::AbpLinkAnimLayer { layer_name: "PistolLayer".into(), blend_time: 0.2 }),
        ("Engine | Animation Blueprint", "ABP Play Montage", BlueprintNodeKind::AbpPlayMontage { montage_name: "Reload".into(), slot: "UpperBody".into(), blend_in: 0.15, blend_out: 0.2 }),
        ("Engine | Input & Time", "Get Input Axis", BlueprintNodeKind::GetInputAxis { axis_name: "MoveForward".into() }),
        ("Engine | Input & Time", "Is Key Down", BlueprintNodeKind::IsKeyDown { key: "Space".into() }),
        ("Engine | Input & Time", "Set Time Dilation (Slow-Mo)", BlueprintNodeKind::SetTimeDilation { scale: 0.35 }),
        ("Engine | Input & Time", "Get Delta Time (dt)", BlueprintNodeKind::GetDeltaTime),
        ("Engine | Input & Time", "Get Game Time (s)", BlueprintNodeKind::GetGameTime),
    ]
}
