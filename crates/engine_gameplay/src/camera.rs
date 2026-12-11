//! Cutscene & Timeline Sequencer (`engine_gameplay::camera`).
//! Re-exports `Camera` and `CameraMode` from `engine_core::camera` (single source of truth, zero duplication).

pub use engine_core::camera::{Camera, CameraMode};

use engine_core::hooks::core_hooks;
use engine_core::EngineContext;
use glam::Vec3;
use serde::{Deserialize, Serialize};
use serde_json::json;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CameraKeyframe {
    pub time: f32,
    pub position: Vec3,
    pub target: Vec3,
    pub fov_degrees: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimelineHookCue {
    pub time: f32,
    pub hook_name: String,
    pub payload: serde_json::Value,
}

/// Multi-track Cutscene & Timeline Sequencer.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CutsceneTimeline {
    pub name: String,
    pub duration: f32,
    pub current_time: f32,
    pub playing: bool,
    pub looping: bool,
    pub camera_track: Vec<CameraKeyframe>,
    pub hook_cues: Vec<TimelineHookCue>,
}

impl CutsceneTimeline {
    pub fn new(name: impl Into<String>, duration: f32) -> Self {
        Self {
            name: name.into(),
            duration,
            current_time: 0.0,
            playing: false,
            looping: false,
            camera_track: Vec::new(),
            hook_cues: Vec::new(),
        }
    }

    pub fn update(&mut self, dt: f32, camera: &mut Camera, ctx: &EngineContext) {
        if !self.playing {
            return;
        }
        let prev = self.current_time;
        self.current_time += dt;
        if self.current_time >= self.duration {
            if self.looping {
                self.current_time %= self.duration.max(0.01);
            } else {
                self.current_time = self.duration;
                self.playing = false;
            }
        }

        // Interpolate camera track
        if self.camera_track.len() >= 2 {
            for w in self.camera_track.windows(2) {
                if self.current_time >= w[0].time && self.current_time <= w[1].time {
                    let span = (w[1].time - w[0].time).max(1e-4);
                    let t = (self.current_time - w[0].time) / span;
                    let s = t * t * (3.0 - 2.0 * t);
                    camera.position = w[0].position.lerp(w[1].position, s);
                    camera.target = w[0].target.lerp(w[1].target, s);
                    camera.fov_degrees =
                        w[0].fov_degrees + (w[1].fov_degrees - w[0].fov_degrees) * s;
                    break;
                }
            }
        }

        let _ = ctx.hooks.apply_filters(
            core_hooks::FILTER_CAMERA_TRANSFORM,
            "engine_gameplay::timeline",
            json!({ "position": camera.position.to_array(), "target": camera.target.to_array() }),
        );

        for cue in &self.hook_cues {
            if cue.time > prev && cue.time <= self.current_time {
                ctx.hooks
                    .do_action(&cue.hook_name, "engine_gameplay::timeline", &cue.payload);
            }
        }
    }
}
