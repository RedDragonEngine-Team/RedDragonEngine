//! Quantitative Architecture & Subsystem Consolidation Benchmark Suite (`engine-cli bench-arch`).
//! Measures exact P50 / P95 / P99 latencies and allocations across:
//! 1. ECS World (10k spawn, name lookup, tag query, hierarchical world_matrix, undo memory/speed)
//! 2. Cross-Subsystem Messaging (`HookRegistry` dispatch, `EventBus` topic drain)
//! 3. Blueprint Graph Runtime `Tick` evaluation (24-node graph x 2,000 ticks)
//! 4. Profiler hot-path scope recording (1,000 frames x 25 scopes)
//! 5. Plugin Lifecycle & Zero-Cost Disable isolation (`SurvivalHorrorPlugin`, `PreRenderedBgPlugin`)
//! 6. Editor/PIE Hot-Loop simulations (120-frame Content folder scan & 25-vehicle prefab step)

use anyhow::{ensure, Result};
use engine_core::ecs::{ScheduleStage, SystemFrequency, SystemScheduler};
use engine_core::mesh::MeshData;
use engine_core::perf_budget::analyze_frame_pacing;
use engine_core::plugin::PluginManager;
use engine_core::project::ProjectManifest;
use engine_core::world::{Entity, EntityId, Transform, World};
use engine_core::EngineContext;
use engine_gameplay::vehicle_hierarchy::HighFidelityVehiclePrefab;
use engine_scripting::{
    BlueprintGraph, BlueprintLink, BlueprintNode, BlueprintNodeKind, BlueprintVariable, PinType,
};
use glam::{Quat, Vec3};
#[cfg(feature = "plugin_prerendered_bg")]
use plugin_prerendered_bg::PreRenderedBgPlugin;
#[cfg(feature = "plugin_survival_horror")]
use plugin_survival_horror::SurvivalHorrorPlugin;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::time::Instant;
use uuid::Uuid;

pub fn run_architecture_benchmarks(write_path: Option<&std::path::Path>) -> Result<Value> {
    // -------------------------------------------------------------------------
    // 1. ECS / World Scaling & Lookups (10,000 entities, 3-level hierarchy)
    // -------------------------------------------------------------------------
    let mut world = World::new("ArchBenchWorld");
    let tags_pool = [
        "Enemy",
        "Vehicle",
        "Interactable",
        "StaticProp",
        "Destructible",
        "AudioEmitter",
        "VfxAnchor",
        "Navigation",
    ];
    let mut ids: Vec<EntityId> = Vec::with_capacity(10_000);

    let t_spawn = Instant::now();
    for i in 0..10_000usize {
        let mut ent = Entity::new(format!("Actor_{:05}", i))
            .with_mesh("cube", "metal")
            .with_tag(tags_pool[i % tags_pool.len()]);
        if i % 5 == 0 {
            ent.tags.insert("Dynamic".into());
        }
        ent.transform = Transform {
            position: Vec3::new(
                (i % 100) as f32 * 1.5,
                ((i / 100) % 10) as f32,
                (i / 100) as f32 * 1.5,
            ),
            rotation: Quat::from_rotation_y((i as f32) * 0.01),
            scale: Vec3::ONE,
        };
        if i >= 100 && i % 3 != 0 {
            // Build up to 3 levels of parent-child transform hierarchy
            ent.parent = Some(ids[i - 1]);
        }
        ids.push(world.spawn(ent));
    }
    let spawn_10k_ms = t_spawn.elapsed().as_secs_f64() * 1000.0;

    // 1,000 find_by_name queries across 10,000 entities
    let t_name = Instant::now();
    let mut found_names = 0usize;
    for i in 0..1_000usize {
        let target = format!("Actor_{:05}", (i * 9 + 7) % 10_000);
        if world.find_by_name(&target).is_some() {
            found_names += 1;
        }
    }
    let find_by_name_1k_ms = t_name.elapsed().as_secs_f64() * 1000.0;

    // 200 find_by_tag queries across 10,000 entities
    let t_tag = Instant::now();
    let mut found_tags_total = 0usize;
    for i in 0..200usize {
        let tag = tags_pool[i % tags_pool.len()];
        found_tags_total += world.find_by_tag(tag).len();
    }
    let find_by_tag_200_ms = t_tag.elapsed().as_secs_f64() * 1000.0;

    // 120 frames of hierarchical world_matrix evaluation across 10,000 entities
    // while mutating 50 dynamic transforms per frame
    let mut matrix_frame_times = Vec::with_capacity(120);
    let mut checksum = 0.0f32;
    for frame in 0..120usize {
        let tf = Instant::now();
        for m in 0..50usize {
            let idx = ((frame * 50 + m) * 5) % 10_000;
            let id = ids[idx];
            if let Some(e) = world.get_mut(id) {
                e.transform.position.y += 0.01;
            }
        }
        for &id in &ids {
            let mat = world.world_matrix(id);
            checksum += mat.w_axis.x * 1e-6;
        }
        matrix_frame_times.push(tf.elapsed().as_secs_f64() as f32 * 1000.0);
    }
    let matrix_pacing = analyze_frame_pacing(&matrix_frame_times);

    // 32 Undo snapshot pushes on a 5,000-entity world via EngineContext canonical undo
    let undo_ctx = EngineContext::new();
    {
        let mut w = undo_ctx.world.write();
        for i in 0..5_000usize {
            w.spawn(Entity::new(format!("UndoActor_{}", i)).with_mesh("cube", "stone"));
        }
    }
    let sample_undo_id = *undo_ctx.world.read().entities.keys().next().unwrap();
    let t_undo = Instant::now();
    for step in 0..32usize {
        let new_t = Transform::from_xyz(step as f32, 1.0, 0.0);
        // Baseline comparison: full-World snapshot push vs CommandProcessor delta
        let mut proc = undo_ctx.command_processor.write();
        let _ = proc.execute(
            &undo_ctx,
            engine_core::command::EngineCommand::SetTransform {
                entity_id: sample_undo_id,
                transform: new_t,
            },
            false,
        );
    }
    let delta_undo_32_ms = t_undo.elapsed().as_secs_f64() * 1000.0;

    let t_legacy_undo = Instant::now();
    for step in 0..32usize {
        {
            let w = undo_ctx.world.read();
            undo_ctx.undo.write().push_snapshot(&w);
        }
        if let Some(e) = undo_ctx.world.write().get_mut(sample_undo_id) {
            e.transform.position.x = step as f32;
        }
    }
    let snapshot_undo_32_ms = t_legacy_undo.elapsed().as_secs_f64() * 1000.0;

    // -------------------------------------------------------------------------
    // 2. Cross-Subsystem Messaging (HookRegistry & EventBus)
    // -------------------------------------------------------------------------
    let msg_ctx = EngineContext::new();
    let counter = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
    for listener_idx in 0..4 {
        let c = std::sync::Arc::clone(&counter);
        msg_ctx.hooks.add_action(
            "engine.tick",
            10 + listener_idx,
            format!("bench_listener_{}", listener_idx),
            move |_hctx, _payload| {
                c.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            },
        );
    }
    let tick_payload = json!({ "dt": 0.0166667, "frame": 1024, "subsystem": "runtime" });
    let mut hook_samples_us = Vec::with_capacity(20_000);
    let t_hooks = Instant::now();
    for _ in 0..20_000usize {
        let th = Instant::now();
        msg_ctx
            .hooks
            .do_action("engine.tick", "bench", &tick_payload);
        hook_samples_us.push(th.elapsed().as_secs_f64() as f32 * 1_000_000.0);
    }
    let hooks_20k_ms = t_hooks.elapsed().as_secs_f64() * 1000.0;
    let hooks_pacing_us = analyze_frame_pacing(&hook_samples_us);

    let t_events = Instant::now();
    for i in 0..5_000usize {
        let topic = if i % 4 == 0 {
            "physics.impact"
        } else {
            "world.ambient"
        };
        msg_ctx
            .events
            .publish(topic, "bench", json!({ "i": i, "energy": 125.0 }));
        if i % 25 == 24 {
            let _ = msg_ctx.events.drain_topic("physics.impact");
        }
    }
    let _ = msg_ctx.events.drain();
    let event_bus_5k_ms = t_events.elapsed().as_secs_f64() * 1000.0;

    // -------------------------------------------------------------------------
    // 3. Blueprint Graph Runtime `Tick` Evaluation (24 nodes x 2,000 ticks)
    // -------------------------------------------------------------------------
    let bp_ctx = EngineContext::new();
    let mut bp = build_benchmark_blueprint_graph();
    let mut bp_tick_us = Vec::with_capacity(2_000);
    let t_bp = Instant::now();
    for _ in 0..2_000usize {
        let tb = Instant::now();
        bp.execute_event("Tick", 1.0 / 60.0, &bp_ctx);
        bp_tick_us.push(tb.elapsed().as_secs_f64() as f32 * 1_000_000.0);
    }
    let bp_2k_ticks_ms = t_bp.elapsed().as_secs_f64() * 1000.0;
    let bp_pacing_us = analyze_frame_pacing(&bp_tick_us);

    // -------------------------------------------------------------------------
    // 4. Profiler Hot-Path Recording (1,000 frames x 25 scopes)
    // -------------------------------------------------------------------------
    let prof_ctx = EngineContext::new();
    let scope_names = [
        ("physics.step", "Physics"),
        ("animation.pose", "Animation"),
        ("animation.skin", "Animation"),
        ("niagara.sim", "VFX"),
        ("niagara.batch", "VFX"),
        ("blueprint.tick", "Scripting"),
        ("audio.mix", "Audio"),
        ("ui.layout", "UI"),
        ("world.stream", "Streaming"),
        ("render.cull", "Render"),
        ("render.sort", "Render"),
        ("render.shadows", "Render"),
        ("render.gbuffer", "Render"),
        ("render.lighting", "Render"),
        ("render.post", "Render"),
        ("ai.nav", "AI"),
        ("ai.bt", "AI"),
        ("vehicle.step", "Gameplay"),
        ("combat.tick", "Gameplay"),
        ("interaction.scan", "Gameplay"),
        ("camera.eval", "Camera"),
        ("level.stream", "World"),
        ("hooks.flush", "Core"),
        ("events.drain", "Core"),
        ("present.swap", "Render"),
    ];
    let t_prof = Instant::now();
    for frame in 0..1_000usize {
        prof_ctx.profiler.begin_frame();
        for &(sname, scat) in &scope_names {
            prof_ctx.profiler.record_scope(sname, scat, 0.12);
        }
        prof_ctx
            .profiler
            .set_render_batch_stats(180, 250_000, 24, 900);
        prof_ctx
            .profiler
            .set_world_stats(2_500, 300, 12_000 + (frame % 100));
        let _ = prof_ctx.profiler.end_frame();
    }
    let profiler_1k_frames_ms = t_prof.elapsed().as_secs_f64() * 1000.0;

    // -------------------------------------------------------------------------
    // 5. Plugin Isolation & Disabled-Plugin Runtime Cost
    // -------------------------------------------------------------------------
    let plug_ctx = EngineContext::new();
    plug_ctx.logger.set_stdout(false);
    let mut plug_mgr = PluginManager::new();
    #[cfg(feature = "plugin_prerendered_bg")]
    plug_mgr.register(Box::new(PreRenderedBgPlugin::new()), &plug_ctx)?;
    #[cfg(feature = "plugin_survival_horror")]
    plug_mgr.register(Box::new(SurvivalHorrorPlugin::default()), &plug_ctx)?;
    // Disable both plugins
    let _ = plug_mgr.set_enabled_with_ctx("official.prerendered_bg", false, &plug_ctx);
    let _ = plug_mgr.set_enabled_with_ctx("genre.survival_horror", false, &plug_ctx);
    let active_hook_listeners_while_disabled: usize = plug_ctx
        .hooks
        .list_actions()
        .values()
        .map(|tags| tags.len())
        .sum();
    let registered_plugin_classes_while_disabled: usize = plug_ctx
        .classes
        .read()
        .classes
        .values()
        .filter(|c| c.category == engine_core::actor_class::ClassCategory::Plugin)
        .count();
    let t_plug = Instant::now();
    let scare_payload = json!({ "intensity": 0.8 });
    for _ in 0..5_000usize {
        plug_mgr.update_all(&plug_ctx, 1.0 / 60.0);
        plug_ctx
            .hooks
            .do_action("horror.TriggerScare", "bench", &scare_payload);
        plug_ctx.hooks.do_action(
            "prerendered.activate_zone",
            "bench",
            &json!({ "zone": "Hall" }),
        );
    }
    let disabled_plugins_5k_frames_ms = t_plug.elapsed().as_secs_f64() * 1000.0;

    // -------------------------------------------------------------------------
    // 6. Content Browser Folder Tree Scan & Vehicle Prefab Frame Step (120 frames)
    // -------------------------------------------------------------------------
    let tmp_proj_dir = std::env::temp_dir().join(format!("rde_arch_bench_{}", Uuid::new_v4()));
    let mut manifest = ProjectManifest::new("ArchBenchProj", "Blank");
    manifest.custom_root_dir = Some(tmp_proj_dir.clone());
    manifest.init_on_disk()?;
    for group in [
        "Animations",
        "Audio",
        "Blueprints",
        "Characters",
        "Data",
        "Maps",
        "Materials",
        "Meshes",
        "Textures",
        "VFX",
    ] {
        for sub in 0..4 {
            manifest.create_content_folder(&format!("{}/Sub_{:02}", group, sub))?;
        }
    }
    let t_cb = Instant::now();
    let mut folder_count = 0usize;
    for _ in 0..120usize {
        folder_count = manifest.list_content_folders().len();
    }
    let content_scan_120_frames_ms = t_cb.elapsed().as_secs_f64() * 1000.0;
    let cooked_startup = bench_packaged_mesh_load(&tmp_proj_dir);
    let _ = std::fs::remove_dir_all(&tmp_proj_dir);
    let cooked_startup = cooked_startup?;

    // 25 HighFidelityVehiclePrefab entities stepped for 120 frames
    let mut veh_world = World::new("VehBench");
    for i in 0..25usize {
        let prefab = HighFidelityVehiclePrefab::build_reference_automobile();
        let mut ent = Entity::new(format!("Vehicle_{:02}", i));
        ent.components
            .insert("VehiclePrefabState".into(), serde_json::to_value(&prefab)?);
        veh_world.spawn(ent);
    }
    let t_veh = Instant::now();
    for _ in 0..120usize {
        // Measure live engine vehicle prefab runtime stepping (dense TypedComponentRegistry)
        engine_gameplay::vehicle_hierarchy::step_world_vehicle_prefabs(&mut veh_world, 1.0 / 60.0);
    }
    let vehicle_json_roundtrip_25x120_ms = t_veh.elapsed().as_secs_f64() * 1000.0;

    // Direct typed vehicle step baseline reference
    let mut typed_vehicles: Vec<HighFidelityVehiclePrefab> = (0..25)
        .map(|_| HighFidelityVehiclePrefab::build_reference_automobile())
        .collect();
    let t_veh_typed = Instant::now();
    for _ in 0..120usize {
        for v in &mut typed_vehicles {
            v.step_articulations(1.0 / 60.0);
        }
    }
    let vehicle_typed_cache_25x120_ms = t_veh_typed.elapsed().as_secs_f64() * 1000.0;

    let out = json!({
        "ecs_incremental": bench_incremental_ecs(),
        "scheduler_activity": bench_scheduler_activity(),
        "packaged_mesh_load": cooked_startup,
        "ecs_world_10k": {
            "entities": 10_000,
            "spawn_10k_ms": spawn_10k_ms,
            "find_by_name_1k_ms": find_by_name_1k_ms,
            "find_by_name_verified": found_names,
            "find_by_tag_200_ms": find_by_tag_200_ms,
            "find_by_tag_matches": found_tags_total,
            "world_matrix_10k_120f_avg_ms": matrix_pacing.avg_ms,
            "world_matrix_10k_120f_p50_ms": matrix_pacing.p50_ms,
            "world_matrix_10k_120f_p95_ms": matrix_pacing.p95_ms,
            "world_matrix_10k_120f_p99_ms": matrix_pacing.p99_ms,
            "matrix_checksum": checksum,
            "undo_snapshot_32_on_5k_ms": snapshot_undo_32_ms,
            "undo_delta_32_on_5k_ms": delta_undo_32_ms,
        },
        "messaging": {
            "hooks_20k_total_ms": hooks_20k_ms,
            "hooks_call_p50_us": hooks_pacing_us.p50_ms,
            "hooks_call_p95_us": hooks_pacing_us.p95_ms,
            "hooks_call_p99_us": hooks_pacing_us.p99_ms,
            "hooks_callbacks_executed": counter.load(std::sync::atomic::Ordering::Relaxed),
            "event_bus_5k_topic_drain_ms": event_bus_5k_ms,
        },
        "blueprint_runtime": {
            "nodes": bp.nodes.len(),
            "links": bp.links.len(),
            "ticks_2000_total_ms": bp_2k_ticks_ms,
            "tick_p50_us": bp_pacing_us.p50_ms,
            "tick_p95_us": bp_pacing_us.p95_ms,
            "tick_p99_us": bp_pacing_us.p99_ms,
            "final_energy_var": bp.variables.get("Energy").cloned().unwrap_or(Value::Null),
        },
        "profiler_overhead": {
            "frames_1000_x_25_scopes_ms": profiler_1k_frames_ms,
            "per_frame_us": (profiler_1k_frames_ms * 1000.0) / 1000.0,
        },
        "plugin_isolation": {
            "active_hook_listeners_while_disabled": active_hook_listeners_while_disabled,
            "registered_plugin_classes_while_disabled": registered_plugin_classes_while_disabled,
            "disabled_plugins_5k_frames_ms": disabled_plugins_5k_frames_ms,
        },
        "editor_and_pie_hotpaths": {
            "folders_indexed": folder_count,
            "content_folder_scan_120_frames_ms": content_scan_120_frames_ms,
            "vehicle_json_roundtrip_25x120_ms": vehicle_json_roundtrip_25x120_ms,
            "vehicle_typed_cache_25x120_ms": vehicle_typed_cache_25x120_ms,
        }
    });

    if let Some(p) = write_path {
        if let Some(parent) = p.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        std::fs::write(p, serde_json::to_string_pretty(&out)?)?;
    }
    println!("{}", serde_json::to_string_pretty(&out)?);
    Ok(out)
}

fn bench_packaged_mesh_load(dir: &std::path::Path) -> Result<Value> {
    let input = BTreeMap::from([
        ("mesh_a".to_string(), MeshData::plane(64.0, 64.0, 128)),
        ("mesh_b".to_string(), MeshData::sphere(2.0, 32, 64)),
    ]);
    let json_file = dir.join("game.meshes.json");
    let data = serde_json::to_vec(&input)?;
    std::fs::write(&json_file, &data)?;
    engine_assets::cooked::write_packaged_meshes(dir, &input)?;
    let mut cooked_ms = Vec::new();
    let mut json_ms = Vec::new();
    for _ in 0..10 {
        let t = Instant::now();
        let cooked = engine_assets::cooked::read_packaged_meshes(dir)?;
        cooked_ms.push(t.elapsed().as_secs_f32() * 1000.0);
        let t = Instant::now();
        let legacy: BTreeMap<String, MeshData> =
            serde_json::from_slice(&std::fs::read(&json_file)?)?;
        json_ms.push(t.elapsed().as_secs_f32() * 1000.0);
        let cooked = cooked.expect("fixture manifest was just written");
        ensure!(cooked.keys().eq(legacy.keys()));
        for (alias, mesh) in &cooked {
            ensure!(
                mesh.vertices.len() == legacy[alias].vertices.len()
                    && mesh.indices == legacy[alias].indices
            );
        }
    }
    let mut cooked_bytes = 0;
    for file in std::fs::read_dir(dir.join("Content").join("Cooked").join("Meshes"))? {
        cooked_bytes += file?.metadata()?.len();
    }
    Ok(json!({
        "mode": "warm OS cache, includes file reads and integrity checks",
        "meshes": input.len(),
        "vertices": input.values().map(|mesh| mesh.vertices.len()).sum::<usize>(),
        "indices": input.values().map(|mesh| mesh.indices.len()).sum::<usize>(),
        "cooked_bytes": cooked_bytes,
        "legacy_json_bytes": data.len(),
        "cooked_ms": analyze_frame_pacing(&cooked_ms),
        "legacy_json_ms": analyze_frame_pacing(&json_ms),
    }))
}

fn bench_incremental_ecs() -> Vec<Value> {
    const ENTITIES: usize = 2_500;
    const FRAMES: usize = 240;
    let mut results = Vec::new();
    for (profile, dynamic) in [
        ("static", 0),
        ("mixed", ENTITIES / 10),
        ("dynamic", ENTITIES),
    ] {
        let mut world = World::new(profile);
        let ids = world.spawn_batch((0..ENTITIES).map(|id| {
            let x = if profile == "dynamic" {
                (id % 10) as f32 * 0.1
            } else {
                (id % 50) as f32
            };
            Entity::new(format!("Actor{id}"))
                .with_tag("Actor")
                .with_transform(Transform::from_xyz(x, 0.0, (id / 50) as f32))
        }));
        world.prepare_indexes();
        for &id in &ids {
            world.typed_components.insert(id, 1_u32);
            world.world_matrix(id);
        }
        world.drain_render_journal();
        let mut mutate_ms = Vec::with_capacity(FRAMES);
        let mut extract_ms = Vec::with_capacity(FRAMES);
        let mut query_ms = Vec::with_capacity(FRAMES);
        let mut component_ms = Vec::with_capacity(FRAMES);
        let mut structure_ms = Vec::with_capacity(FRAMES);
        let mut journal_entries = 0;
        let mut position_checksum = 0.0_f64;
        for frame in 0..FRAMES {
            let t = Instant::now();
            for (i, &id) in ids[..dynamic].iter().enumerate() {
                world.set_transform(
                    id,
                    Transform::from_xyz(i as f32 * 0.1, frame as f32 * 0.01 + 1.0, 0.0),
                );
            }
            mutate_ms.push(t.elapsed().as_secs_f32() * 1000.0);
            let t = Instant::now();
            let (dirty, removed, full) = world.drain_render_journal();
            assert!(removed.is_empty() && !full && dirty.len() == dynamic);
            journal_entries += dirty.len();
            for id in dirty {
                position_checksum += f64::from(world.world_matrix(id).w_axis.x);
            }
            extract_ms.push(t.elapsed().as_secs_f32() * 1000.0);
            let t = Instant::now();
            std::hint::black_box(world.find_by_tag("Actor"));
            for &id in &ids[0..ENTITIES / 10] {
                std::hint::black_box(world.world_matrix(id));
            }
            query_ms.push(t.elapsed().as_secs_f32() * 1000.0);
            let t = Instant::now();
            let did = ids[frame % ENTITIES];
            assert!(world.typed_components.remove::<u32>(did).is_some());
            world.typed_components.insert(did, frame as u32);
            let sum: u64 = world
                .typed_components
                .column::<u32>()
                .unwrap()
                .iter()
                .map(|(_, v)| u64::from(*v))
                .sum();
            std::hint::black_box(sum);
            component_ms.push(t.elapsed().as_secs_f32() * 1000.0);
            let t = Instant::now();
            let transient = world.spawn(Entity::new("Transient"));
            assert!(world.despawn(transient).is_some());
            world.drain_render_journal();
            structure_ms.push(t.elapsed().as_secs_f32() * 1000.0);
        }
        results.push(json!({
            "profile": profile,
            "entities": ENTITIES,
            "moving_per_frame": dynamic,
            "samples": FRAMES,
            "total_journal_entries": journal_entries,
            "position_checksum": position_checksum,
            "transform_set": analyze_frame_pacing(&mutate_ms),
            "journal_and_changed_world_matrices": analyze_frame_pacing(&extract_ms),
            "tag_query_and_cached_world_matrices": analyze_frame_pacing(&query_ms),
            "typed_remove_insert_and_iterate": analyze_frame_pacing(&component_ms),
            "spawn_despawn": analyze_frame_pacing(&structure_ms),
        }));
    }
    results
}

fn bench_scheduler_activity() -> Vec<Value> {
    const SAMPLES: usize = 240;
    let ctx = EngineContext::new();
    let mut results = Vec::new();
    for mode in ["absent", "disabled", "interval_inactive", "active"] {
        let mut scheduler = SystemScheduler::default();
        if mode != "absent" {
            let frequency = if mode == "interval_inactive" {
                SystemFrequency::IntervalSeconds(600.0)
            } else {
                SystemFrequency::EveryFrame
            };
            scheduler.add_system(
                "measure",
                ScheduleStage::Update,
                0,
                frequency,
                None,
                |step| {
                    std::hint::black_box(step.frame_number);
                },
            );
            if mode == "disabled" {
                scheduler.set_system_enabled("measure", false);
            }
        }
        let mut timings_ms = Vec::with_capacity(SAMPLES);
        let mut callback_count = 0;
        for _ in 0..SAMPLES {
            let frame = Instant::now();
            callback_count += scheduler
                .tick_frame_with_report(&ctx, 1.0 / 60.0)
                .systems_run;
            timings_ms.push(frame.elapsed().as_secs_f32() * 1000.0);
        }
        results.push(json!({
            "mode": mode,
            "samples": SAMPLES,
            "callback_count": callback_count,
            "total_frame": analyze_frame_pacing(&timings_ms),
        }));
    }
    results
}

fn build_benchmark_blueprint_graph() -> BlueprintGraph {
    let mut bp = BlueprintGraph::new("BP_ArchBenchmarkActor");
    bp.var_defs
        .push(BlueprintVariable::new("Energy", PinType::Float));
    bp.variables.insert("Energy".into(), json!(10.0));
    bp.var_defs
        .push(BlueprintVariable::new("TickCount", PinType::Float));
    bp.variables.insert("TickCount".into(), json!(0.0));

    let mut add_node = |title: &str, kind: BlueprintNodeKind| -> Uuid {
        let id = Uuid::new_v4();
        bp.nodes.insert(
            id,
            BlueprintNode {
                id,
                title: title.into(),
                position: [0.0, 0.0],
                kind,
            },
        );
        id
    };

    let n_tick = add_node("Event Tick", BlueprintNodeKind::EventTick);
    let n_seq = add_node("Sequence", BlueprintNodeKind::Sequence { count: 2 });
    let n_get_e = add_node(
        "Get Energy",
        BlueprintNodeKind::GetVariable {
            name: "Energy".into(),
        },
    );
    let n_c1 = add_node("Const 1.5", BlueprintNodeKind::ConstFloat(1.5));
    let n_c2 = add_node("Const 0.98", BlueprintNodeKind::ConstFloat(0.98));
    let n_c3 = add_node("Const 0.25", BlueprintNodeKind::ConstFloat(0.25));
    let n_c4 = add_node("Const 100.0", BlueprintNodeKind::ConstFloat(100.0));
    let n_add1 = add_node("Add dt", BlueprintNodeKind::MathAdd);
    let n_mul1 = add_node("Mul 1.5", BlueprintNodeKind::MathMul);
    let n_sin = add_node("Sin", BlueprintNodeKind::MathSin);
    let n_cos = add_node("Cos", BlueprintNodeKind::MathCos);
    let n_add2 = add_node("Add trig", BlueprintNodeKind::MathAdd);
    let n_mul2 = add_node("Decay", BlueprintNodeKind::MathMul);
    let n_lerp = add_node("Lerp", BlueprintNodeKind::MathLerp);
    let n_clamp = add_node(
        "Clamp",
        BlueprintNodeKind::MathClamp {
            min: 0.0,
            max: 500.0,
        },
    );
    let n_abs = add_node("Abs", BlueprintNodeKind::MathAbs);
    let n_min = add_node("Min", BlueprintNodeKind::MathMin);
    let n_max = add_node("Max", BlueprintNodeKind::MathMax);
    let n_gt = add_node("Compare > 0", BlueprintNodeKind::CompareGreater);
    let n_zero = add_node("Const 0", BlueprintNodeKind::ConstFloat(0.0));
    let n_branch = add_node("Branch", BlueprintNodeKind::Branch);
    let n_set_e = add_node(
        "Set Energy",
        BlueprintNodeKind::SetVariable {
            name: "Energy".into(),
        },
    );
    let n_inc = add_node(
        "Inc TickCount",
        BlueprintNodeKind::IncrementVar {
            name: "TickCount".into(),
            delta: 1.0,
        },
    );
    let n_flip = add_node("FlipFlop", BlueprintNodeKind::FlipFlop);

    let mut link = |from_node: Uuid, from_pin: &str, to_node: Uuid, to_pin: &str| {
        bp.links.push(BlueprintLink {
            from_node,
            from_pin: from_pin.into(),
            to_node,
            to_pin: to_pin.into(),
        });
    };

    // Exec flow: EventTick -> Sequence -> Branch -> SetVariable -> FlipFlop, and Sequence then_1 -> IncrementVar
    link(n_tick, "exec_out", n_seq, "exec_in");
    link(n_seq, "then_0", n_branch, "exec_in");
    link(n_seq, "then_1", n_inc, "exec_in");
    link(n_branch, "true_out", n_set_e, "exec_in");
    link(n_set_e, "exec_out", n_flip, "exec_in");

    // Data evaluation DAG (14 data links evaluated every tick)
    link(n_get_e, "value", n_add1, "a");
    link(n_tick, "dt", n_add1, "b");
    link(n_add1, "result", n_mul1, "a");
    link(n_c1, "value", n_mul1, "b");
    link(n_mul1, "result", n_sin, "a");
    link(n_mul1, "result", n_cos, "a");
    link(n_sin, "result", n_add2, "a");
    link(n_cos, "result", n_add2, "b");
    link(n_get_e, "value", n_mul2, "a");
    link(n_c2, "value", n_mul2, "b");
    link(n_mul2, "result", n_lerp, "a");
    link(n_add2, "result", n_lerp, "b");
    link(n_c3, "value", n_lerp, "alpha");
    link(n_lerp, "result", n_abs, "a");
    link(n_abs, "result", n_min, "a");
    link(n_c4, "value", n_min, "b");
    link(n_min, "result", n_max, "a");
    link(n_zero, "value", n_max, "b");
    link(n_max, "result", n_clamp, "a");
    link(n_clamp, "result", n_gt, "a");
    link(n_zero, "value", n_gt, "b");
    link(n_gt, "result", n_branch, "condition");
    link(n_clamp, "result", n_set_e, "value");

    bp
}
