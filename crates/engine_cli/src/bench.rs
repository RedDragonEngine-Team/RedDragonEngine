//! Repeatable Release-mode Headless Engine Benchmark Suite (`engine-cli bench`).
//! Measures real quantitative timings, compression ratios, VRAM budgets, and scaling behavior.

use anyhow::Result;
use engine_assets::cooked::{cook_mesh_to_bytes, load_cooked_mesh_from_bytes, DerivedDataCache};
use engine_assets::mesh_opt::{
    evaluate_quantization_quality, generate_qem_lods, optimize_mesh_topology,
};
use engine_assets::texture_bcn::{
    cook_rgba_to_bcn, load_cooked_bcn_file, save_cooked_bcn_file, TextureProfile,
};
use engine_core::asset_registry::AssetRegistry;
use engine_core::mesh::{CompactVertex, MeshData};
use engine_core::recipe::ObjectRecipe;
use engine_core::world::{Entity, World};
use engine_physics::{BodyKind, ColliderShapeDesc, PhysicsWorld, RigidBodyDesc};
use engine_world::recipe_builder::build_mesh_from_recipe;
use engine_world::streaming::{StreamingSource, WorldPartitionStreamer};
use glam::{Mat4, Quat, Vec3};
use rayon::prelude::*;
use serde_json::json;
use std::path::{Path, PathBuf};
use std::time::Instant;

pub fn run_all_benchmarks() -> Result<()> {
    let mut report = serde_json::Map::new();

    // 1. Crytek Sponza: Cold OBJ vs Warm .emesh DDC + meshopt + CompactVertex
    let sponza_obj = Path::new("assets/sponza/sponza.obj");
    if sponza_obj.exists() {
        let t0 = Instant::now();
        let mut bundle = engine_assets::import_obj(sponza_obj)?;
        let opts = engine_assets::ImportOptions {
            uniform_scale: 0.01,
            rotation_deg: [0.0, 0.0, 0.0],
            recalculate_normals: false,
            ..Default::default()
        };
        engine_assets::apply_import_options(&mut bundle, &opts);
        let mut merged = engine_assets::merge_meshes_by_material(bundle.meshes, "Sponza");
        let cold_obj_ms = t0.elapsed().as_secs_f64() * 1000.0;

        let total_verts: usize = merged.iter().map(|m| m.vertices.len()).sum();
        let total_tris: usize = merged.iter().map(|m| m.triangle_count()).sum();
        let raw_vb_bytes = total_verts * std::mem::size_of::<engine_core::mesh::Vertex>();
        let compact_vb_bytes = total_verts * std::mem::size_of::<CompactVertex>();

        // Optimize topology + QEM LODs on all Sponza submeshes
        let t_opt = Instant::now();
        let mut lod1_tris = 0usize;
        for m in &mut merged {
            optimize_mesh_topology(m);
            generate_qem_lods(m, &[(18.0, 0.50), (45.0, 0.22)]);
            if let Some((_, idx)) = m.lod_meshes.first() {
                lod1_tris += idx.len() / 3;
            }
        }
        let meshopt_ms = t_opt.elapsed().as_secs_f64() * 1000.0;

        // Cook & round-trip via DDC
        let ddc = DerivedDataCache::default_local();
        let h = engine_assets::cooked::source_file_fingerprint(sponza_obj, "bench_sponza_v1")?;
        let t_cook = Instant::now();
        let cooked_path = ddc.save_bundle("bench_sponza", &h, &merged, &bundle.materials)?;
        let cook_ms = t_cook.elapsed().as_secs_f64() * 1000.0;
        let cooked_disk_bytes = std::fs::metadata(&cooked_path)?.len();

        let t_warm = Instant::now();
        let warm_hit = ddc.try_load_bundle("bench_sponza", &h)?;
        let warm_ddc_ms = t_warm.elapsed().as_secs_f64() * 1000.0;
        assert!(warm_hit.is_some());

        report.insert(
            "sponza_geometry".into(),
            json!({
                "submeshes": merged.len(),
                "vertices": total_verts,
                "triangles_lod0": total_tris,
                "triangles_lod1": lod1_tris,
                "obj_disk_bytes": std::fs::metadata(sponza_obj)?.len(),
                "cooked_ddc_bytes": cooked_disk_bytes,
                "raw_vb_bytes": raw_vb_bytes,
                "compact_vb_bytes": compact_vb_bytes,
                "vb_savings_pct": 100.0 * (1.0 - compact_vb_bytes as f64 / raw_vb_bytes.max(1) as f64),
                "cold_obj_parse_ms": cold_obj_ms,
                "meshopt_qem_ms": meshopt_ms,
                "cook_ddc_ms": cook_ms,
                "warm_ddc_load_ms": warm_ddc_ms,
                "ddc_speedup_x": cold_obj_ms / warm_ddc_ms.max(0.001),
            }),
        );
    }

    // 2. Real Sponza Textures: Uncompressed RGBA8+mips VRAM vs BC1/BC5+mips VRAM & .etex DDC
    let sponza_tex_dir = Path::new("assets/sponza/textures");
    if sponza_tex_dir.exists() {
        let tex_paths: Vec<PathBuf> = std::fs::read_dir(sponza_tex_dir)?
            .filter_map(|e| e.ok().map(|x| x.path()))
            .filter(|p| p.is_file())
            .collect();
        let ddc_tex_dir = PathBuf::from("Saved/DDC/bench_textures");
        let _ = std::fs::create_dir_all(&ddc_tex_dir);

        let t_cold_tex = Instant::now();
        let stats: Vec<(u64, u64, u64, PathBuf)> = tex_paths
            .par_iter()
            .filter_map(|p| {
                let img = image::open(p).ok()?.to_rgba8();
                let (w, h) = img.dimensions();
                if w < 4 || h < 4 {
                    return None;
                }
                let lower = p.file_name()?.to_string_lossy().to_lowercase();
                let profile =
                    if lower.contains("ddn") || lower.contains("bump") || lower.contains("norm") {
                        TextureProfile::NormalMap
                    } else {
                        TextureProfile::AlbedoSrgb
                    };
                // RGBA8 + full mipmap chain = w*h*4 * 4/3
                let rgba_vram = ((w as u64 * h as u64 * 4) * 4) / 3;
                let cooked = cook_rgba_to_bcn(img.as_raw(), w, h, profile).ok()?;
                let bcn_vram = cooked.total_vram_bytes() as u64;
                let out_etex = ddc_tex_dir.join(format!("{}.etex", lower));
                save_cooked_bcn_file(&out_etex, &cooked).ok()?;
                let etex_disk = std::fs::metadata(&out_etex).ok()?.len();
                Some((rgba_vram, bcn_vram, etex_disk, out_etex))
            })
            .collect();
        let cold_bcn_ms = t_cold_tex.elapsed().as_secs_f64() * 1000.0;

        let t_warm_tex = Instant::now();
        let warm_loaded: usize = stats
            .par_iter()
            .filter(|(_, _, _, ep)| load_cooked_bcn_file(ep).is_ok())
            .count();
        let warm_etex_ms = t_warm_tex.elapsed().as_secs_f64() * 1000.0;

        let total_rgba_vram: u64 = stats.iter().map(|s| s.0).sum();
        let total_bcn_vram: u64 = stats.iter().map(|s| s.1).sum();
        let total_etex_disk: u64 = stats.iter().map(|s| s.2).sum();
        let raw_disk_bytes: u64 = tex_paths
            .iter()
            .filter_map(|p| std::fs::metadata(p).ok().map(|m| m.len()))
            .sum();

        report.insert(
            "sponza_textures_bcn".into(),
            json!({
                "texture_count": stats.len(),
                "warm_verified": warm_loaded,
                "raw_disk_mb": raw_disk_bytes as f64 / (1024.0 * 1024.0),
                "etex_ddc_disk_mb": total_etex_disk as f64 / (1024.0 * 1024.0),
                "rgba8_mip_vram_mb": total_rgba_vram as f64 / (1024.0 * 1024.0),
                "bcn_mip_vram_mb": total_bcn_vram as f64 / (1024.0 * 1024.0),
                "vram_savings_pct": 100.0 * (1.0 - total_bcn_vram as f64 / total_rgba_vram.max(1) as f64),
                "cold_parallel_bcn_ms": cold_bcn_ms,
                "warm_parallel_etex_ms": warm_etex_ms,
                "etex_speedup_x": cold_bcn_ms / warm_etex_ms.max(0.001),
            }),
        );
    }

    // 3. Scene Scaling (0, 100, 1_000, 10_000 entities): World spawn, matrix eval, state-sorting & bind reduction
    let mut scaling = Vec::new();
    for &count in &[0usize, 100, 1_000, 10_000] {
        let mut world = World::default();
        let mats = [
            "metal", "stone", "wood", "concrete", "glass", "brick", "dirt", "gold",
        ];
        let meshes = ["cube", "sphere", "plane", "stairs"];
        let t_spawn = Instant::now();
        for i in 0..count {
            let mut e = Entity::new(format!("Obj_{}", i))
                .with_mesh(meshes[i % meshes.len()], mats[i % mats.len()]);
            let gx = (i % 100) as f32 * 2.5;
            let gz = (i / 100) as f32 * 2.5;
            e.transform.position = Vec3::new(gx, 0.5, gz);
            world.spawn(e);
        }
        let spawn_ms = t_spawn.elapsed().as_secs_f64() * 1000.0;

        // Measure unsorted vs sorted state-binds
        let t_eval = Instant::now();
        let mut items: Vec<(String, String, Mat4)> = world
            .entities
            .values()
            .map(|e| {
                (
                    e.material.clone().unwrap_or_default(),
                    e.mesh.clone().unwrap_or_default(),
                    world.world_matrix(e.id),
                )
            })
            .collect();
        let unsorted_binds = count_state_binds(&items);
        items.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        let sorted_binds = count_state_binds(&items);
        let frame_prep_ms = t_eval.elapsed().as_secs_f64() * 1000.0;

        scaling.push(json!({
            "entities": count,
            "spawn_ms": spawn_ms,
            "matrix_and_sort_ms": frame_prep_ms,
            "unsorted_state_binds": unsorted_binds,
            "sorted_state_binds": sorted_binds,
            "bind_reduction_pct": if unsorted_binds > 0 {
                100.0 * (1.0 - sorted_binds as f64 / unsorted_binds as f64)
            } else { 0.0 },
        }));
    }
    report.insert("scene_scaling".into(), json!(scaling));

    // 4. Parametric Recipes + Topology Validation + .emesh Cooking
    let t_rec = Instant::now();
    let bldg = ObjectRecipe::preset_modular_building();
    let (mut bldg_mesh, bldg_rep) = build_mesh_from_recipe(&bldg)?;
    optimize_mesh_topology(&mut bldg_mesh);
    generate_qem_lods(&mut bldg_mesh, &[(18.0, 0.50), (45.0, 0.22)]);
    let q_bldg = evaluate_quantization_quality(&bldg_mesh);
    let bldg_cooked = cook_mesh_to_bytes(&bldg_mesh)?;
    let bldg_rt = load_cooked_mesh_from_bytes(&bldg_cooked)?;
    let recipe_ms = t_rec.elapsed().as_secs_f64() * 1000.0;
    report.insert(
        "parametric_recipe".into(),
        json!({
            "name": bldg.name,
            "triangles": bldg_rt.triangle_count(),
            "sockets": bldg.sockets.sockets.len(),
            "topology_clean": !bldg_rep.has_hard_errors(),
            "uses_u16_ib": q_bldg.uses_u16_indices,
            "cooked_bytes": bldg_cooked.len(),
            "total_ms": recipe_ms,
        }),
    );

    // 5. Rapier3D Physics Step (200 dynamic bodies + 60 steps + 100 capsule sweeps)
    let ctx = engine_core::EngineContext::new();
    let mut phys = PhysicsWorld::default();
    let floor = ctx.world.write().spawn(Entity::new("BenchFloor"));
    phys.add_body(
        floor,
        Vec3::new(0.0, -0.5, 0.0),
        Quat::IDENTITY,
        &RigidBodyDesc {
            kind: BodyKind::Static,
            shape: ColliderShapeDesc::Box {
                half_extents: [100.0, 0.5, 100.0],
            },
            ..Default::default()
        },
    );
    for i in 0..200 {
        let id = ctx.world.write().spawn(Entity::new(format!("Dyn_{}", i)));
        phys.add_body(
            id,
            Vec3::new(
                (i % 20) as f32 * 1.5,
                2.0 + (i / 20) as f32 * 1.2,
                (i / 20) as f32 * 1.5,
            ),
            Quat::IDENTITY,
            &RigidBodyDesc::default(),
        );
    }
    let t_phys = Instant::now();
    for _ in 0..60 {
        phys.step(&ctx, 1.0 / 60.0);
    }
    let phys_60_ms = t_phys.elapsed().as_secs_f64() * 1000.0;

    let t_sweep = Instant::now();
    let mut sweep_hits = 0usize;
    for i in 0..100 {
        let origin = Vec3::new((i % 10) as f32, 3.0, (i / 10) as f32);
        if phys
            .shape_cast_capsule(origin, Vec3::NEG_Y, 10.0, 0.5, 0.35, None)
            .is_some()
        {
            sweep_hits += 1;
        }
    }
    let sweep_100_ms = t_sweep.elapsed().as_secs_f64() * 1000.0;
    report.insert(
        "physics_rapier3d".into(),
        json!({
            "bodies": 201,
            "step_avg_ms": phys_60_ms / 60.0,
            "steps_60_total_ms": phys_60_ms,
            "capsule_sweeps_100_ms": sweep_100_ms,
            "sweep_hits": sweep_hits,
        }),
    );

    // 6. WorldPartitionStreamer + AssetRegistry Deduplication
    let mut streamer = WorldPartitionStreamer::default();
    let mut total_dispatched = 0usize;
    let t_stream = Instant::now();
    for step in 0..60 {
        let src = StreamingSource {
            position: glam::DVec3::new(step as f64 * 12.0, 0.0, step as f64 * 6.0),
            velocity: Vec3::new(12.0, 0.0, 6.0),
            forward: Vec3::new(0.89, 0.0, 0.45),
            lookahead_seconds: 1.5,
        };
        let cmds = streamer.tick(&[src]);
        total_dispatched += cmds.dispatch_io.len();
    }
    let stream_60_ms = t_stream.elapsed().as_secs_f64() * 1000.0;

    let mut reg = AssetRegistry::with_ram_budget(64 * 1024 * 1024);
    let cube = MeshData::cube(1.0);
    for i in 0..500 {
        reg.register_mesh(format!("dup_cube_{}", i), cube.clone(), false);
    }
    let reg_stats = reg.stats();
    report.insert(
        "streaming_and_registry".into(),
        json!({
            "ticks": 60,
            "cells_dispatched": total_dispatched,
            "streamer_tick_avg_ms": stream_60_ms / 60.0,
            "registry_500_dups_unique_meshes": reg_stats.mesh_count,
            "registry_ram_bytes": reg_stats.used_ram_bytes,
            "registry_dedup_hits": reg_stats.hits,
        }),
    );

    println!(
        "{}",
        serde_json::to_string_pretty(&serde_json::Value::Object(report))?
    );
    Ok(())
}

fn count_state_binds(items: &[(String, String, Mat4)]) -> usize {
    let mut binds = 0usize;
    let mut prev_mat: Option<&str> = None;
    let mut prev_mesh: Option<&str> = None;
    for (mat, mesh, _) in items {
        if prev_mat != Some(mat.as_str()) {
            binds += 1;
            prev_mat = Some(mat.as_str());
        }
        if prev_mesh != Some(mesh.as_str()) {
            binds += 1;
            prev_mesh = Some(mesh.as_str());
        }
    }
    binds
}
