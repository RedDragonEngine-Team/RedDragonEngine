//! End-to-End World Simulation, Persistent Streaming, Crash-Recovery & Save Migration Validation (`engine-cli validate-world-sim`) — Mandate §49, §50, §52.

use anyhow::{ensure, Result};
use engine_core::level_streaming::{LevelStreamingManager, StreamingSubLevel};
use engine_core::persistence_id::PersistentId;
use engine_core::project::ProjectManifest;
use engine_core::save_system::{SaveKind, WorldSavePackage, WorldSavePreset};
use engine_core::world::{Entity, Transform, World};
use engine_core::world_time::{WorldSimulationScheduler, WorldTimeState};
use engine_gameplay::world_persistence_bridge::{
    NpcRoutineSlot, PersistentNpcRecord, WorldEventRecord, WorldEventRegistry,
};
use glam::Vec3;
use serde_json::{json, Value};
use std::path::Path;
use std::time::Instant;
use uuid::Uuid;

pub fn run_world_sim_validation(out_path: Option<&Path>) -> Result<Value> {
    let t0 = Instant::now();
    let sandbox = std::env::temp_dir().join(format!("rde_validate_world_sim_{}", Uuid::new_v4()));
    let content_dir = sandbox.join("Content");
    std::fs::create_dir_all(&content_dir)?;

    // 1. Sub-level creation with Vehicle + Collectible Item
    let mut sub_world = World::new("District_A");
    let veh_pid = PersistentId::from_seed_key("District_A", "PlayerVehicle");
    let mut veh = Entity::new("PlayerVehicle").with_persistent_id(veh_pid);
    veh.transform = Transform::from_xyz(5.0, 0.0, 5.0);
    veh.components
        .insert("vehicle_damage".into(), json!({ "front_bumper": 1.0 }));
    sub_world.spawn(veh);

    let item_pid = PersistentId::from_seed_key("District_A", "QuestPickup");
    let item = Entity::new("QuestPickup").with_persistent_id(item_pid);
    sub_world.spawn(item);
    sub_world.save_to_file(&content_dir.join("district_a.scene.json"))?;

    // 2. Load sub-level -> drive & damage vehicle -> pick up item (tombstone) -> unload -> reload -> verify preserved!
    let mut world = World::new("MainWorld");
    let mut streaming = LevelStreamingManager::default();
    streaming.sub_levels.push(StreamingSubLevel {
        name: "District_A".into(),
        level_path: "district_a.scene.json".into(),
        center: [0.0, 0.0, 0.0],
        load_radius_m: 100.0,
        unload_radius_m: 120.0,
        ..Default::default()
    });
    let count = streaming
        .load_sublevel(0, &content_dir, &mut world, true)
        .map_err(|e| anyhow::anyhow!(e))?;
    ensure!(count == 2);

    // Move & damage vehicle; collect item (despawn + tombstone)
    if let Some(v_ent) = world
        .entities
        .values_mut()
        .find(|e| e.persistent_id == Some(veh_pid))
    {
        v_ent.transform.position = Vec3::new(42.0, 0.0, -18.0);
        v_ent
            .components
            .insert("vehicle_damage".into(), json!({ "front_bumper": 0.35 }));
    }
    if let Some(i_id) = world
        .entities
        .values()
        .find(|e| e.persistent_id == Some(item_pid))
        .map(|e| e.id)
    {
        world.despawn(i_id);
        streaming.tombstones.insert(item_pid);
    }

    // Unload region & reload region
    let unloaded = streaming.unload_sublevel(0, &mut world);
    ensure!(unloaded == 1);
    let reloaded = streaming
        .load_sublevel(0, &content_dir, &mut world, true)
        .map_err(|e| anyhow::anyhow!(e))?;
    ensure!(reloaded == 1, "Tombstoned item must not respawn on reload!");
    let v_after = world
        .find_by_persistent_id(veh_pid)
        .expect("Vehicle must exist after region reload");
    ensure!(
        (v_after.transform.position.x - 42.0).abs() < 1e-4,
        "Vehicle parked position lost across region reload!"
    );
    ensure!(
        v_after
            .components
            .get("vehicle_damage")
            .and_then(|v| v.get("front_bumper"))
            .and_then(|v| v.as_f64())
            == Some(0.35)
    );

    // 3. Atomic Save, Checksummed Corruption Detection & Backup Recovery + v1->v2 Migration
    let save_path = sandbox.join("slot_01.sav");
    let mut pkg = WorldSavePackage {
        save_kind: SaveKind::Manual,
        preset: WorldSavePreset::OpenWorld,
        playtime_seconds: 125.5,
        tombstones: streaming.tombstones.clone(),
        entity_deltas: streaming.region_deltas.clone(),
        ..Default::default()
    };
    pkg.save_atomic_verified(&save_path)?;
    // Second save creates .sav.bak from first valid save
    pkg.playtime_seconds = 140.0;
    pkg.save_atomic_verified(&save_path)?;

    // Corrupt primary .sav and verify automatic .sav.bak recovery!
    std::fs::write(&save_path, b"CORRUPTED_TRUNCATED_SAVE_BYTES")?;
    let recovered = WorldSavePackage::load_verified_with_recovery(&save_path)?;
    ensure!(
        recovered.recovered_from_backup
            && (recovered.package.playtime_seconds - 125.5).abs() < 0.01
    );

    // Test v1 -> v2 schema migration
    let mut v1_pkg = WorldSavePackage::default();
    v1_pkg.schema_version = 1;
    v1_pkg.checksum_blake3 = String::new();
    let v1_path = sandbox.join("legacy_v1.sav");
    std::fs::write(
        &v1_path,
        ron::ser::to_string_pretty(&v1_pkg, ron::ser::PrettyConfig::default())?,
    )?;
    let mig = WorldSavePackage::load_verified_with_recovery(&v1_path)?;
    ensure!(mig.migrated_from_version == Some(1) && mig.package.schema_version == 2);

    // 4. World Time, Scheduler, Persistent NPCs & Non-Repeating World Events
    let mut wtime = WorldTimeState::default();
    wtime.tick(0.5, 120.0);
    let mut sched = WorldSimulationScheduler::default();
    sched.schedule_at(10.0, "HourlyTrafficUpdate", 10, Some(60.0));
    let fired = sched.poll_due(15.0, 8);
    ensure!(fired == vec!["HourlyTrafficUpdate".to_string()]);

    let mut npc = PersistentNpcRecord {
        persistent_id: PersistentId::from_seed_key("npcs", "quest_npc"),
        name: "Shopkeeper".into(),
        region_key: "District_A".into(),
        position: [0.0, 0.0, 0.0],
        health: 100.0,
        faction: "Merchants".into(),
        reputation: 15.0,
        inventory: vec!["GuitarPick".into()],
        current_activity: "Sleep".into(),
        routine: vec![NpcRoutineSlot {
            start_hour: 9,
            activity: "OpenShop".into(),
            destination: [3.0, 0.0, 4.0],
        }],
    };
    npc.update_offscreen_routine(11);
    ensure!(npc.current_activity == "OpenShop");

    let mut events = WorldEventRegistry::default();
    events.register(WorldEventRecord {
        id: "BridgeCollapse".into(),
        region_key: "District_A".into(),
        priority: 200,
        cooldown_s: 0.0,
        last_triggered_s: -1.0,
        repeatable: false,
        completed: false,
    });
    ensure!(events.try_trigger("BridgeCollapse", 10.0));
    ensure!(
        !events.try_trigger("BridgeCollapse", 50.0),
        "Non-repeatable event repeated!"
    );

    let _ = std::fs::remove_dir_all(&sandbox);

    // 5. Dynamic On-Disk Project Discovery (zero hardcoding)
    let projects: Vec<String> = ProjectManifest::list_existing_projects()
        .into_iter()
        .map(|p| p.name)
        .collect();

    let report = json!({
        "status": "ALL_WORLD_SIM_VALIDATIONS_PASSED",
        "region_reload_vehicle_damage_preserved": true,
        "tombstone_prevented_respawn": true,
        "crash_backup_recovery_verified": true,
        "schema_v1_to_v2_migration_verified": true,
        "non_repeating_world_event_verified": true,
        "discovered_projects": projects,
        "total_validation_ms": t0.elapsed().as_secs_f64() * 1000.0,
    });

    if let Some(p) = out_path {
        if let Some(parent) = p.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        std::fs::write(p, serde_json::to_string_pretty(&report)?)?;
    }
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(report)
}
