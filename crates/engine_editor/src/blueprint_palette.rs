//! UE5 Blueprint Pin Colors, Compatibility Rules, Header Colors & Categorized Node Catalog (`blueprint_palette.rs`).

use egui::Color32;
use engine_scripting::{BlueprintNodeKind, PinType};
use serde_json::json;

pub fn pin_color(pt: PinType) -> Color32 {
    match pt {
        PinType::Exec => Color32::WHITE,
        PinType::Bool => Color32::from_rgb(168, 12, 12), // UE5 Red
        PinType::Byte => Color32::from_rgb(0, 114, 98),  // UE5 Dark Teal
        PinType::Int => Color32::from_rgb(30, 212, 165), // UE5 Cyan-Green
        PinType::Int64 => Color32::from_rgb(154, 218, 152), // UE5 Pale Green
        PinType::Float => Color32::from_rgb(56, 210, 42), // UE5 Bright Green
        PinType::Name => Color32::from_rgb(196, 128, 252), // UE5 Lilac
        PinType::String => Color32::from_rgb(245, 0, 208), // UE5 Magenta
        PinType::Text => Color32::from_rgb(232, 118, 156), // UE5 Coral Pink
        PinType::Vec3 => Color32::from_rgb(248, 198, 28), // UE5 Gold
        PinType::Rotator => Color32::from_rgb(142, 168, 252), // UE5 Periwinkle Blue
        PinType::Transform => Color32::from_rgb(245, 118, 20), // UE5 Orange
        PinType::Struct => Color32::from_rgb(24, 96, 210), // UE5 Struct Blue
        PinType::Enum => Color32::from_rgb(0, 142, 110), // UE5 Enum Teal
        PinType::Interface => Color32::from_rgb(56, 206, 224), // UE5 Interface Cyan
        PinType::ObjectRef => Color32::from_rgb(0, 168, 245), // UE5 Object Reference Blue
        PinType::ClassRef => Color32::from_rgb(112, 36, 216), // UE5 Class Reference Purple
        PinType::SoftObjectRef => Color32::from_rgb(122, 232, 245), // UE5 Soft Object Reference Cyan
        PinType::SoftClassRef => Color32::from_rgb(238, 122, 245),  // UE5 Soft Class Reference Pink
        PinType::Delegate => Color32::from_rgb(255, 42, 54), // UE5 Event Delegate Crimson Red
        PinType::Any => Color32::from_rgb(96, 165, 250),
    }
}

pub fn pin_short_badge(pt: PinType) -> &'static str {
    match pt {
        PinType::Bool => "B",
        PinType::Byte => "u8",
        PinType::Int => "I",
        PinType::Int64 => "I64",
        PinType::Float => "F",
        PinType::Name => "Nm",
        PinType::String => "S",
        PinType::Text => "Tx",
        PinType::Vec3 => "V",
        PinType::Rotator => "Rot",
        PinType::Transform => "Tf",
        PinType::Struct => "St",
        PinType::Enum => "En",
        PinType::Interface => "If",
        PinType::ObjectRef => "Obj",
        PinType::ClassRef => "Cls",
        PinType::SoftObjectRef => "SObj",
        PinType::SoftClassRef => "SCls",
        PinType::Exec => "E",
        PinType::Delegate => "Dg",
        PinType::Any => "?",
    }
}

pub fn pins_compatible(a: PinType, b: PinType) -> bool {
    if a == PinType::Exec || b == PinType::Exec {
        return a == PinType::Exec && b == PinType::Exec;
    }
    if a == PinType::Delegate || b == PinType::Delegate {
        return a == PinType::Delegate && b == PinType::Delegate;
    }
    if a == b || a == PinType::Any || b == PinType::Any {
        return true;
    }
    matches!(
        (a, b),
        (
            PinType::Byte | PinType::Int | PinType::Int64 | PinType::Float,
            PinType::Byte | PinType::Int | PinType::Int64 | PinType::Float
        ) | (
            PinType::Name | PinType::String | PinType::Text,
            PinType::Name | PinType::String | PinType::Text
        ) | (
            PinType::ObjectRef | PinType::SoftObjectRef | PinType::String,
            PinType::ObjectRef | PinType::SoftObjectRef | PinType::String
        ) | (
            PinType::ClassRef | PinType::SoftClassRef | PinType::String,
            PinType::ClassRef | PinType::SoftClassRef | PinType::String
        )
    )
}

pub fn node_header_color(kind: &BlueprintNodeKind) -> Color32 {
    match kind {
        BlueprintNodeKind::EventBeginPlay
        | BlueprintNodeKind::EventTick
        | BlueprintNodeKind::EventOnHook { .. }
        | BlueprintNodeKind::EventCustom { .. }
        | BlueprintNodeKind::EventInputKey { .. }
        | BlueprintNodeKind::EventEnhancedInput { .. }
        | BlueprintNodeKind::EventOnOverlap { .. }
        | BlueprintNodeKind::EventTimer { .. }
        | BlueprintNodeKind::EventOnInterfaceMessage { .. } => Color32::from_rgb(168, 36, 36),
        BlueprintNodeKind::SendInterfaceMessage { .. }
        | BlueprintNodeKind::DoesImplementInterface { .. }
        | BlueprintNodeKind::CastToClass { .. } => Color32::from_rgb(24, 138, 152),
        BlueprintNodeKind::GameFindNearestActorByTag { .. }
        | BlueprintNodeKind::GameCheckLineOfSight { .. }
        | BlueprintNodeKind::GameSmoothDampVec3 { .. }
        | BlueprintNodeKind::GameCooldownGate { .. }
        | BlueprintNodeKind::GameWeightedRandom
        | BlueprintNodeKind::GameApplyArmorDamage { .. }
        | BlueprintNodeKind::GamePredictInterceptPos { .. }
        | BlueprintNodeKind::GameHasGameplayTag { .. }
        | BlueprintNodeKind::GasGetAttribute { .. }
        | BlueprintNodeKind::GasSetAttributeBase { .. }
        | BlueprintNodeKind::GasActivateAbility { .. }
        | BlueprintNodeKind::GasApplyEffect { .. }
        | BlueprintNodeKind::GasAddGameplayTag { .. }
        | BlueprintNodeKind::GasRemoveGameplayTag { .. }
        | BlueprintNodeKind::InventoryGiveItem { .. }
        | BlueprintNodeKind::InventoryEquipItem { .. }
        | BlueprintNodeKind::InteractionTrigger { .. }
        | BlueprintNodeKind::FactionGetAttitude { .. } => Color32::from_rgb(192, 102, 34),
        BlueprintNodeKind::FunctionEntry { .. }
        | BlueprintNodeKind::FunctionReturn
        | BlueprintNodeKind::CallFunction { .. } => Color32::from_rgb(42, 92, 165),
        BlueprintNodeKind::MacroEntry { .. }
        | BlueprintNodeKind::MacroOutput
        | BlueprintNodeKind::CallMacro { .. } => Color32::from_rgb(92, 102, 118),
        BlueprintNodeKind::CallDispatcher { .. }
        | BlueprintNodeKind::BindEventToDispatcher { .. }
        | BlueprintNodeKind::UnbindEventFromDispatcher { .. }
        | BlueprintNodeKind::UnbindAllFromDispatcher { .. } => Color32::from_rgb(155, 65, 130),
        BlueprintNodeKind::GetSelf | BlueprintNodeKind::GetComponentRef { .. } => {
            Color32::from_rgb(0, 118, 186)
        }
        BlueprintNodeKind::GetVariable { .. }
        | BlueprintNodeKind::SetVariable { .. }
        | BlueprintNodeKind::IncrementVar { .. }
        | BlueprintNodeKind::ConstFloat(_)
        | BlueprintNodeKind::ConstInt(_)
        | BlueprintNodeKind::ConstBool(_)
        | BlueprintNodeKind::ConstString(_)
        | BlueprintNodeKind::ConstVec3(_)
        | BlueprintNodeKind::ArrayPush { .. }
        | BlueprintNodeKind::ArrayAddUnique { .. }
        | BlueprintNodeKind::ArraySetElem { .. }
        | BlueprintNodeKind::ArrayGet { .. }
        | BlueprintNodeKind::ArrayLength { .. }
        | BlueprintNodeKind::ArrayClear { .. }
        | BlueprintNodeKind::GetTargetProperty { .. }
        | BlueprintNodeKind::SetTargetProperty { .. } => Color32::from_rgb(34, 118, 104),
        BlueprintNodeKind::LevelActorRef { .. } => Color32::from_rgb(24, 108, 178),
        BlueprintNodeKind::IsValid
        | BlueprintNodeKind::DoN { .. }
        | BlueprintNodeKind::MultiGate { .. }
        | BlueprintNodeKind::RetriggerableDelay { .. }
        | BlueprintNodeKind::ForEachLoop { .. } => Color32::from_rgb(104, 112, 126),
        BlueprintNodeKind::IsValidPure
        | BlueprintNodeKind::RandomBool
        | BlueprintNodeKind::RandomBoolWithWeight { .. }
        | BlueprintNodeKind::NearlyEqualFloat { .. }
        | BlueprintNodeKind::InRangeFloat { .. }
        | BlueprintNodeKind::ClampInt { .. }
        | BlueprintNodeKind::ArrayContains { .. }
        | BlueprintNodeKind::ArrayFind { .. }
        | BlueprintNodeKind::ArrayLastIndex { .. }
        | BlueprintNodeKind::GetWorldDeltaSeconds
        | BlueprintNodeKind::GetTimeSeconds
        | BlueprintNodeKind::ActorHasTag { .. }
        | BlueprintNodeKind::IsTimerActiveByHandle { .. }
        | BlueprintNodeKind::IsTimerPausedByHandle { .. }
        | BlueprintNodeKind::TimerExistsByHandle { .. }
        | BlueprintNodeKind::GetTimerElapsedTimeByHandle { .. }
        | BlueprintNodeKind::GetTimerRemainingTimeByHandle { .. }
        | BlueprintNodeKind::HasMappingContext { .. }
        | BlueprintNodeKind::GetInputActionValue { .. }
        | BlueprintNodeKind::GetActiveMappingContexts => Color32::from_rgb(56, 128, 52),
        BlueprintNodeKind::GetPlayerCharacter
        | BlueprintNodeKind::GetPlayerController
        | BlueprintNodeKind::GetGameMode
        | BlueprintNodeKind::GetGameInstance => Color32::from_rgb(38, 134, 92),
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
        | BlueprintNodeKind::ForLoopWithBreak { .. }
        | BlueprintNodeKind::WhileLoop { .. }
        | BlueprintNodeKind::FlipFlop
        | BlueprintNodeKind::DoOnce
        | BlueprintNodeKind::Gate { .. }
        | BlueprintNodeKind::SwitchOnInt
        | BlueprintNodeKind::SwitchOnIntCases { .. }
        | BlueprintNodeKind::SwitchOnString { .. }
        | BlueprintNodeKind::SwitchOnStringList { .. }
        | BlueprintNodeKind::SwitchOnName { .. }
        | BlueprintNodeKind::SwitchOnEnum { .. }
        | BlueprintNodeKind::Delay { .. } => Color32::from_rgb(82, 86, 98),
        BlueprintNodeKind::LineTraceByChannel { .. }
        | BlueprintNodeKind::MultiLineTraceByChannel { .. }
        | BlueprintNodeKind::LineTraceForObjects { .. }
        | BlueprintNodeKind::SphereTraceByChannel { .. }
        | BlueprintNodeKind::MultiSphereTraceByChannel { .. }
        | BlueprintNodeKind::BoxTraceByChannel { .. }
        | BlueprintNodeKind::CapsuleTraceByChannel { .. }
        | BlueprintNodeKind::SphereOverlapActors { .. } => Color32::from_rgb(38, 114, 152),
        BlueprintNodeKind::BreakHitResult
        | BlueprintNodeKind::GetActorForwardVector { .. }
        | BlueprintNodeKind::GetCameraRay { .. } => Color32::from_rgb(38, 134, 88),
        BlueprintNodeKind::ApplyDamage { .. }
        | BlueprintNodeKind::AddPhysicsImpulse { .. }
        | BlueprintNodeKind::PlayAnimation { .. }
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
        | BlueprintNodeKind::RustMapLen { .. }
        | BlueprintNodeKind::MapClear { .. }
        | BlueprintNodeKind::MapKeys { .. }
        | BlueprintNodeKind::MapValues { .. } => Color32::from_rgb(112, 68, 186),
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
        | BlueprintNodeKind::Vec3Mul
        | BlueprintNodeKind::Vec3Div
        | BlueprintNodeKind::Vec3Negate
        | BlueprintNodeKind::Vec3LengthSquared
        | BlueprintNodeKind::Vec3Distance2D
        | BlueprintNodeKind::Vec3ProjectOnTo
        | BlueprintNodeKind::Vec3ClampSize
        | BlueprintNodeKind::Vec3VInterpTo
        | BlueprintNodeKind::Vec3MoveTowards
        | BlueprintNodeKind::Vec3RotateByRotator
        | BlueprintNodeKind::Vec3UnrotateByRotator
        | BlueprintNodeKind::ConstRotator(_)
        | BlueprintNodeKind::MakeRotator
        | BlueprintNodeKind::BreakRotator
        | BlueprintNodeKind::CombineRotators
        | BlueprintNodeKind::DeltaRotator
        | BlueprintNodeKind::InvertRotator
        | BlueprintNodeKind::RotatorLerp
        | BlueprintNodeKind::RInterpTo
        | BlueprintNodeKind::FindLookAtRotation
        | BlueprintNodeKind::GetForwardVector
        | BlueprintNodeKind::GetRightVector
        | BlueprintNodeKind::GetUpVector
        | BlueprintNodeKind::MakeRotFromX
        | BlueprintNodeKind::MakeTransform
        | BlueprintNodeKind::BreakTransform
        | BlueprintNodeKind::ComposeTransforms
        | BlueprintNodeKind::InvertTransform
        | BlueprintNodeKind::TransformLocation
        | BlueprintNodeKind::InverseTransformLocation
        | BlueprintNodeKind::TransformDirection
        | BlueprintNodeKind::InverseTransformDirection
        | BlueprintNodeKind::TransformLerp
        | BlueprintNodeKind::MathFInterpTo
        | BlueprintNodeKind::MathMapRangeClamped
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
        (
            "Events",
            "Event BeginPlay",
            BlueprintNodeKind::EventBeginPlay,
        ),
        ("Events", "Event Tick", BlueprintNodeKind::EventTick),
        (
            "Events",
            "Event Input Key (Press)",
            BlueprintNodeKind::EventInputKey { key: "E".into() },
        ),
        (
            "Events",
            "Event On Overlap (Trigger)",
            BlueprintNodeKind::EventOnOverlap {
                tag_filter: "Player".into(),
            },
        ),
        (
            "Events",
            "Event Timer (Looping)",
            BlueprintNodeKind::EventTimer {
                timer_name: "SpawnTimer".into(),
                interval: 2.0,
            },
        ),
        (
            "Events",
            "Event On Engine Hook",
            BlueprintNodeKind::EventOnHook {
                hook_name: "physics.impact".into(),
            },
        ),
        (
            "Events",
            "Add Custom Event",
            BlueprintNodeKind::EventCustom {
                event_name: "MyCustomEvent".into(),
            },
        ),
        (
            "Events",
            "Call Custom Event",
            BlueprintNodeKind::CallCustomEvent {
                event_name: "MyCustomEvent".into(),
            },
        ),
        (
            "Flow Control",
            "Branch (If / Else)",
            BlueprintNodeKind::Branch,
        ),
        (
            "Flow Control",
            "Sequence (Dynamic Then Pins)",
            BlueprintNodeKind::Sequence { count: 2 },
        ),
        (
            "Flow Control",
            "For Loop",
            BlueprintNodeKind::ForLoop { start: 0, end: 5 },
        ),
        (
            "Flow Control",
            "For Loop with Break",
            BlueprintNodeKind::ForLoopWithBreak { start: 0, end: 5 },
        ),
        (
            "Flow Control",
            "While Loop",
            BlueprintNodeKind::WhileLoop { max_iterations: 32 },
        ),
        (
            "Flow Control",
            "FlipFlop (A / B + Is A)",
            BlueprintNodeKind::FlipFlop,
        ),
        ("Flow Control", "Do Once", BlueprintNodeKind::DoOnce),
        (
            "Flow Control",
            "Gate (Open / Close / Toggle)",
            BlueprintNodeKind::Gate { start_open: true },
        ),
        (
            "Flow Control | Switch",
            "Switch on Int",
            BlueprintNodeKind::SwitchOnIntCases {
                start_index: 0,
                case_count: 4,
                has_default: true,
            },
        ),
        (
            "Flow Control | Switch",
            "Switch on String",
            BlueprintNodeKind::SwitchOnStringList {
                cases: vec!["Idle".into(), "Walk".into(), "Attack".into()],
                case_sensitive: false,
                has_default: true,
            },
        ),
        (
            "Flow Control | Switch",
            "Switch on Name",
            BlueprintNodeKind::SwitchOnName {
                cases: vec!["Default".into(), "Interact".into(), "Alert".into()],
                has_default: true,
            },
        ),
        (
            "Flow Control | Switch",
            "Switch on Enum (AI State)",
            BlueprintNodeKind::SwitchOnEnum {
                enum_name: "EAIState".into(),
                cases: vec![
                    "Idle".into(),
                    "Patrol".into(),
                    "Chase".into(),
                    "Attack".into(),
                ],
                has_default: true,
            },
        ),
        (
            "Flow Control | Switch",
            "Switch on Enum (Weapon Type)",
            BlueprintNodeKind::SwitchOnEnum {
                enum_name: "EWeaponType".into(),
                cases: vec![
                    "Unarmed".into(),
                    "Pistol".into(),
                    "Shotgun".into(),
                    "Knife".into(),
                ],
                has_default: true,
            },
        ),
        (
            "Flow Control | Switch",
            "Switch on Enum (Custom)",
            BlueprintNodeKind::SwitchOnEnum {
                enum_name: "ECustomEnum".into(),
                cases: vec!["StateA".into(), "StateB".into(), "StateC".into()],
                has_default: true,
            },
        ),
        (
            "Flow Control",
            "Select (Ternary A / B)",
            BlueprintNodeKind::Select,
        ),
        (
            "Flow Control",
            "Delay (Seconds)",
            BlueprintNodeKind::Delay { seconds: 1.0 },
        ),
        (
            "Flow Control",
            "Retriggerable Delay",
            BlueprintNodeKind::RetriggerableDelay { seconds: 1.0 },
        ),
        (
            "Flow Control",
            "Do N (Execute N Times)",
            BlueprintNodeKind::DoN { n: 3 },
        ),
        (
            "Flow Control",
            "MultiGate (Sequential Out 0..3)",
            BlueprintNodeKind::MultiGate {
                start_index: 0,
                is_loop: true,
            },
        ),
        (
            "Flow Control",
            "For Each Loop (Array)",
            BlueprintNodeKind::ForEachLoop {
                array_var: "Items".into(),
            },
        ),
        ("Utilities", "Is Valid (Branch)", BlueprintNodeKind::IsValid),
        (
            "Utilities",
            "Is Valid (Pure Bool)",
            BlueprintNodeKind::IsValidPure,
        ),
        (
            "Gameplay Statics",
            "Get Player Character",
            BlueprintNodeKind::GetPlayerCharacter,
        ),
        (
            "Gameplay Statics",
            "Get Player Controller",
            BlueprintNodeKind::GetPlayerController,
        ),
        (
            "Gameplay Statics",
            "Get Game Mode",
            BlueprintNodeKind::GetGameMode,
        ),
        (
            "Gameplay Statics",
            "Get Game Instance",
            BlueprintNodeKind::GetGameInstance,
        ),
        (
            "Gameplay Statics",
            "Get All Actors Of Class",
            BlueprintNodeKind::GetAllActorsOfClass {
                actor_class: "Actor".into(),
                out_array_var: "FoundActors".into(),
            },
        ),
        (
            "Gameplay Statics",
            "Get All Actors With Tag",
            BlueprintNodeKind::GetAllActorsWithTag {
                tag: "Enemy".into(),
                out_array_var: "TaggedActors".into(),
            },
        ),
        (
            "Gameplay Statics",
            "Actor Has Tag",
            BlueprintNodeKind::ActorHasTag {
                entity_name: "Remy_Player".into(),
                tag: "Player".into(),
            },
        ),
        (
            "Gameplay Statics",
            "Add Actor Tag",
            BlueprintNodeKind::AddActorTag {
                entity_name: "Remy_Player".into(),
                tag: "KeyHolder".into(),
            },
        ),
        (
            "Gameplay Statics",
            "Remove Actor Tag",
            BlueprintNodeKind::RemoveActorTag {
                entity_name: "Remy_Player".into(),
                tag: "KeyHolder".into(),
            },
        ),
        (
            "Gameplay Statics",
            "Get World Delta Seconds",
            BlueprintNodeKind::GetWorldDeltaSeconds,
        ),
        (
            "Gameplay Statics",
            "Get Time Seconds",
            BlueprintNodeKind::GetTimeSeconds,
        ),
        (
            "Gameplay Statics",
            "Set Game Paused",
            BlueprintNodeKind::SetGamePaused { paused: true },
        ),
        (
            "Gameplay Statics",
            "Set Global Time Dilation",
            BlueprintNodeKind::SetGlobalTimeDilation { dilation: 1.0 },
        ),
        (
            "Timers",
            "Set Timer by Event",
            BlueprintNodeKind::SetTimerByEvent {
                event_name: "MyTimerEvent".into(),
                time: 1.0,
                looping: false,
                max_once_per_frame: false,
                initial_start_delay: 0.0,
                initial_start_delay_variance: 0.0,
            },
        ),
        (
            "Timers",
            "Set Timer by Function Name",
            BlueprintNodeKind::SetTimerByFunctionName {
                function_name: "MyTimerFunction".into(),
                time: 1.0,
                looping: false,
                max_once_per_frame: false,
                initial_start_delay: 0.0,
                initial_start_delay_variance: 0.0,
            },
        ),
        (
            "Timers",
            "Clear and Invalidate Timer by Handle",
            BlueprintNodeKind::ClearTimer {
                event_name: "MyTimerEvent".into(),
            },
        ),
        (
            "Timers",
            "Pause Timer by Handle",
            BlueprintNodeKind::PauseTimerByHandle {
                event_name: "MyTimerEvent".into(),
            },
        ),
        (
            "Timers",
            "Unpause Timer by Handle",
            BlueprintNodeKind::UnPauseTimerByHandle {
                event_name: "MyTimerEvent".into(),
            },
        ),
        (
            "Timers",
            "Is Timer Active by Handle",
            BlueprintNodeKind::IsTimerActiveByHandle {
                event_name: "MyTimerEvent".into(),
            },
        ),
        (
            "Timers",
            "Is Timer Paused by Handle",
            BlueprintNodeKind::IsTimerPausedByHandle {
                event_name: "MyTimerEvent".into(),
            },
        ),
        (
            "Timers",
            "Does Timer Exist by Handle",
            BlueprintNodeKind::TimerExistsByHandle {
                event_name: "MyTimerEvent".into(),
            },
        ),
        (
            "Timers",
            "Get Timer Elapsed Time by Handle",
            BlueprintNodeKind::GetTimerElapsedTimeByHandle {
                event_name: "MyTimerEvent".into(),
            },
        ),
        (
            "Timers",
            "Get Timer Remaining Time by Handle",
            BlueprintNodeKind::GetTimerRemainingTimeByHandle {
                event_name: "MyTimerEvent".into(),
            },
        ),
        (
            "Timers",
            "Invalidate Timer Handle",
            BlueprintNodeKind::InvalidateTimerHandle,
        ),
        // === UE5 ENHANCED INPUT SYSTEM ===
        (
            "Enhanced Input (UE5)",
            "EnhancedInputAction (Event)",
            BlueprintNodeKind::EventEnhancedInput {
                action_name: "IA_Move".into(),
            },
        ),
        (
            "Enhanced Input (UE5)",
            "Add Mapping Context",
            BlueprintNodeKind::AddMappingContext {
                context_name: "IMC_BaseGameplay".into(),
                priority: 0,
            },
        ),
        (
            "Enhanced Input (UE5)",
            "Remove Mapping Context",
            BlueprintNodeKind::RemoveMappingContext {
                context_name: "IMC_BaseGameplay".into(),
            },
        ),
        (
            "Enhanced Input (UE5)",
            "Clear All Mapping Contexts",
            BlueprintNodeKind::ClearAllMappingContexts,
        ),
        (
            "Enhanced Input (UE5)",
            "Has Mapping Context?",
            BlueprintNodeKind::HasMappingContext {
                context_name: "IMC_BaseGameplay".into(),
            },
        ),
        (
            "Enhanced Input (UE5)",
            "Get Input Action Value",
            BlueprintNodeKind::GetInputActionValue {
                action_name: "IA_Move".into(),
            },
        ),
        (
            "Enhanced Input (UE5)",
            "Rebind Input Action Key (Runtime)",
            BlueprintNodeKind::RebindInputAction {
                context_name: "IMC_BaseGameplay".into(),
                action_name: "IA_Jump".into(),
                mapping_index: 0,
                new_key: "KeyG".into(),
            },
        ),
        (
            "Enhanced Input (UE5)",
            "Inject Input For Action (Virtual/AI)",
            BlueprintNodeKind::InjectInputForAction {
                action_name: "IA_Move".into(),
                value: [0.0, 1.0, 0.0],
            },
        ),
        (
            "Enhanced Input (UE5)",
            "Set Input Action Sensitivity (Runtime)",
            BlueprintNodeKind::SetInputSensitivity {
                action_name: "IA_Look".into(),
                sensitivity: 1.0,
            },
        ),
        (
            "Enhanced Input (UE5)",
            "Set Input Action DeadZone (Runtime)",
            BlueprintNodeKind::SetInputDeadzone {
                action_name: "IA_Move".into(),
                deadzone: 0.15,
            },
        ),
        (
            "Enhanced Input (UE5)",
            "Reset All Input Rebindings",
            BlueprintNodeKind::ResetInputRebindings,
        ),
        (
            "Enhanced Input (UE5)",
            "Get Active Mapping Contexts",
            BlueprintNodeKind::GetActiveMappingContexts,
        ),
        (
            "Variables & Data",
            "Get a reference to self (Self)",
            BlueprintNodeKind::GetSelf,
        ),
        (
            "Variables & Data",
            "Const Float",
            BlueprintNodeKind::ConstFloat(1.0),
        ),
        (
            "Variables & Data",
            "Const Integer",
            BlueprintNodeKind::ConstInt(1),
        ),
        (
            "Variables & Data",
            "Const Boolean",
            BlueprintNodeKind::ConstBool(true),
        ),
        (
            "Variables & Data",
            "Const String",
            BlueprintNodeKind::ConstString("Text".into()),
        ),
        (
            "Variables & Data",
            "Const Vector3",
            BlueprintNodeKind::ConstVec3([0.0, 1.0, 0.0]),
        ),
        (
            "Variables & Data",
            "Increment Variable (+=)",
            BlueprintNodeKind::IncrementVar {
                name: "Score".into(),
                delta: 1.0,
            },
        ),
        (
            "Arrays",
            "Array Add / Push",
            BlueprintNodeKind::ArrayPush {
                array_var: "Inventory".into(),
            },
        ),
        (
            "Arrays",
            "Array Add Unique",
            BlueprintNodeKind::ArrayAddUnique {
                array_var: "Inventory".into(),
            },
        ),
        (
            "Arrays",
            "Array Set Elem",
            BlueprintNodeKind::ArraySetElem {
                array_var: "Inventory".into(),
            },
        ),
        (
            "Arrays",
            "Array Get (Index)",
            BlueprintNodeKind::ArrayGet {
                array_var: "Inventory".into(),
            },
        ),
        (
            "Arrays",
            "Array Length",
            BlueprintNodeKind::ArrayLength {
                array_var: "Inventory".into(),
            },
        ),
        (
            "Arrays",
            "Array Clear",
            BlueprintNodeKind::ArrayClear {
                array_var: "Inventory".into(),
            },
        ),
        (
            "Arrays",
            "Array Contains",
            BlueprintNodeKind::ArrayContains {
                array_var: "Inventory".into(),
            },
        ),
        (
            "Arrays",
            "Array Find (Index)",
            BlueprintNodeKind::ArrayFind {
                array_var: "Inventory".into(),
            },
        ),
        (
            "Arrays",
            "Array Remove Index",
            BlueprintNodeKind::ArrayRemoveIndex {
                array_var: "Inventory".into(),
            },
        ),
        (
            "Arrays",
            "Array Last Index",
            BlueprintNodeKind::ArrayLastIndex {
                array_var: "Inventory".into(),
            },
        ),
        (
            "Maps",
            "Map Add / Insert",
            BlueprintNodeKind::RustMapInsert {
                map_var: "StatsMap".into(),
            },
        ),
        (
            "Maps",
            "Map Find / Get",
            BlueprintNodeKind::RustMapGet {
                map_var: "StatsMap".into(),
            },
        ),
        (
            "Maps",
            "Map Remove",
            BlueprintNodeKind::RustMapRemove {
                map_var: "StatsMap".into(),
            },
        ),
        (
            "Maps",
            "Map Contains Key",
            BlueprintNodeKind::RustMapContainsKey {
                map_var: "StatsMap".into(),
            },
        ),
        (
            "Maps",
            "Map Length",
            BlueprintNodeKind::RustMapLen {
                map_var: "StatsMap".into(),
            },
        ),
        (
            "Maps",
            "Map Keys",
            BlueprintNodeKind::MapKeys {
                map_var: "StatsMap".into(),
            },
        ),
        (
            "Maps",
            "Map Values",
            BlueprintNodeKind::MapValues {
                map_var: "StatsMap".into(),
            },
        ),
        (
            "Maps",
            "Map Clear",
            BlueprintNodeKind::MapClear {
                map_var: "StatsMap".into(),
            },
        ),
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
        (
            "Math",
            "FInterp To (Smooth Float)",
            BlueprintNodeKind::MathFInterpTo,
        ),
        (
            "Math",
            "Map Range Clamped",
            BlueprintNodeKind::MathMapRangeClamped,
        ),
        (
            "Math",
            "Clamp (Float)",
            BlueprintNodeKind::MathClamp {
                min: 0.0,
                max: 100.0,
            },
        ),
        (
            "Math",
            "Random Float in Range",
            BlueprintNodeKind::RandomFloat { min: 0.0, max: 1.0 },
        ),
        (
            "Math",
            "Random Int in Range",
            BlueprintNodeKind::RandomInt { min: 1, max: 10 },
        ),
        ("Math", "Random Bool (50/50)", BlueprintNodeKind::RandomBool),
        (
            "Math",
            "Random Bool with Weight",
            BlueprintNodeKind::RandomBoolWithWeight { weight: 0.5 },
        ),
        (
            "Math",
            "Nearly Equal (Float)",
            BlueprintNodeKind::NearlyEqualFloat { tolerance: 0.001 },
        ),
        (
            "Math",
            "In Range (Float)",
            BlueprintNodeKind::InRangeFloat {
                min: 0.0,
                max: 1.0,
                inclusive: true,
            },
        ),
        (
            "Math",
            "Clamp (Integer)",
            BlueprintNodeKind::ClampInt { min: 0, max: 100 },
        ),
        (
            "Logic & Compare",
            "Greater (A > B)",
            BlueprintNodeKind::CompareGreater,
        ),
        (
            "Logic & Compare",
            "Less (A < B)",
            BlueprintNodeKind::CompareLess,
        ),
        (
            "Logic & Compare",
            "Greater or Equal (A >= B)",
            BlueprintNodeKind::CompareGreaterEq,
        ),
        (
            "Logic & Compare",
            "Less or Equal (A <= B)",
            BlueprintNodeKind::CompareLessEq,
        ),
        (
            "Logic & Compare",
            "Equal (A == B)",
            BlueprintNodeKind::CompareEqual,
        ),
        (
            "Logic & Compare",
            "Not Equal (A != B)",
            BlueprintNodeKind::CompareNotEqual,
        ),
        (
            "Logic & Compare",
            "AND Boolean",
            BlueprintNodeKind::LogicAnd,
        ),
        ("Logic & Compare", "OR Boolean", BlueprintNodeKind::LogicOr),
        (
            "Logic & Compare",
            "XOR Boolean",
            BlueprintNodeKind::LogicXor,
        ),
        (
            "Logic & Compare",
            "NOT Boolean",
            BlueprintNodeKind::LogicNot,
        ),
        (
            "Vector3",
            "Make Vector (X, Y, Z)",
            BlueprintNodeKind::MakeVec3,
        ),
        (
            "Vector3",
            "Break Vector (X, Y, Z)",
            BlueprintNodeKind::BreakVec3,
        ),
        ("Vector3", "Vector + Vector", BlueprintNodeKind::Vec3Add),
        ("Vector3", "Vector - Vector", BlueprintNodeKind::Vec3Sub),
        ("Vector3", "Vector * Vector", BlueprintNodeKind::Vec3Mul),
        ("Vector3", "Vector / Vector", BlueprintNodeKind::Vec3Div),
        ("Vector3", "Vector * Float", BlueprintNodeKind::Vec3Scale),
        (
            "Vector3",
            "Negate Vector (-V)",
            BlueprintNodeKind::Vec3Negate,
        ),
        (
            "Vector3",
            "Normalize Vector",
            BlueprintNodeKind::Vec3Normalize,
        ),
        ("Vector3", "Vector Length", BlueprintNodeKind::Vec3Length),
        (
            "Vector3",
            "Vector Length Squared",
            BlueprintNodeKind::Vec3LengthSquared,
        ),
        ("Vector3", "Dot Product (A · B)", BlueprintNodeKind::Vec3Dot),
        (
            "Vector3",
            "Cross Product (A × B)",
            BlueprintNodeKind::Vec3Cross,
        ),
        (
            "Vector3",
            "Vector Distance",
            BlueprintNodeKind::Vec3Distance,
        ),
        (
            "Vector3",
            "Vector Distance 2D (XZ)",
            BlueprintNodeKind::Vec3Distance2D,
        ),
        ("Vector3", "Vector Reflect", BlueprintNodeKind::Vec3Reflect),
        (
            "Vector3",
            "Project Vector On To",
            BlueprintNodeKind::Vec3ProjectOnTo,
        ),
        (
            "Vector3",
            "Clamp Vector Size",
            BlueprintNodeKind::Vec3ClampSize,
        ),
        ("Vector3", "Vector Lerp", BlueprintNodeKind::Vec3Lerp),
        (
            "Vector3",
            "VInterp To (Smooth Vector)",
            BlueprintNodeKind::Vec3VInterpTo,
        ),
        (
            "Vector3",
            "Move Towards Vector",
            BlueprintNodeKind::Vec3MoveTowards,
        ),
        (
            "Vector3",
            "Rotate Vector by Rotator",
            BlueprintNodeKind::Vec3RotateByRotator,
        ),
        (
            "Vector3",
            "Unrotate Vector by Rotator",
            BlueprintNodeKind::Vec3UnrotateByRotator,
        ),
        // === ROTATOR (UE5 ROTATION MATH) ===
        (
            "Rotator",
            "Const Rotator (Roll, Pitch, Yaw)",
            BlueprintNodeKind::ConstRotator([0.0, 0.0, 0.0]),
        ),
        (
            "Rotator",
            "Make Rotator (Roll, Pitch, Yaw)",
            BlueprintNodeKind::MakeRotator,
        ),
        (
            "Rotator",
            "Break Rotator (Roll, Pitch, Yaw)",
            BlueprintNodeKind::BreakRotator,
        ),
        (
            "Rotator",
            "Combine Rotators (A + B)",
            BlueprintNodeKind::CombineRotators,
        ),
        (
            "Rotator",
            "Delta (Rotator)",
            BlueprintNodeKind::DeltaRotator,
        ),
        (
            "Rotator",
            "Invert Rotator",
            BlueprintNodeKind::InvertRotator,
        ),
        (
            "Rotator",
            "Lerp (Rotator / Slerp)",
            BlueprintNodeKind::RotatorLerp,
        ),
        (
            "Rotator",
            "RInterp To (Smooth Rotator)",
            BlueprintNodeKind::RInterpTo,
        ),
        (
            "Rotator",
            "Find Look At Rotation",
            BlueprintNodeKind::FindLookAtRotation,
        ),
        (
            "Rotator",
            "Get Forward Vector (from Rotator)",
            BlueprintNodeKind::GetForwardVector,
        ),
        (
            "Rotator",
            "Get Right Vector (from Rotator)",
            BlueprintNodeKind::GetRightVector,
        ),
        (
            "Rotator",
            "Get Up Vector (from Rotator)",
            BlueprintNodeKind::GetUpVector,
        ),
        (
            "Rotator",
            "Make Rot from X (Forward Dir)",
            BlueprintNodeKind::MakeRotFromX,
        ),
        // === TRANSFORM (UE5 LOCATION + ROTATION + SCALE) ===
        (
            "Transform",
            "Make Transform",
            BlueprintNodeKind::MakeTransform,
        ),
        (
            "Transform",
            "Break Transform",
            BlueprintNodeKind::BreakTransform,
        ),
        (
            "Transform",
            "Compose Transforms (A * B)",
            BlueprintNodeKind::ComposeTransforms,
        ),
        (
            "Transform",
            "Invert Transform",
            BlueprintNodeKind::InvertTransform,
        ),
        (
            "Transform",
            "Transform Location (Local -> World)",
            BlueprintNodeKind::TransformLocation,
        ),
        (
            "Transform",
            "Inverse Transform Location (World -> Local)",
            BlueprintNodeKind::InverseTransformLocation,
        ),
        (
            "Transform",
            "Transform Direction (Local -> World)",
            BlueprintNodeKind::TransformDirection,
        ),
        (
            "Transform",
            "Inverse Transform Direction (World -> Local)",
            BlueprintNodeKind::InverseTransformDirection,
        ),
        (
            "Transform",
            "Lerp (Transform)",
            BlueprintNodeKind::TransformLerp,
        ),
        (
            "String",
            "Append String (A + B)",
            BlueprintNodeKind::StringAppend,
        ),
        (
            "String",
            "String Contains",
            BlueprintNodeKind::StringContains,
        ),
        ("String", "To String (Convert)", BlueprintNodeKind::ToString),
        (
            "Actor & World",
            "Print String / Log",
            BlueprintNodeKind::PrintLog {
                message: "Hello UE5 Blueprint!".into(),
            },
        ),
        (
            "Actor & World",
            "Spawn Actor",
            BlueprintNodeKind::SpawnEntity {
                name: "BP_Spawned".into(),
                mesh: "cube".into(),
                material: "metal".into(),
                position: [0.0, 2.0, 2.0],
            },
        ),
        (
            "Actor & World",
            "Spawn Prefab",
            BlueprintNodeKind::SpawnPrefab {
                prefab_name: "Crate".into(),
                position: [0.0, 1.0, 0.0],
            },
        ),
        (
            "Actor & World",
            "Destroy Actor",
            BlueprintNodeKind::DestroyEntity {
                entity_name: "BP_Spawned".into(),
            },
        ),
        (
            "Actor & World",
            "Get Actor Location",
            BlueprintNodeKind::GetActorLocation {
                entity_name: "Remy_Player".into(),
            },
        ),
        (
            "Actor & World",
            "Get Actor Rotation",
            BlueprintNodeKind::GetActorRotation {
                entity_name: "Remy_Player".into(),
            },
        ),
        (
            "Actor & World",
            "Set Actor Rotation",
            BlueprintNodeKind::SetActorRotation {
                entity_name: "Remy_Player".into(),
                rotation: [0.0, 0.0, 0.0],
            },
        ),
        (
            "Actor & World",
            "Get Actor Scale 3D",
            BlueprintNodeKind::GetActorScale3D {
                entity_name: "Remy_Player".into(),
            },
        ),
        (
            "Actor & World",
            "Get Actor Transform",
            BlueprintNodeKind::GetActorTransform {
                entity_name: "Remy_Player".into(),
            },
        ),
        (
            "Actor & World",
            "Set Actor Transform",
            BlueprintNodeKind::SetActorTransform {
                entity_name: "Remy_Player".into(),
            },
        ),
        (
            "Actor & World",
            "Add Actor World Offset (Pin)",
            BlueprintNodeKind::AddActorWorldOffset {
                entity_name: "Remy_Player".into(),
                delta: [0.0, 0.0, 0.0],
            },
        ),
        (
            "Actor & World",
            "Add Actor World Rotation",
            BlueprintNodeKind::AddActorWorldRotation {
                entity_name: "Remy_Player".into(),
                delta: [0.0, 0.0, 0.0],
            },
        ),
        (
            "Actor & World",
            "Get Actor Forward Vector",
            BlueprintNodeKind::GetActorForwardVector {
                entity_name: "Remy_Player".into(),
            },
        ),
        (
            "Actor & World",
            "Get Actor Right Vector",
            BlueprintNodeKind::GetActorRightVector {
                entity_name: "Remy_Player".into(),
            },
        ),
        (
            "Actor & World",
            "Get Actor Up Vector",
            BlueprintNodeKind::GetActorUpVector {
                entity_name: "Remy_Player".into(),
            },
        ),
        (
            "Actor & World",
            "Play Cutscene (Level Sequence)",
            BlueprintNodeKind::PlayCutscene {
                cutscene_actor: "Cutscene_HotelWakeUp".into(),
            },
        ),
        // === UI / UMG (UE5 WIDGET VIEWPORT WORKFLOW) ===
        (
            "UI / UMG",
            "Create Widget",
            BlueprintNodeKind::CreateWidget {
                widget_class: "WBP_MainMenu".into(),
            },
        ),
        (
            "UI / UMG",
            "Add to Viewport",
            BlueprintNodeKind::AddToViewport {
                widget_class: "WBP_MainMenu".into(),
                z_order: 0,
            },
        ),
        (
            "UI / UMG",
            "Remove from Parent",
            BlueprintNodeKind::RemoveFromParent {
                widget_class: "WBP_MainMenu".into(),
            },
        ),
        (
            "UI / UMG",
            "Set Show Mouse Cursor",
            BlueprintNodeKind::SetShowMouseCursor { show: true },
        ),
        (
            "Actor & World",
            "Get Distance Between Actors",
            BlueprintNodeKind::GetDistance {
                entity_a: "Remy_Player".into(),
                entity_b: "NPC_Guard_01".into(),
            },
        ),
        (
            "Actor & World",
            "Add Actor World Offset",
            BlueprintNodeKind::MoveEntity {
                entity_name: "BP_Spinning_Obelisk".into(),
                delta: [0.0, 1.0, 0.0],
            },
        ),
        (
            "Actor & World",
            "Set Actor Location",
            BlueprintNodeKind::SetEntityPosition {
                entity_name: "BP_Spinning_Obelisk".into(),
                position: [0.0, 1.5, 0.0],
            },
        ),
        (
            "Actor & World",
            "Rotate Actor Yaw",
            BlueprintNodeKind::RotateEntityYaw {
                entity_name: "BP_Spinning_Obelisk".into(),
                degrees_per_sec: 45.0,
            },
        ),
        (
            "Actor & World",
            "Set Actor Scale 3D",
            BlueprintNodeKind::SetActorScale {
                entity_name: "BP_Spinning_Obelisk".into(),
                scale: [1.5, 1.5, 1.5],
            },
        ),
        (
            "Actor & World",
            "Look At Target Actor",
            BlueprintNodeKind::LookAtTarget {
                entity_name: "NPC_Guard_01".into(),
                target_name: "Remy_Player".into(),
            },
        ),
        (
            "Actor & World",
            "Set Actor Material",
            BlueprintNodeKind::SetEntityMaterial {
                entity_name: "BP_Spinning_Obelisk".into(),
                material: "gold".into(),
            },
        ),
        (
            "Actor & World",
            "Set Actor Visibility",
            BlueprintNodeKind::SetEntityActive {
                entity_name: "BP_Spinning_Obelisk".into(),
                active: true,
            },
        ),
        (
            "Gameplay & Combat",
            "Apply Damage",
            BlueprintNodeKind::ApplyDamage {
                target_name: "NPC_Guard_01".into(),
                amount: 25.0,
            },
        ),
        (
            "Gameplay & Combat",
            "Camera Shake",
            BlueprintNodeKind::CameraShake { intensity: 0.3 },
        ),
        (
            "Gameplay & Combat",
            "Notify Quest Objective",
            BlueprintNodeKind::NotifyQuestEvent {
                event_key: "enemy_defeated".into(),
                amount: 1,
            },
        ),
        (
            "Physics & AI",
            "Add Physics Impulse",
            BlueprintNodeKind::AddPhysicsImpulse {
                entity_name: "BP_Spawned".into(),
                impulse: [0.0, 8.0, 0.0],
            },
        ),
        (
            "Physics & AI",
            "Play Character Animation",
            BlueprintNodeKind::PlayAnimation {
                entity_name: "Remy_Player".into(),
                state_name: "Walk".into(),
            },
        ),
        // === COLLISION & RAYCAST (UE5 TRACE SUITE) ===
        (
            "Collision & Raycast (Trace)",
            "Line Trace By Channel (Raycast)",
            BlueprintNodeKind::LineTraceByChannel {
                origin_entity: "Remy_Player".into(),
                distance: 35.0,
                out_hit_actor_var: "LastHitActor".into(),
                out_hit_distance_var: "LastHitDistance".into(),
                log_hit: true,
                trace_channel: "Visibility".into(),
                trace_complex: false,
                ignore_self: true,
                ignore_actors: String::new(),
                draw_debug: "None".into(),
                debug_duration: 2.0,
            },
        ),
        (
            "Collision & Raycast (Trace)",
            "Multi Line Trace By Channel",
            BlueprintNodeKind::MultiLineTraceByChannel {
                origin_entity: "Remy_Player".into(),
                distance: 35.0,
                trace_channel: "Visibility".into(),
                ignore_self: true,
                ignore_actors: String::new(),
                draw_debug: "None".into(),
                debug_duration: 2.0,
            },
        ),
        (
            "Collision & Raycast (Trace)",
            "Line Trace For Objects",
            BlueprintNodeKind::LineTraceForObjects {
                origin_entity: "Remy_Player".into(),
                distance: 20.0,
                object_type: "Interactable".into(),
                ignore_self: true,
                ignore_actors: String::new(),
                draw_debug: "None".into(),
                debug_duration: 2.0,
            },
        ),
        (
            "Collision & Raycast (Trace)",
            "Sphere Trace By Channel",
            BlueprintNodeKind::SphereTraceByChannel {
                origin_entity: "Remy_Player".into(),
                distance: 10.0,
                radius: 0.45,
                trace_channel: "Visibility".into(),
                ignore_self: true,
                ignore_actors: String::new(),
                draw_debug: "None".into(),
                debug_duration: 2.0,
            },
        ),
        (
            "Collision & Raycast (Trace)",
            "Multi Sphere Trace By Channel",
            BlueprintNodeKind::MultiSphereTraceByChannel {
                origin_entity: "Remy_Player".into(),
                distance: 10.0,
                radius: 0.65,
                trace_channel: "Pawn".into(),
                ignore_self: true,
                ignore_actors: String::new(),
                draw_debug: "None".into(),
                debug_duration: 2.0,
            },
        ),
        (
            "Collision & Raycast (Trace)",
            "Box Trace By Channel",
            BlueprintNodeKind::BoxTraceByChannel {
                origin_entity: "Remy_Player".into(),
                distance: 10.0,
                half_size: [0.4, 0.4, 0.4],
                trace_channel: "Visibility".into(),
                ignore_self: true,
                ignore_actors: String::new(),
                draw_debug: "None".into(),
                debug_duration: 2.0,
            },
        ),
        (
            "Collision & Raycast (Trace)",
            "Capsule Trace By Channel",
            BlueprintNodeKind::CapsuleTraceByChannel {
                origin_entity: "Remy_Player".into(),
                distance: 8.0,
                radius: 0.35,
                half_height: 0.9,
                trace_channel: "Visibility".into(),
                ignore_self: true,
                ignore_actors: String::new(),
                draw_debug: "None".into(),
                debug_duration: 2.0,
            },
        ),
        (
            "Collision & Raycast (Trace)",
            "Sphere Overlap Actors",
            BlueprintNodeKind::SphereOverlapActors {
                origin_entity: "Remy_Player".into(),
                radius: 3.5,
                object_filter: "Interactable".into(),
                ignore_self: true,
                ignore_actors: String::new(),
            },
        ),
        (
            "Collision & Raycast (Trace)",
            "Break Hit Result",
            BlueprintNodeKind::BreakHitResult,
        ),
        (
            "Collision & Raycast (Trace)",
            "Get Actor Forward Vector",
            BlueprintNodeKind::GetActorForwardVector {
                entity_name: "Remy_Player".into(),
            },
        ),
        (
            "Collision & Raycast (Trace)",
            "Get Camera Ray (Start / Forward / End)",
            BlueprintNodeKind::GetCameraRay { distance: 35.0 },
        ),
        (
            "Physics & AI",
            "AI Move To Location",
            BlueprintNodeKind::MoveNpcTo {
                entity_name: "NPC_Guard_01".into(),
                destination: [0.0, 0.0, 0.0],
            },
        ),
        (
            "UI & Audio",
            "Set HUD Widget Text",
            BlueprintNodeKind::SetHudText {
                widget_name: "TitleText".into(),
                text: "Objective Updated!".into(),
            },
        ),
        (
            "UI & Audio",
            "Play Sound (Surface)",
            BlueprintNodeKind::PlaySoundSurface {
                surface: "glass".into(),
            },
        ),
        (
            "Level & Save",
            "Open Level",
            BlueprintNodeKind::OpenLevel {
                level_name: "Level_02".into(),
            },
        ),
        (
            "Level & Save",
            "Save Game Slot",
            BlueprintNodeKind::SaveGameSlot {
                slot_name: "slot1".into(),
            },
        ),
        (
            "Level & Save",
            "Load Game Slot",
            BlueprintNodeKind::LoadGameSlot {
                slot_name: "slot1".into(),
            },
        ),
        (
            "Level & Save",
            "Set Persistence Flag",
            BlueprintNodeKind::SetPersistenceFlag {
                key: "door_unlocked".into(),
                value: json!(true),
            },
        ),
        (
            "Hooks",
            "Fire Engine Hook",
            BlueprintNodeKind::FireHook {
                hook_name: "custom.event".into(),
                payload: json!({}),
            },
        ),
        // === FULL RUST LANGUAGE PALETTE ===
        (
            "Rust | Option & Result",
            "Some(T) — Wrap Option",
            BlueprintNodeKind::RustOptionSome,
        ),
        (
            "Rust | Option & Result",
            "None — Empty Option",
            BlueprintNodeKind::RustOptionNone,
        ),
        (
            "Rust | Option & Result",
            "Option::is_some",
            BlueprintNodeKind::RustOptionIsSome,
        ),
        (
            "Rust | Option & Result",
            "Option::unwrap_or",
            BlueprintNodeKind::RustOptionUnwrapOr,
        ),
        (
            "Rust | Option & Result",
            "Ok(T) — Wrap Result",
            BlueprintNodeKind::RustResultOk,
        ),
        (
            "Rust | Option & Result",
            "Err(E) — Error Result",
            BlueprintNodeKind::RustResultErr,
        ),
        (
            "Rust | Option & Result",
            "Result::is_ok",
            BlueprintNodeKind::RustResultIsOk,
        ),
        (
            "Rust | Option & Result",
            "Try (?) Propagate Option / Result",
            BlueprintNodeKind::RustTryPropagate,
        ),
        (
            "Rust | Struct, Enum & Match",
            "Make Struct",
            BlueprintNodeKind::RustMakeStruct {
                struct_name: "ItemData".into(),
                field_a: "id".into(),
                field_b: "value".into(),
            },
        ),
        (
            "Rust | Struct, Enum & Match",
            "Break Struct (Get Field)",
            BlueprintNodeKind::RustBreakStruct {
                struct_name: "ItemData".into(),
                field: "value".into(),
            },
        ),
        (
            "Rust | Struct, Enum & Match",
            "Make Enum Variant",
            BlueprintNodeKind::RustMakeEnum {
                enum_name: "DamageType".into(),
                variant: "Physical".into(),
            },
        ),
        (
            "Rust | Struct, Enum & Match",
            "Match Enum (Exhaustive)",
            BlueprintNodeKind::RustMatchEnum {
                enum_name: "DamageType".into(),
                arm_a: "Physical".into(),
                arm_b: "Fire".into(),
                arm_c: "Poison".into(),
            },
        ),
        (
            "Rust | Struct, Enum & Match",
            "Make Tuple (A, B)",
            BlueprintNodeKind::RustMakeTuple,
        ),
        (
            "Rust | Struct, Enum & Match",
            "Break Tuple (0, 1)",
            BlueprintNodeKind::RustBreakTuple,
        ),
        (
            "Rust | Ownership & Borrowing",
            "Borrow Immutable (&T)",
            BlueprintNodeKind::RustBorrowRef {
                var_name: "Score".into(),
            },
        ),
        (
            "Rust | Ownership & Borrowing",
            "Borrow Mutable (&mut T)",
            BlueprintNodeKind::RustBorrowMut {
                var_name: "Score".into(),
            },
        ),
        (
            "Rust | Ownership & Borrowing",
            "Clone Value (.clone())",
            BlueprintNodeKind::RustCloneValue,
        ),
        (
            "Rust | Ownership & Borrowing",
            "Move Ownership (from -> to)",
            BlueprintNodeKind::RustMoveValue {
                from_var: "TempItem".into(),
                to_var: "EquippedItem".into(),
            },
        ),
        (
            "Rust | Traits & Generics",
            "Call Trait / Interface Method",
            BlueprintNodeKind::RustCallTraitMethod {
                trait_name: "IDamageable".into(),
                method_name: "apply_damage".into(),
            },
        ),
        (
            "Rust | Traits & Generics",
            "Implements Trait (where T: Trait)",
            BlueprintNodeKind::RustImplementsTrait {
                trait_name: "IDamageable".into(),
            },
        ),
        (
            "Rust | Traits & Generics",
            "Generic Cast (as / TryInto<T>)",
            BlueprintNodeKind::RustGenericCast {
                target_type: "f32".into(),
            },
        ),
        (
            "Rust | Iterators & Vec",
            "For Each (iter())",
            BlueprintNodeKind::RustForEach {
                array_var: "Inventory".into(),
            },
        ),
        (
            "Rust | Iterators & Vec",
            "Vec::pop",
            BlueprintNodeKind::RustVecPop {
                array_var: "Inventory".into(),
            },
        ),
        (
            "Rust | Iterators & Vec",
            "Vec::remove (Index)",
            BlueprintNodeKind::RustVecRemove {
                array_var: "Inventory".into(),
            },
        ),
        (
            "Rust | Iterators & Vec",
            "Vec::contains",
            BlueprintNodeKind::RustVecContains {
                array_var: "Inventory".into(),
            },
        ),
        (
            "Rust | Iterators & Vec",
            "Iter::filter (> threshold)",
            BlueprintNodeKind::RustVecFilterGt {
                array_var: "Values".into(),
                threshold: 0.0,
            },
        ),
        (
            "Rust | Iterators & Vec",
            "Iter::map (* factor)",
            BlueprintNodeKind::RustVecMapScale {
                array_var: "Values".into(),
                factor: 2.0,
            },
        ),
        (
            "Rust | Iterators & Vec",
            "Loop Break",
            BlueprintNodeKind::RustLoopBreak,
        ),
        (
            "Rust | Iterators & Vec",
            "Loop Continue",
            BlueprintNodeKind::RustLoopContinue,
        ),
        (
            "Rust | HashMap",
            "HashMap::insert",
            BlueprintNodeKind::RustMapInsert {
                map_var: "StatsMap".into(),
            },
        ),
        (
            "Rust | HashMap",
            "HashMap::get -> Option<V>",
            BlueprintNodeKind::RustMapGet {
                map_var: "StatsMap".into(),
            },
        ),
        (
            "Rust | HashMap",
            "HashMap::remove",
            BlueprintNodeKind::RustMapRemove {
                map_var: "StatsMap".into(),
            },
        ),
        (
            "Rust | HashMap",
            "HashMap::contains_key",
            BlueprintNodeKind::RustMapContainsKey {
                map_var: "StatsMap".into(),
            },
        ),
        (
            "Rust | HashMap",
            "HashMap::len",
            BlueprintNodeKind::RustMapLen {
                map_var: "StatsMap".into(),
            },
        ),
        (
            "Rust | Bitwise & Math+",
            "Bitwise AND (A & B)",
            BlueprintNodeKind::BitAnd,
        ),
        (
            "Rust | Bitwise & Math+",
            "Bitwise OR (A | B)",
            BlueprintNodeKind::BitOr,
        ),
        (
            "Rust | Bitwise & Math+",
            "Bitwise XOR (A ^ B)",
            BlueprintNodeKind::BitXor,
        ),
        (
            "Rust | Bitwise & Math+",
            "Bitwise NOT (!A)",
            BlueprintNodeKind::BitNot,
        ),
        (
            "Rust | Bitwise & Math+",
            "Shift Left (A << B)",
            BlueprintNodeKind::BitShl,
        ),
        (
            "Rust | Bitwise & Math+",
            "Shift Right (A >> B)",
            BlueprintNodeKind::BitShr,
        ),
        (
            "Rust | Bitwise & Math+",
            "Sqrt (√A)",
            BlueprintNodeKind::MathSqrt,
        ),
        (
            "Rust | Bitwise & Math+",
            "Floor",
            BlueprintNodeKind::MathFloor,
        ),
        (
            "Rust | Bitwise & Math+",
            "Ceil",
            BlueprintNodeKind::MathCeil,
        ),
        (
            "Rust | Bitwise & Math+",
            "Round",
            BlueprintNodeKind::MathRound,
        ),
        (
            "Rust | Bitwise & Math+",
            "Tan (Radians)",
            BlueprintNodeKind::MathTan,
        ),
        (
            "Rust | Bitwise & Math+",
            "Atan2 (Y, X)",
            BlueprintNodeKind::MathAtan2,
        ),
        (
            "Rust | Bitwise & Math+",
            "Signum",
            BlueprintNodeKind::MathSignum,
        ),
        (
            "Rust | Bitwise & Math+",
            "Degrees -> Radians",
            BlueprintNodeKind::MathDegToRad,
        ),
        (
            "Rust | Bitwise & Math+",
            "Radians -> Degrees",
            BlueprintNodeKind::MathRadToDeg,
        ),
        (
            "Rust | Bitwise & Math+",
            "SmoothStep",
            BlueprintNodeKind::MathSmoothStep,
        ),
        (
            "Rust | Vector3 & Quat",
            "Vec3 Dot Product",
            BlueprintNodeKind::Vec3Dot,
        ),
        (
            "Rust | Vector3 & Quat",
            "Vec3 Cross Product",
            BlueprintNodeKind::Vec3Cross,
        ),
        (
            "Rust | Vector3 & Quat",
            "Vec3 Length",
            BlueprintNodeKind::Vec3Length,
        ),
        (
            "Rust | Vector3 & Quat",
            "Vec3 Reflect",
            BlueprintNodeKind::Vec3Reflect,
        ),
        (
            "Rust | Vector3 & Quat",
            "Vec3 Project",
            BlueprintNodeKind::Vec3Project,
        ),
        (
            "Rust | Vector3 & Quat",
            "Quat::from_euler",
            BlueprintNodeKind::QuatFromEuler,
        ),
        (
            "Rust | Vector3 & Quat",
            "Quat Multiply (Q1 * Q2)",
            BlueprintNodeKind::QuatMultiply,
        ),
        (
            "Rust | Vector3 & Quat",
            "Quat Slerp",
            BlueprintNodeKind::QuatSlerp,
        ),
        (
            "Rust | Vector3 & Quat",
            "Quat Rotate Vec3",
            BlueprintNodeKind::QuatRotateVec3,
        ),
        (
            "Rust | String+",
            "String::len",
            BlueprintNodeKind::StringLen,
        ),
        (
            "Rust | String+",
            "String::split",
            BlueprintNodeKind::StringSplit {
                delimiter: ",".into(),
            },
        ),
        (
            "Rust | String+",
            "String::replace",
            BlueprintNodeKind::StringReplace {
                from: "old".into(),
                to: "new".into(),
            },
        ),
        (
            "Rust | String+",
            "String::to_lowercase",
            BlueprintNodeKind::StringToLower,
        ),
        (
            "Rust | String+",
            "String::to_uppercase",
            BlueprintNodeKind::StringToUpper,
        ),
        (
            "Rust | String+",
            "String::trim",
            BlueprintNodeKind::StringTrim,
        ),
        (
            "Rust | String+",
            "format!(\"{}\", arg)",
            BlueprintNodeKind::StringFormat,
        ),
        (
            "Engine | Camera & Cinematic",
            "Set Camera FOV",
            BlueprintNodeKind::SetCameraFov { fov_deg: 65.0 },
        ),
        (
            "Engine | Camera & Cinematic",
            "Blend To Virtual Camera",
            BlueprintNodeKind::BlendToVirtualCamera {
                camera_name: "Cam_Boss".into(),
                blend_s: 0.75,
            },
        ),
        (
            "Engine | Camera & Cinematic",
            "Play Cinematic Sequence",
            BlueprintNodeKind::PlayCinematicSequence {
                sequence_name: "IntroCutscene".into(),
            },
        ),
        (
            "Engine | Weather & Materials",
            "Set Weather Preset",
            BlueprintNodeKind::SetWeatherPreset {
                preset: "Thunderstorm".into(),
            },
        ),
        (
            "Engine | Weather & Materials",
            "Set Time of Day (Hour)",
            BlueprintNodeKind::SetTimeOfDay { hour: 18.5 },
        ),
        (
            "Engine | Weather & Materials",
            "Set Date (Day of Year)",
            BlueprintNodeKind::SetDate { day_of_year: 172 },
        ),
        (
            "Engine | Weather & Materials",
            "Transition Weather",
            BlueprintNodeKind::TransitionWeather {
                preset: "HeavyRain".into(),
                duration_s: 12.0,
            },
        ),
        (
            "Engine | Weather & Materials",
            "Set Cloud Coverage",
            BlueprintNodeKind::SetCloudCoverage { coverage: 0.65 },
        ),
        (
            "Engine | Weather & Materials",
            "Set Wind",
            BlueprintNodeKind::SetWind {
                speed_mps: 12.0,
                direction: [1.0, 0.0, 0.2],
            },
        ),
        (
            "Engine | Weather & Materials",
            "Spawn Weather Volume",
            BlueprintNodeKind::SpawnWeatherVolume {
                name: "StormZone_01".into(),
                preset: "Thunderstorm".into(),
                radius_m: 60.0,
            },
        ),
        (
            "Engine | Weather & Materials",
            "Trigger Lightning",
            BlueprintNodeKind::TriggerLightning {
                strike_pos: [40.0, 0.0, 20.0],
                peak_intensity: 6.0,
            },
        ),
        (
            "Engine | Weather & Materials",
            "Start Rain",
            BlueprintNodeKind::StartRain { intensity: 0.75 },
        ),
        (
            "Engine | Weather & Materials",
            "Stop Rain",
            BlueprintNodeKind::StopRain,
        ),
        (
            "Engine | Weather & Materials",
            "Start Snow",
            BlueprintNodeKind::StartSnow { intensity: 0.6 },
        ),
        (
            "Engine | Weather & Materials",
            "Set Fog Density",
            BlueprintNodeKind::SetFog { density: 0.035 },
        ),
        (
            "Engine | Weather & Materials",
            "Get Temperature",
            BlueprintNodeKind::GetTemperature,
        ),
        (
            "Engine | Weather & Materials",
            "Get Weather State",
            BlueprintNodeKind::GetWeatherState,
        ),
        (
            "Engine | Weather & Materials",
            "Get Sun Direction",
            BlueprintNodeKind::GetSunDirection,
        ),
        (
            "Engine | Weather & Materials",
            "Event On Weather Changed",
            BlueprintNodeKind::EventOnWeatherChanged,
        ),
        (
            "Engine | Weather & Materials",
            "Event On Sunrise",
            BlueprintNodeKind::EventOnSunrise,
        ),
        (
            "Engine | Weather & Materials",
            "Event On Sunset",
            BlueprintNodeKind::EventOnSunset,
        ),
        (
            "Engine | Weather & Materials",
            "Event On Storm Started",
            BlueprintNodeKind::EventOnStormStarted,
        ),
        (
            "Engine | Weather & Materials",
            "Sample 3D Wind Field",
            BlueprintNodeKind::SampleWindAt,
        ),
        (
            "Engine | Weather & Materials",
            "Set Surface Wetness",
            BlueprintNodeKind::SetSurfaceWetness {
                entity_name: "Road_01".into(),
                wetness: 0.9,
            },
        ),
        (
            "Engine | Audio & Destruction",
            "Play Spatial 3D Sound",
            BlueprintNodeKind::PlaySpatialSound {
                cue_id: "SFX_Impact_Metal".into(),
            },
        ),
        (
            "Engine | Audio & Destruction",
            "Set Acoustic Portal Openness",
            BlueprintNodeKind::SetAcousticPortal {
                portal_name: "WindowA".into(),
                openness: 1.0,
            },
        ),
        (
            "Engine | Audio & Destruction",
            "Trigger Voronoi Fracture",
            BlueprintNodeKind::TriggerFracture {
                entity_name: "GlassWindow".into(),
                energy_j: 250.0,
            },
        ),
        (
            "Engine | Niagara VFX",
            "Niagara Spawn At Location",
            BlueprintNodeKind::NiagaraSpawnAtLocation {
                system_name: "NS_Brazier_CinematicFire".into(),
                location: [0.0, 1.0, 0.0],
                scale: 1.0,
                tag: "VFX_01".into(),
            },
        ),
        (
            "Engine | Niagara VFX",
            "Niagara Set User Param",
            BlueprintNodeKind::NiagaraSetUserParam {
                instance_tag: "VFX_01".into(),
                param_name: "SpawnRate".into(),
                value: 120.0,
            },
        ),
        (
            "Engine | Niagara VFX",
            "Niagara Trigger Surface Impact",
            BlueprintNodeKind::NiagaraTriggerSurfaceImpact {
                surface: "Metal".into(),
                location: [0.0, 1.0, 0.0],
                intensity: 1.0,
            },
        ),
        // === ADVANCED VFX ENGINE COMPLETE 24-NODE API (§14) ===
        (
            "VFX | Spawn & Composizione",
            "Spawn VFX",
            BlueprintNodeKind::SpawnVfx {
                system_name: "NS_Fire_Campfire".into(),
                tag: "VFX_Fire".into(),
            },
        ),
        (
            "VFX | Spawn & Composizione",
            "Spawn VFX Attached (Socket)",
            BlueprintNodeKind::SpawnVfxAttached {
                system_name: "NS_Anime_Aura".into(),
                entity_name: "Remy_Player".into(),
                socket_name: "spine_02".into(),
                tag: "VFX_Aura".into(),
            },
        ),
        (
            "VFX | Spawn & Composizione",
            "Spawn VFX At Location",
            BlueprintNodeKind::SpawnVfxAtLocation {
                system_name: "NS_Hit_Explosion".into(),
                location: [0.0, 1.0, 0.0],
                scale: 1.0,
                tag: "VFX_Blast".into(),
            },
        ),
        (
            "VFX | Spawn & Composizione",
            "Spawn Multi-Phase VFX Composition",
            BlueprintNodeKind::SpawnVfxComposition {
                composition_id: "COMP_CinematicEnergyBlast".into(),
                location: [0.0, 1.2, 2.0],
                scale: 1.0,
            },
        ),
        (
            "VFX | Controllo Playback",
            "Play VFX",
            BlueprintNodeKind::PlayVfx {
                instance_tag: "VFX_Fire".into(),
            },
        ),
        (
            "VFX | Controllo Playback",
            "Pause VFX",
            BlueprintNodeKind::PauseVfx {
                instance_tag: "VFX_Fire".into(),
            },
        ),
        (
            "VFX | Controllo Playback",
            "Stop VFX",
            BlueprintNodeKind::StopVfx {
                instance_tag: "VFX_Fire".into(),
            },
        ),
        (
            "VFX | Controllo Playback",
            "Destroy VFX",
            BlueprintNodeKind::DestroyVfx {
                instance_tag: "VFX_Fire".into(),
            },
        ),
        (
            "VFX | Controllo Playback",
            "Trigger VFX Burst",
            BlueprintNodeKind::TriggerVfxBurst {
                instance_tag: "VFX_Fire".into(),
                count: 32,
            },
        ),
        (
            "VFX | Controllo Playback",
            "Enable VFX Emitter",
            BlueprintNodeKind::EnableVfxEmitter {
                instance_tag: "VFX_Fire".into(),
                emitter_name: "*".into(),
            },
        ),
        (
            "VFX | Controllo Playback",
            "Disable VFX Emitter",
            BlueprintNodeKind::DisableVfxEmitter {
                instance_tag: "VFX_Fire".into(),
                emitter_name: "Smoke".into(),
            },
        ),
        (
            "VFX | Controllo Playback",
            "Get VFX Status",
            BlueprintNodeKind::GetVfxStatus {
                instance_tag: "VFX_Fire".into(),
            },
        ),
        (
            "VFX | Parametri Dinamici",
            "Set VFX Parameter",
            BlueprintNodeKind::SetVfxParameter {
                instance_tag: "VFX_Fire".into(),
                param_name: "User.Radius".into(),
                value: 1.5,
            },
        ),
        (
            "VFX | Parametri Dinamici",
            "Set VFX Color",
            BlueprintNodeKind::SetVfxColor {
                instance_tag: "VFX_Fire".into(),
                rgba: [0.25, 0.75, 1.0, 1.0],
            },
        ),
        (
            "VFX | Parametri Dinamici",
            "Set VFX Intensity",
            BlueprintNodeKind::SetVfxIntensity {
                instance_tag: "VFX_Fire".into(),
                intensity: 2.0,
            },
        ),
        (
            "VFX | Parametri Dinamici",
            "Set VFX Direction",
            BlueprintNodeKind::SetVfxDirection {
                instance_tag: "VFX_Fire".into(),
                direction: [0.0, 1.0, 0.0],
            },
        ),
        (
            "VFX | Parametri Dinamici",
            "Set VFX Scale",
            BlueprintNodeKind::SetVfxScale {
                instance_tag: "VFX_Fire".into(),
                scale: 1.5,
            },
        ),
        (
            "VFX | Parametri Dinamici",
            "Set VFX Quality (LOD)",
            BlueprintNodeKind::SetVfxQuality {
                instance_tag: "VFX_Fire".into(),
                quality: "High".into(),
            },
        ),
        (
            "VFX | Fisica & Socket",
            "Attach VFX To Socket",
            BlueprintNodeKind::AttachVfxToSocket {
                instance_tag: "VFX_Aura".into(),
                entity_name: "Remy_Player".into(),
                socket_name: "hand_r".into(),
            },
        ),
        (
            "VFX | Fisica & Socket",
            "Set VFX Vector Field / Turbulence",
            BlueprintNodeKind::SetVfxVectorField {
                instance_tag: "VFX_Fire".into(),
                strength: 2.2,
                frequency: 1.5,
            },
        ),
        (
            "VFX | Fisica & Socket",
            "Set VFX Collision Mode",
            BlueprintNodeKind::SetVfxCollisionMode {
                instance_tag: "VFX_Fire".into(),
                enabled: true,
                restitution: 0.45,
            },
        ),
        (
            "VFX | Eventi Callback",
            "Event On VFX Finished",
            BlueprintNodeKind::EventOnVfxFinished {
                tag_filter: String::new(),
            },
        ),
        (
            "VFX | Eventi Callback",
            "Event On VFX Collision",
            BlueprintNodeKind::EventOnVfxCollision {
                tag_filter: String::new(),
            },
        ),
        (
            "VFX | Eventi Callback",
            "Event On VFX Custom Event",
            BlueprintNodeKind::EventOnVfxEvent {
                event_name: "ImpactPeak".into(),
            },
        ),
        (
            "Engine | Animation Blueprint",
            "ABP Link Anim Layer",
            BlueprintNodeKind::AbpLinkAnimLayer {
                layer_name: "PistolLayer".into(),
                blend_time: 0.2,
            },
        ),
        (
            "Engine | Animation Blueprint",
            "ABP Play Montage",
            BlueprintNodeKind::AbpPlayMontage {
                montage_name: "Reload".into(),
                slot: "UpperBody".into(),
                blend_in: 0.15,
                blend_out: 0.2,
            },
        ),
        (
            "Engine | Input & Time",
            "Get Input Axis",
            BlueprintNodeKind::GetInputAxis {
                axis_name: "MoveForward".into(),
            },
        ),
        (
            "Engine | Input & Time",
            "Is Key Down",
            BlueprintNodeKind::IsKeyDown {
                key: "Space".into(),
            },
        ),
        (
            "Engine | Input & Time",
            "Set Time Dilation (Slow-Mo)",
            BlueprintNodeKind::SetTimeDilation { scale: 0.35 },
        ),
        (
            "Engine | Input & Time",
            "Get Delta Time (dt)",
            BlueprintNodeKind::GetDeltaTime,
        ),
        (
            "Engine | Input & Time",
            "Get Game Time (s)",
            BlueprintNodeKind::GetGameTime,
        ),
        // === PRE-RENDERED BACKGROUNDS & FIXED CAMERAS (RE GC STYLE) ===
        (
            "Pre-Rendered & Fixed Camera",
            "Event On Camera Zone Changed",
            BlueprintNodeKind::EventOnCameraZoneChanged,
        ),
        (
            "Pre-Rendered & Fixed Camera",
            "Set Pre-Rendered Mode (On/Off)",
            BlueprintNodeKind::SetPreRenderedMode { enabled: true },
        ),
        (
            "Pre-Rendered & Fixed Camera",
            "Set Pre-Rendered Plate & Depth Mask",
            BlueprintNodeKind::SetPreRenderedPlate {
                plate_path: "assets/prerendered/victorian_library/cam01_entry.png".into(),
                depth_mask_path: String::new(),
            },
        ),
        (
            "Pre-Rendered & Fixed Camera",
            "Add Fixed Camera Trigger Zone",
            BlueprintNodeKind::AddFixedCameraZone {
                zone_id: "cam_custom_01".into(),
                plate_path: "assets/prerendered/victorian_library/cam01_entry.png".into(),
                fov_deg: 44.0,
            },
        ),
        (
            "Pre-Rendered & Fixed Camera",
            "Set Fixed Camera Transform & FOV",
            BlueprintNodeKind::SetFixedCamera { fov_deg: 44.0 },
        ),
        (
            "Pre-Rendered & Fixed Camera",
            "Get Active Camera Zone ID",
            BlueprintNodeKind::GetActiveCameraZone,
        ),
        (
            "Pre-Rendered & Fixed Camera",
            "Is Player In Camera Zone",
            BlueprintNodeKind::IsPlayerInCameraZone {
                zone_id: "cam01_entry".into(),
            },
        ),
        (
            "Pre-Rendered & Fixed Camera",
            "Set Shadow-Catcher Opacity",
            BlueprintNodeKind::SetShadowCatcherOpacity { opacity: 0.80 },
        ),
        (
            "Pre-Rendered & Fixed Camera",
            "Set Zone Light Flicker (Lantern/Fire)",
            BlueprintNodeKind::SetZoneLightFlicker {
                light_name: "PointLight_Lantern".into(),
                speed: 6.5,
                amount: 0.16,
            },
        ),
        (
            "Pre-Rendered & Fixed Camera",
            "Trigger Fixed Camera Cut",
            BlueprintNodeKind::TriggerCameraCut {
                zone_id: "cam02_fireplace".into(),
                fade_s: 0.0,
            },
        ),
        (
            "Level & Streaming",
            "Open Level (Map Travel)",
            BlueprintNodeKind::OpenLevelTravel {
                level_name: "L_Floor2".into(),
                player_start_tag: "Default".into(),
                fade_s: 0.6,
            },
        ),
        (
            "Level & Streaming",
            "Load Stream Level",
            BlueprintNodeKind::LoadStreamLevel {
                level_name: "SL_Courtyard".into(),
                make_visible: true,
            },
        ),
        (
            "Level & Streaming",
            "Unload Stream Level",
            BlueprintNodeKind::UnloadStreamLevel {
                level_name: "SL_Courtyard".into(),
            },
        ),
        (
            "Game Instance (Global)",
            "Get GameInstance Variable",
            BlueprintNodeKind::GetGameInstanceVar {
                key: "PlayerScore".into(),
            },
        ),
        (
            "Game Instance (Global)",
            "Set GameInstance Variable",
            BlueprintNodeKind::SetGameInstanceVar {
                key: "PlayerScore".into(),
                value: "100".into(),
            },
        ),
        // === BLUEPRINT INTERFACES (UE5 BPI), EVENT DISPATCHERS & CLASS HIERARCHY ===
        (
            "Event Dispatchers (Decoupled)",
            "Call Event Dispatcher (Broadcast)",
            BlueprintNodeKind::CallDispatcher {
                dispatcher_name: "OnEvent_1".into(),
            },
        ),
        (
            "Event Dispatchers (Decoupled)",
            "Bind Event to Dispatcher",
            BlueprintNodeKind::BindEventToDispatcher {
                target_blueprint: "*".into(),
                dispatcher_name: "OnEvent_1".into(),
                bound_event: "OnEvent_1_Event".into(),
            },
        ),
        (
            "Event Dispatchers (Decoupled)",
            "Unbind Event from Dispatcher",
            BlueprintNodeKind::UnbindEventFromDispatcher {
                target_blueprint: "*".into(),
                dispatcher_name: "OnEvent_1".into(),
                bound_event: "OnEvent_1_Event".into(),
            },
        ),
        (
            "Event Dispatchers (Decoupled)",
            "Unbind All Events from Dispatcher",
            BlueprintNodeKind::UnbindAllFromDispatcher {
                target_blueprint: "*".into(),
                dispatcher_name: "OnEvent_1".into(),
            },
        ),
        (
            "Interfaces & Class Casting",
            "Event On Interface Message (BPI)",
            BlueprintNodeKind::EventOnInterfaceMessage {
                interface_name: "BPI_Interactable".into(),
                function_name: "OnInteract".into(),
            },
        ),
        (
            "Interfaces & Class Casting",
            "Send Interface Message (Decoupled)",
            BlueprintNodeKind::SendInterfaceMessage {
                interface_name: "BPI_Interactable".into(),
                function_name: "OnInteract".into(),
                target_entity: "Locked_Mansion_Door".into(),
            },
        ),
        (
            "Interfaces & Class Casting",
            "Does Implement Interface?",
            BlueprintNodeKind::DoesImplementInterface {
                interface_name: "BPI_Interactable".into(),
                target_entity: "Locked_Mansion_Door".into(),
            },
        ),
        (
            "Interfaces & Class Casting",
            "Cast To Class (Hierarchy Check)",
            BlueprintNodeKind::CastToClass {
                target_class: "Character".into(),
                target_entity: "Remy_Player".into(),
            },
        ),
        // === RUST GAME-DEV OPTIMIZED NODES (AI, COMBAT, MOVEMENT, LOOT, TAGS) ===
        (
            "Rust | Game-Dev (AI & Combat)",
            "Find Nearest Actor By Tag",
            BlueprintNodeKind::GameFindNearestActorByTag {
                tag: "Enemy".into(),
            },
        ),
        (
            "Rust | Game-Dev (AI & Combat)",
            "Check Line of Sight / Range",
            BlueprintNodeKind::GameCheckLineOfSight {
                from_entity: "BP_ZombieEnemy_01".into(),
                to_entity: "Remy_Player".into(),
                max_dist: 12.0,
            },
        ),
        (
            "Rust | Game-Dev (AI & Combat)",
            "Evaluate Decision Asset",
            BlueprintNodeKind::GameEvaluateDecisionAsset {
                asset_path: "Content/AI/Decisions/BT_Guard_Default.json".into(),
            },
        ),
        (
            "Rust | Game-Dev (AI & Combat)",
            "Smooth Damp Vec3 (VInterpTo)",
            BlueprintNodeKind::GameSmoothDampVec3 { speed: 6.0 },
        ),
        (
            "Rust | Game-Dev (AI & Combat)",
            "Cooldown Gate (Rate Limiter)",
            BlueprintNodeKind::GameCooldownGate { cooldown_s: 1.0 },
        ),
        (
            "Rust | Game-Dev (AI & Combat)",
            "Weighted Random Choice (Loot/AI)",
            BlueprintNodeKind::GameWeightedRandom,
        ),
        (
            "Rust | Game-Dev (AI & Combat)",
            "Apply Armor & Crit Damage",
            BlueprintNodeKind::GameApplyArmorDamage { armor_pct: 0.25 },
        ),
        (
            "Rust | Game-Dev (AI & Combat)",
            "Predict Projectile Intercept Pos",
            BlueprintNodeKind::GamePredictInterceptPos {
                projectile_speed: 25.0,
            },
        ),
        (
            "Rust | Game-Dev (AI & Combat)",
            "Has Gameplay Tag?",
            BlueprintNodeKind::GameHasGameplayTag {
                entity_name: "Remy_Player".into(),
                tag: "Player".into(),
            },
        ),
        // === UNIVERSAL GAMEPLAY FRAMEWORK (GAS, ATTRIBUTES, INVENTORY, INTERACTIONS, FACTIONS) ===
        (
            "Gameplay Framework (GAS)",
            "Get Attribute Value",
            BlueprintNodeKind::GasGetAttribute {
                entity_name: "Player".into(),
                attribute_id: "Health".into(),
            },
        ),
        (
            "Gameplay Framework (GAS)",
            "Set Attribute Base Value",
            BlueprintNodeKind::GasSetAttributeBase {
                entity_name: "Player".into(),
                attribute_id: "Health".into(),
                value: 100.0,
            },
        ),
        (
            "Gameplay Framework (GAS)",
            "Activate Gameplay Ability",
            BlueprintNodeKind::GasActivateAbility {
                entity_name: "Player".into(),
                ability_id: "ability.energy_wave".into(),
            },
        ),
        (
            "Gameplay Framework (GAS)",
            "Apply Gameplay Effect",
            BlueprintNodeKind::GasApplyEffect {
                entity_name: "Player".into(),
                effect_id: "effect.regen".into(),
                magnitude: 25.0,
                duration_s: 5.0,
            },
        ),
        (
            "Gameplay Framework (GAS)",
            "Add Gameplay Tag",
            BlueprintNodeKind::GasAddGameplayTag {
                entity_name: "Player".into(),
                tag: "Status.Buff.Shield".into(),
            },
        ),
        (
            "Gameplay Framework (GAS)",
            "Remove Gameplay Tag",
            BlueprintNodeKind::GasRemoveGameplayTag {
                entity_name: "Player".into(),
                tag: "Status.Buff.Shield".into(),
            },
        ),
        (
            "Gameplay Framework (Inventory)",
            "Give Item To Inventory",
            BlueprintNodeKind::InventoryGiveItem {
                entity_name: "Player".into(),
                item_id: "cons.energy_tonic".into(),
                quantity: 1,
            },
        ),
        (
            "Gameplay Framework (Inventory)",
            "Equip Item To Slot",
            BlueprintNodeKind::InventoryEquipItem {
                entity_name: "Player".into(),
                item_id: "wpn.custom_weapon".into(),
                slot: "MainHand".into(),
            },
        ),
        (
            "Gameplay Framework (Interaction)",
            "Trigger Universal Interaction",
            BlueprintNodeKind::InteractionTrigger {
                actor_name: "Player".into(),
                target_name: "InteractiveTarget".into(),
                action_id: "use".into(),
            },
        ),
        (
            "Gameplay Framework (Factions)",
            "Get Faction Attitude",
            BlueprintNodeKind::FactionGetAttitude {
                faction_a: "TeamAlpha".into(),
                faction_b: "TeamBeta".into(),
            },
        ),
    ]
}

/// Concise Italian hover-balloon tooltip explaining what each Blueprint / Rust node does.
pub fn node_tooltip(kind: &BlueprintNodeKind) -> &'static str {
    use BlueprintNodeKind::*;
    match kind {
        // Events
        EventBeginPlay => "Evento eseguito una sola volta all'avvio del livello o quando l'Actor viene spawnato.",
        EventTick => "Evento eseguito a ogni frame; fornisce il Delta Time (dt) trascorso dall'ultimo frame.",
        EventInputKey { .. } => "Si attiva quando il giocatore preme il tasto configurato (es. E, Space, F).",
        EventOnOverlap { .. } => "Si attiva quando un'entità con il tag indicato entra nel volume di trigger.",
        EventTimer { .. } => "Esegue periodicamente il ramo di uscita all'intervallo in secondi impostato.",
        EventOnHook { .. } => "Ascolta un hook globale dell'engine (stile WordPress, es. physics.impact).",
        EventCustom { .. } => "Definisce un evento personalizzato richiamabile da altri nodi o Event Dispatcher.",
        CallCustomEvent { .. } => "Invoca un Custom Event definito in questo Blueprint.",

        // Flow Control
        Branch => "Controllo condizionale (if / else): esegue True o False in base al pin Condition.",
        Sequence { .. } => "Esegue in ordine sequenziale tutti i pin Then 0..N (configurabili nei Details con + Add Pin).",
        ForLoop { .. } => "Ripete Loop Body da First Index a Last Index (esponendo Index), poi esegue Completed.",
        ForLoopWithBreak { .. } => "Come For Loop ma con pin exec Break per interrompere il ciclo in anticipo.",
        WhileLoop { .. } => "Continua a eseguire Loop Body finché Condition resta True (con limite anti-freeze).",
        FlipFlop => "Alterna automaticamente tra uscita A e uscita B ad ogni attivazione, esponendo il booleano Is A.",
        DoOnce => "Esegue il ramo di uscita una sola volta finché non viene resettato.",
        Gate { .. } => "Cancello di flusso: lascia passare l'esecuzione solo quando è aperto (Open/Close/Toggle).",
        SwitchOnInt | SwitchOnIntCases { .. } => "Switch on Int stile UE5: dirama su N casi numerici dinamici (+ Add Pin nei Details) + Default.",
        SwitchOnString { .. } | SwitchOnStringList { .. } => "Switch on String stile UE5: confronta una stringa con N casi dinamici (+ Add Pin, Case Sensitive) + Default.",
        SwitchOnName { .. } => "Switch on Name stile UE5: confronto case-insensitive su N nomi dinamici (+ Add Pin) + Default.",
        SwitchOnEnum { .. } => "Switch on Enum stile UE5: dirama su tutti gli stati di un Enum (per indice o nome) + Default.",
        Select => "Operatore ternario: restituisce A se Condition è True, altrimenti B.",
        Delay { .. } => "Attende il numero di secondi indicato prima di proseguire sul ramo di uscita.",

        // Variables & Arrays
        ConstFloat(_) => "Valore costante in virgola mobile (f32 / f64).",
        ConstInt(_) => "Valore costante intero (i64).",
        ConstBool(_) => "Valore costante booleano (true / false).",
        ConstString(_) => "Testo costante (String).",
        ConstVec3(_) => "Vettore 3D costante (X, Y, Z).",
        GetVariable { .. } => "Legge il valore corrente della variabile selezionata.",
        SetVariable { .. } => "Assegna un nuovo valore alla variabile selezionata.",
        IncrementVar { .. } => "Incrementa una variabile numerica del delta indicato (+=).",
        ArrayPush { .. } => "Aggiunge un elemento in coda a un Vec / Array.",
        ArrayAddUnique { .. } => "Aggiunge un elemento all'Array/Set solo se non è già presente, restituendo l'indice.",
        ArraySetElem { .. } => "Sovrascrive l'elemento all'indice specificato nell'Array (ridimensiona se necessario).",
        ArrayGet { .. } => "Legge l'elemento di un Vec / Array all'indice specificato.",
        ArrayLength { .. } => "Restituisce il numero totale di elementi presenti nell'Array.",
        ArrayClear { .. } => "Svuota completamente tutti gli elementi dell'Array.",
        MapClear { .. } => "Svuota completamente tutte le coppie chiave-valore della Map.",
        MapKeys { .. } => "Restituisce un Array contenente tutte le chiavi della Map.",
        MapValues { .. } => "Restituisce un Array contenente tutti i valori della Map.",

        // Math, Logic, Vec3, String
        MathAdd => "Somma due numeri (A + B).",
        MathSub => "Sottrae B da A (A - B).",
        MathMul => "Moltiplica due numeri (A * B).",
        MathDiv => "Divide A per B (protetto contro divisione per zero).",
        MathMod => "Resto della divisione intera / modulo (A % B).",
        MathAbs => "Valore assoluto |A|.",
        MathSin => "Seno trigonometrico di un angolo in radianti.",
        MathCos => "Coseno trigonometrico di un angolo in radianti.",
        MathPow => "Elevamento a potenza (A ^ B).",
        MathMin => "Restituisce il minore tra A e B.",
        MathMax => "Restituisce il maggiore tra A e B.",
        MathLerp => "Interpolazione lineare tra A e B in base ad Alpha (0..1).",
        MathClamp { .. } => "Limita un valore numerico nell'intervallo [Min, Max].",
        RandomFloat { .. } => "Genera un numero decimale casuale nell'intervallo indicato.",
        RandomInt { .. } => "Genera un numero intero casuale nell'intervallo indicato.",
        CompareGreater => "Restituisce true se A > B.",
        CompareLess => "Restituisce true se A < B.",
        CompareGreaterEq => "Restituisce true se A >= B.",
        CompareLessEq => "Restituisce true se A <= B.",
        CompareEqual => "Restituisce true se A == B.",
        CompareNotEqual => "Restituisce true se A != B.",
        LogicAnd => "AND logico: true solo se entrambi A e B sono true.",
        LogicOr => "OR logico: true se almeno uno tra A e B è true.",
        LogicXor => "XOR logico: true se A e B sono diversi.",
        LogicNot => "Negazione logica (!A): inverte true e false.",
        MakeVec3 => "Costruisce un vettore 3D a partire dalle componenti X, Y, Z.",
        BreakVec3 => "Separa un vettore 3D nelle sue tre componenti X, Y, Z.",
        Vec3Add => "Somma due vettori 3D componente per componente.",
        Vec3Sub => "Sottrae due vettori 3D (A - B).",
        Vec3Scale => "Moltiplica un vettore 3D per uno scalare float.",
        Vec3Normalize => "Normalizza un vettore 3D a lunghezza unitaria (1.0).",
        Vec3Distance => "Calcola la distanza euclidea in metri tra due punti 3D.",
        Vec3Lerp => "Interpola linearmente tra due vettori 3D.",
        StringAppend => "Concatena due stringhe (A + B).",
        StringContains => "Verifica se una stringa contiene la sottostringa cercata.",
        ToString => "Converte qualsiasi valore (numero, bool, vettore) in testo String.",

        // Actor, Gameplay, Physics, AI, UI, Save, Hooks
        PrintLog { .. } => "Stampa un messaggio nell'Output Log dell'Editor per debug rapido.",
        SpawnEntity { .. } => "Crea (spawna) un nuovo Actor 3D nel mondo con mesh, materiale e posizione.",
        SpawnPrefab { .. } => "Istanzia un Prefab salvato nella posizione 3D indicata.",
        DestroyEntity { .. } => "Rimuove permanentemente l'entità indicata dalla scena.",
        GetActorLocation { .. } => "Legge la posizione 3D (Vec3) dell'Actor specificato.",
        GetDistance { .. } => "Calcola la distanza in metri tra due Actor nella scena.",
        MoveEntity { .. } => "Sposta l'Actor aggiungendo un offset 3D alla sua posizione attuale.",
        SetEntityPosition { .. } => "Imposta direttamente le coordinate 3D assolute di un Actor.",
        RotateEntityYaw { .. } => "Ruota l'Actor attorno all'asse verticale Y (gradi al secondo).",
        SetActorScale { .. } => "Modifica la scala 3D (X, Y, Z) dell'Actor.",
        LookAtTarget { .. } => "Orienta l'Actor in modo che guardi verso l'Actor bersaglio.",
        SetEntityMaterial { .. } => "Cambia dinamicamente il materiale PBR di un Actor a runtime.",
        SetEntityActive { .. } => "Attiva o nasconde (visibilità/esecuzione) un Actor nella scena.",
        ApplyDamage { .. } => "Infligge danno numerico a un bersaglio attivando gli hook di combattimento.",
        CameraShake { .. } => "Applica una scossa cinematica alla camera (es. esplosioni o impatti).",
        NotifyQuestEvent { .. } => "Notifica un progresso al sistema Quest/Missioni.",
        AddPhysicsImpulse { .. } => "Applica un impulso fisico istantaneo (Rapier3D) al corpo rigido.",
        PlayAnimation { .. } => "Avvia uno stato o clip di animazione scheletrica sull'Actor.",
        LineTraceByChannel { .. } => "Raycast 3D stile UE5 per Canale (Visibility, Camera, Pawn, Interactable, Weapon...): restituisce HitResult completo, Impact Point, Impact Normal, Distanza e Materiale Fisico.",
        MultiLineTraceByChannel { .. } => "Raycast 3D Multi-Hit: attraversa e raccoglie TUTTI gli Actor lungo il raggio ordinati per distanza crescente.",
        LineTraceForObjects { .. } => "Raycast 3D filtrato per Object Type (WorldStatic, WorldDynamic, Pawn, PhysicsBody, Interactable, Destructible, Vehicle).",
        SphereTraceByChannel { .. } => "Tracciamento a Sfera 3D (Sphere Sweep): ideale per interazioni, coni di mira e colpi melee.",
        MultiSphereTraceByChannel { .. } => "Tracciamento a Sfera 3D Multi-Hit: rileva tutti gli Actor intercettati lungo la corsa della sfera.",
        BoxTraceByChannel { .. } => "Tracciamento a Parallelepipedo 3D (Box Sweep) con dimensioni Half-Size configurabili.",
        CapsuleTraceByChannel { .. } => "Tracciamento a Capsula 3D (Capsule Sweep): ideale per verifiche di passaggio, arrampicata e collisione personaggio.",
        SphereOverlapActors { .. } => "Query spaziale immediata: trova tutti gli Actor dentro una sfera di raggio dato intorno a un punto o Actor.",
        BreakHitResult => "Scompone un FHitResult UE5 in tutti i suoi pin (BlockingHit, Time, Distance, Location, ImpactPoint, ImpactNormal, HitActor, HitComponent, PhysMat, TraceStart, TraceEnd).",
        GetActorForwardVector { .. } => "Restituisce il vettore Forward normalizzato (Vec3) dell'Actor, pronto da combinare con Line Trace By Channel.",
        GetCameraRay { .. } => "Restituisce Location, Forward ed End Point della telecamera attiva per eseguire Raycast precisi al centro schermo.",
        MoveNpcTo { .. } => "Muove un NPC verso la destinazione 3D usando la navigazione A*.",
        SetHudText { .. } => "Aggiorna il testo di un widget UMG nell'HUD in tempo reale.",
        PlaySoundSurface { .. } => "Riproduce un suono procedurale/campionato basato sul materiale fisico.",
        OpenLevel { .. } => "Carica e apre un altro livello del progetto.",
        SaveGameSlot { .. } => "Salva lo stato persistente del gioco nello slot indicato.",
        LoadGameSlot { .. } => "Carica lo stato salvato dallo slot indicato.",
        SetPersistenceFlag { .. } => "Salva un flag persistente tra livelli (es. porte sbloccate, chiavi).",
        FireHook { .. } => "Emette un hook personalizzato globale ascoltabile da altri Blueprint o plugin.",
        NiagaraSpawnAtLocation { .. } => "Spawna un sistema di particelle Niagara VFX nella posizione 3D scelta.",
        NiagaraSetUserParam { .. } => "Modifica a runtime un parametro di un effetto Niagara attivo.",
        NiagaraTriggerSurfaceImpact { .. } => "Attiva particelle d'impatto coerenti col materiale della superficie.",
        AbpLinkAnimLayer { .. } => "Collega dinamicamente un Animation Layer all'AnimBlueprint del personaggio.",
        AbpPlayMontage { .. } => "Riproduce un Animation Montage su uno slot specifico (es. UpperBody).",
        FunctionEntry { .. } => "Punto di ingresso di una Funzione Blueprint riutilizzabile.",
        FunctionReturn => "Termina la funzione e restituisce il valore di uscita.",
        CallFunction { .. } => "Chiama una Funzione definita in questo Blueprint.",
        MacroEntry { .. } => "Punto di ingresso di una Macro Blueprint espandibile.",
        MacroOutput => "Punto di uscita di una Macro Blueprint.",
        CallMacro { .. } => "Espande ed esegue una Macro definita in questo Blueprint.",
        CallDispatcher { .. } => "Notifica tutti gli ascoltatori collegati a questo Event Dispatcher (anche su altri Blueprint disaccoppiati).",
        BindEventToDispatcher { .. } => "Collega dinamicamente un Custom Event locale a un Event Dispatcher di un altro Blueprint (disaccoppiamento UE5).",
        UnbindEventFromDispatcher { .. } => "Scollega un Custom Event locale da un Event Dispatcher.",
        UnbindAllFromDispatcher { .. } => "Scollega tutti gli ascoltatori registrati su questo Event Dispatcher.",
        Reroute { .. } => "Ponte (Reroute Node) UE5 per ordinare i fili del grafico. Doppio clic su qualsiasi filo per crearne uno; Canc per eliminarlo mantenendo il collegamento.",

        // === FULL RUST LANGUAGE TOOLTIPS ===
        RustOptionSome => "Rust Option::Some(T) — Incapsula un valore presente in modo sicuro (zero null pointer).",
        RustOptionNone => "Rust Option::None — Rappresenta l'assenza esplicita di un valore.",
        RustOptionIsSome => "Rust Option::is_some() — Restituisce true se l'Option contiene un valore Some(T).",
        RustOptionUnwrapOr => "Rust Option::unwrap_or(default) — Estrae il valore se Some, altrimenti usa il fallback senza panic.",
        RustResultOk => "Rust Result::Ok(T) — Incapsula il risultato valido di un'operazione fallibile.",
        RustResultErr => "Rust Result::Err(E) — Incapsula un errore tipizzato da gestire senza crash.",
        RustResultIsOk => "Rust Result::is_ok() — Restituisce true se il Result è Ok(T).",
        RustTryPropagate => "Operatore Rust `?` — Se Some/Ok prosegue su Ok/Some con il valore; se None/Err esce pulito su Err/None senza panic.",
        RustMakeStruct { .. } => "Costruisce una struct Rust tipizzata combinando i suoi campi.",
        RustBreakStruct { .. } => "Estrae un campo specifico da una struct Rust.",
        RustMakeEnum { .. } => "Costruisce una variante di un enum Rust con eventuale payload associato.",
        RustMatchEnum { .. } => "Rust `match` esaustivo: smista il flusso sul braccio della variante corrispondente (o `_ Default`) esponendo il payload.",
        RustMakeTuple => "Crea una tupla Rust (A, B) raggruppando due valori di tipo qualsiasi.",
        RustBreakTuple => "Destruttura una tupla Rust (A, B) nei suoi elementi 0 e 1.",
        RustBorrowRef { .. } => "Prestito immutabile Rust (`&T`): legge una variabile senza spostarne l'ownership.",
        RustBorrowMut { .. } => "Prestito mutabile esclusivo Rust (`&mut T`): modifica in sicurezza una variabile sul posto.",
        RustCloneValue => "Rust `.clone()` — Crea una copia esplicita di un valore non-Copy (es. String o Vec).",
        RustMoveValue { .. } => "Trasferisce esplicitamente l'ownership (Move) di una variabile in un'altra.",
        RustCallTraitMethod { .. } => "Invoca un metodo di un `trait` Rust / Blueprint Interface su un bersaglio disaccoppiato.",
        RustImplementsTrait { .. } => "Verifica se un'entità o tipo implementa il `trait` / interfaccia richiesta.",
        RustGenericCast { .. } => "Conversione di tipo generica Rust (`as` / `TryInto<T>`).",
        RustForEach { .. } => "Iteratore Rust `for item in vec.iter()`: esegue Loop Body per ogni elemento e poi Completed.",
        RustVecPop { .. } => "Rust `Vec::pop()` — Rimuove e restituisce l'ultimo elemento del vettore come Option<T>.",
        RustVecRemove { .. } => "Rust `Vec::remove(index)` — Rimuove l'elemento all'indice specificato.",
        RustVecContains { .. } => "Rust `Vec::contains(&item)` — Verifica se l'elemento è presente nel Vec.",
        RustVecFilterGt { .. } => "Iteratore funzionale `.iter().filter(|x| x > threshold)` — Filtra gli elementi del Vec.",
        RustVecMapScale { .. } => "Iteratore funzionale `.iter().map(|x| x * factor)` — Trasforma ogni elemento del Vec.",
        RustMapInsert { .. } => "Rust `HashMap::insert(k, v)` — Inserisce o aggiorna una coppia chiave-valore.",
        RustMapGet { .. } => "Rust `HashMap::get(&k)` — Cerca una chiave e restituisce `Option<V>`.",
        RustMapRemove { .. } => "Rust `HashMap::remove(&k)` — Rimuove una chiave dalla HashMap.",
        RustMapContainsKey { .. } => "Rust `HashMap::contains_key(&k)` — Verifica se la chiave esiste nella HashMap.",
        RustMapLen { .. } => "Rust `HashMap::len()` — Numero di elementi presenti nella HashMap.",
        RustLoopBreak => "Rust `break` — Interrompe immediatamente il ciclo corrente.",
        RustLoopContinue => "Rust `continue` — Salta all'iterazione successiva del ciclo corrente.",
        BitAnd => "Operatore bitwise AND (`a & b`) su interi.",
        BitOr => "Operatore bitwise OR (`a | b`) su interi (utile per bitmask/flag).",
        BitXor => "Operatore bitwise XOR (`a ^ b`) su interi.",
        BitNot => "Operatore bitwise NOT (`!a`) su interi.",
        BitShl => "Shift bit a sinistra (`a << b`).",
        BitShr => "Shift bit a destra (`a >> b`).",
        MathSqrt => "Radice quadrata `sqrt(a)` (protetta per valori negativi).",
        MathFloor => "Arrotonda per difetto all'intero inferiore `floor(a)`.",
        MathCeil => "Arrotonda per eccesso all'intero superiore `ceil(a)`.",
        MathRound => "Arrotonda all'intero più vicino `round(a)`.",
        MathTan => "Tangente trigonometrica `tan(rad)`.",
        MathAtan2 => "Arcotangente a due argomenti `atan2(y, x)` per calcolare angoli direzionali.",
        MathSignum => "Restituisce il segno del numero (-1.0 o +1.0).",
        MathDegToRad => "Converte un angolo da gradi a radianti.",
        MathRadToDeg => "Converte un angolo da radianti a gradi.",
        MathSmoothStep => "Curva morbida Hermite `smoothstep(edge0, edge1, x)` in 0..1.",
        Vec3Dot => "Prodotto scalare `dot(A, B)` tra due vettori 3D (allineamento / angolo).",
        Vec3Cross => "Prodotto vettoriale `cross(A, B)` per calcolare un vettore perpendicolare.",
        Vec3Length => "Lunghezza (modulo) di un vettore 3D.",
        Vec3Reflect => "Riflette un vettore A rispetto a una normale N (rimbalzi/proiettili).",
        Vec3Project => "Proietta il vettore A lungo la direzione del vettore B.",
        QuatFromEuler => "Crea un quaternione di rotazione 3D da angoli Yaw/Pitch/Roll (gradi).",
        QuatMultiply => "Combina due rotazioni quaternione (`Q1 * Q2`).",
        QuatSlerp => "Interpolazione sferica fluida (`slerp`) tra due quaternioni.",
        QuatRotateVec3 => "Ruota un vettore 3D applicando un quaternione.",
        StringLen => "Restituisce il numero di caratteri della stringa.",
        StringSplit { .. } => "Divide una stringa in un `Vec<String>` usando il delimitatore.",
        StringReplace { .. } => "Sostituisce tutte le occorrenze di un testo dentro la stringa.",
        StringToLower => "Converte la stringa tutta in minuscolo.",
        StringToUpper => "Converte la stringa tutta in MAIUSCOLO.",
        StringTrim => "Rimuove gli spazi vuoti iniziali e finali dalla stringa.",
        StringFormat => "Formatta una stringa sostituendo `{}` con il valore passato (stile `format!`).",
        SetCameraFov { .. } => "Cambia il campo visivo (FOV in gradi) della camera attiva.",
        BlendToVirtualCamera { .. } => "Effettua un blend cinematografico fluido verso una Virtual Camera.",
        PlayCinematicSequence { .. } => "Avvia la riproduzione di una Cinematic Sequence multi-track.",
        SetWeatherPreset { .. } => "Cambia dinamicamente il meteo (Clear, Thunderstorm, Snow, Fog, Sandstorm).",
        SetTimeOfDay { .. } => "Imposta l'ora del giorno (0..24h) nel ciclo astronomico Sole/Luna.",
        SetDate { .. } => "Imposta il giorno dell'anno (1..365) per stagione, declinazione solare e fase lunare.",
        TransitionWeather { .. } => "Avvia una transizione meteorologica progressiva verso il preset scelto.",
        SetCloudCoverage { .. } => "Regola dinamicamente la copertura delle nuvole volumetriche (0..1).",
        SetWind { .. } => "Imposta velocità (m/s) e direzione del campo di vento globale DragonWind.",
        SpawnWeatherVolume { .. } => "Crea un volume meteorologico locale con blending spaziale e priorità.",
        TriggerLightning { .. } => "Scatena un fulmine HDR procedurale con illuminazione ambientale e ritardo del tuono.",
        StartRain { .. } => "Avvia la pioggia dinamica con bagnatura progressiva delle superfici e pozzanghere.",
        StopRain => "Arresta la pioggia e avvia l'asciugatura progressiva delle superfici.",
        StartSnow { .. } => "Avvia nevicate dinamiche con accumulo progressivo sulle superfici esposte.",
        SetFog { .. } => "Imposta la densità della nebbia volumetrica e atmosferica.",
        GetTemperature => "Restituisce la temperatura ambientale corrente (°C).",
        GetWeatherState => "Restituisce lo stato meteorologico corrente del DragonEnvironment.",
        GetSunDirection => "Restituisce il vettore direzione solare canonico corrente.",
        EventOnWeatherChanged => "Evento emesso quando lo stato meteorologico cambia.",
        EventOnSunrise => "Evento emesso all'alba astronomica.",
        EventOnSunset => "Evento emesso al tramonto astronomico.",
        EventOnStormStarted => "Evento emesso all'inizio di un temporale.",
        SampleWindAt => "Interroga il vettore del vento 3D (m/s) in una coordinata del mondo.",
        SetSurfaceWetness { .. } => "Modifica il grado di bagnato/pozzanghere di una superficie reattiva (0..1).",
        PlaySpatialSound { .. } => "Riproduce un suono 3D spazializzato con riverbero e portali acustici.",
        SetAcousticPortal { .. } => "Apre o chiude dinamicamente un portale acustico (porta/finestra).",
        TriggerFracture { .. } => "Attiva una frattura Voronoi / distruzione fisica sull'entità bersaglio.",
        GetInputAxis { .. } => "Legge il valore di un asse di input (-1..1, es. MoveForward / Turn).",
        IsKeyDown { .. } => "Verifica se un tasto della tastiera è attualmente premuto.",
        SetTimeDilation { .. } => "Modifica la velocità del tempo di gioco (es. 0.35 per slow-motion).",
        GetDeltaTime => "Restituisce il Delta Time (`dt` in secondi) del frame corrente.",
        GetGameTime => "Restituisce il tempo totale di gioco trascorso in secondi.",
        // Pre-Rendered Backgrounds & Fixed Cameras
        EventOnCameraZoneChanged => "Evento attivato automaticamente quando il giocatore entra in una nuova zona trigger di telecamera fissa.",
        SetPreRenderedMode { .. } => "Attiva o disattiva i fondali 2D prerenderizzati con una maschera di profondità Vulkan.",
        SetPreRenderedPlate { .. } => "Cambia istantaneamente (0 ms via cache GPU) il fondale 2D prerenderizzato e la sua maschera di profondità.",
        AddFixedCameraZone { .. } => "Crea e registra dinamicamente una nuova zona trigger AABB con telecamera fissa e fondale 2D dedicato.",
        SetFixedCamera { .. } => "Imposta posizione, punto mirato (Target) e FOV della telecamera fissa attiva.",
        GetActiveCameraZone => "Restituisce l'ID (String) della zona di telecamera fissa attualmente attiva.",
        IsPlayerInCameraZone { .. } => "Verifica se il giocatore si trova attualmente dentro una specifica zona trigger di telecamera fissa.",
        SetShadowCatcherOpacity { .. } => "Regola l'intensità (0.0–1.0) delle ombre dinamiche 3D proiettate sul pavimento 2D prerenderizzato.",
        SetZoneLightFlicker { .. } => "Imposta velocità e intensità del tremolio dinamico di una luce della zona (lanterna a olio, camino, candele).",
        TriggerCameraCut { .. } => "Forza uno stacco di telecamera immediato (o con dissolvenza) verso una specifica zona/inquadratura fissa.",
        OpenLevelTravel { .. } => "Esegue il cambio mappa verso un altro livello .scene.json mantenendo intatte tutte le variabili del Global GameInstance.",
        LoadStreamLevel { .. } => "Carica dinamicamente un Sub-Level in streaming senza interrompere il livello persistente.",
        UnloadStreamLevel { .. } => "Scarica un Sub-Level in streaming rimuovendo solo le sue entità dal mondo.",
        GetGameInstanceVar { .. } => "Legge una variabile persistente globale dal Singleton GameInstance (valida in tutte le scene).",
        SetGameInstanceVar { .. } => "Scrive una variabile persistente globale nel Singleton GameInstance (sopravvive ai cambi mappa).",
        // Blueprint Interfaces (BPI) & Class Hierarchy
        EventOnInterfaceMessage { .. } => "Evento interfaccia UE5 (BPI): si attiva quando qualsiasi altro Blueprint invia questo messaggio senza dipendenze dirette.",
        SendInterfaceMessage { .. } => "Invia un messaggio Blueprint Interface (es. BPI_Interactable::OnInteract) a un Actor target senza fare Cast né creare dipendenze.",
        DoesImplementInterface { .. } => "Verifica se un Actor o una sua classe padre nella gerarchia implementa una specifica interfaccia BPI.",
        CastToClass { .. } => "Controlla la gerarchia delle classi (es. BP_ZombieBoss -> Character -> Actor): esegue Cast Succeeded o Cast Failed.",
        // Rust Game-Dev Optimized Nodes
        GameFindNearestActorByTag { .. } => "Scansiona il mondo e trova l'Actor attivo più vicino con il Tag o Classe indicato (restituisce Nome, Posizione e Distanza).",
        GameCheckLineOfSight { .. } => "Verifica se due Actor sono entro la distanza di visione/aggro (ideale per AI nemici, torrette e stealth).",
        GameEvaluateDecisionAsset { .. } => "Valuta un asset BT/State Machine/State Tree/Utility serializzato; le condizioni leggono Blueprint Bool variables con lo stesso nome. Propone l'azione selezionata senza mantenere stato di interruzione runtime.",
        GameSmoothDampVec3 { .. } => "Interpolazione esponenziale indipendente dal framerate (stile UE5 VInterpTo) per movimenti fluidi di camere, armi o piattaforme.",
        GameCooldownGate { .. } => "Timer di ricarica integrato: lascia passare l'esecuzione su Ready solo allo scadere del cooldown (es. sparo, abilità, attacco AI).",
        GameWeightedRandom => "Sceglie un indice casuale (0, 1 o 2) pesato in base ai 3 pesi in ingresso (perfetto per tabelle loot e scelte AI).",
        GameApplyArmorDamage { .. } => "Calcola il danno finale agli HP combinando Danno Base, moltiplicatore Critico e riduzione Armatura (%).",
        GamePredictInterceptPos { .. } => "Calcola il punto di mira anticipato (lead target) per colpire un bersaglio in movimento con un proiettile.",
        GameHasGameplayTag { .. } => "Controlla se un Actor nel mondo possiede uno specifico Gameplay Tag (es. Player, Enemy, Locked, Poisoned).",
        GetGeographicLocation => "Restituisce Città, Quartiere e Via correnti del giocatore tramite reverse geocoding locale.",
        GetCurrentStreet => "Restituisce il nome della via o piazza corrente (con isteresi agli incroci).",
        GetCurrentDistrict => "Restituisce il quartiere e la circoscrizione correnti.",
        GetCurrentCity => "Restituisce il nome della città corrente.",
        GetNearestAddress => "Restituisce l'indirizzo civico più vicino se attendibile.",
        AddMapMarker { .. } => "Aggiunge un marker personalizzato sulla minimappa e sulla mappa generale.",
        RemoveMapMarker { .. } => "Rimuove un marker dalla mappa tramite il suo ID.",
        SetWaypoint { .. } => "Imposta il waypoint di navigazione attivo sulla minimappa e mappa generale.",
        SetMinimapZoom { .. } => "Imposta il raggio di zoom della minimappa in metri.",
        ShowLocationBanner { .. } => "Mostra un banner cinematografico con nome città/quartiere.",
        ShowBossHud { .. } => "Mostra o nasconde la barra compatta del Boss.",
        UpdateMissionTracker { .. } => "Aggiorna l'obiettivo e il progresso nel pannello Missioni.",
        SetSurfaceMaterial { .. } => "Assegna dinamicamente un materiale urbano a una strada, piazza o edificio.",
        GetNearbyBuildings { .. } => "Restituisce gli edifici urbani entro un raggio specificato.",
        SetBuildingFloors { .. } => "Imposta il numero di piani di un edificio con override non distruttivo.",
        AddBalcony { .. } => "Aggiunge un balcone procedurale o personalizzato a una facciata.",
        SetTrafficLightState { .. } => "Imposta la fase di un semaforo urbano (Red, Yellow, Green).",
        GetAvailableParking { .. } => "Trova gli stalli di parcheggio liberi entro un raggio specificato.",
        StartDialogue { .. } => "Avvia una sessione di dialogo multi-partecipante.",
        EndDialogue { .. } => "Termina una sessione di dialogo attiva.",
        SelectDialogueChoice { .. } => "Seleziona una risposta del giocatore nel grafo narrativo.",
        SetDialogueVariable { .. } => "Imposta una variabile narrativa tipizzata.",
        GetRelationship { .. } => "Restituisce il valore di relazione con un personaggio.",
        HasDialogueOccurred { .. } => "Verifica se un dialogo è già stato ascoltato.",
        SpawnVehicle { .. } => "Genera un veicolo configurabile nella scena.",
        EnterVehicle { .. } => "Fa entrare il personaggio nel sedile disponibile del veicolo.",
        ExitVehicle { .. } => "Fa uscire il personaggio dal veicolo.",
        SetVehicleThrottle { .. } => "Imposta l'acceleratore del veicolo.",
        GetVehicleSpeedKmh { .. } => "Restituisce la velocità attuale del veicolo in km/h.",
        SetTrafficDestination { .. } => "Imposta la destinazione di un agente del traffico AI.",
        SetVehiclePaint { .. } => "Imposta colore e finitura PBR della vernice automobilistica (Metallic, Pearl, Matte, ClearCoat).",
        SetVehiclePartOpen { .. } => "Apre o chiude porte, cofano, rampa autobus, piantone monopattino o cavalletto.",
        ApplyVehiclePartDamage { .. } => "Applica un impatto fisico localizzato in Joule a un componente del veicolo.",
        RepairVehicle { .. } => "Ripristina carrozzeria, multistrato, vetri, cerniere e meccanica del veicolo.",
        SetActiveVehicleCamera { .. } => "Seleziona la telecamera attiva del veicolo (abitacolo, casco, manubrio, retromarcia, esterna).",
        SetDashboardIndicator { .. } => "Accende, spegne o fa lampeggiare una spia della strumentazione di bordo.",
        SetVehicleWeatherDirt { .. } => "Modifica bagnato da pioggia, fango/sporco e micrograffi della carrozzeria per istanza.",
        StartCombatAttack { .. } => "Avvia o bufferizza un attacco leggero, pesante o calcio nel Combo Graph attivo.",
        CancelCombatAttack => "Interrompe immediatamente l'attacco corrente e disattiva le hitbox.",
        EquipWeaponAsset { .. } => "Equipaggia un'arma configurabile nel socket osseo della mano.",
        DropEquippedWeapon => "Lascia cadere l'arma equipaggiata nel mondo 3D come oggetto raccoglibile.",
        PerformCombatDodge => "Esegue una schivata direzionale con finestra di invulnerabilità (i-frames).",
        PerformCombatParry => "Attiva la guardia e la finestra di Perfect Parry con contrattacco.",
        SetCombatLockOn { .. } => "Attiva, cambia o disattiva il bersaglio Lock-On di combattimento.",
        KillCharacter { .. } => "Porta il personaggio nello stato Dying -> Dead riproducendo l'animazione di morte.",
        ReviveCharacter { .. } => "Riporta un personaggio caduto nello stato Alive ripristinando controlli e collisioni.",
        SpawnVfx { .. } => "Genera un effetto VFX dal catalogo di 115+ preset assegnandogli un tag runtime.",
        SpawnVfxAttached { .. } => "Genera un effetto VFX agganciato a un osso o socket di un'entità (mano, arma, scarico veicolo).",
        SpawnVfxAtLocation { .. } => "Genera un effetto VFX in una posizione 3D specifica con scala configurabile.",
        SpawnVfxComposition { .. } => "Avvia una sequenza VFX multifase sincronizzata con audio, luci dinamiche, camera shake e hitstop.",
        PlayVfx { .. } => "Avvia o riprende la simulazione di un effetto VFX attivo.",
        PauseVfx { .. } => "Mette in pausa la simulazione di un effetto VFX mantenendo le particelle correnti.",
        StopVfx { .. } => "Ferma l'emissione di un effetto VFX restituendolo al pool.",
        DestroyVfx { .. } => "Distrugge immediatamente l'istanza VFX liberando particelle e slot di budget.",
        SetVfxParameter { .. } => "Modifica a caldo un parametro utente float dell'effetto senza ricrearlo.",
        SetVfxColor { .. } => "Modifica a caldo il colore RGBA ed emissivo dell'effetto VFX attivo.",
        SetVfxIntensity { .. } => "Modifica l'intensità luminosa ed emissiva dell'effetto VFX attivo.",
        SetVfxDirection { .. } => "Orienta dinamicamente il vettore direzione di raggi, getti o coni particellari.",
        SetVfxScale { .. } => "Scala dinamicamente il raggio e la dimensione delle particelle dell'effetto attivo.",
        SetVfxQuality { .. } => "Imposta il livello di qualità/scalabilità LOD (Minimal, Low, Medium, High, Ultra).",
        TriggerVfxBurst { .. } => "Emette un burst istantaneo di N particelle sull'effetto attivo.",
        EnableVfxEmitter { .. } => "Abilita uno specifico emitter secondario (o '*' per tutti) nell'effetto attivo.",
        DisableVfxEmitter { .. } => "Disabilita uno specifico emitter secondario (es. fumo o scintille) a runtime.",
        AttachVfxToSocket { .. } => "Aggancia un'istanza VFX già attiva a un socket/osso con offset locale.",
        SetVfxVectorField { .. } => "Modifica a caldo intensità e frequenza del campo vettoriale / curl-noise dell'effetto.",
        SetVfxCollisionMode { .. } => "Abilita o disabilita le collisioni fisiche e il coefficiente di rimbalzo delle particelle.",
        GetVfxStatus { .. } => "Restituisce se l'istanza VFX è attiva e il numero di particelle attualmente vive.",
        EventOnVfxFinished { .. } => "Evento attivato automaticamente quando un effetto VFX non-looping termina il suo ciclo.",
        EventOnVfxCollision { .. } => "Evento attivato quando le particelle collidono con una superficie esportando il punto d'impatto.",
        EventOnVfxEvent { .. } => "Evento personalizzato emesso da una fase VFX o da un sub-emitter.",
        GasGetAttribute { .. } => "Legge il valore corrente valutato (base + modificatori + formule derivate) di un attributo GAS.",
        GasSetAttributeBase { .. } => "Imposta il valore base di un attributo configurabile ricalcolando formule derivate e limiti.",
        GasActivateAbility { .. } => "Richiede l'attivazione di una Universal Gameplay Ability sul Player o su un NPC.",
        GasApplyEffect { .. } => "Applica un Gameplay Effect istantaneo o temporizzato a un personaggio.",
        GasAddGameplayTag { .. } => "Aggiunge un Gameplay Tag gerarchico all'entità bersaglio.",
        GasRemoveGameplayTag { .. } => "Rimuove un Gameplay Tag gerarchico dall'entità bersaglio.",
        InventoryGiveItem { .. } => "Aggiunge quantità stackabili di un oggetto definito in items.json all'inventario dell'entità.",
        InventoryEquipItem { .. } => "Equipaggia un oggetto o un'arma in uno slot configurabile applicando socket, modificatori e abilità.",
        InteractionTrigger { .. } => "Avvia un'interazione contestuale universale tra un attore e un bersaglio.",
        FactionGetAttitude { .. } => "Valuta la relazione diplomatica (Hostile, Neutral, Friendly, Allied) tra due fazioni.",
        // Complete UE5 Vector3, Rotator, Transform, Actor Transform & Scalar Math Tooltips
        Vec3Mul => "Moltiplica componente per componente due vettori 3D (A * B).",
        Vec3Div => "Divide componente per componente due vettori 3D (A / B, protetto da divisione per zero).",
        Vec3Negate => "Inverte la direzione di un vettore 3D (-V).",
        Vec3LengthSquared => "Lunghezza al quadrato del vettore (più veloce di Length per confronti di distanza).",
        Vec3Distance2D => "Distanza orizzontale sul piano XZ tra due punti 3D.",
        Vec3ProjectOnTo => "Proietta il vettore V lungo la direzione del vettore Target.",
        Vec3ClampSize => "Limita la lunghezza di un vettore tra Min e Max mantenendone la direzione.",
        Vec3VInterpTo => "Interpolazione fluida indipendente dal framerate (VInterpTo UE5) da Current verso Target.",
        Vec3MoveTowards => "Avvicina Current a Target di al massimo Max Delta unità.",
        Vec3RotateByRotator => "Ruota un vettore 3D applicando un Rotator (Roll, Pitch, Yaw).",
        Vec3UnrotateByRotator => "Applica la rotazione inversa di un Rotator a un vettore 3D.",
        ConstRotator(_) => "Costante Rotator UE5 in gradi (Roll, Pitch, Yaw).",
        MakeRotator => "Crea un Rotator UE5 a partire da Roll (X), Pitch (Y) e Yaw (Z) in gradi.",
        BreakRotator => "Scompone un Rotator nelle sue componenti Roll (X), Pitch (Y) e Yaw (Z) in gradi.",
        CombineRotators => "Combina due Rotator (prima A, poi B) tramite composizione di quaternioni.",
        DeltaRotator => "Calcola la differenza angolare normalizzata ([-180°, +180°]) tra due Rotator.",
        InvertRotator => "Calcola la rotazione inversa di un Rotator.",
        RotatorLerp => "Interpolazione sferica (Slerp) tra Rotator A e B in base ad Alpha (0..1).",
        RInterpTo => "Interpolazione fluida di rotazione indipendente dal framerate (RInterpTo UE5).",
        FindLookAtRotation => "Calcola il Rotator necessario per guardare dal punto Start verso Target.",
        GetForwardVector => "Estrae il vettore unitario Forward (+Z) da un Rotator.",
        GetRightVector => "Estrae il vettore unitario Right (+X) da un Rotator.",
        GetUpVector => "Estrae il vettore unitario Up (+Y) da un Rotator.",
        MakeRotFromX => "Crea un Rotator allineato a una direzione Forward data.",
        MakeTransform => "Crea un Transform UE5 da Location (Vec3), Rotation (Rotator) e Scale (Vec3).",
        BreakTransform => "Scompone un Transform UE5 in Location, Rotation e Scale.",
        ComposeTransforms => "Combina due Transform UE5 (A * B) nello spazio gerarchico.",
        InvertTransform => "Calcola il Transform inverso (T⁻¹).",
        TransformLocation => "Converte un punto 3D dallo spazio locale del Transform allo spazio mondo.",
        InverseTransformLocation => "Converte un punto 3D dallo spazio mondo allo spazio locale del Transform.",
        TransformDirection => "Converte una direzione 3D dallo spazio locale allo spazio mondo (senza traslazione).",
        InverseTransformDirection => "Converte una direzione 3D dallo spazio mondo allo spazio locale.",
        TransformLerp => "Interpola linearmente Location/Scale e sfericamente Rotation tra due Transform.",
        GetActorRotation { .. } => "Restituisce la rotazione attuale (Rotator) di un Actor nella scena.",
        SetActorRotation { .. } => "Imposta la rotazione mondo (Rotator) di un Actor nella scena.",
        GetActorScale3D { .. } => "Restituisce la scala 3D (Vec3) di un Actor nella scena.",
        GetActorTransform { .. } => "Restituisce il Transform completo (Location, Rotation, Scale) di un Actor.",
        SetActorTransform { .. } => "Imposta Location, Rotation e Scale di un Actor con un solo Transform.",
        AddActorWorldOffset { .. } => "Aggiunge un offset di posizione (Vec3) a un Actor nello spazio mondo.",
        AddActorWorldRotation { .. } => "Aggiunge una rotazione incrementale (Rotator) a un Actor nello spazio mondo.",
        GetActorRightVector { .. } => "Restituisce il vettore Right (+X) orientato dell'Actor.",
        GetActorUpVector { .. } => "Restituisce il vettore Up (+Y) orientato dell'Actor.",
        MathFInterpTo => "Interpolazione fluida di un Float indipendente dal framerate (FInterpTo UE5).",
        MathMapRangeClamped => "Rimappa un valore dall'intervallo [InA, InB] a [OutA, OutB] con clamp automatico.",
        PlayCutscene { .. } => "Avvia la sequenza cinematografica di un CutsceneActor posizionato nella scena (ideale nel Level Blueprint).",
        CreateWidget { .. } => "Crea un'istanza di un Widget Blueprint (es. WBP_MainMenu, WBP_Inventory) pronta per Add to Viewport.",
        AddToViewport { .. } => "Aggiunge un Widget Blueprint alla viewport di gioco durante il PIE.",
        RemoveFromParent { .. } => "Rimuove un Widget Blueprint attivo dalla viewport di gioco.",
        SetShowMouseCursor { .. } => "Mostra o nasconde il cursore del mouse in PIE (true per i menu, false per il controllo di gioco).",
        GetTargetProperty { .. } => "Legge dinamicamente una proprietà riflessa (Details) dal Componente o Reference collegato.",
        SetTargetProperty { .. } => "Imposta dinamicamente una proprietà riflessa (Details) sul Componente o Reference collegato.",
        LevelActorRef { .. } => "Riferimento diretto a un Actor posizionato nel livello corrente (from Persistent Level). Trascina il pin per accedere a tutte le sue proprietà e funzioni!",
        IsValid => "Controlla se un Object Reference / Actor / Componente è valido e attivo (esegue Is Valid o Is Not Valid, identico a UE5).",
        IsValidPure => "Versione pura (Bool): restituisce true se il riferimento è valido e attivo nella scena.",
        DoN { .. } => "Esegue il flusso al massimo N volte prima di fermarsi (finché non viene resettato).",
        MultiGate { .. } => "Instrada l'esecuzione in sequenza verso Out 0, Out 1, Out 2, Out 3 (con opzione Loop).",
        RetriggerableDelay { .. } => "Attende Duration secondi prima di proseguire; se richiamato prima della fine, riavvia il timer.",
        ForEachLoop { .. } => "Itera su ogni elemento di un Array emettendo Element, Index e Completed alla fine.",
        GetPlayerCharacter => "Restituisce il riferimento al Character del giocatore attivo nella scena.",
        GetPlayerController => "Restituisce il riferimento al PlayerController attivo.",
        GetGameMode => "Restituisce il riferimento al GameMode attivo del livello.",
        GetGameInstance => "Restituisce il riferimento al GameInstance persistente tra i livelli.",
        GetAllActorsOfClass { .. } => "Trova tutti gli Actor attivi di una classe (o sottoclasse) nella scena e li salva in un Array.",
        GetAllActorsWithTag { .. } => "Trova tutti gli Actor attivi con un determinato Tag e li salva in un Array.",
        ActorHasTag { .. } => "Verifica se un Actor possiede un determinato Tag (restituisce Bool).",
        AddActorTag { .. } => "Aggiunge un Tag a un Actor a runtime.",
        RemoveActorTag { .. } => "Rimuove un Tag da un Actor a runtime.",
        GetWorldDeltaSeconds => "Restituisce il Delta Time (secondi) del frame corrente.",
        GetTimeSeconds => "Restituisce il tempo trascorso in secondi.",
        SetGamePaused { .. } => "Mette in pausa o riprende il gioco.",
        SetGlobalTimeDilation { .. } => "Modifica la velocità globale del tempo (es. 0.25 = slow-motion, 1.0 = normale).",
        SetTimerByEvent { .. } => "Avvia un Timer UE5 legato a un Delegate (pin rosso Event): richiama il Custom Event dopo Time secondi (singolo o Looping, con Initial Start Delay, Variance e Max Once Per Frame) e restituisce un Timer Handle.",
        SetTimerByFunctionName { .. } => "Avvia un Timer UE5 che richiama una Funzione o un Custom Event per nome dopo Time secondi e restituisce un Timer Handle.",
        ClearTimer { .. } => "Ferma, cancella e invalida un Timer attivo tramite il suo Timer Handle (o nome evento).",
        PauseTimerByHandle { .. } => "Mette in pausa un Timer attivo mantenendo il tempo trascorso e rimanente.",
        UnPauseTimerByHandle { .. } => "Riprende l'esecuzione di un Timer precedentemente messo in pausa.",
        IsTimerActiveByHandle { .. } => "Restituisce true se il Timer esiste ed è attualmente in esecuzione (non in pausa).",
        IsTimerPausedByHandle { .. } => "Restituisce true se il Timer esiste ed è attualmente in pausa.",
        TimerExistsByHandle { .. } => "Restituisce true se il Timer Handle fa riferimento a un Timer esistente (attivo o in pausa).",
        GetTimerElapsedTimeByHandle { .. } => "Restituisce i secondi trascorsi dall'ultimo scatto del Timer (-1.0 se l'handle non è valido).",
        GetTimerRemainingTimeByHandle { .. } => "Restituisce i secondi rimanenti al prossimo scatto del Timer (-1.0 se l'handle non è valido).",
        InvalidateTimerHandle => "Invalida il riferimento a un Timer Handle (restituisce un handle vuoto).",
        EventEnhancedInput { .. } => "Evento Enhanced Input UE5: emette Triggered, Started, Ongoing, Canceled e Completed con Action Value tipizzato (Bool/1D/2D/3D), Elapsed Seconds e Triggered Seconds.",
        AddMappingContext { .. } => "Attiva un InputMappingContext con la priorità specificata nell'EnhancedInputSubsystem.",
        RemoveMappingContext { .. } => "Disattiva e rimuove un InputMappingContext attivo dall'EnhancedInputSubsystem.",
        ClearAllMappingContexts => "Rimuove tutti gli InputMappingContext attivi dall'EnhancedInputSubsystem.",
        HasMappingContext { .. } => "Restituisce true se l'InputMappingContext indicato è attualmente attivo.",
        GetInputActionValue { .. } => "Legge il valore corrente (Vec3, X, Y, Bool e Is Triggered) di un InputAction senza collegare un evento.",
        RebindInputAction { .. } => "Rimappa a runtime il tasto associato a un InputAction dentro un InputMappingContext senza rompere l'asset.",
        InjectInputForAction { .. } => "Inietta un valore sintetico/virtuale in un InputAction per questo frame (utile per UI touch, IA o test).",
        SetInputSensitivity { .. } => "Imposta a runtime il moltiplicatore di sensibilità per un InputAction (menu Opzioni).",
        SetInputDeadzone { .. } => "Imposta a runtime la soglia di DeadZone radiale per un InputAction (menu Opzioni).",
        ResetInputRebindings => "Ripristina tutte le rimappature tasti, sensibilità e deadzone ai valori predefiniti.",
        GetActiveMappingContexts => "Restituisce l'elenco dei Mapping Context attualmente attivi ordinati per priorità.",
        ArrayContains { .. } => "Restituisce true se l'Array contiene l'elemento indicato.",
        ArrayFind { .. } => "Restituisce l'indice della prima occorrenza dell'elemento nell'Array (-1 se assente).",
        ArrayRemoveIndex { .. } => "Rimuove l'elemento alla posizione Index dall'Array.",
        ArrayLastIndex { .. } => "Restituisce l'ultimo indice valido dell'Array (-1 se vuoto).",
        RandomBool => "Restituisce true o false casualmente (50/50).",
        RandomBoolWithWeight { .. } => "Restituisce true con probabilità Weight (0.0..1.0).",
        NearlyEqualFloat { .. } => "Verifica se due Float sono uguali entro Error Tolerance.",
        InRangeFloat { .. } => "Verifica se Value è compreso tra Min e Max.",
        ClampInt { .. } => "Limita un Integer nell'intervallo [Min, Max].",
        GetSelf => "Restituisce un riferimento a questo stesso Blueprint / Actor (`Self`, stile Unreal Engine 5).",
        GetComponentRef { .. } => "Restituisce il riferimento al Component del Blueprint esposto come variabile (es. Mesh, Camera, SpotLight).",
    }
}
