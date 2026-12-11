//! Complete Unreal Engine 5 Vector, Rotator, Transform & Actor-Transform Blueprint Library (`math_transform.rs`).
//!
//! Conventions:
//! - `Vec3` is represented as `[x, y, z]` (`glam::Vec3`).
//! - `Rotator` is represented as `[roll_deg, pitch_deg, yaw_deg]` (Euler degrees, converted via `glam::Quat::from_euler(EulerRot::YXZ, yaw, pitch, roll)`).
//! - `Transform` is represented as JSON `{ "location": [x,y,z], "rotation": [r,p,y], "scale": [sx,sy,sz] }`.

use crate::nodes::{BlueprintNodeKind, PinDef, PinType};
use crate::{BlueprintGraph, NodeId};
use engine_core::EngineContext;
use glam::{EulerRot, Quat, Vec3};
use serde_json::{json, Value};

/// Converts a UE5 Rotator `[roll_deg, pitch_deg, yaw_deg]` into a normalized `glam::Quat`.
pub fn rotator_to_quat(rot_deg: [f32; 3]) -> Quat {
    let roll = rot_deg[0].to_radians();
    let pitch = rot_deg[1].to_radians();
    let yaw = rot_deg[2].to_radians();
    Quat::from_euler(EulerRot::YXZ, yaw, pitch, roll).normalize()
}

/// Converts a `glam::Quat` back into a UE5 Rotator `[roll_deg, pitch_deg, yaw_deg]`.
pub fn quat_to_rotator(q: Quat) -> [f32; 3] {
    let (yaw, pitch, roll) = q.normalize().to_euler(EulerRot::YXZ);
    [roll.to_degrees(), pitch.to_degrees(), yaw.to_degrees()]
}

fn wrap_deg_180(mut a: f32) -> f32 {
    while a > 180.0 {
        a -= 360.0;
    }
    while a < -180.0 {
        a += 360.0;
    }
    a
}

pub fn parse_vec3(v: Option<Value>, default: Vec3) -> Vec3 {
    v.and_then(|val| {
        let a = val.as_array()?;
        Some(Vec3::new(
            a.first()?.as_f64()? as f32,
            a.get(1)?.as_f64()? as f32,
            a.get(2)?.as_f64()? as f32,
        ))
    })
    .unwrap_or(default)
}

pub fn parse_rotator(v: Option<Value>) -> [f32; 3] {
    let vec = parse_vec3(v, Vec3::ZERO);
    [vec.x, vec.y, vec.z]
}

pub fn parse_transform(v: Option<Value>) -> (Vec3, [f32; 3], Vec3) {
    if let Some(val) = v {
        let loc = parse_vec3(val.get("location").cloned(), Vec3::ZERO);
        let rot = parse_rotator(val.get("rotation").cloned());
        let scale = parse_vec3(val.get("scale").cloned(), Vec3::ONE);
        (loc, rot, scale)
    } else {
        (Vec3::ZERO, [0.0; 3], Vec3::ONE)
    }
}

pub fn encode_transform(loc: Vec3, rot: [f32; 3], scale: Vec3) -> Value {
    json!({
        "location": [loc.x, loc.y, loc.z],
        "rotation": [rot[0], rot[1], rot[2]],
        "scale": [scale.x, scale.y, scale.z],
    })
}

/// Pin definitions for all UE5 Vector, Rotator, Transform, Actor Transform & Scalar Math nodes.
pub(crate) fn math_transform_pins(kind: &BlueprintNodeKind) -> Option<(Vec<PinDef>, Vec<PinDef>)> {
    use BlueprintNodeKind::*;
    use PinType::*;
    let pair = match kind {
        // ── Extended Vector3 ──
        Vec3Mul | Vec3Div => (
            vec![PinDef::new("a", "A", Vec3), PinDef::new("b", "B", Vec3)],
            vec![PinDef::new("out", "Return", Vec3)],
        ),
        Vec3Distance2D => (
            vec![PinDef::new("a", "A", Vec3), PinDef::new("b", "B", Vec3)],
            vec![PinDef::new("out", "Return", Float)],
        ),
        Vec3Negate => (
            vec![PinDef::new("a", "In", Vec3)],
            vec![PinDef::new("out", "Return", Vec3)],
        ),
        Vec3LengthSquared => (
            vec![PinDef::new("a", "In", Vec3)],
            vec![PinDef::new("out", "Length Sq", Float)],
        ),
        Vec3ProjectOnTo => (
            vec![
                PinDef::new("a", "V", Vec3),
                PinDef::new("target", "Target", Vec3),
            ],
            vec![PinDef::new("out", "Return", Vec3)],
        ),
        Vec3ClampSize => (
            vec![
                PinDef::new("a", "In", Vec3),
                PinDef::new("min", "Min", Float),
                PinDef::new("max", "Max", Float),
            ],
            vec![PinDef::new("out", "Return", Vec3)],
        ),
        Vec3VInterpTo => (
            vec![
                PinDef::new("current", "Current", Vec3),
                PinDef::new("target", "Target", Vec3),
                PinDef::new("dt", "Delta Time", Float),
                PinDef::new("speed", "Interp Speed", Float),
            ],
            vec![PinDef::new("out", "Return", Vec3)],
        ),
        Vec3MoveTowards => (
            vec![
                PinDef::new("current", "Current", Vec3),
                PinDef::new("target", "Target", Vec3),
                PinDef::new("max_delta", "Max Delta", Float),
            ],
            vec![PinDef::new("out", "Return", Vec3)],
        ),
        Vec3RotateByRotator | Vec3UnrotateByRotator => (
            vec![
                PinDef::new("a", "Vector", Vec3),
                PinDef::new("rot", "Rotator", Rotator),
            ],
            vec![PinDef::new("out", "Return", Vec3)],
        ),

        // ── Complete UE5 Rotator ──
        ConstRotator(_) => (vec![], vec![PinDef::new("value", "Rot", Rotator)]),
        MakeRotator => (
            vec![
                PinDef::new("roll", "X (Roll)", Float),
                PinDef::new("pitch", "Y (Pitch)", Float),
                PinDef::new("yaw", "Z (Yaw)", Float),
            ],
            vec![PinDef::new("out", "Return", Rotator)],
        ),
        BreakRotator => (
            vec![PinDef::new("a", "In Rot", Rotator)],
            vec![
                PinDef::new("roll", "X (Roll)", Float),
                PinDef::new("pitch", "Y (Pitch)", Float),
                PinDef::new("yaw", "Z (Yaw)", Float),
            ],
        ),
        CombineRotators | DeltaRotator => (
            vec![
                PinDef::new("a", "A", Rotator),
                PinDef::new("b", "B", Rotator),
            ],
            vec![PinDef::new("out", "Return", Rotator)],
        ),
        InvertRotator => (
            vec![PinDef::new("a", "In Rot", Rotator)],
            vec![PinDef::new("out", "Return", Rotator)],
        ),
        RotatorLerp => (
            vec![
                PinDef::new("a", "A", Rotator),
                PinDef::new("b", "B", Rotator),
                PinDef::new("alpha", "Alpha", Float),
            ],
            vec![PinDef::new("out", "Return", Rotator)],
        ),
        RInterpTo => (
            vec![
                PinDef::new("current", "Current", Rotator),
                PinDef::new("target", "Target", Rotator),
                PinDef::new("dt", "Delta Time", Float),
                PinDef::new("speed", "Interp Speed", Float),
            ],
            vec![PinDef::new("out", "Return", Rotator)],
        ),
        FindLookAtRotation => (
            vec![
                PinDef::new("start", "Start", Vec3),
                PinDef::new("target", "Target", Vec3),
            ],
            vec![PinDef::new("out", "Return", Rotator)],
        ),
        GetForwardVector | GetRightVector | GetUpVector => (
            vec![PinDef::new("rot", "In Rot", Rotator)],
            vec![PinDef::new("out", "Return", Vec3)],
        ),
        MakeRotFromX => (
            vec![PinDef::new("x", "X (Forward)", Vec3)],
            vec![PinDef::new("out", "Return", Rotator)],
        ),

        // ── Complete UE5 Transform ──
        MakeTransform => (
            vec![
                PinDef::new("location", "Location", Vec3),
                PinDef::new("rotation", "Rotation", Rotator),
                PinDef::new("scale", "Scale", Vec3),
            ],
            vec![PinDef::new("out", "Return", Transform)],
        ),
        BreakTransform => (
            vec![PinDef::new("a", "In Transform", Transform)],
            vec![
                PinDef::new("location", "Location", Vec3),
                PinDef::new("rotation", "Rotation", Rotator),
                PinDef::new("scale", "Scale", Vec3),
            ],
        ),
        ComposeTransforms => (
            vec![
                PinDef::new("a", "A", Transform),
                PinDef::new("b", "B", Transform),
            ],
            vec![PinDef::new("out", "Return", Transform)],
        ),
        InvertTransform => (
            vec![PinDef::new("a", "T", Transform)],
            vec![PinDef::new("out", "Return", Transform)],
        ),
        TransformLocation | InverseTransformLocation => (
            vec![
                PinDef::new("t", "T", Transform),
                PinDef::new("location", "Location", Vec3),
            ],
            vec![PinDef::new("out", "Return", Vec3)],
        ),
        TransformDirection | InverseTransformDirection => (
            vec![
                PinDef::new("t", "T", Transform),
                PinDef::new("direction", "Direction", Vec3),
            ],
            vec![PinDef::new("out", "Return", Vec3)],
        ),
        TransformLerp => (
            vec![
                PinDef::new("a", "A", Transform),
                PinDef::new("b", "B", Transform),
                PinDef::new("alpha", "Alpha", Float),
            ],
            vec![PinDef::new("out", "Return", Transform)],
        ),

        // ── Complete UE5 Actor Transform & Orientation ──
        GetActorRotation { .. } => (vec![], vec![PinDef::new("out", "Rotation", Rotator)]),
        GetActorScale3D { .. } => (vec![], vec![PinDef::new("out", "Scale", Vec3)]),
        GetActorTransform { .. } => (vec![], vec![PinDef::new("out", "Transform", Transform)]),
        GetActorRightVector { .. } => (vec![], vec![PinDef::new("out", "Right", Vec3)]),
        GetActorUpVector { .. } => (vec![], vec![PinDef::new("out", "Up", Vec3)]),
        SetActorRotation { .. } => (
            vec![
                PinDef::new("exec_in", "", Exec),
                PinDef::new("rotation", "New Rotation", Rotator),
            ],
            vec![PinDef::new("exec_out", "", Exec)],
        ),
        SetActorTransform { .. } => (
            vec![
                PinDef::new("exec_in", "", Exec),
                PinDef::new("transform", "New Transform", Transform),
            ],
            vec![PinDef::new("exec_out", "", Exec)],
        ),
        AddActorWorldOffset { .. } => (
            vec![
                PinDef::new("exec_in", "", Exec),
                PinDef::new("delta", "Delta Location", Vec3),
            ],
            vec![PinDef::new("exec_out", "", Exec)],
        ),
        AddActorWorldRotation { .. } => (
            vec![
                PinDef::new("exec_in", "", Exec),
                PinDef::new("delta", "Delta Rotation", Rotator),
            ],
            vec![PinDef::new("exec_out", "", Exec)],
        ),

        // ── Essential UE5 Scalar Math ──
        MathFInterpTo => (
            vec![
                PinDef::new("current", "Current", Float),
                PinDef::new("target", "Target", Float),
                PinDef::new("dt", "Delta Time", Float),
                PinDef::new("speed", "Interp Speed", Float),
            ],
            vec![PinDef::new("out", "Return", Float)],
        ),
        MathMapRangeClamped => (
            vec![
                PinDef::new("value", "Value", Float),
                PinDef::new("in_a", "In Range A", Float),
                PinDef::new("in_b", "In Range B", Float),
                PinDef::new("out_a", "Out Range A", Float),
                PinDef::new("out_b", "Out Range B", Float),
            ],
            vec![PinDef::new("out", "Return", Float)],
        ),
        _ => return None,
    };
    Some(pair)
}

/// Evaluates pure UE5 Vector, Rotator, Transform, Actor getter & Scalar Math nodes.
pub(crate) fn eval_math_transform_pure(
    bp: &crate::runtime::PureEvaluation<'_>,
    node_id: NodeId,
    kind: &BlueprintNodeKind,
    from_pin: &str,
    ctx: &EngineContext,
) -> Option<Value> {
    use BlueprintNodeKind::*;
    match kind {
        // ── Extended Vector3 ──
        Vec3Mul => {
            let a = bp.eval_vec3_input(node_id, "a", ctx);
            let b = bp.eval_vec3_input(node_id, "b", ctx);
            let r = a * b;
            Some(json!([r.x, r.y, r.z]))
        }
        Vec3Div => {
            let a = bp.eval_vec3_input(node_id, "a", ctx);
            let b = bp.eval_vec3_input(node_id, "b", ctx);
            let r = Vec3::new(
                if b.x.abs() > 1e-6 { a.x / b.x } else { 0.0 },
                if b.y.abs() > 1e-6 { a.y / b.y } else { 0.0 },
                if b.z.abs() > 1e-6 { a.z / b.z } else { 0.0 },
            );
            Some(json!([r.x, r.y, r.z]))
        }
        Vec3Negate => {
            let a = bp.eval_vec3_input(node_id, "a", ctx);
            Some(json!([-a.x, -a.y, -a.z]))
        }
        Vec3LengthSquared => Some(json!(
            bp.eval_vec3_input(node_id, "a", ctx).length_squared() as f64
        )),
        Vec3Distance2D => {
            let a = bp.eval_vec3_input(node_id, "a", ctx);
            let b = bp.eval_vec3_input(node_id, "b", ctx);
            let dx = a.x - b.x;
            let dz = a.z - b.z;
            Some(json!((dx * dx + dz * dz).sqrt() as f64))
        }
        Vec3ProjectOnTo => {
            let v = bp.eval_vec3_input(node_id, "a", ctx);
            let t = bp.eval_vec3_input(node_id, "target", ctx);
            let len2 = t.length_squared();
            let r = if len2 > 1e-6 {
                t * (v.dot(t) / len2)
            } else {
                Vec3::ZERO
            };
            Some(json!([r.x, r.y, r.z]))
        }
        Vec3ClampSize => {
            let v = bp.eval_vec3_input(node_id, "a", ctx);
            let min_l = bp
                .eval_data_input(node_id, "min", ctx)
                .and_then(|x| x.as_f64())
                .unwrap_or(0.0) as f32;
            let max_l = bp
                .eval_data_input(node_id, "max", ctx)
                .and_then(|x| x.as_f64())
                .unwrap_or(1.0) as f32;
            let len = v.length();
            let r = if len > 1e-6 {
                v * (len.clamp(min_l, max_l.max(min_l)) / len)
            } else {
                Vec3::ZERO
            };
            Some(json!([r.x, r.y, r.z]))
        }
        Vec3VInterpTo => {
            let cur = bp.eval_vec3_input(node_id, "current", ctx);
            let tgt = bp.eval_vec3_input(node_id, "target", ctx);
            let dt = bp
                .eval_data_input(node_id, "dt", ctx)
                .and_then(|x| x.as_f64())
                .unwrap_or(bp.graph.last_dt as f64) as f32;
            let spd = bp
                .eval_data_input(node_id, "speed", ctx)
                .and_then(|x| x.as_f64())
                .unwrap_or(5.0) as f32;
            let alpha = if spd <= 0.0 {
                1.0
            } else {
                (1.0 - (-spd * dt.max(0.0)).exp()).clamp(0.0, 1.0)
            };
            let r = cur.lerp(tgt, alpha);
            Some(json!([r.x, r.y, r.z]))
        }
        Vec3MoveTowards => {
            let cur = bp.eval_vec3_input(node_id, "current", ctx);
            let tgt = bp.eval_vec3_input(node_id, "target", ctx);
            let max_d = bp
                .eval_data_input(node_id, "max_delta", ctx)
                .and_then(|x| x.as_f64())
                .unwrap_or(1.0) as f32;
            let diff = tgt - cur;
            let dist = diff.length();
            let r = if dist <= max_d || dist <= 1e-6 {
                tgt
            } else {
                cur + diff * (max_d / dist)
            };
            Some(json!([r.x, r.y, r.z]))
        }
        Vec3RotateByRotator => {
            let v = bp.eval_vec3_input(node_id, "a", ctx);
            let q = rotator_to_quat(parse_rotator(bp.eval_data_input(node_id, "rot", ctx)));
            let r = q * v;
            Some(json!([r.x, r.y, r.z]))
        }
        Vec3UnrotateByRotator => {
            let v = bp.eval_vec3_input(node_id, "a", ctx);
            let q =
                rotator_to_quat(parse_rotator(bp.eval_data_input(node_id, "rot", ctx))).inverse();
            let r = q * v;
            Some(json!([r.x, r.y, r.z]))
        }

        // ── Complete UE5 Rotator ──
        ConstRotator(r) => Some(json!([r[0], r[1], r[2]])),
        MakeRotator => {
            let roll = bp
                .eval_data_input(node_id, "roll", ctx)
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0) as f32;
            let pitch = bp
                .eval_data_input(node_id, "pitch", ctx)
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0) as f32;
            let yaw = bp
                .eval_data_input(node_id, "yaw", ctx)
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0) as f32;
            Some(json!([roll, pitch, yaw]))
        }
        BreakRotator => {
            let r = parse_rotator(bp.eval_data_input(node_id, "a", ctx));
            match from_pin {
                "pitch" => Some(json!(r[1] as f64)),
                "yaw" => Some(json!(r[2] as f64)),
                _ => Some(json!(r[0] as f64)),
            }
        }
        CombineRotators => {
            let qa = rotator_to_quat(parse_rotator(bp.eval_data_input(node_id, "a", ctx)));
            let qb = rotator_to_quat(parse_rotator(bp.eval_data_input(node_id, "b", ctx)));
            let out = quat_to_rotator(qb * qa);
            Some(json!(out))
        }
        DeltaRotator => {
            let a = parse_rotator(bp.eval_data_input(node_id, "a", ctx));
            let b = parse_rotator(bp.eval_data_input(node_id, "b", ctx));
            Some(json!([
                wrap_deg_180(a[0] - b[0]),
                wrap_deg_180(a[1] - b[1]),
                wrap_deg_180(a[2] - b[2]),
            ]))
        }
        InvertRotator => {
            let q = rotator_to_quat(parse_rotator(bp.eval_data_input(node_id, "a", ctx)));
            Some(json!(quat_to_rotator(q.inverse())))
        }
        RotatorLerp => {
            let qa = rotator_to_quat(parse_rotator(bp.eval_data_input(node_id, "a", ctx)));
            let qb = rotator_to_quat(parse_rotator(bp.eval_data_input(node_id, "b", ctx)));
            let alpha = bp
                .eval_data_input(node_id, "alpha", ctx)
                .and_then(|v| v.as_f64())
                .unwrap_or(0.5) as f32;
            Some(json!(quat_to_rotator(qa.slerp(qb, alpha.clamp(0.0, 1.0)))))
        }
        RInterpTo => {
            let qa = rotator_to_quat(parse_rotator(bp.eval_data_input(node_id, "current", ctx)));
            let qb = rotator_to_quat(parse_rotator(bp.eval_data_input(node_id, "target", ctx)));
            let dt = bp
                .eval_data_input(node_id, "dt", ctx)
                .and_then(|x| x.as_f64())
                .unwrap_or(bp.graph.last_dt as f64) as f32;
            let spd = bp
                .eval_data_input(node_id, "speed", ctx)
                .and_then(|x| x.as_f64())
                .unwrap_or(5.0) as f32;
            let alpha = if spd <= 0.0 {
                1.0
            } else {
                (1.0 - (-spd * dt.max(0.0)).exp()).clamp(0.0, 1.0)
            };
            Some(json!(quat_to_rotator(qa.slerp(qb, alpha))))
        }
        FindLookAtRotation => {
            let start = bp.eval_vec3_input(node_id, "start", ctx);
            let target = bp.eval_vec3_input(node_id, "target", ctx);
            let dir = (target - start).normalize_or_zero();
            if dir.length_squared() < 1e-6 {
                return Some(json!([0.0, 0.0, 0.0]));
            }
            let yaw = dir.x.atan2(dir.z).to_degrees();
            let horiz = (dir.x * dir.x + dir.z * dir.z).sqrt();
            let pitch = (-dir.y).atan2(horiz).to_degrees();
            Some(json!([0.0_f32, pitch, yaw]))
        }
        GetForwardVector => {
            let q = rotator_to_quat(parse_rotator(bp.eval_data_input(node_id, "rot", ctx)));
            let f = q * Vec3::Z;
            Some(json!([f.x, f.y, f.z]))
        }
        GetRightVector => {
            let q = rotator_to_quat(parse_rotator(bp.eval_data_input(node_id, "rot", ctx)));
            let r = q * Vec3::X;
            Some(json!([r.x, r.y, r.z]))
        }
        GetUpVector => {
            let q = rotator_to_quat(parse_rotator(bp.eval_data_input(node_id, "rot", ctx)));
            let u = q * Vec3::Y;
            Some(json!([u.x, u.y, u.z]))
        }
        MakeRotFromX => {
            let dir = bp.eval_vec3_input(node_id, "x", ctx).normalize_or_zero();
            if dir.length_squared() < 1e-6 {
                return Some(json!([0.0, 0.0, 0.0]));
            }
            let yaw = dir.x.atan2(dir.z).to_degrees();
            let horiz = (dir.x * dir.x + dir.z * dir.z).sqrt();
            let pitch = (-dir.y).atan2(horiz).to_degrees();
            Some(json!([0.0_f32, pitch, yaw]))
        }

        // ── Complete UE5 Transform ──
        MakeTransform => {
            let loc = bp.eval_vec3_input(node_id, "location", ctx);
            let rot = parse_rotator(bp.eval_data_input(node_id, "rotation", ctx));
            let scale = parse_vec3(bp.eval_data_input(node_id, "scale", ctx), Vec3::ONE);
            Some(encode_transform(loc, rot, scale))
        }
        BreakTransform => {
            let (loc, rot, scale) = parse_transform(bp.eval_data_input(node_id, "a", ctx));
            match from_pin {
                "rotation" => Some(json!(rot)),
                "scale" => Some(json!([scale.x, scale.y, scale.z])),
                _ => Some(json!([loc.x, loc.y, loc.z])),
            }
        }
        ComposeTransforms => {
            let (la, ra, sa) = parse_transform(bp.eval_data_input(node_id, "a", ctx));
            let (lb, rb, sb) = parse_transform(bp.eval_data_input(node_id, "b", ctx));
            let qa = rotator_to_quat(ra);
            let qb = rotator_to_quat(rb);
            let loc = lb + qb * (sb * la);
            let rot = quat_to_rotator(qb * qa);
            let scale = sa * sb;
            Some(encode_transform(loc, rot, scale))
        }
        InvertTransform => {
            let (loc, rot, scale) = parse_transform(bp.eval_data_input(node_id, "a", ctx));
            let inv_q = rotator_to_quat(rot).inverse();
            let inv_s = Vec3::new(
                if scale.x.abs() > 1e-6 {
                    1.0 / scale.x
                } else {
                    0.0
                },
                if scale.y.abs() > 1e-6 {
                    1.0 / scale.y
                } else {
                    0.0
                },
                if scale.z.abs() > 1e-6 {
                    1.0 / scale.z
                } else {
                    0.0
                },
            );
            let inv_loc = inv_q * (-(loc * inv_s));
            Some(encode_transform(inv_loc, quat_to_rotator(inv_q), inv_s))
        }
        TransformLocation => {
            let (loc, rot, scale) = parse_transform(bp.eval_data_input(node_id, "t", ctx));
            let p = bp.eval_vec3_input(node_id, "location", ctx);
            let out = loc + rotator_to_quat(rot) * (p * scale);
            Some(json!([out.x, out.y, out.z]))
        }
        InverseTransformLocation => {
            let (loc, rot, scale) = parse_transform(bp.eval_data_input(node_id, "t", ctx));
            let p = bp.eval_vec3_input(node_id, "location", ctx);
            let unrot = rotator_to_quat(rot).inverse() * (p - loc);
            let out = Vec3::new(
                if scale.x.abs() > 1e-6 {
                    unrot.x / scale.x
                } else {
                    0.0
                },
                if scale.y.abs() > 1e-6 {
                    unrot.y / scale.y
                } else {
                    0.0
                },
                if scale.z.abs() > 1e-6 {
                    unrot.z / scale.z
                } else {
                    0.0
                },
            );
            Some(json!([out.x, out.y, out.z]))
        }
        TransformDirection => {
            let (_, rot, _) = parse_transform(bp.eval_data_input(node_id, "t", ctx));
            let d = bp.eval_vec3_input(node_id, "direction", ctx);
            let out = rotator_to_quat(rot) * d;
            Some(json!([out.x, out.y, out.z]))
        }
        InverseTransformDirection => {
            let (_, rot, _) = parse_transform(bp.eval_data_input(node_id, "t", ctx));
            let d = bp.eval_vec3_input(node_id, "direction", ctx);
            let out = rotator_to_quat(rot).inverse() * d;
            Some(json!([out.x, out.y, out.z]))
        }
        TransformLerp => {
            let (la, ra, sa) = parse_transform(bp.eval_data_input(node_id, "a", ctx));
            let (lb, rb, sb) = parse_transform(bp.eval_data_input(node_id, "b", ctx));
            let alpha = bp
                .eval_data_input(node_id, "alpha", ctx)
                .and_then(|v| v.as_f64())
                .unwrap_or(0.5) as f32;
            let a = alpha.clamp(0.0, 1.0);
            let loc = la.lerp(lb, a);
            let rot = quat_to_rotator(rotator_to_quat(ra).slerp(rotator_to_quat(rb), a));
            let scale = sa.lerp(sb, a);
            Some(encode_transform(loc, rot, scale))
        }

        // ── Actor Transform & Orientation Getters ──
        GetActorRotation { entity_name } => {
            let q = ctx
                .world
                .read()
                .find_by_name(entity_name)
                .map(|e| e.transform.rotation)
                .unwrap_or(Quat::IDENTITY);
            Some(json!(quat_to_rotator(q)))
        }
        GetActorScale3D { entity_name } => {
            let s = ctx
                .world
                .read()
                .find_by_name(entity_name)
                .map(|e| e.transform.scale)
                .unwrap_or(Vec3::ONE);
            Some(json!([s.x, s.y, s.z]))
        }
        GetActorTransform { entity_name } => {
            let t = ctx
                .world
                .read()
                .find_by_name(entity_name)
                .map(|e| e.transform)
                .unwrap_or_default();
            Some(encode_transform(
                t.position,
                quat_to_rotator(t.rotation),
                t.scale,
            ))
        }
        GetActorRightVector { entity_name } => {
            let r = ctx
                .world
                .read()
                .find_by_name(entity_name)
                .map(|e| (e.transform.rotation * Vec3::X).normalize_or_zero())
                .unwrap_or(Vec3::X);
            Some(json!([r.x, r.y, r.z]))
        }
        GetActorUpVector { entity_name } => {
            let u = ctx
                .world
                .read()
                .find_by_name(entity_name)
                .map(|e| (e.transform.rotation * Vec3::Y).normalize_or_zero())
                .unwrap_or(Vec3::Y);
            Some(json!([u.x, u.y, u.z]))
        }

        // ── Essential UE5 Scalar Math ──
        MathFInterpTo => {
            let cur = bp
                .eval_data_input(node_id, "current", ctx)
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0);
            let tgt = bp
                .eval_data_input(node_id, "target", ctx)
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0);
            let dt = bp
                .eval_data_input(node_id, "dt", ctx)
                .and_then(|v| v.as_f64())
                .unwrap_or(bp.graph.last_dt as f64);
            let spd = bp
                .eval_data_input(node_id, "speed", ctx)
                .and_then(|v| v.as_f64())
                .unwrap_or(5.0);
            let alpha = if spd <= 0.0 {
                1.0
            } else {
                (1.0 - (-spd * dt.max(0.0)).exp()).clamp(0.0, 1.0)
            };
            Some(json!(cur + (tgt - cur) * alpha))
        }
        MathMapRangeClamped => {
            let val = bp
                .eval_data_input(node_id, "value", ctx)
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0);
            let in_a = bp
                .eval_data_input(node_id, "in_a", ctx)
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0);
            let in_b = bp
                .eval_data_input(node_id, "in_b", ctx)
                .and_then(|v| v.as_f64())
                .unwrap_or(1.0);
            let out_a = bp
                .eval_data_input(node_id, "out_a", ctx)
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0);
            let out_b = bp
                .eval_data_input(node_id, "out_b", ctx)
                .and_then(|v| v.as_f64())
                .unwrap_or(1.0);
            let span = in_b - in_a;
            let pct = if span.abs() > 1e-9 {
                ((val - in_a) / span).clamp(0.0, 1.0)
            } else {
                0.0
            };
            Some(json!(out_a + (out_b - out_a) * pct))
        }
        _ => None,
    }
}

/// Executes impure Actor Transform Blueprint nodes (`SetActorRotation`, `SetActorTransform`,
/// `AddActorWorldOffset`, `AddActorWorldRotation`). Returns `true` if handled.
pub(crate) fn exec_actor_transform_node(
    bp: &mut BlueprintGraph,
    id: NodeId,
    kind: &BlueprintNodeKind,
    dt: f32,
    ctx: &EngineContext,
    steps: &mut usize,
) -> bool {
    use BlueprintNodeKind::*;
    match kind {
        SetActorRotation {
            entity_name,
            rotation,
        } => {
            let rot = bp
                .eval_data_input(id, "rotation", ctx)
                .map(|v| parse_rotator(Some(v)))
                .unwrap_or(*rotation);
            let q = rotator_to_quat(rot);
            let mut w = ctx.world.write();
            if let Some(eid) = w.find_by_name(entity_name).map(|e| e.id) {
                if let Some(e) = w.get_mut(eid) {
                    e.transform.rotation = q;
                }
            }
            drop(w);
            bp.exec_from_pin(id, "exec_out", dt, ctx, steps);
            true
        }
        SetActorTransform { entity_name } => {
            let (loc, rot, scale) = parse_transform(bp.eval_data_input(id, "transform", ctx));
            let mut w = ctx.world.write();
            if let Some(eid) = w.find_by_name(entity_name).map(|e| e.id) {
                if let Some(e) = w.get_mut(eid) {
                    e.transform.position = loc;
                    e.transform.rotation = rotator_to_quat(rot);
                    e.transform.scale = scale;
                }
            }
            drop(w);
            bp.exec_from_pin(id, "exec_out", dt, ctx, steps);
            true
        }
        AddActorWorldOffset { entity_name, delta } => {
            let d = bp
                .eval_data_input(id, "delta", ctx)
                .map(|v| parse_vec3(Some(v), Vec3::from_array(*delta)))
                .unwrap_or_else(|| Vec3::from_array(*delta));
            let mut w = ctx.world.write();
            if let Some(eid) = w.find_by_name(entity_name).map(|e| e.id) {
                if let Some(e) = w.get_mut(eid) {
                    e.transform.position += d;
                }
            }
            drop(w);
            bp.exec_from_pin(id, "exec_out", dt, ctx, steps);
            true
        }
        AddActorWorldRotation { entity_name, delta } => {
            let d = bp
                .eval_data_input(id, "delta", ctx)
                .map(|v| parse_rotator(Some(v)))
                .unwrap_or(*delta);
            let dq = rotator_to_quat(d);
            let mut w = ctx.world.write();
            if let Some(eid) = w.find_by_name(entity_name).map(|e| e.id) {
                if let Some(e) = w.get_mut(eid) {
                    e.transform.rotation = (dq * e.transform.rotation).normalize();
                }
            }
            drop(w);
            bp.exec_from_pin(id, "exec_out", dt, ctx, steps);
            true
        }
        _ => false,
    }
}
