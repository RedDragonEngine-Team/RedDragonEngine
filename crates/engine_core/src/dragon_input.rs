//! Mandato 49 (WS04) & Mandato 50 (WS01, WS11, WS18, WS75) — `DragonInput`: Canonical unified input authority.
//!
//! Converges keyboard, mouse, gamepad, touch, editor, gameplay, vehicle, UI, dialogue,
//! pause, and debug input behind a single priority-context stack with explicit
//! UI pointer/keyboard consumption, action buffering, `EnhancedInputSubsystem` bridge,
//! user rebinding awareness, and dynamic device-adaptive prompt badges.

use crate::enhanced_input::{
    EnhancedInputSubsystem, InputActionValue, InputKey, InputRebindingProfile, TriggerEvent,
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// Active hardware input device for dynamic UI & interaction prompt rendering (WS18, WS28, WS75).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ActiveInputDevice {
    #[default]
    KeyboardMouse,
    Gamepad,
    Touch,
}

/// Dynamic device-aware input prompt badge resolved from live `EnhancedInputSubsystem` mappings
/// and user `InputRebindingProfile` overrides (never hardcoded into textures).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionPromptBadge {
    pub action_name: String,
    pub device: ActiveInputDevice,
    pub primary_glyph: String,
    pub chord_glyph: Option<String>,
}

impl ActionPromptBadge {
    pub fn formatted(&self) -> String {
        if let Some(ref chord) = self.chord_glyph {
            format!("{} + {}", chord, self.primary_glyph)
        } else {
            self.primary_glyph.clone()
        }
    }
}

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

    pub fn apply_3d(&self, raw: [f32; 3]) -> [f32; 3] {
        [
            self.apply_1d(raw[0], self.invert_x),
            self.apply_1d(raw[1], self.invert_y),
            self.apply_1d(raw[2], false),
        ]
    }
}

/// Buffered action entry (e.g. jump buffering / attack input buffering).
#[derive(Debug, Clone, Copy)]
struct BufferedAction {
    remaining_secs: f32,
}

/// Canonical `DragonInput` service shared across Dragon Editor, Play In Editor, and Standalone.
#[derive(Debug, Clone, Default)]
pub struct DragonInput {
    active_contexts: HashSet<InputContextKind>,
    action_states: HashMap<String, ActionTriggerState>,
    prev_held_actions: HashSet<String>,
    axes_3d: HashMap<String, [f32; 3]>,
    axes_2d: HashMap<String, [f32; 2]>,
    axes_1d: HashMap<String, f32>,
    buffered_actions: HashMap<String, BufferedAction>,
    pub axis_settings: AxisSettings,
    pub active_device: ActiveInputDevice,
    pub gamepad_connected: bool,
    pub rumble_strength: [f32; 2],
    /// Set by `DragonUiRuntime` when pointer hits/captures an interactive or modal UI widget,
    /// preventing accidental 3D world clicks/attacks (`WS11`).
    pub pointer_consumed_by_ui: bool,
    /// Set by `DragonUiRuntime` when a `TextInput` or focus-trapped UI widget consumes keyboard keys.
    pub keyboard_consumed_by_ui: bool,
    /// Optional widget UUID (`as_u128`) holding active pointer capture during drag/slider operations.
    pub pointer_capture_widget: Option<u128>,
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

    pub fn set_context_active(&mut self, ctx: InputContextKind, active: bool) {
        if active {
            self.active_contexts.insert(ctx);
        } else {
            self.active_contexts.remove(&ctx);
        }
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

    /// Clears transient per-frame press/release states and UI consumption flags at start of frame.
    pub fn begin_frame(&mut self) {
        self.pointer_consumed_by_ui = false;
        self.keyboard_consumed_by_ui = false;
        for state in self.action_states.values_mut() {
            if *state == ActionTriggerState::Released {
                *state = ActionTriggerState::Idle;
            }
        }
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

    /// Edge-aware digital button feeder: automatically derives `Pressed -> Held -> Released -> Idle`.
    pub fn feed_digital_action(&mut self, name: &str, is_down: bool, buffer_secs: f32) {
        let was_down = self.prev_held_actions.contains(name);
        let state = match (was_down, is_down) {
            (false, true) => {
                self.prev_held_actions.insert(name.to_string());
                ActionTriggerState::Pressed
            }
            (true, true) => ActionTriggerState::Held,
            (true, false) => {
                self.prev_held_actions.remove(name);
                ActionTriggerState::Released
            }
            (false, false) => ActionTriggerState::Idle,
        };
        self.set_action(name, state, buffer_secs);
    }

    pub fn set_axis_1d(&mut self, name: &str, value: f32) {
        self.axes_1d.insert(name.to_string(), value);
    }

    pub fn set_axis_2d(&mut self, name: &str, value: [f32; 2]) {
        self.axes_2d.insert(name.to_string(), value);
    }

    pub fn set_axis_3d(&mut self, name: &str, value: [f32; 3]) {
        self.axes_3d.insert(name.to_string(), value);
    }

    /// Advances input buffers by `dt` seconds.
    pub fn tick_buffers(&mut self, dt: f32) {
        self.buffered_actions.retain(|_, b| {
            b.remaining_secs -= dt.max(0.0);
            b.remaining_secs > 0.0
        });
    }

    /// Synchronizes evaluated `EnhancedInputSubsystem` states (including user rebindings,
    /// modifiers, chords, and multi-device mappings) into `DragonInput` as canonical authority.
    pub fn sync_from_enhanced_input(
        &mut self,
        enhanced: &EnhancedInputSubsystem,
        default_buffer_secs: f32,
    ) {
        if let Some(ref key) = enhanced.last_pressed_key {
            self.active_device = if is_gamepad_key(key) {
                self.gamepad_connected = true;
                ActiveInputDevice::Gamepad
            } else {
                ActiveInputDevice::KeyboardMouse
            };
        }

        for (action_name, inst) in &enhanced.action_states {
            let canonical = strip_ia_prefix(action_name);
            match inst.value {
                InputActionValue::Bool(_) => {
                    let was_down = self.prev_held_actions.contains(canonical);
                    let is_active = matches!(
                        inst.event,
                        TriggerEvent::Started | TriggerEvent::Ongoing | TriggerEvent::Triggered
                    ) || inst.is_triggered;
                    let trigger_state = match (was_down, is_active, inst.event) {
                        (_, _, TriggerEvent::Completed | TriggerEvent::Canceled) => {
                            self.prev_held_actions.remove(canonical);
                            ActionTriggerState::Released
                        }
                        (false, true, _) => {
                            self.prev_held_actions.insert(canonical.to_string());
                            ActionTriggerState::Pressed
                        }
                        (true, true, _) => ActionTriggerState::Held,
                        (true, false, _) => {
                            self.prev_held_actions.remove(canonical);
                            ActionTriggerState::Released
                        }
                        (false, false, _) => ActionTriggerState::Idle,
                    };
                    self.set_action(action_name, trigger_state, default_buffer_secs);
                    if canonical != action_name {
                        self.set_action(canonical, trigger_state, default_buffer_secs);
                    }
                    // Map standard UE5 starter aliases cleanly
                    if canonical == "Fire" {
                        self.set_action("Attack", trigger_state, default_buffer_secs);
                    } else if canonical == "Aim" {
                        self.set_action("HeavyAttack", trigger_state, default_buffer_secs);
                    }
                }
                InputActionValue::Axis1D(v) => {
                    self.set_axis_1d(action_name, v);
                    if canonical != action_name {
                        self.set_axis_1d(canonical, v);
                    }
                }
                InputActionValue::Axis2D(v) => {
                    let arr = [v.x, v.y];
                    self.set_axis_2d(action_name, arr);
                    if canonical != action_name {
                        self.set_axis_2d(canonical, arr);
                    }
                }
                InputActionValue::Axis3D(v) => {
                    let arr = [v.x, v.y, v.z];
                    self.set_axis_3d(action_name, arr);
                    if canonical != action_name {
                        self.set_axis_3d(canonical, arr);
                    }
                }
            }
        }
    }

    /// Resolves a dynamic, device-aware prompt badge for `action_name` from live
    /// `EnhancedInputSubsystem` contexts and user rebindings (`WS75`).
    pub fn resolve_action_prompt(
        &self,
        enhanced: &EnhancedInputSubsystem,
        action_name: &str,
    ) -> ActionPromptBadge {
        let want_gamepad = self.active_device == ActiveInputDevice::Gamepad;
        let ia_prefixed = format!("IA_{}", action_name);

        for (ctx_name, _) in &enhanced.active_contexts {
            if let Some(imc) = enhanced.contexts.get(ctx_name) {
                for (idx, mapping) in imc.mappings.iter().enumerate() {
                    if mapping.action_name == action_name || mapping.action_name == ia_prefixed {
                        let slot =
                            InputRebindingProfile::make_slot_key(ctx_name, &mapping.action_name, idx);
                        let effective_key = enhanced
                            .rebindings
                            .key_overrides
                            .get(&slot)
                            .unwrap_or(&mapping.key);
                        if is_gamepad_key(effective_key) == want_gamepad {
                            return ActionPromptBadge {
                                action_name: action_name.to_string(),
                                device: self.active_device,
                                primary_glyph: short_key_glyph(effective_key),
                                chord_glyph: None,
                            };
                        }
                    }
                }
            }
        }

        // Sensible device-aware fallback glyph when an action uses default standard bindings
        let fallback = default_device_glyph(action_name, self.active_device);
        ActionPromptBadge {
            action_name: action_name.to_string(),
            device: self.active_device,
            primary_glyph: fallback.0.to_string(),
            chord_glyph: fallback.1.map(|s| s.to_string()),
        }
    }

    fn is_pointer_combat_action(name: &str) -> bool {
        matches!(
            name,
            "Attack" | "HeavyAttack" | "Fire" | "IA_Fire" | "Aim" | "IA_Aim" | "PrimaryClick3D"
        )
    }

    /// Queries an action within a specific context, respecting context priority, modal blocking,
    /// and UI pointer/keyboard consumption (`WS11`).
    pub fn action_state(&self, ctx: InputContextKind, name: &str) -> ActionTriggerState {
        if !self.has_context(ctx) {
            return ActionTriggerState::Idle;
        }
        if matches!(ctx, InputContextKind::Gameplay | InputContextKind::Vehicle) {
            if self.is_gameplay_blocked() || self.keyboard_consumed_by_ui {
                return ActionTriggerState::Idle;
            }
            if self.pointer_consumed_by_ui && Self::is_pointer_combat_action(name) {
                return ActionTriggerState::Idle;
            }
        }
        self.action_states
            .get(name)
            .copied()
            .unwrap_or(ActionTriggerState::Idle)
    }

    pub fn is_pressed(&self, ctx: InputContextKind, name: &str) -> bool {
        self.action_state(ctx, name) == ActionTriggerState::Pressed
    }

    pub fn is_released(&self, ctx: InputContextKind, name: &str) -> bool {
        self.action_state(ctx, name) == ActionTriggerState::Released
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
        if matches!(ctx, InputContextKind::Gameplay | InputContextKind::Vehicle) {
            if self.is_gameplay_blocked() || self.keyboard_consumed_by_ui {
                return false;
            }
            if self.pointer_consumed_by_ui && Self::is_pointer_combat_action(name) {
                return false;
            }
        }
        self.buffered_actions.remove(name).is_some()
    }

    pub fn axis_2d(&self, ctx: InputContextKind, name: &str) -> [f32; 2] {
        if !self.has_context(ctx) {
            return [0.0, 0.0];
        }
        if matches!(ctx, InputContextKind::Gameplay | InputContextKind::Vehicle)
            && (self.is_gameplay_blocked() || self.keyboard_consumed_by_ui)
        {
            return [0.0, 0.0];
        }
        let raw = self.axes_2d.get(name).copied().unwrap_or([0.0, 0.0]);
        self.axis_settings.apply_2d(raw)
    }

    pub fn axis_3d(&self, ctx: InputContextKind, name: &str) -> [f32; 3] {
        if !self.has_context(ctx) {
            return [0.0, 0.0, 0.0];
        }
        if matches!(ctx, InputContextKind::Gameplay | InputContextKind::Vehicle)
            && (self.is_gameplay_blocked() || self.keyboard_consumed_by_ui)
        {
            return [0.0, 0.0, 0.0];
        }
        let raw = self.axes_3d.get(name).copied().unwrap_or([0.0, 0.0, 0.0]);
        self.axis_settings.apply_3d(raw)
    }

    pub fn axis_1d(&self, ctx: InputContextKind, name: &str) -> f32 {
        if !self.has_context(ctx) {
            return 0.0;
        }
        if matches!(ctx, InputContextKind::Gameplay | InputContextKind::Vehicle)
            && (self.is_gameplay_blocked() || self.keyboard_consumed_by_ui)
        {
            return 0.0;
        }
        let raw = self.axes_1d.get(name).copied().unwrap_or(0.0);
        self.axis_settings.apply_1d(raw, false)
    }
}

fn strip_ia_prefix(name: &str) -> &str {
    name.strip_prefix("IA_").unwrap_or(name)
}

pub fn is_gamepad_key(key: &InputKey) -> bool {
    matches!(
        key,
        InputKey::GamepadA
            | InputKey::GamepadB
            | InputKey::GamepadX
            | InputKey::GamepadY
            | InputKey::GamepadLB
            | InputKey::GamepadRB
            | InputKey::GamepadLT
            | InputKey::GamepadRT
            | InputKey::GamepadStart
            | InputKey::GamepadBack
            | InputKey::GamepadLStickBtn
            | InputKey::GamepadRStickBtn
            | InputKey::GamepadDPadUp
            | InputKey::GamepadDPadDown
            | InputKey::GamepadDPadLeft
            | InputKey::GamepadDPadRight
            | InputKey::GamepadLeftStickX
            | InputKey::GamepadLeftStickY
            | InputKey::GamepadLeftStick2D
            | InputKey::GamepadRightStickX
            | InputKey::GamepadRightStickY
            | InputKey::GamepadRightStick2D
    )
}

pub fn short_key_glyph(key: &InputKey) -> String {
    match key {
        InputKey::MouseLeft => "LMB".into(),
        InputKey::MouseRight => "RMB".into(),
        InputKey::MouseMiddle => "MMB".into(),
        InputKey::Space => "SPACE".into(),
        InputKey::ShiftLeft | InputKey::ShiftRight => "SHIFT".into(),
        InputKey::ControlLeft | InputKey::ControlRight => "CTRL".into(),
        InputKey::AltLeft | InputKey::AltRight => "ALT".into(),
        InputKey::Escape => "ESC".into(),
        InputKey::Enter => "ENTER".into(),
        InputKey::Tab => "TAB".into(),
        InputKey::GamepadA => "A".into(),
        InputKey::GamepadB => "B".into(),
        InputKey::GamepadX => "X".into(),
        InputKey::GamepadY => "Y".into(),
        InputKey::GamepadLB => "LB".into(),
        InputKey::GamepadRB => "RB".into(),
        InputKey::GamepadLT => "LT".into(),
        InputKey::GamepadRT => "RT".into(),
        InputKey::GamepadStart => "START".into(),
        InputKey::GamepadBack => "VIEW".into(),
        InputKey::GamepadDPadUp => "D-UP".into(),
        InputKey::GamepadDPadDown => "D-DOWN".into(),
        InputKey::GamepadDPadLeft => "D-LEFT".into(),
        InputKey::GamepadDPadRight => "D-RIGHT".into(),
        other => {
            let raw = other.display_name();
            raw.strip_prefix("Key")
                .or_else(|| raw.strip_prefix("Digit"))
                .unwrap_or(&raw)
                .to_string()
        }
    }
}

fn default_device_glyph(
    action_name: &str,
    device: ActiveInputDevice,
) -> (&'static str, Option<&'static str>) {
    match (action_name, device) {
        ("Attack" | "LightAttack", ActiveInputDevice::Gamepad) => ("X", None),
        ("Attack" | "LightAttack", _) => ("LMB", None),
        ("HeavyAttack" | "Combo", ActiveInputDevice::Gamepad) => ("Y", None),
        ("HeavyAttack" | "Combo", _) => ("RMB", None),
        ("Dodge", ActiveInputDevice::Gamepad) => ("B", None),
        ("Dodge", _) => ("SHIFT", None),
        ("Jump", ActiveInputDevice::Gamepad) => ("A", None),
        ("Jump", _) => ("SPACE", None),
        ("Interact" | "Talk", ActiveInputDevice::Gamepad) => ("A", None),
        ("Interact" | "Talk", _) => ("E", None),
        ("Examine" | "SecondaryInteract", ActiveInputDevice::Gamepad) => ("X", None),
        ("Examine" | "SecondaryInteract", _) => ("F", None),
        ("EnterVehicle", ActiveInputDevice::Gamepad) => ("Y", None),
        ("EnterVehicle", _) => ("G", None),
        ("LockOn", ActiveInputDevice::Gamepad) => ("LB", None),
        ("LockOn", _) => ("TAB", None),
        ("SwitchTarget", ActiveInputDevice::Gamepad) => ("RB", None),
        ("SwitchTarget", _) => ("Q / E", None),
        ("Ability1", ActiveInputDevice::Gamepad) => ("X", Some("LT")),
        ("Ability1", _) => ("1", None),
        ("Ability2", ActiveInputDevice::Gamepad) => ("Y", Some("LT")),
        ("Ability2", _) => ("2", None),
        ("Ability3", ActiveInputDevice::Gamepad) => ("B", Some("LT")),
        ("Ability3", _) => ("3", None),
        ("Ability4" | "Ultimate", ActiveInputDevice::Gamepad) => ("RB", Some("LB")),
        ("Ability4" | "Ultimate", _) => ("4", None),
        ("Inventory", ActiveInputDevice::Gamepad) => ("D-UP", None),
        ("Inventory", _) => ("I", None),
        ("QuestJournal", ActiveInputDevice::Gamepad) => ("D-RIGHT", None),
        ("QuestJournal", _) => ("J", None),
        ("Map", ActiveInputDevice::Gamepad) => ("VIEW", None),
        ("Map", _) => ("M", None),
        ("Pause", ActiveInputDevice::Gamepad) => ("START", None),
        ("Pause", _) => ("ESC", None),
        (_, ActiveInputDevice::Gamepad) => ("A", None),
        (_, _) => ("E", None),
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
    fn pointer_consumed_by_ui_prevents_accidental_3d_combat_click() {
        let mut input = DragonInput::new();
        input.set_action("Attack", ActionTriggerState::Pressed, 0.12);
        input.pointer_consumed_by_ui = true;
        assert!(!input.is_pressed(InputContextKind::Gameplay, "Attack"));
        assert!(!input.consume_buffered(InputContextKind::Gameplay, "Attack"));
        input.begin_frame();
        assert!(!input.pointer_consumed_by_ui);
    }

    #[test]
    fn enhanced_input_bridge_and_dynamic_device_prompts_respect_rebindings() {
        let mut enhanced = EnhancedInputSubsystem::with_ue5_defaults();
        let mut input = DragonInput::new();

        let kb_prompt = input.resolve_action_prompt(&enhanced, "Interact");
        assert_eq!(kb_prompt.primary_glyph, "E");

        // Switch active device to Gamepad -> prompt dynamically switches to X
        enhanced.last_pressed_key = Some(InputKey::GamepadX);
        input.sync_from_enhanced_input(&enhanced, 0.1);
        assert_eq!(input.active_device, ActiveInputDevice::Gamepad);
        let gp_prompt = input.resolve_action_prompt(&enhanced, "Interact");
        assert_eq!(gp_prompt.primary_glyph, "X");

        // User rebinds Keyboard Interact to F -> Keyboard prompt dynamically switches to F
        enhanced.last_pressed_key = Some(InputKey::KeyF);
        let imc = enhanced.contexts.get("IMC_BaseGameplay").unwrap();
        let idx = imc
            .mappings
            .iter()
            .position(|m| m.action_name == "IA_Interact" && m.key == InputKey::KeyE)
            .unwrap();
        let slot = InputRebindingProfile::make_slot_key("IMC_BaseGameplay", "IA_Interact", idx);
        enhanced.rebindings.key_overrides.insert(slot, InputKey::KeyF);
        input.sync_from_enhanced_input(&enhanced, 0.1);
        assert_eq!(input.resolve_action_prompt(&enhanced, "Interact").primary_glyph, "F");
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
