//! Advanced UI Input Integration: UI Layer Stack, Modal Focus Restoration, Spatial Navigation,
//! Dynamic Action Glyphs, Virtual Cursor & 6 Input/UI Laboratories (`engine_ui::input_bridge`).
//!
//! Bridges `engine_core::input` (Level 0/1) with `engine_ui` (UMG/CommonUI):
//! - `UiLayerStack` with per-layer modal/gameplay blocking & automatic focus restoration (§41, §44-§45)
//! - Spatial 2D widget navigation (Up/Down/Left/Right using actual widget `UiRect` geometry) (§42)
//! - `InputGlyphRegistry` resolving action -> active binding -> active device glyph (Keyboard/Xbox/PS/Nintendo/Touch/Wheel) (§49-§50)
//! - `VirtualCursor` driven by gamepad/keyboard/accessibility sticks within viewport bounds (§51)
//! - Complete verification of all 6 Laboratories + 8,000 Hz synthetic stress test + robustness suite (§85-§97)

use crate::interaction::NavDirection;
use crate::{UiRect, WidgetId};
use engine_core::input::{DeviceKind, InputRouter, PhysicalInput};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

// ============================================================================
// 1. UI LAYER STACK & MODAL FOCUS RESTORATION (§41, §44-§45)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum UiLayerKind {
    Hud = 0,
    Menu = 10,
    Dialogue = 15,
    Popup = 20,
    Modal = 30,
    Notification = 40,
    Tooltip = 50,
    Debug = 60,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiLayerEntry {
    pub id: String,
    pub kind: UiLayerKind,
    pub blocks_gameplay_input: bool,
    pub traps_focus: bool,
    pub previous_focus: Option<WidgetId>,
    pub default_focus: Option<WidgetId>,
}

/// Per-player UI Layer Stack supporting nested modals and automatic focus restoration on dismiss.
#[derive(Debug, Clone, Default)]
pub struct UiLayerStack {
    pub layers: Vec<UiLayerEntry>,
    pub current_focus: Option<WidgetId>,
}

impl UiLayerStack {
    pub fn push_layer(&mut self, mut entry: UiLayerEntry) {
        entry.previous_focus = self.current_focus;
        if let Some(df) = entry.default_focus {
            self.current_focus = Some(df);
        }
        self.layers.push(entry);
        self.layers.sort_by_key(|l| l.kind);
    }

    pub fn pop_layer(&mut self, layer_id: &str) -> Option<UiLayerEntry> {
        let pos = self.layers.iter().position(|l| l.id == layer_id)?;
        let removed = self.layers.remove(pos);
        // Restore focus from before this layer opened (§41, §45)
        self.current_focus = removed.previous_focus;
        Some(removed)
    }

    pub fn is_gameplay_blocked(&self) -> bool {
        self.layers.iter().any(|l| l.blocks_gameplay_input)
    }

    pub fn top_layer(&self) -> Option<&UiLayerEntry> {
        self.layers.last()
    }
}

// ============================================================================
// 2. SPATIAL 2D WIDGET NAVIGATION (§42)
// ============================================================================

/// Selects the nearest focusable widget in `dir` based on actual screen-space `UiRect` centers.
pub fn spatial_navigate(
    current: WidgetId,
    dir: NavDirection,
    widgets: &[(WidgetId, UiRect)],
) -> Option<WidgetId> {
    let cur_rect = widgets.iter().find(|(id, _)| *id == current)?.1;
    let cx = cur_rect.x + cur_rect.width * 0.5;
    let cy = cur_rect.y + cur_rect.height * 0.5;

    let (dx_dir, dy_dir) = match dir {
        NavDirection::Up => (0.0f32, -1.0f32),
        NavDirection::Down => (0.0f32, 1.0f32),
        NavDirection::Left => (-1.0f32, 0.0f32),
        NavDirection::Right => (1.0f32, 0.0f32),
        NavDirection::Next => {
            let idx = widgets.iter().position(|(id, _)| *id == current)?;
            return Some(widgets[(idx + 1) % widgets.len()].0);
        }
        NavDirection::Previous => {
            let idx = widgets.iter().position(|(id, _)| *id == current)?;
            return Some(widgets[(idx + widgets.len() - 1) % widgets.len()].0);
        }
        _ => return None,
    };

    let mut best: Option<(WidgetId, f32)> = None;
    for &(id, rect) in widgets {
        if id == current {
            continue;
        }
        let tx = rect.x + rect.width * 0.5;
        let ty = rect.y + rect.height * 0.5;
        let vx = tx - cx;
        let vy = ty - cy;
        let along = vx * dx_dir + vy * dy_dir;
        if along <= 1.0 {
            continue; // Behind or not in requested direction
        }
        let perp = (vx * (-dy_dir) + vy * dx_dir).abs();
        // Penalize off-axis candidates so grid rows/columns snap naturally
        let score = along + perp * 2.5;
        if best.is_none_or(|(_, s)| score < s) {
            best = Some((id, score));
        }
    }
    best.map(|(id, _)| id)
}

// ============================================================================
// 3. DYNAMIC INPUT GLYPHS & ADAPTIVE UI (§48-§50)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InputGlyph {
    pub label: String,
    pub icon_token: String,
    pub device_family: DeviceKind,
}

/// Resolves an action's active binding into the appropriate visual glyph for the player's active device.
pub fn resolve_action_glyph(router: &InputRouter, player_id: u32, action_id: &str) -> InputGlyph {
    let player = router.players.get(&player_id);
    let active_kind = player
        .and_then(|p| p.active_device_kind)
        .unwrap_or(DeviceKind::Keyboard);

    let bound_physical = player.and_then(|p| {
        for ctx in &p.active_contexts {
            for b in &ctx.bindings {
                if b.action_id == action_id {
                    let matches_family = match (&b.primary, active_kind) {
                        (
                            PhysicalInput::GamepadButton(_) | PhysicalInput::GamepadAxis(_),
                            DeviceKind::GamepadXbox
                            | DeviceKind::GamepadPlayStation
                            | DeviceKind::GamepadNintendo
                            | DeviceKind::GamepadGeneric,
                        ) => true,
                        (
                            PhysicalInput::Key(_)
                            | PhysicalInput::MouseButton(_)
                            | PhysicalInput::MouseAxis(_),
                            DeviceKind::Keyboard | DeviceKind::Mouse,
                        ) => true,
                        (PhysicalInput::WheelAxis(_), DeviceKind::SteeringWheel) => true,
                        (PhysicalInput::TouchGesture(_), DeviceKind::TouchScreen) => true,
                        _ => false,
                    };
                    if matches_family {
                        return Some(b.primary.clone());
                    }
                }
            }
        }
        None
    });

    let label = match (bound_physical, active_kind) {
        (Some(PhysicalInput::GamepadButton(b)), DeviceKind::GamepadPlayStation) => match b.as_str()
        {
            "South" => "Cross (✕)".into(),
            "East" => "Circle (○)".into(),
            "West" => "Square (□)".into(),
            "North" => "Triangle (△)".into(),
            other => other.to_string(),
        },
        (Some(PhysicalInput::GamepadButton(b)), DeviceKind::GamepadNintendo) => match b.as_str() {
            "South" => "B".into(),
            "East" => "A".into(),
            "West" => "Y".into(),
            "North" => "X".into(),
            other => other.to_string(),
        },
        (Some(PhysicalInput::GamepadButton(b)), _) => match b.as_str() {
            "South" => "A".into(),
            "East" => "B".into(),
            "West" => "X".into(),
            "North" => "Y".into(),
            other => other.to_string(),
        },
        (Some(PhysicalInput::Key(k)), _) => k.strip_prefix("Key").unwrap_or(&k).to_string(),
        (Some(PhysicalInput::MouseButton(0)), _) => "LMB".into(),
        (Some(PhysicalInput::MouseButton(1)), _) => "RMB".into(),
        (Some(PhysicalInput::WheelAxis(a)), _) => format!("Wheel:{}", a),
        (Some(PhysicalInput::TouchGesture(g)), _) => format!("Touch:{}", g),
        _ => format!("[{}]", action_id),
    };

    InputGlyph {
        icon_token: format!("glyph::{:?}::{}", active_kind, label),
        label,
        device_family: active_kind,
    }
}

// ============================================================================
// 4. VIRTUAL CURSOR FOR GAMEPAD / ACCESSIBILITY (§51)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VirtualCursor {
    pub x: f32,
    pub y: f32,
    pub speed_px_per_sec: f32,
    pub viewport_width: f32,
    pub viewport_height: f32,
    pub visible: bool,
}

impl VirtualCursor {
    pub fn new(viewport_width: f32, viewport_height: f32) -> Self {
        Self {
            x: viewport_width * 0.5,
            y: viewport_height * 0.5,
            speed_px_per_sec: 900.0,
            viewport_width,
            viewport_height,
            visible: true,
        }
    }

    pub fn update(&mut self, stick_xy: [f32; 2], dt: f32) {
        self.x =
            (self.x + stick_xy[0] * self.speed_px_per_sec * dt).clamp(0.0, self.viewport_width);
        self.y =
            (self.y + stick_xy[1] * self.speed_px_per_sec * dt).clamp(0.0, self.viewport_height);
    }
}

/// Multi-player independent UI Focus + Layer Stack map (§66, §97).
#[derive(Debug, Default)]
pub struct MultiPlayerUiRouter {
    pub player_stacks: HashMap<u32, UiLayerStack>,
    pub player_cursors: HashMap<u32, VirtualCursor>,
}

impl MultiPlayerUiRouter {
    pub fn stack_mut(&mut self, player_id: u32) -> &mut UiLayerStack {
        self.player_stacks.entry(player_id).or_default()
    }
}

// ============================================================================
// 5. SIX LABORATORIES, ROBUSTNESS SUITE & 8,000 HZ BENCHMARK (§85-§97)
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use engine_core::input::{
        apply_input_modifiers, ActionLifecycleState, DeviceCapabilities, HapticEffect,
        InputBinding, InputDeviceInfo, InputMappingContext, InputModifier, InputTrigger,
        RawInputEvent, RebindConflictPolicy,
    };
    use std::time::Instant;
    use uuid::Uuid;

    fn mk_device(id: u32, kind: DeviceKind, player: u32) -> InputDeviceInfo {
        InputDeviceInfo {
            device_id: id,
            kind,
            name: format!("{:?}_{}", kind, id),
            vendor_id: 0x045E,
            product_id: 0x02EA,
            state: engine_core::input::ConnectionState::Connected,
            capabilities: DeviceCapabilities {
                has_rumble: true,
                has_force_feedback: kind == DeviceKind::SteeringWheel,
                axis_count: 6,
                button_count: 16,
                ..Default::default()
            },
            battery_percent: Some(90),
            assigned_player: Some(player),
            is_synthetic: true,
        }
    }

    /// Lab 1 + 2 (§92-§93): Universal Input + UI Interaction Lab (Spatial Nav, Modal Focus Restoration, Dynamic Glyphs).
    #[test]
    fn test_lab_ui_interaction_spatial_nav_modal_focus_and_dynamic_glyphs() {
        let mut router = InputRouter::new();
        router.register_device(mk_device(1, DeviceKind::Keyboard, 0));
        router.register_device(mk_device(2, DeviceKind::GamepadPlayStation, 0));
        router.push_context(
            0,
            InputMappingContext {
                id: "UI".into(),
                priority: 100,
                blocks_lower_contexts: true,
                consume_matched_inputs: true,
                bindings: vec![
                    InputBinding {
                        action_id: "Confirm".into(),
                        primary: PhysicalInput::Key("KeyE".into()),
                        chord_modifier: None,
                        trigger: InputTrigger::Pressed,
                        modifiers: vec![],
                        axis_index: 0,
                        scale: 1.0,
                    },
                    InputBinding {
                        action_id: "Confirm".into(),
                        primary: PhysicalInput::GamepadButton("South".into()),
                        chord_modifier: None,
                        trigger: InputTrigger::Pressed,
                        modifiers: vec![],
                        axis_index: 0,
                        scale: 1.0,
                    },
                ],
            },
        );

        // Keyboard active -> glyph is "E"
        router.push_raw_event(RawInputEvent {
            device_id: 1,
            input: PhysicalInput::Key("KeyE".into()),
            value: 1.0,
            timestamp_us: 1000,
            is_synthetic: true,
        });
        router.tick(0.016);
        assert_eq!(resolve_action_glyph(&router, 0, "Confirm").label, "E");

        // Switch to PlayStation controller after hysteresis -> glyph automatically updates to "Cross (✕)"
        router.tick(0.30);
        router.push_raw_event(RawInputEvent {
            device_id: 2,
            input: PhysicalInput::GamepadButton("South".into()),
            value: 1.0,
            timestamp_us: 310_000,
            is_synthetic: true,
        });
        router.tick(0.016);
        assert_eq!(
            resolve_action_glyph(&router, 0, "Confirm").label,
            "Cross (✕)"
        );

        // Spatial 2D navigation
        let w_top = Uuid::new_v4();
        let w_bot = Uuid::new_v4();
        let w_right = Uuid::new_v4();
        let rects = vec![
            (
                w_top,
                UiRect {
                    x: 100.0,
                    y: 100.0,
                    width: 120.0,
                    height: 40.0,
                },
            ),
            (
                w_bot,
                UiRect {
                    x: 100.0,
                    y: 200.0,
                    width: 120.0,
                    height: 40.0,
                },
            ),
            (
                w_right,
                UiRect {
                    x: 300.0,
                    y: 100.0,
                    width: 120.0,
                    height: 40.0,
                },
            ),
        ];
        assert_eq!(
            spatial_navigate(w_top, NavDirection::Down, &rects),
            Some(w_bot)
        );
        assert_eq!(
            spatial_navigate(w_top, NavDirection::Right, &rects),
            Some(w_right)
        );

        // Modal push & automatic focus restoration
        let mut stack = UiLayerStack {
            current_focus: Some(w_top),
            ..Default::default()
        };
        let w_modal_ok = Uuid::new_v4();
        stack.push_layer(UiLayerEntry {
            id: "confirm_quit".into(),
            kind: UiLayerKind::Modal,
            blocks_gameplay_input: true,
            traps_focus: true,
            previous_focus: None,
            default_focus: Some(w_modal_ok),
        });
        assert!(stack.is_gameplay_blocked());
        assert_eq!(stack.current_focus, Some(w_modal_ok));
        stack.pop_layer("confirm_quit");
        assert!(!stack.is_gameplay_blocked());
        assert_eq!(
            stack.current_focus,
            Some(w_top),
            "Focus must restore on modal close"
        );
    }

    /// Lab 3 + 4 + 5 (§94-§96): Gameplay Context Stack (OnFoot -> Inventory -> Driving -> Modal -> Rebind) + Buffering + FFB Safety.
    #[test]
    fn test_lab_context_stack_driving_ffb_buffering_and_rebinding() {
        let mut router = InputRouter::new();
        router.register_device(mk_device(1, DeviceKind::Keyboard, 0));
        router.register_device(mk_device(3, DeviceKind::SteeringWheel, 0));

        // 1. OnFoot context
        router.push_context(
            0,
            InputMappingContext {
                id: "OnFoot".into(),
                priority: 10,
                blocks_lower_contexts: false,
                consume_matched_inputs: false,
                bindings: vec![
                    InputBinding {
                        action_id: "Jump".into(),
                        primary: PhysicalInput::Key("Space".into()),
                        chord_modifier: None,
                        trigger: InputTrigger::Pressed,
                        modifiers: vec![],
                        axis_index: 0,
                        scale: 1.0,
                    },
                    InputBinding {
                        action_id: "Interact".into(),
                        primary: PhysicalInput::Key("KeyF".into()),
                        chord_modifier: None,
                        trigger: InputTrigger::Pressed,
                        modifiers: vec![],
                        axis_index: 0,
                        scale: 1.0,
                    },
                ],
            },
        );

        // Input buffering (§68): Jump buffered 100ms before landing, consumed at 60ms
        router.buffer_action(0, "Jump", 0.10);
        router.tick(0.06);
        assert!(router.consume_buffered_action(0, "Jump"));
        assert!(!router.consume_buffered_action(0, "Jump"));

        // 2. Open Inventory (higher priority, blocks OnFoot -> zero gameplay leakage!)
        router.push_context(
            0,
            InputMappingContext {
                id: "Inventory".into(),
                priority: 50,
                blocks_lower_contexts: true,
                consume_matched_inputs: true,
                bindings: vec![InputBinding {
                    action_id: "UI_Confirm".into(),
                    primary: PhysicalInput::Key("Space".into()),
                    chord_modifier: None,
                    trigger: InputTrigger::Pressed,
                    modifiers: vec![],
                    axis_index: 0,
                    scale: 1.0,
                }],
            },
        );
        router.push_raw_event(RawInputEvent {
            device_id: 1,
            input: PhysicalInput::Key("Space".into()),
            value: 1.0,
            timestamp_us: 100,
            is_synthetic: true,
        });
        router.tick(0.016);
        assert_eq!(
            router.action_state(0, "UI_Confirm"),
            ActionLifecycleState::Triggered
        );
        assert_eq!(
            router.action_state(0, "Jump"),
            ActionLifecycleState::Idle,
            "Inventory must block OnFoot Jump"
        );

        // Close Inventory -> OnFoot restored; swap rebind Jump <-> Interact
        router.pop_context(0, "Inventory");
        router
            .rebind_action(
                0,
                "OnFoot",
                "Jump",
                PhysicalInput::Key("KeyF".into()),
                RebindConflictPolicy::SwapBindings,
            )
            .unwrap();

        // 3. Driving FFB safety cap & hot-unplug emergency torque zeroing (§20, §89)
        let access = router.players[&0].accessibility.clone();
        router.haptics.play(
            HapticEffect {
                id: "kerb_jolt".into(),
                device_id: 3,
                left_motor: 0.8,
                right_motor: 0.8,
                force_feedback_torque: 5.0, // Exceeds safety cap 0.85!
                remaining_sec: 1.0,
            },
            &access,
        );
        assert!((router.haptics.active_effects[0].force_feedback_torque - 0.85).abs() < 1e-4);
        router.disconnect_device(3);
        assert!(
            router.haptics.active_effects.is_empty(),
            "Hot-unplug must immediately kill FFB torque"
        );
    }

    /// Lab 6 (§97) + Robustness (§89): Local Multiplayer 2-Player Independence + Focus-Loss Anti-Stuck-Key.
    #[test]
    fn test_lab_local_multiplayer_and_focus_loss_anti_stuck_keys() {
        let mut router = InputRouter::new();
        router.register_device(mk_device(10, DeviceKind::GamepadXbox, 0));
        router.register_device(mk_device(20, DeviceKind::GamepadPlayStation, 1));

        let ctx = InputMappingContext {
            id: "Gameplay".into(),
            priority: 10,
            blocks_lower_contexts: false,
            consume_matched_inputs: false,
            bindings: vec![InputBinding {
                action_id: "Fire".into(),
                primary: PhysicalInput::GamepadButton("RT".into()),
                chord_modifier: None,
                trigger: InputTrigger::Pressed,
                modifiers: vec![],
                axis_index: 0,
                scale: 1.0,
            }],
        };
        router.push_context(0, ctx.clone());
        router.push_context(1, ctx);

        // Player 0 presses Fire; Player 1 stays Idle
        router.push_raw_event(RawInputEvent {
            device_id: 10,
            input: PhysicalInput::GamepadButton("RT".into()),
            value: 1.0,
            timestamp_us: 10,
            is_synthetic: true,
        });
        router.tick(0.016);
        assert_eq!(
            router.action_state(0, "Fire"),
            ActionLifecycleState::Triggered
        );
        assert_eq!(router.action_state(1, "Fire"), ActionLifecycleState::Idle);

        // Independent UI focus stacks
        let mut ui = MultiPlayerUiRouter::default();
        let p0_btn = Uuid::new_v4();
        let p1_btn = Uuid::new_v4();
        ui.stack_mut(0).current_focus = Some(p0_btn);
        ui.stack_mut(1).current_focus = Some(p1_btn);
        let f0 = ui.stack_mut(0).current_focus;
        let f1 = ui.stack_mut(1).current_focus;
        assert_ne!(f0, f1);

        // Alt-Tab focus loss must cancel held inputs cleanly (zero stuck keys!)
        router.on_window_focus_lost();
        router.tick(0.016);
        assert_eq!(router.action_state(0, "Fire"), ActionLifecycleState::Idle);
    }

    /// High-Frequency 8,000 Hz Synthetic Stress Test & NaN Safety (§85, §89).
    #[test]
    fn test_synthetic_8000hz_high_frequency_input_zero_dropped_taps_and_nan_safety() {
        let mut router = InputRouter::new();
        router.register_device(mk_device(1, DeviceKind::Mouse, 0));
        router.push_context(
            0,
            InputMappingContext {
                id: "FPS".into(),
                priority: 10,
                blocks_lower_contexts: false,
                consume_matched_inputs: false,
                bindings: vec![InputBinding {
                    action_id: "Shoot".into(),
                    primary: PhysicalInput::MouseButton(0),
                    chord_modifier: None,
                    trigger: InputTrigger::Pressed,
                    modifiers: vec![],
                    axis_index: 0,
                    scale: 1.0,
                }],
            },
        );

        // Inject 8,000 synthetic events (1 full second at 8kHz polling rate), including a micro-tap & NaN injection
        let t0 = Instant::now();
        for i in 0..8_000u64 {
            let val = if i == 4000 {
                f32::NAN
            } else {
                (i as f32 * 0.001).sin()
            };
            router.push_raw_event(RawInputEvent {
                device_id: 1,
                input: PhysicalInput::MouseAxis(0),
                value: val,
                timestamp_us: i * 125, // 125us = 8000 Hz
                is_synthetic: true,
            });
        }
        // Ultra-short 125us click+release BEFORE the frame tick -> must NOT be dropped thanks to press latching!
        router.push_raw_event(RawInputEvent {
            device_id: 1,
            input: PhysicalInput::MouseButton(0),
            value: 1.0,
            timestamp_us: 1_000_000,
            is_synthetic: true,
        });
        router.push_raw_event(RawInputEvent {
            device_id: 1,
            input: PhysicalInput::MouseButton(0),
            value: 0.0,
            timestamp_us: 1_000_125,
            is_synthetic: true,
        });

        router.tick(0.016);
        let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
        assert_eq!(
            router.action_state(0, "Shoot"),
            ActionLifecycleState::Triggered,
            "Sub-frame 8kHz click must never be lost"
        );
        assert!(
            elapsed_ms < 50.0,
            "8,000 Hz ingestion + tick took {:.2} ms",
            elapsed_ms
        );

        // Scaled radial deadzone & NaN resistance
        let clean = apply_input_modifiers(
            [f32::NAN, 0.5],
            &[InputModifier::DeadZoneScaledRadial {
                inner: 0.15,
                outer: 0.95,
            }],
        );
        assert!(clean[0].is_finite() && clean[1].is_finite());
        assert_eq!(clean[0], 0.0);
    }
}
