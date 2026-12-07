//! Official Plugin: Resident Evil Remake (GameCube / HD Remaster) Pre-Rendered Backgrounds Engine!
//! - Multi-zone fixed camera switching with trigger AABBs & priorities
//! - High-resolution 2D color plates + hardware Vulkan Z-depth foreground occlusion masks
//! - Real-time Dynamic Shadows on 2D pre-rendered plates via invisible 3D Shadow-Catcher geometry
//! - Per-zone flickering dynamic shadow lights (oil lantern, fireplace embers, gothic moonlight)
//! - Built-in Victorian Library 3-camera preset + JSON serialization for standalone game exports

use engine_core::hooks::core_hooks;
use engine_core::plugin::{EnginePlugin, PluginManifest};
use engine_core::EngineContext;
use glam::Vec3;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub enum CameraCutTransition {
    #[default]
    InstantCut,
    FadeBlack { duration: f32 },
}

/// Dynamic real-time light attached to a pre-rendered camera zone (casts live 3D shadows onto the 2D plate!).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DynamicShadowLight {
    pub name: String,
    pub position: Vec3,
    pub color: [f32; 3],
    pub intensity: f32,
    pub range: f32,
    pub flicker_speed: f32,
    pub flicker_amount: f32,
}

impl DynamicShadowLight {
    pub fn sampled_intensity(&self, elapsed: f32) -> f32 {
        if self.flicker_amount <= 0.001 || self.flicker_speed <= 0.001 {
            return self.intensity;
        }
        let wave = (elapsed * self.flicker_speed).sin() * 0.6
            + (elapsed * self.flicker_speed * 2.37 + 1.1).sin() * 0.4;
        (self.intensity * (1.0 + wave * self.flicker_amount)).max(0.1)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PreRenderedCameraZone {
    pub id: String,
    pub room_name: String,
    pub display_title: String,
    pub priority: i32,
    pub trigger_min: Vec3,
    pub trigger_max: Vec3,
    pub camera_pos: Vec3,
    pub camera_target: Vec3,
    pub fov_degrees: f32,
    /// High-resolution 2D pre-rendered color plate (relative to workspace or exported game folder).
    pub background_plate_path: String,
    /// Optional matching grayscale Z-depth mask plate for hardware foreground 3D occlusion.
    pub depth_mask_path: Option<String>,
    /// Opacity of real-time dynamic 3D shadows projected onto the 2D plate via Shadow-Catcher (`0.0..=1.0`).
    pub shadow_catcher_opacity: f32,
    /// Subtle ambient color tint applied to 3D characters inside this camera angle.
    pub ambient_tint: [f32; 3],
    pub transition: CameraCutTransition,
    /// Real-time flickering point lights matching lanterns/fireplaces/windows in the 2D plate.
    pub dynamic_lights: Vec<DynamicShadowLight>,
}

impl Default for PreRenderedCameraZone {
    fn default() -> Self {
        Self {
            id: "cam_01".into(),
            room_name: "Room".into(),
            display_title: "Camera 01".into(),
            priority: 0,
            trigger_min: Vec3::new(-6.0, -1.0, -6.0),
            trigger_max: Vec3::new(6.0, 5.0, 6.0),
            camera_pos: Vec3::new(4.2, 3.2, 5.8),
            camera_target: Vec3::new(0.0, 1.15, 0.0),
            fov_degrees: 44.0,
            background_plate_path: "assets/prerendered/victorian_library/cam01_entry.png".into(),
            depth_mask_path: None,
            shadow_catcher_opacity: 0.78,
            ambient_tint: [1.0, 0.94, 0.86],
            transition: CameraCutTransition::InstantCut,
            dynamic_lights: Vec::new(),
        }
    }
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PreRenderedBgPlugin {
    pub enabled: bool,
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
            enabled: false,
            zones: Self::victorian_library_zones(),
            active_zone_id: None,
        }
    }

    /// Complete 3-camera Resident Evil Remake (GameCube) Victorian Library preset:
    /// - Zone 1 (`cam01_entry`): Entrance doorway, marble columns, oil lantern on step-stool & medallion rug
    /// - Zone 2 (`cam02_fireplace`): Carved marble fireplace, antique portrait, mahogany study desk & banker's lamp
    /// - Zone 3 (`cam03_window`): Narrow dark-oak bookcase corridor & moonlit gothic arched window
    pub fn victorian_library_zones() -> Vec<PreRenderedCameraZone> {
        vec![
            PreRenderedCameraZone {
                id: "cam01_entry".into(),
                room_name: "VictorianLibrary".into(),
                display_title: "Biblioteca Vittoriana — Ingresso & Lanterna".into(),
                priority: 10,
                trigger_min: Vec3::new(-6.0, -1.0, 0.5),
                trigger_max: Vec3::new(6.0, 5.0, 6.8),
                camera_pos: Vec3::new(4.1, 3.1, 5.9),
                camera_target: Vec3::new(-0.5, 1.15, 1.4),
                fov_degrees: 44.0,
                background_plate_path: "assets/prerendered/victorian_library/cam01_entry.png".into(),
                depth_mask_path: None,
                shadow_catcher_opacity: 0.80,
                ambient_tint: [1.0, 0.90, 0.76],
                transition: CameraCutTransition::InstantCut,
                dynamic_lights: vec![DynamicShadowLight {
                    name: "Lantern_StepStool".into(),
                    position: Vec3::new(2.2, 1.35, 2.2),
                    color: [1.0, 0.76, 0.42],
                    intensity: 4.8,
                    range: 9.5,
                    flicker_speed: 6.5,
                    flicker_amount: 0.14,
                }],
            },
            PreRenderedCameraZone {
                id: "cam02_fireplace".into(),
                room_name: "VictorianLibrary".into(),
                display_title: "Biblioteca Vittoriana — Camino & Scrivania".into(),
                priority: 10,
                trigger_min: Vec3::new(-6.0, -1.0, -4.2),
                trigger_max: Vec3::new(6.0, 5.0, 0.5),
                camera_pos: Vec3::new(-4.2, 2.85, 1.6),
                camera_target: Vec3::new(0.6, 1.15, -2.4),
                fov_degrees: 43.0,
                background_plate_path: "assets/prerendered/victorian_library/cam02_fireplace.png".into(),
                depth_mask_path: None,
                shadow_catcher_opacity: 0.82,
                ambient_tint: [1.0, 0.84, 0.68],
                transition: CameraCutTransition::InstantCut,
                dynamic_lights: vec![
                    DynamicShadowLight {
                        name: "Fireplace_Embers".into(),
                        position: Vec3::new(3.6, 0.95, -2.0),
                        color: [1.0, 0.52, 0.22],
                        intensity: 5.5,
                        range: 10.0,
                        flicker_speed: 8.2,
                        flicker_amount: 0.22,
                    },
                    DynamicShadowLight {
                        name: "Desk_Lamp".into(),
                        position: Vec3::new(-2.4, 1.45, -2.5),
                        color: [0.95, 0.88, 0.62],
                        intensity: 2.8,
                        range: 6.5,
                        flicker_speed: 0.0,
                        flicker_amount: 0.0,
                    },
                ],
            },
            PreRenderedCameraZone {
                id: "cam03_window".into(),
                room_name: "VictorianLibrary".into(),
                display_title: "Biblioteca Vittoriana — Finestra Gotica".into(),
                priority: 10,
                trigger_min: Vec3::new(-6.0, -1.0, -10.5),
                trigger_max: Vec3::new(6.0, 5.0, -4.2),
                camera_pos: Vec3::new(3.8, 3.35, -3.1),
                camera_target: Vec3::new(-0.7, 1.15, -7.4),
                fov_degrees: 45.0,
                background_plate_path: "assets/prerendered/victorian_library/cam03_window.png".into(),
                depth_mask_path: None,
                shadow_catcher_opacity: 0.84,
                ambient_tint: [0.72, 0.82, 1.0],
                transition: CameraCutTransition::InstantCut,
                dynamic_lights: vec![DynamicShadowLight {
                    name: "GothicWindow_Moonlight".into(),
                    position: Vec3::new(-3.2, 3.2, -7.2),
                    color: [0.62, 0.76, 1.0],
                    intensity: 5.2,
                    range: 13.0,
                    flicker_speed: 0.0,
                    flicker_amount: 0.0,
                }],
            },
        ]
    }

    pub fn victorian_library_preset() -> Self {
        Self {
            enabled: true,
            zones: Self::victorian_library_zones(),
            active_zone_id: Some("cam01_entry".into()),
        }
    }

    pub fn active_zone(&self) -> Option<&PreRenderedCameraZone> {
        let id = self.active_zone_id.as_deref()?;
        self.zones.iter().find(|z| z.id == id)
    }

    /// Evaluates the player's 3D world position against all fixed-camera trigger zones.
    /// Returns `(active_zone, switched)` so the renderer can swap background plates cleanly on change!
    pub fn evaluate_player_position(
        &mut self,
        player_pos: Vec3,
        ctx: &EngineContext,
    ) -> Option<(&PreRenderedCameraZone, bool)> {
        if !self.enabled || self.zones.is_empty() {
            return None;
        }
        let best_idx = self
            .zones
            .iter()
            .enumerate()
            .filter(|(_, z)| z.contains(player_pos))
            .max_by_key(|(_, z)| z.priority)
            .map(|(i, _)| i)?;

        let matched = &self.zones[best_idx];
        let switched = self.active_zone_id.as_deref() != Some(matched.id.as_str());
        if switched {
            self.active_zone_id = Some(matched.id.clone());
            ctx.hooks.do_action(
                "prerendered.camera_zone_changed",
                "plugin_prerendered_bg",
                &json!({
                    "zone_id": matched.id,
                    "display_title": matched.display_title,
                    "background_plate": matched.background_plate_path,
                    "depth_mask": matched.depth_mask_path,
                    "camera_pos": matched.camera_pos.to_array(),
                    "camera_target": matched.camera_target.to_array(),
                    "fov": matched.fov_degrees,
                    "shadow_catcher_opacity": matched.shadow_catcher_opacity,
                }),
            );
        }
        Some((&self.zones[best_idx], switched))
    }

    pub fn save_to_file(&self, path: &Path) -> Result<(), String> {
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(path, json).map_err(|e| e.to_string())
    }

    pub fn load_from_file(path: &Path) -> Option<Self> {
        let raw = std::fs::read_to_string(path).ok()?;
        serde_json::from_str(&raw).ok()
    }
}

impl EnginePlugin for PreRenderedBgPlugin {
    fn manifest(&self) -> PluginManifest {
        let mut m = PluginManifest::simple(
            "official.prerendered_bg",
            "Pre-Rendered Backgrounds (GC/RE Style)",
            "1.0.0",
            "Engine Core Team",
            "Resident Evil GameCube-grade fixed camera zones with 2D high-res plates, Z-depth occlusion masks, and real-time Vulkan dynamic shadow-catcher.",
            "Rendering / Camera",
        );
        m.icon = "🎬".into();
        m.tags = vec!["camera".into(), "prerendered".into(), "shadow-catcher".into(), "horror".into()];
        m
    }

    fn config(&self) -> serde_json::Value {
        json!({
            "enabled": self.enabled,
            "zone_count": self.zones.len(),
            "active_zone": self.active_zone_id,
        })
    }

    fn on_load(&mut self, ctx: &EngineContext) -> anyhow::Result<()> {
        let logger = ctx.logger.clone();
        ctx.hooks.add_action(core_hooks::LEVEL_LOADED, 10, "prerendered_bg", move |_, payload| {
            logger.info("PreRenderedBG", format!("Ready for fixed-camera zones on level: {}", payload));
        });
        Ok(())
    }
}
