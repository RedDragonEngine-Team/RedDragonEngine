//! Example Genre Plugin: Survival Horror.
//! Demonstrates how genre-specific systems (Sanity, Limited Inventory, Locked Doors, Key Persistence)
//! plug cleanly into the core Engine via WordPress-style hooks without polluting `engine_core`.

pub mod inventory;
pub mod save_system;
pub mod weapons;

use engine_core::hooks::core_hooks;
use engine_core::plugin::{EnginePlugin, PluginManifest};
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
            max_inventory_slots: 6,
            inventory: vec!["Flashlight".into(), "OldKey".into()],
        }
    }
}

#[derive(Default)]
pub struct SurvivalHorrorPlugin {
    pub state: SurvivalHorrorState,
}


impl EnginePlugin for SurvivalHorrorPlugin {
    fn manifest(&self) -> PluginManifest {
        let mut m = PluginManifest::simple(
            "genre.survival_horror",
            "Survival Horror Gameplay Kit",
            "0.2.0",
            "Engine Examples",
            "Limited slot inventory, sanity meter, locked doors, and item persistence built on core hooks.",
            "Genre Kit",
        );
        m.icon = "🔦".into();
        m.tags = vec!["horror".into(), "inventory".into(), "sanity".into()];
        m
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

    fn on_load(&mut self, ctx: &EngineContext) -> anyhow::Result<()> {
        let logger = ctx.logger.clone();
        let persistence = ctx.persistence.clone();
        ctx.hooks.add_action("horror.pickup_item", 10, "survival_horror", move |_, payload| {
            if let (Some(level), Some(item)) = (
                payload.get("level").and_then(|v| v.as_str()),
                payload.get("item").and_then(|v| v.as_str()),
            ) {
                persistence.write().mark_collected(level, item);
                logger.info("SurvivalHorror", format!("Collected '{}' in '{}' (persisted)", item, level));
            }
        });

        let logger2 = ctx.logger.clone();
        ctx.hooks.add_action(core_hooks::PHYSICS_IMPACT, 15, "survival_horror_tension", move |_, payload| {
            logger2.debug("SurvivalHorror", format!("Impact detected in horror zone: {}", payload));
        });

        ctx.hooks.do_action(
            "horror.plugin_ready",
            "plugin_survival_horror",
            &json!({ "slots": self.state.max_inventory_slots }),
        );
        Ok(())
    }
}
