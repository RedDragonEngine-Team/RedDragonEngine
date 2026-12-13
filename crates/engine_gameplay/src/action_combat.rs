//! Generic Action RPG / Beat 'em Up Combat, Targeting, Crowd AI, Cinematic Ability & HUD Systems
//! (`engine_gameplay::action_combat`).
//!
//! 100% engine-generic (ZERO game-specific characters, factions, or abilities hardcoded):
//! - Data-driven `AttackData` & `AbilityAsset` (startup/active/recovery, bone/radial hitboxes, anti-double-hit,
//!   hitstop, camera shake, knockback/launch/juggle, cancel windows, VFX & audio semantic tags)
//! - `ComboState` (linear/branching/aerial chains, style rank `D..SSS`, multiplier, decay timer)
//! - `TargetingSystem` (lock-on, manual/auto acquire, target switch, LOS, auto-reacquire on defeat)
//! - `GroupCombatDirector` (attack tokens & radial encirclement slots so enemy groups fight tactically)
//! - `CivilianCrowdSystem` (pedestrian routes, idle pauses, combat-zone panic/flee, 250+ NPC LOD tiers)
//! - `CinematicAbilityController` (camera zoom/FOV shift, time dilation, title banner, smooth return)
//! - `MinimapSnapshot` (2D vector projection of roads, buildings, player, enemies, NPCs & quest objectives)
//! - `ActionHudModel` & RPG `CharacterProgression` (XP, levels, attributes, skill points, equipment bonuses).

use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

pub type CombatantId = u64;

// ============================================================================
// 1. DATA-DRIVEN ATTACKS, HITBOXES, COMBO & STYLE RANK (§24–§29)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HitboxShape {
    BoneSphere { radius_m: i32 }, // radius in mm for Eq
    ArcSweep { range_mm: i32, half_angle_deg: i32 },
    RadialShockwave { max_radius_mm: i32 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HitReaction {
    Flinch,
    Stagger,
    Knockback,
    LaunchAir,
    Knockdown,
}

/// Anatomical Hurtbox Zone (`WS47`) for zone-aware damage scaling and directional hit reactions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AnatomicalHurtboxZone {
    Head,
    Torso,
    Pelvis,
    Arms,
    Legs,
}

impl AnatomicalHurtboxZone {
    pub fn damage_multiplier(self) -> f32 {
        match self {
            Self::Head => 1.35,
            Self::Torso => 1.0,
            Self::Pelvis => 0.95,
            Self::Arms => 0.85,
            Self::Legs => 0.90,
        }
    }

    pub fn from_relative_height(hit_y_rel: f32, char_height_m: f32) -> Self {
        let h = (hit_y_rel / char_height_m.max(0.5)).clamp(0.0, 1.2);
        if h >= 0.82 {
            Self::Head
        } else if h >= 0.56 {
            Self::Torso
        } else if h >= 0.44 {
            Self::Pelvis
        } else {
            Self::Legs
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AttackData {
    pub attack_id: String,
    pub display_name: String,
    pub animation_tag: String,
    pub startup_s: f32,
    pub active_s: f32,
    pub recovery_s: f32,
    pub base_damage: f32,
    pub stamina_cost: f32,
    pub energy_cost: f32,
    pub cooldown_s: f32,
    pub hitbox: HitboxShape,
    pub max_targets: usize,
    pub knockback_impulse: f32,
    pub launch_up_impulse: f32,
    pub reaction: HitReaction,
    pub hitstop_s: f32,
    pub camera_shake: f32,
    pub vfx_tag: Option<String>,
    pub audio_tag: Option<String>,
    pub next_combo_ids: Vec<String>,
    pub cinematic_fov_deg: Option<f32>,
    pub cinematic_time_scale: Option<f32>,
}

impl AttackData {
    pub fn total_duration_s(&self) -> f32 {
        self.startup_s + self.active_s + self.recovery_s
    }

    pub fn is_active_at(&self, elapsed_s: f32) -> bool {
        elapsed_s >= self.startup_s && elapsed_s <= (self.startup_s + self.active_s)
    }

    pub fn is_in_cancel_window(&self, elapsed_s: f32) -> bool {
        elapsed_s >= (self.startup_s + self.active_s * 0.65)
    }

    /// Continuous normalized interval `[t_prev, t_curr]` overlap test against the active hit window
    /// (FPS, playback-rate, and hitstop independent — never relies on exact frame equality).
    pub fn overlaps_active_interval(&self, prev_elapsed_s: f32, curr_elapsed_s: f32) -> bool {
        let dur = self.total_duration_s().max(1e-4);
        interval_overlaps_window(
            (prev_elapsed_s / dur).clamp(0.0, 1.0),
            (curr_elapsed_s / dur).clamp(0.0, 1.0),
            (self.startup_s / dur).clamp(0.0, 1.0),
            ((self.startup_s + self.active_s) / dur).clamp(0.0, 1.0),
        )
    }
}

/// Evaluates whether a continuous normalized time interval `[t_prev, t_curr]` overlaps `[win_start, win_end]`.
/// Handles both forward progression and wrap-around looping clips identically across any FPS or time-scale.
pub fn interval_overlaps_window(t_prev: f32, t_curr: f32, win_start: f32, win_end: f32) -> bool {
    if t_curr >= t_prev {
        t_curr >= win_start && t_prev <= win_end
    } else {
        // Loop wrap-around: [t_prev, 1.0] U [0.0, t_curr]
        (1.0 >= win_start && t_prev <= win_end) || (t_curr >= win_start && 0.0 <= win_end)
    }
}

/// Evaluates whether a single-shot normalized animation event (`attach_weapon`, `impact`, `foot_plant`)
/// was crossed during `[t_prev, t_curr]` (FPS / playback-rate / hitstop independent).
pub fn interval_crossed_point(t_prev: f32, t_curr: f32, trigger_t: f32) -> bool {
    if t_curr >= t_prev {
        t_prev < trigger_t && t_curr >= trigger_t
    } else {
        (t_prev < trigger_t && trigger_t <= 1.0) || (0.0 <= trigger_t && t_curr >= trigger_t)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum StyleRank {
    D,
    C,
    B,
    A,
    S,
    SS,
    SSS,
}

/// Multi-hit animation window (`WS47`) for clips with 2+ distinct impacts (e.g. `Jab Cross`,
/// `Uppercut Jab`, `Combo Punch`, `Jab To Elbow Punch`). Deduplicates per `(target_id, hit_index)`.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct MultiHitWindow {
    pub hit_index: u8,
    pub t_start: f32,
    pub t_end: f32,
    pub damage_scale: f32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ComboTracker {
    pub hit_count: u32,
    pub style_score: f32,
    pub decay_timer_s: f32,
    pub active_attack_id: Option<String>,
    pub active_elapsed_s: f32,
    pub buffered_attack_id: Option<String>,
    pub hit_targets_this_swing: HashSet<CombatantId>,
    #[serde(default)]
    pub hit_targets_by_index: HashSet<(CombatantId, u8)>,
}

impl ComboTracker {
    pub fn style_rank(&self) -> StyleRank {
        if self.style_score >= 600.0 {
            StyleRank::SSS
        } else if self.style_score >= 420.0 {
            StyleRank::SS
        } else if self.style_score >= 280.0 {
            StyleRank::S
        } else if self.style_score >= 170.0 {
            StyleRank::A
        } else if self.style_score >= 90.0 {
            StyleRank::B
        } else if self.style_score >= 35.0 {
            StyleRank::C
        } else {
            StyleRank::D
        }
    }

    pub fn damage_multiplier(&self) -> f32 {
        1.0 + (self.hit_count.min(30) as f32 * 0.025)
    }

    pub fn start_attack(&mut self, attack_id: impl Into<String>) {
        self.active_attack_id = Some(attack_id.into());
        self.active_elapsed_s = 0.0;
        self.hit_targets_this_swing.clear();
        self.hit_targets_by_index.clear();
    }

    /// Multi-hit deduplication guard (`WS47`): allows distinct `hit_index` impacts (e.g. Jab=0, Cross=1)
    /// during a single multi-hit clip while preventing accidental double-hits within the same hit window.
    pub fn record_multi_hit(&mut self, target_id: CombatantId, hit_index: u8, style_points: f32) -> bool {
        if !self.hit_targets_by_index.insert((target_id, hit_index)) {
            return false;
        }
        self.hit_count += 1;
        self.style_score += style_points.max(5.0);
        self.decay_timer_s = 4.0;
        true
    }

    pub fn record_hit(&mut self, target_id: CombatantId, style_points: f32) -> bool {
        // Strict anti-double-hit guard per swing (§26)
        if !self.hit_targets_this_swing.insert(target_id) {
            return false;
        }
        self.hit_count += 1;
        self.style_score += style_points.max(5.0);
        self.decay_timer_s = 4.0;
        true
    }

    pub fn tick(&mut self, dt_s: f32) {
        if self.active_attack_id.is_some() {
            self.active_elapsed_s += dt_s.max(0.0);
        }
        if self.decay_timer_s > 0.0 {
            self.decay_timer_s = (self.decay_timer_s - dt_s.max(0.0)).max(0.0);
            if self.decay_timer_s <= 0.0 {
                self.hit_count = 0;
                self.style_score = 0.0;
            }
        }
    }
}

/// Swept capsule/segment hitbox representing a bone (fist/foot) or melee weapon trajectory
/// between the previous frame `(prev_base -> prev_tip)` and current frame `(curr_base -> curr_tip)`.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct SweptSegmentHitbox {
    pub prev_base: Vec3,
    pub prev_tip: Vec3,
    pub curr_base: Vec3,
    pub curr_tip: Vec3,
    pub radius_m: f32,
}

fn point_to_segment_dist_sq(p: Vec3, a: Vec3, b: Vec3) -> f32 {
    let ab = b - a;
    let len_sq = ab.length_squared();
    if len_sq <= 1e-8 {
        return p.distance_squared(a);
    }
    let t = ((p - a).dot(ab) / len_sq).clamp(0.0, 1.0);
    p.distance_squared(a + ab * t)
}

/// Evaluates real swept bone/weapon trajectory hits against candidate target capsules
/// `(id, feet_pos, capsule_radius_m, alive)`. Eliminates whiffed hits on non-AoE attacks while
/// catching fast swings via 3-segment swept interpolation + `ComboTracker` hit deduplication.
pub fn evaluate_swept_bone_hits(
    swept: &SweptSegmentHitbox,
    attacker_forward: Vec3,
    attack: &AttackData,
    combo: &mut ComboTracker,
    candidates: &[(CombatantId, Vec3, f32, bool)],
) -> Vec<(CombatantId, f32, Vec3)> {
    let mut hits = Vec::new();
    let fwd = attacker_forward.normalize_or_zero();
    let mult = combo.damage_multiplier();
    let mid_base = swept.prev_base.lerp(swept.curr_base, 0.5);
    let mid_tip = swept.prev_tip.lerp(swept.curr_tip, 0.5);

    for &(cid, feet_pos, target_radius, alive) in candidates {
        if !alive || hits.len() >= attack.max_targets {
            continue;
        }
        // Sample 3 vertical torso/head/leg heights on the target capsule
        let hit_r = swept.radius_m.max(0.08) + target_radius.max(0.28);
        let hit_r_sq = hit_r * hit_r;
        let mut contacted = false;
        for h in [0.45_f32, 1.05_f32, 1.55_f32] {
            let p = feet_pos + Vec3::Y * h;
            let d2 = point_to_segment_dist_sq(p, swept.curr_base, swept.curr_tip)
                .min(point_to_segment_dist_sq(p, mid_base, mid_tip))
                .min(point_to_segment_dist_sq(p, swept.prev_tip, swept.curr_tip));
            if d2 <= hit_r_sq {
                contacted = true;
                break;
            }
        }
        if contacted && combo.record_hit(cid, attack.base_damage * 0.85) {
            let delta = feet_pos - swept.curr_base;
            let flat_delta = Vec3::new(delta.x, 0.0, delta.z);
            let push_dir = if flat_delta.length_squared() > 1e-4 {
                flat_delta.normalize()
            } else {
                fwd
            };
            let impulse = push_dir * attack.knockback_impulse + Vec3::Y * attack.launch_up_impulse;
            hits.push((cid, attack.base_damage * mult, impulse));
        }
    }
    hits
}

/// Evaluates swept bone/weapon hits while enforcing solid environment obstruction (`WS74`, `WS75`, `WS77`):
/// physical melee strikes (fists, kicks, guitar) NEVER deal damage through a solid wall or pillar!
/// Returns `(valid_hits, obstructed_by_environment)`.
pub fn evaluate_swept_bone_hits_with_obstruction(
    swept: &SweptSegmentHitbox,
    attacker_forward: Vec3,
    attack: &AttackData,
    combo: &mut ComboTracker,
    candidates: &[(CombatantId, Vec3, f32, bool)],
    obstacles: &[crate::collision::ObstacleBox],
) -> (Vec<(CombatantId, f32, Vec3)>, bool) {
    let env_blocked_swing =
        crate::collision::segment_obstructed_by_obstacles(swept.curr_base, swept.curr_tip, obstacles);
    let mut obstructed_any = env_blocked_swing;
    let mut filtered = Vec::with_capacity(candidates.len());
    for &(cid, feet_pos, r, alive) in candidates {
        if !alive {
            continue;
        }
        let target_torso = feet_pos + Vec3::Y * 1.1;
        if crate::collision::segment_obstructed_by_obstacles(swept.curr_base, target_torso, obstacles) {
            obstructed_any = true;
            continue;
        }
        filtered.push((cid, feet_pos, r, alive));
    }
    let hits = evaluate_swept_bone_hits(swept, attacker_forward, attack, combo, &filtered);
    (hits, obstructed_any)
}

/// Evaluates an `AttackData` hitbox against candidate enemies, respecting `max_targets`,
/// arc/radial geometry, and `ComboTracker` anti-double-hit (§26).
pub fn evaluate_attack_hits(
    attacker_pos: Vec3,
    attacker_forward: Vec3,
    attack: &AttackData,
    combo: &mut ComboTracker,
    candidates: &[(CombatantId, Vec3, bool)], // (id, pos, alive)
) -> Vec<(CombatantId, f32, Vec3)> {
    let mut hits = Vec::new();
    let fwd = attacker_forward.normalize_or_zero();
    let mult = combo.damage_multiplier();

    for &(cid, pos, alive) in candidates {
        if !alive || hits.len() >= attack.max_targets {
            continue;
        }
        let delta = pos - attacker_pos;
        let dist = delta.length();
        let in_shape = match attack.hitbox {
            HitboxShape::BoneSphere { radius_m } => dist <= (radius_m as f32 / 1000.0).max(0.5),
            HitboxShape::ArcSweep {
                range_mm,
                half_angle_deg,
            } => {
                let r = (range_mm as f32 / 1000.0).max(0.5);
                if dist > r {
                    false
                } else {
                    let dir = delta.normalize_or_zero();
                    let cos_lim = (half_angle_deg as f32).to_radians().cos();
                    fwd.dot(dir) >= cos_lim || dist < 0.75
                }
            }
            HitboxShape::RadialShockwave { max_radius_mm } => {
                dist <= (max_radius_mm as f32 / 1000.0).max(0.5)
            }
        };
        if in_shape && combo.record_hit(cid, attack.base_damage * 0.8) {
            let push_dir = if delta.length_squared() > 1e-4 {
                delta.normalize()
            } else {
                fwd
            };
            let impulse = push_dir * attack.knockback_impulse + Vec3::Y * attack.launch_up_impulse;
            hits.push((cid, attack.base_damage * mult, impulse));
        }
    }
    hits
}

// ============================================================================
// 2. TARGETING / LOCK-ON SYSTEM (§27)
// ============================================================================

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TargetingSystem {
    pub locked_target: Option<CombatantId>,
    pub max_lock_distance_m: f32,
}

impl TargetingSystem {
    pub fn new(max_lock_distance_m: f32) -> Self {
        Self {
            locked_target: None,
            max_lock_distance_m: max_lock_distance_m.max(5.0),
        }
    }

    pub fn acquire_or_switch(
        &mut self,
        origin: Vec3,
        forward: Vec3,
        enemies: &[(CombatantId, Vec3, bool, bool)], // (id, pos, alive, has_los)
        exclude_current: bool,
    ) -> Option<CombatantId> {
        let fwd = forward.normalize_or_zero();
        let mut best: Option<(CombatantId, f32)> = None;
        for &(id, pos, alive, los) in enemies {
            if !alive || !los {
                continue;
            }
            if exclude_current && self.locked_target == Some(id) {
                continue;
            }
            let to = pos - origin;
            let d = to.length();
            if d > self.max_lock_distance_m {
                continue;
            }
            let dot = fwd.dot(to.normalize_or_zero());
            let score = (1.0 - d / self.max_lock_distance_m) * 40.0 + dot * 60.0;
            if best.map(|(_, bs)| score > bs).unwrap_or(true) {
                best = Some((id, score));
            }
        }
        self.locked_target = best.map(|(id, _)| id);
        self.locked_target
    }

    /// Auto-switches target if the current locked target was defeated or moved out of range (§27).
    pub fn validate_or_reacquire(
        &mut self,
        origin: Vec3,
        forward: Vec3,
        enemies: &[(CombatantId, Vec3, bool, bool)],
    ) -> Option<CombatantId> {
        if let Some(cur) = self.locked_target {
            let still_valid = enemies.iter().any(|&(id, pos, alive, los)| {
                id == cur && alive && los && pos.distance(origin) <= self.max_lock_distance_m
            });
            if still_valid {
                return Some(cur);
            }
            return self.acquire_or_switch(origin, forward, enemies, false);
        }
        None
    }
}

// ============================================================================
// 3. GROUP COMBAT DIRECTOR (ATTACK TOKENS) & CIVILIAN CROWD (§35–§36)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroupCombatDirector {
    pub max_simultaneous_attackers: usize,
    pub active_token_holders: HashSet<CombatantId>,
}

impl GroupCombatDirector {
    pub fn new(max_simultaneous_attackers: usize) -> Self {
        Self {
            max_simultaneous_attackers: max_simultaneous_attackers.max(1),
            active_token_holders: HashSet::new(),
        }
    }

    pub fn request_attack_token(&mut self, enemy_id: CombatantId) -> bool {
        if self.active_token_holders.contains(&enemy_id) {
            return true;
        }
        if self.active_token_holders.len() < self.max_simultaneous_attackers {
            self.active_token_holders.insert(enemy_id);
            true
        } else {
            false
        }
    }

    pub fn release_attack_token(&mut self, enemy_id: CombatantId) {
        self.active_token_holders.remove(&enemy_id);
    }

    /// Computes evenly distributed encirclement slot around the player (§35).
    pub fn encirclement_slot(
        player_pos: Vec3,
        slot_idx: usize,
        total_slots: usize,
        radius_m: f32,
    ) -> Vec3 {
        let ang = (slot_idx as f32 / total_slots.max(1) as f32) * std::f32::consts::TAU;
        player_pos + Vec3::new(ang.cos() * radius_m, 0.0, ang.sin() * radius_m)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CivilianState {
    Walking,
    IdlePause,
    FleeingCombat,
    VirtualizedLod,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CivilianAgent {
    pub id: u64,
    pub position: Vec3,
    pub waypoint: Vec3,
    pub speed_m_s: f32,
    pub state: CivilianState,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CivilianCrowdSystem {
    pub agents: Vec<CivilianAgent>,
    pub full_sim_radius_m: f32,
    #[serde(default = "default_crowd_lod_hysteresis")]
    pub lod_hysteresis_m: f32,
}

fn default_crowd_lod_hysteresis() -> f32 {
    4.0
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrowdTickReport {
    pub active_sim: usize,
    pub fleeing: usize,
    pub virtualized: usize,
    pub neighbor_candidates_checked: usize,
    pub congested: usize,
    pub max_local_density: usize,
}

impl CivilianCrowdSystem {
    pub fn new(full_sim_radius_m: f32) -> Self {
        Self {
            agents: Vec::new(),
            full_sim_radius_m: full_sim_radius_m.max(15.0),
            lod_hysteresis_m: 4.0,
        }
    }

    /// Compatibility wrapper returning `(active, fleeing)`; use `tick_with_report`
    /// to inspect local query and Simulation LOD telemetry.
    pub fn tick(
        &mut self,
        dt_s: f32,
        player_pos: Vec3,
        combat_active: bool,
        combat_center: Vec3,
        flee_radius_m: f32,
    ) -> (usize, usize) {
        let report = self.tick_with_report(
            dt_s,
            player_pos,
            combat_active,
            combat_center,
            flee_radius_m,
        );
        (report.active_sim, report.fleeing)
    }

    /// Steps pedestrians using a uniform 2D spatial hash for local avoidance.
    /// Candidate work is limited to neighboring occupied cells rather than an
    /// all-pairs scan. A position snapshot makes results independent of vector order.
    pub fn tick_with_report(
        &mut self,
        dt_s: f32,
        player_pos: Vec3,
        combat_active: bool,
        combat_center: Vec3,
        flee_radius_m: f32,
    ) -> CrowdTickReport {
        let dt = dt_s.clamp(0.0, 0.1);
        let radius = self.full_sim_radius_m.max(15.0);
        let hysteresis = self.lod_hysteresis_m.max(0.0);
        let cell_size = 2.5_f32;
        let separation_radius = 1.15_f32;
        let snapshot: Vec<Vec3> = self.agents.iter().map(|a| a.position).collect();
        let mut buckets: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
        for (i, p) in snapshot.iter().enumerate() {
            let key = (
                (p.x / cell_size).floor() as i32,
                (p.z / cell_size).floor() as i32,
            );
            buckets.entry(key).or_default().push(i);
        }

        let mut report = CrowdTickReport::default();
        for i in 0..self.agents.len() {
            let pos = snapshot[i];
            let distance = pos.distance(player_pos);
            let was_virtual = self.agents[i].state == CivilianState::VirtualizedLod;
            let virtualized = if was_virtual {
                distance > (radius - hysteresis).max(0.0)
            } else {
                distance > radius + hysteresis
            };
            if virtualized {
                self.agents[i].state = CivilianState::VirtualizedLod;
                report.virtualized += 1;
                continue;
            }
            report.active_sim += 1;

            let key = (
                (pos.x / cell_size).floor() as i32,
                (pos.z / cell_size).floor() as i32,
            );
            let cells = (separation_radius / cell_size).ceil() as i32;
            let mut avoidance = Vec3::ZERO;
            let mut neighbors = 0usize;
            for cz in key.1 - cells..=key.1 + cells {
                for cx in key.0 - cells..=key.0 + cells {
                    if let Some(bucket) = buckets.get(&(cx, cz)) {
                        for &j in bucket {
                            if j == i {
                                continue;
                            }
                            report.neighbor_candidates_checked += 1;
                            let delta = (pos - snapshot[j]).with_y(0.0);
                            let dist_sq = delta.length_squared();
                            if dist_sq < separation_radius * separation_radius && dist_sq > 1e-6 {
                                let dist = dist_sq.sqrt();
                                avoidance +=
                                    delta / dist * ((separation_radius - dist) / separation_radius);
                                neighbors += 1;
                            }
                        }
                    }
                }
            }
            report.max_local_density = report.max_local_density.max(neighbors + 1);

            let mut to_wp = (self.agents[i].waypoint - pos).with_y(0.0);
            let mut fleeing = false;
            if combat_active {
                let away = (pos - combat_center).with_y(0.0);
                if away.length_squared() < flee_radius_m.max(0.0).powi(2) {
                    to_wp = away.normalize_or_zero();
                    if to_wp.length_squared() < 1e-6 {
                        to_wp = Vec3::X;
                    }
                    fleeing = true;
                }
            }
            let target_dir = to_wp.normalize_or_zero();
            let combined = (target_dir + avoidance * 1.7).normalize_or_zero();
            if combined.length_squared() > 1e-6 {
                let multiplier = if fleeing { 2.1 } else { 1.0 };
                self.agents[i].position =
                    pos + combined * self.agents[i].speed_m_s.max(0.0) * multiplier * dt;
            }
            if fleeing {
                self.agents[i].state = CivilianState::FleeingCombat;
                report.fleeing += 1;
            } else if to_wp.length() > 0.5 {
                self.agents[i].state = CivilianState::Walking;
            } else {
                self.agents[i].state = CivilianState::IdlePause;
            }
            if neighbors >= 6 {
                report.congested += 1;
            }
        }
        report
    }
}

// ============================================================================
// 4. CINEMATIC ABILITY CONTROLLER, MINIMAP, HUD & RPG PROGRESSION (§33, §42–§46)
// ============================================================================

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CinematicAbilityState {
    pub active: bool,
    pub ability_slot: usize,
    pub ability_title: String,
    pub remaining_s: f32,
    pub total_duration_s: f32,
    pub target_fov_deg: f32,
    pub time_scale: f32,
    pub hitstop_remaining_s: f32,
}

impl CinematicAbilityState {
    pub fn trigger(
        &mut self,
        title: impl Into<String>,
        duration_s: f32,
        fov_deg: f32,
        time_scale: f32,
        hitstop_s: f32,
    ) {
        self.active = true;
        self.ability_title = title.into();
        let d = duration_s.clamp(0.15, 3.0);
        self.remaining_s = d;
        self.total_duration_s = d;
        self.target_fov_deg = fov_deg.clamp(35.0, 95.0);
        self.time_scale = time_scale.clamp(0.05, 1.0);
        self.hitstop_remaining_s = hitstop_s.clamp(0.0, 0.25);
    }

    pub fn tick(&mut self, unscaled_dt_s: f32) {
        if self.hitstop_remaining_s > 0.0 {
            self.hitstop_remaining_s = (self.hitstop_remaining_s - unscaled_dt_s.max(0.0)).max(0.0);
        }
        if self.active {
            self.remaining_s = (self.remaining_s - unscaled_dt_s.max(0.0)).max(0.0);
            if self.remaining_s <= 0.0 {
                self.active = false;
                self.time_scale = 1.0;
            }
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MinimapMarker {
    pub label: String,
    pub kind: String, // "player" | "enemy" | "boss" | "npc" | "quest"
    pub rel_xz: [f32; 2],
}

/// Lightweight 2D vector Minimap snapshot — zero second 3D scene render pass (§43)!
pub fn build_minimap_snapshot(
    player_pos: Vec3,
    zoom_radius_m: f32,
    entities: &[(String, String, Vec3)],
) -> Vec<MinimapMarker> {
    let r = zoom_radius_m.max(10.0);
    let mut out = Vec::with_capacity(entities.len() + 1);
    out.push(MinimapMarker {
        label: "Player".into(),
        kind: "player".into(),
        rel_xz: [0.0, 0.0],
    });
    for (label, kind, pos) in entities {
        let dx = (pos.x - player_pos.x) / r;
        let dz = (pos.z - player_pos.z) / r;
        out.push(MinimapMarker {
            label: label.clone(),
            kind: kind.clone(),
            rel_xz: [dx.clamp(-1.0, 1.0), dz.clamp(-1.0, 1.0)],
        });
    }
    out
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CharacterProgression {
    pub level: u32,
    pub xp: u64,
    pub xp_to_next: u64,
    pub skill_points: u32,
    pub max_hp: f32,
    pub hp: f32,
    pub max_energy: f32,
    pub energy: f32,
    pub strength: f32,
    pub defense: f32,
    pub unlocked_abilities: Vec<String>,
    pub equipped_slots: HashMap<String, String>,
}

impl Default for CharacterProgression {
    fn default() -> Self {
        Self {
            level: 1,
            xp: 0,
            xp_to_next: 100,
            skill_points: 1,
            max_hp: 150.0,
            hp: 150.0,
            max_energy: 100.0,
            energy: 100.0,
            strength: 18.0,
            defense: 10.0,
            unlocked_abilities: Vec::new(),
            equipped_slots: HashMap::new(),
        }
    }
}

impl CharacterProgression {
    pub fn grant_xp(&mut self, amount: u64) -> u32 {
        self.xp += amount;
        let mut levels_gained = 0;
        while self.xp >= self.xp_to_next {
            self.xp -= self.xp_to_next;
            self.level += 1;
            self.skill_points += 1;
            self.max_hp += 20.0;
            self.hp = self.max_hp;
            self.strength += 3.0;
            self.defense += 2.0;
            self.xp_to_next = (self.xp_to_next as f32 * 1.35) as u64;
            levels_gained += 1;
        }
        levels_gained
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crowd_spatial_hash_avoidance_and_lod_hysteresis_scale_with_population() {
        let mut crowd = CivilianCrowdSystem::new(30.0);
        for i in 0..1000_u64 {
            let x = (i % 40) as f32 * 1.5;
            let z = (i / 40) as f32 * 1.5;
            crowd.agents.push(CivilianAgent {
                id: i,
                position: Vec3::new(x, 0.0, z),
                waypoint: Vec3::new(x + 10.0, 0.0, z),
                speed_m_s: 1.2,
                state: CivilianState::Walking,
            });
        }
        let report = crowd.tick_with_report(1.0 / 30.0, Vec3::ZERO, false, Vec3::ZERO, 12.0);
        assert!(report.active_sim < 1000);
        assert!(report.virtualized > 0);
        assert!(
            report.neighbor_candidates_checked < 1000 * 1000 / 5,
            "uniform spatial hash should avoid all-pairs neighbor work: {}",
            report.neighbor_candidates_checked
        );

        // A virtual pedestrian does not wake until it crosses the inner hysteresis band.
        let virtual_id = crowd
            .agents
            .iter()
            .find(|a| a.state == CivilianState::VirtualizedLod)
            .unwrap()
            .id;
        let agent = crowd
            .agents
            .iter_mut()
            .find(|a| a.id == virtual_id)
            .unwrap();
        agent.position = Vec3::new(33.0, 0.0, 0.0); // between r-hysteresis and r+hysteresis
        let still_virtual = crowd.tick_with_report(1.0 / 30.0, Vec3::ZERO, false, Vec3::ZERO, 12.0);
        assert!(
            crowd
                .agents
                .iter()
                .find(|a| a.id == virtual_id)
                .unwrap()
                .state
                == CivilianState::VirtualizedLod
        );
        assert!(still_virtual.virtualized > 0);
        let agent = crowd
            .agents
            .iter_mut()
            .find(|a| a.id == virtual_id)
            .unwrap();
        agent.position = Vec3::new(20.0, 0.0, 0.0);
        crowd.tick_with_report(1.0 / 30.0, Vec3::ZERO, false, Vec3::ZERO, 12.0);
        assert_ne!(
            crowd
                .agents
                .iter()
                .find(|a| a.id == virtual_id)
                .unwrap()
                .state,
            CivilianState::VirtualizedLod
        );
    }

    #[test]
    fn test_action_combat_hitbox_anti_double_hit_targeting_tokens_crowd_and_progression() {
        let shockwave = AttackData {
            attack_id: "ability.radial_wave".into(),
            display_name: "Radial Wave".into(),
            animation_tag: "anim.cast_wave".into(),
            startup_s: 0.12,
            active_s: 0.25,
            recovery_s: 0.30,
            base_damage: 45.0,
            stamina_cost: 15.0,
            energy_cost: 30.0,
            cooldown_s: 4.0,
            hitbox: HitboxShape::RadialShockwave {
                max_radius_mm: 6000,
            },
            max_targets: 6,
            knockback_impulse: 12.0,
            launch_up_impulse: 4.0,
            reaction: HitReaction::Knockback,
            hitstop_s: 0.06,
            camera_shake: 0.6,
            vfx_tag: Some("vfx.energy.wave".into()),
            audio_tag: Some("sfx.ability.wave".into()),
            next_combo_ids: vec![],
            cinematic_fov_deg: Some(58.0),
            cinematic_time_scale: Some(0.35),
        };

        let mut combo = ComboTracker::default();
        combo.start_attack(&shockwave.attack_id);
        let enemies = vec![
            (10, Vec3::new(3.0, 0.0, 0.0), true),
            (11, Vec3::new(-4.0, 0.0, 1.0), true),
            (12, Vec3::new(20.0, 0.0, 0.0), true), // out of 6m range
        ];
        let hits1 = evaluate_attack_hits(Vec3::ZERO, Vec3::X, &shockwave, &mut combo, &enemies);
        assert_eq!(hits1.len(), 2);
        // Same swing cannot double-hit already-struck targets!
        let hits2 = evaluate_attack_hits(Vec3::ZERO, Vec3::X, &shockwave, &mut combo, &enemies);
        assert!(hits2.is_empty());

        // Targeting auto-switches when locked enemy dies
        let mut tgt = TargetingSystem::new(25.0);
        let list = vec![
            (10, Vec3::new(4.0, 0.0, 0.0), true, true),
            (11, Vec3::new(7.0, 0.0, 1.0), true, true),
        ];
        assert_eq!(
            tgt.acquire_or_switch(Vec3::ZERO, Vec3::X, &list, false),
            Some(10)
        );
        let list_after_ko = vec![
            (10, Vec3::new(4.0, 0.0, 0.0), false, true),
            (11, Vec3::new(7.0, 0.0, 1.0), true, true),
        ];
        assert_eq!(
            tgt.validate_or_reacquire(Vec3::ZERO, Vec3::X, &list_after_ko),
            Some(11)
        );

        // Attack Token Director limits simultaneous attackers to 2
        let mut dir = GroupCombatDirector::new(2);
        assert!(dir.request_attack_token(10));
        assert!(dir.request_attack_token(11));
        assert!(!dir.request_attack_token(12));
        dir.release_attack_token(10);
        assert!(dir.request_attack_token(12));

        // 250-NPC Crowd Stress & Combat Panic/Flee + LOD virtualization (§59)
        let mut crowd = CivilianCrowdSystem::new(45.0);
        for i in 0..250u64 {
            let dist = (i as f32) * 0.6;
            crowd.agents.push(CivilianAgent {
                id: 1000 + i,
                position: Vec3::new(dist, 0.0, 0.0),
                waypoint: Vec3::new(dist + 10.0, 0.0, 0.0),
                speed_m_s: 1.4,
                state: CivilianState::Walking,
            });
        }
        let (active_sim, fleeing) = crowd.tick(0.016, Vec3::ZERO, true, Vec3::ZERO, 15.0);
        assert!(active_sim < 100 && fleeing > 10);

        // Cinematic Ability & RPG Progression
        let mut cin = CinematicAbilityState::default();
        cin.trigger("Ultimate", 0.8, 52.0, 0.25, 0.08);
        assert!(cin.active && cin.time_scale < 0.5);
        cin.tick(1.0);
        assert!(!cin.active && (cin.time_scale - 1.0).abs() < 1e-4);

        let mut prog = CharacterProgression::default();
        assert_eq!(prog.grant_xp(250), 2);
        assert_eq!(prog.level, 3);

        // Vector Minimap
        let mm = build_minimap_snapshot(
            Vec3::ZERO,
            50.0,
            &[("Boss".into(), "boss".into(), Vec3::new(25.0, 0.0, -25.0))],
        );
        assert_eq!(mm.len(), 2);
        assert!((mm[1].rel_xz[0] - 0.5).abs() < 1e-3);
    }

    #[test]
    fn swept_bone_hitbox_catches_fast_swing_rejects_whiff_and_deduplicates() {
        let atk = AttackData {
            attack_id: "swept_slash".into(),
            display_name: "Swept Slash".into(),
            animation_tag: "GuitarLightSwing".into(),
            startup_s: 0.10,
            active_s: 0.22,
            recovery_s: 0.20,
            base_damage: 36.0,
            stamina_cost: 10.0,
            energy_cost: 0.0,
            cooldown_s: 0.0,
            hitbox: HitboxShape::ArcSweep {
                range_mm: 2300,
                half_angle_deg: 75,
            },
            max_targets: 4,
            knockback_impulse: 6.0,
            launch_up_impulse: 0.0,
            reaction: HitReaction::Stagger,
            hitstop_s: 0.05,
            camera_shake: 0.2,
            vfx_tag: None,
            audio_tag: None,
            next_combo_ids: vec![],
            cinematic_fov_deg: None,
            cinematic_time_scale: None,
        };
        let mut combo = ComboTracker::default();
        combo.start_attack("swept_slash");

        // Fast horizontal sweep from X=-1.0 to X=+1.0 at Z=1.2 passes directly through enemy 1 at (0.0, 0.0, 1.2),
        // while enemy 2 at (0.0, 0.0, 3.8) is cleanly out of contact (whiff -> 0 damage!).
        let swept = SweptSegmentHitbox {
            prev_base: Vec3::new(-0.3, 1.1, 0.4),
            prev_tip: Vec3::new(-1.0, 1.1, 1.2),
            curr_base: Vec3::new(0.3, 1.1, 0.4),
            curr_tip: Vec3::new(1.0, 1.1, 1.2),
            radius_m: 0.16,
        };
        let candidates = [
            (1u64, Vec3::new(0.0, 0.0, 1.2), 0.36, true),
            (2u64, Vec3::new(0.0, 0.0, 3.8), 0.36, true),
        ];
        let hits = evaluate_swept_bone_hits(&swept, Vec3::Z, &atk, &mut combo, &candidates);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].0, 1);

        // Second frame of same swing must deduplicate enemy 1 (zero double-hit!)
        let hits2 = evaluate_swept_bone_hits(&swept, Vec3::Z, &atk, &mut combo, &candidates);
        assert!(hits2.is_empty());

        // Continuous normalized interval event evaluation is invariant across 30/60/144 FPS & slow-mo
        for dt in [1.0_f32 / 30.0, 1.0 / 60.0, 1.0 / 144.0, 0.25 / 60.0] {
            let mut fired = 0usize;
            let mut prev = 0.0_f32;
            while prev < 1.0 {
                let curr = (prev + dt).min(1.0);
                if interval_crossed_point(prev, curr, 0.45) {
                    fired += 1;
                }
                prev = curr;
            }
            assert_eq!(fired, 1, "Single-shot event must fire exactly once at dt={dt}");
        }
        assert!(interval_overlaps_window(0.95, 0.08, 0.02, 0.12));
    }

    #[test]
    fn ws54_100_cycle_combat_stress_test_zero_whiff_zero_double_hit() {
        let atk = AttackData {
            attack_id: "stress_punch".into(),
            display_name: "Stress Punch".into(),
            animation_tag: "PunchCrossRight".into(),
            startup_s: 0.09,
            active_s: 0.16,
            recovery_s: 0.18,
            base_damage: 20.0,
            stamina_cost: 6.0,
            energy_cost: 0.0,
            cooldown_s: 0.0,
            hitbox: HitboxShape::ArcSweep { range_mm: 2000, half_angle_deg: 60 },
            max_targets: 3,
            knockback_impulse: 3.5,
            launch_up_impulse: 0.0,
            reaction: HitReaction::Flinch,
            hitstop_s: 0.03,
            camera_shake: 0.12,
            vfx_tag: None,
            audio_tag: None,
            next_combo_ids: vec![],
            cinematic_fov_deg: None,
            cinematic_time_scale: None,
        };
        let mut combo = ComboTracker::default();
        let mut dir = GroupCombatDirector::new(2);
        let mut total_hits = 0usize;
        let mut whiff_hits = 0usize;

        for cycle in 0..100u64 {
            combo.start_attack("stress_punch");
            let swept = SweptSegmentHitbox {
                prev_base: Vec3::new(-0.2, 1.1, 0.2),
                prev_tip: Vec3::new(-0.6, 1.1, 1.1),
                curr_base: Vec3::new(0.2, 1.1, 0.2),
                curr_tip: Vec3::new(0.6, 1.1, 1.1),
                radius_m: 0.15,
            };
            // 1v3 melee contact (3 targets in range) + 1 out-of-range whiff target
            let cands = [
                (1, Vec3::new(0.0, 0.0, 1.0), 0.36, true),
                (2, Vec3::new(0.3, 0.0, 1.05), 0.36, true),
                (3, Vec3::new(-0.3, 0.0, 1.05), 0.36, true),
                (4, Vec3::new(0.0, 0.0, 4.5), 0.36, true),
            ];
            let h1 = evaluate_swept_bone_hits(&swept, Vec3::Z, &atk, &mut combo, &cands);
            let h2 = evaluate_swept_bone_hits(&swept, Vec3::Z, &atk, &mut combo, &cands);
            assert_eq!(h1.len(), 3, "cycle {cycle}: must hit all 3 in-range targets");
            assert!(h2.is_empty(), "cycle {cycle}: zero double-hits on repeat active frame");
            assert!(h1.iter().all(|(id, _, _)| *id != 4), "cycle {cycle}: zero whiff damage");
            total_hits += h1.len();

            // Pure whiff swing (all targets far away)
            combo.start_attack("stress_whiff");
            let far = [(10, Vec3::new(0.0, 0.0, 5.0), 0.36, true)];
            whiff_hits += evaluate_swept_bone_hits(&swept, Vec3::Z, &atk, &mut combo, &far).len();

            // Group token rotation (max 2 simultaneous attackers)
            assert!(dir.request_attack_token(1));
            assert!(dir.request_attack_token(2));
            assert!(!dir.request_attack_token(3));
            dir.release_attack_token(1);
            dir.release_attack_token(2);
        }
        assert_eq!(total_hits, 300);
        assert_eq!(whiff_hits, 0);
        assert_eq!(AnatomicalHurtboxZone::from_relative_height(1.65, 1.80), AnatomicalHurtboxZone::Head);
        assert!((AnatomicalHurtboxZone::Head.damage_multiplier() - 1.35).abs() < 1e-5);

        // WS47 Multi-Hit Animation Events (Jab Cross = 2 distinct hits, zero double-hit per hit_index)
        let windows = [
            MultiHitWindow { hit_index: 0, t_start: 0.15, t_end: 0.35, damage_scale: 0.65 },
            MultiHitWindow { hit_index: 1, t_start: 0.50, t_end: 0.72, damage_scale: 1.00 },
        ];
        for dt in [1.0_f32 / 30.0, 1.0 / 60.0, 1.0 / 144.0] {
            combo.start_attack("jab_cross");
            let mut landed = 0usize;
            let mut prev = 0.0_f32;
            while prev < 1.0 {
                let curr = (prev + dt).min(1.0);
                for w in &windows {
                    if interval_overlaps_window(prev, curr, w.t_start, w.t_end)
                        && combo.record_multi_hit(99, w.hit_index, 12.0)
                    {
                        landed += 1;
                    }
                }
                prev = curr;
            }
            assert_eq!(landed, 2, "Jab Cross must land exactly 2 distinct hits at dt={dt}");
        }

        // WS82 Physical Interaction & Wall-Obstruction Stress Test (100 obstacle scenarios: 0 hits through walls!)
        let wall = crate::collision::ObstacleBox {
            min: Vec3::new(-2.0, 0.0, 0.55),
            max: Vec3::new(2.0, 3.0, 0.85),
        };
        let swept = SweptSegmentHitbox {
            prev_base: Vec3::new(-0.2, 1.1, 0.1),
            prev_tip: Vec3::new(-0.5, 1.1, 1.1),
            curr_base: Vec3::new(0.2, 1.1, 0.1),
            curr_tip: Vec3::new(0.5, 1.1, 1.1),
            radius_m: 0.16,
        };
        let enemy_behind_wall = [(77u64, Vec3::new(0.0, 0.0, 1.15), 0.36, true)];
        let enemy_in_front = [(78u64, Vec3::new(0.0, 0.0, 0.40), 0.36, true)];
        for _ in 0..100 {
            combo.start_attack("wall_test");
            let (hits_blocked, obs) = evaluate_swept_bone_hits_with_obstruction(
                &swept,
                Vec3::Z,
                &atk,
                &mut combo,
                &enemy_behind_wall,
                &[wall],
            );
            assert!(obs, "Wall must obstruct melee swing");
            assert!(hits_blocked.is_empty(), "Zero melee damage allowed through solid wall!");

            combo.start_attack("front_test");
            let (hits_clear, _) = evaluate_swept_bone_hits_with_obstruction(
                &swept,
                Vec3::Z,
                &atk,
                &mut combo,
                &enemy_in_front,
                &[wall],
            );
            assert_eq!(hits_clear.len(), 1);
        }
    }
}
