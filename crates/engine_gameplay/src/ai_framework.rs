//! Shared, data-driven decision arbitration for gameplay agents.
//!
//! Behavior Trees, State Machines, State Trees and Utility AI all compile to the same
//! `DecisionChoice` contract. The runtime owns priority, interruption and active-task
//! transitions so these concerns are not reimplemented per decision model.

use engine_core::world::EntityId;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::{BTreeMap, BinaryHeap, HashMap};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum InterruptPolicy {
    Never,
    HigherPriority,
    AnyValidChoice,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DecisionChoice {
    pub action_id: String,
    pub priority: i16,
    pub score: f32,
    pub next_state: Option<String>,
    pub interrupt_policy: InterruptPolicy,
}

impl DecisionChoice {
    pub fn new(action_id: impl Into<String>, priority: i16) -> Self {
        Self {
            action_id: action_id.into(),
            priority,
            score: 0.0,
            next_state: None,
            interrupt_policy: InterruptPolicy::HigherPriority,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BehaviorBranch {
    pub conditions: Vec<String>,
    pub choice: DecisionChoice,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StateTransition {
    pub from: String,
    pub to: String,
    pub condition: String,
    pub choice: DecisionChoice,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StateTreeNode {
    pub id: String,
    pub parent: Option<String>,
    pub condition: Option<String>,
    pub choice: Option<DecisionChoice>,
    pub priority: i16,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UtilityOption {
    pub condition: Option<String>,
    pub score_curve: Vec<(f32, f32)>,
    pub choice: DecisionChoice,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum DecisionModel {
    /// Ordered selector of branches; conditions within a branch form a sequence.
    BehaviorTree {
        branches: Vec<BehaviorBranch>,
    },
    StateMachine {
        initial_state: String,
        transitions: Vec<StateTransition>,
        state_choices: BTreeMap<String, DecisionChoice>,
    },
    /// Parent conditions gate descendants; the deepest valid node with an action wins.
    StateTree {
        root_id: String,
        nodes: Vec<StateTreeNode>,
    },
    Utility {
        options: Vec<UtilityOption>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DecisionAsset {
    pub schema_version: u32,
    pub name: String,
    pub model: DecisionModel,
}

impl DecisionAsset {
    /// Loads and structurally validates a decision asset by its `.json` or `.ron` extension.
    pub fn load(path: impl AsRef<std::path::Path>) -> Result<Self, String> {
        let path = path.as_ref();
        let source = std::fs::read_to_string(path).map_err(|error| {
            format!("failed to read decision asset {}: {error}", path.display())
        })?;
        let extension = path
            .extension()
            .and_then(|ext| ext.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        let asset: Self = match extension.as_str() {
            "json" => serde_json::from_str(&source)
                .map_err(|error| format!("invalid decision asset JSON: {error}"))?,
            "ron" => ron::from_str(&source)
                .map_err(|error| format!("invalid decision asset RON: {error}"))?,
            _ => return Err("unsupported decision asset extension; expected .json or .ron".into()),
        };
        asset.validate()?;
        Ok(asset)
    }

    pub fn example_assets() -> BTreeMap<String, Self> {
        let bt = Self {
            schema_version: 1,
            name: "BT_Guard_Default".into(),
            model: DecisionModel::BehaviorTree {
                branches: vec![
                    BehaviorBranch {
                        conditions: vec!["low_health".into(), "threat_known".into()],
                        choice: DecisionChoice {
                            interrupt_policy: InterruptPolicy::AnyValidChoice,
                            ..DecisionChoice::new("retreat", 100)
                        },
                    },
                    BehaviorBranch {
                        conditions: vec!["has_line_of_sight".into()],
                        choice: DecisionChoice::new("engage", 80),
                    },
                    BehaviorBranch {
                        conditions: vec!["heard_noise".into()],
                        choice: DecisionChoice::new("investigate", 40),
                    },
                    BehaviorBranch {
                        conditions: vec![],
                        choice: DecisionChoice::new("patrol", 0),
                    },
                ],
            },
        };
        let sm = Self {
            schema_version: 1,
            name: "SM_Guard_Alert".into(),
            model: DecisionModel::StateMachine {
                initial_state: "patrol".into(),
                transitions: vec![
                    StateTransition {
                        from: "patrol".into(),
                        to: "investigate".into(),
                        condition: "heard_noise".into(),
                        choice: DecisionChoice::new("investigate", 40),
                    },
                    StateTransition {
                        from: "investigate".into(),
                        to: "combat".into(),
                        condition: "has_line_of_sight".into(),
                        choice: DecisionChoice::new("engage", 80),
                    },
                ],
                state_choices: BTreeMap::from([
                    ("patrol".into(), DecisionChoice::new("patrol", 0)),
                    ("investigate".into(), DecisionChoice::new("investigate", 40)),
                    ("combat".into(), DecisionChoice::new("combat_idle", 80)),
                ]),
            },
        };
        let st = Self {
            schema_version: 1,
            name: "ST_Guard_Tactics".into(),
            model: DecisionModel::StateTree {
                root_id: "root".into(),
                nodes: vec![
                    StateTreeNode {
                        id: "root".into(),
                        parent: None,
                        condition: None,
                        choice: None,
                        priority: 0,
                    },
                    StateTreeNode {
                        id: "aware".into(),
                        parent: Some("root".into()),
                        condition: Some("threat_known".into()),
                        choice: Some(DecisionChoice::new("investigate", 40)),
                        priority: 10,
                    },
                    StateTreeNode {
                        id: "attack".into(),
                        parent: Some("aware".into()),
                        condition: Some("has_line_of_sight".into()),
                        choice: Some(DecisionChoice::new("engage", 80)),
                        priority: 20,
                    },
                ],
            },
        };
        let utility = Self {
            schema_version: 1,
            name: "Utility_Citizen".into(),
            model: DecisionModel::Utility {
                options: vec![
                    UtilityOption {
                        condition: Some("threat_known".into()),
                        score_curve: vec![(0.0, 0.2), (1.0, 1.0)],
                        choice: DecisionChoice::new("flee", 60),
                    },
                    UtilityOption {
                        condition: Some("has_destination".into()),
                        score_curve: vec![(0.0, 1.0)],
                        choice: DecisionChoice::new("walk_to_destination", 20),
                    },
                    UtilityOption {
                        condition: None,
                        score_curve: vec![(0.0, 0.1)],
                        choice: DecisionChoice::new("idle", 0),
                    },
                ],
            },
        };
        [bt, sm, st, utility]
            .into_iter()
            .map(|asset| (asset.name.clone(), asset))
            .collect()
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version != 1 {
            return Err(format!(
                "unsupported decision asset schema {}",
                self.schema_version
            ));
        }
        match &self.model {
            DecisionModel::BehaviorTree { branches } if branches.is_empty() => {
                Err("behavior tree has no branches".into())
            }
            DecisionModel::StateMachine {
                initial_state,
                state_choices,
                ..
            } if initial_state.is_empty() || !state_choices.contains_key(initial_state) => {
                Err("state machine initial state has no action".into())
            }
            DecisionModel::StateTree { root_id, nodes } => {
                let ids: std::collections::HashSet<&str> =
                    nodes.iter().map(|n| n.id.as_str()).collect();
                if !ids.contains(root_id.as_str()) {
                    return Err("state tree root is missing".into());
                }
                if nodes
                    .iter()
                    .any(|n| n.parent.as_deref().is_some_and(|p| !ids.contains(p)))
                {
                    return Err("state tree references a missing parent".into());
                }
                for node in nodes {
                    let mut seen = std::collections::HashSet::new();
                    let mut cursor = Some(node.id.as_str());
                    while let Some(id) = cursor {
                        if !seen.insert(id) {
                            return Err(format!("state tree contains a parent cycle at '{id}'"));
                        }
                        cursor = nodes
                            .iter()
                            .find(|candidate| candidate.id == id)
                            .and_then(|candidate| candidate.parent.as_deref());
                    }
                }
                Ok(())
            }
            DecisionModel::Utility { options } if options.is_empty() => {
                Err("utility model has no options".into())
            }
            _ => Ok(()),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct DecisionRuntime {
    pub state: Option<String>,
    pub active: Option<DecisionChoice>,
    pub interrupt_count: u64,
    pub completed_actions: u64,
}

impl DecisionRuntime {
    /// Common deterministic winner selection used by priority-based BT/StateTree branches.
    pub fn select_highest_priority<T: Clone>(
        candidates: impl IntoIterator<Item = (T, i16, f32)>,
    ) -> Option<T> {
        candidates
            .into_iter()
            .filter(|(_, _, score)| score.is_finite())
            .max_by(|a, b| a.1.cmp(&b.1).then(a.2.total_cmp(&b.2)))
            .map(|(value, _, _)| value)
    }

    /// Evaluates one model, then applies the shared interrupt and priority rules.
    pub fn evaluate(
        &mut self,
        asset: &DecisionAsset,
        mut condition: impl FnMut(&str) -> bool,
        mut utility_value: impl FnMut(&[(f32, f32)]) -> f32,
    ) -> Result<Option<DecisionChoice>, String> {
        asset.validate()?;
        let candidate = match &asset.model {
            DecisionModel::BehaviorTree { branches } => branches
                .iter()
                .find(|b| b.conditions.iter().all(|c| condition(c)))
                .map(|b| b.choice.clone()),
            DecisionModel::StateMachine {
                initial_state,
                transitions,
                state_choices,
            } => {
                let current = self.state.as_deref().unwrap_or(initial_state);
                if let Some(t) = transitions
                    .iter()
                    .find(|t| t.from == current && condition(&t.condition))
                {
                    let mut choice = t.choice.clone();
                    choice.next_state = Some(t.to.clone());
                    Some(choice)
                } else {
                    state_choices.get(current).cloned()
                }
            }
            DecisionModel::StateTree { root_id, nodes } => {
                let by_id: HashMap<&str, &StateTreeNode> =
                    nodes.iter().map(|n| (n.id.as_str(), n)).collect();
                let mut valid = Vec::new();
                for node in nodes {
                    let mut cur = Some(node);
                    let mut depth = 0usize;
                    let mut ok = true;
                    while let Some(n) = cur {
                        if let Some(c) = &n.condition {
                            if !condition(c) {
                                ok = false;
                                break;
                            }
                        }
                        depth += 1;
                        cur = n.parent.as_deref().and_then(|p| by_id.get(p).copied());
                    }
                    if ok && node.id == *root_id || ok && node.choice.is_some() {
                        if let Some(choice) = &node.choice {
                            valid.push((depth, node.priority, choice.clone()));
                        }
                    }
                }
                valid
                    .into_iter()
                    .max_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)))
                    .map(|(_, _, c)| c)
            }
            DecisionModel::Utility { options } => options
                .iter()
                .filter(|o| o.condition.as_deref().is_none_or(&mut condition))
                .map(|o| {
                    let mut c = o.choice.clone();
                    c.score = utility_value(&o.score_curve);
                    c
                })
                .filter(|c| c.score.is_finite())
                .max_by(|a, b| {
                    a.score
                        .total_cmp(&b.score)
                        .then(a.priority.cmp(&b.priority))
                        .then_with(|| b.action_id.cmp(&a.action_id))
                }),
        };

        let Some(candidate) = candidate else {
            return Ok(self.active.clone());
        };
        let should_switch = match &self.active {
            None => true,
            Some(active) if active.action_id == candidate.action_id => false,
            Some(active) => match active.interrupt_policy {
                InterruptPolicy::Never => false,
                InterruptPolicy::HigherPriority => candidate.priority > active.priority,
                InterruptPolicy::AnyValidChoice => true,
            },
        };
        if should_switch {
            if self.active.is_some() {
                self.interrupt_count += 1;
            }
            self.state = candidate.next_state.clone().or_else(|| self.state.clone());
            self.active = Some(candidate);
        } else if self
            .active
            .as_ref()
            .is_some_and(|active| active.action_id == candidate.action_id)
        {
            self.state = candidate.next_state.clone().or_else(|| self.state.clone());
        }
        Ok(self.active.clone())
    }

    pub fn complete_active(&mut self) {
        if self.active.take().is_some() {
            self.completed_actions = self.completed_actions.saturating_add(1);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct AiTaskToken {
    pub id: u64,
    pub generation: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AsyncTaskStatus {
    Queued,
    Dispatched,
    Completed,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AsyncAiTask {
    pub token: AiTaskToken,
    pub agent: EntityId,
    pub priority: i16,
    pub status: AsyncTaskStatus,
    pub payload: String,
}

/// Budgeted dispatcher for work performed by external job/pathfinding workers. Tokens make
/// cancellation and stale completions safe across agent destruction/restart.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiTaskScheduler {
    pub max_dispatch_per_tick: usize,
    next_id: u64,
    generation_by_agent: HashMap<EntityId, u32>,
    tasks: BTreeMap<u64, AsyncAiTask>,
}

/// A bounded symbolic action used by the shared forward planner (GOAP-style).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanningAction {
    pub id: String,
    pub preconditions: BTreeMap<String, bool>,
    pub effects: BTreeMap<String, bool>,
    pub cost: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActionPlan {
    pub actions: Vec<String>,
    pub total_cost: f32,
    pub expanded_states: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlanningError {
    InvalidBudget,
    SearchBudgetExceeded,
    NoPlan,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum AiSimulationLod {
    Full,
    Reduced,
    Aggregate,
    Dormant,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AiLodInput {
    pub distance_m: f32,
    pub visible: bool,
    pub gameplay_relevant: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AiLodPolicy {
    pub full_radius_m: f32,
    pub reduced_radius_m: f32,
    pub aggregate_radius_m: f32,
    pub hysteresis_m: f32,
    pub visible_forces_full: bool,
}

impl Default for AiLodPolicy {
    fn default() -> Self {
        Self {
            full_radius_m: 25.0,
            reduced_radius_m: 100.0,
            aggregate_radius_m: 500.0,
            hysteresis_m: 5.0,
            visible_forces_full: true,
        }
    }
}

/// Chooses a simulation level from distance, camera visibility and explicit gameplay relevance.
/// Hysteresis applies to the previously active band to avoid boundary thrashing.
pub fn resolve_ai_lod(
    input: AiLodInput,
    previous: AiSimulationLod,
    policy: AiLodPolicy,
) -> AiSimulationLod {
    let d = if input.distance_m.is_finite() {
        input.distance_m.max(0.0)
    } else {
        f32::INFINITY
    };
    if input.gameplay_relevant || (input.visible && policy.visible_forces_full) {
        return AiSimulationLod::Full;
    }
    let h = policy.hysteresis_m.max(0.0);
    let full = policy.full_radius_m.max(0.0)
        + if previous == AiSimulationLod::Full {
            h
        } else {
            0.0
        };
    let reduced = policy.reduced_radius_m.max(policy.full_radius_m)
        + if previous == AiSimulationLod::Reduced {
            h
        } else {
            0.0
        };
    let aggregate = policy.aggregate_radius_m.max(policy.reduced_radius_m)
        + if previous == AiSimulationLod::Aggregate {
            h
        } else {
            0.0
        };
    if d <= full {
        AiSimulationLod::Full
    } else if d <= reduced {
        AiSimulationLod::Reduced
    } else if d <= aggregate {
        AiSimulationLod::Aggregate
    } else {
        AiSimulationLod::Dormant
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AiScheduleCandidate {
    pub agent: EntityId,
    pub lod: AiSimulationLod,
    pub priority: i16,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AiSchedulePolicy {
    pub full_interval_s: f32,
    pub reduced_interval_s: f32,
    pub aggregate_interval_s: f32,
    pub max_full_per_tick: usize,
    pub max_reduced_per_tick: usize,
    pub max_aggregate_per_tick: usize,
}

impl Default for AiSchedulePolicy {
    fn default() -> Self {
        Self {
            full_interval_s: 0.0,
            reduced_interval_s: 0.2,
            aggregate_interval_s: 1.0,
            max_full_per_tick: 128,
            max_reduced_per_tick: 256,
            max_aggregate_per_tick: 512,
        }
    }
}

#[derive(Debug, Default)]
pub struct AiSimulationScheduler {
    elapsed: HashMap<EntityId, f32>,
    last_lod: HashMap<EntityId, AiSimulationLod>,
}

impl AiSimulationScheduler {
    /// Returns due agents under per-LOD work budgets. Priority, starvation age, and stable ID
    /// ordering determine service; unselected work retains its elapsed time for fairness.
    pub fn schedule(
        &mut self,
        candidates: &[AiScheduleCandidate],
        dt_s: f32,
        policy: AiSchedulePolicy,
    ) -> Vec<EntityId> {
        let dt = if dt_s.is_finite() {
            dt_s.clamp(0.0, 0.25)
        } else {
            0.0
        };
        let live: std::collections::HashSet<_> =
            candidates.iter().map(|candidate| candidate.agent).collect();
        self.elapsed.retain(|agent, _| live.contains(agent));
        self.last_lod.retain(|agent, _| live.contains(agent));
        let mut due: Vec<(AiScheduleCandidate, f32)> = Vec::new();
        for candidate in candidates
            .iter()
            .filter(|candidate| candidate.lod != AiSimulationLod::Dormant)
        {
            let last = self.last_lod.insert(candidate.agent, candidate.lod);
            let elapsed = self.elapsed.entry(candidate.agent).or_insert(0.0);
            if last.is_some_and(|lod| lod != candidate.lod) {
                *elapsed = 0.0;
            }
            *elapsed = (*elapsed + dt).min(60.0);
            let interval = match candidate.lod {
                AiSimulationLod::Full => policy.full_interval_s,
                AiSimulationLod::Reduced => policy.reduced_interval_s,
                AiSimulationLod::Aggregate => policy.aggregate_interval_s,
                AiSimulationLod::Dormant => f32::INFINITY,
            };
            if interval <= 0.0 || *elapsed >= interval.max(0.0) {
                due.push((*candidate, *elapsed));
            }
        }
        due.sort_by(|(a, age_a), (b, age_b)| {
            age_b
                .total_cmp(age_a)
                .then_with(|| b.priority.cmp(&a.priority))
                .then_with(|| a.agent.cmp(&b.agent))
        });
        let mut counts = [0usize; 3];
        let budgets = [
            policy.max_full_per_tick,
            policy.max_reduced_per_tick,
            policy.max_aggregate_per_tick,
        ];
        let mut selected = Vec::new();
        for (candidate, _) in due {
            let index = match candidate.lod {
                AiSimulationLod::Full => 0,
                AiSimulationLod::Reduced => 1,
                AiSimulationLod::Aggregate => 2,
                AiSimulationLod::Dormant => continue,
            };
            if counts[index] >= budgets[index] {
                continue;
            }
            counts[index] += 1;
            self.elapsed.insert(candidate.agent, 0.0);
            selected.push(candidate.agent);
        }
        selected
    }
}

#[derive(Clone)]
struct PlannerNode {
    cost: f32,
    state: BTreeMap<String, bool>,
    actions: Vec<String>,
    order: u64,
}

impl PartialEq for PlannerNode {
    fn eq(&self, other: &Self) -> bool {
        self.order == other.order
    }
}
impl Eq for PlannerNode {}
impl PartialOrd for PlannerNode {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for PlannerNode {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .cost
            .total_cmp(&self.cost)
            .then_with(|| other.order.cmp(&self.order))
    }
}

/// Finds a minimum-cost plan by deterministic bounded Dijkstra search over boolean world facts.
/// Preconditions, effects and goals share the same fact IDs used by the typed AI blackboard.
pub fn plan_actions(
    initial: &BTreeMap<String, bool>,
    goal: &BTreeMap<String, bool>,
    actions: &[PlanningAction],
    max_expanded_states: usize,
    max_depth: usize,
) -> Result<ActionPlan, PlanningError> {
    if max_expanded_states == 0 || max_depth == 0 {
        return Err(PlanningError::InvalidBudget);
    }
    let mut ordered_actions: Vec<_> = actions
        .iter()
        .filter(|a| a.cost.is_finite() && a.cost >= 0.0 && !a.id.is_empty())
        .collect();
    ordered_actions.sort_by(|a, b| a.id.cmp(&b.id));
    let state_key = |state: &BTreeMap<String, bool>| {
        state
            .iter()
            .map(|(k, v)| (k.clone(), *v))
            .collect::<Vec<_>>()
    };
    let satisfies = |state: &BTreeMap<String, bool>, facts: &BTreeMap<String, bool>| {
        facts.iter().all(|(k, v)| state.get(k) == Some(v))
    };
    let mut open = BinaryHeap::new();
    let mut best = HashMap::from([(state_key(initial), 0.0_f32)]);
    let mut order = 0_u64;
    open.push(PlannerNode {
        cost: 0.0,
        state: initial.clone(),
        actions: Vec::new(),
        order,
    });
    let mut expanded = 0;
    while let Some(node) = open.pop() {
        if satisfies(&node.state, goal) {
            return Ok(ActionPlan {
                actions: node.actions,
                total_cost: node.cost,
                expanded_states: expanded,
            });
        }
        if node.actions.len() >= max_depth {
            continue;
        }
        expanded += 1;
        if expanded > max_expanded_states {
            return Err(PlanningError::SearchBudgetExceeded);
        }
        for action in &ordered_actions {
            if !satisfies(&node.state, &action.preconditions) {
                continue;
            }
            let mut next_state = node.state.clone();
            next_state.extend(action.effects.iter().map(|(k, v)| (k.clone(), *v)));
            let next_cost = node.cost + action.cost;
            let key = state_key(&next_state);
            if next_cost + 1e-6 >= best.get(&key).copied().unwrap_or(f32::INFINITY) {
                continue;
            }
            best.insert(key, next_cost);
            let mut next_actions = node.actions.clone();
            next_actions.push(action.id.clone());
            order = order.wrapping_add(1);
            open.push(PlannerNode {
                cost: next_cost,
                state: next_state,
                actions: next_actions,
                order,
            });
        }
    }
    Err(PlanningError::NoPlan)
}

impl Default for AiTaskScheduler {
    fn default() -> Self {
        Self {
            max_dispatch_per_tick: 8,
            next_id: 1,
            generation_by_agent: HashMap::new(),
            tasks: BTreeMap::new(),
        }
    }
}

impl AiTaskScheduler {
    pub fn submit(
        &mut self,
        agent: EntityId,
        priority: i16,
        payload: impl Into<String>,
    ) -> AiTaskToken {
        let generation = *self.generation_by_agent.entry(agent).or_insert(0);
        let token = AiTaskToken {
            id: self.next_id,
            generation,
        };
        self.next_id = self.next_id.saturating_add(1);
        self.tasks.insert(
            token.id,
            AsyncAiTask {
                token,
                agent,
                priority,
                status: AsyncTaskStatus::Queued,
                payload: payload.into(),
            },
        );
        token
    }

    pub fn dispatch_tick(&mut self) -> Vec<AsyncAiTask> {
        let mut queued: Vec<_> = self
            .tasks
            .values()
            .filter(|t| t.status == AsyncTaskStatus::Queued)
            .map(|t| (t.priority, t.token.id))
            .collect();
        queued.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        let mut dispatched = Vec::new();
        for (_, id) in queued.into_iter().take(self.max_dispatch_per_tick) {
            if let Some(task) = self.tasks.get_mut(&id) {
                task.status = AsyncTaskStatus::Dispatched;
                dispatched.push(task.clone());
            }
        }
        dispatched
    }

    pub fn complete(&mut self, token: AiTaskToken, success: bool) -> bool {
        let Some(task) = self.tasks.get_mut(&token.id) else {
            return false;
        };
        if task.token != token || task.status != AsyncTaskStatus::Dispatched {
            return false;
        }
        task.status = if success {
            AsyncTaskStatus::Completed
        } else {
            AsyncTaskStatus::Failed
        };
        true
    }

    pub fn cancel_agent(&mut self, agent: EntityId) -> usize {
        let generation = self.generation_by_agent.entry(agent).or_insert(0);
        *generation = generation.wrapping_add(1);
        let mut cancelled = 0;
        for task in self.tasks.values_mut().filter(|t| {
            t.agent == agent
                && matches!(
                    t.status,
                    AsyncTaskStatus::Queued | AsyncTaskStatus::Dispatched
                )
        }) {
            task.status = AsyncTaskStatus::Cancelled;
            cancelled += 1;
        }
        cancelled
    }

    pub fn task(&self, token: AiTaskToken) -> Option<&AsyncAiTask> {
        self.tasks.get(&token.id).filter(|t| t.token == token)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_decision_model_flows_through_shared_priority_and_interrupt_runtime() {
        let asset = DecisionAsset {
            schema_version: 1,
            name: "utility".into(),
            model: DecisionModel::Utility {
                options: vec![
                    UtilityOption {
                        condition: Some("can_flee".into()),
                        score_curve: vec![(0.0, 0.6)],
                        choice: DecisionChoice::new("flee", 10),
                    },
                    UtilityOption {
                        condition: Some("can_attack".into()),
                        score_curve: vec![(0.0, 0.9)],
                        choice: DecisionChoice::new("attack", 5),
                    },
                ],
            },
        };
        let mut runtime = DecisionRuntime::default();
        let choice = runtime
            .evaluate(
                &asset,
                |id| id == "can_flee" || id == "can_attack",
                |curve| curve.first().map(|p| p.1).unwrap_or(0.0),
            )
            .unwrap();
        assert_eq!(choice.unwrap().action_id, "attack");
    }

    #[test]
    fn behavior_tree_and_state_machine_share_interrupt_semantics() {
        let bt = DecisionAsset {
            schema_version: 1,
            name: "selector".into(),
            model: DecisionModel::BehaviorTree {
                branches: vec![
                    BehaviorBranch {
                        conditions: vec!["panic".into()],
                        choice: DecisionChoice {
                            interrupt_policy: InterruptPolicy::HigherPriority,
                            ..DecisionChoice::new("flee", 100)
                        },
                    },
                    BehaviorBranch {
                        conditions: vec!["has_target".into()],
                        choice: DecisionChoice::new("approach", 20),
                    },
                ],
            },
        };
        let sm = DecisionAsset {
            schema_version: 1,
            name: "combat states".into(),
            model: DecisionModel::StateMachine {
                initial_state: "idle".into(),
                transitions: vec![StateTransition {
                    from: "idle".into(),
                    to: "combat".into(),
                    condition: "has_target".into(),
                    choice: DecisionChoice {
                        interrupt_policy: InterruptPolicy::AnyValidChoice,
                        ..DecisionChoice::new("engage", 50)
                    },
                }],
                state_choices: BTreeMap::from([
                    ("idle".into(), DecisionChoice::new("wait", 1)),
                    ("combat".into(), DecisionChoice::new("combat_idle", 10)),
                ]),
            },
        };
        let mut runtime = DecisionRuntime::default();
        let selected = runtime
            .evaluate(&bt, |id| id == "has_target", |_| 0.0)
            .unwrap()
            .unwrap();
        assert_eq!(selected.action_id, "approach");
        let selected = runtime
            .evaluate(&sm, |id| id == "has_target", |_| 0.0)
            .unwrap()
            .unwrap();
        assert_eq!(selected.action_id, "engage");
        assert_eq!(runtime.state.as_deref(), Some("combat"));
        assert_eq!(runtime.interrupt_count, 1);
    }

    #[test]
    fn state_tree_rejects_parent_cycles_and_selects_deepest_valid_action() {
        let asset = DecisionAsset {
            schema_version: 1,
            name: "state tree".into(),
            model: DecisionModel::StateTree {
                root_id: "root".into(),
                nodes: vec![
                    StateTreeNode {
                        id: "root".into(),
                        parent: None,
                        condition: None,
                        choice: None,
                        priority: 0,
                    },
                    StateTreeNode {
                        id: "combat".into(),
                        parent: Some("root".into()),
                        condition: Some("has_target".into()),
                        choice: Some(DecisionChoice::new("combat", 20)),
                        priority: 5,
                    },
                    StateTreeNode {
                        id: "attack".into(),
                        parent: Some("combat".into()),
                        condition: Some("in_range".into()),
                        choice: Some(DecisionChoice::new("attack", 30)),
                        priority: 0,
                    },
                ],
            },
        };
        let mut runtime = DecisionRuntime::default();
        let selected = runtime
            .evaluate(&asset, |id| id == "has_target" || id == "in_range", |_| 0.0)
            .unwrap()
            .unwrap();
        assert_eq!(selected.action_id, "attack");
        let mut cyclic = asset.clone();
        if let DecisionModel::StateTree { nodes, .. } = &mut cyclic.model {
            nodes[0].parent = Some("attack".into());
        }
        assert!(cyclic.validate().unwrap_err().contains("cycle"));
    }

    #[test]
    fn bounded_action_planner_finds_lowest_cost_fact_plan() {
        let initial = BTreeMap::from([("has_key".into(), false), ("door_open".into(), false)]);
        let goal = BTreeMap::from([("door_open".into(), true)]);
        let actions = vec![
            PlanningAction {
                id: "break_door".into(),
                preconditions: BTreeMap::new(),
                effects: BTreeMap::from([("door_open".into(), true)]),
                cost: 9.0,
            },
            PlanningAction {
                id: "take_key".into(),
                preconditions: BTreeMap::new(),
                effects: BTreeMap::from([("has_key".into(), true)]),
                cost: 1.0,
            },
            PlanningAction {
                id: "unlock_door".into(),
                preconditions: BTreeMap::from([("has_key".into(), true)]),
                effects: BTreeMap::from([("door_open".into(), true)]),
                cost: 1.0,
            },
        ];
        let plan = plan_actions(&initial, &goal, &actions, 32, 4).unwrap();
        assert_eq!(plan.actions, vec!["take_key", "unlock_door"]);
        assert_eq!(plan.total_cost, 2.0);
        assert_eq!(
            plan_actions(&initial, &goal, &actions, 0, 4),
            Err(PlanningError::InvalidBudget)
        );
    }

    #[test]
    fn ai_lod_uses_visibility_relevance_and_hysteresis_and_scheduler_is_fair() {
        let policy = AiLodPolicy {
            full_radius_m: 20.0,
            reduced_radius_m: 60.0,
            aggregate_radius_m: 200.0,
            hysteresis_m: 4.0,
            visible_forces_full: true,
        };
        assert_eq!(
            resolve_ai_lod(
                AiLodInput {
                    distance_m: 23.0,
                    visible: false,
                    gameplay_relevant: false
                },
                AiSimulationLod::Full,
                policy
            ),
            AiSimulationLod::Full
        );
        assert_eq!(
            resolve_ai_lod(
                AiLodInput {
                    distance_m: 500.0,
                    visible: true,
                    gameplay_relevant: false
                },
                AiSimulationLod::Dormant,
                policy
            ),
            AiSimulationLod::Full
        );
        assert_eq!(
            resolve_ai_lod(
                AiLodInput {
                    distance_m: 500.0,
                    visible: false,
                    gameplay_relevant: true
                },
                AiSimulationLod::Dormant,
                policy
            ),
            AiSimulationLod::Full
        );
        assert_eq!(
            resolve_ai_lod(
                AiLodInput {
                    distance_m: 500.0,
                    visible: false,
                    gameplay_relevant: false
                },
                AiSimulationLod::Aggregate,
                policy
            ),
            AiSimulationLod::Dormant
        );

        let mut scheduler = AiSimulationScheduler::default();
        let policy = AiSchedulePolicy {
            max_full_per_tick: 1,
            full_interval_s: 0.0,
            max_reduced_per_tick: 0,
            max_aggregate_per_tick: 0,
            ..Default::default()
        };
        let candidates = [
            AiScheduleCandidate {
                agent: EntityId::from_u128(1),
                lod: AiSimulationLod::Full,
                priority: 100,
            },
            AiScheduleCandidate {
                agent: EntityId::from_u128(2),
                lod: AiSimulationLod::Full,
                priority: 1,
            },
        ];
        assert_eq!(
            scheduler.schedule(&candidates, 0.016, policy),
            vec![EntityId::from_u128(1)]
        );
        assert_eq!(
            scheduler.schedule(&candidates, 0.016, policy),
            vec![EntityId::from_u128(2)]
        );
    }

    #[test]
    fn async_scheduler_orders_by_priority_and_rejects_stale_completions() {
        let agent = EntityId::from_u128(42);
        let mut scheduler = AiTaskScheduler {
            max_dispatch_per_tick: 1,
            ..Default::default()
        };
        let low = scheduler.submit(agent, 1, "path low");
        let high = scheduler.submit(agent, 20, "path high");
        assert_eq!(scheduler.dispatch_tick()[0].token, high);
        assert_eq!(scheduler.cancel_agent(agent), 2);
        assert!(!scheduler.complete(high, true));
        assert_eq!(
            scheduler.task(low).unwrap().status,
            AsyncTaskStatus::Cancelled
        );
    }
}
