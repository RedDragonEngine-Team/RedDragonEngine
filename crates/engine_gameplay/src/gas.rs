//! Modular Gameplay Core Plugins: Attributes, Gameplay Effects/Status & Ability System (GAS) (`engine_gameplay::gas`).
//!
//! Each subsystem is completely optional, data-driven, and decoupled from specific genres:
//! - `AttributeSet`: arbitrary project-defined stats, clamping, regen/decay, modifiers, derived formulas with cycle detection
//! - `EffectContainer`: Instant/Timed/Infinite/Periodic effects, stacking policies, immunity tags
//! - `AbilitySystemComponent`: 12-stage GAS lifecycle, attribute/charge costs, individual & global cooldowns, tag gating

use crate::foundation::{
    evaluate_modifiers, GameplayTagContainer, GameplayTagRegistry, Modifier, ModifierOp,
    ModifierStackPolicy, TagId,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

// ============================================================================
// 1. ATTRIBUTES & STATS PLUGIN (§28-§31)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AttributeDef {
    pub id: String,
    pub base_value: f32,
    pub min_value: f32,
    pub max_value: f32,
    /// Passive regeneration (positive) or decay (negative) per second.
    pub regen_per_sec: f32,
}

/// Optional linear derived formula: `target = offset + sum(dep_attr * weight)`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DerivedAttributeFormula {
    pub target_attr: String,
    pub offset: f32,
    pub terms: Vec<(String, f32)>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AttributeChangeEvent {
    pub attribute_id: String,
    pub old_value: f32,
    pub new_value: f32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AttributeSet {
    pub defs: BTreeMap<String, AttributeDef>,
    pub modifiers: HashMap<String, Vec<Modifier>>,
    pub derived_formulas: BTreeMap<String, DerivedAttributeFormula>,
    pub current_values: HashMap<String, f32>,
}

impl AttributeSet {
    pub fn define(&mut self, def: AttributeDef) {
        let clamped = def.base_value.clamp(def.min_value, def.max_value);
        let id = def.id.clone();
        self.defs.insert(id.clone(), def);
        self.current_values.insert(id, clamped);
    }

    /// Registers a derived formula after verifying it introduces NO circular dependency (§29).
    pub fn define_derived(&mut self, formula: DerivedAttributeFormula) -> Result<(), String> {
        let mut temp = self.derived_formulas.clone();
        temp.insert(formula.target_attr.clone(), formula.clone());
        // DFS cycle check
        for start in temp.keys() {
            let mut visited = HashSet::new();
            let mut stack = vec![start.as_str()];
            while let Some(cur) = stack.pop() {
                if !visited.insert(cur) {
                    continue;
                }
                if let Some(f) = temp.get(cur) {
                    for (dep, _) in &f.terms {
                        if dep == start {
                            return Err(format!(
                                "Circular derived attribute dependency detected involving '{}'",
                                start
                            ));
                        }
                        stack.push(dep.as_str());
                    }
                }
            }
        }
        self.derived_formulas.insert(formula.target_attr.clone(), formula);
        self.recalculate_all();
        Ok(())
    }

    pub fn get(&self, id: &str) -> Option<f32> {
        self.current_values.get(id).copied()
    }

    pub fn set_base(&mut self, id: &str, new_base: f32) -> Option<AttributeChangeEvent> {
        let old = self.current_values.get(id).copied();
        let clamped_base = {
            let def = self.defs.get_mut(id)?;
            def.base_value = new_base.clamp(def.min_value, def.max_value);
            def.base_value
        };
        let old = old.unwrap_or(clamped_base);
        self.recalculate_all();
        let new_val = self.current_values.get(id).copied().unwrap_or(clamped_base);
        if (new_val - old).abs() > 1e-5 {
            Some(AttributeChangeEvent {
                attribute_id: id.to_string(),
                old_value: old,
                new_value: new_val,
            })
        } else {
            None
        }
    }

    pub fn modify_base(&mut self, id: &str, delta: f32) -> Option<AttributeChangeEvent> {
        let cur_base = self.defs.get(id)?.base_value;
        self.set_base(id, cur_base + delta)
    }

    pub fn add_modifier(&mut self, attr_id: &str, modifier: Modifier) {
        let list = self.modifiers.entry(attr_id.to_string()).or_default();
        match modifier.stack_policy {
            ModifierStackPolicy::Replace => {
                list.retain(|m| m.id != modifier.id);
                list.push(modifier);
            }
            ModifierStackPolicy::RefreshDuration => {
                if let Some(existing) = list.iter_mut().find(|m| m.id == modifier.id) {
                    existing.remaining_seconds = modifier.remaining_seconds;
                } else {
                    list.push(modifier);
                }
            }
            ModifierStackPolicy::StrongestWins => {
                if let Some(existing) = list.iter_mut().find(|m| m.id == modifier.id) {
                    if modifier.magnitude.abs() > existing.magnitude.abs() {
                        *existing = modifier;
                    }
                } else {
                    list.push(modifier);
                }
            }
            ModifierStackPolicy::Stack => list.push(modifier),
        }
        self.recalculate_all();
    }

    pub fn remove_modifiers_by_source(&mut self, source_id: &str) {
        for list in self.modifiers.values_mut() {
            list.retain(|m| m.source_id != source_id);
        }
        self.recalculate_all();
    }

    /// Evaluates all base + modifier + derived values deterministically.
    pub fn recalculate_all(&mut self) {
        for (id, def) in &self.defs {
            let mods = self.modifiers.get(id).map(Vec::as_slice).unwrap_or(&[]);
            let val = evaluate_modifiers(def.base_value, mods).clamp(def.min_value, def.max_value);
            self.current_values.insert(id.clone(), val);
        }
        // Two passes handle chained derived attributes cleanly (cycle-free guaranteed)
        for _ in 0..2 {
            for (target, formula) in &self.derived_formulas {
                let mut sum = formula.offset;
                for (dep, w) in &formula.terms {
                    sum += self.current_values.get(dep).copied().unwrap_or(0.0) * *w;
                }
                let mods = self.modifiers.get(target).map(Vec::as_slice).unwrap_or(&[]);
                let mut val = evaluate_modifiers(sum, mods);
                if let Some(def) = self.defs.get(target) {
                    val = val.clamp(def.min_value, def.max_value);
                }
                self.current_values.insert(target.clone(), val);
            }
        }
    }

    /// Advances passive regen/decay and expires temporary modifiers.
    pub fn tick(&mut self, dt: f32) -> Vec<AttributeChangeEvent> {
        let mut events = Vec::new();
        let mut dirty = false;

        for list in self.modifiers.values_mut() {
            let before = list.len();
            list.retain_mut(|m| match &mut m.remaining_seconds {
                Some(rem) => {
                    *rem -= dt;
                    *rem > 0.0
                }
                None => true,
            });
            if list.len() != before {
                dirty = true;
            }
        }

        let regen_ids: Vec<(String, f32)> = self
            .defs
            .iter()
            .filter(|(_, d)| d.regen_per_sec.abs() > 1e-6)
            .map(|(id, d)| (id.clone(), d.regen_per_sec * dt))
            .collect();

        for (id, delta) in regen_ids {
            if let Some(ev) = self.modify_base(&id, delta) {
                events.push(ev);
            }
        }

        if dirty {
            self.recalculate_all();
        }
        events
    }
}

// ============================================================================
// 2. GAMEPLAY EFFECTS & STATUS PLUGIN (§39-§41)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum EffectDuration {
    Instant,
    Timed { duration_sec: f32, period_sec: Option<f32> },
    Infinite { period_sec: Option<f32> },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EffectStackingPolicy {
    Independent,
    RefreshDuration { max_stacks: u32 },
    ExtendDuration { max_stacks: u32 },
    Replace,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameplayEffectDef {
    pub id: String,
    pub duration: EffectDuration,
    pub stacking: EffectStackingPolicy,
    /// Instant or periodic base attribute deltas (`(attr_id, delta)`).
    pub base_deltas: Vec<(String, f32)>,
    /// Ongoing modifiers active for the duration of the effect (`(attr_id, op, magnitude)`).
    pub ongoing_modifiers: Vec<(String, ModifierOp, f32)>,
    /// Dynamic tags granted while active.
    pub granted_tags: Vec<TagId>,
    /// If target has any of these tags, the effect is blocked (immunity).
    pub immunity_tags: Vec<TagId>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActiveEffect {
    pub def: GameplayEffectDef,
    pub stacks: u32,
    pub remaining_sec: Option<f32>,
    pub period_accum: f32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct EffectContainer {
    pub active: Vec<ActiveEffect>,
}

impl EffectContainer {
    /// Applies a `GameplayEffectDef` respecting immunity tags & stacking rules.
    pub fn apply(
        &mut self,
        def: GameplayEffectDef,
        tag_reg: &GameplayTagRegistry,
        tags: &mut GameplayTagContainer,
        attrs: &mut AttributeSet,
    ) -> bool {
        if !def.immunity_tags.is_empty() && tags.matches_any(tag_reg, &def.immunity_tags) {
            return false;
        }

        match def.duration {
            EffectDuration::Instant => {
                for (attr, delta) in &def.base_deltas {
                    attrs.modify_base(attr, *delta);
                }
                true
            }
            EffectDuration::Timed { .. } | EffectDuration::Infinite { .. } => {
                let rem = match def.duration {
                    EffectDuration::Timed { duration_sec, .. } => Some(duration_sec),
                    _ => None,
                };
                if let Some(existing) = self.active.iter_mut().find(|e| e.def.id == def.id) {
                    match def.stacking {
                        EffectStackingPolicy::RefreshDuration { max_stacks } => {
                            existing.remaining_sec = rem;
                            if existing.stacks < max_stacks {
                                existing.stacks += 1;
                            }
                            return true;
                        }
                        EffectStackingPolicy::ExtendDuration { max_stacks } => {
                            if let (Some(cur), Some(add)) = (&mut existing.remaining_sec, rem) {
                                *cur += add;
                            }
                            if existing.stacks < max_stacks {
                                existing.stacks += 1;
                            }
                            return true;
                        }
                        EffectStackingPolicy::Replace => {
                            let old_id = existing.def.id.clone();
                            self.remove_effect(&old_id, tags, attrs);
                        }
                        EffectStackingPolicy::Independent => {}
                    }
                }

                // Grant tags & ongoing modifiers
                let source_key = format!("effect::{}", def.id);
                for &t in &def.granted_tags {
                    tags.add_tag(t);
                }
                for (i, (attr, op, mag)) in def.ongoing_modifiers.iter().enumerate() {
                    attrs.add_modifier(
                        attr,
                        Modifier {
                            id: format!("{}::{}", def.id, i),
                            source_id: source_key.clone(),
                            op: *op,
                            magnitude: *mag,
                            priority: 0,
                            remaining_seconds: None,
                            stack_policy: ModifierStackPolicy::Stack,
                        },
                    );
                }
                self.active.push(ActiveEffect {
                    def,
                    stacks: 1,
                    remaining_sec: rem,
                    period_accum: 0.0,
                });
                true
            }
        }
    }

    pub fn remove_effect(
        &mut self,
        effect_id: &str,
        tags: &mut GameplayTagContainer,
        attrs: &mut AttributeSet,
    ) {
        let mut removed = Vec::new();
        self.active.retain(|e| {
            if e.def.id == effect_id {
                removed.push(e.clone());
                false
            } else {
                true
            }
        });
        for e in removed {
            for &t in &e.def.granted_tags {
                tags.remove_tag(t);
            }
            attrs.remove_modifiers_by_source(&format!("effect::{}", e.def.id));
        }
    }

    /// Ticks periodic effects (e.g. Poison/Burn/Regen) and cleans up expired effects.
    pub fn tick(&mut self, dt: f32, tags: &mut GameplayTagContainer, attrs: &mut AttributeSet) {
        let mut expired_ids = Vec::new();
        for eff in &mut self.active {
            let period = match eff.def.duration {
                EffectDuration::Timed { period_sec, .. } => period_sec,
                EffectDuration::Infinite { period_sec } => period_sec,
                EffectDuration::Instant => None,
            };
            if let Some(p) = period {
                if p > 0.0 {
                    eff.period_accum += dt;
                    while eff.period_accum >= p {
                        eff.period_accum -= p;
                        for (attr, delta) in &eff.def.base_deltas {
                            attrs.modify_base(attr, *delta * eff.stacks as f32);
                        }
                    }
                }
            }
            if let Some(rem) = &mut eff.remaining_sec {
                *rem -= dt;
                if *rem <= 0.0 {
                    expired_ids.push(eff.def.id.clone());
                }
            }
        }
        for id in expired_ids {
            self.remove_effect(&id, tags, attrs);
        }
    }
}

// ============================================================================
// 3. ABILITY SYSTEM PLUGIN (GAS — 12-STAGE LIFECYCLE) (§32-§38)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AbilityLifecyclePhase {
    Request,
    Validate,
    CanActivate,
    AcquireTarget,
    ReserveResources,
    Activate,
    Execute,
    Commit,
    Complete,
    Cancel,
    Interrupt,
    Cleanup,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AbilityCost {
    pub attribute_id: String,
    pub amount: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AbilityDefinition {
    pub id: String,
    pub name: String,
    pub cooldown_sec: f32,
    pub global_cooldown_sec: f32,
    pub max_charges: u32,
    pub costs: Vec<AbilityCost>,
    pub required_tags: Vec<TagId>,
    pub blocking_tags: Vec<TagId>,
    pub activation_tags: Vec<TagId>,
    pub effects_on_self: Vec<GameplayEffectDef>,
    pub effects_on_target: Vec<GameplayEffectDef>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AbilityActivationResult {
    pub ability_id: String,
    pub succeeded: bool,
    pub phases_traversed: Vec<AbilityLifecyclePhase>,
    pub failure_reason: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AbilitySystemComponent {
    pub granted_abilities: BTreeMap<String, AbilityDefinition>,
    pub cooldowns: HashMap<String, f32>,
    pub charges: HashMap<String, u32>,
    pub global_cooldown_remaining: f32,
}

impl AbilitySystemComponent {
    pub fn grant_ability(&mut self, def: AbilityDefinition) {
        let id = def.id.clone();
        let max_c = def.max_charges.max(1);
        self.charges.entry(id.clone()).or_insert(max_c);
        self.granted_abilities.insert(id, def);
    }

    pub fn revoke_ability(&mut self, ability_id: &str) {
        self.granted_abilities.remove(ability_id);
        self.cooldowns.remove(ability_id);
        self.charges.remove(ability_id);
    }

    pub fn tick(&mut self, dt: f32) {
        self.global_cooldown_remaining = (self.global_cooldown_remaining - dt).max(0.0);
        self.cooldowns.retain(|id, rem| {
            *rem -= dt;
            if *rem <= 0.0 {
                if let Some(def) = self.granted_abilities.get(id) {
                    let c = self.charges.entry(id.clone()).or_insert(1);
                    if *c < def.max_charges.max(1) {
                        *c += 1;
                    }
                }
                false
            } else {
                true
            }
        });
    }

    /// Executes the full 12-stage GAS lifecycle (`Request -> ... -> Commit -> Complete -> Cleanup`).
    pub fn try_activate(
        &mut self,
        ability_id: &str,
        tag_reg: &GameplayTagRegistry,
        actor_tags: &mut GameplayTagContainer,
        actor_attrs: &mut AttributeSet,
        actor_effects: &mut EffectContainer,
        mut target: Option<(&mut GameplayTagContainer, &mut AttributeSet, &mut EffectContainer)>,
    ) -> AbilityActivationResult {
        let mut phases = vec![AbilityLifecyclePhase::Request, AbilityLifecyclePhase::Validate];
        let Some(def) = self.granted_abilities.get(ability_id).cloned() else {
            return AbilityActivationResult {
                ability_id: ability_id.into(),
                succeeded: false,
                phases_traversed: phases,
                failure_reason: Some(format!("Ability '{}' is not granted", ability_id)),
            };
        };

        phases.push(AbilityLifecyclePhase::CanActivate);
        if self.global_cooldown_remaining > 0.0 {
            return AbilityActivationResult {
                ability_id: def.id,
                succeeded: false,
                phases_traversed: phases,
                failure_reason: Some("Global cooldown active".into()),
            };
        }
        let cur_charges = self.charges.get(ability_id).copied().unwrap_or(1);
        if cur_charges == 0 || self.cooldowns.get(ability_id).copied().unwrap_or(0.0) > 0.0 && def.max_charges <= 1 {
            return AbilityActivationResult {
                ability_id: def.id,
                succeeded: false,
                phases_traversed: phases,
                failure_reason: Some("Ability on cooldown or out of charges".into()),
            };
        }
        if !def.required_tags.is_empty() && !actor_tags.matches_all(tag_reg, &def.required_tags) {
            return AbilityActivationResult {
                ability_id: def.id,
                succeeded: false,
                phases_traversed: phases,
                failure_reason: Some("Missing required tags".into()),
            };
        }
        if !def.blocking_tags.is_empty() && actor_tags.matches_any(tag_reg, &def.blocking_tags) {
            return AbilityActivationResult {
                ability_id: def.id,
                succeeded: false,
                phases_traversed: phases,
                failure_reason: Some("Blocked by active tag".into()),
            };
        }
        for cost in &def.costs {
            let have = actor_attrs.get(&cost.attribute_id).unwrap_or(0.0);
            if have < cost.amount {
                return AbilityActivationResult {
                    ability_id: def.id,
                    succeeded: false,
                    phases_traversed: phases,
                    failure_reason: Some(format!(
                        "Insufficient '{}' (need {}, have {})",
                        cost.attribute_id, cost.amount, have
                    )),
                };
            }
        }

        phases.push(AbilityLifecyclePhase::AcquireTarget);
        phases.push(AbilityLifecyclePhase::ReserveResources);
        for cost in &def.costs {
            actor_attrs.modify_base(&cost.attribute_id, -cost.amount);
        }
        if let Some(c) = self.charges.get_mut(&def.id) {
            *c = c.saturating_sub(1);
        }

        phases.push(AbilityLifecyclePhase::Activate);
        for &t in &def.activation_tags {
            actor_tags.add_tag(t);
        }

        phases.push(AbilityLifecyclePhase::Execute);
        for eff in &def.effects_on_self {
            actor_effects.apply(eff.clone(), tag_reg, actor_tags, actor_attrs);
        }
        if let Some((t_tags, t_attrs, t_effects)) = target.as_mut() {
            for eff in &def.effects_on_target {
                t_effects.apply(eff.clone(), tag_reg, t_tags, t_attrs);
            }
        }

        phases.push(AbilityLifecyclePhase::Commit);
        if def.cooldown_sec > 0.0 {
            self.cooldowns.insert(def.id.clone(), def.cooldown_sec);
        }
        if def.global_cooldown_sec > 0.0 {
            self.global_cooldown_remaining = def.global_cooldown_sec;
        }

        phases.push(AbilityLifecyclePhase::Complete);
        phases.push(AbilityLifecyclePhase::Cleanup);
        for &t in &def.activation_tags {
            actor_tags.remove_tag(t);
        }

        AbilityActivationResult {
            ability_id: def.id,
            succeeded: true,
            phases_traversed: phases,
            failure_reason: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_derived_attributes_and_cycle_detection() {
        let mut attrs = AttributeSet::default();
        attrs.define(AttributeDef {
            id: "Strength".into(),
            base_value: 15.0,
            min_value: 0.0,
            max_value: 100.0,
            regen_per_sec: 0.0,
        });
        attrs.define(AttributeDef {
            id: "CarryWeight".into(),
            base_value: 0.0,
            min_value: 0.0,
            max_value: 500.0,
            regen_per_sec: 0.0,
        });
        attrs
            .define_derived(DerivedAttributeFormula {
                target_attr: "CarryWeight".into(),
                offset: 20.0,
                terms: vec![("Strength".into(), 5.0)],
            })
            .unwrap();
        assert!((attrs.get("CarryWeight").unwrap() - 95.0).abs() < 1e-4);

        // Circular formula Strength -> CarryWeight -> Strength must be rejected!
        assert!(attrs
            .define_derived(DerivedAttributeFormula {
                target_attr: "Strength".into(),
                offset: 0.0,
                terms: vec![("CarryWeight".into(), 0.1)],
            })
            .is_err());
    }

    #[test]
    fn test_gas_ability_costs_cooldowns_blocking_tags_and_periodic_effects() {
        let mut reg = GameplayTagRegistry::new();
        let t_stunned = reg.register("Character.State.Stunned");
        let t_burning = reg.register("Status.Burning");
        let t_immune_fire = reg.register("Immunity.Fire");

        let mut actor_attrs = AttributeSet::default();
        actor_attrs.define(AttributeDef {
            id: "Mana".into(),
            base_value: 30.0,
            min_value: 0.0,
            max_value: 100.0,
            regen_per_sec: 0.0,
        });
        let mut target_attrs = AttributeSet::default();
        target_attrs.define(AttributeDef {
            id: "Health".into(),
            base_value: 100.0,
            min_value: 0.0,
            max_value: 100.0,
            regen_per_sec: 0.0,
        });

        let mut actor_tags = GameplayTagContainer::default();
        let mut target_tags = GameplayTagContainer::default();
        let mut actor_eff = EffectContainer::default();
        let mut target_eff = EffectContainer::default();

        let mut asc = AbilitySystemComponent::default();
        asc.grant_ability(AbilityDefinition {
            id: "fireball".into(),
            name: "Fireball".into(),
            cooldown_sec: 2.0,
            global_cooldown_sec: 0.5,
            max_charges: 1,
            costs: vec![AbilityCost {
                attribute_id: "Mana".into(),
                amount: 20.0,
            }],
            required_tags: vec![],
            blocking_tags: vec![t_stunned],
            activation_tags: vec![],
            effects_on_self: vec![],
            effects_on_target: vec![GameplayEffectDef {
                id: "burn_dot".into(),
                duration: EffectDuration::Timed {
                    duration_sec: 3.0,
                    period_sec: Some(1.0),
                },
                stacking: EffectStackingPolicy::RefreshDuration { max_stacks: 3 },
                base_deltas: vec![("Health".into(), -10.0)],
                ongoing_modifiers: vec![],
                granted_tags: vec![t_burning],
                immunity_tags: vec![t_immune_fire],
            }],
        });

        // Blocked while stunned
        actor_tags.add_tag(t_stunned);
        let r0 = asc.try_activate(
            "fireball",
            &reg,
            &mut actor_tags,
            &mut actor_attrs,
            &mut actor_eff,
            Some((&mut target_tags, &mut target_attrs, &mut target_eff)),
        );
        assert!(!r0.succeeded);
        actor_tags.remove_tag(t_stunned);

        // Succeeds when not stunned
        let r1 = asc.try_activate(
            "fireball",
            &reg,
            &mut actor_tags,
            &mut actor_attrs,
            &mut actor_eff,
            Some((&mut target_tags, &mut target_attrs, &mut target_eff)),
        );
        assert!(r1.succeeded);
        assert!((actor_attrs.get("Mana").unwrap() - 10.0).abs() < 1e-4);
        assert!(target_tags.has_exact(t_burning));

        // 2 seconds of burn -> -20 HP
        target_eff.tick(2.1, &mut target_tags, &mut target_attrs);
        assert!((target_attrs.get("Health").unwrap() - 80.0).abs() < 1e-4);

        // Cooldown blocks immediate recast
        let r2 = asc.try_activate(
            "fireball",
            &reg,
            &mut actor_tags,
            &mut actor_attrs,
            &mut actor_eff,
            None,
        );
        assert!(!r2.succeeded);
    }
}
