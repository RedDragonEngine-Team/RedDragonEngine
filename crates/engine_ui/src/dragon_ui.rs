//! Mandato 49 (WS03) — `DragonUI`: Canonical runtime UI facade.
//!
//! Unifies `UiTree` (UMG widgets), `RetainedUiEngine`, and `UiLayerStack`
//! behind one authoritative runtime UI controller with explicit input-focus
//! consumption queries for `DragonInput`.

use crate::dragon_ui_suite::RetainedUiEngine;
use crate::input_bridge::{UiLayerEntry, UiLayerKind, UiLayerStack};
use crate::{UiDataContext, UiDrawCommand, UiTree};

/// Canonical runtime UI manager combining widget tree, retained engine, and layer stack.
pub struct DragonUiRuntime {
    pub tree: UiTree,
    pub retained: RetainedUiEngine,
    pub layers: UiLayerStack,
    pub data: UiDataContext,
}

impl Default for DragonUiRuntime {
    fn default() -> Self {
        Self::new()
    }
}

impl DragonUiRuntime {
    pub fn new() -> Self {
        Self {
            tree: UiTree::new(),
            retained: RetainedUiEngine::new(UiTree::new()),
            layers: UiLayerStack::default(),
            data: UiDataContext::default(),
        }
    }

    /// Returns true when a modal, pause menu, inventory, or dialogue layer is active
    /// and should block gameplay movement/combat in `DragonInput`.
    pub fn blocks_gameplay_input(&self) -> bool {
        self.layers.layers.iter().any(|l| l.blocks_gameplay_input)
    }

    pub fn push_layer(&mut self, id: impl Into<String>, kind: UiLayerKind) {
        let blocks = matches!(kind, UiLayerKind::Menu | UiLayerKind::Modal | UiLayerKind::Popup);
        self.layers.push_layer(UiLayerEntry {
            id: id.into(),
            kind,
            blocks_gameplay_input: blocks,
            traps_focus: blocks,
            previous_focus: None,
            default_focus: None,
        });
    }

    pub fn pop_layer(&mut self, id: &str) {
        self.layers.pop_layer(id);
    }

    pub fn build_draw_list(&self, viewport_w: f32, viewport_h: f32) -> Vec<UiDrawCommand> {
        self.tree.build_draw_list(viewport_w, viewport_h)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dragon_ui_runtime_reports_gameplay_input_blocking_on_modals() {
        let mut ui = DragonUiRuntime::new();
        assert!(!ui.blocks_gameplay_input());
        ui.push_layer("inventory", UiLayerKind::Menu);
        assert!(ui.blocks_gameplay_input());
        ui.pop_layer("inventory");
        assert!(!ui.blocks_gameplay_input());
    }
}
