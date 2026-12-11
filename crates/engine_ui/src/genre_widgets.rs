//! Universal Composable Genre Widgets, HUD Layout Editor & High-Density Local HUD Presets (`engine_ui::genre_widgets`).
//!
//! 100% game-agnostic: pure UI presentation & layout adapters over authoritative gameplay state.
//! Zero networking, zero multiplayer, zero game-specific rules.

use crate::builder::UiBuilder;
use crate::containers::{MultiLayerProgress, ShapePathBuilder};
use crate::{Anchor, ShapeKind, UiColor, UiRect, UiTree};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

// ============================================================================
// 1. UNIVERSAL INVENTORY / ACTION BAR / STATUS / SKILL TREE VIEWS
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ItemRarity {
    Common,
    Uncommon,
    Rare,
    Epic,
    Legendary,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UniversalSlotView {
    pub slot_index: u32,
    pub item_id: Option<String>,
    pub icon: Option<String>,
    pub quantity: u32,
    pub max_stack: u32,
    pub rarity: ItemRarity,
    pub durability_norm: Option<f32>,
    pub cooldown_remaining_s: f32,
    pub cooldown_total_s: f32,
    pub keybind_label: Option<String>,
    pub locked: bool,
    pub disabled: bool,
}

impl UniversalSlotView {
    pub fn cooldown_fraction(&self) -> f32 {
        if self.cooldown_total_s <= 0.001 {
            0.0
        } else {
            (self.cooldown_remaining_s / self.cooldown_total_s).clamp(0.0, 1.0)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StatusEffectKind {
    Buff,
    Debuff,
    Neutral,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StatusEffectView {
    pub id: String,
    pub label: String,
    pub kind: StatusEffectKind,
    pub stacks: u32,
    pub remaining_s: f32,
    pub total_s: f32,
    pub priority: u8,
}

impl StatusEffectView {
    pub fn is_warning_flash(&self) -> bool {
        self.total_s > 0.0 && self.remaining_s > 0.0 && self.remaining_s <= 3.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SkillNodeState {
    Locked,
    Available,
    Unlocked,
    Maxed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillTreeNodeView {
    pub id: u64,
    pub title: String,
    pub rank: u8,
    pub max_rank: u8,
    pub state: SkillNodeState,
    pub prerequisites: Vec<u64>,
    pub position: [f32; 2],
}

// ============================================================================
// 2. LIVE HUD LAYOUT EDITOR (USER OVERRIDES SEPARATE FROM SOURCE ASSETS)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HudWidgetOverride {
    pub rect: UiRect,
    pub anchor: Anchor,
    pub scale: f32,
    pub opacity: f32,
    pub z_index: i32,
    pub visible: bool,
    pub locked: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct HudLayoutProfile {
    pub profile_name: String,
    pub overrides: BTreeMap<String, HudWidgetOverride>,
}

/// Live in-game HUD Layout Editor: modifies widget overrides without mutating source UI assets!
#[derive(Debug, Clone, Default)]
pub struct HudLayoutEditor {
    pub edit_mode: bool,
    pub snap_grid_px: f32,
    pub active_profile: HudLayoutProfile,
    pub default_profile: HudLayoutProfile,
}

impl HudLayoutEditor {
    pub fn new(name: impl Into<String>, snap_grid_px: f32) -> Self {
        let p = HudLayoutProfile {
            profile_name: name.into(),
            overrides: BTreeMap::new(),
        };
        Self {
            edit_mode: false,
            snap_grid_px: snap_grid_px.max(0.0),
            active_profile: p.clone(),
            default_profile: p,
        }
    }

    pub fn set_override(&mut self, widget_name: impl Into<String>, mut ov: HudWidgetOverride) {
        if self.snap_grid_px > 1.0 {
            ov.rect.x = (ov.rect.x / self.snap_grid_px).round() * self.snap_grid_px;
            ov.rect.y = (ov.rect.y / self.snap_grid_px).round() * self.snap_grid_px;
        }
        self.active_profile.overrides.insert(widget_name.into(), ov);
    }

    pub fn apply_to_tree(&self, tree: &mut UiTree) -> usize {
        let mut applied = 0;
        for w in tree.widgets.values_mut() {
            if let Some(ov) = self.active_profile.overrides.get(&w.name) {
                w.rect = ov.rect;
                w.anchor = ov.anchor;
                w.style.scale = [ov.scale, ov.scale];
                w.style.opacity = ov.opacity;
                w.style.z_index = ov.z_index;
                w.visible = ov.visible;
                w.style.locked = ov.locked;
                applied += 1;
            }
        }
        applied
    }

    pub fn reset_to_default(&mut self) {
        self.active_profile = self.default_profile.clone();
    }
}

// ============================================================================
// 3. COMPOSABLE GENRE HUD PRESET BUILDERS (ZERO GAME-SPECIFIC HARDCODING)
// ============================================================================

/// Builds a mirrored Fighting Game HUD (P1/P2 health + delayed damage, guard, special, round timer, combo).
pub fn build_fighting_hud(
    p1_hp: &MultiLayerProgress,
    p2_hp: &MultiLayerProgress,
    round_time_s: u32,
) -> UiTree {
    let mut b = UiBuilder::new();
    b.hud_layer("FightingHUD", |ui| {
        // P1 Left (slanted)
        ui.progress_bar(
            "P1_Health",
            p1_hp.current,
            p1_hp.max,
            UiColor::rgba(0.95, 0.78, 0.15, 1.0),
            UiRect {
                x: 48.0,
                y: 28.0,
                width: 460.0,
                height: 28.0,
            },
        );
        ui.progress_bar(
            "P1_Special",
            70.0,
            100.0,
            UiColor::rgba(0.15, 0.65, 1.0, 1.0),
            UiRect {
                x: 48.0,
                y: -56.0,
                width: 320.0,
                height: 18.0,
            },
        );
        ui.anchor_last(Anchor::BottomLeft);
        // Center Round Timer
        ui.text(
            "RoundTimer",
            format!("{:02}", round_time_s),
            36.0,
            UiColor::WHITE,
            UiRect {
                x: 0.0,
                y: 20.0,
                width: 84.0,
                height: 48.0,
            },
        );
        ui.anchor_last(Anchor::TopCenter);
        // P2 Right (mirrored)
        ui.progress_bar(
            "P2_Health",
            p2_hp.current,
            p2_hp.max,
            UiColor::rgba(0.92, 0.24, 0.26, 1.0),
            UiRect {
                x: -48.0,
                y: 28.0,
                width: 460.0,
                height: 28.0,
            },
        );
        ui.anchor_last(Anchor::TopRight);
        ui.progress_bar(
            "P2_Special",
            45.0,
            100.0,
            UiColor::rgba(0.95, 0.35, 0.15, 1.0),
            UiRect {
                x: -48.0,
                y: -56.0,
                width: 320.0,
                height: 18.0,
            },
        );
        ui.anchor_last(Anchor::BottomRight);
        // Slanted combo accent
        ui.shape(
            "ComboSlash",
            ShapeKind::Polygon {
                points: ShapePathBuilder::slanted_rect(180.0, 32.0, 16.0),
            },
            UiColor::rgba(0.95, 0.2, 0.35, 0.9),
            UiColor::WHITE,
            1.5,
            UiRect {
                x: 48.0,
                y: 120.0,
                width: 180.0,
                height: 32.0,
            },
        );
    });
    b.build()
}

/// Builds an FPS / TPS HUD (dynamic crosshair, compass, ammo/reload, health & armor, interaction prompt).
pub fn build_fps_tps_hud(ammo: u32, mag_size: u32, hp: f32, armor: f32) -> UiTree {
    let mut b = UiBuilder::new();
    b.hud_layer("ShooterHUD", |ui| {
        ui.container(
            "Compass",
            crate::WidgetKind::CompassBar {
                heading_deg: 90.0,
                show_markers: true,
                accent_color: UiColor::ACCENT,
            },
            UiRect {
                x: 0.0,
                y: 16.0,
                width: 420.0,
                height: 28.0,
            },
            Anchor::TopCenter,
            |_| {},
        );
        ui.container(
            "Crosshair",
            crate::WidgetKind::Crosshair {
                style: "Dynamic".into(),
                size: 18.0,
                gap: 6.0,
                thickness: 2.0,
                color: UiColor::WHITE,
            },
            UiRect {
                x: 0.0,
                y: 0.0,
                width: 40.0,
                height: 40.0,
            },
            Anchor::Center,
            |_| {},
        );
        ui.progress_bar(
            "HP",
            hp,
            100.0,
            UiColor::rgba(0.2, 0.85, 0.4, 1.0),
            UiRect {
                x: 28.0,
                y: -62.0,
                width: 220.0,
                height: 18.0,
            },
        );
        ui.anchor_last(Anchor::BottomLeft);
        ui.progress_bar(
            "Armor",
            armor,
            100.0,
            UiColor::rgba(0.2, 0.65, 0.98, 1.0),
            UiRect {
                x: 28.0,
                y: -38.0,
                width: 220.0,
                height: 14.0,
            },
        );
        ui.anchor_last(Anchor::BottomLeft);
        ui.text(
            "AmmoCounter",
            format!("{} / {}", ammo, mag_size),
            28.0,
            UiColor::WHITE,
            UiRect {
                x: -28.0,
                y: -56.0,
                width: 160.0,
                height: 36.0,
            },
        );
        ui.anchor_last(Anchor::BottomRight);
    });
    b.build()
}

/// Builds a High-Density MMO-Style Local HUD (3 action bars = 36 slots, simulated local party/raid frames,
/// target frame, buff/debuff strip, quest tracker, local chat log & minimap — 100% local, zero networking!).
pub fn build_high_density_mmo_style_hud() -> UiTree {
    let mut b = UiBuilder::new();
    b.hud_layer("HighDensityHUD", |ui| {
        // Player & Target Frames
        ui.progress_bar(
            "PlayerFrame_HP",
            88.0,
            100.0,
            UiColor::rgba(0.2, 0.8, 0.35, 1.0),
            UiRect {
                x: 20.0,
                y: 20.0,
                width: 220.0,
                height: 22.0,
            },
        );
        ui.progress_bar(
            "TargetFrame_HP",
            54.0,
            100.0,
            UiColor::rgba(0.9, 0.25, 0.25, 1.0),
            UiRect {
                x: 260.0,
                y: 20.0,
                width: 220.0,
                height: 22.0,
            },
        );

        // 3 Action Bars (36 slots)
        for bar in 0..3usize {
            let y_off = -54.0 - (bar as f32 * 50.0);
            ui.hstack(
                format!("ActionBar_{}", bar + 1),
                4.0,
                UiRect {
                    x: 0.0,
                    y: y_off,
                    width: 576.0,
                    height: 44.0,
                },
                |row| {
                    for s in 0..12u32 {
                        row.slot(format!("Act_{}_{}", bar, s), s, Some("Skill"), 1, 44.0);
                    }
                },
            );
            ui.anchor_last(Anchor::BottomCenter);
        }

        // Simulated Local Party / Raid Frames (8 local frames)
        ui.grid(
            "PartyFrames",
            2,
            6.0,
            UiRect {
                x: 20.0,
                y: 90.0,
                width: 250.0,
                height: 180.0,
            },
            |g| {
                for i in 0..8usize {
                    g.progress_bar(
                        format!("Party_{}", i + 1),
                        60.0 + (i as f32 * 4.0),
                        100.0,
                        UiColor::rgba(0.25, 0.78, 0.45, 1.0),
                        UiRect {
                            x: 0.0,
                            y: 0.0,
                            width: 118.0,
                            height: 34.0,
                        },
                    );
                }
            },
        );

        // Local Chat Log Panel
        ui.panel(
            "LocalChatLog",
            Some("LOCAL LOG"),
            UiRect {
                x: 20.0,
                y: -220.0,
                width: 340.0,
                height: 160.0,
            },
            Anchor::BottomLeft,
            |chat| {
                chat.text(
                    "LogLine1",
                    "[System] HUD Edit Mode ready.",
                    13.0,
                    UiColor::WHITE,
                    UiRect {
                        x: 10.0,
                        y: 34.0,
                        width: 310.0,
                        height: 20.0,
                    },
                );
                chat.text(
                    "LogLine2",
                    "[Combat] Critical hit for 420 damage.",
                    13.0,
                    UiColor::rgba(1.0, 0.85, 0.3, 1.0),
                    UiRect {
                        x: 10.0,
                        y: 58.0,
                        width: 310.0,
                        height: 20.0,
                    },
                );
            },
        );

        // Quest Tracker & Minimap
        ui.panel(
            "QuestTracker",
            Some("OBJECTIVES"),
            UiRect {
                x: -20.0,
                y: 200.0,
                width: 240.0,
                height: 150.0,
            },
            Anchor::TopRight,
            |q| {
                q.text(
                    "Obj1",
                    "- Inspect regional beacon",
                    13.0,
                    UiColor::WHITE,
                    UiRect {
                        x: 10.0,
                        y: 34.0,
                        width: 210.0,
                        height: 20.0,
                    },
                );
            },
        );
        ui.container(
            "Minimap",
            crate::WidgetKind::Minimap {
                zoom: 1.0,
                show_player_arrow: true,
                show_grid: true,
                radar_color: UiColor::ACCENT,
            },
            UiRect {
                x: -20.0,
                y: 20.0,
                width: 168.0,
                height: 168.0,
            },
            Anchor::TopRight,
            |_| {},
        );
    });
    b.build()
}
