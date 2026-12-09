//! Mandato 13 — Real Retained UI Engine & Virtualized Data Benchmark Runner (`engine-cli bench-ui`).

use anyhow::Result;
use engine_ui::builder::UiBuilder;
use engine_ui::data_viz::{CellValue, ChartSeries, ColumnWidth, TableColumn, TableRow, VirtualTable};
use engine_ui::layout::{UiDirtyFlags, UiLayoutCache};
use engine_ui::paint::UiPaintCompiler;
use engine_ui::prefab::apply_theme_to_tree;
use engine_ui::style::ThemeTokens;
use engine_ui::{UiColor, UiRect};
use serde_json::json;
use std::path::Path;
use std::time::Instant;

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

        // 2. Static frame cache hit (average over 100 frames)
        let t1 = Instant::now();
        for _ in 0..100 {
            let _ = cache.get_or_build(&tree, vp.width, vp.height);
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
            let _ = paint.compile(cmds, vp, 1);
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
            let scroll_y = (step as f32) * 12000.0;
            vis_len = table.visible_rows(scroll_y, 600.0, 2).len();
        }
        let scroll_query_us = (t0.elapsed().as_secs_f64() * 1_000_000.0) / 100.0;
        virtual_tables.push(json!({
            "logical_rows": rows,
            "visible_rows_materialized": vis_len,
            "scroll_query_us": scroll_query_us,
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

    let report = json!({
        "mandate": "Mandato 13 — Next-Gen Retained UI Engine",
        "viewport": [vp.width, vp.height],
        "widget_scaling": widget_scaling,
        "virtual_tables": virtual_tables,
        "chart_100k_downsample_us": chart_100k_downsample_us,
        "chart_100k_output_points": pts.len(),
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
