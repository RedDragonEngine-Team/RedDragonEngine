use anyhow::{ensure, Context, Result};
use engine_core::{project::ProjectManifest, world::World};
use serde_json::{json, Value};
use std::path::Path;

pub fn run(out_path: Option<&Path>) -> Result<Value> {
    let mut report = engine_gameplay::ai_validation::run_independent_ai_world_scenes()
        .map_err(anyhow::Error::msg)?;
    report["project_integration"] = audit_discovered_projects()?;
    if let Some(path) = out_path {
        if let Some(parent) = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("create report directory {}", parent.display()))?;
        }
        std::fs::write(path, serde_json::to_string_pretty(&report)?)
            .with_context(|| format!("write AI world validation report {}", path.display()))?;
    }
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(report)
}

/// Audits real on-disk projects through the same World loader used by the engine.
/// Discovers projects dynamically from `projects/` with zero hardcoded game names.
fn audit_discovered_projects() -> Result<Value> {
    let mut audited = Vec::new();
    for manifest in ProjectManifest::list_existing_projects() {
        let root = manifest.project_dir();
        let scene_path = root.join("Saved/main.scene.json");
        if !scene_path.exists() {
            continue;
        }
        let world = World::load_from_file(&scene_path)
            .with_context(|| format!("load {}", scene_path.display()))?;
        let enemy_entities: Vec<_> = world
            .entities
            .values()
            .filter(|entity| matches!(entity.class_name.as_str(), "EnemyActor" | "BossActor"))
            .collect();
        if enemy_entities.is_empty() {
            continue;
        }
        let player_count = world
            .entities
            .values()
            .filter(|entity| entity.class_name == "BP_ThirdPersonCharacter")
            .count();
        let vehicle_count = world
            .entities
            .values()
            .filter(|entity| entity.class_name == "VehicleActor")
            .count();
        let road_network_count = world
            .entities
            .values()
            .filter(|entity| entity.class_name == "RoadNetworkActor")
            .count();
        ensure!(
            player_count > 0,
            "project '{}' scene has no player character",
            manifest.name
        );
        ensure!(
            vehicle_count > 0,
            "project '{}' scene has no VehicleActor",
            manifest.name
        );
        ensure!(
            road_network_count > 0,
            "project '{}' scene has no RoadNetworkActor",
            manifest.name
        );

        // Dynamically discover archetype JSON in Content/Data/ (any file with "archetypes" array)
        let mut archetype_ids = std::collections::HashSet::new();
        let data_dir = root.join("Content/Data");
        if let Ok(entries) = std::fs::read_dir(&data_dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.extension().and_then(|e| e.to_str()) == Some("json") {
                    if let Ok(bytes) = std::fs::read(&p) {
                        if let Ok(val) = serde_json::from_slice::<Value>(&bytes) {
                            if let Some(arr) = val.get("archetypes").and_then(Value::as_array) {
                                for item in arr {
                                    if let Some(id) = item.get("id").and_then(Value::as_str) {
                                        archetype_ids.insert(id.to_string());
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        let missing_archetypes: Vec<_> = enemy_entities
            .iter()
            .filter_map(|entity| {
                let id = entity.components.get("archetype").and_then(Value::as_str)?;
                (!archetype_ids.contains(id)).then_some((entity.name.as_str(), id))
            })
            .collect();
        ensure!(
            missing_archetypes.is_empty(),
            "project '{}' scene actors reference undefined enemy archetypes: {missing_archetypes:?}",
            manifest.name
        );
        let has_behavior_tree = root
            .join("Saved/behavior_trees/BT_NPC_Default.bt.json")
            .exists();
        ensure!(
            has_behavior_tree,
            "project '{}' default NPC behavior tree asset is missing",
            manifest.name
        );
        let urban_integration = audit_urban_scene(&root, &world)?;
        audited.push(json!({
            "project": manifest.name,
            "status": "pass",
            "player_characters": player_count,
            "enemy_and_boss_actors": enemy_entities.len(),
            "vehicle_actors": vehicle_count,
            "road_network_actors": road_network_count,
            "enemy_archetypes_resolve_to_project_data": true,
            "default_behavior_tree_asset_present": has_behavior_tree,
            "urban_integration": urban_integration,
            "runtime_simulated": false,
            "reason": "project scene and GIS data are passed through the engine's urban adapter in this CLI probe; this does not replace live PIE movement and combat validation"
        }));
    }
    ensure!(
        !audited.is_empty(),
        "No AI-populated world projects found under projects/"
    );
    Ok(json!({
        "target": "discovered_local_projects",
        "status": "pass",
        "projects_audited": audited
    }))
}

/// Exercises the project's persisted urban inputs through the same scene adapter
/// used by runtime owners. This catches schema drift between GIS exports, scene
/// components, and the neutral traffic/crowd simulation without claiming a PIE run.
fn audit_urban_scene(root: &Path, world: &World) -> Result<Value> {
    use engine_gameplay::urban_adapter::{build_population_from_scene, ScenePopulationConfig};
    use engine_gameplay::urban_simulation::UrbanEvent;
    use engine_world::gis_fusion::{FusedBuilding, FusedUrbanPoi, RoadGraphEdge};

    let navmesh_path = root.join("Saved/gis_fused_navmesh.json");
    let pois_path = root.join("Saved/gis_fused_pois.json");
    if !navmesh_path.exists() || !pois_path.exists() {
        return Ok(json!({
            "status": "skipped",
            "reason": "project has no persisted fused GIS navmesh/POI pair"
        }));
    }

    let navmesh: Value = serde_json::from_slice(
        &std::fs::read(&navmesh_path)
            .with_context(|| format!("read {}", navmesh_path.display()))?,
    )
    .with_context(|| format!("parse {}", navmesh_path.display()))?;
    let road_graph: Vec<RoadGraphEdge> = serde_json::from_value(
        navmesh
            .get("road_graph")
            .cloned()
            .unwrap_or_else(|| json!([])),
    )
    .with_context(|| format!("decode road_graph in {}", navmesh_path.display()))?;
    let pois: Vec<FusedUrbanPoi> = serde_json::from_slice(
        &std::fs::read(&pois_path).with_context(|| format!("read {}", pois_path.display()))?,
    )
    .with_context(|| format!("decode {}", pois_path.display()))?;

    // The current GIS save pair has no canonical fused-building array. Keep that
    // input empty rather than inferring entrances from collider footprints.
    let buildings: Vec<FusedBuilding> = Vec::new();
    let observer = world
        .entities
        .values()
        .find(|entity| entity.class_name == "BP_ThirdPersonCharacter")
        .map(|entity| entity.transform.position)
        .unwrap_or_default();
    let config = ScenePopulationConfig {
        observer_position: observer,
        ..Default::default()
    };
    let mut population =
        build_population_from_scene(world, &road_graph, &pois, &buildings, &config);

    // Run a short deterministic free-road IDM probe on mapped project vehicles.
    // The adapter does not provide route-following/lead-car observations here;
    // these copied records validate finite traffic updates, not city driving.
    let mut completed_ticks = 0usize;
    for _ in 0..120 {
        for vehicle in &mut population.traffic_vehicles {
            vehicle.traffic.step_ai(None, false, 1.0 / 60.0);
        }
        population
            .simulation
            .tick(1.0 / 60.0, observer, &[] as &[UrbanEvent]);
        completed_ticks += 1;
    }
    ensure!(
        population.traffic_vehicles.iter().all(|vehicle| vehicle
            .traffic
            .state
            .position
            .iter()
            .all(|value| value.is_finite())
            && vehicle.traffic.state.forward_speed.is_finite()),
        "urban adapter produced a non-finite traffic state for project at {}",
        root.display()
    );

    let diagnostics = &population.diagnostics;
    Ok(json!({
        "status": "pass",
        "gis_road_graph_edges": road_graph.len(),
        "gis_pois": pois.len(),
        "fused_buildings_supplied": buildings.len(),
        "scene_road_network_actors": diagnostics.road_network_actors,
        "scene_vehicles": diagnostics.vehicle_actors_seen,
        "traffic_agents_mapped": diagnostics.traffic_vehicles_mapped,
        "vehicles_using_fallback_config": diagnostics.vehicles_using_fallback_config,
        "vehicles_without_nearby_road": diagnostics.vehicles_without_nearby_road,
        "pedestrian_agents_created": diagnostics.pedestrian_agents_created,
        "poi_bus_stops_imported": diagnostics.poi_bus_stops_imported,
        "poi_crossings_imported": diagnostics.poi_crossings_imported,
        "offline_idm_ticks": completed_ticks,
        "traffic_probe_scope": "free-road IDM; no leader, signals, or route following",
        "finite_traffic_state_after_probe": true,
        "pie_simulation": false
    }))
}
