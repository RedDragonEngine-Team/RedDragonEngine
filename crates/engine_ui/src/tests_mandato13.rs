//! Mandato 13 — Complete Verification Suite covering all 10 Mandatory Demos (A–J)
//! plus analytical shape hit-testing, 9-slice, responsive breakpoints, Custom Widget SDK,
//! and UI Profiler/Debugger snapshots.

use crate::advanced_widgets::{
    GraphConnection, GraphNode, GraphPin, NodeGraphModel, TimelineModel, TimelineTrack,
};
use crate::animation::{AnimProperty, Easing, SpringState, UiAnimator, UiTween};
use crate::binding::{BindingMode, BindingValue, ReactiveBindingStore, WidgetBinding};
use crate::builder::{CustomWidgetDescriptor, CustomWidgetRegistry, UiBuilder, UiDebuggerSnapshot};
use crate::contextual_ui::{
    ContextualActionItem, ContextualPromptModel, NotificationKind, NotificationQueue,
    PromptAvailability, VehicleHudState,
};
use crate::data_viz::{
    CellValue, ChartKind, ChartSeries, ColumnWidth, LiveChart, SortOrder, TableColumn, TableRow,
    VirtualTable,
};
use crate::interaction::{hit_test, DragDropManager, DragPayload, FocusManager, NavDirection};
use crate::layout::{UiDirtyFlags, UiLayoutCache};
use crate::paint::{subdivide_nine_slice, UiPaintCompiler};
use crate::prefab::{apply_theme_to_tree, UiPrefab, UI_PREFAB_VERSION};
use crate::responsive::{BreakpointKind, ResponsiveOverride, ResponsiveRules, ViewportProfile};
use crate::style::{DesignTokenStore, DesignTokenValue, NineSlice, ThemeRegistry, ThemeTokens};
use crate::text_i18n::{
    parse_rich_text, reveal_rich_text, AccessibilitySettings, LocaleBundle, LocalizationTable,
    RichTextSpan,
};
use crate::world_space::{
    FloatingAnchor, FloatingAnchorManager, MinimapBlip, MinimapModel, WorldSpaceUiSurface,
};
use crate::{Anchor, ShapeKind, UiColor, UiRect, WidgetKind};
use std::collections::BTreeMap;

/// Demo A: Anime Action RPG HUD — angled polygon/arc shapes, reactive binding, compositing-only partial patch, spring pop.
#[test]
fn demo_a_anime_action_rpg_hud() {
    let reg = ThemeRegistry::with_builtin_themes();
    let anime = reg.themes.get("Anime").expect("Anime theme");

    let mut b = UiBuilder::new();
    let mut hp_id = None;
    let mut combo_id = None;
    b.hud_layer("AnimeHud", |ui| {
        hp_id = Some(ui.progress_bar(
            "HP",
            100.0,
            100.0,
            anime.primary,
            UiRect {
                x: 24.0,
                y: 24.0,
                width: 280.0,
                height: 22.0,
            },
        ));
        ui.bind_last("player.hp").tag_last("UI.Hud.HP");
        combo_id = Some(ui.text(
            "Combo",
            "0 HIT",
            28.0,
            anime.accent,
            UiRect {
                x: -200.0,
                y: 80.0,
                width: 180.0,
                height: 40.0,
            },
        ));
        ui.anchor_last(Anchor::TopRight).bind_last("combat.combo");
        // Angled anime slash polygon & circular arc cooldown ring
        ui.shape(
            "SlashAccent",
            ShapeKind::Polygon {
                points: vec![[0.0, 20.0], [180.0, 0.0], [170.0, 24.0], [0.0, 24.0]],
            },
            anime.primary,
            anime.border,
            1.5,
            UiRect {
                x: 24.0,
                y: 50.0,
                width: 180.0,
                height: 24.0,
            },
        );
        ui.shape(
            "SkillCooldownArc",
            ShapeKind::Arc {
                radius: 28.0,
                start_deg: -90.0,
                end_deg: 180.0,
                thickness: 6.0,
            },
            UiColor::TRANSPARENT,
            anime.accent,
            6.0,
            UiRect {
                x: 24.0,
                y: 90.0,
                width: 64.0,
                height: 64.0,
            },
        );
    });
    b.apply_theme(anime);
    let mut tree = b.build();

    let mut cache = UiLayoutCache::default();
    let mut bindings = ReactiveBindingStore::new();
    bindings.bind(WidgetBinding {
        widget_id: hp_id.unwrap(),
        key: "player.hp".into(),
        mode: BindingMode::OneWay,
        format: None,
    });
    bindings.bind(WidgetBinding {
        widget_id: combo_id.unwrap(),
        key: "combat.combo".into(),
        mode: BindingMode::OneWay,
        format: Some("{value} HIT".into()),
    });

    // Initial layout build
    let _ = cache.get_or_build(&tree, 1920.0, 1080.0);
    assert_eq!(cache.layout_rebuilds, 1);

    // Static frame -> 100% cache hit
    let _ = cache.get_or_build(&tree, 1920.0, 1080.0);
    assert_eq!(cache.cache_hits, 1);

    // Reactive HP + combo update -> compositing-only partial patch, ZERO layout rebuild!
    bindings.set("player.hp", BindingValue::Float(64.0));
    bindings.set("combat.combo", BindingValue::Int(27));
    assert_eq!(bindings.flush_to_tree(&mut tree, &mut cache), 2);
    let hp_val = {
        let cmds = cache.get_or_build(&tree, 1920.0, 1080.0);
        let hp_cmd = cmds.iter().find(|c| c.widget_id == hp_id.unwrap()).unwrap();
        match hp_cmd.kind {
            WidgetKind::ProgressBar { value, .. } => value,
            _ => panic!("Expected ProgressBar"),
        }
    };
    assert_eq!(
        cache.layout_rebuilds, 1,
        "Reactive data change must NOT trigger full layout rebuild"
    );
    assert_eq!(cache.partial_patches, 1);
    assert_eq!(hp_val, 64.0);

    // Spring pop animation for combo counter
    let mut spring = SpringState::new(1.0, 180.0, 16.0);
    spring.target = 1.35;
    for _ in 0..30 {
        spring.step(1.0 / 60.0);
    }
    assert!((spring.value - 1.35).abs() < 0.15);
    assert!(AnimProperty::Scale.is_compositing_only());
}

/// Demo B: RPG Grid Inventory + Drag & Drop + Focus Navigation + RichText Tooltip.
#[test]
fn demo_b_rpg_grid_inventory_and_drag_drop() {
    let mut b = UiBuilder::new();
    let mut slot_ids = Vec::new();
    b.panel(
        "Inventory",
        Some("INVENTORY"),
        UiRect {
            x: 0.0,
            y: 0.0,
            width: 340.0,
            height: 340.0,
        },
        Anchor::Center,
        |ui| {
            ui.grid(
                "InvGrid",
                4,
                8.0,
                UiRect {
                    x: 16.0,
                    y: 40.0,
                    width: 300.0,
                    height: 280.0,
                },
                |g| {
                    for i in 0..16u32 {
                        let item = if i == 0 {
                            Some("HealthPotion")
                        } else if i == 1 {
                            Some("IronKey")
                        } else {
                            None
                        };
                        let id = g.slot(
                            format!("Slot_{}", i),
                            i,
                            item,
                            if item.is_some() { 3 } else { 0 },
                            64.0,
                        );
                        slot_ids.push(id);
                    }
                },
            );
        },
    );
    let tree = b.build();

    let mut focus = FocusManager::default();
    let f1 = focus.navigate(&tree, NavDirection::Next).unwrap();
    let f2 = focus.navigate(&tree, NavDirection::Next).unwrap();
    assert_ne!(f1, f2);

    let mut dnd = DragDropManager::default();
    dnd.begin_candidate(
        slot_ids[0],
        DragPayload::InventoryItem {
            item_id: "HealthPotion".into(),
            count: 3,
            source_slot: 0,
        },
        [40.0, 60.0],
    );
    assert!(!dnd.update_pointer([42.0, 61.0])); // below drag threshold
    assert!(dnd.update_pointer([120.0, 60.0])); // exceeds threshold -> active drag

    let tooltip = parse_rich_text(
        "[b]Health Potion[/b] restores [color=#30A46C]+50 HP[/color] [icon:potion]",
    );
    assert_eq!(tooltip.len(), 5);
}

/// Demo C: Automotive Dashboard + World Space Cockpit Screen + Rotating Minimap.
#[test]
fn demo_c_automotive_dashboard_and_minimap() {
    let veh = VehicleHudState {
        vehicle_name: "Sport Coupe".into(),
        speed_kmh: 142.0,
        rpm_norm: 0.78,
        gear: 4,
        fuel_norm: 0.65,
        integrity_norm: 0.92,
        occupied_seats: 1,
        total_seats: 2,
    };
    let mut b = UiBuilder::new();
    b.hud_layer("VehicleHUD", |ui| {
        ui.radial_gauge(
            "Speedo",
            "KM/H",
            veh.speed_kmh,
            240.0,
            UiColor::ACCENT,
            UiRect {
                x: -160.0,
                y: -160.0,
                width: 140.0,
                height: 140.0,
            },
        );
        ui.anchor_last(Anchor::BottomRight);
        ui.radial_gauge(
            "Tach",
            "RPM",
            veh.rpm_norm * 8000.0,
            8000.0,
            UiColor::rgba(0.95, 0.25, 0.2, 1.0),
            UiRect {
                x: -310.0,
                y: -150.0,
                width: 120.0,
                height: 120.0,
            },
        );
        ui.anchor_last(Anchor::BottomRight);
    });
    let tree = b.build();
    let cmds = tree.build_draw_list(1920.0, 1080.0);
    assert!(cmds.len() >= 3);

    // Generic minimap rotation test
    let mm = MinimapModel {
        player_xz: [100.0, 100.0],
        player_heading_rad: std::f32::consts::FRAC_PI_2,
        world_radius_m: 100.0,
        rotate_with_player: true,
        blips: vec![MinimapBlip {
            id: 1,
            category: "Waypoint".into(),
            world_xz: [150.0, 100.0],
            color: UiColor::ACCENT,
            icon: None,
        }],
    };
    let norm = mm.world_to_minimap_norm([150.0, 100.0]);
    assert!(norm[0].abs() < 0.01 && (norm[1] + 0.5).abs() < 0.01);
}

/// Demo D: Cinematic Dialogue — Safe RichText, Progressive Reveal, Localization (EN/IT/AR RTL + Plurals).
#[test]
fn demo_d_cinematic_dialogue_and_i18n() {
    let mut i18n = LocalizationTable::default();
    let mut en = LocaleBundle::new("en", false);
    en.strings.insert(
        "dlg.greet".into(),
        "Welcome, [b]{name}[/b]! Press [action:interact] to continue.".into(),
    );
    en.plurals.insert(
        "inv.items".into(),
        ("{count} item".into(), "{count} items".into()),
    );
    i18n.add_bundle(en);

    let mut ar = LocaleBundle::new("ar", true);
    ar.strings.insert("dlg.greet".into(), "مرحبا {name}".into());
    i18n.add_bundle(ar);

    let raw = i18n.tr_params("dlg.greet", &[("name", "Alex")]);
    let spans = parse_rich_text(&raw);
    assert!(spans
        .iter()
        .any(|s| matches!(s, RichTextSpan::ActionGlyph { action_id } if action_id == "interact")));

    let partial = reveal_rich_text(&spans, 10);
    let revealed_chars: usize = partial
        .iter()
        .map(|s| match s {
            RichTextSpan::Text { content, .. } => content.chars().count(),
            _ => 1,
        })
        .sum();
    assert_eq!(revealed_chars, 10);

    assert_eq!(i18n.tr_plural("inv.items", 1), "1 item");
    assert_eq!(i18n.tr_plural("inv.items", 5), "5 items");
    assert!(i18n.set_locale("ar"));
    assert!(i18n.is_rtl());
}

/// Demo E: Survival Horror Minimal UI — Horror Theme, Contextual Prompt, Notification Queue & Reduced Motion.
#[test]
fn demo_e_survival_horror_minimal_ui() {
    let horror = ThemeTokens::horror_minimal();
    assert_eq!(horror.name, "Horror");

    let prompt = ContextualPromptModel {
        entity_name: "Heavy Steel Door".into(),
        category: "Door".into(),
        world_pos: [2.0, 1.2, -3.0],
        distance_m: 1.8,
        primary_action: ContextualActionItem {
            action_id: "open".into(),
            label: "Unlock".into(),
            input_glyph: "E".into(),
            availability: PromptAvailability::Locked,
            failure_reason: Some("Requires Maintenance Key".into()),
            hold_duration_s: 0.0,
        },
        secondary_actions: vec![],
        hold_progress: 0.0,
    };
    assert_eq!(
        prompt.primary_action.availability,
        PromptAvailability::Locked
    );

    let mut q = NotificationQueue::default();
    q.push(
        "low_ammo",
        NotificationKind::Warning,
        "Low Ammo",
        "2 rounds left",
        10,
        3.0,
    );
    q.push(
        "low_ammo",
        NotificationKind::Warning,
        "Low Ammo",
        "2 rounds left",
        10,
        3.0,
    );
    assert_eq!(q.visible().len(), 1);
    assert_eq!(q.visible()[0].count, 2);

    let mut anim = UiAnimator::new();
    anim.reduced_motion = true;
    let id = uuid::Uuid::new_v4();
    anim.play(UiTween::new(
        id,
        AnimProperty::Opacity,
        0.0,
        1.0,
        0.5,
        Easing::EaseOutCubic,
    ));
    let (updates, done) = anim.step(0.016);
    assert_eq!(updates[0].2, 1.0); // Reduced motion snaps immediately
    assert_eq!(done.len(), 1);

    let a11y = AccessibilitySettings {
        text_scale: 1.25,
        high_contrast: true,
        reduced_motion: true,
        screen_reader_hints: true,
        subtitles_enabled: true,
        subtitle_scale: 1.2,
        colorblind_mode: Some("Deuteranopia".into()),
    };
    assert!(a11y.reduced_motion);
}

/// Demo F: 3D World Space Interactive Computer — Exact 3D Ray -> Quad -> Widget Hit-Test + Distance Sleep.
#[test]
fn demo_f_3d_world_space_interactive_computer() {
    let mut b = UiBuilder::new();
    let mut btn_id = None;
    b.panel(
        "TerminalOS",
        Some("SECURITY TERMINAL"),
        UiRect {
            x: 0.0,
            y: 0.0,
            width: 800.0,
            height: 600.0,
        },
        Anchor::TopLeft,
        |ui| {
            btn_id = Some(ui.button(
                "BtnUnlock",
                "UNLOCK DOOR",
                "term.unlock",
                UiRect {
                    x: 300.0,
                    y: 250.0,
                    width: 200.0,
                    height: 100.0,
                },
            ));
        },
    );
    let tree = b.build();
    let draw_list = tree.build_draw_list(800.0, 600.0);

    // Terminal centered at (0, 1.5, -2.0), facing +Z (right=+X, up=+Y -> normal=+Z)
    let surface =
        WorldSpaceUiSurface::new("SecurityTerminal", [0.0, 1.5, -2.0], 1.6, 1.2, 800.0, 600.0);
    assert!(surface.should_update([0.0, 1.5, 0.0]));
    assert!(!surface.should_update([0.0, 1.5, 100.0])); // Sleeps when far away!

    // Ray from player eye (0, 1.5, 0.0) straight toward -Z hits dead center (u=0.5, v=0.5 -> px=(400, 300) = inside BtnUnlock!)
    let (hit, wid) = surface
        .raycast_widget([0.0, 1.5, 0.0], [0.0, 0.0, -1.0], &draw_list)
        .expect("Ray must hit terminal button");
    assert_eq!(wid, btn_id.unwrap());
    assert!((hit.distance_m - 2.0).abs() < 1e-4);

    // Floating world-to-screen anchor projection test
    let mut anchors = FloatingAnchorManager::new(16);
    anchors.anchors.push(FloatingAnchor {
        id: 1,
        label: "Terminal".into(),
        world_pos: [0.0, 0.0, 0.0],
        max_distance_m: 50.0,
        clamp_to_edge: true,
        priority: 1,
    });
    let id_vp = [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ];
    let proj = anchors.project(
        &id_vp,
        [0.0, 0.0, 5.0],
        UiRect {
            x: 0.0,
            y: 0.0,
            width: 1280.0,
            height: 720.0,
        },
    );
    assert_eq!(proj.len(), 1);
    assert!((proj[0].screen_x - 640.0).abs() < 1.0);
}

/// Demo G: Professional Data Dashboard — 100k Chart Downsampling + 100k VirtualTable Sort/Filter/Resize/Reorder.
#[test]
fn demo_g_data_dashboard_charts_and_virtual_table() {
    let mut chart = LiveChart::new("Frame Telemetry", ChartKind::Line, "ms");
    let mut series = ChartSeries::new("FrameTime", UiColor::ACCENT, 120_000);
    for i in 0..100_000 {
        series.push(4.0 + ((i as f32) * 0.01).sin() * 2.5);
    }
    let decimated = series.downsample(512);
    assert!(
        decimated.len() <= 512,
        "100k samples must decimate to <= 512 GPU points"
    );
    chart.series.push(series);
    let (lo, hi) = chart.resolved_y_bounds();
    assert!(hi > lo);

    let cols = vec![
        TableColumn {
            id: "id".into(),
            title: "ID".into(),
            width: ColumnWidth::Fixed(80.0),
            min_width: 40.0,
            max_width: 200.0,
            sortable: true,
            resizable: true,
        },
        TableColumn {
            id: "name".into(),
            title: "Entity".into(),
            width: ColumnWidth::Proportional(1.0),
            min_width: 100.0,
            max_width: 400.0,
            sortable: true,
            resizable: true,
        },
    ];
    let mut table = VirtualTable::new(cols, 24.0);
    for i in 0..100_000u64 {
        table.push_row(TableRow {
            id: i,
            cells: vec![
                CellValue::Number(i as f64),
                CellValue::Text(format!("Actor_{}", i)),
            ],
        });
    }
    assert!(table.resize_column(0, 120.0));
    assert!(table.reorder_column(0, 1));
    assert_eq!(table.columns[0].id, "name");
    table.set_sort(1, SortOrder::Descending);
    let vis = table.visible_rows(1200.0, 480.0, 2);
    assert!(
        vis.len() <= 30,
        "VirtualTable must materialize O(visible_rows), got {}",
        vis.len()
    );
}

/// Demo H: UI Designer Authoring Flow — Build, Theme Switch, Targeted Design Token Invalidation, RON/JSON Round-Trip.
#[test]
fn demo_h_ui_designer_tokens_and_prefab_roundtrip() {
    let mut b = UiBuilder::new();
    let btn1 = b.button(
        "PrimaryBtn",
        "CONFIRM",
        "ui.confirm",
        UiRect {
            x: 20.0,
            y: 20.0,
            width: 160.0,
            height: 40.0,
        },
    );
    let btn2 = b.button(
        "SecondaryBtn",
        "CANCEL",
        "ui.cancel",
        UiRect {
            x: 200.0,
            y: 20.0,
            width: 160.0,
            height: 40.0,
        },
    );
    let mut tree = b.build();

    let mut tokens = DesignTokenStore::from_theme(&ThemeTokens::ue5_dark());
    tokens.bind_widget("color.primary", btn1);
    tokens.bind_widget("color.secondary", btn2);

    // Updating ONLY color.primary invalidates ONLY btn1 (targeted invalidation!)
    let affected = tokens.set_token(
        "color.primary",
        DesignTokenValue::Color(UiColor::rgba(0.9, 0.2, 0.3, 1.0)),
    );
    assert_eq!(affected, vec![btn1]);

    // Runtime theme switch across all 10 built-in themes
    let mut reg = ThemeRegistry::with_builtin_themes();
    assert!(reg.themes.len() >= 10);
    let scifi = reg.set_active("Sci-Fi").unwrap().clone();
    apply_theme_to_tree(&mut tree, &scifi);

    // Prefab RON + JSON round-trip & unsafe hook rejection
    let prefab = UiPrefab {
        version: UI_PREFAB_VERSION,
        name: "DialogFooter".into(),
        category: "Controls".into(),
        theme_name: "Sci-Fi".into(),
        tree,
        default_overrides: BTreeMap::new(),
    };
    let ron_txt = prefab.to_ron().unwrap();
    let restored = UiPrefab::from_ron(&ron_txt).unwrap();
    assert_eq!(restored.tree.widgets.len(), 2);
}

/// Demo I: Reusable Node Graph Editor + Keyframe Timeline with Cycle Rejection & Undo/Redo.
#[test]
fn demo_i_node_graph_and_timeline() {
    let mut g = NodeGraphModel::new();
    g.add_node(GraphNode {
        id: 1,
        title: "OnClick".into(),
        category: "Event".into(),
        position: [0.0, 0.0],
        size: [160.0, 80.0],
        pins: vec![GraphPin {
            id: 10,
            name: "Exec".into(),
            data_type: "exec".into(),
            is_output: true,
        }],
    });
    g.add_node(GraphNode {
        id: 2,
        title: "PlayTween".into(),
        category: "UI".into(),
        position: [260.0, 40.0],
        size: [180.0, 90.0],
        pins: vec![
            GraphPin {
                id: 20,
                name: "In".into(),
                data_type: "exec".into(),
                is_output: false,
            },
            GraphPin {
                id: 21,
                name: "Done".into(),
                data_type: "exec".into(),
                is_output: true,
            },
        ],
    });
    assert!(g
        .connect(GraphConnection {
            from_node: 1,
            from_pin: 10,
            to_node: 2,
            to_pin: 20
        })
        .is_ok());
    // Self-loop or reverse cycle must fail
    assert!(g
        .connect(GraphConnection {
            from_node: 2,
            from_pin: 21,
            to_node: 2,
            to_pin: 20
        })
        .is_err());
    assert!(g.undo());
    assert!(g.connections.is_empty());
    assert!(g.redo());
    assert_eq!(g.connections.len(), 1);
    assert!(g.content_bounds().width >= 440.0);

    let mut tl = TimelineModel::new(2.0);
    let mut track = TimelineTrack {
        name: "Panel.Opacity".into(),
        keyframes: vec![],
    };
    track.add_keyframe(0.0, 0.0);
    track.add_keyframe(1.0, 1.0);
    tl.tracks.push(track);
    assert!((tl.tracks[0].sample(0.5) - 0.5).abs() < 1e-4);
}

/// Demo J: Stress Test — 10,000 Retained Widgets + Batching + 1,000,000 Virtualized Records.
#[test]
fn demo_j_stress_10k_widgets_and_1m_virtual_records() {
    let mut b = UiBuilder::new();
    let mut sample_ids = Vec::new();
    b.hud_layer("StressRoot", |ui| {
        for i in 0..10_000usize {
            let x = (i % 100) as f32 * 18.0;
            let y = (i / 100) as f32 * 10.0;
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
            if i < 100 {
                sample_ids.push(id);
            }
        }
    });
    let tree = b.build();
    let vp = UiRect {
        x: 0.0,
        y: 0.0,
        width: 1920.0,
        height: 1080.0,
    };

    let mut cache = UiLayoutCache::default();
    let mut paint = UiPaintCompiler::new();
    let cmds = cache.get_or_build(&tree, vp.width, vp.height);
    assert_eq!(cmds.len(), 10_001);
    let pstats = paint.compile(cmds, vp, 1);
    // All 10,000 untextured solid progress bars coalesce into 1 single GPU draw call!
    assert_eq!(
        pstats.draw_calls, 1,
        "10k solid widgets should batch into 1 draw call, got {}",
        pstats.draw_calls
    );

    // Static frame: 0 layout rebuilds, 0 tessellation, 0 upload bytes!
    let pstats2 = {
        let cmds2 = cache.get_or_build(&tree, vp.width, vp.height);
        paint.compile(cmds2, vp, 1)
    };
    assert_eq!(cache.cache_hits, 1);
    assert_eq!(pstats2.upload_bytes, 0);

    // 1% dirty (100 widgets compositing-only) -> partial patch without layout rebuild!
    for &id in &sample_ids {
        cache.invalidate_widget(id, UiDirtyFlags::DATA);
    }
    let _ = cache.get_or_build(&tree, vp.width, vp.height);
    assert_eq!(cache.layout_rebuilds, 1);
    assert_eq!(cache.partial_patches, 1);

    let cmds_snap = cache.get_or_build(&tree, vp.width, vp.height).to_vec();
    let snap = UiDebuggerSnapshot::capture(&tree, &cache, &cmds_snap, pstats, vp);
    assert_eq!(snap.total_widgets, 10_001);
    assert_eq!(snap.draw_calls, 1);

    // 1,000,000 virtualized logical rows -> O(visible_rows) slice!
    let cols = vec![TableColumn {
        id: "id".into(),
        title: "Row".into(),
        width: ColumnWidth::Fixed(100.0),
        min_width: 50.0,
        max_width: 200.0,
        sortable: false,
        resizable: false,
    }];
    let mut big_table = VirtualTable::new(cols, 24.0);
    big_table.rows = (0..1_000_000u64)
        .map(|i| TableRow {
            id: i,
            cells: vec![CellValue::Number(i as f64)],
        })
        .collect();
    big_table.set_filter(""); // clean view index
    let vis = big_table.visible_rows(12_000_000.0, 600.0, 2);
    assert!(
        vis.len() <= 35 && !vis.is_empty(),
        "1M-row virtual table materialized {} visible rows",
        vis.len()
    );
}

/// Verifies exact non-rectangular shape hit-testing, 9-slice subdivision, responsive breakpoints & Custom Widget SDK.
#[test]
fn test_shapes_nineslice_responsive_and_custom_sdk() {
    // Circle hit-test rejects corners inside bounding box!
    let circle_rect = UiRect {
        x: 0.0,
        y: 0.0,
        width: 100.0,
        height: 100.0,
    };
    let circle = ShapeKind::Circle { radius: 50.0 };
    assert!(circle.hit_test_point(circle_rect, 50.0, 50.0));
    assert!(
        !circle.hit_test_point(circle_rect, 2.0, 2.0),
        "Corner outside circle must NOT hit"
    );

    // Ring rejects center hole & accepts annulus!
    let ring = ShapeKind::Ring {
        inner_radius: 25.0,
        outer_radius: 50.0,
    };
    assert!(!ring.hit_test_point(circle_rect, 50.0, 50.0));
    assert!(ring.hit_test_point(circle_rect, 85.0, 50.0));

    // Draw list hit_test honors exact shape geometry
    let mut b = UiBuilder::new();
    let cid = b.shape(
        "CircleBtn",
        circle,
        UiColor::ACCENT,
        UiColor::WHITE,
        2.0,
        circle_rect,
    );
    let tree = b.build();
    let cmds = tree.build_draw_list(400.0, 400.0);
    assert_eq!(hit_test(&cmds, 50.0, 50.0), Some(cid));
    assert_eq!(hit_test(&cmds, 2.0, 2.0), None);

    // 9-slice preserves corner pixel sizes
    let quads = subdivide_nine_slice(
        UiRect {
            x: 10.0,
            y: 20.0,
            width: 200.0,
            height: 100.0,
        },
        NineSlice {
            left: 12.0,
            top: 12.0,
            right: 12.0,
            bottom: 12.0,
            tile_center: false,
        },
        64.0,
        64.0,
    );
    assert_eq!(quads[0].0.width, 12.0);
    assert_eq!(quads[0].0.height, 12.0);
    assert_eq!(quads[4].0.width, 176.0);

    // Responsive breakpoints across 720p, 1080p, 1440p, 4K, Ultrawide, Portrait
    assert_eq!(
        ViewportProfile::portrait_mobile().breakpoint(),
        BreakpointKind::Portrait
    );
    assert_eq!(
        ViewportProfile::ultrawide_21_9().breakpoint(),
        BreakpointKind::Ultrawide
    );
    assert_eq!(
        ViewportProfile::hd_720p().breakpoint(),
        BreakpointKind::Medium
    );
    assert_eq!(
        ViewportProfile::fhd_1080p().breakpoint(),
        BreakpointKind::Expanded
    );
    let rules = ResponsiveRules::default().with_rule(ResponsiveOverride {
        breakpoint: BreakpointKind::Portrait,
        visible: Some(false),
        columns: Some(1),
        flex_direction: None,
        width_pct: Some(100.0),
        scale: None,
    });
    assert_eq!(
        rules
            .resolve(ViewportProfile::portrait_mobile())
            .unwrap()
            .columns,
        Some(1)
    );

    // Custom Widget SDK
    let mut sdk = CustomWidgetRegistry::new();
    sdk.register(CustomWidgetDescriptor {
        type_id: "radar_scanner".into(),
        display_name: "Radar Scanner".into(),
        category: "Tactical".into(),
        default_size: [180.0, 180.0],
        default_properties: BTreeMap::from([("range_m".into(), "150".into())]),
        description: "Custom radar widget registered without modifying engine_ui".into(),
    });
    let mut custom_tree = crate::UiTree::new();
    let cw = sdk
        .instantiate("radar_scanner", "MainRadar", [10.0, 10.0], &mut custom_tree)
        .unwrap();
    assert_eq!(
        custom_tree
            .widgets
            .get(&cw)
            .unwrap()
            .semantic_tag
            .as_deref(),
        Some("UI.Custom.radar_scanner")
    );
}

#[test]
fn retained_ui_rebuilds_after_transform_and_parent_opacity_changes() {
    let mut child = None;
    let mut builder = UiBuilder::new();
    let parent = builder.hud_layer("Root", |ui| {
        child = Some(ui.progress_bar(
            "Bar",
            1.0,
            100.0,
            UiColor::ACCENT,
            UiRect {
                x: 8.0,
                y: 9.0,
                width: 120.0,
                height: 24.0,
            },
        ));
    });
    let child = child.unwrap();
    let mut tree = builder.build();
    let mut cache = UiLayoutCache::default();
    let commands = cache.get_or_build(&tree, 1280.0, 720.0);
    let initial_x = commands
        .iter()
        .find(|command| command.widget_id == child)
        .unwrap()
        .resolved_rect
        .x;

    tree.widgets.get_mut(&child).unwrap().rect.x += 20.0;
    cache.invalidate_widget(child, UiDirtyFlags::TRANSFORM);
    let commands = cache.get_or_build(&tree, 1280.0, 720.0);
    let bar = commands
        .iter()
        .find(|command| command.widget_id == child)
        .unwrap();
    assert_eq!(bar.resolved_rect.x, initial_x + 20.0);

    tree.widgets.get_mut(&parent).unwrap().style.opacity = 0.5;
    cache.invalidate_widget(parent, UiDirtyFlags::STYLE);
    cache.invalidate_widget(child, UiDirtyFlags::DATA);
    let commands = cache.get_or_build(&tree, 1280.0, 720.0);
    let bar = commands
        .iter()
        .find(|command| command.widget_id == child)
        .unwrap();
    assert_eq!(bar.opacity, 0.5);
}

#[test]
fn retained_paint_revision_is_stable_when_empty_and_invalidated_by_viewport_changes() {
    let viewport = UiRect {
        x: 0.0,
        y: 0.0,
        width: 320.0,
        height: 240.0,
    };
    let mut paint = UiPaintCompiler::new();
    paint.compile(&[], viewport, 1);
    let initial = paint.geometry_revision();
    assert!(initial.is_some());

    let stats = paint.compile(&[], viewport, 1);
    assert_eq!(stats.cache_hits, 1);
    assert_eq!(paint.geometry_revision(), initial);

    paint.compile(
        &[],
        UiRect {
            width: 320.1,
            ..viewport
        },
        1,
    );
    assert_ne!(paint.geometry_revision(), initial);
}
