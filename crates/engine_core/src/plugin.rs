//! Extensible UE5-Style Modular Plugin System.
//! Core functionalities live in the engine; genre-specific or custom systems
//! (RPG, Survival Horror, Pre-rendered Backgrounds, Driving, Fighting, Platformer)
//! extend the engine cleanly via `EnginePlugin`, WordPress-style hooks, and reflected Actor Classes.

use crate::actor_class::ClassDef;
use crate::EngineContext;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginManifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub author: String,
    pub description: String,
    pub category: String,
    #[serde(default)]
    pub icon: String,
    #[serde(default)]
    pub dependencies: Vec<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default = "default_true")]
    pub default_enabled: bool,
}

fn default_true() -> bool {
    true
}

impl PluginManifest {
    pub fn simple(
        id: impl Into<String>,
        name: impl Into<String>,
        version: impl Into<String>,
        author: impl Into<String>,
        description: impl Into<String>,
        category: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            version: version.into(),
            author: author.into(),
            description: description.into(),
            category: category.into(),
            icon: "🧩".into(),
            dependencies: Vec::new(),
            tags: Vec::new(),
            default_enabled: true,
        }
    }
}

pub trait EnginePlugin: Send + Sync {
    fn manifest(&self) -> PluginManifest;
    fn on_load(&mut self, ctx: &EngineContext) -> anyhow::Result<()>;
    fn on_enable(&mut self, _ctx: &EngineContext) {}
    fn on_disable(&mut self, _ctx: &EngineContext) {}
    fn on_update(&mut self, _ctx: &EngineContext, _dt: f32) {}
    fn on_unload(&mut self, _ctx: &EngineContext) {}
    /// Optional Actor/Component classes contributed by this plugin into `ctx.classes`.
    fn provided_classes(&self) -> Vec<ClassDef> {
        Vec::new()
    }
    /// Export current plugin runtime configuration as JSON.
    fn config(&self) -> Value {
        json!({})
    }
    /// Apply live JSON configuration updates.
    fn apply_config(&mut self, _cfg: &Value) {}
}

struct LoadedPlugin {
    manifest: PluginManifest,
    enabled: bool,
    instance: Box<dyn EnginePlugin>,
}

#[derive(Default)]
pub struct PluginManager {
    plugins: Vec<LoadedPlugin>,
}

impl PluginManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, mut plugin: Box<dyn EnginePlugin>, ctx: &EngineContext) -> anyhow::Result<()> {
        let manifest = plugin.manifest();
        // Verify dependencies are already loaded
        for dep in &manifest.dependencies {
            if !self.plugins.iter().any(|p| p.manifest.id == *dep) {
                anyhow::bail!("Plugin '{}' requires missing dependency '{}'", manifest.id, dep);
            }
        }
        ctx.logger.info(
            "PluginManager",
            format!("Loading plugin '{}' v{} [{}]", manifest.name, manifest.version, manifest.category),
        );
        plugin.on_load(ctx)?;
        let enabled = manifest.default_enabled;
        if enabled {
            plugin.on_enable(ctx);
        }
        // Register any Actor/Component classes provided by the plugin
        let classes = plugin.provided_classes();
        if !classes.is_empty() {
            let mut reg = ctx.classes.write();
            for c in classes {
                reg.classes.insert(c.name.clone(), c);
            }
        }
        ctx.hooks.do_action(
            "plugin.loaded",
            &manifest.id,
            &json!({ "id": manifest.id, "name": manifest.name, "enabled": enabled }),
        );
        self.plugins.push(LoadedPlugin {
            manifest,
            enabled,
            instance: plugin,
        });
        Ok(())
    }

    pub fn is_enabled(&self, id: &str) -> bool {
        self.plugins
            .iter()
            .find(|p| p.manifest.id == id)
            .map(|p| p.enabled)
            .unwrap_or(false)
    }

    pub fn set_enabled(&mut self, id: &str, enabled: bool) -> bool {
        if let Some(p) = self.plugins.iter_mut().find(|p| p.manifest.id == id) {
            p.enabled = enabled;
            return true;
        }
        false
    }

    pub fn set_enabled_with_ctx(&mut self, id: &str, enabled: bool, ctx: &EngineContext) -> bool {
        if let Some(p) = self.plugins.iter_mut().find(|p| p.manifest.id == id) {
            if p.enabled != enabled {
                p.enabled = enabled;
                if enabled {
                    p.instance.on_enable(ctx);
                } else {
                    p.instance.on_disable(ctx);
                }
                ctx.hooks.do_action(
                    "plugin.toggled",
                    id,
                    &json!({ "id": id, "enabled": enabled }),
                );
            }
            return true;
        }
        false
    }

    pub fn get_config(&self, id: &str) -> Option<Value> {
        self.plugins
            .iter()
            .find(|p| p.manifest.id == id)
            .map(|p| p.instance.config())
    }

    pub fn apply_config(&mut self, id: &str, cfg: &Value) -> bool {
        if let Some(p) = self.plugins.iter_mut().find(|p| p.manifest.id == id) {
            p.instance.apply_config(cfg);
            return true;
        }
        false
    }

    pub fn update_all(&mut self, ctx: &EngineContext, dt: f32) {
        for p in &mut self.plugins {
            if p.enabled {
                p.instance.on_update(ctx, dt);
            }
        }
    }

    pub fn unload_all(&mut self, ctx: &EngineContext) {
        for p in &mut self.plugins {
            p.instance.on_unload(ctx);
        }
        self.plugins.clear();
    }

    pub fn list(&self) -> Vec<(PluginManifest, bool)> {
        self.plugins
            .iter()
            .map(|p| (p.manifest.clone(), p.enabled))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actor_class::ClassCategory;

    struct DummyPlugin {
        enabled_count: u32,
    }
    impl EnginePlugin for DummyPlugin {
        fn manifest(&self) -> PluginManifest {
            PluginManifest::simple("test.dummy", "Dummy Plugin", "1.0.0", "Engine", "Test plugin", "Test")
        }
        fn on_load(&mut self, _ctx: &EngineContext) -> anyhow::Result<()> { Ok(()) }
        fn on_enable(&mut self, _ctx: &EngineContext) { self.enabled_count += 1; }
        fn provided_classes(&self) -> Vec<ClassDef> {
            vec![ClassDef::new("BP_PluginActor", Some("Actor"), ClassCategory::Plugin, "Provided by plugin")]
        }
    }

    #[test]
    fn test_plugin_lifecycle_and_provided_classes() {
        let ctx = EngineContext::new();
        let mut mgr = PluginManager::new();
        mgr.register(Box::new(DummyPlugin { enabled_count: 0 }), &ctx).unwrap();
        assert!(mgr.is_enabled("test.dummy"));
        assert!(ctx.classes.read().classes.contains_key("BP_PluginActor"));
        assert!(mgr.set_enabled_with_ctx("test.dummy", false, &ctx));
        assert!(!mgr.is_enabled("test.dummy"));
    }
}
