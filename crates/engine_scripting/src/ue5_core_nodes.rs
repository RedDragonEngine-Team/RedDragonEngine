//! Essential Unreal Engine 5 Core Blueprint Nodes (`ue5_core_nodes.rs`).
//!
//! Provides complete, UE5-authentic implementations for:
//! - Validation: `IsValid` (Exec branch), `IsValidPure` (Bool)
//! - Advanced Flow: `DoN`, `MultiGate`, `RetriggerableDelay`, `ForEachLoop`
//! - Gameplay Statics & World Queries: `GetPlayerCharacter`, `GetPlayerController`, `GetGameMode`,
//!   `GetGameInstance`, `GetAllActorsOfClass`, `GetAllActorsWithTag`, `ActorHasTag`, `AddActorTag`,
//!   `RemoveActorTag`, `GetWorldDeltaSeconds`, `GetTimeSeconds`, `SetGamePaused`, `SetGlobalTimeDilation`
//! - Timers: `SetTimerByEvent`, `ClearTimer`
//! - Arrays: `ArrayContains`, `ArrayFind`, `ArrayRemoveIndex`, `ArrayLastIndex`
//! - Strings: `StringLen`, `StringToUpper`, `StringToLower`, `StringReplace`, `StringSplit`
//! - Utilities: `RandomBool`, `RandomBoolWithWeight`, `NearlyEqualFloat`, `InRangeFloat`, `ClampInt`

use crate::nodes::{BlueprintNodeKind, PinDef, PinType};
use crate::{BlueprintGraph, NodeId};
use engine_core::EngineContext;
use serde_json::{json, Value};

/// Checks if an object/actor/component/widget reference string is valid in the active world or Blueprint.
pub fn is_reference_valid(bp: &BlueprintGraph, target: &str, ctx: &EngineContext) -> bool {
    let t = target.trim();
    if t.is_empty() || t.eq_ignore_ascii_case("none") || t.eq_ignore_ascii_case("null") {
        return false;
    }
    if bp.components.iter().any(|c| c.name == t && c.visible) {
        return true;
    }
    if t.starts_with("WBP_") || t == "GameInstance" {
        return true;
    }
    if let Some(ent) = ctx.world.read().find_by_name(t) {
        return ent.active;
    }
    if ctx.classes.read().classes.contains_key(t) {
        return true;
    }
    false
}

/// Pin definitions for all UE5 Core Utility, Flow, World, Array, String & Timer nodes.
pub(crate) fn ue5_core_pins(kind: &BlueprintNodeKind) -> Option<(Vec<PinDef>, Vec<PinDef>)> {
    use BlueprintNodeKind::*;
    use PinType::*;
    let pair = match kind {
        // ── Validation ──
        IsValid => (
            vec![
                PinDef::new("exec_in", "", Exec),
                PinDef::new("object", "Input Object", ObjectRef),
            ],
            vec![
                PinDef::new("is_valid", "Is Valid", Exec),
                PinDef::new("is_not_valid", "Is Not Valid", Exec),
            ],
        ),
        IsValidPure => (
            vec![PinDef::new("object", "Input Object", ObjectRef)],
            vec![PinDef::new("out", "Return Value", Bool)],
        ),

        // ── Advanced Flow Control ──
        DoN { .. } => (
            vec![
                PinDef::new("exec_in", "Enter", Exec),
                PinDef::new("n", "N", Int),
                PinDef::new("reset", "Reset", Exec),
            ],
            vec![
                PinDef::new("exec_out", "Exit", Exec),
                PinDef::new("counter", "Counter", Int),
            ],
        ),
        MultiGate { .. } => (
            vec![
                PinDef::new("exec_in", "Enter", Exec),
                PinDef::new("reset", "Reset", Exec),
            ],
            vec![
                PinDef::new("out_0", "Out 0", Exec),
                PinDef::new("out_1", "Out 1", Exec),
                PinDef::new("out_2", "Out 2", Exec),
                PinDef::new("out_3", "Out 3", Exec),
            ],
        ),
        RetriggerableDelay { .. } => (
            vec![
                PinDef::new("exec_in", "", Exec),
                PinDef::new("duration", "Duration", Float),
            ],
            vec![PinDef::new("completed", "Completed", Exec)],
        ),
        ForEachLoop { .. } => (
            vec![PinDef::new("exec_in", "", Exec)],
            vec![
                PinDef::new("loop_body", "Loop Body", Exec),
                PinDef::new("element", "Array Element", Any),
                PinDef::new("index", "Array Index", Int),
                PinDef::new("completed", "Completed", Exec),
            ],
        ),

        // ── Gameplay Statics & World Queries ──
        GetPlayerCharacter => (vec![], vec![PinDef::new("out", "Return Value", ObjectRef)]),
        GetPlayerController => (vec![], vec![PinDef::new("out", "Return Value", ObjectRef)]),
        GetGameMode => (vec![], vec![PinDef::new("out", "Return Value", ObjectRef)]),
        GetGameInstance => (vec![], vec![PinDef::new("out", "Return Value", ObjectRef)]),
        GetAllActorsOfClass { .. } | GetAllActorsWithTag { .. } => (
            vec![PinDef::new("exec_in", "", Exec)],
            vec![
                PinDef::new("exec_out", "", Exec),
                PinDef::new("count", "Count", Int),
                PinDef::new("first_actor", "First Actor", ObjectRef),
            ],
        ),
        ActorHasTag { .. } => (
            vec![
                PinDef::new("target", "Target", ObjectRef),
                PinDef::new("tag", "Tag", String),
            ],
            vec![PinDef::new("out", "Return Value", Bool)],
        ),
        AddActorTag { .. } | RemoveActorTag { .. } => (
            vec![
                PinDef::new("exec_in", "", Exec),
                PinDef::new("target", "Target", ObjectRef),
                PinDef::new("tag", "Tag", String),
            ],
            vec![PinDef::new("exec_out", "", Exec)],
        ),
        GetWorldDeltaSeconds | GetTimeSeconds => {
            (vec![], vec![PinDef::new("out", "Return Value", Float)])
        }
        SetGamePaused { .. } => (
            vec![
                PinDef::new("exec_in", "", Exec),
                PinDef::new("paused", "Paused", Bool),
            ],
            vec![PinDef::new("exec_out", "", Exec)],
        ),
        SetGlobalTimeDilation { .. } => (
            vec![
                PinDef::new("exec_in", "", Exec),
                PinDef::new("dilation", "Time Dilation", Float),
            ],
            vec![PinDef::new("exec_out", "", Exec)],
        ),

        // ── Timers (Full UE5 Timer Manager / FTimerHandle Suite) ──
        SetTimerByEvent { .. } => (
            vec![
                PinDef::new("exec_in", "", Exec),
                PinDef::new("event_delegate", "Event", Delegate),
                PinDef::new("time", "Time", Float),
                PinDef::new("looping", "Looping", Bool),
                PinDef::new("max_once_per_frame", "Max Once Per Frame", Bool),
                PinDef::new("initial_start_delay", "Initial Start Delay", Float),
                PinDef::new(
                    "initial_start_delay_variance",
                    "Initial Start Delay Variance",
                    Float,
                ),
            ],
            vec![
                PinDef::new("exec_out", "", Exec),
                PinDef::new("handle", "Return Value", String),
            ],
        ),
        SetTimerByFunctionName { .. } => (
            vec![
                PinDef::new("exec_in", "", Exec),
                PinDef::new("function_name", "Function Name", String),
                PinDef::new("time", "Time", Float),
                PinDef::new("looping", "Looping", Bool),
                PinDef::new("max_once_per_frame", "Max Once Per Frame", Bool),
                PinDef::new("initial_start_delay", "Initial Start Delay", Float),
                PinDef::new(
                    "initial_start_delay_variance",
                    "Initial Start Delay Variance",
                    Float,
                ),
            ],
            vec![
                PinDef::new("exec_out", "", Exec),
                PinDef::new("handle", "Return Value", String),
            ],
        ),
        ClearTimer { .. } | PauseTimerByHandle { .. } | UnPauseTimerByHandle { .. } => (
            vec![
                PinDef::new("exec_in", "", Exec),
                PinDef::new("handle", "Handle", String),
            ],
            vec![PinDef::new("exec_out", "", Exec)],
        ),
        IsTimerActiveByHandle { .. }
        | IsTimerPausedByHandle { .. }
        | TimerExistsByHandle { .. } => (
            vec![PinDef::new("handle", "Handle", String)],
            vec![PinDef::new("out", "Return Value", Bool)],
        ),
        GetTimerElapsedTimeByHandle { .. } | GetTimerRemainingTimeByHandle { .. } => (
            vec![PinDef::new("handle", "Handle", String)],
            vec![PinDef::new("out", "Return Value", Float)],
        ),
        InvalidateTimerHandle => (
            vec![
                PinDef::new("exec_in", "", Exec),
                PinDef::new("handle", "Handle", String),
            ],
            vec![
                PinDef::new("exec_out", "", Exec),
                PinDef::new("handle", "Return Value", String),
            ],
        ),

        // ── UE5 Enhanced Input System ──
        EventEnhancedInput { .. } => (
            vec![],
            vec![
                PinDef::new("delegate_out", "", Delegate),
                PinDef::new("triggered", "Triggered", Exec),
                PinDef::new("started", "Started", Exec),
                PinDef::new("ongoing", "Ongoing", Exec),
                PinDef::new("canceled", "Canceled", Exec),
                PinDef::new("completed", "Completed", Exec),
                PinDef::new("action_value", "Action Value", Vec3),
                PinDef::new("value_x", "Value X", Float),
                PinDef::new("value_y", "Value Y", Float),
                PinDef::new("value_bool", "Value Bool", Bool),
                PinDef::new("elapsed", "Elapsed Seconds", Float),
                PinDef::new("triggered_secs", "Triggered Seconds", Float),
            ],
        ),
        AddMappingContext { .. } => (
            vec![
                PinDef::new("exec_in", "", Exec),
                PinDef::new("context", "Mapping Context", String),
                PinDef::new("priority", "Priority", Int),
            ],
            vec![PinDef::new("exec_out", "", Exec)],
        ),
        RemoveMappingContext { .. } => (
            vec![
                PinDef::new("exec_in", "", Exec),
                PinDef::new("context", "Mapping Context", String),
            ],
            vec![PinDef::new("exec_out", "", Exec)],
        ),
        ClearAllMappingContexts => (
            vec![PinDef::new("exec_in", "", Exec)],
            vec![PinDef::new("exec_out", "", Exec)],
        ),
        HasMappingContext { .. } => (
            vec![PinDef::new("context", "Mapping Context", String)],
            vec![PinDef::new("out", "Return Value", Bool)],
        ),
        GetInputActionValue { .. } => (
            vec![PinDef::new("action", "Input Action", String)],
            vec![
                PinDef::new("action_value", "Action Value", Vec3),
                PinDef::new("value_x", "X", Float),
                PinDef::new("value_y", "Y", Float),
                PinDef::new("value_bool", "Bool", Bool),
                PinDef::new("is_triggered", "Is Triggered", Bool),
            ],
        ),
        RebindInputAction { .. } => (
            vec![
                PinDef::new("exec_in", "", Exec),
                PinDef::new("new_key", "New Key", String),
            ],
            vec![PinDef::new("exec_out", "", Exec)],
        ),
        InjectInputForAction { .. } => (
            vec![
                PinDef::new("exec_in", "", Exec),
                PinDef::new("value", "Value", Vec3),
            ],
            vec![PinDef::new("exec_out", "", Exec)],
        ),
        SetInputSensitivity { .. } => (
            vec![
                PinDef::new("exec_in", "", Exec),
                PinDef::new("sensitivity", "Sensitivity", Float),
            ],
            vec![PinDef::new("exec_out", "", Exec)],
        ),
        SetInputDeadzone { .. } => (
            vec![
                PinDef::new("exec_in", "", Exec),
                PinDef::new("deadzone", "DeadZone", Float),
            ],
            vec![PinDef::new("exec_out", "", Exec)],
        ),
        ResetInputRebindings => (
            vec![PinDef::new("exec_in", "", Exec)],
            vec![PinDef::new("exec_out", "", Exec)],
        ),
        GetActiveMappingContexts => (vec![], vec![PinDef::new("out", "Active Contexts", String)]),

        // ── Extended Array Utilities ──
        ArrayContains { .. } => (
            vec![PinDef::new("item", "Item To Find", Any)],
            vec![PinDef::new("out", "Return Value", Bool)],
        ),
        ArrayFind { .. } => (
            vec![PinDef::new("item", "Item To Find", Any)],
            vec![PinDef::new("out", "Index", Int)],
        ),
        ArrayRemoveIndex { .. } => (
            vec![
                PinDef::new("exec_in", "", Exec),
                PinDef::new("index", "Index", Int),
            ],
            vec![PinDef::new("exec_out", "", Exec)],
        ),
        ArrayLastIndex { .. } => (vec![], vec![PinDef::new("out", "Last Index", Int)]),

        // ── Math / Logic / Random Helpers ──
        RandomBool => (vec![], vec![PinDef::new("out", "Return Value", Bool)]),
        RandomBoolWithWeight { .. } => (
            vec![PinDef::new("weight", "Weight", Float)],
            vec![PinDef::new("out", "Return Value", Bool)],
        ),
        NearlyEqualFloat { .. } => (
            vec![
                PinDef::new("a", "A", Float),
                PinDef::new("b", "B", Float),
                PinDef::new("tolerance", "Error Tolerance", Float),
            ],
            vec![PinDef::new("out", "Return Value", Bool)],
        ),
        InRangeFloat { .. } => (
            vec![
                PinDef::new("value", "Value", Float),
                PinDef::new("min", "Min", Float),
                PinDef::new("max", "Max", Float),
            ],
            vec![PinDef::new("out", "Return Value", Bool)],
        ),
        ClampInt { .. } => (
            vec![
                PinDef::new("value", "Value", Int),
                PinDef::new("min", "Min", Int),
                PinDef::new("max", "Max", Int),
            ],
            vec![PinDef::new("out", "Return Value", Int)],
        ),
        _ => return None,
    };
    Some(pair)
}

/// Evaluates pure UE5 Core Utility, World Query, Array, String & Random nodes.
pub(crate) fn eval_ue5_core_pure(
    bp: &crate::runtime::PureEvaluation<'_>,
    node_id: NodeId,
    kind: &BlueprintNodeKind,
    from_pin: &str,
    ctx: &EngineContext,
) -> Option<Value> {
    use BlueprintNodeKind::*;
    match kind {
        IsValidPure => {
            let obj = bp.eval_string_input(node_id, "object", ctx);
            Some(json!(is_reference_valid(bp.graph, &obj, ctx)))
        }
        DoN { .. } => {
            let c = bp
                .graph
                .variables
                .get(&format!("__don_cnt_{}", node_id))
                .and_then(|v| v.as_i64())
                .unwrap_or(0);
            Some(json!(c))
        }
        ForEachLoop { .. } => match from_pin {
            "index" => bp
                .graph
                .variables
                .get(&format!("__fe_idx_{}", node_id))
                .cloned()
                .or_else(|| Some(json!(0))),
            _ => bp
                .graph
                .variables
                .get(&format!("__fe_elem_{}", node_id))
                .cloned(),
        },
        GetPlayerCharacter => {
            let w = ctx.world.read();
            let name = w
                .find_by_name("Remy_Player")
                .or_else(|| {
                    w.entities
                        .values()
                        .find(|e| e.active && e.tags.contains("Player"))
                })
                .map(|e| e.name.clone())
                .unwrap_or_else(|| "Remy_Player".into());
            Some(json!(name))
        }
        GetPlayerController => Some(json!("BP_PlayerController")),
        GetGameMode => Some(json!("BP_HorrorGameMode")),
        GetGameInstance => Some(json!("GameInstance")),
        GetAllActorsOfClass { .. } | GetAllActorsWithTag { .. } => match from_pin {
            "first_actor" => bp
                .graph
                .variables
                .get(&format!("__q_first_{}", node_id))
                .cloned()
                .or_else(|| Some(json!(""))),
            _ => bp
                .graph
                .variables
                .get(&format!("__q_cnt_{}", node_id))
                .cloned()
                .or_else(|| Some(json!(0))),
        },
        ActorHasTag { entity_name, tag } => {
            let t_in = bp.eval_string_input(node_id, "target", ctx);
            let target = if t_in.is_empty() {
                entity_name.as_str()
            } else {
                t_in.as_str()
            };
            let tag_in = bp.eval_string_input(node_id, "tag", ctx);
            let check_tag = if tag_in.is_empty() {
                tag.as_str()
            } else {
                tag_in.as_str()
            };
            let has = ctx
                .world
                .read()
                .find_by_name(target)
                .map(|e| e.tags.contains(check_tag))
                .unwrap_or(false);
            Some(json!(has))
        }
        GetWorldDeltaSeconds => Some(json!(bp.graph.last_dt as f64)),
        GetTimeSeconds => {
            let secs = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs_f64() % 100_000.0)
                .unwrap_or(0.0);
            Some(json!(secs))
        }
        SetTimerByEvent { event_name, .. } => {
            if let Some(h) = bp.graph.last_timer_handles.get(&node_id) {
                Some(json!(h))
            } else {
                Some(json!(event_name))
            }
        }
        SetTimerByFunctionName { function_name, .. } => {
            if let Some(h) = bp.graph.last_timer_handles.get(&node_id) {
                Some(json!(h))
            } else {
                Some(json!(function_name))
            }
        }
        InvalidateTimerHandle => Some(json!("")),
        EventEnhancedInput { action_name } => {
            if from_pin == "delegate_out" {
                return Some(json!(format!("EnhancedInput:{action_name}")));
            }
            let payload = |state: &engine_core::enhanced_input::ActionInstanceState| {
                (
                    state.value.as_vec3(),
                    state.value.as_bool(),
                    state.elapsed_seconds,
                    state.triggered_seconds,
                )
            };
            let (v, pressed, elapsed, triggered) = if let Some(state) = bp
                .graph
                .enhanced_input_event
                .as_ref()
                .filter(|state| state.action_name == *action_name)
            {
                payload(state)
            } else {
                ctx.enhanced_input
                    .read()
                    .action_state(action_name)
                    .map(payload)
                    .unwrap_or_default()
            };
            match from_pin {
                "action_value" => Some(json!([v.x, v.y, v.z])),
                "value_x" => Some(json!(v.x as f64)),
                "value_y" => Some(json!(v.y as f64)),
                "value_bool" => Some(json!(pressed)),
                "elapsed" => Some(json!(elapsed as f64)),
                "triggered_secs" => Some(json!(triggered as f64)),
                _ => Some(json!([v.x, v.y, v.z])),
            }
        }
        HasMappingContext { context_name } => {
            let c_in = bp.eval_string_input(node_id, "context", ctx);
            let target = if c_in.is_empty() {
                context_name.as_str()
            } else {
                c_in.as_str()
            };
            Some(json!(ctx.enhanced_input.read().has_mapping_context(target)))
        }
        GetInputActionValue { action_name } => {
            let a_in = bp.eval_string_input(node_id, "action", ctx);
            let target = if a_in.is_empty() {
                action_name.as_str()
            } else {
                a_in.as_str()
            };
            let ei = ctx.enhanced_input.read();
            let st = ei.action_state(target);
            let v = st.map(|s| s.value.as_vec3()).unwrap_or(glam::Vec3::ZERO);
            match from_pin {
                "value_x" => Some(json!(v.x as f64)),
                "value_y" => Some(json!(v.y as f64)),
                "value_bool" => Some(json!(st.map(|s| s.value.as_bool()).unwrap_or(false))),
                "is_triggered" => Some(json!(st.map(|s| s.is_triggered).unwrap_or(false))),
                _ => Some(json!([v.x, v.y, v.z])),
            }
        }
        GetActiveMappingContexts => {
            let list: Vec<String> = ctx
                .enhanced_input
                .read()
                .active_contexts
                .iter()
                .map(|(n, p)| format!("{}(P{})", n, p))
                .collect();
            Some(json!(list.join(", ")))
        }
        IsTimerActiveByHandle { event_name } => {
            let h_in = bp.eval_string_input(node_id, "handle", ctx);
            let key = if h_in.is_empty() {
                event_name.as_str()
            } else {
                h_in.as_str()
            };
            let active = find_timer_key(bp.graph, key)
                .and_then(|k| bp.graph.active_timers.get(&k))
                .map(|t| !t.paused)
                .unwrap_or(false);
            Some(json!(active))
        }
        IsTimerPausedByHandle { event_name } => {
            let h_in = bp.eval_string_input(node_id, "handle", ctx);
            let key = if h_in.is_empty() {
                event_name.as_str()
            } else {
                h_in.as_str()
            };
            let paused = find_timer_key(bp.graph, key)
                .and_then(|k| bp.graph.active_timers.get(&k))
                .map(|t| t.paused)
                .unwrap_or(false);
            Some(json!(paused))
        }
        TimerExistsByHandle { event_name } => {
            let h_in = bp.eval_string_input(node_id, "handle", ctx);
            let key = if h_in.is_empty() {
                event_name.as_str()
            } else {
                h_in.as_str()
            };
            let exists = find_timer_key(bp.graph, key).is_some();
            Some(json!(exists))
        }
        GetTimerElapsedTimeByHandle { event_name } => {
            let h_in = bp.eval_string_input(node_id, "handle", ctx);
            let key = if h_in.is_empty() {
                event_name.as_str()
            } else {
                h_in.as_str()
            };
            let elapsed = find_timer_key(bp.graph, key)
                .and_then(|k| bp.graph.active_timers.get(&k))
                .map(|t| t.elapsed as f64)
                .unwrap_or(-1.0);
            Some(json!(elapsed))
        }
        GetTimerRemainingTimeByHandle { event_name } => {
            let h_in = bp.eval_string_input(node_id, "handle", ctx);
            let key = if h_in.is_empty() {
                event_name.as_str()
            } else {
                h_in.as_str()
            };
            let rem = find_timer_key(bp.graph, key)
                .and_then(|k| bp.graph.active_timers.get(&k))
                .map(|t| t.remaining.max(0.0) as f64)
                .unwrap_or(-1.0);
            Some(json!(rem))
        }
        ArrayContains { array_var } => {
            let item = bp.eval_data_input(node_id, "item", ctx)?;
            let found = bp
                .graph
                .variables
                .get(array_var)
                .and_then(|v| v.as_array())
                .map(|a| a.contains(&item))
                .unwrap_or(false);
            Some(json!(found))
        }
        ArrayFind { array_var } => {
            let item = bp.eval_data_input(node_id, "item", ctx)?;
            let idx = bp
                .graph
                .variables
                .get(array_var)
                .and_then(|v| v.as_array())
                .and_then(|a| a.iter().position(|x| x == &item))
                .map(|i| i as i64)
                .unwrap_or(-1);
            Some(json!(idx))
        }
        ArrayLastIndex { array_var } => {
            let last = bp
                .graph
                .variables
                .get(array_var)
                .and_then(|v| v.as_array())
                .map(|a| a.len() as i64 - 1)
                .unwrap_or(-1);
            Some(json!(last))
        }
        RandomBool => {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.subsec_nanos())
                .unwrap_or(0);
            Some(json!((nanos ^ (node_id.as_u128() as u32)) & 1 == 1))
        }
        RandomBoolWithWeight { weight } => {
            let w = bp
                .eval_data_input(node_id, "weight", ctx)
                .and_then(|v| v.as_f64())
                .unwrap_or(*weight as f64)
                .clamp(0.0, 1.0);
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.subsec_nanos())
                .unwrap_or(0);
            let r =
                ((nanos.wrapping_mul(1664525).wrapping_add(1013904223)) % 10_000) as f64 / 10_000.0;
            Some(json!(r < w))
        }
        NearlyEqualFloat { tolerance } => {
            let a = bp
                .eval_data_input(node_id, "a", ctx)
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0);
            let b = bp
                .eval_data_input(node_id, "b", ctx)
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0);
            let tol = bp
                .eval_data_input(node_id, "tolerance", ctx)
                .and_then(|v| v.as_f64())
                .unwrap_or(*tolerance)
                .abs();
            Some(json!((a - b).abs() <= tol))
        }
        InRangeFloat {
            min,
            max,
            inclusive,
        } => {
            let v = bp
                .eval_data_input(node_id, "value", ctx)
                .and_then(|x| x.as_f64())
                .unwrap_or(0.0);
            let mn = bp
                .eval_data_input(node_id, "min", ctx)
                .and_then(|x| x.as_f64())
                .unwrap_or(*min);
            let mx = bp
                .eval_data_input(node_id, "max", ctx)
                .and_then(|x| x.as_f64())
                .unwrap_or(*max);
            let ok = if *inclusive {
                v >= mn && v <= mx
            } else {
                v > mn && v < mx
            };
            Some(json!(ok))
        }
        ClampInt { min, max } => {
            let v = bp
                .eval_data_input(node_id, "value", ctx)
                .and_then(|x| x.as_i64())
                .unwrap_or(0);
            let mn = bp
                .eval_data_input(node_id, "min", ctx)
                .and_then(|x| x.as_i64())
                .unwrap_or(*min);
            let mx = bp
                .eval_data_input(node_id, "max", ctx)
                .and_then(|x| x.as_i64())
                .unwrap_or(*max);
            Some(json!(v.clamp(mn, mx.max(mn))))
        }
        _ => None,
    }
}

/// Executes impure UE5 Core Flow, Validation, World Query, Array & Timer nodes.
pub(crate) fn exec_ue5_core_node(
    bp: &mut BlueprintGraph,
    id: NodeId,
    kind: &BlueprintNodeKind,
    dt: f32,
    ctx: &EngineContext,
    steps: &mut usize,
) -> bool {
    use BlueprintNodeKind::*;
    match kind {
        IsValid => {
            let obj = bp.eval_string_input(id, "object", ctx);
            if is_reference_valid(bp, &obj, ctx) {
                bp.exec_from_pin(id, "is_valid", dt, ctx, steps);
            } else {
                bp.exec_from_pin(id, "is_not_valid", dt, ctx, steps);
            }
            true
        }
        DoN { n } => {
            let limit = bp
                .eval_data_input(id, "n", ctx)
                .and_then(|v| v.as_i64())
                .unwrap_or(*n)
                .max(0);
            let key = format!("__don_cnt_{}", id);
            let cur = bp.variables.get(&key).and_then(|v| v.as_i64()).unwrap_or(0);
            if cur < limit {
                bp.variables.insert(key, json!(cur + 1));
                bp.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            true
        }
        MultiGate {
            start_index,
            is_loop,
        } => {
            let key = format!("__mg_idx_{}", id);
            let cur = bp
                .variables
                .get(&key)
                .and_then(|v| v.as_i64())
                .unwrap_or(*start_index);
            if cur >= 0 && cur < 4 {
                let next = if cur + 1 >= 4 {
                    if *is_loop {
                        0
                    } else {
                        4
                    }
                } else {
                    cur + 1
                };
                bp.variables.insert(key, json!(next));
                let pin = match cur {
                    0 => "out_0",
                    1 => "out_1",
                    2 => "out_2",
                    _ => "out_3",
                };
                bp.exec_from_pin(id, pin, dt, ctx, steps);
            }
            true
        }
        RetriggerableDelay { seconds } => {
            let dur = bp
                .eval_data_input(id, "duration", ctx)
                .and_then(|v| v.as_f64())
                .unwrap_or(*seconds as f64) as f32;
            let key = format!("__rdelay_{}", id);
            let rem = bp
                .variables
                .get(&key)
                .and_then(|v| v.as_f64())
                .unwrap_or(dur as f64) as f32
                - dt.max(0.0);
            if rem <= 0.0 {
                bp.variables.insert(key, json!(dur));
                bp.exec_from_pin(id, "completed", dt, ctx, steps);
            } else {
                bp.variables.insert(key, json!(rem));
            }
            true
        }
        ForEachLoop { array_var } => {
            let elems: Vec<Value> = bp
                .variables
                .get(array_var)
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();
            for (idx, elem) in elems.into_iter().take(256).enumerate() {
                bp.variables
                    .insert(format!("__fe_idx_{}", id), json!(idx as i64));
                bp.variables.insert(format!("__fe_elem_{}", id), elem);
                bp.exec_from_pin(id, "loop_body", dt, ctx, steps);
            }
            bp.exec_from_pin(id, "completed", dt, ctx, steps);
            true
        }
        GetAllActorsOfClass {
            actor_class,
            out_array_var,
        } => {
            let found: Vec<Value> = {
                let w = ctx.world.read();
                let reg = ctx.classes.read();
                w.entities
                    .values()
                    .filter(|e| {
                        e.active
                            && (e.class_name.eq_ignore_ascii_case(actor_class)
                                || reg.is_a(&e.class_name, actor_class))
                    })
                    .map(|e| json!(e.name))
                    .collect()
            };
            let first = found
                .first()
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let count = found.len() as i64;
            if !out_array_var.is_empty() {
                bp.variables
                    .insert(out_array_var.clone(), Value::Array(found));
            }
            bp.variables.insert(format!("__q_cnt_{}", id), json!(count));
            bp.variables
                .insert(format!("__q_first_{}", id), json!(first));
            bp.exec_from_pin(id, "exec_out", dt, ctx, steps);
            true
        }
        GetAllActorsWithTag { tag, out_array_var } => {
            let found: Vec<Value> = {
                let w = ctx.world.read();
                w.entities
                    .values()
                    .filter(|e| e.active && e.tags.contains(tag))
                    .map(|e| json!(e.name))
                    .collect()
            };
            let first = found
                .first()
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let count = found.len() as i64;
            if !out_array_var.is_empty() {
                bp.variables
                    .insert(out_array_var.clone(), Value::Array(found));
            }
            bp.variables.insert(format!("__q_cnt_{}", id), json!(count));
            bp.variables
                .insert(format!("__q_first_{}", id), json!(first));
            bp.exec_from_pin(id, "exec_out", dt, ctx, steps);
            true
        }
        AddActorTag { entity_name, tag } => {
            let t_in = bp.eval_string_input(id, "target", ctx);
            let target = if t_in.is_empty() {
                entity_name.clone()
            } else {
                t_in
            };
            let tag_in = bp.eval_string_input(id, "tag", ctx);
            let new_tag = if tag_in.is_empty() {
                tag.clone()
            } else {
                tag_in
            };
            if !new_tag.is_empty() {
                let mut w = ctx.world.write();
                if let Some(eid) = w.find_by_name(&target).map(|e| e.id) {
                    if let Some(e) = w.get_mut(eid) {
                        e.tags.insert(new_tag);
                    }
                }
            }
            bp.exec_from_pin(id, "exec_out", dt, ctx, steps);
            true
        }
        RemoveActorTag { entity_name, tag } => {
            let t_in = bp.eval_string_input(id, "target", ctx);
            let target = if t_in.is_empty() {
                entity_name.clone()
            } else {
                t_in
            };
            let tag_in = bp.eval_string_input(id, "tag", ctx);
            let rem_tag = if tag_in.is_empty() {
                tag.clone()
            } else {
                tag_in
            };
            let mut w = ctx.world.write();
            if let Some(eid) = w.find_by_name(&target).map(|e| e.id) {
                if let Some(e) = w.get_mut(eid) {
                    e.tags.remove(&rem_tag);
                }
            }
            drop(w);
            bp.exec_from_pin(id, "exec_out", dt, ctx, steps);
            true
        }
        SetGamePaused { paused } => {
            let p = bp
                .eval_data_input(id, "paused", ctx)
                .and_then(|v| v.as_bool())
                .unwrap_or(*paused);
            ctx.hooks
                .do_action("game.set_paused", &bp.name, &json!({ "paused": p }));
            bp.exec_from_pin(id, "exec_out", dt, ctx, steps);
            true
        }
        SetGlobalTimeDilation { dilation } => {
            let d = bp
                .eval_data_input(id, "dilation", ctx)
                .and_then(|v| v.as_f64())
                .unwrap_or(*dilation as f64)
                .clamp(0.01, 20.0);
            ctx.hooks.do_action(
                "game.set_time_dilation",
                &bp.name,
                &json!({ "dilation": d }),
            );
            bp.exec_from_pin(id, "exec_out", dt, ctx, steps);
            true
        }
        SetTimerByEvent {
            event_name,
            time,
            looping,
            max_once_per_frame,
            initial_start_delay,
            initial_start_delay_variance,
        } => {
            let ev_wired = bp.eval_string_input(id, "event_delegate", ctx);
            let target_ev = if ev_wired.is_empty() {
                event_name.clone()
            } else {
                ev_wired
            };
            let dur = bp
                .eval_data_input(id, "time", ctx)
                .and_then(|v| v.as_f64())
                .unwrap_or(*time as f64) as f32;
            let is_loop = bp
                .eval_data_input(id, "looping", ctx)
                .and_then(|v| v.as_bool())
                .unwrap_or(*looping);
            let max_once = bp
                .eval_data_input(id, "max_once_per_frame", ctx)
                .and_then(|v| v.as_bool())
                .unwrap_or(*max_once_per_frame);
            let init_delay = bp
                .eval_data_input(id, "initial_start_delay", ctx)
                .and_then(|v| v.as_f64())
                .unwrap_or(*initial_start_delay as f64) as f32;
            let init_var = bp
                .eval_data_input(id, "initial_start_delay_variance", ctx)
                .and_then(|v| v.as_f64())
                .unwrap_or(*initial_start_delay_variance as f64) as f32;

            schedule_ue5_timer(
                bp, id, &target_ev, false, dur, is_loop, max_once, init_delay, init_var, ctx,
            );
            bp.exec_from_pin(id, "exec_out", dt, ctx, steps);
            true
        }
        SetTimerByFunctionName {
            function_name,
            time,
            looping,
            max_once_per_frame,
            initial_start_delay,
            initial_start_delay_variance,
        } => {
            let fn_wired = bp.eval_string_input(id, "function_name", ctx);
            let target_fn = if fn_wired.is_empty() {
                function_name.clone()
            } else {
                fn_wired
            };
            let dur = bp
                .eval_data_input(id, "time", ctx)
                .and_then(|v| v.as_f64())
                .unwrap_or(*time as f64) as f32;
            let is_loop = bp
                .eval_data_input(id, "looping", ctx)
                .and_then(|v| v.as_bool())
                .unwrap_or(*looping);
            let max_once = bp
                .eval_data_input(id, "max_once_per_frame", ctx)
                .and_then(|v| v.as_bool())
                .unwrap_or(*max_once_per_frame);
            let init_delay = bp
                .eval_data_input(id, "initial_start_delay", ctx)
                .and_then(|v| v.as_f64())
                .unwrap_or(*initial_start_delay as f64) as f32;
            let init_var = bp
                .eval_data_input(id, "initial_start_delay_variance", ctx)
                .and_then(|v| v.as_f64())
                .unwrap_or(*initial_start_delay_variance as f64) as f32;

            schedule_ue5_timer(
                bp, id, &target_fn, true, dur, is_loop, max_once, init_delay, init_var, ctx,
            );
            bp.exec_from_pin(id, "exec_out", dt, ctx, steps);
            true
        }
        ClearTimer { event_name } => {
            let h_in = bp.eval_string_input(id, "handle", ctx);
            let target = if h_in.is_empty() {
                event_name.clone()
            } else {
                h_in
            };
            if let Some(key) = find_timer_key(bp, &target) {
                if let Some(removed) = bp.active_timers.remove(&key) {
                    bp.variables
                        .remove(&format!("__timer_active_{}", removed.event_name));
                }
            }
            ctx.hooks.do_action(
                "blueprint.clear_timer",
                &bp.name,
                &json!({ "event_name": target }),
            );
            bp.variables.remove(&format!("__timer_active_{}", target));
            bp.exec_from_pin(id, "exec_out", dt, ctx, steps);
            true
        }
        PauseTimerByHandle { event_name } => {
            let h_in = bp.eval_string_input(id, "handle", ctx);
            let target = if h_in.is_empty() {
                event_name.clone()
            } else {
                h_in
            };
            if let Some(key) = find_timer_key(bp, &target) {
                if let Some(t) = bp.active_timers.get_mut(&key) {
                    t.paused = true;
                }
            }
            ctx.hooks.do_action(
                "blueprint.pause_timer",
                &bp.name,
                &json!({ "handle": target }),
            );
            bp.exec_from_pin(id, "exec_out", dt, ctx, steps);
            true
        }
        UnPauseTimerByHandle { event_name } => {
            let h_in = bp.eval_string_input(id, "handle", ctx);
            let target = if h_in.is_empty() {
                event_name.clone()
            } else {
                h_in
            };
            if let Some(key) = find_timer_key(bp, &target) {
                if let Some(t) = bp.active_timers.get_mut(&key) {
                    t.paused = false;
                }
            }
            ctx.hooks.do_action(
                "blueprint.unpause_timer",
                &bp.name,
                &json!({ "handle": target }),
            );
            bp.exec_from_pin(id, "exec_out", dt, ctx, steps);
            true
        }
        InvalidateTimerHandle => {
            bp.last_timer_handles.insert(id, String::new());
            bp.exec_from_pin(id, "exec_out", dt, ctx, steps);
            true
        }
        AddMappingContext {
            context_name,
            priority,
        } => {
            let c_in = bp.eval_string_input(id, "context", ctx);
            let target = if c_in.is_empty() {
                context_name.clone()
            } else {
                c_in
            };
            let prio = bp
                .eval_data_input(id, "priority", ctx)
                .and_then(|v| v.as_i64())
                .map(|p| p as i32)
                .unwrap_or(*priority);
            ctx.enhanced_input
                .write()
                .add_mapping_context(&target, prio);
            bp.exec_from_pin(id, "exec_out", dt, ctx, steps);
            true
        }
        RemoveMappingContext { context_name } => {
            let c_in = bp.eval_string_input(id, "context", ctx);
            let target = if c_in.is_empty() {
                context_name.clone()
            } else {
                c_in
            };
            ctx.enhanced_input.write().remove_mapping_context(&target);
            bp.exec_from_pin(id, "exec_out", dt, ctx, steps);
            true
        }
        ClearAllMappingContexts => {
            ctx.enhanced_input.write().clear_all_mappings();
            bp.exec_from_pin(id, "exec_out", dt, ctx, steps);
            true
        }
        RebindInputAction {
            context_name,
            action_name,
            mapping_index,
            new_key,
        } => {
            let k_in = bp.eval_string_input(id, "new_key", ctx);
            let key_str = if k_in.is_empty() {
                new_key.as_str()
            } else {
                k_in.as_str()
            };
            let parsed = engine_core::enhanced_input::InputKey::parse(key_str);
            ctx.enhanced_input.write().rebind_action_key(
                context_name,
                action_name,
                *mapping_index,
                parsed,
            );
            bp.exec_from_pin(id, "exec_out", dt, ctx, steps);
            true
        }
        InjectInputForAction { action_name, value } => {
            let v = bp
                .eval_data_input(id, "value", ctx)
                .and_then(|val| val.as_array().cloned())
                .map(|a| {
                    glam::Vec3::new(
                        a.first().and_then(|x| x.as_f64()).unwrap_or(0.0) as f32,
                        a.get(1).and_then(|x| x.as_f64()).unwrap_or(0.0) as f32,
                        a.get(2).and_then(|x| x.as_f64()).unwrap_or(0.0) as f32,
                    )
                })
                .unwrap_or_else(|| glam::Vec3::from_array(*value));
            ctx.enhanced_input.write().inject_action_value(
                action_name.clone(),
                engine_core::enhanced_input::InputActionValue::Axis3D(v),
            );
            bp.exec_from_pin(id, "exec_out", dt, ctx, steps);
            true
        }
        SetInputSensitivity {
            action_name,
            sensitivity,
        } => {
            let s = bp
                .eval_data_input(id, "sensitivity", ctx)
                .and_then(|v| v.as_f64())
                .map(|x| x as f32)
                .unwrap_or(*sensitivity);
            ctx.enhanced_input
                .write()
                .set_action_sensitivity(action_name, s);
            bp.exec_from_pin(id, "exec_out", dt, ctx, steps);
            true
        }
        SetInputDeadzone {
            action_name,
            deadzone,
        } => {
            let d = bp
                .eval_data_input(id, "deadzone", ctx)
                .and_then(|v| v.as_f64())
                .map(|x| x as f32)
                .unwrap_or(*deadzone);
            ctx.enhanced_input
                .write()
                .set_action_deadzone(action_name, d);
            bp.exec_from_pin(id, "exec_out", dt, ctx, steps);
            true
        }
        ResetInputRebindings => {
            ctx.enhanced_input.write().reset_rebindings();
            bp.exec_from_pin(id, "exec_out", dt, ctx, steps);
            true
        }
        ArrayRemoveIndex { array_var } => {
            let idx = bp
                .eval_data_input(id, "index", ctx)
                .and_then(|v| v.as_i64())
                .unwrap_or(0);
            if idx >= 0 {
                if let Some(Value::Array(arr)) = bp.variables.get_mut(array_var) {
                    if (idx as usize) < arr.len() {
                        arr.remove(idx as usize);
                    }
                }
            }
            bp.exec_from_pin(id, "exec_out", dt, ctx, steps);
            true
        }
        _ => false,
    }
}

/// Resolves a UE5 Timer Handle key in `bp.active_timers` by exact handle OR by event/function name.
fn find_timer_key(bp: &BlueprintGraph, key: &str) -> Option<String> {
    if key.is_empty() {
        return None;
    }
    if bp.active_timers.contains_key(key) {
        return Some(key.to_string());
    }
    bp.active_timers
        .iter()
        .find(|(_, t)| t.event_name == key)
        .map(|(k, _)| k.clone())
}

/// Schedules (or clears if `time <= 0.0`) a UE5 `ActiveBpTimer`, matching `UKismetSystemLibrary::K2_SetTimerDelegate`.
#[allow(clippy::too_many_arguments)]
fn schedule_ue5_timer(
    bp: &mut BlueprintGraph,
    node_id: NodeId,
    target_name: &str,
    is_function: bool,
    time: f32,
    looping: bool,
    max_once_per_frame: bool,
    initial_start_delay: f32,
    initial_start_delay_variance: f32,
    ctx: &EngineContext,
) {
    if target_name.trim().is_empty() {
        bp.last_timer_handles.insert(node_id, String::new());
        return;
    }
    let handle = format!(
        "TimerHandle::{}::{}",
        node_id.as_u128() & 0xFFFF_FFFF,
        target_name
    );

    // UE5 semantics: setting Time <= 0.0 clears any existing timer for this delegate/handle.
    if time <= 0.0 {
        if let Some(existing) =
            find_timer_key(bp, &handle).or_else(|| find_timer_key(bp, target_name))
        {
            bp.active_timers.remove(&existing);
        }
        bp.variables
            .remove(&format!("__timer_active_{}", target_name));
        bp.last_timer_handles.insert(node_id, String::new());
        ctx.hooks.do_action(
            "blueprint.clear_timer",
            &bp.name,
            &json!({ "event_name": target_name }),
        );
        return;
    }

    let rate = time.max(0.001);
    let base_first = if initial_start_delay > 0.0 {
        initial_start_delay
    } else {
        rate
    };
    let variance_offset = if initial_start_delay_variance > 0.0 {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos())
            .unwrap_or(0);
        let hash = nanos
            .wrapping_mul(1664525)
            .wrapping_add(node_id.as_u128() as u32);
        let unit = ((hash % 2001) as f32 / 1000.0) - 1.0; // [-1.0, +1.0]
        unit * initial_start_delay_variance.abs()
    } else {
        0.0
    };
    let first_remaining = (base_first + variance_offset).max(0.001);

    // Replace any existing timer bound to the same handle or same event on this node
    bp.active_timers.insert(
        handle.clone(),
        crate::ActiveBpTimer {
            handle: handle.clone(),
            event_name: target_name.to_string(),
            is_function,
            rate,
            looping,
            max_once_per_frame,
            remaining: first_remaining,
            elapsed: 0.0,
            paused: false,
            source_node: node_id,
        },
    );
    bp.last_timer_handles.insert(node_id, handle.clone());
    bp.variables
        .insert(format!("__timer_active_{}", target_name), json!(true));
    ctx.hooks.do_action(
        "blueprint.set_timer",
        &bp.name,
        &json!({
            "handle": handle,
            "event_name": target_name,
            "is_function": is_function,
            "time": rate,
            "looping": looping,
            "max_once_per_frame": max_once_per_frame,
            "initial_start_delay": initial_start_delay,
            "initial_start_delay_variance": initial_start_delay_variance,
        }),
    );
}
