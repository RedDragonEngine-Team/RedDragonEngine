//! Universal Gameplay Foundation (Level 2 — Domain-Agnostic Primitives) (`engine_gameplay::foundation`).
//!
//! Provides zero-genre-coupling runtime building blocks shared by all Gameplay Plugins & Frameworks:
//! - Hierarchical `GameplayTagRegistry` & `GameplayTagContainer` (O(1) interned `TagId`s, zero string compare in hot paths)
//! - Generic `ModifierEngine` with documented deterministic math order & stacking policies
//! - Composable `ConditionExpr` Rule Engine (AND/OR/NOT, Tag/Numeric/Range/Distance queries, lazy evaluation)
//! - Universal `ActionRunner` (instant/timed/interruptible/cancellable actions) & `GameplayTimerScheduler`
//! - Hierarchical `StateMachine` with guarded transitions, priorities, history state & entry/exit events

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

// ============================================================================
// 1. HIERARCHICAL GAMEPLAY TAGS (§8)
// ============================================================================

/// Fast interned 32-bit Gameplay Tag identifier (avoids string comparisons in hot runtime loops).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
pub struct TagId(pub u32);

/// Central registry that interns dot-separated hierarchical tags (e.g. `"Character.State.Stunned"`)
/// and precomputes all ancestor `TagId`s for O(1) hierarchical matching.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GameplayTagRegistry {
    name_to_id: HashMap<String, TagId>,
    id_to_name: Vec<String>,
    /// For each TagId, stores `[self, parent, grandparent, ...]`.
    ancestors: Vec<Vec<TagId>>,
}

impl GameplayTagRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a hierarchical tag (and automatically registers all parent namespaces).
    pub fn register(&mut self, full_tag: &str) -> TagId {
        let trimmed = full_tag.trim();
        if let Some(&id) = self.name_to_id.get(trimmed) {
            return id;
        }
        // Register parent chain first
        let mut chain = Vec::new();
        let parts: Vec<&str> = trimmed.split('.').filter(|p| !p.is_empty()).collect();
        let mut prefix = String::new();
        for (idx, part) in parts.iter().enumerate() {
            if idx > 0 {
                prefix.push('.');
            }
            prefix.push_str(part);
            let id = if let Some(&existing) = self.name_to_id.get(&prefix) {
                existing
            } else {
                let new_id = TagId(self.id_to_name.len() as u32);
                self.name_to_id.insert(prefix.clone(), new_id);
                self.id_to_name.push(prefix.clone());
                let mut anc = vec![new_id];
                anc.extend(chain.iter().rev().copied());
                self.ancestors.push(anc);
                new_id
            };
            chain.push(id);
        }
        *chain.last().unwrap_or(&TagId(0))
    }

    pub fn lookup(&self, full_tag: &str) -> Option<TagId> {
        self.name_to_id.get(full_tag.trim()).copied()
    }

    pub fn name_of(&self, id: TagId) -> Option<&str> {
        self.id_to_name.get(id.0 as usize).map(String::as_str)
    }

    /// Returns `true` if `tag` is equal to `parent_or_exact` OR is a descendant of it.
    /// Example: `matches_hierarchical("Character.State.Stunned", "Character.State") == true`.
    #[inline]
    pub fn matches_hierarchical(&self, tag: TagId, parent_or_exact: TagId) -> bool {
        self.ancestors
            .get(tag.0 as usize)
            .is_some_and(|anc| anc.contains(&parent_or_exact))
    }

    pub fn len(&self) -> usize {
        self.id_to_name.len()
    }

    pub fn is_empty(&self) -> bool {
        self.id_to_name.is_empty()
    }

    pub fn all_tag_names(&self) -> &[String] {
        &self.id_to_name
    }

    pub fn register_many<'a>(&mut self, tags: impl IntoIterator<Item = &'a str>) -> Vec<TagId> {
        tags.into_iter().map(|t| self.register(t)).collect()
    }

    /// Creates a registry pre-seeded with engine-generic hierarchical gameplay tags
    /// (zero game-specific namespaces).
    pub fn preset_common_gameplay_tags() -> Self {
        let mut reg = Self::new();
        for tag in [
            "State.Alive",
            "State.Dead",
            "State.Injured",
            "State.CrowdControl.Staggered",
            "State.CrowdControl.Stunned",
            "State.CrowdControl.KnockedDown",
            "State.Defense.Blocking",
            "State.Defense.Parrying",
            "State.Defense.Dodging",
            "State.Invulnerable",
            "State.SuperArmor",
            "State.Ability.Charging",
            "State.Ability.Channeling",
            "State.Ability.Active",
            "State.InCombat",
            "State.InVehicle",
            "State.Interacting",
            "Ability.Melee.Unarmed",
            "Ability.Melee.Weapon",
            "Ability.Ranged.Projectile",
            "Ability.Energy.Shockwave",
            "Ability.Energy.Beam",
            "Ability.Defense.Dodge",
            "Ability.Defense.Parry",
            "Ability.Passive",
            "Status.Buff.Might",
            "Status.Buff.Haste",
            "Status.Buff.Shield",
            "Status.Debuff.Burning",
            "Status.Debuff.Poisoned",
            "Status.Debuff.Slowed",
            "Status.Debuff.GuardBroken",
            "Damage.Physical.Blunt",
            "Damage.Physical.Slash",
            "Damage.Physical.Pierce",
            "Damage.Energy",
            "Damage.Sonic",
            "Damage.Elemental.Fire",
            "Damage.Elemental.Electric",
            "Immunity.Damage",
            "Immunity.CrowdControl",
            "Immunity.Elemental",
            "Item.Capability.Usable",
            "Item.Capability.Equippable",
            "Item.Capability.Carriable",
            "Item.Capability.Interactable",
            "Item.Capability.Destructible",
        ] {
            reg.register(tag);
        }
        reg
    }
}

/// Composable hierarchical Gameplay Tag query (`§3`).
/// Evaluates in O(K) over interned `TagId`s with zero string allocations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum TagQuery {
    #[default]
    Always,
    Exact(TagId),
    Hierarchical(TagId),
    All(Vec<TagId>),
    Any(Vec<TagId>),
    None(Vec<TagId>),
    And(Vec<TagQuery>),
    Or(Vec<TagQuery>),
    Not(Box<TagQuery>),
}

impl TagQuery {
    pub fn matches(&self, reg: &GameplayTagRegistry, container: &GameplayTagContainer) -> bool {
        match self {
            Self::Always => true,
            Self::Exact(t) => container.has_exact(*t),
            Self::Hierarchical(t) => container.has_hierarchical(reg, *t),
            Self::All(ts) => container.matches_all(reg, ts),
            Self::Any(ts) => ts.is_empty() || container.matches_any(reg, ts),
            Self::None(ts) => container.matches_none(reg, ts),
            Self::And(list) => list.iter().all(|q| q.matches(reg, container)),
            Self::Or(list) => list.is_empty() || list.iter().any(|q| q.matches(reg, container)),
            Self::Not(inner) => !inner.matches(reg, container),
        }
    }

    pub fn matches_tag_slice(&self, reg: &GameplayTagRegistry, tags: &[TagId]) -> bool {
        let has_hier = |q: TagId| tags.iter().any(|&t| reg.matches_hierarchical(t, q));
        match self {
            Self::Always => true,
            Self::Exact(t) => tags.contains(t),
            Self::Hierarchical(t) => has_hier(*t),
            Self::All(ts) => ts.iter().all(|&q| has_hier(q)),
            Self::Any(ts) => ts.is_empty() || ts.iter().any(|&q| has_hier(q)),
            Self::None(ts) => !ts.iter().any(|&q| has_hier(q)),
            Self::And(list) => list.iter().all(|q| q.matches_tag_slice(reg, tags)),
            Self::Or(list) => {
                list.is_empty() || list.iter().any(|q| q.matches_tag_slice(reg, tags))
            }
            Self::Not(inner) => !inner.matches_tag_slice(reg, tags),
        }
    }
}

/// Data-driven JSON-serializable tag query using human-readable tag names (`"State.CrowdControl"`),
/// compiled once into interned `TagQuery` at asset load time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct TagQuerySpec {
    #[serde(default)]
    pub require_all: Vec<String>,
    #[serde(default)]
    pub require_any: Vec<String>,
    #[serde(default)]
    pub forbid_any: Vec<String>,
}

impl TagQuerySpec {
    pub fn is_empty(&self) -> bool {
        self.require_all.is_empty() && self.require_any.is_empty() && self.forbid_any.is_empty()
    }

    pub fn compile(&self, reg: &mut GameplayTagRegistry) -> TagQuery {
        let mut clauses = Vec::new();
        if !self.require_all.is_empty() {
            clauses.push(TagQuery::All(
                self.require_all.iter().map(|s| reg.register(s)).collect(),
            ));
        }
        if !self.require_any.is_empty() {
            clauses.push(TagQuery::Any(
                self.require_any.iter().map(|s| reg.register(s)).collect(),
            ));
        }
        if !self.forbid_any.is_empty() {
            clauses.push(TagQuery::None(
                self.forbid_any.iter().map(|s| reg.register(s)).collect(),
            ));
        }
        match clauses.len() {
            0 => TagQuery::Always,
            1 => clauses.into_iter().next().unwrap(),
            _ => TagQuery::And(clauses),
        }
    }
}

/// Entity-attached container supporting permanent tags, reference-counted dynamic tags, and temporary timed tags.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GameplayTagContainer {
    /// Permanent or reference-counted tags (`TagId -> count`).
    counts: HashMap<TagId, u32>,
    /// Temporary tags (`TagId -> remaining_seconds`).
    temporary: HashMap<TagId, f32>,
}

impl GameplayTagContainer {
    pub fn add_tag(&mut self, tag: TagId) {
        *self.counts.entry(tag).or_insert(0) += 1;
    }

    pub fn remove_tag(&mut self, tag: TagId) {
        if let Some(c) = self.counts.get_mut(&tag) {
            if *c <= 1 {
                self.counts.remove(&tag);
            } else {
                *c -= 1;
            }
        }
    }

    pub fn add_temporary_tag(&mut self, tag: TagId, duration_sec: f32) {
        let entry = self.temporary.entry(tag).or_insert(0.0);
        if duration_sec > *entry {
            *entry = duration_sec;
        }
    }

    /// Zero-allocation tick into caller-owned scratch buffer.
    pub fn tick_into(&mut self, dt: f32, expired_out: &mut Vec<TagId>) {
        if self.temporary.is_empty() {
            return;
        }
        self.temporary.retain(|&tag, rem| {
            *rem -= dt;
            if *rem <= 0.0 {
                expired_out.push(tag);
                false
            } else {
                true
            }
        });
    }

    /// Advances temporary tags and returns expired `TagId`s.
    pub fn tick(&mut self, dt: f32) -> Vec<TagId> {
        let mut expired = Vec::new();
        self.tick_into(dt, &mut expired);
        expired
    }

    pub fn clear(&mut self) {
        self.counts.clear();
        self.temporary.clear();
    }

    pub fn active_tags(&self) -> impl Iterator<Item = TagId> + '_ {
        self.counts
            .keys()
            .copied()
            .chain(self.temporary.keys().copied())
    }

    pub fn has_exact(&self, tag: TagId) -> bool {
        self.counts.contains_key(&tag) || self.temporary.contains_key(&tag)
    }

    pub fn has_hierarchical(&self, reg: &GameplayTagRegistry, query: TagId) -> bool {
        self.active_tags()
            .any(|t| reg.matches_hierarchical(t, query))
    }

    pub fn matches_any(&self, reg: &GameplayTagRegistry, queries: &[TagId]) -> bool {
        queries.iter().any(|&q| self.has_hierarchical(reg, q))
    }

    pub fn matches_all(&self, reg: &GameplayTagRegistry, queries: &[TagId]) -> bool {
        queries.iter().all(|&q| self.has_hierarchical(reg, q))
    }

    pub fn matches_none(&self, reg: &GameplayTagRegistry, queries: &[TagId]) -> bool {
        !self.matches_any(reg, queries)
    }
}

// ============================================================================
// 2. GENERIC MODIFIER ENGINE (§12)
// ============================================================================

/// Mathematical operation applied by a `Modifier`.
///
/// Documented deterministic evaluation order:
/// 1. `Add` / `Sub` (summed onto base value)
/// 2. `Percent` (`value *= 1.0 + sum_percent / 100.0`)
/// 3. `Multiply` (product of all multipliers)
/// 4. `DivideSafe` (divides only when `|val| > 1e-6`)
/// 5. `Min` / `Max` / `Clamp`
/// 6. `Override` (highest priority override wins)
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum ModifierOp {
    Add,
    Sub,
    Percent,
    Multiply,
    DivideSafe,
    Min,
    Max,
    Clamp { min: f32, max: f32 },
    Override,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ModifierStackPolicy {
    Stack,
    RefreshDuration,
    StrongestWins,
    Replace,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Modifier {
    pub id: String,
    pub source_id: String,
    pub op: ModifierOp,
    pub magnitude: f32,
    pub priority: i32,
    /// `None` = permanent until removed; `Some(sec)` = expires automatically.
    pub remaining_seconds: Option<f32>,
    pub stack_policy: ModifierStackPolicy,
}

impl Modifier {
    pub fn additive(id: impl Into<String>, source: impl Into<String>, amount: f32) -> Self {
        Self {
            id: id.into(),
            source_id: source.into(),
            op: ModifierOp::Add,
            magnitude: amount,
            priority: 0,
            remaining_seconds: None,
            stack_policy: ModifierStackPolicy::Stack,
        }
    }

    pub fn multiplier(id: impl Into<String>, source: impl Into<String>, factor: f32) -> Self {
        Self {
            id: id.into(),
            source_id: source.into(),
            op: ModifierOp::Multiply,
            magnitude: factor,
            priority: 0,
            remaining_seconds: None,
            stack_policy: ModifierStackPolicy::Stack,
        }
    }
}

/// Evaluates a slice of modifiers deterministically on `base_value`.
pub fn evaluate_modifiers(base_value: f32, modifiers: &[Modifier]) -> f32 {
    let mut add_sum = 0.0f32;
    let mut pct_sum = 0.0f32;
    let mut mul_prod = 1.0f32;
    let mut div_prod = 1.0f32;
    let mut min_bound = f32::NEG_INFINITY;
    let mut max_bound = f32::INFINITY;
    let mut override_val: Option<(i32, f32)> = None;

    for m in modifiers {
        match m.op {
            ModifierOp::Add => add_sum += m.magnitude,
            ModifierOp::Sub => add_sum -= m.magnitude,
            ModifierOp::Percent => pct_sum += m.magnitude,
            ModifierOp::Multiply => mul_prod *= m.magnitude,
            ModifierOp::DivideSafe => {
                if m.magnitude.abs() > 1e-6 {
                    div_prod *= m.magnitude;
                }
            }
            ModifierOp::Min => min_bound = min_bound.max(m.magnitude),
            ModifierOp::Max => max_bound = max_bound.min(m.magnitude),
            ModifierOp::Clamp { min, max } => {
                min_bound = min_bound.max(min);
                max_bound = max_bound.min(max);
            }
            ModifierOp::Override => match override_val {
                None => override_val = Some((m.priority, m.magnitude)),
                Some((p, _)) if m.priority >= p => override_val = Some((m.priority, m.magnitude)),
                _ => {}
            },
        }
    }

    if let Some((_, ov)) = override_val {
        return ov;
    }

    let mut val = (base_value + add_sum) * (1.0 + pct_sum / 100.0) * mul_prod / div_prod;
    if min_bound.is_finite() {
        val = val.max(min_bound);
    }
    if max_bound.is_finite() {
        val = val.min(max_bound);
    }
    if val.is_finite() {
        val
    } else {
        base_value
    }
}

// ============================================================================
// 3. COMPOSABLE CONDITION & RULE ENGINE (§11)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CompareOp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

impl CompareOp {
    pub fn eval(self, lhs: f32, rhs: f32) -> bool {
        match self {
            Self::Eq => (lhs - rhs).abs() < 1e-4,
            Self::Ne => (lhs - rhs).abs() >= 1e-4,
            Self::Lt => lhs < rhs,
            Self::Le => lhs <= rhs,
            Self::Gt => lhs > rhs,
            Self::Ge => lhs >= rhs,
        }
    }
}

/// Evaluation context passed into `ConditionExpr::evaluate`.
pub struct ConditionContext<'a> {
    pub tag_registry: &'a GameplayTagRegistry,
    pub tags: &'a GameplayTagContainer,
    pub values: &'a HashMap<String, f32>,
    pub distance_to_target: Option<f32>,
    pub has_line_of_sight: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ConditionExpr {
    Always(bool),
    HasTag(TagId),
    HasAnyTag(Vec<TagId>),
    HasAllTags(Vec<TagId>),
    NotTag(TagId),
    ValueCompare {
        key: String,
        op: CompareOp,
        target: f32,
    },
    ValueInRange {
        key: String,
        min: f32,
        max: f32,
    },
    DistanceLe(f32),
    HasLineOfSight,
    And(Vec<ConditionExpr>),
    Or(Vec<ConditionExpr>),
    Not(Box<ConditionExpr>),
}

impl ConditionExpr {
    /// Lazy short-circuit evaluation.
    pub fn evaluate(&self, ctx: &ConditionContext<'_>) -> bool {
        match self {
            Self::Always(b) => *b,
            Self::HasTag(t) => ctx.tags.has_hierarchical(ctx.tag_registry, *t),
            Self::HasAnyTag(ts) => ctx.tags.matches_any(ctx.tag_registry, ts),
            Self::HasAllTags(ts) => ctx.tags.matches_all(ctx.tag_registry, ts),
            Self::NotTag(t) => !ctx.tags.has_hierarchical(ctx.tag_registry, *t),
            Self::ValueCompare { key, op, target } => {
                ctx.values.get(key).is_some_and(|&v| op.eval(v, *target))
            }
            Self::ValueInRange { key, min, max } => {
                ctx.values.get(key).is_some_and(|&v| v >= *min && v <= *max)
            }
            Self::DistanceLe(max_d) => ctx.distance_to_target.is_some_and(|d| d <= *max_d),
            Self::HasLineOfSight => ctx.has_line_of_sight,
            Self::And(list) => list.iter().all(|c| c.evaluate(ctx)),
            Self::Or(list) => list.iter().any(|c| c.evaluate(ctx)),
            Self::Not(inner) => !inner.evaluate(ctx),
        }
    }
}

// ============================================================================
// 4. UNIVERSAL ACTION SYSTEM & TIMER SCHEDULER (§9, §14)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ActionState {
    Requested,
    Active,
    Completed,
    Cancelled,
    Interrupted,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameplayAction {
    pub id: String,
    pub actor_id: u64,
    pub target_id: Option<u64>,
    pub priority: i32,
    pub duration_sec: f32,
    pub elapsed_sec: f32,
    pub interruptible: bool,
    pub cancellable: bool,
    pub state: ActionState,
}

#[derive(Debug, Default)]
pub struct ActionRunner {
    pub actions: Vec<GameplayAction>,
}

impl ActionRunner {
    pub fn start_action(&mut self, mut action: GameplayAction) -> bool {
        // Interrupt lower-priority interruptible actions for the same actor
        for existing in &mut self.actions {
            if existing.actor_id == action.actor_id && existing.state == ActionState::Active {
                if existing.interruptible && action.priority >= existing.priority {
                    existing.state = ActionState::Interrupted;
                } else {
                    return false;
                }
            }
        }
        action.state = if action.duration_sec <= 0.0 {
            ActionState::Completed
        } else {
            ActionState::Active
        };
        self.actions.push(action);
        true
    }

    pub fn cancel_actor_actions(&mut self, actor_id: u64) -> usize {
        let mut count = 0;
        for a in &mut self.actions {
            if a.actor_id == actor_id && a.state == ActionState::Active && a.cancellable {
                a.state = ActionState::Cancelled;
                count += 1;
            }
        }
        count
    }

    pub fn on_entity_destroyed(&mut self, entity_id: u64) {
        self.actions.retain(|a| a.actor_id != entity_id);
    }

    pub fn tick_into(&mut self, dt: f32, completed_out: &mut Vec<String>) {
        if self.actions.is_empty() {
            return;
        }
        for a in &mut self.actions {
            if a.state == ActionState::Active {
                a.elapsed_sec += dt;
                if a.elapsed_sec >= a.duration_sec {
                    a.state = ActionState::Completed;
                    completed_out.push(a.id.clone());
                }
            }
        }
        self.actions.retain(|a| a.state == ActionState::Active);
    }

    pub fn tick(&mut self, dt: f32) -> Vec<String> {
        let mut completed = Vec::new();
        self.tick_into(dt, &mut completed);
        completed
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScheduledTimer {
    pub id: String,
    pub owner_entity: Option<u64>,
    pub interval_sec: f32,
    pub remaining_sec: f32,
    pub repeating: bool,
    pub ignore_time_scale: bool,
    pub cancelled: bool,
}

#[derive(Debug, Default)]
pub struct GameplayTimerScheduler {
    timers: Vec<ScheduledTimer>,
}

impl GameplayTimerScheduler {
    pub fn schedule(
        &mut self,
        id: impl Into<String>,
        owner_entity: Option<u64>,
        delay_sec: f32,
        repeating: bool,
        ignore_time_scale: bool,
    ) {
        self.timers.push(ScheduledTimer {
            id: id.into(),
            owner_entity,
            interval_sec: delay_sec.max(0.001),
            remaining_sec: delay_sec.max(0.001),
            repeating,
            ignore_time_scale,
            cancelled: false,
        });
    }

    pub fn cancel(&mut self, id: &str) {
        for t in &mut self.timers {
            if t.id == id {
                t.cancelled = true;
            }
        }
    }

    pub fn on_entity_destroyed(&mut self, entity_id: u64) {
        self.timers.retain(|t| t.owner_entity != Some(entity_id));
    }

    pub fn tick_into(&mut self, scaled_dt: f32, unscaled_dt: f32, fired_out: &mut Vec<String>) {
        if self.timers.is_empty() {
            return;
        }
        for t in &mut self.timers {
            if t.cancelled {
                continue;
            }
            let dt = if t.ignore_time_scale {
                unscaled_dt
            } else {
                scaled_dt
            };
            t.remaining_sec -= dt;
            if t.remaining_sec <= 0.0 {
                fired_out.push(t.id.clone());
                if t.repeating {
                    t.remaining_sec += t.interval_sec;
                } else {
                    t.cancelled = true;
                }
            }
        }
        self.timers.retain(|t| !t.cancelled);
    }

    /// Advances all timers and returns the IDs of timers that fired this tick.
    pub fn tick(&mut self, scaled_dt: f32, unscaled_dt: f32) -> Vec<String> {
        let mut fired = Vec::new();
        self.tick_into(scaled_dt, unscaled_dt, &mut fired);
        fired
    }

    pub fn active_count(&self) -> usize {
        self.timers.len()
    }
}

// ============================================================================
// 5. HIERARCHICAL STATE MACHINE ENGINE (§13)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StateTransition {
    pub from: String,
    pub to: String,
    pub trigger_event: String,
    pub priority: i32,
    pub condition: Option<ConditionExpr>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct StateMachine {
    pub current_state: String,
    pub previous_state: Option<String>,
    pub states: HashSet<String>,
    pub parent_of: BTreeMap<String, String>,
    pub transitions: Vec<StateTransition>,
    pub history_log: Vec<(String, String)>,
}

impl StateMachine {
    pub fn new(initial_state: impl Into<String>) -> Self {
        let init = initial_state.into();
        let mut states = HashSet::new();
        states.insert(init.clone());
        Self {
            current_state: init,
            previous_state: None,
            states,
            parent_of: BTreeMap::new(),
            transitions: Vec::new(),
            history_log: Vec::new(),
        }
    }

    pub fn add_state(&mut self, name: impl Into<String>, parent: Option<&str>) {
        let s = name.into();
        self.states.insert(s.clone());
        if let Some(p) = parent {
            self.states.insert(p.to_string());
            self.parent_of.insert(s, p.to_string());
        }
    }

    pub fn add_transition(&mut self, tr: StateTransition) {
        self.transitions.push(tr);
        self.transitions.sort_by(|a, b| b.priority.cmp(&a.priority));
    }

    /// Returns `true` if `current_state` is `state_name` or a child of `state_name`.
    pub fn is_in_state(&self, state_name: &str) -> bool {
        let mut cur = self.current_state.as_str();
        loop {
            if cur == state_name {
                return true;
            }
            match self.parent_of.get(cur) {
                Some(p) => cur = p.as_str(),
                None => return false,
            }
        }
    }

    /// Evaluates highest-priority matching transition for `event_name` (also checking parent states).
    pub fn send_event(&mut self, event_name: &str, ctx: Option<&ConditionContext<'_>>) -> bool {
        let mut chosen_target: Option<String> = None;
        for tr in &self.transitions {
            if tr.trigger_event != event_name {
                continue;
            }
            if !self.is_in_state(&tr.from) {
                continue;
            }
            let cond_ok = match (&tr.condition, ctx) {
                (Some(expr), Some(c)) => expr.evaluate(c),
                (Some(_), None) => false,
                (None, _) => true,
            };
            if cond_ok {
                chosen_target = Some(tr.to.clone());
                break;
            }
        }
        if let Some(target) = chosen_target {
            if self.states.contains(&target) {
                let prev = std::mem::replace(&mut self.current_state, target.clone());
                self.previous_state = Some(prev.clone());
                self.history_log.push((prev, target));
                return true;
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_hierarchical_gameplay_tags_and_temporary_expiration() {
        let mut reg = GameplayTagRegistry::new();
        let t_state = reg.register("Character.State");
        let t_stunned = reg.register("Character.State.Stunned");
        let t_fire = reg.register("Damage.Type.Fire");

        let mut container = GameplayTagContainer::default();
        container.add_temporary_tag(t_stunned, 1.5);
        assert!(container.has_exact(t_stunned));
        assert!(container.has_hierarchical(&reg, t_state));
        assert!(!container.has_hierarchical(&reg, t_fire));

        let exp1 = container.tick(1.0);
        assert!(exp1.is_empty());
        let exp2 = container.tick(0.6);
        assert_eq!(exp2, vec![t_stunned]);
        assert!(!container.has_hierarchical(&reg, t_state));
    }

    #[test]
    fn test_modifier_engine_deterministic_math_order() {
        let mods = vec![
            Modifier::additive("flat_sword", "equip.sword", 20.0), // 100 + 20 = 120
            Modifier {
                id: "pct_buff".into(),
                source_id: "buff.rage".into(),
                op: ModifierOp::Percent,
                magnitude: 50.0, // 120 * 1.5 = 180
                priority: 0,
                remaining_seconds: None,
                stack_policy: ModifierStackPolicy::Stack,
            },
            Modifier::multiplier("crit", "combat.crit", 2.0), // 180 * 2.0 = 360
            Modifier {
                id: "cap".into(),
                source_id: "rules.cap".into(),
                op: ModifierOp::Max,
                magnitude: 300.0, // clamped to 300
                priority: 0,
                remaining_seconds: None,
                stack_policy: ModifierStackPolicy::Stack,
            },
        ];
        assert!((evaluate_modifiers(100.0, &mods) - 300.0).abs() < 1e-4);
    }

    #[test]
    fn test_hierarchical_fsm_conditions_and_entity_timer_cleanup() {
        let mut reg = GameplayTagRegistry::new();
        let t_key = reg.register("Key.Silver");
        let mut tags = GameplayTagContainer::default();
        tags.add_tag(t_key);
        let vals = HashMap::new();
        let ctx = ConditionContext {
            tag_registry: &reg,
            tags: &tags,
            values: &vals,
            distance_to_target: Some(1.5),
            has_line_of_sight: true,
        };

        let mut fsm = StateMachine::new("Locked");
        fsm.add_state("Unlocked", None);
        fsm.add_state("Open", Some("Unlocked"));
        fsm.add_transition(StateTransition {
            from: "Locked".into(),
            to: "Open".into(),
            trigger_event: "Interact".into(),
            priority: 10,
            condition: Some(ConditionExpr::And(vec![
                ConditionExpr::HasTag(t_key),
                ConditionExpr::DistanceLe(2.0),
            ])),
        });

        assert!(fsm.send_event("Interact", Some(&ctx)));
        assert!(fsm.is_in_state("Open"));
        assert!(
            fsm.is_in_state("Unlocked"),
            "Hierarchical parent state must match"
        );

        let mut sched = GameplayTimerScheduler::default();
        sched.schedule("door_auto_close", Some(42), 2.0, false, false);
        assert_eq!(sched.active_count(), 1);
        sched.on_entity_destroyed(42);
        assert_eq!(sched.active_count(), 0);
    }
}
