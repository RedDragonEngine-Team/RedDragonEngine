//! Advanced Camera System & Cutscene / Timeline Sequencer.
//! Supports Editor Free-Fly, Orbit, First-Person, Third-Person, Fixed Security/Resident Evil,
//! Rail/Spline, LookAt, Camera Shake, and Multi-Track Cutscene Timelines.

use engine_core::hooks::core_hooks;
use engine_core::EngineContext;
use glam::{Mat4, Vec3};
use serde::{Deserialize, Serialize};
use serde_json::json;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CameraMode {
    EditorOrbit,
    FreeFly,
    FirstPerson,
    ThirdPerson,
    FixedAngle,
    RailSpline,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Camera {
    pub name: String,
    pub mode: CameraMode,
    pub position: Vec3,
    pub target: Vec3,
    pub up: Vec3,
    pub fov_degrees: f32,
    pub near: f32,
    pub far: f32,
    pub shake_intensity: f32,
    pub shake_time: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            name: "MainCamera".into(),
            mode: CameraMode::EditorOrbit,
            position: Vec3::new(6.0, 5.0, 8.0),
            target: Vec3::new(0.0, 1.0, 0.0),
            up: Vec3::Y,
            fov_degrees: 60.0,
            near: 0.1,
            far: 2000.0,
            shake_intensity: 0.0,
            shake_time: 0.0,
        }
    }
}

impl Camera {
    pub fn view_matrix(&self) -> Mat4 {
        let shake = if self.shake_intensity > 0.001 {
            Vec3::new(
                (self.shake_time * 37.0).sin() * self.shake_intensity,
                (self.shake_time * 53.0).cos() * self.shake_intensity,
                0.0,
            )
        } else {
            Vec3::ZERO
        };
        Mat4::look_at_rh(self.position + shake, self.target, self.up)
    }

    /// Vulkan-compatible right-handed perspective projection (Y-flipped, depth 0..1).
    pub fn projection_matrix_vulkan(&self, aspect: f32) -> Mat4 {
        let mut proj = Mat4::perspective_rh(
            self.fov_degrees.to_radians(),
            aspect.max(0.01),
            self.near,
            self.far,
        );
        proj.y_axis.y *= -1.0;
        proj
    }

    pub fn update_shake(&mut self, dt: f32) {
        if self.shake_intensity > 0.0 {
            self.shake_time += dt;
            self.shake_intensity = (self.shake_intensity - dt * 1.5).max(0.0);
        }
    }

    pub fn orbit(&mut self, yaw_delta: f32, pitch_delta: f32) {
        let offset = self.position - self.target;
        let radius = offset.length().max(0.5);
        let mut yaw = offset.z.atan2(offset.x) + yaw_delta;
        let mut pitch = (offset.y / radius).clamp(-0.99, 0.99).asin() + pitch_delta;
        pitch = pitch.clamp(-1.45, 1.45);
        yaw %= std::f32::consts::TAU;
        self.position = self.target
            + Vec3::new(
                radius * pitch.cos() * yaw.cos(),
                radius * pitch.sin(),
                radius * pitch.cos() * yaw.sin(),
            );
    }

    pub fn zoom(&mut self, factor: f32) {
        let offset = self.position - self.target;
        let dist = (offset.length() * factor).clamp(1.0, 500.0);
        self.position = self.target + offset.normalize_or_zero() * dist;
    }

    /// Unreal Engine 5 style WASD + Q/E fly camera movement.
    pub fn fly_move(&mut self, forward_amt: f32, right_amt: f32, up_amt: f32, speed: f32) {
        let forward = (self.target - self.position).normalize_or_zero();
        let right = forward.cross(self.up).normalize_or_zero();
        let delta = (forward * forward_amt + right * right_amt + Vec3::Y * up_amt) * speed;
        self.position += delta;
        self.target += delta;
    }

    /// Middle-mouse pan in camera plane.
    pub fn pan(&mut self, dx: f32, dy: f32) {
        let forward = (self.target - self.position).normalize_or_zero();
        let right = forward.cross(self.up).normalize_or_zero();
        let up = right.cross(forward).normalize_or_zero();
        let dist = (self.target - self.position).length().max(1.0);
        let delta = (-right * dx + up * dy) * (dist * 0.002);
        self.position += delta;
        self.target += delta;
    }

    /// Project a 3D world point to 2D screen coordinates (in logical pixels) for 3D Gizmos & labels.
    pub fn project_to_screen(&self, world_pos: Vec3, screen_w: f32, screen_h: f32) -> Option<[f32; 2]> {
        let aspect = screen_w / screen_h.max(1.0);
        let vp = self.projection_matrix_vulkan(aspect) * self.view_matrix();
        let clip = vp * world_pos.extend(1.0);
        if clip.w <= 0.001 {
            return None;
        }
        let ndc = clip.truncate() / clip.w;
        if ndc.z < 0.0 || ndc.z > 1.0 {
            return None;
        }
        let sx = (ndc.x * 0.5 + 0.5) * screen_w;
        let sy = (ndc.y * 0.5 + 0.5) * screen_h;
        Some([sx, sy])
    }

    /// Unproject a 2D screen pixel into a 3D world ray `(origin, direction)` for 3D entity picking!
    pub fn screen_ray(&self, sx: f32, sy: f32, screen_w: f32, screen_h: f32) -> (Vec3, Vec3) {
        let aspect = screen_w / screen_h.max(1.0);
        let vp = self.projection_matrix_vulkan(aspect) * self.view_matrix();
        let inv_vp = vp.inverse();
        let ndc_x = (sx / screen_w.max(1.0)) * 2.0 - 1.0;
        let ndc_y = (sy / screen_h.max(1.0)) * 2.0 - 1.0;
        let near_h = inv_vp * glam::Vec4::new(ndc_x, ndc_y, 0.0, 1.0);
        let far_h = inv_vp * glam::Vec4::new(ndc_x, ndc_y, 1.0, 1.0);
        let near_p = near_h.truncate() / near_h.w.max(1e-5);
        let far_p = far_h.truncate() / far_h.w.max(1e-5);
        (near_p, (far_p - near_p).normalize_or_zero())
    }
}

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
                    // Smoothstep easing for cinematic motion
                    let s = t * t * (3.0 - 2.0 * t);
                    camera.position = w[0].position.lerp(w[1].position, s);
                    camera.target = w[0].target.lerp(w[1].target, s);
                    camera.fov_degrees = w[0].fov_degrees + (w[1].fov_degrees - w[0].fov_degrees) * s;
                    break;
                }
            }
        }

        // Allow plugins/hooks to filter camera transform
        let _ = ctx.hooks.apply_filters(
            core_hooks::FILTER_CAMERA_TRANSFORM,
            "engine_gameplay::timeline",
            json!({ "position": camera.position.to_array(), "target": camera.target.to_array() }),
        );

        // Fire timeline hook cues
        for cue in &self.hook_cues {
            if cue.time > prev && cue.time <= self.current_time {
                ctx.hooks.do_action(&cue.hook_name, "engine_gameplay::timeline", &cue.payload);
            }
        }
    }
}
