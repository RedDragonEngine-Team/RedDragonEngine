//! Independent headless AI and world simulation validation scenes.
//! Each scene constructs a fresh runtime and reports only assertions exercised here.
use crate::action_combat::{CivilianAgent, CivilianCrowdSystem};
use crate::combat::DamagePipeline;
use crate::foundation::GameplayTagRegistry;
use crate::unified_combat::{resolve_unified_combat_hit, LocalizedHitZone, UniversalCombatant};
use crate::urban_simulation::{
    PedestrianAgent, RouteEdge, RouteLinkKind, RouteNode, UrbanSimulation,
};
use crate::vehicle::{TrafficAgent, TrafficBehaviorProfile, VehicleSimLod, VehicleState};
use engine_physics::materials::{MaterialInteractionMatrix, MaterialKind};
use engine_world::tiled_navmesh::{NavCell, NavCellCoord, TiledNavMesh, TiledNavMeshConfig};
use glam::Vec3;
use serde_json::{json, Value};

fn require(ok: bool, message: &str) -> Result<(), String> {
    if ok {
        Ok(())
    } else {
        Err(message.into())
    }
}

/// Runs five independent API-level scenes. This is a deterministic integration harness;
/// it is not a GPU-rendered PIE scene and does not measure a hardware capacity target.
pub fn run_independent_ai_world_scenes() -> Result<Value, String> {
    let mut scenes = Vec::new();
    scenes.push(validate_navigation_scene()?);
    scenes.push(validate_combat_scene()?);
    scenes.push(validate_crowd_scene()?);
    scenes.push(validate_traffic_scene()?);
    scenes.push(validate_urban_scene()?);
    Ok(json!({
        "status":"PASS_HEADLESS_INDEPENDENT_SCENES",
        "scene_count":scenes.len(),
        "scope":"deterministic engine API scenarios; no rendered PIE or hardware capacity claim",
        "scenes":scenes
    }))
}

fn validate_navigation_scene() -> Result<Value, String> {
    let config = TiledNavMeshConfig {
        cell_size_m: 1.0,
        cells_per_tile: 8,
        ..Default::default()
    };
    let mut mesh = TiledNavMesh::new(config);
    mesh.ensure_region(Vec3::ZERO, Vec3::new(8.0, 0.0, 8.0), 0);
    for z in 0..7 {
        mesh.set_cell(
            NavCellCoord { x: 3, z, layer: 0 },
            NavCell {
                walkable: false,
                area_id: 0,
                traversal_cost: 1.0,
                height_m: 0.0,
            },
        );
    }
    let path = mesh
        .find_path(Vec3::new(0.5, 0.0, 0.5), Vec3::new(7.5, 0.0, 0.5))
        .map_err(|e| format!("navigation path failed: {e:?}"))?;
    require(
        path.waypoints.len() > 2,
        "navigation scene did not route around the obstacle",
    )?;
    Ok(
        json!({"name":"navigation_tiled_detour","status":"pass","waypoints":path.waypoints.len(),"tiles":path.tile_corridor.len()}),
    )
}

fn validate_combat_scene() -> Result<Value, String> {
    let mut registry = GameplayTagRegistry::preset_common_gameplay_tags();
    let mut player = UniversalCombatant::new(1, "ValidationPlayer", "Blue", 1, &mut registry);
    let mut npc = UniversalCombatant::new(2, "ValidationNPC", "Red", 2, &mut registry);
    let before = npc.health();
    let mut events = Vec::new();
    let outcome = resolve_unified_combat_hit(
        &mut player,
        &mut npc,
        18.0,
        "Physical",
        LocalizedHitZone::Torso,
        2.0,
        0.0,
        0.02,
        MaterialKind::WoodHard,
        &DamagePipeline::default(),
        &MaterialInteractionMatrix::default(),
        &registry,
        &mut events,
    );
    require(
        outcome.final_damage > 0.0 && npc.health() < before,
        "shared player/NPC combat did not apply damage",
    )?;
    Ok(
        json!({"name":"shared_player_npc_combat","status":"pass","damage":outcome.final_damage,"health_remaining":npc.health()}),
    )
}

fn validate_crowd_scene() -> Result<Value, String> {
    let mut crowd = CivilianCrowdSystem::new(18.0);
    for i in 0..512u64 {
        let x = (i % 32) as f32 * 0.8;
        let z = (i / 32) as f32 * 0.8;
        crowd.agents.push(CivilianAgent {
            id: i,
            position: Vec3::new(x, 0.0, z),
            waypoint: Vec3::new(x + 10.0, 0.0, z),
            speed_m_s: 1.2,
            state: crate::action_combat::CivilianState::Walking,
        });
    }
    let report = crowd.tick_with_report(1.0 / 30.0, Vec3::ZERO, false, Vec3::ZERO, 0.0);
    require(
        report.active_sim > 0 && report.virtualized > 0,
        "crowd scene did not exercise simulation LOD",
    )?;
    require(
        report.neighbor_candidates_checked < 512 * 512 / 4,
        "crowd scene approached all-pairs neighbor work",
    )?;
    Ok(
        json!({"name":"spatial_crowd_lod","status":"pass","active":report.active_sim,"virtualized":report.virtualized,"neighbor_candidates":report.neighbor_candidates_checked}),
    )
}

fn validate_traffic_scene() -> Result<Value, String> {
    let mut traffic = TrafficAgent {
        id: 1,
        desired_speed_mps: 13.8,
        safe_distance_m: 8.0,
        profile: TrafficBehaviorProfile::Normal,
        sim_lod: VehicleSimLod::Kinematic,
        state: VehicleState {
            forward_speed: 10.0,
            ..Default::default()
        },
    };
    for _ in 0..60 {
        traffic.step_ai(None, true, 1.0 / 60.0);
    }
    require(
        traffic.state.forward_speed < 3.0,
        "traffic scene did not brake for a red signal",
    )?;
    Ok(
        json!({"name":"traffic_red_signal","status":"pass","speed_after_six_seconds":traffic.state.forward_speed}),
    )
}

fn validate_urban_scene() -> Result<Value, String> {
    let mut sim = UrbanSimulation::default();
    let mut sidewalk = RouteNode {
        id: 1,
        position: Vec3::ZERO,
        outgoing: Vec::new(),
    };
    sidewalk.outgoing.push(RouteEdge {
        to: 2,
        kind: RouteLinkKind::Sidewalk,
        cost_multiplier: 1.0,
        accessibility_cost: 0.0,
        crossing_controller: None,
    });
    sim.graph.insert_node(sidewalk);
    sim.graph.insert_node(RouteNode {
        id: 2,
        position: Vec3::new(8.0, 0.0, 0.0),
        outgoing: Vec::new(),
    });
    let mut pedestrian = PedestrianAgent::new(7, Vec3::ZERO, 1.2);
    pedestrian.route = vec![1, 2];
    pedestrian.route_cursor = 1;
    sim.add_agent(pedestrian);
    for _ in 0..30 {
        sim.tick(1.0 / 30.0, Vec3::ZERO, &[]);
    }
    require(
        sim.agents[0].position.x > 0.0,
        "urban pedestrian did not advance along the authored route",
    )?;
    Ok(
        json!({"name":"urban_sidewalk_population","status":"pass","distance_m":sim.agents[0].position.x,"lod":format!("{:?}",sim.agents[0].lod)}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_independent_scenes_pass() {
        let report = run_independent_ai_world_scenes().unwrap();
        assert_eq!(report["scene_count"], 5);
        assert!(report["scenes"]
            .as_array()
            .unwrap()
            .iter()
            .all(|scene| scene["status"] == "pass"));
    }
}
