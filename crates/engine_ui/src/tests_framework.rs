//! Automated UI Framework Quality Gate Tests (`engine_ui`).

#[cfg(test)]
mod tests {
    use crate::animation::{AnimProperty, Easing, UiAnimator, UiTween};
    use crate::data_viz::{
        CellValue, ChartKind, ChartSeries, ColumnWidth, LiveChart, SortOrder, TableColumn,
        TableRow, VirtualTable,
    };
    use crate::interaction::{
        dispatch_event, hit_test, DragDropManager, DragPayload, DropEffect, EventPhase,
        FocusManager, NavDirection, PointerButton, UiEvent, UiEventKind,
    };
    use crate::layout::{
        solve_flex_layout, AlignItems, FlexConfig, FlexDirection, JustifyContent,
        LayoutConstraints, SizeSpec, UiDirtyFlags, UiLayoutCache,
    };
    use crate::prefab::{apply_theme_to_tree, gallery_presets, UiPrefab, UI_PREFAB_VERSION};
    use crate::style::{ResolvedVisualStyle, ThemeTokens, WidgetStateFlags};
    use crate::{Anchor, UiColor, UiRect, UiTree, Widget, WidgetKind};
    use std::collections::BTreeMap;

    #[test]
    fn flex_layout_row_wrap_and_fill_weights() {
        let container = UiRect {
            x: 0.0,
            y: 0.0,
            width: 300.0,
            height: 100.0,
        };
        let id_a = uuid::Uuid::new_v4();
        let id_b = uuid::Uuid::new_v4();
        let cfg = FlexConfig {
            direction: FlexDirection::Row,
            justify: JustifyContent::Start,
            align: AlignItems::Stretch,
            wrap: false,
            gap: 10.0,
            cross_gap: 0.0,
        };
        let rects = solve_flex_layout(
            container,
            cfg,
            &[(id_a, 0.0, 20.0, 1.0), (id_b, 0.0, 20.0, 2.0)],
        );
        assert_eq!(rects.len(), 2);
        assert!((rects[0].1.width - 96.666).abs() < 0.1);
        assert!((rects[1].1.width - 193.333).abs() < 0.1);
        assert!((rects[0].1.height - 100.0).abs() < 0.01);
    }

    #[test]
    fn layout_constraints_and_dirty_cache_hits() {
        let c = LayoutConstraints {
            width: SizeSpec::Percent(50.0),
            height: SizeSpec::Fixed(40.0),
            aspect_ratio: Some(2.0),
            ..Default::default()
        };
        let (w, h) = c.resolve_size(400.0, 200.0, 50.0, 50.0);
        assert!((w - 200.0).abs() < 0.01);
        assert!((h - 100.0).abs() < 0.01);

        let tree = gallery_presets()[0].instantiate(&BTreeMap::new());
        let mut cache = UiLayoutCache::default();
        let d1 = cache.get_or_build(&tree, 1280.0, 720.0).len();
        let d2 = cache.get_or_build(&tree, 1280.0, 720.0).len();
        assert_eq!(d1, d2);
        assert_eq!(cache.cache_misses, 1);
        assert_eq!(cache.cache_hits, 1);
        cache.invalidate(UiDirtyFlags::LAYOUT);
        let _ = cache.get_or_build(&tree, 1280.0, 720.0);
        assert_eq!(cache.cache_misses, 2);
    }

    #[test]
    fn state_style_precedence_and_theme_switching() {
        let theme = ThemeTokens::ue5_dark();
        let cls = theme
            .classes
            .get("button.primary")
            .expect("button.primary class");
        let base = ResolvedVisualStyle {
            background: theme.surface,
            border_color: theme.border,
            text_color: theme.text_primary,
            opacity: 1.0,
            scale: [1.0, 1.0],
            border_width: 1.0,
        };
        let hovered_pressed = cls.resolve(
            base,
            WidgetStateFlags::HOVERED.with(WidgetStateFlags::PRESSED),
        );
        assert_eq!(
            hovered_pressed.scale,
            [0.98, 0.98],
            "Pressed must override Hovered"
        );

        let disabled = cls.resolve(
            base,
            WidgetStateFlags::PRESSED.with(WidgetStateFlags::DISABLED),
        );
        assert!(
            (disabled.opacity - 0.45).abs() < 0.01,
            "Disabled must override Pressed"
        );

        let mut tree = gallery_presets()[0].instantiate(&BTreeMap::new());
        apply_theme_to_tree(&mut tree, &ThemeTokens::high_contrast());
        assert!(tree
            .widgets
            .values()
            .all(|w| w.style.border_color == ThemeTokens::high_contrast().border));
    }

    #[test]
    fn hit_test_event_bubbling_and_stop_propagation() {
        let mut tree = UiTree::new();
        let root = tree.add_root(Widget::new(
            "Root",
            WidgetKind::Canvas,
            UiRect {
                x: 0.0,
                y: 0.0,
                width: 400.0,
                height: 300.0,
            },
        ));
        let btn = tree.add_child(
            root,
            Widget::new(
                "Btn",
                WidgetKind::Button {
                    label: "OK".into(),
                    on_click_hook: "ui.ok".into(),
                },
                UiRect {
                    x: 20.0,
                    y: 20.0,
                    width: 100.0,
                    height: 40.0,
                },
            )
            .with_z(5),
        );
        let dl = tree.build_draw_list(400.0, 300.0);
        assert_eq!(hit_test(&dl, 50.0, 35.0), Some(btn));

        let mut phases = Vec::new();
        let mut ev = UiEvent::new(
            btn,
            UiEventKind::Click {
                button: PointerButton::Primary,
            },
        );
        dispatch_event(&tree, &mut ev, |id, e| {
            phases.push((id, e.phase));
            if e.phase == EventPhase::Target {
                e.stop_propagation();
            }
        });
        assert_eq!(
            phases,
            vec![(root, EventPhase::Capture), (btn, EventPhase::Target)]
        );
    }

    #[test]
    fn focus_navigation_and_modal_gameplay_blocking() {
        let mut tree = UiTree::new();
        let root = tree.add_root(Widget::new(
            "Root",
            WidgetKind::Canvas,
            UiRect {
                x: 0.0,
                y: 0.0,
                width: 400.0,
                height: 300.0,
            },
        ));
        let inp = tree.add_child(
            root,
            Widget::new(
                "Input",
                WidgetKind::TextInput {
                    text: "".into(),
                    placeholder: "".into(),
                    on_submit_hook: "".into(),
                },
                UiRect {
                    x: 10.0,
                    y: 10.0,
                    width: 100.0,
                    height: 30.0,
                },
            ),
        );
        let modal = tree.add_child(
            root,
            Widget::new(
                "Confirm",
                WidgetKind::Modal {
                    title: "Confirm".into(),
                    backdrop_opacity: 0.6,
                },
                UiRect {
                    x: 50.0,
                    y: 50.0,
                    width: 200.0,
                    height: 120.0,
                },
            ),
        );

        let mut fm = FocusManager::default();
        assert!(!fm.blocks_gameplay_input(&tree));
        fm.set_focus(Some(inp));
        assert!(
            fm.blocks_gameplay_input(&tree),
            "Focused TextInput must block gameplay movement"
        );
        fm.push_modal(modal);
        assert_eq!(fm.focused, Some(modal));
        fm.pop_modal();
        assert_eq!(
            fm.focused,
            Some(inp),
            "Popping modal must restore prior focus"
        );
        let _ = fm.navigate(&tree, NavDirection::Next);
    }

    #[test]
    fn drag_drop_threshold_and_validation() {
        let mut dnd = DragDropManager::default();
        let src = uuid::Uuid::new_v4();
        dnd.begin_candidate(
            src,
            DragPayload::InventoryItem {
                item_id: "Herb".into(),
                count: 2,
                source_slot: 0,
            },
            [10.0, 10.0],
        );
        assert!(!dnd.update_pointer([11.0, 11.0]), "Below 5px threshold");
        assert!(dnd.update_pointer([25.0, 10.0]), "Above 5px threshold");
        let res = dnd.complete_drop(|p| match p {
            DragPayload::InventoryItem { .. } => DropEffect::Move,
            _ => DropEffect::Reject,
        });
        assert!(matches!(res, Some((_, DropEffect::Move))));
    }

    #[test]
    fn animator_easing_interrupt_and_reduced_motion() {
        let mut anim = UiAnimator::new();
        let w = uuid::Uuid::new_v4();
        anim.play(UiTween::new(
            w,
            AnimProperty::Opacity,
            0.0,
            1.0,
            1.0,
            Easing::EaseOutCubic,
        ));
        let (u1, _) = anim.step(0.5);
        assert!(u1[0].2 > 0.5 && u1[0].2 < 1.0);
        // Interrupt mid-flight
        anim.play(UiTween::new(
            w,
            AnimProperty::Opacity,
            0.0,
            0.0,
            0.5,
            Easing::Linear,
        ));
        assert_eq!(anim.tweens.len(), 1);
        anim.reduced_motion = true;
        let (u2, done) = anim.step(0.016);
        assert!((u2[0].2 - 0.0).abs() < 1e-4);
        assert_eq!(done.len(), 1);
    }

    #[test]
    fn virtual_table_100k_rows_and_live_chart_downsampling() {
        let mut tbl = VirtualTable::new(
            vec![
                TableColumn {
                    id: "id".into(),
                    title: "ID".into(),
                    width: ColumnWidth::Fixed(60.0),
                    min_width: 40.0,
                    max_width: 120.0,
                    sortable: true,
                    resizable: true,
                },
                TableColumn {
                    id: "name".into(),
                    title: "Name".into(),
                    width: ColumnWidth::Proportional(1.0),
                    min_width: 80.0,
                    max_width: 400.0,
                    sortable: true,
                    resizable: true,
                },
            ],
            24.0,
        );
        for i in 0..100_000u64 {
            tbl.push_row(TableRow {
                id: i,
                cells: vec![
                    CellValue::Number(i as f64),
                    CellValue::Text(format!("Entity_{}", i)),
                ],
            });
        }
        let vis = tbl.visible_rows(2400.0, 480.0, 2);
        assert!(
            vis.len() <= 26,
            "100k row table must only materialize visible window, got {}",
            vis.len()
        );
        tbl.set_filter("Entity_9999");
        tbl.set_sort(0, SortOrder::Descending);
        assert!(tbl.total_filtered_rows() >= 10);

        let mut chart = LiveChart::new("GPU Frame", ChartKind::Line, "ms");
        let mut s = ChartSeries::new("GPU", UiColor::ACCENT, 100_000);
        for i in 0..50_000 {
            s.push((i as f32 * 0.01).sin() * 10.0 + 16.0);
        }
        let ds = s.downsample(400);
        assert!(
            ds.len() <= 400,
            "Downsampled GPU vertex budget exceeded: {}",
            ds.len()
        );
        chart.series.push(s);
        let (lo, hi) = chart.resolved_y_bounds();
        assert!(hi > lo);
    }

    #[test]
    fn prefab_ron_json_roundtrip_security_and_10_gallery_presets() {
        let presets = gallery_presets();
        assert_eq!(presets.len(), 10);
        for p in &presets {
            assert!(
                p.validate().is_ok(),
                "Preset '{}' failed validation",
                p.name
            );
            let ron_str = p.to_ron().expect("serialize RON");
            let rt = UiPrefab::from_ron(&ron_str).expect("deserialize RON");
            assert_eq!(rt.name, p.name);
            let json_str = p.to_json().expect("serialize JSON");
            let rt_j = UiPrefab::from_json(&json_str).expect("deserialize JSON");
            assert_eq!(rt_j.name, p.name);
        }

        // Security check: arbitrary code injection in action hook must be rejected
        let mut bad_tree = UiTree::new();
        bad_tree.add_root(
            Widget::new(
                "Evil",
                WidgetKind::Button {
                    label: "X".into(),
                    on_click_hook: "eval(rm -rf)".into(),
                },
                UiRect {
                    x: 0.0,
                    y: 0.0,
                    width: 10.0,
                    height: 10.0,
                },
            )
            .with_anchor(Anchor::TopLeft),
        );
        let bad = UiPrefab {
            version: UI_PREFAB_VERSION,
            name: "Bad".into(),
            category: "Test".into(),
            theme_name: "UE5 Dark".into(),
            tree: bad_tree,
            default_overrides: BTreeMap::new(),
        };
        assert!(bad.validate().is_err());
    }
}
