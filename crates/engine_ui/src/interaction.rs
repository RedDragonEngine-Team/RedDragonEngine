//! Unified UI Event Routing (Capture -> Target -> Bubble), Hit-Testing, Focus Manager & Drag-and-Drop (`engine_ui::interaction`).

use crate::style::WidgetStateFlags;
use crate::{UiDrawCommand, UiTree, WidgetId, WidgetKind};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventPhase {
    Capture,
    Target,
    Bubble,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerButton {
    Primary,
    Secondary,
    Middle,
}

#[derive(Debug, Clone, PartialEq)]
pub enum UiEventKind {
    PointerEnter,
    PointerLeave,
    PointerMove {
        x: f32,
        y: f32,
    },
    PointerDown {
        x: f32,
        y: f32,
        button: PointerButton,
    },
    PointerUp {
        x: f32,
        y: f32,
        button: PointerButton,
    },
    Click {
        button: PointerButton,
    },
    DoubleClick,
    Wheel {
        dx: f32,
        dy: f32,
    },
    KeyDown {
        key: String,
        shift: bool,
        ctrl: bool,
    },
    TextInput(String),
    FocusIn,
    FocusOut,
    Navigate(NavDirection),
    ValueChanged(f32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavDirection {
    Next,     // Tab
    Previous, // Shift+Tab
    Up,
    Down,
    Left,
    Right,
    Confirm,
    Cancel,
}

#[derive(Debug, Clone)]
pub struct UiEvent {
    pub kind: UiEventKind,
    pub target: WidgetId,
    pub phase: EventPhase,
    pub propagation_stopped: bool,
    pub default_prevented: bool,
}

impl UiEvent {
    pub fn new(target: WidgetId, kind: UiEventKind) -> Self {
        Self {
            kind,
            target,
            phase: EventPhase::Target,
            propagation_stopped: false,
            default_prevented: false,
        }
    }

    pub fn stop_propagation(&mut self) {
        self.propagation_stopped = true;
    }

    pub fn prevent_default(&mut self) {
        self.default_prevented = true;
    }
}

/// Topmost Z-order hit-test against a resolved draw list (iterates back-to-front in reverse).
/// For `WidgetKind::Shape`, performs exact geometric/analytical hit-testing against the shape!
pub fn hit_test(draw_list: &[UiDrawCommand], x: f32, y: f32) -> Option<WidgetId> {
    for cmd in draw_list.iter().rev() {
        let hit = match &cmd.kind {
            WidgetKind::Shape { kind, .. } => kind.hit_test_point(cmd.resolved_rect, x, y),
            _ => cmd.resolved_rect.contains_point(x, y),
        };
        if hit {
            return Some(cmd.widget_id);
        }
    }
    None
}

/// Builds the ancestor path `[root, ..., parent, target]` for Capture -> Target -> Bubble routing.
pub fn ancestor_path(tree: &UiTree, target: WidgetId) -> Vec<WidgetId> {
    let mut parent_map: HashMap<WidgetId, WidgetId> = HashMap::new();
    for (&pid, w) in &tree.widgets {
        for &cid in &w.children {
            parent_map.insert(cid, pid);
        }
    }
    let mut path = vec![target];
    let mut cur = target;
    while let Some(&p) = parent_map.get(&cur) {
        path.push(p);
        cur = p;
    }
    path.reverse();
    path
}

/// Dispatches an event through `Capture -> Target -> Bubble`, respecting `stop_propagation()`.
pub fn dispatch_event<F>(tree: &UiTree, event: &mut UiEvent, mut handler: F)
where
    F: FnMut(WidgetId, &mut UiEvent),
{
    let path = ancestor_path(tree, event.target);
    if path.is_empty() {
        return;
    }
    // 1. Capture (root -> parent)
    event.phase = EventPhase::Capture;
    for &id in &path[..path.len() - 1] {
        handler(id, event);
        if event.propagation_stopped {
            return;
        }
    }
    // 2. Target
    event.phase = EventPhase::Target;
    handler(event.target, event);
    if event.propagation_stopped {
        return;
    }
    // 3. Bubble (parent -> root)
    event.phase = EventPhase::Bubble;
    for &id in path[..path.len() - 1].iter().rev() {
        handler(id, event);
        if event.propagation_stopped {
            return;
        }
    }
}

/// Focus Manager with Tab/Shift+Tab/Gamepad navigation, Modal Focus Scopes, and Gameplay Input Blocking.
#[derive(Debug, Default)]
pub struct FocusManager {
    pub focused: Option<WidgetId>,
    pub hovered: Option<WidgetId>,
    pub pressed: Option<WidgetId>,
    pub modal_stack: Vec<(WidgetId, Option<WidgetId>)>, // (modal_id, previous_focus)
    pub states: HashMap<WidgetId, WidgetStateFlags>,
}

impl FocusManager {
    pub fn set_focus(&mut self, id: Option<WidgetId>) {
        if let Some(old) = self.focused {
            let st = self.states.entry(old).or_default();
            *st = st
                .without(WidgetStateFlags::FOCUSED)
                .without(WidgetStateFlags::FOCUS_VISIBLE);
        }
        self.focused = id;
        if let Some(new_id) = id {
            let st = self.states.entry(new_id).or_default();
            *st = st
                .with(WidgetStateFlags::FOCUSED)
                .with(WidgetStateFlags::FOCUS_VISIBLE);
        }
    }

    pub fn push_modal(&mut self, modal_id: WidgetId) {
        let prev = self.focused;
        self.modal_stack.push((modal_id, prev));
        self.set_focus(Some(modal_id));
    }

    pub fn pop_modal(&mut self) {
        if let Some((_, prev)) = self.modal_stack.pop() {
            self.set_focus(prev);
        }
    }

    /// Returns `true` when gameplay movement/camera input MUST be blocked (e.g. typing in a `TextInput` or an open `Modal`).
    pub fn blocks_gameplay_input(&self, tree: &UiTree) -> bool {
        if !self.modal_stack.is_empty() {
            return true;
        }
        if let Some(fid) = self.focused {
            if let Some(w) = tree.widgets.get(&fid) {
                return matches!(
                    w.kind,
                    WidgetKind::TextInput { .. } | WidgetKind::Modal { .. }
                );
            }
        }
        false
    }

    /// Cycles focus across focusable interactive widgets (Tab / Shift+Tab / Gamepad D-Pad).
    pub fn navigate(&mut self, tree: &UiTree, dir: NavDirection) -> Option<WidgetId> {
        let focusable: Vec<WidgetId> = tree
            .widgets
            .values()
            .filter(|w| {
                w.visible
                    && matches!(
                        w.kind,
                        WidgetKind::Button { .. }
                            | WidgetKind::TextInput { .. }
                            | WidgetKind::Checkbox { .. }
                            | WidgetKind::Slider { .. }
                            | WidgetKind::ComboBox { .. }
                            | WidgetKind::Slot { .. }
                    )
            })
            .map(|w| w.id)
            .collect();
        if focusable.is_empty() {
            return None;
        }
        let cur_idx = self
            .focused
            .and_then(|f| focusable.iter().position(|&id| id == f));
        let next_idx = match (cur_idx, dir) {
            (None, _) => 0,
            (Some(i), NavDirection::Next | NavDirection::Down | NavDirection::Right) => {
                (i + 1) % focusable.len()
            }
            (Some(i), NavDirection::Previous | NavDirection::Up | NavDirection::Left) => {
                (i + focusable.len() - 1) % focusable.len()
            }
            (Some(i), _) => i,
        };
        let next_id = focusable[next_idx];
        self.set_focus(Some(next_id));
        Some(next_id)
    }

    pub fn state_of(&self, id: WidgetId) -> WidgetStateFlags {
        self.states
            .get(&id)
            .copied()
            .unwrap_or(WidgetStateFlags::DEFAULT)
    }
}

// ============================================================================
// DRAG & DROP FRAMEWORK
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DragPayload {
    Widget(WidgetId),
    Asset {
        path: String,
        kind: String,
    },
    Entity(String),
    Texture(String),
    Material(String),
    InventoryItem {
        item_id: String,
        count: u32,
        source_slot: u32,
    },
    Custom {
        tag: String,
        data: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DropEffect {
    Copy,
    Move,
    Link,
    Reject,
}

#[derive(Debug, Clone)]
pub struct ActiveDrag {
    pub source_widget: WidgetId,
    pub payload: DragPayload,
    pub start_pos: [f32; 2],
    pub current_pos: [f32; 2],
    pub active: bool, // becomes true once movement exceeds drag_threshold
    pub effect: DropEffect,
}

#[derive(Debug)]
pub struct DragDropManager {
    pub drag_threshold_px: f32,
    pub current: Option<ActiveDrag>,
}

impl Default for DragDropManager {
    fn default() -> Self {
        Self {
            drag_threshold_px: 5.0,
            current: None,
        }
    }
}

impl DragDropManager {
    pub fn begin_candidate(
        &mut self,
        source_widget: WidgetId,
        payload: DragPayload,
        pos: [f32; 2],
    ) {
        self.current = Some(ActiveDrag {
            source_widget,
            payload,
            start_pos: pos,
            current_pos: pos,
            active: false,
            effect: DropEffect::Move,
        });
    }

    pub fn update_pointer(&mut self, pos: [f32; 2]) -> bool {
        if let Some(drag) = self.current.as_mut() {
            drag.current_pos = pos;
            if !drag.active {
                let dx = pos[0] - drag.start_pos[0];
                let dy = pos[1] - drag.start_pos[1];
                if (dx * dx + dy * dy).sqrt() >= self.drag_threshold_px {
                    drag.active = true;
                }
            }
            return drag.active;
        }
        false
    }

    pub fn complete_drop<V>(&mut self, validator: V) -> Option<(DragPayload, DropEffect)>
    where
        V: FnOnce(&DragPayload) -> DropEffect,
    {
        let drag = self.current.take()?;
        if !drag.active {
            return None;
        }
        let eff = validator(&drag.payload);
        if eff == DropEffect::Reject {
            None
        } else {
            Some((drag.payload, eff))
        }
    }

    pub fn cancel(&mut self) {
        self.current = None;
    }
}
