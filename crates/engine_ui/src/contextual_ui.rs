//! Universal Contextual UI Engine (`engine_ui::contextual_ui`).
//!
//! 100% game-agnostic UI models and solvers for:
//! - World-space anchored Contextual Interaction Prompts (Press & Hold progress, availability, failure reasons)
//! - Variable-segment Radial Menu (mouse/gamepad/keyboard selection + deadzone)
//! - Priority-sorted, deduplicated Notification Queue
//! - Contextual HUD Mode switching (`OnFoot`, `InVehicle`, `Dialogue`, `Map`, `Menu`) + generic Vehicle HUD state
//! - Screen-space World Marker decluttering & off-screen edge clamping
//! - One-shot Contextual Tutorial memory.

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PromptAvailability {
    Available,
    Unavailable,
    Locked,
    Busy,
    InProgress,
    Completed,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContextualActionItem {
    pub action_id: String,
    pub label: String,
    pub input_glyph: String,
    pub availability: PromptAvailability,
    pub failure_reason: Option<String>,
    pub hold_duration_s: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContextualPromptModel {
    pub entity_name: String,
    pub category: String,
    pub world_pos: [f32; 3],
    pub distance_m: f32,
    pub primary_action: ContextualActionItem,
    pub secondary_actions: Vec<ContextualActionItem>,
    pub hold_progress: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RadialMenuItem {
    pub id: String,
    pub label: String,
    pub description: String,
    pub enabled: bool,
    pub badge: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RadialMenuState {
    pub open: bool,
    pub title: String,
    pub items: Vec<RadialMenuItem>,
    pub hovered_index: Option<usize>,
    pub dead_zone_px: f32,
}

impl RadialMenuState {
    pub fn open_with(&mut self, title: impl Into<String>, items: Vec<RadialMenuItem>) {
        self.open = !items.is_empty();
        self.title = title.into();
        self.items = items;
        self.hovered_index = None;
        if self.dead_zone_px <= 0.0 {
            self.dead_zone_px = 24.0;
        }
    }

    pub fn close(&mut self) {
        self.open = false;
        self.hovered_index = None;
    }

    /// Updates `hovered_index` from a 2D pointer offset relative to the radial center.
    pub fn update_pointer(&mut self, dx: f32, dy: f32) -> Option<usize> {
        if !self.open || self.items.is_empty() {
            self.hovered_index = None;
            return None;
        }
        let dist = dx.hypot(dy);
        if dist < self.dead_zone_px {
            self.hovered_index = None;
            return None;
        }
        let mut ang = dy.atan2(dx) + std::f32::consts::FRAC_PI_2;
        if ang < 0.0 {
            ang += std::f32::consts::TAU;
        }
        let n = self.items.len();
        let idx = ((ang / std::f32::consts::TAU) * n as f32).floor() as usize % n;
        self.hovered_index = Some(idx);
        Some(idx)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum NotificationKind {
    Info,
    Success,
    Warning,
    Error,
    Quest,
    Item,
    Area,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiNotification {
    pub dedup_key: String,
    pub kind: NotificationKind,
    pub title: String,
    pub subtitle: String,
    pub priority: u8,
    pub remaining_s: f32,
    pub total_s: f32,
    pub count: u32,
}

/// Priority-sorted, deduplicated, rate-limited notification queue.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NotificationQueue {
    pub active: Vec<UiNotification>,
    pub max_visible: usize,
    pub cooldowns: HashMap<String, f32>,
}

impl Default for NotificationQueue {
    fn default() -> Self {
        Self {
            active: Vec::new(),
            max_visible: 3,
            cooldowns: HashMap::new(),
        }
    }
}

impl NotificationQueue {
    pub fn push(
        &mut self,
        dedup_key: impl Into<String>,
        kind: NotificationKind,
        title: impl Into<String>,
        subtitle: impl Into<String>,
        priority: u8,
        duration_s: f32,
    ) {
        let key = dedup_key.into();
        // Aggregate duplicate active notifications instead of spamming the screen
        if let Some(existing) = self.active.iter_mut().find(|n| n.dedup_key == key) {
            existing.count += 1;
            existing.remaining_s = duration_s.max(existing.remaining_s);
            return;
        }
        if self.cooldowns.get(&key).copied().unwrap_or(0.0) > 0.0 {
            return;
        }
        self.cooldowns.insert(key.clone(), 1.2);
        self.active.push(UiNotification {
            dedup_key: key,
            kind,
            title: title.into(),
            subtitle: subtitle.into(),
            priority,
            remaining_s: duration_s.max(0.8),
            total_s: duration_s.max(0.8),
            count: 1,
        });
        self.active.sort_by(|a, b| b.priority.cmp(&a.priority));
        if self.active.len() > self.max_visible * 2 {
            self.active.truncate(self.max_visible * 2);
        }
    }

    pub fn tick(&mut self, dt_s: f32) {
        for n in &mut self.active {
            n.remaining_s -= dt_s;
        }
        self.active.retain(|n| n.remaining_s > 0.0);
        for v in self.cooldowns.values_mut() {
            *v = (*v - dt_s).max(0.0);
        }
        self.cooldowns.retain(|_, &mut v| v > 0.0);
    }

    pub fn visible(&self) -> &[UiNotification] {
        let n = self.active.len().min(self.max_visible);
        &self.active[..n]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum HudContextMode {
    #[default]
    OnFoot,
    InVehicle,
    Dialogue,
    Map,
    Menu,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct VehicleHudState {
    pub vehicle_name: String,
    pub speed_kmh: f32,
    pub rpm_norm: f32,
    pub gear: i8,
    pub fuel_norm: f32,
    pub integrity_norm: f32,
    pub occupied_seats: u8,
    pub total_seats: u8,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ContextualTutorialTracker {
    pub shown_ids: HashSet<String>,
}

impl ContextualTutorialTracker {
    /// Returns true the first time `tutorial_id` is triggered, false on subsequent calls.
    pub fn trigger_once(&mut self, tutorial_id: &str) -> bool {
        self.shown_ids.insert(tutorial_id.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_radial_menu_selection_notification_dedup_and_tutorial_memory() {
        let mut rm = RadialMenuState::default();
        rm.open_with(
            "Azioni",
            vec![
                RadialMenuItem {
                    id: "a".into(),
                    label: "Parla".into(),
                    description: "".into(),
                    enabled: true,
                    badge: "1".into(),
                },
                RadialMenuItem {
                    id: "b".into(),
                    label: "Ispeziona".into(),
                    description: "".into(),
                    enabled: true,
                    badge: "2".into(),
                },
                RadialMenuItem {
                    id: "c".into(),
                    label: "Usa".into(),
                    description: "".into(),
                    enabled: true,
                    badge: "3".into(),
                },
                RadialMenuItem {
                    id: "d".into(),
                    label: "Chiudi".into(),
                    description: "".into(),
                    enabled: true,
                    badge: "4".into(),
                },
            ],
        );
        assert_eq!(rm.update_pointer(5.0, 5.0), None); // inside deadzone
        assert_eq!(rm.update_pointer(0.0, -60.0), Some(0)); // top
        assert_eq!(rm.update_pointer(60.0, 0.0), Some(1)); // right

        let mut nq = NotificationQueue::default();
        nq.push(
            "pickup_item",
            NotificationKind::Item,
            "Oggetto raccolto",
            "+1",
            5,
            3.0,
        );
        nq.push(
            "pickup_item",
            NotificationKind::Item,
            "Oggetto raccolto",
            "+1",
            5,
            3.0,
        );
        assert_eq!(nq.active.len(), 1);
        assert_eq!(nq.active[0].count, 2);
        nq.tick(3.5);
        assert!(nq.active.is_empty());

        let mut tut = ContextualTutorialTracker::default();
        assert!(tut.trigger_once("first_vehicle"));
        assert!(!tut.trigger_once("first_vehicle"));
    }
}
