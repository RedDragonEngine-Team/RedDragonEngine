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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum JumpLifecycleState {
    #[default]
    Grounded,
    JumpStart,
    Ascending,
    Apex,
    Falling,
    Landing,
    HardLanding,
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
    // --- 7-State Crisp Jump & Air Physics (§2.5) ---
    #[serde(default)]
    pub jump_state: JumpLifecycleState,
    #[serde(default = "default_air_control")]
    pub air_control: f32,
    #[serde(default = "default_coyote")]
    pub coyote_time_max_s: f32,
    #[serde(default)]
    pub coyote_timer_s: f32,
    #[serde(default = "default_jump_buf")]
    pub jump_buffer_max_s: f32,
    #[serde(default)]
    pub jump_buffer_timer_s: f32,
    #[serde(default = "default_max_jumps")]
    pub max_jumps: u8,
    #[serde(default)]
    pub jumps_used: u8,
    #[serde(default)]
    pub landing_recovery_timer_s: f32,
    #[serde(default)]
    pub last_landing_impact_speed: f32,
    #[serde(default)]
    pub last_fall_damage: f32,
    #[serde(default)]
    prev_jump_held: bool,
    #[serde(default)]
    airborne_vel_xz: Vec3,
    /// Current horizontal velocity (`m/s`) with smooth ground acceleration, deceleration & pivot inertia.
    #[serde(default)]
    pub velocity_xz: Vec3,
    /// When `false` (i.e. Rapier `PhysicsWorld` colliders are active), skips the legacy `position.y <= ground_y`
    /// floor clamp inside `update()` so uneven LiDAR valleys (`y < 0`) and elevated platforms never fight Rapier!
    #[serde(default = "default_true_flag")]
    pub use_flat_ground_clamp: bool,
    #[serde(default = "default_ground_accel")]
    pub ground_accel: f32,
    #[serde(default = "default_ground_decel")]
    pub ground_decel: f32,
    #[serde(default = "default_turn_rate_deg")]
    pub max_turn_rate_deg_s: f32,
    #[serde(default)]
    pub strafe_lock_yaw: Option<f32>,
    /// External physical impulse velocity (combat knockback + directional dodge lunge) resolved via capsule sweep.
    #[serde(default)]
    pub external_velocity: Vec3,
}

fn default_true_flag() -> bool {
    true
}
fn default_ground_accel() -> f32 {
    38.0
}
fn default_ground_decel() -> f32 {
    44.0
}
fn default_turn_rate_deg() -> f32 {
    640.0
}

fn camera_relative_wish(cam_forward: Vec3, forward: f32, right: f32) -> Vec3 {
    let mut cam_fwd = cam_forward.with_y(0.0).normalize_or_zero();
    if cam_fwd.length_squared() < 0.01 {
        cam_fwd = -Vec3::Z;
    }
    let cam_right = cam_fwd.cross(Vec3::Y).normalize_or_zero();
    cam_fwd * forward + cam_right * right
}

fn default_air_control() -> f32 {
    0.65
}
fn default_coyote() -> f32 {
    0.12
}
fn default_jump_buf() -> f32 {
    0.14
}
fn default_max_jumps() -> u8 {
    1
}

fn default_movement_mode() -> MovementMode {
    MovementMode::Modern
}
fn default_camera_mode() -> GameplayCameraMode {
    GameplayCameraMode::ThirdPerson
}
fn default_tank_turn_speed() -> f32 {
    2.4
}
fn default_mouse_sensitivity() -> f32 {
    1.0
}
fn default_fixed_cam_pos() -> Vec3 {
    Vec3::new(3.8, 3.1, 6.2)
}
fn default_cam_pitch() -> f32 {
    0.30
}
fn default_cam_dist() -> f32 {
    4.8
}
fn default_cam_col() -> bool {
    true
}
fn default_cam_probe() -> f32 {
    0.24
}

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
            jump_speed: 6.8,
            gravity: -23.5,
            tank_turn_speed: 2.4,
            mouse_sensitivity: 1.0,
            invert_y: false,
            fixed_camera_pos: default_fixed_cam_pos(),
            cam_yaw: 0.0,
            cam_pitch: 0.30,
            cam_distance: 4.8,
            camera_collision_enabled: true,
            camera_probe_radius: 0.24,
            jump_state: JumpLifecycleState::Grounded,
            air_control: 0.65,
            coyote_time_max_s: 0.12,
            coyote_timer_s: 0.12,
            jump_buffer_max_s: 0.14,
            jump_buffer_timer_s: 0.0,
            max_jumps: 1,
            jumps_used: 0,
            landing_recovery_timer_s: 0.0,
            last_landing_impact_speed: 0.0,
            last_fall_damage: 0.0,
            prev_jump_held: false,
            airborne_vel_xz: Vec3::ZERO,
            velocity_xz: Vec3::ZERO,
            use_flat_ground_clamp: true,
            ground_accel: 38.0,
            ground_decel: 44.0,
            max_turn_rate_deg_s: 640.0,
            strafe_lock_yaw: None,
            external_velocity: Vec3::ZERO,
        }
    }
}

impl PlayerController {
    fn record_landing(&mut self, impact_speed: f32) {
        self.grounded = true;
        self.last_landing_impact_speed = impact_speed.abs();
        if impact_speed >= 15.5 {
            self.jump_state = JumpLifecycleState::HardLanding;
            self.landing_recovery_timer_s = 0.28;
            self.last_fall_damage = (impact_speed - 15.5) * 4.5;
        } else if impact_speed >= 2.0 {
            self.jump_state = JumpLifecycleState::Landing;
            self.landing_recovery_timer_s = 0.11;
        } else {
            self.jump_state = JumpLifecycleState::Grounded;
        }
    }

    /// Apply the collision solver's final foot position and support result.
    /// Upward motion takes precedence over a stale contact during jump takeoff.
    pub fn apply_collision_result(&mut self, position: Vec3, supported: bool) {
        self.position = position;
        if supported && self.velocity_y <= 0.05 {
            if !self.grounded {
                self.record_landing((-self.velocity_y).max(0.0));
            }
            if self.velocity_y < 0.0 {
                self.velocity_y = 0.0;
            }
            self.grounded = true;
        } else {
            self.grounded = false;
        }
    }

    /// Syncs gameplay & camera parameters directly from persistent `EngineSettings`.
    pub fn apply_engine_settings(&mut self, s: &EngineSettings) {
        self.movement_mode = s.movement_mode;
        self.camera_mode = s.camera_mode;
        self.scheme = match (s.movement_mode, s.camera_mode) {
            (_, GameplayCameraMode::FirstPerson) => ControlScheme::FirstPerson,
            (MovementMode::Tank, GameplayCameraMode::FixedCamera) => {
                ControlScheme::TankSurvivalHorror
            }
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
        let speed = self.walk_speed
            * if input.sprint {
                self.sprint_multiplier
            } else {
                1.0
            };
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
                // Camera-relative 360° directional movement with smooth yaw rotation & ground inertia!
                let wish = camera_relative_wish(
                    camera.target - camera.position,
                    input.forward,
                    input.right,
                )
                .normalize_or_zero();
                let max_turn = self.max_turn_rate_deg_s.max(90.0).to_radians() * dt.clamp(0.0, 0.1);
                let rotate_towards = |cur: f32, tgt: f32, step: f32| -> f32 {
                    let mut diff = tgt - cur;
                    while diff > std::f32::consts::PI {
                        diff -= std::f32::consts::TAU;
                    }
                    while diff < -std::f32::consts::PI {
                        diff += std::f32::consts::TAU;
                    }
                    if diff.abs() <= step {
                        tgt
                    } else {
                        cur + diff.signum() * step
                    }
                };
                if let Some(lock_yaw) = self.strafe_lock_yaw {
                    self.yaw = rotate_towards(self.yaw, lock_yaw, max_turn * 1.35);
                } else if wish.length_squared() > 0.01
                    && self.camera_mode != GameplayCameraMode::FirstPerson
                {
                    let target_yaw = wish.x.atan2(wish.z);
                    let turn_mult = if self.grounded {
                        1.0
                    } else {
                        self.air_control.clamp(0.25, 1.0)
                    };
                    self.yaw = rotate_towards(self.yaw, target_yaw, max_turn * turn_mult);
                }
                if wish.length_squared() > 0.01 {
                    let target_v = wish * speed;
                    if self.grounded {
                        let reversing = self.velocity_xz.length_squared() > 0.25
                            && self.velocity_xz.normalize_or_zero().dot(wish) < -0.35;
                        let acc = self.ground_accel.max(10.0) * if reversing { 1.85 } else { 1.0 };
                        let delta = target_v - self.velocity_xz;
                        let max_step = acc * dt.clamp(0.0, 0.1);
                        self.velocity_xz = if delta.length() <= max_step {
                            target_v
                        } else {
                            self.velocity_xz + delta.normalize_or_zero() * max_step
                        };
                    }
                    horiz_move = if self.grounded {
                        self.velocity_xz
                    } else {
                        target_v
                    };
                } else if self.grounded {
                    let step = self.ground_decel.max(12.0) * dt.clamp(0.0, 0.1);
                    if self.velocity_xz.length() <= step {
                        self.velocity_xz = Vec3::ZERO;
                    } else {
                        self.velocity_xz -= self.velocity_xz.normalize_or_zero() * step;
                    }
                    horiz_move = self.velocity_xz;
                }
            }
        }

        // Frame-rate independent fixed-substep horizontal & vertical ballistic jump integration (§2.5)
        let total_dt = dt.clamp(0.0, 0.10);
        if self.external_velocity.length_squared() > 1e-5 {
            horiz_move += Vec3::new(self.external_velocity.x, 0.0, self.external_velocity.z);
            let decay = if self.grounded { 7.5 } else { 2.5 };
            self.external_velocity *= (1.0 - total_dt * decay).clamp(0.0, 1.0);
            if self.external_velocity.length_squared() < 1e-4 {
                self.external_velocity = Vec3::ZERO;
            }
        }
        let jump_just_pressed = input.jump && !self.prev_jump_held;
        self.prev_jump_held = input.jump;
        self.last_fall_damage = 0.0;

        if jump_just_pressed {
            self.jump_buffer_timer_s = self.jump_buffer_max_s;
        } else {
            self.jump_buffer_timer_s = (self.jump_buffer_timer_s - total_dt).max(0.0);
        }

        if self.grounded {
            self.coyote_timer_s = self.coyote_time_max_s;
            self.jumps_used = 0;
            self.airborne_vel_xz = horiz_move;
            if self.landing_recovery_timer_s > 0.0 {
                self.landing_recovery_timer_s = (self.landing_recovery_timer_s - total_dt).max(0.0);
                if self.jump_state == JumpLifecycleState::HardLanding {
                    horiz_move *= 0.35;
                }
            } else {
                self.jump_state = JumpLifecycleState::Grounded;
            }
        } else {
            self.coyote_timer_s = (self.coyote_timer_s - total_dt).max(0.0);
            let air_ctrl = self.air_control.clamp(0.05, 1.0);
            self.airborne_vel_xz = self
                .airborne_vel_xz
                .lerp(horiz_move, (total_dt * 8.0 * air_ctrl).clamp(0.0, 1.0));
            horiz_move = self.airborne_vel_xz;
        }

        let can_ground_jump = self.grounded || self.coyote_timer_s > 0.0;
        let can_air_jump =
            !can_ground_jump && self.jumps_used < self.max_jumps.max(1) && self.jumps_used > 0;
        if self.jump_buffer_timer_s > 0.0 && (can_ground_jump || can_air_jump) {
            self.velocity_y = self.jump_speed.max(3.5);
            self.grounded = false;
            self.coyote_timer_s = 0.0;
            self.jump_buffer_timer_s = 0.0;
            self.jumps_used = self.jumps_used.saturating_add(1).max(1);
            self.landing_recovery_timer_s = 0.0;
            self.jump_state = JumpLifecycleState::JumpStart;
        }

        // Substep vertical kinematics at <= 1/240s so 30, 60, 120, and 144 FPS achieve identical apex height!
        let steps = ((total_dt * 240.0).ceil() as usize).clamp(1, 24);
        let sub_dt = total_dt / steps as f32;
        let base_grav = if self.gravity < -1.0 {
            self.gravity
        } else {
            -23.5
        };
        for _ in 0..steps {
            self.position.x += horiz_move.x * sub_dt;
            self.position.z += horiz_move.z * sub_dt;

            let grav_mult = if !self.grounded && self.velocity_y < 0.0 {
                1.35 // Crisp natural downward fall (eliminates floaty moon-jump feel!)
            } else if !self.grounded && self.velocity_y > 0.5 && !input.jump {
                1.65 // Short-hop cut when Space is tapped lightly
            } else {
                1.0
            };
            self.velocity_y = (self.velocity_y + base_grav * grav_mult * sub_dt).max(-38.0);
            self.position.y += self.velocity_y * sub_dt;

            if self.use_flat_ground_clamp && self.position.y <= self.ground_y {
                let impact_speed = -self.velocity_y;
                self.position.y = self.ground_y;
                self.velocity_y = 0.0;
                if !self.grounded {
                    self.record_landing(impact_speed);
                }
            } else if !self.grounded {
                self.jump_state = if self.velocity_y > self.jump_speed * 0.78 {
                    JumpLifecycleState::JumpStart
                } else if self.velocity_y > 1.0 {
                    JumpLifecycleState::Ascending
                } else if self.velocity_y >= -1.0 {
                    JumpLifecycleState::Apex
                } else {
                    JumpLifecycleState::Falling
                };
            }
        }

        self.update_camera(camera, dt);

        horiz_move.length()
    }

    /// Updates the view from the controller's current transform without integrating movement.
    /// Use this when another authoritative motor owns position and velocity.
    pub fn update_camera(&mut self, camera: &mut Camera, dt: f32) {
        // Camera perspective is independent of MovementMode.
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
    }

    /// UE5 `USpringArmComponent` Camera Collision pass: sweeps a sphere probe from the player focus
    /// toward the desired camera boom position against `obstacles`, pulling in instantly on wall hit
    /// and gliding smoothly back out when unobstructed.
    pub fn resolve_camera_collision(
        &self,
        camera: &mut Camera,
        obstacles: &[ObstacleBox],
        dt: f32,
    ) {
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
        let safe_pos =
            resolve_camera_spring_arm(focus, raw_target, self.camera_probe_radius, obstacles);

        let cur_dist = (camera.position - focus).length();
        let safe_dist = (safe_pos - focus).length();
        // Pull in immediately on wall hit (zero wall-clip frames), smoothly extend back when clear!
        let blend_speed = if safe_dist < cur_dist - 0.02 {
            30.0
        } else {
            9.0
        };
        camera.position = camera
            .position
            .lerp(safe_pos, (dt * blend_speed).clamp(0.0, 1.0));
        camera.target = focus;
    }

    pub fn rotation(&self) -> Quat {
        Quat::from_rotation_y(self.yaw)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collision::{CharacterCollider, ObstacleBox};

    #[test]
    fn camera_relative_right_input_uses_rh_screen_right_for_camera_forward() {
        assert_eq!(camera_relative_wish(Vec3::Z, 0.0, 1.0), Vec3::NEG_X);
        assert_eq!(camera_relative_wish(Vec3::NEG_Z, 0.0, 1.0), Vec3::X);
        assert_eq!(camera_relative_wish(Vec3::Z, 1.0, 0.0), Vec3::Z);
        assert_eq!(camera_relative_wish(Vec3::ZERO, 1.0, 0.0), Vec3::NEG_Z);
    }

    #[test]
    fn leaving_a_platform_expires_coyote_time_instead_of_granting_air_jumps() {
        let platform = ObstacleBox {
            min: Vec3::new(-1.0, 0.0, -1.0),
            max: Vec3::new(1.0, 2.0, 1.0),
        };
        let mut player = PlayerController {
            position: Vec3::new(0.0, 2.0, 0.0),
            ..Default::default()
        };
        let mut camera = Camera::default();
        let collider = CharacterCollider::default();
        let dt = 1.0 / 60.0;
        player.update(PlayerInput::default(), dt, &mut camera);
        let on_platform = collider.resolve(player.position, &[platform]);
        assert!(on_platform.grounded);
        player.apply_collision_result(on_platform.position, on_platform.grounded);

        // Move beyond the platform footprint, as the external movement solver would.
        player.position.x = 2.0;
        let off_platform = collider.resolve(player.position, &[platform]);
        assert!(!off_platform.grounded);
        player.apply_collision_result(off_platform.position, off_platform.grounded);
        assert!(!player.grounded);
        for _ in 0..10 {
            player.update(PlayerInput::default(), dt, &mut camera);
            let result = collider.resolve(player.position, &[platform]);
            player.apply_collision_result(result.position, result.grounded);
        }
        assert!(player.position.y < 2.0);
        assert_eq!(player.coyote_timer_s, 0.0);
        player.update(
            PlayerInput {
                jump: true,
                ..Default::default()
            },
            dt,
            &mut camera,
        );
        assert!(
            player.velocity_y < 0.0,
            "jump after coyote time must not reverse the fall"
        );
    }

    #[test]
    fn collision_landings_and_jump_takeoff_preserve_vertical_state() {
        let mut player = PlayerController {
            grounded: false,
            position: Vec3::new(0.0, 3.0, 0.0),
            velocity_y: -20.0,
            ..Default::default()
        };
        player.apply_collision_result(Vec3::new(0.0, 2.0, 0.0), true);
        assert!(player.grounded);
        assert_eq!(player.velocity_y, 0.0);
        assert_eq!(player.jump_state, JumpLifecycleState::HardLanding);
        assert!(player.last_fall_damage > 0.0);

        player.grounded = false;
        player.velocity_y = 6.0;
        player.apply_collision_result(Vec3::new(0.0, 2.05, 0.0), true);
        assert!(!player.grounded);
        assert_eq!(player.velocity_y, 6.0);
    }

    #[test]
    fn coyote_jump_is_allowed_briefly_after_losing_support() {
        let mut player = PlayerController {
            position: Vec3::new(0.0, 2.0, 0.0),
            ..Default::default()
        };
        let mut camera = Camera::default();
        player.apply_collision_result(player.position, false);
        player.update(
            PlayerInput {
                jump: true,
                ..Default::default()
            },
            1.0 / 60.0,
            &mut camera,
        );
        assert!(player.velocity_y > 0.0);
        assert!(!player.grounded);
        assert_eq!(player.jumps_used, 1);
    }

    #[test]
    fn rapier_support_loss_eventually_starts_falling() {
        use engine_core::{world::Entity, EngineContext};
        use engine_physics::{BodyKind, ColliderShapeDesc, PhysicsWorld, RigidBodyDesc};

        let ctx = EngineContext::new();
        let platform = ctx.world.write().spawn(Entity::new("Platform"));
        let mut physics = PhysicsWorld::default();
        physics.add_body(
            platform,
            Vec3::new(0.0, 1.0, 0.0),
            Quat::IDENTITY,
            &RigidBodyDesc {
                kind: BodyKind::Static,
                shape: ColliderShapeDesc::Box {
                    half_extents: [1.0, 1.0, 1.0],
                },
                ..Default::default()
            },
        );
        let mut player = PlayerController {
            position: Vec3::new(0.0, 2.0, 0.0),
            ..Default::default()
        };
        let mut camera = Camera::default();
        let dt = 1.0 / 60.0;
        let mut previous = player.position;
        player.update(PlayerInput::default(), dt, &mut camera);
        let result = physics.move_character_capsule(
            previous,
            player.position - previous,
            0.36,
            1.75,
            0.42,
            46.0,
            dt,
            None,
        );
        player.apply_collision_result(result.position, result.grounded);
        assert!(player.grounded);

        // Walk off the ledge using the same controller/solver sequence as PIE.
        player.movement_mode = MovementMode::Tank;
        player.yaw = std::f32::consts::FRAC_PI_2;
        for _ in 0..50 {
            previous = player.position;
            player.update(
                PlayerInput {
                    forward: 1.0,
                    ..Default::default()
                },
                dt,
                &mut camera,
            );
            let result = physics.move_character_capsule(
                previous,
                player.position - previous,
                0.36,
                1.75,
                0.42,
                46.0,
                dt,
                None,
            );
            player.apply_collision_result(result.position, result.grounded);
        }
        assert!(player.position.x > 1.5);
        assert!(!player.grounded);
        assert!(player.position.y < 1.9);
        assert_eq!(player.coyote_timer_s, 0.0);
    }

    #[test]
    fn jump_trajectory_is_stable_across_common_render_frame_rates() {
        fn run_jump(frame_dt: f32) -> (f32, f32, bool, bool, bool) {
            let mut player = PlayerController::default();
            let mut camera = Camera::default();
            let mut peak_y = player.position.y;
            let mut elapsed = 0.0;
            let mut saw_rise = false;
            let mut saw_apex = false;
            let mut saw_fall = false;

            player.update(
                PlayerInput {
                    jump: true,
                    ..Default::default()
                },
                frame_dt,
                &mut camera,
            );
            peak_y = peak_y.max(player.position.y);
            elapsed += frame_dt;
            for _ in 0..180 {
                player.update(
                    PlayerInput {
                        jump: true,
                        ..Default::default()
                    },
                    frame_dt,
                    &mut camera,
                );
                peak_y = peak_y.max(player.position.y);
                elapsed += frame_dt;
                saw_rise |= matches!(
                    player.jump_state,
                    JumpLifecycleState::JumpStart | JumpLifecycleState::Ascending
                );
                saw_apex |= player.jump_state == JumpLifecycleState::Apex;
                saw_fall |= player.jump_state == JumpLifecycleState::Falling;
                if player.grounded && elapsed > 0.1 {
                    return (peak_y, elapsed, saw_rise, saw_apex, saw_fall);
                }
            }
            panic!("jump did not land within the expected interval");
        }

        let baseline = run_jump(1.0 / 60.0);
        assert!(
            baseline.0 > 0.75 && baseline.0 < 1.2,
            "unexpected jump height: {} m",
            baseline.0
        );
        assert!(
            baseline.1 > 0.35 && baseline.1 < 0.85,
            "unexpected airtime: {} s",
            baseline.1
        );
        assert!(
            baseline.2 && baseline.3 && baseline.4,
            "jump must report rise, apex, and fall phases"
        );

        for fps in [30.0_f32, 120.0, 144.0] {
            let result = run_jump(1.0 / fps);
            assert!(
                (result.0 - baseline.0).abs() < 0.035,
                "apex differs at {fps} FPS: {} m vs {} m",
                result.0,
                baseline.0
            );
            assert!(
                (result.1 - baseline.1).abs() < 0.06,
                "airtime differs at {fps} FPS: {} s vs {} s",
                result.1,
                baseline.1
            );
            assert!(
                result.2 && result.3 && result.4,
                "missing airborne phase at {fps} FPS"
            );
        }
    }
}
