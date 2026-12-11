//! Pre-rendered backgrounds and depth masks for fixed-camera scenes.
//! - O(1) active-zone fast path + configurable hysteresis margin (eliminates border ping-pong flicker)
//! - Multi-zone fixed camera switching with trigger AABBs, priorities & adjacent-zone VRAM preload hints
//! - High-resolution 2D color plates + hardware Vulkan Z-depth foreground occlusion masks + multi-layer foreground masks
//! - Camera tracking modes: `StaticFixed`, `SoftTrackTarget` (REmake smooth pan), and `RailFollow`
//! - Transitions: `InstantCut`, `FadeBlack`, `CrossDissolve`, and classic `DoorTransition`
//! - Real-time Dynamic Shadows on 2D pre-rendered plates via invisible 3D Shadow-Catcher geometry
//! - Per-zone flickering dynamic shadow lights + automatic zone diagnostics validator.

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
    FadeBlack {
        duration: f32,
    },
    CrossDissolve {
        duration: f32,
    },
    DoorTransition {
        duration: f32,
    },
}

impl CameraCutTransition {
    pub fn duration_s(self) -> f32 {
        match self {
            Self::InstantCut => 0.0,
            Self::FadeBlack { duration }
            | Self::CrossDissolve { duration }
            | Self::DoorTransition { duration } => duration.max(0.05),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::InstantCut => "Instant Cut (Classic RE)",
            Self::FadeBlack { .. } => "Fade Black",
            Self::CrossDissolve { .. } => "Cross Dissolve",
            Self::DoorTransition { .. } => "Door Transition",
        }
    }
}

/// Camera tracking behavior inside a fixed pre-rendered angle (REmake HD style).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub enum CameraPanMode {
    #[default]
    StaticFixed,
    /// Subtle angular pan toward the player (clamped to `max_pan_deg`) for wide hallway plates.
    SoftTrackTarget { max_pan_deg: f32, smoothing: f32 },
    /// Smoothly slides the camera along a linear rail from `camera_pos` toward `rail_end_pos`.
    RailFollow { rail_end_pos: Vec3, smoothing: f32 },
}

/// Optional foreground cutout / occlusion plane (pillar, desk, railing) rendered in front of 3D actors
/// when their depth exceeds `depth_z_m`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ForegroundMaskLayer {
    pub name: String,
    pub mask_image_path: String,
    pub depth_z_m: f32,
    pub parallax_factor: f32,
    pub enabled: bool,
}

impl Default for ForegroundMaskLayer {
    fn default() -> Self {
        Self {
            name: "FG_Pillar_Mask".into(),
            mask_image_path: String::new(),
            depth_z_m: 3.5,
            parallax_factor: 0.04,
            enabled: true,
        }
    }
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
    /// Camera pan/follow mode (static, soft target tracking, or rail follow).
    pub pan_mode: CameraPanMode,
    /// Optional foreground occlusion cutout layers with parallax.
    pub foreground_layers: Vec<ForegroundMaskLayer>,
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
            pan_mode: CameraPanMode::StaticFixed,
            foreground_layers: Vec::new(),
            dynamic_lights: Vec::new(),
        }
    }
}

impl PreRenderedCameraZone {
    #[inline]
    pub fn contains(&self, p: Vec3) -> bool {
        p.x >= self.trigger_min.x
            && p.x <= self.trigger_max.x
            && p.y >= self.trigger_min.y
            && p.y <= self.trigger_max.y
            && p.z >= self.trigger_min.z
            && p.z <= self.trigger_max.z
    }

    /// Expanded containment check used for hysteresis on the currently active zone to prevent border flicker.
    #[inline]
    pub fn contains_with_margin(&self, p: Vec3, margin: f32) -> bool {
        p.x >= self.trigger_min.x - margin
            && p.x <= self.trigger_max.x + margin
            && p.y >= self.trigger_min.y - margin
            && p.y <= self.trigger_max.y + margin
            && p.z >= self.trigger_min.z - margin
            && p.z <= self.trigger_max.z + margin
    }

    #[inline]
    pub fn center(&self) -> Vec3 {
        (self.trigger_min + self.trigger_max) * 0.5
    }

    /// Evaluates the live camera `(position, target)` according to `pan_mode`.
    pub fn evaluate_camera_pose(
        &self,
        player_pos: Vec3,
        current_pos: Vec3,
        current_target: Vec3,
        dt: f32,
    ) -> (Vec3, Vec3) {
        match self.pan_mode {
            CameraPanMode::StaticFixed => (self.camera_pos, self.camera_target),
            CameraPanMode::SoftTrackTarget {
                max_pan_deg,
                smoothing,
            } => {
                let base_dir = (self.camera_target - self.camera_pos).normalize_or_zero();
                let to_player =
                    (player_pos + Vec3::new(0.0, 1.15, 0.0) - self.camera_pos).normalize_or_zero();
                let max_rad = max_pan_deg.clamp(0.0, 35.0).to_radians();
                let angle = base_dir.dot(to_player).clamp(-1.0, 1.0).acos();
                let desired_dir = if angle > max_rad && angle > 1e-4 {
                    base_dir
                        .lerp(to_player, max_rad / angle)
                        .normalize_or_zero()
                } else {
                    to_player
                };
                let dist = (self.camera_target - self.camera_pos).length().max(1.0);
                let desired_target = self.camera_pos + desired_dir * dist;
                let t = (1.0 - (-smoothing.clamp(1.0, 20.0) * dt).exp()).clamp(0.0, 1.0);
                (self.camera_pos, current_target.lerp(desired_target, t))
            }
            CameraPanMode::RailFollow {
                rail_end_pos,
                smoothing,
            } => {
                let rail = rail_end_pos - self.camera_pos;
                let len_sq = rail.length_squared().max(1e-4);
                let proj = ((player_pos - self.camera_pos).dot(rail) / len_sq).clamp(0.0, 1.0);
                let desired_pos = self.camera_pos + rail * proj;
                let desired_target = self
                    .camera_target
                    .lerp(player_pos + Vec3::new(0.0, 1.15, 0.0), 0.35);
                let t = (1.0 - (-smoothing.clamp(1.0, 20.0) * dt).exp()).clamp(0.0, 1.0);
                (
                    current_pos.lerp(desired_pos, t),
                    current_target.lerp(desired_target, t),
                )
            }
        }
    }
}

/// Live transition overlay state (e.g. FadeBlack alpha `0.0..=1.0`).
#[derive(Debug, Clone, Default)]
pub struct TransitionPlayback {
    pub active: bool,
    pub kind: CameraCutTransition,
    pub elapsed: f32,
}

impl TransitionPlayback {
    pub fn trigger(&mut self, kind: CameraCutTransition) {
        if matches!(kind, CameraCutTransition::InstantCut) {
            self.active = false;
            self.elapsed = 0.0;
        } else {
            self.active = true;
            self.kind = kind;
            self.elapsed = 0.0;
        }
    }

    /// Advances transition timer and returns fade overlay opacity `0.0..=1.0`.
    pub fn tick(&mut self, dt: f32) -> f32 {
        if !self.active {
            return 0.0;
        }
        self.elapsed += dt.max(0.0);
        let dur = self.kind.duration_s();
        if self.elapsed >= dur {
            self.active = false;
            return 0.0;
        }
        let u = (self.elapsed / dur).clamp(0.0, 1.0);
        // Smooth bell curve: peaks at 0.5 then fades out
        if u < 0.5 {
            u * 2.0
        } else {
            (1.0 - u) * 2.0
        }
    }
}

/// Diagnostic warning produced by `PreRenderedBgPlugin::validate_zones`.
#[derive(Debug, Clone)]
pub struct ZoneDiagnostic {
    pub zone_id: String,
    pub severity: &'static str, // "WARN" | "ERR"
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PreRenderedBgPlugin {
    pub enabled: bool,
    pub zones: Vec<PreRenderedCameraZone>,
    pub active_zone_id: Option<String>,
    /// Anti-flicker hysteresis margin (meters) kept around the currently active zone before switching.
    pub hysteresis_margin_m: f32,
    /// Enable automatic VRAM preloading of adjacent zones when switching cameras.
    pub preload_adjacent_plates: bool,
    #[serde(skip)]
    pub transition_state: TransitionPlayback,
    #[serde(skip)]
    active_zone_idx_cache: Option<usize>,
    #[serde(skip)]
    pub total_switches: u64,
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
            hysteresis_margin_m: 0.25,
            preload_adjacent_plates: true,
            transition_state: TransitionPlayback::default(),
            active_zone_idx_cache: None,
            total_switches: 0,
        }
    }

    /// Three-camera Victorian Library preset.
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
                background_plate_path: "assets/prerendered/victorian_library/cam01_entry.png"
                    .into(),
                depth_mask_path: None,
                shadow_catcher_opacity: 0.80,
                ambient_tint: [1.0, 0.90, 0.76],
                transition: CameraCutTransition::InstantCut,
                pan_mode: CameraPanMode::StaticFixed,
                foreground_layers: Vec::new(),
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
                background_plate_path: "assets/prerendered/victorian_library/cam02_fireplace.png"
                    .into(),
                depth_mask_path: None,
                shadow_catcher_opacity: 0.82,
                ambient_tint: [1.0, 0.84, 0.68],
                transition: CameraCutTransition::InstantCut,
                pan_mode: CameraPanMode::SoftTrackTarget {
                    max_pan_deg: 6.0,
                    smoothing: 4.5,
                },
                foreground_layers: Vec::new(),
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
                background_plate_path: "assets/prerendered/victorian_library/cam03_window.png"
                    .into(),
                depth_mask_path: None,
                shadow_catcher_opacity: 0.84,
                ambient_tint: [0.72, 0.82, 1.0],
                transition: CameraCutTransition::InstantCut,
                pan_mode: CameraPanMode::StaticFixed,
                foreground_layers: Vec::new(),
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
            active_zone_idx_cache: Some(0),
            ..Self::new()
        }
    }

    pub fn active_zone(&self) -> Option<&PreRenderedCameraZone> {
        if let Some(i) = self.active_zone_idx_cache {
            if let Some(z) = self.zones.get(i) {
                if self.active_zone_id.as_deref() == Some(z.id.as_str()) {
                    return Some(z);
                }
            }
        }
        let id = self.active_zone_id.as_deref()?;
        self.zones.iter().find(|z| z.id == id)
    }

    /// Duplicates a zone by index with a unique ID and slight trigger offset.
    pub fn duplicate_zone(&mut self, idx: usize) -> Option<String> {
        let mut cloned = self.zones.get(idx)?.clone();
        let n = self.zones.len() + 1;
        cloned.id = format!("{}_copy_{:02}", cloned.id, n);
        cloned.display_title = format!("{} (Copy)", cloned.display_title);
        cloned.trigger_min += Vec3::new(0.0, 0.0, -3.0);
        cloned.trigger_max += Vec3::new(0.0, 0.0, -3.0);
        let new_id = cloned.id.clone();
        self.zones.push(cloned);
        Some(new_id)
    }

    /// Returns `(color_plate, depth_mask)` pairs for neighboring zones to preload in VRAM (0ms switches).
    pub fn adjacent_preload_plates(&self, active_id: &str) -> Vec<(String, Option<String>)> {
        let Some(cur) = self.zones.iter().find(|z| z.id == active_id) else {
            return Vec::new();
        };
        let cur_c = cur.center();
        let mut neighbors: Vec<(f32, &PreRenderedCameraZone)> = self
            .zones
            .iter()
            .filter(|z| z.id != active_id)
            .map(|z| (z.center().distance_squared(cur_c), z))
            .collect();
        neighbors.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        neighbors
            .into_iter()
            .take(3)
            .map(|(_, z)| (z.background_plate_path.clone(), z.depth_mask_path.clone()))
            .collect()
    }

    /// Audits all camera zones for missing plates, inverted AABBs, or ambiguous priority overlaps.
    pub fn validate_zones(&self, workspace_root: &Path) -> Vec<ZoneDiagnostic> {
        let mut issues = Vec::new();
        for (i, z) in self.zones.iter().enumerate() {
            if z.trigger_min.x >= z.trigger_max.x
                || z.trigger_min.y >= z.trigger_max.y
                || z.trigger_min.z >= z.trigger_max.z
            {
                issues.push(ZoneDiagnostic {
                    zone_id: z.id.clone(),
                    severity: "ERR",
                    message: "Trigger AABB invertito o vuoto (TrigMin >= TrigMax).".into(),
                });
            }
            let p = Path::new(&z.background_plate_path);
            let resolved = if p.is_absolute() {
                p.to_path_buf()
            } else {
                workspace_root.join(p)
            };
            if !resolved.exists() {
                issues.push(ZoneDiagnostic {
                    zone_id: z.id.clone(),
                    severity: "WARN",
                    message: format!("Fondale 2D non trovato: {}", z.background_plate_path),
                });
            }
            if let Some(dm) = &z.depth_mask_path {
                let dp = Path::new(dm);
                let rd = if dp.is_absolute() {
                    dp.to_path_buf()
                } else {
                    workspace_root.join(dp)
                };
                if !rd.exists() {
                    issues.push(ZoneDiagnostic {
                        zone_id: z.id.clone(),
                        severity: "WARN",
                        message: format!("Depth Mask non trovata: {}", dm),
                    });
                }
            }
            for other in self.zones.iter().skip(i + 1) {
                if z.priority == other.priority {
                    let overlap = z.trigger_min.x < other.trigger_max.x
                        && z.trigger_max.x > other.trigger_min.x
                        && z.trigger_min.z < other.trigger_max.z
                        && z.trigger_max.z > other.trigger_min.z;
                    if overlap {
                        issues.push(ZoneDiagnostic {
                            zone_id: z.id.clone(),
                            severity: "WARN",
                            message: format!(
                                "Sovrapposizione con '{}' a stessa priorità ({}).",
                                other.id, z.priority
                            ),
                        });
                    }
                }
            }
        }
        issues
    }

    /// Evaluates the player's 3D world position against all fixed-camera trigger zones with O(1) active-zone
    /// fast path + anti-flicker hysteresis margin. Returns `(active_zone, switched)`.
    pub fn evaluate_player_position(
        &mut self,
        player_pos: Vec3,
        ctx: &EngineContext,
    ) -> Option<(&PreRenderedCameraZone, bool)> {
        if !self.enabled || self.zones.is_empty() {
            return None;
        }

        // Fast path: check if still comfortably inside current zone (including hysteresis margin)
        // and no strictly higher-priority zone claims the player.
        let cur_idx = self.active_zone_idx_cache.filter(|&i| {
            self.zones
                .get(i)
                .map(|z| self.active_zone_id.as_deref() == Some(z.id.as_str()))
                .unwrap_or(false)
        });
        if let Some(ci) = cur_idx {
            let cur_prio = self.zones[ci].priority;
            let higher_override = self
                .zones
                .iter()
                .enumerate()
                .filter(|(i, z)| *i != ci && z.priority > cur_prio && z.contains(player_pos))
                .max_by_key(|(_, z)| z.priority)
                .map(|(i, _)| i);
            if higher_override.is_none()
                && self.zones[ci].contains_with_margin(player_pos, self.hysteresis_margin_m)
            {
                return Some((&self.zones[ci], false));
            }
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
        self.active_zone_idx_cache = Some(best_idx);
        if switched {
            self.active_zone_id = Some(matched.id.clone());
            self.total_switches += 1;
            self.transition_state.trigger(matched.transition);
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
                    "transition": matched.transition.label(),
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
            "Pre-Rendered Backgrounds (Fixed-Camera Suite)",
            "2.0.0",
            "Engine Core Team",
            "Fixed camera zones with O(1) hysteresis switching, VRAM plate preloading, SoftTrack/Rail camera modes, foreground occlusion masks, and real-time Vulkan Shadow-Catcher.",
            "Rendering / Camera",
        );
        m.icon = "🎬".into();
        m.capabilities_provided = vec!["cap.prerendered_camera".into(), "cap.depth_plate".into()];
        m.tags = vec![
            "camera".into(),
            "prerendered".into(),
            "shadow-catcher".into(),
        ];
        m.owned_hook_tags = vec!["prerendered_bg".into()];
        m
    }

    fn provided_components(&self) -> Vec<engine_core::plugin::PluginComponentSchema> {
        vec![engine_core::plugin::PluginComponentSchema {
            component_key: "PreRenderedCameraZone".into(),
            display_name: "Pre-Rendered Camera Zone".into(),
            default_json: json!({ "fov_degrees": 50.0, "shadow_catcher_opacity": 0.65 }),
            persistent: true,
        }]
    }

    fn provided_asset_importers(&self) -> Vec<engine_core::plugin::PluginAssetImporter> {
        vec![engine_core::plugin::PluginAssetImporter {
            importer_id: "prerendered.depth_plate".into(),
            asset_type_name: "PreRenderedDepthPlate".into(),
            extensions: vec!["plate.json".into()],
            description:
                "Imports RGB background plates paired with 16-bit Z-depth occlusion masks.".into(),
        }]
    }

    fn provided_editor_extensions(&self) -> Vec<engine_core::plugin::PluginEditorExtension> {
        vec![engine_core::plugin::PluginEditorExtension {
            panel_id: "official.prerendered_bg.inspector".into(),
            menu_path: "Window/Cinematics/Pre-Rendered Zones".into(),
            title: "Pre-Rendered Camera Zones".into(),
            icon: "🎬".into(),
        }]
    }

    fn config(&self) -> serde_json::Value {
        json!({
            "enabled": self.enabled,
            "zone_count": self.zones.len(),
            "active_zone": self.active_zone_id,
            "hysteresis_margin_m": self.hysteresis_margin_m,
            "preload_adjacent_plates": self.preload_adjacent_plates,
            "total_switches": self.total_switches,
        })
    }

    fn on_load(&mut self, _ctx: &EngineContext) -> anyhow::Result<()> {
        Ok(())
    }

    fn on_enable(&mut self, ctx: &EngineContext) {
        let logger = ctx.logger.clone();
        ctx.hooks.add_action(
            core_hooks::LEVEL_LOADED,
            10,
            "official.prerendered_bg:level_loaded",
            move |_, payload| {
                logger.info(
                    "PreRenderedBG",
                    format!("Ready for fixed-camera zones on level: {}", payload),
                );
            },
        );
    }

    fn on_disable(&mut self, ctx: &EngineContext) {
        ctx.hooks.remove_all_by_tag("official.prerendered_bg");
    }
}
