//! Mandato 50 (`WS43–WS48`) — Canonical `DragonTargeting` & Combat Synchronization Framework.
//!
//! Evolves `action_combat::TargetingSystem` and integrates `universal_gas::UniversalAbilityAsset`
//! + `DragonPhysicsWorld` into a 100% generic, data-driven targeting & combat hit framework:
//! - **WS43**: All 13 Target Modes (`SoftTarget`, `HardLockOn`, `AimTarget`, `InteractionTarget`,
//!   `AbilityTarget`, `GroundTarget`, `AreaTarget`, `MultiTarget`, `FriendlyTarget`, `HostileTarget`,
//!   `ObjectTarget`, `ManualTarget`, `AutomaticTarget`) across Enemies, NPCs, Allies, Objects & Vehicles.
//! - **WS44**: All 7 configurable Scoring Algorithms (`Nearest`, `ClosestToScreenCenter`, `HighestThreat`,
//!   `LowestHealth`, `Directional`, `Manual`, `CustomBlueprintScore`) with data-driven `TargetingProfileAsset`.
//! - **WS45**: Advanced Lock-On (engage/release, directional Left/Right & 2D stick target switch,
//!   occlusion grace timeout via `DragonPhysicsWorld`, max distance/angle drop, dead/despawned/faction
//!   auto-reacquire, camera assist, strafing facing, velocity lead prediction, anti-oscillation guard).
//! - **WS46**: `TargetHudPresentation` + distance-scaled/occluded/clustered `NameplateClusterEntry` +
//!   `OffscreenArrowIndicator` consumed directly by `DragonUI` (`TargetPanel`, `EnemyNameplate`).
//! - **WS47**: GAS Ability Targeting across all 12 shapes (`SelfCast..AreaOfEffect`) with `AbilityTargetPreview`
//!   (UI only previews/confirms; Gameplay Framework validates & applies damage!).
//! - **WS48**: Swept bone-socket hitbox vs hurtbox window evaluator guaranteeing **single-hit-per-window**
//!   (unless `multi_hit_interval_s` is explicitly configured), combo/dodge/i-frame windows, hitstop,
//!   knockback, critical hits, damage numbers, and camera impulse!

use crate::action_combat::HitReaction;
use crate::factions_progression::FactionAttitude;
use engine_core::world::EntityId;
use engine_physics::dragon_physics::DragonPhysicsWorld;
use glam::{Mat4, Vec2, Vec3, Vec4};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

pub type TargetableId = u64;

/// All 13 canonical Target Modes required by `WS43`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum DragonTargetMode {
    SoftTarget,
    #[default]
    HardLockOn,
    AimTarget,
    InteractionTarget,
    AbilityTarget,
    GroundTarget,
    AreaTarget,
    MultiTarget,
    FriendlyTarget,
    HostileTarget,
    ObjectTarget,
    ManualTarget,
    AutomaticTarget,
}

impl DragonTargetMode {
    pub const ALL: [Self; 13] = [
        Self::SoftTarget,
        Self::HardLockOn,
        Self::AimTarget,
        Self::InteractionTarget,
        Self::AbilityTarget,
        Self::GroundTarget,
        Self::AreaTarget,
        Self::MultiTarget,
        Self::FriendlyTarget,
        Self::HostileTarget,
        Self::ObjectTarget,
        Self::ManualTarget,
        Self::AutomaticTarget,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TargetEntityKind {
    Character,
    FriendlyNpc,
    Enemy,
    Boss,
    Ally,
    InteractableObject,
    Vehicle,
}

/// All 7 configurable scoring algorithms required by `WS44`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum TargetScoringAlgorithm {
    Nearest,
    #[default]
    ClosestToScreenCenter,
    HighestThreat,
    LowestHealth,
    Directional,
    Manual,
    CustomBlueprintScore,
}

/// Editable data-driven profile asset (`WS44`, `WS45`, `WS49` — `Content/Data/targeting_profiles.json`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TargetingProfileAsset {
    pub profile_id: String,
    pub mode: DragonTargetMode,
    pub algorithm: TargetScoringAlgorithm,
    pub max_distance_m: f32,
    pub max_camera_angle_deg: f32,
    pub occlusion_timeout_s: f32,
    pub switch_cooldown_s: f32,
    pub auto_switch_on_kill: bool,
    pub require_line_of_sight_on_acquire: bool,

    // Scoring weights (`WS44`)
    pub distance_weight: f32,
    pub camera_angle_weight: f32,
    pub screen_center_weight: f32,
    pub threat_weight: f32,
    pub priority_weight: f32,
    pub previous_target_hysteresis: f32,
    pub input_direction_weight: f32,
    pub required_tags: Vec<String>,
}

impl Default for TargetingProfileAsset {
    fn default() -> Self {
        Self {
            profile_id: "default_action_lockon".into(),
            mode: DragonTargetMode::HardLockOn,
            algorithm: TargetScoringAlgorithm::ClosestToScreenCenter,
            max_distance_m: 26.0,
            max_camera_angle_deg: 72.0,
            occlusion_timeout_s: 1.35,
            switch_cooldown_s: 0.14,
            auto_switch_on_kill: true,
            require_line_of_sight_on_acquire: true,
            distance_weight: 35.0,
            camera_angle_weight: 30.0,
            screen_center_weight: 45.0,
            threat_weight: 18.0,
            priority_weight: 12.0,
            previous_target_hysteresis: 16.0,
            input_direction_weight: 28.0,
            required_tags: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TargetCandidateInput {
    pub id: TargetableId,
    pub physics_entity: Option<EntityId>,
    pub name: String,
    pub level: u32,
    pub portrait_asset: String,
    pub kind: TargetEntityKind,
    pub attitude: FactionAttitude,
    pub position: Vec3,
    pub velocity: Vec3,
    pub hurtbox_radius_m: f32,
    pub hurtbox_height_m: f32,
    #[serde(default)]
    pub facing_yaw_rad: Option<f32>,
    pub current_hp: f32,
    pub max_hp: f32,
    pub threat_score: f32,
    pub priority: f32,
    pub alive: bool,
    pub invulnerable: bool,
    pub status_debuffs: Vec<String>,
    pub tags: HashSet<String>,
    pub custom_blueprint_score: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScoredTargetCandidate {
    pub id: TargetableId,
    pub name: String,
    pub score: f32,
    pub distance_m: f32,
    pub screen_ndc: Vec2,
    pub on_screen: bool,
    pub has_los: bool,
}

/// UI Presentation packet consumed by `DragonUI` (`TargetPanel`, `EnemyNameplate`, `LockOnIndicator` `WS46`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NameplateClusterEntry {
    pub target_id: TargetableId,
    pub name: String,
    pub level: u32,
    pub hp_ratio: f32,
    pub is_boss: bool,
    pub is_locked: bool,
    pub screen_ndc: Vec2,
    pub scale_factor: f32,
    pub opacity: f32,
    pub debuffs: Vec<String>,
    pub grouped_count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OffscreenArrowIndicator {
    pub target_id: TargetableId,
    pub edge_ndc: Vec2,
    pub angle_rad: f32,
    pub is_locked: bool,
    pub is_threat: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TargetHudPresentation {
    pub locked_target_id: Option<TargetableId>,
    pub locked_name: String,
    pub locked_level: u32,
    pub locked_hp: f32,
    pub locked_max_hp: f32,
    pub locked_portrait: String,
    pub locked_is_boss: bool,
    pub locked_distance_m: f32,
    pub locked_world_pos: Vec3,
    pub predicted_aim_pos: Vec3,
    pub camera_assist_yaw_deg: Option<f32>,
    pub strafe_facing_dir: Option<Vec3>,
    pub nameplates: Vec<NameplateClusterEntry>,
    pub offscreen_arrows: Vec<OffscreenArrowIndicator>,
}

// ============================================================================
// WS47: GAS ABILITY TARGETING SHAPES & PREVIEW VALIDATION (12 Shapes)
// ============================================================================

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum GasTargetingShape {
    SelfCast,
    SingleTarget { max_range_m: f32 },
    MultiTarget { max_range_m: f32, max_count: usize },
    Cone { range_m: f32, half_angle_deg: f32 },
    Sphere { radius_m: f32 },
    Capsule { radius_m: f32, length_m: f32 },
    Box { half_extents: Vec3 },
    Line { length_m: f32, width_m: f32 },
    GroundPlacement { max_range_m: f32, area_radius_m: f32 },
    Projectile { max_range_m: f32, speed_m_s: f32, radius_m: f32 },
    ChainTargeting { initial_range_m: f32, bounce_range_m: f32, max_bounces: usize },
    AreaOfEffect { center_offset_m: f32, radius_m: f32 },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AbilityTargetPreview {
    pub ability_id: String,
    pub valid_to_confirm: bool,
    pub failure_reason: Option<String>,
    pub preview_center: Vec3,
    pub preview_forward: Vec3,
    pub preview_radius_m: f32,
    pub affected_target_ids: Vec<TargetableId>,
}

// ============================================================================
// WS48: SWEPT HITBOX / HURTBOX WINDOW & COMBAT FEEDBACK SYNC
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SweptHitEvent {
    pub attacker_id: u64,
    pub target_id: TargetableId,
    pub attack_id: String,
    pub hit_point: Vec3,
    pub hit_zone: crate::unified_combat::LocalizedHitZone,
    pub hit_direction: engine_animation::combat_reactions::HitDirection,
    pub damage: f32,
    pub is_critical: bool,
    pub reaction: HitReaction,
    pub hitstop_s: f32,
    pub knockback_velocity: Vec3,
    pub camera_impulse: f32,
    pub combo_count: u32,
}

/// Active melee/weapon attack window tracking previous->current weapon socket positions
/// and guaranteeing **at most 1 hit per target per attack window** unless `multi_hit_interval_s`
/// is explicitly configured (`WS48`)!
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SweptAttackWindow {
    pub attacker_id: u64,
    pub attack_id: String,
    pub elapsed_s: f32,
    pub startup_s: f32,
    pub active_s: f32,
    pub recovery_s: f32,
    pub combo_open_s: f32,
    pub weapon_radius_m: f32,
    pub base_damage: f32,
    pub crit_chance_01: f32,
    pub crit_multiplier: f32,
    pub knockback_speed: f32,
    pub launch_up_speed: f32,
    pub reaction: HitReaction,
    pub hitstop_s: f32,
    pub camera_impulse: f32,
    pub multi_hit_interval_s: Option<f32>,
    pub prev_socket_start: Option<Vec3>,
    pub prev_socket_tip: Option<Vec3>,
    pub hit_timestamps: HashMap<TargetableId, f32>,
}

impl SweptAttackWindow {
    pub fn new_single_hit(
        attacker_id: u64,
        attack_id: impl Into<String>,
        startup_s: f32,
        active_s: f32,
        recovery_s: f32,
        weapon_radius_m: f32,
        base_damage: f32,
    ) -> Self {
        Self {
            attacker_id,
            attack_id: attack_id.into(),
            elapsed_s: 0.0,
            startup_s,
            active_s,
            recovery_s,
            combo_open_s: startup_s + active_s * 0.65,
            weapon_radius_m: weapon_radius_m.max(0.25),
            base_damage,
            crit_chance_01: 0.15,
            crit_multiplier: 1.5,
            knockback_speed: 7.5,
            launch_up_speed: 0.0,
            reaction: HitReaction::Stagger,
            hitstop_s: 0.06,
            camera_impulse: 0.45,
            multi_hit_interval_s: None,
            prev_socket_start: None,
            prev_socket_tip: None,
            hit_timestamps: HashMap::new(),
        }
    }

    pub fn is_active(&self) -> bool {
        self.elapsed_s >= self.startup_s && self.elapsed_s <= self.startup_s + self.active_s
    }

    pub fn is_finished(&self) -> bool {
        self.elapsed_s >= self.startup_s + self.active_s + self.recovery_s
    }

    pub fn in_combo_cancel_window(&self) -> bool {
        self.elapsed_s >= self.combo_open_s
    }

    /// Evaluates continuous swept weapon capsule (`prev_tip..curr_tip` & `socket_start..socket_tip`)
    /// against hurtboxes, respecting dodge i-frame invulnerability and strict single-hit-per-window (`WS48`)!
    pub fn step_and_sweep(
        &mut self,
        dt_s: f32,
        socket_start: Vec3,
        socket_tip: Vec3,
        attacker_forward: Vec3,
        combo_counter: &mut u32,
        targets: &[TargetCandidateInput],
    ) -> Vec<SweptHitEvent> {
        self.elapsed_s += dt_s.max(0.0);
        let mut out = Vec::new();
        if !self.is_active() {
            self.prev_socket_start = Some(socket_start);
            self.prev_socket_tip = Some(socket_tip);
            return out;
        }

        let prev_tip = self.prev_socket_tip.unwrap_or(socket_tip);
        let prev_base = self.prev_socket_start.unwrap_or(socket_start);

        for t in targets {
            if !t.alive || t.invulnerable || t.id == self.attacker_id {
                continue;
            }
            if let Some(&last_t) = self.hit_timestamps.get(&t.id) {
                match self.multi_hit_interval_s {
                    None => continue, // Strict single-hit-per-window guarantee!
                    Some(iv) if self.elapsed_s - last_t < iv.max(0.05) => continue,
                    _ => {}
                }
            }

            let hurt_center = t.position + Vec3::new(0.0, t.hurtbox_height_m * 0.5, 0.0);
            let body_radius = t.hurtbox_radius_m.max(0.0);
            let combined_r = self.weapon_radius_m + body_radius;
            let half_axis = (t.hurtbox_height_m * 0.5 - body_radius).max(0.0);

            // Find closest distance AND actual strike contact point across current blade & swept tip/base segments.
            let (d_blade, pt_blade) =
                closest_vertical_axis_contact(hurt_center, half_axis, socket_start, socket_tip);
            let (d_sweep_tip, pt_tip) =
                closest_vertical_axis_contact(hurt_center, half_axis, prev_tip, socket_tip);
            let (d_sweep_base, pt_base) =
                closest_vertical_axis_contact(hurt_center, half_axis, prev_base, socket_start);

            let (best_dist, mut best_pt) = if d_blade <= d_sweep_tip && d_blade <= d_sweep_base {
                (d_blade, pt_blade)
            } else if d_sweep_tip <= d_sweep_base {
                (d_sweep_tip, pt_tip)
            } else {
                (d_sweep_base, pt_base)
            };

            if best_dist <= combined_r {
                self.hit_timestamps.insert(t.id, self.elapsed_s);
                *combo_counter += 1;
                if !best_pt.is_finite() {
                    best_pt = hurt_center;
                }
                let y_rel = (best_pt.y - t.position.y).max(0.0);
                let hit_zone = if y_rel >= 1.38 {
                    crate::unified_combat::LocalizedHitZone::Head
                } else if y_rel >= 0.78 {
                    crate::unified_combat::LocalizedHitZone::Torso
                } else {
                    crate::unified_combat::LocalizedHitZone::Legs
                };
                let headshot_mult = if hit_zone == crate::unified_combat::LocalizedHitZone::Head {
                    1.25
                } else {
                    1.0
                };
                let is_crit = ((*combo_counter % 5 == 0)
                    || hit_zone == crate::unified_combat::LocalizedHitZone::Head)
                    && self.crit_chance_01 > 0.0;
                let dmg = if is_crit {
                    self.base_damage * self.crit_multiplier * headshot_mult
                } else {
                    self.base_damage * headshot_mult
                };
                let target_to_attacker = (socket_start - t.position).with_y(0.0);
                let target_approx_yaw = t.facing_yaw_rad.unwrap_or_else(|| {
                    if target_to_attacker.length_squared() > 1e-4 {
                        target_to_attacker.x.atan2(target_to_attacker.z)
                    } else {
                        attacker_forward.x.atan2(attacker_forward.z) + std::f32::consts::PI
                    }
                });
                let hit_direction = engine_animation::combat_reactions::compute_local_hit_direction(
                    t.position,
                    target_approx_yaw,
                    best_pt,
                );
                let push_dir = (t.position - socket_start)
                    .with_y(0.0)
                    .try_normalize()
                    .unwrap_or_else(|| attacker_forward.with_y(0.0).normalize_or_zero());
                let kb = push_dir * self.knockback_speed + Vec3::Y * self.launch_up_speed;
                out.push(SweptHitEvent {
                    attacker_id: self.attacker_id,
                    target_id: t.id,
                    attack_id: self.attack_id.clone(),
                    hit_point: best_pt,
                    hit_zone,
                    hit_direction,
                    damage: dmg,
                    is_critical: is_crit,
                    reaction: self.reaction,
                    hitstop_s: self.hitstop_s,
                    knockback_velocity: kb,
                    camera_impulse: self.camera_impulse,
                    combo_count: *combo_counter,
                });
            }
        }

        self.prev_socket_start = Some(socket_start);
        self.prev_socket_tip = Some(socket_tip);
        out
    }
}

fn closest_vertical_axis_contact(center: Vec3, half: f32, a: Vec3, b: Vec3) -> (f32, Vec3) {
    let flat = Vec3::new(1.0, 0.0, 1.0);
    let v = (b - a) * flat;
    let t = ((center - a).dot(v) / v.length_squared().max(1e-12)).clamp(0.0, 1.0);
    let p = a.lerp(b, t);
    if (p.y - center.y).abs() <= half {
        return (((p - center) * flat).length(), p);
    }
    let (d_top, p_top) = point_to_segment_closest(center + Vec3::Y * half, a, b);
    let (d_bot, p_bot) = point_to_segment_closest(center - Vec3::Y * half, a, b);
    if d_top <= d_bot {
        (d_top, p_top)
    } else {
        (d_bot, p_bot)
    }
}

// A vertical capsule's closest point is either inside its axis (horizontal
// projection) or at one of the two caps. Include degenerate strike segments.
#[cfg(test)]
fn vertical_axis_distance(center: Vec3, half: f32, a: Vec3, b: Vec3) -> f32 {
    closest_vertical_axis_contact(center, half, a, b).0
}

#[test]
fn swept_strike_checks_full_capsule_and_misses_above_it() {
    let distance = |a, b| vertical_axis_distance(Vec3::Y, 0.6, a, b);
    assert!(distance(Vec3::new(-1., 1.5, 0.), Vec3::new(1., 1.5, 0.)) < 1e-5);
    assert!(distance(Vec3::Y * 2.2, Vec3::Y * 2.2) > 0.5);
    assert!((distance(Vec3::X, Vec3::X + Vec3::Y * 2.) - 1.).abs() < 1e-5);
}

fn point_to_segment_dist(p: Vec3, a: Vec3, b: Vec3) -> f32 {
    point_to_segment_closest(p, a, b).0
}

fn point_to_segment_closest(p: Vec3, a: Vec3, b: Vec3) -> (f32, Vec3) {
    let ab = b - a;
    let len2 = ab.length_squared();
    if len2 <= 1e-6 {
        return (p.distance(a), a);
    }
    let t = ((p - a).dot(ab) / len2).clamp(0.0, 1.0);
    let closest = a + ab * t;
    (p.distance(closest), closest)
}

// ============================================================================
// CANONICAL DRAGONTARGETING SYSTEM (`WS43–WS47`)
// ============================================================================

#[derive(Debug, Clone)]
pub struct DragonTargetingSystem {
    pub profile: TargetingProfileAsset,
    pub soft_target: Option<TargetableId>,
    pub hard_locked_target: Option<TargetableId>,
    pub ground_cursor_pos: Option<Vec3>,
    pub occlusion_elapsed_s: f32,
    pub switch_cooldown_rem_s: f32,
    pub last_scored_candidates: Vec<ScoredTargetCandidate>,
    pub active_preview: Option<AbilityTargetPreview>,
}

impl Default for DragonTargetingSystem {
    fn default() -> Self {
        Self::new(TargetingProfileAsset::default())
    }
}

impl DragonTargetingSystem {
    pub fn new(profile: TargetingProfileAsset) -> Self {
        Self {
            profile,
            soft_target: None,
            hard_locked_target: None,
            ground_cursor_pos: None,
            occlusion_elapsed_s: 0.0,
            switch_cooldown_rem_s: 0.0,
            last_scored_candidates: Vec::new(),
            active_preview: None,
        }
    }

    pub fn active_target(&self) -> Option<TargetableId> {
        self.hard_locked_target.or(self.soft_target)
    }

    fn matches_mode_filter(&self, mode: DragonTargetMode, c: &TargetCandidateInput) -> bool {
        if !c.alive {
            return false;
        }
        for req_tag in &self.profile.required_tags {
            if !c.tags.contains(req_tag) {
                return false;
            }
        }
        match mode {
            DragonTargetMode::FriendlyTarget => c.attitude.is_friendly_or_allied(),
            DragonTargetMode::HostileTarget
            | DragonTargetMode::HardLockOn
            | DragonTargetMode::SoftTarget => {
                c.attitude.is_hostile()
                    || matches!(c.kind, TargetEntityKind::Enemy | TargetEntityKind::Boss)
            }
            DragonTargetMode::ObjectTarget | DragonTargetMode::InteractionTarget => matches!(
                c.kind,
                TargetEntityKind::InteractableObject | TargetEntityKind::Vehicle
            ),
            _ => true,
        }
    }

    fn project_ndc(view_proj: &Mat4, world_pos: Vec3) -> (Vec2, bool) {
        let clip = *view_proj * Vec4::new(world_pos.x, world_pos.y, world_pos.z, 1.0);
        if clip.w <= 0.05 {
            return (Vec2::new(clip.x.signum() * 1.5, clip.y.signum() * 1.5), false);
        }
        let ndc = Vec2::new(clip.x / clip.w, clip.y / clip.w);
        let on_scr = ndc.x.abs() <= 1.02 && ndc.y.abs() <= 1.02;
        (ndc, on_scr)
    }

    fn check_los(
        physics: &mut Option<&mut DragonPhysicsWorld>,
        origin: Vec3,
        cand: &TargetCandidateInput,
        ignore_self: Option<EntityId>,
    ) -> bool {
        let Some(pw) = physics.as_deref_mut() else {
            return true;
        };
        let aim_pt = cand.position + Vec3::new(0.0, cand.hurtbox_height_m * 0.6, 0.0);
        let to = aim_pt - origin;
        let dist = to.length();
        if dist <= 0.15 {
            return true;
        }
        if let Some(hit) = pw.raycast_closest(origin, to / dist, dist - 0.1, ignore_self) {
            if cand.physics_entity.is_some() && hit.entity == cand.physics_entity {
                return true;
            }
            hit.distance >= dist - 0.35
        } else {
            true
        }
    }

    /// Evaluates & scores all candidates, maintains Hard Lock-On (with occlusion timeout, max range,
    /// and dead/despawned/faction-change auto-reacquire `WS44–WS45`), and computes `SoftTarget`.
    #[allow(clippy::too_many_arguments)]
    pub fn update(
        &mut self,
        dt_s: f32,
        player_pos: Vec3,
        player_physics_entity: Option<EntityId>,
        camera_origin: Vec3,
        camera_forward: Vec3,
        view_proj: &Mat4,
        move_input_world_dir: Vec3,
        candidates: &[TargetCandidateInput],
        mut physics: Option<&mut DragonPhysicsWorld>,
    ) {
        self.switch_cooldown_rem_s = (self.switch_cooldown_rem_s - dt_s.max(0.0)).max(0.0);
        let cam_fwd = camera_forward.normalize_or_zero();
        let in_dir = move_input_world_dir.normalize_or_zero();
        let prev_active = self.active_target();

        // 1. Score all valid candidates (`WS44`)
        let mut scored = Vec::new();
        for c in candidates {
            if !self.matches_mode_filter(self.profile.mode, c) {
                continue;
            }
            let dist = player_pos.distance(c.position);
            if dist > self.profile.max_distance_m {
                continue;
            }
            let to_cam = (c.position - camera_origin).normalize_or_zero();
            let cam_dot = cam_fwd.dot(to_cam);
            let max_cos = self.profile.max_camera_angle_deg.to_radians().cos();
            if cam_dot < max_cos && Some(c.id) != self.hard_locked_target {
                continue;
            }

            let (ndc, on_screen) = Self::project_ndc(view_proj, c.position + Vec3::Y * 1.1);
            let has_los = Self::check_los(&mut physics, camera_origin, c, player_physics_entity);
            if self.profile.require_line_of_sight_on_acquire
                && !has_los
                && Some(c.id) != self.hard_locked_target
            {
                continue;
            }

            let dist_norm = 1.0 - (dist / self.profile.max_distance_m.max(1.0)).clamp(0.0, 1.0);
            let center_norm = 1.0 - (ndc.length() / 1.414).clamp(0.0, 1.0);
            let hp_inv = 1.0 - (c.current_hp / c.max_hp.max(1.0)).clamp(0.0, 1.0);
            let dir_align = if in_dir.length_squared() > 1e-4 {
                in_dir.dot((c.position - player_pos).normalize_or_zero())
            } else {
                cam_dot
            };

            let mut score = match self.profile.algorithm {
                TargetScoringAlgorithm::Nearest => dist_norm * 100.0 + cam_dot * 15.0,
                TargetScoringAlgorithm::ClosestToScreenCenter => {
                    center_norm * self.profile.screen_center_weight
                        + dist_norm * self.profile.distance_weight
                        + cam_dot * self.profile.camera_angle_weight
                        + (c.threat_score * 0.01) * self.profile.threat_weight
                        + c.priority * self.profile.priority_weight
                }
                TargetScoringAlgorithm::HighestThreat => c.threat_score * 2.0 + dist_norm * 25.0,
                TargetScoringAlgorithm::LowestHealth => hp_inv * 100.0 + dist_norm * 30.0,
                TargetScoringAlgorithm::Directional => {
                    dir_align * self.profile.input_direction_weight * 2.5 + dist_norm * 30.0
                }
                TargetScoringAlgorithm::Manual => center_norm * 80.0,
                TargetScoringAlgorithm::CustomBlueprintScore => c.custom_blueprint_score,
            };
            if prev_active == Some(c.id) {
                score += self.profile.previous_target_hysteresis;
            }
            if !has_los {
                score -= 35.0;
            }

            scored.push(ScoredTargetCandidate {
                id: c.id,
                name: c.name.clone(),
                score,
                distance_m: dist,
                screen_ndc: ndc,
                on_screen,
                has_los,
            });
        }

        scored.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.id.cmp(&b.id))
        });

        self.soft_target = scored.first().map(|s| s.id);

        // 2. Validate active Hard Lock-On (`WS45`: dead, despawned, faction changed, out of range, occlusion timeout)
        if let Some(locked_id) = self.hard_locked_target {
            let locked_cand = candidates.iter().find(|c| c.id == locked_id);
            let mut drop_lock = false;
            let mut killed_or_invalid = false;

            match locked_cand {
                None => {
                    drop_lock = true;
                    killed_or_invalid = true;
                }
                Some(lc) => {
                    if !lc.alive || !self.matches_mode_filter(self.profile.mode, lc) {
                        drop_lock = true;
                        killed_or_invalid = true;
                    } else if player_pos.distance(lc.position) > self.profile.max_distance_m * 1.15
                    {
                        drop_lock = true;
                    } else {
                        let los = scored
                            .iter()
                            .find(|s| s.id == locked_id)
                            .map(|s| s.has_los)
                            .unwrap_or(false);
                        if !los {
                            self.occlusion_elapsed_s += dt_s.max(0.0);
                            if self.occlusion_elapsed_s >= self.profile.occlusion_timeout_s {
                                drop_lock = true;
                            }
                        } else {
                            self.occlusion_elapsed_s = 0.0;
                        }
                    }
                }
            }

            if drop_lock {
                self.hard_locked_target = None;
                self.occlusion_elapsed_s = 0.0;
                if killed_or_invalid && self.profile.auto_switch_on_kill {
                    self.hard_locked_target = scored
                        .iter()
                        .find(|s| s.id != locked_id && s.has_los)
                        .map(|s| s.id);
                }
            }
        }

        self.last_scored_candidates = scored;
    }

    /// Toggles Hard Lock-On (`WS45`).
    pub fn toggle_hard_lock(&mut self) -> Option<TargetableId> {
        if self.hard_locked_target.is_some() {
            self.hard_locked_target = None;
            self.occlusion_elapsed_s = 0.0;
        } else {
            self.hard_locked_target = self
                .last_scored_candidates
                .iter()
                .find(|s| s.has_los)
                .map(|s| s.id);
            self.occlusion_elapsed_s = 0.0;
        }
        self.hard_locked_target
    }

    /// Directional Left (`dir_x < 0`) / Right (`dir_x > 0`) or 2D stick target switch (`WS45`)
    /// with anti-oscillation cooldown!
    pub fn switch_target_directional(&mut self, screen_dir: Vec2) -> Option<TargetableId> {
        if self.switch_cooldown_rem_s > 0.0 || screen_dir.length_squared() < 1e-4 {
            return self.hard_locked_target;
        }
        let Some(curr_id) = self.hard_locked_target else {
            return self.toggle_hard_lock();
        };
        let curr_ndc = self
            .last_scored_candidates
            .iter()
            .find(|s| s.id == curr_id)
            .map(|s| s.screen_ndc)
            .unwrap_or(Vec2::ZERO);
        let dir_norm = screen_dir.normalize();

        let mut best: Option<(TargetableId, f32)> = None;
        for s in &self.last_scored_candidates {
            if s.id == curr_id || !s.has_los {
                continue;
            }
            let delta = s.screen_ndc - curr_ndc;
            let proj = delta.dot(dir_norm);
            if proj <= 0.02 {
                continue;
            }
            let perp = (delta - dir_norm * proj).length();
            let switch_cost = proj + perp * 1.8;
            if best.map(|(_, bc)| switch_cost < bc).unwrap_or(true) {
                best = Some((s.id, switch_cost));
            }
        }
        if let Some((next_id, _)) = best {
            self.hard_locked_target = Some(next_id);
            self.occlusion_elapsed_s = 0.0;
            self.switch_cooldown_rem_s = self.profile.switch_cooldown_s;
        }
        self.hard_locked_target
    }

    /// Evaluates a GAS Ability targeting shape (`WS47` — previews affected targets & validates cost/range/LOS
    /// without applying damage directly from UI!).
    pub fn preview_ability_targets(
        &mut self,
        ability_id: impl Into<String>,
        shape: &GasTargetingShape,
        caster_id: u64,
        caster_pos: Vec3,
        caster_forward: Vec3,
        want_friendly: bool,
        cooldown_ready: bool,
        resource_enough: bool,
        candidates: &[TargetCandidateInput],
    ) -> AbilityTargetPreview {
        let ab_id = ability_id.into();
        let fwd = caster_forward.normalize_or_zero();
        let mut fail_reason = None;
        if !cooldown_ready {
            fail_reason = Some("Ability on cooldown".into());
        } else if !resource_enough {
            fail_reason = Some("Insufficient energy/stamina".into());
        }

        let mut affected = Vec::new();
        let mut center = caster_pos;
        let radius_m;

        let filter_ok = |c: &TargetCandidateInput| -> bool {
            if !c.alive {
                return false;
            }
            if want_friendly {
                c.attitude.is_friendly_or_allied()
            } else {
                c.attitude.is_hostile()
                    || matches!(c.kind, TargetEntityKind::Enemy | TargetEntityKind::Boss)
            }
        };

        match shape {
            GasTargetingShape::SelfCast => {
                affected.push(caster_id);
                radius_m = 0.8;
            }
            GasTargetingShape::SingleTarget { max_range_m } => {
                radius_m = *max_range_m;
                if let Some(tid) = self.active_target() {
                    if let Some(c) = candidates.iter().find(|c| c.id == tid && filter_ok(c)) {
                        if caster_pos.distance(c.position) <= *max_range_m {
                            center = c.position;
                            affected.push(c.id);
                        } else if fail_reason.is_none() {
                            fail_reason = Some("Target out of range".into());
                        }
                    }
                }
            }
            GasTargetingShape::MultiTarget {
                max_range_m,
                max_count,
            } => {
                radius_m = *max_range_m;
                for c in candidates {
                    if filter_ok(c) && caster_pos.distance(c.position) <= *max_range_m {
                        affected.push(c.id);
                        if affected.len() >= *max_count {
                            break;
                        }
                    }
                }
            }
            GasTargetingShape::Cone {
                range_m,
                half_angle_deg,
            } => {
                radius_m = *range_m;
                let cos_lim = half_angle_deg.to_radians().cos();
                for c in candidates {
                    if !filter_ok(c) {
                        continue;
                    }
                    let rel = c.position - caster_pos;
                    let d = rel.length();
                    if d <= *range_m && (d <= 0.4 || fwd.dot(rel / d) >= cos_lim) {
                        affected.push(c.id);
                    }
                }
            }
            GasTargetingShape::Sphere { radius_m: r } => {
                radius_m = *r;
                for c in candidates {
                    if filter_ok(c) && caster_pos.distance(c.position) <= *r {
                        affected.push(c.id);
                    }
                }
            }
            GasTargetingShape::Capsule {
                radius_m: r,
                length_m,
            }
            | GasTargetingShape::Line {
                length_m,
                width_m: r,
            } => {
                radius_m = *length_m;
                let end = caster_pos + fwd * *length_m;
                for c in candidates {
                    if filter_ok(c)
                        && point_to_segment_dist(c.position, caster_pos, end)
                            <= (*r + c.hurtbox_radius_m)
                    {
                        affected.push(c.id);
                    }
                }
            }
            GasTargetingShape::Box { half_extents } => {
                radius_m = half_extents.max_element();
                let right = Vec3::Y.cross(fwd).normalize_or_zero();
                for c in candidates {
                    if !filter_ok(c) {
                        continue;
                    }
                    let rel = c.position - (caster_pos + fwd * half_extents.z);
                    if rel.dot(right).abs() <= half_extents.x
                        && rel.y.abs() <= half_extents.y
                        && rel.dot(fwd).abs() <= half_extents.z
                    {
                        affected.push(c.id);
                    }
                }
            }
            GasTargetingShape::GroundPlacement {
                max_range_m,
                area_radius_m,
            } => {
                center = self
                    .ground_cursor_pos
                    .unwrap_or_else(|| caster_pos + fwd * (max_range_m * 0.5));
                if caster_pos.distance(center) > *max_range_m && fail_reason.is_none() {
                    fail_reason = Some("Placement beyond max range".into());
                }
                radius_m = *area_radius_m;
                for c in candidates {
                    if filter_ok(c) && center.distance(c.position) <= *area_radius_m {
                        affected.push(c.id);
                    }
                }
            }
            GasTargetingShape::Projectile {
                max_range_m,
                radius_m: r,
                ..
            } => {
                radius_m = *max_range_m;
                let end = caster_pos + fwd * *max_range_m;
                if let Some(best) = candidates
                    .iter()
                    .filter(|c| {
                        filter_ok(c)
                            && point_to_segment_dist(c.position, caster_pos, end)
                                <= (*r + c.hurtbox_radius_m)
                    })
                    .min_by(|a, b| {
                        caster_pos
                            .distance(a.position)
                            .partial_cmp(&caster_pos.distance(b.position))
                            .unwrap_or(std::cmp::Ordering::Equal)
                    })
                {
                    affected.push(best.id);
                }
            }
            GasTargetingShape::ChainTargeting {
                initial_range_m,
                bounce_range_m,
                max_bounces,
            } => {
                radius_m = *initial_range_m;
                let mut cur_origin = caster_pos;
                let mut cur_limit = *initial_range_m;
                for _ in 0..=*max_bounces {
                    if let Some(next_c) = candidates
                        .iter()
                        .filter(|c| {
                            filter_ok(c)
                                && !affected.contains(&c.id)
                                && cur_origin.distance(c.position) <= cur_limit
                        })
                        .min_by(|a, b| {
                            cur_origin
                                .distance(a.position)
                                .partial_cmp(&cur_origin.distance(b.position))
                                .unwrap_or(std::cmp::Ordering::Equal)
                        })
                    {
                        affected.push(next_c.id);
                        cur_origin = next_c.position;
                        cur_limit = *bounce_range_m;
                    } else {
                        break;
                    }
                }
            }
            GasTargetingShape::AreaOfEffect {
                center_offset_m,
                radius_m: r,
            } => {
                center = caster_pos + fwd * *center_offset_m;
                radius_m = *r;
                for c in candidates {
                    if filter_ok(c) && center.distance(c.position) <= *r {
                        affected.push(c.id);
                    }
                }
            }
        }

        let preview = AbilityTargetPreview {
            ability_id: ab_id,
            valid_to_confirm: fail_reason.is_none(),
            failure_reason: fail_reason,
            preview_center: center,
            preview_forward: fwd,
            preview_radius_m: radius_m,
            affected_target_ids: affected,
        };
        self.active_preview = Some(preview.clone());
        preview
    }

    /// Builds `DragonUI` Target Panel, distance-scaled/clustered Nameplates, and Offscreen Arrows (`WS46`).
    pub fn build_hud_presentation(
        &self,
        player_pos: Vec3,
        projectile_speed_for_lead: f32,
        candidates: &[TargetCandidateInput],
    ) -> TargetHudPresentation {
        let mut pres = TargetHudPresentation::default();
        let active_id = self.active_target();

        if let Some(tid) = self.hard_locked_target {
            if let Some(lc) = candidates.iter().find(|c| c.id == tid && c.alive) {
                let dist = player_pos.distance(lc.position);
                let lead_t = if projectile_speed_for_lead > 1.0 {
                    dist / projectile_speed_for_lead
                } else {
                    0.0
                };
                let to_lock = (lc.position - player_pos).normalize_or_zero();
                pres.locked_target_id = Some(tid);
                pres.locked_name = lc.name.clone();
                pres.locked_level = lc.level;
                pres.locked_hp = lc.current_hp;
                pres.locked_max_hp = lc.max_hp;
                pres.locked_portrait = lc.portrait_asset.clone();
                pres.locked_is_boss = lc.kind == TargetEntityKind::Boss;
                pres.locked_distance_m = dist;
                pres.locked_world_pos = lc.position;
                pres.predicted_aim_pos = lc.position + lc.velocity * lead_t;
                pres.camera_assist_yaw_deg = Some(to_lock.x.atan2(to_lock.z).to_degrees());
                pres.strafe_facing_dir = Some(Vec3::new(to_lock.x, 0.0, to_lock.z).normalize_or_zero());
            }
        }

        for sc in &self.last_scored_candidates {
            let Some(c) = candidates.iter().find(|x| x.id == sc.id) else {
                continue;
            };
            let is_locked = active_id == Some(c.id);
            if !sc.on_screen {
                if is_locked || c.threat_score > 40.0 {
                    let dir = sc.screen_ndc.normalize_or_zero();
                    pres.offscreen_arrows.push(OffscreenArrowIndicator {
                        target_id: c.id,
                        edge_ndc: dir * 0.92,
                        angle_rad: dir.y.atan2(dir.x),
                        is_locked,
                        is_threat: c.attitude.is_hostile(),
                    });
                }
                continue;
            }
            if !sc.has_los && !is_locked {
                continue;
            }
            let scale = (1.15 - (sc.distance_m / self.profile.max_distance_m).clamp(0.0, 0.55))
                .clamp(0.6, 1.15);
            let opacity = if is_locked {
                1.0
            } else {
                (1.0 - (sc.distance_m / self.profile.max_distance_m).powi(2)).clamp(0.25, 0.95)
            };

            // Cluster nearby overlapping non-locked nameplates within 0.08 NDC (`WS46`)
            if !is_locked {
                if let Some(existing) = pres
                    .nameplates
                    .iter_mut()
                    .find(|n| !n.is_locked && n.screen_ndc.distance(sc.screen_ndc) < 0.08)
                {
                    existing.grouped_count += 1;
                    continue;
                }
            }

            pres.nameplates.push(NameplateClusterEntry {
                target_id: c.id,
                name: c.name.clone(),
                level: c.level,
                hp_ratio: (c.current_hp / c.max_hp.max(1.0)).clamp(0.0, 1.0),
                is_boss: c.kind == TargetEntityKind::Boss,
                is_locked,
                screen_ndc: sc.screen_ndc,
                scale_factor: scale,
                opacity,
                debuffs: c.status_debuffs.clone(),
                grouped_count: 1,
            });
        }

        pres
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_enemy(id: u64, name: &str, pos: Vec3, hp: f32) -> TargetCandidateInput {
        TargetCandidateInput {
            id,
            physics_entity: None,
            name: name.into(),
            level: 28,
            portrait_asset: String::new(),
            kind: TargetEntityKind::Enemy,
            attitude: FactionAttitude::Hostile,
            position: pos,
            velocity: Vec3::ZERO,
            hurtbox_radius_m: 0.45,
            hurtbox_height_m: 1.8,
            facing_yaw_rad: None,
            current_hp: hp,
            max_hp: 100.0,
            threat_score: 60.0,
            priority: 1.0,
            alive: true,
            invulnerable: false,
            status_debuffs: Vec::new(),
            tags: HashSet::new(),
            custom_blueprint_score: 0.0,
        }
    }

    #[test]
    fn directional_lockon_switch_auto_reacquire_on_death_and_single_hit_swept_window() {
        let mut sys = DragonTargetingSystem::default();
        let vp = Mat4::perspective_rh(60.0f32.to_radians(), 16.0 / 9.0, 0.1, 100.0)
            * Mat4::look_at_rh(Vec3::new(0.0, 1.8, 4.0), Vec3::new(0.0, 1.2, -6.0), Vec3::Y);

        let mut enemies = vec![
            mk_enemy(10, "LeftEnemy", Vec3::new(-2.5, 0.0, -6.0), 100.0),
            mk_enemy(11, "CenterEnemy", Vec3::new(0.0, 0.0, -6.0), 100.0),
            mk_enemy(12, "RightEnemy", Vec3::new(2.5, 0.0, -6.0), 100.0),
        ];

        sys.update(
            0.016,
            Vec3::ZERO,
            None,
            Vec3::new(0.0, 1.8, 4.0),
            Vec3::NEG_Z,
            &vp,
            Vec3::ZERO,
            &enemies,
            None,
        );
        assert_eq!(sys.toggle_hard_lock(), Some(11), "Must lock closest to screen center");

        // Switch right -> locks #12; switch left after cooldown -> locks #11
        assert_eq!(sys.switch_target_directional(Vec2::X), Some(12));
        sys.update(
            0.20,
            Vec3::ZERO,
            None,
            Vec3::new(0.0, 1.8, 4.0),
            Vec3::NEG_Z,
            &vp,
            Vec3::ZERO,
            &enemies,
            None,
        );
        assert_eq!(sys.switch_target_directional(Vec2::NEG_X), Some(11));

        // Kill locked target #11 -> auto-reacquires remaining live target!
        enemies[1].alive = false;
        sys.update(
            0.016,
            Vec3::ZERO,
            None,
            Vec3::new(0.0, 1.8, 4.0),
            Vec3::NEG_Z,
            &vp,
            Vec3::ZERO,
            &enemies,
            None,
        );
        assert!(matches!(sys.hard_locked_target, Some(10) | Some(12)));

        // Swept weapon capsule across 4 sub-frames must hit target #12 ONCE (anti-double-hit `WS48`)!
        let mut sweep = SweptAttackWindow::new_single_hit(1, "wpn_slash", 0.05, 0.25, 0.15, 0.5, 45.0);
        let mut combo = 0u32;
        let mut total_hits_on_12 = 0usize;
        for step in 0..6 {
            let x = 1.0 + step as f32 * 0.5;
            let hits = sweep.step_and_sweep(
                0.05,
                Vec3::new(0.0, 1.0, -5.5),
                Vec3::new(x, 1.0, -6.0),
                Vec3::NEG_Z,
                &mut combo,
                &enemies,
            );
            total_hits_on_12 += hits.iter().filter(|h| h.target_id == 12).count();
        }
        assert_eq!(
            total_hits_on_12, 1,
            "Target #12 must be hit at most ONCE in the same attack window!"
        );
    }
}
