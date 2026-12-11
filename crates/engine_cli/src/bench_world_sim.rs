//! Repeatable Release-Mode World Simulation & Save System Benchmark (`engine-cli bench-world-sim`) — Mandate §47, §50, §52.

use anyhow::{ensure, Result};
use engine_core::mesh::MeshData;
use engine_core::perf_budget::analyze_frame_pacing;
use engine_core::persistence_id::PersistentId;
use engine_core::save_system::{EntityDeltaRecord, WorldSavePackage};
use engine_core::world::{Entity, Transform, World};
use engine_core::EngineContext;
use engine_gameplay::session::{GameSession, SessionMode};
use engine_gameplay::world_persistence_bridge::{NpcRoutineSlot, PersistentNpcRecord};
use engine_physics::PhysicsWorld;
use engine_scripting::{BlueprintGraph, BlueprintNodeKind};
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
    let _ = handle
        .join()
        .map_err(|_| anyhow::anyhow!("Async save thread panicked"))??;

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
                NpcRoutineSlot {
                    start_hour: 8,
                    activity: "Work".into(),
                    destination: [10.0, 0.0, 5.0],
                },
                NpcRoutineSlot {
                    start_hour: 18,
                    activity: "Home".into(),
                    destination: [-10.0, 0.0, -5.0],
                },
            ],
        })
        .collect();
    let t_npc = Instant::now();
    for npc in &mut npcs {
        npc.update_offscreen_routine(19);
    }
    let npc_1k_catchup_ms = t_npc.elapsed().as_secs_f64() * 1000.0;

    let scene_switch = run_scene_switch_matrix(&sandbox)?;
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
        "shared_simulation_scene_switch": scene_switch,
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

fn run_scene_switch_matrix(sandbox: &Path) -> Result<Value> {
    const FRAMES_PER_SCENE: usize = 6;
    const DT: f32 = 1.0 / 60.0;
    let scene_paths = [sandbox.join("switch_a.json"), sandbox.join("switch_b.json")];
    for (i, path) in scene_paths.iter().enumerate() {
        let mut world = World::new(format!("SwitchFixture{i}"));
        world.spawn(
            Entity::new("Ground")
                .with_mesh("shared_floor", "default")
                .with_transform(Transform::from_xyz(0.0, -0.5, 0.0)),
        );
        for n in 0..24 {
            world.spawn(
                Entity::new(format!("Dynamic{n}"))
                    .with_tag("PhysicsDynamic")
                    .with_mesh(format!("scene_{i}_mesh"), "default")
                    .with_transform(Transform::from_xyz(
                        (n % 6) as f32 * 2.0,
                        2.0 + n as f32 * 0.1,
                        (n / 6) as f32 * 2.0,
                    )),
            );
        }
        world.save_to_file(path)?;
    }

    let mut results = Vec::new();
    for cycles in [50, 100, 500] {
        let ctx = EngineContext::new();
        ctx.logger.set_stdout(false);
        ctx.register_mesh_authoritative("shared_floor", MeshData::cube(1.0), true);
        let pinned = ctx.memory_inspector_snapshot(0);
        let mut frame_times = Vec::with_capacity(cycles * FRAMES_PER_SCENE);
        let mut switch_times = Vec::with_capacity(cycles);
        let mut release_times = Vec::with_capacity(cycles);
        let mut peak_registry_bytes = pinned.used_ram_bytes;
        let mut peak_bodies = 0;
        for cycle in 0..cycles {
            let i = cycle % scene_paths.len();
            let switching = Instant::now();
            ctx.insert_mesh(format!("scene_{i}_mesh"), MeshData::cube(1.5 + i as f32));
            *ctx.world.write() = World::load_from_file(&scene_paths[i])?;
            let mut session = GameSession::new(SessionMode::Standalone);
            let mut physics = PhysicsWorld::default();
            let mut blueprint = BlueprintGraph::new("SwitchFixture");
            let tick = blueprint.add_node("Tick", [0.0; 2], BlueprintNodeKind::EventTick);
            let count = blueprint.add_node(
                "Count",
                [0.0; 2],
                BlueprintNodeKind::IncrementVar {
                    name: "frames".into(),
                    delta: 1.0,
                },
            );
            blueprint.connect(tick, "exec_out", count, "exec_in");
            let fracture_queue = Arc::new(Mutex::new(Vec::new()));
            {
                let world = ctx.world.read();
                physics.sync_world_static_colliders_with_materials(
                    &world,
                    &ctx.asset_registry.read(),
                    &ctx.materials.read(),
                );
            }
            switch_times.push(switching.elapsed().as_secs_f32() * 1000.0);
            peak_bodies = peak_bodies.max(physics.body_count());
            ensure!(physics.body_count() == 25);
            peak_registry_bytes =
                peak_registry_bytes.max(ctx.memory_inspector_snapshot(0).used_ram_bytes);
            for _ in 0..FRAMES_PER_SCENE {
                let frame = Instant::now();
                physics.step(&ctx, DT);
                session.step_after_physics(&ctx, &mut physics, &fracture_queue, DT);
                blueprint.execute_event("Tick", DT, &ctx);
                frame_times.push(frame.elapsed().as_secs_f32() * 1000.0);
            }
            ensure!(
                blueprint.variables.get("frames").and_then(Value::as_f64)
                    == Some(FRAMES_PER_SCENE as f64)
            );
            let releasing = Instant::now();
            drop((session, physics, blueprint));
            ctx.clear_scene_and_release_assets();
            release_times.push(releasing.elapsed().as_secs_f32() * 1000.0);
            let after = ctx.memory_inspector_snapshot(0);
            ensure!(ctx.world.read().entities.is_empty());
            ensure!(after.used_ram_bytes == pinned.used_ram_bytes && after.in_flight_requests == 0);
            ensure!(
                ctx.contains_mesh("shared_floor") && !ctx.contains_mesh(&format!("scene_{i}_mesh"))
            );
        }
        let stats = |samples: &[f32]| {
            let summary = analyze_frame_pacing(samples);
            json!({
                "samples": samples.len(),
                "mean_ms": summary.avg_ms,
                "p50_ms": summary.p50_ms,
                "p95_ms": summary.p95_ms,
                "p99_ms": summary.p99_ms,
                "max_ms": samples.iter().copied().fold(0.0, f32::max),
                "stddev_ms": (samples.iter().map(|sample| (sample - summary.avg_ms).powi(2)).sum::<f32>()
                    / samples.len() as f32).sqrt(),
            })
        };
        results.push(json!({
            "cycles": cycles,
            "bodies_peak": peak_bodies,
            "registry_bytes_peak": peak_registry_bytes,
            "registry_bytes_after_release": pinned.used_ram_bytes,
            "frame": stats(&frame_times),
            "load_and_initialize": stats(&switch_times),
            "release": stats(&release_times),
        }));
    }
    Ok(json!({
        "mode": "headless shared simulation and scene lifecycle",
        "frames_per_scene": FRAMES_PER_SCENE,
        "systems": ["World", "AssetRegistry", "Rapier", "GameSession", "BlueprintGraph"],
        "runs": results,
    }))
}
