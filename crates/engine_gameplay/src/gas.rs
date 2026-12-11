//! Modular Gameplay Core: Generic Configurable Attributes, Gameplay Effects & GAS Foundation (`engine_gameplay::gas`).
//!
//! Zero game-specific hardcoding (`§1`, `§3`):
//! - `AttributeSet`: arbitrary data-driven attributes (Health, Stamina, Mana, Energy, Strength, Defense,
//!   Speed, Resistances, Experience, plus any custom project attributes), dynamic attribute clamping
//!   (e.g. `Health <= MaxHealth`), linear & non-linear derived formulas with topological cycle-checked evaluation,
//!   zero-allocation dirty-flagged `tick_into`, and full `AttributeChangeEvent` emission.
//! - `EffectContainer`: Instant, Temporary (`Timed`), Permanent (`Infinite`), and Periodic effects;
//!   stack-scaled ongoing modifiers, refresh/extend/replace/independent stacking, hierarchical `TagQuery`
//!   immunities & conditional application/removal, resistance scaling, priority ordering, and tag dispel.
//! - `AbilitySystemComponent`: 12-stage GAS lifecycle, multi-resource costs, charges, individual & global cooldowns,
//!   tag gating, and active multi-phase ability execution integration.

use crate::foundation::{
    evaluate_modifiers, GameplayTagContainer, GameplayTagRegistry, Modifier, ModifierOp,
    ModifierStackPolicy, TagId, TagQuery, TagQuerySpec,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

// ============================================================================
// 1. GENERIC CONFIGURABLE ATTRIBUTE SYSTEM (§1)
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

impl Default for AttributeDef {
    fn default() -> Self {
        Self {
            id: String::new(),
            base_value: 0.0,
            min_value: 0.0,
            max_value: 100.0,
            regen_per_sec: 0.0,
        }
    }
}

/// Optional linear derived formula: `target = offset + sum(dep_attr * weight)`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DerivedAttributeFormula {
    pub target_attr: String,
    pub offset: f32,
    pub terms: Vec<(String, f32)>,
}

/// Rich configurable non-linear or multi-dependency formula expression (`§1`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum AttributeFormulaExpr {
    /// `offset + sum(attr_i * weight_i)`
    Linear {
        offset: f32,
        terms: Vec<(String, f32)>,
    },
    /// `base_offset + scale * (attr_a * attr_b)`
    Product {
        base_offset: f32,
        scale: f32,
        attr_a: String,
        attr_b: String,
    },
    /// `scale * (numerator / max(denominator, epsilon))`
    Ratio {
        scale: f32,
        numerator: String,
        denominator: String,
        fallback: f32,
    },
    /// `offset + scale * (max(attr, 0.0) ^ exponent)`
    Power {
        offset: f32,
        scale: f32,
        attr: String,
        exponent: f32,
    },
    /// Piecewise linear curve lookup (e.g. diminishing returns or level scaling).
    Curve2D {
        input_attr: String,
        points: Vec<[f32; 2]>,
    },
}

impl AttributeFormulaExpr {
    pub fn dependencies(&self) -> Vec<&str> {
        match self {
            Self::Linear { terms, .. } => terms.iter().map(|(k, _)| k.as_str()).collect(),
            Self::Product { attr_a, attr_b, .. } => vec![attr_a.as_str(), attr_b.as_str()],
            Self::Ratio {
                numerator,
                denominator,
                ..
            } => vec![numerator.as_str(), denominator.as_str()],
            Self::Power { attr, .. } => vec![attr.as_str()],
            Self::Curve2D { input_attr, .. } => vec![input_attr.as_str()],
        }
    }

    pub fn evaluate(&self, values: &HashMap<String, f32>) -> f32 {
        match self {
            Self::Linear { offset, terms } => {
                let mut sum = *offset;
                for (dep, w) in terms {
                    sum += values.get(dep).copied().unwrap_or(0.0) * *w;
                }
                sum
            }
            Self::Product {
                base_offset,
                scale,
                attr_a,
                attr_b,
            } => {
                let a = values.get(attr_a).copied().unwrap_or(0.0);
                let b = values.get(attr_b).copied().unwrap_or(0.0);
                *base_offset + *scale * (a * b)
            }
            Self::Ratio {
                scale,
                numerator,
                denominator,
                fallback,
            } => {
                let num = values.get(numerator).copied().unwrap_or(0.0);
                let den = values.get(denominator).copied().unwrap_or(0.0);
                if den.abs() <= 1e-6 {
                    *fallback
                } else {
                    *scale * (num / den)
                }
            }
            Self::Power {
                offset,
                scale,
                attr,
                exponent,
            } => {
                let v = values.get(attr).copied().unwrap_or(0.0).max(0.0);
                *offset + *scale * v.powf(*exponent)
            }
            Self::Curve2D { input_attr, points } => {
                let x = values.get(input_attr).copied().unwrap_or(0.0);
                if points.is_empty() {
                    return 0.0;
                }
                if x <= points[0][0] {
                    return points[0][1];
                }
                for w in points.windows(2) {
                    if x <= w[1][0] {
                        let span = (w[1][0] - w[0][0]).max(1e-6);
                        let t = ((x - w[0][0]) / span).clamp(0.0, 1.0);
                        return w[0][1] + (w[1][1] - w[0][1]) * t;
                    }
                }
                points.last().map(|p| p[1]).unwrap_or(0.0)
            }
        }
    }
}

/// JSON-serializable data asset for defining an entire project/archetype attribute schema (`Content/Data/attributes.json`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AttributeSchemaAsset {
    #[serde(default = "default_schema_v1")]
    pub schema_version: u32,
    pub schema_id: String,
    #[serde(default)]
    pub attributes: Vec<AttributeDef>,
    /// Optional dynamic upper-bound bindings `(attr_id, max_attr_id)` such as `("Health", "MaxHealth")`.
    #[serde(default)]
    pub dynamic_max_bindings: Vec<(String, String)>,
    #[serde(default)]
    pub derived_formulas: Vec<DerivedAttributeFormula>,
    #[serde(default)]
    pub expression_formulas: Vec<(String, AttributeFormulaExpr)>,
}

fn default_schema_v1() -> u32 {
    1
}

impl AttributeSchemaAsset {
    /// Engine-generic template providing configurable RPG/Action/Shooter/Survival base attributes
    /// without hardcoding any game logic. Projects may add, remove, or rename any attribute.
    pub fn standard_universal_template() -> Self {
        Self {
            schema_version: 1,
            schema_id: "universal.character.default".into(),
            attributes: vec![
                AttributeDef {
                    id: "MaxHealth".into(),
                    base_value: 100.0,
                    min_value: 1.0,
                    max_value: 100_000.0,
                    regen_per_sec: 0.0,
                },
                AttributeDef {
                    id: "Health".into(),
                    base_value: 100.0,
                    min_value: 0.0,
                    max_value: 100_000.0,
                    regen_per_sec: 0.0,
                },
                AttributeDef {
                    id: "MaxStamina".into(),
                    base_value: 100.0,
                    min_value: 0.0,
                    max_value: 10_000.0,
                    regen_per_sec: 0.0,
                },
                AttributeDef {
                    id: "Stamina".into(),
                    base_value: 100.0,
                    min_value: 0.0,
                    max_value: 10_000.0,
                    regen_per_sec: 14.0,
                },
                AttributeDef {
                    id: "MaxMana".into(),
                    base_value: 100.0,
                    min_value: 0.0,
                    max_value: 10_000.0,
                    regen_per_sec: 0.0,
                },
                AttributeDef {
                    id: "Mana".into(),
                    base_value: 100.0,
                    min_value: 0.0,
                    max_value: 10_000.0,
                    regen_per_sec: 3.0,
                },
                AttributeDef {
                    id: "MaxEnergy".into(),
                    base_value: 100.0,
                    min_value: 0.0,
                    max_value: 10_000.0,
                    regen_per_sec: 0.0,
                },
                AttributeDef {
                    id: "Energy".into(),
                    base_value: 100.0,
                    min_value: 0.0,
                    max_value: 10_000.0,
                    regen_per_sec: 4.0,
                },
                AttributeDef {
                    id: "Strength".into(),
                    base_value: 15.0,
                    min_value: 0.0,
                    max_value: 10_000.0,
                    regen_per_sec: 0.0,
                },
                AttributeDef {
                    id: "Defense".into(),
                    base_value: 10.0,
                    min_value: 0.0,
                    max_value: 10_000.0,
                    regen_per_sec: 0.0,
                },
                AttributeDef {
                    id: "Speed".into(),
                    base_value: 5.5,
                    min_value: 0.0,
                    max_value: 100.0,
                    regen_per_sec: 0.0,
                },
                AttributeDef {
                    id: "PhysicalResistance".into(),
                    base_value: 0.0,
                    min_value: -1.0,
                    max_value: 0.95,
                    regen_per_sec: 0.0,
                },
                AttributeDef {
                    id: "EnergyResistance".into(),
                    base_value: 0.0,
                    min_value: -1.0,
                    max_value: 0.95,
                    regen_per_sec: 0.0,
                },
                AttributeDef {
                    id: "ElementalResistance".into(),
                    base_value: 0.0,
                    min_value: -1.0,
                    max_value: 0.95,
                    regen_per_sec: 0.0,
                },
                AttributeDef {
                    id: "Experience".into(),
                    base_value: 0.0,
                    min_value: 0.0,
                    max_value: 1_000_000_000.0,
                    regen_per_sec: 0.0,
                },
                AttributeDef {
                    id: "AttackPower".into(),
                    base_value: 0.0,
                    min_value: 0.0,
                    max_value: 100_000.0,
                    regen_per_sec: 0.0,
                },
            ],
            dynamic_max_bindings: vec![
                ("Health".into(), "MaxHealth".into()),
                ("Stamina".into(), "MaxStamina".into()),
                ("Mana".into(), "MaxMana".into()),
                ("Energy".into(), "MaxEnergy".into()),
            ],
            derived_formulas: vec![DerivedAttributeFormula {
                target_attr: "AttackPower".into(),
                offset: 5.0,
                terms: vec![("Strength".into(), 1.5)],
            }],
            expression_formulas: Vec::new(),
        }
    }

    pub fn build_attribute_set(&self) -> Result<AttributeSet, String> {
        let mut set = AttributeSet::default();
        for def in &self.attributes {
            set.define(def.clone());
        }
        for (attr, max_attr) in &self.dynamic_max_bindings {
            set.bind_dynamic_max(attr.clone(), max_attr.clone());
        }
        for f in &self.derived_formulas {
            set.define_derived(f.clone())?;
        }
        for (target, expr) in &self.expression_formulas {
            set.define_expression_formula(target.clone(), expr.clone())?;
        }
        Ok(set)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AttributeChangeEvent {
    pub attribute_id: String,
    pub old_value: f32,
    pub new_value: f32,
}

impl AttributeChangeEvent {
    #[inline]
    pub fn delta(&self) -> f32 {
        self.new_value - self.old_value
    }

    #[inline]
    pub fn depleted_to_zero(&self) -> bool {
        self.old_value > 1e-5 && self.new_value <= 1e-5
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AttributeSet {
    pub defs: BTreeMap<String, AttributeDef>,
    pub modifiers: HashMap<String, Vec<Modifier>>,
    pub derived_formulas: BTreeMap<String, DerivedAttributeFormula>,
    #[serde(default)]
    pub expression_formulas: BTreeMap<String, AttributeFormulaExpr>,
    #[serde(default)]
    pub dynamic_max_bindings: HashMap<String, String>,
    pub current_values: HashMap<String, f32>,
    #[serde(default)]
    derived_order: Vec<String>,
    #[serde(default)]
    has_regen_attrs: bool,
    #[serde(default)]
    has_timed_modifiers: bool,
    #[serde(default)]
    pending_events: Vec<AttributeChangeEvent>,
}

impl AttributeSet {
    pub fn from_template() -> Self {
        AttributeSchemaAsset::standard_universal_template()
            .build_attribute_set()
            .unwrap_or_default()
    }

    pub fn define(&mut self, def: AttributeDef) {
        if def.regen_per_sec.abs() > 1e-6 {
            self.has_regen_attrs = true;
        }
        let max_bound = self.effective_max_for(&def.id, def.max_value);
        let clamped = def.base_value.clamp(def.min_value, max_bound);
        let id = def.id.clone();
        self.defs.insert(id.clone(), def);
        self.current_values.insert(id, clamped);
    }

    /// Dynamically clamps `attr_id`'s upper bound to the live evaluated value of `max_attr_id`
    /// (e.g. `Health` clamped to `MaxHealth`).
    pub fn bind_dynamic_max(&mut self, attr_id: impl Into<String>, max_attr_id: impl Into<String>) {
        self.dynamic_max_bindings
            .insert(attr_id.into(), max_attr_id.into());
        self.recalculate_all();
    }

    #[inline]
    fn effective_max_for(&self, id: &str, static_max: f32) -> f32 {
        if let Some(max_attr) = self.dynamic_max_bindings.get(id) {
            if let Some(&dyn_max) = self.current_values.get(max_attr) {
                return dyn_max.min(static_max);
            }
        }
        static_max
    }

    fn rebuild_topological_order(&mut self) -> Result<(), String> {
        let mut all_targets: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (t, f) in &self.derived_formulas {
            all_targets.insert(t.clone(), f.terms.iter().map(|(d, _)| d.clone()).collect());
        }
        for (t, expr) in &self.expression_formulas {
            all_targets.insert(
                t.clone(),
                expr.dependencies().into_iter().map(String::from).collect(),
            );
        }

        // Kahn / DFS cycle detection + topological order
        #[derive(Clone, Copy, PartialEq, Eq)]
        enum VisitState {
            Visiting,
            Visited,
        }
        let mut state: HashMap<String, VisitState> = HashMap::with_capacity(all_targets.len());
        let mut order = Vec::with_capacity(all_targets.len());

        fn dfs(
            node: &str,
            graph: &BTreeMap<String, Vec<String>>,
            state: &mut HashMap<String, VisitState>,
            order: &mut Vec<String>,
        ) -> Result<(), String> {
            if let Some(&st) = state.get(node) {
                return match st {
                    VisitState::Visiting => Err(format!(
                        "Circular derived attribute dependency detected involving '{}'",
                        node
                    )),
                    VisitState::Visited => Ok(()),
                };
            }
            state.insert(node.to_string(), VisitState::Visiting);
            if let Some(deps) = graph.get(node) {
                for dep in deps {
                    if dep == node {
                        return Err(format!(
                            "Self-referential derived attribute '{}' detected",
                            node
                        ));
                    }
                    if graph.contains_key(dep) {
                        dfs(dep, graph, state, order)?;
                    } else if state.get(dep) == Some(&VisitState::Visiting) {
                        return Err(format!(
                            "Circular derived attribute dependency detected involving '{}'",
                            dep
                        ));
                    }
                }
            }
            state.insert(node.to_string(), VisitState::Visited);
            order.push(node.to_string());
            Ok(())
        }

        for target in all_targets.keys() {
            dfs(target, &all_targets, &mut state, &mut order)?;
        }
        self.derived_order = order;
        Ok(())
    }

    /// Registers a linear derived formula after verifying it introduces NO circular dependency (`§1`).
    pub fn define_derived(&mut self, formula: DerivedAttributeFormula) -> Result<(), String> {
        let target = formula.target_attr.clone();
        let prev = self.derived_formulas.insert(target.clone(), formula);
        if let Err(e) = self.rebuild_topological_order() {
            if let Some(old) = prev {
                self.derived_formulas.insert(target, old);
            } else {
                self.derived_formulas.remove(&target);
            }
            let _ = self.rebuild_topological_order();
            return Err(e);
        }
        self.recalculate_all();
        Ok(())
    }

    /// Registers a configurable non-linear / curve derived formula (`§1`).
    pub fn define_expression_formula(
        &mut self,
        target_attr: impl Into<String>,
        expr: AttributeFormulaExpr,
    ) -> Result<(), String> {
        let target = target_attr.into();
        let prev = self.expression_formulas.insert(target.clone(), expr);
        if let Err(e) = self.rebuild_topological_order() {
            if let Some(old) = prev {
                self.expression_formulas.insert(target, old);
            } else {
                self.expression_formulas.remove(&target);
            }
            let _ = self.rebuild_topological_order();
            return Err(e);
        }
        self.recalculate_all();
        Ok(())
    }

    #[inline]
    pub fn get(&self, id: &str) -> Option<f32> {
        self.current_values.get(id).copied()
    }

    #[inline]
    pub fn get_or(&self, id: &str, default: f32) -> f32 {
        self.current_values.get(id).copied().unwrap_or(default)
    }

    #[inline]
    pub fn get_base(&self, id: &str) -> Option<f32> {
        self.defs.get(id).map(|d| d.base_value)
    }

    pub fn drain_pending_events(&mut self, out: &mut Vec<AttributeChangeEvent>) {
        out.append(&mut self.pending_events);
    }

    pub fn set_base(&mut self, id: &str, new_base: f32) -> Option<AttributeChangeEvent> {
        let old = self.current_values.get(id).copied();
        let max_bound = {
            let static_max = self.defs.get(id)?.max_value;
            self.effective_max_for(id, static_max)
        };
        let clamped_base = {
            let def = self.defs.get_mut(id)?;
            def.base_value = new_base.clamp(def.min_value, max_bound);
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
        if modifier.remaining_seconds.is_some() {
            self.has_timed_modifiers = true;
        }
        let list = self.modifiers.entry(attr_id.to_string()).or_default();
        match modifier.stack_policy {
            ModifierStackPolicy::Replace => {
                if let Some(existing) = list.iter_mut().find(|m| m.id == modifier.id) {
                    *existing = modifier;
                } else {
                    list.push(modifier);
                }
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
        let mut changed = false;
        for list in self.modifiers.values_mut() {
            let before = list.len();
            list.retain(|m| m.source_id != source_id);
            if list.len() != before {
                changed = true;
            }
        }
        if changed {
            self.recalculate_all();
        }
    }

    #[inline]
    fn write_current_value(
        current_values: &mut HashMap<String, f32>,
        id: &str,
        val: f32,
        mut events_out: Option<&mut Vec<AttributeChangeEvent>>,
    ) {
        if let Some(slot) = current_values.get_mut(id) {
            let old = *slot;
            if (val - old).abs() > 1e-5 {
                *slot = val;
                if let Some(ev) = events_out.as_mut() {
                    ev.push(AttributeChangeEvent {
                        attribute_id: id.to_string(),
                        old_value: old,
                        new_value: val,
                    });
                }
            }
        } else {
            current_values.insert(id.to_string(), val);
        }
    }

    /// Evaluates all base + modifier + derived values deterministically with ZERO string allocations
    /// when `current_values` slots are already initialized.
    pub fn recalculate_all(&mut self) {
        self.recalculate_internal(None);
    }

    fn recalculate_internal(&mut self, mut events_out: Option<&mut Vec<AttributeChangeEvent>>) {
        // 1. Evaluate non-derived base attributes first (so MaxHealth etc. are ready for dynamic clamping)
        for (id, def) in &self.defs {
            if self.derived_formulas.contains_key(id) || self.expression_formulas.contains_key(id) {
                continue;
            }
            let mods = self.modifiers.get(id).map(Vec::as_slice).unwrap_or(&[]);
            let max_bound = if let Some(max_attr) = self.dynamic_max_bindings.get(id) {
                self.current_values
                    .get(max_attr)
                    .copied()
                    .unwrap_or(def.max_value)
                    .min(def.max_value)
            } else {
                def.max_value
            };
            let val = evaluate_modifiers(def.base_value, mods).clamp(def.min_value, max_bound);
            Self::write_current_value(&mut self.current_values, id, val, events_out.as_deref_mut());
        }

        // Re-apply dynamic max clamps in case `Health` was visited before `MaxHealth` in BTreeMap order
        if !self.dynamic_max_bindings.is_empty() {
            for (attr_id, max_attr_id) in &self.dynamic_max_bindings {
                if let (Some(def), Some(&dyn_max)) =
                    (self.defs.get(attr_id), self.current_values.get(max_attr_id))
                {
                    let upper = dyn_max.min(def.max_value);
                    if let Some(&cur) = self.current_values.get(attr_id) {
                        let clamped = cur.clamp(def.min_value, upper);
                        if (clamped - cur).abs() > 1e-5 {
                            Self::write_current_value(
                                &mut self.current_values,
                                attr_id,
                                clamped,
                                events_out.as_deref_mut(),
                            );
                        }
                    }
                }
            }
        }

        // 2. Single topological pass over derived formulas (fallback rebuild if deserialized without cached order)
        if self.derived_order.len() != self.derived_formulas.len() + self.expression_formulas.len()
        {
            let _ = self.rebuild_topological_order();
        }
        for idx in 0..self.derived_order.len() {
            let target = &self.derived_order[idx];
            let base_derived = if let Some(formula) = self.derived_formulas.get(target) {
                let mut sum = formula.offset;
                for (dep, w) in &formula.terms {
                    sum += self.current_values.get(dep).copied().unwrap_or(0.0) * *w;
                }
                sum
            } else if let Some(expr) = self.expression_formulas.get(target) {
                expr.evaluate(&self.current_values)
            } else {
                continue;
            };
            let mods = self.modifiers.get(target).map(Vec::as_slice).unwrap_or(&[]);
            let mut val = evaluate_modifiers(base_derived, mods);
            if let Some(def) = self.defs.get(target) {
                let upper = if let Some(max_attr) = self.dynamic_max_bindings.get(target) {
                    self.current_values
                        .get(max_attr)
                        .copied()
                        .unwrap_or(def.max_value)
                        .min(def.max_value)
                } else {
                    def.max_value
                };
                val = val.clamp(def.min_value, upper);
            }
            if let Some(slot) = self.current_values.get_mut(target) {
                let old = *slot;
                if (val - old).abs() > 1e-5 {
                    *slot = val;
                    if let Some(ev) = events_out.as_deref_mut() {
                        ev.push(AttributeChangeEvent {
                            attribute_id: target.clone(),
                            old_value: old,
                            new_value: val,
                        });
                    }
                }
            } else {
                self.current_values.insert(target.clone(), val);
            }
        }
    }

    /// Event-driven, zero-intermediate-allocation tick into caller-provided `events_out`.
    /// Batches all regenerating attributes + expiring modifiers into a SINGLE recalculation pass!
    pub fn tick_into(&mut self, dt: f32, events_out: &mut Vec<AttributeChangeEvent>) {
        if !self.has_regen_attrs && !self.has_timed_modifiers {
            return;
        }
        let mut dirty = false;

        if self.has_timed_modifiers {
            let mut still_has_timed = false;
            for list in self.modifiers.values_mut() {
                let before = list.len();
                list.retain_mut(|m| match &mut m.remaining_seconds {
                    Some(rem) => {
                        *rem -= dt;
                        if *rem > 0.0 {
                            still_has_timed = true;
                            true
                        } else {
                            false
                        }
                    }
                    None => true,
                });
                if list.len() != before {
                    dirty = true;
                }
            }
            self.has_timed_modifiers = still_has_timed;
        }

        if self.has_regen_attrs {
            let mut any_regen_defined = false;
            for (id, def) in &mut self.defs {
                if def.regen_per_sec.abs() <= 1e-6 {
                    continue;
                }
                any_regen_defined = true;
                let upper = if let Some(max_attr) = self.dynamic_max_bindings.get(id) {
                    self.current_values
                        .get(max_attr)
                        .copied()
                        .unwrap_or(def.max_value)
                        .min(def.max_value)
                } else {
                    def.max_value
                };
                let next = (def.base_value + def.regen_per_sec * dt).clamp(def.min_value, upper);
                if (next - def.base_value).abs() > 1e-6 {
                    def.base_value = next;
                    dirty = true;
                }
            }
            self.has_regen_attrs = any_regen_defined;
        }

        if dirty {
            self.recalculate_internal(Some(events_out));
        }
    }

    /// Advances passive regen/decay and expires temporary modifiers.
    pub fn tick(&mut self, dt: f32) -> Vec<AttributeChangeEvent> {
        let mut events = Vec::new();
        self.tick_into(dt, &mut events);
        events
    }
}

// ============================================================================
// 2. GAMEPLAY EFFECTS & HIERARCHICAL TAGS (§3)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum EffectDuration {
    Instant,
    Timed {
        duration_sec: f32,
        period_sec: Option<f32>,
    },
    Infinite {
        period_sec: Option<f32>,
    },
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

impl Default for GameplayEffectDef {
    fn default() -> Self {
        Self {
            id: String::new(),
            duration: EffectDuration::Instant,
            stacking: EffectStackingPolicy::Replace,
            base_deltas: Vec::new(),
            ongoing_modifiers: Vec::new(),
            granted_tags: Vec::new(),
            immunity_tags: Vec::new(),
        }
    }
}

/// Optional rich `§3` rules attached to an effect (priority, hierarchical tag queries,
/// resistance attribute mitigation, source attribute scaling, and automatic dispel).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct EffectAdvancedRules {
    #[serde(default)]
    pub priority: i32,
    #[serde(default)]
    pub application_query: TagQuery,
    #[serde(default)]
    pub removal_query: Option<TagQuery>,
    #[serde(default)]
    pub dispel_tags_on_apply: Vec<TagId>,
    /// Target attribute in `[-1.0, 0.95]` mitigating negative/damage deltas (e.g. `"ElementalResistance"`).
    #[serde(default)]
    pub resistance_attribute: Option<String>,
    /// Optional source attribute scaling `(source_attr_id, coefficient)` added to magnitude.
    #[serde(default)]
    pub source_scale: Option<(String, f32)>,
}

/// Data-driven JSON representation of a Gameplay Effect (`Content/Data/effects.json`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GameplayEffectAsset {
    pub id: String,
    pub duration: EffectDuration,
    pub stacking: EffectStackingPolicy,
    #[serde(default)]
    pub priority: i32,
    #[serde(default)]
    pub base_deltas: Vec<(String, f32)>,
    #[serde(default)]
    pub ongoing_modifiers: Vec<(String, ModifierOp, f32)>,
    #[serde(default)]
    pub granted_tags: Vec<String>,
    #[serde(default)]
    pub immunity_tags: Vec<String>,
    #[serde(default)]
    pub application_query: TagQuerySpec,
    #[serde(default)]
    pub removal_query: Option<TagQuerySpec>,
    #[serde(default)]
    pub dispel_tags_on_apply: Vec<String>,
    #[serde(default)]
    pub resistance_attribute: Option<String>,
    #[serde(default)]
    pub source_scale: Option<(String, f32)>,
}

impl GameplayEffectAsset {
    pub fn compile(
        &self,
        reg: &mut GameplayTagRegistry,
    ) -> (GameplayEffectDef, EffectAdvancedRules) {
        let def = GameplayEffectDef {
            id: self.id.clone(),
            duration: self.duration,
            stacking: self.stacking,
            base_deltas: self.base_deltas.clone(),
            ongoing_modifiers: self.ongoing_modifiers.clone(),
            granted_tags: self.granted_tags.iter().map(|t| reg.register(t)).collect(),
            immunity_tags: self.immunity_tags.iter().map(|t| reg.register(t)).collect(),
        };
        let rules = EffectAdvancedRules {
            priority: self.priority,
            application_query: self.application_query.compile(reg),
            removal_query: self.removal_query.as_ref().map(|q| q.compile(reg)),
            dispel_tags_on_apply: self
                .dispel_tags_on_apply
                .iter()
                .map(|t| reg.register(t))
                .collect(),
            resistance_attribute: self.resistance_attribute.clone(),
            source_scale: self.source_scale.clone(),
        };
        (def, rules)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActiveEffect {
    pub def: GameplayEffectDef,
    #[serde(default)]
    pub rules: EffectAdvancedRules,
    #[serde(default = "default_one_f32")]
    pub source_multiplier: f32,
    pub stacks: u32,
    pub remaining_sec: Option<f32>,
    pub period_accum: f32,
}

fn default_one_f32() -> f32 {
    1.0
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct EffectContainer {
    pub active: Vec<ActiveEffect>,
    #[serde(skip)]
    expired_scratch: Vec<String>,
}

impl EffectContainer {
    #[inline]
    fn compute_resistance_factor(
        rules: &EffectAdvancedRules,
        target_attrs: &AttributeSet,
        delta: f32,
    ) -> f32 {
        if delta >= 0.0 {
            return 1.0;
        }
        if let Some(ref res_attr) = rules.resistance_attribute {
            let res = target_attrs.get_or(res_attr, 0.0).clamp(-1.0, 0.95);
            return 1.0 - res;
        }
        1.0
    }

    fn sync_ongoing_modifiers_for_effect(eff: &ActiveEffect, attrs: &mut AttributeSet) {
        let source_key = format!("effect::{}", eff.def.id);
        attrs.remove_modifiers_by_source(&source_key);
        let stack_scale = (eff.stacks.max(1) as f32) * eff.source_multiplier;
        for (i, (attr, op, mag)) in eff.def.ongoing_modifiers.iter().enumerate() {
            let scaled_mag = match op {
                ModifierOp::Override
                | ModifierOp::Min
                | ModifierOp::Max
                | ModifierOp::Clamp { .. } => *mag,
                ModifierOp::Multiply => mag.powi(eff.stacks.max(1) as i32),
                _ => *mag * stack_scale,
            };
            attrs.add_modifier(
                attr,
                Modifier {
                    id: format!("{}::{}", eff.def.id, i),
                    source_id: source_key.clone(),
                    op: *op,
                    magnitude: scaled_mag,
                    priority: eff.rules.priority,
                    remaining_seconds: None,
                    stack_policy: ModifierStackPolicy::Replace,
                },
            );
        }
    }

    /// Applies a `GameplayEffectDef` with optional advanced rules (tag queries, priority, resistance, source scaling, dispel).
    pub fn apply_with_rules(
        &mut self,
        def: GameplayEffectDef,
        rules: EffectAdvancedRules,
        source_attrs: Option<&AttributeSet>,
        tag_reg: &GameplayTagRegistry,
        tags: &mut GameplayTagContainer,
        attrs: &mut AttributeSet,
    ) -> bool {
        if !def.immunity_tags.is_empty() && tags.matches_any(tag_reg, &def.immunity_tags) {
            return false;
        }
        if !rules.application_query.matches(tag_reg, tags) {
            return false;
        }

        let source_mult = if let Some((ref s_attr, coeff)) = rules.source_scale {
            let sv = source_attrs.unwrap_or(&*attrs).get(s_attr).unwrap_or(0.0);
            (1.0 + sv * coeff).max(0.0)
        } else {
            1.0
        };

        // Dispel lower-or-equal priority effects matching `dispel_tags_on_apply`
        if !rules.dispel_tags_on_apply.is_empty() {
            let q = TagQuery::Any(rules.dispel_tags_on_apply.clone());
            self.remove_effects_matching_query(tag_reg, &q, Some(rules.priority), tags, attrs);
        }

        match def.duration {
            EffectDuration::Instant => {
                for (attr, delta) in &def.base_deltas {
                    let res_factor = Self::compute_resistance_factor(&rules, attrs, *delta);
                    attrs.modify_base(attr, *delta * source_mult * res_factor);
                }
                true
            }
            EffectDuration::Timed { .. } | EffectDuration::Infinite { .. } => {
                let rem = match def.duration {
                    EffectDuration::Timed { duration_sec, .. } => Some(duration_sec),
                    _ => None,
                };
                if let Some(existing_idx) = self.active.iter().position(|e| e.def.id == def.id) {
                    if self.active[existing_idx].rules.priority > rules.priority {
                        return false;
                    }
                    match def.stacking {
                        EffectStackingPolicy::RefreshDuration { max_stacks } => {
                            let existing = &mut self.active[existing_idx];
                            existing.remaining_sec = rem;
                            let prev_stacks = existing.stacks;
                            if existing.stacks < max_stacks.max(1) {
                                existing.stacks += 1;
                            }
                            if existing.stacks != prev_stacks
                                && !existing.def.ongoing_modifiers.is_empty()
                            {
                                let snap = existing.clone();
                                Self::sync_ongoing_modifiers_for_effect(&snap, attrs);
                            }
                            return true;
                        }
                        EffectStackingPolicy::ExtendDuration { max_stacks } => {
                            let existing = &mut self.active[existing_idx];
                            if let (Some(cur), Some(add)) = (&mut existing.remaining_sec, rem) {
                                *cur += add;
                            }
                            let prev_stacks = existing.stacks;
                            if existing.stacks < max_stacks.max(1) {
                                existing.stacks += 1;
                            }
                            if existing.stacks != prev_stacks
                                && !existing.def.ongoing_modifiers.is_empty()
                            {
                                let snap = existing.clone();
                                Self::sync_ongoing_modifiers_for_effect(&snap, attrs);
                            }
                            return true;
                        }
                        EffectStackingPolicy::Replace => {
                            let old_id = self.active[existing_idx].def.id.clone();
                            self.remove_effect(&old_id, tags, attrs);
                        }
                        EffectStackingPolicy::Independent => {}
                    }
                }

                for &t in &def.granted_tags {
                    tags.add_tag(t);
                }
                let active_eff = ActiveEffect {
                    def,
                    rules,
                    source_multiplier: source_mult,
                    stacks: 1,
                    remaining_sec: rem,
                    period_accum: 0.0,
                };
                if !active_eff.def.ongoing_modifiers.is_empty() {
                    Self::sync_ongoing_modifiers_for_effect(&active_eff, attrs);
                }
                self.active.push(active_eff);
                // Keep active effects sorted descending by priority
                if self.active.len() > 1 {
                    self.active
                        .sort_by(|a, b| b.rules.priority.cmp(&a.rules.priority));
                }
                true
            }
        }
    }

    /// Applies a `GameplayEffectDef` respecting immunity tags & stacking rules.
    pub fn apply(
        &mut self,
        def: GameplayEffectDef,
        tag_reg: &GameplayTagRegistry,
        tags: &mut GameplayTagContainer,
        attrs: &mut AttributeSet,
    ) -> bool {
        self.apply_with_rules(
            def,
            EffectAdvancedRules::default(),
            None,
            tag_reg,
            tags,
            attrs,
        )
    }

    pub fn remove_effect(
        &mut self,
        effect_id: &str,
        tags: &mut GameplayTagContainer,
        attrs: &mut AttributeSet,
    ) {
        let mut i = 0;
        while i < self.active.len() {
            if self.active[i].def.id == effect_id {
                let removed = self.active.remove(i);
                for &t in &removed.def.granted_tags {
                    tags.remove_tag(t);
                }
                if !removed.def.ongoing_modifiers.is_empty() {
                    attrs.remove_modifiers_by_source(&format!("effect::{}", removed.def.id));
                }
            } else {
                i += 1;
            }
        }
    }

    /// Dispel / cleanse active effects whose `granted_tags` satisfy `query` (optionally gated by `max_priority`).
    pub fn remove_effects_matching_query(
        &mut self,
        tag_reg: &GameplayTagRegistry,
        query: &TagQuery,
        max_priority: Option<i32>,
        tags: &mut GameplayTagContainer,
        attrs: &mut AttributeSet,
    ) -> usize {
        let mut removed_count = 0usize;
        let mut i = 0;
        while i < self.active.len() {
            let prio_ok = max_priority.map_or(true, |mp| self.active[i].rules.priority <= mp);
            if prio_ok && query.matches_tag_slice(tag_reg, &self.active[i].def.granted_tags) {
                let removed = self.active.remove(i);
                for &t in &removed.def.granted_tags {
                    tags.remove_tag(t);
                }
                if !removed.def.ongoing_modifiers.is_empty() {
                    attrs.remove_modifiers_by_source(&format!("effect::{}", removed.def.id));
                }
                removed_count += 1;
            } else {
                i += 1;
            }
        }
        removed_count
    }

    /// Ticks periodic effects, checks conditional tag-based removal, and cleans up expired effects
    /// using an internal scratch vector (zero per-frame heap allocations in steady state!).
    pub fn tick_with_registry(
        &mut self,
        dt: f32,
        tag_reg: Option<&GameplayTagRegistry>,
        tags: &mut GameplayTagContainer,
        attrs: &mut AttributeSet,
    ) {
        if self.active.is_empty() {
            return;
        }
        self.expired_scratch.clear();
        for eff in &mut self.active {
            if let (Some(reg), Some(ref rem_q)) = (tag_reg, &eff.rules.removal_query) {
                if rem_q.matches(reg, tags) {
                    self.expired_scratch.push(eff.def.id.clone());
                    continue;
                }
            }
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
                        let mult = (eff.stacks as f32) * eff.source_multiplier;
                        for (attr, delta) in &eff.def.base_deltas {
                            let res_factor =
                                Self::compute_resistance_factor(&eff.rules, attrs, *delta);
                            attrs.modify_base(attr, *delta * mult * res_factor);
                        }
                    }
                }
            }
            if let Some(rem) = &mut eff.remaining_sec {
                *rem -= dt;
                if *rem <= 0.0 {
                    self.expired_scratch.push(eff.def.id.clone());
                }
            }
        }
        if !self.expired_scratch.is_empty() {
            let mut expired = std::mem::take(&mut self.expired_scratch);
            for id in expired.drain(..) {
                self.remove_effect(&id, tags, attrs);
            }
            self.expired_scratch = expired;
        }
    }

    /// Ticks periodic effects (e.g. Poison/Burn/Regen) and cleans up expired effects.
    pub fn tick(&mut self, dt: f32, tags: &mut GameplayTagContainer, attrs: &mut AttributeSet) {
        self.tick_with_registry(dt, None, tags, attrs);
    }
}

// ============================================================================
// 3. ABILITY SYSTEM PLUGIN (GAS — 12-STAGE LIFECYCLE) (§2)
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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

impl Default for AbilityDefinition {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            cooldown_sec: 0.0,
            global_cooldown_sec: 0.0,
            max_charges: 1,
            costs: Vec::new(),
            required_tags: Vec::new(),
            blocking_tags: Vec::new(),
            activation_tags: Vec::new(),
            effects_on_self: Vec::new(),
            effects_on_target: Vec::new(),
        }
    }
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

    pub fn cooldown_remaining(&self, ability_id: &str) -> f32 {
        self.cooldowns.get(ability_id).copied().unwrap_or(0.0)
    }

    pub fn tick(&mut self, dt: f32) {
        if self.global_cooldown_remaining > 0.0 {
            self.global_cooldown_remaining = (self.global_cooldown_remaining - dt).max(0.0);
        }
        if self.cooldowns.is_empty() {
            return;
        }
        let granted = &self.granted_abilities;
        let charges = &mut self.charges;
        self.cooldowns.retain(|id, rem| {
            *rem -= dt;
            if *rem <= 0.0 {
                if let Some(def) = granted.get(id) {
                    let c = charges.entry(id.clone()).or_insert(1);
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
        mut target: Option<(
            &mut GameplayTagContainer,
            &mut AttributeSet,
            &mut EffectContainer,
        )>,
    ) -> AbilityActivationResult {
        let mut phases = Vec::with_capacity(10);
        phases.push(AbilityLifecyclePhase::Request);
        phases.push(AbilityLifecyclePhase::Validate);

        let Some(def) = self.granted_abilities.get(ability_id) else {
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
                ability_id: def.id.clone(),
                succeeded: false,
                phases_traversed: phases,
                failure_reason: Some("Global cooldown active".into()),
            };
        }
        let cur_charges = self.charges.get(ability_id).copied().unwrap_or(1);
        if cur_charges == 0
            || (self.cooldowns.get(ability_id).copied().unwrap_or(0.0) > 0.0
                && def.max_charges <= 1)
        {
            return AbilityActivationResult {
                ability_id: def.id.clone(),
                succeeded: false,
                phases_traversed: phases,
                failure_reason: Some("Ability on cooldown or out of charges".into()),
            };
        }
        if !def.required_tags.is_empty() && !actor_tags.matches_all(tag_reg, &def.required_tags) {
            return AbilityActivationResult {
                ability_id: def.id.clone(),
                succeeded: false,
                phases_traversed: phases,
                failure_reason: Some("Missing required tags".into()),
            };
        }
        if !def.blocking_tags.is_empty() && actor_tags.matches_any(tag_reg, &def.blocking_tags) {
            return AbilityActivationResult {
                ability_id: def.id.clone(),
                succeeded: false,
                phases_traversed: phases,
                failure_reason: Some("Blocked by active tag".into()),
            };
        }
        for cost in &def.costs {
            let have = actor_attrs.get(&cost.attribute_id).unwrap_or(0.0);
            if have < cost.amount {
                return AbilityActivationResult {
                    ability_id: def.id.clone(),
                    succeeded: false,
                    phases_traversed: phases,
                    failure_reason: Some(format!(
                        "Insufficient '{}' (need {}, have {})",
                        cost.attribute_id, cost.amount, have
                    )),
                };
            }
        }

        let def = def.clone();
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
    fn test_dynamic_max_binding_nonlinear_formulas_and_batched_tick() {
        let mut attrs = AttributeSet::from_template();
        assert_eq!(attrs.get("MaxHealth"), Some(100.0));
        assert_eq!(attrs.get("Health"), Some(100.0));

        // Attempt to overheal past MaxHealth -> clamped dynamically to MaxHealth (100)
        attrs.set_base("Health", 250.0);
        assert_eq!(attrs.get("Health"), Some(100.0));

        // Buff MaxHealth by +50 -> now Health can reach 150!
        attrs.add_modifier(
            "MaxHealth",
            Modifier::additive("vitality_ring", "equip", 50.0),
        );
        assert_eq!(attrs.get("MaxHealth"), Some(150.0));
        attrs.set_base("Health", 140.0);
        assert_eq!(attrs.get("Health"), Some(140.0));

        // Custom user attribute + Curve2D derived formula
        attrs.define(AttributeDef {
            id: "ReactorHeat".into(),
            base_value: 50.0,
            min_value: 0.0,
            max_value: 100.0,
            regen_per_sec: -10.0,
        });
        attrs.define(AttributeDef {
            id: "ThermalEfficiency".into(),
            base_value: 1.0,
            min_value: 0.0,
            max_value: 2.0,
            regen_per_sec: 0.0,
        });
        attrs
            .define_expression_formula(
                "ThermalEfficiency",
                AttributeFormulaExpr::Curve2D {
                    input_attr: "ReactorHeat".into(),
                    points: vec![[0.0, 1.0], [50.0, 1.5], [100.0, 0.4]],
                },
            )
            .unwrap();
        assert!((attrs.get("ThermalEfficiency").unwrap() - 1.5).abs() < 1e-4);

        let mut events = Vec::new();
        attrs.tick_into(1.0, &mut events);
        assert!((attrs.get("ReactorHeat").unwrap() - 40.0).abs() < 1e-4);
        assert!(events.iter().any(|e| e.attribute_id == "ReactorHeat"));
        assert!(events.iter().any(|e| e.attribute_id == "ThermalEfficiency"));
    }

    #[test]
    fn test_effect_stack_scaling_resistance_priority_and_tag_dispel() {
        let mut reg = GameplayTagRegistry::preset_common_gameplay_tags();
        let t_poison = reg.register("Status.Debuff.Poisoned");
        let t_debuff_parent = reg.register("Status.Debuff");
        let t_wet = reg.register("Status.Elemental.Wet");

        let mut attrs = AttributeSet::from_template();
        attrs.set_base("ElementalResistance", 0.50); // 50% mitigation
        let base_speed = attrs.get("Speed").unwrap();

        let mut tags = GameplayTagContainer::default();
        let mut effects = EffectContainer::default();

        let poison = GameplayEffectDef {
            id: "effect.venom".into(),
            duration: EffectDuration::Timed {
                duration_sec: 5.0,
                period_sec: Some(1.0),
            },
            stacking: EffectStackingPolicy::RefreshDuration { max_stacks: 3 },
            base_deltas: vec![("Health".into(), -20.0)],
            ongoing_modifiers: vec![("Speed".into(), ModifierOp::Add, -1.0)],
            granted_tags: vec![t_poison],
            immunity_tags: vec![],
        };
        let rules = EffectAdvancedRules {
            priority: 5,
            resistance_attribute: Some("ElementalResistance".into()),
            removal_query: Some(TagQuery::Hierarchical(t_wet)),
            ..Default::default()
        };

        // Apply 2 stacks -> Speed should drop by -2.0 (stack-scaled ongoing modifier!)
        assert!(effects.apply_with_rules(
            poison.clone(),
            rules.clone(),
            None,
            &reg,
            &mut tags,
            &mut attrs
        ));
        assert!(effects.apply_with_rules(poison, rules, None, &reg, &mut tags, &mut attrs));
        assert!((attrs.get("Speed").unwrap() - (base_speed - 2.0)).abs() < 1e-4);

        // 1.0s periodic tick: 2 stacks * -20 = -40 raw, mitigated 50% by ElementalResistance -> -20 HP (100 -> 80)
        effects.tick_with_registry(1.05, Some(&reg), &mut tags, &mut attrs);
        assert!((attrs.get("Health").unwrap() - 80.0).abs() < 1e-4);

        // Cleanse by hierarchical parent tag `Status.Debuff`
        let dispelled = effects.remove_effects_matching_query(
            &reg,
            &TagQuery::Hierarchical(t_debuff_parent),
            Some(10),
            &mut tags,
            &mut attrs,
        );
        assert_eq!(dispelled, 1);
        assert!(!tags.has_hierarchical(&reg, t_debuff_parent));
        assert!((attrs.get("Speed").unwrap() - base_speed).abs() < 1e-4);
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
