//! Blueprint Graph Runtime Evaluator (Exec Flow, Data Pins, Functions, Macros, Dispatchers & LineTrace).

use super::*;

impl BlueprintGraph {
    pub fn invalidate_compiled_cache(&mut self) {
        self.compiled_cache.built_for = None;
    }

    fn ensure_compiled_cache(&mut self) {
        let sig = (self.nodes.len(), self.links.len());
        if self.compiled_cache.built_for == Some(sig) {
            return;
        }
        let mut cache = CompiledGraphCache {
            built_for: Some(sig),
            tick_nodes: Vec::new(),
            begin_play_nodes: Vec::new(),
            timer_nodes: Vec::new(),
            outgoing_exec: HashMap::with_capacity(self.nodes.len()),
            incoming_data: HashMap::with_capacity(self.nodes.len()),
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
        for l in &self.links {
            cache
                .outgoing_exec
                .entry(l.from_node)
                .or_default()
                .push((l.from_pin.clone(), l.to_node, l.to_pin.clone()));
            cache
                .incoming_data
                .entry(l.to_node)
                .or_default()
                .push((l.to_pin.clone(), l.from_node, l.from_pin.clone()));
        }
        self.compiled_cache = cache;
    }

    pub fn execute_event(&mut self, event_name: &str, dt: f32, ctx: &EngineContext) {
        self.ensure_compiled_cache();
        self.pure_memo.clear();
        self.last_dt = dt;
        if event_name == "Tick" {
            self.last_executed.clear();
            // Advance GameCooldownGate timers
            for rem in self.cooldown_state.values_mut() {
                *rem = (*rem - dt).max(0.0);
            }
            // Advance stateful Delay timers
            if !self.active_delays.is_empty() {
                let mut completed_delays = Vec::new();
                for (&nid, rem) in &mut self.active_delays {
                    *rem -= dt;
                    if *rem <= 0.0 {
                        completed_delays.push(nid);
                    }
                }
                for nid in completed_delays {
                    self.active_delays.remove(&nid);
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
                            || (!tag_filter.is_empty() && event_name == format!("Overlap:{}", tag_filter))
                    }
                    BlueprintNodeKind::EventOnInterfaceMessage {
                        interface_name,
                        function_name,
                    } => {
                        event_name.eq_ignore_ascii_case(&format!("bpi.{}.{}", interface_name, function_name))
                            || event_name.eq_ignore_ascii_case(function_name)
                    }
                    BlueprintNodeKind::EventOnVfxFinished { tag_filter } => {
                        event_name == "OnVfxFinished"
                            || (!tag_filter.is_empty() && event_name == format!("OnVfxFinished:{}", tag_filter))
                    }
                    BlueprintNodeKind::EventOnVfxCollision { tag_filter } => {
                        event_name == "OnVfxCollision"
                            || (!tag_filter.is_empty() && event_name == format!("OnVfxCollision:{}", tag_filter))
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
    }

    pub(crate) fn exec_from_pin(&mut self, from: NodeId, pin: &str, dt: f32, ctx: &EngineContext, steps: &mut usize) {
        if *steps > 256 {
            return;
        }
        let mut stack_targets: [(NodeId, &str); 4] = [(NodeId::nil(), ""); 4];
        let mut count = 0usize;
        let mut overflow: Vec<(NodeId, String)> = Vec::new();

        if self.compiled_cache.built_for == Some((self.nodes.len(), self.links.len())) {
            if let Some(edges) = self.compiled_cache.outgoing_exec.get(&from) {
                for (fp, to_n, tp) in edges {
                    if fp == pin {
                        overflow.push((*to_n, tp.clone()));
                    }
                }
            }
        } else {
            for l in &self.links {
                if l.from_node == from && l.from_pin == pin {
                    overflow.push((l.to_node, l.to_pin.clone()));
                }
            }
        }
        let _ = (&mut stack_targets, &mut count);

        for (target, in_pin) in overflow {
            *steps += 1;
            self.eval_exec_node(target, &in_pin, dt, ctx, steps);
        }
    }

    pub(crate) fn eval_data_input(&self, node_id: NodeId, pin: &str, ctx: &EngineContext) -> Option<Value> {
        let (from_node, from_pin): (NodeId, &str) = if self.compiled_cache.built_for == Some((self.nodes.len(), self.links.len())) {
            let edges = self.compiled_cache.incoming_data.get(&node_id)?;
            edges
                .iter()
                .find(|(tp, _, _)| tp == pin)
                .map(|(_, fn_id, fp)| (*fn_id, fp.as_str()))?
        } else {
            let l = self
                .links
                .iter()
                .find(|l| l.to_node == node_id && l.to_pin == pin)?;
            (l.from_node, l.from_pin.as_str())
        };
        let src = self.nodes.get(&from_node)?;
        let single_out_cacheable = !matches!(
            src.kind,
            BlueprintNodeKind::RandomFloat { .. }
                | BlueprintNodeKind::RandomInt { .. }
                | BlueprintNodeKind::BreakVec3
        );
        if single_out_cacheable {
            // Safety: `eval_data_input` is only invoked from `&mut self` (`execute_event` / `eval_exec_node`) on a single thread.
            let memo = unsafe { &*self.pure_memo.0.get() };
            if let Some(cached) = memo.get(&from_node) {
                return Some(cached.clone());
            }
        }
        let computed = match &src.kind {
            BlueprintNodeKind::EventTick if from_pin == "dt" => Some(json!(self.last_dt)),
            BlueprintNodeKind::EventOnVfxCollision { .. } if from_pin == "hit_location" => {
                self.variables.get("__last_vfx_hit_pos").cloned().or_else(|| Some(json!([0.0, 0.0, 0.0])))
            }
            BlueprintNodeKind::ConstFloat(f) => Some(json!(f)),
            BlueprintNodeKind::ConstInt(i) => Some(json!(i)),
            BlueprintNodeKind::ConstBool(b) => Some(json!(b)),
            BlueprintNodeKind::ConstString(s) => Some(json!(s)),
            BlueprintNodeKind::ConstVec3(v) => Some(json!(v)),
            BlueprintNodeKind::GetVariable { name } => self.variables.get(name).cloned(),
            BlueprintNodeKind::IncrementVar { name, .. } => self.variables.get(name).cloned(),
            BlueprintNodeKind::Select => {
                let cond = self.eval_data_input(src.id, "condition", ctx).and_then(|v| v.as_bool()).unwrap_or(false);
                if cond {
                    self.eval_data_input(src.id, "a", ctx)
                } else {
                    self.eval_data_input(src.id, "b", ctx)
                }
            }
            BlueprintNodeKind::ArrayGet { array_var } => {
                let idx = self.eval_data_input(src.id, "index", ctx).and_then(|v| v.as_i64()).unwrap_or(0).max(0) as usize;
                self.variables.get(array_var).and_then(|v| v.as_array()).and_then(|a| a.get(idx)).cloned()
            }
            BlueprintNodeKind::ArrayLength { array_var } => {
                let len = self.variables.get(array_var).and_then(|v| v.as_array()).map(|a| a.len()).unwrap_or(0);
                Some(json!(len as i64))
            }
            BlueprintNodeKind::MathAdd => {
                let a = self.eval_data_input(src.id, "a", ctx).and_then(|v| v.as_f64()).unwrap_or(0.0);
                let b = self.eval_data_input(src.id, "b", ctx).and_then(|v| v.as_f64()).unwrap_or(0.0);
                Some(json!(a + b))
            }
            BlueprintNodeKind::MathSub => {
                let a = self.eval_data_input(src.id, "a", ctx).and_then(|v| v.as_f64()).unwrap_or(0.0);
                let b = self.eval_data_input(src.id, "b", ctx).and_then(|v| v.as_f64()).unwrap_or(0.0);
                Some(json!(a - b))
            }
            BlueprintNodeKind::MathMul => {
                let a = self.eval_data_input(src.id, "a", ctx).and_then(|v| v.as_f64()).unwrap_or(1.0);
                let b = self.eval_data_input(src.id, "b", ctx).and_then(|v| v.as_f64()).unwrap_or(1.0);
                Some(json!(a * b))
            }
            BlueprintNodeKind::MathDiv => {
                let a = self.eval_data_input(src.id, "a", ctx).and_then(|v| v.as_f64()).unwrap_or(0.0);
                let b = self.eval_data_input(src.id, "b", ctx).and_then(|v| v.as_f64()).unwrap_or(1.0);
                Some(json!(if b.abs() > 1e-6 { a / b } else { 0.0 }))
            }
            BlueprintNodeKind::MathMod => {
                let a = self.eval_data_input(src.id, "a", ctx).and_then(|v| v.as_f64()).unwrap_or(0.0);
                let b = self.eval_data_input(src.id, "b", ctx).and_then(|v| v.as_f64()).unwrap_or(1.0);
                Some(json!(if b.abs() > 1e-6 { a % b } else { 0.0 }))
            }
            BlueprintNodeKind::MathAbs => {
                let a = self.eval_data_input(src.id, "a", ctx).and_then(|v| v.as_f64()).unwrap_or(0.0);
                Some(json!(a.abs()))
            }
            BlueprintNodeKind::MathSin => {
                let a = self.eval_data_input(src.id, "a", ctx).and_then(|v| v.as_f64()).unwrap_or(0.0);
                Some(json!(a.sin()))
            }
            BlueprintNodeKind::MathCos => {
                let a = self.eval_data_input(src.id, "a", ctx).and_then(|v| v.as_f64()).unwrap_or(0.0);
                Some(json!(a.cos()))
            }
            BlueprintNodeKind::MathPow => {
                let a = self.eval_data_input(src.id, "a", ctx).and_then(|v| v.as_f64()).unwrap_or(1.0);
                let b = self.eval_data_input(src.id, "b", ctx).and_then(|v| v.as_f64()).unwrap_or(1.0);
                Some(json!(a.powf(b)))
            }
            BlueprintNodeKind::MathMin => {
                let a = self.eval_data_input(src.id, "a", ctx).and_then(|v| v.as_f64()).unwrap_or(0.0);
                let b = self.eval_data_input(src.id, "b", ctx).and_then(|v| v.as_f64()).unwrap_or(0.0);
                Some(json!(a.min(b)))
            }
            BlueprintNodeKind::MathMax => {
                let a = self.eval_data_input(src.id, "a", ctx).and_then(|v| v.as_f64()).unwrap_or(0.0);
                let b = self.eval_data_input(src.id, "b", ctx).and_then(|v| v.as_f64()).unwrap_or(0.0);
                Some(json!(a.max(b)))
            }
            BlueprintNodeKind::MathLerp => {
                let a = self.eval_data_input(src.id, "a", ctx).and_then(|v| v.as_f64()).unwrap_or(0.0);
                let b = self.eval_data_input(src.id, "b", ctx).and_then(|v| v.as_f64()).unwrap_or(1.0);
                let t = self.eval_data_input(src.id, "alpha", ctx).and_then(|v| v.as_f64()).unwrap_or(0.5);
                Some(json!(a + (b - a) * t))
            }
            BlueprintNodeKind::MathClamp { min, max } => {
                let a = self.eval_data_input(src.id, "a", ctx).and_then(|v| v.as_f64()).unwrap_or(0.0);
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
                let pa = w.find_by_name(entity_a).map(|e| e.transform.position).unwrap_or(Vec3::ZERO);
                let pb = w.find_by_name(entity_b).map(|e| e.transform.position).unwrap_or(Vec3::ZERO);
                Some(json!(pa.distance(pb) as f64))
            }
            BlueprintNodeKind::GetActorLocation { entity_name } => {
                let w = ctx.world.read();
                let p = w.find_by_name(entity_name).map(|e| e.transform.position).unwrap_or(Vec3::ZERO);
                Some(json!([p.x, p.y, p.z]))
            }
            BlueprintNodeKind::CompareGreater => {
                let a = self.eval_data_input(src.id, "a", ctx).and_then(|v| v.as_f64()).unwrap_or(0.0);
                let b = self.eval_data_input(src.id, "b", ctx).and_then(|v| v.as_f64()).unwrap_or(0.0);
                Some(json!(a > b))
            }
            BlueprintNodeKind::CompareLess => {
                let a = self.eval_data_input(src.id, "a", ctx).and_then(|v| v.as_f64()).unwrap_or(0.0);
                let b = self.eval_data_input(src.id, "b", ctx).and_then(|v| v.as_f64()).unwrap_or(0.0);
                Some(json!(a < b))
            }
            BlueprintNodeKind::CompareGreaterEq => {
                let a = self.eval_data_input(src.id, "a", ctx).and_then(|v| v.as_f64()).unwrap_or(0.0);
                let b = self.eval_data_input(src.id, "b", ctx).and_then(|v| v.as_f64()).unwrap_or(0.0);
                Some(json!(a >= b))
            }
            BlueprintNodeKind::CompareLessEq => {
                let a = self.eval_data_input(src.id, "a", ctx).and_then(|v| v.as_f64()).unwrap_or(0.0);
                let b = self.eval_data_input(src.id, "b", ctx).and_then(|v| v.as_f64()).unwrap_or(0.0);
                Some(json!(a <= b))
            }
            BlueprintNodeKind::CompareEqual => {
                let a = self.eval_data_input(src.id, "a", ctx).and_then(|v| v.as_f64()).unwrap_or(0.0);
                let b = self.eval_data_input(src.id, "b", ctx).and_then(|v| v.as_f64()).unwrap_or(0.0);
                Some(json!((a - b).abs() < 1e-4))
            }
            BlueprintNodeKind::CompareNotEqual => {
                let a = self.eval_data_input(src.id, "a", ctx).and_then(|v| v.as_f64()).unwrap_or(0.0);
                let b = self.eval_data_input(src.id, "b", ctx).and_then(|v| v.as_f64()).unwrap_or(0.0);
                Some(json!((a - b).abs() >= 1e-4))
            }
            BlueprintNodeKind::LogicAnd => {
                let a = self.eval_data_input(src.id, "a", ctx).and_then(|v| v.as_bool()).unwrap_or(false);
                let b = self.eval_data_input(src.id, "b", ctx).and_then(|v| v.as_bool()).unwrap_or(false);
                Some(json!(a && b))
            }
            BlueprintNodeKind::LogicOr => {
                let a = self.eval_data_input(src.id, "a", ctx).and_then(|v| v.as_bool()).unwrap_or(false);
                let b = self.eval_data_input(src.id, "b", ctx).and_then(|v| v.as_bool()).unwrap_or(false);
                Some(json!(a || b))
            }
            BlueprintNodeKind::LogicXor => {
                let a = self.eval_data_input(src.id, "a", ctx).and_then(|v| v.as_bool()).unwrap_or(false);
                let b = self.eval_data_input(src.id, "b", ctx).and_then(|v| v.as_bool()).unwrap_or(false);
                Some(json!(a ^ b))
            }
            BlueprintNodeKind::LogicNot => {
                let a = self.eval_data_input(src.id, "a", ctx).and_then(|v| v.as_bool()).unwrap_or(false);
                Some(json!(!a))
            }
            BlueprintNodeKind::MakeVec3 => {
                let x = self.eval_data_input(src.id, "x", ctx).and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
                let y = self.eval_data_input(src.id, "y", ctx).and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
                let z = self.eval_data_input(src.id, "z", ctx).and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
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
                let r = self.eval_vec3_input(src.id, "a", ctx) + self.eval_vec3_input(src.id, "b", ctx);
                Some(json!([r.x, r.y, r.z]))
            }
            BlueprintNodeKind::Vec3Sub => {
                let r = self.eval_vec3_input(src.id, "a", ctx) - self.eval_vec3_input(src.id, "b", ctx);
                Some(json!([r.x, r.y, r.z]))
            }
            BlueprintNodeKind::Vec3Scale => {
                let v = self.eval_vec3_input(src.id, "vec", ctx);
                let s = self.eval_data_input(src.id, "scale", ctx).and_then(|v| v.as_f64()).unwrap_or(1.0) as f32;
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
                let t = self.eval_data_input(src.id, "alpha", ctx).and_then(|v| v.as_f64()).unwrap_or(0.5) as f32;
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
            _ => self.eval_rust_pure_node(src.id, &src.kind, from_pin, ctx),
        };
        if single_out_cacheable {
            if let Some(ref val) = computed {
                let memo = unsafe { &mut *self.pure_memo.0.get() };
                memo.insert(from_node, val.clone());
            }
        }
        computed
    }

    pub(crate) fn eval_vec3_input(&self, node_id: NodeId, pin: &str, ctx: &EngineContext) -> Vec3 {
        if let Some(val) = self.eval_data_input(node_id, pin, ctx) {
            if let Some(arr) = val.as_array() {
                let x = arr.first().and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
                let y = arr.get(1).and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
                let z = arr.get(2).and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
                return Vec3::new(x, y, z);
            }
        }
        Vec3::ZERO
    }

    pub(crate) fn eval_string_input(&self, node_id: NodeId, pin: &str, ctx: &EngineContext) -> String {
        match self.eval_data_input(node_id, pin, ctx) {
            Some(Value::String(s)) => s,
            Some(other) => other.to_string(),
            None => String::new(),
        }
    }

    fn eval_exec_node(&mut self, id: NodeId, in_pin: &str, dt: f32, ctx: &EngineContext, steps: &mut usize) {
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
                    self.exec_from_pin(id, if cond { "true_out" } else { "false_out" }, dt, ctx, steps);
                }
            }
            BlueprintNodeKind::Sequence { count } => {
                for i in 0..count.max(3) {
                    self.exec_from_pin(id, &format!("then_{}", i), dt, ctx, steps);
                }
            }
            BlueprintNodeKind::ForLoop { start, end } => {
                for i in start..end {
                    self.variables.insert("_loop_index".into(), json!(i));
                    self.exec_from_pin(id, "loop_body", dt, ctx, steps);
                }
                self.exec_from_pin(id, "completed", dt, ctx, steps);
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
            BlueprintNodeKind::Delay { seconds } => {
                self.active_delays.entry(id).or_insert(seconds.max(0.01));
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
                    self.pure_memo.clear();
                }
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::IncrementVar { name, delta } => {
                let cur = self.variables.get(&name).and_then(|v| v.as_f64()).unwrap_or(0.0);
                self.variables.insert(name, json!(cur + delta));
                self.pure_memo.clear();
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
                self.pure_memo.clear();
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::ArrayClear { array_var } => {
                self.variables.insert(array_var, json!([]));
                self.pure_memo.clear();
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::PrintLog { message } => {
                let dynamic_msg = self.eval_data_input(id, "msg", ctx).map(|v| match v {
                    Value::String(s) => s,
                    other => other.to_string(),
                });
                let text = dynamic_msg.unwrap_or(message);
                ctx.logger.info("Blueprint", format!("[{}] {}", self.name, text));
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::SpawnEntity { name, mesh, material, position } => {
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
            BlueprintNodeKind::SpawnPrefab { prefab_name, position } => {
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
            BlueprintNodeKind::SetEntityPosition { entity_name, position } => {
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
            BlueprintNodeKind::RotateEntityYaw { entity_name, degrees_per_sec } => {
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
            BlueprintNodeKind::LookAtTarget { entity_name, target_name } => {
                let mut world = ctx.world.write();
                let target_pos = world.find_by_name(&target_name).map(|e| e.transform.position);
                if let (Some(id_ent), Some(tpos)) = (world.find_by_name(&entity_name).map(|e| e.id), target_pos) {
                    if let Some(e) = world.get_mut(id_ent) {
                        let d = tpos - e.transform.position;
                        let yaw = d.x.atan2(d.z);
                        e.transform.rotation = glam::Quat::from_rotation_y(yaw);
                    }
                }
                drop(world);
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::ApplyDamage { target_name, amount } => {
                let hp_key = format!("{}_HP", target_name);
                let cur_hp = self.variables.get(&hp_key).and_then(|v| v.as_f64()).unwrap_or(100.0);
                let next_hp = (cur_hp - amount).max(0.0);
                self.variables.insert(hp_key, json!(next_hp));
                ctx.hooks.do_action(
                    "gameplay.damage",
                    &format!("blueprint:{}", self.name),
                    &json!({ "target": target_name, "amount": amount, "remaining_hp": next_hp }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::AddPhysicsImpulse { entity_name, impulse } => {
                ctx.hooks.do_action(
                    "blueprint.physics_impulse",
                    &format!("blueprint:{}", self.name),
                    &json!({ "entity": entity_name, "impulse": impulse }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::PlayAnimation { entity_name, state_name } => {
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
            } => {
                let (origin, fwd, origin_id) = {
                    let w = ctx.world.read();
                    if let Some(e) = w.find_by_name(&origin_entity) {
                        (
                            e.transform.position + glam::Vec3::new(0.0, 1.35, 0.0),
                            e.transform.forward().normalize_or_zero(),
                            Some(e.id),
                        )
                    } else {
                        (glam::Vec3::new(0.0, 1.35, 0.0), -glam::Vec3::Z, None)
                    }
                };
                let max_d = distance.max(0.5);
                let mut best_hit: Option<(String, f32, glam::Vec3)> = None;
                {
                    let w = ctx.world.read();
                    for e in w.entities.values() {
                        if !e.active || Some(e.id) == origin_id || e.parent == origin_id {
                            continue;
                        }
                        if e.class_name == "PlayerStart"
                            || e.tags.iter().any(|t| {
                                t == "Player" || t == "CharacterVisual" || t == "PlayerStart"
                            })
                        {
                            continue;
                        }
                        let is_enemy_root = e.tags.iter().any(|t| t == "Enemy")
                            && e.parent.is_none()
                            && !e.tags.iter().any(|x| x == "CharacterVisual");
                        if e.mesh.is_none() && !is_enemy_root {
                            continue;
                        }
                        let center = if is_enemy_root {
                            e.transform.position + glam::Vec3::new(0.0, 1.0, 0.0)
                        } else {
                            e.transform.position
                        };
                        let to_e = center - origin;
                        let proj = to_e.dot(fwd);
                        if proj > 0.25 && proj < best_hit.as_ref().map(|h| h.1).unwrap_or(max_d) {
                            let perp_sq = (to_e - fwd * proj).length_squared();
                            let rad = if is_enemy_root {
                                0.85
                            } else {
                                e.transform.scale.abs().max_element().max(0.65) * 0.65
                            };
                            if perp_sq <= rad * rad {
                                let resolved_name = e
                                    .parent
                                    .and_then(|pid| w.get(pid).map(|p| p.name.clone()))
                                    .unwrap_or_else(|| e.name.clone());
                                best_hit = Some((resolved_name, proj, origin + fwd * proj));
                            }
                        }
                    }
                }
                if let Some((hit_name, hit_dist, hit_pos)) = best_hit {
                    if !out_hit_actor_var.is_empty() {
                        self.variables.insert(out_hit_actor_var.clone(), Value::String(hit_name.clone()));
                    }
                    if !out_hit_distance_var.is_empty() {
                        self.variables.insert(out_hit_distance_var.clone(), json!(hit_dist));
                    }
                    if log_hit {
                        ctx.logger.info(
                            "Raycast",
                            format!(
                                "[{}] LineTrace from '{}' HIT '{}' at {:.2}m",
                                self.name, origin_entity, hit_name, hit_dist
                            ),
                        );
                    }
                    ctx.hooks.do_action(
                        "blueprint.raycast_hit",
                        &format!("blueprint:{}", self.name),
                        &json!({
                            "origin": origin_entity,
                            "hit_actor": hit_name,
                            "distance": hit_dist,
                            "hit_pos": [hit_pos.x, hit_pos.y, hit_pos.z]
                        }),
                    );
                    self.exec_from_pin(id, "hit", dt, ctx, steps);
                } else {
                    if !out_hit_actor_var.is_empty() {
                        self.variables.insert(out_hit_actor_var.clone(), Value::String("None".into()));
                    }
                    if !out_hit_distance_var.is_empty() {
                        self.variables.insert(out_hit_distance_var.clone(), json!(0.0));
                    }
                    if log_hit {
                        ctx.logger.info(
                            "Raycast",
                            format!("[{}] LineTrace from '{}' -> Miss ({:.1}m)", self.name, origin_entity, max_d),
                        );
                    }
                    self.exec_from_pin(id, "miss", dt, ctx, steps);
                }
            }
            BlueprintNodeKind::MoveNpcTo { entity_name, destination } => {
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
                        if !title.is_empty() && !low.starts_with("open level") && low != "openlevel" {
                            target = title;
                        }
                    }
                }
                ctx.logger.info("Blueprint", format!("[{}] OpenLevel -> '{}'", self.name, target));
                ctx.level_streaming.write().request_open_level(target.clone(), "Default", 0.35);
                ctx.hooks.do_action(
                    "blueprint.open_level",
                    &format!("blueprint:{}", self.name),
                    &json!({ "level": target }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::SaveGameSlot { slot_name } => {
                ctx.persistence.write().record_world_state(&ctx.world.read());
                let path = format!("saves/{}.json", slot_name);
                let _ = ctx.persistence.read().save_to_file(std::path::Path::new(&path));
                ctx.logger.info("Blueprint", format!("Saved game slot '{}'", path));
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::LoadGameSlot { slot_name } => {
                let path = format!("saves/{}.json", slot_name);
                if ctx.persistence.write().load_from_file(std::path::Path::new(&path)).is_ok() {
                    ctx.persistence.read().apply_to_world(&mut ctx.world.write());
                    ctx.logger.info("Blueprint", format!("Loaded game slot '{}'", path));
                }
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::SetEntityMaterial { entity_name, material } => {
                let mut world = ctx.world.write();
                if let Some(id_ent) = world.find_by_name(&entity_name).map(|e| e.id) {
                    if let Some(e) = world.get_mut(id_ent) {
                        e.material = Some(material);
                    }
                }
                drop(world);
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::SetEntityActive { entity_name, active } => {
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
            BlueprintNodeKind::AddMapMarker { marker_id, label, location, category } => {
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
            BlueprintNodeKind::UpdateMissionTracker { quest_id, objective_text, progress, total } => {
                ctx.hooks.do_action(
                    "ui.update_mission_tracker",
                    &format!("blueprint:{}", self.name),
                    &json!({ "quest_id": quest_id, "objective_text": objective_text, "progress": progress, "total": total }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::SetSurfaceMaterial { target_id, material_name } => {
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
            BlueprintNodeKind::NiagaraSpawnAtLocation { system_name, location, scale, tag } => {
                let loc = self
                    .eval_data_input(id, "location", ctx)
                    .and_then(|v| v.as_array().cloned())
                    .filter(|a| a.len() == 3)
                    .map(|a| [
                        a[0].as_f64().unwrap_or(0.0) as f32,
                        a[1].as_f64().unwrap_or(0.0) as f32,
                        a[2].as_f64().unwrap_or(0.0) as f32,
                    ])
                    .unwrap_or(location);
                let sc = self.eval_data_input(id, "scale", ctx).and_then(|v| v.as_f64()).map(|v| v as f32).unwrap_or(scale);
                ctx.hooks.do_action(
                    "niagara.spawn_at_location",
                    &format!("blueprint:{}", self.name),
                    &json!({ "system_name": system_name, "location": loc, "scale": sc, "tag": tag }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::NiagaraSetUserParam { instance_tag, param_name, value } => {
                let v = self.eval_data_input(id, "value", ctx).and_then(|x| x.as_f64()).map(|x| x as f32).unwrap_or(value);
                ctx.hooks.do_action(
                    "niagara.set_user_param",
                    &format!("blueprint:{}", self.name),
                    &json!({ "instance_tag": instance_tag, "param_name": param_name, "value": v }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::NiagaraTriggerSurfaceImpact { surface, location, intensity } => {
                let loc = self
                    .eval_data_input(id, "location", ctx)
                    .and_then(|v| v.as_array().cloned())
                    .filter(|a| a.len() == 3)
                    .map(|a| [
                        a[0].as_f64().unwrap_or(0.0) as f32,
                        a[1].as_f64().unwrap_or(0.0) as f32,
                        a[2].as_f64().unwrap_or(0.0) as f32,
                    ])
                    .unwrap_or(location);
                let inten = self.eval_data_input(id, "intensity", ctx).and_then(|x| x.as_f64()).map(|x| x as f32).unwrap_or(intensity);
                ctx.hooks.do_action(
                    "niagara.surface_impact",
                    &format!("blueprint:{}", self.name),
                    &json!({ "surface": surface, "location": loc, "intensity": inten }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::AbpLinkAnimLayer { layer_name, blend_time } => {
                ctx.hooks.do_action(
                    "abp.link_anim_layer",
                    &format!("blueprint:{}", self.name),
                    &json!({ "layer_name": layer_name, "blend_time": blend_time }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::AbpPlayMontage { montage_name, slot, blend_in, blend_out } => {
                ctx.hooks.do_action(
                    "abp.play_montage",
                    &format!("blueprint:{}", self.name),
                    &json!({ "montage_name": montage_name, "slot": slot, "blend_in": blend_in, "blend_out": blend_out }),
                );
                self.exec_from_pin(id, "exec_out", dt, ctx, steps);
            }
            BlueprintNodeKind::FireHook { hook_name, payload } => {
                ctx.hooks.do_action(&hook_name, &format!("blueprint:{}", self.name), &payload);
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
                ctx.hooks.do_action(
                    &format!("bp.dispatcher.{}", dispatcher_name),
                    &format!("blueprint:{}", self.name),
                    &json!({ "dispatcher": dispatcher_name }),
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
            _ => self.exec_rust_impure_node(id, &kind, dt, ctx, steps),
        }
    }
}
