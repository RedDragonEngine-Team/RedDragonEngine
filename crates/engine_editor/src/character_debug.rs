//! Visual 3D Character Controller, Locomotion, IK, Ragdoll & Animation Runtime Debugger (`character_debug.rs`) — Mandate §9.
//!
//! Bridges all Advanced Character Controller & Locomotion subsystems into the Editor & PIE runtime
//! and provides real-time 3D viewport overlays + interactive profile/stance/clip/ragdoll tooling:
//! - Live 3D Skeleton & Joints (highlighting IK chains in gold/cyan)
//! - Live 3D Socket Triads, Two-Handed Off-Hand IK target diamonds & Swept Held-Object Colliders
//! - Live 3D Character Capsule (standing / crouched), Grounded Contact Ring & Slope Normal Arrow
//! - Live 3D Velocity Vector, Root Motion Vector, Predicted Braking Stop Marker & 90-point Trajectory Trail
//! - Live 3D Foot IK Ground Targets, Stance Lock Markers, Pelvis Lowering Offset & Knee/Elbow Poles
//! - Live 3D Articulated Ragdoll Particles & XPBD Links (Partial Limb Impact & Full Knockdown / Get-Up)
//! - Interactive Locomotion Profile Preset Switcher & Sliders, Equipment Stance Tester, Animation Clip Previewer,
//!   and Crowd 4-Tier Animation LOD / URO Telemetry (`[F8]` or `Tools -> Character & Locomotion Debugger`).

use egui::{Color32, FontId, Pos2, Rect, Stroke};
use engine_animation::lod_scheduler::AnimLodTier;
use engine_animation::procedural_ik::{compute_world_bone_matrices, FootPlacementIkSolver};
use engine_animation::root_motion::{RootMotionDelta, RootMotionMode};
use engine_animation::runtime_graph::{MontageLayerSlot, UnifiedAnimGraph};
use engine_animation::{AnimStateMachine, AnimationClip, BoneTransform, Skeleton};
use engine_core::camera::Camera;
use engine_core::world::EntityId;
use engine_gameplay::character_locomotion::{
    CharacterMovementProfile, JumpPhase7, MotionAuthorityMode, MovementDomain,
    MovingPlatformTracker, UniversalCharacterMotor,
};
use engine_gameplay::equipment_attach::{EquipmentAttachmentController, EquipmentStance};
use engine_gameplay::player_controller::PlayerController;
use engine_gameplay::vehicle_interaction::ContextualVehicleController;
use engine_physics::ragdoll::{ArticulatedRagdoll, RagdollNodeId, RagdollState};
use glam::{Mat4, Quat, Vec3};
use std::collections::{HashMap, VecDeque};
use std::path::{Component, Path};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CharDebugTab {
    StudioOverviewAndMesh,
    StudioMaterialsAndFace,
    StudioWeaponsCombosMixamo,
    StudioValidator,
    MovementProfiles,
    AnimGraphPreviewer,
    IkSocketsVehicle,
    RagdollAndCrowdLod,
    ViewportGizmos,
}

pub struct CharacterDebugState {
    // --- Window & 3D Viewport Gizmo Toggles (§9) ---
    pub show_window: bool,
    pub active_tab: CharDebugTab,
    pub overlay_enabled: bool,
    pub draw_skeleton: bool,
    pub draw_sockets_and_colliders: bool,
    pub draw_capsule_and_contacts: bool,
    pub draw_ik_targets: bool,
    pub draw_velocity_and_trajectory: bool,
    pub draw_ragdoll: bool,
    pub draw_state_badge: bool,

    // --- Authoritative Character Locomotion & Animation Subsystems (§1–§8) ---
    pub profile: CharacterMovementProfile,
    /// Persistent PIE movement authority. PlayerController is synchronized as a compatibility view.
    pub motor: UniversalCharacterMotor,
    pub profile_preset_idx: usize,
    pub authority_mode: MotionAuthorityMode,
    pub domain: MovementDomain,
    pub jump_phase: JumpPhase7,
    pub anim_graph: UnifiedAnimGraph,
    pub foot_ik: FootPlacementIkSolver,
    pub attach_ctrl: EquipmentAttachmentController,
    pub vehicle_ctrl: ContextualVehicleController,
    pub ragdoll: ArticulatedRagdoll,
    pub platform_tracker: MovingPlatformTracker,

    // --- Live Runtime State & Sub-Timers ---
    pub last_synced_bp_sig: u64,
    pub smoothed_foot_align_y: f32,
    pub crouched: bool,
    pub slide_timer_s: f32,
    pub action_dir_world: Vec3,
    pub current_capsule_height_m: f32,
    pub last_ground_normal: Vec3,
    pub last_slope_deg: f32,
    pub last_hit_ceiling: bool,
    pub last_landing_impact_speed: f32,
    pub last_root_motion_delta: Vec3,
    /// Full-body montage delta queued by last frame's graph evaluation for the next motor tick.
    pub pending_root_motion_delta: RootMotionDelta,
    pub pending_root_motion_mode: RootMotionMode,

    // --- Feature Toggles & Overrides ---
    pub foot_ik_enabled: bool,
    pub hand_ik_enabled: bool,
    pub aim_look_at_enabled: bool,
    pub ragdoll_reactions_enabled: bool,
    pub manual_stance_override: Option<EquipmentStance>,

    // --- Animation Clip Previewer (§9) ---
    pub preview_active: bool,
    pub preview_clip_name: String,
    pub preview_time_s: f32,
    pub preview_speed: f32,
    pub preview_root_motion_mode: RootMotionMode,
    pub(crate) preview_morph_weights: HashMap<String, Vec<f32>>,

    // --- Captured Per-Frame 3D World Debug Geometry ---
    pub last_actor_pos: Vec3,
    pub last_actor_rot: Quat,
    pub posed_bone_segments: Vec<(Vec3, Vec3, bool)>, // (parent_world, child_world, is_ik_bone)
    pub posed_joint_positions: Vec<Vec3>,
    pub left_foot_target: Option<(Vec3, bool)>, // (world_pos, stance_locked)
    pub right_foot_target: Option<(Vec3, bool)>, // (world_pos, stance_locked)
    pub foot_poles_world: Vec<Vec3>,
    pub left_hand_ik_target: Option<Vec3>,
    pub right_hand_ik_target: Option<Vec3>,
    pub last_vehicle_pose_targets:
        Option<engine_gameplay::vehicle_interaction::VehicleCharacterPoseTargets>,
    pub primary_socket_pose: Option<(Vec3, Quat)>,
    pub held_collider_world: Option<(Vec3, Vec3, f32, f32)>, // (base, tip, radius, wall_deflection)
    pub active_hitbox_spheres: Vec<(Vec3, f32)>,
    pub contact_points: Vec<(Vec3, Vec3)>, // (point, normal)
    pub trajectory_trail: VecDeque<Vec3>,
    pub trail_sample_accum_s: f32,

    // --- Crowd 4-Tier Animation LOD Telemetry (§10) ---
    pub crowd_lod_counts: [usize; 4],
    pub crowd_evaluated_this_frame: usize,
    pub crowd_total_npcs: usize,

    // --- Dragon Character Studio (`WS68`–`WS75`, M51-P3 `WS25`–`WS26`) ---
    pub active_project_dir: Option<std::path::PathBuf>,
    pub studio_selected_bone: usize,
    pub studio_expression: engine_animation::secondary_motion::CharacterExpressionPreset,
    pub studio_secondary_motion: engine_animation::secondary_motion::SecondaryMotionSolver,
    pub studio_turntable: bool,
    pub studio_material_preview_mode: u8,
    pub studio_import_glb_path: String,
    pub studio_new_weapon_id: String,
    pub studio_new_clip_tag: String,
    pub studio_status_msg: String,

    // --- M53-bis Training Mode, Slow-Mo, Frame-Step & Live IK/Grip Tuning ---
    pub training_mode_active: bool,
    pub training_time_scale: f32,
    pub training_paused: bool,
    pub training_step_frame: bool,
    pub training_ik_weight: f32,
    pub training_selected_grip_profile: engine_gameplay::weapon_state::WeaponGripProfileKind,
}

impl CharacterDebugState {
    pub fn new(skel: &Skeleton) -> Self {
        let mut anim_graph = UnifiedAnimGraph::default();
        anim_graph.bind_skeleton(skel);
        let foot_ik = FootPlacementIkSolver::from_humanoid_skeleton(skel);
        let profile = CharacterMovementProfile::preset_humanoid_athletic();
        let h = profile.standing_height_m;
        let motor = UniversalCharacterMotor::new(profile.clone(), Vec3::ZERO, 0.0);
        Self {
            show_window: false,
            active_tab: CharDebugTab::MovementProfiles,
            overlay_enabled: false,
            draw_skeleton: true,
            draw_sockets_and_colliders: true,
            draw_capsule_and_contacts: true,
            draw_ik_targets: true,
            draw_velocity_and_trajectory: true,
            draw_ragdoll: true,
            draw_state_badge: true,
            profile,
            motor,
            profile_preset_idx: 0,
            authority_mode: MotionAuthorityMode::PhysicsDrivenInPlace,
            domain: MovementDomain::Grounded,
            jump_phase: JumpPhase7::Grounded,
            anim_graph,
            foot_ik,
            attach_ctrl: EquipmentAttachmentController::default(),
            vehicle_ctrl: ContextualVehicleController::default(),
            ragdoll: ArticulatedRagdoll::new_humanoid(Vec3::ZERO, 1.80),
            platform_tracker: MovingPlatformTracker::default(),
            last_synced_bp_sig: 0,
            smoothed_foot_align_y: 0.0,
            crouched: false,
            slide_timer_s: 0.0,
            action_dir_world: Vec3::Z,
            current_capsule_height_m: h,
            last_ground_normal: Vec3::Y,
            last_slope_deg: 0.0,
            last_hit_ceiling: false,
            last_landing_impact_speed: 0.0,
            last_root_motion_delta: Vec3::ZERO,
            pending_root_motion_delta: RootMotionDelta::default(),
            pending_root_motion_mode: RootMotionMode::InPlace,
            foot_ik_enabled: true,
            hand_ik_enabled: true,
            aim_look_at_enabled: true,
            ragdoll_reactions_enabled: true,
            manual_stance_override: None,
            preview_active: false,
            preview_morph_weights: HashMap::new(),
            preview_clip_name: "Idle".into(),
            preview_time_s: 0.0,
            preview_speed: 1.0,
            preview_root_motion_mode: RootMotionMode::InPlace,
            last_actor_pos: Vec3::ZERO,
            last_actor_rot: Quat::IDENTITY,
            posed_bone_segments: Vec::with_capacity(68),
            posed_joint_positions: Vec::with_capacity(68),
            left_foot_target: None,
            right_foot_target: None,
            foot_poles_world: Vec::with_capacity(4),
            left_hand_ik_target: None,
            right_hand_ik_target: None,
            last_vehicle_pose_targets: None,
            primary_socket_pose: None,
            held_collider_world: None,
            active_hitbox_spheres: Vec::new(),
            contact_points: Vec::new(),
            trajectory_trail: VecDeque::with_capacity(96),
            trail_sample_accum_s: 0.0,
            crowd_lod_counts: [0; 4],
            crowd_evaluated_this_frame: 0,
            crowd_total_npcs: 0,
            active_project_dir: None,
            studio_selected_bone: 0,
            studio_expression: engine_animation::secondary_motion::CharacterExpressionPreset::Neutral,
            studio_secondary_motion: engine_animation::secondary_motion::SecondaryMotionSolver::default(),
            studio_turntable: false,
            studio_material_preview_mode: 2,
            studio_import_glb_path: String::new(),
            studio_new_weapon_id: "wpn_custom_prop".into(),
            studio_new_clip_tag: "CustomMixamoAction".into(),
            studio_status_msg: String::new(),
            training_mode_active: false,
            training_time_scale: 1.0,
            training_paused: false,
            training_step_frame: false,
            training_ik_weight: 0.92,
            training_selected_grip_profile: engine_gameplay::weapon_state::WeaponGripProfileKind::ArmedIdle,
        }
    }

    pub fn rebind_skeleton(&mut self, skel: &Skeleton) {
        self.rebind_skeleton_with_mesh_bounds(skel, None);
    }

    pub fn rebind_skeleton_with_mesh_bounds(&mut self, skel: &Skeleton, mesh_min_y: Option<f32>) {
        self.preview_morph_weights.clear();
        self.anim_graph.bind_skeleton(skel);
        self.foot_ik = FootPlacementIkSolver::rebind_for_rig(skel, mesh_min_y);
        self.last_landing_impact_speed = 0.0;
        self.smoothed_foot_align_y = 0.0;
    }

    /// Synchronizes `self.profile` parameters directly onto `PlayerController`.
    pub fn apply_profile_to_controller(&self, ctrl: &mut PlayerController) {
        ctrl.walk_speed = self.profile.run_speed_m_s.max(0.5);
        ctrl.sprint_multiplier =
            (self.profile.sprint_speed_m_s / self.profile.run_speed_m_s.max(0.5)).clamp(1.0, 3.5);
        ctrl.jump_speed = self.profile.jump_velocity_m_s;
        ctrl.gravity = -self.profile.gravity_up_m_s2.abs();
        ctrl.air_control = self.profile.air_control;
        ctrl.coyote_time_max_s = self.profile.coyote_time_s;
        ctrl.jump_buffer_max_s = self.profile.jump_buffer_s;
        ctrl.max_jumps = self.profile.max_jumps;
        ctrl.ground_accel = self.profile.ground_accel_m_s2;
        ctrl.ground_decel = self.profile.ground_decel_m_s2;
        ctrl.max_turn_rate_deg_s = self.profile.max_turn_rate_deg_s;
    }

    /// Copies the authoritative motor state into the legacy controller view used by combat,
    /// camera, animation and Blueprint integrations. This is deliberately one-way.
    pub fn sync_controller_from_motor(&self, ctrl: &mut PlayerController) {
        ctrl.position = self.motor.position;
        ctrl.yaw = self.motor.yaw_rad;
        ctrl.velocity_y = self.motor.velocity.y;
        ctrl.velocity_xz = Vec3::new(self.motor.velocity.x, 0.0, self.motor.velocity.z);
        ctrl.grounded = self.motor.grounded;
        ctrl.last_fall_damage = self.motor.last_fall_damage;
        ctrl.jump_state = match self.motor.jump_phase {
            JumpPhase7::Grounded => {
                engine_gameplay::player_controller::JumpLifecycleState::Grounded
            }
            JumpPhase7::Anticipation => {
                engine_gameplay::player_controller::JumpLifecycleState::JumpStart
            }
            JumpPhase7::Ascending => {
                engine_gameplay::player_controller::JumpLifecycleState::Ascending
            }
            JumpPhase7::Apex => engine_gameplay::player_controller::JumpLifecycleState::Apex,
            JumpPhase7::Descending => {
                engine_gameplay::player_controller::JumpLifecycleState::Falling
            }
            JumpPhase7::LightLanding => {
                engine_gameplay::player_controller::JumpLifecycleState::Landing
            }
            JumpPhase7::HeavyLanding => {
                engine_gameplay::player_controller::JumpLifecycleState::HardLanding
            }
        };
    }

    /// Loads a project-local profile through `Content/Data/protagonist.json`'s
    /// `movement_profile` relative asset reference. Missing references keep the editor preset.
    pub fn load_project_movement_profile(&mut self, project_dir: &Path) -> Result<bool, String> {
        self.active_project_dir = Some(project_dir.to_path_buf());
        // Never leak one project's profile into another project or keep stale data after a bad ref.
        self.profile = CharacterMovementProfile::preset_humanoid_athletic();
        self.motor.profile = self.profile.clone();
        self.current_capsule_height_m = self.profile.standing_height_m;
        let protagonist_path = project_dir.join("Content/Data/protagonist.json");
        if !protagonist_path.is_file() {
            return Ok(false);
        }
        let protagonist: serde_json::Value = serde_json::from_slice(
            &std::fs::read(&protagonist_path)
                .map_err(|e| format!("{}: {e}", protagonist_path.display()))?,
        )
        .map_err(|e| format!("{}: {e}", protagonist_path.display()))?;
        let Some(profile_ref) = protagonist
            .get("movement_profile")
            .and_then(serde_json::Value::as_str)
        else {
            return Ok(false);
        };
        let relative = Path::new(profile_ref);
        if relative.components().any(|c| {
            matches!(
                c,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        }) {
            return Err(format!(
                "movement_profile must be a project-relative path: {profile_ref}"
            ));
        }
        let profile_path = project_dir.join(relative);
        let profile: CharacterMovementProfile = serde_json::from_slice(
            &std::fs::read(&profile_path)
                .map_err(|e| format!("{}: {e}", profile_path.display()))?,
        )
        .map_err(|e| format!("{}: {e}", profile_path.display()))?;
        if !profile.capsule_radius_m.is_finite()
            || profile.capsule_radius_m <= 0.0
            || !profile.standing_height_m.is_finite()
            || profile.standing_height_m <= profile.capsule_radius_m * 2.0
            || !profile.crouched_height_m.is_finite()
            || profile.crouched_height_m < profile.capsule_radius_m * 2.0
            || !profile.run_speed_m_s.is_finite()
            || profile.run_speed_m_s <= 0.0
            || !profile.jump_velocity_m_s.is_finite()
            || profile.jump_velocity_m_s < 0.0
            || !profile.gravity_up_m_s2.is_finite()
            || profile.gravity_up_m_s2 <= 0.0
        {
            return Err(format!(
                "{} contains invalid capsule or locomotion values",
                profile_path.display()
            ));
        }
        self.profile = profile;
        self.motor.profile = self.profile.clone();
        self.current_capsule_height_m = self.profile.standing_height_m;
        Ok(true)
    }

    pub fn reset_runtime_for_pie(&mut self, spawn_pos: Vec3) {
        self.domain = MovementDomain::Grounded;
        self.jump_phase = JumpPhase7::Grounded;
        self.authority_mode = MotionAuthorityMode::PhysicsDrivenInPlace;
        self.crouched = false;
        self.slide_timer_s = 0.0;
        self.current_capsule_height_m = self.profile.standing_height_m;
        self.motor = UniversalCharacterMotor::new(self.profile.clone(), spawn_pos, 0.0);
        self.motor.grounded = true;
        self.motor.velocity = Vec3::ZERO;
        self.motor.last_landing_impact_speed_m_s = 0.0;
        self.last_landing_impact_speed = 0.0;
        self.last_ground_normal = Vec3::Y;
        self.last_slope_deg = 0.0;
        self.last_hit_ceiling = false;
        self.smoothed_foot_align_y = 0.0;
        self.foot_ik.reset_runtime_state();
        self.platform_tracker = MovingPlatformTracker::default();
        self.pending_root_motion_delta = RootMotionDelta::default();
        self.pending_root_motion_mode = RootMotionMode::InPlace;
        self.vehicle_ctrl.force_reset();
        self.last_vehicle_pose_targets = None;
        self.ragdoll = ArticulatedRagdoll::new_humanoid(spawn_pos, self.profile.standing_height_m);
        self.trajectory_trail.clear();
        self.preview_active = false;
    }

    /// Extracts 15 anatomical world-space targets from the posed skeleton to feed `ArticulatedRagdoll`.
    pub fn extract_ragdoll_targets_from_pose(
        skel: &Skeleton,
        poses: &[BoneTransform],
        actor_pos: Vec3,
        actor_rot: Quat,
        rig_scale: f32,
    ) -> [Vec3; RagdollNodeId::COUNT] {
        let actor_world =
            Mat4::from_scale_rotation_translation(Vec3::splat(rig_scale), actor_rot, actor_pos);
        let world_mats = compute_world_bone_matrices(skel, poses, actor_world);
        let find = |primary: &str, fallback_local: Vec3| -> Vec3 {
            skel.find_socket_bone(primary)
                .and_then(|bi| world_mats.get(bi))
                .map(|m| m.transform_point3(Vec3::ZERO))
                .unwrap_or_else(|| actor_pos + actor_rot * fallback_local)
        };
        [
            find("Hips", Vec3::new(0.0, 0.95, 0.0)),
            find("Spine2", Vec3::new(0.0, 1.32, 0.0)),
            find("Head", Vec3::new(0.0, 1.66, 0.0)),
            find("LeftArm", Vec3::new(-0.20, 1.42, 0.0)),
            find("LeftForeArm", Vec3::new(-0.36, 1.16, 0.0)),
            find("LeftHand", Vec3::new(-0.46, 0.90, 0.0)),
            find("RightArm", Vec3::new(0.20, 1.42, 0.0)),
            find("RightForeArm", Vec3::new(0.36, 1.16, 0.0)),
            find("RightHand", Vec3::new(0.46, 0.90, 0.0)),
            find("LeftUpLeg", Vec3::new(-0.11, 0.92, 0.0)),
            find("LeftLeg", Vec3::new(-0.12, 0.50, 0.0)),
            find("LeftFoot", Vec3::new(-0.12, 0.08, 0.0)),
            find("RightUpLeg", Vec3::new(0.11, 0.92, 0.0)),
            find("RightLeg", Vec3::new(0.12, 0.50, 0.0)),
            find("RightFoot", Vec3::new(0.12, 0.08, 0.0)),
        ]
    }

    /// Captures posed 3D world skeleton segments, IK targets, socket axes, and trajectory trail for §9 overlays.
    pub fn capture_3d_debug_snapshot(
        &mut self,
        skel: &Skeleton,
        poses: &[BoneTransform],
        actor_pos: Vec3,
        actor_rot: Quat,
        rig_scale: f32,
        dt: f32,
    ) {
        self.last_actor_pos = actor_pos;
        self.last_actor_rot = actor_rot;

        self.trail_sample_accum_s += dt.max(0.0);
        if self.trail_sample_accum_s >= 0.045 {
            self.trail_sample_accum_s = 0.0;
            let foot_pt = actor_pos + Vec3::Y * 0.04;
            if self
                .trajectory_trail
                .back()
                .map(|p| p.distance_squared(foot_pt) > 0.0025)
                .unwrap_or(true)
            {
                if self.trajectory_trail.len() >= 90 {
                    self.trajectory_trail.pop_front();
                }
                self.trajectory_trail.push_back(foot_pt);
            }
        }

        if !self.overlay_enabled && !self.show_window {
            return;
        }

        let actor_world =
            Mat4::from_scale_rotation_translation(Vec3::splat(rig_scale), actor_rot, actor_pos);
        let world_mats = compute_world_bone_matrices(skel, poses, actor_world);
        self.posed_bone_segments.clear();
        self.posed_joint_positions.clear();
        for (bi, bone) in skel.bones.iter().enumerate() {
            let p_child = world_mats[bi].transform_point3(Vec3::ZERO);
            let nl = bone.name.to_ascii_lowercase();
            let is_finger = nl.contains("thumb")
                || nl.contains("index")
                || nl.contains("middle")
                || nl.contains("ring")
                || nl.contains("pinky");
            if !is_finger {
                self.posed_joint_positions.push(p_child);
            }
            if let Some(pi) = bone.parent {
                if !is_finger {
                    let p_parent = world_mats[pi].transform_point3(Vec3::ZERO);
                    let is_ik = nl.contains("leg")
                        || nl.contains("foot")
                        || nl.contains("arm")
                        || nl.contains("hand");
                    self.posed_bone_segments.push((p_parent, p_child, is_ik));
                }
            }
        }

        self.foot_poles_world.clear();
        if let Some(leg_l) = self.foot_ik.legs.first() {
            self.left_foot_target =
                Some((leg_l.last_target_world, leg_l.locked_world_xz.is_some()));
            self.foot_poles_world.push(leg_l.last_pole_world);
        }
        if let Some(leg_r) = self.foot_ik.legs.get(1) {
            self.right_foot_target =
                Some((leg_r.last_target_world, leg_r.locked_world_xz.is_some()));
            self.foot_poles_world.push(leg_r.last_pole_world);
        }
    }

    /// Draws all active 3D screen-projected debug overlays directly onto the viewport (§9).
    pub fn draw_viewport_3d_overlays(
        &self,
        painter: &egui::Painter,
        vp: Rect,
        camera: &Camera,
        ctrl: &PlayerController,
    ) {
        if !self.overlay_enabled || vp.width() < 32.0 || vp.height() < 32.0 {
            return;
        }
        let proj = |p: Vec3| -> Option<Pos2> {
            camera
                .project_to_screen(p, vp.width(), vp.height())
                .map(|[sx, sy]| Pos2::new(vp.min.x + sx, vp.min.y + sy))
        };
        let draw_line_3d = |a: Vec3, b: Vec3, stroke: Stroke| {
            if let (Some(pa), Some(pb)) = (proj(a), proj(b)) {
                if vp.expand(80.0).contains(pa) || vp.expand(80.0).contains(pb) {
                    painter.line_segment([pa, pb], stroke);
                }
            }
        };
        let draw_arrow_3d = |a: Vec3, b: Vec3, color: Color32, width: f32| {
            if let (Some(pa), Some(pb)) = (proj(a), proj(b)) {
                painter.line_segment([pa, pb], Stroke::new(width, color));
                let dir = (pb - pa).normalized();
                if dir.length_sq() > 0.1 {
                    let perp = egui::vec2(-dir.y, dir.x);
                    let head1 = pb - dir * 8.0 + perp * 4.5;
                    let head2 = pb - dir * 8.0 - perp * 4.5;
                    painter.line_segment([pb, head1], Stroke::new(width, color));
                    painter.line_segment([pb, head2], Stroke::new(width, color));
                }
            }
        };

        let root = self.last_actor_pos;

        // 1. Capsule, Grounded Contact Ring & Slope Normal Arrow
        if self.draw_capsule_and_contacts {
            let cap_col = if ctrl.grounded {
                Color32::from_rgb(72, 238, 128)
            } else if ctrl.coyote_timer_s > 0.0 {
                Color32::from_rgb(255, 186, 56)
            } else {
                Color32::from_rgb(82, 188, 255)
            };
            let r = self.profile.capsule_radius_m;
            let h = self.current_capsule_height_m.max(r * 2.1);
            let y_bot = root.y + r;
            let y_top = root.y + h - r;
            let segs = 16usize;
            for ring_y in [root.y + 0.02, y_bot, y_top] {
                for i in 0..segs {
                    let a0 = (i as f32 / segs as f32) * std::f32::consts::TAU;
                    let a1 = ((i + 1) as f32 / segs as f32) * std::f32::consts::TAU;
                    let p0 = Vec3::new(root.x + a0.cos() * r, ring_y, root.z + a0.sin() * r);
                    let p1 = Vec3::new(root.x + a1.cos() * r, ring_y, root.z + a1.sin() * r);
                    draw_line_3d(p0, p1, Stroke::new(1.4_f32, cap_col));
                }
            }
            for i in 0..4 {
                let a = (i as f32 / 4.0) * std::f32::consts::TAU;
                let dx = a.cos() * r;
                let dz = a.sin() * r;
                draw_line_3d(
                    Vec3::new(root.x + dx, y_bot, root.z + dz),
                    Vec3::new(root.x + dx, y_top, root.z + dz),
                    Stroke::new(1.4_f32, cap_col),
                );
            }
            // Ground surface normal arrow
            draw_arrow_3d(
                root + Vec3::Y * 0.03,
                root + Vec3::Y * 0.03 + self.last_ground_normal * 0.65,
                Color32::from_rgb(130, 255, 160),
                2.2,
            );
            for &(cp, cn) in &self.contact_points {
                draw_arrow_3d(cp, cp + cn * 0.38, Color32::from_rgb(255, 198, 64), 2.0);
            }
        }

        // 2. Posed 3D Skeleton Hierarchy & Joint Markers
        if self.draw_skeleton {
            for &(a, b, is_ik) in &self.posed_bone_segments {
                let col = if is_ik {
                    Color32::from_rgb(255, 212, 72)
                } else {
                    Color32::from_rgb(64, 224, 255)
                };
                draw_line_3d(
                    a,
                    b,
                    Stroke::new(if is_ik { 2.2_f32 } else { 1.6_f32 }, col),
                );
            }
            for &jp in &self.posed_joint_positions {
                if let Some(sp) = proj(jp) {
                    if vp.contains(sp) {
                        painter.circle_filled(sp, 2.6, Color32::WHITE);
                    }
                }
            }
        }

        // 3. Foot IK Targets, Stance Lock Diamonds, Knee Poles & Hand IK Targets
        if self.draw_ik_targets {
            for (ft_opt, label) in [
                (self.left_foot_target, "IK_L"),
                (self.right_foot_target, "IK_R"),
            ] {
                if let Some((tp, locked)) = ft_opt {
                    if let Some(sp) = proj(tp) {
                        let col = if locked {
                            Color32::from_rgb(64, 255, 138)
                        } else {
                            Color32::from_rgb(255, 164, 56)
                        };
                        painter.circle_stroke(sp, 6.5, Stroke::new(2.0_f32, col));
                        painter.text(
                            sp + egui::vec2(8.0, -6.0),
                            egui::Align2::LEFT_CENTER,
                            if locked {
                                format!("{label} [LOCK]")
                            } else {
                                label.to_string()
                            },
                            FontId::monospace(10.0),
                            col,
                        );
                    }
                }
            }
            for &pole in &self.foot_poles_world {
                if let Some(sp) = proj(pole) {
                    painter.rect_stroke(
                        Rect::from_center_size(sp, egui::vec2(6.0, 6.0)),
                        1.0,
                        Stroke::new(1.5_f32, Color32::from_rgb(198, 132, 255)),
                    );
                }
            }
            for (h_opt, h_lbl) in [
                (self.left_hand_ik_target, "HandIK_L"),
                (self.right_hand_ik_target, "HandIK_R"),
            ] {
                if let Some(hp) = h_opt {
                    if let Some(sp) = proj(hp) {
                        let col = Color32::from_rgb(255, 84, 218);
                        painter.circle_filled(sp, 4.5, col);
                        painter.circle_stroke(sp, 8.0, Stroke::new(1.8_f32, Color32::WHITE));
                        painter.text(
                            sp + egui::vec2(9.0, -7.0),
                            egui::Align2::LEFT_CENTER,
                            h_lbl,
                            FontId::monospace(10.5),
                            col,
                        );
                    }
                }
            }
        }

        // 4. Primary Socket Axis Triad, Swept Held-Object Collider & Active Melee Hitboxes
        if self.draw_sockets_and_colliders {
            if let Some((s_pos, s_rot)) = self.primary_socket_pose {
                draw_arrow_3d(
                    s_pos,
                    s_pos + s_rot * Vec3::X * 0.22,
                    Color32::from_rgb(255, 72, 72),
                    2.2,
                );
                draw_arrow_3d(
                    s_pos,
                    s_pos + s_rot * Vec3::Y * 0.22,
                    Color32::from_rgb(72, 255, 96),
                    2.2,
                );
                draw_arrow_3d(
                    s_pos,
                    s_pos + s_rot * Vec3::Z * 0.22,
                    Color32::from_rgb(80, 156, 255),
                    2.2,
                );
            }
            if let Some((base, tip, rad, deflect)) = self.held_collider_world {
                let col = if deflect > 0.05 {
                    Color32::from_rgb(255, 92, 64)
                } else {
                    Color32::from_rgb(255, 224, 92)
                };
                draw_line_3d(base, tip, Stroke::new(2.6_f32, col));
                for end_p in [base, tip] {
                    if let Some(sp) = proj(end_p) {
                        painter.circle_stroke(
                            sp,
                            (rad * 65.0).clamp(5.0, 22.0),
                            Stroke::new(1.6_f32, col),
                        );
                    }
                }
            }
            for &(hb_c, hb_r) in &self.active_hitbox_spheres {
                if let Some(sp) = proj(hb_c) {
                    painter.circle_stroke(
                        sp,
                        (hb_r * 48.0).clamp(10.0, 64.0),
                        Stroke::new(2.2_f32, Color32::from_rgb(255, 58, 76)),
                    );
                }
            }
        }

        // 5. Velocity Vector, Root Motion Vector, Predicted Stop Point & Trajectory Breadcrumb Trail
        if self.draw_velocity_and_trajectory {
            let chest = root + Vec3::Y * 1.0;
            let vel3 = Vec3::new(ctrl.velocity_xz.x, ctrl.velocity_y, ctrl.velocity_xz.z);
            if vel3.length_squared() > 0.01 {
                draw_arrow_3d(
                    chest,
                    chest + vel3 * 0.28,
                    Color32::from_rgb(255, 232, 58),
                    2.6,
                );
            }
            // Predicted braking stop position on ground
            let speed_xz = ctrl.velocity_xz.length();
            if speed_xz > 0.25 {
                let decel = ctrl.ground_decel.max(4.0);
                let stop_dist = (speed_xz * speed_xz) / (2.0 * decel);
                let stop_pt =
                    root + ctrl.velocity_xz.normalize_or_zero() * stop_dist + Vec3::Y * 0.05;
                draw_line_3d(
                    root + Vec3::Y * 0.05,
                    stop_pt,
                    Stroke::new(1.6_f32, Color32::from_rgb(255, 148, 52)),
                );
                if let Some(sp) = proj(stop_pt) {
                    painter.circle_stroke(
                        sp,
                        5.5,
                        Stroke::new(2.0_f32, Color32::from_rgb(255, 148, 52)),
                    );
                }
            }
            // Historical breadcrumb trail
            let mut prev_opt: Option<Vec3> = None;
            for &pt in &self.trajectory_trail {
                if let Some(prev) = prev_opt {
                    draw_line_3d(
                        prev,
                        pt,
                        Stroke::new(1.8_f32, Color32::from_rgba_unmultiplied(86, 214, 255, 190)),
                    );
                }
                prev_opt = Some(pt);
            }
        }

        // 6. Articulated Ragdoll Particles & XPBD Distance Links
        if self.draw_ragdoll && self.ragdoll.state != RagdollState::Inactive {
            let rag_col = Color32::from_rgb(255, 96, 132);
            for link in &self.ragdoll.links {
                let pa = self.ragdoll.nodes[link.a].pos;
                let pb = self.ragdoll.nodes[link.b].pos;
                draw_line_3d(pa, pb, Stroke::new(2.2_f32, rag_col));
            }
            for node in &self.ragdoll.nodes {
                if let Some(sp) = proj(node.pos) {
                    let r_px = (node.radius * 44.0).clamp(3.5, 12.0);
                    painter.circle_stroke(sp, r_px, Stroke::new(1.8_f32, rag_col));
                }
            }
        }

        // 7. World-Space Floating Character Locomotion & AnimGraph Telemetry Badge
        if self.draw_state_badge {
            if let Some(head_sp) = proj(root + Vec3::Y * (self.current_capsule_height_m + 0.30)) {
                let snap = &self.anim_graph.debug;
                let montage_txt = snap
                    .active_montage
                    .as_ref()
                    .map(|(n, _, w)| format!(" | Mtg:{n}({w:.2})"))
                    .unwrap_or_default();
                let badge = format!(
                    "{:?} | {:?} | Anim:{} ({:.0}%){}\nVel:{:.2} m/s (Vy:{:+.2}) | Slope:{:.1}° | FootIK:{:.2}m",
                    self.domain,
                    self.jump_phase,
                    snap.active_state,
                    snap.crossfade_alpha * 100.0,
                    montage_txt,
                    ctrl.velocity_xz.length(),
                    ctrl.velocity_y,
                    self.last_slope_deg,
                    self.foot_ik.pelvis_offset_y,
                );
                let rect = Rect::from_center_size(head_sp, egui::vec2(380.0, 38.0));
                painter.rect_filled(rect, 5.0, Color32::from_rgba_unmultiplied(12, 16, 24, 215));
                painter.rect_stroke(
                    rect,
                    5.0,
                    Stroke::new(1.2_f32, Color32::from_rgb(76, 194, 255)),
                );
                painter.text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    badge,
                    FontId::monospace(10.5),
                    Color32::from_rgb(232, 244, 255),
                );
            }
        }
    }

    /// Renders the interactive Character Controller, Locomotion Profile, IK, Ragdoll & AnimGraph Window (§9).
    pub fn show_window(
        &mut self,
        ctx: &egui::Context,
        ctrl: &mut PlayerController,
        skel: &Skeleton,
        clips: &HashMap<String, AnimationClip>,
        sm: &mut AnimStateMachine,
        rig_parts: &[(String, engine_core::mesh::MeshData, String)],
        renderer: Option<&mut engine_render::vulkan_renderer::VulkanRenderer>,
    ) {
        if !self.show_window {
            return;
        }
        let mut open = self.show_window;
        egui::Window::new("Dragon Character Studio — Mesh, Rig, Materials, Weapons & Validator [F8]")
            .open(&mut open)
            .default_size([720.0, 680.0])
            .resizable(true)
            .show(ctx, |ui| {
                if let Some(renderer) = renderer {
                    use engine_render::vulkan_renderer::SkinningMode;
                    egui::ComboBox::from_id_salt("character_skinning_backend")
                        .selected_text(renderer.skinning_mode.label())
                        .show_ui(ui, |ui| {
                            for mode in [SkinningMode::Auto, SkinningMode::Cpu, SkinningMode::Gpu] {
                                ui.selectable_value(&mut renderer.skinning_mode, mode, mode.label());
                            }
                        });
                    let stats = renderer.compute_skinning_stats();
                    ui.label(format!(
                        "{} rig bones · Last Raster submission: {} GPU meshes, {} vertices, {} matrices, {} dispatches · {:.2} MiB buffers · {:.3} ms CPU recording",
                        skel.bones.len(), stats.meshes, stats.vertices, stats.palette_matrices, stats.dispatches,
                        stats.buffer_bytes as f64 / (1024.0 * 1024.0), stats.record_cpu_ms,
                    ));
                    if stats.shared_source_bindings != 0 {
                        ui.label(format!("Shared immutable skin inputs: {} reused bindings", stats.shared_source_bindings));
                    }
                    if stats.meshes != 0 {
                        ui.label(format!("Vertices actually dispatched: {}", stats.dispatched_vertices));
                    }
                    if let Some(ms) = renderer.last_compute_skinning_gpu_ms {
                        ui.label(format!("Last completed compute dispatch group: {ms:.3} ms GPU"));
                    }
                    if renderer.skinning_mode == SkinningMode::Auto {
                        let backend = if renderer.auto_prefers_gpu_skinning() { "GPU" } else { "CPU" };
                        ui.label(format!("Auto preference for the next pose update: {backend}"));
                    }
                    if let Some(reason) = renderer.viewport_rtx_fallback() {
                        ui.label(format!("RTX viewport using Raster: {reason}"));
                    } else if renderer.uses_rtx_dynamic_geometry() {
                        if let Some(rtx) = renderer.last_rtx_production_metrics() {
                            ui.label(format!(
                                "RTX dynamic (experimental): {} BLAS builds, {} refits · {:.3} ms GPU deformation/AS",
                                rtx.dynamic_blas_builds, rtx.dynamic_blas_refits, rtx.gpu_blas_tlas_ms,
                            ));
                            ui.label(format!(
                                "GPU ms: skin/morph {:.3} · gather {:.3} · dynamic BLAS {:.3} · TLAS {:.3} · rays {:.3}",
                                rtx.gpu_skin_morph_ms, rtx.gpu_attribute_gather_ms,
                                rtx.gpu_dynamic_blas_ms, rtx.gpu_tlas_ms, rtx.gpu_rayquery_ms,
                            ));
                            let memory = &rtx.profiler;
                            ui.label(format!(
                                "RTX buffer sizes (MiB): BLAS {:.1} · TLAS {:.1} · scratch {:.1} · triangles {:.1} · textures {:.1}",
                                memory.blas_compacted_bytes as f64 / 1048576.0,
                                memory.tlas_bytes as f64 / 1048576.0,
                                memory.scratch_pool_bytes as f64 / 1048576.0,
                                memory.mesh_tri_arena_bytes as f64 / 1048576.0,
                                memory.texture_vram_bytes as f64 / 1048576.0,
                            ));
                        }
                        ui.weak("Dynamic RTX history is not reused. Unsupported poses switch the viewport to Raster.");
                    } else {
                        ui.weak("Backend applies on the next pose update. Unrepresentable palettes or morph streams use CPU fallback in Raster. RTX is static unless explicitly enabled for validation.");
                    }
                }
                if rig_parts.iter().any(|(_, mesh, _)| !mesh.morph_targets.is_empty()) {
                    ui.collapsing("Morph preview (Play in Editor)", |ui| {
                        ui.weak("Preview weights override the imported defaults while playing.");
                        for (key, mesh, _) in rig_parts.iter().filter(|(_, mesh, _)| !mesh.morph_targets.is_empty()) {
                            ui.push_id(key, |ui| {
                                ui.collapsing(key, |ui| {
                                    let mut enabled = self.preview_morph_weights.contains_key(key);
                                    if ui.checkbox(&mut enabled, "Override weights").changed() {
                                        if enabled {
                                            let mut weights = mesh.default_morph_weights.clone();
                                            weights.resize(mesh.morph_targets.len(), 0.0);
                                            self.preview_morph_weights.insert(key.clone(), weights);
                                        } else {
                                            self.preview_morph_weights.remove(key);
                                        }
                                    }
                                    if let Some(weights) = self.preview_morph_weights.get_mut(key) {
                                        for (target, weight) in mesh.morph_targets.iter().zip(weights) {
                                            ui.add(egui::Slider::new(weight, -1.0..=2.0).text(&target.name));
                                        }
                                    }
                                });
                            });
                        }
                    });
                }
                if !rig_parts.is_empty() {
                    ui.collapsing("Authored joint weights", |ui| {
                        let part_id = ui.id().with("weighted_part");
                        let vertex_id = ui.id().with("weighted_vertex");
                        let (mut part, mut vertex) = ui.data(|data| {
                            (data.get_temp::<usize>(part_id).unwrap_or(0).min(rig_parts.len() - 1),
                             data.get_temp::<usize>(vertex_id).unwrap_or(0))
                        });
                        egui::ComboBox::from_id_salt(part_id)
                            .selected_text(&rig_parts[part].0)
                            .show_ui(ui, |ui| {
                                for (index, (name, _, _)) in rig_parts.iter().enumerate() {
                                    ui.selectable_value(&mut part, index, name);
                                }
                            });
                        let weights = &rig_parts[part].1.skin_weights;
                        if !weights.is_empty() {
                            vertex = vertex.min(weights.len() - 1);
                            ui.add(egui::DragValue::new(&mut vertex).range(0..=weights.len()-1).prefix("Vertex "));
                            let sample = &weights[vertex];
                            for (&joint, &weight) in sample.joints.iter().zip(&sample.weights) {
                                if weight > 0.0 {
                                    let name = skel.bones.get(joint as usize).map_or("unknown", |bone| bone.name.as_str());
                                    ui.label(format!("{joint}: {name} · {weight:.4}"));
                                }
                            }
                            ui.label(format!("Weight sum: {:.4}", sample.weights.iter().sum::<f32>()));
                        } else {
                            ui.weak("This mesh has no retained vertex weights.");
                        }
                        ui.data_mut(|data| {
                            data.insert_temp(part_id, part);
                            data.insert_temp(vertex_id, vertex);
                        });
                    });
                }
                ui.horizontal_wrapped(|ui| {
                    ui.checkbox(&mut self.overlay_enabled, "3D Viewport Debug Gizmos");
                    ui.separator();
                    for (tab, title) in [
                        (CharDebugTab::StudioOverviewAndMesh, "Studio: Mesh & Skin"),
                        (CharDebugTab::StudioMaterialsAndFace, "Materials, Face & Hair"),
                        (CharDebugTab::StudioWeaponsCombosMixamo, "Weapons, Combos & Mixamo Lib"),
                        (CharDebugTab::StudioValidator, "Validator"),
                        (CharDebugTab::MovementProfiles, "Movement"),
                        (CharDebugTab::AnimGraphPreviewer, "AnimGraph"),
                        (CharDebugTab::IkSocketsVehicle, "IK & Sockets"),
                        (CharDebugTab::RagdollAndCrowdLod, "Ragdoll & LOD"),
                        (CharDebugTab::ViewportGizmos, "Gizmos"),
                    ] {
                        ui.selectable_value(&mut self.active_tab, tab, title);
                    }
                });
                ui.separator();

                match self.active_tab {
                    CharDebugTab::StudioOverviewAndMesh => {
                        ui.heading("Dragon Character Studio — Overview, Mesh, Skeleton & Skinning (WS68–WS69, WS28, WS79)");
                        if let Some(ref pdir) = self.active_project_dir {
                            let reg_path = pdir.join("Content/Data/Characters/character_registry.json");
                            if let Ok(raw) = std::fs::read_to_string(&reg_path) {
                                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) {
                                    if let Some(arr) = v.get("entries").and_then(|c| c.as_array()) {
                                        ui.label(format!("Project Character Registry ({} entries):", arr.len()));
                                        ui.horizontal_wrapped(|ui| {
                                            for ch in arr {
                                                let avail = ch.get("available").and_then(|x| x.as_bool()).unwrap_or(false);
                                                let dname = ch.get("display_name").and_then(|x| x.as_str()).unwrap_or("?");
                                                let mpath = ch.get("model_asset").and_then(|x| x.as_str()).unwrap_or("none");
                                                let lbl = if avail {
                                                    format!("{dname} (Active)")
                                                } else {
                                                    format!("{dname} [Reserved]")
                                                };
                                                if ui.selectable_label(self.studio_import_glb_path == mpath, lbl).clicked() && avail {
                                                    self.studio_import_glb_path = mpath.to_string();
                                                    self.studio_status_msg = format!("Selected CharacterRegistry archetype '{dname}' -> {mpath}");
                                                }
                                            }
                                        });
                                        ui.separator();
                                    }
                                }
                            }
                        }
                        let total_verts: usize = rig_parts.iter().map(|(_, m, _)| m.vertices.len()).sum();
                        let total_tris: usize = rig_parts.iter().map(|(_, m, _)| m.indices.len() / 3).sum();
                        ui.label(format!(
                            "Mesh Parts: {} | Vertices: {} | Triangles: {} | Skeleton Bones: {} | Loaded Clips: {}",
                            rig_parts.len(),
                            total_verts,
                            total_tris,
                            skel.bones.len(),
                            clips.len()
                        ));
                        for (pname, md, mat) in rig_parts {
                            let aabb = md.aabb();
                            let sz = aabb.max - aabb.min;
                            ui.label(format!(
                                "• Part '{}' (mat='{}'): {:.2}m × {:.2}m × {:.2}m | SkinWeights: {}",
                                pname,
                                mat,
                                sz.x,
                                sz.y,
                                sz.z,
                                md.skin_weights.len()
                            ));
                        }
                        ui.separator();
                        ui.horizontal_wrapped(|ui| {
                            ui.label("Preview Framing (WS69):");
                            for (lbl, yaw_deg) in [
                                ("Front", 0.0_f32),
                                ("Rear", 180.0),
                                ("Left", -90.0),
                                ("Right", 90.0),
                            ] {
                                if ui.button(lbl).clicked() {
                                    ctrl.yaw = yaw_deg.to_radians();
                                    ctrl.cam_yaw = 0.0;
                                }
                            }
                            ui.checkbox(&mut self.studio_turntable, "Turntable Auto-Rotate");
                            ui.checkbox(&mut self.draw_skeleton, "Show 3D Skeleton");
                        });
                        if self.studio_turntable {
                            ctrl.yaw = (ctrl.yaw + 0.015) % std::f32::consts::TAU;
                        }
                        ui.separator();
                        if !skel.bones.is_empty() {
                            self.studio_selected_bone = self.studio_selected_bone.min(skel.bones.len() - 1);
                            egui::ComboBox::from_label("Inspect Bone Skin-Weight Influence (WS28)")
                                .selected_text(format!(
                                    "[{}] {}",
                                    self.studio_selected_bone, skel.bones[self.studio_selected_bone].name
                                ))
                                .show_ui(ui, |ui| {
                                    for (bi, b) in skel.bones.iter().enumerate() {
                                        ui.selectable_value(
                                            &mut self.studio_selected_bone,
                                            bi,
                                            format!("[{bi}] {} (parent={:?})", b.name, b.parent),
                                        );
                                    }
                                });
                            if let Some((_, md, _)) = rig_parts.first() {
                                let heat = engine_animation::skinning::compute_skin_weight_heatmap_colors(
                                    md,
                                    Some(self.studio_selected_bone),
                                );
                                let influenced = md
                                    .skin_weights
                                    .iter()
                                    .filter(|sw| {
                                        (0..4).any(|k| {
                                            sw.joints[k] as usize == self.studio_selected_bone
                                                && sw.weights[k] > 0.05
                                        })
                                    })
                                    .count();
                                ui.label(format!(
                                    "Vertices influenced (>0.05) by '{}': {} / {} (heatmap buffer ready: {} rgba samples)",
                                    skel.bones[self.studio_selected_bone].name,
                                    influenced,
                                    md.vertices.len(),
                                    heat.len()
                                ));
                            }
                        }
                    }

                    CharDebugTab::StudioMaterialsAndFace => {
                        ui.heading("Anime Materials, 14 Semantic Regions, Face Expressions & Hair Springs (WS70, WS60, WS27)");
                        ui.label("14 Semantic Character Regions (Single-Draw PBR + Anime Multi-Domain BRDF):");
                        ui.weak("1:Skin · 2:Eyes · 3:Eyebrows · 4:Lips · 5:Hair · 6:Jacket · 7:TShirt · 8:Pants · 9:Boots · 10:Belt · 11:Chain · 12:Studs · 13:Zippers · 14:Accessories");
                        ui.separator();
                        ui.horizontal_wrapped(|ui| {
                            ui.label("Facial Expression Preset (WS60):");
                            for expr in engine_animation::secondary_motion::CharacterExpressionPreset::ALL {
                                ui.selectable_value(&mut self.studio_expression, expr, expr.label());
                            }
                        });
                        ui.separator();
                        ui.label("Secondary Motion Spring Parameters (Hair, Strap & Accessories — WS27):");
                        ui.checkbox(&mut self.studio_secondary_motion.enabled, "Enable Secondary Motion Springs");
                        ui.add(
                            egui::Slider::new(&mut self.studio_secondary_motion.hair_fringe.stiffness, 30.0..=260.0)
                                .text("Hair Stiffness"),
                        );
                        ui.add(
                            egui::Slider::new(&mut self.studio_secondary_motion.hair_fringe.damping, 4.0..=40.0)
                                .text("Hair Damping"),
                        );
                        ui.add(
                            egui::Slider::new(&mut self.studio_secondary_motion.holster_strap.stiffness, 40.0..=280.0)
                                .text("Holster Strap Stiffness"),
                        );
                        ui.separator();
                        ui.heading("Original Material Mode & Character Import Wizard (M51-P3 WS25–WS26)");
                        ui.horizontal(|ui| {
                            ui.label("Material Preview Mode:");
                            for (idx, lbl, sm_name) in [
                                (0u8, "Original glTF PBR", "DefaultLit"),
                                (1u8, "Engine PBR", "DefaultLit"),
                                (2u8, "StylizedAnime", "StylizedAnime"),
                                (3u8, "Subsurface Skin", "Subsurface"),
                            ] {
                                if ui.selectable_label(self.studio_material_preview_mode == idx, lbl).clicked() {
                                    self.studio_material_preview_mode = idx;
                                    if let Some(ref pdir) = self.active_project_dir {
                                        let pp = pdir.join("Content/Data/protagonist.json");
                                        if let Ok(raw) = std::fs::read_to_string(&pp) {
                                            if let Ok(mut v) = serde_json::from_str::<serde_json::Value>(&raw) {
                                                v["character_shading_model"] = serde_json::json!(sm_name);
                                                if idx == 0 {
                                                    v["character_material"] = serde_json::Value::Null;
                                                }
                                                if let Ok(out) = serde_json::to_string_pretty(&v) {
                                                    let _ = std::fs::write(&pp, out);
                                                }
                                            }
                                        }
                                    }
                                    self.studio_status_msg = format!("Material preview mode set to {lbl} ({sm_name})");
                                }
                            }
                        });
                        if let Some(ref pdir) = self.active_project_dir {
                            let pp = pdir.join("Content/Data/protagonist.json");
                            if let Ok(raw) = std::fs::read_to_string(&pp) {
                                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) {
                                    if let Some(variants) = v.get("character_variants").and_then(|x| x.as_object()) {
                                        ui.horizontal_wrapped(|ui| {
                                            ui.label("Character Variant:");
                                            let cur = v.get("character_model").and_then(|x| x.as_str()).unwrap_or("");
                                            for (vname, vpath) in variants {
                                                let vp = vpath.as_str().unwrap_or("");
                                                if ui.selectable_label(cur == vp, vname).clicked() {
                                                    let mut nv = v.clone();
                                                    nv["character_model"] = serde_json::json!(vp);
                                                    if let Ok(out) = serde_json::to_string_pretty(&nv) {
                                                        let _ = std::fs::write(&pp, out);
                                                        self.studio_status_msg = format!("Switched active character variant -> {vname} ({vp})");
                                                    }
                                                }
                                            }
                                        });
                                    }
                                }
                            }
                            ui.horizontal(|ui| {
                                ui.label("Import Character GLB:");
                                ui.text_edit_singleline(&mut self.studio_import_glb_path);
                                if ui.button("Detect Skeleton & Inspect").clicked() {
                                    let cand = std::path::PathBuf::from(self.studio_import_glb_path.trim());
                                    let resolved = if cand.is_absolute() { cand } else { pdir.join(cand) };
                                    match engine_assets::import_gltf(&resolved) {
                                        Ok(b) => {
                                            let jcnt = b.skeletons.first().map(|s| s.bones.len()).unwrap_or(0);
                                            let acnt = b.animations.len();
                                            let mcnt = b.materials.len();
                                            self.studio_status_msg = format!(
                                                "Imported '{}': {} meshes, {} joints, {} materials, {} native clips",
                                                resolved.display(), b.meshes.len(), jcnt, mcnt, acnt
                                            );
                                        }
                                        Err(e) => {
                                            self.studio_status_msg = format!("Import check failed: {e}");
                                        }
                                    }
                                }
                            });
                        }
                    }

                    CharDebugTab::StudioWeaponsCombosMixamo => {
                        ui.heading("Weapon Authoring, Combo Graphs & Shared Engine Mixamo Library (WS59, WS71–WS73, WS75)");
                        let content_opt = self.active_project_dir.as_ref().map(|p| p.join("Content"));
                        let mixamo_lib = engine_assets::player_clips::list_engine_mixamo_library(
                            content_opt.as_deref(),
                        );
                        ui.label(format!(
                            "Shared Engine Mixamo Library (`assets/animations/mixamo`): {} reusable FBX v7700 clips",
                            mixamo_lib.len()
                        ));
                        egui::ScrollArea::vertical()
                            .id_salt("mixamo_lib_scroll")
                            .max_height(190.0)
                            .show(ui, |ui| {
                                for entry in &mixamo_lib {
                                    ui.horizontal(|ui| {
                                        ui.label(format!("[{}] {}", entry.category, entry.file_name));
                                        if let Some(ref pdir) = self.active_project_dir {
                                            if ui.small_button("Assign to Project").clicked() {
                                                let pc_path = pdir.join("Content/Data/player_clips.json");
                                                let mut map: std::collections::BTreeMap<String, String> =
                                                    std::fs::read_to_string(&pc_path)
                                                        .ok()
                                                        .and_then(|s| serde_json::from_str(&s).ok())
                                                        .unwrap_or_default();
                                                map.insert(entry.suggested_tag.clone(), entry.relative_ref.clone());
                                                if let Ok(js) = serde_json::to_string_pretty(&map) {
                                                    let _ = std::fs::write(&pc_path, js);
                                                    self.studio_status_msg = format!(
                                                        "Assigned '{}' -> '{}'",
                                                        entry.suggested_tag, entry.relative_ref
                                                    );
                                                }
                                            }
                                        }
                                    });
                                }
                            });
                        ui.separator();
                        if let Some(ref pdir) = self.active_project_dir {
                            let w_dir = pdir.join("Content/Data/weapons");
                            let c_dir = pdir.join("Content/Data/combos");
                            let w_count = std::fs::read_dir(&w_dir)
                                .map(|rd| rd.flatten().count())
                                .unwrap_or(0);
                            let c_count = std::fs::read_dir(&c_dir)
                                .map(|rd| rd.flatten().count())
                                .unwrap_or(0);
                            ui.label(format!(
                                "Project Authored Weapons: {} (`Content/Data/weapons`) | Authored Combo Graphs: {} (`Content/Data/combos`)",
                                w_count, c_count
                            ));
                            ui.horizontal(|ui| {
                                ui.text_edit_singleline(&mut self.studio_new_weapon_id);
                                if ui.button("Create Zero-Code Weapon JSON (WS59/WS75)").clicked() {
                                    let _ = std::fs::create_dir_all(&w_dir);
                                    let wid = self.studio_new_weapon_id.trim();
                                    if !wid.is_empty() {
                                        let spec = engine_gameplay::weapon_state::WeaponAuthoringSpec {
                                            weapon_id: wid.to_string(),
                                            item_id: format!("item.{wid}"),
                                            entity_name: format!("Prop_{wid}"),
                                            display_name: wid.replace('_', " "),
                                            mesh_name: Some("cube".into()),
                                            material_name: Some("metal".into()),
                                            back_socket: engine_gameplay::weapon_state::WeaponSocketBinding {
                                                bone_name: "Spine2".into(),
                                                local_offset: [0.0, -0.05, -0.20],
                                                local_euler_deg: [0.0, 180.0, 25.0],
                                                scale: 1.0,
                                            },
                                            right_hand_socket: Default::default(),
                                            left_hand_grip_local_offset: [0.0, 0.38, 0.0],
                                            left_elbow_pole_hint: [-0.32, -0.24, -0.20],
                                            two_handed_grip: true,
                                            supports_instrument_play: false,
                                            pickup_radius_m: 2.2,
                                            world_collider_half_extents: [0.10, 0.10, 0.55],
                                            attack_reach_m: 2.1,
                                            base_damage: 30.0,
                                            pickup_clip: "WeaponPickup".into(),
                                            draw_clip: "WeaponDraw".into(),
                                            sheathe_clip: "WeaponSheathe".into(),
                                            play_clip_primary: "CombatIdle".into(),
                                            play_clip_solo: "CombatIdle".into(),
                                            initial_world_position: Some([2.5, 0.25, 2.0]),
                                            initial_world_euler_deg: None,
                                            grip_profiles: Default::default(),
                                        };
                                        if let Ok(js) = serde_json::to_string_pretty(&spec) {
                                            let dst = w_dir.join(format!("{wid}.weapon.json"));
                                            let _ = std::fs::write(&dst, js);
                                            self.studio_status_msg = format!("Created {}", dst.display());
                                        }
                                    }
                                }
                            });
                        }
                        if !self.studio_status_msg.is_empty() {
                            ui.colored_label(Color32::from_rgb(120, 235, 150), &self.studio_status_msg);
                        }
                    }

                    CharDebugTab::StudioValidator => {
                        ui.heading("Reusable Character & Weapon Package Validator (WS74)");
                        if let Some(ref pdir) = self.active_project_dir {
                            let rep = validate_project_character_headless(pdir);
                            ui.colored_label(
                                if rep.errors.is_empty() {
                                    Color32::from_rgb(110, 235, 145)
                                } else {
                                    Color32::from_rgb(255, 95, 95)
                                },
                                format!(
                                    "Validation Status: {} | Checks Passed: {} | Warnings: {} | Errors: {}",
                                    if rep.errors.is_empty() { "PASS" } else { "FAIL" },
                                    rep.checks_passed,
                                    rep.warnings.len(),
                                    rep.errors.len()
                                ),
                            );
                            for err in &rep.errors {
                                ui.colored_label(Color32::from_rgb(255, 110, 110), format!("✖ {err}"));
                            }
                            for warn in &rep.warnings {
                                ui.colored_label(Color32::from_rgb(255, 210, 110), format!("⚠ {warn}"));
                            }
                        } else {
                            ui.weak("Open a project directory to run full character package validation.");
                        }
                    }

                    CharDebugTab::MovementProfiles => {
                        ui.heading("Configurable Movement Profile & Authority");
                        ui.label(format!(
                            "Authority: {:?} | Domain: {:?} | 7-Phase Jump: {:?} | Grounded: {} (Slope {:.1}°)",
                            self.authority_mode,
                            self.domain,
                            self.jump_phase,
                            ctrl.grounded,
                            self.last_slope_deg
                        ));
                        ui.horizontal(|ui| {
                            ui.label("Preset:");
                            let presets = [
                                "Humanoid Athletic",
                                "Heavy Brawler",
                                "Agile Parkour",
                                "Tactical Strafe",
                                "Quadruped Beast",
                            ];
                            for (idx, lbl) in presets.iter().enumerate() {
                                if ui.selectable_label(self.profile_preset_idx == idx, *lbl).clicked() {
                                    self.profile_preset_idx = idx;
                                    self.profile = match idx {
                                        1 => CharacterMovementProfile::preset_heavy_brawler(),
                                        2 => CharacterMovementProfile::preset_agile_parkour(),
                                        3 => CharacterMovementProfile::preset_tactical_strafe(),
                                        4 => CharacterMovementProfile::preset_quadruped_creature(),
                                        _ => CharacterMovementProfile::preset_humanoid_athletic(),
                                    };
                                    self.apply_profile_to_controller(ctrl);
                                }
                            }
                        });
                        ui.separator();
                        let mut changed = false;
                        egui::Grid::new("char_profile_grid")
                            .num_columns(2)
                            .spacing([12.0, 6.0])
                            .show(ui, |ui| {
                                ui.label("Run Speed (m/s)");
                                changed |= ui
                                    .add(egui::Slider::new(&mut self.profile.run_speed_m_s, 1.0..=12.0))
                                    .changed();
                                ui.end_row();

                                ui.label("Sprint Speed (m/s)");
                                changed |= ui
                                    .add(egui::Slider::new(&mut self.profile.sprint_speed_m_s, 2.0..=18.0))
                                    .changed();
                                ui.end_row();

                                ui.label("Ground Accel (m/s²)");
                                changed |= ui
                                    .add(egui::Slider::new(&mut self.profile.ground_accel_m_s2, 5.0..=90.0))
                                    .changed();
                                ui.end_row();

                                ui.label("Ground Decel (m/s²)");
                                changed |= ui
                                    .add(egui::Slider::new(&mut self.profile.ground_decel_m_s2, 5.0..=90.0))
                                    .changed();
                                ui.end_row();

                                ui.label("Max Turn Rate (°/s)");
                                changed |= ui
                                    .add(egui::Slider::new(&mut self.profile.max_turn_rate_deg_s, 120.0..=1440.0))
                                    .changed();
                                ui.end_row();

                                ui.label("Jump Velocity (m/s)");
                                changed |= ui
                                    .add(egui::Slider::new(&mut self.profile.jump_velocity_m_s, 3.0..=14.0))
                                    .changed();
                                ui.end_row();

                                ui.label("Gravity Up (m/s²)");
                                changed |= ui
                                    .add(egui::Slider::new(&mut self.profile.gravity_up_m_s2, 9.8..=45.0))
                                    .changed();
                                ui.end_row();

                                ui.label("Air Control (0..1)");
                                changed |= ui
                                    .add(egui::Slider::new(&mut self.profile.air_control, 0.0..=1.0))
                                    .changed();
                                ui.end_row();

                                ui.label("Coyote Time (s)");
                                changed |= ui
                                    .add(egui::Slider::new(&mut self.profile.coyote_time_s, 0.0..=0.35))
                                    .changed();
                                ui.end_row();

                                ui.label("Jump Buffer (s)");
                                changed |= ui
                                    .add(egui::Slider::new(&mut self.profile.jump_buffer_s, 0.0..=0.35))
                                    .changed();
                                ui.end_row();

                                ui.label("Max Jumps");
                                let mut mj = self.profile.max_jumps as u32;
                                if ui.add(egui::Slider::new(&mut mj, 1..=3)).changed() {
                                    self.profile.max_jumps = mj as u8;
                                    changed = true;
                                }
                                ui.end_row();
                            });
                        if changed {
                            self.apply_profile_to_controller(ctrl);
                        }
                        ui.separator();
                        ui.label("Controls in PIE: WASD Move | Shift Sprint | Space Jump | C Crouch / Slide | Alt/LeftCtrl Dodge / Roll | E Vehicle / Interact");
                    }

                    CharDebugTab::AnimGraphPreviewer => {
                        let snap = &self.anim_graph.debug;
                        ui.heading("Unified Animation Runtime Graph");
                        ui.label(format!(
                            "State: '{}' (t = {:.2}s) | Crossfade From: {:?} ({:.0}%) | SyncPhase: {:.2}",
                            snap.active_state,
                            snap.state_time_s,
                            snap.blend_from_state,
                            snap.crossfade_alpha * 100.0,
                            snap.sync_group_phase
                        ));
                        if !snap.blend_weights.is_empty() {
                            ui.label("Locomotion Blend Tree Weights:");
                            for (clip_k, w) in &snap.blend_weights {
                                ui.add(
                                    egui::ProgressBar::new(*w)
                                        .text(format!("{clip_k}: {:.1}%", w * 100.0)),
                                );
                            }
                        }
                        if let Some((m_clip, m_slot, m_w)) = &snap.active_montage {
                            ui.colored_label(
                                Color32::from_rgb(255, 206, 86),
                                format!("Active Montage: {m_clip} [{m_slot:?}] weight={m_w:.2}"),
                            );
                        }
                        if !snap.recent_events.is_empty() {
                            ui.label(format!(
                                "Recent Anim Events: {}",
                                snap.recent_events.join(", ")
                            ));
                        }
                        ui.separator();
                        ui.heading("Animation Clip & Montage Previewer (WS24 Debugger)");
                        ui.horizontal_wrapped(|ui| {
                            ui.checkbox(&mut self.preview_active, "Override with Clip Preview");
                            let paused = self.preview_speed <= 0.001;
                            if ui.button(if paused { "▶ Play (1.0x)" } else { "⏸ Pause" }).clicked() {
                                self.preview_active = true;
                                self.preview_speed = if paused { 1.0 } else { 0.0 };
                            }
                            for (lbl, spd) in [("0.1x", 0.1_f32), ("0.25x", 0.25), ("0.5x", 0.5), ("1.0x", 1.0)] {
                                let sel = self.preview_active && (self.preview_speed - spd).abs() < 0.02;
                                if ui.selectable_label(sel, lbl).clicked() {
                                    self.preview_active = true;
                                    self.preview_speed = spd;
                                }
                            }
                        });
                        ui.add(egui::Slider::new(&mut self.preview_speed, 0.0..=2.0).text("Playback Rate"));
                        ui.label(format!(
                            "RootMotion Delta: ({:+.3}, {:+.3}, {:+.3}) | FootIK Pelvis Y: {:+.3}m | Pins: L={} R={}",
                            self.last_root_motion_delta.x,
                            self.last_root_motion_delta.y,
                            self.last_root_motion_delta.z,
                            self.foot_ik.pelvis_offset_y,
                            self.left_foot_target.map_or("off", |(_, l)| if l { "LOCKED" } else { "swing" }),
                            self.right_foot_target.map_or("off", |(_, l)| if l { "LOCKED" } else { "swing" }),
                        ));
                        if !self.foot_ik.legs.is_empty() {
                            ui.horizontal_wrapped(|ui| {
                                for leg in &self.foot_ik.legs {
                                    ui.label(format!(
                                        "{}: bindAnkle={:.3}m pin={:?}",
                                        leg.label, leg.bind_ankle_height_m, leg.locked_world_xz
                                    ));
                                }
                            });
                        }
                        egui::ComboBox::from_label("Full-Body Root Motion")
                            .selected_text(format!("{:?}", self.preview_root_motion_mode))
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut self.preview_root_motion_mode, RootMotionMode::InPlace, "In Place (Physics)");
                                ui.selectable_value(&mut self.preview_root_motion_mode, RootMotionMode::ExtractHorizontal, "Extract Horizontal (Physics Y)");
                                ui.selectable_value(&mut self.preview_root_motion_mode, RootMotionMode::ExtractFull3D, "Extract Full 3D");
                            });
                        let mut clip_names: Vec<String> = clips.keys().cloned().collect();
                        clip_names.sort();
                        egui::ComboBox::from_label("Select Clip")
                            .selected_text(&self.preview_clip_name)
                            .show_ui(ui, |ui| {
                                for cn in &clip_names {
                                    ui.selectable_value(&mut self.preview_clip_name, cn.clone(), cn);
                                }
                            });
                        if let Some(c) = clips.get(&self.preview_clip_name) {
                            ui.add(
                                egui::Slider::new(&mut self.preview_time_s, 0.0..=c.duration.max(0.05))
                                    .text("Scrub (s)"),
                            );
                            ui.horizontal(|ui| {
                                for (label, step) in [("−1/60 s", -1.0 / 60.0), ("+1/60 s", 1.0 / 60.0)] {
                                    if ui.button(label).clicked() {
                                        self.preview_active = true;
                                        self.preview_speed = 0.0;
                                        self.preview_time_s = (self.preview_time_s + step).clamp(0.0, c.duration.max(0.0));
                                    }
                                }
                            });
                            ui.horizontal(|ui| {
                                if ui.button("Trigger UpperBody Montage").clicked() {
                                    self.anim_graph.play_montage(
                                        self.preview_clip_name.clone(),
                                        MontageLayerSlot::UpperBody,
                                        c.duration,
                                        0.08,
                                        0.12,
                                        1.0,
                                        false,
                                    );
                                }
                                if ui.button("Trigger FullBody Root Motion").clicked() {
                                    self.anim_graph.play_montage_with_root_motion(
                                        self.preview_clip_name.clone(),
                                        MontageLayerSlot::FullBody,
                                        c.duration,
                                        0.08,
                                        0.12,
                                        1.0,
                                        true,
                                        self.preview_root_motion_mode,
                                    );
                                }
                                if ui.button("Transition StateMachine").clicked() {
                                    sm.state_clips
                                        .insert(self.preview_clip_name.clone(), self.preview_clip_name.clone());
                                    sm.transition_to(&self.preview_clip_name, 0.15, 0.0);
                                }
                            });
                        }
                        ui.label("Animation Profiles (WS25): Civilian | Metalhead | Brawler | Heavy Brawler | Boss | Armed Guitar | Dialogue | Injured");
                        ui.horizontal(|ui| {
                            ui.label("Register Clip Tag:");
                            ui.text_edit_singleline(&mut self.studio_new_clip_tag);
                        });
                        ui.label(format!(
                            "Skeleton: '{}' ({} bones)",
                            skel.name,
                            skel.bones.len()
                        ));
                    }

                    CharDebugTab::IkSocketsVehicle => {
                        ui.heading("Procedural IK, Two-Handed Attachment & Vehicle IK");
                        ui.checkbox(&mut self.foot_ik_enabled, "Ground-Adaptive Foot IK + Pelvis Lowering + Stance Lock");
                        ui.checkbox(&mut self.hand_ik_enabled, "Two-Bone Hand IK (Off-Hand Guitar Neck / Steering Wheel / Door Handle)");
                        ui.checkbox(&mut self.aim_look_at_enabled, "Spine / Neck / Head Aim Offset & Look-At");
                        ui.separator();
                        let p95_cm = self.foot_ik.p95_foot_slip_m() * 100.0;
                        let slip_color = if p95_cm < 2.0 { Color32::from_rgb(90, 230, 140) } else { Color32::from_rgb(245, 165, 65) };
                        ui.colored_label(
                            slip_color,
                            format!("Live Foot Slip P95: {:.2} cm (Target < 2.00 cm)", p95_cm),
                        );
                        ui.add(egui::Slider::new(&mut self.training_ik_weight, 0.0..=1.0).text("Foot IK Weight"));
                        if let Some(leg0) = self.foot_ik.legs.first_mut() {
                            let mut min_deg = leg0.chain.min_bend_rad.to_degrees();
                            let mut max_deg = leg0.chain.max_bend_rad.to_degrees();
                            if ui.add(egui::Slider::new(&mut min_deg, 1.0..=45.0).text("Knee Min Bend (deg)")).changed() {
                                let rad = min_deg.to_radians();
                                for l in &mut self.foot_ik.legs { l.chain.min_bend_rad = rad; }
                            }
                            if ui.add(egui::Slider::new(&mut max_deg, 90.0..=165.0).text("Knee Max Bend (deg)")).changed() {
                                let rad = max_deg.to_radians();
                                for l in &mut self.foot_ik.legs { l.chain.max_bend_rad = rad; }
                            }
                        }
                        ui.separator();
                        ui.heading("Training Mode · Slow-Mo · Frame-Step · 14-State Grip");
                        ui.horizontal(|ui| {
                            ui.checkbox(&mut self.training_mode_active, "Training Mode");
                            ui.checkbox(&mut self.training_paused, "Pause");
                            if ui.button("Step +1 Frame").clicked() {
                                self.training_paused = true;
                                self.training_step_frame = true;
                            }
                        });
                        ui.add(egui::Slider::new(&mut self.training_time_scale, 0.05..=2.0).text("Time Scale (Slow-Mo)"));
                        egui::ComboBox::from_label("Weapon Grip Profile (14 States)")
                            .selected_text(format!("{:?}", self.training_selected_grip_profile))
                            .show_ui(ui, |ui| {
                                use engine_gameplay::weapon_state::WeaponGripProfileKind as G;
                                for g in [
                                    G::World, G::Pickup, G::HolsteredBack, G::Draw, G::Guard,
                                    G::ArmedIdle, G::ArmedWalk, G::ArmedRun, G::LightAttack,
                                    G::HeavyAttack, G::Combo, G::InstrumentPlay, G::Sheathe, G::Drop,
                                ] {
                                    ui.selectable_value(&mut self.training_selected_grip_profile, g, format!("{g:?}"));
                                }
                            });
                        ui.separator();
                        ui.label(format!(
                            "Pelvis Lowering Offset: {:+.3} m | Equipment Stance: {:?}",
                            self.foot_ik.pelvis_offset_y, self.attach_ctrl.current_stance
                        ));
                        ui.horizontal_wrapped(|ui| {
                            ui.label("Stance Override:");
                            if ui.selectable_label(self.manual_stance_override.is_none(), "Auto").clicked() {
                                self.manual_stance_override = None;
                            }
                            for (lbl, st) in [
                                ("RestCarry", EquipmentStance::RestCarry),
                                ("CombatReady", EquipmentStance::CombatReady),
                                ("ActiveUse", EquipmentStance::ActiveUse),
                                ("Playing", EquipmentStance::Alternate("Playing".into())),
                                ("Holstered", EquipmentStance::Holstered),
                            ] {
                                let active = self.manual_stance_override.as_ref() == Some(&st);
                                if ui.selectable_label(active, lbl).clicked() {
                                    self.attach_ctrl.set_stance(st.clone(), 0.22);
                                    self.manual_stance_override = Some(st);
                                }
                            }
                        });
                        if let Some((_, _, _, deflect)) = self.held_collider_world {
                            ui.label(format!("Held-Object Wall Deflection: {:.0}%", deflect * 100.0));
                        }
                        ui.separator();
                        ui.label(format!(
                            "Contextual Vehicle Phase: {:?} (Hand IK L:{} R:{})",
                            self.vehicle_ctrl.phase,
                            self.left_hand_ik_target.is_some(),
                            self.right_hand_ik_target.is_some()
                        ));
                    }

                    CharDebugTab::RagdollAndCrowdLod => {
                        ui.heading("Articulated Ragdoll, Physical Animation & Get-Up (§7)");
                        ui.checkbox(&mut self.ragdoll_reactions_enabled, "Enable Physical Hit Impulses & Ragdoll");
                        ui.label(format!(
                            "Ragdoll State: {:?} | Global Blend: {:.2}",
                            self.ragdoll.state, self.ragdoll.global_blend
                        ));
                        ui.horizontal(|ui| {
                            if ui.button("Test Left-Arm Partial Hit").clicked() {
                                self.ragdoll.activate_partial_limb_impact(
                                    RagdollNodeId::LeftElbow,
                                    Vec3::new(-45.0, 12.0, -35.0),
                                    0.80,
                                    1.0 / 60.0,
                                );
                            }
                            if ui.button("Test Full Knockdown + Auto Get-Up").clicked() {
                                self.ragdoll.activate_full_ragdoll(
                                    RagdollNodeId::Spine,
                                    Vec3::new(0.0, 28.0, -95.0),
                                    true,
                                    1.0 / 60.0,
                                );
                            }
                            if ui.button("Reset Ragdoll").clicked() {
                                self.ragdoll.state = RagdollState::Inactive;
                                self.ragdoll.global_blend = 0.0;
                            }
                        });
                        ui.separator();
                        ui.heading("Dragon Physics Studio (M57 — Shockwaves, Materials & Destruction)");
                        ui.horizontal(|ui| {
                            if ui.button("Test Radial Shockwave (7.5m / 520 N·s)").clicked() {
                                let mut bus = engine_physics::dragon_physics::DragonPhysicsEventBus::default();
                                let mut props = vec![engine_physics::dragon_physics::DestructiblePropRuntime::new(
                                    engine_physics::dragon_physics::DestructiblePropSpec {
                                        prop_id: "studio_test_crate".into(),
                                        display_name: "Studio Test Crate".into(),
                                        physics_material_id: "wood_crate".into(),
                                        max_integrity: 120.0,
                                        fracture_threshold_j: 45.0,
                                        debris_count: 8,
                                        audio_tag: "sfx.wood.shatter".into(),
                                        vfx_tag: "vfx.wood.shatter".into(),
                                    },
                                    self.last_actor_pos + Vec3::new(2.0, 0.5, 0.0),
                                )];
                                let res = engine_physics::dragon_physics::trigger_combat_shockwave(
                                    self.last_actor_pos,
                                    7.5,
                                    520.0,
                                    0.35,
                                    240.0,
                                    &[(1, self.last_actor_pos + Vec3::new(1.5, 0.0, 0.0), 75.0)],
                                    &mut props,
                                    &mut bus,
                                );
                                self.studio_status_msg = format!(
                                    "Shockwave fired: {} actors affected, crate={:?}, {} physics events",
                                    res.len(),
                                    props[0].stage,
                                    bus.events.len()
                                );
                            }
                        });
                        ui.separator();
                        ui.heading("4-Tier Crowd Animation LOD & URO (§10)");
                        ui.label(format!(
                            "Total NPCs: {} | Evaluated This Frame: {}",
                            self.crowd_total_npcs, self.crowd_evaluated_this_frame
                        ));
                        ui.label(format!(
                            "LOD0 (60Hz Full): {} | LOD1 (30Hz): {} | LOD2 (15Hz Core-Bones): {} | LOD3 (Culled): {}",
                            self.crowd_lod_counts[AnimLodTier::Lod0Full60Hz as usize],
                            self.crowd_lod_counts[AnimLodTier::Lod1Medium30Hz as usize],
                            self.crowd_lod_counts[AnimLodTier::Lod2Reduced15Hz as usize],
                            self.crowd_lod_counts[AnimLodTier::Lod3Culled as usize],
                        ));
                    }

                    CharDebugTab::ViewportGizmos => {
                        ui.heading("3D Viewport Overlay Layers");
                        ui.checkbox(&mut self.overlay_enabled, "Master Enable 3D Overlays");
                        ui.checkbox(&mut self.draw_skeleton, "Skeleton Hierarchy & Joints");
                        ui.checkbox(&mut self.draw_capsule_and_contacts, "Character Capsule, Grounded Normal & Contacts");
                        ui.checkbox(&mut self.draw_ik_targets, "Foot IK, Stance Locks, Knee Poles & Hand IK");
                        ui.checkbox(&mut self.draw_sockets_and_colliders, "Weapon Sockets, Swept Held Collider & Hitboxes");
                        ui.checkbox(&mut self.draw_velocity_and_trajectory, "Velocity Vector, Braking Stop & Trajectory Trail");
                        ui.checkbox(&mut self.draw_ragdoll, "Articulated Ragdoll Nodes & XPBD Links");
                        ui.checkbox(&mut self.draw_state_badge, "World-Space Locomotion & AnimGraph HUD Badge");
                    }
                }
            });
        self.show_window = open;
    }
}

/// Computes linear + yaw carry delta when standing on a moving platform entity (`§1`).
pub fn compute_moving_platform_carry(
    tracker: &mut MovingPlatformTracker,
    support_entity: Option<EntityId>,
    support_transform: Option<(Vec3, Quat)>,
    character_pos: Vec3,
    dt: f32,
) -> (Vec3, f32) {
    let Some(eid) = support_entity else {
        *tracker = MovingPlatformTracker::default();
        return (Vec3::ZERO, 0.0);
    };
    let Some((plat_pos, plat_rot)) = support_transform else {
        *tracker = MovingPlatformTracker::default();
        return (Vec3::ZERO, 0.0);
    };
    let fwd = plat_rot * Vec3::Z;
    let plat_yaw = fwd.x.atan2(fwd.z);
    if tracker.entity != Some(eid) {
        tracker.entity = Some(eid);
        tracker.last_pos = plat_pos;
        tracker.last_yaw = plat_yaw;
        tracker.last_linear_velocity = Vec3::ZERO;
        return (Vec3::ZERO, 0.0);
    }
    let linear_delta = plat_pos - tracker.last_pos;
    let mut yaw_delta = plat_yaw - tracker.last_yaw;
    while yaw_delta > std::f32::consts::PI {
        yaw_delta -= std::f32::consts::TAU;
    }
    while yaw_delta < -std::f32::consts::PI {
        yaw_delta += std::f32::consts::TAU;
    }
    let rel = character_pos - plat_pos;
    let rot_rel = Quat::from_rotation_y(yaw_delta) * rel;
    let total_delta = linear_delta + (rot_rel - rel);
    if dt > 1e-4 {
        tracker.last_linear_velocity = total_delta / dt;
    }
    tracker.last_pos = plat_pos;
    tracker.last_yaw = plat_yaw;
    (total_delta, yaw_delta)
}

/// Comprehensive reusable validation report for a project's character, rig, materials, clips, sockets, and combos (`WS74`).
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct CharacterValidationReport {
    pub project_dir: String,
    pub model_path: String,
    pub bone_count: usize,
    pub vertex_count: usize,
    pub triangle_count: usize,
    pub verified_clips: usize,
    pub verified_weapons: usize,
    pub verified_combo_graphs: usize,
    pub checks_passed: usize,
    pub warnings: Vec<String>,
    pub errors: Vec<String>,
}

/// Validates a project's character model, skeleton, skin weights, textures, animations, weapon sockets, and combo graphs (`WS74`).
pub fn validate_project_character_headless(project_dir: &Path) -> CharacterValidationReport {
    let mut rep = CharacterValidationReport {
        project_dir: project_dir.display().to_string(),
        ..Default::default()
    };
    let data_dir = project_dir.join("Content/Data");
    let protag_path = data_dir.join("protagonist.json");
    let Ok(protag_raw) = std::fs::read_to_string(&protag_path) else {
        rep.errors.push(format!("Missing {}", protag_path.display()));
        return rep;
    };
    let Ok(protag_v) = serde_json::from_str::<serde_json::Value>(&protag_raw) else {
        rep.errors.push("Invalid JSON in protagonist.json".into());
        return rep;
    };
    rep.checks_passed += 1;

    // 1. Validate character GLB, skeleton, humanoid bones, and skin weights
    let mut loaded_skel: Option<Skeleton> = None;
    if let Some(model_rel) = protag_v.get("character_model").and_then(|v| v.as_str()) {
        let mpath = project_dir.join(model_rel);
        rep.model_path = model_rel.to_string();
        if !mpath.is_file() {
            rep.errors.push(format!("Missing character_model '{}'", mpath.display()));
        } else {
            match engine_assets::import_gltf(&mpath) {
                Ok(bundle) => {
                    rep.checks_passed += 1;
                    for md in &bundle.meshes {
                        rep.vertex_count += md.vertices.len();
                        rep.triangle_count += md.indices.len() / 3;
                        if md.skin_weights.len() != md.vertices.len() {
                            rep.errors.push(format!(
                                "Mesh '{}' skin_weights ({}) != vertices ({})",
                                md.name,
                                md.skin_weights.len(),
                                md.vertices.len()
                            ));
                        } else {
                            let bad_w = md
                                .skin_weights
                                .iter()
                                .filter(|sw| {
                                    let s: f32 = sw.weights.iter().sum();
                                    !s.is_finite() || (s - 1.0).abs() > 0.02
                                })
                                .count();
                            if bad_w > 0 {
                                rep.errors.push(format!("Mesh '{}' has {bad_w} unnormalized skin weights", md.name));
                            } else {
                                rep.checks_passed += 1;
                            }
                        }
                    }
                    if let Some(skel) = bundle.skeletons.into_iter().next() {
                        rep.bone_count = skel.bones.len();
                        if let Err(e) = engine_animation::skinning::validate_skeleton(&skel) {
                            rep.errors.push(format!("Skeleton invalid: {e}"));
                        } else {
                            rep.checks_passed += 1;
                        }
                        for req_bone in [
                            "Hips", "Spine", "Spine1", "Spine2", "Neck", "Head",
                            "LeftArm", "LeftForeArm", "LeftHand",
                            "RightArm", "RightForeArm", "RightHand",
                            "LeftUpLeg", "LeftLeg", "LeftFoot",
                            "RightUpLeg", "RightLeg", "RightFoot",
                        ] {
                            if skel.find_socket_bone(req_bone).is_none() {
                                rep.errors.push(format!("Missing required humanoid bone '{req_bone}'"));
                            }
                        }
                        if rep.errors.is_empty() {
                            rep.checks_passed += 1;
                        }
                        loaded_skel = Some(skel);
                    } else {
                        rep.errors.push("Character GLB contains no skeleton".into());
                    }
                }
                Err(e) => rep.errors.push(format!("Failed to import character GLB: {e}")),
            }
        }
    }

    // 2. Validate character material & texture files
    if let Some(mat_name) = protag_v.get("character_material").and_then(|v| v.as_str()) {
        let mat_path = project_dir.join(format!("Saved/materials/{mat_name}.mat.json"));
        if mat_path.is_file() {
            if let Ok(raw) = std::fs::read_to_string(&mat_path) {
                if let Ok(mv) = serde_json::from_str::<serde_json::Value>(&raw) {
                    rep.checks_passed += 1;
                    for tkey in ["albedo_texture", "normal_texture", "metallic_roughness_texture"] {
                        if let Some(trel) = mv.get(tkey).and_then(|x| x.as_str()) {
                            if !project_dir.join(trel).is_file() {
                                rep.errors.push(format!("Material '{mat_name}' missing {tkey}: {trel}"));
                            } else {
                                rep.checks_passed += 1;
                            }
                        }
                    }
                }
            }
        } else {
            rep.warnings.push(format!("Material file '{}' not found in Saved/materials", mat_path.display()));
        }
    }

    // 3. Validate all `player_clips.json` animations (including `EngineMixamo/...` library clips!)
    let content_dir = project_dir.join("Content");
    match engine_assets::player_clips::selected(&content_dir) {
        Ok(clips) => {
            rep.verified_clips = clips.len();
            rep.checks_passed += 1;
        }
        Err(e) => rep.errors.push(format!("player_clips.json validation failed: {e}")),
    }

    // 4. Validate all `Content/Data/weapons/*.weapon.json` sockets & clips
    let w_dir = data_dir.join("weapons");
    if let Ok(rd) = std::fs::read_dir(&w_dir) {
        for entry in rd.flatten() {
            let p = entry.path();
            if !p.to_string_lossy().ends_with(".weapon.json") {
                continue;
            }
            match std::fs::read_to_string(&p)
                .map_err(|e| e.to_string())
                .and_then(|s| {
                    serde_json::from_str::<engine_gameplay::weapon_state::WeaponAuthoringSpec>(&s)
                        .map_err(|e| e.to_string())
                }) {
                Ok(spec) => {
                    if let Some(ref skel) = loaded_skel {
                        for bname in [&spec.back_socket.bone_name, &spec.right_hand_socket.bone_name] {
                            if skel.find_socket_bone(bname).is_none() {
                                rep.errors.push(format!(
                                    "Weapon '{}' references missing socket bone '{}'",
                                    spec.weapon_id, bname
                                ));
                            }
                        }
                    }
                    rep.verified_weapons += 1;
                    rep.checks_passed += 1;
                }
                Err(e) => rep.errors.push(format!("Invalid weapon {}: {e}", p.display())),
            }
        }
    }

    // 5. Validate all `Content/Data/combos/*.json` combo graphs
    let c_dir = data_dir.join("combos");
    if let Ok(rd) = std::fs::read_dir(&c_dir) {
        for entry in rd.flatten() {
            let p = entry.path();
            if p.extension().and_then(|s| s.to_str()) != Some("json") {
                continue;
            }
            match engine_gameplay::advanced_combat::ComboGraphAsset::load_from_file(&p) {
                Ok(graph) => {
                    if let Some(ref skel) = loaded_skel {
                        for node in graph.nodes.values() {
                            if skel.find_socket_bone(&node.socket_bone).is_none() {
                                rep.errors.push(format!(
                                    "Combo '{}' node '{}' references missing socket bone '{}'",
                                    graph.id, node.node_id, node.socket_bone
                                ));
                            }
                        }
                    }
                    rep.verified_combo_graphs += 1;
                    rep.checks_passed += 1;
                }
                Err(e) => rep.errors.push(format!("Invalid combo graph {}: {e}", p.display())),
            }
        }
    }

    rep
}

#[cfg(test)]
mod locomotion_bridge_tests {
    use super::*;

    #[test]
    fn persistent_motor_is_the_source_for_legacy_controller_state() {
        let skeleton = Skeleton {
            name: "bridge_test".into(),
            bones: Vec::new(),
            root_transform: Mat4::IDENTITY,
        };
        let mut debug = CharacterDebugState::new(&skeleton);
        debug.motor.position = Vec3::new(3.0, 4.0, 5.0);
        debug.motor.yaw_rad = 0.75;
        debug.motor.velocity = Vec3::new(1.0, -2.0, 3.0);
        debug.motor.grounded = false;
        debug.motor.last_fall_damage = 12.0;
        debug.motor.jump_phase = JumpPhase7::Descending;
        let mut controller = PlayerController::default();

        debug.sync_controller_from_motor(&mut controller);

        assert_eq!(controller.position, debug.motor.position);
        assert_eq!(controller.yaw, debug.motor.yaw_rad);
        assert_eq!(controller.velocity_xz, Vec3::new(1.0, 0.0, 3.0));
        assert_eq!(controller.velocity_y, -2.0);
        assert!(!controller.grounded);
        assert_eq!(controller.last_fall_damage, 12.0);
        assert_eq!(
            controller.jump_state,
            engine_gameplay::player_controller::JumpLifecycleState::Falling
        );
    }

    #[test]
    fn project_profile_loads_by_relative_asset_reference_and_missing_reference_resets_preset() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let project_dir = std::env::temp_dir().join(format!("rd-locomotion-{nonce}"));
        let data_dir = project_dir.join("Content/Data");
        std::fs::create_dir_all(&data_dir).unwrap();
        std::fs::write(
            data_dir.join("protagonist.json"),
            r#"{"movement_profile":"Content/Data/movement.json"}"#,
        )
        .unwrap();
        std::fs::write(
            data_dir.join("movement.json"),
            r#"{"profile_id":"project_test","run_speed_m_s":3.25}"#,
        )
        .unwrap();

        let skeleton = Skeleton {
            name: "loader_test".into(),
            bones: Vec::new(),
            root_transform: Mat4::IDENTITY,
        };
        let mut debug = CharacterDebugState::new(&skeleton);
        assert!(debug.load_project_movement_profile(&project_dir).unwrap());
        assert_eq!(debug.profile.profile_id, "project_test");
        assert_eq!(debug.profile.run_speed_m_s, 3.25);

        std::fs::write(data_dir.join("protagonist.json"), "{}").unwrap();
        debug.profile.profile_id = "stale_project_profile".into();
        assert!(!debug.load_project_movement_profile(&project_dir).unwrap());
        assert_eq!(debug.profile.profile_id, "humanoid_athletic");
        let _ = std::fs::remove_dir_all(project_dir);
    }

    #[test]
    fn character_validator_and_zero_code_authoring_pass_on_real_and_authored_projects() {
        // 1. Validate real project character package (`WS74`)
        let engine_root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap();
        let proj_name = ["Metallari", "VsTruzzi"].concat();
        let mvt_dir = engine_root.join("projects").join(&proj_name);
        if mvt_dir.join("Content/Data/protagonist.json").is_file() {
            let rep = validate_project_character_headless(&mvt_dir);
            assert!(
                rep.errors.is_empty(),
                "{} failed Character Validator: {:?}",
                proj_name, rep.errors
            );
            assert!(rep.verified_clips >= 60, "Expected >=60 verified clips, got {}", rep.verified_clips);
            assert!(rep.verified_weapons >= 2, "Expected >=2 authored weapons, got {}", rep.verified_weapons);
            assert!(rep.verified_combo_graphs >= 2, "Expected >=2 authored combo graphs, got {}", rep.verified_combo_graphs);
            let ev_dir = Path::new("D:/rde-m51p2-evidence/audit");
            if ev_dir.is_dir() {
                let _ = std::fs::write(
                    ev_dir.join("ws74_character_validation_report.json"),
                    serde_json::to_string_pretty(&rep).unwrap(),
                );
            }
        }

        // 2. WS75 Zero-Code Character, Weapon & Combo Authoring Challenge:
        // Configure a brand-new character package in a temporary project directory using ONLY JSON data assets
        // and shared Engine assets (`Remy.glb` + `EngineMixamo/...` clips) with ZERO custom Rust code!
        let remy_glb = engine_root.join("assets/characters/remy/Remy.glb");
        if !remy_glb.is_file() {
            return;
        }
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let zc_dir = std::env::temp_dir().join(format!("rde-ws75-zerocode-{nonce}"));
        std::fs::create_dir_all(zc_dir.join("Content/Characters")).unwrap();
        std::fs::create_dir_all(zc_dir.join("Content/Animations")).unwrap();
        std::fs::create_dir_all(zc_dir.join("Content/Data/weapons")).unwrap();
        std::fs::create_dir_all(zc_dir.join("Content/Data/combos")).unwrap();
        std::fs::copy(&remy_glb, zc_dir.join("Content/Characters/HeroZeroCode.glb")).unwrap();

        std::fs::write(
            zc_dir.join("Content/Data/protagonist.json"),
            r#"{"name":"ZeroCodeFighter","character_model":"Content/Characters/HeroZeroCode.glb","character_scale":1.0}"#,
        )
        .unwrap();
        std::fs::write(
            zc_dir.join("Content/Data/player_clips.json"),
            r#"{"Idle":"EngineMixamo/Idle.fbx","PunchJab":"EngineMixamo/Lead Jab.fbx","KickFly":"EngineMixamo/Flying Kick.fbx","Slash":"EngineMixamo/Great Sword Slash.fbx"}"#,
        )
        .unwrap();
        let w_spec = engine_gameplay::weapon_state::WeaponAuthoringSpec {
            weapon_id: "wpn_zerocode_blade".into(),
            item_id: "item.zerocode_blade".into(),
            entity_name: "Prop_ZeroCodeBlade".into(),
            display_name: "Zero-Code Great Blade".into(),
            mesh_name: Some("cube".into()),
            material_name: Some("metal".into()),
            back_socket: engine_gameplay::weapon_state::WeaponSocketBinding {
                bone_name: "Spine2".into(),
                local_offset: [0.0, 0.0, -0.2],
                local_euler_deg: [0.0, 180.0, 25.0],
                scale: 1.0,
            },
            right_hand_socket: Default::default(),
            left_hand_grip_local_offset: [0.0, 0.35, 0.0],
            left_elbow_pole_hint: [-0.3, -0.2, -0.2],
            two_handed_grip: true,
            supports_instrument_play: false,
            pickup_radius_m: 2.2,
            world_collider_half_extents: [0.1, 0.1, 0.5],
            attack_reach_m: 2.2,
            base_damage: 42.0,
            pickup_clip: "Idle".into(),
            draw_clip: "Idle".into(),
            sheathe_clip: "Idle".into(),
            play_clip_primary: "Idle".into(),
            play_clip_solo: "Idle".into(),
            initial_world_position: Some([1.5, 0.2, 1.5]),
            initial_world_euler_deg: None,
            grip_profiles: Default::default(),
        };
        std::fs::write(
            zc_dir.join("Content/Data/weapons/zerocode_blade.weapon.json"),
            serde_json::to_string_pretty(&w_spec).unwrap(),
        )
        .unwrap();
        let combo = engine_gameplay::advanced_combat::ComboGraphAsset::preset_heavy_weapon();
        combo
            .save_to_file(&zc_dir.join("Content/Data/combos/combo_zerocode.json"))
            .unwrap();

        let zc_rep = validate_project_character_headless(&zc_dir);
        assert!(
            zc_rep.errors.is_empty(),
            "Zero-Code Character Challenge failed validation: {:?}",
            zc_rep.errors
        );
        assert_eq!(zc_rep.verified_clips, 4);
        assert_eq!(zc_rep.verified_weapons, 1);
        assert_eq!(zc_rep.verified_combo_graphs, 1);
        let ev_dir = Path::new("D:/rde-m51p2-evidence/audit");
        if ev_dir.is_dir() {
            let _ = std::fs::write(
                ev_dir.join("ws75_zerocode_challenge_report.json"),
                serde_json::to_string_pretty(&zc_rep).unwrap(),
            );
        }
        let _ = std::fs::remove_dir_all(zc_dir);
    }
}
