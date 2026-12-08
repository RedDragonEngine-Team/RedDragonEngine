use anyhow::{ensure, Context, Result};
use engine_core::{project::ProjectManifest, world::World};
use serde_json::{json, Value};
use std::path::Path;

pub fn run(out_path: Option<&Path>) -> Result<Value> {
    let mut report = engine_gameplay::ai_validation::run_independent_ai_world_scenes()
        .map_err(anyhow::Error::msg)?;
    report["project_integration"] = audit_discovered_projects()?;
    if let Some(path) = out_path {
        if let Some(parent) = path.parent().filter(|parent| !parent.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent).with_context(|| format!("create report directory {}", parent.display()))?;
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
        ensure!(player_count > 0, "project '{}' scene has no player character", manifest.name);
        ensure!(vehicle_count > 0, "project '{}' scene has no VehicleActor", manifest.name);
        ensure!(road_network_count > 0, "project '{}' scene has no RoadNetworkActor", manifest.name);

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
        let has_behavior_tree = root.join("Saved/behavior_trees/BT_NPC_Default.bt.json").exists();
        ensure!(
            has_behavior_tree,
            "project '{}' default NPC behavior tree asset is missing",
            manifest.name
        );
        audited.push(json!({
            "project": manifest.name,
            "status": "pass",
            "player_characters": player_count,
            "enemy_and_boss_actors": enemy_entities.len(),
            "vehicle_actors": vehicle_count,
            "road_network_actors": road_network_count,
            "enemy_archetypes_resolve_to_project_data": true,
            "default_behavior_tree_asset_present": has_behavior_tree,
            "runtime_simulated": false,
            "reason": "this audit checks live project data references; PIE movement and combat are reported by the Editor runtime validator"
        }));
    }
    ensure!(!audited.is_empty(), "No AI-populated world projects found under projects/");
    Ok(json!({
        "target": "discovered_local_projects",
        "status": "pass",
        "projects_audited": audited
    }))
}
