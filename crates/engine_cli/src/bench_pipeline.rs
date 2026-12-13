//! Repeatable Release-Mode Editor, Asset Pipeline & DDC Benchmark (`engine-cli bench-pipeline`) — Mandate §11.
//!
//! Benchmarks:
//! 1. `AssetCatalog` 10,000-asset registration, query, duplicate detection & Redirector batch rename/repair
//! 2. Incremental `DerivedDataCache` (`.emesh`, `.etex`, `.eanim`, `.eshader`, `.escene`) cold cook vs warm hit
//! 3. Nested `Prefab` + Variant resolution + `propagate_to_world` across 100 instances preserving overrides

use anyhow::{ensure, Result};
use engine_animation::{Bone, BoneTransform, Skeleton};
use engine_assets::cooked::{
    cook_animation_clip_to_bytes, cook_mesh_to_bytes, cook_scene_json_to_bytes,
    cook_shader_to_bytes, load_cooked_mesh_from_bytes, source_file_fingerprint, DerivedDataCache,
};
use engine_assets::texture_bcn::{cook_rgba_to_bcn, TextureProfile};
use engine_core::asset_governance::{
    blake3_hex, AssetCatalog, AssetGuid, AssetQuery, AssetRecord, AssetTypeId, LicenseInfo,
};
use engine_core::material::MaterialLibrary;
use engine_core::mesh::MeshData;
use engine_core::prefab::{
    ConflictPolicy, NestedPrefabRef, Prefab, PrefabLibrary, PrefabVariantOverride,
};
use engine_core::world::{Entity, Transform, World};
use glam::{Mat4, Vec3};
use serde_json::{json, Value};
use std::path::Path;
use std::time::Instant;
use uuid::Uuid;

fn run_metadata() -> Value {
    json!({
        "build_profile": if cfg!(debug_assertions) { "debug" } else { "release" },
        "os": std::env::consts::OS,
        "architecture": std::env::consts::ARCH,
        "logical_processors_available": std::thread::available_parallelism().map(|n| n.get()).ok(),
        "unix_time_seconds": std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .ok(),
    })
}

pub fn run_pipeline_benchmarks(out_path: Option<&Path>) -> Result<Value> {
    let t_total = Instant::now();

    // 1. AssetCatalog 10,000-asset scale benchmark
    let t_insert = Instant::now();
    let mut catalog = AssetCatalog::default();
    let mut renames = Vec::new();
    let mut world = World::new("BenchPipelineWorld");
    let mut mats = MaterialLibrary::default();
    for i in 0..10_000usize {
        let asset_type = match i % 5 {
            0 => AssetTypeId::StaticMesh,
            1 => AssetTypeId::Texture,
            2 => AssetTypeId::Material,
            3 => AssetTypeId::AnimationClip,
            _ => AssetTypeId::Prefab,
        };
        let vpath = format!("/Game/Bench/{}/asset_{i:05}", asset_type.as_str());
        let hash_hex = blake3_hex(format!("content_{}", i % 9_500).as_bytes());
        if i < 50 {
            renames.push((
                vpath.clone(),
                format!("/Game/BenchMoved/{}/asset_{i:05}", asset_type.as_str()),
            ));
            let mut ent = Entity::new(format!("Actor_{i}"));
            ent.transform = Transform::from_xyz(i as f32, 0.0, 0.0);
            ent.mesh = Some(vpath.clone());
            world.spawn(ent);
        }
        let dep_guid = if i > 0 {
            vec![AssetGuid::deterministic(
                "bench",
                &format!("asset_{:05}", i - 1),
            )]
        } else {
            vec![]
        };
        catalog.register(AssetRecord {
            guid: AssetGuid::deterministic("bench", &format!("asset_{i:05}")),
            logical_path: vpath,
            source_path: Some(format!("Content/Bench/asset_{i:05}.glb")),
            asset_type,
            content_hash_hex: hash_hex,
            version: 1,
            estimated_memory_bytes: 4096 + (i as u64 * 16),
            tags: vec![if i % 2 == 0 {
                "environment".into()
            } else {
                "character".into()
            }],
            dependencies: dep_guid,
            license: LicenseInfo::default(),
            package_id: None,
        });
    }
    let insert_10k_ms = t_insert.elapsed().as_secs_f64() * 1000.0;

    let t_search = Instant::now();
    let mut found_total = 0usize;
    for q in 0..100 {
        let hits = catalog.query(&AssetQuery {
            text_contains: Some(format!("asset_{:02}", q % 99)),
            limit: 50,
            ..Default::default()
        });
        found_total += hits.len();
    }
    let search_100_queries_ms = t_search.elapsed().as_secs_f64() * 1000.0;

    let t_dup = Instant::now();
    let dups = catalog.find_duplicate_content_hashes();
    let duplicate_detection_ms = t_dup.elapsed().as_secs_f64() * 1000.0;
    ensure!(
        dups.len() == 500,
        "Expected 500 duplicate groups, got {}",
        dups.len()
    );

    let t_rename = Instant::now();
    let moved = catalog
        .batch_rename_or_move(&renames)
        .map_err(|e| anyhow::anyhow!(e))?;
    let repaired = catalog.repair_world_references(&mut world, &mut mats);
    let batch_rename_and_repair_ms = t_rename.elapsed().as_secs_f64() * 1000.0;
    ensure!(
        moved.len() == 50 && repaired >= 50,
        "Expected 50 moved/repaired"
    );

    // 2. Incremental DDC & multi-format cooking benchmark
    let ddc_dir = std::env::temp_dir().join(format!("rde_bench_ddc_{}", Uuid::new_v4()));
    let ddc = DerivedDataCache::new(&ddc_dir);
    let src_file = ddc_dir.join("sample_src.bin");
    std::fs::create_dir_all(&ddc_dir)?;
    std::fs::write(&src_file, b"pipeline-benchmark-source-payload-v1")?;
    let fp = source_file_fingerprint(&src_file, "v1")?;

    let mesh = MeshData::cube(1.0);
    let t_cook = Instant::now();
    let emesh_bytes = cook_mesh_to_bytes(&mesh)?;
    let etex = cook_rgba_to_bcn(&[200u8; 4 * 4 * 4], 4, 4, TextureProfile::AlbedoSrgb)?;
    let skel = Skeleton {
        name: "BenchSkel".into(),
        bones: vec![Bone {
            name: "Root".into(),
            parent: None,
            local_bind_pose: BoneTransform::default(),
            inverse_bind_matrix: Mat4::IDENTITY,
        }],
        root_transform: Mat4::IDENTITY,
    };
    let clip = engine_animation::motion_ai::generate_clip_from_prompt(&skel, "walk", 1.0, 30.0);
    let eanim_bytes = cook_animation_clip_to_bytes(&clip, 0.001, 0.2)?;
    let eshader_bytes = cook_shader_to_bytes("vertex_main", &[0x07230203, 0x00010000, 0])?;
    let escene_bytes = cook_scene_json_to_bytes(br#"{"name":"BenchScene","entities":[]}"#)?;
    ddc.save_bundle("bench_mesh", &fp, &[mesh.clone()], &[])?;
    let cold_cook_ms = t_cook.elapsed().as_secs_f64() * 1000.0;

    let t_warm = Instant::now();
    let mut warm_hits = 0usize;
    for _ in 0..100 {
        if let Some((meshes, _)) = ddc.try_load_bundle("bench_mesh", &fp)? {
            ensure!(meshes[0].vertices.len() == mesh.vertices.len());
            warm_hits += 1;
        }
    }
    let loaded_emesh = load_cooked_mesh_from_bytes(&emesh_bytes)?;
    ensure!(loaded_emesh.vertices.len() == mesh.vertices.len());
    let warm_100_ddc_loads_ms = t_warm.elapsed().as_secs_f64() * 1000.0;
    let _ = std::fs::remove_dir_all(&ddc_dir);

    // 3. Nested Prefab + Variant + Propagation benchmark (100 instances)
    let mut lib = PrefabLibrary::default();
    let mut root_ent = Entity::new("PropRoot");
    root_ent.mesh = Some("cube".into());
    root_ent.material = Some("metal".into());
    root_ent.tags.insert("prop".into());
    let base = Prefab::from_entity("PropBase", "Props", &root_ent);
    lib.insert(base);

    let mut compound_ent = Entity::new("CompoundRoot");
    compound_ent.mesh = Some("cube".into());
    let mut compound = Prefab::from_entity("CompoundBuilding", "Buildings", &compound_ent);
    compound.child_prefabs.push(NestedPrefabRef {
        prefab_name: "PropBase".into(),
        local_offset: Vec3::new(-2.0, 0.0, 0.0),
        local_rotation: glam::Quat::IDENTITY,
        local_scale: Vec3::ONE,
        tag_override: Some("nested_prop".into()),
    });
    compound.variant_overrides.push(PrefabVariantOverride {
        component_overrides: Default::default(),
        entity_index: 0,
        position_delta: None,
        scale_mult: None,
        mesh: None,
        material: Some("brick".into()),
        add_tags: vec!["variant_brick".into()],
    });
    lib.insert(compound.clone());

    let mut prefab_world = World::new("PrefabBench");
    let t_spawn = Instant::now();
    for i in 0..100 {
        let ids = compound.spawn_into_ex(
            &mut prefab_world,
            &lib,
            Vec3::new(i as f32 * 4.0, 0.0, 0.0),
            0,
        );
        ensure!(!ids.is_empty());
    }
    let spawn_100_nested_ms = t_spawn.elapsed().as_secs_f64() * 1000.0;

    let t_prop = Instant::now();
    let (updated, preserved) = compound.propagate_to_world(
        &mut prefab_world,
        &lib,
        ConflictPolicy::PreserveInstanceOverride,
    );
    let propagate_100_ms = t_prop.elapsed().as_secs_f64() * 1000.0;

    let report = json!({
        "metadata": run_metadata(),
        "asset_catalog_10k": {
            "insert_10k_ms": insert_10k_ms,
            "search_100_queries_ms": search_100_queries_ms,
            "search_hits_total": found_total,
            "duplicate_detection_ms": duplicate_detection_ms,
            "duplicate_groups": dups.len(),
            "batch_rename_50_and_repair_ms": batch_rename_and_repair_ms,
            "repaired_references": repaired,
        },
        "ddc_and_cooking": {
            "cold_cook_all_formats_ms": cold_cook_ms,
            "emesh_bytes": emesh_bytes.len(),
            "etex_mip_levels": etex.mips.len(),
            "eanim_bytes": eanim_bytes.len(),
            "eshader_bytes": eshader_bytes.len(),
            "escene_bytes": escene_bytes.len(),
            "warm_100_ddc_loads_ms": warm_100_ddc_loads_ms,
            "warm_hits": warm_hits,
        },
        "prefab_composition_100": {
            "spawn_100_nested_variant_ms": spawn_100_nested_ms,
            "propagate_100_ms": propagate_100_ms,
            "updated_entities": updated,
            "preserved_overrides": preserved,
            "world_entities": prefab_world.entities.len(),
        },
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
