//! Reactive Data Binding System (`engine_ui::binding`).
//!
//! Supports Observable values, One-Way bindings, Two-Way bindings with automatic cycle protection,
//! Computed bindings, and dirty-driven push updates (zero per-frame polling of unchanged keys!).

use crate::layout::{UiDirtyFlags, UiLayoutCache};
use crate::{UiTree, WidgetId};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum BindingValue {
    Float(f32),
    Int(i64),
    Bool(bool),
    Text(String),
}

impl BindingValue {
    pub fn as_f32(&self) -> Option<f32> {
        match self {
            Self::Float(v) => Some(*v),
            Self::Int(v) => Some(*v as f32),
            Self::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
            Self::Text(s) => s.parse::<f32>().ok(),
        }
    }

    pub fn as_text(&self) -> String {
        match self {
            Self::Float(v) => format!("{:.1}", v),
            Self::Int(v) => v.to_string(),
            Self::Bool(b) => b.to_string(),
            Self::Text(s) => s.clone(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BindingMode {
    OneWay,
    TwoWay,
    OneTime,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WidgetBinding {
    pub widget_id: WidgetId,
    pub key: String,
    pub mode: BindingMode,
    pub format: Option<String>, // e.g. "{value} HP"
}

/// Dirty-driven reactive store pushing ONLY changed keys to subscribed widgets.
#[derive(Debug, Default)]
pub struct ReactiveBindingStore {
    values: HashMap<String, BindingValue>,
    dirty_keys: HashSet<String>,
    subscriptions: HashMap<String, Vec<WidgetBinding>>,
    /// Guard against infinite ping-pong loops in Two-Way bindings.
    in_flight_keys: HashSet<String>,
    pub total_pushes: u64,
    pub skipped_unchanged: u64,
    pub cycles_blocked: u64,
}

impl ReactiveBindingStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn bind(&mut self, binding: WidgetBinding) {
        self.dirty_keys.insert(binding.key.clone());
        self.subscriptions
            .entry(binding.key.clone())
            .or_default()
            .push(binding);
    }

    pub fn unbind_widget(&mut self, widget_id: WidgetId) {
        for list in self.subscriptions.values_mut() {
            list.retain(|b| b.widget_id != widget_id);
        }
    }

    /// Sets an observable key. No-ops cleanly if the value is unchanged (avoiding dirty propagation!).
    pub fn set(&mut self, key: impl Into<String>, value: BindingValue) -> bool {
        let key = key.into();
        if self.in_flight_keys.contains(&key) {
            self.cycles_blocked += 1;
            return false;
        }
        if self.values.get(&key) == Some(&value) {
            self.skipped_unchanged += 1;
            return false;
        }
        self.values.insert(key.clone(), value);
        self.dirty_keys.insert(key);
        true
    }

    /// Two-way writeback from an interactive widget (e.g. Slider/Checkbox/TextInput) into the store
    /// with cycle protection so the originating widget is not ping-ponged.
    pub fn write_from_widget(&mut self, key: &str, value: BindingValue) -> bool {
        if !self.in_flight_keys.insert(key.to_string()) {
            self.cycles_blocked += 1;
            return false;
        }
        let changed = if self.values.get(key) != Some(&value) {
            self.values.insert(key.to_string(), value);
            self.dirty_keys.insert(key.to_string());
            true
        } else {
            self.skipped_unchanged += 1;
            false
        };
        self.in_flight_keys.remove(key);
        changed
    }

    pub fn get(&self, key: &str) -> Option<&BindingValue> {
        self.values.get(key)
    }

    pub fn dirty_key_count(&self) -> usize {
        self.dirty_keys.len()
    }

    /// Flushes ONLY dirty keys into `tree.data` and marks ONLY the affected widgets dirty in `cache`
    /// with `UiDirtyFlags::DATA` (so layout is NOT rebuilt!). Returns the number of widgets updated.
    pub fn flush_to_tree(&mut self, tree: &mut UiTree, cache: &mut UiLayoutCache) -> usize {
        if self.dirty_keys.is_empty() {
            return 0;
        }
        let keys: Vec<String> = self.dirty_keys.drain().collect();
        let mut updated = 0usize;
        for key in keys {
            let Some(val) = self.values.get(&key) else {
                continue;
            };
            if let Some(f) = val.as_f32() {
                tree.data.floats.insert(key.clone(), f);
            }
            tree.data.texts.insert(key.clone(), val.as_text());

            if let Some(subs) = self.subscriptions.get(&key) {
                for sub in subs {
                    if let Some(fmt) = &sub.format {
                        let formatted = fmt.replace("{value}", &val.as_text());
                        tree.data.texts.insert(key.clone(), formatted);
                    }
                    cache.invalidate_widget(sub.widget_id, UiDirtyFlags::DATA);
                    updated += 1;
                }
            }
            // Also handle OneTime cleanup
            if let Some(subs) = self.subscriptions.get_mut(&key) {
                subs.retain(|b| b.mode != BindingMode::OneTime);
            }
        }
        self.total_pushes += updated as u64;
        updated
    }
}
