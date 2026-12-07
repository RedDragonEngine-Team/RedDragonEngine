//! Repeatable Release-mode UI Framework Benchmark Suite (`engine-cli bench-ui`).
//! Measures 0 / 100 / 1,000 / 10,000 widgets, layout cache hit speedup, hit-testing,
//! event dispatch, 100k-row virtualized table, 100k-sample downsampled chart, animations, and themes.

use anyhow::Result;
use engine_ui::animation::{AnimProperty, Easing, UiAnimator, UiTween};
use engine_ui::data_viz::{CellValue, ChartSeries, ColumnWidth, TableColumn, TableRow, VirtualTable};
use engine_ui::interaction::{dispatch_event, hit_test, PointerButton, UiEvent, UiEventKind};
use engine_ui::layout::{UiDirtyFlags, UiLayoutCache};
use engine_ui::prefab::{apply_theme_to_tree, gallery_presets, UiPrefab};
use engine_ui::style::ThemeTokens;
use engine_ui::{UiColor, UiRect, UiTree, Widget, WidgetKind};
use serde_json::json;
use std::time::Instant;

pub fn run_ui_benchmarks() -> Result<()> {
    let mut report = serde_json::Map::new();

    // 1. Widget Tree Scaling: 0, 100, 1_000, 10_000 widgets (uncached vs UiLayoutCache hit + hit-testing)
    let mut scaling = Vec::new();
    for &count in &[0usize, 100, 1_000, 10_000] {
        let mut tree = UiTree::new();
        let root = tree.add_root(Widget::new(
            "BenchRoot",
            WidgetKind::Canvas,
            UiRect { x: 0.0, y: 0.0, width: 1920.0, height: 1080.0 },
        ));
        let mut last_id = root;
        for i in 0..count {
            let x = (i % 40) as f32 * 44.0;
            let y = (i / 40) as f32 * 26.0;
            let mut w = Widget::new(
                format!("W_{}", i),
                WidgetKind::Button { label: format!("Btn {}", i), on_click_hook: "ui.click".into() },
                UiRect { x, y, width: 40.0, height: 22.0 },
            );
            // Hide 50% of widgets in 10k test to verify invisible-branch culling
            if count == 10_000 && i % 2 == 1 {
                w.visible = false;
            }
            last_id = tree.add_child(root, w);
        }

        let mut cache = UiLayoutCache::default();
        let t_cold = Instant::now();
        let draw_len = cache.get_or_build(&tree, 1920.0, 1080.0).len();
        let uncached_ms = t_cold.elapsed().as_secs_f64() * 1000.0;

        let t_hot = Instant::now();
        for _ in 0..1000 {
            let _ = cache.get_or_build(&tree, 1920.0, 1080.0);
        }
        let cached_avg_us = (t_hot.elapsed().as_secs_f64() * 1_000_000.0) / 1000.0;

        let dl = cache.get_or_build(&tree, 1920.0, 1080.0).to_vec();
        let t_hit = Instant::now();
        for _ in 0..100 {
            let _ = hit_test(&dl, 20.0, 12.0);
        }
        let hit_avg_us = (t_hit.elapsed().as_secs_f64() * 1_000_000.0) / 100.0;

        let t_ev = Instant::now();
        let mut ev = UiEvent::new(last_id, UiEventKind::Click { button: PointerButton::Primary });
        dispatch_event(&tree, &mut ev, |_, _| {});
        let dispatch_ms = t_ev.elapsed().as_secs_f64() * 1000.0;

        // Theme switch timing
        let t_theme = Instant::now();
        apply_theme_to_tree(&mut tree, &ThemeTokens::high_contrast());
        cache.invalidate(UiDirtyFlags::STYLE);
        let theme_switch_ms = t_theme.elapsed().as_secs_f64() * 1000.0;

        scaling.push(json!({
            "widgets": count,
            "draw_commands": draw_len,
            "uncached_layout_ms": uncached_ms,
            "cached_layout_us": cached_avg_us,
            "cache_speedup_x": (uncached_ms * 1000.0) / cached_avg_us.max(0.001),
            "hit_test_avg_us": hit_avg_us,
            "event_dispatch_ms": dispatch_ms,
            "theme_switch_ms": theme_switch_ms,
        }));
    }
    report.insert("widget_scaling".into(), json!(scaling));

    // 2. Virtualized Data Table: 100,000 rows (windowed O(visible) query + filter)
    let mut tbl = VirtualTable::new(
        vec![
            TableColumn { id: "id".into(), title: "ID".into(), width: ColumnWidth::Fixed(64.0), min_width: 40.0, max_width: 120.0, sortable: true, resizable: true },
            TableColumn { id: "name".into(), title: "Actor".into(), width: ColumnWidth::Proportional(1.0), min_width: 100.0, max_width: 400.0, sortable: true, resizable: true },
        ],
        24.0,
    );
    let t_pop = Instant::now();
    for i in 0..100_000u64 {
        tbl.push_row(TableRow {
            id: i,
            cells: vec![CellValue::Number(i as f64), CellValue::Text(format!("SM_Prop_{}", i))],
        });
    }
    let populate_ms = t_pop.elapsed().as_secs_f64() * 1000.0;
    let _ = tbl.total_filtered_rows(); // warm index

    let t_scroll = Instant::now();
    let mut vis_count = 0usize;
    for step in 0..100 {
        vis_count = tbl.visible_rows(step as f32 * 480.0, 600.0, 2).len();
    }
    let scroll_frame_us = (t_scroll.elapsed().as_secs_f64() * 1_000_000.0) / 100.0;
    report.insert(
        "virtual_table_100k".into(),
        json!({
            "total_rows": 100_000,
            "visible_rows_materialized": vis_count,
            "populate_100k_ms": populate_ms,
            "scroll_query_avg_us": scroll_frame_us,
        }),
    );

    // 3. Real-Time Chart: 100,000 samples -> 512px GPU vertex cap via min-max downsampling
    let mut series = ChartSeries::new("FrameTime", UiColor::ACCENT, 100_000);
    for i in 0..100_000 {
        series.push(((i as f32) * 0.005).sin() * 8.0 + 16.6);
    }
    let t_ds = Instant::now();
    let pts = series.downsample(512);
    let downsample_ms = t_ds.elapsed().as_secs_f64() * 1000.0;
    report.insert(
        "chart_100k_downsampling".into(),
        json!({
            "input_samples": 100_000,
            "output_gpu_points": pts.len(),
            "vertex_reduction_pct": 100.0 * (1.0 - pts.len() as f64 / 100_000.0),
            "downsample_ms": downsample_ms,
        }),
    );

    // 4. Simultaneous UI Animations (1,000 active tweens stepped 60 frames)
    let mut anim = UiAnimator::new();
    for _ in 0..1_000 {
        anim.play(UiTween::new(uuid::Uuid::new_v4(), AnimProperty::Opacity, 0.0, 1.0, 2.0, Easing::Spring));
    }
    let t_anim = Instant::now();
    for _ in 0..60 {
        let _ = anim.step(1.0 / 60.0);
    }
    let anim_step_avg_us = (t_anim.elapsed().as_secs_f64() * 1_000_000.0) / 60.0;
    report.insert(
        "animations_1000".into(),
        json!({
            "simultaneous_tweens": 1_000,
            "step_avg_us": anim_step_avg_us,
        }),
    );

    // 5. Declarative Prefab RON/JSON Serialization (all 10 Gallery Presets)
    let presets = gallery_presets();
    let t_prefab = Instant::now();
    let mut ron_bytes = 0usize;
    for p in &presets {
        let r = p.to_ron()?;
        ron_bytes += r.len();
        let _ = UiPrefab::from_ron(&r)?;
    }
    let prefab_roundtrip_ms = t_prefab.elapsed().as_secs_f64() * 1000.0;
    report.insert(
        "prefabs_10_gallery".into(),
        json!({
            "preset_count": presets.len(),
            "total_ron_bytes": ron_bytes,
            "roundtrip_10_presets_ms": prefab_roundtrip_ms,
        }),
    );

    println!("{}", serde_json::to_string_pretty(&serde_json::Value::Object(report))?);
    Ok(())
}
