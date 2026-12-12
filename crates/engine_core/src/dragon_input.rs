//! Mandato 49 (WS04) — `DragonInput`: Canonical unified input authority.
//!
//! Converges keyboard, mouse, gamepad, editor, gameplay, vehicle, UI, dialogue,
//! pause, and debug input behind a single priority-context stack with explicit
//! input consumption and buffering.

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// Canonical input context priority tiers (higher discriminant = higher priority).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum InputContextKind {
    Gameplay = 10,
    Vehicle = 20,
    Editor = 30,
    Dialogue = 40,
    Ui = 50,
    Pause = 60,
    Debug = 70,
}

impl InputContextKind {
    /// Returns true when this context consumes gameplay movement & combat actions.
    pub fn consumes_gameplay(self) -> bool {
        matches!(self, Self::Ui | Self::Dialogue | Self::Pause)
    }
}

/// Action press/hold/release state for the current frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ActionTriggerState {
    #[default]
    Idle,
    Pressed,
    Held,
    Released,
}

/// Axis configuration (deadzone, sensitivity, inversion).
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct AxisSettings {
    pub deadzone: f32,
    pub sensitivity: f32,
    pub invert_x: bool,
    pub invert_y: bool,
}

impl Default for AxisSettings {
    fn default() -> Self {
        Self {
            deadzone: 0.12,
            sensitivity: 1.0,
            invert_x: false,
            invert_y: false,
        }
    }
}

impl AxisSettings {
    pub fn apply_1d(&self, raw: f32, invert: bool) -> f32 {
        let mag = raw.abs();
        if mag <= self.deadzone {
            return 0.0;
        }
        let scaled = ((mag - self.deadzone) / (1.0 - self.deadzone).max(1e-4)).clamp(0.0, 1.0);
        let signed = scaled * raw.signum() * self.sensitivity;
        if invert { -signed } else { signed }
    }

    pub fn apply_2d(&self, raw: [f32; 2]) -> [f32; 2] {
        [
            self.apply_1d(raw[0], self.invert_x),
            self.apply_1d(raw[1], self.invert_y),
        ]
    }
}

/// Buffered action entry (e.g. jump buffering / attack input buffering).
#[derive(Debug, Clone, Copy)]
struct BufferedAction {
    remaining_secs: f32,
}

/// Canonical `DragonInput` service.
#[derive(Debug, Clone, Default)]
pub struct DragonInput {
    active_contexts: HashSet<InputContextKind>,
    action_states: HashMap<String, ActionTriggerState>,
    axes_2d: HashMap<String, [f32; 2]>,
    axes_1d: HashMap<String, f32>,
    buffered_actions: HashMap<String, BufferedAction>,
    pub axis_settings: AxisSettings,
    pub gamepad_connected: bool,
    pub rumble_strength: [f32; 2],
}

impl DragonInput {
    pub fn new() -> Self {
        let mut s = Self::default();
        s.active_contexts.insert(InputContextKind::Gameplay);
        s
    }

    pub fn push_context(&mut self, ctx: InputContextKind) {
        self.active_contexts.insert(ctx);
    }

    pub fn pop_context(&mut self, ctx: InputContextKind) {
        self.active_contexts.remove(&ctx);
    }

    pub fn has_context(&self, ctx: InputContextKind) -> bool {
        self.active_contexts.contains(&ctx)
    }

    /// Highest-priority active context.
    pub fn top_context(&self) -> Option<InputContextKind> {
        self.active_contexts.iter().copied().max()
    }

    /// True when UI, Dialogue, or Pause is active and blocks gameplay movement/attacks.
    pub fn is_gameplay_blocked(&self) -> bool {
        self.active_contexts.iter().any(|c| c.consumes_gameplay())
    }

    /// Updates an action's state for the current frame and optionally buffers presses.
    pub fn set_action(&mut self, name: &str, state: ActionTriggerState, buffer_secs: f32) {
        self.action_states.insert(name.to_string(), state);
        if state == ActionTriggerState::Pressed && buffer_secs > 0.0 {
            self.buffered_actions.insert(
                name.to_string(),
                BufferedAction {
                    remaining_secs: buffer_secs,
                },
            );
        }
    }

    pub fn set_axis_1d(&mut self, name: &str, value: f32) {
        self.axes_1d.insert(name.to_string(), value);
    }

    pub fn set_axis_2d(&mut self, name: &str, value: [f32; 2]) {
        self.axes_2d.insert(name.to_string(), value);
    }

    /// Advances input buffers by `dt` seconds.
    pub fn tick_buffers(&mut self, dt: f32) {
        self.buffered_actions.retain(|_, b| {
            b.remaining_secs -= dt.max(0.0);
            b.remaining_secs > 0.0
        });
    }

    /// Queries an action within a specific context, respecting context priority & consumption.
    pub fn action_state(&self, ctx: InputContextKind, name: &str) -> ActionTriggerState {
        if !self.has_context(ctx) {
            return ActionTriggerState::Idle;
        }
        if matches!(ctx, InputContextKind::Gameplay | InputContextKind::Vehicle)
            && self.is_gameplay_blocked()
        {
            return ActionTriggerState::Idle;
        }
        self.action_states
            .get(name)
            .copied()
            .unwrap_or(ActionTriggerState::Idle)
    }

    pub fn is_pressed(&self, ctx: InputContextKind, name: &str) -> bool {
        self.action_state(ctx, name) == ActionTriggerState::Pressed
    }

    pub fn is_held(&self, ctx: InputContextKind, name: &str) -> bool {
        matches!(
            self.action_state(ctx, name),
            ActionTriggerState::Pressed | ActionTriggerState::Held
        )
    }

    /// Consumes a buffered action if present and allowed by the context.
    pub fn consume_buffered(&mut self, ctx: InputContextKind, name: &str) -> bool {
        if !self.has_context(ctx) {
            return false;
        }
        if matches!(ctx, InputContextKind::Gameplay | InputContextKind::Vehicle)
            && self.is_gameplay_blocked()
        {
            return false;
        }
        self.buffered_actions.remove(name).is_some()
    }

    pub fn axis_2d(&self, ctx: InputContextKind, name: &str) -> [f32; 2] {
        if !self.has_context(ctx) {
            return [0.0, 0.0];
        }
        if matches!(ctx, InputContextKind::Gameplay | InputContextKind::Vehicle)
            && self.is_gameplay_blocked()
        {
            return [0.0, 0.0];
        }
        let raw = self.axes_2d.get(name).copied().unwrap_or([0.0, 0.0]);
        self.axis_settings.apply_2d(raw)
    }

    pub fn axis_1d(&self, ctx: InputContextKind, name: &str) -> f32 {
        if !self.has_context(ctx) {
            return 0.0;
        }
        if matches!(ctx, InputContextKind::Gameplay | InputContextKind::Vehicle)
            && self.is_gameplay_blocked()
        {
            return 0.0;
        }
        let raw = self.axes_1d.get(name).copied().unwrap_or(0.0);
        self.axis_settings.apply_1d(raw, false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ui_and_dialogue_contexts_consume_gameplay_movement_and_attacks() {
        let mut input = DragonInput::new();
        input.set_axis_2d("Move", [1.0, 0.0]);
        input.set_action("Attack", ActionTriggerState::Pressed, 0.15);

        assert!(input.is_pressed(InputContextKind::Gameplay, "Attack"));
        assert!(input.axis_2d(InputContextKind::Gameplay, "Move")[0] > 0.5);

        // Opening inventory (UI) blocks gameplay movement and attacks.
        input.push_context(InputContextKind::Ui);
        assert!(input.is_gameplay_blocked());
        assert!(!input.is_pressed(InputContextKind::Gameplay, "Attack"));
        assert_eq!(input.axis_2d(InputContextKind::Gameplay, "Move"), [0.0, 0.0]);
        assert!(!input.consume_buffered(InputContextKind::Gameplay, "Attack"));

        // Closing UI restores gameplay and buffered press can be consumed.
        input.pop_context(InputContextKind::Ui);
        assert!(!input.is_gameplay_blocked());
        assert!(input.consume_buffered(InputContextKind::Gameplay, "Attack"));
        assert!(!input.consume_buffered(InputContextKind::Gameplay, "Attack"));
    }

    #[test]
    fn axis_deadzone_and_buffer_expiration_behave_deterministically() {
        let mut input = DragonInput::new();
        input.set_axis_2d("Move", [0.05, -0.05]);
        assert_eq!(input.axis_2d(InputContextKind::Gameplay, "Move"), [0.0, 0.0]);

        input.set_action("Jump", ActionTriggerState::Pressed, 0.10);
        input.tick_buffers(0.05);
        assert!(input.consume_buffered(InputContextKind::Gameplay, "Jump"));

        input.set_action("Jump", ActionTriggerState::Pressed, 0.10);
        input.tick_buffers(0.12);
        assert!(!input.consume_buffered(InputContextKind::Gameplay, "Jump"));
    }
}
