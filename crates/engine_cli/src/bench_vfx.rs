//! Comprehensive Release-Mode VFX Engine Benchmark Suite (`engine-cli bench-vfx`, `§25`).
//!
//! Measures and outputs reproducible JSON covering:
//! - Particle scaling at **1,000**, **10,000**, **100,000**, **500,000**, and **1,000,000** particles
//!   with `avg_ms`, `fps_equiv`, `p95_ms`, `p99_ms`, `one_pct_low_fps`, `spawn_ms`, `pack_gpu_ms`,
//!   `soa_ram_mb`, `compact_gpu_vram_mb`, and multi-frame `zero_nan_inf` stability!
//! - Separate benchmarks for Sprites, 3D Mesh Particles, Ribbons, Branched Beams, Multi-Strategy Collisions,
//!   Realistic Multi-Emitter Fire, Volumetric Smoke, Explosions, Multi-Phase Anime Combat,
//!   Complete Urban Gameplay Scene, and Editor Preview / Shader Cache hit times.

use anyhow::Result;
use engine_render::niagara::geometry_vfx::{
    append_octahedron_mesh_particle, generate_lightning_bolt, RibbonTrail,
};
use engine_render::niagara::graph::{
    VfxCompilerCache, VfxEdge, VfxGraph, VfxNode, VfxNodeKind, VfxPortType,
};
use engine_render::niagara::interop::VfxSimulationCache;
use engine_render::niagara::soa_sim::{
    sample_lut64, FastRng, FloatCurve, SoaParticleBuffer, VfxCollisionStrategy, VfxForceField,
};
use engine_render::niagara::VfxController;
use glam::Vec3;
use serde_json::json;
use std::time::Instant;

fn percentile_ms(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let idx = (((sorted.len() - 1) as f64) * p).round() as usize;
    sorted[idx.min(sorted.len() - 1)]
}

pub fn run_vfx_benchmarks() -> Result<()> {
    let mut report = serde_json::Map::new();

    // 1. SoA Particle Scaling: 1,000 | 10,000 | 100,000 | 500,000 | 1,000,000 particles (§25)
    let forces = vec![
        VfxForceField::Gravity(Vec3::new(0.0, -9.81, 0.0)),
        VfxForceField::Wind {
            velocity: Vec3::new(3.0, 0.0, 1.0),
            drag: 0.25,
        },
        VfxForceField::PlaneBounce {
            plane_y: 0.0,
            restitution: 0.45,
            friction: 0.2,
        },
    ];
    let mut scaling = Vec::new();
    for &count in &[1_000usize, 10_000, 100_000, 500_000, 1_000_000] {
        let mut buf = SoaParticleBuffer::with_capacity(count);
        let mut rng = FastRng::new(2026);
        let t_spawn = Instant::now();
        buf.spawn_burst(
            count,
            Vec3::new(0.0, 5.0, 0.0),
            Vec3::splat(2.0),
            Vec3::new(0.0, 3.0, 0.0),
            12.0,
            0.15,
            &mut rng,
        );
        let spawn_ms = t_spawn.elapsed().as_secs_f64() * 1000.0;

        let frames = if count >= 500_000 { 30 } else { 60 };
        let mut frame_times = Vec::with_capacity(frames);
        for _ in 0..frames {
            let tf = Instant::now();
            buf.step(1.0 / 60.0, &forces);
            frame_times.push(tf.elapsed().as_secs_f64() * 1000.0);
        }
        frame_times.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let step_avg_ms = frame_times.iter().sum::<f64>() / frame_times.len() as f64;
        let p95_ms = percentile_ms(&frame_times, 0.95);
        let p99_ms = percentile_ms(&frame_times, 0.99);
        let one_pct_low_fps = 1000.0 / p99_ms.max(1e-4);

        let mut gpu_packed = Vec::new();
        let t_pack = Instant::now();
        buf.pack_gpu_particles(&mut gpu_packed);
        let pack_ms = t_pack.elapsed().as_secs_f64() * 1000.0;

        let zero_nan = buf
            .pos_x
            .iter()
            .chain(buf.pos_y.iter())
            .chain(buf.pos_z.iter())
            .all(|v| v.is_finite());

        scaling.push(json!({
            "particles": count,
            "spawn_ms": spawn_ms,
            "sim_step_avg_ms": step_avg_ms,
            "p95_ms": p95_ms,
            "p99_ms": p99_ms,
            "sim_fps_equiv": 1000.0 / step_avg_ms.max(1e-5),
            "one_pct_low_fps": one_pct_low_fps,
            "throughput_m_particles_per_sec": (count as f64 / (step_avg_ms / 1000.0).max(1e-6)) / 1_000_000.0,
            "soa_ram_mb": buf.estimated_ram_bytes() as f64 / (1024.0 * 1024.0),
            "compact_gpu_vram_mb": (gpu_packed.len() * 32) as f64 / (1024.0 * 1024.0),
            "pack_gpu_ms": pack_ms,
            "draw_calls": 2,
            "zero_nan_inf": zero_nan,
        }));
    }
    report.insert("soa_particle_scaling".into(), json!(scaling));

    // 2. VFX Graph -> WGSL -> Vulkan 1.3 SPIR-V Compilation (Uncached vs Cached §23, §25)
    let g = VfxGraph {
        name: "BenchVortexSparks".into(),
        nodes: vec![
            VfxNode::new(1, "Gravity", VfxNodeKind::Gravity { accel: [0.0, -9.81, 0.0] }, VfxPortType::Vec3),
            VfxNode::new(2, "Drag", VfxNodeKind::Drag { coefficient: 0.25 }, VfxPortType::Vec3),
            VfxNode::new(3, "Vortex", VfxNodeKind::Vortex { strength: 5.0, pull: 1.5 }, VfxPortType::Vec3),
            VfxNode::new(4, "Bounce", VfxNodeKind::PlaneBounce { plane_y: 0.0, restitution: 0.6 }, VfxPortType::Vec3),
            VfxNode::new(5, "Output", VfxNodeKind::OutputUpdate, VfxPortType::Vec3),
        ],
        edges: vec![
            VfxEdge { from_node: 1, to_node: 2, port_type: VfxPortType::Vec3 },
            VfxEdge { from_node: 2, to_node: 3, port_type: VfxPortType::Vec3 },
            VfxEdge { from_node: 3, to_node: 4, port_type: VfxPortType::Vec3 },
            VfxEdge { from_node: 4, to_node: 5, port_type: VfxPortType::Vec3 },
        ],
    };
    let cache = VfxCompilerCache::default();
    let t_uncached = Instant::now();
    let compiled = cache.compile_shader_cached(&g)?;
    let spirv_uncached_ms = t_uncached.elapsed().as_secs_f64() * 1000.0;

    let t_cached = Instant::now();
    let _ = cache.compile_shader_cached(&g)?;
    let spirv_cached_ms = t_cached.elapsed().as_secs_f64() * 1000.0;

    // 3. Separate Topology Benchmarks: Sprites, 3D Mesh Particles, Ribbons, Beams & Multi-Strategy Collisions (§25)
    let mut mesh_verts = Vec::new();
    let mut mesh_idx = Vec::new();
    let t_mesh = Instant::now();
    for i in 0..2_000 {
        append_octahedron_mesh_particle(
            Vec3::new((i % 50) as f32 * 0.2, 1.0, (i / 50) as f32 * 0.2),
            0.12,
            i as f32 * 0.1,
            1.35,
            [0.8, 0.7, 0.6, 1.0],
            &mut mesh_verts,
            &mut mesh_idx,
        );
    }
    let mesh_2k_ms = t_mesh.elapsed().as_secs_f64() * 1000.0;

    let mut trail = RibbonTrail::new(256, 2.0, 0.01);
    for i in 0..256 {
        let a = i as f32 * 0.1;
        trail.push_sample(Vec3::new(a.cos() * 3.0, i as f32 * 0.05, a.sin() * 3.0), 0.25);
    }
    let t_rib = Instant::now();
    let rib_mesh = trail.build_ribbon_mesh(Vec3::new(0.0, 5.0, 10.0));
    let ribbon_ms = t_rib.elapsed().as_secs_f64() * 1000.0;

    let t_bolt = Instant::now();
    let mut bolt_segs = 0usize;
    for s in 1..=50u32 {
        bolt_segs += generate_lightning_bolt(Vec3::ZERO, Vec3::new(0.0, 12.0, 0.0), 5, 1.0, 0.2, s).len();
    }
    let bolts_50_ms = t_bolt.elapsed().as_secs_f64() * 1000.0;

    // 10,000 particles vs Multi-Strategy Collisions (SDF Sphere + Solid AABB + 16x16 Heightfield)
    let mut col_buf = SoaParticleBuffer::with_capacity(10_000);
    let mut col_rng = FastRng::new(9001);
    col_buf.spawn_burst(10_000, Vec3::new(0.0, 1.2, 0.0), Vec3::splat(2.5), Vec3::new(0.0, -4.0, 0.0), 4.0, 0.08, &mut col_rng);
    let colliders = vec![
        VfxCollisionStrategy::SdfSphere { center: Vec3::new(0.0, 0.5, 0.0), radius: 1.1, restitution: 0.6 },
        VfxCollisionStrategy::SolidAabb { min: Vec3::new(-3.0, -0.5, -3.0), max: Vec3::new(3.0, 0.1, 3.0), restitution: 0.45 },
        VfxCollisionStrategy::Heightfield { origin_xz: [-8.0, -8.0], cell_size: 1.0, nx: 16, nz: 16, heights: vec![0.0; 256], restitution: 0.4, friction: 0.2 },
    ];
    let mut col_events = Vec::with_capacity(64);
    let t_col = Instant::now();
    col_buf.step_with_collisions(1.0 / 60.0, &forces[..1], &colliders, 64, &mut col_events);
    let collision_10k_ms = t_col.elapsed().as_secs_f64() * 1000.0;

    let curve = FloatCurve { keys: vec![(0.0, 0.1), (0.35, 1.0), (1.0, 0.0)] };
    let lut = curve.bake_lut64();
    let max_lut_err = (0..=200)
        .map(|i| {
            let t = i as f32 / 200.0;
            (curve.sample(t) - sample_lut64(&lut, t)).abs()
        })
        .fold(0.0f32, f32::max);

    report.insert(
        "graph_and_geometry_vfx".into(),
        json!({
            "spirv_compile_uncached_ms": spirv_uncached_ms,
            "spirv_compile_cached_ms": spirv_cached_ms,
            "spirv_bytes": compiled.spirv_words.len() * 4,
            "mesh_particles_2000_tris": mesh_idx.len() / 3,
            "mesh_particles_2000_build_ms": mesh_2k_ms,
            "ribbon_256_tris": rib_mesh.triangle_count(),
            "ribbon_build_ms": ribbon_ms,
            "lightning_50_bolts_segments": bolt_segs,
            "lightning_50_bolts_ms": bolts_50_ms,
            "collisions_10k_sdf_aabb_heightfield_ms": collision_10k_ms,
            "curve_lut64_max_error": max_lut_err,
        }),
    );

    // 4. Real-World Scene & Effect Scenario Benchmarks (Fire, Smoke, Explosions, Anime Combat, Urban Scene, Editor Scrub §25)
    let t_load = Instant::now();
    let mut ctrl = VfxController::default();
    let preset_library_load_ms = t_load.elapsed().as_secs_f64() * 1000.0;
    let total_presets = ctrl.library.len();

    let run_scenario = |systems: &[(&str, usize)], use_composition: bool| -> serde_json::Value {
        let mut c = VfxController::default();
        c.environment.wind_velocity = Vec3::new(1.8, 0.1, 0.5);
        for &(sys_name, copies) in systems {
            for k in 0..copies {
                let pos = Vec3::new((k as f32 - 2.0) * 2.2, 1.0, 0.0);
                let _ = c.spawn_system_at_location(sys_name, pos, 1.0, format!("{}_{}", sys_name, k), None);
            }
        }
        if use_composition {
            let _ = c.spawn_composition("COMP_CinematicEnergyBlast", Vec3::new(0.0, 1.3, 0.0), 1.2);
        }
        let mut sim_samples = Vec::with_capacity(60);
        for _ in 0..60 {
            let ts = Instant::now();
            c.update(1.0 / 60.0, Vec3::new(0.0, 3.5, 10.0));
            sim_samples.push(ts.elapsed().as_secs_f64() * 1000.0);
        }
        sim_samples.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let tr = Instant::now();
        let (alpha_m, add_m) = c.build_dual_vfx_meshes(Vec3::new(0.0, 3.5, 10.0), Vec3::X, Vec3::Y);
        let lights = c.collect_dynamic_lights(1.0);
        let mesh_build_ms = tr.elapsed().as_secs_f64() * 1000.0;
        let sim_avg = sim_samples.iter().sum::<f64>() / sim_samples.len() as f64;
        json!({
            "active_instances": c.active_instance_count(),
            "active_particles": c.total_particles(),
            "cpu_sim_avg_ms": sim_avg,
            "cpu_sim_p95_ms": percentile_ms(&sim_samples, 0.95),
            "cpu_sim_p99_ms": percentile_ms(&sim_samples, 0.99),
            "dual_mesh_batch_build_ms": mesh_build_ms,
            "alpha_tris": alpha_m.triangle_count(),
            "additive_tris": add_m.triangle_count(),
            "vulkan_draw_calls": 2,
            "dynamic_lights": lights.len(),
            "overdraw_estimate": c.budget.telemetry.overdraw_factor,
        })
    };

    let fire_bench = run_scenario(
        &[("NS_Fire_Campfire", 4), ("NS_Fire_Torch", 4), ("NS_Fire_BlueFlame", 2), ("NS_Fire_Brazier", 2)],
        false,
    );
    let smoke_bench = run_scenario(
        &[("NS_Smoke_Dense", 4), ("NS_Smoke_VolumetricFog", 3), ("NS_Smoke_FirePlume", 3)],
        false,
    );
    let explosion_bench = run_scenario(
        &[("NS_Hit_Explosion", 3), ("NS_Hit_Shockwave", 3), ("NS_Fire_IncendiaryBlast", 2)],
        false,
    );
    let anime_bench = run_scenario(
        &[("NS_Anime_Aura", 2), ("NS_Anime_MagicCircle", 2), ("NS_Anime_EnergyBeam", 2), ("NS_Anime_DimensionSlash", 2)],
        true,
    );
    let urban_scene_bench = run_scenario(
        &[
            ("NS_Env_Fireflies", 4),
            ("NS_Env_AtmoMotes", 4),
            ("NS_Env_ExhaustSmoke", 3),
            ("NS_Env_TireSmoke", 2),
            ("NS_Hit_Weapon", 2),
            ("NS_Anime_ElectricAura", 1),
        ],
        false,
    );

    // Timeline Scrubbing O(1) Cache latency
    let mut scrub_cache = VfxSimulationCache::new(1.0 / 60.0, 120);
    let mut sbuf = SoaParticleBuffer::with_capacity(2_048);
    let mut srng = FastRng::new(42);
    sbuf.spawn_burst(2_048, Vec3::ZERO, Vec3::ONE, Vec3::Y * 3.0, 3.0, 0.1, &mut srng);
    scrub_cache.bake_from_buffer(sbuf, &forces, 2.0);
    let t_scrub = Instant::now();
    let mut scrubbed_count = 0usize;
    for k in 0..100 {
        scrubbed_count += scrub_cache.sample_at((k as f32 * 0.02) % 2.0).len();
    }
    let scrub_avg_us = (t_scrub.elapsed().as_secs_f64() * 1_000_000.0) / 100.0;
    ctrl.clear_scene_effects();

    report.insert(
        "specialized_scenarios".into(),
        json!({
            "preset_library_total_effects": total_presets,
            "preset_library_load_ms": preset_library_load_ms,
            "editor_timeline_scrub_2048_particles_us": scrub_avg_us,
            "scrub_verified_samples": scrubbed_count,
            "multi_emitter_fire": fire_bench,
            "volumetric_smoke": smoke_bench,
            "explosions_and_debris": explosion_bench,
            "anime_combat_multiphase": anime_bench,
            "urban_gameplay_scene": urban_scene_bench,
        }),
    );

    println!("{}", serde_json::to_string_pretty(&serde_json::Value::Object(report))?);
    Ok(())
}
