//! Data-Oriented ECS Extensions, Generational Entity Handles, Typed Dense Component Columns,
//! Change Detection, Deferred Command Buffer & Multi-Frequency Fixed-Timestep Scheduler (`engine_core::ecs`).
//!
//! Covers Mandate §5:
//! - Generational `EntityHandle` preventing ABA / stale entity references in O(1)
//! - Cache-local dense `ComponentColumn<T>` avoiding per-frame `serde_json::Value` round-trips
//! - Per-component `added_tick` & `changed_tick` incremental change detection
//! - Deferred `EcsCommandBuffer` for lock-free structural mutations during iteration
//! - Deterministic `SystemScheduler` supporting stages, priorities, multi-frequency execution,
//!   fixed-timestep physics/gameplay accumulation + interpolation `alpha`, and frame-time budgets.

use crate::command::{DirtyFlags, SceneChangeTracker};
use crate::world::{Entity, EntityId, Transform, World};
use crate::EngineContext;
use parking_lot::Mutex;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::Value;
use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::time::Instant;

// ============================================================================
// 1. GENERATIONAL ENTITY HANDLES (§5)
// ============================================================================

/// Compact 64-bit generational handle (`slot_index` + `generation`) mapped 1:1 with `EntityId`.
/// Detects despawned/recycled entity slots in O(1) without BTreeMap lookups.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct EntityHandle {
    pub index: u32,
    pub generation: u32,
}

#[derive(Debug, Default, Clone)]
pub struct GenerationalEntityAllocator {
    generations: Vec<u32>,
    entity_ids: Vec<Option<EntityId>>,
    free_slots: Vec<u32>,
    by_uuid: HashMap<EntityId, EntityHandle>,
}

impl GenerationalEntityAllocator {
    pub fn allocate_for(&mut self, id: EntityId) -> EntityHandle {
        if let Some(&existing) = self.by_uuid.get(&id) {
            return existing;
        }
        let handle = if let Some(slot) = self.free_slots.pop() {
            let idx = slot as usize;
            let gen = self.generations[idx];
            self.entity_ids[idx] = Some(id);
            EntityHandle {
                index: slot,
                generation: gen,
            }
        } else {
            let slot = self.generations.len() as u32;
            self.generations.push(1);
            self.entity_ids.push(Some(id));
            EntityHandle {
                index: slot,
                generation: 1,
            }
        };
        self.by_uuid.insert(id, handle);
        handle
    }

    pub fn free_uuid(&mut self, id: EntityId) -> bool {
        let Some(handle) = self.by_uuid.remove(&id) else {
            return false;
        };
        let idx = handle.index as usize;
        if idx < self.generations.len() && self.generations[idx] == handle.generation {
            self.generations[idx] = self.generations[idx].wrapping_add(1).max(1);
            self.entity_ids[idx] = None;
            self.free_slots.push(handle.index);
            return true;
        }
        false
    }

    #[inline]
    pub fn is_alive(&self, handle: EntityHandle) -> bool {
        let idx = handle.index as usize;
        idx < self.generations.len()
            && self.generations[idx] == handle.generation
            && self.entity_ids[idx].is_some()
    }

    #[inline]
    pub fn resolve(&self, handle: EntityHandle) -> Option<EntityId> {
        let idx = handle.index as usize;
        if idx < self.generations.len() && self.generations[idx] == handle.generation {
            self.entity_ids[idx]
        } else {
            None
        }
    }

    #[inline]
    pub fn handle_of(&self, id: EntityId) -> Option<EntityHandle> {
        self.by_uuid.get(&id).copied()
    }

    pub fn clear(&mut self) {
        for (_, handle) in self.by_uuid.drain() {
            let index = handle.index as usize;
            self.generations[index] = self.generations[index].wrapping_add(1).max(1);
            self.entity_ids[index] = None;
            self.free_slots.push(handle.index);
        }
    }
}

// ============================================================================
// 2. DENSE TYPED COMPONENT STORAGE WITH CHANGE DETECTION (§5)
// ============================================================================

/// Contiguous cache-friendly SoA/dense column for a typed component `T`.
pub struct ComponentColumn<T: 'static + Send + Sync> {
    dense: Vec<T>,
    entities: Vec<EntityId>,
    added_ticks: Vec<u64>,
    changed_ticks: Vec<u64>,
    sparse: HashMap<EntityId, usize>,
    json_key: Option<&'static str>,
    serializer: Option<fn(&T) -> Option<Value>>,
}

impl<T: 'static + Send + Sync> Default for ComponentColumn<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: 'static + Send + Sync> ComponentColumn<T> {
    pub fn new() -> Self {
        Self {
            dense: Vec::new(),
            entities: Vec::new(),
            added_ticks: Vec::new(),
            changed_ticks: Vec::new(),
            sparse: HashMap::new(),
            json_key: None,
            serializer: None,
        }
    }

    pub fn with_json_sync(mut self, key: &'static str, ser: fn(&T) -> Option<Value>) -> Self {
        self.json_key = Some(key);
        self.serializer = Some(ser);
        self
    }

    pub fn insert(&mut self, entity: EntityId, value: T, tick: u64) {
        if let Some(&idx) = self.sparse.get(&entity) {
            self.dense[idx] = value;
            self.changed_ticks[idx] = tick;
        } else {
            let idx = self.dense.len();
            self.dense.push(value);
            self.entities.push(entity);
            self.added_ticks.push(tick);
            self.changed_ticks.push(tick);
            self.sparse.insert(entity, idx);
        }
    }

    pub fn remove(&mut self, entity: EntityId) -> Option<T> {
        let idx = self.sparse.remove(&entity)?;
        let last = self.dense.len() - 1;
        let removed = self.dense.swap_remove(idx);
        self.entities.swap_remove(idx);
        self.added_ticks.swap_remove(idx);
        self.changed_ticks.swap_remove(idx);
        if idx < self.entities.len() {
            let moved_entity = self.entities[idx];
            self.sparse.insert(moved_entity, idx);
            let _ = last;
        }
        Some(removed)
    }

    #[inline]
    pub fn get(&self, entity: EntityId) -> Option<&T> {
        self.sparse.get(&entity).map(|&idx| &self.dense[idx])
    }

    #[inline]
    pub fn get_mut(&mut self, entity: EntityId, tick: u64) -> Option<&mut T> {
        let &idx = self.sparse.get(&entity)?;
        self.changed_ticks[idx] = tick;
        Some(&mut self.dense[idx])
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.dense.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.dense.is_empty()
    }

    #[inline]
    pub fn as_slice(&self) -> &[T] {
        &self.dense
    }

    /// Contiguous slice iteration `(EntityId, &T)` with optimal CPU cache locality.
    pub fn iter(&self) -> impl Iterator<Item = (EntityId, &T)> {
        self.entities.iter().copied().zip(self.dense.iter())
    }

    /// Mutable contiguous slice iteration bumping `changed_tick` on all visited entries.
    pub fn iter_mut(&mut self, tick: u64) -> impl Iterator<Item = (EntityId, &mut T)> {
        for ct in &mut self.changed_ticks {
            *ct = tick;
        }
        self.entities.iter().copied().zip(self.dense.iter_mut())
    }

    /// Change-detection query: yields ONLY components added or mutated strictly after `since_tick`.
    pub fn iter_changed_since(&self, since_tick: u64) -> impl Iterator<Item = (EntityId, &T, u64)> {
        self.entities
            .iter()
            .copied()
            .zip(self.dense.iter())
            .zip(self.changed_ticks.iter().copied())
            .filter_map(move |((id, val), ct)| (ct > since_tick).then_some((id, val, ct)))
    }
}

pub trait ErasedComponentColumn: Send + Sync {
    fn as_any(&self) -> &dyn Any;
    fn as_any_mut(&mut self) -> &mut dyn Any;
    fn remove_entity(&mut self, entity: EntityId);
    fn len(&self) -> usize;
    fn sync_to_json_bag(&self, entities: &mut std::collections::BTreeMap<EntityId, Entity>);
}

impl<T: 'static + Send + Sync> ErasedComponentColumn for ComponentColumn<T> {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    fn remove_entity(&mut self, entity: EntityId) {
        let _ = self.remove(entity);
    }

    fn len(&self) -> usize {
        ComponentColumn::len(self)
    }

    fn sync_to_json_bag(&self, entities: &mut std::collections::BTreeMap<EntityId, Entity>) {
        let (Some(key), Some(ser)) = (self.json_key, self.serializer) else {
            return;
        };
        for (&eid, val) in self.entities.iter().zip(self.dense.iter()) {
            if let (Some(ent), Some(json_val)) = (entities.get_mut(&eid), ser(val)) {
                ent.components.insert(key.to_string(), json_val);
            }
        }
    }
}

/// Type-erased dense component table attached to `World`.
#[derive(Default)]
pub struct TypedComponentRegistry {
    columns: HashMap<TypeId, Box<dyn ErasedComponentColumn>>,
    tick: u64,
}

impl std::fmt::Debug for TypedComponentRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TypedComponentRegistry")
            .field("column_count", &self.columns.len())
            .field("tick", &self.tick)
            .finish()
    }
}

impl TypedComponentRegistry {
    #[inline]
    pub fn current_tick(&self) -> u64 {
        self.tick
    }

    #[inline]
    pub fn advance_tick(&mut self) -> u64 {
        self.tick = self.tick.wrapping_add(1);
        self.tick
    }

    pub fn ensure_column<T: 'static + Send + Sync>(&mut self) -> &mut ComponentColumn<T> {
        let tid = TypeId::of::<T>();
        self.columns
            .entry(tid)
            .or_insert_with(|| Box::new(ComponentColumn::<T>::new()))
            .as_any_mut()
            .downcast_mut::<ComponentColumn<T>>()
            .expect("TypeId mismatch in TypedComponentRegistry")
    }

    /// Registers a dense column that automatically flushes back to `Entity.components[json_key]` on scene save.
    pub fn register_serializable_column<T>(&mut self, json_key: &'static str)
    where
        T: 'static + Send + Sync + Serialize,
    {
        let tid = TypeId::of::<T>();
        self.columns.entry(tid).or_insert_with(|| {
            Box::new(
                ComponentColumn::<T>::new()
                    .with_json_sync(json_key, |v| serde_json::to_value(v).ok()),
            )
        });
    }

    /// Hydrates a typed component from `Entity.components[json_key]` once on first access, then serves it in O(1) native memory.
    pub fn get_or_hydrate_mut<T>(
        &mut self,
        entity: EntityId,
        json_bag: &std::collections::BTreeMap<String, Value>,
        json_key: &'static str,
    ) -> Option<&mut T>
    where
        T: 'static + Send + Sync + Serialize + DeserializeOwned,
    {
        self.register_serializable_column::<T>(json_key);
        let tick = self.advance_tick();
        let col = self.ensure_column::<T>();
        if col.get(entity).is_none() {
            let val = json_bag.get(json_key)?;
            let parsed = serde_json::from_value::<T>(val.clone()).ok()?;
            col.insert(entity, parsed, tick);
        }
        col.get_mut(entity, tick)
    }

    pub fn insert<T: 'static + Send + Sync>(&mut self, entity: EntityId, component: T) {
        let tick = self.advance_tick();
        self.ensure_column::<T>().insert(entity, component, tick);
    }

    pub fn get<T: 'static + Send + Sync>(&self, entity: EntityId) -> Option<&T> {
        self.column::<T>()?.get(entity)
    }

    pub fn get_mut<T: 'static + Send + Sync>(&mut self, entity: EntityId) -> Option<&mut T> {
        let tick = self.advance_tick();
        self.column_mut::<T>()?.get_mut(entity, tick)
    }

    pub fn remove<T: 'static + Send + Sync>(&mut self, entity: EntityId) -> Option<T> {
        self.column_mut::<T>()?.remove(entity)
    }

    pub fn column<T: 'static + Send + Sync>(&self) -> Option<&ComponentColumn<T>> {
        self.columns
            .get(&TypeId::of::<T>())?
            .as_any()
            .downcast_ref::<ComponentColumn<T>>()
    }

    pub fn column_mut<T: 'static + Send + Sync>(&mut self) -> Option<&mut ComponentColumn<T>> {
        self.columns
            .get_mut(&TypeId::of::<T>())?
            .as_any_mut()
            .downcast_mut::<ComponentColumn<T>>()
    }

    pub fn remove_all_for_entity(&mut self, entity: EntityId) {
        for col in self.columns.values_mut() {
            col.remove_entity(entity);
        }
    }

    pub fn sync_all_to_json_bags(
        &self,
        entities: &mut std::collections::BTreeMap<EntityId, Entity>,
    ) {
        for col in self.columns.values() {
            col.sync_to_json_bag(entities);
        }
    }
}

// ============================================================================
// 3. DEFERRED ECS COMMAND BUFFER (§5)
// ============================================================================

pub enum DeferredWorldOp {
    Spawn(Entity),
    Despawn(EntityId),
    SetTransform(EntityId, Transform),
    SetActive(EntityId, bool),
    AddTag(EntityId, String),
    RemoveTag(EntityId, String),
    InsertJsonComponent(EntityId, String, Value),
    Custom(Box<dyn FnOnce(&mut World, &mut SceneChangeTracker) + Send + Sync>),
}

/// Thread-safe deferred structural mutation buffer so systems can queue spawns, despawns,
/// and component edits while iterating without lock re-entrancy or iterator invalidation.
#[derive(Default)]
pub struct EcsCommandBuffer {
    ops: Mutex<Vec<DeferredWorldOp>>,
}

impl EcsCommandBuffer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn spawn(&self, entity: Entity) -> EntityId {
        let id = entity.id;
        self.ops.lock().push(DeferredWorldOp::Spawn(entity));
        id
    }

    pub fn despawn(&self, id: EntityId) {
        self.ops.lock().push(DeferredWorldOp::Despawn(id));
    }

    pub fn set_transform(&self, id: EntityId, transform: Transform) {
        self.ops
            .lock()
            .push(DeferredWorldOp::SetTransform(id, transform));
    }

    pub fn set_active(&self, id: EntityId, active: bool) {
        self.ops.lock().push(DeferredWorldOp::SetActive(id, active));
    }

    pub fn add_tag(&self, id: EntityId, tag: impl Into<String>) {
        self.ops
            .lock()
            .push(DeferredWorldOp::AddTag(id, tag.into()));
    }

    pub fn remove_tag(&self, id: EntityId, tag: impl Into<String>) {
        self.ops
            .lock()
            .push(DeferredWorldOp::RemoveTag(id, tag.into()));
    }

    pub fn set_component_json(&self, id: EntityId, key: impl Into<String>, value: Value) {
        self.ops
            .lock()
            .push(DeferredWorldOp::InsertJsonComponent(id, key.into(), value));
    }

    pub fn push_custom<F>(&self, f: F)
    where
        F: FnOnce(&mut World, &mut SceneChangeTracker) + Send + Sync + 'static,
    {
        self.ops.lock().push(DeferredWorldOp::Custom(Box::new(f)));
    }

    pub fn pending_len(&self) -> usize {
        self.ops.lock().len()
    }

    /// Deterministically flushes all queued commands onto `world` and marks selective `DirtyFlags`.
    pub fn flush(&self, world: &mut World, tracker: &mut SceneChangeTracker) -> usize {
        let batch: Vec<DeferredWorldOp> = std::mem::take(&mut *self.ops.lock());
        let count = batch.len();
        for op in batch {
            match op {
                DeferredWorldOp::Spawn(entity) => {
                    let id = world.spawn(entity);
                    tracker.mark(id, DirtyFlags::GEOMETRY_ALL);
                }
                DeferredWorldOp::Despawn(id) => {
                    if world.despawn(id).is_some() {
                        tracker.mark(id, DirtyFlags::GEOMETRY_ALL);
                    }
                }
                DeferredWorldOp::SetTransform(id, t) => {
                    if world.set_transform(id, t) {
                        tracker.mark(id, DirtyFlags::TRANSFORM_ALL);
                    }
                }
                DeferredWorldOp::SetActive(id, active) => {
                    if let Some(e) = world.get_mut(id) {
                        e.active = active;
                        tracker.mark(id, DirtyFlags::VISUAL_MESH.union(DirtyFlags::COLLISION));
                    }
                }
                DeferredWorldOp::AddTag(id, tag) => {
                    if world.add_tag(id, tag) {
                        tracker.mark(id, DirtyFlags::EDITOR_PREVIEW);
                    }
                }
                DeferredWorldOp::RemoveTag(id, tag) => {
                    if world.remove_tag(id, &tag) {
                        tracker.mark(id, DirtyFlags::EDITOR_PREVIEW);
                    }
                }
                DeferredWorldOp::InsertJsonComponent(id, key, val) => {
                    if let Some(e) = world.get_mut(id) {
                        e.components.insert(key, val);
                        tracker.mark(id, DirtyFlags::EDITOR_PREVIEW);
                    }
                }
                DeferredWorldOp::Custom(cb) => cb(world, tracker),
            }
        }
        count
    }
}

// ============================================================================
// 4. DETERMINISTIC MULTI-FREQUENCY & FIXED-TIMESTEP SYSTEM SCHEDULER (§5)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ScheduleStage {
    PreUpdate = 0,
    FixedUpdate = 1,
    Update = 2,
    PostUpdate = 3,
    RenderPrep = 4,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum SystemFrequency {
    EveryFrame,
    FixedStep,
    EveryNFrames(u32),
    IntervalSeconds(f32),
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SystemExecutionStats {
    pub name: String,
    pub stage: Option<ScheduleStage>,
    pub priority: i32,
    pub budget_ms: Option<f32>,
    pub last_duration_ms: f32,
    pub max_duration_ms: f32,
    pub total_runs: u64,
    pub budget_violations: u64,
}

pub struct SystemStepContext<'a> {
    pub ctx: &'a EngineContext,
    pub commands: &'a EcsCommandBuffer,
    pub dt: f32,
    pub fixed_dt: f32,
    pub interpolation_alpha: f32,
    pub frame_number: u64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SchedulerFrameReport {
    pub fixed_substeps: u32,
    pub systems_run: usize,
}

struct RegisteredSystem {
    name: String,
    stage: ScheduleStage,
    priority: i32,
    frequency: SystemFrequency,
    budget_ms: Option<f32>,
    enabled: bool,
    interval_accum: f32,
    stats: SystemExecutionStats,
    callback: Box<dyn FnMut(&SystemStepContext<'_>) + Send + Sync>,
}

/// Deterministic Stage, Priority, Fixed-Timestep & Budgeted ECS System Scheduler.
pub struct SystemScheduler {
    pub fixed_dt: f32,
    pub max_fixed_substeps: u32,
    fixed_accumulator: f32,
    interpolation_alpha: f32,
    frame_number: u64,
    commands: EcsCommandBuffer,
    systems: Vec<RegisteredSystem>,
}

impl Default for SystemScheduler {
    fn default() -> Self {
        Self::new(1.0 / 60.0)
    }
}

impl SystemScheduler {
    pub fn new(fixed_dt: f32) -> Self {
        Self {
            fixed_dt: fixed_dt.clamp(1.0 / 240.0, 0.25),
            max_fixed_substeps: 8,
            fixed_accumulator: 0.0,
            interpolation_alpha: 0.0,
            frame_number: 0,
            commands: EcsCommandBuffer::new(),
            systems: Vec::new(),
        }
    }

    pub fn add_system<F>(
        &mut self,
        name: impl Into<String>,
        stage: ScheduleStage,
        priority: i32,
        frequency: SystemFrequency,
        budget_ms: Option<f32>,
        callback: F,
    ) where
        F: FnMut(&SystemStepContext<'_>) + Send + Sync + 'static,
    {
        let name = name.into();
        self.systems.push(RegisteredSystem {
            stats: SystemExecutionStats {
                name: name.clone(),
                stage: Some(stage),
                priority,
                budget_ms,
                ..Default::default()
            },
            name,
            stage,
            priority,
            frequency,
            budget_ms,
            enabled: true,
            interval_accum: 0.0,
            callback: Box::new(callback),
        });
        self.systems.sort_by(|a, b| {
            a.stage
                .cmp(&b.stage)
                .then_with(|| a.priority.cmp(&b.priority))
                .then_with(|| a.name.cmp(&b.name))
        });
    }

    pub fn set_system_enabled(&mut self, name: &str, enabled: bool) -> bool {
        if let Some(sys) = self.systems.iter_mut().find(|s| s.name == name) {
            sys.enabled = enabled;
            return true;
        }
        false
    }

    #[inline]
    pub fn interpolation_alpha(&self) -> f32 {
        self.interpolation_alpha
    }

    #[inline]
    pub fn command_buffer(&self) -> &EcsCommandBuffer {
        &self.commands
    }

    pub fn stats(&self) -> Vec<SystemExecutionStats> {
        self.systems.iter().map(|s| s.stats.clone()).collect()
    }

    /// Executes a complete frame across all stages (`PreUpdate` -> deterministic `FixedUpdate` substeps
    /// -> `Update` -> `PostUpdate` -> `RenderPrep`), flushing the `EcsCommandBuffer` between stages.
    pub fn tick_frame(&mut self, ctx: &EngineContext, raw_dt: f32) {
        self.tick_frame_with_report(ctx, raw_dt);
    }

    pub fn tick_frame_with_report(
        &mut self,
        ctx: &EngineContext,
        raw_dt: f32,
    ) -> SchedulerFrameReport {
        let dt = raw_dt.clamp(0.0, 0.25);
        self.frame_number = self.frame_number.wrapping_add(1);
        self.fixed_accumulator += dt;

        let mut substeps = 0u32;
        while self.fixed_accumulator >= self.fixed_dt && substeps < self.max_fixed_substeps {
            self.fixed_accumulator -= self.fixed_dt;
            substeps += 1;
        }
        if self.fixed_accumulator >= self.fixed_dt {
            // Clamp spiral-of-death remainder
            self.fixed_accumulator = 0.0;
        }
        self.interpolation_alpha = (self.fixed_accumulator / self.fixed_dt).clamp(0.0, 1.0);

        let mut systems_run = 0;
        for stage in [
            ScheduleStage::PreUpdate,
            ScheduleStage::FixedUpdate,
            ScheduleStage::Update,
            ScheduleStage::PostUpdate,
            ScheduleStage::RenderPrep,
        ] {
            if stage == ScheduleStage::FixedUpdate {
                for _ in 0..substeps {
                    systems_run += self.run_stage(ctx, stage, self.fixed_dt);
                    self.flush_commands(ctx);
                }
            } else {
                systems_run += self.run_stage(ctx, stage, dt);
                self.flush_commands(ctx);
            }
        }
        SchedulerFrameReport {
            fixed_substeps: substeps,
            systems_run,
        }
    }

    fn run_stage(&mut self, ctx: &EngineContext, stage: ScheduleStage, step_dt: f32) -> usize {
        let frame_number = self.frame_number;
        let fixed_dt = self.fixed_dt;
        let alpha = self.interpolation_alpha;
        let commands_ref = &self.commands;

        let first = self.systems.partition_point(|sys| sys.stage < stage);
        let mut systems_run = 0;
        for sys in self.systems[first..]
            .iter_mut()
            .take_while(|sys| sys.stage == stage)
        {
            if !sys.enabled {
                continue;
            }
            let should_run = match sys.frequency {
                SystemFrequency::EveryFrame | SystemFrequency::FixedStep => true,
                SystemFrequency::EveryNFrames(n) => {
                    let period = n.max(1) as u64;
                    frame_number % period == 0
                }
                SystemFrequency::IntervalSeconds(interval) => {
                    sys.interval_accum += step_dt;
                    if sys.interval_accum >= interval.max(0.001) {
                        sys.interval_accum %= interval.max(0.001);
                        true
                    } else {
                        false
                    }
                }
            };
            if !should_run {
                continue;
            }

            let step_ctx = SystemStepContext {
                ctx,
                commands: commands_ref,
                dt: step_dt,
                fixed_dt,
                interpolation_alpha: alpha,
                frame_number,
            };
            let t0 = Instant::now();
            (sys.callback)(&step_ctx);
            systems_run += 1;
            let elapsed_ms = t0.elapsed().as_secs_f64() as f32 * 1000.0;
            ctx.profiler
                .record_scope(&sys.name, "ECS", elapsed_ms as f64);

            sys.stats.last_duration_ms = elapsed_ms;
            sys.stats.max_duration_ms = sys.stats.max_duration_ms.max(elapsed_ms);
            sys.stats.total_runs += 1;
            if let Some(budget) = sys.budget_ms {
                if elapsed_ms > budget {
                    sys.stats.budget_violations += 1;
                }
            }
        }
        systems_run
    }

    fn flush_commands(&self, ctx: &EngineContext) {
        if self.commands.pending_len() == 0 {
            return;
        }
        let mut world = ctx.world.write();
        let mut changes = ctx.changes.write();
        self.commands.flush(&mut world, &mut changes);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    struct Velocity(pub [f32; 3]);

    #[test]
    fn generational_handles_detect_stale_entities() {
        let mut alloc = GenerationalEntityAllocator::default();
        let id_a = EntityId::new_v4();
        let h_a = alloc.allocate_for(id_a);
        assert!(alloc.is_alive(h_a));
        assert_eq!(alloc.resolve(h_a), Some(id_a));

        assert!(alloc.free_uuid(id_a));
        assert!(!alloc.is_alive(h_a));
        assert_eq!(alloc.resolve(h_a), None);

        // Recycled slot gets incremented generation
        let id_b = EntityId::new_v4();
        let h_b = alloc.allocate_for(id_b);
        assert_eq!(h_b.index, h_a.index);
        assert_ne!(h_b.generation, h_a.generation);
        assert!(!alloc.is_alive(h_a));
        assert!(alloc.is_alive(h_b));
    }

    #[test]
    fn typed_component_column_change_detection_and_json_sync() {
        let mut world = World::new("EcsTest");
        let e1 = world.spawn(Entity::new("Mover1"));
        let e2 = world.spawn(Entity::new("Mover2"));

        world
            .typed_components
            .register_serializable_column::<Velocity>("Velocity");
        world.typed_components.insert(e1, Velocity([1.0, 0.0, 0.0]));
        let tick_after_e1 = world.typed_components.current_tick();
        world.typed_components.insert(e2, Velocity([0.0, 2.0, 0.0]));

        let col = world.typed_components.column::<Velocity>().unwrap();
        let changed: Vec<EntityId> = col
            .iter_changed_since(tick_after_e1)
            .map(|(id, _, _)| id)
            .collect();
        assert_eq!(changed, vec![e2]);

        world.sync_typed_components_to_json();
        assert!(world.get(e1).unwrap().components.contains_key("Velocity"));
        assert!(world.get(e2).unwrap().components.contains_key("Velocity"));
    }

    #[test]
    fn scheduler_fixed_timestep_frequencies_and_deferred_command_buffer() {
        let ctx = EngineContext::new();
        let mut sched = SystemScheduler::new(0.02); // 50 Hz fixed step
        let fixed_runs = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
        let fixed_runs_cl = std::sync::Arc::clone(&fixed_runs);

        sched.add_system(
            "spawn_on_pre",
            ScheduleStage::PreUpdate,
            0,
            SystemFrequency::EveryNFrames(2),
            Some(2.0),
            |sctx| {
                sctx.commands
                    .spawn(Entity::new(format!("Spawned_F{}", sctx.frame_number)));
            },
        );
        sched.add_system(
            "physics_fixed",
            ScheduleStage::FixedUpdate,
            10,
            SystemFrequency::FixedStep,
            Some(4.0),
            move |_sctx| {
                fixed_runs_cl.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            },
        );

        // Tick 2 frames of 0.03s each (total 0.06s -> 3 fixed steps of 0.02s, 1 spawn on frame 2)
        sched.tick_frame(&ctx, 0.03);
        sched.tick_frame(&ctx, 0.03);

        assert_eq!(fixed_runs.load(std::sync::atomic::Ordering::Relaxed), 3);
        assert_eq!(ctx.world.read().entities.len(), 1);
    }
}
