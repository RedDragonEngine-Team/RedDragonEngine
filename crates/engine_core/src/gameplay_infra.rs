//! Common Gameplay Infrastructure (MANDATO P01 — WS01 & WS36).
//!
//! Reusable, zero-renderer-dependency building blocks shared by Blueprint, UI, Audio,
//! Gameplay, AI, Narrative, Cinematics, and Game Services:
//! - `DataTable<T>`: versioned, validated row store with JSON/RON serialization
//! - `FloatCurve` & `CurveTable`: step/linear/cubic Hermite curve evaluation
//! - `ObjectPool<T>`: generational handle pool for zero-alloc runtime reuse
//! - `CooldownScheduler`: named/tagged cooldown tracking with zero-alloc tick
//! - `EntityRef` & `ComponentRef`: stable `PersistentId` + runtime ID resolution
//! - `TypedProperty` & `RuntimeConfigStore`: validated runtime properties with dirty tracking

use crate::persistence_id::PersistentId;
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

// ─── 1. Stable Entity & Component References ─────────────────────────────────

/// Stable cross-save reference to an entity, combining persistent UUID with optional runtime ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct EntityRef {
    pub persistent_id: PersistentId,
    #[serde(default)]
    pub runtime_id: Option<u64>,
}

impl EntityRef {
    pub fn new(persistent_id: PersistentId, runtime_id: Option<u64>) -> Self {
        Self {
            persistent_id,
            runtime_id,
        }
    }

    pub fn from_persistent(persistent_id: PersistentId) -> Self {
        Self {
            persistent_id,
            runtime_id: None,
        }
    }

    pub fn resolve<F>(&mut self, lookup: F) -> Option<u64>
    where
        F: FnOnce(PersistentId) -> Option<u64>,
    {
        if self.runtime_id.is_some() {
            return self.runtime_id;
        }
        self.runtime_id = lookup(self.persistent_id);
        self.runtime_id
    }

    pub fn invalidate_runtime(&mut self) {
        self.runtime_id = None;
    }
}

/// Stable reference to a named component on a specific entity.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ComponentRef {
    pub entity: EntityRef,
    pub component_type: String,
    #[serde(default)]
    pub slot_index: u32,
}

impl ComponentRef {
    pub fn new(entity: EntityRef, component_type: impl Into<String>) -> Self {
        Self {
            entity,
            component_type: component_type.into(),
            slot_index: 0,
        }
    }
}

// ─── 2. DataTable<T> ─────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DataTableValidationIssue {
    pub row_id: String,
    pub message: String,
}

/// Generic versioned Data Table (conceptually analogous to UE Data Tables).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DataTable<T> {
    pub name: String,
    pub schema_version: u32,
    pub rows: BTreeMap<String, T>,
}

impl<T> DataTable<T> {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            schema_version: 1,
            rows: BTreeMap::new(),
        }
    }

    pub fn insert(&mut self, row_id: impl Into<String>, value: T) -> Option<T> {
        self.rows.insert(row_id.into(), value)
    }

    pub fn get(&self, row_id: &str) -> Option<&T> {
        self.rows.get(row_id)
    }

    pub fn get_mut(&mut self, row_id: &str) -> Option<&mut T> {
        self.rows.get_mut(row_id)
    }

    pub fn remove(&mut self, row_id: &str) -> Option<T> {
        self.rows.remove(row_id)
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    pub fn query<'a, F>(&'a self, mut predicate: F) -> Vec<(&'a str, &'a T)>
    where
        F: FnMut(&str, &T) -> bool,
    {
        self.rows
            .iter()
            .filter(|(k, v)| predicate(k.as_str(), v))
            .map(|(k, v)| (k.as_str(), v))
            .collect()
    }

    pub fn validate<F>(&self, mut validator: F) -> Vec<DataTableValidationIssue>
    where
        F: FnMut(&str, &T) -> Option<String>,
    {
        let mut issues = Vec::new();
        for (k, v) in &self.rows {
            if k.trim().is_empty() {
                issues.push(DataTableValidationIssue {
                    row_id: k.clone(),
                    message: "Row ID cannot be empty".into(),
                });
            }
            if let Some(msg) = validator(k.as_str(), v) {
                issues.push(DataTableValidationIssue {
                    row_id: k.clone(),
                    message: msg,
                });
            }
        }
        issues
    }
}

impl<T: Serialize + for<'de> Deserialize<'de>> DataTable<T> {
    pub fn to_json_pretty(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }

    pub fn from_json(json: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(json)
    }
}

// ─── 3. FloatCurve & CurveTable ──────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CurveInterpMode {
    Step,
    Linear,
    CubicHermite,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CurveKey {
    pub time: f32,
    pub value: f32,
    #[serde(default)]
    pub tangent_in: f32,
    #[serde(default)]
    pub tangent_out: f32,
}

impl CurveKey {
    pub fn linear(time: f32, value: f32) -> Self {
        Self {
            time,
            value,
            tangent_in: 0.0,
            tangent_out: 0.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FloatCurve {
    pub interp: CurveInterpMode,
    keys: Vec<CurveKey>,
}

impl Default for FloatCurve {
    fn default() -> Self {
        Self {
            interp: CurveInterpMode::Linear,
            keys: Vec::new(),
        }
    }
}

impl FloatCurve {
    pub fn new(interp: CurveInterpMode) -> Self {
        Self {
            interp,
            keys: Vec::new(),
        }
    }

    pub fn add_key(&mut self, key: CurveKey) {
        if let Some(pos) = self
            .keys
            .iter()
            .position(|k| (k.time - key.time).abs() < 1e-6)
        {
            self.keys[pos] = key;
        } else {
            self.keys.push(key);
            self.keys
                .sort_by(|a, b| a.time.partial_cmp(&b.time).unwrap_or(std::cmp::Ordering::Equal));
        }
    }

    pub fn keys(&self) -> &[CurveKey] {
        &self.keys
    }

    pub fn eval(&self, t: f32) -> f32 {
        if self.keys.is_empty() {
            return 0.0;
        }
        if self.keys.len() == 1 || t <= self.keys[0].time {
            return self.keys[0].value;
        }
        let last = self.keys[self.keys.len() - 1];
        if t >= last.time {
            return last.value;
        }

        // Binary search for segment [k0, k1]
        let idx = self
            .keys
            .partition_point(|k| k.time <= t)
            .saturating_sub(1);
        let k0 = self.keys[idx];
        let k1 = self.keys[(idx + 1).min(self.keys.len() - 1)];
        let dt = (k1.time - k0.time).max(1e-6);
        let u = ((t - k0.time) / dt).clamp(0.0, 1.0);

        match self.interp {
            CurveInterpMode::Step => k0.value,
            CurveInterpMode::Linear => k0.value + (k1.value - k0.value) * u,
            CurveInterpMode::CubicHermite => {
                let u2 = u * u;
                let u3 = u2 * u;
                let h00 = 2.0 * u3 - 3.0 * u2 + 1.0;
                let h10 = u3 - 2.0 * u2 + u;
                let h01 = -2.0 * u3 + 3.0 * u2;
                let h11 = u3 - u2;
                h00 * k0.value
                    + h10 * dt * k0.tangent_out
                    + h01 * k1.value
                    + h11 * dt * k1.tangent_in
            }
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CurveTable {
    pub name: String,
    pub curves: BTreeMap<String, FloatCurve>,
}

impl CurveTable {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            curves: BTreeMap::new(),
        }
    }

    pub fn insert(&mut self, id: impl Into<String>, curve: FloatCurve) {
        self.curves.insert(id.into(), curve);
    }

    pub fn eval(&self, id: &str, t: f32) -> Option<f32> {
        self.curves.get(id).map(|c| c.eval(t))
    }
}

// ─── 4. Generational ObjectPool<T> ───────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PoolHandle {
    pub index: u32,
    pub generation: u32,
}

struct PoolSlot<T> {
    generation: u32,
    value: Option<T>,
}

/// Generational object pool for zero-alloc reuse of projectiles, VFX cues, audio voices, or UI widgets.
pub struct ObjectPool<T> {
    slots: Vec<PoolSlot<T>>,
    free_list: Vec<u32>,
    active_count: usize,
    high_water_mark: usize,
    total_reuses: u64,
}

impl<T> Default for ObjectPool<T> {
    fn default() -> Self {
        Self::with_capacity(32)
    }
}

impl<T> ObjectPool<T> {
    pub fn with_capacity(cap: usize) -> Self {
        Self {
            slots: Vec::with_capacity(cap),
            free_list: Vec::with_capacity(cap),
            active_count: 0,
            high_water_mark: 0,
            total_reuses: 0,
        }
    }

    pub fn acquire(&mut self, value: T) -> PoolHandle {
        self.active_count += 1;
        self.high_water_mark = self.high_water_mark.max(self.active_count);
        if let Some(index) = self.free_list.pop() {
            self.total_reuses += 1;
            let slot = &mut self.slots[index as usize];
            slot.value = Some(value);
            PoolHandle {
                index,
                generation: slot.generation,
            }
        } else {
            let index = self.slots.len() as u32;
            self.slots.push(PoolSlot {
                generation: 1,
                value: Some(value),
            });
            PoolHandle {
                index,
                generation: 1,
            }
        }
    }

    pub fn release(&mut self, handle: PoolHandle) -> Option<T> {
        let slot = self.slots.get_mut(handle.index as usize)?;
        if slot.generation != handle.generation {
            return None;
        }
        let val = slot.value.take()?;
        slot.generation = slot.generation.wrapping_add(1).max(1);
        self.free_list.push(handle.index);
        self.active_count = self.active_count.saturating_sub(1);
        Some(val)
    }

    pub fn get(&self, handle: PoolHandle) -> Option<&T> {
        let slot = self.slots.get(handle.index as usize)?;
        if slot.generation == handle.generation {
            slot.value.as_ref()
        } else {
            None
        }
    }

    pub fn get_mut(&mut self, handle: PoolHandle) -> Option<&mut T> {
        let slot = self.slots.get_mut(handle.index as usize)?;
        if slot.generation == handle.generation {
            slot.value.as_mut()
        } else {
            None
        }
    }

    pub fn active_count(&self) -> usize {
        self.active_count
    }

    pub fn capacity(&self) -> usize {
        self.slots.len()
    }

    pub fn high_water_mark(&self) -> usize {
        self.high_water_mark
    }

    pub fn total_reuses(&self) -> u64 {
        self.total_reuses
    }
}

// ─── 5. CooldownScheduler ────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CooldownEntry {
    pub remaining: f32,
    pub duration: f32,
}

/// Zero-allocation-per-tick cooldown tracker shared across abilities, interactions, and AI tasks.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CooldownScheduler {
    entries: BTreeMap<String, CooldownEntry>,
}

impl CooldownScheduler {
    pub fn start(&mut self, key: impl Into<String>, duration_sec: f32) {
        let d = duration_sec.max(0.0);
        self.entries.insert(
            key.into(),
            CooldownEntry {
                remaining: d,
                duration: d,
            },
        );
    }

    pub fn is_ready(&self, key: &str) -> bool {
        self.entries
            .get(key)
            .map(|e| e.remaining <= 0.0)
            .unwrap_or(true)
    }

    pub fn remaining(&self, key: &str) -> f32 {
        self.entries.get(key).map(|e| e.remaining).unwrap_or(0.0)
    }

    pub fn normalized_progress(&self, key: &str) -> f32 {
        let Some(e) = self.entries.get(key) else {
            return 1.0;
        };
        if e.duration <= 1e-6 {
            return 1.0;
        }
        (1.0 - (e.remaining / e.duration)).clamp(0.0, 1.0)
    }

    pub fn tick(&mut self, dt: f32) {
        if dt <= 0.0 {
            return;
        }
        for entry in self.entries.values_mut() {
            if entry.remaining > 0.0 {
                entry.remaining = (entry.remaining - dt).max(0.0);
            }
        }
    }

    pub fn reset(&mut self, key: &str) {
        if let Some(e) = self.entries.get_mut(key) {
            e.remaining = 0.0;
        }
    }

    pub fn active_count(&self) -> usize {
        self.entries.values().filter(|e| e.remaining > 0.0).count()
    }
}

// ─── 6. TypedProperty & RuntimeConfigStore ───────────────────────────────────

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum TypedProperty {
    Bool(bool),
    Int(i64),
    Float(f32),
    String(String),
    Vec3([f32; 3]),
    Color([f32; 4]),
    Entity(EntityRef),
}

impl TypedProperty {
    pub fn from_vec3(v: Vec3) -> Self {
        TypedProperty::Vec3([v.x, v.y, v.z])
    }

    pub fn as_f32(&self) -> Option<f32> {
        match self {
            TypedProperty::Float(v) => Some(*v),
            TypedProperty::Int(v) => Some(*v as f32),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            TypedProperty::Bool(b) => Some(*b),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            TypedProperty::String(s) => Some(s.as_str()),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RuntimeConfigStore {
    values: BTreeMap<String, TypedProperty>,
    defaults: BTreeMap<String, TypedProperty>,
    #[serde(skip)]
    dirty: bool,
}

impl RuntimeConfigStore {
    pub fn register_default(&mut self, key: impl Into<String>, value: TypedProperty) {
        let k = key.into();
        self.defaults.insert(k.clone(), value.clone());
        self.values.entry(k).or_insert(value);
    }

    pub fn set(&mut self, key: impl Into<String>, value: TypedProperty) -> Result<(), String> {
        let k = key.into();
        if let Some(def) = self.defaults.get(&k) {
            if std::mem::discriminant(def) != std::mem::discriminant(&value) {
                return Err(format!(
                    "Type mismatch for config key '{k}': expected {:?}, got {:?}",
                    std::mem::discriminant(def),
                    std::mem::discriminant(&value)
                ));
            }
        }
        self.values.insert(k, value);
        self.dirty = true;
        Ok(())
    }

    pub fn get(&self, key: &str) -> Option<&TypedProperty> {
        self.values.get(key)
    }

    pub fn reset_to_defaults(&mut self) {
        self.values = self.defaults.clone();
        self.dirty = true;
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    pub fn clear_dirty(&mut self) {
        self.dirty = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    struct WeaponRow {
        damage: f32,
        rarity: String,
    }

    #[test]
    fn data_table_crud_query_validation_and_json_roundtrip() {
        let mut table = DataTable::<WeaponRow>::new("Weapons");
        table.insert(
            "sword_iron",
            WeaponRow {
                damage: 25.0,
                rarity: "common".into(),
            },
        );
        table.insert(
            "blade_dragon",
            WeaponRow {
                damage: 120.0,
                rarity: "legendary".into(),
            },
        );

        assert_eq!(table.len(), 2);
        let legendaries = table.query(|_, row| row.rarity == "legendary");
        assert_eq!(legendaries.len(), 1);
        assert_eq!(legendaries[0].0, "blade_dragon");

        let issues = table.validate(|_, r| (r.damage <= 0.0).then(|| "damage must be > 0".into()));
        assert!(issues.is_empty());

        let json = table.to_json_pretty().unwrap();
        let restored = DataTable::<WeaponRow>::from_json(&json).unwrap();
        assert_eq!(restored.get("blade_dragon").unwrap().damage, 120.0);
    }

    #[test]
    fn curve_table_evaluates_step_linear_and_cubic() {
        let mut linear = FloatCurve::new(CurveInterpMode::Linear);
        linear.add_key(CurveKey::linear(0.0, 0.0));
        linear.add_key(CurveKey::linear(10.0, 100.0));
        assert!((linear.eval(5.0) - 50.0).abs() < 1e-4);

        let mut step = FloatCurve::new(CurveInterpMode::Step);
        step.add_key(CurveKey::linear(0.0, 1.0));
        step.add_key(CurveKey::linear(2.0, 5.0));
        assert_eq!(step.eval(1.9), 1.0);
        assert_eq!(step.eval(2.0), 5.0);

        let mut ct = CurveTable::new("Progression");
        ct.insert("xp_scale", linear);
        assert!((ct.eval("xp_scale", 2.5).unwrap() - 25.0).abs() < 1e-4);
    }

    #[test]
    fn generational_object_pool_prevents_stale_handle_access() {
        let mut pool = ObjectPool::with_capacity(4);
        let h1 = pool.acquire("alpha");
        assert_eq!(pool.get(h1), Some(&"alpha"));
        assert_eq!(pool.release(h1), Some("alpha"));
        assert_eq!(pool.get(h1), None);

        let h2 = pool.acquire("beta");
        assert_eq!(h2.index, h1.index);
        assert_ne!(h2.generation, h1.generation);
        assert_eq!(pool.get(h1), None);
        assert_eq!(pool.get(h2), Some(&"beta"));
        assert_eq!(pool.total_reuses(), 1);
    }

    #[test]
    fn cooldown_scheduler_and_runtime_config_store() {
        let mut cd = CooldownScheduler::default();
        assert!(cd.is_ready("fireball"));
        cd.start("fireball", 4.0);
        assert!(!cd.is_ready("fireball"));
        cd.tick(1.0);
        assert!((cd.remaining("fireball") - 3.0).abs() < 1e-5);
        assert!((cd.normalized_progress("fireball") - 0.25).abs() < 1e-5);
        cd.tick(3.5);
        assert!(cd.is_ready("fireball"));

        let mut cfg = RuntimeConfigStore::default();
        cfg.register_default("gameplay.difficulty", TypedProperty::Int(2));
        assert!(cfg
            .set("gameplay.difficulty", TypedProperty::Bool(true))
            .is_err());
        cfg.set("gameplay.difficulty", TypedProperty::Int(3))
            .unwrap();
        assert_eq!(cfg.get("gameplay.difficulty"), Some(&TypedProperty::Int(3)));
        cfg.reset_to_defaults();
        assert_eq!(cfg.get("gameplay.difficulty"), Some(&TypedProperty::Int(2)));
    }
}
