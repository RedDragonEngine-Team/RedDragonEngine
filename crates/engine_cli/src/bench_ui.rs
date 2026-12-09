//! Mandato 13 — Real Retained UI Engine & Virtualized Data Benchmark Runner (`engine-cli bench-ui`).

use anyhow::Result;
use engine_core::camera::Camera;
use engine_core::perf_budget::{analyze_frame_pacing, FramePacingConfig, PresentModePreference};
use engine_core::EngineContext;
use engine_render::vulkan_renderer::VulkanRenderer;
use engine_ui::builder::UiBuilder;
use engine_ui::data_viz::{CellValue, ChartSeries, ColumnWidth, TableColumn, TableRow, VirtualTable};
use engine_ui::genre_widgets::build_high_density_mmo_style_hud;
use engine_ui::layout::{UiDirtyFlags, UiLayoutCache};
use engine_ui::paint::UiPaintCompiler;
use engine_ui::prefab::apply_theme_to_tree;
use engine_ui::style::ThemeTokens;
use engine_ui::{UiColor, UiRect};
use serde_json::{json, Value};
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Window, WindowId};

/// Converts `UiPaintCompiler`'s retained GPU batches into `egui::ClippedPrimitive` meshes
/// slicing ONLY the tight `[min_v..=max_v]` vertex range referenced by each batch (zero 5x vertex duplication!).
fn paint_batches_to_clipped_primitives(paint: &UiPaintCompiler) -> Vec<egui::ClippedPrimitive> {
    let mut out = Vec::with_capacity(paint.batches.len());
    for batch in &paint.batches {
        let start = batch.index_offset as usize;
        let end = (start + batch.index_count as usize).min(paint.indices.len());
        if start >= end {
            continue;
        }
        let idx_slice = &paint.indices[start..end];
        let mut min_v = u32::MAX;
        let mut max_v = 0u32;
        for &ix in idx_slice {
            min_v = min_v.min(ix);
            max_v = max_v.max(ix);
        }
        if min_v > max_v || (max_v as usize) >= paint.vertices.len() {
            continue;
        }
        let mut mesh = egui::epaint::Mesh::default();
        mesh.texture_id = egui::TextureId::default();
        mesh.vertices = paint.vertices[min_v as usize..=max_v as usize]
            .iter()
            .map(|v| egui::epaint::Vertex {
                pos: egui::pos2(v.pos[0], v.pos[1]),
                uv: egui::pos2(v.uv[0], v.uv[1]),
                color: egui::Color32::from_rgba_unmultiplied(v.color[0], v.color[1], v.color[2], v.color[3]),
            })
            .collect();
        mesh.indices = idx_slice.iter().map(|&ix| ix - min_v).collect();
        let clip = egui::Rect::from_min_size(
            egui::pos2(batch.clip_rect.x, batch.clip_rect.y),
            egui::vec2(batch.clip_rect.width, batch.clip_rect.height),
        );
        out.push(egui::ClippedPrimitive {
            clip_rect: clip,
            primitive: egui::epaint::Primitive::Mesh(mesh),
        });
    }
    out
}

struct HiddenVulkanUiBench {
    results: Vec<Value>,
    gpu_name: String,
    window: Option<Arc<Window>>,
}

impl ApplicationHandler for HiddenVulkanUiBench {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        let attrs = Window::default_attributes()
            .with_title("RedDragonEngine Vulkan UI Benchmark (Hidden)")
            .with_inner_size(LogicalSize::new(1280.0, 720.0))
            .with_visible(false);
        let win = Arc::new(event_loop.create_window(attrs).expect("create hidden bench window"));
        let sz = win.inner_size();
        self.window = Some(win.clone());

        let pacing = FramePacingConfig {
            vsync: false,
            present_mode: PresentModePreference::Auto,
            fps_cap: 0,
            low_latency: false,
            background_throttling: false,
            background_fps_cap: 0,
            frames_in_flight: 2,
        };
        let mut renderer = VulkanRenderer::new_with_pacing(win.as_ref(), sz.width.max(1), sz.height.max(1), pacing)
            .expect("VulkanRenderer init for bench-ui");
        self.gpu_name = renderer.gpu_name.clone();

        // Register a 2x2 solid white UI texture on TextureId::default() so vkCmdDrawIndexed actually runs!
        let mut tex_delta = egui::TexturesDelta::default();
        tex_delta.set.push((
            egui::TextureId::default(),
            egui::epaint::ImageDelta::full(
                egui::ImageData::Color(Arc::new(egui::ColorImage::new([2, 2], egui::Color32::WHITE))),
                egui::TextureOptions::LINEAR,
            ),
        ));
        let _ = renderer.update_egui_textures(&tex_delta);

        let ctx = EngineContext::new();
        ctx.logger.set_stdout(false);
        let camera = Camera::default();
        let vp = UiRect { x: 0.0, y: 0.0, width: 1280.0, height: 720.0 };

        let cases: Vec<(&str, engine_ui::UiTree)> = vec![
            ("vulkan_ui_high_density_mmo_hud", build_high_density_mmo_style_hud()),
            ("vulkan_ui_1000_widgets", {
                let mut b = UiBuilder::new();
                b.hud_layer("R", |ui| {
                    for i in 0..1_000usize {
                        ui.progress_bar(format!("W_{i}"), (i % 100) as f32, 100.0, UiColor::ACCENT, UiRect { x: (i % 50) as f32 * 24.0, y: (i / 50) as f32 * 18.0, width: 20.0, height: 14.0 });
                    }
                });
                b.build()
            }),
            ("vulkan_ui_10000_widgets", {
                let mut b = UiBuilder::new();
                b.hud_layer("R", |ui| {
                    for i in 0..10_000usize {
                        ui.progress_bar(format!("W_{i}"), (i % 100) as f32, 100.0, UiColor::ACCENT, UiRect { x: (i % 100) as f32 * 12.0, y: (i / 100) as f32 * 7.0, width: 10.0, height: 6.0 });
                    }
                });
                b.build()
            }),
        ];

        for (name, tree) in cases {
            let mut cache = UiLayoutCache::default();
            let mut paint = UiPaintCompiler::new();
            let cmds = cache.get_or_build(&tree, vp.width, vp.height);
            let pstats = paint.compile(cmds, vp, 1);
            let prims = paint_batches_to_clipped_primitives(&paint);

            let warmup = 10usize;
            let measure = 60usize;
            let mut ftimes = Vec::with_capacity(measure);
            let mut gpu_ms = Vec::with_capacity(measure);
            let mut wall_start = Instant::now();

            for f in 0..(warmup + measure) {
                if f == warmup { wall_start = Instant::now(); }
                ctx.profiler.begin_frame();
                let _ = renderer.render_frame(&ctx, &camera, None, None, &prims, 1.0, 1.0 / 60.0);
                let fm = ctx.profiler.end_frame();
                if f >= warmup {
                    ftimes.push(fm.total_frame_ms as f32);
                    gpu_ms.push(fm.gpu_frame_ms);
                }
            }
            let wall_s = wall_start.elapsed().as_secs_f64().max(1e-6);
            let avg_fps = measure as f64 / wall_s;
            let pacing_rep = analyze_frame_pacing(&ftimes);
            let avg_gpu_ms = gpu_ms.iter().sum::<f64>() / gpu_ms.len().max(1) as f64;

            self.results.push(json!({
                "scenario": name,
                "widgets": tree.widgets.len(),
                "vulkan_ui_draw_calls": prims.len(),
                "vertices": pstats.vertex_count,
                "indices": pstats.index_count,
                "avg_fps": avg_fps,
                "p50_ms": pacing_rep.p50_ms,
                "p95_ms": pacing_rep.p95_ms,
                "p99_ms": pacing_rep.p99_ms,
                "avg_gpu_ms": avg_gpu_ms,
            }));
        }
        event_loop.exit();
    }

    fn window_event(&mut self, _el: &ActiveEventLoop, _id: WindowId, _ev: WindowEvent) {}
}

pub fn run_ui_benchmarks(out_path: Option<&Path>) -> Result<()> {
    let vp = UiRect { x: 0.0, y: 0.0, width: 1920.0, height: 1080.0 };
    let mut widget_scaling = Vec::new();

    for &count in &[100usize, 1_000, 5_000, 10_000] {
        let mut b = UiBuilder::new();
        let mut ids = Vec::with_capacity(count);
        b.hud_layer("BenchRoot", |ui| {
            let cols = 100usize;
            for i in 0..count {
                let x = (i % cols) as f32 * 18.0;
                let y = (i / cols) as f32 * 10.0;
                let id = ui.progress_bar(
                    format!("W_{}", i),
                    (i % 100) as f32,
                    100.0,
                    UiColor::ACCENT,
                    UiRect { x, y, width: 16.0, height: 8.0 },
                );
                ids.push(id);
            }
        });
        let mut tree = b.build();
        let mut cache = UiLayoutCache::default();
        let mut paint = UiPaintCompiler::new();

        // 1. Initial full layout build
        let t0 = Instant::now();
        let _ = cache.get_or_build(&tree, vp.width, vp.height);
        let initial_layout_ms = t0.elapsed().as_secs_f64() * 1000.0;

        // 2. Static frame cache hit (average over 100 frames, black_box guarded against DCE!)
        let t1 = Instant::now();
        for _ in 0..100 {
            let cmds = std::hint::black_box(cache.get_or_build(std::hint::black_box(&tree), vp.width, vp.height));
            std::hint::black_box(cmds.len());
        }
        let static_cache_hit_us = (t1.elapsed().as_secs_f64() * 1_000_000.0) / 100.0;

        // 3. 1% dirty compositing-only partial patch
        let n1 = (count / 100).max(1);
        for &id in &ids[..n1] {
            cache.invalidate_widget(id, UiDirtyFlags::DATA);
        }
        let t2 = Instant::now();
        let _ = cache.get_or_build(&tree, vp.width, vp.height);
        let dirty_1pct_patch_ms = t2.elapsed().as_secs_f64() * 1000.0;

        // 4. 10% dirty compositing-only partial patch
        let n10 = (count / 10).max(1);
        for &id in &ids[..n10] {
            cache.invalidate_widget(id, UiDirtyFlags::DATA);
        }
        let t3 = Instant::now();
        let _ = cache.get_or_build(&tree, vp.width, vp.height);
        let dirty_10pct_patch_ms = t3.elapsed().as_secs_f64() * 1000.0;

        // 5. Runtime Theme Switch (without rebuilding widget tree!)
        let anime = ThemeTokens::anime_vibrant();
        let t4 = Instant::now();
        apply_theme_to_tree(&mut tree, &anime);
        let theme_switch_ms = t4.elapsed().as_secs_f64() * 1000.0;

        // 6. Paint compiler batching (cold compile + static cache hit)
        let cmds = cache.get_or_build(&tree, vp.width, vp.height);
        let t5 = Instant::now();
        let pstats = paint.compile(cmds, vp, 1);
        let paint_compile_ms = t5.elapsed().as_secs_f64() * 1000.0;

        let t6 = Instant::now();
        for _ in 0..100 {
            let st = std::hint::black_box(paint.compile(std::hint::black_box(cmds), vp, 1));
            std::hint::black_box(st.draw_calls);
        }
        let paint_static_hit_us = (t6.elapsed().as_secs_f64() * 1_000_000.0) / 100.0;

        widget_scaling.push(json!({
            "widget_count": count,
            "initial_layout_ms": initial_layout_ms,
            "static_cache_hit_us": static_cache_hit_us,
            "dirty_1pct_patch_ms": dirty_1pct_patch_ms,
            "dirty_10pct_patch_ms": dirty_10pct_patch_ms,
            "theme_switch_ms": theme_switch_ms,
            "paint_compile_ms": paint_compile_ms,
            "paint_static_hit_us": paint_static_hit_us,
            "draw_calls": pstats.draw_calls,
            "batch_merges": pstats.batch_merges,
            "vertex_count": pstats.vertex_count,
            "upload_bytes": pstats.upload_bytes,
        }));
    }

    // Virtualized Table: 100k & 1,000,000 logical rows
    let mut virtual_tables = Vec::new();
    for &rows in &[100_000usize, 1_000_000] {
        let cols = vec![TableColumn {
            id: "id".into(),
            title: "ID".into(),
            width: ColumnWidth::Fixed(100.0),
            min_width: 40.0,
            max_width: 200.0,
            sortable: false,
            resizable: false,
        }];
        let mut table = VirtualTable::new(cols, 24.0);
        table.rows = (0..rows as u64)
            .map(|i| TableRow { id: i, cells: vec![CellValue::Number(i as f64)] })
            .collect();
        // Prime index once
        let _ = table.visible_rows(0.0, 600.0, 2);

        let t0 = Instant::now();
        let mut vis_len = 0usize;
        for step in 0..100 {
            let scroll_y = std::hint::black_box((step as f32) * 12000.0);
            let rows_slice = std::hint::black_box(table.visible_rows(scroll_y, 600.0, 2));
            vis_len = rows_slice.len();
        }
        let scroll_query_us = (t0.elapsed().as_secs_f64() * 1_000_000.0) / 100.0;

        // Also measure full row materialization into UiTree + draw list (distinguishing query vs render prep!)
        let tm = Instant::now();
        let vis_rows = table.visible_rows(24000.0, 600.0, 2);
        let mut row_builder = UiBuilder::new();
        row_builder.hud_layer("VirtRows", |ui| {
            for (idx, row) in &vis_rows {
                ui.text(format!("R_{}", row.id), format!("Row {}", row.id), 14.0, UiColor::WHITE, UiRect { x: 0.0, y: (*idx as f32) * 24.0, width: 320.0, height: 22.0 });
            }
        });
        let row_tree = row_builder.build();
        let row_cmds = std::hint::black_box(row_tree.build_draw_list(1920.0, 1080.0));
        let materialize_and_layout_us = tm.elapsed().as_secs_f64() * 1_000_000.0;

        virtual_tables.push(json!({
            "logical_rows": rows,
            "visible_rows_materialized": vis_len,
            "scroll_query_us": scroll_query_us,
            "materialize_and_layout_us": materialize_and_layout_us,
            "materialized_draw_commands": row_cmds.len(),
        }));
    }

    // 100k Chart Downsampling
    let mut series = ChartSeries::new("FrameTime", UiColor::ACCENT, 100_000);
    for i in 0..100_000 {
        series.push(4.0 + ((i as f32) * 0.01).sin() * 2.5);
    }
    let tc = Instant::now();
    let pts = series.downsample(512);
    let chart_100k_downsample_us = tc.elapsed().as_secs_f64() * 1_000_000.0;

    // REAL Live Vulkan 1.3 GPU UI Benchmark (hidden window, zero desktop disturbance!)
    let mut vk_bench = HiddenVulkanUiBench { results: Vec::new(), gpu_name: String::new(), window: None };
    if let Ok(event_loop) = EventLoop::new() {
        event_loop.set_control_flow(ControlFlow::Poll);
        let _ = event_loop.run_app(&mut vk_bench);
    }

    let report = json!({
        "mandate": "Mandato 13B — Advanced UI Toolkit & Real Vulkan GPU UI Benchmark",
        "gpu_name": vk_bench.gpu_name,
        "viewport": [vp.width, vp.height],
        "widget_scaling": widget_scaling,
        "virtual_tables": virtual_tables,
        "chart_100k_downsample_us": chart_100k_downsample_us,
        "chart_100k_output_points": pts.len(),
        "real_vulkan_ui_gpu": vk_bench.results,
    });

    let json_str = serde_json::to_string_pretty(&report)?;
    if let Some(p) = out_path {
        if let Some(parent) = p.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        std::fs::write(p, &json_str)?;
        println!("Saved Mandato 13 UI benchmark report to {}", p.display());
    } else {
        println!("{}", json_str);
    }
    Ok(())
}
