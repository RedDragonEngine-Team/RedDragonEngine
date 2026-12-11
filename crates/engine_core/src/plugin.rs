//! Unified Professional Modular Plugin System (`engine_core::plugin`).
//!
//! Covers Mandate §3:
//! - Unified versioned manifests (`SemVer`, `engine_version_req`), explicit & optional dependencies,
//!   incompatibilities, and topological resolution via `plugin_sdk::resolve_plugins`
//! - Full tracked `PluginLifecycleState` (`Validated -> Loaded -> Initialized -> Started <-> Suspended -> Unloaded / Failed`)
//! - Declarative registration of Actor/Component classes, Component Serialization schemas,
//!   Blueprint node extensions, Asset Importers, and Editor panel extensions
//! - Structured `PluginDiagnostic` error & health reporting
//! - Strict ZERO-COST runtime isolation when disabled: disabling a plugin detaches 100% of its
//!   registered `HookRegistry` listeners, removes its contributed classes from `ClassRegistry`,
//!   and removes it from the active `update_all` tick list!

use crate::actor_class::ClassDef;
use crate::plugin_sdk::{
    resolve_plugins, PluginCategory, PluginDependency, PluginDescriptor, PluginLifecycleState,
    ResolutionPlan, SemVer,
};
use crate::EngineContext;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub const ENGINE_VERSION: SemVer = SemVer::new(0, 1, 0);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginComponentSchema {
    pub component_key: String,
    pub display_name: String,
    pub default_json: Value,
    pub persistent: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginBpNodeDescriptor {
    pub node_id: String,
    pub display_name: String,
    pub category: String,
    pub hook_action: String,
    pub is_pure: bool,
    pub inputs: Vec<(String, String)>,
    pub outputs: Vec<(String, String)>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginAssetImporter {
    pub importer_id: String,
    pub asset_type_name: String,
    pub extensions: Vec<String>,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginEditorExtension {
    pub panel_id: String,
    pub menu_path: String,
    pub title: String,
    pub icon: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DiagnosticSeverity {
    Info,
    Warning,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginDiagnostic {
    pub plugin_id: String,
    pub severity: DiagnosticSeverity,
    pub stage: PluginLifecycleState,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginManifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub author: String,
    pub description: String,
    pub category: String,
    #[serde(default = "default_engine_req")]
    pub engine_version_req: String,
    #[serde(default)]
    pub icon: String,
    /// Required plugin dependency IDs (`>=0.1.0`).
    #[serde(default)]
    pub dependencies: Vec<String>,
    /// Rich SemVer & optional plugin dependencies.
    #[serde(default)]
    pub optional_dependencies: Vec<PluginDependency>,
    #[serde(default)]
    pub incompatible_with: Vec<String>,
    #[serde(default)]
    pub capabilities_provided: Vec<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    /// Optional legacy hook tags owned by this plugin (cleaned up automatically on disable/unload).
    #[serde(default)]
    pub owned_hook_tags: Vec<String>,
    #[serde(default = "default_true")]
    pub default_enabled: bool,
}

fn default_true() -> bool {
    true
}

fn default_engine_req() -> String {
    ">=0.1.0".into()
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
            engine_version_req: default_engine_req(),
            icon: "🧩".into(),
            dependencies: Vec::new(),
            optional_dependencies: Vec::new(),
            incompatible_with: Vec::new(),
            capabilities_provided: Vec::new(),
            tags: Vec::new(),
            owned_hook_tags: Vec::new(),
            default_enabled: true,
        }
    }

    pub fn parsed_semver(&self) -> Result<SemVer, String> {
        SemVer::parse(&self.version)
    }

    pub fn to_sdk_descriptor(&self) -> Result<PluginDescriptor, String> {
        let semver = self.parsed_semver()?;
        let cat = match self.category.to_lowercase().as_str() {
            s if s.contains("render") => PluginCategory::RenderingBackend,
            s if s.contains("phys") => PluginCategory::PhysicsBackend,
            s if s.contains("audio") => PluginCategory::AudioBackend,
            s if s.contains("editor") => PluginCategory::Editor,
            s if s.contains("asset") || s.contains("import") => PluginCategory::AssetImporter,
            s if s.contains("genre") || s.contains("framework") => PluginCategory::GameFramework,
            _ => PluginCategory::Gameplay,
        };
        let mut deps: Vec<PluginDependency> = self
            .dependencies
            .iter()
            .map(|id| PluginDependency {
                plugin_id: id.clone(),
                version_req: ">=0.1.0".into(),
                optional: false,
            })
            .collect();
        deps.extend(self.optional_dependencies.iter().cloned());

        Ok(PluginDescriptor {
            id: self.id.clone(),
            name: self.name.clone(),
            description: self.description.clone(),
            author: self.author.clone(),
            version: semver,
            license: "MIT OR Apache-2.0".into(),
            engine_version_req: self.engine_version_req.clone(),
            category: cat,
            targets: vec!["windows".into(), "linux".into(), "macos".into()],
            dependencies: deps,
            incompatible_with: self.incompatible_with.clone(),
            capabilities_provided: self.capabilities_provided.clone(),
            capabilities_required: Vec::new(),
            permissions: Vec::new(),
            has_runtime_module: true,
            has_editor_module: false,
            checksum_blake3: None,
        })
    }
}

pub trait EnginePlugin: Send + Sync {
    fn manifest(&self) -> PluginManifest;
    /// One-time static asset/metadata validation when registered into `PluginManager`.
    /// Note: runtime hooks MUST be attached in `on_enable` (or tagged with `manifest.id` / `owned_hook_tags`)
    /// so disabling a plugin guarantees zero active hooks!
    fn on_load(&mut self, ctx: &EngineContext) -> anyhow::Result<()>;
    fn on_enable(&mut self, _ctx: &EngineContext) {}
    fn on_disable(&mut self, _ctx: &EngineContext) {}
    fn on_update(&mut self, _ctx: &EngineContext, _dt: f32) {}
    fn on_unload(&mut self, _ctx: &EngineContext) {}

    /// Optional Actor/Component classes contributed by this plugin into `ctx.classes` while enabled.
    fn provided_classes(&self) -> Vec<ClassDef> {
        Vec::new()
    }
    /// Optional serializable component schemas registered by this plugin.
    fn provided_components(&self) -> Vec<PluginComponentSchema> {
        Vec::new()
    }
    /// Optional Blueprint visual scripting nodes registered by this plugin.
    fn provided_blueprint_nodes(&self) -> Vec<PluginBpNodeDescriptor> {
        Vec::new()
    }
    /// Optional custom asset importers handled by this plugin.
    fn provided_asset_importers(&self) -> Vec<PluginAssetImporter> {
        Vec::new()
    }
    /// Optional Editor UI panels/menus contributed by this plugin.
    fn provided_editor_extensions(&self) -> Vec<PluginEditorExtension> {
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
    descriptor: PluginDescriptor,
    state: PluginLifecycleState,
    enabled: bool,
    registered_class_names: Vec<String>,
    instance: Box<dyn EnginePlugin>,
}

#[derive(Default)]
pub struct PluginManager {
    plugins: Vec<LoadedPlugin>,
    active_indices: Vec<usize>,
    diagnostics: Vec<PluginDiagnostic>,
}

impl PluginManager {
    pub fn new() -> Self {
        Self::default()
    }

    fn rebuild_active_indices(&mut self) {
        self.active_indices.clear();
        for (idx, p) in self.plugins.iter().enumerate() {
            if p.enabled && p.state == PluginLifecycleState::Started {
                self.active_indices.push(idx);
            }
        }
    }

    fn detach_plugin_resources(p: &mut LoadedPlugin, ctx: &EngineContext) {
        // 1. Detach all hooks tagged with plugin ID or declared owned_hook_tags
        ctx.hooks.remove_all_by_tag(&p.manifest.id);
        for extra_tag in &p.manifest.owned_hook_tags {
            ctx.hooks.remove_all_by_tag(extra_tag);
        }
        // 2. Remove plugin-contributed classes from ClassRegistry while disabled
        if !p.registered_class_names.is_empty() {
            let mut reg = ctx.classes.write();
            for cname in p.registered_class_names.drain(..) {
                reg.classes.remove(&cname);
            }
        }
    }

    fn attach_plugin_classes(p: &mut LoadedPlugin, ctx: &EngineContext) {
        let classes = p.instance.provided_classes();
        if !classes.is_empty() {
            let mut reg = ctx.classes.write();
            for c in classes {
                p.registered_class_names.push(c.name.clone());
                reg.classes.insert(c.name.clone(), c);
            }
        }
    }

    pub fn diagnostics(&self) -> &[PluginDiagnostic] {
        &self.diagnostics
    }

    pub fn lifecycle_state(&self, id: &str) -> Option<PluginLifecycleState> {
        self.plugins
            .iter()
            .find(|p| p.manifest.id == id)
            .map(|p| p.state)
    }

    /// Computes and validates the topological load plan across all currently registered plugins.
    pub fn validate_resolution_plan(
        &self,
        target_platform: &str,
    ) -> Result<ResolutionPlan, String> {
        let descriptors: Vec<PluginDescriptor> = self
            .plugins
            .iter()
            .filter(|p| p.enabled)
            .map(|p| p.descriptor.clone())
            .collect();
        resolve_plugins(&descriptors, ENGINE_VERSION, target_platform)
    }

    pub fn register(
        &mut self,
        mut plugin: Box<dyn EnginePlugin>,
        ctx: &EngineContext,
    ) -> anyhow::Result<()> {
        let manifest = plugin.manifest();

        if self.plugins.iter().any(|p| p.manifest.id == manifest.id) {
            let msg = format!("Duplicate plugin id '{}'", manifest.id);
            self.diagnostics.push(PluginDiagnostic {
                plugin_id: manifest.id.clone(),
                severity: DiagnosticSeverity::Error,
                stage: PluginLifecycleState::Validated,
                message: msg.clone(),
            });
            anyhow::bail!("{}", msg);
        }

        // 1. Validate SemVer & Engine Version Compatibility
        let descriptor = match manifest.to_sdk_descriptor() {
            Ok(d) => {
                if let Err(e) = d.validate(ENGINE_VERSION) {
                    self.diagnostics.push(PluginDiagnostic {
                        plugin_id: manifest.id.clone(),
                        severity: DiagnosticSeverity::Error,
                        stage: PluginLifecycleState::Validated,
                        message: e.clone(),
                    });
                    anyhow::bail!("{}", e);
                }
                d
            }
            Err(e) => {
                self.diagnostics.push(PluginDiagnostic {
                    plugin_id: manifest.id.clone(),
                    severity: DiagnosticSeverity::Error,
                    stage: PluginLifecycleState::Validated,
                    message: e.clone(),
                });
                anyhow::bail!("{}", e);
            }
        };

        // 2. Validate incompatibilities & required dependencies (plus SemVer constraints)
        for bad in &descriptor.incompatible_with {
            if self
                .plugins
                .iter()
                .any(|p| p.manifest.id == *bad && p.enabled)
            {
                let msg = format!(
                    "Plugin '{}' conflicts with active plugin '{}'",
                    manifest.id, bad
                );
                self.diagnostics.push(PluginDiagnostic {
                    plugin_id: manifest.id.clone(),
                    severity: DiagnosticSeverity::Error,
                    stage: PluginLifecycleState::Resolved,
                    message: msg.clone(),
                });
                anyhow::bail!("{}", msg);
            }
        }
        for dep in &descriptor.dependencies {
            match self.plugins.iter().find(|p| p.manifest.id == dep.plugin_id) {
                Some(found) => {
                    if !found.descriptor.version.satisfies(&dep.version_req) {
                        let msg = format!(
                            "Plugin '{}' requires '{}' {}, found {}.{}.{}",
                            manifest.id,
                            dep.plugin_id,
                            dep.version_req,
                            found.descriptor.version.major,
                            found.descriptor.version.minor,
                            found.descriptor.version.patch
                        );
                        self.diagnostics.push(PluginDiagnostic {
                            plugin_id: manifest.id.clone(),
                            severity: DiagnosticSeverity::Error,
                            stage: PluginLifecycleState::Resolved,
                            message: msg.clone(),
                        });
                        anyhow::bail!("{}", msg);
                    }
                }
                None if dep.optional => {
                    self.diagnostics.push(PluginDiagnostic {
                        plugin_id: manifest.id.clone(),
                        severity: DiagnosticSeverity::Info,
                        stage: PluginLifecycleState::Resolved,
                        message: format!(
                            "Optional dependency '{}' not present; skipping optional bridge",
                            dep.plugin_id
                        ),
                    });
                }
                None => {
                    let msg = format!(
                        "Plugin '{}' requires missing dependency '{}'",
                        manifest.id, dep.plugin_id
                    );
                    self.diagnostics.push(PluginDiagnostic {
                        plugin_id: manifest.id.clone(),
                        severity: DiagnosticSeverity::Error,
                        stage: PluginLifecycleState::Resolved,
                        message: msg.clone(),
                    });
                    anyhow::bail!("{}", msg);
                }
            }
        }

        ctx.logger.info(
            "PluginManager",
            format!(
                "Loading plugin '{}' v{} [{}]",
                manifest.name, manifest.version, manifest.category
            ),
        );

        if let Err(err) = plugin.on_load(ctx) {
            self.diagnostics.push(PluginDiagnostic {
                plugin_id: manifest.id.clone(),
                severity: DiagnosticSeverity::Error,
                stage: PluginLifecycleState::Failed,
                message: format!("on_load failed: {}", err),
            });
            return Err(err);
        }

        let enabled = manifest.default_enabled;
        let mut loaded = LoadedPlugin {
            manifest: manifest.clone(),
            descriptor,
            state: if enabled {
                PluginLifecycleState::Started
            } else {
                PluginLifecycleState::Suspended
            },
            enabled,
            registered_class_names: Vec::new(),
            instance: plugin,
        };

        if enabled {
            Self::attach_plugin_classes(&mut loaded, ctx);
            loaded.instance.on_enable(ctx);
        } else {
            // Guarantee zero leaked hooks if on_load attached any legacy hooks while default_enabled=false
            Self::detach_plugin_resources(&mut loaded, ctx);
        }

        if ctx.hooks.has_action_listeners("plugin.loaded") {
            ctx.hooks.do_action(
                "plugin.loaded",
                &manifest.id,
                &json!({ "id": manifest.id, "name": manifest.name, "enabled": enabled }),
            );
        }

        self.plugins.push(loaded);
        self.rebuild_active_indices();
        Ok(())
    }

    #[inline]
    pub fn is_enabled(&self, id: &str) -> bool {
        self.plugins
            .iter()
            .find(|p| p.manifest.id == id)
            .map(|p| p.enabled)
            .unwrap_or(false)
    }

    #[inline]
    pub fn active_count(&self) -> usize {
        self.active_indices.len()
    }

    /// Legacy toggle without context (marks flag and rebuilds active tick indices).
    /// Prefer `set_enabled_with_ctx` to also detach/re-attach hooks & reflected classes!
    pub fn set_enabled(&mut self, id: &str, enabled: bool) -> bool {
        if let Some(p) = self.plugins.iter_mut().find(|p| p.manifest.id == id) {
            p.enabled = enabled;
            p.state = if enabled {
                PluginLifecycleState::Started
            } else {
                PluginLifecycleState::Suspended
            };
            self.rebuild_active_indices();
            return true;
        }
        false
    }

    pub fn set_enabled_with_ctx(&mut self, id: &str, enabled: bool, ctx: &EngineContext) -> bool {
        if enabled {
            // Verify required dependencies are enabled before enabling
            if let Some(target_idx) = self.plugins.iter().position(|p| p.manifest.id == id) {
                let req_deps: Vec<String> = self.plugins[target_idx]
                    .descriptor
                    .dependencies
                    .iter()
                    .filter(|d| !d.optional)
                    .map(|d| d.plugin_id.clone())
                    .collect();
                for dep_id in req_deps {
                    if !self.is_enabled(&dep_id) {
                        self.diagnostics.push(PluginDiagnostic {
                            plugin_id: id.to_string(),
                            severity: DiagnosticSeverity::Warning,
                            stage: PluginLifecycleState::Suspended,
                            message: format!(
                                "Cannot enable '{}': required dependency '{}' is disabled",
                                id, dep_id
                            ),
                        });
                        return false;
                    }
                }
            }
        } else {
            // Cascade-disable any active plugin that has a non-optional dependency on `id`
            let dependent_ids: Vec<String> = self
                .plugins
                .iter()
                .filter(|p| {
                    p.enabled
                        && p.descriptor
                            .dependencies
                            .iter()
                            .any(|d| !d.optional && d.plugin_id == id)
                })
                .map(|p| p.manifest.id.clone())
                .collect();
            for dep_child in dependent_ids {
                self.set_enabled_with_ctx(&dep_child, false, ctx);
            }
        }

        let mut found = false;
        if let Some(p) = self.plugins.iter_mut().find(|p| p.manifest.id == id) {
            found = true;
            if p.enabled != enabled {
                p.enabled = enabled;
                if enabled {
                    p.state = PluginLifecycleState::Started;
                    Self::attach_plugin_classes(p, ctx);
                    p.instance.on_enable(ctx);
                } else {
                    p.instance.on_disable(ctx);
                    Self::detach_plugin_resources(p, ctx);
                    p.state = PluginLifecycleState::Suspended;
                }
                if ctx.hooks.has_action_listeners("plugin.toggled") {
                    ctx.hooks.do_action(
                        "plugin.toggled",
                        id,
                        &json!({ "id": id, "enabled": enabled }),
                    );
                }
            }
        }
        if found {
            self.rebuild_active_indices();
        }
        found
    }

    /// Configures enabled/disabled plugins from a project's `enabled_plugins` allowlist.
    /// When `allowlist` is `Some(ids)`, any optional plugin NOT in `ids` is cleanly suspended at zero runtime cost!
    pub fn apply_project_plugin_filter(
        &mut self,
        allowlist: Option<&[String]>,
        ctx: &EngineContext,
    ) {
        let Some(allowed) = allowlist else {
            return;
        };
        let all_ids: Vec<String> = self.plugins.iter().map(|p| p.manifest.id.clone()).collect();
        for pid in all_ids {
            let should_enable = allowed.iter().any(|a| a == &pid);
            self.set_enabled_with_ctx(&pid, should_enable, ctx);
        }
    }

    pub fn active_blueprint_nodes(&self) -> Vec<(String, PluginBpNodeDescriptor)> {
        self.active_indices
            .iter()
            .flat_map(|&idx| {
                let p = &self.plugins[idx];
                let pid = p.manifest.id.clone();
                p.instance
                    .provided_blueprint_nodes()
                    .into_iter()
                    .map(move |n| (pid.clone(), n))
            })
            .collect()
    }

    pub fn active_component_schemas(&self) -> Vec<(String, PluginComponentSchema)> {
        self.active_indices
            .iter()
            .flat_map(|&idx| {
                let p = &self.plugins[idx];
                let pid = p.manifest.id.clone();
                p.instance
                    .provided_components()
                    .into_iter()
                    .map(move |c| (pid.clone(), c))
            })
            .collect()
    }

    pub fn active_asset_importers(&self) -> Vec<(String, PluginAssetImporter)> {
        self.active_indices
            .iter()
            .flat_map(|&idx| {
                let p = &self.plugins[idx];
                let pid = p.manifest.id.clone();
                p.instance
                    .provided_asset_importers()
                    .into_iter()
                    .map(move |a| (pid.clone(), a))
            })
            .collect()
    }

    pub fn active_editor_extensions(&self) -> Vec<(String, PluginEditorExtension)> {
        self.active_indices
            .iter()
            .flat_map(|&idx| {
                let p = &self.plugins[idx];
                let pid = p.manifest.id.clone();
                p.instance
                    .provided_editor_extensions()
                    .into_iter()
                    .map(move |e| (pid.clone(), e))
            })
            .collect()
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

    /// Zero-cost when all optional plugins are disabled (`active_indices` is empty!).
    #[inline]
    pub fn update_all(&mut self, ctx: &EngineContext, dt: f32) {
        if self.active_indices.is_empty() {
            return;
        }
        for i in 0..self.active_indices.len() {
            let idx = self.active_indices[i];
            self.plugins[idx].instance.on_update(ctx, dt);
        }
    }

    pub fn unload_all(&mut self, ctx: &EngineContext) {
        for p in self.plugins.iter_mut().rev() {
            if p.enabled {
                p.instance.on_disable(ctx);
                p.enabled = false;
            }
            Self::detach_plugin_resources(p, ctx);
            p.instance.on_unload(ctx);
            p.state = PluginLifecycleState::Unloaded;
        }
        self.plugins.clear();
        self.active_indices.clear();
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

    struct IsolatedPlugin {
        enabled_count: u32,
        ticks: u32,
    }

    impl EnginePlugin for IsolatedPlugin {
        fn manifest(&self) -> PluginManifest {
            let mut m = PluginManifest::simple(
                "test.isolated",
                "Isolated Plugin",
                "1.2.0",
                "Engine",
                "Isolation test plugin",
                "Gameplay",
            );
            m.optional_dependencies.push(PluginDependency {
                plugin_id: "optional.missing_bridge".into(),
                version_req: ">=0.1.0".into(),
                optional: true,
            });
            m
        }
        fn on_load(&mut self, _ctx: &EngineContext) -> anyhow::Result<()> {
            Ok(())
        }
        fn on_enable(&mut self, ctx: &EngineContext) {
            self.enabled_count += 1;
            ctx.hooks
                .add_action("isolated.ping", 10, "test.isolated:ping", |_, _| {});
        }
        fn on_update(&mut self, _ctx: &EngineContext, _dt: f32) {
            self.ticks += 1;
        }
        fn provided_classes(&self) -> Vec<ClassDef> {
            vec![ClassDef::new(
                "BP_PluginActor",
                Some("Actor"),
                ClassCategory::Plugin,
                "Provided by plugin",
            )]
        }
        fn provided_blueprint_nodes(&self) -> Vec<PluginBpNodeDescriptor> {
            vec![PluginBpNodeDescriptor {
                node_id: "isolated.do_thing".into(),
                display_name: "Do Isolated Thing".into(),
                category: "Plugin | Isolated".into(),
                hook_action: "isolated.ping".into(),
                is_pure: false,
                inputs: vec![],
                outputs: vec![],
            }]
        }
    }

    struct IncompatibleEnginePlugin;
    impl EnginePlugin for IncompatibleEnginePlugin {
        fn manifest(&self) -> PluginManifest {
            let mut m = PluginManifest::simple(
                "test.future",
                "Future Plugin",
                "1.0.0",
                "Engine",
                "Requires engine 9.0",
                "Engine",
            );
            m.engine_version_req = ">=9.0.0".into();
            m
        }
        fn on_load(&mut self, _ctx: &EngineContext) -> anyhow::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn test_plugin_lifecycle_zero_cost_disable_and_diagnostics() {
        let ctx = EngineContext::new();
        let mut mgr = PluginManager::new();

        // Engine version compatibility gate
        assert!(mgr
            .register(Box::new(IncompatibleEnginePlugin), &ctx)
            .is_err());
        assert_eq!(mgr.diagnostics().len(), 1);

        // Register valid plugin with optional missing dependency
        mgr.register(
            Box::new(IsolatedPlugin {
                enabled_count: 0,
                ticks: 0,
            }),
            &ctx,
        )
        .unwrap();
        assert!(mgr.is_enabled("test.isolated"));
        assert_eq!(
            mgr.lifecycle_state("test.isolated"),
            Some(PluginLifecycleState::Started)
        );
        assert!(ctx.classes.read().classes.contains_key("BP_PluginActor"));
        assert!(ctx.hooks.has_action_listeners("isolated.ping"));
        assert_eq!(mgr.active_blueprint_nodes().len(), 1);

        // Disable plugin -> ZERO hooks, ZERO plugin classes, ZERO active blueprint nodes, ZERO active_count!
        assert!(mgr.set_enabled_with_ctx("test.isolated", false, &ctx));
        assert!(!mgr.is_enabled("test.isolated"));
        assert_eq!(mgr.active_count(), 0);
        assert_eq!(
            mgr.lifecycle_state("test.isolated"),
            Some(PluginLifecycleState::Suspended)
        );
        assert!(!ctx.classes.read().classes.contains_key("BP_PluginActor"));
        assert!(!ctx.hooks.has_action_listeners("isolated.ping"));
        assert_eq!(mgr.active_blueprint_nodes().len(), 0);

        // Re-enable -> cleanly restores classes, hooks, and nodes!
        assert!(mgr.set_enabled_with_ctx("test.isolated", true, &ctx));
        assert!(ctx.classes.read().classes.contains_key("BP_PluginActor"));
        assert!(ctx.hooks.has_action_listeners("isolated.ping"));
        assert_eq!(mgr.active_blueprint_nodes().len(), 1);
    }
}
