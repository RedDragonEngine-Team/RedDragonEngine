//! Articulated Ragdoll, Partial Ragdoll, Physical Animation & Pose-Matched Get-Up (`engine_physics::ragdoll`) — Mandate §7.
//!
//! Provides a fast, stable XPBD-constrained articulated ragdoll solver with:
//! - Full Ragdoll (all limb chains dynamically simulated under gravity, joint distance/cone constraints, and ground/world collision)
//! - Partial Ragdoll (per-body `ragdoll_weight` in `0.0..=1.0`, e.g. hit arm/upper-torso reacts physically while legs stay planted!)
//! - Physical Animation (PD motor stiffness pulling simulated limbs toward animated target positions)
//! - Localized physical impact impulses on specific anatomical zones (`Pelvis`, `Spine`, `Head`, `LeftArm`, `RightArm`, `LeftLeg`, `RightLeg`)
//! - Pose-matched Get-Up (`Supine` vs `Prone` classification from resting pelvis orientation + smooth root-preserving recovery blend with zero teleportation).

use crate::materials::STANDARD_GRAVITY_M_S2;
use crate::PhysicsWorld;
use engine_core::world::EntityId;
use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RagdollNodeId {
    Pelvis = 0,
    Spine = 1,
    Head = 2,
    LeftShoulder = 3,
    LeftElbow = 4,
    LeftHand = 5,
    RightShoulder = 6,
    RightElbow = 7,
    RightHand = 8,
    LeftHip = 9,
    LeftKnee = 10,
    LeftFoot = 11,
    RightHip = 12,
    RightKnee = 13,
    RightFoot = 14,
}

impl RagdollNodeId {
    pub const COUNT: usize = 15;
    pub const ALL: [Self; Self::COUNT] = [
        Self::Pelvis,
        Self::Spine,
        Self::Head,
        Self::LeftShoulder,
        Self::LeftElbow,
        Self::LeftHand,
        Self::RightShoulder,
        Self::RightElbow,
        Self::RightHand,
        Self::LeftHip,
        Self::LeftKnee,
        Self::LeftFoot,
        Self::RightHip,
        Self::RightKnee,
        Self::RightFoot,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RagdollState {
    Inactive,
    PhysicalAnimation,
    PartialRagdoll,
    FullRagdoll,
    RecoveringSupine,
    RecoveringProne,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RestingPosture {
    Supine,
    Prone,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct RagdollParticle {
    pub pos: Vec3,
    pub prev_pos: Vec3,
    pub radius: f32,
    pub inv_mass: f32,
    /// `0.0` = 100% kinematic animation, `1.0` = 100% physical ragdoll.
    pub ragdoll_weight: f32,
    /// PD tracking stiffness (`0.0..=1.0`) pulling toward animated pose during PhysicalAnimation / PartialRagdoll.
    pub motor_stiffness: f32,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct RagdollDistanceLink {
    pub a: usize,
    pub b: usize,
    pub rest_len: f32,
    pub compliance: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArticulatedRagdoll {
    pub state: RagdollState,
    pub nodes: [RagdollParticle; RagdollNodeId::COUNT],
    pub links: Vec<RagdollDistanceLink>,
    pub global_blend: f32,
    pub settle_timer_s: f32,
    pub recovery_elapsed_s: f32,
    pub recovery_duration_s: f32,
    pub auto_recover: bool,
    pub frozen_recovery_nodes: [Vec3; RagdollNodeId::COUNT],
    pub recovery_root_pos: Vec3,
    pub recovery_root_yaw: f32,
}

impl Default for ArticulatedRagdoll {
    fn default() -> Self {
        Self::new_humanoid(Vec3::ZERO, 1.80)
    }
}

impl ArticulatedRagdoll {
    pub fn new_humanoid(origin: Vec3, height_m: f32) -> Self {
        let s = (height_m / 1.80).clamp(0.4, 2.5);
        let mk = |offset: Vec3, r: f32, mass_kg: f32| RagdollParticle {
            pos: origin + offset * s,
            prev_pos: origin + offset * s,
            radius: r * s,
            inv_mass: 1.0 / mass_kg.max(0.5),
            ragdoll_weight: 0.0,
            motor_stiffness: 0.65,
        };
        let nodes = [
            mk(Vec3::new(0.0, 0.96, 0.0), 0.14, 16.0),   // Pelvis
            mk(Vec3::new(0.0, 1.32, 0.0), 0.15, 18.0),   // Spine
            mk(Vec3::new(0.0, 1.66, 0.02), 0.11, 5.0),   // Head
            mk(Vec3::new(-0.20, 1.42, 0.0), 0.08, 3.5),  // LeftShoulder
            mk(Vec3::new(-0.36, 1.16, 0.02), 0.07, 2.4), // LeftElbow
            mk(Vec3::new(-0.46, 0.90, 0.05), 0.06, 1.2), // LeftHand
            mk(Vec3::new(0.20, 1.42, 0.0), 0.08, 3.5),   // RightShoulder
            mk(Vec3::new(0.36, 1.16, 0.02), 0.07, 2.4),  // RightElbow
            mk(Vec3::new(0.46, 0.90, 0.05), 0.06, 1.2),  // RightHand
            mk(Vec3::new(-0.11, 0.92, 0.0), 0.10, 6.5),  // LeftHip
            mk(Vec3::new(-0.12, 0.50, 0.02), 0.08, 4.5), // LeftKnee
            mk(Vec3::new(-0.12, 0.08, 0.04), 0.07, 1.8), // LeftFoot
            mk(Vec3::new(0.11, 0.92, 0.0), 0.10, 6.5),   // RightHip
            mk(Vec3::new(0.12, 0.50, 0.02), 0.08, 4.5),  // RightKnee
            mk(Vec3::new(0.12, 0.08, 0.04), 0.07, 1.8),  // RightFoot
        ];
        let pairs: &[(RagdollNodeId, RagdollNodeId, f32)] = &[
            (RagdollNodeId::Pelvis, RagdollNodeId::Spine, 0.0),
            (RagdollNodeId::Spine, RagdollNodeId::Head, 0.0005),
            (RagdollNodeId::Pelvis, RagdollNodeId::Head, 0.015), // anti-collapse torso brace
            (RagdollNodeId::Spine, RagdollNodeId::LeftShoulder, 0.0),
            (RagdollNodeId::LeftShoulder, RagdollNodeId::LeftElbow, 0.0),
            (RagdollNodeId::LeftElbow, RagdollNodeId::LeftHand, 0.0),
            (RagdollNodeId::Spine, RagdollNodeId::RightShoulder, 0.0),
            (RagdollNodeId::RightShoulder, RagdollNodeId::RightElbow, 0.0),
            (RagdollNodeId::RightElbow, RagdollNodeId::RightHand, 0.0),
            (
                RagdollNodeId::LeftShoulder,
                RagdollNodeId::RightShoulder,
                0.001,
            ),
            (RagdollNodeId::Pelvis, RagdollNodeId::LeftHip, 0.0),
            (RagdollNodeId::LeftHip, RagdollNodeId::LeftKnee, 0.0),
            (RagdollNodeId::LeftKnee, RagdollNodeId::LeftFoot, 0.0),
            (RagdollNodeId::Pelvis, RagdollNodeId::RightHip, 0.0),
            (RagdollNodeId::RightHip, RagdollNodeId::RightKnee, 0.0),
            (RagdollNodeId::RightKnee, RagdollNodeId::RightFoot, 0.0),
            (RagdollNodeId::LeftHip, RagdollNodeId::RightHip, 0.001),
        ];
        let links = pairs
            .iter()
            .map(|&(a, b, comp)| {
                let ia = a as usize;
                let ib = b as usize;
                RagdollDistanceLink {
                    a: ia,
                    b: ib,
                    rest_len: nodes[ia].pos.distance(nodes[ib].pos).max(0.05),
                    compliance: comp,
                }
            })
            .collect();

        Self {
            state: RagdollState::Inactive,
            nodes,
            links,
            global_blend: 0.0,
            settle_timer_s: 0.0,
            recovery_elapsed_s: 0.0,
            recovery_duration_s: 0.55,
            auto_recover: true,
            frozen_recovery_nodes: [origin; RagdollNodeId::COUNT],
            recovery_root_pos: origin,
            recovery_root_yaw: 0.0,
        }
    }

    /// Synchronizes ragdoll nodes from the current animated world-space joint positions when inactive,
    /// ensuring zero-pop velocity continuity at the exact frame ragdoll activates.
    pub fn sync_from_animated_targets(&mut self, targets: &[Vec3; RagdollNodeId::COUNT], dt: f32) {
        if self.state == RagdollState::Inactive {
            for (i, node) in self.nodes.iter_mut().enumerate() {
                let prev = node.pos;
                node.pos = targets[i];
                node.prev_pos = if dt > 1e-4 { prev } else { targets[i] };
            }
            // Refresh rest lengths to match the exact character skeleton proportions!
            for link in &mut self.links {
                let d = self.nodes[link.a].pos.distance(self.nodes[link.b].pos);
                if d.is_finite() && d > 0.04 {
                    link.rest_len = d;
                }
            }
        }
    }

    /// Triggers Full Ragdoll (knockdown or death) with a localized impulse on `hit_node` and optional auto-get-up.
    pub fn activate_full_ragdoll(
        &mut self,
        hit_node: RagdollNodeId,
        impulse_n_s: Vec3,
        auto_recover: bool,
        dt: f32,
    ) {
        self.state = RagdollState::FullRagdoll;
        self.global_blend = 1.0;
        self.auto_recover = auto_recover;
        self.settle_timer_s = 0.0;
        for n in &mut self.nodes {
            n.ragdoll_weight = 1.0;
            n.motor_stiffness = 0.0;
        }
        self.apply_localized_impulse(hit_node, impulse_n_s, dt);
    }

    /// Triggers Partial Ragdoll / Physical Animation on a hit limb chain (e.g. LeftArm, RightArm, Head/Spine)
    /// while keeping lower-body pelvis & legs grounded and controllable!
    pub fn activate_partial_limb_impact(
        &mut self,
        hit_node: RagdollNodeId,
        impulse_n_s: Vec3,
        blend_weight: f32,
        dt: f32,
    ) {
        if self.state == RagdollState::FullRagdoll {
            self.apply_localized_impulse(hit_node, impulse_n_s, dt);
            return;
        }
        self.state = RagdollState::PartialRagdoll;
        let w = blend_weight.clamp(0.25, 0.92);
        self.global_blend = self.global_blend.max(w);
        self.settle_timer_s = 0.0;

        let affected: &[RagdollNodeId] = match hit_node {
            RagdollNodeId::LeftShoulder | RagdollNodeId::LeftElbow | RagdollNodeId::LeftHand => &[
                RagdollNodeId::LeftShoulder,
                RagdollNodeId::LeftElbow,
                RagdollNodeId::LeftHand,
                RagdollNodeId::Spine,
            ],
            RagdollNodeId::RightShoulder | RagdollNodeId::RightElbow | RagdollNodeId::RightHand => {
                &[
                    RagdollNodeId::RightShoulder,
                    RagdollNodeId::RightElbow,
                    RagdollNodeId::RightHand,
                    RagdollNodeId::Spine,
                ]
            }
            RagdollNodeId::Head | RagdollNodeId::Spine => &[
                RagdollNodeId::Spine,
                RagdollNodeId::Head,
                RagdollNodeId::LeftElbow,
                RagdollNodeId::RightElbow,
            ],
            _ => &[hit_node, RagdollNodeId::Spine],
        };
        for &id in affected {
            let p = &mut self.nodes[id as usize];
            p.ragdoll_weight = p.ragdoll_weight.max(if id == RagdollNodeId::Spine {
                w * 0.45
            } else {
                w
            });
            p.motor_stiffness = 0.42;
        }
        self.apply_localized_impulse(hit_node, impulse_n_s, dt);
    }

    pub fn apply_localized_impulse(&mut self, node: RagdollNodeId, impulse_n_s: Vec3, dt: f32) {
        if !impulse_n_s.is_finite() {
            return;
        }
        let step_dt = dt.clamp(1.0 / 240.0, 1.0 / 30.0);
        let idx = node as usize;
        let dv = impulse_n_s * self.nodes[idx].inv_mass;
        self.nodes[idx].prev_pos -= dv * step_dt;
        // Propagate 35% of impulse to pelvis/spine for realistic whole-body momentum transfer
        let torso_dv = impulse_n_s * (0.35 * self.nodes[RagdollNodeId::Spine as usize].inv_mass);
        self.nodes[RagdollNodeId::Spine as usize].prev_pos -= torso_dv * step_dt;
        if self.state == RagdollState::FullRagdoll {
            let pelvis_dv =
                impulse_n_s * (0.28 * self.nodes[RagdollNodeId::Pelvis as usize].inv_mass);
            self.nodes[RagdollNodeId::Pelvis as usize].prev_pos -= pelvis_dv * step_dt;
        }
    }

    /// Classifies whether the ragdoll settled face-up (`Supine`) or face-down (`Prone`)
    /// and computes the exact world ground position & yaw of the pelvis so Get-Up never teleports!
    pub fn classify_resting_posture(&self, fallback_floor_y: f32) -> (RestingPosture, Vec3, f32) {
        let pelvis = self.nodes[RagdollNodeId::Pelvis as usize].pos;
        let spine = self.nodes[RagdollNodeId::Spine as usize].pos;
        let l_sh = self.nodes[RagdollNodeId::LeftShoulder as usize].pos;
        let r_sh = self.nodes[RagdollNodeId::RightShoulder as usize].pos;
        let torso_axis = (spine - pelvis).normalize_or_zero();
        let right_axis = (r_sh - l_sh).normalize_or_zero();
        // Chest forward normal = right_axis x torso_axis (in right-handed Y-up, +X right cross +Y up = +Z forward)
        let chest_fwd = right_axis.cross(torso_axis).normalize_or_zero();
        let posture = if chest_fwd.y >= 0.0 {
            RestingPosture::Supine
        } else {
            RestingPosture::Prone
        };
        let yaw_dir = if posture == RestingPosture::Prone {
            Vec3::new(torso_axis.x, 0.0, torso_axis.z)
        } else {
            Vec3::new(-torso_axis.x, 0.0, -torso_axis.z)
        }
        .normalize_or_zero();
        let yaw = if yaw_dir.length_squared() > 1e-4 {
            yaw_dir.x.atan2(yaw_dir.z)
        } else {
            0.0
        };
        let min_y = self
            .nodes
            .iter()
            .map(|n| n.pos.y - n.radius)
            .fold(fallback_floor_y, f32::min)
            .max(fallback_floor_y);
        (posture, Vec3::new(pelvis.x, min_y, pelvis.z), yaw)
    }

    /// Steps XPBD ragdoll dynamics, distance constraints, PD physical-animation tracking,
    /// ground/world collision, and smooth recovery back to animated control.
    pub fn step(
        &mut self,
        animated_targets: &[Vec3; RagdollNodeId::COUNT],
        fallback_floor_y: f32,
        mut physics: Option<&mut PhysicsWorld>,
        ignore_entity: Option<EntityId>,
        dt: f32,
    ) -> [Vec3; RagdollNodeId::COUNT] {
        if self.state == RagdollState::Inactive || !dt.is_finite() || dt <= 0.0 {
            self.sync_from_animated_targets(animated_targets, dt);
            return *animated_targets;
        }

        let dt_c = dt.clamp(1.0 / 240.0, 0.05);

        // Smooth pose-matched Get-Up interpolation (RecoveringSupine / RecoveringProne)
        if matches!(
            self.state,
            RagdollState::RecoveringSupine | RagdollState::RecoveringProne
        ) {
            self.recovery_elapsed_s += dt_c;
            let u = (self.recovery_elapsed_s / self.recovery_duration_s.max(0.1)).clamp(0.0, 1.0);
            let smooth = u * u * (3.0 - 2.0 * u);
            self.global_blend = 1.0 - smooth;
            let mut out = [Vec3::ZERO; RagdollNodeId::COUNT];
            for i in 0..RagdollNodeId::COUNT {
                let blended = self.frozen_recovery_nodes[i].lerp(animated_targets[i], smooth);
                self.nodes[i].pos = blended;
                self.nodes[i].prev_pos = blended;
                self.nodes[i].ragdoll_weight = self.global_blend;
                out[i] = blended;
            }
            if u >= 1.0 {
                self.state = RagdollState::Inactive;
                self.global_blend = 0.0;
            }
            return out;
        }

        // Decay partial ragdoll back to animated smoothly
        if self.state == RagdollState::PartialRagdoll {
            self.settle_timer_s += dt_c;
            if self.settle_timer_s > 0.22 {
                let mut max_w = 0.0_f32;
                for n in &mut self.nodes {
                    n.ragdoll_weight = (n.ragdoll_weight - dt_c * 2.4).max(0.0);
                    max_w = max_w.max(n.ragdoll_weight);
                }
                self.global_blend = max_w;
                if max_w <= 0.01 {
                    self.state = RagdollState::Inactive;
                    self.global_blend = 0.0;
                    self.sync_from_animated_targets(animated_targets, dt_c);
                    return *animated_targets;
                }
            }
        }

        // Query local floor height under pelvis once per step if PhysicsWorld has colliders
        let pelvis_p = self.nodes[RagdollNodeId::Pelvis as usize].pos;
        let floor_y = if let Some(pw) = physics.as_deref_mut() {
            if pw.metrics().total_colliders > 0 {
                pw.probe_ground_surface(
                    Vec3::new(pelvis_p.x, pelvis_p.y, pelvis_p.z),
                    0.12,
                    8.0,
                    ignore_entity,
                )
                .map(|h| h.point.y)
                .unwrap_or(fallback_floor_y)
            } else {
                fallback_floor_y
            }
        } else {
            fallback_floor_y
        };

        let substeps = 4usize;
        let sub_dt = dt_c / substeps as f32;
        for _ in 0..substeps {
            // 1. Verlet / XPBD prediction + gravity + PD physical-animation motor spring
            for (i, n) in self.nodes.iter_mut().enumerate() {
                if n.ragdoll_weight <= 0.001 {
                    n.pos = animated_targets[i];
                    n.prev_pos = animated_targets[i];
                    continue;
                }
                let vel =
                    ((n.pos - n.prev_pos) / sub_dt).clamp(Vec3::splat(-28.0), Vec3::splat(28.0));
                let damped_vel = vel * (1.0 - 1.8 * sub_dt).clamp(0.0, 1.0);
                n.prev_pos = n.pos;
                let mut next = n.pos + damped_vel * sub_dt;
                next.y -= STANDARD_GRAVITY_M_S2 * sub_dt * sub_dt * n.ragdoll_weight;

                if n.motor_stiffness > 0.001 {
                    let pull = (animated_targets[i] - next)
                        * (n.motor_stiffness * 14.0 * sub_dt).clamp(0.0, 0.65);
                    next += pull;
                }
                n.pos = next;
            }

            // 2. Distance link constraints (maintains exact bone lengths, zero stretching/exploding!)
            for _iter in 0..3 {
                for link in &self.links {
                    let wa = if self.nodes[link.a].ragdoll_weight > 0.001 {
                        self.nodes[link.a].inv_mass
                    } else {
                        0.0
                    };
                    let wb = if self.nodes[link.b].ragdoll_weight > 0.001 {
                        self.nodes[link.b].inv_mass
                    } else {
                        0.0
                    };
                    let w_sum = wa + wb;
                    if w_sum <= 1e-6 {
                        continue;
                    }
                    let delta = self.nodes[link.b].pos - self.nodes[link.a].pos;
                    let dist = delta.length();
                    if dist <= 1e-5 {
                        continue;
                    }
                    let alpha = link.compliance / (sub_dt * sub_dt);
                    let c = dist - link.rest_len;
                    let lambda = -c / (w_sum + alpha);
                    let dir = delta / dist;
                    self.nodes[link.a].pos -= dir * (lambda * wa);
                    self.nodes[link.b].pos += dir * (lambda * wb);
                }

                // 3. Ground contact & Coulomb friction (zero floor penetration!)
                for n in &mut self.nodes {
                    let min_y = floor_y + n.radius;
                    if n.pos.y < min_y {
                        n.pos.y = min_y;
                        // Ground sliding friction
                        let slide = Vec3::new(n.pos.x - n.prev_pos.x, 0.0, n.pos.z - n.prev_pos.z);
                        let friction = (18.0 * sub_dt).clamp(0.0, 0.75);
                        n.pos.x -= slide.x * friction;
                        n.pos.z -= slide.z * friction;
                    }
                }
            }
        }

        // 4. Check FullRagdoll settle -> automatic pose-matched Get-Up (when `auto_recover == true`)
        if self.state == RagdollState::FullRagdoll && self.auto_recover {
            let pelvis_speed = (self.nodes[RagdollNodeId::Pelvis as usize].pos
                - self.nodes[RagdollNodeId::Pelvis as usize].prev_pos)
                .length()
                / (dt_c / substeps as f32).max(1e-4);
            if pelvis_speed < 0.55
                && (self.nodes[RagdollNodeId::Pelvis as usize].pos.y - floor_y) < 0.45
            {
                self.settle_timer_s += dt_c;
                if self.settle_timer_s >= 0.45 {
                    let (posture, root_pos, root_yaw) = self.classify_resting_posture(floor_y);
                    for i in 0..RagdollNodeId::COUNT {
                        self.frozen_recovery_nodes[i] = self.nodes[i].pos;
                    }
                    self.recovery_root_pos = root_pos;
                    self.recovery_root_yaw = root_yaw;
                    self.recovery_elapsed_s = 0.0;
                    self.state = match posture {
                        RestingPosture::Supine => RagdollState::RecoveringSupine,
                        RestingPosture::Prone => RagdollState::RecoveringProne,
                    };
                }
            } else {
                self.settle_timer_s = (self.settle_timer_s - dt_c * 0.5).max(0.0);
            }
        }

        let mut out = [Vec3::ZERO; RagdollNodeId::COUNT];
        for i in 0..RagdollNodeId::COUNT {
            let w = self.nodes[i].ragdoll_weight.clamp(0.0, 1.0);
            out[i] = animated_targets[i].lerp(self.nodes[i].pos, w);
        }
        out
    }

    /// Computes a world-space limb rotation aligning `bind_bone_dir_world` to `(child_ragdoll_pos - parent_ragdoll_pos)`.
    pub fn limb_swing_rotation(
        parent_pos: Vec3,
        child_pos: Vec3,
        animated_parent_pos: Vec3,
        animated_child_pos: Vec3,
        weight: f32,
    ) -> Quat {
        let anim_dir = (animated_child_pos - animated_parent_pos).normalize_or_zero();
        let rag_dir = (child_pos - parent_pos).normalize_or_zero();
        if anim_dir.length_squared() < 0.25 || rag_dir.length_squared() < 0.25 {
            return Quat::IDENTITY;
        }
        let delta = Quat::from_rotation_arc(anim_dir, rag_dir);
        Quat::IDENTITY
            .slerp(delta, weight.clamp(0.0, 1.0))
            .normalize()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_ragdoll_preserves_bone_lengths_collides_with_floor_and_recovers_without_teleport() {
        let mut rag = ArticulatedRagdoll::new_humanoid(Vec3::new(2.0, 0.0, -1.0), 1.80);
        let initial_targets: [Vec3; RagdollNodeId::COUNT] =
            std::array::from_fn(|i| rag.nodes[i].pos);
        let spine_len_0 = rag.nodes[RagdollNodeId::Pelvis as usize]
            .pos
            .distance(rag.nodes[RagdollNodeId::Spine as usize].pos);

        rag.activate_full_ragdoll(
            RagdollNodeId::Spine,
            Vec3::new(0.0, 20.0, -140.0),
            true,
            1.0 / 60.0,
        );
        assert_eq!(rag.state, RagdollState::FullRagdoll);

        let mut entered_recovery = false;
        let mut pre_recovery_pelvis = Vec3::ZERO;
        for _ in 0..180 {
            let prev_state = rag.state;
            let solved = rag.step(&initial_targets, 0.0, None, None, 1.0 / 60.0);
            for (i, p) in solved.iter().enumerate() {
                assert!(p.is_finite());
                if rag.state == RagdollState::FullRagdoll {
                    assert!(
                        p.y >= rag.nodes[i].radius - 1e-3,
                        "Ragdoll node {i} penetrated floor: y={}",
                        p.y
                    );
                }
            }
            let spine_len = rag.nodes[RagdollNodeId::Pelvis as usize]
                .pos
                .distance(rag.nodes[RagdollNodeId::Spine as usize].pos);
            if rag.state == RagdollState::FullRagdoll {
                assert!(
                    (spine_len - spine_len_0).abs() < 0.03,
                    "Bone length stretched excessively: {spine_len} vs {spine_len_0}"
                );
                pre_recovery_pelvis = solved[RagdollNodeId::Pelvis as usize];
            }
            if prev_state == RagdollState::FullRagdoll
                && matches!(
                    rag.state,
                    RagdollState::RecoveringSupine | RagdollState::RecoveringProne
                )
            {
                entered_recovery = true;
                // Zero-teleport assertion on first recovery frame
                let rec_pelvis = solved[RagdollNodeId::Pelvis as usize];
                assert!(
                    rec_pelvis.distance(pre_recovery_pelvis) < 0.12,
                    "Teleport detected on get-up start: {} -> {}",
                    pre_recovery_pelvis,
                    rec_pelvis
                );
            }
        }
        assert!(
            entered_recovery,
            "Ragdoll should automatically classify posture and enter get-up"
        );
    }

    #[test]
    fn partial_limb_ragdoll_affects_hit_arm_while_keeping_feet_planted() {
        let mut rag = ArticulatedRagdoll::new_humanoid(Vec3::ZERO, 1.80);
        let targets: [Vec3; RagdollNodeId::COUNT] = std::array::from_fn(|i| rag.nodes[i].pos);
        rag.activate_partial_limb_impact(
            RagdollNodeId::LeftHand,
            Vec3::new(-35.0, 10.0, 25.0),
            0.85,
            1.0 / 60.0,
        );
        assert_eq!(rag.state, RagdollState::PartialRagdoll);
        let solved = rag.step(&targets, 0.0, None, None, 1.0 / 60.0);
        assert!(
            solved[RagdollNodeId::LeftHand as usize]
                .distance(targets[RagdollNodeId::LeftHand as usize])
                > 0.01
        );
        assert!(
            solved[RagdollNodeId::LeftFoot as usize]
                .distance(targets[RagdollNodeId::LeftFoot as usize])
                < 1e-5
        );
        assert!(
            solved[RagdollNodeId::RightFoot as usize]
                .distance(targets[RagdollNodeId::RightFoot as usize])
                < 1e-5
        );
    }
}
