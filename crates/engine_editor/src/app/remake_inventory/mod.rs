//! Survival Horror Widget Blueprint Adapter (`engine_editor::app::remake_inventory`).
//! Re-exports the self-contained inventory UI directly from `plugin_survival_horror::ui`
//! while providing the Editor's UMG `WBP_Inventory` Widget Blueprint authoring bridge.

mod blueprint;

pub use blueprint::{
    build_remake_inventory_widget_blueprint, make_remake_inventory_widget_graph,
    sync_blueprint_vars_to_remake_inventory, sync_remake_data_to_widget_tree,
    try_draw_remake_designer_widget,
};
pub use plugin_survival_horror::ui::draw_remake_inventory_overlay;
