//! Modern Unreal Engine 5 / OrangeEngine-inspired Neutral Charcoal Dark Theme
//! with crisp 1px hairlines, subtle elevation, and high-contrast blue/red accents.

use egui::epaint::Shadow;
use egui::{Color32, Rounding, Stroke, Style, Visuals};

pub const UE5_BG_DARKEST: Color32 = Color32::from_rgb(16, 16, 18);
pub const UE5_BG_DARK: Color32 = Color32::from_rgb(22, 22, 24);
pub const UE5_PANEL: Color32 = Color32::from_rgb(28, 28, 30);
pub const UE5_HEADER: Color32 = Color32::from_rgb(38, 38, 42);
pub const UE5_CARD: Color32 = Color32::from_rgb(44, 44, 48);
pub const UE5_BORDER: Color32 = Color32::from_rgb(56, 56, 62);
pub const UE5_ACCENT: Color32 = Color32::from_rgb(26, 132, 248);
pub const UE5_BRAND_RED: Color32 = Color32::from_rgb(228, 68, 56);
pub const UE5_PLAY_GREEN: Color32 = Color32::from_rgb(48, 186, 86);
pub const UE5_ADD_GREEN: Color32 = Color32::from_rgb(38, 152, 74);
pub const UE5_FOLDER_GOLD: Color32 = Color32::from_rgb(196, 156, 82);
pub const UE5_TEXT_MUTED: Color32 = Color32::from_rgb(148, 152, 160);
pub const UE5_AXIS_X: Color32 = Color32::from_rgb(235, 68, 60);
pub const UE5_AXIS_Y: Color32 = Color32::from_rgb(72, 208, 88);
pub const UE5_AXIS_Z: Color32 = Color32::from_rgb(58, 142, 248);

// UE5 Content Browser Asset-Type Stripe Colors
pub const UE5_ASSET_BP: Color32 = Color32::from_rgb(38, 130, 235);
pub const UE5_ASSET_MESH: Color32 = Color32::from_rgb(66, 184, 224);
pub const UE5_ASSET_MAT: Color32 = Color32::from_rgb(76, 196, 102);
pub const UE5_ASSET_AUDIO: Color32 = Color32::from_rgb(168, 96, 232);
pub const UE5_ASSET_VFX: Color32 = Color32::from_rgb(240, 140, 48);
pub const UE5_ASSET_MAP: Color32 = Color32::from_rgb(235, 195, 62);
pub const UE5_ASSET_UI: Color32 = Color32::from_rgb(225, 92, 165);
pub const UE5_ASSET_PROP: Color32 = Color32::from_rgb(64, 196, 178);

pub fn apply_ue5_theme(ctx: &egui::Context) {
    let mut visuals = Visuals::dark();
    visuals.window_fill = UE5_PANEL;
    visuals.panel_fill = UE5_PANEL;
    visuals.faint_bg_color = UE5_BG_DARK;
    visuals.extreme_bg_color = UE5_BG_DARKEST;
    visuals.window_rounding = Rounding::same(4.0);
    visuals.window_stroke = Stroke::new(1.0_f32, UE5_BORDER);
    visuals.window_shadow = Shadow {
        offset: egui::vec2(0.0, 6.0),
        blur: 16.0,
        spread: 1.0,
        color: Color32::from_rgba_unmultiplied(0, 0, 0, 165),
    };
    visuals.selection.bg_fill = UE5_ACCENT;
    visuals.selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);

    visuals.widgets.noninteractive.bg_fill = UE5_PANEL;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, UE5_BORDER);
    visuals.widgets.noninteractive.fg_stroke =
        Stroke::new(1.0_f32, Color32::from_rgb(226, 228, 232));
    visuals.widgets.noninteractive.rounding = Rounding::same(3.0);

    visuals.widgets.inactive.bg_fill = UE5_HEADER;
    visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(34, 34, 38);
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(52, 52, 58));
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(220, 222, 226));
    visuals.widgets.inactive.rounding = Rounding::same(3.0);

    visuals.widgets.hovered.bg_fill = Color32::from_rgb(52, 54, 60);
    visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(50, 52, 58);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, UE5_ACCENT);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.widgets.hovered.rounding = Rounding::same(3.0);

    visuals.widgets.active.bg_fill = UE5_ACCENT;
    visuals.widgets.active.weak_bg_fill = UE5_ACCENT;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.widgets.active.rounding = Rounding::same(3.0);

    visuals.widgets.open.bg_fill = Color32::from_rgb(46, 48, 54);
    visuals.widgets.open.weak_bg_fill = Color32::from_rgb(46, 48, 54);
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, UE5_ACCENT);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.widgets.open.rounding = Rounding::same(3.0);

    let mut style = Style {
        visuals,
        ..Default::default()
    };
    style.spacing.item_spacing = egui::vec2(5.0, 4.0);
    style.spacing.button_padding = egui::vec2(7.0, 3.0);
    style.spacing.window_margin = egui::Margin::same(6.0);
    style.spacing.indent = 14.0;
    ctx.set_style(style);
}
