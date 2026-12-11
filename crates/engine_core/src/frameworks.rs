//! Game Frameworks, Project Template Wizard & 3 Independent Modular Prototypes
//! (`engine_core::frameworks`).

use crate::plugin_sdk::{
    resolve_plugins, PluginCategory, PluginDependency, PluginDescriptor, ResolutionPlan, SemVer,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GameFrameworkKind {
    ActionRpg,
    SurvivalHorror,
    FirstPersonShooter,
    ThirdPersonShooter,
    Racing,
    OpenWorld,
    Sandbox,
    Platformer,
    Fighting,
    Strategy,
    CityBuilder,
    Simulation,
    Adventure,
    Multiplayer,
    Mmo,
}

impl GameFrameworkKind {
    pub const ALL: [Self; 15] = [
        Self::ActionRpg,
        Self::SurvivalHorror,
        Self::FirstPersonShooter,
        Self::ThirdPersonShooter,
        Self::Racing,
        Self::OpenWorld,
        Self::Sandbox,
        Self::Platformer,
        Self::Fighting,
        Self::Strategy,
        Self::CityBuilder,
        Self::Simulation,
        Self::Adventure,
        Self::Multiplayer,
        Self::Mmo,
    ];

    /// Composable plugin set for each genre framework (never embedded in `engine_core`).
    pub fn default_plugins(self) -> Vec<&'static str> {
        match self {
            Self::ActionRpg => vec![
                "gameplay.character",
                "gameplay.health",
                "gameplay.combat",
                "gameplay.inventory",
                "gameplay.quests",
            ],
            Self::SurvivalHorror => vec![
                "gameplay.character",
                "gameplay.health",
                "gameplay.inventory",
                "genre.survival_horror",
                "official.prerendered_bg",
            ],
            Self::FirstPersonShooter => {
                vec!["gameplay.character", "gameplay.health", "gameplay.weapons"]
            }
            Self::ThirdPersonShooter => {
                vec!["gameplay.character", "gameplay.health", "gameplay.weapons"]
            }
            Self::Racing => vec!["gameplay.vehicles", "engine.physics", "engine.audio"],
            Self::OpenWorld => vec![
                "gameplay.character",
                "gameplay.vehicles",
                "engine.world_streaming",
            ],
            Self::Sandbox | Self::Simulation => vec!["engine.physics"],
            Self::Platformer => vec!["gameplay.character", "engine.physics"],
            Self::Fighting => vec!["gameplay.character", "gameplay.health", "gameplay.combat"],
            Self::Strategy | Self::CityBuilder => vec!["engine.navigation", "engine.ui"],
            Self::Adventure => vec![
                "gameplay.character",
                "gameplay.inventory",
                "gameplay.quests",
            ],
            Self::Multiplayer | Self::Mmo => vec!["engine.networking", "gameplay.character"],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ProjectTemplateKind {
    Empty,
    Blank2D,
    Blank3D,
    FirstPerson,
    ThirdPerson,
    OpenWorld,
    Racing,
    ActionRpg,
    SurvivalHorror,
    Platformer,
    CityBuilder,
    Strategy,
    Cinematic,
    PhysicsSimulation,
    HeadlessSimulation,
    Multiplayer,
}

impl ProjectTemplateKind {
    pub const ALL: [Self; 16] = [
        Self::Empty,
        Self::Blank2D,
        Self::Blank3D,
        Self::FirstPerson,
        Self::ThirdPerson,
        Self::OpenWorld,
        Self::Racing,
        Self::ActionRpg,
        Self::SurvivalHorror,
        Self::Platformer,
        Self::CityBuilder,
        Self::Strategy,
        Self::Cinematic,
        Self::PhysicsSimulation,
        Self::HeadlessSimulation,
        Self::Multiplayer,
    ];
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectCompositionSpec {
    pub project_name: String,
    pub template: ProjectTemplateKind,
    pub frameworks: Vec<GameFrameworkKind>,
    pub enabled_plugins: Vec<String>,
    pub headless: bool,
    pub target_platform: String,
}

/// Built-in catalog of composable engine & gameplay plugin descriptors for template resolution.
pub fn builtin_plugin_catalog() -> Vec<PluginDescriptor> {
    let mk = |id: &str, name: &str, cat: PluginCategory, deps: &[&str]| {
        let mut d = PluginDescriptor::minimal(id, name, cat);
        for &dep in deps {
            d.dependencies.push(PluginDependency {
                plugin_id: dep.into(),
                version_req: ">=0.1.0".into(),
                optional: false,
            });
        }
        d
    };
    vec![
        mk(
            "engine.render",
            "Vulkan 1.3 Renderer",
            PluginCategory::RenderingBackend,
            &[],
        ),
        mk(
            "engine.physics",
            "Rapier3D + XPBD Physics",
            PluginCategory::PhysicsBackend,
            &[],
        ),
        mk(
            "engine.audio",
            "MetaSound Spatial Audio",
            PluginCategory::AudioBackend,
            &[],
        ),
        mk(
            "engine.animation",
            "Skeletal & ABP Animation",
            PluginCategory::Engine,
            &[],
        ),
        mk("engine.ui", "UMG Widget UI", PluginCategory::Engine, &[]),
        mk(
            "engine.navigation",
            "NavMesh A* Navigation",
            PluginCategory::Engine,
            &[],
        ),
        mk(
            "engine.world_streaming",
            "World Partition Streaming",
            PluginCategory::Engine,
            &[],
        ),
        mk(
            "engine.networking",
            "Multiplayer Replication",
            PluginCategory::Runtime,
            &[],
        ),
        mk(
            "gameplay.character",
            "Character Controller",
            PluginCategory::Gameplay,
            &["engine.physics"],
        ),
        mk(
            "gameplay.health",
            "Health & Damage",
            PluginCategory::Gameplay,
            &[],
        ),
        mk(
            "gameplay.combat",
            "Combat System",
            PluginCategory::Gameplay,
            &["gameplay.health"],
        ),
        mk(
            "gameplay.weapons",
            "Ranged Weapons",
            PluginCategory::Gameplay,
            &["gameplay.health"],
        ),
        mk(
            "gameplay.inventory",
            "Inventory & Items",
            PluginCategory::Gameplay,
            &[],
        ),
        mk(
            "gameplay.quests",
            "Quests & Dialogue",
            PluginCategory::Gameplay,
            &[],
        ),
        mk(
            "gameplay.vehicles",
            "Vehicle Physics",
            PluginCategory::Gameplay,
            &["engine.physics"],
        ),
        mk(
            "genre.survival_horror",
            "Survival Horror Kit",
            PluginCategory::GameFramework,
            &[
                "gameplay.character",
                "gameplay.inventory",
                "gameplay.health",
            ],
        ),
        mk(
            "official.prerendered_bg",
            "Pre-Rendered Backgrounds",
            PluginCategory::RenderingBackend,
            &["engine.render"],
        ),
    ]
}

/// Resolves a `ProjectCompositionSpec` into a verified topological plugin load plan (excluding unused modules!).
pub fn resolve_project_composition(
    spec: &ProjectCompositionSpec,
) -> Result<ResolutionPlan, String> {
    let catalog = builtin_plugin_catalog();
    let normalize_id = |raw: &str| -> String {
        match raw {
            "plugin.survival_horror" => "genre.survival_horror".into(),
            "plugin.prerendered_bg" => "official.prerendered_bg".into(),
            other => other.into(),
        }
    };
    let mut wanted: Vec<String> = spec
        .enabled_plugins
        .iter()
        .map(|s| normalize_id(s))
        .collect();
    for fw in &spec.frameworks {
        for p in fw.default_plugins() {
            if !wanted.iter().any(|x| x == p) {
                wanted.push(p.to_string());
            }
        }
    }
    // Recursively pull transitive required dependencies from catalog
    let mut idx = 0;
    while idx < wanted.len() {
        let cur = wanted[idx].clone();
        if let Some(desc) = catalog.iter().find(|d| d.id == cur) {
            for dep in &desc.dependencies {
                if !dep.optional && !wanted.iter().any(|x| x == &dep.plugin_id) {
                    wanted.push(dep.plugin_id.clone());
                }
            }
        }
        idx += 1;
    }
    let selected: Vec<PluginDescriptor> = catalog
        .into_iter()
        .filter(|d| wanted.iter().any(|w| w == &d.id))
        .collect();
    resolve_plugins(&selected, SemVer::new(0, 1, 0), &spec.target_platform)
}

/// §39: 3 Mandatory Independent Demonstrative Project Compositions.
pub fn prototype_a_minimal_physics_sandbox() -> ProjectCompositionSpec {
    ProjectCompositionSpec {
        project_name: "MinimalPhysicsSandbox".into(),
        template: ProjectTemplateKind::PhysicsSimulation,
        frameworks: vec![],
        enabled_plugins: vec![
            "engine.render".into(),
            "engine.physics".into(),
            "engine.ui".into(),
        ],
        headless: false,
        target_platform: "windows".into(),
    }
}

pub fn prototype_b_action_gameplay() -> ProjectCompositionSpec {
    ProjectCompositionSpec {
        project_name: "ActionGameplayPrototype".into(),
        template: ProjectTemplateKind::ActionRpg,
        frameworks: vec![GameFrameworkKind::ActionRpg],
        enabled_plugins: vec![
            "engine.render".into(),
            "engine.animation".into(),
            "engine.ui".into(),
        ],
        headless: false,
        target_platform: "windows".into(),
    }
}

pub fn prototype_c_driving_prototype() -> ProjectCompositionSpec {
    ProjectCompositionSpec {
        project_name: "DrivingPrototype".into(),
        template: ProjectTemplateKind::Racing,
        frameworks: vec![GameFrameworkKind::Racing],
        enabled_plugins: vec!["engine.render".into(), "engine.world_streaming".into()],
        headless: false,
        target_platform: "windows".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_three_independent_prototypes_exclude_unused_modules() {
        // Progetto A: Minimal Physics Sandbox has NO combat, NO inventory, NO quests, NO vehicles
        let plan_a = resolve_project_composition(&prototype_a_minimal_physics_sandbox()).unwrap();
        assert!(plan_a.load_order.contains(&"engine.physics".to_string()));
        assert!(!plan_a.load_order.contains(&"gameplay.combat".to_string()));
        assert!(!plan_a.load_order.contains(&"gameplay.vehicles".to_string()));
        assert!(!plan_a
            .load_order
            .contains(&"gameplay.inventory".to_string()));

        // Progetto B: Action Gameplay includes combat + health + inventory, NO vehicles
        let plan_b = resolve_project_composition(&prototype_b_action_gameplay()).unwrap();
        assert!(plan_b.load_order.contains(&"gameplay.combat".to_string()));
        assert!(plan_b
            .load_order
            .contains(&"gameplay.inventory".to_string()));
        assert!(!plan_b.load_order.contains(&"gameplay.vehicles".to_string()));

        // Progetto C: Driving includes vehicles + physics + audio, NO combat/quests/inventory
        let plan_c = resolve_project_composition(&prototype_c_driving_prototype()).unwrap();
        assert!(plan_c.load_order.contains(&"gameplay.vehicles".to_string()));
        assert!(plan_c.load_order.contains(&"engine.audio".to_string()));
        assert!(!plan_c.load_order.contains(&"gameplay.combat".to_string()));
        assert!(!plan_c.load_order.contains(&"gameplay.quests".to_string()));

        // Empty Headless Project: 0 plugins loaded!
        let empty = ProjectCompositionSpec {
            project_name: "HeadlessEmpty".into(),
            template: ProjectTemplateKind::HeadlessSimulation,
            frameworks: vec![],
            enabled_plugins: vec![],
            headless: true,
            target_platform: "linux".into(),
        };
        let plan_empty = resolve_project_composition(&empty).unwrap();
        assert!(plan_empty.load_order.is_empty());
    }
}
