//! Genre Plugin: Survival Horror (`plugin_survival_horror`).
//! Encapsulates genre-specific systems (Sanity, Remake Limited-Slot Inventory & UI, Locked Doors,
//! Save Stations, Lore Notes, Key Persistence) cleanly inside an isolated optional plugin crate
//! with strict zero-cost runtime disable/unload isolation.

pub mod inventory;
pub mod save_system;
pub mod ui;
pub mod weapons;

use engine_core::actor_class::{ClassCategory, ClassDef};
use engine_core::hooks::core_hooks;
use engine_core::plugin::{
    EnginePlugin, PluginBpNodeDescriptor, PluginComponentSchema, PluginEditorExtension,
    PluginManifest,
};
use engine_core::EngineContext;
pub use inventory::{
    HealthStatus, InventoryItem, LoreFile, RemakeFocusZone, RemakeInventory, RemakeInventoryAction,
    RemakeItemKind, RemakeNavKey, RemakeTab,
};
pub use save_system::{
    HorrorGameOptions, HorrorQualityPreset, HorrorSaveBank, HorrorSaveSlot, WindowDisplayMode,
    MAX_SAVE_SLOTS,
};
use serde::{Deserialize, Serialize};
use serde_json::json;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SurvivalHorrorState {
    pub sanity: f32,
    pub max_inventory_slots: usize,
    pub inventory: Vec<String>,
}

impl Default for SurvivalHorrorState {
    fn default() -> Self {
        Self {
            sanity: 100.0,
            max_inventory_slots: 8,
            inventory: vec!["Flashlight".into(), "OldKey".into()],
        }
    }
}

#[derive(Default)]
pub struct SurvivalHorrorPlugin {
    pub state: SurvivalHorrorState,
}

impl SurvivalHorrorPlugin {
    pub fn new() -> Self {
        Self::default()
    }
}

impl EnginePlugin for SurvivalHorrorPlugin {
    fn manifest(&self) -> PluginManifest {
        let mut m = PluginManifest::simple(
            "genre.survival_horror",
            "Survival Horror Gameplay Kit",
            "0.2.0",
            "RedDragonEngine",
            "Limited slot inventory, ECG status monitor, sanity meter, locked doors, save stations, and item persistence.",
            "Genre Kit",
        );
        m.icon = "🔦".into();
        m.capabilities_provided = vec![
            "cap.horror_inventory".into(),
            "cap.sanity".into(),
            "cap.save_station".into(),
        ];
        m.tags = vec!["horror".into(), "inventory".into(), "sanity".into()];
        m.owned_hook_tags = vec!["survival_horror".into(), "survival_horror_tension".into()];
        m
    }

    fn provided_classes(&self) -> Vec<ClassDef> {
        vec![
            ClassDef::new(
                "BP_HorrorSaveStation",
                Some("Actor"),
                ClassCategory::Plugin,
                "Save station consuming an inventory token to persist progress.",
            ),
            ClassDef::new(
                "BP_HorrorLockedDoor",
                Some("Actor"),
                ClassCategory::Plugin,
                "Key-gated locked door managed by the Survival Horror plugin.",
            ),
        ]
    }

    fn provided_components(&self) -> Vec<PluginComponentSchema> {
        vec![PluginComponentSchema {
            component_key: "SurvivalHorrorItem".into(),
            display_name: "Survival Horror Pickup".into(),
            default_json: json!({ "item_kind": "GreenHerb", "quantity": 1 }),
            persistent: true,
        }]
    }

    fn provided_blueprint_nodes(&self) -> Vec<PluginBpNodeDescriptor> {
        vec![
            PluginBpNodeDescriptor {
                node_id: "horror.pickup_item".into(),
                display_name: "Horror: Persist Collected Item".into(),
                category: "Plugin | Survival Horror".into(),
                hook_action: "horror.pickup_item".into(),
                is_pure: false,
                inputs: vec![
                    ("level".into(), "String".into()),
                    ("item".into(), "String".into()),
                ],
                outputs: vec![],
            },
            PluginBpNodeDescriptor {
                node_id: "horror.trigger_scare".into(),
                display_name: "Horror: Trigger Tension Scare".into(),
                category: "Plugin | Survival Horror".into(),
                hook_action: "horror.TriggerScare".into(),
                is_pure: false,
                inputs: vec![("intensity".into(), "Float".into())],
                outputs: vec![],
            },
        ]
    }

    fn provided_editor_extensions(&self) -> Vec<PluginEditorExtension> {
        vec![PluginEditorExtension {
            panel_id: "plugin.survival_horror.inventory_preview".into(),
            menu_path: "Window/Plugins/Survival Horror Inventory".into(),
            title: "Survival Horror Inventory Kit".into(),
            icon: "🔦".into(),
        }]
    }

    fn config(&self) -> serde_json::Value {
        json!({
            "sanity": self.state.sanity,
            "max_inventory_slots": self.state.max_inventory_slots,
            "inventory": self.state.inventory
        })
    }

    fn apply_config(&mut self, cfg: &serde_json::Value) {
        if let Some(s) = cfg.get("sanity").and_then(|v| v.as_f64()) {
            self.state.sanity = (s as f32).clamp(0.0, 100.0);
        }
        if let Some(slots) = cfg.get("max_inventory_slots").and_then(|v| v.as_u64()) {
            self.state.max_inventory_slots = (slots as usize).clamp(1, 24);
        }
    }

    fn on_load(&mut self, _ctx: &EngineContext) -> anyhow::Result<()> {
        Ok(())
    }

    fn on_enable(&mut self, ctx: &EngineContext) {
        let logger = ctx.logger.clone();
        let persistence = ctx.persistence.clone();
        ctx.hooks.add_action(
            "horror.pickup_item",
            10,
            "genre.survival_horror:pickup",
            move |_, payload| {
                if let (Some(level), Some(item)) = (
                    payload.get("level").and_then(|v| v.as_str()),
                    payload.get("item").and_then(|v| v.as_str()),
                ) {
                    persistence.write().mark_collected(level, item);
                    logger.info(
                        "SurvivalHorror",
                        format!("Collected '{}' in '{}' (persisted)", item, level),
                    );
                }
            },
        );

        let logger2 = ctx.logger.clone();
        ctx.hooks.add_action(
            core_hooks::PHYSICS_IMPACT,
            15,
            "genre.survival_horror:tension",
            move |_, payload| {
                logger2.debug(
                    "SurvivalHorror",
                    format!("Impact detected in horror zone: {}", payload),
                );
            },
        );

        if ctx.hooks.has_action_listeners("horror.plugin_ready") {
            ctx.hooks.do_action(
                "horror.plugin_ready",
                "genre.survival_horror",
                &json!({ "slots": self.state.max_inventory_slots }),
            );
        }
    }

    fn on_disable(&mut self, ctx: &EngineContext) {
        ctx.hooks.remove_all_by_tag("genre.survival_horror");
    }
}
