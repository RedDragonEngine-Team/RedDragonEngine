//! Modular UE5 Editor UI Panel Modules (`app/panels/`):
//! - `top_bar`         : Menu Bar, Level Tab, Main Toolbar & Bottom Status Bar
//! - `bottom_drawer`   : Content Browser, Embedded Blueprint Graph, Output Log, Profiler & AI Agents MCP
//! - `side_panels`     : Place Actors, World Outliner & Details Inspector
//! - `viewport_overlay`: 3D Viewport Pills, Gizmos, Corner Axes, Project Browser & Toast Banner

pub(crate) mod ai_agents_hub;
pub(crate) mod animation;
pub(crate) mod asset_creation_dialog;
mod bottom_drawer;
mod cb_windows;
mod content_context_menu;
pub(crate) mod dragonvault_panel;
pub(crate) mod engine_settings_window;
pub(crate) mod levels_streaming_panel;
pub(crate) mod niagara;
mod plugins_window;
#[cfg(feature = "plugin_prerendered_bg")]
mod prerendered_inspector;
mod side_panels;
pub(crate) mod static_mesh_editor;
mod top_bar;
mod viewport_overlay;
