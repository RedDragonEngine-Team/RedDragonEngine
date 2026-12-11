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
#[cfg(feature = "plugin_survival_horror")]
pub(crate) mod horror_main_menu;
#[cfg(not(feature = "plugin_survival_horror"))]
#[allow(dead_code)]
pub(crate) mod horror_main_menu {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
    pub(crate) enum HorrorMenuScreen {
        #[default]
        Closed,
        Loading,
    }
    #[derive(Default)]
    pub(crate) struct HorrorMainMenuState {
        pub(crate) screen: HorrorMenuScreen,
        pub(crate) session_playtime_secs: f32,
    }
    impl HorrorMainMenuState {
        pub(crate) fn is_open(&self) -> bool {
            false
        }
        pub(crate) fn is_active(&self) -> bool {
            false
        }
        pub(crate) fn reset(&mut self) {}
        pub(crate) fn close(&mut self) {}
        pub(crate) fn open_pause(&mut self) {}
        pub(crate) fn open_title(&mut self) {}
        pub(crate) fn open_typewriter_save(&mut self) {}
        pub(crate) fn open_load_from_gameover(&mut self) {}
    }
}
pub(crate) mod panels;
mod pie_combat;
pub(crate) mod pie_loop;
mod project_io;
#[cfg(feature = "plugin_survival_horror")]
pub(crate) mod remake_inventory;
#[cfg(feature = "plugin_survival_horror")]
pub(crate) use remake_inventory as remake_inventory_ui;
pub(crate) mod survival_horror_anims;
pub(crate) mod universal_undo;
mod viewport_ops;
mod windows;
pub(crate) mod zombie_enemy;
