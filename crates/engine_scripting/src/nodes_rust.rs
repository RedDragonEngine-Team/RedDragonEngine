//! Pin definitions for the Full Rust Language & Engine-Wide Blueprint Nodes.

use crate::nodes::{BlueprintNodeKind, PinDef, PinType};

pub(crate) fn rust_node_pins(kind: &BlueprintNodeKind) -> (Vec<PinDef>, Vec<PinDef>) {
    use BlueprintNodeKind::*;
    use PinType::*;
    match kind {
        // Option & Result
        RustOptionSome => (
            vec![PinDef::new("value", "T", Any)],
            vec![PinDef::new("out", "Option<T>", Any)],
        ),
        RustOptionNone => (vec![], vec![PinDef::new("out", "None", Any)]),
        RustOptionIsSome => (
            vec![PinDef::new("opt", "Option<T>", Any)],
            vec![PinDef::new("out", "Is Some", Bool)],
        ),
        RustOptionUnwrapOr => (
            vec![
                PinDef::new("opt", "Option<T>", Any),
                PinDef::new("default", "Default", Any),
            ],
            vec![PinDef::new("out", "Value", Any)],
        ),
        RustResultOk => (
            vec![PinDef::new("value", "Ok(T)", Any)],
            vec![PinDef::new("out", "Result", Any)],
        ),
        RustResultErr => (
            vec![PinDef::new("err", "Err(E)", String)],
            vec![PinDef::new("out", "Result", Any)],
        ),
        RustResultIsOk => (
            vec![PinDef::new("res", "Result", Any)],
            vec![PinDef::new("out", "Is Ok", Bool)],
        ),
        RustTryPropagate => (
            vec![
                PinDef::new("exec_in", "In", Exec),
                PinDef::new("input", "Opt/Res", Any),
            ],
            vec![
                PinDef::new("ok_out", "Ok / Some", Exec),
                PinDef::new("err_out", "Err / None (?)", Exec),
                PinDef::new("value", "Unwrapped", Any),
            ],
        ),

        // Struct, Enum, Tuple & Match
        RustMakeStruct { .. } => (
            vec![
                PinDef::new("a", "Field A", Any),
                PinDef::new("b", "Field B", Any),
            ],
            vec![PinDef::new("out", "Struct", Any)],
        ),
        RustBreakStruct { .. } => (
            vec![PinDef::new("input", "Struct", Any)],
            vec![PinDef::new("out", "Field", Any)],
        ),
        RustMakeEnum { .. } => (
            vec![PinDef::new("payload", "Payload", Any)],
            vec![PinDef::new("out", "Enum", Any)],
        ),
        RustMatchEnum { .. } => (
            vec![
                PinDef::new("exec_in", "In", Exec),
                PinDef::new("value", "Enum", Any),
            ],
            vec![
                PinDef::new("arm_a", "Arm A", Exec),
                PinDef::new("arm_b", "Arm B", Exec),
                PinDef::new("arm_c", "Arm C", Exec),
                PinDef::new("default", "_ Default", Exec),
                PinDef::new("payload", "Payload", Any),
            ],
        ),
        RustMakeTuple => (
            vec![
                PinDef::new("first", "0", Any),
                PinDef::new("second", "1", Any),
            ],
            vec![PinDef::new("out", "(A, B)", Any)],
        ),
        RustBreakTuple => (
            vec![PinDef::new("tuple", "(A, B)", Any)],
            vec![
                PinDef::new("first", "0", Any),
                PinDef::new("second", "1", Any),
            ],
        ),

        // Ownership, Borrowing & Mutability
        RustBorrowRef { .. } => (vec![], vec![PinDef::new("out", "&T", Any)]),
        RustBorrowMut { .. } => (
            vec![
                PinDef::new("exec_in", "In", Exec),
                PinDef::new("new_val", "Mutate", Any),
            ],
            vec![
                PinDef::new("exec_out", "Out", Exec),
                PinDef::new("out", "&mut T", Any),
            ],
        ),
        RustCloneValue => (
            vec![PinDef::new("input", "&T", Any)],
            vec![PinDef::new("out", "Cloned T", Any)],
        ),
        RustMoveValue { .. } => (
            vec![PinDef::new("exec_in", "In", Exec)],
            vec![
                PinDef::new("exec_out", "Out", Exec),
                PinDef::new("out", "Moved T", Any),
            ],
        ),

        // Traits, Interfaces & Generics
        RustCallTraitMethod { .. } => (
            vec![
                PinDef::new("exec_in", "In", Exec),
                PinDef::new("target", "Target", Any),
                PinDef::new("arg", "Arg", Any),
            ],
            vec![
                PinDef::new("exec_out", "Out", Exec),
                PinDef::new("result", "Result", Any),
            ],
        ),
        RustImplementsTrait { .. } => (
            vec![PinDef::new("target", "Target", Any)],
            vec![PinDef::new("out", "Impls", Bool)],
        ),
        RustGenericCast { .. } => (
            vec![PinDef::new("input", "T", Any)],
            vec![PinDef::new("out", "As U", Any)],
        ),

        // Iterators, Vec & HashMap
        RustForEach { .. } => (
            vec![PinDef::new("exec_in", "In", Exec)],
            vec![
                PinDef::new("loop_body", "Loop Body", Exec),
                PinDef::new("completed", "Completed", Exec),
                PinDef::new("element", "Element", Any),
                PinDef::new("index", "Index", Int),
            ],
        ),
        RustVecPop { .. } => (
            vec![PinDef::new("exec_in", "In", Exec)],
            vec![
                PinDef::new("exec_out", "Out", Exec),
                PinDef::new("item", "Option<T>", Any),
            ],
        ),
        RustVecRemove { .. } => (
            vec![
                PinDef::new("exec_in", "In", Exec),
                PinDef::new("index", "Index", Int),
            ],
            vec![
                PinDef::new("exec_out", "Out", Exec),
                PinDef::new("item", "Removed", Any),
            ],
        ),
        RustVecContains { .. } => (
            vec![PinDef::new("item", "Item", Any)],
            vec![PinDef::new("out", "Found", Bool)],
        ),
        RustVecFilterGt { .. } | RustVecMapScale { .. } => {
            (vec![], vec![PinDef::new("out", "Vec<T>", Any)])
        }
        RustMapInsert { .. } => (
            vec![
                PinDef::new("exec_in", "In", Exec),
                PinDef::new("key", "Key", String),
                PinDef::new("value", "Value", Any),
            ],
            vec![PinDef::new("exec_out", "Out", Exec)],
        ),
        RustMapGet { .. } => (
            vec![PinDef::new("key", "Key", String)],
            vec![PinDef::new("out", "Option<V>", Any)],
        ),
        RustMapRemove { .. } => (
            vec![
                PinDef::new("exec_in", "In", Exec),
                PinDef::new("key", "Key", String),
            ],
            vec![PinDef::new("exec_out", "Out", Exec)],
        ),
        RustMapContainsKey { .. } => (
            vec![PinDef::new("key", "Key", String)],
            vec![PinDef::new("out", "Exists", Bool)],
        ),
        RustMapLen { .. } => (vec![], vec![PinDef::new("out", "Len", Int)]),
        RustLoopBreak | RustLoopContinue => (vec![PinDef::new("exec_in", "In", Exec)], vec![]),

        // Bitwise & Advanced Math
        BitAnd | BitOr | BitXor | BitShl | BitShr => (
            vec![PinDef::new("a", "A", Int), PinDef::new("b", "B", Int)],
            vec![PinDef::new("out", "Out", Int)],
        ),
        BitNot => (
            vec![PinDef::new("a", "A", Int)],
            vec![PinDef::new("out", "!A", Int)],
        ),
        MathSqrt | MathFloor | MathCeil | MathRound | MathTan | MathSignum | MathDegToRad
        | MathRadToDeg => (
            vec![PinDef::new("a", "A", Float)],
            vec![PinDef::new("out", "Out", Float)],
        ),
        MathAtan2 => (
            vec![PinDef::new("y", "Y", Float), PinDef::new("x", "X", Float)],
            vec![PinDef::new("out", "Rad", Float)],
        ),
        MathSmoothStep => (
            vec![
                PinDef::new("edge0", "Edge0", Float),
                PinDef::new("edge1", "Edge1", Float),
                PinDef::new("x", "X", Float),
            ],
            vec![PinDef::new("out", "Out", Float)],
        ),
        Vec3Dot => (
            vec![PinDef::new("a", "A", Vec3), PinDef::new("b", "B", Vec3)],
            vec![PinDef::new("out", "Dot", Float)],
        ),
        Vec3Cross | Vec3Reflect | Vec3Project => (
            vec![PinDef::new("a", "A", Vec3), PinDef::new("b", "B", Vec3)],
            vec![PinDef::new("out", "Out", Vec3)],
        ),
        Vec3Length => (
            vec![PinDef::new("a", "A", Vec3)],
            vec![PinDef::new("out", "Len", Float)],
        ),
        QuatFromEuler => (
            vec![PinDef::new("euler", "Yaw/Pitch/Roll", Vec3)],
            vec![PinDef::new("out", "Quat", Any)],
        ),
        QuatMultiply => (
            vec![PinDef::new("a", "Q1", Any), PinDef::new("b", "Q2", Any)],
            vec![PinDef::new("out", "Quat", Any)],
        ),
        QuatSlerp => (
            vec![
                PinDef::new("a", "Q1", Any),
                PinDef::new("b", "Q2", Any),
                PinDef::new("t", "Alpha", Float),
            ],
            vec![PinDef::new("out", "Quat", Any)],
        ),
        QuatRotateVec3 => (
            vec![
                PinDef::new("q", "Quat", Any),
                PinDef::new("v", "Vec3", Vec3),
            ],
            vec![PinDef::new("out", "Rotated", Vec3)],
        ),

        // Advanced String Operations
        StringLen => (
            vec![PinDef::new("s", "Str", String)],
            vec![PinDef::new("out", "Len", Int)],
        ),
        StringSplit { .. } => (
            vec![PinDef::new("s", "Str", String)],
            vec![PinDef::new("out", "Vec<Str>", Any)],
        ),
        StringReplace { .. } | StringToLower | StringToUpper | StringTrim => (
            vec![PinDef::new("s", "Str", String)],
            vec![PinDef::new("out", "Out", String)],
        ),
        StringFormat => (
            vec![
                PinDef::new("template", "Fmt", String),
                PinDef::new("arg", "Arg", Any),
            ],
            vec![PinDef::new("out", "Out", String)],
        ),

        // Engine-Wide APIs
        SampleWindAt => (
            vec![PinDef::new("location", "Pos", Vec3)],
            vec![PinDef::new("out", "Wind", Vec3)],
        ),
        PlaySpatialSound { .. } => (
            vec![
                PinDef::new("exec_in", "In", Exec),
                PinDef::new("location", "Pos", Vec3),
            ],
            vec![PinDef::new("exec_out", "Out", Exec)],
        ),
        GetInputAxis { .. } => (vec![], vec![PinDef::new("out", "Axis", Float)]),
        IsKeyDown { .. } => (vec![], vec![PinDef::new("out", "Down", Bool)]),
        GetDeltaTime | GetGameTime => (vec![], vec![PinDef::new("out", "Sec", Float)]),

        // Pre-Rendered Backgrounds & Fixed Camera (Resident Evil GC Style)
        EventOnCameraZoneChanged => (
            vec![],
            vec![
                PinDef::new("exec_out", "Exec", Exec),
                PinDef::new("zone_id", "ZoneId", String),
                PinDef::new("plate_path", "PlatePath", String),
            ],
        ),
        SetPreRenderedMode { .. } => (
            vec![
                PinDef::new("exec_in", "In", Exec),
                PinDef::new("enabled", "Enabled", Bool),
            ],
            vec![PinDef::new("exec_out", "Out", Exec)],
        ),
        SetPreRenderedPlate { .. } => (
            vec![
                PinDef::new("exec_in", "In", Exec),
                PinDef::new("plate_path", "PlatePath", String),
                PinDef::new("depth_mask_path", "DepthMask", String),
            ],
            vec![PinDef::new("exec_out", "Out", Exec)],
        ),
        AddFixedCameraZone { .. } => (
            vec![
                PinDef::new("exec_in", "In", Exec),
                PinDef::new("trigger_min", "TriggerMin", Vec3),
                PinDef::new("trigger_max", "TriggerMax", Vec3),
                PinDef::new("camera_pos", "CamPos", Vec3),
                PinDef::new("camera_target", "CamTarget", Vec3),
            ],
            vec![PinDef::new("exec_out", "Out", Exec)],
        ),
        SetFixedCamera { .. } => (
            vec![
                PinDef::new("exec_in", "In", Exec),
                PinDef::new("camera_pos", "CamPos", Vec3),
                PinDef::new("camera_target", "CamTarget", Vec3),
                PinDef::new("fov", "FOV", Float),
            ],
            vec![PinDef::new("exec_out", "Out", Exec)],
        ),
        GetActiveCameraZone => (vec![], vec![PinDef::new("out", "ZoneId", String)]),
        IsPlayerInCameraZone { .. } => (
            vec![PinDef::new("zone_id", "ZoneId", String)],
            vec![PinDef::new("out", "Inside", Bool)],
        ),
        SetShadowCatcherOpacity { .. } => (
            vec![
                PinDef::new("exec_in", "In", Exec),
                PinDef::new("opacity", "Opacity", Float),
            ],
            vec![PinDef::new("exec_out", "Out", Exec)],
        ),
        SetZoneLightFlicker { .. } => (
            vec![
                PinDef::new("exec_in", "In", Exec),
                PinDef::new("speed", "Speed", Float),
                PinDef::new("amount", "Amount", Float),
            ],
            vec![PinDef::new("exec_out", "Out", Exec)],
        ),
        TriggerCameraCut { .. } => (
            vec![
                PinDef::new("exec_in", "In", Exec),
                PinDef::new("zone_id", "ZoneId", String),
            ],
            vec![PinDef::new("exec_out", "Out", Exec)],
        ),
        OpenLevelTravel { .. } => (
            vec![
                PinDef::new("exec_in", "In", Exec),
                PinDef::new("level_name", "LevelName", String),
            ],
            vec![PinDef::new("exec_out", "Out", Exec)],
        ),
        LoadStreamLevel { .. } => (
            vec![
                PinDef::new("exec_in", "In", Exec),
                PinDef::new("level_name", "SubLevel", String),
            ],
            vec![PinDef::new("exec_out", "Out", Exec)],
        ),
        UnloadStreamLevel { .. } => (
            vec![
                PinDef::new("exec_in", "In", Exec),
                PinDef::new("level_name", "SubLevel", String),
            ],
            vec![PinDef::new("exec_out", "Out", Exec)],
        ),
        GetGameInstanceVar { .. } => (vec![], vec![PinDef::new("value", "Value", Any)]),
        SetGameInstanceVar { .. } => (
            vec![
                PinDef::new("exec_in", "In", Exec),
                PinDef::new("value", "Value", Any),
            ],
            vec![PinDef::new("exec_out", "Out", Exec)],
        ),
        // Blueprint Interfaces (BPI) & Class Hierarchy
        EventOnInterfaceMessage { .. } => (
            vec![],
            vec![
                PinDef::new("exec_out", "", Exec),
                PinDef::new("sender", "Sender", String),
                PinDef::new("float_val", "Float", Float),
                PinDef::new("string_val", "String", String),
                PinDef::new("vec3_val", "Vec3", Vec3),
                PinDef::new("delegate_out", "", Delegate),
            ],
        ),
        GetSelf => (vec![], vec![PinDef::new("self_ref", "Self", ObjectRef)]),
        GetComponentRef { .. } => (vec![], vec![PinDef::new("component", "Target", ObjectRef)]),
        PlayCutscene { .. } => (
            vec![
                PinDef::new("exec_in", "", Exec),
                PinDef::new("actor", "Cutscene Actor", String),
            ],
            vec![PinDef::new("exec_out", "", Exec)],
        ),
        CreateWidget { .. } => (
            vec![
                PinDef::new("exec_in", "", Exec),
                PinDef::new("widget_class", "Class", String),
            ],
            vec![
                PinDef::new("exec_out", "", Exec),
                PinDef::new("widget", "Return Value", ObjectRef),
            ],
        ),
        AddToViewport { .. } | RemoveFromParent { .. } => (
            vec![
                PinDef::new("exec_in", "", Exec),
                PinDef::new("target", "Target", ObjectRef),
            ],
            vec![PinDef::new("exec_out", "", Exec)],
        ),
        SetShowMouseCursor { .. } => (
            vec![
                PinDef::new("exec_in", "", Exec),
                PinDef::new("show", "Show Mouse Cursor", Bool),
            ],
            vec![PinDef::new("exec_out", "", Exec)],
        ),
        LevelActorRef { .. } => (vec![], vec![PinDef::new("out", "", ObjectRef)]),
        GetTargetProperty { value_type, .. } => (
            vec![PinDef::new("target", "Target", ObjectRef)],
            vec![PinDef::new("value", "Value", *value_type)],
        ),
        SetTargetProperty { value_type, .. } => (
            vec![
                PinDef::new("exec_in", "", Exec),
                PinDef::new("target", "Target", ObjectRef),
                PinDef::new("value", "New Value", *value_type),
            ],
            vec![PinDef::new("exec_out", "", Exec)],
        ),
        CallDispatcher { .. } => (
            vec![
                PinDef::new("exec_in", "In", Exec),
                PinDef::new("float_val", "Float", Float),
                PinDef::new("string_val", "String", String),
                PinDef::new("vec3_val", "Vec3", Vec3),
            ],
            vec![PinDef::new("exec_out", "Out", Exec)],
        ),
        BindEventToDispatcher { .. } | UnbindEventFromDispatcher { .. } => (
            vec![
                PinDef::new("exec_in", "", Exec),
                PinDef::new("target", "Target BP", String),
                PinDef::new("event_delegate", "Event", Delegate),
            ],
            vec![PinDef::new("exec_out", "", Exec)],
        ),
        UnbindAllFromDispatcher { .. } => (
            vec![
                PinDef::new("exec_in", "In", Exec),
                PinDef::new("target", "Target BP", String),
            ],
            vec![PinDef::new("exec_out", "Out", Exec)],
        ),
        SendInterfaceMessage { .. } => (
            vec![
                PinDef::new("exec_in", "In", Exec),
                PinDef::new("target", "Target Actor", String),
                PinDef::new("float_val", "Float", Float),
                PinDef::new("string_val", "String", String),
                PinDef::new("vec3_val", "Vec3", Vec3),
            ],
            vec![
                PinDef::new("exec_out", "Out", Exec),
                PinDef::new("handled", "Implemented", Bool),
            ],
        ),
        DoesImplementInterface { .. } => (
            vec![PinDef::new("target", "Target Actor", String)],
            vec![PinDef::new("out", "Implements", Bool)],
        ),
        CastToClass { .. } => (
            vec![
                PinDef::new("exec_in", "In", Exec),
                PinDef::new("target", "Actor", String),
            ],
            vec![
                PinDef::new("cast_ok", "Cast Succeeded", Exec),
                PinDef::new("cast_fail", "Cast Failed", Exec),
                PinDef::new("actor_out", "As Class", String),
            ],
        ),
        // Game-Dev Optimized Rust Nodes
        GameFindNearestActorByTag { .. } => (
            vec![PinDef::new("origin", "From Pos", Vec3)],
            vec![
                PinDef::new("found", "Found", Bool),
                PinDef::new("actor_name", "Actor", String),
                PinDef::new("location", "Location", Vec3),
                PinDef::new("distance", "Distance", Float),
            ],
        ),
        GameCheckLineOfSight { .. } => (
            vec![PinDef::new("max_dist", "MaxDist", Float)],
            vec![
                PinDef::new("visible", "In Sight", Bool),
                PinDef::new("distance", "Distance", Float),
            ],
        ),
        GameEvaluateDecisionAsset { .. } => (
            vec![],
            vec![
                PinDef::new("valid", "Asset Valid", Bool),
                PinDef::new("action_id", "Selected Action", String),
                PinDef::new("priority", "Priority", Int),
                PinDef::new("next_state", "Next State", String),
            ],
        ),
        GameSmoothDampVec3 { .. } => (
            vec![
                PinDef::new("current", "Current", Vec3),
                PinDef::new("target", "Target", Vec3),
                PinDef::new("speed", "Speed", Float),
            ],
            vec![PinDef::new("out", "Smoothed", Vec3)],
        ),
        GameCooldownGate { .. } => (
            vec![
                PinDef::new("exec_in", "In", Exec),
                PinDef::new("reset", "Reset", Exec),
            ],
            vec![
                PinDef::new("ready", "Ready", Exec),
                PinDef::new("cooling", "On Cooldown", Exec),
                PinDef::new("remaining", "Remaining (s)", Float),
            ],
        ),
        GameWeightedRandom => (
            vec![
                PinDef::new("w0", "Weight 0", Float),
                PinDef::new("w1", "Weight 1", Float),
                PinDef::new("w2", "Weight 2", Float),
            ],
            vec![PinDef::new("index", "Chosen Index", Int)],
        ),
        GameApplyArmorDamage { .. } => (
            vec![
                PinDef::new("raw_damage", "Raw Damage", Float),
                PinDef::new("crit_mult", "Crit Mult", Float),
            ],
            vec![PinDef::new("final_damage", "Final Damage", Float)],
        ),
        GamePredictInterceptPos { .. } => (
            vec![
                PinDef::new("shooter", "Shooter Pos", Vec3),
                PinDef::new("target_pos", "Target Pos", Vec3),
                PinDef::new("target_vel", "Target Vel", Vec3),
            ],
            vec![PinDef::new("aim_pos", "Intercept Pos", Vec3)],
        ),
        GameHasGameplayTag { .. } => (
            vec![PinDef::new("entity", "Actor", String)],
            vec![PinDef::new("out", "Has Tag", Bool)],
        ),

        // Advanced VFX Engine Blueprint Nodes (§14)
        SpawnVfx { .. } => (
            vec![PinDef::new("exec_in", "In", Exec)],
            vec![
                PinDef::new("exec_out", "Out", Exec),
                PinDef::new("tag_out", "Tag", String),
            ],
        ),
        SpawnVfxAttached { .. } => (
            vec![
                PinDef::new("exec_in", "In", Exec),
                PinDef::new("offset", "Offset", Vec3),
            ],
            vec![
                PinDef::new("exec_out", "Out", Exec),
                PinDef::new("tag_out", "Tag", String),
            ],
        ),
        SpawnVfxAtLocation { .. } | SpawnVfxComposition { .. } => (
            vec![
                PinDef::new("exec_in", "In", Exec),
                PinDef::new("location", "Location", Vec3),
                PinDef::new("scale", "Scale", Float),
            ],
            vec![PinDef::new("exec_out", "Out", Exec)],
        ),
        SetVfxParameter { .. } | SetVfxIntensity { .. } | SetVfxScale { .. } => (
            vec![
                PinDef::new("exec_in", "In", Exec),
                PinDef::new("value", "Value", Float),
            ],
            vec![PinDef::new("exec_out", "Out", Exec)],
        ),
        SetVfxColor { .. } => (
            vec![
                PinDef::new("exec_in", "In", Exec),
                PinDef::new("rgb", "Color RGB", Vec3),
                PinDef::new("alpha", "Alpha", Float),
            ],
            vec![PinDef::new("exec_out", "Out", Exec)],
        ),
        SetVfxDirection { .. } => (
            vec![
                PinDef::new("exec_in", "In", Exec),
                PinDef::new("direction", "Direction", Vec3),
            ],
            vec![PinDef::new("exec_out", "Out", Exec)],
        ),
        TriggerVfxBurst { .. } => (
            vec![
                PinDef::new("exec_in", "In", Exec),
                PinDef::new("count", "Count", Int),
            ],
            vec![PinDef::new("exec_out", "Out", Exec)],
        ),
        AttachVfxToSocket { .. } => (
            vec![
                PinDef::new("exec_in", "In", Exec),
                PinDef::new("offset", "Local Offset", Vec3),
            ],
            vec![PinDef::new("exec_out", "Out", Exec)],
        ),
        GetVfxStatus { .. } => (
            vec![],
            vec![
                PinDef::new("active", "Is Active", Bool),
                PinDef::new("particles", "Particles", Int),
            ],
        ),
        GasGetAttribute { .. } => (
            vec![PinDef::new("entity", "Actor", String)],
            vec![PinDef::new("value", "Value", Float)],
        ),
        GasSetAttributeBase { .. } => (
            vec![
                PinDef::new("exec_in", "In", Exec),
                PinDef::new("value", "Value", Float),
            ],
            vec![PinDef::new("exec_out", "Out", Exec)],
        ),
        GasActivateAbility { .. } => (
            vec![PinDef::new("exec_in", "In", Exec)],
            vec![
                PinDef::new("exec_out", "Out", Exec),
                PinDef::new("activated", "Activated", Bool),
            ],
        ),
        GasApplyEffect { .. } => (
            vec![
                PinDef::new("exec_in", "In", Exec),
                PinDef::new("magnitude", "Magnitude", Float),
            ],
            vec![PinDef::new("exec_out", "Out", Exec)],
        ),
        GasAddGameplayTag { .. }
        | GasRemoveGameplayTag { .. }
        | InventoryGiveItem { .. }
        | InventoryEquipItem { .. }
        | InteractionTrigger { .. } => (
            vec![PinDef::new("exec_in", "In", Exec)],
            vec![PinDef::new("exec_out", "Out", Exec)],
        ),
        FactionGetAttitude { .. } => (
            vec![],
            vec![
                PinDef::new("attitude", "Attitude", String),
                PinDef::new("is_hostile", "Is Hostile", Bool),
            ],
        ),
        _ => {
            if let Some(pair) = crate::math_transform::math_transform_pins(kind) {
                return pair;
            }
            if let Some(pair) = crate::ue5_core_nodes::ue5_core_pins(kind) {
                return pair;
            }
            (
                vec![PinDef::new("exec_in", "In", Exec)],
                vec![PinDef::new("exec_out", "Out", Exec)],
            )
        }
    }
}
