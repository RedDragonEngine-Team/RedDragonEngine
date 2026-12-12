//! Mandato 50 (WS23, WS80) — 100% Game-Agnostic Parameterized UI Screen Wizards.
//!
//! Generates standard editable `UiTree` assets (`.ui.json`) for:
//! 1. Action HUD (Portrait, Trapezoidal HP Gauge + Damage Trail, 5-Segment Energy Bar, 4 Ability Slots,
//!    Target Panel, Ability Banner, Combo Counter, Quest Tracker, Interaction Prompt, Circular Minimap,
//!    and Contextual Device Prompt Strip)
//! 2. Main Menu (Continue, New Game, Load Game, Settings, Quit with hover/focus/click transitions)
//! 3. Inventory & Equipment (Grid slots with Drag & Drop, Weapon/Armor slots, Stats & Actions)
//! 4. NPC Dialogue (Dual Portraits, Speaker Header, Progressive Typewriter RichText, Branching Choices)
//! 5. Quest Journal (Quest List, Objective Steps, Rewards, Track on Map)
//! 6. Shop / Merchant, 7. Pause Menu, 8. Fullscreen World Map.
//!
//! Every generated `UiTree` is a normal declarative widget tree freely editable in **Dragon UI Designer**!

use crate::advanced_system::{
    BindingConverter, BindingTargetProperty, CanonicalUiEventType, GaugeConfig, GaugeLabelMode,
    GradientStop, HitTestVisibility, PropertyBindingSpec, TimelineProperty, UiAnimationClip,
    UiAnimationTrack, UiEventBindingAction, UiKeyframe, WidgetEventRule,
};
use crate::binding::BindingMode;
use crate::style::{StateStyleOverride, ThemeTokens};
use crate::{Anchor, UiColor, UiRect, UiTree, Widget, WidgetKind};
use serde::{Deserialize, Serialize};

/// Generic descriptor passed by `Create UI Wizard` / `Create HUD Wizard` or project data.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiScreenWizardParams {
    pub title: String,
    pub subtitle: String,
    pub theme: ThemeTokens,
    pub portrait_asset: String,
    pub skill_icons: [String; 4],
    pub skill_names: [String; 4],
    pub energy_segments: u32,
}

impl Default for UiScreenWizardParams {
    fn default() -> Self {
        Self {
            title: "ACTION PROJECT".into(),
            subtitle: "MAIN MENU".into(),
            theme: ThemeTokens::metal_anime(),
            portrait_asset: String::new(),
            skill_icons: [String::new(), String::new(), String::new(), String::new()],
            skill_names: [
                "Skill 1".into(),
                "Skill 2".into(),
                "Skill 3".into(),
                "Ultimate".into(),
            ],
            energy_segments: 5,
        }
    }
}

fn bind_one_way(target: BindingTargetProperty, path: &str) -> PropertyBindingSpec {
    PropertyBindingSpec {
        target,
        path: path.to_string(),
        mode: BindingMode::OneWay,
        converter: BindingConverter::Identity,
        fallback_text: None,
        fallback_float: None,
    }
}

fn attach_metal_button_states(w: &mut Widget, theme: &ThemeTokens) {
    w.style.chamfer = [12.0, 3.0, 12.0, 3.0];
    w.style.skew_x = -6.0;
    w.style.background = theme.surface;
    w.style.border_color = theme.border;
    w.style.border_width = 1.8;
    w.style.hover_color = Some(theme.secondary);
    w.style.state_overrides.insert(
        "Hovered".into(),
        StateStyleOverride {
            background: Some(theme.secondary),
            border_color: Some(theme.accent),
            scale: Some([1.03, 1.03]),
            border_width: Some(2.2),
            ..Default::default()
        },
    );
    w.style.state_overrides.insert(
        "Focused".into(),
        StateStyleOverride {
            border_color: Some(theme.success),
            border_width: Some(2.4),
            ..Default::default()
        },
    );
    w.style.state_overrides.insert(
        "Pressed".into(),
        StateStyleOverride {
            background: Some(theme.primary),
            border_color: Some(theme.warning),
            scale: Some([0.98, 0.98]),
            ..Default::default()
        },
    );
}

/// 1. Complete Stylized Action RPG HUD (`WS23 #1`, `WS69–WS75`).
#[inline(never)]
pub fn build_action_hud_tree(p: &UiScreenWizardParams) -> UiTree {
    let mut tree = UiTree::new();
    tree.theme_name = Some(p.theme.name.clone());
    tree.design_resolution = [1920.0, 1080.0];

    let mut root_w = Widget::new(
        "HUD_Root",
        WidgetKind::HudLayer,
        UiRect {
            x: 0.0,
            y: 0.0,
            width: 1920.0,
            height: 1080.0,
        },
    )
    .with_anchor(Anchor::Stretch)
    .with_semantic_tag("UI.Screen.HUD");
    root_w.hit_test_mode = HitTestVisibility::SelfHitTestInvisible;
    let root = tree.add_root(root_w);

    // Top-Left Protagonist Portrait (with purple angular frame & hair overflow)
    let portrait = Widget::new(
        "Hero_Portrait",
        WidgetKind::CharacterPortrait {
            portrait_asset: p.portrait_asset.clone(),
            frame_border_color: p.theme.accent,
            hair_overflow_px: 12.0,
            mood: "normal".into(),
            level_badge: Some(1),
        },
        UiRect {
            x: 18.0,
            y: 16.0,
            width: 108.0,
            height: 108.0,
        },
    )
    .with_z(25)
    .with_semantic_tag("UI.HUD.Portrait")
    .with_property_binding(bind_one_way(
        BindingTargetProperty::Subtitle,
        "Player.PortraitMood",
    ));
    tree.add_child(root, portrait);

    // Top-Left Trapezoidal Metallic Red HP Bar with Delayed Damage Trail & Critical Pulse
    let hp_cfg = GaugeConfig {
        value: 180.0,
        min: 0.0,
        max: 180.0,
        skew_x: -14.0,
        chamfer: [4.0, 2.0, 6.0, 2.0],
        fill_color: p.theme.primary,
        fill_gradient: vec![
            GradientStop::new(0.0, UiColor::rgba(0.66, 0.06, 0.16, 1.0)),
            GradientStop::new(0.55, p.theme.primary),
            GradientStop::new(1.0, UiColor::rgba(1.0, 0.34, 0.42, 1.0)),
        ],
        trail_value: Some(180.0),
        trail_color: UiColor::rgba(1.0, 0.70, 0.25, 0.95),
        critical_threshold: 0.25,
        critical_pulse_hz: 3.5,
        label_mode: GaugeLabelMode::None,
        ..GaugeConfig::default()
    };
    let mut hp_bar = Widget::new(
        "Hero_HP_Bar",
        WidgetKind::GaugeBar { config: hp_cfg },
        UiRect {
            x: 136.0,
            y: 26.0,
            width: 420.0,
            height: 26.0,
        },
    )
    .with_z(24)
    .with_binding("player.hp")
    .with_semantic_tag("UI.HUD.HealthBar")
    .with_property_binding(bind_one_way(BindingTargetProperty::Value, "Player.Health"))
    .with_property_binding(bind_one_way(
        BindingTargetProperty::MaxValue,
        "Player.MaxHealth",
    ))
    .with_property_binding(bind_one_way(
        BindingTargetProperty::TrailValue,
        "Player.HealthTrail",
    ))
    .with_property_binding(bind_one_way(
        BindingTargetProperty::ShieldValue,
        "Player.Shield",
    ));
    hp_bar.style.background = p.theme.background;
    hp_bar.style.border_color = p.theme.border;
    hp_bar.style.border_width = 2.2;
    tree.add_child(root, hp_bar);

    // Top-Left 5 Slanted Electric-Blue / Cyan Energy Segments
    let en_cfg = GaugeConfig {
        value: 100.0,
        min: 0.0,
        max: 100.0,
        segments: p.energy_segments.max(5),
        segment_gap: 5.0,
        skew_x: -11.0,
        chamfer: [2.0, 1.0, 2.0, 1.0],
        fill_color: UiColor::rgba(0.0, 0.55, 1.0, 1.0),
        fill_gradient: vec![
            GradientStop::new(0.0, UiColor::rgba(0.0, 0.55, 1.0, 1.0)),
            GradientStop::new(1.0, p.theme.success),
        ],
        trail_value: None,
        critical_threshold: 0.0,
        label_mode: GaugeLabelMode::None,
        ..GaugeConfig::default()
    };
    let mut en_bar = Widget::new(
        "Hero_Energy_Segments",
        WidgetKind::GaugeBar { config: en_cfg },
        UiRect {
            x: 132.0,
            y: 60.0,
            width: 310.0,
            height: 17.0,
        },
    )
    .with_z(24)
    .with_binding("player.energy")
    .with_semantic_tag("UI.HUD.EnergyBar")
    .with_property_binding(bind_one_way(BindingTargetProperty::Value, "Player.Energy"))
    .with_property_binding(bind_one_way(
        BindingTargetProperty::MaxValue,
        "Player.MaxEnergy",
    ));
    en_bar.style.background = UiColor::rgba(0.06, 0.09, 0.16, 0.92);
    en_bar.style.border_color = p.theme.success;
    en_bar.style.border_width = 1.4;
    tree.add_child(root, en_bar);

    // 4 Data-Driven Ability Slots below Energy Bar
    for i in 0..4 {
        let mut slot = Widget::new(
            format!("Ability_Slot_{}", i + 1),
            WidgetKind::AbilitySlot {
                slot_index: i as u32,
                ability_id: format!("ability.{}", i + 1),
                display_name: p.skill_names[i].clone(),
                icon_asset: p.skill_icons[i].clone(),
                cooldown_remaining: 0.0,
                cooldown_total: 6.0,
                energy_cost: 20.0 * (i as f32 + 1.0).min(3.0),
                action_name: format!("Ability{}", i + 1),
                ready: true,
            },
            UiRect {
                x: 132.0 + i as f32 * 64.0,
                y: 86.0,
                width: 56.0,
                height: 56.0,
            },
        )
        .with_z(24)
        .with_property_binding(bind_one_way(
            BindingTargetProperty::CooldownFrac,
            &format!("Abilities.{}.RemainingCooldown", i),
        ));
        slot.style.background = p.theme.background;
        slot.style.border_color = p.theme.accent;
        slot.style.border_width = 1.6;
        tree.add_child(root, slot);
    }

    // Top-Right Angular Gold Target Panel (visible only when `Targeting.HasTarget == true`)
    let mut tgt = Widget::new(
        "Target_Panel",
        WidgetKind::TargetPanel {
            target_name: String::new(),
            level: 1,
            portrait_asset: String::new(),
            hp: 100.0,
            max_hp: 100.0,
            trail_hp: 100.0,
            is_boss: false,
            locked_on: true,
        },
        UiRect {
            x: -346.0,
            y: 22.0,
            width: 324.0,
            height: 78.0,
        },
    )
    .with_anchor(Anchor::TopRight)
    .with_z(26)
    .with_semantic_tag("UI.HUD.TargetPanel")
    .with_property_binding(bind_one_way(
        BindingTargetProperty::Visible,
        "Targeting.HasTarget",
    ))
    .with_property_binding(bind_one_way(
        BindingTargetProperty::Text,
        "Target.DisplayName",
    ))
    .with_property_binding(bind_one_way(BindingTargetProperty::Value, "Target.Health"))
    .with_property_binding(bind_one_way(
        BindingTargetProperty::MaxValue,
        "Target.MaxHealth",
    ));
    tgt.visible = false;
    tgt.style.background = p.theme.background;
    tgt.style.border_color = p.theme.warning;
    tree.add_child(root, tgt);

    // Top-Right Slanted Purple/Black Special Ability Banner
    let mut banner = Widget::new(
        "Special_Ability_Banner",
        WidgetKind::AbilityBanner {
            ability_name: String::new(),
            input_hint: String::new(),
            accent_color: p.theme.accent,
            slide_progress: 1.0,
        },
        UiRect {
            x: -430.0,
            y: 32.0,
            width: 406.0,
            height: 66.0,
        },
    )
    .with_anchor(Anchor::TopRight)
    .with_z(38)
    .with_semantic_tag("UI.HUD.AbilityBanner")
    .with_property_binding(bind_one_way(
        BindingTargetProperty::Visible,
        "Combat.BannerActive",
    ))
    .with_property_binding(bind_one_way(
        BindingTargetProperty::Text,
        "Combat.BannerTitle",
    ))
    .with_property_binding(bind_one_way(
        BindingTargetProperty::Subtitle,
        "Combat.BannerHint",
    ));
    banner.visible = false;
    tree.add_child(root, banner);

    // Active Quest Tracker
    let mut qtrack = Widget::new(
        "Active_Quest_Tracker",
        WidgetKind::QuestTracker {
            quest_title: String::new(),
            category: "MISSIONE".into(),
            objectives: Vec::new(),
        },
        UiRect {
            x: -346.0,
            y: 114.0,
            width: 324.0,
            height: 112.0,
        },
    )
    .with_anchor(Anchor::TopRight)
    .with_z(22)
    .with_semantic_tag("UI.HUD.QuestTracker")
    .with_property_binding(bind_one_way(BindingTargetProperty::Text, "Quest.Title"))
    .with_property_binding(bind_one_way(
        BindingTargetProperty::CollectionItems,
        "Quest.ActiveObjectives",
    ));
    qtrack.style.background = UiColor::rgba(0.06, 0.06, 0.10, 0.86);
    qtrack.style.border_color = p.theme.border;
    tree.add_child(root, qtrack);

    // Combo Counter
    let combo = Widget::new(
        "Combo_Counter",
        WidgetKind::ComboCounter {
            hits: 0,
            rank_label: String::new(),
            timer_frac: 1.0,
        },
        UiRect {
            x: -220.0,
            y: 244.0,
            width: 196.0,
            height: 64.0,
        },
    )
    .with_anchor(Anchor::TopRight)
    .with_z(25)
    .with_property_binding(bind_one_way(BindingTargetProperty::Value, "Combat.ComboHits"))
    .with_property_binding(bind_one_way(BindingTargetProperty::Text, "Combat.ComboRank"));
    tree.add_child(root, combo);

    // Bottom-Left Circular GIS Vector Minimap (`WS72`, matches ref_01..05.jpg!)
    let mut minimap = Widget::new(
        "City_Circular_Minimap",
        WidgetKind::Minimap {
            zoom: 1.0,
            show_player_arrow: true,
            show_grid: false,
            radar_color: p.theme.success,
        },
        UiRect {
            x: 24.0,
            y: -224.0,
            width: 200.0,
            height: 200.0,
        },
    )
    .with_anchor(Anchor::BottomLeft)
    .with_z(24)
    .with_semantic_tag("UI.HUD.Minimap");
    minimap.style.border_color = UiColor::rgba(0.08, 0.09, 0.12, 1.0);
    minimap.style.border_width = 3.0;
    tree.add_child(root, minimap);

    // District / Street Name Label above Minimap
    let mut loc_lbl = Widget::new(
        "District_Label",
        WidgetKind::Text {
            content: String::new(),
            font_size: 13.5,
            color: p.theme.warning,
        },
        UiRect {
            x: 28.0,
            y: -252.0,
            width: 260.0,
            height: 22.0,
        },
    )
    .with_anchor(Anchor::BottomLeft)
    .with_z(24)
    .with_property_binding(bind_one_way(
        BindingTargetProperty::Text,
        "Location.DisplayLabel",
    ));
    loc_lbl.style.shadow_enabled = true;
    tree.add_child(root, loc_lbl);

    // Bottom-Center Contextual Interaction Prompt with Hold Ring
    let mut iprompt = Widget::new(
        "Contextual_Interaction_Prompt",
        WidgetKind::InteractionPrompt {
            action_name: "Interact".into(),
            key_glyph: String::new(),
            label: String::new(),
            hold_progress: 0.0,
            secondary_options: Vec::new(),
        },
        UiRect {
            x: 0.0,
            y: -146.0,
            width: 310.0,
            height: 46.0,
        },
    )
    .with_anchor(Anchor::BottomCenter)
    .with_z(32)
    .with_semantic_tag("UI.HUD.InteractionPrompt")
    .with_property_binding(bind_one_way(
        BindingTargetProperty::Visible,
        "Interaction.Available",
    ))
    .with_property_binding(bind_one_way(
        BindingTargetProperty::Text,
        "Interaction.CurrentActionLabel",
    ));
    iprompt.visible = false;
    iprompt.style.background = UiColor::rgba(0.06, 0.06, 0.10, 0.92);
    iprompt.style.border_color = p.theme.success;
    tree.add_child(root, iprompt);

    // Bottom-Right Dynamic Device-Aware Controls Prompt (`WS75`, matches ref_05.jpg!)
    let mut controls = Widget::new(
        "Contextual_Controls_List",
        WidgetKind::RichText {
            content: "[action:Attack] Attacco   [action:HeavyAttack] Combo   [action:Dodge] Schivata\n[action:LockOn] Aggancio   [action:SwitchTarget] Cambio   [action:Inventory] Inv   [action:Map] Mappa".into(),
            font_size: 12.5,
            color: p.theme.text_primary,
            highlight_color: p.theme.success,
        },
        UiRect {
            x: -450.0,
            y: -74.0,
            width: 428.0,
            height: 56.0,
        },
    )
    .with_anchor(Anchor::BottomRight)
    .with_z(23)
    .with_semantic_tag("UI.HUD.ControlPrompts");
    controls.hit_test_mode = HitTestVisibility::HitTestInvisible;
    tree.add_child(root, controls);

    // Built-in Banner Slide-In Keyframe Animation Clip (`WS13`)
    tree.animations.insert(
        "AbilityBannerEnter".into(),
        UiAnimationClip {
            name: "AbilityBannerEnter".into(),
            duration_s: 0.28,
            delay_s: 0.0,
            looping: false,
            ping_pong: false,
            tracks: vec![UiAnimationTrack {
                widget_name: "Special_Ability_Banner".into(),
                property: TimelineProperty::PosX,
                keyframes: vec![
                    UiKeyframe {
                        time_s: 0.0,
                        value: 140.0,
                        curve: crate::advanced_system::CurveMode::default(),
                        notify_event: None,
                    },
                    UiKeyframe {
                        time_s: 0.28,
                        value: 0.0,
                        curve: crate::advanced_system::CurveMode::default(),
                        notify_event: None,
                    },
                ],
            }],
        },
    );

    tree
}

/// 2. Complete Main Menu (`WS23 #2`, `WS74`).
#[inline(never)]
pub fn build_main_menu_tree(p: &UiScreenWizardParams) -> UiTree {
    let mut tree = UiTree::new();
    tree.theme_name = Some(p.theme.name.clone());
    tree.design_resolution = [1920.0, 1080.0];

    let root = tree.add_root(
        Widget::new(
            "MainMenu_Root",
            WidgetKind::Canvas,
            UiRect {
                x: 0.0,
                y: 0.0,
                width: 1920.0,
                height: 1080.0,
            },
        )
        .with_anchor(Anchor::Stretch)
        .with_semantic_tag("UI.Screen.MainMenu"),
    );

    let mut card = Widget::new(
        "MainMenu_Card",
        WidgetKind::Panel { title: None },
        UiRect {
            x: 96.0,
            y: 0.0,
            width: 460.0,
            height: 540.0,
        },
    )
    .with_anchor(Anchor::CenterLeft)
    .with_z(40);
    card.style.chamfer = [24.0, 6.0, 24.0, 6.0];
    card.style.background = p.theme.background;
    card.style.border_color = p.theme.accent;
    card.style.border_width = 2.4;
    card.style.shadow_enabled = true;
    let card_id = tree.add_child(root, card);

    tree.add_child(
        card_id,
        Widget::new(
            "Menu_Title",
            WidgetKind::Text {
                content: p.title.clone(),
                font_size: 30.0,
                color: p.theme.text_primary,
            },
            UiRect {
                x: 34.0,
                y: 36.0,
                width: 392.0,
                height: 40.0,
            },
        )
        .with_z(42),
    );
    tree.add_child(
        card_id,
        Widget::new(
            "Menu_Subtitle",
            WidgetKind::Text {
                content: p.subtitle.clone(),
                font_size: 14.0,
                color: p.theme.warning,
            },
            UiRect {
                x: 36.0,
                y: 78.0,
                width: 390.0,
                height: 22.0,
            },
        )
        .with_z(42),
    );

    for (idx, (id, label, hook)) in [
        ("Btn_Continue", "CONTINUA", "ui.menu.continue"),
        ("Btn_NewGame", "NUOVA PARTITA", "ui.menu.new_game"),
        ("Btn_LoadGame", "CARICA PARTITA", "ui.menu.load_game"),
        ("Btn_Settings", "IMPOSTAZIONI", "ui.menu.settings"),
        ("Btn_Quit", "ESCI", "ui.menu.quit"),
    ]
    .iter()
    .enumerate()
    {
        let mut btn = Widget::new(
            *id,
            WidgetKind::Button {
                label: (*label).into(),
                on_click_hook: (*hook).into(),
            },
            UiRect {
                x: 38.0,
                y: 132.0 + idx as f32 * 72.0,
                width: 380.0,
                height: 52.0,
            },
        )
        .with_z(44);
        attach_metal_button_states(&mut btn, &p.theme);
        btn.event_rules.push(WidgetEventRule {
            event_type: CanonicalUiEventType::OnHoverStart,
            capture_phase: false,
            actions: vec![UiEventBindingAction::PlayAudioCue {
                cue_id: "ui_hover".into(),
            }],
        });
        tree.add_child(card_id, btn);
    }

    tree
}

/// 3. Complete Inventory & Equipment Screen (`WS23 #3`, `WS64`, `WS74`).
#[inline(never)]
pub fn build_inventory_tree(p: &UiScreenWizardParams) -> UiTree {
    let mut tree = UiTree::new();
    tree.theme_name = Some(p.theme.name.clone());
    tree.design_resolution = [1920.0, 1080.0];

    let mut modal = Widget::new(
        "Inventory_Modal",
        WidgetKind::Modal {
            title: "INVENTARIO & EQUIPAGGIAMENTO".into(),
            backdrop_opacity: 0.62,
        },
        UiRect {
            x: 0.0,
            y: 0.0,
            width: 1020.0,
            height: 640.0,
        },
    )
    .with_anchor(Anchor::Center)
    .with_z(60)
    .with_semantic_tag("UI.Screen.Inventory");
    modal.style.chamfer = [20.0, 6.0, 20.0, 6.0];
    modal.style.background = p.theme.background;
    modal.style.border_color = p.theme.accent;
    modal.style.border_width = 2.2;
    let root = tree.add_root(modal);

    let grid = tree.add_child(
        root,
        Widget::new(
            "Inventory_Grid",
            WidgetKind::GridPanel {
                columns: 5,
                spacing: 10.0,
            },
            UiRect {
                x: 32.0,
                y: 64.0,
                width: 440.0,
                height: 360.0,
            },
        )
        .with_z(62),
    );
    for i in 0..20u32 {
        let mut slot = Widget::new(
            format!("Inv_Slot_{}", i),
            WidgetKind::Slot {
                slot_index: i,
                item_id: None,
                count: 0,
                icon: None,
            },
            UiRect {
                x: 0.0,
                y: 0.0,
                width: 76.0,
                height: 76.0,
            },
        )
        .with_z(63);
        slot.style.chamfer = [6.0, 2.0, 6.0, 2.0];
        slot.style.background = p.theme.surface;
        slot.style.border_color = p.theme.border;
        tree.add_child(grid, slot);
    }

    // Equipment Slots (Weapon + Gear)
    for (ei, sname) in ["Equip_PrimaryWeapon", "Equip_Accessory", "Equip_Armor"]
        .iter()
        .enumerate()
    {
        let mut eq = Widget::new(
            *sname,
            WidgetKind::Slot {
                slot_index: 100 + ei as u32,
                item_id: None,
                count: 0,
                icon: None,
            },
            UiRect {
                x: 520.0 + ei as f32 * 108.0,
                y: 80.0,
                width: 92.0,
                height: 92.0,
            },
        )
        .with_z(63)
        .with_semantic_tag("UI.Slot.Equipment");
        eq.style.chamfer = [10.0, 3.0, 10.0, 3.0];
        eq.style.background = p.theme.surface;
        eq.style.border_color = p.theme.warning;
        tree.add_child(root, eq);
    }

    tree.add_child(
        root,
        Widget::new(
            "Selected_Item_Details",
            WidgetKind::RichText {
                content: "Trascina un oggetto sugli slot equipaggiamento oppure selezionalo.".into(),
                font_size: 14.0,
                color: p.theme.text_primary,
                highlight_color: p.theme.warning,
            },
            UiRect {
                x: 520.0,
                y: 204.0,
                width: 460.0,
                height: 220.0,
            },
        )
        .with_z(63)
        .with_property_binding(bind_one_way(
            BindingTargetProperty::Text,
            "Inventory.SelectedDescription",
        )),
    );

    for (bi, (id, lbl, hook)) in [
        ("Btn_EquipUse", "EQUIPAGGIA / USA", "ui.inventory.use_selected"),
        ("Btn_CloseInv", "CHIUDI [ESC]", "ui.inventory.close"),
    ]
    .iter()
    .enumerate()
    {
        let mut btn = Widget::new(
            *id,
            WidgetKind::Button {
                label: (*lbl).into(),
                on_click_hook: (*hook).into(),
            },
            UiRect {
                x: 520.0 + bi as f32 * 236.0,
                y: 556.0,
                width: 220.0,
                height: 46.0,
            },
        )
        .with_z(64);
        attach_metal_button_states(&mut btn, &p.theme);
        tree.add_child(root, btn);
    }

    tree
}

/// 4. Complete NPC Dialogue Screen (`WS23 #4`, `WS32`, `WS73`).
#[inline(never)]
pub fn build_npc_dialogue_tree(p: &UiScreenWizardParams) -> UiTree {
    let mut tree = UiTree::new();
    tree.theme_name = Some(p.theme.name.clone());
    tree.design_resolution = [1920.0, 1080.0];

    let mut root_w = Widget::new(
        "Dialogue_Root",
        WidgetKind::Canvas,
        UiRect {
            x: 0.0,
            y: 0.0,
            width: 1920.0,
            height: 1080.0,
        },
    )
    .with_anchor(Anchor::Stretch)
    .with_semantic_tag("UI.Screen.NpcDialogue");
    root_w.hit_test_mode = HitTestVisibility::SelfHitTestInvisible;
    let root = tree.add_root(root_w);

    let mut panel = Widget::new(
        "Main_Dialogue_Panel",
        WidgetKind::DialoguePanel {
            speaker_name: "Interlocutore".into(),
            speaker_title: String::new(),
            protagonist_portrait: p.portrait_asset.clone(),
            speaker_portrait: String::new(),
            rich_text: String::new(),
            visible_chars: 0,
            choices: Vec::new(),
            selected_choice: 0,
            template_variant: "metal_anime".into(),
        },
        UiRect {
            x: 0.0,
            y: -276.0,
            width: 1180.0,
            height: 248.0,
        },
    )
    .with_anchor(Anchor::BottomCenter)
    .with_z(70)
    .with_property_binding(bind_one_way(
        BindingTargetProperty::Subtitle,
        "Dialogue.SpeakerName",
    ))
    .with_property_binding(bind_one_way(BindingTargetProperty::Text, "Dialogue.Text"));
    panel.style.chamfer = [22.0, 6.0, 22.0, 6.0];
    panel.style.background = UiColor::rgba(0.06, 0.06, 0.10, 0.96);
    panel.style.border_color = p.theme.accent;
    panel.style.border_width = 2.4;
    tree.add_child(root, panel);

    tree
}

/// 5. Complete Quest Journal Screen (`WS23 #5`, `WS55`, `WS74`).
#[inline(never)]
pub fn build_quest_journal_tree(p: &UiScreenWizardParams) -> UiTree {
    let mut tree = UiTree::new();
    tree.theme_name = Some(p.theme.name.clone());
    tree.design_resolution = [1920.0, 1080.0];

    let mut modal = Widget::new(
        "QuestJournal_Modal",
        WidgetKind::Modal {
            title: "DIARIO DELLE MISSIONI".into(),
            backdrop_opacity: 0.62,
        },
        UiRect {
            x: 0.0,
            y: 0.0,
            width: 980.0,
            height: 620.0,
        },
    )
    .with_anchor(Anchor::Center)
    .with_z(60)
    .with_semantic_tag("UI.Screen.QuestJournal");
    modal.style.chamfer = [20.0, 6.0, 20.0, 6.0];
    modal.style.background = p.theme.background;
    modal.style.border_color = p.theme.warning;
    modal.style.border_width = 2.2;
    let root = tree.add_root(modal);

    let mut qlist = Widget::new(
        "Quest_List",
        WidgetKind::ListView {
            items: Vec::new(),
            selected_index: 0,
            on_select_hook: "ui.quest.select".into(),
        },
        UiRect {
            x: 28.0,
            y: 62.0,
            width: 340.0,
            height: 480.0,
        },
    )
    .with_z(62)
    .with_property_binding(bind_one_way(
        BindingTargetProperty::CollectionItems,
        "Quest.AllEntries",
    ));
    qlist.style.background = p.theme.surface;
    qlist.style.border_color = p.theme.border;
    tree.add_child(root, qlist);

    let mut detail = Widget::new(
        "Selected_Quest_Objectives",
        WidgetKind::QuestTracker {
            quest_title: "Missione Selezionata".into(),
            category: "PRINCIPALE".into(),
            objectives: Vec::new(),
        },
        UiRect {
            x: 392.0,
            y: 62.0,
            width: 556.0,
            height: 420.0,
        },
    )
    .with_z(62)
    .with_property_binding(bind_one_way(BindingTargetProperty::Text, "Quest.Title"))
    .with_property_binding(bind_one_way(
        BindingTargetProperty::CollectionItems,
        "Quest.ActiveObjectives",
    ));
    detail.style.background = p.theme.surface;
    detail.style.border_color = p.theme.accent;
    tree.add_child(root, detail);

    let mut btn_close = Widget::new(
        "Btn_CloseJournal",
        WidgetKind::Button {
            label: "CHIUDI DIARIO [ESC]".into(),
            on_click_hook: "ui.quest.close".into(),
        },
        UiRect {
            x: 708.0,
            y: 548.0,
            width: 240.0,
            height: 46.0,
        },
    )
    .with_z(64);
    attach_metal_button_states(&mut btn_close, &p.theme);
    tree.add_child(root, btn_close);

    tree
}

/// 6. Complete Merchant Shop Screen (`WS65`, `WS74`).
#[inline(never)]
pub fn build_shop_tree(p: &UiScreenWizardParams) -> UiTree {
    let mut tree = UiTree::new();
    tree.theme_name = Some(p.theme.name.clone());
    tree.design_resolution = [1920.0, 1080.0];

    let mut modal = Widget::new(
        "Shop_Modal",
        WidgetKind::Modal {
            title: "NEGOZIO & SERVIZI".into(),
            backdrop_opacity: 0.62,
        },
        UiRect {
            x: 0.0,
            y: 0.0,
            width: 920.0,
            height: 580.0,
        },
    )
    .with_anchor(Anchor::Center)
    .with_z(65)
    .with_semantic_tag("UI.Screen.Shop");
    modal.style.chamfer = [20.0, 6.0, 20.0, 6.0];
    modal.style.background = p.theme.background;
    modal.style.border_color = p.theme.accent;
    modal.style.border_width = 2.2;
    let root = tree.add_root(modal);

    tree.add_child(
        root,
        Widget::new(
            "Shop_Wallet_Text",
            WidgetKind::Text {
                content: "Crediti: 0".into(),
                font_size: 16.0,
                color: p.theme.warning,
            },
            UiRect {
                x: 680.0,
                y: 22.0,
                width: 210.0,
                height: 26.0,
            },
        )
        .with_z(66)
        .with_property_binding(bind_one_way(BindingTargetProperty::Text, "Shop.WalletLabel")),
    );

    let mut catalog = Widget::new(
        "Shop_Catalog_List",
        WidgetKind::ListView {
            items: Vec::new(),
            selected_index: 0,
            on_select_hook: "ui.shop.select".into(),
        },
        UiRect {
            x: 28.0,
            y: 66.0,
            width: 520.0,
            height: 430.0,
        },
    )
    .with_z(66)
    .with_property_binding(bind_one_way(
        BindingTargetProperty::CollectionItems,
        "Shop.Items",
    ));
    catalog.style.background = p.theme.surface;
    catalog.style.border_color = p.theme.border;
    tree.add_child(root, catalog);

    for (bi, (id, lbl, hook)) in [
        ("Btn_ShopBuy", "ACQUISTA", "ui.shop.buy"),
        ("Btn_ShopSell", "VENDI SELEZIONATO", "ui.shop.sell"),
        ("Btn_ShopClose", "CHIUDI [ESC]", "ui.shop.close"),
    ]
    .iter()
    .enumerate()
    {
        let mut btn = Widget::new(
            *id,
            WidgetKind::Button {
                label: (*lbl).into(),
                on_click_hook: (*hook).into(),
            },
            UiRect {
                x: 580.0,
                y: 120.0 + bi as f32 * 70.0,
                width: 300.0,
                height: 48.0,
            },
        )
        .with_z(67);
        attach_metal_button_states(&mut btn, &p.theme);
        tree.add_child(root, btn);
    }

    tree
}

/// 7. Fullscreen Interactive World Map Screen (`WS63`, `WS72`).
#[inline(never)]
pub fn build_world_map_tree(p: &UiScreenWizardParams) -> UiTree {
    let mut tree = UiTree::new();
    tree.theme_name = Some(p.theme.name.clone());
    tree.design_resolution = [1920.0, 1080.0];

    let mut modal = Widget::new(
        "WorldMap_Modal",
        WidgetKind::Modal {
            title: "MAPPA GENERALE".into(),
            backdrop_opacity: 0.72,
        },
        UiRect {
            x: 0.0,
            y: 0.0,
            width: 1480.0,
            height: 860.0,
        },
    )
    .with_anchor(Anchor::Center)
    .with_z(68)
    .with_semantic_tag("UI.Screen.WorldMap");
    modal.style.chamfer = [20.0, 6.0, 20.0, 6.0];
    modal.style.background = p.theme.background;
    modal.style.border_color = p.theme.success;
    modal.style.border_width = 2.2;
    let root = tree.add_root(modal);

    let mut wmap = Widget::new(
        "Cartographic_WorldMap",
        WidgetKind::WorldMap {
            zoom: 1.0,
            pan_xz: [0.0, 0.0],
            show_street_names: true,
            show_legend: true,
        },
        UiRect {
            x: 24.0,
            y: 48.0,
            width: 1432.0,
            height: 788.0,
        },
    )
    .with_z(69);
    wmap.style.background = UiColor::rgba(0.07, 0.09, 0.12, 0.98);
    wmap.style.border_color = p.theme.border;
    tree.add_child(root, wmap);

    let mut btn_close = Widget::new(
        "Btn_CloseWorldMap",
        WidgetKind::Button {
            label: "CHIUDI MAPPA [M / ESC]".into(),
            on_click_hook: "ui.map.close".into(),
        },
        UiRect {
            x: 1216.0,
            y: 10.0,
            width: 240.0,
            height: 32.0,
        },
    )
    .with_z(70);
    attach_metal_button_states(&mut btn_close, &p.theme);
    tree.add_child(root, btn_close);

    tree
}

/// 8. Complete Pause Menu (`WS74`).
#[inline(never)]
pub fn build_pause_menu_tree(p: &UiScreenWizardParams) -> UiTree {
    let mut tree = UiTree::new();
    tree.theme_name = Some(p.theme.name.clone());
    tree.design_resolution = [1920.0, 1080.0];

    let mut modal = Widget::new(
        "Pause_Modal",
        WidgetKind::Modal {
            title: "PAUSA".into(),
            backdrop_opacity: 0.65,
        },
        UiRect {
            x: 0.0,
            y: 0.0,
            width: 480.0,
            height: 490.0,
        },
    )
    .with_anchor(Anchor::Center)
    .with_z(80)
    .with_semantic_tag("UI.Screen.Pause");
    modal.style.chamfer = [22.0, 6.0, 22.0, 6.0];
    modal.style.background = p.theme.background;
    modal.style.border_color = p.theme.accent;
    modal.style.border_width = 2.4;
    let root = tree.add_root(modal);

    for (idx, (id, lbl, hook)) in [
        ("Btn_PauseResume", "RIPRENDI PARTITA", "ui.pause.resume"),
        ("Btn_PauseSave", "SALVA PARTITA [F5]", "ui.pause.save"),
        ("Btn_PauseLoad", "CARICA PARTITA [F9]", "ui.pause.load"),
        ("Btn_PauseInventory", "INVENTARIO [I]", "ui.pause.inventory"),
        ("Btn_PauseMainMenu", "MENU PRINCIPALE", "ui.pause.main_menu"),
    ]
    .iter()
    .enumerate()
    {
        let mut btn = Widget::new(
            *id,
            WidgetKind::Button {
                label: (*lbl).into(),
                on_click_hook: (*hook).into(),
            },
            UiRect {
                x: 50.0,
                y: 78.0 + idx as f32 * 74.0,
                width: 380.0,
                height: 52.0,
            },
        )
        .with_z(82);
        attach_metal_button_states(&mut btn, &p.theme);
        tree.add_child(root, btn);
    }

    tree
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dragon_ui::DragonUiRuntime;

    #[test]
    fn all_five_plus_authored_screens_roundtrip_modify_and_execute_without_rust_changes() {
        std::thread::Builder::new()
            .stack_size(16 * 1024 * 1024)
            .spawn(|| {
                let params = UiScreenWizardParams::default();
                let screens = [
                    ("HUD", build_action_hud_tree(&params)),
                    ("MainMenu", build_main_menu_tree(&params)),
                    ("Inventory", build_inventory_tree(&params)),
                    ("NpcDialogue", build_npc_dialogue_tree(&params)),
                    ("QuestJournal", build_quest_journal_tree(&params)),
                    ("Shop", build_shop_tree(&params)),
                    ("WorldMap", build_world_map_tree(&params)),
                ];

                let mut rt = DragonUiRuntime::new();
                for (name, tree) in screens {
                    let json_str = serde_json::to_string_pretty(&tree).expect("serialize screen");
                    let mut reloaded: UiTree =
                        serde_json::from_str(&json_str).expect("deserialize screen");
                    if let Some(first_w) = reloaded.widgets.values_mut().next() {
                        first_w.style.opacity = 0.98;
                    }
                    let json_edited = serde_json::to_string_pretty(&reloaded).unwrap();
                    let final_tree: UiTree = serde_json::from_str(&json_edited).unwrap();
                    let cmds = final_tree.build_draw_list(1920.0, 1080.0);
                    assert!(
                        cmds.len() >= 2,
                        "Screen {} must emit real draw commands",
                        name
                    );
                    if name == "HUD" {
                        rt.set_hud_tree(final_tree);
                    } else {
                        rt.register_screen(name, final_tree);
                    }
                }
                rt.tick(0.016);
                let composite = rt.build_draw_list(1920.0, 1080.0);
                assert!(composite.len() >= 8);
            })
            .unwrap()
            .join()
            .unwrap();
    }
}
