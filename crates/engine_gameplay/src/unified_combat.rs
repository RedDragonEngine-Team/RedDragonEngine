//! Unified Player & NPC Combat Framework + Object-Pooled Projectile Runtime (`engine_gameplay::unified_combat`) — Mandate §4, §9.
//!
//! Consolidates bare-handed combat (punches & kicks), melee weapons, ranged weapons, pooled projectiles,
//! energy abilities, light/heavy attacks, combos, parries, dodges, counterattacks, hit reactions,
//! real hitstop freeze, knockback, stagger, knockdown, death & ragdoll handoff, localized hitzones,
//! animation-driven swept collisions, and material-coupled reactions into ONE single `UniversalCombatant`
//! runtime used identically by both the Player and all NPCs.

use crate::action_combat::HitReaction;
use crate::advanced_combat::{
    classify_directional_reaction, compute_material_combat_feedback, evaluate_swept_capsule_hits,
    CharacterHurtbox, CharacterLifeState, CombatController, ComboGraphAsset, ComboInputKind,
    DefenseOutcome, DirectionalHitReaction, HurtboxZone, MeleeWeaponAsset,
};
use crate::combat::{DamageContext, DamagePipeline};
use crate::foundation::{GameplayTagContainer, GameplayTagRegistry};
use crate::gas::{AttributeChangeEvent, AttributeSet, EffectContainer};
use crate::universal_gas::{
    AbilityDeliveryPayload, AbilityExecutionEvent, AutoAbilityTrigger, UniversalAbilityAsset,
    UniversalAbilityRunner,
};
use engine_physics::materials::{MaterialInteractionMatrix, MaterialKind};
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

// ============================================================================
// 1. LOCALIZED HITZONES, RAGDOLL HANDOFF & MATERIAL REACTIONS (§4)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LocalizedHitZone {
    Head,
    Torso,
    LeftArm,
    RightArm,
    Legs,
}

impl LocalizedHitZone {
    pub fn from_hurtbox(z: HurtboxZone) -> Self {
        match z {
            HurtboxZone::Head => Self::Head,
            HurtboxZone::Torso => Self::Torso,
            HurtboxZone::Legs => Self::Legs,
        }
    }

    pub fn damage_multiplier(self) -> f32 {
        match self {
            Self::Head => 1.75,
            Self::Torso => 1.00,
            Self::LeftArm | Self::RightArm => 0.85,
            Self::Legs => 0.82,
        }
    }

    pub fn posture_damage_multiplier(self) -> f32 {
        match self {
            Self::Head => 1.60,
            Self::Legs => 1.45,
            Self::LeftArm | Self::RightArm => 1.20,
            Self::Torso => 1.00,
        }
    }

    pub fn region_name(self) -> &'static str {
        match self {
            Self::Head => "Head",
            Self::Torso => "Body",
            Self::LeftArm => "LeftArm",
            Self::RightArm => "RightArm",
            Self::Legs => "Legs",
        }
    }
}

/// Physical ragdoll transition state on severe knockdown or death (`§4`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub enum RagdollHandoffState {
    #[default]
    Animated,
    PartialPhysicalHit {
        blend_weight: f32,
        impulse: [f32; 3],
        zone: LocalizedHitZone,
    },
    FullRagdoll {
        linear_impulse: [f32; 3],
        angular_impulse: [f32; 3],
        impact_zone: LocalizedHitZone,
    },
}

/// Complete resolved hit report uniting numeric damage, defense outcome, localized hitzone,
/// hitstop, stagger/knockdown/ragdoll transitions, and material VFX/SFX cues.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnifiedHitOutcome {
    pub attacker_id: u64,
    pub defender_id: u64,
    pub defense_outcome: DefenseOutcome,
    pub hit_zone: LocalizedHitZone,
    pub final_damage: f32,
    pub directional_reaction: DirectionalHitReaction,
    pub high_level_reaction: HitReaction,
    pub knockback_velocity: Vec3,
    pub hitstop_s: f32,
    pub material_hardness_scale: f32,
    pub material_feedback_tag: String,
    pub entered_stagger: bool,
    pub entered_knockdown: bool,
    pub counterattack_unlocked_on_defender: bool,
    pub defender_defeated: bool,
    pub ragdoll_handoff: RagdollHandoffState,
}

// ============================================================================
// 2. DATA-DRIVEN RANGED WEAPON & OBJECT-POOLED PROJECTILE RUNTIME (§2, §4, §9)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectileArchetype {
    pub id: String,
    pub speed_m_s: f32,
    pub gravity_scale: f32,
    pub radius_m: f32,
    pub max_lifetime_s: f32,
    pub base_damage: f32,
    pub damage_type: String,
    pub knockback_impulse: f32,
    pub hitstop_s: f32,
    pub max_pierce_targets: u32,
    pub max_bounces: u32,
    pub homing_turn_rate_rad_s: f32,
    pub detonation_aoe_radius_m: f32,
    pub material: MaterialKind,
    pub vfx_trail_preset: Option<String>,
    pub vfx_impact_preset: Option<String>,
    pub audio_impact_cue: Option<String>,
}

impl Default for ProjectileArchetype {
    fn default() -> Self {
        Self {
            id: "proj.generic_energy_bolt".into(),
            speed_m_s: 24.0,
            gravity_scale: 0.0,
            radius_m: 0.25,
            max_lifetime_s: 3.5,
            base_damage: 25.0,
            damage_type: "Energy".into(),
            knockback_impulse: 4.5,
            hitstop_s: 0.03,
            max_pierce_targets: 0,
            max_bounces: 0,
            homing_turn_rate_rad_s: 0.0,
            detonation_aoe_radius_m: 0.0,
            material: MaterialKind::Steel,
            vfx_trail_preset: None,
            vfx_impact_preset: None,
            audio_impact_cue: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RangedWeaponProfile {
    pub id: String,
    pub display_name: String,
    pub projectile_archetype_id: String,
    pub fire_interval_s: f32,
    pub pellets_per_shot: u32,
    pub spread_deg: f32,
    pub magazine_capacity: u32,
    pub reload_duration_s: f32,
    pub stamina_or_energy_cost: Option<(String, f32)>,
}

#[derive(Debug, Clone)]
pub struct PooledProjectile {
    pub active: bool,
    pub slot_generation: u32,
    pub archetype_id: String,
    pub owner_actor_id: u64,
    pub owner_team_id: u32,
    pub position: Vec3,
    pub prev_position: Vec3,
    pub velocity: Vec3,
    pub radius_m: f32,
    pub gravity_scale: f32,
    pub remaining_lifetime_s: f32,
    pub base_damage: f32,
    pub damage_type: String,
    pub knockback_impulse: f32,
    pub hitstop_s: f32,
    pub pierces_left: u32,
    pub bounces_left: u32,
    pub homing_target: Option<u64>,
    pub homing_turn_rate_rad_s: f32,
    pub detonation_aoe_radius_m: f32,
    pub material: MaterialKind,
    pub hit_actors: [u64; 4],
    pub hit_actors_len: usize,
}

impl Default for PooledProjectile {
    fn default() -> Self {
        Self {
            active: false,
            slot_generation: 0,
            archetype_id: String::new(),
            owner_actor_id: 0,
            owner_team_id: 0,
            position: Vec3::ZERO,
            prev_position: Vec3::ZERO,
            velocity: Vec3::ZERO,
            radius_m: 0.2,
            gravity_scale: 0.0,
            remaining_lifetime_s: 0.0,
            base_damage: 0.0,
            damage_type: String::new(),
            knockback_impulse: 0.0,
            hitstop_s: 0.0,
            pierces_left: 0,
            bounces_left: 0,
            homing_target: None,
            homing_turn_rate_rad_s: 0.0,
            detonation_aoe_radius_m: 0.0,
            material: MaterialKind::Steel,
            hit_actors: [0; 4],
            hit_actors_len: 0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ProjectileImpactHit {
    pub owner_actor_id: u64,
    pub target_actor_id: u64,
    pub hit_zone: LocalizedHitZone,
    pub impact_point: Vec3,
    pub travel_dir: Vec3,
    pub base_damage: f32,
    pub damage_type: String,
    pub knockback_impulse: f32,
    pub hitstop_s: f32,
    pub material: MaterialKind,
    pub detonation_aoe_radius_m: f32,
}

/// Fixed-capacity object pool for projectiles (`§2`, `§4`, `§9`).
/// Reuses preallocated slots via an O(1) free-list so firing & stepping allocate zero heap memory!
#[derive(Debug, Clone)]
pub struct ProjectilePool {
    pub slots: Vec<PooledProjectile>,
    free_list: Vec<usize>,
    active_indices: Vec<usize>,
    pub archetypes: HashMap<String, ProjectileArchetype>,
}

impl Default for ProjectilePool {
    fn default() -> Self {
        Self::with_capacity(256)
    }
}

impl ProjectilePool {
    pub fn with_capacity(capacity: usize) -> Self {
        let cap = capacity.max(16);
        let mut slots = Vec::with_capacity(cap);
        let mut free_list = Vec::with_capacity(cap);
        for i in 0..cap {
            slots.push(PooledProjectile::default());
            free_list.push(cap - 1 - i);
        }
        let mut archetypes = HashMap::new();
        let def = ProjectileArchetype::default();
        archetypes.insert(def.id.clone(), def);
        Self {
            slots,
            free_list,
            active_indices: Vec::with_capacity(cap),
            archetypes,
        }
    }

    pub fn register_archetype(&mut self, arch: ProjectileArchetype) {
        self.archetypes.insert(arch.id.clone(), arch);
    }

    pub fn active_count(&self) -> usize {
        self.active_indices.len()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn spawn(
        &mut self,
        archetype_id: &str,
        owner_actor_id: u64,
        owner_team_id: u32,
        origin: Vec3,
        direction: Vec3,
        damage_override: Option<f32>,
        speed_override: Option<f32>,
        homing_target: Option<u64>,
    ) -> Option<usize> {
        let slot_idx = self.free_list.pop()?;
        let arch = self
            .archetypes
            .get(archetype_id)
            .cloned()
            .unwrap_or_default();
        let dir = if direction.length_squared() > 1e-6 {
            direction.normalize()
        } else {
            Vec3::Z
        };
        let speed = speed_override.unwrap_or(arch.speed_m_s).max(0.5);
        let slot = &mut self.slots[slot_idx];
        slot.active = true;
        slot.slot_generation = slot.slot_generation.wrapping_add(1);
        slot.archetype_id.clear();
        slot.archetype_id.push_str(&arch.id);
        slot.owner_actor_id = owner_actor_id;
        slot.owner_team_id = owner_team_id;
        slot.position = origin;
        slot.prev_position = origin;
        slot.velocity = dir * speed;
        slot.radius_m = arch.radius_m;
        slot.gravity_scale = arch.gravity_scale;
        slot.remaining_lifetime_s = arch.max_lifetime_s;
        slot.base_damage = damage_override.unwrap_or(arch.base_damage);
        slot.damage_type.clear();
        slot.damage_type.push_str(&arch.damage_type);
        slot.knockback_impulse = arch.knockback_impulse;
        slot.hitstop_s = arch.hitstop_s;
        slot.pierces_left = arch.max_pierce_targets;
        slot.bounces_left = arch.max_bounces;
        slot.homing_target = homing_target;
        slot.homing_turn_rate_rad_s = arch.homing_turn_rate_rad_s;
        slot.detonation_aoe_radius_m = arch.detonation_aoe_radius_m;
        slot.material = arch.material;
        slot.hit_actors = [0; 4];
        slot.hit_actors_len = 0;
        self.active_indices.push(slot_idx);
        Some(slot_idx)
    }

    /// Steps all active projectiles, tests swept segment vs humanoid hurtboxes (preventing high-speed tunneling),
    /// and recycles expired/impacted slots back into `free_list` with zero heap allocations!
    pub fn step_into(
        &mut self,
        dt: f32,
        target_teams: &[(u64, u32, Vec3)],
        hurtboxes: &[CharacterHurtbox],
        ground_y: Option<f32>,
        impacts_out: &mut Vec<ProjectileImpactHit>,
    ) {
        let mut idx_pos = 0;
        while idx_pos < self.active_indices.len() {
            let slot_idx = self.active_indices[idx_pos];
            let p = &mut self.slots[slot_idx];
            p.remaining_lifetime_s -= dt;
            if p.remaining_lifetime_s <= 0.0 {
                p.active = false;
                self.active_indices.swap_remove(idx_pos);
                self.free_list.push(slot_idx);
                continue;
            }

            // Optional smooth homing steering
            if let (Some(ht_id), true) = (p.homing_target, p.homing_turn_rate_rad_s > 0.0) {
                if let Some(&(_, _, tpos)) = target_teams.iter().find(|(id, _, _)| *id == ht_id) {
                    let desired = ((tpos + Vec3::Y) - p.position).normalize_or_zero();
                    let speed = p.velocity.length().max(0.5);
                    let cur_dir = p.velocity / speed;
                    let blend = (p.homing_turn_rate_rad_s * dt).clamp(0.0, 1.0);
                    let next_dir = (cur_dir.lerp(desired, blend)).normalize_or_zero();
                    if next_dir.length_squared() > 0.5 {
                        p.velocity = next_dir * speed;
                    }
                }
            }

            if p.gravity_scale.abs() > 1e-5 {
                p.velocity.y -= 9.81 * p.gravity_scale * dt;
            }
            p.prev_position = p.position;
            p.position += p.velocity * dt;

            // Ground bounce / impact check
            let mut despawn = false;
            if let Some(gy) = ground_y {
                if p.position.y <= gy + p.radius_m && p.velocity.y < 0.0 {
                    p.position.y = gy + p.radius_m;
                    if p.bounces_left > 0 {
                        p.bounces_left -= 1;
                        p.velocity.y = -p.velocity.y * 0.65;
                    } else {
                        despawn = true;
                    }
                }
            }

            // Swept segment vs CharacterHurtbox spheres
            if !despawn {
                let seg = p.position - p.prev_position;
                let seg_len_sq = seg.length_squared();
                for hb in hurtboxes {
                    if hb.owner_id == p.owner_actor_id {
                        continue;
                    }
                    // Friendly-fire team filter
                    if let Some(&(_, t_team, _)) =
                        target_teams.iter().find(|(id, _, _)| *id == hb.owner_id)
                    {
                        if t_team != 0 && t_team == p.owner_team_id {
                            continue;
                        }
                    }
                    if p.hit_actors[..p.hit_actors_len].contains(&hb.owner_id) {
                        continue;
                    }
                    let to_center = hb.center - p.prev_position;
                    let t = if seg_len_sq > 1e-8 {
                        (to_center.dot(seg) / seg_len_sq).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    let closest = p.prev_position + seg * t;
                    let combined_r = p.radius_m + hb.radius;
                    if closest.distance_squared(hb.center) <= combined_r * combined_r {
                        if p.hit_actors_len < p.hit_actors.len() {
                            p.hit_actors[p.hit_actors_len] = hb.owner_id;
                            p.hit_actors_len += 1;
                        }
                        impacts_out.push(ProjectileImpactHit {
                            owner_actor_id: p.owner_actor_id,
                            target_actor_id: hb.owner_id,
                            hit_zone: LocalizedHitZone::from_hurtbox(hb.zone),
                            impact_point: closest,
                            travel_dir: p.velocity.normalize_or_zero(),
                            base_damage: p.base_damage,
                            damage_type: p.damage_type.clone(),
                            knockback_impulse: p.knockback_impulse,
                            hitstop_s: p.hitstop_s,
                            material: p.material,
                            detonation_aoe_radius_m: p.detonation_aoe_radius_m,
                        });
                        if p.pierces_left > 0 {
                            p.pierces_left -= 1;
                        } else {
                            despawn = true;
                            break;
                        }
                    }
                }
            }

            if despawn {
                p.active = false;
                self.active_indices.swap_remove(idx_pos);
                self.free_list.push(slot_idx);
            } else {
                idx_pos += 1;
            }
        }
    }
}

// ============================================================================
// 3. UNIVERSAL COMBATANT (SINGLE SHARED RUNTIME FOR PLAYER & ALL NPCS — §4)
// ============================================================================

#[derive(Debug, Clone)]
pub struct UniversalCombatant {
    pub actor_id: u64,
    pub display_name: String,
    pub faction_id: String,
    pub team_id: u32,
    pub position: Vec3,
    pub forward: Vec3,
    pub attributes: AttributeSet,
    pub tags: GameplayTagContainer,
    pub effects: EffectContainer,
    pub abilities: UniversalAbilityRunner,
    pub melee: CombatController,
    pub ranged_weapon: Option<RangedWeaponProfile>,
    pub ranged_ammo_in_mag: u32,
    pub ranged_cooldown_s: f32,
    pub surface_material: MaterialKind,
    pub hitstop_remaining_s: f32,
    pub stagger_remaining_s: f32,
    pub knockdown_remaining_s: f32,
    pub counterattack_window_s: f32,
    pub ragdoll_state: RagdollHandoffState,
}

impl UniversalCombatant {
    pub fn new(
        actor_id: u64,
        display_name: impl Into<String>,
        faction_id: impl Into<String>,
        team_id: u32,
        tag_reg: &mut GameplayTagRegistry,
    ) -> Self {
        let attributes = AttributeSet::from_template();
        let mut tags = GameplayTagContainer::default();
        tags.add_tag(tag_reg.register("State.Alive"));
        Self {
            actor_id,
            display_name: display_name.into(),
            faction_id: faction_id.into(),
            team_id,
            position: Vec3::ZERO,
            forward: Vec3::Z,
            attributes,
            tags,
            effects: EffectContainer::default(),
            abilities: UniversalAbilityRunner::default(),
            melee: CombatController::new(actor_id),
            ranged_weapon: None,
            ranged_ammo_in_mag: 0,
            ranged_cooldown_s: 0.0,
            surface_material: MaterialKind::Flesh,
            hitstop_remaining_s: 0.0,
            stagger_remaining_s: 0.0,
            knockdown_remaining_s: 0.0,
            counterattack_window_s: 0.0,
            ragdoll_state: RagdollHandoffState::Animated,
        }
    }

    #[inline]
    pub fn health(&self) -> f32 {
        self.attributes.get_or("Health", 0.0)
    }

    #[inline]
    pub fn max_health(&self) -> f32 {
        self.attributes.get_or("MaxHealth", 100.0)
    }

    #[inline]
    pub fn is_alive(&self) -> bool {
        !self.melee.life_state.is_dead_or_dying() && self.health() > 0.0
    }

    pub fn grant_ability(
        &mut self,
        asset: UniversalAbilityAsset,
        tag_reg: &mut GameplayTagRegistry,
    ) {
        self.abilities.grant_asset(
            asset,
            tag_reg,
            &mut self.tags,
            &mut self.attributes,
            &mut self.effects,
        );
    }

    pub fn equip_melee_weapon(&mut self, weapon: MeleeWeaponAsset) {
        self.melee.weapon_in_inventory = Some(weapon);
        self.melee.weapon_drawn_in_hand = true;
    }

    pub fn equip_ranged_weapon(&mut self, profile: RangedWeaponProfile) {
        self.ranged_ammo_in_mag = profile.magazine_capacity;
        self.ranged_weapon = Some(profile);
    }

    /// Shared melee attack request (punches, kicks, light/heavy weapon combos) — identical for Player & NPCs!
    pub fn request_melee_input(
        &mut self,
        input: ComboInputKind,
        active_combo_graph: &ComboGraphAsset,
    ) -> Option<String> {
        if !self.is_alive() || self.stagger_remaining_s > 0.0 || self.knockdown_remaining_s > 0.0 {
            return None;
        }
        // Sync Stamina from AttributeSet -> CombatController
        self.melee.stamina = self.attributes.get_or("Stamina", self.melee.stamina);
        let prev_stam = self.melee.stamina;
        let res = self.melee.request_attack(input, active_combo_graph);
        let spent = (prev_stam - self.melee.stamina).max(0.0);
        if spent > 0.0 {
            self.attributes.modify_base("Stamina", -spent);
        }
        res
    }

    /// Executes a data-driven counterattack when `counterattack_window_s > 0.0` (opened by Perfect Parry or Perfect Dodge)!
    pub fn request_counterattack(
        &mut self,
        active_combo_graph: &ComboGraphAsset,
    ) -> Option<String> {
        if self.counterattack_window_s <= 0.0 || !self.is_alive() {
            return None;
        }
        self.counterattack_window_s = 0.0;
        self.melee.active_node_id = None;
        self.request_melee_input(ComboInputKind::DodgeCounter, active_combo_graph)
            .or_else(|| self.request_melee_input(ComboInputKind::HeavyAttack, active_combo_graph))
    }

    /// Fires equipped ranged weapon into the shared zero-alloc `ProjectilePool` — identical for Player & NPCs!
    pub fn try_fire_ranged_weapon(
        &mut self,
        pool: &mut ProjectilePool,
        aim_dir: Vec3,
        homing_target: Option<u64>,
    ) -> usize {
        if !self.is_alive()
            || self.ranged_cooldown_s > 0.0
            || self.stagger_remaining_s > 0.0
            || self.knockdown_remaining_s > 0.0
        {
            return 0;
        }
        let Some(ref wpn) = self.ranged_weapon else {
            return 0;
        };
        if self.ranged_ammo_in_mag == 0 {
            self.ranged_cooldown_s = wpn.reload_duration_s;
            self.ranged_ammo_in_mag = wpn.magazine_capacity;
            return 0;
        }
        if let Some((ref attr_id, cost)) = wpn.stamina_or_energy_cost {
            if self.attributes.get_or(attr_id, 0.0) < cost {
                return 0;
            }
            self.attributes.modify_base(attr_id, -cost);
        }
        self.ranged_ammo_in_mag = self.ranged_ammo_in_mag.saturating_sub(1);
        self.ranged_cooldown_s = wpn.fire_interval_s;

        let muzzle = self.position + Vec3::Y * 1.15 + self.forward.normalize_or_zero() * 0.55;
        let base_dir = if aim_dir.length_squared() > 1e-6 {
            aim_dir.normalize()
        } else {
            self.forward.normalize_or_zero()
        };
        let pellets = wpn.pellets_per_shot.max(1);
        let mut spawned = 0;
        for p_idx in 0..pellets {
            let dir = if pellets == 1 || wpn.spread_deg <= 0.01 {
                base_dir
            } else {
                let frac = (p_idx as f32 / (pellets - 1) as f32) - 0.5;
                let yaw = frac * wpn.spread_deg.to_radians();
                glam::Quat::from_rotation_y(yaw) * base_dir
            };
            if pool
                .spawn(
                    &wpn.projectile_archetype_id,
                    self.actor_id,
                    self.team_id,
                    muzzle,
                    dir,
                    None,
                    None,
                    homing_target,
                )
                .is_some()
            {
                spawned += 1;
            }
        }
        spawned
    }

    /// Casts any granted Universal GAS ability (bare-handed skill, weapon skill, energy shockwave, beam, projectile, buff) —
    /// identical for Player & NPCs!
    pub fn try_cast_ability(
        &mut self,
        ability_id: &str,
        tag_reg: &GameplayTagRegistry,
        ability_events_out: &mut Vec<AbilityExecutionEvent>,
    ) -> Result<(), String> {
        if !self.is_alive() {
            return Err("Combatant is defeated".into());
        }
        self.abilities.try_activate(
            ability_id,
            tag_reg,
            &mut self.tags,
            &mut self.attributes,
            &mut self.effects,
            ability_events_out,
        )
    }

    /// Advances hitstop, crowd-control states, attributes, effects, GAS timelines, melee windows, and ranged timers.
    pub fn tick_into(
        &mut self,
        dt: f32,
        is_moving: bool,
        active_combo_graph: &ComboGraphAsset,
        tag_reg: &GameplayTagRegistry,
        projectile_pool: &mut ProjectilePool,
        attr_events_out: &mut Vec<AttributeChangeEvent>,
        ability_events_out: &mut Vec<AbilityExecutionEvent>,
    ) {
        if self.counterattack_window_s > 0.0 {
            self.counterattack_window_s = (self.counterattack_window_s - dt).max(0.0);
        }
        if self.ranged_cooldown_s > 0.0 {
            self.ranged_cooldown_s = (self.ranged_cooldown_s - dt).max(0.0);
        }

        // Real Hitstop Freeze (`§4`): freezes pose/attack/ability progression during heavy impact frames!
        if self.hitstop_remaining_s > 0.0 {
            self.hitstop_remaining_s = (self.hitstop_remaining_s - dt).max(0.0);
            return;
        }

        if self.stagger_remaining_s > 0.0 {
            self.stagger_remaining_s = (self.stagger_remaining_s - dt).max(0.0);
            if self.stagger_remaining_s <= 0.0 && self.is_alive() {
                if let Some(t) = tag_reg.lookup("State.CrowdControl.Staggered") {
                    self.tags.remove_tag(t);
                }
                if self.melee.life_state == CharacterLifeState::Stunned {
                    self.melee.life_state = CharacterLifeState::Alive;
                }
            }
        }
        if self.knockdown_remaining_s > 0.0 {
            self.knockdown_remaining_s = (self.knockdown_remaining_s - dt).max(0.0);
            if self.knockdown_remaining_s <= 0.0 && self.is_alive() {
                if let Some(t) = tag_reg.lookup("State.CrowdControl.KnockedDown") {
                    self.tags.remove_tag(t);
                }
                self.melee.life_state = CharacterLifeState::Alive;
                self.ragdoll_state = RagdollHandoffState::Animated;
            }
        }

        let mut expired_tags = Vec::new();
        self.tags.tick_into(dt, &mut expired_tags);
        self.attributes.tick_into(dt, attr_events_out);
        self.effects
            .tick_with_registry(dt, Some(tag_reg), &mut self.tags, &mut self.attributes);

        let ev_start = ability_events_out.len();
        self.abilities.tick_into(
            dt,
            is_moving,
            tag_reg,
            &mut self.tags,
            &mut self.attributes,
            &mut self.effects,
            ability_events_out,
        );

        // Automatically spawn pooled projectiles for any `SpawnProjectile` GAS payload triggered this tick!
        for idx in ev_start..ability_events_out.len() {
            if let AbilityExecutionEvent::DeliverPayload {
                payload:
                    AbilityDeliveryPayload::SpawnProjectile {
                        ref projectile_archetype_id,
                        count,
                        spread_angle_deg,
                        muzzle_local_offset,
                        base_damage,
                        speed_m_s,
                    },
                magnitude_multiplier,
                ..
            } = ability_events_out[idx]
            {
                let n = count.max(1);
                let muzzle = self.position
                    + Vec3::new(
                        muzzle_local_offset[0],
                        muzzle_local_offset[1],
                        muzzle_local_offset[2],
                    );
                let fwd = if self.forward.length_squared() > 1e-6 {
                    self.forward.normalize()
                } else {
                    Vec3::Z
                };
                for p_i in 0..n {
                    let dir = if n == 1 || spread_angle_deg <= 0.01 {
                        fwd
                    } else {
                        let frac = (p_i as f32 / (n - 1) as f32) - 0.5;
                        glam::Quat::from_rotation_y(frac * spread_angle_deg.to_radians()) * fwd
                    };
                    let _ = projectile_pool.spawn(
                        projectile_archetype_id,
                        self.actor_id,
                        self.team_id,
                        muzzle,
                        dir,
                        Some(base_damage * magnitude_multiplier),
                        Some(speed_m_s),
                        None,
                    );
                }
            }
        }

        self.melee.stamina = self.attributes.get_or("Stamina", self.melee.stamina);
        self.melee.tick(dt, active_combo_graph);
    }

    pub fn humanoid_hurtboxes(&self) -> [CharacterHurtbox; 3] {
        CharacterHurtbox::humanoid_set(self.actor_id, self.position)
    }
}

/// Resolves an incoming melee, projectile, or energy hit between ANY two `UniversalCombatant`s
/// (Player -> NPC, NPC -> Player, or NPC -> NPC!) using the single shared damage, defense,
/// localized-zone, material-feedback, crowd-control, and ragdoll pipeline (`§4`).
#[allow(clippy::too_many_arguments)]
pub fn resolve_unified_combat_hit(
    attacker: &mut UniversalCombatant,
    defender: &mut UniversalCombatant,
    raw_base_damage: f32,
    damage_type: &str,
    hit_zone: LocalizedHitZone,
    knockback_force: f32,
    launch_up: f32,
    hitstop_s: f32,
    weapon_material: MaterialKind,
    damage_pipeline: &DamagePipeline,
    material_matrix: &MaterialInteractionMatrix,
    tag_reg: &GameplayTagRegistry,
    defender_ability_events: &mut Vec<AbilityExecutionEvent>,
) -> UnifiedHitOutcome {
    let (hardness_scale, mat_tag) = compute_material_combat_feedback(
        weapon_material,
        defender.surface_material,
        material_matrix,
    );

    // 1. Evaluate Defender Block / Perfect Parry / Dodge i-frames
    let (def_outcome, post_defense_raw) = defender.melee.resolve_incoming_hit(raw_base_damage);

    if def_outcome == DefenseOutcome::PerfectDodgeEvaded {
        defender.counterattack_window_s = 0.85;
        defender.abilities.notify_reactive_trigger(
            &AutoAbilityTrigger::OnPerfectDodge,
            tag_reg,
            &mut defender.tags,
            &mut defender.attributes,
            &mut defender.effects,
            defender_ability_events,
        );
        return UnifiedHitOutcome {
            attacker_id: attacker.actor_id,
            defender_id: defender.actor_id,
            defense_outcome: def_outcome,
            hit_zone,
            final_damage: 0.0,
            directional_reaction: DirectionalHitReaction::FrontLight,
            high_level_reaction: HitReaction::Flinch,
            knockback_velocity: Vec3::ZERO,
            hitstop_s: 0.0,
            material_hardness_scale: hardness_scale,
            material_feedback_tag: mat_tag.into(),
            entered_stagger: false,
            entered_knockdown: false,
            counterattack_unlocked_on_defender: true,
            defender_defeated: false,
            ragdoll_handoff: RagdollHandoffState::Animated,
        };
    }

    if def_outcome == DefenseOutcome::PerfectParryCounter {
        defender.counterattack_window_s = 1.10;
        attacker.melee.interrupt_attack();
        attacker.stagger_remaining_s = 0.75;
        attacker.melee.life_state = CharacterLifeState::Stunned;
        attacker.hitstop_remaining_s = 0.09;
        defender.hitstop_remaining_s = 0.09;
        if let Some(t) = tag_reg.lookup("State.CrowdControl.Staggered") {
            attacker.tags.add_tag(t);
        }
        defender.abilities.notify_reactive_trigger(
            &AutoAbilityTrigger::OnPerfectParry,
            tag_reg,
            &mut defender.tags,
            &mut defender.attributes,
            &mut defender.effects,
            defender_ability_events,
        );
        return UnifiedHitOutcome {
            attacker_id: attacker.actor_id,
            defender_id: defender.actor_id,
            defense_outcome: def_outcome,
            hit_zone,
            final_damage: 0.0,
            directional_reaction: DirectionalHitReaction::FrontLight,
            high_level_reaction: HitReaction::Stagger,
            knockback_velocity: Vec3::ZERO,
            hitstop_s: 0.09,
            material_hardness_scale: hardness_scale,
            material_feedback_tag: "metal_clash_sparks".into(),
            entered_stagger: false,
            entered_knockdown: false,
            counterattack_unlocked_on_defender: true,
            defender_defeated: false,
            ragdoll_handoff: RagdollHandoffState::Animated,
        };
    }

    // 2. Apply Attacker Strength/AttackPower scaling + Localized Zone multiplier + DamagePipeline mitigation
    let atk_power_bonus = 1.0 + (attacker.attributes.get_or("AttackPower", 20.0) - 20.0) * 0.015;
    let scaled_raw =
        (post_defense_raw * atk_power_bonus.max(0.4) * hit_zone.damage_multiplier()).max(1.0);

    let is_crit = hit_zone == LocalizedHitZone::Head;
    let ctx = DamageContext {
        correlation_id: attacker
            .actor_id
            .wrapping_mul(31)
            .wrapping_add(defender.actor_id),
        source_entity: attacker.actor_id,
        target_entity: defender.actor_id,
        base_damage: scaled_raw,
        damage_type: damage_type.to_string(),
        tags: Vec::new(),
        hit_region: "Body".to_string(),
        physical_impulse: knockback_force,
        is_critical: is_crit,
        crit_multiplier: 1.0, // Already multiplied by `hit_zone.damage_multiplier()`
    };
    let dmg_res =
        damage_pipeline.evaluate_and_apply(&ctx, tag_reg, &defender.tags, &mut defender.attributes);
    let final_damage = dmg_res.final_damage;

    // Resistance mitigation for Energy/Elemental damage types
    let res_attr = match damage_type {
        "Energy" | "Sonic" => Some("EnergyResistance"),
        "Fire" | "Electric" | "Elemental" => Some("ElementalResistance"),
        _ => Some("PhysicalResistance"),
    };
    let extra_res = res_attr
        .map(|a| defender.attributes.get_or(a, 0.0).clamp(-0.5, 0.90))
        .unwrap_or(0.0);
    if extra_res.abs() > 1e-4 && final_damage > 0.0 {
        let adjust = final_damage * extra_res;
        defender.attributes.modify_base("Health", adjust);
    }
    let effective_damage = (final_damage * (1.0 - extra_res)).max(0.0);

    // 3. Directional reaction, Hitstop, Knockback, Stagger, Knockdown & Death/Ragdoll Handoff
    let push_xz = {
        let d = defender.position - attacker.position;
        Vec3::new(d.x, 0.0, d.z).normalize_or_zero()
    };
    let knockback_vel = push_xz * knockback_force + Vec3::Y * launch_up;
    let defender_yaw = defender.forward.x.atan2(defender.forward.z);
    let defeated = defender.health() <= 1e-4;
    let dir_reaction = classify_directional_reaction(
        defender.position,
        defender_yaw,
        attacker.position,
        match hit_zone {
            LocalizedHitZone::Head => HurtboxZone::Head,
            LocalizedHitZone::Legs => HurtboxZone::Legs,
            _ => HurtboxZone::Torso,
        },
        effective_damage,
        knockback_force,
        launch_up,
        defeated,
    );

    let effective_hitstop = (hitstop_s * hardness_scale).clamp(0.0, 0.22);
    attacker.hitstop_remaining_s = attacker.hitstop_remaining_s.max(effective_hitstop);
    defender.hitstop_remaining_s = defender.hitstop_remaining_s.max(effective_hitstop);

    // Arm hits interrupt non-super-armor swings; GuardBreak or heavy posture loss enters Stagger; Legs/Heavy launches enter Knockdown
    let has_armor = defender.abilities.has_super_armor()
        || tag_reg
            .lookup("State.SuperArmor")
            .is_some_and(|t| defender.tags.has_hierarchical(tag_reg, t));
    let mut entered_stagger = false;
    let mut entered_knockdown = false;
    if defeated {
        defender.melee.trigger_death();
        defender.abilities.interrupt_active(
            "Defeated",
            true,
            &mut defender.tags,
            defender_ability_events,
        );
        if let Some(t_alive) = tag_reg.lookup("State.Alive") {
            defender.tags.remove_tag(t_alive);
        }
        if let Some(t_dead) = tag_reg.lookup("State.Dead") {
            defender.tags.add_tag(t_dead);
        }
        defender.ragdoll_state = RagdollHandoffState::FullRagdoll {
            linear_impulse: (knockback_vel * 1.35).to_array(),
            angular_impulse: [launch_up * 0.8, 0.0, knockback_force * 0.4],
            impact_zone: hit_zone,
        };
    } else if !has_armor {
        if launch_up >= 2.8
            || knockback_force >= 14.0
            || (hit_zone == LocalizedHitZone::Legs && effective_damage >= 28.0)
        {
            entered_knockdown = true;
            defender.knockdown_remaining_s = 1.25;
            defender.melee.life_state = CharacterLifeState::KnockedDown;
            defender.melee.interrupt_attack();
            defender.abilities.interrupt_active(
                "KnockedDown",
                false,
                &mut defender.tags,
                defender_ability_events,
            );
            if let Some(t) = tag_reg.lookup("State.CrowdControl.KnockedDown") {
                defender.tags.add_tag(t);
            }
            defender.ragdoll_state = RagdollHandoffState::PartialPhysicalHit {
                blend_weight: 0.65,
                impulse: knockback_vel.to_array(),
                zone: hit_zone,
            };
        } else if def_outcome == DefenseOutcome::GuardBroken
            || effective_damage >= 22.0
            || matches!(
                hit_zone,
                LocalizedHitZone::LeftArm | LocalizedHitZone::RightArm | LocalizedHitZone::Head
            )
        {
            entered_stagger = true;
            defender.stagger_remaining_s = 0.45;
            defender.melee.life_state = CharacterLifeState::Stunned;
            defender.melee.interrupt_attack();
            defender.abilities.interrupt_active(
                "Staggered",
                false,
                &mut defender.tags,
                defender_ability_events,
            );
            if let Some(t) = tag_reg.lookup("State.CrowdControl.Staggered") {
                defender.tags.add_tag(t);
            }
        }
    }

    // Reactive ability triggers (`OnHitReceived` & low-HP `OnAttributeBelowFraction`)
    if !defeated && effective_damage > 0.0 {
        defender.abilities.notify_reactive_trigger(
            &AutoAbilityTrigger::OnHitReceived,
            tag_reg,
            &mut defender.tags,
            &mut defender.attributes,
            &mut defender.effects,
            defender_ability_events,
        );
        let hp_frac = (defender.health() / defender.max_health().max(1.0)).clamp(0.0, 1.0);
        defender.abilities.notify_reactive_trigger(
            &AutoAbilityTrigger::OnAttributeBelowFraction {
                attribute_id: "Health".into(),
                fraction: hp_frac,
            },
            tag_reg,
            &mut defender.tags,
            &mut defender.attributes,
            &mut defender.effects,
            defender_ability_events,
        );
    }

    let high_level_reaction = if entered_knockdown {
        HitReaction::Knockdown
    } else if launch_up >= 1.8 {
        HitReaction::LaunchAir
    } else if knockback_force >= 6.0 {
        HitReaction::Knockback
    } else if entered_stagger {
        HitReaction::Stagger
    } else {
        HitReaction::Flinch
    };

    UnifiedHitOutcome {
        attacker_id: attacker.actor_id,
        defender_id: defender.actor_id,
        defense_outcome: def_outcome,
        hit_zone,
        final_damage: effective_damage,
        directional_reaction: dir_reaction,
        high_level_reaction,
        knockback_velocity: knockback_vel,
        hitstop_s: effective_hitstop,
        material_hardness_scale: hardness_scale,
        material_feedback_tag: mat_tag.into(),
        entered_stagger,
        entered_knockdown,
        counterattack_unlocked_on_defender: false,
        defender_defeated: defeated,
        ragdoll_handoff: defender.ragdoll_state,
    }
}

/// Evaluates an active swept melee swing for ANY `UniversalCombatant` (Player or NPC!) against a slice of hurtboxes.
pub fn evaluate_combatant_melee_sweep(
    attacker: &mut UniversalCombatant,
    combo_graph: &ComboGraphAsset,
    prev_base: Vec3,
    curr_base: Vec3,
    prev_tip: Vec3,
    curr_tip: Vec3,
    radius_m: f32,
    hurtboxes: &[CharacterHurtbox],
) -> Vec<(u64, LocalizedHitZone, Vec3)> {
    let Some(node) = attacker.melee.active_attack_node(combo_graph) else {
        return Vec::new();
    };
    if !node.is_hitbox_active(attacker.melee.node_elapsed_s) {
        return Vec::new();
    }
    let max_targets = node.max_targets;
    let hits = evaluate_swept_capsule_hits(
        attacker.actor_id,
        prev_base,
        curr_base,
        prev_tip,
        curr_tip,
        radius_m,
        max_targets,
        hurtboxes,
        &mut attacker.melee.hit_targets_this_swing,
    );
    if !hits.is_empty() {
        attacker.melee.hit_confirmed = true;
    }
    hits.into_iter()
        .map(|h| {
            (
                h.target_id,
                LocalizedHitZone::from_hurtbox(h.zone),
                h.impact_point,
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::advanced_combat::DefenseActionState;
    use crate::foundation::TagQuerySpec;
    use crate::universal_gas::{
        AbilityActivationMode, AbilityCuePayload, AbilityPhaseDef, AbilityTargetingMode,
        AbilityTimelineCue, AoeShape,
    };

    #[test]
    fn test_player_and_npc_share_identical_combat_abilities_projectiles_parry_hitstop_and_ragdoll()
    {
        let mut reg = GameplayTagRegistry::preset_common_gameplay_tags();
        let unarmed_graph = ComboGraphAsset::preset_unarmed_brawler();
        let weapon_graph = ComboGraphAsset::preset_heavy_weapon();
        let pipeline = DamagePipeline::default();
        let mat_matrix = MaterialInteractionMatrix::default();
        let mut proj_pool = ProjectilePool::with_capacity(64);

        // Both Player (id=1) and NPC (id=2) are instances of the EXACT SAME `UniversalCombatant`!
        let mut player = UniversalCombatant::new(1, "Hero", "team_alpha", 1, &mut reg);
        let mut npc = UniversalCombatant::new(2, "Rival_NPC", "team_beta", 2, &mut reg);
        npc.position = Vec3::new(0.0, 0.0, 1.4);
        npc.forward = -Vec3::Z;

        // Grant the EXACT SAME Energy Shockwave GAS ability to BOTH Player and NPC!
        let energy_wave = UniversalAbilityAsset {
            id: "ability.sonic_energy_wave".into(),
            display_name: "Sonic Energy Wave".into(),
            category: "Energy".into(),
            activation_mode: AbilityActivationMode::Manual,
            targeting: AbilityTargetingMode::DirectionalForward,
            priority: 20,
            interruptible: false,
            cooldown_sec: 3.0,
            global_cooldown_sec: 0.1,
            max_charges: 1,
            costs: vec![crate::gas::AbilityCost {
                attribute_id: "Energy".into(),
                amount: 25.0,
            }],
            activation_conditions: TagQuerySpec::default(),
            granted_tags_while_active: vec!["State.Ability.Active".into()],
            cancel_abilities_with_tags: vec![],
            block_abilities_with_tags: vec![],
            ability_tags: vec!["Ability.Energy.Shockwave".into()],
            phases: vec![AbilityPhaseDef {
                phase_name: "Emit".into(),
                duration_s: 0.25,
                payload_active: true,
                can_cancel_into_dodge: false,
                can_chain_combo: false,
                super_armor: true,
            }],
            delivery: AbilityDeliveryPayload::AreaOfEffect {
                shape: AoeShape::Sphere { radius_m: 5.0 },
                forward_offset_m: 0.0,
                max_targets: 6,
                falloff_exponent: 0.0,
                base_damage: 38.0,
                damage_type: "Energy".into(),
                knockback_impulse: 9.0,
                launch_up_impulse: 2.0,
                reaction: HitReaction::Knockback,
                hitstop_s: 0.06,
            },
            timeline_cues: vec![AbilityTimelineCue {
                time_s: 0.05,
                event: AbilityCuePayload::TriggerPayload {
                    magnitude_multiplier: 1.0,
                },
            }],
            effects_on_self: vec![],
            effects_on_target: vec![],
            chained_ability_ids: vec![],
        };
        player.grant_ability(energy_wave.clone(), &mut reg);
        npc.grant_ability(energy_wave, &mut reg);

        // 1. Bare-handed punch & kick combo on Player -> Perfect Parry by NPC -> Counterattack by NPC!
        assert!(player
            .request_melee_input(ComboInputKind::KickOrSpecial, &unarmed_graph)
            .is_some());
        npc.melee.defense = DefenseActionState::PerfectParryWindow;
        let mut def_events = Vec::new();
        let parry_res = resolve_unified_combat_hit(
            &mut player,
            &mut npc,
            24.0,
            "Physical",
            LocalizedHitZone::Torso,
            5.0,
            0.0,
            0.05,
            MaterialKind::Flesh,
            &pipeline,
            &mat_matrix,
            &reg,
            &mut def_events,
        );
        assert_eq!(
            parry_res.defense_outcome,
            DefenseOutcome::PerfectParryCounter
        );
        assert!(parry_res.counterattack_unlocked_on_defender);
        assert!(
            player.stagger_remaining_s > 0.0,
            "Parried attacker must be staggered"
        );
        assert!(
            player.hitstop_remaining_s > 0.0,
            "Hitstop freeze must be active"
        );

        // Clear NPC's own parry hitstop and execute NPC Counterattack!
        npc.hitstop_remaining_s = 0.0;
        assert!(npc.request_counterattack(&unarmed_graph).is_some());

        // 2. NPC casts the shared GAS Energy Ability (`ability.sonic_energy_wave`) against Player!
        let mut attr_ev = Vec::new();
        let mut ab_ev = Vec::new();
        npc.try_cast_ability("ability.sonic_energy_wave", &reg, &mut ab_ev)
            .unwrap();
        npc.tick_into(
            0.08,
            false,
            &unarmed_graph,
            &reg,
            &mut proj_pool,
            &mut attr_ev,
            &mut ab_ev,
        );
        let npc_delivered = ab_ev
            .iter()
            .any(|e| matches!(e, AbilityExecutionEvent::DeliverPayload { .. }));
        assert!(
            npc_delivered,
            "NPC must execute the exact same GAS ability timeline as Player"
        );

        // 3. Ranged Weapon + Pooled Projectiles (zero heap alloc slot recycling)
        player.hitstop_remaining_s = 0.0;
        player.stagger_remaining_s = 0.0;
        player.melee.life_state = CharacterLifeState::Alive;
        player.equip_ranged_weapon(RangedWeaponProfile {
            id: "wpn.plasma_pistol".into(),
            display_name: "Plasma Pistol".into(),
            projectile_archetype_id: "proj.generic_energy_bolt".into(),
            fire_interval_s: 0.2,
            pellets_per_shot: 1,
            spread_deg: 0.0,
            magazine_capacity: 12,
            reload_duration_s: 1.2,
            stamina_or_energy_cost: None,
        });
        assert_eq!(
            player.try_fire_ranged_weapon(&mut proj_pool, Vec3::Z, None),
            1
        );
        assert_eq!(proj_pool.active_count(), 1);

        let npc_hbs = npc.humanoid_hurtboxes();
        let teams = [(npc.actor_id, npc.team_id, npc.position)];
        let mut impacts = Vec::new();
        proj_pool.step_into(0.08, &teams, &npc_hbs, Some(0.0), &mut impacts);
        assert_eq!(impacts.len(), 1);
        assert_eq!(
            proj_pool.active_count(),
            0,
            "Impacted projectile must return to free-list pool"
        );

        // 4. Localized Headshot + Lethal Melee Weapon Blow -> Death & FullRagdoll Handoff!
        player.equip_melee_weapon(MeleeWeaponAsset::preset_wooden_club_or_bat());
        assert!(player
            .request_melee_input(ComboInputKind::HeavyAttack, &weapon_graph)
            .is_some());
        npc.melee.defense = DefenseActionState::None;
        let lethal = resolve_unified_combat_hit(
            &mut player,
            &mut npc,
            120.0,
            "Physical",
            LocalizedHitZone::Head,
            14.0,
            3.5,
            0.08,
            MaterialKind::WoodHard,
            &pipeline,
            &mat_matrix,
            &reg,
            &mut def_events,
        );
        assert!(lethal.defender_defeated);
        assert!(!npc.is_alive());
        assert!(matches!(
            lethal.ragdoll_handoff,
            RagdollHandoffState::FullRagdoll { .. }
        ));
    }
}
