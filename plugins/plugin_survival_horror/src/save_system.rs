//! Resident Evil–style 8-Slot Typewriter / Ink Ribbon Save System & Game Options (`save_system.rs`).
//! Designed to be 100% project-isolated: each game project persists its own saves in
//! `projects/<Name>/Saved/horror_saves.json` and options in `projects/<Name>/Saved/game_options.json`.

use crate::inventory::{HealthStatus, RemakeInventory};
use engine_core::settings::{GiQuality, VideoEffects};
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const MAX_SAVE_SLOTS: usize = 8;

/// Single Resident Evil–style Typewriter save slot (1 of 8).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HorrorSaveSlot {
    pub slot_index: usize,
    pub save_count: u32,
    pub location_title: String,
    pub level_name: String,
    #[serde(default)]
    pub level_file: Option<String>,
    pub player_position: [f32; 3],
    pub player_yaw: f32,
    pub player_hp: f32,
    pub ammo: u32,
    pub pistol_equipped: bool,
    pub flashlight_on: bool,
    pub inventory: RemakeInventory,
    pub playtime_secs: u64,
    pub timestamp: String,
    pub difficulty: String,
}

impl HorrorSaveSlot {
    pub fn health_status(&self) -> HealthStatus {
        self.inventory.health_status(self.player_hp)
    }

    pub fn formatted_playtime(&self) -> String {
        let h = self.playtime_secs / 3600;
        let m = (self.playtime_secs % 3600) / 60;
        let s = self.playtime_secs % 60;
        format!("{:02}:{:02}:{:02}", h, m, s)
    }
}

/// Complete 8-slot Resident Evil Typewriter Save Bank persisted per project.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HorrorSaveBank {
    pub slots: Vec<Option<HorrorSaveSlot>>,
    pub total_saves: u32,
}

impl Default for HorrorSaveBank {
    fn default() -> Self {
        Self {
            slots: vec![None; MAX_SAVE_SLOTS],
            total_saves: 0,
        }
    }
}

impl HorrorSaveBank {
    pub fn load_from_file(path: &Path) -> Self {
        let Ok(txt) = std::fs::read_to_string(path) else {
            return Self::default();
        };
        let mut bank: Self = serde_json::from_str(&txt).unwrap_or_default();
        bank.slots.resize(MAX_SAVE_SLOTS, None);
        bank
    }

    pub fn save_to_file(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let txt = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
        std::fs::write(path, txt)
    }

    pub fn has_any_save(&self) -> bool {
        self.slots.iter().any(|s| s.is_some())
    }

    pub fn write_slot(&mut self, slot_index: usize, mut slot: HorrorSaveSlot) -> bool {
        if slot_index >= MAX_SAVE_SLOTS {
            return false;
        }
        self.total_saves = self.total_saves.saturating_add(1);
        slot.slot_index = slot_index;
        slot.save_count = self.total_saves;
        self.slots[slot_index] = Some(slot);
        true
    }

    pub fn delete_slot(&mut self, slot_index: usize) -> bool {
        if slot_index < MAX_SAVE_SLOTS && self.slots[slot_index].is_some() {
            self.slots[slot_index] = None;
            true
        } else {
            false
        }
    }
}

/// Window presentation mode for the Options menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WindowDisplayMode {
    Windowed,
    Borderless,
    Fullscreen,
}

impl WindowDisplayMode {
    pub fn label_it(self) -> &'static str {
        match self {
            Self::Windowed => "Finestra",
            Self::Borderless => "Senza Bordi",
            Self::Fullscreen => "Schermo Intero",
        }
    }
}

/// Graphics quality preset selectable from the Options menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HorrorQualityPreset {
    #[serde(alias = "RetroPs1")]
    Low,
    Medium,
    High,
    Ultra,
}

impl HorrorQualityPreset {
    pub fn label_it(self) -> &'static str {
        match self {
            Self::Low => "Bassa",
            Self::Medium => "Media",
            Self::High => "Alta",
            Self::Ultra => "Ultra",
        }
    }
}

impl From<GiQuality> for HorrorQualityPreset {
    fn from(quality: GiQuality) -> Self {
        match quality {
            GiQuality::Low => Self::Low,
            GiQuality::Medium => Self::Medium,
            GiQuality::High => Self::High,
            GiQuality::Ultra => Self::Ultra,
        }
    }
}

impl From<HorrorQualityPreset> for GiQuality {
    fn from(quality: HorrorQualityPreset) -> Self {
        match quality {
            HorrorQualityPreset::Low => Self::Low,
            HorrorQualityPreset::Medium => Self::Medium,
            HorrorQualityPreset::High => Self::High,
            HorrorQualityPreset::Ultra => Self::Ultra,
        }
    }
}

/// Persistent Survival Horror Game Options (Audio, Video/Resolution, Controls/Camera).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HorrorGameOptions {
    // Audio (0.0 ..= 1.0)
    pub master_volume: f32,
    pub music_volume: f32,
    pub sfx_volume: f32,
    pub ambient_volume: f32,
    // Video & Display
    pub resolution: [u32; 2],
    pub window_mode: WindowDisplayMode,
    pub quality_preset: HorrorQualityPreset,
    #[serde(default)]
    pub video_effects: VideoEffects,
    pub brightness: f32,
    pub vignette_intensity: f32,
    pub vsync: bool,
    #[serde(default)]
    pub fps_cap: u32,
    // Controls & Camera
    pub tank_controls: bool,
    pub fixed_cameras: bool,
    pub mouse_sensitivity: f32,
    pub invert_y: bool,
    pub subtitles: bool,
}

impl Default for HorrorGameOptions {
    fn default() -> Self {
        Self {
            master_volume: 0.85,
            music_volume: 0.75,
            sfx_volume: 0.90,
            ambient_volume: 0.80,
            resolution: [1920, 1080],
            window_mode: WindowDisplayMode::Borderless,
            quality_preset: HorrorQualityPreset::High,
            video_effects: VideoEffects::default(),
            brightness: 1.0,
            vignette_intensity: 0.34,
            vsync: false,
            fps_cap: 0,
            tank_controls: true,
            fixed_cameras: true,
            mouse_sensitivity: 1.0,
            invert_y: false,
            subtitles: true,
        }
    }
}

impl HorrorGameOptions {
    pub fn load_from_file(path: &Path) -> Self {
        Self::try_load_from_file(path).unwrap_or_default()
    }

    pub fn try_load_from_file(path: &Path) -> Option<Self> {
        std::fs::read_to_string(path).ok().and_then(|text| {
            let mut options = serde_json::from_str::<serde_json::Value>(&text).ok()?;
            if options
                .get("quality_preset")
                .and_then(serde_json::Value::as_str)
                == Some("RetroPs1")
                && options.get("video_effects").is_none()
            {
                options["video_effects"] = serde_json::to_value(VideoEffects {
                    vertex_snap_grid: 160.0,
                    color_levels: 24.0,
                    crt_scanlines: 0.32,
                })
                .ok()?;
            }
            serde_json::from_value(options).ok()
        })
    }

    pub fn save_to_file(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let txt = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
        std::fs::write(path, txt)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_bank_writes_increments_and_deletes_slots() {
        let mut bank = HorrorSaveBank::default();
        assert!(!bank.has_any_save());
        let slot = HorrorSaveSlot {
            slot_index: 0,
            save_count: 0,
            location_title: "Mansion — Main Hallway".into(),
            level_name: "Horror_Game_Horror".into(),
            level_file: Some("SurvivalHorror/Maps/Horror_Game_Horror.scene.json".into()),
            player_position: [0.0, 0.0, 2.0],
            player_yaw: 0.0,
            player_hp: 85.0,
            ammo: 12,
            pistol_equipped: true,
            flashlight_on: true,
            inventory: RemakeInventory::default_mansion_loadout(),
            playtime_secs: 185,
            timestamp: "08/12/2026 19:45".into(),
            difficulty: "SURVIVAL".into(),
        };
        assert!(bank.write_slot(0, slot));
        assert!(bank.has_any_save());
        assert_eq!(bank.total_saves, 1);
        assert_eq!(bank.slots[0].as_ref().unwrap().save_count, 1);
        assert_eq!(
            bank.slots[0].as_ref().unwrap().formatted_playtime(),
            "00:03:05"
        );
        assert!(bank.delete_slot(0));
        assert!(!bank.has_any_save());
    }

    #[test]
    fn options_default_values_are_valid() {
        let opt = HorrorGameOptions::default();
        assert_eq!(opt.resolution, [1920, 1080]);
        assert!(opt.tank_controls);
        assert!(opt.fixed_cameras);
        assert!(opt.master_volume > 0.0 && opt.master_volume <= 1.0);
        assert!(!opt.vsync);
        assert_eq!(opt.fps_cap, 0);
    }

    #[test]
    fn legacy_option_file_migrates_effects_and_saves_neutral_quality() {
        let path =
            std::env::temp_dir().join(format!("red-dragon-options-{}.json", std::process::id()));
        let mut legacy = serde_json::to_value(HorrorGameOptions::default()).unwrap();
        legacy.as_object_mut().unwrap().remove("video_effects");
        legacy["quality_preset"] = serde_json::json!("RetroPs1");
        std::fs::write(&path, serde_json::to_vec(&legacy).unwrap()).unwrap();

        let options = HorrorGameOptions::load_from_file(&path);
        assert_eq!(options.quality_preset, HorrorQualityPreset::Low);
        assert_eq!(GiQuality::from(options.quality_preset), GiQuality::Low);
        assert_eq!(
            options.video_effects,
            VideoEffects {
                vertex_snap_grid: 160.0,
                color_levels: 24.0,
                crt_scanlines: 0.32,
            }
        );
        options.save_to_file(&path).unwrap();
        let saved = std::fs::read_to_string(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        assert!(!saved.contains("RetroPs1"));
    }
}
