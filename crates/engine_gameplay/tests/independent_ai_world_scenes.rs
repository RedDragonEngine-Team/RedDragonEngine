//! Independent headless AI/world scenario scenes.
//! Each scene owns a fresh simulation instance so subsystem failures remain attributable.
use engine_gameplay::action_combat::{CivilianAgent, CivilianCrowdSystem};
use engine_gameplay::combat::DamagePipeline;
use engine_gameplay::foundation::GameplayTagRegistry;
use engine_gameplay::unified_combat::{
    resolve_unified_combat_hit, LocalizedHitZone, UniversalCombatant,
};
use engine_gameplay::urban_simulation::{
    PedestrianAgent, RouteEdge, RouteLinkKind, RouteNode, UrbanSimulation,
};
use engine_gameplay::vehicle::{TrafficAgent, TrafficBehaviorProfile, VehicleSimLod, VehicleState};
use engine_physics::materials::{MaterialInteractionMatrix, MaterialKind};
use engine_world::tiled_navmesh::{NavCell, NavCellCoord, TiledNavMesh, TiledNavMeshConfig};
use glam::Vec3;

#[test]
fn scene_navigation_tiled_obstacle_detour() {
    let cfg = TiledNavMeshConfig {
        cell_size_m: 1.0,
        cells_per_tile: 8,
        ..Default::default()
    };
    let mut mesh = TiledNavMesh::new(cfg);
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
        .expect("walkable route around wall");
    assert!(path.waypoints.len() > 2);
    assert!(path.tile_corridor.len() >= 1);
}

#[test]
fn scene_combat_player_and_npc_share_damage_runtime() {
    let mut tags = GameplayTagRegistry::preset_common_gameplay_tags();
    let mut player = UniversalCombatant::new(1, "ValidationPlayer", "Blue", 1, &mut tags);
    let mut npc = UniversalCombatant::new(2, "ValidationNPC", "Red", 2, &mut tags);
    let initial = npc.health();
    let mut defender_events = Vec::new();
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
        &tags,
        &mut defender_events,
    );
    assert!(outcome.final_damage > 0.0);
    assert!(npc.health() < initial);
}

#[test]
fn scene_crowd_spatial_avoidance_and_virtualization() {
    let mut crowd = CivilianCrowdSystem::new(18.0);
    for i in 0..512u64 {
        let x = (i % 32) as f32 * 0.8;
        let z = (i / 32) as f32 * 0.8;
        crowd.agents.push(CivilianAgent {
            id: i,
            position: Vec3::new(x, 0.0, z),
            waypoint: Vec3::new(x + 10.0, 0.0, z),
            speed_m_s: 1.2,
            state: engine_gameplay::action_combat::CivilianState::Walking,
        });
    }
    let report = crowd.tick_with_report(1.0 / 30.0, Vec3::ZERO, false, Vec3::ZERO, 0.0);
    assert!(report.active_sim > 0 && report.virtualized > 0);
    assert!(report.neighbor_candidates_checked < 512 * 512 / 4);
}

#[test]
fn scene_traffic_brakes_for_signal() {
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
    assert!(traffic.state.forward_speed < 3.0);
}

#[test]
fn scene_urban_sidewalk_route_routine_moves_agent() {
    let mut sim = UrbanSimulation::default();
    let mut origin = RouteNode {
        id: 1,
        position: Vec3::ZERO,
        outgoing: Vec::new(),
    };
    origin.outgoing.push(RouteEdge {
        to: 2,
        kind: RouteLinkKind::Sidewalk,
        cost_multiplier: 1.0,
        accessibility_cost: 0.0,
        crossing_controller: None,
    });
    sim.graph.insert_node(origin);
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
    assert!(sim.agents[0].position.x > 0.0);
    assert!(sim.agents[0].route_cursor >= 1);
}
