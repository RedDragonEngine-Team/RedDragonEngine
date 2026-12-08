//! WordPress-style Hook System (`add_action`, `do_action`, `add_filter`, `apply_filters`).
//! Enables zero-dependency communication across core engine subsystems, plugins,
//! visual scripts, CLI commands, and AI agents.
//!
//! Optimized for Mandate §3, §4 & §7:
//! - Pre-flattened `Arc<[ActionCallback]>` snapshot per hook (zero `Vec` allocation per `do_action`!)
//! - Zero-overhead fast return when a hook has no listeners
//! - `VecDeque` O(1) ring-buffer history with opt-in high-frequency tick tracing (eliminates per-tick JSON formatting & `Vec::remove(0)` memmoves)
//! - Bulk `remove_by_tag` / `remove_by_tag_prefix` for strict zero-cost plugin disable/unload isolation.

use parking_lot::{Mutex, RwLock};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

pub type HookHandle = u64;
pub type ActionCallback = Arc<dyn Fn(&HookContext, &Value) + Send + Sync>;
pub type FilterCallback = Arc<dyn Fn(&HookContext, Value) -> Value + Send + Sync>;

#[derive(Debug, Clone)]
pub struct HookContext {
    pub hook_name: String,
    pub source: String,
}

struct ActionEntry {
    handle: HookHandle,
    tag: String,
    callback: ActionCallback,
}

struct FilterEntry {
    handle: HookHandle,
    tag: String,
    callback: FilterCallback,
}

#[derive(Default)]
struct ActionBucket {
    by_priority: BTreeMap<i32, Vec<ActionEntry>>,
    flat_cache: Arc<[ActionCallback]>,
}

impl ActionBucket {
    fn rebuild_cache(&mut self) {
        let flat: Vec<ActionCallback> = self
            .by_priority
            .values()
            .flat_map(|entries| entries.iter().map(|e| Arc::clone(&e.callback)))
            .collect();
        self.flat_cache = Arc::from(flat);
    }
}

#[derive(Default)]
struct FilterBucket {
    by_priority: BTreeMap<i32, Vec<FilterEntry>>,
    flat_cache: Arc<[FilterCallback]>,
}

impl FilterBucket {
    fn rebuild_cache(&mut self) {
        let flat: Vec<FilterCallback> = self
            .by_priority
            .values()
            .flat_map(|entries| entries.iter().map(|e| Arc::clone(&e.callback)))
            .collect();
        self.flat_cache = Arc::from(flat);
    }
}

/// Central WordPress-style hook registry with priority ordering (lower runs first, default = 10).
pub struct HookRegistry {
    next_id: AtomicU64,
    actions: RwLock<HashMap<String, ActionBucket>>,
    filters: RwLock<HashMap<String, FilterBucket>>,
    history: Mutex<VecDeque<(String, String)>>,
    detailed_history: Mutex<VecDeque<(String, String, String)>>,
    trace_high_frequency: AtomicBool,
}

impl Default for HookRegistry {
    fn default() -> Self {
        Self {
            next_id: AtomicU64::new(0),
            actions: RwLock::new(HashMap::new()),
            filters: RwLock::new(HashMap::new()),
            history: Mutex::new(VecDeque::with_capacity(256)),
            detailed_history: Mutex::new(VecDeque::with_capacity(256)),
            trace_high_frequency: AtomicBool::new(false),
        }
    }
}

impl HookRegistry {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    /// Toggle recording of high-frequency per-frame hooks (`engine.tick`, `render.pre_pass`, `render.post_pass`).
    pub fn set_trace_high_frequency(&self, enabled: bool) {
        self.trace_high_frequency.store(enabled, Ordering::Relaxed);
    }

    #[inline]
    pub fn has_action_listeners(&self, hook_name: &str) -> bool {
        self.actions
            .read()
            .get(hook_name)
            .map(|b| !b.flat_cache.is_empty())
            .unwrap_or(false)
    }

    /// Register an action callback on `hook_name` with a priority (default convention: 10).
    pub fn add_action<F>(
        &self,
        hook_name: impl Into<String>,
        priority: i32,
        tag: impl Into<String>,
        cb: F,
    ) -> HookHandle
    where
        F: Fn(&HookContext, &Value) + Send + Sync + 'static,
    {
        let handle = self.next_id.fetch_add(1, Ordering::Relaxed) + 1;
        let mut actions = self.actions.write();
        let bucket = actions.entry(hook_name.into()).or_default();
        bucket
            .by_priority
            .entry(priority)
            .or_default()
            .push(ActionEntry {
                handle,
                tag: tag.into(),
                callback: Arc::new(cb),
            });
        bucket.rebuild_cache();
        handle
    }

    #[inline]
    fn is_high_frequency_hook(hook_name: &str) -> bool {
        matches!(
            hook_name,
            core_hooks::ENGINE_TICK
                | core_hooks::RENDER_PRE_PASS
                | core_hooks::RENDER_POST_PASS
                | "physics.contact_force"
        )
    }

    /// Fire all callbacks registered for `hook_name` in priority order.
    pub fn do_action(&self, hook_name: &str, source: &str, payload: &Value) {
        let callbacks = {
            let actions = self.actions.read();
            actions.get(hook_name).map(|b| Arc::clone(&b.flat_cache))
        };

        let should_log = !Self::is_high_frequency_hook(hook_name)
            || self.trace_high_frequency.load(Ordering::Relaxed);

        if should_log {
            let mut hist = self.history.lock();
            if hist.len() >= 256 {
                hist.pop_front();
            }
            hist.push_back((hook_name.to_string(), source.to_string()));

            let mut dhist = self.detailed_history.lock();
            if dhist.len() >= 256 {
                dhist.pop_front();
            }
            let mut preview = payload.to_string();
            if preview.len() > 200 {
                preview.truncate(200);
                preview.push_str("...");
            }
            dhist.push_back((hook_name.to_string(), source.to_string(), preview));
        }

        let Some(cbs) = callbacks else {
            return;
        };
        if cbs.is_empty() {
            return;
        }

        let ctx = HookContext {
            hook_name: hook_name.to_string(),
            source: source.to_string(),
        };
        for cb in cbs.iter() {
            cb(&ctx, payload);
        }
    }

    /// Remove a previously registered action by handle.
    pub fn remove_action(&self, hook_name: &str, handle: HookHandle) -> bool {
        let mut actions = self.actions.write();
        if let Some(bucket) = actions.get_mut(hook_name) {
            let mut removed = false;
            for entries in bucket.by_priority.values_mut() {
                if let Some(pos) = entries.iter().position(|e| e.handle == handle) {
                    entries.remove(pos);
                    removed = true;
                    break;
                }
            }
            if removed {
                bucket.by_priority.retain(|_, v| !v.is_empty());
                bucket.rebuild_cache();
                if bucket.flat_cache.is_empty() {
                    actions.remove(hook_name);
                }
                return true;
            }
        }
        false
    }

    /// Removes all action & filter listeners matching `owner_tag` or prefixed by `owner_tag`
    /// (e.g. when disabling or unloading a plugin). Returns total listeners detached.
    pub fn remove_all_by_tag(&self, owner_tag: &str) -> usize {
        let prefix = format!("{}:", owner_tag);
        let matches_owner = |t: &str| t == owner_tag || t.starts_with(&prefix);
        let mut removed = 0usize;

        {
            let mut actions = self.actions.write();
            let mut empty_hooks = Vec::new();
            for (hname, bucket) in actions.iter_mut() {
                let mut changed = false;
                for entries in bucket.by_priority.values_mut() {
                    let before = entries.len();
                    entries.retain(|e| !matches_owner(&e.tag));
                    let delta = before - entries.len();
                    if delta > 0 {
                        removed += delta;
                        changed = true;
                    }
                }
                if changed {
                    bucket.by_priority.retain(|_, v| !v.is_empty());
                    bucket.rebuild_cache();
                }
                if bucket.flat_cache.is_empty() {
                    empty_hooks.push(hname.clone());
                }
            }
            for k in empty_hooks {
                actions.remove(&k);
            }
        }

        {
            let mut filters = self.filters.write();
            let mut empty_hooks = Vec::new();
            for (hname, bucket) in filters.iter_mut() {
                let mut changed = false;
                for entries in bucket.by_priority.values_mut() {
                    let before = entries.len();
                    entries.retain(|e| !matches_owner(&e.tag));
                    let delta = before - entries.len();
                    if delta > 0 {
                        removed += delta;
                        changed = true;
                    }
                }
                if changed {
                    bucket.by_priority.retain(|_, v| !v.is_empty());
                    bucket.rebuild_cache();
                }
                if bucket.flat_cache.is_empty() {
                    empty_hooks.push(hname.clone());
                }
            }
            for k in empty_hooks {
                filters.remove(&k);
            }
        }

        removed
    }

    /// Register a filter callback that transforms a `Value` as it passes through `apply_filters`.
    pub fn add_filter<F>(
        &self,
        hook_name: impl Into<String>,
        priority: i32,
        tag: impl Into<String>,
        cb: F,
    ) -> HookHandle
    where
        F: Fn(&HookContext, Value) -> Value + Send + Sync + 'static,
    {
        let handle = self.next_id.fetch_add(1, Ordering::Relaxed) + 1;
        let mut filters = self.filters.write();
        let bucket = filters.entry(hook_name.into()).or_default();
        bucket
            .by_priority
            .entry(priority)
            .or_default()
            .push(FilterEntry {
                handle,
                tag: tag.into(),
                callback: Arc::new(cb),
            });
        bucket.rebuild_cache();
        handle
    }

    /// Pass `initial` value through every registered filter for `hook_name` in priority order.
    pub fn apply_filters(&self, hook_name: &str, source: &str, mut value: Value) -> Value {
        let callbacks = {
            let filters = self.filters.read();
            filters.get(hook_name).map(|b| Arc::clone(&b.flat_cache))
        };
        let Some(cbs) = callbacks else {
            return value;
        };
        if cbs.is_empty() {
            return value;
        }

        let ctx = HookContext {
            hook_name: hook_name.to_string(),
            source: source.to_string(),
        };
        for cb in cbs.iter() {
            value = cb(&ctx, value);
        }
        value
    }

    pub fn remove_filter(&self, hook_name: &str, handle: HookHandle) -> bool {
        let mut filters = self.filters.write();
        if let Some(bucket) = filters.get_mut(hook_name) {
            let mut removed = false;
            for entries in bucket.by_priority.values_mut() {
                if let Some(pos) = entries.iter().position(|e| e.handle == handle) {
                    entries.remove(pos);
                    removed = true;
                    break;
                }
            }
            if removed {
                bucket.by_priority.retain(|_, v| !v.is_empty());
                bucket.rebuild_cache();
                if bucket.flat_cache.is_empty() {
                    filters.remove(hook_name);
                }
                return true;
            }
        }
        false
    }

    /// List all registered action hook names and listener tags (useful for AI inspection & debugging).
    pub fn list_actions(&self) -> BTreeMap<String, Vec<String>> {
        let actions = self.actions.read();
        actions
            .iter()
            .filter(|(_, b)| !b.flat_cache.is_empty())
            .map(|(k, bucket)| {
                let tags = bucket
                    .by_priority
                    .values()
                    .flat_map(|v| v.iter().map(|e| e.tag.clone()))
                    .collect();
                (k.clone(), tags)
            })
            .collect()
    }

    pub fn list_filters(&self) -> BTreeMap<String, Vec<String>> {
        let filters = self.filters.read();
        filters
            .iter()
            .filter(|(_, b)| !b.flat_cache.is_empty())
            .map(|(k, bucket)| {
                let tags = bucket
                    .by_priority
                    .values()
                    .flat_map(|v| v.iter().map(|e| e.tag.clone()))
                    .collect();
                (k.clone(), tags)
            })
            .collect()
    }

    pub fn recent_hooks(&self) -> Vec<(String, String)> {
        self.history.lock().iter().cloned().collect()
    }

    pub fn recent_hooks_detailed(&self, limit: usize) -> Vec<(String, String, String)> {
        self.detailed_history
            .lock()
            .iter()
            .rev()
            .take(limit)
            .cloned()
            .collect()
    }

    pub fn clear_history(&self) {
        self.history.lock().clear();
        self.detailed_history.lock().clear();
    }
}

/// Standard core hook names used across the engine.
pub mod core_hooks {
    pub const ENGINE_INIT: &str = "engine.init";
    pub const ENGINE_TICK: &str = "engine.tick";
    pub const ENGINE_SHUTDOWN: &str = "engine.shutdown";
    pub const ENTITY_SPAWNED: &str = "world.entity_spawned";
    pub const ENTITY_MODIFIED: &str = "world.entity_modified";
    pub const ENTITY_DESTROYED: &str = "world.entity_destroyed";
    pub const LIGHT_SPAWNED: &str = "world.light_spawned";
    pub const LEVEL_LOADING: &str = "world.level_loading";
    pub const LEVEL_LOADED: &str = "world.level_loaded";
    pub const LEVEL_UNLOADING: &str = "world.level_unloading";
    pub const PHYSICS_IMPACT: &str = "physics.impact";
    pub const RENDER_VIEW_MODE_CHANGED: &str = "render.view_mode_changed";
    pub const RENDER_GI_CHANGED: &str = "render.gi_changed";
    pub const RENDER_PRE_PASS: &str = "render.pre_pass";
    pub const RENDER_POST_PASS: &str = "render.post_pass";
    pub const FILTER_CAMERA_TRANSFORM: &str = "camera.filter_transform";
    pub const FILTER_MATERIAL_PROPERTIES: &str = "material.filter_properties";
    pub const MATERIAL_CREATED: &str = "material.created";
    pub const BLUEPRINT_COMPILED: &str = "blueprint.compiled";
    pub const BLUEPRINT_VARIABLE_CHANGED: &str = "blueprint.variable_changed";
    pub const PIE_STARTED: &str = "pie.started";
    pub const PIE_STOPPED: &str = "pie.stopped";
    pub const PROJECT_SAVED: &str = "project.saved";
    pub const PROJECT_LOADED: &str = "project.loaded";
    pub const ASSET_IMPORTED: &str = "asset.imported";
    pub const DIALOGUE_STARTED: &str = "dialogue.started";
    pub const DIALOGUE_CHOICE: &str = "dialogue.choice";
    pub const QUEST_UPDATED: &str = "quest.updated";
    pub const QUEST_COMPLETED: &str = "quest.completed";
    pub const PERSISTENCE_SAVE: &str = "persistence.save";
    pub const PERSISTENCE_LOAD: &str = "persistence.load";
    pub const AI_AGENT_CONNECTED: &str = "ai.agent_connected";
    pub const AI_AGENT_ACTION: &str = "ai.agent_action";
    pub const AI_TOOL_BEFORE: &str = "ai.tool_before";
    pub const AI_TOOL_AFTER: &str = "ai.tool_after";

    /// Returns the complete catalog of standard engine hooks for AI/CLI discovery.
    pub fn all_standard_hooks() -> &'static [&'static str] {
        &[
            ENGINE_INIT,
            ENGINE_TICK,
            ENGINE_SHUTDOWN,
            ENTITY_SPAWNED,
            ENTITY_MODIFIED,
            ENTITY_DESTROYED,
            LIGHT_SPAWNED,
            LEVEL_LOADING,
            LEVEL_LOADED,
            LEVEL_UNLOADING,
            PHYSICS_IMPACT,
            RENDER_VIEW_MODE_CHANGED,
            RENDER_GI_CHANGED,
            RENDER_PRE_PASS,
            RENDER_POST_PASS,
            FILTER_CAMERA_TRANSFORM,
            FILTER_MATERIAL_PROPERTIES,
            MATERIAL_CREATED,
            BLUEPRINT_COMPILED,
            BLUEPRINT_VARIABLE_CHANGED,
            PIE_STARTED,
            PIE_STOPPED,
            PROJECT_SAVED,
            PROJECT_LOADED,
            ASSET_IMPORTED,
            DIALOGUE_STARTED,
            DIALOGUE_CHOICE,
            QUEST_UPDATED,
            QUEST_COMPLETED,
            PERSISTENCE_SAVE,
            PERSISTENCE_LOAD,
            AI_AGENT_CONNECTED,
            AI_AGENT_ACTION,
            AI_TOOL_BEFORE,
            AI_TOOL_AFTER,
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::atomic::AtomicI32;

    #[test]
    fn test_wordpress_hooks_priority_filters_and_tag_cleanup() {
        let hooks = HookRegistry::new();
        let order = Arc::new(RwLock::new(Vec::<i32>::new()));

        let o1 = Arc::clone(&order);
        hooks.add_action("test.event", 20, "second", move |_, _| {
            o1.write().push(2);
        });
        let o2 = Arc::clone(&order);
        hooks.add_action("test.event", 5, "first", move |_, _| {
            o2.write().push(1);
        });

        hooks.do_action("test.event", "unit_test", &json!({"ok": true}));
        assert_eq!(*order.read(), vec![1, 2]);

        hooks.add_filter("damage.calc", 10, "double", |_, v| {
            json!(v.as_f64().unwrap_or(0.0) * 2.0)
        });
        hooks.add_filter("damage.calc", 20, "add_five", |_, v| {
            json!(v.as_f64().unwrap_or(0.0) + 5.0)
        });
        let result = hooks.apply_filters("damage.calc", "combat", json!(10.0));
        assert_eq!(result.as_f64().unwrap(), 25.0);

        let counter = Arc::new(AtomicI32::new(0));
        let c = Arc::clone(&counter);
        let h = hooks.add_action("once", 10, "inc", move |_, _| {
            c.fetch_add(1, Ordering::Relaxed);
        });
        hooks.do_action("once", "test", &Value::Null);
        assert!(hooks.remove_action("once", h));
        hooks.do_action("once", "test", &Value::Null);
        assert_eq!(counter.load(Ordering::Relaxed), 1);

        // Tag-based bulk removal (plugin disable isolation)
        hooks.add_action("plugin.evt", 10, "plugin.sample:listener1", |_, _| {});
        hooks.add_filter("plugin.flt", 10, "plugin.sample", |_, v| v);
        assert_eq!(hooks.remove_all_by_tag("plugin.sample"), 2);
        assert!(!hooks.has_action_listeners("plugin.evt"));
    }
}
