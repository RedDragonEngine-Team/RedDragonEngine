//! Frame-Rate-Independent UI Animation & Transition Engine (`engine_ui::animation`).
//! Supports easing curves, spring physics, loop/ping-pong, interrupt/reverse, and reduced-motion accessibility.

use crate::WidgetId;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Easing {
    Linear,
    EaseInQuad,
    EaseOutQuad,
    EaseInOutQuad,
    EaseOutCubic,
    EaseOutBack,
    EaseOutElastic,
    Spring,
}

impl Easing {
    pub fn sample(self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        match self {
            Self::Linear => t,
            Self::EaseInQuad => t * t,
            Self::EaseOutQuad => 1.0 - (1.0 - t) * (1.0 - t),
            Self::EaseInOutQuad => {
                if t < 0.5 {
                    2.0 * t * t
                } else {
                    1.0 - (-2.0 * t + 2.0).powi(2) * 0.5
                }
            }
            Self::EaseOutCubic => 1.0 - (1.0 - t).powi(3),
            Self::EaseOutBack => {
                let c1 = 1.70158;
                let c3 = c1 + 1.0;
                1.0 + c3 * (t - 1.0).powi(3) + c1 * (t - 1.0).powi(2)
            }
            Self::EaseOutElastic => {
                if t <= 0.0 || t >= 1.0 {
                    t
                } else {
                    let c4 = std::f32::consts::TAU / 3.0;
                    2.0_f32.powf(-10.0 * t) * ((t * 10.0 - 0.75) * c4).sin() + 1.0
                }
            }
            Self::Spring => {
                // Critically-slightly-underdamped spring response
                1.0 - (-6.0 * t).exp() * (t * 10.0).cos()
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AnimProperty {
    Opacity,
    OffsetX,
    OffsetY,
    Scale,
    RotationDeg,
    Progress,
}

impl AnimProperty {
    /// Returns true when animating this property does NOT alter widget layout geometry,
    /// allowing the retained UI cache to patch in O(1) without triggering a layout pass!
    pub const fn is_compositing_only(self) -> bool {
        matches!(
            self,
            Self::Opacity
                | Self::OffsetX
                | Self::OffsetY
                | Self::Scale
                | Self::RotationDeg
                | Self::Progress
        )
    }
}

/// Real damped harmonic oscillator spring for responsive UI physics (drag release, drawer snap, hover pop).
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct SpringState {
    pub value: f32,
    pub target: f32,
    pub velocity: f32,
    pub stiffness: f32,
    pub damping: f32,
}

impl SpringState {
    pub fn new(initial: f32, stiffness: f32, damping: f32) -> Self {
        Self {
            value: initial,
            target: initial,
            velocity: 0.0,
            stiffness: stiffness.max(1.0),
            damping: damping.max(0.1),
        }
    }

    pub fn step(&mut self, dt_s: f32) -> f32 {
        let dt = dt_s.clamp(0.0, 0.05);
        let force = -self.stiffness * (self.value - self.target) - self.damping * self.velocity;
        self.velocity += force * dt;
        self.value += self.velocity * dt;
        self.value
    }

    pub fn is_settled(&self) -> bool {
        (self.value - self.target).abs() < 0.001 && self.velocity.abs() < 0.001
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiTween {
    pub widget_id: WidgetId,
    pub property: AnimProperty,
    pub from: f32,
    pub to: f32,
    pub duration_s: f32,
    pub delay_s: f32,
    pub elapsed_s: f32,
    pub easing: Easing,
    pub looping: bool,
    pub ping_pong: bool,
    pub paused: bool,
    pub completed: bool,
}

impl UiTween {
    pub fn new(
        widget_id: WidgetId,
        property: AnimProperty,
        from: f32,
        to: f32,
        duration_s: f32,
        easing: Easing,
    ) -> Self {
        Self {
            widget_id,
            property,
            from,
            to,
            duration_s: duration_s.max(0.001),
            delay_s: 0.0,
            elapsed_s: 0.0,
            easing,
            looping: false,
            ping_pong: false,
            paused: false,
            completed: false,
        }
    }

    pub fn current_value(&self) -> f32 {
        let active_t = (self.elapsed_s - self.delay_s).max(0.0);
        let raw_p = (active_t / self.duration_s).clamp(0.0, 1.0);
        let e = self.easing.sample(raw_p);
        self.from + (self.to - self.from) * e
    }
}

#[derive(Debug, Default)]
pub struct UiAnimator {
    pub tweens: Vec<UiTween>,
    pub time_scale: f32,
    pub reduced_motion: bool,
}

/// Result of stepping `UiAnimator`: `(property_updates, completed_events)`.
pub type AnimStepResult = (
    Vec<(WidgetId, AnimProperty, f32)>,
    Vec<(WidgetId, AnimProperty)>,
);

impl UiAnimator {
    pub fn new() -> Self {
        Self {
            tweens: Vec::new(),
            time_scale: 1.0,
            reduced_motion: false,
        }
    }

    /// Starts or smoothly interrupts/replaces an existing tween on the same `(widget_id, property)`.
    pub fn play(&mut self, mut tween: UiTween) {
        if let Some(existing) = self.tweens.iter_mut().find(|t| {
            t.widget_id == tween.widget_id && t.property == tween.property && !t.completed
        }) {
            tween.from = existing.current_value();
            *existing = tween;
        } else {
            self.tweens.push(tween);
        }
    }

    /// Steps all active tweens by `dt` seconds and returns `(widget_id, property, value)` updates
    /// plus the list of newly completed `(widget_id, property)` events.
    pub fn step(&mut self, dt: f32) -> AnimStepResult {
        let eff_dt = (dt * self.time_scale.max(0.0)).max(0.0);
        let mut updates = Vec::with_capacity(self.tweens.len());
        let mut completed_events = Vec::new();

        for tw in &mut self.tweens {
            if tw.paused || tw.completed {
                continue;
            }
            if self.reduced_motion {
                tw.elapsed_s = tw.delay_s + tw.duration_s;
                tw.completed = true;
                updates.push((tw.widget_id, tw.property, tw.to));
                completed_events.push((tw.widget_id, tw.property));
                continue;
            }
            tw.elapsed_s += eff_dt;
            let active_t = tw.elapsed_s - tw.delay_s;
            if active_t >= tw.duration_s {
                if tw.looping {
                    tw.elapsed_s = tw.delay_s + (active_t % tw.duration_s);
                    if tw.ping_pong {
                        std::mem::swap(&mut tw.from, &mut tw.to);
                    }
                } else {
                    tw.elapsed_s = tw.delay_s + tw.duration_s;
                    tw.completed = true;
                    completed_events.push((tw.widget_id, tw.property));
                }
            }
            updates.push((tw.widget_id, tw.property, tw.current_value()));
        }
        self.tweens.retain(|t| !t.completed);
        (updates, completed_events)
    }

    pub fn cancel_for_widget(&mut self, widget_id: WidgetId) {
        self.tweens.retain(|t| t.widget_id != widget_id);
    }
}
