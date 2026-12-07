//! Official Plugin: Resident Evil (GameCube) Style Pre-Rendered Backgrounds!
//! Cleanly implemented as a modular plugin using Core Engine Hooks — zero bloat in the core.
//! Supports fixed camera zones, 2D high-res background plates, Z-depth occlusion masks
//! (so 3D characters pass behind foreground furniture/pillars accurately), and automatic zone switching.

use engine_core::hooks::core_hooks;
use engine_core::plugin::{EnginePlugin, PluginManifest};
use engine_core::EngineContext;
use glam::Vec3;
use serde::{Deserialize, Serialize};
use serde_json::json;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PreRenderedCameraZone {
    pub id: String,
    pub room_name: String,
    pub trigger_min: Vec3,
    pub trigger_max: Vec3,
    pub camera_pos: Vec3,
    pub camera_target: Vec3,
    pub fov_degrees: f32,
    /// High-resolution 2D pre-rendered color plate.
    pub background_plate_path: String,
    /// Matching 16-bit / grayscale depth mask plate for foreground 3D occlusion.
    pub depth_mask_path: Option<String>,
}

impl PreRenderedCameraZone {
    pub fn contains(&self, p: Vec3) -> bool {
        p.x >= self.trigger_min.x
            && p.x <= self.trigger_max.x
            && p.y >= self.trigger_min.y
            && p.y <= self.trigger_max.y
            && p.z >= self.trigger_min.z
            && p.z <= self.trigger_max.z
    }
}

pub struct PreRenderedBgPlugin {
    pub zones: Vec<PreRenderedCameraZone>,
    pub active_zone_id: Option<String>,
}

impl Default for PreRenderedBgPlugin {
    fn default() -> Self {
        Self::new()
    }
}

impl PreRenderedBgPlugin {
    pub fn new() -> Self {
        Self {
            zones: vec![PreRenderedCameraZone {
                id: "mansion_foyer_cam01".into(),
                room_name: "MansionFoyer".into(),
                trigger_min: Vec3::new(-6.0, -1.0, -6.0),
                trigger_max: Vec3::new(6.0, 5.0, 6.0),
                camera_pos: Vec3::new(5.5, 3.8, 5.5),
                camera_target: Vec3::new(0.0, 1.2, 0.0),
                fov_degrees: 42.0,
                background_plate_path: "assets/prerendered/mansion_foyer_cam01.png".into(),
                depth_mask_path: Some("assets/prerendered/mansion_foyer_cam01_depth.png".into()),
            }],
            active_zone_id: None,
        }
    }

    pub fn evaluate_player_position(&mut self, player_pos: Vec3, ctx: &EngineContext) -> Option<&PreRenderedCameraZone> {
        let matched = self.zones.iter().find(|z| z.contains(player_pos))?;
        if self.active_zone_id.as_deref() != Some(&matched.id) {
            self.active_zone_id = Some(matched.id.clone());
            ctx.hooks.do_action(
                "prerendered.camera_zone_changed",
                "plugin_prerendered_bg",
                &json!({
                    "zone_id": matched.id,
                    "background_plate": matched.background_plate_path,
                    "depth_mask": matched.depth_mask_path,
                    "camera_pos": matched.camera_pos.to_array(),
                    "camera_target": matched.camera_target.to_array(),
                    "fov": matched.fov_degrees
                }),
            );
        }
        Some(matched)
    }
}

impl EnginePlugin for PreRenderedBgPlugin {
    fn manifest(&self) -> PluginManifest {
        let mut m = PluginManifest::simple(
            "official.prerendered_bg",
            "Pre-Rendered Backgrounds (GC/RE Style)",
            "0.2.0",
            "Engine Core Team",
            "Fixed camera zones with 2D plates & depth-mask occlusion in Resident Evil GameCube style.",
            "Rendering / Camera",
        );
        m.icon = "🎬".into();
        m.tags = vec!["camera".into(), "retro".into(), "horror".into()];
        m
    }

    fn config(&self) -> serde_json::Value {
        json!({ "zone_count": self.zones.len(), "active_zone": self.active_zone_id })
    }

    fn on_load(&mut self, ctx: &EngineContext) -> anyhow::Result<()> {
        let logger = ctx.logger.clone();
        ctx.hooks.add_action(core_hooks::LEVEL_LOADED, 10, "prerendered_bg", move |_, payload| {
            logger.info("PreRenderedBG", format!("Ready for fixed-camera zones on level: {}", payload));
        });
        Ok(())
    }
}
