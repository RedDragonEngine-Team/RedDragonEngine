//! Mandato 50 (WS03–WS18, WS63) — Advanced DragonUI Core Systems:
//! - Extreme Visual Styling (multi-stop gradients, chamfers, skews, glows, shadows, SVG/vector polygon masks & earcut triangulation)
//! - Advanced Progress & Gauge System (`GaugeConfig` with delayed damage trail, shield/bonus/regen layers, segmented variable weights, critical pulse, tick marks)
//! - Canonical 60+ Typed UI Event Model (`Capture -> Target -> Bubble`, pointer capture, deferred safe mutation queue, Blueprint/Command/Anim/Audio bindings)
//! - Composable UI State Machine (standard + custom semantic states with priority & animated transitions)
//! - Keyframe Timeline & Cubic-Bézier / Spring UI Animation Sequencer
//! - Observable MVVM `PropertyPath` Data Binding (OneWay, TwoWay, OneTime, converters, formatters, collections, incremental dirty push)
//! - Validated Command-Driven Drag & Drop (`UiGameplayCommand` emission without direct inventory mutation)
//! - Game-Agnostic Cartographic Vector Model (`CartographicViewData`) for Minimap & WorldMap widgets.

use crate::animation::{Easing, SpringState};
use crate::style::{StateStyleOverride, WidgetStateFlags};
use crate::{UiColor, UiRect, WidgetId};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

// ============================================================================
// 1. EXTREME VISUAL CUSTOMIZATION & VECTOR / SVG POLYGONS (WS06)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GradientStop {
    pub offset: f32,
    pub color: UiColor,
}

impl GradientStop {
    pub const fn new(offset: f32, color: UiColor) -> Self {
        Self { offset, color }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum GradientKind {
    #[default]
    Linear,
    Radial,
    Angular,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ShadowSpec {
    pub offset: [f32; 2],
    pub blur: f32,
    pub spread: f32,
    pub color: UiColor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum UiBlendMode {
    #[default]
    Alpha,
    Additive,
    Multiply,
    Screen,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum HitTestVisibility {
    /// Receives hit-tests and children receive hit-tests.
    #[default]
    Visible,
    /// Self is click-through, but children still receive hit-tests (ideal for HUD root Canvas/Overlay).
    SelfHitTestInvisible,
    /// Entire subtree is click-through (pure visual overlay / vignette / banner).
    HitTestInvisible,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DockEdge {
    Top,
    Bottom,
    Left,
    Right,
    #[default]
    Fill,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ConstraintAnchor {
    pub left_pct: f32,
    pub top_pct: f32,
    pub right_pct: f32,
    pub bottom_pct: f32,
    pub bias_x: f32,
    pub bias_y: f32,
}

impl Default for ConstraintAnchor {
    fn default() -> Self {
        Self {
            left_pct: 0.0,
            top_pct: 0.0,
            right_pct: 100.0,
            bottom_pct: 100.0,
            bias_x: 0.5,
            bias_y: 0.5,
        }
    }
}

/// Evaluates a multi-stop gradient at normalized parameter `t` in `[0.0, 1.0]`.
pub fn sample_gradient(stops: &[GradientStop], t: f32, fallback: UiColor) -> UiColor {
    if stops.is_empty() {
        return fallback;
    }
    if stops.len() == 1 {
        return stops[0].color;
    }
    let t = t.clamp(0.0, 1.0);
    if t <= stops[0].offset {
        return stops[0].color;
    }
    for pair in stops.windows(2) {
        let a = pair[0];
        let b = pair[1];
        if t <= b.offset {
            let span = (b.offset - a.offset).max(1e-5);
            let u = ((t - a.offset) / span).clamp(0.0, 1.0);
            return lerp_color(a.color, b.color, u);
        }
    }
    stops.last().map(|s| s.color).unwrap_or(fallback)
}

#[inline]
pub fn lerp_color(a: UiColor, b: UiColor, t: f32) -> UiColor {
    let t = t.clamp(0.0, 1.0);
    UiColor::rgba(
        a.r + (b.r - a.r) * t,
        a.g + (b.g - a.g) * t,
        a.b + (b.b - a.b) * t,
        a.a + (b.a - a.a) * t,
    )
}

/// Builds a chamfered + skewed polygon inside `rect` in screen pixels.
/// `chamfer = [tl, tr, br, bl]` in pixels; `skew_x` shifts the top edge horizontally (trapezoid/parallelogram).
pub fn build_chamfer_skew_polygon(rect: UiRect, chamfer: [f32; 4], skew_x: f32) -> Vec<[f32; 2]> {
    let max_c = (rect.width.min(rect.height) * 0.48).max(0.0);
    let tl = chamfer[0].clamp(0.0, max_c);
    let tr = chamfer[1].clamp(0.0, max_c);
    let br = chamfer[2].clamp(0.0, max_c);
    let bl = chamfer[3].clamp(0.0, max_c);

    let x0 = rect.x;
    let x1 = rect.x + rect.width;
    let y0 = rect.y;
    let y1 = rect.y + rect.height;

    let mut pts = Vec::with_capacity(8);
    if tl > 0.25 {
        pts.push([x0 + skew_x + tl, y0]);
    } else {
        pts.push([x0 + skew_x, y0]);
    }
    if tr > 0.25 {
        pts.push([x1 + skew_x - tr, y0]);
        pts.push([x1 + skew_x, y0 + tr]);
    } else {
        pts.push([x1 + skew_x, y0]);
    }
    if br > 0.25 {
        pts.push([x1, y1 - br]);
        pts.push([x1 - br, y1]);
    } else {
        pts.push([x1, y1]);
    }
    if bl > 0.25 {
        pts.push([x0 + bl, y1]);
        pts.push([x0, y1 - bl]);
    } else {
        pts.push([x0, y1]);
    }
    if tl > 0.25 {
        pts.push([x0 + skew_x, y0 + tl]);
    }
    pts
}

/// Safe, zero-eval SVG path (`d="..."`) importer supporting `M`, `L`, `H`, `V`, `Q`, `C`, `Z`
/// (both absolute and relative) and normalizing or returning 2D vertices (`WS06`).
pub fn parse_svg_polygon_path(d: &str) -> Vec<[f32; 2]> {
    let mut pts: Vec<[f32; 2]> = Vec::new();
    let mut tokens: Vec<String> = Vec::new();
    let mut cur = String::new();
    for ch in d.chars() {
        if ch.is_ascii_alphabetic() {
            if !cur.is_empty() {
                tokens.push(std::mem::take(&mut cur));
            }
            tokens.push(ch.to_string());
        } else if ch == ',' || ch.is_ascii_whitespace() {
            if !cur.is_empty() {
                tokens.push(std::mem::take(&mut cur));
            }
        } else if ch == '-' && !cur.is_empty() && !cur.ends_with('e') && !cur.ends_with('E') {
            tokens.push(std::mem::take(&mut cur));
            cur.push(ch);
        } else {
            cur.push(ch);
        }
    }
    if !cur.is_empty() {
        tokens.push(cur);
    }

    let mut idx = 0usize;
    let mut cmd = 'M';
    let mut pen = [0.0f32, 0.0f32];
    let next_f = |tokens: &[String], idx: &mut usize| -> Option<f32> {
        let val = tokens.get(*idx)?.parse::<f32>().ok()?;
        *idx += 1;
        Some(val)
    };

    while idx < tokens.len() {
        if tokens[idx].len() == 1 && tokens[idx].chars().next().unwrap().is_ascii_alphabetic() {
            cmd = tokens[idx].chars().next().unwrap();
            idx += 1;
            if cmd == 'Z' || cmd == 'z' {
                continue;
            }
        }
        match cmd {
            'M' | 'L' => {
                let (Some(x), Some(y)) = (next_f(&tokens, &mut idx), next_f(&tokens, &mut idx))
                else {
                    break;
                };
                pen = [x, y];
                pts.push(pen);
                if cmd == 'M' {
                    cmd = 'L';
                }
            }
            'm' | 'l' => {
                let (Some(dx), Some(dy)) = (next_f(&tokens, &mut idx), next_f(&tokens, &mut idx))
                else {
                    break;
                };
                pen = [pen[0] + dx, pen[1] + dy];
                pts.push(pen);
                if cmd == 'm' {
                    cmd = 'l';
                }
            }
            'H' => {
                let Some(x) = next_f(&tokens, &mut idx) else {
                    break;
                };
                pen[0] = x;
                pts.push(pen);
            }
            'h' => {
                let Some(dx) = next_f(&tokens, &mut idx) else {
                    break;
                };
                pen[0] += dx;
                pts.push(pen);
            }
            'V' => {
                let Some(y) = next_f(&tokens, &mut idx) else {
                    break;
                };
                pen[1] = y;
                pts.push(pen);
            }
            'v' => {
                let Some(dy) = next_f(&tokens, &mut idx) else {
                    break;
                };
                pen[1] += dy;
                pts.push(pen);
            }
            'Q' => {
                let (Some(cx), Some(cy), Some(x), Some(y)) = (
                    next_f(&tokens, &mut idx),
                    next_f(&tokens, &mut idx),
                    next_f(&tokens, &mut idx),
                    next_f(&tokens, &mut idx),
                ) else {
                    break;
                };
                let p0 = pen;
                for s in 1..=6 {
                    let t = s as f32 / 6.0;
                    let u = 1.0 - t;
                    pts.push([
                        u * u * p0[0] + 2.0 * u * t * cx + t * t * x,
                        u * u * p0[1] + 2.0 * u * t * cy + t * t * y,
                    ]);
                }
                pen = [x, y];
            }
            'C' => {
                let (Some(c1x), Some(c1y), Some(c2x), Some(c2y), Some(x), Some(y)) = (
                    next_f(&tokens, &mut idx),
                    next_f(&tokens, &mut idx),
                    next_f(&tokens, &mut idx),
                    next_f(&tokens, &mut idx),
                    next_f(&tokens, &mut idx),
                    next_f(&tokens, &mut idx),
                ) else {
                    break;
                };
                let p0 = pen;
                for s in 1..=8 {
                    let t = s as f32 / 8.0;
                    pts.push(crate::eval_cubic_bezier(p0, [c1x, c1y], [c2x, c2y], [x, y], t));
                }
                pen = [x, y];
            }
            _ => {
                idx += 1;
            }
        }
    }
    pts
}

/// Triangulates arbitrary convex OR concave 2D polygons using `earcutr` (`WS06`, `WS17`).
pub fn triangulate_polygon_2d(points: &[[f32; 2]]) -> Vec<u32> {
    if points.len() < 3 {
        return Vec::new();
    }
    let mut flat = Vec::with_capacity(points.len() * 2);
    for p in points {
        flat.push(p[0] as f64);
        flat.push(p[1] as f64);
    }
    earcutr::earcut(&flat, &[], 2)
        .unwrap_or_default()
        .into_iter()
        .map(|i| i as u32)
        .collect()
}

// ============================================================================
// 2. ADVANCED PROGRESS & GAUGE SYSTEM (WS07)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum GaugeOrientation {
    #[default]
    Horizontal,
    Vertical,
    Radial,
    Bidirectional,
    AlongPath,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum GaugeLabelMode {
    #[default]
    None,
    Numeric,
    Fraction,
    Percent,
    Custom(String),
}

/// Complete configurable gauge & multi-layer progress specification (`WS07`).
/// Every visual layer (trapezoidal metallic frame, gradient fill, glowing border, delayed damage
/// bar, shield/bonus/regen overlay, variable segments, critical pulse, tick marks) is independently editable!
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GaugeConfig {
    pub value: f32,
    pub min: f32,
    pub max: f32,
    #[serde(default)]
    pub orientation: GaugeOrientation,
    #[serde(default)]
    pub reverse_fill: bool,
    /// Number of segments (`0` or `1` = continuous bar; `5` = 5 slanted energy segments).
    #[serde(default)]
    pub segments: u32,
    /// Optional relative weights per segment (allows segments of different sizes!).
    #[serde(default)]
    pub segment_weights: Vec<f32>,
    #[serde(default = "default_seg_gap")]
    pub segment_gap: f32,
    /// Horizontal slant in pixels for trapezoidal/parallelogram bars.
    #[serde(default)]
    pub skew_x: f32,
    /// Asymmetric corner diagonal cuts `[tl, tr, br, bl]`.
    #[serde(default)]
    pub chamfer: [f32; 4],
    pub fill_color: UiColor,
    #[serde(default)]
    pub fill_gradient: Vec<GradientStop>,
    #[serde(default)]
    pub fill_texture: Option<String>,
    /// Delayed damage trail value (auto-decays smoothly when `None` or driven by MVVM binding).
    #[serde(default)]
    pub trail_value: Option<f32>,
    #[serde(default = "default_trail_color")]
    pub trail_color: UiColor,
    /// Shield overlay value rendered above or extending current fill.
    #[serde(default)]
    pub shield_value: Option<f32>,
    #[serde(default = "default_shield_color")]
    pub shield_color: UiColor,
    /// Temporary bonus / overcharge overlay.
    #[serde(default)]
    pub bonus_value: Option<f32>,
    #[serde(default = "default_bonus_color")]
    pub bonus_color: UiColor,
    /// Regeneration / heal preview value.
    #[serde(default)]
    pub regen_preview: Option<f32>,
    /// Incoming cost / damage preview value.
    #[serde(default)]
    pub damage_preview: Option<f32>,
    /// Normalized threshold (`0.0..1.0`, e.g. `0.25`) below which critical state & pulse activate.
    #[serde(default = "default_crit_thresh")]
    pub critical_threshold: f32,
    #[serde(default = "default_crit_hz")]
    pub critical_pulse_hz: f32,
    #[serde(default)]
    pub allow_overflow: bool,
    #[serde(default = "default_overflow_color")]
    pub overflow_color: UiColor,
    /// Normalized tick/phase positions (`[0.25, 0.5, 0.75]` for boss phases).
    #[serde(default)]
    pub tick_marks: Vec<f32>,
    #[serde(default)]
    pub label_mode: GaugeLabelMode,
    /// Optional custom normalized `[0..1, 0..1]` polygon mask allowing arbitrary non-rectangular HP bars.
    #[serde(default)]
    pub mask_polygon: Vec<[f32; 2]>,
}

fn default_seg_gap() -> f32 {
    4.0
}
fn default_trail_color() -> UiColor {
    UiColor::rgba(1.0, 0.68, 0.25, 0.95)
}
fn default_shield_color() -> UiColor {
    UiColor::rgba(0.22, 0.87, 1.0, 0.88)
}
fn default_bonus_color() -> UiColor {
    UiColor::rgba(0.64, 0.17, 1.0, 0.90)
}
fn default_crit_thresh() -> f32 {
    0.25
}
fn default_crit_hz() -> f32 {
    3.5
}
fn default_overflow_color() -> UiColor {
    UiColor::rgba(1.0, 0.84, 0.25, 1.0)
}

impl Default for GaugeConfig {
    fn default() -> Self {
        Self {
            value: 100.0,
            min: 0.0,
            max: 100.0,
            orientation: GaugeOrientation::Horizontal,
            reverse_fill: false,
            segments: 0,
            segment_weights: Vec::new(),
            segment_gap: 4.0,
            skew_x: 10.0,
            chamfer: [4.0, 2.0, 4.0, 2.0],
            fill_color: UiColor::rgba(0.95, 0.13, 0.27, 1.0),
            fill_gradient: vec![
                GradientStop::new(0.0, UiColor::rgba(0.72, 0.07, 0.18, 1.0)),
                GradientStop::new(0.6, UiColor::rgba(0.95, 0.13, 0.27, 1.0)),
                GradientStop::new(1.0, UiColor::rgba(1.0, 0.36, 0.42, 1.0)),
            ],
            fill_texture: None,
            trail_value: Some(100.0),
            trail_color: default_trail_color(),
            shield_value: None,
            shield_color: default_shield_color(),
            bonus_value: None,
            bonus_color: default_bonus_color(),
            regen_preview: None,
            damage_preview: None,
            critical_threshold: 0.25,
            critical_pulse_hz: 3.5,
            allow_overflow: false,
            overflow_color: default_overflow_color(),
            tick_marks: Vec::new(),
            label_mode: GaugeLabelMode::Fraction,
            mask_polygon: Vec::new(),
        }
    }
}

impl GaugeConfig {
    pub fn normalized(&self, v: f32) -> f32 {
        let span = (self.max - self.min).abs().max(1e-5);
        let raw = (v - self.min) / span;
        if self.allow_overflow {
            raw.max(0.0)
        } else {
            raw.clamp(0.0, 1.0)
        }
    }

    pub fn is_critical(&self) -> bool {
        self.critical_threshold > 0.0 && self.normalized(self.value) <= self.critical_threshold
    }

    pub fn formatted_label(&self) -> Option<String> {
        match &self.label_mode {
            GaugeLabelMode::None => None,
            GaugeLabelMode::Numeric => Some(format!("{:.0}", self.value)),
            GaugeLabelMode::Fraction => Some(format!("{:.0} / {:.0}", self.value, self.max)),
            GaugeLabelMode::Percent => {
                Some(format!("{:.0}%", self.normalized(self.value) * 100.0))
            }
            GaugeLabelMode::Custom(tpl) => Some(
                tpl.replace("{value}", &format!("{:.0}", self.value))
                    .replace("{max}", &format!("{:.0}", self.max))
                    .replace(
                        "{pct}",
                        &format!("{:.0}", self.normalized(self.value) * 100.0),
                    ),
            ),
        }
    }
}

// ============================================================================
// 3. CANONICAL TYPED UI EVENT SYSTEM & PROPAGATION (WS10, WS11)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum CanonicalUiEventType {
    // Pointer & Mouse
    OnPointerEnter,
    OnPointerLeave,
    OnPointerMove,
    OnPointerDown,
    OnPointerUp,
    OnPointerCancel,
    OnClick,
    OnDoubleClick,
    OnRightClick,
    OnMiddleClick,
    OnHover,
    OnHoverStart,
    OnHoverEnd,
    OnLongPress,
    OnWheel,
    // Drag & Drop
    OnDragStart,
    OnDragMove,
    OnDragEnter,
    OnDragOver,
    OnDragLeave,
    OnDrop,
    OnDragEnd,
    OnDragCancel,
    // Focus & Navigation
    OnFocus,
    OnFocusLost,
    OnFocusWithin,
    OnFocusWithinLost,
    OnNavigationEnter,
    OnNavigationExit,
    OnNavigateUp,
    OnNavigateDown,
    OnNavigateLeft,
    OnNavigateRight,
    OnSubmit,
    OnCancel,
    // Keyboard & Gamepad
    OnKeyDown,
    OnKeyUp,
    OnKeyRepeat,
    OnTextInput,
    OnGamepadButtonDown,
    OnGamepadButtonUp,
    OnAnalogInput,
    OnActionPressed,
    OnActionReleased,
    // Value & State
    OnValueChanged,
    OnValueCommitted,
    OnSelectionChanged,
    OnChecked,
    OnUnchecked,
    OnEnabled,
    OnDisabled,
    OnVisibilityChanged,
    OnExpanded,
    OnCollapsed,
    OnOpen,
    OnClose,
    // Lifecycle & Layout
    OnCreated,
    OnMounted,
    OnUnmounted,
    OnDestroyed,
    OnLayoutChanged,
    OnResize,
    OnAnimationStarted,
    OnAnimationFinished,
    OnAnimationInterrupted,
    OnTransitionStarted,
    OnTransitionFinished,
    OnDataChanged,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UiEventPayload {
    pub pointer_pos: Option<[f32; 2]>,
    pub wheel_delta: Option<[f32; 2]>,
    pub key_or_action: Option<String>,
    pub text: Option<String>,
    pub float_value: Option<f32>,
    pub bool_value: Option<bool>,
    pub index_value: Option<usize>,
    pub drag_payload: Option<TypedDragPayload>,
    pub rect: Option<UiRect>,
}

/// Declarative action executed when a widget receives a `CanonicalUiEventType` (`WS10`, `WS21`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum UiEventBindingAction {
    BlueprintGraphEvent {
        event_node: String,
    },
    GameplayCommand {
        command: String,
        argument: String,
    },
    PlayUiAnimation {
        clip_name: String,
    },
    PlayAudioCue {
        cue_id: String,
    },
    SetWidgetProperty {
        target_widget_name: Option<String>,
        property: String,
        value: serde_json::Value,
    },
    EmitCustomEvent {
        topic: String,
        payload: serde_json::Value,
    },
    StopPropagation,
    PreventDefault,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WidgetEventRule {
    pub event_type: CanonicalUiEventType,
    /// Listen during `Capture` (`true`) or `Target/Bubble` (`false`, default).
    #[serde(default)]
    pub capture_phase: bool,
    pub actions: Vec<UiEventBindingAction>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiEventTraceEntry {
    pub sequence: u64,
    pub event_type: CanonicalUiEventType,
    pub target_widget: WidgetId,
    pub current_widget: WidgetId,
    pub phase: String,
    pub stopped: bool,
}

// ============================================================================
// 4. UI STATE MACHINE WITH CUSTOM SEMANTIC STATES (WS12)
// ============================================================================

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WidgetStateMachine {
    pub standard_flags: WidgetStateFlags,
    /// Arbitrary custom semantic states (e.g. `"LowHealth"`, `"CriticalHealth"`, `"AbilityReady"`,
    /// `"TargetLocked"`, `"QuestCompleted"`, `"ItemLegendary"`, `"DialogueSpeaking"`).
    pub custom_states: BTreeSet<String>,
    /// Smooth 0..1 transition blend weights per state name.
    #[serde(default)]
    pub state_weights: BTreeMap<String, f32>,
}

impl WidgetStateMachine {
    pub fn set_custom_state(&mut self, name: impl Into<String>, active: bool) {
        let n = name.into();
        if active {
            self.custom_states.insert(n);
        } else {
            self.custom_states.remove(&n);
        }
    }

    pub fn has_custom_state(&self, name: &str) -> bool {
        self.custom_states.contains(name)
    }

    pub fn tick_transitions(&mut self, dt: f32, speed: f32) {
        let step = (dt * speed.max(1.0)).clamp(0.0, 1.0);
        let active_names: Vec<String> = self.custom_states.iter().cloned().collect();
        for name in &active_names {
            let w = self.state_weights.entry(name.clone()).or_insert(0.0);
            *w = (*w + step).min(1.0);
        }
        self.state_weights.retain(|k, v| {
            if !self.custom_states.contains(k) {
                *v = (*v - step).max(0.0);
            }
            *v > 0.001
        });
    }

    /// Resolves custom state overrides stored on a widget (`state_overrides`) in deterministic order.
    pub fn apply_overrides(
        &self,
        overrides: &BTreeMap<String, StateStyleOverride>,
        bg: &mut UiColor,
        border: &mut UiColor,
        opacity: &mut f32,
        scale: &mut [f32; 2],
        border_width: &mut f32,
    ) {
        let mut ordered_keys: Vec<&str> = Vec::new();
        if self.standard_flags.contains(WidgetStateFlags::SELECTED) {
            ordered_keys.push("Selected");
        }
        if self.standard_flags.contains(WidgetStateFlags::CHECKED) {
            ordered_keys.push("Checked");
        }
        for custom in &self.custom_states {
            ordered_keys.push(custom.as_str());
        }
        if self.standard_flags.contains(WidgetStateFlags::HOVERED) {
            ordered_keys.push("Hovered");
        }
        if self.standard_flags.contains(WidgetStateFlags::FOCUSED) {
            ordered_keys.push("Focused");
        }
        if self.standard_flags.contains(WidgetStateFlags::PRESSED) {
            ordered_keys.push("Pressed");
        }
        if self.standard_flags.contains(WidgetStateFlags::DISABLED) {
            ordered_keys.push("Disabled");
        }

        for key in ordered_keys {
            if let Some(ov) = overrides.get(key) {
                let w = self.state_weights.get(key).copied().unwrap_or(1.0);
                if let Some(c) = ov.background {
                    *bg = lerp_color(*bg, c, w);
                }
                if let Some(c) = ov.border_color {
                    *border = lerp_color(*border, c, w);
                }
                if let Some(o) = ov.opacity {
                    *opacity += (o - *opacity) * w;
                }
                if let Some(sc) = ov.scale {
                    scale[0] += (sc[0] - scale[0]) * w;
                    scale[1] += (sc[1] - scale[1]) * w;
                }
                if let Some(bw) = ov.border_width {
                    *border_width += (bw - *border_width) * w;
                }
            }
        }
    }
}

// ============================================================================
// 5. UI KEYFRAME TIMELINE & SPRING ANIMATION FRAMEWORK (WS13)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TimelineProperty {
    PosX,
    PosY,
    Width,
    Height,
    ScaleX,
    ScaleY,
    RotationDeg,
    Opacity,
    GlowRadius,
    GaugeValue,
    TypewriterProgress,
    UvOffsetX,
    UvOffsetY,
    BgColorR,
    BgColorG,
    BgColorB,
    BgColorA,
    BorderColorR,
    BorderColorG,
    BorderColorB,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum CurveMode {
    Preset(Easing),
    CubicBezier([f32; 4]),
}

impl Default for CurveMode {
    fn default() -> Self {
        Self::Preset(Easing::EaseOutCubic)
    }
}

impl CurveMode {
    pub fn sample(self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        match self {
            Self::Preset(e) => e.sample(t),
            Self::CubicBezier([x1, y1, x2, y2]) => {
                // Newton-Raphson / binary solve for x(u) == t on cubic bezier (0,0)->(x1,y1)->(x2,y2)->(1,1)
                let mut lo = 0.0f32;
                let mut hi = 1.0f32;
                let mut u = t;
                for _ in 0..10 {
                    let pt = crate::eval_cubic_bezier([0.0, 0.0], [x1, y1], [x2, y2], [1.0, 1.0], u);
                    if (pt[0] - t).abs() < 1e-4 {
                        return pt[1];
                    }
                    if pt[0] < t {
                        lo = u;
                    } else {
                        hi = u;
                    }
                    u = 0.5 * (lo + hi);
                }
                crate::eval_cubic_bezier([0.0, 0.0], [x1, y1], [x2, y2], [1.0, 1.0], u)[1]
            }
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiKeyframe {
    pub time_s: f32,
    pub value: f32,
    #[serde(default)]
    pub curve: CurveMode,
    /// Optional event hook fired when the playhead crosses this keyframe (`WS13`).
    #[serde(default)]
    pub notify_event: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiAnimationTrack {
    /// Target widget name (stable across prefab instantiations and Designer edits).
    pub widget_name: String,
    pub property: TimelineProperty,
    pub keyframes: Vec<UiKeyframe>,
}

impl UiAnimationTrack {
    pub fn evaluate(&self, time_s: f32) -> Option<f32> {
        if self.keyframes.is_empty() {
            return None;
        }
        if time_s <= self.keyframes[0].time_s || self.keyframes.len() == 1 {
            return Some(self.keyframes[0].value);
        }
        for pair in self.keyframes.windows(2) {
            let k0 = &pair[0];
            let k1 = &pair[1];
            if time_s <= k1.time_s {
                let span = (k1.time_s - k0.time_s).max(1e-5);
                let u = ((time_s - k0.time_s) / span).clamp(0.0, 1.0);
                let e = k0.curve.sample(u);
                return Some(k0.value + (k1.value - k0.value) * e);
            }
        }
        self.keyframes.last().map(|k| k.value)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiAnimationClip {
    pub name: String,
    pub duration_s: f32,
    #[serde(default)]
    pub delay_s: f32,
    #[serde(default)]
    pub looping: bool,
    #[serde(default)]
    pub ping_pong: bool,
    pub tracks: Vec<UiAnimationTrack>,
}

#[derive(Debug, Clone)]
pub struct ActiveTimelinePlayback {
    pub clip_name: String,
    pub elapsed_s: f32,
    pub speed: f32,
    pub forward: bool,
    pub blend_weight: f32,
    pub finished: bool,
}

/// Manages active keyframe timeline playbacks + per-widget spring physics (`WS13`).
#[derive(Debug, Clone, Default)]
pub struct UiTimelinePlayer {
    pub active_clips: Vec<ActiveTimelinePlayback>,
    pub springs: HashMap<(String, TimelineProperty), SpringState>,
    pub evaluated_overrides: HashMap<(String, TimelineProperty), f32>,
}

impl UiTimelinePlayer {
    pub fn play_clip(&mut self, clip_name: impl Into<String>, speed: f32) {
        let name = clip_name.into();
        if let Some(existing) = self.active_clips.iter_mut().find(|c| c.clip_name == name) {
            existing.elapsed_s = 0.0;
            existing.speed = speed;
            existing.forward = speed >= 0.0;
            existing.finished = false;
        } else {
            self.active_clips.push(ActiveTimelinePlayback {
                clip_name: name,
                elapsed_s: 0.0,
                speed,
                forward: speed >= 0.0,
                blend_weight: 1.0,
                finished: false,
            });
        }
    }

    pub fn set_spring_target(
        &mut self,
        widget_name: impl Into<String>,
        prop: TimelineProperty,
        initial: f32,
        target: f32,
        stiffness: f32,
        damping: f32,
    ) {
        let entry = self
            .springs
            .entry((widget_name.into(), prop))
            .or_insert_with(|| SpringState::new(initial, stiffness, damping));
        entry.target = target;
    }

    /// Advances all playing clips and springs, returning names of clips that finished this frame.
    pub fn step(
        &mut self,
        dt: f32,
        clips: &BTreeMap<String, UiAnimationClip>,
        reduced_motion: bool,
    ) -> Vec<String> {
        self.evaluated_overrides.clear();
        let mut finished_clips = Vec::new();

        for pb in &mut self.active_clips {
            let Some(clip) = clips.get(&pb.clip_name) else {
                pb.finished = true;
                continue;
            };
            let dur = clip.duration_s.max(0.001);
            if reduced_motion {
                pb.elapsed_s = clip.delay_s + dur;
                pb.finished = !clip.looping;
            } else {
                pb.elapsed_s += dt.max(0.0) * pb.speed.abs();
            }

            let active_t = (pb.elapsed_s - clip.delay_s).max(0.0);
            let sample_t = if active_t >= dur {
                if clip.looping {
                    let cycles = (active_t / dur).floor() as u32;
                    let rem = active_t % dur;
                    if clip.ping_pong && cycles % 2 == 1 {
                        dur - rem
                    } else {
                        rem
                    }
                } else {
                    pb.finished = true;
                    finished_clips.push(pb.clip_name.clone());
                    if pb.forward { dur } else { 0.0 }
                }
            } else if pb.forward {
                active_t
            } else {
                dur - active_t
            };

            for track in &clip.tracks {
                if let Some(val) = track.evaluate(sample_t) {
                    self.evaluated_overrides
                        .insert((track.widget_name.clone(), track.property), val);
                }
            }
        }
        self.active_clips.retain(|c| !c.finished);

        for ((wname, prop), sp) in &mut self.springs {
            let val = sp.step(dt);
            self.evaluated_overrides.insert((wname.clone(), *prop), val);
        }
        self.springs.retain(|_, sp| !sp.is_settled());

        finished_clips
    }
}

// ============================================================================
// 6. INCREMENTAL OBSERVABLE MVVM DATA BINDING (WS14)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BindingTargetProperty {
    Value,
    MaxValue,
    TrailValue,
    ShieldValue,
    CooldownFrac,
    Text,
    Subtitle,
    Visible,
    Enabled,
    ImageAsset,
    TintColor,
    CustomState(u8),
    CollectionItems,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum BindingConverter {
    Identity,
    /// Divides bound value by another `PropertyPath` (e.g. `Player.Health / Player.MaxHealth`).
    DivideByPath(String),
    Not,
    GreaterThan(f32),
    LessOrEqual(f32),
    MapRange {
        in_min: f32,
        in_max: f32,
        out_min: f32,
        out_max: f32,
    },
    FormatTemplate(String),
}

impl Default for BindingConverter {
    fn default() -> Self {
        Self::Identity
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PropertyBindingSpec {
    pub target: BindingTargetProperty,
    pub path: String,
    #[serde(default = "default_one_way")]
    pub mode: crate::binding::BindingMode,
    #[serde(default)]
    pub converter: BindingConverter,
    #[serde(default)]
    pub fallback_text: Option<String>,
    #[serde(default)]
    pub fallback_float: Option<f32>,
}

fn default_one_way() -> crate::binding::BindingMode {
    crate::binding::BindingMode::OneWay
}

/// Hierarchical observable ViewModel store supporting scalar `PropertyPath`s (`"Player.Health"`),
/// computed ratios, and observable collections (`"Inventory.Items"`, `"Quest.ActiveObjectives"`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MvvmViewModelStore {
    pub properties: BTreeMap<String, serde_json::Value>,
    pub collections: BTreeMap<String, Vec<BTreeMap<String, serde_json::Value>>>,
    #[serde(skip)]
    dirty_paths: HashSet<String>,
    #[serde(skip)]
    in_flight: HashSet<String>,
    pub push_count: u64,
    pub skipped_equal: u64,
}

impl MvvmViewModelStore {
    pub fn set_value(&mut self, path: impl Into<String>, val: serde_json::Value) -> bool {
        let p = path.into();
        if self.in_flight.contains(&p) {
            return false;
        }
        if self.properties.get(&p) == Some(&val) {
            self.skipped_equal += 1;
            return false;
        }
        self.properties.insert(p.clone(), val);
        self.dirty_paths.insert(p);
        true
    }

    pub fn set_f32(&mut self, path: impl Into<String>, v: f32) -> bool {
        // Quantize micro-jitter (< 1e-4) to avoid redundant dirty invalidations
        let q = (v * 10000.0).round() / 10000.0;
        self.set_value(path, serde_json::json!(q))
    }

    pub fn set_bool(&mut self, path: impl Into<String>, v: bool) -> bool {
        self.set_value(path, serde_json::json!(v))
    }

    pub fn set_text(&mut self, path: impl Into<String>, v: impl Into<String>) -> bool {
        self.set_value(path, serde_json::json!(v.into()))
    }

    pub fn set_collection(
        &mut self,
        path: impl Into<String>,
        items: Vec<BTreeMap<String, serde_json::Value>>,
    ) {
        let p = path.into();
        if self.collections.get(&p) != Some(&items) {
            self.collections.insert(p.clone(), items);
            self.dirty_paths.insert(p);
        } else {
            self.skipped_equal += 1;
        }
    }

    pub fn write_two_way(&mut self, path: &str, val: serde_json::Value) -> bool {
        if !self.in_flight.insert(path.to_string()) {
            return false;
        }
        let changed = self.set_value(path.to_string(), val);
        self.in_flight.remove(path);
        changed
    }

    pub fn get_f32(&self, path: &str) -> Option<f32> {
        self.properties.get(path).and_then(|v| {
            v.as_f64()
                .map(|n| n as f32)
                .or_else(|| v.as_bool().map(|b| if b { 1.0 } else { 0.0 }))
                .or_else(|| v.as_str().and_then(|s| s.parse::<f32>().ok()))
        })
    }

    pub fn get_bool(&self, path: &str) -> Option<bool> {
        self.properties.get(path).and_then(|v| {
            v.as_bool()
                .or_else(|| v.as_f64().map(|n| n.abs() > 1e-5))
                .or_else(|| v.as_str().map(|s| !s.is_empty() && s != "false" && s != "0"))
        })
    }

    pub fn get_text(&self, path: &str) -> Option<String> {
        self.properties.get(path).map(|v| match v {
            serde_json::Value::String(s) => s.clone(),
            serde_json::Value::Number(n) => {
                if let Some(f) = n.as_f64() {
                    if (f - f.round()).abs() < 1e-3 {
                        format!("{:.0}", f)
                    } else {
                        format!("{:.1}", f)
                    }
                } else {
                    n.to_string()
                }
            }
            serde_json::Value::Bool(b) => b.to_string(),
            other => other.to_string(),
        })
    }

    pub fn has_dirty(&self) -> bool {
        !self.dirty_paths.is_empty()
    }

    pub fn drain_dirty(&mut self) -> HashSet<String> {
        std::mem::take(&mut self.dirty_paths)
    }

    pub fn evaluate_float(&self, spec: &PropertyBindingSpec) -> Option<f32> {
        let raw = self.get_f32(&spec.path).or(spec.fallback_float)?;
        Some(match &spec.converter {
            BindingConverter::Identity | BindingConverter::FormatTemplate(_) => raw,
            BindingConverter::DivideByPath(denom_path) => {
                let d = self.get_f32(denom_path).unwrap_or(1.0).max(1e-5);
                raw / d
            }
            BindingConverter::Not => {
                if raw.abs() <= 1e-5 {
                    1.0
                } else {
                    0.0
                }
            }
            BindingConverter::GreaterThan(th) => {
                if raw > *th {
                    1.0
                } else {
                    0.0
                }
            }
            BindingConverter::LessOrEqual(th) => {
                if raw <= *th {
                    1.0
                } else {
                    0.0
                }
            }
            BindingConverter::MapRange {
                in_min,
                in_max,
                out_min,
                out_max,
            } => {
                let t = ((raw - *in_min) / (*in_max - *in_min).max(1e-5)).clamp(0.0, 1.0);
                *out_min + (*out_max - *out_min) * t
            }
        })
    }

    pub fn evaluate_text(&self, spec: &PropertyBindingSpec) -> Option<String> {
        if let BindingConverter::FormatTemplate(tpl) = &spec.converter {
            let txt = self
                .get_text(&spec.path)
                .or_else(|| spec.fallback_text.clone())?;
            return Some(tpl.replace("{0}", &txt).replace("{value}", &txt));
        }
        self.get_text(&spec.path)
            .or_else(|| spec.fallback_text.clone())
    }
}

// ============================================================================
// 7. VALIDATED COMMAND-DRIVEN DRAG & DROP (WS16)
// ============================================================================

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum TypedDragPayload {
    InventoryItem {
        container_id: String,
        slot_index: u32,
        item_id: String,
        quantity: u32,
        split_half: bool,
    },
    EquipmentItem {
        equip_slot: String,
        item_id: String,
    },
    AbilityAsset {
        ability_id: String,
        source_slot: Option<u32>,
    },
    UiWindowMove {
        widget_id: WidgetId,
    },
    DesignerPaletteWidget {
        kind_tag: String,
    },
}

/// Validated command emitted by DragonUI to the authoritative Gameplay Framework (`WS16`).
/// DragonUI NEVER mutates authoritative inventory/equipment state directly!
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum UiGameplayCommand {
    MoveOrSwapInventorySlot {
        from_container: String,
        from_slot: u32,
        to_container: String,
        to_slot: u32,
    },
    MergeInventoryStack {
        from_slot: u32,
        to_slot: u32,
        quantity: u32,
    },
    SplitInventoryStack {
        from_slot: u32,
        to_slot: u32,
        quantity: u32,
    },
    EquipFromInventory {
        from_slot: u32,
        equip_slot: String,
        item_id: String,
    },
    UnequipToInventory {
        equip_slot: String,
        to_slot: u32,
    },
    AssignHotbarAbility {
        hotbar_slot: u32,
        ability_id: String,
    },
    ActivateAbilitySlot {
        slot_index: u32,
    },
    SelectDialogueChoice {
        choice_index: usize,
    },
    BuyShopItem {
        shop_id: String,
        item_id: String,
        quantity: u32,
    },
    SellShopItem {
        shop_id: String,
        slot_index: u32,
        quantity: u32,
    },
    TrackQuest {
        quest_id: String,
    },
    SetMapWaypoint {
        world_xz: [f32; 2],
    },
    CustomHook {
        hook_name: String,
        payload: serde_json::Value,
    },
}

// ============================================================================
// 8. GAME-AGNOSTIC CARTOGRAPHIC VECTOR MODEL FOR MINIMAP & WORLD MAP (WS63)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MapMarkerKind {
    Player,
    Hostile,
    FriendlyNpc,
    QuestObjective,
    Shop,
    Vehicle,
    Waypoint,
    PointOfInterest,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MapPolyline {
    pub points_xz: Vec<[f32; 2]>,
    pub width_m: f32,
    pub is_primary_road: bool,
    pub street_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MapBuildingFootprint {
    pub polygon_xz: Vec<[f32; 2]>,
    pub height_m: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MapMarker {
    pub id: String,
    pub label: String,
    pub kind: MapMarkerKind,
    pub world_xz: [f32; 2],
    pub floor: i32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CartographicViewData {
    pub player_xz: [f32; 2],
    pub player_yaw_rad: f32,
    pub district_name: String,
    pub street_name: String,
    pub north_up: bool,
    pub special_border_active: bool,
    pub pan_offset_xz: [f32; 2],
    pub zoom_meters_radius: f32,
    pub active_floor: i32,
    pub roads: Vec<MapPolyline>,
    pub buildings: Vec<MapBuildingFootprint>,
    pub markers: Vec<MapMarker>,
    pub route_xz: Vec<[f32; 2]>,
    pub hidden_marker_kinds: HashSet<MapMarkerKind>,
}
