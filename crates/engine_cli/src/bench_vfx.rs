//! Repeatable Release-mode VFX Engine Benchmark Suite (`engine-cli bench-vfx`).
//! Measures 1,000 / 10,000 / 100,000 / 500,000 SoA particles (throughput, RAM, compact GPU pack),
//! VFX Graph -> WGSL -> Vulkan 1.3 SPIR-V compilation, Ribbon + Lightning mesh gen, and Curve LUT64 error.

use anyhow::Result;
use engine_render::niagara::geometry_vfx::{generate_lightning_bolt, RibbonTrail};
use engine_render::niagara::graph::{VfxEdge, VfxGraph, VfxNode, VfxNodeKind, VfxPortType};
use engine_render::niagara::soa_sim::{sample_lut64, FastRng, FloatCurve, SoaParticleBuffer, VfxForceField};
use glam::Vec3;
use serde_json::json;
use std::time::Instant;

pub fn run_vfx_benchmarks() -> Result<()> {
    let mut report = serde_json::Map::new();

    // 1. SoA Particle Scaling: 1_000, 10_000, 100_000, 500_000 particles
    let forces = vec![
        VfxForceField::Gravity(Vec3::new(0.0, -9.81, 0.0)),
        VfxForceField::Wind { velocity: Vec3::new(3.0, 0.0, 1.0), drag: 0.25 },
        VfxForceField::PlaneBounce { plane_y: 0.0, restitution: 0.45, friction: 0.2 },
    ];
    let mut scaling = Vec::new();
    for &count in &[1_000usize, 10_000, 100_000, 500_000] {
        let mut buf = SoaParticleBuffer::with_capacity(count);
        let mut rng = FastRng::new(2026);
        let t_spawn = Instant::now();
        buf.spawn_burst(count, Vec3::new(0.0, 5.0, 0.0), Vec3::splat(2.0), Vec3::new(0.0, 3.0, 0.0), 10.0, 0.15, &mut rng);
        let spawn_ms = t_spawn.elapsed().as_secs_f64() * 1000.0;

        let t_step = Instant::now();
        for _ in 0..10 {
            buf.step(1.0 / 60.0, &forces);
        }
        let step_avg_ms = (t_step.elapsed().as_secs_f64() * 1000.0) / 10.0;

        let mut gpu_packed = Vec::new();
        let t_pack = Instant::now();
        buf.pack_gpu_particles(&mut gpu_packed);
        let pack_ms = t_pack.elapsed().as_secs_f64() * 1000.0;

        scaling.push(json!({
            "particles": count,
            "spawn_ms": spawn_ms,
            "sim_step_avg_ms": step_avg_ms,
            "throughput_m_particles_per_sec": (count as f64 / (step_avg_ms / 1000.0).max(1e-6)) / 1_000_000.0,
            "soa_ram_mb": buf.estimated_ram_bytes() as f64 / (1024.0 * 1024.0),
            "compact_gpu_vram_mb": (gpu_packed.len() * 32) as f64 / (1024.0 * 1024.0),
            "pack_gpu_ms": pack_ms,
        }));
    }
    report.insert("soa_particle_scaling".into(), json!(scaling));

    // 2. VFX Graph -> WGSL -> Vulkan 1.3 SPIR-V Compilation
    let g = VfxGraph {
        name: "BenchVortexSparks".into(),
        nodes: vec![
            VfxNode { id: 1, label: "Gravity".into(), kind: VfxNodeKind::Gravity { accel: [0.0, -9.81, 0.0] }, output_type: VfxPortType::Vec3 },
            VfxNode { id: 2, label: "Drag".into(), kind: VfxNodeKind::Drag { coefficient: 0.25 }, output_type: VfxPortType::Vec3 },
            VfxNode { id: 3, label: "Vortex".into(), kind: VfxNodeKind::Vortex { strength: 5.0, pull: 1.5 }, output_type: VfxPortType::Vec3 },
            VfxNode { id: 4, label: "Bounce".into(), kind: VfxNodeKind::PlaneBounce { plane_y: 0.0, restitution: 0.6 }, output_type: VfxPortType::Vec3 },
            VfxNode { id: 5, label: "Output".into(), kind: VfxNodeKind::OutputUpdate, output_type: VfxPortType::Vec3 },
        ],
        edges: vec![
            VfxEdge { from_node: 1, to_node: 2, port_type: VfxPortType::Vec3 },
            VfxEdge { from_node: 2, to_node: 3, port_type: VfxPortType::Vec3 },
            VfxEdge { from_node: 3, to_node: 4, port_type: VfxPortType::Vec3 },
            VfxEdge { from_node: 4, to_node: 5, port_type: VfxPortType::Vec3 },
        ],
    };
    let t_comp = Instant::now();
    let compiled = g.compile_to_compute_spirv()?;
    let compile_ms = t_comp.elapsed().as_secs_f64() * 1000.0;

    // 3. Ribbon Trail (256 segments) + Procedural Lightning (50 bolts) + Curve LUT64 accuracy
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
            "spirv_compile_ms": compile_ms,
            "spirv_bytes": compiled.spirv_words.len() * 4,
            "ribbon_256_tris": rib_mesh.triangle_count(),
            "ribbon_build_ms": ribbon_ms,
            "lightning_50_bolts_segments": bolt_segs,
            "lightning_50_bolts_ms": bolts_50_ms,
            "curve_lut64_max_error": max_lut_err,
        }),
    );

    println!("{}", serde_json::to_string_pretty(&serde_json::Value::Object(report))?);
    Ok(())
}
