//! Mandato 49 (WS08) — Canonical Engine Lifecycle & Fixed-Timestep Scheduler.
//!
//! Guarantees an explicit, deterministic execution order decoupling physics
//! fixed timestep from variable rendering frame rates.

use serde::{Deserialize, Serialize};

/// Canonical per-frame execution stages in strict order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum EngineLifecycleStage {
    Startup,
    Input,
    FixedUpdate,
    PhysicsStep,
    PhysicsEvents,
    GameplayUpdate,
    Animation,
    TransformPropagation,
    LateUpdate,
    RenderExtract,
    Rendering,
    Audio,
    Cleanup,
}

impl EngineLifecycleStage {
    /// Returns the canonical per-frame ordered pipeline (excluding one-shot Startup).
    pub const fn frame_order() -> &'static [EngineLifecycleStage] {
        &[
            Self::Input,
            Self::FixedUpdate,
            Self::PhysicsStep,
            Self::PhysicsEvents,
            Self::GameplayUpdate,
            Self::Animation,
            Self::TransformPropagation,
            Self::LateUpdate,
            Self::RenderExtract,
            Self::Rendering,
            Self::Audio,
            Self::Cleanup,
        ]
    }
}

/// Deterministic fixed-timestep accumulator with pause, time_scale, single-step,
/// max_delta_time clamping, and spiral-of-death catch-up limit.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineTickController {
    pub fixed_dt: f32,
    pub max_delta_time: f32,
    pub max_catchup_steps: u32,
    pub time_scale: f32,
    pub paused: bool,
    single_step_pending: bool,
    accumulator: f32,
    pub total_fixed_steps: u64,
    pub total_frames: u64,
}

impl Default for EngineTickController {
    fn default() -> Self {
        Self {
            fixed_dt: 1.0 / 60.0,
            max_delta_time: 0.1,
            max_catchup_steps: 4,
            time_scale: 1.0,
            paused: false,
            single_step_pending: false,
            accumulator: 0.0,
            total_fixed_steps: 0,
            total_frames: 0,
        }
    }
}

/// Result of advancing the tick controller for one frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrameTickPlan {
    pub scaled_dt: f32,
    pub fixed_steps: u32,
    pub fixed_dt: f32,
    pub interpolation_alpha: f32,
}

impl EngineTickController {
    pub fn request_single_step(&mut self) {
        self.single_step_pending = true;
    }

    pub fn reset_accumulator(&mut self) {
        self.accumulator = 0.0;
    }

    /// Computes how many fixed physics steps to run for a variable `raw_dt` frame.
    pub fn advance(&mut self, raw_dt: f32) -> FrameTickPlan {
        self.total_frames += 1;
        let clamped_dt = raw_dt.clamp(0.0, self.max_delta_time);
        if self.paused {
            if self.single_step_pending {
                self.single_step_pending = false;
                self.total_fixed_steps += 1;
                return FrameTickPlan {
                    scaled_dt: self.fixed_dt,
                    fixed_steps: 1,
                    fixed_dt: self.fixed_dt,
                    interpolation_alpha: 0.0,
                };
            }
            return FrameTickPlan {
                scaled_dt: 0.0,
                fixed_steps: 0,
                fixed_dt: self.fixed_dt,
                interpolation_alpha: (self.accumulator / self.fixed_dt).clamp(0.0, 1.0),
            };
        }

        let scaled_dt = clamped_dt * self.time_scale.max(0.0);
        self.accumulator += scaled_dt;

        let mut steps = 0u32;
        while self.accumulator >= self.fixed_dt && steps < self.max_catchup_steps {
            self.accumulator -= self.fixed_dt;
            steps += 1;
        }
        // Prevent spiral of death if frame took longer than max_catchup_steps * fixed_dt.
        if steps == self.max_catchup_steps && self.accumulator > self.fixed_dt {
            self.accumulator = 0.0;
        }
        self.total_fixed_steps += steps as u64;

        FrameTickPlan {
            scaled_dt,
            fixed_steps: steps,
            fixed_dt: self.fixed_dt,
            interpolation_alpha: (self.accumulator / self.fixed_dt).clamp(0.0, 1.0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_timestep_is_independent_of_fps_and_respects_pause_and_single_step() {
        let mut ctrl_30 = EngineTickController::default();
        let mut ctrl_120 = EngineTickController::default();

        // Simulate 1 second at 30 FPS vs 120 FPS.
        for _ in 0..30 {
            ctrl_30.advance(1.0 / 30.0);
        }
        for _ in 0..120 {
            ctrl_120.advance(1.0 / 120.0);
        }
        assert!((ctrl_30.total_fixed_steps as i64 - ctrl_120.total_fixed_steps as i64).abs() <= 1);

        // Pause freezes simulation; single_step advances exactly 1 fixed step.
        ctrl_30.paused = true;
        let p0 = ctrl_30.advance(0.05);
        assert_eq!(p0.fixed_steps, 0);
        ctrl_30.request_single_step();
        let p1 = ctrl_30.advance(0.05);
        assert_eq!(p1.fixed_steps, 1);
    }

    #[test]
    fn catchup_limit_prevents_spiral_of_death() {
        let mut ctrl = EngineTickController::default();
        let plan = ctrl.advance(2.5); // huge hitch
        assert!(plan.fixed_steps <= ctrl.max_catchup_steps);
        assert_eq!(EngineLifecycleStage::frame_order().first(), Some(&EngineLifecycleStage::Input));
        assert_eq!(EngineLifecycleStage::frame_order().last(), Some(&EngineLifecycleStage::Cleanup));
    }
}
