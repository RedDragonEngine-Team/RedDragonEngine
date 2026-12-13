//! Runtime Evaluator for Full Rust Language & Engine-Wide Blueprint Nodes.

use crate::nodes::{BlueprintNodeKind, NodeId};
use crate::BlueprintGraph;
use engine_core::EngineContext;
use glam::{Quat, Vec3};
use serde_json::{json, Value};

fn value_to_quat(v: Option<Value>) -> Quat {
    if let Some(arr) = v.and_then(|x| x.as_array().cloned()) {
        if arr.len() >= 4 {
            return Quat::from_xyzw(
                arr[0].as_f64().unwrap_or(0.0) as f32,
                arr[1].as_f64().unwrap_or(0.0) as f32,
                arr[2].as_f64().unwrap_or(0.0) as f32,
                arr[3].as_f64().unwrap_or(1.0) as f32,
            )
            .normalize();
        }
    }
    Quat::IDENTITY
}

impl crate::runtime::PureEvaluation<'_> {
    pub(crate) fn eval_rust_pure_node(
        &self,
        src_id: NodeId,
        kind: &BlueprintNodeKind,
        from_pin: &str,
        ctx: &EngineContext,
    ) -> Option<Value> {
        use BlueprintNodeKind::*;
        let f_in = |pin: &str| -> f64 {
            self.eval_data_input(src_id, pin, ctx)
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0)
        };
        let i_in = |pin: &str| -> i64 {
            self.eval_data_input(src_id, pin, ctx)
                .and_then(|v| v.as_i64().or_else(|| v.as_f64().map(|f| f as i64)))
                .unwrap_or(0)
        };

        match kind {
            // Option & Result
            RustOptionSome => {
                let inner = self
                    .eval_data_input(src_id, "value", ctx)
                    .unwrap_or(Value::Null);
                Some(json!({ "Some": inner }))
            }
            RustOptionNone => Some(json!({ "None": true })),
            RustOptionIsSome => {
                let is_some = self
                    .eval_data_input(src_id, "opt", ctx)
                    .and_then(|v| v.get("Some").cloned())
                    .is_some();
                Some(json!(is_some))
            }
            RustOptionUnwrapOr => {
                let opt = self.eval_data_input(src_id, "opt", ctx);
                if let Some(v) = opt.as_ref().and_then(|o| o.get("Some")) {
                    Some(v.clone())
                } else {
                    self.eval_data_input(src_id, "default", ctx)
                        .or(Some(Value::Null))
                }
            }
            RustResultOk => {
                let inner = self
                    .eval_data_input(src_id, "value", ctx)
                    .unwrap_or(Value::Null);
                Some(json!({ "Ok": inner }))
            }
            RustResultErr => {
                let err = self.eval_string_input(src_id, "err", ctx);
                Some(json!({ "Err": err }))
            }
            RustResultIsOk => {
                let is_ok = self
                    .eval_data_input(src_id, "res", ctx)
                    .and_then(|v| v.get("Ok").cloned())
                    .is_some();
                Some(json!(is_ok))
            }

            // Struct, Enum, Tuple
            RustMakeStruct {
                struct_name,
                field_a,
                field_b,
            } => {
                let a = self
                    .eval_data_input(src_id, "a", ctx)
                    .unwrap_or(Value::Null);
                let b = self
                    .eval_data_input(src_id, "b", ctx)
                    .unwrap_or(Value::Null);
                Some(json!({ "__struct": struct_name, field_a: a, field_b: b }))
            }
            RustBreakStruct { field, .. } => self
                .eval_data_input(src_id, "input", ctx)
                .and_then(|v| v.get(field).cloned()),
            RustMakeEnum { enum_name, variant } => {
                let payload = self
                    .eval_data_input(src_id, "payload", ctx)
                    .unwrap_or(Value::Null);
                Some(json!({ "__enum": enum_name, "variant": variant, "payload": payload }))
            }
            RustMakeTuple => {
                let a = self
                    .eval_data_input(src_id, "first", ctx)
                    .unwrap_or(Value::Null);
                let b = self
                    .eval_data_input(src_id, "second", ctx)
                    .unwrap_or(Value::Null);
                Some(json!([a, b]))
            }
            RustBreakTuple => {
                let arr = self.eval_data_input(src_id, "tuple", ctx)?;
                let idx = if from_pin == "second" { 1 } else { 0 };
                arr.as_array().and_then(|a| a.get(idx)).cloned()
            }

            // Ownership & Borrowing
            RustBorrowRef { var_name } => self.graph.variables.get(var_name).cloned(),
            RustCloneValue => self.eval_data_input(src_id, "input", ctx),
            RustImplementsTrait { trait_name } => {
                let target = self.eval_string_input(src_id, "target", ctx);
                let ok = if target.is_empty() || trait_name.is_empty() {
                    false
                } else {
                    let cls_name = ctx
                        .world
                        .read()
                        .find_by_name(&target)
                        .map(|e| e.class_name.clone())
                        .unwrap_or_else(|| target.clone());
                    ctx.classes
                        .read()
                        .implements_interface(&cls_name, trait_name)
                };
                Some(json!(ok))
            }
            RustGenericCast { target_type } => {
                let v = self.eval_data_input(src_id, "input", ctx)?;
                match target_type.as_str() {
                    "i64" | "i32" | "u32" | "usize" => {
                        Some(json!(v.as_f64().unwrap_or(0.0) as i64))
                    }
                    "f32" | "f64" => Some(json!(v.as_f64().unwrap_or(0.0))),
                    "String" => Some(json!(v.to_string())),
                    "bool" => Some(json!(v.as_bool().unwrap_or(false))),
                    _ => Some(v),
                }
            }

            // Vec & HashMap pure queries
            RustVecContains { array_var } => {
                let needle = self
                    .eval_data_input(src_id, "item", ctx)
                    .unwrap_or(Value::Null);
                let found = self
                    .graph
                    .variables
                    .get(array_var)
                    .and_then(|v| v.as_array())
                    .is_some_and(|a| a.contains(&needle));
                Some(json!(found))
            }
            RustVecFilterGt {
                array_var,
                threshold,
            } => {
                let filtered: Vec<Value> = self
                    .graph
                    .variables
                    .get(array_var)
                    .and_then(|v| v.as_array())
                    .map(|a| {
                        a.iter()
                            .filter(|x| x.as_f64().is_some_and(|n| n > *threshold))
                            .cloned()
                            .collect()
                    })
                    .unwrap_or_default();
                Some(Value::Array(filtered))
            }
            RustVecMapScale { array_var, factor } => {
                let mapped: Vec<Value> = self
                    .graph
                    .variables
                    .get(array_var)
                    .and_then(|v| v.as_array())
                    .map(|a| {
                        a.iter()
                            .map(|x| json!(x.as_f64().unwrap_or(0.0) * *factor))
                            .collect()
                    })
                    .unwrap_or_default();
                Some(Value::Array(mapped))
            }
            RustMapGet { map_var } => {
                let key = self.eval_string_input(src_id, "key", ctx);
                match self
                    .graph
                    .variables
                    .get(map_var)
                    .and_then(|v| v.as_object())
                    .and_then(|m| m.get(&key))
                {
                    Some(v) => Some(json!({ "Some": v })),
                    None => Some(json!({ "None": true })),
                }
            }
            RustMapContainsKey { map_var } => {
                let key = self.eval_string_input(src_id, "key", ctx);
                let has = self
                    .graph
                    .variables
                    .get(map_var)
                    .and_then(|v| v.as_object())
                    .is_some_and(|m| m.contains_key(&key));
                Some(json!(has))
            }
            RustMapLen { map_var } => {
                let len = self
                    .graph
                    .variables
                    .get(map_var)
                    .and_then(|v| v.as_object())
                    .map(|m| m.len())
                    .unwrap_or(0);
                Some(json!(len as i64))
            }

            // Bitwise & Advanced Math
            BitAnd => Some(json!(i_in("a") & i_in("b"))),
            BitOr => Some(json!(i_in("a") | i_in("b"))),
            BitXor => Some(json!(i_in("a") ^ i_in("b"))),
            BitNot => Some(json!(!i_in("a"))),
            BitShl => Some(json!(i_in("a").wrapping_shl((i_in("b") & 63) as u32))),
            BitShr => Some(json!(i_in("a").wrapping_shr((i_in("b") & 63) as u32))),
            MathSqrt => Some(json!(f_in("a").max(0.0).sqrt())),
            MathFloor => Some(json!(f_in("a").floor())),
            MathCeil => Some(json!(f_in("a").ceil())),
            MathRound => Some(json!(f_in("a").round())),
            MathTan => Some(json!(f_in("a").tan())),
            MathAtan2 => Some(json!(f_in("y").atan2(f_in("x")))),
            MathSignum => Some(json!(f_in("a").signum())),
            MathDegToRad => Some(json!(f_in("a").to_radians())),
            MathRadToDeg => Some(json!(f_in("a").to_degrees())),
            MathSmoothStep => {
                let e0 = f_in("edge0");
                let e1 = f_in("edge1");
                let t = ((f_in("x") - e0) / (e1 - e0).max(1e-6)).clamp(0.0, 1.0);
                Some(json!(t * t * (3.0 - 2.0 * t)))
            }
            Vec3Dot => Some(json!(self
                .eval_vec3_input(src_id, "a", ctx)
                .dot(self.eval_vec3_input(src_id, "b", ctx))
                as f64)),
            Vec3Cross => {
                let c = self
                    .eval_vec3_input(src_id, "a", ctx)
                    .cross(self.eval_vec3_input(src_id, "b", ctx));
                Some(json!([c.x, c.y, c.z]))
            }
            Vec3Length => Some(json!(self.eval_vec3_input(src_id, "a", ctx).length() as f64)),
            Vec3Reflect => {
                let a = self.eval_vec3_input(src_id, "a", ctx);
                let n = self.eval_vec3_input(src_id, "b", ctx).normalize_or_zero();
                let r = a - 2.0 * a.dot(n) * n;
                Some(json!([r.x, r.y, r.z]))
            }
            Vec3Project => {
                let a = self.eval_vec3_input(src_id, "a", ctx);
                let b = self.eval_vec3_input(src_id, "b", ctx);
                let p = a.project_onto(b);
                Some(json!([p.x, p.y, p.z]))
            }
            QuatFromEuler => {
                let e = self.eval_vec3_input(src_id, "euler", ctx);
                let q = Quat::from_euler(
                    glam::EulerRot::YXZ,
                    e.x.to_radians(),
                    e.y.to_radians(),
                    e.z.to_radians(),
                );
                Some(json!([q.x, q.y, q.z, q.w]))
            }
            QuatMultiply => {
                let q = value_to_quat(self.eval_data_input(src_id, "a", ctx))
                    * value_to_quat(self.eval_data_input(src_id, "b", ctx));
                Some(json!([q.x, q.y, q.z, q.w]))
            }
            QuatSlerp => {
                let qa = value_to_quat(self.eval_data_input(src_id, "a", ctx));
                let qb = value_to_quat(self.eval_data_input(src_id, "b", ctx));
                let q = qa.slerp(qb, f_in("t").clamp(0.0, 1.0) as f32);
                Some(json!([q.x, q.y, q.z, q.w]))
            }
            QuatRotateVec3 => {
                let q = value_to_quat(self.eval_data_input(src_id, "q", ctx));
                let v = q * self.eval_vec3_input(src_id, "v", ctx);
                Some(json!([v.x, v.y, v.z]))
            }

            // Advanced Strings
            StringLen => Some(json!(
                self.eval_string_input(src_id, "s", ctx).chars().count() as i64
            )),
            StringSplit { delimiter } => {
                let s = self.eval_string_input(src_id, "s", ctx);
                let parts: Vec<Value> = s.split(delimiter.as_str()).map(|p| json!(p)).collect();
                Some(Value::Array(parts))
            }
            StringReplace { from, to } => Some(json!(self
                .eval_string_input(src_id, "s", ctx)
                .replace(from.as_str(), to.as_str()))),
            StringToLower => Some(json!(self
                .eval_string_input(src_id, "s", ctx)
                .to_lowercase())),
            StringToUpper => Some(json!(self
                .eval_string_input(src_id, "s", ctx)
                .to_uppercase())),
            StringTrim => Some(json!(self
                .eval_string_input(src_id, "s", ctx)
                .trim()
                .to_string())),
            StringFormat => {
                let tmpl = self.eval_string_input(src_id, "template", ctx);
                let arg = self.eval_string_input(src_id, "arg", ctx);
                Some(json!(tmpl.replacen("{}", &arg, 1)))
            }

            // Engine Pure Queries
            SampleWindAt => {
                let p = self.eval_vec3_input(src_id, "location", ctx);
                let w = Vec3::new(3.5 + (p.y * 0.05).min(4.0), 0.0, 0.8);
                Some(json!([w.x, w.y, w.z]))
            }
            GetInputAxis { axis_name } => self
                .graph
                .variables
                .get(&format!("input.{axis_name}"))
                .cloned()
                .or(Some(json!(0.0))),
            IsKeyDown { key } => self
                .graph
                .variables
                .get(&format!("key.{key}"))
                .cloned()
                .or(Some(json!(false))),
            GetDeltaTime => Some(json!(self.graph.last_dt)),
            GetGameTime => self
                .graph
                .variables
                .get("__game_time")
                .cloned()
                .or(Some(json!(self.graph.last_dt))),
            GetActiveCameraZone => Some(
                self.graph
                    .variables
                    .get("__active_camera_zone")
                    .cloned()
                    .unwrap_or_else(|| json!("cam01_entry")),
            ),
            GetGameInstanceVar { key } => ctx
                .game_instance
                .read()
                .get_var(key)
                .cloned()
                .or(Some(json!(null))),
            IsPlayerInCameraZone { zone_id } => {
                let target = self.eval_string_input(src_id, "zone_id", ctx);
                let expected = if target.is_empty() {
                    zone_id.as_str()
                } else {
                    target.as_str()
                };
                let active = self
                    .graph
                    .variables
                    .get("__active_camera_zone")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                Some(json!(active == expected))
            }
            // Blueprint Interfaces & Class Hierarchy Pure Outputs
            EventOnInterfaceMessage { .. } => match from_pin {
                "sender" => Some(json!(self.graph.last_interface_payload.0)),
                "float_val" => Some(json!(self.graph.last_interface_payload.1)),
                "string_val" => Some(json!(self.graph.last_interface_payload.2)),
                "vec3_val" => Some(json!(self.graph.last_interface_payload.3)),
                _ => Some(Value::Null),
            },
            SendInterfaceMessage { .. } => self
                .graph
                .variables
                .get("__last_bpi_handled")
                .cloned()
                .or(Some(json!(false))),
            DoesImplementInterface {
                interface_name,
                target_entity,
            } => {
                let t_in = self.eval_string_input(src_id, "target", ctx);
                let target = if t_in.is_empty() {
                    target_entity.as_str()
                } else {
                    t_in.as_str()
                };
                let cls_name = ctx
                    .world
                    .read()
                    .find_by_name(target)
                    .map(|e| e.class_name.clone())
                    .unwrap_or_else(|| target.to_string());
                Some(json!(ctx
                    .classes
                    .read()
                    .implements_interface(&cls_name, interface_name)))
            }
            CastToClass { target_entity, .. } => {
                let t_in = self.eval_string_input(src_id, "target", ctx);
                let target = if t_in.is_empty() {
                    target_entity.clone()
                } else {
                    t_in
                };
                Some(json!(target))
            }
            // UE5 Raycast / Shape Trace & BreakHitResult Pure Outputs
            LineTraceByChannel { .. }
            | LineTraceForObjects { .. }
            | SphereTraceByChannel { .. }
            | BoxTraceByChannel { .. }
            | CapsuleTraceByChannel { .. } => match from_pin {
                "return_value" => Some(json!(self.graph.last_hit_result.blocking_hit)),
                "out_hit" => Some(self.graph.last_hit_result.to_json()),
                "hit_actor" => Some(json!(self.graph.last_hit_result.hit_actor)),
                "hit_location" => Some(json!(self.graph.last_hit_result.impact_point)),
                "hit_normal" => Some(json!(self.graph.last_hit_result.impact_normal)),
                "hit_distance" => Some(json!(self.graph.last_hit_result.distance)),
                "hit_surface" => Some(json!(self.graph.last_hit_result.phys_mat)),
                _ => Some(Value::Null),
            },
            MultiLineTraceByChannel { .. } | MultiSphereTraceByChannel { .. } => match from_pin {
                "return_value" => Some(json!(!self.graph.last_trace_hits.is_empty())),
                "hit_count" => Some(json!(self.graph.last_trace_hits.len() as i64)),
                "out_hit" => Some(
                    self.graph
                        .last_trace_hits
                        .first()
                        .unwrap_or(&self.graph.last_hit_result)
                        .to_json(),
                ),
                "hit_actor" => Some(json!(self
                    .graph
                    .last_trace_hits
                    .first()
                    .map(|h| h.hit_actor.as_str())
                    .unwrap_or("None"))),
                "all_actors" => Some(json!(self
                    .graph
                    .last_trace_hits
                    .iter()
                    .map(|h| h.hit_actor.as_str())
                    .collect::<Vec<_>>()
                    .join(", "))),
                _ => Some(Value::Null),
            },
            SphereOverlapActors { .. } => match from_pin {
                "return_value" => Some(json!(!self.graph.last_overlap_actors.is_empty())),
                "count" => Some(json!(self.graph.last_overlap_actors.len() as i64)),
                "nearest_actor" => Some(json!(self
                    .graph
                    .last_overlap_actors
                    .first()
                    .map(|s| s.as_str())
                    .unwrap_or("None"))),
                "all_actors" => Some(json!(self.graph.last_overlap_actors.join(", "))),
                _ => Some(Value::Null),
            },
            BreakHitResult => {
                let hr = self
                    .eval_data_input(src_id, "hit", ctx)
                    .and_then(|v| crate::BpHitResult::from_json(&v))
                    .unwrap_or_else(|| self.graph.last_hit_result.clone());
                match from_pin {
                    "blocking_hit" => Some(json!(hr.blocking_hit)),
                    "time" => Some(json!(hr.time)),
                    "distance" => Some(json!(hr.distance)),
                    "location" => Some(json!(hr.location)),
                    "impact_point" => Some(json!(hr.impact_point)),
                    "impact_normal" => Some(json!(hr.impact_normal)),
                    "hit_actor" => Some(json!(hr.hit_actor)),
                    "hit_component" => Some(json!(hr.hit_component)),
                    "phys_mat" => Some(json!(hr.phys_mat)),
                    "trace_start" => Some(json!(hr.trace_start)),
                    "trace_end" => Some(json!(hr.trace_end)),
                    _ => Some(Value::Null),
                }
            }
            GetActorForwardVector { entity_name } => {
                let fwd = ctx
                    .world
                    .read()
                    .find_by_name(entity_name)
                    .map(|e| e.transform.forward().normalize_or_zero())
                    .unwrap_or(-glam::Vec3::Z);
                Some(json!(fwd.to_array()))
            }
            GetCameraRay { distance } => {
                let dist = self
                    .eval_data_input(src_id, "distance", ctx)
                    .and_then(|v| v.as_f64())
                    .map(|f| f as f32)
                    .unwrap_or(*distance)
                    .max(0.25);
                let (cam_pos, cam_fwd) = {
                    let w = ctx.world.read();
                    w.entities
                        .values()
                        .find(|e| e.active && (e.camera.is_some() || e.class_name == "CameraActor"))
                        .or_else(|| w.find_by_name("Remy_Player"))
                        .map(|e| {
                            (
                                e.transform.position + glam::Vec3::new(0.0, 1.45, 0.0),
                                e.transform.forward().normalize_or_zero(),
                            )
                        })
                        .unwrap_or((glam::Vec3::new(0.0, 1.6, 0.0), -glam::Vec3::Z))
                };
                match from_pin {
                    "start" => Some(json!(cam_pos.to_array())),
                    "forward" => Some(json!(cam_fwd.to_array())),
                    "end" => Some(json!((cam_pos + cam_fwd * dist).to_array())),
                    _ => Some(Value::Null),
                }
            }
            // Game-Dev Optimized Rust Pure Queries
            GameFindNearestActorByTag { tag } => {
                let origin = self.eval_vec3_input(src_id, "origin", ctx);
                let w = ctx.world.read();
                let mut best: Option<(String, Vec3, f32)> = None;
                for ent in w.entities.values() {
                    if !ent.active {
                        continue;
                    }
                    let tag_match = ent.tags.iter().any(|t| t.eq_ignore_ascii_case(tag))
                        || ent.class_name.eq_ignore_ascii_case(tag)
                        || ent.name.to_lowercase().contains(&tag.to_lowercase());
                    if tag_match {
                        let d = ent.transform.position.distance(origin);
                        if best.as_ref().is_none_or(|(_, _, bd)| d < *bd) {
                            best = Some((ent.name.clone(), ent.transform.position, d));
                        }
                    }
                }
                match from_pin {
                    "found" => Some(json!(best.is_some())),
                    "actor_name" => Some(json!(best.as_ref().map(|b| b.0.as_str()).unwrap_or(""))),
                    "location" => {
                        let p = best.as_ref().map(|b| b.1).unwrap_or(Vec3::ZERO);
                        Some(json!([p.x, p.y, p.z]))
                    }
                    _ => Some(json!(best.as_ref().map(|b| b.2).unwrap_or(f32::MAX))),
                }
            }
            GameCheckLineOfSight {
                from_entity,
                to_entity,
                max_dist,
            } => {
                let limit = {
                    let v = f_in("max_dist") as f32;
                    if v > 0.01 {
                        v
                    } else {
                        *max_dist
                    }
                };
                let w = ctx.world.read();
                let dist = match (w.find_by_name(from_entity), w.find_by_name(to_entity)) {
                    (Some(a), Some(b)) => a.transform.position.distance(b.transform.position),
                    _ => f32::MAX,
                };
                match from_pin {
                    "distance" => Some(json!(dist)),
                    _ => Some(json!(dist <= limit)),
                }
            }
            GameEvaluateDecisionAsset { asset_path } => {
                let Some(asset) =
                    engine_gameplay::ai_framework::DecisionAsset::load(asset_path).ok()
                else {
                    return Some(match from_pin {
                        "valid" => json!(false),
                        "action_id" | "next_state" => json!(""),
                        _ => json!(0),
                    });
                };
                let mut runtime = engine_gameplay::ai_framework::DecisionRuntime::default();
                let choice = runtime
                    .evaluate(
                        &asset,
                        |condition| {
                            self.graph
                                .variables
                                .get(condition)
                                .and_then(Value::as_bool)
                                .unwrap_or(false)
                        },
                        |curve| {
                            curve
                                .iter()
                                .map(|(_, score)| *score)
                                .fold(0.0_f32, f32::max)
                        },
                    )
                    .ok()
                    .flatten();
                match from_pin {
                    "valid" => Some(json!(choice.is_some())),
                    "action_id" => Some(json!(choice
                        .as_ref()
                        .map(|choice| choice.action_id.as_str())
                        .unwrap_or(""))),
                    "priority" => Some(json!(choice
                        .as_ref()
                        .map(|choice| choice.priority)
                        .unwrap_or(0))),
                    "next_state" => Some(json!(choice
                        .and_then(|choice| choice.next_state)
                        .unwrap_or_default())),
                    _ => Some(Value::Null),
                }
            }
            GameSmoothDampVec3 { speed } => {
                let cur = self.eval_vec3_input(src_id, "current", ctx);
                let tgt = self.eval_vec3_input(src_id, "target", ctx);
                let spd = {
                    let s = f_in("speed") as f32;
                    if s > 0.001 {
                        s
                    } else {
                        *speed
                    }
                };
                let alpha = 1.0 - (-spd * self.graph.last_dt.max(0.001)).exp();
                let out = cur.lerp(tgt, alpha.clamp(0.0, 1.0));
                Some(json!([out.x, out.y, out.z]))
            }
            GameCooldownGate { .. } => {
                let rem = self
                    .graph
                    .cooldown_state
                    .get(&src_id)
                    .copied()
                    .unwrap_or(0.0);
                Some(json!(rem))
            }
            GameWeightedRandom => {
                let w0 = f_in("w0").max(0.0);
                let w1 = f_in("w1").max(0.0);
                let w2 = f_in("w2").max(0.0);
                let total = (w0 + w1 + w2).max(1e-6);
                let t = (self
                    .graph
                    .variables
                    .get("__game_time")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.37)
                    * 12.9898)
                    .sin()
                    .abs()
                    .fract();
                let pick = t * total;
                let idx = if pick < w0 {
                    0
                } else if pick < w0 + w1 {
                    1
                } else {
                    2
                };
                Some(json!(idx))
            }
            GameApplyArmorDamage { armor_pct } => {
                let raw = f_in("raw_damage").max(0.0);
                let crit = {
                    let c = f_in("crit_mult");
                    if c > 0.01 {
                        c
                    } else {
                        1.0
                    }
                };
                let mit = (1.0 - (*armor_pct as f64).clamp(0.0, 0.95)).max(0.05);
                Some(json!(raw * crit * mit))
            }
            GamePredictInterceptPos { projectile_speed } => {
                let shooter = self.eval_vec3_input(src_id, "shooter", ctx);
                let tgt = self.eval_vec3_input(src_id, "target_pos", ctx);
                let vel = self.eval_vec3_input(src_id, "target_vel", ctx);
                let dist = shooter.distance(tgt);
                let t_hit = dist / projectile_speed.max(1.0);
                let aim = tgt + vel * t_hit;
                Some(json!([aim.x, aim.y, aim.z]))
            }
            GameHasGameplayTag { entity_name, tag } => {
                let e_in = self.eval_string_input(src_id, "entity", ctx);
                let name = if e_in.is_empty() {
                    entity_name.as_str()
                } else {
                    e_in.as_str()
                };
                let has = ctx
                    .world
                    .read()
                    .find_by_name(name)
                    .is_some_and(|e| e.tags.iter().any(|t| t.eq_ignore_ascii_case(tag)));
                Some(json!(has))
            }
            SpawnVfx { tag, .. } | SpawnVfxAttached { tag, .. } => Some(json!(tag)),
            GetVfxStatus { instance_tag } => {
                let key_act = format!("__vfx_active_{}", instance_tag);
                let key_cnt = format!("__vfx_particles_{}", instance_tag);
                if from_pin == "particles" {
                    Some(
                        self.graph
                            .variables
                            .get(&key_cnt)
                            .cloned()
                            .unwrap_or_else(|| json!(0)),
                    )
                } else {
                    Some(
                        self.graph
                            .variables
                            .get(&key_act)
                            .cloned()
                            .unwrap_or_else(|| json!(true)),
                    )
                }
            }
            GasGetAttribute {
                entity_name,
                attribute_id,
            } => {
                let e_in = self.eval_string_input(src_id, "entity", ctx);
                let name = if e_in.is_empty() {
                    entity_name.as_str()
                } else {
                    e_in.as_str()
                };
                let var_key = format!("__gas_attr_{}_{}", name, attribute_id);
                let val = self
                    .graph
                    .variables
                    .get(&var_key)
                    .and_then(|v| v.as_f64())
                    .or_else(|| {
                        ctx.world
                            .read()
                            .find_by_name(name)
                            .and_then(|e| e.components.get("GameplayAttributes"))
                            .and_then(|c| c.get(attribute_id))
                            .and_then(|v| v.as_f64())
                    })
                    .unwrap_or(100.0);
                Some(json!(val))
            }
            GasActivateAbility { ability_id, .. } => {
                let key = format!("__gas_last_activated_{}", ability_id);
                Some(
                    self.graph
                        .variables
                        .get(&key)
                        .cloned()
                        .unwrap_or_else(|| json!(true)),
                )
            }
            FactionGetAttitude {
                faction_a,
                faction_b,
            } => {
                let same = faction_a.eq_ignore_ascii_case(faction_b);
                if from_pin == "is_hostile" {
                    Some(json!(!same))
                } else {
                    Some(json!(if same { "Allied" } else { "Hostile" }))
                }
            }
            _ => None,
        }
    }
}

impl BlueprintGraph {
    pub(crate) fn exec_rust_impure_node(
        &mut self,
        id: NodeId,
        kind: &BlueprintNodeKind,
        dt: f32,
        ctx: &EngineContext,
        steps: &mut usize,
    ) {
        use BlueprintNodeKind::*;
        match kind {
            RustTryPropagate => {
                let input = self.eval_data_input(id, "input", ctx);
                if let Some(val) = input
                    .as_ref()
                    .and_then(|v| v.get("Some").or_else(|| v.get("Ok")))
                    .cloned()
                {
                    self.variables.insert("__last_try".into(), val);
                    self.exec_from_pin(id, "ok_out", dt, ctx, steps);
                } else {
                    self.exec_from_pin(id, "err_out", dt, ctx, steps);
                }
            }
            RustMatchEnum {
                arm_a,
                arm_b,
                arm_c,
                ..
            } => {
                let val = self.eval_data_input(id, "value", ctx);
                let variant = val
                    .as_ref()
                    .and_then(|v| v.get("variant").and_then(|s| s.as_str()))
                    .unwrap_or("");
                let pin = if variant == arm_a {
                    "arm_a"
                } else if variant == arm_b {
                    "arm_b"
                } else if variant == arm_c {
                    "arm_c"
                } else {
                    "default"
                };
                self.exec_from_pin(id, pin, dt, ctx, steps);
            }
            RustBorrowMut { var_name } => {
                if let Some(new_val) = self.eval_data_input(id, "new_val", ctx) {
                    self.variables.insert(var_name.clone(), new_val);
                }
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            RustMoveValue { from_var, to_var } => {
                if let Some(val) = self.variables.remove(from_var) {
                    self.variables.insert(to_var.clone(), val);
                }
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            RustCallTraitMethod {
                trait_name,
                method_name,
            } => {
                let target = self.eval_string_input(id, "target", ctx);
                let arg = self.eval_data_input(id, "arg", ctx).unwrap_or(Value::Null);
                ctx.hooks.do_action(
                    &format!("bp.trait.{trait_name}.{method_name}"),
                    &format!("blueprint:{}", self.name),
                    &json!({ "target": target, "arg": arg }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            RustForEach { array_var } => {
                let items = self
                    .variables
                    .get(array_var)
                    .and_then(|v| v.as_array())
                    .cloned()
                    .unwrap_or_default();
                for (idx, elem) in items.into_iter().take(64).enumerate() {
                    self.variables.insert("__foreach_elem".into(), elem);
                    self.variables
                        .insert("__foreach_idx".into(), json!(idx as i64));
                    self.exec_from_pin(id, "loop_body", dt, ctx, steps);
                }
                self.exec_from_pin(id, "completed", dt, ctx, steps);
            }
            RustVecPop { array_var } => {
                if let Some(Value::Array(arr)) = self.variables.get_mut(array_var) {
                    let _ = arr.pop();
                }
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            RustVecRemove { array_var } => {
                let idx = self
                    .eval_data_input(id, "index", ctx)
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0)
                    .max(0) as usize;
                if let Some(Value::Array(arr)) = self.variables.get_mut(array_var) {
                    if idx < arr.len() {
                        arr.remove(idx);
                    }
                }
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            RustMapInsert { map_var } => {
                let key = self.eval_string_input(id, "key", ctx);
                let val = self
                    .eval_data_input(id, "value", ctx)
                    .unwrap_or(Value::Null);
                let entry = self
                    .variables
                    .entry(map_var.clone())
                    .or_insert_with(|| json!({}));
                if let Some(obj) = entry.as_object_mut() {
                    obj.insert(key, val);
                }
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            RustMapRemove { map_var } => {
                let key = self.eval_string_input(id, "key", ctx);
                if let Some(Value::Object(obj)) = self.variables.get_mut(map_var) {
                    obj.remove(&key);
                }
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            SetCameraFov { fov_deg } => {
                ctx.hooks
                    .do_action("camera.set_fov", &self.name, &json!({ "fov_deg": fov_deg }));
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlendToVirtualCamera {
                camera_name,
                blend_s,
            } => {
                ctx.hooks.do_action(
                    "camera.blend_to",
                    &self.name,
                    &json!({ "camera": camera_name, "blend_s": blend_s }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            PlayCinematicSequence { sequence_name } => {
                ctx.hooks.do_action(
                    "sequencer.play",
                    &self.name,
                    &json!({ "sequence": sequence_name }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            SetWeatherPreset { preset } => {
                ctx.hooks.do_action(
                    "environment.set_weather",
                    &self.name,
                    &json!({ "preset": preset }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            SetTimeOfDay { hour } => {
                ctx.hooks
                    .do_action("environment.set_time", &self.name, &json!({ "hour": hour }));
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            SetDate { day_of_year } => {
                ctx.hooks.do_action(
                    "environment.set_date",
                    &self.name,
                    &json!({ "day_of_year": day_of_year }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            TransitionWeather { preset, duration_s } => {
                ctx.hooks.do_action(
                    "environment.transition_weather",
                    &self.name,
                    &json!({ "preset": preset, "duration_s": duration_s }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            SetCloudCoverage { coverage } => {
                ctx.hooks.do_action(
                    "environment.set_cloud_coverage",
                    &self.name,
                    &json!({ "coverage": coverage }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            SetWind {
                speed_mps,
                direction,
            } => {
                ctx.hooks.do_action(
                    "environment.set_wind",
                    &self.name,
                    &json!({ "speed_mps": speed_mps, "direction": direction }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            SpawnWeatherVolume {
                name,
                preset,
                radius_m,
            } => {
                ctx.hooks.do_action(
                    "environment.spawn_weather_volume",
                    &self.name,
                    &json!({ "name": name, "preset": preset, "radius_m": radius_m }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            TriggerLightning {
                strike_pos,
                peak_intensity,
            } => {
                ctx.hooks.do_action(
                    "environment.trigger_lightning",
                    &self.name,
                    &json!({ "strike_pos": strike_pos, "peak_intensity": peak_intensity }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            StartRain { intensity } => {
                ctx.hooks.do_action(
                    "environment.start_rain",
                    &self.name,
                    &json!({ "intensity": intensity }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            StopRain => {
                ctx.hooks
                    .do_action("environment.stop_rain", &self.name, &json!({}));
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            StartSnow { intensity } => {
                ctx.hooks.do_action(
                    "environment.start_snow",
                    &self.name,
                    &json!({ "intensity": intensity }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            SetFog { density } => {
                ctx.hooks.do_action(
                    "environment.set_fog",
                    &self.name,
                    &json!({ "density": density }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            EventOnWeatherChanged | EventOnSunrise | EventOnSunset | EventOnStormStarted => {
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            SetSurfaceWetness {
                entity_name,
                wetness,
            } => {
                ctx.hooks.do_action(
                    "material.set_wetness",
                    &self.name,
                    &json!({ "entity": entity_name, "wetness": wetness }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            PlaySpatialSound { cue_id } => {
                let loc = self.eval_vec3_input(id, "location", ctx);
                ctx.hooks.do_action(
                    "audio.play_3d",
                    &self.name,
                    &json!({ "cue": cue_id, "location": [loc.x, loc.y, loc.z] }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            SetAcousticPortal {
                portal_name,
                openness,
            } => {
                ctx.hooks.do_action(
                    "audio.set_portal",
                    &self.name,
                    &json!({ "portal": portal_name, "openness": openness }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            TriggerFracture {
                entity_name,
                energy_j,
            } => {
                ctx.hooks.do_action(
                    "destruction.fracture",
                    &self.name,
                    &json!({ "entity": entity_name, "energy_j": energy_j }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            SetTimeDilation { scale } => {
                ctx.hooks.do_action(
                    "engine.set_time_dilation",
                    &self.name,
                    &json!({ "scale": scale }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            // Pre-Rendered Backgrounds & Fixed Camera Hooks
            SetPreRenderedMode { enabled } => {
                let en = self
                    .eval_data_input(id, "enabled", ctx)
                    .and_then(|v| v.as_bool())
                    .unwrap_or(*enabled);
                ctx.hooks.do_action(
                    "prerendered.set_mode",
                    &self.name,
                    &json!({ "enabled": en }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            SetPreRenderedPlate {
                plate_path,
                depth_mask_path,
            } => {
                let p_in = self.eval_string_input(id, "plate_path", ctx);
                let d_in = self.eval_string_input(id, "depth_mask_path", ctx);
                let plate = if p_in.is_empty() {
                    plate_path.clone()
                } else {
                    p_in
                };
                let depth = if d_in.is_empty() {
                    depth_mask_path.clone()
                } else {
                    d_in
                };
                ctx.hooks.do_action(
                    "prerendered.set_plate",
                    &self.name,
                    &json!({ "plate_path": plate, "depth_mask_path": depth }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            AddFixedCameraZone {
                zone_id,
                plate_path,
                fov_deg,
            } => {
                let tmin = self.eval_vec3_input(id, "trigger_min", ctx);
                let tmax = self.eval_vec3_input(id, "trigger_max", ctx);
                let cpos = self.eval_vec3_input(id, "camera_pos", ctx);
                let ctgt = self.eval_vec3_input(id, "camera_target", ctx);
                ctx.hooks.do_action(
                    "prerendered.add_zone",
                    &self.name,
                    &json!({
                        "zone_id": zone_id,
                        "plate_path": plate_path,
                        "fov": fov_deg,
                        "trigger_min": [tmin.x, tmin.y, tmin.z],
                        "trigger_max": [tmax.x, tmax.y, tmax.z],
                        "camera_pos": [cpos.x, cpos.y, cpos.z],
                        "camera_target": [ctgt.x, ctgt.y, ctgt.z],
                    }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            SetFixedCamera { fov_deg } => {
                let cpos = self.eval_vec3_input(id, "camera_pos", ctx);
                let ctgt = self.eval_vec3_input(id, "camera_target", ctx);
                let fov = self
                    .eval_data_input(id, "fov", ctx)
                    .and_then(|v| v.as_f64())
                    .map(|f| f as f32)
                    .unwrap_or(*fov_deg);
                ctx.hooks.do_action(
                    "prerendered.set_camera",
                    &self.name,
                    &json!({
                        "camera_pos": [cpos.x, cpos.y, cpos.z],
                        "camera_target": [ctgt.x, ctgt.y, ctgt.z],
                        "fov": fov,
                    }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            SetShadowCatcherOpacity { opacity } => {
                let op = self
                    .eval_data_input(id, "opacity", ctx)
                    .and_then(|v| v.as_f64())
                    .map(|f| f as f32)
                    .unwrap_or(*opacity);
                ctx.hooks.do_action(
                    "prerendered.set_shadow_opacity",
                    &self.name,
                    &json!({ "opacity": op }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            SetZoneLightFlicker {
                light_name,
                speed,
                amount,
            } => {
                let spd = self
                    .eval_data_input(id, "speed", ctx)
                    .and_then(|v| v.as_f64())
                    .map(|f| f as f32)
                    .unwrap_or(*speed);
                let amt = self
                    .eval_data_input(id, "amount", ctx)
                    .and_then(|v| v.as_f64())
                    .map(|f| f as f32)
                    .unwrap_or(*amount);
                ctx.hooks.do_action(
                    "prerendered.set_light_flicker",
                    &self.name,
                    &json!({ "light": light_name, "speed": spd, "amount": amt }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            TriggerCameraCut { zone_id, fade_s } => {
                let z_in = self.eval_string_input(id, "zone_id", ctx);
                let zid = if z_in.is_empty() {
                    zone_id.clone()
                } else {
                    z_in
                };
                self.variables
                    .insert("__active_camera_zone".into(), json!(zid));
                ctx.hooks.do_action(
                    "prerendered.trigger_cut",
                    &self.name,
                    &json!({ "zone_id": zid, "fade_s": fade_s }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            OpenLevelTravel {
                level_name,
                player_start_tag,
                fade_s,
            } => {
                let l_in = self.eval_string_input(id, "level_name", ctx);
                let mut target = if l_in.is_empty() {
                    level_name.clone()
                } else {
                    l_in
                };
                if target.trim().is_empty() || target.trim() == "L_Floor2" {
                    if let Some(title) = self.nodes.get(&id).map(|n| n.title.trim().to_string()) {
                        let low = title.to_ascii_lowercase();
                        if !title.is_empty()
                            && !low.starts_with("open level")
                            && low != "openlevel"
                            && low != "openleveltravel"
                        {
                            target = title;
                        }
                    }
                }
                ctx.logger.info(
                    "Blueprint",
                    format!(
                        "[{}] OpenLevelTravel -> '{}' (PlayerStart='{}', fade={:.2}s)",
                        self.name, target, player_start_tag, fade_s
                    ),
                );
                ctx.level_streaming.write().request_open_level(
                    target,
                    player_start_tag.clone(),
                    *fade_s,
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            LoadStreamLevel {
                level_name,
                make_visible,
            } => {
                let l_in = self.eval_string_input(id, "level_name", ctx);
                let target = if l_in.is_empty() {
                    level_name.clone()
                } else {
                    l_in
                };
                ctx.level_streaming
                    .write()
                    .request_load_stream(target, *make_visible);
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            UnloadStreamLevel { level_name } => {
                let l_in = self.eval_string_input(id, "level_name", ctx);
                let target = if l_in.is_empty() {
                    level_name.clone()
                } else {
                    l_in
                };
                ctx.level_streaming.write().request_unload_stream(target);
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            SetGameInstanceVar { key, value } => {
                let v = self.eval_data_input(id, "value", ctx).unwrap_or_else(|| {
                    serde_json::from_str(value).unwrap_or_else(|_| json!(value))
                });
                ctx.game_instance.write().set_var(key.clone(), v);
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            // Decoupled UE5 Blueprint Interface Message Dispatch!
            SendInterfaceMessage {
                interface_name,
                function_name,
                target_entity,
            } => {
                let t_in = self.eval_string_input(id, "target", ctx);
                let target = if t_in.is_empty() {
                    target_entity.clone()
                } else {
                    t_in
                };
                let fval = self
                    .eval_data_input(id, "float_val", ctx)
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                let sval = self.eval_string_input(id, "string_val", ctx);
                let vval = self.eval_vec3_input(id, "vec3_val", ctx);
                let is_broadcast = target.is_empty() || target == "*";
                let cls_name = if is_broadcast {
                    "*".to_string()
                } else {
                    ctx.world
                        .read()
                        .find_by_name(&target)
                        .map(|e| e.class_name.clone())
                        .unwrap_or_else(|| target.clone())
                };
                let implemented = is_broadcast
                    || ctx
                        .classes
                        .read()
                        .implements_interface(&cls_name, interface_name);
                self.variables
                    .insert("__last_bpi_handled".into(), json!(implemented));
                let msg_payload = json!({
                    "interface": interface_name,
                    "function": function_name,
                    "target": target,
                    "target_class": cls_name,
                    "sender": self.name,
                    "float_val": fval,
                    "string_val": sval,
                    "vec3_val": [vval.x, vval.y, vval.z],
                });
                // 1. Cross-Blueprint BPI delivery via BlueprintLibrary (resolves both ClassRegistry & graph.implemented_interfaces!)
                ctx.hooks.do_action("bpi.message", &self.name, &msg_payload);
                // 2. Direct engine/plugin hook broadcast
                if implemented {
                    let hook = format!("bpi.{}.{}", interface_name, function_name);
                    ctx.hooks.do_action(&hook, &self.name, &msg_payload);
                }
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            CastToClass {
                target_class,
                target_entity,
            } => {
                let t_in = self.eval_string_input(id, "target", ctx);
                let target = if t_in.is_empty() {
                    target_entity.clone()
                } else {
                    t_in
                };
                let cls_name = ctx
                    .world
                    .read()
                    .find_by_name(&target)
                    .map(|e| e.class_name.clone())
                    .unwrap_or_else(|| target.clone());
                let is_match = ctx.classes.read().is_a(&cls_name, target_class);
                if is_match {
                    self.exec_from_pin(id, "cast_ok", dt, ctx, steps);
                } else {
                    self.exec_from_pin(id, "cast_fail", dt, ctx, steps);
                }
            }
            GameCooldownGate { cooldown_s } => {
                let rem = self.cooldown_state.entry(id).or_insert(0.0);
                *rem = (*rem - dt.max(0.0)).max(0.0);
                if *rem <= 0.0001 {
                    *rem = cooldown_s.max(0.05);
                    self.exec_from_pin(id, "ready", dt, ctx, steps);
                } else {
                    self.exec_from_pin(id, "cooling", dt, ctx, steps);
                }
            }
            // === Advanced VFX Engine Complete Blueprint Execution (§14) ===
            SpawnVfx { system_name, tag } => {
                self.variables
                    .insert(format!("__vfx_active_{}", tag), json!(true));
                ctx.hooks.do_action(
                    "vfx.command",
                    &format!("blueprint:{}", self.name),
                    &json!({ "op": "spawn", "system_name": system_name, "tag": tag }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            SpawnVfxAttached {
                system_name,
                entity_name,
                socket_name,
                tag,
            } => {
                let off = self.eval_vec3_input(id, "offset", ctx);
                self.variables
                    .insert(format!("__vfx_active_{}", tag), json!(true));
                ctx.hooks.do_action(
                    "vfx.command",
                    &format!("blueprint:{}", self.name),
                    &json!({
                        "op": "spawn_attached",
                        "system_name": system_name,
                        "entity_name": entity_name,
                        "socket_name": socket_name,
                        "offset": [off.x, off.y, off.z],
                        "tag": tag,
                    }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            SpawnVfxAtLocation {
                system_name,
                location,
                scale,
                tag,
            } => {
                let loc = self
                    .eval_data_input(id, "location", ctx)
                    .and_then(|v| v.as_array().cloned())
                    .filter(|a| a.len() == 3)
                    .map(|a| {
                        [
                            a[0].as_f64().unwrap_or(0.0) as f32,
                            a[1].as_f64().unwrap_or(0.0) as f32,
                            a[2].as_f64().unwrap_or(0.0) as f32,
                        ]
                    })
                    .unwrap_or(*location);
                let sc = self
                    .eval_data_input(id, "scale", ctx)
                    .and_then(|v| v.as_f64())
                    .map(|v| v as f32)
                    .unwrap_or(*scale);
                self.variables
                    .insert(format!("__vfx_active_{}", tag), json!(true));
                ctx.hooks.do_action(
                    "niagara.spawn_at_location",
                    &format!("blueprint:{}", self.name),
                    &json!({ "system_name": system_name, "location": loc, "scale": sc, "tag": tag }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            SpawnVfxComposition {
                composition_id,
                location,
                scale,
            } => {
                let loc = self
                    .eval_data_input(id, "location", ctx)
                    .and_then(|v| v.as_array().cloned())
                    .filter(|a| a.len() == 3)
                    .map(|a| {
                        [
                            a[0].as_f64().unwrap_or(0.0) as f32,
                            a[1].as_f64().unwrap_or(0.0) as f32,
                            a[2].as_f64().unwrap_or(0.0) as f32,
                        ]
                    })
                    .unwrap_or(*location);
                let sc = self
                    .eval_data_input(id, "scale", ctx)
                    .and_then(|v| v.as_f64())
                    .map(|v| v as f32)
                    .unwrap_or(*scale);
                ctx.hooks.do_action(
                    "vfx.command",
                    &format!("blueprint:{}", self.name),
                    &json!({ "op": "spawn_composition", "composition_id": composition_id, "location": loc, "scale": sc }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            PlayVfx { instance_tag } => {
                self.variables
                    .insert(format!("__vfx_active_{}", instance_tag), json!(true));
                ctx.hooks.do_action(
                    "vfx.command",
                    &self.name,
                    &json!({ "op": "play", "tag": instance_tag }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            PauseVfx { instance_tag } => {
                self.variables
                    .insert(format!("__vfx_active_{}", instance_tag), json!(false));
                ctx.hooks.do_action(
                    "vfx.command",
                    &self.name,
                    &json!({ "op": "pause", "tag": instance_tag }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            StopVfx { instance_tag } | DestroyVfx { instance_tag } => {
                self.variables
                    .insert(format!("__vfx_active_{}", instance_tag), json!(false));
                ctx.hooks.do_action(
                    "vfx.command",
                    &self.name,
                    &json!({ "op": "destroy", "tag": instance_tag }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            SetVfxParameter {
                instance_tag,
                param_name,
                value,
            } => {
                let v = self
                    .eval_data_input(id, "value", ctx)
                    .and_then(|x| x.as_f64())
                    .map(|x| x as f32)
                    .unwrap_or(*value);
                ctx.hooks.do_action(
                    "niagara.set_user_param",
                    &self.name,
                    &json!({ "instance_tag": instance_tag, "param_name": param_name, "value": v }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            SetVfxColor { instance_tag, rgba } => {
                let mut c = *rgba;
                if self.eval_data_input(id, "rgb", ctx).is_some() {
                    let v = self.eval_vec3_input(id, "rgb", ctx);
                    c[0] = v.x;
                    c[1] = v.y;
                    c[2] = v.z;
                }
                if let Some(a) = self
                    .eval_data_input(id, "alpha", ctx)
                    .and_then(|v| v.as_f64())
                {
                    c[3] = a as f32;
                }
                ctx.hooks.do_action(
                    "vfx.command",
                    &self.name,
                    &json!({ "op": "set_color", "tag": instance_tag, "rgba": c }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            SetVfxIntensity {
                instance_tag,
                intensity,
            } => {
                let v = self
                    .eval_data_input(id, "value", ctx)
                    .and_then(|x| x.as_f64())
                    .map(|x| x as f32)
                    .unwrap_or(*intensity);
                ctx.hooks.do_action(
                    "niagara.set_user_param",
                    &self.name,
                    &json!({ "instance_tag": instance_tag, "param_name": "Intensity", "value": v }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            SetVfxDirection {
                instance_tag,
                direction,
            } => {
                let dir = if self.eval_data_input(id, "direction", ctx).is_some() {
                    let v = self.eval_vec3_input(id, "direction", ctx);
                    [v.x, v.y, v.z]
                } else {
                    *direction
                };
                ctx.hooks.do_action(
                    "vfx.command",
                    &self.name,
                    &json!({ "op": "set_direction", "tag": instance_tag, "direction": dir }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            SetVfxScale {
                instance_tag,
                scale,
            } => {
                let v = self
                    .eval_data_input(id, "value", ctx)
                    .and_then(|x| x.as_f64())
                    .map(|x| x as f32)
                    .unwrap_or(*scale);
                ctx.hooks.do_action(
                    "niagara.set_user_param",
                    &self.name,
                    &json!({ "instance_tag": instance_tag, "param_name": "Scale", "value": v }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            SetVfxQuality {
                instance_tag,
                quality,
            } => {
                ctx.hooks.do_action(
                    "vfx.command",
                    &self.name,
                    &json!({ "op": "set_quality", "tag": instance_tag, "quality": quality }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            TriggerVfxBurst {
                instance_tag,
                count,
            } => {
                let cnt = self
                    .eval_data_input(id, "count", ctx)
                    .and_then(|x| x.as_i64())
                    .map(|x| x.max(1) as u32)
                    .unwrap_or(*count);
                ctx.hooks.do_action(
                    "vfx.command",
                    &self.name,
                    &json!({ "op": "burst", "tag": instance_tag, "count": cnt }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            EnableVfxEmitter {
                instance_tag,
                emitter_name,
            } => {
                ctx.hooks.do_action("vfx.command", &self.name, &json!({ "op": "enable_emitter", "tag": instance_tag, "emitter": emitter_name, "enabled": true }));
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            DisableVfxEmitter {
                instance_tag,
                emitter_name,
            } => {
                ctx.hooks.do_action("vfx.command", &self.name, &json!({ "op": "enable_emitter", "tag": instance_tag, "emitter": emitter_name, "enabled": false }));
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            AttachVfxToSocket {
                instance_tag,
                entity_name,
                socket_name,
            } => {
                let off = self.eval_vec3_input(id, "offset", ctx);
                ctx.hooks.do_action(
                    "vfx.command",
                    &self.name,
                    &json!({
                        "op": "attach_socket",
                        "tag": instance_tag,
                        "entity_name": entity_name,
                        "socket_name": socket_name,
                        "offset": [off.x, off.y, off.z],
                    }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            SetVfxVectorField {
                instance_tag,
                strength,
                frequency,
            } => {
                ctx.hooks.do_action(
                    "vfx.command",
                    &self.name,
                    &json!({ "op": "set_vector_field", "tag": instance_tag, "strength": strength, "frequency": frequency }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            SetVfxCollisionMode {
                instance_tag,
                enabled,
                restitution,
            } => {
                ctx.hooks.do_action(
                    "vfx.command",
                    &self.name,
                    &json!({ "op": "set_collision", "tag": instance_tag, "enabled": enabled, "restitution": restitution }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            StartCombatAttack { input_kind } => {
                ctx.hooks.do_action(
                    "gameplay.command",
                    &self.name,
                    &json!({ "op": "combat_attack", "input_kind": input_kind }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            CancelCombatAttack => {
                ctx.hooks.do_action(
                    "gameplay.command",
                    &self.name,
                    &json!({ "op": "cancel_attack" }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            EquipWeaponAsset { weapon_id } => {
                ctx.hooks.do_action(
                    "gameplay.command",
                    &self.name,
                    &json!({ "op": "equip_item", "entity_name": "Player", "item_id": weapon_id, "slot": "MainHand" }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            DropEquippedWeapon => {
                ctx.hooks.do_action(
                    "gameplay.command",
                    &self.name,
                    &json!({ "op": "drop_weapon" }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            PerformCombatDodge => {
                ctx.hooks.do_action(
                    "gameplay.command",
                    &self.name,
                    &json!({ "op": "combat_dodge" }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            PerformCombatParry => {
                ctx.hooks.do_action(
                    "gameplay.command",
                    &self.name,
                    &json!({ "op": "combat_parry" }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            GasSetAttributeBase {
                entity_name,
                attribute_id,
                value,
            } => {
                let v = self
                    .eval_data_input(id, "value", ctx)
                    .and_then(|x| x.as_f64())
                    .map(|x| x as f32)
                    .unwrap_or(*value);
                self.variables.insert(
                    format!("__gas_attr_{}_{}", entity_name, attribute_id),
                    json!(v),
                );
                {
                    let mut w = ctx.world.write();
                    if let Some(eid) = w.find_by_name(entity_name).map(|e| e.id) {
                        if let Some(e) = w.get_mut(eid) {
                            let obj = e
                                .components
                                .entry("GameplayAttributes".into())
                                .or_insert_with(|| json!({}));
                            if let Some(map) = obj.as_object_mut() {
                                map.insert(attribute_id.clone(), json!(v));
                            }
                        }
                    }
                }
                ctx.hooks.do_action(
                    "gameplay.command",
                    &self.name,
                    &json!({ "op": "set_attribute", "entity_name": entity_name, "attribute_id": attribute_id, "value": v }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            GasActivateAbility {
                entity_name,
                ability_id,
            } => {
                self.variables
                    .insert(format!("__gas_last_activated_{}", ability_id), json!(true));
                ctx.hooks.do_action(
                    "gameplay.command",
                    &self.name,
                    &json!({ "op": "activate_ability", "entity_name": entity_name, "ability_id": ability_id }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            GasApplyEffect {
                entity_name,
                effect_id,
                magnitude,
                duration_s,
            } => {
                let mag = self
                    .eval_data_input(id, "magnitude", ctx)
                    .and_then(|x| x.as_f64())
                    .map(|x| x as f32)
                    .unwrap_or(*magnitude);
                ctx.hooks.do_action(
                    "gameplay.command",
                    &self.name,
                    &json!({ "op": "apply_effect", "entity_name": entity_name, "effect_id": effect_id, "magnitude": mag, "duration_s": duration_s }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            GasAddGameplayTag { entity_name, tag } => {
                {
                    let mut w = ctx.world.write();
                    if let Some(eid) = w.find_by_name(entity_name).map(|e| e.id) {
                        let _ = w.add_tag(eid, tag.clone());
                    }
                }
                ctx.hooks.do_action(
                    "gameplay.command",
                    &self.name,
                    &json!({ "op": "add_tag", "entity_name": entity_name, "tag": tag }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            GasRemoveGameplayTag { entity_name, tag } => {
                {
                    let mut w = ctx.world.write();
                    if let Some(eid) = w.find_by_name(entity_name).map(|e| e.id) {
                        let _ = w.remove_tag(eid, tag);
                    }
                }
                ctx.hooks.do_action(
                    "gameplay.command",
                    &self.name,
                    &json!({ "op": "remove_tag", "entity_name": entity_name, "tag": tag }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            InventoryGiveItem {
                entity_name,
                item_id,
                quantity,
            } => {
                ctx.hooks.do_action(
                    "gameplay.command",
                    &self.name,
                    &json!({ "op": "give_item", "entity_name": entity_name, "item_id": item_id, "quantity": quantity }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            InventoryEquipItem {
                entity_name,
                item_id,
                slot,
            } => {
                ctx.hooks.do_action(
                    "gameplay.command",
                    &self.name,
                    &json!({ "op": "equip_item", "entity_name": entity_name, "item_id": item_id, "slot": slot }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            InteractionTrigger {
                actor_name,
                target_name,
                action_id,
            } => {
                ctx.hooks.do_action(
                    "gameplay.command",
                    &self.name,
                    &json!({ "op": "trigger_interaction", "actor_name": actor_name, "target_name": target_name, "action_id": action_id }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            _ => {}
        }
    }

    pub(crate) fn eval_opt_vec3_input(
        &self,
        node_id: NodeId,
        pin: &str,
        ctx: &EngineContext,
    ) -> Option<glam::Vec3> {
        let v = self.eval_data_input(node_id, pin, ctx)?;
        let a = v.as_array()?;
        Some(glam::Vec3::new(
            a.first().and_then(|x| x.as_f64()).unwrap_or(0.0) as f32,
            a.get(1).and_then(|x| x.as_f64()).unwrap_or(0.0) as f32,
            a.get(2).and_then(|x| x.as_f64()).unwrap_or(0.0) as f32,
        ))
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn run_single_trace(
        &mut self,
        id: NodeId,
        shape_label: &str,
        origin_entity: &str,
        distance: f32,
        shape: crate::trace::TraceShape,
        channel_or_object: &str,
        ignore_self: bool,
        ignore_actors: &str,
        draw_debug: &str,
        debug_duration: f32,
        out_hit_actor_var: &str,
        out_hit_distance_var: &str,
        log_hit: bool,
        dt: f32,
        ctx: &EngineContext,
        steps: &mut usize,
    ) {
        let pin_start = self.eval_opt_vec3_input(id, "start", ctx);
        let pin_end = self.eval_opt_vec3_input(id, "end", ctx);
        let extra_ign = self.eval_string_input(id, "ignore_actor", ctx);
        let (start, end, ignore_id) = crate::trace::resolve_trace_segment(
            ctx,
            origin_entity,
            distance,
            pin_start,
            pin_end,
            ignore_self,
        );
        let mut ignore_names: Vec<String> = ignore_actors
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        if !extra_ign.is_empty() {
            ignore_names.push(extra_ign);
        }
        let hits = crate::trace::execute_trace(
            ctx,
            &crate::trace::TraceQuery {
                start,
                end,
                shape,
                channel_or_object,
                ignore_entity: ignore_id,
                ignore_names,
                multi: false,
            },
        );
        let first = hits.into_iter().next();
        crate::trace::emit_debug_trace(
            ctx,
            &self.name,
            shape_label,
            start,
            end,
            first.as_ref(),
            draw_debug,
            debug_duration,
        );
        if let Some(hr) = first {
            if !out_hit_actor_var.is_empty() {
                self.variables.insert(
                    out_hit_actor_var.to_string(),
                    Value::String(hr.hit_actor.clone()),
                );
            }
            if !out_hit_distance_var.is_empty() {
                self.variables
                    .insert(out_hit_distance_var.to_string(), json!(hr.distance));
            }
            if log_hit {
                ctx.logger.info(
                    "Raycast",
                    format!(
                        "[{}] {} [{}] HIT '{}' at {:.2}m (Mat: {})",
                        self.name,
                        shape_label,
                        channel_or_object,
                        hr.hit_actor,
                        hr.distance,
                        hr.phys_mat
                    ),
                );
            }
            ctx.hooks.do_action(
                "blueprint.raycast_hit",
                &format!("blueprint:{}", self.name),
                &json!({
                    "origin": origin_entity,
                    "channel": channel_or_object,
                    "hit_actor": hr.hit_actor,
                    "distance": hr.distance,
                    "hit_pos": hr.impact_point,
                    "hit_normal": hr.impact_normal,
                    "phys_mat": hr.phys_mat,
                }),
            );
            self.last_hit_result = hr.clone();
            self.last_trace_hits = vec![hr];
            self.exec_from_pin(id, "hit", dt, ctx, steps);
        } else {
            if !out_hit_actor_var.is_empty() {
                self.variables
                    .insert(out_hit_actor_var.to_string(), Value::String("None".into()));
            }
            if !out_hit_distance_var.is_empty() {
                self.variables
                    .insert(out_hit_distance_var.to_string(), json!(0.0));
            }
            if log_hit {
                ctx.logger.info(
                    "Raycast",
                    format!(
                        "[{}] {} [{}] -> Miss ({:.1}m)",
                        self.name,
                        shape_label,
                        channel_or_object,
                        start.distance(end)
                    ),
                );
            }
            self.last_hit_result = crate::BpHitResult::miss(start, end);
            self.last_trace_hits.clear();
            self.exec_from_pin(id, "miss", dt, ctx, steps);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn run_multi_trace(
        &mut self,
        id: NodeId,
        shape_label: &str,
        origin_entity: &str,
        distance: f32,
        shape: crate::trace::TraceShape,
        channel_or_object: &str,
        ignore_self: bool,
        ignore_actors: &str,
        draw_debug: &str,
        debug_duration: f32,
        dt: f32,
        ctx: &EngineContext,
        steps: &mut usize,
    ) {
        let pin_start = self.eval_opt_vec3_input(id, "start", ctx);
        let pin_end = self.eval_opt_vec3_input(id, "end", ctx);
        let extra_ign = self.eval_string_input(id, "ignore_actor", ctx);
        let (start, end, ignore_id) = crate::trace::resolve_trace_segment(
            ctx,
            origin_entity,
            distance,
            pin_start,
            pin_end,
            ignore_self,
        );
        let mut ignore_names: Vec<String> = ignore_actors
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        if !extra_ign.is_empty() {
            ignore_names.push(extra_ign);
        }
        let hits = crate::trace::execute_trace(
            ctx,
            &crate::trace::TraceQuery {
                start,
                end,
                shape,
                channel_or_object,
                ignore_entity: ignore_id,
                ignore_names,
                multi: true,
            },
        );
        crate::trace::emit_debug_trace(
            ctx,
            &self.name,
            shape_label,
            start,
            end,
            hits.first(),
            draw_debug,
            debug_duration,
        );
        if let Some(first) = hits.first().cloned() {
            self.last_hit_result = first;
            self.last_trace_hits = hits;
            self.exec_from_pin(id, "hit", dt, ctx, steps);
        } else {
            self.last_hit_result = crate::BpHitResult::miss(start, end);
            self.last_trace_hits.clear();
            self.exec_from_pin(id, "miss", dt, ctx, steps);
        }
    }
}
