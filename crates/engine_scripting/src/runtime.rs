//! Blueprint Graph Runtime Evaluator (Exec Flow, Data Pins, Functions, Macros, Dispatchers & LineTrace).

use super::*;
use std::cell::{Cell, RefCell};

const MAX_DATA_DEPTH: usize = 64;
const MAX_DATA_NODES: usize = 4096;
const MAX_EXEC_STEPS: usize = 256;

struct PureEvaluationState<'a> {
    stack: [(NodeId, &'a str); MAX_DATA_DEPTH],
    depth: usize,
    visited: usize,
    volatile_visits: usize,
    memo: HashMap<(NodeId, &'a str), Value>,
}

/// Scratch state for one root data input, including its recursive dependencies.
/// A separate input starts a fresh evaluation and observes current graph and world state.
pub(crate) struct PureEvaluation<'a> {
    pub(crate) graph: &'a BlueprintGraph,
    state: RefCell<PureEvaluationState<'a>>,
    error: Cell<Option<&'static str>>,
}

impl BlueprintGraph {
    pub fn invalidate_compiled_cache(&mut self) {
        self.compiled_cache.built_for = None;
    }

    fn ensure_compiled_cache(&mut self) {
        let sig = (self.nodes.len(), self.links.len());
        if self.compiled_cache.built_for == Some(sig) {
            return;
        }
        self.restore_legacy_sequence_pins();
        let mut cache = CompiledGraphCache {
            built_for: Some(sig),
            tick_nodes: Vec::new(),
            begin_play_nodes: Vec::new(),
            timer_nodes: Vec::new(),
            outgoing_exec: HashMap::with_capacity(self.nodes.len()),
            incoming_data: HashMap::with_capacity(self.nodes.len()),
            shared_outputs: HashMap::new(),
        };
        for n in self.nodes.values() {
            match n.kind {
                BlueprintNodeKind::EventTick => cache.tick_nodes.push(n.id),
                BlueprintNodeKind::EventBeginPlay => cache.begin_play_nodes.push(n.id),
                BlueprintNodeKind::EventTimer { interval, .. } => {
                    cache.timer_nodes.push((n.id, interval.max(0.05)));
                }
                _ => {}
            }
        }
        let mut linked_outputs = HashSet::with_capacity(self.links.len());
        for l in &self.links {
            if !linked_outputs.insert((l.from_node, l.from_pin.as_str())) {
                cache
                    .shared_outputs
                    .entry(l.from_node)
                    .or_default()
                    .insert(l.from_pin.clone());
            }
            cache.outgoing_exec.entry(l.from_node).or_default().push((
                l.from_pin.clone(),
                l.to_node,
                l.to_pin.clone(),
            ));
            cache.incoming_data.entry(l.to_node).or_default().push((
                l.to_pin.clone(),
                l.from_node,
                l.from_pin.clone(),
            ));
        }
        self.compiled_cache = cache;
    }

    pub fn execute_event(&mut self, event_name: &str, dt: f32, ctx: &EngineContext) {
        self.dispatch_event(event_name, dt, ctx, true);
    }

    fn dispatch_event(
        &mut self,
        event_name: &str,
        dt: f32,
        ctx: &EngineContext,
        advance_timers: bool,
    ) {
        self.ensure_compiled_cache();
        self.last_dt = dt;
        if advance_timers && event_name == "Tick" {
            self.last_executed.clear();
            // Advance GameCooldownGate timers
            for rem in self.cooldown_state.values_mut() {
                *rem = (*rem - dt).max(0.0);
            }
            // Advance stateful Delay timers
            if !self.active_delays.is_empty() {
                let mut completed_delays = Vec::new();
                self.active_delays.retain(|nid, remaining| {
                    if !self.nodes.get(nid).is_some_and(|node| {
                        matches!(
                            node.kind,
                            BlueprintNodeKind::Delay { .. }
                                | BlueprintNodeKind::RetriggerableDelay { .. }
                        )
                    }) {
                        return false;
                    }
                    *remaining -= dt;
                    if *remaining <= 0.0 {
                        completed_delays.push(*nid);
                        return false;
                    }
                    true
                });
                // Retire every finished delay before any continuation can rearm it.
                for nid in completed_delays {
                    self.last_executed.insert(nid);
                    let mut steps = 0;
                    self.exec_from_pin(nid, "completed", dt, ctx, &mut steps);
                }
            }
            // Advance pre-indexed recurring EventTimer nodes (zero full-node scan!)
            if !self.compiled_cache.timer_nodes.is_empty() {
                let timers = self.compiled_cache.timer_nodes.clone();
                for (tid, interval) in timers {
                    let acc = self.timer_accum.entry(tid).or_insert(0.0);
                    *acc += dt;
                    if *acc >= interval {
                        *acc -= interval;
                        self.last_executed.insert(tid);
                        let mut steps = 0;
                        self.exec_from_pin(tid, "exec_out", dt, ctx, &mut steps);
                    }
                }
            }
            // Advance UE5 FTimerManager active timers (Set Timer by Event / Set Timer by Function Name)
            if !self.active_timers.is_empty() {
                let mut to_fire: Vec<(String, bool, NodeId)> = Vec::new();
                let mut to_remove: Vec<String> = Vec::new();
                for (handle, t) in self.active_timers.iter_mut() {
                    if t.paused {
                        continue;
                    }
                    t.elapsed += dt;
                    t.remaining -= dt;
                    if t.remaining <= 0.0 {
                        if t.looping {
                            if t.max_once_per_frame {
                                to_fire.push((t.event_name.clone(), t.is_function, t.source_node));
                                t.remaining = t.rate;
                                t.elapsed = 0.0;
                            } else {
                                let mut fires = 0u32;
                                while t.remaining <= 0.0 && fires < 16 {
                                    to_fire.push((
                                        t.event_name.clone(),
                                        t.is_function,
                                        t.source_node,
                                    ));
                                    t.remaining += t.rate;
                                    fires += 1;
                                }
                                if t.remaining <= 0.0 {
                                    t.remaining = t.rate;
                                }
                                t.elapsed = (t.rate - t.remaining).max(0.0);
                            }
                        } else {
                            to_fire.push((t.event_name.clone(), t.is_function, t.source_node));
                            to_remove.push(handle.clone());
                        }
                    }
                }
                // Remove one-shot timers BEFORE invoking callbacks so callbacks can re-set the same timer!
                for handle in to_remove {
                    if let Some(removed) = self.active_timers.remove(&handle) {
                        self.variables
                            .remove(&format!("__timer_active_{}", removed.event_name));
                    }
                }
                for (ev_name, is_fn, src_node) in to_fire {
                    self.last_executed.insert(src_node);
                    if is_fn {
                        if let Some(idx) = self.functions.iter().position(|f| f.name == ev_name) {
                            let mut sub = self.functions[idx].graph.clone();
                            sub.variables = self.variables.clone();
                            let entries: Vec<NodeId> = sub
                                .nodes
                                .values()
                                .filter(|n| {
                                    matches!(n.kind, BlueprintNodeKind::FunctionEntry { .. })
                                })
                                .map(|n| n.id)
                                .collect();
                            for e in entries {
                                sub.last_executed.insert(e);
                                let mut sub_steps = 0;
                                sub.exec_from_pin(e, "exec_out", dt, ctx, &mut sub_steps);
                            }
                            self.variables = sub.variables.clone();
                            self.functions[idx].graph = sub;
                            continue;
                        }
                    }
                    self.dispatch_event(&ev_name, dt, ctx, false);
                }
            }
        }

        let entry_nodes: Vec<NodeId> = if event_name == "Tick" {
            self.compiled_cache.tick_nodes.clone()
        } else if event_name == "BeginPlay" {
            self.compiled_cache.begin_play_nodes.clone()
        } else {
            self.nodes
                .values()
                .filter(|n| match &n.kind {
                    BlueprintNodeKind::EventBeginPlay => event_name == "BeginPlay",
                    BlueprintNodeKind::EventTick => event_name == "Tick",
                    BlueprintNodeKind::EventOnHook { hook_name } => hook_name == event_name,
                    BlueprintNodeKind::EventCustom { event_name: ename } => ename == event_name,
                    BlueprintNodeKind::EventInputKey { key } => {
                        event_name.eq_ignore_ascii_case(&format!("Input:{}", key))
                            || event_name.eq_ignore_ascii_case(key)
                    }
                    BlueprintNodeKind::EventOnOverlap { tag_filter } => {
                        event_name == "OnOverlap"
                            || (!tag_filter.is_empty()
                                && event_name == format!("Overlap:{}", tag_filter))
                    }
                    BlueprintNodeKind::EventOnInterfaceMessage {
                        interface_name,
                        function_name,
                    } => {
                        event_name.eq_ignore_ascii_case(&format!(
                            "bpi.{}.{}",
                            interface_name, function_name
                        )) || event_name.eq_ignore_ascii_case(function_name)
                    }
                    BlueprintNodeKind::EventOnVfxFinished { tag_filter } => {
                        (tag_filter.is_empty() && event_name == "OnVfxFinished")
                            || (!tag_filter.is_empty()
                                && event_name == format!("OnVfxFinished:{}", tag_filter))
                    }
                    BlueprintNodeKind::EventOnVfxCollision { tag_filter } => {
                        (tag_filter.is_empty() && event_name == "OnVfxCollision")
                            || (!tag_filter.is_empty()
                                && event_name == format!("OnVfxCollision:{}", tag_filter))
                    }
                    BlueprintNodeKind::EventOnVfxEvent { event_name: ename } => {
                        event_name == "OnVfxEvent"
                            || (!ename.is_empty() && event_name == format!("OnVfxEvent:{}", ename))
                            || ename == event_name
                    }
                    _ => false,
                })
                .map(|n| n.id)
                .collect()
        };

        for start in entry_nodes {
            self.last_executed.insert(start);
            let mut steps = 0usize;
            self.exec_from_pin(start, "exec_out", dt, ctx, &mut steps);
        }

        // Also execute matching events in any additional Event Graphs created under `GRAPHS`!
        let extra_len = self.extra_graphs.len();
        for idx in 0..extra_len {
            let mut sub = std::mem::replace(
                &mut self.extra_graphs[idx].graph,
                Box::new(BlueprintGraph::new("_tmp")),
            );
            sub.variables = self.variables.clone();
            sub.last_interface_payload = self.last_interface_payload.clone();
            sub.dispatch_event(event_name, dt, ctx, advance_timers);
            self.variables = sub.variables.clone();
            self.extra_graphs[idx].graph = sub;
        }
    }

    /// Dispatches a UE5 Enhanced Input Action event (`Started`, `Ongoing`, `Triggered`, `Completed`, `Canceled`)
    /// directly to all matching `EventEnhancedInput` nodes in this Blueprint and its extra Event Graphs.
    pub fn execute_enhanced_input(
        &mut self,
        state: &engine_core::enhanced_input::ActionInstanceState,
        dt: f32,
        ctx: &EngineContext,
    ) {
        let pin = state.event.pin_name();
        if pin.is_empty() {
            return;
        }
        self.ensure_compiled_cache();
        self.last_dt = dt;
        let matching: Vec<NodeId> = self
            .nodes
            .values()
            .filter(|n| matches!(&n.kind, BlueprintNodeKind::EventEnhancedInput { action_name } if action_name == &state.action_name))
            .map(|n| n.id)
            .collect();
        if !matching.is_empty() {
            let previous_event = self.enhanced_input_event.replace(state.clone());
            for nid in matching {
                self.last_executed.insert(nid);
                let mut steps = 0usize;
                self.exec_from_pin(nid, pin, dt, ctx, &mut steps);
            }
            self.enhanced_input_event = previous_event;
        }
        let extra_len = self.extra_graphs.len();
        for idx in 0..extra_len {
            let mut sub = std::mem::replace(
                &mut self.extra_graphs[idx].graph,
                Box::new(BlueprintGraph::new("_tmp")),
            );
            sub.variables = self.variables.clone();
            sub.execute_enhanced_input(state, dt, ctx);
            self.variables = sub.variables.clone();
            self.extra_graphs[idx].graph = sub;
        }
    }

    pub(crate) fn exec_from_pin(
        &mut self,
        from: NodeId,
        pin: &str,
        dt: f32,
        ctx: &EngineContext,
        steps: &mut usize,
    ) {
        let max_steps = self.execution_budget.max_exec_steps.max(1);
        if *steps >= max_steps {
            self.profiler
                .record_violation(crate::sandbox::SandboxViolation {
                    node_id: from,
                    node_title: self
                        .nodes
                        .get(&from)
                        .map(|n| n.title.clone())
                        .unwrap_or_default(),
                    kind: crate::sandbox::SandboxViolationKind::StepBudgetExceeded,
                    detail: format!("Execution exceeded max_exec_steps ({})", max_steps),
                });
            return;
        }
        if self.debugger.paused_at.is_some() {
            return;
        }
        let mut targets: Vec<(NodeId, String)> = Vec::new();

        if self.compiled_cache.built_for == Some((self.nodes.len(), self.links.len())) {
            if let Some(edges) = self.compiled_cache.outgoing_exec.get(&from) {
                for (fp, to_n, tp) in edges {
                    if fp == pin {
                        targets.push((*to_n, tp.clone()));
                    }
                }
            }
        } else {
            for l in &self.links {
                if l.from_node == from && l.from_pin == pin {
                    targets.push((l.to_node, l.to_pin.clone()));
                }
            }
        }
        let wall_cap_us = self.execution_budget.max_wall_time_us;
        let dispatch_start =
            (wall_cap_us > 0 || self.profiler.enabled).then(std::time::Instant::now);
        for (target, in_pin) in targets {
            if *steps >= max_steps {
                self.profiler
                    .record_violation(crate::sandbox::SandboxViolation {
                        node_id: target,
                        node_title: self
                            .nodes
                            .get(&target)
                            .map(|n| n.title.clone())
                            .unwrap_or_default(),
                        kind: crate::sandbox::SandboxViolationKind::StepBudgetExceeded,
                        detail: format!("Execution exceeded max_exec_steps ({})", max_steps),
                    });
                break;
            }
            if let Some(start_t) = dispatch_start {
                if wall_cap_us > 0 && start_t.elapsed().as_micros() as u64 >= wall_cap_us {
                    self.profiler
                        .record_violation(crate::sandbox::SandboxViolation {
                            node_id: target,
                            node_title: self
                                .nodes
                                .get(&target)
                                .map(|n| n.title.clone())
                                .unwrap_or_default(),
                            kind: crate::sandbox::SandboxViolationKind::WallTimeBudgetExceeded,
                            detail: format!(
                                "Execution exceeded max_wall_time_us ({}us)",
                                wall_cap_us
                            ),
                        });
                    break;
                }
            }
            // Live Visual Debugger: check breakpoints & single-step allowance (§44)
            if self.debugger.breakpoints.contains(&target) && self.debugger.step_allowance.is_none()
            {
                self.debugger.paused_at = Some(target);
                break;
            }
            if let Some(rem) = self.debugger.step_allowance {
                if rem == 0 {
                    self.debugger.paused_at = Some(target);
                    break;
                }
                self.debugger.step_allowance = Some(rem - 1);
            }
            // Sandbox capability checks (§57)
            if let Some(node) = self.nodes.get(&target) {
                if !self.execution_budget.allow_world_mutation
                    && crate::schema::node_mutates_world(&node.kind)
                {
                    let title = node.title.clone();
                    self.profiler
                        .record_violation(crate::sandbox::SandboxViolation {
                            node_id: target,
                            node_title: title,
                            kind: crate::sandbox::SandboxViolationKind::WorldMutationDenied,
                            detail: format!(
                                "Trust level {:?} forbids world mutation",
                                self.execution_budget.trust_level
                            ),
                        });
                    continue;
                }
                if !self.execution_budget.allow_hooks && crate::schema::node_uses_hooks(&node.kind)
                {
                    let title = node.title.clone();
                    self.profiler
                        .record_violation(crate::sandbox::SandboxViolation {
                            node_id: target,
                            node_title: title,
                            kind: crate::sandbox::SandboxViolationKind::HookAccessDenied,
                            detail: format!(
                                "Trust level {:?} forbids engine hook dispatch",
                                self.execution_budget.trust_level
                            ),
                        });
                    continue;
                }
                if !self.debugger.breakpoints.is_empty() || self.debugger.step_allowance.is_some() {
                    let title = node.title.clone();
                    self.debugger.record_step(target, &title);
                }
            }
            *steps += 1;
            let node_t0 = self.profiler.enabled.then(std::time::Instant::now);
            self.eval_exec_node(target, &in_pin, dt, ctx, steps);
            if let Some(t0) = node_t0 {
                self.profiler
                    .record_node(target, t0.elapsed().as_micros() as u64);
            }
            if self.debugger.paused_at.is_some() {
                break;
            }
        }
    }

    pub(crate) fn eval_data_input(
        &self,
        node_id: NodeId,
        pin: &str,
        ctx: &EngineContext,
    ) -> Option<Value> {
        let (source, output) = self.data_source(node_id, pin)?;
        let eval = PureEvaluation {
            graph: self,
            state: RefCell::new(PureEvaluationState {
                stack: [(NodeId::nil(), ""); MAX_DATA_DEPTH],
                depth: 0,
                visited: 0,
                volatile_visits: 0,
                memo: HashMap::new(),
            }),
            error: Cell::new(None),
        };
        let value = eval.evaluate_output(source, output, ctx);
        if let Some(error) = eval.error.get() {
            ctx.logger.warn(
                "Blueprint",
                format!("[{}] Input {pin} on node {node_id}: {error}", self.name),
            );
            return None;
        }
        value
    }

    fn data_source(&self, node_id: NodeId, pin: &str) -> Option<(NodeId, &str)> {
        if self.compiled_cache.built_for == Some((self.nodes.len(), self.links.len())) {
            self.compiled_cache
                .incoming_data
                .get(&node_id)?
                .iter()
                .find(|(to_pin, _, _)| to_pin == pin)
                .map(|(_, from_node, from_pin)| (*from_node, from_pin.as_str()))
        } else {
            self.links
                .iter()
                .find(|link| link.to_node == node_id && link.to_pin == pin)
                .map(|link| (link.from_node, link.from_pin.as_str()))
        }
    }

    pub(crate) fn eval_vec3_input(&self, node_id: NodeId, pin: &str, ctx: &EngineContext) -> Vec3 {
        value_to_vec3(self.eval_data_input(node_id, pin, ctx))
    }

    pub(crate) fn eval_string_input(
        &self,
        node_id: NodeId,
        pin: &str,
        ctx: &EngineContext,
    ) -> String {
        value_to_string(self.eval_data_input(node_id, pin, ctx))
    }
}

impl<'a> PureEvaluation<'a> {
    pub(crate) fn eval_data_input(
        &self,
        node_id: NodeId,
        pin: &str,
        ctx: &EngineContext,
    ) -> Option<Value> {
        if self.error.get().is_some() {
            return None;
        }
        let (source, output) = self.graph.data_source(node_id, pin)?;
        self.evaluate_output(source, output, ctx)
    }

    fn evaluate_output(
        &self,
        from_node: NodeId,
        from_pin: &'a str,
        ctx: &EngineContext,
    ) -> Option<Value> {
        let graph = self.graph;
        let src = graph.nodes.get(&from_node)?;
        let volatile = matches!(
            src.kind,
            BlueprintNodeKind::RandomFloat { .. }
                | BlueprintNodeKind::RandomInt { .. }
                | BlueprintNodeKind::BreakVec3
                | BlueprintNodeKind::BreakRotator
                | BlueprintNodeKind::BreakTransform
                | BlueprintNodeKind::BreakHitResult
                | BlueprintNodeKind::ForEachLoop { .. }
                | BlueprintNodeKind::GetAllActorsOfClass { .. }
                | BlueprintNodeKind::GetAllActorsWithTag { .. }
                | BlueprintNodeKind::StringSplit { .. }
                | BlueprintNodeKind::RandomBool
                | BlueprintNodeKind::RandomBoolWithWeight { .. }
                | BlueprintNodeKind::GameWeightedRandom
                | BlueprintNodeKind::GetCameraRay { .. }
                | BlueprintNodeKind::LineTraceByChannel { .. }
                | BlueprintNodeKind::MultiLineTraceByChannel { .. }
                | BlueprintNodeKind::LineTraceForObjects { .. }
                | BlueprintNodeKind::SphereTraceByChannel { .. }
                | BlueprintNodeKind::MultiSphereTraceByChannel { .. }
                | BlueprintNodeKind::BoxTraceByChannel { .. }
                | BlueprintNodeKind::CapsuleTraceByChannel { .. }
                | BlueprintNodeKind::SphereOverlapActors { .. }
                | BlueprintNodeKind::EventOnInterfaceMessage { .. }
        );
        let memoize = !volatile
            && graph
                .compiled_cache
                .shared_outputs
                .get(&from_node)
                .is_some_and(|outputs| outputs.contains(from_pin));
        let key = (from_node, from_pin);
        let volatile_before = {
            let mut state = self.state.borrow_mut();
            if memoize {
                if let Some(value) = state.memo.get(&key) {
                    return Some(value.clone());
                }
            }
            let depth = state.depth;
            if state.stack[..depth].contains(&key) {
                self.error.set(Some("cyclic data dependency"));
                return None;
            }
            if depth == MAX_DATA_DEPTH || state.visited == MAX_DATA_NODES {
                self.error.set(Some("data evaluation limit exceeded"));
                return None;
            }
            state.stack[depth] = key;
            state.depth += 1;
            state.visited += 1;
            state.volatile_visits += usize::from(volatile);
            state.volatile_visits
        };
        let computed = self.compute(src, from_pin, ctx);
        let mut state = self.state.borrow_mut();
        state.depth -= 1;
        if memoize && state.depth > 0 && state.volatile_visits == volatile_before {
            if let Some(value) = computed.as_ref().filter(|_| self.error.get().is_none()) {
                state.memo.insert(key, value.clone());
            }
        }
        computed
    }

    fn compute(&self, src: &BlueprintNode, from_pin: &str, ctx: &EngineContext) -> Option<Value> {
        match &src.kind {
            BlueprintNodeKind::EventTick if from_pin == "dt" => Some(json!(self.graph.last_dt)),
            BlueprintNodeKind::EventOnVfxCollision { .. } if from_pin == "hit_location" => self
                .graph
                .variables
                .get("__last_vfx_hit_pos")
                .cloned()
                .or_else(|| Some(json!([0.0, 0.0, 0.0]))),
            BlueprintNodeKind::ConstFloat(f) => Some(json!(f)),
            BlueprintNodeKind::ConstInt(i) => Some(json!(i)),
            BlueprintNodeKind::ConstBool(b) => Some(json!(b)),
            BlueprintNodeKind::ConstString(s) => Some(json!(s)),
            BlueprintNodeKind::ConstVec3(v) => Some(json!(v)),
            BlueprintNodeKind::LevelActorRef { actor_name, .. } => Some(json!(actor_name)),
            BlueprintNodeKind::GetVariable { name } => {
                self.graph.variables.get(name).cloned().or_else(|| {
                    self.graph
                        .components
                        .iter()
                        .find(|c| c.name == *name)
                        .map(|c| json!(c.name))
                })
            }
            BlueprintNodeKind::GetTargetProperty {
                target_name,
                property_name,
                ..
            } => {
                let t_in = self.eval_string_input(src.id, "target", ctx);
                let target = if t_in.is_empty() {
                    target_name.as_str()
                } else {
                    t_in.as_str()
                };
                // 1. Try local BlueprintComponent first
                if let Some(c) = self.graph.components.iter().find(|c| c.name == target) {
                    return match property_name.as_str() {
                        "Visible" | "Visibility" => Some(json!(c.visible)),
                        "Location" | "RelativeLocation" => Some(json!(c.location)),
                        "Rotation" | "RelativeRotation" => Some(json!(c.rotation_deg)),
                        "Scale" | "RelativeScale3D" => Some(json!(c.scale)),
                        "Intensity" => Some(json!(c.intensity as f64)),
                        "LightColor" | "Color" => Some(json!(c.color)),
                        "AttenuationRadius" | "Radius" => Some(json!(c.radius as f64)),
                        "FOV" | "FieldOfView" => Some(json!(c.fov_degrees as f64)),
                        "TargetArmLength" | "ArmLength" => Some(json!(c.arm_length as f64)),
                        "BoxExtent" | "Extents" => Some(json!(c.extents)),
                        "AssetPath" => Some(json!(c.asset_path)),
                        "Material" | "MaterialName" => Some(json!(c.material_name)),
                        _ => None,
                    };
                }
                // 2. Otherwise read live World Entity property
                let w = ctx.world.read();
                let ent = w.find_by_name(target)?;
                match property_name.as_str() {
                    "Visible" | "Visibility" | "Active" => Some(json!(ent.active)),
                    "Location" | "RelativeLocation" | "WorldLocation" => Some(json!([
                        ent.transform.position.x,
                        ent.transform.position.y,
                        ent.transform.position.z
                    ])),
                    "Rotation" | "RelativeRotation" | "WorldRotation" => Some(json!(
                        crate::math_transform::quat_to_rotator(ent.transform.rotation)
                    )),
                    "Scale" | "RelativeScale3D" => Some(json!([
                        ent.transform.scale.x,
                        ent.transform.scale.y,
                        ent.transform.scale.z
                    ])),
                    "Intensity" => ent.light.as_ref().map(|l| json!(l.intensity as f64)),
                    "LightColor" | "Color" => ent.light.as_ref().map(|l| json!(l.color)),
                    "AttenuationRadius" | "Radius" => {
                        ent.light.as_ref().map(|l| json!(l.radius as f64))
                    }
                    "OuterConeAngle" => ent.light.as_ref().map(|l| json!(l.outer_cone_deg as f64)),
                    "FOV" | "FieldOfView" => {
                        ent.camera.as_ref().map(|c| json!(c.fov_degrees as f64))
                    }
                    "TrackingSpeed" => ent.camera.as_ref().map(|c| json!(c.tracking_speed as f64)),
                    "AutoPlay" => ent.cutscene.as_ref().map(|c| json!(c.auto_play)),
                    "Duration" => ent.cutscene.as_ref().map(|c| json!(c.duration as f64)),
                    "DialogueLine" => ent.cutscene.as_ref().map(|c| json!(c.dialogue_line)),
                    "Material" | "MaterialName" => ent.material.as_ref().map(|m| json!(m)),
                    "Mesh" | "AssetPath" => ent.mesh.as_ref().map(|m| json!(m)),
                    other => ent.components.get(other).cloned(),
                }
            }
            BlueprintNodeKind::IncrementVar { name, .. } => self.graph.variables.get(name).cloned(),
            BlueprintNodeKind::ForLoop { .. } | BlueprintNodeKind::ForLoopWithBreak { .. } => self
                .graph
                .variables
                .get("_loop_index")
                .cloned()
                .or_else(|| Some(json!(0))),
            BlueprintNodeKind::FlipFlop => Some(json!(*self
                .graph
                .flip_flop_state
                .get(&src.id)
                .unwrap_or(&false))),
            BlueprintNodeKind::Select => {
                let cond = self
                    .eval_data_input(src.id, "condition", ctx)
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                if cond {
                    self.eval_data_input(src.id, "a", ctx)
                } else {
                    self.eval_data_input(src.id, "b", ctx)
                }
            }
            BlueprintNodeKind::ArrayGet { array_var } => {
                let idx = self
                    .eval_data_input(src.id, "index", ctx)
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0)
                    .max(0) as usize;
                self.graph
                    .variables
                    .get(array_var)
                    .and_then(|v| v.as_array())
                    .and_then(|a| a.get(idx))
                    .cloned()
            }
            BlueprintNodeKind::ArrayLength { array_var } => {
                let len = self
                    .graph
                    .variables
                    .get(array_var)
                    .and_then(|v| v.as_array())
                    .map(|a| a.len())
                    .unwrap_or(0);
                Some(json!(len as i64))
            }
            BlueprintNodeKind::ArrayAddUnique { .. } => self
                .graph
                .variables
                .get(&format!("__arr_unique_idx_{}", src.id))
                .cloned()
                .or_else(|| Some(json!(-1))),
            BlueprintNodeKind::MapKeys { map_var } => {
                let keys: Vec<Value> = self
                    .graph
                    .variables
                    .get(map_var)
                    .and_then(|v| v.as_object())
                    .map(|m| m.keys().map(|k| json!(k)).collect())
                    .unwrap_or_default();
                Some(Value::Array(keys))
            }
            BlueprintNodeKind::MapValues { map_var } => {
                let vals: Vec<Value> = self
                    .graph
                    .variables
                    .get(map_var)
                    .and_then(|v| v.as_object())
                    .map(|m| m.values().cloned().collect())
                    .unwrap_or_default();
                Some(Value::Array(vals))
            }
            BlueprintNodeKind::GetSelf => Some(json!(self.graph.name)),
            BlueprintNodeKind::GetComponentRef { component_name } => {
                Some(json!(format!("{}.{}", self.graph.name, component_name)))
            }
            BlueprintNodeKind::Reroute { .. } => self.eval_data_input(src.id, "in", ctx),
            BlueprintNodeKind::CreateWidget { widget_class } => self
                .graph
                .variables
                .get(&format!("__widget_out_{}", src.id))
                .cloned()
                .or_else(|| Some(json!(widget_class))),
            BlueprintNodeKind::EventCustom { event_name } => Some(json!(event_name)),
            BlueprintNodeKind::EventOnInterfaceMessage {
                interface_name,
                function_name,
            } if from_pin == "delegate_out" => {
                Some(json!(format!("bpi.{}.{}", interface_name, function_name)))
            }
            BlueprintNodeKind::MathAdd => {
                let a = self
                    .eval_data_input(src.id, "a", ctx)
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                let b = self
                    .eval_data_input(src.id, "b", ctx)
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                Some(json!(a + b))
            }
            BlueprintNodeKind::MathSub => {
                let a = self
                    .eval_data_input(src.id, "a", ctx)
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                let b = self
                    .eval_data_input(src.id, "b", ctx)
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                Some(json!(a - b))
            }
            BlueprintNodeKind::MathMul => {
                let a = self
                    .eval_data_input(src.id, "a", ctx)
                    .and_then(|v| v.as_f64())
                    .unwrap_or(1.0);
                let b = self
                    .eval_data_input(src.id, "b", ctx)
                    .and_then(|v| v.as_f64())
                    .unwrap_or(1.0);
                Some(json!(a * b))
            }
            BlueprintNodeKind::MathDiv => {
                let a = self
                    .eval_data_input(src.id, "a", ctx)
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                let b = self
                    .eval_data_input(src.id, "b", ctx)
                    .and_then(|v| v.as_f64())
                    .unwrap_or(1.0);
                Some(json!(if b.abs() > 1e-6 { a / b } else { 0.0 }))
            }
            BlueprintNodeKind::MathMod => {
                let a = self
                    .eval_data_input(src.id, "a", ctx)
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                let b = self
                    .eval_data_input(src.id, "b", ctx)
                    .and_then(|v| v.as_f64())
                    .unwrap_or(1.0);
                Some(json!(if b.abs() > 1e-6 { a % b } else { 0.0 }))
            }
            BlueprintNodeKind::MathAbs => {
                let a = self
                    .eval_data_input(src.id, "a", ctx)
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                Some(json!(a.abs()))
            }
            BlueprintNodeKind::MathSin => {
                let a = self
                    .eval_data_input(src.id, "a", ctx)
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                Some(json!(a.sin()))
            }
            BlueprintNodeKind::MathCos => {
                let a = self
                    .eval_data_input(src.id, "a", ctx)
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                Some(json!(a.cos()))
            }
            BlueprintNodeKind::MathPow => {
                let a = self
                    .eval_data_input(src.id, "a", ctx)
                    .and_then(|v| v.as_f64())
                    .unwrap_or(1.0);
                let b = self
                    .eval_data_input(src.id, "b", ctx)
                    .and_then(|v| v.as_f64())
                    .unwrap_or(1.0);
                Some(json!(a.powf(b)))
            }
            BlueprintNodeKind::MathMin => {
                let a = self
                    .eval_data_input(src.id, "a", ctx)
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                let b = self
                    .eval_data_input(src.id, "b", ctx)
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                Some(json!(a.min(b)))
            }
            BlueprintNodeKind::MathMax => {
                let a = self
                    .eval_data_input(src.id, "a", ctx)
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                let b = self
                    .eval_data_input(src.id, "b", ctx)
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                Some(json!(a.max(b)))
            }
            BlueprintNodeKind::MathLerp => {
                let a = self
                    .eval_data_input(src.id, "a", ctx)
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                let b = self
                    .eval_data_input(src.id, "b", ctx)
                    .and_then(|v| v.as_f64())
                    .unwrap_or(1.0);
                let t = self
                    .eval_data_input(src.id, "alpha", ctx)
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.5);
                Some(json!(a + (b - a) * t))
            }
            BlueprintNodeKind::MathClamp { min, max } => {
                let a = self
                    .eval_data_input(src.id, "a", ctx)
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                Some(json!(a.clamp(*min, *max)))
            }
            BlueprintNodeKind::RandomFloat { min, max } => {
                use rand::Rng;
                let lo = min.min(*max);
                let hi = max.max(*min + 1e-6);
                Some(json!(rand::thread_rng().gen_range(lo..hi)))
            }
            BlueprintNodeKind::RandomInt { min, max } => {
                use rand::Rng;
                let lo = (*min).min(*max);
                let hi = (*max).max(lo);
                Some(json!(rand::thread_rng().gen_range(lo..=hi)))
            }
            BlueprintNodeKind::GetDistance { entity_a, entity_b } => {
                let w = ctx.world.read();
                let pa = w
                    .find_by_name(entity_a)
                    .map(|e| e.transform.position)
                    .unwrap_or(Vec3::ZERO);
                let pb = w
                    .find_by_name(entity_b)
                    .map(|e| e.transform.position)
                    .unwrap_or(Vec3::ZERO);
                Some(json!(pa.distance(pb) as f64))
            }
            BlueprintNodeKind::GetActorLocation { entity_name } => {
                let w = ctx.world.read();
                let p = w
                    .find_by_name(entity_name)
                    .map(|e| e.transform.position)
                    .unwrap_or(Vec3::ZERO);
                Some(json!([p.x, p.y, p.z]))
            }
            BlueprintNodeKind::CompareGreater => {
                let a = self
                    .eval_data_input(src.id, "a", ctx)
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                let b = self
                    .eval_data_input(src.id, "b", ctx)
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                Some(json!(a > b))
            }
            BlueprintNodeKind::CompareLess => {
                let a = self
                    .eval_data_input(src.id, "a", ctx)
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                let b = self
                    .eval_data_input(src.id, "b", ctx)
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                Some(json!(a < b))
            }
            BlueprintNodeKind::CompareGreaterEq => {
                let a = self
                    .eval_data_input(src.id, "a", ctx)
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                let b = self
                    .eval_data_input(src.id, "b", ctx)
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                Some(json!(a >= b))
            }
            BlueprintNodeKind::CompareLessEq => {
                let a = self
                    .eval_data_input(src.id, "a", ctx)
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                let b = self
                    .eval_data_input(src.id, "b", ctx)
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                Some(json!(a <= b))
            }
            BlueprintNodeKind::CompareEqual => {
                let a = self
                    .eval_data_input(src.id, "a", ctx)
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                let b = self
                    .eval_data_input(src.id, "b", ctx)
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                Some(json!((a - b).abs() < 1e-4))
            }
            BlueprintNodeKind::CompareNotEqual => {
                let a = self
                    .eval_data_input(src.id, "a", ctx)
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                let b = self
                    .eval_data_input(src.id, "b", ctx)
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                Some(json!((a - b).abs() >= 1e-4))
            }
            BlueprintNodeKind::LogicAnd => {
                let a = self
                    .eval_data_input(src.id, "a", ctx)
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let b = self
                    .eval_data_input(src.id, "b", ctx)
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                Some(json!(a && b))
            }
            BlueprintNodeKind::LogicOr => {
                let a = self
                    .eval_data_input(src.id, "a", ctx)
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let b = self
                    .eval_data_input(src.id, "b", ctx)
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                Some(json!(a || b))
            }
            BlueprintNodeKind::LogicXor => {
                let a = self
                    .eval_data_input(src.id, "a", ctx)
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let b = self
                    .eval_data_input(src.id, "b", ctx)
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                Some(json!(a ^ b))
            }
            BlueprintNodeKind::LogicNot => {
                let a = self
                    .eval_data_input(src.id, "a", ctx)
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                Some(json!(!a))
            }
            BlueprintNodeKind::MakeVec3 => {
                let x = self
                    .eval_data_input(src.id, "x", ctx)
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0) as f32;
                let y = self
                    .eval_data_input(src.id, "y", ctx)
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0) as f32;
                let z = self
                    .eval_data_input(src.id, "z", ctx)
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0) as f32;
                Some(json!([x, y, z]))
            }
            BlueprintNodeKind::BreakVec3 => {
                let v = self.eval_vec3_input(src.id, "vec", ctx);
                match from_pin {
                    "x" => Some(json!(v.x as f64)),
                    "y" => Some(json!(v.y as f64)),
                    "z" => Some(json!(v.z as f64)),
                    _ => Some(json!(v.x as f64)),
                }
            }
            BlueprintNodeKind::Vec3Add => {
                let r =
                    self.eval_vec3_input(src.id, "a", ctx) + self.eval_vec3_input(src.id, "b", ctx);
                Some(json!([r.x, r.y, r.z]))
            }
            BlueprintNodeKind::Vec3Sub => {
                let r =
                    self.eval_vec3_input(src.id, "a", ctx) - self.eval_vec3_input(src.id, "b", ctx);
                Some(json!([r.x, r.y, r.z]))
            }
            BlueprintNodeKind::Vec3Scale => {
                let v = self.eval_vec3_input(src.id, "vec", ctx);
                let s = self
                    .eval_data_input(src.id, "scale", ctx)
                    .and_then(|v| v.as_f64())
                    .unwrap_or(1.0) as f32;
                let r = v * s;
                Some(json!([r.x, r.y, r.z]))
            }
            BlueprintNodeKind::Vec3Normalize => {
                let r = self.eval_vec3_input(src.id, "vec", ctx).normalize_or_zero();
                Some(json!([r.x, r.y, r.z]))
            }
            BlueprintNodeKind::Vec3Distance => {
                let a = self.eval_vec3_input(src.id, "a", ctx);
                let b = self.eval_vec3_input(src.id, "b", ctx);
                Some(json!(a.distance(b) as f64))
            }
            BlueprintNodeKind::Vec3Lerp => {
                let a = self.eval_vec3_input(src.id, "a", ctx);
                let b = self.eval_vec3_input(src.id, "b", ctx);
                let t = self
                    .eval_data_input(src.id, "alpha", ctx)
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.5) as f32;
                let r = a.lerp(b, t);
                Some(json!([r.x, r.y, r.z]))
            }
            BlueprintNodeKind::StringAppend => {
                let a = self.eval_string_input(src.id, "a", ctx);
                let b = self.eval_string_input(src.id, "b", ctx);
                Some(json!(format!("{}{}", a, b)))
            }
            BlueprintNodeKind::StringContains => {
                let a = self.eval_string_input(src.id, "a", ctx);
                let b = self.eval_string_input(src.id, "b", ctx);
                Some(json!(a.contains(&b)))
            }
            BlueprintNodeKind::ToString => {
                let s = self.eval_string_input(src.id, "a", ctx);
                Some(json!(s))
            }
            _ => {
                if let Some(val) = crate::math_transform::eval_math_transform_pure(
                    self, src.id, &src.kind, from_pin, ctx,
                ) {
                    Some(val)
                } else if let Some(val) = crate::ue5_core_nodes::eval_ue5_core_pure(
                    self, src.id, &src.kind, from_pin, ctx,
                ) {
                    Some(val)
                } else {
                    self.eval_rust_pure_node(src.id, &src.kind, from_pin, ctx)
                }
            }
        }
    }

    pub(crate) fn eval_vec3_input(&self, node_id: NodeId, pin: &str, ctx: &EngineContext) -> Vec3 {
        value_to_vec3(self.eval_data_input(node_id, pin, ctx))
    }

    pub(crate) fn eval_string_input(
        &self,
        node_id: NodeId,
        pin: &str,
        ctx: &EngineContext,
    ) -> String {
        value_to_string(self.eval_data_input(node_id, pin, ctx))
    }
}

fn value_to_vec3(value: Option<Value>) -> Vec3 {
    let Some(Value::Array(arr)) = value else {
        return Vec3::ZERO;
    };
    let component = |i: usize| arr.get(i).and_then(Value::as_f64).unwrap_or(0.0) as f32;
    Vec3::new(component(0), component(1), component(2))
}

fn value_to_string(value: Option<Value>) -> String {
    match value {
        Some(Value::String(s)) => s,
        Some(other) => other.to_string(),
        None => String::new(),
    }
}

impl BlueprintGraph {
    fn eval_exec_node(
        &mut self,
        id: NodeId,
        in_pin: &str,
        dt: f32,
        ctx: &EngineContext,
        steps: &mut usize,
    ) {
        let Some(kind) = self.nodes.get(&id).map(|n| n.kind.clone()) else {
            return;
        };
        self.last_executed.insert(id);

        match kind {
            BlueprintNodeKind::Branch => {
                let cond = self
                    .eval_data_input(id, "condition", ctx)
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let before = *steps;
                self.exec_from_pin(id, if cond { "true" } else { "false" }, dt, ctx, steps);
                if *steps == before {
                    self.exec_from_pin(
                        id,
                        if cond { "true_out" } else { "false_out" },
                        dt,
                        ctx,
                        steps,
                    );
                }
            }
            BlueprintNodeKind::Sequence { count } => {
                for i in 0..count.max(2) {
                    if *steps >= MAX_EXEC_STEPS {
                        break;
                    }
                    let before = *steps;
                    self.exec_from_pin(id, &format!("then_{}", i), dt, ctx, steps);
                    if *steps == before {
                        *steps += 1;
                    }
                }
            }
            BlueprintNodeKind::ForLoop { start, end } => {
                let lo = self
                    .eval_data_input(id, "first_index", ctx)
                    .and_then(|v| v.as_i64())
                    .unwrap_or(start);
                let hi = self
                    .eval_data_input(id, "last_index", ctx)
                    .and_then(|v| v.as_i64())
                    .map(|v| v + 1)
                    .unwrap_or(end);
                for i in lo..hi {
                    if *steps >= MAX_EXEC_STEPS {
                        break;
                    }
                    self.variables.insert("_loop_index".into(), json!(i));
                    let before = *steps;
                    self.exec_from_pin(id, "loop_body", dt, ctx, steps);
                    if *steps == before {
                        *steps += 1;
                    }
                }
                self.exec_from_pin(id, "completed", dt, ctx, steps);
            }
            BlueprintNodeKind::ForLoopWithBreak { start, end } => {
                let break_key = format!("__loop_break_{}", id);
                if in_pin == "break_in" {
                    self.variables.insert(break_key, json!(true));
                } else {
                    self.variables.insert(break_key.clone(), json!(false));
                    let lo = self
                        .eval_data_input(id, "first_index", ctx)
                        .and_then(|v| v.as_i64())
                        .unwrap_or(start);
                    let hi = self
                        .eval_data_input(id, "last_index", ctx)
                        .and_then(|v| v.as_i64())
                        .map(|v| v + 1)
                        .unwrap_or(end);
                    for i in lo..hi {
                        if *steps >= MAX_EXEC_STEPS
                            || self
                                .variables
                                .get(&break_key)
                                .and_then(|v| v.as_bool())
                                .unwrap_or(false)
                        {
                            break;
                        }
                        self.variables.insert("_loop_index".into(), json!(i));
                        let before = *steps;
                        self.exec_from_pin(id, "loop_body", dt, ctx, steps);
                        if *steps == before {
                            *steps += 1;
                        }
                    }
                    self.exec_from_pin(id, "completed", dt, ctx, steps);
                }
            }
            BlueprintNodeKind::WhileLoop { max_iterations } => {
                let cap = max_iterations.clamp(1, 256);
                for _ in 0..cap {
                    let cond = self
                        .eval_data_input(id, "condition", ctx)
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false);
                    if !cond {
                        break;
                    }
                    self.exec_from_pin(id, "loop_body", dt, ctx, steps);
                }
                self.exec_from_pin(id, "completed", dt, ctx, steps);
            }
            BlueprintNodeKind::FlipFlop => {
                let cur = self.flip_flop_state.entry(id).or_insert(false);
                let pin = if !*cur { "a" } else { "b" };
                *cur = !*cur;
                self.exec_from_pin(id, pin, dt, ctx, steps);
            }
            BlueprintNodeKind::DoOnce => {
                if in_pin == "reset" {
                    self.do_once_fired.remove(&id);
                } else if self.do_once_fired.insert(id) {
                    self.exec_from_pin(id, "exec_out", dt, ctx, steps);
                }
            }
            BlueprintNodeKind::Gate { start_open } => {
                let open = self.gate_open.entry(id).or_insert(start_open);
                match in_pin {
                    "open" => *open = true,
                    "close" => *open = false,
                    "toggle" => *open = !*open,
                    _ => {
                        if *open {
                            self.exec_from_pin(id, "exec_out", dt, ctx, steps);
                        }
                    }
                }
            }
            BlueprintNodeKind::SwitchOnInt => {
                let idx = self
                    .eval_data_input(id, "selection", ctx)
                    .and_then(|v| v.as_i64())
                    .unwrap_or(-1);
                let pin = match idx {
                    0 => "case_0",
                    1 => "case_1",
                    2 => "case_2",
                    _ => "default",
                };
                self.exec_from_pin(id, pin, dt, ctx, steps);
            }
            BlueprintNodeKind::SwitchOnIntCases {
                start_index,
                case_count,
                has_default,
            } => {
                let val = self
                    .eval_data_input(id, "selection", ctx)
                    .and_then(|v| v.as_i64())
                    .unwrap_or(start_index - 1);
                let offset = val - start_index;
                if offset >= 0 && (offset as usize) < case_count.clamp(1, 16) {
                    self.exec_from_pin(id, &format!("case_{}", offset), dt, ctx, steps);
                } else if has_default {
                    self.exec_from_pin(id, "default", dt, ctx, steps);
                }
            }
            BlueprintNodeKind::SwitchOnString { case_a, case_b } => {
                let s = self.eval_string_input(id, "selection", ctx);
                let pin = if s == case_a {
                    "case_a"
                } else if s == case_b {
                    "case_b"
                } else {
                    "default"
                };
                self.exec_from_pin(id, pin, dt, ctx, steps);
            }
            BlueprintNodeKind::SwitchOnStringList {
                cases,
                case_sensitive,
                has_default,
            } => {
                let s = self.eval_string_input(id, "selection", ctx);
                let matched = cases.iter().position(|c| {
                    if case_sensitive {
                        c == &s
                    } else {
                        c.eq_ignore_ascii_case(&s)
                    }
                });
                if let Some(idx) = matched {
                    self.exec_from_pin(id, &format!("case_{}", idx), dt, ctx, steps);
                } else if has_default {
                    self.exec_from_pin(id, "default", dt, ctx, steps);
                }
            }
            BlueprintNodeKind::SwitchOnName { cases, has_default } => {
                let s = self.eval_string_input(id, "selection", ctx);
                if let Some(idx) = cases.iter().position(|c| c.eq_ignore_ascii_case(&s)) {
                    self.exec_from_pin(id, &format!("case_{}", idx), dt, ctx, steps);
                } else if has_default {
                    self.exec_from_pin(id, "default", dt, ctx, steps);
                }
            }
            BlueprintNodeKind::SwitchOnEnum {
                cases, has_default, ..
            } => {
                let raw = self.eval_data_input(id, "selection", ctx);
                let matched = match raw {
                    Some(Value::Number(n)) => {
                        n.as_u64().map(|u| u as usize).filter(|&u| u < cases.len())
                    }
                    Some(Value::String(s)) => cases.iter().position(|c| c.eq_ignore_ascii_case(&s)),
                    _ => None,
                };
                if let Some(idx) = matched {
                    self.exec_from_pin(id, &format!("case_{}", idx), dt, ctx, steps);
                } else if has_default {
                    self.exec_from_pin(id, "default", dt, ctx, steps);
                }
            }
            BlueprintNodeKind::Delay { seconds } => {
                let dur = self
                    .eval_data_input(id, "duration", ctx)
                    .and_then(|v| v.as_f64())
                    .map(|v| v as f32)
                    .unwrap_or(seconds)
                    .max(0.01);
                self.active_delays.entry(id).or_insert(dur);
            }
            BlueprintNodeKind::RetriggerableDelay { seconds } => {
                let dur = self
                    .eval_data_input(id, "duration", ctx)
                    .and_then(|v| v.as_f64())
                    .map(|v| v as f32)
                    .unwrap_or(seconds)
                    .max(0.01);
                // Retriggerable Delay resets the countdown on every re-entry!
                self.active_delays.insert(id, dur);
            }
            BlueprintNodeKind::CallCustomEvent { event_name } => {
                let targets: Vec<NodeId> = self
                    .nodes
                    .values()
                    .filter(|n| matches!(&n.kind, BlueprintNodeKind::EventCustom { event_name: e } if e == &event_name))
                    .map(|n| n.id)
                    .collect();
                for t in targets {
                    self.last_executed.insert(t);
                    self.exec_from_pin(t, "exec_out", dt, ctx, steps);
                }
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::SetVariable { name } => {
                if let Some(val) = self.eval_data_input(id, "value", ctx) {
                    self.variables.insert(name, val);
                }
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::IncrementVar { name, delta } => {
                let cur = self
                    .variables
                    .get(&name)
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                self.variables.insert(name, json!(cur + delta));
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::ArrayPush { array_var } => {
                let item = self.eval_data_input(id, "item", ctx).unwrap_or(json!(0));
                let entry = self.variables.entry(array_var).or_insert_with(|| json!([]));
                if let Some(arr) = entry.as_array_mut() {
                    arr.push(item);
                } else {
                    *entry = json!([item]);
                }
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::ArrayAddUnique { array_var } => {
                let item = self.eval_data_input(id, "item", ctx).unwrap_or(json!(0));
                let entry = self.variables.entry(array_var).or_insert_with(|| json!([]));
                let out_idx: i64 = if let Some(arr) = entry.as_array_mut() {
                    if let Some(existing) = arr.iter().position(|x| x == &item) {
                        existing as i64
                    } else {
                        arr.push(item);
                        (arr.len() - 1) as i64
                    }
                } else {
                    *entry = json!([item]);
                    0
                };
                self.variables
                    .insert(format!("__arr_unique_idx_{id}"), json!(out_idx));
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::ArraySetElem { array_var } => {
                let idx = self
                    .eval_data_input(id, "index", ctx)
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0)
                    .max(0) as usize;
                let item = self.eval_data_input(id, "item", ctx).unwrap_or(json!(0));
                let entry = self.variables.entry(array_var).or_insert_with(|| json!([]));
                if !entry.is_array() {
                    *entry = json!([]);
                }
                if let Some(arr) = entry.as_array_mut() {
                    if idx >= arr.len() {
                        arr.resize(idx + 1, Value::Null);
                    }
                    arr[idx] = item;
                }
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::ArrayClear { array_var } => {
                self.variables.insert(array_var, json!([]));
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::MapClear { map_var } => {
                self.variables.insert(map_var, json!({}));
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::PrintLog { message } => {
                let dynamic_msg = self.eval_data_input(id, "msg", ctx).map(|v| match v {
                    Value::String(s) => s,
                    other => other.to_string(),
                });
                let text = dynamic_msg.unwrap_or(message);
                ctx.logger
                    .info("Blueprint", format!("[{}] {}", self.name, text));
                ctx.hooks.do_action(
                    "blueprint.print_screen",
                    &self.name,
                    &json!({
                        "blueprint": self.name,
                        "text": text,
                        "duration": 3.5,
                        "color": [0, 186, 255],
                    }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::SpawnEntity {
                name,
                mesh,
                material,
                position,
            } => {
                let spawned_id = ctx.world.write().spawn(
                    Entity::new(name)
                        .with_transform(Transform::from_xyz(position[0], position[1], position[2]))
                        .with_mesh(mesh, material)
                        .with_tag("BlueprintSpawned"),
                );
                ctx.changes
                    .write()
                    .mark(spawned_id, engine_core::command::DirtyFlags::GEOMETRY_ALL);
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::SpawnPrefab {
                prefab_name,
                position,
            } => {
                if let Some(pf) = ctx.prefabs.read().get(&prefab_name).cloned() {
                    let spawned = pf.spawn_into(&mut ctx.world.write(), Vec3::from_array(position));
                    let mut ch = ctx.changes.write();
                    for sid in spawned {
                        ch.mark(sid, engine_core::command::DirtyFlags::GEOMETRY_ALL);
                    }
                }
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::DestroyEntity { entity_name } => {
                let mut removed_id = None;
                let mut w = ctx.world.write();
                if let Some(eid) = w.find_by_name(&entity_name).map(|e| e.id) {
                    w.despawn(eid);
                    removed_id = Some(eid);
                }
                drop(w);
                if let Some(eid) = removed_id {
                    ctx.changes
                        .write()
                        .mark(eid, engine_core::command::DirtyFlags::GEOMETRY_ALL);
                }
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::MoveEntity { entity_name, delta } => {
                let mut moved_id = None;
                let mut world = ctx.world.write();
                if let Some(id_ent) = world.find_by_name(&entity_name).map(|e| e.id) {
                    if let Some(e) = world.get_mut(id_ent) {
                        e.transform.position += Vec3::from_array(delta) * dt;
                        moved_id = Some(id_ent);
                    }
                }
                drop(world);
                if let Some(eid) = moved_id {
                    ctx.changes
                        .write()
                        .mark(eid, engine_core::command::DirtyFlags::TRANSFORM_ALL);
                }
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::SetEntityPosition {
                entity_name,
                position,
            } => {
                let mut moved_id = None;
                let mut world = ctx.world.write();
                if let Some(id_ent) = world.find_by_name(&entity_name).map(|e| e.id) {
                    if let Some(e) = world.get_mut(id_ent) {
                        e.transform.position = Vec3::from_array(position);
                        moved_id = Some(id_ent);
                    }
                }
                drop(world);
                if let Some(eid) = moved_id {
                    ctx.changes
                        .write()
                        .mark(eid, engine_core::command::DirtyFlags::TRANSFORM_ALL);
                }
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::RotateEntityYaw {
                entity_name,
                degrees_per_sec,
            } => {
                let mut world = ctx.world.write();
                if let Some(id_ent) = world.find_by_name(&entity_name).map(|e| e.id) {
                    if let Some(e) = world.get_mut(id_ent) {
                        let q = glam::Quat::from_rotation_y((degrees_per_sec * dt).to_radians());
                        e.transform.rotation = (q * e.transform.rotation).normalize();
                    }
                }
                drop(world);
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::SetActorScale { entity_name, scale } => {
                let mut world = ctx.world.write();
                if let Some(id_ent) = world.find_by_name(&entity_name).map(|e| e.id) {
                    if let Some(e) = world.get_mut(id_ent) {
                        e.transform.scale = Vec3::from_array(scale);
                    }
                }
                drop(world);
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::LookAtTarget {
                entity_name,
                target_name,
            } => {
                let mut world = ctx.world.write();
                let target_pos = world
                    .find_by_name(&target_name)
                    .map(|e| e.transform.position);
                if let (Some(id_ent), Some(tpos)) =
                    (world.find_by_name(&entity_name).map(|e| e.id), target_pos)
                {
                    if let Some(e) = world.get_mut(id_ent) {
                        let d = tpos - e.transform.position;
                        let yaw = d.x.atan2(d.z);
                        e.transform.rotation = glam::Quat::from_rotation_y(yaw);
                    }
                }
                drop(world);
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::ApplyDamage {
                target_name,
                amount,
            } => {
                let hp_key = format!("{}_HP", target_name);
                let cur_hp = self
                    .variables
                    .get(&hp_key)
                    .and_then(|v| v.as_f64())
                    .unwrap_or(100.0);
                let next_hp = (cur_hp - amount).max(0.0);
                self.variables.insert(hp_key, json!(next_hp));
                ctx.hooks.do_action(
                    "gameplay.damage",
                    &format!("blueprint:{}", self.name),
                    &json!({ "target": target_name, "amount": amount, "remaining_hp": next_hp }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::AddPhysicsImpulse {
                entity_name,
                impulse,
            } => {
                ctx.hooks.do_action(
                    "blueprint.physics_impulse",
                    &format!("blueprint:{}", self.name),
                    &json!({ "entity": entity_name, "impulse": impulse }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::PlayAnimation {
                entity_name,
                state_name,
            } => {
                ctx.hooks.do_action(
                    "blueprint.play_animation",
                    &format!("blueprint:{}", self.name),
                    &json!({ "entity": entity_name, "state": state_name }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::LineTraceByChannel {
                origin_entity,
                distance,
                out_hit_actor_var,
                out_hit_distance_var,
                log_hit,
                trace_channel,
                ignore_self,
                ignore_actors,
                draw_debug,
                debug_duration,
                ..
            } => {
                self.run_single_trace(
                    id,
                    "LineTraceByChannel",
                    &origin_entity,
                    distance,
                    crate::trace::TraceShape::Line,
                    &trace_channel,
                    ignore_self,
                    &ignore_actors,
                    &draw_debug,
                    debug_duration,
                    &out_hit_actor_var,
                    &out_hit_distance_var,
                    log_hit,
                    dt,
                    ctx,
                    steps,
                );
            }
            BlueprintNodeKind::LineTraceForObjects {
                origin_entity,
                distance,
                object_type,
                ignore_self,
                ignore_actors,
                draw_debug,
                debug_duration,
            } => {
                self.run_single_trace(
                    id,
                    "LineTraceForObjects",
                    &origin_entity,
                    distance,
                    crate::trace::TraceShape::Line,
                    &object_type,
                    ignore_self,
                    &ignore_actors,
                    &draw_debug,
                    debug_duration,
                    "",
                    "",
                    false,
                    dt,
                    ctx,
                    steps,
                );
            }
            BlueprintNodeKind::SphereTraceByChannel {
                origin_entity,
                distance,
                radius,
                trace_channel,
                ignore_self,
                ignore_actors,
                draw_debug,
                debug_duration,
            } => {
                self.run_single_trace(
                    id,
                    "SphereTraceByChannel",
                    &origin_entity,
                    distance,
                    crate::trace::TraceShape::Sphere { radius },
                    &trace_channel,
                    ignore_self,
                    &ignore_actors,
                    &draw_debug,
                    debug_duration,
                    "",
                    "",
                    false,
                    dt,
                    ctx,
                    steps,
                );
            }
            BlueprintNodeKind::BoxTraceByChannel {
                origin_entity,
                distance,
                half_size,
                trace_channel,
                ignore_self,
                ignore_actors,
                draw_debug,
                debug_duration,
            } => {
                self.run_single_trace(
                    id,
                    "BoxTraceByChannel",
                    &origin_entity,
                    distance,
                    crate::trace::TraceShape::Box {
                        half_extents: glam::Vec3::from_array(half_size),
                    },
                    &trace_channel,
                    ignore_self,
                    &ignore_actors,
                    &draw_debug,
                    debug_duration,
                    "",
                    "",
                    false,
                    dt,
                    ctx,
                    steps,
                );
            }
            BlueprintNodeKind::CapsuleTraceByChannel {
                origin_entity,
                distance,
                radius,
                half_height,
                trace_channel,
                ignore_self,
                ignore_actors,
                draw_debug,
                debug_duration,
            } => {
                self.run_single_trace(
                    id,
                    "CapsuleTraceByChannel",
                    &origin_entity,
                    distance,
                    crate::trace::TraceShape::Capsule {
                        radius,
                        half_height,
                    },
                    &trace_channel,
                    ignore_self,
                    &ignore_actors,
                    &draw_debug,
                    debug_duration,
                    "",
                    "",
                    false,
                    dt,
                    ctx,
                    steps,
                );
            }
            BlueprintNodeKind::MultiLineTraceByChannel {
                origin_entity,
                distance,
                trace_channel,
                ignore_self,
                ignore_actors,
                draw_debug,
                debug_duration,
            } => {
                self.run_multi_trace(
                    id,
                    "MultiLineTraceByChannel",
                    &origin_entity,
                    distance,
                    crate::trace::TraceShape::Line,
                    &trace_channel,
                    ignore_self,
                    &ignore_actors,
                    &draw_debug,
                    debug_duration,
                    dt,
                    ctx,
                    steps,
                );
            }
            BlueprintNodeKind::MultiSphereTraceByChannel {
                origin_entity,
                distance,
                radius,
                trace_channel,
                ignore_self,
                ignore_actors,
                draw_debug,
                debug_duration,
            } => {
                self.run_multi_trace(
                    id,
                    "MultiSphereTraceByChannel",
                    &origin_entity,
                    distance,
                    crate::trace::TraceShape::Sphere { radius },
                    &trace_channel,
                    ignore_self,
                    &ignore_actors,
                    &draw_debug,
                    debug_duration,
                    dt,
                    ctx,
                    steps,
                );
            }
            BlueprintNodeKind::SphereOverlapActors {
                origin_entity,
                radius,
                object_filter,
                ignore_self,
                ignore_actors,
            } => {
                let pin_center = self.eval_opt_vec3_input(id, "center", ctx);
                let pin_radius = self
                    .eval_data_input(id, "radius", ctx)
                    .and_then(|v| v.as_f64())
                    .map(|f| f as f32);
                let (center, origin_id) = {
                    let w = ctx.world.read();
                    let found = if !origin_entity.is_empty() {
                        w.find_by_name(&origin_entity)
                    } else {
                        None
                    };
                    let oid = if ignore_self {
                        found.map(|e| e.id)
                    } else {
                        None
                    };
                    let c = pin_center.unwrap_or_else(|| {
                        found
                            .map(|e| e.transform.position)
                            .unwrap_or(glam::Vec3::ZERO)
                    });
                    (c, oid)
                };
                let ign: Vec<String> = ignore_actors
                    .split(',')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
                let res = crate::trace::execute_sphere_overlap(
                    ctx,
                    center,
                    pin_radius.unwrap_or(radius),
                    &object_filter,
                    origin_id,
                    &ign,
                );
                self.last_overlap_actors = res.iter().map(|(n, _)| n.clone()).collect();
                if self.last_overlap_actors.is_empty() {
                    self.exec_from_pin(id, "miss", dt, ctx, steps);
                } else {
                    self.exec_from_pin(id, "hit", dt, ctx, steps);
                }
            }
            BlueprintNodeKind::MoveNpcTo {
                entity_name,
                destination,
            } => {
                ctx.hooks.do_action(
                    "blueprint.ai_move_to",
                    &format!("blueprint:{}", self.name),
                    &json!({ "entity": entity_name, "destination": destination }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::SetHudText { widget_name, text } => {
                ctx.hooks.do_action(
                    "blueprint.ui_set_text",
                    &format!("blueprint:{}", self.name),
                    &json!({ "widget": widget_name, "text": text }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::OpenLevel { level_name } => {
                let l_in = self.eval_string_input(id, "level_name", ctx);
                let mut target = if l_in.is_empty() { level_name } else { l_in };
                if target.trim().is_empty() || target.trim() == "L_Floor2" {
                    if let Some(title) = self.nodes.get(&id).map(|n| n.title.trim().to_string()) {
                        let low = title.to_ascii_lowercase();
                        if !title.is_empty() && !low.starts_with("open level") && low != "openlevel"
                        {
                            target = title;
                        }
                    }
                }
                ctx.logger.info(
                    "Blueprint",
                    format!("[{}] OpenLevel -> '{}'", self.name, target),
                );
                ctx.level_streaming
                    .write()
                    .request_open_level(target.clone(), "Default", 0.35);
                ctx.hooks.do_action(
                    "blueprint.open_level",
                    &format!("blueprint:{}", self.name),
                    &json!({ "level": target }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::SaveGameSlot { slot_name } => {
                ctx.persistence
                    .write()
                    .record_world_state(&ctx.world.read());
                let path = format!("saves/{}.json", slot_name);
                let _ = ctx
                    .persistence
                    .read()
                    .save_to_file(std::path::Path::new(&path));
                ctx.logger
                    .info("Blueprint", format!("Saved game slot '{}'", path));
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::LoadGameSlot { slot_name } => {
                let path = format!("saves/{}.json", slot_name);
                if ctx
                    .persistence
                    .write()
                    .load_from_file(std::path::Path::new(&path))
                    .is_ok()
                {
                    ctx.persistence
                        .read()
                        .apply_to_world(&mut ctx.world.write());
                    ctx.logger
                        .info("Blueprint", format!("Loaded game slot '{}'", path));
                }
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::SetEntityMaterial {
                entity_name,
                material,
            } => {
                let mut world = ctx.world.write();
                if let Some(id_ent) = world.find_by_name(&entity_name).map(|e| e.id) {
                    if let Some(e) = world.get_mut(id_ent) {
                        e.material = Some(material);
                    }
                }
                drop(world);
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::SetEntityActive {
                entity_name,
                active,
            } => {
                let mut world = ctx.world.write();
                if let Some(id_ent) = world.find_by_name(&entity_name).map(|e| e.id) {
                    if let Some(e) = world.get_mut(id_ent) {
                        e.active = active;
                    }
                }
                drop(world);
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::CameraShake { intensity } => {
                ctx.hooks.do_action(
                    "blueprint.camera_shake",
                    &format!("blueprint:{}", self.name),
                    &json!({ "intensity": intensity }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::NotifyQuestEvent { event_key, amount } => {
                ctx.hooks.do_action(
                    "blueprint.quest_event",
                    &format!("blueprint:{}", self.name),
                    &json!({ "event_key": event_key, "amount": amount }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::AddMapMarker {
                marker_id,
                label,
                location,
                category,
            } => {
                ctx.hooks.do_action(
                    "cartography.add_marker",
                    &format!("blueprint:{}", self.name),
                    &json!({ "marker_id": marker_id, "label": label, "location": location, "category": category }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::RemoveMapMarker { marker_id } => {
                ctx.hooks.do_action(
                    "cartography.remove_marker",
                    &format!("blueprint:{}", self.name),
                    &json!({ "marker_id": marker_id }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::SetWaypoint { location, label } => {
                ctx.hooks.do_action(
                    "cartography.set_waypoint",
                    &format!("blueprint:{}", self.name),
                    &json!({ "location": location, "label": label }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::SetMinimapZoom { zoom_m } => {
                ctx.hooks.do_action(
                    "cartography.set_minimap_zoom",
                    &format!("blueprint:{}", self.name),
                    &json!({ "zoom_m": zoom_m }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::ShowLocationBanner { title, subtitle } => {
                ctx.hooks.do_action(
                    "ui.show_location_banner",
                    &format!("blueprint:{}", self.name),
                    &json!({ "title": title, "subtitle": subtitle }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::ShowBossHud { boss_name, visible } => {
                ctx.hooks.do_action(
                    "ui.show_boss_hud",
                    &format!("blueprint:{}", self.name),
                    &json!({ "boss_name": boss_name, "visible": visible }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::UpdateMissionTracker {
                quest_id,
                objective_text,
                progress,
                total,
            } => {
                ctx.hooks.do_action(
                    "ui.update_mission_tracker",
                    &format!("blueprint:{}", self.name),
                    &json!({ "quest_id": quest_id, "objective_text": objective_text, "progress": progress, "total": total }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::SetSurfaceMaterial {
                target_id,
                material_name,
            } => {
                ctx.hooks.do_action(
                    "world.set_surface_material",
                    &format!("blueprint:{}", self.name),
                    &json!({ "target_id": target_id, "material_name": material_name }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::PlaySoundSurface { surface } => {
                ctx.hooks.do_action(
                    "blueprint.play_sound",
                    &format!("blueprint:{}", self.name),
                    &json!({ "surface": surface }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::NiagaraSpawnAtLocation {
                system_name,
                location,
                scale,
                tag,
            } => {
                let loc = self
                    .eval_data_input(id, "location", ctx)
                    .and_then(|v| v.as_array().cloned())
                    .filter(|a| a.len() == 3)
                    .map(|a| {
                        [
                            a[0].as_f64().unwrap_or(0.0) as f32,
                            a[1].as_f64().unwrap_or(0.0) as f32,
                            a[2].as_f64().unwrap_or(0.0) as f32,
                        ]
                    })
                    .unwrap_or(location);
                let sc = self
                    .eval_data_input(id, "scale", ctx)
                    .and_then(|v| v.as_f64())
                    .map(|v| v as f32)
                    .unwrap_or(scale);
                ctx.hooks.do_action(
                    "niagara.spawn_at_location",
                    &format!("blueprint:{}", self.name),
                    &json!({ "system_name": system_name, "location": loc, "scale": sc, "tag": tag }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::NiagaraSetUserParam {
                instance_tag,
                param_name,
                value,
            } => {
                let v = self
                    .eval_data_input(id, "value", ctx)
                    .and_then(|x| x.as_f64())
                    .map(|x| x as f32)
                    .unwrap_or(value);
                ctx.hooks.do_action(
                    "niagara.set_user_param",
                    &format!("blueprint:{}", self.name),
                    &json!({ "instance_tag": instance_tag, "param_name": param_name, "value": v }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::NiagaraTriggerSurfaceImpact {
                surface,
                location,
                intensity,
            } => {
                let loc = self
                    .eval_data_input(id, "location", ctx)
                    .and_then(|v| v.as_array().cloned())
                    .filter(|a| a.len() == 3)
                    .map(|a| {
                        [
                            a[0].as_f64().unwrap_or(0.0) as f32,
                            a[1].as_f64().unwrap_or(0.0) as f32,
                            a[2].as_f64().unwrap_or(0.0) as f32,
                        ]
                    })
                    .unwrap_or(location);
                let inten = self
                    .eval_data_input(id, "intensity", ctx)
                    .and_then(|x| x.as_f64())
                    .map(|x| x as f32)
                    .unwrap_or(intensity);
                ctx.hooks.do_action(
                    "niagara.surface_impact",
                    &format!("blueprint:{}", self.name),
                    &json!({ "surface": surface, "location": loc, "intensity": inten }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::AbpLinkAnimLayer {
                layer_name,
                blend_time,
            } => {
                ctx.hooks.do_action(
                    "abp.link_anim_layer",
                    &format!("blueprint:{}", self.name),
                    &json!({ "layer_name": layer_name, "blend_time": blend_time }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::AbpPlayMontage {
                montage_name,
                slot,
                blend_in,
                blend_out,
            } => {
                ctx.hooks.do_action(
                    "abp.play_montage",
                    &format!("blueprint:{}", self.name),
                    &json!({ "montage_name": montage_name, "slot": slot, "blend_in": blend_in, "blend_out": blend_out }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::FireHook { hook_name, payload } => {
                ctx.hooks
                    .do_action(&hook_name, &format!("blueprint:{}", self.name), &payload);
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::SetPersistenceFlag { key, value } => {
                ctx.persistence.write().set_global_flag(key, value);
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::CallFunction { function_name } => {
                if let Some(idx) = self.functions.iter().position(|f| f.name == function_name) {
                    let mut sub = self.functions[idx].graph.clone();
                    sub.variables = self.variables.clone();
                    let entries: Vec<NodeId> = sub
                        .nodes
                        .values()
                        .filter(|n| matches!(n.kind, BlueprintNodeKind::FunctionEntry { .. }))
                        .map(|n| n.id)
                        .collect();
                    for e in entries {
                        sub.last_executed.insert(e);
                        let mut sub_steps = 0;
                        sub.exec_from_pin(e, "exec_out", dt, ctx, &mut sub_steps);
                    }
                    self.variables = sub.variables.clone();
                    self.functions[idx].graph = sub;
                }
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::CallMacro { macro_name } => {
                if let Some(idx) = self.macros.iter().position(|m| m.name == macro_name) {
                    let mut sub = self.macros[idx].graph.clone();
                    sub.variables = self.variables.clone();
                    let entries: Vec<NodeId> = sub
                        .nodes
                        .values()
                        .filter(|n| matches!(n.kind, BlueprintNodeKind::MacroEntry { .. }))
                        .map(|n| n.id)
                        .collect();
                    for e in entries {
                        sub.last_executed.insert(e);
                        let mut sub_steps = 0;
                        sub.exec_from_pin(e, "exec_out", dt, ctx, &mut sub_steps);
                    }
                    self.variables = sub.variables.clone();
                    self.macros[idx].graph = sub;
                }
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::CallDispatcher { dispatcher_name } => {
                let fval = self
                    .eval_data_input(id, "float_val", ctx)
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                let sval = self.eval_string_input(id, "string_val", ctx);
                let vval = self.eval_vec3_input(id, "vec3_val", ctx);
                let payload = json!({
                    "source_bp": self.name,
                    "dispatcher": dispatcher_name,
                    "float_val": fval,
                    "string_val": sval,
                    "vec3_val": [vval.x, vval.y, vval.z],
                });
                // 1. Cross-Blueprint decoupled delivery (for all Blueprints bound via BindEventToDispatcher)
                ctx.hooks.do_action(
                    "bp.dispatcher.call",
                    &format!("blueprint:{}", self.name),
                    &payload,
                );
                // 2. Engine/Plugin hook broadcast
                ctx.hooks.do_action(
                    &format!("bp.dispatcher.{}", dispatcher_name),
                    &format!("blueprint:{}", self.name),
                    &payload,
                );
                // 3. Local same-graph EventCustom listeners
                self.last_interface_payload = (
                    self.name.clone(),
                    fval,
                    sval.clone(),
                    [vval.x, vval.y, vval.z],
                );
                let targets: Vec<NodeId> = self
                    .nodes
                    .values()
                    .filter(|n| matches!(&n.kind, BlueprintNodeKind::EventCustom { event_name } if event_name == &dispatcher_name))
                    .map(|n| n.id)
                    .collect();
                for t in targets {
                    self.last_executed.insert(t);
                    self.exec_from_pin(t, "exec_out", dt, ctx, steps);
                }
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::PlayCutscene { cutscene_actor } => {
                let a_in = self.eval_string_input(id, "actor", ctx);
                let target = if a_in.is_empty() {
                    cutscene_actor
                } else {
                    a_in
                };
                ctx.hooks.do_action(
                    "cutscene.play",
                    &format!("blueprint:{}", self.name),
                    &json!({ "cutscene_actor": target }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::CreateWidget { widget_class } => {
                let c_in = self.eval_string_input(id, "widget_class", ctx);
                let wclass = if c_in.is_empty() { widget_class } else { c_in };
                self.variables
                    .insert(format!("__widget_out_{}", id), json!(wclass));
                ctx.hooks.do_action(
                    "ui.create_widget",
                    &format!("blueprint:{}", self.name),
                    &json!({ "widget_class": wclass }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::AddToViewport {
                widget_class,
                z_order,
            } => {
                let t_in = self.eval_string_input(id, "target", ctx);
                let wclass = if t_in.is_empty() { widget_class } else { t_in };
                ctx.hooks.do_action(
                    "ui.add_to_viewport",
                    &format!("blueprint:{}", self.name),
                    &json!({ "widget_class": wclass, "z_order": z_order }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::RemoveFromParent { widget_class } => {
                let t_in = self.eval_string_input(id, "target", ctx);
                let wclass = if t_in.is_empty() { widget_class } else { t_in };
                ctx.hooks.do_action(
                    "ui.remove_from_parent",
                    &format!("blueprint:{}", self.name),
                    &json!({ "widget_class": wclass }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::SetShowMouseCursor { show } => {
                let s_val = self
                    .eval_data_input(id, "show", ctx)
                    .and_then(|v| v.as_bool())
                    .unwrap_or(show);
                ctx.hooks.do_action(
                    "ui.set_show_mouse_cursor",
                    &format!("blueprint:{}", self.name),
                    &json!({ "show": s_val }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::SetTargetProperty {
                target_name,
                property_name,
                default_value,
                ..
            } => {
                let t_in = self.eval_string_input(id, "target", ctx);
                let target = if t_in.is_empty() { target_name } else { t_in };
                let val = self.eval_data_input(id, "value", ctx).or_else(|| {
                    if default_value.is_null() {
                        None
                    } else {
                        Some(default_value)
                    }
                });
                // 1. Try local BlueprintComponent first
                if let Some(c) = self.components.iter_mut().find(|c| c.name == target) {
                    if let Some(ref v) = val {
                        match property_name.as_str() {
                            "Visible" | "Visibility" => {
                                if let Some(b) = v.as_bool() {
                                    c.visible = b;
                                }
                            }
                            "Location" | "RelativeLocation" => {
                                let p = crate::math_transform::parse_vec3(
                                    Some(v.clone()),
                                    glam::Vec3::from_array(c.location),
                                );
                                c.location = p.to_array();
                            }
                            "Rotation" | "RelativeRotation" => {
                                c.rotation_deg =
                                    crate::math_transform::parse_rotator(Some(v.clone()));
                            }
                            "Scale" | "RelativeScale3D" => {
                                let s = crate::math_transform::parse_vec3(
                                    Some(v.clone()),
                                    glam::Vec3::from_array(c.scale),
                                );
                                c.scale = s.to_array();
                            }
                            "Intensity" => {
                                if let Some(f) = v.as_f64() {
                                    c.intensity = f as f32;
                                }
                            }
                            "LightColor" | "Color" => {
                                let col = crate::math_transform::parse_vec3(
                                    Some(v.clone()),
                                    glam::Vec3::from_array(c.color),
                                );
                                c.color = col.to_array();
                            }
                            "AttenuationRadius" | "Radius" => {
                                if let Some(f) = v.as_f64() {
                                    c.radius = f as f32;
                                }
                            }
                            "FOV" | "FieldOfView" => {
                                if let Some(f) = v.as_f64() {
                                    c.fov_degrees = f as f32;
                                }
                            }
                            "TargetArmLength" | "ArmLength" => {
                                if let Some(f) = v.as_f64() {
                                    c.arm_length = f as f32;
                                }
                            }
                            "BoxExtent" | "Extents" => {
                                let ex = crate::math_transform::parse_vec3(
                                    Some(v.clone()),
                                    glam::Vec3::from_array(c.extents),
                                );
                                c.extents = ex.to_array();
                            }
                            "AssetPath" => {
                                if let Some(s) = v.as_str() {
                                    c.asset_path = s.to_string();
                                }
                            }
                            "Material" | "MaterialName" => {
                                if let Some(s) = v.as_str() {
                                    c.material_name = s.to_string();
                                }
                            }
                            _ => {}
                        }
                    }
                } else if let Some(v) = val {
                    // 2. Otherwise update live World Entity property
                    let mut w = ctx.world.write();
                    if let Some(eid) = w.find_by_name(&target).map(|e| e.id) {
                        if let Some(ent) = w.get_mut(eid) {
                            match property_name.as_str() {
                                "Visible" | "Visibility" | "Active" => {
                                    if let Some(b) = v.as_bool() {
                                        ent.active = b;
                                    }
                                }
                                "Location" | "RelativeLocation" | "WorldLocation" => {
                                    ent.transform.position = crate::math_transform::parse_vec3(
                                        Some(v),
                                        ent.transform.position,
                                    );
                                }
                                "Rotation" | "RelativeRotation" | "WorldRotation" => {
                                    ent.transform.rotation = crate::math_transform::rotator_to_quat(
                                        crate::math_transform::parse_rotator(Some(v)),
                                    );
                                }
                                "Scale" | "RelativeScale3D" => {
                                    ent.transform.scale = crate::math_transform::parse_vec3(
                                        Some(v),
                                        ent.transform.scale,
                                    );
                                }
                                "Intensity" => {
                                    if let (Some(l), Some(f)) = (ent.light.as_mut(), v.as_f64()) {
                                        l.intensity = f as f32;
                                    }
                                }
                                "LightColor" | "Color" => {
                                    if let Some(l) = ent.light.as_mut() {
                                        l.color = crate::math_transform::parse_vec3(
                                            Some(v),
                                            glam::Vec3::from_array(l.color),
                                        )
                                        .to_array();
                                    }
                                }
                                "AttenuationRadius" | "Radius" => {
                                    if let (Some(l), Some(f)) = (ent.light.as_mut(), v.as_f64()) {
                                        l.radius = f as f32;
                                    }
                                }
                                "OuterConeAngle" => {
                                    if let (Some(l), Some(f)) = (ent.light.as_mut(), v.as_f64()) {
                                        l.outer_cone_deg = f as f32;
                                    }
                                }
                                "FOV" | "FieldOfView" => {
                                    if let (Some(c), Some(f)) = (ent.camera.as_mut(), v.as_f64()) {
                                        c.fov_degrees = f as f32;
                                    }
                                }
                                "TrackingSpeed" => {
                                    if let (Some(c), Some(f)) = (ent.camera.as_mut(), v.as_f64()) {
                                        c.tracking_speed = f as f32;
                                    }
                                }
                                "AutoPlay" => {
                                    if let (Some(c), Some(b)) = (ent.cutscene.as_mut(), v.as_bool())
                                    {
                                        c.auto_play = b;
                                    }
                                }
                                "Duration" => {
                                    if let (Some(c), Some(f)) = (ent.cutscene.as_mut(), v.as_f64())
                                    {
                                        c.duration = f as f32;
                                    }
                                }
                                "DialogueLine" => {
                                    if let (Some(c), Some(s)) = (ent.cutscene.as_mut(), v.as_str())
                                    {
                                        c.dialogue_line = s.to_string();
                                    }
                                }
                                "Material" | "MaterialName" => {
                                    if let Some(s) = v.as_str() {
                                        ent.material = Some(s.to_string());
                                    }
                                }
                                "Mesh" | "AssetPath" => {
                                    if let Some(s) = v.as_str() {
                                        ent.mesh = Some(s.to_string());
                                    }
                                }
                                other => {
                                    ent.components.insert(other.to_string(), v);
                                }
                            }
                        }
                    }
                }
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::Reroute { .. } => {
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::BindEventToDispatcher {
                target_blueprint,
                dispatcher_name,
                bound_event,
            } => {
                let t_in = self.eval_string_input(id, "target", ctx);
                let source_bp = if t_in.is_empty() {
                    target_blueprint.clone()
                } else {
                    t_in
                };
                let ev_wired = self.eval_string_input(id, "event_delegate", ctx);
                let resolved_ev = if ev_wired.is_empty() {
                    bound_event.clone()
                } else {
                    ev_wired
                };
                ctx.hooks.do_action(
                    "bp.dispatcher.bind",
                    &format!("blueprint:{}", self.name),
                    &json!({
                        "source_bp": source_bp,
                        "dispatcher": dispatcher_name,
                        "listener_bp": self.name,
                        "bound_event": resolved_ev,
                    }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::UnbindEventFromDispatcher {
                target_blueprint,
                dispatcher_name,
                bound_event,
            } => {
                let t_in = self.eval_string_input(id, "target", ctx);
                let source_bp = if t_in.is_empty() {
                    target_blueprint.clone()
                } else {
                    t_in
                };
                let ev_wired = self.eval_string_input(id, "event_delegate", ctx);
                let resolved_ev = if ev_wired.is_empty() {
                    bound_event.clone()
                } else {
                    ev_wired
                };
                ctx.hooks.do_action(
                    "bp.dispatcher.unbind",
                    &format!("blueprint:{}", self.name),
                    &json!({
                        "source_bp": source_bp,
                        "dispatcher": dispatcher_name,
                        "listener_bp": self.name,
                        "bound_event": resolved_ev,
                    }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::UnbindAllFromDispatcher {
                target_blueprint,
                dispatcher_name,
            } => {
                let t_in = self.eval_string_input(id, "target", ctx);
                let source_bp = if t_in.is_empty() {
                    target_blueprint.clone()
                } else {
                    t_in
                };
                ctx.hooks.do_action(
                    "bp.dispatcher.unbind_all",
                    &format!("blueprint:{}", self.name),
                    &json!({
                        "source_bp": source_bp,
                        "dispatcher": dispatcher_name,
                    }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            _ => {
                if !crate::math_transform::exec_actor_transform_node(
                    self, id, &kind, dt, ctx, steps,
                ) && !crate::ue5_core_nodes::exec_ue5_core_node(self, id, &kind, dt, ctx, steps)
                {
                    self.exec_rust_impure_node(id, &kind, dt, ctx, steps);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_sequence_keeps_its_connected_third_output() {
        let ctx = EngineContext::new();
        let mut graph = BlueprintGraph::new("LegacySequence");
        let entry = graph.add_node("Start", [0.0; 2], BlueprintNodeKind::EventBeginPlay);
        let sequence = graph.add_node(
            "Sequence",
            [1.0, 0.0],
            BlueprintNodeKind::Sequence { count: 2 },
        );
        let increment = graph.add_node(
            "Count",
            [2.0, 0.0],
            BlueprintNodeKind::IncrementVar {
                name: "calls".into(),
                delta: 1.0,
            },
        );
        graph.connect(entry, "exec_out", sequence, "exec_in");
        graph.connect(sequence, "then_2", increment, "exec_in");

        let saved = serde_json::to_string(&graph).unwrap();
        let mut loaded: BlueprintGraph = serde_json::from_str(&saved).unwrap();
        loaded.execute_event("BeginPlay", 0.0, &ctx);

        assert_eq!(loaded.variables["calls"], json!(1.0));
        assert_eq!(loaded.nodes[&sequence].kind.pins().1.len(), 3);
    }

    #[test]
    fn recompiling_reindexes_entry_nodes_after_same_size_edits() {
        let ctx = EngineContext::new();
        let mut graph = BlueprintGraph::new("EditedEntry");
        let entry = graph.add_node("Entry", [0.0; 2], BlueprintNodeKind::EventBeginPlay);
        let increment = graph.add_node(
            "Count",
            [1.0, 0.0],
            BlueprintNodeKind::IncrementVar {
                name: "ticks".into(),
                delta: 1.0,
            },
        );
        graph.connect(entry, "exec_out", increment, "exec_in");
        graph.execute_event("Tick", 0.1, &ctx);
        assert!(!graph.variables.contains_key("ticks"));

        graph.nodes.get_mut(&entry).unwrap().kind = BlueprintNodeKind::EventTick;
        graph.compile();
        graph.execute_event("Tick", 0.1, &ctx);

        assert_eq!(graph.variables["ticks"], serde_json::json!(1.0));
    }

    #[test]
    fn simultaneous_delays_can_rearm_each_other_for_the_next_tick() {
        let ctx = EngineContext::new();
        let mut graph = BlueprintGraph::new("LinkedDelays");
        let begin = graph.add_node("Start", [0.0, 0.0], BlueprintNodeKind::EventBeginPlay);
        let first = graph.add_node(
            "First",
            [1.0, 0.0],
            BlueprintNodeKind::Delay { seconds: 0.1 },
        );
        let second = graph.add_node(
            "Second",
            [1.0, 1.0],
            BlueprintNodeKind::Delay { seconds: 0.1 },
        );

        graph.connect(begin, "exec_out", first, "exec_in");
        graph.connect(begin, "exec_out", second, "exec_in");
        graph.connect(first, "completed", second, "exec_in");
        graph.connect(second, "completed", first, "exec_in");

        graph.execute_event("BeginPlay", 0.0, &ctx);
        for _ in 0..3 {
            graph.execute_event("Tick", 0.1, &ctx);
            assert_eq!(graph.active_delays.get(&first), Some(&0.1));
            assert_eq!(graph.active_delays.get(&second), Some(&0.1));
        }
    }

    #[test]
    fn retriggerable_delay_completes_after_its_reset_countdown() {
        let ctx = EngineContext::new();
        let mut graph = BlueprintGraph::new("RetriggeredDelay");
        let entry = graph.add_node("Start", [0.0; 2], BlueprintNodeKind::EventBeginPlay);
        let delay = graph.add_node(
            "Delay",
            [1.0, 0.0],
            BlueprintNodeKind::RetriggerableDelay { seconds: 1.0 },
        );
        let increment = graph.add_node(
            "Count",
            [2.0, 0.0],
            BlueprintNodeKind::IncrementVar {
                name: "completions".into(),
                delta: 1.0,
            },
        );
        graph.connect(entry, "exec_out", delay, "exec_in");
        graph.connect(delay, "completed", increment, "exec_in");

        graph.execute_event("BeginPlay", 0.0, &ctx);
        graph.execute_event("Tick", 0.75, &ctx);
        graph.execute_event("BeginPlay", 0.0, &ctx);
        graph.execute_event("Tick", 0.75, &ctx);
        assert!(!graph.variables.contains_key("completions"));

        graph.execute_event("Tick", 0.25, &ctx);
        graph.execute_event("Tick", 1.0, &ctx);
        assert_eq!(graph.variables["completions"], json!(1.0));
    }

    #[test]
    fn replacing_an_active_delay_cancels_its_continuation() {
        let ctx = EngineContext::new();
        let mut graph = BlueprintGraph::new("EditedDelay");
        let begin = graph.add_node("Start", [0.0, 0.0], BlueprintNodeKind::EventBeginPlay);
        let delay = graph.add_node(
            "Delay",
            [1.0, 0.0],
            BlueprintNodeKind::Delay { seconds: 0.1 },
        );
        let increment = graph.add_node(
            "Count",
            [2.0, 0.0],
            BlueprintNodeKind::IncrementVar {
                name: "completions".into(),
                delta: 1.0,
            },
        );
        graph.connect(begin, "exec_out", delay, "exec_in");
        graph.connect(delay, "completed", increment, "exec_in");

        graph.execute_event("BeginPlay", 0.0, &ctx);
        assert!(graph.active_delays.contains_key(&delay));
        graph.nodes.get_mut(&delay).unwrap().kind = BlueprintNodeKind::EventBeginPlay;
        graph.execute_event("Tick", 0.1, &ctx);

        assert!(!graph.active_delays.contains_key(&delay));
        assert!(!graph.variables.contains_key("completions"));
    }
}
