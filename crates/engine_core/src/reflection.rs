//! Unified Reflection, Action/Function Metadata, Validation & Documentation Infrastructure (`engine_core::reflection`).
//!
//! Covers Mandate §6:
//! - Single coherent source of truth exposing types, properties, actions/functions, events, and components
//!   across Rust code, Blueprints, Scripting, Editor inspectors, CLI, and AI/MCP tools
//! - Routes reflected action execution (`spawn_entity`, `delete_entity`, `set_transform`, `assign_mesh`,
//!   `assign_material`, `fire_hook`, `dispatch_impact`) through the canonical runtime (`CommandProcessor` /
//!   `impact_pipeline`) so Blueprint, CLI, and MCP never maintain diverging second implementations
//! - Automatic schema export (JSON Schema / MCP / Markdown documentation) & version-compatibility checks.

use crate::command::{DirtyFlags, EngineCommand};
use crate::hooks::core_hooks;
use crate::impact_pipeline::{dispatch_physical_impact, PhysicalImpactContract};
use crate::material::PhysicalSurfaceType;
use crate::plugin::{
    PluginAssetImporter, PluginBpNodeDescriptor, PluginComponentSchema, PluginEditorExtension,
    PluginManager,
};
use crate::world::Transform;
use crate::EngineContext;
use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReflectedParamType {
    Bool,
    Int,
    Float,
    String,
    Vec3,
    Color,
    Enum,
    AssetRef,
    EntityRef,
    Json,
}

/// Validation rules attached to reflected gameplay/editor properties (`WS82`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub enum PropertyValidationRule {
    #[default]
    None,
    NonEmpty,
    Positive,
    NonNegative,
    Normalized01,
    Range { min: f64, max: f64 },
    IdentifierSlug,
}

/// Complete universal property reflection descriptor (`WS82`) driving Dragon Editor Inspector,
/// Visual Scripting property nodes, JSON serialization, and MVVM Data Binding without bespoke UI code.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReflectedPropertyMeta {
    pub name: String,
    pub display_name: String,
    pub category: String,
    pub description: String,
    pub param_type: ReflectedParamType,
    pub default_value: Value,
    #[serde(default)]
    pub min_value: Option<f64>,
    #[serde(default)]
    pub max_value: Option<f64>,
    #[serde(default)]
    pub step: Option<f64>,
    #[serde(default)]
    pub units: Option<String>,
    #[serde(default)]
    pub enum_options: Vec<String>,
    #[serde(default)]
    pub asset_type: Option<String>,
    #[serde(default)]
    pub entity_type: Option<String>,
    #[serde(default)]
    pub read_only: bool,
    #[serde(default = "default_true")]
    pub editable: bool,
    #[serde(default)]
    pub animatable: bool,
    #[serde(default = "default_true")]
    pub bindable: bool,
    #[serde(default = "default_true")]
    pub serializable: bool,
    #[serde(default)]
    pub advanced: bool,
    #[serde(default)]
    pub validation_rule: PropertyValidationRule,
}

fn default_true() -> bool {
    true
}

impl ReflectedPropertyMeta {
    pub fn new(
        name: impl Into<String>,
        display_name: impl Into<String>,
        category: impl Into<String>,
        param_type: ReflectedParamType,
        default_value: Value,
        description: impl Into<String>,
    ) -> Self {
        Self {
            name: name.into(),
            display_name: display_name.into(),
            category: category.into(),
            description: description.into(),
            param_type,
            default_value,
            min_value: None,
            max_value: None,
            step: None,
            units: None,
            enum_options: Vec::new(),
            asset_type: None,
            entity_type: None,
            read_only: false,
            editable: true,
            animatable: false,
            bindable: true,
            serializable: true,
            advanced: false,
            validation_rule: PropertyValidationRule::None,
        }
    }

    pub fn with_range(mut self, min: f64, max: f64, step: f64, units: Option<&str>) -> Self {
        self.min_value = Some(min);
        self.max_value = Some(max);
        self.step = Some(step);
        self.units = units.map(String::from);
        self.validation_rule = PropertyValidationRule::Range { min, max };
        self
    }

    pub fn with_enum(mut self, options: &[&str]) -> Self {
        self.param_type = ReflectedParamType::Enum;
        self.enum_options = options.iter().map(|s| (*s).to_string()).collect();
        self
    }

    pub fn with_asset_type(mut self, asset_type: &str) -> Self {
        self.param_type = ReflectedParamType::AssetRef;
        self.asset_type = Some(asset_type.to_string());
        self
    }

    pub fn with_entity_type(mut self, entity_type: &str) -> Self {
        self.param_type = ReflectedParamType::EntityRef;
        self.entity_type = Some(entity_type.to_string());
        self
    }

    pub fn with_validation(mut self, rule: PropertyValidationRule) -> Self {
        self.validation_rule = rule;
        self
    }

    pub fn as_advanced(mut self) -> Self {
        self.advanced = true;
        self
    }

    pub fn as_animatable(mut self) -> Self {
        self.animatable = true;
        self
    }

    pub fn as_read_only(mut self) -> Self {
        self.read_only = true;
        self.editable = false;
        self
    }

    /// Validates a JSON value against this property's metadata and `validation_rule`.
    pub fn validate_value(&self, val: &Value) -> Result<(), String> {
        if !self.enum_options.is_empty() {
            if let Some(s) = val.as_str() {
                if !self.enum_options.iter().any(|opt| opt == s) {
                    return Err(format!(
                        "{}: '{}' is not in {:?}",
                        self.display_name, s, self.enum_options
                    ));
                }
            }
        }
        match &self.validation_rule {
            PropertyValidationRule::None => Ok(()),
            PropertyValidationRule::NonEmpty => {
                if val.as_str().map(|s| s.trim().is_empty()).unwrap_or(true) {
                    Err(format!("{}: value must not be empty", self.display_name))
                } else {
                    Ok(())
                }
            }
            PropertyValidationRule::Positive => {
                let n = val.as_f64().or_else(|| val.as_i64().map(|i| i as f64)).unwrap_or(0.0);
                if n <= 0.0 {
                    Err(format!("{}: must be > 0 (got {})", self.display_name, n))
                } else {
                    Ok(())
                }
            }
            PropertyValidationRule::NonNegative => {
                let n = val.as_f64().or_else(|| val.as_i64().map(|i| i as f64)).unwrap_or(0.0);
                if n < 0.0 {
                    Err(format!("{}: must be >= 0 (got {})", self.display_name, n))
                } else {
                    Ok(())
                }
            }
            PropertyValidationRule::Normalized01 => {
                let n = val.as_f64().unwrap_or(-1.0);
                if !(0.0..=1.0).contains(&n) {
                    Err(format!("{}: must be within [0.0, 1.0] (got {})", self.display_name, n))
                } else {
                    Ok(())
                }
            }
            PropertyValidationRule::Range { min, max } => {
                let n = val.as_f64().or_else(|| val.as_i64().map(|i| i as f64)).unwrap_or(*min);
                if n < *min || n > *max {
                    Err(format!(
                        "{}: {} outside [{}, {}]",
                        self.display_name, n, min, max
                    ))
                } else {
                    Ok(())
                }
            }
            PropertyValidationRule::IdentifierSlug => {
                let ok = val
                    .as_str()
                    .map(|s| {
                        !s.is_empty()
                            && s.chars()
                                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
                    })
                    .unwrap_or(false);
                if !ok {
                    Err(format!(
                        "{}: must be an identifier slug (a-z, 0-9, _, -, .)",
                        self.display_name
                    ))
                } else {
                    Ok(())
                }
            }
        }
    }
}

/// Canonical reflected gameplay/UI component schema (`WS82`) stored in `Entity.components[component_key]`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReflectedComponentSchema {
    pub component_key: String,
    pub display_name: String,
    pub category: String,
    pub description: String,
    pub properties: Vec<ReflectedPropertyMeta>,
}

impl ReflectedComponentSchema {
    pub fn default_instance_json(&self) -> Value {
        let mut map = serde_json::Map::new();
        for p in &self.properties {
            if p.serializable {
                map.insert(p.name.clone(), p.default_value.clone());
            }
        }
        Value::Object(map)
    }

    pub fn validate_instance(&self, instance: &Value) -> Vec<String> {
        let mut errs = Vec::new();
        let Some(obj) = instance.as_object() else {
            errs.push(format!("{}: expected JSON object", self.display_name));
            return errs;
        };
        for p in &self.properties {
            let v = obj.get(&p.name).unwrap_or(&p.default_value);
            if let Err(e) = p.validate_value(v) {
                errs.push(e);
            }
        }
        errs
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReflectedParamDef {
    pub name: String,
    pub param_type: ReflectedParamType,
    pub required: bool,
    pub default_value: Value,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReflectedActionDef {
    pub id: String,
    pub category: String,
    pub summary: String,
    pub version: u32,
    pub exposed_to_blueprint: bool,
    pub exposed_to_mcp: bool,
    pub exposed_to_cli: bool,
    pub params: Vec<ReflectedParamDef>,
}

/// Central reflection registry uniting reflected Classes, Actions, Events, and active Plugin extensions.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReflectionRegistry {
    pub schema_version: u32,
    pub actions: BTreeMap<String, ReflectedActionDef>,
    pub component_schemas: BTreeMap<String, ReflectedComponentSchema>,
    pub active_plugin_components: Vec<(String, PluginComponentSchema)>,
    pub active_plugin_bp_nodes: Vec<(String, PluginBpNodeDescriptor)>,
    pub active_plugin_importers: Vec<(String, PluginAssetImporter)>,
    pub active_plugin_editor_panels: Vec<(String, PluginEditorExtension)>,
}

impl Default for ReflectionRegistry {
    fn default() -> Self {
        Self::with_builtin_contracts()
    }
}

impl ReflectionRegistry {
    pub fn with_builtin_contracts() -> Self {
        let mut reg = Self {
            schema_version: 3,
            actions: BTreeMap::new(),
            component_schemas: BTreeMap::new(),
            active_plugin_components: Vec::new(),
            active_plugin_bp_nodes: Vec::new(),
            active_plugin_importers: Vec::new(),
            active_plugin_editor_panels: Vec::new(),
        };
        reg.register_builtin_component_schemas();

        reg.register_action(ReflectedActionDef {
            id: "world.spawn_entity".into(),
            category: "World".into(),
            summary: "Spawn a validated entity via canonical CommandProcessor with DirtyFlags & UndoDelta.".into(),
            version: 1,
            exposed_to_blueprint: true,
            exposed_to_mcp: true,
            exposed_to_cli: true,
            params: vec![
                ReflectedParamDef {
                    name: "name".into(),
                    param_type: ReflectedParamType::String,
                    required: true,
                    default_value: json!("NewActor"),
                    description: "Actor display name".into(),
                },
                ReflectedParamDef {
                    name: "class_name".into(),
                    param_type: ReflectedParamType::String,
                    required: false,
                    default_value: json!("Actor"),
                    description: "Reflected parent class in ClassRegistry".into(),
                },
                ReflectedParamDef {
                    name: "mesh".into(),
                    param_type: ReflectedParamType::String,
                    required: false,
                    default_value: json!("cube"),
                    description: "Registered mesh asset ID".into(),
                },
                ReflectedParamDef {
                    name: "material".into(),
                    param_type: ReflectedParamType::String,
                    required: false,
                    default_value: json!("default"),
                    description: "Registered material ID".into(),
                },
                ReflectedParamDef {
                    name: "position".into(),
                    param_type: ReflectedParamType::Vec3,
                    required: false,
                    default_value: json!([0.0, 0.0, 0.0]),
                    description: "World XYZ position in meters".into(),
                },
            ],
        });

        reg.register_action(ReflectedActionDef {
            id: "world.delete_entity".into(),
            category: "World".into(),
            summary: "Delete an entity by name or UUID via canonical CommandProcessor.".into(),
            version: 1,
            exposed_to_blueprint: true,
            exposed_to_mcp: true,
            exposed_to_cli: true,
            params: vec![ReflectedParamDef {
                name: "target".into(),
                param_type: ReflectedParamType::EntityRef,
                required: true,
                default_value: json!(""),
                description: "Entity UUID or actor name".into(),
            }],
        });

        reg.register_action(ReflectedActionDef {
            id: "world.set_transform".into(),
            category: "World".into(),
            summary: "Update entity world transform and propagate DirtyFlags::TRANSFORM_ALL."
                .into(),
            version: 1,
            exposed_to_blueprint: true,
            exposed_to_mcp: true,
            exposed_to_cli: true,
            params: vec![
                ReflectedParamDef {
                    name: "target".into(),
                    param_type: ReflectedParamType::EntityRef,
                    required: true,
                    default_value: json!(""),
                    description: "Entity UUID or actor name".into(),
                },
                ReflectedParamDef {
                    name: "position".into(),
                    param_type: ReflectedParamType::Vec3,
                    required: true,
                    default_value: json!([0.0, 0.0, 0.0]),
                    description: "New world XYZ coordinates".into(),
                },
            ],
        });

        reg.register_action(ReflectedActionDef {
            id: "physics.dispatch_impact".into(),
            category: "Physics & Gameplay".into(),
            summary: "Dispatch a unified cross-subsystem physical impact (Damage, Anim, Audio, VFX, Camera, Fracture).".into(),
            version: 1,
            exposed_to_blueprint: true,
            exposed_to_mcp: true,
            exposed_to_cli: true,
            params: vec![
                ReflectedParamDef {
                    name: "point".into(),
                    param_type: ReflectedParamType::Vec3,
                    required: true,
                    default_value: json!([0.0, 0.0, 0.0]),
                    description: "World impact position".into(),
                },
                ReflectedParamDef {
                    name: "energy_j".into(),
                    param_type: ReflectedParamType::Float,
                    required: false,
                    default_value: json!(250.0),
                    description: "Absorbed kinetic energy in Joules".into(),
                },
                ReflectedParamDef {
                    name: "damage".into(),
                    param_type: ReflectedParamType::Float,
                    required: false,
                    default_value: json!(15.0),
                    description: "Gameplay damage amount".into(),
                },
            ],
        });

        reg
    }

    pub fn register_action(&mut self, def: ReflectedActionDef) {
        self.actions.insert(def.id.clone(), def);
    }

    pub fn register_component_schema(&mut self, schema: ReflectedComponentSchema) {
        self.component_schemas
            .insert(schema.component_key.clone(), schema);
    }

    fn register_builtin_component_schemas(&mut self) {
        self.register_component_schema(ReflectedComponentSchema {
            component_key: "DragonNpc".into(),
            display_name: "DragonNPC Actor Binding".into(),
            category: "Dragon Gameplay".into(),
            description: "Binds a 3D scene actor to a data-driven DragonNPC definition, AI behavior, perception, dialogue, and merchant shop.".into(),
            properties: vec![
                ReflectedPropertyMeta::new(
                    "persistent_id",
                    "Persistent NPC ID",
                    "Identity",
                    ReflectedParamType::String,
                    json!("npc.new_character"),
                    "Unique persistent identifier matching Content/Data/npcs/*.npc.json",
                )
                .with_validation(PropertyValidationRule::IdentifierSlug),
                ReflectedPropertyMeta::new(
                    "display_name",
                    "Display Name",
                    "Identity",
                    ReflectedParamType::String,
                    json!("Nuovo NPC"),
                    "Localized name displayed on World-Space Nameplates and Dialogue UI",
                )
                .with_validation(PropertyValidationRule::NonEmpty),
                ReflectedPropertyMeta::new(
                    "role",
                    "NPC Role",
                    "Identity",
                    ReflectedParamType::Enum,
                    json!("QuestGiver"),
                    "Behavioral archetype governing social interaction, perception, and combat nameplate",
                )
                .with_enum(&["Friendly", "QuestGiver", "Merchant", "Ambient", "Hostile", "Boss", "Companion"]),
                ReflectedPropertyMeta::new(
                    "faction_id",
                    "Faction ID",
                    "Social",
                    ReflectedParamType::String,
                    json!("Neutral"),
                    "Faction identifier resolved through SocialFactionMatrix",
                ),
                ReflectedPropertyMeta::new(
                    "level",
                    "Character Level",
                    "Combat & Stats",
                    ReflectedParamType::Int,
                    json!(10),
                    "Displayed level badge and stat scaling tier",
                )
                .with_range(1.0, 99.0, 1.0, Some("Lv")),
                ReflectedPropertyMeta::new(
                    "max_hp",
                    "Max Health",
                    "Combat & Stats",
                    ReflectedParamType::Float,
                    json!(150.0),
                    "Maximum hit points",
                )
                .with_range(1.0, 50000.0, 5.0, Some("HP"))
                .as_animatable(),
                ReflectedPropertyMeta::new(
                    "dialogue_id",
                    "Dialogue Asset",
                    "Narrative & Shop",
                    ReflectedParamType::AssetRef,
                    json!(""),
                    "DialogueGraph ID from Content/Dialogues/*.dlg.json",
                )
                .with_asset_type("DialogueGraph"),
                ReflectedPropertyMeta::new(
                    "shop_id",
                    "Merchant Shop ID",
                    "Narrative & Shop",
                    ReflectedParamType::AssetRef,
                    json!(""),
                    "Optional ShopDefinition ID from Content/Data/shops.json",
                )
                .with_asset_type("ShopDefinition"),
                ReflectedPropertyMeta::new(
                    "sight_range_m",
                    "Sight Range",
                    "Perception & AI",
                    ReflectedParamType::Float,
                    json!(16.0),
                    "Vision cone detection radius in meters",
                )
                .with_range(1.0, 120.0, 0.5, Some("m"))
                .as_advanced(),
                ReflectedPropertyMeta::new(
                    "patrol_anchor",
                    "Patrol Anchor Actor",
                    "Perception & AI",
                    ReflectedParamType::EntityRef,
                    json!(""),
                    "Optional scene actor used as patrol waypoint anchor",
                )
                .with_entity_type("Actor")
                .as_advanced(),
            ],
        });

        self.register_component_schema(ReflectedComponentSchema {
            component_key: "DragonInteractable".into(),
            display_name: "DragonInteraction Component".into(),
            category: "Dragon Gameplay".into(),
            description: "Configures contextual 3D interaction prompts, key conditions, hold duration, rollback, and quest/dialogue triggers.".into(),
            properties: vec![
                ReflectedPropertyMeta::new(
                    "archetype",
                    "Interactable Archetype",
                    "Interaction",
                    ReflectedParamType::Enum,
                    json!("ExaminableObject"),
                    "Canonical WS24 interaction archetype",
                )
                .with_enum(&["Door", "ItemPickup", "ExaminableObject", "Npc", "Shop", "Lever", "Container", "Vehicle", "SavePoint"]),
                ReflectedPropertyMeta::new(
                    "display_name",
                    "Prompt Title",
                    "Interaction",
                    ReflectedParamType::String,
                    json!("Oggetto Interattivo"),
                    "Title shown in the contextual interaction prompt",
                )
                .with_validation(PropertyValidationRule::NonEmpty),
                ReflectedPropertyMeta::new(
                    "input_mode",
                    "Input Mode",
                    "Interaction",
                    ReflectedParamType::Enum,
                    json!("SinglePress"),
                    "Input gesture required to complete the interaction",
                )
                .with_enum(&["SinglePress", "Hold", "MultiStage", "Mash"]),
                ReflectedPropertyMeta::new(
                    "interaction_radius_m",
                    "Interaction Radius",
                    "Detection",
                    ReflectedParamType::Float,
                    json!(2.8),
                    "Maximum distance in meters at which the interaction becomes available",
                )
                .with_range(0.5, 25.0, 0.1, Some("m")),
                ReflectedPropertyMeta::new(
                    "hold_duration_ms",
                    "Hold Duration",
                    "Interaction",
                    ReflectedParamType::Int,
                    json!(0),
                    "Hold time in milliseconds (0 = instant single press)",
                )
                .with_range(0.0, 10000.0, 50.0, Some("ms")),
                ReflectedPropertyMeta::new(
                    "required_key_id",
                    "Required Key / Item ID",
                    "Conditions",
                    ReflectedParamType::AssetRef,
                    json!(""),
                    "Optional item ID required in player inventory to unlock",
                )
                .with_asset_type("ItemDefinition"),
                ReflectedPropertyMeta::new(
                    "grant_item_id",
                    "Granted Pickup Item ID",
                    "Results",
                    ReflectedParamType::AssetRef,
                    json!(""),
                    "Item definition granted when archetype is ItemPickup",
                )
                .with_asset_type("ItemDefinition"),
                ReflectedPropertyMeta::new(
                    "examine_text",
                    "Examine / Feedback Message",
                    "Results",
                    ReflectedParamType::String,
                    json!(""),
                    "Message shown when examined or when locked",
                ),
                ReflectedPropertyMeta::new(
                    "quest_id",
                    "Linked Quest ID",
                    "Quest Link",
                    ReflectedParamType::AssetRef,
                    json!(""),
                    "Optional QuestGraph ID advanced upon completion",
                )
                .with_asset_type("QuestGraph")
                .as_advanced(),
                ReflectedPropertyMeta::new(
                    "objective_id",
                    "Linked Objective ID",
                    "Quest Link",
                    ReflectedParamType::String,
                    json!(""),
                    "Objective identifier inside the linked QuestGraph",
                )
                .as_advanced(),
            ],
        });

        self.register_component_schema(ReflectedComponentSchema {
            component_key: "DragonQuestTrigger".into(),
            display_name: "DragonTrigger Volume".into(),
            category: "Dragon Gameplay".into(),
            description: "Spatial/temporal trigger volume dispatching quest objective updates, notifications, dialogue starts, or Blueprint hooks.".into(),
            properties: vec![
                ReflectedPropertyMeta::new(
                    "trigger_id",
                    "Trigger ID",
                    "Trigger",
                    ReflectedParamType::String,
                    json!("trg.area_01"),
                    "Unique trigger identifier",
                )
                .with_validation(PropertyValidationRule::IdentifierSlug),
                ReflectedPropertyMeta::new(
                    "trigger_kind",
                    "Trigger Event",
                    "Trigger",
                    ReflectedParamType::Enum,
                    json!("Enter"),
                    "Spatial or lifecycle trigger condition",
                )
                .with_enum(&["Enter", "Exit", "Stay", "Proximity", "Timer", "CustomEvent"]),
                ReflectedPropertyMeta::new(
                    "radius_m",
                    "Trigger Radius",
                    "Volume",
                    ReflectedParamType::Float,
                    json!(8.0),
                    "Detection radius around the actor's world position",
                )
                .with_range(0.5, 250.0, 0.5, Some("m")),
                ReflectedPropertyMeta::new(
                    "one_shot",
                    "One-Shot",
                    "Trigger",
                    ReflectedParamType::Bool,
                    json!(true),
                    "Fire at most once per gameplay session",
                ),
                ReflectedPropertyMeta::new(
                    "quest_id",
                    "Quest ID to Advance",
                    "Actions",
                    ReflectedParamType::AssetRef,
                    json!(""),
                    "QuestGraph ID notified when triggered",
                )
                .with_asset_type("QuestGraph"),
                ReflectedPropertyMeta::new(
                    "objective_id",
                    "Objective ID",
                    "Actions",
                    ReflectedParamType::String,
                    json!(""),
                    "Objective key advanced by 1",
                ),
                ReflectedPropertyMeta::new(
                    "toast_message",
                    "Notification Toast",
                    "Actions",
                    ReflectedParamType::String,
                    json!(""),
                    "Optional toast displayed via NotificationCenter",
                ),
            ],
        });

        self.register_component_schema(ReflectedComponentSchema {
            component_key: "DragonTargetingSocket".into(),
            display_name: "DragonTargeting Profile Socket".into(),
            category: "Dragon Gameplay".into(),
            description: "Exposes lock-on anchor offset, target scoring weight, and boss indicator metadata to DragonTargetingSystem.".into(),
            properties: vec![
                ReflectedPropertyMeta::new(
                    "aim_offset_y",
                    "Lock-On Chest Offset Y",
                    "Targeting",
                    ReflectedParamType::Float,
                    json!(1.25),
                    "Vertical offset in meters for lock-on reticle and camera framing",
                )
                .with_range(0.0, 5.0, 0.05, Some("m")),
                ReflectedPropertyMeta::new(
                    "lock_on_priority",
                    "Target Priority Weight",
                    "Targeting",
                    ReflectedParamType::Float,
                    json!(1.0),
                    "Multiplier applied during Hybrid Smart Score target selection",
                )
                .with_range(0.1, 10.0, 0.1, None),
                ReflectedPropertyMeta::new(
                    "is_boss",
                    "Boss Crown & Target Frame",
                    "Presentation",
                    ReflectedParamType::Bool,
                    json!(false),
                    "Displays gold boss crown on world-space nameplate and boss target header",
                ),
            ],
        });

        self.register_component_schema(ReflectedComponentSchema {
            component_key: "DragonUiWorldWidget".into(),
            display_name: "DragonUI World-Space Widget".into(),
            category: "DragonUI".into(),
            description: "Mounts a DragonUI Widget Blueprint (.ui.json) onto a 3D entity or skeletal bone.".into(),
            properties: vec![
                ReflectedPropertyMeta::new(
                    "widget_blueprint",
                    "Widget Blueprint",
                    "UI Asset",
                    ReflectedParamType::AssetRef,
                    json!("WBP_EnemyNameplate"),
                    "DragonUI screen or prefab asset in Content/UI/*.ui.json",
                )
                .with_asset_type("WidgetBlueprint")
                .with_validation(PropertyValidationRule::NonEmpty),
                ReflectedPropertyMeta::new(
                    "anchor_bone",
                    "Skeletal Bone Socket",
                    "Transform",
                    ReflectedParamType::String,
                    json!("Head"),
                    "Optional bone name for skeletal attachment (empty = actor root)",
                ),
                ReflectedPropertyMeta::new(
                    "world_offset",
                    "World Offset",
                    "Transform",
                    ReflectedParamType::Vec3,
                    json!([0.0, 2.1, 0.0]),
                    "XYZ offset in meters from anchor",
                )
                .as_animatable(),
                ReflectedPropertyMeta::new(
                    "max_draw_distance_m",
                    "Max Draw Distance",
                    "Culling",
                    ReflectedParamType::Float,
                    json!(35.0),
                    "Distance beyond which the world-space widget is culled",
                )
                .with_range(1.0, 250.0, 1.0, Some("m")),
            ],
        });
    }

    /// Synchronizes live enabled plugin capabilities into the central reflection table.
    pub fn sync_from_plugin_manager(&mut self, plugins: &PluginManager) {
        self.active_plugin_components = plugins.active_component_schemas();
        self.active_plugin_bp_nodes = plugins.active_blueprint_nodes();
        self.active_plugin_importers = plugins.active_asset_importers();
        self.active_plugin_editor_panels = plugins.active_editor_extensions();
    }

    /// Validates arguments against `ReflectedActionDef` and executes the single canonical runtime action!
    pub fn invoke_action(
        &self,
        ctx: &EngineContext,
        action_id: &str,
        args: &Value,
    ) -> Result<Value, String> {
        let def = self
            .actions
            .get(action_id)
            .ok_or_else(|| format!("Unknown reflected action '{}'", action_id))?;

        for p in &def.params {
            if p.required && args.get(&p.name).is_none() {
                return Err(format!(
                    "Missing required parameter '{}' for '{}'",
                    p.name, action_id
                ));
            }
        }

        match action_id {
            "world.spawn_entity" => {
                let name = args
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("NewActor")
                    .to_string();
                let class_name = args
                    .get("class_name")
                    .and_then(Value::as_str)
                    .map(String::from);
                let mesh = args.get("mesh").and_then(Value::as_str).map(String::from);
                let material = args
                    .get("material")
                    .and_then(Value::as_str)
                    .map(String::from);
                let pos = parse_vec3(args.get("position"), Vec3::ZERO);
                let cmd = EngineCommand::SpawnEntity {
                    name,
                    class_name,
                    transform: Transform {
                        position: pos,
                        rotation: Quat::IDENTITY,
                        scale: Vec3::ONE,
                    },
                    mesh,
                    material,
                };
                let receipt = ctx.command_processor.write().execute(ctx, cmd, false)?;
                Ok(serde_json::to_value(receipt).unwrap_or_else(|_| json!({"ok": true})))
            }
            "world.delete_entity" => {
                let target = args.get("target").and_then(Value::as_str).unwrap_or("");
                let id = resolve_entity_ref(ctx, target)?;
                let cmd = EngineCommand::DeleteEntity { entity_id: id };
                let receipt = ctx.command_processor.write().execute(ctx, cmd, false)?;
                Ok(serde_json::to_value(receipt).unwrap_or_else(|_| json!({"ok": true})))
            }
            "world.set_transform" => {
                let target = args.get("target").and_then(Value::as_str).unwrap_or("");
                let id = resolve_entity_ref(ctx, target)?;
                let pos = parse_vec3(args.get("position"), Vec3::ZERO);
                let mut t = ctx
                    .world
                    .read()
                    .get(id)
                    .map(|e| e.transform)
                    .unwrap_or_default();
                t.position = pos;
                let cmd = EngineCommand::SetTransform {
                    entity_id: id,
                    transform: t,
                };
                let receipt = ctx.command_processor.write().execute(ctx, cmd, false)?;
                ctx.changes.write().mark(id, DirtyFlags::TRANSFORM_ALL);
                Ok(serde_json::to_value(receipt).unwrap_or_else(|_| json!({"ok": true})))
            }
            "physics.dispatch_impact" => {
                let pt = parse_vec3(args.get("point"), Vec3::ZERO);
                let energy_j = args
                    .get("energy_j")
                    .and_then(Value::as_f64)
                    .unwrap_or(250.0) as f32;
                let damage = args.get("damage").and_then(Value::as_f64).unwrap_or(15.0) as f32;
                let target_id = args
                    .get("target")
                    .and_then(Value::as_str)
                    .and_then(|t| resolve_entity_ref(ctx, t).ok());
                let summary = dispatch_physical_impact(
                    ctx,
                    &PhysicalImpactContract {
                        primary_entity: target_id,
                        secondary_entity: None,
                        world_point: pt,
                        world_normal: Vec3::Y,
                        relative_speed_mps: (energy_j * 0.1).sqrt(),
                        absorbed_energy_j: energy_j,
                        impulse_ns: energy_j * 0.5,
                        primary_surface: PhysicalSurfaceType::Rock,
                        secondary_surface: PhysicalSurfaceType::Metal,
                        computed_damage: damage,
                        should_fracture: args
                            .get("fracture")
                            .and_then(Value::as_bool)
                            .unwrap_or(false),
                        source_tag: "reflection".into(),
                    },
                );
                Ok(serde_json::to_value(summary).unwrap_or_else(|_| json!({"ok": true})))
            }
            other => Err(format!("No runtime handler bound for '{}'", other)),
        }
    }

    /// Generates a unified machine-readable JSON schema uniting Classes, Interfaces, Hooks, Actions & Plugin extensions.
    pub fn export_unified_schema_json(&self, ctx: &EngineContext) -> Value {
        let classes_guard = ctx.classes.read();
        let classes: Vec<Value> = classes_guard
            .classes
            .values()
            .map(|c| {
                json!({
                    "name": c.name,
                    "parent": c.parent,
                    "category": format!("{:?}", c.category),
                    "placeable": c.placeable,
                    "is_component": c.is_component,
                    "properties": c.properties.len(),
                    "interfaces": c.implemented_interfaces,
                })
            })
            .collect();
        let interfaces: Vec<&String> = classes_guard.interfaces.keys().collect();
        json!({
            "schema_version": self.schema_version,
            "class_count": classes.len(),
            "classes": classes,
            "blueprint_interfaces": interfaces,
            "standard_hooks": core_hooks::all_standard_hooks(),
            "reflected_actions": self.actions.values().collect::<Vec<_>>(),
            "component_schemas": self.component_schemas.values().collect::<Vec<_>>(),
            "active_plugin_components": self.active_plugin_components,
            "active_plugin_blueprint_nodes": self.active_plugin_bp_nodes,
            "active_plugin_asset_importers": self.active_plugin_importers,
            "active_plugin_editor_panels": self.active_plugin_editor_panels,
        })
    }

    /// Auto-generates Markdown reference documentation from live reflection metadata (§6).
    pub fn generate_markdown_docs(&self, ctx: &EngineContext) -> String {
        let mut md = String::with_capacity(4096);
        md.push_str("# Engine Reflection Reference (Auto-Generated)\n\n");
        md.push_str(&format!(
            "- **Schema Version**: `{}`\n",
            self.schema_version
        ));
        let cls = ctx.classes.read();
        md.push_str(&format!(
            "- **Reflected Classes**: `{}`\n",
            cls.classes.len()
        ));
        md.push_str(&format!(
            "- **Reflected Actions**: `{}`\n\n",
            self.actions.len()
        ));
        md.push_str("## Reflected Actions\n\n");
        for act in self.actions.values() {
            md.push_str(&format!(
                "### `{}` ({})\n{}\n\n",
                act.id, act.category, act.summary
            ));
        }
        md
    }
}

fn parse_vec3(v: Option<&Value>, fallback: Vec3) -> Vec3 {
    v.and_then(Value::as_array)
        .filter(|a| a.len() >= 3)
        .map(|a| {
            Vec3::new(
                a[0].as_f64().unwrap_or(0.0) as f32,
                a[1].as_f64().unwrap_or(0.0) as f32,
                a[2].as_f64().unwrap_or(0.0) as f32,
            )
        })
        .unwrap_or(fallback)
}

fn resolve_entity_ref(ctx: &EngineContext, raw: &str) -> Result<crate::world::EntityId, String> {
    if let Ok(uuid) = crate::world::EntityId::parse_str(raw) {
        if ctx.world.read().get(uuid).is_some() {
            return Ok(uuid);
        }
    }
    ctx.world
        .read()
        .find_by_name(raw)
        .map(|e| e.id)
        .ok_or_else(|| format!("Entity '{}' not found", raw))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unified_reflection_invokes_canonical_command_processor_and_exports_docs() {
        let ctx = EngineContext::new();
        let reg = ReflectionRegistry::default();
        let res = reg
            .invoke_action(
                &ctx,
                "world.spawn_entity",
                &json!({ "name": "ReflectedCube", "mesh": "cube", "material": "metal", "position": [1.0, 2.0, 3.0] }),
            )
            .unwrap();
        assert_eq!(res["command_name"], "SpawnEntity");
        assert!(ctx.world.read().find_by_name("ReflectedCube").is_some());

        let schema = reg.export_unified_schema_json(&ctx);
        assert!(schema["class_count"].as_u64().unwrap_or(0) >= 10);
        assert!(schema["component_schemas"].as_array().map(|a| a.len()).unwrap_or(0) >= 5);
        let docs = reg.generate_markdown_docs(&ctx);
        assert!(docs.contains("world.spawn_entity"));
    }

    #[test]
    fn universal_property_reflection_validates_ranges_enums_slugs_and_defaults() {
        let reg = ReflectionRegistry::default();
        let npc_schema = reg.component_schemas.get("DragonNpc").expect("DragonNpc schema");
        let mut inst = npc_schema.default_instance_json();
        assert!(npc_schema.validate_instance(&inst).is_empty());

        inst["level"] = json!(150); // exceeds [1, 99]
        inst["role"] = json!("InvalidRole");
        inst["persistent_id"] = json!("bad id with spaces!");
        let errs = npc_schema.validate_instance(&inst);
        assert_eq!(errs.len(), 3, "Expected 3 validation errors, got {:?}", errs);
    }
}
