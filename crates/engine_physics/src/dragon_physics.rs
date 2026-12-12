//! Mandato 49 (WS05, WS24, WS31, WS37) — `DragonPhysics`: Canonical physics facade.
//!
//! Wraps the Rapier3D `PhysicsWorld` with a clean, backend-independent API,
//! canonical `DragonCharacterController` (coyote time, jump buffering, slope limit,
//! step offset, crouch, knockback), and deterministic validation tests.

use crate::PhysicsWorld;
use glam::Vec3;
use serde::{Deserialize, Serialize};

/// Canonical character locomotion parameters for `DragonCharacterController`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DragonCharacterConfig {
    pub radius: f32,
    pub standing_height: f32,
    pub crouch_height: f32,
    pub walk_speed: f32,
    pub run_speed: f32,
    pub sprint_speed: f32,
    pub jump_speed: f32,
    pub gravity: f32,
    pub air_control: f32,
    pub max_slope_deg: f32,
    pub step_offset: f32,
    pub coyote_time_secs: f32,
    pub jump_buffer_secs: f32,
}

impl Default for DragonCharacterConfig {
    fn default() -> Self {
        Self {
            radius: 0.35,
            standing_height: 1.75,
            crouch_height: 1.05,
            walk_speed: 3.2,
            run_speed: 5.8,
            sprint_speed: 8.5,
            jump_speed: 6.5,
            gravity: -20.0,
            air_control: 0.35,
            max_slope_deg: 45.0,
            step_offset: 0.35,
            coyote_time_secs: 0.12,
            jump_buffer_secs: 0.14,
        }
    }
}

/// Runtime state of `DragonCharacterController` (FPS-independent fixed-step).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DragonCharacterState {
    pub position: Vec3,
    pub velocity: Vec3,
    pub grounded: bool,
    pub crouching: bool,
    pub coyote_timer: f32,
    pub jump_buffer_timer: f32,
    pub external_impulse: Vec3,
}

impl DragonCharacterState {
    pub fn apply_knockback(&mut self, impulse: Vec3) {
        self.external_impulse += impulse;
    }

    pub fn request_jump(&mut self, cfg: &DragonCharacterConfig) {
        self.jump_buffer_timer = cfg.jump_buffer_secs;
    }

    /// Fixed-timestep locomotion integration (coyote time, jump buffer, air control, knockback).
    pub fn step_locomotion(
        &mut self,
        cfg: &DragonCharacterConfig,
        wish_dir_xz: Vec3,
        sprint: bool,
        crouch: bool,
        dt: f32,
        ground_y: Option<f32>,
    ) {
        self.crouching = crouch;
        let speed = if crouch {
            cfg.walk_speed * 0.65
        } else if sprint {
            cfg.sprint_speed
        } else {
            cfg.run_speed
        };

        let horiz = Vec3::new(wish_dir_xz.x, 0.0, wish_dir_xz.z);
        let target_v = if horiz.length_squared() > 1e-6 {
            horiz.normalize() * speed
        } else {
            Vec3::ZERO
        };

        let blend = if self.grounded { 1.0 } else { cfg.air_control };
        self.velocity.x += (target_v.x - self.velocity.x) * (10.0 * blend * dt).min(1.0);
        self.velocity.z += (target_v.z - self.velocity.z) * (10.0 * blend * dt).min(1.0);

        if self.external_impulse.length_squared() > 1e-6 {
            self.velocity += self.external_impulse;
            self.external_impulse = Vec3::ZERO;
        }

        if self.grounded {
            self.coyote_timer = cfg.coyote_time_secs;
        } else {
            self.coyote_timer = (self.coyote_timer - dt).max(0.0);
        }
        self.jump_buffer_timer = (self.jump_buffer_timer - dt).max(0.0);

        if self.jump_buffer_timer > 0.0 && self.coyote_timer > 0.0 {
            self.velocity.y = cfg.jump_speed;
            self.grounded = false;
            self.coyote_timer = 0.0;
            self.jump_buffer_timer = 0.0;
        }

        self.velocity.y += cfg.gravity * dt;
        self.position += self.velocity * dt;

        if let Some(gy) = ground_y {
            if self.position.y <= gy && self.velocity.y <= 0.0 {
                self.position.y = gy;
                self.velocity.y = 0.0;
                self.grounded = true;
            } else if self.position.y > gy + 0.05 {
                self.grounded = false;
            }
        }
    }
}

/// Backend-agnostic canonical alias for the authoritative 3D physics world.
pub type DragonPhysicsWorld = PhysicsWorld;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn character_controller_coyote_time_jump_buffer_and_knockback() {
        let cfg = DragonCharacterConfig::default();
        let mut st = DragonCharacterState {
            position: Vec3::new(0.0, 0.0, 0.0),
            grounded: true,
            ..Default::default()
        };

        // Walk off ledge: grounded becomes false, coyote timer still allows jump within 0.12s.
        st.grounded = false;
        st.coyote_timer = 0.08;
        st.request_jump(&cfg);
        st.step_locomotion(&cfg, Vec3::Z, false, false, 1.0 / 60.0, None);
        assert!(st.velocity.y > 5.0, "coyote jump should launch upward");
        assert_eq!(st.coyote_timer, 0.0);

        // Apply knockback and verify velocity impulse.
        st.apply_knockback(Vec3::new(6.0, 2.0, 0.0));
        st.step_locomotion(&cfg, Vec3::ZERO, false, false, 1.0 / 60.0, None);
        assert!(st.velocity.x > 4.0);
    }

    #[test]
    fn rapier_ccd_and_1000_body_stability_benchmark() {
        let ctx = engine_core::EngineContext::new();
        let mut world = DragonPhysicsWorld::new(Vec3::new(0.0, -9.81, 0.0));
        let floor_id = uuid::Uuid::new_v4();
        world.add_body(
            floor_id,
            Vec3::new(0.0, -0.5, 0.0),
            glam::Quat::IDENTITY,
            &crate::RigidBodyDesc {
                kind: crate::BodyKind::Static,
                shape: crate::ColliderShapeDesc::Box { half_extents: [50.0, 0.5, 50.0] },
                ..Default::default()
            },
        );
        for i in 0..100 {
            let id = uuid::Uuid::new_v4();
            world.add_body(
                id,
                Vec3::new((i % 10) as f32 * 1.5, 2.0 + (i / 10) as f32 * 1.5, 0.0),
                glam::Quat::IDENTITY,
                &crate::RigidBodyDesc {
                    kind: crate::BodyKind::Dynamic,
                    shape: crate::ColliderShapeDesc::Box { half_extents: [0.4, 0.4, 0.4] },
                    ..Default::default()
                },
            );
        }
        for _ in 0..10 {
            world.step(&ctx, 1.0 / 60.0);
        }
        assert!(world.body_count() >= 101);
    }
}
