//! Persistent UE5-Style Engine & Project Settings (`engine_core::settings`).
//! Centralizes Gameplay (Modern/Tank movement, Third/First/Fixed Camera), Rendering, Physics,
//! Audio, AI/MCP, and Editor Viewport configuration with clean JSON save/load persistence.

use serde::{Deserialize, Deserializer, Serialize};
use std::path::Path;

/// Character movement control scheme (decoupled from camera mode so all 6 combinations work!).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MovementMode {
    /// Camera-relative 360° directional movement (Modern AAA / Resident Evil HD Alternative controls).
    Modern,
    /// Classic Tank controls (A/D rotate character in place, W forward, S cautious backstep, Q 180° Quick-Turn).
    Tank,
}

impl MovementMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Modern => "Modern (Camera-Relative 360°)",
            Self::Tank => "Tank (Classic Survival Horror)",
        }
    }
}

/// Active gameplay camera perspective.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GameplayCameraMode {
    /// Over-the-shoulder / orbiting spring-arm camera behind the character.
    ThirdPerson,
    /// Eye-level First-Person camera.
    FirstPerson,
    /// Classic Resident Evil cinematic fixed security camera tracking the player.
    FixedCamera,
}

impl GameplayCameraMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::ThirdPerson => "Third Person",
            Self::FirstPerson => "First Person",
            Self::FixedCamera => "Fixed Camera (Cinematic)",
        }
    }
}

/// Global illumination quality selected independently of the output device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[repr(u32)]
pub enum GiQuality {
    Low = 0,
    Medium = 1,
    #[default]
    High = 2,
    Ultra = 3,
}

impl GiQuality {
    pub const ALL: [Self; 4] = [Self::Low, Self::Medium, Self::High, Self::Ultra];

    pub fn label(self) -> &'static str {
        match self {
            Self::Low => "Low",
            Self::Medium => "Medium",
            Self::High => "High",
            Self::Ultra => "Ultra",
        }
    }

    pub fn update_interval_frames(self) -> u32 {
        match self {
            Self::Low => 4,
            Self::Medium => 2,
            Self::High | Self::Ultra => 1,
        }
    }
}

/// Independent visual effects. A zero value disables the corresponding effect.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VideoEffects {
    pub vertex_snap_grid: f32,
    pub color_levels: f32,
    pub crt_scanlines: f32,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct LegacyVideoEffectsInput {
    vertex_snap_grid: Option<f32>,
    color_levels: Option<f32>,
    crt_scanlines: Option<f32>,
    #[serde(rename = "retro_ps1_mode")]
    legacy_engine_effects: bool,
    #[serde(rename = "retro_ps1")]
    legacy_project_effects: bool,
}

impl LegacyVideoEffectsInput {
    fn resolve(self, fallback: VideoEffects) -> VideoEffects {
        VideoEffects {
            vertex_snap_grid: self.vertex_snap_grid.unwrap_or(fallback.vertex_snap_grid),
            color_levels: self.color_levels.unwrap_or(fallback.color_levels),
            crt_scanlines: self.crt_scanlines.unwrap_or(fallback.crt_scanlines),
        }
    }
}

fn deserialize_engine_video_effects<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<VideoEffects, D::Error> {
    let input = LegacyVideoEffectsInput::deserialize(deserializer)?;
    let fallback = if input.legacy_engine_effects {
        VideoEffects {
            vertex_snap_grid: 160.0,
            color_levels: 32.0,
            crt_scanlines: 0.25,
        }
    } else {
        VideoEffects::default()
    };
    Ok(input.resolve(fallback))
}

pub(crate) fn deserialize_project_video_effects<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<VideoEffects, D::Error> {
    let input = LegacyVideoEffectsInput::deserialize(deserializer)?;
    let fallback = if input.legacy_project_effects {
        VideoEffects {
            vertex_snap_grid: 160.0,
            color_levels: 24.0,
            crt_scanlines: 0.32,
        }
    } else {
        VideoEffects::default()
    };
    Ok(input.resolve(fallback))
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RasterAa {
    #[default]
    Native,
    Fxaa,
    Taa,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum QualityTier {
    IntegratedGpu,
    VeryLow,
    Low,
    Medium,
    #[default]
    High,
    Ultra,
    Cinematic,
    Custom,
}

impl QualityTier {
    pub const ALL: [Self; 8] = [
        Self::IntegratedGpu,
        Self::VeryLow,
        Self::Low,
        Self::Medium,
        Self::High,
        Self::Ultra,
        Self::Cinematic,
        Self::Custom,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::IntegratedGpu => "Integrated GPU",
            Self::VeryLow => "Very Low",
            Self::Low => "Low",
            Self::Medium => "Medium",
            Self::High => "High",
            Self::Ultra => "Ultra",
            Self::Cinematic => "Cinematic",
            Self::Custom => "Custom",
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(default)]
pub struct RasterDetailSettings {
    pub shadow_quality: Option<GiQuality>,
    /// Zero uses the camera's authored far plane.
    pub draw_distance: f32,
    pub lod_bias: f32,
    pub texture_mip_bias: f32,
    pub particles: bool,
    pub reflections: bool,
}
impl Default for RasterDetailSettings {
    fn default() -> Self {
        Self {
            shadow_quality: None,
            draw_distance: 0.0,
            lod_bias: 0.0,
            texture_mip_bias: 0.0,
            particles: true,
            reflections: true,
        }
    }
}

/// Complete serializable Engine & Project Settings asset (`Saved/engine_settings.json`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct EngineSettings {
    // 0. Maps & Modes (GameModeBase & Global GameInstance Singleton)
    pub default_game_mode: String,
    pub game_instance_class: String,

    // 1. Gameplay & Controls
    pub movement_mode: MovementMode,
    pub camera_mode: GameplayCameraMode,
    pub walk_speed: f32,
    pub sprint_multiplier: f32,
    pub jump_velocity: f32,
    pub tank_turn_speed: f32,
    pub mouse_sensitivity: f32,
    pub camera_distance: f32,
    pub camera_fov: f32,
    pub fixed_camera_pos: [f32; 3],
    pub invert_y: bool,

    // 2. Rendering & Vulkan 1.3
    pub gi_intensity: f32,
    pub gi_quality: GiQuality,
    pub gi_bounce_strength: f32,
    pub gi_ao_strength: f32,
    pub sun_intensity: f32,
    pub bloom_intensity: f32,
    pub exposure: f32,
    pub saturation: f32,
    pub vignette: f32,
    pub fog_density: f32,
    pub raster_aa: RasterAa,
    pub raster_quality_tier: QualityTier,
    pub raster_detail: RasterDetailSettings,
    pub raster_render_scale: f32,
    /// Zero fixes the scale. A positive value enables GPU-time based resolution adjustment.
    pub raster_target_fps: u32,
    pub temporal_sharpen: f32,
    pub rtx_height_fog_enabled: bool,
    #[serde(flatten, deserialize_with = "deserialize_engine_video_effects")]
    pub video_effects: VideoEffects,
    pub frame_pacing: crate::perf_budget::FramePacingConfig,

    // 3. Physics (Rapier3D)
    pub gravity_y: f32,
    pub physics_time_scale: f32,
    pub water_buoyancy_enabled: bool,
    pub water_level: f32,

    // 4. Audio (MetaSound / WASAPI)
    pub master_volume: f32,
    pub sfx_volume: f32,
    pub ambient_volume: f32,
    pub mute_audio: bool,

    // 5. AI & MCP Bridge
    pub max_attack_tokens: usize,
    pub ai_enabled: bool,
    pub mcp_port: u16,

    // 6. Editor & Viewport
    pub camera_fly_speed: f32,
    pub grid_snap: f32,
    pub rot_snap_deg: f32,
    pub scale_snap: f32,
    pub show_gizmo: bool,
    pub auto_save_enabled: bool,
}

impl Default for EngineSettings {
    fn default() -> Self {
        Self {
            default_game_mode: "GameModeBase".into(),
            game_instance_class: "GI_GlobalGameInstance".into(),
            movement_mode: MovementMode::Modern,
            camera_mode: GameplayCameraMode::ThirdPerson,
            walk_speed: 4.5,
            sprint_multiplier: 1.75,
            jump_velocity: 6.2,
            tank_turn_speed: 2.4,
            mouse_sensitivity: 1.0,
            camera_distance: 4.8,
            camera_fov: 60.0,
            fixed_camera_pos: [3.8, 3.1, 6.2],
            invert_y: false,

            gi_intensity: 0.72,
            gi_quality: GiQuality::default(),
            gi_bounce_strength: 1.1,
            gi_ao_strength: 0.65,
            sun_intensity: 2.4,
            bloom_intensity: 0.25,
            exposure: 1.0,
            saturation: 1.0,
            vignette: 0.22,
            fog_density: 0.008,
            raster_aa: RasterAa::Native,
            raster_quality_tier: QualityTier::Custom,
            raster_detail: Default::default(),
            raster_render_scale: 1.0,
            raster_target_fps: 0,
            temporal_sharpen: 0.0,
            rtx_height_fog_enabled: false,
            video_effects: VideoEffects::default(),
            frame_pacing: crate::perf_budget::FramePacingConfig::default(),

            gravity_y: -9.81,
            physics_time_scale: 1.0,
            water_buoyancy_enabled: false,
            water_level: 1.6,

            master_volume: 0.85,
            sfx_volume: 0.90,
            ambient_volume: 0.65,
            mute_audio: false,

            max_attack_tokens: 2,
            ai_enabled: true,
            mcp_port: 7777,

            camera_fly_speed: 10.0,
            grid_snap: 0.0,
            rot_snap_deg: 0.0,
            scale_snap: 0.0,
            show_gizmo: true,
            auto_save_enabled: true,
        }
    }
}

impl EngineSettings {
    pub fn first_person_preset() -> Self {
        Self {
            movement_mode: MovementMode::Modern,
            camera_mode: GameplayCameraMode::FirstPerson,
            walk_speed: 5.0,
            sprint_multiplier: 1.75,
            camera_fov: 75.0,
            ..Self::default()
        }
    }

    pub fn survival_horror_preset() -> Self {
        Self {
            movement_mode: MovementMode::Tank,
            camera_mode: GameplayCameraMode::FixedCamera,
            walk_speed: 3.4,
            sprint_multiplier: 1.65,
            camera_fov: 46.0,
            vignette: 0.42,
            saturation: 0.78,
            gi_intensity: 0.45,
            ..Self::default()
        }
    }

    pub fn save_to_file(&self, path: &Path) -> anyhow::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self)?;
        std::fs::write(path, json)?;
        Ok(())
    }

    pub fn load_from_file(path: &Path) -> anyhow::Result<Self> {
        let txt = std::fs::read_to_string(path)?;
        Ok(serde_json::from_str(&txt)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_engine_settings_roundtrip() {
        let mut s = EngineSettings::survival_horror_preset();
        s.movement_mode = MovementMode::Modern;
        s.camera_mode = GameplayCameraMode::FixedCamera;
        s.frame_pacing.vsync = true;
        s.frame_pacing.fps_cap = 2_500;
        s.gi_quality = GiQuality::Ultra;
        let json = serde_json::to_string(&s).unwrap();
        let back: EngineSettings = serde_json::from_str(&json).unwrap();
        assert_eq!(back.movement_mode, MovementMode::Modern);
        assert_eq!(back.camera_mode, GameplayCameraMode::FixedCamera);
        assert_eq!(back.frame_pacing, s.frame_pacing);
        assert_eq!(back.gi_quality, GiQuality::Ultra);
        assert!((back.walk_speed - 3.4).abs() < 1e-4);
    }

    #[test]
    fn legacy_engine_video_settings_migrate_to_independent_effects() {
        let migrated: EngineSettings = serde_json::from_value(serde_json::json!({
            "retro_ps1_mode": true,
            "walk_speed": 5.5,
        }))
        .unwrap();
        assert_eq!(
            migrated.video_effects,
            VideoEffects {
                vertex_snap_grid: 160.0,
                color_levels: 32.0,
                crt_scanlines: 0.25,
            }
        );
        assert_eq!(migrated.walk_speed, 5.5);

        let mut serialized = serde_json::to_value(migrated).unwrap();
        assert!(serialized.get("retro_ps1_mode").is_none());
        serialized["retro_ps1_mode"] = serde_json::json!(true);
        serialized["vertex_snap_grid"] = serde_json::json!(0.0);
        serialized["color_levels"] = serde_json::json!(10.0);
        let settings: EngineSettings = serde_json::from_value(serialized).unwrap();
        assert_eq!(
            settings.video_effects,
            VideoEffects {
                vertex_snap_grid: 0.0,
                color_levels: 10.0,
                crt_scanlines: 0.25,
            }
        );
    }
}
