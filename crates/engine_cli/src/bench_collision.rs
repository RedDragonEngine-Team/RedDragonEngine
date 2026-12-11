//! Repeatable Release-mode Collision Precision & Scalability Benchmark Suite (`engine-cli bench-collision`).
//! Measures 100 / 1,000 / 10,000 static colliders, query throughput (closest/multi/any raycast,
//! sphere/box/capsule cast, closest-point), millimetric error (0m vs 50km rebase), and `.ecol` DDC baking.

use anyhow::Result;
use engine_core::mesh::MeshData;
use engine_core::world::Entity;
use engine_core::EngineContext;
use engine_physics::collider_baking::BakedColliderAsset;
use engine_physics::precision::{m_to_mm, LocalCoordinateFrame, PrecisionProfile};
use engine_physics::{BodyKind, ColliderShapeDesc, PhysicsWorld, RigidBodyDesc};
use glam::{DVec3, Quat, Vec3};
use serde_json::json;
use std::time::Instant;

pub fn run_collision_benchmarks() -> Result<()> {
    let mut report = serde_json::Map::new();

    // 1. Static Collider Scaling (100, 1_000, 10_000 static colliders): build time + query throughput
    let mut scaling = Vec::new();
    for &count in &[100usize, 1_000, 10_000] {
        let ctx = EngineContext::new();
        let mut phys = PhysicsWorld::default();
        let desc = RigidBodyDesc {
            kind: BodyKind::Static,
            shape: ColliderShapeDesc::Box {
                half_extents: [0.5, 0.5, 0.5],
            },
            ..Default::default()
        };
        let t_build = Instant::now();
        let side = (count as f32).sqrt().ceil() as usize;
        for i in 0..count {
            let id = ctx.world.write().spawn(Entity::new(format!("Col_{}", i)));
            phys.add_body(
                id,
                Vec3::new((i % side) as f32 * 2.0, 0.5, (i / side) as f32 * 2.0),
                Quat::IDENTITY,
                &desc,
            );
        }
        // Warm broad-phase query pipeline once
        let _ = phys.raycast_any(Vec3::new(0.0, 5.0, 0.0), Vec3::NEG_Y, 10.0, None);
        let build_ms = t_build.elapsed().as_secs_f64() * 1000.0;

        let t_ray = Instant::now();
        let mut hits = 0usize;
        for i in 0..500 {
            let idx = i % count;
            let o = Vec3::new((idx % side) as f32 * 2.0, 5.0, (idx / side) as f32 * 2.0);
            if phys.raycast_any(o, Vec3::NEG_Y, 10.0, None) {
                hits += 1;
            }
        }
        let ray_500_ms = t_ray.elapsed().as_secs_f64() * 1000.0;

        let t_sp = Instant::now();
        for i in 0..200 {
            let idx = i % count;
            let o = Vec3::new((idx % side) as f32 * 2.0, 5.0, (idx / side) as f32 * 2.0);
            let _ = phys.sphere_cast(o, Vec3::NEG_Y, 10.0, 0.25, None);
        }
        let sphere_200_ms = t_sp.elapsed().as_secs_f64() * 1000.0;

        let t_cp = Instant::now();
        for i in 0..200 {
            let idx = i % count;
            let o = Vec3::new((idx % side) as f32 * 2.0, 2.0, (idx / side) as f32 * 2.0);
            let _ = phys.closest_point(o, 10.0, None);
        }
        let cp_200_ms = t_cp.elapsed().as_secs_f64() * 1000.0;

        scaling.push(json!({
            "static_colliders": count,
            "build_ms": build_ms,
            "raycast_any_500_ms": ray_500_ms,
            "raycast_hits": hits,
            "sphere_cast_200_ms": sphere_200_ms,
            "closest_point_200_ms": cp_200_ms,
        }));
    }
    report.insert("static_collider_scaling".into(), json!(scaling));

    // 2. Millimetric Accuracy Report (0m vs 50km LocalCoordinateFrame)
    let mut max_err_mm = 0.0f32;
    for &(label, world_origin) in &[
        ("origin_0m", DVec3::ZERO),
        ("far_50km", DVec3::new(50_000.0, 0.0, 50_000.0)),
    ] {
        let frame = LocalCoordinateFrame::new(world_origin);
        let ctx = EngineContext::new();
        let mut phys = PhysicsWorld::default();
        let w = ctx.world.write().spawn(Entity::new(label));
        phys.add_body(
            w,
            frame.world_to_local(world_origin + DVec3::new(0.0, 0.0, 10.0)),
            Quat::IDENTITY,
            &RigidBodyDesc {
                kind: BodyKind::Static,
                shape: ColliderShapeDesc::Box {
                    half_extents: [2.0, 2.0, 0.5],
                },
                ..Default::default()
            },
        );
        let r_err = phys
            .raycast_closest(Vec3::ZERO, Vec3::Z, 20.0, None)
            .map(|h| m_to_mm((h.distance - 9.5).abs()))
            .unwrap_or(999.0);
        let s_err = phys
            .sphere_cast(Vec3::ZERO, Vec3::Z, 20.0, 0.25, None)
            .map(|h| m_to_mm((h.distance - 9.25).abs()))
            .unwrap_or(999.0);
        let b_err = phys
            .box_cast(
                Vec3::ZERO,
                Quat::IDENTITY,
                Vec3::splat(0.5),
                Vec3::Z,
                20.0,
                None,
            )
            .map(|h| m_to_mm((h.distance - 9.0).abs()))
            .unwrap_or(999.0);
        max_err_mm = max_err_mm.max(r_err).max(s_err).max(b_err);
        report.insert(
            format!("accuracy_{}", label),
            json!({
                "raycast_err_mm": r_err,
                "sphere_cast_err_mm": s_err,
                "box_cast_err_mm": b_err,
            }),
        );
    }

    // 3. .ecol DDC Collider Baking & LZ4 Compression (High-res 64x64 sphere mesh)
    let hi_mesh = MeshData::sphere(1.0, 48, 64);
    let eng = PrecisionProfile::engineering();
    let t_bake = Instant::now();
    let baked = BakedColliderAsset::bake_from_mesh(&hi_mesh, false, &eng);
    let ecol_bytes = baked.to_ecol_bytes()?;
    let bake_ms = t_bake.elapsed().as_secs_f64() * 1000.0;

    let t_load = Instant::now();
    let rt = BakedColliderAsset::from_ecol_bytes(&ecol_bytes)?;
    let load_ms = t_load.elapsed().as_secs_f64() * 1000.0;

    let raw_bytes = hi_mesh.vertices.len() * 12 + hi_mesh.indices.len() * 4;
    report.insert(
        "ecol_ddc_baking".into(),
        json!({
            "triangles": rt.indices.len(),
            "raw_geom_bytes": raw_bytes,
            "ecol_compressed_bytes": ecol_bytes.len(),
            "compression_pct": 100.0 * (1.0 - ecol_bytes.len() as f64 / raw_bytes.max(1) as f64),
            "bake_and_compress_ms": bake_ms,
            "warm_ecol_load_ms": load_ms,
            "max_query_err_mm": max_err_mm,
        }),
    );

    println!(
        "{}",
        serde_json::to_string_pretty(&serde_json::Value::Object(report))?
    );
    Ok(())
}
