//! Universal Hit Reaction, Directional Impact, Posture/Stagger, Knockdown/Get-Up,
//! Physical Animation Spring Recoil, and Physics-Synced Jump State Machine
//! (`engine_animation::combat_reactions`).

use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum HitDirection {
    Front,
    Back,
    Left,
    Right,
    Above,
    Below,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum HitIntensity {
    Light,
    Medium,
    Heavy,
    Critical,
    Knockdown,
    Defeat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ReactionPhase {
    None,
    Flinch,
    Stagger,
    KnockdownFall,
    GroundedDown,
    GetUpSupine,
    GetUpProne,
    Defeated,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum JumpPhase {
    #[default]
    Grounded,
    JumpStart,
    JumpRise,
    JumpApex,
    FallLoop,
    Landing,
    HardLanding,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HitInfo {
    pub origin_world: Vec3,
    pub damage: f32,
    pub posture_damage: f32,
    pub knockback_force: f32,
    pub is_critical: bool,
    pub is_lethal: bool,
}

/// Computes impact direction in the target character's local coordinate frame.
pub fn compute_local_hit_direction(
    target_pos: Vec3,
    target_yaw_rad: f32,
    impact_origin: Vec3,
) -> HitDirection {
    let delta = impact_origin - target_pos;
    if delta.y.abs() > delta.x.hypot(delta.z) * 1.45 && delta.y.abs() > 0.75 {
        return if delta.y > 0.0 {
            HitDirection::Above
        } else {
            HitDirection::Below
        };
    }
    let fwd = Vec3::new(target_yaw_rad.sin(), 0.0, target_yaw_rad.cos());
    // In Mixamo/right-handed character space (`+Z` forward, `+Y` up), `+X` is skeletal Left and `-X` is skeletal Right (`fwd.cross(Y)`).
    let right = Vec3::new(-target_yaw_rad.cos(), 0.0, target_yaw_rad.sin());
    let flat = Vec3::new(delta.x, 0.0, delta.z).normalize_or_zero();
    let f_dot = flat.dot(fwd);
    let r_dot = flat.dot(right);
    if f_dot.abs() >= r_dot.abs() {
        if f_dot >= 0.0 {
            HitDirection::Front
        } else {
            HitDirection::Back
        }
    } else if r_dot >= 0.0 {
        HitDirection::Right
    } else {
        HitDirection::Left
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PostureState {
    pub posture: f32,
    pub max_posture: f32,
    pub recovery_per_s: f32,
    pub super_armor: bool,
    pub invulnerable: bool,
}

impl Default for PostureState {
    fn default() -> Self {
        Self {
            posture: 100.0,
            max_posture: 100.0,
            recovery_per_s: 16.0,
            super_armor: false,
            invulnerable: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HitReactionController {
    pub phase: ReactionPhase,
    pub direction: HitDirection,
    pub intensity: HitIntensity,
    pub elapsed_s: f32,
    pub duration_s: f32,
    pub variant_cursor: u8,
    pub spring_pitch_rad: f32,
    pub spring_roll_rad: f32,
    pub spring_vel_pitch: f32,
    pub spring_vel_roll: f32,
    pub knockback_vel: Vec3,
    pub posture: PostureState,
}

impl Default for HitReactionController {
    fn default() -> Self {
        Self {
            phase: ReactionPhase::None,
            direction: HitDirection::Front,
            intensity: HitIntensity::Light,
            elapsed_s: 0.0,
            duration_s: 0.0,
            variant_cursor: 0,
            spring_pitch_rad: 0.0,
            spring_roll_rad: 0.0,
            spring_vel_pitch: 0.0,
            spring_vel_roll: 0.0,
            knockback_vel: Vec3::ZERO,
            posture: PostureState::default(),
        }
    }
}

impl HitReactionController {
    pub fn apply_hit(
        &mut self,
        target_pos: Vec3,
        target_yaw_rad: f32,
        hit: &HitInfo,
    ) -> HitIntensity {
        if self.phase == ReactionPhase::Defeated || self.posture.invulnerable {
            return HitIntensity::Light;
        }
        self.direction = compute_local_hit_direction(target_pos, target_yaw_rad, hit.origin_world);
        self.variant_cursor = self.variant_cursor.wrapping_add(1) % 3;

        let push_dir = Vec3::new(
            target_pos.x - hit.origin_world.x,
            0.0,
            target_pos.z - hit.origin_world.z,
        )
        .normalize_or_zero();
        if hit.is_lethal {
            self.intensity = HitIntensity::Defeat;
            self.phase = ReactionPhase::Defeated;
            self.elapsed_s = 0.0;
            self.duration_s = 2.4;
            self.knockback_vel = push_dir * (hit.knockback_force * 0.65).clamp(1.5, 7.0);
            return HitIntensity::Defeat;
        }

        self.posture.posture = (self.posture.posture - hit.posture_damage).max(0.0);
        let broken_posture = self.posture.posture <= 0.01 && !self.posture.super_armor;

        // Apply physical animation spring impulse to torso/head
        let imp_mag = if hit.is_critical {
            14.0
        } else if hit.damage >= 35.0 {
            10.0
        } else {
            6.5
        };
        match self.direction {
            HitDirection::Front => self.spring_vel_pitch -= imp_mag,
            HitDirection::Back => self.spring_vel_pitch += imp_mag,
            HitDirection::Left => self.spring_vel_roll += imp_mag,
            HitDirection::Right => self.spring_vel_roll -= imp_mag,
            HitDirection::Above => self.spring_vel_pitch -= imp_mag * 0.7,
            HitDirection::Below => self.spring_vel_pitch += imp_mag * 0.7,
        }

        if broken_posture || hit.knockback_force >= 12.0 {
            self.intensity = HitIntensity::Knockdown;
            self.phase = ReactionPhase::KnockdownFall;
            self.elapsed_s = 0.0;
            self.duration_s = 0.65;
            self.posture.posture = self.posture.max_posture;
            self.knockback_vel = push_dir * hit.knockback_force.clamp(3.0, 9.5);
        } else if self.posture.super_armor {
            self.intensity = HitIntensity::Light;
        } else if hit.is_critical || hit.damage >= 42.0 {
            self.intensity = HitIntensity::Critical;
            self.phase = ReactionPhase::Stagger;
            self.elapsed_s = 0.0;
            self.duration_s = 0.52;
            self.knockback_vel = push_dir * hit.knockback_force.clamp(1.8, 6.5);
        } else if hit.damage >= 24.0 {
            self.intensity = HitIntensity::Heavy;
            self.phase = ReactionPhase::Stagger;
            self.elapsed_s = 0.0;
            self.duration_s = 0.42;
            self.knockback_vel = push_dir * hit.knockback_force.clamp(1.0, 4.5);
        } else {
            self.intensity = HitIntensity::Light;
            self.phase = ReactionPhase::Flinch;
            self.elapsed_s = 0.0;
            self.duration_s = 0.24;
            self.knockback_vel = push_dir * hit.knockback_force.clamp(0.4, 2.5);
        }
        self.intensity
    }

    /// Advances reaction state machine, damped physical animation spring, and knockback decay.
    /// Returns the horizontal knockback displacement for this frame (to be resolved via PhysicsWorld!).
    pub fn tick(&mut self, dt: f32) -> Vec3 {
        // Critically damped spring for Physical Animation upper-body hit recoil
        let k = 140.0_f32;
        let damp = 18.0_f32;
        let acc_p = -k * self.spring_pitch_rad - damp * self.spring_vel_pitch;
        let acc_r = -k * self.spring_roll_rad - damp * self.spring_vel_roll;
        self.spring_vel_pitch += acc_p * dt;
        self.spring_vel_roll += acc_r * dt;
        self.spring_pitch_rad =
            (self.spring_pitch_rad + self.spring_vel_pitch * dt).clamp(-0.55, 0.55);
        self.spring_roll_rad =
            (self.spring_roll_rad + self.spring_vel_roll * dt).clamp(-0.55, 0.55);

        if self.phase == ReactionPhase::None {
            self.posture.posture = (self.posture.posture + self.posture.recovery_per_s * dt)
                .min(self.posture.max_posture);
        } else if self.phase != ReactionPhase::Defeated {
            self.elapsed_s += dt;
            if self.elapsed_s >= self.duration_s {
                self.elapsed_s = 0.0;
                match self.phase {
                    ReactionPhase::KnockdownFall => {
                        self.phase = ReactionPhase::GroundedDown;
                        self.duration_s = 0.75;
                    }
                    ReactionPhase::GroundedDown => {
                        self.phase = if self.direction == HitDirection::Back {
                            ReactionPhase::GetUpProne
                        } else {
                            ReactionPhase::GetUpSupine
                        };
                        self.duration_s = 0.55;
                    }
                    _ => {
                        self.phase = ReactionPhase::None;
                        self.duration_s = 0.0;
                    }
                }
            }
        }

        let disp = self.knockback_vel * dt;
        self.knockback_vel *= (1.0 - dt * 8.5).max(0.0);
        disp
    }

    pub fn spine_recoil_quat(&self) -> Quat {
        Quat::from_euler(
            glam::EulerRot::XYZ,
            self.spring_pitch_rad,
            0.0,
            self.spring_roll_rad,
        )
    }

    /// Applies hit recoil in character/actor space regardless of per-bone Mixamo local rest twist,
    /// keeping front/back/left/right bends anatomically accurate on upper spine & head bones.
    pub fn apply_actor_space_recoil(
        &self,
        skeleton: &crate::Skeleton,
        poses: &mut [crate::BoneTransform],
        weighted_bones: &[(usize, f32)],
    ) {
        if (self.spring_pitch_rad.abs() + self.spring_roll_rad.abs()) <= 1e-4 {
            return;
        }
        for &(bi, weight) in weighted_bones {
            if bi >= poses.len() || bi >= skeleton.bones.len() || weight.abs() <= 1e-4 {
                continue;
            }
            let globals = skeleton.compute_global_bone_matrices(poses);
            let parent_rot = skeleton.bones[bi]
                .parent
                .and_then(|pi| globals.get(pi))
                .map(|m| Quat::from_mat4(m).normalize())
                .filter(|q| q.is_finite())
                .unwrap_or(Quat::IDENTITY);
            let q_actor = Quat::from_euler(
                glam::EulerRot::XYZ,
                self.spring_pitch_rad * weight,
                0.0,
                self.spring_roll_rad * weight,
            );
            let q_local = parent_rot.conjugate() * q_actor * parent_rot;
            let next_rot = (q_local * poses[bi].rotation).normalize();
            if next_rot.is_finite() {
                poses[bi].rotation = next_rot;
            }
        }
    }

    pub fn blocks_movement(&self) -> bool {
        matches!(
            self.phase,
            ReactionPhase::Stagger
                | ReactionPhase::KnockdownFall
                | ReactionPhase::GroundedDown
                | ReactionPhase::GetUpSupine
                | ReactionPhase::GetUpProne
                | ReactionPhase::Defeated
        )
    }
}

/// Physics-synced Jump State Machine (JumpStart -> JumpRise -> JumpApex -> FallLoop -> Landing/HardLanding).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct JumpPhaseMachine {
    pub phase: JumpPhase,
    pub phase_time_s: f32,
    pub peak_y: f32,
    pub airborne_time_s: f32,
    pub coyote_timer_s: f32,
}

impl JumpPhaseMachine {
    pub fn tick(&mut self, pos_y: f32, vel_y: f32, grounded: bool, dt: f32) -> JumpPhase {
        self.phase_time_s += dt;
        if grounded {
            self.coyote_timer_s = 0.12;
            match self.phase {
                JumpPhase::JumpRise | JumpPhase::JumpApex | JumpPhase::FallLoop => {
                    let drop = (self.peak_y - pos_y).max(0.0);
                    self.phase = if drop > 2.8 || self.airborne_time_s > 0.85 {
                        JumpPhase::HardLanding
                    } else {
                        JumpPhase::Landing
                    };
                    self.phase_time_s = 0.0;
                    self.airborne_time_s = 0.0;
                }
                JumpPhase::Landing | JumpPhase::HardLanding => {
                    let dur = if self.phase == JumpPhase::HardLanding {
                        0.35
                    } else {
                        0.18
                    };
                    if self.phase_time_s >= dur {
                        self.phase = JumpPhase::Grounded;
                        self.phase_time_s = 0.0;
                    }
                }
                JumpPhase::JumpStart => {
                    if vel_y > 0.2 {
                        self.phase = JumpPhase::JumpRise;
                        self.phase_time_s = 0.0;
                    } else if self.phase_time_s > 0.15 {
                        self.phase = JumpPhase::Grounded;
                    }
                }
                JumpPhase::Grounded => {
                    self.peak_y = pos_y;
                }
            }
        } else {
            self.coyote_timer_s = (self.coyote_timer_s - dt).max(0.0);
            self.airborne_time_s += dt;
            if pos_y > self.peak_y {
                self.peak_y = pos_y;
            }
            if vel_y > 1.2 {
                if self.phase != JumpPhase::JumpRise {
                    self.phase = JumpPhase::JumpRise;
                    self.phase_time_s = 0.0;
                }
            } else if vel_y.abs() <= 1.2 {
                if self.phase != JumpPhase::JumpApex {
                    self.phase = JumpPhase::JumpApex;
                    self.phase_time_s = 0.0;
                }
            } else if self.phase != JumpPhase::FallLoop {
                self.phase = JumpPhase::FallLoop;
                self.phase_time_s = 0.0;
            }
        }
        self.phase
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_directional_hit_reaction_knockdown_getup_and_jump_phases() {
        let mut hrc = HitReactionController::default();
        // Hit from behind
        let dir = compute_local_hit_direction(Vec3::ZERO, 0.0, Vec3::new(0.0, 0.0, -3.0));
        assert_eq!(dir, HitDirection::Back);

        // Mixamo skeletal Right is `-X` at `yaw = 0`, and recoil leans away toward `+X` (`spring_roll_rad < 0`)
        let dir_r = compute_local_hit_direction(Vec3::ZERO, 0.0, Vec3::new(-2.0, 1.0, 0.0));
        assert_eq!(dir_r, HitDirection::Right);
        let mut hrc_side = HitReactionController::default();
        hrc_side.apply_hit(
            Vec3::ZERO,
            0.0,
            &HitInfo {
                origin_world: Vec3::new(-2.0, 1.0, 0.0),
                damage: 20.0,
                posture_damage: 10.0,
                knockback_force: 2.0,
                is_critical: false,
                is_lethal: false,
            },
        );
        let _ = hrc_side.tick(0.02);
        let leaned_up = hrc_side.spine_recoil_quat() * Vec3::Y;
        assert!(
            leaned_up.x > 0.01,
            "Hit on skeletal Right (-X) must recoil away toward +X, got {:?}",
            leaned_up
        );

        // Light hit -> Flinch + physical spring recoil
        let inten = hrc.apply_hit(
            Vec3::ZERO,
            0.0,
            &HitInfo {
                origin_world: Vec3::new(0.0, 1.0, 3.0),
                damage: 15.0,
                posture_damage: 20.0,
                knockback_force: 1.5,
                is_critical: false,
                is_lethal: false,
            },
        );
        assert_eq!(inten, HitIntensity::Light);
        assert_eq!(hrc.phase, ReactionPhase::Flinch);
        let disp = hrc.tick(0.016);
        assert!(disp.length() > 0.0);
        assert!(hrc.spring_pitch_rad.abs() > 0.001);

        // Heavy posture break -> KnockdownFall -> GroundedDown -> GetUpSupine -> None
        let inten2 = hrc.apply_hit(
            Vec3::ZERO,
            0.0,
            &HitInfo {
                origin_world: Vec3::new(0.0, 1.0, 3.0),
                damage: 30.0,
                posture_damage: 90.0,
                knockback_force: 6.0,
                is_critical: true,
                is_lethal: false,
            },
        );
        assert_eq!(inten2, HitIntensity::Knockdown);
        assert_eq!(hrc.phase, ReactionPhase::KnockdownFall);
        assert!(hrc.blocks_movement());
        for _ in 0..45 {
            hrc.tick(0.02);
        }
        assert_eq!(hrc.phase, ReactionPhase::GroundedDown);
        assert!(hrc.blocks_movement());
        for _ in 0..45 {
            hrc.tick(0.02);
        }
        assert_eq!(hrc.phase, ReactionPhase::GetUpSupine);
        assert!(hrc.blocks_movement());
        for _ in 0..35 {
            hrc.tick(0.02);
        }
        assert_eq!(hrc.phase, ReactionPhase::None);
        assert!(!hrc.blocks_movement());

        // Jump state machine phases
        let mut jsm = JumpPhaseMachine::default();
        assert_eq!(jsm.tick(0.0, 5.0, false, 0.016), JumpPhase::JumpRise);
        assert_eq!(jsm.tick(1.4, 0.3, false, 0.016), JumpPhase::JumpApex);
        assert_eq!(jsm.tick(1.0, -3.5, false, 0.016), JumpPhase::FallLoop);
        assert_eq!(jsm.tick(0.0, 0.0, true, 0.016), JumpPhase::Landing);
    }
}
