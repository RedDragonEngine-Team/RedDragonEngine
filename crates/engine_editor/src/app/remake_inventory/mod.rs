//! Modular Resident Evil Remake (GameCube / HD Remaster) Inventory UI & Widget Blueprint Package.
//! - lueprint.rs: WBP_Inventory UMG hierarchy, Blueprint Graph, variable sync & WYSIWYG Designer skin
//! - icons.rs    : Vector-drawn REmake item silhouettes, animated ECG monitor & metallic chrome roller
//! - overlay.rs  : Live PIE inventory overlay, arrow-key navigation, pop-up command menu, Files & Map

mod blueprint;
mod icons;
mod overlay;
mod textures;

pub use blueprint::{
    build_remake_inventory_widget_blueprint, make_remake_inventory_widget_graph,
    sync_blueprint_vars_to_remake_inventory, sync_remake_data_to_widget_tree,
    try_draw_remake_designer_widget,
};
pub use overlay::draw_remake_inventory_overlay;