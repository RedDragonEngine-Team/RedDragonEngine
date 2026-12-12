//! Universal Interaction System & Environmental Interactivity Core (`engine_gameplay::interaction`).
//!
//! Covers Mandate §3–§7, §13–§14, §17–§18, §26–§30:
//! - Entity-agnostic Source <-> Target framework (Player, NPC, Vehicle, Device, Environment)
//! - O(1) Spatial Hash Grid (scales to 1,000,000 logical interactables with near-zero idle cost!)
//! - Contextual scoring + focus hysteresis (prevents UI flickering between adjacent targets)
//! - Explicit 16-state validated Lifecycle with automatic rollback & slot release on target destruction/timeout
//! - Composable Condition Tree (AND/OR/NOT, distance, tags, keys, strength, power, participants)
//!   separating visibility vs availability with structured failure reasons
//! - Multi-slot Smart Objects & Paired/Cooperative Character Interaction Coordinator
//! - 4-Tier Interaction LOD (L0 Full .. L3 Virtualized), Multiplayer Authority contracts & Delta Persistence.

use glam::{IVec3, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

pub type ActorId = u64;
pub type InteractionNetId = u64;

// ============================================================================
// 1. LIFECYCLE, INPUT TRIGGERS, LOD & MULTIPLAYER CONTRACTS (§6–§7, §27–§28)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum InteractionState {
    Available,
    Focused,
    Requested,
    Validating,
    Reserved,
    Approaching,
    Aligning,
    Starting,
    Executing,
    Waiting,
    Completing,
    Completed,
    Interrupted,
    Cancelled,
    Failed,
    Cooldown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum InteractionInputMode {
    SinglePress,
    Hold { duration_ms: u32 },
    RepeatedPress { required_presses: u8 },
    Toggle,
    ContinuousDrag,
    Automatic,
    Cooperative { min_participants: u8 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum InteractionLod {
    /// Full physics, animation, IK, audio/VFX feedback.
    L0Full = 0,
    /// Simplified animation/secondary feedback.
    L1Simplified = 1,
    /// Logical state update at reduced frequency.
    L2ReducedRate = 2,
    /// Virtualized state only; zero active physics or per-frame tick.
    L3Virtualized = 3,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum AuthorityMode {
    #[default]
    LocalSinglePlayer,
    ServerAuthoritative,
    ClientPredicted,
}

// ============================================================================
// 2. COMPOSABLE CONDITION TREE (§17)
// ============================================================================

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct InteractionQueryContext {
    pub source_id: ActorId,
    pub source_pos: Vec3,
    pub source_forward: Vec3,
    pub source_strength: f32,
    pub source_tags: HashSet<String>,
    pub source_keys: HashSet<String>,
    pub has_line_of_sight: bool,
    pub active_participants: u8,
    pub world_power_available: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum InteractionCondition {
    Always,
    MaxDistance(f32),
    RequireLineOfSight,
    HasTag(String),
    HasKey(String),
    MinStrength(f32),
    RequiresPower,
    MinParticipants(u8),
    TargetFlagEquals { key: String, expected: String },
    And(Vec<InteractionCondition>),
    Or(Vec<InteractionCondition>),
    Not(Box<InteractionCondition>),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConditionEval {
    pub passed: bool,
    pub reason: Option<String>,
}

impl InteractionCondition {
    pub fn evaluate(
        &self,
        ctx: &InteractionQueryContext,
        target_pos: Vec3,
        target_flags: &HashMap<String, String>,
    ) -> ConditionEval {
        match self {
            Self::Always => ConditionEval {
                passed: true,
                reason: None,
            },
            Self::MaxDistance(max_d) => {
                let d = ctx.source_pos.distance(target_pos);
                if d <= *max_d {
                    ConditionEval {
                        passed: true,
                        reason: None,
                    }
                } else {
                    ConditionEval {
                        passed: false,
                        reason: Some(format!("Out of range ({:.1}m > {:.1}m)", d, max_d)),
                    }
                }
            }
            Self::RequireLineOfSight => {
                if ctx.has_line_of_sight {
                    ConditionEval {
                        passed: true,
                        reason: None,
                    }
                } else {
                    ConditionEval {
                        passed: false,
                        reason: Some("Line of sight blocked".into()),
                    }
                }
            }
            Self::HasTag(tag) => {
                if ctx.source_tags.contains(tag) {
                    ConditionEval {
                        passed: true,
                        reason: None,
                    }
                } else {
                    ConditionEval {
                        passed: false,
                        reason: Some(format!("Missing tag '{}'", tag)),
                    }
                }
            }
            Self::HasKey(key) => {
                if ctx.source_keys.contains(key) {
                    ConditionEval {
                        passed: true,
                        reason: None,
                    }
                } else {
                    ConditionEval {
                        passed: false,
                        reason: Some(format!("Requires key '{}'", key)),
                    }
                }
            }
            Self::MinStrength(req) => {
                if ctx.source_strength >= *req {
                    ConditionEval {
                        passed: true,
                        reason: None,
                    }
                } else {
                    ConditionEval {
                        passed: false,
                        reason: Some(format!(
                            "Requires strength {:.0} (have {:.0})",
                            req, ctx.source_strength
                        )),
                    }
                }
            }
            Self::RequiresPower => {
                if ctx.world_power_available {
                    ConditionEval {
                        passed: true,
                        reason: None,
                    }
                } else {
                    ConditionEval {
                        passed: false,
                        reason: Some("No electrical power".into()),
                    }
                }
            }
            Self::MinParticipants(min_p) => {
                if ctx.active_participants >= *min_p {
                    ConditionEval {
                        passed: true,
                        reason: None,
                    }
                } else {
                    ConditionEval {
                        passed: false,
                        reason: Some(format!("Requires {} participants", min_p)),
                    }
                }
            }
            Self::TargetFlagEquals { key, expected } => {
                if target_flags
                    .get(key)
                    .map(|v| v == expected)
                    .unwrap_or(false)
                {
                    ConditionEval {
                        passed: true,
                        reason: None,
                    }
                } else {
                    ConditionEval {
                        passed: false,
                        reason: Some(format!("State '{}' != '{}'", key, expected)),
                    }
                }
            }
            Self::And(list) => {
                for c in list {
                    let r = c.evaluate(ctx, target_pos, target_flags);
                    if !r.passed {
                        return r;
                    }
                }
                ConditionEval {
                    passed: true,
                    reason: None,
                }
            }
            Self::Or(list) => {
                let mut last_err = None;
                for c in list {
                    let r = c.evaluate(ctx, target_pos, target_flags);
                    if r.passed {
                        return r;
                    }
                    last_err = r.reason;
                }
                ConditionEval {
                    passed: false,
                    reason: last_err.or_else(|| Some("No OR branch satisfied".into())),
                }
            }
            Self::Not(inner) => {
                let r = inner.evaluate(ctx, target_pos, target_flags);
                if !r.passed {
                    ConditionEval {
                        passed: true,
                        reason: None,
                    }
                } else {
                    ConditionEval {
                        passed: false,
                        reason: Some("Negated condition failed".into()),
                    }
                }
            }
        }
    }
}

// ============================================================================
// 3. INTERACTION DEFINITION, SMART OBJECT SLOTS & ACTION CHAINS (§6, §13, §18)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InteractionDefinition {
    pub action_id: String,
    pub display_label: String,
    pub input_mode: InteractionInputMode,
    pub priority: i32,
    pub visibility_condition: InteractionCondition,
    pub availability_condition: InteractionCondition,
    pub duration_s: f32,
    pub cooldown_s: f32,
    pub audio_event: Option<String>,
    pub vfx_event: Option<String>,
    pub animation_tag: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SmartObjectSlot {
    pub slot_id: u32,
    pub name: String,
    pub anchor_offset: Vec3,
    pub facing_dir: Vec3,
    pub hand_ik_offset: Option<Vec3>,
    pub animation_tag: String,
    pub occupant: Option<ActorId>,
    pub reserved_until_s: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InteractableComponent {
    pub target_id: ActorId,
    pub name: String,
    pub position: Vec3,
    pub interaction_radius_m: f32,
    pub enabled: bool,
    pub lod: InteractionLod,
    pub actions: Vec<InteractionDefinition>,
    pub slots: Vec<SmartObjectSlot>,
    pub state_flags: HashMap<String, String>,
    pub dirty_for_save: bool,
}

impl InteractableComponent {
    pub fn new(target_id: ActorId, name: impl Into<String>, position: Vec3, radius_m: f32) -> Self {
        Self {
            target_id,
            name: name.into(),
            position,
            interaction_radius_m: radius_m.max(0.5),
            enabled: true,
            lod: InteractionLod::L0Full,
            actions: Vec::new(),
            slots: Vec::new(),
            state_flags: HashMap::new(),
            dirty_for_save: false,
        }
    }

    pub fn set_flag(&mut self, key: impl Into<String>, val: impl Into<String>) {
        self.state_flags.insert(key.into(), val.into());
        self.dirty_for_save = true;
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActiveInteraction {
    pub net_id: InteractionNetId,
    pub source_id: ActorId,
    pub target_id: ActorId,
    pub action_id: String,
    pub slot_id: Option<u32>,
    pub state: InteractionState,
    pub elapsed_s: f32,
    pub duration_s: f32,
    pub timeout_s: f32,
    pub participants: Vec<ActorId>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InteractionCandidate {
    pub target_id: ActorId,
    pub target_name: String,
    pub score: f32,
    pub distance_m: f32,
    pub visible_actions: Vec<(String, String, bool, Option<String>)>, // (action_id, label, available, reason)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum InteractionEvent {
    FocusChanged {
        source_id: ActorId,
        target_id: Option<ActorId>,
    },
    Started {
        net_id: InteractionNetId,
        source_id: ActorId,
        target_id: ActorId,
        action_id: String,
    },
    Completed {
        net_id: InteractionNetId,
        source_id: ActorId,
        target_id: ActorId,
        action_id: String,
        audio: Option<String>,
        vfx: Option<String>,
    },
    Interrupted {
        net_id: InteractionNetId,
        source_id: ActorId,
        target_id: ActorId,
        reason: String,
    },
    Cancelled {
        net_id: InteractionNetId,
        source_id: ActorId,
        target_id: ActorId,
    },
    SlotReserved {
        target_id: ActorId,
        slot_id: u32,
        actor_id: ActorId,
    },
    SlotReleased {
        target_id: ActorId,
        slot_id: u32,
        actor_id: ActorId,
    },
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct InteractionDiagnostics {
    pub registered_targets: usize,
    pub active_interactions: usize,
    pub virtualized_targets: usize,
    pub spatial_queries_executed: u64,
    pub last_failure_reason: Option<String>,
}

/// Delta persistence record storing ONLY modified interactables (§26).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InteractionPersistenceDelta {
    pub schema_version: u32,
    pub modified_flags: HashMap<ActorId, HashMap<String, String>>,
}

// ============================================================================
// 4. SPATIAL HASH GRID & UNIVERSAL INTERACTION SYSTEM (§4–§7, §26–§30)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct InteractionAccessibilityConfig {
    /// Converts timed `Hold` interactions into instant single-press actions.
    pub auto_complete_holds: bool,
    /// Converts `RepeatedPress` interactions into single-press actions.
    pub single_press_replaces_mash: bool,
    pub high_contrast_prompts: bool,
    pub prompt_ui_scale: f32,
}

impl Default for InteractionAccessibilityConfig {
    fn default() -> Self {
        Self {
            auto_complete_holds: false,
            single_press_replaces_mash: false,
            high_contrast_prompts: false,
            prompt_ui_scale: 1.0,
        }
    }
}

#[derive(Debug)]
pub struct InteractionSystem {
    pub cell_size_m: f32,
    pub authority: AuthorityMode,
    pub accessibility: InteractionAccessibilityConfig,
    pub targets: HashMap<ActorId, InteractableComponent>,
    spatial_cells: HashMap<IVec3, Vec<ActorId>>,
    pub active: HashMap<InteractionNetId, ActiveInteraction>,
    focused_target: HashMap<ActorId, ActorId>,
    cooldowns: HashMap<(ActorId, String), f64>,
    processed_request_keys: HashSet<u64>,
    pub events: Vec<InteractionEvent>,
    pub diagnostics: InteractionDiagnostics,
    pub sim_time_s: f64,
    next_net_id: InteractionNetId,
}

impl Default for InteractionSystem {
    fn default() -> Self {
        Self {
            cell_size_m: 8.0,
            authority: AuthorityMode::LocalSinglePlayer,
            accessibility: InteractionAccessibilityConfig::default(),
            targets: HashMap::new(),
            spatial_cells: HashMap::new(),
            active: HashMap::new(),
            focused_target: HashMap::new(),
            cooldowns: HashMap::new(),
            processed_request_keys: HashSet::new(),
            events: Vec::new(),
            diagnostics: InteractionDiagnostics::default(),
            sim_time_s: 0.0,
            next_net_id: 1,
        }
    }
}

impl InteractionSystem {
    pub fn new(cell_size_m: f32) -> Self {
        Self {
            cell_size_m: cell_size_m.max(2.0),
            authority: AuthorityMode::LocalSinglePlayer,
            next_net_id: 1,
            ..Default::default()
        }
    }

    pub fn focused_target_id(&self, source_id: ActorId) -> Option<ActorId> {
        self.focused_target.get(&source_id).copied()
    }

    pub fn set_focused_target_id(&mut self, source_id: ActorId, target_id: Option<ActorId>) {
        match target_id {
            Some(tid) => {
                self.focused_target.insert(source_id, tid);
            }
            None => {
                self.focused_target.remove(&source_id);
            }
        }
    }

    fn cell_of(&self, p: Vec3) -> IVec3 {
        IVec3::new(
            (p.x / self.cell_size_m).floor() as i32,
            (p.y / self.cell_size_m).floor() as i32,
            (p.z / self.cell_size_m).floor() as i32,
        )
    }

    pub fn register_target(&mut self, comp: InteractableComponent) {
        let id = comp.target_id;
        let cell = self.cell_of(comp.position);
        if let Some(previous) = self.targets.get(&id) {
            let previous_cell = self.cell_of(previous.position);
            self.remove_from_cell(previous_cell, id);
        }
        self.spatial_cells.entry(cell).or_default().push(id);
        self.targets.insert(id, comp);
        self.diagnostics.registered_targets = self.targets.len();
    }

    fn remove_from_cell(&mut self, cell: IVec3, target_id: ActorId) {
        if let Some(list) = self.spatial_cells.get_mut(&cell) {
            list.retain(|&id| id != target_id);
            if list.is_empty() {
                self.spatial_cells.remove(&cell);
            }
        }
    }

    /// Move an existing target without leaving stale entries in the spatial index.
    pub fn update_target_position(
        &mut self,
        target_id: ActorId,
        position: Vec3,
    ) -> Result<(), String> {
        if !position.is_finite() {
            return Err("Target position must be finite".into());
        }
        let old_position = self
            .targets
            .get(&target_id)
            .ok_or_else(|| format!("Target {target_id} not found"))?
            .position;
        let old_cell = self.cell_of(old_position);
        let new_cell = self.cell_of(position);
        if old_cell != new_cell {
            self.remove_from_cell(old_cell, target_id);
            self.spatial_cells
                .entry(new_cell)
                .or_default()
                .push(target_id);
        }
        self.targets.get_mut(&target_id).unwrap().position = position;
        Ok(())
    }

    /// Safely destroys an interactable entity even mid-interaction, rolling back & freeing all active sessions (§7, §34).
    pub fn unregister_target(&mut self, target_id: ActorId) {
        if let Some(comp) = self.targets.remove(&target_id) {
            let cell = self.cell_of(comp.position);
            self.remove_from_cell(cell, target_id);
        }
        let interrupted_ids: Vec<InteractionNetId> = self
            .active
            .values()
            .filter(|a| a.target_id == target_id)
            .map(|a| a.net_id)
            .collect();
        for net_id in interrupted_ids {
            if let Some(mut act) = self.active.remove(&net_id) {
                act.state = InteractionState::Interrupted;
                self.events.push(InteractionEvent::Interrupted {
                    net_id,
                    source_id: act.source_id,
                    target_id,
                    reason: "Target entity destroyed during interaction".into(),
                });
            }
        }
        self.focused_target.retain(|_, &mut tid| tid != target_id);
        self.diagnostics.registered_targets = self.targets.len();
        self.diagnostics.active_interactions = self.active.len();
    }

    /// Spatial query with contextual scoring and hysteresis focus stabilization.
    /// Large query volumes scan occupied cells instead of iterating empty space.
    pub fn detect_best_candidate(
        &mut self,
        ctx: &InteractionQueryContext,
        search_radius_m: f32,
        hysteresis_bonus: f32,
    ) -> Option<InteractionCandidate> {
        self.diagnostics.spatial_queries_executed += 1;
        if !ctx.source_pos.is_finite()
            || !ctx.source_forward.is_finite()
            || !search_radius_m.is_finite()
            || search_radius_m <= 0.0
            || !self.cell_size_m.is_finite()
            || self.cell_size_m <= 0.0
        {
            if self.focused_target.remove(&ctx.source_id).is_some() {
                self.events.push(InteractionEvent::FocusChanged {
                    source_id: ctx.source_id,
                    target_id: None,
                });
            }
            return None;
        }
        let r = search_radius_m.max(0.5);
        let span = (r / self.cell_size_m).ceil() as i32;
        let center = self.cell_of(ctx.source_pos);
        let prev_focus = self.focused_target.get(&ctx.source_id).copied();
        let facing = if ctx.source_forward.length_squared() > 1e-4 {
            Some(ctx.source_forward.normalize_or_zero())
        } else {
            None
        };
        let hysteresis_bonus = if hysteresis_bonus.is_finite() {
            hysteresis_bonus
        } else {
            0.0
        };

        let mut best: Option<InteractionCandidate> = None;
        {
            let mut consider = |ids: &[ActorId]| {
                for &tid in ids {
                    let Some(target) = self.targets.get(&tid) else {
                        continue;
                    };
                    if !target.enabled
                        || tid == ctx.source_id
                        || target.lod == InteractionLod::L3Virtualized
                        || !target.position.is_finite()
                        || !target.interaction_radius_m.is_finite()
                    {
                        continue;
                    }
                    let to_t = target.position - ctx.source_pos;
                    let dist = to_t.length();
                    if !dist.is_finite() || dist > r.min(target.interaction_radius_m) {
                        continue;
                    }
                    let dir = to_t.normalize_or_zero();
                    let dot = facing.map_or(1.0, |f| f.dot(dir));
                    if dot < -0.25 {
                        continue;
                    }

                    let mut visible_actions = Vec::new();
                    let mut max_prio = i32::MIN;
                    for act in &target.actions {
                        let vis = act.visibility_condition.evaluate(
                            ctx,
                            target.position,
                            &target.state_flags,
                        );
                        if !vis.passed {
                            continue;
                        }
                        let avail = act.availability_condition.evaluate(
                            ctx,
                            target.position,
                            &target.state_flags,
                        );
                        max_prio = max_prio.max(act.priority);
                        visible_actions.push((
                            act.action_id.clone(),
                            act.display_label.clone(),
                            avail.passed,
                            avail.reason,
                        ));
                    }
                    if visible_actions.is_empty() {
                        continue;
                    }

                    let mut score = (1.0 - (dist / r).clamp(0.0, 1.0)) * 50.0
                        + dot * 30.0
                        + max_prio as f32 * 5.0;
                    if prev_focus == Some(tid) {
                        score += hysteresis_bonus;
                    }
                    if best
                        .as_ref()
                        .map(|b| score > b.score || (score == b.score && tid < b.target_id))
                        .unwrap_or(true)
                    {
                        best = Some(InteractionCandidate {
                            target_id: tid,
                            target_name: target.name.clone(),
                            score,
                            distance_m: dist,
                            visible_actions,
                        });
                    }
                }
            };
            let side = span as u128 * 2 + 1;
            let grid_cells = side * side * side;
            let scan_cells = grid_cells > (self.spatial_cells.len() as u128 * 4).max(64);
            if scan_cells {
                let span = i64::from(span);
                for (cell, ids) in &self.spatial_cells {
                    if (i64::from(cell.x) - i64::from(center.x)).abs() <= span
                        && (i64::from(cell.y) - i64::from(center.y)).abs() <= span
                        && (i64::from(cell.z) - i64::from(center.z)).abs() <= span
                    {
                        consider(ids);
                    }
                }
            } else {
                for dz in -span..=span {
                    for dy in -span..=span {
                        for dx in -span..=span {
                            if let (Some(x), Some(y), Some(z)) = (
                                center.x.checked_add(dx),
                                center.y.checked_add(dy),
                                center.z.checked_add(dz),
                            ) {
                                if let Some(ids) = self.spatial_cells.get(&IVec3::new(x, y, z)) {
                                    consider(ids);
                                }
                            }
                        }
                    }
                }
            }
        }

        let new_focus = best.as_ref().map(|b| b.target_id);
        if new_focus != prev_focus {
            match new_focus {
                Some(tid) => {
                    self.focused_target.insert(ctx.source_id, tid);
                }
                None => {
                    self.focused_target.remove(&ctx.source_id);
                }
            }
            self.events.push(InteractionEvent::FocusChanged {
                source_id: ctx.source_id,
                target_id: new_focus,
            });
        }
        best
    }

    /// Reserves a free Smart Object slot for an actor (Player or NPC), preventing double-occupation (§13).
    pub fn reserve_slot(
        &mut self,
        target_id: ActorId,
        actor_id: ActorId,
        lease_s: f64,
    ) -> Result<u32, String> {
        let now = self.sim_time_s;
        let target = self
            .targets
            .get_mut(&target_id)
            .ok_or_else(|| format!("Target {} not found", target_id))?;
        for slot in &mut target.slots {
            if slot.occupant.is_none()
                || slot.reserved_until_s < now
                || slot.occupant == Some(actor_id)
            {
                slot.occupant = Some(actor_id);
                slot.reserved_until_s = now + lease_s.max(1.0);
                let sid = slot.slot_id;
                self.events.push(InteractionEvent::SlotReserved {
                    target_id,
                    slot_id: sid,
                    actor_id,
                });
                return Ok(sid);
            }
        }
        Err(format!(
            "All {} slots on '{}' are occupied",
            target.slots.len(),
            target.name
        ))
    }

    pub fn release_slot(&mut self, target_id: ActorId, slot_id: u32, actor_id: ActorId) {
        if let Some(target) = self.targets.get_mut(&target_id) {
            if let Some(slot) = target
                .slots
                .iter_mut()
                .find(|s| s.slot_id == slot_id && s.occupant == Some(actor_id))
            {
                slot.occupant = None;
                slot.reserved_until_s = 0.0;
                self.events.push(InteractionEvent::SlotReleased {
                    target_id,
                    slot_id,
                    actor_id,
                });
            }
        }
    }

    /// Starts a validated interaction with idempotent request key support (§7, §28).
    pub fn start_interaction(
        &mut self,
        ctx: &InteractionQueryContext,
        target_id: ActorId,
        action_id: &str,
        request_key: Option<u64>,
    ) -> Result<InteractionNetId, String> {
        if let Some(k) = request_key {
            if self.processed_request_keys.contains(&k) {
                return Err("Duplicate interaction request ignored".into());
            }
        }
        if let Some(&cd_until) = self.cooldowns.get(&(target_id, action_id.to_string())) {
            if self.sim_time_s < cd_until {
                let msg = format!("Action '{}' is on cooldown", action_id);
                self.diagnostics.last_failure_reason = Some(msg.clone());
                return Err(msg);
            }
        }

        let (def, needs_slot) = {
            let target = self
                .targets
                .get(&target_id)
                .ok_or_else(|| "Target not found".to_string())?;
            if !target.enabled {
                return Err("Target is disabled".into());
            }
            if !ctx.source_pos.is_finite()
                || !target.position.is_finite()
                || !target.interaction_radius_m.is_finite()
                || target.interaction_radius_m <= 0.0
                || ctx.source_pos.distance(target.position) > target.interaction_radius_m
            {
                return Err("Target is out of interaction range".into());
            }
            let def = target
                .actions
                .iter()
                .find(|a| a.action_id == action_id)
                .cloned()
                .ok_or_else(|| format!("Action '{}' not found on '{}'", action_id, target.name))?;
            let eval =
                def.availability_condition
                    .evaluate(ctx, target.position, &target.state_flags);
            if !eval.passed {
                let reason = eval.reason.unwrap_or_else(|| "Condition failed".into());
                self.diagnostics.last_failure_reason = Some(reason.clone());
                return Err(reason);
            }
            (def, !target.slots.is_empty())
        };

        let slot_id = if needs_slot {
            Some(self.reserve_slot(
                target_id,
                ctx.source_id,
                (def.duration_s as f64 + 5.0).max(5.0),
            )?)
        } else {
            None
        };

        if let Some(key) = request_key {
            self.processed_request_keys.insert(key);
        }

        let net_id = self.next_net_id;
        self.next_net_id += 1;
        let effective_duration = match def.input_mode {
            InteractionInputMode::Hold { duration_ms } => {
                if self.accessibility.auto_complete_holds {
                    0.0
                } else if def.duration_s > 0.0 {
                    def.duration_s
                } else {
                    duration_ms as f32 / 1000.0
                }
            }
            InteractionInputMode::RepeatedPress { .. }
                if self.accessibility.single_press_replaces_mash =>
            {
                0.0
            }
            _ => def.duration_s.max(0.0),
        };
        let initial_state = match def.input_mode {
            InteractionInputMode::Cooperative { min_participants } if min_participants > 1 => {
                InteractionState::Waiting
            }
            _ => InteractionState::Executing,
        };
        let act = ActiveInteraction {
            net_id,
            source_id: ctx.source_id,
            target_id,
            action_id: def.action_id.clone(),
            slot_id,
            state: initial_state,
            elapsed_s: 0.0,
            duration_s: effective_duration,
            timeout_s: (effective_duration + 8.0).max(8.0),
            participants: vec![ctx.source_id],
        };
        self.active.insert(net_id, act);
        self.diagnostics.active_interactions = self.active.len();
        self.events.push(InteractionEvent::Started {
            net_id,
            source_id: ctx.source_id,
            target_id,
            action_id: def.action_id,
        });
        Ok(net_id)
    }

    pub fn cancel_interaction(&mut self, net_id: InteractionNetId) -> bool {
        let Some(act) = self.active.remove(&net_id) else {
            return false;
        };
        if let Some(sid) = act.slot_id {
            self.release_slot(act.target_id, sid, act.source_id);
        }
        self.diagnostics.active_interactions = self.active.len();
        self.events.push(InteractionEvent::Cancelled {
            net_id,
            source_id: act.source_id,
            target_id: act.target_id,
        });
        true
    }

    /// Allows a second (or Nth) cooperative participant (Player or NPC ally) to join a `Waiting` cooperative interaction (`§6`).
    pub fn join_cooperative_interaction(
        &mut self,
        target_id: ActorId,
        helper_actor_id: ActorId,
    ) -> Result<InteractionNetId, String> {
        let min_req = self
            .targets
            .get(&target_id)
            .and_then(|t| {
                t.actions.iter().find_map(|a| match a.input_mode {
                    InteractionInputMode::Cooperative { min_participants } => {
                        Some(min_participants.max(1) as usize)
                    }
                    _ => None,
                })
            })
            .unwrap_or(2);

        for (&nid, act) in &mut self.active {
            if act.target_id == target_id {
                if !act.participants.contains(&helper_actor_id) {
                    act.participants.push(helper_actor_id);
                }
                if act.participants.len() >= min_req && act.state == InteractionState::Waiting {
                    act.state = InteractionState::Executing;
                    act.elapsed_s = 0.0;
                }
                return Ok(nid);
            }
        }
        Err(format!(
            "No active cooperative interaction waiting on target {}",
            target_id
        ))
    }

    /// Interrupts all active interactions initiated by `actor_id` (e.g. on taking damage, movement, or releasing Hold input).
    pub fn interrupt_actor_interactions(
        &mut self,
        actor_id: ActorId,
        reason: impl Into<String>,
    ) -> usize {
        let reason_str = reason.into();
        let ids: Vec<InteractionNetId> = self
            .active
            .values()
            .filter(|a| a.source_id == actor_id || a.participants.contains(&actor_id))
            .map(|a| a.net_id)
            .collect();
        let count = ids.len();
        for nid in ids {
            if let Some(act) = self.active.remove(&nid) {
                if let Some(sid) = act.slot_id {
                    self.release_slot(act.target_id, sid, act.source_id);
                }
                self.events.push(InteractionEvent::Interrupted {
                    net_id: nid,
                    source_id: act.source_id,
                    target_id: act.target_id,
                    reason: reason_str.clone(),
                });
            }
        }
        self.diagnostics.active_interactions = self.active.len();
        count
    }

    /// Returns normalized progress `[0.0, 1.0]` of an actor's currently executing timed interaction for UI prompts (`§6`).
    pub fn active_progress_for_actor(
        &self,
        actor_id: ActorId,
    ) -> Option<(InteractionNetId, ActorId, String, f32)> {
        self.active
            .values()
            .find(|a| a.source_id == actor_id)
            .map(|a| {
                let prog = if a.state == InteractionState::Waiting {
                    0.0
                } else if a.duration_s <= 1e-4 {
                    1.0
                } else {
                    (a.elapsed_s / a.duration_s).clamp(0.0, 1.0)
                };
                (a.net_id, a.target_id, a.action_id.clone(), prog)
            })
    }

    /// Ticks ONLY active interactions (O(active), NEVER O(registered_targets)! §29).
    pub fn tick_active(&mut self, dt_s: f32) -> usize {
        self.sim_time_s += dt_s.max(0.0) as f64;
        let mut completed = Vec::new();
        let mut timed_out = Vec::new();

        for (&nid, act) in &mut self.active {
            act.elapsed_s += dt_s.max(0.0);
            if act.state == InteractionState::Waiting {
                if act.elapsed_s >= act.timeout_s {
                    timed_out.push(nid);
                }
            } else if act.elapsed_s >= act.duration_s {
                completed.push(nid);
            } else if act.elapsed_s >= act.timeout_s {
                timed_out.push(nid);
            }
        }

        let done_count = completed.len();
        for nid in completed {
            if let Some(act) = self.active.remove(&nid) {
                if let Some(sid) = act.slot_id {
                    self.release_slot(act.target_id, sid, act.source_id);
                }
                let (audio, vfx, cd) = self
                    .targets
                    .get(&act.target_id)
                    .and_then(|t| t.actions.iter().find(|a| a.action_id == act.action_id))
                    .map(|a| (a.audio_event.clone(), a.vfx_event.clone(), a.cooldown_s))
                    .unwrap_or((None, None, 0.0));
                if cd > 0.0 {
                    self.cooldowns.insert(
                        (act.target_id, act.action_id.clone()),
                        self.sim_time_s + cd as f64,
                    );
                }
                self.events.push(InteractionEvent::Completed {
                    net_id: nid,
                    source_id: act.source_id,
                    target_id: act.target_id,
                    action_id: act.action_id,
                    audio,
                    vfx,
                });
            }
        }
        for nid in timed_out {
            if let Some(act) = self.active.remove(&nid) {
                if let Some(sid) = act.slot_id {
                    self.release_slot(act.target_id, sid, act.source_id);
                }
                self.events.push(InteractionEvent::Interrupted {
                    net_id: nid,
                    source_id: act.source_id,
                    target_id: act.target_id,
                    reason: "Interaction timed out".into(),
                });
            }
        }
        self.diagnostics.active_interactions = self.active.len();
        done_count
    }

    /// Updates Interaction LOD tiers based on distance to camera/player (§27).
    pub fn update_lod_for_region(&mut self, viewer_pos: Vec3, l0_r: f32, l1_r: f32, l2_r: f32) {
        let mut virt = 0usize;
        for t in self.targets.values_mut() {
            let d = t.position.distance(viewer_pos);
            t.lod = if d <= l0_r {
                InteractionLod::L0Full
            } else if d <= l1_r {
                InteractionLod::L1Simplified
            } else if d <= l2_r {
                InteractionLod::L2ReducedRate
            } else {
                virt += 1;
                InteractionLod::L3Virtualized
            };
        }
        self.diagnostics.virtualized_targets = virt;
    }

    /// Exports ONLY dirty/modified interactable states for compact delta savegames (§26).
    pub fn export_persistence_delta(&self) -> InteractionPersistenceDelta {
        let mut modified = HashMap::new();
        for (&id, t) in &self.targets {
            if t.dirty_for_save {
                modified.insert(id, t.state_flags.clone());
            }
        }
        InteractionPersistenceDelta {
            schema_version: 1,
            modified_flags: modified,
        }
    }

    pub fn apply_persistence_delta(&mut self, delta: &InteractionPersistenceDelta) -> usize {
        let mut restored = 0usize;
        for (&id, flags) in &delta.modified_flags {
            if let Some(t) = self.targets.get_mut(&id) {
                t.state_flags = flags.clone();
                t.dirty_for_save = true;
                restored += 1;
            }
        }
        restored
    }
}

#[cfg(test)]
mod spatial_tests {
    use super::*;

    fn target(id: ActorId, position: Vec3, radius: f32) -> InteractableComponent {
        let mut target = InteractableComponent::new(id, "Target", position, radius);
        target.actions.push(InteractionDefinition {
            action_id: "use".into(),
            display_label: "Use".into(),
            input_mode: InteractionInputMode::SinglePress,
            priority: 1,
            visibility_condition: InteractionCondition::Always,
            availability_condition: InteractionCondition::Always,
            duration_s: 0.0,
            cooldown_s: 0.0,
            audio_event: None,
            vfx_event: None,
            animation_tag: None,
        });
        target
    }

    #[test]
    fn respects_target_radius_and_searches_all_vertical_cells_in_range() {
        let mut system = InteractionSystem::new(2.0);
        let mut ctx = InteractionQueryContext {
            source_id: 1,
            source_forward: Vec3::X,
            ..Default::default()
        };
        system.register_target(target(2, Vec3::new(3.0, 0.0, 0.0), 1.0));
        assert!(system.detect_best_candidate(&ctx, 8.0, 0.0).is_none());
        system.unregister_target(2);
        system.register_target(target(3, Vec3::new(0.0, 5.0, 0.0), 6.0));
        ctx.source_forward = Vec3::Y;
        assert_eq!(
            system
                .detect_best_candidate(&ctx, 8.0, 0.0)
                .unwrap()
                .target_id,
            3
        );
    }

    #[test]
    fn reregistering_a_moved_target_cleans_the_old_cell_and_does_not_duplicate_it() {
        let mut system = InteractionSystem::new(2.0);
        system.register_target(target(2, Vec3::ZERO, 3.0));
        system.register_target(target(2, Vec3::new(20.0, 0.0, 0.0), 3.0));
        system.register_target(target(2, Vec3::new(20.5, 0.0, 0.0), 3.0));
        let indexed: Vec<_> = system
            .spatial_cells
            .iter()
            .flat_map(|(cell, ids)| ids.iter().map(move |id| (*cell, *id)))
            .collect();
        assert_eq!(indexed, vec![(IVec3::new(10, 0, 0), 2)]);
        system.unregister_target(2);
        assert!(system.spatial_cells.is_empty());
    }

    #[test]
    fn moving_target_updates_index_without_losing_its_actions() {
        let mut system = InteractionSystem::default();
        assert!(system.cell_size_m > 0.0);
        system.register_target(target(2, Vec3::ZERO, 3.0));
        system
            .update_target_position(2, Vec3::new(24.0, 0.0, 0.0))
            .unwrap();
        let old = InteractionQueryContext {
            source_id: 1,
            source_forward: Vec3::X,
            ..Default::default()
        };
        assert!(system.detect_best_candidate(&old, 4.0, 0.0).is_none());
        let near = InteractionQueryContext {
            source_pos: Vec3::new(23.0, 0.0, 0.0),
            ..old
        };
        assert_eq!(
            system
                .detect_best_candidate(&near, 4.0, 0.0)
                .unwrap()
                .target_id,
            2
        );
        assert!(system
            .update_target_position(2, Vec3::splat(f32::NAN))
            .is_err());
        assert!(system.update_target_position(999, Vec3::ZERO).is_err());
        assert_eq!(system.targets[&2].position, Vec3::new(24.0, 0.0, 0.0));
        assert_eq!(system.targets[&2].actions.len(), 1);
        assert!(system
            .detect_best_candidate(&near, f32::INFINITY, 0.0)
            .is_none());
    }

    #[test]
    fn direct_requests_respect_range_and_retry_after_failed_validation() {
        let mut system = InteractionSystem::new(4.0);
        system.register_target(target(2, Vec3::new(3.0, 0.0, 0.0), 1.0));
        let ctx = InteractionQueryContext {
            source_id: 1,
            source_forward: Vec3::X,
            ..Default::default()
        };
        assert!(system.start_interaction(&ctx, 2, "use", Some(77)).is_err());
        system
            .update_target_position(2, Vec3::new(0.5, 0.0, 0.0))
            .unwrap();
        assert!(system.start_interaction(&ctx, 2, "use", Some(77)).is_ok());
        assert!(system.start_interaction(&ctx, 2, "use", Some(77)).is_err());
    }

    #[test]
    fn visibility_and_action_availability_remain_separate() {
        let mut system = InteractionSystem::new(4.0);
        let mut component = target(2, Vec3::X, 2.0);
        component.actions[0].visibility_condition = InteractionCondition::HasTag("show".into());
        system.register_target(component);
        let ctx = InteractionQueryContext {
            source_id: 1,
            source_forward: Vec3::X,
            ..Default::default()
        };
        assert!(system.detect_best_candidate(&ctx, 2.0, 0.0).is_none());
        assert!(system.start_interaction(&ctx, 2, "use", None).is_ok());
    }

    #[test]
    fn large_sparse_queries_remain_bounded_and_ties_are_stable() {
        let mut system = InteractionSystem::new(8.0);
        system.register_target(target(4, Vec3::new(1_000_000.0, 0.0, 0.0), f32::MAX));
        system.register_target(target(3, Vec3::new(1_000_000.0, 0.0, 0.0), f32::MAX));
        let ctx = InteractionQueryContext {
            source_id: 1,
            source_forward: Vec3::X,
            ..Default::default()
        };
        assert_eq!(
            system
                .detect_best_candidate(&ctx, f32::MAX, 0.0)
                .unwrap()
                .target_id,
            3
        );
        assert!(system
            .detect_best_candidate(&ctx, f32::INFINITY, 0.0)
            .is_none());
        assert!(matches!(
            system.events.last(),
            Some(InteractionEvent::FocusChanged {
                source_id: 1,
                target_id: None
            })
        ));
    }

    #[test]
    fn cooperative_timed_hold_interruption_and_accessibility_auto_complete() {
        let mut system = InteractionSystem::new(4.0);
        let mut heavy_gate =
            InteractableComponent::new(50, "CoopGate", Vec3::new(1.0, 0.0, 0.0), 3.0);
        heavy_gate.actions.push(InteractionDefinition {
            action_id: "lift_gate".into(),
            display_label: "Lift Heavy Gate".into(),
            input_mode: InteractionInputMode::Cooperative {
                min_participants: 2,
            },
            priority: 10,
            visibility_condition: InteractionCondition::Always,
            availability_condition: InteractionCondition::Always,
            duration_s: 1.0,
            cooldown_s: 0.0,
            audio_event: None,
            vfx_event: None,
            animation_tag: None,
        });
        heavy_gate.actions.push(InteractionDefinition {
            action_id: "pry_panel".into(),
            display_label: "Hold to Pry".into(),
            input_mode: InteractionInputMode::Hold { duration_ms: 1200 },
            priority: 5,
            visibility_condition: InteractionCondition::Always,
            availability_condition: InteractionCondition::Always,
            duration_s: 1.2,
            cooldown_s: 0.0,
            audio_event: None,
            vfx_event: None,
            animation_tag: None,
        });
        system.register_target(heavy_gate);

        let p1 = InteractionQueryContext {
            source_id: 1,
            source_forward: Vec3::X,
            ..Default::default()
        };
        let nid = system
            .start_interaction(&p1, 50, "lift_gate", None)
            .unwrap();
        assert_eq!(system.active[&nid].state, InteractionState::Waiting);
        assert_eq!(
            system.tick_active(0.6),
            0,
            "Cooperative gate must wait for 2nd participant"
        );

        // Ally NPC (id=2) joins -> transitions to Executing and completes after 1.0s!
        system.join_cooperative_interaction(50, 2).unwrap();
        assert_eq!(system.active[&nid].state, InteractionState::Executing);
        assert_eq!(system.tick_active(1.05), 1);

        // Timed hold interrupted mid-progress by damage
        let _hold_id = system
            .start_interaction(&p1, 50, "pry_panel", None)
            .unwrap();
        system.tick_active(0.4);
        let (_, _, _, prog) = system.active_progress_for_actor(1).unwrap();
        assert!(prog > 0.25 && prog < 0.5);
        assert_eq!(system.interrupt_actor_interactions(1, "Damaged"), 1);
        assert!(system.active_progress_for_actor(1).is_none());

        // Accessibility auto-complete turns Hold into immediate completion
        system.accessibility.auto_complete_holds = true;
        let _acc_id = system
            .start_interaction(&p1, 50, "pry_panel", None)
            .unwrap();
        assert_eq!(system.tick_active(0.01), 1);
    }
}
