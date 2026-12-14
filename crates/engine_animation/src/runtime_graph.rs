//! Consolidated Animation Runtime Graph (`engine_animation::runtime_graph`) — Mandate §4, §9.
//!
//! Eliminates parallel/discarded animation evaluators by providing ONE unified runtime pipeline:
//! 1. State Machine (with preserved `blend_from_time` cross-fading) + Sync-Grouped 1D/2D Locomotion Blend Tree
//! 2. Layered & Additive Montage Slots (`UpperBody`, `FullBody`, `Additive`) with smooth blend-in / blend-out
//! 3. Float Animation Curves (`AnimCurveRegistry`: e.g. `SpeedWarping`, `WeaponTrailAlpha`, `FootLockL`, `FootLockR`)
//! 4. Root Motion Extraction or In-Place Hips Locking + Motion Warping
//! 5. Live `AnimGraphDebugSnapshot` (active state, cross-fade alpha, blend weights, active montage, curves, events, root motion)

use crate::ik_blend::blend_poses_additive;
use crate::lod_scheduler::AnimLodTier;
use crate::procedural_ik::{FootIkProfile, StrideWarpConfig};
use crate::root_motion::{
    extract_clip_root_motion, lock_root_bone_in_place, MotionWarper, RootMotionDelta,
    RootMotionMode, SyncGroup,
};
use crate::{
    blend_layered_pose, upper_body_bone_mask, AnimStateMachine, AnimationClip, BoneTransform,
    Skeleton,
};
use engine_core::EngineContext;
use glam::{Quat, Vec2, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MontageLayerSlot {
    UpperBody,
    FullBody,
    Additive,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActiveRuntimeMontage {
    pub clip_name: String,
    pub slot: MontageLayerSlot,
    pub elapsed_s: f32,
    pub duration_s: f32,
    pub blend_in_s: f32,
    pub blend_out_s: f32,
    pub weight: f32,
    pub play_rate: f32,
    pub root_motion_mode: RootMotionMode,
    pub force_leg_bones: bool,
}

impl ActiveRuntimeMontage {
    pub fn current_alpha(&self) -> f32 {
        let fade_in = if self.blend_in_s > 1e-4 {
            (self.elapsed_s / self.blend_in_s).clamp(0.0, 1.0)
        } else {
            1.0
        };
        let rem = (self.duration_s - self.elapsed_s).max(0.0);
        let fade_out = if self.blend_out_s > 1e-4 {
            (rem / self.blend_out_s).clamp(0.0, 1.0)
        } else {
            1.0
        };
        (fade_in * fade_out * self.weight).clamp(0.0, 1.0)
    }
}

/// Named piecewise-linear float curves keyed by `(clip_name, curve_name) -> Vec<(time_s, value)>`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AnimCurveRegistry {
    pub curves: BTreeMap<String, BTreeMap<String, Vec<(f32, f32)>>>,
}

impl AnimCurveRegistry {
    pub fn insert_curve(
        &mut self,
        clip_name: impl Into<String>,
        curve_name: impl Into<String>,
        keys: Vec<(f32, f32)>,
    ) {
        self.curves
            .entry(clip_name.into())
            .or_default()
            .insert(curve_name.into(), keys);
    }

    pub fn sample(&self, clip_name: &str, curve_name: &str, time_s: f32, default: f32) -> f32 {
        let Some(keys) = self.curves.get(clip_name).and_then(|m| m.get(curve_name)) else {
            return default;
        };
        if keys.is_empty() {
            return default;
        }
        if keys.len() == 1 || time_s <= keys[0].0 {
            return keys[0].1;
        }
        let last = keys.last().unwrap();
        if time_s >= last.0 {
            return last.1;
        }
        let upper = keys.partition_point(|&(t, _)| t <= time_s);
        let i1 = upper.min(keys.len() - 1);
        let i0 = i1.saturating_sub(1);
        let (t0, v0) = keys[i0];
        let (t1, v1) = keys[i1];
        let alpha = ((time_s - t0) / (t1 - t0).max(1e-5)).clamp(0.0, 1.0);
        v0 + (v1 - v0) * alpha
    }
}

/// Live telemetry snapshot exposed every frame for the Visual Character & Animation Debugger (§9).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AnimGraphDebugSnapshot {
    pub active_state: String,
    pub blend_from_state: Option<String>,
    pub crossfade_alpha: f32,
    pub state_time_s: f32,
    pub sync_group_phase: f32,
    pub blend_weights: Vec<(String, f32)>,
    pub active_montage: Option<(String, MontageLayerSlot, f32)>,
    pub evaluated_curves: BTreeMap<String, f32>,
    pub recent_events: Vec<String>,
    pub root_motion_delta: Vec3,
    pub lod_tier: Option<AnimLodTier>,
}

/// Configurable, game-agnostic locomotion blending & warping profile per character archetype.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(default)]
pub struct LocomotionBlendProfile {
    pub idle_speed_threshold_m_s: f32,
    pub walk_speed_m_s: f32,
    pub run_speed_m_s: f32,
    pub sprint_speed_m_s: f32,
    pub hysteresis_m_s: f32,
    pub idle_to_move_blend_s: f32,
    pub move_to_idle_blend_s: f32,
    pub gait_blend_s: f32,
    pub direction_change_blend_s: f32,
    pub stride_warp: StrideWarpConfig,
    pub foot_ik: FootIkProfile,
}

impl Default for LocomotionBlendProfile {
    fn default() -> Self {
        Self {
            idle_speed_threshold_m_s: 0.15,
            walk_speed_m_s: 1.65,
            run_speed_m_s: 4.30,
            sprint_speed_m_s: 6.60,
            hysteresis_m_s: 0.18,
            idle_to_move_blend_s: 0.16,
            move_to_idle_blend_s: 0.20,
            gait_blend_s: 0.18,
            direction_change_blend_s: 0.16,
            stride_warp: StrideWarpConfig::default(),
            foot_ik: FootIkProfile::default(),
        }
    }
}

/// Single authoritative character animation evaluator uniting State Machine, Sync-Grouped Blend Space,
/// Montages, Additive Layers, Curves, Events, Root Motion, and Motion Warping (§4).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnifiedAnimGraph {
    pub sync_group: SyncGroup,
    pub warper: MotionWarper,
    pub curves: AnimCurveRegistry,
    pub active_montage: Option<ActiveRuntimeMontage>,
    pub additive_clip: Option<(String, f32)>,
    pub upper_body_mask: Vec<f32>,
    pub full_body_mask: Vec<f32>,
    pub lock_hips_horizontal_in_place: bool,
    pub lock_hips_vertical_in_air: bool,
    pub use_2d_locomotion_blend: bool,
    pub locomotion_2d_samples: Vec<(String, Vec2)>,
    #[serde(default)]
    pub locomotion_profile: LocomotionBlendProfile,
    pub debug: AnimGraphDebugSnapshot,
}

impl Default for UnifiedAnimGraph {
    fn default() -> Self {
        Self {
            sync_group: SyncGroup::default(),
            warper: MotionWarper::default(),
            curves: AnimCurveRegistry::default(),
            active_montage: None,
            additive_clip: None,
            upper_body_mask: Vec::new(),
            full_body_mask: Vec::new(),
            lock_hips_horizontal_in_place: true,
            lock_hips_vertical_in_air: true,
            use_2d_locomotion_blend: true,
            locomotion_2d_samples: Vec::new(),
            locomotion_profile: LocomotionBlendProfile::default(),
            debug: AnimGraphDebugSnapshot::default(),
        }
    }
}

impl UnifiedAnimGraph {
    pub fn bind_skeleton(&mut self, skeleton: &Skeleton) {
        self.upper_body_mask = upper_body_bone_mask(skeleton);
        self.full_body_mask = skeleton
            .bones
            .iter()
            .map(|b| if b.parent.is_none() { 0.72 } else { 1.0 })
            .collect();
    }

    pub fn play_montage(
        &mut self,
        clip_name: impl Into<String>,
        slot: MontageLayerSlot,
        duration_s: f32,
        blend_in_s: f32,
        blend_out_s: f32,
        weight: f32,
        force_leg_bones: bool,
    ) {
        self.play_montage_with_root_motion(
            clip_name,
            slot,
            duration_s,
            blend_in_s,
            blend_out_s,
            weight,
            force_leg_bones,
            RootMotionMode::InPlace,
        );
    }

    /// Starts a montage with an explicit root-motion extraction mode. Existing callers retain
    /// the safe in-place behavior through `play_montage`.
    pub fn play_montage_with_root_motion(
        &mut self,
        clip_name: impl Into<String>,
        slot: MontageLayerSlot,
        duration_s: f32,
        blend_in_s: f32,
        blend_out_s: f32,
        weight: f32,
        force_leg_bones: bool,
        root_motion_mode: RootMotionMode,
    ) {
        self.active_montage = Some(ActiveRuntimeMontage {
            clip_name: clip_name.into(),
            slot,
            elapsed_s: 0.0,
            duration_s: duration_s.max(0.05),
            blend_in_s,
            blend_out_s,
            weight: weight.clamp(0.0, 1.0),
            play_rate: 1.0,
            root_motion_mode,
            force_leg_bones,
        });
    }

    /// Evaluates the complete base + blend-tree + montage + additive pose and root motion delta.
    #[allow(clippy::too_many_arguments)]
    pub fn evaluate(
        &mut self,
        sm: &mut AnimStateMachine,
        skeleton: &Skeleton,
        clips: &HashMap<String, AnimationClip>,
        local_vel_xz: [f32; 2],
        grounded: bool,
        rig_scale: f32,
        actor_rot: Quat,
        lod_tier: AnimLodTier,
        dt: f32,
        ctx: Option<&EngineContext>,
    ) -> (Vec<BoneTransform>, RootMotionDelta) {
        if self.upper_body_mask.len() != skeleton.bones.len() {
            self.bind_skeleton(skeleton);
        }

        // 1. Step base State Machine (fires notifies, handles preserved `blend_from_time` cross-fades!)
        let mut poses = sm.update(dt, clips, skeleton, ctx);
        for ev in sm.last_fired_events.drain(..) {
            if self.debug.recent_events.len() >= 16 {
                self.debug.recent_events.remove(0);
            }
            self.debug.recent_events.push(ev);
        }

        self.debug.blend_weights.clear();
        let speed = local_vel_xz[0].hypot(local_vel_xz[1]);

        // 2. Sync-Grouped Continuous 1D/2D Locomotion Blend Tree when in grounded locomotion states!
        if grounded
            && self.use_2d_locomotion_blend
            && matches!(
                sm.current_state.as_str(),
                "Idle" | "Walk" | "Run" | "Sprint" | "Strafe"
            )
        {
            let idle_key = sm
                .state_clips
                .get("Idle")
                .cloned()
                .unwrap_or_else(|| "Idle".into());
            let walk_key = sm
                .state_clips
                .get("Walk")
                .cloned()
                .unwrap_or_else(|| "Walk".into());
            let run_key = sm
                .state_clips
                .get("Run")
                .cloned()
                .unwrap_or_else(|| walk_key.clone());
            let sprint_key = sm
                .state_clips
                .get("Sprint")
                .cloned()
                .unwrap_or_else(|| run_key.clone());

            let p = self.locomotion_profile;
            let idle_t = p.idle_speed_threshold_m_s.max(0.05);
            let walk_t = p.walk_speed_m_s.max(idle_t + 0.25);
            let run_t = p.run_speed_m_s.max(walk_t + 0.5);
            let sprint_t = p.sprint_speed_m_s.max(run_t + 0.5);

            let (w_idle, w_walk, w_run, w_sprint) = if speed <= idle_t {
                (1.0_f32, 0.0_f32, 0.0_f32, 0.0_f32)
            } else if speed < walk_t {
                let u = ((speed - idle_t) / (walk_t - idle_t)).clamp(0.0, 1.0);
                let s = u * u * (3.0 - 2.0 * u);
                (1.0 - s, s, 0.0, 0.0)
            } else if speed < run_t {
                let u = ((speed - walk_t) / (run_t - walk_t)).clamp(0.0, 1.0);
                let s = u * u * (3.0 - 2.0 * u);
                (0.0, 1.0 - s, s, 0.0)
            } else {
                let u = ((speed - run_t) / (sprint_t - run_t)).clamp(0.0, 1.0);
                let s = u * u * (3.0 - 2.0 * u);
                (0.0, 0.0, 1.0 - s, s)
            };

            let d_walk = clips.get(&walk_key).map(|c| c.duration).unwrap_or(1.0);
            let d_run = clips.get(&run_key).map(|c| c.duration).unwrap_or(0.7);
            let d_sprint = clips.get(&sprint_key).map(|c| c.duration).unwrap_or(0.6);
            let phase = self.sync_group.advance(
                &[(d_walk, w_walk), (d_run, w_run), (d_sprint, w_sprint)],
                1.0,
                dt,
            );

            let mut acc = vec![
                BoneTransform {
                    translation: Vec3::ZERO,
                    rotation: Quat::IDENTITY,
                    scale: Vec3::ZERO,
                };
                skeleton.bones.len()
            ];
            let mut first = true;
            let mut acc_weight = 0.0_f32;
            for (cname, weight, is_cyclic) in [
                (idle_key.as_str(), w_idle, false),
                (walk_key.as_str(), w_walk, true),
                (run_key.as_str(), w_run, true),
                (sprint_key.as_str(), w_sprint, true),
            ] {
                if weight <= 0.005 {
                    continue;
                }
                let Some(clip) = clips.get(cname) else {
                    continue;
                };
                self.debug.blend_weights.push((cname.to_string(), weight));
                let t = if is_cyclic {
                    phase * clip.duration
                } else if clip.duration > 0.0 {
                    sm.current_time % clip.duration
                } else {
                    0.0
                };
                for (bi, b) in skeleton.bones.iter().enumerate() {
                    let s = clip.sample_bone(bi, t, b.local_bind_pose);
                    if first {
                        acc[bi] = s;
                    } else {
                        let rel_a = (weight / (acc_weight + weight)).clamp(0.0, 1.0);
                        acc[bi] = acc[bi].lerp(s, rel_a);
                    }
                }
                acc_weight += weight;
                first = false;
            }
            if !first {
                // Respect active State Machine cross-fades (e.g. LandLight -> Walk, Fall -> Idle)
                // instead of clobbering the transition in a single frame!
                if sm.blend_from_state.is_some() && sm.blend_duration > 1e-4 {
                    let a = (sm.blend_elapsed / sm.blend_duration).clamp(0.0, 1.0);
                    for (dst, src) in poses.iter_mut().zip(acc.iter()) {
                        *dst = dst.lerp(*src, a);
                    }
                } else {
                    poses = acc;
                }
            }
        } else {
            self.debug
                .blend_weights
                .push((sm.current_state.clone(), 1.0));
        }

        // 3. Active Montage Slot Evaluation (`UpperBody`, `FullBody`, or `Additive`) + Root Motion
        let mut rm_delta = RootMotionDelta::default();
        if let Some(mut mon) = self.active_montage.take() {
            let prev_t = mon.elapsed_s;
            mon.elapsed_s += dt * mon.play_rate;
            let alpha = mon.current_alpha();
            if let Some(mc) = clips.get(&mon.clip_name) {
                if mon.root_motion_mode != RootMotionMode::InPlace {
                    rm_delta = extract_clip_root_motion(
                        mc,
                        skeleton,
                        prev_t.min(mc.duration),
                        mon.elapsed_s.min(mc.duration),
                        rig_scale,
                        actor_rot,
                        mon.root_motion_mode,
                    );
                }
                let sample_t = if mc.looping && mc.duration > 0.0 {
                    mon.elapsed_s % mc.duration
                } else {
                    mon.elapsed_s.min(mc.duration)
                };
                let mon_pose: Vec<BoneTransform> = skeleton
                    .bones
                    .iter()
                    .enumerate()
                    .map(|(bi, b)| mc.sample_bone(bi, sample_t, b.local_bind_pose))
                    .collect();
                match mon.slot {
                    MontageLayerSlot::UpperBody => {
                        let mask = if speed > 0.35 && !mon.force_leg_bones {
                            &self.upper_body_mask
                        } else {
                            &self.full_body_mask
                        };
                        poses = blend_layered_pose(&poses, &mon_pose, mask, alpha);
                    }
                    MontageLayerSlot::FullBody => {
                        poses = blend_layered_pose(&poses, &mon_pose, &self.full_body_mask, alpha);
                    }
                    MontageLayerSlot::Additive => {
                        poses = blend_poses_additive(&poses, &mon_pose, alpha);
                    }
                }
                self.debug.active_montage = Some((mon.clip_name.clone(), mon.slot, alpha));
            }
            if mon.elapsed_s < mon.duration_s {
                self.active_montage = Some(mon);
            }
        } else {
            self.debug.active_montage = None;
        }

        // 4. Optional Continuous Additive Layer
        if let Some((ref add_name, add_w)) = self.additive_clip {
            if add_w > 0.005 {
                if let Some(ac) = clips.get(add_name) {
                    let t = if ac.duration > 0.0 {
                        sm.current_time % ac.duration
                    } else {
                        0.0
                    };
                    let delta_pose: Vec<BoneTransform> = skeleton
                        .bones
                        .iter()
                        .enumerate()
                        .map(|(bi, b)| ac.sample_bone(bi, t, b.local_bind_pose))
                        .collect();
                    poses = blend_poses_additive(&poses, &delta_pose, add_w);
                }
            }
        }

        // 5. Lock Root/Hips Drift so In-Place & Airborne Jump/Fall clips NEVER drop Hips against capsule physics!
        let lock_y = !grounded && self.lock_hips_vertical_in_air;
        if self.lock_hips_horizontal_in_place || lock_y {
            lock_root_bone_in_place(
                skeleton,
                &mut poses,
                self.lock_hips_horizontal_in_place,
                lock_y,
            );
        }

        // 6. Evaluate Named Float Curves for active state clip
        self.debug.evaluated_curves.clear();
        if let Some(active_clip_key) = sm.state_clips.get(&sm.current_state) {
            if let Some(cmap) = self.curves.curves.get(active_clip_key) {
                for cname in cmap.keys() {
                    let val = self
                        .curves
                        .sample(active_clip_key, cname, sm.current_time, 0.0);
                    self.debug.evaluated_curves.insert(cname.clone(), val);
                }
            }
        }

        // 7. Refresh Debug Telemetry Snapshot (§9)
        self.debug.active_state = sm.current_state.clone();
        self.debug.blend_from_state = sm.blend_from_state.clone();
        self.debug.crossfade_alpha = if sm.blend_from_state.is_some() && sm.blend_duration > 1e-4 {
            (sm.blend_elapsed / sm.blend_duration).clamp(0.0, 1.0)
        } else {
            1.0
        };
        self.debug.state_time_s = sm.current_time;
        self.debug.sync_group_phase = self.sync_group.normalized_phase;
        self.debug.root_motion_delta = rm_delta.world_translation;
        self.debug.lod_tier = Some(lod_tier);

        (poses, rm_delta)
    }
}

// ============================================================================
// JUMP, FALL & LANDING STATE RESOLUTION (MARCO-A02)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LandingTier {
    Light,
    Normal,
    Hard,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum JumpAnimPhase {
    Grounded,
    Anticipation,
    Takeoff,
    Ascending,
    Apex,
    Descending,
    Landing(LandingTier),
    Recovery(LandingTier),
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(default)]
pub struct JumpLandingProfile {
    pub apex_vel_threshold_m_s: f32,
    pub takeoff_vel_threshold_m_s: f32,
    pub light_landing_max_speed_m_s: f32,
    pub hard_landing_min_speed_m_s: f32,
    pub light_recovery_s: f32,
    pub normal_recovery_s: f32,
    pub hard_recovery_s: f32,
    pub takeoff_blend_s: f32,
    pub apex_blend_s: f32,
    pub descending_blend_s: f32,
    pub landing_blend_s: f32,
    pub return_to_loco_blend_s: f32,
    pub landing_knee_compress_max_m: f32,
}

impl Default for JumpLandingProfile {
    fn default() -> Self {
        Self {
            apex_vel_threshold_m_s: 1.15,
            takeoff_vel_threshold_m_s: 4.5,
            light_landing_max_speed_m_s: 4.5,
            hard_landing_min_speed_m_s: 9.5,
            light_recovery_s: 0.12,
            normal_recovery_s: 0.22,
            hard_recovery_s: 0.36,
            // Allow the uphill/downhill pelvis correction to unwind during takeoff.
            takeoff_blend_s: 0.10,
            apex_blend_s: 0.12,
            descending_blend_s: 0.11,
            landing_blend_s: 0.07,
            return_to_loco_blend_s: 0.16,
            landing_knee_compress_max_m: 0.11,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct JumpAnimDecision {
    pub phase: JumpAnimPhase,
    pub clip_tag: &'static str,
    pub blend_duration_s: f32,
    pub is_airborne: bool,
    pub knee_compress_m: f32,
}

/// Resolves the exact physics-driven jump/fall/landing animation state from vertical velocity,
/// impact speed, and available clips without relying on fixed timers in flight.
pub fn resolve_jump_landing_state<C: crate::ClipDurationLookup>(
    grounded: bool,
    velocity_y: f32,
    impact_speed_m_s: f32,
    landing_elapsed_s: f32,
    move_speed_m_s: f32,
    clips: &C,
    profile: JumpLandingProfile,
) -> Option<JumpAnimDecision> {
    let pick_clip = |candidates: &[&'static str]| -> Option<&'static str> {
        candidates
            .iter()
            .copied()
            .find(|tag| clips.clip_duration_s(tag).is_some())
    };

    if !grounded {
        if velocity_y > profile.apex_vel_threshold_m_s {
            let phase = if velocity_y >= profile.takeoff_vel_threshold_m_s {
                JumpAnimPhase::Takeoff
            } else {
                JumpAnimPhase::Ascending
            };
            let tag = pick_clip(&["Jump", "Jumping", "JumpDown"])?;
            return Some(JumpAnimDecision {
                phase,
                clip_tag: tag,
                blend_duration_s: profile.takeoff_blend_s,
                is_airborne: true,
                knee_compress_m: 0.0,
            });
        } else if velocity_y >= -profile.apex_vel_threshold_m_s {
            let tag = pick_clip(&["JumpApex", "JumpDown", "Jump", "Jumping"])?;
            return Some(JumpAnimDecision {
                phase: JumpAnimPhase::Apex,
                clip_tag: tag,
                blend_duration_s: profile.apex_blend_s,
                is_airborne: true,
                knee_compress_m: 0.0,
            });
        } else {
            let tag = pick_clip(&["JumpDown", "FallingToLanding", "Jump", "Jumping"])?;
            return Some(JumpAnimDecision {
                phase: JumpAnimPhase::Descending,
                clip_tag: tag,
                blend_duration_s: profile.descending_blend_s,
                is_airborne: true,
                knee_compress_m: 0.0,
            });
        }
    }

    // Grounded: check active landing / recovery window driven by real impact speed
    let impact = impact_speed_m_s.abs();
    if impact < 1.5 {
        return None;
    }
    let (tier, total_rec_s, candidates): (LandingTier, f32, &[&'static str]) =
        if impact >= profile.hard_landing_min_speed_m_s {
            (
                LandingTier::Hard,
                profile.hard_recovery_s,
                &["HardLanding", "Landing", "FallingToLanding", "LandSoft"],
            )
        } else if impact >= profile.light_landing_max_speed_m_s {
            (
                LandingTier::Normal,
                profile.normal_recovery_s,
                &["Landing", "FallingToLanding", "LandSoft"],
            )
        } else {
            (
                LandingTier::Light,
                profile.light_recovery_s,
                &["LandSoft", "Landing", "FallingToLanding"],
            )
        };

    // When moving fast on landing, shorten recovery tail for responsive return to locomotion.
    let move_factor = if move_speed_m_s > 0.5 && tier != LandingTier::Hard {
        0.72
    } else {
        1.0
    };
    let effective_rec_s = (total_rec_s * move_factor).max(0.05);
    if landing_elapsed_s >= effective_rec_s {
        return None;
    }

    let tag = pick_clip(candidates)?;
    let phase = if landing_elapsed_s < effective_rec_s * 0.55 {
        JumpAnimPhase::Landing(tier)
    } else {
        JumpAnimPhase::Recovery(tier)
    };
    let compress = ((impact / profile.hard_landing_min_speed_m_s.max(4.0)).clamp(0.2, 1.0))
        * profile.landing_knee_compress_max_m;
    let blend = if phase == JumpAnimPhase::Recovery(tier) && move_speed_m_s > 0.35 {
        profile.return_to_loco_blend_s
    } else {
        profile.landing_blend_s
    };
    Some(JumpAnimDecision {
        phase,
        clip_tag: tag,
        blend_duration_s: blend,
        is_airborne: false,
        knee_compress_m: compress,
    })
}

// ============================================================================
// DIRECTIONAL & TURN-IN-PLACE RESOLUTION (MARCO-A02)
// ============================================================================

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(default)]
pub struct DirectionalTurnProfile {
    pub turn_45_threshold_deg: f32,
    pub turn_90_threshold_deg: f32,
    pub turn_180_threshold_deg: f32,
    pub stationary_speed_max_m_s: f32,
    pub turn_blend_s: f32,
    pub pivot_blend_s: f32,
    pub max_angular_speed_deg_s: f32,
}

impl Default for DirectionalTurnProfile {
    fn default() -> Self {
        Self {
            turn_45_threshold_deg: 42.0,
            turn_90_threshold_deg: 75.0,
            turn_180_threshold_deg: 145.0,
            stationary_speed_max_m_s: 0.18,
            turn_blend_s: 0.14,
            pivot_blend_s: 0.12,
            max_angular_speed_deg_s: 540.0,
        }
    }
}

/// Resolves an optional turn-in-place or high-angle pivot clip when available without blocking
/// responsive movement transitions.
pub fn resolve_directional_turn_clip<C: crate::ClipDurationLookup>(
    speed_m_s: f32,
    yaw_delta_deg: f32,
    clips: &C,
    profile: DirectionalTurnProfile,
) -> Option<(&'static str, f32)> {
    let abs_yaw = yaw_delta_deg.abs();
    let pick = |candidates: &[&'static str]| -> Option<&'static str> {
        candidates
            .iter()
            .copied()
            .find(|tag| clips.clip_duration_s(tag).is_some())
    };
    if speed_m_s <= profile.stationary_speed_max_m_s {
        if abs_yaw >= profile.turn_180_threshold_deg {
            return pick(&["Turn180", "TurnLeft", "TurnRight"]).map(|t| (t, profile.turn_blend_s));
        }
        if abs_yaw >= profile.turn_90_threshold_deg {
            let order: &[&'static str] = if yaw_delta_deg >= 0.0 {
                &["TurnLeft", "TurnRight", "Turn180"]
            } else {
                &["TurnRight", "TurnLeft", "Turn180"]
            };
            return pick(order).map(|t| (t, profile.turn_blend_s));
        }
        return None;
    }
    if abs_yaw >= profile.turn_90_threshold_deg {
        return pick(&["ChangeDirection"]).map(|t| (t, profile.pivot_blend_s));
    }
    None
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::create_demo_mannequin_rig;

    #[test]
    fn unified_anim_graph_evaluates_sync_group_montage_curves_and_locks_airborne_hips() {
        let (_, skel, clips, mut sm) = create_demo_mannequin_rig();
        let mut graph = UnifiedAnimGraph::default();
        graph.bind_skeleton(&skel);
        graph.curves.insert_curve(
            "Walk",
            "FootLockL",
            vec![(0.0, 1.0), (0.35, 0.0), (0.70, 1.0)],
        );

        sm.set_param("Speed", 2.5);
        let (poses, _) = graph.evaluate(
            &mut sm,
            &skel,
            &clips,
            [0.0, 2.5],
            true,
            1.0,
            Quat::IDENTITY,
            AnimLodTier::Lod0Full60Hz,
            0.10,
            None,
        );
        assert_eq!(poses.len(), skel.bones.len());
        assert!(graph.debug.sync_group_phase > 0.0);

        // Trigger upper-body attack montage while airborne (`grounded: false`)
        graph.play_montage(
            "Attack_Slash",
            MontageLayerSlot::UpperBody,
            0.45,
            0.05,
            0.08,
            0.95,
            false,
        );
        let (poses_air, _) = graph.evaluate(
            &mut sm,
            &skel,
            &clips,
            [0.0, 2.5],
            false, // airborne -> vertical hips lock active!
            1.0,
            Quat::IDENTITY,
            AnimLodTier::Lod0Full60Hz,
            0.10,
            None,
        );
        assert!(graph.debug.active_montage.is_some());
        assert!(
            (poses_air[0].translation.y - skel.bones[0].local_bind_pose.translation.y).abs() < 1e-5
        );
    }
}
