//! Professional Containers, ScrollView, Internal Window Manager, Dialog Stack, Tooltip Controller,
//! FlipCard, MultiLayerProgress, Real LoadingPipelineTracker, Shared Time-Domain Timers & Composable ShapePath (`engine_ui::containers`).

use crate::interaction::FocusManager;
use crate::{UiRect, WidgetId};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

// ============================================================================
// 1. SCROLL VIEW & SCROLLBAR (SMOOTH INERTIA, SNAP, AUTO-HIDE, SCROLL-TO-INDEX)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScrollViewState {
    pub offset: [f32; 2],
    pub velocity: [f32; 2],
    pub content_size: [f32; 2],
    pub viewport_size: [f32; 2],
    pub allow_x: bool,
    pub allow_y: bool,
    pub friction: f32,
    pub snap_interval_y: Option<f32>,
    pub sticky_header_height: f32,
    pub scrollbar_idle_s: f32,
    pub auto_hide_after_s: f32,
}

impl Default for ScrollViewState {
    fn default() -> Self {
        Self {
            offset: [0.0, 0.0],
            velocity: [0.0, 0.0],
            content_size: [0.0, 0.0],
            viewport_size: [300.0, 300.0],
            allow_x: false,
            allow_y: true,
            friction: 8.5,
            snap_interval_y: None,
            sticky_header_height: 0.0,
            scrollbar_idle_s: 0.0,
            auto_hide_after_s: 1.5,
        }
    }
}

impl ScrollViewState {
    pub fn max_offset(&self) -> [f32; 2] {
        [
            (self.content_size[0] - self.viewport_size[0]).max(0.0),
            (self.content_size[1] - self.viewport_size[1]).max(0.0),
        ]
    }

    pub fn apply_wheel(&mut self, dx: f32, dy: f32) {
        if self.allow_x {
            self.velocity[0] += dx * 18.0;
        }
        if self.allow_y {
            self.velocity[1] += dy * 18.0;
        }
        self.scrollbar_idle_s = 0.0;
    }

    pub fn scroll_to_index(&mut self, index: usize, item_height: f32) {
        let max_y = self.max_offset()[1];
        self.offset[1] = (index as f32 * item_height).clamp(0.0, max_y);
        self.velocity[1] = 0.0;
        self.scrollbar_idle_s = 0.0;
    }

    pub fn tick(&mut self, dt_s: f32) {
        let dt = dt_s.clamp(0.0, 0.05);
        let max = self.max_offset();
        let decay = (-self.friction * dt).exp();
        for axis in 0..2 {
            let allowed = if axis == 0 {
                self.allow_x
            } else {
                self.allow_y
            };
            if !allowed {
                self.velocity[axis] = 0.0;
                continue;
            }
            self.offset[axis] =
                (self.offset[axis] + self.velocity[axis] * dt).clamp(0.0, max[axis]);
            self.velocity[axis] *= decay;
            if self.velocity[axis].abs() < 0.5 {
                self.velocity[axis] = 0.0;
            }
        }
        if let Some(snap) = self.snap_interval_y {
            if snap > 1.0 && self.velocity[1] == 0.0 {
                let target = (self.offset[1] / snap).round() * snap;
                self.offset[1] +=
                    (target.clamp(0.0, max[1]) - self.offset[1]) * (dt * 12.0).min(1.0);
            }
        }
        if self.velocity[0] == 0.0 && self.velocity[1] == 0.0 {
            self.scrollbar_idle_s += dt;
        }
    }

    pub fn scrollbar_visible(&self) -> bool {
        self.scrollbar_idle_s < self.auto_hide_after_s
    }
}

// ============================================================================
// 2. INTERNAL WINDOW MANAGER (IN-GAME VIRTUAL DESKTOPS & FLOATING PANELS)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WindowKind {
    Floating,
    Modal,
    Modeless,
    Tool,
    Popup,
    Dockable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WindowState {
    Normal,
    Minimized,
    Maximized,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManagedWindow {
    pub id: u64,
    pub title: String,
    pub kind: WindowKind,
    pub rect: UiRect,
    pub restore_rect: UiRect,
    pub min_size: [f32; 2],
    pub state: WindowState,
    pub z_order: i32,
    pub movable: bool,
    pub resizable: bool,
    pub closable: bool,
    pub open: bool,
}

/// Manages internal floating/modal/dockable windows with Z-order focus stacking, snapping & persistence.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WindowManager {
    pub windows: Vec<ManagedWindow>,
    pub focused_window: Option<u64>,
    pub snap_margin_px: f32,
    next_z: i32,
}

impl WindowManager {
    pub fn open_window(&mut self, mut win: ManagedWindow) -> u64 {
        self.next_z += 10;
        win.z_order = self.next_z;
        win.restore_rect = win.rect;
        win.open = true;
        let id = win.id;
        self.windows.push(win);
        self.focused_window = Some(id);
        id
    }

    pub fn focus(&mut self, id: u64) {
        if let Some(w) = self.windows.iter_mut().find(|w| w.id == id && w.open) {
            self.next_z += 10;
            w.z_order = self.next_z;
            self.focused_window = Some(id);
        }
    }

    pub fn move_window(&mut self, id: u64, dx: f32, dy: f32, bounds: UiRect) {
        if let Some(w) = self
            .windows
            .iter_mut()
            .find(|w| w.id == id && w.movable && w.state == WindowState::Normal)
        {
            w.rect.x = (w.rect.x + dx).clamp(
                bounds.x,
                (bounds.x + bounds.width - w.rect.width).max(bounds.x),
            );
            w.rect.y = (w.rect.y + dy).clamp(
                bounds.y,
                (bounds.y + bounds.height - w.rect.height).max(bounds.y),
            );
            if self.snap_margin_px > 0.0 {
                if (w.rect.x - bounds.x).abs() <= self.snap_margin_px {
                    w.rect.x = bounds.x;
                }
                if (w.rect.y - bounds.y).abs() <= self.snap_margin_px {
                    w.rect.y = bounds.y;
                }
            }
        }
    }

    pub fn maximize(&mut self, id: u64, bounds: UiRect) {
        if let Some(w) = self.windows.iter_mut().find(|w| w.id == id) {
            if w.state == WindowState::Normal {
                w.restore_rect = w.rect;
            }
            w.rect = bounds;
            w.state = WindowState::Maximized;
        }
    }

    pub fn restore(&mut self, id: u64) {
        if let Some(w) = self.windows.iter_mut().find(|w| w.id == id) {
            w.rect = w.restore_rect;
            w.state = WindowState::Normal;
        }
    }

    pub fn close(&mut self, id: u64) {
        if let Some(w) = self.windows.iter_mut().find(|w| w.id == id && w.closable) {
            w.open = false;
        }
        if self.focused_window == Some(id) {
            self.focused_window = self
                .windows
                .iter()
                .filter(|w| w.open && w.state != WindowState::Minimized)
                .max_by_key(|w| w.z_order)
                .map(|w| w.id);
        }
    }
}

// ============================================================================
// 3. DIALOG STACK (FOCUS TRAP + ESCAPE CANCEL + GUARANTEED FOCUS RESTORATION)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DialogEntry {
    pub widget_id: WidgetId,
    pub title: String,
    pub close_on_escape: bool,
    pub close_on_outside_click: bool,
    pub modal: bool,
}

#[derive(Debug, Default)]
pub struct DialogStack {
    pub entries: Vec<DialogEntry>,
}

impl DialogStack {
    pub fn push(&mut self, entry: DialogEntry, focus: &mut FocusManager) {
        if entry.modal {
            focus.push_modal(entry.widget_id);
        }
        self.entries.push(entry);
    }

    pub fn pop(&mut self, focus: &mut FocusManager) -> Option<DialogEntry> {
        let entry = self.entries.pop()?;
        if entry.modal {
            focus.pop_modal();
        }
        Some(entry)
    }

    pub fn on_escape(&mut self, focus: &mut FocusManager) -> bool {
        if self
            .entries
            .last()
            .map(|e| e.close_on_escape)
            .unwrap_or(false)
        {
            self.pop(focus);
            true
        } else {
            false
        }
    }
}

// ============================================================================
// 4. TOOLTIP CONTROLLER & FLIP CARD
// ============================================================================

#[derive(Debug, Clone)]
pub struct TooltipController {
    pub hover_delay_s: f32,
    pub hide_delay_s: f32,
    pub pinned: bool,
    pub active_target: Option<WidgetId>,
    hover_timer_s: f32,
    pub visible: bool,
}

impl Default for TooltipController {
    fn default() -> Self {
        Self {
            hover_delay_s: 0.35,
            hide_delay_s: 0.12,
            pinned: false,
            active_target: None,
            hover_timer_s: 0.0,
            visible: false,
        }
    }
}

impl TooltipController {
    pub fn update(&mut self, hovered: Option<WidgetId>, dt_s: f32) {
        if self.pinned {
            self.visible = self.active_target.is_some();
            return;
        }
        if hovered != self.active_target {
            self.active_target = hovered;
            self.hover_timer_s = 0.0;
            self.visible = false;
        } else if self.active_target.is_some() {
            self.hover_timer_s += dt_s;
            if self.hover_timer_s >= self.hover_delay_s {
                self.visible = true;
            }
        }
    }

    /// Auto-places a tooltip near `(cursor_x, cursor_y)` while staying strictly inside `viewport`.
    pub fn place_in_bounds(
        cursor_x: f32,
        cursor_y: f32,
        width: f32,
        height: f32,
        viewport: UiRect,
    ) -> UiRect {
        let mut x = cursor_x + 14.0;
        let mut y = cursor_y + 14.0;
        if x + width > viewport.x + viewport.width {
            x = (cursor_x - width - 10.0).max(viewport.x);
        }
        if y + height > viewport.y + viewport.height {
            y = (cursor_y - height - 10.0).max(viewport.y);
        }
        UiRect {
            x,
            y,
            width,
            height,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FlipCardState {
    pub flipped: bool,
    pub flip_progress: f32, // 0.0 = front, 1.0 = back
    pub tilt_deg: [f32; 2],
}

impl FlipCardState {
    pub fn tick(&mut self, dt_s: f32, speed: f32) {
        let target = if self.flipped { 1.0 } else { 0.0 };
        self.flip_progress += (target - self.flip_progress) * (dt_s * speed).clamp(0.0, 1.0);
    }
    pub fn showing_back(&self) -> bool {
        self.flip_progress >= 0.5
    }
}

// ============================================================================
// 5. MULTI-LAYER PROGRESS (HEALTH + RECOVERABLE + DELAYED DAMAGE + SHIELD)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MultiLayerProgress {
    pub max: f32,
    pub current: f32,
    pub recoverable: f32,
    pub delayed_trail: f32,
    pub shield: f32,
    pub trail_speed: f32,
}

impl MultiLayerProgress {
    pub fn new(max: f32) -> Self {
        Self {
            max: max.max(1.0),
            current: max,
            recoverable: max,
            delayed_trail: max,
            shield: 0.0,
            trail_speed: 35.0,
        }
    }

    pub fn apply_damage(&mut self, amount: f32, recoverable_ratio: f32) {
        let dmg = amount.max(0.0);
        let shield_abs = dmg.min(self.shield);
        self.shield -= shield_abs;
        let rem = dmg - shield_abs;
        let prev = self.current;
        self.current = (self.current - rem).max(0.0);
        self.recoverable = (self.current
            + (prev - self.current) * recoverable_ratio.clamp(0.0, 1.0))
        .min(self.max);
    }

    pub fn tick(&mut self, dt_s: f32) {
        if self.delayed_trail > self.current {
            self.delayed_trail = (self.delayed_trail - self.trail_speed * dt_s).max(self.current);
        } else {
            self.delayed_trail = self.current;
        }
    }
}

// ============================================================================
// 6. REAL PIPELINE LOADING TRACKER (NEVER FAKES PERCENTAGES!)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LoadingStageKind {
    Assets,
    Scene,
    WorldStreaming,
    ShaderCompilation,
    GeometryGeneration,
    GpuUpload,
    ProjectInit,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoadingStage {
    pub kind: LoadingStageKind,
    pub label: String,
    pub completed_units: u64,
    pub total_units: Option<u64>, // None -> indeterminate indicator!
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LoadingPipelineTracker {
    pub stages: Vec<LoadingStage>,
    pub cancelled: bool,
    pub tips: Vec<String>,
}

impl LoadingPipelineTracker {
    /// Returns `Some(0.0..=1.0)` ONLY when every active stage has a known `total_units`;
    /// returns `None` (indeterminate) rather than fabricating a fake percentage!
    pub fn deterministic_progress(&self) -> Option<f32> {
        if self.stages.is_empty() {
            return None;
        }
        let mut done = 0u64;
        let mut total = 0u64;
        for s in &self.stages {
            let t = s.total_units?;
            done += s.completed_units.min(t);
            total += t;
        }
        if total == 0 {
            None
        } else {
            Some((done as f64 / total as f64).clamp(0.0, 1.0) as f32)
        }
    }

    pub fn has_error(&self) -> bool {
        self.stages.iter().any(|s| s.error.is_some())
    }
}

// ============================================================================
// 7. SHARED TIME-DOMAIN UI TIMER SERVICE (FPS-INDEPENDENT)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TimeDomain {
    RealTime,
    GameplayTime,
    UiTime,
    SimulationTime,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TimerMode {
    Stopwatch,
    Countdown { duration_s: u32 },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiTimerEntry {
    pub id: String,
    pub domain: TimeDomain,
    pub mode: TimerMode,
    pub elapsed_s: f64,
    pub paused: bool,
    pub laps: Vec<f64>,
    pub completed: bool,
}

impl UiTimerEntry {
    pub fn remaining_s(&self) -> f64 {
        match self.mode {
            TimerMode::Stopwatch => self.elapsed_s,
            TimerMode::Countdown { duration_s } => (duration_s as f64 - self.elapsed_s).max(0.0),
        }
    }

    pub fn format_mm_ss_ms(&self) -> String {
        let t = self.remaining_s().max(0.0);
        let mins = (t / 60.0).floor() as u64;
        let secs = (t % 60.0).floor() as u64;
        let ms = ((t.fract()) * 1000.0).floor() as u64;
        format!("{:02}:{:02}.{:03}", mins, secs, ms)
    }
}

#[derive(Debug, Clone, Default)]
pub struct UiTimerService {
    pub timers: BTreeMap<String, UiTimerEntry>,
}

impl UiTimerService {
    pub fn start(&mut self, id: impl Into<String>, domain: TimeDomain, mode: TimerMode) {
        let key = id.into();
        self.timers.insert(
            key.clone(),
            UiTimerEntry {
                id: key,
                domain,
                mode,
                elapsed_s: 0.0,
                paused: false,
                laps: Vec::new(),
                completed: false,
            },
        );
    }

    pub fn record_lap(&mut self, id: &str) {
        if let Some(t) = self.timers.get_mut(id) {
            t.laps.push(t.elapsed_s);
        }
    }

    /// Advances all timers belonging to `domain` by `dt_s` and returns IDs of newly completed timers.
    pub fn step_domain(&mut self, domain: TimeDomain, dt_s: f64) -> Vec<String> {
        let mut finished = Vec::new();
        for t in self.timers.values_mut() {
            if t.domain != domain || t.paused || t.completed {
                continue;
            }
            t.elapsed_s += dt_s.max(0.0);
            if let TimerMode::Countdown { duration_s } = t.mode {
                if t.elapsed_s >= duration_s as f64 {
                    t.elapsed_s = duration_s as f64;
                    t.completed = true;
                    finished.push(t.id.clone());
                }
            }
        }
        finished
    }
}

// ============================================================================
// 8. COMPOSABLE SHAPE PATHS (STAR, TRAPEZOID, SLANTED, SPEECH BUBBLE, HOLES)
// ============================================================================

/// Generates composable polygon contours on top of `ShapeKind::Polygon` without bloating the enum!
pub struct ShapePathBuilder;

impl ShapePathBuilder {
    pub fn slanted_rect(width: f32, height: f32, skew_px: f32) -> Vec<[f32; 2]> {
        vec![
            [skew_px.max(0.0), 0.0],
            [width, 0.0],
            [(width - skew_px.max(0.0)).max(0.0), height],
            [0.0, height],
        ]
    }

    pub fn trapezoid(top_width: f32, bottom_width: f32, height: f32) -> Vec<[f32; 2]> {
        let dx = (bottom_width - top_width) * 0.5;
        vec![
            [dx.max(0.0), 0.0],
            [dx.max(0.0) + top_width, 0.0],
            [bottom_width, height],
            [0.0, height],
        ]
    }

    pub fn star(cx: f32, cy: f32, outer_r: f32, inner_r: f32, points: usize) -> Vec<[f32; 2]> {
        let n = points.max(3);
        let mut out = Vec::with_capacity(n * 2);
        for i in 0..(n * 2) {
            let r = if i % 2 == 0 { outer_r } else { inner_r };
            let a = (i as f32 * std::f32::consts::PI / n as f32) - std::f32::consts::FRAC_PI_2;
            out.push([cx + a.cos() * r, cy + a.sin() * r]);
        }
        out
    }

    pub fn speech_bubble(width: f32, height: f32, tail_h: f32) -> Vec<[f32; 2]> {
        let body_h = (height - tail_h).max(10.0);
        vec![
            [0.0, 0.0],
            [width, 0.0],
            [width, body_h],
            [width * 0.35, body_h],
            [width * 0.22, height],
            [width * 0.20, body_h],
            [0.0, body_h],
        ]
    }
}

/// Compound polygon path supporting outer contour + interior holes with exact even-odd hit-testing.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompoundPath {
    pub outer: Vec<[f32; 2]>,
    pub holes: Vec<Vec<[f32; 2]>>,
}

impl CompoundPath {
    pub fn hit_test_local(&self, x: f32, y: f32) -> bool {
        let rect = UiRect {
            x: 0.0,
            y: 0.0,
            width: 1.0,
            height: 1.0,
        };
        let in_outer = crate::ShapeKind::Polygon {
            points: self.outer.clone(),
        }
        .hit_test_point(rect, x, y);
        if !in_outer {
            return false;
        }
        for hole in &self.holes {
            if (crate::ShapeKind::Polygon {
                points: hole.clone(),
            })
            .hit_test_point(rect, x, y)
            {
                return false;
            }
        }
        true
    }
}
