//! Unreal Engine 5–Style 3D Raycast & Shape Trace Engine (`engine_scripting::trace`).
//!
//! Provides exact 3D Ray-AABB / Swept Sphere / Swept Box / Swept Capsule / Sphere Overlap
//! queries against `EngineContext::world` with:
//! - UE5 Trace Channels (`Visibility`, `Camera`, `Pawn`, `WorldStatic`, `WorldDynamic`, `Interactable`, `Weapon`, `PhysicsBody`)
//! - Exact Impact Point, Surface Impact Normal, Time `[0..1]`, Distance, Hit Actor, Hit Class & Physical Surface Material
//! - Multi-hit sorted results & `IgnoreSelf` / `IgnoreActors` filtering
//! - Debug visualization hook (`blueprint.debug_trace`) for `ForOneFrame` / `ForDuration` / `Persistent`.

use engine_core::world::{Entity, EntityId};
use engine_core::EngineContext;
use glam::Vec3;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// Full UE5 `FHitResult` returned by Line/Sphere/Box/Capsule Traces and unpacked by `BreakHitResult`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BpHitResult {
    pub blocking_hit: bool,
    pub time: f32,
    pub distance: f32,
    pub location: [f32; 3],
    pub impact_point: [f32; 3],
    pub impact_normal: [f32; 3],
    pub hit_actor: String,
    pub hit_component: String,
    pub phys_mat: String,
    pub trace_start: [f32; 3],
    pub trace_end: [f32; 3],
}

impl Default for BpHitResult {
    fn default() -> Self {
        Self {
            blocking_hit: false,
            time: 1.0,
            distance: 0.0,
            location: [0.0; 3],
            impact_point: [0.0; 3],
            impact_normal: [0.0, 1.0, 0.0],
            hit_actor: "None".into(),
            hit_component: String::new(),
            phys_mat: "Default".into(),
            trace_start: [0.0; 3],
            trace_end: [0.0; 3],
        }
    }
}

impl BpHitResult {
    pub fn miss(start: Vec3, end: Vec3) -> Self {
        Self {
            trace_start: start.to_array(),
            trace_end: end.to_array(),
            ..Self::default()
        }
    }

    pub fn to_json(&self) -> Value {
        json!({
            "blocking_hit": self.blocking_hit,
            "time": self.time,
            "distance": self.distance,
            "location": self.location,
            "impact_point": self.impact_point,
            "impact_normal": self.impact_normal,
            "hit_actor": self.hit_actor,
            "hit_component": self.hit_component,
            "phys_mat": self.phys_mat,
            "trace_start": self.trace_start,
            "trace_end": self.trace_end,
        })
    }

    pub fn from_json(v: &Value) -> Option<Self> {
        serde_json::from_value(v.clone()).ok()
    }
}

#[derive(Debug, Clone, Copy)]
pub enum TraceShape {
    Line,
    Sphere { radius: f32 },
    Box { half_extents: Vec3 },
    Capsule { radius: f32, half_height: f32 },
}

#[derive(Debug, Clone)]
pub struct TraceQuery<'a> {
    pub start: Vec3,
    pub end: Vec3,
    pub shape: TraceShape,
    pub channel_or_object: &'a str,
    pub ignore_entity: Option<EntityId>,
    pub ignore_names: Vec<String>,
    pub multi: bool,
}

/// Checks whether an entity matches a UE5 Trace Channel or Object Type filter.
fn entity_matches_channel(e: &Entity, channel: &str) -> bool {
    let ch = channel.trim().to_ascii_lowercase();
    if ch.is_empty() || ch == "visibility" || ch == "camera" || ch == "all" || ch == "any" {
        return true;
    }
    let cls = e.class_name.to_ascii_lowercase();
    let name = e.name.to_ascii_lowercase();
    let has_tag = |needle: &str| e.tags.iter().any(|t| t.eq_ignore_ascii_case(needle));

    match ch.as_str() {
        "pawn" | "character" | "enemy" => {
            cls.contains("character")
                || cls.contains("pawn")
                || cls.contains("zombie")
                || cls.contains("npc")
                || has_tag("Enemy")
                || has_tag("NPC")
                || has_tag("Player")
                || has_tag("Zombie")
        }
        "interactable" | "pickup" => {
            has_tag("Interactable")
                || has_tag("Pickup")
                || has_tag("Door")
                || has_tag("SaveTypewriter")
                || has_tag("HorrorNote")
                || name.contains("door")
                || name.contains("key")
                || name.contains("herb")
                || name.contains("typewriter")
        }
        "worldstatic" | "static" => {
            e.mesh.is_some()
                && !has_tag("Enemy")
                && !has_tag("NPC")
                && !has_tag("Player")
                && !cls.contains("character")
        }
        "worlddynamic" | "dynamic" | "physicsbody" | "physics" => {
            has_tag("Dynamic") || has_tag("Interactable") || has_tag("Enemy") || has_tag("Physics")
        }
        "weapon" | "combat" => {
            has_tag("Enemy") || has_tag("Zombie") || has_tag("Destructible") || e.mesh.is_some()
        }
        "destructible" => has_tag("Destructible") || cls.contains("destructible"),
        "vehicle" => has_tag("Vehicle") || cls.contains("vehicle"),
        custom => has_tag(custom) || cls.contains(custom) || name.contains(custom),
    }
}

/// Computes a conservative world-space AABB `(min, max)` for an entity.
fn entity_world_aabb(e: &Entity) -> (Vec3, Vec3) {
    let is_character = e
        .tags
        .iter()
        .any(|t| t == "Enemy" || t == "Zombie" || t == "NPC" || t == "Player")
        || e.class_name.contains("Character")
        || e.class_name.contains("Zombie");
    if is_character {
        let pos = e.transform.position;
        let r = 0.48 * e.transform.scale.x.abs().max(0.5);
        let h = 1.78 * e.transform.scale.y.abs().max(0.5);
        return (
            Vec3::new(pos.x - r, pos.y, pos.z - r),
            Vec3::new(pos.x + r, pos.y + h, pos.z + r),
        );
    }
    let half = (e.transform.scale.abs() * 0.5).max(Vec3::splat(0.35));
    (e.transform.position - half, e.transform.position + half)
}

/// Exact Ray-AABB slab intersection returning `(t_hit_0_to_1, surface_normal)`.
fn intersect_segment_aabb(start: Vec3, delta: Vec3, bmin: Vec3, bmax: Vec3) -> Option<(f32, Vec3)> {
    let mut tmin = 0.0_f32;
    let mut tmax = 1.0_f32;
    let mut hit_normal = Vec3::Y;

    let axes = [
        (start.x, delta.x, bmin.x, bmax.x, Vec3::NEG_X, Vec3::X),
        (start.y, delta.y, bmin.y, bmax.y, Vec3::NEG_Y, Vec3::Y),
        (start.z, delta.z, bmin.z, bmax.z, Vec3::NEG_Z, Vec3::Z),
    ];

    for (o, d, min_v, max_v, n_neg, n_pos) in axes {
        if d.abs() < 1e-7 {
            if o < min_v || o > max_v {
                return None;
            }
        } else {
            let inv = 1.0 / d;
            let mut t1 = (min_v - o) * inv;
            let mut t2 = (max_v - o) * inv;
            let mut n = n_neg;
            if t1 > t2 {
                std::mem::swap(&mut t1, &mut t2);
                n = n_pos;
            }
            if t1 > tmin {
                tmin = t1;
                hit_normal = n;
            }
            tmax = tmax.min(t2);
            if tmin > tmax {
                return None;
            }
        }
    }

    if (0.0..=1.0).contains(&tmin) {
        Some((tmin, hit_normal))
    } else {
        None
    }
}

/// Exact Ray-OBB intersection in entity-local space so rotated walls, doors & ramps hit accurately (§22).
fn intersect_segment_entity_obb(
    start: Vec3,
    delta: Vec3,
    e: &Entity,
    inflate: Vec3,
) -> Option<(f32, Vec3)> {
    let is_character = e
        .tags
        .iter()
        .any(|t| t == "Enemy" || t == "Zombie" || t == "NPC" || t == "Player")
        || e.class_name.contains("Character")
        || e.class_name.contains("Zombie");
    if is_character {
        let (mut bmin, mut bmax) = entity_world_aabb(e);
        bmin -= inflate;
        bmax += inflate;
        return intersect_segment_aabb(start, delta, bmin, bmax);
    }
    let rot = e.transform.rotation.normalize();
    let inv_rot = rot.inverse();
    let local_start = inv_rot * (start - e.transform.position);
    let local_delta = inv_rot * delta;
    let half = (e.transform.scale.abs() * 0.5).max(Vec3::splat(0.35)) + inflate;
    let (t, local_n) = intersect_segment_aabb(local_start, local_delta, -half, half)?;
    Some((t, (rot * local_n).normalize_or_zero()))
}

fn infer_phys_material(ctx: &EngineContext, e: &Entity) -> String {
    if let Some(mat_name) = e.material.as_deref() {
        if let Some(mat) = ctx.materials.read().get(mat_name) {
            if mat.physical.surface_type != engine_core::material::PhysicalSurfaceType::Custom {
                return format!("{:?}", mat.physical.surface_type);
            }
        }
    }
    for t in &e.tags {
        match t.to_ascii_lowercase().as_str() {
            "metal" | "iron" => return "Metal".into(),
            "wood" | "door" => return "Wood".into(),
            "flesh" | "enemy" | "zombie" => return "Flesh".into(),
            "glass" => return "Glass".into(),
            "rock" | "stone" | "concrete" => return "Rock".into(),
            "dirt" | "ground" => return "Dirt".into(),
            _ => {}
        }
    }
    let n = e.name.to_ascii_lowercase();
    if n.contains("door") || n.contains("desk") || n.contains("table") || n.contains("bed") {
        "Wood".into()
    } else if n.contains("zombie") || n.contains("enemy") {
        "Flesh".into()
    } else if n.contains("wall") || n.contains("floor") || n.contains("stone") {
        "Rock".into()
    } else if n.contains("lamp") || n.contains("pipe") || n.contains("metal") {
        "Metal".into()
    } else {
        "Default".into()
    }
}

/// Executes a 3D Line / Sphere / Box / Capsule Trace (single or multi-hit) against the world.
pub fn execute_trace(ctx: &EngineContext, q: &TraceQuery<'_>) -> Vec<BpHitResult> {
    let delta = q.end - q.start;
    let total_len = delta.length();
    if total_len < 1e-5 {
        return Vec::new();
    }

    let inflate = match q.shape {
        TraceShape::Line => Vec3::ZERO,
        TraceShape::Sphere { radius } => Vec3::splat(radius.max(0.01)),
        TraceShape::Box { half_extents } => half_extents.abs().max(Vec3::splat(0.01)),
        TraceShape::Capsule {
            radius,
            half_height,
        } => Vec3::new(
            radius.max(0.01),
            half_height.max(radius).max(0.01),
            radius.max(0.01),
        ),
    };

    let mut hits: Vec<BpHitResult> = Vec::new();
    let w = ctx.world.read();
    for e in w.entities.values() {
        if !e.active
            || (q.ignore_entity.is_some()
                && (Some(e.id) == q.ignore_entity || e.parent == q.ignore_entity))
        {
            continue;
        }
        if e.class_name == "PlayerStart"
            || e.class_name == "CameraActor"
            || e.class_name == "TriggerVolume"
            || e.tags
                .iter()
                .any(|t| t == "CharacterVisual" || t == "PlayerStart")
        {
            continue;
        }
        let resolved_name = e
            .parent
            .and_then(|pid| w.get(pid).map(|p| p.name.clone()))
            .unwrap_or_else(|| e.name.clone());
        if q.ignore_names.iter().any(|ign| {
            ign.eq_ignore_ascii_case(&e.name)
                || ign.eq_ignore_ascii_case(&resolved_name)
                || e.tags.iter().any(|t| t.eq_ignore_ascii_case(ign))
        }) {
            continue;
        }
        let is_enemy_root = e.tags.iter().any(|t| t == "Enemy" || t == "Zombie")
            && e.parent.is_none()
            && !e.tags.iter().any(|x| x == "CharacterVisual");
        if e.mesh.is_none() && e.trigger.is_none() && !is_enemy_root {
            continue;
        }
        if !entity_matches_channel(e, q.channel_or_object) {
            continue;
        }

        if let Some((t, normal)) = intersect_segment_entity_obb(q.start, delta, e, inflate) {
            let dist = t * total_len;
            if dist < 0.02 {
                continue;
            }
            let loc = q.start + delta * t;
            let impact_pt = loc - normal * inflate.length().min(0.5);
            hits.push(BpHitResult {
                blocking_hit: true,
                time: t,
                distance: dist,
                location: loc.to_array(),
                impact_point: impact_pt.to_array(),
                impact_normal: normal.to_array(),
                hit_actor: resolved_name,
                hit_component: e.class_name.clone(),
                phys_mat: infer_phys_material(ctx, e),
                trace_start: q.start.to_array(),
                trace_end: q.end.to_array(),
            });
        }
    }

    hits.sort_by(|a, b| {
        a.distance
            .partial_cmp(&b.distance)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    // Deduplicate same actor (when multi-part meshes share one parent actor)
    let mut seen = std::collections::HashSet::new();
    hits.retain(|h| seen.insert(h.hit_actor.clone()));

    if !q.multi && hits.len() > 1 {
        hits.truncate(1);
    }
    hits
}

/// Instant 3D Sphere Overlap query returning all matching actors sorted by distance from `center`.
pub fn execute_sphere_overlap(
    ctx: &EngineContext,
    center: Vec3,
    radius: f32,
    object_filter: &str,
    ignore_entity: Option<EntityId>,
    ignore_names: &[String],
) -> Vec<(String, f32)> {
    let r = radius.max(0.05);
    let mut out: Vec<(String, f32)> = Vec::new();
    let w = ctx.world.read();
    for e in w.entities.values() {
        if !e.active
            || (ignore_entity.is_some()
                && (Some(e.id) == ignore_entity || e.parent == ignore_entity))
        {
            continue;
        }
        if e.class_name == "PlayerStart"
            || e.class_name == "CameraActor"
            || e.tags
                .iter()
                .any(|t| t == "CharacterVisual" || t == "PlayerStart")
        {
            continue;
        }
        let resolved_name = e
            .parent
            .and_then(|pid| w.get(pid).map(|p| p.name.clone()))
            .unwrap_or_else(|| e.name.clone());
        if ignore_names.iter().any(|ign| {
            ign.eq_ignore_ascii_case(&e.name)
                || ign.eq_ignore_ascii_case(&resolved_name)
                || e.tags.iter().any(|t| t.eq_ignore_ascii_case(ign))
        }) {
            continue;
        }
        if !entity_matches_channel(e, object_filter) {
            continue;
        }
        let (bmin, bmax) = entity_world_aabb(e);
        let closest = center.clamp(bmin, bmax);
        let d = center.distance(closest);
        if d <= r {
            out.push((resolved_name, d));
        }
    }
    out.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
    let mut seen = std::collections::HashSet::new();
    out.retain(|(n, _)| seen.insert(n.clone()));
    out
}

/// Resolves `(start, end, ignore_id)` from optional Vec3 pins OR fallback `origin_entity` + `distance`.
pub fn resolve_trace_segment(
    ctx: &EngineContext,
    origin_entity: &str,
    distance: f32,
    pin_start: Option<Vec3>,
    pin_end: Option<Vec3>,
    ignore_self: bool,
) -> (Vec3, Vec3, Option<EntityId>) {
    let w = ctx.world.read();
    let found = if !origin_entity.is_empty() {
        w.find_by_name(origin_entity)
    } else {
        None
    };
    let origin_id = if ignore_self {
        found.map(|e| e.id)
    } else {
        None
    };
    let default_start = found
        .map(|e| e.transform.position + Vec3::new(0.0, 1.35, 0.0))
        .unwrap_or(Vec3::new(0.0, 1.35, 0.0));
    let default_fwd = found
        .map(|e| e.transform.forward().normalize_or_zero())
        .filter(|v| v.length_squared() > 0.01)
        .unwrap_or(-Vec3::Z);
    let start = pin_start.unwrap_or(default_start);
    let end = pin_end.unwrap_or(start + default_fwd * distance.max(0.25));
    (start, end, origin_id)
}

/// Emits a debug trace draw event when `draw_debug != "None"` so the viewport can render debug rays.
pub fn emit_debug_trace(
    ctx: &EngineContext,
    bp_name: &str,
    shape_name: &str,
    start: Vec3,
    end: Vec3,
    hit: Option<&BpHitResult>,
    draw_debug: &str,
    duration: f32,
) {
    if draw_debug.is_empty() || draw_debug.eq_ignore_ascii_case("None") {
        return;
    }
    ctx.hooks.do_action(
        "blueprint.debug_trace",
        &format!("blueprint:{}", bp_name),
        &json!({
            "shape": shape_name,
            "start": start.to_array(),
            "end": end.to_array(),
            "hit": hit.is_some(),
            "impact_point": hit.map(|h| h.impact_point),
            "impact_normal": hit.map(|h| h.impact_normal),
            "mode": draw_debug,
            "duration": duration.max(0.05),
        }),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BlueprintGraph, BlueprintNodeKind};
    use engine_core::world::{Entity, Transform};

    fn make_test_ctx() -> EngineContext {
        let ctx = EngineContext::new();
        let mut w = ctx.world.write();
        w.spawn(
            Entity::new("Stone_Wall")
                .with_class("StaticMeshActor")
                .with_transform(Transform::from_xyz(0.0, 1.0, -4.0))
                .with_mesh("cube", "default")
                .with_tag("Rock"),
        );
        w.spawn(
            Entity::new("Locked_Door")
                .with_class("BP_Door")
                .with_transform(Transform::from_xyz(0.0, 1.0, -8.0))
                .with_mesh("cube", "default")
                .with_tag("Interactable")
                .with_tag("Wood"),
        );
        w.spawn(
            Entity::new("Side_Crate")
                .with_class("StaticMeshActor")
                .with_transform(Transform::from_xyz(1.1, 1.0, -5.0))
                .with_mesh("cube", "default")
                .with_tag("Wood"),
        );
        drop(w);
        ctx
    }

    #[test]
    fn test_line_trace_and_break_hit_result() {
        let ctx = make_test_ctx();
        let mut bp = BlueprintGraph::new("BP_TraceTest");
        let n_beg = bp.add_node("BeginPlay", [0.0, 0.0], BlueprintNodeKind::EventBeginPlay);
        let n_start = bp.add_node(
            "Start",
            [0.0, 80.0],
            BlueprintNodeKind::ConstVec3([0.0, 1.0, 0.0]),
        );
        let n_end = bp.add_node(
            "End",
            [0.0, 140.0],
            BlueprintNodeKind::ConstVec3([0.0, 1.0, -12.0]),
        );
        let n_lt = bp.add_node(
            "LineTrace",
            [200.0, 0.0],
            BlueprintNodeKind::LineTraceByChannel {
                origin_entity: String::new(),
                distance: 12.0,
                out_hit_actor_var: "HitActor".into(),
                out_hit_distance_var: "HitDist".into(),
                log_hit: false,
                trace_channel: "Visibility".into(),
                trace_complex: false,
                ignore_self: true,
                ignore_actors: String::new(),
                draw_debug: "None".into(),
                debug_duration: 2.0,
            },
        );
        let n_break = bp.add_node("BreakHit", [420.0, 80.0], BlueprintNodeKind::BreakHitResult);
        let n_set_mat = bp.add_node(
            "SetMat",
            [640.0, 0.0],
            BlueprintNodeKind::SetVariable {
                name: "HitMat".into(),
            },
        );
        bp.connect(n_beg, "exec_out", n_lt, "exec_in");
        bp.connect(n_start, "value", n_lt, "start");
        bp.connect(n_end, "value", n_lt, "end");
        bp.connect(n_lt, "out_hit", n_break, "hit");
        bp.connect(n_lt, "hit", n_set_mat, "exec_in");
        bp.connect(n_break, "phys_mat", n_set_mat, "value");

        bp.execute_event("BeginPlay", 0.016, &ctx);
        assert_eq!(
            bp.variables.get("HitActor").and_then(|v| v.as_str()),
            Some("Stone_Wall")
        );
        assert_eq!(
            bp.variables.get("HitMat").and_then(|v| v.as_str()),
            Some("Rock")
        );
        let dist = bp
            .variables
            .get("HitDist")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0);
        assert!(
            (dist - 3.5).abs() < 0.2,
            "Expected ~3.5m hit distance, got {dist}"
        );
    }

    #[test]
    fn test_multi_trace_object_filter_sphere_and_overlap() {
        let ctx = make_test_ctx();
        let multi = execute_trace(
            &ctx,
            &TraceQuery {
                start: Vec3::new(0.0, 1.0, 0.0),
                end: Vec3::new(0.0, 1.0, -12.0),
                shape: TraceShape::Line,
                channel_or_object: "Visibility",
                ignore_entity: None,
                ignore_names: vec![],
                multi: true,
            },
        );
        assert_eq!(multi.len(), 2);
        assert_eq!(multi[0].hit_actor, "Stone_Wall");
        assert_eq!(multi[1].hit_actor, "Locked_Door");

        let obj_hits = execute_trace(
            &ctx,
            &TraceQuery {
                start: Vec3::new(0.0, 1.0, 0.0),
                end: Vec3::new(0.0, 1.0, -12.0),
                shape: TraceShape::Line,
                channel_or_object: "Interactable",
                ignore_entity: None,
                ignore_names: vec![],
                multi: false,
            },
        );
        assert_eq!(obj_hits.len(), 1);
        assert_eq!(obj_hits[0].hit_actor, "Locked_Door");

        // Sphere trace catches Side_Crate at x=1.1 when sweeping along x=0 with radius=0.8
        let sphere_hits = execute_trace(
            &ctx,
            &TraceQuery {
                start: Vec3::new(0.0, 1.0, 0.0),
                end: Vec3::new(0.0, 1.0, -12.0),
                shape: TraceShape::Sphere { radius: 0.8 },
                channel_or_object: "Visibility",
                ignore_entity: None,
                ignore_names: vec!["Stone_Wall".into()],
                multi: false,
            },
        );
        assert_eq!(sphere_hits.len(), 1);
        assert_eq!(sphere_hits[0].hit_actor, "Side_Crate");

        let overlaps =
            execute_sphere_overlap(&ctx, Vec3::new(0.0, 1.0, -4.5), 2.5, "All", None, &[]);
        assert!(overlaps.iter().any(|(n, _)| n == "Stone_Wall"));
        assert!(overlaps.iter().any(|(n, _)| n == "Side_Crate"));
    }
}
