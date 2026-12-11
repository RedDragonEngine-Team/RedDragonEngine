//! Universal Multi-Phase Gameplay Ability System (`engine_gameplay::universal_gas`) — Mandate §2.
//!
//! Provides a single, genre-agnostic, data-driven Ability definition & execution runtime shared
//! identically by Players, NPCs, Companions, Bosses, Vehicles, and Turrets:
//! - Activation modes: `Manual`, `AutomaticReactive`, `Passive`, `ContinuousToggle`, `Charged`, `Channeled`.
//! - Activation conditions (`TagQuerySpec`), multi-attribute costs, individual & global cooldowns, charges.
//! - Priority, interruptibility, tag cancellation (`cancel_abilities_with_tags`), and tag blocking.
//! - Multi-phase execution timelines (`Startup`, `Charge`, `Channel`, `Active` phases, `Recovery`),
//!   combo/chain windows, input buffering, and cross-subsystem `AbilityTimelineCue`s coordinating
//!   Animations, Physics impulses, Audio/MetaSounds, Niagara VFX, Cameras, UI, and Gameplay Effects.
//! - Delivery payloads: `SelfOnly`, `DirectTarget`, `SweptHitbox`, `AreaOfEffect` (`Sphere`, `Cone`, `Ring`,
//!   `Box`, `Beam`), and `SpawnProjectile`.

use crate::action_combat::{AttackData, HitReaction, HitboxShape};
use crate::foundation::{GameplayTagContainer, GameplayTagRegistry, TagId, TagQuery, TagQuerySpec};
use crate::gas::{
    AbilityCost, AttributeSet, EffectContainer, GameplayEffectAsset, GameplayEffectDef,
};
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Trigger event for automatic / reactive ability activation (`§2`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum AutoAbilityTrigger {
    OnTagAdded(String),
    OnAttributeBelowFraction { attribute_id: String, fraction: f32 },
    OnHitDealt,
    OnHitReceived,
    OnPerfectParry,
    OnPerfectDodge,
}

/// How an ability is activated and sustained (`§2`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub enum AbilityActivationMode {
    #[default]
    Manual,
    AutomaticReactive {
        trigger: AutoAbilityTrigger,
    },
    Passive,
    ContinuousToggle {
        drain_per_sec: Vec<AbilityCost>,
    },
    Charged {
        min_charge_s: f32,
        max_charge_s: f32,
        max_scale: f32,
        auto_release_at_max: bool,
    },
    Channeled {
        channel_duration_s: f32,
        tick_interval_s: f32,
        drain_per_tick: Vec<AbilityCost>,
        movement_interrupts: bool,
    },
}

/// Target acquisition rule (`§2`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub enum AbilityTargetingMode {
    #[default]
    DirectionalForward,
    SelfOnly,
    LockedOrNearestHostile {
        max_range_m: f32,
        cone_half_angle_deg: f32,
    },
    AimRay {
        max_range_m: f32,
    },
    GroundArea {
        max_range_m: f32,
    },
}

/// Geometric shape for Area-of-Effect (`AOE`) abilities (`§2`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum AoeShape {
    Sphere {
        radius_m: f32,
    },
    Cone {
        range_m: f32,
        half_angle_deg: f32,
    },
    Ring {
        inner_radius_m: f32,
        outer_radius_m: f32,
    },
    Box {
        half_extents: [f32; 3],
    },
    Beam {
        length_m: f32,
        radius_m: f32,
    },
}

impl AoeShape {
    /// Evaluates whether `candidate_pos` lies inside the AOE centered at `origin` oriented along `forward` (XZ normalized),
    /// returning `Some(falloff_weight_0_to_1)` on hit.
    pub fn test_hit(
        &self,
        origin: Vec3,
        forward: Vec3,
        candidate_pos: Vec3,
        falloff_exp: f32,
    ) -> Option<f32> {
        let rel = candidate_pos - origin;
        let fwd = if forward.length_squared() > 1e-6 {
            forward.normalize()
        } else {
            Vec3::Z
        };
        match *self {
            Self::Sphere { radius_m } => {
                let r = radius_m.max(0.05);
                let d = rel.length();
                if d <= r {
                    let t = (1.0 - (d / r)).clamp(0.0, 1.0);
                    Some(if falloff_exp <= 0.0 {
                        1.0
                    } else {
                        t.powf(falloff_exp).max(0.15)
                    })
                } else {
                    None
                }
            }
            Self::Cone {
                range_m,
                half_angle_deg,
            } => {
                let r = range_m.max(0.05);
                let flat = Vec3::new(rel.x, 0.0, rel.z);
                let d = flat.length();
                if d > r || rel.y.abs() > 2.6 {
                    return None;
                }
                if d <= 0.25 {
                    return Some(1.0);
                }
                let cos_lim = half_angle_deg.to_radians().cos();
                let fwd_xz = Vec3::new(fwd.x, 0.0, fwd.z).normalize_or_zero();
                if flat.normalize().dot(fwd_xz) >= cos_lim {
                    let t = (1.0 - (d / r)).clamp(0.0, 1.0);
                    Some(if falloff_exp <= 0.0 {
                        1.0
                    } else {
                        t.powf(falloff_exp).max(0.2)
                    })
                } else {
                    None
                }
            }
            Self::Ring {
                inner_radius_m,
                outer_radius_m,
            } => {
                let d = Vec3::new(rel.x, 0.0, rel.z).length();
                if d >= inner_radius_m && d <= outer_radius_m && rel.y.abs() <= 2.5 {
                    Some(1.0)
                } else {
                    None
                }
            }
            Self::Box { half_extents } => {
                let right = Vec3::Y.cross(fwd).normalize_or_zero();
                let up = fwd.cross(right).normalize_or_zero();
                let lx = rel.dot(right).abs();
                let ly = rel.dot(up).abs();
                let lz = rel.dot(fwd).abs();
                if lx <= half_extents[0] && ly <= half_extents[1] && lz <= half_extents[2] {
                    Some(1.0)
                } else {
                    None
                }
            }
            Self::Beam { length_m, radius_m } => {
                let along = rel.dot(fwd);
                if along < 0.0 || along > length_m {
                    return None;
                }
                let perp = (rel - fwd * along).length();
                if perp <= radius_m {
                    Some(1.0)
                } else {
                    None
                }
            }
        }
    }
}

/// Spatial/combat payload delivered during an ability's active phases (`§2`, `§4`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub enum AbilityDeliveryPayload {
    #[default]
    SelfOnly,
    DirectTarget {
        base_damage: f32,
        damage_type: String,
        knockback_impulse: f32,
    },
    SweptHitbox {
        socket_bone: String,
        radius_m: f32,
        length_m: f32,
        max_targets: usize,
        base_damage: f32,
        damage_type: String,
        knockback_impulse: f32,
        launch_up_impulse: f32,
        hitstop_s: f32,
    },
    AreaOfEffect {
        shape: AoeShape,
        forward_offset_m: f32,
        max_targets: usize,
        falloff_exponent: f32,
        base_damage: f32,
        damage_type: String,
        knockback_impulse: f32,
        launch_up_impulse: f32,
        reaction: HitReaction,
        hitstop_s: f32,
    },
    SpawnProjectile {
        projectile_archetype_id: String,
        count: u32,
        spread_angle_deg: f32,
        muzzle_local_offset: [f32; 3],
        base_damage: f32,
        speed_m_s: f32,
    },
}

/// Cross-subsystem timeline event coordinated by an ability (`§2`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AbilityTimelineCue {
    /// Timestamp in seconds from ability activation (`0.0 .. total_duration`).
    pub time_s: f32,
    pub event: AbilityCuePayload,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum AbilityCuePayload {
    PlayAnimation {
        clip_name: String,
        blend_s: f32,
        play_rate: f32,
    },
    PhysicsImpulse {
        local_impulse: [f32; 3],
    },
    PlayAudio {
        cue_id: String,
        volume: f32,
        pitch: f32,
    },
    SpawnVfx {
        preset_id: String,
        socket_name: Option<String>,
        local_offset: [f32; 3],
        scale: f32,
    },
    CameraFeedback {
        shake_intensity: f32,
        fov_deg: Option<f32>,
        time_dilation: Option<f32>,
        duration_s: f32,
    },
    UiNotification {
        banner_title: String,
        style_tag: String,
    },
    ApplySelfEffect {
        effect: GameplayEffectAsset,
    },
    TriggerPayload {
        magnitude_multiplier: f32,
    },
}

/// Named phase within a multi-phase ability (`Startup` -> `Active_1` -> `Active_2` -> `Recovery`, etc.).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AbilityPhaseDef {
    pub phase_name: String,
    pub duration_s: f32,
    #[serde(default)]
    pub payload_active: bool,
    #[serde(default)]
    pub can_cancel_into_dodge: bool,
    #[serde(default)]
    pub can_chain_combo: bool,
    #[serde(default)]
    pub super_armor: bool,
}

/// Complete data-driven Universal Ability Asset (`Content/Data/abilities_universal.json` or upgraded from `abilities.json`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UniversalAbilityAsset {
    pub id: String,
    pub display_name: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub activation_mode: AbilityActivationMode,
    #[serde(default)]
    pub targeting: AbilityTargetingMode,
    #[serde(default)]
    pub priority: i32,
    #[serde(default = "default_true")]
    pub interruptible: bool,
    #[serde(default)]
    pub cooldown_sec: f32,
    #[serde(default)]
    pub global_cooldown_sec: f32,
    #[serde(default = "default_one_u32")]
    pub max_charges: u32,
    #[serde(default)]
    pub costs: Vec<AbilityCost>,
    #[serde(default)]
    pub activation_conditions: TagQuerySpec,
    #[serde(default)]
    pub granted_tags_while_active: Vec<String>,
    #[serde(default)]
    pub cancel_abilities_with_tags: Vec<String>,
    #[serde(default)]
    pub block_abilities_with_tags: Vec<String>,
    #[serde(default)]
    pub ability_tags: Vec<String>,
    #[serde(default)]
    pub phases: Vec<AbilityPhaseDef>,
    #[serde(default)]
    pub delivery: AbilityDeliveryPayload,
    #[serde(default)]
    pub timeline_cues: Vec<AbilityTimelineCue>,
    #[serde(default)]
    pub effects_on_self: Vec<GameplayEffectAsset>,
    #[serde(default)]
    pub effects_on_target: Vec<GameplayEffectAsset>,
    #[serde(default)]
    pub chained_ability_ids: Vec<String>,
}

fn default_true() -> bool {
    true
}

fn default_one_u32() -> u32 {
    1
}

impl UniversalAbilityAsset {
    pub fn total_duration_s(&self) -> f32 {
        let sum: f32 = self.phases.iter().map(|p| p.duration_s.max(0.0)).sum();
        sum.max(0.0)
    }

    /// Seamlessly upgrades any existing `AttackData` (`Content/Data/abilities.json`) into a full
    /// multi-phase `UniversalAbilityAsset` without losing a single field or requiring manual migration!
    pub fn from_legacy_attack_data(atk: &AttackData) -> Self {
        let mut costs = Vec::new();
        if atk.stamina_cost > 0.0 {
            costs.push(AbilityCost {
                attribute_id: "Stamina".into(),
                amount: atk.stamina_cost,
            });
        }
        if atk.energy_cost > 0.0 {
            costs.push(AbilityCost {
                attribute_id: "Energy".into(),
                amount: atk.energy_cost,
            });
        }

        let shape = match atk.hitbox {
            HitboxShape::BoneSphere { radius_m } => AoeShape::Sphere {
                radius_m: (radius_m as f32 / 1000.0).max(0.4),
            },
            HitboxShape::ArcSweep {
                range_mm,
                half_angle_deg,
            } => AoeShape::Cone {
                range_m: (range_mm as f32 / 1000.0).max(0.5),
                half_angle_deg: half_angle_deg as f32,
            },
            HitboxShape::RadialShockwave { max_radius_mm } => AoeShape::Sphere {
                radius_m: (max_radius_mm as f32 / 1000.0).max(0.5),
            },
        };

        let is_energy =
            atk.energy_cost >= 25.0 || matches!(atk.hitbox, HitboxShape::RadialShockwave { .. });
        let damage_type = if is_energy { "Energy" } else { "Physical" }.to_string();

        let mut cues = vec![AbilityTimelineCue {
            time_s: 0.0,
            event: AbilityCuePayload::PlayAnimation {
                clip_name: atk.animation_tag.clone(),
                blend_s: 0.08,
                play_rate: 1.0,
            },
        }];
        if let Some(ref sfx) = atk.audio_tag {
            cues.push(AbilityTimelineCue {
                time_s: 0.0,
                event: AbilityCuePayload::PlayAudio {
                    cue_id: sfx.clone(),
                    volume: 0.95,
                    pitch: 1.0,
                },
            });
        }
        if let Some(ref vfx) = atk.vfx_tag {
            cues.push(AbilityTimelineCue {
                time_s: atk.startup_s * 0.5,
                event: AbilityCuePayload::SpawnVfx {
                    preset_id: vfx.clone(),
                    socket_name: Some("RightHand".into()),
                    local_offset: [0.0, 1.05, 0.75],
                    scale: 1.15,
                },
            });
        }
        if atk.camera_shake > 0.0
            || atk.cinematic_fov_deg.is_some()
            || atk.cinematic_time_scale.is_some()
        {
            cues.push(AbilityTimelineCue {
                time_s: atk.startup_s,
                event: AbilityCuePayload::CameraFeedback {
                    shake_intensity: atk.camera_shake,
                    fov_deg: atk.cinematic_fov_deg,
                    time_dilation: atk.cinematic_time_scale,
                    duration_s: (atk.active_s + 0.15).max(0.2),
                },
            });
        }
        cues.push(AbilityTimelineCue {
            time_s: atk.startup_s,
            event: AbilityCuePayload::TriggerPayload {
                magnitude_multiplier: 1.0,
            },
        });

        Self {
            id: atk.attack_id.clone(),
            display_name: atk.display_name.clone(),
            category: if is_energy {
                "Energy".into()
            } else {
                "Combat".into()
            },
            activation_mode: AbilityActivationMode::Manual,
            targeting: AbilityTargetingMode::DirectionalForward,
            priority: if is_energy { 20 } else { 10 },
            interruptible: !is_energy,
            cooldown_sec: atk.cooldown_s,
            global_cooldown_sec: 0.05,
            max_charges: 1,
            costs,
            activation_conditions: TagQuerySpec {
                require_all: vec![],
                require_any: vec![],
                forbid_any: vec![
                    "State.Dead".into(),
                    "State.CrowdControl.Stunned".into(),
                    "State.CrowdControl.KnockedDown".into(),
                    "State.InVehicle".into(),
                ],
            },
            granted_tags_while_active: vec!["State.Ability.Active".into()],
            cancel_abilities_with_tags: vec!["Ability.Melee".into()],
            block_abilities_with_tags: vec![],
            ability_tags: vec![if is_energy {
                "Ability.Energy.Shockwave".into()
            } else {
                "Ability.Melee".into()
            }],
            phases: vec![
                AbilityPhaseDef {
                    phase_name: "Startup".into(),
                    duration_s: atk.startup_s.max(0.01),
                    payload_active: false,
                    can_cancel_into_dodge: true,
                    can_chain_combo: false,
                    super_armor: is_energy,
                },
                AbilityPhaseDef {
                    phase_name: "Active".into(),
                    duration_s: atk.active_s.max(0.02),
                    payload_active: true,
                    can_cancel_into_dodge: false,
                    can_chain_combo: false,
                    super_armor: is_energy,
                },
                AbilityPhaseDef {
                    phase_name: "Recovery".into(),
                    duration_s: atk.recovery_s.max(0.02),
                    payload_active: false,
                    can_cancel_into_dodge: true,
                    can_chain_combo: true,
                    super_armor: false,
                },
            ],
            delivery: AbilityDeliveryPayload::AreaOfEffect {
                shape,
                forward_offset_m: if matches!(atk.hitbox, HitboxShape::BoneSphere { .. }) {
                    1.15
                } else {
                    0.0
                },
                max_targets: atk.max_targets.max(1),
                falloff_exponent: 0.0,
                base_damage: atk.base_damage,
                damage_type,
                knockback_impulse: atk.knockback_impulse,
                launch_up_impulse: atk.launch_up_impulse,
                reaction: atk.reaction,
                hitstop_s: atk.hitstop_s,
            },
            timeline_cues: cues,
            effects_on_self: Vec::new(),
            effects_on_target: Vec::new(),
            chained_ability_ids: atk.next_combo_ids.clone(),
        }
    }
}

/// Pre-compiled interned ability definition for zero-string-compare runtime evaluation.
#[derive(Debug, Clone)]
pub struct CompiledUniversalAbility {
    pub asset: UniversalAbilityAsset,
    pub activation_query: TagQuery,
    pub ability_tag_ids: Vec<TagId>,
    pub granted_active_tag_ids: Vec<TagId>,
    pub cancel_tag_ids: Vec<TagId>,
    pub block_tag_ids: Vec<TagId>,
    pub compiled_self_effects: Vec<(GameplayEffectDef, crate::gas::EffectAdvancedRules)>,
    pub compiled_target_effects: Vec<(GameplayEffectDef, crate::gas::EffectAdvancedRules)>,
}

impl CompiledUniversalAbility {
    pub fn compile(asset: UniversalAbilityAsset, reg: &mut GameplayTagRegistry) -> Self {
        let activation_query = asset.activation_conditions.compile(reg);
        let ability_tag_ids = asset.ability_tags.iter().map(|t| reg.register(t)).collect();
        let granted_active_tag_ids = asset
            .granted_tags_while_active
            .iter()
            .map(|t| reg.register(t))
            .collect();
        let cancel_tag_ids = asset
            .cancel_abilities_with_tags
            .iter()
            .map(|t| reg.register(t))
            .collect();
        let block_tag_ids = asset
            .block_abilities_with_tags
            .iter()
            .map(|t| reg.register(t))
            .collect();
        let compiled_self_effects = asset
            .effects_on_self
            .iter()
            .map(|e| e.compile(reg))
            .collect();
        let compiled_target_effects = asset
            .effects_on_target
            .iter()
            .map(|e| e.compile(reg))
            .collect();
        Self {
            asset,
            activation_query,
            ability_tag_ids,
            granted_active_tag_ids,
            cancel_tag_ids,
            block_tag_ids,
            compiled_self_effects,
            compiled_target_effects,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ActiveAbilityRunState {
    Charging,
    Channeling,
    ExecutingPhases,
    ToggledOn,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActiveAbilityInstance {
    pub ability_id: String,
    pub state: ActiveAbilityRunState,
    pub elapsed_s: f32,
    pub charge_elapsed_s: f32,
    pub charge_multiplier: f32,
    pub channel_tick_accum_s: f32,
    pub current_phase_idx: usize,
    pub phase_elapsed_s: f32,
    pub next_cue_idx: usize,
    pub targets_hit_this_cast: HashSet<u64>,
}

/// Output pulse emitted during `UniversalAbilityRunner::tick_into` (reused buffer, zero frame allocs).
#[derive(Debug, Clone)]
pub enum AbilityExecutionEvent {
    Activated {
        ability_id: String,
    },
    PhaseEntered {
        ability_id: String,
        phase_name: String,
    },
    CueFired {
        ability_id: String,
        cue: AbilityCuePayload,
        charge_multiplier: f32,
    },
    DeliverPayload {
        ability_id: String,
        payload: AbilityDeliveryPayload,
        magnitude_multiplier: f32,
    },
    Completed {
        ability_id: String,
    },
    Interrupted {
        ability_id: String,
        reason: String,
    },
    Cancelled {
        ability_id: String,
    },
}

/// Per-character (Player or NPC!) Universal Gameplay Ability Runner (`§2`, `§4`, `§9`).
#[derive(Debug, Clone, Default)]
pub struct UniversalAbilityRunner {
    pub abilities: BTreeMap<String, CompiledUniversalAbility>,
    pub active_instances: Vec<ActiveAbilityInstance>,
    pub passive_applied: HashSet<String>,
    pub cooldowns: HashMap<String, f32>,
    pub charges: HashMap<String, u32>,
    pub global_cooldown_s: f32,
    pub buffered_request: Option<(String, f32)>,
}

impl UniversalAbilityRunner {
    pub fn grant_compiled(
        &mut self,
        compiled: CompiledUniversalAbility,
        tag_reg: &GameplayTagRegistry,
        actor_tags: &mut GameplayTagContainer,
        actor_attrs: &mut AttributeSet,
        actor_effects: &mut EffectContainer,
    ) {
        let id = compiled.asset.id.clone();
        let max_c = compiled.asset.max_charges.max(1);
        self.charges.insert(id.clone(), max_c);

        // Auto-apply Passive abilities immediately on grant (`§2`)!
        if matches!(
            compiled.asset.activation_mode,
            AbilityActivationMode::Passive
        ) && self.passive_applied.insert(id.clone())
        {
            for &t in &compiled.granted_active_tag_ids {
                actor_tags.add_tag(t);
            }
            for (def, rules) in &compiled.compiled_self_effects {
                actor_effects.apply_with_rules(
                    def.clone(),
                    rules.clone(),
                    None,
                    tag_reg,
                    actor_tags,
                    actor_attrs,
                );
            }
        }
        self.abilities.insert(id, compiled);
    }

    pub fn grant_asset(
        &mut self,
        asset: UniversalAbilityAsset,
        reg: &mut GameplayTagRegistry,
        actor_tags: &mut GameplayTagContainer,
        actor_attrs: &mut AttributeSet,
        actor_effects: &mut EffectContainer,
    ) {
        let compiled = CompiledUniversalAbility::compile(asset, reg);
        self.grant_compiled(compiled, reg, actor_tags, actor_attrs, actor_effects);
    }

    pub fn revoke_ability(
        &mut self,
        ability_id: &str,
        actor_tags: &mut GameplayTagContainer,
        actor_attrs: &mut AttributeSet,
        actor_effects: &mut EffectContainer,
    ) {
        self.cancel_ability(ability_id, actor_tags, &mut Vec::new());
        if self.passive_applied.remove(ability_id) {
            if let Some(comp) = self.abilities.get(ability_id) {
                for &t in &comp.granted_active_tag_ids {
                    actor_tags.remove_tag(t);
                }
                for (def, _) in &comp.compiled_self_effects {
                    actor_effects.remove_effect(&def.id, actor_tags, actor_attrs);
                }
            }
        }
        self.abilities.remove(ability_id);
        self.cooldowns.remove(ability_id);
        self.charges.remove(ability_id);
    }

    pub fn cooldown_remaining(&self, ability_id: &str) -> f32 {
        self.cooldowns.get(ability_id).copied().unwrap_or(0.0)
    }

    pub fn is_ability_active(&self, ability_id: &str) -> bool {
        self.active_instances
            .iter()
            .any(|i| i.ability_id == ability_id)
    }

    pub fn has_super_armor(&self) -> bool {
        for inst in &self.active_instances {
            if inst.state == ActiveAbilityRunState::ExecutingPhases {
                if let Some(comp) = self.abilities.get(&inst.ability_id) {
                    if comp
                        .asset
                        .phases
                        .get(inst.current_phase_idx)
                        .is_some_and(|p| p.super_armor)
                    {
                        return true;
                    }
                }
            }
        }
        false
    }

    /// Releases a held `Charged` ability, transitioning it into `ExecutingPhases` with scaled magnitude!
    pub fn release_charge(
        &mut self,
        ability_id: &str,
        events_out: &mut Vec<AbilityExecutionEvent>,
    ) -> bool {
        for inst in &mut self.active_instances {
            if inst.ability_id == ability_id && inst.state == ActiveAbilityRunState::Charging {
                if let Some(comp) = self.abilities.get(ability_id) {
                    if let AbilityActivationMode::Charged {
                        min_charge_s,
                        max_charge_s,
                        max_scale,
                        ..
                    } = comp.asset.activation_mode
                    {
                        let span = (max_charge_s - min_charge_s).max(0.01);
                        let t = ((inst.charge_elapsed_s - min_charge_s) / span).clamp(0.0, 1.0);
                        inst.charge_multiplier = 1.0 + t * (max_scale.max(1.0) - 1.0);
                    }
                    inst.state = ActiveAbilityRunState::ExecutingPhases;
                    inst.current_phase_idx = 0;
                    inst.phase_elapsed_s = 0.0;
                    if let Some(p0) = comp.asset.phases.first() {
                        events_out.push(AbilityExecutionEvent::PhaseEntered {
                            ability_id: inst.ability_id.clone(),
                            phase_name: p0.phase_name.clone(),
                        });
                    }
                    return true;
                }
            }
        }
        false
    }

    /// Interrupts active interruptible abilities (e.g. on Stagger, Knockdown, or Movement during stationary channel).
    pub fn interrupt_active(
        &mut self,
        reason: &str,
        force_even_super_armor: bool,
        actor_tags: &mut GameplayTagContainer,
        events_out: &mut Vec<AbilityExecutionEvent>,
    ) -> usize {
        if !force_even_super_armor && self.has_super_armor() {
            return 0;
        }
        let mut count = 0;
        let mut i = 0;
        while i < self.active_instances.len() {
            let can_int = force_even_super_armor
                || self
                    .abilities
                    .get(&self.active_instances[i].ability_id)
                    .is_none_or(|c| c.asset.interruptible);
            if can_int && self.active_instances[i].state != ActiveAbilityRunState::ToggledOn {
                let removed = self.active_instances.remove(i);
                if let Some(comp) = self.abilities.get(&removed.ability_id) {
                    for &t in &comp.granted_active_tag_ids {
                        actor_tags.remove_tag(t);
                    }
                }
                events_out.push(AbilityExecutionEvent::Interrupted {
                    ability_id: removed.ability_id,
                    reason: reason.to_string(),
                });
                count += 1;
            } else {
                i += 1;
            }
        }
        count
    }

    pub fn cancel_ability(
        &mut self,
        ability_id: &str,
        actor_tags: &mut GameplayTagContainer,
        events_out: &mut Vec<AbilityExecutionEvent>,
    ) -> bool {
        let mut cancelled = false;
        let mut i = 0;
        while i < self.active_instances.len() {
            if self.active_instances[i].ability_id == ability_id {
                let removed = self.active_instances.remove(i);
                if let Some(comp) = self.abilities.get(&removed.ability_id) {
                    for &t in &comp.granted_active_tag_ids {
                        actor_tags.remove_tag(t);
                    }
                }
                events_out.push(AbilityExecutionEvent::Cancelled {
                    ability_id: removed.ability_id,
                });
                cancelled = true;
            } else {
                i += 1;
            }
        }
        cancelled
    }

    /// Evaluates automatic / reactive triggers (e.g. `OnPerfectParry`, `OnAttributeBelowFraction`, `OnHitReceived`).
    pub fn notify_reactive_trigger(
        &mut self,
        trigger: &AutoAbilityTrigger,
        tag_reg: &GameplayTagRegistry,
        actor_tags: &mut GameplayTagContainer,
        actor_attrs: &mut AttributeSet,
        actor_effects: &mut EffectContainer,
        events_out: &mut Vec<AbilityExecutionEvent>,
    ) -> usize {
        let matching_ids: Vec<String> = self
            .abilities
            .values()
            .filter_map(|comp| match &comp.asset.activation_mode {
                AbilityActivationMode::AutomaticReactive { trigger: cand } => {
                    let matched = match (cand, trigger) {
                        (
                            AutoAbilityTrigger::OnAttributeBelowFraction {
                                attribute_id: a1,
                                fraction: lim,
                            },
                            AutoAbilityTrigger::OnAttributeBelowFraction {
                                attribute_id: a2,
                                fraction: cur,
                            },
                        ) => a1 == a2 && cur <= lim,
                        _ => cand == trigger,
                    };
                    matched.then(|| comp.asset.id.clone())
                }
                _ => None,
            })
            .collect();

        let mut activated = 0;
        for id in matching_ids {
            if self
                .try_activate(
                    &id,
                    tag_reg,
                    actor_tags,
                    actor_attrs,
                    actor_effects,
                    events_out,
                )
                .is_ok()
            {
                activated += 1;
            }
        }
        activated
    }

    /// Attempts to activate an ability (manual, combo-chained, charged, channeled, or toggle).
    pub fn try_activate(
        &mut self,
        ability_id: &str,
        tag_reg: &GameplayTagRegistry,
        actor_tags: &mut GameplayTagContainer,
        actor_attrs: &mut AttributeSet,
        actor_effects: &mut EffectContainer,
        events_out: &mut Vec<AbilityExecutionEvent>,
    ) -> Result<(), String> {
        let Some(comp) = self.abilities.get(ability_id) else {
            return Err(format!("Ability '{}' is not granted", ability_id));
        };

        // Toggle off if already toggled on!
        if matches!(
            comp.asset.activation_mode,
            AbilityActivationMode::ContinuousToggle { .. }
        ) && self.is_ability_active(ability_id)
        {
            self.cancel_ability(ability_id, actor_tags, events_out);
            return Ok(());
        }

        if matches!(comp.asset.activation_mode, AbilityActivationMode::Passive) {
            return Err("Passive abilities run automatically while granted".into());
        }

        // Check if blocked by any currently active ability's `block_tag_ids` or priority
        let req_prio = comp.asset.priority;
        let mut is_valid_combo_chain = false;
        for active in &self.active_instances {
            if active.state == ActiveAbilityRunState::ToggledOn {
                continue;
            }
            if let Some(act_comp) = self.abilities.get(&active.ability_id) {
                // Check combo chain window first!
                if active.state == ActiveAbilityRunState::ExecutingPhases
                    && act_comp
                        .asset
                        .chained_ability_ids
                        .iter()
                        .any(|cid| cid == ability_id)
                {
                    if let Some(cur_phase) = act_comp.asset.phases.get(active.current_phase_idx) {
                        if cur_phase.can_chain_combo {
                            is_valid_combo_chain = true;
                            continue;
                        } else {
                            // Buffer the chained input across frame boundaries (`§2`, `§4`)!
                            self.buffered_request = Some((ability_id.to_string(), 0.25));
                            return Err("Buffered for combo chain window".into());
                        }
                    }
                }

                // Check blocking tags from active ability
                if !act_comp.block_tag_ids.is_empty()
                    && comp.ability_tag_ids.iter().any(|&t| {
                        act_comp
                            .block_tag_ids
                            .iter()
                            .any(|&b| tag_reg.matches_hierarchical(t, b))
                    })
                {
                    return Err(format!("Blocked by active ability '{}'", active.ability_id));
                }

                // Priority check if neither combo-chaining nor cancelling by tag
                let cancels_by_tag = !comp.cancel_tag_ids.is_empty()
                    && act_comp.ability_tag_ids.iter().any(|&t| {
                        comp.cancel_tag_ids
                            .iter()
                            .any(|&c| tag_reg.matches_hierarchical(t, c))
                    });
                if !cancels_by_tag && req_prio <= act_comp.asset.priority {
                    return Err(format!(
                        "Lower or equal priority than active ability '{}'",
                        active.ability_id
                    ));
                }
            }
        }

        if !is_valid_combo_chain && self.global_cooldown_s > 0.0 {
            return Err("Global cooldown active".into());
        }
        let cur_charges = self.charges.get(ability_id).copied().unwrap_or(1);
        if cur_charges == 0
            || (self.cooldown_remaining(ability_id) > 0.0 && comp.asset.max_charges <= 1)
        {
            return Err("Ability on cooldown".into());
        }
        if !comp.activation_query.matches(tag_reg, actor_tags) {
            return Err("Activation tag query failed".into());
        }
        for cost in &comp.asset.costs {
            let have = actor_attrs.get_or(&cost.attribute_id, 0.0);
            if have < cost.amount {
                return Err(format!(
                    "Insufficient '{}' (need {:.1}, have {:.1})",
                    cost.attribute_id, cost.amount, have
                ));
            }
        }

        // Cancel lower-priority / tag-cancelled / combo-chained predecessors
        let cancel_tags = comp.cancel_tag_ids.clone();
        let to_cancel: Vec<String> = self
            .active_instances
            .iter()
            .filter(|inst| inst.state != ActiveAbilityRunState::ToggledOn)
            .filter_map(|inst| {
                let act_comp = self.abilities.get(&inst.ability_id)?;
                let chain_prev = is_valid_combo_chain
                    && act_comp
                        .asset
                        .chained_ability_ids
                        .iter()
                        .any(|c| c == ability_id);
                let tag_match = !cancel_tags.is_empty()
                    && act_comp.ability_tag_ids.iter().any(|&t| {
                        cancel_tags
                            .iter()
                            .any(|&c| tag_reg.matches_hierarchical(t, c))
                    });
                if chain_prev || tag_match || req_prio > act_comp.asset.priority {
                    Some(inst.ability_id.clone())
                } else {
                    None
                }
            })
            .collect();
        for cid in to_cancel {
            self.cancel_ability(&cid, actor_tags, events_out);
        }

        // Commit costs, cooldowns & charges
        let comp = self.abilities.get(ability_id).unwrap().clone();
        for cost in &comp.asset.costs {
            actor_attrs.modify_base(&cost.attribute_id, -cost.amount);
        }
        if let Some(c) = self.charges.get_mut(ability_id) {
            *c = c.saturating_sub(1);
        }
        if comp.asset.cooldown_sec > 0.0 {
            self.cooldowns
                .insert(ability_id.to_string(), comp.asset.cooldown_sec);
        }
        if comp.asset.global_cooldown_sec > 0.0 {
            self.global_cooldown_s = comp.asset.global_cooldown_sec;
        }

        for &t in &comp.granted_active_tag_ids {
            actor_tags.add_tag(t);
        }
        for (def, rules) in &comp.compiled_self_effects {
            actor_effects.apply_with_rules(
                def.clone(),
                rules.clone(),
                None,
                tag_reg,
                actor_tags,
                actor_attrs,
            );
        }

        let initial_state = match comp.asset.activation_mode {
            AbilityActivationMode::Charged { .. } => ActiveAbilityRunState::Charging,
            AbilityActivationMode::Channeled { .. } => ActiveAbilityRunState::Channeling,
            AbilityActivationMode::ContinuousToggle { .. } => ActiveAbilityRunState::ToggledOn,
            _ => ActiveAbilityRunState::ExecutingPhases,
        };

        events_out.push(AbilityExecutionEvent::Activated {
            ability_id: comp.asset.id.clone(),
        });

        let mut inst = ActiveAbilityInstance {
            ability_id: comp.asset.id.clone(),
            state: initial_state,
            elapsed_s: 0.0,
            charge_elapsed_s: 0.0,
            charge_multiplier: 1.0,
            channel_tick_accum_s: 0.0,
            current_phase_idx: 0,
            phase_elapsed_s: 0.0,
            next_cue_idx: 0,
            targets_hit_this_cast: HashSet::new(),
        };

        if initial_state == ActiveAbilityRunState::ExecutingPhases {
            // Fire t=0 cues immediately on activation!
            Self::fire_due_cues(
                &comp,
                &mut inst,
                tag_reg,
                actor_tags,
                actor_attrs,
                actor_effects,
                events_out,
            );
            if let Some(p0) = comp.asset.phases.first() {
                events_out.push(AbilityExecutionEvent::PhaseEntered {
                    ability_id: comp.asset.id.clone(),
                    phase_name: p0.phase_name.clone(),
                });
            }
        }

        // Instant zero-phase abilities complete immediately
        if initial_state == ActiveAbilityRunState::ExecutingPhases && comp.asset.phases.is_empty() {
            if !matches!(comp.asset.delivery, AbilityDeliveryPayload::SelfOnly) {
                events_out.push(AbilityExecutionEvent::DeliverPayload {
                    ability_id: comp.asset.id.clone(),
                    payload: comp.asset.delivery.clone(),
                    magnitude_multiplier: 1.0,
                });
            }
            for &t in &comp.granted_active_tag_ids {
                actor_tags.remove_tag(t);
            }
            events_out.push(AbilityExecutionEvent::Completed {
                ability_id: comp.asset.id,
            });
        } else {
            self.active_instances.push(inst);
        }

        Ok(())
    }

    fn fire_due_cues(
        comp: &CompiledUniversalAbility,
        inst: &mut ActiveAbilityInstance,
        tag_reg: &GameplayTagRegistry,
        actor_tags: &mut GameplayTagContainer,
        actor_attrs: &mut AttributeSet,
        actor_effects: &mut EffectContainer,
        events_out: &mut Vec<AbilityExecutionEvent>,
    ) {
        while let Some(cue) = comp.asset.timeline_cues.get(inst.next_cue_idx) {
            if cue.time_s <= inst.elapsed_s + 1e-5 {
                inst.next_cue_idx += 1;
                match &cue.event {
                    AbilityCuePayload::ApplySelfEffect { effect } => {
                        let mut tmp_reg = tag_reg.clone();
                        let (def, rules) = effect.compile(&mut tmp_reg);
                        actor_effects.apply_with_rules(
                            def,
                            rules,
                            None,
                            &tmp_reg,
                            actor_tags,
                            actor_attrs,
                        );
                    }
                    AbilityCuePayload::TriggerPayload {
                        magnitude_multiplier,
                    } => {
                        events_out.push(AbilityExecutionEvent::DeliverPayload {
                            ability_id: inst.ability_id.clone(),
                            payload: comp.asset.delivery.clone(),
                            magnitude_multiplier: *magnitude_multiplier * inst.charge_multiplier,
                        });
                    }
                    other => {
                        events_out.push(AbilityExecutionEvent::CueFired {
                            ability_id: inst.ability_id.clone(),
                            cue: other.clone(),
                            charge_multiplier: inst.charge_multiplier,
                        });
                    }
                }
            } else {
                break;
            }
        }
    }

    /// Advances cooldowns, buffered combo chains, charged holds, channels, continuous toggles,
    /// multi-phase execution windows, and timeline cues with zero per-frame heap allocations when idle.
    pub fn tick_into(
        &mut self,
        dt: f32,
        actor_is_moving: bool,
        tag_reg: &GameplayTagRegistry,
        actor_tags: &mut GameplayTagContainer,
        actor_attrs: &mut AttributeSet,
        actor_effects: &mut EffectContainer,
        events_out: &mut Vec<AbilityExecutionEvent>,
    ) {
        if self.global_cooldown_s > 0.0 {
            self.global_cooldown_s = (self.global_cooldown_s - dt).max(0.0);
        }
        if !self.cooldowns.is_empty() {
            let abilities = &self.abilities;
            let charges = &mut self.charges;
            self.cooldowns.retain(|id, rem| {
                *rem -= dt;
                if *rem <= 0.0 {
                    if let Some(comp) = abilities.get(id) {
                        let c = charges.entry(id.clone()).or_insert(1);
                        if *c < comp.asset.max_charges.max(1) {
                            *c += 1;
                        }
                    }
                    false
                } else {
                    true
                }
            });
        }

        let mut i = 0;
        while i < self.active_instances.len() {
            let ability_id = self.active_instances[i].ability_id.clone();
            let Some(comp) = self.abilities.get(&ability_id).cloned() else {
                self.active_instances.remove(i);
                continue;
            };

            let mut finished = false;
            let mut interrupted_reason: Option<String> = None;

            match self.active_instances[i].state {
                ActiveAbilityRunState::Charging => {
                    self.active_instances[i].charge_elapsed_s += dt;
                    if let AbilityActivationMode::Charged {
                        min_charge_s,
                        max_charge_s,
                        max_scale,
                        auto_release_at_max,
                    } = comp.asset.activation_mode
                    {
                        let span = (max_charge_s - min_charge_s).max(0.01);
                        let t = ((self.active_instances[i].charge_elapsed_s - min_charge_s) / span)
                            .clamp(0.0, 1.0);
                        self.active_instances[i].charge_multiplier =
                            1.0 + t * (max_scale.max(1.0) - 1.0);
                        if auto_release_at_max
                            && self.active_instances[i].charge_elapsed_s >= max_charge_s
                        {
                            self.active_instances[i].state = ActiveAbilityRunState::ExecutingPhases;
                            self.active_instances[i].current_phase_idx = 0;
                            self.active_instances[i].phase_elapsed_s = 0.0;
                            Self::fire_due_cues(
                                &comp,
                                &mut self.active_instances[i],
                                tag_reg,
                                actor_tags,
                                actor_attrs,
                                actor_effects,
                                events_out,
                            );
                        }
                    }
                }
                ActiveAbilityRunState::Channeling => {
                    if let AbilityActivationMode::Channeled {
                        channel_duration_s,
                        tick_interval_s,
                        ref drain_per_tick,
                        movement_interrupts,
                    } = comp.asset.activation_mode
                    {
                        if movement_interrupts && actor_is_moving {
                            interrupted_reason = Some("Movement interrupted channel".into());
                        } else {
                            self.active_instances[i].elapsed_s += dt;
                            self.active_instances[i].channel_tick_accum_s += dt;
                            let step = tick_interval_s.max(0.05);
                            while self.active_instances[i].channel_tick_accum_s >= step {
                                self.active_instances[i].channel_tick_accum_s -= step;
                                let mut can_pay = true;
                                for cost in drain_per_tick {
                                    if actor_attrs.get_or(&cost.attribute_id, 0.0) < cost.amount {
                                        can_pay = false;
                                        break;
                                    }
                                }
                                if !can_pay {
                                    interrupted_reason =
                                        Some("Resource depleted during channel".into());
                                    break;
                                }
                                for cost in drain_per_tick {
                                    actor_attrs.modify_base(&cost.attribute_id, -cost.amount);
                                }
                                events_out.push(AbilityExecutionEvent::DeliverPayload {
                                    ability_id: ability_id.clone(),
                                    payload: comp.asset.delivery.clone(),
                                    magnitude_multiplier: 1.0,
                                });
                            }
                            if self.active_instances[i].elapsed_s >= channel_duration_s {
                                finished = true;
                            }
                        }
                    } else {
                        finished = true;
                    }
                }
                ActiveAbilityRunState::ToggledOn => {
                    if let AbilityActivationMode::ContinuousToggle { ref drain_per_sec } =
                        comp.asset.activation_mode
                    {
                        for cost in drain_per_sec {
                            let need = cost.amount * dt;
                            let have = actor_attrs.get_or(&cost.attribute_id, 0.0);
                            if have < need {
                                interrupted_reason =
                                    Some(format!("Toggle '{}' depleted", cost.attribute_id));
                                break;
                            }
                            actor_attrs.modify_base(&cost.attribute_id, -need);
                        }
                    }
                }
                ActiveAbilityRunState::ExecutingPhases => {
                    self.active_instances[i].elapsed_s += dt;
                    self.active_instances[i].phase_elapsed_s += dt;
                    Self::fire_due_cues(
                        &comp,
                        &mut self.active_instances[i],
                        tag_reg,
                        actor_tags,
                        actor_attrs,
                        actor_effects,
                        events_out,
                    );

                    while let Some(cur_phase) = comp
                        .asset
                        .phases
                        .get(self.active_instances[i].current_phase_idx)
                    {
                        if self.active_instances[i].phase_elapsed_s >= cur_phase.duration_s {
                            self.active_instances[i].phase_elapsed_s -= cur_phase.duration_s;
                            self.active_instances[i].current_phase_idx += 1;
                            if let Some(next_p) = comp
                                .asset
                                .phases
                                .get(self.active_instances[i].current_phase_idx)
                            {
                                events_out.push(AbilityExecutionEvent::PhaseEntered {
                                    ability_id: ability_id.clone(),
                                    phase_name: next_p.phase_name.clone(),
                                });
                            }
                        } else {
                            break;
                        }
                    }
                    if self.active_instances[i].current_phase_idx >= comp.asset.phases.len() {
                        finished = true;
                    }
                }
            }

            if let Some(reason) = interrupted_reason {
                let removed = self.active_instances.remove(i);
                for &t in &comp.granted_active_tag_ids {
                    actor_tags.remove_tag(t);
                }
                events_out.push(AbilityExecutionEvent::Interrupted {
                    ability_id: removed.ability_id,
                    reason,
                });
            } else if finished {
                let removed = self.active_instances.remove(i);
                for &t in &comp.granted_active_tag_ids {
                    actor_tags.remove_tag(t);
                }
                events_out.push(AbilityExecutionEvent::Completed {
                    ability_id: removed.ability_id,
                });
            } else {
                i += 1;
            }
        }

        // Drain buffered combo-chain request as soon as a combo window opens!
        if let Some((buf_id, mut rem)) = self.buffered_request.take() {
            rem -= dt;
            if rem > 0.0 {
                if self
                    .try_activate(
                        &buf_id,
                        tag_reg,
                        actor_tags,
                        actor_attrs,
                        actor_effects,
                        events_out,
                    )
                    .is_err()
                {
                    self.buffered_request = Some((buf_id, rem));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::foundation::ModifierOp;
    use crate::gas::{EffectDuration, EffectStackingPolicy};

    #[test]
    fn test_charged_channeled_passive_toggle_and_chained_combo_abilities() {
        let mut reg = GameplayTagRegistry::preset_common_gameplay_tags();
        let mut tags = GameplayTagContainer::default();
        let mut attrs = AttributeSet::from_template();
        let mut effects = EffectContainer::default();
        let mut runner = UniversalAbilityRunner::default();
        let mut events = Vec::new();

        // 1. Passive ability grants +25 MaxHealth immediately on grant
        let passive = UniversalAbilityAsset {
            id: "passive.iron_body".into(),
            display_name: "Iron Body".into(),
            category: "Passive".into(),
            activation_mode: AbilityActivationMode::Passive,
            targeting: AbilityTargetingMode::SelfOnly,
            priority: 0,
            interruptible: false,
            cooldown_sec: 0.0,
            global_cooldown_sec: 0.0,
            max_charges: 1,
            costs: vec![],
            activation_conditions: TagQuerySpec::default(),
            granted_tags_while_active: vec!["Status.Buff.Shield".into()],
            cancel_abilities_with_tags: vec![],
            block_abilities_with_tags: vec![],
            ability_tags: vec!["Ability.Passive".into()],
            phases: vec![],
            delivery: AbilityDeliveryPayload::SelfOnly,
            timeline_cues: vec![],
            effects_on_self: vec![GameplayEffectAsset {
                id: "eff.iron_body".into(),
                duration: EffectDuration::Infinite { period_sec: None },
                stacking: EffectStackingPolicy::Replace,
                priority: 1,
                base_deltas: vec![],
                ongoing_modifiers: vec![("MaxHealth".into(), ModifierOp::Add, 25.0)],
                granted_tags: vec![],
                immunity_tags: vec![],
                application_query: TagQuerySpec::default(),
                removal_query: None,
                dispel_tags_on_apply: vec![],
                resistance_attribute: None,
                source_scale: None,
            }],
            effects_on_target: vec![],
            chained_ability_ids: vec![],
        };
        runner.grant_asset(passive, &mut reg, &mut tags, &mut attrs, &mut effects);
        assert_eq!(attrs.get("MaxHealth"), Some(125.0));

        // 2. Charged ability scales damage multiplier from 1.0 -> 2.5 when held
        let charged = UniversalAbilityAsset {
            id: "ability.charged_blast".into(),
            display_name: "Charged Blast".into(),
            category: "Energy".into(),
            activation_mode: AbilityActivationMode::Charged {
                min_charge_s: 0.0,
                max_charge_s: 1.0,
                max_scale: 2.5,
                auto_release_at_max: false,
            },
            targeting: AbilityTargetingMode::DirectionalForward,
            priority: 15,
            interruptible: true,
            cooldown_sec: 1.0,
            global_cooldown_sec: 0.0,
            max_charges: 1,
            costs: vec![AbilityCost {
                attribute_id: "Energy".into(),
                amount: 20.0,
            }],
            activation_conditions: TagQuerySpec::default(),
            granted_tags_while_active: vec!["State.Ability.Charging".into()],
            cancel_abilities_with_tags: vec![],
            block_abilities_with_tags: vec![],
            ability_tags: vec!["Ability.Energy.Beam".into()],
            phases: vec![AbilityPhaseDef {
                phase_name: "Release".into(),
                duration_s: 0.2,
                payload_active: true,
                can_cancel_into_dodge: false,
                can_chain_combo: true,
                super_armor: false,
            }],
            delivery: AbilityDeliveryPayload::AreaOfEffect {
                shape: AoeShape::Beam {
                    length_m: 12.0,
                    radius_m: 1.0,
                },
                forward_offset_m: 0.0,
                max_targets: 8,
                falloff_exponent: 0.0,
                base_damage: 40.0,
                damage_type: "Energy".into(),
                knockback_impulse: 8.0,
                launch_up_impulse: 1.0,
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
            chained_ability_ids: vec!["ability.followup_burst".into()],
        };
        let followup = UniversalAbilityAsset {
            id: "ability.followup_burst".into(),
            display_name: "Followup Burst".into(),
            category: "Energy".into(),
            activation_mode: AbilityActivationMode::Manual,
            targeting: AbilityTargetingMode::SelfOnly,
            priority: 15,
            interruptible: true,
            cooldown_sec: 0.0,
            global_cooldown_sec: 0.0,
            max_charges: 1,
            costs: vec![],
            activation_conditions: TagQuerySpec::default(),
            granted_tags_while_active: vec![],
            cancel_abilities_with_tags: vec![],
            block_abilities_with_tags: vec![],
            ability_tags: vec!["Ability.Energy.Shockwave".into()],
            phases: vec![AbilityPhaseDef {
                phase_name: "Burst".into(),
                duration_s: 0.15,
                payload_active: true,
                can_cancel_into_dodge: true,
                can_chain_combo: false,
                super_armor: false,
            }],
            delivery: AbilityDeliveryPayload::SelfOnly,
            timeline_cues: vec![],
            effects_on_self: vec![],
            effects_on_target: vec![],
            chained_ability_ids: vec![],
        };
        runner.grant_asset(charged, &mut reg, &mut tags, &mut attrs, &mut effects);
        runner.grant_asset(followup, &mut reg, &mut tags, &mut attrs, &mut effects);

        runner
            .try_activate(
                "ability.charged_blast",
                &reg,
                &mut tags,
                &mut attrs,
                &mut effects,
                &mut events,
            )
            .unwrap();
        // Hold charge for 1.0s -> multiplier reaches 2.5x!
        runner.tick_into(
            1.0,
            false,
            &reg,
            &mut tags,
            &mut attrs,
            &mut effects,
            &mut events,
        );
        assert!(runner.release_charge("ability.charged_blast", &mut events));

        // Advance 0.08s -> fires TriggerPayload with 2.5x multiplier and opens `can_chain_combo`!
        events.clear();
        runner.tick_into(
            0.08,
            false,
            &reg,
            &mut tags,
            &mut attrs,
            &mut effects,
            &mut events,
        );
        let delivered_mult = events.iter().find_map(|e| match e {
            AbilityExecutionEvent::DeliverPayload {
                magnitude_multiplier,
                ..
            } => Some(*magnitude_multiplier),
            _ => None,
        });
        assert_eq!(delivered_mult, Some(2.5));

        // Chain into `ability.followup_burst` inside combo window!
        assert!(runner
            .try_activate(
                "ability.followup_burst",
                &reg,
                &mut tags,
                &mut attrs,
                &mut effects,
                &mut events
            )
            .is_ok());
        assert!(runner.is_ability_active("ability.followup_burst"));

        // 3. Channeled ability interrupts on movement
        let channel = UniversalAbilityAsset {
            id: "ability.stationary_channel".into(),
            display_name: "Focus Channel".into(),
            category: "Magic".into(),
            activation_mode: AbilityActivationMode::Channeled {
                channel_duration_s: 2.0,
                tick_interval_s: 0.5,
                drain_per_tick: vec![AbilityCost {
                    attribute_id: "Mana".into(),
                    amount: 10.0,
                }],
                movement_interrupts: true,
            },
            targeting: AbilityTargetingMode::SelfOnly,
            priority: 25,
            interruptible: true,
            cooldown_sec: 0.0,
            global_cooldown_sec: 0.0,
            max_charges: 1,
            costs: vec![],
            activation_conditions: TagQuerySpec::default(),
            granted_tags_while_active: vec!["State.Ability.Channeling".into()],
            cancel_abilities_with_tags: vec![],
            block_abilities_with_tags: vec![],
            ability_tags: vec![],
            phases: vec![],
            delivery: AbilityDeliveryPayload::DirectTarget {
                base_damage: 15.0,
                damage_type: "Energy".into(),
                knockback_impulse: 1.0,
            },
            timeline_cues: vec![],
            effects_on_self: vec![],
            effects_on_target: vec![],
            chained_ability_ids: vec![],
        };
        runner.grant_asset(channel, &mut reg, &mut tags, &mut attrs, &mut effects);
        runner
            .try_activate(
                "ability.stationary_channel",
                &reg,
                &mut tags,
                &mut attrs,
                &mut effects,
                &mut events,
            )
            .unwrap();
        events.clear();
        runner.tick_into(
            0.55,
            false,
            &reg,
            &mut tags,
            &mut attrs,
            &mut effects,
            &mut events,
        );
        assert!(events
            .iter()
            .any(|e| matches!(e, AbilityExecutionEvent::DeliverPayload { .. })));

        // Moving interrupts the stationary channel cleanly!
        events.clear();
        runner.tick_into(
            0.1,
            true,
            &reg,
            &mut tags,
            &mut attrs,
            &mut effects,
            &mut events,
        );
        assert!(events
            .iter()
            .any(|e| matches!(e, AbilityExecutionEvent::Interrupted { .. })));
    }
}
