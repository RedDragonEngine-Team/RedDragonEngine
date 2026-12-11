//! Repeatable Release-Mode Next-Gen Renderer Benchmark (`engine-cli bench-render`) — Mandate §45, §46, §51.
//!
//! Benchmarks:
//! 1. Render Graph DAG + Dead-Pass Culling + Transient Resource Aliasing
//! 2. WGSL -> SPIR-V Shader Cache (cold vs warm hit)
//! 3. GPU-Driven 10,000-Instance Culling + Indirect Compaction + Hi-Z Pyramid (256x256)
//! 4. Virtual Geometry Meshlet Partitioning & Frustum/Cone Culling
//! 5. Virtual Texturing Page Table Residency & LRU Eviction

use anyhow::{ensure, Result};
use engine_core::mesh::MeshData;
use engine_render::gpu_driven::{GpuDrivenSceneManager, HiZDepthPyramid};
use engine_render::meshlets::{build_meshlets, cluster_screen_error_px, cull_meshlets};
use engine_render::render_graph::{PipelineViewKind, RenderGraph};
use engine_render::shaders::{compile_wgsl_to_spirv, ShaderStage, SCENE_WGSL};
use engine_render::virtual_texture::{VirtualTextureCache, VtPageId};
use glam::{Mat4, Vec3, Vec4};
use serde_json::{json, Value};
use std::path::Path;
use std::time::Instant;

pub fn run_render_benchmarks(out_path: Option<&Path>) -> Result<Value> {
    let t_total = Instant::now();

    // 1. Render Graph DAG & Transient Aliasing
    let t_rg = Instant::now();
    let rg = RenderGraph::for_view_kind(PipelineViewKind::EditorViewport, 1920, 1080);
    let rg_summary = rg
        .compile_and_cull("Swapchain_Final")
        .map_err(|e| anyhow::anyhow!(e))?;
    let render_graph_ms = t_rg.elapsed().as_secs_f64() * 1000.0;

    // 2. Shader SPIR-V Cache Warm Hit
    let _ = compile_wgsl_to_spirv(SCENE_WGSL, "fs_main", ShaderStage::Fragment)?;
    let t_sh = Instant::now();
    for _ in 0..100 {
        let spv = compile_wgsl_to_spirv(SCENE_WGSL, "fs_main", ShaderStage::Fragment)?;
        ensure!(!spv.is_empty());
    }
    let shader_cache_100_hits_ms = t_sh.elapsed().as_secs_f64() * 1000.0;

    // 3. GPU-Driven 10,000-Instance Culling + Indirect + Hi-Z Pyramid
    let mut gpu_mgr = GpuDrivenSceneManager::default();
    for i in 0..10_000u64 {
        let pos = Vec3::new(
            (i % 100) as f32 * 3.0 - 150.0,
            0.0,
            (i / 100) as f32 * 3.0 - 150.0,
        );
        gpu_mgr.upsert_instance(
            i,
            Mat4::from_translation(pos),
            pos,
            1.2,
            (i % 4) as u32,
            (i % 8) as u32,
            1,
        );
    }
    let _ = gpu_mgr.take_dirty_count();
    let planes = [
        Vec4::new(1.0, 0.0, 0.0, 100.0),
        Vec4::new(-1.0, 0.0, 0.0, 100.0),
        Vec4::new(0.0, 1.0, 0.0, 100.0),
        Vec4::new(0.0, -1.0, 0.0, 100.0),
        Vec4::new(0.0, 0.0, 1.0, 100.0),
        Vec4::new(0.0, 0.0, -1.0, 100.0),
    ];
    let t_cull = Instant::now();
    let (cmds, visible) =
        gpu_mgr.cull_and_build_indirect(&planes, Vec3::ZERO, &[36, 128, 512, 1024]);
    let cull_10k_ms = t_cull.elapsed().as_secs_f64() * 1000.0;
    ensure!(
        !visible.is_empty()
            && cmds.iter().map(|c| c.instance_count).sum::<u32>() == visible.len() as u32
    );

    let depth_buf = vec![0.85_f32; 256 * 256];
    let t_hiz = Instant::now();
    let hiz = HiZDepthPyramid::build_from_depth(256, 256, &depth_buf);
    let hiz_build_256_ms = t_hiz.elapsed().as_secs_f64() * 1000.0;
    ensure!(hiz.is_occluded_ndc(0.0, 0.0, 0.95, 16.0));

    // 4. Virtual Geometry Meshlets
    let dense_sphere = MeshData::sphere(2.0, 48, 64);
    let t_mlet = Instant::now();
    let asset = build_meshlets(&dense_sphere, 0, 0.02);
    let vis_meshlets = cull_meshlets(&asset.meshlets, &planes, Vec3::new(0.0, 0.0, 12.0));
    let meshlet_build_and_cull_ms = t_mlet.elapsed().as_secs_f64() * 1000.0;
    let sse_px = cluster_screen_error_px(0.02, 12.0, std::f32::consts::FRAC_PI_3, 1080.0);
    ensure!(!asset.meshlets.is_empty() && !vis_meshlets.is_empty() && sse_px > 0.0);

    // 5. Virtual Texturing Cache (10,000 tile requests under 4 MB budget)
    let mut vt = VirtualTextureCache::new(128, 4);
    let pages: Vec<VtPageId> = (0..10_000u32)
        .map(|i| VtPageId {
            texture_id: i % 8,
            mip: (i % 4) as u8,
            tile_x: (i % 32) as u16,
            tile_y: ((i / 32) % 32) as u16,
        })
        .collect();
    let t_vt = Instant::now();
    let _loaded = vt.request_pages(&pages, 1);
    let vt_10k_requests_ms = t_vt.elapsed().as_secs_f64() * 1000.0;

    let report = json!({
        "build_profile": if cfg!(debug_assertions) { "debug" } else { "release" },
        "render_graph": {
            "compile_ms": render_graph_ms,
            "passes": rg_summary.execution_order,
            "memory_saved_pct": rg_summary.memory_saved_pct,
        },
        "shader_cache": {
            "warm_100_spirv_lookups_ms": shader_cache_100_hits_ms,
        },
        "gpu_driven_10k": {
            "cull_and_compact_ms": cull_10k_ms,
            "visible_instances": visible.len(),
            "indirect_draw_cmds": cmds.len(),
            "hiz_256_build_ms": hiz_build_256_ms,
        },
        "virtual_geometry_meshlets": {
            "source_triangles": dense_sphere.indices.len() / 3,
            "meshlet_count": asset.meshlets.len(),
            "visible_meshlets_after_cone_cull": vis_meshlets.len(),
            "build_and_cull_ms": meshlet_build_and_cull_ms,
        },
        "virtual_texturing": {
            "requests_10k_ms": vt_10k_requests_ms,
            "resident_tiles": vt.resident_tile_count(),
            "page_faults": vt.page_faults,
            "evictions": vt.evictions,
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
