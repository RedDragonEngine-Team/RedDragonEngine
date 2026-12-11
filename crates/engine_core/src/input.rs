//! Universal Input Engine, Device Manager, Enhanced Input Actions, Context Stacking,
//! Analog/Haptic/FFB Processing, Rebinding, Accessibility & Synthetic Input (`engine_core::input`).
//!
//! Strictly domain-agnostic (Level 0/1): knows only devices, raw/normalized inputs, semantic actions,
//! triggers, modifiers, contexts, players, buffering, and safety invariants — ZERO gameplay coupling.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

// ============================================================================
// 1. UNIVERSAL DEVICE ABSTRACTION & DEVICE MANAGER (§5-§7, §14, §19-§25)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DeviceKind {
    Keyboard,
    Mouse,
    GamepadXbox,
    GamepadPlayStation,
    GamepadNintendo,
    GamepadGeneric,
    SteeringWheel,
    FlightStickHotas,
    TouchScreen,
    PenTablet,
    XrController,
    SyntheticVirtual,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConnectionState {
    Connected,
    Disconnected,
    Reconnecting,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct DeviceCapabilities {
    pub has_rumble: bool,
    pub has_adaptive_triggers: bool,
    pub has_force_feedback: bool,
    pub has_gyro: bool,
    pub has_touch: bool,
    pub has_battery: bool,
    pub axis_count: u16,
    pub button_count: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InputDeviceInfo {
    pub device_id: u32,
    pub kind: DeviceKind,
    pub name: String,
    pub vendor_id: u16,
    pub product_id: u16,
    pub state: ConnectionState,
    pub capabilities: DeviceCapabilities,
    pub battery_percent: Option<u8>,
    pub assigned_player: Option<u32>,
    pub is_synthetic: bool,
}

/// Physical input control identifier (independent of OS keyboard layout or gameplay meaning).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PhysicalInput {
    Key(String),           // Physical scan/key code e.g. "KeyW", "Space", "Escape"
    MouseButton(u8),       // 0=Left, 1=Right, 2=Middle, 3+=Extra
    MouseAxis(u8),         // 0=DeltaX, 1=DeltaY, 2=WheelY, 3=WheelX
    GamepadButton(String), // "South", "East", "West", "North", "LB", "RB", "Start", "DPadUp"...
    GamepadAxis(String),   // "LeftStickX", "LeftStickY", "RightStickX", "RightStickY", "LT", "RT"
    WheelAxis(String),     // "Steering", "Throttle", "Brake", "Clutch"
    TouchGesture(String),  // "VirtualStickX", "Tap", "Pinch"
}

/// Raw hardware or synthetic input event with monotonic timestamp (microseconds).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RawInputEvent {
    pub device_id: u32,
    pub input: PhysicalInput,
    pub value: f32,
    pub timestamp_us: u64,
    pub is_synthetic: bool,
}

// ============================================================================
// 2. ANALOG MODIFIERS & TRIGGERS (§16, §31-§32)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum InputModifier {
    DeadZoneAxial { inner: f32, outer: f32 },
    DeadZoneScaledRadial { inner: f32, outer: f32 },
    Scale(f32),
    Negate,
    Clamp { min: f32, max: f32 },
    ExponentialCurve { exponent: f32 },
    Sensitivity(f32),
}

/// Applies an ordered pipeline of modifiers to a 1D or 2D value, rejecting NaN/Inf safely (§89).
pub fn apply_input_modifiers(raw: [f32; 2], modifiers: &[InputModifier]) -> [f32; 2] {
    let mut x = if raw[0].is_finite() { raw[0] } else { 0.0 };
    let mut y = if raw[1].is_finite() { raw[1] } else { 0.0 };

    for m in modifiers {
        match *m {
            InputModifier::DeadZoneAxial { inner, outer } => {
                let inner = inner.clamp(0.0, 0.99);
                let outer = outer.clamp(inner + 0.01, 1.0);
                let map_axis = |v: f32| -> f32 {
                    let a = v.abs();
                    if a <= inner {
                        0.0
                    } else {
                        (((a - inner) / (outer - inner)).clamp(0.0, 1.0)) * v.signum()
                    }
                };
                x = map_axis(x);
                y = map_axis(y);
            }
            InputModifier::DeadZoneScaledRadial { inner, outer } => {
                let inner = inner.clamp(0.0, 0.99);
                let outer = outer.clamp(inner + 0.01, 1.0);
                let mag = (x * x + y * y).sqrt();
                if mag <= inner {
                    x = 0.0;
                    y = 0.0;
                } else {
                    let scaled = ((mag - inner) / (outer - inner)).clamp(0.0, 1.0);
                    let factor = scaled / mag;
                    x *= factor;
                    y *= factor;
                }
            }
            InputModifier::Scale(s) | InputModifier::Sensitivity(s) => {
                x *= s;
                y *= s;
            }
            InputModifier::Negate => {
                x = -x;
                y = -y;
            }
            InputModifier::Clamp { min, max } => {
                x = x.clamp(min, max);
                y = y.clamp(min, max);
            }
            InputModifier::ExponentialCurve { exponent } => {
                let exp = exponent.clamp(0.1, 8.0);
                x = x.abs().powf(exp) * x.signum();
                y = y.abs().powf(exp) * y.signum();
            }
        }
    }
    [
        if x.is_finite() { x } else { 0.0 },
        if y.is_finite() { y } else { 0.0 },
    ]
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum InputTrigger {
    Pressed,
    Released,
    Hold { hold_seconds: f32 },
    Tap { max_seconds: f32 },
    DoubleTap { max_gap_seconds: f32 },
    AxisThreshold { threshold: f32 },
    HoldToToggle, // Accessibility conversion (§63)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ActionLifecycleState {
    Idle,
    Started,
    Ongoing,
    Triggered,
    Completed,
    Canceled,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum InputValue {
    Bool(bool),
    Axis1D(f32),
    Axis2D([f32; 2]),
}

impl InputValue {
    pub fn magnitude(self) -> f32 {
        match self {
            Self::Bool(b) => {
                if b {
                    1.0
                } else {
                    0.0
                }
            }
            Self::Axis1D(v) => v.abs(),
            Self::Axis2D([x, y]) => (x * x + y * y).sqrt(),
        }
    }
}

// ============================================================================
// 3. ENHANCED INPUT ACTIONS, MAPPING CONTEXTS & REBINDING (§26-§33, §59-§63)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InputBinding {
    pub action_id: String,
    pub primary: PhysicalInput,
    pub chord_modifier: Option<PhysicalInput>,
    pub trigger: InputTrigger,
    pub modifiers: Vec<InputModifier>,
    pub axis_index: u8, // 0 = X / Scalar, 1 = Y
    pub scale: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InputMappingContext {
    pub id: String,
    pub priority: i32,
    pub blocks_lower_contexts: bool,
    pub consume_matched_inputs: bool,
    pub bindings: Vec<InputBinding>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RebindConflictPolicy {
    RejectDuplicate,
    AllowDuplicate,
    ReplaceExisting,
    SwapBindings,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccessibilitySettings {
    pub convert_hold_to_toggle: bool,
    pub hold_duration_scale: f32,
    pub double_tap_window_scale: f32,
    pub global_dead_zone_boost: f32,
    pub vibration_intensity_scale: f32,
    pub force_feedback_max_torque: f32, // Safety cap 0.0..1.0 (§20)
}

impl Default for AccessibilitySettings {
    fn default() -> Self {
        Self {
            convert_hold_to_toggle: false,
            hold_duration_scale: 1.0,
            double_tap_window_scale: 1.0,
            global_dead_zone_boost: 0.0,
            vibration_intensity_scale: 1.0,
            force_feedback_max_torque: 0.85,
        }
    }
}

// ============================================================================
// 4. HAPTICS & FORCE FEEDBACK SAFETY CONTROLLER (§17, §20)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HapticEffect {
    pub id: String,
    pub device_id: u32,
    pub left_motor: f32,
    pub right_motor: f32,
    pub force_feedback_torque: f32,
    pub remaining_sec: f32,
}

#[derive(Debug, Clone, Default)]
pub struct HapticMixer {
    pub active_effects: Vec<HapticEffect>,
}

impl HapticMixer {
    pub fn play(&mut self, mut effect: HapticEffect, access: &AccessibilitySettings) {
        effect.left_motor = (effect.left_motor * access.vibration_intensity_scale).clamp(0.0, 1.0);
        effect.right_motor =
            (effect.right_motor * access.vibration_intensity_scale).clamp(0.0, 1.0);
        effect.force_feedback_torque = effect.force_feedback_torque.clamp(
            -access.force_feedback_max_torque,
            access.force_feedback_max_torque,
        );
        self.active_effects.push(effect);
    }

    /// Emergency stop for a specific device (e.g. hot-unplug, Alt-Tab, crash safety §20, §89).
    pub fn stop_device(&mut self, device_id: u32) {
        self.active_effects.retain(|e| e.device_id != device_id);
    }

    /// Emergency stop for ALL devices (pause, focus loss, shutdown).
    pub fn stop_all(&mut self) {
        self.active_effects.clear();
    }

    pub fn tick(&mut self, dt: f32) -> HashMap<u32, (f32, f32, f32)> {
        self.active_effects.retain_mut(|e| {
            e.remaining_sec -= dt;
            e.remaining_sec > 0.0
        });
        let mut mixed: HashMap<u32, (f32, f32, f32)> = HashMap::new();
        for e in &self.active_effects {
            let entry = mixed.entry(e.device_id).or_insert((0.0, 0.0, 0.0));
            entry.0 = (entry.0 + e.left_motor).clamp(0.0, 1.0);
            entry.1 = (entry.1 + e.right_motor).clamp(0.0, 1.0);
            entry.2 = (entry.2 + e.force_feedback_torque).clamp(-1.0, 1.0);
        }
        mixed
    }
}

// ============================================================================
// 5. INPUT BUFFER, PLAYER STATE & CENTRALIZED INPUT ROUTER (§30, §34, §64-§71, §80)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BufferedAction {
    pub action_id: String,
    pub player_id: u32,
    pub remaining_sec: f32,
}

#[derive(Debug, Clone, Default)]
pub struct ActionRuntimeState {
    pub state: ActionLifecycleState,
    pub value: [f32; 2],
    pub hold_elapsed: f32,
    pub last_tap_time_sec: f32,
    pub toggled_on: bool,
    pub source_device_id: Option<u32>,
}

impl Default for ActionLifecycleState {
    fn default() -> Self {
        Self::Idle
    }
}

#[derive(Debug, Clone, Default)]
pub struct PlayerInputState {
    pub player_id: u32,
    pub assigned_devices: HashSet<u32>,
    pub active_contexts: Vec<InputMappingContext>,
    pub actions: HashMap<String, ActionRuntimeState>,
    pub active_device_kind: Option<DeviceKind>,
    pub last_device_switch_sec: f32,
    pub accessibility: AccessibilitySettings,
}

/// Centralized multi-player Enhanced Input Router with buffering, recording/replay & focus-loss safety.
#[derive(Debug, Default)]
pub struct InputRouter {
    pub devices: BTreeMap<u32, InputDeviceInfo>,
    pub players: BTreeMap<u32, PlayerInputState>,
    /// Current physical control state: `(device_id, PhysicalInput) -> f32`.
    pub physical_state: HashMap<(u32, PhysicalInput), f32>,
    /// Press edge latch so ultra-fast taps between frames (e.g. 8000Hz) are NEVER dropped (§69, §85).
    pub latched_presses: HashSet<(u32, PhysicalInput)>,
    pub buffered_actions: Vec<BufferedAction>,
    pub haptics: HapticMixer,
    pub recording: bool,
    pub recorded_events: Vec<RawInputEvent>,
    pub sim_time_sec: f32,
    pub total_events_processed: u64,
    pub device_switch_hysteresis_sec: f32,
}

impl InputRouter {
    pub fn new() -> Self {
        let mut router = Self {
            device_switch_hysteresis_sec: 0.25,
            ..Default::default()
        };
        router.ensure_player(0);
        router
    }

    pub fn ensure_player(&mut self, player_id: u32) -> &mut PlayerInputState {
        self.players
            .entry(player_id)
            .or_insert_with(|| PlayerInputState {
                player_id,
                ..Default::default()
            })
    }

    pub fn register_device(&mut self, mut info: InputDeviceInfo) {
        let dev_id = info.device_id;
        if let Some(pid) = info.assigned_player {
            self.ensure_player(pid).assigned_devices.insert(dev_id);
        }
        info.state = ConnectionState::Connected;
        self.devices.insert(dev_id, info);
    }

    /// Hot-unplug safety: clears ALL physical states & stops ALL haptics/FFB on the disconnected device (§6, §20, §89).
    pub fn disconnect_device(&mut self, device_id: u32) {
        if let Some(dev) = self.devices.get_mut(&device_id) {
            dev.state = ConnectionState::Disconnected;
        }
        self.physical_state.retain(|(d, _), _| *d != device_id);
        self.latched_presses.retain(|(d, _)| *d != device_id);
        self.haptics.stop_device(device_id);
    }

    /// Alt-Tab / Window Focus-Loss safety: zeroes all held keys/buttons & stops vibration to prevent stuck inputs (§76, §89).
    pub fn on_window_focus_lost(&mut self) {
        self.physical_state.clear();
        self.latched_presses.clear();
        self.haptics.stop_all();
        for p in self.players.values_mut() {
            for act in p.actions.values_mut() {
                if act.state == ActionLifecycleState::Ongoing
                    || act.state == ActionLifecycleState::Started
                {
                    act.state = ActionLifecycleState::Canceled;
                }
                act.value = [0.0, 0.0];
                act.hold_elapsed = 0.0;
            }
        }
    }

    pub fn push_context(&mut self, player_id: u32, ctx: InputMappingContext) {
        let p = self.ensure_player(player_id);
        p.active_contexts.retain(|c| c.id != ctx.id);
        p.active_contexts.push(ctx);
        p.active_contexts
            .sort_by(|a, b| b.priority.cmp(&a.priority));
    }

    pub fn pop_context(&mut self, player_id: u32, context_id: &str) -> bool {
        let Some(p) = self.players.get_mut(&player_id) else {
            return false;
        };
        let before = p.active_contexts.len();
        p.active_contexts.retain(|c| c.id != context_id);
        p.active_contexts.len() < before
    }

    /// Rebinds an action inside a specific context with explicit conflict policy (§59-§61).
    pub fn rebind_action(
        &mut self,
        player_id: u32,
        context_id: &str,
        action_id: &str,
        new_input: PhysicalInput,
        policy: RebindConflictPolicy,
    ) -> Result<(), String> {
        let p = self
            .players
            .get_mut(&player_id)
            .ok_or_else(|| format!("Unknown player {}", player_id))?;
        let ctx = p
            .active_contexts
            .iter_mut()
            .find(|c| c.id == context_id)
            .ok_or_else(|| {
                format!(
                    "Context '{}' not active for player {}",
                    context_id, player_id
                )
            })?;

        let target_idx = ctx
            .bindings
            .iter()
            .position(|b| b.action_id == action_id)
            .ok_or_else(|| {
                format!(
                    "Action '{}' not found in context '{}'",
                    action_id, context_id
                )
            })?;

        let conflict_idx = ctx
            .bindings
            .iter()
            .position(|b| b.action_id != action_id && b.primary == new_input);

        if let Some(c_idx) = conflict_idx {
            match policy {
                RebindConflictPolicy::RejectDuplicate => {
                    return Err(format!(
                        "Input {:?} is already bound to '{}' in context '{}'",
                        new_input, ctx.bindings[c_idx].action_id, context_id
                    ));
                }
                RebindConflictPolicy::AllowDuplicate => {
                    ctx.bindings[target_idx].primary = new_input;
                }
                RebindConflictPolicy::ReplaceExisting => {
                    ctx.bindings[target_idx].primary = new_input;
                    ctx.bindings.remove(c_idx);
                }
                RebindConflictPolicy::SwapBindings => {
                    let old_primary = ctx.bindings[target_idx].primary.clone();
                    ctx.bindings[target_idx].primary = new_input;
                    ctx.bindings[c_idx].primary = old_primary;
                }
            }
        } else {
            ctx.bindings[target_idx].primary = new_input;
        }
        Ok(())
    }

    /// Ingests a raw hardware or synthetic event (O(1), safe against NaN, latches short taps).
    pub fn push_raw_event(&mut self, ev: RawInputEvent) {
        self.total_events_processed += 1;
        if self.recording {
            self.recorded_events.push(ev.clone());
        }
        let val = if ev.value.is_finite() { ev.value } else { 0.0 };
        let key = (ev.device_id, ev.input.clone());
        let prev = self.physical_state.get(&key).copied().unwrap_or(0.0);
        if prev <= 0.1 && val > 0.5 {
            self.latched_presses.insert(key.clone());
        }
        self.physical_state.insert(key, val);

        // Adaptive active-device detection with hysteresis & noise threshold (§48)
        if val.abs() > 0.25 {
            if let Some(dev) = self.devices.get(&ev.device_id) {
                if let Some(pid) = dev.assigned_player {
                    let kind = dev.kind;
                    let now = self.sim_time_sec;
                    let hyst = self.device_switch_hysteresis_sec;
                    if let Some(p) = self.players.get_mut(&pid) {
                        let changed = p.active_device_kind != Some(kind);
                        if changed
                            && (p.active_device_kind.is_none()
                                || now - p.last_device_switch_sec >= hyst)
                        {
                            p.active_device_kind = Some(kind);
                            p.last_device_switch_sec = now;
                        }
                    }
                }
            }
        }
    }

    /// Buffers an action for `window_sec` so early presses are consumed when gameplay becomes ready (§68).
    pub fn buffer_action(&mut self, player_id: u32, action_id: impl Into<String>, window_sec: f32) {
        let aid = action_id.into();
        self.buffered_actions
            .retain(|b| !(b.player_id == player_id && b.action_id == aid));
        self.buffered_actions.push(BufferedAction {
            action_id: aid,
            player_id,
            remaining_sec: window_sec.max(0.01),
        });
    }

    pub fn consume_buffered_action(&mut self, player_id: u32, action_id: &str) -> bool {
        if let Some(pos) = self
            .buffered_actions
            .iter()
            .position(|b| b.player_id == player_id && b.action_id == action_id)
        {
            self.buffered_actions.remove(pos);
            true
        } else {
            false
        }
    }

    /// Evaluates all players' Mapping Context Stacks, Triggers, Modifiers & Haptics for this tick.
    pub fn tick(&mut self, dt: f32) {
        self.sim_time_sec += dt;
        self.buffered_actions.retain_mut(|b| {
            b.remaining_sec -= dt;
            b.remaining_sec > 0.0
        });
        let _ = self.haptics.tick(dt);

        let player_ids: Vec<u32> = self.players.keys().copied().collect();
        for pid in player_ids {
            let assigned: Vec<u32> = self.players[&pid]
                .assigned_devices
                .iter()
                .copied()
                .collect();
            let contexts = self.players[&pid].active_contexts.clone();
            let access = self.players[&pid].accessibility.clone();

            let mut consumed_inputs: HashSet<PhysicalInput> = HashSet::new();
            let mut action_accum: HashMap<String, ([f32; 2], bool, Option<u32>, InputTrigger)> =
                HashMap::new();

            for ctx in &contexts {
                for b in &ctx.bindings {
                    if consumed_inputs.contains(&b.primary) {
                        continue;
                    }
                    // Check chord modifier if specified
                    let chord_ok = match &b.chord_modifier {
                        None => true,
                        Some(cm) => assigned.iter().any(|&d| {
                            self.physical_state
                                .get(&(d, cm.clone()))
                                .copied()
                                .unwrap_or(0.0)
                                > 0.5
                        }),
                    };
                    if !chord_ok {
                        continue;
                    }

                    // Pick highest-magnitude active value across player's assigned devices
                    let mut best_val = 0.0f32;
                    let mut best_dev = None;
                    let mut was_latched = false;
                    for &dev_id in &assigned {
                        let k = (dev_id, b.primary.clone());
                        let v = self.physical_state.get(&k).copied().unwrap_or(0.0);
                        if self.latched_presses.contains(&k) {
                            was_latched = true;
                            best_val = 1.0;
                            best_dev = Some(dev_id);
                        } else if v.abs() > best_val.abs() {
                            best_val = v;
                            best_dev = Some(dev_id);
                        }
                    }

                    let mut raw_vec = [0.0f32, 0.0f32];
                    raw_vec[(b.axis_index.min(1)) as usize] = best_val * b.scale;
                    let modded = apply_input_modifiers(raw_vec, &b.modifiers);

                    let entry = action_accum.entry(b.action_id.clone()).or_insert((
                        [0.0, 0.0],
                        false,
                        None,
                        b.trigger,
                    ));
                    entry.0[0] = (entry.0[0] + modded[0]).clamp(-1.0, 1.0);
                    entry.0[1] = (entry.0[1] + modded[1]).clamp(-1.0, 1.0);
                    entry.1 |= was_latched;
                    if best_dev.is_some() {
                        entry.2 = best_dev;
                    }

                    if ctx.consume_matched_inputs && (best_val.abs() > 0.05 || was_latched) {
                        consumed_inputs.insert(b.primary.clone());
                    }
                }
                if ctx.blocks_lower_contexts {
                    break;
                }
            }

            let now = self.sim_time_sec;
            let p = self.players.get_mut(&pid).unwrap();
            // Reset actions not present in active contexts (prevents leakage across context switches §36)
            for (aid, st) in p.actions.iter_mut() {
                if !action_accum.contains_key(aid) {
                    st.value = [0.0, 0.0];
                    st.state = ActionLifecycleState::Idle;
                    st.hold_elapsed = 0.0;
                }
            }

            for (aid, (val, latched, dev_id, trigger)) in action_accum {
                let st = p.actions.entry(aid).or_default();
                let mag = (val[0] * val[0] + val[1] * val[1]).sqrt();
                let active_now = mag > 0.05 || latched;
                let was_active = st.value[0].abs() > 0.05 || st.value[1].abs() > 0.05;
                st.value = val;
                st.source_device_id = dev_id;

                let eff_trigger = if access.convert_hold_to_toggle
                    && matches!(trigger, InputTrigger::Hold { .. })
                {
                    InputTrigger::HoldToToggle
                } else {
                    trigger
                };

                match eff_trigger {
                    InputTrigger::Pressed => {
                        st.state = if latched || (active_now && !was_active) {
                            ActionLifecycleState::Triggered
                        } else if active_now {
                            ActionLifecycleState::Ongoing
                        } else {
                            ActionLifecycleState::Idle
                        };
                    }
                    InputTrigger::Released => {
                        st.state = if !active_now && was_active {
                            ActionLifecycleState::Triggered
                        } else {
                            ActionLifecycleState::Idle
                        };
                    }
                    InputTrigger::Hold { hold_seconds } => {
                        let req = hold_seconds * access.hold_duration_scale;
                        if active_now {
                            st.hold_elapsed += dt;
                            st.state = if st.hold_elapsed >= req {
                                ActionLifecycleState::Triggered
                            } else {
                                ActionLifecycleState::Ongoing
                            };
                        } else {
                            st.state = if st.hold_elapsed > 0.0 && st.hold_elapsed < req {
                                ActionLifecycleState::Canceled
                            } else {
                                ActionLifecycleState::Idle
                            };
                            st.hold_elapsed = 0.0;
                        }
                    }
                    InputTrigger::Tap { max_seconds } => {
                        if active_now {
                            st.hold_elapsed += dt;
                            st.state = ActionLifecycleState::Ongoing;
                        } else if was_active && st.hold_elapsed <= max_seconds {
                            st.state = ActionLifecycleState::Triggered;
                            st.hold_elapsed = 0.0;
                        } else {
                            st.state = ActionLifecycleState::Idle;
                            st.hold_elapsed = 0.0;
                        }
                    }
                    InputTrigger::DoubleTap { max_gap_seconds } => {
                        let win = max_gap_seconds * access.double_tap_window_scale;
                        if latched || (active_now && !was_active) {
                            if now - st.last_tap_time_sec <= win && st.last_tap_time_sec > 0.0 {
                                st.state = ActionLifecycleState::Triggered;
                                st.last_tap_time_sec = 0.0;
                            } else {
                                st.last_tap_time_sec = now;
                                st.state = ActionLifecycleState::Started;
                            }
                        } else {
                            st.state = ActionLifecycleState::Idle;
                        }
                    }
                    InputTrigger::AxisThreshold { threshold } => {
                        st.state = if mag >= threshold {
                            ActionLifecycleState::Triggered
                        } else {
                            ActionLifecycleState::Idle
                        };
                    }
                    InputTrigger::HoldToToggle => {
                        if latched || (active_now && !was_active) {
                            st.toggled_on = !st.toggled_on;
                        }
                        st.state = if st.toggled_on {
                            ActionLifecycleState::Triggered
                        } else {
                            ActionLifecycleState::Idle
                        };
                    }
                }
            }
        }
        self.latched_presses.clear();
    }

    pub fn action_state(&self, player_id: u32, action_id: &str) -> ActionLifecycleState {
        self.players
            .get(&player_id)
            .and_then(|p| p.actions.get(action_id))
            .map(|a| a.state)
            .unwrap_or(ActionLifecycleState::Idle)
    }

    pub fn action_value(&self, player_id: u32, action_id: &str) -> [f32; 2] {
        self.players
            .get(&player_id)
            .and_then(|p| p.actions.get(action_id))
            .map(|a| a.value)
            .unwrap_or([0.0, 0.0])
    }
}
