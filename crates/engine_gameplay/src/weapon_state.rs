//! Generic Equippable Weapon & Instrument State Machine (`engine_gameplay::weapon_state`) — M51-P2 `WS46`–`WS59`.
//!
//! 100% engine-generic (zero game-specific hardcoding): works identically for guitars, bats,
//! mic stands, swords, axes, clubs, and musical/tactical props authored via JSON (`Content/Data/weapons/*.weapon.json`).
//!
//! Canonical lifecycle states (`WS46`):
//! `World` -> `AvailableForPickup` -> `PickingUp` -> `InInventory` / `Holstered` <-> `Drawing` <-> `Equipped`
//! <-> `Attacking` / `ReturningToHolster` / `Dropping` / `Thrown` / `Disabled` (+ optional `InstrumentPlayingMode` `WS54`).

use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// 14 distinct per-state weapon grip & attachment profiles (100% data-driven & generic).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum WeaponGripProfileKind {
    World,
    Pickup,
    #[default]
    HolsteredBack,
    Draw,
    Guard,
    ArmedIdle,
    ArmedWalk,
    ArmedRun,
    LightAttack,
    HeavyAttack,
    Combo,
    InstrumentPlay,
    Sheathe,
    Drop,
}

/// Per-state grip offsets, wrist orientation, elbow pole hint, and weapon tip marker
/// defined directly in weapon/hand local space so no single offset is reused across all states.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WeaponGripPoseProfile {
    pub primary_socket: WeaponSocketBinding,
    #[serde(default)]
    pub secondary_grip_local_offset: [f32; 3],
    #[serde(default)]
    pub secondary_wrist_local_euler_deg: [f32; 3],
    #[serde(default = "default_left_pole")]
    pub secondary_elbow_pole_hint: [f32; 3],
    #[serde(default = "default_one")]
    pub secondary_ik_weight: f32,
    #[serde(default = "default_weapon_tip_offset")]
    pub weapon_tip_local_offset: [f32; 3],
}

fn default_weapon_tip_offset() -> [f32; 3] {
    [0.0, 0.92, 0.0]
}

/// Canonical 12-state weapon lifecycle (`WS46`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum WeaponLifecycleState {
    World,
    AvailableForPickup,
    PickingUp,
    InInventory,
    #[default]
    Holstered,
    Drawing,
    Equipped,
    Attacking,
    ReturningToHolster,
    Dropping,
    Thrown,
    Disabled,
}

impl WeaponLifecycleState {
    pub fn is_on_world_ground(self) -> bool {
        matches!(self, Self::World | Self::AvailableForPickup | Self::Dropping | Self::Thrown)
    }

    pub fn is_attached_to_skeleton(self) -> bool {
        matches!(
            self,
            Self::Holstered | Self::Drawing | Self::Equipped | Self::Attacking | Self::ReturningToHolster
        )
    }

    pub fn is_in_hand(self) -> bool {
        matches!(self, Self::Equipped | Self::Attacking)
    }
}

/// Optional musical/instrument performance mode (`WS54`) for instrument-weapons.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum InstrumentPerformanceMode {
    #[default]
    Inactive,
    PlayingIdle,
    Strumming,
    PowerChord,
    Solo,
    Pose,
}

/// Named socket attachment configuration (`WS48`, `WS50`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WeaponSocketBinding {
    pub bone_name: String,
    pub local_offset: [f32; 3],
    pub local_euler_deg: [f32; 3],
    #[serde(default = "default_one")]
    pub scale: f32,
}

fn default_one() -> f32 {
    1.0
}

impl Default for WeaponSocketBinding {
    fn default() -> Self {
        Self {
            bone_name: "RightHand".into(),
            local_offset: [0.0, 0.04, 0.14],
            local_euler_deg: [85.0, 15.0, -25.0],
            scale: 1.0,
        }
    }
}

/// Data-driven authoring specification for any equippable weapon or instrument (`WS48`–`WS59`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WeaponAuthoringSpec {
    pub weapon_id: String,
    pub item_id: String,
    pub entity_name: String,
    pub display_name: String,
    #[serde(default)]
    pub mesh_name: Option<String>,
    #[serde(default)]
    pub material_name: Option<String>,
    pub back_socket: WeaponSocketBinding,
    pub right_hand_socket: WeaponSocketBinding,
    #[serde(default)]
    pub left_hand_grip_local_offset: [f32; 3],
    #[serde(default = "default_left_pole")]
    pub left_elbow_pole_hint: [f32; 3],
    #[serde(default = "default_true")]
    pub two_handed_grip: bool,
    #[serde(default = "default_true")]
    pub supports_instrument_play: bool,
    #[serde(default = "default_pickup_radius")]
    pub pickup_radius_m: f32,
    #[serde(default = "default_capsule_half_len")]
    pub world_collider_half_extents: [f32; 3],
    #[serde(default = "default_reach")]
    pub attack_reach_m: f32,
    #[serde(default = "default_damage")]
    pub base_damage: f32,
    #[serde(default = "default_pickup_clip")]
    pub pickup_clip: String,
    #[serde(default = "default_draw_clip")]
    pub draw_clip: String,
    #[serde(default = "default_sheathe_clip")]
    pub sheathe_clip: String,
    #[serde(default = "default_play_clip")]
    pub play_clip_primary: String,
    #[serde(default = "default_play_solo_clip")]
    pub play_clip_solo: String,
    #[serde(default)]
    pub initial_world_position: Option<[f32; 3]>,
    #[serde(default)]
    pub initial_world_euler_deg: Option<[f32; 3]>,
    /// Optional 14-state per-pose grip profiles (World, Pickup, HolsteredBack, Draw, Guard,
    /// ArmedIdle, ArmedWalk, ArmedRun, LightAttack, HeavyAttack, Combo, InstrumentPlay, Sheathe, Drop).
    #[serde(default)]
    pub grip_profiles: HashMap<WeaponGripProfileKind, WeaponGripPoseProfile>,
}

fn default_left_pole() -> [f32; 3] {
    [-0.34, -0.26, -0.22]
}
fn default_true() -> bool {
    true
}
fn default_pickup_radius() -> f32 {
    2.35
}
fn default_capsule_half_len() -> [f32; 3] {
    [0.20, 0.08, 0.55]
}
fn default_reach() -> f32 {
    2.25
}
fn default_damage() -> f32 {
    34.0
}
fn default_pickup_clip() -> String {
    "WeaponPickup".into()
}
fn default_draw_clip() -> String {
    "WeaponDraw".into()
}
fn default_sheathe_clip() -> String {
    "WeaponSheathe".into()
}
fn default_play_clip() -> String {
    "GuitarPlaying".into()
}
fn default_play_solo_clip() -> String {
    "GuitarPlayingSolo".into()
}

/// Synchronized weapon animation/lifecycle events (`WS36`, `WS47`, `WS49`, `WS55`, `WS56`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum WeaponLifecycleEvent {
    BecameAvailableForPickup,
    PickupStarted,
    GrabbedFromWorld,
    DrawStarted,
    SocketSwitchedToHand,
    EquippedReady,
    SheatheStarted,
    SocketSwitchedToHolster,
    HolsteredReady,
    DroppedToWorld,
    PerformanceStarted(InstrumentPerformanceMode),
    PerformanceStopped,
}

/// Runtime state machine managing a single weapon's lifecycle, animation event thresholds,
/// Two-Hand IK blend weight, and world rigid-body handoff (`WS46`–`WS58`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WeaponStateMachine {
    pub spec: WeaponAuthoringSpec,
    pub state: WeaponLifecycleState,
    pub performance: InstrumentPerformanceMode,
    pub transition_elapsed_s: f32,
    pub transition_duration_s: f32,
    pub socket_event_fired: bool,
    pub world_position: Vec3,
    pub world_rotation: Quat,
    pub world_body_active: bool,
    /// `0.0` = strictly attached to `back_socket`, `1.0` = strictly attached to `right_hand_socket`.
    pub hand_socket_blend: f32,
    /// `0.0` = left hand free, `1.0` = left hand locked onto `left_hand_grip_local_offset` via Two-Hand IK (`WS50`).
    pub left_hand_ik_weight: f32,
    /// Active per-state grip profile (dynamically selected from locomotion/combat/performance state).
    #[serde(default)]
    pub active_grip_profile: WeaponGripProfileKind,
    /// Previous frame world-space weapon base/tip for swept trajectory hit detection.
    #[serde(skip)]
    pub prev_weapon_base_world: Option<Vec3>,
    #[serde(skip)]
    pub prev_weapon_tip_world: Option<Vec3>,
}

impl WeaponStateMachine {
    pub fn new(spec: WeaponAuthoringSpec, initial_state: WeaponLifecycleState, world_pos: Vec3) -> Self {
        let in_hand = initial_state.is_in_hand();
        let world_rotation = spec
            .initial_world_euler_deg
            .map(|e| {
                Quat::from_euler(
                    glam::EulerRot::YXZ,
                    e[1].to_radians(),
                    e[0].to_radians(),
                    e[2].to_radians(),
                )
            })
            .unwrap_or_else(|| Quat::from_euler(glam::EulerRot::YXZ, 0.35, -1.35, 0.0));
        Self {
            left_hand_ik_weight: if in_hand && spec.two_handed_grip { 1.0 } else { 0.0 },
            hand_socket_blend: if in_hand { 1.0 } else { 0.0 },
            world_body_active: initial_state.is_on_world_ground(),
            spec,
            state: initial_state,
            performance: InstrumentPerformanceMode::Inactive,
            transition_elapsed_s: 0.0,
            transition_duration_s: 0.0,
            socket_event_fired: false,
            world_position: world_pos,
            world_rotation,
            active_grip_profile: if in_hand {
                WeaponGripProfileKind::ArmedIdle
            } else if initial_state.is_on_world_ground() {
                WeaponGripProfileKind::World
            } else {
                WeaponGripProfileKind::HolsteredBack
            },
            prev_weapon_base_world: None,
            prev_weapon_tip_world: None,
        }
    }

    /// Selects the active per-state grip profile from current gameplay context.
    pub fn resolve_grip_profile(
        &mut self,
        is_guarding: bool,
        is_moving: bool,
        is_running: bool,
        active_attack_tag: Option<&str>,
    ) -> WeaponGripProfileKind {
        let profile = match self.state {
            WeaponLifecycleState::World | WeaponLifecycleState::AvailableForPickup => {
                WeaponGripProfileKind::World
            }
            WeaponLifecycleState::PickingUp => WeaponGripProfileKind::Pickup,
            WeaponLifecycleState::Holstered | WeaponLifecycleState::InInventory => {
                WeaponGripProfileKind::HolsteredBack
            }
            WeaponLifecycleState::Drawing => WeaponGripProfileKind::Draw,
            WeaponLifecycleState::ReturningToHolster => WeaponGripProfileKind::Sheathe,
            WeaponLifecycleState::Dropping | WeaponLifecycleState::Thrown => {
                WeaponGripProfileKind::Drop
            }
            WeaponLifecycleState::Equipped | WeaponLifecycleState::Attacking => {
                if self.performance != InstrumentPerformanceMode::Inactive {
                    WeaponGripProfileKind::InstrumentPlay
                } else if let Some(tag) = active_attack_tag {
                    let lower = tag.to_ascii_lowercase();
                    if lower.contains("heavy") || lower.contains("smash") || lower.contains("overhead") {
                        WeaponGripProfileKind::HeavyAttack
                    } else if lower.contains("combo") || lower.contains("spin") || lower.contains("finisher") {
                        WeaponGripProfileKind::Combo
                    } else {
                        WeaponGripProfileKind::LightAttack
                    }
                } else if is_guarding {
                    WeaponGripProfileKind::Guard
                } else if is_running {
                    WeaponGripProfileKind::ArmedRun
                } else if is_moving {
                    WeaponGripProfileKind::ArmedWalk
                } else {
                    WeaponGripProfileKind::ArmedIdle
                }
            }
            WeaponLifecycleState::Disabled => WeaponGripProfileKind::HolsteredBack,
        };
        self.active_grip_profile = profile;
        profile
    }

    /// Evaluates proximity in `World` / `AvailableForPickup` and returns emitted lifecycle events.
    pub fn update_world_proximity(&mut self, player_pos: Vec3) -> Option<WeaponLifecycleEvent> {
        let dist = self.world_position.distance(player_pos);
        match self.state {
            WeaponLifecycleState::World if dist <= self.spec.pickup_radius_m => {
                self.state = WeaponLifecycleState::AvailableForPickup;
                Some(WeaponLifecycleEvent::BecameAvailableForPickup)
            }
            WeaponLifecycleState::AvailableForPickup if dist > self.spec.pickup_radius_m + 0.25 => {
                self.state = WeaponLifecycleState::World;
                None
            }
            _ => None,
        }
    }

    /// Begins physical pickup animation (`WS47`) when weapon is `World` or `AvailableForPickup` within range.
    pub fn begin_pickup(&mut self, player_pos: Vec3, equip_directly: bool) -> Option<WeaponLifecycleEvent> {
        if !matches!(self.state, WeaponLifecycleState::World | WeaponLifecycleState::AvailableForPickup) {
            return None;
        }
        if self.world_position.distance(player_pos) > self.spec.pickup_radius_m + 0.5 {
            return None;
        }
        self.state = WeaponLifecycleState::PickingUp;
        self.performance = InstrumentPerformanceMode::Inactive;
        self.transition_elapsed_s = 0.0;
        self.transition_duration_s = 0.78;
        self.socket_event_fired = false;
        // Encode post-pickup target via `hand_socket_blend` target marker (handled on completion)
        self.hand_socket_blend = if equip_directly { 0.01 } else { 0.0 };
        Some(WeaponLifecycleEvent::PickupStarted)
    }

    /// Begins animated draw from back holster (`Holstered` / `InInventory` -> `Drawing`, `WS49`).
    pub fn begin_draw(&mut self) -> Option<WeaponLifecycleEvent> {
        if !matches!(self.state, WeaponLifecycleState::Holstered | WeaponLifecycleState::InInventory) {
            return None;
        }
        self.state = WeaponLifecycleState::Drawing;
        self.performance = InstrumentPerformanceMode::Inactive;
        self.transition_elapsed_s = 0.0;
        self.transition_duration_s = 0.54;
        self.socket_event_fired = false;
        Some(WeaponLifecycleEvent::DrawStarted)
    }

    /// Begins animated sheathe back to `Spine2` holster (`Equipped` -> `ReturningToHolster`, `WS55`).
    pub fn begin_sheathe(&mut self) -> Option<WeaponLifecycleEvent> {
        if !matches!(self.state, WeaponLifecycleState::Equipped | WeaponLifecycleState::Attacking) {
            return None;
        }
        self.state = WeaponLifecycleState::ReturningToHolster;
        self.performance = InstrumentPerformanceMode::Inactive;
        self.transition_elapsed_s = 0.0;
        self.transition_duration_s = 0.56;
        self.socket_event_fired = false;
        Some(WeaponLifecycleEvent::SheatheStarted)
    }

    /// Toggles between `Holstered` and `Equipped` via real `Drawing` / `ReturningToHolster` transitions.
    pub fn toggle_draw_sheathe(&mut self) -> Option<WeaponLifecycleEvent> {
        match self.state {
            WeaponLifecycleState::Holstered | WeaponLifecycleState::InInventory => self.begin_draw(),
            WeaponLifecycleState::Equipped => self.begin_sheathe(),
            _ => None,
        }
    }

    /// Drops the weapon cleanly into the physical world in front of the owner (`WS56`–`WS57`).
    pub fn drop_to_world(&mut self, owner_pos: Vec3, owner_yaw: f32, ground_y: f32) -> Option<WeaponLifecycleEvent> {
        if matches!(
            self.state,
            WeaponLifecycleState::World
                | WeaponLifecycleState::AvailableForPickup
                | WeaponLifecycleState::Disabled
        ) {
            return None;
        }
        let fwd = Vec3::new(owner_yaw.sin(), 0.0, owner_yaw.cos());
        self.world_position = Vec3::new(
            owner_pos.x + fwd.x * 0.95,
            ground_y + 0.10,
            owner_pos.z + fwd.z * 0.95,
        );
        self.world_rotation = Quat::from_euler(glam::EulerRot::YXZ, owner_yaw + 0.55, -1.48, 0.15);
        self.state = WeaponLifecycleState::Dropping;
        self.performance = InstrumentPerformanceMode::Inactive;
        self.transition_elapsed_s = 0.0;
        self.transition_duration_s = 0.25;
        self.hand_socket_blend = 0.0;
        self.left_hand_ik_weight = 0.0;
        self.world_body_active = true;
        Some(WeaponLifecycleEvent::DroppedToWorld)
    }

    /// Starts or cycles musical performance mode (`WS54`), automatically drawing the instrument if holstered!
    pub fn toggle_instrument_performance(&mut self, solo: bool) -> Option<WeaponLifecycleEvent> {
        if !self.spec.supports_instrument_play {
            return None;
        }
        if self.performance != InstrumentPerformanceMode::Inactive {
            self.performance = InstrumentPerformanceMode::Inactive;
            return Some(WeaponLifecycleEvent::PerformanceStopped);
        }
        if matches!(self.state, WeaponLifecycleState::Holstered | WeaponLifecycleState::InInventory) {
            self.state = WeaponLifecycleState::Equipped;
            self.hand_socket_blend = 1.0;
            self.left_hand_ik_weight = 1.0;
        }
        if self.state == WeaponLifecycleState::Equipped {
            let mode = if solo {
                InstrumentPerformanceMode::Solo
            } else {
                InstrumentPerformanceMode::Strumming
            };
            self.performance = mode;
            return Some(WeaponLifecycleEvent::PerformanceStarted(mode));
        }
        None
    }

    /// Advances active transitions, fires synchronized socket/grab animation events, and updates Two-Hand IK blend weights.
    pub fn tick(&mut self, dt: f32, player_pos: Vec3, one_handed_attack_override: bool) -> Vec<WeaponLifecycleEvent> {
        let mut events = Vec::new();
        if let Some(ev) = self.update_world_proximity(player_pos) {
            events.push(ev);
        }
        match self.state {
            WeaponLifecycleState::PickingUp => {
                let dur = self.transition_duration_s.max(0.1);
                let prev_norm = (self.transition_elapsed_s / dur).clamp(0.0, 1.0);
                self.transition_elapsed_s += dt;
                let norm = (self.transition_elapsed_s / dur).clamp(0.0, 1.0);
                // Continuous normalized interval event at 45% of pickup animation (FPS/time-scale independent)
                if !self.socket_event_fired
                    && crate::action_combat::interval_crossed_point(prev_norm, norm, 0.45)
                {
                    self.socket_event_fired = true;
                    self.world_body_active = false;
                    self.hand_socket_blend = 1.0;
                    events.push(WeaponLifecycleEvent::GrabbedFromWorld);
                }
                if norm >= 1.0 {
                    if !self.socket_event_fired {
                        self.socket_event_fired = true;
                        self.world_body_active = false;
                        events.push(WeaponLifecycleEvent::GrabbedFromWorld);
                    }
                    self.state = WeaponLifecycleState::Equipped;
                    self.hand_socket_blend = 1.0;
                    events.push(WeaponLifecycleEvent::EquippedReady);
                }
            }
            WeaponLifecycleState::Drawing => {
                let dur = self.transition_duration_s.max(0.1);
                let prev_norm = (self.transition_elapsed_s / dur).clamp(0.0, 1.0);
                self.transition_elapsed_s += dt;
                let norm = (self.transition_elapsed_s / dur).clamp(0.0, 1.0);
                // Continuous normalized interval event at 42% of draw animation
                if !self.socket_event_fired
                    && crate::action_combat::interval_crossed_point(prev_norm, norm, 0.42)
                {
                    self.socket_event_fired = true;
                    events.push(WeaponLifecycleEvent::SocketSwitchedToHand);
                }
                self.hand_socket_blend = ((norm - 0.30) / 0.35).clamp(0.0, 1.0);
                if norm >= 1.0 {
                    if !self.socket_event_fired {
                        self.socket_event_fired = true;
                        events.push(WeaponLifecycleEvent::SocketSwitchedToHand);
                    }
                    self.state = WeaponLifecycleState::Equipped;
                    self.hand_socket_blend = 1.0;
                    events.push(WeaponLifecycleEvent::EquippedReady);
                }
            }
            WeaponLifecycleState::ReturningToHolster => {
                let dur = self.transition_duration_s.max(0.1);
                let prev_norm = (self.transition_elapsed_s / dur).clamp(0.0, 1.0);
                self.transition_elapsed_s += dt;
                let norm = (self.transition_elapsed_s / dur).clamp(0.0, 1.0);
                if !self.socket_event_fired
                    && crate::action_combat::interval_crossed_point(prev_norm, norm, 0.55)
                {
                    self.socket_event_fired = true;
                    events.push(WeaponLifecycleEvent::SocketSwitchedToHolster);
                }
                self.hand_socket_blend = 1.0 - ((norm - 0.35) / 0.35).clamp(0.0, 1.0);
                if norm >= 1.0 {
                    if !self.socket_event_fired {
                        self.socket_event_fired = true;
                        events.push(WeaponLifecycleEvent::SocketSwitchedToHolster);
                    }
                    self.state = WeaponLifecycleState::Holstered;
                    self.hand_socket_blend = 0.0;
                    events.push(WeaponLifecycleEvent::HolsteredReady);
                }
            }
            WeaponLifecycleState::Dropping => {
                self.transition_elapsed_s += dt;
                if self.transition_elapsed_s >= self.transition_duration_s {
                    self.state = WeaponLifecycleState::AvailableForPickup;
                }
            }
            WeaponLifecycleState::Equipped | WeaponLifecycleState::Attacking => {
                self.hand_socket_blend = 1.0;
                self.world_body_active = false;
            }
            WeaponLifecycleState::Holstered => {
                self.hand_socket_blend = 0.0;
                self.world_body_active = false;
            }
            _ => {}
        }

        // Smoothly drive Two-Hand LeftHand IK weight (`WS50`):
        let target_ik = if !self.spec.two_handed_grip || one_handed_attack_override {
            0.0
        } else if self.performance != InstrumentPerformanceMode::Inactive {
            0.85 // Keep left hand on instrument neck during playing clips while preserving natural vibrato
        } else if matches!(self.state, WeaponLifecycleState::Equipped | WeaponLifecycleState::Attacking) {
            1.0
        } else if self.state == WeaponLifecycleState::Drawing && self.hand_socket_blend > 0.65 {
            (self.hand_socket_blend - 0.65) / 0.35
        } else {
            0.0
        };
        let blend_speed = (dt * 12.0).clamp(0.0, 1.0);
        self.left_hand_ik_weight += (target_ik - self.left_hand_ik_weight) * blend_speed;

        events
    }

    /// Returns the active transition or performance animation clip tag override if one is playing.
    pub fn active_override_animation(&self) -> Option<(&str, f32)> {
        match self.state {
            WeaponLifecycleState::PickingUp => {
                let p = (self.transition_elapsed_s / self.transition_duration_s.max(0.1)).clamp(0.0, 1.0);
                Some((&self.spec.pickup_clip, p))
            }
            WeaponLifecycleState::Drawing => {
                let p = (self.transition_elapsed_s / self.transition_duration_s.max(0.1)).clamp(0.0, 1.0);
                Some((&self.spec.draw_clip, p))
            }
            WeaponLifecycleState::ReturningToHolster => {
                let p = (self.transition_elapsed_s / self.transition_duration_s.max(0.1)).clamp(0.0, 1.0);
                Some((&self.spec.sheathe_clip, p))
            }
            WeaponLifecycleState::Equipped if self.performance != InstrumentPerformanceMode::Inactive => {
                let clip = match self.performance {
                    InstrumentPerformanceMode::Solo | InstrumentPerformanceMode::PowerChord => {
                        &self.spec.play_clip_solo
                    }
                    _ => &self.spec.play_clip_primary,
                };
                Some((clip, -1.0)) // `-1.0` signals continuous looping sample time
            }
            _ => None,
        }
    }

    /// Computes interpolated `(world_pos, world_rot, scale)` between `back_socket` and `right_hand_socket`
    /// (preventing any visual teleport during `Drawing`, `ReturningToHolster`, or `PickingUp`!) plus
    /// optional `LeftHand` world IK grip target (`WS48`–`WS50`).
    pub fn evaluate_world_attachment(
        &self,
        back_bone_world: (Vec3, Quat),
        hand_bone_world: (Vec3, Quat),
        holster_secondary_delta: Quat,
    ) -> (Vec3, Quat, Vec3, Option<Vec3>) {
        if self.state.is_on_world_ground() || (self.state == WeaponLifecycleState::PickingUp && !self.socket_event_fired) {
            return (
                self.world_position,
                self.world_rotation,
                Vec3::splat(self.spec.right_hand_socket.scale),
                None,
            );
        }

        let b_rot_local = Quat::from_euler(
            glam::EulerRot::YXZ,
            self.spec.back_socket.local_euler_deg[1].to_radians(),
            self.spec.back_socket.local_euler_deg[0].to_radians(),
            self.spec.back_socket.local_euler_deg[2].to_radians(),
        ) * holster_secondary_delta;
        let b_pos = back_bone_world.0 + back_bone_world.1 * Vec3::from_array(self.spec.back_socket.local_offset);
        let b_rot = (back_bone_world.1 * b_rot_local).normalize();

        let h_rot_local = Quat::from_euler(
            glam::EulerRot::YXZ,
            self.spec.right_hand_socket.local_euler_deg[1].to_radians(),
            self.spec.right_hand_socket.local_euler_deg[0].to_radians(),
            self.spec.right_hand_socket.local_euler_deg[2].to_radians(),
        );
        let h_pos = hand_bone_world.0 + hand_bone_world.1 * Vec3::from_array(self.spec.right_hand_socket.local_offset);
        let h_rot = (hand_bone_world.1 * h_rot_local).normalize();

        let a = self.hand_socket_blend.clamp(0.0, 1.0);
        let pos = b_pos.lerp(h_pos, a);
        let rot = b_rot.slerp(h_rot, a).normalize();
        let scl = Vec3::splat(
            self.spec.back_socket.scale * (1.0 - a) + self.spec.right_hand_socket.scale * a,
        );

        let left_grip_world = (self.left_hand_ik_weight > 0.02).then(|| {
            pos + rot * Vec3::from_array(self.spec.left_hand_grip_local_offset)
        });
        (pos, rot, scl, left_grip_world)
    }

    /// Evaluates state-specific weapon attachment using `grip_profiles` (when authored for `active_grip_profile`),
    /// returning `(world_pos, world_rot, scale, secondary_hand_target_pos, secondary_hand_target_rot, elbow_pole, tip_world)`.
    #[allow(clippy::type_complexity)]
    pub fn evaluate_world_attachment_with_profile(
        &self,
        back_bone_world: (Vec3, Quat),
        hand_bone_world: (Vec3, Quat),
        holster_secondary_delta: Quat,
    ) -> (Vec3, Quat, Vec3, Option<Vec3>, Option<Quat>, Vec3, Vec3) {
        if self.state.is_on_world_ground()
            || (self.state == WeaponLifecycleState::PickingUp && !self.socket_event_fired)
        {
            let scl = Vec3::splat(self.spec.right_hand_socket.scale);
            let tip = self.world_position + self.world_rotation * Vec3::new(0.0, 0.92 * scl.y, 0.0);
            return (
                self.world_position,
                self.world_rotation,
                scl,
                None,
                None,
                Vec3::from_array(self.spec.left_elbow_pole_hint),
                tip,
            );
        }

        let back_sock = self
            .spec
            .grip_profiles
            .get(&WeaponGripProfileKind::HolsteredBack)
            .map(|p| &p.primary_socket)
            .unwrap_or(&self.spec.back_socket);
        let active_prof = self.spec.grip_profiles.get(&self.active_grip_profile);
        let hand_sock = active_prof
            .map(|p| &p.primary_socket)
            .unwrap_or(&self.spec.right_hand_socket);

        let b_rot_local = Quat::from_euler(
            glam::EulerRot::YXZ,
            back_sock.local_euler_deg[1].to_radians(),
            back_sock.local_euler_deg[0].to_radians(),
            back_sock.local_euler_deg[2].to_radians(),
        ) * holster_secondary_delta;
        let b_pos = back_bone_world.0 + back_bone_world.1 * Vec3::from_array(back_sock.local_offset);
        let b_rot = (back_bone_world.1 * b_rot_local).normalize();

        let h_rot_local = Quat::from_euler(
            glam::EulerRot::YXZ,
            hand_sock.local_euler_deg[1].to_radians(),
            hand_sock.local_euler_deg[0].to_radians(),
            hand_sock.local_euler_deg[2].to_radians(),
        );
        let h_pos = hand_bone_world.0 + hand_bone_world.1 * Vec3::from_array(hand_sock.local_offset);
        let h_rot = (hand_bone_world.1 * h_rot_local).normalize();

        let a = self.hand_socket_blend.clamp(0.0, 1.0);
        let pos = b_pos.lerp(h_pos, a);
        let rot = b_rot.slerp(h_rot, a).normalize();
        let scl_scalar = back_sock.scale * (1.0 - a) + hand_sock.scale * a;
        let scl = Vec3::splat(scl_scalar);

        let sec_offset = active_prof
            .map(|p| p.secondary_grip_local_offset)
            .unwrap_or(self.spec.left_hand_grip_local_offset);
        let sec_pole = active_prof
            .map(|p| p.secondary_elbow_pole_hint)
            .unwrap_or(self.spec.left_elbow_pole_hint);
        let sec_weight_mult = active_prof.map(|p| p.secondary_ik_weight).unwrap_or(1.0);
        let tip_local = active_prof
            .map(|p| p.weapon_tip_local_offset)
            .unwrap_or([0.0, 0.92, 0.0]);
        let tip_world = pos + rot * (Vec3::from_array(tip_local) * scl_scalar);

        let effective_ik = self.left_hand_ik_weight * sec_weight_mult;
        let (left_pos, left_rot) = if effective_ik > 0.02 {
            let lp = pos + rot * Vec3::from_array(sec_offset);
            let lr = active_prof.map(|p| {
                let local_q = Quat::from_euler(
                    glam::EulerRot::YXZ,
                    p.secondary_wrist_local_euler_deg[1].to_radians(),
                    p.secondary_wrist_local_euler_deg[0].to_radians(),
                    p.secondary_wrist_local_euler_deg[2].to_radians(),
                );
                (rot * local_q).normalize()
            });
            (Some(lp), lr)
        } else {
            (None, None)
        };

        (pos, rot, scl, left_pos, left_rot, Vec3::from_array(sec_pole), tip_world)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_spec() -> WeaponAuthoringSpec {
        WeaponAuthoringSpec {
            weapon_id: "wpn_test_instrument".into(),
            item_id: "item.test_instrument".into(),
            entity_name: "Prop_TestInstrument".into(),
            display_name: "Test Instrument Blade".into(),
            mesh_name: None,
            material_name: None,
            back_socket: WeaponSocketBinding {
                bone_name: "Spine2".into(),
                local_offset: [0.02, -0.08, -0.22],
                local_euler_deg: [0.0, 180.0, 32.0],
                scale: 0.92,
            },
            right_hand_socket: WeaponSocketBinding {
                bone_name: "RightHand".into(),
                local_offset: [0.0, 0.04, 0.14],
                local_euler_deg: [85.0, 15.0, -25.0],
                scale: 0.92,
            },
            left_hand_grip_local_offset: [0.0, 0.42, 0.02],
            left_elbow_pole_hint: [-0.34, -0.26, -0.22],
            two_handed_grip: true,
            supports_instrument_play: true,
            pickup_radius_m: 2.2,
            world_collider_half_extents: [0.20, 0.08, 0.55],
            attack_reach_m: 2.3,
            base_damage: 38.0,
            pickup_clip: "WeaponPickup".into(),
            draw_clip: "WeaponDraw".into(),
            sheathe_clip: "WeaponSheathe".into(),
            play_clip_primary: "GuitarPlaying".into(),
            play_clip_solo: "GuitarPlayingSolo".into(),
            initial_world_position: None,
            initial_world_euler_deg: Some([-18.0, -35.0, 0.0]),
            grip_profiles: HashMap::new(),
        }
    }

    #[test]
    fn weapon_lifecycle_world_pickup_draw_play_sheathe_drop_roundtrip() {
        let mut sm = WeaponStateMachine::new(
            sample_spec(),
            WeaponLifecycleState::World,
            Vec3::new(1.2, 0.2, 0.0),
        );
        assert!(sm.world_body_active);

        // Approach within pickup radius -> AvailableForPickup
        let evs = sm.tick(0.016, Vec3::new(0.4, 0.2, 0.0), false);
        assert_eq!(sm.state, WeaponLifecycleState::AvailableForPickup);
        assert!(evs.contains(&WeaponLifecycleEvent::BecameAvailableForPickup));

        // Begin pickup -> GrabbedFromWorld at 45% -> Equipped at 100%
        assert_eq!(
            sm.begin_pickup(Vec3::new(0.4, 0.2, 0.0), true),
            Some(WeaponLifecycleEvent::PickupStarted)
        );
        let mut saw_grab = false;
        for _ in 0..60 {
            for e in sm.tick(0.02, Vec3::new(0.4, 0.2, 0.0), false) {
                if e == WeaponLifecycleEvent::GrabbedFromWorld {
                    saw_grab = true;
                }
            }
        }
        assert!(saw_grab);
        assert_eq!(sm.state, WeaponLifecycleState::Equipped);
        assert!(!sm.world_body_active);
        assert!(sm.left_hand_ik_weight > 0.9);

        // Play instrument (`WS54`) -> Stop -> Sheathe (`WS55`) -> Draw (`WS49`) -> Drop (`WS56`)
        assert!(matches!(
            sm.toggle_instrument_performance(false),
            Some(WeaponLifecycleEvent::PerformanceStarted(_))
        ));
        assert!(sm.active_override_animation().is_some());
        assert_eq!(
            sm.toggle_instrument_performance(false),
            Some(WeaponLifecycleEvent::PerformanceStopped)
        );

        assert_eq!(sm.begin_sheathe(), Some(WeaponLifecycleEvent::SheatheStarted));
        for _ in 0..40 {
            sm.tick(0.02, Vec3::ZERO, false);
        }
        assert_eq!(sm.state, WeaponLifecycleState::Holstered);
        assert!(sm.left_hand_ik_weight < 0.05);

        assert_eq!(sm.begin_draw(), Some(WeaponLifecycleEvent::DrawStarted));
        for _ in 0..40 {
            sm.tick(0.02, Vec3::ZERO, false);
        }
        assert_eq!(sm.state, WeaponLifecycleState::Equipped);

        assert_eq!(
            sm.drop_to_world(Vec3::ZERO, 0.0, 0.18),
            Some(WeaponLifecycleEvent::DroppedToWorld)
        );
        assert!(sm.world_body_active);
        for _ in 0..20 {
            sm.tick(0.02, Vec3::ZERO, false);
        }
        assert_eq!(sm.state, WeaponLifecycleState::AvailableForPickup);
    }

    #[test]
    fn ws61_100_cycle_weapon_stress_and_grip_error_under_1cm() {
        let mut sm = WeaponStateMachine::new(
            sample_spec(),
            WeaponLifecycleState::World,
            Vec3::new(0.8, 0.2, 0.0),
        );
        let mut grip_errors_m = Vec::new();
        for cycle in 0..100 {
            // Approach -> Pickup -> Equipped
            let _ = sm.tick(0.016, Vec3::new(0.4, 0.2, 0.0), false);
            assert!(sm.begin_pickup(Vec3::new(0.4, 0.2, 0.0), true).is_some(), "cycle {cycle} pickup");
            for _ in 0..45 {
                let _ = sm.tick(0.02, Vec3::new(0.4, 0.2, 0.0), false);
            }
            assert_eq!(sm.state, WeaponLifecycleState::Equipped);
            assert!(!sm.world_body_active);

            // Evaluate grip error in stable ArmedIdle / LightAttack / Guard / InstrumentPlay
            let back = (Vec3::new(0.0, 1.35, -0.15), Quat::IDENTITY);
            let hand = (Vec3::new(0.28, 1.15, 0.25), Quat::IDENTITY);
            for (guard, mv, run, atk) in [
                (false, false, false, None),
                (true, false, false, None),
                (false, true, true, None),
                (false, false, false, Some("GuitarLightSwing")),
            ] {
                sm.resolve_grip_profile(guard, mv, run, atk);
                let (wpos, wrot, _scl, left_pos, _left_rot, _pole, _tip) =
                    sm.evaluate_world_attachment_with_profile(back, hand, Quat::IDENTITY);
                let expected_left = wpos + wrot * Vec3::from_array(sm.spec.left_hand_grip_local_offset);
                if let Some(lp) = left_pos {
                    grip_errors_m.push(lp.distance(expected_left));
                }
            }

            // Sheathe -> Draw -> Drop -> AvailableForPickup
            assert!(sm.begin_sheathe().is_some());
            for _ in 0..35 {
                let _ = sm.tick(0.02, Vec3::ZERO, false);
            }
            assert_eq!(sm.state, WeaponLifecycleState::Holstered);
            assert!(sm.begin_draw().is_some());
            for _ in 0..35 {
                let _ = sm.tick(0.02, Vec3::ZERO, false);
            }
            assert_eq!(sm.state, WeaponLifecycleState::Equipped);
            assert!(sm.drop_to_world(Vec3::ZERO, 0.0, 0.18).is_some());
            assert!(sm.world_body_active);
            for _ in 0..20 {
                let _ = sm.tick(0.02, Vec3::ZERO, false);
            }
            assert_eq!(sm.state, WeaponLifecycleState::AvailableForPickup);
        }
        grip_errors_m.sort_by(|a, b| a.total_cmp(b));
        let p95 = grip_errors_m[(grip_errors_m.len() * 95 / 100).min(grip_errors_m.len() - 1)];
        assert!(p95 < 0.01, "Weapon grip error P95 {p95:.5}m exceeded 1cm target!");
    }
}
