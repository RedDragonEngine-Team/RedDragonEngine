//! Modular Entity-Component-Property World with decoupled communication.

use glam::{Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};
use uuid::Uuid;

pub type EntityId = Uuid;

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct Transform {
    pub position: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
}

impl Default for Transform {
    fn default() -> Self {
        Self {
            position: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            scale: Vec3::ONE,
        }
    }
}

impl Transform {
    pub fn from_xyz(x: f32, y: f32, z: f32) -> Self {
        Self {
            position: Vec3::new(x, y, z),
            ..Default::default()
        }
    }

    pub fn matrix(&self) -> Mat4 {
        Mat4::from_scale_rotation_translation(self.scale, self.rotation, self.position)
    }

    pub fn forward(&self) -> Vec3 {
        self.rotation * -Vec3::Z
    }
}

fn default_actor_class() -> String {
    "Actor".into()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LightKind {
    Directional,
    Point,
    Spot,
    Rect,
    SkyLight,
}

impl LightKind {
    pub const ALL: [LightKind; 5] = [
        LightKind::Directional,
        LightKind::Point,
        LightKind::Spot,
        LightKind::Rect,
        LightKind::SkyLight,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Directional => "Directional Light",
            Self::Point => "Point Light",
            Self::Spot => "Spot Light",
            Self::Rect => "Rect Light",
            Self::SkyLight => "Sky Light",
        }
    }

    pub fn class_name(self) -> &'static str {
        match self {
            Self::Directional => "DirectionalLight",
            Self::Point => "PointLight",
            Self::Spot => "SpotLight",
            Self::Rect => "RectLight",
            Self::SkyLight => "SkyLight",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::Directional => "☀",
            Self::Point => "💡",
            Self::Spot => "🔦",
            Self::Rect => "▭",
            Self::SkyLight => "☁",
        }
    }
}

/// Real UE5 Light Component attached to Light Actors in the World Outliner.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LightComponent {
    pub kind: LightKind,
    pub color: [f32; 3],
    pub intensity: f32,
    pub radius: f32,
    pub inner_cone_deg: f32,
    pub outer_cone_deg: f32,
    pub rect_width: f32,
    pub rect_height: f32,
    pub cast_shadows: bool,
}

impl LightComponent {
    pub fn directional() -> Self {
        Self {
            kind: LightKind::Directional,
            color: [1.0, 0.97, 0.92],
            intensity: 2.8,
            radius: 100.0,
            inner_cone_deg: 25.0,
            outer_cone_deg: 40.0,
            rect_width: 2.0,
            rect_height: 1.0,
            cast_shadows: true,
        }
    }

    pub fn point(color: [f32; 3], intensity: f32, radius: f32) -> Self {
        Self {
            kind: LightKind::Point,
            color,
            intensity,
            radius,
            inner_cone_deg: 25.0,
            outer_cone_deg: 40.0,
            rect_width: 2.0,
            rect_height: 1.0,
            cast_shadows: true,
        }
    }

    pub fn spot(color: [f32; 3], intensity: f32, radius: f32, inner_deg: f32, outer_deg: f32) -> Self {
        Self {
            kind: LightKind::Spot,
            color,
            intensity,
            radius,
            inner_cone_deg: inner_deg,
            outer_cone_deg: outer_deg,
            rect_width: 2.0,
            rect_height: 1.0,
            cast_shadows: true,
        }
    }

    pub fn rect(color: [f32; 3], intensity: f32, radius: f32, width: f32, height: f32) -> Self {
        Self {
            kind: LightKind::Rect,
            color,
            intensity,
            radius,
            inner_cone_deg: 25.0,
            outer_cone_deg: 40.0,
            rect_width: width,
            rect_height: height,
            cast_shadows: true,
        }
    }

    pub fn sky_light(color: [f32; 3], intensity: f32) -> Self {
        Self {
            kind: LightKind::SkyLight,
            color,
            intensity,
            radius: 500.0,
            inner_cone_deg: 25.0,
            outer_cone_deg: 40.0,
            rect_width: 2.0,
            rect_height: 1.0,
            cast_shadows: false,
        }
    }
}

/// Operating mode for a placed `CameraActor` in the 3D scene.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum SceneCameraMode {
    /// Completely fixed position & rotation (classic Resident Evil / Silent Hill static angle).
    #[default]
    Fixed,
    /// Fixed position, smoothly rotates (pan & tilt) to follow the player (semi-moving security / cinematic cam).
    LookAtPlayer,
}

/// First-class UE5-style Camera Component attached to `CameraActor` entities (persisted in `.scene.json`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CameraComponent {
    #[serde(default)]
    pub mode: SceneCameraMode,
    #[serde(default = "default_cam_fov")]
    pub fov_degrees: f32,
    /// Transition blend duration in seconds (`0.0` = instant classic Resident Evil hard cut).
    #[serde(default)]
    pub blend_time_sec: f32,
    #[serde(default)]
    pub priority: i32,
    /// When `true`, Play-In-Editor starts directly on this camera if no trigger overrides it.
    #[serde(default)]
    pub is_initial_camera: bool,
    /// Rotation follow speed for `LookAtPlayer` mode (higher = snappier tracking).
    #[serde(default = "default_cam_track_speed")]
    pub tracking_speed: f32,
    /// Vertical offset (meters) on the player target when tracking (e.g. 1.25 = chest/head).
    #[serde(default = "default_cam_target_y")]
    pub target_offset_y: f32,
    /// Max horizontal yaw deviation from the camera's base rotation in `LookAtPlayer` mode (degrees, 180 = unlimited).
    #[serde(default = "default_cam_max_yaw")]
    pub max_yaw_deg: f32,
    /// Max vertical pitch deviation from the camera's base rotation in `LookAtPlayer` mode (degrees).
    #[serde(default = "default_cam_max_pitch")]
    pub max_pitch_deg: f32,
    /// Enables a 2D pre-rendered background plate (Resident Evil Remake / GameCube style) for this camera.
    #[serde(default)]
    pub use_prerendered: bool,
    /// Path (relative to project/workspace or absolute) to the 2D background plate image (`.png` / `.jpg`).
    #[serde(default)]
    pub prerendered_plate_path: String,
    /// Optional path to a grayscale depth / foreground occlusion mask (`.png`).
    #[serde(default)]
    pub depth_map_path: String,
}

fn default_cam_fov() -> f32 { 48.0 }
fn default_cam_track_speed() -> f32 { 4.5 }
fn default_cam_target_y() -> f32 { 1.25 }
fn default_cam_max_yaw() -> f32 { 65.0 }
fn default_cam_max_pitch() -> f32 { 35.0 }

impl Default for CameraComponent {
    fn default() -> Self {
        Self {
            mode: SceneCameraMode::Fixed,
            fov_degrees: default_cam_fov(),
            blend_time_sec: 0.0,
            priority: 0,
            is_initial_camera: false,
            tracking_speed: default_cam_track_speed(),
            target_offset_y: default_cam_target_y(),
            max_yaw_deg: default_cam_max_yaw(),
            max_pitch_deg: default_cam_max_pitch(),
            use_prerendered: false,
            prerendered_plate_path: String::new(),
            depth_map_path: String::new(),
        }
    }
}

/// First-class UE5-style Trigger Volume Component for linking a `TriggerVolume` to a `CameraActor`
/// (persisted in `.scene.json`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TriggerComponent {
    /// Exact name of the `CameraActor` activated when the player enters this trigger volume.
    #[serde(default)]
    pub linked_camera: Option<String>,
    /// Priority when multiple camera triggers overlap (higher wins).
    #[serde(default)]
    pub priority: i32,
    /// Anti-flicker hysteresis margin (meters) around the box boundary.
    #[serde(default = "default_trigger_hyst")]
    pub hysteresis_margin: f32,
    /// If true, reverts to the previous camera when exiting this trigger (if not entering another trigger).
    #[serde(default)]
    pub revert_on_exit: bool,
    /// If true, this trigger fires only once per play session.
    #[serde(default)]
    pub one_shot: bool,
}

fn default_trigger_hyst() -> f32 { 0.18 }

impl Default for TriggerComponent {
    fn default() -> Self {
        Self {
            linked_camera: None,
            priority: 0,
            hysteresis_margin: default_trigger_hyst(),
            revert_on_exit: false,
            one_shot: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Entity {
    pub id: EntityId,
    pub name: String,
    /// Reflected Unreal-style class name (e.g. "Actor", "Character", "StaticMeshActor", "BP_Hero").
    #[serde(default = "default_actor_class")]
    pub class_name: String,
    pub active: bool,
    pub persistent: bool,
    pub parent: Option<EntityId>,
    pub tags: HashSet<String>,
    pub transform: Transform,
    /// Optional mesh reference name in the mesh registry.
    pub mesh: Option<String>,
    /// Optional material reference name in the material library.
    pub material: Option<String>,
    /// Optional real-time UE5 Light Component (Directional, Point, Spot, Rect, SkyLight).
    #[serde(default)]
    pub light: Option<LightComponent>,
    /// Optional UE5 Camera Component (Fixed / LookAtPlayer + FOV + Pre-Rendered Plate & Depth Map).
    #[serde(default)]
    pub camera: Option<CameraComponent>,
    /// Optional UE5 Trigger Volume Component (Camera Trigger Link, Priority & Hysteresis).
    #[serde(default)]
    pub trigger: Option<TriggerComponent>,
    /// Extensible decoupled component bag (Physics, Light, Audio, Script, Dialogue, Plugin data...).
    pub components: BTreeMap<String, Value>,
}

impl Entity {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            id: Uuid::new_v4(),
            name: name.into(),
            class_name: default_actor_class(),
            active: true,
            persistent: true,
            parent: None,
            tags: HashSet::new(),
            transform: Transform::default(),
            mesh: None,
            material: None,
            light: None,
            camera: None,
            trigger: None,
            components: BTreeMap::new(),
        }
    }

    pub fn with_camera(mut self, cam: CameraComponent) -> Self {
        self.class_name = "CameraActor".into();
        self.camera = Some(cam);
        self.tags.insert("Camera".into());
        self
    }

    pub fn with_trigger(mut self, trig: TriggerComponent) -> Self {
        self.class_name = "TriggerVolume".into();
        self.trigger = Some(trig);
        self.tags.insert("Trigger".into());
        self
    }

    pub fn with_light(mut self, light: LightComponent) -> Self {
        self.class_name = light.kind.class_name().into();
        self.light = Some(light);
        self.tags.insert("Light".into());
        self
    }

    pub fn with_class(mut self, class_name: impl Into<String>) -> Self {
        self.class_name = class_name.into();
        self
    }

    pub fn with_transform(mut self, t: Transform) -> Self {
        self.transform = t;
        self
    }

    pub fn with_mesh(mut self, mesh: impl Into<String>, material: impl Into<String>) -> Self {
        self.mesh = Some(mesh.into());
        self.material = Some(material.into());
        self
    }

    pub fn with_component(mut self, key: impl Into<String>, value: Value) -> Self {
        self.components.insert(key.into(), value);
        self
    }

    pub fn with_tag(mut self, tag: impl Into<String>) -> Self {
        self.tags.insert(tag.into());
        self
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct World {
    pub level_name: String,
    pub entities: BTreeMap<EntityId, Entity>,
}

impl Default for World {
    fn default() -> Self {
        Self {
            level_name: "MainLevel".into(),
            entities: BTreeMap::new(),
        }
    }
}

impl World {
    pub fn new(level_name: impl Into<String>) -> Self {
        Self {
            level_name: level_name.into(),
            entities: BTreeMap::new(),
        }
    }

    pub fn spawn(&mut self, entity: Entity) -> EntityId {
        let id = entity.id;
        self.entities.insert(id, entity);
        id
    }

    pub fn despawn(&mut self, id: EntityId) -> Option<Entity> {
        self.entities.remove(&id)
    }

    pub fn get(&self, id: EntityId) -> Option<&Entity> {
        self.entities.get(&id)
    }

    pub fn get_mut(&mut self, id: EntityId) -> Option<&mut Entity> {
        self.entities.get_mut(&id)
    }

    pub fn find_by_name(&self, name: &str) -> Option<&Entity> {
        self.entities.values().find(|e| e.name == name)
    }

    pub fn find_by_tag(&self, tag: &str) -> Vec<&Entity> {
        self.entities.values().filter(|e| e.tags.contains(tag)).collect()
    }

    pub fn world_matrix(&self, id: EntityId) -> Mat4 {
        let mut mat = Mat4::IDENTITY;
        let mut cursor = Some(id);
        let mut depth = 0;
        while let Some(curr) = cursor {
            if depth > 32 {
                break;
            }
            if let Some(e) = self.entities.get(&curr) {
                mat = e.transform.matrix() * mat;
                cursor = e.parent;
            } else {
                break;
            }
            depth += 1;
        }
        mat
    }

    pub fn save_to_file(&self, path: &std::path::Path) -> anyhow::Result<()> {
        if let Some(p) = path.parent() {
            if !p.as_os_str().is_empty() {
                std::fs::create_dir_all(p)?;
            }
        }
        // Generated/runtime-only entities can opt out of scene serialization with
        // `persistent = false` or the explicit `NoSave` tag.
        let mut saved_world = self.clone();
        saved_world.entities.retain(|_, entity| entity.persistent && !entity.tags.contains("NoSave"));
        let json = serde_json::to_string_pretty(&saved_world)?;
        std::fs::write(path, json)?;
        Ok(())
    }

    pub fn load_from_file(path: &std::path::Path) -> anyhow::Result<Self> {
        let json = std::fs::read_to_string(path)?;
        Ok(serde_json::from_str(&json)?)
    }
}

#[cfg(test)]
mod serialization_tests {
    use super::*;

    #[test]
    fn save_omits_transient_and_no_save_entities() {
        let mut world = World::default();
        world.spawn(Entity::new("Authored"));
        let mut transient = Entity::new("Transient");
        transient.persistent = false;
        world.spawn(transient);
        let mut generated = Entity::new("Generated");
        generated.tags.insert("NoSave".into());
        world.spawn(generated);

        let path = std::env::temp_dir().join(format!("red-dragon-world-{}.json", Uuid::new_v4()));
        world.save_to_file(&path).unwrap();
        let saved = World::load_from_file(&path).unwrap();
        let _ = std::fs::remove_file(path);
        assert!(saved.find_by_name("Authored").is_some());
        assert!(saved.find_by_name("Transient").is_none());
        assert!(saved.find_by_name("Generated").is_none());
    }
}

/// Snapshot-based Undo/Redo stack for Editor & Multi-Agent AI operations.
#[derive(Default)]
pub struct UndoHistory {
    undo_stack: Vec<World>,
    redo_stack: Vec<World>,
    max_depth: usize,
}

impl UndoHistory {
    pub fn new(max_depth: usize) -> Self {
        Self {
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            max_depth: max_depth.max(8),
        }
    }

    pub fn push_snapshot(&mut self, world: &World) {
        if self.undo_stack.len() >= self.max_depth {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(world.clone());
        self.redo_stack.clear();
    }

    pub fn undo(&mut self, current: &mut World) -> bool {
        if let Some(prev) = self.undo_stack.pop() {
            self.redo_stack.push(current.clone());
            *current = prev;
            return true;
        }
        false
    }

    pub fn redo(&mut self, current: &mut World) -> bool {
        if let Some(next) = self.redo_stack.pop() {
            self.undo_stack.push(current.clone());
            *current = next;
            return true;
        }
        false
    }
}
