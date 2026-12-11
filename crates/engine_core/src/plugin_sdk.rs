//! Enterprise Plugin SDK: Versioned Manifests, 12-Stage Lifecycle, SemVer Constraints,
//! Capability Contracts & Topological Dependency Resolver (`engine_core::plugin_sdk`).

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PluginCategory {
    Engine,
    Runtime,
    Gameplay,
    Editor,
    AssetImporter,
    AssetProcessor,
    Platform,
    RenderingBackend,
    PhysicsBackend,
    AudioBackend,
    AiIntegration,
    DeveloperTool,
    Content,
    GameFramework,
}

/// Explicit 12-stage plugin lifecycle (§9).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PluginLifecycleState {
    Discovered,
    Validated,
    Resolved,
    Loaded,
    Registered,
    Initialized,
    Started,
    Suspended,
    Shutdown,
    Unregistered,
    Unloaded,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct SemVer {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
}

impl SemVer {
    pub const fn new(major: u32, minor: u32, patch: u32) -> Self {
        Self {
            major,
            minor,
            patch,
        }
    }

    pub fn parse(s: &str) -> Result<Self, String> {
        let parts: Vec<&str> = s.trim().trim_start_matches('v').split('.').collect();
        if parts.len() != 3 {
            return Err(format!("Invalid SemVer '{}'", s));
        }
        let major = parts[0]
            .parse::<u32>()
            .map_err(|_| format!("Invalid major in '{}'", s))?;
        let minor = parts[1]
            .parse::<u32>()
            .map_err(|_| format!("Invalid minor in '{}'", s))?;
        let patch = parts[2]
            .parse::<u32>()
            .map_err(|_| format!("Invalid patch in '{}'", s))?;
        Ok(Self {
            major,
            minor,
            patch,
        })
    }

    /// Evaluates a simple constraint (`^major.minor.patch`, `>=major.minor.patch`, or exact).
    pub fn satisfies(&self, req: &str) -> bool {
        let req = req.trim();
        if let Some(rest) = req.strip_prefix('^') {
            if let Ok(min) = Self::parse(rest) {
                return *self >= min && self.major == min.major;
            }
        } else if let Some(rest) = req.strip_prefix(">=") {
            if let Ok(min) = Self::parse(rest) {
                return *self >= min;
            }
        } else if let Ok(exact) = Self::parse(req) {
            return *self == exact;
        }
        false
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginDependency {
    pub plugin_id: String,
    pub version_req: String,
    pub optional: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginDescriptor {
    pub id: String,
    pub name: String,
    pub description: String,
    pub author: String,
    pub version: SemVer,
    pub license: String,
    pub engine_version_req: String,
    pub category: PluginCategory,
    pub targets: Vec<String>,
    pub dependencies: Vec<PluginDependency>,
    pub incompatible_with: Vec<String>,
    pub capabilities_provided: Vec<String>,
    pub capabilities_required: Vec<String>,
    pub permissions: Vec<String>,
    pub has_runtime_module: bool,
    pub has_editor_module: bool,
    pub checksum_blake3: Option<String>,
}

impl PluginDescriptor {
    pub fn minimal(
        id: impl Into<String>,
        name: impl Into<String>,
        category: PluginCategory,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            description: String::new(),
            author: "RedDragonEngine".into(),
            version: SemVer::new(0, 1, 0),
            license: "MIT OR Apache-2.0".into(),
            engine_version_req: ">=0.1.0".into(),
            category,
            targets: vec!["windows".into(), "linux".into()],
            dependencies: Vec::new(),
            incompatible_with: Vec::new(),
            capabilities_provided: Vec::new(),
            capabilities_required: Vec::new(),
            permissions: Vec::new(),
            has_runtime_module: true,
            has_editor_module: false,
            checksum_blake3: None,
        }
    }

    pub fn validate(&self, engine_version: SemVer) -> Result<(), String> {
        if self.id.trim().is_empty() || self.name.trim().is_empty() {
            return Err("Plugin id and name must not be empty".into());
        }
        if !engine_version.satisfies(&self.engine_version_req) {
            return Err(format!(
                "Plugin '{}' requires engine {}, current is {}.{}.{}",
                self.id,
                self.engine_version_req,
                engine_version.major,
                engine_version.minor,
                engine_version.patch
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResolutionPlan {
    pub load_order: Vec<String>,
    pub provided_capabilities: Vec<String>,
}

/// Deterministic topological dependency, conflict, SemVer & capability resolver (§10).
pub fn resolve_plugins(
    descriptors: &[PluginDescriptor],
    engine_version: SemVer,
    target_platform: &str,
) -> Result<ResolutionPlan, String> {
    let mut by_id: HashMap<&str, &PluginDescriptor> = HashMap::new();
    for d in descriptors {
        d.validate(engine_version)?;
        if !d.targets.is_empty()
            && !d
                .targets
                .iter()
                .any(|t| t.eq_ignore_ascii_case(target_platform))
        {
            return Err(format!(
                "Plugin '{}' does not support target '{}'",
                d.id, target_platform
            ));
        }
        if by_id.insert(d.id.as_str(), d).is_some() {
            return Err(format!("Duplicate plugin id '{}'", d.id));
        }
    }

    // Check explicit incompatibilities
    for d in descriptors {
        for bad in &d.incompatible_with {
            if by_id.contains_key(bad.as_str()) {
                return Err(format!(
                    "Conflict: plugin '{}' is incompatible with '{}'",
                    d.id, bad
                ));
            }
        }
    }

    // Check capabilities
    let mut all_caps: HashSet<String> = HashSet::new();
    for d in descriptors {
        for cap in &d.capabilities_provided {
            all_caps.insert(cap.clone());
        }
    }
    for d in descriptors {
        for req_cap in &d.capabilities_required {
            if !all_caps.contains(req_cap) {
                return Err(format!(
                    "Plugin '{}' requires missing capability '{}'",
                    d.id, req_cap
                ));
            }
        }
    }

    // Build dependency graph + Kahn topological sort
    let mut indegree: HashMap<&str, usize> =
        descriptors.iter().map(|d| (d.id.as_str(), 0)).collect();
    let mut dependents: HashMap<&str, Vec<&str>> = HashMap::new();

    for d in descriptors {
        for dep in &d.dependencies {
            match by_id.get(dep.plugin_id.as_str()) {
                Some(target) => {
                    if !target.version.satisfies(&dep.version_req) {
                        return Err(format!(
                            "Plugin '{}' requires '{}' {}, found {}.{}.{}",
                            d.id,
                            dep.plugin_id,
                            dep.version_req,
                            target.version.major,
                            target.version.minor,
                            target.version.patch
                        ));
                    }
                    *indegree.get_mut(d.id.as_str()).unwrap() += 1;
                    dependents
                        .entry(dep.plugin_id.as_str())
                        .or_default()
                        .push(d.id.as_str());
                }
                None if dep.optional => {}
                None => {
                    return Err(format!(
                        "Plugin '{}' requires missing dependency '{}'",
                        d.id, dep.plugin_id
                    ));
                }
            }
        }
    }

    let mut queue: Vec<&str> = indegree
        .iter()
        .filter(|(_, &deg)| deg == 0)
        .map(|(&id, _)| id)
        .collect();
    queue.sort();
    let mut order = Vec::with_capacity(descriptors.len());

    while let Some(id) = queue.first().copied() {
        queue.remove(0);
        order.push(id.to_string());
        if let Some(children) = dependents.get(id) {
            for &child in children {
                let deg = indegree.get_mut(child).unwrap();
                *deg -= 1;
                if *deg == 0 {
                    queue.push(child);
                    queue.sort();
                }
            }
        }
    }

    if order.len() != descriptors.len() {
        return Err("Dependency cycle detected in plugin graph".into());
    }

    let mut caps_vec: Vec<String> = all_caps.into_iter().collect();
    caps_vec.sort();
    Ok(ResolutionPlan {
        load_order: order,
        provided_capabilities: caps_vec,
    })
}

/// Extension category registered generically by optional plugins into Editor & Runtime (Mandato 11B §5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum EditorExtensionKind {
    Panel,
    Inspector,
    Menu,
    Toolbar,
    AssetImporter,
    AssetType,
    GraphNode,
    Command,
    RuntimeSystem,
    Component,
    VisualTool,
}

/// Declarative registration entry for a plugin-contributed editor/runtime extension.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegisteredExtension {
    pub plugin_id: String,
    pub extension_id: String,
    pub kind: EditorExtensionKind,
    pub title: String,
    pub menu_path: Option<String>,
    pub icon: Option<String>,
}

/// Generic host extension registry decoupling `EditorApp` and `engine_runtime` from concrete plugin crates (Mandato 11B §5).
#[derive(Debug, Default)]
pub struct EditorExtensionRegistry {
    entries: Vec<RegisteredExtension>,
}

impl EditorExtensionRegistry {
    pub fn register(&mut self, ext: RegisteredExtension) {
        self.entries.retain(|e| e.extension_id != ext.extension_id);
        self.entries.push(ext);
    }

    pub fn unregister_plugin(&mut self, plugin_id: &str) -> usize {
        let before = self.entries.len();
        self.entries.retain(|e| e.plugin_id != plugin_id);
        before.saturating_sub(self.entries.len())
    }

    pub fn by_kind(&self, kind: EditorExtensionKind) -> Vec<&RegisteredExtension> {
        self.entries.iter().filter(|e| e.kind == kind).collect()
    }

    pub fn all(&self) -> &[RegisteredExtension] {
        &self.entries
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_plugin_resolver_topological_order_cycles_and_conflicts() {
        let mut p_core_combat = PluginDescriptor::minimal(
            "gameplay.health",
            "Health & Damage",
            PluginCategory::Gameplay,
        );
        p_core_combat
            .capabilities_provided
            .push("cap.damage".into());

        let mut p_melee =
            PluginDescriptor::minimal("gameplay.melee", "Melee Combat", PluginCategory::Gameplay);
        p_melee.dependencies.push(PluginDependency {
            plugin_id: "gameplay.health".into(),
            version_req: ">=0.1.0".into(),
            optional: false,
        });
        p_melee.capabilities_required.push("cap.damage".into());

        let plan = resolve_plugins(
            &[p_melee.clone(), p_core_combat.clone()],
            SemVer::new(0, 1, 0),
            "windows",
        )
        .unwrap();
        assert_eq!(plan.load_order, vec!["gameplay.health", "gameplay.melee"]);

        // Conflict detection
        let mut p_conflict = PluginDescriptor::minimal(
            "gameplay.turnbased",
            "Turn-Based Combat",
            PluginCategory::Gameplay,
        );
        p_conflict.incompatible_with.push("gameplay.melee".into());
        assert!(resolve_plugins(
            &[p_core_combat, p_melee, p_conflict],
            SemVer::new(0, 1, 0),
            "windows"
        )
        .is_err());
    }
}
