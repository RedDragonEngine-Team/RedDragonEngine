//! Agent-Ready UE5 UI Design System, Deterministic Lifecycle Controller & Layout Linter (`engine_ui::agent_ui`).
//! Designed for machine-readable inspection, refactoring, and automated validation by AI Agents via MCP, CLI, and Hooks:
//! - `UiLayer` (`WBP_UI_Root` Activatable Widget Stack: `Hud`, `Menu`, `Modal`, `Notification`, `DebugOverlay`)
//! - `UiThemeAsset` (`PDA_UITheme`) & `UiAnimationProfile` (`PDA_UIAnimationProfile`) JSON-serializable Design System
//! - `UiLifecycleState` (`Closed`, `Opening`, `Open`, `Closing`, `Focused`, `Disabled`) + safe mid-transition reversal
//! - `UiVisibility` (`Visible`, `SelfHitTestInvisible`, `HitTestInvisible`, `Collapsed`)
//! - `UiViewStack` (`BPI_UIControllable` / `BPI_UIAnimatable`) emitting lifecycle hooks (`OnOpenCompleted`, `OnCloseCompleted`, `OnStateChanged`)
//! - `UiLayoutLinter` multi-aspect-ratio validator (`16:9`, `21:9`, `16:10`, `4:3`) emitting JSON reports & Pre/Post hooks.

use crate::{UiColor, UiRect, UiTree, WidgetId, WidgetKind};
use engine_core::EngineContext;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::BTreeMap;

/// Dedicated `WBP_UI_Root` Activatable Widget Stack layers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum UiLayer {
    Hud = 0,
    Menu = 1,
    Modal = 2,
    Notification = 3,
    DebugOverlay = 4,
}

/// Explicit UI Lifecycle States (`BPI_UIAnimatable`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum UiLifecycleState {
    Closed,
    Opening,
    Open,
    Closing,
    Focused,
    Disabled,
}

/// Authentic UE5 Slate/UMG Visibility modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum UiVisibility {
    Visible,
    SelfHitTestInvisible,
    HitTestInvisible,
    Collapsed,
}

/// Easing curves for deterministic `WidgetAnimation` transitions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum UiEasing {
    Linear,
    EaseOutCubic,
    EaseInOutQuad,
    BackOut,
}

impl UiEasing {
    pub fn eval(self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        match self {
            Self::Linear => t,
            Self::EaseOutCubic => 1.0 - (1.0 - t).powi(3),
            Self::EaseInOutQuad => {
                if t < 0.5 {
                    2.0 * t * t
                } else {
                    1.0 - (-2.0 * t + 2.0).powi(2) * 0.5
                }
            }
            Self::BackOut => {
                let c1 = 1.70158;
                let c3 = c1 + 1.0;
                1.0 + c3 * (t - 1.0).powi(3) + c1 * (t - 1.0).powi(2)
            }
        }
    }
}

/// UE5 Primary Data Asset (`PDA_UITheme`) — Data-Driven Design System tokens (JSON-serializable).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiThemeAsset {
    pub name: String,
    pub surface_bg: UiColor,
    pub panel_bg: UiColor,
    pub accent: UiColor,
    pub border: UiColor,
    pub text_primary: UiColor,
    pub danger: UiColor,
    pub corner_radius: f32,
    pub border_width: f32,
    pub padding: [f32; 4],
    pub font_scale: f32,
}

impl UiThemeAsset {
    pub fn preset_ue5_dark() -> Self {
        Self {
            name: "PDA_UITheme_UE5Dark".into(),
            surface_bg: UiColor::rgba(0.09, 0.10, 0.13, 0.94),
            panel_bg: UiColor::rgba(0.13, 0.14, 0.18, 0.95),
            accent: UiColor::rgba(0.10, 0.52, 0.96, 1.0),
            border: UiColor::rgba(0.30, 0.34, 0.42, 1.0),
            text_primary: UiColor::WHITE,
            danger: UiColor::rgba(0.84, 0.22, 0.22, 1.0),
            corner_radius: 6.0,
            border_width: 1.2,
            padding: [8.0, 10.0, 8.0, 10.0],
            font_scale: 1.0,
        }
    }

    pub fn preset_survival_horror() -> Self {
        Self {
            name: "PDA_UITheme_SurvivalHorror".into(),
            surface_bg: UiColor::rgba(0.05, 0.05, 0.06, 0.96),
            panel_bg: UiColor::rgba(0.08, 0.09, 0.10, 0.95),
            accent: UiColor::rgba(0.76, 0.62, 0.34, 1.0),
            border: UiColor::rgba(0.38, 0.40, 0.42, 0.90),
            text_primary: UiColor::rgba(0.92, 0.92, 0.88, 1.0),
            danger: UiColor::rgba(0.72, 0.10, 0.12, 1.0),
            corner_radius: 2.0,
            border_width: 1.5,
            padding: [6.0, 8.0, 6.0, 8.0],
            font_scale: 1.0,
        }
    }

    pub fn preset_high_contrast() -> Self {
        Self {
            name: "PDA_UITheme_HighContrast".into(),
            surface_bg: UiColor::rgba(0.02, 0.02, 0.02, 0.98),
            panel_bg: UiColor::rgba(0.06, 0.06, 0.08, 0.98),
            accent: UiColor::rgba(1.0, 0.82, 0.0, 1.0),
            border: UiColor::WHITE,
            text_primary: UiColor::WHITE,
            danger: UiColor::rgba(1.0, 0.20, 0.20, 1.0),
            corner_radius: 4.0,
            border_width: 2.0,
            padding: [10.0, 12.0, 10.0, 12.0],
            font_scale: 1.15,
        }
    }

    pub fn by_name(name: &str) -> Self {
        match name.to_lowercase().as_str() {
            "survival_horror" | "horror" => Self::preset_survival_horror(),
            "high_contrast" | "accessible" => Self::preset_high_contrast(),
            _ => Self::preset_ue5_dark(),
        }
    }
}

/// UE5 Primary Data Asset (`PDA_UIAnimationProfile`) for deterministic transitions & micro-interactions.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiAnimationProfile {
    pub name: String,
    pub open_duration_s: f32,
    pub close_duration_s: f32,
    pub easing: UiEasing,
    pub slide_offset_px: [f32; 2],
    pub start_scale: f32,
    pub list_stagger_s: f32,
}

impl Default for UiAnimationProfile {
    fn default() -> Self {
        Self {
            name: "PDA_UIAnim_StandardModal".into(),
            open_duration_s: 0.22,
            close_duration_s: 0.16,
            easing: UiEasing::EaseOutCubic,
            slide_offset_px: [0.0, 18.0],
            start_scale: 0.94,
            list_stagger_s: 0.04,
        }
    }
}

/// Computed per-frame Render Transform & Opacity driven by `UiViewEntry`.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct UiRenderTransformState {
    pub translation: [f32; 2],
    pub scale: [f32; 2],
    pub opacity: f32,
    pub visibility: UiVisibility,
}

/// Runtime entry managed by `UiViewStack` (`BPI_UIControllable` / `BPI_UIAnimatable`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiViewEntry {
    pub semantic_tag: String,
    pub layer: UiLayer,
    pub state: UiLifecycleState,
    pub anim_progress: f32, // 0.0 = Closed, 1.0 = Open
    pub profile: UiAnimationProfile,
}

impl UiViewEntry {
    pub fn render_transform(&self) -> UiRenderTransformState {
        let e = self.profile.easing.eval(self.anim_progress);
        let inv = 1.0 - e;
        let sc = self.profile.start_scale + (1.0 - self.profile.start_scale) * e;
        let visibility = match self.state {
            UiLifecycleState::Closed => UiVisibility::Collapsed,
            UiLifecycleState::Opening | UiLifecycleState::Closing => UiVisibility::HitTestInvisible,
            UiLifecycleState::Open | UiLifecycleState::Focused | UiLifecycleState::Disabled => {
                UiVisibility::Visible
            }
        };
        UiRenderTransformState {
            translation: [
                self.profile.slide_offset_px[0] * inv,
                self.profile.slide_offset_px[1] * inv,
            ],
            scale: [sc, sc],
            opacity: e,
            visibility,
        }
    }
}

/// `WBP_UI_Root` Activatable Widget Stack with deterministic, idempotent control & safe reversal.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UiViewStack {
    pub views: BTreeMap<String, UiViewEntry>,
    pub active_theme: String,
}

impl UiViewStack {
    pub fn register_view(
        &mut self,
        semantic_tag: impl Into<String>,
        layer: UiLayer,
        profile: UiAnimationProfile,
    ) {
        let tag = semantic_tag.into();
        self.views.entry(tag.clone()).or_insert(UiViewEntry {
            semantic_tag: tag,
            layer,
            state: UiLifecycleState::Closed,
            anim_progress: 0.0,
            profile,
        });
    }

    /// Idempotent `OpenView`: smoothly reverses if currently `Closing` (zero snapping!).
    pub fn open_view(
        &mut self,
        tag: &str,
        ctx: Option<&EngineContext>,
    ) -> Option<UiLifecycleState> {
        let v = self.views.get_mut(tag)?;
        if matches!(
            v.state,
            UiLifecycleState::Open | UiLifecycleState::Focused | UiLifecycleState::Opening
        ) {
            return Some(v.state);
        }
        v.state = UiLifecycleState::Opening;
        emit_ui_hook(ctx, "ui.on_state_changed", tag, "Opening");
        Some(v.state)
    }

    /// Idempotent `CloseView`: smoothly reverses if currently `Opening` (zero snapping!).
    pub fn close_view(
        &mut self,
        tag: &str,
        ctx: Option<&EngineContext>,
    ) -> Option<UiLifecycleState> {
        let v = self.views.get_mut(tag)?;
        if matches!(
            v.state,
            UiLifecycleState::Closed | UiLifecycleState::Closing
        ) {
            return Some(v.state);
        }
        v.state = UiLifecycleState::Closing;
        emit_ui_hook(ctx, "ui.on_state_changed", tag, "Closing");
        Some(v.state)
    }

    /// Steps all active transitions deterministically & emits `OnOpenCompleted` / `OnCloseCompleted` hooks.
    pub fn step(&mut self, dt: f32, ctx: Option<&EngineContext>) {
        for (tag, v) in &mut self.views {
            match v.state {
                UiLifecycleState::Opening => {
                    let dur = v.profile.open_duration_s.max(0.01);
                    v.anim_progress = (v.anim_progress + dt / dur).min(1.0);
                    if v.anim_progress >= 1.0 {
                        v.state = UiLifecycleState::Open;
                        emit_ui_hook(ctx, "ui.on_open_completed", tag, "Open");
                    }
                }
                UiLifecycleState::Closing => {
                    let dur = v.profile.close_duration_s.max(0.01);
                    v.anim_progress = (v.anim_progress - dt / dur).max(0.0);
                    if v.anim_progress <= 0.0 {
                        v.state = UiLifecycleState::Closed;
                        emit_ui_hook(ctx, "ui.on_close_completed", tag, "Closed");
                    }
                }
                _ => {}
            }
        }
    }
}

/// Deterministically applies a `PDA_UITheme` to every widget in a `UiTree` (returns modified count).
pub fn apply_theme_to_tree(tree: &mut UiTree, theme: &UiThemeAsset) -> usize {
    let mut modified = 0usize;
    for w in tree.widgets.values_mut() {
        match &mut w.kind {
            WidgetKind::Panel { .. } | WidgetKind::Window { .. } | WidgetKind::Modal { .. } => {
                w.style.background = theme.panel_bg;
                w.style.border_color = theme.border;
                w.style.border_width = theme.border_width;
                w.style.corner_radius = theme.corner_radius;
                w.style.padding = theme.padding;
                modified += 1;
            }
            WidgetKind::Button { .. } => {
                w.style.background = theme.accent;
                w.style.border_color = theme.border;
                w.style.corner_radius = theme.corner_radius;
                modified += 1;
            }
            WidgetKind::Text { color, .. } => {
                *color = theme.text_primary;
                modified += 1;
            }
            WidgetKind::ProgressBar { fill_color, .. } => {
                *fill_color = theme.accent;
                w.style.border_color = theme.border;
                modified += 1;
            }
            _ => {}
        }
    }
    modified
}

/// Structured diagnostic item produced by `UiLayoutLinter`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiLintIssue {
    pub severity: String, // "error" | "warning"
    pub code: String,
    pub widget_id: WidgetId,
    pub widget_name: String,
    pub message: String,
}

/// Machine-readable JSON validation report emitted by Pre-Save / Post-Modify UI Hooks.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiValidationReport {
    pub screen_width: f32,
    pub screen_height: f32,
    pub aspect_label: String,
    pub widget_count: usize,
    pub error_count: usize,
    pub warning_count: usize,
    pub issues: Vec<UiLintIssue>,
}

/// Validates a `UiTree` at a given resolution/aspect ratio (detects clipping, zero-size, missing semantic tags, overlaps).
pub fn lint_ui_layout(
    tree: &UiTree,
    screen_w: f32,
    screen_h: f32,
    aspect_label: &str,
) -> UiValidationReport {
    let mut issues = Vec::new();
    let mut rects: Vec<(WidgetId, String, i32, UiRect)> = Vec::new();

    for w in tree.widgets.values() {
        if !w.visible {
            continue;
        }
        if w.rect.width <= 0.0 || w.rect.height <= 0.0 {
            issues.push(UiLintIssue {
                severity: "error".into(),
                code: "UI_ZERO_SIZE".into(),
                widget_id: w.id,
                widget_name: w.name.clone(),
                message: format!(
                    "Widget '{}' has non-positive size ({}x{}).",
                    w.name, w.rect.width, w.rect.height
                ),
            });
        }
        if w.rect.x < 0.0
            || w.rect.y < 0.0
            || w.rect.x + w.rect.width > screen_w + 1.0
            || w.rect.y + w.rect.height > screen_h + 1.0
        {
            issues.push(UiLintIssue {
                severity: "warning".into(),
                code: "UI_CLIPPING_OUT_OF_BOUNDS".into(),
                widget_id: w.id,
                widget_name: w.name.clone(),
                message: format!(
                    "Widget '{}' ({:.0},{:.0} {}x{}) exceeds viewport {:.0}x{:.0} ({}).",
                    w.name,
                    w.rect.x,
                    w.rect.y,
                    w.rect.width,
                    w.rect.height,
                    screen_w,
                    screen_h,
                    aspect_label
                ),
            });
        }
        if matches!(w.kind, WidgetKind::Button { .. } | WidgetKind::Modal { .. })
            && w.semantic_tag.is_none()
        {
            issues.push(UiLintIssue {
                severity: "warning".into(),
                code: "UI_MISSING_SEMANTIC_TAG".into(),
                widget_id: w.id,
                widget_name: w.name.clone(),
                message: format!(
                    "Interactive widget '{}' has no semantic_tag (e.g. UI.Button.*).",
                    w.name
                ),
            });
        }
        if matches!(w.kind, WidgetKind::Button { .. }) {
            rects.push((w.id, w.name.clone(), w.style.z_index, w.rect));
        }
    }

    // Detect overlapping interactive buttons on the same Z-layer
    for i in 0..rects.len() {
        for j in (i + 1)..rects.len() {
            let (id_a, ref na, za, ra) = rects[i];
            let (_, ref nb, zb, rb) = rects[j];
            if za == zb && rects_overlap(ra, rb) {
                issues.push(UiLintIssue {
                    severity: "warning".into(),
                    code: "UI_OVERLAPPING_CONTROLS".into(),
                    widget_id: id_a,
                    widget_name: na.clone(),
                    message: format!(
                        "Button '{}' overlaps sibling button '{}' on z={}.",
                        na, nb, za
                    ),
                });
            }
        }
    }

    let error_count = issues.iter().filter(|i| i.severity == "error").count();
    let warning_count = issues.iter().filter(|i| i.severity == "warning").count();
    UiValidationReport {
        screen_width: screen_w,
        screen_height: screen_h,
        aspect_label: aspect_label.into(),
        widget_count: tree.widgets.len(),
        error_count,
        warning_count,
        issues,
    }
}

fn rects_overlap(a: UiRect, b: UiRect) -> bool {
    a.x < b.x + b.width && a.x + a.width > b.x && a.y < b.y + b.height && a.y + a.height > b.y
}

fn emit_ui_hook(ctx: Option<&EngineContext>, hook: &str, tag: &str, state: &str) {
    if let Some(c) = ctx {
        c.hooks.do_action(
            hook,
            "engine_ui",
            &json!({ "semantic_tag": tag, "state": state }),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Widget;

    #[test]
    fn test_agent_ui_design_system_lifecycle_interruption_and_linter() {
        // 1. Data-Driven Theme roundtrip + deterministic application
        let theme = UiThemeAsset::preset_survival_horror();
        let json_txt = serde_json::to_string(&theme).unwrap();
        let theme_back: UiThemeAsset = serde_json::from_str(&json_txt).unwrap();
        assert_eq!(theme_back.name, "PDA_UITheme_SurvivalHorror");

        let mut tree = UiTree::new();
        let btn1 = Widget::new(
            "Btn_Start",
            WidgetKind::Button {
                label: "Start".into(),
                on_click_hook: "ui.start".into(),
            },
            UiRect {
                x: 40.0,
                y: 40.0,
                width: 160.0,
                height: 42.0,
            },
        )
        .with_semantic_tag("UI.Button.Start");
        let btn2 = Widget::new(
            "Btn_Overlap",
            WidgetKind::Button {
                label: "Overlap".into(),
                on_click_hook: "ui.ov".into(),
            },
            UiRect {
                x: 100.0,
                y: 50.0,
                width: 160.0,
                height: 42.0,
            },
        );
        tree.add_root(btn1);
        tree.add_root(btn2);
        assert_eq!(apply_theme_to_tree(&mut tree, &theme_back), 2);

        // 2. Layout Linter detects missing semantic_tag + overlapping buttons!
        let report = lint_ui_layout(&tree, 1280.0, 720.0, "16:9");
        assert!(report
            .issues
            .iter()
            .any(|i| i.code == "UI_MISSING_SEMANTIC_TAG"));
        assert!(report
            .issues
            .iter()
            .any(|i| i.code == "UI_OVERLAPPING_CONTROLS"));

        // 3. Deterministic Lifecycle + safe mid-transition reversal (Opening -> Closing without snap!)
        let mut stack = UiViewStack::default();
        stack.register_view(
            "UI.Modal.Confirm",
            UiLayer::Modal,
            UiAnimationProfile::default(),
        );
        stack.open_view("UI.Modal.Confirm", None);
        stack.step(0.11, None); // Halfway open (~0.5)
        let mid_p = stack.views["UI.Modal.Confirm"].anim_progress;
        assert!(mid_p > 0.4 && mid_p < 0.6);

        // Interrupt mid-opening -> reverse smoothly to Closing!
        stack.close_view("UI.Modal.Confirm", None);
        assert_eq!(
            stack.views["UI.Modal.Confirm"].state,
            UiLifecycleState::Closing
        );
        assert!((stack.views["UI.Modal.Confirm"].anim_progress - mid_p).abs() < 1e-4);
        stack.step(0.25, None);
        assert_eq!(
            stack.views["UI.Modal.Confirm"].state,
            UiLifecycleState::Closed
        );
        assert_eq!(
            stack.views["UI.Modal.Confirm"]
                .render_transform()
                .visibility,
            UiVisibility::Collapsed
        );
    }
}
