//! Mandato 13 — Real Retained UI Engine & Virtualized Data Benchmark Runner (`engine-cli bench-ui`).

use anyhow::Result;
use engine_core::camera::Camera;
use engine_core::perf_budget::{analyze_frame_pacing, FramePacingConfig, PresentModePreference};
use engine_core::profiler::UiGeometryUpload;
use engine_core::EngineContext;
use engine_render::vulkan_renderer::VulkanRenderer;
use engine_ui::builder::UiBuilder;
use engine_ui::data_viz::{
    CellValue, ChartSeries, ColumnWidth, TableColumn, TableRow, VirtualTable,
};
use engine_ui::genre_widgets::build_high_density_mmo_style_hud;
use engine_ui::layout::{UiDirtyFlags, UiLayoutCache};
use engine_ui::paint::UiPaintCompiler;
use engine_ui::prefab::apply_theme_to_tree;
use engine_ui::style::ThemeTokens;
use engine_ui::{UiColor, UiRect, WidgetKind};
use serde_json::{json, Value};
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Window, WindowId};

fn changed_bytes<T: bytemuck::Pod>(before: &[T], after: &[T]) -> usize {
    let before: &[u8] = bytemuck::cast_slice(before);
    let after: &[u8] = bytemuck::cast_slice(after);
    before
        .iter()
        .zip(after)
        .filter(|(left, right)| left != right)
        .count()
        + before.len().abs_diff(after.len())
}

struct HiddenVulkanUiBench {
    results: Vec<Value>,
    gpu_name: String,
    framebuffer_size: [u32; 2],
    window: Option<Arc<Window>>,
    error: Option<anyhow::Error>,
}

impl ApplicationHandler for HiddenVulkanUiBench {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        let attrs = Window::default_attributes()
            .with_title("RedDragonEngine Vulkan UI Benchmark (Hidden)")
            .with_inner_size(LogicalSize::new(1280.0, 720.0))
            .with_visible(false);
        let win = Arc::new(
            event_loop
                .create_window(attrs)
                .expect("create hidden bench window"),
        );
        let sz = win.inner_size();
        self.framebuffer_size = [sz.width, sz.height];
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
        let mut renderer = VulkanRenderer::new_with_pacing(
            win.as_ref(),
            sz.width.max(1),
            sz.height.max(1),
            pacing,
        )
        .expect("VulkanRenderer init for bench-ui");
        self.gpu_name = renderer.gpu_name.clone();

        // The synthetic paint compiler emits placeholder glyph quads. Bind their slot and
        // any synthetic image slots to the same white test texture as the solid slot.
        let mut tex_delta = egui::TexturesDelta::default();
        tex_delta.set.push((
            egui::TextureId::default(),
            egui::epaint::ImageDelta::full(
                egui::ImageData::Color(Arc::new(egui::ColorImage::new(
                    [2, 2],
                    egui::Color32::WHITE,
                ))),
                egui::TextureOptions::LINEAR,
            ),
        ));
        if let Err(error) = renderer.update_egui_textures(&tex_delta) {
            self.error = Some(error.context("Registering the hidden UI benchmark texture"));
            event_loop.exit();
            return;
        }

        let ctx = EngineContext::new();
        ctx.logger.set_stdout(false);
        let camera = Camera::default();
        let vp = UiRect {
            x: 0.0,
            y: 0.0,
            width: 1280.0,
            height: 720.0,
        };

        let cases: Vec<(&str, engine_ui::UiTree)> = vec![
            (
                "vulkan_ui_high_density_mmo_hud",
                build_high_density_mmo_style_hud(),
            ),
            ("vulkan_ui_1000_widgets", {
                let mut b = UiBuilder::new();
                b.hud_layer("R", |ui| {
                    for i in 0..1_000usize {
                        ui.progress_bar(
                            format!("W_{i}"),
                            (i % 100) as f32,
                            100.0,
                            UiColor::ACCENT,
                            UiRect {
                                x: (i % 50) as f32 * 24.0,
                                y: (i / 50) as f32 * 18.0,
                                width: 20.0,
                                height: 14.0,
                            },
                        );
                    }
                });
                b.build()
            }),
            ("vulkan_ui_10000_widgets", {
                let mut b = UiBuilder::new();
                b.hud_layer("R", |ui| {
                    for i in 0..10_000usize {
                        ui.progress_bar(
                            format!("W_{i}"),
                            (i % 100) as f32,
                            100.0,
                            UiColor::ACCENT,
                            UiRect {
                                x: (i % 100) as f32 * 12.0,
                                y: (i / 100) as f32 * 7.0,
                                width: 10.0,
                                height: 6.0,
                            },
                        );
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
            let mut bindings: Vec<_> = paint
                .batches()
                .iter()
                .map(|batch| (batch.texture_id, egui::TextureId::default()))
                .collect();
            bindings.sort_unstable_by_key(|binding| binding.0);
            bindings.dedup();
            let patch_percentages: &[usize] = if name == "vulkan_ui_10000_widgets" {
                &[0, 1, 10, 100]
            } else {
                &[0]
            };
            for &patch_percent in patch_percentages {
                let mut variant = UiPaintCompiler::new();
                let mut variant_compile_us = 0;
                let mut changed_widgets = 0;
                if patch_percent > 0 {
                    let mut modified = cmds.to_vec();
                    for command in modified
                        .iter_mut()
                        .filter(|command| matches!(command.kind, WidgetKind::ProgressBar { .. }))
                        .take(10_000 * patch_percent / 100)
                    {
                        // Change the visible bar background without changing topology or clipping.
                        command.style.background = UiColor::WHITE;
                        changed_widgets += 1;
                    }
                    variant_compile_us = variant.compile(&modified, vp, 1).paint_us;
                }
                let alternate = if patch_percent > 0 { &variant } else { &paint };
                let vertex_bytes_changed = changed_bytes(paint.vertices(), alternate.vertices());
                let index_bytes_changed = changed_bytes(paint.indices(), alternate.indices());
                let warmup = 10usize;
                let measure = 60usize;
                let repetitions = 10usize;
                let mut run_fps = Vec::with_capacity(repetitions);
                let mut frame_times = Vec::with_capacity(measure * repetitions);
                let mut gpu_time_ms = 0.0;
                let mut ui_gpu_time_ms = 0.0;
                let mut upload_cpu_ms = 0.0;
                let mut totals = UiGeometryUpload::default();
                let mut max_vertex_bytes = 0;
                let mut max_index_bytes = 0;

                for _ in 0..repetitions {
                    let mut wall_start = Instant::now();
                    for frame in 0..(warmup + measure) {
                        if frame == warmup {
                            wall_start = Instant::now();
                        }
                        // Two frames at a time make each frame-in-flight slot see both revisions.
                        let input = if (frame / 2) % 2 == 0 {
                            &paint
                        } else {
                            alternate
                        };
                        ctx.profiler.begin_frame();
                        if let Err(error) = renderer.render_frame_with_paint(
                            &ctx,
                            &camera,
                            input,
                            &bindings,
                            1.0,
                            1.0 / 60.0,
                        ) {
                            self.error = Some(error.context(format!(
                                "Rendering {name}, {patch_percent}% patched widgets"
                            )));
                            event_loop.exit();
                            return;
                        }
                        let metrics = ctx.profiler.end_frame();
                        if frame >= warmup {
                            frame_times.push(metrics.total_frame_ms as f32);
                            gpu_time_ms += metrics.gpu_frame_ms;
                            ui_gpu_time_ms += metrics.ui_gpu_ms;
                            upload_cpu_ms += metrics
                                .scopes
                                .iter()
                                .filter(|scope| scope.name == "vulkan.ui_geometry_upload")
                                .map(|scope| scope.duration_ms)
                                .sum::<f64>();
                            let upload = metrics.ui_geometry_upload;
                            totals.vertex_bytes += upload.vertex_bytes;
                            totals.index_bytes += upload.index_bytes;
                            totals.bytes_avoided += upload.bytes_avoided;
                            totals.copies += upload.copies;
                            totals.allocations += upload.allocations;
                            max_vertex_bytes = max_vertex_bytes.max(upload.vertex_bytes);
                            max_index_bytes = max_index_bytes.max(upload.index_bytes);
                        }
                    }
                    run_fps.push(measure as f64 / wall_start.elapsed().as_secs_f64().max(1e-6));
                }
                let mean_fps = run_fps.iter().sum::<f64>() / repetitions as f64;
                let stddev_fps = (run_fps
                    .iter()
                    .map(|&fps| (fps - mean_fps).powi(2))
                    .sum::<f64>()
                    / repetitions as f64)
                    .sqrt();
                let pacing_report = analyze_frame_pacing(&frame_times);
                let sample_count = frame_times.len() as f64;
                if patch_percent == 0
                    && (totals.vertex_bytes != 0
                        || totals.index_bytes != 0
                        || totals.allocations != 0)
                {
                    self.error = Some(anyhow::anyhow!(
                        "Static geometry in {name} was uploaded after warmup"
                    ));
                    event_loop.exit();
                    return;
                }

                self.results.push(json!({
                    "scenario": name,
                    "widgets": tree.widgets.len(),
                    "patched_widget_percent": patch_percent,
                    "patched_widgets": changed_widgets,
                    "variant_paint_compile_us": variant_compile_us,
                    "repetitions": repetitions,
                    "warmup_frames_per_repetition": warmup,
                    "measured_frames_per_repetition": measure,
                    "frame_pacing": pacing_report,
                    "frame_times_ms": frame_times,
                    "vulkan_ui_draw_batches": paint.batches().len(),
                    "vertices": pstats.vertex_count,
                    "indices": pstats.index_count,
                    "avg_fps": mean_fps,
                    "stddev_fps": stddev_fps,
                    "run_fps": run_fps,
                    "avg_gpu_ms": gpu_time_ms / sample_count,
                    "avg_ui_gpu_ms": ui_gpu_time_ms / sample_count,
                    "avg_upload_cpu_ms": upload_cpu_ms / sample_count,
                    "changed_vertex_bytes_between_versions": vertex_bytes_changed,
                    "changed_index_bytes_between_versions": index_bytes_changed,
                    "full_upload_vertex_bytes_per_frame": std::mem::size_of_val(paint.vertices()),
                    "full_upload_index_bytes_per_frame": std::mem::size_of_val(paint.indices()),
                    "max_vertex_bytes_uploaded_per_frame": max_vertex_bytes,
                    "max_index_bytes_uploaded_per_frame": max_index_bytes,
                    "geometry_upload_totals": totals,
                }));
            }
        }
        event_loop.exit();
    }

    fn window_event(&mut self, _el: &ActiveEventLoop, _id: WindowId, _ev: WindowEvent) {}
}

pub fn run_ui_benchmarks(out_path: Option<&Path>) -> Result<()> {
    let vp = UiRect {
        x: 0.0,
        y: 0.0,
        width: 1920.0,
        height: 1080.0,
    };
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
                    UiRect {
                        x,
                        y,
                        width: 16.0,
                        height: 8.0,
                    },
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
            let cmds = std::hint::black_box(cache.get_or_build(
                std::hint::black_box(&tree),
                vp.width,
                vp.height,
            ));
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
        cache.invalidate(UiDirtyFlags::STYLE);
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
            "compiled_geometry_bytes": pstats.upload_bytes,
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
            .map(|i| TableRow {
                id: i,
                cells: vec![CellValue::Number(i as f64)],
            })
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
                ui.text(
                    format!("R_{}", row.id),
                    format!("Row {}", row.id),
                    14.0,
                    UiColor::WHITE,
                    UiRect {
                        x: 0.0,
                        y: (*idx as f32) * 24.0,
                        width: 320.0,
                        height: 22.0,
                    },
                );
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
    let mut vk_bench = HiddenVulkanUiBench {
        results: Vec::new(),
        gpu_name: String::new(),
        framebuffer_size: [0; 2],
        window: None,
        error: None,
    };
    let event_loop = EventLoop::new()?;
    event_loop.set_control_flow(ControlFlow::Poll);
    event_loop.run_app(&mut vk_bench)?;
    if let Some(error) = vk_bench.error {
        return Err(error);
    }

    // Engine-Wide Lifecycle & Scalability Checks (Mandato 14B §15 & §23):
    // 1. 500-cycle Scene Switch Memory Lifecycle + Shared Asset Deduplication
    let ctx_life = EngineContext::new();
    ctx_life.logger.set_stdout(false);
    let _ =
        ctx_life.register_mesh_shared("pinned_core", engine_core::mesh::MeshData::cube(1.0), true);
    let base_ram = ctx_life.memory_inspector_snapshot(5).used_ram_bytes;
    let t_sw = Instant::now();
    for cycle in 0..500u32 {
        let m = engine_core::mesh::MeshData::plane(2.0 + cycle as f32 * 0.01, 2.0, 2);
        let _ = ctx_life.insert_mesh(format!("sc_{cycle}"), m);
        let _ = ctx_life.clear_scene_and_release_assets();
    }
    let scene_switch_500_ms = t_sw.elapsed().as_secs_f64() * 1000.0;
    let life_snap = ctx_life.memory_inspector_snapshot(5);

    // 2. Shared Asset Deduplication (100 identical aliases -> 1 resident mesh)
    let dedup_mesh = engine_core::mesh::MeshData::sphere(1.0, 16, 24);
    for i in 0..100u32 {
        let _ = ctx_life.insert_mesh(format!("shared_char_mesh_{i}"), dedup_mesh.clone());
    }
    let dedup_snap = ctx_life.memory_inspector_snapshot(5);

    // 3. 100,000 Static Entities ECS Spawn + Index Prepare
    let t_ecs = Instant::now();
    {
        let mut w = ctx_life.world.write();
        let batch: Vec<_> = (0..100_000u32)
            .map(|i| engine_core::world::Entity::new(format!("E_{i}")))
            .collect();
        w.spawn_batch(batch);
        w.prepare_indexes();
    }
    let ecs_100k_spawn_and_index_ms = t_ecs.elapsed().as_secs_f64() * 1000.0;

    let report = json!({
        "mandate": "Mandato 14C — Hidden Vulkan UI geometry benchmark",
        "window_visible": false,
        "gpu_viewport": [1280, 720],
        "gpu_framebuffer_size": vk_bench.framebuffer_size,
        "frames_in_flight": 2,
        "gpu_name": vk_bench.gpu_name,
        "viewport": [vp.width, vp.height],
        "widget_scaling": widget_scaling,
        "virtual_tables": virtual_tables,
        "chart_100k_downsample_us": chart_100k_downsample_us,
        "chart_100k_output_points": pts.len(),
        "real_vulkan_ui_gpu": vk_bench.results,
        "engine_wide_lifecycle": {
            "scope": "AssetRegistry mesh microbenchmark and ECS spawn/index preparation",
            "scene_switch_500_cycles_ms": scene_switch_500_ms,
            "baseline_ram_bytes": base_ram,
            "final_ram_bytes": life_snap.used_ram_bytes,
            "accounted_ram_growth_bytes": life_snap.used_ram_bytes.saturating_sub(base_ram),
            "peak_ram_bytes": life_snap.peak_ram_bytes,
            "total_evictions": life_snap.evictions,
            "dedup_100_aliases_resident_meshes": dedup_snap.mesh_count,
            "dedup_saved_bytes": dedup_snap.estimated_dedup_saved_bytes,
            "ecs_100k_spawn_and_index_ms": ecs_100k_spawn_and_index_ms,
        }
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
