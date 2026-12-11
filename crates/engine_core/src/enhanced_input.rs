//! Unreal Engine 5–Inspired **Enhanced Input System** (`enhanced_input.rs`).
//!
//! Full deterministic pipeline:
//! `Raw Device Input (Keyboard / Mouse / Gamepad / Virtual)`
//!   → `Priority-Sorted InputMappingContexts` (with `consume_input` key consumption)
//!   → `Mapping-Level InputModifiers` (`DeadZone`, `Negate`, `SwizzleAxis`, `Scalar`, `ResponseCurve`, `FovScaling`, `ToWorldSpace`, `Custom`)
//!   → `Action Value Accumulation & Action-Level InputModifiers`
//!   → `InputTriggers` (`Down`, `Pressed`, `Released`, `Hold`, `HoldAndRelease`, `Tap`, `Pulse`, `ChordAction`, `Combo`, `Custom`)
//!   → `ActionInstanceState` (`None | Started | Ongoing | Triggered | Completed | Canceled`, typed `InputActionValue`, `elapsed_seconds`, `triggered_seconds`).

use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

// ─── 1. Typed Values (`InputValueType` & `InputActionValue`) ───

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum InputValueType {
    Bool,
    Axis1D,
    Axis2D,
    Axis3D,
}

impl InputValueType {
    pub fn display_name(self) -> &'static str {
        match self {
            Self::Bool => "Digital (Bool)",
            Self::Axis1D => "Axis1D (Float)",
            Self::Axis2D => "Axis2D (Vector2D)",
            Self::Axis3D => "Axis3D (Vector)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum InputActionValue {
    Bool(bool),
    Axis1D(f32),
    Axis2D(Vec2),
    Axis3D(Vec3),
}

impl Default for InputActionValue {
    fn default() -> Self {
        Self::Bool(false)
    }
}

impl InputActionValue {
    pub fn zero(ty: InputValueType) -> Self {
        match ty {
            InputValueType::Bool => Self::Bool(false),
            InputValueType::Axis1D => Self::Axis1D(0.0),
            InputValueType::Axis2D => Self::Axis2D(Vec2::ZERO),
            InputValueType::Axis3D => Self::Axis3D(Vec3::ZERO),
        }
    }

    pub fn value_type(self) -> InputValueType {
        match self {
            Self::Bool(_) => InputValueType::Bool,
            Self::Axis1D(_) => InputValueType::Axis1D,
            Self::Axis2D(_) => InputValueType::Axis2D,
            Self::Axis3D(_) => InputValueType::Axis3D,
        }
    }

    pub fn as_vec3(self) -> Vec3 {
        match self {
            Self::Bool(b) => Vec3::new(if b { 1.0 } else { 0.0 }, 0.0, 0.0),
            Self::Axis1D(x) => Vec3::new(x, 0.0, 0.0),
            Self::Axis2D(v) => Vec3::new(v.x, v.y, 0.0),
            Self::Axis3D(v) => v,
        }
    }

    pub fn as_vec2(self) -> Vec2 {
        let v = self.as_vec3();
        Vec2::new(v.x, v.y)
    }

    pub fn as_f32(self) -> f32 {
        self.as_vec3().x
    }

    pub fn as_bool(self) -> bool {
        self.magnitude_sq() > 1e-6
    }

    pub fn magnitude_sq(self) -> f32 {
        self.as_vec3().length_squared()
    }

    pub fn magnitude(self) -> f32 {
        self.as_vec3().length()
    }

    pub fn is_non_zero(self) -> bool {
        self.magnitude_sq() > 1e-6
    }

    pub fn from_vec3(ty: InputValueType, v: Vec3) -> Self {
        match ty {
            InputValueType::Bool => Self::Bool(v.length_squared() > 1e-6),
            InputValueType::Axis1D => Self::Axis1D(v.x),
            InputValueType::Axis2D => Self::Axis2D(Vec2::new(v.x, v.y)),
            InputValueType::Axis3D => Self::Axis3D(v),
        }
    }

    pub fn convert_to(self, ty: InputValueType) -> Self {
        Self::from_vec3(ty, self.as_vec3())
    }

    pub fn accumulate(self, other: Self) -> Self {
        let ty = self.value_type();
        Self::from_vec3(ty, self.as_vec3() + other.as_vec3())
    }
}

// ─── 2. Multi-Device Input Keys (`InputKey`) ───

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum InputKey {
    // Keyboard (Full A-Z, 0-9, Navigation, Modifiers, F1-F12)
    KeyA,
    KeyB,
    KeyC,
    KeyD,
    KeyE,
    KeyF,
    KeyG,
    KeyH,
    KeyI,
    KeyJ,
    KeyK,
    KeyL,
    KeyM,
    KeyN,
    KeyO,
    KeyP,
    KeyQ,
    KeyR,
    KeyS,
    KeyT,
    KeyU,
    KeyV,
    KeyW,
    KeyX,
    KeyY,
    KeyZ,
    Digit0,
    Digit1,
    Digit2,
    Digit3,
    Digit4,
    Digit5,
    Digit6,
    Digit7,
    Digit8,
    Digit9,
    Space,
    Enter,
    Escape,
    Tab,
    Backspace,
    Delete,
    Insert,
    Home,
    End,
    PageUp,
    PageDown,
    ShiftLeft,
    ShiftRight,
    ControlLeft,
    ControlRight,
    AltLeft,
    AltRight,
    ArrowUp,
    ArrowDown,
    ArrowLeft,
    ArrowRight,
    F1,
    F2,
    F3,
    F4,
    F5,
    F6,
    F7,
    F8,
    F9,
    F10,
    F11,
    F12,
    // Mouse
    MouseLeft,
    MouseRight,
    MouseMiddle,
    MouseX1,
    MouseX2,
    MouseAxisX,
    MouseAxisY,
    MouseAxis2D,
    MouseWheel,
    // Gamepad
    GamepadA,
    GamepadB,
    GamepadX,
    GamepadY,
    GamepadLB,
    GamepadRB,
    GamepadLT,
    GamepadRT,
    GamepadStart,
    GamepadBack,
    GamepadLStickBtn,
    GamepadRStickBtn,
    GamepadDPadUp,
    GamepadDPadDown,
    GamepadDPadLeft,
    GamepadDPadRight,
    GamepadLeftStickX,
    GamepadLeftStickY,
    GamepadLeftStick2D,
    GamepadRightStickX,
    GamepadRightStickY,
    GamepadRightStick2D,
    // Virtual / UI / AI / Test
    Virtual(String),
}

impl InputKey {
    pub fn display_name(&self) -> String {
        match self {
            Self::Virtual(s) => format!("Virtual:{}", s),
            other => format!("{:?}", other),
        }
    }

    pub fn parse(name: &str) -> Self {
        let trimmed = name.trim();
        let lower = trimmed.to_ascii_lowercase();
        match lower.as_str() {
            "a" | "keya" => Self::KeyA,
            "b" | "keyb" => Self::KeyB,
            "c" | "keyc" => Self::KeyC,
            "d" | "keyd" => Self::KeyD,
            "e" | "keye" => Self::KeyE,
            "f" | "keyf" => Self::KeyF,
            "g" | "keyg" => Self::KeyG,
            "h" | "keyh" => Self::KeyH,
            "i" | "keyi" => Self::KeyI,
            "j" | "keyj" => Self::KeyJ,
            "k" | "keyk" => Self::KeyK,
            "l" | "keyl" => Self::KeyL,
            "m" | "keym" => Self::KeyM,
            "n" | "keyn" => Self::KeyN,
            "o" | "keyo" => Self::KeyO,
            "p" | "keyp" => Self::KeyP,
            "q" | "keyq" => Self::KeyQ,
            "r" | "keyr" => Self::KeyR,
            "s" | "keys" => Self::KeyS,
            "t" | "keyt" => Self::KeyT,
            "u" | "keyu" => Self::KeyU,
            "v" | "keyv" => Self::KeyV,
            "w" | "keyw" => Self::KeyW,
            "x" | "keyx" => Self::KeyX,
            "y" | "keyy" => Self::KeyY,
            "z" | "keyz" => Self::KeyZ,
            "0" | "digit0" => Self::Digit0,
            "1" | "digit1" => Self::Digit1,
            "2" | "digit2" => Self::Digit2,
            "3" | "digit3" => Self::Digit3,
            "4" | "digit4" => Self::Digit4,
            "5" | "digit5" => Self::Digit5,
            "6" | "digit6" => Self::Digit6,
            "7" | "digit7" => Self::Digit7,
            "8" | "digit8" => Self::Digit8,
            "9" | "digit9" => Self::Digit9,
            "space" => Self::Space,
            "enter" | "return" => Self::Enter,
            "escape" | "esc" => Self::Escape,
            "tab" => Self::Tab,
            "backspace" => Self::Backspace,
            "delete" | "del" => Self::Delete,
            "insert" | "ins" => Self::Insert,
            "home" => Self::Home,
            "end" => Self::End,
            "pageup" => Self::PageUp,
            "pagedown" => Self::PageDown,
            "shift" | "shiftleft" | "lshift" => Self::ShiftLeft,
            "shiftright" | "rshift" => Self::ShiftRight,
            "ctrl" | "controlleft" | "lctrl" => Self::ControlLeft,
            "controlright" | "rctrl" => Self::ControlRight,
            "alt" | "altleft" | "lalt" => Self::AltLeft,
            "altright" | "ralt" => Self::AltRight,
            "up" | "arrowup" => Self::ArrowUp,
            "down" | "arrowdown" => Self::ArrowDown,
            "left" | "arrowleft" => Self::ArrowLeft,
            "right" | "arrowright" => Self::ArrowRight,
            "f1" => Self::F1,
            "f2" => Self::F2,
            "f3" => Self::F3,
            "f4" => Self::F4,
            "f5" => Self::F5,
            "f6" => Self::F6,
            "f7" => Self::F7,
            "f8" => Self::F8,
            "f9" => Self::F9,
            "f10" => Self::F10,
            "f11" => Self::F11,
            "f12" => Self::F12,
            "mouseleft" | "lmb" => Self::MouseLeft,
            "mouseright" | "rmb" => Self::MouseRight,
            "mousemiddle" | "mmb" => Self::MouseMiddle,
            "mousex1" => Self::MouseX1,
            "mousex2" => Self::MouseX2,
            "mouseaxisx" | "mousex" => Self::MouseAxisX,
            "mouseaxisy" | "mousey" => Self::MouseAxisY,
            "mouseaxis2d" | "mouse2d" => Self::MouseAxis2D,
            "mousewheel" | "wheel" => Self::MouseWheel,
            "gamepada" => Self::GamepadA,
            "gamepadb" => Self::GamepadB,
            "gamepadx" => Self::GamepadX,
            "gamepady" => Self::GamepadY,
            "gamepadlb" => Self::GamepadLB,
            "gamepadrb" => Self::GamepadRB,
            "gamepadlt" => Self::GamepadLT,
            "gamepadrt" => Self::GamepadRT,
            "gamepadstart" => Self::GamepadStart,
            "gamepadback" => Self::GamepadBack,
            "gamepadleftstick2d" => Self::GamepadLeftStick2D,
            "gamepadrightstick2d" => Self::GamepadRightStick2D,
            _ => Self::Virtual(
                trimmed
                    .strip_prefix("Virtual:")
                    .unwrap_or(trimmed)
                    .to_string(),
            ),
        }
    }

    pub fn common_key_names() -> &'static [&'static str] {
        &[
            "KeyA",
            "KeyB",
            "KeyC",
            "KeyD",
            "KeyE",
            "KeyF",
            "KeyG",
            "KeyH",
            "KeyI",
            "KeyJ",
            "KeyK",
            "KeyL",
            "KeyM",
            "KeyN",
            "KeyO",
            "KeyP",
            "KeyQ",
            "KeyR",
            "KeyS",
            "KeyT",
            "KeyU",
            "KeyV",
            "KeyW",
            "KeyX",
            "KeyY",
            "KeyZ",
            "Digit0",
            "Digit1",
            "Digit2",
            "Digit3",
            "Digit4",
            "Digit5",
            "Digit6",
            "Digit7",
            "Digit8",
            "Digit9",
            "Space",
            "Enter",
            "Escape",
            "Tab",
            "Backspace",
            "Delete",
            "ShiftLeft",
            "ShiftRight",
            "ControlLeft",
            "ControlRight",
            "AltLeft",
            "AltRight",
            "ArrowUp",
            "ArrowDown",
            "ArrowLeft",
            "ArrowRight",
            "F1",
            "F2",
            "F3",
            "F4",
            "F5",
            "F6",
            "F7",
            "F8",
            "F9",
            "F10",
            "F11",
            "F12",
            "MouseLeft",
            "MouseRight",
            "MouseMiddle",
            "MouseX1",
            "MouseX2",
            "MouseAxisX",
            "MouseAxisY",
            "MouseAxis2D",
            "MouseWheel",
            "GamepadA",
            "GamepadB",
            "GamepadX",
            "GamepadY",
            "GamepadLB",
            "GamepadRB",
            "GamepadLT",
            "GamepadRT",
            "GamepadStart",
            "GamepadBack",
            "GamepadDPadUp",
            "GamepadDPadDown",
            "GamepadDPadLeft",
            "GamepadDPadRight",
            "GamepadLeftStick2D",
            "GamepadRightStick2D",
        ]
    }
}

// ─── 3. Input Modifiers Pipeline (`InputModifier` & `InputModifierTrait`) ───

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DeadZoneType {
    Axial,
    Radial,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SwizzleOrder {
    YXZ,
    ZXY,
    ZYX,
    XZY,
    YZX,
}

#[derive(Debug, Clone, Copy)]
pub struct InputModifierContext {
    pub dt: f32,
    pub camera_yaw_rad: f32,
    pub camera_fov_deg: f32,
}

impl Default for InputModifierContext {
    fn default() -> Self {
        Self {
            dt: 1.0 / 60.0,
            camera_yaw_rad: 0.0,
            camera_fov_deg: 60.0,
        }
    }
}

/// Extensible Rust trait for custom `InputModifier` implementations registered at runtime.
pub trait InputModifierTrait: Send + Sync {
    fn name(&self) -> &str;
    fn modify_raw(&self, current: InputActionValue, ctx: &InputModifierContext)
        -> InputActionValue;
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum InputModifier {
    DeadZone {
        lower_threshold: f32,
        upper_threshold: f32,
        kind: DeadZoneType,
    },
    Negate {
        x: bool,
        y: bool,
        z: bool,
    },
    SwizzleAxis {
        order: SwizzleOrder,
    },
    Scalar {
        scale: [f32; 3],
    },
    /// Power-law response curve (`sign(v) * |v|^exponent`) for fine analog stick / aim control.
    ResponseCurve {
        exponent: f32,
    },
    /// Scales look/aim input proportionally to current camera FOV (`(fov / 90.0) * fov_scale`).
    FovScaling {
        fov_scale: f32,
    },
    /// Rotates horizontal 2D/3D input `(X=Right, Y=Forward)` into world XZ space using `camera_yaw_rad`.
    ToWorldSpace,
    /// Clamps every component of the input vector to `[min, max]`.
    Clamp {
        min: f32,
        max: f32,
    },
    /// Frame-rate-independent smoothing scale (`1 - exp(-speed * dt)`), ideal for analog look/camera.
    Smooth {
        speed: f32,
    },
    /// Invokes a custom `InputModifierTrait` registered by name on `EnhancedInputSubsystem`.
    Custom {
        name: String,
    },
}

impl InputModifier {
    pub fn apply(
        &self,
        val: InputActionValue,
        ctx: &InputModifierContext,
        custom_mods: &HashMap<String, Arc<dyn InputModifierTrait>>,
    ) -> InputActionValue {
        let ty = val.value_type();
        let v = val.as_vec3();
        let remap_1d = |a: f32, lo: f32, hi: f32| -> f32 {
            let abs = a.abs();
            if abs <= lo {
                0.0
            } else if abs >= hi || (hi - lo).abs() < 1e-5 {
                a.signum()
            } else {
                a.signum() * ((abs - lo) / (hi - lo)).clamp(0.0, 1.0)
            }
        };
        let out_v = match self {
            Self::DeadZone {
                lower_threshold,
                upper_threshold,
                kind,
            } => {
                let lo = lower_threshold.clamp(0.0, 0.99);
                let hi = upper_threshold.clamp(lo + 1e-4, 1.0);
                match kind {
                    DeadZoneType::Axial => Vec3::new(
                        remap_1d(v.x, lo, hi),
                        remap_1d(v.y, lo, hi),
                        remap_1d(v.z, lo, hi),
                    ),
                    DeadZoneType::Radial => {
                        let mag = v.length();
                        if mag <= lo {
                            Vec3::ZERO
                        } else if mag >= hi {
                            v / mag
                        } else {
                            let scaled = ((mag - lo) / (hi - lo)).clamp(0.0, 1.0);
                            (v / mag) * scaled
                        }
                    }
                }
            }
            Self::Negate { x, y, z } => Vec3::new(
                if *x { -v.x } else { v.x },
                if *y { -v.y } else { v.y },
                if *z { -v.z } else { v.z },
            ),
            Self::SwizzleAxis { order } => match order {
                SwizzleOrder::YXZ => Vec3::new(v.y, v.x, v.z),
                SwizzleOrder::ZXY => Vec3::new(v.z, v.x, v.y),
                SwizzleOrder::ZYX => Vec3::new(v.z, v.y, v.x),
                SwizzleOrder::XZY => Vec3::new(v.x, v.z, v.y),
                SwizzleOrder::YZX => Vec3::new(v.y, v.z, v.x),
            },
            Self::Scalar { scale } => Vec3::new(v.x * scale[0], v.y * scale[1], v.z * scale[2]),
            Self::ResponseCurve { exponent } => {
                let exp = exponent.clamp(0.1, 8.0);
                Vec3::new(
                    v.x.signum() * v.x.abs().powf(exp),
                    v.y.signum() * v.y.abs().powf(exp),
                    v.z.signum() * v.z.abs().powf(exp),
                )
            }
            Self::FovScaling { fov_scale } => {
                let factor = (ctx.camera_fov_deg.clamp(10.0, 140.0) / 90.0) * *fov_scale;
                v * factor
            }
            Self::ToWorldSpace => {
                let (s, c) = ctx.camera_yaw_rad.sin_cos();
                // Input X = right, Input Y = forward -> world (X, Z) rotated by camera yaw
                let wx = v.x * c + v.y * s;
                let wz = -v.x * s + v.y * c;
                Vec3::new(wx, v.z, wz)
            }
            Self::Clamp { min, max } => {
                let lo = min.min(*max);
                let hi = max.max(*min);
                Vec3::new(v.x.clamp(lo, hi), v.y.clamp(lo, hi), v.z.clamp(lo, hi))
            }
            Self::Smooth { speed } => {
                let alpha = (1.0 - (-speed.max(0.1) * ctx.dt.max(0.001)).exp()).clamp(0.0, 1.0);
                v * alpha
            }
            Self::Custom { name } => {
                if let Some(m) = custom_mods.get(name) {
                    return m.modify_raw(val, ctx);
                }
                v
            }
        };
        InputActionValue::from_vec3(ty, out_v)
    }
}

// ─── 4. Input Triggers (`TriggerState`, `TriggerEvent`, `InputTrigger` & `InputTriggerTrait`) ───

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum TriggerState {
    #[default]
    None,
    Ongoing,
    Triggered,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TriggerEvent {
    None,
    Started,
    Ongoing,
    Triggered,
    Completed,
    Canceled,
}

impl TriggerEvent {
    pub fn pin_name(self) -> &'static str {
        match self {
            Self::None => "",
            Self::Started => "started",
            Self::Ongoing => "ongoing",
            Self::Triggered => "triggered",
            Self::Completed => "completed",
            Self::Canceled => "canceled",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ComboStep {
    pub action_name: String,
    pub time_to_press_next_key: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum InputTrigger {
    Down {
        #[serde(default = "default_actuation")]
        actuation_threshold: f32,
    },
    Pressed {
        #[serde(default = "default_actuation")]
        actuation_threshold: f32,
    },
    Released {
        #[serde(default = "default_actuation")]
        actuation_threshold: f32,
    },
    Hold {
        hold_time_threshold: f32,
        #[serde(default)]
        is_one_shot: bool,
        #[serde(default = "default_actuation")]
        actuation_threshold: f32,
    },
    HoldAndRelease {
        hold_time_threshold: f32,
        #[serde(default = "default_actuation")]
        actuation_threshold: f32,
    },
    Tap {
        tap_release_time_threshold: f32,
        #[serde(default = "default_actuation")]
        actuation_threshold: f32,
    },
    Pulse {
        interval: f32,
        /// `0` = unlimited pulses while held.
        #[serde(default)]
        trigger_limit: u32,
        #[serde(default = "default_true")]
        trigger_on_start: bool,
        #[serde(default = "default_actuation")]
        actuation_threshold: f32,
    },
    ChordAction {
        chord_action: String,
    },
    /// Blocks this action whenever `blocked_by_action` is currently active/triggered (e.g. block Jump while Aiming).
    ChordBlocker {
        blocked_by_action: String,
    },
    /// Fires when pressed twice within `max_interval` seconds (e.g. double-tap W to dash/sprint).
    DoubleTap {
        max_interval: f32,
        #[serde(default = "default_actuation")]
        actuation_threshold: f32,
    },
    Combo {
        steps: Vec<ComboStep>,
    },
    Custom {
        name: String,
    },
}

fn default_actuation() -> f32 {
    0.5
}

fn default_true() -> bool {
    true
}

/// Per-instance runtime state for a single trigger inside an `InputAction`.
#[derive(Debug, Clone, Default)]
pub struct TriggerRuntimeState {
    pub was_actuated: bool,
    pub held_duration: f32,
    pub fired_one_shot: bool,
    pub pulse_accum: f32,
    pub pulse_count: u32,
    pub combo_index: usize,
    pub combo_timer: f32,
    pub prev_combo_actuated: bool,
}

/// Extensible Rust trait for custom `InputTrigger` implementations registered at runtime.
pub trait InputTriggerTrait: Send + Sync {
    fn name(&self) -> &str;
    fn update_state(
        &self,
        value: InputActionValue,
        state: &mut TriggerRuntimeState,
        dt: f32,
        action_states: &HashMap<String, ActionInstanceState>,
    ) -> TriggerState;
}

impl InputTrigger {
    pub fn evaluate(
        &self,
        value: InputActionValue,
        st: &mut TriggerRuntimeState,
        dt: f32,
        action_states: &HashMap<String, ActionInstanceState>,
        custom_triggers: &HashMap<String, Arc<dyn InputTriggerTrait>>,
    ) -> TriggerState {
        let mag = value.magnitude();
        match self {
            Self::Down {
                actuation_threshold,
            } => {
                let act = mag >= *actuation_threshold;
                st.was_actuated = act;
                if act {
                    TriggerState::Triggered
                } else {
                    TriggerState::None
                }
            }
            Self::Pressed {
                actuation_threshold,
            } => {
                let act = mag >= *actuation_threshold;
                let fired = act && !st.was_actuated;
                st.was_actuated = act;
                if fired {
                    TriggerState::Triggered
                } else {
                    TriggerState::None
                }
            }
            Self::Released {
                actuation_threshold,
            } => {
                let act = mag >= *actuation_threshold;
                let fired = !act && st.was_actuated;
                st.was_actuated = act;
                if fired {
                    TriggerState::Triggered
                } else if act {
                    TriggerState::Ongoing
                } else {
                    TriggerState::None
                }
            }
            Self::Hold {
                hold_time_threshold,
                is_one_shot,
                actuation_threshold,
            } => {
                let act = mag >= *actuation_threshold;
                if act {
                    st.held_duration += dt;
                    st.was_actuated = true;
                    if st.held_duration >= *hold_time_threshold {
                        if *is_one_shot {
                            if !st.fired_one_shot {
                                st.fired_one_shot = true;
                                TriggerState::Triggered
                            } else {
                                TriggerState::None
                            }
                        } else {
                            TriggerState::Triggered
                        }
                    } else {
                        TriggerState::Ongoing
                    }
                } else {
                    st.held_duration = 0.0;
                    st.fired_one_shot = false;
                    st.was_actuated = false;
                    TriggerState::None
                }
            }
            Self::HoldAndRelease {
                hold_time_threshold,
                actuation_threshold,
            } => {
                let act = mag >= *actuation_threshold;
                if act {
                    st.held_duration += dt;
                    st.was_actuated = true;
                    TriggerState::Ongoing
                } else {
                    let fired = st.was_actuated && st.held_duration >= *hold_time_threshold;
                    st.held_duration = 0.0;
                    st.was_actuated = false;
                    if fired {
                        TriggerState::Triggered
                    } else {
                        TriggerState::None
                    }
                }
            }
            Self::Tap {
                tap_release_time_threshold,
                actuation_threshold,
            } => {
                let act = mag >= *actuation_threshold;
                if act {
                    st.held_duration += dt;
                    st.was_actuated = true;
                    if st.held_duration <= *tap_release_time_threshold {
                        TriggerState::Ongoing
                    } else {
                        TriggerState::None
                    }
                } else {
                    let fired = st.was_actuated && st.held_duration <= *tap_release_time_threshold;
                    st.held_duration = 0.0;
                    st.was_actuated = false;
                    if fired {
                        TriggerState::Triggered
                    } else {
                        TriggerState::None
                    }
                }
            }
            Self::Pulse {
                interval,
                trigger_limit,
                trigger_on_start,
                actuation_threshold,
            } => {
                let act = mag >= *actuation_threshold;
                if !act {
                    st.was_actuated = false;
                    st.pulse_accum = 0.0;
                    st.pulse_count = 0;
                    return TriggerState::None;
                }
                let limit_ok = *trigger_limit == 0 || st.pulse_count < *trigger_limit;
                if !st.was_actuated {
                    st.was_actuated = true;
                    st.pulse_accum = 0.0;
                    st.pulse_count = 0;
                    if *trigger_on_start && limit_ok {
                        st.pulse_count += 1;
                        return TriggerState::Triggered;
                    }
                    return TriggerState::Ongoing;
                }
                st.pulse_accum += dt;
                let step = interval.max(0.01);
                if st.pulse_accum >= step && limit_ok {
                    st.pulse_accum -= step;
                    st.pulse_count += 1;
                    TriggerState::Triggered
                } else if limit_ok {
                    TriggerState::Ongoing
                } else {
                    TriggerState::None
                }
            }
            Self::ChordAction { chord_action } => {
                let chord_active = action_states
                    .get(chord_action)
                    .map(|s| s.is_triggered || s.event == TriggerEvent::Ongoing)
                    .unwrap_or(false);
                let act = mag >= 0.5;
                st.was_actuated = act;
                if chord_active && act {
                    TriggerState::Triggered
                } else {
                    TriggerState::None
                }
            }
            Self::ChordBlocker { blocked_by_action } => {
                let blocked = action_states
                    .get(blocked_by_action)
                    .map(|s| s.is_triggered || s.event == TriggerEvent::Ongoing)
                    .unwrap_or(false);
                let act = mag >= 0.5;
                st.was_actuated = act;
                if act && !blocked {
                    TriggerState::Triggered
                } else {
                    TriggerState::None
                }
            }
            Self::DoubleTap {
                max_interval,
                actuation_threshold,
            } => {
                let act = mag >= *actuation_threshold;
                let just_pressed = act && !st.was_actuated;
                st.was_actuated = act;
                if st.pulse_count == 1 {
                    st.pulse_accum += dt;
                    if st.pulse_accum > max_interval.max(0.05) {
                        st.pulse_count = 0;
                        st.pulse_accum = 0.0;
                    }
                }
                if just_pressed {
                    if st.pulse_count == 1 && st.pulse_accum <= max_interval.max(0.05) {
                        st.pulse_count = 0;
                        st.pulse_accum = 0.0;
                        return TriggerState::Triggered;
                    } else {
                        st.pulse_count = 1;
                        st.pulse_accum = 0.0;
                        return TriggerState::Ongoing;
                    }
                }
                if st.pulse_count == 1 {
                    TriggerState::Ongoing
                } else {
                    TriggerState::None
                }
            }
            Self::Combo { steps } => {
                if steps.is_empty() {
                    return TriggerState::None;
                }
                if st.combo_index > 0 {
                    st.combo_timer += dt;
                    let max_t = steps
                        .get(st.combo_index.saturating_sub(1))
                        .map(|s| s.time_to_press_next_key.max(0.05))
                        .unwrap_or(0.5);
                    if st.combo_timer > max_t {
                        st.combo_index = 0;
                        st.combo_timer = 0.0;
                        st.prev_combo_actuated = false;
                        return TriggerState::None;
                    }
                }
                let expected = &steps[st.combo_index];
                let step_triggered = action_states
                    .get(&expected.action_name)
                    .map(|s| s.event == TriggerEvent::Triggered)
                    .unwrap_or(false);
                if step_triggered && !st.prev_combo_actuated {
                    st.prev_combo_actuated = true;
                    st.combo_index += 1;
                    st.combo_timer = 0.0;
                    if st.combo_index >= steps.len() {
                        st.combo_index = 0;
                        return TriggerState::Triggered;
                    }
                    return TriggerState::Ongoing;
                }
                if !step_triggered {
                    st.prev_combo_actuated = false;
                }
                if st.combo_index > 0 {
                    TriggerState::Ongoing
                } else {
                    TriggerState::None
                }
            }
            Self::Custom { name } => {
                if let Some(tr) = custom_triggers.get(name) {
                    tr.update_state(value, st, dt, action_states)
                } else {
                    TriggerState::None
                }
            }
        }
    }
}

// ─── 5. `InputAction`, `InputActionMapping` & `InputMappingContext` ───

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InputAction {
    pub name: String,
    pub value_type: InputValueType,
    #[serde(default = "default_true")]
    pub consume_input: bool,
    #[serde(default)]
    pub trigger_when_paused: bool,
    #[serde(default)]
    pub modifiers: Vec<InputModifier>,
    #[serde(default)]
    pub triggers: Vec<InputTrigger>,
    #[serde(default)]
    pub description: String,
}

impl InputAction {
    pub fn new(name: impl Into<String>, value_type: InputValueType) -> Self {
        Self {
            name: name.into(),
            value_type,
            consume_input: true,
            trigger_when_paused: false,
            modifiers: Vec::new(),
            triggers: Vec::new(),
            description: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InputActionMapping {
    pub action_name: String,
    pub key: InputKey,
    #[serde(default)]
    pub modifiers: Vec<InputModifier>,
    #[serde(default)]
    pub triggers: Vec<InputTrigger>,
}

impl InputActionMapping {
    pub fn new(action_name: impl Into<String>, key: InputKey) -> Self {
        Self {
            action_name: action_name.into(),
            key,
            modifiers: Vec::new(),
            triggers: Vec::new(),
        }
    }

    pub fn with_modifier(mut self, m: InputModifier) -> Self {
        self.modifiers.push(m);
        self
    }

    pub fn with_trigger(mut self, t: InputTrigger) -> Self {
        self.triggers.push(t);
        self
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InputMappingContext {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub mappings: Vec<InputActionMapping>,
}

impl InputMappingContext {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            description: String::new(),
            mappings: Vec::new(),
        }
    }

    pub fn map(
        &mut self,
        action_name: impl Into<String>,
        key: InputKey,
    ) -> &mut InputActionMapping {
        self.mappings
            .push(InputActionMapping::new(action_name, key));
        self.mappings.last_mut().unwrap()
    }
}

// ─── 6. Runtime State & Rebinding Profile ───

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActionInstanceState {
    pub action_name: String,
    pub event: TriggerEvent,
    pub value: InputActionValue,
    pub elapsed_seconds: f32,
    pub triggered_seconds: f32,
    pub is_triggered: bool,
    #[serde(skip)]
    pub prev_state: TriggerState,
}

impl ActionInstanceState {
    pub fn idle(action_name: impl Into<String>, ty: InputValueType) -> Self {
        Self {
            action_name: action_name.into(),
            event: TriggerEvent::None,
            value: InputActionValue::zero(ty),
            elapsed_seconds: 0.0,
            triggered_seconds: 0.0,
            is_triggered: false,
            prev_state: TriggerState::None,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct InputRebindingProfile {
    /// `(context_name, action_name, mapping_index) -> replacement InputKey`
    pub key_overrides: HashMap<String, InputKey>,
    /// `action_name -> scalar sensitivity multiplier`
    pub sensitivity_overrides: HashMap<String, f32>,
    /// `action_name -> radial deadzone lower threshold`
    pub deadzone_overrides: HashMap<String, f32>,
}

impl InputRebindingProfile {
    pub fn make_slot_key(context_name: &str, action_name: &str, mapping_idx: usize) -> String {
        format!("{}::{}::{}", context_name, action_name, mapping_idx)
    }

    pub fn save_to_file(&self, path: &Path) -> std::io::Result<()> {
        if let Some(p) = path.parent() {
            std::fs::create_dir_all(p)?;
        }
        let txt = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        std::fs::write(path, txt)
    }

    pub fn load_from_file(path: &Path) -> std::io::Result<Self> {
        let txt = std::fs::read_to_string(path)?;
        serde_json::from_str(&txt)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
    }
}

// ─── 7. `EnhancedInputSubsystem` (Core Evaluator & Manager) ───

pub struct EnhancedInputSubsystem {
    pub actions: HashMap<String, InputAction>,
    pub contexts: HashMap<String, InputMappingContext>,
    /// Active mapping contexts sorted descending by `priority`.
    pub active_contexts: Vec<(String, i32)>,
    /// Latest evaluated per-action state (readable from Rust & Blueprints).
    pub action_states: HashMap<String, ActionInstanceState>,
    /// Per-action trigger runtime states (`action_name -> Vec<TriggerRuntimeState>`).
    trigger_states: HashMap<String, Vec<TriggerRuntimeState>>,
    /// Raw device key/axis values populated each frame by OS/Gamepad/Virtual input.
    raw_keys: HashMap<InputKey, InputActionValue>,
    /// One-frame virtual action injections (`InjectInputForAction` Blueprint node / AI / tests).
    injected_actions: HashMap<String, InputActionValue>,
    /// Runtime user rebinding profile (key remaps, sensitivity, deadzone).
    pub rebindings: InputRebindingProfile,
    /// Custom Rust `InputModifierTrait` registry.
    custom_modifiers: HashMap<String, Arc<dyn InputModifierTrait>>,
    /// Custom Rust `InputTriggerTrait` registry.
    custom_triggers: HashMap<String, Arc<dyn InputTriggerTrait>>,
    /// Most recently pressed physical key/button (used by the UE5 IMC editor's 1-click Key Capture button).
    pub last_pressed_key: Option<InputKey>,
}

impl Default for EnhancedInputSubsystem {
    fn default() -> Self {
        Self::with_ue5_defaults()
    }
}

impl EnhancedInputSubsystem {
    pub fn new() -> Self {
        Self {
            actions: HashMap::new(),
            contexts: HashMap::new(),
            active_contexts: Vec::new(),
            action_states: HashMap::new(),
            trigger_states: HashMap::new(),
            raw_keys: HashMap::new(),
            injected_actions: HashMap::new(),
            rebindings: InputRebindingProfile::default(),
            custom_modifiers: HashMap::new(),
            custom_triggers: HashMap::new(),
            last_pressed_key: None,
        }
    }

    /// Creates an `EnhancedInputSubsystem` pre-populated with standard UE5 starter Actions & `IMC_BaseGameplay`.
    pub fn with_ue5_defaults() -> Self {
        let mut sys = Self::new();

        let mut ia_move = InputAction::new("IA_Move", InputValueType::Axis2D);
        ia_move.description = "Movimento planare 2D (WASD / Left Stick)".into();
        ia_move.modifiers.push(InputModifier::DeadZone {
            lower_threshold: 0.15,
            upper_threshold: 1.0,
            kind: DeadZoneType::Radial,
        });
        sys.register_action(ia_move);

        let mut ia_look = InputAction::new("IA_Look", InputValueType::Axis2D);
        ia_look.description = "Rotazione camera / mira 2D (Mouse / Right Stick)".into();
        sys.register_action(ia_look);

        let mut ia_jump = InputAction::new("IA_Jump", InputValueType::Bool);
        ia_jump.description = "Salto (Space / Gamepad A)".into();
        ia_jump.triggers.push(InputTrigger::Pressed {
            actuation_threshold: 0.5,
        });
        sys.register_action(ia_jump);

        let mut ia_sprint = InputAction::new("IA_Sprint", InputValueType::Bool);
        ia_sprint.description = "Corsa / Sprint (Shift)".into();
        ia_sprint.triggers.push(InputTrigger::Down {
            actuation_threshold: 0.5,
        });
        sys.register_action(ia_sprint);

        let mut ia_fire = InputAction::new("IA_Fire", InputValueType::Bool);
        ia_fire.description = "Sparo / Attacco primario (MouseLeft / RT)".into();
        ia_fire.triggers.push(InputTrigger::Pressed {
            actuation_threshold: 0.5,
        });
        sys.register_action(ia_fire);

        let mut ia_aim = InputAction::new("IA_Aim", InputValueType::Bool);
        ia_aim.description = "Mira arma (MouseRight / LT)".into();
        ia_aim.triggers.push(InputTrigger::Down {
            actuation_threshold: 0.5,
        });
        sys.register_action(ia_aim);

        let mut ia_interact = InputAction::new("IA_Interact", InputValueType::Bool);
        ia_interact.description = "Interazione contesto (E / F / Gamepad X)".into();
        ia_interact.triggers.push(InputTrigger::Pressed {
            actuation_threshold: 0.5,
        });
        sys.register_action(ia_interact);

        let mut ia_pause = InputAction::new("IA_Pause", InputValueType::Bool);
        ia_pause.trigger_when_paused = true;
        ia_pause.description = "Pausa / Menu (Escape / Start)".into();
        ia_pause.triggers.push(InputTrigger::Pressed {
            actuation_threshold: 0.5,
        });
        sys.register_action(ia_pause);

        let mut imc_base = InputMappingContext::new("IMC_BaseGameplay");
        imc_base.description =
            "Contesto gameplay base UE5 (WASD, Mouse, Jump, Sprint, Fire, Aim, Interact)".into();
        // WASD -> Axis2D (D=+X, A=-X, W=+Y via Swizzle YXZ, S=-Y via Swizzle YXZ + Negate)
        imc_base.map("IA_Move", InputKey::KeyD);
        imc_base
            .map("IA_Move", InputKey::KeyA)
            .modifiers
            .push(InputModifier::Negate {
                x: true,
                y: false,
                z: false,
            });
        imc_base
            .map("IA_Move", InputKey::KeyW)
            .modifiers
            .push(InputModifier::SwizzleAxis {
                order: SwizzleOrder::YXZ,
            });
        {
            let m = imc_base.map("IA_Move", InputKey::KeyS);
            m.modifiers.push(InputModifier::SwizzleAxis {
                order: SwizzleOrder::YXZ,
            });
            m.modifiers.push(InputModifier::Negate {
                x: false,
                y: true,
                z: false,
            });
        }
        imc_base.map("IA_Move", InputKey::GamepadLeftStick2D);
        imc_base.map("IA_Look", InputKey::MouseAxis2D);
        imc_base.map("IA_Look", InputKey::GamepadRightStick2D);
        imc_base.map("IA_Jump", InputKey::Space);
        imc_base.map("IA_Jump", InputKey::GamepadA);
        imc_base.map("IA_Sprint", InputKey::ShiftLeft);
        imc_base.map("IA_Fire", InputKey::MouseLeft);
        imc_base.map("IA_Fire", InputKey::GamepadRT);
        imc_base.map("IA_Aim", InputKey::MouseRight);
        imc_base.map("IA_Aim", InputKey::GamepadLT);
        imc_base.map("IA_Interact", InputKey::KeyE);
        imc_base.map("IA_Interact", InputKey::GamepadX);
        imc_base.map("IA_Pause", InputKey::Escape);
        imc_base.map("IA_Pause", InputKey::GamepadStart);
        sys.register_context(imc_base);

        let mut imc_ui = InputMappingContext::new("IMC_UI");
        imc_ui.description =
            "Contesto menu & inventario (priorità alta, consuma input gameplay)".into();
        imc_ui.map("IA_Pause", InputKey::Escape);
        imc_ui.map("IA_Interact", InputKey::Enter);
        sys.register_context(imc_ui);

        sys.add_mapping_context("IMC_BaseGameplay", 0);
        sys
    }

    pub fn register_action(&mut self, action: InputAction) {
        let name = action.name.clone();
        let ty = action.value_type;
        self.actions.insert(name.clone(), action);
        self.action_states
            .entry(name.clone())
            .or_insert_with(|| ActionInstanceState::idle(name, ty));
    }

    pub fn register_context(&mut self, ctx: InputMappingContext) {
        self.contexts.insert(ctx.name.clone(), ctx);
    }

    pub fn register_custom_modifier(&mut self, modifier: Arc<dyn InputModifierTrait>) {
        self.custom_modifiers
            .insert(modifier.name().to_string(), modifier);
    }

    pub fn register_custom_trigger(&mut self, trigger: Arc<dyn InputTriggerTrait>) {
        self.custom_triggers
            .insert(trigger.name().to_string(), trigger);
    }

    /// UE5 `AddMappingContext(Context, Priority)`: activates or updates priority of a context.
    /// Higher priority evaluates first; on equal priority, the most-recently-added context takes precedence!
    pub fn add_mapping_context(&mut self, context_name: &str, priority: i32) {
        self.active_contexts.retain(|(n, _)| n != context_name);
        let insert_pos = self
            .active_contexts
            .iter()
            .position(|(_, p)| *p <= priority)
            .unwrap_or(self.active_contexts.len());
        self.active_contexts
            .insert(insert_pos, (context_name.to_string(), priority));
    }

    /// UE5 `RemoveMappingContext(Context)`: deactivates a mapping context.
    pub fn remove_mapping_context(&mut self, context_name: &str) {
        self.active_contexts.retain(|(n, _)| n != context_name);
    }

    /// UE5 `ClearAllMappings()`: removes all active mapping contexts.
    pub fn clear_all_mappings(&mut self) {
        self.active_contexts.clear();
    }

    pub fn has_mapping_context(&self, context_name: &str) -> bool {
        self.active_contexts.iter().any(|(n, _)| n == context_name)
    }

    // ── Raw Input Ingestion ──

    pub fn set_digital(&mut self, key: InputKey, pressed: bool) {
        if pressed {
            self.last_pressed_key = Some(key.clone());
            self.raw_keys.insert(key, InputActionValue::Bool(true));
        } else {
            self.raw_keys.remove(&key);
        }
    }

    pub fn take_last_pressed_key(&mut self) -> Option<InputKey> {
        self.last_pressed_key.take()
    }

    /// Discards unfocused physical input without treating focus loss as an action release.
    pub fn clear_physical_input(&mut self) {
        self.raw_keys.clear();
        self.last_pressed_key = None;
        self.action_states.clear();
        self.trigger_states.clear();
    }

    pub fn set_axis_1d(&mut self, key: InputKey, val: f32) {
        if val.abs() > 1e-6 {
            self.raw_keys.insert(key, InputActionValue::Axis1D(val));
        } else {
            self.raw_keys.remove(&key);
        }
    }

    pub fn set_axis_2d(&mut self, key: InputKey, val: Vec2) {
        if val.length_squared() > 1e-8 {
            self.raw_keys.insert(key, InputActionValue::Axis2D(val));
        } else {
            self.raw_keys.remove(&key);
        }
    }

    pub fn add_mouse_delta(&mut self, dx: f32, dy: f32) {
        let cur = self
            .raw_keys
            .get(&InputKey::MouseAxis2D)
            .map(|v| v.as_vec2())
            .unwrap_or(Vec2::ZERO);
        let next = cur + Vec2::new(dx, dy);
        self.set_axis_2d(InputKey::MouseAxis2D, next);
        self.set_axis_1d(InputKey::MouseAxisX, next.x);
        self.set_axis_1d(InputKey::MouseAxisY, next.y);
    }

    pub fn set_mouse_wheel(&mut self, delta: f32) {
        self.set_axis_1d(InputKey::MouseWheel, delta);
    }

    /// Injects a synthetic/virtual value directly into an `InputAction` for this frame (UI / AI / tests).
    pub fn inject_action_value(&mut self, action_name: impl Into<String>, value: InputActionValue) {
        self.injected_actions.insert(action_name.into(), value);
    }

    /// Clears transient per-frame relative deltas (mouse delta & wheel) after evaluation.
    pub fn clear_frame_deltas(&mut self) {
        self.raw_keys.remove(&InputKey::MouseAxisX);
        self.raw_keys.remove(&InputKey::MouseAxisY);
        self.raw_keys.remove(&InputKey::MouseAxis2D);
        self.raw_keys.remove(&InputKey::MouseWheel);
        self.injected_actions.clear();
    }

    // ── Runtime Rebinding ──

    pub fn rebind_action_key(
        &mut self,
        context_name: &str,
        action_name: &str,
        mapping_idx: usize,
        new_key: InputKey,
    ) {
        let slot = InputRebindingProfile::make_slot_key(context_name, action_name, mapping_idx);
        self.rebindings.key_overrides.insert(slot, new_key);
    }

    pub fn set_action_sensitivity(&mut self, action_name: &str, sensitivity: f32) {
        self.rebindings
            .sensitivity_overrides
            .insert(action_name.to_string(), sensitivity.clamp(0.05, 10.0));
    }

    pub fn set_action_deadzone(&mut self, action_name: &str, lower_threshold: f32) {
        self.rebindings
            .deadzone_overrides
            .insert(action_name.to_string(), lower_threshold.clamp(0.0, 0.95));
    }

    pub fn reset_rebindings(&mut self) {
        self.rebindings = InputRebindingProfile::default();
    }

    // ── Query API (Rust & Blueprints) ──

    pub fn action_state(&self, action_name: &str) -> Option<&ActionInstanceState> {
        self.action_states.get(action_name)
    }

    pub fn action_value(&self, action_name: &str) -> InputActionValue {
        self.action_states
            .get(action_name)
            .map(|s| s.value)
            .unwrap_or_default()
    }

    pub fn is_action_triggered(&self, action_name: &str) -> bool {
        self.action_states
            .get(action_name)
            .map(|s| s.is_triggered)
            .unwrap_or(false)
    }

    pub fn action_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self.actions.keys().cloned().collect();
        names.sort();
        names
    }

    pub fn context_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self.contexts.keys().cloned().collect();
        names.sort();
        names
    }

    // ── Deterministic Per-Frame Pipeline Evaluation ──

    /// Evaluates all active `InputMappingContext`s in priority order and returns the list of
    /// `(action_name, ActionInstanceState)` that emitted a non-`None` `TriggerEvent` this frame.
    pub fn evaluate(
        &mut self,
        dt: f32,
        is_paused: bool,
        mod_ctx: InputModifierContext,
    ) -> Vec<ActionInstanceState> {
        let mut consumed_keys: HashSet<InputKey> = HashSet::new();
        let mut accumulated: HashMap<String, InputActionValue> = HashMap::new();
        let mut mapping_triggers: HashMap<String, Vec<InputTrigger>> = HashMap::new();

        // 1. Evaluate active MappingContexts in descending priority order
        for (ctx_name, _prio) in &self.active_contexts {
            let Some(ctx) = self.contexts.get(ctx_name) else {
                continue;
            };
            let mut per_action_idx: HashMap<&str, usize> = HashMap::new();
            for mapping in &ctx.mappings {
                let Some(action) = self.actions.get(&mapping.action_name) else {
                    continue;
                };
                if is_paused && !action.trigger_when_paused {
                    continue;
                }
                let m_idx = *per_action_idx
                    .entry(mapping.action_name.as_str())
                    .and_modify(|c| *c += 1)
                    .or_insert(0);
                let slot =
                    InputRebindingProfile::make_slot_key(ctx_name, &mapping.action_name, m_idx);
                let effective_key = self
                    .rebindings
                    .key_overrides
                    .get(&slot)
                    .unwrap_or(&mapping.key);

                if consumed_keys.contains(effective_key) {
                    continue;
                }

                if let Some(&raw_val) = self.raw_keys.get(effective_key) {
                    let mut val = raw_val.convert_to(action.value_type);
                    for m in &mapping.modifiers {
                        val = m.apply(val, &mod_ctx, &self.custom_modifiers);
                    }
                    let entry = accumulated
                        .entry(action.name.clone())
                        .or_insert_with(|| InputActionValue::zero(action.value_type));
                    *entry = entry.accumulate(val);

                    if !mapping.triggers.is_empty() {
                        mapping_triggers
                            .entry(action.name.clone())
                            .or_default()
                            .extend(mapping.triggers.iter().cloned());
                    }
                    if action.consume_input && raw_val.is_non_zero() {
                        consumed_keys.insert(effective_key.clone());
                    }
                }
            }
        }

        // 2. Apply any synthetic/virtual injections (`InjectInputForAction`)
        for (aname, inj_val) in &self.injected_actions {
            if let Some(action) = self.actions.get(aname) {
                if !is_paused || action.trigger_when_paused {
                    let entry = accumulated
                        .entry(aname.clone())
                        .or_insert_with(|| InputActionValue::zero(action.value_type));
                    *entry = entry.accumulate(inj_val.convert_to(action.value_type));
                }
            }
        }

        // 3. Evaluate Action-Level Modifiers + Triggers in deterministic order
        //    (evaluate non-Chord/non-Combo actions first so ChordAction & Combo see fresh same-frame states!)
        let mut action_order: Vec<String> = self.actions.keys().cloned().collect();
        action_order.sort_by_key(|name| {
            let tier: u8 = self
                .actions
                .get(name)
                .map(|a| {
                    if a.triggers
                        .iter()
                        .any(|t| matches!(t, InputTrigger::Combo { .. }))
                    {
                        2
                    } else if a.triggers.iter().any(|t| {
                        matches!(
                            t,
                            InputTrigger::ChordAction { .. } | InputTrigger::ChordBlocker { .. }
                        )
                    }) {
                        1
                    } else {
                        0
                    }
                })
                .unwrap_or(0);
            (tier, name.clone())
        });

        let mut fired_events = Vec::new();
        for aname in action_order {
            let Some(action) = self.actions.get(&aname).cloned() else {
                continue;
            };
            if is_paused && !action.trigger_when_paused {
                // Ignoring the physical value alone would turn a held key into a synthetic release.
                self.trigger_states.remove(&aname);
                self.action_states.remove(&aname);
                continue;
            }
            let mut val = accumulated
                .remove(&aname)
                .unwrap_or_else(|| InputActionValue::zero(action.value_type));

            // Action-level modifiers
            for m in &action.modifiers {
                val = m.apply(val, &mod_ctx, &self.custom_modifiers);
            }
            // Runtime rebinding deadzone & sensitivity overrides
            if let Some(&dz) = self.rebindings.deadzone_overrides.get(&aname) {
                val = InputModifier::DeadZone {
                    lower_threshold: dz,
                    upper_threshold: 1.0,
                    kind: DeadZoneType::Radial,
                }
                .apply(val, &mod_ctx, &self.custom_modifiers);
            }
            if let Some(&sens) = self.rebindings.sensitivity_overrides.get(&aname) {
                val = InputModifier::Scalar {
                    scale: [sens, sens, sens],
                }
                .apply(val, &mod_ctx, &self.custom_modifiers);
            }

            // Collect effective triggers (mapping triggers + action triggers; default = Down)
            let mut triggers = mapping_triggers.remove(&aname).unwrap_or_default();
            triggers.extend(action.triggers.iter().cloned());
            if triggers.is_empty() {
                triggers.push(InputTrigger::Down {
                    actuation_threshold: 0.5,
                });
            }

            let t_states = self.trigger_states.entry(aname.clone()).or_default();
            if t_states.len() != triggers.len() {
                t_states.resize_with(triggers.len(), TriggerRuntimeState::default);
            }

            // Combine trigger chain (UE5 implicit/explicit semantics: all must pass if multiple)
            let mut combined = TriggerState::Triggered;
            for (i, tr) in triggers.iter().enumerate() {
                let s = tr.evaluate(
                    val,
                    &mut t_states[i],
                    dt,
                    &self.action_states,
                    &self.custom_triggers,
                );
                combined = match (combined, s) {
                    (TriggerState::None, _) | (_, TriggerState::None) => TriggerState::None,
                    (TriggerState::Ongoing, _) | (_, TriggerState::Ongoing) => {
                        TriggerState::Ongoing
                    }
                    (TriggerState::Triggered, TriggerState::Triggered) => TriggerState::Triggered,
                };
            }

            let prev = self
                .action_states
                .get(&aname)
                .cloned()
                .unwrap_or_else(|| ActionInstanceState::idle(&aname, action.value_type));

            let (event, elapsed, trig_secs) = match (prev.prev_state, combined) {
                (TriggerState::None, TriggerState::None) => (TriggerEvent::None, 0.0, 0.0),
                (TriggerState::None, TriggerState::Ongoing) => (TriggerEvent::Started, dt, 0.0),
                (TriggerState::None, TriggerState::Triggered) => (TriggerEvent::Triggered, dt, dt),
                (TriggerState::Ongoing, TriggerState::Ongoing) => {
                    (TriggerEvent::Ongoing, prev.elapsed_seconds + dt, 0.0)
                }
                (TriggerState::Ongoing, TriggerState::Triggered) => (
                    TriggerEvent::Triggered,
                    prev.elapsed_seconds + dt,
                    prev.triggered_seconds + dt,
                ),
                (TriggerState::Ongoing, TriggerState::None) => {
                    (TriggerEvent::Canceled, prev.elapsed_seconds, 0.0)
                }
                (TriggerState::Triggered, TriggerState::Triggered) => (
                    TriggerEvent::Triggered,
                    prev.elapsed_seconds + dt,
                    prev.triggered_seconds + dt,
                ),
                (TriggerState::Triggered, TriggerState::Ongoing) => (
                    TriggerEvent::Ongoing,
                    prev.elapsed_seconds + dt,
                    prev.triggered_seconds,
                ),
                (TriggerState::Triggered, TriggerState::None) => (
                    TriggerEvent::Completed,
                    prev.elapsed_seconds,
                    prev.triggered_seconds,
                ),
            };

            let next = ActionInstanceState {
                action_name: aname.clone(),
                event,
                value: val,
                elapsed_seconds: elapsed,
                triggered_seconds: trig_secs,
                is_triggered: combined == TriggerState::Triggered,
                prev_state: combined,
            };
            // UE5 exact semantics: transitioning directly from `None -> Triggered` (e.g. `Down` or `Pressed`
            // triggers on the initial key press frame) fires `Started` FIRST, followed by `Triggered`!
            if prev.prev_state == TriggerState::None && combined == TriggerState::Triggered {
                let mut started_ev = next.clone();
                started_ev.event = TriggerEvent::Started;
                fired_events.push(started_ev);
            }
            if event != TriggerEvent::None {
                fired_events.push(next.clone());
            }
            self.action_states.insert(aname, next);
        }

        self.clear_frame_deltas();
        fired_events
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_enhanced_input_modifiers_pipeline() {
        let mut sys = EnhancedInputSubsystem::with_ue5_defaults();
        let ctx = InputModifierContext {
            dt: 0.016,
            camera_yaw_rad: std::f32::consts::FRAC_PI_2,
            camera_fov_deg: 45.0,
        };

        // WASD -> IA_Move Axis2D: W (+Y) + D (+X)
        sys.set_digital(InputKey::KeyW, true);
        sys.set_digital(InputKey::KeyD, true);
        sys.evaluate(0.016, false, ctx);
        let mv = sys.action_value("IA_Move").as_vec2();
        assert!(mv.x > 0.5 && mv.y > 0.5, "expected (+X, +Y), got {:?}", mv);

        // DeadZone Radial strips small stick drift
        sys.set_digital(InputKey::KeyW, false);
        sys.set_digital(InputKey::KeyD, false);
        sys.set_axis_2d(InputKey::GamepadLeftStick2D, Vec2::new(0.05, 0.05));
        sys.evaluate(0.016, false, ctx);
        assert_eq!(sys.action_value("IA_Move").as_vec2(), Vec2::ZERO);

        // FovScaling + ResponseCurve + ToWorldSpace
        let empty = HashMap::new();
        let fov_scaled = InputModifier::FovScaling { fov_scale: 1.0 }
            .apply(InputActionValue::Axis1D(2.0), &ctx, &empty)
            .as_f32();
        assert!((fov_scaled - 1.0).abs() < 1e-4);

        let curved = InputModifier::ResponseCurve { exponent: 2.0 }
            .apply(InputActionValue::Axis1D(-0.5), &ctx, &empty)
            .as_f32();
        assert!((curved - (-0.25)).abs() < 1e-4);

        let world = InputModifier::ToWorldSpace
            .apply(
                InputActionValue::Axis3D(Vec3::new(0.0, 1.0, 0.0)),
                &ctx,
                &empty,
            )
            .as_vec3();
        assert!((world.x - 1.0).abs() < 1e-4 && world.z.abs() < 1e-4);
    }

    #[test]
    fn test_enhanced_input_triggers_hold_tap_pulse_chord_combo() {
        let mut sys = EnhancedInputSubsystem::new();
        let mctx = InputModifierContext::default();

        // Hold (0.5s one-shot)
        let mut a_hold = InputAction::new("IA_Heavy", InputValueType::Bool);
        a_hold.triggers.push(InputTrigger::Hold {
            hold_time_threshold: 0.5,
            is_one_shot: true,
            actuation_threshold: 0.5,
        });
        sys.register_action(a_hold);

        // Tap (<= 0.25s)
        let mut a_tap = InputAction::new("IA_QuickDodge", InputValueType::Bool);
        a_tap.triggers.push(InputTrigger::Tap {
            tap_release_time_threshold: 0.25,
            actuation_threshold: 0.5,
        });
        sys.register_action(a_tap);

        // Pulse (every 0.2s, limit 2, trigger_on_start = true)
        let mut a_pulse = InputAction::new("IA_Burst", InputValueType::Bool);
        a_pulse.triggers.push(InputTrigger::Pulse {
            interval: 0.2,
            trigger_limit: 2,
            trigger_on_start: true,
            actuation_threshold: 0.5,
        });
        sys.register_action(a_pulse);

        // ChordAction: IA_ShiftMod + IA_Ultimate
        let mut a_mod = InputAction::new("IA_ShiftMod", InputValueType::Bool);
        a_mod.triggers.push(InputTrigger::Down {
            actuation_threshold: 0.5,
        });
        sys.register_action(a_mod);

        let mut a_chord = InputAction::new("IA_Ultimate", InputValueType::Bool);
        a_chord.triggers.push(InputTrigger::ChordAction {
            chord_action: "IA_ShiftMod".into(),
        });
        sys.register_action(a_chord);

        // Combo: IA_QuickDodge -> IA_Ultimate within 0.5s
        let mut a_combo = InputAction::new("IA_SecretCombo", InputValueType::Bool);
        a_combo.triggers.push(InputTrigger::Combo {
            steps: vec![
                ComboStep {
                    action_name: "IA_QuickDodge".into(),
                    time_to_press_next_key: 0.5,
                },
                ComboStep {
                    action_name: "IA_Ultimate".into(),
                    time_to_press_next_key: 0.5,
                },
            ],
        });
        sys.register_action(a_combo);

        let mut imc = InputMappingContext::new("IMC_Test");
        imc.map("IA_Heavy", InputKey::KeyE);
        imc.map("IA_QuickDodge", InputKey::Space);
        imc.map("IA_Burst", InputKey::KeyF);
        imc.map("IA_ShiftMod", InputKey::ShiftLeft);
        imc.map("IA_Ultimate", InputKey::KeyR);
        sys.register_context(imc);
        sys.add_mapping_context("IMC_Test", 10);

        // Hold test: 0.3s -> Started/Ongoing, +0.3s -> Triggered once, +0.3s -> Completed (one-shot)
        sys.set_digital(InputKey::KeyE, true);
        sys.evaluate(0.3, false, mctx);
        assert_eq!(
            sys.action_state("IA_Heavy").unwrap().event,
            TriggerEvent::Started
        );
        sys.evaluate(0.3, false, mctx);
        assert_eq!(
            sys.action_state("IA_Heavy").unwrap().event,
            TriggerEvent::Triggered
        );
        sys.evaluate(0.3, false, mctx);
        assert_eq!(
            sys.action_state("IA_Heavy").unwrap().event,
            TriggerEvent::Completed
        );
        sys.set_digital(InputKey::KeyE, false);
        sys.evaluate(0.016, false, mctx);

        // Pulse test: start fires #1, after 0.25s fires #2, after 0.25s hits limit -> Completed
        sys.set_digital(InputKey::KeyF, true);
        sys.evaluate(0.05, false, mctx);
        assert_eq!(
            sys.action_state("IA_Burst").unwrap().event,
            TriggerEvent::Triggered
        );
        sys.evaluate(0.25, false, mctx);
        assert_eq!(
            sys.action_state("IA_Burst").unwrap().event,
            TriggerEvent::Triggered
        );
        sys.evaluate(0.25, false, mctx);
        assert_eq!(
            sys.action_state("IA_Burst").unwrap().event,
            TriggerEvent::Completed
        );
        sys.set_digital(InputKey::KeyF, false);
        sys.evaluate(0.016, false, mctx);

        // Tap + Chord + Combo test!
        sys.set_digital(InputKey::Space, true);
        sys.evaluate(0.1, false, mctx);
        assert_eq!(
            sys.action_state("IA_QuickDodge").unwrap().event,
            TriggerEvent::Started
        );
        sys.set_digital(InputKey::Space, false);
        sys.evaluate(0.05, false, mctx);
        assert_eq!(
            sys.action_state("IA_QuickDodge").unwrap().event,
            TriggerEvent::Triggered
        );
        assert_eq!(
            sys.action_state("IA_SecretCombo").unwrap().event,
            TriggerEvent::Started
        );

        // Chord fails without ShiftLeft
        sys.set_digital(InputKey::KeyR, true);
        sys.evaluate(0.05, false, mctx);
        assert!(!sys.is_action_triggered("IA_Ultimate"));

        // Chord succeeds WITH ShiftLeft -> completes IA_SecretCombo!
        sys.set_digital(InputKey::ShiftLeft, true);
        sys.evaluate(0.05, false, mctx);
        assert!(sys.is_action_triggered("IA_Ultimate"));
        assert_eq!(
            sys.action_state("IA_SecretCombo").unwrap().event,
            TriggerEvent::Triggered
        );
    }

    #[test]
    fn test_context_priority_consumption_and_runtime_rebinding() {
        let mut sys = EnhancedInputSubsystem::with_ue5_defaults();
        let mctx = InputModifierContext::default();

        // Add IMC_UI at priority 100 (consumes Escape before IMC_BaseGameplay at priority 0)
        sys.add_mapping_context("IMC_UI", 100);
        assert!(sys.has_mapping_context("IMC_UI"));

        // Rebind IA_Jump (mapping 0 in IMC_BaseGameplay) from Space -> KeyG
        sys.rebind_action_key("IMC_BaseGameplay", "IA_Jump", 0, InputKey::KeyG);
        sys.set_digital(InputKey::Space, true);
        sys.evaluate(0.016, false, mctx);
        assert!(
            !sys.is_action_triggered("IA_Jump"),
            "Space should no longer trigger rebound IA_Jump"
        );
        sys.set_digital(InputKey::Space, false);

        sys.set_digital(InputKey::KeyG, true);
        sys.evaluate(0.016, false, mctx);
        assert!(
            sys.is_action_triggered("IA_Jump"),
            "Rebound KeyG must trigger IA_Jump"
        );
    }

    #[test]
    fn entering_pause_does_not_dispatch_a_phantom_release() {
        let mut input = EnhancedInputSubsystem::default();
        let mut release = InputAction::new("Release", InputValueType::Bool);
        release.triggers.push(InputTrigger::Released {
            actuation_threshold: 0.5,
        });
        input.register_action(release);
        let mut pause = InputAction::new("Pause", InputValueType::Bool);
        pause.trigger_when_paused = true;
        input.register_action(pause);
        let mut context = InputMappingContext::new("Gameplay");
        context.map("Release", InputKey::KeyE);
        context.map("Pause", InputKey::Escape);
        input.register_context(context);
        input.add_mapping_context("Gameplay", 0);

        let modifiers = InputModifierContext::default();
        input.set_digital(InputKey::KeyE, true);
        let held = input.evaluate(0.016, false, modifiers);
        assert_eq!(held.len(), 1);
        assert_eq!(held[0].action_name, "Release");
        assert_eq!(held[0].event, TriggerEvent::Started);
        input.set_digital(InputKey::Escape, true);
        let events = input.evaluate(0.016, true, modifiers);
        assert_eq!(
            events
                .iter()
                .map(|event| (event.action_name.as_str(), event.event))
                .collect::<Vec<_>>(),
            [
                ("Pause", TriggerEvent::Started),
                ("Pause", TriggerEvent::Triggered)
            ]
        );
        assert!(input.action_state("Release").is_none());
    }
}
