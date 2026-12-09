//! Repeatable Release-Mode World Simulation & Save System Benchmark (`engine-cli bench-world-sim`) — Mandate §47, §50, §52.

use anyhow::{ensure, Result};
use engine_core::persistence_id::PersistentId;
use engine_core::save_system::{EntityDeltaRecord, WorldSavePackage};
use engine_gameplay::world_persistence_bridge::{NpcRoutineSlot, PersistentNpcRecord};
use glam::{Quat, Vec3};
use serde_json::{json, Value};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use uuid::Uuid;

pub fn run_world_sim_benchmarks(out_path: Option<&Path>) -> Result<Value> {
    let t_total = Instant::now();
    let sandbox = std::env::temp_dir().join(format!("rde_bench_world_sim_{}", Uuid::new_v4()));
    std::fs::create_dir_all(&sandbox)?;

    // 1. 10,000 Persistent Entity Delta Records -> Atomic Checksummed Save & Load
    let mut pkg = WorldSavePackage::default();
    for i in 0..10_000usize {
        let pid = PersistentId::from_seed_key("bench_city", &format!("ent_{i:05}"));
        pkg.entity_deltas.insert(
            pid,
            EntityDeltaRecord::from_transform(
                pid,
                format!("tile_{}", i % 64),
                Vec3::new((i % 100) as f32, 0.0, (i / 100) as f32),
                Quat::IDENTITY,
                Vec3::ONE,
            ),
        );
    }
    let save_path = sandbox.join("bench_10k.sav");
    let t_save = Instant::now();
    let bytes_written = pkg.save_atomic_verified(&save_path)?;
    let save_10k_ms = t_save.elapsed().as_secs_f64() * 1000.0;

    let t_load = Instant::now();
    let loaded = WorldSavePackage::load_verified_with_recovery(&save_path)?;
    let load_10k_ms = t_load.elapsed().as_secs_f64() * 1000.0;
    ensure!(loaded.package.entity_deltas.len() == 10_000 && !loaded.recovered_from_backup);

    // 2. Async Snapshot Main-Thread Cost
    let t_async = Instant::now();
    let handle = pkg.save_async(sandbox.join("bench_async.sav"), Arc::new(Mutex::new(())));
    let main_thread_snapshot_ms = t_async.elapsed().as_secs_f64() * 1000.0;
    let _ = handle.join().map_err(|_| anyhow::anyhow!("Async save thread panicked"))??;

    // 3. 1,000 Offscreen Persistent NPCs Catch-Up Routine Update
    let mut npcs: Vec<PersistentNpcRecord> = (0..1_000)
        .map(|i| PersistentNpcRecord {
            persistent_id: PersistentId::from_seed_key("npcs", &format!("npc_{i}")),
            name: format!("Citizen_{i}"),
            region_key: format!("district_{}", i % 16),
            position: [0.0, 0.0, 0.0],
            health: 100.0,
            faction: "Neutral".into(),
            reputation: 0.0,
            inventory: vec![],
            current_activity: "Idle".into(),
            routine: vec![
                NpcRoutineSlot { start_hour: 8, activity: "Work".into(), destination: [10.0, 0.0, 5.0] },
                NpcRoutineSlot { start_hour: 18, activity: "Home".into(), destination: [-10.0, 0.0, -5.0] },
            ],
        })
        .collect();
    let t_npc = Instant::now();
    for npc in &mut npcs {
        npc.update_offscreen_routine(19);
    }
    let npc_1k_catchup_ms = t_npc.elapsed().as_secs_f64() * 1000.0;

    let _ = std::fs::remove_dir_all(&sandbox);

    let report = json!({
        "build_profile": if cfg!(debug_assertions) { "debug" } else { "release" },
        "save_10k_deltas": {
            "save_atomic_ms": save_10k_ms,
            "load_verified_ms": load_10k_ms,
            "file_bytes": bytes_written,
            "async_main_thread_snapshot_ms": main_thread_snapshot_ms,
        },
        "offscreen_npc_1k_catchup_ms": npc_1k_catchup_ms,
        "total_benchmark_ms": t_total.elapsed().as_secs_f64() * 1000.0,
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
