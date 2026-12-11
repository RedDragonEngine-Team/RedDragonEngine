//! Advanced Character Physics Controller & Active-Ragdoll Bridge (`engine_physics::character`).
//!
//! Integrates SI body mass, capsule ground/slope alignment, stair step-up, dynamic platform velocity
//! inheritance, rigid-body push impulses, impact knockback/balance loss, and smooth transitions
//! between Kinematic, Active-Ragdoll (PD spring driven), and Full Ragdoll states.

use crate::materials::STANDARD_GRAVITY_M_S2;
use glam::Vec3;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CharacterPhysicsMode {
    KinematicControlled,
    ActiveRagdoll,
    FullRagdoll,
    Recovering,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CharacterPhysicsConfig {
    pub mass_kg: f32,
    pub capsule_radius_m: f32,
    pub capsule_height_m: f32,
    pub max_walk_speed_m_s: f32,
    pub max_sprint_speed_m_s: f32,
    pub ground_accel_m_s2: f32,
    pub air_control_factor: f32,
    pub jump_speed_m_s: f32,
    pub max_slope_deg: f32,
    pub step_height_m: f32,
    pub push_force_n: f32,
    /// Impact impulse (N·s) above which the character loses balance into ActiveRagdoll/FullRagdoll.
    pub stagger_impulse_threshold: f32,
    pub ragdoll_impulse_threshold: f32,
}

impl Default for CharacterPhysicsConfig {
    fn default() -> Self {
        Self {
            mass_kg: 75.0,
            capsule_radius_m: 0.35,
            capsule_height_m: 1.78,
            max_walk_speed_m_s: 3.2,
            max_sprint_speed_m_s: 6.2,
            ground_accel_m_s2: 28.0,
            air_control_factor: 0.25,
            jump_speed_m_s: 5.4,
            max_slope_deg: 46.0,
            step_height_m: 0.36,
            push_force_n: 380.0,
            stagger_impulse_threshold: 180.0,
            ragdoll_impulse_threshold: 420.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CharacterPhysicsState {
    pub position: Vec3,
    pub velocity: Vec3,
    pub grounded: bool,
    pub ground_normal: Vec3,
    pub platform_velocity: Vec3,
    pub slope_angle_deg: f32,
    /// 1.0 = full upright balance, 0.0 = knocked down.
    pub balance: f32,
    /// 0.0 = purely animated, 1.0 = full physics ragdoll.
    pub ragdoll_blend: f32,
    pub mode: CharacterPhysicsMode,
    pub recovery_timer_s: f32,
    pub last_push_impulse: Vec3,
}

impl CharacterPhysicsState {
    pub fn at(position: Vec3) -> Self {
        Self {
            position,
            velocity: Vec3::ZERO,
            grounded: true,
            ground_normal: Vec3::Y,
            platform_velocity: Vec3::ZERO,
            slope_angle_deg: 0.0,
            balance: 1.0,
            ragdoll_blend: 0.0,
            mode: CharacterPhysicsMode::KinematicControlled,
            recovery_timer_s: 0.0,
            last_push_impulse: Vec3::ZERO,
        }
    }

    /// Evaluates whether a surface with normal `n` is walkable under `config.max_slope_deg`.
    pub fn is_walkable_slope(&self, config: &CharacterPhysicsConfig, normal: Vec3) -> bool {
        let n = normal.normalize_or_zero();
        let angle = n.dot(Vec3::Y).clamp(-1.0, 1.0).acos().to_degrees();
        angle <= config.max_slope_deg
    }

    /// Evaluates whether a vertical step delta `delta_y` can be smoothly climbed.
    pub fn can_step_up(&self, config: &CharacterPhysicsConfig, delta_y: f32) -> bool {
        self.grounded && delta_y > 0.0 && delta_y <= config.step_height_m
    }

    /// Applies an external physical impact impulse (`N·s`) and transitions balance / ragdoll state smoothly.
    pub fn apply_impact_impulse(&mut self, config: &CharacterPhysicsConfig, impulse_n_s: Vec3) {
        if !impulse_n_s.is_finite() {
            return;
        }
        let mag = impulse_n_s.length();
        if !mag.is_finite() || mag <= 1e-4 {
            return;
        }
        let inv_m = 1.0 / config.mass_kg.max(1.0);
        self.velocity += impulse_n_s * inv_m;
        let loss = (mag / config.ragdoll_impulse_threshold.max(1.0)).clamp(0.0, 1.0);
        self.balance = (self.balance - loss).clamp(0.0, 1.0);
        if mag >= config.ragdoll_impulse_threshold || self.balance <= 0.15 {
            self.mode = CharacterPhysicsMode::FullRagdoll;
            self.ragdoll_blend = 1.0;
            self.recovery_timer_s = 1.4;
        } else if mag >= config.stagger_impulse_threshold || self.balance < 0.65 {
            self.mode = CharacterPhysicsMode::ActiveRagdoll;
            self.ragdoll_blend = self.ragdoll_blend.max(0.45);
            self.recovery_timer_s = 0.65;
        }
    }

    /// Computes push impulse (`N·s`) delivered to a dynamic rigid body of mass `target_mass_kg`.
    pub fn compute_push_impulse(
        &mut self,
        config: &CharacterPhysicsConfig,
        push_dir: Vec3,
        dt: f32,
    ) -> Vec3 {
        let dir = Vec3::new(push_dir.x, 0.0, push_dir.z).normalize_or_zero();
        let impulse = dir * (config.push_force_n * dt.max(0.0));
        self.last_push_impulse = impulse;
        impulse
    }

    /// Steps character kinematics, slope sliding, gravity, dynamic platform carry, and ragdoll recovery.
    pub fn step(
        &mut self,
        config: &CharacterPhysicsConfig,
        wish_dir: Vec3,
        sprint: bool,
        jump_pressed: bool,
        ground_height_y: f32,
        ground_normal: Vec3,
        platform_velocity: Vec3,
        dt: f32,
    ) {
        if !dt.is_finite() || dt <= 0.0 || !ground_height_y.is_finite() {
            return;
        }
        let wish_dir = if wish_dir.is_finite() {
            wish_dir
        } else {
            Vec3::ZERO
        };
        let platform_velocity = if platform_velocity.is_finite() {
            platform_velocity
        } else {
            Vec3::ZERO
        };
        let ground_normal = if ground_normal.is_finite() {
            ground_normal
        } else {
            Vec3::Y
        };
        self.ground_normal = ground_normal.normalize_or_zero();
        if self.ground_normal.length_squared() < 1e-6 {
            self.ground_normal = Vec3::Y;
        }
        self.slope_angle_deg = self
            .ground_normal
            .dot(Vec3::Y)
            .clamp(-1.0, 1.0)
            .acos()
            .to_degrees();
        self.platform_velocity = platform_velocity;

        // Recover balance & smoothly blend out of ragdoll once velocity settles
        match self.mode {
            CharacterPhysicsMode::FullRagdoll | CharacterPhysicsMode::ActiveRagdoll => {
                self.recovery_timer_s = (self.recovery_timer_s - dt).max(0.0);
                if self.recovery_timer_s <= 0.0 && self.grounded && self.velocity.length() < 1.2 {
                    self.mode = CharacterPhysicsMode::Recovering;
                }
            }
            CharacterPhysicsMode::Recovering => {
                self.ragdoll_blend = (self.ragdoll_blend - dt * 1.8).max(0.0);
                self.balance = (self.balance + dt * 1.2).min(1.0);
                if self.ragdoll_blend <= 0.01 {
                    self.ragdoll_blend = 0.0;
                    self.balance = 1.0;
                    self.mode = CharacterPhysicsMode::KinematicControlled;
                }
            }
            CharacterPhysicsMode::KinematicControlled => {
                self.balance = (self.balance + dt * 0.8).min(1.0);
            }
        }

        let controllable = matches!(
            self.mode,
            CharacterPhysicsMode::KinematicControlled | CharacterPhysicsMode::Recovering
        );
        if controllable {
            let max_spd = if sprint {
                config.max_sprint_speed_m_s
            } else {
                config.max_walk_speed_m_s
            };
            let flat_wish = Vec3::new(wish_dir.x, 0.0, wish_dir.z).normalize_or_zero();
            let target_horiz = flat_wish * max_spd;
            let accel = if self.grounded {
                config.ground_accel_m_s2
            } else {
                config.ground_accel_m_s2 * config.air_control_factor
            };
            let cur_horiz = Vec3::new(self.velocity.x, 0.0, self.velocity.z);
            let delta = target_horiz - cur_horiz;
            let max_step = accel * dt;
            let new_horiz = if delta.length() <= max_step {
                target_horiz
            } else {
                cur_horiz + delta.normalize_or_zero() * max_step
            };
            self.velocity.x = new_horiz.x;
            self.velocity.z = new_horiz.z;

            if jump_pressed && self.grounded && self.is_walkable_slope(config, self.ground_normal) {
                self.velocity.y = config.jump_speed_m_s;
                self.grounded = false;
            }
        }

        // Steep slope sliding
        if self.grounded && !self.is_walkable_slope(config, self.ground_normal) {
            let slide_dir = (Vec3::NEG_Y
                - self.ground_normal * Vec3::NEG_Y.dot(self.ground_normal))
            .normalize_or_zero();
            self.velocity += slide_dir * (STANDARD_GRAVITY_M_S2 * 0.85 * dt);
        }

        // Gravity & integration
        if !self.grounded {
            self.velocity.y -= STANDARD_GRAVITY_M_S2 * dt;
        }
        let carry = if self.grounded {
            self.platform_velocity
        } else {
            Vec3::ZERO
        };
        self.position += (self.velocity + carry) * dt;

        // Ground snap / stair step-up
        let height_diff = ground_height_y - self.position.y;
        if self.position.y <= ground_height_y
            || (self.grounded && height_diff > 0.0 && height_diff <= config.step_height_m)
        {
            self.position.y = ground_height_y;
            if self.velocity.y < 0.0 {
                self.velocity.y = 0.0;
            }
            self.grounded = true;
            if matches!(
                self.mode,
                CharacterPhysicsMode::FullRagdoll | CharacterPhysicsMode::ActiveRagdoll
            ) {
                self.velocity.x *= (1.0 - 4.0 * dt).clamp(0.0, 1.0);
                self.velocity.z *= (1.0 - 4.0 * dt).clamp(0.0, 1.0);
            }
        } else {
            self.grounded = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_character_walk_jump_slope_stair_and_ragdoll_recovery() {
        let cfg = CharacterPhysicsConfig::default();
        let mut ch = CharacterPhysicsState::at(Vec3::ZERO);

        // 1. Walk + stair step-up (0.25m <= 0.36m)
        assert!(ch.can_step_up(&cfg, 0.25));
        assert!(!ch.can_step_up(&cfg, 0.60));
        ch.step(
            &cfg,
            Vec3::Z,
            false,
            false,
            0.25,
            Vec3::Y,
            Vec3::new(1.0, 0.0, 0.0),
            1.0 / 60.0,
        );
        assert!((ch.position.y - 0.25).abs() < 1e-4);
        assert!(
            ch.position.x > 0.0,
            "Character should inherit dynamic platform velocity"
        );

        // 2. Jump
        ch.step(
            &cfg,
            Vec3::ZERO,
            false,
            true,
            0.25,
            Vec3::Y,
            Vec3::ZERO,
            1.0 / 60.0,
        );
        assert!(!ch.grounded && ch.velocity.y > 4.0);

        // 3. Heavy impact -> FullRagdoll -> smooth recovery back to KinematicControlled
        ch.apply_impact_impulse(&cfg, Vec3::new(500.0, 100.0, 0.0));
        assert_eq!(ch.mode, CharacterPhysicsMode::FullRagdoll);
        assert!(ch.ragdoll_blend >= 0.99);
        for _ in 0..240 {
            ch.step(
                &cfg,
                Vec3::ZERO,
                false,
                false,
                0.0,
                Vec3::Y,
                Vec3::ZERO,
                1.0 / 60.0,
            );
        }
        assert_eq!(ch.mode, CharacterPhysicsMode::KinematicControlled);
        assert!(ch.ragdoll_blend < 0.01);
    }
}
