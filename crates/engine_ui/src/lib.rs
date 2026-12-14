//! Complete Modular UMG-Style UI / GUI Widget System.
//! Features:
//! - Layout Containers: `Canvas`, `HorizontalBox`, `VerticalBox`, `GridPanel`
//! - Full Widget Set: `HudLayer`, `Panel`, `Window`, `Modal`, `Button`, `Text`, `ProgressBar`,
//!   `Slider`, `Checkbox`, `Slot`, `Image`, and Vector `Shape` (`Rectangle`, `RoundedRect`,
//!   `Circle`, `Ellipse`, `Line`, `Polygon`)
//! - Full Styling: position, size, anchors, z-index, background/border/fill colors, corner radius,
//!   border width, opacity (hierarchical), padding, drop shadows
//! - Data Binding (`UiDataContext`) + Hook-driven interactivity + JSON Save/Load (`.ui.json`)
//! - Agent-Ready UI Design System (`agent_ui`: `PDA_UITheme`, `PDA_UIAnimationProfile`,
//!   `UiLifecycleState`, Semantic Gameplay Tags, `UiLayoutLinter` & Pre/Post Validation Hooks).

pub mod advanced_system;
pub mod advanced_widgets;
pub mod agent_ui;
pub mod animation;
pub mod binding;
pub mod builder;
pub mod containers;
pub mod contextual_ui;
pub mod data_viz;
pub mod dragon_icon;
pub mod dragon_ui;
pub mod dragon_ui_suite;
pub mod egui_backend;
pub mod genre_widgets;
pub mod headless;
pub mod input_bridge;
pub mod input_glyphs;
pub mod interaction;
pub mod layout;
pub mod media;
pub mod paint;
pub mod prefab;
pub mod responsive;
pub mod screen_templates;
pub mod style;
#[cfg(test)]
mod tests_framework;
#[cfg(test)]
mod tests_mandato13;
#[cfg(test)]
mod tests_mandato13b;
pub mod text_i18n;
pub mod typography;
pub mod world_space;

use engine_core::EngineContext;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use uuid::Uuid;

pub type WidgetId = Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct UiColor {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl UiColor {
    pub const fn rgba(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }
    pub const WHITE: Self = Self::rgba(1.0, 1.0, 1.0, 1.0);
    pub const BLACK: Self = Self::rgba(0.0, 0.0, 0.0, 1.0);
    pub const TRANSPARENT: Self = Self::rgba(0.0, 0.0, 0.0, 0.0);
    pub const ACCENT: Self = Self::rgba(0.09, 0.50, 0.96, 1.0);

    pub fn to_array(self) -> [f32; 4] {
        [self.r, self.g, self.b, self.a]
    }
    pub fn from_array(a: [f32; 4]) -> Self {
        Self {
            r: a[0],
            g: a[1],
            b: a[2],
            a: a[3],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct UiRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Anchor {
    TopLeft,
    TopCenter,
    TopRight,
    CenterLeft,
    Center,
    CenterRight,
    BottomLeft,
    BottomCenter,
    BottomRight,
    Stretch,
}

impl Anchor {
    pub const ALL: [Anchor; 10] = [
        Anchor::TopLeft,
        Anchor::TopCenter,
        Anchor::TopRight,
        Anchor::CenterLeft,
        Anchor::Center,
        Anchor::CenterRight,
        Anchor::BottomLeft,
        Anchor::BottomCenter,
        Anchor::BottomRight,
        Anchor::Stretch,
    ];
}

fn default_scale() -> [f32; 2] {
    [1.0, 1.0]
}

fn default_true_bool() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WidgetStyle {
    pub background: UiColor,
    pub border_color: UiColor,
    pub border_width: f32,
    pub corner_radius: f32,
    pub opacity: f32,
    pub padding: [f32; 4], // top, right, bottom, left
    pub z_index: i32,
    pub shadow_enabled: bool,
    /// Optional 2-tone vertical gradient bottom color.
    #[serde(default)]
    pub gradient_end: Option<UiColor>,
    /// Optional custom hover color for interactive controls (Buttons, Slots, ComboBox).
    #[serde(default)]
    pub hover_color: Option<UiColor>,
    /// Render Transform rotation in degrees.
    #[serde(default)]
    pub rotation_deg: f32,
    /// Render Transform scale `[x, y]`.
    #[serde(default = "default_scale")]
    pub scale: [f32; 2],
    /// Locks the widget in the UMG Designer so it cannot be accidentally moved/resized.
    #[serde(default)]
    pub locked: bool,
    /// Independent per-corner radius (`tl, tr, br, bl`) (`WS06`).
    #[serde(default)]
    pub corner_radii: Option<style::CornerRadii>,
    /// Asymmetric diagonal corner cuts `[tl, tr, br, bl]` in pixels for angular/trapezoid frames (`WS06`).
    #[serde(default)]
    pub chamfer: [f32; 4],
    /// Horizontal top-edge slant in pixels for parallelogram/trapezoid bars & banners (`WS06`).
    #[serde(default)]
    pub skew_x: f32,
    /// Multi-stop linear/radial/angular gradient stops (`WS06`).
    #[serde(default)]
    pub gradient_stops: Vec<advanced_system::GradientStop>,
    #[serde(default)]
    pub gradient_angle_deg: f32,
    #[serde(default)]
    pub gradient_kind: advanced_system::GradientKind,
    /// Optional nine-slice frame margins (`WS06`).
    #[serde(default)]
    pub nine_slice: Option<style::NineSlice>,
    /// Optional background texture asset path relative to project root (`WS06`).
    #[serde(default)]
    pub background_texture: Option<String>,
    #[serde(default)]
    pub uv_offset: [f32; 2],
    #[serde(default = "default_scale")]
    pub uv_scale: [f32; 2],
    /// Emissive-like outer glow color & radius (`WS06`).
    #[serde(default)]
    pub glow_color: Option<UiColor>,
    #[serde(default)]
    pub glow_radius: f32,
    #[serde(default)]
    pub inner_shadow: Option<advanced_system::ShadowSpec>,
    #[serde(default)]
    pub outer_shadow: Option<advanced_system::ShadowSpec>,
    #[serde(default)]
    pub blend_mode: advanced_system::UiBlendMode,
    /// Optional normalized `[0..1, 0..1]` vector/SVG polygon mask (`WS06`).
    #[serde(default)]
    pub custom_polygon: Vec<[f32; 2]>,
    /// Central Theme style class name & token bindings (`WS09`).
    #[serde(default)]
    pub style_class: Option<String>,
    #[serde(default)]
    pub token_bindings: BTreeMap<String, String>,
    /// Per-state visual overrides (`"Hovered"`, `"Focused"`, `"Pressed"`, `"CriticalHealth"`, etc.) (`WS12`).
    #[serde(default)]
    pub state_overrides: BTreeMap<String, style::StateStyleOverride>,
}

impl Default for WidgetStyle {
    fn default() -> Self {
        Self {
            background: UiColor::rgba(0.11, 0.12, 0.15, 0.90),
            border_color: UiColor::rgba(0.32, 0.36, 0.44, 1.0),
            border_width: 1.2,
            corner_radius: 6.0,
            opacity: 1.0,
            padding: [8.0; 4],
            z_index: 0,
            shadow_enabled: false,
            gradient_end: None,
            hover_color: None,
            rotation_deg: 0.0,
            scale: [1.0, 1.0],
            locked: false,
            corner_radii: None,
            chamfer: [0.0; 4],
            skew_x: 0.0,
            gradient_stops: Vec::new(),
            gradient_angle_deg: 90.0,
            gradient_kind: advanced_system::GradientKind::Linear,
            nine_slice: None,
            background_texture: None,
            uv_offset: [0.0, 0.0],
            uv_scale: [1.0, 1.0],
            glow_color: None,
            glow_radius: 0.0,
            inner_shadow: None,
            outer_shadow: None,
            blend_mode: advanced_system::UiBlendMode::Alpha,
            custom_polygon: Vec::new(),
            style_class: None,
            token_bindings: BTreeMap::new(),
            state_overrides: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ShapeKind {
    Rectangle,
    RoundedRect {
        radius: f32,
    },
    Circle {
        radius: f32,
    },
    Ellipse,
    Line {
        end_offset: [f32; 2],
        thickness: f32,
    },
    Polygon {
        points: Vec<[f32; 2]>,
    },
    Arc {
        radius: f32,
        start_deg: f32,
        end_deg: f32,
        thickness: f32,
    },
    Ring {
        inner_radius: f32,
        outer_radius: f32,
    },
    Sector {
        radius: f32,
        start_deg: f32,
        end_deg: f32,
    },
    Polyline {
        points: Vec<[f32; 2]>,
        thickness: f32,
        closed: bool,
    },
    Bezier {
        p0: [f32; 2],
        p1: [f32; 2],
        p2: [f32; 2],
        p3: [f32; 2],
        thickness: f32,
    },
}

impl ShapeKind {
    /// Exact analytical / geometric hit-test in viewport coordinates against `rect`.
    /// Non-rectangular widgets (Circle, Ring, Sector, Arc, Polygon, Ellipse, RoundedRect,
    /// Polyline, Bezier) test their actual shape rather than only their bounding box.
    pub fn hit_test_point(&self, rect: UiRect, x: f32, y: f32) -> bool {
        let cx = rect.x + rect.width * 0.5;
        let cy = rect.y + rect.height * 0.5;
        match self {
            Self::Rectangle => rect.contains_point(x, y),
            Self::RoundedRect { radius } => {
                if !rect.contains_point(x, y) {
                    return false;
                }
                let r = radius.clamp(0.0, rect.width.min(rect.height) * 0.5);
                if r <= 0.001 {
                    return true;
                }
                let rx = (x - cx).abs() - (rect.width * 0.5 - r);
                let ry = (y - cy).abs() - (rect.height * 0.5 - r);
                if rx <= 0.0 || ry <= 0.0 {
                    true
                } else {
                    rx * rx + ry * ry <= r * r
                }
            }
            Self::Circle { radius } => {
                let dx = x - cx;
                let dy = y - cy;
                dx * dx + dy * dy <= radius * radius
            }
            Self::Ellipse => {
                let rx = (rect.width * 0.5).max(0.001);
                let ry = (rect.height * 0.5).max(0.001);
                let nx = (x - cx) / rx;
                let ny = (y - cy) / ry;
                nx * nx + ny * ny <= 1.0
            }
            Self::Ring {
                inner_radius,
                outer_radius,
            } => {
                let dx = x - cx;
                let dy = y - cy;
                let d2 = dx * dx + dy * dy;
                d2 >= inner_radius * inner_radius && d2 <= outer_radius * outer_radius
            }
            Self::Sector {
                radius,
                start_deg,
                end_deg,
            } => {
                let dx = x - cx;
                let dy = y - cy;
                if dx * dx + dy * dy > radius * radius {
                    return false;
                }
                angle_in_arc(dy.atan2(dx).to_degrees(), *start_deg, *end_deg)
            }
            Self::Arc {
                radius,
                start_deg,
                end_deg,
                thickness,
            } => {
                let dx = x - cx;
                let dy = y - cy;
                let d = dx.hypot(dy);
                let half_t = (thickness * 0.5).max(1.5);
                if (d - *radius).abs() > half_t {
                    return false;
                }
                angle_in_arc(dy.atan2(dx).to_degrees(), *start_deg, *end_deg)
            }
            Self::Line {
                end_offset,
                thickness,
            } => {
                let p0 = [rect.x, rect.y];
                let p1 = [rect.x + end_offset[0], rect.y + end_offset[1]];
                point_segment_dist_sq([x, y], p0, p1) <= (thickness * 0.5).max(2.0).powi(2)
            }
            Self::Polygon { points } => {
                if points.len() < 3 {
                    return false;
                }
                // Even-odd ray-casting in local coordinates
                let lx = x - rect.x;
                let ly = y - rect.y;
                let mut inside = false;
                let mut j = points.len() - 1;
                for i in 0..points.len() {
                    let (xi, yi) = (points[i][0], points[i][1]);
                    let (xj, yj) = (points[j][0], points[j][1]);
                    let intersect = ((yi > ly) != (yj > ly))
                        && (lx < (xj - xi) * (ly - yi) / ((yj - yi) + 1e-7) + xi);
                    if intersect {
                        inside = !inside;
                    }
                    j = i;
                }
                inside
            }
            Self::Polyline {
                points,
                thickness,
                closed,
            } => {
                if points.len() < 2 {
                    return false;
                }
                let thresh2 = (thickness * 0.5).max(2.0).powi(2);
                let lx = x - rect.x;
                let ly = y - rect.y;
                for w in points.windows(2) {
                    if point_segment_dist_sq([lx, ly], w[0], w[1]) <= thresh2 {
                        return true;
                    }
                }
                if *closed {
                    let first = points[0];
                    let last = points[points.len() - 1];
                    if point_segment_dist_sq([lx, ly], last, first) <= thresh2 {
                        return true;
                    }
                }
                false
            }
            Self::Bezier {
                p0,
                p1,
                p2,
                p3,
                thickness,
            } => {
                let thresh2 = (thickness * 0.5).max(2.0).powi(2);
                let lx = x - rect.x;
                let ly = y - rect.y;
                let mut prev = *p0;
                const STEPS: usize = 16;
                for i in 1..=STEPS {
                    let t = i as f32 / STEPS as f32;
                    let cur = eval_cubic_bezier(*p0, *p1, *p2, *p3, t);
                    if point_segment_dist_sq([lx, ly], prev, cur) <= thresh2 {
                        return true;
                    }
                    prev = cur;
                }
                false
            }
        }
    }
}

pub fn eval_cubic_bezier(
    p0: [f32; 2],
    p1: [f32; 2],
    p2: [f32; 2],
    p3: [f32; 2],
    t: f32,
) -> [f32; 2] {
    let u = 1.0 - t;
    let uu = u * u;
    let tt = t * t;
    let uuu = uu * u;
    let ttt = tt * t;
    [
        uuu * p0[0] + 3.0 * uu * t * p1[0] + 3.0 * u * tt * p2[0] + ttt * p3[0],
        uuu * p0[1] + 3.0 * uu * t * p1[1] + 3.0 * u * tt * p2[1] + ttt * p3[1],
    ]
}

fn angle_in_arc(deg: f32, start_deg: f32, end_deg: f32) -> bool {
    let norm = |a: f32| a.rem_euclid(360.0);
    let a = norm(deg);
    let s = norm(start_deg);
    let e = norm(end_deg);
    if (end_deg - start_deg).abs() >= 360.0 {
        return true;
    }
    if s <= e {
        a >= s && a <= e
    } else {
        a >= s || a <= e
    }
}

fn point_segment_dist_sq(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    let abx = b[0] - a[0];
    let aby = b[1] - a[1];
    let len2 = abx * abx + aby * aby;
    if len2 <= 1e-6 {
        let dx = p[0] - a[0];
        let dy = p[1] - a[1];
        return dx * dx + dy * dy;
    }
    let t = (((p[0] - a[0]) * abx + (p[1] - a[1]) * aby) / len2).clamp(0.0, 1.0);
    let px = a[0] + abx * t;
    let py = a[1] + aby * t;
    let dx = p[0] - px;
    let dy = p[1] - py;
    dx * dx + dy * dy
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum WidgetKind {
    // Layout containers
    Canvas,
    HudLayer,
    HorizontalBox {
        spacing: f32,
    },
    VerticalBox {
        spacing: f32,
    },
    GridPanel {
        columns: usize,
        spacing: f32,
    },
    ScrollBox {
        horizontal: bool,
        spacing: f32,
    },
    Overlay,
    Border {
        padding: f32,
    },
    ScaleBox {
        stretch_mode: String,
    },
    SizeBox {
        min_width: f32,
        min_height: f32,
    },
    WrapBox {
        spacing: f32,
    },
    WidgetSwitcher {
        active_index: usize,
    },
    BackgroundBlur {
        blur_strength: f32,
        tint: UiColor,
    },

    // Panels, Windows & Modals
    Panel {
        title: Option<String>,
    },
    Window {
        title: String,
        draggable: bool,
        closable: bool,
    },
    Modal {
        title: String,
        backdrop_opacity: f32,
    },

    // Interactive Controls & Data Widgets
    Button {
        label: String,
        on_click_hook: String,
    },
    Text {
        content: String,
        font_size: f32,
        color: UiColor,
    },
    RichText {
        content: String,
        font_size: f32,
        color: UiColor,
        highlight_color: UiColor,
    },
    TextInput {
        text: String,
        placeholder: String,
        on_submit_hook: String,
    },
    SpinBox {
        value: f32,
        min: f32,
        max: f32,
        step: f32,
        on_change_hook: String,
    },
    ComboBox {
        options: Vec<String>,
        selected_index: usize,
        on_change_hook: String,
    },
    ProgressBar {
        value: f32,
        min: f32,
        max: f32,
        fill_color: UiColor,
        show_label: bool,
    },
    RadialGauge {
        value: f32,
        min: f32,
        max: f32,
        fill_color: UiColor,
        thickness: f32,
        label: String,
    },
    Slider {
        value: f32,
        min: f32,
        max: f32,
        on_change_hook: String,
    },
    Checkbox {
        checked: bool,
        label: String,
        on_toggle_hook: String,
    },
    ToggleSwitch {
        on: bool,
        label: String,
        on_color: UiColor,
        on_toggle_hook: String,
    },
    KeybindButton {
        action_name: String,
        key_label: String,
        on_rebind_hook: String,
    },
    CircularThrobber {
        speed: f32,
        radius: f32,
        color: UiColor,
        label: String,
    },
    ListView {
        items: Vec<String>,
        selected_index: usize,
        on_select_hook: String,
    },
    TabBar {
        tabs: Vec<String>,
        active_tab: usize,
        on_tab_hook: String,
    },
    Slot {
        slot_index: u32,
        item_id: Option<String>,
        count: u32,
        icon: Option<String>,
    },
    ActionHotbar {
        slot_count: usize,
        active_slot: usize,
    },
    Minimap {
        zoom: f32,
        show_player_arrow: bool,
        show_grid: bool,
        radar_color: UiColor,
    },
    Crosshair {
        style: String,
        size: f32,
        gap: f32,
        thickness: f32,
        color: UiColor,
    },
    CompassBar {
        heading_deg: f32,
        show_markers: bool,
        accent_color: UiColor,
    },
    NotificationToast {
        title: String,
        subtitle: String,
        accent_color: UiColor,
    },
    Image {
        asset_path: String,
        tint: UiColor,
    },
    Divider {
        horizontal: bool,
        thickness: f32,
    },
    Spacer,

    // Vector Shapes
    Shape {
        kind: ShapeKind,
        fill: UiColor,
        stroke: UiColor,
        stroke_width: f32,
    },

    // ─── Mandato 50 (WS04) Advanced Layout Containers ───
    FlexBox {
        config: layout::FlexConfig,
    },
    UniformGrid {
        columns: usize,
        rows: usize,
        spacing: f32,
    },
    DockPanel {
        spacing: f32,
    },
    ConstraintPanel,
    SafeAreaBox {
        extra_padding: f32,
    },
    AspectRatioBox {
        aspect_ratio: f32,
    },
    VirtualizedList {
        total_items: usize,
        item_height: f32,
        scroll_offset_y: f32,
    },
    VirtualizedGrid {
        total_items: usize,
        columns: usize,
        cell_width: f32,
        cell_height: f32,
        spacing: f32,
        scroll_offset_y: f32,
    },

    // ─── Mandato 50 (WS05 / WS07) Advanced Base, Complex & Game Widgets ───
    GaugeBar {
        config: advanced_system::GaugeConfig,
    },
    CharacterPortrait {
        portrait_asset: String,
        frame_border_color: UiColor,
        hair_overflow_px: f32,
        mood: String,
        level_badge: Option<u32>,
    },
    AbilitySlot {
        slot_index: u32,
        ability_id: String,
        display_name: String,
        icon_asset: String,
        cooldown_remaining: f32,
        cooldown_total: f32,
        energy_cost: f32,
        action_name: String,
        ready: bool,
    },
    TargetPanel {
        target_name: String,
        level: u32,
        portrait_asset: String,
        hp: f32,
        max_hp: f32,
        trail_hp: f32,
        is_boss: bool,
        locked_on: bool,
    },
    EnemyNameplate {
        entity_id: u64,
        name: String,
        level: u32,
        hp: f32,
        max_hp: f32,
        trail_hp: f32,
        is_elite: bool,
        is_boss: bool,
        locked_on: bool,
        status_tags: Vec<String>,
    },
    AbilityBanner {
        ability_name: String,
        input_hint: String,
        accent_color: UiColor,
        slide_progress: f32,
    },
    InteractionPrompt {
        action_name: String,
        key_glyph: String,
        label: String,
        hold_progress: f32,
        secondary_options: Vec<(String, String)>,
    },
    QuestTracker {
        quest_title: String,
        category: String,
        objectives: Vec<(String, u32, u32, bool)>,
    },
    DialoguePanel {
        speaker_name: String,
        speaker_title: String,
        protagonist_portrait: String,
        speaker_portrait: String,
        rich_text: String,
        visible_chars: usize,
        choices: Vec<(String, bool, Option<String>)>,
        selected_choice: usize,
        template_variant: String,
    },
    WorldMap {
        zoom: f32,
        pan_xz: [f32; 2],
        show_street_names: bool,
        show_legend: bool,
    },
    DamageNumber {
        amount: i32,
        is_critical: bool,
        age_norm: f32,
    },
    ComboCounter {
        hits: u32,
        rank_label: String,
        timer_frac: f32,
    },
    RangeSlider {
        low: f32,
        high: f32,
        min: f32,
        max: f32,
        on_change_hook: String,
    },
    Knob {
        value: f32,
        min: f32,
        max: f32,
        label: String,
        on_change_hook: String,
    },
    ColorPicker {
        color: UiColor,
        on_change_hook: String,
    },
    Accordion {
        header: String,
        expanded: bool,
    },
    TreeView {
        nodes: Vec<(usize, String, bool)>,
        selected_index: usize,
    },
    DataGrid {
        headers: Vec<String>,
        rows: Vec<Vec<String>>,
        selected_row: Option<usize>,
    },
    Tooltip {
        text: String,
    },
    ContextMenu {
        items: Vec<(String, String)>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Widget {
    pub id: WidgetId,
    pub name: String,
    pub visible: bool,
    #[serde(default = "default_true_bool")]
    pub enabled: bool,
    pub anchor: Anchor,
    pub rect: UiRect,
    pub style: WidgetStyle,
    pub kind: WidgetKind,
    /// Optional data-binding key (e.g. "player.hp" binds to `UiDataContext::floats`).
    pub binding_key: Option<String>,
    /// Multi-property observable MVVM bindings (`WS14`).
    #[serde(default)]
    pub bindings: Vec<advanced_system::PropertyBindingSpec>,
    /// Typed Capture/Target/Bubble event bindings (`WS10`, `WS21`).
    #[serde(default)]
    pub event_rules: Vec<advanced_system::WidgetEventRule>,
    /// Optional Semantic Gameplay Tag (e.g. `"UI.Screen.MainMenu"`, `"UI.Modal.Confirm"`, `"UI.Button.Start"`).
    #[serde(default)]
    pub semantic_tag: Option<String>,
    #[serde(default)]
    pub hit_test_mode: advanced_system::HitTestVisibility,
    #[serde(default)]
    pub clip_children: bool,
    #[serde(default)]
    pub focusable: bool,
    #[serde(default)]
    pub tab_index: i32,
    #[serde(default)]
    pub layout_constraints: Option<layout::LayoutConstraints>,
    #[serde(default)]
    pub dock_edge: Option<advanced_system::DockEdge>,
    #[serde(default)]
    pub constraint_anchor: Option<advanced_system::ConstraintAnchor>,
    #[serde(default)]
    pub responsive: responsive::ResponsiveRules,
    /// Optional source UI Prefab path & explicit per-property override keys (`WS15`, `WS84`).
    #[serde(default)]
    pub prefab_source: Option<String>,
    #[serde(default)]
    pub prefab_overrides: std::collections::BTreeSet<String>,
    /// Optional 3D entity/bone world-space attachment (`WS03`).
    #[serde(default)]
    pub world_anchor_entity: Option<u64>,
    #[serde(default)]
    pub world_anchor_bone: Option<String>,
    /// Optional DragonIcon ID or semantic alias (e.g. `"ui.settings"` or `"lucide:outline:settings"`).
    #[serde(default)]
    pub icon_id: Option<String>,
    /// Optional dynamic input action glyph ID (e.g. `"input.action.interact"`).
    #[serde(default)]
    pub action_glyph_id: Option<String>,
    pub children: Vec<WidgetId>,
}

impl Widget {
    pub fn new(name: impl Into<String>, kind: WidgetKind, rect: UiRect) -> Self {
        let focusable = matches!(
            kind,
            WidgetKind::Button { .. }
                | WidgetKind::TextInput { .. }
                | WidgetKind::Checkbox { .. }
                | WidgetKind::ToggleSwitch { .. }
                | WidgetKind::Slider { .. }
                | WidgetKind::RangeSlider { .. }
                | WidgetKind::Knob { .. }
                | WidgetKind::ComboBox { .. }
                | WidgetKind::Slot { .. }
                | WidgetKind::AbilitySlot { .. }
        );
        Self {
            id: Uuid::new_v4(),
            name: name.into(),
            visible: true,
            enabled: true,
            anchor: Anchor::TopLeft,
            rect,
            style: WidgetStyle::default(),
            kind,
            binding_key: None,
            bindings: Vec::new(),
            event_rules: Vec::new(),
            semantic_tag: None,
            hit_test_mode: advanced_system::HitTestVisibility::Visible,
            clip_children: false,
            focusable,
            tab_index: 0,
            layout_constraints: None,
            dock_edge: None,
            constraint_anchor: None,
            responsive: responsive::ResponsiveRules::default(),
            prefab_source: None,
            prefab_overrides: std::collections::BTreeSet::new(),
            world_anchor_entity: None,
            world_anchor_bone: None,
            icon_id: None,
            action_glyph_id: None,
            children: Vec::new(),
        }
    }

    pub fn with_icon(mut self, icon_id: impl Into<String>) -> Self {
        self.icon_id = Some(icon_id.into());
        self
    }

    pub fn with_action_glyph(mut self, action_id: impl Into<String>) -> Self {
        self.action_glyph_id = Some(action_id.into());
        self
    }

    pub fn with_semantic_tag(mut self, tag: impl Into<String>) -> Self {
        self.semantic_tag = Some(tag.into());
        self
    }

    pub fn with_anchor(mut self, anchor: Anchor) -> Self {
        self.anchor = anchor;
        self
    }

    pub fn with_opacity(mut self, opacity: f32) -> Self {
        self.style.opacity = opacity.clamp(0.0, 1.0);
        self
    }

    pub fn with_z(mut self, z: i32) -> Self {
        self.style.z_index = z;
        self
    }

    pub fn with_binding(mut self, key: impl Into<String>) -> Self {
        self.binding_key = Some(key.into());
        self
    }

    pub fn with_property_binding(mut self, spec: advanced_system::PropertyBindingSpec) -> Self {
        self.bindings.push(spec);
        self
    }
}

/// Live data context for binding HUD widgets to gameplay variables (HP, Stamina, Ammo, Sanity...).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UiDataContext {
    pub floats: HashMap<String, f32>,
    pub texts: HashMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiDrawCommand {
    pub widget_id: WidgetId,
    pub name: String,
    pub resolved_rect: UiRect,
    #[serde(default)]
    pub clip_rect: Option<UiRect>,
    pub z_index: i32,
    pub opacity: f32,
    pub kind: WidgetKind,
    pub style: WidgetStyle,
    #[serde(default)]
    pub hit_test_mode: advanced_system::HitTestVisibility,
    #[serde(default = "default_true_bool")]
    pub enabled: bool,
}

fn default_design_res() -> [f32; 2] {
    [1920.0, 1080.0]
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiTree {
    pub roots: Vec<WidgetId>,
    pub widgets: BTreeMap<WidgetId, Widget>,
    pub data: UiDataContext,
    #[serde(default)]
    pub theme_name: Option<String>,
    #[serde(default = "default_design_res")]
    pub design_resolution: [f32; 2],
    #[serde(default)]
    pub animations: BTreeMap<String, advanced_system::UiAnimationClip>,
}

impl Default for UiTree {
    fn default() -> Self {
        Self {
            roots: Vec::new(),
            widgets: BTreeMap::new(),
            data: UiDataContext::default(),
            theme_name: None,
            design_resolution: default_design_res(),
            animations: BTreeMap::new(),
        }
    }
}

impl UiTree {
    pub fn new() -> Self {
        let mut t = Self::default();
        t.data.floats.insert("player.hp".into(), 100.0);
        t.data.floats.insert("player.stamina".into(), 100.0);
        t
    }

    pub fn add_root(&mut self, widget: Widget) -> WidgetId {
        let id = widget.id;
        self.widgets.insert(id, widget);
        self.roots.push(id);
        id
    }

    pub fn add_child(&mut self, parent: WidgetId, widget: Widget) -> WidgetId {
        let id = widget.id;
        self.widgets.insert(id, widget);
        if let Some(p) = self.widgets.get_mut(&parent) {
            p.children.push(id);
        }
        id
    }

    pub fn remove_widget(&mut self, id: WidgetId) {
        self.roots.retain(|&r| r != id);
        for w in self.widgets.values_mut() {
            w.children.retain(|&c| c != id);
        }
        if let Some(removed) = self.widgets.remove(&id) {
            for child in removed.children {
                self.remove_widget(child);
            }
        }
    }

    pub fn trigger_click(&self, widget_id: WidgetId, ctx: &EngineContext) {
        if let Some(w) = self.widgets.get(&widget_id) {
            match &w.kind {
                WidgetKind::Button {
                    on_click_hook,
                    label,
                } => {
                    ctx.hooks.do_action(
                        on_click_hook,
                        "engine_ui",
                        &json!({ "widget_id": widget_id.to_string(), "name": w.name, "label": label }),
                    );
                }
                WidgetKind::Checkbox {
                    checked,
                    on_toggle_hook,
                    label,
                } => {
                    ctx.hooks.do_action(
                        on_toggle_hook,
                        "engine_ui",
                        &json!({ "widget_id": widget_id.to_string(), "label": label, "checked": checked }),
                    );
                }
                _ => {}
            }
        }
    }

    pub fn save_to_file(&self, path: &Path) -> anyhow::Result<()> {
        if let Some(p) = path.parent() {
            if !p.as_os_str().is_empty() {
                std::fs::create_dir_all(p)?;
            }
        }
        std::fs::write(path, serde_json::to_string_pretty(self)?)?;
        Ok(())
    }

    pub fn load_from_file(path: &Path) -> anyhow::Result<Self> {
        Ok(serde_json::from_str(&std::fs::read_to_string(path)?)?)
    }

    /// Resolve anchors, Flex/Grid/Dock/Constraint/Virtualized layout containers, responsive breakpoints,
    /// clip hierarchy, data bindings, and z-order into a draw list.
    pub fn build_draw_list(&self, viewport_w: f32, viewport_h: f32) -> Vec<UiDrawCommand> {
        let profile =
            responsive::ViewportProfile::new(viewport_w.max(1.0) as u32, viewport_h.max(1.0) as u32, 1.0);
        self.build_draw_list_with_profile(profile)
    }

    pub fn build_draw_list_with_profile(
        &self,
        profile: responsive::ViewportProfile,
    ) -> Vec<UiDrawCommand> {
        let mut list = Vec::new();
        let vp = UiRect {
            x: 0.0,
            y: 0.0,
            width: profile.logical_width(),
            height: profile.logical_height(),
        };
        for &root in &self.roots {
            self.collect_draw(root, vp, 1.0, None, None, profile, &mut list);
        }
        list.sort_by_key(|c| c.z_index);
        list
    }

    #[allow(clippy::too_many_arguments)]
    fn collect_draw(
        &self,
        id: WidgetId,
        parent_rect: UiRect,
        parent_opacity: f32,
        override_rect: Option<UiRect>,
        inherited_clip: Option<UiRect>,
        profile: responsive::ViewportProfile,
        out: &mut Vec<UiDrawCommand>,
    ) {
        let Some(w) = self.widgets.get(&id) else {
            return;
        };
        let resp_rule = w.responsive.resolve(profile);
        let eff_visible = resp_rule.and_then(|r| r.visible).unwrap_or(w.visible);
        if !eff_visible {
            return;
        }

        let mut local_rect = w.rect;
        if let Some(lc) = w.layout_constraints {
            let (rw, rh) =
                lc.resolve_size(parent_rect.width, parent_rect.height, w.rect.width, w.rect.height);
            local_rect.width = rw;
            local_rect.height = rh;
        }
        if let Some(rule) = resp_rule {
            if let Some(wp) = rule.width_pct {
                local_rect.width = (parent_rect.width * wp * 0.01).max(1.0);
            }
            if let Some(sc) = rule.scale {
                local_rect.width *= sc;
                local_rect.height *= sc;
            }
        }

        let resolved =
            override_rect.unwrap_or_else(|| resolve_anchor(w.anchor, local_rect, parent_rect));
        let opacity = (parent_opacity * w.style.opacity).clamp(0.0, 1.0);

        let creates_clip = w.clip_children
            || matches!(
                w.kind,
                WidgetKind::ScrollBox { .. }
                    | WidgetKind::VirtualizedList { .. }
                    | WidgetKind::VirtualizedGrid { .. }
            );
        let child_clip = if creates_clip {
            Some(match inherited_clip {
                Some(prev) => intersect_ui_rect(prev, resolved),
                None => resolved,
            })
        } else {
            inherited_clip
        };

        // Apply live data-binding if present
        let mut kind = w.kind.clone();
        if let Some(key) = &w.binding_key {
            match &mut kind {
                WidgetKind::ProgressBar { value, .. }
                | WidgetKind::RadialGauge { value, .. }
                | WidgetKind::Slider { value, .. }
                | WidgetKind::Knob { value, .. } => {
                    if let Some(&v) = self.data.floats.get(key) {
                        *value = v;
                    }
                }
                WidgetKind::GaugeBar { config } => {
                    if let Some(&v) = self.data.floats.get(key) {
                        config.value = v;
                    }
                }
                WidgetKind::Text { content, .. } | WidgetKind::RichText { content, .. } => {
                    if let Some(txt) = self.data.texts.get(key) {
                        *content = txt.clone();
                    } else if let Some(&v) = self.data.floats.get(key) {
                        *content = format!("{:.0}", v);
                    }
                }
                _ => {}
            }
        }

        out.push(UiDrawCommand {
            widget_id: id,
            name: w.name.clone(),
            resolved_rect: resolved,
            clip_rect: inherited_clip,
            z_index: w.style.z_index,
            opacity,
            kind: kind.clone(),
            style: w.style.clone(),
            hit_test_mode: w.hit_test_mode,
            enabled: w.enabled,
        });

        let pad_top = w.style.padding[0];
        let pad_left = w.style.padding[3];
        let inner = UiRect {
            x: resolved.x + pad_left,
            y: resolved.y + pad_top,
            width: (resolved.width - pad_left - w.style.padding[1]).max(1.0),
            height: (resolved.height - pad_top - w.style.padding[2]).max(1.0),
        };

        // Compute automatic child rects for all WS04 Layout Containers!
        match kind {
            WidgetKind::FlexBox { mut config } => {
                if let Some(dir) = resp_rule.and_then(|r| r.flex_direction) {
                    config.direction = dir;
                }
                let specs: Vec<(WidgetId, f32, f32, f32)> = w
                    .children
                    .iter()
                    .filter_map(|&cid| {
                        let cw = self.widgets.get(&cid)?;
                        if !cw.visible {
                            return None;
                        }
                        let weight = match cw.layout_constraints.map(|c| c.width) {
                            Some(layout::SizeSpec::Fill(wt)) => wt.max(0.01),
                            _ => 0.0,
                        };
                        Some((cid, cw.rect.width, cw.rect.height, weight))
                    })
                    .collect();
                for (cid, cr) in layout::solve_flex_layout(inner, config, &specs) {
                    self.collect_draw(cid, inner, opacity, Some(cr), child_clip, profile, out);
                }
            }
            WidgetKind::HorizontalBox { spacing } => {
                let mut cursor_x = inner.x;
                for &child_id in &w.children {
                    if let Some(cw) = self.widgets.get(&child_id) {
                        let cr = UiRect {
                            x: cursor_x,
                            y: inner.y,
                            width: cw.rect.width,
                            height: cw.rect.height,
                        };
                        cursor_x += cw.rect.width + spacing;
                        self.collect_draw(
                            child_id, inner, opacity, Some(cr), child_clip, profile, out,
                        );
                    }
                }
            }
            WidgetKind::VerticalBox { spacing } => {
                let mut cursor_y = inner.y;
                for &child_id in &w.children {
                    if let Some(cw) = self.widgets.get(&child_id) {
                        let cr = UiRect {
                            x: inner.x,
                            y: cursor_y,
                            width: cw.rect.width,
                            height: cw.rect.height,
                        };
                        cursor_y += cw.rect.height + spacing;
                        self.collect_draw(
                            child_id, inner, opacity, Some(cr), child_clip, profile, out,
                        );
                    }
                }
            }
            WidgetKind::GridPanel { columns, spacing } => {
                let cols = resp_rule
                    .and_then(|r| r.columns)
                    .unwrap_or(columns)
                    .max(1);
                for (i, &child_id) in w.children.iter().enumerate() {
                    if let Some(cw) = self.widgets.get(&child_id) {
                        let col = i % cols;
                        let row = i / cols;
                        let cr = UiRect {
                            x: inner.x + col as f32 * (cw.rect.width + spacing),
                            y: inner.y + row as f32 * (cw.rect.height + spacing),
                            width: cw.rect.width,
                            height: cw.rect.height,
                        };
                        self.collect_draw(
                            child_id, inner, opacity, Some(cr), child_clip, profile, out,
                        );
                    }
                }
            }
            WidgetKind::UniformGrid {
                columns,
                rows,
                spacing,
            } => {
                let cols = resp_rule
                    .and_then(|r| r.columns)
                    .unwrap_or(columns)
                    .max(1);
                let rws = rows.max(1);
                let cell_w = ((inner.width - spacing * (cols.saturating_sub(1) as f32))
                    / cols as f32)
                    .max(1.0);
                let cell_h = ((inner.height - spacing * (rws.saturating_sub(1) as f32))
                    / rws as f32)
                    .max(1.0);
                for (i, &child_id) in w.children.iter().enumerate() {
                    let col = i % cols;
                    let row = i / cols;
                    let cr = UiRect {
                        x: inner.x + col as f32 * (cell_w + spacing),
                        y: inner.y + row as f32 * (cell_h + spacing),
                        width: cell_w,
                        height: cell_h,
                    };
                    self.collect_draw(child_id, inner, opacity, Some(cr), child_clip, profile, out);
                }
            }
            WidgetKind::DockPanel { spacing } => {
                let mut avail = inner;
                for &child_id in &w.children {
                    let Some(cw) = self.widgets.get(&child_id) else {
                        continue;
                    };
                    let cr = match cw.dock_edge.unwrap_or_default() {
                        advanced_system::DockEdge::Top => {
                            let h = cw.rect.height.min(avail.height);
                            let r = UiRect {
                                x: avail.x,
                                y: avail.y,
                                width: avail.width,
                                height: h,
                            };
                            avail.y += h + spacing;
                            avail.height = (avail.height - h - spacing).max(1.0);
                            r
                        }
                        advanced_system::DockEdge::Bottom => {
                            let h = cw.rect.height.min(avail.height);
                            let r = UiRect {
                                x: avail.x,
                                y: avail.y + avail.height - h,
                                width: avail.width,
                                height: h,
                            };
                            avail.height = (avail.height - h - spacing).max(1.0);
                            r
                        }
                        advanced_system::DockEdge::Left => {
                            let wd = cw.rect.width.min(avail.width);
                            let r = UiRect {
                                x: avail.x,
                                y: avail.y,
                                width: wd,
                                height: avail.height,
                            };
                            avail.x += wd + spacing;
                            avail.width = (avail.width - wd - spacing).max(1.0);
                            r
                        }
                        advanced_system::DockEdge::Right => {
                            let wd = cw.rect.width.min(avail.width);
                            let r = UiRect {
                                x: avail.x + avail.width - wd,
                                y: avail.y,
                                width: wd,
                                height: avail.height,
                            };
                            avail.width = (avail.width - wd - spacing).max(1.0);
                            r
                        }
                        advanced_system::DockEdge::Fill => avail,
                    };
                    self.collect_draw(child_id, inner, opacity, Some(cr), child_clip, profile, out);
                }
            }
            WidgetKind::ConstraintPanel => {
                for &child_id in &w.children {
                    if let Some(cw) = self.widgets.get(&child_id) {
                        let ca = cw.constraint_anchor.unwrap_or_default();
                        let x0 = inner.x + inner.width * (ca.left_pct * 0.01);
                        let x1 = inner.x + inner.width * (ca.right_pct * 0.01);
                        let y0 = inner.y + inner.height * (ca.top_pct * 0.01);
                        let y1 = inner.y + inner.height * (ca.bottom_pct * 0.01);
                        let span_w = (x1 - x0).max(cw.rect.width);
                        let span_h = (y1 - y0).max(cw.rect.height);
                        let cr = UiRect {
                            x: x0 + (span_w - cw.rect.width) * ca.bias_x.clamp(0.0, 1.0),
                            y: y0 + (span_h - cw.rect.height) * ca.bias_y.clamp(0.0, 1.0),
                            width: cw.rect.width,
                            height: cw.rect.height,
                        };
                        self.collect_draw(
                            child_id, inner, opacity, Some(cr), child_clip, profile, out,
                        );
                    }
                }
            }
            WidgetKind::SafeAreaBox { extra_padding } => {
                let safe = profile.safe_rect();
                let inset = UiRect {
                    x: safe.x + extra_padding,
                    y: safe.y + extra_padding,
                    width: (safe.width - extra_padding * 2.0).max(1.0),
                    height: (safe.height - extra_padding * 2.0).max(1.0),
                };
                for &child_id in &w.children {
                    self.collect_draw(child_id, inset, opacity, None, child_clip, profile, out);
                }
            }
            WidgetKind::AspectRatioBox { aspect_ratio } => {
                let ar = aspect_ratio.max(0.05);
                let (aw, ah) = if inner.width / inner.height.max(1.0) > ar {
                    (inner.height * ar, inner.height)
                } else {
                    (inner.width, inner.width / ar)
                };
                let fit = UiRect {
                    x: inner.x + (inner.width - aw) * 0.5,
                    y: inner.y + (inner.height - ah) * 0.5,
                    width: aw,
                    height: ah,
                };
                for &child_id in &w.children {
                    self.collect_draw(child_id, fit, opacity, None, child_clip, profile, out);
                }
            }
            WidgetKind::VirtualizedList {
                item_height,
                scroll_offset_y,
                ..
            } => {
                let ih = item_height.max(4.0);
                let first = (scroll_offset_y.max(0.0) / ih).floor() as usize;
                let max_vis = (inner.height / ih).ceil() as usize + 2;
                for (i, &child_id) in w.children.iter().enumerate().skip(first).take(max_vis) {
                    let cr = UiRect {
                        x: inner.x,
                        y: inner.y + i as f32 * ih - scroll_offset_y.max(0.0),
                        width: inner.width,
                        height: ih,
                    };
                    self.collect_draw(child_id, inner, opacity, Some(cr), child_clip, profile, out);
                }
            }
            WidgetKind::VirtualizedGrid {
                columns,
                cell_width,
                cell_height,
                spacing,
                scroll_offset_y,
                ..
            } => {
                let cols = columns.max(1);
                let row_step = (cell_height + spacing).max(4.0);
                let first_row = (scroll_offset_y.max(0.0) / row_step).floor() as usize;
                let vis_rows = (inner.height / row_step).ceil() as usize + 2;
                let start_idx = first_row * cols;
                let count = vis_rows * cols;
                for (i, &child_id) in w.children.iter().enumerate().skip(start_idx).take(count) {
                    let col = i % cols;
                    let row = i / cols;
                    let cr = UiRect {
                        x: inner.x + col as f32 * (cell_width + spacing),
                        y: inner.y + row as f32 * row_step - scroll_offset_y.max(0.0),
                        width: cell_width,
                        height: cell_height,
                    };
                    self.collect_draw(child_id, inner, opacity, Some(cr), child_clip, profile, out);
                }
            }
            WidgetKind::ScrollBox {
                horizontal,
                spacing,
            } => {
                let mut cursor = if horizontal { inner.x } else { inner.y };
                for &child_id in &w.children {
                    if let Some(cw) = self.widgets.get(&child_id) {
                        let cr = if horizontal {
                            let r = UiRect {
                                x: cursor,
                                y: inner.y,
                                width: cw.rect.width,
                                height: cw.rect.height,
                            };
                            cursor += cw.rect.width + spacing;
                            r
                        } else {
                            let r = UiRect {
                                x: inner.x,
                                y: cursor,
                                width: cw.rect.width,
                                height: cw.rect.height,
                            };
                            cursor += cw.rect.height + spacing;
                            r
                        };
                        if child_clip
                            .map(|cl| rects_overlap_ui(cl, cr))
                            .unwrap_or(true)
                        {
                            self.collect_draw(
                                child_id, inner, opacity, Some(cr), child_clip, profile, out,
                            );
                        }
                    }
                }
            }
            WidgetKind::WrapBox { spacing } => {
                let mut cx = inner.x;
                let mut cy = inner.y;
                let mut row_h = 0.0_f32;
                let max_x = inner.x + inner.width.max(40.0);
                for &child_id in &w.children {
                    if let Some(cw) = self.widgets.get(&child_id) {
                        if cx > inner.x && cx + cw.rect.width > max_x {
                            cx = inner.x;
                            cy += row_h + spacing;
                            row_h = 0.0;
                        }
                        let cr = UiRect {
                            x: cx,
                            y: cy,
                            width: cw.rect.width,
                            height: cw.rect.height,
                        };
                        cx += cw.rect.width + spacing;
                        row_h = row_h.max(cw.rect.height);
                        self.collect_draw(
                            child_id, inner, opacity, Some(cr), child_clip, profile, out,
                        );
                    }
                }
            }
            WidgetKind::WidgetSwitcher { active_index } => {
                if let Some(&child_id) = w.children.get(active_index) {
                    self.collect_draw(child_id, inner, opacity, None, child_clip, profile, out);
                }
            }
            WidgetKind::SizeBox {
                min_width,
                min_height,
            } => {
                let clamped = UiRect {
                    x: inner.x,
                    y: inner.y,
                    width: inner.width.max(min_width),
                    height: inner.height.max(min_height),
                };
                for &child_id in &w.children {
                    self.collect_draw(child_id, clamped, opacity, None, child_clip, profile, out);
                }
            }
            WidgetKind::ScaleBox { .. }
            | WidgetKind::Overlay
            | WidgetKind::Border { .. }
            | WidgetKind::BackgroundBlur { .. } => {
                for &child_id in &w.children {
                    self.collect_draw(child_id, inner, opacity, None, child_clip, profile, out);
                }
            }
            _ => {
                for &child_id in &w.children {
                    self.collect_draw(child_id, resolved, opacity, None, child_clip, profile, out);
                }
            }
        }
    }

    /// Preset 1: Modern Action/Survival HUD (Health + Stamina bars + 4 QuickSlots in HorizontalBox).
    pub fn create_default_hud(&mut self) -> WidgetId {
        let hud = self.add_root(
            Widget::new(
                "PlayerHUD",
                WidgetKind::HudLayer,
                UiRect {
                    x: 0.0,
                    y: 0.0,
                    width: 1280.0,
                    height: 720.0,
                },
            )
            .with_anchor(Anchor::Stretch),
        );

        self.add_child(
            hud,
            Widget::new(
                "HealthBar",
                WidgetKind::ProgressBar {
                    value: 85.0,
                    min: 0.0,
                    max: 100.0,
                    fill_color: UiColor::rgba(0.18, 0.80, 0.35, 1.0),
                    show_label: true,
                },
                UiRect {
                    x: 20.0,
                    y: 44.0,
                    width: 220.0,
                    height: 22.0,
                },
            )
            .with_binding("player.hp")
            .with_z(10),
        );

        self.add_child(
            hud,
            Widget::new(
                "StaminaBar",
                WidgetKind::ProgressBar {
                    value: 72.0,
                    min: 0.0,
                    max: 100.0,
                    fill_color: UiColor::rgba(0.15, 0.62, 0.95, 1.0),
                    show_label: true,
                },
                UiRect {
                    x: 20.0,
                    y: 72.0,
                    width: 185.0,
                    height: 16.0,
                },
            )
            .with_binding("player.stamina")
            .with_z(10),
        );

        let bar = self.add_child(
            hud,
            Widget::new(
                "QuickSlotBar",
                WidgetKind::HorizontalBox { spacing: 8.0 },
                UiRect {
                    x: 20.0,
                    y: -74.0,
                    width: 240.0,
                    height: 58.0,
                },
            )
            .with_anchor(Anchor::BottomLeft)
            .with_z(10),
        );

        for i in 0..4u32 {
            self.add_child(
                bar,
                Widget::new(
                    format!("QuickSlot_{}", i + 1),
                    WidgetKind::Slot {
                        slot_index: i,
                        item_id: match i {
                            0 => Some("Flashlight".into()),
                            1 => Some("Key".into()),
                            _ => None,
                        },
                        count: if i < 2 { 1 } else { 0 },
                        icon: None,
                    },
                    UiRect {
                        x: 0.0,
                        y: 0.0,
                        width: 48.0,
                        height: 48.0,
                    },
                )
                .with_z(11),
            );
        }
        hud
    }

    /// Preset 2: Centered Survival/RPG Inventory Modal with 3x2 GridPanel + Interactive Close Button.
    pub fn create_inventory_modal(&mut self) -> WidgetId {
        let modal = self.add_root(
            Widget::new(
                "InventoryModal",
                WidgetKind::Modal {
                    title: "Inventory (GridPanel)".into(),
                    backdrop_opacity: 0.45,
                },
                UiRect {
                    x: 0.0,
                    y: 0.0,
                    width: 290.0,
                    height: 225.0,
                },
            )
            .with_anchor(Anchor::Center)
            .with_z(50),
        );
        let grid = self.add_child(
            modal,
            Widget::new(
                "InventoryGrid",
                WidgetKind::GridPanel {
                    columns: 4,
                    spacing: 8.0,
                },
                UiRect {
                    x: 14.0,
                    y: 36.0,
                    width: 260.0,
                    height: 130.0,
                },
            )
            .with_z(51),
        );
        for i in 0..8u32 {
            self.add_child(
                grid,
                Widget::new(
                    format!("InvSlot_{}", i + 1),
                    WidgetKind::Slot {
                        slot_index: i,
                        item_id: if i == 0 { Some("Medkit".into()) } else { None },
                        count: if i == 0 { 2 } else { 0 },
                        icon: None,
                    },
                    UiRect {
                        x: 0.0,
                        y: 0.0,
                        width: 52.0,
                        height: 52.0,
                    },
                )
                .with_z(52),
            );
        }
        self.add_child(
            modal,
            Widget::new(
                "Btn_UseItem",
                WidgetKind::Button {
                    label: "Use Selected Item".into(),
                    on_click_hook: "ui.inventory_use".into(),
                },
                UiRect {
                    x: 16.0,
                    y: 184.0,
                    width: 258.0,
                    height: 28.0,
                },
            )
            .with_z(52),
        );
        modal
    }

    /// Preset 3: AAA Main Menu Template (Title, Play, Settings, Quit + Quality Dropdown).
    pub fn create_main_menu_template(&mut self) -> WidgetId {
        let root = self.add_root(
            Widget::new(
                "MainMenuCanvas",
                WidgetKind::Canvas,
                UiRect {
                    x: 0.0,
                    y: 0.0,
                    width: 1280.0,
                    height: 720.0,
                },
            )
            .with_anchor(Anchor::Stretch),
        );
        let mut panel = Widget::new(
            "MenuPanel",
            WidgetKind::Panel { title: None },
            UiRect {
                x: 72.0,
                y: 0.0,
                width: 320.0,
                height: 420.0,
            },
        )
        .with_anchor(Anchor::CenterLeft)
        .with_z(10);
        panel.style.background = UiColor::rgba(0.08, 0.09, 0.13, 0.92);
        panel.style.gradient_end = Some(UiColor::rgba(0.04, 0.06, 0.10, 0.96));
        panel.style.shadow_enabled = true;
        panel.style.corner_radius = 10.0;
        let panel_id = self.add_child(root, panel);

        self.add_child(
            panel_id,
            Widget::new(
                "GameTitle",
                WidgetKind::Text {
                    content: "PROJECT ENGINE".into(),
                    font_size: 26.0,
                    color: UiColor::WHITE,
                },
                UiRect {
                    x: 24.0,
                    y: 28.0,
                    width: 270.0,
                    height: 34.0,
                },
            )
            .with_z(11),
        );
        self.add_child(
            panel_id,
            Widget::new(
                "TitleDivider",
                WidgetKind::Divider {
                    horizontal: true,
                    thickness: 2.0,
                },
                UiRect {
                    x: 24.0,
                    y: 70.0,
                    width: 270.0,
                    height: 4.0,
                },
            )
            .with_z(11),
        );

        let mut btn_play = Widget::new(
            "Btn_Continue",
            WidgetKind::Button {
                label: "PLAY GAME".into(),
                on_click_hook: "ui.menu_play".into(),
            },
            UiRect {
                x: 24.0,
                y: 96.0,
                width: 270.0,
                height: 42.0,
            },
        )
        .with_z(11);
        btn_play.style.background = UiColor::ACCENT;
        btn_play.style.corner_radius = 6.0;
        self.add_child(panel_id, btn_play);

        self.add_child(
            panel_id,
            Widget::new(
                "Btn_LoadGame",
                WidgetKind::Button {
                    label: "LOAD LEVEL".into(),
                    on_click_hook: "ui.menu_load".into(),
                },
                UiRect {
                    x: 24.0,
                    y: 150.0,
                    width: 270.0,
                    height: 38.0,
                },
            )
            .with_z(11),
        );
        self.add_child(
            panel_id,
            Widget::new(
                "QualitySelector",
                WidgetKind::ComboBox {
                    options: vec!["Ultra".into(), "High".into(), "Medium".into()],
                    selected_index: 0,
                    on_change_hook: "ui.quality_changed".into(),
                },
                UiRect {
                    x: 24.0,
                    y: 204.0,
                    width: 270.0,
                    height: 34.0,
                },
            )
            .with_z(11),
        );
        self.add_child(
            panel_id,
            Widget::new(
                "ProfileName",
                WidgetKind::TextInput {
                    text: "Commander".into(),
                    placeholder: "Enter player name...".into(),
                    on_submit_hook: "ui.profile_submit".into(),
                },
                UiRect {
                    x: 24.0,
                    y: 254.0,
                    width: 270.0,
                    height: 34.0,
                },
            )
            .with_z(11),
        );
        self.add_child(
            panel_id,
            Widget::new(
                "Btn_Quit",
                WidgetKind::Button {
                    label: "QUIT TO DESKTOP".into(),
                    on_click_hook: "ui.menu_quit".into(),
                },
                UiRect {
                    x: 24.0,
                    y: 350.0,
                    width: 270.0,
                    height: 38.0,
                },
            )
            .with_z(11),
        );
        root
    }

    /// Preset 4: Modern RPG Radial HUD (Radial HP Gauge, Stamina Bar, Quest Tracker, Quickbar).
    pub fn create_rpg_hud_template(&mut self) -> WidgetId {
        let root = self.add_root(
            Widget::new(
                "RpgHudCanvas",
                WidgetKind::HudLayer,
                UiRect {
                    x: 0.0,
                    y: 0.0,
                    width: 1280.0,
                    height: 720.0,
                },
            )
            .with_anchor(Anchor::Stretch),
        );
        self.add_child(
            root,
            Widget::new(
                "RadialHealth",
                WidgetKind::RadialGauge {
                    value: 85.0,
                    min: 0.0,
                    max: 100.0,
                    fill_color: UiColor::rgba(0.18, 0.84, 0.42, 1.0),
                    thickness: 10.0,
                    label: "HP".into(),
                },
                UiRect {
                    x: 24.0,
                    y: 24.0,
                    width: 92.0,
                    height: 92.0,
                },
            )
            .with_binding("player.hp")
            .with_z(12),
        );
        self.add_child(
            root,
            Widget::new(
                "StaminaBar",
                WidgetKind::ProgressBar {
                    value: 72.0,
                    min: 0.0,
                    max: 100.0,
                    fill_color: UiColor::rgba(0.18, 0.62, 0.96, 1.0),
                    show_label: true,
                },
                UiRect {
                    x: 128.0,
                    y: 58.0,
                    width: 190.0,
                    height: 22.0,
                },
            )
            .with_binding("player.stamina")
            .with_z(12),
        );
        let mut quest_panel = Widget::new(
            "QuestTracker",
            WidgetKind::Panel {
                title: Some("ACTIVE QUEST".into()),
            },
            UiRect {
                x: -24.0,
                y: 24.0,
                width: 250.0,
                height: 84.0,
            },
        )
        .with_anchor(Anchor::TopRight)
        .with_z(12);
        quest_panel.style.shadow_enabled = true;
        let qp = self.add_child(root, quest_panel);
        self.add_child(
            qp,
            Widget::new(
                "QuestObjectiveText",
                WidgetKind::Text {
                    content: "Explore Current Objective".into(),
                    font_size: 13.0,
                    color: UiColor::rgba(0.95, 0.85, 0.45, 1.0),
                },
                UiRect {
                    x: 10.0,
                    y: 34.0,
                    width: 230.0,
                    height: 22.0,
                },
            )
            .with_z(13),
        );
        root
    }

    /// Preset 5: Centered Pause Menu Modal with Resume / Audio Volume / Main Menu.
    pub fn create_pause_menu_template(&mut self) -> WidgetId {
        let modal = self.add_root(
            Widget::new(
                "PauseModal",
                WidgetKind::Modal {
                    title: "GAME PAUSED".into(),
                    backdrop_opacity: 0.55,
                },
                UiRect {
                    x: 0.0,
                    y: 0.0,
                    width: 320.0,
                    height: 250.0,
                },
            )
            .with_anchor(Anchor::Center)
            .with_z(80),
        );
        self.add_child(
            modal,
            Widget::new(
                "Btn_Resume",
                WidgetKind::Button {
                    label: "RESUME".into(),
                    on_click_hook: "ui.pause_resume".into(),
                },
                UiRect {
                    x: 24.0,
                    y: 44.0,
                    width: 272.0,
                    height: 36.0,
                },
            )
            .with_z(81),
        );
        self.add_child(
            modal,
            Widget::new(
                "MasterVolume",
                WidgetKind::Slider {
                    value: 0.8,
                    min: 0.0,
                    max: 1.0,
                    on_change_hook: "audio.master_volume".into(),
                },
                UiRect {
                    x: 24.0,
                    y: 102.0,
                    width: 272.0,
                    height: 26.0,
                },
            )
            .with_z(81),
        );
        self.add_child(
            modal,
            Widget::new(
                "Chk_Subtitles",
                WidgetKind::Checkbox {
                    checked: true,
                    label: "Show Subtitles".into(),
                    on_toggle_hook: "ui.subtitles".into(),
                },
                UiRect {
                    x: 24.0,
                    y: 144.0,
                    width: 200.0,
                    height: 24.0,
                },
            )
            .with_z(81),
        );
        self.add_child(
            modal,
            Widget::new(
                "Btn_ExitMenu",
                WidgetKind::Button {
                    label: "RETURN TO MAIN MENU".into(),
                    on_click_hook: "ui.pause_exit".into(),
                },
                UiRect {
                    x: 24.0,
                    y: 192.0,
                    width: 272.0,
                    height: 36.0,
                },
            )
            .with_z(81),
        );
        modal
    }
}

fn intersect_ui_rect(a: UiRect, b: UiRect) -> UiRect {
    let x0 = a.x.max(b.x);
    let y0 = a.y.max(b.y);
    let x1 = (a.x + a.width).min(b.x + b.width);
    let y1 = (a.y + a.height).min(b.y + b.height);
    UiRect {
        x: x0,
        y: y0,
        width: (x1 - x0).max(0.0),
        height: (y1 - y0).max(0.0),
    }
}

fn rects_overlap_ui(a: UiRect, b: UiRect) -> bool {
    a.x < b.x + b.width
        && a.x + a.width > b.x
        && a.y < b.y + b.height
        && a.y + a.height > b.y
}

fn resolve_anchor(anchor: Anchor, local: UiRect, parent: UiRect) -> UiRect {
    match anchor {
        Anchor::TopLeft => UiRect {
            x: parent.x + local.x,
            y: parent.y + local.y,
            ..local
        },
        Anchor::TopCenter => UiRect {
            x: parent.x + (parent.width - local.width) * 0.5 + local.x,
            y: parent.y + local.y,
            ..local
        },
        Anchor::TopRight => UiRect {
            x: parent.x + parent.width - local.width + local.x,
            y: parent.y + local.y,
            ..local
        },
        Anchor::CenterLeft => UiRect {
            x: parent.x + local.x,
            y: parent.y + (parent.height - local.height) * 0.5 + local.y,
            ..local
        },
        Anchor::Center => UiRect {
            x: parent.x + (parent.width - local.width) * 0.5 + local.x,
            y: parent.y + (parent.height - local.height) * 0.5 + local.y,
            ..local
        },
        Anchor::CenterRight => UiRect {
            x: parent.x + parent.width - local.width + local.x,
            y: parent.y + (parent.height - local.height) * 0.5 + local.y,
            ..local
        },
        Anchor::BottomLeft => UiRect {
            x: parent.x + local.x,
            y: parent.y + parent.height + local.y,
            ..local
        },
        Anchor::BottomCenter => UiRect {
            x: parent.x + (parent.width - local.width) * 0.5 + local.x,
            y: parent.y + parent.height + local.y,
            ..local
        },
        Anchor::BottomRight => UiRect {
            x: parent.x + parent.width - local.width + local.x,
            y: parent.y + parent.height + local.y,
            ..local
        },
        Anchor::Stretch => parent,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ui_flex_grid_and_data_binding() {
        let mut tree = UiTree::new();
        tree.data.floats.insert("player.hp".into(), 42.0);
        tree.create_default_hud();
        tree.create_inventory_modal();

        let cmds = tree.build_draw_list(1280.0, 720.0);
        assert!(cmds.len() >= 14);
        let hp = cmds.iter().find(|c| c.name == "HealthBar").unwrap();
        match hp.kind {
            WidgetKind::ProgressBar { value, .. } => assert_eq!(value, 42.0),
            _ => panic!("Expected ProgressBar"),
        }

        // Verify new RPG Radial HUD template & RadialGauge data-binding
        let mut rpg = UiTree::new();
        rpg.data.floats.insert("player.hp".into(), 63.0);
        rpg.create_rpg_hud_template();
        let rpg_cmds = rpg.build_draw_list(1280.0, 720.0);
        let gauge = rpg_cmds.iter().find(|c| c.name == "RadialHealth").unwrap();
        match gauge.kind {
            WidgetKind::RadialGauge { value, .. } => assert_eq!(value, 63.0),
            _ => panic!("Expected RadialGauge"),
        }
    }
}
