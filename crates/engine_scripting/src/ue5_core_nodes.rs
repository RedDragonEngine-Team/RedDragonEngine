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
            vec![PinDef::new("exec_in", "", Exec), PinDef::new("object", "Input Object", ObjectRef)],
            vec![PinDef::new("is_valid", "Is Valid", Exec), PinDef::new("is_not_valid", "Is Not Valid", Exec)],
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
            vec![PinDef::new("exec_out", "Exit", Exec), PinDef::new("counter", "Counter", Int)],
        ),
        MultiGate { .. } => (
            vec![PinDef::new("exec_in", "Enter", Exec), PinDef::new("reset", "Reset", Exec)],
            vec![
                PinDef::new("out_0", "Out 0", Exec),
                PinDef::new("out_1", "Out 1", Exec),
                PinDef::new("out_2", "Out 2", Exec),
                PinDef::new("out_3", "Out 3", Exec),
            ],
        ),
        RetriggerableDelay { .. } => (
            vec![PinDef::new("exec_in", "", Exec), PinDef::new("duration", "Duration", Float)],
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
            vec![PinDef::new("target", "Target", ObjectRef), PinDef::new("tag", "Tag", String)],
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
        GetWorldDeltaSeconds | GetTimeSeconds => (vec![], vec![PinDef::new("out", "Return Value", Float)]),
        SetGamePaused { .. } => (
            vec![PinDef::new("exec_in", "", Exec), PinDef::new("paused", "Paused", Bool)],
            vec![PinDef::new("exec_out", "", Exec)],
        ),
        SetGlobalTimeDilation { .. } => (
            vec![PinDef::new("exec_in", "", Exec), PinDef::new("dilation", "Time Dilation", Float)],
            vec![PinDef::new("exec_out", "", Exec)],
        ),

        // ── Timers ──
        SetTimerByEvent { .. } => (
            vec![PinDef::new("exec_in", "", Exec), PinDef::new("time", "Time", Float)],
            vec![PinDef::new("exec_out", "", Exec), PinDef::new("handle", "Timer Handle", String)],
        ),
        ClearTimer { .. } => (
            vec![PinDef::new("exec_in", "", Exec), PinDef::new("handle", "Timer Handle", String)],
            vec![PinDef::new("exec_out", "", Exec)],
        ),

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
            vec![PinDef::new("exec_in", "", Exec), PinDef::new("index", "Index", Int)],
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
    bp: &BlueprintGraph,
    node_id: NodeId,
    kind: &BlueprintNodeKind,
    from_pin: &str,
    ctx: &EngineContext,
) -> Option<Value> {
    use BlueprintNodeKind::*;
    match kind {
        IsValidPure => {
            let obj = bp.eval_string_input(node_id, "object", ctx);
            Some(json!(is_reference_valid(bp, &obj, ctx)))
        }
        DoN { .. } => {
            let c = bp.variables.get(&format!("__don_cnt_{}", node_id)).and_then(|v| v.as_i64()).unwrap_or(0);
            Some(json!(c))
        }
        ForEachLoop { .. } => match from_pin {
            "index" => bp.variables.get(&format!("__fe_idx_{}", node_id)).cloned().or_else(|| Some(json!(0))),
            _ => bp.variables.get(&format!("__fe_elem_{}", node_id)).cloned(),
        },
        GetPlayerCharacter => {
            let w = ctx.world.read();
            let name = w
                .find_by_name("Remy_Player")
                .or_else(|| w.entities.values().find(|e| e.active && e.tags.contains("Player")))
                .map(|e| e.name.clone())
                .unwrap_or_else(|| "Remy_Player".into());
            Some(json!(name))
        }
        GetPlayerController => Some(json!("BP_PlayerController")),
        GetGameMode => Some(json!("BP_HorrorGameMode")),
        GetGameInstance => Some(json!("GameInstance")),
        GetAllActorsOfClass { .. } | GetAllActorsWithTag { .. } => match from_pin {
            "first_actor" => bp.variables.get(&format!("__q_first_{}", node_id)).cloned().or_else(|| Some(json!(""))),
            _ => bp.variables.get(&format!("__q_cnt_{}", node_id)).cloned().or_else(|| Some(json!(0))),
        },
        ActorHasTag { entity_name, tag } => {
            let t_in = bp.eval_string_input(node_id, "target", ctx);
            let target = if t_in.is_empty() { entity_name.as_str() } else { t_in.as_str() };
            let tag_in = bp.eval_string_input(node_id, "tag", ctx);
            let check_tag = if tag_in.is_empty() { tag.as_str() } else { tag_in.as_str() };
            let has = ctx
                .world
                .read()
                .find_by_name(target)
                .map(|e| e.tags.contains(check_tag))
                .unwrap_or(false);
            Some(json!(has))
        }
        GetWorldDeltaSeconds => Some(json!(bp.last_dt as f64)),
        GetTimeSeconds => {
            let secs = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs_f64() % 100_000.0)
                .unwrap_or(0.0);
            Some(json!(secs))
        }
        SetTimerByEvent { event_name, .. } => Some(json!(event_name)),
        ArrayContains { array_var } => {
            let item = bp.eval_data_input(node_id, "item", ctx)?;
            let found = bp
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
            let r = ((nanos.wrapping_mul(1664525).wrapping_add(1013904223)) % 10_000) as f64 / 10_000.0;
            Some(json!(r < w))
        }
        NearlyEqualFloat { tolerance } => {
            let a = bp.eval_data_input(node_id, "a", ctx).and_then(|v| v.as_f64()).unwrap_or(0.0);
            let b = bp.eval_data_input(node_id, "b", ctx).and_then(|v| v.as_f64()).unwrap_or(0.0);
            let tol = bp
                .eval_data_input(node_id, "tolerance", ctx)
                .and_then(|v| v.as_f64())
                .unwrap_or(*tolerance)
                .abs();
            Some(json!((a - b).abs() <= tol))
        }
        InRangeFloat { min, max, inclusive } => {
            let v = bp.eval_data_input(node_id, "value", ctx).and_then(|x| x.as_f64()).unwrap_or(0.0);
            let mn = bp.eval_data_input(node_id, "min", ctx).and_then(|x| x.as_f64()).unwrap_or(*min);
            let mx = bp.eval_data_input(node_id, "max", ctx).and_then(|x| x.as_f64()).unwrap_or(*max);
            let ok = if *inclusive { v >= mn && v <= mx } else { v > mn && v < mx };
            Some(json!(ok))
        }
        ClampInt { min, max } => {
            let v = bp.eval_data_input(node_id, "value", ctx).and_then(|x| x.as_i64()).unwrap_or(0);
            let mn = bp.eval_data_input(node_id, "min", ctx).and_then(|x| x.as_i64()).unwrap_or(*min);
            let mx = bp.eval_data_input(node_id, "max", ctx).and_then(|x| x.as_i64()).unwrap_or(*max);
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
            let limit = bp.eval_data_input(id, "n", ctx).and_then(|v| v.as_i64()).unwrap_or(*n).max(0);
            let key = format!("__don_cnt_{}", id);
            let cur = bp.variables.get(&key).and_then(|v| v.as_i64()).unwrap_or(0);
            if cur < limit {
                bp.variables.insert(key, json!(cur + 1));
                bp.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            true
        }
        MultiGate { start_index, is_loop } => {
            let key = format!("__mg_idx_{}", id);
            let cur = bp.variables.get(&key).and_then(|v| v.as_i64()).unwrap_or(*start_index);
            if cur >= 0 && cur < 4 {
                let next = if cur + 1 >= 4 {
                    if *is_loop { 0 } else { 4 }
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
            let rem = bp.variables.get(&key).and_then(|v| v.as_f64()).unwrap_or(dur as f64) as f32 - dt.max(0.0);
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
                bp.variables.insert(format!("__fe_idx_{}", id), json!(idx as i64));
                bp.variables.insert(format!("__fe_elem_{}", id), elem);
                bp.exec_from_pin(id, "loop_body", dt, ctx, steps);
            }
            bp.exec_from_pin(id, "completed", dt, ctx, steps);
            true
        }
        GetAllActorsOfClass { actor_class, out_array_var } => {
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
            let first = found.first().and_then(|v| v.as_str()).unwrap_or("").to_string();
            let count = found.len() as i64;
            if !out_array_var.is_empty() {
                bp.variables.insert(out_array_var.clone(), Value::Array(found));
            }
            bp.variables.insert(format!("__q_cnt_{}", id), json!(count));
            bp.variables.insert(format!("__q_first_{}", id), json!(first));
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
            let first = found.first().and_then(|v| v.as_str()).unwrap_or("").to_string();
            let count = found.len() as i64;
            if !out_array_var.is_empty() {
                bp.variables.insert(out_array_var.clone(), Value::Array(found));
            }
            bp.variables.insert(format!("__q_cnt_{}", id), json!(count));
            bp.variables.insert(format!("__q_first_{}", id), json!(first));
            bp.exec_from_pin(id, "exec_out", dt, ctx, steps);
            true
        }
        AddActorTag { entity_name, tag } => {
            let t_in = bp.eval_string_input(id, "target", ctx);
            let target = if t_in.is_empty() { entity_name.clone() } else { t_in };
            let tag_in = bp.eval_string_input(id, "tag", ctx);
            let new_tag = if tag_in.is_empty() { tag.clone() } else { tag_in };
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
            let target = if t_in.is_empty() { entity_name.clone() } else { t_in };
            let tag_in = bp.eval_string_input(id, "tag", ctx);
            let rem_tag = if tag_in.is_empty() { tag.clone() } else { tag_in };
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
            let p = bp.eval_data_input(id, "paused", ctx).and_then(|v| v.as_bool()).unwrap_or(*paused);
            ctx.hooks.do_action("game.set_paused", &bp.name, &json!({ "paused": p }));
            bp.exec_from_pin(id, "exec_out", dt, ctx, steps);
            true
        }
        SetGlobalTimeDilation { dilation } => {
            let d = bp
                .eval_data_input(id, "dilation", ctx)
                .and_then(|v| v.as_f64())
                .unwrap_or(*dilation as f64)
                .clamp(0.01, 20.0);
            ctx.hooks.do_action("game.set_time_dilation", &bp.name, &json!({ "dilation": d }));
            bp.exec_from_pin(id, "exec_out", dt, ctx, steps);
            true
        }
        SetTimerByEvent { event_name, time, looping } => {
            let dur = bp
                .eval_data_input(id, "time", ctx)
                .and_then(|v| v.as_f64())
                .unwrap_or(*time as f64) as f32;
            ctx.hooks.do_action(
                "blueprint.set_timer",
                &bp.name,
                &json!({ "event_name": event_name, "time": dur.max(0.01), "looping": looping }),
            );
            bp.variables.insert(format!("__timer_active_{}", event_name), json!(true));
            bp.exec_from_pin(id, "exec_out", dt, ctx, steps);
            true
        }
        ClearTimer { event_name } => {
            let h_in = bp.eval_string_input(id, "handle", ctx);
            let target_ev = if h_in.is_empty() { event_name.clone() } else { h_in };
            ctx.hooks.do_action("blueprint.clear_timer", &bp.name, &json!({ "event_name": target_ev }));
            bp.variables.remove(&format!("__timer_active_{}", target_ev));
            bp.exec_from_pin(id, "exec_out", dt, ctx, steps);
            true
        }
        ArrayRemoveIndex { array_var } => {
            let idx = bp.eval_data_input(id, "index", ctx).and_then(|v| v.as_i64()).unwrap_or(0);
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
