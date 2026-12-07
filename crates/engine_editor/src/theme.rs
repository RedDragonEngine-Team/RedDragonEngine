//! Modern Unreal Engine 5.4+ Dark Theme with elevated floating windows, smooth rounding,
//! and crisp accent hierarchy.

use egui::epaint::Shadow;
use egui::{Color32, Rounding, Stroke, Style, Visuals};

pub const UE5_BG_DARKEST: Color32 = Color32::from_rgb(12, 13, 16);
pub const UE5_BG_DARK: Color32 = Color32::from_rgb(18, 19, 23);
pub const UE5_PANEL: Color32 = Color32::from_rgb(25, 27, 32);
pub const UE5_HEADER: Color32 = Color32::from_rgb(35, 38, 45);
pub const UE5_BORDER: Color32 = Color32::from_rgb(52, 56, 66);
pub const UE5_ACCENT: Color32 = Color32::from_rgb(26, 132, 248);
pub const UE5_PLAY_GREEN: Color32 = Color32::from_rgb(48, 186, 86);
pub const UE5_ADD_GREEN: Color32 = Color32::from_rgb(36, 146, 70);
pub const UE5_FOLDER_GOLD: Color32 = Color32::from_rgb(190, 152, 88);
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
    visuals.window_rounding = Rounding::same(8.0);
    visuals.window_stroke = Stroke::new(1.0_f32, UE5_BORDER);
    visuals.window_shadow = Shadow {
        offset: egui::vec2(0.0, 8.0),
        blur: 18.0,
        spread: 2.0,
        color: Color32::from_rgba_unmultiplied(0, 0, 0, 150),
    };
    visuals.selection.bg_fill = UE5_ACCENT;
    visuals.selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);

    visuals.widgets.noninteractive.bg_fill = UE5_PANEL;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, UE5_BORDER);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(224, 227, 234));
    visuals.widgets.noninteractive.rounding = Rounding::same(5.0);

    visuals.widgets.inactive.bg_fill = UE5_HEADER;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, UE5_BORDER);
    visuals.widgets.inactive.rounding = Rounding::same(5.0);

    visuals.widgets.hovered.bg_fill = Color32::from_rgb(52, 57, 68);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, UE5_ACCENT);
    visuals.widgets.hovered.rounding = Rounding::same(5.0);

    visuals.widgets.active.bg_fill = UE5_ACCENT;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.widgets.active.rounding = Rounding::same(5.0);

    let mut style = Style {
        visuals,
        ..Default::default()
    };
    style.spacing.item_spacing = egui::vec2(6.0, 5.0);
    style.spacing.button_padding = egui::vec2(8.0, 4.0);
    style.spacing.window_margin = egui::Margin::same(8.0);
    ctx.set_style(style);
}
