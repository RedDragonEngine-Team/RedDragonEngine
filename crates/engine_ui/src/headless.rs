//! Headless UI Controls, Universal Control Behaviors, Shared SelectionModel & Named Slots (`engine_ui::headless`).
//!
//! Separates interactive control logic completely from visual representation so Anime, Fantasy,
//! Sci-Fi, Horror, and Editor skins share ONE authoritative behavior implementation.

use crate::WidgetId;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::hash::Hash;

// ============================================================================
// 1. UNIVERSAL CONTROL BEHAVIORS (COMPOSABLE BITFLAGS)
// ============================================================================

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ControlBehaviorFlags(u32);

impl ControlBehaviorFlags {
    pub const NONE: Self = Self(0);
    pub const CLICKABLE: Self = Self(1 << 0);
    pub const HOVERABLE: Self = Self(1 << 1);
    pub const FOCUSABLE: Self = Self(1 << 2);
    pub const SELECTABLE: Self = Self(1 << 3);
    pub const CHECKABLE: Self = Self(1 << 4);
    pub const DRAGGABLE: Self = Self(1 << 5);
    pub const DROPPABLE: Self = Self(1 << 6);
    pub const SCROLLABLE: Self = Self(1 << 7);
    pub const RESIZABLE: Self = Self(1 << 8);
    pub const EDITABLE: Self = Self(1 << 9);
    pub const EXPANDABLE: Self = Self(1 << 10);
    pub const COLLAPSIBLE: Self = Self(1 << 11);
    pub const DISMISSIBLE: Self = Self(1 << 12);
    pub const REPEATABLE: Self = Self(1 << 13);
    pub const ANIMATABLE: Self = Self(1 << 14);

    #[inline]
    pub const fn contains(self, flag: Self) -> bool {
        (self.0 & flag.0) == flag.0
    }
    #[inline]
    pub const fn with(self, flag: Self) -> Self {
        Self(self.0 | flag.0)
    }
}

// ============================================================================
// 2. NAMED COMPONENT SLOTS (COMPOSITION)
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum SlotName {
    Header,
    Body,
    Footer,
    LeadingIcon,
    TrailingIcon,
    Background,
    Overlay,
    Content,
    Tooltip,
    Badge,
    LoadingContent,
    EmptyContent,
    SelectedContent,
    Custom(String),
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WidgetSlotMap {
    pub slots: BTreeMap<SlotName, WidgetId>,
}

impl WidgetSlotMap {
    pub fn set(&mut self, slot: SlotName, widget_id: WidgetId) {
        self.slots.insert(slot, widget_id);
    }
    pub fn get(&self, slot: &SlotName) -> Option<WidgetId> {
        self.slots.get(slot).copied()
    }
}

// ============================================================================
// 3. SHARED SELECTION MODEL (SINGLE / MULTI / RANGE / TOGGLE / ANCHOR)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SelectionMode {
    Single,
    Multiple,
}

/// Stable-key selection model shared across Tables, Lists, Grids, Inventories, Trees & NodeGraphs.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SelectionModel<K: Eq + Hash + Clone> {
    pub mode: SelectionMode,
    pub selected: HashSet<K>,
    pub anchor: Option<K>,
    pub cursor: Option<K>,
}

impl<K: Eq + Hash + Clone> Default for SelectionModel<K> {
    fn default() -> Self {
        Self::new(SelectionMode::Multiple)
    }
}

impl<K: Eq + Hash + Clone> SelectionModel<K> {
    pub fn new(mode: SelectionMode) -> Self {
        Self {
            mode,
            selected: HashSet::new(),
            anchor: None,
            cursor: None,
        }
    }

    pub fn select_only(&mut self, key: K) {
        self.selected.clear();
        self.selected.insert(key.clone());
        self.anchor = Some(key.clone());
        self.cursor = Some(key);
    }

    pub fn toggle(&mut self, key: K) {
        if self.mode == SelectionMode::Single {
            if self.selected.contains(&key) {
                self.selected.clear();
            } else {
                self.select_only(key);
            }
            return;
        }
        if !self.selected.remove(&key) {
            self.selected.insert(key.clone());
        }
        self.anchor = Some(key.clone());
        self.cursor = Some(key);
    }

    /// Shift-click range selection along an ordered slice of stable keys.
    pub fn select_range(&mut self, ordered_keys: &[K], target: &K) {
        if self.mode == SelectionMode::Single {
            self.select_only(target.clone());
            return;
        }
        let Some(end_idx) = ordered_keys.iter().position(|k| k == target) else {
            return;
        };
        let start_idx = self
            .anchor
            .as_ref()
            .and_then(|a| ordered_keys.iter().position(|k| k == a))
            .unwrap_or(end_idx);
        let (lo, hi) = if start_idx <= end_idx {
            (start_idx, end_idx)
        } else {
            (end_idx, start_idx)
        };
        self.selected.clear();
        for k in &ordered_keys[lo..=hi] {
            self.selected.insert(k.clone());
        }
        self.cursor = Some(target.clone());
    }

    pub fn select_all(&mut self, ordered_keys: &[K]) {
        if self.mode == SelectionMode::Multiple {
            self.selected = ordered_keys.iter().cloned().collect();
        }
    }

    pub fn clear(&mut self) {
        self.selected.clear();
        self.anchor = None;
        self.cursor = None;
    }

    pub fn is_selected(&self, key: &K) -> bool {
        self.selected.contains(key)
    }
}

// ============================================================================
// 4. HEADLESS BUTTON (CLICK / DOUBLE-CLICK / LONG-PRESS / REPEAT / HOLD)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonEvent {
    Pressed,
    Released,
    Clicked,
    DoubleClicked,
    LongPressed,
    RepeatTick,
}

#[derive(Debug, Clone)]
pub struct HeadlessButton {
    pub disabled: bool,
    pub toggleable: bool,
    pub toggled: bool,
    pub pressed: bool,
    pub hold_duration_s: f32,
    pub long_press_threshold_s: f32,
    pub repeat_interval_s: f32,
    pub double_click_window_s: f32,
    long_press_fired: bool,
    repeat_accum_s: f32,
    since_last_click_s: f32,
}

impl Default for HeadlessButton {
    fn default() -> Self {
        Self {
            disabled: false,
            toggleable: false,
            toggled: false,
            pressed: false,
            hold_duration_s: 0.0,
            long_press_threshold_s: 0.5,
            repeat_interval_s: 0.0,
            double_click_window_s: 0.35,
            long_press_fired: false,
            repeat_accum_s: 0.0,
            since_last_click_s: 10.0,
        }
    }
}

impl HeadlessButton {
    pub fn on_press(&mut self) -> Vec<ButtonEvent> {
        if self.disabled {
            return Vec::new();
        }
        self.pressed = true;
        self.hold_duration_s = 0.0;
        self.long_press_fired = false;
        self.repeat_accum_s = 0.0;
        vec![ButtonEvent::Pressed]
    }

    pub fn on_release(&mut self, inside: bool) -> Vec<ButtonEvent> {
        if !self.pressed {
            return Vec::new();
        }
        self.pressed = false;
        let mut ev = vec![ButtonEvent::Released];
        if inside && !self.disabled && !self.long_press_fired {
            if self.toggleable {
                self.toggled = !self.toggled;
            }
            if self.since_last_click_s <= self.double_click_window_s {
                ev.push(ButtonEvent::DoubleClicked);
                self.since_last_click_s = 10.0;
            } else {
                ev.push(ButtonEvent::Clicked);
                self.since_last_click_s = 0.0;
            }
        }
        ev
    }

    pub fn tick(&mut self, dt_s: f32) -> Vec<ButtonEvent> {
        let mut ev = Vec::new();
        self.since_last_click_s = (self.since_last_click_s + dt_s).min(10.0);
        if self.pressed && !self.disabled {
            self.hold_duration_s += dt_s;
            if !self.long_press_fired
                && self.long_press_threshold_s > 0.0
                && self.hold_duration_s >= self.long_press_threshold_s
            {
                self.long_press_fired = true;
                ev.push(ButtonEvent::LongPressed);
            }
            if self.repeat_interval_s > 0.0 {
                self.repeat_accum_s += dt_s;
                while self.repeat_accum_s >= self.repeat_interval_s {
                    self.repeat_accum_s -= self.repeat_interval_s;
                    ev.push(ButtonEvent::RepeatTick);
                }
            }
        }
        ev
    }
}

// ============================================================================
// 5. HEADLESS SELECT (SINGLE / MULTI / SEARCH / GROUPS / KEYBOARD+GAMEPAD)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SelectOption {
    pub id: String,
    pub label: String,
    pub group: Option<String>,
    pub disabled: bool,
    pub icon: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct HeadlessSelect {
    pub options: Vec<SelectOption>,
    pub open: bool,
    pub search_query: String,
    pub highlighted_index: usize,
    pub selection: SelectionModel<String>,
}

impl HeadlessSelect {
    pub fn new(options: Vec<SelectOption>, multi: bool) -> Self {
        Self {
            options,
            open: false,
            search_query: String::new(),
            highlighted_index: 0,
            selection: SelectionModel::new(if multi {
                SelectionMode::Multiple
            } else {
                SelectionMode::Single
            }),
        }
    }

    pub fn filtered_indices(&self) -> Vec<usize> {
        let q = self.search_query.trim().to_lowercase();
        self.options
            .iter()
            .enumerate()
            .filter(|(_, o)| q.is_empty() || o.label.to_lowercase().contains(&q))
            .map(|(i, _)| i)
            .collect()
    }

    pub fn navigate(&mut self, delta: isize) {
        let vis = self.filtered_indices();
        if vis.is_empty() {
            return;
        }
        let n = vis.len() as isize;
        let next = (self.highlighted_index as isize + delta).rem_euclid(n) as usize;
        self.highlighted_index = next;
    }

    pub fn confirm_highlighted(&mut self) -> Option<String> {
        let vis = self.filtered_indices();
        let &opt_idx = vis.get(self.highlighted_index)?;
        let opt = &self.options[opt_idx];
        if opt.disabled {
            return None;
        }
        let id = opt.id.clone();
        if self.selection.mode == SelectionMode::Single {
            self.selection.select_only(id.clone());
            self.open = false;
        } else {
            self.selection.toggle(id.clone());
        }
        Some(id)
    }
}

// ============================================================================
// 6. HEADLESS SLIDER (LINEAR / LOGARITHMIC / RANGE / STEP / SNAP / INVERTED)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SliderScale {
    Linear,
    Logarithmic,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HeadlessSlider {
    pub min: f32,
    pub max: f32,
    pub value: f32,
    pub range_end: Option<f32>, // Some(...) enables RangeSlider!
    pub step: f32,
    pub inverted: bool,
    pub scale: SliderScale,
}

impl HeadlessSlider {
    pub fn new(min: f32, max: f32, value: f32) -> Self {
        Self {
            min,
            max: max.max(min + 1e-5),
            value: value.clamp(min, max),
            range_end: None,
            step: 0.0,
            inverted: false,
            scale: SliderScale::Linear,
        }
    }

    pub fn normalized(&self) -> f32 {
        let raw = match self.scale {
            SliderScale::Linear => (self.value - self.min) / (self.max - self.min),
            SliderScale::Logarithmic => {
                let lo = self.min.max(1e-4).ln();
                let hi = self.max.max(self.min.max(1e-4) + 1e-4).ln();
                (self.value.max(1e-4).ln() - lo) / (hi - lo)
            }
        }
        .clamp(0.0, 1.0);
        if self.inverted {
            1.0 - raw
        } else {
            raw
        }
    }

    pub fn set_from_normalized(&mut self, t: f32) {
        let t = t.clamp(0.0, 1.0);
        let eff = if self.inverted { 1.0 - t } else { t };
        let mut v = match self.scale {
            SliderScale::Linear => self.min + (self.max - self.min) * eff,
            SliderScale::Logarithmic => {
                let lo = self.min.max(1e-4).ln();
                let hi = self.max.max(self.min.max(1e-4) + 1e-4).ln();
                (lo + (hi - lo) * eff).exp()
            }
        };
        if self.step > 0.0 {
            v = ((v - self.min) / self.step).round() * self.step + self.min;
        }
        self.value = v.clamp(self.min, self.max);
    }
}

// ============================================================================
// 7. HEADLESS TEXT INPUT (CHAR/GRAPHEME-SAFE CARET, SELECTION, UNDO/REDO, MASK)
// ============================================================================

#[derive(Debug, Clone, Default)]
pub struct HeadlessTextInput {
    pub text: String,
    pub caret_char: usize,
    pub selection_anchor: Option<usize>,
    pub max_chars: Option<usize>,
    pub read_only: bool,
    pub password_mask: Option<char>,
    undo_stack: Vec<String>,
    redo_stack: Vec<String>,
}

impl HeadlessTextInput {
    pub fn char_len(&self) -> usize {
        self.text.chars().count()
    }

    fn byte_index_of_char(&self, char_idx: usize) -> usize {
        self.text
            .char_indices()
            .nth(char_idx)
            .map(|(b, _)| b)
            .unwrap_or(self.text.len())
    }

    pub fn insert_str(&mut self, s: &str) {
        if self.read_only || s.is_empty() {
            return;
        }
        self.undo_stack.push(self.text.clone());
        self.redo_stack.clear();
        self.delete_selection_internal();
        let insert_s: String = if let Some(max) = self.max_chars {
            let room = max.saturating_sub(self.char_len());
            s.chars().take(room).collect()
        } else {
            s.to_string()
        };
        let b = self.byte_index_of_char(self.caret_char);
        self.text.insert_str(b, &insert_s);
        self.caret_char += insert_s.chars().count();
    }

    pub fn backspace(&mut self) {
        if self.read_only {
            return;
        }
        self.undo_stack.push(self.text.clone());
        self.redo_stack.clear();
        if self.delete_selection_internal() {
            return;
        }
        if self.caret_char > 0 {
            let start = self.byte_index_of_char(self.caret_char - 1);
            let end = self.byte_index_of_char(self.caret_char);
            self.text.replace_range(start..end, "");
            self.caret_char -= 1;
        }
    }

    fn delete_selection_internal(&mut self) -> bool {
        if let Some(anchor) = self.selection_anchor.take() {
            if anchor != self.caret_char {
                let (lo, hi) = if anchor < self.caret_char {
                    (anchor, self.caret_char)
                } else {
                    (self.caret_char, anchor)
                };
                let sb = self.byte_index_of_char(lo);
                let eb = self.byte_index_of_char(hi);
                self.text.replace_range(sb..eb, "");
                self.caret_char = lo;
                return true;
            }
        }
        false
    }

    pub fn selected_text(&self) -> Option<String> {
        let anchor = self.selection_anchor?;
        if anchor == self.caret_char {
            return None;
        }
        let (lo, hi) = if anchor < self.caret_char {
            (anchor, self.caret_char)
        } else {
            (self.caret_char, anchor)
        };
        Some(self.text.chars().skip(lo).take(hi - lo).collect())
    }

    pub fn display_text(&self) -> String {
        if let Some(mask) = self.password_mask {
            std::iter::repeat_n(mask, self.char_len()).collect()
        } else {
            self.text.clone()
        }
    }

    pub fn undo(&mut self) -> bool {
        if let Some(prev) = self.undo_stack.pop() {
            self.redo_stack
                .push(std::mem::replace(&mut self.text, prev));
            self.caret_char = self.char_len();
            self.selection_anchor = None;
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self) -> bool {
        if let Some(next) = self.redo_stack.pop() {
            self.undo_stack
                .push(std::mem::replace(&mut self.text, next));
            self.caret_char = self.char_len();
            self.selection_anchor = None;
            true
        } else {
            false
        }
    }
}

// ============================================================================
// 8. HEADLESS TABS, ACCORDION & STEPPER/WIZARD
// ============================================================================

#[derive(Debug, Clone, Default)]
pub struct HeadlessTabs {
    pub tab_ids: Vec<String>,
    pub active_index: usize,
    pub closable: bool,
}

impl HeadlessTabs {
    pub fn select(&mut self, idx: usize) {
        if idx < self.tab_ids.len() {
            self.active_index = idx;
        }
    }
    pub fn close(&mut self, idx: usize) -> Option<String> {
        if !self.closable || idx >= self.tab_ids.len() {
            return None;
        }
        let removed = self.tab_ids.remove(idx);
        if self.active_index >= self.tab_ids.len() && !self.tab_ids.is_empty() {
            self.active_index = self.tab_ids.len() - 1;
        }
        Some(removed)
    }
    pub fn reorder(&mut self, from: usize, to: usize) -> bool {
        if from >= self.tab_ids.len() || to >= self.tab_ids.len() || from == to {
            return false;
        }
        let item = self.tab_ids.remove(from);
        self.tab_ids.insert(to, item);
        self.active_index = to;
        true
    }
}

#[derive(Debug, Clone, Default)]
pub struct HeadlessAccordion {
    pub allow_multiple: bool,
    pub expanded_sections: HashSet<String>,
}

impl HeadlessAccordion {
    pub fn toggle(&mut self, section_id: impl Into<String>) {
        let id = section_id.into();
        if self.expanded_sections.contains(&id) {
            self.expanded_sections.remove(&id);
        } else {
            if !self.allow_multiple {
                self.expanded_sections.clear();
            }
            self.expanded_sections.insert(id);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StepStatus {
    Pending,
    Active,
    Completed,
    Locked,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WizardStep {
    pub id: String,
    pub title: String,
    pub optional: bool,
    pub status: StepStatus,
}

#[derive(Debug, Clone, Default)]
pub struct HeadlessStepper {
    pub steps: Vec<WizardStep>,
    pub current: usize,
}

impl HeadlessStepper {
    pub fn next(&mut self) -> bool {
        if self.current + 1 < self.steps.len()
            && self.steps[self.current + 1].status != StepStatus::Locked
        {
            self.steps[self.current].status = StepStatus::Completed;
            self.current += 1;
            self.steps[self.current].status = StepStatus::Active;
            true
        } else {
            false
        }
    }

    pub fn previous(&mut self) -> bool {
        if self.current > 0 {
            self.steps[self.current].status = StepStatus::Pending;
            self.current -= 1;
            self.steps[self.current].status = StepStatus::Active;
            true
        } else {
            false
        }
    }
}
