//! Mandato 13B — Comprehensive Verification Suite for Headless Controls, Style Selectors,
//! Typography/BiDi/FontAtlas, Containers/Windows/Dialogs/Timers, Genre HUDs, HUD Editor & Media UI.

use crate::containers::{
    CompoundPath, DialogEntry, DialogStack, FlipCardState, LoadingPipelineTracker, LoadingStage,
    LoadingStageKind, ManagedWindow, MultiLayerProgress, ScrollViewState, ShapePathBuilder,
    TimeDomain, TimerMode, TooltipController, UiTimerService, WindowKind, WindowManager,
    WindowState,
};
use crate::genre_widgets::{
    build_fighting_hud, build_fps_tps_hud, build_high_density_mmo_style_hud, HudLayoutEditor,
    HudWidgetOverride, ItemRarity, SkillNodeState, SkillTreeNodeView, StatusEffectKind,
    StatusEffectView, UniversalSlotView,
};
use crate::headless::{
    ButtonEvent, ControlBehaviorFlags, HeadlessAccordion, HeadlessButton, HeadlessSelect,
    HeadlessSlider, HeadlessStepper, HeadlessTabs, HeadlessTextInput, SelectOption, SelectionMode,
    SelectionModel, SliderScale, SlotName, StepStatus, WidgetSlotMap, WizardStep,
};
use crate::interaction::FocusManager;
use crate::media::{
    AudioTrackMetadata, MediaPlaybackStatus, MusicPlayerController, SubtitleCue,
    VideoPlayerController,
};
use crate::paint::UiPaintCompiler;
use crate::style::{
    CompiledStyleSheet, ControlSize, ControlVariant, ResolvedVisualStyle, StateStyleOverride,
    StyleSelector, WidgetStateFlags,
};
use crate::typography::{
    reorder_bidi_visual, shape_line, wrap_text, FontAtlasCache, TextDirection, TextMotionEffect,
};
use crate::{Anchor, UiColor, UiRect};

#[test]
fn test_headless_controls_behaviors_selection_and_slots() {
    let flags = ControlBehaviorFlags::CLICKABLE
        .with(ControlBehaviorFlags::HOVERABLE)
        .with(ControlBehaviorFlags::DRAGGABLE);
    assert!(flags.contains(ControlBehaviorFlags::CLICKABLE));
    assert!(!flags.contains(ControlBehaviorFlags::EDITABLE));

    // Named component slots
    let mut slots = WidgetSlotMap::default();
    let hdr = uuid::Uuid::new_v4();
    slots.set(SlotName::Header, hdr);
    assert_eq!(slots.get(&SlotName::Header), Some(hdr));

    // Shared SelectionModel: single, multi, shift-range
    let keys = vec![10u64, 20, 30, 40, 50];
    let mut sel = SelectionModel::new(SelectionMode::Multiple);
    sel.select_only(20);
    sel.select_range(&keys, &40);
    assert!(sel.is_selected(&20) && sel.is_selected(&30) && sel.is_selected(&40));
    assert!(!sel.is_selected(&10));

    // HeadlessButton: click, double-click, long-press, repeat
    let mut btn = HeadlessButton::default();
    btn.repeat_interval_s = 0.1;
    btn.long_press_threshold_s = 0.4;
    assert_eq!(btn.on_press(), vec![ButtonEvent::Pressed]);
    assert_eq!(
        btn.on_release(true),
        vec![ButtonEvent::Released, ButtonEvent::Clicked]
    );
    assert_eq!(btn.on_press(), vec![ButtonEvent::Pressed]);
    assert_eq!(
        btn.on_release(true),
        vec![ButtonEvent::Released, ButtonEvent::DoubleClicked]
    );
    btn.on_press();
    let ticks = btn.tick(0.45);
    assert!(ticks.contains(&ButtonEvent::LongPressed));
    assert!(ticks.contains(&ButtonEvent::RepeatTick));

    // HeadlessSelect: search + navigate + confirm
    let mut select = HeadlessSelect::new(
        vec![
            SelectOption {
                id: "a".into(),
                label: "Vulkan".into(),
                group: None,
                disabled: false,
                icon: None,
            },
            SelectOption {
                id: "b".into(),
                label: "Metal".into(),
                group: None,
                disabled: true,
                icon: None,
            },
            SelectOption {
                id: "c".into(),
                label: "Vulkan 1.3".into(),
                group: None,
                disabled: false,
                icon: None,
            },
        ],
        false,
    );
    select.search_query = "vul".into();
    assert_eq!(select.filtered_indices().len(), 2);
    select.navigate(1);
    assert_eq!(select.confirm_highlighted().as_deref(), Some("c"));

    // HeadlessSlider: logarithmic + step + invert
    let mut slider = HeadlessSlider::new(20.0, 20000.0, 200.0);
    slider.scale = SliderScale::Logarithmic;
    let n = slider.normalized();
    assert!(n > 0.2 && n < 0.5);
    slider.set_from_normalized(0.5);
    assert!((slider.value - 632.45).abs() < 20.0);

    // HeadlessTextInput: Unicode-safe caret, selection, password mask, undo/redo
    let mut input = HeadlessTextInput::default();
    input.max_chars = Some(12);
    input.insert_str("Ciao 🌍!");
    assert_eq!(input.char_len(), 7);
    input.selection_anchor = Some(0);
    input.caret_char = 4;
    assert_eq!(input.selected_text().as_deref(), Some("Ciao"));
    input.insert_str("Hello");
    assert_eq!(input.text, "Hello 🌍!");
    assert!(input.undo());
    assert_eq!(input.text, "Ciao 🌍!");
    assert!(input.redo());
    input.password_mask = Some('*');
    assert_eq!(input.display_text(), "********");

    // HeadlessTabs, Accordion, Stepper
    let mut tabs = HeadlessTabs {
        tab_ids: vec!["A".into(), "B".into(), "C".into()],
        active_index: 0,
        closable: true,
    };
    assert!(tabs.reorder(0, 2));
    assert_eq!(tabs.tab_ids, vec!["B", "C", "A"]);
    assert_eq!(tabs.close(2).as_deref(), Some("A"));

    let mut acc = HeadlessAccordion::default();
    acc.toggle("sec1");
    acc.toggle("sec2");
    assert!(!acc.expanded_sections.contains("sec1") && acc.expanded_sections.contains("sec2"));

    let mut stepper = HeadlessStepper {
        steps: vec![
            WizardStep {
                id: "1".into(),
                title: "Basics".into(),
                optional: false,
                status: StepStatus::Active,
            },
            WizardStep {
                id: "2".into(),
                title: "Finish".into(),
                optional: false,
                status: StepStatus::Pending,
            },
        ],
        current: 0,
    };
    assert!(stepper.next());
    assert_eq!(stepper.steps[0].status, StepStatus::Completed);
    assert_eq!(stepper.steps[1].status, StepStatus::Active);
}

#[test]
fn test_30_widget_states_and_compiled_css_stylesheet_specificity() {
    let combo = WidgetStateFlags::SELECTED
        .with(WidgetStateFlags::HOVERED)
        .with(WidgetStateFlags::COOLDOWN);
    assert!(combo.contains(WidgetStateFlags::COOLDOWN));

    let mut sheet = CompiledStyleSheet::default();
    // Low specificity: widget type only
    sheet.add_rule(
        StyleSelector {
            widget_type: Some("Button".into()),
            ..Default::default()
        },
        StateStyleOverride {
            background: Some(UiColor::rgba(0.2, 0.2, 0.2, 1.0)),
            ..Default::default()
        },
    );
    // Higher specificity: class + COOLDOWN state + Primary variant
    sheet.add_rule(
        StyleSelector {
            class_name: Some("skill-slot".into()),
            required_states: WidgetStateFlags::COOLDOWN,
            variant: Some(ControlVariant::Primary),
            size: Some(ControlSize::Medium),
            ..Default::default()
        },
        StateStyleOverride {
            background: Some(UiColor::rgba(0.1, 0.1, 0.4, 0.5)),
            opacity: Some(0.6),
            ..Default::default()
        },
    );
    let base = ResolvedVisualStyle {
        background: UiColor::BLACK,
        border_color: UiColor::WHITE,
        text_color: UiColor::WHITE,
        opacity: 1.0,
        scale: [1.0, 1.0],
        border_width: 1.0,
    };
    let resolved = sheet.resolve(
        base,
        "Button",
        Some("skill-slot"),
        None,
        combo,
        Some(ControlVariant::Primary),
        Some(ControlSize::Medium),
        None,
    );
    assert_eq!(resolved.opacity, 0.6);
}

#[test]
fn test_typography_font_atlas_bidi_wrapping_and_motion_effects() {
    let mut atlas = FontAtlasCache::new(256, 256);
    let (shaped, w1) = shape_line(&mut atlas, 0, "AVATAR", 16.0, TextDirection::Ltr);
    assert_eq!(shaped.len(), 6);
    assert!(w1 > 20.0);
    assert!(atlas.glyph_count() == 4 && atlas.cache_hits >= 2);
    assert!(atlas.pixels.iter().any(|&a| a == 255));

    // Mixed RTL Arabic + LTR digits visual BiDi reordering
    let runs = reorder_bidi_visual("مرحبا 123", TextDirection::Rtl);
    assert!(runs.len() >= 2);
    assert_eq!(runs[0].direction, TextDirection::Ltr); // Digits appear on left in RTL visual order

    // Line wrapping respects max width
    let wrapped = wrap_text(
        &mut atlas,
        0,
        "RedDragonEngine retained UI typography engine",
        16.0,
        140.0,
    );
    assert!(wrapped.len() >= 2);

    let wave = TextMotionEffect::Wave {
        amplitude_px: 4.0,
        frequency: 0.5,
        speed: 6.0,
    };
    assert!(wave.sample_offset(2, 0.25)[1].abs() > 0.01);
}

#[test]
fn test_containers_windows_dialogs_loading_timers_and_compound_shapes() {
    // ScrollView inertia + scroll_to_index + auto-hide
    let mut sv = ScrollViewState {
        content_size: [300.0, 2000.0],
        viewport_size: [300.0, 400.0],
        ..Default::default()
    };
    sv.apply_wheel(0.0, 10.0);
    sv.tick(0.016);
    assert!(sv.offset[1] > 0.0);
    sv.scroll_to_index(10, 40.0);
    assert_eq!(sv.offset[1], 400.0);

    // WindowManager: Z-order, maximize, restore, close
    let mut wm = WindowManager::default();
    wm.snap_margin_px = 8.0;
    let vp = UiRect {
        x: 0.0,
        y: 0.0,
        width: 1280.0,
        height: 720.0,
    };
    let w1 = wm.open_window(ManagedWindow {
        id: 1,
        title: "Terminal".into(),
        kind: WindowKind::Floating,
        rect: UiRect {
            x: 50.0,
            y: 50.0,
            width: 400.0,
            height: 300.0,
        },
        restore_rect: UiRect {
            x: 50.0,
            y: 50.0,
            width: 400.0,
            height: 300.0,
        },
        min_size: [200.0, 150.0],
        state: WindowState::Normal,
        z_order: 0,
        movable: true,
        resizable: true,
        closable: true,
        open: true,
    });
    wm.maximize(w1, vp);
    assert_eq!(wm.windows[0].rect.width, 1280.0);
    wm.restore(w1);
    assert_eq!(wm.windows[0].rect.width, 400.0);
    wm.close(w1);
    assert_eq!(wm.focused_window, None);

    // DialogStack focus trap & guaranteed release on Escape
    let mut focus = FocusManager::default();
    let mut dialogs = DialogStack::default();
    let dlg_id = uuid::Uuid::new_v4();
    dialogs.push(
        DialogEntry {
            widget_id: dlg_id,
            title: "Confirm".into(),
            close_on_escape: true,
            close_on_outside_click: true,
            modal: true,
        },
        &mut focus,
    );
    assert!(!focus.modal_stack.is_empty());
    assert!(dialogs.on_escape(&mut focus));
    assert!(
        focus.modal_stack.is_empty(),
        "Closed dialog must NEVER keep blocking gameplay input!"
    );

    // Tooltip auto-clamp
    let tip = TooltipController::place_in_bounds(1260.0, 700.0, 200.0, 80.0, vp);
    assert!(tip.x + tip.width <= vp.width && tip.y + tip.height <= vp.height);

    // FlipCard & MultiLayerProgress
    let mut card = FlipCardState::default();
    card.flipped = true;
    card.tick(0.5, 4.0);
    assert!(card.showing_back());

    let mut hp = MultiLayerProgress::new(100.0);
    hp.shield = 10.0;
    hp.apply_damage(35.0, 0.5);
    assert_eq!(hp.shield, 0.0);
    assert_eq!(hp.current, 75.0);
    assert!(hp.recoverable > hp.current);
    hp.tick(0.2);
    assert!(hp.delayed_trail < 100.0);

    // LoadingPipelineTracker: never fabricates percentages when total_units is None!
    let mut loader = LoadingPipelineTracker::default();
    loader.stages.push(LoadingStage {
        kind: LoadingStageKind::ShaderCompilation,
        label: "Shaders".into(),
        completed_units: 3,
        total_units: None,
        error: None,
    });
    assert_eq!(loader.deterministic_progress(), None);
    loader.stages[0].total_units = Some(6);
    assert_eq!(loader.deterministic_progress(), Some(0.5));

    // Shared Time-Domain Timer Service
    let mut timers = UiTimerService::default();
    timers.start(
        "round",
        TimeDomain::GameplayTime,
        TimerMode::Countdown { duration_s: 90 },
    );
    timers.start("race", TimeDomain::SimulationTime, TimerMode::Stopwatch);
    let done = timers.step_domain(TimeDomain::GameplayTime, 90.0);
    assert_eq!(done, vec!["round"]);
    timers.step_domain(TimeDomain::SimulationTime, 65.25);
    timers.record_lap("race");
    assert_eq!(timers.timers["race"].format_mm_ss_ms(), "01:05.250");

    // CompoundPath with hole hit-testing
    let star = ShapePathBuilder::star(50.0, 50.0, 40.0, 18.0, 5);
    assert_eq!(star.len(), 10);
    let donut_poly = CompoundPath {
        outer: vec![[0.0, 0.0], [100.0, 0.0], [100.0, 100.0], [0.0, 100.0]],
        holes: vec![vec![[30.0, 30.0], [70.0, 30.0], [70.0, 70.0], [30.0, 70.0]]],
    };
    assert!(donut_poly.hit_test_local(15.0, 15.0));
    assert!(
        !donut_poly.hit_test_local(50.0, 50.0),
        "Point inside hole must NOT hit!"
    );
}

#[test]
fn test_genre_huds_hud_layout_editor_and_media_controllers() {
    let p1 = MultiLayerProgress::new(100.0);
    let p2 = MultiLayerProgress::new(100.0);
    let fight_tree = build_fighting_hud(&p1, &p2, 99);
    assert!(fight_tree.widgets.len() >= 6);

    let fps_tree = build_fps_tps_hud(24, 30, 92.0, 50.0);
    assert!(fps_tree.widgets.len() >= 5);

    // High-Density MMO-style local HUD (36 action slots + 8 party frames + target + chat + quest + minimap)
    let mut mmo_tree = build_high_density_mmo_style_hud();
    assert!(mmo_tree.widgets.len() >= 55);
    let cmds = mmo_tree.build_draw_list(1920.0, 1080.0);
    let mut compiler = UiPaintCompiler::new();
    let stats = compiler.compile(
        &cmds,
        UiRect {
            x: 0.0,
            y: 0.0,
            width: 1920.0,
            height: 1080.0,
        },
        1,
    );
    assert!(
        stats.draw_calls <= 6,
        "High-density MMO-style HUD (56+ widgets) should coalesce to <= 6 draw calls, got {}",
        stats.draw_calls
    );

    // Live HUD Layout Editor override & reset
    let mut hud_ed = HudLayoutEditor::new("UserCustom", 8.0);
    hud_ed.set_override(
        "PlayerFrame_HP",
        HudWidgetOverride {
            rect: UiRect {
                x: 103.0,
                y: 51.0,
                width: 260.0,
                height: 24.0,
            },
            anchor: Anchor::TopLeft,
            scale: 1.1,
            opacity: 0.9,
            z_index: 20,
            visible: true,
            locked: false,
        },
    );
    assert_eq!(hud_ed.apply_to_tree(&mut mmo_tree), 1);
    let pf = mmo_tree
        .widgets
        .values()
        .find(|w| w.name == "PlayerFrame_HP")
        .unwrap();
    assert_eq!(pf.rect.x, 104.0); // Snapped to 8px grid!

    // Universal Slot / Status / SkillTree views
    let slot = UniversalSlotView {
        slot_index: 0,
        item_id: Some("Potion".into()),
        icon: None,
        quantity: 5,
        max_stack: 20,
        rarity: ItemRarity::Epic,
        durability_norm: Some(0.8),
        cooldown_remaining_s: 2.5,
        cooldown_total_s: 10.0,
        keybind_label: Some("Q".into()),
        locked: false,
        disabled: false,
    };
    assert!((slot.cooldown_fraction() - 0.25).abs() < 1e-4);
    let buff = StatusEffectView {
        id: "haste".into(),
        label: "Haste".into(),
        kind: StatusEffectKind::Buff,
        stacks: 2,
        remaining_s: 2.0,
        total_s: 15.0,
        priority: 5,
    };
    assert!(buff.is_warning_flash());
    let sk = SkillTreeNodeView {
        id: 1,
        title: "Dash".into(),
        rank: 1,
        max_rank: 3,
        state: SkillNodeState::Unlocked,
        prerequisites: vec![],
        position: [0.0, 0.0],
    };
    assert_eq!(sk.state, SkillNodeState::Unlocked);

    // Decoupled Media Controllers (Video + Music)
    let mut vid = VideoPlayerController::default();
    vid.timeline.duration_s = 10.0;
    vid.subtitles.push(SubtitleCue {
        start_s: 1.0,
        end_s: 3.0,
        text: "Engine Online".into(),
    });
    vid.play();
    vid.tick(2.0);
    assert_eq!(vid.active_subtitle(), Some("Engine Online"));
    vid.tick(9.0);
    assert_eq!(vid.status, MediaPlaybackStatus::Ended);

    let mut music = MusicPlayerController::default();
    music.playlist.push(AudioTrackMetadata {
        id: "t1".into(),
        title: "Track 1".into(),
        artist: "Composer".into(),
        cover_asset: None,
        duration_s: 180.0,
    });
    music.playlist.push(AudioTrackMetadata {
        id: "t2".into(),
        title: "Track 2".into(),
        artist: "Composer".into(),
        cover_asset: None,
        duration_s: 210.0,
    });
    music.next_track();
    assert_eq!(music.current_track().unwrap().id, "t2");
}
