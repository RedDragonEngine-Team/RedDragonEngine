//! Analytical Foot IK, Ground Normal Alignment, Pelvis Offset & Stance-Phase World Foot Lock.
//! Pins the planted foot in world space during stance phase so zero foot sliding can ever occur!

use super::profile::{FootSide, GroundQuery, LocomotionEvent, LocomotionProfile};
use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};

/// Per-foot world-space stance lock & ground adaptation state.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FootIkChannel {
    pub locked_world_pos: Option<Vec3>,
    pub lock_alpha: f32,
    pub target_world_pos: Vec3,
    pub slope_rotation: Quat,
    pub ground_delta_y: f32,
    was_in_stance: bool,
}

/// Dual-foot IK + Pelvis Offset + Stance Foot Lock solver.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FootIkSolver {
    pub left: FootIkChannel,
    pub right: FootIkChannel,
    pub pelvis_offset_y: f32,
}

impl FootIkSolver {
    /// Steps stance-phase world locking, terrain height/normal traces, pelvis drop, and footstep events.
    #[allow(clippy::too_many_arguments)]
    pub fn update(
        &mut self,
        actor_pos: Vec3,
        actor_rot: Quat,
        anim_left_local: Vec3,
        anim_right_local: Vec3,
        gait_phase: f32,
        is_stationary: bool,
        ground: &dyn GroundQuery,
        profile: &LocomotionProfile,
        dt: f32,
        events: &mut Vec<LocomotionEvent>,
    ) {
        // Standard bipedal stance windows along normalized gait cycle [0..1):
        // Left foot planted in [0.04 .. 0.48], Right foot planted in [0.54 .. 0.98]
        let left_in_stance = is_stationary || (0.04..=0.48).contains(&gait_phase);
        let right_in_stance = is_stationary || (0.54..=0.98).contains(&gait_phase);

        let raw_left_world = actor_pos + actor_rot * anim_left_local;
        let raw_right_world = actor_pos + actor_rot * anim_right_local;

        Self::step_single_foot(
            &mut self.left,
            FootSide::Left,
            raw_left_world,
            actor_pos.y,
            left_in_stance,
            !is_stationary,
            ground,
            profile,
            dt,
            events,
        );
        Self::step_single_foot(
            &mut self.right,
            FootSide::Right,
            raw_right_world,
            actor_pos.y,
            right_in_stance,
            !is_stationary,
            ground,
            profile,
            dt,
            events,
        );

        // Pelvis drops smoothly toward the lower foot so knees never hyper-extend on stairs/slopes
        let target_pelvis = self
            .left
            .ground_delta_y
            .min(self.right.ground_delta_y)
            .clamp(-profile.max_pelvis_drop, 0.25);
        self.pelvis_offset_y +=
            (target_pelvis - self.pelvis_offset_y) * (dt * 12.0).clamp(0.0, 1.0);
    }

    #[allow(clippy::too_many_arguments)]
    fn step_single_foot(
        ch: &mut FootIkChannel,
        side: FootSide,
        raw_world: Vec3,
        actor_base_y: f32,
        in_stance: bool,
        emit_footstep_on_plant: bool,
        ground: &dyn GroundQuery,
        profile: &LocomotionProfile,
        dt: f32,
        events: &mut Vec<LocomotionEvent>,
    ) {
        let sample = ground.sample_ground(raw_world);
        ch.ground_delta_y = sample.height_y - actor_base_y;

        // Align ankle rotation to terrain/stair surface normal
        let n = sample.normal.normalize_or_zero();
        let target_rot = if n.length_squared() > 0.5 {
            Quat::from_rotation_arc(Vec3::Y, n)
        } else {
            Quat::IDENTITY
        };
        ch.slope_rotation = ch
            .slope_rotation
            .slerp(target_rot, (dt * 14.0).clamp(0.0, 1.0));

        if in_stance {
            // Heel-strike transition: pin exact world XZ + ground Y with immediate 1.0 lock (zero pop because swing_adjusted == planted at contact!)
            if !ch.was_in_stance || ch.locked_world_pos.is_none() {
                let planted = Vec3::new(raw_world.x, sample.height_y, raw_world.z);
                ch.locked_world_pos = Some(planted);
                ch.lock_alpha = 1.0;
                if emit_footstep_on_plant && !ch.was_in_stance {
                    events.push(LocomotionEvent::Footstep {
                        foot: side,
                        world_pos: planted,
                        surface: sample.surface,
                        weight: profile.footstep_weight,
                        camera_shake: profile.footstep_camera_shake,
                    });
                }
            }
            // Release lock smoothly if root moved unrealistically far (teleport/knockback safety)
            if let Some(lock_p) = ch.locked_world_pos {
                if lock_p.distance_squared(raw_world) > 1.35 * 1.35 {
                    ch.locked_world_pos =
                        Some(Vec3::new(raw_world.x, sample.height_y, raw_world.z));
                }
            }
            ch.lock_alpha = (ch.lock_alpha + dt * profile.foot_lock_blend_speed).min(1.0);
        } else {
            // Swing phase: smoothly blend back from locked world anchor to animated swing trajectory
            ch.lock_alpha = (ch.lock_alpha - dt * profile.foot_lock_blend_speed).max(0.0);
            if ch.lock_alpha <= 0.01 {
                ch.locked_world_pos = None;
            }
        }
        ch.was_in_stance = in_stance;

        let swing_adjusted = Vec3::new(raw_world.x, raw_world.y.max(sample.height_y), raw_world.z);
        ch.target_world_pos = if let Some(locked) = ch.locked_world_pos {
            swing_adjusted.lerp(locked, ch.lock_alpha)
        } else {
            swing_adjusted
        };
    }
}
