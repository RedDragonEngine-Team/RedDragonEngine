//! Modular `EditorApp` Subsystem Implementations.
//! Each file owns a single cohesive responsibility of `EditorApp`:
//! - `character_rig`: Remy skeletal rig loading, GPU textures & `BP_ThirdPersonCharacter` lifecycle
//! - `ai_console`   : Editor command console & live AI/MCP queued editor action dispatcher
//! - `viewport_ops` : PIE mouse capture, lighting/actor spawning, terrain sculpting & 3D ray picking

mod ai_console;
mod character_rig;
pub(crate) mod editor_tabs;
mod events;
pub(crate) mod horror_intro_cutscene;
pub(crate) mod horror_main_menu;
pub(crate) mod panels;
mod pie_combat;
pub(crate) mod pie_loop;
mod project_io;
pub(crate) mod remake_inventory;
pub(crate) use remake_inventory as remake_inventory_ui;
pub(crate) mod survival_horror_anims;
pub(crate) mod universal_undo;
mod viewport_ops;
mod windows;
pub(crate) mod zombie_enemy;
