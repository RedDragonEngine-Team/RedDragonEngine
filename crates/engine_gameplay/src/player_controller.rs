//! Play-In-Editor (PIE) Player Controller & Character Movement.
//! Decouples `MovementMode` (Modern vs Tank) from `GameplayCameraMode` (ThirdPerson, FirstPerson, FixedCamera)
//! so all 6 gameplay combinations work seamlessly with gravity, jumping, sprinting, and camera tracking.

use crate::camera::Camera;
use crate::collision::{resolve_camera_spring_arm, ObstacleBox};
use engine_core::settings::{EngineSettings, GameplayCameraMode, MovementMode};
use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ControlScheme {
    ThirdPerson,
    FirstPerson,
    TankSurvivalHorror,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct PlayerInput {
    pub forward: f32, // W/S (-1..1)
    pub right: f32,   // A/D (-1..1)
    pub jump: bool,
    pub sprint: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayerController {
    pub scheme: ControlScheme,
    #[serde(default = "default_movement_mode")]
    pub movement_mode: MovementMode,
    #[serde(default = "default_camera_mode")]
    pub camera_mode: GameplayCameraMode,
    pub position: Vec3,
    pub yaw: f32,
    pub velocity_y: f32,
    pub grounded: bool,
    #[serde(default)]
    pub ground_y: f32,
    pub walk_speed: f32,
    pub sprint_multiplier: f32,
    pub jump_speed: f32,
    pub gravity: f32,
    #[serde(default = "default_tank_turn_speed")]
    pub tank_turn_speed: f32,
    #[serde(default = "default_mouse_sensitivity")]
    pub mouse_sensitivity: f32,
    #[serde(default)]
    pub invert_y: bool,
    #[serde(default = "default_fixed_cam_pos")]
    pub fixed_camera_pos: Vec3,
    /// Third-person / First-person mouse-controlled camera orbit yaw, pitch & boom distance.
    #[serde(default)]
    pub cam_yaw: f32,
    #[serde(default = "default_cam_pitch")]
    pub cam_pitch: f32,
    #[serde(default = "default_cam_dist")]
    pub cam_distance: f32,
    /// UE5 `USpringArmComponent` camera collision (`bDoCollisionTest` & `ProbeSize`).
    #[serde(default = "default_cam_col")]
    pub camera_collision_enabled: bool,
    #[serde(default = "default_cam_probe")]
    pub camera_probe_radius: f32,
}

fn default_movement_mode() -> MovementMode { MovementMode::Modern }
fn default_camera_mode() -> GameplayCameraMode { GameplayCameraMode::ThirdPerson }
fn default_tank_turn_speed() -> f32 { 2.4 }
fn default_mouse_sensitivity() -> f32 { 1.0 }
fn default_fixed_cam_pos() -> Vec3 { Vec3::new(3.8, 3.1, 6.2) }
fn default_cam_pitch() -> f32 { 0.30 }
fn default_cam_dist() -> f32 { 4.8 }
fn default_cam_col() -> bool { true }
fn default_cam_probe() -> f32 { 0.24 }

impl Default for PlayerController {
    fn default() -> Self {
        Self {
            scheme: ControlScheme::ThirdPerson,
            movement_mode: MovementMode::Modern,
            camera_mode: GameplayCameraMode::ThirdPerson,
            position: Vec3::new(-3.5, 0.0, 2.0),
            yaw: 0.0,
            velocity_y: 0.0,
            grounded: true,
            ground_y: 0.0,
            walk_speed: 4.5,
            sprint_multiplier: 1.75,
            jump_speed: 6.2,
            gravity: -18.0,
            tank_turn_speed: 2.4,
            mouse_sensitivity: 1.0,
            invert_y: false,
            fixed_camera_pos: default_fixed_cam_pos(),
            cam_yaw: 0.0,
            cam_pitch: 0.30,
            cam_distance: 4.8,
            camera_collision_enabled: true,
            camera_probe_radius: 0.24,
        }
    }
}

impl PlayerController {
    /// Syncs gameplay & camera parameters directly from persistent `EngineSettings`.
    pub fn apply_engine_settings(&mut self, s: &EngineSettings) {
        self.movement_mode = s.movement_mode;
        self.camera_mode = s.camera_mode;
        self.scheme = match (s.movement_mode, s.camera_mode) {
            (_, GameplayCameraMode::FirstPerson) => ControlScheme::FirstPerson,
            (MovementMode::Tank, GameplayCameraMode::FixedCamera) => ControlScheme::TankSurvivalHorror,
            _ => ControlScheme::ThirdPerson,
        };
        self.walk_speed = s.walk_speed;
        self.sprint_multiplier = s.sprint_multiplier;
        self.jump_speed = s.jump_velocity;
        self.tank_turn_speed = s.tank_turn_speed;
        self.mouse_sensitivity = s.mouse_sensitivity;
        self.cam_distance = s.camera_distance;
        self.invert_y = s.invert_y;
        self.fixed_camera_pos = Vec3::from_array(s.fixed_camera_pos);
    }

    /// Orbits the third-person / first-person camera smoothly from mouse pixel delta `(dx, dy)`.
    pub fn look(&mut self, dx: f32, dy: f32) {
        let sens = self.mouse_sensitivity.clamp(0.1, 5.0);
        let y_sign = if self.invert_y { -1.0 } else { 1.0 };
        self.cam_yaw -= dx * 0.0045 * sens;
        self.cam_pitch = (self.cam_pitch + dy * 0.0038 * sens * y_sign).clamp(-0.65, 1.15);
    }

    /// Zooms the third-person camera boom arm in/out with mouse wheel.
    pub fn zoom(&mut self, delta: f32) {
        self.cam_distance = (self.cam_distance - delta * 0.45).clamp(2.0, 12.0);
    }

    /// Step character movement & update the gameplay camera. Returns horizontal speed (for AnimStateMachine!).
    pub fn update(&mut self, input: PlayerInput, dt: f32, camera: &mut Camera) -> f32 {
        let speed = self.walk_speed * if input.sprint { self.sprint_multiplier } else { 1.0 };
        let mut horiz_move = Vec3::ZERO;

        match self.movement_mode {
            MovementMode::Tank => {
                // Classic Survival Horror Tank controls: A/D rotate character in place, W forward, S slow backstep
                self.yaw -= input.right * self.tank_turn_speed * dt;
                let fwd = Vec3::new(self.yaw.sin(), 0.0, self.yaw.cos());
                let move_speed = if input.forward < 0.0 {
                    self.walk_speed * 0.45
                } else {
                    speed
                };
                horiz_move = fwd * (input.forward * move_speed);
            }
            MovementMode::Modern => {
                // Camera-relative 360° directional movement (works for ThirdPerson, FirstPerson, and FixedCamera!)
                let mut cam_fwd = camera.target - camera.position;
                cam_fwd.y = 0.0;
                cam_fwd = cam_fwd.normalize_or_zero();
                if cam_fwd.length_squared() < 0.01 {
                    cam_fwd = -Vec3::Z;
                }
                let cam_right = cam_fwd.cross(Vec3::Y).normalize_or_zero();
                let wish = (cam_fwd * input.forward + cam_right * input.right).normalize_or_zero();
                if wish.length_squared() > 0.01 {
                    if self.camera_mode != GameplayCameraMode::FirstPerson {
                        self.yaw = wish.x.atan2(wish.z);
                    }
                    horiz_move = wish * speed;
                }
            }
        }

        self.position += horiz_move * dt;

        if input.jump && self.grounded {
            self.velocity_y = self.jump_speed;
            self.grounded = false;
        }
        self.velocity_y += self.gravity * dt;
        self.position.y += self.velocity_y * dt;
        if self.position.y <= self.ground_y {
            self.position.y = self.ground_y;
            self.velocity_y = 0.0;
            self.grounded = true;
        }

        // Update camera perspective independently of MovementMode
        let orbit_offset = Vec3::new(
            self.cam_yaw.sin() * self.cam_pitch.cos(),
            self.cam_pitch.sin(),
            self.cam_yaw.cos() * self.cam_pitch.cos(),
        );
        match self.camera_mode {
            GameplayCameraMode::FirstPerson => {
                camera.position = self.position + Vec3::new(0.0, 1.65, 0.0);
                if self.movement_mode == MovementMode::Tank {
                    let look_dir = Vec3::new(
                        self.yaw.sin() * self.cam_pitch.cos(),
                        -self.cam_pitch.sin(),
                        self.yaw.cos() * self.cam_pitch.cos(),
                    );
                    camera.target = camera.position + look_dir * 4.0;
                } else {
                    camera.target = camera.position - orbit_offset * 4.0;
                    self.yaw = (-orbit_offset.x).atan2(-orbit_offset.z);
                }
            }
            GameplayCameraMode::ThirdPerson => {
                let focus = self.position + Vec3::new(0.0, 1.42, 0.0);
                let desired_pos = focus + orbit_offset * self.cam_distance;
                let clamped_y = desired_pos.y.max(self.position.y + 0.35);
                let safe_pos = Vec3::new(desired_pos.x, clamped_y, desired_pos.z);
                camera.position = camera.position.lerp(safe_pos, (dt * 14.0).clamp(0.0, 1.0));
                camera.target = focus;
            }
            GameplayCameraMode::FixedCamera => {
                camera.position = self.fixed_camera_pos;
                camera.target = self.position + Vec3::new(0.0, 1.1, 0.0);
            }
        }

        horiz_move.length()
    }

    /// UE5 `USpringArmComponent` Camera Collision pass: sweeps a sphere probe from the player focus
    /// toward the desired camera boom position against `obstacles`, pulling in instantly on wall hit
    /// and gliding smoothly back out when unobstructed.
    pub fn resolve_camera_collision(&self, camera: &mut Camera, obstacles: &[ObstacleBox], dt: f32) {
        if !self.camera_collision_enabled || self.camera_mode != GameplayCameraMode::ThirdPerson {
            return;
        }
        let focus = self.position + Vec3::new(0.0, 1.42, 0.0);
        let orbit_offset = Vec3::new(
            self.cam_yaw.sin() * self.cam_pitch.cos(),
            self.cam_pitch.sin(),
            self.cam_yaw.cos() * self.cam_pitch.cos(),
        );
        let desired_pos = focus + orbit_offset * self.cam_distance;
        let clamped_y = desired_pos.y.max(self.position.y + 0.35);
        let raw_target = Vec3::new(desired_pos.x, clamped_y, desired_pos.z);
        let safe_pos = resolve_camera_spring_arm(focus, raw_target, self.camera_probe_radius, obstacles);

        let cur_dist = (camera.position - focus).length();
        let safe_dist = (safe_pos - focus).length();
        // Pull in immediately on wall hit (zero wall-clip frames), smoothly extend back when clear!
        let blend_speed = if safe_dist < cur_dist - 0.02 { 30.0 } else { 9.0 };
        camera.position = camera.position.lerp(safe_pos, (dt * blend_speed).clamp(0.0, 1.0));
        camera.target = focus;
    }

    pub fn rotation(&self) -> Quat {
        Quat::from_rotation_y(self.yaw)
    }
}
